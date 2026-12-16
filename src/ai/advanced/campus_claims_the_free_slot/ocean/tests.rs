use super::*;
use crate::game::{install_test_district, HostMenuEntry};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn crossing(turns: f64) -> (Game, AdvancedAi, u32, StrategicPlan, Item) {
    let mut g = Game::new_full(2, 32, 20, 95_301, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    g.turn = 65;
    g.game_speed = GameSpeed::Online;
    g.victory_conditions.religious = true;
    g.players[0].civ = "Korea".to_string();
    g.players[0].religion = Some("Buddhism".to_string());
    g.players[0].met.remove(&1);
    g.players[1].met.remove(&0);
    for tech in ["pottery", "writing", "mining", "bronze_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let sea = (5, 6);
    g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("ocean");
    g.players[0].explored.insert(sea);
    for (pos, kind) in [((5, 5), "missionary"), ((25, 5), "apostle")] {
        g.found_city_for(0, pos, None);
        let uid = g.spawn_test_unit(kind, 0, pos);
        let unit = g.units.get_mut(&uid).unwrap();
        unit.religion = Some("Buddhism".to_string());
        unit.charges = 3;
    }
    let cid = g.found_city_for(0, (15, 5), None);
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.queue.clear();
    city.buildings.push(crate::name!("shrine"));
    install_test_district(&mut g, cid, "holy_site");
    let item = Item::District {
        district: crate::name!("seowon"),
        pos: g.cities[&cid].pos,
    };
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&item),
            HostMenuEntry {
                cost: Some(26.0),
                turns: Some(turns),
            },
        );
    let campus = BasicAi::first_campus_item(&g, 0, cid).unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_charts_the_rivals();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, cid, plan, campus)
}

#[test]
fn ready_corps_gets_one_idle_shrine_city_at_the_online_limit() {
    let (mut g, ai, cid, plan, campus) = crossing(9.0);
    assert!(ai.religion_corps_needs_ocean(&g, 0));
    ai.claim_free_slot_campus(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue, vec![campus]);
    assert!(!ai.claim_ocean_campus(&mut g, 0, &plan));
    let (mut slow, _, _, _, _) = crossing(10.0);
    assert!(!ai.claim_ocean_campus(&mut slow, 0, &plan));
}

#[test]
fn no_claim_after_contact_or_without_a_religious_crossing() {
    let (g, ai, _, plan, _) = crossing(8.0);
    let off = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!off.claim_ocean_campus(&mut g.clone(), 0, &plan));
    let mut met = g.clone();
    met.players[0].met.insert(1);
    assert!(!ai.claim_ocean_campus(&mut met, 0, &plan));
    let mut disabled = g.clone();
    disabled.victory_conditions.religious = false;
    assert!(!ai.claim_ocean_campus(&mut disabled, 0, &plan));
    let mut done = g;
    done.players[0].techs.insert(crate::name!("cartography"));
    assert!(!ai.claim_ocean_campus(&mut done, 0, &plan));
}

#[test]
fn no_displacement_of_queues_or_defence() {
    let (g, ai, cid, mut plan, _) = crossing(8.0);
    let mut busy = g.clone();
    busy.cities.get_mut(&cid).unwrap().queue.push(Item::Unit {
        unit: crate::name!("builder"),
    });
    assert!(!ai.claim_ocean_campus(&mut busy, 0, &plan));
    busy.cities.get_mut(&cid).unwrap().production = 12.0;
    assert!(busy.pause_city_production(cid));
    assert!(busy.cities[&cid].queue.is_empty());
    assert!(!ai.claim_ocean_campus(&mut busy, 0, &plan));
    let mut damaged = g.clone();
    damaged.cities.get_mut(&cid).unwrap().hp -= 1;
    assert!(!ai.claim_ocean_campus(&mut damaged, 0, &plan));
    plan.threatened_city = Some(cid);
    assert!(!ai.claim_ocean_campus(&mut g.clone(), 0, &plan));
}
