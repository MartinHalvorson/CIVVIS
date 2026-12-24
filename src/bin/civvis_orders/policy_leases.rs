//! The one-turn leases a reply renews for the mod's combat policies.
//!
//! A leader's statement is answered by the mod's own layer, a Congress ballot
//! when the session opens, and a queued strike when its turn comes: each often
//! before this frame's orders land. So a policy the mod reads there cannot be
//! asked for when it is needed. Every reply renews it for one turn, and none
//! can leak into a later frame or the next game.

use super::*;

/// The lease of one policy, for the host player `subject` if it names one.
fn lease(verb: &str, subject: Option<i64>) -> Order {
    Order {
        kind: "combat_policy",
        subject,
        verb: Some(verb.to_string()),
        pos: None,
    }
}

/// Append the leases this seat's genes ask for.
pub(super) fn append_policy_leases(
    ai: &civvis::ai::AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
) {
    let strikes = orders.iter().any(|order| {
        order.kind == "unit" && matches!(order.verb.as_deref(), Some("ATTACK" | "RANGE_ATTACK"))
    });
    if strikes && ai.live_strike_survival_enabled() {
        orders.push(lease("DOOMED_BLOW_VETO", None));
    }
    // `score-seat-keeps-friends`: the dialogue closer accepts a major's
    // offered friendship. The subject is the host player the campaign names,
    // whose offer keeps the refusal: one order each, or one with no subject.
    if let Some(spared) = ai.score_seat_keeps_friends_lease(&mirror_state.game, 0) {
        let mut hosts: Vec<Option<i64>> = spared
            .into_iter()
            .filter_map(|player| host_player_target(mirror_state, state, player))
            .map(Some)
            .collect();
        if hosts.is_empty() {
            hosts.push(None);
        }
        orders.extend(
            hosts
                .into_iter()
                .map(|host| lease("SCORE_SEAT_KEEPS_FRIENDS", host)),
        );
    }
    if ai.dialogue_never_declares_war_enabled() {
        orders.push(lease("DIALOGUE_NEVER_DECLARES_WAR", None));
    }
    // `congress-guards-the-leader` and `world-religion-condemns-the-faith-2`:
    // the agent's ballots in the World Congress and on the World Religion.
    if ai.congress_guards_the_leader_enabled() {
        orders.push(lease("CONGRESS_GUARDS_THE_LEADER", None));
    }
    if ai.world_religion_condemns_the_faith_enabled() {
        orders.push(lease("WORLD_RELIGION_CONDEMNS", None));
    }
}
