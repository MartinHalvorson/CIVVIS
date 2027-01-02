use super::*;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

#[path = "university_tests.rs"]
mod university_tests;

fn theaters_without_writing_slots() -> (Game, Vec<u32>, Item) {
    let (mut game, cities) = theater_less_empire();
    let amphitheater = Item::Building {
        building: crate::name!("amphitheater"),
    };
    for cid in &cities {
        crate::game::install_test_district(&mut game, *cid, "theater_square");
        game.cities.get_mut(cid).unwrap().queue = vec![unit("warrior")];
        assert!(game.can_produce(0, *cid, &amphitheater));
    }
    (game, cities, amphitheater)
}

fn banked_amphitheater() -> (Game, u32, Item, Item) {
    let (mut game, cities, amphitheater) = theaters_without_writing_slots();
    let city = cities[0];
    let settler = unit("settler");
    let free = game
        .map
        .tiles
        .values()
        .filter(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game
                    .cities
                    .values()
                    .all(|c| game.wdist(c.pos, tile.pos) >= 5)
        })
        .map(|tile| tile.pos)
        .min()
        .unwrap();
    let fourth = game.found_city_for(0, free, None);
    game.cities.get_mut(&fourth).unwrap().queue = vec![unit("warrior")];
    game.turn = 54;
    let host = game.cities.get_mut(&city).unwrap();
    host.queue.clear();
    game.replace_host_saved_work(
        [(
            city,
            [(Game::item_progress_key(&amphitheater), 11.0)].into(),
        )]
        .into(),
    );
    assert_eq!(game.item_invested_production(city, &amphitheater), 0.0);
    game.replace_host_menus(
        [(
            city,
            [(&amphitheater, 75.0, 6.0), (&settler, 100.0, 8.0)]
                .into_iter()
                .map(|(item, cost, turns)| {
                    (
                        Game::production_block_key(item),
                        crate::game::HostMenuEntry {
                            cost: Some(cost),
                            turns: Some(turns),
                        },
                    )
                })
                .collect(),
        )]
        .into(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    assert!(game.can_produce(0, city, &amphitheater));
    assert!(game.can_produce(0, city, &settler));
    (game, city, amphitheater, settler)
}

#[test]
fn the_opening_floor_finishes_paid_first_writing_slots_with_a_settler_already_out() {
    let (game, city, amphitheater, settler) = banked_amphitheater();
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.enable_early_settler_floor();
    let mut plan = ai.assess(&game, 0);
    plan.desired_cities = 8;
    plan.threatened_city = None;
    assert!(ai.base.has_practical_settle_site(&game, 0));
    let mut no_walker = game.clone();
    ai.claim_early_settler_floor(&mut no_walker, 0, &plan);
    assert_eq!(no_walker.cities[&city].queue.first(), Some(&settler));

    let mut walker = game;
    let pos = walker.cities[&city].pos;
    walker.spawn_test_unit("settler", 0, pos);
    let mut imported = walker.clone();
    imported
        .cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&amphitheater), 11.0);
    for mut board in [walker, imported] {
        ai.claim_early_settler_floor(&mut board, 0, &plan);
        assert_eq!(board.cities[&city].queue.first(), Some(&amphitheater));
        assert_eq!(board.item_invested_production(city, &amphitheater), 11.0);
        assert!(ai.culture_theater_holds(&board, 0, city, &plan, &amphitheater));
    }
}

#[test]
fn a_fresh_unquoted_or_contested_build_does_not_take_the_repeat_settler_queue() {
    let (game, city, amphitheater, settler) = banked_amphitheater();
    let ai = seat(VictoryTarget::Culture, true);
    let mut plan = ai.assess(&game, 0);
    plan.threatened_city = None;
    for case in [
        "no quote",
        "unpaid",
        "paid settler",
        "under attack",
        "already built",
    ] {
        let mut g = game.clone();
        let host = g.cities.get_mut(&city).unwrap();
        match case {
            "no quote" => Arc::make_mut(&mut g.host_buildable).clear(),
            "unpaid" => Arc::make_mut(&mut g.host_saved_work).clear(),
            "paid settler" => {
                Arc::make_mut(&mut g.host_saved_work)
                    .get_mut(&city)
                    .unwrap()
                    .insert(Game::item_progress_key(&settler), 1.0);
            }
            "under attack" => host.last_attacked = g.turn - 1,
            "already built" => host.buildings.push(crate::name!("amphitheater")),
            _ => unreachable!(),
        }
        assert!(
            !ai.claim_banked_first_amphitheater(&mut g, 0, city, &plan, 8.0),
            "{case}"
        );
        assert!(g.cities[&city].queue.is_empty());
    }
    let mut otherwise = game;
    assert!(!ai.claim_banked_first_amphitheater(&mut otherwise, 0, city, &plan, 7.0));
    assert!(otherwise.cities[&city].queue.is_empty());
    assert!(otherwise.can_produce(0, city, &amphitheater));
}

#[test]
fn theaters_without_slots_claim_exactly_one_first_amphitheater() {
    let (mut game, cities, amphitheater) = theaters_without_writing_slots();
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&game, 0);
    ai.claim_culture_theaters(&mut game, 0, &plan);
    let claimed: Vec<_> = cities
        .iter()
        .filter(|cid| game.cities[cid].queue.first() == Some(&amphitheater))
        .copied()
        .collect();
    assert_eq!(
        claimed.len(),
        1,
        "a Theater district is not yet a Writing slot"
    );
    assert!(
        ai.culture_theater_holds(&game, 0, claimed[0], &plan, &amphitheater),
        "the delegated production scorer must retain the new building"
    );
    let queues: Vec<_> = cities
        .iter()
        .map(|cid| game.cities[cid].queue.clone())
        .collect();
    ai.claim_culture_theaters(&mut game, 0, &plan);
    assert_eq!(
        queues,
        cities
            .iter()
            .map(|cid| game.cities[cid].queue.clone())
            .collect::<Vec<_>>(),
        "a queued Amphitheater does not claim another city"
    );
}

#[test]
fn first_writing_slots_do_not_override_survival_settlers_or_finished_work() {
    let (mut game, cities, amphitheater) = theaters_without_writing_slots();
    let ai = seat(VictoryTarget::Culture, true);
    game.cities.get_mut(&cities[0]).unwrap().queue = vec![unit("settler")];
    game.cities.get_mut(&cities[1]).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    let mut plan = ai.assess(&game, 0);
    plan.threatened_city = Some(cities[2]);
    ai.claim_culture_theaters(&mut game, 0, &plan);
    assert!(cities
        .iter()
        .all(|cid| !game.cities[cid].queue.contains(&amphitheater)));
    plan.threatened_city = None;
    let cost = game.item_cost_for_city(0, cities[2], &unit("warrior"));
    game.cities.get_mut(&cities[2]).unwrap().production = cost - 1.0;
    ai.claim_culture_theaters(&mut game, 0, &plan);
    assert!(
        cities
            .iter()
            .all(|cid| !game.cities[cid].queue.contains(&amphitheater)),
        "the remaining eligible city finishes its current unit first"
    );
}

#[test]
fn other_lanes_and_disabled_gene_leave_routine_production_alone() {
    let (game, cities, _) = theaters_without_writing_slots();
    for ai in VictoryTarget::ALL
        .into_iter()
        .filter(|target| *target != VictoryTarget::Culture)
        .map(|target| seat(target, true))
        .chain([seat(VictoryTarget::Culture, false)])
    {
        let mut other = game.clone();
        claim(&ai, &mut other);
        assert!(cities
            .iter()
            .all(|cid| other.cities[cid].queue == vec![unit("warrior")]));
    }
}

#[test]
fn completed_writing_slots_admit_parallel_fast_followups_through_recovery() {
    for version_two in [false, true] {
        let (mut game, cities, amphitheater) = theaters_without_writing_slots();
        game.cities
            .get_mut(&cities[0])
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
        Arc::make_mut(&mut game.observed_city_yield_adjustments)
            .get_mut(&cities[2])
            .unwrap()
            .production = 30.0;
        // This fast city's Warrior would finish this turn and is protected.
        // Make it idle so the fixture tests selection of a faster free queue.
        game.cities.get_mut(&cities[2]).unwrap().queue.clear();
        let mut ai = seat(VictoryTarget::Culture, true);
        if version_two {
            ai.enable_culture_seat_theater_first_2();
        }
        let mut plan = ai.assess(&game, 0);
        plan.strategy = GrandStrategy::Recovery;
        ai.claim_culture_theaters(&mut game, 0, &plan);
        assert_eq!(game.cities[&cities[2]].queue.first(), Some(&amphitheater));
        assert_eq!(
            game.cities[&cities[1]].queue.first(),
            Some(&unit("warrior"))
        );
        assert!(ai.culture_theater_holds(&game, 0, cities[2], &plan, &amphitheater));
        ai.claim_culture_theaters(&mut game, 0, &plan);
        assert_eq!(
            game.cities[&cities[1]].queue.first(),
            Some(&amphitheater),
            "another safe city's Writer economy need not wait for this build"
        );
        assert_eq!(game.cities[&cities[2]].queue.first(), Some(&amphitheater));
        assert!(ai.culture_theater_holds(&game, 0, cities[1], &plan, &amphitheater));
        let queues: Vec<_> = cities
            .iter()
            .map(|cid| game.cities[cid].queue.clone())
            .collect();
        ai.claim_culture_theaters(&mut game, 0, &plan);
        assert_eq!(
            cities
                .iter()
                .map(|cid| game.cities[cid].queue.clone())
                .collect::<Vec<_>>(),
            queues,
            "in-flight followups keep their queues without duplicate reservations"
        );
    }
}

#[test]
fn followup_writing_slots_respect_slow_builds_survival_debt_and_remaining_clock() {
    for why in ["slow", "attacked", "debt", "clock", "survival"] {
        let (mut game, cities, amphitheater) = theaters_without_writing_slots();
        game.cities
            .get_mut(&cities[0])
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
        let ai = seat(VictoryTarget::Culture, true);
        let mut plan = ai.assess(&game, 0);
        plan.threatened_city = Some(cities[1]);
        match why {
            "slow" => {
                Arc::make_mut(&mut game.observed_city_yield_adjustments)
                    .get_mut(&cities[2])
                    .unwrap()
                    .production = -100.0
            }
            "attacked" => game.cities.get_mut(&cities[2]).unwrap().last_attacked = game.turn - 1,
            "debt" => {
                game.players[0].gold_per_turn = -10.0;
                game.players[0].gold = 0.0;
            }
            "clock" => game.turn = game.max_turns - 10,
            "survival" => game.cities.get_mut(&cities[2]).unwrap().queue = vec![unit("settler")],
            _ => unreachable!(),
        }
        ai.claim_culture_theaters(&mut game, 0, &plan);
        assert!(
            cities
                .iter()
                .all(|cid| !game.cities[cid].queue.contains(&amphitheater)),
            "{why}"
        );
    }
}

#[test]
fn parallel_writing_slots_keep_survival_guards_with_another_city_already_building() {
    for why in ["threatened", "attacked", "debt", "settler", "walls", "slow"] {
        let (mut game, cities, amphitheater) = theaters_without_writing_slots();
        game.cities
            .get_mut(&cities[0])
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
        game.cities.get_mut(&cities[1]).unwrap().queue = vec![amphitheater.clone()];
        let ai = seat(VictoryTarget::Culture, true);
        let mut plan = ai.assess(&game, 0);
        match why {
            "threatened" => plan.threatened_city = Some(cities[2]),
            "attacked" => game.cities.get_mut(&cities[2]).unwrap().last_attacked = game.turn - 1,
            "debt" => {
                game.players[0].gold_per_turn = -10.0;
                game.players[0].gold = 0.0;
            }
            "settler" => game.cities.get_mut(&cities[2]).unwrap().queue = vec![unit("settler")],
            "walls" => {
                game.cities.get_mut(&cities[2]).unwrap().queue = vec![Item::Building {
                    building: crate::name!("walls"),
                }]
            }
            "slow" => {
                Arc::make_mut(&mut game.observed_city_yield_adjustments)
                    .get_mut(&cities[2])
                    .unwrap()
                    .production = -100.0
            }
            _ => unreachable!(),
        }
        let queues: Vec<_> = cities
            .iter()
            .map(|cid| game.cities[cid].queue.clone())
            .collect();
        ai.claim_culture_theaters(&mut game, 0, &plan);
        assert_eq!(
            cities
                .iter()
                .map(|cid| game.cities[cid].queue.clone())
                .collect::<Vec<_>>(),
            queues,
            "{why}"
        );
    }
}

#[test]
fn a_queued_followup_releases_its_hold_when_threatened() {
    let (mut game, cities, amphitheater) = theaters_without_writing_slots();
    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let ai = seat(VictoryTarget::Culture, true);
    let mut plan = ai.assess(&game, 0);
    game.cities.get_mut(&cities[1]).unwrap().queue = vec![amphitheater.clone()];
    assert!(ai.culture_theater_holds(&game, 0, cities[1], &plan, &amphitheater));
    plan.threatened_city = Some(cities[1]);
    assert!(!ai.culture_theater_holds(&game, 0, cities[1], &plan, &amphitheater));
    plan.threatened_city = None;
    game.cities.get_mut(&cities[1]).unwrap().last_attacked = game.turn - 1;
    assert!(!ai.culture_theater_holds(&game, 0, cities[1], &plan, &amphitheater));
}

/// Three cities of four citizens with Drama and Poetry and Writing in hand,
/// production 10, no district but the centre: every city has a free slot and
/// can build its first Theater Square and its first Campus.
fn theater_less_empire() -> (Game, Vec<u32>) {
    let mut game = Game::new_full(
        1,
        44,
        26,
        crate::rng::fixture_seed("CULTURETHEATER", 1),
        250,
        0,
        false,
    );
    // A plain Theater Square: Greece's Acropolis needs hills the fixture
    // does not promise, and Rome founds with a Monument.
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    while game.player_city_ids(0).len() < 3 {
        let pos = game
            .map
            .tiles
            .values()
            .filter(|tile| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
                    && tile.district.is_none()
                    && tile.wonder.is_none()
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, tile.pos) >= 5)
                    && game
                        .cities
                        .values()
                        .any(|city| game.wdist(city.pos, tile.pos) <= 8)
            })
            .map(|tile| tile.pos)
            .min()
            .expect("room for three cities");
        game.found_city_for(0, pos, None);
    }
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    game.game_speed = GameSpeed::Online;
    game.turn = 70;
    // Forest, jungle and marsh sites need their removal technologies.
    for tech in [
        "writing",
        "mining",
        "bronze_working",
        "irrigation",
        "pottery",
        "animal_husbandry",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.players[0].civics.insert(Name::new("drama_poetry"));
    let cities = game.player_city_ids(0);
    for cid in &cities {
        game.cities.get_mut(cid).unwrap().pop = 4;
        Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            *cid,
            Yields {
                // Low enough that a routine Warrior does not finish this turn.
                production: 10.0,
                ..Default::default()
            },
        );
        assert!(
            BasicAi::first_theater_item(&game, 0, *cid).is_some(),
            "fixture: the first Theater Square is buildable"
        );
    }
    (game, cities)
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_culture_seat_theater_first_2();
    }
    ai
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn is_theater(game: &Game, item: Option<&Item>) -> bool {
    matches!(item, Some(Item::District { district, .. })
        if game.district_family(*district) == "theater_square")
}

fn claim(ai: &AdvancedAi, game: &mut Game) {
    let plan = ai.assess(game, 0);
    ai.claim_culture_theaters(game, 0, &plan);
}

fn seat_two() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_seat_theater_first_2();
    ai
}

fn theaters_ready_for_art() -> (Game, Vec<u32>, Item) {
    let (mut game, cities, _) = theaters_without_writing_slots();
    game.players[0].civics.insert(crate::name!("humanism"));
    let museum = Item::Building {
        building: crate::name!("art_museum"),
    };
    for cid in &cities {
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
        assert!(game.can_produce(0, *cid, &museum));
    }
    // Fill the six Writing slots and the universal Palace slot, so the
    // simulator cannot rearrange Writing to invent a spare art slot.
    game.players[0]
        .counters
        .insert("great_work:writing".to_string(), 7);
    (game, cities, museum)
}

#[test]
fn the_first_art_museum_opens_slots_and_keeps_its_claim() {
    let (game, cities, museum) = theaters_ready_for_art();
    for ai in [seat(VictoryTarget::Culture, true), seat_two()] {
        let mut claimed = game.clone();
        let plan = ai.assess(&claimed, 0);
        ai.claim_culture_theaters(&mut claimed, 0, &plan);
        let selected: Vec<_> = cities
            .iter()
            .copied()
            .filter(|cid| claimed.cities[cid].queue.first() == Some(&museum))
            .collect();
        assert_eq!(selected.len(), 1);
        assert!(ai.culture_theater_holds(&claimed, 0, selected[0], &plan, &museum));
        let queues: Vec<_> = cities
            .iter()
            .map(|cid| claimed.cities[cid].queue.clone())
            .collect();
        ai.claim_culture_theaters(&mut claimed, 0, &plan);
        assert_eq!(
            queues,
            cities
                .iter()
                .map(|cid| claimed.cities[cid].queue.clone())
                .collect::<Vec<_>>()
        );
        claimed
            .cities
            .get_mut(&selected[0])
            .unwrap()
            .buildings
            .push(crate::name!("art_museum"));
        for cid in &cities {
            claimed.cities.get_mut(cid).unwrap().queue = vec![unit("warrior")];
        }
        ai.claim_culture_theaters(&mut claimed, 0, &plan);
        assert!(cities
            .iter()
            .all(|cid| claimed.cities[cid].queue == vec![unit("warrior")]));
        assert!(claimed.can_house_additional_great_work(0, "art"));
    }
}

#[test]
fn an_archaeological_museum_does_not_replace_the_first_art_slots() {
    let (mut game, cities, museum) = theaters_ready_for_art();
    game.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    assert!(!game.can_produce(0, cities[0], &museum));
    assert!(!game.can_house_additional_great_work(0, "art"));
    claim(&seat(VictoryTarget::Culture, true), &mut game);
    assert_ne!(game.cities[&cities[0]].queue.first(), Some(&museum));
    assert_eq!(
        cities
            .iter()
            .filter(|cid| game.cities[cid].queue.first() == Some(&museum))
            .count(),
        1
    );
}

#[test]
fn the_first_art_slots_preserve_defense_and_other_lanes() {
    let (game, cities, museum) = theaters_ready_for_art();
    for ai in [
        seat(VictoryTarget::Culture, false),
        seat(VictoryTarget::Science, true),
    ] {
        let mut other = game.clone();
        claim(&ai, &mut other);
        assert!(cities
            .iter()
            .all(|cid| other.cities[cid].queue == vec![unit("warrior")]));
    }
    let ai = seat(VictoryTarget::Culture, true);
    let mut protected = game;
    protected.cities.get_mut(&cities[0]).unwrap().queue = vec![unit("settler")];
    protected.cities.get_mut(&cities[1]).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    let mut plan = ai.assess(&protected, 0);
    plan.threatened_city = Some(cities[2]);
    ai.claim_culture_theaters(&mut protected, 0, &plan);
    assert!(cities
        .iter()
        .all(|cid| !protected.cities[cid].queue.contains(&museum)));
}

fn quoted_acropolis_hill() -> (Game, u32, Pos) {
    let (mut game, cities) = theater_less_empire();
    game.players[0].civ = "Greece".to_string();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.wonder = None;
    }
    let city = cities[0];
    let pos = game
        .wdisk(game.cities[&city].pos, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(game.cities[&city].pos, *pos) == 2
                && game.map.tiles[pos].owner_city.is_none()
                && game
                    .nbrs(*pos)
                    .into_iter()
                    .any(|neighbor| game.map.tiles[&neighbor].owner_city == Some(city))
        })
        .expect("an unowned border hill");
    game.map.tiles.get_mut(&pos).unwrap().hills = true;
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.players[0].gold = 250.0;
    game.players[0].gold_per_turn = 20.0;
    game.cities.get_mut(&city).unwrap().queue.clear();
    Arc::make_mut(&mut game.host_plot_purchases).insert(
        city,
        vec![crate::game::HostPlotPurchaseEntry {
            pos,
            gold: 60.0,
            can_have_acropolis: Some(true),
        }],
    );
    Arc::make_mut(&mut game.host_buildable).insert(
        city,
        [(
            "district:campus".into(),
            crate::game::HostMenuEntry {
                cost: Some(80.0),
                turns: Some(13.0),
            },
        )]
        .into_iter()
        .collect(),
    );
    (game, city, pos)
}

#[test]
fn a_native_quoted_hill_opens_the_acropolis_only_after_the_next_build_menu() {
    let (mut game, city, pos) = quoted_acropolis_hill();
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&game, 0);
    assert!(BasicAi::first_theater_item(&game, 0, city).is_none());
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: game.district_sites(city, crate::name!("campus"))[0],
    };
    assert!(game.can_produce(0, city, &campus));
    let native_menu = Arc::clone(&game.host_buildable);
    let original_production_blocks = Arc::clone(&game.blocked_production);
    let original_district_blocks = Arc::clone(&game.blocked_districts);
    let held = ai.culture_acropolis_site_purchase(&mut game, 0, &plan);
    assert!(held.is_some());
    assert_eq!(
        game.players[0].gold, 190.0,
        "spend the native60 quote, not the model ring price"
    );
    assert_eq!(game.map.tiles[&pos].owner_city, Some(city));
    assert_eq!(
        game.host_buildable, native_menu,
        "a purchase must not invent district authorization"
    );
    assert!(BasicAi::first_theater_item(&game, 0, city).is_none());
    assert!(
        !game.can_produce(0, city, &campus),
        "another district waits for the native refresh"
    );
    AdvancedAi::release_culture_acropolis_site(&mut game, held);
    assert_eq!(game.blocked_production, original_production_blocks);
    assert_eq!(game.blocked_districts, original_district_blocks);
    assert!(game.can_produce(0, city, &campus));
    Arc::make_mut(&mut game.host_buildable)
        .get_mut(&city)
        .unwrap()
        .insert(
            "district:acropolis".into(),
            crate::game::HostMenuEntry {
                cost: Some(48.0),
                turns: Some(8.0),
            },
        );
    Arc::make_mut(&mut game.host_district_sites)
        .entry(city)
        .or_default()
        .insert(crate::name!("acropolis"), [pos].into_iter().collect());
    ai.claim_culture_theaters(&mut game, 0, &plan);
    assert!(is_theater(&game, game.cities[&city].queue.first()));
}

#[test]
fn a_slow_native_owned_acropolis_site_does_not_buy_another_hill() {
    let (mut game, city, _) = quoted_acropolis_hill();
    let owned = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|pos| **pos != game.cities[&city].pos && game.map.tiles[*pos].district.is_none())
        .unwrap();
    game.map.tiles.get_mut(&owned).unwrap().hills = true;
    let acropolis = crate::name!("acropolis");
    Arc::make_mut(&mut game.host_buildable)
        .get_mut(&city)
        .unwrap()
        .insert(
            "district:acropolis".into(),
            crate::game::HostMenuEntry {
                cost: Some(73.0),
                turns: Some(28.0),
            },
        );
    Arc::make_mut(&mut game.host_district_plots)
        .entry(city)
        .or_default()
        .insert(acropolis, [owned].into_iter().collect());
    let district = Item::District {
        district: acropolis,
        pos: owned,
    };
    assert!(game.can_produce(0, city, &district));
    assert!(BasicAi::first_theater_item(&game, 0, city).is_none());
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&game, 0);
    assert!(ai
        .culture_acropolis_site_purchase(&mut game, 0, &plan)
        .is_none());
    assert_eq!(game.players[0].gold, 250.0);
}

#[test]
fn an_empty_native_acropolis_site_offer_still_allows_the_first_quoted_hill() {
    let (mut game, city, pos) = quoted_acropolis_hill();
    Arc::make_mut(&mut game.host_district_plots)
        .entry(city)
        .or_default()
        .insert(crate::name!("acropolis"), BTreeSet::new());
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&game, 0);
    let held = ai.culture_acropolis_site_purchase(&mut game, 0, &plan);
    assert!(held.is_some());
    assert_eq!(game.players[0].gold, 190.0);
    assert_eq!(game.map.tiles[&pos].owner_city, Some(city));
    AdvancedAi::release_culture_acropolis_site(&mut game, held);
}

#[test]
fn acropolis_site_purchases_require_native_suitability_and_prices() {
    let (game, city, _) = quoted_acropolis_hill();
    for suitability in [None, Some(false)] {
        let mut other = game.clone();
        Arc::make_mut(&mut other.host_plot_purchases)
            .get_mut(&city)
            .unwrap()[0]
            .can_have_acropolis = suitability;
        let ai = seat(VictoryTarget::Culture, true);
        let plan = ai.assess(&other, 0);
        assert!(ai
            .culture_acropolis_site_purchase(&mut other, 0, &plan)
            .is_none());
        assert_eq!(other.players[0].gold, game.players[0].gold);
    }
    for cost in [-1.0, f64::INFINITY, f64::NAN, 300.0] {
        let mut other = game.clone();
        Arc::make_mut(&mut other.host_plot_purchases)
            .get_mut(&city)
            .unwrap()[0]
            .gold = cost;
        let ai = seat(VictoryTarget::Culture, true);
        let plan = ai.assess(&other, 0);
        assert!(ai
            .culture_acropolis_site_purchase(&mut other, 0, &plan)
            .is_none());
    }
    let mut unquoted = game.clone();
    Arc::make_mut(&mut unquoted.host_plot_purchases).clear();
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&unquoted, 0);
    assert!(ai
        .culture_acropolis_site_purchase(&mut unquoted, 0, &plan)
        .is_none());
}

#[test]
fn an_acropolis_plot_does_not_spend_a_defensive_reserve_or_a_full_district_slot() {
    let (game, city, _) = quoted_acropolis_hill();
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.base.reserve_floor = 250.0;
    let mut reserved = game.clone();
    let plan = ai.assess(&reserved, 0);
    assert!(ai
        .culture_acropolis_site_purchase(&mut reserved, 0, &plan)
        .is_none());
    let ai = seat(VictoryTarget::Culture, true);
    let mut threatened = game.clone();
    let mut plan = ai.assess(&threatened, 0);
    plan.threatened_city = Some(city);
    assert!(ai
        .culture_acropolis_site_purchase(&mut threatened, 0, &plan)
        .is_none());
    let mut full = game.clone();
    Arc::make_mut(&mut full.host_district_capacity).insert(city, 0);
    let plan = ai.assess(&full, 0);
    assert!(ai
        .culture_acropolis_site_purchase(&mut full, 0, &plan)
        .is_none());
}

#[test]
fn other_lanes_civilizations_and_disabled_theater_policy_do_not_buy_acropolis_sites() {
    let (game, _, _) = quoted_acropolis_hill();
    for ai in [
        seat(VictoryTarget::Science, true),
        seat(VictoryTarget::Culture, false),
    ] {
        let mut other = game.clone();
        let plan = ai.assess(&other, 0);
        assert!(ai
            .culture_acropolis_site_purchase(&mut other, 0, &plan)
            .is_none());
    }
    let mut other = game.clone();
    other.players[0].civ = "Gran Colombia".into();
    let ai = seat(VictoryTarget::Culture, true);
    let plan = ai.assess(&other, 0);
    assert!(ai
        .culture_acropolis_site_purchase(&mut other, 0, &plan)
        .is_none());
}

#[test]
fn balanced_theater_policy_does_not_buy_a_site_ahead_of_its_campus_gap() {
    let (mut game, city, _) = quoted_acropolis_hill();
    let other = game
        .player_city_ids(0)
        .into_iter()
        .find(|id| *id != city)
        .unwrap();
    let position = game.cities[&other].pos;
    game.cities
        .get_mut(&other)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), position);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_seat_theater_first_2();
    let plan = ai.assess(&game, 0);
    assert!(!AdvancedAi::theaters_trail_campuses(&game, 0));
    assert!(ai
        .culture_acropolis_site_purchase(&mut game, 0, &plan)
        .is_none());
    assert_eq!(game.players[0].gold, 250.0);
}

/// `culture-theaters-lead-the-campuses`: with one Theater Square standing and
/// no Campus, version two holds every further Theater Square; the rule lets
/// them go ahead, and a frozen rival chair keeps version two's gate.
#[test]
fn leading_theaters_wait_for_no_campus() {
    let (mut game, cities) = theater_less_empire();
    crate::game::install_test_district(&mut game, cities[0], "theater_square");
    assert!(!AdvancedAi::theaters_trail_campuses(&game, 0));
    let claimed = |game: &Game| {
        cities[1..]
            .iter()
            .filter(|cid| is_theater(game, game.cities[*cid].queue.first()))
            .count()
    };

    let two = seat_two();
    let plan = two.assess(&game, 0);
    assert!(!two.theaters_go_ahead(&game, 0));
    assert!(two
        .culture_theater_item(&game, 0, cities[1], &plan)
        .is_none());
    let mut held = game.clone();
    claim(&two, &mut held);
    assert_eq!(claimed(&held), 0, "version two waits for a Campus");

    let mut leads = seat_two();
    leads.enable_culture_theaters_lead_the_campuses();
    assert!(leads.theaters_go_ahead(&game, 0));
    let wanted = leads.culture_theater_item(&game, 0, cities[1], &plan);
    assert!(is_theater(&game, wanted.as_ref().map(|(item, _)| item)));
    let mut led = game.clone();
    claim(&leads, &mut led);
    assert!(claimed(&led) > 0, "the rule claims the next Theater Square");

    let mut frozen = leads.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.theaters_go_ahead(&game, 0));
    assert!(frozen
        .culture_theater_item(&game, 0, cities[1], &plan)
        .is_none());

    // Another lane's seat is untouched: the claim asks for the Culture target.
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_culture_seat_theater_first_2();
    science.enable_culture_theaters_lead_the_campuses();
    assert!(science
        .culture_theater_item(&game, 0, cities[1], &plan)
        .is_none());
}

/// At a large league table whose rivals hold a bonus the seat plays for Science
/// first and its Theater Squares wait for Campuses, with the rule on as well. The
/// base game's table of the same size keeps the rule.
#[test]
fn theaters_wait_for_campuses_at_a_large_league_table() {
    for (ruleset, ahead) in [
        (crate::setup::BaseRuleset::CplPractice, false),
        (crate::setup::BaseRuleset::Civ6, true),
    ] {
        let mut options = crate::game::GameOptions::new(10, 96, 60, 936_812, 250, 0);
        options.barbarians = false;
        options.base_ruleset = ruleset;
        options.speed = "online".into();
        let mut game = Game::new_with(options);
        game.difficulty = "emperor".into();
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let city = game.player_city_ids(0)[0];
        crate::game::install_test_district(&mut game, city, "theater_square");
        let mut leads = seat_two();
        leads.enable_culture_theaters_lead_the_campuses();
        assert_eq!(leads.theaters_go_ahead(&game, 0), ahead, "{ruleset:?}");
    }
}

#[test]
fn culture_theater_and_amphitheater_keep_queue_against_settlers() {
    let (mut game, mut cities) = theater_less_empire();
    let fourth = game.found_city_for(0, (5, 14), None);
    game.cities.get_mut(&fourth).unwrap().pop = 4;
    cities.push(fourth);
    let ai = seat_two();
    let plan = ai.assess(&game, 0);

    let theater = BasicAi::first_theater_item(&game, 0, cities[0]).unwrap();
    game.cities.get_mut(&cities[0]).unwrap().queue = vec![theater];
    game.cities.get_mut(&cities[0]).unwrap().production = 0.0;
    assert!(ai.culture_queue_holds_settler(&game, 0, cities[0], &plan, cities.len()));

    crate::game::install_test_district(&mut game, cities[1], "theater_square");
    game.cities.get_mut(&cities[1]).unwrap().queue = vec![Item::Building {
        building: crate::name!("amphitheater"),
    }];
    assert!(ai.culture_queue_holds_settler(&game, 0, cities[1], &plan, cities.len()));
}

#[test]
fn government_plaza_is_not_deferred_by_monument_or_theater_claims() {
    let (game, cities) = theater_less_empire();
    let cid = cities[0];
    let plaza = Item::District {
        district: crate::name!("government_plaza"),
        pos: game.cities[&cid].pos,
    };
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    assert!(!AdvancedAi::culture_theater_may_defer(
        &game, 0, cid, &plaza, false
    ));
    assert!(!AdvancedAi::culture_theater_may_defer(
        &game, 0, cid, &hall, false
    ));
}

#[test]
fn culture_first_building_skips_paused_district_and_keeps_frozen_parity() {
    let (mut game, cities, amphitheater) = theaters_without_writing_slots();
    game.barb_camps.clear();
    let mut ai = seat_two();
    ai.enable_paused_district_finishes();
    let plan = ai.assess(&game, 0);

    // Find which city wins the empire's first Amphitheater claim before placing
    // a 2-turn paused Campus foundation there.
    let mut probe = game.clone();
    ai.claim_culture_theaters(&mut probe, 0, &plan);
    let first = cities
        .iter()
        .copied()
        .find(|cid| probe.cities[cid].queue.first() == Some(&amphitheater))
        .expect("fixture: one city claims the first Amphitheater");

    game.players[0].techs.insert(crate::name!("writing"));
    game.cities.get_mut(&first).unwrap().pop = 10;
    let site = game
        .district_sites(first, crate::name!("campus"))
        .into_iter()
        .next()
        .expect("fixture: first culture city has a Campus site");
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    game.apply(
        0,
        &Action::Produce {
            city: first,
            item: campus.clone(),
        },
    )
    .expect("fixture: place Campus foundation");
    let warrior = unit("warrior");
    game.apply(
        0,
        &Action::Produce {
            city: first,
            item: warrior.clone(),
        },
    )
    .expect("fixture: restore Warrior head");
    let max_wall = game.city_max_wall_hp(&game.cities[&first]);
    let city = game.cities.get_mut(&first).unwrap();
    city.hp = CITY_MAX_HP;
    city.wall_hp = max_wall;
    city.production_progress
        .insert(Game::item_progress_key(&campus), 40.0);
    Arc::make_mut(&mut game.host_buildable).insert(
        first,
        [
            (
                Game::production_block_key(&campus),
                crate::game::HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(2.0),
                },
            ),
            (
                Game::production_block_key(&amphitheater),
                crate::game::HostMenuEntry {
                    cost: Some(150.0),
                    turns: Some(1.5),
                },
            ),
            (
                Game::production_block_key(&warrior),
                crate::game::HostMenuEntry {
                    cost: Some(40.0),
                    turns: Some(5.0),
                },
            ),
        ]
        .into_iter()
        .collect(),
    );
    assert!(
        ai.paused_district_finish_item(&game, 0, first).is_some(),
        "fixture: paused Campus is ready to finish within 2 turns"
    );

    let mut live = game.clone();
    ai.claim_culture_theaters(&mut live, 0, &plan);
    assert_eq!(
        live.cities[&first].queue.first(),
        Some(&warrior),
        "city finishing a paused district keeps its queue instead of bouncing the 1st Amphitheater claim"
    );
    assert!(
        cities
            .iter()
            .any(|&cid| cid != first && live.cities[&cid].queue.first() == Some(&amphitheater)),
        "another Theater city receives the empire's first Amphitheater claim instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_culture_theaters(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&first].queue.first(),
        Some(&amphitheater),
        "frozen rival chair preserves pre-fix first Amphitheater selection"
    );
}

#[test]
fn planning_first_art_museum_spares_queued_archaeological_museum_with_frozen_parity() {
    let (mut game, cities, museum) = theaters_ready_for_art();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_seat_theater_first_2();
    let plan = ai.assess(&game, 0);
    // Find the city the legacy claim would pick first, then queue an
    // Archaeological Museum there.
    let mut probe = game.clone();
    ai.claim_culture_theaters(&mut probe, 0, &plan);
    let first = cities
        .iter()
        .copied()
        .find(|cid| probe.cities[cid].queue.first() == Some(&museum))
        .expect("fixture: one Theater city claims the first Art Museum");
    let dig_museum = Item::Building {
        building: crate::name!("archaeological_museum"),
    };
    game.cities.get_mut(&first).unwrap().queue = vec![dig_museum.clone()];
    game.board_written();

    let mut live = game.clone();
    ai.claim_culture_theaters(&mut live, 0, &plan);
    assert_eq!(
        live.cities[&first].queue.first(),
        Some(&dig_museum),
        "planning Culture seat keeps queued Archaeological Museum instead of overwriting with Art Museum"
    );
    assert!(
        cities
            .iter()
            .any(|&cid| cid != first && live.cities[&cid].queue.first() == Some(&museum)),
        "another Theater city opens the empire's first Art Museum instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_culture_theaters(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&first].queue.first(),
        Some(&museum),
        "frozen rival chair preserves legacy first Art Museum preemption"
    );
}
