//! Simulated games leave room for a real one.
//!
//! Civilization VI's worker threads wait for each other in `sched_yield`, and macOS gives a
//! yielding thread a core only when nothing else wants one, at any priority. So every batch on
//! the computer slows a live game down together. On 2026-12-26 four batches of four jobs, each
//! modest, held all 16 cores beside a filmed Hot Seat game: the load was 68 and a turn that
//! had taken 90 seconds took nine minutes.
//!
//! While a game is being played here, all batches on the computer therefore share
//! [`LEFT_FREE`] fewer places than it has cores, and a simulated game waits for one. A place is
//! a locked file, so a batch that ends or is killed gives its places back. Which games a batch
//! plays, and how, does not change.
//!
//! `CIVVIS_GAME_PLACES=0` turns this off for one batch; another number is the places there are.
//! `tools/ops/civvis-build-turn.py` does the same for long compiles.

use std::cell::Cell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant, SystemTime};

/// The cores a live game keeps: two for the game, the rest for its workers, the recorder and
/// the three seats' planners.
const LEFT_FREE: usize = 6;
/// A game being played adds to its log many times a turn; one that has ended does not.
const QUIET_AFTER: Duration = Duration::from_secs(300);
/// A paused batch holds its places. After this long the game is played without one.
const LONGEST_WAIT: Duration = Duration::from_secs(600);
const POLL: Duration = Duration::from_millis(100);
/// What a job that has just played stands back for, so that a waiting one gets the place.
const AFTER_YOU: Duration = Duration::from_millis(250);

thread_local! {
    static HAS_PLAYED: Cell<bool> = const { Cell::new(false) };
}

/// Waits until this computer has room for one more simulated game. Hold what it returns
/// while the game is played.
pub(super) fn wait_for_room() -> Option<File> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let runs = std::env::var_os("CIVVIS_RUNS_DIR")
        .map_or_else(|| home.join("civvis-civ6-runs"), PathBuf::from);
    let asked = std::env::var("CIVVIS_GAME_PLACES")
        .ok()
        .and_then(|places| places.parse().ok());
    let places = asked.unwrap_or_else(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        cores.saturating_sub(LEFT_FREE).max(1)
    });
    if places == 0 || !a_game_is_played(&runs, SystemTime::now()) {
        return None;
    }
    static SAID: Once = Once::new();
    SAID.call_once(|| {
        eprintln!(
            "gene_screen: Civilization VI is playing a game on this computer, so all batches here \
             play {places} simulated games at a time between them (CIVVIS_GAME_PLACES)"
        );
    });
    if HAS_PLAYED.replace(true) {
        std::thread::sleep(AFTER_YOU);
    }
    let began = Instant::now();
    let desk = home.join(".cache/civvis/game-places");
    while began.elapsed() < LONGEST_WAIT {
        match free_place(&desk, places) {
            Ok(None) => std::thread::sleep(POLL),
            Ok(place) => return place,
            // Never in the way of a batch: with no places to share, it plays.
            Err(_) => return None,
        }
    }
    None
}

/// Whether a live run's event log has just grown.
fn a_game_is_played(runs: &Path, now: SystemTime) -> bool {
    let fresh = |log: PathBuf| {
        let written = fs::metadata(log).and_then(|log| log.modified());
        written.is_ok_and(|at| now.duration_since(at).unwrap_or_default() < QUIET_AFTER)
    };
    ["control", "hotseat"].iter().any(|kind| {
        let mut newest: Vec<(SystemTime, PathBuf)> = folders(&runs.join(kind))
            .filter_map(|run| Some((fs::metadata(&run).ok()?.modified().ok()?, run)))
            .collect();
        newest.sort_unstable();
        // A Hot Seat run has a folder, and in it a log, for each of our seats.
        newest.into_iter().rev().take(3).any(|(_, run)| {
            fresh(run.join("events.jsonl"))
                || folders(&run).any(|seat| fresh(seat.join("events.jsonl")))
        })
    })
}

fn folders(of: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(of).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
}

/// One of the `places` at this `desk`, locked, or `None` while all are taken.
fn free_place(desk: &Path, places: usize) -> std::io::Result<Option<File>> {
    fs::create_dir_all(desk)?;
    for number in 0..places {
        let place = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(desk.join(format!("place-{number}")))?;
        match place.try_lock() {
            Ok(()) => return Ok(Some(place)),
            Err(fs::TryLockError::WouldBlock) => {}
            Err(fs::TryLockError::Error(why)) => return Err(why),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("civvis-room-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Two batches with two places between them: the third game waits for one to end.
    #[test]
    fn a_place_is_held_until_its_game_is_over() {
        let desk = scratch("places");
        let first = free_place(&desk, 2).unwrap().expect("a first place");
        let second = free_place(&desk, 2).unwrap().expect("a second place");
        assert!(free_place(&desk, 2).unwrap().is_none(), "both are taken");
        drop(first);
        let third = free_place(&desk, 2).unwrap().expect("the first one again");
        assert!(free_place(&desk, 2).unwrap().is_none(), "both are taken");
        drop((second, third));
        fs::remove_dir_all(desk).unwrap();
    }

    /// A Hot Seat run writes one folder down, a Single Player run in its own folder. A log
    /// that no longer grows is a game that is over.
    #[test]
    fn only_a_log_that_grows_is_a_game_being_played() {
        for log in [
            "hotseat/ffa-11/ffa-11-p0/events.jsonl",
            "control/deity-3/events.jsonl",
        ] {
            let runs = scratch("runs");
            let now = SystemTime::now();
            assert!(!a_game_is_played(&runs, now), "no runs at all");
            let log = runs.join(log);
            fs::create_dir_all(log.parent().unwrap()).unwrap();
            assert!(!a_game_is_played(&runs, now), "a run that has not begun");
            fs::write(&log, "{}\n").unwrap();
            assert!(a_game_is_played(&runs, now), "{}", log.display());
            assert!(!a_game_is_played(&runs, now + 2 * QUIET_AFTER), "over");
            fs::remove_dir_all(runs).unwrap();
        }
    }
}
