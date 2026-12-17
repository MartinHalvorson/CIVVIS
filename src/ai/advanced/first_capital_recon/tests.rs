//! Production-order regressions for the early Domination land eye.
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn board_with_enemy(enemy: Pos) -> (Game, StrategicPlan) {
    let mut g = Game::new_full(2, 48, 30, 50_541, 250, 0, false);
    g.players[0].civ = "Macedon".to_string();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for pos in [(8, 8), (15, 8), (22, 8)] {
        g.found_city_for(0, pos, None);
    }
    g.found_city_for(1, enemy, None);
    g.players[0].explored.clear();
    for city in g.cities.values_mut() {
        city.pop = 5;
        city.queue.clear();
    }
    g.spawn_test_unit("scout", 0, (9, 8));
    for pos in [(8, 8), (15, 8), (22, 8)] {
        g.spawn_test_unit("warrior", 0, pos);
    }
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 20.0;
    g.players[0]
        .techs
        .extend([crate::name!("pottery"), crate::name!("writing")]);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 25;
    g.current = 0;
    g.at_war.clear();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, plan)
}

fn board() -> (Game, StrategicPlan) {
    board_with_enemy((30, 20))
}

fn seat(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.skip_opening_book();
    ai.enable_recon_replacement();
    if on {
        ai.enable_land_recon_before_the_first_capital();
    }
    ai
}

fn queued_scouts(g: &Game) -> usize {
    g.cities
        .values()
        .filter(|c| c.owner == 0)
        .filter(|c| {
            c.queue.iter().any(|i| {
        matches!(i, Item::Unit { unit } if g.rules.units[unit].promotion_class == "recon")
    })
        })
        .count()
}

#[test]
fn the_early_land_claim_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("land-recon-before-the-first-capital", |ai| {
        ai.land_recon_before_the_first_capital
    });
}

fn campus_competition() -> (Game, StrategicPlan, u32) {
    let (mut g, plan) = board();
    let capital = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| g.cities[cid].is_capital)
        .unwrap();
    for c in g.cities.values_mut() {
        c.buildings.push(crate::name!("granary"));
        if c.owner == 0 && c.id != capital {
            c.queue.push(Item::Building {
                building: crate::name!("monument"),
            });
        }
    }
    g.spawn_test_unit("settler", 0, (12, 10));
    for u in g.units.values_mut() {
        u.moves_left = 0.0;
    }
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    (g, plan, capital)
}

#[test]
fn the_claimed_scout_survives_the_governors_first_zero_investment_frame() {
    let (mut base, plan, capital) = campus_competition();
    let production = base.city_yields(capital).production;
    std::sync::Arc::make_mut(&mut base.observed_city_yield_adjustments)
        .get_mut(&capital)
        .unwrap()
        .production += 1.0 - production;
    let scout = Item::Unit {
        unit: crate::name!("scout"),
    };
    for on in [false, true] {
        let mut g = base.clone();
        let mut ai = seat(on);
        g.apply(
            0,
            &Action::Produce {
                city: capital,
                item: scout.clone(),
            },
        )
        .unwrap();
        assert_eq!(g.item_invested_production(capital, &scout), 0.0);
        ai.advanced_production(&mut g, 0, &plan, false);
        assert_eq!(
            g.cities[&capital].queue.first() == Some(&scout),
            on,
            "the on arm must retain the Scout the off arm overwrites"
        );
    }
}

#[test]
fn the_next_expansion_settler_waits_for_the_missing_second_land_eye() {
    let (mut base, mut plan, capital) = campus_competition();
    plan.desired_cities = 6;
    base.players[0]
        .explored
        .extend(base.map.tiles.keys().copied().filter(|(x, _)| *x < 25));
    let production = base.city_yields(capital).production;
    std::sync::Arc::make_mut(&mut base.observed_city_yield_adjustments)
        .get_mut(&capital)
        .unwrap()
        .production += 5.0 - production;
    for cid in base.player_city_ids(0) {
        if cid != capital {
            base.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
                building: crate::name!("walls"),
            }];
        }
    }
    assert!(seat(false).base.has_practical_settle_site(&base, 0));
    let scout = Item::Unit {
        unit: crate::name!("scout"),
    };
    for on in [false, true] {
        let mut g = base.clone();
        let mut ai = seat(on);
        ai.enable_early_settler_floor();
        g.apply(
            0,
            &Action::Produce {
                city: capital,
                item: scout.clone(),
            },
        )
        .unwrap();
        assert!(AdvancedAi::early_settler_may_displace(&g, 0, capital));
        ai.claim_early_settler_floor(&mut g, 0, &plan);
        assert_eq!(g.cities[&capital].queue.first() == Some(&scout), on);
    }
}

#[test]
fn routine_capital_claims_wait_for_the_missing_second_land_eye() {
    for claim in ["monument", "campus"] {
        let (mut base, plan, capital) = campus_competition();
        let production = base.city_yields(capital).production;
        std::sync::Arc::make_mut(&mut base.observed_city_yield_adjustments)
            .get_mut(&capital)
            .unwrap()
            .production += 8.0 - production;
        for cid in base.player_city_ids(0) {
            if cid != capital {
                base.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
                    building: crate::name!("walls"),
                }];
            }
        }
        let scout = Item::Unit {
            unit: crate::name!("scout"),
        };
        for on in [false, true] {
            let mut g = base.clone();
            let mut ai = seat(on);
            ai.enable_capital_monument_after_the_second_city();
            assert!(ai.capital_monument_item(&g, 0, capital, &plan).is_some());
            assert!(BasicAi::first_campus_item(&g, 0, capital).is_some());
            g.apply(
                0,
                &Action::Produce {
                    city: capital,
                    item: scout.clone(),
                },
            )
            .unwrap();
            if claim == "monument" {
                ai.claim_capital_monument(&mut g, 0, &plan);
            } else {
                ai.claim_free_slot_campus(&mut g, 0, &plan);
            }
            assert_eq!(
                g.cities[&capital].queue.first() == Some(&scout),
                on,
                "{claim}"
            );
        }
    }
}

#[test]
fn the_real_turn_leaves_a_second_land_eye_in_the_arm() {
    let (base, _, _) = campus_competition();
    let mut arms = Vec::new();
    for on in [false, true] {
        let mut g = base.clone();
        let mut ai = seat(on);
        ai.enable_capital_campus_before_the_plaza();
        ai.take_turn(&mut g, 0);
        let fielded = g
            .units
            .values()
            .filter(|u| u.owner == 0 && g.rules.units[&u.kind].promotion_class == "recon")
            .count();
        arms.push(fielded + queued_scouts(&g));
    }
    assert_eq!(
        arms,
        vec![1, 2],
        "the whole turn must preserve the new Scout, not just log an overwritten order"
    );
}
