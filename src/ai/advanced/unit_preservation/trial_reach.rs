//! A retreat's trial stands share the enemy reaches the move cannot touch.
//!
//! `preserve_unit_actions` picks a withdrawn unit's stand by trying each one:
//! it copies the board, moves the unit (and a companion Settler) there, and
//! forecasts the replies. Each forecast flooded every visible hostile twice
//! over — its strike reach, then its strike reach again from every tile it
//! can reach (`DangerField::second_turn`) — and nothing carried from one
//! trial to the next, although a trial differs from the board it was taken
//! from only where our units moved. On a late production-genome screen that
//! was 9% of all samples (`preserve_unit_actions` 15.5%, `strike_reach_of`
//! 11.4%).
//!
//! [`TrialReach`] reads each hostile once on the loop's starting board and
//! records what the answer read: every tile its floods relaxed, and how far
//! past them its attack looks. A trial keeps the answer unless something it
//! read changed:
//!
//! - **a unit that differs** between the boards (moved, added, removed, or
//!   any field) on or next to a relaxed tile. The floods read other units
//!   only there: stacking on the tile itself, and from the ring around it,
//!   zone of control and the hostile's own support units. A melee target is a
//!   stand's neighbour, and its test reads only that tile. Units do not block
//!   line of sight.
//! - **a map write** (`TileGrid::writes_since`) within the farthest relaxed
//!   tile plus the attack range and one: tile costs, borders, cliffs and
//!   rivers along the floods and one step beyond, and line of sight out to
//!   the range — the radius the per-enemy envelopes use (#5361), one wider.
//! - **anything global**: the turn, the belligerence or city fingerprint the
//!   envelopes key on, a fighter's patrol (it blocks entry anywhere), or a map
//!   history that cannot be followed back. Then every hostile is read fresh.
//!
//! The second turn is kept by piece rather than whole (see [`SecondTurn`]):
//! where the hostile can stand on a fresh turn, and its strike reach from each
//! stand, populated lazily per stand only when a queried tile lies within the
//! hostile's exact two-turn movement-plus-range bound and stopping on the first
//! stand that can strike the queried tile. A hostile that itself differs
//! between the boards keeps no piece.
//!
//! Air units are always read fresh: their disk follows the operation origin,
//! not a flood. Nothing is kept on a mirrored board, whose strike reach is
//! the host's. `CIVVIS_TRIAL_REACH_AUDIT=1` re-reads every kept answer and
//! reports any that differ, which is how a missing read gets named.

use std::sync::{Arc, OnceLock};

use super::super::battle_planner::{
    fresh_turn_stands, hostile_in_field, mirrored_board, strike_reach_from, strike_reach_of,
    strike_reach_reading, widen_to_the_second_turn, HostileReach,
};
#[cfg(test)]
use super::super::battle_planner::{strike_reach_from_into_bits, with_strike_bits, DangerField};
use crate::ai::BasicAi;
use crate::fast_map::FastMap;
use crate::game::Game;
use crate::name::Name;
use crate::shared_sort::SharedSort;
use crate::Pos;

struct CachedRulesMoveFloors {
    rules: std::sync::Weak<crate::rules::Rules>,
    min_terrain_cost: f64,
    rules_max_adj_move: f64,
    rules_max_naval_wonder: f64,
}

type RulesMoveFloorsSlot = Option<CachedRulesMoveFloors>;
type MapRoadMinSlot = Option<(crate::world::TileGridWeak, u64, f64)>;

thread_local! {
    static READS_SCRATCH: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
    static RULES_MOVE_FLOORS_CACHE: std::cell::RefCell<[RulesMoveFloorsSlot; 4]> =
        const { std::cell::RefCell::new([None, None, None, None]) };
    static MAP_ROAD_MIN_CACHE: std::cell::RefCell<[MapRoadMinSlot; 2]> =
        const { std::cell::RefCell::new([None, None]) };
}

fn audit_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CIVVIS_TRIAL_REACH_AUDIT").is_some())
}

struct TrialReachNames {
    golden_gate_bridge: Name,
    war_cart: Name,
    maryannu_chariot_archer: Name,
    naval_movement: Name,
    embarked_movement: Name,
    movement: Name,
    unit_movement: Name,
    levied_unit_movement: Name,
    giant_death_robot: Name,
    gdr_movement: Name,
}

impl TrialReachNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<TrialReachNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            golden_gate_bridge: Name::new("golden_gate_bridge"),
            war_cart: Name::new("war_cart"),
            maryannu_chariot_archer: Name::new("maryannu_chariot_archer"),
            naval_movement: Name::new("naval_movement"),
            embarked_movement: Name::new("embarked_movement"),
            movement: Name::new("movement"),
            unit_movement: Name::new("unit_movement"),
            levied_unit_movement: Name::new("levied_unit_movement"),
            giant_death_robot: Name::new("giant_death_robot"),
            gdr_movement: Name::new("gdr_movement"),
        })
    }
}

#[inline]
fn road_min_cost(max_road: u8, has_ggb: bool) -> f64 {
    if max_road >= 5 {
        0.25
    } else if max_road == 4 || has_ggb {
        0.5
    } else if max_road == 3 {
        0.75
    } else {
        1.0
    }
}

fn rules_movement_floors(rules: &Arc<crate::rules::Rules>) -> (f64, f64, f64) {
    let compute = || {
        let min_terrain = rules
            .terrains
            .values()
            .map(|s| s.move_cost)
            .fold(1.0_f64, f64::min);
        let min_feature = rules
            .features
            .values()
            .map(|s| s.move_cost)
            .fold(0.0_f64, f64::min);
        let min_terrain_cost = (min_terrain + min_feature).clamp(0.0, 1.0);
        let rules_max_adj_move = rules
            .units
            .values()
            .filter_map(|spec| spec.effects.get("adjacent_movement").copied())
            .fold(0.0_f64, f64::max);
        let rules_max_naval_wonder: f64 = rules
            .wonders
            .values()
            .filter_map(|spec| spec.effects.get("naval_movement").copied())
            .filter(|&v| v > 0.0)
            .sum();
        (min_terrain_cost, rules_max_adj_move, rules_max_naval_wonder)
    };
    if Arc::strong_count(rules) > 1 {
        let ptr = Arc::as_ptr(rules);
        return RULES_MOVE_FLOORS_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(idx) = slots.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|s| std::ptr::eq(s.rules.as_ptr(), ptr))
            }) {
                if idx > 0 {
                    slots[..=idx].rotate_right(1);
                }
                let hit = slots[0].as_ref().unwrap();
                return (
                    hit.min_terrain_cost,
                    hit.rules_max_adj_move,
                    hit.rules_max_naval_wonder,
                );
            }
            let (min_terrain_cost, rules_max_adj_move, rules_max_naval_wonder) = compute();
            slots.rotate_right(1);
            slots[0] = Some(CachedRulesMoveFloors {
                rules: Arc::downgrade(rules),
                min_terrain_cost,
                rules_max_adj_move,
                rules_max_naval_wonder,
            });
            (min_terrain_cost, rules_max_adj_move, rules_max_naval_wonder)
        });
    }
    compute()
}

fn map_base_road_min(g: &Game) -> f64 {
    let weak = g.map.tiles.weak_token();
    let chain = g.map.tiles.write_chain();
    MAP_ROAD_MIN_CACHE.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some((w, c, v)) = slots[0].as_ref() {
            if *w == weak && *c == chain {
                return *v;
            }
        }
        if let Some((w, c, v)) = slots[1].as_ref() {
            if *w == weak && *c == chain {
                let val = *v;
                slots.swap(0, 1);
                return val;
            }
        }
        let ggb = TrialReachNames::get().golden_gate_bridge;
        let mut max_road = 0u8;
        let mut has_ggb = false;
        for tile in g.map.tiles.values().as_slice() {
            if tile.road > max_road {
                max_road = tile.road;
            }
            if tile.wonder == Some(ggb) {
                has_ggb = true;
            }
            if max_road >= 5 {
                break;
            }
        }
        let val = road_min_cost(max_road, has_ggb);
        slots[1] = slots[0].take();
        slots[0] = Some((weak, chain, val));
        val
    })
}

fn board_movement_floors(g: &Game) -> (f64, f64, f64, f64, bool) {
    let exotic_topology = g.map.sphere().is_some() || g.map.turns_over();
    let (min_terrain_cost, rules_max_adj_move, rules_max_naval_wonder) =
        rules_movement_floors(&g.rules);
    let base_road_min = map_base_road_min(g);
    (
        min_terrain_cost,
        base_road_min,
        rules_max_adj_move,
        rules_max_naval_wonder,
        exotic_topology,
    )
}

/// Exact sound upper bound on how many hexes a military hostile `id` can
/// traverse in one fresh turn from any tile on `g`, or `None` when the unit
/// or topology cannot be bounded (air units, mirrored boards, exotic
/// topologies, or zero-cost terrain).
fn hostile_max_one_turn_steps(
    g: &Game,
    pid: usize,
    id: u32,
    min_step: f64,
    rules_max_adj_move: f64,
    rules_max_naval_wonder: f64,
    exotic_topology: bool,
) -> Option<i32> {
    if exotic_topology || min_step <= 0.0 || mirrored_board(g, pid) {
        return None;
    }
    let unit = g.units.get(&id)?;
    let spec = &g.rules.units[unit.kind];
    if spec.domain.as_deref() == Some("air") {
        return None;
    }
    let names = TrialReachNames::get();
    let owner = unit.owner;
    let sea = spec.domain.as_deref() == Some("sea");
    let naval_tree = g.tree_effect(owner, names.naval_movement);
    let naval_wonder = rules_max_naval_wonder;
    let base_terrain = if sea {
        spec.moves + naval_tree + naval_wonder
    } else {
        let mut b = spec.moves;
        if unit.kind == names.war_cart || unit.kind == names.maryannu_chariot_archer {
            b = b.max(4.0);
        }
        let embarked = 2.0
            + naval_tree
            + g.tree_effect(owner, names.embarked_movement)
            + if g.has_ability(owner, "mana") {
                2.0
            } else {
                0.0
            }
            + naval_wonder;
        b.max(embarked)
    };
    let promo = if unit.promotions.is_empty() {
        0.0
    } else {
        g.promotion_effect(unit, names.movement)
    };
    let civ_move = g.civ_effect(owner, names.unit_movement)
        + if unit.levied_from.is_some() {
            g.civ_effect(owner, names.levied_unit_movement)
        } else {
            0.0
        };
    let gdr_move = if unit.kind == names.giant_death_robot {
        g.tree_effect(owner, names.gdr_movement)
    } else {
        0.0
    };
    let emergency = if g.active_emergencies.is_empty() {
        0.0
    } else {
        1.0
    };
    let adj = if rules_max_adj_move > 0.0 {
        let mask = g.units.support_owners_mask(&g.rules);
        let bit = if owner < 63 {
            1u64 << owner
        } else {
            1u64 << 63
        };
        if (mask & bit) != 0 {
            rules_max_adj_move
        } else {
            0.0
        }
    } else {
        0.0
    };
    let max_moves = (base_terrain
        + promo
        + unit.bonus_moves
        + civ_move
        + gdr_move
        + spec.clear_terrain_start_movement
        + emergency
        + adj)
        .max(g.unit_max_moves(id));
    if !max_moves.is_finite() || max_moves < 0.0 {
        return None;
    }
    Some((max_moves / min_step + 1e-6).ceil() as i32)
}

/// What one reading of a hostile read off the board.
#[derive(Clone)]
struct Reads {
    /// Trimmed bitset slice over `TileGrid` indices (`base_word..base_word + words.len()`)
    /// marking every relaxed tile and its neighbours without allocating or sorting
    /// a `Vec<Pos>` per stand.
    base_word: usize,
    words: Box<[u64]>,
    /// Rare off-grid fallback for positions outside `TileGrid::index_of`.
    extra: Vec<Pos>,
    centre: Pos,
    /// How far from `centre` a map write can change the answer.
    radius: i32,
}

impl Reads {
    fn of(g: &Game, centre: Pos, relaxed: &[Pos], range: i32) -> Self {
        let mut farthest = 0i32;
        let word_count = g.map.tiles.len().div_ceil(64);
        let mut extra = Vec::new();
        let (base_word, words) = READS_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.len() < word_count {
                scratch.resize(word_count, 0);
            }
            let mut min_word = usize::MAX;
            let mut max_word = 0usize;
            let mut mark = |idx: usize| {
                let w = idx >> 6;
                scratch[w] |= 1u64 << (idx & 63);
                if w < min_word {
                    min_word = w;
                }
                if w > max_word {
                    max_word = w;
                }
            };
            for &tile in relaxed {
                let d = g.wdist(centre, tile);
                if d > farthest {
                    farthest = d;
                }
                if let Some(idx) = g.map.tiles.index_of(tile) {
                    mark(idx);
                    for &ni in g.map.neighbor_indices(idx).as_slice() {
                        mark(ni as usize);
                    }
                } else {
                    extra.push(tile);
                    for neighbor in g.nbrs(tile) {
                        if let Some(ni) = g.map.tiles.index_of(neighbor) {
                            mark(ni);
                        } else {
                            extra.push(neighbor);
                        }
                    }
                }
            }
            if min_word == usize::MAX {
                (0, Box::<[u64]>::default())
            } else {
                let slice = scratch[min_word..=max_word].to_vec().into_boxed_slice();
                scratch[min_word..=max_word].fill(0);
                (min_word, slice)
            }
        });
        Reads {
            base_word,
            words,
            extra,
            centre,
            radius: farthest + range.max(1) + 1,
        }
    }

    #[inline]
    fn contains(&self, g: &Game, tile: Pos) -> bool {
        if let Some(idx) = g.map.tiles.index_of(tile) {
            let w = idx >> 6;
            if w >= self.base_word {
                if let Some(&word) = self.words.get(w - self.base_word) {
                    if (word >> (idx & 63)) & 1 != 0 {
                        return true;
                    }
                }
            }
        }
        !self.extra.is_empty() && self.extra.contains(&tile)
    }

    fn hold(&self, g: &Game, change: &Change) -> bool {
        change.units.iter().all(|&tile| !self.contains(g, tile))
            && change
                .written
                .iter()
                .all(|tile| g.wdist(*tile, self.centre) > self.radius)
    }
}

/// How a trial board differs from the base board.
struct Change {
    /// Where a unit that differs stood on either board, ascending.
    units: Vec<Pos>,
    /// Every tile written since the base board, ascending.
    written: Vec<Pos>,
}

/// One hostile, read on the base board.
struct Hostile {
    /// `strike_reach_of`: what `unit_preservation` reads on turn 1.
    strike: HostileReach,
    /// `Game::attack_reach`: populated only for unit tests verifying full
    /// `DangerField` parity against `TrialReach::first_field`.
    #[cfg(test)]
    flood: Option<Arc<[Pos]>>,
    first: Reads,
    /// Its second turn, by piece. Filled lazily on first second-turn query.
    second: Option<SecondTurn>,
}

/// One hostile's second turn on the base board, kept by piece, because a
/// retreat trial moves one of our units and touches few of them: where the
/// hostile can stand on a fresh turn, and its strike reach from each stand
/// that a queried tile actually needed, each beside what it read.
struct SecondTurn {
    /// `fresh_turn_stands` and what that flood read.
    stands: Vec<Pos>,
    stands_read: Reads,
    /// `strike_reach_from` each stand, populated lazily per stand.
    from: FastMap<Pos, (Vec<Pos>, Reads)>,
    range: i32,
}

/// The hostiles' reaches on the board a retreat loop starts from, kept for
/// the trial boards it takes from that board. See the module header.
pub(super) struct TrialReach {
    pid: usize,
    base: Game,
    /// `base`, lazily cloned on the first second-turn query.
    probe: Option<Game>,
    stamp: (u32, u64, u64),
    chain: u64,
    keep: bool,
    min_terrain_cost: f64,
    base_road_min: f64,
    rules_max_adj_move: f64,
    rules_max_naval_wonder: f64,
    exotic_topology: bool,
    base_support_mask: u64,
    /// Cached `(range, max_one_turn_steps)` on `base` (valid when `same_chain`,
    /// `support_owners_mask == base_support_mask`, and the hostile is unchanged).
    hostile_bounds: FastMap<u32, (i32, Option<i32>)>,
    /// `None` for a hostile that is read fresh on every trial (an air unit,
    /// or one the base board does not hold).
    hostiles: FastMap<u32, Option<Hostile>>,
    /// How many hostile reaches a trial kept (first and second turn).
    #[cfg(test)]
    pub(super) kept: usize,
}

impl TrialReach {
    pub(super) fn new(g: &Game, pid: usize) -> Self {
        let (
            min_terrain_cost,
            base_road_min,
            rules_max_adj_move,
            rules_max_naval_wonder,
            exotic_topology,
        ) = board_movement_floors(g);
        let base_support_mask = g.units.support_owners_mask(&g.rules);
        Self {
            pid,
            base: g.speculative_clone(),
            probe: None,
            stamp: Self::stamp(g),
            chain: g.map.tiles.write_chain(),
            keep: !mirrored_board(g, pid),
            min_terrain_cost,
            base_road_min,
            rules_max_adj_move,
            rules_max_naval_wonder,
            exotic_topology,
            base_support_mask,
            hostile_bounds: FastMap::default(),
            hostiles: FastMap::default(),
            #[cfg(test)]
            kept: 0,
        }
    }

    fn stamp(g: &Game) -> (u32, u64, u64) {
        (
            g.turn,
            BasicAi::envelope_belligerence_fingerprint(g),
            BasicAi::envelope_city_fingerprint(g),
        )
    }

    fn min_step_for_trial(&self, trial: &Game, change: Option<&Change>) -> f64 {
        if trial.map.tiles.write_chain() == self.chain {
            return self.min_terrain_cost.min(self.base_road_min);
        }
        let mut road_min = self.base_road_min;
        let ggb = TrialReachNames::get().golden_gate_bridge;
        match change {
            Some(change) => {
                for &pos in &change.written {
                    if let Some(tile) = trial.map.get(pos) {
                        road_min = road_min.min(road_min_cost(tile.road, tile.wonder == Some(ggb)));
                    }
                }
            }
            None => {
                let mut max_road = 0u8;
                let mut has_ggb = false;
                for tile in trial.map.tiles.values().as_slice() {
                    if tile.road > max_road {
                        max_road = tile.road;
                    }
                    if tile.wonder == Some(ggb) {
                        has_ggb = true;
                    }
                }
                road_min = road_min_cost(max_road, has_ggb);
            }
        }
        self.min_terrain_cost.min(road_min)
    }

    /// How `trial` differs from the base board, or `None` when that cannot be
    /// told or the difference can reach anything.
    fn change(&self, trial: &Game) -> Option<Change> {
        if !self.keep || Self::stamp(trial) != self.stamp {
            return None;
        }
        let mut written = trial.map.tiles.writes_since(self.chain)?;
        written.sort_unstable();
        written.dedup();
        let mut units = Vec::new();
        let mut matched = 0usize;
        for (id, now) in trial.units.iter() {
            match self.base.units.get(id) {
                Some(was) => {
                    matched += 1;
                    if std::ptr::eq(was, now) || was == now {
                        continue;
                    }
                    if was.air_patrol || now.air_patrol {
                        return None;
                    }
                    units.push(was.pos);
                    units.push(now.pos);
                }
                None => {
                    if now.air_patrol {
                        return None;
                    }
                    units.push(now.pos);
                }
            }
        }
        if matched != self.base.units.len() {
            for (id, was) in self.base.units.iter() {
                if !trial.units.contains_key(id) {
                    if was.air_patrol {
                        return None;
                    }
                    units.push(was.pos);
                }
            }
        }
        units.sort_unstable();
        units.dedup();
        Some(Change { units, written })
    }

    /// One hostile's first-turn strike reach on the base board, read once.
    fn hostile(&mut self, id: u32) -> Option<&mut Hostile> {
        if !self.hostiles.contains_key(&id) {
            let read = self.read(id);
            self.hostiles.insert(id, read);
        }
        self.hostiles.get_mut(&id).and_then(Option::as_mut)
    }

    fn read(&self, id: u32) -> Option<Hostile> {
        let g = &self.base;
        let unit = g.units.get(&id)?;
        if g.rules.units[unit.kind].domain.as_deref() == Some("air") {
            return None;
        }
        let mut relaxed = vec![unit.pos];
        let strike = strike_reach_reading(g, self.pid, id, Some(&mut relaxed));
        Some(Hostile {
            strike: HostileReach::new(Arc::from(strike)),
            #[cfg(test)]
            flood: None,
            first: Reads::of(g, unit.pos, &relaxed, g.unit_attack_range(id)),
            second: None,
        })
    }

    /// Ensure `hostile.second` has computed `fresh_turn_stands` on the base
    /// board, leaving `from` empty until individual stands are queried.
    fn ensure_second_stands(&mut self, id: u32) -> bool {
        if self.hostile(id).is_none() {
            return false;
        }
        let Self {
            base,
            probe,
            hostiles,
            ..
        } = self;
        let Some(hostile) = hostiles.get_mut(&id).and_then(Option::as_mut) else {
            return false;
        };
        if hostile.second.is_none() {
            let probe = probe.get_or_insert_with(|| base.speculative_clone());
            let centre = base.units[&id].pos;
            let range = base.unit_attack_range(id);
            let mut relaxed = Vec::new();
            let stands = fresh_turn_stands(probe, id, Some(&mut relaxed));
            let stands_read = Reads::of(base, centre, &relaxed, range);
            hostile.second = Some(SecondTurn {
                stands,
                stands_read,
                from: FastMap::default(),
                range,
            });
        }
        true
    }

    /// Each hostile's first-turn strike reach on `trial`, ascending by `id`
    /// with empty reaches omitted — matching `DangerField::with_reach(trial, pid, true)`
    /// without cloning `trial` or computing unused `attack_reach` floods.
    pub(super) fn first_reaches(&mut self, trial: &Game) -> Vec<(u32, HostileReach)> {
        let pid = self.pid;
        let change = self.change(trial);
        let by_owner = trial.units.by_owner_arc();
        let mut ids: Vec<u32> = Vec::new();
        for (owner, owner_ids) in by_owner.iter().enumerate() {
            if owner_ids.is_empty() || !trial.is_at_war(pid, owner) {
                continue;
            }
            for &id in owner_ids {
                if let Some(unit) = trial.units.get(&id) {
                    if hostile_in_field(trial, pid, unit) {
                        ids.push(id);
                    }
                }
            }
        }
        let mut reaches = Vec::with_capacity(ids.len());
        for id in ids {
            let kept = change.as_ref().and_then(|change| {
                let hostile = self.hostile(id)?;
                hostile
                    .first
                    .hold(trial, change)
                    .then(|| hostile.strike.clone())
            });
            let fresh = || HostileReach::new(Arc::from(strike_reach_of(trial, pid, id)));
            let strike = match kept {
                Some(kept) if audit_enabled() => {
                    let fresh = fresh();
                    if fresh.tiles() != kept.tiles() {
                        eprintln!(
                            "trial-reach: STALE first-turn strike reach, seat {pid} hostile {id} turn {}: kept {} tiles, fresh {}",
                            trial.turn,
                            kept.tiles().len(),
                            fresh.tiles().len()
                        );
                    }
                    fresh
                }
                Some(kept) => {
                    #[cfg(test)]
                    {
                        self.kept += 1;
                    }
                    kept
                }
                None => fresh(),
            };
            if !strike.is_empty() {
                reaches.push((id, strike));
            }
        }
        if reaches.windows(2).any(|pair| pair[0].0 > pair[1].0) {
            reaches.sort_by_key_shared(|(id, _)| *id);
        }
        reaches
    }

    /// Exact ascending list of hostiles from `first_reaches` whose second-turn
    /// reach on `trial` contains `tile`. Skips every hostile already hitting on
    /// turn 1, skips every hostile outside its sound two-turn movement+range
    /// bound, and lazily computes per-stand strike reaches closest-stand-first,
    /// stopping on the first stand that can strike `tile`.
    pub(super) fn second_turn_hitting_hostiles(
        &mut self,
        first_reaches: &[(u32, HostileReach)],
        trial: &Game,
        tile: Pos,
    ) -> Vec<u32> {
        if first_reaches.is_empty() {
            return Vec::new();
        }
        let pid = self.pid;
        let same_chain = trial.map.tiles.write_chain() == self.chain;
        let mut change_slot: Option<Option<Change>> = None;
        let min_step = if same_chain {
            self.min_terrain_cost.min(self.base_road_min)
        } else {
            let change = change_slot.get_or_insert_with(|| self.change(trial));
            self.min_step_for_trial(trial, change.as_ref())
        };
        let can_reuse_bounds = same_chain
            && trial.turn == self.stamp.0
            && trial.units.support_owners_mask(&trial.rules) == self.base_support_mask;
        let mut probe: Option<Game> = None;
        let mut hitting = Vec::new();
        for (id, first_entry) in first_reaches {
            let id = *id;
            let Some(enemy) = trial.units.get(&id) else {
                continue;
            };
            if first_entry.contains(&tile) {
                hitting.push(id);
                continue;
            }
            let unchanged = can_reuse_bounds
                && self
                    .base
                    .units
                    .get(&id)
                    .is_some_and(|was| std::ptr::eq(was, enemy) || was == enemy);
            let (range, steps) = if unchanged {
                if let Some(&cached) = self.hostile_bounds.get(&id) {
                    cached
                } else {
                    let r = trial.unit_attack_range(id).max(1);
                    let st = hostile_max_one_turn_steps(
                        trial,
                        pid,
                        id,
                        min_step,
                        self.rules_max_adj_move,
                        self.rules_max_naval_wonder,
                        self.exotic_topology,
                    );
                    self.hostile_bounds.insert(id, (r, st));
                    (r, st)
                }
            } else {
                let r = trial.unit_attack_range(id).max(1);
                let st = hostile_max_one_turn_steps(
                    trial,
                    pid,
                    id,
                    min_step,
                    self.rules_max_adj_move,
                    self.rules_max_naval_wonder,
                    self.exotic_topology,
                );
                (r, st)
            };
            if let Some(steps) = steps {
                if trial.wdist(enemy.pos, tile) > 2 * steps + range {
                    continue;
                }
            }
            if self.hostile_second_reaches_tile(
                id,
                trial,
                &mut change_slot,
                &mut probe,
                tile,
                steps,
                range,
            ) {
                hitting.push(id);
            }
        }
        if audit_enabled() {
            let mut truth = Vec::new();
            let mut audit_probe = trial.speculative_clone();
            for (id, first_entry) in first_reaches {
                if !trial.units.contains_key(id) {
                    continue;
                }
                if first_entry.contains(&tile) {
                    truth.push(*id);
                    continue;
                }
                let mut reach = Vec::new();
                widen_to_the_second_turn(&mut audit_probe, pid, *id, &mut reach);
                if reach.binary_search(&tile).is_ok() {
                    truth.push(*id);
                }
            }
            if hitting != truth {
                eprintln!(
                    "trial-reach: STALE targeted second-turn reach, seat {pid} turn {} tile {:?}: got {:?}, truth {:?}",
                    trial.turn, tile, hitting, truth
                );
            }
            return truth;
        }
        hitting
    }

    #[allow(clippy::too_many_arguments)]
    fn hostile_second_reaches_tile(
        &mut self,
        id: u32,
        trial: &Game,
        change_slot: &mut Option<Option<Change>>,
        trial_probe_slot: &mut Option<Game>,
        tile: Pos,
        steps: Option<i32>,
        range: i32,
    ) -> bool {
        let pid = self.pid;
        let unchanged = match (trial.units.get(&id), self.base.units.get(&id)) {
            (Some(now), Some(was)) => std::ptr::eq(now, was) || now == was,
            _ => false,
        };
        let has_change = if unchanged {
            change_slot
                .get_or_insert_with(|| self.change(trial))
                .is_some()
        } else {
            false
        };
        if has_change && self.ensure_second_stands(id) {
            let change = change_slot.as_ref().unwrap().as_ref().unwrap();
            let (stands_held, mut candidates) = {
                let second = self.hostiles[&id]
                    .as_ref()
                    .unwrap()
                    .second
                    .as_ref()
                    .unwrap();
                let stands_held = second.stands_read.hold(trial, change);
                let stands: std::borrow::Cow<'_, [Pos]> = if stands_held {
                    std::borrow::Cow::Borrowed(&second.stands)
                } else {
                    std::borrow::Cow::Owned(fresh_turn_stands(
                        trial_probe(trial_probe_slot, trial),
                        id,
                        None,
                    ))
                };
                let mut cands: Vec<(i32, Pos)> = stands
                    .iter()
                    .copied()
                    .filter_map(|s| {
                        let d = trial.wdist(s, tile);
                        steps.is_none_or(|st| d <= st + range).then_some((d, s))
                    })
                    .collect();
                cands.sort_unstable();
                // Pass 1: check stands already cached in `second.from` that hold.
                for &(_, s) in &cands {
                    if let Some((strike, read)) = second.from.get(&s) {
                        if read.hold(trial, change) && strike.binary_search(&tile).is_ok() {
                            return true;
                        }
                    }
                }
                (stands_held, cands)
            };
            // Pass 2: lazily populate uncached base stands or compute fresh for
            // invalidated stands, closest-to-`tile` first.
            let Self {
                base,
                probe: base_probe_slot,
                hostiles,
                ..
            } = self;
            let second = hostiles
                .get_mut(&id)
                .unwrap()
                .as_mut()
                .unwrap()
                .second
                .as_mut()
                .unwrap();
            let mut read_buf = Vec::new();
            for &(_, s) in &candidates {
                if let Some((_, read)) = second.from.get(&s) {
                    if read.hold(trial, change) {
                        // Already checked in Pass 1 and did not contain `tile`.
                        continue;
                    }
                } else if stands_held {
                    let base_probe =
                        base_probe_slot.get_or_insert_with(|| base.speculative_clone());
                    read_buf.clear();
                    let strike = strike_reach_from(base_probe, pid, id, s, Some(&mut read_buf));
                    let reads = Reads::of(base, s, &read_buf, second.range);
                    let valid = reads.hold(trial, change);
                    let hit = valid && strike.binary_search(&tile).is_ok();
                    second.from.insert(s, (strike, reads));
                    if hit {
                        return true;
                    }
                    if valid {
                        continue;
                    }
                }
                let fresh =
                    strike_reach_from(trial_probe(trial_probe_slot, trial), pid, id, s, None);
                if fresh.binary_search(&tile).is_ok() {
                    return true;
                }
            }
            candidates.clear();
            return false;
        }
        let fresh_stands = fresh_turn_stands(trial_probe(trial_probe_slot, trial), id, None);
        let mut cands: Vec<(i32, Pos)> = fresh_stands
            .into_iter()
            .filter_map(|s| {
                let d = trial.wdist(s, tile);
                steps.is_none_or(|st| d <= st + range).then_some((d, s))
            })
            .collect();
        cands.sort_unstable();
        for (_, s) in cands {
            let strike = strike_reach_from(trial_probe(trial_probe_slot, trial), pid, id, s, None);
            if strike.binary_search(&tile).is_ok() {
                return true;
            }
        }
        false
    }

    #[cfg(test)]
    fn hostile_with_flood(&mut self, id: u32) -> Option<&mut Hostile> {
        if !self.hostiles.contains_key(&id) {
            let g = &self.base;
            let read = g.units.get(&id).and_then(|unit| {
                if g.rules.units[unit.kind].domain.as_deref() == Some("air") {
                    return None;
                }
                let (flood, mut relaxed) = g.attack_reach_from_flood(id);
                relaxed.push(unit.pos);
                let strike = strike_reach_reading(g, self.pid, id, Some(&mut relaxed));
                Some(Hostile {
                    strike: HostileReach::new(Arc::from(strike)),
                    flood: Some(Arc::from(flood)),
                    first: Reads::of(g, unit.pos, &relaxed, g.unit_attack_range(id)),
                    second: None,
                })
            });
            self.hostiles.insert(id, read);
        }
        self.hostiles.get_mut(&id).and_then(Option::as_mut)
    }

    /// One hostile's full second turn on the base board, for unit tests.
    #[cfg(test)]
    fn second_all(&mut self, id: u32) -> Option<&SecondTurn> {
        if !self.ensure_second_stands(id) {
            return None;
        }
        let Self {
            pid,
            base,
            probe,
            hostiles,
            ..
        } = self;
        let second = hostiles.get_mut(&id)?.as_mut()?.second.as_mut()?;
        let probe = probe.get_or_insert_with(|| base.speculative_clone());
        let mut read = Vec::new();
        for &stand in &second.stands {
            if !second.from.contains_key(&stand) {
                read.clear();
                let strike = strike_reach_from(probe, *pid, id, stand, Some(&mut read));
                second
                    .from
                    .insert(stand, (strike, Reads::of(base, stand, &read, second.range)));
            }
        }
        Some(second)
    }

    /// `DangerField::with_reach(trial, pid, true)`, keeping each hostile's
    /// reaches where the trial cannot have changed them (used by `TrialReach`
    /// parity tests).
    #[cfg(test)]
    pub(super) fn first_field(&mut self, trial: &Game) -> DangerField {
        let pid = self.pid;
        let change = self.change(trial);
        let ids: Vec<u32> = trial
            .units
            .values()
            .filter(|unit| hostile_in_field(trial, pid, unit))
            .map(|unit| unit.id)
            .collect();
        let mut hostiles = Vec::with_capacity(ids.len());
        for id in ids {
            let kept = change.as_ref().and_then(|change| {
                let hostile = self.hostile_with_flood(id)?;
                let flood = hostile.flood.as_ref()?;
                hostile.first.hold(trial, change).then(|| {
                    (
                        Arc::clone(flood),
                        Arc::<[Pos]>::from(hostile.strike_slice()),
                    )
                })
            });
            let fresh = || {
                (
                    Arc::<[Pos]>::from(trial.attack_reach(id)),
                    Arc::<[Pos]>::from(strike_reach_of(trial, pid, id)),
                )
            };
            let (flood, strike) = match kept {
                Some(kept) if audit_enabled() => {
                    let fresh = fresh();
                    if fresh.0.as_ref() != kept.0.as_ref() || fresh.1.as_ref() != kept.1.as_ref() {
                        eprintln!(
                            "trial-reach: STALE first-turn reach, seat {pid} hostile {id} turn {}: \
                             kept flood {} strike {}, fresh flood {} strike {}",
                            trial.turn,
                            kept.0.len(),
                            kept.1.len(),
                            fresh.0.len(),
                            fresh.1.len()
                        );
                    }
                    fresh
                }
                Some(kept) => {
                    self.kept += 1;
                    kept
                }
                None => fresh(),
            };
            hostiles.push((id, flood, Some(strike)));
        }
        DangerField::from_shared_hostiles(trial, pid, hostiles)
    }

    /// `DangerField::second_turn(trial, pid)`, from `first` (used by `TrialReach`
    /// parity tests).
    #[cfg(test)]
    pub(super) fn second_field(&mut self, first: &DangerField, trial: &Game) -> DangerField {
        let pid = self.pid;
        let change = self.change(trial);
        let mut probe: Option<Game> = None;
        DangerField::second_turn_from(first, trial, |id, reach| {
            let unchanged = match (trial.units.get(&id), self.base.units.get(&id)) {
                (Some(now), Some(was)) => std::ptr::eq(now, was) || now == was,
                _ => false,
            };
            let kept = match change.as_ref().filter(|_| unchanged) {
                Some(change) => self
                    .second_all(id)
                    .map(|second| assemble(second, change, trial, &mut probe, pid, id, reach)),
                None => None,
            };
            match kept {
                Some((widened, _kept)) if audit_enabled() => {
                    widen_to_the_second_turn(trial_probe(&mut probe, trial), pid, id, reach);
                    if *reach != widened {
                        eprintln!(
                            "trial-reach: STALE second-turn reach, seat {pid} hostile {id} turn {}: \
                             kept {} tiles, fresh {}",
                            trial.turn,
                            widened.len(),
                            reach.len()
                        );
                    }
                }
                Some((widened, _kept)) => {
                    self.kept += _kept;
                    *reach = widened;
                }
                None => widen_to_the_second_turn(trial_probe(&mut probe, trial), pid, id, reach),
            }
        })
    }
}

#[cfg(test)]
impl Hostile {
    fn strike_slice(&self) -> Vec<Pos> {
        self.strike.tiles().to_vec()
    }
}

/// Targeted second-turn query without a shared `TrialReach` (single-board
/// callers such as `unit_reply_is_safe`, `recovery_city_capture`, and
/// `preservation_finishing_safe`).
pub(super) fn second_turn_hitting_hostiles_fresh(
    first_reaches: &[(u32, HostileReach)],
    g: &Game,
    pid: usize,
    tile: Pos,
) -> Vec<u32> {
    if first_reaches.is_empty() {
        return Vec::new();
    }
    let (
        min_terrain_cost,
        base_road_min,
        rules_max_adj_move,
        rules_max_naval_wonder,
        exotic_topology,
    ) = board_movement_floors(g);
    let min_step = min_terrain_cost.min(base_road_min);
    let mut probe: Option<Game> = None;
    let mut hitting = Vec::new();
    for (id, first_entry) in first_reaches {
        let id = *id;
        let Some(enemy) = g.units.get(&id) else {
            continue;
        };
        if first_entry.contains(&tile) {
            hitting.push(id);
            continue;
        }
        let range = g.unit_attack_range(id).max(1);
        let steps = hostile_max_one_turn_steps(
            g,
            pid,
            id,
            min_step,
            rules_max_adj_move,
            rules_max_naval_wonder,
            exotic_topology,
        );
        if let Some(steps) = steps {
            if g.wdist(enemy.pos, tile) > 2 * steps + range {
                continue;
            }
        }
        let stands = fresh_turn_stands(trial_probe(&mut probe, g), id, None);
        let mut cands: Vec<(i32, Pos)> = stands
            .into_iter()
            .filter_map(|s| {
                let d = g.wdist(s, tile);
                steps.is_none_or(|st| d <= st + range).then_some((d, s))
            })
            .collect();
        cands.sort_unstable();
        for (_, s) in cands {
            let strike = strike_reach_from(trial_probe(&mut probe, g), pid, id, s, None);
            if strike.binary_search(&tile).is_ok() {
                hitting.push(id);
                break;
            }
        }
    }
    hitting
}

/// Build the exact ascending first-turn strike reaches on `g` without a
/// `TrialReach` or `DangerField`.
pub(super) fn first_reaches_fresh(g: &Game, pid: usize) -> Vec<(u32, HostileReach)> {
    let by_owner = g.units.by_owner_arc();
    let mut reaches: Vec<(u32, HostileReach)> = Vec::new();
    for (owner, owner_ids) in by_owner.iter().enumerate() {
        if owner_ids.is_empty() || !g.is_at_war(pid, owner) {
            continue;
        }
        for &id in owner_ids {
            if let Some(unit) = g.units.get(&id) {
                if hostile_in_field(g, pid, unit) {
                    let reach = HostileReach::new(Arc::from(strike_reach_of(g, pid, unit.id)));
                    if !reach.is_empty() {
                        reaches.push((unit.id, reach));
                    }
                }
            }
        }
    }
    if reaches.windows(2).any(|pair| pair[0].0 > pair[1].0) {
        reaches.sort_by_key_shared(|(id, _)| *id);
    }
    reaches
}

/// The trial's own copy for whatever must be read fresh on it, made once.
fn trial_probe<'p>(probe: &'p mut Option<Game>, trial: &Game) -> &'p mut Game {
    probe.get_or_insert_with(|| trial.speculative_clone())
}

/// `widen_to_the_second_turn(trial, ..)` from `reach`, assembled from the
/// base board's pieces that the trial left alone and fresh reads of the rest:
/// the stands, if their flood held, and each stand's strike reach, if its read
/// held. Returns the widened reach and how many pieces were kept.
#[cfg(test)]
fn assemble(
    second: &SecondTurn,
    change: &Change,
    trial: &Game,
    probe: &mut Option<Game>,
    pid: usize,
    id: u32,
    reach: &[Pos],
) -> (Vec<Pos>, usize) {
    let fresh_stands;
    let stands: &[Pos] = if second.stands_read.hold(trial, change) {
        &second.stands
    } else {
        fresh_stands = fresh_turn_stands(trial_probe(probe, trial), id, None);
        &fresh_stands
    };
    let mut kept = usize::from(std::ptr::eq(stands, second.stands.as_slice()));
    let grid = &trial.map.tiles;
    let tiles = grid.values().as_slice();
    let mut off_grid = false;
    let mut widened = Vec::new();
    with_strike_bits(tiles.len(), |acc| {
        for &pos in reach {
            if let Some(idx) = grid.index_of(pos) {
                acc.mark(idx);
            } else {
                off_grid = true;
            }
        }
        if !off_grid {
            for stand in stands {
                match second
                    .from
                    .get(stand)
                    .filter(|(_, read)| read.hold(trial, change))
                {
                    Some((strike, _)) => {
                        kept += 1;
                        for &pos in strike {
                            if let Some(idx) = grid.index_of(pos) {
                                acc.mark(idx);
                            } else {
                                off_grid = true;
                                break;
                            }
                        }
                    }
                    None => {
                        if !strike_reach_from_into_bits(
                            trial_probe(probe, trial),
                            pid,
                            id,
                            *stand,
                            acc,
                        ) {
                            off_grid = true;
                        }
                    }
                }
                if off_grid {
                    break;
                }
            }
        }
        if !off_grid {
            acc.drain_positions(tiles, &mut widened);
        }
    });
    if !off_grid {
        return (widened, kept);
    }
    let mut kept = usize::from(std::ptr::eq(stands, second.stands.as_slice()));
    let mut widened = reach.to_vec();
    for stand in stands {
        match second
            .from
            .get(stand)
            .filter(|(_, read)| read.hold(trial, change))
        {
            Some((strike, _)) => {
                kept += 1;
                widened.extend_from_slice(strike);
            }
            None => widened.extend(strike_reach_from(
                trial_probe(probe, trial),
                pid,
                id,
                *stand,
                None,
            )),
        }
    }
    trial.map.tiles.sort_positions(&mut widened);
    (widened, kept)
}
