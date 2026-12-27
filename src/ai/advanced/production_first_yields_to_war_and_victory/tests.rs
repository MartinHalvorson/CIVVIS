use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::install_test_district;

fn science_seat_with_production_first(yield_gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_production_first();
    if yield_gene {
        ai.enable_production_first_yields_to_war_and_victory();
    }
    ai
}

fn industrial_test_empire(seed: u64) -> (Game, Vec<u32>) {
    let (mut game, ranked) = producer_empire("PRODFIRSTYIELD", seed, 2);
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    game.players[0].techs.insert(crate::name!("construction"));
    for cid in &ranked[..2] {
        install_test_district(&mut game, *cid, "industrial_zone");
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
    }
    (game, ranked)
}

#[test]
fn war_pauses_production_first_queues_and_tech_when_armed() {
    let (mut game, ranked) = industrial_test_empire(11);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    game.board_written();
    assert!(game.at_war_with_a_major(0), "fixture: at war with a major");

    let off = science_seat_with_production_first(false);
    let on = science_seat_with_production_first(true);
    let plan = on.assess(&game, 0);

    // Off: production-first still claims empty non-threatened cities during war.
    let mut off_game = game.clone();
    off.claim_production_first_queues(&mut off_game, 0, &plan);
    assert!(
        ranked
            .iter()
            .any(|cid| !off_game.cities[cid].queue.is_empty()),
        "baseline production-first claims queues even at major war"
    );
    assert!(!off.production_first_tech_yields(&game, 0, &plan));

    // On: production-first pauses during active major war so military defense
    // and wartime modernization keep full priority.
    let mut on_game = game.clone();
    on.claim_production_first_queues(&mut on_game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| on_game.cities[cid].queue.is_empty()),
        "armed gene pauses production-first queues during active major war"
    );
    assert!(on.production_first_tech_yields(&game, 0, &plan));
}

#[test]
fn spaceport_city_is_spared_after_rocketry_while_other_cities_still_invest() {
    let (mut game, ranked) = industrial_test_empire(13);
    game.players[0].techs.insert(crate::name!("rocketry"));
    let launch_city = ranked[0];
    install_test_district(&mut game, launch_city, "spaceport");

    let on = science_seat_with_production_first(true);
    let mut plan = on.assess(&game, 0);
    plan.strategy = GrandStrategy::Science;

    assert!(on.production_first_spares_spaceport_city(&game, 0, launch_city));
    assert!(!on.production_first_spares_spaceport_city(&game, 0, ranked[1]));

    on.claim_production_first_queues(&mut game, 0, &plan);
    assert!(
        game.cities[&launch_city].queue.is_empty(),
        "Spaceport city is left open for Space Race launches"
    );
    assert!(
        ranked[1..]
            .iter()
            .any(|cid| !game.cities[cid].queue.is_empty()),
        "Non-Spaceport peacetime cities still benefit from production-first"
    );
}

#[test]
fn statue_celestial_navigation_yields_production_first_tech_goal() {
    let mut game = Game::new_full(2, 40, 24, 913_610, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let mut land: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| {
            game.rules.is_passable(tile) && !game.rules.is_water(tile) && tile.owner_city.is_none()
        })
        .map(|(pos, _)| *pos)
        .collect();
    land.sort();
    let coastal = land
        .into_iter()
        .find(|pos| {
            game.nbrs(*pos).into_iter().any(|next| {
                game.map
                    .get(next)
                    .is_some_and(|tile| game.rules.is_water(tile))
            })
        })
        .expect("fixture: coastal tile");
    game.place_city(0, coastal, None);
    game.turn =
        game.standard_duration(statue_road_takes_celestial_navigation::STATUE_ROAD_FROM_STANDARD);
    game.players[0].techs.insert(crate::name!("construction"));
    game.players[0]
        .techs
        .remove(&crate::name!("celestial_navigation"));

    let mut ai = science_seat_with_production_first(true);
    ai.enable_diplo_seat_statue_harbor_2();
    ai.enable_statue_road_takes_celestial_navigation();
    let mut plan = ai.assess(&game, 0);
    plan.strategy = GrandStrategy::Science;

    assert!(
        ai.statue_road_research_value(&game, 0, "celestial_navigation") > 0.0,
        "fixture: coastal racing seat wants Celestial Navigation for Statue Harbor"
    );
    assert!(
        ai.production_first_tech_yields(&game, 0, &plan),
        "production-first yields its tech goal while Statue Harbor needs Celestial Navigation"
    );

    // Once Celestial Navigation is researched, peacetime production-first resumes.
    game.players[0]
        .techs
        .insert(crate::name!("celestial_navigation"));
    assert!(!ai.production_first_tech_yields(&game, 0, &plan));
}

#[test]
fn off_legacy_and_frozen_rivals_are_exact_noops() {
    let (mut game, ranked) = industrial_test_empire(17);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    game.players[0].techs.insert(crate::name!("rocketry"));
    install_test_district(&mut game, ranked[0], "spaceport");

    let off = science_seat_with_production_first(false);
    let plan = off.assess(&game, 0);
    assert!(!off.production_first_yields_to_war_and_victory);
    assert!(!off.production_first_paused_for_war(&game, 0, &plan));
    assert!(!off.production_first_tech_yields(&game, 0, &plan));
    assert!(!off.production_first_yields_victory_claims_first());
    assert!(!off.production_first_spares_spaceport_city(&game, 0, ranked[0]));

    let mut legacy = AdvancedAi::legacy();
    legacy.enable_production_first_yields_to_war_and_victory();
    assert!(!legacy.production_first_paused_for_war(&game, 0, &plan));
    assert!(!legacy.production_first_tech_yields(&game, 0, &plan));
    assert!(!legacy.production_first_yields_victory_claims_first());
    assert!(!legacy.production_first_spares_spaceport_city(&game, 0, ranked[0]));

    let mut frozen = science_seat_with_production_first(true);
    frozen.set_rival_rules_frozen();
    assert!(!frozen.production_first_paused_for_war(&game, 0, &plan));
    assert!(!frozen.production_first_tech_yields(&game, 0, &plan));
    assert!(!frozen.production_first_yields_victory_claims_first());
    assert!(!frozen.production_first_spares_spaceport_city(&game, 0, ranked[0]));
}
