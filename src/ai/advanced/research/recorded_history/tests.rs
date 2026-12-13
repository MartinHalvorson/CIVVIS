use super::*;

const SITE: crate::Pos = (12, 9);

fn board() -> (Game, u32, AdvancedAi) {
    let mut game = Game::new_full(2, 32, 20, 728_001, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
    }
    let city = game.found_city_for(0, (12, 10), None);
    game.map.tiles.get_mut(&(13, 9)).unwrap().terrain = crate::name!("mountain");
    game.map.tiles.get_mut(&SITE).unwrap().district = Some(crate::name!("campus"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), SITE);
    game.turn = 55;
    game.current = 0;
    let player = &mut game.players[0];
    player.civ = "Rome".to_string();
    player.research = Some("pottery".to_string());
    player.civics = [
        "code_of_laws",
        "foreign_trade",
        "early_empire",
        "craftsmanship",
        "state_workforce",
        "political_philosophy",
        "games_recreation",
        "defensive_tactics",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    player.boosted_civics = [crate::name!("mysticism"), crate::name!("recorded_history")].into();
    player.government = Some("classical_republic".to_string());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_government_ladder_2();
    ai.enable_beeline_orders_by_value();
    ai.enable_boost_first_research();
    (game, city, ai)
}

fn pick(game: &Game, ai: &AdvancedAi) -> String {
    let mut next = game.clone();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };
    ai.advanced_research(&mut next, 0, &plan);
    next.players[0].civic.clone().unwrap()
}

#[test]
fn the_science_seat_can_open_natural_philosophy_without_leaving_the_government_route() {
    let (mut g, _, ai) = board();
    assert_eq!(
        ai.government_ladder_goal(&g, 0, GrandStrategy::Science),
        Some("divine_right")
    );
    assert_eq!(pick(&g, &ai), "drama_poetry");
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    assert_eq!(pick(&g, &ai), "recorded_history");
    let mut pillaged = g.clone();
    pillaged.map.tiles.get_mut(&SITE).unwrap().pillaged = true;
    assert_eq!(pick(&pillaged, &ai), "mysticism");
    g.players[0].civics.insert(crate::name!("recorded_history"));
    assert_eq!(pick(&g, &ai), "mysticism");
}

#[test]
fn only_a_paying_campus_and_an_earned_inspiration_can_reorder_these_steps() {
    let (mut g, city, ai) = board();
    let history = crate::name!("recorded_history");
    let ordinary = crate::name!("theology");
    let steps = [ordinary, history];
    let select =
        |g: &Game| ai.natural_philosophy_step(g, 0, GrandStrategy::Science, ordinary, &steps);
    assert_eq!(select(&g), Some(history));
    assert_eq!(
        ai.natural_philosophy_step(&g, 0, GrandStrategy::Culture, ordinary, &steps),
        None
    );
    assert_eq!(
        ai.natural_philosophy_step(&g, 0, GrandStrategy::Science, ordinary, &[ordinary]),
        None
    );
    assert_eq!(
        ai.natural_philosophy_step(
            &g,
            0,
            GrandStrategy::Science,
            crate::name!("defensive_tactics"),
            &steps
        ),
        None
    );
    let mut locked = g.clone();
    locked.players[0].boosted_civics.remove(&history);
    assert_eq!(select(&locked), None);
    locked = g.clone();
    locked.players[0].religion = Some("buddhism".into());
    assert_eq!(select(&locked), None);
    g.map.tiles.get_mut(&(13, 9)).unwrap().terrain = crate::name!("grassland");
    assert_eq!(select(&g), None);
    let seowon = crate::name!("seowon");
    g.cities.get_mut(&city).unwrap().districts.clear();
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(seowon, SITE);
    g.map.tiles.get_mut(&SITE).unwrap().district = Some(seowon);
    assert_eq!(select(&g), Some(history));
}

#[test]
fn a_wonder_can_still_inspire_drama_and_poetry() {
    let (mut g, city, ai) = board();
    g.cities.get_mut(&city).unwrap().queue = vec![Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: (11, 10),
    }];
    assert_eq!(pick(&g, &ai), "mysticism");
    g.players[0]
        .boosted_civics
        .insert(crate::name!("drama_poetry"));
    assert_eq!(pick(&g, &ai), "drama_poetry");
}
