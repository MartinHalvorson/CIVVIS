//! The socket server's routes.
//!
//! [`handle`] takes one connection from its request to its answer. [`answer`]
//! is the list of routes, one line each; a route with work of its own is a
//! function below it. What both front ends answer alike is in
//! `crate::routes`, and the published build's list is in `wasm.rs`:
//! `server/tests.rs` holds the two, and the shim that chooses which of the
//! page's requests reach an engine, to one another by reading their text, and
//! so does `tests/protocol_parity.rs`. So a route is written whole, its method
//! and its path, in this one list.
//!
//! No answer is sent while the world is locked. A route takes the lock, makes
//! its JSON and lets go; `ask` and `ask_in_full` do that for the routes that
//! are one question.

use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::SystemTime;

use serde_json::{json, Value};

use super::files::{file, index_html};
use super::http::{
    control_request_line, page_of_the_site, request_path, respond, respond_elsewhere, respond_json,
    viewer_path, Request,
};
use super::{
    decorate, held_frame, list_saves, lock_or_recover, machine_metrics_json, panes,
    process_identity, prune_autosaves, query_value, runtime_artifact_bytes, runtime_artifact_kind,
    runtime_built_at, runtime_commit, runtime_commit_time, save_path, spectator_frame,
    valid_between_game_countdown_ms, write_save, Session, Shared, SpectatorFrame, SAVE_DIR,
};
use crate::game::Game;
use crate::{civ6, routes};

/// Answer the request on one connection.
pub(super) fn handle(stream: &mut TcpStream, sh: &Shared) {
    let Some(mut request) = Request::read(stream) else {
        return;
    };
    let path = request_path(request.target.as_str());
    // One half of a split screen has a session of its own; the requests that
    // concern a world are answered from it and go no further.
    if let Some(pane) = panes::named(request.target.as_str(), request.sender.referer.as_deref()) {
        let asked = panes::Asked {
            method: request.method.as_str(),
            path,
            target: request.target.as_str(),
            parsed: &request.body,
        };
        if let Some(answer) = panes::socket::route(sh, pane, &asked) {
            respond_json(stream, &answer);
            return;
        }
    }
    if let Some(line) = control_request_line(
        request.method.as_str(),
        path,
        &request.sender,
        &request.body,
        SystemTime::now(),
    ) {
        eprintln!("{line}");
    }
    if let Err(error) = crate::protocol::validate_request(&request.body) {
        respond_json(stream, &json!({"error": error}));
        return;
    }
    if request.method == "GET" {
        if viewer_path(path) {
            respond(stream, "200 OK", "text/html; charset=utf-8", &index_html());
            return;
        }
        if let Some((kind, bytes)) = file(path) {
            respond(stream, "200 OK", kind, &bytes);
            return;
        }
        if let Some(address) = page_of_the_site(path) {
            respond_elsewhere(stream, &address);
            return;
        }
    }
    match (request.method.as_str(), path) {
        // The two that are not JSON made first and sent after.
        ("GET", "/state") => send_state(stream, sh, request.target.as_str()),
        ("GET", "/save") => {
            respond(stream, "200 OK", "application/json", &save_of(sh));
        }
        _ => match answer(
            sh,
            request.method.as_str(),
            request.target.as_str(),
            &mut request.body,
        ) {
            Some(answer) => {
                respond_json(stream, &answer);
            }
            None => {
                respond(
                    stream,
                    "404 Not Found",
                    "application/json",
                    br#"{"error":"not found"}"#,
                );
            }
        },
    }
}

/// What every other route says, or `None` for one there is not.
fn answer(sh: &Shared, method: &str, target: &str, body: &mut Value) -> Option<Value> {
    Some(match (method, request_path(target)) {
        // The process and the machine it is on.
        ("GET", "/runtime") => runtime(sh),
        ("GET", "/status") => status(sh),
        // The panel polls this independently of the game state: sampling the
        // host must never make a viewer serialize its whole map just to decide
        // whether to prefer a lighter display treatment.
        ("GET", "/machine-metrics") => machine_metrics_json(),
        ("GET", "/gene-program") => routes::gene_program(&armed_live_treatments()),
        // The rules, and what the world in play makes of them.
        ("GET", "/rules") => ask(sh, |session| routes::rules(session, true)),
        // Generated from the ruleset in play, mods included, so the GUI
        // reference never disagrees with the game it is attached to.
        ("GET", "/pedia") => ask(sh, |session| routes::pedia(session)),
        ("GET", "/policy-effects") => policy_effects(sh),
        ("GET", "/adjacency") => adjacency(sh, target),
        ("GET", "/map-search-buildings") => {
            ask(sh, |session| routes::map_search_buildings(session))
        }
        ("GET", "/stat-sources") => ask(sh, |session| routes::stat_sources(session, target)),
        ("GET", "/reasoning") => ask(sh, |session| routes::reasoning(session, target)),
        // What one unit affords, asked one unit at a time because the
        // observation cannot afford to carry it for all of them. The viewer
        // points at somebody else's unit and gets the two things standing
        // there decides: how far it could move this turn, and what it sees.
        ("POST", "/intel") => ask(sh, |session| routes::intel(session, body)),
        // What a blow would do, read before it is struck.
        ("POST", "/forecast") => ask(sh, |session| routes::forecast(session, body)),
        // What a city sells that the seat has not the Gold or Faith for yet.
        ("POST", "/shop") => ask(sh, |session| routes::shop(session, body)),
        // Where a unit would step next on its way somewhere far. `path_to`
        // only searches this turn's movement, so a click on a distant tile is
        // "unreachable" and the client has no way to offer Civ 6's "go there".
        // `route_step` is the router the AI already uses: it plans across
        // future turns, around mountains, coastlines and choke points, and
        // returns the first step. When that router has nothing — a column
        // packed into a defile, where the only way forward holds one of our
        // own units — the answer is a whole walk across it instead, see
        // `Game::pass_through_destination` and `docs/MOVEMENT.md`. Read-only
        // either way: the client sends `move_to` for whatever it is given,
        // which is the one action that may cross, so the engine remains the
        // authority on whether the walk is legal now.
        ("POST", "/route") => ask(sh, |session| routes::route_step(session, body)),
        // Playing.
        ("POST", "/action") => action(sh, body),
        // Units under standing orders walk as far as this turn lets them, by the
        // same steps, and the page is answered once.
        ("POST", "/travel") => ask(sh, |session| routes::travel(session, body, Session::state)),
        // The played seat's yield focus for one of its cities.
        ("POST", "/city-focus") => ask(sh, |session| routes::city_focus(session, body)),
        // A citizen of the played seat placed on a tile by hand.
        ("POST", "/city-citizen") => ask(sh, |session| routes::city_citizen(session, body)),
        ("POST", "/autoplay") => autoplay(sh, body),
        ("POST", "/debug") => debug(sh, body),
        // Watching.
        ("POST", "/pace") => pace(sh, body),
        ("POST", "/step") => step(sh, body),
        ("POST", "/seek") => seek(sh, body),
        ("POST", "/play-on") => play_on(sh, body),
        ("POST", "/view") => ask(sh, |session| routes::view(session, body)),
        ("POST", "/fog-honest") => ask_in_full(sh, |session| routes::fog_honest(session, body)),
        ("POST", "/chaos") => ask_in_full(sh, |session| routes::chaos(session, body)),
        ("POST", "/spectator-status") => ask(sh, |session| routes::spectator_status(session, body)),
        // Saves, and the next world.
        // The saves this process can see, newest turn first.
        ("GET", "/saves") => json!({"saves": list_saves()}),
        ("POST", "/save") => save_by_name(sh, body),
        // Restore a game: `{"name": "…"}` for one of this process's saves, or
        // `{"game": {…}}` for a save the player uploaded from somewhere else.
        // The AIs' transient plans are rebuilt; the serialized game keeps the
        // authoritative RNG and world state.
        ("POST", "/load") => match body["name"].as_str().map(str::to_string) {
            Some(name) => load_by_name(sh, &name),
            None => load_uploaded(sh, std::mem::take(body)),
        },
        ("POST", "/new") => new_game(sh, body),
        ("POST", "/next-game-settings") => next_game_settings(sh, body),
        ("POST", "/supervisor-new") => supervisor_new(sh, body),
        // The real game of Civilization VI.
        ("GET", "/civ6") => civ6_host(),
        ("POST", "/civ6/start") => start_civ6(body),
        // The operator's Pause / Resume for the live Civilization VI game this
        // page mirrors (`tools/civ6_control/live_pause.py`). Answered without
        // the simulation lock: the mirror's own world is not what it touches,
        // and the button must answer while a frame is being published.
        ("GET", "/live-pause") => civ6::live_pause_status(),
        ("POST", "/live-pause") => live_pause(body),
        ("POST", "/live-new-game") => live_new_game(body),
        _ => return None,
    })
}

/// Ask the world one thing, and let go of it before the answer is sent.
fn ask(sh: &Shared, question: impl FnOnce(&mut Session) -> Value) -> Value {
    let mut session = lock_or_recover(&sh.session);
    question(&mut session)
}

/// [`ask`] for a route that answers with the whole state: `decorate` adds what
/// a state carries from beside the world, once the world is free again.
fn ask_in_full(sh: &Shared, question: impl FnOnce(&mut Session) -> Value) -> Value {
    let mut out = ask(sh, question);
    decorate(&mut out, sh);
    out
}

/// The `error` a page reads off an answer: `null` when there was none.
fn error_of(result: Result<(), String>) -> Value {
    match result {
        Ok(()) => Value::Null,
        Err(error) => Value::String(error),
    }
}

/// A lock-free identity probe for supervised process handoffs. The
/// browser used to fetch the multi-megabyte `/state` document here and
/// could queue behind an AI step for its entire three-second timeout.
fn runtime(sh: &Shared) -> Value {
    json!({
        "server_instance": process_identity(),
        "seed": sh.current_seed.load(Ordering::Relaxed),
        "commit": runtime_commit("unknown"),
        "commit_time": runtime_commit_time(),
        "built_at": runtime_built_at(),
        "artifact_bytes": runtime_artifact_bytes(),
        "artifact_kind": runtime_artifact_kind(),
        // The setup queue is beside the simulation lock too. The
        // supervisor needs the viewer's latest choice even when
        // an AI turn is making the full `/state` response wait.
        "next_game_settings": sh.staged_next_game_settings(),
        // The supervisor's only view of a restart used to be
        // `/state`, which is exactly what a long AI turn makes
        // unavailable. This probe takes no lock the simulation
        // holds, so a restart is seen while the turn runs.
        "supervisor_request": sh.pending_new_game_request(),
    })
}

/// Everything a supervisor needs to know - is there a game, is it over -
/// without building the whole observation. /state runs close to a
/// megabyte of JSON on a standard map, and something polling it every
/// few seconds to read one field spends the server's time on rendering
/// a view nobody looks at.
fn status(sh: &Shared) -> Value {
    let (frames_missed, frames_painted, viewers, autoplay_turns) = sh.frame_audit();
    let session = lock_or_recover(&sh.session);
    let game = &session.game;
    json!({
        "turn": game.turn,
        "winner": game.winner,
        "finished": game.is_finished(),
        "draw": game.is_draw(),
        "victory_type": game.victory_type,
        // How that result is denoted, so a supervisor reading the
        // cheap endpoint can report a Mercy Rule ending by the
        // lane it ended on rather than by the bare word. Same
        // field, same meaning, as the one `/state` publishes.
        "victory_label": game.victory_label(),
        "spectate": session.params.spectate,
        // Everything the spectator supervisor's poll loop reads,
        // so watching for progress costs this small document
        // instead of a multi-megabyte /state observation that
        // also queues behind the simulation lock for longer.
        "seed": game.seed,
        "current": game.current,
        "spectator_paused": session.spectator_paused,
        "server_instance": process_identity(),
        "decided": game.decided,
        // Published frames no viewer ever drew. At Blitz and
        // slower this counts player turns, not only round turns.
        "frames_missed": frames_missed,
        // The last turn a viewer reported drawing; null when
        // nobody is watching, which is why zero misses on its own
        // is not yet good news.
        "frames_painted": frames_painted.map(|frame| frame.turn),
        "frames_painted_sequence": frames_painted.map(|frame| frame.sequence),
        "frame_sequence": sh.frame_sequence.load(Ordering::Relaxed),
        // How many pages that promise is being kept to. Each is
        // waited for separately, so this is also the number of
        // paints a turn now costs before the next one starts.
        "viewers": viewers,
        // Turns `POST /autoplay` has simulated. A human game is
        // not stepped by the exhibition loop and its page sends no
        // painted acknowledgements, so auto-play contributes
        // nothing to `frames_painted` and used to contribute
        // nothing to `frames_missed` either — it could drop nine
        // turns in ten and still read clean. This is the count
        // those misses are out of: zero here means auto-play was
        // never pressed, not that it behaved.
        "autoplay_turns": autoplay_turns,
        // Which code is actually playing. A binary swap only
        // happens between games, so a running server is always
        // somewhat behind origin/main and there was no way to see
        // by how much - "is it running old code" could only be
        // guessed at from file timestamps. The supervisor passes
        // it when it launches the promoted binary; an unstamped
        // build reports unknown.
        "commit": runtime_commit("unknown"),
        "commit_time": runtime_commit_time(),
        "built_at": runtime_built_at(),
    })
}

/// The world as the page draws it, for a page that paints and for anybody else.
fn send_state(stream: &mut TcpStream, sh: &Shared, target: &str) {
    // A Planet world is a globe, and a client cannot draw one from tile
    // coordinates alone. It asks for the sphere's geometry the first
    // time it sees one; the ordinary poll never carries it.
    let wants_planet = query_value(target, "planet") == Some("1");
    // Only a page that paints frames holds the simulation to a turn.
    // The keeper's refresh check reads `/state` too, as does any
    // curl, and a poller that draws nothing must not drag the
    // exhibition down to its own cadence. A viewer identifies itself
    // by reporting the turn it last painted; everyone else reads the
    // same state and is not counted.
    let painting_viewer = query_value(target, "painted");
    // Which page is asking. Every viewer is owed every turn, so they
    // are counted and waited for one at a time; a page that names
    // itself gets a seat of its own, and one too old to know to (a tab
    // open across a binary swap) shares the unnamed seat, which is the
    // single-cursor behaviour it was written against.
    let viewer = query_value(target, "viewer").unwrap_or("").to_string();
    // The frame the page's own tile array is built from, which is not
    // the frame it painted: a state can arrive, patch the tiles and
    // still fail to draw. It names its world as well as its turn — a
    // page holding turn 5 of the world before this one must not be
    // handed a patch against turn 5 of this one.
    let have = query_value(target, "have").and_then(held_frame);
    // A first snapshot and the start of an automatic step are atomic
    // with respect to one another. Holding this only for a page that
    // reports it has painted nothing yet avoids blocking ordinary
    // long polls and full-map resyncs: those must reach the server
    // carrying the painted acknowledgement that releases it.
    let _first_frame = if painting_viewer == Some("") && have.is_none() {
        Some(lock_or_recover(&sh.simulation_frame_gate))
    } else {
        None
    };
    if let Some(reported) = painting_viewer {
        sh.note_viewer_request(&viewer, painted_frame(target, reported));
    }
    // A page that says what it holds is asking for the next turn, not
    // this one again, so it waits here instead of spinning on a clock
    // of its own. A reader that names nothing is answered at once.
    sh.wait_for_next_turn(have);
    // A page watching the AI reason says which thought it last holds,
    // and gets what has been recorded since. Absent, nothing is sent:
    // the keeper's refresh probe and any curl read `/state` too, and
    // none of them are reading the reasoning log.
    let wants_reasoning =
        query_value(target, "think").map(|cursor| cursor.parse::<u64>().unwrap_or(0));
    let (mut o, frame) = {
        let mut session = lock_or_recover(&sh.session);
        let frame = spectator_frame(&session.game, sh.frame_sequence.load(Ordering::Relaxed));
        let mut observed = session.state();
        session.add_unit_paths(target, &mut observed);
        observed["frame_sequence"] = json!(frame.sequence);
        if wants_planet {
            if let Some(geometry) = crate::obs::planet_geometry(&session.game) {
                observed["map"]["planet"] = geometry;
            }
        }
        if let Some(cursor) = wants_reasoning {
            observed["ai_reasoning"] = session.reasoning_json(cursor);
        }
        (observed, frame)
    };
    decorate(&mut o, sh);
    if painting_viewer.is_some() {
        sh.deliver_tiles(&viewer, frame, have, &mut o);
    }
    if respond_json(stream, &o) && painting_viewer.is_some() {
        // Remember which exact snapshot this page is allowed to
        // acknowledge. Delivery does not release the stepper: only
        // the page's next request, after its synchronous map + HUD +
        // victory-tracker render completes, can do that.
        sh.note_frame_delivered(&viewer, frame);
    }
}

/// The frame a page says it last painted (`painted` is the turn it `reported`,
/// with the frame's `world`, `finished` and `frame`), or `None` for a page that
/// has painted nothing yet.
pub(super) fn painted_frame(target: &str, reported: &str) -> Option<SpectatorFrame> {
    Some(SpectatorFrame {
        seed: query_value(target, "world")?.parse().ok()?,
        turn: reported.parse().ok()?,
        finished: match query_value(target, "finished") {
            Some("0") | None => false,
            Some("1") => true,
            Some(_) => return None,
        },
        sequence: query_value(target, "frame")?.parse().ok()?,
    })
}

fn pace(sh: &Shared, body: &Value) -> Value {
    if let Some(v) = body["ms"].as_u64() {
        // 0 is the unlimited pace; anything else is a turn budget.
        sh.pace_ms.store(v.min(60_000), Ordering::Relaxed);
        // Measured again at the new pace.
        sh.turn_us.store(0, Ordering::Relaxed);
        // On the live mirror the pace is the Civilization VI game's.
        if civ6::live_pause_control() {
            if let Err(error) = civ6::set_live_pace(v) {
                eprintln!("[live pace] {error}");
            }
        }
    }
    if let Some(value) = body["between_game_countdown_ms"]
        .as_u64()
        .filter(|value| valid_between_game_countdown_ms(*value).is_some())
    {
        let before = sh.between_game_countdown_ms.swap(value, Ordering::Relaxed);
        // Changed while a result is being held: the new length is
        // counted from now. The stepper reads the flag on its next
        // pass and moves the hold's start.
        if before != value && sh.restart_in.load(Ordering::Relaxed) != u64::MAX {
            sh.finale_rearm.store(true, Ordering::Relaxed);
        }
    }
    if let Some(on) = body["always_play_on"].as_bool() {
        sh.always_play_on.store(on, Ordering::Relaxed);
    }
    if let Some(v) = body["paused"].as_bool() {
        sh.paused.store(v, Ordering::Relaxed);
    }
    ask_in_full(sh, |session| routes::pace(session, body))
}

/// The world in play as a save file.
fn save_of(sh: &Shared) -> Vec<u8> {
    let session = lock_or_recover(&sh.session);
    let mut save = Vec::new();
    if !routes::save(&session, &mut save) {
        save = b"null".to_vec();
    }
    save
}

/// The district adjacency calculator over the live game: every
/// buildable district for a city's civilization, every legal plot,
/// what each would earn there and the ledger saying why — foundations
/// counted as the districts they will become. A planning read for
/// spectator tools and the Civ 6 bridge's site advisor; read-only.
/// `?city=<id>` narrows to one city, the default is every city.
fn adjacency(sh: &Shared, target: &str) -> Value {
    let only: Option<u32> = query_value(target, "city").and_then(|city| city.parse().ok());
    let session = lock_or_recover(&sh.session);
    let cities: Vec<Value> = session
        .game
        .cities
        .iter()
        .filter(|(cid, _)| only.is_none_or(|wanted| wanted == **cid))
        .map(|(cid, city)| {
            json!({
                "id": cid,
                "name": city.name,
                "owner": city.owner,
                "forecasts": session.game.district_adjacency_calculator(*cid),
            })
        })
        .collect();
    json!({"cities": cities})
}

/// Name a save and it is written to disk; the browser can then offer
/// it back later instead of asking the player to keep a JSON file.
fn save_by_name(sh: &Shared, body: &Value) -> Value {
    let name = body["name"].as_str().unwrap_or("");
    let Some(path) = save_path(name) else {
        return json!({"error": "a save name is letters, digits, - and _"});
    };
    let session = lock_or_recover(&sh.session);
    match write_save(&session, &path) {
        Ok(()) => json!({"error": Value::Null, "name": name, "turn": session.game.turn}),
        Err(error) => json!({"error": format!("cannot write {name}: {error}")}),
    }
}

/// `/load` with a save the player uploaded, and with each turn of a live game
/// of Civilization VI (`tools/follow.py`).
fn load_uploaded(sh: &Shared, body: Value) -> Value {
    let mut session = lock_or_recover(&sh.session);
    let result = routes::load_uploaded(&mut session, body);
    let loaded = result.is_ok().then(|| {
        adopt_loaded(sh, &mut session);
        spectator_frame(&session.game, sh.frame_sequence.load(Ordering::Relaxed))
    });
    let mut out = session.state();
    out["error"] = error_of(result);
    drop(session);
    // ★ Ring the bell. This is how the live mirror publishes every
    // Civilization VI turn (`tools/follow.py`), and it never woke
    // the pages parked in `wait_for_next_turn`: they saw the new
    // turn only when their one-second cap ran out, 0.55 s late on
    // the median (live, 10-31), while the Firaxis game waited on
    // the page painting it (`tools/civ6_control/mirror_sync.py`).
    if let Some(frame) = loaded {
        sh.note_turn_ready(frame);
    }
    decorate(&mut out, sh);
    out
}

/// `/load` with the name of a save on this process's disk. One that cannot be
/// read leaves the world that is in play, and says why.
fn load_by_name(sh: &Shared, name: &str) -> Value {
    let read = read_save(name);
    ask_in_full(sh, |session| {
        let result = read.map(|saved| {
            let params = session.params.clone();
            *session = Session::from_save(params, saved);
            adopt_loaded(sh, session);
        });
        let mut out = session.state();
        out["error"] = error_of(result);
        out
    })
}

/// The game in one of this process's saves.
fn read_save(name: &str) -> Result<crate::protocol::Saved, String> {
    let saved = save_path(name)
        .ok_or_else(|| "a save name is letters, digits, - and _".to_string())
        .and_then(|path| {
            std::fs::read(&path).map_err(|error| format!("cannot read {name}: {error}"))
        })
        .and_then(|raw| {
            serde_json::from_slice::<Value>(&raw)
                .map_err(|error| format!("{name} is not JSON: {error}"))
        })
        .and_then(crate::protocol::saved_from)
        .map_err(|error| format!("{name} is not a save: {error}"))?;
    // A save records the mods it was played under. Loading it
    // under a different set silently changes the rules
    // mid-game, so refuse rather than pretend otherwise.
    let active = crate::mods::active_names();
    if saved.game.mods != active {
        return Err(format!(
            "that save was played with mods {:?}, this server has {:?}",
            saved.game.mods, active
        ));
    }
    Ok(saved)
}

/// What this server keeps beside the world, for the world that was just loaded.
fn adopt_loaded(sh: &Shared, session: &mut Session) {
    sh.current_seed.store(session.game.seed, Ordering::Relaxed);
    sh.adopt_live_params(&session.params);
    if let Some(queued) = session.take_resumed_next_game_params() {
        *lock_or_recover(&sh.next_game_params) = Some(queued);
    }
}

fn new_game(sh: &Shared, body: &Value) -> Value {
    ask_in_full(sh, |session| {
        let result = routes::new_game(session, body);
        if result.is_ok() {
            sh.current_seed.store(session.game.seed, Ordering::Relaxed);
            sh.adopt_live_params(&session.params);
            let paused = body["paused"]
                .as_bool()
                .unwrap_or_else(|| sh.paused.load(Ordering::Relaxed));
            sh.paused.store(paused, Ordering::Relaxed);
            session.set_spectator_paused(paused);
        }
        let mut out = session.state();
        out["error"] = error_of(result);
        out
    })
}

fn next_game_settings(sh: &Shared, body: &Value) -> Value {
    // No session lock, for the same reason `/supervisor-new` has none:
    // every `change` on the setup panel comes through here, and the
    // restart that follows waits for this write to land.
    sh.stage_next_game_settings(body);
    json!({"ok": true, "next_game_settings": sh.staged_next_game_settings()})
}

fn supervisor_new(sh: &Shared, body: &Value) -> Value {
    // Answered without the simulation lock, and answered *small*. The
    // page reads only `error` from this, and building a full
    // observation for it would put the one control that escapes a
    // wedged turn right back behind that turn.
    let result = sh.request_supervised_new_game(body);
    json!({
        "error": error_of(result),
        "server_instance": process_identity(),
        "supervisor_request": sh.pending_new_game_request(),
    })
}

/// The last `/policy-effects` answer and the empire it read (see
/// [`policy_effects_key`]). Every viewer polls the same empire, so one sweep a
/// change serves them all.
static POLICY_EFFECTS_MEMO: Mutex<Option<(String, Value)>> = Mutex::new(None);

/// What a policy ledger depends on closely enough to be re-read when it
/// moves: the world, the turn, the seat, its deck and government, and the
/// size of the empire the cards act on.
fn policy_effects_key(game: &Game, pid: usize) -> String {
    let Some(player) = game.players.get(pid) else {
        return format!("{}:{}:none", game.seed, game.turn);
    };
    let cities = game.player_city_ids(pid);
    let population: i64 = cities.iter().map(|cid| game.cities[cid].pop as i64).sum();
    let queued: Vec<String> = cities
        .iter()
        .map(|cid| format!("{:?}", game.cities[cid].queue.first()))
        .collect();
    format!(
        "{}:{}:{}:{:?}:{:?}:{}:{}:{}:{}",
        game.seed,
        game.turn,
        pid,
        player.policies,
        player.government,
        cities.len(),
        population,
        game.player_unit_ids(pid).len(),
        queued.join(",")
    )
}

fn policy_effects(sh: &Shared) -> Value {
    // A counterfactual sweep per slotted card is too slow to hold the
    // simulation lock for, so it runs on a branch cloned under the
    // lock, and is remembered until the empire it read changes.
    let session = lock_or_recover(&sh.session);
    let pid = session.empire_seat();
    let key = policy_effects_key(&session.game, pid);
    let remembered = lock_or_recover(&POLICY_EFFECTS_MEMO)
        .as_ref()
        .filter(|(held, _)| *held == key)
        .map(|(_, answer)| answer.clone());
    if let Some(answer) = remembered {
        return answer;
    }
    let branch = session.game.speculative_clone();
    drop(session);
    let turn = branch.turn;
    let answer = routes::policy_effects_answer(turn, pid, &branch.into_policy_ledger(pid));
    *lock_or_recover(&POLICY_EFFECTS_MEMO) = Some((key, answer.clone()));
    answer
}

/// The ledger-held gene tags an operator's live verification arm forces on,
/// for `/gene-program`'s `armed` list: `CIVVIS_WITH` when exported — the same
/// deliberate override the game supervisor honours — otherwise the force
/// file the supervisor resolves before every batch. Display-grade on purpose:
/// the panel reports what the live seat is armed with on this machine, while
/// the supervisor remains the validator of the batch it actually launches,
/// and `routes::gene_program` drops any tag the ledger could not legally
/// seat. The browser build has no machine to read, so its list is empty.
fn armed_live_treatments() -> Vec<String> {
    let exported = std::env::var("CIVVIS_WITH")
        .ok()
        .filter(|list| !list.trim().is_empty());
    let raw = exported.or_else(|| {
        let path = std::env::var("CIVVIS_WITH_FILE")
            .ok()
            .filter(|path| !path.trim().is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{}/.civvis-live-force-on",
                    std::env::var("HOME").unwrap_or_default()
                )
            });
        std::fs::read_to_string(path).ok()
    });
    raw.map(|list| {
        list.split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

fn action(sh: &Shared, body: &Value) -> Value {
    let mut session = lock_or_recover(&sh.session);
    let spectating = session.params.spectate;
    let outcome = routes::action(&mut session, body, Session::state);
    let autosave = outcome.autosave_due(spectating);
    let mut out = outcome.out;
    // Civ 6 autosaves at the top of every turn, and the reason is the
    // same here: a single-player game that only exists in one
    // process's memory is one crash away from never having happened.
    // Spectated games are the supervisor's business, not this.
    if autosave {
        let turn = session.game.turn;
        let path = std::path::Path::new(SAVE_DIR).join(format!("autosave-t{turn}.save.json"));
        if write_save(&session, &path).is_ok() {
            prune_autosaves(std::path::Path::new(SAVE_DIR));
            out["autosaved"] = json!(turn);
        }
    }
    out
}

/// Hand your seat to one of our agents for a stretch of turns. `turns`
/// is a count or the string "all"; `strategy` names who plays, and is
/// remembered on the seat so a run continued in chunks stays one agent.
fn autoplay(sh: &Shared, body: &Value) -> Value {
    let mut session = lock_or_recover(&sh.session);
    let identity = Some(process_identity());
    let outcome = match routes::autoplay(&mut session, body, identity, Session::state) {
        Ok(outcome) => outcome,
        Err(error) => return error,
    };
    drop(session);
    // One response carries one state, so every turn in this batch past
    // the first was played where nobody could see it. Recorded after
    // the session lock is released, and only on the path that actually
    // simulated: the retry arm above answers from
    // `last_autoplay_request` without playing anything, and counting
    // there would charge a dropped response twice.
    if !outcome.replayed {
        lock_or_recover(&sh.frame_delivery).turns_simulated_without_a_frame(outcome.played);
    }
    let mut out = outcome.out;
    decorate(&mut out, sh);
    out
}

/// One debugger operation on a played game: walk its marked turns,
/// undo an action, step a turn to a breakpoint, lend layers of the
/// seat to its agent (`server/debugger.rs`).
fn debug(sh: &Shared, body: &Value) -> Value {
    // Closing a split is the main session's word, but it is the
    // panes that answer it: the half that is kept takes its place.
    if let Some(pane) = panes::adopts(body) {
        return panes::socket::adopt(sh, pane);
    }
    ask_in_full(sh, |session| routes::debug(session, body))
}

fn step(sh: &Shared, body: &Value) -> Value {
    let mut session = lock_or_recover(&sh.session);
    let outcome = routes::step(&mut session, body);
    let completed_frame = outcome.advanced.then(|| {
        let sequence = sh.frame_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        spectator_frame(&session.game, sequence)
    });
    drop(session);
    if let Some(frame) = completed_frame {
        sh.note_turn_ready(frame);
    }
    let mut out = outcome.out;
    decorate(&mut out, sh);
    out
}

/// Take the watched world back, or move it on, to another turn.
fn seek(sh: &Shared, body: &Value) -> Value {
    let mut session = lock_or_recover(&sh.session);
    let (out, moved) = routes::seek(&mut session, body);
    if !moved {
        return out;
    }
    if !session.game.is_finished() {
        // Taken back from its result, the world is not waiting to be replaced.
        sh.restart_in.store(u64::MAX, Ordering::Relaxed);
    }
    let sequence = sh.frame_sequence.fetch_add(1, Ordering::Relaxed) + 1;
    let frame = spectator_frame(&session.game, sequence);
    // Nobody will paint the frame the stepper may be waiting on.
    sh.world_epoch.fetch_add(1, Ordering::Relaxed);
    sh.frame_painted.notify_all();
    drop(session);
    sh.note_turn_ready(frame);
    out
}

/// Carry the decided world on instead of retiring it. `paused` is part
/// of the same transition: the frame gate makes "look around" clear the
/// winner and stop the stepper atomically, rather than racing a second
/// request to /pace against the first continued turn.
fn play_on(sh: &Shared, body: &Value) -> Value {
    let simulation_frame_gate = lock_or_recover(&sh.simulation_frame_gate);
    let mut session = lock_or_recover(&sh.session);
    let outcome = match routes::play_on(&mut session, body) {
        Ok(outcome) => outcome,
        Err(error) => return error,
    };
    if outcome.played_on {
        if let Some(paused) = outcome.requested_pause {
            sh.paused.store(paused, Ordering::Relaxed);
        }
        // Clear this before taking the response snapshot, so it can
        // never promise both a paused continuation and a new world.
        sh.restart_in.store(u64::MAX, Ordering::Relaxed);
    }
    drop(session);
    drop(simulation_frame_gate);
    let mut out = outcome.out;
    decorate(&mut out, sh);
    out
}

/// What this computer can do about the Civilization VI mode, and what a
/// run it can see is doing. Answered without the simulation lock: it is
/// a question about the machine and another game's files, and a page
/// watching a simulation must be able to ask it between turns.
///
/// The verification-only mode is available on every computer and
/// refused on the ones that cannot run it, so this always answers. A
/// silent no is what made a dead Steam client cost eleven ladder
/// attempts.
fn civ6_host() -> Value {
    let host = civ6::Host::probe();
    json!({
        "ready": host.ready(),
        "install": host.install,
        "controller": host.controller,
        "blocked": host.blocked,
        "holder": host.holder,
        "run": host.run,
    })
}

/// Start a real game of Civilization VI with the lobby's settings.
///
/// The reply is a receipt, not a game: bringing the other game up takes
/// about three minutes on this install, and the run outlives both this
/// request and the page that made it. Progress is read back from
/// `GET /civ6`.
fn start_civ6(body: &Value) -> Value {
    let started = civ6::Request::from_settings(body).and_then(|request| {
        let tag = body["tag"]
            .as_str()
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| civ6::new_tag(SystemTime::now()));
        civ6::start(&request, &tag)
    });
    match started {
        Ok(run) => json!({"error": Value::Null, "started": run}),
        Err(error) => json!({"error": error, "started": Value::Null}),
    }
}

fn live_pause(body: &Value) -> Value {
    live_control(|| match body["paused"].as_bool() {
        Some(paused) => civ6::set_live_pause(paused, "civvis-page"),
        None => Err("send {\"paused\": true} or {\"paused\": false}".to_string()),
    })
}

/// The operator's New game for that same live game: Civilization VI's
/// own Retire through `civvis-games retire`, after which the lane's
/// supervisor starts the next game (`civ6::request_live_new_game`).
/// The page confirms first; a body must say so, so a stray POST to the
/// route cannot end a game.
fn live_new_game(body: &Value) -> Value {
    live_control(|| {
        if body["confirm"].as_bool() == Some(true) {
            civ6::request_live_new_game()
        } else {
            Err("send {\"confirm\": true} to end this game and start a new one".to_string())
        }
    })
}

/// Do what a button asks of the live game, if this page shows one, and answer
/// with where that game now stands.
fn live_control(press: impl FnOnce() -> Result<(), String>) -> Value {
    let asked = if civ6::live_pause_control() {
        press()
    } else {
        Err("this page is not showing a live Civilization VI game".to_string())
    };
    let mut answer = civ6::live_pause_status();
    answer["error"] = error_of(asked);
    answer
}
