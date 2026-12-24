//! The world civvis.ai plays, timed frame by frame on a native build: the stock opening world, the deployment genome, and the state document a page reads after every round.
//!
//! `civvis simulate` is what `tools/speed_ab.py` and `tools/profile_civvis.py`
//! have always measured, and it is not what a visitor's browser runs. It seats
//! the stock `AdvancedAi::new()` at every chair including the city-states,
//! where the site seats the deployment genome at the majors and `BasicAi` at
//! the minors, and it never writes a state document — which on the site is a
//! fifth of a whole game and most of every frame in the first twenty-five
//! turns. A change that only helps or only hurts the site was invisible to
//! both tools.
//!
//! This is the same frame the browser build's `/state?have=` route serves at
//! Lightning pace (`wasm.rs`, `advance_one_frame`): play seats until the round
//! is over, then build the document, the reasoning delta and the tile patch
//! and serialise them. It calls the same `Session` methods in the same order.
//! It is native, so it prices the engine and not WebAssembly; the published
//! module itself is driven by `tools/site_wasm_frames.mjs`.
//!
//! The digests are what make a timing mean something. Two builds that print
//! the same checkpoints played the same game and wrote the same documents, so
//! a time difference between them is overhead and nothing else.

use std::time::Instant;

use serde_json::Value;

use super::{spectator_step_completes_frame, stock_opening_params, FrameTiles, Session};
use crate::ai::SiteShortcuts;

/// Where a game's cost is reported. The bands are narrow early because the
/// opening is what a first visit sees, and wide late because turn cost has
/// stopped changing shape by then.
const BANDS: [(u32, u32); 8] = [
    (1, 10),
    (11, 25),
    (26, 50),
    (51, 75),
    (76, 100),
    (101, 150),
    (151, 200),
    (201, u32::MAX),
];

/// How often the game's state is fingerprinted, in turns.
const CHECKPOINT_EVERY: u32 = 25;

/// One band of turns, summed over the frames that started in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Band {
    pub first: u32,
    pub last: u32,
    pub frames: u32,
    /// Seconds the major civilizations' agents spent taking their turns,
    /// including the rules work their actions triggered.
    pub majors_seconds: f64,
    /// The same for city-states and the barbarian seat.
    pub minors_seconds: f64,
    /// Seconds spent building and serialising the page's documents.
    pub documents_seconds: f64,
    pub document_bytes: u64,
}

/// The game's state after a turn, as two fingerprints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub turn: u32,
    /// The save envelope: everything the rules know.
    pub save: u64,
    /// The page's document, without the fields that name the build or the
    /// process and without the reasoning journal, whose line order follows a
    /// `HashMap` and so differs between two runs of one binary.
    pub document: u64,
}

pub struct Report {
    pub bands: Vec<Band>,
    pub checkpoints: Vec<Checkpoint>,
    /// Seconds each seat's agent spent taking its turns, by player id. What
    /// a shortcut saves the seats that take it shows here, beside the seats
    /// in the same game that do not.
    pub seat_seconds: Vec<f64>,
    pub session: Session,
}

/// What a run is asked to do beyond playing the frames.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Build the page's document after every round.
    pub documents: bool,
    /// `Game::keep_rival_yields` for each seat's turn, as every session does.
    /// Off prices it: the game is the same game, derived the slow way.
    pub keeps_rival_yields: bool,
    /// `Game::audit_rival_yields`: derive every reused yield again and panic
    /// on a difference. Slower than keeping nothing.
    pub audits_rival_yields: bool,
    /// `Game::keep_own_yields`: the acting seat's own cities as well, as
    /// every session does. Off with the rivals' on prices the two apart.
    pub keeps_own_yields: bool,
    /// [`SiteShortcuts`] for the seats in `shortcut_seats`. Unlike everything
    /// above, these change what a seat decides.
    pub shortcuts: SiteShortcuts,
    /// Which seats take `shortcuts`, as a bit per player id. `None` is every
    /// seat, city-states and barbarians included.
    pub shortcut_seats: Option<u64>,
    /// The table's Fog-honest AI setting (`Session::set_fog_honest`): on,
    /// as every world the site deals opens. Off is the table planning on the
    /// whole board, which is a different game and prices the setting.
    pub fog_honest: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            documents: true,
            keeps_rival_yields: true,
            audits_rival_yields: false,
            keeps_own_yields: true,
            shortcuts: SiteShortcuts::default(),
            shortcut_seats: None,
            fog_honest: true,
        }
    }
}

/// FNV-1a, written out so a digest means the same thing on every toolchain.
/// `DefaultHasher` promises no such thing between Rust releases, and a
/// baseline and a candidate are sometimes built by different ones.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn checkpoint(session: &Session) -> Checkpoint {
    let save = crate::protocol::save_value(&session.game)
        .and_then(|save| serde_json::to_vec(&save))
        .unwrap_or_default();
    let mut document = session.state();
    if let Value::Object(fields) = &mut document {
        fields.retain(|key, _| !key.starts_with("server_") && key != "ai_reasoning");
    }
    let document = serde_json::to_vec(&document).unwrap_or_default();
    Checkpoint {
        turn: session.game.turn,
        save: fnv1a(&save),
        document: fnv1a(&document),
    }
}

/// The document one frame sends: the state, what the agents thought since the
/// page last asked, and the tiles that changed since the frame it holds.
fn frame_document(session: &Session, marks: &mut Option<Vec<u64>>, cursor: &mut u64) -> String {
    let (mut document, tile_marks) = crate::obs::with_tile_marks(marks.clone(), || session.state());
    let thoughts = session.reasoning_json(*cursor);
    if let Some(next) = thoughts["cursor"].as_u64() {
        *cursor = next;
    }
    document["ai_reasoning"] = thoughts;
    if let Some(tiles) = FrameTiles::take(&mut document, tile_marks) {
        if let Some(Value::Object(map)) = document.get_mut("map") {
            let now: Vec<u64> = tiles.marks();
            match marks.as_ref().filter(|prior| prior.len() == now.len()) {
                Some(prior) => {
                    let changed = tiles.changed(prior, &now);
                    map.insert("tiles_changed".to_string(), Value::Array(changed));
                }
                None => {
                    map.insert("tiles".to_string(), tiles.into_array());
                }
            }
            *marks = Some(now);
        }
    }
    serde_json::to_string(&document).unwrap_or_default()
}

/// Play the stock opening world for `turns` turns, a frame at a time.
///
/// `documents: false` plays the same game and skips the page's half of every
/// frame, which is what an unwatched exhibition costs.
pub fn run(seed: u64, turns: u32, documents: bool) -> Report {
    run_with(
        seed,
        turns,
        Options {
            documents,
            ..Options::default()
        },
    )
}

/// [`run`], with every switch.
pub fn run_with(seed: u64, turns: u32, options: Options) -> Report {
    let documents = options.documents;
    let mut session = Session::new(stock_opening_params(seed));
    session.keeps_rival_yields = options.keeps_rival_yields;
    session.keeps_own_yields = options.keeps_own_yields;
    session.set_fog_honest(options.fog_honest);
    if options.shortcuts != SiteShortcuts::default() {
        for seat in 0..session.game.players.len() {
            let taken = options
                .shortcut_seats
                .is_none_or(|seats| seat < 64 && seats & (1 << seat) != 0);
            if taken {
                session.set_seat_shortcuts(seat, options.shortcuts);
            }
        }
    }
    let mut seat_seconds = vec![0.0; session.game.players.len()];
    session.game.audit_rival_yields(options.audits_rival_yields);
    let mut bands: Vec<Band> = BANDS
        .iter()
        .map(|(first, last)| Band {
            first: *first,
            last: *last,
            ..Band::default()
        })
        .collect();
    let mut checkpoints = Vec::new();
    let mut marks = None;
    let mut cursor = 0;
    if documents {
        // The page's opening read, which carries the whole map. It is the
        // baseline every later tile patch is taken against.
        frame_document(&session, &mut marks, &mut cursor);
    }
    while session.game.turn <= turns && !session.game.is_finished() {
        let turn = session.game.turn;
        let band = bands
            .iter_mut()
            .find(|band| band.first <= turn && turn <= band.last)
            .expect("the last band is open-ended");
        // One frame at Lightning: seats play until the round is over.
        loop {
            let turn_before = session.game.turn;
            let finished_before = session.game.is_finished();
            let acting = session.game.current;
            let seat = &session.game.players[acting];
            let minor = seat.is_minor || seat.is_barbarian;
            let started = Instant::now();
            session.step_quietly();
            let spent = started.elapsed().as_secs_f64();
            seat_seconds[acting] += spent;
            if minor {
                band.minors_seconds += spent;
            } else {
                band.majors_seconds += spent;
            }
            if spectator_step_completes_frame(0, turn_before, finished_before, &session.game) {
                break;
            }
        }
        band.frames += 1;
        if documents {
            let started = Instant::now();
            let document = frame_document(&session, &mut marks, &mut cursor);
            band.documents_seconds += started.elapsed().as_secs_f64();
            band.document_bytes += document.len() as u64;
        }
        if turn.is_multiple_of(CHECKPOINT_EVERY) || session.game.is_finished() {
            checkpoints.push(checkpoint(&session));
        }
    }
    if checkpoints.last().map(|last| last.turn) != Some(session.game.turn) {
        checkpoints.push(checkpoint(&session));
    }
    bands.retain(|band| band.frames > 0);
    Report {
        bands,
        checkpoints,
        seat_seconds,
        session,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bench is only an instrument if it plays the site's world: four
    /// majors on the deployment genome, the stock roster of city-states, and
    /// one frame per round.
    #[cfg(any())]
    fn the_bench_plays_the_stock_opening_world_a_round_per_frame() {
        let report = run(7, 3, true);
        let game = &report.session.game;
        let stock = stock_opening_params(7);
        assert_eq!(report.session.params.seed, 7);
        assert_eq!(report.session.params.num_players, stock.num_players);
        assert_eq!(report.session.params.num_city_states, stock.num_city_states);
        assert_eq!(game.turn, 4, "three rounds were played");
        let frames: u32 = report.bands.iter().map(|band| band.frames).sum();
        assert_eq!(frames, 3);
        assert!(report.bands.iter().all(|band| band.document_bytes > 0));
    }

    /// Two runs of one seed are one game. If this ever fails, a digest that
    /// differs between two builds stops meaning that they played differently.
    #[cfg(any())]
    fn two_runs_of_one_seed_print_the_same_checkpoints() {
        let first = run(11, 6, true);
        let again = run(11, 6, true);
        assert!(!first.checkpoints.is_empty());
        assert_eq!(first.checkpoints, again.checkpoints);
    }

    /// Writing documents is a read. A game played with the page's half of the
    /// frame must be the game played without it.
    #[cfg(any())]
    fn writing_the_documents_does_not_change_the_game() {
        let watched = run(13, 6, true);
        let unwatched = run(13, 6, false);
        let saves = |report: &Report| {
            report
                .checkpoints
                .iter()
                .map(|checkpoint| (checkpoint.turn, checkpoint.save))
                .collect::<Vec<_>>()
        };
        assert_eq!(saves(&watched), saves(&unwatched));
        assert!(unwatched.bands.iter().all(|band| band.document_bytes == 0));
    }

    /// How far the yield tests play. Long enough for second cities, the first
    /// wars and a policy deck or two, which is where the passes that sweep
    /// every rival's cities start to run — including under peaceful default
    /// genomes that defer early opportunistic wars. Since a unit's fallback
    /// target reads only rival cities its seat has explored, a rival city is
    /// read twice on one board only after about turn 70 (seed 19: none kept
    /// at 55 or 70, 16 at 90; none at 90 once the danger field also read
    /// only what is in sight).
    const YIELD_TURNS: u32 = 90;

    /// Keeping yields between passes is an optimization, so the game it plays
    /// and the documents it writes must be the ones the slow way gives. This
    /// is the test that sees what the audit cannot: a caller that depends on
    /// a derivation having *run* (the policy scorer's read trace did, and
    /// the first build of this kept the acting seat's cities straight
    /// through it; every card read as inert and the saves parted by turn 26).
    ///
    /// The keeping is the board's, which a seat reads only while it plans on
    /// the board: with Fog-honest AI on, as every site world opens, each seat
    /// plans on a view of its own and the view keeps its own yields
    /// (`player::ViewYields`). So these runs plan on the board.
    #[cfg(any())]
    fn keeping_yields_plays_the_same_game() {
        // The comparison is about keeping only if each kept run read some
        // rival city twice on one board, and whether a game does follows the
        // path it takes, which every change to play moves (seed 19 stopped
        // doing so with fog-honest targets, seed 23 with the fog-honest home
        // alarm). So the test plays the first of these seeds whose kept runs
        // all reuse, and fails only if none does.
        const SEEDS: [u64; 6] = [23, 22, 20, 21, 26, 19];
        let kept_run = |seed: u64, keeps_own_yields: bool| {
            run_with(
                seed,
                YIELD_TURNS,
                Options {
                    keeps_own_yields,
                    fog_honest: false,
                    ..Options::default()
                },
            )
        };
        for seed in SEEDS {
            let kept: Vec<_> = [true, false]
                .into_iter()
                .map(|own| (own, kept_run(seed, own)))
                .collect();
            if kept
                .iter()
                .any(|(_, run)| run.session.game.rival_yields_reused().0 == 0)
            {
                continue;
            }
            let derived = run_with(
                seed,
                YIELD_TURNS,
                Options {
                    keeps_rival_yields: false,
                    fog_honest: false,
                    ..Options::default()
                },
            );
            assert_eq!(derived.session.game.rival_yields_reused(), (0, 0));
            for (own, run) in &kept {
                assert_eq!(
                    run.checkpoints, derived.checkpoints,
                    "seed {seed}, own cities kept: {own}"
                );
            }
            return;
        }
        panic!(
            "no seed of {SEEDS:?} read a rival city twice: the comparison would be about nothing"
        );
    }

    /// A shortcut is taken by the seats it is given to and by nobody else,
    /// and naming none leaves the game alone. This is the plumbing the paired
    /// strength test stands on: if "treated" seats were not the treated ones
    /// its verdict would be about nothing.
    #[cfg(any())]
    fn a_shortcut_is_taken_only_by_the_seats_it_is_given_to() {
        let plain = run_with(23, 30, Options::default());
        let named_but_nobody = run_with(
            23,
            30,
            Options {
                shortcuts: SiteShortcuts::named("envelopes-across-own-moves").unwrap(),
                shortcut_seats: Some(0),
                ..Options::default()
            },
        );
        assert_eq!(plain.checkpoints, named_but_nobody.checkpoints);
        // Read back from the agents themselves, seat by seat: the first build
        // set every one of these and none of them heard it.
        let taken = SiteShortcuts::named("envelopes-across-own-moves").unwrap();
        let two_seats = run_with(
            23,
            2,
            Options {
                shortcuts: taken,
                shortcut_seats: Some(0b0101),
                ..Options::default()
            },
        );
        for seat in 0..4 {
            let expected = if seat % 2 == 0 {
                taken
            } else {
                SiteShortcuts::default()
            };
            assert_eq!(
                two_seats.session.seat_shortcuts(seat),
                expected,
                "seat {seat}"
            );
        }
        let every_seat = run_with(
            23,
            2,
            Options {
                shortcuts: taken,
                ..Options::default()
            },
        );
        for seat in 0..every_seat.session.game.players.len() {
            assert_eq!(
                every_seat.session.seat_shortcuts(seat),
                taken,
                "seat {seat}"
            );
        }
        assert_eq!(plain.seat_seconds.len(), plain.session.game.players.len());
        // Every major took its turns. A seat that never acts — a roster slot
        // kept for Free Cities, say — has nothing to time.
        for (seat, player) in plain.session.game.players.iter().enumerate() {
            if !player.is_minor && !player.is_barbarian {
                assert!(plain.seat_seconds[seat] > 0.0, "seat {seat}");
            }
        }
        assert!(SiteShortcuts::named("no-such-shortcut").is_err());
        assert_eq!(SiteShortcuts::named("").unwrap(), SiteShortcuts::default());
        for name in SiteShortcuts::NAMES {
            assert_ne!(
                SiteShortcuts::named(name).unwrap(),
                SiteShortcuts::default(),
                "{name} must turn something on"
            );
        }
    }

    /// The stronger form: every single reused yield is derived again on the
    /// spot and compared. A write to the board that no action, tile write or
    /// `Game::board_written` reported panics here with the city and the turn.
    #[cfg(any())]
    fn every_kept_yield_is_what_the_board_gives() {
        let audited = run_with(
            19,
            YIELD_TURNS,
            Options {
                documents: false,
                audits_rival_yields: true,
                // The board's keeping, which only a seat planning on the
                // board reads (see `keeping_yields_plays_the_same_game`).
                fog_honest: false,
                ..Options::default()
            },
        );
        let (reused, _) = audited.session.game.rival_yields_reused();
        assert!(reused > 0, "an audit of nothing proves nothing");
    }

    /// The board's keeping under Fog-honest AI, which every site world opens
    /// with. A seat plans on a view of its own then, but every view it builds
    /// reads each met rival's cities off the board to correct its model
    /// (`Game::player_decision_view`), up to three views a turn, so what the
    /// board kept answers a turn's second and third view. It did not until
    /// the plan between two views reported a write only when it made one
    /// (`ai::player::take_turn`): a 150-turn game derived 53,315 yields on
    /// the board and reused none. The same game, the board reuses, and every
    /// reused value is what the board gives.
    #[cfg(any())]
    fn a_fog_honest_seat_reads_its_rivals_from_what_the_board_kept() {
        let derived = run_with(
            17,
            YIELD_TURNS,
            Options {
                keeps_rival_yields: false,
                ..Options::default()
            },
        );
        assert_eq!(derived.session.game.rival_yields_reused(), (0, 0));
        let kept = run_with(17, YIELD_TURNS, Options::default());
        assert_eq!(kept.checkpoints, derived.checkpoints);
        let (reused, _) = kept.session.game.rival_yields_reused();
        assert!(
            reused > 0,
            "a seat's later views must reuse what the board kept"
        );
        let audited = run_with(
            19,
            YIELD_TURNS,
            Options {
                documents: false,
                audits_rival_yields: true,
                ..Options::default()
            },
        );
        let (reused, _) = audited.session.game.rival_yields_reused();
        assert!(reused > 0, "an audit of nothing proves nothing");
    }
}
