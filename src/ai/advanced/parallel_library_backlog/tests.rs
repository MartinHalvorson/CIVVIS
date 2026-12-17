use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}
fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}
fn quote(g: &mut Game, cid: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(60.0),
                turns: Some(turns),
            },
        );
}
fn fixture() -> (Game, Vec<u32>, AdvancedAi, StrategicPlan) {
    let (mut g, cities) = producer_empire("PARALLELLIBRARY", 94_711, 1);
    g.turn = 66;
    for (i, cid) in cities.iter().enumerate() {
        g.cities.get_mut(cid).unwrap().queue = if i < 2 {
            vec![]
        } else {
            vec![building("walls")]
        };
        if i < 2 {
            g.cities
                .get_mut(cid)
                .unwrap()
                .buildings
                .retain(|b| b != "library");
        }
        let owned = g.cities[cid].owned_tiles.to_vec();
        for pos in owned {
            let t = g.map.tiles.get_mut(&pos).unwrap();
            if t.district.is_none() {
                t.terrain = crate::name!("grassland");
                t.hills = true;
                t.feature = None;
                t.resource = None;
                t.improvement = None;
            }
        }
    }
    for (cid, b, l) in [(cities[0], 3.0, 4.0), (cities[1], 5.0, 6.0)] {
        quote(&mut g, cid, &builder(), b);
        quote(&mut g, cid, &building("library"), l);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.w.city_target = 6.0;
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai.enable_campus_building_claims_the_queue();
    ai.enable_science_heads_keep_their_queue();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
        rush: false,
    };
    assert_eq!(
        ai.backlog_builder_claim_candidate(&g, 0, &plan, None)
            .unwrap()
            .1,
        cities[0]
    );
    assert_eq!(
        ai.campus_building_claim_candidate(&g, 0, &plan, None)
            .unwrap()
            .2,
        cities[0]
    );
    (g, cities, ai, plan)
}

#[test]
fn exclusion_matches_the_original_post_builder_library_choice() {
    let (g, cities, ai, plan) = fixture();
    let predicted = ai.campus_building_claim_candidate(&g, 0, &plan, Some(cities[0]));
    let mut actual = g;
    ai.claim_backlog_builder(&mut actual, 0, &plan);
    assert_eq!(
        predicted,
        ai.campus_building_claim_candidate(&actual, 0, &plan, None)
    );
}
