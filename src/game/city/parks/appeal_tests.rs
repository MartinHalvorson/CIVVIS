//! A Natural Wonder, a Mountain and water have an Appeal of their own.
use super::*;

/// A city's land with one tile of `terrain` and `feature` beside a mine, a
/// Rainforest and a River, and the position of that tile.
fn beside_a_mine(terrain: &str, feature: Option<&str>) -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 24, 16, 64_821, 40, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let center = (10, 8);
    for pos in game.map.disk(center, 3) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    let city = game.found_city_for(0, center, None);
    let at = game.nbrs(center)[0];
    let around: Vec<Pos> = game.nbrs(at).into_iter().filter(|p| *p != center).collect();
    game.map.tiles.get_mut(&around[0]).unwrap().improvement = Some(crate::name!("mine"));
    game.map.tiles.get_mut(&around[1]).unwrap().feature = Some(crate::name!("jungle"));
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.terrain = Name::new(terrain);
    tile.feature = feature.map(Name::new);
    (game, city, at)
}

#[cfg(any())]
fn a_wonder_a_mountain_and_water_do_not_look_at_their_neighbours() {
    for (terrain, feature, appeal) in [
        ("mountain", None, 4),
        ("mountain", Some("volcano"), 4),
        ("plains", Some("torres_del_paine"), 5),
        ("coast", Some("great_barrier_reef"), 5),
        ("coast", None, 0),
        ("lake", None, 0),
        // Plain ground does: a mine and a Rainforest take 1 each.
        ("plains", None, -2),
    ] {
        let (game, _, at) = beside_a_mine(terrain, feature);
        assert_eq!(game.tile_appeal(at), appeal, "{terrain} {feature:?}");
    }
}

#[cfg(any())]
fn the_eiffel_tower_lifts_wonders_and_mountains_but_not_water() {
    for (terrain, feature, appeal) in [
        ("mountain", None, 6),
        ("plains", Some("torres_del_paine"), 7),
        ("coast", Some("great_barrier_reef"), 7),
        ("coast", None, 0),
        ("plains", None, 0),
    ] {
        let (mut game, city, at) = beside_a_mine(terrain, feature);
        let center = game.cities[&city].pos;
        game.cities
            .get_mut(&city)
            .unwrap()
            .wonders
            .insert(crate::name!("eiffel_tower"), center);
        assert_eq!(game.tile_appeal(at), appeal, "{terrain} {feature:?}");
    }
}

#[cfg(any())]
fn unowned_ground_reads_the_same_from_the_full_map_pass() {
    for (terrain, feature, appeal) in [
        ("mountain", None, 4),
        ("plains", Some("torres_del_paine"), 5),
        ("coast", None, 0),
    ] {
        let (mut game, _, at) = beside_a_mine(terrain, feature);
        game.map.tiles.get_mut(&at).unwrap().owner_city = None;
        let _scope = game.query_memo();
        game.prepare_unowned_appeal();
        assert_eq!(
            game.memo.appeal.entries().unwrap().get(&at),
            Some(&appeal),
            "{terrain} {feature:?}"
        );
    }
}

/// Pillage costs a neighbour 1 on top of what the improvement or district there
/// does to it, which goes on.
#[cfg(any())]
fn pillaged_land_keeps_its_own_appeal() {
    let (mut game, _, at) = beside_a_mine("plains", None);
    let mine = game
        .nbrs(at)
        .into_iter()
        .find(|pos| game.map.tiles[pos].improvement.is_some())
        .unwrap();
    for (improvement, district, whole) in [
        (Some("mine"), None, -2),
        (Some("farm"), None, -1),
        (Some("sphinx"), None, 1),
        (None, Some("holy_site"), 0),
        (None, Some("campus"), -1),
        (None, Some("industrial_zone"), -2),
    ] {
        for (pillaged, appeal) in [(false, whole), (true, whole - 1)] {
            let tile = game.map.tiles.get_mut(&mine).unwrap();
            tile.improvement = improvement.map(Name::new);
            tile.district = district.map(Name::new);
            tile.pillaged = pillaged;
            assert_eq!(
                game.tile_appeal(at),
                appeal,
                "{improvement:?} {district:?} pillaged: {pillaged}"
            );
        }
    }
}
