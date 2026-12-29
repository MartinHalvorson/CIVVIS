use super::*;
use crate::game::install_test_district;
use crate::rules::Yields;
use crate::world::DistrictFoundation;
use std::sync::Arc;

#[cfg(any())]
fn every_pad_holds_its_queue_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("every-pad-holds-its-queue", |ai| {
        ai.every_pad_holds_its_queue
    });
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

/// A Science seat whose Earth Satellite is up: one pad stands in a second
/// city, and the capital placed the plan's second pad and then lent its queue
/// to a Builder. Returns the standing city, the placing city, its pad and the
/// Builder.
fn board() -> (Game, u32, u32, Item, Item) {
    board_with(true)
}

/// `board`, with or without the pad standing in the second city.
fn board_with(pad_stands: bool) -> (Game, u32, u32, Item, Item) {
    let mut game = Game::new(2, 32, 24, 5_414, 250, 0);
    game.victory_conditions = crate::game::VictoryConditions::parse("science").unwrap();
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("found city");
        cities.push(game.player_city_ids(pid)[0]);
    }
    let (placing, standing) = (cities[0], cities[1]);
    game.cities.get_mut(&standing).unwrap().owner = 0;
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    game.max_turns = 100_000;
    game.turn = game.max_turns / 2;
    game.current = 0;

    // The standing pad, written straight onto a tile of the second city.
    if pad_stands {
        let center = game.cities[&standing].pos;
        let ground = game.cities[&standing]
            .owned_tiles
            .iter()
            .copied()
            .find(|pos| *pos != center)
            .expect("the city owns a tile");
        game.map.tiles.get_mut(&ground).unwrap().district = Some(crate::name!("spaceport"));
        game.cities
            .get_mut(&standing)
            .unwrap()
            .districts
            .insert(crate::name!("spaceport"), ground);
    }

    // The second pad: a foundation in the capital, a Builder at the head.
    install_test_district(&mut game, placing, "industrial_zone");
    game.cities.get_mut(&placing).unwrap().pop = 14;
    let site = *game
        .district_sites(placing, crate::name!("spaceport"))
        .first()
        .expect("the city can place a Spaceport");
    let pad = Item::District {
        district: crate::name!("spaceport"),
        pos: site,
    };
    game.map.tiles.get_mut(&site).unwrap().district_foundation = Some(DistrictFoundation {
        district: crate::name!("spaceport"),
        cost: 900.0,
    });
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&placing).unwrap().queue.clear();
    game.apply(
        0,
        &Action::Produce {
            city: placing,
            item: builder.clone(),
        },
    )
    .expect("the Builder borrows the queue");
    // Enough that the pad is a few turns' work whatever the district costs.
    production(&mut game, placing, 5_000.0);
    assert_eq!(AdvancedAi::city_has_spaceport(&game, standing), pad_stands);
    if pad_stands {
        assert_eq!(
            AdvancedAi::unfinished_launch_pad_site(&game, 0),
            None,
            "a pad stands, so the first pad's hold has ended"
        );
    }
    (game, standing, placing, pad, builder)
}

/// The city's Production a turn, as the host's observed yields set it.
fn production(game: &mut Game, city: u32, value: f64) {
    Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        city,
        Yields {
            production: value,
            ..Default::default()
        },
    );
}

fn racer() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_every_pad_holds_its_queue();
    ai
}

#[cfg(any())]
fn the_second_pad_goes_back_to_the_head_of_its_city() {
    let (mut game, _, placing, pad, builder) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(ai.science_spaceport_target(&game, 0), 2);
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(
        game.cities[&placing].queue.first(),
        Some(&builder),
        "off, the Builder keeps the queue"
    );
    // The first pad's own hold does not reach it either.
    ai.enable_launch_pad_holds_its_queue();
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&builder));

    let ai = racer();
    assert_eq!(ai.every_pad_holds(&game, 0), vec![(placing, pad.clone())]);
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&pad));
}

/// civvis-t7-20261123T123605Z, Trier t150-t173: the plan chose the city's pad
/// and a claim replaced the queue in the same decision, so nothing was ever
/// placed.
#[cfg(any())]
fn a_later_pad_a_claim_displaced_before_it_was_placed_is_started() {
    let (mut game, _, placing, pad, builder) = board();
    let site = match &pad {
        Item::District { pos, .. } => *pos,
        _ => unreachable!(),
    };
    game.map.tiles.get_mut(&site).unwrap().district_foundation = None;
    assert!(!AdvancedAi::city_has_spaceport_commitment(&game, placing));
    let ai = racer();
    let held = ai.every_pad_holds(&game, 0);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].0, placing);
    assert!(matches!(&held[0].1, Item::District { district, .. } if *district == "spaceport"));
    assert!(ai.launch_pad_holds_city(&game, 0, placing));
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&held[0].1));
    assert_ne!(game.cities[&placing].queue.first(), Some(&builder));
}

/// The first pad's start is not this gene's: with no pad begun anywhere the
/// space-race pass and `first-pad-in-the-forge` decide it.
#[cfg(any())]
fn the_first_pad_is_not_started_here() {
    let (mut game, _, placing, pad, builder) = board_with(false);
    let site = match &pad {
        Item::District { pos, .. } => *pos,
        _ => unreachable!(),
    };
    game.map.tiles.get_mut(&site).unwrap().district_foundation = None;
    let ai = racer();
    assert!(ai.every_pad_holds(&game, 0).is_empty());
    assert!(!ai.launch_pad_holds_city(&game, 0, placing));
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&builder));
}

/// civvis-t7-20261124T014442Z: the second city made 36 Production a turn.
#[cfg(any())]
fn a_later_pad_too_slow_to_matter_is_left_alone() {
    let (mut game, _, placing, pad, builder) = board();
    let ai = racer();
    production(&mut game, placing, -10_000.0);
    assert!(AdvancedAi::science_project_build_turns(&game, 0, placing, &pad) > LATER_PAD_MAX_TURNS);
    assert!(ai.every_pad_holds(&game, 0).is_empty());
    assert!(!ai.launch_pad_holds_city(&game, 0, placing));
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&builder));

    // The host's quote decides where there is one.
    let quote = |turns: f64| crate::game::HostMenuEntry {
        cost: Some(900.0),
        turns: Some(turns),
    };
    let menu = |pad_turns: f64| {
        [
            (Game::production_block_key(&builder), quote(4.0)),
            (Game::production_block_key(&pad), quote(pad_turns)),
        ]
        .into_iter()
        .collect()
    };
    Arc::make_mut(&mut game.host_buildable).insert(placing, menu(21.0));
    assert!(ai.every_pad_holds(&game, 0).is_empty());
    Arc::make_mut(&mut game.host_buildable).insert(placing, menu(20.0));
    assert_eq!(ai.every_pad_holds(&game, 0), vec![(placing, pad.clone())]);
}

#[cfg(any())]
fn a_pad_beyond_the_plan_is_not_held() {
    let (mut game, _, placing, _, builder) = board();
    // Before the Earth Satellite the plan keeps one pad, and one stands.
    game.players[0].science_projects.clear();
    let ai = racer();
    assert_eq!(ai.science_spaceport_target(&game, 0), 1);
    assert!(ai.every_pad_holds(&game, 0).is_empty());
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&builder));
}

#[cfg(any())]
fn the_first_pad_is_held_as_well() {
    let (mut game, _, placing, pad, _) = board_with(false);
    game.players[0].science_projects.clear();
    let ai = racer();
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&pad));
}

#[cfg(any())]
fn a_threatened_or_attacked_city_and_a_finishing_head_keep_the_queue() {
    let ai = racer();

    let (mut game, _, placing, _, builder) = board();
    let threatened = StrategicPlan {
        threatened_city: Some(placing),
        ..plan()
    };
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &threatened);
    assert_eq!(game.cities[&placing].queue.first(), Some(&builder));

    game.cities.get_mut(&placing).unwrap().last_attacked = game.turn - 2;
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(
        game.cities[&placing].queue.first(),
        Some(&builder),
        "attacked two turns ago"
    );

    let (mut game, _, placing, pad, builder) = board();
    let quote = |turns: f64| crate::game::HostMenuEntry {
        cost: Some(50.0),
        turns: Some(turns),
    };
    let menu = |builder_turns: f64| {
        [
            (Game::production_block_key(&builder), quote(builder_turns)),
            (Game::production_block_key(&pad), quote(9.0)),
        ]
        .into_iter()
        .collect()
    };
    Arc::make_mut(&mut game.host_buildable).insert(placing, menu(1.0));
    assert!(
        game.can_produce(0, placing, &pad),
        "the host menu offers the pad"
    );
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(
        game.cities[&placing].queue.first(),
        Some(&builder),
        "the host finishes the Builder this turn"
    );
    Arc::make_mut(&mut game.host_buildable).insert(placing, menu(3.0));
    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&pad));
}

#[cfg(any())]
fn another_lane_holds_nothing_and_the_spy_trainer_skips_a_held_city() {
    let (mut game, standing, placing, _, builder) = board();
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_every_pad_holds_its_queue();
    assert!(culture.every_pad_holds(&game, 0).is_empty());
    culture.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&builder));
    assert!(!culture.launch_pad_holds_city(&game, 0, placing));

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!off.launch_pad_holds_city(&game, 0, placing), "off");
    let ai = racer();
    assert!(ai.launch_pad_holds_city(&game, 0, placing));
    assert!(
        !ai.launch_pad_holds_city(&game, 0, standing),
        "a standing pad has nothing to hold"
    );
}

#[cfg(any())]
fn large_no_barbarians_board_holds_later_pads_with_parity() {
    let mut game = Game::new_full(6, 74, 46, 5_414, 250, 0, false);
    game.barb_pid = None;
    game.victory_conditions = crate::game::VictoryConditions::parse("science").unwrap();
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("found city");
        cities.push(game.player_city_ids(pid)[0]);
    }
    let (placing, standing) = (cities[0], cities[1]);
    game.cities.get_mut(&standing).unwrap().owner = 0;
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    game.max_turns = 100_000;
    game.turn = game.max_turns / 2;
    game.current = 0;
    let center = game.cities[&standing].pos;
    let ground = game.cities[&standing]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != center)
        .expect("the city owns a tile");
    game.map.tiles.get_mut(&ground).unwrap().district = Some(crate::name!("spaceport"));
    game.cities
        .get_mut(&standing)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), ground);

    install_test_district(&mut game, placing, "industrial_zone");
    game.cities.get_mut(&placing).unwrap().pop = 14;
    let site = *game
        .district_sites(placing, crate::name!("spaceport"))
        .first()
        .expect("the city can place a Spaceport");
    let pad = Item::District {
        district: crate::name!("spaceport"),
        pos: site,
    };
    game.map.tiles.get_mut(&site).unwrap().district_foundation = Some(DistrictFoundation {
        district: crate::name!("spaceport"),
        cost: 900.0,
    });
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&placing).unwrap().queue.clear();
    game.apply(
        0,
        &Action::Produce {
            city: placing,
            item: builder.clone(),
        },
    )
    .expect("the Builder borrows the queue");
    production(&mut game, placing, 5_000.0);

    // Planning seat with `every-pad-holds-its-queue` OFF still holds the 2nd pad
    // on a large No-Barbarians board.
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!ai.every_pad_holds_its_queue);
    assert!(ai.launch_pad_holds_city(&game, 0, placing));
    assert_eq!(ai.every_pad_holds(&game, 0), vec![(placing, pad.clone())]);

    // Parity: frozen rivals and barbarian-on boards stay inert when the gene is off.
    let mut frozen = ai.clone();
    frozen.victory_planning = false;
    assert!(frozen.every_pad_holds(&game, 0).is_empty());
    assert!(!frozen.launch_pad_holds_city(&game, 0, placing));

    let mut with_barbs = game.clone();
    with_barbs.barb_pid = Some(9);
    assert!(ai.every_pad_holds(&with_barbs, 0).is_empty());

    ai.claim_every_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&placing].queue.first(), Some(&pad));
}
