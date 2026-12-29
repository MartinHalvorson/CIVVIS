//! The focal player can report a reason for an extra decision. Match
//! orders to host receipts after resolution. The channel is one-way.
use civvis::game::{Action, Game};
use civvis::simultaneous::{OrderOutcome, OrderReceipt};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};

/// Postgame comparison with a regular Competitive turn in Multiplayer
/// Helper 1.8.0. Model each surviving major as a human. The controller
/// and the input limit must never use these table-wide counts.
pub(super) fn clock_seconds(g: &Game) -> u64 {
    let mut count = 0;
    let mut cities = 0;
    let mut units = 0;
    let mut war = false;
    for p in g.players.iter().filter(|p| p.is_major() && p.alive) {
        count += 1;
        cities += g.player_city_ids(p.id).len();
        units += g.player_unit_ids(p.id).len();
        war |= g.at_war_with_a_major(p.id);
    }
    regular_turn(g.turn, count, cities, units, war)
}

fn regular_turn(turn: u32, count: usize, cities: usize, units: usize, war: bool) -> u64 {
    let time = match turn {
        ..=5 => 30,
        6..=10 => 35,
        11..=20 => 45,
        21..=30 => 65,
        31..=50 => 70,
        51..=75 => 75,
        76..=100 => 80,
        _ => 85,
    };
    // Each average is rounded down independently before the war factor.
    let seconds = time + 4 * (cities / count.max(1)) + units / count.max(1);
    if war {
        (seconds as f64 * 1.15).floor() as u64
    } else {
        seconds as u64
    }
}

/// Record what took effect at the next opening. Offers or even an
/// accepted order cannot tell us how long a flank stayed friendly.
#[derive(Default)]
pub(super) struct Openings {
    terms: BTreeMap<usize, Pact>,
    age: Option<(usize, usize)>,
    pub pacts: Vec<Value>,
    pub ages: Vec<Value>,
}

#[derive(Default, PartialEq)]
struct Pact {
    friendship: Option<u32>,
    alliance: Option<u32>,
    peace: Option<u32>,
}

impl Openings {
    pub fn read(&mut self, g: &Game, pid: usize) {
        let p = &g.players[pid];
        if !p.alive {
            return;
        }
        if matches!(g.world_era, 1 | 2) && self.age != Some((g.world_era, p.dedication_choices)) {
            self.age = Some((g.world_era, p.dedication_choices));
            self.ages.push(json!({
                "turn":g.turn,"world_era":g.world_era,"age":p.age,
                "dedications":p.dedications,"remaining":p.dedication_choices
            }));
        }
        for other in g.players.iter().filter(|q| q.is_major() && q.id != pid) {
            let rival = other.id;
            let now = if other.alive {
                Pact {
                    friendship: p.friends_until.get(&rival).copied().filter(|t| *t > g.turn),
                    alliance: g.alliance_with(pid, rival).map(|a| a.ends),
                    peace: g.peace_treaty_until(pid, rival),
                }
            } else {
                Pact::default()
            };
            let prior = self.terms.entry(rival).or_default();
            if now != *prior {
                self.pacts.push(json!({
                    "turn":g.turn,"rival":rival,"alive":other.alive,
                    "friendship_until":now.friendship,"alliance_until":now.alliance,
                    "peace_until":now.peace
                }));
                *prior = now;
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct Notes(Sender<Choice>);
pub(super) struct Review(Receiver<Choice>);

fn policy(g: &Game, pid: usize) -> Option<&'static str> {
    ["public_works", "serfdom"]
        .into_iter()
        .find(|name| g.has_policy(pid, name))
}

// Replay committed orders only, after the whole game or its requested
// cutoff. Upkeep can finish a Builder before the player's first order
// and a purchase can be followed by a policy change in the same turn.
// A surviving unit's charges at the end of a cycle would miss both.
pub(super) fn builders(mut start: Game, end: &Game, pid: usize) -> Result<Vec<Value>, String> {
    let mut workers = BTreeMap::<u32, (Value, Vec<Value>)>::new();
    for (index, (seat, order)) in end.log.since(start.log.len()).enumerate() {
        let first = start.next_id;
        let before = policy(&start, pid);
        if *seat == pid {
            if let Action::Improve { unit, improvement }
            | Action::ImproveBeside {
                unit, improvement, ..
            } = order
            {
                if let Some((_, work)) = workers.get_mut(unit) {
                    work.push(json!({"turn":start.turn, "job":improvement}));
                }
            }
        }
        start
            .apply(*seat, order)
            .map_err(|error| format!("Builder review failed at order {index}: {error}"))?;
        if start.next_id == first {
            continue;
        }
        for id in start.player_unit_ids(pid) {
            if id < first || start.units[&id].kind != "builder" {
                continue;
            }
            let unit = &start.units[&id];
            let birth = json!({
                "turn":start.turn,"unit":id,"pos":unit.pos,"charges":unit.charges,
                "before":before,"after":policy(&start,pid),
                "action":civvis::action_space::kind_name(order),
            });
            workers.insert(id, (birth, Vec::new()));
        }
    }
    let state = |game: &Game| {
        let mut bytes = Vec::new();
        civvis::protocol::write_save(game, None, &mut bytes).map_err(|e| e.to_string())?;
        Ok::<_, String>(bytes)
    };
    if state(&start)? != state(end)? {
        return Err("Builder review did not reproduce the final board".into());
    }
    Ok(workers
        .into_values()
        .map(|(mut birth, jobs)| {
            birth["jobs"] = Value::Array(jobs);
            birth
        })
        .collect())
}

struct Choice {
    turn: u32,
    index: usize,
    reason: &'static str,
    order: Action,
    error: Option<String>,
}

pub(super) fn channel() -> (Notes, Review) {
    let (tx, rx) = mpsc::channel();
    (Notes(tx), Review(rx))
}

impl Notes {
    pub fn record(
        &self,
        turn: u32,
        index: usize,
        reason: &'static str,
        order: Action,
        result: Result<(), String>,
    ) {
        let _ = self.0.send(Choice {
            turn,
            index,
            reason,
            order,
            error: result.err(),
        });
    }
}

impl Review {
    pub fn cycle(
        &self,
        receipts: &[OrderReceipt],
        pid: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Value>, String> {
        let mut choices = self.0.try_iter().peekable();
        if choices.peek().is_none() {
            return Ok(Vec::new());
        }
        let actions = receipts
            .iter()
            .filter(|r| r.seat == pid)
            .collect::<Vec<_>>();
        let mut previous = None;
        let mut events = Vec::new();
        for choice in choices {
            let planned = choice.error.is_none();
            let index = planned.then_some(choice.index);
            let submitted = planned && limit.is_none_or(|n| choice.index < n);
            let receipt = if submitted {
                let matched = actions
                    .get(choice.index)
                    .filter(|r| {
                        r.index == choice.index
                            && r.turn == choice.turn
                            && r.planned == choice.order
                            && previous.is_none_or(|i| i < choice.index)
                    })
                    .ok_or_else(|| {
                        format!(
                            "missing receipt for {} on turn {} order {}",
                            choice.reason, choice.turn, choice.index
                        )
                    })?;
                previous = Some(choice.index);
                Some(*matched)
            } else {
                None
            };
            let outcome = receipt.map(|r| match r.outcome {
                OrderOutcome::Committed => "committed",
                OrderOutcome::Dropped => "dropped",
                OrderOutcome::Skipped => "skipped",
            });
            let committed = receipt.map(|r| matches!(r.outcome, OrderOutcome::Committed));
            let bound = receipt.and_then(|r| r.bound.as_ref());
            events.push(json!({
                "turn": choice.turn, "index": index, "reason": choice.reason,
                "order": choice.order, "planned": planned, "submitted": submitted,
                "outcome": outcome, "bound": bound, "committed": committed, "error": choice.error
            }));
        }
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_clock_estimate_uses_surviving_majors_and_regular_turn_boundaries() {
        for (first, last, base) in [
            (1, 5, 30),
            (6, 10, 35),
            (11, 20, 45),
            (21, 30, 65),
            (31, 50, 70),
            (51, 75, 75),
            (76, 100, 80),
            (101, 250, 85),
        ] {
            for turn in [first, last] {
                assert_eq!(regular_turn(turn, 9, 80, 107, false), base + 43);
            }
        }
        let mut g = Game::new_full(3, 42, 28, 713035, 250, 1, false);
        g.turn = 31;
        g.players[2].alive = false;
        let total = g.player_unit_ids(0).len() + g.player_unit_ids(1).len();
        let ordinary = 70 + (total / 2) as u64;
        assert_eq!(clock_seconds(&g), ordinary);
        g.at_war.insert((0, 1));
        assert_eq!(clock_seconds(&g), (ordinary as f64 * 1.15).floor() as u64);
    }

    #[test]
    fn record_real_extensions_expiry_and_the_last_heroic_choice() {
        let mut g = Game::new_full(3, 42, 28, 713035, 250, 0, false);
        let mut rows = Openings::default();
        rows.read(&g, 0);
        assert!(rows.pacts.is_empty() && rows.ages.is_empty());
        g.turn = 62;
        g.world_era = 2;
        g.players[0].age = "heroic".into();
        g.players[0].dedication_choices = 3;
        g.players[0].friends_until.insert(1, 70);
        rows.read(&g, 0);
        g.turn += 1;
        rows.read(&g, 0);
        assert_eq!(rows.pacts.len(), 1);
        assert_eq!(rows.pacts[0]["friendship_until"], 70);
        assert_eq!(rows.ages.len(), 1);
        g.turn = 65;
        g.players[0].friends_until.insert(1, 80);
        g.players[0].dedications.extend([
            "monumentality".to_owned(),
            "free_inquiry".to_owned(),
            "pen_brush_and_voice".to_owned(),
        ]);
        g.players[0].dedication_choices = 0;
        rows.read(&g, 0);
        g.turn = 80;
        rows.read(&g, 0);
        assert_eq!(rows.pacts.len(), 3);
        assert_eq!(rows.pacts[1]["friendship_until"], 80);
        assert!(rows.pacts[2]["friendship_until"].is_null());
        assert_eq!(rows.ages.len(), 2);
        assert_eq!(rows.ages[1]["remaining"], 0);
        assert_eq!(rows.ages[1]["dedications"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn one_receipt_per_order_even_after_a_change_of_unit_id() {
        let (notes, review) = channel();
        let a = Action::FoundCity { unit: 7 };
        notes.record(8, 0, "one", a.clone(), Ok(()));
        notes.record(8, 1, "two", a.clone(), Ok(()));
        notes.record(8, 2, "three", a.clone(), Ok(()));
        notes.record(8, 2, "refused", a.clone(), Err("not available".into()));
        let r = OrderReceipt {
            turn: 8,
            seat: 0,
            index: 0,
            planned: a.clone(),
            bound: Some(Action::FoundCity { unit: 42 }),
            outcome: OrderOutcome::Committed,
        };
        let receipts = [
            r.clone(),
            OrderReceipt {
                index: 1,
                outcome: OrderOutcome::Dropped,
                bound: None,
                ..r
            },
        ];
        let rows = review.cycle(&receipts, 0, Some(2)).unwrap();
        assert_eq!(rows[0]["committed"], true);
        assert_eq!(rows[0]["bound"]["unit"], 42);
        assert_eq!(rows[1]["committed"], false);
        assert_eq!(rows[2]["submitted"], false);
        assert!(rows[2]["committed"].is_null());
        assert_eq!(rows[3]["planned"], false);
        assert!(review.cycle(&receipts, 0, None).unwrap().is_empty());
        notes.record(8, 0, "duplicate", a.clone(), Ok(()));
        notes.record(8, 0, "duplicate", a, Ok(()));
        assert!(review.cycle(&receipts, 0, None).is_err());
    }
}
