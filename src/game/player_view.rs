//! The planning board contains observations, never authoritative hidden state.
//! Keep this inside Game so derived indexes can be rebuilt after redaction.
use super::visibility::{GridSight, SightSet};
use super::*;
use std::cell::RefCell;

type ViewIndexScratch = (Vec<usize>, Vec<usize>, Vec<(usize, bool, Option<usize>)>);

thread_local! {
    static VIEW_INDEX_SCRATCH: RefCell<ViewIndexScratch> =
        const { RefCell::new((Vec::new(), Vec::new(), Vec::new())) };
}

pub(super) const VIEW_T_UNKNOWN: u8 = 1;
pub(super) const VIEW_T_WATER: u8 = 2;
pub(super) const VIEW_T_PASSABLE: u8 = 4;

pub(crate) struct TerrainFlagsTable {
    pub(super) terrain_flags: Vec<u8>,
    pub(super) impassable_feature: Vec<bool>,
    pub(super) known_resources: Vec<bool>,
    pub(super) gated_resources: Vec<(Name, Option<Name>, Option<Name>)>,
    pub(super) strategic_resources: Vec<Name>,
    pub(super) improvement_city_loyalty: Vec<f64>,
    pub(super) building_loyalty_per_turn: Vec<f64>,
    pub(super) district_loyalty: Vec<(f64, f64)>,
}

impl TerrainFlagsTable {
    pub(super) fn get(rules: &Rules) -> &Self {
        rules.terrain_flags_table.get_or_init(|| Self::build(rules))
    }

    fn build(rules: &Rules) -> Self {
        let mut terrain_flags: Vec<u8> = Vec::new();
        for (&name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            let mut f = 0u8;
            if spec.unknown {
                f |= VIEW_T_UNKNOWN;
            }
            if spec.water {
                f |= VIEW_T_WATER;
            }
            if spec.passable {
                f |= VIEW_T_PASSABLE;
            }
            terrain_flags[id] = f;
        }
        let mut impassable_feature: Vec<bool> = Vec::new();
        for (&name, spec) in &rules.features {
            if spec.impassable {
                let id = name.id() as usize;
                if id >= impassable_feature.len() {
                    impassable_feature.resize(id + 1, false);
                }
                impassable_feature[id] = true;
            }
        }
        let mut known_resources: Vec<bool> = Vec::new();
        let mut gated_resources: Vec<(Name, Option<Name>, Option<Name>)> = Vec::new();
        let mut strategic_resources: Vec<Name> = Vec::new();
        for (&name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= known_resources.len() {
                known_resources.resize(id + 1, false);
            }
            known_resources[id] = true;
            if spec.tech.is_some() || spec.civic.is_some() {
                gated_resources.push((name, spec.tech, spec.civic));
            }
            if spec.class == "strategic" {
                strategic_resources.push(name);
            }
        }
        let mut improvement_city_loyalty: Vec<f64> = Vec::new();
        for (&name, spec) in &rules.improvements {
            if !spec.effects.is_empty() {
                if let Some(&val) = spec.effects.get("city_loyalty") {
                    if val != 0.0 {
                        let id = name.id() as usize;
                        if id >= improvement_city_loyalty.len() {
                            improvement_city_loyalty.resize(id + 1, 0.0);
                        }
                        improvement_city_loyalty[id] = val;
                    }
                }
            }
        }
        let mut building_loyalty_per_turn: Vec<f64> = Vec::new();
        let loyalty_per_turn_name = crate::name!("loyalty_per_turn");
        for (&name, spec) in &rules.buildings {
            if !spec.effects.is_empty() {
                if let Some(val) = spec.effects.get_name(loyalty_per_turn_name) {
                    if val != 0.0 {
                        let id = name.id() as usize;
                        if id >= building_loyalty_per_turn.len() {
                            building_loyalty_per_turn.resize(id + 1, 0.0);
                        }
                        building_loyalty_per_turn[id] = val;
                    }
                }
            }
        }
        let mut district_loyalty: Vec<(f64, f64)> = Vec::new();
        for (&name, spec) in &rules.districts {
            let foreign = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get("foreign_continent_loyalty")
                    .copied()
                    .unwrap_or(0.0)
            };
            if spec.loyalty != 0.0 || foreign != 0.0 {
                let id = name.id() as usize;
                if id >= district_loyalty.len() {
                    district_loyalty.resize(id + 1, (0.0, 0.0));
                }
                district_loyalty[id] = (spec.loyalty, foreign);
            }
        }
        Self {
            terrain_flags,
            impassable_feature,
            known_resources,
            gated_resources,
            strategic_resources,
            improvement_city_loyalty,
            building_loyalty_per_turn,
            district_loyalty,
        }
    }
}

#[derive(Default)]
pub(in crate::game) struct PublicCityRatesCache {
    initialized: bool,
    rules_ptr: usize,
    last_write_chain: u64,
    max_fallout_until: u32,
    entries: Vec<Option<PublicCityRatesEntry>>,
}

type CachedAmenitySnapshot = (Vec<(u32, i64)>, BTreeMap<u32, i64>);

#[derive(Clone, Copy)]
struct OwnerRatesStamp {
    stamp: u64,
    player_fast_key: u64,
    player_stamp: u64,
    cities_gen_key: u64,
    cities_stamp: u64,
    garrison_key: u64,
    garrison_stamp: u64,
}

struct PublicCityRatesEntry {
    stamps: OwnerRatesStamp,
    city_yields: Vec<(u32, crate::rules::Yields)>,
    amenities: Option<CachedAmenitySnapshot>,
}

#[derive(Default)]
struct ViewRatesContext {
    global_stamp: u64,
    chinguetti_suzerains: Vec<usize>,
    suzerain_of_minor: Vec<Option<usize>>,
    suzerained_stamp: Vec<StampMix>,
    at_war_any: Vec<bool>,
    at_war_stamp: Vec<StampMix>,
    deals_stamp: Vec<StampMix>,
    routes_stamp: Vec<StampMix>,
    has_outgoing_route: Vec<bool>,
    gov_policy_hash: Vec<Option<u64>>,
}

#[inline]
fn public_rate_audit_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CIVVIS_PUBLIC_RATE_AUDIT").is_some_and(|v| !v.is_empty() && v != "0")
    })
}

#[derive(Clone, Copy)]
struct StampMix(u64);

impl StampMix {
    #[inline]
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    #[inline]
    fn u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn usize(&mut self, v: usize) {
        self.u64(v as u64);
    }

    #[inline]
    fn bool(&mut self, v: bool) {
        self.u64(u64::from(v));
    }

    #[inline]
    fn pos(&mut self, p: Pos) {
        self.u64(((p.0 as u32 as u64) << 32) | (p.1 as u32 as u64));
    }

    #[inline]
    fn bytes(&mut self, s: &[u8]) {
        self.usize(s.len());
        let (chunks, rem) = s.as_chunks::<8>();
        for chunk in chunks {
            self.u64(u64::from_le_bytes(*chunk));
        }
        if !rem.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rem.len()].copy_from_slice(rem);
            self.u64(u64::from_le_bytes(tail));
        }
    }

    #[inline]
    fn finish(self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x
    }
}

#[derive(Default)]
struct FrontierScratch {
    seen: Vec<u8>,
    touched: Vec<usize>,
    land_edge: Vec<usize>,
    sea_edge: Vec<usize>,
    next: Vec<usize>,
}

thread_local! {
    static FRONTIER_SCRATCH: RefCell<FrontierScratch> = RefCell::new(FrontierScratch::default());
    static VIEW_RATES_CTX: RefCell<ViewRatesContext> = RefCell::new(ViewRatesContext::default());
}

impl ViewRatesContext {
    fn populate(&mut self, game: &Game, global_stamp: u64) {
        let n = game.players.len();
        self.global_stamp = global_stamp;
        self.chinguetti_suzerains.clear();
        self.suzerain_of_minor.clear();
        self.suzerain_of_minor.resize(n, None);
        self.suzerained_stamp.clear();
        self.suzerained_stamp.resize(n, StampMix::new(0xdead_0004));
        self.at_war_any.clear();
        self.at_war_any.resize(n, false);
        self.at_war_stamp.clear();
        self.at_war_stamp.resize(n, StampMix::new(0xdead_0003));
        self.deals_stamp.clear();
        self.deals_stamp.resize(n, StampMix::new(0xdead_0005));
        self.routes_stamp.clear();
        self.routes_stamp.resize(n, StampMix::new(0xdead_0006));
        self.has_outgoing_route.clear();
        self.has_outgoing_route.resize(n, false);
        self.gov_policy_hash.clear();
        self.gov_policy_hash.resize(n, None);

        for p in game.players.iter() {
            if p.is_minor && !p.is_barbarian {
                if let Some(s) = game.suzerain_of(p.id) {
                    self.suzerain_of_minor[p.id] = Some(s);
                    if p.alive {
                        if s < n {
                            self.suzerained_stamp[s].usize(p.id);
                        }
                        if p.civ == "Chinguetti" && !self.chinguetti_suzerains.contains(&s) {
                            self.chinguetti_suzerains.push(s);
                        }
                    }
                }
            }
        }

        if !game.at_war.is_empty() {
            for &(a, b) in &game.at_war {
                if a < n {
                    self.at_war_stamp[a].usize(a);
                    self.at_war_stamp[a].usize(b);
                }
                if b < n && b != a {
                    self.at_war_stamp[b].usize(a);
                    self.at_war_stamp[b].usize(b);
                }
                if a < n && b < n && a != b {
                    let pa = &game.players[a];
                    let pb = &game.players[b];
                    if pa.alive
                        && !pa.is_barbarian
                        && pb.alive
                        && !pb.is_barbarian
                        && (pa.team.is_none() || pa.team != pb.team)
                    {
                        self.at_war_any[a] = true;
                        self.at_war_any[b] = true;
                    }
                }
            }
        }

        for deal in &game.active_trade_deals {
            if deal.ends <= game.turn {
                continue;
            }
            let mut dh = StampMix::new(0x6465_616c_3031);
            dh.u64(u64::from(deal.id));
            dh.usize(deal.from);
            dh.usize(deal.to);
            dh.usize(deal.offer.resources.len());
            for (res, &amt) in &deal.offer.resources {
                dh.bytes(res.as_bytes());
                dh.u64(amt as i64 as u64);
            }
            dh.usize(deal.request.resources.len());
            for (res, &amt) in &deal.request.resources {
                dh.bytes(res.as_bytes());
                dh.u64(amt as i64 as u64);
            }
            let df = dh.finish();
            if deal.from < n {
                self.deals_stamp[deal.from].u64(df);
            }
            if deal.to < n && deal.to != deal.from {
                self.deals_stamp[deal.to].u64(df);
            }
        }

        if !game.routes.is_empty() {
            for r in &game.routes {
                let orig_owner = game.cities.get(&r.origin).map(|c| c.owner);
                let dest_city = game.cities.get(&r.dest);
                let dest_owner = dest_city.map(|c| c.owner);
                if let Some(oo) = orig_owner {
                    if oo < n {
                        self.has_outgoing_route[oo] = true;
                    }
                }
                let t0 = Some(r.owner);
                let t1 = orig_owner.filter(|&o| o != r.owner);
                let t2 = dest_owner.filter(|&o| o != r.owner && Some(o) != orig_owner);
                let mut bh = StampMix::new(0x726f_7574_6531);
                bh.u64(u64::from(r.origin));
                bh.u64(u64::from(r.dest));
                bh.usize(r.owner);
                bh.u64(u64::from(r.ends));
                let base_h = bh.finish();
                let owner_gov_h = if (t1.is_some() || t2.is_some()) && r.owner < n {
                    *self.gov_policy_hash[r.owner].get_or_insert_with(|| {
                        let mut gh = StampMix::new(0x676f_7670_3031);
                        game.hash_player_gov_and_policies(&mut gh, r.owner);
                        gh.finish()
                    })
                } else {
                    0
                };
                let dest_h = if let Some(dc) = dest_city {
                    if [t0, t1, t2].into_iter().flatten().any(|p| p != dc.owner) {
                        let mut dh = StampMix::new(0x6465_7374_3031);
                        dh.u64(u64::from(dc.id));
                        dh.usize(dc.owner);
                        dh.pos(dc.pos);
                        dh.usize(dc.owned_tiles.len());
                        dh.bool(dc.encampment_pillaged);
                        dh.u64(dc.great_person_foreign_route_gold.to_bits());
                        dh.usize(dc.districts.len());
                        for (&d, &dpos) in &dc.districts {
                            dh.u64(u64::from(d.id()));
                            dh.pos(dpos);
                            dh.bool(game.map.get(dpos).is_some_and(|t| t.pillaged));
                        }
                        if !dc.wonders.is_empty() {
                            dh.usize(dc.wonders.len());
                            for (&w, &wpos) in &dc.wonders {
                                dh.u64(u64::from(w.id()));
                                dh.pos(wpos);
                            }
                        }
                        dh.finish()
                    } else {
                        0
                    }
                } else {
                    0
                };
                for p in [t0, t1, t2].into_iter().flatten() {
                    if p >= n {
                        continue;
                    }
                    self.routes_stamp[p].u64(base_h);
                    if r.owner != p {
                        self.routes_stamp[p].u64(owner_gov_h);
                    }
                    if dest_owner.is_some_and(|do_| do_ != p) {
                        self.routes_stamp[p].u64(dest_h);
                    }
                }
            }
            if self.has_outgoing_route.iter().any(|&b| b) {
                let loc_stamp = game.cities.location_stamp();
                for (has_out, stamp) in self
                    .has_outgoing_route
                    .iter()
                    .zip(self.routes_stamp.iter_mut())
                {
                    if *has_out {
                        stamp.u64(loc_stamp);
                    }
                }
            }
        }
    }

    #[inline]
    fn need_follower_counts(&self, game: &Game, other: usize) -> bool {
        if self.chinguetti_suzerains.contains(&other) {
            return true;
        }
        let player = &game.players[other];
        if player.alliances.is_empty() {
            return false;
        }
        game.alliance_partner(other, "religious", 3).is_some()
            || (!self.chinguetti_suzerains.is_empty()
                && game
                    .alliance_partner(other, "economic", 3)
                    .is_some_and(|partner| self.chinguetti_suzerains.contains(&partner)))
    }
}

#[inline]
fn with_rules_terrain_flags<R>(rules: &Rules, f: impl FnOnce(&[u8], &[bool]) -> R) -> R {
    let cached = TerrainFlagsTable::get(rules);
    f(&cached.terrain_flags, &cached.impassable_feature)
}

/// A grid visits positions in the same order as the map of sightings.
/// Walk past each earlier coordinate once. The border pass can ask about an
/// earlier position again, so a backwards query uses the original lookup
/// and leaves the forward walk in place.
fn tile_memory_reader_from_memory<'a>(
    memory: &'a TileMemory,
) -> impl FnMut(&Pos) -> Option<&'a RememberedTile> {
    let mut entries = memory.iter();
    let mut next = entries.next();
    let mut last = None;
    move |pos| {
        if last.is_some_and(|previous| *pos < previous) {
            return memory.get(pos);
        }
        last = Some(*pos);
        while let Some((key, value)) = next {
            if key >= pos {
                return (key == pos).then_some(value);
            }
            next = entries.next();
        }
        None
    }
}

fn tile_memory_reader<'a, T>(memory: &'a BTreeMap<Pos, T>) -> impl FnMut(&Pos) -> Option<&'a T> {
    let mut entries = memory.iter();
    let mut next = entries.next();
    let mut last = None;
    move |pos| {
        if last.is_some_and(|previous| *pos < previous) {
            return memory.get(pos);
        }
        last = Some(*pos);
        while let Some((key, value)) = next {
            if key >= pos {
                return (key == pos).then_some(value);
            }
            next = entries.next();
        }
        None
    }
}

impl Game {
    /// `rules` plus the synthetic unknown terrain the decision view needs.
    /// Every seat builds a view every turn, and adding that one terrain to a
    /// private copy deep-cloned the whole ruleset each time. A replaced
    /// ruleset is a different `Arc`, and the reference held here makes
    /// `Arc::make_mut` copy the source rather than edit it in place, so a
    /// changed ruleset can never be served from this cell.
    fn rules_with_unknown_terrain(&self) -> Arc<Rules> {
        let mut cached = self.view_rules.borrow_mut();
        if let Some((source, derived)) = cached.as_ref() {
            if Arc::ptr_eq(source, &self.rules) {
                return Arc::clone(derived);
            }
        }
        let mut derived = (*self.rules).clone();
        derived.enable_unknown_terrain();
        let derived = Arc::new(derived);
        *cached = Some((Arc::clone(&self.rules), Arc::clone(&derived)));
        derived
    }

    /// A disposable decision board. Hidden terrain uses the same explicit
    /// unknown/prior representation as the Civilization VI mirror. Last-seen
    /// cities and terrain come from the observer's memory, not today's world.
    pub fn player_decision_view(&self, pid: usize) -> Self {
        // The authoritative board is only read here. Share one memo for
        // the seat's sight, its loyalty and the met cities' yield readings.
        let _memo = self.query_memo();
        let bits = self.player_vision_frame(pid);
        self.decision_view_with_sight(pid, &GridSight::new(&self.map.tiles, &bits))
    }

    fn decision_view_with_sight(&self, pid: usize, visible: &impl SightSet) -> Self {
        let (mut view, foreign_spaceports) = self.player_decision_view_inner(pid, visible);
        // Espionage checks the city's districts, not just its map tiles.
        // Restore only pads already on the redacted map with a known parent
        // city. Neither a hidden city nor a pad under unexplored fog is read.
        if !foreign_spaceports.is_empty() {
            let spaceport = crate::name!("spaceport");
            let mut invalidated_rivals: Vec<(u32, usize)> = Vec::new();
            for (cid, pos) in foreign_spaceports {
                if let Some(city) = view.cities.get_mut(&cid) {
                    let had = city
                        .districts
                        .iter()
                        .any(|(d, p)| *d == spaceport && *p == pos);
                    city.districts.insert(spaceport, pos);
                    if !had {
                        invalidated_rivals.push((city.id, city.owner));
                    }
                }
            }
            if !invalidated_rivals.is_empty() {
                let mut rival = view.query_memo.rival_yields.borrow_mut();
                for (cid, owner) in invalidated_rivals {
                    rival.yields.remove(&cid);
                    rival.plans.remove(&cid);
                    rival.luxuries.remove(&owner);
                }
            }
        }
        view
    }

    fn player_decision_view_inner(
        &self,
        pid: usize,
        visible: &impl SightSet,
    ) -> (Self, Vec<(u32, Pos)>) {
        let viewers = self.visibility_viewers(pid);
        // What each hex was last seen as across every viewer's memory: the
        // newest sighting, a later viewer winning a tie. With one viewer —
        // every seat with no team-mate or sharing ally — that is the seat's
        // own memory, read in place; with several, references into theirs.
        // It used to be a fresh map of copies of every remembered tile, built
        // for each of the 2,000-odd views a gene-screen game builds, though
        // the view copies only the tiles it does not see.
        let merged: Option<BTreeMap<Pos, (u32, &RememberedTile)>> =
            (viewers.len() > 1).then(|| {
                let mut tiles = BTreeMap::new();
                for &viewer in &viewers {
                    let memory = &self.players[viewer].remembered_tiles;
                    for (pos, tile) in memory.iter() {
                        let stamp = memory.seen_turn(pos);
                        if tiles.get(pos).is_none_or(|(old, _)| stamp >= *old) {
                            tiles.insert(*pos, (stamp, tile));
                        }
                    }
                }
                tiles
            });
        let mut personal = tile_memory_reader_from_memory(&self.players[pid].remembered_tiles);
        let mut shared = merged.as_ref().map(tile_memory_reader);
        let mut known = |pos: &Pos| -> Option<&RememberedTile> {
            match &mut shared {
                Some(read) => read(pos).map(|(_, tile)| *tile),
                None => personal(pos),
            }
        };
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let mut locked_stack = [crate::name!("unknown"); 16];
        let mut locked_len = 0usize;
        let mut locked_overflow: Vec<Name> = Vec::new();
        let tech_civic_bits = self.player_tech_civic_bits(pid);
        for &(name, tech, civic) in &tf_table.gated_resources {
            if !self.unlocked_with_bits(pid, tech_civic_bits, &tech, &civic) {
                if locked_len < locked_stack.len() {
                    locked_stack[locked_len] = name;
                    locked_len += 1;
                } else {
                    locked_overflow.push(name);
                }
            }
        }
        let any_hidden_res = locked_len > 0;
        let locked_slice = &locked_stack[..locked_len];
        let known_resources = &tf_table.known_resources;
        let resource_hidden = |r: Name| {
            !known_resources
                .get(r.id() as usize)
                .copied()
                .unwrap_or(false)
                || locked_slice.contains(&r)
                || (!locked_overflow.is_empty() && locked_overflow.contains(&r))
        };
        let mut remembered = BTreeMap::new();
        for &viewer in &viewers {
            for (id, city) in &self.players[viewer].remembered_cities {
                if city.owner == pid || visible.sees_tile(city.pos) {
                    continue;
                }
                if remembered
                    .get(id)
                    .is_none_or(|old: &RememberedCity| city.seen_turn >= old.seen_turn)
                {
                    remembered.insert(*id, city.clone());
                }
            }
        }
        for city in self
            .cities
            .values()
            .filter(|c| c.owner != pid && visible.sees_tile(c.pos))
        {
            remembered.insert(city.id, self.remember_city_for_viewer(city, pid, visible));
        }
        // A fort can be seen while its center stays under fog.
        for memory in remembered.values_mut() {
            self.refresh_defending_district_memory(memory, visible);
        }
        let mut view = self.clone();
        view.observed_settlement_loyalty = self
            .observed_settlement_loyalty
            .as_ref()
            .filter(|reading| reading.player == pid)
            .cloned();
        view.rules = self.rules_with_unknown_terrain();
        // The chooser exposes which pantheons remain available, including
        // those taken by unmet civilizations, without exposing their owners.
        if self
            .players
            .iter()
            .filter_map(|p| p.pantheon.as_deref())
            .any(|p| !view.blocked_pantheons.contains(&Name::new(p)))
        {
            Arc::make_mut(&mut view.blocked_pantheons).extend(
                self.players
                    .iter()
                    .filter_map(|p| p.pantheon.as_deref())
                    .map(Name::new),
            );
        }
        // Redacting into a fresh tile buffer preserves tile order without
        // first memmoving the entire shared `Arc<Vec<Tile>>` via `make_mut`
        // only to overwrite every non-visible tile.
        let mut tile_wonders: Vec<Name> = Vec::new();
        let (mut unknown_indices, mut known_indices, mut owned_tiles) =
            VIEW_INDEX_SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut()));
        unknown_indices.clear();
        known_indices.clear();
        owned_tiles.clear();
        let unknown_terrain = crate::name!("unknown");
        let src_tiles = self.map.tiles.values().as_slice();
        let mut new_tiles = Vec::with_capacity(src_tiles.len());
        for (index, src) in src_tiles.iter().enumerate() {
            if let Some(wonder) = src.wonder {
                tile_wonders.push(wonder);
            }
            let pos = src.pos;
            if visible.sees_index(index, pos) {
                let mut tile = *src;
                // Strategic resources below our discovery technology must not
                // become visible merely because the model knows their type.
                if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                    tile.resource = None;
                }
                if tile.owner_city.is_some() {
                    owned_tiles.push((index, true, None));
                }
                known_indices.push(index);
                new_tiles.push(tile);
            } else if let Some(known) = known(&pos) {
                let mut tile = known.tile;
                if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                    tile.resource = None;
                }
                if tile.owner_city.is_some() {
                    owned_tiles.push((index, false, known.owner));
                }
                known_indices.push(index);
                new_tiles.push(tile);
            } else {
                let mut tile = Tile::new(pos);
                tile.terrain = unknown_terrain;
                unknown_indices.push(index);
                new_tiles.push(tile);
                // A probe is an assumption, never knowledge of hidden terrain.
            }
        }
        view.map.tiles.replace_tiles_in_order(new_tiles);
        {
            let mut kept_units: crate::idmap::IdMap<Arc<Unit>> = crate::idmap::IdMap::new();
            for (&id, unit_arc) in self.units.0.iter() {
                if unit_arc.owner == pid {
                    kept_units.insert(id, Arc::clone(unit_arc));
                } else if visible.sees_tile(unit_arc.pos) && self.unit_visible_to(id, pid) {
                    let mut unit = (**unit_arc).clone();
                    // Seeing a unit is not access to its owner's investment ledger,
                    // training infrastructure, levy expiry, or hidden escort handle.
                    unit.damage_dealt = 0;
                    unit.production_cost = 0.0;
                    unit.xp_bonus_pct = 0.0;
                    unit.free_upkeep = false;
                    unit.extra_first_promotion = false;
                    unit.linked_to = None;
                    unit.levied_from = None;
                    unit.levied_until = 0;
                    kept_units.insert(id, Arc::new(unit));
                }
            }
            view.units = Units::from_shared_map(kept_units);
        }
        let own_cities = self.player_city_ids(pid);
        // Hold one memo on the immutable authoritative board across the
        // loyalty sweep, public empire reads, and final own/rival yield
        // calibration so `self.city_yields` derived for loyalty is reused
        // verbatim and empire-wide luxury/regional tables are computed once.
        let _self_memo = self.query_memo();
        let use_rates_cache = self.can_use_public_city_rates_cache();
        let rates_ctx = use_rates_cache.then(|| {
            let fallout_active = self.sync_public_city_rates_tiles();
            let gs = self.public_city_rates_global_stamp(fallout_active);
            let mut ctx = VIEW_RATES_CTX.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            ctx.populate(self, gs);
            ctx
        });
        let own_cache_stamp = if let Some(ctx) = rates_ctx.as_ref() {
            if !own_cities.is_empty() {
                let (stamps, hit) = self.resolve_owner_rates_stamp(pid, ctx);
                let seeded = hit && self.preseed_own_city_cache(pid, stamps.stamp);
                (!seeded).then_some(stamps)
            } else {
                None
            }
        } else {
            None
        };
        // Owners can read their city's total loyalty rate even when the
        // population producing its pressure is outside their observations.
        // Capture that readback before removing hidden cities and rival data.
        let loyalty_ctx = (!own_cities.is_empty()).then(|| self.loyalty_empire_ctx(pid));
        view.observed_city_loyalty_per_turn = Arc::new(
            own_cities
                .iter()
                .map(|id| {
                    (
                        *id,
                        self.city_loyalty_per_turn_with_ctx(&self.cities[id], loyalty_ctx.as_ref()),
                    )
                })
                .collect(),
        );
        view.cities.clear();
        for id in &own_cities {
            view.cities.insert(*id, self.cities[id].clone());
        }
        // A finished World Wonder is public. Civilization VI notifies every
        // player (`NOTIFICATION_WONDER_COMPLETED`,
        // Base/Assets/Gameplay/Data/Notifications.xml:233), unmet builders
        // included: "An unmet player has finished building the world wonder
        // {1_WonderName}." (Base/Assets/Text/en_US/Notifications_Text.xml:690)
        // — and the wonder leaves every build list at once. Redacting the
        // builder's city above also redacted that fact, so every wonder
        // standing in an unseen city read as available: the planner ordered
        // it, the authoritative board refused the order, and the city ended
        // its turn with an empty queue and its Production lost. Carry the set,
        // never the owner, on the world-unique block the live bridge fills
        // from the host's own "no location anywhere" answer.
        if self
            .cities
            .values()
            .flat_map(|city| city.wonders.keys().copied())
            .chain(tile_wonders.iter().copied())
            .any(|wonder| !view.host_unavailable_wonders.contains(&wonder))
        {
            let built_anywhere = self
                .cities
                .values()
                .flat_map(|city| city.wonders.keys().copied())
                .chain(tile_wonders);
            Arc::make_mut(&mut view.host_unavailable_wonders).extend(built_anywhere);
        }
        let mut has_view_city = vec![false; self.players.len()];
        for city in remembered.values() {
            if city.owner < has_view_city.len() {
                has_view_city[city.owner] = true;
            }
            view.cities.insert(city.id, public_city(city));
            Arc::make_mut(&mut view.observed_city_max_wall_hp).insert(city.id, city.wall_max);
            if visible.sees_tile(city.pos) {
                Arc::make_mut(&mut view.observed_city_strength)
                    .insert(city.id, self.city_strength(city.id));
            }
        }
        // Only revealed map placements enter a foreign city's public roster,
        // and a visible border does not disclose its hidden city's location.
        // Fuse both passes and capture foreign spaceports for post-calibration
        // espionage visibility.
        let spaceport = crate::name!("spaceport");
        let encampment = crate::name!("encampment");
        let mut foreign_spaceports: Vec<(u32, Pos)> = Vec::new();
        let mut unseen_major_borders: Vec<Pos> = Vec::new();
        let mut closed_borders: Vec<Pos> = Vec::new();
        if !owned_tiles.is_empty() {
            let tiles = view.map.tiles.tiles_mut_slice();
            for &(tile_idx, is_seen, remembered_owner) in &owned_tiles {
                let tile = &mut tiles[tile_idx];
                let Some(cid) = tile.owner_city else {
                    continue;
                };
                if let Some(city) = view.cities.get(&cid) {
                    if city.owner != pid {
                        if let Some(kind) = tile.district {
                            if kind == spaceport {
                                foreign_spaceports.push((cid, tile.pos));
                            }
                            if self.district_has_defenses(kind)
                                && !self.district_is_family(kind, encampment)
                            {
                                if let Some(city_mut) = view.cities.get_mut(&cid) {
                                    city_mut.districts.insert(kind, tile.pos);
                                }
                            }
                        }
                    }
                } else {
                    let owner = if is_seen {
                        self.cities.get(&cid).map(|c| c.owner)
                    } else {
                        remembered_owner
                    };
                    tile.owner_city = None;
                    if let Some(owner) = owner.filter(|owner| *owner != pid) {
                        if !self.players[owner].is_minor && !self.players[owner].is_barbarian {
                            unseen_major_borders.push(tile.pos);
                        }
                        if !self.is_at_war(pid, owner) && !self.has_open_borders(pid, owner) {
                            closed_borders.push(tile.pos);
                        }
                    }
                }
            }
        }
        if !unseen_major_borders.is_empty() || !closed_borders.is_empty() {
            let host = Arc::make_mut(&mut view.host);
            host.unseen_major_borders.extend(unseen_major_borders);
            host.closed_borders.extend(closed_borders);
        }
        let foreign: Vec<_> = view
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && (!city.districts.is_empty() || !city.defending_districts.is_empty())
            })
            .map(|city| city.id)
            .collect();
        for cid in foreign {
            view.restore_other_defending_districts(cid);
        }
        let n_players = view.players.len();
        let mut city_counts = vec![0usize; n_players];
        for city in self.cities.values() {
            if city.owner < n_players {
                city_counts[city.owner] += 1;
            }
        }
        let met_minors: Vec<usize> = self
            .players
            .iter()
            .filter(|minor| minor.is_minor && !minor.is_barbarian && self.has_met(pid, minor.id))
            .map(|minor| minor.id)
            .collect();
        let host = Arc::make_mut(&mut view.host);
        host.unseen_city_owners.extend(
            self.cities
                .values()
                .filter(|city| {
                    self.has_met(pid, city.owner)
                        && !view
                            .cities
                            .get(&city.id)
                            .is_some_and(|seen| seen.owner == city.owner)
                })
                .map(|city| city.owner),
        );
        let obs_military = Arc::make_mut(&mut host.observed_military_power);
        let obs_score = Arc::make_mut(&mut host.observed_score);
        let obs_public = Arc::make_mut(&mut host.observed_public_empire_stats);
        for (other, &city_count) in city_counts.iter().enumerate() {
            if other == pid {
                continue;
            }
            let source = &self.players[other];
            let known = self.has_met(pid, other) || source.is_barbarian;
            let mut player = Player::new(
                other,
                if known { &source.civ } else { CIV_NAMES[0] },
                source.is_minor,
            );
            player.is_barbarian = source.is_barbarian;
            player.is_free_city = source.is_free_city;
            // The religion overview is global. Preserve its public founding
            // and belief pool while an unmet founder's civilization stays
            // anonymous, as LiveMirror::apply_player_religion does.
            player.religion = source.religion.clone();
            player.religion_beliefs = source.religion_beliefs.clone();
            if known {
                player.alive = source.alive;
                player.team = source.team;
                player.government = source.government.clone();
                player.borders_enforced = Some(self.enforces_borders(other));
                player.gold = source.gold;
                player.gold_per_turn = source.gold_per_turn;
                player.age = source.age.clone();
                player.pantheon = source.pantheon.clone();
                // The city-state panel exposes effective delegations (shipped
                // CityStates.lua:1458, GetTokensReceived), including Amani.
                // Rival governors stay private; copying raw placements would
                // erase their public bonus, invent ties and lose derived wars.
                // Enumerate minors: Puppeteer can contribute without a raw row.
                if !met_minors.is_empty()
                    && (!source.envoys.is_empty() || !source.governor_roster.is_empty())
                {
                    player.envoys = met_minors
                        .iter()
                        .filter_map(|&minor| {
                            let count = self.envoys_at(other, minor);
                            (count > 0).then_some((minor, count))
                        })
                        .collect();
                }
                player.dvp = source.dvp;
                player.diplomatic_favor = source.diplomatic_favor;
                // The victory panel exposes tourist counts, not the exact
                // hidden accumulators behind their next threshold. Counts
                // are provided through observed_public_empire_stats below.
                player.science_projects = source.science_projects.clone();
                player.exoplanet_distance = source.exoplanet_distance;
                // These are bilateral facts known by the observing party.
                if let Some(&until) = source.friends_until.get(&pid) {
                    player.friends_until.insert(pid, until);
                }
                if let Some(&until) = source.open_borders_until.get(&pid) {
                    player.open_borders_until.insert(pid, until);
                }
                if let Some(alliance) = source.alliances.get(&pid) {
                    player.alliances.insert(pid, alliance.clone());
                }
            }
            // Not `view.players[other] = player`, which copies the seat it
            // is about to overwrite. See `Players::replace`.
            view.players.replace(other, player);
            if known {
                obs_military.insert(other, self.military_power(other));
                obs_score.insert(other, self.score(other));
                obs_public.insert(
                    other,
                    ObservedPublicEmpireStats {
                        city_count: self
                            .observed_public_empire_stats
                            .get(&other)
                            .and_then(|stats| stats.city_count)
                            .or(Some(city_count)),
                        techs: Some(source.techs.len()),
                        tech_era: Some(self.player_tech_era(other)),
                        civics: Some(source.civics.len()),
                        foreign_tourists: Some(self.foreign_tourists(other).max(0) as usize),
                        domestic_tourists: Some(self.domestic_tourists(other).max(0) as usize),
                        science_victory_points: Some(self.science_victory_points(other)),
                        science_victory_points_needed: Some(
                            self.science_victory_points_needed(other),
                        ),
                        science_victory_points_per_turn: Some(self.exoplanet_speed(other)),
                        ..Default::default()
                    },
                );
            }
        }
        view.spies.retain(|_, spy| spy.owner == pid);
        view.routes.retain(|route| route.owner == pid);
        view.pending_deals
            .retain(|deal| deal.from == pid || deal.to == pid);
        view.active_trade_deals
            .retain(|deal| deal.from == pid || deal.to == pid);
        view.at_war.retain(|(a, b)| {
            *a == pid || *b == pid || (self.has_met(pid, *a) && self.has_met(pid, *b))
        });
        view.wars.clear();
        view.chronicle.concluded_wars = Default::default();
        view.chronicle.siege = Default::default();
        view.chronicle.unit_move_trails = Default::default();
        view.chronicle.nuclear_strikes = Default::default();
        view.barb_camps.retain(|pos, _| visible.sees_tile(*pos));
        for cooldown in view.barb_camps.values_mut() {
            // A visible camp does not disclose its next spawn countdown.
            *cooldown = 0;
        }
        view.barb_naval_camps.retain(|pos| visible.sees_tile(*pos));
        view.barb_camp_guards.clear();
        view.barb_scout_homes.clear();
        view.barb_raider_homes.clear();
        view.barb_scout_targets.clear();
        view.barb_camp_targets.clear();
        view.barb_alerted_until.clear();
        view.peace_treaties
            .retain(|(a, b), _| *a == pid || *b == pid);
        if let Some(congress) = view.congress.as_mut() {
            for resolution in &mut congress.resolutions {
                resolution.ballots.retain(|seat, _| *seat == pid);
            }
        }
        view.next_deal_id = view
            .pending_deals
            .iter()
            .map(|d| d.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        view.storms.clear();
        view.droughts.clear();
        view.fires.clear();
        view.log = Default::default();
        view.chronicle.events = Vec::new().into();
        // A simulator's future random stream is not observable in the game.
        view.seed = (self.turn as u64).wrapping_mul(0x9e3779b9) ^ pid as u64;
        view.rng = Rng::new(view.seed);
        // IDs are opaque execution handles. Preserve the allocator so actions
        // referring to a city founded earlier in this plan remain replayable.
        view.occ.clear();
        for unit in view.units.values() {
            view.occ.push(&view.map.tiles, unit.pos, unit.id);
        }
        view.city_by_pos.clear();
        for city in view.cities.values() {
            view.city_by_pos.insert(&view.map.tiles, city.pos, city.id);
        }
        // Unrevealed resources are hidden even on remembered terrain. Scan only
        // remembered resource tiles read-only first, and redact into a sparse
        // overlay without deep-cloning the underlying BTreeMap.
        if any_hidden_res
            && self.players[pid]
                .remembered_tiles
                .has_hidden_resource(resource_hidden)
        {
            view.players[pid]
                .remembered_tiles
                .redact_resources(resource_hidden);
        }
        view.grow_decision_view_frontier(6, &known_indices, &unknown_indices);
        VIEW_INDEX_SCRATCH.with(|s| {
            *s.borrow_mut() = (unknown_indices, known_indices, owned_tiles);
        });
        // Own gross strategic income is public (shipped Gathering Storm
        // TopPanel_Expansion2.lua:50-64), even when a source's infrastructure
        // is redacted. Preserve the reading, not foreign owned-tile ledgers.
        // Reconcile against the raw model: an inherited host adjustment may
        // already clamp to zero and cannot safely be adjusted a second time.
        // The modeled part remains live for own improvement counterfactuals.
        let strategic_income = tf_table
            .strategic_resources
            .iter()
            .map(|&resource| {
                (
                    resource,
                    self.strategic_resource_rate(pid, resource.as_str())
                        - view.modeled_strategic_resource_rate(pid, resource.as_str()),
                )
            })
            .collect();
        view.observed_strategic_income_adjustments =
            Arc::new(BTreeMap::from([(pid, strategic_income)]));
        // The player can read actual yields in its city panels even when a
        // modifier depends on off-screen infrastructure. Preserve that reading
        // as a correction, just as the live mirror does, without revealing the
        // hidden infrastructure that caused it.
        //
        // A city's modelled yields read only that city's own correction
        // (`city_yields_inner`), and each met rival's public science/culture
        // reads only that rival's cities (`player_yield_extras_inner(..., false)`),
        // so both the own-city readings and every met rival's public rates can
        // share one memo on `view` (and one on `self`) before any correction is
        // written. That computes luxury allocations, national parks, regional
        // slots, and suzerains once per view instead of once per met rival.
        let met_others: Vec<usize> = (0..view.players.len())
            .filter(|&other| other != pid && self.has_met(pid, other))
            .collect();
        // Populate `view`'s kept city yields, citizen plans, and luxury splits
        // during this mandatory calibration sweep so `ViewYieldKeeping::begin`
        // can reuse them instead of re-deriving every city on pass one.
        let carry_yields = view.current == pid;
        if carry_yields {
            view.keep_rival_yields(true);
            view.keep_own_yields(true);
        }
        let (modeled_own, modeled_others) = {
            let _memo = view.query_memo();
            let own: Vec<(u32, crate::rules::Yields)> = own_cities
                .iter()
                .map(|id| (*id, view.city_yields(*id)))
                .collect();
            let others: Vec<(usize, (f64, f64))> = met_others
                .iter()
                .map(|&other| {
                    let rate = if has_view_city[other] {
                        view.public_science_and_culture(other)
                    } else {
                        let extras = view.player_yield_extras_inner(other, false);
                        (extras.science, extras.culture)
                    };
                    (other, rate)
                })
                .collect();
            (own, others)
        };
        let (observed_own, observed_others, rival_religions) = {
            let _memo = self.query_memo();
            let own: Vec<crate::rules::Yields> = modeled_own
                .iter()
                .map(|(id, _)| self.city_yields(*id))
                .collect();
            if let Some(own_stamp) = own_cache_stamp {
                self.store_own_city_cache(pid, own_stamp, &own_cities, &own);
            }
            let others: Vec<(f64, f64)> = if !met_others.is_empty() {
                if let Some(ctx) = rates_ctx.as_ref() {
                    met_others
                        .iter()
                        .map(|&other| self.public_science_and_culture_cached(other, ctx))
                        .collect()
                } else {
                    met_others
                        .iter()
                        .map(|&other| self.public_science_and_culture(other))
                        .collect()
                }
            } else {
                Vec::new()
            };
            let religions: Vec<Option<String>> = met_others
                .iter()
                .map(|&other| self.majority_religion_of(other).map(str::to_string))
                .collect();
            (own, others, religions)
        };
        if let Some(ctx) = rates_ctx {
            VIEW_RATES_CTX.with(|cell| {
                *cell.borrow_mut() = ctx;
            });
        }
        drop(_self_memo);
        for ((id, modeled), observed) in modeled_own.into_iter().zip(observed_own) {
            let had_prior = view.observed_city_yield_adjustments.contains_key(&id);
            let applied = {
                let correction = Arc::make_mut(&mut view.observed_city_yield_adjustments)
                    .entry(id)
                    .or_default();
                correction.food += observed.food - modeled.food;
                correction.production += observed.production - modeled.production;
                correction.science += observed.science - modeled.science;
                correction.culture += observed.culture - modeled.culture;
                correction.gold += observed.gold - modeled.gold;
                correction.faith += observed.faith - modeled.faith;
                *correction
            };
            if carry_yields {
                let mut own = view.query_memo.own_yields.borrow_mut();
                if !had_prior {
                    let mut adjusted = modeled;
                    adjusted.add(applied);
                    own.yields.insert(id, adjusted);
                } else {
                    own.yields.remove(&id);
                }
            }
        }
        for (((other, (modeled_science, modeled_culture)), (science, culture)), religion) in
            modeled_others
                .into_iter()
                .zip(observed_others)
                .zip(rival_religions)
        {
            let correction = Arc::make_mut(&mut view.observed_yield_adjustments)
                .entry(other)
                .or_default();
            correction.science += science - modeled_science;
            correction.culture += culture - modeled_culture;
            if let Some(religion) = religion {
                Arc::make_mut(&mut view.observed_majority_religion).insert(other, religion);
            }
        }
        view.set_fog_memory(false);
        if carry_yields {
            // Pause keeping until the caller opts in (`ViewYieldKeeping::begin`),
            // while keeping the calibrated yields, citizen plans, and luxury splits.
            view.query_memo.keeps_rival_yields.set(false);
            view.query_memo.keeps_own_yields.set(false);
        }
        (view, foreign_spaceports)
    }

    /// A met rival's two public rates. Keep the same order on both boards
    /// and return only the two columns that the observer can read.
    fn public_science_and_culture(&self, pid: usize) -> (f64, f64) {
        let _memo = self.query_memo();
        let extras = self.player_yield_extras_inner(pid, false);
        let (mut science, mut culture) = (extras.science, extras.culture);
        for cid in self.player_city_ids(pid) {
            let yields = self.city_yields(cid);
            science += yields.science;
            culture += yields.culture;
        }
        (science, culture)
    }

    #[inline]
    fn can_use_public_city_rates_cache(&self) -> bool {
        !self.is_arena()
            && !self.query_memo.policy_reads_on.get()
            && self.observed_city_yield_adjustments.is_empty()
            && self.observed_city_amenity_adjustments.is_empty()
            && self.observed_city_housing_adjustments.is_empty()
            && self.observed_tile_yield_adjustments.is_empty()
            && self.observed_city_worked_tiles.is_empty()
            && self.observed_city_specialists.is_empty()
            && self.observed_city_palaces.is_empty()
            && self.observed_route_yields.is_empty()
            && self.observed_route_posts.is_empty()
            && self.observed_incoming_route_deltas.is_empty()
            && self.observed_great_work_housing.is_none()
            && self.observed_appeal.is_empty()
            && self.observed_fresh_water.is_empty()
    }

    /// Reconcile `query_memo.public_city_rates` with tile writes since the last
    /// check, invalidating only affected owners for ordinary local writes.
    /// Returns whether any fallout tile or nuclear strike can expire on `self.turn`.
    fn sync_public_city_rates_tiles(&self) -> bool {
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let cur_chain = self.map.tiles.write_chain();
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if !cache.initialized || cache.rules_ptr != rules_ptr {
            cache.entries.clear();
            cache.rules_ptr = rules_ptr;
            cache.last_write_chain = cur_chain;
            cache.max_fallout_until = self
                .map
                .tiles
                .values()
                .map(|t| t.fallout_until)
                .max()
                .unwrap_or(0);
            cache.initialized = true;
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        }
        if cache.last_write_chain == cur_chain {
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        }
        let Some(written) = self.map.tiles.writes_since(cache.last_write_chain) else {
            cache.entries.clear();
            cache.last_write_chain = cur_chain;
            cache.max_fallout_until = self
                .map
                .tiles
                .values()
                .map(|t| t.fallout_until)
                .max()
                .unwrap_or(0);
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        };
        cache.last_write_chain = cur_chain;
        let feitoria = crate::name!("feitoria");
        let monopolies_mode = self.game_mode("monopolies");
        let mut any_cached = cache.entries.iter().any(Option::is_some);
        for pos in written {
            let Some(tile) = self.map.get(pos) else {
                cache.entries.clear();
                any_cached = false;
                continue;
            };
            if tile.fallout_until > cache.max_fallout_until {
                cache.max_fallout_until = tile.fallout_until;
            }
            if !any_cached {
                continue;
            }
            let owner_city_obj = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            let owner_is_minor = owner_city_obj.is_some_and(|c| self.players[c.owner].is_minor);
            let non_bonus_resource = tile.resource.is_some_and(|r| {
                self.rules
                    .resources
                    .get_interned(r)
                    .is_some_and(|s| s.class != "bonus")
            });
            let global_impact = owner_is_minor
                || tile.wonder.is_some()
                || tile.submerged
                || tile.improvement == Some(feitoria)
                || tile.feature.is_some_and(|f| {
                    self.rules
                        .features
                        .get_interned(f)
                        .is_some_and(|s| s.impassable)
                })
                || (monopolies_mode && non_bonus_resource);
            if global_impact {
                cache.entries.clear();
                any_cached = false;
                continue;
            }
            if let Some(cid) = tile.owner_city {
                if let Some(city) = owner_city_obj {
                    let owner = city.owner;
                    if let Some(slot) = cache.entries.get_mut(owner) {
                        *slot = None;
                    }
                    if non_bonus_resource {
                        for deal in &self.active_trade_deals {
                            if deal.ends > self.turn {
                                if deal.from == owner {
                                    if let Some(slot) = cache.entries.get_mut(deal.to) {
                                        *slot = None;
                                    }
                                } else if deal.to == owner {
                                    if let Some(slot) = cache.entries.get_mut(deal.from) {
                                        *slot = None;
                                    }
                                }
                            }
                        }
                    }
                }
                for route in &self.routes {
                    if route.dest == cid {
                        if let Some(slot) = cache.entries.get_mut(route.owner) {
                            *slot = None;
                        }
                    }
                }
            }
            for (other, slot) in cache.entries.iter_mut().enumerate() {
                if slot.is_none() {
                    continue;
                }
                let nearby = self.cities.with_ids_for_owner(other, |cids| {
                    cids.iter()
                        .any(|cid| self.wdist(self.cities[cid].pos, pos) <= 5)
                });
                if nearby {
                    *slot = None;
                }
            }
        }
        cache.max_fallout_until >= self.turn || !self.chronicle.nuclear_strikes.is_empty()
    }

    fn public_city_rates_global_stamp(&self, fallout_active: bool) -> u64 {
        let mut h = StampMix::new(0x7075_626c_6963_3031);
        h.usize(self.world_era);
        for eff in &self.active_congress_effects {
            if eff.expires > self.turn {
                h.bytes(eff.resolution.as_bytes());
                h.bytes(eff.outcome.as_bytes());
                h.bytes(eff.target.as_bytes());
            }
        }
        h.u64(0xdead_0002);
        h.usize(self.active_emergencies.len());
        for em in &self.active_emergencies {
            h.u64(u64::from(em.id));
            h.bytes(em.kind.as_bytes());
            h.usize(em.target);
            h.bool(em.ends > self.turn);
        }
        h.usize(self.players.len());
        h.bool(self.plays_to_the_last_civ());
        for p in self.players.iter() {
            h.bool(p.alive);
            h.bool(p.is_minor);
            h.bool(p.is_barbarian);
            h.bool(p.is_free_city);
            h.u64(p.team.map_or(u64::MAX, |t| t as u64));
            if let Some(rel) = p.religion.as_deref() {
                h.bytes(rel.as_bytes());
            } else {
                h.u64(0);
            }
            h.u64(p.holy_city.map_or(u64::MAX, u64::from));
            h.usize(p.religion_beliefs.len());
            for &b in &p.religion_beliefs {
                h.u64(u64::from(b.id()));
            }
        }
        h.bool(
            self.ai_late_science_pct.is_some_and(|_| {
                self.turn >= self.standard_duration(AI_LATE_SCIENCE_FROM_STANDARD)
            }),
        );
        h.usize(self.game_modes.len());
        h.bool(self.game_mode("monopolies"));
        if fallout_active {
            h.u64(u64::from(self.turn));
        }
        h.finish()
    }

    fn hash_player_gov_and_policies(&self, h: &mut StampMix, pid: usize) {
        let p = &self.players[pid];
        h.bool(p.anarchy_turns > 0);
        if let Some(gov) = p.government.as_deref() {
            h.bytes(gov.as_bytes());
        } else {
            h.u64(0);
        }
        h.usize(p.policies.len());
        for &card in &p.policies {
            h.u64(u64::from(card.id()));
        }
        h.usize(p.attached_modifiers.len());
        for m in &p.attached_modifiers {
            h.bytes(m.as_bytes());
        }
    }

    fn public_city_rates_player_fast_key(&self, other: usize) -> u64 {
        let mut h = StampMix::new(0x7066_6b65_7931);
        h.usize(other);
        h.u64(self.players.seat_epoch(other).unwrap_or(u64::MAX));
        let player = &self.players[other];
        let rules = player.counters.rules();
        if let Some(&until) = rules.get("warlords_throne_until") {
            h.bool(until >= self.turn as i64);
        }
        if !player.governor_roster.is_empty() {
            for (&gname, state) in &player.governor_roster {
                h.u64(u64::from(gname.id()));
                h.bool(self.turn >= state.disabled_until);
                h.u64(
                    self.established_roster_governor(other, gname, state)
                        .map_or(u64::MAX, u64::from),
                );
            }
        }
        if !player.alliances.is_empty() {
            for (&partner, alliance) in &player.alliances {
                let active = alliance.ends > self.turn;
                h.usize(partner);
                h.bool(active);
                if active {
                    h.u64(self.players.seat_epoch(partner).unwrap_or(u64::MAX));
                }
            }
        }
        h.finish()
    }

    fn public_city_rates_player_stamp(&self, other: usize) -> u64 {
        let mut h = StampMix::new(0x7073_7461_6d70);
        let player = &self.players[other];
        h.bytes(player.civ.as_bytes());
        h.bool(player.alive);
        h.bool(player.is_minor);
        h.bool(player.is_barbarian);
        h.bool(player.is_free_city);
        h.usize(player.techs.len());
        for &t in &player.techs {
            h.u64(u64::from(t.id()));
        }
        h.usize(player.civics.len());
        for &c in &player.civics {
            h.u64(u64::from(c.id()));
        }
        self.hash_player_gov_and_policies(&mut h, other);
        h.bytes(player.age.as_bytes());
        h.usize(player.dedications.len());
        for d in &player.dedications {
            h.bytes(d.as_bytes());
        }
        if let Some(pan) = player.pantheon.as_deref() {
            h.bytes(pan.as_bytes());
        } else {
            h.u64(0);
        }
        if let Some(soc) = player.secret_society.as_deref() {
            h.bytes(soc.as_bytes());
        } else {
            h.u64(0);
        }
        h.usize(player.envoys.len());
        for &(m, cnt) in &player.envoys {
            h.usize(m);
            h.u64(cnt as u64);
        }
        if player.mass_driver_site.is_some()
            || player.mass_driver_ore.is_some()
            || player.mass_driver_shots != 0
        {
            if let Some(pos) = player.mass_driver_site {
                h.pos(pos);
            } else {
                h.u64(u64::MAX);
            }
            h.u64(
                player
                    .mass_driver_ore
                    .map_or(u64::MAX, |n| u64::from(n.id())),
            );
            h.u64(player.mass_driver_shots as u64);
        }
        h.u64(0xdead_0005);
        h.u64(self.war_weariness_amenity_loss(other) as u64);
        h.u64(player.bankruptcy_amenity_penalty as u64);
        h.u64(player.citizen_food_bias.to_bits());
        h.usize(player.city_directives.len());
        for (&cid, dir) in &player.city_directives {
            h.u64(u64::from(cid));
            h.u64(dir.emphasis.food.to_bits());
            h.u64(dir.emphasis.production.to_bits());
            h.u64(dir.emphasis.gold.to_bits());
            h.u64(dir.emphasis.science.to_bits());
            h.u64(dir.emphasis.culture.to_bits());
            h.u64(dir.emphasis.faith.to_bits());
            h.bytes(dir.role.as_str().as_bytes());
            h.u64(dir.pressure.to_bits());
            h.bool(dir.halt_growth);
        }
        h.usize(player.citizen_locks.len());
        for (&cid, locks) in &player.citizen_locks {
            h.u64(u64::from(cid));
            h.usize(locks.len());
            for &pos in locks {
                h.pos(pos);
            }
        }
        h.usize(player.specialist_locks.len());
        for (&cid, locks) in &player.specialist_locks {
            h.u64(u64::from(cid));
            h.usize(locks.len());
            for (dist, &cnt) in locks {
                h.bytes(dist.as_bytes());
                h.usize(cnt);
            }
        }
        h.usize(player.citizen_focus.len());
        for (&cid, focus) in &player.citizen_focus {
            h.u64(u64::from(cid));
            h.u64(focus.food.to_bits());
            h.u64(focus.production.to_bits());
            h.u64(focus.gold.to_bits());
            h.u64(focus.science.to_bits());
            h.u64(focus.culture.to_bits());
            h.u64(focus.faith.to_bits());
        }
        h.usize(player.city_power.len());
        for (&cid, &pwr) in &player.city_power {
            h.u64(u64::from(cid));
            h.u64(pwr.to_bits());
        }
        h.usize(player.great_people.len().min(15));
        h.usize(player.gp_claimed.len());
        for (kind, &cnt) in &player.gp_claimed {
            h.bytes(kind.as_bytes());
            h.u64(cnt as u64);
        }
        h.usize(player.great_work_pieces.len());
        for piece in &player.great_work_pieces {
            h.bytes(piece.kind.as_bytes());
            h.usize(piece.era);
            h.bytes(piece.creator.as_bytes());
        }
        let rule_counters = player.counters.rules();
        h.usize(rule_counters.len());
        for (k, &v) in rule_counters {
            if k.starts_with("royal_society_city:") {
                continue;
            }
            h.bytes(k.as_bytes());
            if k == "warlords_throne_until" {
                h.bool(v >= self.turn as i64);
            } else {
                h.u64(v as u64);
            }
        }

        h.usize(player.governors.len());
        for &cid in &player.governors {
            h.u64(u64::from(cid));
        }
        h.usize(player.governor_roster.len());
        for (&gname, state) in &player.governor_roster {
            h.u64(u64::from(gname.id()));
            h.u64(state.city.map_or(u64::MAX, u64::from));
            h.bool(self.turn >= state.disabled_until);
            h.u64(
                self.established_roster_governor(other, gname, state)
                    .map_or(u64::MAX, u64::from),
            );
            h.usize(state.promotions.len());
            for promo in &state.promotions {
                h.bytes(promo.as_bytes());
            }
        }
        h.usize(player.alliances.len());
        for (&partner, alliance) in &player.alliances {
            h.usize(partner);
            h.bytes(alliance.kind.as_bytes());
            let active = alliance.ends > self.turn;
            h.bool(active);
            h.u64(alliance.level as i64 as u64);
            if active {
                if let Some(rel) = self.players[partner].religion.as_deref() {
                    h.bytes(rel.as_bytes());
                } else {
                    h.u64(0);
                }
                self.hash_player_gov_and_policies(&mut h, partner);
            }
        }
        h.finish()
    }

    fn public_city_rates_cities_stamp(&self, other: usize, need_follower_counts: bool) -> u64 {
        let mut h = StampMix::new(0x6369_7479_3031);
        let settler_name = crate::name!("settler");
        self.cities.with_ids_for_owner(other, |cids| {
            h.usize(cids.len());
            for &cid in cids {
                let c = &self.cities[&cid];
                h.u64(u64::from(c.id));
                h.pos(c.pos);
                h.u64(c.pop as i64 as u64);
                // `city.food` is only read by `city_citizen_plan` when training a Settler.
                if matches!(c.queue.first(), Some(Item::Unit { unit }) if *unit == settler_name) {
                    h.u64(c.food.to_bits());
                }
                h.u64(Self::loyalty_yield_mult(c.loyalty).to_bits());
                h.bool(c.loyalty >= 100.0 - f64::EPSILON);
                h.u64(c.occupied_from.map_or(u64::MAX, |o| o as u64));
                h.bool(c.is_capital);
                h.usize(c.original_owner);
                h.usize(c.owned_tiles.len());
                h.bool(c.encampment_pillaged);
                h.u64(u64::from(c.reactor_age));
                h.u64(c.great_person_foreign_route_gold.to_bits());

                h.usize(c.buildings.len());
                for &b in &c.buildings {
                    h.u64(u64::from(b.id()));
                }
                h.usize(c.pillaged_buildings.len());
                for &b in &c.pillaged_buildings {
                    h.u64(u64::from(b.id()));
                }
                h.usize(c.building_eras.len());
                for (&b, &era) in &c.building_eras {
                    h.u64(u64::from(b.id()));
                    h.usize(era);
                }
                h.usize(c.districts.len());
                for (&d, &dpos) in &c.districts {
                    h.u64(u64::from(d.id()));
                    h.pos(dpos);
                }
                h.usize(c.wonders.len());
                for (&w, &wpos) in &c.wonders {
                    h.u64(u64::from(w.id()));
                    h.pos(wpos);
                }
                h.usize(c.products.len());
                for prod in &c.products {
                    h.bytes(prod.as_bytes());
                }
                if need_follower_counts {
                    h.u64(c.atheist_pressure.to_bits());
                    h.usize(c.pressure.len());
                    for (rel, amt) in &c.pressure {
                        h.bytes(rel.as_bytes());
                        h.u64(amt.to_bits());
                    }
                } else if let Some(rel) = self.city_religion(c) {
                    h.bytes(rel.as_bytes());
                } else {
                    h.u64(0);
                }
                match c.queue.first() {
                    None => h.u64(0),
                    Some(Item::Formation { unit, formation }) => {
                        h.u64(1);
                        h.u64(u64::from(unit.id()));
                        h.u64(u64::from(*formation));
                    }
                    Some(Item::Unit { unit }) => {
                        h.u64(2);
                        h.u64(u64::from(unit.id()));
                    }
                    Some(Item::Building { building }) => {
                        h.u64(3);
                        h.u64(u64::from(building.id()));
                    }
                    Some(Item::District { district, pos }) => {
                        h.u64(4);
                        h.u64(u64::from(district.id()));
                        h.pos(*pos);
                    }
                    Some(Item::Wonder { wonder, pos }) => {
                        h.u64(5);
                        h.u64(u64::from(wonder.id()));
                        h.pos(*pos);
                    }
                    Some(Item::Repair { repair, pos }) => {
                        h.u64(6);
                        h.u64(u64::from(repair.id()));
                        h.pos(*pos);
                    }
                    Some(Item::Project { project }) => {
                        h.u64(7);
                        h.u64(u64::from(project.id()));
                    }
                    Some(Item::Product { product }) => {
                        h.u64(8);
                        h.u64(u64::from(product.id()));
                    }
                }
            }
        });
        h.finish()
    }

    fn public_city_rates_garrison_stamp(&self, other: usize) -> u64 {
        let mut h = StampMix::new(0x6761_7272_3031);
        self.cities.with_ids_for_owner(other, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                let has_garrison = self.unit_ids_at(c.pos).iter().any(|id| {
                    let u = &self.units[id];
                    u.owner == other && self.rules.units[u.kind].class == "military"
                });
                h.bool(has_garrison);
            }
        });
        h.finish()
    }

    fn combine_owner_rates_stamp(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
        player_stamp: u64,
        cities_stamp: u64,
        garrison_stamp: u64,
    ) -> u64 {
        let mut h = StampMix::new(ctx.global_stamp);
        h.usize(other);
        let handicap = self.handicap_yield_pct(other);
        h.u64(handicap.food.to_bits());
        h.u64(handicap.production.to_bits());
        h.u64(handicap.gold.to_bits());
        h.u64(handicap.science.to_bits());
        h.u64(handicap.culture.to_bits());
        h.u64(handicap.faith.to_bits());
        let suzerain = ctx.suzerain_of_minor[other];
        h.u64(suzerain.map_or(u64::MAX, |s| s as u64));
        let at_war_any = ctx.at_war_any[other] || suzerain.is_some_and(|s| ctx.at_war_any[s]);
        h.bool(at_war_any);
        h.u64(ctx.at_war_stamp[other].finish());
        if let Some(s) = suzerain {
            h.u64(ctx.at_war_stamp[s].finish());
        }
        h.u64(ctx.suzerained_stamp[other].finish());
        h.u64(ctx.deals_stamp[other].finish());
        h.u64(ctx.routes_stamp[other].finish());
        h.u64(player_stamp);
        h.u64(cities_stamp);
        h.u64(garrison_stamp);
        h.finish()
    }

    fn resolve_owner_rates_stamp(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
    ) -> (OwnerRatesStamp, bool) {
        let player_fast_key = self.public_city_rates_player_fast_key(other);
        let need_follower_counts = ctx.need_follower_counts(self, other);
        let mut cgk = StampMix::new(0x6367_6b31);
        cgk.u64(self.cities.generation());
        cgk.bool(need_follower_counts);
        let cities_gen_key = cgk.finish();
        let mut gk = StampMix::new(0x676b_3031);
        gk.u64(self.cities.generation());
        gk.u64(self.units.sight_epoch());
        let garrison_key = gk.finish();

        let prev = {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .entries
                .get(other)
                .and_then(Option::as_ref)
                .map(|e| e.stamps)
        };

        let player_stamp = match prev {
            Some(p) if p.player_fast_key == player_fast_key => p.player_stamp,
            _ => self.public_city_rates_player_stamp(other),
        };
        let cities_stamp = match prev {
            Some(p) if p.cities_gen_key == cities_gen_key => p.cities_stamp,
            _ => self.public_city_rates_cities_stamp(other, need_follower_counts),
        };
        let garrison_stamp = match prev {
            Some(p) if p.garrison_key == garrison_key => p.garrison_stamp,
            _ => self.public_city_rates_garrison_stamp(other),
        };
        let stamp =
            self.combine_owner_rates_stamp(other, ctx, player_stamp, cities_stamp, garrison_stamp);
        let resolved = OwnerRatesStamp {
            stamp,
            player_fast_key,
            player_stamp,
            cities_gen_key,
            cities_stamp,
            garrison_key,
            garrison_stamp,
        };
        let hit = prev.is_some_and(|p| p.stamp == stamp);
        if hit {
            let prev = prev.unwrap();
            if prev.player_fast_key != player_fast_key
                || prev.cities_gen_key != cities_gen_key
                || prev.garrison_key != garrison_key
            {
                let mut cache = self.query_memo.public_city_rates.borrow_mut();
                if let Some(Some(entry)) = cache.entries.get_mut(other) {
                    entry.stamps = resolved;
                }
            }
        }
        (resolved, hit)
    }

    fn preseed_own_city_cache(&self, pid: usize, stamp: u64) -> bool {
        let cached = {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .entries
                .get(pid)
                .and_then(Option::as_ref)
                .filter(|entry| entry.stamps.stamp == stamp && entry.amenities.is_some())
                .map(|entry| (entry.city_yields.clone(), entry.amenities.clone().unwrap()))
        };
        let Some((city_yields, (local_amenities, lux_alloc))) = cached else {
            return false;
        };
        if public_rate_audit_enabled() {
            let fresh_lux = self.luxury_amenity_allocations_uncached(pid);
            assert_eq!(
                lux_alloc, fresh_lux,
                "CIVVIS_PUBLIC_RATE_AUDIT own lux_alloc mismatch on turn {} for seat {}",
                self.turn, pid
            );
            for &(cid, local_am) in &local_amenities {
                let fresh_am = self.city_local_amenities_uncached(&self.cities[&cid]);
                assert_eq!(
                    local_am, fresh_am,
                    "CIVVIS_PUBLIC_RATE_AUDIT own local_amenities mismatch on turn {} city {}",
                    self.turn, cid
                );
            }
            for &(cid, y) in &city_yields {
                let fresh_y = self.city_yields_uncached(cid);
                assert_eq!(
                    (
                        y.food.to_bits(),
                        y.production.to_bits(),
                        y.gold.to_bits(),
                        y.science.to_bits(),
                        y.culture.to_bits(),
                        y.faith.to_bits(),
                    ),
                    (
                        fresh_y.food.to_bits(),
                        fresh_y.production.to_bits(),
                        fresh_y.gold.to_bits(),
                        fresh_y.science.to_bits(),
                        fresh_y.culture.to_bits(),
                        fresh_y.faith.to_bits(),
                    ),
                    "CIVVIS_PUBLIC_RATE_AUDIT own city_yields mismatch on turn {} city {}",
                    self.turn,
                    cid
                );
            }
        }
        if let Some(map) = self.query_memo.yields.borrow_mut().as_mut() {
            for &(cid, y) in &city_yields {
                map.insert(cid, y);
            }
        }
        if let Some(map) = self.query_memo.amenities.borrow_mut().as_mut() {
            for &(cid, am) in &local_amenities {
                map.insert(cid, am);
            }
        }
        if let Some(map) = self.query_memo.lux_alloc.borrow_mut().as_mut() {
            map.insert(pid, lux_alloc);
        }
        true
    }

    fn capture_memo_amenities(
        &self,
        owner: usize,
        city_yields: &[(u32, crate::rules::Yields)],
    ) -> Option<CachedAmenitySnapshot> {
        let lux_alloc = self
            .query_memo
            .lux_alloc
            .borrow()
            .as_ref()
            .and_then(|m| m.get(&owner).cloned())?;
        let am_borrow = self.query_memo.amenities.borrow();
        let am_map = am_borrow.as_ref()?;
        let mut locals = Vec::with_capacity(city_yields.len());
        for &(cid, _) in city_yields {
            let &val = am_map.get(&cid)?;
            locals.push((cid, val));
        }
        Some((locals, lux_alloc))
    }

    fn store_own_city_cache(
        &self,
        pid: usize,
        stamps: OwnerRatesStamp,
        own_cities: &[u32],
        own_yields: &[crate::rules::Yields],
    ) {
        let city_yields: Vec<(u32, crate::rules::Yields)> = own_cities
            .iter()
            .copied()
            .zip(own_yields.iter().copied())
            .collect();
        let amenities = self.capture_memo_amenities(pid, &city_yields);
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if cache.entries.len() <= pid {
            cache.entries.resize_with(pid + 1, || None);
        }
        cache.entries[pid] = Some(PublicCityRatesEntry {
            stamps,
            city_yields,
            amenities,
        });
    }

    fn public_science_and_culture_cached(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
    ) -> (f64, f64) {
        if self.cities.with_ids_for_owner(other, <[u32]>::is_empty) {
            let extras = self.player_yield_extras_inner(other, false);
            return (extras.science, extras.culture);
        }
        let (stamps, is_hit) = self.resolve_owner_rates_stamp(other, ctx);
        if is_hit {
            let cached = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .entries
                    .get(other)
                    .and_then(Option::as_ref)
                    .filter(|entry| entry.stamps.stamp == stamps.stamp)
                    .map(|entry| {
                        let extras = self.player_yield_extras_inner(other, false);
                        let (mut science, mut culture) = (extras.science, extras.culture);
                        for &(_, y) in &entry.city_yields {
                            science += y.science;
                            culture += y.culture;
                        }
                        (science, culture)
                    })
            };
            if let Some(cached) = cached {
                if public_rate_audit_enabled() {
                    let fresh = self.public_science_and_culture(other);
                    assert_eq!(
                        (cached.0.to_bits(), cached.1.to_bits()),
                        (fresh.0.to_bits(), fresh.1.to_bits()),
                        "CIVVIS_PUBLIC_RATE_AUDIT mismatch on turn {} for owner {}: cached={:?} fresh={:?}",
                        self.turn,
                        other,
                        cached,
                        fresh,
                    );
                }
                return cached;
            }
        }
        let city_yields: Vec<(u32, crate::rules::Yields)> =
            self.cities.with_ids_for_owner(other, |cids| {
                cids.iter()
                    .map(|&cid| (cid, self.city_yields(cid)))
                    .collect()
            });
        let extras = self.player_yield_extras_inner(other, false);
        let (mut science, mut culture) = (extras.science, extras.culture);
        for &(_, y) in &city_yields {
            science += y.science;
            culture += y.culture;
        }
        let amenities = self.capture_memo_amenities(other, &city_yields);
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if cache.entries.len() <= other {
            cache.entries.resize_with(other + 1, || None);
        }
        cache.entries[other] = Some(PublicCityRatesEntry {
            stamps,
            city_yields,
            amenities,
        });
        (science, culture)
    }

    pub(super) fn begin_turn_rate_audit_enabled() -> bool {
        public_rate_audit_enabled()
    }

    pub(super) fn cached_owner_city_science_culture_sums(&self, other: usize) -> (f64, f64) {
        if self.cities.with_ids_for_owner(other, <[u32]>::is_empty) {
            return (0.0, 0.0);
        }
        let has_entry = self.can_use_public_city_rates_cache()
            && self
                .query_memo
                .public_city_rates
                .borrow()
                .entries
                .get(other)
                .is_some_and(Option::is_some);
        if has_entry {
            let fallout_active = self.sync_public_city_rates_tiles();
            let gs = self.public_city_rates_global_stamp(fallout_active);
            let mut ctx = VIEW_RATES_CTX.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            ctx.populate(self, gs);
            let (stamps, is_hit) = self.resolve_owner_rates_stamp(other, &ctx);
            VIEW_RATES_CTX.with(|cell| {
                *cell.borrow_mut() = ctx;
            });
            if is_hit {
                let hit = {
                    let cache = self.query_memo.public_city_rates.borrow();
                    cache
                        .entries
                        .get(other)
                        .and_then(Option::as_ref)
                        .filter(|entry| entry.stamps.stamp == stamps.stamp)
                        .map(|entry| {
                            let (mut sci, mut cul) = (0.0, 0.0);
                            for &(_, y) in &entry.city_yields {
                                sci += y.science;
                                cul += y.culture;
                            }
                            (sci, cul)
                        })
                };
                if let Some(sums) = hit {
                    if public_rate_audit_enabled() {
                        let fresh = self.cities.with_ids_for_owner(other, |cids| {
                            let (mut sci, mut cul) = (0.0, 0.0);
                            for &cid in cids {
                                let y = self.city_yields_uncached(cid);
                                sci += y.science;
                                cul += y.culture;
                            }
                            (sci, cul)
                        });
                        assert_eq!(
                            (sums.0.to_bits(), sums.1.to_bits()),
                            (fresh.0.to_bits(), fresh.1.to_bits()),
                            "CIVVIS_PUBLIC_RATE_AUDIT alliance city sums mismatch on turn {} for owner {}",
                            self.turn,
                            other
                        );
                    }
                    return sums;
                }
            }
        }
        let _memo = self.query_memo();
        self.cities.with_ids_for_owner(other, |cids| {
            let (mut sci, mut cul) = (0.0, 0.0);
            for &cid in cids {
                let y = self.city_yields(cid);
                sci += y.science;
                cul += y.culture;
            }
            (sci, cul)
        })
    }

    /// Domain-specific exploration priors, derived only from known terrain.
    ///
    /// Every decision view ends with this, and a seat builds up to three
    /// views a turn, so it runs a few thousand times a game. What has been
    /// reached is a table in the map's own order, one flag a tile: it used
    /// to be an ordered set of positions, filled with every known tile of
    /// the domain and then searched once for every neighbour the flood
    /// looked at, twice a call, and that was 2.5% of a gene-screen game
    /// (`docs/SIMULATOR_PERFORMANCE.md`, 2026-11-15).
    ///
    /// The indexed walk must preserve even the writes that end up changing
    /// nothing. A query can depend on the order of those writes as well as
    /// on the final terrain. The ordered-set test compares both.
    pub fn grow_player_frontier(&mut self, depth: u32) {
        self.grow_player_frontier_inner(depth, true);
    }

    /// Fast frontier flood for freshly redacted decision views.
    ///
    /// Every unknown tile starts with `assumed_traversable = false` and
    /// `assumed_navigable = false`, so we short-circuit when no unknown tiles
    /// remain, seed step 1 directly from the unknown tiles bordering known
    /// land/passable-sea (avoiding walking thousands of interior known tiles
    /// and avoiding no-op write-log entries on known tiles), and only touch
    /// `unknown` tiles that actually receive a frontier flag.
    fn grow_decision_view_frontier(
        &mut self,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
    ) {
        if depth == 0 || unknown_indices.is_empty() || known_indices.is_empty() {
            return;
        }
        let unknown = crate::name!("unknown");
        let rules = Arc::clone(&self.rules);
        let Some((neighbors, tiles)) = self.map.indexed_tiles_bulk_mut() else {
            return self.grow_frontier_by_position(depth);
        };
        let tile_count = tiles.len();
        FRONTIER_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen.len() < tile_count {
                scratch.seen.resize(tile_count, 0);
            }
            scratch.land_edge.clear();
            scratch.sea_edge.clear();
            scratch.next.clear();
            let FrontierScratch {
                seen,
                touched,
                land_edge,
                sea_edge,
                next,
            } = &mut *scratch;
            with_rules_terrain_flags(&rules, |terrain_flags, impassable_feature| {
                if unknown_indices.len() <= known_indices.len() {
                    for &u in unknown_indices {
                        let mut hit_land = false;
                        let mut hit_sea = false;
                        for &nb in neighbors[u].as_slice() {
                            let tile = &tiles[nb as usize];
                            let tf = terrain_flags
                                .get(tile.terrain.id() as usize)
                                .copied()
                                .unwrap_or(0);
                            if tf & VIEW_T_UNKNOWN != 0 {
                                continue;
                            }
                            if tf & VIEW_T_WATER == 0 {
                                hit_land = true;
                                if hit_sea {
                                    break;
                                }
                            } else if tf & VIEW_T_PASSABLE != 0
                                && !tile.feature.is_some_and(|f| {
                                    impassable_feature
                                        .get(f.id() as usize)
                                        .copied()
                                        .unwrap_or(false)
                                })
                            {
                                hit_sea = true;
                                if hit_land {
                                    break;
                                }
                            }
                        }
                        if hit_land || hit_sea {
                            let tile = &mut tiles[u];
                            if seen[u] == 0 {
                                touched.push(u);
                            }
                            if hit_land {
                                tile.assumed_traversable = true;
                                seen[u] |= 1;
                                land_edge.push(u);
                            }
                            if hit_sea {
                                tile.assumed_navigable = true;
                                seen[u] |= 2;
                                sea_edge.push(u);
                            }
                        }
                    }
                } else {
                    for &k in known_indices {
                        let tile = &tiles[k];
                        let tf = terrain_flags
                            .get(tile.terrain.id() as usize)
                            .copied()
                            .unwrap_or(0);
                        if tf & VIEW_T_UNKNOWN != 0 {
                            continue;
                        }
                        let bit = if tf & VIEW_T_WATER == 0 {
                            1u8
                        } else if tf & VIEW_T_PASSABLE != 0
                            && !tile.feature.is_some_and(|f| {
                                impassable_feature
                                    .get(f.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            })
                        {
                            2u8
                        } else {
                            continue;
                        };
                        for &nb in neighbors[k].as_slice() {
                            let nb = nb as usize;
                            if seen[nb] & bit != 0 || tiles[nb].terrain != unknown {
                                continue;
                            }
                            let u_tile = &mut tiles[nb];
                            if seen[nb] == 0 {
                                touched.push(nb);
                            }
                            if bit == 1 {
                                u_tile.assumed_traversable = true;
                                land_edge.push(nb);
                            } else {
                                u_tile.assumed_navigable = true;
                                sea_edge.push(nb);
                            }
                            seen[nb] |= bit;
                        }
                    }
                }
            });
            if depth > 1 && (!land_edge.is_empty() || !sea_edge.is_empty()) {
                for (domain, edge) in [(0usize, land_edge), (1usize, sea_edge)] {
                    if edge.is_empty() {
                        continue;
                    }
                    let bit = 1u8 << domain;
                    for _ in 1..depth {
                        next.clear();
                        for &index in edge.iter() {
                            for &neighbor in neighbors[index].as_slice() {
                                let neighbor = neighbor as usize;
                                if seen[neighbor] & bit != 0 {
                                    continue;
                                }
                                if tiles[neighbor].terrain != unknown {
                                    continue;
                                }
                                let tile = &mut tiles[neighbor];
                                if domain == 0 {
                                    tile.assumed_traversable = true;
                                } else {
                                    tile.assumed_navigable = true;
                                }
                                if seen[neighbor] == 0 {
                                    touched.push(neighbor);
                                }
                                seen[neighbor] |= bit;
                                next.push(neighbor);
                            }
                        }
                        if next.is_empty() {
                            break;
                        }
                        std::mem::swap(edge, next);
                    }
                }
            }
            for idx in touched.drain(..) {
                seen[idx] = 0;
            }
        });
    }

    fn grow_player_frontier_inner(&mut self, depth: u32, reset_unknowns: bool) {
        let unknown = crate::name!("unknown");
        if reset_unknowns {
            for tile in self.map.tiles.values_mut().filter(|t| t.terrain == unknown) {
                tile.assumed_traversable = false;
                tile.assumed_navigable = false;
            }
        }
        if depth == 0 {
            return;
        }
        let rules = Arc::clone(&self.rules);
        let Some((neighbors, mut edits)) = self.map.indexed_edits() else {
            return self.grow_frontier_by_position(depth);
        };
        let tile_count = edits.tiles().len();
        let mut land = Vec::with_capacity(tile_count / 2);
        let mut sea = Vec::with_capacity(tile_count / 2);
        let mut seen = vec![0u8; tile_count];
        with_rules_terrain_flags(&rules, |terrain_flags, impassable_feature| {
            for (index, tile) in edits.tiles().iter().enumerate() {
                let tf = terrain_flags
                    .get(tile.terrain.id() as usize)
                    .copied()
                    .unwrap_or(0);
                if tf & VIEW_T_UNKNOWN != 0 {
                    continue;
                }
                if tf & VIEW_T_WATER == 0 {
                    seen[index] = 1;
                    land.push(index);
                } else if tf & VIEW_T_PASSABLE != 0
                    && !tile.feature.is_some_and(|f| {
                        impassable_feature
                            .get(f.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    })
                {
                    seen[index] = 2;
                    sea.push(index);
                }
            }
        });
        let mut next = Vec::with_capacity(tile_count / 4);
        for (domain, mut edge) in [land, sea].into_iter().enumerate() {
            let bit = 1u8 << domain;
            for _ in 0..depth {
                next.clear();
                for &index in &edge {
                    for &neighbor in neighbors[index].as_slice() {
                        let neighbor = neighbor as usize;
                        if seen[neighbor] & bit != 0 {
                            continue;
                        }
                        // A known tile of the other domain was opened on
                        // every visit, but was never put on the next edge.
                        let tile = edits.open(neighbor);
                        if tile.terrain != unknown {
                            continue;
                        }
                        if domain == 0 {
                            tile.assumed_traversable = true;
                        } else {
                            tile.assumed_navigable = true;
                        }
                        seen[neighbor] |= bit;
                        next.push(neighbor);
                    }
                }
                if next.is_empty() {
                    break;
                }
                std::mem::swap(&mut edge, &mut next);
            }
        }
    }

    /// Replaced topology or grid, or a tile with no matching slot.
    fn grow_frontier_by_position(&mut self, depth: u32) {
        let mut seen = vec![false; self.map.tiles.len()];
        for water in [false, true] {
            seen.fill(false);
            // A tile the grid holds outside its own rectangle has no slot to
            // look a neighbour up by. No map the game builds has one; a
            // hand-built one that does keeps the ordered set for those tiles.
            let mut unslotted: BTreeSet<Pos> = BTreeSet::new();
            let mut edge: Vec<Pos> = Vec::new();
            for (index, tile) in self.map.tiles.values().enumerate() {
                if !self.rules.is_unknown(tile)
                    && self.rules.is_water(tile) == water
                    && (!water || self.rules.is_passable(tile))
                {
                    seen[index] = true;
                    edge.push(tile.pos);
                    if self.map.tiles.index_of(tile.pos) != Some(index) {
                        unslotted.insert(tile.pos);
                    }
                }
            }
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in self.map.neighbors(pos) {
                        let slot = self.map.tiles.index_of(neighbour);
                        let reached = match slot {
                            Some(index) => seen[index],
                            None => unslotted.contains(&neighbour),
                        };
                        if reached {
                            continue;
                        }
                        if let Some(tile) = self.map.tiles.get_mut(&neighbour) {
                            if tile.terrain != "unknown" {
                                continue;
                            }
                            if water {
                                tile.assumed_navigable = true;
                            } else {
                                tile.assumed_traversable = true;
                            }
                            // `get_mut` found the tile, so it has a slot.
                            if let Some(index) = slot {
                                seen[index] = true;
                            }
                            next.push(neighbour);
                        }
                    }
                }
                edge = next;
                if edge.is_empty() {
                    break;
                }
            }
        }
    }

    /// [`Self::grow_player_frontier`] as it was written first, with what has
    /// been reached held in an ordered set of positions. Test-only: it is
    /// what the table is compared against.
    #[cfg(test)]
    pub(crate) fn grow_player_frontier_by_ordered_set(&mut self, depth: u32) {
        for tile in self
            .map
            .tiles
            .values_mut()
            .filter(|t| t.terrain == "unknown")
        {
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
        for water in [false, true] {
            let mut seen: BTreeSet<Pos> = self
                .map
                .tiles
                .values()
                .filter(|t| {
                    !self.rules.is_unknown(t)
                        && self.rules.is_water(t) == water
                        && (!water || self.rules.is_passable(t))
                })
                .map(|t| t.pos)
                .collect();
            let mut edge: Vec<Pos> = seen.iter().copied().collect();
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in self.map.neighbors(pos) {
                        if seen.contains(&neighbour) {
                            continue;
                        }
                        if let Some(tile) = self.map.tiles.get_mut(&neighbour) {
                            if tile.terrain != "unknown" {
                                continue;
                            }
                            if water {
                                tile.assumed_navigable = true;
                            } else {
                                tile.assumed_traversable = true;
                            }
                            seen.insert(neighbour);
                            next.push(neighbour);
                        }
                    }
                }
                edge = next;
                if edge.is_empty() {
                    break;
                }
            }
        }
    }
}

fn public_city(c: &RememberedCity) -> City {
    City {
        id: c.id,
        name: c.name.clone(),
        owner: c.owner,
        pos: c.pos,
        pop: c.pop,
        food: 0.0,
        production: 0.0,
        production_progress: Default::default(),
        strategic_resource_commitments: Default::default(),
        border_culture: 0.0,
        hp: c.hp,
        buildings: Vec::new(),
        products: Vec::new(),
        building_eras: Default::default(),
        pillaged_buildings: Default::default(),
        districts: Default::default(),
        wonders: Default::default(),
        owned_tiles: vec![c.pos],
        queue: Vec::new(),
        original_owner: c.original_owner,
        is_capital: c.is_capital,
        struck: false,
        extra_strikes_used: 0,
        wall_hp: c.wall_hp,
        encampment_hp: c.encampment_hp,
        encampment_wall_hp: c.encampment_wall_hp,
        encampment_struck: false,
        encampment_extra_strikes_used: 0,
        encampment_last_attacked: 0,
        encampment_pillaged: c.encampment_pillaged,
        defending_districts: c.defending_districts.clone(),
        last_attacked: 0,
        pressure: c.religion.iter().map(|r| (r.clone(), 100.0)).collect(),
        atheist_pressure: 0.0,
        loyalty: 100.0,
        free_city_pressure: Default::default(),
        captured_from: c.captured_from,
        religion_next_seen: None,
        occupied_from: c.occupied_from,
        occupation_grievance: None,
        reactor_age: 0,
        great_person_foreign_route_gold: 0.0,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod colonial_war_tests;

#[cfg(test)]
mod envoy_readback_tests;

#[cfg(test)]
mod strategic_income_tests;

#[cfg(test)]
mod public_yield_tests;

#[cfg(test)]
mod public_city_rates_cache_tests {
    use super::*;

    fn assert_view_matches_direct(g: &Game, view: &Game, other: usize) {
        let direct = g.public_science_and_culture(other);
        let modeled = view.public_science_and_culture(other);
        let adj = view.observed_yield_adjustments[&other];
        assert_eq!(adj.science.to_bits(), (direct.0 - modeled.0).to_bits());
        assert_eq!(adj.culture.to_bits(), (direct.1 - modeled.1).to_bits());
    }

    #[test]
    fn public_city_rates_cache_tracks_rival_and_invalidates_cleanly() {
        let mut g = Game::new_full(2, 40, 26, 42, 250, 0, false);
        for pid in 0..2 {
            let settler = *g
                .units
                .keys()
                .find(|id| g.units[id].owner == pid && g.units[id].kind == "settler")
                .expect("starting settler");
            let pos = g.units[&settler].pos;
            g.found_city_for(pid, pos, None);
        }
        g.record_contact(0, 1);

        let v1 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v1, 1);
        let (stamp0, own_has_am, stamp1, rival_has_am) = {
            let cache = g.query_memo.public_city_rates.borrow();
            let e0 = cache
                .entries
                .first()
                .and_then(Option::as_ref)
                .expect("decision view should populate own seat 0 cache entry");
            let e1 = cache
                .entries
                .get(1)
                .and_then(Option::as_ref)
                .expect("decision view should populate rival 1 cache entry");
            (
                e0.stamps.stamp,
                e0.amenities.is_some(),
                e1.stamps.stamp,
                e1.amenities.is_some(),
            )
        };
        assert!(own_has_am, "own cache entry should capture amenities");
        assert!(
            rival_has_am,
            "rival cache entry should also capture amenities for reuse"
        );

        // Seat 1's own view immediately reuses the entry seat 0 populated, bit-identically.
        let v_seat1 = g.player_decision_view(1);
        assert_view_matches_direct(&g, &v_seat1, 0);
        assert_eq!(
            v_seat1.observed_city_loyalty_per_turn[&g.cities.ids_for_owner(1)[0]].to_bits(),
            g.city_loyalty_per_turn(&g.cities[&g.cities.ids_for_owner(1)[0]])
                .to_bits()
        );
        let stamp0_after = g
            .query_memo
            .public_city_rates
            .borrow()
            .entries
            .first()
            .and_then(Option::as_ref)
            .expect("seat 0 remains cached")
            .stamps
            .stamp;
        assert_eq!(stamp0, stamp0_after);

        // Clone starts with an empty cache.
        let cloned = g.clone();
        assert!(cloned
            .query_memo
            .public_city_rates
            .borrow()
            .entries
            .is_empty());

        // Non-yield per-turn churn on rival 1 (gold, faith, research_progress,
        // city food without Settler in queue, passive religious pressure without
        // flipping majority) + unrelated seat 0 edit keep rival 1's exact stamp!
        let c0 = g.cities.ids_for_owner(0)[0];
        let c1 = g.cities.ids_for_owner(1)[0];
        let prev_fast_key1 = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .player_fast_key;
        g.cities.get_mut(&c0).unwrap().pop += 1;
        g.players[1].gold += 50.0;
        g.players[1].faith += 20.0;
        g.players[1].research_progress += 10.0;
        g.cities.get_mut(&c1).unwrap().food += 5.0;
        g.cities
            .get_mut(&c1)
            .unwrap()
            .pressure
            .insert("RelA".to_string(), 10.0);
        let v2 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v2, 1);
        let (stamp2, next_fast_key1) = {
            let cache = g.query_memo.public_city_rates.borrow();
            let e = cache
                .entries
                .get(1)
                .and_then(Option::as_ref)
                .expect("non-yield mutations must keep rival 1 cached");
            (e.stamps.stamp, e.stamps.player_fast_key)
        };
        assert_eq!(stamp1, stamp2);
        assert_ne!(
            prev_fast_key1, next_fast_key1,
            "fast key should refresh on hit after non-yield seat_epoch bump"
        );

        // Yield-relevant mutations on rival 1 (techs, policies, settler food,
        // war state, pop growth, tile edit) DO invalidate and match bit-identically.
        g.players[1].techs.insert(crate::name!("mining"));
        let v_tech = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_tech, 1);
        let stamp_tech = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp2, stamp_tech);

        g.players[1].policies.insert(crate::name!("urban_planning"));
        let v_pol = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_pol, 1);
        let stamp_pol = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_tech, stamp_pol);

        g.cities.get_mut(&c1).unwrap().queue.push(Item::Unit {
            unit: crate::name!("settler"),
        });
        let _ = g.player_decision_view(0);
        let stamp_set1 = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        g.cities.get_mut(&c1).unwrap().food += 3.0;
        let v_set2 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_set2, 1);
        let stamp_set2 = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_set1, stamp_set2);

        g.at_war.insert((0, 1));
        let v_war = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_war, 1);
        let stamp_war = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_set2, stamp_war);

        // Crossing Monument's full-loyalty threshold (100.0 -> 99.5) invalidates
        // even though `loyalty_yield_mult` stays 1.0.
        g.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("monument"));
        g.cities.get_mut(&c1).unwrap().loyalty = 100.0;
        let v_mon_full = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_mon_full, 1);
        let stamp_mon_full = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        g.cities.get_mut(&c1).unwrap().loyalty = 99.5;
        let v_mon_drop = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_mon_drop, 1);
        let stamp_mon_drop = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_mon_full, stamp_mon_drop);

        // Rival 1 pop growth updates the cached reading bit-identically.
        let direct1 = g.public_science_and_culture(1);
        g.cities.get_mut(&c1).unwrap().pop += 2;
        let v3 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v3, 1);
        assert!(g.public_science_and_culture(1).0 > direct1.0);

        // Rival 1 tile edit invalidates rival 1 and recomputes bit-identically.
        let tile_pos = g.cities[&c1]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != g.cities[&c1].pos)
            .expect("rival owned tile");
        g.map.tiles.get_mut(&tile_pos).unwrap().improvement = Some(crate::name!("mine"));
        let v4 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v4, 1);
    }
}
