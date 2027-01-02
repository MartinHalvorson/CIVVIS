//! The browser build's request router.
//!
//! `civvis.ai/beta` serves the viewer as a static page with nothing running
//! behind it: the engine is compiled to WebAssembly and answers, in the page's
//! own address space, the very requests `web/index.html` already makes over
//! HTTP. This module is the answering half.
//!
//! It is a child of [`server`](super) so it can reach the same private helpers
//! the socket handler uses — `request_path`, `query_value`, `new_game_params`,
//! `Session::start_new_game` — without widening any of them to the crate's
//! public surface, and it is `cfg`-gated to wasm so no native build ever
//! compiles a line of it.
//!
//! What it deliberately does *not* carry is everything the socket server does
//! for readers other than the one page: turn pacing, a multi-viewer
//! frame-delivery gate, and the supervisor handoff. One page driving one game
//! on one thread has nobody to synchronise with, so the *page* owns the clock
//! and the JavaScript shim turns its poll into a step. It does retain one
//! acknowledged tile baseline: avoiding a megabyte transfer for terrain that
//! did not change is worthwhile even with exactly one viewer. `pace` and
//! `paused` are kept here because `/state` is expected to carry them back.

use super::http::request_path;
use super::wasm_request::WasmRequestEnvelope;
use super::*;
use std::cell::{Cell, RefCell};

thread_local! {
    /// The one game this page is playing.
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    /// The split Sim debugger's two halves: sessions forked from the one
    /// above and kept beside it (`panes.rs`). Empty until a screen is split.
    static PANES: RefCell<super::panes::Panes> = RefCell::new(Default::default());
    /// The Autosearch this page is running, if any: the climb, which hands
    /// lines to the page's copies of the engine and takes back what each came
    /// to (`server/autosearch.rs`).
    static SEARCH: RefCell<Option<super::autosearch::Search>> = const { RefCell::new(None) };
    /// Why the module last died.
    ///
    /// A panic on `wasm32-unknown-unknown` unwinds nowhere: it aborts, and the
    /// caller sees `RuntimeError: unreachable` and a list of function indices.
    /// That is not enough to fix anything, and this module is a long way from
    /// a debugger. The hook below records the message before the trap; the
    /// instance's memory outlives the trap, so [`civvis_last_panic`] can still
    /// read it afterwards.
    static LAST_PANIC: RefCell<String> = const { RefCell::new(String::new()) };
    /// Setup chosen for the next world. On a server this lives on `Shared`,
    /// off the simulation lock; here there is no lock and no second thread, so
    /// it is simply the module's own cell.
    static NEXT_GAME_PARAMS: RefCell<Option<Params>> = const { RefCell::new(None) };
    static HOOKED: Cell<bool> = const { Cell::new(false) };
    /// What the socket build keeps in atomics on `Shared`. Nothing in this
    /// build reads them but the page that set them.
    static PACE: Cell<u64> = const { Cell::new(DEFAULT_PACE_MS) };
    static BETWEEN_GAME_COUNTDOWN_MS: Cell<u64> =
        const { Cell::new(DEFAULT_BETWEEN_GAME_COUNTDOWN_MS) };
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    /// Monotonic identity of the frame most recently completed for this page.
    /// Multiple player turns share one game turn at Blitz and slower, so
    /// `(seed, turn, finished)` no longer identifies every paint boundary.
    static FRAME_SEQUENCE: Cell<u64> = const { Cell::new(0) };
    /// Parts of the answer being made that are already written out, by their
    /// key in it: like [`WHOLE_MAP`], text that takes a placeholder's place
    /// ([`sized_json`]).
    static PARTS: Cell<Vec<(&'static str, Vec<u8>)>> = const { Cell::new(Vec::new()) };
    /// The browser has one viewer and one map baseline. Keep just the compact
    /// per-tile marks here rather than sending its immutable terrain back over
    /// the worker boundary on every rendered turn.
    static BROWSER_TILE_MARKS: RefCell<Option<(SpectatorFrame, Vec<u64>)>> =
        const { RefCell::new(None) };
    /// Where the tiles behind those marks stand, when they are a seat's: its
    /// list grows as it explores, and is patched by place.
    static BROWSER_TILE_PLACES: Cell<Vec<crate::Pos>> = const { Cell::new(Vec::new()) };
    /// The tiles the answer being made carries, already written out. The
    /// route leaves a placeholder in the document and [`civvis_request`] puts
    /// the text in its place.
    static WHOLE_MAP: Cell<Option<crate::obs::TileText>> = const { Cell::new(None) };
    /// How many lists of tiles the page has been sent. A played world's page
    /// says which of them it holds by this number ([`state_for_page`]): one
    /// turn's many answers share a frame.
    static TILES_DELIVERED: Cell<u64> = const { Cell::new(0) };
    /// The save the answer being made is, already written out behind room for
    /// its length.
    static SAVED_GAME: Cell<Option<Vec<u8>>> = const { Cell::new(None) };
    /// How long the last of those was. The next is about as long.
    static LAST_SAVE_LEN: Cell<usize> = const { Cell::new(2 * 1024 * 1024) };
    /// The seed the opening world is rolled from.
    ///
    /// A module has no clock and no entropy of its own, and this one imports
    /// nothing, so variety has to arrive from outside: left to itself every
    /// visitor to civvis.ai/beta would watch the same six civilizations play
    /// the same map for ever. The page sends one seed per load and the first
    /// request to need a world uses it.
    static OPENING_SEED: Cell<u64> = const { Cell::new(1) };
    /// Remembered byte length of the last `/state` JSON reply so subsequent
    /// frame serializations reserve close to the final size on the first try
    /// instead of doubling from 4 KB 7-8 times per turn.
    static LAST_STATE_JSON_LEN: Cell<usize> = const { Cell::new(16 * 1024) };
    /// Reusable serialization buffer for [`sized_json`]. Returning a `Vec` via
    /// `into_boxed_slice` forces a shrink-to-fit `realloc`/`memcpy` whenever
    /// capacity exceeds length (~350 KB per `/state` frame because of the
    /// headroom added to `LAST_STATE_JSON_LEN`). Holding a single scratch
    /// buffer across request/free pairs eliminates both the allocation and the
    /// shrink copy on steady-state frames while falling back to `leak` for
    /// nested or concurrent responses.
    static RESPONSE_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static RESPONSE_OUT: Cell<Option<(*mut u8, usize)>> = const { Cell::new(None) };
}

/// Cap on the scratch buffer retained in [`RESPONSE_BUF`] so a one-off huge
/// reply (e.g. a full save export) does not pin excess linear memory forever.
const MAX_RETAINED_RESPONSE_CAP: usize = 4 * 1024 * 1024;

/// The world a page opens on before anybody has visited the lobby.
///
/// The stock opening world — see `stock_opening_params` in the parent for
/// the one description of it — rolled from the seed the page supplied.
fn opening_params() -> Params {
    stock_opening_params(OPENING_SEED.with(Cell::get))
}

fn browser_session(params: Params) -> Session {
    Session::new(params)
}

fn start_automatic_browser_next_game(session: &mut Session, queued: Option<Params>) {
    let next_seed = automatic_successor_seed(session.params.seed);
    let mut params = queued.unwrap_or_else(|| session.params.clone());
    params.seed = next_seed;
    *session = browser_session(params);
}

/// Run `f` against this page's session, creating the opening world the first
/// time anything asks for it.
fn with_session<T>(f: impl FnOnce(&mut Session) -> T) -> T {
    SESSION.with(|cell| {
        let mut held = cell.borrow_mut();
        if held.is_none() {
            *held = Some(browser_session(opening_params()));
        }
        f(held.as_mut().expect("the session was just created"))
    })
}

/// The frame a page is looking at: what the stepper calls a completed turn.
fn current_frame(session: &Session) -> SpectatorFrame {
    spectator_frame(&session.game, FRAME_SEQUENCE.with(Cell::get))
}

/// Play the world on until it is no longer the frame the page is holding.
///
/// This is [`auto_step_loop`](super::auto_step_loop)'s inner move: take one
/// seat at a time and stop at the next publication boundary. Lightning keeps
/// one frame per round; Blitz and every slower offered pace stop after the
/// first seat, so each major, city-state, and barbarian moves in its own frame.
///
/// It returns without playing anything when the page is holding a frame that
/// is not the one on the table — a stale tab, or a world it has not caught up
/// with — because the turn it is asking for already exists.
///
/// The returned figure is the frame's wall-clock price in milliseconds: the
/// same seat shares [`auto_step_loop`](super::auto_step_loop) sleeps between
/// steps, summed over the steps this frame contains. This build has no thread
/// to spend it on — the shim owns the clock — so the price rides back on the
/// `/state` answer as `frame_budget_ms` and the shim holds the reply that
/// long. Pricing it here rather than in the shim is what keeps Blitz meaning
/// the same two turns a second it means on a socket: only the engine knows
/// how many living seats divide the turn budget, and which structure the
/// world is being played under.
fn advance_one_frame(session: &mut Session, held: SpectatorFrame) -> u64 {
    if !session.params.spectate
        || PAUSED.with(Cell::get)
        || session.game.is_finished()
        || current_frame(session) != held
    {
        return 0;
    }
    let pace = PACE.with(Cell::get);
    let mut budget: u64 = 0;
    // A page that shows where the units go next has had this turn played for
    // it, with the last one's answer.
    if pace == 0 && session.take_turn_ahead() {
        FRAME_SEQUENCE.with(|sequence| sequence.set(sequence.get().wrapping_add(1)));
        return budget;
    }
    // A turn is one step per seat, so the frame is normally a round away. The
    // cap is not a policy, only a promise that a seat which somehow never
    // completes returns control to the page instead of hanging the tab; it
    // sits well above the largest roster the lobby can seat.
    const STEP_CAP: usize = 1024;
    for _ in 0..STEP_CAP {
        let turn_before = session.game.turn;
        let finished_before = session.game.is_finished();
        // `step` collects the seat's actions for a caller that explains
        // them; a frame is answered with the state document and nothing
        // reads the copy, so the turn is advanced the way the unattended
        // pacer advances it.
        let pid = session.step_quietly();
        // The socket stepper's own accounting: a seat owes its share of the
        // whole-turn budget, only the living divide it, and a simultaneous
        // step is the whole round so it spends the whole budget at once.
        budget = budget.saturating_add(
            if session.game.turn_structure == TurnStructure::Simultaneous {
                pace
            } else {
                let (mut living, mut minors) = (0_usize, 0_usize);
                for player in &session.game.players {
                    if player.alive {
                        living += 1;
                        if !player.is_major() {
                            minors += 1;
                        }
                    }
                }
                let majors = living - minors;
                let p = &session.game.players[pid];
                seat_delay_ms(pace, majors, minors, !p.is_major())
            },
        );
        if spectator_step_completes_frame(pace, turn_before, finished_before, &session.game) {
            FRAME_SEQUENCE.with(|sequence| sequence.set(sequence.get().wrapping_add(1)));
        }
        if current_frame(session) != held {
            break;
        }
    }
    budget
}

/// Answer with `text` where the document being made holds nothing under `key`.
fn write_out(key: &'static str, text: Vec<u8>) {
    PARTS.with(|held| {
        let mut parts = held.take();
        parts.push((key, text));
        held.set(parts);
    });
}

/// Whether the page said it reads no state in this answer (`"state": false`).
///
/// The requests a page opens with change the world and are followed by its own
/// read of it (`sendOpeningSettings` and `ensureOpeningPreset` in
/// beta/shim.js). A state is megabytes, built ahead of the first turn.
fn state_unread(parsed: &Value) -> bool {
    parsed["state"].as_bool() == Some(false)
}

/// The fields [`decorate`](super::decorate) adds from `Shared`'s atomics.
fn decorate_browser(o: &mut Value) {
    o["pace"] = json!(PACE.with(Cell::get));
    o["between_game_countdown_ms"] = json!(BETWEEN_GAME_COUNTDOWN_MS.with(Cell::get));
    o["paused"] = json!(PAUSED.with(Cell::get));
    o["frame_sequence"] = json!(FRAME_SEQUENCE.with(Cell::get));
    // The setup panel reads its own staged choices back out of `/state`, and
    // the queue no longer lives in the session, so it is attached here for the
    // same reason the server's `decorate` attaches it.
    o["next_game_settings"] = NEXT_GAME_PARAMS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(simulation_settings)
            .unwrap_or(Value::Null)
    });
    // No supervisor exists in a page that is the whole runtime.
    o["supervisor_request"] = Value::Null;
}

/// The Civilization VI integration drives an application on the machine
/// serving the native socket. A published page has no access to that machine
/// (and must never pretend that the browser itself is the host), but it still
/// answers the same capability request so the setup panel can explain the
/// boundary instead of sending the call to the public network.
const CIV6_NATIVE_ONLY_MESSAGE: &str =
    "Civilization VI integration is available only in the native desktop build";

fn browser_civ6_status() -> Value {
    json!({
        "ready": false,
        "install": Value::Null,
        "controller": Value::Null,
        "blocked": CIV6_NATIVE_ONLY_MESSAGE,
        "holder": Value::Null,
        "run": Value::Null,
    })
}

/// Read a played world's state for the page that gave an order (`parsed`), with
/// only the tiles it is missing.
///
/// Every order is answered with the whole state, and nearly all of that is
/// tiles: some 900 of 1,100 KB on turn 126, for the few an order touches. The page
/// names the list it holds (`tiles_held`), by the number it came with, and is
/// sent the difference when that list is the last one this engine sent. Any
/// other page, and one that names none, is sent every tile.
fn state_for_page(session: &Session, parsed: &Value) -> Value {
    let held = TILES_DELIVERED.with(Cell::get);
    let cached = BROWSER_TILE_MARKS
        .with(|cached| cached.borrow_mut().take())
        .filter(|(frame, _)| {
            frame.seed == session.game.seed && parsed["tiles_held"].as_u64() == Some(held)
        });
    let (have, marks) = cached.unzip();
    let places = BROWSER_TILE_PLACES.take();
    let (mut state, marked) =
        crate::obs::with_whole_map_as_text(marks, places, false, || session.state());
    deliver_browser_tiles(current_frame(session), have, &mut state, marked);
    if let Some(Value::Object(map)) = state.get_mut("map") {
        map.insert(
            "tiles_delivered".to_string(),
            json!(TILES_DELIVERED.with(Cell::get)),
        );
        if map.contains_key("tiles_changed") {
            map.insert("tiles_onto".to_string(), json!(held));
        }
    }
    state
}

/// Replace a browser state map with the tile delta from the exact frame the
/// page says it holds.
///
/// The browser route is single-viewer, but it still needs the same baseline
/// discipline as the socket server: a reply that was cancelled, a page that
/// changed worlds, or a stale `have=` token must receive a complete map rather
/// than a patch it would apply to the wrong terrain. The viewer's
/// `adoptTiles()` already applies this wire shape.
fn deliver_browser_tiles(
    frame: SpectatorFrame,
    have: Option<SpectatorFrame>,
    state: &mut Value,
    marked: Option<crate::obs::FrameTileMarks>,
) {
    TILES_DELIVERED.with(|count| count.set(count.get() + 1));
    // `obs_impl` marked every tile and returned the prior `held` marks by
    // move, so `marked.marks` moves into `BROWSER_TILE_MARKS` without cloning
    // a single `Vec<u64>`.
    let Some(mut marked) = marked else {
        return;
    };
    for (key, text) in marked.take_parts() {
        write_out(key, text);
    }
    let Some(Value::Object(map)) = state.get_mut("map") else {
        return;
    };
    let Some(text) = marked.take_text() else {
        return;
    };
    map.remove("tiles");
    map.insert(text.key().to_string(), Value::Null);
    if text.key() == "tiles_changed" {
        map.insert("tiles_from".to_string(), json!(have.map(|held| held.turn)));
        if let Some(added) = marked.take_added() {
            // The page puts its own tiles round the new ones, then writes in
            // every tile that came. It checks that it holds as many as this
            // says.
            let known = marked.take_held().map_or(0, |held| held.len());
            map.insert("tiles_known".to_string(), json!(known));
            map.insert("tiles_added".to_string(), json!(added));
        }
    }
    WHOLE_MAP.with(|held| held.set(Some(text)));
    BROWSER_TILE_PLACES.set(std::mem::take(&mut marked.places));
    BROWSER_TILE_MARKS.with(|cached| *cached.borrow_mut() = Some((frame, marked.marks)));
}

/// Answer one request, exactly as the socket handler's `match` arm would.
///
/// `target` is the raw request target, query string included, because several
/// routes read parameters off it.
fn route(method: &str, target: &str, body: &str) -> Value {
    let parsed: Value = if body.is_empty() {
        Value::Null
    } else if body == "{}" {
        Value::Object(serde_json::Map::new())
    } else {
        serde_json::from_str(body).unwrap_or(Value::Null)
    };
    if let Err(error) = crate::protocol::validate_request(&parsed) {
        return crate::protocol::version_response(json!({"error": error}));
    }
    crate::protocol::version_response(route_unversioned(method, target, parsed))
}

fn route_unversioned(method: &str, target: &str, parsed: Value) -> Value {
    let path = request_path(target);
    SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().as_mut() {
            session.kept_roads.keep();
            if !super::kept_roads::stand_through(method, path) {
                session.kept_roads.forget();
            }
        }
    });

    // One half of a split screen is a page whose requests arrive here with
    // its name on them (`beta/shim.js`). The ones that concern a world are
    // answered from that half's own session and go no further.
    if let Some(pane) = super::panes::named(target, None) {
        let asked = super::panes::Asked {
            method,
            path,
            target,
            parsed: &parsed,
        };
        let answered = with_session(|main| {
            PANES.with(|panes| {
                super::panes::serve(&mut panes.borrow_mut(), main, pane, &asked, None)
            })
        });
        if let Some((mut out, whole)) = answered {
            if whole {
                decorate_browser(&mut out);
            }
            return out;
        }
    }

    match (method, path) {
        ("GET", "/runtime") => json!({
            "server_instance": process_identity(),
            "seed": with_session(|s| s.game.seed),
            "commit": runtime_commit("unknown"),
            "commit_time": runtime_commit_time(),
            "built_at": runtime_built_at(),
            "next_game_settings": NEXT_GAME_PARAMS.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(simulation_settings)
                    .unwrap_or(Value::Null)
            }),
        }),

        // The long poll, though, is the whole clock of a spectated game and
        // has to survive the move into the page. On a socket the watching loop
        // names the frame it holds and the response is *withheld* until a
        // separate stepper thread has played past it; here there is no other
        // thread, so naming the frame it holds is what plays the next one. A
        // page that names nothing — the human game's boot read, a resync — is
        // answered with the world as it stands, exactly as before.
        ("GET", "/state") => with_session(|session| {
            let held = query_value(target, "have").and_then(held_frame);
            let budget = held.map_or(0, |held| advance_one_frame(session, held));
            let frame = current_frame(session);
            // A first visit may already have drawn this very world from
            // the opening bank. Remember its tiles as if we had sent them.
            // Only the opening omniscient spectator can take this path.
            if held.is_none()
                && frame.turn == 1
                && frame.sequence == 0
                && session.viewing_seat().is_none()
                && query_value(target, "baked").and_then(held_frame) == Some(frame)
            {
                let marks = crate::obs::opening_tile_marks(&session.game, session.empire_seat());
                BROWSER_TILE_PLACES.set(Vec::new());
                BROWSER_TILE_MARKS.with(|cache| *cache.borrow_mut() = Some((frame, marks)));
                TILES_DELIVERED.with(|count| count.set(count.get() + 1));
                return Value::Null;
            }
            // Only the tiles whose mark moved since the frame the page holds
            // are sent: move the cached mark vector into `with_whole_map_as_text`
            // (which hands it back on `FrameTileMarks::take_held`) so neither
            // the observation nor the patch builder clones it.
            let held_marks = BROWSER_TILE_MARKS.with(|cached| {
                cached
                    .borrow_mut()
                    .take()
                    .filter(|(holding, _)| holding.seed == frame.seed && Some(*holding) == held)
                    .map(|(_, marks)| marks)
            });
            let sight_from_tiles = query_value(target, "sight") == Some("tiles");
            let places = BROWSER_TILE_PLACES.take();
            let (mut o, tile_marks) =
                crate::obs::with_whole_map_as_text(held_marks, places, sight_from_tiles, || {
                    session.state()
                });
            session.add_unit_paths(target, &mut o);
            if query_value(target, "planet") == Some("1") {
                if let Some(geometry) = crate::obs::planet_geometry(&session.game) {
                    o["map"]["planet"] = geometry;
                }
            }
            // The reasoning journal rides the same delta contract as on a
            // socket: a page that names its cursor gets what has been
            // recorded since, and a read that names nothing is not reading
            // the log. Left unmirrored, the strategy panel's decision
            // factors were permanently empty on civvis.ai while working
            // everywhere the feature was developed.
            if let Some(cursor) = query_value(target, "think") {
                let text = session.reasoning_text(cursor.parse::<u64>().unwrap_or(0));
                o["ai_reasoning"] = Value::Null;
                write_out("ai_reasoning", text);
            }
            decorate_browser(&mut o);
            // What the frame in this answer costs on the wall clock; the shim
            // spends it, because a wasm module cannot sleep.
            o["frame_budget_ms"] = json!(budget);
            deliver_browser_tiles(frame, held, &mut o, tile_marks);
            o
        }),

        // The countdown that follows a result is wall-clock, and a wasm module
        // has no clock of its own worth trusting; the shim runs it and calls
        // here when it reaches zero. Only a finished world can be moved on
        // from: the count is the one caller nobody asked, so a world somebody
        // has put back into play is left alone however the requests interleave.
        ("POST", "/next-game") => with_session(|session| {
            if session.game.is_finished() {
                let queued = NEXT_GAME_PARAMS.with(|cell| cell.borrow_mut().take());
                start_automatic_browser_next_game(session, queued);
            }
            let mut o = session.state();
            o["error"] = Value::Null;
            decorate_browser(&mut o);
            o
        }),

        // A published browser build has no permission to inspect the machine
        // that hosts it. Keep the response shape, but say that plainly rather
        // than substituting the tab's own incomplete measurements.
        ("GET", "/machine-metrics") => machine_metrics_json(),

        // Civilization VI is a native desktop integration. The browser still
        // answers its capability and start requests so the viewer's hidden
        // mode cannot fall through to civvis.ai (or report a misleading
        // generic network failure) when a stored setup selects it.
        ("GET", "/civ6") => browser_civ6_status(),
        ("POST", "/civ6/start") => {
            json!({"error": CIV6_NATIVE_ONLY_MESSAGE, "started": Value::Null})
        }
        // The live game's Pause / Resume and New game act on a Civilization VI
        // game beside the native mirror. The browser has none, so it says so:
        // the viewer asks once, reads `available: false` and leaves the
        // controls hidden instead of polling civvis.ai for a route it lacks.
        ("GET", "/live-pause") => json!({"available": false}),
        ("POST", "/live-pause") | ("POST", "/live-new-game") => json!({
            "available": false,
            "error": "this page is not showing a live Civilization VI game",
        }),

        ("GET", "/status") => with_session(|session| {
            json!({
                "turn": session.game.turn,
                "seed": session.game.seed,
                "winner": session.game.winner,
                "finished": session.game.is_finished(),
                "draw": session.game.is_draw(),
                "paused": PAUSED.with(Cell::get),
                "server_instance": process_identity(),
                "commit": runtime_commit("unknown"),
                "commit_time": runtime_commit_time(),
                "built_at": runtime_built_at(),
            })
        }),

        ("GET", "/rules") => with_session(|session| crate::routes::rules(session, false)),

        // The browser build has no operator force file to read, so nothing is
        // ever armed here; the shared handler still answers with the ledger's
        // own program.
        ("GET", "/gene-program") => with_session(|_session| crate::routes::gene_program(&[])),

        ("GET", "/pedia") => with_session(|session| crate::routes::pedia(session)),
        ("GET", "/reasoning") => with_session(|session| crate::routes::reasoning(session, target)),
        ("GET", "/stat-sources") => {
            with_session(|session| crate::routes::stat_sources(session, target))
        }
        ("GET", "/policy-effects") => {
            with_session(|session| crate::routes::policy_effects(session))
        }
        ("GET", "/map-search-buildings") => {
            with_session(|session| crate::routes::map_search_buildings(session))
        }

        // A save is handed straight to the page, which owns the storage this
        // build has: there is no disk here, so `/saves` and the named half of
        // `/save` live in the shim's `localStorage` and only ever reach the
        // engine as an uploaded game on `/load`. It is written straight out
        // and [`civvis_request`] sends that text as the answer.
        ("GET", "/save") => with_session(|session| {
            let mut text = Vec::with_capacity(LAST_SAVE_LEN.with(Cell::get));
            text.extend_from_slice(&[0u8; 4]);
            if crate::routes::save(session, &mut text) {
                LAST_SAVE_LEN.with(|held| held.set(text.len() + (text.len() >> 5)));
                SAVED_GAME.with(|held| held.set(Some(text)));
            }
            Value::Null
        }),

        ("POST", "/pace") => {
            if let Some(ms) = parsed["ms"].as_u64() {
                PACE.with(|pace| pace.set(ms));
            }
            if let Some(value) = parsed["between_game_countdown_ms"]
                .as_u64()
                .filter(|value| valid_between_game_countdown_ms(*value).is_some())
            {
                BETWEEN_GAME_COUNTDOWN_MS.with(|countdown| countdown.set(value));
            }
            if let Some(paused) = parsed["paused"].as_bool() {
                PAUSED.with(|held| held.set(paused));
            }
            with_session(|session| {
                if state_unread(&parsed) {
                    crate::routes::set_pace(session, &parsed);
                    return Value::Null;
                }
                let mut out = crate::routes::pace(session, &parsed);
                decorate_browser(&mut out);
                out
            })
        }

        ("POST", "/action") => with_session(|session| {
            let spectating = session.params.spectate;
            let turn = session.game.turn;
            let outcome =
                crate::routes::action(session, &parsed, |session| state_for_page(session, &parsed));
            let autosave = outcome.autosave_due(spectating);
            let mut out = outcome.out;
            // The native build autosaves to disk at the top of every turn. The
            // page is told to do the same into its own storage; it holds the
            // only copy this build has.
            if autosave {
                out["autosave_due"] = json!(turn);
            }
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/travel") => with_session(|session| {
            let mut out =
                crate::routes::travel(session, &parsed, |session| state_for_page(session, &parsed));
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/step") => with_session(|session| {
            let outcome = crate::routes::step(session, &parsed);
            if outcome.advanced {
                FRAME_SEQUENCE.with(|sequence| sequence.set(sequence.get().wrapping_add(1)));
            }
            let mut out = outcome.out;
            decorate_browser(&mut out);
            out
        }),

        // The page reads the world it has got to with its next `/state`, which
        // names the frame it holds: the marks of that frame's tiles say
        // which ones the turns in between have changed.
        ("POST", "/seek") => with_session(|session| {
            let (out, moved) = crate::routes::seek(session, &parsed);
            if moved {
                FRAME_SEQUENCE.with(|sequence| sequence.set(sequence.get().wrapping_add(1)));
            }
            out
        }),

        ("POST", "/debug") => with_session(|session| {
            // Closing a split: the half that is kept becomes this session.
            if let Some(pane) = super::panes::adopts(&parsed) {
                let adopted = PANES.with(|panes| panes.borrow_mut().adopt(pane, session));
                let mut out = session.state();
                out["error"] = match adopted {
                    Ok(()) => Value::Null,
                    Err(error) => json!(error),
                };
                decorate_browser(&mut out);
                return out;
            }
            let mut out = crate::routes::debug(session, &parsed);
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/autoplay") => with_session(|session| {
            let read = |session: &Session| state_for_page(session, &parsed);
            let outcome = match crate::routes::autoplay(session, &parsed, None, read) {
                Ok(outcome) => outcome,
                Err(error) => return error,
            };
            let mut out = outcome.out;
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/play-on") => with_session(|session| {
            let outcome = match crate::routes::play_on(session, &parsed) {
                Ok(outcome) => outcome,
                Err(error) => return error,
            };
            if outcome.played_on {
                if let Some(paused) = outcome.requested_pause {
                    PAUSED.with(|held| held.set(paused));
                }
            }
            let mut out = outcome.out;
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/route") => with_session(|session| crate::routes::route_step(session, &parsed)),
        ("POST", "/forecast") => with_session(|session| crate::routes::forecast(session, &parsed)),
        ("POST", "/shop") => with_session(|session| crate::routes::shop(session, &parsed)),
        ("POST", "/city-citizen") => with_session(|session| {
            let mut out = crate::routes::city_citizen(session, &parsed);
            decorate_browser(&mut out);
            out
        }),
        ("POST", "/city-focus") => with_session(|session| {
            let mut out = crate::routes::city_focus(session, &parsed);
            decorate_browser(&mut out);
            out
        }),

        // The same one-unit question the native server answers, and it has to
        // be answered here too: this router is the whole server on the
        // published build, and a route missing from it is a feature that works
        // everywhere except the site people actually watch.
        ("POST", "/intel") => with_session(|session| crate::routes::intel(session, &parsed)),

        ("POST", "/autosearch") => {
            SEARCH.with(|held| super::autosearch::route(&mut held.borrow_mut(), &parsed))
        }

        // The page draws this answer and keeps the tiles of its last `/state`, so
        // the marks stay those of that list, whoever is watched from here on.
        ("POST", "/view") => with_session(|session| {
            if state_unread(&parsed) {
                return json!({"error": crate::routes::set_view(session, &parsed)});
            }
            let mut out = crate::routes::view(session, &parsed);
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/fog-honest") => with_session(|session| {
            let mut out = crate::routes::fog_honest(session, &parsed);
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/chaos") => with_session(|session| {
            let mut out = crate::routes::chaos(session, &parsed);
            decorate_browser(&mut out);
            out
        }),

        ("POST", "/spectator-status") => with_session(|session| {
            let out = crate::routes::spectator_status(session, &parsed);
            if out["ok"] == json!(true) {
                if let Some(paused) = parsed["paused"].as_bool() {
                    PAUSED.with(|held| held.set(paused));
                }
            }
            out
        }),

        ("POST", "/next-game-settings") => with_session(|session| {
            let (staged, settings) = crate::routes::next_game_settings(&session.params, &parsed);
            NEXT_GAME_PARAMS.with(|cell| *cell.borrow_mut() = Some(staged));
            json!({"ok": true, "next_game_settings": settings})
        }),

        // A page in this build is the whole runtime, so there is no successor
        // process to hand a new world to: the supervised route and the plain
        // one are the same act.
        //
        // The session `new_game` leaves is the one that is played. It used
        // to be thrown away for a second one built from the same setup: the
        // same world made twice for every new game, and without the rivals
        // the request had just seated (`Session::seat_rivals`), so choosing
        // who to play against did nothing in this build.
        //
        // And where nothing has asked for the opening world yet, the world
        // asked for is made in its place (`Session::first_game_asked_for`):
        // a link that names a world asks for it before anything else.
        ("POST", "/new") | ("POST", "/supervisor-new") => {
            let first = if SESSION.with(|cell| cell.borrow().is_none()) {
                Session::first_game_asked_for(&opening_params(), &parsed).map(|made| {
                    made.map(|session| SESSION.with(|cell| *cell.borrow_mut() = Some(session)))
                })
            } else {
                None
            };
            with_session(|session| {
                let result = first.unwrap_or_else(|| crate::routes::new_game(session, &parsed));
                if result.is_ok() {
                    let paused = parsed["paused"]
                        .as_bool()
                        .unwrap_or_else(|| PAUSED.with(Cell::get));
                    PAUSED.with(|held| held.set(paused));
                    session.set_spectator_paused(paused);
                }
                let error = match result {
                    Ok(()) => Value::Null,
                    Err(error) => Value::String(error),
                };
                if state_unread(&parsed) {
                    return json!({"error": error});
                }
                let mut o = session.state();
                o["error"] = error;
                decorate_browser(&mut o);
                o
            })
        }

        // Only the uploaded-game half of the native route: the shim resolves a
        // named save out of `localStorage` and posts the game itself.
        ("POST", "/load") => with_session(|session| {
            let result = crate::routes::load_uploaded(session, parsed);
            let mut out = session.state();
            out["error"] = match result {
                Ok(()) => Value::Null,
                Err(error) => json!(error),
            };
            decorate_browser(&mut out);
            out
        }),

        _ => json!({"error": format!("{method} {path} is not served by the browser build")}),
    }
}

// ---------------------------------------------------------------------------
// The module's ABI.
//
// Strings cross in both directions as UTF-8 in linear memory. The caller
// allocates its request with `civvis_alloc`, hands over the pointer and byte
// length, and receives a pointer to a little-endian `u32` length followed by
// that many bytes of response — one allocation to read and one to free, with
// no bindings generator and so no third-party dependency in the crate.
// ---------------------------------------------------------------------------

/// Hand a buffer to the caller and forget it here.
///
/// Every pointer that crosses the boundary comes from a boxed slice, whose
/// allocation is exactly its length: a `Vec` may reserve more than it was
/// asked for, and freeing one through a length that is not its capacity is
/// undefined behaviour.
fn leak(bytes: Vec<u8>) -> *mut u8 {
    Box::into_raw(bytes.into_boxed_slice()).cast::<u8>()
}

/// Hand back `bytes` with its length in front, which is the shape every answer
/// crosses in: the caller reads a little-endian `u32`, then that many bytes,
/// then frees `4 + len`.
fn sized(bytes: Vec<u8>) -> *mut u8 {
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&bytes);
    leak(out)
}

/// Serialise `value` directly after a 4-byte length prefix so large frame
/// documents never allocate a second copy in linear memory.
///
/// `whole_map` is the tiles its `map` holds when the route wrote them out itself.
fn sized_json(
    value: &Value,
    whole_map: Option<&crate::obs::TileText>,
    hint: usize,
    record_state_len: bool,
) -> *mut u8 {
    let parts = PARTS.with(Cell::take);
    let want = hint.max(4096) + whole_map.map_or(0, |text| text.len());
    let slot_free = RESPONSE_OUT.with(Cell::get).is_none();
    let mut out = if slot_free {
        let mut buf = RESPONSE_BUF.with(|held| std::mem::take(&mut *held.borrow_mut()));
        buf.clear();
        if buf.capacity() < want {
            buf.reserve(want);
        }
        buf
    } else {
        Vec::with_capacity(want)
    };
    out.extend_from_slice(&[0u8; 4]);
    let written = crate::obs::write_document(&mut out, value, whole_map, &parts);
    if let Err(error) = written {
        out.truncate(4);
        let fallback = format!("{{\"error\":\"cannot serialise the answer: {error}\"}}");
        out.extend_from_slice(fallback.as_bytes());
    }
    let len = (out.len() - 4) as u32;
    out[..4].copy_from_slice(&len.to_le_bytes());
    if record_state_len {
        let next_hint = out
            .len()
            .saturating_add(out.len() >> 4)
            .clamp(4096, 2 * 1024 * 1024);
        LAST_STATE_JSON_LEN.with(|held| held.set(next_hint));
    }
    if slot_free && out.capacity() <= MAX_RETAINED_RESPONSE_CAP {
        let mut held = std::mem::ManuallyDrop::new(out);
        let ptr = held.as_mut_ptr();
        let cap = held.capacity();
        RESPONSE_OUT.with(|slot| slot.set(Some((ptr, cap))));
        ptr
    } else {
        leak(out)
    }
}

/// Reserve `len` zeroed bytes for the caller to write a request into.
#[no_mangle]
pub extern "C" fn civvis_alloc(len: usize) -> *mut u8 {
    leak(vec![0u8; len])
}

/// The message from the last panic, length-prefixed, or an empty answer if the
/// module has not died. Readable after the trap that produced it.
#[no_mangle]
pub extern "C" fn civvis_last_panic() -> *mut u8 {
    sized(LAST_PANIC.with(|held| held.borrow().clone()).into_bytes())
}

/// Record panics rather than losing them to an anonymous trap.
fn install_panic_hook() {
    if HOOKED.with(Cell::get) {
        return;
    }
    HOOKED.with(|hooked| hooked.set(true));
    std::panic::set_hook(Box::new(|info| {
        // `to_string` carries both the payload and the source location, which
        // together are usually the whole diagnosis.
        LAST_PANIC.with(|held| *held.borrow_mut() = info.to_string());
    }));
}

/// Release a buffer obtained from [`civvis_alloc`] or [`civvis_request`].
///
/// # Safety
/// `ptr` must be a pointer this module returned, with the exact `len` it was
/// created with, and must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn civvis_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let reclaimed = RESPONSE_OUT.with(|slot| match slot.get() {
            Some((out_ptr, cap)) if out_ptr == ptr => {
                slot.set(None);
                Some(cap)
            }
            _ => None,
        });
        if let Some(cap) = reclaimed {
            // Reclaim the scratch Vec with zero length and its original
            // capacity so the next `sized_json` reuses the backing buffer.
            let buf = Vec::from_raw_parts(ptr, 0, cap);
            RESPONSE_BUF.with(|held| *held.borrow_mut() = buf);
            return;
        }
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}

/// Answer one request.
///
/// The request is UTF-8 JSON — `{"method": "...", "path": "...", "body": "..."}`
/// — and the answer is a length-prefixed UTF-8 JSON buffer the caller frees.
///
/// # Safety
/// `ptr` must point to `len` initialised bytes from [`civvis_alloc`]; this
/// call takes ownership of them.
#[no_mangle]
pub unsafe extern "C" fn civvis_request(ptr: *mut u8, len: usize) -> *mut u8 {
    install_panic_hook();
    let held = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    let answer = {
        let mut env: WasmRequestEnvelope<'_> = serde_json::from_slice(&held).unwrap_or_default();
        // Only the first request to need a world reads this; every later one is
        // answered by the session that request created.
        if let Some(seed) = env.seed.filter(|seed| *seed != 0) {
            OPENING_SEED.with(|held| held.set(seed));
        }
        let method = env.method.as_deref().unwrap_or("GET");
        let target = env.path.as_deref().unwrap_or("/");
        let path = request_path(target);
        let is_state = path == "/state";
        let hint = match path {
            "/state" => LAST_STATE_JSON_LEN.with(Cell::get),
            "/rules" | "/pedia" | "/gene-program" => 65_536,
            _ => 4_096,
        };
        // For large uploaded payloads (e.g. `POST /load`), release `held`
        // before parsing `body` into `Value` so both copies do not sit in Wasm
        // linear memory simultaneously. For normal `/state` and `/step` frames,
        // `env` borrows zero-copy `&str` slices straight out of `held`.
        if env.body.as_ref().is_some_and(|b| b.len() > 65_536) {
            let method_owned = method.to_string();
            let target_owned = target.to_string();
            let body_owned = env.body.take().map(|b| b.into_owned()).unwrap_or_default();
            drop(env);
            drop(held);
            let out = route(&method_owned, &target_owned, &body_owned);
            drop(body_owned);
            return finish_wasm_response(out, hint, is_state);
        }
        let body = env.body.as_deref().unwrap_or("");
        let out = route(method, target, body);
        (out, hint, is_state)
    };
    drop(held);
    finish_wasm_response(answer.0, answer.1, answer.2)
}

fn finish_wasm_response(answer: Value, hint: usize, is_state: bool) -> *mut u8 {
    if let Some(mut text) = SAVED_GAME.with(Cell::take) {
        let len = (text.len() - 4) as u32;
        text[..4].copy_from_slice(&len.to_le_bytes());
        return leak(text);
    }
    let whole_map = WHOLE_MAP.with(Cell::take);
    sized_json(&answer, whole_map.as_ref(), hint, is_state)
}

// The opening world's own contract — that it is six majors on a Continents
// planet, sized by the shipped table — is tested natively on `stock_opening_params`
// in the parent module, where the suite actually runs; a `#[cfg(test)]`
// module here would only ever be compiled for a target whose tests nobody
// executes.
