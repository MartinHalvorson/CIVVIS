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
