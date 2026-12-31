//! The scored competitions a live game has finished, as its log tells it.
//!
//! First place in the World Games gives every Campus 2 Tourism for good, and the
//! Space Station speeds up every space project by 40%. The host's state row shows a
//! competition for one more turn after it ends, and then never again, so a board
//! built later did not know: on turn 179 of civvis-t12-20261215T025820Z Ambiorix
//! drew 24 more Tourism than the model did.
//!
//! The last row has `"success": true` and a negative `turns_left`, with
//! everybody's score. A resumed game goes on in a new run, so the logs of the
//! earlier runs are read too, as in `great_people_used`.

use super::{
    great_people_used::runs_before, line_ranges_containing_rc, HostStepCtx, StateSnapshot,
    EVENTS_READ,
};
use crate::game::HostResult;
use crate::shared_sort::SharedSort;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Those with a prize that lasts.
const LASTING: [&str; 2] = ["EMERGENCY_WORLD_GAMES", "EMERGENCY_SPACE_STATION"];

/// One competition of a kind can stay on the tracker for some rows after its
/// end. The next one is at least a lockout of tens of turns away.
const SAME_COMPETITION: u32 = 10;

#[derive(Clone, Debug, PartialEq)]
struct Finished {
    kind: String,
    turn: u32,
    scores: BTreeMap<usize, f64>,
}

/// The finished competitions a state row shows. Few rows have one, and a row is
/// long, so the text is asked first: with `memmem`, which has a form for Lua.
fn finished(line: &str) -> Vec<Finished> {
    #[derive(Deserialize)]
    struct Score {
        player: i64,
        #[serde(default)]
        score: f64,
    }
    #[derive(Deserialize)]
    struct Emergency {
        #[serde(rename = "type", default)]
        kind: String,
        #[serde(default)]
        turns_left: i64,
        #[serde(default)]
        success: bool,
        #[serde(default)]
        scores: Vec<Score>,
    }
    #[derive(Deserialize)]
    struct State {
        kind: String,
        turn: u32,
        #[serde(default)]
        emergencies: Option<Vec<Emergency>>,
    }
    let says = |what: &str| memchr::memmem::find(line.as_bytes(), what.as_bytes()).is_some();
    let over = says("\"success\": true") || says("\"success\":true");
    if !over || !LASTING.iter().any(|kind| says(kind)) {
        return Vec::new();
    }
    let Ok(state) = serde_json::from_str::<State>(line) else {
        return Vec::new();
    };
    if state.kind != "state" {
        return Vec::new();
    }
    state
        .emergencies
        .into_iter()
        .flatten()
        .filter(|emergency| emergency.success && emergency.turns_left < 0)
        .filter(|emergency| LASTING.contains(&emergency.kind.as_str()))
        .map(|emergency| Finished {
            kind: emergency.kind,
            turn: state.turn,
            scores: emergency
                .scores
                .into_iter()
                .filter_map(|score| Some((usize::try_from(score.player).ok()?, score.score)))
                .collect(),
        })
        .collect()
}

/// The finished competitions of a game, read row by row.
#[derive(Clone, Debug, Default)]
pub struct CompetitionResults {
    finished: Vec<Finished>,
}

/// What a prefix of the kept log says. A finished competition is on a board only
/// while the board is whole, and the Workshop's planner cuts a board down when
/// its turn is over. So each board is read once, while it is new.
#[derive(Clone)]
pub(super) struct Kept {
    results: CompetitionResults,
    /// Every board that starts before this byte has been read.
    pub(super) seen: usize,
}

/// Those of this log up to the state row that starts at `state_start`, which is
/// the first to show a new one, after those of the runs it goes on from.
pub(super) fn through(path: &Path, raw: &str, state_start: usize) -> CompetitionResults {
    // Not left in the log meanwhile: the readers below borrow it themselves.
    let mut kept = EVENTS_READ
        .with_borrow_mut(|slot| {
            let read = slot.as_mut().filter(|read| read.is_current_text(raw))?;
            read.prizes.take()
        })
        .filter(|kept| kept.seen <= state_start + 1)
        .unwrap_or_else(|| Kept {
            results: CompetitionResults::before(path),
            seen: 0,
        });
    kept.results.read(raw, kept.seen, state_start);
    kept.seen = state_start + 1;
    let all = kept.results.clone();
    EVENTS_READ.with_borrow_mut(|slot| {
        if let Some(read) = slot.as_mut().filter(|read| read.is_current_text(raw)) {
            read.prizes = Some(kept);
        }
    });
    all
}

impl CompetitionResults {
    /// Those of the runs the log at `path` goes on from.
    pub fn before(path: &Path) -> Self {
        let mut all = Self::default();
        for log in runs_before(path).iter().rev() {
            for one in finished_run(log).iter().flat_map(|run| &run.finished) {
                all.add(one.clone());
            }
        }
        all
    }

    /// The boards that start at byte `from` or later, up to the one at `end`.
    fn read(&mut self, raw: &str, from: usize, end: usize) {
        for kind in LASTING {
            let boards = line_ranges_containing_rc(raw, kind);
            let new = boards.partition_point(|&(start, _)| start < from);
            for &(start, stop) in boards[new..].iter().take_while(|board| board.0 <= end) {
                self.observe(&raw[start..stop]);
            }
        }
    }

    /// A row of this log. Any but a state with a finished competition changes
    /// nothing.
    pub fn observe(&mut self, line: &str) {
        for one in finished(line) {
            self.add(one);
        }
    }

    fn add(&mut self, one: Finished) {
        let known = self.finished.iter_mut().find(|known| {
            known.kind == one.kind && known.turn.abs_diff(one.turn) < SAME_COMPETITION
        });
        match known {
            // A game resumed from before the end played it again.
            Some(known) => known.scores = one.scores,
            None => self.finished.push(one),
        }
    }

    pub fn record_on(&self, state: &mut StateSnapshot) {
        let us = usize::try_from(state.seat.local_player).unwrap_or(0);
        let mut results: Vec<HostResult> = (self.finished.iter())
            .filter(|one| one.turn <= state.turn)
            .map(|one| HostResult {
                kind: one.kind.clone(),
                turn: one.turn,
                scores: one.scores.clone(),
                us,
            })
            .collect();
        results.sort_by_key_shared(|one| one.turn);
        state.competition_results = results;
    }
}

/// An earlier run's log is finished, and is read once in a process.
fn finished_run(log: &Path) -> Option<Arc<CompetitionResults>> {
    static READ: Mutex<BTreeMap<PathBuf, Option<Arc<CompetitionResults>>>> =
        Mutex::new(BTreeMap::new());
    let mut read = READ.lock().unwrap_or_else(|held| held.into_inner());
    read.entry(log.to_path_buf())
        .or_insert_with(|| {
            let bytes = std::fs::read(log).ok()?;
            let raw = String::from_utf8_lossy(&bytes);
            let mut run = CompetitionResults::default();
            run.read(&raw, 0, raw.len());
            Some(Arc::new(run))
        })
        .clone()
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    ctx.game
        .set_host_competition_prizes(0, &ctx.state.competition_results);
}

#[cfg(test)]
mod tests;
