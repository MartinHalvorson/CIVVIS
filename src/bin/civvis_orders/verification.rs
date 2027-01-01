//! Orders on their way: what left for the host on one turn, and what the next turn says
//! became of it.
//!
//! The mod counts the calls that returned true, and that was 95 to 98 percent while a
//! Settler was asked for on 83 turns and never built. So each order is judged by the
//! boards on both sides of it ([`Readback`]). The verdicts leave as rows on the next
//! reply: `order_verified`, `order_failed` and one `turn_verified`. The mod writes them
//! to `events.jsonl`, because two writers would mix their lines, and `civ6_ladder` counts
//! them there.

use std::collections::{BTreeMap, BTreeSet};

use civvis::mirror::{Snapshot, StateSnapshot};
use serde_json::Value;

use super::*;

/// One order as it left for the host: exactly the shape the brain forwards.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct IssuedOrder {
    pub(super) kind: String,
    pub(super) subject: Option<i64>,
    pub(super) verb: Option<String>,
    pub(super) pos: Option<(i32, i32)>,
}

impl IssuedOrder {
    #[cfg(any(target_arch = "wasm32", test))]
    pub(super) fn of(row: &Order) -> Self {
        IssuedOrder {
            kind: row.kind.to_owned(),
            subject: row.subject,
            verb: row.verb.clone(),
            pos: row.pos,
        }
    }

    /// Read the orders out of a `decide` reply, verdict rows excluded.
    pub(super) fn from_reply(reply: &str) -> Vec<IssuedOrder> {
        let reply: Value = serde_json::from_str(reply).unwrap_or_default();
        let rows = reply["orders"].as_array();
        rows.into_iter()
            .flatten()
            .filter_map(Self::from_row)
            .collect()
    }

    /// `None` for a row that carries a verdict.
    pub(super) fn from_row(row: &Value) -> Option<IssuedOrder> {
        let text = |key: &str| row[key].as_str().map(str::to_string);
        let kind = text("kind").filter(|kind| !VERDICT_ROW_KINDS.contains(&kind.as_str()))?;
        let at = row["x"].as_i64().zip(row["y"].as_i64());
        Some(IssuedOrder {
            kind,
            subject: row["subject"].as_i64(),
            verb: text("verb"),
            pos: at.map(|(x, y)| (x as i32, y as i32)),
        })
    }

    pub(super) fn label(&self) -> String {
        match &self.verb {
            Some(verb) => format!("{}:{}", self.kind, verb),
            None => self.kind.clone(),
        }
    }
}

/// What the next frame said about one order.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Verdict {
    Verified,
    Failed(String),
    Unverifiable,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct OrderCheck {
    pub(super) order: IssuedOrder,
    pub(super) verdict: Verdict,
}

/// Orders sent on one frame, held until a later turn's frame answers them.
#[derive(Clone)]
pub(super) struct PendingOrders {
    pub(super) turn: u32,
    /// The frame whose board these orders were decided on: 0 for the opening board, more
    /// for a second plan after the host had carried out a part of the first.
    pub(super) frame: u32,
    pub(super) orders: Vec<IssuedOrder>,
    pub(super) before: StateSnapshot,
}

/// A replan can reopen a strike or rebase the host dropped from the queue.
/// Keep that first order out of receipt matching and refusal memory,
/// but include it once in the turn's issued and unverifiable counts.
/// In a Single Player save a Submarine's discarded shot and its retry
/// were both sent on turn 183. Only the retry could have fired.
#[derive(Clone, Default)]
pub(super) struct DiscardedOrders(BTreeMap<u32, Vec<IssuedOrder>>);

impl DiscardedOrders {
    pub(super) fn record(&mut self, previous: &mut PendingOrders, index: usize) {
        let order = previous.orders.remove(index);
        self.0.entry(previous.turn).or_default().push(order);
    }

    pub(super) fn append_untried(&mut self, turn: u32, checks: &mut Vec<OrderCheck>) {
        if let Some(orders) = self.0.remove(&turn) {
            checks.extend(orders.into_iter().map(|order| OrderCheck {
                order,
                verdict: Verdict::Unverifiable,
            }));
        }
    }
}

/// Row kinds that carry verdicts back to the mod. They are not orders: the mod
/// emits each one as a ledger event and keeps them out of `orders_seen`.
pub(super) const VERDICT_ROW_KINDS: &[&str] = &["order_verified", "order_failed", "turn_verified"];

/// All that can answer a turn's orders.
#[derive(Clone, Copy)]
pub(super) struct HostAnswer<'a> {
    /// The first board of the next turn.
    pub(super) after: &'a StateSnapshot,
    pub(super) tiles: &'a Snapshot,
    pub(super) evidence: &'a [Value],
    /// Every board the log holds of the turn.
    pub(super) states: &'a [StateSnapshot],
    pub(super) arrivals: &'a host_move_postconditions::ArrivalLog,
}

/// Judge the orders of one turn, a list for each of its frames. `frames` holds all that
/// we sent on that turn: a later order can explain why an earlier one left no trace.
pub(super) fn judge_turn(frames: &[PendingOrders], answer: &HostAnswer) -> Vec<Vec<OrderCheck>> {
    let sent = || frames.iter().flat_map(|frame| &frame.orders);
    let orders: Vec<IssuedOrder> = sent().cloned().collect();
    // A formation shows its tier and not the order that made it, so these are matched
    // across the whole turn first.
    let mut attempts = native_formation_receipts::TurnAttempts::default();
    for frame in frames {
        attempts.record(frame.frame, &frame.orders, Some(&frame.before));
    }
    let turn = frames.first().map_or(0, |frame| frame.turn);
    let formed = attempts.resolve(turn, answer.after, answer.states, answer.evidence);

    let judge = |frame| {
        let later = LaterFrames::of(frame, frames, answer);
        judge_frame(frame, &later, &orders, frames, &formed, answer)
    };
    frames.iter().map(judge).collect()
}

fn judge_frame(
    frame: &PendingOrders,
    later: &LaterFrames,
    same_turn_orders: &[IssuedOrder],
    frames: &[PendingOrders],
    formed: &native_formation_receipts::Resolved,
    answer: &HostAnswer,
) -> Vec<OrderCheck> {
    let verdict = |order: &IssuedOrder| {
        let readback = Readback {
            order,
            turn: frame.turn,
            before: &frame.before,
            after: answer.after,
            tiles: answer.tiles,
            evidence: answer.evidence,
            later: later.about(order, frame, same_turn_orders, frames, answer),
        };
        readback.verdict()
    };
    let judge = |order: &IssuedOrder| OrderCheck {
        verdict: formed
            .verdict(frame.frame, order)
            .unwrap_or_else(|| verdict(order)),
        order: order.clone(),
    };
    let mut checks: Vec<_> = frame.orders.iter().map(judge).collect();
    answer
        .arrivals
        .credit_raids(frame, same_turn_orders, &mut checks);
    answer
        .arrivals
        .credit_walks(frame, answer.states, &mut checks);
    checks
}

/// What the later frames of a turn did to the orders of an earlier one.
#[derive(Default)]
pub(super) struct LaterFrames {
    /// Units that one of those boards shows fortified.
    pub(super) fortified: BTreeSet<i64>,
    /// Units that we moved. A FORTIFY before that is our own change of mind and not a
    /// failure of the bridge, so it has a name of its own, `superseded_by_move`.
    ///
    /// Of the units still called `not_fortified` (42 live runs, September 2026), we moved
    /// 65 percent on the next turn, 29 percent were fortified one board later, and the
    /// host refused 1 percent. So nearly all of them are not refusals either.
    pub(super) moved: BTreeSet<i64>,
    /// We sent another policy deck, and it is in force.
    pub(super) policy_deck: bool,
}

impl LaterFrames {
    pub(super) fn of(frame: &PendingOrders, all: &[PendingOrders], answer: &HostAnswer) -> Self {
        let resent = || {
            let later = all.iter().filter(|other| other.frame > frame.frame);
            later.flat_map(|other| &other.orders)
        };
        LaterFrames {
            fortified: later_fortified_units(answer.states, frame.turn, frame.frame),
            moved: resent()
                .filter(|order| order.verb.as_deref() == Some("MOVE_TO"))
                .filter_map(|order| order.subject)
                .collect(),
            policy_deck: resent().any(|order| policy_deck_cards_present(order, answer.after)),
        }
    }

    fn about<'a>(
        &self,
        order: &IssuedOrder,
        frame: &PendingOrders,
        same_turn_orders: &'a [IssuedOrder],
        frames: &'a [PendingOrders],
        answer: &HostAnswer<'a>,
    ) -> Later<'a> {
        let states = answer.states;
        let recruits = matches!(
            order.kind.as_str(),
            "gp_recruit" | "gp_patronize" | "gp_patronize_faith"
        );
        let class = order.verb.as_deref().unwrap_or("");
        let person_seen = |state: &StateSnapshot| {
            state.turn == frame.turn
                && state.frame > frame.frame
                && great_person_arrived(class, &frame.before, state)
        };
        let of_ours = |units: &BTreeSet<i64>| order.subject.is_some_and(|id| units.contains(&id));
        Later {
            states,
            same_turn_orders,
            frames,
            great_person: recruits && states.iter().any(person_seen),
            fortified: of_ours(&self.fortified),
            moved: of_ours(&self.moved),
            move_reached: host_move_postconditions::observed_endpoint(frame, order, states)
                || answer.arrivals.reached(frame, order, same_turn_orders),
            move_progressed: answer.arrivals.progressed(
                frame,
                order,
                answer.after,
                same_turn_orders,
            ),
            policy_deck: self.policy_deck,
        }
    }
}

/// Whether `state` holds every card of a policy order. It can hold more: a civic that
/// completes at the end of the turn opens a slot.
fn policy_deck_cards_present(order: &IssuedOrder, state: &StateSnapshot) -> bool {
    let deck = order.verb.as_deref().unwrap_or("");
    let mut cards = deck.split(',').filter(|card| !card.is_empty()).peekable();
    order.kind == "policy_deck"
        && cards.peek().is_some()
        && cards.all(|card| state.policies.iter().any(|have| have == card))
}

/// The rows that carry one turn's verdicts to the mod: one per checked order
/// and one `turn_verified` tally. `x` carries the verified turn because the
/// order row has no spare column; the mod reads it back as `turn`.
pub(super) fn verdict_rows(turn: u32, checks: &[OrderCheck]) -> Vec<Order> {
    let mut rows = Vec::with_capacity(checks.len() + 1);
    let (mut verified, mut failed) = (0, 0);
    for OrderCheck { order, verdict } in checks {
        let (kind, verb) = match verdict {
            Verdict::Verified => {
                verified += 1;
                ("order_verified", order.label())
            }
            Verdict::Failed(why) => {
                failed += 1;
                ("order_failed", format!("{} {why}", order.label()))
            }
            Verdict::Unverifiable => continue,
        };
        rows.push(Order {
            kind,
            subject: order.subject,
            verb: Some(verb),
            pos: Some((turn as i32, -1)),
        });
    }
    let (issued, unverifiable) = (checks.len(), checks.len() - verified - failed);
    rows.push(Order {
        kind: "turn_verified",
        subject: Some(i64::from(turn)),
        verb: Some(format!(
            "issued={issued} verified={verified} failed={failed} unverifiable={unverifiable}"
        )),
        pos: None,
    });
    rows
}

/// Append rows to a reply's `orders` array without disturbing the rest.
pub(super) fn append_rows_to_reply(reply: &str, rows: &[Order]) -> String {
    let parsed = serde_json::from_str::<Value>(reply);
    let Some(mut value) = parsed.ok().filter(|_| !rows.is_empty()) else {
        return reply.to_string();
    };
    let Some(orders) = value.get_mut("orders").and_then(Value::as_array_mut) else {
        return reply.to_string();
    };
    let rows = rows.iter().map(|row| serde_json::from_str(&row.to_json()));
    orders.extend(rows.filter_map(Result::ok));
    value.to_string()
}

/// The verdicts on one frame's orders, with the later frames as told.
#[cfg(test)]
pub(super) fn judge_alone(
    frame: &PendingOrders,
    after: &StateSnapshot,
    tiles: &Snapshot,
    evidence: &[Value],
    same_turn_orders: &[IssuedOrder],
    states: &[StateSnapshot],
    later: LaterFrames,
) -> Vec<OrderCheck> {
    let answer = HostAnswer {
        after,
        tiles,
        evidence,
        states,
        arrivals: &Default::default(),
    };
    // No formation is resolved here, so an order for one is `Unverifiable`, as when the
    // log holds no attempt.
    judge_frame(
        frame,
        &later,
        same_turn_orders,
        std::slice::from_ref(frame),
        &Default::default(),
        &answer,
    )
}

/// The verdict rows for every pending frame the new frame answers, and the
/// pending list trimmed to what is still waiting.
#[cfg(test)]
pub(super) fn settle_pending_orders(
    pending: &mut Vec<PendingOrders>,
    events: &Path,
    after: &StateSnapshot,
    tiles: &Snapshot,
    refusals: &mut HostOrderRefusals,
) -> Vec<Order> {
    settle_pending_orders_with_moves(
        pending,
        events,
        after,
        tiles,
        refusals,
        &mut DiscardedOrders::default(),
    )
    .0
}

pub(super) fn settle_pending_orders_with_moves(
    pending: &mut Vec<PendingOrders>,
    events: &Path,
    after: &StateSnapshot,
    tiles: &Snapshot,
    refusals: &mut HostOrderRefusals,
    discarded: &mut DiscardedOrders,
) -> (Vec<Order>, host_move_refusal::Readbacks) {
    let mut rows = Vec::new();
    let mut moves = host_move_refusal::Readbacks::new();
    let (answered, waiting): (Vec<_>, Vec<_>) = std::mem::take(pending)
        .into_iter()
        .partition(|sent| sent.turn < after.turn);
    *pending = waiting;
    if answered.is_empty() {
        return (rows, moves);
    }

    let mut orders = answered.iter().flat_map(|frame| &frame.orders);
    let repairs =
        |order: &IssuedOrder| order.kind == "unit" && order.verb.as_deref() == Some("REPAIR");
    let spreader_escape = answered.iter().any(|frame| {
        frame.frame > 0
            && frame.before.seat.computer
            && frame
                .before
                .units
                .iter()
                .any(|unit| matches!(unit.kind.as_str(), "UNIT_MISSIONARY" | "UNIT_APOSTLE"))
    });
    let needs = ReceiptNeeds {
        repairs: orders.clone().any(repairs),
        improvements: orders.clone().any(|order| {
            order.kind == "unit"
                && order.pos.is_some()
                && order
                    .verb
                    .as_deref()
                    .is_some_and(|v| v.starts_with("IMPROVE:"))
        }),
        pillages: orders
            .clone()
            .any(|order| order.kind == "unit" && order.verb.as_deref() == Some("PILLAGE")),
        levies: orders.any(|order| order.kind == "levy"),
        detours: native_settler_detour::needs_quotes(&answered, after),
        capped_walks: answered.iter().any(|frame| {
            frame.before.seat.computer
                && frame
                    .orders
                    .iter()
                    .any(|order| order.kind == "unit" && order.verb.as_deref() == Some("MOVE_TO"))
        }),
        spreader_escape,
    };
    let turns: Vec<u32> = answered.iter().flat_map(|p| [p.turn, p.turn + 1]).collect();
    let (evidence, states, arrivals) = ledger_evidence_and_states(events, &turns, needs);
    refusals.settler_detour.observe(&answered, after, &evidence);
    let answer = HostAnswer {
        after,
        tiles,
        evidence: &evidence,
        states: &states,
        arrivals: &arrivals,
    };
    let mut by_turn: BTreeMap<u32, Vec<PendingOrders>> = BTreeMap::new();
    for frame in answered {
        by_turn.entry(frame.turn).or_default().push(frame);
    }
    for (turn, frames) in by_turn {
        let mut checks = Vec::new();
        for (frame, judged) in frames.iter().zip(judge_turn(&frames, &answer)) {
            friendship_refusals::observe_opinions(&frame.before, &judged, refusals);
            host_move_refusal::collect(&mut moves, turn, frame.frame, &judged);
            checks.extend(judged);
        }
        // The refusals are learned here, where an order still has its own verdict: a row
        // carries the turn in place of the order's tile.
        native_formation_receipts::observe_refusals(refusals, &checks, turn);
        discarded.append_untried(turn, &mut checks);
        rows.extend(verdict_rows(turn, &checks));
    }
    (rows, moves)
}
