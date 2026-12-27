use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn tactical_veterans_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("tactical-veterans-retreat-and-promote-to-survive", |ai| {
        ai.tactical_veterans_retreat_and_promote_to_survive
    });
}

fn veteran_front_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 80_404, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.board_written();
    let _cap = g.found_city_for(0, (6, 6), None);
    let _rival = g.found_city_for(1, (14, 6), None);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let defender = g.spawn_test_unit("swordsman", 0, (8, 6));
    {
        let u = g.units.get_mut(&defender).unwrap();
        u.hp = 40;
        u.xp = 20;
    }
    g.spawn_test_unit("swordsman", 1, (9, 6));
    g.board_written();
    (g, defender)
}

#[test]
fn wounded_frontline_soldier_emergency_promotes_and_frozen_stays_unchanged() {
    let (mut g, defender) = veteran_front_board();
    assert!(!g.available_promotions(defender).is_empty());

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_tactical_veterans_retreat_and_promote_to_survive();

    // Frozen rival chair stays a strict no-op.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    let mut field = frozen.danger_field(&frozen_g, 0, false);
    let mut doomed = BTreeSet::new();
    assert_eq!(
        frozen.protect_and_promote_frontline_veterans(
            &mut frozen_g,
            0,
            &plan,
            &mut field,
            &mut doomed
        ),
        0
    );
    assert_eq!(frozen_g.units[&defender].hp, 40);

    // Enabled planning seat emergency-promotes for +50 HP combat heal.
    let plan = ai.assess(&g, 0);
    let mut field = ai.danger_field(&g, 0, false);
    let mut doomed = BTreeSet::new();
    assert_eq!(
        ai.protect_and_promote_frontline_veterans(&mut g, 0, &plan, &mut field, &mut doomed),
        1
    );
    assert!(
        g.units[&defender].hp >= 85,
        "emergency promotion should heal wounded frontline unit by +50 HP (got {})",
        g.units[&defender].hp
    );
}
