//! A host-quoted first Campus can take the slot of a fresh extra Holy Site.

use super::*;
use crate::game::{HostMenuEntry, ObservedPublicEmpireStats};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn fixture() -> (Game, AdvancedAi, u32, u32, Item, Item) {
    let mut g = Game::new_full(2, 40, 24, 18_425, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let city = g.found_city_for(0, (5, 5), None);
    let other = g.found_city_for(0, (13, 8), None);
    g.found_city_for(1, (22, 12), None);
    for cid in [city, other] {
        g.cities.get_mut(&cid).unwrap().pop = 7;
        crate::game::install_test_district(&mut g, cid, "theater_square");
    }
    crate::game::install_test_district(&mut g, other, "holy_site");
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.game_speed = GameSpeed::Online;
    g.victory_conditions.science = true;
    g.victory_conditions.culture = true;
    g.victory_conditions.religious = false;
    g.turn = 74;
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let rival_techs = g.players[0].techs.len() + 8;
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        1,
        ObservedPublicEmpireStats {
            techs: Some(rival_techs),
            ..Default::default()
        },
    );
    let campus = BasicAi::first_campus_item_with_budget(&g, 0, city, 250.0).unwrap();
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(&campus),
            HostMenuEntry {
                cost: Some(39.0),
                turns: Some(4.0),
            },
        );
    let faith = Item::District {
        district: crate::name!("holy_site"),
        pos: (6, 5),
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_faith_site_per_theater_3();
    (g, ai, city, other, faith, campus)
}

#[cfg(any())]
fn a_short_first_campus_uses_one_new_faith_slot() {
    let (mut g, ai, city, _, faith, campus) = fixture();
    assert_eq!(
        ai.native_campus_before_extra_faith(&g, 0, city, &faith, 9.0),
        Some((campus.clone(), 4.0))
    );
    g.cities.get_mut(&city).unwrap().queue.push(campus);
    assert!(ai
        .native_campus_before_extra_faith(&g, 0, city, &faith, 9.0)
        .is_none());
}

#[cfg(any())]
fn the_first_faith_source_paid_work_and_missing_host_quotes_are_not_displaced() {
    let (g, ai, city, other, faith, campus) = fixture();
    let mut no_faith = g.clone();
    no_faith
        .cities
        .get_mut(&other)
        .unwrap()
        .districts
        .remove(crate::name!("holy_site"));
    assert!(ai
        .native_campus_before_extra_faith(&no_faith, 0, city, &faith, 9.0)
        .is_none());

    let mut paid = g.clone();
    paid.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&faith), 2.0);
    assert!(ai
        .native_campus_before_extra_faith(&paid, 0, city, &faith, 9.0)
        .is_none());

    let mut slow = g.clone();
    Arc::make_mut(&mut slow.host_buildable)
        .get_mut(&city)
        .unwrap()
        .get_mut(&Game::production_block_key(&campus))
        .unwrap()
        .turns = Some(6.0);
    assert!(ai
        .native_campus_before_extra_faith(&slow, 0, city, &faith, 9.0)
        .is_none());
    Arc::make_mut(&mut slow.host_buildable)
        .get_mut(&city)
        .unwrap()
        .get_mut(&Game::production_block_key(&campus))
        .unwrap()
        .turns = None;
    assert!(ai
        .native_campus_before_extra_faith(&slow, 0, city, &faith, 9.0)
        .is_none());
}

#[cfg(any())]
fn the_last_slot_reservation_leaves_the_qualified_campus_visible() {
    let (mut g, mut ai, city, _, faith, campus) = fixture();
    ai.enable_culture_seat_theater_first();
    ai.enable_culture_faith_opens_at_the_theaters();
    g.cities.get_mut(&city).unwrap().pop = 4;
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .insert(
            Game::production_block_key(&faith),
            HostMenuEntry {
                cost: Some(72.0),
                turns: Some(9.0),
            },
        );
    assert!(ai.culture_faith_slot_is_kept(&g, 0, city));
    let prior = ai.culture_faith_hold_the_slots(&mut g, 0);
    let blocked = &g.blocked_districts[&city];
    let Item::District { district, .. } = campus else {
        unreachable!()
    };
    assert!(!blocked.contains(&district));
    assert!(blocked.contains(&crate::name!("commercial_hub")));
    AdvancedAi::culture_faith_release_the_slots(&mut g, prior);
}
