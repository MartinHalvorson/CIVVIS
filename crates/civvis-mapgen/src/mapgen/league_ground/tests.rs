//! The league's ground against the game's own, on the same seeds.
use super::*;
use crate::mapgen::{generate_with_script_and_leader_starts, MapOptions, ResourceProfile};
use crate::setup::{BaseRuleset, MapPoles, MapScript, MapTopology, StartPosition, WorldAge};

fn world(ground: MapGround, seed: u64) -> (WorldMap, Vec<Pos>) {
    let rules = Rules::base(BaseRuleset::Bbg);
    let (mut map, mut starts) = generate_with_script_and_leader_starts(
        &rules,
        96,
        60,
        10,
        15,
        6,
        5,
        MapScript::Pangaea,
        MapTopology::Flat,
        MapPoles::default(),
        &[],
        &[],
        MapOptions {
            resources: ResourceProfile::CplFfa,
            start_position: StartPosition::Balanced,
            world_age: WorldAge::New,
            ground,
            ..MapOptions::default()
        },
        &mut Rng::new(seed),
    );
    starts.truncate(10);
    if ground == MapGround::League {
        settle_league_ground(&mut map, &rules, &starts, &BTreeSet::new(), seed);
    }
    (map, starts)
}

fn dry(map: &WorldMap) -> impl Iterator<Item = &Tile> {
    let sea = |tile: &Tile| matches!(tile.terrain.as_str(), "ocean" | "coast" | "lake");
    map.tiles.values().filter(move |tile| !sea(tile))
}

/// Five filmed maps hold a mountain in 25 land plots and Hills on 43 in 100;
/// the game's own script raises more than twice as many mountains.
#[test]
fn the_ground_is_wider_lower_and_hillier_than_the_shipped_one() {
    let (mut land, mut peaks) = ([0; 2], [0; 2]);
    for seed in 7_400_000..7_400_003 {
        for (i, ground) in [MapGround::Shipped, MapGround::League]
            .into_iter()
            .enumerate()
        {
            let (map, _) = world(ground, seed);
            land[i] += dry(&map).count();
            peaks[i] += dry(&map).filter(|tile| tile.terrain == "mountain").count();
        }
    }
    assert!(land[1] * 100 > land[0] * 105, "{land:?}");
    assert!(
        peaks[1] * land[0] * 10 < peaks[0] * land[1] * 7,
        "{peaks:?}"
    );
}

#[test]
fn a_start_has_no_desert_near_and_its_share_of_hills() {
    let rules = Rules::base(BaseRuleset::Bbg);
    let (map, starts) = world(MapGround::League, 7_400_001);
    let open = |tile: &&Tile| tile.terrain != "mountain";
    let of = |tiles: &[&Tile]| {
        tiles.iter().filter(|tile| tile.hills).count() as f64 / tiles.len().max(1) as f64
    };
    let whole = of(&dry(&map).filter(open).collect::<Vec<_>>());
    for &at in &starts {
        let near: Vec<&Tile> = (1..=2)
            .flat_map(|ring| map.ring(at, ring))
            .map(|pos| &map.tiles[&pos])
            .collect();
        assert!(near.iter().all(|tile| tile.terrain != "desert"), "{at:?}");
        let even = |tile: &&&Tile| {
            let yields = rules.tile_yields(**tile);
            yields.food + yields.production >= 4.0
        };
        assert!(near.iter().filter(even).count() >= 2, "{at:?}");
        let wide: Vec<&Tile> = (1..=6)
            .flat_map(|ring| map.ring(at, ring))
            .map(|pos| &map.tiles[&pos])
            .filter(|tile| !rules.is_water(*tile) && tile.terrain != "mountain")
            .collect();
        assert!(of(&wide) > whole - 0.12, "{at:?}: {} of {whole}", of(&wide));
    }
}

/// A wall, a chain and a triangle all come down, and a volcano stays.
#[test]
fn clumps_of_mountains_break() {
    let mut map = WorldMap::new(44, 26);
    let mut under = BTreeMap::new();
    let middle = (12, 10);
    let mut raise = |map: &mut WorldMap, pos: Pos| {
        map.tiles.get_mut(&pos).unwrap().terrain = Name::new("mountain");
        under.insert(pos, Name::new("plains"));
    };
    raise(&mut map, middle);
    for near in map.neighbors(middle) {
        raise(&mut map, near);
    }
    map.tiles.get_mut(&middle).unwrap().feature = Some(Name::new("volcano"));
    raise(&mut map, (25, 10));
    break_clumps(&mut map, &mut under);
    let stands = |pos: Pos| map.tiles[&pos].terrain == "mountain";
    assert!(stands(middle) && stands((25, 10)));
    let ring = map.neighbors(middle);
    assert!(ring.into_iter().filter(|&pos| stands(pos)).count() <= 3);
    for near in map.neighbors(middle) {
        let tile = &map.tiles[&near];
        assert!(stands(near) || (tile.terrain == "plains" && tile.hills));
    }
}
