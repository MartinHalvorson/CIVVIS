use super::*;
use crate::game::{install_test_district, ObservedPublicEmpireStats};
use std::sync::Arc;

const FAITH: &str = "Our Faith";

/// Eight majors on a Large map with no Barbarians. Ours follow our faith from
/// two cities with a Temple, the Holy City `far` and `near`, which stands
/// close to the rivals' cities.
fn board() -> (Game, u32, u32) {
    let mut game = Game::new_full(8, 84, 54, 12_792, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let far = game.found_city_for(0, (4, 4), None);
    let near = game.found_city_for(0, (4, 24), None);
    for pid in 1..8 {
        let city = game.found_city_for(pid, (4 + pid as i32 * 5, 34), None);
        let city = game.cities.get_mut(&city).unwrap();
        city.pressure.insert("Rival Faith".to_string(), 1_000.0);
    }
    game.current = 0;
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some(FAITH.to_string());
    game.players[0].religion_beliefs = vec![crate::name!("tithe"), crate::name!("work_ethic")];
    game.players[0].holy_city = Some(far);
    for city in [far, near] {
        install_test_district(&mut game, city, "holy_site");
        let city = game.cities.get_mut(&city).unwrap();
        city.buildings = vec![crate::name!("shrine"), crate::name!("temple")];
        city.atheist_pressure = 0.0;
        city.pressure.insert(FAITH.to_string(), 1_000.0);
    }
    game.board_written();
    (game, far, near)
}

fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_fields_apostles();
    ai.enable_engine_faith_price();
    ai
}

fn with_barbarians(game: &Game) -> Game {
    let mut game = game.clone();
    game.barb_pid = Some(8);
    game
}

fn bought(game: &Game, kind: &str) -> Vec<Pos> {
    game.player_unit_ids(0)
        .into_iter()
        .filter(|unit| game.units[unit].kind == kind)
        .map(|unit| game.units[&unit].pos)
        .collect()
}

#[test]
fn an_apostle_takes_missionary_zeal_before_holy_order() {
    let (mut game, far, _) = board();
    let uid = game.spawn_unit("apostle", 0, game.cities[&far].pos);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.to_string());
    unit.moves_left = 2.0;
    let mut with_barbs = with_barbarians(&game);

    assert!(seat().advanced_religious_step(&mut game, 0, uid, true));
    let beliefs = &game.players[0].religion_beliefs;
    assert!(beliefs.contains(&crate::name!("missionary_zeal")));
    assert!(!beliefs.contains(&crate::name!("holy_order")));

    seat().advanced_religious_step(&mut with_barbs, 0, uid, true);
    let beliefs = &with_barbs.players[0].religion_beliefs;
    assert!(
        beliefs.contains(&crate::name!("holy_order")),
        "another board keeps Holy Order first: {beliefs:?}"
    );
}

/// The bank covers a Missionary and not an Apostle: the Missionary is bought,
/// and in the city beside the rivals instead of the Holy City.
#[test]
fn a_missionary_is_bought_beside_the_work_while_the_apostle_is_out_of_reach() {
    let (mut game, far, near) = board();
    let ai = seat();
    let apostle = ai.religion_seat_apostle_price(&game, 0, FAITH).unwrap();
    let missionary = game
        .unit_purchase_cost(0, near, "missionary", "faith")
        .unwrap();
    assert!(missionary < 0.6 * apostle);
    game.players[0].faith = apostle - 1.0;
    let mut with_barbs = with_barbarians(&game);

    seat().religious_spending(&mut game, 0, true);
    let site = bought(&game, "missionary");
    assert_eq!(site.len(), 1);
    assert!(
        game.wdist(site[0], game.cities[&near].pos) < game.wdist(site[0], game.cities[&far].pos)
    );

    seat().religious_spending(&mut with_barbs, 0, true);
    assert!(
        bought(&with_barbs, "missionary").is_empty(),
        "another board saves for the Apostle"
    );
}

#[test]
fn at_the_cap_the_bank_is_saved_and_a_converted_neighbour_draws_nobody() {
    let (mut game, far, near) = board();
    let ai = seat();
    assert!(ai.missionaries_outrank_the_apostle_fund(&game, 2, 3));
    assert!(!ai.missionaries_outrank_the_apostle_fund(&game, 3, 3));
    assert!(!ai.missionaries_outrank_the_apostle_fund(&with_barbarians(&game), 2, 3));

    let mut cities = [far, near];
    ai.buy_spreaders_beside_the_work(&with_barbarians(&game), 0, FAITH, &mut cities);
    assert_eq!(cities, [far, near], "another board keeps the order");
    ai.buy_spreaders_beside_the_work(&game, 0, FAITH, &mut cities);
    assert_eq!(cities, [near, far]);

    // Every city follows us but one beside the Holy City.
    for city in game.cities.values_mut() {
        city.pressure.clear();
        city.pressure.insert(FAITH.to_string(), 1_000.0);
    }
    let last = game.found_city_for(1, (12, 4), None);
    let last = game.cities.get_mut(&last).unwrap();
    last.pressure.clear();
    last.pressure.insert("Rival Faith".to_string(), 1_000.0);
    game.board_written();
    ai.buy_spreaders_beside_the_work(&game, 0, FAITH, &mut cities);
    assert_eq!(cities, [far, near]);
}

#[test]
fn match_point_buffered_neighbour_yields_purchase_order_to_distant_holdout_while_thin_majority_stays(
) {
    let (mut game, far, near) = board();
    let ai = seat();

    // Convert majors 1..=6, leaving major 7 near `near` `(4, 24)` as the sole
    // unconverted holdout. First give major 1 a thin 2-of-3 majority with one
    // non-following city at `(10, 4)` beside `far`: thin majorities stay in
    // the purchase target set so fragile majorities do not slip.
    for cid in game.cities.keys().copied().collect::<Vec<_>>() {
        let owner = game.cities[&cid].owner;
        if (1..=6).contains(&owner) {
            let city = game.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.pressure.insert(FAITH.to_string(), 1_000.0);
        }
    }
    let second_converted = game.found_city_for(1, (18, 8), None);
    game.cities
        .get_mut(&second_converted)
        .unwrap()
        .pressure
        .insert(FAITH.to_string(), 1_000.0);
    let minority_near_holy_city = game.found_city_for(1, (10, 4), None);
    game.cities
        .get_mut(&minority_near_holy_city)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);
    game.board_written();

    let mut thin_cities = [far, near];
    ai.buy_spreaders_beside_the_work(&game, 0, FAITH, &mut thin_cities);
    assert_eq!(
        thin_cities,
        [far, near],
        "thin 2-of-3 converted neighbour stays eligible for nearby reinforcement"
    );

    // Widen major 1 to a buffered 4-of-5 majority (`4 >= 5 / 2 + 2`): its
    // leftover minority city at `(10, 4)` no longer pulls match-point purchases
    // back from unconverted major 7 near `near`.
    for pos in [(24, 8), (30, 8)] {
        let extra = game.found_city_for(1, pos, None);
        game.cities
            .get_mut(&extra)
            .unwrap()
            .pressure
            .insert(FAITH.to_string(), 1_000.0);
    }
    game.board_written();
    let mut buffered_cities = [far, near];
    ai.buy_spreaders_beside_the_work(&game, 0, FAITH, &mut buffered_cities);
    assert_eq!(
        buffered_cities,
        [near, far],
        "buffered 4-of-5 neighbour yields match-point purchase order to unconverted holdout major 7"
    );

    // When major 7's only seen border city flips to our faith while its public
    // city count (5) keeps it unconverted, purchases still spawn at `near`
    // beside major 7's frontier.
    for cid in game.player_city_ids(7) {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert(FAITH.to_string(), 1_000.0);
    }
    Arc::make_mut(&mut game.observed_public_empire_stats).insert(
        7,
        ObservedPublicEmpireStats {
            city_count: Some(5),
            ..Default::default()
        },
    );
    Arc::make_mut(&mut game.observed_majority_religion).insert(7, "Rival Faith".to_string());
    game.board_written();
    let mut frontier_cities = [far, near];
    ai.buy_spreaders_beside_the_work(&game, 0, FAITH, &mut frontier_cities);
    assert_eq!(frontier_cities, [near, far]);

    // Frozen rivals and Barbarian boards preserve pre-existing order.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let mut frozen_cities = [far, near];
    frozen.buy_spreaders_beside_the_work(&game, 0, FAITH, &mut frozen_cities);
    assert_eq!(frozen_cities, [far, near]);
}
