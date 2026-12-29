//! Measure the focal planning call and its receipts. On turns with an
//! order limit also report each major's prefix before host resolution.
use civvis::action_space::kind_name;
use civvis::ai::Ai;
use civvis::game::{Action, ActionFamilies, Game};
use civvis::simultaneous::{OrderOutcome, OrderReceipt};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::mpsc::Sender;
use std::time::Instant;

type Orders = BTreeMap<&'static str, usize>;

pub(super) struct Watch {
    pub inner: Box<dyn Ai + Send>,
    pub readings: Sender<Reading>,
}

pub(super) struct Reading {
    pub seat: usize,
    turn: u32,
    elapsed_us: u128,
    planned: Vec<Action>,
    peace: Vec<Value>,
}

impl Reading {
    pub(super) fn submission(&self, limit: NonZeroUsize) -> Value {
        let planned = self.planned.len();
        json!({
            "turn":self.turn,"seat":self.seat,
            "planned":planned, "submitted":planned.min(limit.get()),
        })
    }

    pub(super) fn finish(
        self,
        receipts: &[OrderReceipt],
        cap: Option<NonZeroUsize>,
    ) -> Result<Value, String> {
        let mut planned = Orders::new();
        for order in &self.planned {
            *planned.entry(kind_name(order)).or_default() += 1;
        }
        let submitted = self
            .planned
            .len()
            .min(cap.map_or(usize::MAX, NonZeroUsize::get));
        let mut committed = Orders::new();
        let mut dropped = 0;
        let mut skipped = 0;
        let mut rebound = 0;
        let mut changes = Vec::new();
        let mut count = 0;
        for r in receipts.iter().filter(|r| r.seat == self.seat) {
            if r.turn != self.turn
                || r.index != count
                || self.planned.get(count) != Some(&r.planned)
                || (r.outcome == OrderOutcome::Committed && r.bound.is_none())
                || (r.outcome == OrderOutcome::Skipped && r.bound.is_some())
            {
                return Err(format!(
                    "inconsistent receipt at turn {} seat {} order {count}",
                    self.turn, self.seat
                ));
            }
            count += 1;
            let changed = r.bound.as_ref().is_some_and(|a| a != &r.planned);
            rebound += usize::from(changed);
            let outcome = match r.outcome {
                OrderOutcome::Committed => {
                    *committed.entry(kind_name(&r.planned)).or_default() += 1;
                    "committed"
                }
                OrderOutcome::Dropped => {
                    dropped += 1;
                    "dropped"
                }
                OrderOutcome::Skipped => {
                    skipped += 1;
                    "skipped"
                }
            };
            if changed || r.outcome != OrderOutcome::Committed {
                changes.push(
                    json!({"index":r.index,"planned":r.planned,"bound":r.bound,"outcome":outcome}),
                );
            }
        }
        if count != submitted {
            return Err(format!(
                "expected {submitted} receipts, got {count} at turn {} seat {}",
                self.turn, self.seat
            ));
        }
        Ok(json!({
            "turn":self.turn,"elapsed_us":self.elapsed_us,
            "orders":self.planned.len(),"submitted":submitted,
            "committed":committed.values().sum::<usize>(),"dropped":dropped,"skipped":skipped,
            "rebound":rebound,"changes":changes,"peace":self.peace,
            "planned_by_kind":planned,"committed_by_kind":committed,
        }))
    }
}

// This menu belongs to the focal player before any action. Neither the
// date the host will lift a restriction nor a private rival response is
// available on that player's board. The proposals below are options only.
pub(super) fn peace_menu(g: &Game, seat: usize) -> Vec<Value> {
    if !g.at_war_with_a_major(seat) {
        return Vec::new();
    }
    let actions = g.legal_actions_within(seat, ActionFamilies::DIPLOMACY | ActionFamilies::DEALS);
    g.players
        .iter()
        .filter(|p| {
            p.id != seat
                && p.alive
                && p.is_major()
                && g.has_met(seat, p.id)
                && g.is_at_war(seat, p.id)
        })
        .map(|p| {
            let other = p.id;
            let can_reply = g.pending_deals.iter().any(|d| {
                d.from == other
                    && d.to == seat
                    && d.peace
                    && actions.contains(&Action::AcceptDeal { deal: d.id })
            });
            json!({
                "rival":other,
                "offer":actions.contains(&Action::offer_peace(other)),
                "pending":g.peace_offer_waits(seat,other),
                "accept":can_reply,
            })
        })
        .collect()
}

impl Ai for Watch {
    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        let turn = g.turn;
        let at = g.log.len();
        let peace = peace_menu(g, pid);
        let start = Instant::now();
        self.inner.take_turn(g, pid);
        let elapsed_us = start.elapsed().as_micros();
        let planned = g
            .log
            .since(at)
            .take_while(|(p, _)| *p == pid)
            .filter(|(_, a)| !matches!(a, Action::EndTurn))
            .map(|(_, a)| a.clone())
            .collect();
        let _ = self.readings.send(Reading {
            turn,
            seat: pid,
            elapsed_us,
            planned,
            peace,
        });
    }
}
