//! A pantheon's improvement bonus is a plot yield: paid on worked plots only.
use super::*;

/// A city with two Quarries it owns, a Stone Circles pantheon, and people
/// to work exactly one of them.
fn quarry_city() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(1, 24, 16, 91_172, 100, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let center = game.cities[&city].pos;
    let mut plots: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|&p| p != center && !game.map.tiles[&p].terrain.as_str().contains("coast"))
        .collect();
    plots.sort();
    let (a, b) = (plots[0], plots[1]);
    for p in &plots {
        let tile = game.map.tiles.get_mut(p).unwrap();
        tile.terrain = crate::name!("tundra");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for p in [a, b] {
        let tile = game.map.tiles.get_mut(&p).unwrap();
        tile.terrain = crate::name!("plains");
        tile.resource = Some(crate::name!("stone"));
        tile.improvement = Some(crate::name!("quarry"));
    }
    game.players[0].pantheon = Some("stone_circles".to_string());
    game.cities.get_mut(&city).unwrap().pop = 1;
    game.board_written();
    (game, city, a, b)
}

#[test]
fn stone_circles_pays_the_worked_quarry_only() {
    let (game, city, a, b) = quarry_city();
    let plan = game.city_citizen_plan(city);
    let worked: Vec<Pos> = plan.worked_tiles.iter().copied().filter(|p| *p == a || *p == b).collect();
    assert_eq!(worked.len(), 1, "one citizen, one quarry: {:?}", plan.worked_tiles);
    let faith = game.city_yields_model(city).faith;
    let mut without = game.clone();
    without.players[0].pantheon = None;
    without.board_written();
    let base = without.city_yields_model(city).faith;
    // Stone Circles is +2 Faith a Quarry: one worked Quarry, +2.
    assert_eq!(faith - base, 2.0, "with {faith}, without {base}");
}
