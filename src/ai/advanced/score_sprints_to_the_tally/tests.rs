use super::*;

/// The fixture's turn limit.
const LIMIT: u32 = 180;

fn seat() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Score)
}

/// One city of seven citizens with an empty queue, every unit removed, a few
/// early technologies and civics known, twenty turns before the limit.
fn late_city() -> (Game, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, LIMIT, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    for tech in [
        "pottery",
        "writing",
        "bronze_working",
        "masonry",
        "currency",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    for civic in ["code_of_laws", "craftsmanship", "drama_and_poetry"] {
        game.players[0].civics.insert(Name::new(civic));
    }
    let city = game.player_city_ids(0)[0];
    let home = game.cities.get_mut(&city).unwrap();
    home.pop = 7;
    home.queue.clear();
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = 0.0;
    game.players[0].faith = 0.0;
    game.turn = LIMIT - 20;
    (game, city)
}

fn head(game: &mut Game, cid: u32, item: Item) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.production = 0.0;
    city.queue.push(item);
}

fn project() -> Item {
    Item::Project {
        project: Name::new("bread_and_circuses"),
    }
}

fn left(game: &Game) -> u32 {
    LIMIT - game.turn + 1
}

/// A head that scores keeps its place against an offer within the slack.
#[test]
fn a_scoring_head_keeps_its_place() {
    let (mut game, city) = late_city();
    let ai = seat();
    let rest = left(&game);
    let best = ai
        .score_sprint_best(&game, 0, city, rest, None)
        .expect("fixture: something on the menu finishes in twenty turns");
    head(&mut game, city, best.item.clone());
    let plan = ai.assess(&game, 0);
    ai.claim_score_sprint_queues(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue, vec![best.item]);
}

/// Nothing starts that cannot finish before the tally: on the last turn an
/// item that needs more than one turn is no offer, and a city whose menu
/// holds nothing that finishes keeps its queue.
#[test]
fn nothing_starts_that_cannot_finish() {
    let (mut game, city) = late_city();
    let ai = seat();
    let monument = Item::Building {
        building: Name::new("monument"),
    };
    assert!(ai
        .score_sprint_offer(&game, 0, city, &monument, 21)
        .is_some());
    let turns = game.item_remaining_cost_for_city(0, city, &monument)
        / game.city_yields(city).production.max(0.5);
    assert!(turns > 1.0, "fixture: a Monument takes more than a turn");
    game.turn = LIMIT;
    assert!(ai
        .score_sprint_offer(&game, 0, city, &monument, 1)
        .is_none());
    head(&mut game, city, project());
    let plan = ai.assess(&game, 0);
    let before = game.cities[&city].queue.clone();
    ai.claim_score_sprint_queues(&mut game, 0, &plan);
    let after = &game.cities[&city].queue;
    if after != &before {
        let started = after.first().expect("a replaced head is an item");
        assert!(
            ai.score_sprint_offer(&game, 0, city, started, 1).is_some(),
            "{started:?} cannot finish on the last turn"
        );
    }
}

fn close_host_duel() -> (Game, u32, Item, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 936_221, 250, 0, false);
    g.units.clear();
    let capital = g.found_city_for(0, (5, 5), None);
    g.found_city_for(1, (17, 8), None);
    // This late synthetic city must not depend on whether the drawn leader
    // received a free Monument upon founding.
    let home = g.cities.get_mut(&capital).unwrap();
    home.buildings.clear();
    home.building_eras.clear();
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 249;
    g.victory_conditions = crate::game::VictoryConditions {
        score: true,
        domination: true,
        science: false,
        culture: false,
        religious: false,
        diplomatic: false,
    };
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    g.observed_score =
        std::sync::Arc::new(std::collections::BTreeMap::from([(0, 1_025), (1, 1_053)]));
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, capital, monument, plan)
}

fn native_quote(g: &mut Game, city: u32, item: &Item, turns: f64) {
    let mut quotes = (*g.host_buildable).clone();
    quotes.entry(city).or_default().insert(
        Game::production_block_key(item),
        crate::game::HostMenuEntry {
            cost: Some(56.0),
            turns: Some(turns),
        },
    );
    // A new host export invalidates the previous menu, just as in the live mirror.
    g.replace_host_menus(quotes, Default::default(), Default::default());
}

#[test]
fn a_district_pays_for_its_slot_and_a_unique_one_for_the_slot_it_replaces() {
    let (g, _, _, _) = close_host_duel();
    for (name, points) in [
        ("campus", 2),
        ("cothon", 4),
        ("thanh", 2),
        ("aqueduct", 0),
        ("bath", 0),
        ("canal", 0),
        ("dam", 0),
        ("neighborhood", 0),
        ("mbanza", 0),
        ("spaceport", 0),
    ] {
        let district = Name::new(name);
        assert!(g.rules.districts.contains_key(district), "{name}");
        assert_eq!(g.district_score(district), points, "{name}");
    }
}

#[test]
fn a_native_neighborhood_only_scores_through_a_new_building_that_fits() {
    let (mut g, cid, _, _) = close_host_duel();
    let ai = seat();
    let district = crate::name!("neighborhood");
    let item = Item::District {
        district,
        pos: (5, 6),
    };
    native_quote(&mut g, cid, &item, 1.0);
    assert!(ai.score_sprint_offer(&g, 0, cid, &item, 500).is_none());
    g.players[0].civics.insert(crate::name!("capitalism"));
    assert!(ai.score_sprint_offer(&g, 0, cid, &item, 1).is_none());
    let offer = ai.score_sprint_offer(&g, 0, cid, &item, 500).unwrap();
    assert_eq!(offer.points, 1.0);
    assert!(offer.cost > g.item_remaining_cost_for_city(0, cid, &item));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(district, (4, 5));
    assert!(ai.score_sprint_offer(&g, 0, cid, &item, 500).is_none());
}

#[test]
fn native_tally_does_not_start_the_same_world_wonder_in_a_second_city() {
    let (mut g, city, monument, plan) = close_host_duel();
    let other = g.found_city_for(0, (11, 13), None);
    let techs: Vec<_> = g
        .rules
        .techs
        .iter()
        .filter(|(_, t)| t.era <= 1)
        .map(|(n, _)| *n)
        .collect();
    let civics: Vec<_> = g
        .rules
        .civics
        .iter()
        .filter(|(_, c)| c.era <= 1)
        .map(|(n, _)| *n)
        .collect();
    g.players[0].techs.extend(techs);
    g.players[0].civics.extend(civics);
    let wonder = g
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { .. }))
        .expect("the ancient menu offers a legal wonder on this board");
    native_quote(&mut g, city, &wonder, 1.0);
    native_quote(&mut g, city, &monument, 1.0);
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let open = BTreeSet::new();
    assert_eq!(
        ai.score_sprint_best(&g, 0, city, 1, Some(&open))
            .unwrap()
            .item,
        wonder
    );
    // The frozen native menu still offers that world wonder in the first
    // city even though a separate queue has its paid foundation.
    head(&mut g, other, wonder.clone());
    ai.claim_score_sprint_queues(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue, vec![monument]);
    assert_eq!(g.cities[&other].queue, vec![wonder]);
}

#[test]
fn native_tally_keeps_finishers_and_defenders_and_requires_a_real_race() {
    let (mut g, city, monument, plan) = close_host_duel();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    native_quote(&mut g, city, &monument, 1.0);
    let current = project();
    head(&mut g, city, current.clone());
    native_quote(&mut g, city, &current, 1.0);
    ai.claim_score_sprint_queues(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue, vec![current]);

    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    head(&mut g, city, warrior.clone());
    native_quote(&mut g, city, &warrior, 3.0);
    g.at_war.insert((0, 1));
    ai.claim_score_sprint_queues(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue, vec![warrior]);

    let mut no_host = g.clone();
    no_host.host_observed = Default::default();
    assert_eq!(ai.native_close_score_left(&no_host, 0), None);
    let mut one_score = g.clone();
    std::sync::Arc::make_mut(&mut one_score.observed_score).remove(&1);
    assert_eq!(ai.native_close_score_left(&one_score, 0), None);
    let mut science = g.clone();
    science.victory_conditions.science = true;
    assert_eq!(ai.native_close_score_left(&science, 0), None);
    g.turn = 229;
    assert_eq!(ai.native_close_score_left(&g, 0), None);
    g.turn = 230;
    assert_eq!(ai.native_close_score_left(&g, 0), Some(21));
    std::sync::Arc::make_mut(&mut g.observed_score).insert(1, 1_625);
    assert_eq!(ai.native_close_score_left(&g, 0), None);
}

/// The cheapest building the city sells for Gold and its price, read with a
/// bank deep enough for the whole menu; asserts no Great Person costs as
/// little.
fn cheapest_gold_building(game: &mut Game) -> (Name, f64) {
    game.players[0].gold = 100_000.0;
    let buys = AdvancedAi::score_sprint_buys(game, 0, "gold");
    game.players[0].gold = 0.0;
    let (cheapest, price) = buys
        .iter()
        .filter_map(|buy| match &buy.action {
            Action::BuyBuilding { building, .. } => Some((*building, buy.price)),
            _ => None,
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("fixture: the city sells a building for Gold");
    assert!(
        buys.iter()
            .filter(|buy| matches!(buy.action, Action::PatronizeGreatPerson { .. }))
            .all(|buy| buy.price > price + 1.0),
        "fixture: no Great Person costs as little as the cheapest building"
    );
    (cheapest, price)
}

/// Below the reserve nothing is bought.
#[test]
fn the_reserve_stays_in_the_bank() {
    let (mut game, city) = late_city();
    let ai = seat();
    let (_, price) = cheapest_gold_building(&mut game);
    // One Gold short of the cheapest building over the reserve.
    let bank = TALLY_SPRINT_GOLD_RESERVE + price - 1.0;
    game.players[0].gold = bank;
    let before = game.cities[&city].buildings.clone();
    let plan = ai.assess(&game, 0);
    ai.score_sprint_purchases(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].buildings, before);
    assert_eq!(game.players[0].gold, bank);
}

// ---- `score-seat-sprints-to-the-tally-2` ----

/// RunUpTheScore shops for points in the middle of the game while it plays for
/// Score, with its queues and its bank, and leaves a Builder alone.
#[test]
fn the_mid_game_shopping_buys_points() {
    let (mut game, city) = late_city();
    // Turn 60 is turn 90 at Standard speed.
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 60;
    let (cheapest, price) = cheapest_gold_building(&mut game);
    let builder = Item::Unit {
        unit: Name::new("builder"),
    };
    let score = VictoryTarget::Score;
    for (plays, target, turn, shops) in [
        (true, score, 60, true),
        (true, score, 59, false),
        (true, VictoryTarget::Science, 60, false),
        (false, score, 60, false),
    ] {
        let mut game = game.clone();
        game.turn = turn;
        let mut ai = AdvancedAi::targeting(target);
        if plays {
            ai.play_for_points();
        }
        let plan = ai.assess(&game, 0);
        head(&mut game, city, project());
        ai.claim_score_sprint_queues(&mut game, 0, &plan);
        let took = game.cities[&city].queue.first() != Some(&project());
        assert_eq!(took, shops, "{plays} {target:?} {turn}: a project's queue");
        head(&mut game, city, builder.clone());
        ai.claim_score_sprint_queues(&mut game, 0, &plan);
        assert_eq!(game.cities[&city].queue, vec![builder.clone()]);
        game.players[0].gold = TALLY_SPRINT_GOLD_RESERVE + price + 1.0;
        ai.score_sprint_purchases(&mut game, 0, &plan);
        let bought = game.cities[&city].buildings.contains(&cheapest);
        assert_eq!(bought, shops, "{plays} {target:?} {turn}: the bank");
    }
}

/// That shopping never sets aside a civilian or a soldier the empire is short of.
#[test]
fn the_mid_game_shopping_leaves_the_units_it_needs() {
    let (mut game, city) = late_city();
    let unit = |name: &str| Item::Unit {
        unit: Name::new(name),
    };
    let leaves = |game: &mut Game, item: Item| {
        head(game, city, item);
        AdvancedAi::points_shopping_leaves(game, 0, city)
    };
    assert!(leaves(&mut game, unit("builder")));
    assert!(!leaves(&mut game, project()));
    assert!(leaves(&mut game, unit("warrior")), "no soldier yet");
    let home = game.cities[&city].pos;
    game.spawn_test_unit("warrior", 0, home);
    assert!(!leaves(&mut game, unit("warrior")), "one for the one city");
}
