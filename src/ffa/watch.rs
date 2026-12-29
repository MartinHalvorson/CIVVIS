//! Optional wall time around one seat's planning call. Excludes world
//! preparation and the subsequent simultaneous resolution.
use civvis::ai::Ai;
use civvis::game::{Action, Game};
use serde_json::{json, Value};
use std::sync::mpsc::Sender;
use std::time::Instant;

pub(super) struct Watch {
    pub inner: Box<dyn Ai + Send>,
    pub readings: Sender<Value>,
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
        let us = start.elapsed().as_micros();
        let orders = g
            .log
            .since(at)
            .take_while(|(p, _)| *p == pid)
            .filter(|(_, order)| !matches!(order, Action::EndTurn))
            .count();
        let _ = self
            .readings
            .send(json!({"turn":turn,"elapsed_us":us,"orders":orders}));
    }
}
