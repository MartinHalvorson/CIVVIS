use super::*;
use crate::rules::Yields;
use std::sync::Arc;

fn board() -> (Game, [u32; 2], Pos) {
    let mut g = Game::new(2, 32, 22, 914_357_400, 250, 0);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    let cities = [(5, 5), (19, 5)].map(|pos| g.found_city_for(0, pos, None));
    for (cid, production) in cities.into_iter().zip([1.0, 10.0]) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.queue.clear();
        city.buildings = vec![crate::name!("monument")];
        for pos in city.owned_tiles.clone() {
            if pos != city.pos {
                g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
            }
        }
        let actual = g.city_yields(cid).production;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            Yields {
                production: production - actual,
                ..Default::default()
            },
        );
    }
    let work = g.cities[&cities[1]]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&cities[1]].pos)
        .unwrap();
    g.map.tiles.get_mut(&work).unwrap().improvement = None;
    g.players[0].gold = 2000.0;
    g.players[0].gold_per_turn = 10.0;
    g.current = 0;
    g.turn = 20;
    assert!(g.city_yields(cities[0]).production < g.city_yields(cities[1]).production);
    assert!(g
        .valid_improvements(0, work)
        .contains(&crate::name!("farm")));
    (g, cities, work)
}

fn bought_builder(g: &Game) -> Pos {
    let builders: Vec<_> = g
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "builder")
        .collect();
    assert_eq!(builders.len(), 1);
    builders[0].pos
}

#[test]
fn treasury_successor_buys_near_work_instead_of_the_finished_city() {
    let (g, cities, _) = board();
    let mut old_game = g.clone();
    let mut old = AdvancedAi::new();
    old.enable_treasury_at_work_2();
    assert!(old.young_empire_purchase(&mut old_game, 0, 100.0));
    assert_eq!(bought_builder(&old_game), g.cities[&cities[0]].pos);

    let mut game = g.clone();
    let mut ai = AdvancedAi::new();
    assert!(ai.young_empire_purchase(&mut game, 0, 100.0));
    assert_eq!(bought_builder(&game), g.cities[&cities[1]].pos);
}
