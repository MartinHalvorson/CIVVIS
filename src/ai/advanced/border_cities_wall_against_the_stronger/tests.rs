use super::*;

/// Our capital, a second city at (24, 10) and a stronger rival's city
/// `gap` tiles east of it, at peace and met; the second city trains a
/// Builder.
fn border(gap: i32, theirs: f64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 48, 24, 4065, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        // Plains hills: a pop-4 city raises Walls inside the turn cap.
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
    }
    let capital = game.found_city_for(0, (12, 10), None);
    let front = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (24 + gap, 10), None);
    game.cities.get_mut(&front).unwrap().pop = 4;
    game.current = 0;
    game.turn = 70;
    game.record_contact(0, 1);
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0].techs.insert(crate::name!("masonry"));
    Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, theirs);
    assert!(!game.is_at_war(0, 1));
    for cid in [capital, front] {
        game.apply(
            0,
            &Action::Produce {
                city: cid,
                item: builder(),
            },
        )
        .unwrap();
    }
    (game, capital, front)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_border_cities_wall_against_the_stronger();
    ai
}

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

#[cfg(any())]
fn a_city_beside_a_stronger_neighbour_walls_before_the_war() {
    // Walata, civvis-t11-20261206T001209Z: Norway at 1.4x our power with a
    // city nine tiles off from t96; Norway declared at t116 and took the
    // unwalled city at t119.
    let (game, _, front) = border(9, 140.0);
    assert!(game.can_produce(0, front, &walls()));
    let threat = AdvancedAi::border_walls_threat(&game, 0, front);
    assert!(threat.is_some(), "Norway's city stands within reach");
    let turns = game
        .host_production_turns(front, &walls())
        .filter(|turns| turns.is_finite() && *turns > 0.0)
        .unwrap_or_else(|| {
            game.item_remaining_cost_for_city(0, front, &walls())
                / game.city_yields(front).production.max(0.1)
        });
    assert!(turns <= BORDER_MAX_WALL_TURNS, "{turns} turns for Walls");

    let mut off = game.clone();
    AdvancedAi::new().claim_border_cities_wall_against_the_stronger(&mut off, 0);
    assert_eq!(off.cities[&front].queue.first(), Some(&builder()));
    // Without the gene, no other wall claim reads this border at peace.
    let mut stock = game.clone();
    let plain = AdvancedAi::new();
    plain.claim_frontier_walls_before_the_surprise(&mut stock, 0);
    plain.claim_walls_for_the_war_front(&mut stock, 0);
    assert_eq!(stock.cities[&front].queue.first(), Some(&builder()));

    let mut on = game.clone();
    armed().claim_border_cities_wall_against_the_stronger(&mut on, 0);
    assert_eq!(
        on.cities[&front].queue.first(),
        Some(&walls()),
        "the border city starts its Walls before the declaration"
    );
}

#[cfg(any())]
fn a_weaker_distant_or_unmet_neighbour_starts_nothing() {
    let (mut game, _, front) = border(9, 90.0);
    armed().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&builder()));

    let (mut game, _, front) = border(BORDER_TILES + 2, 300.0);
    assert!(AdvancedAi::border_walls_threat(&game, 0, front).is_none());
    armed().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&builder()));

    // A major we have not met is not read.
    let (mut game, _, front) = border(9, 300.0);
    game.players[0].met.remove(&1);
    assert!(!game.has_met(0, 1));
    armed().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn a_walled_city_is_left_alone() {
    let (mut game, _, front) = border(6, 300.0);
    game.cities
        .get_mut(&front)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    assert!(game.city_max_wall_hp(&game.cities[&front]) > 0);
    assert!(AdvancedAi::border_walls_threat(&game, 0, front).is_none());
    armed().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn a_soldier_nearly_trained_keeps_the_queue() {
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let (mut game, _, front) = border(6, 300.0);
    game.apply(
        0,
        &Action::Produce {
            city: front,
            item: warrior.clone(),
        },
    )
    .unwrap();
    let production = game.city_yields(front).production.max(0.1);
    let cost = game.item_remaining_cost_for_city(0, front, &warrior);
    game.cities.get_mut(&front).unwrap().production = (cost - 1.5 * production).max(0.0);
    armed().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&warrior));
}

#[cfg(any())]
fn at_peace_only_two_cities_start_new_walls_at_once() {
    let (mut game, capital, front) = border(6, 300.0);
    // Two more border cities, all within reach of the rival's city.
    let north = game.found_city_for(0, (27, 5), None);
    let south = game.found_city_for(0, (27, 15), None);
    for cid in [north, south] {
        game.cities.get_mut(&cid).unwrap().pop = 4;
        game.apply(
            0,
            &Action::Produce {
                city: cid,
                item: builder(),
            },
        )
        .unwrap();
    }
    let candidates: Vec<u32> = [capital, front, north, south]
        .into_iter()
        .filter(|cid| AdvancedAi::border_walls_threat(&game, 0, *cid).is_some())
        .collect();
    assert!(candidates.len() >= 3, "{candidates:?}");
    armed().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    let walling = [capital, front, north, south]
        .into_iter()
        .filter(|cid| game.cities[cid].queue.first() == Some(&walls()))
        .count();
    assert_eq!(walling, BORDER_AT_ONCE);
    // The nearest city to the rival is among them.
    assert_eq!(game.cities[&front].queue.first(), Some(&walls()));
}

#[cfg(any())]
fn unwalled_border_city_researches_masonry_before_the_war() {
    let (mut game, _, front) = border(6, 140.0);
    game.players[0].techs.remove(&crate::name!("masonry"));

    // Off: no Masonry research goal.
    assert_eq!(AdvancedAi::new().border_masonry_research(&game, 0), None);

    // Armed with 1.4x border neighbour: requests Masonry.
    let ai = armed();
    assert_eq!(
        ai.border_masonry_research(&game, 0),
        Some(crate::name!("masonry"))
    );
    assert!(ai.border_masonry_research_reason(&game, 0).is_some());

    // Barely stronger (1.05x) and not hostile: does not pull Masonry ahead yet.
    Arc::make_mut(&mut game.observed_military_power).insert(1, 105.0);
    assert_eq!(ai.border_masonry_research(&game, 0), None);

    // Same 1.05x rival turns UNFRIENDLY: requests Masonry.
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_string());
    assert_eq!(
        ai.border_masonry_research(&game, 0),
        Some(crate::name!("masonry"))
    );

    // Once the border city is walled (or Masonry is learned), no goal.
    game.cities
        .get_mut(&front)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    assert_eq!(ai.border_masonry_research(&game, 0), None);
}

#[cfg(any())]
fn remembered_rival_city_and_hostile_border_soldier_trigger_walls_and_masonry() {
    let (mut game, _, front) = border(6, 150.0);
    game.players[0].techs.remove(&crate::name!("masonry"));
    let rival_city_id = game.player_city_ids(1)[0];
    let rival_pos = game.cities[&rival_city_id].pos;
    game.cities.remove(&rival_city_id);

    // Uncharted rival with no remembered city and no visible soldier: no threat.
    assert!(AdvancedAi::border_walls_threat(&game, 0, front).is_none());

    // Remembered city position restores border wall threat and Masonry research.
    game.players[0].remembered_cities.insert(
        rival_city_id,
        crate::game::RememberedCity {
            id: rival_city_id,
            name: "Border-Rival".to_string(),
            owner: 1,
            pos: rival_pos,
            pop: 4,
            hp: 200,
            is_capital: true,
            palace: None,
            original_owner: 1,
            captured_from: None,
            occupied_from: None,
            wall_hp: 0,
            wall_max: 0,
            encampment_hp: 0,
            encampment_wall_hp: 0,
            encampment_pillaged: false,
            defending_districts: Vec::new(),
            religion: None,
            seen_turn: 20,
        },
    );
    assert!(AdvancedAi::border_walls_threat(&game, 0, front).is_some());
    assert_eq!(
        armed().border_masonry_research(&game, 0),
        Some(crate::name!("masonry"))
    );

    // Clear remembered city; place a rival Warrior visible 4 tiles away.
    game.players[0].remembered_cities.clear();
    let soldier_pos = (game.cities[&front].pos.0 + 4, game.cities[&front].pos.1);
    game.spawn_unit("warrior", 1, soldier_pos);
    game.spawn_unit("warrior", 0, (soldier_pos.0 - 1, soldier_pos.1));

    // Neutral soldier alone does not trigger border walls.
    assert!(AdvancedAi::border_walls_threat(&game, 0, front).is_none());

    // Unfriendly/hostile soldier triggers both border walls and Masonry research.
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_string());
    assert!(AdvancedAi::border_walls_threat(&game, 0, front).is_some());
    assert_eq!(
        armed().border_masonry_research(&game, 0),
        Some(crate::name!("masonry"))
    );
}
