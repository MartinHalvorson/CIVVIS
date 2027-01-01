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

/// What is chosen for the case that a civic or a technology is done when the turn opens
/// ([`next`]), and the kind it goes out as: the control mod carries these out only then
/// (`premature` in `CivvisSoloSeat.lua`).
const THEN: [(&str, &str); 6] = [
    ("research", "then_research"),
    ("civic", "then_civic"),
    ("government", "then_government"),
    ("policy_deck", "then_policy_deck"),
    ("governor_appoint", "then_governor_appoint"),
    ("governor_promote", "then_governor_promote"),
];

/// The orders for the case that the civic or the technology `under_way` is done when the
/// turn opens.
#[derive(Clone)]
pub(in super::super) struct Next {
    pub(in super::super) civic: bool,
    pub(in super::super) under_way: String,
    pub(in super::super) orders: Vec<IssuedOrder>,
}

/// What a seat does next if a civic or a technology is done when a late turn opens, beside
/// the orders `rows` of that turn's plan and on the board `planned` as they leave it. Left
/// to a later look that kept the person waiting for a second, three or four times in a
/// round of nine rivals.
///
/// Where the turn's culture completes the civic: the next one, the government, the policy
/// cards, which the host lets a seat change for free on that turn alone, and the Governor
/// title that some civics bring. Over 14 recorded games that reckoning was right for 359 of
/// 387. Else the next technology, for the one that a Eureka completes (78 of 533).
///
/// Nothing remembers these orders but the caller. The host is told of them in the second
/// part of the answer, under names of their own.
pub(in super::super) fn next(
    ai: &AdvancedAi,
    mirror: &mut LiveMirror,
    mut planned: Game,
    state: &StateSnapshot,
    memory: &mut DecisionMemory,
    rows: &[Order],
) -> Option<(Next, Vec<Order>)> {
    let civic = state.civic_due?;
    let chosen: &[&str] = if civic {
        &["civic", "government", "policy_deck"]
    } else {
        &["research"]
    };
    if rows.iter().any(|row| chosen.contains(&row.kind)) {
        return None;
    }
    let game = &mut mirror.game;
    let under_way = if civic { &state.civic } else { &state.research }.clone()?;
    let seat = &game.players[0];
    let name = if civic { &seat.civic } else { &seat.research };
    let name = civvis::name::Name::new(name.as_deref()?);
    let finish = if civic {
        Game::foresee_finished_civic
    } else {
        Game::foresee_finished_research
    };
    if !finish(&mut planned, 0, name) || !finish(game, 0, name) {
        return None;
    }

    let mut ai = ai.clone();
    planned.current = 0;
    let planned_from = planned.log.len();
    planned.keep_rival_yields(true);
    planned.keep_own_yields(true);
    ai.plan_what_was_learned(&mut planned, 0, civic);
    let mut orders = Vec::new();
    planned_actions::append(
        &ai,
        mirror,
        state,
        &planned,
        planned_from,
        &mut memory.ours.clone(),
        &mut BTreeMap::new(),
        &mut orders,
        &mut Vec::new(),
    );
    // The plan moves a Governor: no title goes out behind that.
    let moves = rows.iter().any(|row| row.kind == "governor_assign");
    orders.retain(|order| match order.kind {
        "research" => !civic,
        "civic" | "government" | "policy_deck" => civic,
        kind => civic && !moves && kind.starts_with("governor_"),
    });
    let mut orders = within_limits(orders, state, memory);
    orders.retain(|order| order.kind != "governor_assign");
    let next = Next {
        civic,
        under_way,
        orders: orders.iter().map(IssuedOrder::of).collect(),
    };
    for order in &mut orders {
        let then = THEN.iter().find(|(kind, _)| *kind == order.kind);
        order.kind = then.expect("only these are kept").1;
    }
    Some((next, orders))
}

/// What the host has not refused time and again, and no more at once than it takes.
fn within_limits(
    orders: Vec<Order>,
    state: &StateSnapshot,
    memory: &mut DecisionMemory,
) -> Vec<Order> {
    let refusals = &mut memory.host_order_refusals;
    let orders = withhold_refused_orders_sparing(orders, state, refusals, |_, _| false).0;
    let orders = defer_governor_followups(orders, state.seat.lines_up_titles).0;
    bound_envoy_orders(orders).0
}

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
    within_limits(std::mem::take(&mut turn.orders), state, memory)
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

    /// A seat whose Craftsmanship and Pottery are under way, and the board that its plan
    /// for the turn leaves.
    fn studying(due: Option<bool>) -> (AdvancedAi, LiveMirror, Game, StateSnapshot, Vec<Order>) {
        let (_, snapshot, mut state) = board();
        state.civic = Some("CIVIC_CRAFTSMANSHIP".to_owned());
        state.civic_progress = 30.0;
        state.civics = vec!["CIVIC_CODE_OF_LAWS".to_owned()];
        state.research = Some("TECH_POTTERY".to_owned());
        state.civic_due = due;
        let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        let (mut ai, mut memory) = (agent(), DecisionMemory::default());
        let (rows, planned) = order_rows(&mut mirror, &mut ai, &snapshot, &state, ARM, &mut memory);
        (ai, mirror, planned, state, rows)
    }

    fn comes_next(due: Option<bool>, also: &[&'static str]) -> Option<(Next, Vec<Order>)> {
        let (ai, mut mirror, planned, state, mut rows) = studying(due);
        // This board's first government and its card are another matter.
        rows.retain(|row| !["government", "policy_deck"].contains(&row.kind));
        rows.extend(also.iter().map(|kind| Order {
            kind,
            subject: None,
            verb: None,
            pos: None,
        }));
        let memory = &mut DecisionMemory::default();
        next(&ai, &mut mirror, planned, &state, memory, &rows)
    }

    #[test]
    fn what_a_finished_civic_brings_goes_out_under_its_own_names() {
        let (next, orders) = comes_next(Some(true), &[]).expect("Craftsmanship is due");
        assert!(next.civic);
        assert_eq!(next.under_way, "CIVIC_CRAFTSMANSHIP");
        let kinds: Vec<_> = orders.iter().map(|row| row.kind).collect();
        assert!(kinds.contains(&"then_civic"), "{kinds:?}");
        assert!(!kinds.contains(&"then_research"), "{kinds:?}");
        assert!(kinds.iter().all(|kind| kind.starts_with("then_")));
        // The session notes them as what they are.
        for (noted, sent) in next.orders.iter().zip(&orders) {
            assert_eq!(format!("then_{}", noted.kind), sent.kind);
            assert_eq!((noted.subject, &noted.verb), (sent.subject, &sent.verb));
        }
        assert_eq!(next.orders.len(), orders.len());
        let craft = Some("CIVIC_CRAFTSMANSHIP");
        assert!(orders.iter().all(|row| row.verb.as_deref() != craft));
    }

    #[test]
    fn a_eureka_that_may_come_has_the_next_technology_ready() {
        let (next, orders) = comes_next(Some(false), &[]).expect("Pottery is under study");
        assert!(!next.civic);
        assert_eq!(next.under_way, "TECH_POTTERY");
        let kinds: Vec<_> = orders.iter().map(|row| row.kind).collect();
        assert_eq!(kinds, ["then_research"]);
        assert_ne!(orders[0].verb.as_deref(), Some("TECH_POTTERY"));
    }

    #[test]
    fn nothing_comes_next_where_the_plan_has_chosen_or_the_turn_is_early() {
        assert!(comes_next(None, &[]).is_none());
        for kind in ["civic", "government", "policy_deck"] {
            assert!(comes_next(Some(true), &[kind]).is_none(), "{kind}");
        }
        assert!(comes_next(Some(false), &["research"]).is_none());
        let (_, orders) = comes_next(Some(true), &["governor_assign"]).unwrap();
        assert!(!(orders.iter()).any(|row| row.kind.starts_with("then_governor")));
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
