use super::*;

fn plaza_empire(n_cities: usize) -> (Game, u32) {
    let mut g = Game::new_full(2, 32, 20, 901_001, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.players[0].government = Some("classical_republic".to_string());
    let mut cap = 0;
    for i in 0..n_cities {
        let pos = (4 + (i as i32) * 5, 6);
        let cid = g.found_city_for(0, pos, Some(format!("City{i}")));
        g.cities.get_mut(&cid).unwrap().pop = 5;
        g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
        if i == 0 {
            cap = cid;
        }
    }
    let plaza_pos = (5, 6);
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), plaza_pos);
    g.map.tiles.get_mut(&plaza_pos).unwrap().district = Some(crate::name!("government_plaza"));
    g.map.tiles.get_mut(&plaza_pos).unwrap().owner_city = Some(cap);
    (g, cap)
}

#[test]
fn gene_ships_off_registers_and_toggles() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "audience-chamber-lifts-tall-housing",
        |ai| ai.audience_chamber_lifts_tall_housing,
    );
}

#[test]
fn five_city_science_seat_claims_audience_chamber_while_off_and_frozen_keep_ancestral_hall() {
    let (g, cap) = plaza_empire(5);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    off.enable_plaza_serves_the_scientist_3();
    let mut g_off = g.clone();
    off.claim_queue_for_the_plaza_tier(&mut g_off, 0, &plan);
    assert_eq!(
        g_off.cities[&cap].queue.first(),
        Some(&Item::Building {
            building: crate::name!("ancestral_hall")
        }),
        "off: keeps Ancestral Hall"
    );

    let mut on = off.clone();
    on.enable_audience_chamber_lifts_tall_housing();
    assert!(on.audience_chamber_preferred(&g, 0));
    let mut g_on = g.clone();
    on.claim_queue_for_the_plaza_tier(&mut g_on, 0, &plan);
    assert_eq!(
        g_on.cities[&cap].queue.first(),
        Some(&Item::Building {
            building: crate::name!("audience_chamber")
        }),
        "on: 5-city empire claims Audience Chamber for +4 Housing / +2 Amenities in Governor cities"
    );

    let mut frozen = on.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.audience_chamber_preferred(&g, 0),
        "frozen rival chair stays bit-identical"
    );

    // Loyalty safety check: low-loyalty non-governor city keeps Ancestral Hall.
    let mut g_low = g;
    let last_cid = g_low.player_city_ids(0).into_iter().last().unwrap();
    g_low.cities.get_mut(&last_cid).unwrap().loyalty = 60.0;
    assert!(
        !on.audience_chamber_preferred(&g_low, 0),
        "loyalty-fragile non-governor city must avoid Audience Chamber's -2 Loyalty penalty"
    );
}
