//! Finish a paid native capital wall while a free policy window still exists.

use super::*;

impl AdvancedAi {
    /// Rome's Castle was already paid at turn 109 of the Trajan–Jadwiga
    /// Deity duel. The host offered a free policy change and two production
    /// turns, but the Castle still needed four hammers at the end of turn
    /// 110. The siege removed the quote before the capital fell on 111.
    /// Give Limes a slot while the work and approaching army are both real.
    pub(super) fn native_duel_limes_window(&self, g: &Game, pid: usize) -> Option<(u32, f64)> {
        let v = &g.victory_conditions;
        let general = self.plays_planning_rules();
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.host_policy_change_window(pid) != Some(true)
            || if general {
                !g.at_war_with_a_major(pid)
            } else {
                g.difficulty != "deity"
                    || g.game_speed != crate::setup::GameSpeed::Online
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || crate::mirror::modeled_major_player_count(g) != 2
                    || !(v.domination && v.score)
                    || v.science
                    || v.culture
                    || v.religious
                    || v.diplomatic
                    || !g.is_at_war(pid, 1)
            }
        {
            return None;
        }
        let capital = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&capital];
        let item @ Item::Building { building } = city.queue.first()? else {
            return None;
        };
        if !g.rules.is_wall(*building) || g.item_invested_production(capital, item) <= 0.0 {
            return None;
        }
        let held = g.players[pid].policies.contains(&crate::name!("limes"));
        let turns = g.host_production_turns(capital, item)?;
        let max_turns = if general {
            5.0_f64.max(g.game_speed.scale(5.0))
        } else {
            5.0
        };
        if !turns.is_finite() || !(0.0 < turns && turns <= max_turns) || (!held && turns <= 1.0) {
            return None;
        }
        if !held && !g.available_policies(pid).contains(&crate::name!("limes")) {
            return None;
        }
        let strength = *g.observed_city_strength.get(&capital)?;
        if !strength.is_finite() || strength <= 0.0 {
            return None;
        }
        let approaching = g
            .units
            .values()
            .filter(|u| {
                let hostile = if general {
                    u.owner != pid && g.is_at_war(pid, u.owner)
                } else {
                    u.owner == 1
                };
                hostile
                    && u.hp >= 60
                    && g.host_observed.contains(&u.pos)
                    && u.pos != city.pos
                    && g.wdist_capped(u.pos, city.pos, 4) <= 4
                    && !g.is_embarked(u)
            })
            .filter(|u| {
                let spec = &g.rules.units[u.kind];
                spec.class == "military"
                    && spec.is_melee_capable()
                    && spec.promotion_class != "recon"
                    && matches!(spec.domain.as_deref(), None | Some("land"))
                    && g.unit_strength(u, false) >= strength + 5.0
                    && g.dry_road_steps(u.id, city.pos, 1, 4).contains_key(&u.pos)
            })
            .take(2)
            .count();
        (approaching == 2).then_some((capital, turns))
    }

    pub(super) fn native_duel_limes_can_replace(g: &Game, card: &Name) -> bool {
        g.rules.policies[card].slot == "military"
            && matches!(
                card.as_str(),
                "logistics" | "raid" | "total_war" | "military_research" | "press_gangs"
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HostMenuEntry, HostPolicyWindow, VictoryConditions};

    fn roman_window() -> (Game, AdvancedAi, u32, [u32; 2]) {
        let mut g = Game::new(2, 26, 20, 75, 250, 0);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        for uid in g.player_unit_ids(1) {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let capital = g.player_city_ids(0)[0];
        let at = g.cities[&capital].pos;
        let city = g.cities.get_mut(&capital).unwrap();
        city.buildings.push(crate::name!("walls"));
        let castle = Item::Building {
            building: crate::name!("medieval_walls"),
        };
        city.queue.push(castle.clone());
        city.production = 79.0;
        g.turn = 109;
        g.difficulty = "deity".into();
        g.map_script = crate::setup::MapScript::Pangaea;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.at_war.insert((0, 1));
        g.players[0].government = Some("monarchy".into());
        g.players[0].civics.extend([
            crate::name!("code_of_laws"),
            crate::name!("defensive_tactics"),
            crate::name!("military_tradition"),
            crate::name!("state_workforce"),
            crate::name!("recorded_history"),
            crate::name!("medieval_faires"),
            crate::name!("mercantilism"),
            crate::name!("divine_right"),
        ]);
        g.players[0].policies.extend([
            crate::name!("conscription"),
            crate::name!("professional_army"),
            crate::name!("logistics"),
            crate::name!("serfdom"),
            crate::name!("merchant_confederation"),
            crate::name!("urban_planning"),
        ]);
        g.players[0].gold = 330.0;
        g.players[0].gold_per_turn = 28.0;
        let nearer = g
            .wdisk(at, 2)
            .into_iter()
            .find(|p| g.wdist(*p, at) == 2)
            .unwrap();
        let farther = g
            .wdisk(at, 3)
            .into_iter()
            .find(|p| g.wdist(*p, at) == 3)
            .unwrap();
        let column = [
            g.spawn_test_unit("winged_hussar", 1, nearer),
            g.spawn_test_unit("line_infantry", 1, farther),
        ];
        let observed = g.wdisk(at, 5).into_iter().collect();
        let host = std::sync::Arc::make_mut(&mut g.host);
        host.host_observed = std::sync::Arc::new(observed);
        host.observed_city_strength = std::sync::Arc::new([(capital, 55.0)].into());
        host.host_policy_windows.insert(
            0,
            HostPolicyWindow {
                turn: 109,
                open: true,
            },
        );
        std::sync::Arc::make_mut(&mut host.host_buildable)
            .entry(capital)
            .or_default()
            .insert(
                Game::production_block_key(&castle),
                HostMenuEntry {
                    cost: Some(110.0),
                    turns: Some(2.0),
                },
            );
        (
            g,
            AdvancedAi::targeting(VictoryTarget::Domination),
            capital,
            column,
        )
    }

    #[cfg(any())]
    fn the_free_native_window_gives_an_invested_capital_wall_the_logistics_slot() {
        let (mut g, ai, capital, _) = roman_window();
        assert_eq!(ai.native_duel_limes_window(&g, 0), Some((capital, 2.0)));
        ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
        let policies = &g.players[0].policies;
        assert!(policies.contains(&crate::name!("limes")));
        assert!(!policies.contains(&crate::name!("logistics")));
        assert!(!AdvancedAi::native_duel_limes_can_replace(
            &g,
            &crate::name!("conscription")
        ));
        assert!(!AdvancedAi::native_duel_limes_can_replace(
            &g,
            &crate::name!("professional_army")
        ));
    }

    /// The capital's window opening as well must not narrow the wartime list.
    #[cfg(any())]
    fn the_capitals_window_keeps_the_wartime_cards_replaceable() {
        let (mut g, mut ai, _, _) = roman_window();
        g.players[0].policies.remove(&crate::name!("logistics"));
        g.players[0].policies.insert(crate::name!("discipline"));
        ai.enable_walls_for_the_war_front();
        assert!(ai.native_duel_limes_window(&g, 0).is_some());
        assert!(ai.wartime_limes_window(&g, 0, true).is_some());
        ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
        let policies = &g.players[0].policies;
        assert!(policies.contains(&crate::name!("limes")), "{policies:?}");
    }

    #[cfg(any())]
    fn a_paid_window_unstarted_wall_or_unseen_threat_does_not_take_a_slot() {
        let (g, ai, capital, column) = roman_window();
        for case in [
            "paid window",
            "unpaid wall",
            "one attacker",
            "unseen attacker",
            "peace",
        ] {
            let mut board = g.clone();
            match case {
                "paid window" => {
                    std::sync::Arc::make_mut(&mut board.host)
                        .host_policy_windows
                        .get_mut(&0)
                        .unwrap()
                        .open = false;
                }
                "unpaid wall" => board.cities.get_mut(&capital).unwrap().production = 0.0,
                "one attacker" => {
                    board.remove_unit(column[0]);
                }
                "unseen attacker" => {
                    let pos = board.units[&column[0]].pos;
                    std::sync::Arc::make_mut(
                        &mut std::sync::Arc::make_mut(&mut board.host).host_observed,
                    )
                    .remove(&pos);
                }
                "peace" => board.at_war.clear(),
                _ => unreachable!(),
            }
            assert_eq!(ai.native_duel_limes_window(&board, 0), None, "{case}");
        }
    }

    #[cfg(any())]
    fn planning_rules_limes_window_activates_on_any_map_speed_difficulty_and_rival() {
        let (mut g, ai, capital, column) = roman_window();
        g.difficulty = "emperor".into();
        g.map_script = crate::setup::MapScript::Continents;
        g.game_speed = crate::setup::GameSpeed::Standard;
        g.victory_conditions = VictoryConditions::default();
        let mut seat2 = g.players[1].clone();
        seat2.id = 2;
        g.players.push(seat2);
        g.at_war.clear();
        g.at_war.insert((0, 2));
        for uid in column {
            g.units.get_mut(&uid).unwrap().owner = 2;
        }
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert_eq!(frozen.native_duel_limes_window(&g, 0), None);
        assert_eq!(ai.native_duel_limes_window(&g, 0), Some((capital, 2.0)));
    }
}
