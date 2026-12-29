use super::*;
use crate::setup::BaseRuleset;

/// Player 0 plays `civ` on a map of one flat, dry `terrain`, with no units.
fn board(civ: &str, terrain: &str) -> Game {
    board_for(BaseRuleset::Civ6, civ, terrain)
}

fn board_for(base_ruleset: BaseRuleset, civ: &str, terrain: &str) -> Game {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 86_941, 200, 0)
    });
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = Name::new(terrain);
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Rome".to_string();
    g
}

fn food_production_faith(yields: Yields) -> (f64, f64, f64) {
    (yields.food, yields.production, yields.faith)
}

#[cfg(any())]
fn league_tundra_only_adds_production_outside_the_center() {
    let center = (12, 12);
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let read = |civ: &str| {
            let mut g = board_for(base, civ, "tundra");
            let cid = g.place_city(0, center, None);
            let next = g.nbrs(center)[0];
            let flat = food_production_faith(g.modeled_tile_yields(next));
            let income = g.city_yields(cid);
            g.map.tiles.get_mut(&next).unwrap().hills = true;
            let hills = food_production_faith(g.modeled_tile_yields(next));
            let home = food_production_faith(g.modeled_tile_yields(center));
            (home, flat, hills, income)
        };
        let (home, flat, hills, russian) = read("Russia");
        let (roman_home, _, _, roman) = read("Rome");
        assert_eq!(home, roman_home);
        assert_eq!(flat, (1.0, 1.0, 0.0));
        assert_eq!(hills, (1.0, 2.0, 0.0));
        assert_eq!(russian.production, roman.production + 1.0);
        assert_eq!(russian.faith, roman.faith);
    }
}

#[cfg(any())]
fn league_tundra_food_needs_both_lavra_and_temple_in_the_city() {
    let center = (12, 12);
    for (base, terrain, hills, district, extra) in [
        (BaseRuleset::Bbg, "tundra", false, "lavra", 1.0),
        (BaseRuleset::CplPractice, "tundra", true, "lavra", 1.0),
        (BaseRuleset::Bbg, "grassland", false, "lavra", 0.0),
        (BaseRuleset::Bbg, "tundra", false, "holy_site", 0.0),
        (BaseRuleset::Civ6, "tundra", false, "lavra", 0.0),
    ] {
        let mut g = board_for(base, "Russia", terrain);
        g.map.tiles.get_mut(&center).unwrap().hills = hills;
        let id = g.place_city(0, center, None);
        let near = g.nbrs(center)[0];
        let site = g.nbrs(center)[1];
        let before = g.modeled_tile_yields(center).food;
        let nearby = g.modeled_tile_yields(near).food;
        let name = Name::new(district);
        g.map.tiles.get_mut(&site).unwrap().district = Some(name);
        g.cities.get_mut(&id).unwrap().districts.insert(name, site);
        g.cities
            .get_mut(&id)
            .unwrap()
            .buildings
            .push(crate::name!("shrine"));
        assert_eq!(g.modeled_tile_yields(center).food, before);
        let temple = crate::name!("temple");
        g.cities.get_mut(&id).unwrap().buildings.push(temple);
        assert_eq!(g.modeled_tile_yields(center).food, before + extra);
        assert_eq!(g.modeled_tile_yields(near).food, nearby);
        g.cities
            .get_mut(&id)
            .unwrap()
            .pillaged_buildings
            .insert(temple);
        assert_eq!(g.modeled_tile_yields(center).food, before);
        g.cities
            .get_mut(&id)
            .unwrap()
            .pillaged_buildings
            .remove(&temple);
        g.map.tiles.get_mut(&site).unwrap().pillaged = true;
        assert_eq!(g.modeled_tile_yields(center).food, before);
    }
}

/// Live 2026-12-23: bare Tundra 1/0/0 and ours 1/1/1, Tundra Hills 1/1/0 and
/// ours 1/2/1. Other ground, other civilizations and land nobody owns pay
/// what they always paid.
#[cfg(any())]
fn tundra_pays_russia_a_faith_and_a_production() {
    let center = (12, 12);
    let read = |civ: &str, terrain: &str, hills: bool| {
        let mut g = board(civ, terrain);
        g.place_city(0, center, None);
        let near = g.nbrs(center)[0];
        g.map.tiles.get_mut(&near).unwrap().hills = hills;
        food_production_faith(g.modeled_tile_yields(near))
    };
    assert_eq!(read("Russia", "tundra", false), (1.0, 1.0, 1.0));
    assert_eq!(read("Russia", "tundra", true), (1.0, 2.0, 1.0));
    assert_eq!(read("Rome", "tundra", false), (1.0, 0.0, 0.0));
    assert_eq!(
        read("Russia", "grassland", false),
        read("Rome", "grassland", false)
    );
    let mut g = board("Russia", "tundra");
    g.place_city(0, center, None);
    assert_eq!(
        food_production_faith(g.modeled_tile_yields((30, 12))),
        (1.0, 0.0, 0.0),
        "unowned"
    );
}

/// The City Center's bonus comes on top of its minimum: 2/2/1 on flat Tundra,
/// where Rome has 2/1/0. The city's own yields read the same plots: a point of
/// each from the center and one from the tile its citizen works.
#[cfg(any())]
fn the_center_is_paid_on_top_of_its_minimum() {
    let read = |civ: &str| {
        let mut g = board(civ, "tundra");
        let cid = g.place_city(0, (12, 12), None);
        assert_eq!(g.cities[&cid].pop, 1);
        (g.modeled_tile_yields((12, 12)), g.city_yields(cid))
    };
    let (center, russia) = read("Russia");
    assert_eq!(food_production_faith(center), (2.0, 2.0, 1.0));
    let (_, rome) = read("Rome");
    assert_eq!(russia.faith - rome.faith, 2.0);
    assert_eq!(russia.production - rome.production, 2.0);
    assert_eq!(russia.food, rome.food);
}

/// Eleven tiles beside the center: the first ring and the five cheapest of the
/// second, a resource first. A first-ring tile a neighbour holds is made up
/// from the second ring. Rome opens on its first ring alone.
#[cfg(any())]
fn a_new_russian_city_opens_with_eleven_tiles() {
    let center = (12, 12);
    let ring = |g: &Game, cid: u32, n: i32| {
        g.cities[&cid]
            .owned_tiles
            .iter()
            .filter(|&&pos| g.wdist(pos, center) == n)
            .count()
    };
    let mut g = board("Russia", "plains");
    let deer = *g
        .map
        .disk(center, 2)
        .iter()
        .filter(|&&pos| g.wdist(pos, center) == 2)
        .max()
        .unwrap();
    g.map.tiles.get_mut(&deer).unwrap().resource = Some(crate::name!("deer"));
    let taken = {
        let mut crowded = g.clone();
        let near = crowded.nbrs(center)[0];
        crowded.map.tiles.get_mut(&near).unwrap().owner_city = Some(9_999);
        let cid = crowded.place_city(0, center, None);
        (ring(&crowded, cid, 1), ring(&crowded, cid, 2))
    };
    assert_eq!(taken, (5, 6));
    let cid = g.place_city(0, center, None);
    assert_eq!((ring(&g, cid, 1), ring(&g, cid, 2)), (6, 5));
    assert!(g.cities[&cid].owned_tiles.contains(&deer), "resource first");
    for pos in &g.cities[&cid].owned_tiles {
        assert_eq!(g.map.tiles[pos].owner_city, Some(cid));
    }
    let mut rome = board("Rome", "plains");
    let cid = rome.place_city(0, center, None);
    assert_eq!((ring(&rome, cid, 1), ring(&rome, cid, 2)), (6, 0));
}

/// What a site would do for Loyalty is forecast straight off the board, and a city founded
/// there says the same: also where its land past the free ring holds what lifts it. An
/// improved luxury somebody left there is worth 3 Loyalty to a city short of an Amenity.
#[cfg(any())]
fn a_loyalty_forecast_sees_the_land_a_city_opens_with() {
    let site = (12, 12);
    let past_the_ring = |g: &Game| {
        let mut second = g.map.disk(site, 2).into_iter();
        second.find(|&pos| g.wdist(pos, site) == 2).unwrap()
    };
    let agree = |g: &Game, what: &str| -> f64 {
        let ctx = g.loyalty_empire_ctx(0);
        let mut founded = g.clone();
        let cid = founded.place_city(0, site, None);
        let told = founded.settlement_loyalty_per_turn(&founded.cities[&cid]);
        let forecast = g.speculative_settlement_loyalty_per_turn(0, site, Some(&ctx));
        assert_eq!(forecast, told, "{what}");
        told
    };
    let with_a_capital = |civ: &str| {
        let mut g = board(civ, "plains");
        g.place_city(0, (24, 12), None);
        g
    };
    let leave = |g: &mut Game, at: Pos, resource: Option<&str>, improvement: &str| {
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.resource = resource.map(Name::new);
        tile.improvement = Some(Name::new(improvement));
        g.board_written();
    };

    // Russia takes five tiles past the ring.
    let plain = with_a_capital("Russia");
    let at = past_the_ring(&plain);
    let without = agree(&plain, "bare land");
    let mut wine = plain.clone();
    leave(&mut wine, at, Some("wine"), "plantation");
    assert_eq!(agree(&wine, "a luxury left improved"), without + 3.0);
    let mut museum = plain.clone();
    leave(&mut museum, at, None, "open_air_museum");
    assert!(agree(&museum, "a museum left standing") >= without);

    // Rome takes one, for the tile of its ring that is somebody else's.
    let mut whole = with_a_capital("Rome");
    leave(&mut whole, at, Some("wine"), "plantation");
    let missed = agree(&whole, "Rome with its ring whole");
    let mut crowded = whole.clone();
    let theirs = crowded.place_city(1, (12, 16), None);
    // Their Citizens press on the city once the two have met, as founding it makes them.
    for pid in 0..2 {
        crowded.players[pid].met.insert(1 - pid);
    }
    let near = crowded.nbrs(site)[0];
    let tile = crowded.map.tiles.get_mut(&near).unwrap();
    tile.change_hands(Some(theirs));
    (crowded.cities.get_mut(&theirs).unwrap())
        .owned_tiles
        .push(near);
    crowded.board_written();
    let mut bare = crowded.clone();
    leave(&mut bare, at, None, "farm");
    let taken = agree(&crowded, "Rome with a tile of its ring taken");
    let by = taken - agree(&bare, "and nothing there");
    assert!((by - 3.0).abs() < 1e-9, "{by}");
    assert!(missed < without + 3.0);
}
