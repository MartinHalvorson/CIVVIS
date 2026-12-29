//! Time one seat's planning call, then count the orders of each kind
//! actually present in the host's action log for the same cycle.
use civvis::action_space::kind_name;
use civvis::ai::Ai;
use civvis::game::{Action, Game};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::time::Instant;

type Orders = BTreeMap<&'static str, usize>;

pub(super) struct Watch {
    pub inner: Box<dyn Ai + Send>,
    pub readings: Sender<Reading>,
}

pub(super) struct Reading {
    turn: u32,
    elapsed_us: u128,
    planned: Orders,
}

fn count<'a>(actions: impl Iterator<Item = &'a (usize, Action)>, pid: usize) -> Orders {
    let mut by_kind = Orders::new();
    for (who, order) in actions {
        if *who == pid && !matches!(order, Action::EndTurn) {
            *by_kind.entry(kind_name(order)).or_default() += 1;
        }
    }
    by_kind
}

impl Reading {
    pub(super) fn finish(self, g: &Game, start: usize, pid: usize) -> Value {
        let committed = count(g.log.since(start), pid);
        json!({
            "turn":self.turn,"elapsed_us":self.elapsed_us,
            "orders":self.planned.values().sum::<usize>(), "committed":committed.values().sum::<usize>(),
            "planned_by_kind":self.planned,"committed_by_kind":committed,
        })
    }
}

impl Ai for Watch {
    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }
    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        let turn = g.turn;
        let at = g.log.len();
        let start = Instant::now();
        self.inner.take_turn(g, pid);
        let elapsed_us = start.elapsed().as_micros();
        let planned = count(g.log.since(at).take_while(|(p, _)| *p == pid), pid);
        let _ = self.readings.send(Reading {
            turn,
            elapsed_us,
            planned,
        });
    }
}
