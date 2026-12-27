//! `tactics-swap-frontline-units`: rotate critically wounded frontline units
//! behind adjacent healthy same-layer reserves using `Action::Swap` when the
//! wounded unit is trapped in a chokepoint/line or holding a threatened own
//! city/encampment post.
//!
//! Why: Both the simulator engine (`Game::do_swap`) and the live Civ VI bridge
//! (`UNITOPERATION_SWAP_UNITS` via `SWAP` in `civvis_orders.rs`) support
//! atomic same-layer unit swapping, yet `AdvancedAi` never emits `Action::Swap`.
//! In 1-unit-per-tile bottlenecks (mountain passes, city siege rings, crowded
//! defensive fronts, and theological battles), a wounded veteran (`<= 55 HP`)
//! trapped behind friendly units otherwise stands in lethal focus fire and
//! dies, losing both its Production and all accumulated promotions. Swapping
//! atomically pulls the wounded unit onto the safer rear tile while placing a
//! healthy reserve (`>= 75 HP`) onto the contested tile to hold the line.

use super::*;
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

const WOUNDED_FRONT_HP: i32 = 55;
const HEALTHY_RESERVE_HP: i32 = 75;
const MIN_HP_ADVANTAGE: i32 = 25;

fn same_swap_layer(g: &Game, a: &crate::game::Unit, b: &crate::game::Unit) -> bool {
    let sa = &g.rules.units[a.kind];
    let sb = &g.rules.units[b.kind];
    if sa.domain.as_deref() == Some("air") || sb.domain.as_deref() == Some("air") {
        return false;
    }
    match (sa.class.as_str(), sb.class.as_str()) {
        ("military", "military") => sa.domain == sb.domain,
        ("religious", "religious") => true,
        _ => false,
    }
}

fn tile_has_based_aircraft(g: &Game, pos: Pos) -> bool {
    g.unit_ids_at(pos)
        .iter()
        .any(|id| g.rules.units[g.units[id].kind].domain.as_deref() == Some("air"))
}

fn is_critical_defensive_post(g: &Game, pid: usize, pos: Pos) -> bool {
    if g.city_at(pos)
        .and_then(|cid| g.cities.get(&cid))
        .is_some_and(|c| c.owner == pid)
    {
        return true;
    }
    g.map.get(pos).is_some_and(|tile| {
        tile.owner_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|c| c.owner == pid)
            && tile
                .district
                .is_some_and(|d| g.district_family(d) == "encampment")
    })
}

fn hostile_exposure(g: &Game, pid: usize, pos: Pos, is_religious: bool, visible: &TileBits) -> i32 {
    let mut score = 0i32;
    if is_religious {
        let own_religion = g.players[pid].religion.as_deref();
        for enemy in g.units.values() {
            if enemy.owner == pid
                || !g.sees(visible, enemy.pos)
                || !g.unit_visible_to(enemy.id, pid)
            {
                continue;
            }
            let spec = &g.rules.units[enemy.kind];
            if spec.class == "religious"
                && spec.religious_strength > 0.0
                && enemy.religion.as_deref() != own_religion
            {
                let d = g.wdist(pos, enemy.pos);
                if d == 1 {
                    score += 30;
                } else if d == 2 {
                    score += 12;
                }
            }
        }
        return score;
    }

    for enemy in g.units.values() {
        if enemy.owner == pid
            || !g.is_at_war(pid, enemy.owner)
            || !g.sees(visible, enemy.pos)
            || !g.unit_visible_to(enemy.id, pid)
        {
            continue;
        }
        let spec = &g.rules.units[enemy.kind];
        if spec.class != "military" || spec.domain.as_deref() == Some("air") {
            continue;
        }
        let d = g.wdist(pos, enemy.pos);
        if d == 1 {
            score += 30;
        } else if d == 2 {
            let ranged = spec.has_ranged_attack() && g.unit_attack_range(enemy.id) >= 2;
            let fast = spec.moves >= 3.0;
            if ranged || fast {
                score += 16;
            } else {
                score += 6;
            }
        } else if d == 3 && spec.has_ranged_attack() && g.unit_attack_range(enemy.id) >= 3 {
            score += 14;
        }
    }
    for city in g.cities.values() {
        if city.owner == pid || !g.is_at_war(pid, city.owner) || !g.sees(visible, city.pos) {
            continue;
        }
        let d = g.wdist(pos, city.pos);
        if d <= 2 {
            score += if city.wall_hp > 0 { 22 } else { 10 };
        }
    }
    score
}

fn has_empty_safer_retreat(
    g: &Game,
    pid: usize,
    uid: u32,
    front_pos: Pos,
    front_exposure: i32,
    is_religious: bool,
    visible: &TileBits,
) -> bool {
    g.nbrs(front_pos).into_iter().any(|next| {
        g.can_move(uid, next)
            && hostile_exposure(g, pid, next, is_religious, visible) < front_exposure
    })
}

impl AdvancedAi {
    /// Rotate critically wounded frontline units behind adjacent healthy
    /// same-layer reserves via `Action::Swap` when trapped or holding an own
    /// city/encampment post. Exact no-op while `tactics_swap_frontline_units`
    /// is off.
    pub(super) fn rotate_frontline_units_with_swap(&mut self, g: &mut Game, pid: usize) -> usize {
        if !self.tactics_swap_frontline_units || !self.plays_planning_rules() {
            return 0;
        }
        let visible = self.battlefront_visibility(g, pid);
        let mut candidates: Vec<(i32, u32)> = g
            .units
            .values()
            .filter(|u| {
                if u.owner != pid
                    || u.acted
                    || u.moves_left <= 0.0
                    || u.linked_to.is_some()
                    || u.hp > WOUNDED_FRONT_HP
                {
                    return false;
                }
                let spec = &g.rules.units[u.kind];
                matches!(spec.class.as_str(), "military" | "religious")
                    && spec.domain.as_deref() != Some("air")
            })
            .map(|u| (u.hp, u.id))
            .collect();
        if candidates.is_empty() {
            return 0;
        }
        // Most critically wounded first, deterministic tie-break on unit id.
        candidates.sort_by_shared(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

        let mut swapped_units = BTreeSet::new();
        let mut swaps = 0usize;
        for (_, front_id) in candidates {
            if swapped_units.contains(&front_id) {
                continue;
            }
            let Some(front) = g.units.get(&front_id).cloned() else {
                continue;
            };
            if front.acted || front.moves_left <= 0.0 || front.hp > WOUNDED_FRONT_HP {
                continue;
            }
            if tile_has_based_aircraft(g, front.pos) {
                continue;
            }
            let is_religious = g.rules.units[front.kind].class == "religious";
            let front_exposure = hostile_exposure(g, pid, front.pos, is_religious, &visible);
            if front_exposure < 16 {
                continue;
            }
            let critical_post = !is_religious && is_critical_defensive_post(g, pid, front.pos);
            if !critical_post
                && has_empty_safer_retreat(
                    g,
                    pid,
                    front.id,
                    front.pos,
                    front_exposure,
                    is_religious,
                    &visible,
                )
            {
                // Front unit can step back to an empty safe tile without
                // spending a healthy reserve's action.
                continue;
            }

            let mut best_partner: Option<(i32, u32)> = None;
            for neighbor in g.nbrs(front.pos) {
                if tile_has_based_aircraft(g, neighbor) {
                    continue;
                }
                let back_exposure = hostile_exposure(g, pid, neighbor, is_religious, &visible);
                if back_exposure >= front_exposure {
                    continue;
                }
                for &other_id in g.unit_ids_at(neighbor) {
                    if other_id == front_id || swapped_units.contains(&other_id) {
                        continue;
                    }
                    let back = &g.units[&other_id];
                    if back.owner != pid
                        || back.acted
                        || back.moves_left <= 0.0
                        || back.linked_to.is_some()
                        || back.hp < HEALTHY_RESERVE_HP
                        || back.hp < front.hp + MIN_HP_ADVANTAGE
                        || !same_swap_layer(g, &front, back)
                    {
                        continue;
                    }
                    if !g.unit_can_traverse(front.id, back.pos)
                        || !g.unit_can_traverse(back.id, front.pos)
                    {
                        continue;
                    }
                    let safety_gain = front_exposure - back_exposure;
                    let score = safety_gain * 10 + (back.hp - front.hp);
                    if best_partner.is_none_or(|(old_score, old_id)| {
                        score > old_score || (score == old_score && other_id < old_id)
                    }) {
                        best_partner = Some((score, other_id));
                    }
                }
            }

            let Some((_, back_id)) = best_partner else {
                continue;
            };
            if g.apply(
                pid,
                &Action::Swap {
                    unit: front_id,
                    other: back_id,
                },
            )
            .is_ok()
            {
                swapped_units.insert(front_id);
                swapped_units.insert(back_id);
                swaps += 1;
            }
        }
        swaps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frontline_swap_fixture() -> (Game, Pos, Pos, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_936, 200, 0, false);
        g.units.clear();
        g.turn = 40;
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        let _ = cap;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

        // Clear ring-1 and ring-2 around capital to flat passable grassland so
        // swap geometry is deterministic.
        let ring1: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let enemy_pos = ring1[0];
        let back_pos = ring1
            .iter()
            .copied()
            .find(|&p| g.wdist(p, enemy_pos) == 2)
            .expect("rear tile opposite enemy");
        for &p in &[cap_pos, enemy_pos, back_pos] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.terrain = crate::name!("grassland");
                tile.hills = false;
                tile.feature = None;
            }
        }
        // Remove any pre-existing player-0 units on cap_pos or back_pos.
        let stale: Vec<u32> = g
            .units
            .values()
            .filter(|u| u.pos == cap_pos || u.pos == back_pos || u.pos == enemy_pos)
            .map(|u| u.id)
            .collect();
        for id in stale {
            g.remove_unit(id);
        }

        let front = g.spawn_test_unit("swordsman", 0, cap_pos);
        g.units.get_mut(&front).unwrap().hp = 35;
        let back = g.spawn_test_unit("swordsman", 0, back_pos);
        g.units.get_mut(&back).unwrap().hp = 100;
        g.spawn_test_unit("swordsman", 1, enemy_pos);
        g.board_written();
        (g, cap_pos, back_pos, front, back)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().tactics_swap_frontline_units);
        assert!(!AdvancedAi::legacy().tactics_swap_frontline_units);
        let mut ai = AdvancedAi::new();
        ai.enable_tactics_swap_frontline_units();
        assert!(ai.tactics_swap_frontline_units);
        ai.disable_tactics_swap_frontline_units();
        assert!(!ai.tactics_swap_frontline_units);
    }

    #[test]
    fn wounded_city_garrison_swaps_with_healthy_rear_reserve() {
        let (mut g_off, cap_pos, back_pos, front, back) = frontline_swap_fixture();
        let mut g_on = g_off.clone();

        let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
        assert_eq!(off.rotate_frontline_units_with_swap(&mut g_off, 0), 0);
        assert_eq!(g_off.units[&front].pos, cap_pos);
        assert_eq!(g_off.units[&back].pos, back_pos);

        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_tactics_swap_frontline_units();
        assert_eq!(
            on.rotate_frontline_units_with_swap(&mut g_on, 0),
            1,
            "on: wounded garrison swaps with healthy rear defender"
        );
        assert_eq!(
            g_on.units[&front].pos, back_pos,
            "wounded veteran pulled back to safe rear tile"
        );
        assert_eq!(
            g_on.units[&back].pos, cap_pos,
            "fresh full-HP defender moved into contested capital"
        );
    }

    #[test]
    fn healthy_frontline_unit_does_not_waste_swap() {
        let (mut g, cap_pos, back_pos, front, back) = frontline_swap_fixture();
        g.units.get_mut(&front).unwrap().hp = 90;
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_tactics_swap_frontline_units();
        assert_eq!(
            on.rotate_frontline_units_with_swap(&mut g, 0),
            0,
            "healthy frontline unit does not waste turns swapping"
        );
        assert_eq!(g.units[&front].pos, cap_pos);
        assert_eq!(g.units[&back].pos, back_pos);
    }
}
