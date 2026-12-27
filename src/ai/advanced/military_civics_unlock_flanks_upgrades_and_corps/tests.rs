use super::*;

fn civic_board() -> Game {
    let mut g = Game::new_full(2, 24, 16, 905_001, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    let _c0 = g.found_city_for(0, (5, 5), Some("Shield".into()));
    let _c1 = g.found_city_for(1, (16, 10), Some("Rival".into()));
    g.record_contact(0, 1);
    for dx in 0..3 {
        g.spawn_test_unit("warrior", 0, (5 + dx, 6));
    }
    for dx in 0..5 {
        g.spawn_test_unit("swordsman", 1, (14 + dx % 3, 9 + dx / 3));
    }
    g.players[0].techs.insert(crate::name!("iron_working"));
    g
}

#[test]
fn gene_ships_off_registers_and_toggles() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "military-civics-unlock-flanks-upgrades-and-corps",
        |ai| ai.military_civics_unlock_flanks_upgrades_and_corps,
    );
}

#[test]
fn boosts_military_tradition_and_mercenaries_under_stronger_rival_with_frozen_parity() {
    let g = civic_board();
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let mut on = off.clone();
    on.enable_military_civics_unlock_flanks_upgrades_and_corps();
    let mut frozen = on.clone();
    frozen.set_rival_rules_frozen();

    let mt_off = off.civic_value(&g, 0, "military_tradition", GrandStrategy::Science);
    let mt_on = on.civic_value(&g, 0, "military_tradition", GrandStrategy::Science);
    let mt_frozen = frozen.civic_value(&g, 0, "military_tradition", GrandStrategy::Science);
    assert!(
        mt_on > mt_off + 5.0,
        "on ({mt_on}) must boost military_tradition above off ({mt_off}) under stronger rival"
    );
    assert_eq!(
        mt_frozen, mt_off,
        "frozen rival chair must stay bit-identical"
    );

    let merc_off = off.civic_value(&g, 0, "mercenaries", GrandStrategy::Science);
    let merc_on = on.civic_value(&g, 0, "mercenaries", GrandStrategy::Science);
    assert!(
        merc_on > merc_off + 5.0,
        "on ({merc_on}) must boost mercenaries above off ({merc_off}) with 3 upgradable Warriors"
    );
}
