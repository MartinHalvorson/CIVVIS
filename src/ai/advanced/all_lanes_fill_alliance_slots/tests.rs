use super::super::*;
use crate::game::AllianceState;

fn multi_ally_board(turn: u32) -> Game {
    let mut g = Game::new_full(3, 28, 18, 77_129, 300, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (14, 4), None);
    g.found_city_for(2, (22, 10), None);
    g.turn = turn;
    g.current = 0;
    for pid in 0..3 {
        g.players[pid].civics.insert(crate::name!("civil_service"));
        g.players[pid].civics.insert(crate::name!("early_empire"));
        for other in 0..3 {
            if pid != other {
                g.players[pid].met.insert(other);
            }
        }
    }
    // Player 0 already holds a Research Alliance with Player 1, and is a
    // declared friend of Player 2.
    let research = AllianceState {
        kind: "research".to_string(),
        points: 10.0,
        level: 1,
        ends: turn + 25,
    };
    g.players[0].alliances.insert(1, research.clone());
    g.players[1].alliances.insert(0, research);
    g.players[0].friends_until.insert(2, turn + 20);
    g.players[2].friends_until.insert(0, turn + 20);
    g
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_do_not_fill_secondary_slots() {
    let base = multi_ally_board(48);

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = off.assess(&base, 0);
    let mut g_off = base.clone();
    assert!(!off.all_lanes_fill_alliance_slots);
    off.propose_strategic_alliance(&mut g_off, 0, &plan, None);
    assert!(
        g_off.pending_deals.is_empty(),
        "off by default: holding Research Alliance blocks proposing a second Alliance"
    );

    let mut legacy = AdvancedAi::legacy();
    let mut g_legacy = base.clone();
    assert!(!legacy.fill_secondary_alliance_slots(&mut g_legacy, 0, &plan, None));

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_all_lanes_fill_alliance_slots();
    frozen.set_rival_rules_frozen();
    let mut g_frozen = base;
    assert!(!frozen.fill_secondary_alliance_slots(&mut g_frozen, 0, &plan, None));
}

#[test]
fn proposes_second_open_alliance_slot_to_declared_friend_off_cadence() {
    // Turn 53 is off the 12-turn cadence for player 0 (53 % 12 != 0).
    let mut g = multi_ally_board(53);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_all_lanes_fill_alliance_slots();
    let plan = ai.assess(&g, 0);

    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    let deal = g
        .pending_deals
        .iter()
        .find(|d| d.from == 0 && d.to == 2)
        .expect("must propose a secondary Alliance to declared friend Player 2");
    assert_eq!(
        deal.alliance.as_deref(),
        Some("economic"),
        "Science seat with Research Alliance filled opens Economic Alliance next"
    );
}

#[test]
fn skips_taken_alliance_kind_and_falls_through_to_next_open_kind() {
    let mut g = multi_ally_board(53);
    // Suppose Player 2 already holds an Economic Alliance with someone else.
    g.players[2].alliances.insert(
        1,
        AllianceState {
            kind: "economic".to_string(),
            points: 5.0,
            level: 1,
            ends: 80,
        },
    );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_all_lanes_fill_alliance_slots();
    let plan = ai.assess(&g, 0);

    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    let deal = g
        .pending_deals
        .iter()
        .find(|d| d.from == 0 && d.to == 2)
        .expect("must fall through to next open Alliance type");
    assert_eq!(
        deal.alliance.as_deref(),
        Some("cultural"),
        "when Research is ours and Economic is taken by partner, picks Cultural"
    );
}

#[test]
fn respects_denied_partner_and_refusal_cooldown() {
    let mut g = multi_ally_board(53);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_all_lanes_fill_alliance_slots();
    ai.enable_alliance_remembers_the_refusal();
    let plan = ai.assess(&g, 0);

    // Denied partner is never asked.
    ai.propose_strategic_alliance(&mut g, 0, &plan, Some(2));
    assert!(g.pending_deals.is_empty());

    // After a recent refusal, cooldown blocks asking again.
    ai.alliance_note_asked(&g, 0, 2);
    g.turn = 60;
    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    assert!(g.pending_deals.is_empty());
}
