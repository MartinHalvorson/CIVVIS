use super::*;

const COAL: f64 = 3_280.0;

/// A capital with every technology and civic, and `coal` of Coal, on Standard speed.
fn industrial(coal: f64) -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 91_986, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    game.players[0].civics = game.rules.civics.keys().cloned().collect();
    for (resource, held) in [("coal", coal), ("iron", 50.0), ("uranium", 50.0)] {
        game.players[0]
            .strategic_resources
            .insert(Name::new(resource), held);
    }
    game.players[0]
        .techs
        .remove(&crate::name!("advanced_power_cells"));
    (game, city)
}

/// Six civilizations, the other five without a fire: the seat of the last.
fn with_five_rivals(game: &mut Game) -> usize {
    for _ in 0..5 {
        let id = game.players.len();
        game.players
            .push(Player::new(id, &format!("Rival {id}"), false));
    }
    game.players.len() - 1
}

#[cfg(any())]
fn starting_a_ship_burns_half_a_lump_before_it_exists() {
    let (mut game, city) = industrial(10.0);
    let ironclad = Item::Unit {
        unit: crate::name!("ironclad"),
    };

    assert!(game.commit_unit_resource(0, city, &ironclad));
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 9.0);
    assert_eq!(game.players[0].co2_emissions, 0.0, "half a lump");

    // Going on with it costs nothing more; a second ship makes the lump whole.
    assert!(game.commit_unit_resource(0, city, &ironclad));
    assert_eq!(game.players[0].fuel_burnt[&crate::name!("coal")], 0.5);
    game.cities
        .get_mut(&city)
        .unwrap()
        .strategic_resource_commitments
        .clear();
    assert!(game.commit_unit_resource(0, city, &ironclad));
    assert_eq!(game.players[0].co2_emissions, COAL);
}

#[cfg(any())]
fn a_nuclear_device_and_a_railroad_burn_whole_lumps() {
    let (mut game, city) = industrial(10.0);
    let device = Item::Project {
        project: crate::name!("build_nuclear_device"),
    };
    let uranium = game.unit_resource_cost(city, &device);

    assert!(game.commit_unit_resource(0, city, &device));
    assert_eq!(game.players[0].co2_emissions, uranium * 16.0 * 48.0);

    let before = game.players[0].co2_emissions;
    game.give_off_carbon(0, crate::name!("iron"), 1.0, Burner::Railroad);
    assert_eq!(game.players[0].co2_emissions, before, "Iron is no fuel");
    game.give_off_carbon(0, crate::name!("coal"), 1.0, Burner::Railroad);
    assert_eq!(game.players[0].co2_emissions, before + COAL);
}

#[cfg(any())]
fn only_a_major_civilization_s_fires_count() {
    let (mut game, _) = industrial(10.0);
    game.players[0].is_minor = true;

    game.give_off_carbon(0, crate::name!("coal"), 4.0, Burner::Unit);

    assert_eq!(game.players[0].co2_emissions, 0.0);
}

#[cfg(any())]
fn favor_pays_for_the_turn_before() {
    let (mut game, _) = industrial(10.0);
    with_five_rivals(&mut game);
    game.burn_the_turns_fuel(0);
    assert_eq!(game.carbon_favor_penalty(0), 0.0);

    // Four lumps are 13 points, and the average civilization's are 2.
    game.give_off_carbon(0, crate::name!("coal"), 4.0, Burner::Plant);
    game.burn_the_turns_fuel(0);
    assert_eq!(game.carbon_favor_penalty(0), 0.0, "not counted yet");
    game.count_emissions();
    assert_eq!(game.players[0].co2_this_turn, 13_000.0);
    assert_eq!(game.carbon_favor_penalty(0), 3.0);
    game.count_emissions();
    assert_eq!(game.carbon_favor_penalty(0), 0.0, "a clean turn");
}

#[cfg(any())]
fn a_board_read_off_a_live_game_charges_the_burn_it_can_see() {
    let (mut game, city) = industrial(10.0);
    with_five_rivals(&mut game);
    for _ in 0..4 {
        game.spawn_unit("ironclad", 0, game.cities[&city].pos);
    }
    game.players[0].co2_emissions = 45_000.0;
    game.players[0].co2_counted = None;

    game.burn_the_turns_fuel(0);

    assert_eq!(game.players[0].co2_this_turn, 6_000.0);
    assert_eq!(game.players[0].co2_counted, Some(45_000.0));
}

#[cfg(any())]
fn taking_carbon_back_ends_our_charge_and_raises_a_rival_s() {
    let (mut game, _) = industrial(10.0);
    let rival = with_five_rivals(&mut game);
    for pid in 0..game.players.len() {
        game.players[pid].co2_counted = Some(0.0);
    }
    game.players[0].co2_emissions += 20_000.0;
    game.players[rival].co2_emissions += 20_000.0;
    let mut recaptured = game.clone();
    recaptured.players[0].co2_emissions -= 50_000.0;

    game.count_emissions();
    recaptured.count_emissions();

    // The average is 6 points, and -1 once 50 have been taken back.
    assert_eq!(game.carbon_favor_penalty(0), 4.0);
    assert_eq!(recaptured.carbon_favor_penalty(0), 0.0);
    assert_eq!(game.carbon_favor_penalty(rival), 4.0);
    assert_eq!(recaptured.carbon_favor_penalty(rival), 7.0);
}
