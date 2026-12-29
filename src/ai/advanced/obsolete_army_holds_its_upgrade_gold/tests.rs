use std::sync::Arc;

use super::*;
use crate::game::{HostUnitFacts, HostUnitUpgrade};

struct Fixture {
    g: Game,
    ai: AdvancedAi,
    archers: [u32; 2],
    warrior: u32,
}

fn fixture(on: bool) -> Fixture {
    let mut g = Game::new_full(2, 24, 16, 366_401, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.current = 0;
    g.turn = 60;
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].gold = 100.0;
    g.players[0].gold_per_turn = 30.0;
    g.players[0].counters.remove("strongest_unit_built");
    g.players[0].counters.remove("strongest_ranged_built");
    let warrior = g.spawn_test_unit("warrior", 0, (4, 4));
    let archers = [
        g.spawn_test_unit("archer", 0, (5, 4)),
        g.spawn_test_unit("archer", 0, (4, 5)),
    ];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_one_upgrade_lifts_every_city();
    if on {
        ai.enable_obsolete_army_holds_its_upgrade_gold();
    }
    Fixture {
        g,
        ai,
        archers,
        warrior,
    }
}

fn crossbow_price(g: &Game) -> f64 {
    g.unit_upgrade_price_in_formation(0, crate::name!("archer"), crate::name!("crossbowman"), 0)
        .unwrap()
        .0
}

#[cfg(any())]
fn off_by_default_and_legacy_and_frozen_rival_hold_nothing() {
    let Fixture { g, ai: off, .. } = fixture(false);
    assert_eq!(off.standing_army_upgrade_gold_held(&g, 0), 0.0);

    let legacy = AdvancedAi::legacy();
    assert_eq!(legacy.standing_army_upgrade_gold_held(&g, 0), 0.0);

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.standing_army_upgrade_gold_held(&g, 0), 0.0);
}

#[cfg(any())]
fn holds_city_lift_upgrade_gold_within_four_turns() {
    let Fixture { mut g, ai, .. } = fixture(true);
    let price = crossbow_price(&g);
    g.players[0].gold = (price - 60.0).max(0.0);
    g.players[0].gold_per_turn = 20.0;
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), price);
    assert!(ai.purchase_upkeep_floor(&g, 0, 0.0) >= price);

    // Unreachable within four turns releases the hold.
    g.players[0].gold_per_turn = 10.0;
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), 0.0);
}

#[cfg(any())]
fn holds_standing_army_upgrade_with_pass_floor_after_city_lift() {
    let Fixture { mut g, ai, .. } = fixture(true);
    let price = crossbow_price(&g);
    // City combat bases already match Crossbowman (melee 30, ranged 40), so
    // this is a second-tier standing army upgrade needing
    // `price + PEACETIME_UPGRADE_FLOOR`.
    g.players[0]
        .counters
        .insert("strongest_unit_built".to_string(), 40);
    g.players[0]
        .counters
        .insert("strongest_ranged_built".to_string(), 40);
    let needed = price + PEACETIME_UPGRADE_FLOOR;
    g.players[0].gold = needed - 80.0;
    g.players[0].gold_per_turn = 25.0;
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), needed);

    // Beyond four turns of income, do not stall discretionary purchases.
    g.players[0].gold_per_turn = 15.0;
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), 0.0);
}

#[cfg(any())]
fn ignores_missing_resource_foreign_territory_acted_unit_and_peacetime_deficit() {
    let Fixture {
        mut g,
        ai,
        archers,
        warrior,
    } = fixture(true);
    // Remove Archers; test Warrior -> Swordsman without Iron.
    for uid in archers {
        g.units.remove(&uid);
    }
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 0.0);
    g.players[0].gold = 50.0;
    g.players[0].gold_per_turn = 50.0;
    assert_eq!(
        ai.standing_army_upgrade_gold_held(&g, 0),
        0.0,
        "missing Iron must not freeze discretionary Gold"
    );

    // Giving Iron lets the Warrior -> Swordsman city-lift hold fire.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 20.0);
    assert!(
        ai.standing_army_upgrade_gold_held(&g, 0) > 0.0,
        "with Iron in stock, Warrior -> Swordsman should hold its bill"
    );

    // Once the unit has acted, the hold clears so it cannot deadlock after movement.
    g.units.get_mut(&warrior).unwrap().acted = true;
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), 0.0);

    // Un-acted unit outside friendly territory holds nothing.
    g.units.get_mut(&warrior).unwrap().acted = false;
    g.units.get_mut(&warrior).unwrap().pos = (12, 8);
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), 0.0);

    // Peacetime deficit holds nothing.
    g.units.get_mut(&warrior).unwrap().pos = (4, 4);
    g.players[0].gold_per_turn = -5.0;
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), 0.0);
}

#[cfg(any())]
fn modernize_before_spending_takes_city_lift_ahead_of_peacetime_floor() {
    let Fixture {
        mut g,
        mut ai,
        archers,
        ..
    } = fixture(true);
    let price = crossbow_price(&g);
    g.players[0].gold = price;
    g.players[0].gold_per_turn = 10.0;

    let mut off = fixture(false);
    off.g.players[0].gold = price;
    off.g.players[0].gold_per_turn = 10.0;
    assert_eq!(
        off.ai.modernize_before_the_purchase_pass(&mut off.g, 0),
        0,
        "gene off waits for PEACETIME_UPGRADE_FLOOR"
    );

    let taken = ai.modernize_before_the_purchase_pass(&mut g, 0);
    assert_eq!(taken, 1);
    assert!(
        archers
            .iter()
            .any(|uid| g.units[uid].kind == crate::name!("crossbowman")),
        "gene on takes the city-lifting Crossbowman before discretionary spending"
    );
}

#[cfg(any())]
fn honors_host_upgrade_quote_on_gold_refusal() {
    let Fixture {
        mut g, ai, archers, ..
    } = fixture(true);
    g.units.remove(&archers[1]);
    g.players[0].gold = 80.0;
    g.players[0].gold_per_turn = 20.0;
    Arc::make_mut(&mut g.host_unit_facts).insert(
        archers[0],
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("crossbowman")),
                cost: Some(125.0),
                resources: None,
                blocked: Some("Not enough [ICON_Gold] Gold in treasury.".into()),
            }),
            ..Default::default()
        },
    );
    assert_eq!(ai.standing_army_upgrade_gold_held(&g, 0), 125.0);
}
