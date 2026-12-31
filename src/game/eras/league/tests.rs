//! The same early choices on a controlled city with and without BBG.
use super::*;

const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];
const HOME: Pos = (8, 8);

fn board(base_ruleset: BaseRuleset, speed: &str) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        speed: speed.into(),
        randomize_civs: true,
        civs: vec!["LEADER_TRAJAN".into(), "LEADER_CLEOPATRA".into()],
        seat_cheat_levels: [(0, 0), (1, 0)].into_iter().collect(),
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 59011, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let city = g.found_city_for(0, HOME, None);
    g.world_era = 1;
    (g, city)
}

fn dedicate(g: &mut Game, age: &str, dedication: &str) {
    g.players[0].age = age.into();
    g.players[0].dedication_choices = 1;
    g.do_choose_dedication(0, dedication).unwrap();
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-8,
        "got {actual}, wanted {expected}"
    );
}

#[test]
fn pen_counts_working_specialty_districts_and_leaves_other_ages_alone() {
    for rules in RULES {
        let (mut g, id) = board(rules, "online");
        let campus = install_test_district(&mut g, id, "campus");
        install_test_district(&mut g, id, "ikanda");
        install_test_district(&mut g, id, "aqueduct");
        for pillaged in [false, true] {
            g.map.tiles.get_mut(&campus).unwrap().pillaged = pillaged;
            let n = if pillaged { 1.0 } else { 2.0 };
            for (age, active) in [
                ("golden", true),
                ("heroic", true),
                ("normal", false),
                ("dark", false),
            ] {
                let mut x = g.clone();
                x.players[0].age = age.into();
                let before = x.city_yields_model(id);
                dedicate(&mut x, age, "pen_brush_and_voice");
                let after = x.city_yields_model(id);
                let amount = if active {
                    n * x.amenity_yield_mult(&x.cities[&id])
                } else {
                    0.0
                };
                let extra = if rules.uses_bbg() { amount } else { 0.0 };
                close(after.culture - before.culture, amount + extra);
                close(after.gold - before.gold, extra);
                close(after.production, before.production);
            }
        }
    }
}

#[test]
fn drums_counts_the_encampment_and_each_working_building_once() {
    for rules in RULES {
        for (district, first) in [
            ("encampment", "barracks"),
            ("ikanda", "stable"),
            ("encampment", "basilikoi_paides"),
            ("encampment", "ordu"),
        ] {
            let (mut g, id) = board(rules, "online");
            install_test_district(&mut g, id, district);
            let city = g.cities.get_mut(&id).unwrap();
            for name in [first, "armory", "military_academy"] {
                city.buildings.push(Name::new(name));
            }
            for (age, active) in [("golden", true), ("heroic", true), ("normal", false)] {
                let mut x = g.clone();
                x.players[0].age = age.into();
                for expected in [4.0, 3.0, 0.0] {
                    let city = x.cities.get_mut(&id).unwrap();
                    if expected == 3.0 {
                        city.pillaged_buildings.insert(crate::name!("armory"));
                    } else if expected == 0.0 {
                        city.encampment_pillaged = true;
                    }
                    let before = x.city_yields_model(id);
                    let mut chosen = x.clone();
                    dedicate(&mut chosen, age, RELIGIOUS);
                    let after = chosen.city_yields_model(id);
                    let gain = if active && rules.uses_bbg() {
                        expected * x.amenity_yield_mult(&x.cities[&id])
                    } else {
                        0.0
                    };
                    close(after.production - before.production, gain);
                    close(after.culture, before.culture);
                    close(after.gold, before.gold);
                }
            }
        }
    }
}

#[test]
fn drums_only_hastens_military_orders_including_support() {
    for rules in RULES {
        let (mut g, id) = board(rules, "online");
        let rate = |g: &Game, unit: &str| {
            g.item_prod_mult(
                0,
                id,
                Some(&Item::Unit {
                    unit: Name::new(unit),
                }),
            )
        };
        let before = g.clone();
        dedicate(&mut g, "golden", RELIGIOUS);
        for (unit, eligible) in [
            ("warrior", true),
            ("galley", true),
            ("observation_balloon", true),
            ("builder", false),
            ("settler", false),
            ("missionary", false),
        ] {
            let bonus = if eligible && rules.uses_bbg() {
                0.15
            } else {
                0.0
            };
            close(rate(&g, unit) - rate(&before, unit), bonus);
        }
        g.players[0].age = "normal".into();
        close(rate(&g, "warrior"), rate(&before, "warrior"));
    }
}

#[test]
fn drums_imports_are_flat_and_wait_for_each_reveal() {
    let resources = [
        crate::name!("horses"),
        crate::name!("iron"),
        crate::name!("niter"),
        crate::name!("coal"),
    ];
    for rules in RULES {
        let (mut g, _) = board(rules, "online");
        g.players[0].techs.insert(crate::name!("animal_husbandry"));
        dedicate(&mut g, "heroic", RELIGIOUS);
        // The league gives every player one Niter and one Coal beside the drums.
        let (two, one) = if rules.uses_bbg() {
            (2.0, 1.0)
        } else {
            (0.0, 0.0)
        };
        for expected in [[two, 0.0, 0.0, 0.0], [two, two, two + one, one]] {
            let rates = g.modeled_strategic_resource_rates_batch(0, &resources);
            let before = resources.map(|r| g.strategic_stockpile(0, r));
            for (i, r) in resources.iter().enumerate() {
                close(g.strategic_resource_rate(0, r.as_str()), expected[i]);
                assert_eq!(rates[i], (*r, expected[i]));
            }
            g.process_strategic_resources(0);
            for (i, r) in resources.iter().enumerate() {
                close(g.strategic_stockpile(0, *r) - before[i], expected[i]);
            }
            for tech in [
                "bronze_working",
                "military_engineering",
                "industrialization",
            ] {
                g.players[0].techs.insert(Name::new(tech));
            }
        }
        g.players[0].age = "dark".into();
        close(g.strategic_resource_rate(0, "horses"), 0.0);
    }
}

#[test]
fn only_stock_exodus_pays_prophet_points_movement_and_spread_charges() {
    for rules in RULES {
        let (mut g, _) = board(rules, "online");
        let prophet = |x: &Game| {
            x.great_person_points_per_turn(0)
                .get("prophet")
                .copied()
                .unwrap_or_default()
        };
        let before = prophet(&g);
        dedicate(&mut g, "golden", RELIGIOUS);
        let more = if rules.uses_bbg() { 0 } else { 2 };
        close(prophet(&g) - before, f64::from(2 * more));
        for kind in ["missionary", "apostle", "inquisitor"] {
            let id = g.spawn_unit(kind, 0, HOME);
            close(
                g.unit_base_max_moves(id),
                g.rules.units[kind].moves + f64::from(more),
            );
            assert_eq!(g.units[&id].charges, g.rules.units[kind].charges + more);
        }
    }
}

#[test]
fn a_kill_credits_only_the_dedicated_killer_at_the_selected_speed() {
    for rules in RULES {
        for (speed, fraction) in [("online", 0.4), ("standard", 0.8)] {
            let (mut g, _) = board(rules, speed);
            let a = g.spawn_unit("warrior", 0, HOME);
            let b = g.spawn_unit("warrior", 1, (9, 8));
            let (attacker, defeated) = (g.units[&a].clone(), g.units[&b].clone());
            dedicate(&mut g, "golden", RELIGIOUS);
            let before = g.players[0].civic_overflow;
            let amount = if rules.uses_bbg() {
                (g.rules.units["warrior"].strength * fraction).floor()
            } else {
                0.0
            };
            g.kill_rewards(&attacker, &defeated);
            close(g.players[0].civic_overflow - before, amount);
            g.kill_rewards(&defeated, &attacker);
            close(g.players[1].civic_overflow, 0.0);
            g.players[0].age = "normal".into();
            g.kill_rewards(&attacker, &defeated);
            close(g.players[0].civic_overflow - before, amount);
        }
    }
}
