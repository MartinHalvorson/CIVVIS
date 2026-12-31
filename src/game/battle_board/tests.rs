//! A [`BattleWalk`] pays what [`Game::battle_step_cost`] asks for each step.
use super::*;

/// Every kind of ground, with rivers, roads of each age, a town, and lakes to cross.
fn rough(seed: u64) -> Game {
    let mut g = Game::new_full(2, 24, 16, seed, 60, 0, false);
    let mut draw = crate::rng::Rng::new(seed ^ 0xBA77);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = match draw.next_u64() % 10 {
            0 | 1 => crate::name!("coast"),
            2 => crate::name!("mountain"),
            3 => crate::name!("tundra"),
            _ => crate::name!("grassland"),
        };
        let dry = tile.terrain != crate::name!("coast");
        tile.hills = dry && draw.next_u64().is_multiple_of(3);
        tile.feature = (dry && draw.next_u64().is_multiple_of(3)).then_some(crate::name!("forest"));
        tile.resource = None;
        tile.road = if dry {
            (draw.next_u64() % 9).min(5) as u8
        } else {
            0
        };
    }
    let tiles = g.map.tiles.iter();
    let plain = tiles.filter(|(_, tile)| tile.terrain == crate::name!("grassland"));
    let plain: Vec<Pos> = plain.map(|(pos, _)| *pos).collect();
    g.found_city_for(1, plain[plain.len() / 2], None);
    g
}

#[test]
fn a_walk_pays_what_each_step_costs() {
    let (mut priced, mut closed, mut dear) = (0, 0, 0);
    for seed in 0..6 {
        let mut g = rough(seed);
        for tech in ["shipbuilding", "celestial_navigation"].map(Name::new) {
            if seed.is_multiple_of(2) && g.rules.techs.contains_key(tech) {
                g.players[0].techs.insert(tech);
            }
        }
        let start = *g.map.tiles.keys().next().unwrap();
        for kind in [
            "warrior",
            "horseman",
            "catapult",
            "scout",
            "galley",
            "missionary",
        ] {
            let uid = g.spawn_unit(kind, 0, start);
            let walk = g.battle_walk(uid).expect("it goes by land or by sea");
            for (at, to) in g.map.tiles.keys().enumerate() {
                let onto = walk.onto(at);
                for from in g.nbrs(*to) {
                    let asked = g.battle_step_cost(uid, from, *to);
                    let from = g.map.tiles.index_of(from).unwrap();
                    let paid = onto.as_ref().map(|onto| walk.price_in(12, from, onto));
                    assert_eq!(
                        paid,
                        asked.map(|cost| (cost * 12.0).round() as u32),
                        "seed {seed}: a {kind} from {from} to {to:?}"
                    );
                    priced += usize::from(paid.is_some());
                    closed += usize::from(paid.is_none());
                    dear += usize::from(paid.is_some_and(|paid| paid % 12 != 0));
                }
            }
            g.remove_unit(uid);
        }
    }
    assert!(
        priced > 10_000 && closed > 2_000 && dear > 500,
        "{priced} {closed} {dear}"
    );
}

#[test]
fn nobody_walks_who_is_gone_or_flies() {
    let mut g = rough(1);
    let start = *g.map.tiles.keys().next().unwrap();
    let bomber = g.spawn_unit("bomber", 0, start);
    assert!(g.battle_walk(bomber).is_none());
    g.remove_unit(bomber);
    assert!(g.battle_walk(bomber).is_none());
}
