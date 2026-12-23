//! The Great People we have already used, as this run's log tells it.
//!
//! The host's state export names the people on offer and the ones still on the
//! map. One that has been activated is gone from both, and so was what it left
//! behind: Einstein's +4 Science on every Research Lab, Newton's +2 on every
//! University. Nubia had used him on turn 109 of
//! civvis-t11-20261222T205532Z, and on turn 177 the model was 4 Science short
//! in each of its nine cities with a Lab, before their percentages. Of the 65
//! longest games to 2026-12-22, 23 had used somebody with a lasting bonus.
//!
//! The control mod writes a `gp` row for each activation, so the log is where
//! they are. The row also says on which tile, and with that whose city keeps
//! Tesla's +2 Production on its regional buildings.
//!
//! A game that is resumed goes on in a new run, `<run>-cont1`, with a new log.
//! In five of the six resumed games among sixty, people had been used before
//! the break, 14 of them in civvis-t12-20261222T161709Z, and the board forgot
//! them all: Ethiopia's Libraries read 1 Science short from the resume on,
//! which is Hypatia. So the earlier runs of the same game are read too.

use super::{line_ranges_containing, lines_through, HostStepCtx, StateSnapshot};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Deserialize)]
struct Row {
    kind: String,
    action: Option<String>,
    individual: Option<String>,
    turn: Option<u32>,
    x: Option<i32>,
    y: Option<i32>,
}

/// One row that says somebody was used. The name is CIVVIS's own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Used {
    turn: Option<u32>,
    name: String,
    at: Option<(i32, i32)>,
}

fn used(line: &str) -> Option<Used> {
    let row = serde_json::from_str::<Row>(line).ok()?;
    let activated = matches!(
        row.action.as_deref(),
        Some("activated" | "activated_by_civvis")
    );
    if row.kind != "gp" || !activated {
        return None;
    }
    let name = row.individual?;
    let name = name.strip_prefix("GREAT_PERSON_INDIVIDUAL_")?;
    Some(Used {
        turn: row.turn,
        name: name.to_ascii_lowercase(),
        at: row.x.zip(row.y),
    })
}

/// The activations in this log before the state row that starts at
/// `state_start`, after those of the runs this one goes on from.
pub(super) fn through(path: &Path, raw: &str, state_start: usize) -> UsedGreatPeople {
    let mut all = UsedGreatPeople::before(path, raw);
    all.0
        .extend(lines_through(raw, "\"gp\"", state_start).filter_map(used));
    all
}

/// Everyone activated. One activation is written twice, by the order
/// (`activated_by_civvis`) and by the mod's own driver (`activated`), and
/// nobody with a lasting bonus for the empire can be used a second time: a set
/// is the count.
fn names(all: &[Used]) -> BTreeSet<String> {
    all.iter().map(|used| used.name.clone()).collect()
}

/// Where each was activated, AXIAL. Roebling has two charges, one for each of
/// two cities or both for one, so an activation counts once for its turn.
fn places(all: &[Used]) -> Vec<(String, crate::Pos)> {
    let once: BTreeSet<&Used> = all
        .iter()
        .filter(|used| used.turn.is_some() && used.at.is_some())
        .collect();
    once.into_iter()
        .filter_map(|used| {
            let (x, y) = used.at?;
            Some((used.name.clone(), crate::hex::offset_to_axial(x, y)))
        })
        .collect()
}

/// The same record for a reader that goes through a log row by row, which is
/// how `live_divergence` compares every turn of a game.
#[derive(Default)]
pub struct UsedGreatPeople(Vec<Used>);

impl UsedGreatPeople {
    /// Those of the runs the log at `path` goes on from.
    pub fn before(path: &Path, raw: &str) -> Self {
        Self(earlier_runs(path, raw))
    }

    /// A row of this log. Any but an activation changes nothing.
    pub fn observe(&mut self, line: &str) {
        self.0.extend(used(line));
    }

    /// Put everyone used so far on `state`.
    pub fn record_on(&self, state: &mut StateSnapshot) {
        state.great_people_used = names(&self.0);
        state.great_people_used_at = places(&self.0);
    }
}

/// `<runs>/<game>-cont2/events.jsonl` goes on from `<game>-cont1`, and that
/// from `<game>`. Newest first.
fn runs_before(path: &Path) -> Vec<PathBuf> {
    let earlier = || {
        let run = path.parent()?;
        let (game, segment) = run.file_name()?.to_str()?.rsplit_once("-cont")?;
        let segment: u32 = segment.parse().ok()?;
        let runs = run.parent()?;
        let log = path.file_name()?;
        Some(
            (1..segment)
                .rev()
                .map(|n| format!("{game}-cont{n}"))
                .chain([game.to_string()])
                .map(|name| runs.join(name).join(log))
                .collect(),
        )
    };
    earlier().unwrap_or_default()
}

/// What an earlier run of this game says, up to the turn the next one took it
/// up from: what came after was played again.
fn earlier_runs(path: &Path, raw: &str) -> Vec<Used> {
    let earlier = runs_before(path);
    if earlier.is_empty() {
        return Vec::new();
    }
    let Some(mut resumed) = first_turn(raw) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for log in earlier {
        let Some(run) = finished_run(&log) else {
            continue;
        };
        all.extend(
            run.used
                .iter()
                .filter(|used| used.turn.is_some_and(|turn| turn < resumed))
                .cloned(),
        );
        resumed = run.first_turn.map_or(resumed, |turn| turn.min(resumed));
    }
    all
}

struct FinishedRun {
    first_turn: Option<u32>,
    used: Vec<Used>,
}

/// An earlier run's log is finished, and is read once in a process.
fn finished_run(log: &Path) -> Option<Arc<FinishedRun>> {
    static READ: Mutex<BTreeMap<PathBuf, Option<Arc<FinishedRun>>>> = Mutex::new(BTreeMap::new());
    let mut read = READ.lock().unwrap_or_else(|held| held.into_inner());
    read.entry(log.to_path_buf())
        .or_insert_with(|| {
            let bytes = std::fs::read(log).ok()?;
            let raw = String::from_utf8_lossy(&bytes);
            Some(Arc::new(FinishedRun {
                first_turn: first_turn(&raw),
                used: line_ranges_containing(&raw, "\"gp\"")
                    .into_iter()
                    .filter_map(|(start, end)| used(&raw[start..end]))
                    .collect(),
            }))
        })
        .clone()
}

/// The turn of the first state row of a log.
fn first_turn(raw: &str) -> Option<u32> {
    #[derive(Deserialize)]
    struct State {
        kind: String,
        turn: u32,
    }
    raw.lines()
        .filter(|line| line.contains("\"state\""))
        .filter_map(|line| serde_json::from_str::<State>(line).ok())
        .find(|state| state.kind == "state")
        .map(|state| state.turn)
}

/// Before the strategic income and the city yields are compared with the
/// host's: both corrections are what the model still misses after this.
pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    ctx.game
        .set_used_great_people(0, &ctx.state.great_people_used);
    ctx.game
        .set_city_keepsakes(0, &ctx.state.great_people_used_at);
}

#[cfg(test)]
mod tests;
