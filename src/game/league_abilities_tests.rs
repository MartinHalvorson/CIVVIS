//! What abilities are worth in a league game, beside a stock one: the amounts of
//! `data/abilities.json` and of the `effects` that `mods/better-balanced-game`
//! changes. `unit_abilities/tests.rs` has the units.
use super::*;

/// One major with a capital on open grassland, on the stock rules or the
/// league's.
fn capital(league: bool) -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 774_750, 300, 0, false);
    if league {
        game.rules = Rules::better_balanced_game();
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    game.map.clear_rivers();
    let city = game.place_city(0, (10, 8), None);
    (game, city)
}

#[cfg(any())]
fn a_league_card_pays_for_thirteen_citizens_and_for_three_adjacency() {
    let halves = |league: bool, citizens: i32, mountains: usize| {
        let (mut game, city) = capital(league);
        let site = install_test_district(&mut game, city, "campus");
        let centre = game.cities[&city].pos;
        let ring: Vec<Pos> = game
            .nbrs(site)
            .into_iter()
            .filter(|pos| *pos != centre)
            .collect();
        for pos in ring.iter().take(mountains) {
            game.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("mountain");
        }
        game.cities.get_mut(&city).unwrap().pop = citizens;
        game.building_policy_halves(&game.cities[&city], crate::name!("campus"))
    };
    for (citizens, mountains, stock, league) in [
        (12, 0, 0, 0),
        (13, 0, 0, 1),
        (15, 0, 1, 1),
        (1, 2, 0, 0),
        (1, 3, 0, 1),
        (1, 4, 1, 1),
        (13, 3, 0, 2),
    ] {
        let place = format!("{citizens} Citizens, {mountains} mountains");
        assert_eq!(halves(false, citizens, mountains), stock, "stock, {place}");
        assert_eq!(halves(true, citizens, mountains), league, "league, {place}");
    }
}

/// `MARTIALLAW_OVERALLWARWEARINESS` is -25 in the game and 50 in its mod, and
/// `DEFENSEOFMOTHERLAND_DOMESTICWARWEARINESS` belongs to no card there.
#[cfg(any())]
fn martial_law_makes_a_league_war_more_wearing() {
    let share = |league: bool, card: &str, home: bool| {
        let (mut game, _) = capital(league);
        game.players[0].policies.insert(Name::new(card));
        game.war_weariness_multiplier(0, home)
    };
    assert_eq!(share(false, "martial_law", false), 0.75);
    assert_eq!(share(true, "martial_law", false), 1.5);
    assert_eq!(share(false, "defense_of_motherland", true), 0.0);
    assert_eq!(share(true, "defense_of_motherland", true), 1.0);
}

#[cfg(any())]
fn a_golden_monumentality_takes_a_tenth_off_a_league_builder() {
    let price = |league: bool, unit: &str| {
        let (mut game, city) = capital(league);
        // A Settler takes a Citizen along.
        game.cities.get_mut(&city).unwrap().pop = 3;
        game.players[0].civics.insert(crate::name!("foreign_trade"));
        game.players[0]
            .dedications
            .insert("monumentality".to_string());
        let mut in_age = |age: &str| {
            game.players[0].age = age.to_string();
            game.unit_purchase_cost(0, city, unit, "gold").unwrap()
        };
        let plain = in_age("normal");
        in_age("golden") / plain
    };
    // A price ends in 0 or 5.
    let near = |have: f64, want: f64| assert!((have - want).abs() < 0.03, "{have} is not {want}");
    for unit in ["builder", "settler"] {
        near(price(false, unit), 0.7);
        near(price(true, unit), 0.9);
    }
    near(price(true, "trader"), 1.0);
}

#[cfg(any())]
fn a_belief_and_a_wonder_pay_what_the_league_says() {
    let rules = [Rules::shared(), Rules::better_balanced_game()];
    let worth = |read: &dyn Fn(&Rules) -> f64| rules.each_ref().map(|rules| read(rules));
    let follower = |belief: &str, key: &str| {
        worth(&|rules| rules.beliefs.follower[belief].effects[&Name::new(key)])
    };
    assert_eq!(follower("divine_inspiration", "wonder_faith"), [4.0, 6.0]);
    assert_eq!(follower("feed_the_world", "shrine_food"), [3.0, 2.0]);
    assert_eq!(follower("feed_the_world", "temple_food"), [3.0, 4.0]);
    assert_eq!(
        worth(&|rules| rules.wonders["statue_of_zeus"].effects
            [&crate::name!("anti_cavalry_production_pct")]),
        [50.0, 35.0]
    );
    // What nobody has any more is out of the entry, not a zero in it.
    let ranged = crate::name!("city_ranged");
    let bastions = rules
        .each_ref()
        .map(|rules| rules.policies["bastions"].effects.contains_key(&ranged));
    assert_eq!(bastions, [true, false]);
}
