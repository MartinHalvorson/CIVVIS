use super::*;

fn spy_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 0, false);
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    g.record_contact(0, 1);
    let rival_city = g.cities.values().find(|c| c.owner == 1).unwrap().id;
    g.board_written();
    (g, rival_city)
}

#[test]
fn spies_promote_and_target_by_board_payoff_is_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.spies_promote_and_target_by_board_payoff);
    ai.enable_spies_promote_and_target_by_board_payoff();
    assert!(ai.spies_promote_and_target_by_board_payoff);
    ai.disable_spies_promote_and_target_by_board_payoff();
    assert!(!ai.spies_promote_and_target_by_board_payoff);
}

#[test]
fn home_defender_picks_surveillance_over_offensive_promotions() {
    let (g, _rival_city) = spy_board(95_101);
    let legal = vec![
        Action::PromoteSpy {
            spy: 1,
            promotion: crate::name!("technologist"),
        },
        Action::PromoteSpy {
            spy: 1,
            promotion: crate::name!("surveillance"),
        },
        Action::PromoteSpy {
            spy: 1,
            promotion: crate::name!("cat_burglar"),
        },
    ];

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        off.board_spy_promotion_choice(&g, 0, 1, true, GrandStrategy::Science, &legal),
        None
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_spies_promote_and_target_by_board_payoff();
    let pick = on.board_spy_promotion_choice(&g, 0, 1, true, GrandStrategy::Science, &legal);
    assert_eq!(
        pick,
        Some(Action::PromoteSpy {
            spy: 1,
            promotion: crate::name!("surveillance"),
        })
    );
}

#[test]
fn active_war_boosts_listening_post_and_loyalty_gates_foment_unrest() {
    let (mut g, rival_city) = spy_board(95_102);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.cities.get_mut(&rival_city).unwrap().loyalty = 45.0;

    let off = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(
        off.board_spy_mission_bonus(
            &g,
            0,
            rival_city,
            1,
            "listening_post",
            GrandStrategy::Conquest
        ),
        0.0
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
    on.enable_spies_promote_and_target_by_board_payoff();
    let lp = on.board_spy_mission_bonus(
        &g,
        0,
        rival_city,
        1,
        "listening_post",
        GrandStrategy::Conquest,
    );
    let low_loy = on.board_spy_mission_bonus(
        &g,
        0,
        rival_city,
        1,
        "foment_unrest",
        GrandStrategy::Conquest,
    );
    assert!(
        lp >= 250.0,
        "Active-war Listening Post (+3/+6 CS) must earn strong priority; got {lp}"
    );
    assert!(
        low_loy >= 200.0,
        "Low-loyalty rival city (45) should strongly reward foment_unrest; got {low_loy}"
    );

    g.cities.get_mut(&rival_city).unwrap().loyalty = 100.0;
    let full_loy = on.board_spy_mission_bonus(
        &g,
        0,
        rival_city,
        1,
        "foment_unrest",
        GrandStrategy::Conquest,
    );
    assert!(
        full_loy < 0.0,
        "100-loyalty city should penalize foment_unrest; got {full_loy}"
    );
}
