use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn test_plan(g: &Game, strategy: GrandStrategy, threatened: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: Some(1),
        target_city: None,
        threatened_city: threatened,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

#[test]
fn bastion_victor_defends_threatened_front_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("bastion-victor-defends-threatened-front", |ai| {
        ai.bastion_victor_defends_threatened_front
    });
}

#[test]
fn science_seat_under_attack_appoints_and_promotes_victor_in_threatened_city() {
    let mut g = Game::new_full(2, 24, 16, 8101, 200, 0, false);
    let pos = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("settler");
    let cid = g.found_city_for(0, pos, None);
    // Unlock governor titles via civics that grant them.
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let plan = test_plan(&g, GrandStrategy::Science, Some(cid));

    // Frozen/legacy parity: must do nothing.
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_bastion_victor_defends_threatened_front();
    frozen.rival_rules_frozen = true;
    frozen.defend_front_with_victor(&mut g, 0, &plan);
    assert!(!g.players[0]
        .governor_roster
        .contains_key(crate::name!("victor")));

    // Enabled: appoints Victor in threatened city and promotes Garrison Commander.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_bastion_victor_defends_threatened_front();
    ai.defend_front_with_victor(&mut g, 0, &plan);
    let state = g.players[0]
        .governor_roster
        .get(crate::name!("victor"))
        .expect("Victor must be appointed when Science seat's city is threatened");
    assert_eq!(state.city, Some(cid));
    assert!(
        state.promotions.contains("garrison_commander"),
        "Victor should take Garrison Commander (+5 CS) on threatened front: {:?}",
        state.promotions
    );
}
