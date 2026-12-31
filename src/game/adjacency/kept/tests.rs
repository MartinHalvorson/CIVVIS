//! A kept answer is given again only while everything it was read from is as it was.

use super::*;
use crate::game::adjacency::Kinds;
use crate::Pos;

const CAMPUS: &str = "campus";

/// What is done to a neighbour, and how many of a kind there are then.
type Change = (&'static str, fn(&mut Tile), Kinds, usize);

/// Two Roman cities, and flat ground of the first one's around a district far from both.
fn board(district: &str) -> (Game, Pos, [u32; 2]) {
    let mut g = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
    let cities = [0, 1].map(|pid| {
        g.players[pid].civ = "Rome".to_owned();
        let settler = (g.player_unit_ids(pid).into_iter())
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let city = g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
        city
    });
    let is_far = |g: &Game, pos| g.cities.values().all(|city| g.wdist(city.pos, pos) > 3);
    let site = (g.map.tiles.keys().copied())
        .find(|&pos| g.nbrs(pos).len() == 6 && is_far(&g, pos))
        .unwrap();
    for pos in g.wdisk(site, 1) {
        level(&mut g, pos, cities[0]);
    }
    stand(&mut g, site, district, cities[0]);
    (g, site, cities)
}

fn level(g: &mut Game, pos: Pos, city: u32) {
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("plains");
    (tile.feature, tile.resource, tile.improvement) = (None, None, None);
    tile.hills = false;
    tile.owner_city = Some(city);
}

fn stand(g: &mut Game, pos: Pos, district: &str, city: u32) {
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(Name::new(district));
    tile.owner_city = Some(city);
}

fn afresh(g: &Game, site: Pos) -> Ring {
    let index = g.map.tiles.index_of(site).unwrap();
    let tables = AdjacencyTables::get(&g.rules);
    let district = g.map.tiles[&site].district.unwrap();
    g.look_around(&tables.kinds, &tables.districts[district], index, Some(0))
}

/// The first player's answer, whether it was a kept one, and how it compares with a new look.
fn ask(g: &Game, site: Pos) -> (Ring, bool) {
    let index = g.map.tiles.index_of(site).unwrap();
    let name = g.map.tiles[&site].district.unwrap();
    let district = &AdjacencyTables::get(&g.rules).districts[name];
    let ground = Ground::read(g, 0, district, index);
    let key = (index as u32, name);
    let is_kept = KEPT.with_borrow(|kept| kept.get(&key).is_some_and(|it| it.holds(g, &ground)));
    let ring = g.ring_around(name, district, index, Some(0));
    assert_eq!(ring, afresh(g, site));
    (ring, is_kept)
}

#[test]
fn an_answer_is_kept_until_a_neighbor_changes() {
    let (mut g, site, [home, other]) = board(CAMPUS);
    let ring = g.nbrs(site);
    let (empty, _) = ask(&g, site);
    assert_eq!(ask(&g, site), (empty, true));
    // Two tiles off, nothing here depends on it.
    let far = g
        .wdisk(site, 2)
        .into_iter()
        .find(|pos| g.wdist(site, *pos) == 2);
    g.map.tiles.get_mut(&far.unwrap()).unwrap().hills = true;
    assert_eq!(ask(&g, site), (empty, true));

    let changes: [Change; 5] = [
        (
            "a mountain",
            |it| it.terrain = crate::name!("mountain"),
            Kinds::MOUNTAIN,
            1,
        ),
        (
            "woods",
            |it| it.feature = Some(crate::name!("forest")),
            Kinds::FOREST,
            1,
        ),
        (
            "a mine",
            |it| it.improvement = Some(crate::name!("mine")),
            Kinds::ANY_MINE,
            1,
        ),
        (
            "a hub",
            |it| it.district = Some(crate::name!("commercial_hub")),
            Kinds::DISTRICT,
            1,
        ),
        ("its ruins", |it| it.pillaged = true, Kinds::DISTRICT, 0),
    ];
    for (what, change, kind, count) in changes {
        change(g.map.tiles.get_mut(&ring[0]).unwrap());
        let (now, was_kept) = ask(&g, site);
        assert!(!was_kept, "{what}");
        assert_eq!(now.around.count(kind), count, "{what}");
        assert_eq!(ask(&g, site), (now, true), "{what}");
    }

    // A city changes hands, and no tile is written.
    stand(&mut g, ring[1], "industrial_zone", other);
    assert_eq!(ask(&g, site).0.around.count(Kinds::DISTRICT), 0);
    assert!(ask(&g, site).1);
    g.cities.get_mut(&other).unwrap().owner = 0;
    let (now, was_kept) = ask(&g, site);
    assert_eq!((now.around.count(Kinds::DISTRICT), was_kept), (1, false));
    // What the district's own city goes through otherwise is nothing to its neighbours.
    g.cities.get_mut(&home).unwrap().pop += 1;
    assert!(ask(&g, site).1);
}

#[test]
fn a_ruined_city_center_and_a_resource_come_to_light_are_noticed() {
    let (mut g, _, [home, _]) = board(CAMPUS);
    let center = g.cities[&home].pos;
    let site = g.nbrs(center)[0];
    for pos in g.wdisk(site, 1) {
        level(&mut g, pos, home);
    }
    stand(&mut g, site, "industrial_zone", home);
    let coal = (g.nbrs(site).into_iter())
        .find(|pos| *pos != center)
        .unwrap();
    g.map.tiles.get_mut(&coal).unwrap().resource = Some(crate::name!("coal"));
    let (hidden, _) = ask(&g, site);
    assert_eq!(hidden.around.count(Kinds::DISTRICT), 1);
    assert!(ask(&g, site).1);

    g.players[1].techs.insert(crate::name!("industrialization"));
    assert_eq!(ask(&g, site), (hidden, true), "a rival's discovery");
    g.players[0].techs.insert(crate::name!("industrialization"));
    let (found, was_kept) = ask(&g, site);
    assert!(!was_kept);
    assert!(found.pays.production > hidden.pays.production);

    g.cities.get_mut(&home).unwrap().center_pillaged = true;
    let (ruined, was_kept) = ask(&g, site);
    assert_eq!((ruined.around.count(Kinds::DISTRICT), was_kept), (0, false));
}

/// A seat plans on a view of its own, whose tiles have a history of their own.
#[test]
fn copies_of_the_board_share_an_answer_only_while_their_ground_is_the_same() {
    let (g, site, _) = board(CAMPUS);
    let mut copy = g.clone();
    let (first, _) = ask(&g, site);
    let near = g.nbrs(site)[2];
    copy.map.tiles.get_mut(&near).unwrap().road = 1;
    assert_eq!(ask(&copy, site), (first, true));
    copy.map.tiles.get_mut(&near).unwrap().terrain = crate::name!("mountain");
    for _ in 0..2 {
        assert_eq!(ask(&copy, site).0.around.count(Kinds::MOUNTAIN), 1);
        assert_eq!(ask(&g, site).0.around.count(Kinds::MOUNTAIN), 0);
    }
}
