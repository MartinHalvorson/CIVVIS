//! `campus-before-the-army-2` stands aside where Diplomacy decides the game.
use super::*;
use crate::game::Action;
use crate::name::Name;

/// A seat of `majors` with four cities, Writing and no Campus.
fn lobby(majors: usize) -> (Game, u32) {
    let seed = crate::rng::fixture_seed("CAMPUSYIELDS", 912_001);
    let mut g = Game::new_full(majors, 60, 40, seed, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    while g.player_city_ids(0).len() < 4 {
        let clear = |tile: &&crate::world::Tile| {
            let far = |pos| g.wdist(pos, tile.pos);
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && tile.owner_city.is_none()
                && g.cities.values().all(|city| far(city.pos) >= 5)
                && g.cities.values().any(|city| far(city.pos) <= 9)
        };
        let site = g.map.tiles.values().filter(clear).map(|tile| tile.pos);
        let site = site.min().expect("room for four cities");
        g.found_city_for(0, site, None);
    }
    for tech in ["pottery", "writing", "mining", "bronze_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let capital = g.player_city_ids(0)[0];
    g.cities.get_mut(&capital).unwrap().pop = 5;
    (g, capital)
}

fn campus_first(g: &Game, city: u32) -> bool {
    let mut ai = BasicAi::new();
    ai.campus_before_the_army_2 = true;
    ai.w.city_target = 4.0;
    // Four cities, no Settler out, two Builders and no army.
    let pick = ai.pick_item(g, 0, city, 4, 0, 2, 1, 0, 0, 0, 0);
    matches!(pick, Some(Item::District { district, .. }) if g.district_family(district) == "campus")
}

#[cfg(any())]
fn the_campus_waits_only_where_a_large_lobby_can_win_by_diplomacy() {
    for (majors, diplomatic, first) in [
        (6, false, true),
        (6, true, false),
        (4, true, false),
        (3, true, true),
    ] {
        let (mut g, capital) = lobby(majors);
        g.victory_conditions.diplomatic = diplomatic;
        assert_eq!(
            campus_first(&g, capital),
            first,
            "{majors} majors, Diplomacy open: {diplomatic}"
        );
    }
}
