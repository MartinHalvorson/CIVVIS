//! The net bombardment trend is not a capture deadline for a breached capital.
//! Native Deity Qaraqorum (20261203T202638Z, t153) read 20 city HP, zero
//! wall HP and seven turns remaining because only three more wall HP could
//! come off. A visible Polish Line Infantry was two tiles away and the
//! city fell that turn. Price the visible capture threat, not that plateau.

use super::super::battle_planner::DangerField;
use super::*;
use crate::game::expected_damage;
use crate::setup::MapScript;

#[allow(non_snake_case)]
#[inline(always)]
fn BREACHED_HP() -> i32 { crate::ai::knobs::i(137, 20) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_APPROACH() -> i32 { crate::ai::knobs::i(965, 2) }

impl AdvancedAi {
    /// A warning, not an enemy order prediction. Require a confirmed short
    /// land approach and a plausible surviving melee blow. A ranged unit
    /// alone cannot make the same claim on the deadline.
    pub(in crate::ai) fn native_breached_capital_has_taker(g: &Game, pid: usize, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if !city.is_capital
            || city.original_owner != pid
            || city.owner != pid
            || !(1..=BREACHED_HP()).contains(&city.hp)
            || city.wall_hp != 0
            || g.difficulty != "deity"
            || g.map_script != MapScript::Pangaea
            || !DangerField::native_duel_city_trade(g, pid)
        {
            return false;
        }

        let center = city.pos;
        let defense = g.city_strength(cid);
        let known_dry = |pos: Pos| {
            (g.host_observed.contains(&pos) || g.players[pid].explored.contains(&pos))
                && g.map.get(pos).is_some_and(|tile| {
                    !g.rules.is_unknown(tile)
                        && !g.rules.is_water(tile)
                        && g.rules.is_passable(tile)
                })
        };
        for at in g.wdisk(center, MAX_APPROACH()) {
            if at == center || !g.host_observed.contains(&at) || !known_dry(at) {
                continue;
            }
            for &uid in g.unit_ids_at(at) {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                let owner = &g.players[unit.owner];
                if unit.owner == pid
                    || !owner.alive
                    || !owner.is_major()
                    || !g.is_at_war(pid, unit.owner)
                    || unit.hp <= 0
                    || spec.class != "military"
                    || !matches!(spec.domain.as_deref(), None | Some("land"))
                    || !spec.is_melee_capable()
                    || g.is_embarked(unit)
                    || !g.unit_visible_to(uid, pid)
                {
                    continue;
                }
                let Some((melee, _)) = g.city_pair_bases(uid, cid) else {
                    continue;
                };
                let attack = effective_strength(melee, unit.hp);
                let amphibious = g.promotion_effect(unit, crate::name!("amphibious")) > 0.0;
                let viable_blow = |from| {
                    let fort = defense
                        + if !amphibious && g.battle_crosses_river(from, center) {
                            5.0
                        } else {
                            0.0
                        };
                    // A favorable roll suffices for a credible deadline.
                    // This does not assume that the hostile actually chooses it.
                    crate::game::BLOW_HIGH_SHARE * expected_damage(attack, fort)
                        >= f64::from(city.hp)
                        && crate::game::BLOW_LOW_SHARE * expected_damage(fort, attack)
                            < f64::from(unit.hp)
                };
                if g.wdist(at, center) == 1 {
                    if viable_blow(at) {
                        return true;
                    }
                } else if g.nbrs(center).into_iter().any(|step| {
                    g.wdist(at, step) == 1
                        && known_dry(step)
                        && g.city_at(step).is_none()
                        && !g.unit_ids_at(step).iter().any(|id| {
                            let other = &g.units[id];
                            other.owner != unit.owner
                                && g.rules.units[other.kind].class == "military"
                        })
                        && g.battle_step_cost(uid, at, step)
                            .is_some_and(|cost| cost < g.unit_max_moves(uid))
                        && viable_blow(step)
                }) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{at, conquest, flat_board, on, war};
    use super::*;
    use crate::game::VictoryConditions;
    use crate::setup::GameSpeed;
    use std::sync::Arc;

    fn qaraqorum() -> (Game, u32, u32, AdvancedAi) {
        let center = at(14, 14);
        let mut g = flat_board(153_200, &[center, at(29, 9)], false);
        for tile in g.map.tiles.values_mut() {
            tile.river_edges.fill(false);
        }
        g.turn = 153;
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.difficulty = "deity".into();
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        war(&mut g, 0, 1);
        let cid = g.city_at(center).unwrap();
        let city = g.cities.get_mut(&cid).unwrap();
        city.hp = 20;
        city.wall_hp = 0;
        city.last_attacked = 152;
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_city_strength).insert(cid, 63.0);
        g.spawn_test_unit("warrior", 0, center);
        g.spawn_test_unit("machine_gun", 1, at(13, 14));
        let line = g.spawn_test_unit("line_infantry", 1, at(15, 16));
        g.units.get_mut(&line).unwrap().hp = 44;
        let mut ai = on();
        ai.enable_capital_defense_holds();
        ai.objective_board_state.city_health.insert(
            cid,
            CityHealthReading {
                turn: 152,
                center: 20,
                walls: 3,
                native_wall_capacity: Some(200),
            },
        );
        (g, cid, line, ai)
    }

    #[test]
    fn the_breached_capital_keeps_a_next_turn_deadline_as_bombardment_slows() {
        let (g, cid, _, mut ai) = qaraqorum();
        assert!(AdvancedAi::native_breached_capital_has_taker(&g, 0, cid));
        ai.rebuild_force_groups(&g, 0, &conquest(&g, None));
        assert_eq!(ai.objective_board_state.damage_rate[&cid], 3.0);
        for key in [ObjectiveKey::Defend(cid), ObjectiveKey::Relieve(cid)] {
            let row = ai
                .objective_board()
                .rows
                .iter()
                .find(|r| r.key == key)
                .unwrap();
            assert_eq!(row.deadline, Some(1), "{key:?}");
        }
        let need = ai
            .objective_board()
            .requisitions
            .iter()
            .find(|req| req.kind == ObjectiveKind::Defend && req.city == Some(cid))
            .unwrap();
        assert_eq!(need.by_turn, Some(154));
    }

    #[test]
    fn a_ranged_only_shelling_does_not_install_a_capture_deadline() {
        let (mut g, cid, line, mut ai) = qaraqorum();
        g.remove_unit(line);
        assert!(!AdvancedAi::native_breached_capital_has_taker(&g, 0, cid));
        ai.rebuild_force_groups(&g, 0, &conquest(&g, None));
        let row = ai
            .objective_board()
            .rows
            .iter()
            .find(|r| r.key == ObjectiveKey::Defend(cid))
            .unwrap();
        assert_eq!(row.deadline, Some(7));
    }

    #[test]
    fn require_a_visible_viable_enemy_and_a_known_land_approach_in_the_exact_duel() {
        let (fixture, cid, line, _) = qaraqorum();
        for control in [
            "blocked",
            "water",
            "fog",
            "peace",
            "unbreached",
            "mismatched profile",
            "not enough health",
        ] {
            let mut g = fixture.clone();
            let center = g.cities[&cid].pos;
            let from = g.units[&line].pos;
            match control {
                "blocked" | "water" => {
                    for step in g.nbrs(center) {
                        if g.wdist(from, step) == 1 {
                            if control == "blocked" {
                                g.spawn_test_unit("warrior", 0, step);
                            } else {
                                g.map.tiles.get_mut(&step).unwrap().terrain = crate::name!("coast");
                            }
                        }
                    }
                }
                "fog" => {
                    Arc::make_mut(&mut g.host_observed).remove(&from);
                }
                "peace" => g.at_war.clear(),
                "unbreached" => g.cities.get_mut(&cid).unwrap().wall_hp = 1,
                "mismatched profile" => g.victory_conditions.science = true,
                "not enough health" => g.units.get_mut(&line).unwrap().hp = 8,
                _ => unreachable!(),
            }
            assert!(
                !AdvancedAi::native_breached_capital_has_taker(&g, 0, cid),
                "{control}"
            );
        }
    }
}
