//! `--audit-orders`: judge the orders of a recorded run again.
//!
//! It takes the rows that the brain wrote to `orders.sqlite`, one JSON object on a line
//! (`turn`, `kind`, `subject`, `verb`, `x`, `y`, and `frame` if there is one), and the
//! run's own `events.jsonl`. The one line it prints compares our verdicts with the mod's
//! `orders_reported` for the same turns, also for a run from before the checks existed.
//! It reads same-turn tile deltas for raids, but does not reconstruct the full map.
//! Failures that may need that map are counted apart as `plot_bound`.

use std::collections::{BTreeMap, BTreeSet};

use civvis::mirror::{Seat, Snapshot, StateSnapshot};
use serde_json::Value;

use super::*;

pub(super) fn audit_orders(events: &Path, orders: &Path) {
    let sent = orders_by_frame(&std::fs::read_to_string(orders).unwrap_or_default());
    let turns: BTreeSet<u32> = sent.keys().map(|(turn, _)| *turn).collect();
    let log = RunLog::read(&std::fs::read_to_string(events).unwrap_or_default(), &turns);
    let mut tally = Tally::default();
    for turn in turns {
        let frames = sent.range((turn, 0)..=(turn, u32::MAX));
        let (Some(opening), Some(after)) = (log.opening(turn), log.opening(turn + 1)) else {
            tally.unframed += frames.map(|(_, orders)| orders.len()).sum::<usize>();
            continue;
        };
        let frames: Vec<PendingOrders> = frames
            .map(|((_, frame), orders)| PendingOrders {
                turn,
                frame: *frame,
                orders: orders.clone(),
                before: log.board(turn, *frame).unwrap_or(opening).clone(),
            })
            .collect();
        let of_these_turns = |event: &&Value| {
            let logged = event["turn"].as_u64();
            logged == Some(u64::from(turn)) || logged == Some(u64::from(turn) + 1)
        };
        let evidence: Vec<Value> = log
            .evidence
            .iter()
            .filter(of_these_turns)
            .cloned()
            .collect();
        let answer = HostAnswer {
            after,
            tiles: &Snapshot::from_chunks(&[]),
            evidence: &evidence,
            states: &log.states,
            arrivals: &log.arrivals,
        };
        let (seen, done) = log.reported.get(&turn).copied().unwrap_or_default();
        tally.reported_seen += seen;
        tally.reported_done += done;
        for check in judge_turn(&frames, &answer).into_iter().flatten() {
            tally.add(check);
        }
    }
    println!("{}", tally.report());
}

fn orders_by_frame(rows: &str) -> BTreeMap<(u32, u32), Vec<IssuedOrder>> {
    let mut sent: BTreeMap<(u32, u32), Vec<IssuedOrder>> = BTreeMap::new();
    for row in rows.lines() {
        let row: Value = serde_json::from_str(row).unwrap_or_default();
        let order = IssuedOrder::from_row(&row).filter(|order| !order.kind.is_empty());
        if let Some((turn, order)) = row["turn"].as_u64().zip(order) {
            let frame = row["frame"].as_u64().unwrap_or(0);
            let orders = sent.entry((turn as u32, frame as u32)).or_default();
            orders.push(order);
        }
    }
    sent
}

/// What a run's log says about the turns of an audit.
#[derive(Default)]
struct RunLog {
    states: Vec<StateSnapshot>,
    /// Where in `states` the first board of each turn and frame is.
    boards: BTreeMap<(u32, u32), usize>,
    /// Where in `states` the first board of each turn is.
    openings: BTreeMap<u32, usize>,
    evidence: Vec<Value>,
    arrivals: host_move_postconditions::ArrivalLog,
    /// The orders that the mod saw on a turn, and those it called done.
    reported: BTreeMap<u32, (i64, i64)>,
}

impl RunLog {
    fn read(raw: &str, turns: &BTreeSet<u32>) -> Self {
        let mut log = RunLog::default();
        let mut seat: Option<Seat> = None;
        let mut unseen = BTreeSet::new();
        for line in raw.lines() {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let kind = event["kind"].as_str().unwrap_or("");
            let turn = event["turn"].as_u64().map(|turn| turn as u32);
            if turn.is_some_and(|turn| turns.contains(&turn)) {
                log.arrivals.note(&event, kind, seat.as_ref());
            }
            // Match the live reader's first_sign. This reader keeps a whole
            // game, so remember the turns instead of scanning it per move.
            if unseen_fights::is_unseen_move(&event)
                && turn.is_some_and(|t| turns.contains(&t) && unseen.insert(t))
            {
                log.evidence.push(event);
                continue;
            }
            match kind {
                "seat" => {
                    log.arrivals.note_seat(&event);
                    seat = serde_json::from_value(event).ok();
                }
                "state" => match serde_json::from_value::<StateSnapshot>(event) {
                    Ok(state) => log.note_state(state, seat.as_ref()),
                    Err(why) => eprintln!("audit: state frame skipped: {why}"),
                },
                "turn" if event["ctx"] == "agent" => {
                    let Some((turn, seen)) = turn.zip(event["orders_seen"].as_i64()) else {
                        continue;
                    };
                    let reported = event
                        .get("orders_reported")
                        .or_else(|| event.get("orders_applied"));
                    let total = log.reported.entry(turn).or_default();
                    total.0 += seen;
                    total.1 += reported.and_then(Value::as_i64).unwrap_or(0);
                }
                _ if EVIDENCE_KINDS.contains(&kind) => log.evidence.push(event),
                _ => {}
            }
        }
        log
    }

    fn note_state(&mut self, mut state: StateSnapshot, seat: Option<&Seat>) {
        if let Some(seat) = seat {
            state.seat = seat.clone();
        }
        let at = self.states.len();
        self.boards.entry((state.turn, state.frame)).or_insert(at);
        self.openings.entry(state.turn).or_insert(at);
        self.states.push(state);
    }

    fn opening(&self, turn: u32) -> Option<&StateSnapshot> {
        Some(&self.states[*self.openings.get(&turn)?])
    }

    fn board(&self, turn: u32, frame: u32) -> Option<&StateSnapshot> {
        Some(&self.states[*self.boards.get(&(turn, frame))?])
    }
}

#[test]
fn the_audit_keeps_one_out_of_view_move_per_requested_turn() {
    let moves = [
        (5, false),
        (6, true),
        (6, false),
        (6, false),
        (7, false),
        (8, true),
    ]
    .iter()
    .enumerate()
    .map(|(unit, (turn, visible))| {
        serde_json::json!({"kind":"host_move", "unit":unit, "turn":turn, "locally_visible":visible})
            .to_string()
    })
    .collect::<Vec<_>>()
    .join("\n");
    let log = RunLog::read(&moves, &BTreeSet::from([6, 7, 8]));
    assert_eq!(log.evidence.len(), 2);
    assert_eq!(log.evidence[0]["unit"], 2);
    assert_eq!(log.evidence[1]["unit"], 4);
}

#[derive(Default)]
struct Tally {
    verified: usize,
    failed: usize,
    unverifiable: usize,
    plot_bound: usize,
    /// Orders of a turn without a board on both sides.
    unframed: usize,
    reported_seen: i64,
    reported_done: i64,
    reasons: BTreeMap<String, usize>,
    /// Verified, failed and unverifiable orders of each kind.
    by_kind: BTreeMap<String, [usize; 3]>,
}

impl Tally {
    fn add(&mut self, check: OrderCheck) {
        let kind = match check.order.kind.as_str() {
            "unit" => {
                let label = check.order.label();
                let verb: Vec<&str> = label.split(':').take(2).collect();
                verb.join(":")
            }
            kind => kind.to_string(),
        };
        let [verified, failed, unverifiable] = self.by_kind.entry(kind).or_default();
        match check.verdict {
            Verdict::Verified => {
                self.verified += 1;
                *verified += 1;
            }
            Verdict::Failed(why)
                if matches!(
                    why.as_str(),
                    "plot_unseen" | "not_pillaged" | "not_repaired"
                ) =>
            {
                self.plot_bound += 1;
            }
            Verdict::Failed(why) => {
                self.failed += 1;
                *failed += 1;
                let reason = why.split('=').next().unwrap_or(&why);
                *self.reasons.entry(reason.to_string()).or_default() += 1;
            }
            Verdict::Unverifiable => {
                self.unverifiable += 1;
                *unverifiable += 1;
            }
        }
    }

    fn report(&self) -> Value {
        let judged = self.verified + self.failed + self.unverifiable;
        serde_json::json!({
            "issued": judged + self.plot_bound + self.unframed,
            "verified": self.verified,
            "failed": self.failed,
            "unverifiable": self.unverifiable,
            "plot_bound": self.plot_bound,
            "unframed": self.unframed,
            "reported_seen": self.reported_seen,
            "reported_ok": self.reported_done,
            "reasons": self.reasons,
            "by_kind": self.by_kind,
        })
    }
}
