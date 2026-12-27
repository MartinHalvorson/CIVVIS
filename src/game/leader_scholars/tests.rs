use super::*;
use crate::game::combat_scenarios::controlled_game;

/// Player `pid` as `civ` under `leader`, as a live board names them.
fn led_by(game: &mut Game, pid: usize, civ: &str, leader: &str) {
    game.players[pid].civ = civ.to_string();
    Arc::make_mut(&mut Arc::make_mut(&mut game.host).observed_leader_types)
        .insert(pid, leader.to_string());
}

fn city(seed: u64) -> (Game, u32) {
    let (mut game, center, _) = controlled_game(seed);
    let city = game.found_city_for(0, center, None);
    (game, city)
}

#[cfg(any())]
fn the_sultans_company_counts_twice() {
    let (mut game, target, ring) = controlled_game(122_601);
    let attacker = game.spawn_unit("warrior", 0, ring[0]);
    let defender = game.spawn_unit("warrior", 1, target);
    game.spawn_unit("archer", 0, ring[1]);
    game.spawn_unit("archer", 0, ring[2]);
    game.spawn_unit("archer", 1, ring[3]);
    let company = |game: &Game| {
        let support = game.support_bonus(&game.units[&defender]);
        (game.flanking_bonus(attacker, target), support)
    };
    led_by(&mut game, 0, "Arabia", "LEADER_SALADIN_ALT");
    assert_eq!(company(&game), (0.0, 0.0), "Military Tradition comes first");

    let civic = crate::name!("military_tradition");
    for pid in [0, 1] {
        game.players[pid].civics.insert(civic);
    }
    assert_eq!(company(&game), (8.0, 2.0));
    // Horatio Nelson's half is for ships, Georgy Zhukov's for land units: it adds
    // to the Sultan's, where a product would make 12.
    game.players[0]
        .counters
        .insert("great_person:land_flanking_bonus_pct".into(), 50);
    assert_eq!(company(&game), (10.0, 2.0));
    led_by(&mut game, 0, "Arabia", "LEADER_SALADIN");
    assert_eq!(company(&game), (6.0, 2.0));
    led_by(&mut game, 1, "Arabia", "LEADER_SALADIN_ALT");
    assert_eq!(company(&game), (6.0, 4.0));
}

#[cfg(any())]
fn sejong_is_paid_for_the_first_technology_of_an_era() {
    let (mut game, capital) = city(122_602);
    led_by(&mut game, 0, "Korea", "LEADER_SEJONG");
    game.players[0].techs.clear();
    let learn = |game: &mut Game, tech: &str| {
        let before = game.players[0].civic_overflow;
        game.players[0].techs.insert(Name::new(tech));
        game.board_written();
        game.pay_sejong_for_an_era(0, tech);
        game.players[0].civic_overflow - before
    };
    assert_eq!(
        learn(&mut game, "pottery"),
        0.0,
        "the Ancient Era has no row"
    );
    let science = game.empire_yields(0, game.city_yields(capital)).science;
    assert!(science > 0.0);
    assert_eq!(learn(&mut game, "horseback_riding"), 2.0 * science);
    assert_eq!(learn(&mut game, "currency"), 0.0, "once an era");
    assert_eq!(learn(&mut game, "stirrups"), 2.0 * science);

    led_by(&mut game, 0, "Korea", "LEADER_SEONDEOK");
    assert_eq!(learn(&mut game, "cartography"), 0.0);
}

#[cfg(any())]
fn ramses_is_paid_for_what_he_builds() {
    let (mut game, capital) = city(122_603);
    game.game_speed = GameSpeed::Online;
    let finish = |game: &mut Game, item: &Item| {
        let before = game.players[0].civic_overflow;
        game.complete_item(0, capital, item);
        game.players[0].civic_overflow - before
    };
    let building = |name: &str| Item::Building {
        building: Name::new(name),
    };
    led_by(&mut game, 0, "Egypt", "LEADER_RAMSES");
    let granary = finish(&mut game, &building("granary"));
    assert!((granary - 4.8).abs() < 0.1, "{granary} of 32 Production");
    assert_eq!(finish(&mut game, &building("granary")), 0.0, "it stands");
    game.pay_ramses_for_a_building(
        0,
        &Item::Wonder {
            wonder: Name::new("pyramids"),
            pos: game.cities[&capital].pos,
        },
    );
    let wonder = game.players[0].civic_overflow - granary;
    let cost = game.game_speed.scale(game.rules.wonders["pyramids"].cost);
    assert!((wonder - 0.3 * cost).abs() < 0.5, "{wonder} of {cost}");

    led_by(&mut game, 0, "Egypt", "LEADER_CLEOPATRA");
    assert_eq!(finish(&mut game, &building("monument")), 0.0);
}

#[cfg(any())]
fn wu_zetian_has_a_better_spy_and_what_it_brings() {
    let (mut game, capital) = city(122_604);
    let spies = |game: &Game| game.spies.values().filter(|spy| spy.owner == 0).count();
    led_by(&mut game, 0, "China", "LEADER_WU_ZETIAN");
    let room = game.spy_capacity(0);
    let civic = crate::name!("defensive_tactics");
    game.players[0].civics.insert(civic);
    game.apply_tree_completion(0, false, "defensive_tactics", true);
    assert_eq!((game.spy_capacity(0), spies(&game)), (room + 1, 1));
    assert_eq!(game.wu_zetian_spy_levels(0), 1);

    let made = game.city_yields(capital);
    let before = game.players[0].clone();
    game.pay_wu_zetian_for_a_success(0, capital);
    let after = &game.players[0];
    assert_eq!(
        after.research_overflow - before.research_overflow,
        made.science
    );
    assert_eq!(after.civic_overflow - before.civic_overflow, made.culture);
    assert_eq!(after.faith - before.faith, made.faith);

    led_by(&mut game, 0, "China", "LEADER_QIN");
    assert_eq!(
        (game.spy_capacity(0), game.wu_zetian_spy_levels(0)),
        (room, 0)
    );
}

/// The host sold her a Spy of 150 Production for 300 Faith.
#[cfg(any())]
fn wu_zetian_buys_a_spy_with_faith() {
    let (mut game, capital) = city(122_605);
    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    game.players[0].faith = 10_000.0;
    game.players[0].gold = 10_000.0;
    let price = |game: &Game, currency: &str| {
        game.unit_purchase_cost_for_formation(0, capital, "spy", 0, currency)
    };
    led_by(&mut game, 0, "China", "LEADER_YONGLE");
    assert_eq!((price(&game, "faith"), price(&game, "gold")), (None, None));
    led_by(&mut game, 0, "China", "LEADER_WU_ZETIAN");
    game.board_written();
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    let faith = Game::round_purchase_cost(2.0 * game.item_cost_for(0, &spy));
    assert_eq!(
        (price(&game, "faith"), price(&game, "gold")),
        (Some(faith), None)
    );
    let buy = Action::Buy {
        city: capital,
        unit: "spy".into(),
        formation: 0,
        currency: "faith".into(),
    };
    assert!(game.legal_actions(0).contains(&buy));
    game.apply(0, &buy).unwrap();
    assert_eq!(game.players[0].faith, 10_000.0 - faith);
    assert_eq!(game.spies.values().filter(|spy| spy.owner == 0).count(), 1);
    // The next one is dearer, and there is no room for it.
    assert_eq!(price(&game, "faith"), None);
    assert!(game.apply(0, &buy).is_err());
}

#[cfg(any())]
fn the_unifiers_soldier_wins_over_the_barbarians_beside_it() {
    let (mut game, center, ring) = controlled_game(122_606);
    let barbarian = game.players.len();
    game.players
        .push(Player::new(barbarian, "Barbarians", true));
    game.players[barbarian].is_barbarian = true;
    game.barb_pid = Some(barbarian);
    let soldier = game.spawn_unit("swordsman", 0, center);
    let archer = game.spawn_unit("archer", 0, ring[0]);
    let raiders = [
        game.spawn_unit("warrior", barbarian, ring[2]),
        game.spawn_unit("archer", barbarian, ring[3]),
    ];
    let offered = |game: &Game, unit: u32| {
        game.legal_actions(0)
            .contains(&Action::ConvertBarbarians { unit })
    };
    led_by(&mut game, 0, "China", "LEADER_QIN");
    assert!(!offered(&game, soldier));
    led_by(&mut game, 0, "China", "LEADER_QIN_ALT");
    game.board_written();
    assert!(offered(&game, soldier));
    assert!(!offered(&game, archer), "a ranged unit has no such action");
    let convert = Action::ConvertBarbarians { unit: soldier };
    game.apply(0, &convert).unwrap();
    assert!(!game.units.contains_key(&soldier));
    assert!(raiders.iter().all(|raider| game.units[raider].owner == 0));
}
