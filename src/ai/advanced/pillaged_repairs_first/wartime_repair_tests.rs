//! Tests for fast safe-city wartime district repairs under planning rules.

use super::*;
use crate::game::Item;

fn clear_units(g: &mut Game) {
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
}

#[test]
fn safe_rear_city_at_war_pauses_slow_unit_for_quick_district_repair() {
    let mut g = Game::new_full(2, 32, 20, 94_511, 250, 0, false);
    clear_units(&mut g);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    g.turn = 160;
    g.found_city_for(0, (4, 8), None);
    g.found_city_for(1, (26, 8), None);
    let cap = g.player_city_ids(0)[0];

    let hub_pos = (5, 8);
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("commercial_hub"), hub_pos);
    g.map.tiles.get_mut(&hub_pos).unwrap().district = Some(crate::name!("commercial_hub"));
    g.map.tiles.get_mut(&hub_pos).unwrap().pillaged = true;
    g.cities.get_mut(&cap).unwrap().production = 50.0;
    g.players[0].techs.insert(crate::name!("combined_arms"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    // Queue a long military build (0% invested) in a completely safe, undamaged rear city.
    let slow_unit = Item::Unit {
        unit: crate::name!("at_crew"),
    };
    let repair_item = Item::Repair {
        repair: crate::name!("district"),
        pos: hub_pos,
    };
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cap)
        .or_default()
        .insert(
            Game::production_block_key(&repair_item),
            crate::game::HostMenuEntry {
                cost: Some(50.0),
                turns: Some(2.0),
            },
        );
    g.cities.get_mut(&cap).unwrap().queue = vec![slow_unit.clone()];
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.claim_pillaged_repairs(&mut g, 0);
    assert!(
        matches!(
            g.cities[&cap].queue.first(),
            Some(Item::Repair { repair, pos }) if *repair == "district" && *pos == hub_pos
        ),
        "safe rear city should pause a slow wartime unit for a quick Commercial Hub repair, got {:?}",
        g.cities[&cap].queue
    );

    // Verify a city actively under fire keeps its military defender.
    g.cities.get_mut(&cap).unwrap().queue = vec![slow_unit.clone()];
    g.cities.get_mut(&cap).unwrap().hp = 120;
    g.board_written();
    ai.claim_pillaged_repairs(&mut g, 0);
    assert_eq!(
        g.cities[&cap].queue.first(),
        Some(&slow_unit),
        "damaged city under fire must keep its military defender"
    );
}
