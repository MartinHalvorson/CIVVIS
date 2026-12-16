//! Evaluate a next-turn strike only when a candidate could need it.

use super::*;
use crate::ai::IncomingDamage;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Weak;

const PROJ_U_COMBAT: u8 = 1;
const PROJ_U_RAIDER: u8 = 2;
const PROJ_U_AIR: u8 = 4;
const PROJ_U_MELEE: u8 = 8;
const PROJ_U_RANGED: u8 = 16;
const PROJ_U_SIEGE: u8 = 32;
const PROJ_U_SEA: u8 = 64;

struct ProjectionUnitFlags {
    rules: Weak<crate::rules::Rules>,
    flags: Vec<u8>,
    promo_camouflage: Vec<bool>,
    strictly_positive_moves_and_costs: bool,
    min_non_road_step_cost: f64,
    min_road_step_cost: f64,
}

impl ProjectionUnitFlags {
    fn for_rules(rules: &Arc<crate::rules::Rules>) -> Self {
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
        for (name, spec) in &rules.units {
            let mut f = 0u8;
            let is_melee = spec.is_melee_capable();
            let has_ranged = spec.has_ranged_attack();
            if spec.class == "military" && (is_melee || has_ranged) {
                f |= PROJ_U_COMBAT;
            }
            if spec.promotion_class == "naval_raider" {
                f |= PROJ_U_RAIDER;
            }
            if is_melee {
                f |= PROJ_U_MELEE;
            }
            if has_ranged {
                f |= PROJ_U_RANGED;
            }
            if spec.siege {
                f |= PROJ_U_SIEGE;
            }
            match spec.domain.as_deref() {
                Some("air") => f |= PROJ_U_AIR,
                Some("sea") => f |= PROJ_U_SEA,
                _ => {}
            }
            flags[name.id() as usize] = f;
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
            rules: Arc::downgrade(rules),
            flags,
            promo_camouflage,
            strictly_positive_moves_and_costs,
            min_non_road_step_cost,
            min_road_step_cost,
        }
    }

    #[inline]
    fn matches(&self, rules: &Arc<crate::rules::Rules>) -> bool {
        self.rules.strong_count() > 0 && std::ptr::eq(self.rules.as_ptr(), Arc::as_ptr(rules))
    }

    #[inline]
    fn is_stealthy(&self, flags: u8, unit: &crate::game::Unit) -> bool {
        (flags & PROJ_U_RAIDER) != 0
            || (!unit.promotions.is_empty()
                && unit.promotions.iter().any(|p| {
                    self.promo_camouflage
                        .get(p.id() as usize)
                        .copied()
                        .unwrap_or(false)
                }))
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

thread_local! {
    static PROJECTION_UNIT_FLAGS: RefCell<[Option<ProjectionUnitFlags>; 2]> =
        const { RefCell::new([None, None]) };
    static PROJ_BOARD_MIN_ROAD_COST: RefCell<[Option<BoardMinRoadCostEntry>; 4]> =
        const { RefCell::new([None, None, None, None]) };
    static PROJ_HOSTILE_UNITS_SCRATCH: RefCell<Vec<(u32, u8)>> =
        const { RefCell::new(Vec::new()) };
    static PROJ_DISK_CANDS_SCRATCH: RefCell<Vec<crate::ai::attack_envelopes::HostileDiskCandidate>> =
        const { RefCell::new(Vec::new()) };
}

#[inline]
fn board_min_road_step_cost(g: &Game, table: &ProjectionUnitFlags) -> f64 {
    let raw = PROJ_BOARD_MIN_ROAD_COST.with(|cell| {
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
        // Incremental reconciliation via TileGrid's single-tile write log
        // avoids rescanning all ~3,400 map tiles after every routine tile
        // write (border expansion, farm, mine, visibility patch).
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
            if writes.len() > 64 {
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
    raw.min(table.min_non_road_step_cost)
        .max(table.min_road_step_cost)
}

#[inline]
fn with_projection_unit_flags<R>(
    rules: &Arc<crate::rules::Rules>,
    f: impl FnOnce(&ProjectionUnitFlags) -> R,
) -> R {
    if Arc::strong_count(rules) <= 1 {
        let fresh = ProjectionUnitFlags::for_rules(rules);
        return f(&fresh);
    }
    PROJECTION_UNIT_FLAGS.with(|cell| {
        let mut slots = cell.borrow_mut();
        if slots[0].as_ref().is_some_and(|t| t.matches(rules)) {
            return f(slots[0].as_ref().unwrap());
        }
        if slots[1].as_ref().is_some_and(|t| t.matches(rules)) {
            slots.swap(0, 1);
            return f(slots[0].as_ref().unwrap());
        }
        let built = ProjectionUnitFlags::for_rules(rules);
        slots[1] = slots[0].take();
        slots[0] = Some(built);
        f(slots[0].as_ref().unwrap())
    })
}

// The thread-local table and each open frame share these projections. A
// retained raw Arc is both the first answer and the invalidation key.
struct Projection {
    id: u32,
    raw: Option<Arc<EnvelopeReach>>,
    bounds: Option<(Pos, i32)>,
    combined: OnceCell<Arc<EnvelopeReach>>,
}

impl Projection {
    fn complete(&self, g: &Game, pid: usize) -> &EnvelopeReach {
        self.combined.get_or_init(|| {
            EnvelopeReach::including_strikes(
                self.raw.as_ref(),
                crate::ai::advanced::movement_strike_reach(g, pid, self.id),
            )
        })
    }

    #[cfg(test)]
    fn covers(&self, g: &Game, pid: usize, pos: Pos) -> bool {
        self.covers_with_width(g, pid, pos, None)
    }

    fn covers_with_width(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        flat_cylinder_width: Option<i32>,
    ) -> bool {
        if let Some(reach) = self.combined.get() {
            return reach.contains(&pos);
        }
        // The raw flood can pass through units. A fresh-turn approach
        // cannot travel farther. Even a stop in enemy control that leaves
        // movement to attack is in that flood. The sight disk also includes
        // the attack range from its farthest tile. See envelope_board_change.
        if let Some((origin, radius)) = self.bounds {
            if radius < 0 {
                return false;
            }
            if radius < i32::MAX {
                let out_of_range = if let Some(width) = flat_cylinder_width {
                    (pos.1 - origin.1).abs() > radius
                        || crate::hex::wdistance(origin, pos, width) > radius
                } else {
                    g.wdist_capped(origin, pos, radius) > radius
                };
                if out_of_range {
                    return false;
                }
            }
        }
        if self.raw.as_ref().is_some_and(|reach| reach.contains(&pos)) {
            return true;
        }
        self.complete(g, pid).contains(&pos)
    }
}

#[derive(Clone)]
pub(super) struct Projections(Rc<Vec<Rc<Projection>>>);

impl Projections {
    pub(super) fn retain(&mut self, visible: impl Fn(u32) -> bool) {
        Rc::make_mut(&mut self.0).retain(|row| visible(row.id));
    }

    pub(super) fn includes(&self, id: u32) -> bool {
        self.0.iter().any(|row| row.id == id)
    }

    pub(super) fn attackers<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        pos: Pos,
    ) -> impl Iterator<Item = u32> + 'a {
        let flat_cylinder_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        self.0.iter().filter_map(move |row| {
            row.covers_with_width(g, pid, pos, flat_cylinder_width)
                .then_some(row.id)
        })
    }

    pub(super) fn damage(&self, g: &Game, pid: usize, uid: u32, pos: Pos) -> IncomingDamage {
        BasicAi::incoming_damage_from(g, pid, uid, pos, self.attackers(g, pid, pos))
    }

    #[cfg(test)]
    pub(super) fn contents(&self, g: &Game, pid: usize) -> Vec<(u32, Vec<Pos>)> {
        self.0
            .iter()
            .map(|row| (row.id, row.complete(g, pid).iter().copied().collect()))
            .collect()
    }
}

#[derive(Default)]
pub(super) struct MovementReachCache {
    table: Option<(Arc<AttackEnvelopes>, Projections)>,
    // A locked enemy has no raw row, but can move next turn. Moving one
    // of our blockers can change its projected strikes without changing
    // the shared raw table. Only these tables need the board fingerprint.
    locked_board: Option<u64>,
    enemies: crate::fast_map::FastMap<(usize, u32), Rc<Projection>>,
}

impl MovementReachCache {
    pub(super) fn project(&mut self, ai: &BasicAi, g: &Game, pid: usize) -> Projections {
        let source = ai.enemy_attack_envelopes(g, pid);
        let stamp = OnceCell::new();
        let board = || *stamp.get_or_init(|| BasicAi::attack_envelope_fingerprint(g, None));
        if let Some((old, table)) = self.table.as_ref() {
            if Arc::ptr_eq(old, &source) && self.locked_board.is_none_or(|prior| prior == board()) {
                if ai.envelope_cache_across_own_moves {
                    for row in table.0.iter() {
                        row.complete(g, pid);
                    }
                }
                return table.clone();
            }
        }
        let war_mask = g.war_mask_cached(pid);
        if war_mask == Some(0) {
            let table = Projections(Rc::new(Vec::new()));
            self.locked_board = None;
            self.table = Some((source, table.clone()));
            return table;
        }
        if self.enemies.len() > 1024 {
            self.enemies.clear();
        }
        let _memo = g.query_memo();
        let store = ai
            .enemy_envelope_cache
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let mut war = war_mask.is_none().then(|| crate::ai::WarMemo::new(g, pid));
        let mut rows = Vec::with_capacity(source.len());
        // Both rosters are in unit id order. A locked unit can have no raw
        // reach but still attack on a fresh turn, so walk the whole roster.
        let mut raw = source.iter().peekable();
        with_projection_unit_flags(&g.rules, |uflags| {
            let flags = uflags.flags.as_slice();
            let mut push_hostile = |id: u32, unit: &crate::game::Unit, f: u8| {
                while raw.peek().is_some_and(|(other, _)| *other < id) {
                    raw.next();
                }
                let reach = raw
                    .next_if(|(other, _)| *other == id)
                    .map(|(_, reach)| reach);
                if let Some(reach) = reach {
                    if let Some(hit) = self.enemies.get(&(pid, id)) {
                        if hit.raw.as_ref().is_some_and(|old| Arc::ptr_eq(old, reach)) {
                            if ai.envelope_cache_across_own_moves {
                                hit.complete(g, pid);
                            }
                            rows.push(Rc::clone(hit));
                            return;
                        }
                    }
                }
                let is_air = (f & PROJ_U_AIR) != 0;
                if is_air {
                    if let Some(reach) = reach {
                        // Air units' strike reach equals `attack_reach(id)`
                        // verbatim (`battle_planner::strike_reach_reading`).
                        let bounds = store
                            .get(&id)
                            .filter(|entry| Arc::ptr_eq(&entry.reach, reach))
                            .and_then(|entry| entry.air)
                            .map(|(_, origin, range)| (origin, range));
                        let combined = OnceCell::new();
                        let _ = combined.set(Arc::clone(reach));
                        let row = Rc::new(Projection {
                            id,
                            raw: Some(Arc::clone(reach)),
                            bounds,
                            combined,
                        });
                        self.enemies.insert((pid, id), Rc::clone(&row));
                        rows.push(row);
                        return;
                    }
                }
                let bounds = if let Some(reach) = reach {
                    store
                        .get(&id)
                        .filter(|entry| Arc::ptr_eq(&entry.reach, reach))
                        .and_then(|entry| entry.sight)
                } else if !ai.envelope_cache_across_own_moves {
                    BasicAi::single_unit_reach_bound(g, unit)
                } else {
                    None
                };
                let row = Rc::new(Projection {
                    id,
                    raw: reach.cloned(),
                    bounds,
                    combined: OnceCell::new(),
                });
                // Preserve the original read time when the evaluator deliberately
                // shares a snapshot across moves, or there is no trusted bound.
                if ai.envelope_cache_across_own_moves || bounds.is_none() {
                    row.complete(g, pid);
                }
                if reach.is_some() {
                    self.enemies.insert((pid, id), Rc::clone(&row));
                }
                rows.push(row);
            };
            if let Some(mask) = war_mask {
                if mask.is_power_of_two() {
                    let owner = mask.trailing_zeros() as usize;
                    g.units.with_owner_ids(owner, |uids| {
                        for &uid in uids {
                            let Some(unit) = g.units.get(&uid) else {
                                continue;
                            };
                            let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                            if (f & PROJ_U_COMBAT) == 0 {
                                continue;
                            }
                            if uflags.is_stealthy(f, unit) && !g.unit_detected_by(unit, pid) {
                                continue;
                            }
                            push_hostile(uid, unit, f);
                        }
                    });
                } else {
                    let mut hostile = PROJ_HOSTILE_UNITS_SCRATCH
                        .with(|cell| std::mem::take(&mut *cell.borrow_mut()));
                    hostile.clear();
                    let mut m = mask;
                    while m != 0 {
                        let owner = m.trailing_zeros() as usize;
                        m &= m - 1;
                        g.units.with_owner_ids(owner, |uids| {
                            for &uid in uids {
                                let Some(unit) = g.units.get(&uid) else {
                                    continue;
                                };
                                let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                                if (f & PROJ_U_COMBAT) != 0 {
                                    hostile.push((uid, f));
                                }
                            }
                        });
                    }
                    hostile.sort_unstable();
                    for &(uid, f) in &hostile {
                        let Some(unit) = g.units.get(&uid) else {
                            continue;
                        };
                        if uflags.is_stealthy(f, unit) && !g.unit_detected_by(unit, pid) {
                            continue;
                        }
                        push_hostile(uid, unit, f);
                    }
                    hostile.clear();
                    PROJ_HOSTILE_UNITS_SCRATCH.with(|cell| {
                        let mut slot = cell.borrow_mut();
                        if hostile.capacity() > slot.capacity() {
                            *slot = hostile;
                        }
                    });
                }
            } else {
                for unit in g.units.values() {
                    if unit.owner == pid || !war.as_mut().unwrap().at_war_with(unit.owner) {
                        continue;
                    }
                    let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                    if (f & PROJ_U_COMBAT) == 0 {
                        continue;
                    }
                    if uflags.is_stealthy(f, unit) && !g.unit_detected_by(unit, pid) {
                        continue;
                    }
                    push_hostile(unit.id, unit, f);
                }
            }
        });
        // Every nonempty raw row has a projection. Any extra rows are
        // fresh-turn only. Keep deliberate snapshot sharing unchanged.
        self.locked_board =
            (!ai.envelope_cache_across_own_moves && rows.len() > source.len()).then(board);
        let table = Projections(Rc::new(rows));
        self.table = Some((source, table.clone()));
        table
    }

    /// Disk-scoped counterpart to [`Self::project`]: only resolves hostile
    /// combatants whose upper-bound reach intersects `disk(center, disk_radius)`,
    /// plus lightweight membership entries for any detected hostile combatant
    /// standing on `target` (so `MovementRiskFrame::attack_reward` keeps exact
    /// `includes(enemy.id)` behavior).
    pub(super) fn project_for_disk(
        &mut self,
        ai: &BasicAi,
        g: &Game,
        pid: usize,
        center: Pos,
        disk_radius: i32,
        target: Pos,
    ) -> Projections {
        let war_mask = g.war_mask_cached(pid);
        if war_mask == Some(0) {
            return Projections(Rc::new(Vec::new()));
        }
        let mut cands =
            PROJ_DISK_CANDS_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        let Some(any_stealth) =
            BasicAi::hostile_disk_candidates(g, pid, center, disk_radius, &mut cands)
        else {
            cands.clear();
            PROJ_DISK_CANDS_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if cands.capacity() > slot.capacity() {
                    *slot = cands;
                }
            });
            return self.project(ai, g, pid);
        };
        let append_target_only = |rows: &mut Vec<Rc<Projection>>, uflags: &ProjectionUnitFlags| {
            let flags = uflags.flags.as_slice();
            for &id in g.unit_ids_at(target) {
                if rows.iter().any(|r| r.id == id) {
                    continue;
                }
                let Some(unit) = g.units.get(&id) else {
                    continue;
                };
                if unit.owner == pid || !g.is_at_war(pid, unit.owner) {
                    continue;
                }
                let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                if (f & PROJ_U_COMBAT) == 0 {
                    continue;
                }
                if uflags.is_stealthy(f, unit) && !g.unit_detected_by(unit, pid) {
                    continue;
                }
                // `radius = -1` rejects every `covers_with_width` tile without
                // flooding while preserving `includes(id)` and `retain(...)`.
                rows.push(Rc::new(Projection {
                    id,
                    raw: None,
                    bounds: Some((unit.pos, -1)),
                    combined: OnceCell::new(),
                }));
            }
        };
        if cands.is_empty() {
            PROJ_DISK_CANDS_SCRATCH.with(|cell| {
                let mut slot = cell.borrow_mut();
                if cands.capacity() > slot.capacity() {
                    *slot = cands;
                }
            });
            let mut rows = Vec::new();
            if !g.unit_ids_at(target).is_empty() {
                with_projection_unit_flags(&g.rules, |uflags| {
                    append_target_only(&mut rows, uflags);
                });
            }
            return Projections(Rc::new(rows));
        }

        let (source, is_full_table) =
            ai.enemy_attack_envelopes_for_disk_candidates(g, pid, &cands, any_stealth);
        if is_full_table {
            if let Some((old, table)) = self.table.as_ref() {
                if Arc::ptr_eq(old, &source)
                    && self
                        .locked_board
                        .is_none_or(|prior| prior == BasicAi::attack_envelope_fingerprint(g, None))
                {
                    cands.clear();
                    PROJ_DISK_CANDS_SCRATCH.with(|cell| {
                        let mut slot = cell.borrow_mut();
                        if cands.capacity() > slot.capacity() {
                            *slot = cands;
                        }
                    });
                    return table.clone();
                }
            }
        }
        if self.enemies.len() > 1024 {
            self.enemies.clear();
        }
        let _memo = g.query_memo();
        let store = ai
            .enemy_envelope_cache
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let mut rows = Vec::with_capacity(cands.len());
        let mut raw = source.iter().peekable();
        with_projection_unit_flags(&g.rules, |uflags| {
            let flags = uflags.flags.as_slice();
            for cand in &cands {
                let id = cand.uid;
                let Some(unit) = g.units.get(&id) else {
                    continue;
                };
                let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                if (f & PROJ_U_COMBAT) == 0 {
                    continue;
                }
                if uflags.is_stealthy(f, unit) && !g.unit_detected_by(unit, pid) {
                    continue;
                }
                while raw.peek().is_some_and(|(other, _)| *other < id) {
                    raw.next();
                }
                let reach = raw
                    .next_if(|(other, _)| *other == id)
                    .map(|(_, reach)| reach);
                if let Some(reach) = reach {
                    if let Some(hit) = self.enemies.get(&(pid, id)) {
                        if hit.raw.as_ref().is_some_and(|old| Arc::ptr_eq(old, reach)) {
                            rows.push(Rc::clone(hit));
                            continue;
                        }
                    }
                }
                if cand.is_air() {
                    if let Some(reach) = reach {
                        let combined = OnceCell::new();
                        let _ = combined.set(Arc::clone(reach));
                        let row = Rc::new(Projection {
                            id,
                            raw: Some(Arc::clone(reach)),
                            bounds: Some((cand.origin, cand.bound)),
                            combined,
                        });
                        self.enemies.insert((pid, id), Rc::clone(&row));
                        rows.push(row);
                        continue;
                    }
                }
                let bounds = if let Some(reach) = reach {
                    store
                        .get(&id)
                        .filter(|entry| Arc::ptr_eq(&entry.reach, reach))
                        .and_then(|entry| entry.sight)
                        .or(Some((cand.origin, cand.bound)))
                } else {
                    Some((cand.origin, cand.bound))
                };
                let row = Rc::new(Projection {
                    id,
                    raw: reach.cloned(),
                    bounds,
                    combined: OnceCell::new(),
                });
                if reach.is_some() {
                    self.enemies.insert((pid, id), Rc::clone(&row));
                }
                rows.push(row);
            }
            if !g.unit_ids_at(target).is_empty() {
                append_target_only(&mut rows, uflags);
            }
        });
        cands.clear();
        PROJ_DISK_CANDS_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if cands.capacity() > slot.capacity() {
                *slot = cands;
            }
        });
        Projections(Rc::new(rows))
    }

    pub(super) fn any_hostile_combatant_can_reach_disk(
        g: &Game,
        pid: usize,
        center: Pos,
        disk_radius: i32,
    ) -> Option<bool> {
        if let Some(cached) =
            BasicAi::any_hostile_combatant_can_reach_disk_cached(g, pid, center, disk_radius)
        {
            return Some(cached);
        }
        if g.map.sphere().is_some()
            || g.map.topology != crate::world::Topology::Cylinder
            || g.map.turns_over()
        {
            return None;
        }
        let width = g.map.width;
        let war_mask = g.war_mask_cached(pid);
        if war_mask == Some(0) {
            return Some(false);
        }
        let mut war = war_mask.is_none().then(|| crate::ai::WarMemo::new(g, pid));
        with_projection_unit_flags(&g.rules, |table| {
            if !table.strictly_positive_moves_and_costs
                || table.min_non_road_step_cost <= 0.0
                || table.min_road_step_cost <= 0.0
            {
                return None;
            }
            let flags = table.flags.as_slice();
            let min_non_road = table.min_non_road_step_cost;
            let min_road = board_min_road_step_cost(g, table);
            let unit_reaches_disk = |unit: &crate::game::Unit, f: u8| -> bool {
                if (f & PROJ_U_AIR) != 0 {
                    let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
                    let range = g.unit_attack_range(unit.id);
                    let bound = range.saturating_add(disk_radius);
                    range > 0
                        && (origin.1 - center.1).abs() <= bound
                        && crate::hex::wdistance(origin, center, width) <= bound
                } else {
                    let max_moves = g.unit_max_moves(unit.id);
                    if max_moves <= 0.0 {
                        false
                    } else if !max_moves.is_finite() {
                        true
                    } else {
                        let strike_range = if (f & PROJ_U_RANGED) != 0 {
                            let r = g.unit_attack_range(unit.id);
                            if (f & PROJ_U_MELEE) != 0 {
                                r.max(1)
                            } else {
                                r
                            }
                        } else {
                            1
                        };
                        if strike_range <= 0 {
                            false
                        } else {
                            let max_steps = if (f & PROJ_U_SIEGE) != 0
                                && (f & PROJ_U_MELEE) == 0
                                && !g.siege_may_attack_after_moving(unit)
                            {
                                0
                            } else {
                                let min_step = if (f & PROJ_U_SEA) != 0 {
                                    min_non_road
                                } else {
                                    min_road
                                };
                                if min_step >= min_non_road {
                                    ((max_moves / min_step) + 1e-9).floor() as i32
                                } else {
                                    let start_road = g.map.get(unit.pos).map_or(1, |t| t.road);
                                    if start_road == 0 {
                                        if max_moves <= min_non_road {
                                            0
                                        } else {
                                            1 + (((max_moves - min_non_road) / min_step) + 1e-9)
                                                .floor()
                                                as i32
                                        }
                                    } else {
                                        ((max_moves / min_step) + 1e-9).floor() as i32
                                    }
                                }
                            };
                            let bound = max_steps
                                .saturating_add(strike_range)
                                .saturating_add(disk_radius);
                            (unit.pos.1 - center.1).abs() <= bound
                                && crate::hex::wdistance(unit.pos, center, width) <= bound
                        }
                    }
                }
            };
            if let Some(mut mask) = war_mask {
                let mut found = false;
                while mask != 0 && !found {
                    let owner = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    g.units.with_owner_ids(owner, |uids| {
                        for &uid in uids {
                            let Some(unit) = g.units.get(&uid) else {
                                continue;
                            };
                            let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                            if (f & PROJ_U_COMBAT) != 0 && unit_reaches_disk(unit, f) {
                                found = true;
                                break;
                            }
                        }
                    });
                }
                Some(found)
            } else {
                for unit in g.units.values() {
                    if unit.owner == pid || !war.as_mut().unwrap().at_war_with(unit.owner) {
                        continue;
                    }
                    let f = flags.get(unit.kind.id() as usize).copied().unwrap_or(0);
                    if (f & PROJ_U_COMBAT) != 0 && unit_reaches_disk(unit, f) {
                        return Some(true);
                    }
                }
                Some(false)
            }
        })
    }
}

#[cfg(test)]
mod tests;
