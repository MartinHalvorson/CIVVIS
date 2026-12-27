use super::*;
use crate::game::{GovernorState, HostMenuEntry};
use std::collections::BTreeSet;
use std::sync::Arc;

#[test]
fn magnus_provision_leads_the_settlers_is_opt_in() {
    assert!(!BasicAi::new().magnus_provision_leads_the_settlers);
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "magnus-provision-leads-the-settlers",
        |ai| ai.magnus_provision_leads_the_settlers_on(),
    );
}

fn quote(g: &mut Game, city: u32, item: &str, cost: f64, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            item.to_owned(),
            HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
}

fn magnus_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 42_139, 300, 0, false);
    g.units.clear();
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    g.turn = 20;
    let hub = g.found_city_for(0, (6, 8), None);
    let sat = g.found_city_for(0, (12, 8), None);
    g.cities.get_mut(&hub).unwrap().pop = 8;
    g.cities.get_mut(&sat).unwrap().pop = 4;
    g.cities.get_mut(&hub).unwrap().queue.clear();
    g.cities.get_mut(&sat).unwrap().queue.clear();
    g.players[0].governor_roster.insert(
        "magnus".to_string(),
        GovernorState {
            city: Some(hub),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::from(["provision".to_string()]),
        },
    );
    g.players[0].governors.push(hub);
    assert!(BasicAi::city_has_magnus_provision(&g, 0, hub));
    assert!(!BasicAi::city_has_magnus_provision(&g, 0, sat));
    (g, hub, sat)
}

#[test]
fn satellite_defers_settler_to_magnus_provision_hub() {
    let (mut g, hub, sat) = magnus_board();
    quote(&mut g, hub, "unit:settler", 110.0, 6.0);
    quote(&mut g, sat, "unit:settler", 110.0, 18.0);

    let off = BasicAi::new();
    assert!(!off.magnus_provision_defers_settler(&g, 0, sat));

    let mut on = BasicAi::new();
    on.magnus_provision_leads_the_settlers = true;
    assert!(on.magnus_provision_defers_settler(&g, 0, sat));
    assert!(!on.magnus_provision_defers_settler(&g, 0, hub));

    // Once the satellite already invested hammers, finish rather than waste them.
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    let key = Game::item_progress_key(&settler);
    g.cities
        .get_mut(&sat)
        .unwrap()
        .production_progress
        .insert(key, 20.0);
    assert!(!on.magnus_provision_defers_settler(&g, 0, sat));
}
