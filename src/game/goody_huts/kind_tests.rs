//! Which kinds of reward a village can give, and how much each weighs: the
//! ranges the game logs for its two village rolls.
use super::*;

/// Player 0 with a Warrior in the field, one city, and no city-state met.
fn settled() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 6_106, 250, 1, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("an opening Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("the opening Settler founds");
    let finder = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "warrior")
        .expect("an opening Warrior");
    for player in game.players.iter_mut() {
        player.met.clear();
    }
    (game, finder)
}

fn meet_the_city_state(game: &mut Game) {
    let minor = (0..game.players.len())
        .find(|&pid| game.is_living_city_state(pid))
        .expect("a city-state");
    game.players[0].met.insert(minor);
    game.players[minor].met.insert(0);
}

fn out_of(rows: &[(impl Clone, i64)]) -> i64 {
    rows.iter().map(|(_, weight)| weight).sum()
}

#[cfg(any())]
fn a_kind_weighs_half_as_much_each_time() {
    let (mut game, finder) = settled();
    meet_the_city_state(&mut game);
    game.turn = 200;
    let total = |game: &Game| out_of(&game.village_kinds(0, Some(finder)));
    assert_eq!(total(&game), 5_600);
    // 5,600 and 5,200 are logged ranges; a third and a fourth time follow.
    for expected in [5_200, 5_000, 4_900] {
        *game.players[0]
            .counters
            .entry("village:gold".into())
            .or_insert(0) += 1;
        assert_eq!(total(&game), expected);
    }
    assert_eq!(game.players[1].counters.get("village:gold"), None);
}

#[cfg(any())]
fn a_village_remembers_the_kind_it_gave() {
    let (mut game, finder) = settled();
    let pos = game.units[&finder].pos;
    for villages in 1..=12 {
        game.roll_goody_reward(0, Some(finder), pos);
        let remembered: i64 = game.players[0]
            .counters
            .iter()
            .filter(|(key, _)| key.starts_with("village:"))
            .map(|(_, count)| count)
            .sum();
        assert_eq!(remembered, villages);
    }
}

#[cfg(any())]
fn a_kind_with_nothing_to_give_is_left_out() {
    let (mut game, finder) = settled();
    let kinds = |game: &Game, finder: Option<u32>| -> Vec<String> {
        game.village_kinds(0, finder)
            .iter()
            .map(|(kind, _)| kind.to_string())
            .collect()
    };
    // The game's first villages are rolled out of 4,000: Faith opens later,
    // and an Envoy needs a city-state to go to.
    game.turn = 1;
    assert_eq!(
        kinds(&game, Some(finder)),
        ["culture", "gold", "military", "science", "survivors"]
    );
    meet_the_city_state(&mut game);
    assert!(kinds(&game, Some(finder)).contains(&"diplomacy".to_string()));
    // Every survivor needs a unit to find them.
    assert!(!kinds(&game, None).contains(&"survivors".to_string()));
}

#[cfg(any())]
fn a_village_offers_only_gifts_of_use() {
    let (mut game, finder) = settled();
    let sub = |game: &Game, finder: Option<u32>, kind: &str| {
        out_of(&game.village_rewards(0, finder, kind))
    };
    // `StrategicResources`: 20 less while the player has none revealed, and
    // then borders have nothing military to find.
    game.players[0].techs.clear();
    assert_eq!(sub(&game, Some(finder), "military"), 55);
    assert_eq!(sub(&game, None, "military"), 0);
    game.players[0]
        .techs
        .insert(crate::name!("animal_husbandry"));

    // "Choosing a Sub Type" out of 75 for a healthy finder, 20 for borders.
    assert_eq!(sub(&game, Some(finder), "military"), 75);
    assert_eq!(sub(&game, None, "military"), 20);
    // A quarter of its health has to be gone.
    game.units.get_mut(&finder).unwrap().hp = 76;
    assert_eq!(sub(&game, Some(finder), "military"), 75);
    game.units.get_mut(&finder).unwrap().hp = 75;
    assert_eq!(sub(&game, Some(finder), "military"), 100);
    // No more to learn before it takes the promotion it has earned.
    let rows = |game: &Game| {
        let rows = game.village_rewards(0, Some(finder), "military");
        rows.into_iter().map(|(row, _)| row).collect::<Vec<_>>()
    };
    let lesson = "grant_experience".to_string();
    assert!(rows(&game).contains(&lesson));
    game.units.get_mut(&finder).unwrap().xp = 15;
    assert!(!rows(&game).contains(&lesson));

    // 75 for the survivors without a Trader, 100 when a route waits for one.
    game.turn = 200;
    assert_eq!(game.trade_capacity(0), 0);
    assert_eq!(sub(&game, Some(finder), "survivors"), 75);
    Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 1);
    assert_eq!(sub(&game, Some(finder), "survivors"), 100);
    let home = game.units[&finder].pos;
    // One that waits for a route takes no room.
    game.place_new_unit("trader", 0, home).expect("a Trader");
    assert_eq!(sub(&game, Some(finder), "survivors"), 100);
}

#[cfg(any())]
fn the_halving_ends_at_one() {
    let weights: Vec<i64> = (0..12).map(weight_of_a_kind).collect();
    assert_eq!(weights, [800, 400, 200, 100, 50, 25, 13, 6, 3, 2, 1, 1]);
}

#[cfg(any())]
fn resources_are_of_the_latest_era_with_room_for_them() {
    let (mut game, _) = settled();
    game.players[0].techs.clear();
    for tech in ["animal_husbandry", "bronze_working"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let seen = |game: &Game| {
        let mut seen: Vec<String> = game
            .strategics_with_room(0)
            .map(|(name, _)| name.to_string())
            .collect();
        seen.sort();
        seen
    };
    assert_eq!(seen(&game), ["horses", "iron"]);
    let cap = game.strategic_stockpile_capacity(0);
    let stock = &mut game.players[0].strategic_resources;
    stock.insert(crate::name!("iron"), cap);
    assert_eq!(seen(&game), ["horses"]);
    let stock = &mut game.players[0].strategic_resources;
    stock.insert(crate::name!("horses"), cap);
    assert!(seen(&game).is_empty());
}
