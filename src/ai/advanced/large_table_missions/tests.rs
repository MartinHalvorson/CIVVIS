use super::*;
use crate::game::install_test_district;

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

/// Seven rival cities are in sight, so four Missionaries are the corps. The
/// public totals say 63 more stand out of sight, and the corps grows until a
/// Temple stands.
#[test]
fn the_missionary_cap_counts_the_cities_out_of_sight() {
    let (mut game, far, near) = board();
    for city in [far, near] {
        let city = game.cities.get_mut(&city).unwrap();
        city.buildings = vec![crate::name!("shrine")];
    }
    for x in 0..4 {
        let uid = game.spawn_unit("missionary", 0, (10 + 2 * x, 14));
        game.units.get_mut(&uid).unwrap().religion = Some(FAITH.to_string());
    }
    game.players[0].faith = 600.0;
    game.board_written();
    let mut told = game.clone();
    for pid in 1..8 {
        std::sync::Arc::make_mut(&mut told.observed_public_empire_stats).insert(
            pid,
            crate::game::ObservedPublicEmpireStats {
                city_count: Some(10),
                ..Default::default()
            },
        );
    }
    let mut elsewhere = with_barbarians(&told);
    let ai = seat();
    assert_eq!(ai.cities_owed_out_of_sight(&told, 0), 70);
    let mut sells_apostles = told.clone();
    let city = sells_apostles.cities.get_mut(&near).unwrap();
    city.buildings.push(crate::name!("temple"));
    sells_apostles.board_written();
    assert_eq!(ai.cities_owed_out_of_sight(&sells_apostles, 0), 0);

    seat().religious_spending(&mut game, 0, true);
    assert_eq!(
        bought(&game, "missionary").len(),
        4,
        "every city is in sight"
    );
    seat().religious_spending(&mut told, 0, true);
    assert_eq!(bought(&told, "missionary").len(), 5);
    seat().religious_spending(&mut elsewhere, 0, true);
    assert_eq!(
        bought(&elsewhere, "missionary").len(),
        4,
        "another board counts what it sees"
    );
}
