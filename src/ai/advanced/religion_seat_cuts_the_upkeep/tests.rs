use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn board() -> (Game, AdvancedAi) {
    let mut g = Game::new(2, 30, 20, 90_948, 250, 0);
    let city = g.found_city_for(0, (6, 8), None);
    g.turn = 71;
    g.players[0].religion = Some("Catholicism".into());
    g.players[0].religion_beliefs = vec!["work_ethic".into()];
    g.players[0].government = Some("classical_republic".into());
    g.players[0].gold = 1.0;
    g.players[0].gold_per_turn = -8.0;
    g.players[0].civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "foreign_trade",
            "state_workforce",
            "early_empire",
            "political_philosophy",
            "recorded_history",
            "theology",
        ]
        .into_iter()
        .map(Name::new),
    );
    g.players[0].policies = ["ilkum", "scripture", "charismatic_leader", "urban_planning"]
        .into_iter()
        .map(Name::new)
        .collect();
    let pos = g.cities[&city].pos;
    for (kind, count) in [
        ("archer", 6),
        ("heavy_chariot", 4),
        ("spearman", 2),
        ("catapult", 2),
    ] {
        for _ in 0..count {
            g.spawn_unit(kind, 0, pos);
        }
    }
    g.host_policy_windows.insert(
        0,
        crate::game::HostPolicyWindow {
            turn: 71,
            open: true,
        },
    );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.solvent_or_hold = true;
    ai.bankruptcy_exits_the_drain_2 = true;
    (g, ai)
}

fn has(g: &Game, card: &str) -> bool {
    g.players[0].policies.contains(&Name::new(card))
}

#[test]
fn religion_upkeep_never_opens_a_paid_host_window() {
    let (mut g, ai) = board();
    g.host_policy_windows.get_mut(&0).unwrap().open = false;
    let before = g.players[0].policies.clone();
    ai.strategic_policies(&mut g, 0, GrandStrategy::Religion);
    assert_eq!(g.players[0].policies, before);
    assert_eq!(g.players[0].gold, 1.0);
    assert_eq!(ai.drain_card_turn.get(), None);
}

#[test]
fn religion_upkeep_protects_theological_strength_work_ethic_and_paying_gold() {
    let (g, _) = board();
    for card in [
        "scripture",
        "religious_orders",
        "revelation",
        "limitanei",
        "praetorium",
    ] {
        assert!(
            !AdvancedAi::religion_upkeep_may_displace(&g, 0, card, 14.0),
            "{card}"
        );
    }
    assert!(AdvancedAi::religion_upkeep_may_displace(
        &g,
        0,
        "urban_planning",
        14.0
    ));
    assert!(
        !AdvancedAi::religion_upkeep_may_displace(&g, 0, "god_king", 2.0),
        "one Gold gained after giving up capital Gold is below the floor"
    );
    let mut ordinary = g;
    ordinary.players[0].religion_beliefs.clear();
    assert!(AdvancedAi::religion_upkeep_may_displace(
        &ordinary,
        0,
        "scripture",
        14.0
    ));
}
