//! The planning board contains observations, never authoritative hidden state.
//! Keep this inside Game so derived indexes can be rebuilt after redaction.
use super::visibility::{GridSight, SightSet};
use super::*;
use std::cell::RefCell;

type ViewIndexScratch = (Vec<usize>, Vec<usize>);
type DeltaViewScratch = (Vec<usize>, Vec<(usize, Pos, Tile, u8)>);

const DELTA_PATCH_FLIPPED_UNKNOWN: u8 = 1;
const DELTA_PATCH_FRONTIER_DIRTY: u8 = 2;

thread_local! {
    static VIEW_INDEX_SCRATCH: RefCell<ViewIndexScratch> =
        const { RefCell::new((Vec::new(), Vec::new())) };
    static DELTA_VIEW_SCRATCH: RefCell<DeltaViewScratch> =
        const { RefCell::new((Vec::new(), Vec::new())) };
    static VIEW_MEM_SLOT: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

enum RememberedTileSource<'a> {
    Own(&'a TileMemory),
    Merged(&'a BTreeMap<Pos, (u32, &'a RememberedTile)>),
}

pub(super) const VIEW_T_UNKNOWN: u8 = 1;
pub(super) const VIEW_T_WATER: u8 = 2;
pub(super) const VIEW_T_PASSABLE: u8 = 4;

pub(crate) struct TerrainFlagsTable {
    pub(super) terrain_flags: Vec<u8>,
    pub(super) impassable_feature: Vec<bool>,
    pub(super) known_resources: Vec<bool>,
    pub(super) resource_non_bonus: Vec<bool>,
    pub(super) gated_resources: Vec<(Name, Option<Name>, Option<Name>)>,
    pub(super) strategic_resources: Vec<Name>,
    pub(super) improvement_city_loyalty: Vec<f64>,
    pub(super) mission_foreign_continent_loyalty: f64,
    pub(super) building_loyalty_per_turn: Vec<f64>,
    pub(super) district_loyalty: Vec<(f64, f64)>,
    pub(super) unit_is_military: Vec<bool>,
    pub(super) policy_has_garrison_amenity: Vec<bool>,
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
        let mut resource_non_bonus: Vec<bool> = Vec::new();
        let mut gated_resources: Vec<(Name, Option<Name>, Option<Name>)> = Vec::new();
        let mut strategic_resources: Vec<Name> = Vec::new();
        for (&name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= known_resources.len() {
                known_resources.resize(id + 1, false);
            }
            known_resources[id] = true;
            if spec.class != "bonus" {
                if id >= resource_non_bonus.len() {
                    resource_non_bonus.resize(id + 1, false);
                }
                resource_non_bonus[id] = true;
            }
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
        let mission_foreign_continent_loyalty = rules
            .improvements
            .get_interned(crate::name!("mission"))
            .and_then(|spec| spec.effects.get("foreign_continent_city_loyalty").copied())
            .unwrap_or(0.0);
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
        let mut unit_is_military: Vec<bool> = Vec::new();
        for (&name, spec) in &rules.units {
            if spec.class == "military" {
                let id = name.id() as usize;
                if id >= unit_is_military.len() {
                    unit_is_military.resize(id + 1, false);
                }
                unit_is_military[id] = true;
            }
        }
        let mut policy_has_garrison_amenity: Vec<bool> = Vec::new();
        let garrison_amenity = crate::name!("garrison_amenity");
        for (&name, spec) in &rules.policies {
            if !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(garrison_amenity)
                    .is_some_and(|v| v != 0.0)
            {
                let id = name.id() as usize;
                if id >= policy_has_garrison_amenity.len() {
                    policy_has_garrison_amenity.resize(id + 1, false);
                }
                policy_has_garrison_amenity[id] = true;
            }
        }
        Self {
            terrain_flags,
            impassable_feature,
            known_resources,
            resource_non_bonus,
            gated_resources,
            strategic_resources,
            improvement_city_loyalty,
            mission_foreign_continent_loyalty,
            building_loyalty_per_turn,
            district_loyalty,
            unit_is_military,
            policy_has_garrison_amenity,
        }
    }
}

#[derive(Default)]
pub(in crate::game) struct PublicCityRatesCache {
    initialized: bool,
    rules_ptr: usize,
    last_write_chain: u64,
    global_tile_epoch: u64,
    owner_tile_epoch: Vec<u64>,
    max_fallout_until: u32,
    entries: Vec<Option<PublicCityRatesEntry>>,
    view_tiles: Vec<Option<CachedViewTiles>>,
    view_loyalty: Vec<Option<CachedObservedLoyalty>>,
    view_modeled: Vec<Option<CachedViewModeled>>,
    view_rivals: Vec<Vec<Option<CachedRedactedRival>>>,
    rival_public_stats: Vec<Option<CachedRivalPublicStats>>,
}

struct CachedRivalPublicStats {
    rules_ptr: usize,
    turn: u32,
    start_era: usize,
    seat_epoch: u64,
    players_epoch: u64,
    cities_gen: u64,
    score: i64,
    tech_era: usize,
    foreign_tourists: usize,
    domestic_tourists: usize,
    majority_religion: Option<String>,
    mil_rules_ptr: usize,
    mil_vision_epoch: u64,
    mil_observer: usize,
    mil_foreign_epoch: u64,
    mil_seat_epoch: u64,
    military_power: f64,
}

struct CachedRedactedRival {
    rules_ptr: usize,
    known: bool,
    seat_epoch: u64,
    met_minors_hash: u64,
    cities_gen: u64,
    player: Arc<Player>,
}

impl Players {
    /// Replace seat `index` with a pre-allocated redacted `Arc<Player>`,
    /// advancing the roster epochs identically to [`Players::replace`] without
    /// allocating or dropping a fresh `Player` on cache hits.
    #[inline]
    fn replace_arc(&mut self, index: usize, player: Arc<Player>) {
        self.mark_written();
        self.0[index] = (player, self.2);
    }
}

struct CachedViewTiles {
    rules_ptr: usize,
    src_write_chain: u64,
    mem_epoch: u64,
    visible_bits: TileBits,
    locked_resources: Vec<Name>,
    view_cities_owners_stamp: u64,
    diplomacy_borders_stamp: u64,
    unseen_border_cids: Vec<(u32, Option<usize>)>,
    view_tiles: crate::world::TileGrid,
    unknown_indices: Vec<usize>,
    known_indices: Vec<usize>,
    tile_wonders: Vec<Name>,
    tile_wonder_indices: Vec<usize>,
    foreign_spaceports: Vec<(u32, Pos)>,
    foreign_defending_districts: Vec<(u32, Name, Pos)>,
    unseen_major_borders: Vec<Pos>,
    unseen_major_border_indices: Vec<usize>,
    closed_borders: Vec<Pos>,
    closed_border_indices: Vec<usize>,
}

struct CachedObservedLoyalty {
    rules_ptr: usize,
    stamp: u64,
    values: Arc<BTreeMap<u32, f64>>,
}

struct CachedViewOwnModeled {
    rules_ptr: usize,
    stamp: u64,
    modeled_own: Vec<(u32, crate::rules::Yields)>,
    own_kept: Option<(KeptDerivations, u64)>,
}

struct CachedViewRivalModeled {
    rules_ptr: usize,
    stamp: u64,
    rate: (f64, f64),
    city_rates: Vec<(f64, f64)>,
    kept_yields: Vec<(u32, crate::rules::Yields)>,
    kept_plans: Vec<(u32, CitizenPlan)>,
    kept_lux: Option<BTreeMap<u32, i64>>,
    has_kept: bool,
}

#[derive(Default)]
struct CachedViewModeled {
    rules_ptr: usize,
    last_view_tiles_chain: u64,
    own_tile_epoch: u64,
    own: Option<CachedViewOwnModeled>,
    rivals: Vec<Option<CachedViewRivalModeled>>,
}

struct RedactedViewTilesResult {
    tile_wonders: Vec<Name>,
    foreign_spaceports: Vec<PosAndCity>,
    foreign_defending_districts: Vec<(u32, Name, Pos)>,
    unseen_major_borders: Vec<Pos>,
    closed_borders: Vec<Pos>,
    view_tiles_delta: Option<(u64, Vec<Pos>)>,
}

type PosAndCity = (u32, Pos);

struct FreshRedactedViewTiles {
    res: RedactedViewTilesResult,
    unseen_border_cids: Vec<(u32, Option<usize>)>,
    unseen_major_border_indices: Vec<usize>,
    closed_border_indices: Vec<usize>,
    tile_wonder_indices: Vec<usize>,
    unknown_indices: Vec<usize>,
    known_indices: Vec<usize>,
}

type CachedAmenitySnapshot = (Vec<(u32, i64)>, BTreeMap<u32, i64>);
type ViewModeledSweep = (Vec<(u32, crate::rules::Yields)>, Vec<(usize, (f64, f64))>);
type PendingOwnModeled = (
    u64,
    Vec<(u32, crate::rules::Yields)>,
    Option<(KeptDerivations, u64)>,
);

#[derive(Clone, Copy)]
struct OwnerRatesStamp {
    stamp: u64,
    player_fast_key: u64,
    player_stamp: u64,
    need_garrison: bool,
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
    land_edge: Vec<usize>,
    sea_edge: Vec<usize>,
    next: Vec<usize>,
    affected_unknown: Vec<usize>,
    search_unknown: Vec<usize>,
    bfs_cur: Vec<usize>,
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
#[cfg(test)]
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
        {
            let cached = self.view_rules.borrow();
            if let Some((source, derived)) = cached.as_ref() {
                if Arc::ptr_eq(source, &self.rules) {
                    return Arc::clone(derived);
                }
            }
        }
        let mut derived = (*self.rules).clone();
        derived.enable_unknown_terrain();
        let derived = Arc::new(derived);
        *self.view_rules.borrow_mut() = Some((Arc::clone(&self.rules), Arc::clone(&derived)));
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
        self.decision_view_with_sight_bits(
            pid,
            &GridSight::new(&self.map.tiles, &bits),
            Some(&bits),
        )
    }

    #[cfg(test)]
    fn decision_view_with_sight(&self, pid: usize, visible: &impl SightSet) -> Self {
        self.decision_view_with_sight_bits(pid, visible, None)
    }

    fn decision_view_with_sight_bits(
        &self,
        pid: usize,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
    ) -> Self {
        let (mut view, foreign_spaceports) =
            self.player_decision_view_inner(pid, visible, visible_bits);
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

    /// Build a disposable decision-view shell from `self` without cloning
    /// collections that [`Self::player_decision_view_inner`] immediately
    /// replaces, clears, or filters (`units`, `cities`, `occ`, `city_by_pos`,
    /// `wars`, `barb_*`, `storms`, `droughts`, `fires`, `log`, `chronicle`
    /// records, `spies`, `routes`, deals, `at_war`, `peace_treaties`).
    fn clone_for_decision_view(&self, pid: usize, visible: &impl SightSet) -> Self {
        let seed = (self.turn as u64).wrapping_mul(0x9e3779b9) ^ pid as u64;
        let pending_deals: Vec<DiplomaticDeal> = self
            .pending_deals
            .iter()
            .filter(|deal| deal.from == pid || deal.to == pid)
            .cloned()
            .collect();
        let next_deal_id = pending_deals
            .iter()
            .map(|d| d.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let mut congress = self.congress.clone();
        if let Some(session) = congress.as_mut() {
            for resolution in &mut session.resolutions {
                resolution.ballots.retain(|seat, _| *seat == pid);
            }
        }
        Self {
            rules: self.rules_with_unknown_terrain(),
            vision: self.vision.clone(),
            vision_frames: self.vision_frames.clone(),
            routing: self.routing.clone(),
            route_scratch: self.route_scratch.clone(),
            query_memo: self.query_memo.clone(),
            view_rules: self.view_rules.clone(),
            attack_reach_cache: self.attack_reach_cache.clone(),
            remembered_under: self.remembered_under.clone(),
            track_fog_memory: self.track_fog_memory,
            track_war_ledger: self.track_war_ledger,
            planning_role: self.planning_role,
            visibility_batch: self.visibility_batch.clone(),
            visibility_suppressed: self.visibility_suppressed,
            rng: Rng::new(seed),
            seed,
            difficulty: self.difficulty.clone(),
            barbarian_difficulty: self.barbarian_difficulty.clone(),
            speed: self.speed.clone(),
            mods: self.mods.clone(),
            human_seats: self.human_seats.clone(),
            handicap_exempt: self.handicap_exempt.clone(),
            seat_cheat_levels: self.seat_cheat_levels.clone(),
            ai_yield_rung: self.ai_yield_rung.clone(),
            ai_space_project_cost_pct: self.ai_space_project_cost_pct,
            ai_late_science_pct: self.ai_late_science_pct,
            ai_space_tech_floor: self.ai_space_tech_floor,
            base_ruleset: self.base_ruleset,
            start_era: self.start_era,
            future_era: self.future_era,
            turn_structure: self.turn_structure,
            moon_deposits: self.moon_deposits.clone(),
            map_script: self.map_script,
            leader_pool: self.leader_pool,
            map_poles: self.map_poles,
            game_speed: self.game_speed,
            max_turns: self.max_turns,
            turn: self.turn,
            current: self.current,
            winner: self.winner,
            victory_type: self.victory_type.clone(),
            decided: self.decided.clone(),
            victory_conditions: self.victory_conditions,
            mercy_rule: self.mercy_rule,
            mercy_lanes: self.mercy_lanes.clone(),
            required_victory_types: self.required_victory_types,
            tactics: self.tactics,
            arena_flags: self.arena_flags.clone(),
            victories_won: self.victories_won.clone(),
            next_id: self.next_id,
            map: self.map.clone(),
            players: self.players.clone(),
            units: Units::default(),
            spies: self
                .spies
                .iter()
                .filter(|(_, spy)| spy.owner == pid)
                .map(|(k, v)| (*k, v.clone()))
                .collect(),
            cities: Cities::default(),
            at_war: self
                .at_war
                .iter()
                .copied()
                .filter(|(a, b)| {
                    *a == pid || *b == pid || (self.has_met(pid, *a) && self.has_met(pid, *b))
                })
                .collect(),
            peace_treaties: self
                .peace_treaties
                .iter()
                .filter(|((a, b), _)| *a == pid || *b == pid)
                .map(|(k, v)| (*k, *v))
                .collect(),
            wars: CowMap::new(),
            chronicle: Chronicle {
                turn_stats: Arc::clone(&self.chronicle.turn_stats),
                disasters: self.chronicle.disasters.clone(),
                ..Chronicle::default()
            },
            barb_pid: self.barb_pid,
            barb_camps: self
                .barb_camps
                .keys()
                .copied()
                .filter(|pos| visible.sees_tile(*pos))
                .map(|pos| (pos, 0))
                .collect(),
            barb_naval_camps: self
                .barb_naval_camps
                .iter()
                .copied()
                .filter(|pos| visible.sees_tile(*pos))
                .collect(),
            barb_camp_guards: CowMap::new(),
            barb_scout_homes: CowMap::new(),
            barb_raider_homes: CowMap::new(),
            barb_scout_targets: CowMap::new(),
            barb_camp_targets: CowMap::new(),
            barb_alerted_until: CowMap::new(),
            routes: self
                .routes
                .iter()
                .filter(|route| route.owner == pid)
                .cloned()
                .collect(),
            world_era: self.world_era,
            world_era_since: self.world_era_since,
            world_era_countdown_end: self.world_era_countdown_end,
            climate_phase: self.climate_phase,
            meteor_strikes: self.meteor_strikes,
            disaster_intensity: self.disaster_intensity,
            disaster_frequency: self.disaster_frequency,
            game_modes: self.game_modes.clone(),
            storms: Vec::new(),
            droughts: Vec::new(),
            fires: Vec::new(),
            black_swans: self.black_swans.clone(),
            retired_great_people: self.retired_great_people.clone(),
            great_person_offer_costs: self.great_person_offer_costs.clone(),
            pending_deals,
            active_trade_deals: self
                .active_trade_deals
                .iter()
                .filter(|deal| deal.from == pid || deal.to == pid)
                .cloned()
                .collect(),
            next_deal_id,
            congress,
            next_regular_congress: self.next_regular_congress,
            active_congress_effects: self.active_congress_effects.clone(),
            competition: self.competition.clone(),
            competition_lockout_until: self.competition_lockout_until.clone(),
            native_competitions: self.native_competitions,
            last_special_session: self.last_special_session,
            pending_emergencies: self.pending_emergencies.clone(),
            active_emergencies: self.active_emergencies.clone(),
            occ: pos_map::UnitIndex::default(),
            city_by_pos: pos_map::CityIndex::default(),
            log: Default::default(),
            host: Arc::clone(&self.host),
        }
    }

    fn player_decision_view_inner(
        &self,
        pid: usize,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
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
        let remembered_source = match merged.as_ref() {
            Some(map) => RememberedTileSource::Merged(map),
            None => RememberedTileSource::Own(&self.players[pid].remembered_tiles),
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
        if viewers.len() == 1 {
            let viewer = *viewers.iter().next().unwrap();
            for (id, city) in &self.players[viewer].remembered_cities {
                if city.owner == pid || visible.sees_tile(city.pos) {
                    continue;
                }
                remembered.insert(*id, city.clone());
            }
        } else {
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
        let mut view = self.clone_for_decision_view(pid, visible);
        view.occ.clear();
        view.observed_settlement_loyalty = self
            .observed_settlement_loyalty
            .as_ref()
            .filter(|reading| reading.player == pid)
            .cloned();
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
        let (own_resolved_stamps, own_cache_stamp) = if let Some(ctx) = rates_ctx.as_ref() {
            if !own_cities.is_empty() {
                let (stamps, hit) = self.resolve_owner_rates_stamp(pid, ctx);
                let seeded = hit && self.preseed_own_city_cache(pid, stamps.stamp);
                (Some(stamps), (!seeded).then_some(stamps))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        // Owners can read their city's total loyalty rate even when the
        // population producing its pressure is outside their observations.
        // Capture that readback before removing hidden cities and rival data.
        view.observed_city_loyalty_per_turn = self.resolve_observed_city_loyalty(
            pid,
            &own_cities,
            own_resolved_stamps.map(|s| s.stamp),
            use_rates_cache,
        );
        for id in &own_cities {
            view.cities.insert(*id, self.cities[id].clone());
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
        let RedactedViewTilesResult {
            tile_wonders,
            foreign_spaceports,
            foreign_defending_districts,
            unseen_major_borders,
            closed_borders,
            view_tiles_delta,
        } = self.populate_redacted_view_tiles(
            &mut view,
            pid,
            &viewers,
            visible,
            visible_bits,
            any_hidden_res,
            locked_slice,
            &locked_overflow,
            &resource_hidden,
            &own_cities,
            &remembered,
            &remembered_source,
        );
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
        for (cid, kind, pos) in foreign_defending_districts {
            if let Some(city_mut) = view.cities.get_mut(&cid) {
                city_mut.districts.insert(kind, pos);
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
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let cities_gen = self.cities.generation();
        let players_epoch = self.players.epoch_beyond_sight();
        let units_vision_epoch = self.units.vision_epoch();
        let units_foreign_epoch = self.units.foreign_epoch_for(pid);
        let can_cache_rival_stats = !self.is_arena()
            && self.observed_military_power.is_empty()
            && self.observed_score.is_empty()
            && self.observed_public_empire_stats.is_empty()
            && self.observed_majority_religion.is_empty();
        let met_minors_hash = {
            let mut h: u64 = 0xcbf29ce484222325;
            for &minor in &met_minors {
                h ^= minor as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h ^ ((met_minors.len() as u64) << 48)
        };
        for (other, &city_count) in city_counts.iter().enumerate() {
            if other == pid {
                continue;
            }
            let source = &self.players[other];
            let known = self.has_met(pid, other) || source.is_barbarian;
            let seat_epoch = self.players.seat_epoch(other).unwrap_or(0);
            let key_met_minors =
                if known && (!source.envoys.is_empty() || !source.governor_roster.is_empty()) {
                    met_minors_hash
                } else {
                    0
                };
            let key_cities_gen = if known && !source.governor_roster.is_empty() {
                cities_gen
            } else {
                0
            };
            let cached_rival = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .view_rivals
                    .get(pid)
                    .and_then(|row| row.get(other))
                    .and_then(|slot| slot.as_ref())
                    .filter(|entry| {
                        entry.rules_ptr == rules_ptr
                            && entry.known == known
                            && entry.seat_epoch == seat_epoch
                            && entry.met_minors_hash == key_met_minors
                            && entry.cities_gen == key_cities_gen
                    })
                    .map(|entry| Arc::clone(&entry.player))
            };
            let player_arc = if let Some(hit) = cached_rival {
                hit
            } else {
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
                let arc = Arc::new(player);
                let mut cache = self.query_memo.public_city_rates.borrow_mut();
                if cache.view_rivals.len() <= pid {
                    cache.view_rivals.resize_with(pid + 1, Vec::new);
                }
                let row = &mut cache.view_rivals[pid];
                if row.len() <= other {
                    row.resize_with(other + 1, || None);
                }
                row[other] = Some(CachedRedactedRival {
                    rules_ptr,
                    known,
                    seat_epoch,
                    met_minors_hash: key_met_minors,
                    cities_gen: key_cities_gen,
                    player: Arc::clone(&arc),
                });
                arc
            };
            // Not `view.players[other] = player`, which copies the seat it
            // is about to overwrite. See `Players::replace`.
            view.players.replace_arc(other, player_arc);
            if known {
                let (mil_power, score, tech_era, foreign_t, domestic_t) = if can_cache_rival_stats {
                    let (cached_stats, cached_mil) = {
                        let cache = self.query_memo.public_city_rates.borrow();
                        let entry = cache.rival_public_stats.get(other).and_then(Option::as_ref);
                        let stats_hit = entry.and_then(|e| {
                            (e.rules_ptr == rules_ptr
                                && e.turn == self.turn
                                && e.start_era == self.start_era
                                && e.seat_epoch == seat_epoch
                                && e.players_epoch == players_epoch
                                && e.cities_gen == cities_gen)
                                .then_some((
                                    e.score,
                                    e.tech_era,
                                    e.foreign_tourists,
                                    e.domestic_tourists,
                                ))
                        });
                        let mil_hit = entry.and_then(|e| {
                            (e.mil_rules_ptr == rules_ptr
                                && e.mil_seat_epoch == seat_epoch
                                && (e.mil_vision_epoch == units_vision_epoch
                                    || (e.mil_observer == pid
                                        && e.mil_foreign_epoch == units_foreign_epoch)))
                                .then_some(e.military_power)
                        });
                        (stats_hit, mil_hit)
                    };
                    let mil_power = if let Some(hit) = cached_mil {
                        if public_rate_audit_enabled() {
                            assert_eq!(hit.to_bits(), self.military_power(other).to_bits());
                        }
                        hit
                    } else {
                        self.military_power(other)
                    };
                    let (score, tech_era, foreign_t, domestic_t) = if let Some(hit) = cached_stats {
                        if public_rate_audit_enabled() {
                            assert_eq!(hit.0, self.score(other));
                            assert_eq!(hit.1, self.player_tech_era(other));
                            assert_eq!(hit.2, self.foreign_tourists(other).max(0) as usize);
                            assert_eq!(hit.3, self.domestic_tourists(other).max(0) as usize);
                        }
                        hit
                    } else {
                        let score = self.score(other);
                        let tech_era = self.player_tech_era(other);
                        let foreign_t = self.foreign_tourists(other).max(0) as usize;
                        let domestic_t = self.domestic_tourists(other).max(0) as usize;
                        let maj_rel = self.majority_religion_of(other).map(str::to_string);
                        let mut cache = self.query_memo.public_city_rates.borrow_mut();
                        if cache.rival_public_stats.len() <= other {
                            cache.rival_public_stats.resize_with(other + 1, || None);
                        }
                        cache.rival_public_stats[other] = Some(CachedRivalPublicStats {
                            rules_ptr,
                            turn: self.turn,
                            start_era: self.start_era,
                            seat_epoch,
                            players_epoch,
                            cities_gen,
                            score,
                            tech_era,
                            foreign_tourists: foreign_t,
                            domestic_tourists: domestic_t,
                            majority_religion: maj_rel,
                            mil_rules_ptr: rules_ptr,
                            mil_vision_epoch: units_vision_epoch,
                            mil_observer: pid,
                            mil_foreign_epoch: units_foreign_epoch,
                            mil_seat_epoch: seat_epoch,
                            military_power: mil_power,
                        });
                        (score, tech_era, foreign_t, domestic_t)
                    };
                    if cached_stats.is_some() && cached_mil.is_none() {
                        let mut cache = self.query_memo.public_city_rates.borrow_mut();
                        if let Some(Some(entry)) = cache.rival_public_stats.get_mut(other) {
                            entry.mil_rules_ptr = rules_ptr;
                            entry.mil_vision_epoch = units_vision_epoch;
                            entry.mil_observer = pid;
                            entry.mil_foreign_epoch = units_foreign_epoch;
                            entry.mil_seat_epoch = seat_epoch;
                            entry.military_power = mil_power;
                        }
                    }
                    (mil_power, score, tech_era, foreign_t, domestic_t)
                } else {
                    (
                        self.military_power(other),
                        self.score(other),
                        self.player_tech_era(other),
                        self.foreign_tourists(other).max(0) as usize,
                        self.domestic_tourists(other).max(0) as usize,
                    )
                };
                obs_military.insert(other, mil_power);
                obs_score.insert(other, score);
                obs_public.insert(
                    other,
                    ObservedPublicEmpireStats {
                        city_count: self
                            .observed_public_empire_stats
                            .get(&other)
                            .and_then(|stats| stats.city_count)
                            .or(Some(city_count)),
                        techs: Some(source.techs.len()),
                        tech_era: Some(tech_era),
                        civics: Some(source.civics.len()),
                        foreign_tourists: Some(foreign_t),
                        domestic_tourists: Some(domestic_t),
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
        // IDs are opaque execution handles. Preserve the allocator so actions
        // referring to a city founded earlier in this plan remain replayable.
        for unit in view.units.values() {
            view.occ.push(&view.map.tiles, unit.pos, unit.id);
        }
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
        // Own gross strategic income is public (shipped Gathering Storm
        // TopPanel_Expansion2.lua:50-64), even when a source's infrastructure
        // is redacted. Preserve the reading, not foreign owned-tile ledgers.
        // Reconcile against the raw model: an inherited host adjustment may
        // already clamp to zero and cannot safely be adjusted a second time.
        // The modeled part remains live for own improvement counterfactuals.
        let strategic_income: BTreeMap<Name, f64> = if self
            .observed_strategic_income_adjustments
            .is_empty()
        {
            let mut unlocked_buf = [crate::name!("unknown"); 16];
            let mut unlocked_len = 0usize;
            let mut unlocked_overflow: Vec<Name> = Vec::new();
            for &resource in &tf_table.strategic_resources {
                if let Some(spec) = self.rules.resources.get_interned(resource) {
                    if self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic) {
                        if unlocked_len < unlocked_buf.len() {
                            unlocked_buf[unlocked_len] = resource;
                            unlocked_len += 1;
                        } else {
                            unlocked_overflow.push(resource);
                        }
                    }
                }
            }
            if unlocked_len == 0 && unlocked_overflow.is_empty() {
                tf_table
                    .strategic_resources
                    .iter()
                    .map(|&resource| (resource, 0.0))
                    .collect()
            } else {
                let mut all_unlocked: Vec<Name> =
                    Vec::with_capacity(unlocked_len + unlocked_overflow.len());
                all_unlocked.extend_from_slice(&unlocked_buf[..unlocked_len]);
                all_unlocked.extend_from_slice(&unlocked_overflow);
                let self_rates = self.modeled_strategic_resource_rates_batch(pid, &all_unlocked);
                let view_rates = view.modeled_strategic_resource_rates_batch(pid, &all_unlocked);
                let mut map: BTreeMap<Name, f64> = tf_table
                    .strategic_resources
                    .iter()
                    .map(|&resource| (resource, 0.0))
                    .collect();
                for ((resource, s_rate), (_, v_rate)) in self_rates.into_iter().zip(view_rates) {
                    map.insert(resource, s_rate - v_rate);
                }
                map
            }
        } else {
            tf_table
                .strategic_resources
                .iter()
                .map(|&resource| {
                    (
                        resource,
                        self.strategic_resource_rate(pid, resource.as_str())
                            - view.modeled_strategic_resource_rate(pid, resource.as_str()),
                    )
                })
                .collect()
        };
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
        let (modeled_own, modeled_others) = self.compute_or_reuse_view_modeled(
            &mut view,
            pid,
            &own_cities,
            &met_others,
            &has_view_city,
            &met_minors,
            carry_yields,
            rates_ctx.as_ref(),
            own_resolved_stamps.map(|s| s.stamp),
            view_tiles_delta
                .as_ref()
                .map(|(prev_chain, positions)| (*prev_chain, positions.as_slice())),
        );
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
            let religions: Vec<Option<String>> = if can_cache_rival_stats {
                let cache = self.query_memo.public_city_rates.borrow();
                met_others
                    .iter()
                    .map(|&other| {
                        let seat_epoch = self.players.seat_epoch(other).unwrap_or(0);
                        if let Some(entry) = cache
                            .rival_public_stats
                            .get(other)
                            .and_then(Option::as_ref)
                            .filter(|e| {
                                e.rules_ptr == rules_ptr
                                    && e.turn == self.turn
                                    && e.start_era == self.start_era
                                    && e.seat_epoch == seat_epoch
                                    && e.players_epoch == players_epoch
                                    && e.cities_gen == cities_gen
                            })
                        {
                            if public_rate_audit_enabled() {
                                assert_eq!(
                                    entry.majority_religion.as_deref(),
                                    self.majority_religion_of(other)
                                );
                            }
                            entry.majority_religion.clone()
                        } else {
                            self.majority_religion_of(other).map(str::to_string)
                        }
                    })
                    .collect()
            } else {
                met_others
                    .iter()
                    .map(|&other| self.majority_religion_of(other).map(str::to_string))
                    .collect()
            };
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
        let n_players = self.players.len();
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if cache.owner_tile_epoch.len() < n_players {
            cache.owner_tile_epoch.resize(n_players, 0);
        }
        if !cache.initialized || cache.rules_ptr != rules_ptr {
            cache.entries.clear();
            cache.view_tiles.clear();
            cache.view_loyalty.clear();
            cache.view_modeled.clear();
            cache.rival_public_stats.clear();
            cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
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
        let Some(written) = self
            .map
            .tiles
            .single_writes_since_chain(cache.last_write_chain)
        else {
            cache.entries.clear();
            cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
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
        if written.iter().any(|&(_, _, pos)| pos.is_none()) {
            cache.entries.clear();
            cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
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
        }
        cache.last_write_chain = cur_chain;
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let feitoria = crate::name!("feitoria");
        let monopolies_mode = self.game_mode("monopolies");
        let mut global_cleared = false;
        for &(_, _, pos_opt) in written {
            let Some(pos) = pos_opt else {
                unreachable!("checked above");
            };
            let Some(tile) = self.map.get(pos) else {
                cache.entries.clear();
                cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
                global_cleared = true;
                continue;
            };
            if tile.fallout_until > cache.max_fallout_until {
                cache.max_fallout_until = tile.fallout_until;
            }
            if global_cleared {
                continue;
            }
            let owner_city_obj = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            let owner_is_minor = owner_city_obj.is_some_and(|c| self.players[c.owner].is_minor);
            let non_bonus_resource = tile.resource.is_some_and(|r| {
                tf_table
                    .resource_non_bonus
                    .get(r.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let global_impact = owner_is_minor
                || tile.wonder.is_some()
                || tile.submerged
                || tile.improvement == Some(feitoria)
                || tile.feature.is_some_and(|f| {
                    tf_table
                        .impassable_feature
                        .get(f.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
                || (monopolies_mode && non_bonus_resource);
            if global_impact {
                cache.entries.clear();
                cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
                global_cleared = true;
                continue;
            }
            let mut touched_mask = 0u64;
            let touch_owner =
                |owner: usize, touched_mask: &mut u64, cache: &mut PublicCityRatesCache| {
                    if owner < 64 {
                        if (*touched_mask & (1u64 << owner)) != 0 {
                            return;
                        }
                        *touched_mask |= 1u64 << owner;
                    }
                    if let Some(slot) = cache.entries.get_mut(owner) {
                        *slot = None;
                    }
                    if let Some(ep) = cache.owner_tile_epoch.get_mut(owner) {
                        *ep = ep.wrapping_add(1);
                    }
                };
            if let Some(cid) = tile.owner_city {
                if let Some(city) = owner_city_obj {
                    let owner = city.owner;
                    touch_owner(owner, &mut touched_mask, &mut cache);
                    if non_bonus_resource {
                        for deal in &self.active_trade_deals {
                            if deal.ends > self.turn {
                                if deal.from == owner {
                                    touch_owner(deal.to, &mut touched_mask, &mut cache);
                                } else if deal.to == owner {
                                    touch_owner(deal.from, &mut touched_mask, &mut cache);
                                }
                            }
                        }
                    }
                }
                for route in &self.routes {
                    if route.dest == cid {
                        touch_owner(route.owner, &mut touched_mask, &mut cache);
                    }
                }
            }
            for other in 0..n_players {
                if other < 64 && (touched_mask & (1u64 << other)) != 0 {
                    continue;
                }
                let nearby = self.cities.with_ids_for_owner(other, |cids| {
                    cids.iter()
                        .any(|cid| self.wdist(self.cities[cid].pos, pos) <= 5)
                });
                if nearby {
                    touch_owner(other, &mut touched_mask, &mut cache);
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

    #[inline]
    pub(crate) fn unit_kind_is_military(&self, kind: Name) -> bool {
        TerrainFlagsTable::get(&self.rules)
            .unit_is_military
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    fn public_city_rates_player_fast_key(&self, other: usize) -> u64 {
        let mut h = StampMix::new(0x7066_6b65_7931);
        h.usize(other);
        h.u64(self.players.seat_epoch(other).unwrap_or(u64::MAX));
        let player = &self.players[other];
        let rules = player.counters.rules();
        if !rules.is_empty() {
            if let Some(&until) = rules.get("warlords_throne_until") {
                h.bool(until >= self.turn as i64);
            }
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
        let unit_is_military = &TerrainFlagsTable::get(&self.rules).unit_is_military;
        self.cities.with_ids_for_owner(other, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                let occupants = self
                    .map
                    .tiles
                    .index_of(c.pos)
                    .map(|idx| self.occ.get_index(idx))
                    .unwrap_or(&[]);
                let has_garrison = occupants.iter().any(|id| {
                    let u = &self.units[id];
                    u.owner == other
                        && unit_is_military
                            .get(u.kind.id() as usize)
                            .copied()
                            .unwrap_or(false)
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
        let owner_city_gen = self.cities.owner_generation(other);
        let mut cgk = StampMix::new(0x6367_6b31);
        cgk.u64(owner_city_gen);
        cgk.bool(need_follower_counts);
        let cities_gen_key = cgk.finish();
        let prev = {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .entries
                .get(other)
                .and_then(Option::as_ref)
                .map(|e| e.stamps)
        };
        let player_unchanged = prev.is_some_and(|p| p.player_fast_key == player_fast_key);
        // Garrison presence only affects city yields/amenities via
        // `garrison_amenity` (e.g. Retainers) or attached modifiers. When the
        // seat carries neither, unrelated unit moves anywhere on the board
        // cannot affect its city rates, so skip the per-city garrison scan.
        // All inputs to `need_garrison` live on `self.players[other]` and
        // `self.rules`, so reuse the cached boolean whenever `player_fast_key`
        // matches instead of re-scanning `owner.policies`.
        let need_garrison = if player_unchanged {
            prev.unwrap().need_garrison
        } else {
            let owner = &self.players[other];
            !owner.attached_modifiers.is_empty()
                || (owner.anarchy_turns == 0 && !owner.policies.is_empty() && {
                    let garrison_pol =
                        &TerrainFlagsTable::get(&self.rules).policy_has_garrison_amenity;
                    owner
                        .policies
                        .iter()
                        .any(|p| garrison_pol.get(p.id() as usize).copied().unwrap_or(false))
                })
        };
        let garrison_key = if need_garrison {
            let mut gk = StampMix::new(0x676b_3031);
            gk.u64(owner_city_gen);
            gk.u64(self.units.sight_epoch());
            gk.finish()
        } else {
            0
        };

        let player_stamp = if player_unchanged {
            prev.unwrap().player_stamp
        } else {
            self.public_city_rates_player_stamp(other)
        };
        let cities_stamp = match prev {
            Some(p) if p.cities_gen_key == cities_gen_key => p.cities_stamp,
            _ => self.public_city_rates_cities_stamp(other, need_follower_counts),
        };
        let garrison_stamp = if !need_garrison {
            0
        } else {
            match prev {
                Some(p) if p.garrison_key == garrison_key => p.garrison_stamp,
                _ => self.public_city_rates_garrison_stamp(other),
            }
        };
        let stamp =
            self.combine_owner_rates_stamp(other, ctx, player_stamp, cities_stamp, garrison_stamp);
        let resolved = OwnerRatesStamp {
            stamp,
            player_fast_key,
            player_stamp,
            need_garrison,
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

    fn observed_loyalty_stamp(&self, pid: usize, own_cities: &[u32], own_rates_stamp: u64) -> u64 {
        let mut h = StampMix::new(0x6c6f_7961_6c74);
        h.usize(pid);
        h.u64(own_rates_stamp);
        {
            let cache = self.query_memo.public_city_rates.borrow();
            h.u64(cache.global_tile_epoch);
            h.u64(cache.owner_tile_epoch.get(pid).copied().unwrap_or(0));
        }
        for em in &self.active_emergencies {
            if em.ends > self.turn && em.target == pid {
                h.u64(u64::from(em.id));
                h.u64(u64::from(em.city));
            }
        }
        let amani = crate::name!("amani");
        let foreign_city_loyalty = crate::name!("foreign_city_loyalty");
        for p in self.players.iter() {
            h.bytes(p.age.as_bytes());
            if p.id != pid {
                h.bool(
                    self.alliance_with(pid, p.id)
                        .is_some_and(|a| a.kind == "cultural"),
                );
                h.u64(p.grievances.get(&pid).copied().unwrap_or(0.0).to_bits());
                if !p.governor_roster.is_empty() {
                    let amani_city = self.established_governor_city(p.id, amani);
                    h.u64(amani_city.map_or(u64::MAX, u64::from));
                    if let Some(cid) = amani_city {
                        if let Some(ac) = self.cities.get(&cid) {
                            h.pos(ac.pos);
                        } else {
                            h.u64(u64::MAX);
                        }
                        h.u64(
                            self.governor_effect(p.id, cid, foreign_city_loyalty)
                                .to_bits(),
                        );
                    }
                }
            }
        }
        // Hash only foreign major cities within distance 9 of any own city (the
        // sole external cities that can project citizen pressure onto `pid`).
        for source in self.cities.values() {
            if source.owner == pid {
                continue;
            }
            let owner = &self.players[source.owner];
            if owner.is_minor || owner.is_free_city || owner.is_barbarian {
                continue;
            }
            if !own_cities
                .iter()
                .any(|cid| self.wdist_capped(source.pos, self.cities[cid].pos, 9) <= 9)
            {
                continue;
            }
            h.u64(u64::from(source.id));
            h.usize(source.owner);
            h.pos(source.pos);
            h.u64(source.pop as i64 as u64);
            h.bool(source.is_capital);
            h.usize(source.original_owner);
            let proj_id = match source.queue.first() {
                Some(Item::Project { project }) => project.id(),
                _ => u32::MAX,
            };
            h.u64(u64::from(proj_id));
        }
        let unit_is_military = &TerrainFlagsTable::get(&self.rules).unit_is_military;
        for &cid in own_cities {
            let city = &self.cities[&cid];
            h.u64(city.loyalty.to_bits());
            let tile_units = self.unit_ids_at(city.pos);
            let garrison_formation = if tile_units.is_empty() {
                None
            } else {
                tile_units
                    .iter()
                    .filter(|uid| {
                        let u = &self.units[uid];
                        u.owner == pid
                            && unit_is_military
                                .get(u.kind.id() as usize)
                                .copied()
                                .unwrap_or(false)
                    })
                    .map(|uid| self.units[uid].formation)
                    .max()
            };
            h.u64(garrison_formation.map_or(u64::MAX, u64::from));
        }
        h.finish()
    }

    fn resolve_observed_city_loyalty(
        &self,
        pid: usize,
        own_cities: &[u32],
        own_rates_stamp: Option<u64>,
        use_rates_cache: bool,
    ) -> Arc<BTreeMap<u32, f64>> {
        if own_cities.is_empty() {
            return Arc::new(BTreeMap::new());
        }
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let cache_stamp = if use_rates_cache && self.observed_city_loyalty_per_turn.is_empty() {
            own_rates_stamp.map(|s| self.observed_loyalty_stamp(pid, own_cities, s))
        } else {
            None
        };
        if let Some(stamp) = cache_stamp {
            let hit = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .view_loyalty
                    .get(pid)
                    .and_then(Option::as_ref)
                    .filter(|e| e.rules_ptr == rules_ptr && e.stamp == stamp)
                    .map(|e| Arc::clone(&e.values))
            };
            if let Some(values) = hit {
                if public_rate_audit_enabled() {
                    let loyalty_ctx = self.loyalty_empire_ctx(pid);
                    let fresh: BTreeMap<u32, f64> = own_cities
                        .iter()
                        .map(|id| {
                            (
                                *id,
                                self.city_loyalty_per_turn_with_ctx(
                                    &self.cities[id],
                                    Some(&loyalty_ctx),
                                ),
                            )
                        })
                        .collect();
                    assert_eq!(values.len(), fresh.len());
                    for (&cid, &cached_val) in values.iter() {
                        assert_eq!(
                            cached_val.to_bits(),
                            fresh[&cid].to_bits(),
                            "CIVVIS_PUBLIC_RATE_AUDIT loyalty mismatch on turn {} seat {} city {}",
                            self.turn,
                            pid,
                            cid
                        );
                    }
                }
                return values;
            }
        }
        let loyalty_ctx = self.loyalty_empire_ctx(pid);
        let values = Arc::new(
            own_cities
                .iter()
                .map(|id| {
                    (
                        *id,
                        self.city_loyalty_per_turn_with_ctx(&self.cities[id], Some(&loyalty_ctx)),
                    )
                })
                .collect(),
        );
        if let Some(stamp) = cache_stamp {
            let mut cache = self.query_memo.public_city_rates.borrow_mut();
            if cache.view_loyalty.len() <= pid {
                cache.view_loyalty.resize_with(pid + 1, || None);
            }
            cache.view_loyalty[pid] = Some(CachedObservedLoyalty {
                rules_ptr,
                stamp,
                values: Arc::clone(&values),
            });
        }
        values
    }

    #[allow(clippy::too_many_arguments)]
    fn populate_redacted_view_tiles<'a>(
        &self,
        view: &mut Game,
        pid: usize,
        viewers: &BTreeSet<usize>,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
        any_hidden_res: bool,
        locked_slice: &[Name],
        locked_overflow: &[Name],
        resource_hidden: &impl Fn(Name) -> bool,
        own_cities: &[u32],
        remembered: &BTreeMap<u32, RememberedCity>,
        remembered_source: &RememberedTileSource<'a>,
    ) -> RedactedViewTilesResult {
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let unknown_terrain = crate::name!("unknown");
        let can_cache = viewers.len() == 1 && viewers.contains(&pid) && visible_bits.is_some();
        let src_write_chain = self.map.tiles.write_chain();
        let mem_epoch = if can_cache {
            self.players[pid].remembered_tiles.content_epoch()
        } else {
            0
        };
        let (view_cities_owners_stamp, diplomacy_borders_stamp) = if can_cache {
            let mut ch = StampMix::new(0x7663_6974_7931);
            ch.usize(own_cities.len());
            for &cid in own_cities {
                ch.u64(u64::from(cid));
                ch.usize(pid);
            }
            ch.usize(remembered.len());
            for city in remembered.values() {
                ch.u64(u64::from(city.id));
                ch.usize(city.owner);
            }
            let mut dh = StampMix::new(0x6469_706c_3031);
            dh.usize(self.players.len());
            for p in self.players.iter() {
                if p.id == pid {
                    continue;
                }
                dh.bool(p.is_minor);
                dh.bool(p.is_barbarian);
                dh.bool(self.is_at_war(pid, p.id));
                dh.bool(self.has_open_borders(pid, p.id));
            }
            (ch.finish(), dh.finish())
        } else {
            (0, 0)
        };

        if let Some(cur_bits) = visible_bits.filter(|_| can_cache) {
            let src_tiles = self.map.tiles.values().as_slice();
            let locked_total_len = locked_slice.len() + locked_overflow.len();
            let cached_hit = {
                let mut cache = self.query_memo.public_city_rates.borrow_mut();
                if let Some(Some(cached)) = cache.view_tiles.get_mut(pid) {
                    let base_matches = cached.rules_ptr == rules_ptr
                        && cached.view_cities_owners_stamp == view_cities_owners_stamp
                        && cached.diplomacy_borders_stamp == diplomacy_borders_stamp
                        && cached.locked_resources.len() == locked_total_len
                        && cached.locked_resources[..locked_slice.len()] == *locked_slice
                        && cached.locked_resources[locked_slice.len()..] == *locked_overflow
                        && cached.view_tiles.len() == src_tiles.len()
                        && cached
                            .unseen_border_cids
                            .iter()
                            .all(|&(cid, owner)| self.cities.owner_of(cid) == owner);
                    if base_matches
                        && cached.src_write_chain == src_write_chain
                        && cached.mem_epoch == mem_epoch
                        && cached.visible_bits.words() == cur_bits.words()
                    {
                        view.map.tiles = cached.view_tiles.clone();
                        Some(RedactedViewTilesResult {
                            tile_wonders: cached.tile_wonders.clone(),
                            foreign_spaceports: cached.foreign_spaceports.clone(),
                            foreign_defending_districts: cached.foreign_defending_districts.clone(),
                            unseen_major_borders: cached.unseen_major_borders.clone(),
                            closed_borders: cached.closed_borders.clone(),
                            view_tiles_delta: None,
                        })
                    } else if base_matches {
                        self.try_delta_patch_view_tiles(
                            cached,
                            view,
                            pid,
                            cur_bits,
                            src_write_chain,
                            mem_epoch,
                            any_hidden_res,
                            resource_hidden,
                            unknown_terrain,
                        )
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(res) = cached_hit {
                if public_rate_audit_enabled() {
                    let mut check_tiles = self.map.clone();
                    let FreshRedactedViewTiles { res: fresh_res, .. } = self
                        .build_redacted_view_tiles_fresh(
                            &mut check_tiles,
                            &view.rules,
                            &view.cities,
                            pid,
                            visible,
                            any_hidden_res,
                            resource_hidden,
                            remembered_source,
                        );
                    let got = view.map.tiles.values().as_slice();
                    let exp = check_tiles.tiles.values().as_slice();
                    assert_eq!(got.len(), exp.len());
                    for (i, (a, b)) in got.iter().zip(exp.iter()).enumerate() {
                        assert!(
                            a.same_contents(b),
                            "CIVVIS_PUBLIC_RATE_AUDIT view tile mismatch on turn {} seat {} idx {} pos {:?}",
                            self.turn,
                            pid,
                            i,
                            a.pos
                        );
                    }
                    assert_eq!(res.tile_wonders, fresh_res.tile_wonders);
                    assert_eq!(res.foreign_spaceports, fresh_res.foreign_spaceports);
                    assert_eq!(
                        res.foreign_defending_districts,
                        fresh_res.foreign_defending_districts
                    );
                    assert_eq!(res.unseen_major_borders, fresh_res.unseen_major_borders);
                    assert_eq!(res.closed_borders, fresh_res.closed_borders);
                }
                return res;
            }
        }

        let FreshRedactedViewTiles {
            res,
            unseen_border_cids,
            unseen_major_border_indices,
            closed_border_indices,
            tile_wonder_indices,
            unknown_indices,
            known_indices,
        } = self.build_redacted_view_tiles_fresh(
            &mut view.map,
            &view.rules,
            &view.cities,
            pid,
            visible,
            any_hidden_res,
            resource_hidden,
            remembered_source,
        );
        if let Some(cur_bits) = visible_bits.filter(|_| can_cache) {
            let mut locked_resources =
                Vec::with_capacity(locked_slice.len() + locked_overflow.len());
            locked_resources.extend_from_slice(locked_slice);
            locked_resources.extend_from_slice(locked_overflow);
            let mut cache = self.query_memo.public_city_rates.borrow_mut();
            if cache.view_tiles.len() <= pid {
                cache.view_tiles.resize_with(pid + 1, || None);
            }
            cache.view_tiles[pid] = Some(CachedViewTiles {
                rules_ptr,
                src_write_chain,
                mem_epoch,
                visible_bits: cur_bits.clone(),
                locked_resources,
                view_cities_owners_stamp,
                diplomacy_borders_stamp,
                unseen_border_cids,
                view_tiles: view.map.tiles.clone(),
                unknown_indices,
                known_indices,
                tile_wonders: res.tile_wonders.clone(),
                tile_wonder_indices,
                foreign_spaceports: res.foreign_spaceports.clone(),
                foreign_defending_districts: res.foreign_defending_districts.clone(),
                unseen_major_borders: res.unseen_major_borders.clone(),
                unseen_major_border_indices,
                closed_borders: res.closed_borders.clone(),
                closed_border_indices,
            });
        } else {
            VIEW_INDEX_SCRATCH.with(|s| {
                *s.borrow_mut() = (unknown_indices, known_indices);
            });
        }
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn try_delta_patch_view_tiles(
        &self,
        cached: &mut CachedViewTiles,
        view: &mut Game,
        pid: usize,
        cur_bits: &TileBits,
        src_write_chain: u64,
        mem_epoch: u64,
        any_hidden_res: bool,
        resource_hidden: &impl Fn(Name) -> bool,
        unknown_terrain: Name,
    ) -> Option<RedactedViewTilesResult> {
        let src_written = self
            .map
            .tiles
            .single_writes_since_chain(cached.src_write_chain)?;
        if src_written.len() > 256 {
            return None;
        }
        let mem = &self.players[pid].remembered_tiles;
        let mem_written = mem.writes_since(cached.mem_epoch)?;
        if mem_written.len() > 256 {
            return None;
        }
        let src_tiles = self.map.tiles.values().as_slice();
        let prev_words = cached.visible_bits.words();
        let cur_words = cur_bits.words();
        let word_len = prev_words.len().max(cur_words.len());
        let mut wonders_dirty = false;
        let feitoria = crate::name!("feitoria");
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let prev_view_chain = cached.view_tiles.write_chain();
        let mut changed_positions: Vec<Pos> = Vec::new();
        let mut pending_border_cids: Vec<(u32, Option<usize>)> = Vec::new();
        let mut pending_major_borders: Vec<(usize, Pos, bool)> = Vec::new();
        let mut pending_closed_borders: Vec<(usize, Pos, bool)> = Vec::new();
        let patched_ok = DELTA_VIEW_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let (dirty_indices, patches) = &mut *scratch;
            dirty_indices.clear();
            patches.clear();
            for w in 0..word_len {
                let pw = prev_words.get(w).copied().unwrap_or(0);
                let cw = cur_words.get(w).copied().unwrap_or(0);
                let mut diff = pw ^ cw;
                while diff != 0 {
                    let bit = diff.trailing_zeros() as usize;
                    diff &= diff - 1;
                    let idx = w * 64 + bit;
                    if idx < src_tiles.len() {
                        dirty_indices.push(idx);
                        if dirty_indices.len() > 512 {
                            return false;
                        }
                    }
                }
            }
            let has_cached_wonders = !cached.tile_wonder_indices.is_empty();
            for &(_, _, pos_opt) in src_written.iter() {
                let Some(pos) = pos_opt else {
                    return false;
                };
                let Some(idx) = self.map.tiles.index_of(pos) else {
                    return false;
                };
                if !wonders_dirty
                    && (src_tiles[idx].wonder.is_some()
                        || (has_cached_wonders && cached.tile_wonder_indices.contains(&idx)))
                {
                    wonders_dirty = true;
                }
                if cur_bits.contains(idx) {
                    dirty_indices.push(idx);
                }
            }
            for &pos in mem_written.iter() {
                let Some(idx) = self.map.tiles.index_of(pos) else {
                    return false;
                };
                dirty_indices.push(idx);
            }
            dirty_indices.sort_unstable();
            dirty_indices.dedup();
            if dirty_indices.len() > 512 {
                return false;
            }

            let mut frontier_dirty = false;
            let mut any_unknown_flip = false;
            {
                let prev_tiles = cached.view_tiles.values().as_slice();
                let is_own_city = |cid: u32| view.cities.owner_of(cid) == Some(pid);
                for &idx in dirty_indices.iter() {
                    let src = &src_tiles[idx];
                    let pos = src.pos;
                    let prev = &prev_tiles[idx];
                    let prev_unknown = prev.terrain == unknown_terrain;
                    let (mut new_tile, is_seen, remembered_owner) = if cur_bits.contains(idx) {
                        let mut tile = *src;
                        if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                            tile.resource = None;
                        }
                        (tile, true, None)
                    } else if let Some(known_tile) = mem.get(&pos) {
                        let mut tile = known_tile.tile;
                        if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                            tile.resource = None;
                        }
                        (tile, false, known_tile.owner)
                    } else {
                        if !prev_unknown {
                            return false;
                        }
                        // An unexplored tile written under fog remains unknown with its
                        // existing `assumed_traversable` / `assumed_navigable` frontier flags.
                        continue;
                    };
                    // Unseen city borders redact `owner_city` to `None` and update
                    // `unseen_border_cids` / `unseen_major_borders` / `closed_borders`
                    // in place so discovering or re-observing rival borders stays on
                    // the O(delta) patch path instead of rebuilding all tiles.
                    let mut want_major_border = false;
                    let mut want_closed_border = false;
                    if let Some(cid) = new_tile.owner_city {
                        if view.cities.owner_of(cid).is_none() {
                            let border_owner = if is_seen {
                                let o = self.cities.owner_of(cid);
                                if !cached.unseen_border_cids.iter().any(|&(id, _)| id == cid)
                                    && !pending_border_cids.iter().any(|&(id, _)| id == cid)
                                {
                                    pending_border_cids.push((cid, o));
                                }
                                o
                            } else {
                                remembered_owner
                            };
                            new_tile.owner_city = None;
                            if let Some(owner) = border_owner.filter(|owner| *owner != pid) {
                                if !self.players[owner].is_minor
                                    && !self.players[owner].is_barbarian
                                {
                                    want_major_border = true;
                                }
                                if !self.is_at_war(pid, owner) && !self.has_open_borders(pid, owner)
                                {
                                    want_closed_border = true;
                                }
                            }
                        }
                    }
                    let had_major = cached
                        .unseen_major_border_indices
                        .binary_search(&idx)
                        .is_ok();
                    if want_major_border != had_major {
                        pending_major_borders.push((idx, pos, want_major_border));
                    }
                    let had_closed = cached.closed_border_indices.binary_search(&idx).is_ok();
                    if want_closed_border != had_closed {
                        pending_closed_borders.push((idx, pos, want_closed_border));
                    }
                    if new_tile.same_contents(prev) {
                        continue;
                    }
                    let now_unknown = new_tile.terrain == unknown_terrain;
                    if !prev_unknown && now_unknown {
                        return false;
                    }
                    // `sync_view_modeled_tiles` inspects the patched tile's current
                    // fields to decide invalidation; fall back to a full rebuild if
                    // a wonder, submergence, resource, Feitoria, impassable feature,
                    // or city ownership is removed/altered so removals can never
                    // bypass invalidation.
                    if prev.wonder != new_tile.wonder
                        || prev.submerged != new_tile.submerged
                        || (prev.resource.is_some() && prev.resource != new_tile.resource)
                        || (prev.improvement == Some(feitoria)
                            && new_tile.improvement != Some(feitoria))
                        || (prev.feature != new_tile.feature
                            && prev.feature.is_some_and(|f| {
                                tf_table
                                    .impassable_feature
                                    .get(f.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            }))
                        || (prev.owner_city.is_some() && prev.owner_city != new_tile.owner_city)
                    {
                        return false;
                    }
                    // Known foreign tiles whose `(owner_city, district)` are unchanged
                    // cannot change `foreign_spaceports` or `foreign_defending_districts`.
                    let foreign_involved = prev.owner_city.is_some_and(|cid| !is_own_city(cid))
                        || new_tile.owner_city.is_some_and(|cid| !is_own_city(cid));
                    if foreign_involved
                        && (prev.owner_city != new_tile.owner_city
                            || prev.district != new_tile.district)
                    {
                        return false;
                    }
                    if patches.len() >= 256 || cached.view_tiles.index_of(pos) != Some(idx) {
                        return false;
                    }
                    let flipped_from_unknown = prev_unknown && !now_unknown;
                    let mut pflags = 0u8;
                    if flipped_from_unknown {
                        pflags |= DELTA_PATCH_FLIPPED_UNKNOWN;
                        any_unknown_flip = true;
                    }
                    if flipped_from_unknown
                        || prev.terrain != new_tile.terrain
                        || prev.feature != new_tile.feature
                    {
                        pflags |= DELTA_PATCH_FRONTIER_DIRTY;
                        frontier_dirty = true;
                    }
                    patches.push((idx, pos, new_tile, pflags));
                }
            }

            if !patches.is_empty() {
                changed_positions.reserve(patches.len());
                for &(_, pos, _, _) in patches.iter() {
                    changed_positions.push(pos);
                }
                if frontier_dirty {
                    // Swap `cached.view_tiles` into `view.map.tiles` so the in-place
                    // patch + local frontier BFS run directly on the unique `Arc<Vec<Tile>>`
                    // without allocating or copying a fresh 540 KB tile buffer.
                    std::mem::swap(&mut view.map.tiles, &mut cached.view_tiles);
                    let bulk_ok = if let Some((neighbors, tiles)) =
                        view.map.indexed_tiles_bulk_mut()
                    {
                        let mut frontier_changed_stack = [0usize; 64];
                        let mut frontier_changed_len = 0usize;
                        let mut frontier_changed_overflow: Vec<usize> = Vec::new();
                        let mut flipped_stack = [0usize; 64];
                        let mut flipped_len = 0usize;
                        let mut flipped_overflow: Vec<usize> = Vec::new();
                        for &(idx, _, tile, pflags) in patches.iter() {
                            tiles[idx] = tile;
                            if (pflags & DELTA_PATCH_FLIPPED_UNKNOWN) != 0 {
                                cached.known_indices.push(idx);
                                if flipped_overflow.is_empty() && flipped_len < flipped_stack.len()
                                {
                                    flipped_stack[flipped_len] = idx;
                                    flipped_len += 1;
                                } else {
                                    if flipped_overflow.is_empty() {
                                        flipped_overflow
                                            .extend_from_slice(&flipped_stack[..flipped_len]);
                                    }
                                    flipped_overflow.push(idx);
                                }
                            }
                            if (pflags & DELTA_PATCH_FRONTIER_DIRTY) != 0 {
                                if frontier_changed_overflow.is_empty()
                                    && frontier_changed_len < frontier_changed_stack.len()
                                {
                                    frontier_changed_stack[frontier_changed_len] = idx;
                                    frontier_changed_len += 1;
                                } else {
                                    if frontier_changed_overflow.is_empty() {
                                        frontier_changed_overflow.extend_from_slice(
                                            &frontier_changed_stack[..frontier_changed_len],
                                        );
                                    }
                                    frontier_changed_overflow.push(idx);
                                }
                            }
                        }
                        if any_unknown_flip {
                            // `cached.unknown_indices` and `flipped` are both sorted
                            // ascending; remove flipped indices without touching `tiles`.
                            let flipped: &[usize] = if flipped_overflow.is_empty() {
                                &flipped_stack[..flipped_len]
                            } else {
                                &flipped_overflow
                            };
                            if flipped.len() == 1 {
                                if let Ok(pos) = cached.unknown_indices.binary_search(&flipped[0]) {
                                    cached.unknown_indices.remove(pos);
                                }
                            } else {
                                let mut fi = 0usize;
                                let flen = flipped.len();
                                cached.unknown_indices.retain(|&u| {
                                    while fi < flen && flipped[fi] < u {
                                        fi += 1;
                                    }
                                    fi >= flen || flipped[fi] != u
                                });
                            }
                        }
                        let frontier_changed: &[usize] = if frontier_changed_overflow.is_empty() {
                            &frontier_changed_stack[..frontier_changed_len]
                        } else {
                            &frontier_changed_overflow
                        };
                        Self::update_decision_view_frontier_delta_in_place(
                            neighbors,
                            tiles,
                            &view.rules,
                            6,
                            &cached.known_indices,
                            &cached.unknown_indices,
                            frontier_changed,
                            unknown_terrain,
                        );
                        true
                    } else {
                        false
                    };
                    if !bulk_ok {
                        std::mem::swap(&mut view.map.tiles, &mut cached.view_tiles);
                        return false;
                    }
                    cached.view_tiles = view.map.tiles.clone();
                } else {
                    // Mutate `cached.view_tiles` directly before cloning for `view`:
                    // once the prior decision view has dropped, `Arc::strong_count == 1`
                    // so `Arc::make_mut` updates tiles in place with zero 540 KB copy.
                    for &(_, pos, tile, _) in patches.iter() {
                        if let Some(slot) = cached.view_tiles.get_mut(&pos) {
                            *slot = tile;
                        }
                    }
                    view.map.tiles = cached.view_tiles.clone();
                }
            } else {
                view.map.tiles = cached.view_tiles.clone();
            }
            true
        });
        if !patched_ok {
            return None;
        }
        if !pending_border_cids.is_empty() {
            cached.unseen_border_cids.extend(pending_border_cids);
        }
        for (idx, pos, add) in pending_major_borders {
            if add {
                if let Err(at) = cached.unseen_major_border_indices.binary_search(&idx) {
                    cached.unseen_major_border_indices.insert(at, idx);
                    cached.unseen_major_borders.insert(at, pos);
                }
            } else if let Ok(at) = cached.unseen_major_border_indices.binary_search(&idx) {
                cached.unseen_major_border_indices.remove(at);
                cached.unseen_major_borders.remove(at);
            }
        }
        for (idx, pos, add) in pending_closed_borders {
            if add {
                if let Err(at) = cached.closed_border_indices.binary_search(&idx) {
                    cached.closed_border_indices.insert(at, idx);
                    cached.closed_borders.insert(at, pos);
                }
            } else if let Ok(at) = cached.closed_border_indices.binary_search(&idx) {
                cached.closed_border_indices.remove(at);
                cached.closed_borders.remove(at);
            }
        }
        if wonders_dirty {
            cached.tile_wonders.clear();
            cached.tile_wonder_indices.clear();
            for (idx, src) in src_tiles.iter().enumerate() {
                if let Some(wonder) = src.wonder {
                    cached.tile_wonders.push(wonder);
                    cached.tile_wonder_indices.push(idx);
                }
            }
        }
        cached.src_write_chain = src_write_chain;
        cached.mem_epoch = mem_epoch;
        cached.visible_bits = cur_bits.clone();
        Some(RedactedViewTilesResult {
            tile_wonders: cached.tile_wonders.clone(),
            foreign_spaceports: cached.foreign_spaceports.clone(),
            foreign_defending_districts: cached.foreign_defending_districts.clone(),
            unseen_major_borders: cached.unseen_major_borders.clone(),
            closed_borders: cached.closed_borders.clone(),
            view_tiles_delta: (!changed_positions.is_empty())
                .then_some((prev_view_chain, changed_positions)),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn build_redacted_view_tiles_fresh<'a>(
        &self,
        target_map: &mut WorldMap,
        view_rules: &Arc<Rules>,
        view_cities: &Cities,
        pid: usize,
        visible: &impl SightSet,
        any_hidden_res: bool,
        resource_hidden: &impl Fn(Name) -> bool,
        remembered_source: &RememberedTileSource<'a>,
    ) -> FreshRedactedViewTiles {
        // Redacting into a fresh tile buffer preserves tile order without
        // first memmoving the entire shared `Arc<Vec<Tile>>` via `make_mut`
        // only to overwrite every non-visible tile.
        let mut tile_wonders: Vec<Name> = Vec::new();
        let mut tile_wonder_indices: Vec<usize> = Vec::new();
        let mut foreign_spaceports: Vec<(u32, Pos)> = Vec::new();
        let mut foreign_defending_districts: Vec<(u32, Name, Pos)> = Vec::new();
        let mut unseen_major_borders: Vec<Pos> = Vec::new();
        let mut unseen_major_border_indices: Vec<usize> = Vec::new();
        let mut closed_borders: Vec<Pos> = Vec::new();
        let mut closed_border_indices: Vec<usize> = Vec::new();
        let mut unseen_border_cids: Vec<(u32, Option<usize>)> = Vec::new();
        let (mut unknown_indices, mut known_indices) =
            VIEW_INDEX_SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut()));
        unknown_indices.clear();
        known_indices.clear();
        let unknown_terrain = crate::name!("unknown");
        let mut unknown_template = Tile::new((0, 0));
        unknown_template.terrain = unknown_terrain;
        let spaceport = crate::name!("spaceport");
        let encampment = crate::name!("encampment");
        let src_tiles = self.map.tiles.values().as_slice();
        let tile_count = src_tiles.len();
        let dense_flat = self.map.sphere().is_none()
            && self.map.tiles.is_complete_dense()
            && matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        let map_width = self.map.width;
        let map_height = self.map.height;
        let wraps = self.map.topology == crate::world::Topology::Cylinder;
        let slot_slice = self.map.tiles.slot_slice();
        // Map remembered unseen tiles directly onto dense tile indices in one
        // sequential cursor pass over `TileMemory` / `merged`, replacing
        // per-tile `BTreeMap::get(&pos)` walks across the whole map with O(1)
        // dense array reads while preserving exact tile and output order.
        let cap = match remembered_source {
            RememberedTileSource::Own(memory) => memory.len(),
            RememberedTileSource::Merged(map) => map.len(),
        };
        let mut mem_entries: Vec<(usize, &'a RememberedTile)> = Vec::with_capacity(cap);
        VIEW_MEM_SLOT.with(|slot_cell| {
            let mut slot_of_index = slot_cell.borrow_mut();
            if slot_of_index.len() < tile_count {
                slot_of_index.resize(tile_count, u32::MAX);
            }
            let mut record = |pos: Pos, entry: &'a RememberedTile| {
                let idx_opt = if dense_flat && pos.1 >= 0 && pos.1 < map_height {
                    let mut col = pos.0 + (pos.1 >> 1);
                    if wraps {
                        if col < 0 || col >= map_width {
                            col = col.rem_euclid(map_width);
                        }
                        Some(slot_slice[(pos.1 * map_width + col) as usize] as usize)
                    } else if col >= 0 && col < map_width {
                        Some(slot_slice[(pos.1 * map_width + col) as usize] as usize)
                    } else {
                        None
                    }
                } else {
                    self.map.tiles.index_of(pos)
                };
                if let Some(idx) = idx_opt {
                    if !visible.sees_index(idx, pos) {
                        slot_of_index[idx] = mem_entries.len() as u32;
                        mem_entries.push((idx, entry));
                    }
                }
            };
            match remembered_source {
                RememberedTileSource::Own(memory) => {
                    for (&pos, entry) in memory.iter() {
                        record(pos, entry);
                    }
                }
                RememberedTileSource::Merged(map) => {
                    for (&pos, &(_, entry)) in map.iter() {
                        record(pos, entry);
                    }
                }
            }

            let mut new_tiles = Vec::with_capacity(tile_count);
            for (index, src) in src_tiles.iter().enumerate() {
                if let Some(wonder) = src.wonder {
                    tile_wonders.push(wonder);
                    tile_wonder_indices.push(index);
                }
                let pos = src.pos;
                let (mut tile, is_seen, remembered_owner) = if visible.sees_index(index, pos) {
                    let mut tile = *src;
                    // Strategic resources below our discovery technology must not
                    // become visible merely because the model knows their type.
                    if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                        tile.resource = None;
                    }
                    if tile.terrain == unknown_terrain {
                        unknown_indices.push(index);
                    } else {
                        known_indices.push(index);
                    }
                    (tile, true, None)
                } else {
                    let slot = slot_of_index[index];
                    if slot != u32::MAX {
                        let known_entry = mem_entries[slot as usize].1;
                        let mut tile = known_entry.tile;
                        if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                            tile.resource = None;
                        }
                        if tile.terrain == unknown_terrain {
                            unknown_indices.push(index);
                        } else {
                            known_indices.push(index);
                        }
                        (tile, false, known_entry.owner)
                    } else {
                        let mut tile = unknown_template;
                        tile.pos = pos;
                        unknown_indices.push(index);
                        new_tiles.push(tile);
                        // A probe is an assumption, never knowledge of hidden terrain.
                        continue;
                    }
                };
                if let Some(cid) = tile.owner_city {
                    if let Some(city_owner) = view_cities.owner_of(cid) {
                        if city_owner != pid {
                            if let Some(kind) = tile.district {
                                if kind == spaceport {
                                    foreign_spaceports.push((cid, pos));
                                }
                                if self.district_has_defenses(kind)
                                    && !self.district_is_family(kind, encampment)
                                {
                                    foreign_defending_districts.push((cid, kind, pos));
                                }
                            }
                        }
                    } else {
                        let owner = if is_seen {
                            let o = self.cities.owner_of(cid);
                            if !unseen_border_cids.iter().any(|&(id, _)| id == cid) {
                                unseen_border_cids.push((cid, o));
                            }
                            o
                        } else {
                            remembered_owner
                        };
                        tile.owner_city = None;
                        if let Some(owner) = owner.filter(|owner| *owner != pid) {
                            if !self.players[owner].is_minor && !self.players[owner].is_barbarian {
                                unseen_major_borders.push(pos);
                                unseen_major_border_indices.push(index);
                            }
                            if !self.is_at_war(pid, owner) && !self.has_open_borders(pid, owner) {
                                closed_borders.push(pos);
                                closed_border_indices.push(index);
                            }
                        }
                    }
                }
                new_tiles.push(tile);
            }
            for &(idx, _) in &mem_entries {
                slot_of_index[idx] = u32::MAX;
            }
            target_map.tiles.replace_tiles_in_order(new_tiles);
        });
        Self::grow_decision_view_frontier_on_map(
            target_map,
            view_rules,
            6,
            &known_indices,
            &unknown_indices,
        );
        FreshRedactedViewTiles {
            res: RedactedViewTilesResult {
                tile_wonders,
                foreign_spaceports,
                foreign_defending_districts,
                unseen_major_borders,
                closed_borders,
                view_tiles_delta: None,
            },
            unseen_border_cids,
            unseen_major_border_indices,
            closed_border_indices,
            tile_wonder_indices,
            unknown_indices,
            known_indices,
        }
    }

    fn sync_view_modeled_tiles(
        &self,
        view: &Game,
        pid: usize,
        rules_ptr: usize,
        view_tiles_delta: Option<(u64, &[Pos])>,
    ) -> u64 {
        let cur_chain = view.map.tiles.write_chain();
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if cache.view_modeled.len() <= pid {
            cache.view_modeled.resize_with(pid + 1, || None);
        }
        let slot = cache.view_modeled[pid].get_or_insert_with(CachedViewModeled::default);
        if slot.rules_ptr != rules_ptr {
            slot.own = None;
            slot.rivals.clear();
            slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
            slot.rules_ptr = rules_ptr;
            slot.last_view_tiles_chain = cur_chain;
            return slot.own_tile_epoch;
        }
        if slot.last_view_tiles_chain == cur_chain {
            return slot.own_tile_epoch;
        }
        let single_writes_opt: Option<&[(u64, u64, Option<Pos>)]>;
        let delta_slice_opt: Option<&[Pos]>;
        if let Some((prev_chain, positions)) =
            view_tiles_delta.filter(|&(pc, _)| pc == slot.last_view_tiles_chain)
        {
            let _ = prev_chain;
            delta_slice_opt = Some(positions);
            single_writes_opt = None;
        } else if let Some(w) = view
            .map
            .tiles
            .single_writes_since_chain(slot.last_view_tiles_chain)
            .filter(|w| w.iter().all(|&(_, _, p)| p.is_some()))
        {
            delta_slice_opt = None;
            single_writes_opt = Some(w);
        } else {
            slot.own = None;
            slot.rivals.clear();
            slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
            slot.last_view_tiles_chain = cur_chain;
            return slot.own_tile_epoch;
        }
        slot.last_view_tiles_chain = cur_chain;
        let tf_table = TerrainFlagsTable::get(&view.rules);
        let feitoria = crate::name!("feitoria");
        let monopolies_mode = view.game_mode("monopolies");
        let mut own_dirty = false;
        let mut any_rival = slot.rivals.iter().any(Option::is_some);
        let written_len = delta_slice_opt
            .map(<[Pos]>::len)
            .unwrap_or_else(|| single_writes_opt.map_or(0, <[(u64, u64, Option<Pos>)]>::len));
        for wi in 0..written_len {
            let pos = if let Some(s) = delta_slice_opt {
                s[wi]
            } else {
                single_writes_opt.unwrap()[wi].2.unwrap()
            };
            let Some(tile) = view.map.get(pos) else {
                slot.own = None;
                slot.rivals.clear();
                slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
                return slot.own_tile_epoch;
            };
            let owner_city_obj = tile.owner_city.and_then(|cid| view.cities.get(&cid));
            let owner_is_minor = owner_city_obj.is_some_and(|c| view.players[c.owner].is_minor);
            let non_bonus_resource = tile.resource.is_some_and(|r| {
                tf_table
                    .resource_non_bonus
                    .get(r.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let global_impact = owner_is_minor
                || tile.wonder.is_some()
                || tile.submerged
                || tile.improvement == Some(feitoria)
                || tile.feature.is_some_and(|f| {
                    tf_table
                        .impassable_feature
                        .get(f.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
                || (monopolies_mode && non_bonus_resource);
            if global_impact {
                slot.own = None;
                slot.rivals.clear();
                slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
                return slot.own_tile_epoch;
            }
            if !own_dirty {
                let affects_own = owner_city_obj.is_some_and(|c| c.owner == pid)
                    || tile
                        .owner_city
                        .is_some_and(|cid| view.routes.iter().any(|r| r.dest == cid))
                    || (non_bonus_resource
                        && view
                            .active_trade_deals
                            .iter()
                            .any(|d| d.ends > view.turn && (d.from == pid || d.to == pid)))
                    || view.cities.with_ids_for_owner(pid, |cids| {
                        cids.iter()
                            .any(|cid| view.wdist(view.cities[cid].pos, pos) <= 5)
                    });
                if affects_own {
                    own_dirty = true;
                }
            }
            if any_rival {
                if let Some(city) = owner_city_obj {
                    if city.owner != pid {
                        if let Some(entry) = slot.rivals.get_mut(city.owner) {
                            *entry = None;
                        }
                    }
                }
                if non_bonus_resource {
                    for deal in &view.active_trade_deals {
                        if deal.ends > view.turn {
                            let counterparty = if deal.from == pid { deal.to } else { deal.from };
                            if let Some(entry) = slot.rivals.get_mut(counterparty) {
                                *entry = None;
                            }
                        }
                    }
                }
                for (other, entry) in slot.rivals.iter_mut().enumerate() {
                    if entry.is_none() {
                        continue;
                    }
                    let nearby = view.cities.with_ids_for_owner(other, |cids| {
                        cids.iter()
                            .any(|cid| view.wdist(view.cities[cid].pos, pos) <= 5)
                    });
                    if nearby {
                        *entry = None;
                    }
                }
                any_rival = slot.rivals.iter().any(Option::is_some);
            }
            if own_dirty && !any_rival {
                break;
            }
        }
        if own_dirty {
            slot.own = None;
            slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
        }
        slot.own_tile_epoch
    }

    fn hash_view_public_city(view: &Game, h: &mut StampMix, c: &City, need_follower_counts: bool) {
        h.u64(u64::from(c.id));
        h.usize(c.owner);
        h.pos(c.pos);
        h.u64(c.pop as i64 as u64);
        h.bool(c.is_capital);
        h.usize(c.original_owner);
        h.u64(c.occupied_from.map_or(u64::MAX, |o| o as u64));
        h.bool(c.encampment_pillaged);
        h.usize(c.districts.len());
        for (&d, &dpos) in &c.districts {
            h.u64(u64::from(d.id()));
            h.pos(dpos);
        }
        h.usize(c.defending_districts.len());
        for d in &c.defending_districts {
            h.u64(u64::from(d.kind.id()));
            h.pos(d.pos);
            h.bool(d.pillaged);
        }
        if need_follower_counts {
            h.u64(c.atheist_pressure.to_bits());
            h.usize(c.pressure.len());
            for (rel, amt) in &c.pressure {
                h.bytes(rel.as_bytes());
                h.u64(amt.to_bits());
            }
        } else if let Some(rel) = view.city_religion(c) {
            h.bytes(rel.as_bytes());
        } else {
            h.u64(0);
        }
    }

    fn view_own_modeled_stamp(
        view: &Game,
        pid: usize,
        own_rates_stamp: u64,
        view_suzerains_stamp: u64,
        own_tile_epoch: u64,
        need_follower_counts: bool,
    ) -> u64 {
        let mut h = StampMix::new(0x766f_776e_3031);
        h.u64(own_rates_stamp);
        h.u64(own_tile_epoch);
        h.u64(view_suzerains_stamp);
        h.usize(view.at_war.len());
        for &(a, b) in &view.at_war {
            h.usize(a);
            h.usize(b);
        }
        for p in view.players.iter() {
            if p.id == pid {
                continue;
            }
            h.bytes(p.civ.as_bytes());
            h.bool(p.alive);
            h.u64(p.team.map_or(u64::MAX, |t| t as u64));
            if let Some(gov) = p.government.as_deref() {
                h.bytes(gov.as_bytes());
            } else {
                h.u64(0);
            }
            h.bytes(p.age.as_bytes());
            if let Some(pan) = p.pantheon.as_deref() {
                h.bytes(pan.as_bytes());
            } else {
                h.u64(0);
            }
            if let Some(rel) = p.religion.as_deref() {
                h.bytes(rel.as_bytes());
            } else {
                h.u64(0);
            }
            h.usize(p.religion_beliefs.len());
            for &b in &p.religion_beliefs {
                h.u64(u64::from(b.id()));
            }
            h.usize(p.envoys.len());
            for &(m, cnt) in &p.envoys {
                h.usize(m);
                h.u64(cnt as u64);
            }
            if let Some(al) = p.alliances.get(&pid) {
                h.bytes(al.kind.as_bytes());
                h.u64(al.level as i64 as u64);
                h.bool(al.ends > view.turn);
            } else {
                h.u64(0);
            }
        }
        for city in view.cities.values() {
            if city.owner != pid {
                Self::hash_view_public_city(view, &mut h, city, need_follower_counts);
            }
        }
        h.finish()
    }

    fn view_rival_modeled_stamp(
        view: &Game,
        pid: usize,
        other: usize,
        global_stamp: u64,
        view_suzerains_stamp: u64,
        own_rates_stamp: Option<u64>,
        need_follower_counts: bool,
    ) -> u64 {
        let mut h = StampMix::new(global_stamp);
        h.usize(other);
        h.u64(view_suzerains_stamp);
        let handicap = view.handicap_yield_pct(other);
        h.u64(handicap.food.to_bits());
        h.u64(handicap.production.to_bits());
        h.u64(handicap.gold.to_bits());
        h.u64(handicap.science.to_bits());
        h.u64(handicap.culture.to_bits());
        h.u64(handicap.faith.to_bits());
        let p = &view.players[other];
        h.bytes(p.civ.as_bytes());
        h.bool(p.alive);
        h.bool(p.is_minor);
        h.bool(p.is_barbarian);
        h.bool(p.is_free_city);
        h.u64(p.team.map_or(u64::MAX, |t| t as u64));
        if let Some(gov) = p.government.as_deref() {
            h.bytes(gov.as_bytes());
        } else {
            h.u64(0);
        }
        h.bytes(p.age.as_bytes());
        if let Some(pan) = p.pantheon.as_deref() {
            h.bytes(pan.as_bytes());
        } else {
            h.u64(0);
        }
        if let Some(rel) = p.religion.as_deref() {
            h.bytes(rel.as_bytes());
        } else {
            h.u64(0);
        }
        h.usize(p.religion_beliefs.len());
        for &b in &p.religion_beliefs {
            h.u64(u64::from(b.id()));
        }
        h.usize(p.envoys.len());
        for &(m, cnt) in &p.envoys {
            h.usize(m);
            h.u64(cnt as u64);
        }
        let mut allied_or_routed_with_pid = false;
        if let Some(al) = p.alliances.get(&pid) {
            let active = al.ends > view.turn;
            h.bytes(al.kind.as_bytes());
            h.u64(al.level as i64 as u64);
            h.bool(active);
            if active {
                allied_or_routed_with_pid = true;
            }
        } else {
            h.u64(0);
        }
        let suzerain = if p.is_minor && !p.is_barbarian {
            view.suzerain_of(other)
        } else {
            None
        };
        h.u64(suzerain.map_or(u64::MAX, |s| s as u64));
        for &(a, b) in &view.at_war {
            if a == other || b == other || suzerain == Some(a) || suzerain == Some(b) {
                h.usize(a);
                h.usize(b);
            }
        }
        for deal in &view.active_trade_deals {
            if deal.ends > view.turn && (deal.from == other || deal.to == other) {
                h.u64(u64::from(deal.id));
                h.usize(deal.from);
                h.usize(deal.to);
                for (res, &amt) in &deal.offer.resources {
                    h.bytes(res.as_bytes());
                    h.u64(amt as i64 as u64);
                }
                for (res, &amt) in &deal.request.resources {
                    h.bytes(res.as_bytes());
                    h.u64(amt as i64 as u64);
                }
            }
        }
        for r in &view.routes {
            if view.cities.get(&r.dest).is_some_and(|c| c.owner == other) {
                h.u64(u64::from(r.origin));
                h.u64(u64::from(r.dest));
                h.usize(r.owner);
                h.u64(u64::from(r.ends));
                allied_or_routed_with_pid = true;
            }
        }
        if allied_or_routed_with_pid {
            h.u64(own_rates_stamp.unwrap_or(u64::MAX));
            if own_rates_stamp.is_none() {
                h.u64(view.players.seat_epoch(pid).unwrap_or(u64::MAX));
                h.u64(view.cities.generation());
            }
        }
        let unit_is_military = &TerrainFlagsTable::get(&view.rules).unit_is_military;
        view.cities.with_ids_for_owner(other, |cids| {
            h.usize(cids.len());
            for &cid in cids {
                let c = &view.cities[&cid];
                Self::hash_view_public_city(view, &mut h, c, need_follower_counts);
                let occupants = view
                    .map
                    .tiles
                    .index_of(c.pos)
                    .map(|idx| view.occ.get_index(idx))
                    .unwrap_or(&[]);
                let has_garrison = occupants.iter().any(|id| {
                    let u = &view.units[id];
                    u.owner == other
                        && unit_is_military
                            .get(u.kind.id() as usize)
                            .copied()
                            .unwrap_or(false)
                });
                h.bool(has_garrison);
            }
        });
        h.finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_or_reuse_view_modeled(
        &self,
        view: &mut Game,
        pid: usize,
        own_cities: &[u32],
        met_others: &[usize],
        has_view_city: &[bool],
        met_minors: &[usize],
        carry_yields: bool,
        rates_ctx: Option<&ViewRatesContext>,
        own_rates_stamp: Option<u64>,
        view_tiles_delta: Option<(u64, &[Pos])>,
    ) -> ViewModeledSweep {
        let Some(ctx) = rates_ctx else {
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
            return (own, others);
        };

        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let own_tile_epoch = self.sync_view_modeled_tiles(view, pid, rules_ptr, view_tiles_delta);

        let mut suz_h = StampMix::new(0x7673_757a_3031);
        suz_h.usize(met_minors.len());
        for &minor in met_minors {
            suz_h.usize(minor);
            suz_h.u64(view.suzerain_of(minor).map_or(u64::MAX, |s| s as u64));
        }
        let view_suzerains_stamp = suz_h.finish();

        // 1. Own modeled yields on `view`
        let own_need_followers = ctx.need_follower_counts(view, pid);
        let own_stamp = (!own_cities.is_empty())
            .then(|| {
                own_rates_stamp.map(|ors| {
                    Self::view_own_modeled_stamp(
                        view,
                        pid,
                        ors,
                        view_suzerains_stamp,
                        own_tile_epoch,
                        own_need_followers,
                    )
                })
            })
            .flatten();
        let own_hit = own_stamp.and_then(|stamp| {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .view_modeled
                .get(pid)
                .and_then(Option::as_ref)
                .and_then(|vm| vm.own.as_ref())
                .filter(|e| {
                    e.rules_ptr == rules_ptr
                        && e.stamp == stamp
                        && (!carry_yields || e.own_kept.is_some())
                })
                .map(|e| (e.modeled_own.clone(), e.own_kept.clone()))
        });

        let mut own_computed_to_store: Option<PendingOwnModeled> = None;
        let modeled_own: Vec<(u32, crate::rules::Yields)> = if let Some((cached_own, cached_kept)) =
            own_hit
        {
            if carry_yields {
                if let Some((kept, kept_stamp)) = cached_kept {
                    *view.query_memo.own_yields.borrow_mut() = kept;
                    view.query_memo.own_yields_stamp.set(kept_stamp);
                    view.query_memo
                        .rival_yields_epoch
                        .set(view.map.tiles.epoch());
                }
            }
            if public_rate_audit_enabled() {
                let mut check = view.clone();
                if carry_yields {
                    check.keep_rival_yields(true);
                    check.keep_own_yields(true);
                }
                let _m = check.query_memo();
                for &(cid, y) in &cached_own {
                    let fresh = check.city_yields(cid);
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
                            fresh.food.to_bits(),
                            fresh.production.to_bits(),
                            fresh.gold.to_bits(),
                            fresh.science.to_bits(),
                            fresh.culture.to_bits(),
                            fresh.faith.to_bits(),
                        ),
                        "CIVVIS_PUBLIC_RATE_AUDIT view modeled_own mismatch on turn {} seat {} city {}",
                        self.turn,
                        pid,
                        cid
                    );
                }
                if carry_yields {
                    let got = view.query_memo.own_yields.borrow();
                    let exp = check.query_memo.own_yields.borrow();
                    assert_eq!(got.luxuries, exp.luxuries);
                    assert_eq!(got.plans.len(), exp.plans.len());
                }
            }
            cached_own
        } else if own_cities.is_empty() {
            Vec::new()
        } else {
            let own: Vec<(u32, crate::rules::Yields)> = {
                let _memo = view.query_memo();
                own_cities
                    .iter()
                    .map(|id| (*id, view.city_yields(*id)))
                    .collect()
            };
            if let Some(stamp) = own_stamp {
                let kept_snap = carry_yields.then(|| {
                    (
                        view.query_memo.own_yields.borrow().clone(),
                        view.query_memo.own_yields_stamp.get(),
                    )
                });
                own_computed_to_store = Some((stamp, own.clone(), kept_snap));
            }
            own
        };

        // 2. Rival modeled yields on `view`
        let mut modeled_others: Vec<(usize, (f64, f64))> = Vec::with_capacity(met_others.len());
        let mut missed_rivals: Vec<(usize, usize, u64)> = Vec::new();
        for &other in met_others {
            if !has_view_city[other] {
                let extras = view.player_yield_extras_inner(other, false);
                modeled_others.push((other, (extras.science, extras.culture)));
                continue;
            }
            let r_stamp = Self::view_rival_modeled_stamp(
                view,
                pid,
                other,
                ctx.global_stamp,
                view_suzerains_stamp,
                own_rates_stamp,
                ctx.need_follower_counts(view, other),
            );
            let r_hit = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .view_modeled
                    .get(pid)
                    .and_then(Option::as_ref)
                    .and_then(|vm| vm.rivals.get(other))
                    .and_then(Option::as_ref)
                    .filter(|e| {
                        e.rules_ptr == rules_ptr
                            && e.stamp == r_stamp
                            && (!carry_yields || e.has_kept)
                    })
                    .map(|e| {
                        // Rivals in `view` have empty `policies`/`attached_modifiers`,
                        // so `player_yield_extras_inner` can only be non-zero when
                        // `other` has a religion with a founder belief (whose yield
                        // depends on followers/districts in other players' cities).
                        let rate = if view.players[other].religion.is_some() {
                            let extras = view.player_yield_extras_inner(other, false);
                            let (mut science, mut culture) = (extras.science, extras.culture);
                            for &(s, c) in &e.city_rates {
                                science += s;
                                culture += c;
                            }
                            (science, culture)
                        } else {
                            e.rate
                        };
                        (
                            rate,
                            if carry_yields {
                                Some((
                                    e.kept_yields.clone(),
                                    e.kept_plans.clone(),
                                    e.kept_lux.clone(),
                                ))
                            } else {
                                None
                            },
                        )
                    })
            };
            if let Some((rate, kept_opt)) = r_hit {
                if let Some((ky, kp, kl)) = kept_opt {
                    view.query_memo
                        .rival_yields_epoch
                        .set(view.map.tiles.epoch());
                    let mut rv = view.query_memo.rival_yields.borrow_mut();
                    for (cid, y) in ky {
                        rv.yields.insert(cid, y);
                    }
                    for (cid, p) in kp {
                        rv.plans.insert(cid, p);
                    }
                    if let Some(lux) = kl {
                        rv.luxuries.insert(other, lux);
                    }
                }
                if public_rate_audit_enabled() {
                    let mut check = view.clone();
                    if carry_yields {
                        check.keep_rival_yields(true);
                    }
                    let fresh = check.public_science_and_culture(other);
                    assert_eq!(
                        (rate.0.to_bits(), rate.1.to_bits()),
                        (fresh.0.to_bits(), fresh.1.to_bits()),
                        "CIVVIS_PUBLIC_RATE_AUDIT view modeled_other mismatch on turn {} seat {} rival {}: cached={:?} fresh={:?}",
                        self.turn,
                        pid,
                        other,
                        rate,
                        fresh
                    );
                }
                modeled_others.push((other, rate));
            } else {
                let out_idx = modeled_others.len();
                modeled_others.push((other, (0.0, 0.0)));
                missed_rivals.push((out_idx, other, r_stamp));
            }
        }

        let mut rivals_to_store: Vec<(usize, CachedViewRivalModeled)> = Vec::new();
        if !missed_rivals.is_empty() {
            let _memo = view.query_memo();
            for (out_idx, other, r_stamp) in missed_rivals {
                let (rate, city_rates) = if view.players[other].religion.is_some() {
                    let extras = view.player_yield_extras_inner(other, false);
                    let (mut science, mut culture) = (extras.science, extras.culture);
                    let mut city_rates: Vec<(f64, f64)> = Vec::new();
                    for cid in view.player_city_ids(other) {
                        let yields = view.city_yields(cid);
                        city_rates.push((yields.science, yields.culture));
                        science += yields.science;
                        culture += yields.culture;
                    }
                    ((science, culture), city_rates)
                } else {
                    (view.public_science_and_culture(other), Vec::new())
                };
                modeled_others[out_idx].1 = rate;
                let (kept_yields, kept_plans, kept_lux, has_kept) = if carry_yields {
                    let rv = view.query_memo.rival_yields.borrow();
                    let mut ky = Vec::new();
                    let mut kp = Vec::new();
                    view.cities.with_ids_for_owner(other, |cids| {
                        for &cid in cids {
                            if let Some(&y) = rv.yields.get(&cid) {
                                ky.push((cid, y));
                            }
                            if let Some(p) = rv.plans.get(&cid) {
                                kp.push((cid, p.clone()));
                            }
                        }
                    });
                    let kl = rv.luxuries.get(&other).cloned();
                    (ky, kp, kl, true)
                } else {
                    (Vec::new(), Vec::new(), None, false)
                };
                rivals_to_store.push((
                    other,
                    CachedViewRivalModeled {
                        rules_ptr,
                        stamp: r_stamp,
                        rate,
                        city_rates,
                        kept_yields,
                        kept_plans,
                        kept_lux,
                        has_kept,
                    },
                ));
            }
        }

        if own_computed_to_store.is_some() || !rivals_to_store.is_empty() {
            let mut cache = self.query_memo.public_city_rates.borrow_mut();
            if cache.view_modeled.len() <= pid {
                cache.view_modeled.resize_with(pid + 1, || None);
            }
            let vm = cache.view_modeled[pid].get_or_insert_with(CachedViewModeled::default);
            vm.rules_ptr = rules_ptr;
            vm.last_view_tiles_chain = view.map.tiles.write_chain();
            if let Some((stamp, own_vec, own_kept)) = own_computed_to_store {
                vm.own = Some(CachedViewOwnModeled {
                    rules_ptr,
                    stamp,
                    modeled_own: own_vec,
                    own_kept,
                });
            }
            for (other, entry) in rivals_to_store {
                if vm.rivals.len() <= other {
                    vm.rivals.resize_with(other + 1, || None);
                }
                vm.rivals[other] = Some(entry);
            }
        }

        (modeled_own, modeled_others)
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
    fn grow_decision_view_frontier_on_map(
        map: &mut WorldMap,
        rules: &Arc<Rules>,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
    ) {
        if depth == 0 || unknown_indices.is_empty() || known_indices.is_empty() {
            return;
        }
        let Some((neighbors, tiles)) = map.indexed_tiles_bulk_mut() else {
            Self::grow_frontier_by_position_on_map(map, rules, depth);
            return;
        };
        Self::grow_decision_view_frontier_on_slices(
            neighbors,
            tiles,
            rules,
            depth,
            known_indices,
            unknown_indices,
        );
    }

    fn grow_decision_view_frontier_on_slices(
        neighbors: &[crate::world::NeighborIndices],
        tiles: &mut [Tile],
        rules: &Arc<Rules>,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
    ) {
        if depth == 0 || unknown_indices.is_empty() || known_indices.is_empty() {
            return;
        }
        let tile_count = tiles.len();
        const SEEN_UNKNOWN: u8 = 4;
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
                land_edge,
                sea_edge,
                next,
                ..
            } = &mut *scratch;
            // Mark every unknown tile in the L1-resident byte array so
            // neighbor checks skip non-unknown / deep-fog tiles without
            // fetching 160-byte `Tile` entries from `tiles`.
            for &u in unknown_indices {
                seen[u] = SEEN_UNKNOWN;
            }
            with_rules_terrain_flags(rules, |terrain_flags, impassable_feature| {
                if unknown_indices.len() <= known_indices.len() {
                    for &u in unknown_indices {
                        let mut hit_land = false;
                        let mut hit_sea = false;
                        for &nb in neighbors[u].as_slice() {
                            let nb = nb as usize;
                            if (seen[nb] & SEEN_UNKNOWN) != 0 {
                                continue;
                            }
                            let tile = &tiles[nb];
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
                        // Skip interior explored tiles whose 6 neighbors are
                        // all known using only the L1-resident `seen` byte
                        // array, avoiding ~90% of 160-byte `Tile` loads and
                        // terrain/feature table lookups.
                        let nbrs = neighbors[k].as_slice();
                        if !nbrs
                            .iter()
                            .any(|&nb| (seen[nb as usize] & SEEN_UNKNOWN) != 0)
                        {
                            continue;
                        }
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
                        let want_mask = SEEN_UNKNOWN | bit;
                        for &nb in nbrs {
                            let nb = nb as usize;
                            if (seen[nb] & want_mask) != SEEN_UNKNOWN {
                                continue;
                            }
                            let u_tile = &mut tiles[nb];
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
                    let want_mask = SEEN_UNKNOWN | bit;
                    for _ in 1..depth {
                        next.clear();
                        for &index in edge.iter() {
                            for &neighbor in neighbors[index].as_slice() {
                                let neighbor = neighbor as usize;
                                if (seen[neighbor] & want_mask) != SEEN_UNKNOWN {
                                    continue;
                                }
                                let tile = &mut tiles[neighbor];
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
                        std::mem::swap(edge, next);
                    }
                }
            }
            for &u in unknown_indices {
                seen[u] = 0;
            }
        });
    }

    /// Exact local delta update of `assumed_traversable` / `assumed_navigable`
    /// when a small set of tiles flipped from `unknown` to `known` or changed
    /// `terrain`/`feature`. Only unknown tiles within `depth` unknown steps of
    /// `changed_indices` can change value, and their exact distance-`<= depth`
    /// reach depends only on unknown tiles within `depth - 1` unknown steps of
    /// that affected set and their adjacent known tiles.
    #[allow(clippy::too_many_arguments)]
    fn update_decision_view_frontier_delta_in_place(
        neighbors: &[crate::world::NeighborIndices],
        tiles: &mut [Tile],
        rules: &Arc<Rules>,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
        changed_indices: &[usize],
        unknown_terrain: Name,
    ) {
        if depth == 0
            || unknown_indices.is_empty()
            || known_indices.is_empty()
            || changed_indices.is_empty()
        {
            return;
        }
        let tile_count = tiles.len();
        const MARK_AFFECTED: u8 = 4;
        const MARK_SEARCH: u8 = 8;
        let need_full = FRONTIER_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen.len() < tile_count {
                scratch.seen.resize(tile_count, 0);
            }
            let FrontierScratch {
                seen,
                land_edge,
                sea_edge,
                next,
                affected_unknown,
                search_unknown,
                bfs_cur,
            } = &mut *scratch;
            affected_unknown.clear();
            bfs_cur.clear();
            bfs_cur.extend_from_slice(changed_indices);
            for _ in 0..depth {
                next.clear();
                for &cur in bfs_cur.iter() {
                    for &nb in neighbors[cur].as_slice() {
                        let nb = nb as usize;
                        if (seen[nb] & MARK_AFFECTED) == 0 && tiles[nb].terrain == unknown_terrain {
                            seen[nb] = MARK_AFFECTED;
                            affected_unknown.push(nb);
                            next.push(nb);
                        }
                    }
                }
                if next.is_empty() {
                    break;
                }
                std::mem::swap(bfs_cur, next);
            }
            if affected_unknown.is_empty() {
                return false;
            }
            if affected_unknown.len().saturating_mul(3) >= unknown_indices.len() {
                for &u in affected_unknown.iter() {
                    seen[u] = 0;
                }
                return true;
            }
            search_unknown.clear();
            bfs_cur.clear();
            for &u in affected_unknown.iter() {
                let t = &mut tiles[u];
                t.assumed_traversable = false;
                t.assumed_navigable = false;
                seen[u] = MARK_AFFECTED | MARK_SEARCH;
                search_unknown.push(u);
                bfs_cur.push(u);
            }
            for _ in 1..depth {
                next.clear();
                for &cur in bfs_cur.iter() {
                    for &nb in neighbors[cur].as_slice() {
                        let nb = nb as usize;
                        if (seen[nb] & MARK_SEARCH) == 0 && tiles[nb].terrain == unknown_terrain {
                            seen[nb] |= MARK_SEARCH;
                            search_unknown.push(nb);
                            next.push(nb);
                        }
                    }
                }
                if next.is_empty() {
                    break;
                }
                std::mem::swap(bfs_cur, next);
            }
            land_edge.clear();
            sea_edge.clear();
            with_rules_terrain_flags(rules, |terrain_flags, impassable_feature| {
                for &u in search_unknown.iter() {
                    let mut hit_land = false;
                    let mut hit_sea = false;
                    for &nb in neighbors[u].as_slice() {
                        let nb = nb as usize;
                        if (seen[nb] & MARK_SEARCH) != 0 {
                            continue;
                        }
                        let nt = &tiles[nb];
                        let tf = terrain_flags
                            .get(nt.terrain.id() as usize)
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
                            && !nt.feature.is_some_and(|f| {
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
                    if hit_land {
                        seen[u] |= 1;
                        land_edge.push(u);
                        if (seen[u] & MARK_AFFECTED) != 0 {
                            tiles[u].assumed_traversable = true;
                        }
                    }
                    if hit_sea {
                        seen[u] |= 2;
                        sea_edge.push(u);
                        if (seen[u] & MARK_AFFECTED) != 0 {
                            tiles[u].assumed_navigable = true;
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
                    let want_mask = MARK_SEARCH | bit;
                    for _ in 1..depth {
                        next.clear();
                        for &index in edge.iter() {
                            for &neighbor in neighbors[index].as_slice() {
                                let neighbor = neighbor as usize;
                                if (seen[neighbor] & want_mask) != MARK_SEARCH {
                                    continue;
                                }
                                seen[neighbor] |= bit;
                                if (seen[neighbor] & MARK_AFFECTED) != 0 {
                                    if domain == 0 {
                                        tiles[neighbor].assumed_traversable = true;
                                    } else {
                                        tiles[neighbor].assumed_navigable = true;
                                    }
                                }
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
            for &u in search_unknown.iter() {
                seen[u] = 0;
            }
            false
        });
        if need_full {
            for &u in unknown_indices {
                tiles[u].assumed_traversable = false;
                tiles[u].assumed_navigable = false;
            }
            Self::grow_decision_view_frontier_on_slices(
                neighbors,
                tiles,
                rules,
                depth,
                known_indices,
                unknown_indices,
            );
        }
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
        Self::grow_frontier_by_position_on_map(&mut self.map, &self.rules, depth);
    }

    fn grow_frontier_by_position_on_map(map: &mut WorldMap, rules: &Rules, depth: u32) {
        let mut seen = vec![false; map.tiles.len()];
        for water in [false, true] {
            seen.fill(false);
            // A tile the grid holds outside its own rectangle has no slot to
            // look a neighbour up by. No map the game builds has one; a
            // hand-built one that does keeps the ordered set for those tiles.
            let mut unslotted: BTreeSet<Pos> = BTreeSet::new();
            let mut edge: Vec<Pos> = Vec::new();
            for (index, tile) in map.tiles.values().enumerate() {
                if !rules.is_unknown(tile)
                    && rules.is_water(tile) == water
                    && (!water || rules.is_passable(tile))
                {
                    seen[index] = true;
                    edge.push(tile.pos);
                    if map.tiles.index_of(tile.pos) != Some(index) {
                        unslotted.insert(tile.pos);
                    }
                }
            }
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in map.neighbors(pos) {
                        let slot = map.tiles.index_of(neighbour);
                        let reached = match slot {
                            Some(index) => seen[index],
                            None => unslotted.contains(&neighbour),
                        };
                        if reached {
                            continue;
                        }
                        if let Some(tile) = map.tiles.get_mut(&neighbour) {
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

    #[test]
    fn decision_view_reuses_and_delta_patches_tiles_and_caches_loyalty_and_modeled_yields() {
        let mut g = Game::new_full(2, 40, 26, 77, 250, 0, false);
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
        g.refresh_player_visibility(0);
        g.refresh_player_visibility(1);

        // 1. Two consecutive views with unchanged board share the exact redacted
        // `TileGrid` (`Arc::ptr_eq` + identical `write_chain`) and reuse loyalty
        // and modeled calibration caches bit-identically.
        let v1 = g.player_decision_view(0);
        let v2 = g.player_decision_view(0);
        assert!(
            v1.map.tiles.shares_tiles_with(&v2.map.tiles),
            "unchanged consecutive decision views must share TileGrid Arc"
        );
        assert_eq!(v1.map.tiles.write_chain(), v2.map.tiles.write_chain());
        assert_eq!(
            v1.observed_city_loyalty_per_turn,
            v2.observed_city_loyalty_per_turn
        );
        assert_view_matches_direct(&g, &v2, 1);
        assert_eq!(
            v1.query_memo.own_yields.borrow().yields,
            v2.query_memo.own_yields.borrow().yields
        );
        assert_eq!(
            v1.query_memo.own_yields.borrow().luxuries,
            v2.query_memo.own_yields.borrow().luxuries
        );
        assert_eq!(
            v1.query_memo.rival_yields.borrow().yields,
            v2.query_memo.rival_yields.borrow().yields
        );

        // 2. Improving an own visible tile delta-patches `view.map.tiles` in place
        // via `get_mut`, preserving `writes_since` lineage for downstream caches
        // (`attack_envelopes`, `settlement_value`) and recomputing own modeled
        // yields accurately.
        let c0 = g.cities.ids_for_owner(0)[0];
        let tile_pos = g.cities[&c0]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != g.cities[&c0].pos)
            .expect("own workable tile");
        g.map.tiles.get_mut(&tile_pos).unwrap().improvement = Some(crate::name!("mine"));
        g.refresh_player_visibility(0);
        let v3 = g.player_decision_view(0);
        let delta = v3
            .map
            .tiles
            .writes_since(v2.map.tiles.write_chain())
            .expect("own tile edit should preserve view TileGrid write_chain lineage");
        assert_eq!(delta, vec![tile_pos]);
        assert_eq!(
            v3.map.get(tile_pos).unwrap().improvement,
            Some(crate::name!("mine"))
        );
        assert_view_matches_direct(&g, &v3, 1);
        let fresh_v3 = g.clone().player_decision_view(0);
        assert_eq!(
            v3.observed_city_yield_adjustments,
            fresh_v3.observed_city_yield_adjustments
        );
        assert_eq!(
            v3.observed_city_loyalty_per_turn,
            fresh_v3.observed_city_loyalty_per_turn
        );

        // 3. Loyalty-relevant mutation (age shift) invalidates cached observed
        // loyalty bit-identically.
        let prev_loyalty = v3.observed_city_loyalty_per_turn[&c0];
        g.players[0].age = "dark".to_string();
        let v4 = g.player_decision_view(0);
        let fresh_v4 = g.clone().player_decision_view(0);
        assert_eq!(
            v4.observed_city_loyalty_per_turn[&c0].to_bits(),
            fresh_v4.observed_city_loyalty_per_turn[&c0].to_bits()
        );
        let _ = prev_loyalty;
    }
}
