use crate::ai::advanced::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{AllianceState, Game};

fn alliance_board() -> Game {
    let mut g = Game::new_full(4, 32, 20, 420_777, 250, 0, false);
    g.turn = 60;
    for pid in 0..4 {
        g.players[pid].civics.insert(crate::name!("civil_service"));
        g.players[pid].civics.insert(crate::name!("early_empire"));
        for other in 0..4 {
            if pid != other {
                g.record_contact(pid, other);
            }
        }
    }
    g
}

fn make_friends(g: &mut Game, a: usize, b: usize, until: u32) {
    g.players[a].friends_until.insert(b, until);
    g.players[b].friends_until.insert(a, until);
}

fn make_ally(g: &mut Game, a: usize, b: usize, kind: &str, ends: u32) {
    make_friends(g, a, b, ends);
    let state = AllianceState {
        kind: kind.to_string(),
        points: 0.0,
        level: 1,
        ends,
    };
    g.players[a].alliances.insert(b, state.clone());
    g.players[b].alliances.insert(a, state);
}

fn science_plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 60,
    }
}

#[test]
fn stacks_secondary_alliance_with_existing_declared_friend_once_primary_stands() {
    let mut g = alliance_board();
    // Primary Research Alliance already stands with player 1.
    make_ally(&mut g, 0, 1, "research", 90);
    // Player 2 is an existing Declared Friend; player 3 is NOT a friend.
    make_friends(&mut g, 0, 2, 90);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = science_plan();
    ai.trade_and_ally(&mut g, 0, &plan, None);

    let proposed: Vec<_> = g
        .pending_deals
        .iter()
        .filter(|deal| deal.from == 0 && deal.alliance.is_some())
        .collect();
    assert_eq!(proposed.len(), 1, "at most one alliance proposal per turn");
    assert_eq!(proposed[0].to, 2, "must target the Declared Friend");
    assert_eq!(
        proposed[0].alliance.as_deref(),
        Some("economic"),
        "Science seat picks Economic second after Research"
    );

    // Once Economic is also active with player 2 and player 3 becomes a friend,
    // player 3 gets offered Cultural next.
    g.pending_deals.clear();
    make_ally(&mut g, 0, 2, "economic", 90);
    make_friends(&mut g, 0, 3, 90);
    ai.trade_and_ally(&mut g, 0, &plan, None);
    let next: Vec<_> = g
        .pending_deals
        .iter()
        .filter(|deal| deal.from == 0 && deal.alliance.is_some())
        .collect();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].to, 3);
    assert_eq!(next[0].alliance.as_deref(), Some("cultural"));
}

#[test]
fn non_friends_are_never_offered_secondary_alliances() {
    let mut g = alliance_board();
    make_ally(&mut g, 0, 1, "research", 90);
    // Players 2 and 3 are met and peaceful, but NOT Declared Friends.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.trade_and_ally(&mut g, 0, &science_plan(), None);
    assert!(
        g.pending_deals
            .iter()
            .all(|deal| deal.from != 0 || deal.alliance.is_none()),
        "secondary stacking never locks in non-friends"
    );
}

#[test]
fn stands_aside_until_primary_alliance_stands_and_never_sends_two_in_one_turn() {
    let mut g = alliance_board();
    make_friends(&mut g, 0, 1, 90);
    make_friends(&mut g, 0, 2, 90);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.trade_and_ally(&mut g, 0, &science_plan(), None);

    let proposed: Vec<_> = g
        .pending_deals
        .iter()
        .filter(|deal| deal.from == 0 && deal.alliance.is_some())
        .collect();
    assert_eq!(
        proposed.len(),
        1,
        "only the primary alliance is proposed when primary is missing"
    );
    assert_eq!(proposed[0].alliance.as_deref(), Some("research"));
}

#[test]
fn legacy_and_untargeted_seats_stay_unchanged() {
    for mut ai in [AdvancedAi::legacy(), AdvancedAi::new()] {
        let mut g = alliance_board();
        make_ally(&mut g, 0, 1, "research", 90);
        make_friends(&mut g, 0, 2, 90);
        ai.trade_and_ally(&mut g, 0, &science_plan(), None);
        assert!(
            g.pending_deals
                .iter()
                .all(|deal| deal.from != 0 || deal.alliance.is_none()),
            "legacy and untargeted seats must not stack secondary alliances"
        );
    }
}

#[test]
fn respects_denied_target_and_refusal_cooldown() {
    let mut g = alliance_board();
    make_ally(&mut g, 0, 1, "research", 90);
    make_friends(&mut g, 0, 2, 90);
    make_friends(&mut g, 0, 3, 90);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_alliance_remembers_the_refusal();
    ai.alliance_note_asked(&g, 0, 2);

    let mut plan = science_plan();
    plan.target_player = Some(3);
    ai.trade_and_ally(&mut g, 0, &plan, None);
    assert!(
        g.pending_deals
            .iter()
            .all(|deal| deal.from != 0 || deal.alliance.is_none()),
        "both refusal-barred friend 2 and strategic target friend 3 are skipped"
    );
}
