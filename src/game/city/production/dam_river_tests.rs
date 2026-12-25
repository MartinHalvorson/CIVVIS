//! A Dam is one per river, whoever owns the river, and the first one finished
//! takes it. The build list a city keeps must follow a Dam placed or cleared
//! anywhere on its river, however far from the city.
use super::*;

/// A city beside a long river: every tile of the row below its centre has a
/// river on both edges it shares with the next row, so each one is a
/// floodplains tile a Dam could stand on, and the whole row is one river.
/// Returns the board, the city and a floodplains tile twelve or more tiles
/// away on the same river.
fn city_on_a_long_river() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 44, 28, 73_905, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    let cid = game.found_city_for(0, pos, None);
    game.remove_unit(settler);
    game.turn = 60;
    game.cities.get_mut(&cid).unwrap().pop = 10;
    game.players[0].techs.insert(crate::name!("buttress"));

    let row = pos.1 + 1;
    assert!(row + 1 < game.map.height, "the river needs a row below it");
    let river_row: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|tile| tile.1 == row)
        .collect();
    for &tile in &river_row {
        for below in game.nbrs(tile) {
            if below.1 != row + 1 {
                continue;
            }
            let t = game.map.tiles.get_mut(&below).unwrap();
            t.terrain = crate::name!("grassland");
            t.hills = false;
            t.feature = None;
            assert!(game.map.set_river_edge(tile, below, true));
        }
        let t = game.map.tiles.get_mut(&tile).unwrap();
        t.terrain = crate::name!("grassland");
        t.hills = false;
        t.feature = Some(crate::name!("grassland_floodplains"));
        t.resource = None;
        t.improvement = None;
    }
    game.map.set_floodplains(vec![river_row.clone()]);
    let far = *river_row
        .iter()
        .filter(|&&tile| game.wdist(pos, tile) >= 12)
        .max_by_key(|&&tile| game.wdist(pos, tile))
        .expect("a far floodplains tile on the river");
    (game, cid, far)
}

/// Writes `district` on `tile` the way another seat's action would, which
/// also drops the production menus `Game::apply` clears.
fn build_on(game: &mut Game, tile: Pos, district: Option<Name>) {
    game.map.tiles.get_mut(&tile).unwrap().district = district;
    game.query_memo.producible.borrow_mut().clear();
}

fn offers_a_dam(game: &Game, cid: u32) -> bool {
    game.producible_items(0, cid)
        .iter()
        .any(|item| matches!(item, Item::District { district, .. } if district == "dam"))
}

/// ★ The city's Dam opens and closes with a Dam twelve tiles up the river,
/// on one board asked between the writes, the way a seat's turn asks it.
#[test]
fn a_dam_up_the_river_closes_and_opens_the_citys_dam() {
    let (mut game, cid, far) = city_on_a_long_river();
    assert!(offers_a_dam(&game, cid), "an open river offers a Dam");

    build_on(&mut game, far, Some(crate::name!("dam")));
    assert!(
        !offers_a_dam(&game, cid),
        "a Dam up the river takes the river"
    );
    assert!(
        !offers_a_dam(&game.clone(), cid),
        "a fresh copy agrees the river is taken"
    );

    build_on(&mut game, far, None);
    assert!(
        offers_a_dam(&game.clone(), cid),
        "a fresh copy sees the river open again"
    );
    assert!(
        offers_a_dam(&game, cid),
        "the Dam up the river is gone, so the river is open again"
    );
}

/// Lay a Dam's foundation for player `pid` in a new city beside `at`.
fn found_a_dam(game: &mut Game, pid: usize, at: Pos) -> u32 {
    let centre = game
        .nbrs(at)
        .into_iter()
        .find(|tile| tile.1 < at.1 && !game.map.tiles[tile].is_floodplain())
        .unwrap();
    let ground = game.map.tiles.get_mut(&centre).unwrap();
    ground.terrain = crate::name!("grassland");
    ground.feature = None;
    let city = game.place_city(pid, centre, None);
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.owner_city = Some(city);
    tile.district_foundation = Some(crate::world::DistrictFoundation {
        district: crate::name!("dam"),
        cost: 100.0,
    });
    let queued = Item::District {
        district: crate::name!("dam"),
        pos: at,
    };
    let rival = game.cities.get_mut(&city).unwrap();
    rival.queue = vec![queued];
    rival.production = 50.0;
    game.query_memo.producible.borrow_mut().clear();
    city
}

/// "Whichever player completes one first." On civvis-20261223T073909Z two
/// players had foundations on one river from turn 113 to turn 125, when the
/// second one's Dam was finished and the first one's foundation was gone.
#[test]
fn the_first_dam_finished_takes_the_river_and_the_others_work_on_it() {
    let (mut game, cid, far) = city_on_a_long_river();
    let rival = found_a_dam(&mut game, 1, far);
    assert!(
        offers_a_dam(&game, cid),
        "a rival's foundation takes nothing"
    );
    let site = game.district_sites(cid, crate::name!("dam"))[0];
    assert!(game.place_district_foundation(0, cid, "dam", site));
    assert!(game.map.tiles[&far].district_foundation.is_some());

    let dam = Item::District {
        district: crate::name!("dam"),
        pos: site,
    };
    assert!(game.complete_item(0, cid, &dam));
    assert_eq!(game.map.tiles[&far].district_foundation, None);
    assert!(game.cities[&rival].queue.is_empty());
    assert_eq!(game.cities[&rival].production, 0.0);
    assert!(!offers_a_dam(&game, rival), "the river is taken");
}

/// With a foundation of ours on the patch, 2 of 19 tiles were offered to our
/// other cities; with a rival's, 60 of 68.
#[test]
fn a_foundation_of_ones_own_keeps_the_river() {
    let (mut game, cid, far) = city_on_a_long_river();
    found_a_dam(&mut game, 0, far);
    assert!(!offers_a_dam(&game.clone(), cid));
    assert!(!offers_a_dam(&game, cid));
}

/// ★ Floodplains stay under a district, as Gathering Storm's
/// `ValidDistrictPlacement` keeps them, so a flood reaches a district on its
/// river until a Dam stands. Every district used to clear them: no flood ever
/// touched a district, and a Dam protected nothing built on its river.
#[test]
fn floodplains_stay_under_a_district_and_a_flood_reaches_it() {
    let (mut game, cid, _) = city_on_a_long_river();
    game.players[0].techs.insert(crate::name!("writing"));
    let site = game
        .district_sites(cid, crate::name!("campus"))
        .into_iter()
        .find(|tile| game.map.tiles[tile].feature == Some(crate::name!("grassland_floodplains")))
        .expect("a Campus site on the floodplains");
    assert!(game.place_district_foundation(0, cid, "campus", site));
    assert_eq!(
        game.map.tiles[&site].feature,
        Some(crate::name!("grassland_floodplains")),
        "the foundation keeps the floodplains"
    );
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    assert!(game.complete_item(0, cid, &campus));
    assert_eq!(game.map.tiles[&site].district, Some(crate::name!("campus")));
    assert_eq!(
        game.map.tiles[&site].feature,
        Some(crate::name!("grassland_floodplains")),
        "the finished Campus keeps the floodplains"
    );
    assert!(!game.map.tiles[&site].pillaged);
    std::sync::Arc::make_mut(&mut game.rules)
        .disasters
        .get_mut("river_flood")
        .unwrap()
        .damage[2]
        .district_pillaged = 1.0;
    game.resolve_flood(&[site], 3, &mut crate::rng::Rng::new(1));
    assert!(
        game.map.tiles[&site].pillaged,
        "the flood reaches the Campus"
    );
}
