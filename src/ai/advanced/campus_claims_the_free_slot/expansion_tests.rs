//! How the Science seat shares its first Campus across a growing empire.

use super::*;
use crate::game::{install_test_district, HostMenuEntry};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn growing_empire() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(2, 32, 20, 95_317, 250, 0, false);
    g.units.clear();
    g.game_speed = GameSpeed::Online;
    g.turn = 49;
    g.victory_conditions.diplomatic = false;
    g.victory_conditions.religious = false;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    g.players[0].civ = "Korea".to_string();
    for tech in ["pottery", "writing", "mining", "bronze_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let first = g.found_city_for(0, (5, 5), None);
    let second = g.found_city_for(0, (15, 5), None);
    for cid in [first, second] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
        let item = Item::District {
            district: crate::name!("seowon"),
            pos: city.pos,
        };
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                HostMenuEntry {
                    cost: Some(26.0),
                    turns: Some(if cid == first { 7.0 } else { 8.0 }),
                },
            );
    }
    let mut ai = AdvancedAi::new();
    ai.enable_campus_claims_the_free_slot_2();
    ai.victory_target = Some(VictoryTarget::Science);
    let plan = ai.assess(&g, 0);
    for cid in [first, second] {
        assert!(ai.free_slot_campus_item(&g, 0, cid, &plan).is_some());
    }
    (g, ai, plan, first, second)
}

#[test]
fn the_quickest_reservation_covers_the_empire_until_lost() {
    let (mut g, ai, plan, first, second) = growing_empire();
    // An idle queue could belong to the Settler floor. Offer two routine
    // heads that the Campus would otherwise replace on this same turn.
    let routine = Item::Unit {
        unit: crate::name!("knight"),
    };
    let mut applied = g.clone();
    for cid in [first, second] {
        applied.cities.get_mut(&cid).unwrap().queue = vec![routine.clone()];
    }
    ai.claim_free_slot_campus(&mut applied, 0, &plan);
    let head = applied.cities[&first]
        .queue
        .first()
        .expect("the first Seowon");
    assert!(ai.free_slot_campus_holds(&applied, 0, first, &plan, head));
    assert_eq!(applied.cities[&second].queue.first(), Some(&routine));
    // A native queue can arrive before the first foundation is visible.
    g.cities.get_mut(&first).unwrap().queue = vec![head.clone()];
    assert!(ai.free_slot_campus_item(&g, 0, second, &plan).is_none());
    let ordinary = BasicAi::first_campus_item(&g, 0, second).unwrap();
    assert!(g.can_produce(0, second, &ordinary));
    g.cities.get_mut(&first).unwrap().queue.clear();
    assert!(ai.free_slot_campus_item(&g, 0, second, &plan).is_some());
    install_test_district(&mut g, first, "seowon");
    assert!(ai.free_slot_campus_item(&g, 0, second, &plan).is_none());
}

#[test]
fn an_unfinished_campus_keeps_its_claim_and_covers_other_cities() {
    let (mut g, ai, plan, first, second) = growing_empire();
    let (campus, _) = ai.free_slot_campus_item(&g, 0, first, &plan).unwrap();
    let Item::District { district, pos } = campus else {
        unreachable!()
    };
    g.map.tiles.get_mut(&pos).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district,
            cost: 26.0,
        });
    assert!(ai.free_slot_campus_item(&g, 0, second, &plan).is_none());
    assert_eq!(
        ai.free_slot_campus_item(&g, 0, first, &plan).unwrap().0,
        campus
    );
}

#[test]
fn a_native_short_seowon_or_the_only_citizen_still_gets_the_exception() {
    let (mut g, ai, plan, first, second) = growing_empire();
    install_test_district(&mut g, first, "seowon");
    g.cities.get_mut(&second).unwrap().pop = 1;
    assert!(ai.free_slot_campus_item(&g, 0, second, &plan).is_some());
    g.cities.get_mut(&second).unwrap().pop = 4;
    let campus = BasicAi::first_campus_item(&g, 0, second).unwrap();
    for (turns, allowed) in [(5.0, true), (6.0, false)] {
        Arc::make_mut(&mut g.host_buildable)
            .get_mut(&second)
            .unwrap()
            .get_mut(&Game::production_block_key(&campus))
            .unwrap()
            .turns = Some(turns);
        assert_eq!(
            ai.free_slot_campus_item(&g, 0, second, &plan).is_some(),
            allowed
        );
    }
}

#[test]
fn only_the_active_science_target_in_the_restricted_lobby_defers() {
    let (mut g, ai, plan, first, second) = growing_empire();
    install_test_district(&mut g, first, "seowon");
    for setting in [
        "ordinary",
        "diplomatic",
        "religious",
        "disabled science",
        "unassigned",
        "other",
        "lost",
        "version one",
    ] {
        let mut g = g.clone();
        let mut ai = ai.clone();
        match setting {
            "diplomatic" => g.victory_conditions.diplomatic = true,
            "religious" => g.victory_conditions.religious = true,
            "disabled science" => g.victory_conditions.science = false,
            "unassigned" => ai.victory_target = None,
            "other" => ai.victory_target = Some(VictoryTarget::Domination),
            "lost" => ai.lane_lost = true,
            "version one" => {
                ai.campus_claims_the_free_slot = true;
                ai.campus_claims_the_free_slot_2 = false;
            }
            _ => (),
        }
        assert_eq!(
            ai.free_slot_campus_item(&g, 0, second, &plan).is_some(),
            setting != "ordinary",
            "{setting}"
        );
    }
}
