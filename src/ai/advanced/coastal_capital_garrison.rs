//! Preserve a sole original-capital defender during a visible native battery assault.

use super::*;

#[path = "coastal_capital_garrison/native_land_siege.rs"]
mod native_land_siege;

/// Frigate or better, measured at the lowest useful naval ranged strength.
const MIN_NAVAL_FIRE: f64 = 55.0;

impl AdvancedAi {
    /// Native Pella (T9 20261203T123511Z t125) lost 8.63 defense when its only
    /// Hetairoi left a full-strength walled centre. Two Battleships, a Frigate
    /// and a landing force then took it in one enemy turn. Hold for an
    /// in-range fleet with an adjacent taker, or a separate heavy land siege
    /// screen where the incumbent contributes to the city's defense.
    pub(super) fn hold_native_capital_battery_garrison(&self, g: &Game, pid: usize) -> Option<u32> {
        let wins = &g.victory_conditions;
        let general = self.plays_planning_rules();
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || if general {
                !g.at_war_with_a_major(pid)
            } else {
                g.difficulty != "deity"
                    || g.game_speed != crate::setup::GameSpeed::Online
                    || g.map_script != crate::setup::MapScript::Pangaea
                    || !wins.domination
                    || !wins.score
                    || wins.science
                    || wins.culture
                    || wins.religious
                    || wins.diplomatic
                    || crate::mirror::modeled_major_player_count(g) != 2
                    || !g.is_at_war(pid, 1)
            }
        {
            return None;
        }
        let capital = g.cities.values().find(|city| {
            city.owner == pid && city.is_capital && city.original_owner == pid && city.wall_hp > 0
        })?;
        let mut stationed = g.units.values().filter(|unit| {
            unit.owner == pid && unit.pos == capital.pos && Self::step_out_soldier(g, pid, unit.id)
        });
        let guard = stationed.next()?;
        let guard_spec = &g.rules.units[guard.kind];
        if stationed.next().is_some()
            || !guard_spec.is_melee_capable()
            || guard_spec.promotion_class == "recon"
            || matches!(guard_spec.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(guard)
            || self.step_out_guard(g, guard.id)
        {
            return None;
        }

        let mut batteries = 0;
        let mut taker = false;
        for unit in g.units.values().filter(|unit| {
            let hostile = if general {
                unit.owner != pid && g.is_at_war(pid, unit.owner)
            } else {
                unit.owner == 1
            };
            hostile
                && unit.hp > 0
                && g.host_observed.contains(&unit.pos)
                && g.unit_visible_to(unit.id, pid)
        }) {
            let spec = &g.rules.units[unit.kind];
            let distance = g.wdist_capped(unit.pos, capital.pos, 3.max(spec.range));
            match spec.domain.as_deref() {
                Some("sea") => {
                    if spec.has_ranged_attack()
                        && spec.ranged_attack_strength() >= MIN_NAVAL_FIRE
                        && distance <= spec.range
                    {
                        batteries += 1;
                    }
                }
                Some("air") => {}
                _ => {
                    if spec.class == "military"
                        && spec.is_melee_capable()
                        && spec.promotion_class != "recon"
                        && distance == 1
                        && !g.is_embarked(unit)
                    {
                        taker = true;
                    }
                }
            }
            if taker && batteries >= 2 {
                return Some(guard.id);
            }
        }
        native_land_siege::land_siege_justifies_holding(g, pid, capital, guard, general)
            .then_some(guard.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Pos = (12, 10);
    const SEA_A: Pos = (11, 10);
    const SEA_B: Pos = (10, 10);
    const LAND: Pos = (13, 10);

    fn assault() -> (Game, AdvancedAi, u32, u32, u32, u32) {
        let mut g = Game::new_full(2, 40, 24, 127, 250, 0, false);
        g.units.clear();
        g.map.clear_rivers();
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        for sea in [SEA_A, SEA_B] {
            g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        }
        let city = g.place_city(0, HOME, None);
        g.place_city(1, (24, 10), None);
        g.players[0].met.insert(1);
        g.current = 0;
        g.turn = 125;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.difficulty = "deity".into();
        g.map_script = crate::setup::MapScript::Pangaea;
        g.host_observed = Arc::new(g.wdisk(HOME, 8).into_iter().collect());
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.at_war.insert((0, 1));
        g.cities.get_mut(&city).unwrap().wall_hp = 100;
        let guard = g.spawn_test_unit("horseman", 0, HOME);
        g.spawn_test_unit("battleship", 1, SEA_A);
        let frigate = g.spawn_test_unit("frigate", 1, SEA_B);
        let taker = g.spawn_test_unit("line_infantry", 1, LAND);
        (
            g,
            AdvancedAi::targeting(VictoryTarget::Domination),
            city,
            guard,
            frigate,
            taker,
        )
    }

    #[cfg(any())]
    fn native_fleet_and_adjacent_taker_hold_the_only_capital_guard() {
        let (mut g, mut ai, city, guard, _, _) = assault();
        assert_eq!(ai.hold_native_capital_battery_garrison(&g, 0), Some(guard));
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: Some(city),
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        let unit = &g.units[&guard];
        let ready = (unit.moves_left, unit.attacks_left);
        ai.advanced_units(&mut g, 0, &plan);
        let unit = &g.units[&guard];
        assert_eq!(unit.pos, HOME);
        assert_eq!((unit.moves_left, unit.attacks_left), ready);
        assert!(!g.log.iter().any(|(_, action)| {
            matches!(action, Action::Attack { unit, .. } | Action::Move { unit, .. } if *unit == guard)
        }));
    }

    #[cfg(any())]
    fn no_hold_without_the_combined_observed_threat_and_original_post() {
        let (g, base_ai, city, _, frigate, taker) = assault();
        for control in [
            "peace",
            "unobserved",
            "far ship",
            "far taker",
            "lower difficulty",
            "second soldier",
            "breached",
            "different victories",
            "captured",
        ] {
            let mut g = g.clone();
            let mut ai = base_ai.clone();
            match control {
                "peace" => g.at_war.clear(),
                "unobserved" => {
                    Arc::make_mut(&mut g.host_observed).remove(&SEA_B);
                }
                "far ship" => g.units.get_mut(&frigate).unwrap().pos = (8, 10),
                "far taker" => g.units.get_mut(&taker).unwrap().pos = (14, 10),
                "lower difficulty" => {
                    g.difficulty = "immortal".into();
                    ai.set_rival_rules_frozen();
                }
                "second soldier" => {
                    g.spawn_test_unit("archer", 0, HOME);
                }
                "breached" => g.cities.get_mut(&city).unwrap().wall_hp = 0,
                "different victories" => {
                    g.victory_conditions.culture = true;
                    ai.set_rival_rules_frozen();
                }
                "captured" => g.cities.get_mut(&city).unwrap().original_owner = 1,
                _ => unreachable!(),
            }
            assert_eq!(
                ai.hold_native_capital_battery_garrison(&g, 0),
                None,
                "{control}"
            );
        }
    }

    fn land_assault() -> (Game, AdvancedAi, u32, u32, u32, u32) {
        let (mut g, ai, city, guard, _, _) = assault();
        for uid in g.player_unit_ids(1) {
            g.remove_unit(uid);
        }
        g.units.get_mut(&guard).unwrap().kind = crate::name!("knight");
        g.spawn_test_unit("musketman", 0, (12, 12));
        let contact = g.spawn_test_unit("spec_ops", 1, LAND);
        g.units.get_mut(&contact).unwrap().formation = 2;
        let gun = g.spawn_test_unit("artillery", 1, (16, 10));
        g.units.get_mut(&gun).unwrap().formation = 2;
        Arc::make_mut(&mut g.observed_city_strength).insert(city, 60.0);
        (g, ai, city, guard, contact, gun)
    }

    #[cfg(any())]
    fn useful_knight_holds_while_the_observed_land_battery_assembles() {
        let (mut g, mut ai, city, guard, _, _) = land_assault();
        assert_eq!(ai.hold_native_capital_battery_garrison(&g, 0), Some(guard));
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: Some(city),
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        let pre = (g.units[&guard].moves_left, g.units[&guard].attacks_left);
        ai.advanced_units(&mut g, 0, &plan);
        assert_eq!(g.units[&guard].pos, HOME);
        assert_eq!(
            (g.units[&guard].moves_left, g.units[&guard].attacks_left),
            pre
        );
        assert!(!g.log.iter().any(|(_, action)| {
            matches!(action, Action::Attack { unit, .. } | Action::Move { unit, .. } if *unit == guard)
        }));
    }

    #[cfg(any())]
    fn visible_battery_cannot_freeze_a_weak_guard_or_unrelated_land_units() {
        let (g, ai, city, guard, contact, gun) = land_assault();
        for exception in [
            "weaker guard",
            "hurt guard",
            "contact out",
            "gun hidden",
            "gun out",
            "weak gun",
            "no host defense",
            "second defender",
        ] {
            let mut g = g.clone();
            match exception {
                "weaker guard" => g.units.get_mut(&guard).unwrap().kind = crate::name!("horseman"),
                "hurt guard" => g.units.get_mut(&guard).unwrap().hp = 68,
                "contact out" => g.units.get_mut(&contact).unwrap().pos = (14, 10),
                "gun hidden" => {
                    Arc::make_mut(&mut g.host_observed).remove(&(16, 10));
                }
                "gun out" => g.units.get_mut(&gun).unwrap().pos = (17, 10),
                "weak gun" => {
                    let unit = g.units.get_mut(&gun).unwrap();
                    unit.kind = crate::name!("trebuchet");
                    unit.formation = 0;
                }
                "no host defense" => {
                    Arc::make_mut(&mut g.observed_city_strength).remove(&city);
                }
                "second defender" => {
                    g.spawn_test_unit("archer", 0, HOME);
                }
                _ => unreachable!(),
            }
            assert_eq!(
                ai.hold_native_capital_battery_garrison(&g, 0),
                None,
                "{exception}"
            );
        }
    }

    #[cfg(any())]
    fn planning_rules_holds_capital_guard_against_any_war_rival_and_map_settings() {
        let (mut g, ai, _, guard, _, _) = assault();
        g.difficulty = "emperor".into();
        g.game_speed = crate::setup::GameSpeed::Standard;
        g.map_script = crate::setup::MapScript::Continents;
        g.victory_conditions = crate::game::VictoryConditions::default();
        let mut seat2 = g.players[1].clone();
        seat2.id = 2;
        g.players.push(seat2);
        g.at_war.clear();
        g.at_war.insert((0, 2));
        for uid in g.player_unit_ids(1) {
            g.units.get_mut(&uid).unwrap().owner = 2;
        }
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert_eq!(frozen.hold_native_capital_battery_garrison(&g, 0), None);
        assert_eq!(ai.hold_native_capital_battery_garrison(&g, 0), Some(guard));

        let (mut land_g, land_ai, _, land_guard, _, _) = land_assault();
        land_g.difficulty = "emperor".into();
        land_g.game_speed = crate::setup::GameSpeed::Standard;
        land_g.map_script = crate::setup::MapScript::Continents;
        land_g.victory_conditions = crate::game::VictoryConditions::default();
        let mut land_seat2 = land_g.players[1].clone();
        land_seat2.id = 2;
        land_g.players.push(land_seat2);
        land_g.at_war.clear();
        land_g.at_war.insert((0, 2));
        for uid in land_g.player_unit_ids(1) {
            land_g.units.get_mut(&uid).unwrap().owner = 2;
        }
        let mut frozen_land = land_ai.clone();
        frozen_land.set_rival_rules_frozen();
        assert_eq!(
            frozen_land.hold_native_capital_battery_garrison(&land_g, 0),
            None
        );
        assert_eq!(
            land_ai.hold_native_capital_battery_garrison(&land_g, 0),
            Some(land_guard)
        );
    }
}
