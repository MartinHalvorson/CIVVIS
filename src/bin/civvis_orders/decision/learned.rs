//! A late turn's look for what a finished civic or technology, or a new Governor title,
//! has brought, and for nothing else.
//!
//! A rival whose first look was planned ahead (`session/ahead.rs`) learns only as its
//! turn opens that a civic is done. It has to choose the next one, and may change its
//! cards for free on that very turn. A whole second look for that took 1.5 seconds of a
//! late round in Civ VI, and there were four or five in every round.
//!
//! All else stays as the first look left it: the queues, the deals, every unit and what
//! the agent had in mind for it. In 2,880 pairs of simulated games on one map each,
//! seats that let their units and plans stand at such a look won 0.3 +/- 0.7 points less
//! often and scored 0.2 +/- 0.3% less than with the whole one.

use super::*;

/// What such a look can give orders for.
const ANSWERS: [&str; 8] = [
    "research",
    "civic",
    "government",
    "policy_deck",
    "governor_appoint",
    "governor_assign",
    "governor_promote",
    "envoy",
];

/// The orders of such a look. The agent is only read: it plans on a copy, so what it
/// remembers of the turn's first look stands.
pub(in super::super) fn rows(
    mirror: &mut LiveMirror,
    ai: &AdvancedAi,
    snapshot: &Snapshot,
    state: &StateSnapshot,
    arm: DecisionArm<'_>,
    memory: &mut DecisionMemory,
) -> Vec<Order> {
    let mut ai = ai.clone();
    ready_the_agent(mirror, &mut ai, state, arm, &mut memory.ledger);
    let scope = Scope {
        told: false,
        roster_plan: arm.roster_plan,
        learned: true,
    };
    let mut turn = Turn::plan(mirror, &mut ai, snapshot, state, memory, scope);
    // No build is ordered, so none is remembered as ours.
    planned_actions::append(
        turn.ai,
        turn.mirror,
        turn.state,
        &turn.planned,
        turn.planned_from,
        &mut turn.memory.ours.clone(),
        &mut BTreeMap::new(),
        &mut turn.orders,
        &mut turn.notes,
    );
    turn.orders.retain(|order| ANSWERS.contains(&order.kind));

    let memory = turn.memory;
    memory
        .host_move_refusals
        .suppress_same_turn_replays(&mut turn.orders, state, &mut memory.ours);
    memory.governor_exchange.prepare(state, &mut turn.orders);
    let refusals = &mut memory.host_order_refusals;
    let orders = std::mem::take(&mut turn.orders);
    withhold_refused_orders_sparing(orders, state, refusals, |_, _| false).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verification::{OrderCheck, Verdict};

    const ARM: DecisionArm<'static> = DecisionArm {
        roster_plan: false,
        war_from_plan: false,
        forced_on: &[],
        withheld: &[],
    };

    fn agent() -> AdvancedAi {
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        ai
    }

    fn board() -> (LiveMirror, Snapshot, StateSnapshot) {
        let (snapshot, mut state) = crate::tests::local_barbarian_defense_board();
        state.frame = 1;
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        (mirror, snapshot, state)
    }

    #[test]
    fn it_chooses_what_to_learn_and_leaves_cities_and_units_alone() {
        let ai = agent();
        let (mut mirror, snapshot, state) = board();
        let whole = |ai: &AdvancedAi, memory: &mut DecisionMemory| {
            let (mut mirror, snapshot, state) = board();
            let turn = &mut ai.clone();
            play_turn(&mut mirror, turn, &snapshot, &state, ARM, memory, false).orders
        };
        let kinds = |orders: &[Order]| orders.iter().map(|row| row.kind).collect::<BTreeSet<_>>();

        // The board gives work to the units, the city and the scholars.
        let all = kinds(&whole(&ai, &mut DecisionMemory::default()));
        for kind in ["unit", "produce", "research", "civic"] {
            assert!(all.contains(kind), "{kind} is not in {all:?}");
        }

        let mut memory = DecisionMemory::default();
        memory.ours.insert(7, "BUILDING_MONUMENT".to_owned());
        let orders = rows(&mut mirror, &ai, &snapshot, &state, ARM, &mut memory);
        let learned = kinds(&orders);
        assert!(
            learned.contains("research") && learned.contains("civic"),
            "{learned:?}"
        );
        assert!(
            learned.iter().all(|kind| ANSWERS.contains(kind)),
            "{learned:?}"
        );
        // It chooses as the whole look does.
        let chosen = |orders: &[Order], kind: &str| {
            let row = orders.iter().find(|row| row.kind == kind);
            row.and_then(|row| row.verb.clone())
        };
        let wanted = whole(&ai, &mut DecisionMemory::default());
        for kind in ["research", "civic"] {
            assert_eq!(chosen(&orders, kind), chosen(&wanted, kind), "{kind}");
        }
        // And no build is remembered that nobody ordered.
        assert_eq!(memory.ours[&7], "BUILDING_MONUMENT");
        assert_eq!(memory.last_look, None);
    }

    #[test]
    fn what_the_host_refused_time_and_again_is_not_sent_again() {
        let ai = agent();
        let (mut mirror, snapshot, state) = board();
        let mut memory = DecisionMemory::default();
        let first = rows(&mut mirror, &ai, &snapshot, &state, ARM, &mut memory);
        let civic = first.into_iter().find(|row| row.kind == "civic").unwrap();
        let refused = [OrderCheck {
            order: IssuedOrder {
                kind: civic.kind.to_owned(),
                subject: civic.subject,
                verb: civic.verb.clone(),
                pos: civic.pos,
            },
            verdict: Verdict::Failed("not_available".to_owned()),
        }];
        for turn in 28..=30 {
            memory.host_order_refusals.observe(&refused, turn);
        }
        let again = rows(&mut mirror, &ai, &snapshot, &state, ARM, &mut memory);
        let sent = |row: &Order| row.kind == "civic" && row.verb == civic.verb;
        assert!(!again.iter().any(sent));
    }
}
