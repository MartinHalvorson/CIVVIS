//! The map's tiles, as a viewer is told of them.

use super::*;

/// The first map a spectator drew from the opening file. Keep exactly what
/// writing that map would have kept for the first turn's tile patch.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn opening_tile_marks(g: &Game, pid: usize) -> Vec<u64> {
    let _memo = g.query_memo();
    let viewer = Viewer::new(g, pid, true, false);
    let land = Land::known_to(&viewer);
    g.prepare_map_tile_queries();
    let marks: Vec<_> = land
        .whole_map()
        .map(|doc| tile_mark::mark_of(&doc))
        .collect();
    if marks.len() == g.map.tiles.len() {
        StillGround::read(g, &land.revealed, &land.planned, &land.tourism).keep(
            g,
            land.revealed,
            &marks,
        );
    }
    marks
}

/// What an observation holds of the map's tiles.
pub(super) struct MapTiles {
    /// A document for each; none when the page was handed them as text.
    pub(super) tiles: Vec<Value>,
    /// Where barbarian camps stand.
    pub(super) camps: Vec<Value>,
    /// Whether the page can read both sight lists off these very tiles, which
    /// takes a spectator's frame with every tile of the map in it.
    pub(super) sight_from_tiles: bool,
}

impl MapTiles {
    /// The tiles `viewer` knows of, written out for the page where it has made
    /// a `request`.
    pub(super) fn known_to(viewer: &Viewer, request: Option<TileRequest>) -> Self {
        let land = Land::known_to(viewer);
        match request {
            Some(request) if viewer.omniscient => land.write_whole_map(request),
            Some(request) => land.write_explored(request),
            None if viewer.omniscient => {
                viewer.g.prepare_map_tile_queries();
                Self::as_documents(land.whole_map())
            }
            None => Self::as_documents(land.explored()),
        }
    }

    fn as_documents<'a>(tiles: impl Iterator<Item = TileDoc<'a>>) -> Self {
        let tiles: Vec<Value> = tiles
            .map(|tile| serde_json::to_value(tile).unwrap_or(Value::Null))
            .collect();
        let camps = tiles
            .iter()
            .filter(|tile| tile["improvement"] == "barbarian_camp")
            .map(|tile| tile["pos"].clone())
            .collect();
        Self {
            tiles,
            camps,
            sight_from_tiles: false,
        }
    }
}

/// What a viewer's tiles are described from.
struct Land<'a> {
    viewer: &'a Viewer<'a>,
    revealed: RevealedResources,
    tourism: BTreeMap<Pos, f64>,
    planned: BTreeMap<Pos, Name>,
}

impl<'a> Land<'a> {
    fn known_to(viewer: &'a Viewer<'a>) -> Self {
        Self {
            viewer,
            revealed: revealed_resources(viewer.g, viewer.pid, viewer.omniscient),
            tourism: tourism_by_tile(viewer),
            planned: planned_districts(viewer),
        }
    }

    fn ctx(&self) -> TileObsCtx<'_> {
        TileObsCtx {
            g: self.viewer.g,
            revealed: &self.revealed,
            tourism_by_tile: &self.tourism,
        }
    }

    /// Every tile of the map, as it is.
    fn whole_map(&self) -> impl Iterator<Item = TileDoc<'_>> {
        let ctx = self.ctx();
        tiles_on_map(self.viewer.g)
            .map(move |(_, tile)| tile_doc_in_sight(&ctx, tile, &self.planned))
    }

    /// The tiles a seat has explored: those in sight as they are, the others
    /// as they were last seen.
    fn explored(&self) -> impl Iterator<Item = TileDoc<'_>> {
        let (viewer, ctx) = (self.viewer, self.ctx());
        let g = viewer.g;
        viewer.explored.iter().flatten().filter_map(move |pos| {
            if viewer.in_sight.contains(pos) {
                let tile = g.map.get(*pos)?;
                let on_map = tile.pos == *pos || g.map.tiles.contains_key(&tile.pos);
                let planned = self.planned.get(pos).copied();
                let live = TileLiveness::Live { on_map };
                return Some(tile_doc(&ctx, tile, TileOwner::now(g, tile), live, planned));
            }
            // Whose memory of this hex is the freshest. The stamp sits
            // beside the remembered map rather than inside it.
            let (memory, _) = viewer
                .watching_seats()
                .filter_map(|seat| {
                    let memory = seat.remembered_tiles.get(pos)?;
                    Some((memory, seat.remembered_tiles.seen_turn(pos)))
                })
                .max_by_key(|(_, seen)| *seen)?;
            let owner = TileOwner {
                owner: memory.owner,
                city_name: None,
            };
            Some(tile_doc(
                &ctx,
                &memory.tile,
                owner,
                TileLiveness::Remembered,
                None,
            ))
        })
    }

    /// Write out the tiles of the whole map that the page does not hold as
    /// they are.
    fn write_whole_map(&self, request: TileRequest) -> MapTiles {
        let g = self.viewer.g;
        let ctx = self.ctx();
        let tile_count = g.map.tiles.len();
        let still = StillGround::read(g, &self.revealed, &self.planned, &self.tourism);
        if still.knows_nothing() {
            g.prepare_map_tile_queries();
        }
        let held = request
            .held
            .as_deref()
            .filter(|held| held.len() == tile_count);
        let mut camps = Vec::new();
        let mut marks = Vec::with_capacity(tile_count);
        let mut text = TileText::new(held.is_none(), tile_count);
        for (index, tile) in tiles_on_map(g) {
            let at = marks.len();
            if tile.improvement == Some(crate::name!("barbarian_camp")) {
                camps.push(json!([tile.pos.0, tile.pos.1]));
            }
            let known = still.mark(index);
            if let Some(mark) = known.filter(|mark| held.is_some_and(|held| held[at] == *mark)) {
                debug_assert_eq!(
                    mark,
                    tile_mark::mark_of(&tile_doc_in_sight(&ctx, tile, &self.planned)),
                    "a tile nothing touched was marked anew: {:?}",
                    tile.pos
                );
                marks.push(mark);
                continue;
            }
            let doc = tile_doc_in_sight(&ctx, tile, &self.planned);
            let mark = tile_mark::mark_of(&doc);
            marks.push(mark);
            if held.is_none_or(|held| held[at] != mark) {
                text.push(at, &doc);
            }
        }
        let whole = marks.len() == tile_count;
        // Fewer tiles than the map holds are fewer than the page has, and
        // a list of another length is sent whole.
        if !whole && held.is_some() {
            text = TileText::new(true, tile_count);
            for (at, doc) in self.whole_map().enumerate() {
                text.push(at, &doc);
            }
        }
        if whole {
            still.keep(g, self.revealed.clone(), &marks);
        }
        answer_with_tiles(marks, text, request.held, Vec::new(), None);
        MapTiles {
            tiles: Vec::new(),
            camps,
            sight_from_tiles: whole && !self.viewer.interactive && request.sight_from_tiles,
        }
    }

    /// Write out the explored tiles that the page does not hold as they are.
    fn write_explored(&self, request: TileRequest) -> MapTiles {
        let explored = self.viewer.explored.as_ref().map_or(0, BTreeSet::len);
        let mut docs: Vec<TileDoc> = Vec::with_capacity(explored);
        docs.extend(self.explored());
        let marks: Vec<u64> = docs.iter().map(tile_mark::mark_of).collect();
        let places: Vec<Pos> = docs.iter().map(|doc| doc.pos.into()).collect();
        let added = request
            .held
            .as_deref()
            .and_then(|held| tiles_added(&request.places, held.len(), &places));
        let held = request
            .held
            .as_deref()
            .filter(|held| held.len() == marks.len() || added.is_some());
        let mut camps = Vec::new();
        // How many of the new tiles stand before the one being written: the
        // page's own list is that much shorter there.
        let mut new_before = 0;
        let mut text = TileText::new(held.is_none(), docs.len());
        for (at, doc) in docs.iter().enumerate() {
            if doc.improvement == Some(crate::name!("barbarian_camp")) {
                camps.push(json!(doc.pos));
            }
            let is_new = added
                .as_ref()
                .is_some_and(|added| added.get(new_before) == Some(&at));
            new_before += usize::from(is_new);
            if is_new || held.is_none_or(|held| held[at - new_before] != marks[at]) {
                text.push(at, doc);
            }
        }
        answer_with_tiles(marks, text, request.held, places, added);
        MapTiles {
            tiles: Vec::new(),
            camps,
            sight_from_tiles: false,
        }
    }
}

/// The tiles that are on the map, with their places in its table.
fn tiles_on_map(g: &Game) -> impl Iterator<Item = (usize, &Tile)> {
    let dense = g.map.tiles.is_complete_dense();
    g.map
        .tiles
        .values()
        .enumerate()
        .filter(move |(_, tile)| dense || g.map.tiles.contains_key(&tile.pos))
}

/// Where this player's cities are currently building districts. Adjacency
/// matters most before the district exists, so a site under construction
/// reports what it will be worth.
fn planned_districts(viewer: &Viewer) -> BTreeMap<Pos, Name> {
    viewer
        .g
        .cities
        .values()
        // Build queues are private, and this is read off one: the same rule
        // `live_city` applies to `queue` applies here.
        .filter(|city| viewer.omniscient || city.owner == viewer.pid)
        .flat_map(|city| city.queue.iter())
        .filter_map(|item| match item {
            Item::District { district, pos } => Some((*pos, *district)),
            _ => None,
        })
        .collect()
}

/// A seated player gets only their own Tourism sources, matching Civ VI's
/// Tourism lens. The omniscient spectator combines every major empire so
/// the same lens remains useful while watching the whole world.
fn tourism_by_tile(viewer: &Viewer) -> BTreeMap<Pos, f64> {
    let g = viewer.g;
    if !viewer.omniscient {
        return g.tourism_by_tile(viewer.pid);
    }
    let mut combined = BTreeMap::new();
    for player in g.players.iter().filter(|player| player.is_major()) {
        for (position, amount) in g.tourism_by_tile(player.id) {
            *combined.entry(position).or_default() += amount;
        }
    }
    combined
}
