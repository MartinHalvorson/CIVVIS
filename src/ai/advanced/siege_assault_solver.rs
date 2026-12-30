//! `siege-assault-turn-solver`: joint same-turn city capture, river-aware ZoC
//! siege ring sealing (`Game::city_under_siege`), and 2-ply counter-fire
//! survival (`host_enemy` expected dispersion vs AI, worst-case upper-roll
//! focus-fire vs human) inside `plan_battle`.
//!
//! ## Why
//!
//! `battle_planner.rs` jointly solves unit-vs-unit kills (`kill_sequence_in`),
//! wounded rotation (`rotate_wounded`), and approach slots (`plan_positions`),
//! explicitly leaving city assaults for a follow-up:
//!
//! 1. **Missed same-turn city captures.** Because `kill_sequence_in` excludes
//!    cities, shooters within range of a falling enemy city can spend their
//!    turn's blow on a peripheral field unit while a nearby capturer waits on
//!    one volley — or a melee unit acts before siege/ranged volleys and before
//!    a Battering Ram / Siege Tower steps onto the ring.
//! 2. **Unsealed siege rings (+20 HP/turn city healing).** An enemy city heals
//!    20 HP every turn unless every passable neighbour tile is occupied by an
//!    at-war military unit or covered by a besieger's zone of control
//!    (`Game::city_under_siege`, where rivers break ZoC across river edges).
//!    Slot placement scores individual front hexes by cover without solving for
//!    the 1–3-unit spread cover that flips `ring_state` to full seal.
//! 3. **2-ply enemy counter-fire.** Against a human seat, any unit on the ring
//!    or firing line must survive worst-case upper-roll focus-fire
//!    (`DangerField::upper_danger`); against an AI seat, counter-fire follows
//!    dispersed expected blows (`DangerField::danger`).
//!
//! Off by default (`Kind::OptIn`); when off, both hooks return immediately
//! before reading the board.

use super::battle_planner::DangerField;
use super::siege_train::{ring_state, taker_blow};
use super::*;

const SUPPORT_KINDS: [&str; 2] = ["siege_tower", "battering_ram"];
const MIN_RING_SEALER_HP: i32 = 50;

impl AdvancedAi {
    /// Phase 1 (before `kill_sequence_in`): if any visible at-war enemy city can
    /// be reduced and captured *this turn* by moving an allowed siege support
    /// unit onto the ring, firing the minimum required siege (`100%` wall) and
    /// ranged (`50%` wall) volleys, and finishing with a reachable capturer,
    /// execute that verified sequence now so `kill_sequence_in` does not spend
    /// city-finishing volleys on peripheral field units.
    pub(super) fn solve_immediate_city_capture(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.siege_assault_turn_solver || !Self::has_living_war_enemy(g, pid) {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        let mut target_cities: Vec<(i32, i32, u32)> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.is_at_war(pid, city.owner)
                    && g.sees(&visible, city.pos)
                    && !Self::should_defer_city_capture(g, pid, city.id)
            })
            .map(|city| {
                let prio = if plan.target_city == Some(city.id) {
                    0
                } else if city.is_capital {
                    1
                } else {
                    2
                };
                (prio, city.hp + city.wall_hp, city.id)
            })
            .collect();
        if target_cities.is_empty() {
            return false;
        }
        target_cities.sort_unstable();

        let mut captured_any = false;
        for (_, _, cid) in target_cities {
            let Some(city_pos) = g.cities.get(&cid).map(|c| c.pos) else {
                continue;
            };
            if !self.has_reachable_city_capturer(g, pid, city_pos) {
                continue;
            }
            if let Some((steps, used_units)) =
                self.rehearse_same_turn_city_capture(g, pid, cid, city_pos)
            {
                let mut ok = true;
                for action in &steps {
                    if g.apply(pid, action).is_err() {
                        ok = false;
                        break;
                    }
                }
                if ok && g.cities.get(&cid).is_none_or(|c| c.owner == pid) {
                    for uid in &used_units {
                        self.battle_planner_ordered.insert(*uid);
                    }
                    captured_any = true;
                    let city_name = g.cities.get(&cid).map_or("enemy city", |c| c.name.as_str());
                    think!(self.journal(), Military, Decision,
                        "Joint assault solver captures {} this turn with {} coordinated unit(s)",
                        city_name, used_units.len();
                        "siege-assault-turn-solver: sequenced support escort, bombardment, and melee capture before field distractions";
                        city_pos);
                }
            }
        }
        captured_any
    }

    /// Phase 2 (after `kill_sequence_in`, `take_emptied_camps`, and
    /// `rotate_wounded`, before `plan_positions`): seal open enemy siege rings
    /// (`ring_state` -> full ZoC cover, denying +20 HP/turn city healing) using
    /// 1–3 river-aware ZoC stands that survive the 2-ply counter-attack, then
    /// commit safe ordered siege (`100%` wall) and ranged (`50%` wall) city
    /// bombardments.
    pub(super) fn solve_siege_ring_and_bombardment(
        &mut self,
        g: &mut Game,
        pid: usize,
        _plan: &StrategicPlan,
        field: &mut DangerField,
    ) -> bool {
        if !self.siege_assault_turn_solver || !Self::has_living_war_enemy(g, pid) {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        let mut cities: Vec<(i32, u32, Pos, usize)> = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.is_at_war(pid, city.owner)
                    && g.sees(&visible, city.pos)
                    && !Self::should_defer_city_capture(g, pid, city.id)
            })
            .map(|city| (city.hp + city.wall_hp, city.id, city.pos, city.owner))
            .collect();
        if cities.is_empty() {
            return false;
        }
        cities.sort_unstable();

        let mut acted = false;
        for (_, cid, city_pos, city_owner) in cities {
            if Self::count_nearby_assault_units(g, pid, city_pos, 5) < 2 {
                continue;
            }
            let sealed_now =
                self.try_seal_city_siege_ring(g, pid, cid, city_pos, city_owner, field);
            let bombarded =
                self.fire_ordered_city_bombardment(g, pid, cid, city_pos, city_owner, field);
            acted |= sealed_now || bombarded;
        }
        acted
    }

    fn has_living_war_enemy(g: &Game, pid: usize) -> bool {
        g.players
            .iter()
            .enumerate()
            .any(|(other, p)| other != pid && p.alive && g.is_at_war(pid, other))
    }

    fn unit_eligible_for_assault_solver(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.owner != pid
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || self.battle_planner_ordered.contains(&uid)
            || self.unit_is_reserved(uid)
            || g.is_embarked(unit)
        {
            return false;
        }
        let spec = &g.rules.units[unit.kind];
        if spec.domain.as_deref().is_some_and(|d| d != "land") {
            return false;
        }
        // Keep our own City Center garrison anchored.
        if g.city_at(unit.pos)
            .is_some_and(|cid| g.cities.get(&cid).is_some_and(|city| city.owner == pid))
        {
            return false;
        }
        true
    }

    fn has_reachable_city_capturer(&self, g: &Game, pid: usize, city_pos: Pos) -> bool {
        for (&uid, unit) in &g.units {
            if !self.unit_eligible_for_assault_solver(g, pid, uid) || unit.attacks_left <= 0 {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.has_ranged_attack() || !spec.is_melee_capable() {
                continue;
            }
            let dist = g.wdist(unit.pos, city_pos);
            if dist > 5 {
                continue;
            }
            if dist == 1 {
                return true;
            }
            if g.approach_arrivals(uid)
                .into_iter()
                .any(|(tile, left)| left > 0.0 && g.wdist(tile, city_pos) == 1)
            {
                return true;
            }
        }
        false
    }

    fn tile_free_for_unit(probe: &Game, pid: usize, uid: u32, pos: Pos) -> bool {
        let Some(tile) = probe.map.get(pos) else {
            return false;
        };
        if !probe.rules.is_passable(tile) || probe.rules.is_water(tile) {
            return false;
        }
        if probe.city_at(pos).is_some() {
            return false;
        }
        let my_class = &probe.rules.units[probe.units[&uid].kind].class;
        !probe.unit_ids_at(pos).iter().any(|&other_id| {
            other_id != uid
                && probe.units.get(&other_id).is_some_and(|other| {
                    other.owner != pid || &probe.rules.units[other.kind].class == my_class
                })
        })
    }

    fn rehearse_same_turn_city_capture(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        city_pos: Pos,
    ) -> Option<(Vec<Action>, Vec<u32>)> {
        let mut probe = g.speculative_clone();
        let mut steps: Vec<Action> = Vec::new();
        let mut used: Vec<u32> = Vec::new();

        // 1. Move an allowed Siege Tower / Battering Ram adjacent first when walls stand.
        if probe.cities.get(&cid).is_some_and(|c| c.wall_hp > 0) {
            for kind in SUPPORT_KINDS {
                if !probe.city_allows_siege_support(cid, kind) {
                    continue;
                }
                let kind_name = crate::name::Name::new(kind);
                let already_adjacent = probe.units.values().any(|u| {
                    u.owner == pid && u.kind == kind_name && probe.wdist(u.pos, city_pos) == 1
                });
                if already_adjacent {
                    break;
                }
                let mut candidates: Vec<(i32, u32, Pos)> = probe
                    .units
                    .iter()
                    .filter(|(&uid, u)| {
                        u.owner == pid
                            && u.kind == kind_name
                            && u.moves_left > 0.0
                            && !self.battle_planner_ordered.contains(&uid)
                            && probe.wdist(u.pos, city_pos) <= 5
                    })
                    .filter_map(|(&uid, u)| {
                        let stand = probe
                            .reachable(uid)
                            .into_iter()
                            .filter(|&pos| {
                                probe.wdist(pos, city_pos) == 1
                                    && Self::tile_free_for_unit(&probe, pid, uid, pos)
                            })
                            .min_by_key(|&pos| (probe.wdist(u.pos, pos), pos))?;
                        Some((probe.wdist(u.pos, stand), uid, stand))
                    })
                    .collect();
                candidates.sort_unstable();
                if let Some((_, uid, stand)) = candidates.into_iter().next() {
                    let mv = Action::MoveTo {
                        unit: uid,
                        to: stand,
                    };
                    if probe.apply(pid, &mv).is_ok()
                        && probe.units.get(&uid).is_some_and(|u| u.pos == stand)
                    {
                        steps.push(mv);
                        used.push(uid);
                        break;
                    }
                }
            }
        }

        // Helper: check if any single available melee capturer can finish the city right now on `probe`.
        let try_finish_now =
            |probe: &mut Game, steps: &mut Vec<Action>, used: &mut Vec<u32>| -> bool {
                let mut finishers: Vec<(i32, u32, Option<Pos>)> = Vec::new();
                for (&uid, unit) in &probe.units {
                    if used.contains(&uid)
                        || !self.unit_eligible_for_assault_solver(probe, pid, uid)
                        || unit.attacks_left <= 0
                    {
                        continue;
                    }
                    let spec = &probe.rules.units[unit.kind];
                    if spec.class != "military"
                        || spec.has_ranged_attack()
                        || !spec.is_melee_capable()
                        || probe.wdist(unit.pos, city_pos) > 5
                    {
                        continue;
                    }
                    let stand = if probe.wdist(unit.pos, city_pos) == 1 {
                        Some(None)
                    } else {
                        probe
                            .approach_arrivals(uid)
                            .into_iter()
                            .filter(|&(pos, left)| {
                                left > 0.0
                                    && probe.wdist(pos, city_pos) == 1
                                    && Self::tile_free_for_unit(probe, pid, uid, pos)
                            })
                            .min_by_key(|&(pos, _)| (probe.wdist(unit.pos, pos), pos))
                            .map(|(pos, _)| Some(pos))
                    };
                    let Some(move_stand) = stand else {
                        continue;
                    };
                    let blow = taker_blow(probe, pid, uid, cid).round() as i32;
                    finishers.push((-blow, uid, move_stand));
                }
                finishers.sort_unstable();
                for (_, uid, move_stand) in finishers {
                    let mut check = probe.speculative_clone();
                    let mut local_steps = Vec::new();
                    if let Some(to) = move_stand {
                        let mv = Action::MoveTo { unit: uid, to };
                        if check.apply(pid, &mv).is_err()
                            || check.units.get(&uid).is_none_or(|u| u.pos != to)
                        {
                            continue;
                        }
                        local_steps.push(mv);
                    }
                    let atk = Action::Attack {
                        unit: uid,
                        target: city_pos,
                    };
                    if check.apply(pid, &atk).is_ok()
                        && check.cities.get(&cid).is_none_or(|c| c.owner == pid)
                    {
                        for act in &local_steps {
                            let _ = probe.apply(pid, act);
                        }
                        let _ = probe.apply(pid, &atk);
                        steps.extend(local_steps);
                        steps.push(atk);
                        used.push(uid);
                        return true;
                    }
                }
                false
            };

        if try_finish_now(&mut probe, &mut steps, &mut used) {
            return Some((steps, used));
        }

        // 2. Fire ordered siege (100% wall) -> ranged (50% wall) bombardments, checking after each shot
        //    whether a single capturer can now take the city so extra shooters stay free!
        let mut shooters: Vec<(bool, i32, u32)> = probe
            .units
            .iter()
            .filter_map(|(&uid, unit)| {
                if !self.unit_eligible_for_assault_solver(&probe, pid, uid)
                    || unit.attacks_left <= 0
                {
                    return None;
                }
                let spec = &probe.rules.units[unit.kind];
                if !spec.has_ranged_attack() || spec.domain.as_deref() == Some("air") {
                    return None;
                }
                let range = probe.unit_attack_range(uid);
                if probe.wdist(unit.pos, city_pos) > range + 4 {
                    return None;
                }
                let rs = spec.ranged_attack_strength().round() as i32;
                // Sort siege=true first (`!spec.siege` false < true), then strongest ranged strength.
                Some((!spec.siege, -rs, uid))
            })
            .collect();
        shooters.sort_unstable();

        for (_, _, uid) in shooters {
            let Some(unit) = probe.units.get(&uid).cloned() else {
                continue;
            };
            let spec = &probe.rules.units[unit.kind];
            let range = probe.unit_attack_range(uid);
            let in_range_here = probe.wdist(unit.pos, city_pos) <= range
                && !probe.strike_blocked(uid, city_pos)
                && probe.unit_has_line_of_sight_from(uid, unit.pos, city_pos);
            let stand = if in_range_here {
                Some(None)
            } else if spec.sets_up() && !probe.siege_may_attack_after_moving(&unit) {
                None
            } else {
                probe
                    .approach_arrivals(uid)
                    .into_iter()
                    .filter(|&(pos, left)| {
                        left > 0.0
                            && probe.wdist(pos, city_pos) <= range
                            && Self::tile_free_for_unit(&probe, pid, uid, pos)
                            && !probe.strike_blocked(uid, city_pos)
                            && probe.unit_has_line_of_sight_from(uid, pos, city_pos)
                    })
                    .min_by_key(|&(pos, _)| (probe.wdist(unit.pos, pos), pos))
                    .map(|(pos, _)| Some(pos))
            };
            let Some(move_stand) = stand else {
                continue;
            };
            let before = probe
                .cities
                .get(&cid)
                .map(|c| (c.hp, c.wall_hp))
                .unwrap_or((0, 0));
            let mut shot_probe = probe.speculative_clone();
            let mut local_steps = Vec::new();
            if let Some(to) = move_stand {
                let mv = Action::MoveTo { unit: uid, to };
                if shot_probe.apply(pid, &mv).is_err()
                    || shot_probe.units.get(&uid).is_none_or(|u| u.pos != to)
                {
                    continue;
                }
                local_steps.push(mv);
            }
            let shot = Action::Ranged {
                unit: uid,
                target: city_pos,
            };
            if shot_probe.apply(pid, &shot).is_err() {
                continue;
            }
            let after = shot_probe
                .cities
                .get(&cid)
                .map(|c| (c.hp, c.wall_hp))
                .unwrap_or((0, 0));
            if after.0 >= before.0 && after.1 >= before.1 {
                continue;
            }
            probe = shot_probe;
            steps.extend(local_steps);
            steps.push(shot);
            used.push(uid);

            if try_finish_now(&mut probe, &mut steps, &mut used) {
                return Some((steps, used));
            }
        }

        // 3. Multi-melee breach + capture when >= 2 melee capturers can strike (e.g. Siege Tower / breached walls).
        let mut melee_ids: Vec<(i32, u32)> = probe
            .units
            .iter()
            .filter_map(|(&uid, unit)| {
                if used.contains(&uid)
                    || !self.unit_eligible_for_assault_solver(&probe, pid, uid)
                    || unit.attacks_left <= 0
                {
                    return None;
                }
                let spec = &probe.rules.units[unit.kind];
                if spec.class != "military"
                    || spec.has_ranged_attack()
                    || !spec.is_melee_capable()
                    || probe.wdist(unit.pos, city_pos) > 5
                {
                    return None;
                }
                let blow = taker_blow(&probe, pid, uid, cid).round() as i32;
                // Weaker breachers swing first, leaving the heaviest finisher for the capture blow.
                Some((blow, uid))
            })
            .collect();
        if melee_ids.len() >= 2 {
            melee_ids.sort_unstable();
            for (_, uid) in melee_ids {
                if try_finish_now(&mut probe, &mut steps, &mut used) {
                    return Some((steps, used));
                }
                let Some(unit) = probe.units.get(&uid).cloned() else {
                    continue;
                };
                let stand = if probe.wdist(unit.pos, city_pos) == 1 {
                    Some(None)
                } else {
                    probe
                        .approach_arrivals(uid)
                        .into_iter()
                        .filter(|&(pos, left)| {
                            left > 0.0
                                && probe.wdist(pos, city_pos) == 1
                                && Self::tile_free_for_unit(&probe, pid, uid, pos)
                        })
                        .min_by_key(|&(pos, _)| (probe.wdist(unit.pos, pos), pos))
                        .map(|(pos, _)| Some(pos))
                };
                let Some(move_stand) = stand else {
                    continue;
                };
                let mut swing = probe.speculative_clone();
                let mut local_steps = Vec::new();
                if let Some(to) = move_stand {
                    let mv = Action::MoveTo { unit: uid, to };
                    if swing.apply(pid, &mv).is_err()
                        || swing.units.get(&uid).is_none_or(|u| u.pos != to)
                    {
                        continue;
                    }
                    local_steps.push(mv);
                }
                let atk = Action::Attack {
                    unit: uid,
                    target: city_pos,
                };
                if swing.apply(pid, &atk).is_err()
                    || swing.units.get(&uid).is_none_or(|u| u.hp <= 0)
                {
                    continue;
                }
                probe = swing;
                steps.extend(local_steps);
                steps.push(atk);
                used.push(uid);
                if probe.cities.get(&cid).is_none_or(|c| c.owner == pid) {
                    return Some((steps, used));
                }
            }
        }

        None
    }

    fn count_nearby_assault_units(g: &Game, pid: usize, city_pos: Pos, radius: i32) -> usize {
        g.units
            .values()
            .filter(|u| {
                u.owner == pid
                    && g.rules.units[u.kind].class == "military"
                    && g.wdist(u.pos, city_pos) <= radius
            })
            .count()
    }

    fn survives_enemy_reply(
        g: &Game,
        field: &mut DangerField,
        city_owner: usize,
        uid: u32,
        tile: Pos,
        unit_hp: i32,
    ) -> Option<f64> {
        let danger = if g.is_human_seat(city_owner) {
            // Against a human player: minimax worst-case upper-roll focus-fire survival.
            field.upper_danger(tile, uid)
        } else {
            // Against an AI player: dispersed expected counter-fire + safety margin.
            field.danger(tile, uid) * 1.05 + 6.0
        };
        (danger < f64::from(unit_hp)).then_some(danger)
    }

    fn try_seal_city_siege_ring(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        city_pos: Pos,
        city_owner: usize,
        field: &mut DangerField,
    ) -> bool {
        let (sealed_before, total_ring) = ring_state(g, cid);
        if total_ring == 0 || sealed_before >= total_ring {
            return false;
        }
        if g.governor_effect(city_owner, cid, crate::name!("city_siege_immunity")) > 0.0 {
            return false;
        }

        // Passable ring tiles around `city_pos` (at most 6).
        let mut ring_tiles: Vec<Pos> = Vec::with_capacity(6);
        let mut already_mask = 0u8;
        for pos in g.wdisk(city_pos, 1) {
            if pos == city_pos {
                continue;
            }
            let Some(tile) = g.map.get(pos) else {
                continue;
            };
            if !g.rules.is_passable(tile) {
                continue;
            }
            let idx = ring_tiles.len();
            if idx >= 6 {
                return false;
            }
            let held = g.unit_ids_at(pos).iter().any(|id| {
                let unit = &g.units[id];
                unit.owner != city_owner
                    && g.is_at_war(city_owner, unit.owner)
                    && g.rules.units[unit.kind].class == "military"
            });
            if held || g.in_enemy_zoc(city_owner, pos) {
                already_mask |= 1u8 << idx;
            }
            ring_tiles.push(pos);
        }
        let ring_len = ring_tiles.len();
        if ring_len == 0 {
            return false;
        }
        let full_mask = (1u8 << ring_len) - 1;
        if already_mask == full_mask {
            return false;
        }

        // Precompute river-aware land ZoC cover mask for each ring stand index.
        let mut stand_cover = [0u8; 6];
        for (i, &stand) in ring_tiles.iter().enumerate() {
            let mut mask = 1u8 << i;
            let stand_is_land = g.map.get(stand).is_some_and(|t| !g.rules.is_water(t));
            if stand_is_land {
                for (j, &other) in ring_tiles.iter().enumerate() {
                    if i != j
                        && g.wdist(stand, other) == 1
                        && g.map.get(other).is_some_and(|t| !g.rules.is_water(t))
                        && !g.battle_crosses_river(stand, other)
                    {
                        mask |= 1u8 << j;
                    }
                }
            }
            stand_cover[i] = mask;
        }

        // Candidate ZoC units NOT already standing on the ring (moving an existing ring blocker
        // could uncover tiles in `already_mask`).
        struct SealerOption {
            uid: u32,
            stands: Vec<(usize, u8, f64)>, // (ring_idx, cover_mask, danger)
        }
        let mut sealers: Vec<SealerOption> = Vec::new();
        for (&uid, unit) in &g.units {
            if !self.unit_eligible_for_assault_solver(g, pid, uid)
                || unit.hp < MIN_RING_SEALER_HP
                || self.active_siege_member(g, pid, uid)
                || !g.exerts_zoc(unit)
            {
                continue;
            }
            let dist = g.wdist(unit.pos, city_pos);
            if dist <= 1 || dist > 4 {
                continue;
            }
            let reach = g.reachable(uid);
            let mut stands = Vec::new();
            for (r_idx, &r_pos) in ring_tiles.iter().enumerate() {
                if !reach.contains(&r_pos) || !Self::tile_free_for_unit(g, pid, uid, r_pos) {
                    continue;
                }
                let cover = stand_cover[r_idx];
                if (already_mask | cover) == already_mask {
                    continue;
                }
                if let Some(danger) =
                    Self::survives_enemy_reply(g, field, city_owner, uid, r_pos, unit.hp)
                {
                    stands.push((r_idx, cover, danger));
                }
            }
            if !stands.is_empty() {
                sealers.push(SealerOption { uid, stands });
            }
        }
        if sealers.is_empty() {
            return false;
        }

        // Search 1-unit, then 2-unit, then 3-unit disjoint ring-sealing assignments minimizing total danger.
        let mut best_plan: Option<(usize, f64, Vec<(u32, Pos)>)> = None;
        let consider = |plan_vec: Vec<(u32, Pos)>,
                        cost: f64,
                        best: &mut Option<(usize, f64, Vec<(u32, Pos)>)>| {
            let len = plan_vec.len();
            let replace = match best {
                None => true,
                Some((b_len, b_cost, _)) => {
                    len < *b_len || (len == *b_len && cost + 1e-6 < *b_cost)
                }
            };
            if replace {
                *best = Some((len, cost, plan_vec));
            }
        };

        for a in 0..sealers.len() {
            for &(idx_a, cov_a, cost_a) in &sealers[a].stands {
                if (already_mask | cov_a) == full_mask {
                    consider(
                        vec![(sealers[a].uid, ring_tiles[idx_a])],
                        cost_a,
                        &mut best_plan,
                    );
                }
                for b in (a + 1)..sealers.len() {
                    for &(idx_b, cov_b, cost_b) in &sealers[b].stands {
                        if idx_b == idx_a {
                            continue;
                        }
                        let mask_ab = already_mask | cov_a | cov_b;
                        if mask_ab == full_mask {
                            consider(
                                vec![
                                    (sealers[a].uid, ring_tiles[idx_a]),
                                    (sealers[b].uid, ring_tiles[idx_b]),
                                ],
                                cost_a + cost_b,
                                &mut best_plan,
                            );
                        } else if sealers.len() <= 10 {
                            for c in (b + 1)..sealers.len() {
                                for &(idx_c, cov_c, cost_c) in &sealers[c].stands {
                                    if idx_c == idx_a || idx_c == idx_b {
                                        continue;
                                    }
                                    if (mask_ab | cov_c) == full_mask {
                                        consider(
                                            vec![
                                                (sealers[a].uid, ring_tiles[idx_a]),
                                                (sealers[b].uid, ring_tiles[idx_b]),
                                                (sealers[c].uid, ring_tiles[idx_c]),
                                            ],
                                            cost_a + cost_b + cost_c,
                                            &mut best_plan,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let Some((_, _, chosen)) = best_plan else {
            return false;
        };

        // Verify on a speculative clone that `ring_state` reaches full seal.
        let mut probe = g.speculative_clone();
        for &(uid, to) in &chosen {
            if probe.apply(pid, &Action::MoveTo { unit: uid, to }).is_err()
                || probe.units.get(&uid).is_none_or(|u| u.pos != to)
            {
                return false;
            }
        }
        let (sealed_after, total_after) = ring_state(&probe, cid);
        if total_after == 0 || sealed_after < total_after {
            return false;
        }

        for &(uid, to) in &chosen {
            if g.apply(pid, &Action::MoveTo { unit: uid, to }).is_ok() {
                self.battle_planner_ordered.insert(uid);
            }
        }
        let city_name = g.cities.get(&cid).map_or("enemy city", |c| c.name.as_str());
        think!(self.journal(), Military, Decision,
            "Siege ring sealed around {} with {} ZoC blocker(s) (denying +20 HP/turn heal)",
            city_name, chosen.len();
            "siege-assault-turn-solver: river-aware ZoC cover reached {sealed_after}/{total_after} ring tiles within 2-ply counter-fire budget";
            city_pos);
        true
    }

    fn fire_ordered_city_bombardment(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        city_pos: Pos,
        city_owner: usize,
        field: &mut DangerField,
    ) -> bool {
        let mut shooters: Vec<(bool, i32, u32)> = g
            .units
            .iter()
            .filter_map(|(&uid, unit)| {
                if !self.unit_eligible_for_assault_solver(g, pid, uid)
                    || unit.attacks_left <= 0
                    || self.active_siege_member(g, pid, uid)
                {
                    return None;
                }
                let spec = &g.rules.units[unit.kind];
                if !spec.has_ranged_attack() || spec.domain.as_deref() == Some("air") {
                    return None;
                }
                let range = g.unit_attack_range(uid);
                if g.wdist(unit.pos, city_pos) > range + 3 {
                    return None;
                }
                let rs = spec.ranged_attack_strength().round() as i32;
                Some((!spec.siege, -rs, uid))
            })
            .collect();
        if shooters.is_empty() {
            return false;
        }
        shooters.sort_unstable();

        let mut fired = false;
        for (_, _, uid) in shooters {
            let Some(unit) = g.units.get(&uid).cloned() else {
                continue;
            };
            let spec = &g.rules.units[unit.kind];
            let range = g.unit_attack_range(uid);
            let mut stand_options: Vec<(i64, i32, Option<Pos>)> = Vec::new();
            if g.wdist(unit.pos, city_pos) <= range
                && !g.strike_blocked(uid, city_pos)
                && g.unit_has_line_of_sight_from(uid, unit.pos, city_pos)
            {
                if let Some(danger) =
                    Self::survives_enemy_reply(g, field, city_owner, uid, unit.pos, unit.hp)
                {
                    stand_options.push(((danger * 10.0).round() as i64, 0, None));
                }
            }
            if !(spec.sets_up() && !g.siege_may_attack_after_moving(&unit)) {
                for (pos, left) in g.approach_arrivals(uid) {
                    if left <= 0.0
                        || pos == unit.pos
                        || g.wdist(pos, city_pos) > range
                        || !Self::tile_free_for_unit(g, pid, uid, pos)
                        || g.strike_blocked(uid, city_pos)
                        || !g.unit_has_line_of_sight_from(uid, pos, city_pos)
                    {
                        continue;
                    }
                    if let Some(danger) =
                        Self::survives_enemy_reply(g, field, city_owner, uid, pos, unit.hp)
                    {
                        stand_options.push((
                            (danger * 10.0).round() as i64,
                            g.wdist(unit.pos, pos),
                            Some(pos),
                        ));
                    }
                }
            }
            stand_options.sort_unstable();
            let Some((_, _, chosen_move)) = stand_options.into_iter().next() else {
                continue;
            };

            let before = g
                .cities
                .get(&cid)
                .map(|c| (c.hp, c.wall_hp))
                .unwrap_or((0, 0));
            let mut probe = g.speculative_clone();
            if let Some(to) = chosen_move {
                if probe.apply(pid, &Action::MoveTo { unit: uid, to }).is_err()
                    || probe.units.get(&uid).is_none_or(|u| u.pos != to)
                {
                    continue;
                }
            }
            let shot = Action::Ranged {
                unit: uid,
                target: city_pos,
            };
            if probe.apply(pid, &shot).is_err() {
                continue;
            }
            let after = probe
                .cities
                .get(&cid)
                .map(|c| (c.hp, c.wall_hp))
                .unwrap_or((0, 0));
            if after.0 >= before.0 && after.1 >= before.1 {
                continue;
            }
            if let Some(to) = chosen_move {
                let _ = g.apply(pid, &Action::MoveTo { unit: uid, to });
            }
            if g.apply(pid, &shot).is_ok() {
                self.battle_planner_ordered.insert(uid);
                fired = true;
            }
        }
        fired
    }
}

#[cfg(test)]
mod tests;
