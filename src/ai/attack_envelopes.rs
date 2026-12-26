//! Enemy attack envelopes: where the enemy can strike next turn.
//!
//! `enemy_attack_envelopes` answers from a cache keyed on everything a
//! reach rule reads (`attack_envelope_fingerprint`, the belligerence and
//! city fingerprints); `envelope_sensitive_tiles`,
//! `envelope_board_change` and `envelope_board_delta` decide whether a board
//! change invalidates it; `compute_enemy_attack_envelopes` does the work on
//! a miss; and the audit (`envelope_audit_enabled`,
//! `report_stale_envelope`) reports a cached answer that disagrees with a
//! fresh one.
//!
//! Moved verbatim out of the `impl BasicAi` block in `ai.rs` (2026-11-05).
//! Methods the rest of `ai` calls are `pub(super)`, the same reach a private
//! method of `ai` had; the code is otherwise unchanged.

use super::*;
use std::cell::RefCell;

struct SensitiveScratch {
    gen: u32,
    seen_gen: Vec<u32>,
    touched: Vec<u32>,
}

impl SensitiveScratch {
    const fn new() -> Self {
        Self {
            gen: 0,
            seen_gen: Vec::new(),
            touched: Vec::new(),
        }
    }
}

pub(in crate::ai) const ENV_U_COMBAT: u8 = 1;
pub(in crate::ai) const ENV_U_AIR: u8 = 2;
pub(in crate::ai) const ENV_U_RAIDER: u8 = 4;
const ENV_U_MILITARY: u8 = 8;
pub(in crate::ai) const ENV_U_MELEE: u8 = 16;
pub(in crate::ai) const ENV_U_RANGED: u8 = 32;
pub(in crate::ai) const ENV_U_SIEGE: u8 = 64;
pub(in crate::ai) const ENV_U_SEA: u8 = 128;

pub(in crate::ai) struct EnvelopeUnitFlags {
    pub(in crate::ai) flags: Vec<u8>,
    base_range: Vec<i32>,
    promo_camouflage: Vec<bool>,
    pub(in crate::ai) strictly_positive_moves_and_costs: bool,
    pub(in crate::ai) min_non_road_step_cost: f64,
    pub(in crate::ai) min_road_step_cost: f64,
}

impl EnvelopeUnitFlags {
    fn for_rules(rules: &crate::rules::Rules) -> Self {
        let mut strictly_positive_moves_and_costs = true;
        let mut min_terrain_cost = f64::INFINITY;
        for spec in rules.terrains.values() {
            if spec.move_cost <= 0.0 || spec.move_cost.is_nan() {
                strictly_positive_moves_and_costs = false;
            } else if spec.move_cost < min_terrain_cost {
                min_terrain_cost = spec.move_cost;
            }
        }
        if strictly_positive_moves_and_costs {
            for spec in rules.features.values() {
                if spec.move_cost < 0.0 {
                    strictly_positive_moves_and_costs = false;
                    break;
                }
            }
        }
        if strictly_positive_moves_and_costs {
            let naval_movement = crate::name!("naval_movement");
            let guru_adj = crate::name!("guru_adjacent_religious_movement");
            for spec in rules.wonders.values() {
                if spec.effects.get_name(naval_movement).unwrap_or(0.0) < 0.0
                    || spec.effects.get_name(guru_adj).unwrap_or(0.0) < 0.0
                {
                    strictly_positive_moves_and_costs = false;
                    break;
                }
            }
        }
        let mut max_id = 0usize;
        for (name, _) in &rules.units {
            max_id = max_id.max(name.id() as usize);
        }
        let mut flags = vec![0u8; max_id + 1];
        let mut base_range = vec![1i32; max_id + 1];
        for (name, spec) in &rules.units {
            let mut f = 0u8;
            let is_melee = spec.is_melee_capable();
            let has_ranged = spec.has_ranged_attack();
            if spec.class == "military" {
                f |= ENV_U_MILITARY;
                if is_melee || has_ranged {
                    f |= ENV_U_COMBAT;
                }
            }
            if is_melee {
                f |= ENV_U_MELEE;
            }
            if has_ranged {
                f |= ENV_U_RANGED;
            }
            if spec.sets_up() {
                f |= ENV_U_SIEGE;
            }
            match spec.domain.as_deref() {
                Some("air") => f |= ENV_U_AIR,
                Some("sea") => f |= ENV_U_SEA,
                _ => {}
            }
            if spec.promotion_class == "naval_raider" {
                f |= ENV_U_RAIDER;
            }
            flags[name.id() as usize] = f;
            base_range[name.id() as usize] = spec.range.max(1);
            if strictly_positive_moves_and_costs
                && (spec.clear_terrain_start_movement < 0.0
                    || (!spec.effects.is_empty()
                        && spec
                            .effects
                            .get("adjacent_movement")
                            .copied()
                            .unwrap_or(0.0)
                            < 0.0))
            {
                strictly_positive_moves_and_costs = false;
            }
        }
        let mut max_promo = 0usize;
        for (name, _) in &rules.promotions {
            max_promo = max_promo.max(name.id() as usize);
        }
        let mut promo_camouflage = vec![false; max_promo + 1];
        let camo = crate::name!("camouflage");
        let movement_name = crate::name!("movement");
        for (name, spec) in &rules.promotions {
            if !spec.effects.is_empty() {
                if spec.effects.get_name(camo).unwrap_or(0.0) > 0.0 {
                    promo_camouflage[name.id() as usize] = true;
                }
                if strictly_positive_moves_and_costs
                    && spec.effects.get_name(movement_name).unwrap_or(0.0) < 0.0
                {
                    strictly_positive_moves_and_costs = false;
                }
            }
        }
        if strictly_positive_moves_and_costs {
            let unit_movement = crate::name!("unit_movement");
            let levied_unit_movement = crate::name!("levied_unit_movement");
            for civ in rules.civs.values() {
                if !civ.effects.is_empty()
                    && (civ.effects.get_name(unit_movement).unwrap_or(0.0) < 0.0
                        || civ.effects.get_name(levied_unit_movement).unwrap_or(0.0) < 0.0)
                {
                    strictly_positive_moves_and_costs = false;
                    break;
                }
            }
        }
        if strictly_positive_moves_and_costs {
            for spec in rules.techs.values().chain(rules.civics.values()) {
                if spec.effects.get("naval_movement").copied().unwrap_or(0.0) < 0.0
                    || spec
                        .effects
                        .get("embarked_movement")
                        .copied()
                        .unwrap_or(0.0)
                        < 0.0
                    || spec.effects.get("gdr_movement").copied().unwrap_or(0.0) < 0.0
                {
                    strictly_positive_moves_and_costs = false;
                    break;
                }
            }
        }
        let (min_non_road_step_cost, min_road_step_cost) =
            if strictly_positive_moves_and_costs && min_terrain_cost.is_finite() {
                let non_road = min_terrain_cost.min(1.0);
                (non_road, non_road.min(0.25))
            } else {
                (0.0, 0.0)
            };
        Self {
            flags,
            base_range,
            promo_camouflage,
            strictly_positive_moves_and_costs,
            min_non_road_step_cost,
            min_road_step_cost,
        }
    }

    #[inline]
    fn unit_flags(&self, kind: Name) -> u8 {
        self.flags.get(kind.id() as usize).copied().unwrap_or(0)
    }

    #[inline]
    fn unit_base_range(&self, kind: Name) -> i32 {
        self.base_range
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(1)
    }

    #[inline]
    fn has_camouflage(&self, unit: &crate::game::Unit) -> bool {
        !unit.promotions.is_empty()
            && unit.promotions.iter().any(|p| {
                self.promo_camouflage
                    .get(p.id() as usize)
                    .copied()
                    .unwrap_or(false)
            })
    }

    #[inline]
    pub(in crate::ai) fn is_stealthy_with_flags(
        &self,
        flags: u8,
        unit: &crate::game::Unit,
    ) -> bool {
        (flags & ENV_U_RAIDER) != 0 || self.has_camouflage(unit)
    }
}

struct BoardMinRoadCostEntry {
    grid: crate::world::TileGridWeak,
    max_road: u8,
    max_road_pos: Option<Pos>,
    has_ggb: bool,
    ggb_pos: Option<Pos>,
    min_road_cost: f64,
}

#[inline]
fn min_road_cost_from_state(has_ggb: bool, max_road: u8) -> f64 {
    if has_ggb || max_road >= 5 {
        0.25
    } else if max_road == 4 {
        0.5
    } else if max_road == 3 {
        0.75
    } else {
        1.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct HostileBoundEntry {
    uid: u32,
    flags: u8,
    origin: Pos,
    unit_pos: Pos,
    /// `i32::MAX` means unbounded (non-finite `max_moves`).
    bound: i32,
}

#[derive(Clone, Copy)]
pub(super) struct HostileDiskCandidate {
    pub(super) uid: u32,
    pub(super) flags: u8,
    pub(super) origin: Pos,
    pub(super) bound: i32,
}

impl HostileDiskCandidate {
    #[inline]
    pub(super) fn is_air(self) -> bool {
        (self.flags & ENV_U_AIR) != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct HostileBoundsKey {
    rules_ptr: usize,
    turn: u32,
    current: usize,
    pid: usize,
    war_mask: u64,
    width: i32,
    board_min_road_bits: u64,
    cities_stamp: u64,
    players_sig: u64,
    hostile_units_sig: u64,
}

struct HostileBoundsCacheEntry {
    key: HostileBoundsKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    grid: crate::world::TileGridWeak,
    any_stealth_enemy: bool,
    units: Vec<HostileBoundEntry>,
}

thread_local! {
    static ENVELOPE_SENSITIVE_SCRATCH: RefCell<SensitiveScratch> =
        const { RefCell::new(SensitiveScratch::new()) };
    static BOARD_MIN_ROAD_COST: RefCell<[Option<BoardMinRoadCostEntry>; 16]> =
        const { RefCell::new([const { None }; 16]) };
    static HOSTILE_ENVELOPE_UNITS_SCRATCH: RefCell<Vec<(u32, u8)>> =
        const { RefCell::new(Vec::new()) };
    static HOSTILE_DISK_CANDIDATES_SCRATCH: RefCell<Vec<HostileDiskCandidate>> =
        const { RefCell::new(Vec::new()) };
    static HOSTILE_BOUNDS_CACHE: RefCell<[Option<HostileBoundsCacheEntry>; 16]> =
        const { RefCell::new([const { None }; 16]) };
}

/// Exact lower bound on a single road step cost on `g`'s current tile grid:
/// Ancient/Medieval roads (`road <= 2`) cost 1.0 MP, Industrial (`3`) 0.75,
/// Modern (`4`) 0.5, Railroad (`5`) or Golden Gate Bridge 0.25. On a board with
/// tunnels it is the least a tile of any step costs, road or not. Cached per
/// `TileGridWeak` in TLS with incremental single-tile write reconciliation so
/// routine tile writes never rescan the full map.
#[inline]
pub(in crate::ai) fn board_min_road_step_cost(g: &Game, table: &EnvelopeUnitFlags) -> f64 {
    let raw = BOARD_MIN_ROAD_COST.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some(idx) = slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|e| e.grid.matches(&g.map.tiles)))
        {
            if idx != 0 {
                slots[..=idx].rotate_right(1);
            }
            return slots[0].as_ref().unwrap().min_road_cost;
        }
        let ggb = crate::name!("golden_gate_bridge");
        let mut reconciled: Option<BoardMinRoadCostEntry> = None;
        for slot in slots.iter() {
            let Some(e) = slot.as_ref() else {
                continue;
            };
            if !e.grid.same_shape(&g.map.tiles) {
                continue;
            }
            let Some(writes) = g.map.tiles.single_writes_since_state(e.grid.state_id()) else {
                continue;
            };
            if writes.len() > 256 {
                continue;
            }
            let mut max_road = e.max_road;
            let mut max_road_pos = e.max_road_pos;
            let mut has_ggb = e.has_ggb;
            let mut ggb_pos = e.ggb_pos;
            let mut exact = true;
            for &(_, _, pos_opt) in writes {
                let Some(pos) = pos_opt else {
                    exact = false;
                    break;
                };
                let Some(tile) = g.map.get(pos) else {
                    exact = false;
                    break;
                };
                if ggb_pos == Some(pos) && tile.wonder != Some(ggb) {
                    exact = false;
                    break;
                }
                if max_road_pos == Some(pos) && tile.road < max_road {
                    exact = false;
                    break;
                }
                if tile.wonder == Some(ggb) {
                    has_ggb = true;
                    ggb_pos = Some(pos);
                }
                if tile.road > max_road {
                    max_road = tile.road;
                    max_road_pos = Some(pos);
                }
            }
            if exact {
                reconciled = Some(BoardMinRoadCostEntry {
                    grid: g.map.tiles.weak_token(),
                    max_road,
                    max_road_pos,
                    has_ggb,
                    ggb_pos,
                    min_road_cost: min_road_cost_from_state(has_ggb, max_road),
                });
                break;
            }
        }
        if let Some(entry) = reconciled {
            let cost = entry.min_road_cost;
            slots.rotate_right(1);
            slots[0] = Some(entry);
            return cost;
        }
        let mut max_road = 0u8;
        let mut max_road_pos = None;
        let mut has_ggb = false;
        let mut ggb_pos = None;
        for tile in g.map.tiles.values().as_slice() {
            if tile.road > max_road {
                max_road = tile.road;
                max_road_pos = Some(tile.pos);
                if max_road >= 5 {
                    break;
                }
            }
            if tile.wonder == Some(ggb) {
                has_ggb = true;
                ggb_pos = Some(tile.pos);
                break;
            }
        }
        let cost = min_road_cost_from_state(has_ggb, max_road);
        slots.rotate_right(1);
        slots[0] = Some(BoardMinRoadCostEntry {
            grid: g.map.tiles.weak_token(),
            max_road,
            max_road_pos,
            has_ggb,
            ggb_pos,
            min_road_cost: cost,
        });
        cost
    });
    let step = raw
        .min(table.min_non_road_step_cost)
        .max(table.min_road_step_cost);
    // A trip through the mountains is one step and may be this many tiles.
    match g.tunnels() {
        Some(tunnels) => step / f64::from(tunnels.longest().max(1)),
        None => step,
    }
}

#[inline]
fn hostile_units_bound_signature(g: &Game, war_mask: u64, by_owner: &[Vec<u32>]) -> u64 {
    let mut h = FINGERPRINT_SEED;
    #[inline(always)]
    fn mix(mut h: u64, v: u64) -> u64 {
        h = (h ^ v).wrapping_mul(FINGERPRINT_SEED);
        h ^ (h >> 29)
    }
    let mut m = war_mask;
    while m != 0 {
        let owner = m.trailing_zeros() as usize;
        m &= m - 1;
        let Some(uids) = by_owner.get(owner) else {
            continue;
        };
        h = mix(h, ((owner as u64) << 32) | (uids.len() as u64));
        for &uid in uids {
            let Some(u) = g.units.get(&uid) else {
                continue;
            };
            let w0 = (u64::from(u.id) << 32) | u64::from(u.kind.id());
            let w1 = (u64::from(u.pos.0 as u32) << 32) | u64::from(u.pos.1 as u32);
            let w2 = u.bonus_moves.to_bits()
                ^ ((u.promotions.len() as u64) << 1)
                ^ u64::from(u.air_patrol)
                ^ (u64::from(u.linked_to.unwrap_or(u32::MAX)) << 16)
                ^ (u64::from(u.levied_until) << 48)
                ^ (u64::from(u.wonder_lore) << 8);
            h = mix(h, w0);
            h = mix(h, w1);
            h = mix(h, w2);
            if !u.promotions.is_empty() {
                for p in &u.promotions {
                    h = mix(h, u64::from(p.id()));
                }
            }
            if let Some((q, r)) = u.air_patrol_pos {
                h = mix(h, (u64::from(q as u32) << 32) | u64::from(r as u32));
            }
            if let Some(lf) = u.levied_from {
                h = mix(h, (lf as u64).wrapping_add(1));
            }
            if let Some(((hq, hr), emb)) = u.host_embarked {
                h = mix(
                    h,
                    (u64::from(hq as u32) << 32) | u64::from(hr as u32) | (u64::from(emb) << 63),
                );
            }
        }
    }
    h
}

#[inline]
fn hostile_bounds_players_sig(g: &Game, war_mask: u64) -> u64 {
    let mut players_sig: u64 = 0x517c_c1b7_2722_0a95
        ^ (g.active_congress_effects.len() as u64)
        ^ ((g.active_emergencies.len() as u64) << 12);
    let mut pm = war_mask;
    while pm != 0 {
        let owner = pm.trailing_zeros() as usize;
        pm &= pm - 1;
        let p = &g.players[owner];
        players_sig = players_sig.rotate_left(7)
            ^ (std::ptr::from_ref(p) as usize as u64)
            ^ ((p.techs.len() as u64) << 16)
            ^ ((p.civics.len() as u64) << 28)
            ^ ((p.policies.len() as u64) << 40)
            ^ ((p.great_people.len() as u64) << 48)
            ^ ((p.attached_modifiers.len() as u64) << 56)
            ^ (p.age.len() as u64);
    }
    players_sig
}

/// How far apart two tiles are, on the two boards whose reach bounds hold: a
/// flat world that wraps, and a globe. Every step a unit takes and every tile
/// of a strike's range is one step of this measure, so a target further off
/// than [`BasicAi::enemy_tile_reach_bound`] cannot be struck.
#[derive(Clone, Copy)]
enum ReachRuler {
    Cylinder(i32),
    Globe,
}

impl ReachRuler {
    #[inline]
    fn of(g: &Game) -> Option<Self> {
        if g.map.sphere().is_some() {
            Some(Self::Globe)
        } else {
            (g.map.topology == crate::world::Topology::Cylinder)
                .then_some(Self::Cylinder(g.map.width))
        }
    }

    #[inline]
    fn within(self, g: &Game, a: Pos, b: Pos, limit: i32) -> bool {
        match self {
            Self::Cylinder(width) => {
                (a.1 - b.1).abs() <= limit && crate::hex::wdistance(a, b, width) <= limit
            }
            Self::Globe => limit >= 0 && g.map.distance_capped(a, b, limit) <= limit,
        }
    }

    /// Whether `wanted` takes one of the `units` that might strike within
    /// `margin` tiles of `center`; it is shown them in order until it does.
    ///
    /// The board is asked for once, outside the walk. Asked for at every unit,
    /// it cost flat maps 0.17% of a whole game's instructions.
    #[inline]
    fn any_reaching(
        self,
        g: &Game,
        units: &[HostileBoundEntry],
        center: Pos,
        margin: i32,
        mut wanted: impl FnMut(&HostileBoundEntry) -> bool,
    ) -> bool {
        match self {
            Self::Cylinder(width) => units.iter().any(|e| {
                let limit = e.bound.saturating_add(margin);
                (e.bound == i32::MAX
                    || ((e.origin.1 - center.1).abs() <= limit
                        && crate::hex::wdistance(e.origin, center, width) <= limit))
                    && wanted(e)
            }),
            Self::Globe => {
                let ruler = g.map.ruler(center);
                units.iter().any(|e| {
                    let limit = e.bound.saturating_add(margin);
                    (e.bound == i32::MAX || ruler.reaches(e.origin, limit)) && wanted(e)
                })
            }
        }
    }
}

fn with_hostile_bounds_entry<R>(
    g: &Game,
    pid: usize,
    war_mask: u64,
    table: &EnvelopeUnitFlags,
    board_min_road: f64,
    f: impl FnOnce(&HostileBoundsCacheEntry) -> R,
) -> R {
    let by_owner = g.units.by_owner_arc();
    let players_sig = hostile_bounds_players_sig(g, war_mask);
    let hostile_units_sig = hostile_units_bound_signature(g, war_mask, by_owner.as_slice());
    let bkey = HostileBoundsKey {
        rules_ptr: std::sync::Arc::as_ptr(&g.rules) as usize,
        turn: g.turn,
        current: g.current,
        pid,
        war_mask,
        width: g.map.width,
        board_min_road_bits: board_min_road.to_bits(),
        cities_stamp: g.cities.location_stamp(),
        players_sig,
        hostile_units_sig,
    };
    HOSTILE_BOUNDS_CACHE.with(|cell| {
        let mut slots = cell.borrow_mut();
        let mut hit_pos = None;
        for (pos, slot) in slots.iter_mut().enumerate() {
            let Some(e) = slot.as_mut() else {
                continue;
            };
            if e.key != bkey
                || e.rules_weak.strong_count() == 0
                || !std::ptr::eq(e.rules_weak.as_ptr(), std::sync::Arc::as_ptr(&g.rules))
            {
                continue;
            }
            if e.grid.matches(&g.map.tiles) {
                hit_pos = Some(pos);
                break;
            }
            if e.grid.same_shape(&g.map.tiles) {
                if let Some(writes) = g.map.tiles.single_writes_since_state(e.grid.state_id()) {
                    if writes.len() <= 256
                        && writes.iter().all(|&(_, _, pos_opt)| {
                            pos_opt.is_some_and(|wp| e.units.iter().all(|u| u.unit_pos != wp))
                        })
                    {
                        e.grid = g.map.tiles.weak_token();
                        hit_pos = Some(pos);
                        break;
                    }
                }
            }
        }
        let entry = if let Some(pos) = hit_pos {
            if pos != 0 {
                slots[..=pos].rotate_right(1);
            }
            slots[0].as_ref().unwrap()
        } else {
            let _bounds_memo = g.movement_query_memo();
            let uflags = table.flags.as_slice();
            let single_owner = war_mask.is_power_of_two();
            let mut units = Vec::new();
            let mut stealth = false;
            let mut m = war_mask;
            while m != 0 {
                let owner = m.trailing_zeros() as usize;
                m &= m - 1;
                if let Some(uids) = by_owner.get(owner) {
                    for &uid in uids {
                        let Some(unit) = g.units.get(&uid) else {
                            continue;
                        };
                        let flags = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                        if (flags & ENV_U_COMBAT) == 0 {
                            continue;
                        }
                        if !stealth && table.is_stealthy_with_flags(flags, unit) {
                            stealth = true;
                        }
                        if let Some((origin, bound)) =
                            BasicAi::enemy_tile_reach_bound(g, unit, flags, table, board_min_road)
                        {
                            units.push(HostileBoundEntry {
                                uid: unit.id,
                                flags,
                                origin,
                                unit_pos: unit.pos,
                                bound,
                            });
                        }
                    }
                }
            }
            if !single_owner && units.len() > 1 {
                units.sort_unstable();
            }
            slots.rotate_right(1);
            slots[0] = Some(HostileBoundsCacheEntry {
                key: bkey,
                rules_weak: std::sync::Arc::downgrade(&g.rules),
                grid: g.map.tiles.weak_token(),
                any_stealth_enemy: stealth,
                units,
            });
            slots[0].as_ref().unwrap()
        };
        f(entry)
    })
}

#[inline]
pub(super) fn empty_attack_envelopes() -> std::sync::Arc<AttackEnvelopes> {
    static EMPTY: std::sync::OnceLock<std::sync::Arc<AttackEnvelopes>> = std::sync::OnceLock::new();
    std::sync::Arc::clone(EMPTY.get_or_init(|| std::sync::Arc::new(AttackEnvelopes::new())))
}

#[inline]
pub(in crate::ai) fn envelope_unit_flags(rules: &crate::rules::Rules) -> &EnvelopeUnitFlags {
    rules
        .envelope_unit_flags
        .get_or_init(|| EnvelopeUnitFlags::for_rules(rules))
}

#[inline]
fn with_envelope_unit_flags<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&EnvelopeUnitFlags) -> R,
) -> R {
    f(envelope_unit_flags(rules))
}

impl BasicAi {
    /// The next-turn attack envelopes of hostile units the controller can see.
    /// `Game::attack_reach` does the terrain-accurate movement and attack
    /// calculation; this layer decides which combatants count as threats to
    /// this player.
    ///
    /// ★★★★ COMPUTED ONCE PER BOARD, NOT ONCE PER OWN UNIT. `retreat_step`
    /// asks for these for every military unit of the seat on every turn, and
    /// each answer is one `attack_reach` flow field per visible enemy.
    /// Measured 2026-08-19 (`civvis simulate --seed 7311001 --jobs 1
    /// --players 6 --turns 150 --width 74 --height 46 --city-states 9 --speed
    /// online`, `ci` profile): 102.7 s per game with the per-unit recompute
    /// #2059 shipped against 16.7 s the commit before it, and a `sample` of
    /// head put `retreat_step → enemy_attack_envelopes → attack_reach` at a
    /// third of the main thread — a six-fold slowdown of every simulation on
    /// the fleet.
    ///
    /// The key is exact: the fingerprint below covers everything
    /// `attack_reach` reads, so a hit returns what a recompute would have,
    /// byte for byte (`tools/speed_ab.py`: reports agree on every paired
    /// seed). What it buys is the frontier — `plan_general_unit_turn` plans a
    /// whole batch of units against clones of one board, and every unit of
    /// the batch now shares one computation — plus every own unit that steps
    /// without moving anything. A serial path that moves a unit between two
    /// steps still recomputes, because the moved unit's zone of control is
    /// part of every enemy's reach; the exact key does not pretend otherwise.
    ///
    /// A fog-honest seat (`fog_honest_targets`) reads only the envelopes of
    /// hostiles on tiles in its sight: the live board holds no other, and a
    /// unit that fled an army in the fog was reading what no player could.
    /// The full table is still computed and kept exactly as before (the
    /// frozen anchor and barbarians read it whole); the seen part is a
    /// filter over it, memoized on the table and the vision frame, so it
    /// keeps the table's `Arc` identity whenever every hostile is in sight.
    /// A board that is already the seat's observation (its decision view, the
    /// live mirror) holds only hostiles it saw, so it is read whole: see
    /// `Game::rival_unit_sight`.
    pub(crate) fn enemy_attack_envelopes(
        &self,
        g: &Game,
        pid: usize,
    ) -> std::sync::Arc<AttackEnvelopes> {
        let all = self.enemy_attack_envelopes_through_fog(g, pid);
        if !self.fog_honest_targets || all.is_empty() {
            return all;
        }
        let Some(visible) = g.rival_unit_sight(pid) else {
            return all;
        };
        let mut slot = self
            .seen_envelopes_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((table, frame, seen)) = slot.as_ref() {
            if std::sync::Arc::ptr_eq(table, &all) && std::sync::Arc::ptr_eq(frame, &visible) {
                return std::sync::Arc::clone(seen);
            }
        }
        let in_sight = |uid: &u32| {
            g.units
                .get(uid)
                .is_some_and(|unit| g.sees(&visible, unit.pos))
        };
        let seen = if all.iter().all(|(uid, _)| in_sight(uid)) {
            std::sync::Arc::clone(&all)
        } else {
            std::sync::Arc::new(
                all.iter()
                    .filter(|(uid, _)| in_sight(uid))
                    .cloned()
                    .collect::<AttackEnvelopes>(),
            )
        };
        *slot = Some((all, visible, std::sync::Arc::clone(&seen)));
        seen
    }

    /// Every hostile's envelope whatever this seat can see, the table
    /// [`Self::enemy_attack_envelopes`] filters for a fog-honest seat.
    fn enemy_attack_envelopes_through_fog(
        &self,
        g: &Game,
        pid: usize,
    ) -> std::sync::Arc<AttackEnvelopes> {
        // The evaluator deliberately uses an incomplete key, so preserve its
        // old hit path. Production's key is complete and can double as the
        // raw-reach key on a miss instead of hashing every unit a second time.
        let belligerence = Self::envelope_belligerence_fingerprint(g);
        let city_fp = Self::envelope_city_fingerprint(g);
        let (key, production_reach_key, production_units_fold) =
            if self.envelope_cache_across_own_moves {
                (
                    (
                        g.turn,
                        pid,
                        Self::attack_envelope_fingerprint_with_belligerence_and_city(
                            g,
                            Some(pid),
                            belligerence,
                            city_fp,
                        ),
                    ),
                    None,
                    None,
                )
            } else {
                let units_fold = g.units_fold_kept(None, || Self::envelope_units_fold(g, None));
                let full_fingerprint = Self::attack_envelope_fingerprint_with_units_fold_and_city(
                    g,
                    belligerence,
                    city_fp,
                    units_fold,
                );
                (
                    (g.turn, pid, full_fingerprint),
                    Some((g.turn, full_fingerprint)),
                    Some(units_fold),
                )
            };
        // A poisoned lock only means another worker panicked mid-store; the
        // value inside is a complete entry or `None`, either of which is safe
        // to read.
        let mut slot = self
            .attack_envelope_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut prior_envelopes: Option<std::sync::Arc<AttackEnvelopes>> = None;
        if let Some(cache) = slot.as_ref() {
            if cache.key == key {
                // ⚠ DIAGNOSTIC ONLY, beside the per-enemy audit: a table handed
                // back whole on a key hit must read as each enemy's reach does
                // now. The per-enemy audit never sees these.
                if Self::envelope_audit_enabled() {
                    for (uid, reach) in cache.envelopes.iter() {
                        let fresh = EnvelopeReach::from_tiles(g.attack_reach(*uid));
                        if fresh != **reach {
                            if let Some(unit) = g.units.get(uid) {
                                Self::report_stale_envelope(g, unit, reach, &fresh);
                            }
                        }
                    }
                }
                return std::sync::Arc::clone(&cache.envelopes);
            }
            if !self.envelope_cache_across_own_moves && cache.key.0 == g.turn && cache.key.1 == pid
            {
                prior_envelopes = Some(std::sync::Arc::clone(&cache.envelopes));
            }
        }
        // A zero-delta answer is valid only for the table that went with
        // the previous enemy store. Hold the outer lock through the store
        // update and publication, always taking locks in that order. If we
        // released it here two wartime planners could both read a peace
        // table, then the second could see the first's refreshed store and
        // return the empty table for a board that is now at war.
        // On a panic, leave no previous table to reuse with a partial update.
        *slot = None;
        // ★★★★ ONE MEMO SCOPE FOR THE WHOLE TABLE, NOT ONE PER ENEMY.
        // `Game::flow_past` opens `query_memo()` itself, so with no scope
        // around this every enemy's flood was the *outermost* scope of its
        // own: `air_patrols` — a scan of every unit in the world, hoisted out
        // of `can_enter_past` precisely because a flood asks it once per
        // neighbour of every tile it expands — was rebuilt once per enemy, and
        // so were `traversal` and `movement`. One
        // 150-turn game at the standard shape computes 35,181 tables from
        // 218,269 floods, so 83.9% of those scopes were the second flood of a
        // table paying again for the first one's answers.
        //
        // Exact because a memo scope is only ever a lie if the board moves
        // under it, and this one is opened over `&Game`: nothing inside can
        // mutate it. It is dropped before this function returns, so no caller
        // inherits it.
        // The raw reaches always need the complete board key, even while the
        // evaluator prices stale own moves. Production already formed that
        // exact key above; reusing it removes one complete roster hash per
        // outer-cache miss.
        let (reach_key, full_units_fold) = match (production_reach_key, production_units_fold) {
            (Some(rk), Some(uf)) => (rk, Some(uf)),
            _ => {
                let uf = g.units_fold_kept(None, || Self::envelope_units_fold(g, None));
                (
                    (
                        g.turn,
                        Self::attack_envelope_fingerprint_with_units_fold_and_city(
                            g,
                            belligerence,
                            city_fp,
                            uf,
                        ),
                    ),
                    Some(uf),
                )
            }
        };
        // Lazily open a single `QueryMemo` inside `compute_enemy_attack_envelopes`
        // only when an enemy actually misses `store` and needs a fresh flood.
        // Zero-invalidation reuses, peacetime empty exits, and all-hit boards pay
        // zero memo setup/teardown.
        let envelopes = self.compute_enemy_attack_envelopes(
            g,
            pid,
            reach_key,
            belligerence,
            city_fp,
            full_units_fold,
            prior_envelopes,
        );
        *slot = Some(std::sync::Arc::new(AttackEnvelopeCache {
            key,
            envelopes: std::sync::Arc::clone(&envelopes),
        }));
        envelopes
    }

    /// Everything `attack_reach` reads: every unit's identity, owner, place,
    /// health, movement and fighting state (an own unit's place matters too —
    /// its zone of control ends an enemy's move), every city's identity,
    /// owner and place, the map epoch, and the war ledger. FNV-1a over those
    /// fields in table order, so equal boards hash equal. `skip_owner` leaves
    /// one seat's units out — see `envelope_cache_across_own_moves`.
    ///
    /// ★★★ A WORD AT A TIME. This is the most-executed loop in the envelope
    /// machinery — one 150-turn game at the standard shape asks 51,500 times
    /// and mixes 13,118,014 units doing it — and FNV-1a is defined a *byte* at
    /// a time, so each of the seven fields per unit cost eight rounds of
    /// xor-and-multiply: 734 million rounds a game to answer "is this the same
    /// board". The mix is now the one `vision_key` in `src/game.rs` uses, a
    /// round per field, which is the shape this repository already trusts for
    /// the sight cache's keys.
    ///
    /// Nothing reads the number. It is compared for equality against the
    /// previous ask's and thrown away, so the only property that matters is
    /// that different boards keep giving different values. The units and
    /// cities each supply a roster fold. Moving a unit leaves the cities'
    /// answer intact, including on speculative boards.
    pub(crate) fn attack_envelope_fingerprint(g: &Game, skip_owner: Option<usize>) -> u64 {
        Self::attack_envelope_fingerprint_with_belligerence_and_city(
            g,
            skip_owner,
            Self::envelope_belligerence_fingerprint(g),
            Self::envelope_city_fingerprint(g),
        )
    }

    fn attack_envelope_fingerprint_with_belligerence_and_city(
        g: &Game,
        skip_owner: Option<usize>,
        belligerence: u64,
        city_fp: u64,
    ) -> u64 {
        let units_fold = g.units_fold_kept(skip_owner, || Self::envelope_units_fold(g, skip_owner));
        Self::attack_envelope_fingerprint_with_units_fold_and_city(
            g,
            belligerence,
            city_fp,
            units_fold,
        )
    }

    fn attack_envelope_fingerprint_with_units_fold_and_city(
        g: &Game,
        belligerence: u64,
        city_fp: u64,
        units_fold: u64,
    ) -> u64 {
        let mut hash = FINGERPRINT_SEED;
        let mut mix = |value: u64| {
            hash = (hash ^ value).wrapping_mul(FINGERPRINT_SEED);
            hash ^= hash >> 29;
        };
        mix(g.map.tiles.epoch());
        // ⚠ The epoch alone does not name a map: a copy made to plan on (a
        // fog-honest decision view, a speculative branch) numbers its writes
        // from the epoch it was copied at, so a copy and the board it came
        // from can show the same epoch over different tiles. The write chain
        // tells two histories apart (`TileGrid::write_chain`).
        mix(g.map.tiles.write_chain());
        // ⚠ Who is at war with whom, not how many wars: an envelope's flood
        // reads `is_at_war` between the mover and every unit beside its path,
        // and a city-state's belligerence follows its suzerain. The same
        // reading the per-enemy board stamps itself with.
        mix(belligerence);
        // The seat to act: an enemy's reach reads its owner's own state, which
        // only its owner's turn changes (see `EnvelopeBoard::stamp`).
        mix(g.current as u64);
        // The units are most of the key and the part least often changed
        // between two asks: kept while no unit is written.
        mix(units_fold);
        mix(g.cities.len() as u64);
        mix(city_fp);
        // What every owner knows; see `EnvelopeBoard::stamp`.
        mix(Self::envelope_knowledge_fold(g));
        hash
    }

    /// How many technologies and civics each player knows, folded: what an
    /// enemy may embark on, cross and climb comes from its owner's trees.
    /// See `EnvelopeBoard::stamp`.
    fn envelope_knowledge_fold(g: &Game) -> u64 {
        let mut hash = FINGERPRINT_SEED;
        for player in g.players.iter() {
            hash = (hash ^ (((player.techs.len() as u64) << 32) | player.civics.len() as u64))
                .wrapping_mul(FINGERPRINT_SEED);
            hash ^= hash >> 29;
        }
        hash
    }

    /// The units' part of [`Self::attack_envelope_fingerprint`]: every unit
    /// but `skip_owner`'s, by what an enemy's reach reads of it.
    fn envelope_units_fold(g: &Game, skip_owner: Option<usize>) -> u64 {
        const LANE1_SEED: u64 = FINGERPRINT_SEED ^ 0x9e37_79b9_7f4a_7c15;
        const LANE2_SEED: u64 = FINGERPRINT_SEED ^ 0xbf58_476d_1ce4_e5b9;
        let mut h0 = FINGERPRINT_SEED;
        let mut h1 = LANE1_SEED;
        let mut h2 = LANE2_SEED;
        #[inline(always)]
        fn mix_lane(mut h: u64, value: u64) -> u64 {
            h = (h ^ value).wrapping_mul(FINGERPRINT_SEED);
            h ^ (h >> 29)
        }
        #[inline(always)]
        fn fold_unit(h0: &mut u64, h1: &mut u64, h2: &mut u64, unit: &crate::game::Unit) {
            // Pack disjoint fields into 3 independent lanes so the 64-bit
            // multiplies execute in parallel instead of a 3-deep serial chain.
            // Cast each signed axial coordinate to its own 32-bit half before widening.
            let w0 = (u64::from(unit.id) << 32) | u64::from(unit.kind.id());
            let w1 = (u64::from(unit.pos.0 as u32) << 32) | u64::from(unit.pos.1 as u32);
            // ★★ THE LOCK, THE LINK AND THE PATROL. `formation_movement_locked_by_zoc`
            // reads these three flags and the linked peer, and a fighter's
            // patrol refuses entry to the tile it flies over; none of them moves
            // the unit. The table handed back whole on a key hit must answer for
            // them as the per-enemy delta (`EnvelopeUnit`) does: a unit locked
            // in place since the key was taken has an empty flood, and the old
            // table gave it its whole reach. Found by the outer-table audit on a
            // production-player gene screen.
            let patrol = unit.air_patrol.then_some(unit.air_patrol_pos).flatten();
            // Formation is a byte; pack `owner` in bits 14..30 for ordinary seat counts
            // so the common case mixes 1 word per lane instead of 4 serial words.
            let owner_inline = unit.owner < (1 << 16);
            let owner_bits = if owner_inline {
                (unit.owner as u64) << 14
            } else {
                1u64 << 30
            };
            let w2 = u64::from(unit.formation)
                | (u64::from(unit.zoc_stopped) << 8)
                | (u64::from(unit.started_turn_in_zoc) << 9)
                | (u64::from(unit.acted) << 10)
                | (u64::from(unit.moved) << 11)
                | (u64::from(unit.linked_to.is_some()) << 12)
                | (u64::from(patrol.is_some()) << 13)
                | owner_bits
                | (u64::from(unit.linked_to.unwrap_or_default()) << 32);
            *h0 = mix_lane(*h0, w0);
            *h1 = mix_lane(*h1, w1);
            *h2 = mix_lane(*h2, w2);
            if !owner_inline {
                *h2 = mix_lane(*h2, unit.owner as u64);
            }
            if let Some((q, r)) = patrol {
                *h1 = mix_lane(*h1, (u64::from(q as u32) << 32) | u64::from(r as u32));
            }
        }
        if let Some(skip) = skip_owner {
            for unit in g.units.values() {
                if unit.owner != skip {
                    fold_unit(&mut h0, &mut h1, &mut h2, unit);
                }
            }
        } else {
            for unit in g.units.values() {
                fold_unit(&mut h0, &mut h1, &mut h2, unit);
            }
        }
        let mut hash = mix_lane(h0, h1 ^ 0x94d0_49bb_1331_11eb);
        hash = mix_lane(hash, h2 ^ 0x517c_c1b7_2722_0a95);
        hash
    }

    /// The tiles a board change must touch before an envelope is worth
    /// recomputing: the unit's movement flood and every neighbour of it.
    #[cfg(test)]
    pub(super) fn envelope_sensitive_tiles(
        g: &Game,
        unit: &crate::game::Unit,
        flood: &[Pos],
    ) -> EnvelopeReach {
        Self::envelope_sensitive_tiles_fast(g, unit, flood)
    }

    fn envelope_sensitive_tiles_fast(
        g: &Game,
        unit: &crate::game::Unit,
        flood: &[Pos],
    ) -> EnvelopeReach {
        // Adjacent stands repeatedly mark the same tiles. Deduplicate by
        // generation-stamped tile index in TLS scratch without allocating a
        // full-map bitset or scanning all 3,400+ map bits per envelope miss.
        let tiles = g.map.tiles.values().as_slice();
        let len = tiles.len();
        ENVELOPE_SENSITIVE_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen_gen.len() < len {
                scratch.seen_gen.resize(len, 0);
            }
            scratch.gen = scratch.gen.wrapping_add(1);
            if scratch.gen == 0 {
                scratch.seen_gen.fill(0);
                scratch.gen = 1;
            }
            let cur_gen = scratch.gen;
            scratch.touched.clear();
            let SensitiveScratch {
                seen_gen, touched, ..
            } = &mut *scratch;
            let mut extra = Vec::new();
            // ★★★★★ AN EMPTY FLOOD IS NOT AN EMPTY SENSITIVITY. `flow_past` returns
            // nothing at all when `formation_movement_locked_by_zoc` holds, and a
            // set built only from the flood is then empty — so no board change ever
            // touches it and the envelope is frozen for the rest of the game, still
            // empty long after the lock lifts. That is the leak `speed_ab.py`
            // refused twice in #2159 and inspection missed twice: the audit found
            // it in one run, every report showing tiles *gained* and none lost,
            // around a unit whose cached envelope was empty.
            //
            // The lock is read off this unit's own ground — its `zoc_stopped`,
            // whether it acted without moving, and `in_enemy_zoc_for` at its own
            // tile — so its own tile and their neighbours are always sensitive,
            // flood or no flood. The same goes for a linked peer, whose lock locks
            // the leader.
            let adj = g.map.cached_neighbor_indices();
            let mut seed = |pos: Pos| {
                if let Some(index) = g.map.tiles.index_of(pos) {
                    if seen_gen[index] != cur_gen {
                        seen_gen[index] = cur_gen;
                        touched.push(index as u32);
                    }
                    let fallback_nbrs;
                    let nbr_slice = match adj {
                        Some(a) => a[index].as_slice(),
                        None => {
                            fallback_nbrs = g.map.neighbor_indices(index);
                            fallback_nbrs.as_slice()
                        }
                    };
                    for &neighbor in nbr_slice {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                } else {
                    // A partial observation can leave a peer off the grid.
                    extra.push(pos);
                    extra.extend(g.nbrs(pos));
                }
            };
            seed(unit.pos);
            if let Some(peer) = unit.linked_to.and_then(|id| g.units.get(&id)) {
                seed(peer.pos);
            }
            for &tile in flood {
                seed(tile);
            }
            // A trip ends far from the flood when something stands in the way
            // there, and a new tunnel can lengthen one.
            if let Some(tunnels) = g.tunnels() {
                tunnels.tiles().for_each(|at| seed(tiles[at as usize].pos));
            }
            // ★★★ A ZONE OF CONTROL TWO TILES OUT SHAPES THE FLOOD. The flood
            // holds only tiles the unit stands on with moves left
            // (`NEEDS_MOVEMENT_LEFT`), so a tile where an adjacent unit's zone
            // of control stops it is not in the flood, and the unit exerting
            // that zone stands two tiles beyond it. One ring missed it: when it
            // stepped away the enemy's reach grew and the kept envelope did not
            // (`CIVVIS_ENVELOPE_AUDIT`, 6 Deity games: barbarian Scouts and
            // Warriors short by one to four tiles from turn 2). A second ring
            // holds every tile whose occupant can stop a step out of the flood.
            let ring_one = touched.len();
            for i in 0..ring_one {
                let index = touched[i] as usize;
                let fallback_nbrs;
                let nbr_slice = match adj {
                    Some(a) => a[index].as_slice(),
                    None => {
                        fallback_nbrs = g.map.neighbor_indices(index);
                        fallback_nbrs.as_slice()
                    }
                };
                for &neighbor in nbr_slice {
                    let nb = neighbor as usize;
                    if seen_gen[nb] != cur_gen {
                        seen_gen[nb] = cur_gen;
                        touched.push(neighbor);
                    }
                }
            }
            for i in 0..extra.len() {
                let pos = extra[i];
                extra.extend(g.nbrs(pos));
            }
            if extra.is_empty() {
                // `TileGrid::values()` is strictly ordered by ascending `Pos`,
                // so sorting 4-byte tile indices establishes exact ascending
                // `Pos` order faster than sorting `(i32, i32)` pairs.
                touched.sort_unstable();
                let mut positions = Vec::with_capacity(touched.len());
                for &index in touched.iter() {
                    positions.push(tiles[index as usize].pos);
                }
                debug_assert!(positions.windows(2).all(|w| w[0] < w[1]));
                EnvelopeReach::from_shared_tiles(std::sync::Arc::from(positions))
            } else {
                let mut positions = Vec::with_capacity(touched.len() + extra.len());
                for &index in touched.iter() {
                    positions.push(tiles[index as usize].pos);
                }
                positions.extend(extra);
                EnvelopeReach::from_tiles(positions)
            }
        })
    }

    /// Whether `CIVVIS_ENVELOPE_AUDIT` asked for the reuse audit. Read once:
    /// the check sits in the hottest path in the simulator, and an environment
    /// lookup per reuse would be measuring the instrument.
    fn envelope_audit_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_ENVELOPE_AUDIT").is_some())
    }

    /// ⚠ DIAGNOSTIC ONLY. Describes one envelope that was reused when it should
    /// not have been, with everything needed to name the input nobody tracked.
    fn report_stale_envelope(
        g: &Game,
        unit: &crate::game::Unit,
        stale: &EnvelopeReach,
        fresh: &EnvelopeReach,
    ) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEEN: AtomicUsize = AtomicUsize::new(0);
        if SEEN.fetch_add(1, Ordering::Relaxed) >= 6 {
            return;
        }
        let gained: Vec<Pos> = fresh
            .iter()
            .filter(|p| !stale.contains(p))
            .copied()
            .collect();
        let lost: Vec<Pos> = stale
            .iter()
            .filter(|p| !fresh.contains(p))
            .copied()
            .collect();
        let near = |pos: Pos| -> Vec<String> {
            g.units
                .values()
                .filter(|other| g.wdist(other.pos, pos) <= 3)
                .map(|other| {
                    format!(
                        "{}#{}@{:?}p{}{}",
                        other.kind.as_str(),
                        other.id,
                        other.pos,
                        other.owner,
                        if other.air_patrol { "!patrol" } else { "" }
                    )
                })
                .collect()
        };
        eprintln!(
            "STALE turn={} enemy={}#{} at {:?} owner={} formation={} zoc_stopped={}\n               gained={:?}\n  lost={:?}\n  near_gained={:?}\n  near_lost={:?}",
            g.turn,
            unit.kind.as_str(),
            unit.id,
            unit.pos,
            unit.owner,
            unit.formation,
            unit.zoc_stopped,
            &gained[..gained.len().min(6)],
            &lost[..lost.len().min(6)],
            gained.first().map(|p| near(*p)).unwrap_or_default(),
            lost.first().map(|p| near(*p)).unwrap_or_default(),
        );
    }

    /// Everything that moved, appeared or changed spec since the last board
    /// this controller was asked about, as the tiles those changes touched.
    ///
    /// ★★★★★ THE HASH THIS REPLACES WAS 7.1% OF THE MAIN THREAD. Keying each
    /// envelope on a hash of its own neighbourhood is exact, but it costs a
    /// sweep of every unit and city *per enemy, per ask* — and on the profile
    /// after #2151 that sweep cost almost as much as the recomputes it saved.
    ///
    /// A board delta answers the same question far more cheaply. An enemy's
    /// envelope depends only on the map, the war ledger, the cities, and the
    /// tiles [`Self::envelope_sensitive_tiles`] recorded for it. If none of
    /// those changed since the previous ask, an envelope that was right then
    /// is still right now — so the reuse test becomes "did any changed tile
    /// land in this unit's sensitive set", over a change list that is usually
    /// one unit long because the caller has stepped one unit and asked again.
    ///
    /// ⚠ The sensitive set, not a radius. #2151 keyed each envelope on a hash
    /// of a disk sized by a movement-derived reach bound; #2163 replaced that
    /// with the unit's own flood, which is exact rather than generous and does
    /// not go empty under a zone-of-control lock. Nothing computes that radius
    /// any more — `enemy_envelope_key` and the bound are both gone — and a
    /// comment that says otherwise is describing #2151.
    ///
    /// ⚠ The induction only holds while this is refreshed on *every* ask.
    /// `None` means "assume everything changed", which is what a first ask, a
    /// map edit, a war, or any city change returns.
    /// The tiles the changes touched — see [`Self::envelope_board_change`],
    /// which this is the delta half of. Kept because the invariants above are
    /// pinned on the delta alone, and a test should not have to know that the
    /// store's cleanup rides along with it.
    #[cfg(test)]
    pub(super) fn envelope_board_delta(&self, g: &Game) -> Option<Vec<Pos>> {
        self.envelope_board_change(g, None).touched
    }

    /// ★★★ THE DIFF IS A MERGE, NOT A REBUILD. Both rosters are ordered by
    /// id — `Game.units` is a `BTreeMap` and the stored board is kept in the
    /// same order — so the two are walked side by side. What this replaces
    /// built a fresh `HashMap` of *every unit in the game* on *every ask*,
    /// hashed each id once to insert it and once more to look up its
    /// predecessor, and then threw the old table away. The comparison it
    /// makes, field for field, is identical: `EnvelopeUnit`'s `PartialEq` is
    /// the same one, over the same fields, and the tiles reported are the
    /// same set. Only the order within the returned `Vec` differs, and its
    /// single reader asks whether a sensitive set contains any of them.
    /// The tiles the board changes since the last ask touched, for the
    /// per-enemy envelopes to test against their sensitive sets.
    ///
    /// ★★ `asker`'s OWN INERT UNITS ARE LEFT OUT. An envelope here is the reach
    /// of a military unit at war with the seat asking, and the two floods it is
    /// built from read other units in exactly two ways: zone of control
    /// (`in_enemy_zoc_for`, military units that `exerts_zoc`) and a hostile
    /// fighter's patrol (`can_enter_past`). The attack reach floods through
    /// units (`through_units`), and the strike reach's arrivals
    /// (`approach_arrivals_with`) read a tile holding one of the asker's
    /// civilians, religious or support units exactly as they read an empty
    /// one: `entry_at_neighbor` answers `Stop` for both when the mover is at
    /// war with the occupant, which every envelope's subject is. So a Builder,
    /// a Settler or a Missionary of the asker's walking about cannot change
    /// any envelope this seat is told, and each such step used to re-flood
    /// every enemy whose movement field it crossed. Only a change of place,
    /// formation or lock is left out this way: a unit that changed owner or
    /// kind, started a patrol, or left the board is reported as before.
    ///
    /// ⚠ That argument holds for the asker only. A third seat's Builder can
    /// turn a `Stop` into a `Pass` for a mover at peace with it, so the board
    /// remembers whose changes it left out (`skipped_for`) and treats an ask
    /// on behalf of any other seat as "everything changed". One AI plays one
    /// seat, so in play that never fires.
    ///
    /// ★★★ A MAP WRITE IS REPORTED BY TILE, NOT AS "EVERYTHING CHANGED". This
    /// board used to carry the map epoch in its stamp, so any tile opened for
    /// writing anywhere — a Builder's improvement, a chop, one tile of border
    /// growth — re-flooded every enemy on the next ask: 3,063 times in one
    /// 210-turn site game, three quarters of every flood the envelopes ran,
    /// almost always for one to five tiles. The map now keeps a short log of
    /// what it opened (`TileGrid::writes_since`), and the tiles are tested
    /// against each envelope's `sight`: the disk around the unit out to its
    /// farthest flood tile, or on a board with tunnels the farthest tile that
    /// decides where one leads, plus its attack range. That is everything both
    /// floods read off the map. The attack reach reads tile costs, borders,
    /// cliffs, rivers and districts along its flood and one step beyond it,
    /// and line of sight from every flood tile out to its range; the strike
    /// reach's arrivals (`approach_arrivals_with`) relax the same costs with a
    /// stricter entry test, so they stay inside the attack flood, and they
    /// shoot from inside it. A unit whose flood was empty (locked in place
    /// this turn) has no `sight` and is refreshed by any write, since on a
    /// fresh turn its strike reach can walk where its attack reach cannot.
    /// A history that cannot be followed back (a whole-map write, another
    /// branch of a cloned game, a log overrun) is "everything changed".
    #[cfg(test)]
    pub(super) fn envelope_board_change(&self, g: &Game, asker: Option<usize>) -> EnvelopeChange {
        self.envelope_board_change_with_belligerence(
            g,
            asker,
            Self::envelope_belligerence_fingerprint(g),
            Self::envelope_city_fingerprint(g),
            None,
        )
        .0
    }

    /// Returns `(change, can_reuse_prior_output)`. `can_reuse_prior_output` is
    /// `true` only when the prior board was recorded by `enemy_attack_envelopes`
    /// (`prior.units_fold.is_some()`), `stamp` matched, no unit was added or
    /// removed, every unit kept its id/owner/kind/patrol, and no non-`asker`
    /// unit changed any envelope-visible field.
    fn envelope_board_change_with_belligerence(
        &self,
        g: &Game,
        asker: Option<usize>,
        belligerence: u64,
        city_fp: u64,
        units_fold: Option<u64>,
    ) -> (EnvelopeChange, bool) {
        let mut previous = self
            .envelope_board
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let stamp = (
            belligerence,
            city_fp,
            g.turn,
            g.current,
            Self::envelope_knowledge_fold(g),
        );
        let map_chain = g.map.tiles.write_chain();
        let inert = |unit: &crate::game::Unit| {
            asker == Some(unit.owner)
                && with_envelope_unit_flags(&g.rules, |table| {
                    (table.unit_flags(unit.kind) & ENV_U_MILITARY) == 0
                })
                && !g.exerts_zoc(unit)
        };
        let written = previous
            .as_ref()
            .filter(|prior| {
                prior.stamp == stamp && prior.skipped_for.is_none_or(|seat| Some(seat) == asker)
            })
            .and_then(|prior| g.map.tiles.writes_since(prior.map_chain));
        if let (Some(prior), Some(mut written)) = (previous.as_mut(), written) {
            if written.len() > 1 {
                written.sort_unstable();
                written.dedup();
            }
            let prior_from_envelopes = prior.units_fold.is_some();
            let mut skipped_for = prior.skipped_for;
            let mut touched = Vec::new();
            let mut removed = false;
            // Fast path: when only map tiles changed and the full-roster fold
            // and count match `prior`, no unit moved, appeared, disappeared, or
            // changed envelope-visible state.
            if units_fold.is_some()
                && prior.units_fold == units_fold
                && prior.units.len() == g.units.len()
            {
                prior.stamp = stamp;
                prior.map_chain = map_chain;
                return (
                    EnvelopeChange {
                        touched: Some(touched),
                        written,
                        removed: false,
                    },
                    prior_from_envelopes,
                );
            }
            let mut reuse_ok = prior_from_envelopes && asker.is_some();
            // Common case: the same unit roster with one or more units moved
            // or updated. Diff and update `prior.units` in place without
            // allocating a replacement vector.
            if prior.units.len() == g.units.len() {
                let mut mismatch = None;
                for (index, ((old_id, was), (id, unit))) in
                    prior.units.iter_mut().zip(g.units.iter()).enumerate()
                {
                    if *old_id != *id {
                        mismatch = Some(index);
                        reuse_ok = false;
                        break;
                    }
                    let now = EnvelopeUnit::of(unit);
                    if *was != now {
                        if was.owner != now.owner
                            || was.kind != now.kind
                            || was.patrol != now.patrol
                            || Some(now.owner) != asker
                        {
                            reuse_ok = false;
                        }
                        if was.owner == now.owner
                            && was.kind == now.kind
                            && was.patrol.is_none()
                            && now.patrol.is_none()
                            && inert(unit)
                        {
                            skipped_for = asker;
                        } else {
                            touched.push(was.pos);
                            touched.push(now.pos);
                            touched.extend(was.patrol);
                            touched.extend(now.patrol);
                        }
                        *was = now;
                    }
                }
                if let Some(split) = mismatch {
                    let tail = prior.units.split_off(split);
                    prior
                        .units
                        .reserve(g.units.len().saturating_sub(prior.units.len()));
                    let mut before = tail.iter().peekable();
                    for (id, unit) in g.units.iter().skip(split) {
                        let now = EnvelopeUnit::of(unit);
                        while before.peek().is_some_and(|(gone, _)| gone < id) {
                            let (_, gone) = before.next().expect("peeked");
                            removed = true;
                            touched.push(gone.pos);
                            touched.extend(gone.patrol);
                        }
                        match before.peek() {
                            Some((same, was)) if same == id => {
                                if *was != now {
                                    if was.owner == now.owner
                                        && was.kind == now.kind
                                        && was.patrol.is_none()
                                        && now.patrol.is_none()
                                        && inert(unit)
                                    {
                                        skipped_for = asker;
                                    } else {
                                        touched.push(was.pos);
                                        touched.push(now.pos);
                                        touched.extend(was.patrol);
                                        touched.extend(now.patrol);
                                    }
                                }
                                before.next();
                            }
                            _ => {
                                if now.patrol.is_none() && inert(unit) {
                                    skipped_for = asker;
                                } else {
                                    touched.push(now.pos);
                                    touched.extend(now.patrol);
                                }
                            }
                        }
                        prior.units.push((*id, now));
                    }
                    for (_, gone) in before {
                        removed = true;
                        touched.push(gone.pos);
                        touched.extend(gone.patrol);
                    }
                }
            } else {
                reuse_ok = false;
                let mut units: Vec<(u32, EnvelopeUnit)> = Vec::with_capacity(g.units.len());
                let mut before = prior.units.iter().peekable();
                for (id, unit) in g.units.iter() {
                    let now = EnvelopeUnit::of(unit);
                    // Everything the old board held below this id is gone from
                    // the new one: both walks are ascending.
                    while before.peek().is_some_and(|(gone, _)| gone < id) {
                        let (_, gone) = before.next().expect("peeked");
                        removed = true;
                        touched.push(gone.pos);
                        touched.extend(gone.patrol);
                    }
                    match before.peek() {
                        Some((same, was)) if same == id => {
                            if *was != now {
                                if was.owner == now.owner
                                    && was.kind == now.kind
                                    && was.patrol.is_none()
                                    && now.patrol.is_none()
                                    && inert(unit)
                                {
                                    skipped_for = asker;
                                } else {
                                    touched.push(was.pos);
                                    touched.push(now.pos);
                                    touched.extend(was.patrol);
                                    touched.extend(now.patrol);
                                }
                            }
                            before.next();
                        }
                        _ => {
                            if now.patrol.is_none() && inert(unit) {
                                skipped_for = asker;
                            } else {
                                touched.push(now.pos);
                                touched.extend(now.patrol);
                            }
                        }
                    }
                    units.push((*id, now));
                }
                for (_, gone) in before {
                    removed = true;
                    touched.push(gone.pos);
                    touched.extend(gone.patrol);
                }
                prior.units = units;
            }
            prior.stamp = stamp;
            prior.map_chain = map_chain;
            prior.units_fold = units_fold;
            prior.skipped_for = skipped_for;
            return (
                EnvelopeChange {
                    touched: Some(touched),
                    written,
                    removed,
                },
                reuse_ok,
            );
        }
        let mut units = previous
            .take()
            .map(|mut prior| {
                prior.units.clear();
                prior.units
            })
            .unwrap_or_default();
        units.reserve(g.units.len().saturating_sub(units.capacity()));
        units.extend(
            g.units
                .iter()
                .map(|(id, unit)| (*id, EnvelopeUnit::of(unit))),
        );
        *previous = Some(EnvelopeBoard {
            stamp,
            map_chain,
            units,
            units_fold,
            skipped_for: None,
        });
        // Nothing is known about what left the board, so the store's
        // cleanup must run.
        (
            EnvelopeChange {
                touched: None,
                written: Vec::new(),
                removed: true,
            },
            false,
        )
    }

    /// Read-only variant of [`Self::envelope_board_change_with_belligerence`]
    /// for disposable speculative lookahead clones: computes the exact delta
    /// relative to the live `envelope_board` snapshot without mutating it.
    fn peek_envelope_board_change(
        &self,
        g: &Game,
        asker: Option<usize>,
        belligerence: u64,
        city_fp: u64,
    ) -> EnvelopeChange {
        let previous = self
            .envelope_board
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let stamp = (
            belligerence,
            city_fp,
            g.turn,
            g.current,
            Self::envelope_knowledge_fold(g),
        );
        let written = previous
            .as_ref()
            .filter(|prior| {
                prior.stamp == stamp && prior.skipped_for.is_none_or(|seat| Some(seat) == asker)
            })
            .and_then(|prior| g.map.tiles.writes_since(prior.map_chain));
        let (Some(prior), Some(mut written)) = (previous.as_ref(), written) else {
            return EnvelopeChange {
                touched: None,
                written: Vec::new(),
                removed: true,
            };
        };
        if written.len() > 1 {
            written.sort_unstable();
            written.dedup();
        }
        let inert = |unit: &crate::game::Unit| {
            asker == Some(unit.owner)
                && with_envelope_unit_flags(&g.rules, |table| {
                    (table.unit_flags(unit.kind) & ENV_U_MILITARY) == 0
                })
                && !g.exerts_zoc(unit)
        };
        let mut touched = Vec::new();
        let mut removed = false;
        let mut before = prior.units.iter().peekable();
        for (id, unit) in g.units.iter() {
            let now = EnvelopeUnit::of(unit);
            while before.peek().is_some_and(|(gone, _)| gone < id) {
                let (_, gone) = before.next().expect("peeked");
                removed = true;
                touched.push(gone.pos);
                touched.extend(gone.patrol);
            }
            match before.peek() {
                Some((same, was)) if same == id => {
                    if *was != now
                        && !(was.owner == now.owner
                            && was.kind == now.kind
                            && was.patrol.is_none()
                            && now.patrol.is_none()
                            && inert(unit))
                    {
                        touched.push(was.pos);
                        touched.push(now.pos);
                        touched.extend(was.patrol);
                        touched.extend(now.patrol);
                    }
                    before.next();
                }
                _ => {
                    if !(now.patrol.is_none() && inert(unit)) {
                        touched.push(now.pos);
                        touched.extend(now.patrol);
                    }
                }
            }
        }
        for (_, gone) in before {
            removed = true;
            touched.push(gone.pos);
            touched.extend(gone.patrol);
        }
        if touched.len() == 2 && touched[0] == touched[1] {
            touched.pop();
        } else if touched.len() > 2 {
            touched.sort_unstable();
            touched.dedup();
        }
        EnvelopeChange {
            touched: Some(touched),
            written,
            removed,
        }
    }

    /// Who is at war with whom, as `attack_reach` sees it.
    ///
    /// ★★★★★ `wars.len()` WAS NOT ENOUGH AND THE HOLE IS NOT ACADEMIC.
    /// `flow_past` reaches other units only through `in_enemy_zoc_for`, which
    /// asks `is_at_war` — and `is_at_war` consults `at_war` *and*, for a
    /// city-state, `suzerain_of`, which is derived from every major's envoys.
    /// An envoy changes hands with no unit moving, no city changing and no
    /// entry added to `wars`, and it can flip a whole city-state's belligerence
    /// and therefore its zone of control.
    ///
    /// ⚠ Found by `tools/speed_ab.py` refusing a tighter invalidation set:
    /// with a generous radius this was masked, because almost any nearby unit
    /// moving invalidated anyway. `advanced_v1_plays_the_same_game_it_always_did`
    /// passed throughout — the anchor's five profiles do not move an envoy in
    /// a way that matters.
    pub(crate) fn envelope_belligerence_fingerprint(g: &Game) -> u64 {
        let mut hash = FINGERPRINT_SEED;
        let mut mix = |value: u64| {
            hash = (hash ^ value).wrapping_mul(FINGERPRINT_SEED);
            hash ^= hash >> 29;
        };
        mix(g.wars.len() as u64);
        for (left, right) in &g.at_war {
            mix(*left as u64);
            mix(*right as u64);
        }
        mix(g.minor_suzerain_fold());
        hash
    }

    /// The cities as `attack_reach` sees them: identity, owner and place.
    pub(crate) fn envelope_city_fingerprint(g: &Game) -> u64 {
        g.cities.location_stamp()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_enemy_attack_envelopes(
        &self,
        g: &Game,
        pid: usize,
        reach_key: (u32, u64),
        belligerence: u64,
        city_fp: u64,
        units_fold: Option<u64>,
        prior_envelopes: Option<std::sync::Arc<AttackEnvelopes>>,
    ) -> std::sync::Arc<AttackEnvelopes> {
        let mut store = self
            .enemy_envelope_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (
            EnvelopeChange {
                touched: mut delta,
                written,
                removed,
            },
            reuse_ok,
        ) = self.envelope_board_change_with_belligerence(
            g,
            Some(pid),
            belligerence,
            city_fp,
            units_fold,
        );
        if let Some(touched) = delta.as_mut() {
            if touched.len() == 2 && touched[0] == touched[1] {
                touched.pop();
            } else if touched.len() > 2 {
                touched.sort_unstable();
                touched.dedup();
            }
        }
        // The next query will only see changes since this one. Invalidate
        // the old entries before adding any new ones, including enemies
        // temporarily out of sight (see exactness_tests). This way even an
        // unread entry sees every change, and fresh entries need no list
        // of exceptions at the end. The board and store share this lock.
        //
        // A missed or untraceable change reports removed=true. Otherwise
        // every id in the old store still belongs to the new board unless
        // the delta saw a removal. Air units use their own key on lookup.
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let store_len_before = store.len();
        Self::retain_valid_envelopes(
            g,
            &mut store,
            delta.as_deref(),
            &written,
            removed,
            flat_cylinder_width,
        );
        let war_mask = Self::envelope_war_mask(g, pid);
        if war_mask == Some(0) {
            return empty_attack_envelopes();
        }
        let by_owner = war_mask.map(|_| g.units.by_owner_arc());
        let can_try_reuse = reuse_ok
            && !removed
            && store.len() == store_len_before
            && !Self::envelope_audit_enabled()
            && g.host_observed.is_empty();
        let has_delta = delta.is_some();
        with_envelope_unit_flags(&g.rules, |table| {
            let uflags = table.flags.as_slice();
            // Zero-invalidation reuse: when only `pid`'s own units moved (or only
            // distant tiles were written), no cached enemy envelope was evicted,
            // and no stealthy combat enemy at war with `pid` exists whose
            // detection could flip, the previous `Arc<AttackEnvelopes>` is
            // bit-identically unchanged.
            if can_try_reuse {
                if let Some(prior_out) = prior_envelopes {
                    let any_stealth_enemy = if let Some(mut mask) = war_mask {
                        let by_owner = by_owner.as_deref().unwrap();
                        let mut found = false;
                        'stealth: while mask != 0 {
                            let owner = mask.trailing_zeros() as usize;
                            mask &= mask - 1;
                            if let Some(uids) = by_owner.get(owner) {
                                for &uid in uids {
                                    let Some(u) = g.units.get(&uid) else {
                                        continue;
                                    };
                                    let f = uflags.get(u.kind.id() as usize).copied().unwrap_or(0);
                                    if (f & ENV_U_COMBAT) != 0 && table.is_stealthy_with_flags(f, u)
                                    {
                                        found = true;
                                        break 'stealth;
                                    }
                                }
                            }
                        }
                        found
                    } else {
                        g.units.values().any(|u| {
                            if u.owner == pid || !g.is_at_war(pid, u.owner) {
                                return false;
                            }
                            let f = uflags.get(u.kind.id() as usize).copied().unwrap_or(0);
                            (f & ENV_U_COMBAT) != 0 && table.is_stealthy_with_flags(f, u)
                        })
                    };
                    if !any_stealth_enemy {
                        return prior_out;
                    }
                }
            }
            let mut war = war_mask.is_none().then(|| crate::ai::WarMemo::new(g, pid));
            let mut out = AttackEnvelopes::with_capacity(store.len());
            let mut memo = None;
            let mut push_uid = |uid: u32| {
                let Some(unit) = g.units.get(&uid) else {
                    return;
                };
                let f = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                if (f & ENV_U_COMBAT) == 0 {
                    return;
                }
                if table.is_stealthy_with_flags(f, unit) && !g.unit_detected_by(unit, pid) {
                    return;
                }
                let reach = Self::resolve_enemy_envelope(
                    g,
                    unit,
                    f,
                    reach_key,
                    has_delta,
                    flat_cylinder_width,
                    &mut store,
                    &mut memo,
                );
                if !reach.is_empty() {
                    out.push((unit.id, reach));
                }
            };
            if let Some(mask) = war_mask {
                let by_owner = by_owner.as_deref().unwrap();
                let count = mask.count_ones();
                if count == 1 {
                    let owner = mask.trailing_zeros() as usize;
                    if let Some(uids) = by_owner.get(owner) {
                        for &uid in uids {
                            push_uid(uid);
                        }
                    }
                } else if count == 2 {
                    // Two-way merge of two ascending `by_owner` slices: avoids
                    // TLS scratch, sorting, and double `g.units.get` lookups.
                    let owner_a = mask.trailing_zeros() as usize;
                    let owner_b = (mask & (mask - 1)).trailing_zeros() as usize;
                    let uids_a = by_owner.get(owner_a).map_or(&[][..], Vec::as_slice);
                    let uids_b = by_owner.get(owner_b).map_or(&[][..], Vec::as_slice);
                    let (mut ia, mut ib) = (0usize, 0usize);
                    while ia < uids_a.len() && ib < uids_b.len() {
                        let ua = uids_a[ia];
                        let ub = uids_b[ib];
                        if ua < ub {
                            push_uid(ua);
                            ia += 1;
                        } else {
                            push_uid(ub);
                            ib += 1;
                        }
                    }
                    for &uid in &uids_a[ia..] {
                        push_uid(uid);
                    }
                    for &uid in &uids_b[ib..] {
                        push_uid(uid);
                    }
                } else {
                    let mut hostile_units = HOSTILE_ENVELOPE_UNITS_SCRATCH
                        .with(|cell| std::mem::take(&mut *cell.borrow_mut()));
                    hostile_units.clear();
                    let mut m = mask;
                    let mut non_empty_owners = 0u32;
                    while m != 0 {
                        let owner = m.trailing_zeros() as usize;
                        m &= m - 1;
                        if let Some(uids) = by_owner.get(owner) {
                            let before = hostile_units.len();
                            for &uid in uids {
                                let Some(unit) = g.units.get(&uid) else {
                                    continue;
                                };
                                let f = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                                if (f & ENV_U_COMBAT) != 0 {
                                    hostile_units.push((uid, f));
                                }
                            }
                            if hostile_units.len() > before {
                                non_empty_owners += 1;
                            }
                        }
                    }
                    if non_empty_owners > 1 && hostile_units.len() > 1 {
                        hostile_units.sort_unstable();
                    }
                    for &(uid, f) in &hostile_units {
                        let Some(unit) = g.units.get(&uid) else {
                            continue;
                        };
                        if table.is_stealthy_with_flags(f, unit) && !g.unit_detected_by(unit, pid) {
                            continue;
                        }
                        let reach = Self::resolve_enemy_envelope(
                            g,
                            unit,
                            f,
                            reach_key,
                            has_delta,
                            flat_cylinder_width,
                            &mut store,
                            &mut memo,
                        );
                        if !reach.is_empty() {
                            out.push((unit.id, reach));
                        }
                    }
                    hostile_units.clear();
                    HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
                        let mut slot = cell.borrow_mut();
                        if hostile_units.capacity() > slot.capacity() {
                            *slot = hostile_units;
                        }
                    });
                }
            } else {
                for unit in g.units.values() {
                    if unit.owner == pid || !war.as_mut().unwrap().at_war_with(unit.owner) {
                        continue;
                    }
                    let f = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                    if (f & ENV_U_COMBAT) == 0 {
                        continue;
                    }
                    if table.is_stealthy_with_flags(f, unit) && !g.unit_detected_by(unit, pid) {
                        continue;
                    }
                    let reach = Self::resolve_enemy_envelope(
                        g,
                        unit,
                        f,
                        reach_key,
                        has_delta,
                        flat_cylinder_width,
                        &mut store,
                        &mut memo,
                    );
                    if !reach.is_empty() {
                        out.push((unit.id, reach));
                    }
                }
            }
            std::sync::Arc::new(out)
        })
    }

    #[inline]
    fn envelope_war_mask(g: &Game, pid: usize) -> Option<u64> {
        g.war_mask_cached(pid)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn envelope_entry_valid(
        g: &Game,
        id: &u32,
        entry: &EnemyEnvelope,
        delta: Option<&[Pos]>,
        touched_pair: Option<(Pos, Pos, bool)>,
        written: &[Pos],
        removed: bool,
        flat_cylinder_width: Option<i32>,
    ) -> bool {
        if removed && !g.units.contains_key(id) {
            return false;
        }
        if entry.air.is_some() {
            return true;
        }
        let Some(touched) = delta else {
            return false;
        };
        if let (Some(width), Some((centre, radius))) = (flat_cylinder_width, entry.sight) {
            if let Some((t0, t1, single)) = touched_pair {
                if (t0.1 - centre.1).abs() <= radius
                    && crate::hex::wdistance(t0, centre, width) <= radius
                    && entry.sensitive.contains(&t0)
                {
                    return false;
                }
                if !single
                    && (t1.1 - centre.1).abs() <= radius
                    && crate::hex::wdistance(t1, centre, width) <= radius
                    && entry.sensitive.contains(&t1)
                {
                    return false;
                }
            } else if !touched.iter().all(|tile| {
                (tile.1 - centre.1).abs() > radius
                    || crate::hex::wdistance(*tile, centre, width) > radius
                    || !entry.sensitive.contains(tile)
            }) {
                return false;
            }
        } else if !touched.iter().all(|tile| !entry.sensitive.contains(tile)) {
            return false;
        }
        if written.is_empty() {
            return true;
        }
        entry.sight.is_some_and(|(centre, radius)| {
            if let Some(width) = flat_cylinder_width {
                written.iter().all(|tile| {
                    (tile.1 - centre.1).abs() > radius
                        || crate::hex::wdistance(*tile, centre, width) > radius
                })
            } else {
                written.iter().all(|tile| g.wdist(*tile, centre) > radius)
            }
        })
    }

    fn retain_valid_envelopes(
        g: &Game,
        store: &mut crate::fast_map::FastMap<u32, EnemyEnvelope>,
        delta: Option<&[Pos]>,
        written: &[Pos],
        removed: bool,
        flat_cylinder_width: Option<i32>,
    ) {
        let has_written = !written.is_empty();
        if !(removed || has_written || delta.is_none_or(|d| !d.is_empty())) {
            return;
        }
        let touched_pair = delta.and_then(|d| match d {
            [t0] => Some((*t0, *t0, true)),
            [t0, t1] => Some((*t0, *t1, false)),
            _ => None,
        });
        store.retain(|id, entry| {
            Self::envelope_entry_valid(
                g,
                id,
                entry,
                delta,
                touched_pair,
                written,
                removed,
                flat_cylinder_width,
            )
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_enemy_envelope<'a>(
        g: &'a Game,
        unit: &crate::game::Unit,
        f: u8,
        reach_key: (u32, u64),
        has_delta: bool,
        flat_cylinder_width: Option<i32>,
        store: &mut crate::fast_map::FastMap<u32, EnemyEnvelope>,
        memo: &mut Option<crate::game::QueryMemo<'a>>,
    ) -> std::sync::Arc<EnvelopeReach> {
        // ★★ AN AIR UNIT IS KEPT BY ITS BASE, NOT BY ITS GROUND.
        // `attack_reach` gives an air unit the disk of its attack range
        // around `air_operation_origin` (its patrol tile, else its own),
        // which a radius around the unit's tile cannot watch, so air
        // units used to be recomputed on every ask, each a disk of its
        // whole range, and then the strike reach's same disk again
        // through `MovementReachCache`. The disk reads nothing but
        // that tile, that range and the unit's kind, so an air envelope
        // is kept exactly while those three stand (`EnemyEnvelope::air`).
        let air = ((f & ENV_U_AIR) != 0).then(|| {
            (
                unit.kind.id(),
                g.air_operation_origin(unit.id),
                g.unit_attack_range(unit.id),
            )
        });
        // Without a complete delta, recompute even a matching
        // aircraft on its first read, just as on a cold board.
        if has_delta {
            if let Some(entry) = store.get(&unit.id).filter(|entry| entry.air == air) {
                if Self::envelope_audit_enabled() {
                    let fresh = EnvelopeReach::from_tiles(g.attack_reach(unit.id));
                    if fresh != *entry.reach {
                        Self::report_stale_envelope(g, unit, &entry.reach, &fresh);
                    }
                }
                return std::sync::Arc::clone(&entry.reach);
            }
        }
        // ⚠ `attack_reach_from_flood` already returns these ascending
        // and distinct; re-collecting them into a second set was
        // building the same answer twice.
        let _ = memo.get_or_insert_with(|| g.movement_query_memo());
        let cached = g.cached_attack_reach_from_flood(reach_key, unit.id);
        let reach: std::sync::Arc<EnvelopeReach> =
            std::sync::Arc::new(EnvelopeReach::from_shared_tiles(cached.shared_targets()));
        // How far out a written tile can still reach this
        // envelope; see `envelope_board_change`. Include any
        // linked peer's position so `sight` also bounds
        // `entry.sensitive`.
        let flood = cached.flood();
        let sight = (!flood.is_empty()).then(|| {
            let mut farthest = if let Some(width) = flat_cylinder_width {
                flood
                    .iter()
                    .map(|tile| crate::hex::wdistance(unit.pos, *tile, width))
                    .max()
                    .unwrap_or(0)
            } else {
                flood
                    .iter()
                    .map(|tile| g.wdist(unit.pos, *tile))
                    .max()
                    .unwrap_or(0)
            };
            if let Some(peer) = unit.linked_to.and_then(|id| g.units.get(&id)) {
                if peer.pos != unit.pos {
                    let d = match flat_cylinder_width {
                        Some(width) => crate::hex::wdistance(unit.pos, peer.pos, width),
                        None => g.wdist(unit.pos, peer.pos),
                    };
                    farthest = farthest.max(d);
                }
            }
            if let Some(tunnels) = g.tunnels() {
                let tiles = g.map.tiles.values().as_slice();
                let away = |at: u32| g.wdist(unit.pos, tiles[at as usize].pos);
                farthest = farthest.max(tunnels.tiles().map(away).max().unwrap_or(0));
            }
            // One past the strike: the second sensitive ring lies there.
            (unit.pos, farthest + g.unit_attack_range(unit.id).max(1) + 1)
        });
        store.insert(
            unit.id,
            EnemyEnvelope {
                sight,
                air,
                reach: std::sync::Arc::clone(&reach),
                sensitive: Self::envelope_sensitive_tiles_fast(g, unit, cached.flood()),
            },
        );
        reach
    }

    #[inline]
    fn enemy_tile_reach_bound(
        g: &Game,
        unit: &crate::game::Unit,
        f: u8,
        table: &EnvelopeUnitFlags,
        board_min_road: f64,
    ) -> Option<(Pos, i32)> {
        if (f & ENV_U_AIR) != 0 {
            let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
            let range = if unit.promotions.is_empty() {
                table.unit_base_range(unit.kind)
            } else {
                g.unit_attack_range(unit.id)
            };
            return (range > 0).then_some((origin, range));
        }
        let max_moves = g.unit_max_moves(unit.id);
        if max_moves <= 0.0 {
            return None;
        }
        if !max_moves.is_finite() {
            return Some((unit.pos, i32::MAX));
        }
        let strike_range = if (f & ENV_U_RANGED) != 0 {
            let r = if unit.promotions.is_empty() && (f & ENV_U_SIEGE) == 0 {
                table.unit_base_range(unit.kind)
            } else {
                g.unit_attack_range(unit.id)
            };
            if (f & ENV_U_MELEE) != 0 {
                r.max(1)
            } else {
                r
            }
        } else {
            1
        };
        if strike_range <= 0 {
            return None;
        }
        let max_steps = if (f & ENV_U_SIEGE) != 0
            && (f & ENV_U_MELEE) == 0
            && !g.siege_may_attack_after_moving(unit)
        {
            0
        } else {
            let min_non_road = table.min_non_road_step_cost;
            let min_step = if (f & ENV_U_SEA) != 0 {
                min_non_road
            } else {
                board_min_road
            };
            if min_step >= min_non_road {
                ((max_moves / min_step) + 1e-9).floor() as i32
            } else {
                let start_road = g.map.get(unit.pos).map_or(1, |t| t.road);
                if start_road == 0 && g.tunnels().is_none() {
                    if max_moves <= min_non_road {
                        0
                    } else {
                        1 + (((max_moves - min_non_road) / min_step) + 1e-9).floor() as i32
                    }
                } else {
                    ((max_moves / min_step) + 1e-9).floor() as i32
                }
            }
        };
        Some((unit.pos, max_steps.saturating_add(strike_range)))
    }

    /// Exact mathematical upper bound `(origin, max_hex_distance)` on every
    /// tile `unit` could attack on a fresh turn, or `None` when rules allow
    /// non-positive movement costs or `unit` cannot attack.
    pub(super) fn single_unit_reach_bound(
        g: &Game,
        unit: &crate::game::Unit,
    ) -> Option<(Pos, i32)> {
        with_envelope_unit_flags(&g.rules, |table| {
            if !table.strictly_positive_moves_and_costs
                || table.min_non_road_step_cost <= 0.0
                || table.min_road_step_cost <= 0.0
            {
                return None;
            }
            let f = table.unit_flags(unit.kind);
            if (f & ENV_U_COMBAT) == 0 {
                return None;
            }
            let board_min_road = board_min_road_step_cost(g, table);
            Self::enemy_tile_reach_bound(g, unit, f, table, board_min_road)
        })
    }

    /// Populate `out` (in ascending unit ID order) with every hostile combat
    /// unit whose mathematical next-turn attack upper bound intersects
    /// `disk(center, disk_radius)`, returning `Some(any_stealth_enemy)`.
    /// Returns `None` on a board [`ReachRuler`] does not measure, and on a live
    /// host's.
    pub(super) fn hostile_disk_candidates(
        g: &Game,
        pid: usize,
        center: Pos,
        disk_radius: i32,
        out: &mut Vec<HostileDiskCandidate>,
    ) -> Option<bool> {
        out.clear();
        let ruler = ReachRuler::of(g).filter(|_| g.host_unit_facts.is_empty())?;
        let war_mask = Self::envelope_war_mask(g, pid)?;
        if war_mask == 0 {
            return Some(false);
        }
        with_envelope_unit_flags(&g.rules, |table| {
            if !table.strictly_positive_moves_and_costs
                || table.min_non_road_step_cost <= 0.0
                || table.min_road_step_cost <= 0.0
            {
                return None;
            }
            let board_min_road = board_min_road_step_cost(g, table);
            let any_stealth =
                with_hostile_bounds_entry(g, pid, war_mask, table, board_min_road, |entry| {
                    ruler.any_reaching(g, &entry.units, center, disk_radius, |e| {
                        let on_its_own_base =
                            disk_radius == 0 && (e.flags & ENV_U_AIR) != 0 && e.origin == center;
                        if !on_its_own_base {
                            out.push(HostileDiskCandidate {
                                uid: e.uid,
                                flags: e.flags,
                                origin: e.origin,
                                bound: e.bound,
                            });
                        }
                        false
                    });
                    entry.any_stealth_enemy
                });
            Some(any_stealth)
        })
    }

    /// Cached fast check for whether any hostile combatant's upper-bound reach
    /// intersects `disk(center, disk_radius)`, backed by `HOSTILE_BOUNDS_CACHE`.
    pub(super) fn any_hostile_combatant_can_reach_disk_cached(
        g: &Game,
        pid: usize,
        center: Pos,
        disk_radius: i32,
    ) -> Option<bool> {
        let ruler = ReachRuler::of(g).filter(|_| g.host_unit_facts.is_empty())?;
        let war_mask = Self::envelope_war_mask(g, pid)?;
        if war_mask == 0 {
            return Some(false);
        }
        with_envelope_unit_flags(&g.rules, |table| {
            if !table.strictly_positive_moves_and_costs
                || table.min_non_road_step_cost <= 0.0
                || table.min_road_step_cost <= 0.0
            {
                return None;
            }
            let board_min_road = board_min_road_step_cost(g, table);
            let found =
                with_hostile_bounds_entry(g, pid, war_mask, table, board_min_road, |entry| {
                    ruler.any_reaching(g, &entry.units, center, disk_radius, |_| true)
                });
            Some(found)
        })
    }

    /// Resolve enemy attack envelopes only for `candidates` (computed via
    /// [`Self::hostile_disk_candidates`]), returning `(envelopes, is_full_table)`.
    /// When the full-table outer cache already holds the exact board snapshot (or
    /// survives with zero invalidations), returns `(full_table, true)` in O(1);
    /// otherwise resolves only `candidates` into `enemy_envelope_cache` and returns
    /// `(subset, false)`.
    pub(super) fn enemy_attack_envelopes_for_disk_candidates(
        &self,
        g: &Game,
        pid: usize,
        candidates: &[HostileDiskCandidate],
        any_stealth_enemy: bool,
    ) -> (std::sync::Arc<AttackEnvelopes>, bool) {
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let belligerence = Self::envelope_belligerence_fingerprint(g);
        let city_fp = Self::envelope_city_fingerprint(g);
        let units_fold = g.units_fold_kept(None, || Self::envelope_units_fold(g, None));
        let full_fingerprint = Self::attack_envelope_fingerprint_with_units_fold_and_city(
            g,
            belligerence,
            city_fp,
            units_fold,
        );
        let key = (g.turn, pid, full_fingerprint);
        let reach_key = (g.turn, full_fingerprint);

        let mut slot = self
            .attack_envelope_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut prior_envelopes: Option<std::sync::Arc<AttackEnvelopes>> = None;
        if let Some(cache) = slot.as_ref() {
            if cache.key == key {
                if Self::envelope_audit_enabled() {
                    for (uid, reach) in cache.envelopes.iter() {
                        let fresh = EnvelopeReach::from_tiles(g.attack_reach(*uid));
                        if fresh != **reach {
                            if let Some(unit) = g.units.get(uid) {
                                Self::report_stale_envelope(g, unit, reach, &fresh);
                            }
                        }
                    }
                }
                return (std::sync::Arc::clone(&cache.envelopes), true);
            }
            if cache.key.0 == g.turn && cache.key.1 == pid {
                prior_envelopes = Some(std::sync::Arc::clone(&cache.envelopes));
            }
        }
        *slot = None;

        let mut store = self
            .enemy_envelope_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (
            EnvelopeChange {
                touched: mut delta,
                written,
                removed,
            },
            reuse_ok,
        ) = self.envelope_board_change_with_belligerence(
            g,
            Some(pid),
            belligerence,
            city_fp,
            Some(units_fold),
        );
        if let Some(touched) = delta.as_mut() {
            if touched.len() == 2 && touched[0] == touched[1] {
                touched.pop();
            } else if touched.len() > 2 {
                touched.sort_unstable();
                touched.dedup();
            }
        }
        let store_len_before = store.len();
        Self::retain_valid_envelopes(
            g,
            &mut store,
            delta.as_deref(),
            &written,
            removed,
            flat_cylinder_width,
        );
        if reuse_ok
            && !removed
            && store.len() == store_len_before
            && !any_stealth_enemy
            && !Self::envelope_audit_enabled()
            && g.host_observed.is_empty()
        {
            if let Some(prior_out) = prior_envelopes {
                *slot = Some(std::sync::Arc::new(AttackEnvelopeCache {
                    key,
                    envelopes: std::sync::Arc::clone(&prior_out),
                }));
                return (prior_out, true);
            }
        }

        let mut out = AttackEnvelopes::with_capacity(candidates.len());
        let mut memo = None;
        let has_delta = delta.is_some();
        with_envelope_unit_flags(&g.rules, |table| {
            for cand in candidates {
                let Some(unit) = g.units.get(&cand.uid) else {
                    continue;
                };
                if table.is_stealthy_with_flags(cand.flags, unit) && !g.unit_detected_by(unit, pid)
                {
                    continue;
                }
                let reach = Self::resolve_enemy_envelope(
                    g,
                    unit,
                    cand.flags,
                    reach_key,
                    has_delta,
                    flat_cylinder_width,
                    &mut store,
                    &mut memo,
                );
                if !reach.is_empty() {
                    out.push((cand.uid, reach));
                }
            }
        });
        if out.is_empty() {
            (empty_attack_envelopes(), false)
        } else {
            (std::sync::Arc::new(out), false)
        }
    }

    /// Whether this board's distances bound an enemy's reach, so that
    /// [`Self::enemy_attack_envelopes_for_disk`] can leave the distant ones out.
    pub(super) fn measures_reach(g: &Game) -> bool {
        ReachRuler::of(g).is_some()
    }

    /// Exact hostile attack envelopes for every hostile unit whose reach can
    /// intersect `disk(center, disk_radius)`, without computing floods for
    /// distant enemies. Falls back to [`Self::enemy_attack_envelopes`] on a
    /// board [`ReachRuler`] does not measure, on a live host's, or when
    /// `envelope_cache_across_own_moves` is set.
    pub(super) fn enemy_attack_envelopes_for_disk(
        &self,
        g: &Game,
        pid: usize,
        center: Pos,
        disk_radius: i32,
    ) -> std::sync::Arc<AttackEnvelopes> {
        if self.envelope_cache_across_own_moves {
            return self.enemy_attack_envelopes(g, pid);
        }
        if disk_radius <= 0 {
            return self.enemy_attack_envelopes_for_tile(g, pid, center);
        }
        if Self::envelope_war_mask(g, pid) == Some(0) {
            return empty_attack_envelopes();
        }
        let mut candidates =
            HOSTILE_DISK_CANDIDATES_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        let result = Self::hostile_disk_candidates(g, pid, center, disk_radius, &mut candidates);
        let out = match result {
            None => self.enemy_attack_envelopes(g, pid),
            Some(_) if candidates.is_empty() => empty_attack_envelopes(),
            Some(any_stealth) => {
                self.enemy_attack_envelopes_for_disk_candidates(g, pid, &candidates, any_stealth)
                    .0
            }
        };
        candidates.clear();
        HOSTILE_DISK_CANDIDATES_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if candidates.capacity() > slot.capacity() {
                *slot = candidates;
            }
        });
        if Self::envelope_audit_enabled() && result.is_some() {
            let full = self.enemy_attack_envelopes(g, pid);
            for (uid, reach) in full.iter() {
                if reach.iter().any(|&pos| g.wdist(center, pos) <= disk_radius) {
                    let local = out.iter().find(|(id, _)| id == uid).map(|(_, r)| r);
                    if local.is_none_or(|r| **r != **reach) {
                        if let Some(unit) = g.units.get(uid) {
                            let empty = EnvelopeReach::from_tiles(Vec::new());
                            let reported = local.map_or(&empty, |r| r.as_ref());
                            Self::report_stale_envelope(g, unit, reported, reach);
                        }
                    }
                }
            }
        }
        out
    }

    #[inline]
    fn enemy_can_possibly_attack_tile(
        g: &Game,
        unit: &crate::game::Unit,
        f: u8,
        table: &EnvelopeUnitFlags,
        board_min_road: f64,
        target_pos: Pos,
        ruler: ReachRuler,
    ) -> bool {
        let Some((origin, bound)) = Self::enemy_tile_reach_bound(g, unit, f, table, board_min_road)
        else {
            return false;
        };
        if (f & ENV_U_AIR) != 0 && origin == target_pos {
            return false;
        }
        bound == i32::MAX || ruler.within(g, origin, target_pos, bound)
    }

    /// Exact hostile attack envelopes covering `target_pos` (in ascending unit
    /// ID order), without computing floods for hostile units on distant fronts
    /// that cannot mathematically reach `target_pos` next turn.
    ///
    /// Used by single-tile checks (`retreat_step`'s initial threat/lethality
    /// probe and `one_shot_killing_blow`). Every entry resolved on a cache miss
    /// is still stored in `enemy_envelope_cache` under the exact same board
    /// delta induction, so subsequent nearby or full-table queries reuse it.
    pub(super) fn enemy_attack_envelopes_for_tile(
        &self,
        g: &Game,
        pid: usize,
        target_pos: Pos,
    ) -> std::sync::Arc<AttackEnvelopes> {
        if self.envelope_cache_across_own_moves {
            return self.enemy_attack_envelopes(g, pid);
        }
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let Some(ruler) = ReachRuler::of(g) else {
            return self.enemy_attack_envelopes(g, pid);
        };
        if g.map.get(target_pos).is_none() {
            return empty_attack_envelopes();
        }
        let war_mask = Self::envelope_war_mask(g, pid);
        if war_mask == Some(0) {
            return empty_attack_envelopes();
        }
        // Fast path: if the full-table outer cache already holds a snapshot for
        // `(g.turn, pid)` and its board fingerprint matches, return it in O(1)
        // without scanning every hostile unit on the map or calling `unit_max_moves`.
        let mut precomputed_fp: Option<(u64, u64, u64, u64)> = None;
        {
            let slot = self
                .attack_envelope_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(cache) = slot.as_ref() {
                if cache.key.0 == g.turn && cache.key.1 == pid {
                    let belligerence = Self::envelope_belligerence_fingerprint(g);
                    let city_fp = Self::envelope_city_fingerprint(g);
                    let units_fold = g.units_fold_kept(None, || Self::envelope_units_fold(g, None));
                    let full_fingerprint =
                        Self::attack_envelope_fingerprint_with_units_fold_and_city(
                            g,
                            belligerence,
                            city_fp,
                            units_fold,
                        );
                    if cache.key.2 == full_fingerprint {
                        if Self::envelope_audit_enabled() {
                            for (uid, reach) in cache.envelopes.iter() {
                                let fresh = EnvelopeReach::from_tiles(g.attack_reach(*uid));
                                if fresh != **reach {
                                    if let Some(unit) = g.units.get(uid) {
                                        Self::report_stale_envelope(g, unit, reach, &fresh);
                                    }
                                }
                            }
                        }
                        return std::sync::Arc::clone(&cache.envelopes);
                    }
                    precomputed_fp = Some((belligerence, city_fp, units_fold, full_fingerprint));
                }
            }
        }
        // The hostile-bounds path takes the mask only when no host unit facts
        // are on the board (the live host always carries them); every other
        // board scans the units below and needs the war memo, so build it
        // under the same condition. Keyed on `war_mask` alone, a live game at
        // war unwrapped `None` and killed the decider on every board.
        let bounds_mask = war_mask.filter(|_| g.host_unit_facts.is_empty());
        let mut war = bounds_mask
            .is_none()
            .then(|| crate::ai::WarMemo::new(g, pid));
        let mut candidates: Vec<(u32, u8)> =
            HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        candidates.clear();
        let mut any_stealth_enemy = false;
        let supported = with_envelope_unit_flags(&g.rules, |table| {
            if !table.strictly_positive_moves_and_costs
                || table.min_non_road_step_cost <= 0.0
                || table.min_road_step_cost <= 0.0
            {
                return false;
            }
            let board_min_road = board_min_road_step_cost(g, table);
            let uflags = table.flags.as_slice();
            if let Some(mask) = bounds_mask {
                any_stealth_enemy =
                    with_hostile_bounds_entry(g, pid, mask, table, board_min_road, |entry| {
                        ruler.any_reaching(g, &entry.units, target_pos, 0, |e| {
                            if (e.flags & ENV_U_AIR) == 0 || e.origin != target_pos {
                                candidates.push((e.uid, e.flags));
                            }
                            false
                        });
                        entry.any_stealth_enemy
                    });
            } else {
                for unit in g.units.values() {
                    if unit.owner == pid || !war.as_mut().unwrap().at_war_with(unit.owner) {
                        continue;
                    }
                    let f = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                    if (f & ENV_U_COMBAT) == 0 {
                        continue;
                    }
                    if !any_stealth_enemy && table.is_stealthy_with_flags(f, unit) {
                        any_stealth_enemy = true;
                    }
                    if Self::enemy_can_possibly_attack_tile(
                        g,
                        unit,
                        f,
                        table,
                        board_min_road,
                        target_pos,
                        ruler,
                    ) {
                        candidates.push((unit.id, f));
                    }
                }
            }
            true
        });
        if !supported {
            candidates.clear();
            HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if candidates.capacity() > slot.capacity() {
                    *slot = candidates;
                }
            });
            return self.enemy_attack_envelopes(g, pid);
        }
        if candidates.is_empty() {
            HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if candidates.capacity() > slot.capacity() {
                    *slot = candidates;
                }
            });
            if Self::envelope_audit_enabled() {
                let full = self.enemy_attack_envelopes(g, pid);
                for (uid, reach) in full.iter() {
                    if reach.contains(&target_pos) {
                        if let Some(unit) = g.units.get(uid) {
                            Self::report_stale_envelope(
                                g,
                                unit,
                                &EnvelopeReach::from_tiles(Vec::new()),
                                reach,
                            );
                        }
                    }
                }
            }
            return empty_attack_envelopes();
        }

        let (belligerence, city_fp, units_fold, full_fingerprint) =
            precomputed_fp.unwrap_or_else(|| {
                let belligerence = Self::envelope_belligerence_fingerprint(g);
                let city_fp = Self::envelope_city_fingerprint(g);
                let units_fold = g.units_fold_kept(None, || Self::envelope_units_fold(g, None));
                let full_fingerprint = Self::attack_envelope_fingerprint_with_units_fold_and_city(
                    g,
                    belligerence,
                    city_fp,
                    units_fold,
                );
                (belligerence, city_fp, units_fold, full_fingerprint)
            });
        let key = (g.turn, pid, full_fingerprint);
        let reach_key = (g.turn, full_fingerprint);

        let mut slot = self
            .attack_envelope_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut prior_envelopes: Option<std::sync::Arc<AttackEnvelopes>> = None;
        if let Some(cache) = slot.as_ref() {
            if cache.key == key {
                if Self::envelope_audit_enabled() {
                    for (uid, reach) in cache.envelopes.iter() {
                        let fresh = EnvelopeReach::from_tiles(g.attack_reach(*uid));
                        if fresh != **reach {
                            if let Some(unit) = g.units.get(uid) {
                                Self::report_stale_envelope(g, unit, reach, &fresh);
                            }
                        }
                    }
                }
                return std::sync::Arc::clone(&cache.envelopes);
            }
            if cache.key.0 == g.turn && cache.key.1 == pid {
                prior_envelopes = Some(std::sync::Arc::clone(&cache.envelopes));
            }
        }
        // Clear any stale outer table while holding the outer lock before
        // advancing `envelope_board` and `enemy_envelope_cache` so a later full
        // query never pairs an older `prior_envelopes` with the advanced board.
        *slot = None;

        let mut store = self
            .enemy_envelope_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (
            EnvelopeChange {
                touched: mut delta,
                written,
                removed,
            },
            reuse_ok,
        ) = self.envelope_board_change_with_belligerence(
            g,
            Some(pid),
            belligerence,
            city_fp,
            Some(units_fold),
        );
        if let Some(touched) = delta.as_mut() {
            if touched.len() == 2 && touched[0] == touched[1] {
                touched.pop();
            } else if touched.len() > 2 {
                touched.sort_unstable();
                touched.dedup();
            }
        }
        let store_len_before = store.len();
        Self::retain_valid_envelopes(
            g,
            &mut store,
            delta.as_deref(),
            &written,
            removed,
            flat_cylinder_width,
        );
        if reuse_ok
            && !removed
            && store.len() == store_len_before
            && !any_stealth_enemy
            && !Self::envelope_audit_enabled()
            && g.host_observed.is_empty()
        {
            if let Some(prior_out) = prior_envelopes {
                *slot = Some(std::sync::Arc::new(AttackEnvelopeCache {
                    key,
                    envelopes: std::sync::Arc::clone(&prior_out),
                }));
                drop(store);
                drop(slot);
                return prior_out;
            }
        }

        let mut out = AttackEnvelopes::new();
        let mut memo = None;
        let has_delta = delta.is_some();
        with_envelope_unit_flags(&g.rules, |table| {
            for &(uid, f) in &candidates {
                let Some(unit) = g.units.get(&uid) else {
                    continue;
                };
                if table.is_stealthy_with_flags(f, unit) && !g.unit_detected_by(unit, pid) {
                    continue;
                }
                let reach = Self::resolve_enemy_envelope(
                    g,
                    unit,
                    f,
                    reach_key,
                    has_delta,
                    flat_cylinder_width,
                    &mut store,
                    &mut memo,
                );
                if reach.contains(&target_pos) {
                    out.push((uid, reach));
                }
            }
        });
        candidates.clear();
        HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if candidates.capacity() > scratch.capacity() {
                *scratch = candidates;
            }
        });
        drop(store);
        drop(slot);
        if Self::envelope_audit_enabled() {
            let full = self.enemy_attack_envelopes(g, pid);
            let mut full_hits: Vec<u32> = full
                .iter()
                .filter(|(_, reach)| reach.contains(&target_pos))
                .map(|(uid, _)| *uid)
                .collect();
            let mut local_hits: Vec<u32> = out.iter().map(|(uid, _)| *uid).collect();
            full_hits.sort_unstable();
            local_hits.sort_unstable();
            if full_hits != local_hits {
                for uid in full_hits {
                    if !local_hits.contains(&uid) {
                        if let Some(unit) = g.units.get(&uid) {
                            let fresh = EnvelopeReach::from_tiles(g.attack_reach(uid));
                            Self::report_stale_envelope(
                                g,
                                unit,
                                &EnvelopeReach::from_tiles(Vec::new()),
                                &fresh,
                            );
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            empty_attack_envelopes()
        } else {
            std::sync::Arc::new(out)
        }
    }

    /// Read-only speculative-clone counterpart to
    /// [`Self::enemy_attack_envelopes_for_tile`]: reuses unaffected live
    /// entries from `enemy_envelope_cache` via the exact delta from
    /// `envelope_board` without wiping `attack_envelope_cache`, advancing
    /// `envelope_board` onto a disposable clone, or evicting live entries.
    pub(super) fn enemy_attack_envelopes_for_tile_speculative(
        &self,
        g: &Game,
        pid: usize,
        target_pos: Pos,
    ) -> std::sync::Arc<AttackEnvelopes> {
        if self.envelope_cache_across_own_moves {
            return self.enemy_attack_envelopes(g, pid);
        }
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let Some(ruler) = ReachRuler::of(g) else {
            return self.enemy_attack_envelopes(g, pid);
        };
        if g.map.get(target_pos).is_none() {
            return empty_attack_envelopes();
        }
        let war_mask = Self::envelope_war_mask(g, pid);
        if war_mask == Some(0) {
            return empty_attack_envelopes();
        }
        let bounds_mask = war_mask.filter(|_| g.host_unit_facts.is_empty());
        let mut war = bounds_mask
            .is_none()
            .then(|| crate::ai::WarMemo::new(g, pid));
        let mut candidates: Vec<(u32, u8)> =
            HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        candidates.clear();
        let supported = with_envelope_unit_flags(&g.rules, |table| {
            if !table.strictly_positive_moves_and_costs
                || table.min_non_road_step_cost <= 0.0
                || table.min_road_step_cost <= 0.0
            {
                return false;
            }
            let board_min_road = board_min_road_step_cost(g, table);
            let uflags = table.flags.as_slice();
            if let Some(mask) = bounds_mask {
                with_hostile_bounds_entry(g, pid, mask, table, board_min_road, |entry| {
                    ruler.any_reaching(g, &entry.units, target_pos, 0, |e| {
                        if (e.flags & ENV_U_AIR) == 0 || e.origin != target_pos {
                            candidates.push((e.uid, e.flags));
                        }
                        false
                    });
                });
            } else {
                for unit in g.units.values() {
                    if unit.owner == pid || !war.as_mut().unwrap().at_war_with(unit.owner) {
                        continue;
                    }
                    let f = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                    if (f & ENV_U_COMBAT) == 0 {
                        continue;
                    }
                    if Self::enemy_can_possibly_attack_tile(
                        g,
                        unit,
                        f,
                        table,
                        board_min_road,
                        target_pos,
                        ruler,
                    ) {
                        candidates.push((unit.id, f));
                    }
                }
            }
            true
        });
        if !supported {
            candidates.clear();
            HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if candidates.capacity() > slot.capacity() {
                    *slot = candidates;
                }
            });
            return self.enemy_attack_envelopes(g, pid);
        }
        if candidates.is_empty() {
            HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if candidates.capacity() > slot.capacity() {
                    *slot = candidates;
                }
            });
            return empty_attack_envelopes();
        }
        let belligerence = Self::envelope_belligerence_fingerprint(g);
        let city_fp = Self::envelope_city_fingerprint(g);
        let EnvelopeChange {
            touched: delta,
            written,
            removed,
        } = self.peek_envelope_board_change(g, Some(pid), belligerence, city_fp);
        let touched_pair = delta.as_deref().and_then(|d| match d {
            [t0] => Some((*t0, *t0, true)),
            [t0, t1] => Some((*t0, *t1, false)),
            _ => None,
        });
        // Resolve cache hits under the store lock while preserving exact
        // `candidates` order (and therefore exact f64 damage sum order), then
        // drop the lock before computing any missed enemy reaches locally.
        let mut resolved: Vec<(u32, Option<std::sync::Arc<EnvelopeReach>>)> =
            Vec::with_capacity(candidates.len());
        let mut any_miss = false;
        with_envelope_unit_flags(&g.rules, |table| {
            let store = self
                .enemy_envelope_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let has_delta = delta.is_some();
            for &(uid, f) in &candidates {
                let Some(unit) = g.units.get(&uid) else {
                    continue;
                };
                if table.is_stealthy_with_flags(f, unit) && !g.unit_detected_by(unit, pid) {
                    continue;
                }
                let hit = if has_delta {
                    let air = ((f & ENV_U_AIR) != 0).then(|| {
                        (
                            unit.kind.id(),
                            g.air_operation_origin(unit.id),
                            g.unit_attack_range(unit.id),
                        )
                    });
                    store
                        .get(&uid)
                        .filter(|entry| {
                            entry.air == air
                                && Self::envelope_entry_valid(
                                    g,
                                    &uid,
                                    entry,
                                    delta.as_deref(),
                                    touched_pair,
                                    &written,
                                    removed,
                                    flat_cylinder_width,
                                )
                        })
                        .map(|entry| std::sync::Arc::clone(&entry.reach))
                } else {
                    None
                };
                if hit.is_none() {
                    any_miss = true;
                }
                resolved.push((uid, hit));
            }
        });
        candidates.clear();
        HOSTILE_ENVELOPE_UNITS_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if candidates.capacity() > scratch.capacity() {
                *scratch = candidates;
            }
        });
        let mut out = AttackEnvelopes::new();
        let _memo = any_miss.then(|| g.query_memo());
        for (uid, cached) in resolved {
            let reach = match cached {
                Some(reach) => {
                    if Self::envelope_audit_enabled() {
                        let fresh = EnvelopeReach::from_tiles(g.attack_reach(uid));
                        if fresh != *reach {
                            if let Some(unit) = g.units.get(&uid) {
                                Self::report_stale_envelope(g, unit, &reach, &fresh);
                            }
                        }
                    }
                    reach
                }
                None => std::sync::Arc::new(EnvelopeReach::from_tiles(g.attack_reach(uid))),
            };
            if reach.contains(&target_pos) {
                out.push((uid, reach));
            }
        }
        if out.is_empty() {
            empty_attack_envelopes()
        } else {
            std::sync::Arc::new(out)
        }
    }

    /// Read-only speculative lookup of cached live attack reaches for a list
    /// of hostile unit IDs on a disposable speculative clone `g`. Returns one
    /// `Option<Arc<EnvelopeReach>>` per hostile ID without mutating
    /// `attack_envelope_cache`, `envelope_board`, or `enemy_envelope_cache`.
    pub(crate) fn peek_speculative_hostile_envelopes(
        &self,
        g: &Game,
        pid: usize,
        hostile_ids: &[u32],
    ) -> Vec<Option<std::sync::Arc<EnvelopeReach>>> {
        if hostile_ids.is_empty() || self.envelope_cache_across_own_moves {
            return vec![None; hostile_ids.len()];
        }
        let belligerence = Self::envelope_belligerence_fingerprint(g);
        let city_fp = Self::envelope_city_fingerprint(g);
        let EnvelopeChange {
            touched: delta,
            written,
            removed,
        } = self.peek_envelope_board_change(g, Some(pid), belligerence, city_fp);
        if delta.is_none() {
            return vec![None; hostile_ids.len()];
        }
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let touched_pair = delta.as_deref().and_then(|d| match d {
            [t0] => Some((*t0, *t0, true)),
            [t0, t1] => Some((*t0, *t1, false)),
            _ => None,
        });
        let mut resolved = Vec::with_capacity(hostile_ids.len());
        with_envelope_unit_flags(&g.rules, |table| {
            let uflags = table.flags.as_slice();
            let store = self
                .enemy_envelope_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for &uid in hostile_ids {
                let hit = g.units.get(&uid).and_then(|unit| {
                    let f = uflags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                    let air = ((f & ENV_U_AIR) != 0).then(|| {
                        (
                            unit.kind.id(),
                            g.air_operation_origin(unit.id),
                            g.unit_attack_range(unit.id),
                        )
                    });
                    store
                        .get(&uid)
                        .filter(|entry| {
                            entry.air == air
                                && Self::envelope_entry_valid(
                                    g,
                                    &uid,
                                    entry,
                                    delta.as_deref(),
                                    touched_pair,
                                    &written,
                                    removed,
                                    flat_cylinder_width,
                                )
                        })
                        .map(|entry| std::sync::Arc::clone(&entry.reach))
                });
                resolved.push(hit);
            }
        });
        if Self::envelope_audit_enabled() {
            for (&uid, cached) in hostile_ids.iter().zip(resolved.iter()) {
                if let Some(reach) = cached {
                    let fresh = EnvelopeReach::from_tiles(g.attack_reach(uid));
                    if fresh != **reach {
                        if let Some(unit) = g.units.get(&uid) {
                            Self::report_stale_envelope(g, unit, reach, &fresh);
                        }
                    }
                }
            }
        }
        resolved
    }
}

#[cfg(test)]
mod air_reach_tests;
#[cfg(test)]
mod exactness_tests;
#[cfg(test)]
mod own_inert_units_tests;
#[cfg(test)]
mod roster_tests;
#[cfg(test)]
mod seen_tests;
