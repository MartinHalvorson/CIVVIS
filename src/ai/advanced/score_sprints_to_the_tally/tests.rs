use super::*;

/// The fixture's turn limit.
const LIMIT: u32 = 180;

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    if gene {}
    ai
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

/// A project scores nothing: the claim replaces it with the menu's best
/// points per Production, at least every building's rate.
#[test]
fn a_project_head_gives_way_to_the_best_offer() {
    let (mut game, city) = late_city();
    head(&mut game, city, project());
    let ai = seat(true);
    let plan = ai.assess(&game, 0);
    let rest = left(&game);
    let best = ai
        .score_sprint_best(&game, 0, city, rest, None)
        .expect("fixture: something on the menu finishes in twenty turns");
    for item in game.producible_items(0, city) {
        if let Item::Building { building } = &item {
            if game.rules.buildings[building].wonder {
                continue;
            }
            if let Some(offer) = ai.score_sprint_offer(&game, 0, city, &item, rest) {
                assert!(
                    best.rate() >= offer.rate(),
                    "{item:?} pays more than {best:?}"
                );
            }
        }
    }
    assert!(ai
        .score_sprint_offer(&game, 0, city, &project(), rest)
        .is_none());
    ai.claim_score_sprint_queues(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&best.item));
}

/// A head that scores keeps its place against an offer within the slack.
#[test]
fn a_scoring_head_keeps_its_place() {
    let (mut game, city) = late_city();
    let ai = seat(true);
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
    let ai = seat(true);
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
        rush: false,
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
fn native_sprint_credits_the_specialty_family_and_the_specialty_replacement() {
    let (mut g, _, _, _) = close_host_duel();
    for (name, points) in [
        ("campus", 2.0),
        ("cothon", 4.0),
        ("thanh", 2.0),
        ("aqueduct", 0.0),
        ("bath", 0.0),
        ("canal", 0.0),
        ("dam", 0.0),
        ("neighborhood", 0.0),
        ("mbanza", 0.0),
        ("spaceport", 0.0),
    ] {
        let district = Name::new(name);
        assert!(g.rules.districts.contains_key(district), "{name}");
        assert_eq!(
            AdvancedAi::score_sprint_district_points(&g, 0, district),
            points,
            "{name}"
        );
    }
    let bath = crate::name!("bath");
    assert_eq!(AdvancedAi::score_sprint_district_points(&g, 1, bath), 4.0);
    g.host_observed = Default::default();
    assert_eq!(AdvancedAi::score_sprint_district_points(&g, 0, bath), 4.0);
    assert_eq!(
        AdvancedAi::score_sprint_district_points(&g, 0, crate::name!("neighborhood")),
        2.0
    );
}

#[test]
fn a_native_neighborhood_only_scores_through_a_new_building_that_fits() {
    let (mut g, cid, _, _) = close_host_duel();
    let ai = seat(true);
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

/// The Gold above the reserve buys the building with the fewest Gold a
/// point, and nothing it cannot pay for.
#[test]
fn gold_buys_the_fewest_gold_a_point() {
    let (mut game, city) = late_city();
    let ai = seat(true);
    let (cheapest, price) = cheapest_gold_building(&mut game);
    assert!(game.cities[&city].buildings.iter().all(|b| *b != cheapest));
    // Enough for the cheapest only.
    let bank = TALLY_SPRINT_GOLD_RESERVE + price + 1.0;
    game.players[0].gold = bank;
    let plan = ai.assess(&game, 0);
    ai.score_sprint_purchases(&mut game, 0, &plan);
    assert!(
        game.cities[&city].buildings.contains(&cheapest),
        "the cheapest building a point was bought"
    );
    assert!((game.players[0].gold - (bank - price)).abs() < 1e-6);
    assert!(game.players[0].gold + 1e-6 >= TALLY_SPRINT_GOLD_RESERVE);
}

/// Below the reserve nothing is bought.
#[test]
fn the_reserve_stays_in_the_bank() {
    let (mut game, city) = late_city();
    let ai = seat(true);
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

fn seat_two() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    ai
}

/// The Great Person classes the fixture offers whose patronage applies in
/// both currencies with a deep bank.
fn patronizable(game: &Game) -> Vec<String> {
    let classes: std::collections::BTreeSet<String> = game
        .rules
        .great_people
        .values()
        .map(|person| person.kind.clone())
        .collect();
    classes
        .into_iter()
        .filter(|kind| {
            ["gold", "faith"].iter().all(|currency| {
                let mut g = game.clone();
                g.players[0].gold = 1_000_000.0;
                g.players[0].faith = 1_000_000.0;
                g.players[0].gpp.insert(kind.clone(), 0.0);
                g.apply(
                    0,
                    &Action::PatronizeGreatPerson {
                        kind: kind.clone(),
                        currency: currency.to_string(),
                    },
                )
                .is_ok()
            })
        })
        .collect()
}

/// Offers one patronizable class only, with none of its points earned.
fn one_great_person(game: &mut Game) -> String {
    let kind = patronizable(game)
        .into_iter()
        .next()
        .expect("fixture: a Great Person the seat can patronize");
    game.players[0].live_great_person_offers = Some([kind.clone()].into_iter().collect());
    game.players[0].gpp.insert(kind.clone(), 0.0);
    kind
}

/// Great People of `kind` recruited: a live-offer board counts a native
/// recruitment in `gp_claimed` (`claim_great_person`).
fn claimed(game: &Game, kind: &str) -> i64 {
    game.players[0].gp_claimed.get(kind).copied().unwrap_or(0)
}

fn great_person_buy<'a>(buys: &'a [SprintBuy], kind: &str) -> &'a SprintBuy {
    buys.iter()
        .find(|buy| {
            matches!(&buy.action, Action::PatronizeGreatPerson { kind: offered, .. }
                if offered == kind)
        })
        .expect("the class is on the menu")
}

/// A Great Person whose points the Gold pays more than half of is five
/// points and the patronage moment's three; one already over half earned
/// pays the recruitment moment's one.
#[test]
fn a_great_person_is_priced_with_its_moment() {
    let (mut game, _) = late_city();
    let kind = one_great_person(&mut game);
    let ai = seat_two();
    let none = BTreeMap::new();
    let over_half =
        great_person_buy(&ai.score_sprint_menu(&game, 0, "gold", true, &none), &kind).clone();
    assert_eq!((over_half.points, over_half.era), (5.0 + 3.0, 3.0));
    let faith =
        great_person_buy(&ai.score_sprint_menu(&game, 0, "faith", true, &none), &kind).clone();
    assert_eq!((faith.points, faith.era), (5.0 + 3.0, 3.0));
    let cost = game.gp_cost(0, &kind);
    game.players[0].gpp.insert(kind.clone(), 0.75 * cost);
    let earned =
        great_person_buy(&ai.score_sprint_menu(&game, 0, "gold", true, &none), &kind).clone();
    assert_eq!((earned.points, earned.era), (5.0 + 1.0, 1.0));
    assert_eq!(ai.score_sprint_era_note(3.0), " (3.0 of them Era Score)");
}

/// A wonder of the world's era is fifteen points and its moment's four,
/// both times the chance to finish first, as in version 1.
#[test]
fn a_wonder_is_priced_fifteen_plus_four() {
    let (mut game, city) = late_city();
    let techs: Vec<Name> = game
        .rules
        .techs
        .iter()
        .filter(|(_, node)| node.era <= 1)
        .map(|(name, _)| *name)
        .collect();
    let civics: Vec<Name> = game
        .rules
        .civics
        .iter()
        .filter(|(_, node)| node.era <= 1)
        .map(|(name, _)| *name)
        .collect();
    game.players[0].techs.extend(techs);
    game.players[0].civics.extend(civics);
    let world = game.world_era;
    let wonder = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| {
            matches!(item, Item::Wonder { wonder, .. }
                if AdvancedAi::score_wonder_era(&game, wonder) >= world)
        })
        .expect("fixture: a wonder of the world's era on the menu");
    let cost = game.item_cost_for_city(0, city, &wonder);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&wonder), (cost - 10.0).max(0.0));
    let rest = left(&game);
    let offer = seat_two()
        .score_sprint_offer(&game, 0, city, &wonder, rest)
        .expect("a wonder that finishes in time scores");
    let Item::Wonder { wonder: name, .. } = &wonder else {
        unreachable!()
    };
    let era = AdvancedAi::score_wonder_era(&game, name);
    let chance = AdvancedAi::score_wonder_chance(era, world, offer.turns);
    assert!((offer.points - (15.0 + 4.0) * chance).abs() < 1e-9);
    assert!((offer.era - 4.0 * chance).abs() < 1e-9);
    assert_eq!(
        seat(true).score_sprint_offer(&game, 0, city, &wonder, rest),
        Some(offer),
        "version 1 prices it the same"
    );
}
