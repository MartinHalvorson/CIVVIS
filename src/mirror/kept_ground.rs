//! The ground of the last board, kept for the next.
//!
//! A rival of Civilization VI builds its board anew for every look at a turn, up to
//! three times (`--fresh-board`), and between two looks the host sends a few dozen
//! plots. Laying the terrain of all the others again and growing the frontier around
//! them was 6.7% of everything the planner in the game works out (28 positions of
//! seven recorded Deity games, 2026-12-27).
//!
//! So the ground stays on the board it was laid on, and the next board starts from a
//! copy of that, once the plots with a new record have been written again, each as the
//! whole pass ([`board::lay_terrain`], [`super::grow_frontier`]) would write it. Where
//! that takes more than those plots, as when a new continent moves the numbers of the
//! others, the whole pass runs. The test build compares the two on every board.
use super::plot_index::{Known, PlotIndex};
use super::{board, NativeBaseKey, Plot, Snapshot};
use crate::explored_set::ExploredSet;
use crate::game::Game;
use crate::name::Name;
use crate::world::{Tile, WorldMap};
use crate::Pos;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The host's column and row.
type Place = (i32, i32);

thread_local! {
    /// One rival plays on a thread. Another game's ground takes the place of this one.
    static KEPT: RefCell<Option<(NativeBaseKey, KeptGround)>> = const { RefCell::new(None) };
}

/// A board with the ground of a snapshot and the frontier around it, and nothing else.
pub(super) fn board_on(
    key: NativeBaseKey,
    snapshot: &Snapshot,
    frontier_depth: u32,
) -> (Game, Laid) {
    KEPT.with_borrow_mut(|slot| {
        // Taken out, so that ground which a panic leaves half written is not kept.
        let mut last = slot.take().filter(|(kept, _)| *kept == key);
        let followed =
            (last.as_mut()).is_some_and(|(_, ground)| ground.follow(snapshot, frontier_depth));
        let ground = match last {
            Some((_, ground)) if followed => ground,
            last => {
                let (game, blank) = match last {
                    Some((_, ground)) => ground.give_back(),
                    None => super::board_without_cities(key),
                };
                KeptGround::lay(game, snapshot, frontier_depth, blank)
            }
        };
        let board = ground.open();
        *slot = Some((key, ground));
        board
    })
}

struct KeptGround {
    /// A board that holds the ground and nothing else of the snapshot.
    game: Game,
    /// The map before any ground was laid. `None` where it was blank.
    untouched: Option<WorldMap>,
    size: Place,
    frontier_depth: u32,
    plots: PlotIndex,
    /// The continents, each at its number.
    continents: Vec<String>,
    laid: Laid,
}

/// What puts the ground back once cities and units have been placed on it, see
/// [`board::restore_terrain`].
#[derive(Clone)]
pub(super) struct Laid {
    /// Where the map's write history stood when the board was opened.
    pub since: u64,
    pub explored: ExploredSet,
    pub camps: Vec<Pos>,
    /// The resources in view on a board without a technology, as the ground shows them.
    pub shown: Arc<BTreeSet<Name>>,
    /// The plots with another resource. A technology of the seat may show it.
    pub hidden: Arc<Vec<(Place, Name)>>,
    /// The plots whose terrain has no name here: unknown ground to the frontier.
    pub nameless: Arc<Vec<Place>>,
}

/// The plots that are not as they were laid.
#[derive(Default)]
struct Changes {
    places: Vec<Place>,
    /// Those that can move a river or a cliff.
    edges: Vec<Place>,
    /// Those the frontier can grow from in another way.
    frontier: Vec<Pos>,
    /// One of them has another resource than before.
    resources: bool,
}

impl KeptGround {
    /// Lay the whole ground. A `blank` board has unknown terrain only.
    fn lay(mut game: Game, snapshot: &Snapshot, frontier_depth: u32, blank: bool) -> Self {
        let untouched = (!blank).then(|| game.map.clone());
        let shown = board::resources_in_view(&game);
        board::lay_terrain(&mut game, snapshot, blank);
        super::grow_frontier(&mut game, snapshot, frontier_depth);
        game.close_ground();
        let continents = board::continent_names(snapshot);
        KeptGround {
            continents: continents.into_iter().map(str::to_owned).collect(),
            plots: snapshot.revealed.clone(),
            size: (snapshot.width, snapshot.height),
            laid: Laid {
                since: 0,
                explored: ExploredSet::new(),
                camps: Vec::new(),
                hidden: Arc::new(hidden_resources(snapshot, &shown)),
                nameless: Arc::new(nameless_plots(snapshot)),
                shown: Arc::new(shown),
            },
            game,
            untouched,
            frontier_depth,
        }
    }

    /// Bring the ground up to a later snapshot. `false` when only the whole pass can, and
    /// then it is as it was.
    fn follow(&mut self, snapshot: &Snapshot, frontier_depth: u32) -> bool {
        let same_map = self.size == (snapshot.width, snapshot.height)
            && self.frontier_depth == frontier_depth
            && self.laid.nameless.is_empty();
        let changes = same_map.then(|| self.changes(snapshot)).flatten();
        let Some(changes) = changes else {
            return false;
        };
        if !changes.places.is_empty() {
            self.write(snapshot, &changes);
        }
        self.plots = snapshot.revealed.clone();
        #[cfg(test)]
        self.assert_is_whole(snapshot);
        true
    }

    /// The board without the ground, and whether it is blank.
    fn give_back(self) -> (Game, bool) {
        without_ground(self.game, self.untouched)
    }

    /// A board of its own on this ground.
    fn open(&self) -> (Game, Laid) {
        let (game, since) = self.game.open_ground();
        let explored = (game.players.get(0)).map(|seat| seat.explored.clone());
        let laid = Laid {
            since,
            explored: explored.unwrap_or_default(),
            camps: game.barb_camps.keys().copied().collect(),
            ..self.laid.clone()
        };
        (game, laid)
    }

    /// `None` when the plots alone do not say what changes on the map.
    fn changes(&self, snapshot: &Snapshot) -> Option<Changes> {
        let mut changes = Changes::default();
        for plot in snapshot.revealed.rewritten_since(&self.plots)? {
            let (place, now) = (plot.place, plot.now.plot());
            let changed = Changed::between(plot.before.map(Known::plot), now);
            if !changed.any {
                continue;
            }
            // New ground may lie on a continent that has its number.
            let numbered = |name: &String| self.continents.contains(name);
            let on_known_land = plot.before.is_none() && now.ct.as_ref().is_none_or(numbered);
            if (changed.continent && !on_known_land)
                || plot.now.ground().terrain.is_none()
                || !snapshot.has_place(place)
            {
                return None;
            }
            changes.places.push(place);
            if changed.edges {
                changes.edges.push(place);
            }
            if changed.frontier {
                let pos = crate::hex::offset_to_axial(place.0, place.1);
                changes.frontier.push(pos);
            }
            changes.resources |= changed.resource;
        }
        Some(changes)
    }

    fn write(&mut self, snapshot: &Snapshot, changes: &Changes) {
        let game = &mut self.game;
        // Not every field of a tile is written below. The rest is as on a new board.
        for &(x, y) in &changes.places {
            let pos = crate::hex::offset_to_axial(x, y);
            let bare = (self.untouched.as_ref())
                .and_then(|map| map.get(pos).copied())
                .unwrap_or_else(|| unseen(pos));
            if let Some(tile) = game.map.tiles.get_mut(&pos) {
                *tile = Tile {
                    // Laid again below where one of them can have moved.
                    river_edges: tile.river_edges,
                    riverside: tile.riverside,
                    cliff_edges: tile.cliff_edges,
                    ..bare
                };
            }
        }
        board::write_plots(game, snapshot, &changes.places, &self.laid.shown);
        for &(x, y) in &changes.places {
            let pos = crate::hex::offset_to_axial(x, y);
            let (Some(plot), Some(tile)) = (snapshot.plot((x, y)), game.map.tiles.get_mut(&pos))
            else {
                continue;
            };
            board::lay_land_of(tile, plot, &self.continents);
            if tile.improvement == Some(crate::name!("barbarian_camp")) {
                let turn = game.turn;
                game.barb_camps.insert(pos, turn);
            } else {
                game.barb_camps.remove(&pos);
            }
            tell(&mut game.observed_appeal, pos, plot.ap);
            tell(&mut game.observed_fresh_water, pos, plot.fw);
            if let Some(seat) = game.players.get_mut(0) {
                seat.explored.insert(pos);
            }
        }
        if !changes.edges.is_empty() {
            board::lay_edges_again(game, snapshot, &changes.edges);
        }
        if !changes.frontier.is_empty() {
            game.regrow_player_frontier(self.frontier_depth, &changes.frontier);
        }
        game.close_ground();
        if changes.resources {
            self.laid.hidden = Arc::new(hidden_resources(snapshot, &self.laid.shown));
        }
    }

    /// The whole pass comes to this very ground.
    #[cfg(test)]
    fn assert_is_whole(&self, snapshot: &Snapshot) {
        let (game, blank) = without_ground(self.game.clone(), self.untouched.clone());
        let whole = Self::lay(game, snapshot, self.frontier_depth, blank);
        board::assert_same_ground(&self.game, &whole.game);
        assert_eq!(self.continents, whole.continents);
        assert_eq!(self.laid.shown, whole.laid.shown);
        assert_eq!(self.laid.hidden, whole.laid.hidden);
        assert_eq!(self.laid.nameless, whole.laid.nameless);
    }
}

fn without_ground(mut game: Game, untouched: Option<WorldMap>) -> (Game, bool) {
    let blank = untouched.is_none();
    match untouched {
        Some(untouched) => game.map = untouched,
        None => {
            for tile in game.map.tiles.values_mut() {
                *tile = unseen(tile.pos);
            }
        }
    }
    (game, blank)
}

/// A tile of a blank board.
fn unseen(pos: Pos) -> Tile {
    Tile {
        terrain: crate::name!("unknown"),
        ..Tile::new(pos)
    }
}

/// Keep what the host says of a plot. Boards share the answers, and most plots keep
/// theirs.
fn tell<V: Clone + PartialEq>(answers: &mut Arc<BTreeMap<Pos, V>>, pos: Pos, now: Option<V>) {
    if answers.get(&pos) == now.as_ref() {
        return;
    }
    let answers = Arc::make_mut(answers);
    match now {
        Some(answer) => answers.insert(pos, answer),
        None => answers.remove(&pos),
    };
}

fn hidden_resources(snapshot: &Snapshot, shown: &BTreeSet<Name>) -> Vec<(Place, Name)> {
    (snapshot.revealed.iter())
        .filter(|&(place, _)| snapshot.has_place(place))
        .filter_map(|(place, known)| Some((place, known.ground().resource?)))
        .filter(|(_, resource)| !shown.contains(resource))
        .collect()
}

fn nameless_plots(snapshot: &Snapshot) -> Vec<Place> {
    (snapshot.revealed.iter())
        .filter(|&(place, known)| known.ground().terrain.is_none() && snapshot.has_place(place))
        .map(|(place, _)| place)
        .collect()
}

/// In what a new record of a plot differs from the one before.
struct Changed {
    any: bool,
    edges: bool,
    frontier: bool,
    resource: bool,
    continent: bool,
}

impl Changed {
    fn between(before: Option<&Plot>, now: &Plot) -> Self {
        let Some(before) = before else {
            return Changed {
                any: true,
                edges: true,
                frontier: true,
                resource: now.r.is_some(),
                continent: true,
            };
        };
        let (old, new) = (Facts::of(before), Facts::of(now));
        let terrain = old.terrain != new.terrain;
        let changed = Changed {
            any: old.rest != new.rest,
            // What is water has no river, and only a shore has a cliff.
            edges: terrain || old.edges != new.edges,
            // Ice closes a sea, and impassability alters terrain traversal.
            frontier: terrain || before.f != now.f || before.i != now.i,
            resource: before.r != now.r,
            continent: before.ct != now.ct,
        };
        let any = changed.any
            || changed.edges
            || changed.frontier
            || changed.resource
            || changed.continent;
        Changed { any, ..changed }
    }
}

/// What the terrain pass reads of a plot, apart from its feature, its resource and its
/// continent.
struct Facts<'a> {
    /// Terrain, water and lake.
    terrain: (&'a Option<String>, bool, Option<bool>),
    /// Riverside, rivers and cliffs.
    edges: (bool, u8, u8),
    /// Improvement, pillaged, National Park, road, pillaged road.
    rest: (Works<'a>, Answers),
}

type Works<'a> = (&'a Option<String>, bool, bool, &'a Option<String>, bool);
/// Lowland, appeal, fresh water.
type Answers = (i32, Option<i32>, Option<bool>);

impl<'a> Facts<'a> {
    /// Every field stands here, so that a new one is not forgotten: what the terrain
    /// pass writes from has to be compared.
    fn of(plot: &'a Plot) -> Self {
        let Plot {
            t,
            w,
            lk,
            ri,
            rv,
            cf,
            im,
            p,
            np,
            rt,
            rp,
            cl,
            ap,
            fw,
            // Compared by [`Changed::between`].
            f: _,
            i: _,
            r: _,
            ct: _,
            // Where it is, and what the later passes read.
            x: _,
            y: _,
            o: _,
            oc: _,
            fa: _,
            io: _,
            d: _,
            dc: _,
            dh: _,
            wo: _,
            flooded: _,
            submerged: _,
            fo: _,
            vis: _,
            yl: _,
        } = plot;
        Facts {
            terrain: (t, *w, *lk),
            edges: (*ri, *rv, *cf),
            rest: ((im, *p, *np, rt, *rp), (*cl, *ap, *fw)),
        }
    }
}

#[cfg(test)]
mod tests;
