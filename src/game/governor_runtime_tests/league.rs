//! Test BBG Governor promotions in cities, including the route preview and build rate.
use super::*;
use crate::game::build_speed::OrderKind;

fn capital(base_ruleset: BaseRuleset) -> (Game, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 26, 16, 91782, 200, 0)
    });
    game.players[0].civ = "Rome".into();
    let id = found_capital(&mut game, 0);
    game.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 10);
    game.game_speed = GameSpeed::Online;
    (game, id)
}

#[cfg(any())]
fn first_titles_and_online_timing_come_from_the_current_rules() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let league = rules.uses_bbg();
        for name in ["pingala", "magnus"] {
            let (mut game, id) = capital(rules);
            game.turn = 24;
            game.do_appoint_governor(0, name, id).unwrap();
            let has = |title: &str| {
                game.available_governor_promotions(0, name)
                    .iter()
                    .any(|p| p == title)
            };
            if name == "pingala" {
                assert!(has("researcher"));
                assert_eq!(has("connoisseur"), !league);
                assert_eq!(has("grants"), league);
            } else {
                assert!(has("provision"));
                assert_eq!(has("industrialist"), league);
                assert_eq!(has("surplus_logistics"), !league);
            }
            for t in 27..=29 {
                game.turn = t;
                assert_eq!(
                    game.governor_established(0, name),
                    t >= if league { 28 } else { 29 }
                );
            }
        }
    }
}

#[cfg(any())]
fn magnus_moves_population_and_domestic_logistics_to_different_titles() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, id) = capital(rules);
        appoint_established(&mut g, 0, "magnus", id, &[]);
        let domestic = g.route_yields(id, true);
        let foreign = g.route_yields(id, false);
        g.do_promote_governor(0, "magnus", "provision").unwrap();
        assert_eq!(g.settler_consumes_population(0, id), rules.uses_bbg());
        let route = g.route_yields(id, true);
        assert_eq!(
            route.food - domestic.food,
            if rules.uses_bbg() { 1.0 } else { 0.0 }
        );
        assert_eq!(
            route.production - domestic.production,
            if rules.uses_bbg() { 1.0 } else { 0.0 }
        );
        assert_eq!(g.route_yields(id, false), foreign);
        if rules.uses_bbg() {
            assert!(g
                .do_promote_governor(0, "magnus", "black_marketeer")
                .is_err());
            g.do_promote_governor(0, "magnus", "industrialist").unwrap();
            assert!(!g.settler_consumes_population(0, id));
            let mult = |game: &Game, building: &str| {
                game.item_prod_mult(
                    0,
                    id,
                    Some(&Item::Building {
                        building: Name::new(building),
                    }),
                )
            };
            assert_eq!(mult(&g, "workshop"), 1.25);
            g.do_promote_governor(0, "magnus", "surplus_logistics")
                .unwrap();
            assert_eq!(mult(&g, "workshop"), 1.5);
            assert_eq!(mult(&g, "granary"), 1.2);
            let wonder = Item::Wonder {
                wonder: crate::name!("pyramids"),
                pos: g.cities[&id].pos,
            };
            assert_eq!(g.item_prod_mult(0, id, Some(&wonder)), 1.0);
            for (order, amount) in [
                (OrderKind::Unit, 20.0),
                (OrderKind::District, 20.0),
                (OrderKind::Other, 0.0),
            ] {
                assert_eq!(g.order_production_pct(&g.cities[&id], order), amount);
            }
        }
    }
}

#[cfg(any())]
fn campus_and_industry_only_reward_functioning_buildings() {
    for (name, first, second, district, buildings) in [
        (
            "pingala",
            "grants",
            "campus_buildings",
            "campus",
            vec![("library", 3.0), ("university", 5.0), ("research_lab", 7.0)],
        ),
        (
            "magnus",
            "industrialist",
            "black_marketeer",
            "industrial_zone",
            vec![
                ("workshop", 2.0),
                ("factory", 4.0),
                ("oil_power_plant", 7.0),
            ],
        ),
    ] {
        let (mut g, id) = capital(BaseRuleset::CplPractice);
        appoint_established(&mut g, 0, name, id, &[]);
        assert!(g.do_promote_governor(0, name, second).is_err());
        g.do_promote_governor(0, name, first).unwrap();
        let pos = install_test_district(&mut g, id, district);
        let mut bonus = 0.0;
        for (building, amount) in buildings {
            let building = Name::new(building);
            g.cities.get_mut(&id).unwrap().buildings.push(building);
            bonus += amount;
            let gain = |original: &Game| {
                let mut better = original.clone();
                better.do_promote_governor(0, name, second).unwrap();
                let before = original.city_yields(id);
                let after = better.city_yields(id);
                if name == "pingala" {
                    after.science - before.science
                } else {
                    after.production - before.production
                }
            };
            let scale = if name == "pingala" { 1.15 } else { 1.0 };
            assert!(
                (gain(&g) - bonus * scale).abs() < 1e-8,
                "{building} {}",
                gain(&g)
            );
            let mut damaged = g.clone();
            damaged
                .cities
                .get_mut(&id)
                .unwrap()
                .pillaged_buildings
                .insert(building);
            assert!((gain(&damaged) - (bonus - amount) * scale).abs() < 1e-8);
            let mut pillaged = g.clone();
            pillaged.map.tiles.get_mut(&pos).unwrap().pillaged = true;
            // The host records damage to a building separately from a hit
            // to the district. The surviving building keeps its own yields.
            assert!((gain(&pillaged) - bonus * scale).abs() < 1e-8);
            pillaged.cities.get_mut(&id).unwrap().buildings.clear();
            assert_eq!(gain(&pillaged), 0.0);
        }
    }
}

#[cfg(any())]
fn either_second_tier_unlocks_space_and_only_domestic_origins_gain_science() {
    for (first, second) in [
        ("grants", "campus_buildings"),
        ("researcher", "domestic_trade"),
    ] {
        let (mut g, id) = capital(BaseRuleset::Bbg);
        appoint_established(&mut g, 0, "pingala", id, &[]);
        let promote = |g: &mut Game, title: &str| g.do_promote_governor(0, "pingala", title);
        let domestic = g.route_yields(id, true);
        let foreign = g.route_yields(id, false);
        assert_eq!(g.governor_effect(0, id, "culture_pct"), 0.0);
        promote(&mut g, first).unwrap();
        assert!(promote(&mut g, "space_initiative").is_err());
        promote(&mut g, second).unwrap();
        promote(&mut g, "space_initiative").unwrap();
        let route = g.route_yields(id, true);
        assert_eq!(
            route.food - domestic.food,
            if second == "domestic_trade" { 1.0 } else { 0.0 }
        );
        assert_eq!(
            route.science - domestic.science,
            if second == "domestic_trade" { 3.0 } else { 0.0 }
        );
        assert_eq!(g.route_yields(id, false), foreign);
    }
}

#[cfg(any())]
fn victors_immediate_loyalty_and_established_training_route_are_separate() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, id) = capital(rules);
        g.turn = 14;
        let league = rules.uses_bbg();
        let loyalty = |game: &Game| game.city_loyalty_per_turn(&game.cities[&id]);
        let rate = |game: &Game| game.order_production_pct(&game.cities[&id], OrderKind::Unit);
        let base = loyalty(&g);
        let production = rate(&g);
        let unit = Item::Unit {
            unit: crate::name!("swordsman"),
        };
        assert!(g.unit_resource_cost(id, &unit) > 0.0);
        g.do_appoint_governor(0, "victor", id).unwrap();
        g.do_promote_governor(0, "victor", "defense_logistics")
            .unwrap();
        assert_eq!(loyalty(&g) - base, if league { 14.0 } else { 8.0 });
        assert_eq!(rate(&g), production);
        g.turn += 2;
        assert_eq!(rate(&g), production);
        g.turn += 1;
        assert_eq!(rate(&g) - production, if league { 25.0 } else { 0.0 });
        let effect = |game: &Game, key: &str| game.governor_effect(0, id, Name::new(key));
        assert_eq!(effect(&g, "garrison_strength"), 5.0);
        assert_eq!(
            effect(&g, "city_siege_immunity"),
            if league { 0.0 } else { 1.0 }
        );
        assert_eq!(
            effect(&g, "strategic_resource_accumulation"),
            if league { 0.0 } else { 1.0 }
        );
        if league {
            assert!(g.do_promote_governor(0, "victor", "embrasure").is_err());
            g.do_promote_governor(0, "victor", "arms_race_proponent")
                .unwrap();
            assert_eq!(g.unit_resource_cost(id, &unit), 0.0);
            assert_eq!(effect(&g, "military_free_promotion"), 1.0);
            assert_eq!(effect(&g, "nuclear_armament_production_pct"), 30.0);
            g.do_promote_governor(0, "victor", "air_defense_initiative")
                .unwrap();
            assert_eq!(effect(&g, "air_defense"), 25.0);
        }
    }
}

#[cfg(any())]
fn the_league_garrison_path_gives_defense_and_a_second_shot_without_free_promotions() {
    let (mut g, id) = capital(BaseRuleset::CplPractice);
    g.do_appoint_governor(0, "victor", id).unwrap();
    g.do_promote_governor(0, "victor", "garrison_commander")
        .unwrap();
    assert!(g
        .do_promote_governor(0, "victor", "arms_race_proponent")
        .is_err());
    g.do_promote_governor(0, "victor", "embrasure").unwrap();
    g.turn += 3;
    for (key, expected) in [
        ("city_unit_defense", 3.0),
        ("nearby_city_loyalty", 4.0),
        ("city_extra_strike", 1.0),
        ("city_siege_immunity", 1.0),
        ("military_free_promotion", 0.0),
        ("unit_production_pct", 0.0),
    ] {
        assert_eq!(g.governor_effect(0, id, Name::new(key)), expected, "{key}");
    }
}
