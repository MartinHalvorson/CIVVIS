use super::*;

#[test]
fn friends_host_our_embassy_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("friends-host-our-embassy", |ai| {
        ai.friends_host_our_embassy
    });
}

/// The large table without barbarians on turn 60: eight majors that all met us, each
/// with a city, every rival Unfriendly, and Gold for a mission.
fn table() -> Game {
    let mut g = Game::new_full(8, 84, 54, 731_203, 250, 0, false);
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    for pid in 0..8 {
        if g.player_city_ids(pid).is_empty() {
            g.found_city_for(pid, (8 + pid as i32 * 8, 16), None);
        }
        if pid > 0 {
            g.record_contact(0, pid);
            reads(&mut g, pid, "UNFRIENDLY");
        }
    }
    g.turn = 60;
    g.players[0].gold = 300.0;
    g
}

fn reads(g: &mut Game, rival: usize, state: &str) {
    g.players[rival]
        .observed_diplomatic_state
        .insert(0, state.into());
}

fn friends(g: &mut Game, friend: usize, until: u32) {
    g.players[0].friends_until.insert(friend, until);
    g.players[friend].friends_until.insert(0, until);
    reads(g, friend, "DECLARED_FRIEND");
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.set_keeps_its_assignment();
    if gene {
        ai.enable_friends_host_our_embassy();
    }
    ai
}

/// The rival that gets our mission this turn.
fn sent(ai: &mut AdvancedAi, g: &mut Game) -> Option<usize> {
    let held = |g: &Game, other| g.diplomatic_mission_to(0, other).is_some();
    let before: Vec<bool> = (0..8).map(|other| held(g, other)).collect();
    ai.send_a_mission(g, 0, None);
    (0..8).find(|&other| held(g, other) != before[other])
}

#[test]
fn an_old_war_stops_no_mission_to_a_friend() {
    let mut g = table();
    friends(&mut g, 3, 80);
    g.players[0].grievances.insert(3, 120.0);
    assert_eq!(sent(&mut seat(false), &mut g.clone()), None);
    assert_eq!(sent(&mut seat(true), &mut g), Some(3));

    // An Unfriendly rival refuses, whoever wronged whom.
    let mut g = table();
    g.players[0].grievances.insert(3, 120.0);
    assert_eq!(sent(&mut seat(true), &mut g), None);
}

#[test]
fn a_neutral_rival_goes_before_the_friend_whose_pact_ends_first() {
    let mut g = table();
    friends(&mut g, 2, 78);
    friends(&mut g, 3, 64);
    reads(&mut g, 5, "NEUTRAL");
    let mut ai = seat(true);
    assert_eq!(sent(&mut ai, &mut g), Some(5));
    g.turn += 1;
    assert_eq!(sent(&mut ai, &mut g), Some(3));
    g.turn += 1;
    assert_eq!(sent(&mut ai, &mut g), Some(2));
}

#[test]
fn a_person_no_ask_reaches_gets_none() {
    let mut g = table();
    reads(&mut g, 4, "NEUTRAL");
    friends(&mut g, 3, 80);
    let mut ai = seat(true);
    ai.set_unheard_friendships([4].into());
    assert_eq!(sent(&mut ai, &mut g), Some(3));
    let mut off = seat(false);
    off.set_unheard_friendships([4].into());
    g.players[3].observed_diplomatic_state.clear();
    assert!(!off.no_mission_lands_at(&g, 4));
}

#[test]
fn a_friend_that_got_none_is_asked_again_after_five_turns() {
    let mut g = table();
    friends(&mut g, 3, 90);
    let waits = |gene: bool, g: &mut Game| {
        let mut ai = seat(gene);
        // The order went out and the host did not take it.
        ai.record_mission_ask(g, &Action::SendDelegation { player: 3 });
        let asked = g.turn;
        let again = (1..30)
            .find(|later| {
                g.turn = asked + later;
                ai.mission_partner_open(g, 0, 3)
            })
            .expect("asked again some day");
        g.turn = asked;
        again
    };
    assert_eq!(waits(true, &mut g), ASK_AGAIN);
    assert!(waits(false, &mut g) > ASK_AGAIN);
}

#[test]
fn an_ask_the_rules_refuse_starts_no_wait() {
    let mut g = table();
    friends(&mut g, 3, 90);
    // Diplomatic Service ends Delegations, and the Gold is short of an Embassy.
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    g.players[0].gold = 15.0;
    for gene in [false, true] {
        let mut ai = seat(gene);
        assert_eq!(sent(&mut ai, &mut g.clone()), None);
        assert_eq!(ai.mission_partner_open(&g, 0, 3), gene);
    }
}
