use super::*;
use crate::game::Spy;

fn setup_spy_guard_game() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 911_101, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    g.spies.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.turn = 140;
    let cap = g.found_city_for(0, (5, 6), Some("Capital".to_string()));
    g.cities.get_mut(&cap).unwrap().pop = 12;
    g.map.tiles.get_mut(&(6, 6)).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), (6, 6));
    g.map.tiles.get_mut(&(5, 7)).unwrap().district = Some(crate::name!("commercial_hub"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("commercial_hub"), (5, 7));

    let pad_city = g.found_city_for(0, (12, 6), Some("PadCity".to_string()));
    g.cities.get_mut(&pad_city).unwrap().pop = 10;
    g.map.tiles.get_mut(&(13, 6)).unwrap().district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), (13, 6));

    let spy_id = 77;
    g.spies.insert(
        spy_id,
        Spy {
            id: spy_id,
            owner: 0,
            city: Some(cap),
            level: 1,
            mission: None,
            ready_turn: 0,
            captured_by: None,
            promotions: BTreeSet::new(),
            sources_city: None,
            sources_until: 0,
        },
    );
    (g, cap, pad_city, spy_id)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, _, _, _) = setup_spy_guard_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    assert_eq!(
        off.counterspy_home_guard_post(&g, 0, &BTreeSet::new()),
        None
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_counterspies_guard_every_pad_and_hub();
    assert_eq!(
        frozen.counterspy_home_guard_post(&g, 0, &BTreeSet::new()),
        None
    );
}

#[test]
fn guards_spaceport_for_any_lane_and_falls_back_to_economic_hub() {
    let (mut g, cap, pad_city, spy_id) = setup_spy_guard_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_counterspies_guard_every_pad_and_hub();

    // Even outside Science strategy, an uncovered Spaceport is assigned first.
    assert_eq!(
        ai.counterspy_home_guard_post(&g, 0, &BTreeSet::new()),
        Some((spy_id, pad_city))
    );

    // Once no uncovered Spaceport remains, an idle Spy stationed elsewhere is
    // assigned to our IZ/Hub capital and then runs Counterspy there.
    g.cities.get_mut(&pad_city).unwrap().districts.clear();
    g.spies.get_mut(&spy_id).unwrap().city = Some(pad_city);
    assert_eq!(
        ai.counterspy_home_guard_post(&g, 0, &BTreeSet::new()),
        Some((spy_id, cap))
    );
    g.spies.get_mut(&spy_id).unwrap().city = Some(cap);
    assert!(ai.counterspy_guards_home_city(
        &g,
        0,
        spy_id,
        Some(cap),
        &BTreeSet::new(),
        &BTreeSet::new(),
    ));
}
