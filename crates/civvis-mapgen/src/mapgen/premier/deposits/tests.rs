//! Exercise BBM's placement priorities on fixed terrain.
use super::*;
use crate::setup::BaseRuleset;

const AT: Pos = (12, 10);

fn board() -> WorldMap {
    let mut map = WorldMap::new(44, 26);
    for tile in map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.continent = Some(0);
        tile.hills = tile.pos.1 % 2 == 1;
    }
    map
}

fn balance(map: &mut WorldMap) {
    let rules = Rules::base(BaseRuleset::CplPractice);
    balance_resources(map, &rules, &[AT], 43);
}

fn distances(map: &WorldMap, resource: &str) -> Vec<i32> {
    map.tiles
        .values()
        .filter(|t| t.resource.as_deref() == Some(resource))
        .map(|t| map.distance(AT, t.pos))
        .collect()
}

#[test]
fn move_center_luxury_to_ring_three_on_its_continent() {
    let mut map = board();
    map.tiles.get_mut(&AT).unwrap().resource = Some(crate::name!("wine"));
    map.tiles.get_mut(&(13, 10)).unwrap().resource = Some(crate::name!("marble"));
    for pos in map.ring(AT, 3) {
        map.tiles.get_mut(&pos).unwrap().continent = Some(1);
    }
    let home = (15, 10);
    map.tiles.get_mut(&home).unwrap().continent = Some(0);
    balance(&mut map);
    assert_eq!(map.tiles[&AT].resource, None);
    assert_eq!(map.tiles[&home].resource.as_deref(), Some("wine"));
    assert_eq!(distances(&map, "wine"), [3]);
}

#[test]
fn the_inner_rings_keep_early_strategics_and_push_late_ones_out() {
    let mut map = board();
    for (pos, kind) in [
        ((11, 10), "niter"),
        ((13, 11), "coal"),
        ((12, 11), "iron"),
        ((13, 10), "horses"),
        ((15, 10), "oil"),
    ] {
        map.tiles.get_mut(&pos).unwrap().resource = Some(Name::new(kind));
    }
    balance(&mut map);
    assert_eq!(distances(&map, "horses"), [1]);
    assert_eq!(distances(&map, "iron"), [1]);
    assert_eq!(distances(&map, "oil"), [3]);
    for kind in ["niter", "coal", "uranium", "aluminum"] {
        assert_eq!(distances(&map, kind), [4], "{kind}");
    }
}

#[test]
fn cross_water_iron_does_not_prevent_a_walkable_third_ring_fallback() {
    let mut map = board();
    for p in map.disk(AT, 3) {
        let tile = map.tiles.get_mut(&p).unwrap();
        tile.hills = false;
        if p == (13, 10) {
            tile.terrain = crate::name!("coast");
        }
    }
    let far = map.tiles.get_mut(&(14, 10)).unwrap();
    far.hills = true;
    far.resource = Some(crate::name!("iron"));
    let reachable = (9, 10);
    map.tiles.get_mut(&reachable).unwrap().hills = true;
    balance(&mut map);
    assert_eq!(map.tiles[&reachable].resource.as_deref(), Some("iron"));
    assert_eq!(map.tiles[&(14, 10)].resource.as_deref(), Some("iron"));
}

#[test]
fn leave_occupied_plots_and_unsuitable_terrain_alone() {
    let mut map = board();
    for p in map.disk(AT, 5) {
        map.tiles.get_mut(&p).unwrap().hills = false;
    }
    let hut = map.tiles.get_mut(&(11, 10)).unwrap();
    hut.hills = true;
    hut.improvement = Some(crate::name!("goody_hut"));
    let stone = map.tiles.get_mut(&(14, 10)).unwrap();
    stone.hills = true;
    stone.resource = Some(crate::name!("stone"));
    balance(&mut map);
    assert!(distances(&map, "iron").is_empty());
    assert!(distances(&map, "coal").is_empty());
    assert_eq!(distances(&map, "stone"), [2]);
    assert_eq!(map.tiles[&(11, 10)].resource, None);
}

#[test]
fn add_local_luxuries_in_rings_two_and_three_only() {
    let mut map = board();
    let local = map.tiles.get_mut(&(20, 10)).unwrap();
    local.resource = Some(crate::name!("wine"));
    let foreign = map.tiles.get_mut(&(21, 10)).unwrap();
    foreign.continent = Some(1);
    foreign.resource = Some(crate::name!("marble"));
    let mut same_seed = map.clone();
    balance(&mut map);
    balance(&mut same_seed);
    assert_eq!(distances(&map, "marble"), [9]);
    let near: Vec<_> = distances(&map, "wine")
        .into_iter()
        .filter(|&r| r <= 3)
        .collect();
    assert_eq!(near.len(), 2);
    assert!(near.iter().all(|&r| r >= 2));
    assert!(map
        .tiles
        .values()
        .all(|tile| tile.resource == same_seed.tiles[&tile.pos].resource));
}

#[test]
fn trim_extra_luxuries_but_retain_the_coastal_turtle_reef() {
    let mut map = board();
    for p in [(11, 10), (12, 11), (14, 10), (15, 10)] {
        map.tiles.get_mut(&p).unwrap().resource = Some(crate::name!("marble"));
    }
    for p in map.ring(AT, 4).into_iter().take(9) {
        map.tiles.get_mut(&p).unwrap().resource = Some(crate::name!("marble"));
    }
    map.tiles.get_mut(&(13, 10)).unwrap().terrain = crate::name!("coast");
    let reef = map.tiles.get_mut(&(10, 10)).unwrap();
    reef.terrain = crate::name!("coast");
    reef.feature = Some(crate::name!("reef"));
    reef.resource = Some(crate::name!("turtles"));
    balance(&mut map);
    let marble = distances(&map, "marble");
    assert_eq!(marble.iter().filter(|&&r| r <= 3).count(), 2);
    assert_eq!(marble.iter().filter(|&&r| r == 4).count(), 7);
    assert_eq!(distances(&map, "turtles"), [2]);
}

#[test]
fn a_lake_does_not_put_amber_into_the_land_pool() {
    let mut map = board();
    let lake = map.tiles.get_mut(&(13, 10)).unwrap();
    lake.terrain = crate::name!("lake");
    lake.resource = Some(crate::name!("amber"));
    for p in map.ring(AT, 3) {
        map.tiles.get_mut(&p).unwrap().feature = Some(crate::name!("forest"));
    }
    balance(&mut map);
    assert_eq!(distances(&map, "amber"), [1]);
}

#[test]
fn a_penguin_luxury_stays_on_the_shore() {
    let mut map = board();
    map.tiles.get_mut(&(20, 10)).unwrap().resource = Some(crate::name!("p0k_penguins"));
    map.tiles.get_mut(&(21, 10)).unwrap().terrain = crate::name!("coast");
    balance(&mut map);
    assert_eq!(distances(&map, "p0k_penguins"), [8]);
}

#[test]
fn count_sea_luxuries_and_protect_all_strategic_deposits() {
    let mut map = board();
    let coastal = map.tiles.get_mut(&(13, 10)).unwrap();
    coastal.terrain = crate::name!("coast");
    coastal.resource = Some(crate::name!("whales"));
    map.tiles.get_mut(&(20, 10)).unwrap().resource = Some(crate::name!("wine"));
    let rules = Rules::base(BaseRuleset::CplPractice);
    let pools = luxuries::land_pools(&map, &rules);
    let mut rng = Rng::new(43);
    let mut start = Start {
        map: &mut map,
        rules: &rules,
        sites: &[AT],
        rng: &mut rng,
    };
    let rings = std::array::from_fn(|i| start.map.ring(AT, i as i32 + 1));
    start.strategics(AT, &rings);
    let before = start.map.clone();
    start.balance_luxuries(AT, &pools);
    assert_eq!(distances(&map, "whales"), [1]);
    assert_eq!(distances(&map, "wine").len(), 2);
    for tile in before.tiles.values() {
        if tile.resource.is_some() {
            assert_eq!(map.tiles[&tile.pos].resource, tile.resource);
        }
    }
}
