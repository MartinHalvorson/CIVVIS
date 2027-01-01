//! The event log of a run, read as boards.

use std::path::PathBuf;

use civvis::mirror::{LiveMirror, Snapshot, StateSnapshot};

use super::*;

pub(super) struct Recording {
    /// The mod appends to this file every turn, so each board is read from it anew.
    pub(super) events: PathBuf,
    /// The seats and the turn limit of a log whose seat row names neither.
    players: usize,
    max_turns: u32,
    /// How many hexes beyond the revealed map the board assumes can be walked.
    frontier: u32,
    /// Replay only. See [`assume_seat_capabilities`].
    assumed_seat: Vec<String>,
}

impl Recording {
    pub(super) fn of_run(run: &str, args: &[String]) -> Result<Self, String> {
        let assumed_seat: Vec<String> = arg_text(args, "--assume-seat")
            .map(|list| list.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        assume_seat_capabilities(&mut mirror::Seat::default(), &assumed_seat)?;
        Ok(Recording {
            events: Path::new(run).join("events.jsonl"),
            players: arg_number(args, "--players").unwrap_or(4),
            max_turns: arg_number(args, "--max-turns").unwrap_or(250),
            frontier: arg_number(args, "--frontier").unwrap_or(6),
            assumed_seat,
        })
    }

    /// What the host showed on turn `want`, or on the newest one. `None` before the
    /// first state and before any terrain is revealed.
    pub(super) fn load(&self, want: Option<u32>) -> Option<(Snapshot, StateSnapshot)> {
        let snapshot = mirror::snapshot_from_events_at(&self.events, want).ok()?;
        let mut state = mirror::state_from_events(&self.events, want)?;
        if snapshot.revealed_count() == 0 {
            return None;
        }
        // The names were checked when the command line was read.
        let _ = assume_seat_capabilities(&mut state.seat, &self.assumed_seat);
        Some((snapshot, state))
    }

    pub(super) fn board(&self, snapshot: &Snapshot, state: &StateSnapshot) -> LiveMirror {
        let (players, turns) = mirror_setup(state, self.players, self.max_turns);
        LiveMirror::new(snapshot, state, players, 1, turns, self.frontier)
    }

    pub(super) fn order_board(&self, snapshot: &Snapshot, state: &StateSnapshot) -> LiveMirror {
        let (players, turns) = mirror_setup(state, self.players, self.max_turns);
        LiveMirror::for_orders(snapshot, state, players, 1, turns, self.frontier)
    }

    /// Bring a board built for an earlier turn up to this one.
    pub(super) fn sync(&self, board: &mut LiveMirror, snapshot: &Snapshot, state: &StateSnapshot) {
        board.sync(snapshot, state, self.frontier);
    }
}

pub(super) fn mirror_setup(
    state: &civvis::mirror::StateSnapshot,
    fallback_players: usize,
    fallback_turns: u32,
) -> (usize, u32) {
    (
        if state.seat.players > 0 {
            state.seat.players
        } else {
            fallback_players
        },
        // The engine's readback, else the speed's own limit, else the CLI's. The
        // CLI fallback is a fixed 250 (`civ6_brain` passes no `--max-turns`), so
        // a Standard seat whose readback failed used to plan to a 250-turn game:
        // every clock keyed on min(max_turns, turn_limit) -- the halfway
        // specialization clock, Culture's third -- fired at half its turn.
        civvis::mirror::host_turn_limit(state).unwrap_or(fallback_turns),
    )
}

/// Replay only: decide a recorded journal as a NEWER mod would present it.
/// `--assume-seat order_queue,moves_at_turn_start,replan_frames,tile_delta`
/// sets the named capabilities on every board read from the journal, so the
/// orders a turn would get from today's bridge can be censused on a run that
/// was played before those capabilities existed. Never used by the live
/// brain, which reads the seat the mod actually advertised.
pub(super) fn assume_seat_capabilities(
    seat: &mut civvis::mirror::Seat,
    names: &[String],
) -> Result<(), String> {
    for name in names {
        let (key, value) = match name.split_once('=') {
            Some((key, value)) => (key.trim(), Some(value.trim())),
            None => (name.trim(), None),
        };
        match key {
            "order_queue" => seat.order_queue = true,
            "moves_at_turn_start" => seat.moves_at_turn_start = true,
            "tile_delta" => seat.tile_delta = true,
            "plot_swap" if value.is_none() => seat.plot_swap = true,
            "replan_frames" if value.is_none() => seat.replan_frames = true,
            "replan_frame_limit" => {
                seat.replan_frame_limit = Some(
                    value
                        .and_then(|text| text.parse().ok())
                        .ok_or("--assume-seat replan_frame_limit needs a nonnegative integer")?,
                );
            }
            "" => {}
            other => {
                return Err(format!(
                    "--assume-seat {other}: unknown capability (order_queue, \
                     moves_at_turn_start, replan_frames, replan_frame_limit=N, tile_delta, plot_swap)"
                ))
            }
        }
    }
    Ok(())
}
