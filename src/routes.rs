//! The route handlers both front ends serve, written once.
//!
//! Distinct from `protocol.rs`, which owns the versioning envelope that
//! wraps these answers. This module is the answers themselves.
//!
//! # Why this module exists
//!
//! `server.rs` (native) and `wasm.rs` (civvis.ai) each hand-implemented the
//! same protocol. The shared module now owns the game-side behavior for the
//! common read and control routes, while each dispatcher retains only its
//! transport concerns. Two copies of a rule is two chances to change one of
//! them, and the intentional boundary is explicit: `/next-game` exists only
//! in wasm, `/adjacency` and `/saves` only in native.
//!
//! The roadmap files that as a viewer bug — "panels that read native-only state
//! are silently dead on civvis.ai" — but it is a protocol-duplication bug, and
//! it will keep producing viewer bugs for as long as the shared half is written
//! twice.
//!
//! # What belongs here
//!
//! The part of a route that is a rule about the game: read the request, ask the
//! `Session`, shape the answer. What does NOT belong here is anything about the
//! transport or the deployment — how a session is acquired (a mutex on native,
//! a thread-local in the browser), how a response is delivered (a socket versus
//! a returned `Value`), and the genuinely different things the two builds do
//! with the same outcome. `/action` is the clean example: the whole body is
//! shared, and then native writes an autosave to disk while the page is told to
//! save into its own storage, because the page holds the only copy it has.
//!
//! A handler here takes `&Session` when it only reads and `&mut Session` when
//! it acts, and returns the JSON answer. It never touches a socket, a lock, a
//! file, or a thread-local.

use crate::fast_map::FastMap;
use crate::shared_sort::SharedSort;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use crate::game::{StatLine, StatSources, CIV6_LEADER_POOL};
use crate::server::{self, Params, Session};
use crate::setup::{
    battlefield_map_scripts, battlefield_sizes, scenario_map_scripts, world_map_scripts,
    BASE_RULESETS, CIV6_GAME_SPEEDS, CIV6_MAP_SIZES, FUTURE_ERAS, MAP_POLES, MAP_TOPOLOGIES,
    START_ERAS,
};

const COUNTDOWN_ERROR: &str =
    "between-game countdown must be one of 0, 3000, 5000, or 10000 milliseconds";

/// `GET /rules` — the rules and setup vocabulary for the live game.
///
/// Native adds the Civilization VI desktop vocabulary after this shared
/// response is built. Everything else is the same catalogue in both builds;
/// keeping it here prevents a new rules field from silently reaching only one
/// frontend.
pub fn rules(session: &Session, include_civ6: bool) -> Value {
    let r = &session.game.rules;
    let mut out = json!({
        "techs": r.techs, "civics": r.civics,
        "terrains": r.terrains, "features": r.features,
        "resources": r.resources, "improvements": r.improvements,
        "governments": r.governments, "units": r.units,
        "promotions": r.promotions,
        "buildings": r.buildings, "districts": r.districts,
        "wonders": r.wonders,
        "projects": r.projects,
        "policies": r.policies, "beliefs": r.beliefs, "civs": r.civs,
        "city_state_limit": r.city_states.roster.len(),
        "civ6_leaders": CIV6_LEADER_POOL.as_slice(),
        "leader_pools": crate::leader_roster::browser_pools(),
        "great_people": r.great_people, "governors": r.governors,
        // What each Dedication gives, which Era Progress shows under its name.
        "dedications": r.dedications,
        // The names whose ids do not read as them (`titleCase` on the page).
        "names": crate::shown_names::SHOWN_NAMES.iter().copied()
            .collect::<std::collections::BTreeMap<_, _>>(),
        // What each Great Person does, a line for each thing.
        "great_people_words": r.great_people.iter()
            .map(|(id, person)| (id.as_str(), crate::great_person_words::great_person_words(person)))
            .chain(crate::great_person_words::COMANDANTES
                .map(|(id, words)| (id, words.map(String::from).to_vec())))
            .collect::<std::collections::BTreeMap<_, _>>(),
        // What each side of a World Congress resolution does.
        "congress_words": crate::game::congress_words(r),
        // What a Governor, a city project, a building, a city-state and a node of either
        // tree does: the Civilopedia's own lines, for the screens that offer them.
        "governor_words": crate::pedia::governor_words(r),
        "project_words": crate::pedia::project_words(r),
        "build_words": crate::pedia::build_words(r),
        "city_state_words": crate::pedia::city_state_words(r),
        "tree_words": crate::pedia::tree_words(r),
        "map_sizes": CIV6_MAP_SIZES,
        "difficulties": r.difficulties, "speeds": r.speeds,
        "base_rulesets": BASE_RULESETS,
        "start_eras": START_ERAS,
        "future_eras": FUTURE_ERAS,
        "map_scripts": world_map_scripts(),
        "map_groups": crate::setup::MAP_MENU_GROUPS,
        "battlefield_scripts": battlefield_map_scripts(),
        "battlefield_sizes": battlefield_sizes(),
        "historical_scenarios": crate::historical_scenarios::all(),
        "scenario_scripts": scenario_map_scripts(),
        "map_topologies": MAP_TOPOLOGIES,
        "map_poles": MAP_POLES,
        "game_speeds": CIV6_GAME_SPEEDS,
        "default_setup": server::default_setup_json(),
        "strategies": server::strategy_roster(session),
        "seat_strategy": session.seated_strategy_name(0),
        "rival_strategy": session.rival_strategy_name(),
        "civ6_ladder": crate::strategies::civ6_ladder_json(),
    });
    if include_civ6 {
        out["civ6"] = crate::civ6::vocabulary();
    }
    out
}

const GENE_RANKING_COMPACT: &str =
    include_str!(concat!(env!("OUT_DIR"), "/gene_ranking_compact.tsv"));

/// One gene's row of the committed ranking, as the strategy panel reads it.
struct RankingRow {
    /// What the gene does, in a visitor's words (`beta/rule_words.json`),
    /// else its own sentence, when it has one.
    description: Option<String>,
    rank: Option<u32>,
    /// `P(>0)`: the estimated chance the gene helps, in percent.
    p_helps: Option<f64>,
    /// The table's sort key: the win rate of seats with the gene on, minus
    /// the win rate of seats with it off, in percentage points.
    diff_points: Option<f64>,
}

/// The committed gene ranking by tag, read from the compact table `build.rs`
/// extracts out of `GENE_HEURISTIC_RANKING.md`. `tools/genes.py write`
/// regenerates the markdown table and CI holds it current, so the first prose
/// a human reads about a gene in the strategy panel is the same sentence the
/// ranking derived from the gene's own doc comment, and its figures are the
/// newest tournament's rather than the older ledger's.
fn ranking_rows() -> &'static FastMap<&'static str, RankingRow> {
    static ROWS: std::sync::OnceLock<FastMap<&'static str, RankingRow>> =
        std::sync::OnceLock::new();
    ROWS.get_or_init(|| {
        let mut out = FastMap::default();
        for line in GENE_RANKING_COMPACT.lines().skip(1) {
            let mut cols = line.splitn(5, '\t');
            let (Some(tag), Some(rank), Some(p_helps), Some(diff_points), Some(desc)) = (
                cols.next(),
                cols.next(),
                cols.next(),
                cols.next(),
                cols.next(),
            ) else {
                continue;
            };
            if let Some(gene) = crate::ai::gene(tag) {
                out.insert(
                    gene.tag,
                    RankingRow {
                        description: (!desc.is_empty()).then(|| desc.to_string()),
                        rank: rank.parse().ok(),
                        p_helps: p_helps.parse().ok(),
                        diff_points: diff_points.parse().ok(),
                    },
                );
            }
        }
        out
    })
}

/// How much play the ranking's figures stand on: the seats of its three
/// displayed batches, and the `MM-DD` the newest of them ended.
fn ranking_sample() -> Value {
    let header = GENE_RANKING_COMPACT.lines().next().unwrap_or("");
    let mut parts = header.split('\t');
    let seats: u64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let newest_end = parts
        .next()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    json!({"seats": seats, "newest_end": newest_end})
}

/// `GET /gene-program` — the heuristic gene program a CIVVIS seat plays:
/// every gene that can steer a deployment game, with the ledger's standing
/// verdict and measured effect for it.
///
/// The strategy panel reads this once per page to say which published
/// heuristics are actually on, and which of those carry the most measured
/// weight. `armed` names ledger-held tags an operator's live verification arm
/// forces back on (`--with`, or the force file the game supervisor resolves);
/// the shared answer vouches only for tags the ledger could legally seat, so
/// an armed chip always means what `civvis_orders --with` would accept. The
/// simulator's own seats always play the plain ledger program — an armed tag
/// reaches only the live Civilization VI seat.
pub fn gene_program(armed: &[String]) -> Value {
    use crate::ai::{gene_ledger, GENES};
    let armed: Vec<&str> = armed
        .iter()
        .map(String::as_str)
        .filter(|tag| {
            gene_ledger::ledger_held_live_treatment(tag) || gene_ledger::ledger_held_opt_in(tag)
        })
        .collect();
    let deployed = gene_ledger::deployment_treatments();
    // The rows a viewer can reason about: the live bundle (repairs and
    // host-only flags, deployed or ledger-held), the stock production
    // behaviours, and any opt-in the ledger or the arm actually seats. The
    // remaining opt-ins are off everywhere and would only bury the program.
    let genes: Vec<Value> = GENES
        .iter()
        .filter(|gene| {
            gene.live()
                || gene.production()
                || deployed.contains(&gene.tag)
                || armed.contains(&gene.tag)
        })
        .map(|gene| {
            let verdict = crate::ai::ledger_verdict(gene.tag);
            let ranked = ranking_rows().get(gene.tag);
            json!({
                "tag": gene.tag,
                "kind": gene_kind(gene),
                "description": ranked.and_then(|row| row.description.as_deref()),
                "rank": ranked.and_then(|row| row.rank),
                "p_helps": ranked.and_then(|row| row.p_helps),
                "diff_points": ranked.and_then(|row| row.diff_points),
                "on": deployed.contains(&gene.tag),
                "armed": armed.contains(&gene.tag),
                "default_on": crate::ai::ledger_default_on(gene.tag),
                "verdict": verdict.map(|row| row.verdict.as_str()),
                "posterior_pp": verdict.and_then(|row| row.posterior_pp),
                "posterior_se_pp": verdict.and_then(|row| row.posterior_se_pp),
                "win_diff_pp": verdict.and_then(|row| row.win_diff_pp),
                "wins_last_10k": verdict.and_then(|row| row.wins_last_10k),
            })
        })
        .collect();
    json!({
        "policy": gene_ledger::deployment_policy(),
        "armed": armed,
        "ranking": ranking_sample(),
        "genes": genes,
    })
}

/// What kind of gene a row is, as the pages name it.
fn gene_kind(gene: &crate::ai::Gene) -> &'static str {
    use crate::ai::{Axis, Kind};
    match gene.kind {
        Kind::Repair(Axis::War) => "repair-war",
        Kind::Repair(Axis::Economy) => "repair-economy",
        Kind::HostOnly => "host-only",
        Kind::Production => "production",
        Kind::OptIn => "opt-in",
    }
}

/// The debugger's `genes` op: every gene in the pool and whether it is on
/// in the Civ AI named, which is what a branch with one gene flipped is
/// picked from (`strategies::genes_on`). Each row carries the gene's own
/// sentence and rank from the ranking when it has them; a row with none
/// leaves them out, so the thousand-odd rows stay small.
pub fn gene_switches(name: &str) -> Result<Value, String> {
    let (written, on) = crate::strategies::genes_on(name)?;
    let genes: Vec<Value> = crate::ai::GENES
        .iter()
        .map(|gene| {
            let mut row = json!({
                "tag": gene.tag,
                "kind": gene_kind(gene),
                "on": on.contains(&gene.tag),
            });
            if let Some(ranked) = ranking_rows().get(gene.tag) {
                if let Some(description) = &ranked.description {
                    row["description"] = json!(description);
                }
                if let Some(rank) = ranked.rank {
                    row["rank"] = json!(rank);
                }
            }
            row
        })
        .collect();
    Ok(json!({"strategy": written, "on": on.len(), "genes": genes}))
}

/// `GET /pedia` — generated reference material for the ruleset in play.
pub fn pedia(session: &Session) -> Value {
    json!({"entries": crate::pedia::entries(&session.game.rules)})
}

/// `GET /reasoning?think=N` — the thoughts recorded since the one the page
/// names, as a turn's `/state` carries them for a page that names one.
///
/// A page whose reasoning panel is folded names none, and its turns come
/// without (`paintedQuery`, web/assets/app.js). This is what it asks when the
/// panel opens, so the panel does not wait for a turn a paused or a finished
/// game will not play. The world and the seat are what the page holds the
/// answer to: a thought of another world, or of a rival, is not its to show.
pub fn reasoning(session: &Session, target: &str) -> Value {
    let cursor = server::query_value(target, "think")
        .and_then(|cursor| cursor.parse::<u64>().ok())
        .unwrap_or(0);
    json!({
        "seed": session.game.seed,
        "view_player": session.viewing_seat(),
        "ai_reasoning": session.reasoning_json(cursor),
    })
}

/// `GET /policy-effects` — what each slotted policy card of the empire the
/// page describes is worth to it right now, and the deck as a whole: the
/// counterfactual `Game::policy_ledger` reads, measure by measure.
pub fn policy_effects(session: &Session) -> Value {
    let pid = session.empire_seat();
    policy_effects_answer(session.game.turn, pid, &session.game.policy_ledger(pid))
}

/// The answer for a ledger already read. Native reads its ledger off a
/// branch, outside the simulation lock, and shapes it here.
///
/// A measure a card does not move is left out rather than sent as zero, so a
/// card the engine reads as worth nothing arrives as an empty `worth`.
///
/// Rounded to tenths so that what is printed adds up: the net is rounded, and
/// the cards' shares of it are rounded to tenths that sum to it exactly
/// (`tenths_summing_to`). Rounding each card on its own put +0.3 and +0.3
/// over a deck of +0.5.
pub fn policy_effects_answer(turn: u32, pid: usize, ledger: &crate::game::PolicyLedger) -> Value {
    let mut net = serde_json::Map::new();
    let mut cards = vec![serde_json::Map::new(); ledger.cards.len()];
    for (index, (key, total)) in ledger.net.fields().into_iter().enumerate() {
        let shares: Vec<f64> = ledger
            .cards
            .iter()
            .map(|card| card.worth.fields()[index].1)
            .collect();
        let target = (total * 10.0).round() as i64;
        if target != 0 {
            net.insert(key.to_string(), json!(target as f64 / 10.0));
        }
        for (worth, tenths) in cards.iter_mut().zip(tenths_summing_to(&shares, target)) {
            if tenths != 0 {
                worth.insert(key.to_string(), json!(tenths as f64 / 10.0));
            }
        }
    }
    json!({
        "player": pid,
        "turn": turn,
        "anarchy": ledger.anarchy,
        "net": Value::Object(net),
        "cards": ledger
            .cards
            .iter()
            .zip(cards)
            .map(|(card, worth)| json!({"policy": card.policy, "worth": Value::Object(worth)}))
            .collect::<Vec<_>>(),
    })
}

/// The most lines a box of the standings holds. What pays least is told in one
/// line together.
const STAT_LINES: usize = 14;

/// `GET /stat-sources?player=ID`, or `&city=ID` for one of its cities: where
/// each figure of that row of the standings comes from ([`Game::stat_sources`]).
///
/// CIVVIS: "if you hover over a given box (like poland sci) you get a quick
/// breakdown of how poland is getting all their science" (operator 2026-12-30).
/// The page asks when somebody points at a row, so a turn nobody asks about
/// costs nothing.
///
/// A seat reads its own civilization, and the spectator everybody's. Of a rival
/// a seat knows the figures its row shows and not what is behind them (`known`),
/// but for the score, whose lines Civilization VI shows of everybody.
pub fn stat_sources(session: &Session, target: &str) -> Value {
    let game = &session.game;
    let asked = |name: &str| {
        server::query_value(target, name).and_then(|value| value.parse::<usize>().ok())
    };
    let Some(pid) = asked("player").filter(|&pid| pid < game.players.len()) else {
        return json!({"error": "stat sources need a player"});
    };
    let seat = session.viewing_seat();
    let stood_in_for = game.observed_public_empire_stats.contains_key(&pid);
    let known = seat.is_none_or(|seat| seat == pid) && !stood_in_for;
    let mut answer = json!({"player": pid, "turn": game.turn, "known": known});
    let told = match asked("city") {
        Some(id) => {
            let Some(city) = (game.cities.get(&(id as u32))).filter(|city| city.owner == pid)
            else {
                return json!({"error": "no such city"});
            };
            answer["city"] = json!(id);
            let inside = known || seat.is_some_and(|seat| game.sees_inside_city(seat, city));
            answer["known"] = json!(inside);
            if inside {
                game.city_stat_sources(city)
            } else {
                BTreeMap::new()
            }
        }
        None if known => game.stat_sources(pid),
        None => {
            let met = seat.is_none_or(|seat| game.has_met(seat, pid));
            (met && !stood_in_for)
                .then(|| ("score", game.score_sources(pid)))
                .into_iter()
                .collect()
        }
    };
    let told = told.into_iter().map(|(key, sources)| {
        let small = match key {
            "units" | "military" => "other kinds",
            _ => "smaller sources",
        };
        (key.to_string(), stat_box(sources, small))
    });
    answer["stats"] = Value::Object(told.collect());
    answer
}

/// One figure taken apart, in tenths that add up as they are printed. `small` is
/// what the lines too many for the box are called together.
fn stat_box(sources: StatSources, small: &str) -> Value {
    let total = (sources.total * 10.0).round() as i64;
    let mut lines = sources.lines;
    if lines.len() > STAT_LINES {
        let mut sizes: Vec<f64> = lines.iter().map(|line| line.amount.abs()).collect();
        sizes.sort_by_shared(|a, b| b.total_cmp(a));
        let least = sizes[STAT_LINES - 1];
        let (kept, rest): (Vec<_>, Vec<_>) = lines
            .into_iter()
            .partition(|line| line.amount.abs() > least);
        lines = kept;
        // Below what pays and above what costs.
        let costs = lines.iter().position(|line| line.amount < 0.0);
        let rest = StatLine {
            label: format!("{} {small}", rest.len()),
            count: 1,
            amount: rest.iter().map(|line| line.amount).sum(),
        };
        lines.insert(costs.unwrap_or(lines.len()), rest);
    }
    let amounts: Vec<f64> = lines.iter().map(|line| line.amount).collect();
    let lines: Vec<Value> = lines
        .iter()
        .zip(tenths_summing_to(&amounts, total))
        .filter(|(_, tenths)| *tenths != 0)
        .map(|(line, tenths)| {
            let mut told = json!({"label": line.label, "amount": tenths as f64 / 10.0});
            if line.count > 1 {
                told["count"] = json!(line.count);
            }
            told
        })
        .collect();
    json!({
        "total": total as f64 / 10.0,
        "lines": lines,
        "facts": sources.facts,
        "list": sources.list,
    })
}

/// `values` in whole tenths that add up to `target` tenths: each rounded
/// down, then the tenths still owed handed out largest remainder first (or
/// taken back smallest remainder first). Ties go to the earlier value.
fn tenths_summing_to(values: &[f64], target: i64) -> Vec<i64> {
    let mut tenths: Vec<i64> = values
        .iter()
        .map(|value| (value * 10.0).floor() as i64)
        .collect();
    let mut order: Vec<usize> = (0..values.len()).collect();
    let remainder = |i: usize| values[i] * 10.0 - tenths[i] as f64;
    let remainders: Vec<f64> = (0..values.len()).map(remainder).collect();
    order.sort_by_shared(|&a, &b| remainders[b].total_cmp(&remainders[a]).then(a.cmp(&b)));
    let mut owed = target - tenths.iter().sum::<i64>();
    let mut turn = 0;
    while owed != 0 && !order.is_empty() {
        if owed > 0 {
            tenths[order[turn % order.len()]] += 1;
            owed -= 1;
        } else {
            tenths[order[order.len() - 1 - turn % order.len()]] -= 1;
            owed += 1;
        }
        turn += 1;
    }
    tenths
}

/// `POST /intel` — the one-unit planning read shared by both clients.
pub fn intel(session: &Session, parsed: &Value) -> Value {
    match parsed["unit"].as_u64() {
        Some(unit) => crate::obs::unit_intel(&session.game, session.viewing_seat(), unit as u32),
        None => json!({"error": "intel needs a unit"}),
    }
}

/// `GET /map-search-buildings` — what this seat's map search may find inside
/// other empires' cities. See [`crate::obs::map_search_buildings`].
pub fn map_search_buildings(session: &Session) -> Value {
    crate::obs::map_search_buildings(&session.game, session.viewing_seat())
}

/// `GET /save` — the in-memory game save envelope, written as text at the end
/// of `out`. False if the game could not be written.
pub fn save(session: &Session, out: &mut Vec<u8>) -> bool {
    if let Some(standings) = session.mirror_standings() {
        return crate::protocol::write_mirror_save(&session.game, standings, out).is_ok();
    }
    let memories = session.saved_ai_memories();
    crate::protocol::write_save_with_memories(
        &session.game,
        session.rival_strategy_name(),
        &memories,
        out,
    )
    .is_ok()
}

/// `POST /pace` — apply the game-side portion of a pace update.
///
/// Atomics and browser cells remain in the callers because they are transport
/// state. The live fog and pause flags, response shape, and validation belong
/// to the protocol and therefore happen once here.
pub fn pace(session: &mut Session, parsed: &Value) -> Value {
    set_pace(session, parsed);
    let mut out = session.state();
    let invalid_countdown = parsed["between_game_countdown_ms"]
        .as_u64()
        .filter(|value| server::valid_between_game_countdown_ms(*value).is_none());
    if invalid_countdown.is_some() {
        out["error"] = json!(COUNTDOWN_ERROR);
    }
    out
}

/// What [`pace`] changes in the world, without the state it answers with.
pub fn set_pace(session: &mut Session, parsed: &Value) {
    if let Some(paused) = parsed["paused"].as_bool() {
        session.set_spectator_paused(paused);
    }
    if let Some(on) = parsed["tactics_fog"].as_bool() {
        session.game.tactics.fog = on;
        session.params.tactics.fog = on;
    }
}

/// `POST /fog-honest` — `{"on": true}` makes every Civ AI at the table plan
/// on what its civilization can see, `false` on the whole board
/// (`Session::set_fog_honest`). Anything else changes nothing. The answer is
/// the state, which says what the table is set to.
pub fn fog_honest(session: &mut Session, parsed: &Value) -> Value {
    if let Some(on) = parsed["on"].as_bool() {
        session.set_fog_honest(on);
    }
    session.state()
}

/// `POST /chaos` — `{"frequency": 30}` turns Chaos Monkey's dial: natural
/// disasters that many times as often as the game ships them, from the next
/// turn of the world on screen and in the worlds dealt after it
/// (`Session::set_disaster_frequency`). The answer is the state, which says
/// what the dial is set to, with `error` when the world is not one the dial
/// turns.
pub fn chaos(session: &mut Session, parsed: &Value) -> Value {
    let refused = match parsed["frequency"].as_f64() {
        Some(frequency) => session.set_disaster_frequency(frequency).err(),
        None => Some("chaos needs a frequency".to_string()),
    };
    let mut out = session.state();
    if let Some(error) = refused {
        out["error"] = json!(error);
    }
    out
}

/// The shared answer from `POST /step`. Native uses `advanced` to publish a
/// spectator frame after the lock is released; the browser uses the answer
/// directly and advances its frame sequence in its own single-threaded loop.
pub struct StepOutcome {
    pub out: Value,
    pub advanced: bool,
}

/// `POST /step` — run one or more spectator seats and shape their visible log.
pub fn step(session: &mut Session, parsed: &Value) -> StepOutcome {
    if !session.params.spectate {
        let mut out = session.state();
        out["error"] = json!("not in spectate mode");
        return StepOutcome {
            out,
            advanced: false,
        };
    }
    let count = parsed["count"].as_u64().unwrap_or(1) as usize;
    let (out, advanced) = session.spectator_step_response(count);
    StepOutcome { out, advanced }
}

/// `POST /seek` — take a watched game back, or move it on, to another turn
/// (`Session::seek`). The answer says where it has got to and carries no
/// world: the page reads that as it reads any other turn. The second half is
/// whether the world moved, which is a new frame for each front end to number.
pub fn seek(session: &mut Session, parsed: &Value) -> (Value, bool) {
    session.seek(parsed)
}

/// `POST /debug` — one simulator-debugger operation on a played game,
/// answered with the world after it. The operations and what each refuses
/// are `Session::debug`'s; both front ends call this and nothing else.
pub fn debug(session: &mut Session, parsed: &Value) -> Value {
    session.debug(parsed)
}

/// The result of shared auto-play. `replayed` means an idempotent retry was
/// answered without simulating another batch, so native must not count it as
/// turns that went past a visible frame.
pub struct AutoplayOutcome {
    pub out: Value,
    pub played: usize,
    pub replayed: bool,
}

/// `POST /autoplay` — validate the world, seat the requested strategy, and run
/// the human seat. `server_instance` is `None` for wasm, which has no process
/// handoff identity; native supplies its process id for stale-page protection.
/// `state` reads the resulting world, as it does for [`action`].
pub fn autoplay(
    session: &mut Session,
    parsed: &Value,
    server_instance: Option<u32>,
    state: impl FnOnce(&Session) -> Value,
) -> Result<AutoplayOutcome, Value> {
    if session.params.spectate {
        return Err(json!({"error": "a spectated game is already playing itself"}));
    }
    if parsed["seed"]
        .as_u64()
        .is_some_and(|seed| seed != session.game.seed)
        || server_instance.is_some_and(|instance| {
            parsed["server_instance"]
                .as_u64()
                .is_some_and(|provided| provided != instance as u64)
        })
    {
        return Err(json!({"error": "the game changed before auto-play began"}));
    }
    let request_id = parsed["request_id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 128);
    if let Some(request_id) = request_id {
        if let Some(played) = session.completed_autoplay(request_id) {
            let mut out = state(session);
            out["autoplayed"] = json!(played);
            out["autoplay_strategy"] = json!(session.seated_strategy_name(0));
            return Ok(AutoplayOutcome {
                out,
                played,
                replayed: true,
            });
        }
    }
    if let Some(name) = parsed["strategy"].as_str() {
        if let Err(error) = session.seat_strategy_at(0, name) {
            return Err(json!({"error": error}));
        }
    }
    let turns = match parsed["turns"].as_str() {
        Some("all") => u32::MAX,
        _ => parsed["turns"]
            .as_u64()
            .unwrap_or(1)
            .clamp(1, u32::MAX as u64) as u32,
    };
    let played = session.autoplay(turns);
    if let Some(request_id) = request_id {
        session.remember_autoplay(request_id.to_string(), played);
    }
    let mut out = state(session);
    out["autoplayed"] = json!(played);
    out["autoplay_strategy"] = json!(session.seated_strategy_name(0));
    Ok(AutoplayOutcome {
        out,
        played,
        replayed: false,
    })
}

/// The shared result of `POST /play-on`; callers apply their own pause/frame
/// gates after the simulation lock is released.
pub struct PlayOnOutcome {
    pub out: Value,
    pub played_on: bool,
    pub requested_pause: Option<bool>,
}

/// `POST /play-on` — continue a decided game using the engine's mode parser.
pub fn play_on(session: &mut Session, parsed: &Value) -> Result<PlayOnOutcome, Value> {
    let mode_name = parsed["mode"].as_str().unwrap_or("until_next_victory");
    let Some(mode) = crate::game::PlayOnMode::parse(mode_name) else {
        return Err(json!({"error": format!("unknown play-on mode {mode_name:?}")}));
    };
    let played_on = session.play_on(mode);
    let requested_pause = parsed.get("paused").and_then(Value::as_bool);
    if played_on {
        if let Some(paused) = requested_pause {
            session.set_spectator_paused(paused);
        }
    }
    let mut out = session.state();
    out["error"] = if played_on {
        Value::Null
    } else {
        json!("this game has no result to play on past")
    };
    Ok(PlayOnOutcome {
        out,
        played_on,
        requested_pause,
    })
}

/// `POST /spectator-status` — report/adjust the spectator pause state.
pub fn spectator_status(session: &mut Session, parsed: &Value) -> Value {
    if !session.params.spectate {
        return json!({"error": "not in spectate mode"});
    }
    if let Some(paused) = parsed["paused"].as_bool() {
        session.set_spectator_paused(paused);
    }
    json!({"ok": true})
}

/// Normalize setup changes once; each frontend stores the resulting params in
/// its own queue because the queue has different synchronization semantics.
pub fn next_game_settings(base: &Params, parsed: &Value) -> (Params, Value) {
    let params = server::staged_next_game_params(base, parsed);
    let settings = server::simulation_settings(&params);
    (params, settings)
}

/// `POST /new`'s simulation-side operation. The response decoration and
/// browser reseating/native supervisor bookkeeping stay in the callers.
pub fn new_game(session: &mut Session, parsed: &Value) -> Result<(), String> {
    session.start_new_game(parsed)
}

/// Either an owned JSON [`Value`] (moved in-place by `POST /load` in both the
/// native socket router and the browser Wasm build without cloning multi-MB
/// save trees) or a borrowed `&Value` (cloned for read-only callers/tests).
pub trait UploadedPayload {
    fn into_owned_value(self) -> Value;
}

impl UploadedPayload for Value {
    #[inline]
    fn into_owned_value(self) -> Value {
        self
    }
}

impl UploadedPayload for &Value {
    #[inline]
    fn into_owned_value(self) -> Value {
        self.clone()
    }
}

/// Load an uploaded save (as opposed to native's named-on-disk save). Parsing,
/// mod safety, and replacing the live session are identical in both builds.
pub fn load_uploaded(session: &mut Session, parsed: impl UploadedPayload) -> Result<(), String> {
    let mut parsed = parsed.into_owned_value();
    let mirror_meta = if let Some(player_u64) = parsed.get("mirror_player").map(Value::as_u64) {
        let seat = player_u64
            .and_then(|pid| usize::try_from(pid).ok())
            .ok_or_else(|| "mirror_player must be a non-negative integer".to_string());
        let lane = parsed["mirror_strategy"]
            .as_str()
            .and_then(crate::strategies::LiveLane::from_id);
        let rivals_mod = parsed["mirror_rivals"]
            .as_str()
            .map(str::trim)
            .filter(|label| (1..=48).contains(&label.chars().count()))
            .map(str::to_string);
        let seats = parsed["mirror_seats"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(seat, lane)| {
                let lane = crate::strategies::LiveLane::from_id(lane.as_str()?)?;
                Some((seat.parse().ok()?, lane))
            })
            .collect();
        let person = parsed["mirror_person"] == true;
        let standings_raw = parsed
            .get_mut("game")
            .and_then(Value::as_object_mut)
            .and_then(|g| g.remove("mirror_standings"))
            .unwrap_or(Value::Null);
        let standings = serde_json::from_value(standings_raw).unwrap_or_default();
        Some((seat, lane, rivals_mod, seats, standings, person))
    } else {
        None
    };

    // A direct save also has a "game" field. Keep its envelope intact so
    // saved_from checks the format and restores the rivals and AI memory.
    // A request wrapper can have its own protocol_version and no save version.
    let loaded = if parsed.get("save_format_version").is_some() || parsed.get("format").is_some() {
        crate::protocol::saved_from(parsed)
    } else if !parsed["game"].is_null() {
        crate::protocol::saved_from(parsed["game"].take())
    } else {
        Err("load needs a game".to_string())
    };
    let crate::protocol::Saved {
        game,
        rivals,
        ai_memories,
    } = loaded?;
    let active = crate::mods::active_names();
    if game.mods != active {
        return Err(format!(
            "that save was played with mods {:?}, this build has {:?}",
            game.mods, active
        ));
    }
    let params = session.params.clone();
    // A mirror publishes a frame, not a playable save. Seat and pause it
    // before replacing the session so concurrent polls cannot see the full
    // world between /load and the follower's later /view request.
    let next = if let Some((seat_res, lane, rivals_mod, seats, standings, person)) = mirror_meta {
        let seat = seat_res?;
        let table = server::MirrorTable {
            seat,
            lane,
            rivals_mod,
            seats,
            standings,
            person,
        };
        let mut next = Session::from_mirror(params, game, table);
        next.set_view_player(Some(seat))?;
        next.set_spectator_paused(true);
        next
    } else {
        Session::from_save(
            params,
            crate::protocol::Saved {
                game,
                rivals,
                ai_memories,
            },
        )
    };
    *session = next;
    Ok(())
}

/// `POST /route` — the next step of a unit's path toward a destination.
///
/// Read-only, and identical in both front ends down to the last character
/// before this existed.
pub fn route_step(session: &Session, parsed: &Value) -> Value {
    let unit = parsed["unit"].as_u64().map(|unit| unit as u32);
    let to = parsed["to"]
        .as_array()
        .and_then(|pos| Some((pos.first()?.as_i64()? as i32, pos.get(1)?.as_i64()? as i32)));
    match (unit, to) {
        (Some(unit), Some(to)) => {
            let owned = session
                .game
                .units
                .get(&unit)
                .is_some_and(|held| held.owner == 0);
            if !owned {
                json!({"error": "not your unit"})
            } else {
                // The router only ever offers a tile the unit may stand on,
                // so a column packed into a defile gets nothing from it. The
                // shipped game walks such a unit through its own column and
                // stops it beyond (`Game::entry_at`, `docs/MOVEMENT.md`); the
                // client executes whatever comes back with `move_to`, which
                // is the one action that may cross, so a whole walk answers
                // here exactly as a single step does.
                let step = session
                    .game
                    .route_step(unit, to, 0)
                    .or_else(|| session.game.pass_through_destination(unit, to, 0));
                match step {
                    Some(step) => {
                        let mut answer = json!({"step": [step.0, step.1], "error": Value::Null});
                        // Asked for a preview, the answer also carries the
                        // whole walk behind that step and the turn each tile
                        // is reached on, for the page to draw before the
                        // order is given. A plain step answers as it always
                        // has.
                        if parsed["preview"].as_bool() == Some(true) {
                            if let Some(walk) = session.game.route_preview(unit, to) {
                                answer["path"] = walk
                                    .iter()
                                    .map(|(pos, turn)| json!([pos.0, pos.1, turn]))
                                    .collect();
                            }
                        }
                        answer
                    }
                    None => json!({"step": Value::Null, "error": Value::Null}),
                }
            }
        }
        _ => json!({"error": "route needs a unit and a destination"}),
    }
}

/// What a favoured yield adds to a city governor's appetite for it, and what
/// a disfavoured one takes away.
///
/// A favoured yield has to outrank the governor's other appetites or the
/// focus is a button that does nothing. The shipped appetites start between
/// 0.85 and 1.55, but a city's own districts and its role lift them: measured
/// on a played game, Production stood at 3.3 in a city whose player then
/// favoured Gold at +1.5 and saw no citizen move. Four clears every appetite
/// the governor arrives at by itself. A disfavoured yield keeps a sliver, so a
/// tile that pays nothing else is still better than an idle citizen.
///
/// Neither can starve a city: covering consumption is the governor's
/// `food_target`, which is not an appetite and is not touched here.
const FOCUS_FAVOURED: f64 = 4.0;
const FOCUS_DISFAVOURED: f64 = -1.0;

/// `POST /city-focus` — the played seat's yield focus for one of its cities.
///
/// Civilization VI's city panel lets a player favour or disfavour each yield,
/// and the city's governor reassigns its citizens. The engine already has the
/// channel: `Player::city_directives`, which an agent writes without an
/// action. This is the same write made by the person in the seat, one yield
/// at a time, and it answers with the state the write produced.
pub fn city_focus(session: &mut Session, parsed: &Value) -> Value {
    if session.params.spectate {
        return json!({"error": "a watched game has no seat to set a focus from"});
    }
    let owned = parsed["city"]
        .as_u64()
        .map(|city| city as u32)
        .filter(|city| {
            session
                .game
                .cities
                .get(city)
                .is_some_and(|held| held.owner == 0)
        });
    let Some(city) = owned else {
        return json!({"error": "not your city"});
    };
    let amount = match parsed["stance"].as_i64().unwrap_or(0) {
        stance if stance > 0 => FOCUS_FAVOURED,
        stance if stance < 0 => FOCUS_DISFAVOURED,
        _ => 0.0,
    };
    // Written to the seat's own focus and not to the directive: an agent
    // rebuilds every directive on the turns it plays, and a person's focus
    // has to outlive handing the seat to auto-play.
    let focus = session.game.players[0]
        .citizen_focus
        .entry(city)
        .or_default();
    match parsed["yield"].as_str() {
        Some("food") => focus.food = amount,
        Some("production") => focus.production = amount,
        Some("gold") => focus.gold = amount,
        Some("science") => focus.science = amount,
        Some("culture") => focus.culture = amount,
        Some("faith") => focus.faith = amount,
        _ => return json!({"error": "a focus names one of the six yields"}),
    }
    // A governor setting, written without an action.
    session.game.board_written();
    let mut out = session.state();
    out["error"] = Value::Null;
    out
}

/// `POST /city-citizen` — place one of the played seat's citizens on a tile
/// by hand, or take the placement off.
///
/// Civilization VI's Manage Citizens: a player presses a tile to lock a
/// citizen there and the governor places everyone else around it. The engine
/// holds the placements in `Player::citizen_locks`; this is the only thing
/// that writes them. A tile has to be one the city could work, and a city
/// cannot have more citizens placed than it has citizens.
pub fn city_citizen(session: &mut Session, parsed: &Value) -> Value {
    if session.params.spectate {
        return json!({"error": "a watched game has no seat to place a citizen from"});
    }
    let owned = parsed["city"]
        .as_u64()
        .map(|city| city as u32)
        .filter(|city| {
            session
                .game
                .cities
                .get(city)
                .is_some_and(|held| held.owner == 0)
        });
    let Some(city) = owned else {
        return json!({"error": "not your city"});
    };
    // A district's specialist slots are filled by a count, not a tile: its
    // slots are interchangeable, so the request says how many of that
    // district's are to be held.
    if let Some(family) = parsed["specialist"].as_str() {
        let slots = session
            .game
            .city_specialist_slots(city)
            .into_iter()
            .find(|(held, _, _)| held == family)
            .map(|(_, _, slots)| slots);
        let Some(slots) = slots else {
            return json!({"error": "that district has no specialist slot in this city"});
        };
        let wanted = parsed["count"].as_u64().unwrap_or(0) as usize;
        if wanted > slots {
            return json!({"error": "that district has no more specialist slots"});
        }
        let citizens = session.game.cities[&city].pop.max(0) as usize;
        let seat = &mut session.game.players[0];
        let on_tiles = seat.citizen_locks.get(&city).map_or(0, |held| held.len());
        let held = seat.specialist_locks.entry(city).or_default();
        let elsewhere: usize = held
            .iter()
            .filter(|(other, _)| other.as_str() != family)
            .map(|(_, count)| *count)
            .sum();
        if wanted > 0 && on_tiles + elsewhere + wanted > citizens {
            return json!({"error": "every citizen of this city is already placed"});
        }
        if wanted == 0 {
            held.remove(family);
        } else {
            held.insert(family.to_string(), wanted);
        }
        if held.is_empty() {
            seat.specialist_locks.remove(&city);
        }
        session.game.board_written();
        let mut out = session.state();
        out["error"] = Value::Null;
        return out;
    }
    let pos = parsed["pos"]
        .as_array()
        .and_then(|pos| Some((pos.first()?.as_i64()? as i32, pos.get(1)?.as_i64()? as i32)));
    let Some(pos) = pos else {
        return json!({"error": "a citizen is placed on a tile"});
    };
    if parsed["lock"].as_bool().unwrap_or(true) {
        let (workable, citizens) = {
            let held = &session.game.cities[&city];
            let open_ground = session.game.map.get(pos).is_some_and(|tile| {
                tile.district.is_none() && !tile.is_a_building_site() && tile.wonder.is_none()
            });
            (
                pos != held.pos && held.owned_tiles.contains(&pos) && open_ground,
                held.pop.max(0) as usize,
            )
        };
        if !workable {
            return json!({"error": "that tile cannot be worked by this city"});
        }
        let in_slots: usize = session.game.players[0]
            .specialist_locks
            .get(&city)
            .map_or(0, |held| held.values().sum());
        let placed = session.game.players[0]
            .citizen_locks
            .entry(city)
            .or_default();
        if !placed.contains(&pos) && placed.len() + in_slots >= citizens {
            return json!({"error": "every citizen of this city is already placed"});
        }
        placed.insert(pos);
    } else if let Some(placed) = session.game.players[0].citizen_locks.get_mut(&city) {
        placed.remove(&pos);
        if placed.is_empty() {
            session.game.players[0].citizen_locks.remove(&city);
        }
    }
    // A governor setting, written without an action.
    session.game.board_written();
    let mut out = session.state();
    out["error"] = Value::Null;
    out
}

/// `POST /forecast` — what a blow would do, before it is struck.
///
/// Read-only, and it answers only for a strike the seat could order right now
/// (`Game::combat_forecast`), so it reveals nothing the map does not show. A
/// strike of the seat's own city is asked about by the order itself, `action`.
pub fn forecast(session: &Session, parsed: &Value) -> Value {
    if !parsed["action"].is_null() {
        let strike = serde_json::from_value::<crate::game::Action>(parsed["action"].clone());
        let blow = strike
            .ok()
            .and_then(|strike| session.game.city_strike_forecast(0, &strike));
        return forecast_answer(session, blow);
    }
    let unit = parsed["unit"].as_u64().map(|unit| unit as u32);
    let target = parsed["target"]
        .as_array()
        .and_then(|pos| Some((pos.first()?.as_i64()? as i32, pos.get(1)?.as_i64()? as i32)));
    let (Some(unit), Some(target)) = (unit, target) else {
        return json!({"error": "a forecast needs a unit and a target"});
    };
    let ranged = parsed["ranged"].as_bool().unwrap_or(false);
    forecast_answer(
        session,
        session.game.combat_forecast(0, unit, target, ranged),
    )
}

/// `POST /shop` — what a city of the seat sells for more than the seat has,
/// each with its price. What it can pay for is among `legal_actions`.
pub fn shop(session: &Session, parsed: &Value) -> Value {
    let Some(city) = parsed["city"]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
    else {
        return json!({"error": "a shop needs a city"});
    };
    let beyond = session.game.purchases_out_of_reach(0, city).into_iter();
    let offers = beyond.map(|(purchase, price)| {
        let mut offer = json!(purchase);
        offer["cost"] = json!(price);
        let takes = session.game.resource_still_to_pay(&purchase);
        if takes > 0.0 {
            offer["takes"] = json!(takes);
        }
        offer
    });
    json!({"offers": offers.collect::<Vec<_>>()})
}

fn forecast_answer(session: &Session, blow: Option<crate::game::CombatForecast>) -> Value {
    let Some(blow) = blow else {
        return json!({"forecast": Value::Null, "error": Value::Null});
    };
    let parameters = &session.game.rules.parameters;
    let range = |mean| crate::game::CombatForecast::roll_range(mean, parameters);
    // What the defender's health loses, not the blow: a city's walls hold back
    // most of one, and lose their own share of it.
    let [dealt_low, dealt, dealt_high] = blow.health_lost(parameters);
    let [walls_low, walls_lost, walls_high] = blow.walls_lost(parameters);
    let (taken_low, taken_high) = range(blow.damage_taken);
    json!({
        "forecast": {
            "ranged": blow.ranged,
            "attacker_strength": blow.attacker_strength,
            "defender_strength": blow.defender_strength,
            "defender_name": blow.defender_name,
            "defender_is_city": blow.defender_is_city,
            "defender_is_fort": blow.defender_is_fort,
            "defender_hp": blow.defender_hp,
            "defender_walls": blow.defender_walls,
            "defender_walls_max": blow.defender_walls_max,
            "walls_lost": walls_lost,
            "walls_low": walls_low,
            "walls_high": walls_high,
            "damage_dealt": dealt,
            "damage_taken": blow.damage_taken,
            "dealt_low": dealt_low,
            "dealt_high": dealt_high,
            "taken_low": taken_low,
            "taken_high": taken_high,
        },
        "error": Value::Null,
    })
}

/// `POST /view` — seat the viewer on a player, or on the omniscient spectator.
/// Refused to somebody who is playing ([`Session::watch_as`]).
///
/// Returns the new state with `error` set, which is the shape both front ends
/// already produced. The browser decorates the result afterwards; that is its
/// business, not the protocol's.
pub fn view(session: &mut Session, parsed: &Value) -> Value {
    let error = set_view(session, parsed);
    let mut out = session.state();
    out["error"] = error;
    out
}

/// What [`view`] changes, without the state it answers with: the error, or
/// null.
pub fn set_view(session: &mut Session, parsed: &Value) -> Value {
    let result = match parsed.get("player") {
        Some(Value::Null) => session.watch_as(None),
        Some(value) => value
            .as_u64()
            .ok_or_else(|| "player must be a non-negative integer or null".to_string())
            .and_then(|pid| session.watch_as(Some(pid as usize))),
        None => Err("missing player".to_string()),
    };
    match result {
        Ok(()) => Value::Null,
        Err(error) => Value::String(error),
    }
}

/// What `POST /action` produced, and the two facts its callers act on.
///
/// The autosave decision is deliberately NOT made here. Both builds save at the
/// top of a turn for the same reason — a single-player game that exists only in
/// one process's memory is one crash away from never having happened — but they
/// save to different places, and a handler that knew about either would be a
/// handler that knew about a deployment.
pub struct ActionOutcome {
    /// The state to answer with, carrying `error` and any `movement_paths`.
    pub out: Value,
    /// The request asked to end the turn.
    pub ending_turn: bool,
    /// The action was refused, so nothing changed.
    pub refused: bool,
}

impl ActionOutcome {
    /// Whether this action is the one a build should autosave after.
    ///
    /// A spectated game is the supervisor's business: it is being replayed or
    /// driven from outside, and saving it would write a file per turn that
    /// nobody reads.
    pub fn autosave_due(&self, spectating: bool) -> bool {
        self.ending_turn && !self.refused && !spectating
    }
}

/// `POST /action` — apply one action and answer with the resulting state.
///
/// The movement path is captured BEFORE the action is applied and truncated
/// afterwards to where the unit actually stopped: a move can be cut short by a
/// zone of control or an ambush, and the client draws the path it really took,
/// not the one it asked for.
///
/// `state` reads the resulting world: `Session::state` for the native server.
/// It is called once, when the action and every rival's turn it set off are
/// over. A caller that has the tiles of an observation marked
/// (`obs::FrameTileMarks`) must mark this one's, not whatever a rival looked
/// at on the way.
pub fn action(
    session: &mut Session,
    parsed: &Value,
    state: impl FnOnce(&Session) -> Value,
) -> ActionOutcome {
    let ending_turn = parsed["action"]["type"].as_str() == Some("end_turn");
    let movement_path = serde_json::from_value::<crate::game::Action>(parsed["action"].clone())
        .ok()
        .and_then(|action| match action {
            crate::game::Action::MoveTo { unit, to } => {
                let start = session.game.units.get(&unit)?.pos;
                let mut path = session.game.path_as_seen(unit, to)?;
                path.insert(0, start);
                Some((unit, path))
            }
            _ => None,
        });
    let err = session.act(&parsed["action"]);
    let mut out = state(session);
    if err.is_none() {
        if let Some((unit, mut path)) = movement_path {
            if let Some(actual) = session.game.units.get(&unit).map(|unit| unit.pos) {
                if let Some(end) = path.iter().position(|position| *position == actual) {
                    path.truncate(end + 1);
                } else if let Some(start) = path.first().copied() {
                    path = vec![start, actual];
                }
            }
            if path.len() > 1 {
                out["movement_paths"] = json!({unit.to_string(): path});
            }
        }
    }
    let refused = err.is_some();
    out["error"] = match err {
        Some(e) => Value::String(e),
        None => Value::Null,
    };
    ActionOutcome {
        out,
        ending_turn,
        refused,
    }
}

/// The most steps one order takes in a turn. A unit's movement ends its walk
/// long before this does; it only bounds one that would not end.
const TRAVEL_STEPS: usize = 12;

/// Where a unit of the played seat stands, and the movement it has left as the
/// page is told it.
fn standing(session: &Session, unit: u32) -> Option<((i32, i32), f64)> {
    let held = session.game.units.get(&unit)?;
    (held.owner == 0).then(|| (held.pos, crate::obs::round1(held.moves_left)))
}

/// `POST /travel` — walk units under standing orders as far as this turn lets
/// them, and answer with the world once they all stand.
///
/// `orders` is a list of `{unit, to}`, walked in the order given. Each walk is
/// what the page used to do a step at a time: ask [`route_step`] for the next
/// step, give it to [`action`] as a `move_to`, and stop on arrival, without
/// movement or a route, or at a step that gains no ground. Only the answers in
/// between are gone. Each was the whole world, built, sent and drawn, and a
/// dozen units on the road held up the opening of every turn.
///
/// The answer is the state, with the path each unit walked in `movement_paths`,
/// the last refusal in `error` and, in `walks`, which orders found no route.
pub fn travel(
    session: &mut Session,
    parsed: &Value,
    state: impl FnOnce(&Session) -> Value,
) -> Value {
    let mut walks = Vec::new();
    let mut paths = serde_json::Map::new();
    let mut refused = Value::Null;
    for order in parsed["orders"].as_array().into_iter().flatten() {
        let Some(unit) = order["unit"].as_u64().map(|unit| unit as u32) else {
            continue;
        };
        let id = unit.to_string();
        let mut path: Vec<Value> = Vec::new();
        let mut no_route = false;
        for _ in 0..TRAVEL_STEPS {
            let Some((at, moves)) = standing(session, unit) else {
                break;
            };
            if order["to"] == json!([at.0, at.1]) || moves <= 0.0 {
                break;
            }
            let step = route_step(session, order)["step"].take();
            if !step.is_array() {
                no_route = true;
                break;
            }
            let ask = json!({"action": {"type": "move_to", "unit": unit, "to": step}});
            let mut out = action(session, &ask, |_| json!({})).out;
            if !out["error"].is_null() {
                refused = out["error"].take();
            }
            if let Value::Array(walked) = out["movement_paths"][&id].take() {
                // The next step sets out from the tile the last one ended on.
                path.extend(walked.into_iter().skip(usize::from(!path.is_empty())));
            }
            if standing(session, unit).is_none_or(|(now, _)| now == at) {
                break;
            }
        }
        walks.push(json!({"unit": unit, "no_route": no_route}));
        if path.len() > 1 {
            paths.insert(id, Value::Array(path));
        }
    }
    let mut out = state(session);
    if !paths.is_empty() {
        out["movement_paths"] = Value::Object(paths);
    }
    out["error"] = refused;
    out["walks"] = Value::Array(walks);
    out
}

#[cfg(test)]
mod tests;
