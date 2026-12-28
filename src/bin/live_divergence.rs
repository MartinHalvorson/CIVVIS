//! Sim-vs-live divergence replay: the engine's next turn against the game's.
//!
//! For every turn `t` of a recorded live seat (`<run>/events.jsonl`) that has a
//! `state` frame AND a following frame at `t+1`, this rebuilds the CIVVIS mirror
//! at `t` (`LiveMirror::new`, the same board `civvis_orders` answers from), lets
//! the engine play ONE passive turn — every seat ends its turn, nobody issues an
//! order — and pairs what CIVVIS now says against what Civilization VI exported
//! at `t+1`. The pairs are printed as JSON; `tools/live_divergence.py` turns them
//! into the per-run report and the scoreboard.
//!
//! ★★★ PROJECTION-ONLY, BY MEASUREMENT OF THE RECORD, NOT BY CHOICE. The live
//! `orders` and `turn` events carry COUNTS (`applied`, `by: {unit: 2}`) and the
//! `build` events a city and an item; no event on this machine records a unit
//! order with its target. There is nothing to replay, so the projection is the
//! engine's own one-turn evolution of the mirrored frame. Everything CIVVIS
//! derives from a frame that is not driven by an order — yields, treasury
//! deltas, loyalty, majority religion — is measured exactly by this; anything an
//! order changes (a unit's hit points after it attacked) is measured only where a
//! ledger names both sides.
//!
//! ⚠ A pair is emitted only where BOTH sides reported a number. A city the mirror
//! dropped, a yield an older mod did not export, a frame with no successor — each
//! is a gap in coverage, never a zero in the error.
//!
//! Usage:
//!     live_divergence <events.jsonl> [--turns a-b] [--players N] [--max-turns N]
//!                     [--frontier N]
//!
//! Output (stdout, one JSON document):
//!     {"run", "events", "mode": "projection", "frames", "frame_turns",
//!      "comparable_turns", "compared_turns",
//!      "subsystems": {<name>: {"unit", "pairs": [{"turn", "key", "live", "sim"}],
//!                              "note"}}}

use civvis::game::{expected_damage, Action, Game, PlanningRole, Unit};
use civvis::mirror::{self, LiveMirror, Snapshot, StateSnapshot, TilesChunk};
use civvis::rules::Yields;
use std::collections::BTreeMap;

#[path = "live_divergence/action_replay.rs"]
mod action_replay;

/// One measured (live, sim) reading. `key` names the city, unit or empire
/// quantity so the report can print the worst turns with their subject.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Pair {
    pub turn: u32,
    pub key: String,
    pub live: f64,
    pub sim: f64,
}

#[derive(Default, serde::Serialize)]
struct Subsystem {
    unit: &'static str,
    pairs: Vec<Pair>,
    note: &'static str,
}

#[derive(serde::Serialize)]
struct Report {
    run: String,
    events: String,
    mode: &'static str,
    frames: usize,
    frame_turns: Vec<u32>,
    comparable_turns: usize,
    compared_turns: usize,
    skipped: Vec<String>,
    subsystems: BTreeMap<&'static str, Subsystem>,
    menus: BTreeMap<String, MenuRow>,
}

/// One entry of the build menu over the whole run ([`mirror::board_menu`]).
#[derive(Default, serde::Serialize)]
struct MenuRow {
    /// Readings on which the game and the engine both list it.
    both: usize,
    game_only: Vec<MenuSpell>,
    ours_only: Vec<MenuSpell>,
}

/// Successive readings of one city on which one side alone lists the entry.
#[derive(serde::Serialize)]
struct MenuSpell {
    city: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<(i32, i32)>,
    first: u32,
    last: u32,
    readings: usize,
}

fn count_menu(menus: &mut BTreeMap<String, MenuRow>, turn: u32, entry: mirror::MenuEntry) {
    let row = menus.entry(entry.key).or_default();
    let spells = match (entry.live, entry.ours) {
        (true, false) => &mut row.game_only,
        (false, true) => &mut row.ours_only,
        _ => {
            row.both += 1;
            return;
        }
    };
    let open = spells
        .iter_mut()
        .rev()
        .find(|spell| spell.city == entry.city && spell.at == entry.at);
    match open {
        Some(spell) if spell.last + 1 >= turn => {
            spell.last = turn;
            spell.readings += 1;
        }
        _ => spells.push(MenuSpell {
            city: entry.city,
            at: entry.at,
            first: turn,
            last: turn,
            readings: 1,
        }),
    }
}

/// Full Movement of our units: what the game reported against what the engine
/// works out. Only units that have not moved this turn, since the Logistics
/// card, roads and open ground count from where a unit began its turn.
pub fn movement_pairs(state: &StateSnapshot, mirror: &LiveMirror) -> Vec<Pair> {
    let mut out = Vec::new();
    for unit in &state.units {
        let Some(live) = unit.max_moves.filter(|full| *full > 0.0) else {
            continue;
        };
        let Some(uid) = mirror.uid_of.get(&unit.id) else {
            continue;
        };
        if unit.moves + 1e-9 < live || !mirror.game.units.contains_key(uid) {
            continue;
        }
        out.push(Pair {
            turn: state.turn,
            key: format!("{} at ({}, {})", unit.kind, unit.x, unit.y),
            live,
            sim: mirror.game.unit_turn_moves_model(*uid),
        });
    }
    out
}

/// Our cities' yields on the board as the game reports it, against the model on
/// that same board. The `city_*` pairs play a turn first, so growth and a moved
/// citizen are in their errors; here only a rule can be.
pub fn board_yield_pairs(state: &StateSnapshot, mirror: &LiveMirror) -> Vec<(&'static str, Pair)> {
    let game = &mirror.game;
    let mut out = Vec::new();
    for city in &state.cities {
        let (Some(live), Some(cid)) = (city.yields.as_ref(), mirror.cid_of.get(&city.id)) else {
            continue;
        };
        if game.cities.get(cid).is_none_or(|held| held.owner != 0) {
            continue;
        }
        let model = game.city_yields_model(*cid);
        for (name, live, sim) in [
            ("board_science", live.science, model.science),
            ("board_culture", live.culture, model.culture),
            ("board_gold", live.gold, model.gold),
            ("board_faith", live.faith, model.faith),
            ("board_food", live.food, model.food),
            ("board_production", live.production, model.production),
        ] {
            out.push((
                name,
                Pair {
                    turn: state.turn,
                    key: city.name.clone(),
                    live,
                    sim,
                },
            ));
        }
    }
    out
}

/// What the engine says about the seat after its passive turn, keyed the way
/// the live export keys the same things, so the pairing is pure arithmetic.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct SimFrame {
    /// Civilization VI city id -> (name, yields per turn).
    pub city_yields: BTreeMap<i64, (String, Yields)>,
    /// Civilization VI city id -> loyalty after the turn.
    pub city_loyalty: BTreeMap<i64, f64>,
    /// Civilization VI city id -> majority religion (Civ 6 spelling normalised
    /// through `normalize_religion`), `None` when no religion holds a majority.
    pub city_religion: BTreeMap<i64, Option<String>>,
    pub gold_delta: f64,
    pub faith_delta: f64,
    pub favor_delta: Option<f64>,
    /// The engine's own tourism per turn after the passive turn
    /// (`tourism_per_turn_model`, never the host reading it may hold).
    pub tourism: f64,
}

/// `RELIGION_CATHOLICISM`, `Catholicism` and `catholicism` are one religion.
pub fn normalize_religion(name: &str) -> String {
    let bare = name.trim();
    let bare = bare.strip_prefix("RELIGION_").unwrap_or(bare);
    bare.to_ascii_lowercase().replace([' ', '-'], "_")
}

/// Per-city yield pairs: every yield the live frame reported for a city the
/// engine still holds. Cities the mirror dropped or that changed hands produce
/// no pair — a missing city is a coverage gap, not a yield of zero.
pub fn city_yield_pairs(next: &StateSnapshot, sim: &SimFrame) -> BTreeMap<&'static str, Vec<Pair>> {
    let mut out: BTreeMap<&'static str, Vec<Pair>> = BTreeMap::new();
    for city in &next.cities {
        let Some(live) = city.yields.as_ref() else {
            continue;
        };
        let Some((name, model)) = sim.city_yields.get(&city.id) else {
            continue;
        };
        let key = if city.name.is_empty() {
            name.clone()
        } else {
            city.name.clone()
        };
        let readings: [(&'static str, f64, f64); 6] = [
            ("city_science", live.science, model.science),
            ("city_culture", live.culture, model.culture),
            ("city_gold", live.gold, model.gold),
            ("city_faith", live.faith, model.faith),
            ("city_food", live.food, model.food),
            ("city_production", live.production, model.production),
        ];
        for (name, live, sim) in readings {
            out.entry(name).or_default().push(Pair {
                turn: next.turn,
                key: key.clone(),
                live,
                sim,
            });
        }
    }
    out
}

/// Empire treasury deltas: what the live seat gained between the two frames
/// against what the engine banked over its passive turn.
pub fn empire_delta_pairs(
    prev: &StateSnapshot,
    next: &StateSnapshot,
    sim: &SimFrame,
) -> Vec<(&'static str, Pair)> {
    let mut out = vec![
        (
            "empire_gold_delta",
            Pair {
                turn: next.turn,
                key: "gold".into(),
                live: (next.gold - prev.gold) as f64,
                sim: sim.gold_delta,
            },
        ),
        (
            "empire_faith_delta",
            Pair {
                turn: next.turn,
                key: "faith".into(),
                live: (next.faith - prev.faith) as f64,
                sim: sim.faith_delta,
            },
        ),
    ];
    if let (Some(a), Some(b), Some(sim_delta)) = (prev.favor, next.favor, sim.favor_delta) {
        out.push((
            "empire_favor_delta",
            Pair {
                turn: next.turn,
                key: "favor".into(),
                live: b - a,
                sim: sim_delta,
            },
        ));
    }
    out
}

/// Loyalty pairs for every city the live frame reports loyalty on and the engine
/// still holds.
pub fn loyalty_pairs(next: &StateSnapshot, sim: &SimFrame) -> Vec<Pair> {
    next.cities
        .iter()
        .filter_map(|city| {
            let model = *sim.city_loyalty.get(&city.id)?;
            Some(Pair {
                turn: next.turn,
                key: city.name.clone(),
                live: city.loyalty,
                sim: model,
            })
        })
        .collect()
}

/// Majority-religion agreement, 1.0 when both sides name the same majority (or
/// both name none), 0.0 otherwise — recorded as a pair whose live side is 1 and
/// whose sim side is the agreement, so its mean absolute error is the
/// disagreement rate. Only cities where at least one side reports a majority
/// count; a city neither side has converted says nothing about the pressure
/// model.
pub fn religion_pairs(next: &StateSnapshot, sim: &SimFrame) -> Vec<Pair> {
    next.cities
        .iter()
        .filter_map(|city| {
            let model = sim.city_religion.get(&city.id)?;
            let live = city.religion.as_deref().map(normalize_religion);
            if live.is_none() && model.is_none() {
                return None;
            }
            Some(Pair {
                turn: next.turn,
                key: format!(
                    "{} live={} sim={}",
                    city.name,
                    live.as_deref().unwrap_or("-"),
                    model.as_deref().unwrap_or("-")
                ),
                live: 1.0,
                sim: if live == *model { 1.0 } else { 0.0 },
            })
        })
        .collect()
}

/// A combat the ledger recorded on this turn, reduced to what the engine can
/// price: both units' Civilization VI ids and the damage the defender took.
#[derive(Clone, Debug, PartialEq)]
pub struct LedgerCombat {
    pub turn: u32,
    pub attacker: i64,
    pub defender: i64,
    pub damage_to_defender: Option<f64>,
    /// Defender HP at `CombatVisBegin`, before this blow. Civilization VI
    /// reports damage capped at that remaining HP when the blow kills a
    /// wounded unit; the engine's expected damage must use the same cap.
    pub defender_hp: Option<f64>,
    pub attacker_kind: String,
    pub defender_kind: String,
    /// Where each side stood when the combat opened (`CivvisLedger.describe`,
    /// offset coordinates); `None` where the ledger could not read the plot.
    /// Adjacent or not is what separates a shot from a melee exchange when
    /// no `strike` verb was joined — see [`combat_pairs`].
    pub attacker_pos: Option<(i32, i32)>,
    pub defender_pos: Option<(i32, i32)>,
    /// Whether the `strike` the mod emitted for this attacker on this turn
    /// carried the verb `RANGE_ATTACK`. Joined by the reader from the
    /// `strike` events, never inferred from the unit kinds.
    pub ranged_verb: bool,
}

/// One side of a ledger `combat`: its Civilization VI id, unit kind, opening
/// HP and the plot it stood on when the combat opened (`None` when unreadable).
type CombatSide = (i64, String, Option<f64>, Option<(i32, i32)>);

/// The damage one side took. The ledger's own total takes off whatever it healed in the
/// same moment: a Swordsman hit for 16 who then rested reads 6.
fn blows_on(value: &serde_json::Value, side: &str) -> Option<f64> {
    let hurt = value.get(side)?;
    let who = format!("{}:{}", hurt.get("player")?, hurt.get("id")?);
    let blows: Vec<f64> = (value.get("damage_events")?.as_array()?.iter())
        .filter(|event| event.get("who").and_then(|name| name.as_str()) == Some(who.as_str()))
        .filter_map(|event| event.get("delta")?.as_f64())
        .filter(|delta| *delta > 0.0)
        .collect();
    (!blows.is_empty()).then(|| blows.iter().sum())
}

/// Parse a `combat` event. Only unit-versus-unit fights with a known defender
/// damage are priced; district fights (walls, garrisons) are not modelled here.
pub fn parse_combat(value: &serde_json::Value) -> Option<LedgerCombat> {
    if value.get("kind").and_then(|k| k.as_str()) != Some("combat") {
        return None;
    }
    let side = |name: &str| -> Option<CombatSide> {
        let side = value.get(name)?;
        if side.get("type").and_then(|t| t.as_str()) != Some("unit") {
            return None;
        }
        // `describe` writes -1 for a coordinate it could not read.
        let coord = |key: &str| {
            side.get(key)
                .and_then(|v| v.as_i64())
                .filter(|v| *v >= 0)
                .map(|v| v as i32)
        };
        let pos = match (coord("x"), coord("y")) {
            (Some(x), Some(y)) => Some((x, y)),
            _ => None,
        };
        let hp = side
            .get("hp")
            .and_then(|value| value.as_f64())
            .filter(|value| value.is_finite() && (0.0..=100.0).contains(value));
        Some((
            side.get("id")?.as_i64()?,
            side.get("kind")
                .and_then(|k| k.as_str())
                .unwrap_or("?")
                .to_string(),
            hp,
            pos,
        ))
    };
    let (attacker, attacker_kind, _, attacker_pos) = side("attacker")?;
    let (defender, defender_kind, defender_hp, defender_pos) = side("defender")?;
    Some(LedgerCombat {
        turn: value.get("turn")?.as_u64()? as u32,
        attacker,
        defender,
        damage_to_defender: blows_on(value, "defender")
            .or_else(|| value.get("damage_to_defender").and_then(|d| d.as_f64())),
        defender_hp,
        attacker_kind,
        defender_kind,
        attacker_pos,
        defender_pos,
        ranged_verb: false,
    })
}

/// Pair the ledger's defender damage against the engine's expected damage for
/// the same two units on the mirrored board at the start of the turn.
///
/// ★★★ THE ENGINE'S OWN PAIR, NOT A STRENGTH-ONLY ESTIMATE. This used to
/// price every fight as `expected_damage(unit_strength(att, false),
/// unit_strength(def, true))`, which omits exactly the terms `do_attack` and
/// `do_ranged` add on top of the two strengths — matchup, flanking, adjacent
/// support, the tile's defence, the river and amphibious penalties, the
/// ranged-versus-unit malus — so a divergence row could blame the model for
/// a bonus the engine itself would have paid. The row is now
/// `expected_damage` of [`Game::melee_exchange_strengths`] or, for a shot,
/// [`Game::ranged_strike_strengths`] at the defender's tile. A fight is a
/// shot when the mod's joined `strike` verb was `RANGE_ATTACK`, or when the
/// attacker has ranged strength and did not stand adjacent — by the
/// ledger's positions when the combat opened, by the board's when the
/// ledger has none. The bare formula remains only where the exact pair is
/// `None`, which on a board that holds both units it is not.
pub fn combat_pairs(combats: &[LedgerCombat], mirror: &LiveMirror) -> Vec<Pair> {
    let game = &mirror.game;
    combats
        .iter()
        .filter_map(|combat| {
            let live = combat.damage_to_defender?;
            // Either side may be foreign: the mirror keeps those ids apart from
            // our own, whose map the sync path prunes against `state.units`.
            let board_id = |civ6: &i64| {
                mirror
                    .uid_of
                    .get(civ6)
                    .or_else(|| mirror.foreign_uid_of.get(civ6))
                    .copied()
            };
            let uid = board_id(&combat.attacker)?;
            let did = board_id(&combat.defender)?;
            let attacker = game.units.get(&uid)?;
            let defender = game.units.get(&did)?;
            let faithful = |unit: &Unit| game.rules.units[unit.kind].class == "religious";
            let expected = if faithful(attacker) && faithful(defender) {
                // Neither has a Combat Strength; they fight with their faith's.
                game.theological_exchange_preview(uid, defender.pos)?.0
            } else {
                match exact_strengths(game, combat, uid, did) {
                    Some((att, def)) => expected_damage(att, def),
                    None => expected_damage(
                        game.unit_strength(attacker, false),
                        game.unit_strength(defender, true),
                    ),
                }
            };
            // The host's ledger measures HP actually removed. A blow that
            // would deal 100 to a unit entering combat at 8 HP is recorded as
            // 8, not 100; use the opening ledger HP when available so a kill
            // is not reported as model drift. Older events lack that field,
            // so the mirrored unit's opening HP is the conservative fallback.
            let defender_hp = combat.defender_hp.unwrap_or(defender.hp as f64);
            let sim = expected.min(defender_hp.max(0.0));
            Some(Pair {
                turn: combat.turn,
                key: format!("{} -> {}", combat.attacker_kind, combat.defender_kind),
                live,
                sim,
            })
        })
        .collect()
}

/// Whether the ledger's fight was a shot rather than a melee exchange — see
/// [`combat_pairs`] for the rule and its order.
fn was_ranged_strike(game: &Game, combat: &LedgerCombat, attacker: &Unit, defender: &Unit) -> bool {
    if combat.ranged_verb {
        return true;
    }
    // An Archer, a siege gun and an aircraft have no other blow, however near they stand.
    let spec = &game.rules.units[attacker.kind];
    if spec.domain.as_deref() == Some("air") || !spec.is_melee_capable() {
        return true;
    }
    // A siege gun and a bomber have a Bombard Strength and no Ranged one.
    if game.unit_ranged_attack_strength(attacker) <= 0.0 {
        return false;
    }
    let (from, to) = match (combat.attacker_pos, combat.defender_pos) {
        (Some(a), Some(d)) => (
            civvis::hex::offset_to_axial(a.0, a.1),
            civvis::hex::offset_to_axial(d.0, d.1),
        ),
        _ => (attacker.pos, defender.pos),
    };
    civvis::hex::distance(from, to) > 1
}

/// The two strengths the engine itself would resolve this fight with:
/// [`Game::ranged_strike_strengths`] at the defender's tile for a shot,
/// [`Game::melee_exchange_strengths`] otherwise. `None` when either unit is
/// not on the board.
fn exact_strengths(game: &Game, combat: &LedgerCombat, uid: u32, did: u32) -> Option<(f64, f64)> {
    let attacker = game.units.get(&uid)?;
    let defender = game.units.get(&did)?;
    if was_ranged_strike(game, combat, attacker, defender) {
        game.ranged_strike_strengths(uid, did, defender.pos)
    } else {
        game.melee_exchange_strengths(uid, did)
    }
}

/// Read the engine's view of the seat after the passive turn, keyed by the
/// Civilization VI ids the mirror remembered when it placed each city.
pub fn sim_frame(mirror: &LiveMirror, before: (f64, f64, Option<f64>)) -> SimFrame {
    let game = &mirror.game;
    let mut frame = SimFrame::default();
    for (civ6, cid) in &mirror.cid_of {
        let Some(city) = game.cities.get(cid) else {
            continue;
        };
        if city.owner != 0 {
            continue;
        }
        frame
            .city_yields
            .insert(*civ6, (city.name.clone(), game.city_yields_model(*cid)));
        frame.city_loyalty.insert(*civ6, city.loyalty);
        frame
            .city_religion
            .insert(*civ6, game.city_religion(city).map(normalize_religion));
    }
    let seat = &game.players[0];
    frame.gold_delta = seat.gold - before.0;
    frame.faith_delta = seat.faith - before.1;
    frame.favor_delta = before.2.map(|favor| seat.diplomatic_favor - favor);
    frame.tourism = game.tourism_per_turn_model(0);
    frame
}

/// Let every seat end its turn once, so the engine rolls from `turn` to
/// `turn + 1` and the local seat's begin-of-turn processing has run. Returns
/// false when the game refused to roll (a finished game, a dead seat).
pub fn advance_one_turn(game: &mut Game) -> bool {
    let target = game.turn + 1;
    game.set_planning_role(PlanningRole::Off);
    game.set_fog_memory(false);
    game.set_war_ledger(false);
    let seats = game.players.len().max(1) * 2;
    for _ in 0..seats {
        if game.turn >= target && game.current == 0 {
            return true;
        }
        if game.winner.is_some() {
            return false;
        }
        let pid = game.current;
        if game.apply(pid, &Action::EndTurn).is_err() {
            return false;
        }
    }
    game.turn >= target && game.current == 0
}

fn arg_text(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn parse_turns(text: &str) -> Option<(u32, u32)> {
    let (a, b) = text.split_once('-')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--actions") {
        if let Err(error) = action_replay::run(&args) {
            eprintln!("action replay: {error}");
            std::process::exit(2);
        }
        return;
    }
    let Some(path) = args
        .iter()
        .find(|a| !a.starts_with("--") && a.ends_with(".jsonl"))
    else {
        eprintln!("usage: live_divergence <events.jsonl> [--turns a-b] [--players N] [--max-turns N] [--frontier N]");
        std::process::exit(2);
    };
    let path = std::path::PathBuf::from(path);
    let range = arg_text(&args, "--turns").and_then(|t| parse_turns(&t));
    let players_fallback: usize = arg_text(&args, "--players")
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let turns_fallback: u32 = arg_text(&args, "--max-turns")
        .and_then(|v| v.parse().ok())
        .unwrap_or(250);
    let frontier: u32 = arg_text(&args, "--frontier")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(why) => {
            eprintln!("live_divergence: cannot read {}: {why}", path.display());
            std::process::exit(2);
        }
    };
    let run = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut report = Report {
        run,
        events: path.display().to_string(),
        mode: "projection",
        frames: 0,
        frame_turns: Vec::new(),
        comparable_turns: 0,
        compared_turns: 0,
        skipped: Vec::new(),
        subsystems: BTreeMap::new(),
        menus: BTreeMap::new(),
    };
    let describe: [(&'static str, &'static str, &'static str); 12] = [
        ("city_science", "yield/turn", "per-city science at t+1, live export vs engine model"),
        ("city_culture", "yield/turn", "per-city culture at t+1"),
        ("city_gold", "yield/turn", "per-city gold at t+1"),
        ("city_faith", "yield/turn", "per-city faith at t+1"),
        ("city_food", "yield/turn", "per-city food at t+1"),
        ("city_production", "yield/turn", "per-city production at t+1"),
        ("empire_gold_delta", "gold", "treasury change t -> t+1, live vs engine's passive turn; the live delta includes purchases and deal income no passive projection can see, so the MEDIAN is the income reading and the worst turns are the seat's spending"),
        ("empire_faith_delta", "faith", "faith change t -> t+1; the live delta includes faith purchases, read the median"),
        ("empire_favor_delta", "favor", "diplomatic favor change t -> t+1; needs `favor` in both frames"),
        ("city_loyalty", "loyalty", "per-city loyalty at t+1"),
        ("city_religion", "agreement", "majority religion at t+1; MAE is the disagreement rate"),
        ("combat_damage", "hp", "ledger `combat` defender damage vs `expected_damage` of the engine's own pair (`melee_exchange_strengths`, or `ranged_strike_strengths` for a shot) on the t board; needs the tactical ledger"),
    ];
    for (name, unit, note) in describe {
        report.subsystems.insert(
            name,
            Subsystem {
                unit,
                pairs: Vec::new(),
                note,
            },
        );
    }
    report.subsystems.insert(
        "unit_movement",
        Subsystem {
            unit: "Movement",
            pairs: Vec::new(),
            note: "full Movement of each unit of ours that has not moved yet, the game's `max_moves` vs the engine's own allowance on the same board",
        },
    );
    for name in [
        "board_science",
        "board_culture",
        "board_gold",
        "board_faith",
        "board_food",
        "board_production",
    ] {
        report.subsystems.insert(
            name,
            Subsystem {
                unit: "yield/turn",
                pairs: Vec::new(),
                note: "per-city yield at t, the game's vs `city_yields_model` on that same board, with no turn played",
            },
        );
    }
    for (name, unit, note) in mirror::BOARD_NUMBERS {
        report.subsystems.insert(
            name,
            Subsystem {
                unit,
                pairs: Vec::new(),
                note,
            },
        );
    }
    report.subsystems.insert(
        "tourism",
        Subsystem {
            unit: "tourism/turn",
            pairs: Vec::new(),
            note: "the seat's tourism per turn (`tourism_per_turn`, exported since 2026-08-27) vs the engine's model after the passive turn; older exports form no pair",
        },
    );
    report.subsystems.insert(
        "deal_outcome",
        Subsystem {
            unit: "agreement",
            pairs: Vec::new(),
            note: "`deal_closed`/`peace_response` events are counted below; the engine's valuation of a live deal is not yet paired",
        },
    );

    let mut seat: Option<mirror::Seat> = None;
    // The climate last read on this turn and on the one before.
    let mut climates: Vec<(u32, mirror::StateClimate)> = Vec::new();
    let mut snapshot = Snapshot::default();
    // Without them the board lacks what they left behind, Tesla's Production
    // and reach or Einstein's Science, and the report blames the model for it.
    let mut great_people = mirror::UsedGreatPeople::before(std::path::Path::new(&path), &raw);
    let mut competitions = mirror::CompetitionResults::before(std::path::Path::new(&path));
    let mut eras = mirror::EraClock::default();
    let mut pending: Option<(StateSnapshot, Snapshot)> = None;
    let mut pending_combats: Vec<LedgerCombat> = Vec::new();
    // `(turn, unit)` of every `strike` the mod emitted with the verb
    // `RANGE_ATTACK`; a `combat` by that attacker on that turn is a shot.
    let mut ranged_strikes: std::collections::BTreeSet<(u32, i64)> =
        std::collections::BTreeSet::new();
    let mut deal_events = 0usize;
    let in_range = |turn: u32| range.is_none_or(|(a, b)| turn >= a && turn <= b);

    for line in raw.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match value.get("kind").and_then(|k| k.as_str()) {
            Some("seat") => {
                if let Ok(found) = serde_json::from_value::<mirror::Seat>(value.clone()) {
                    if !found.civ.is_empty() {
                        seat = Some(found);
                    }
                }
            }
            Some("tiles") => {
                if let Ok(chunk) = serde_json::from_value::<TilesChunk>(value.clone()) {
                    if !chunk.plots.is_empty() {
                        if value.get("delta").and_then(|d| d.as_bool()) == Some(true) {
                            snapshot.merge_delta(&chunk);
                        } else {
                            snapshot.merge_sweep(&chunk);
                        }
                    }
                }
            }
            Some("improved") => {
                if let (Some(x), Some(y), Some(im)) = (
                    value.get("x").and_then(|v| v.as_i64()),
                    value.get("y").and_then(|v| v.as_i64()),
                    value.get("im").and_then(|v| v.as_str()),
                ) {
                    snapshot.set_improvement((x as i32, y as i32), im);
                }
            }
            Some("strike") => {
                if value.get("verb").and_then(|v| v.as_str()) == Some("RANGE_ATTACK") {
                    let unit = value.get("unit").and_then(|u| {
                        u.as_i64()
                            .or_else(|| u.as_str().and_then(|s| s.parse::<i64>().ok()))
                    });
                    if let (Some(turn), Some(unit)) =
                        (value.get("turn").and_then(|t| t.as_u64()), unit)
                    {
                        ranged_strikes.insert((turn as u32, unit));
                    }
                }
            }
            Some("combat") => {
                if let Some(mut combat) = parse_combat(&value) {
                    combat.ranged_verb = ranged_strikes.contains(&(combat.turn, combat.attacker));
                    pending_combats.push(combat);
                }
            }
            Some("deal_closed") | Some("peace_response") => deal_events += 1,
            Some("gp") => great_people.observe(line),
            Some("state") => {
                let Ok(mut state) = mirror::state_from_json(line) else {
                    continue;
                };
                if let Some(seat) = seat.as_ref() {
                    state.seat = seat.clone();
                }
                // The cities in it are the ones the next person used is used for.
                great_people.observe(line);
                great_people.record_on(&mut state);
                competitions.observe(line);
                competitions.record_on(&mut state);
                eras.record_on(&mut state);
                // `state_from_events` reads this off the log for a live board.
                climates.retain(|(turn, _)| *turn + 1 >= state.turn);
                if let Some((turn, before)) = climates.iter().find(|(turn, _)| *turn < state.turn) {
                    mirror::note_rivals_since(&mut state, *turn, before);
                }
                if let Some(climate) = state.climate.clone() {
                    climates.retain(|(turn, _)| *turn != state.turn);
                    climates.push((state.turn, climate));
                }
                report.frames += 1;
                report.frame_turns.push(state.turn);
                if let Some((prev, prev_snapshot)) = pending.take() {
                    if state.turn == prev.turn + 1 && in_range(prev.turn) {
                        report.comparable_turns += 1;
                        let combats: Vec<LedgerCombat> = pending_combats
                            .drain(..)
                            .filter(|c| c.turn == prev.turn)
                            .collect();
                        match compare_turn(
                            &prev_snapshot,
                            &prev,
                            &state,
                            &combats,
                            players_fallback,
                            turns_fallback,
                            frontier,
                        ) {
                            Ok((pairs, menu)) => {
                                for entry in menu {
                                    count_menu(&mut report.menus, prev.turn, entry);
                                }
                                report.compared_turns += 1;
                                for (name, pair) in pairs {
                                    if let Some(sub) = report.subsystems.get_mut(name) {
                                        sub.pairs.push(pair);
                                    }
                                }
                            }
                            Err(why) => report.skipped.push(format!("t{}: {why}", prev.turn)),
                        }
                    }
                }
                pending_combats.clear();
                ranged_strikes.retain(|(turn, _)| *turn + 1 >= state.turn);
                if in_range(state.turn) && snapshot.revealed_count() > 0 {
                    pending = Some((state, snapshot.clone()));
                }
            }
            _ => {}
        }
    }
    if deal_events > 0 {
        report.skipped.push(format!(
            "{deal_events} deal/peace events recorded, not priced"
        ));
    }
    println!(
        "{}",
        serde_json::to_string(&report).expect("report serialises")
    );
}

/// What one turn says: the measured pairs, and the two sides of the build menu.
type ComparedTurn = (Vec<(&'static str, Pair)>, Vec<mirror::MenuEntry>);

/// Mirror the frame at `t`, roll one passive turn, and pair the result against
/// the frame at `t+1`.
fn compare_turn(
    snapshot: &Snapshot,
    prev: &StateSnapshot,
    next: &StateSnapshot,
    combats: &[LedgerCombat],
    players_fallback: usize,
    turns_fallback: u32,
    frontier: u32,
) -> Result<ComparedTurn, String> {
    let players = if prev.seat.players > 0 {
        prev.seat.players
    } else {
        players_fallback
    };
    let max_turns = if prev.seat.max_turns > 0 {
        prev.seat.max_turns as u32
    } else {
        turns_fallback
    };
    let mut mirror = LiveMirror::new(
        snapshot,
        prev,
        players,
        1,
        max_turns.max(next.turn + 1),
        frontier,
    );
    let mut out: Vec<(&'static str, Pair)> = Vec::new();
    for pair in combat_pairs(combats, &mirror) {
        out.push(("combat_damage", pair));
    }
    for pair in movement_pairs(prev, &mirror) {
        out.push(("unit_movement", pair));
    }
    let mut menu = mirror::board_menu(prev, &mirror);
    menu.extend(mirror::board_shop(prev, &mirror));
    out.extend(board_yield_pairs(prev, &mirror));
    out.extend(
        mirror::board_numbers(prev, &mirror)
            .into_iter()
            .map(|number| {
                let pair = Pair {
                    turn: prev.turn,
                    key: number.key,
                    live: number.live,
                    sim: number.ours,
                };
                (number.name, pair)
            }),
    );
    let seat = &mirror.game.players[0];
    let before = (
        seat.gold,
        seat.faith,
        prev.favor.map(|_| seat.diplomatic_favor),
    );
    if !advance_one_turn(&mut mirror.game) {
        return Err("engine did not roll the turn".into());
    }
    let sim = sim_frame(&mirror, before);
    for (name, pairs) in city_yield_pairs(next, &sim) {
        out.extend(pairs.into_iter().map(|p| (name, p)));
    }
    out.extend(empire_delta_pairs(prev, next, &sim));
    if let Some(live) = next.tourism_per_turn {
        out.push((
            "tourism",
            Pair {
                turn: next.turn,
                key: "tourism".into(),
                live,
                sim: sim.tourism,
            },
        ));
    }
    out.extend(
        loyalty_pairs(next, &sim)
            .into_iter()
            .map(|p| ("city_loyalty", p)),
    );
    out.extend(
        religion_pairs(next, &sim)
            .into_iter()
            .map(|p| ("city_religion", p)),
    );
    Ok((out, menu))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        turn: u32,
        gold: i64,
        faith: i64,
        favor: Option<f64>,
        cities: serde_json::Value,
    ) -> StateSnapshot {
        let mut value = serde_json::json!({
            "kind": "state", "turn": turn, "gold": gold, "faith": faith,
            "science": 1.0, "culture": 1.0, "cities": cities, "units": [], "rivals": [],
        });
        if let Some(favor) = favor {
            value["favor"] = serde_json::json!(favor);
        }
        mirror::state_from_json(&value.to_string()).expect("frame parses")
    }

    fn city(
        id: i64,
        name: &str,
        science: f64,
        loyalty: f64,
        religion: Option<&str>,
    ) -> serde_json::Value {
        let mut value = serde_json::json!({
            "id": id, "name": name, "x": 0, "y": 0, "pop": 3, "loyalty": loyalty,
            "yields": {"food": 4.0, "production": 5.0, "gold": 6.0, "science": science, "culture": 2.0, "faith": 1.0},
        });
        if let Some(religion) = religion {
            value["religion"] = serde_json::json!(religion);
        }
        value
    }

    fn sim(science: f64, loyalty: f64, religion: Option<&str>) -> SimFrame {
        let mut frame = SimFrame::default();
        frame.city_yields.insert(
            7,
            (
                "Rome".into(),
                Yields {
                    food: 4.0,
                    production: 5.5,
                    gold: 6.0,
                    science,
                    culture: 2.0,
                    faith: 1.0,
                },
            ),
        );
        frame.city_loyalty.insert(7, loyalty);
        frame
            .city_religion
            .insert(7, religion.map(normalize_religion));
        frame.gold_delta = 8.0;
        frame.faith_delta = 3.0;
        frame.favor_delta = Some(1.0);
        frame
    }

    #[test]
    fn two_frames_pair_every_reported_yield_and_skip_unknown_cities() {
        let next = frame(
            11,
            120,
            30,
            Some(5.0),
            serde_json::json!([
                city(7, "Rome", 6.5, 96.0, Some("RELIGION_CATHOLICISM")),
                city(9, "Ostia", 1.0, 100.0, None)
            ]),
        );
        let pairs = city_yield_pairs(&next, &sim(5.0, 100.0, Some("Catholicism")));
        assert_eq!(pairs.len(), 6, "one series per yield");
        let science = &pairs["city_science"];
        assert_eq!(
            science,
            &vec![Pair {
                turn: 11,
                key: "Rome".into(),
                live: 6.5,
                sim: 5.0
            }]
        );
        assert_eq!(pairs["city_production"][0].sim, 5.5);
        assert!(
            pairs.values().all(|series| series.len() == 1),
            "Ostia is not on the sim board: no pair, no zero"
        );
    }

    #[test]
    fn empire_deltas_are_frame_differences_and_favor_needs_both_frames() {
        let prev = frame(10, 100, 20, None, serde_json::json!([]));
        let next = frame(11, 112, 24, Some(5.0), serde_json::json!([]));
        let pairs = empire_delta_pairs(&prev, &next, &sim(0.0, 0.0, None));
        assert_eq!(pairs.len(), 2, "favor absent at t: no favor pair");
        assert_eq!(pairs[0].0, "empire_gold_delta");
        assert_eq!((pairs[0].1.live, pairs[0].1.sim), (12.0, 8.0));
        assert_eq!((pairs[1].1.live, pairs[1].1.sim), (4.0, 3.0));
        let prev = frame(10, 100, 20, Some(4.0), serde_json::json!([]));
        let pairs = empire_delta_pairs(&prev, &next, &sim(0.0, 0.0, None));
        assert_eq!(pairs[2].0, "empire_favor_delta");
        assert_eq!((pairs[2].1.live, pairs[2].1.sim), (1.0, 1.0));
    }

    #[test]
    fn loyalty_and_religion_pairs() {
        let next = frame(
            11,
            0,
            0,
            None,
            serde_json::json!([city(7, "Rome", 6.5, 96.0, Some("RELIGION_CATHOLICISM"))]),
        );
        let loyalty = loyalty_pairs(&next, &sim(0.0, 100.0, Some("Catholicism")));
        assert_eq!((loyalty[0].live, loyalty[0].sim), (96.0, 100.0));
        let agree = religion_pairs(&next, &sim(0.0, 0.0, Some("Catholicism")));
        assert_eq!(
            (agree[0].live, agree[0].sim),
            (1.0, 1.0),
            "same religion under two spellings agrees"
        );
        let disagree = religion_pairs(&next, &sim(0.0, 0.0, None));
        assert_eq!((disagree[0].live, disagree[0].sim), (1.0, 0.0));
        let neither = frame(
            11,
            0,
            0,
            None,
            serde_json::json!([city(7, "Rome", 6.5, 96.0, None)]),
        );
        assert!(
            religion_pairs(&neither, &sim(0.0, 0.0, None)).is_empty(),
            "no majority on either side is not a reading"
        );
    }

    #[test]
    fn combat_events_parse_units_only() {
        let event = serde_json::json!({
            "kind": "combat", "turn": 40,
            "attacker": {"type": "unit", "id": 65536, "player": 0, "kind": "UNIT_WARRIOR", "hp": 100, "x": 10, "y": 4},
            "defender": {"type": "unit", "id": 131072, "player": 3, "kind": "UNIT_SCOUT", "hp": 100, "x": -1, "y": 4},
            "damage_to_defender": 37, "damage_to_attacker": 22,
        });
        let combat = parse_combat(&event).expect("unit fight parses");
        assert_eq!(
            (combat.turn, combat.attacker, combat.defender),
            (40, 65536, 131072)
        );
        assert_eq!(combat.damage_to_defender, Some(37.0));
        let mut rested = event.clone();
        rested["damage_to_defender"] = 6.into();
        rested["damage_events"] = serde_json::json!([
            {"delta": 16, "who": "3:131072"}, {"delta": -10, "who": "3:131072"},
            {"delta": 9, "who": "0:65536"}]);
        let rested = parse_combat(&rested).unwrap();
        assert_eq!(rested.damage_to_defender, Some(16.0));
        assert_eq!(combat.defender_hp, Some(100.0));
        assert_eq!(
            combat.attacker_pos,
            Some((10, 4)),
            "where the attacker stood"
        );
        assert_eq!(
            combat.defender_pos, None,
            "-1 is the ledger's unreadable plot, not a coordinate"
        );
        assert!(!combat.ranged_verb, "no strike joined yet");
        let mut walls = event.clone();
        walls["defender"] =
            serde_json::json!({"type": "district", "id": 1, "player": 3, "hp": 200});
        assert!(
            parse_combat(&walls).is_none(),
            "district fights are not priced"
        );
    }

    /// An 8x8 grass board with one hill under the defender, so the exact pair
    /// carries a term (`tile_defense_bonus`) the bare formula never did.
    fn fight(attacker_kind: &str, attacker_at: (i32, i32), defender_at: (i32, i32)) -> LiveMirror {
        let plots = (0..8)
            .flat_map(|x| {
                (0..8).map(move |y| {
                    let terrain = if (x, y) == defender_at {
                        "TERRAIN_GRASS_HILLS"
                    } else {
                        "TERRAIN_GRASS"
                    };
                    serde_json::from_value::<mirror::Plot>(
                        serde_json::json!({"x": x, "y": y, "t": terrain}),
                    )
                    .expect("a plot parses")
                })
            })
            .collect();
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 8,
            width: 8,
            height: 8,
            chunk: 1,
            plots,
        }]);
        let state = mirror::state_from_json(
            &serde_json::json!({
                "kind": "state", "turn": 8, "gold": 0, "faith": 0,
                "science": 1.0, "culture": 1.0, "cities": [], "rivals": [],
                "units": [{"id": 65536, "kind": attacker_kind,
                           "x": attacker_at.0, "y": attacker_at.1, "moves": 2.0, "hp": 100}],
                "hostiles": [{"id": 131072, "type": "UNIT_WARRIOR",
                              "x": defender_at.0, "y": defender_at.1, "hp": 100}],
            })
            .to_string(),
        )
        .expect("frame parses");
        LiveMirror::new(&snapshot, &state, 4, 1, 250, 0)
    }

    /// The engine's own Movement stands beside the game's, not the game's own
    /// number read back, and a unit that has moved forms no pair.
    #[test]
    fn movement_is_the_engines_own_and_only_for_units_that_have_not_moved() {
        let plots = (0..8)
            .flat_map(|x| (0..8).map(move |y| (x, y)))
            .map(|(x, y)| {
                serde_json::from_value::<mirror::Plot>(
                    serde_json::json!({"x": x, "y": y, "t": "TERRAIN_GRASS"}),
                )
                .expect("a plot parses")
            })
            .collect();
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 8,
            width: 8,
            height: 8,
            chunk: 1,
            plots,
        }]);
        let unit = |id: i64, kind: &str, x: i32, moves: f64, full: Option<f64>| {
            let mut unit = serde_json::json!({"id": id, "kind": kind, "x": x, "y": 3, "moves": moves, "hp": 100});
            if let Some(full) = full {
                unit["max_moves"] = serde_json::json!(full);
            }
            unit
        };
        let state = mirror::state_from_json(
            &serde_json::json!({
                "kind": "state", "turn": 8, "gold": 0, "faith": 0,
                "science": 1.0, "culture": 1.0, "cities": [], "rivals": [], "hostiles": [],
                "units": [
                    unit(65536, "UNIT_TANK", 1, 9.0, Some(9.0)),
                    unit(65537, "UNIT_WARRIOR", 3, 1.0, Some(2.0)),
                    unit(65538, "UNIT_ARCHER", 5, 2.0, None),
                ],
            })
            .to_string(),
        )
        .expect("the frame parses");
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        assert_eq!(
            movement_pairs(&state, &mirror),
            vec![Pair {
                turn: 8,
                key: "UNIT_TANK at (1, 3)".into(),
                live: 9.0,
                sim: 5.0,
            }],
            "a Tank on open ground has 5 here whatever the game said"
        );
    }

    #[test]
    fn board_yields_are_the_engines_own_and_not_the_corrected_ones() {
        let plots = (0..8)
            .flat_map(|x| (0..8).map(move |y| (x, y)))
            .map(|(x, y)| {
                serde_json::from_value::<mirror::Plot>(
                    serde_json::json!({"x": x, "y": y, "t": "TERRAIN_GRASS"}),
                )
                .expect("a plot parses")
            })
            .collect();
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 8,
            width: 8,
            height: 8,
            chunk: 1,
            plots,
        }]);
        let mut rome = city(7, "Rome", 70.0, 100.0, None);
        rome["x"] = serde_json::json!(3);
        rome["y"] = serde_json::json!(3);
        let state = frame(8, 0, 0, None, serde_json::json!([rome]));
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let pairs = board_yield_pairs(&state, &mirror);
        assert_eq!(pairs.len(), 6, "one per yield");
        let science = &pairs[0];
        assert_eq!(science.0, "board_science");
        assert_eq!((science.1.turn, science.1.live), (8, 70.0));
        assert!(
            science.1.sim < 10.0,
            "three Citizens do not earn 70, whatever the game said: {}",
            science.1.sim
        );
        let corrected = mirror.game.city_yields(mirror.cid_of[&7]).science;
        assert_eq!(corrected, 70.0, "the live board plans on the game's figure");
    }

    fn ledger(damage: f64) -> LedgerCombat {
        LedgerCombat {
            turn: 8,
            attacker: 65536,
            defender: 131072,
            damage_to_defender: Some(damage),
            defender_hp: None,
            attacker_kind: "UNIT_WARRIOR".into(),
            defender_kind: "UNIT_WARRIOR".into(),
            attacker_pos: None,
            defender_pos: None,
            ranged_verb: false,
        }
    }

    #[test]
    fn a_melee_row_is_expected_damage_of_the_engines_own_exchange() {
        let mirror = fight("UNIT_WARRIOR", (3, 3), (4, 3));
        let game = &mirror.game;
        let (uid, did) = (mirror.uid_of[&65536], mirror.foreign_uid_of[&131072]);
        let (att, def) = game
            .melee_exchange_strengths(uid, did)
            .expect("both units are on the board");
        let pairs = combat_pairs(&[ledger(31.0)], &mirror);
        assert_eq!(pairs.len(), 1);
        assert_eq!((pairs[0].live, pairs[0].turn), (31.0, 8));
        assert_eq!(
            pairs[0].sim,
            expected_damage(att, def),
            "the row is the engine's own melee exchange"
        );
        let bare = expected_damage(
            game.unit_strength(&game.units[&uid], false),
            game.unit_strength(&game.units[&did], true),
        );
        assert_ne!(
            pairs[0].sim, bare,
            "the hill under the defender is a term the bare formula never carried"
        );
    }

    #[test]
    fn a_siege_gun_and_an_aircraft_shoot_from_the_next_tile_too() {
        for kind in ["UNIT_CATAPULT", "UNIT_BOMBER", "UNIT_FIGHTER"] {
            let mirror = fight(kind, (3, 3), (4, 3));
            let game = &mirror.game;
            let (uid, did) = (mirror.uid_of[&65536], mirror.foreign_uid_of[&131072]);
            let (att, def) = game
                .ranged_strike_strengths(uid, did, game.units[&did].pos)
                .expect("both units are on the board");
            let pairs = combat_pairs(&[ledger(20.0)], &mirror);
            let shot = expected_damage(att, def).min(f64::from(game.units[&did].hp));
            assert_eq!(pairs[0].sim, shot, "{kind}");
        }
    }

    #[test]
    fn a_killing_blow_is_capped_at_the_defenders_opening_hp() {
        let mirror = fight("UNIT_WARRIOR", (3, 3), (4, 3));
        let mut combat = ledger(8.0);
        combat.defender_hp = Some(8.0);

        let pairs = combat_pairs(&[combat], &mirror);

        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].live, 8.0);
        assert_eq!(pairs[0].sim, 8.0, "a lethal expected blow is health-capped");
    }

    #[test]
    fn a_shot_prices_through_the_ranged_pair_by_distance_or_by_verb() {
        let mirror = fight("UNIT_ARCHER", (3, 3), (5, 3));
        let game = &mirror.game;
        let (uid, did) = (mirror.uid_of[&65536], mirror.foreign_uid_of[&131072]);
        let target = game.units[&did].pos;
        let (att, def) = game
            .ranged_strike_strengths(uid, did, target)
            .expect("both units are on the board");
        let shot = expected_damage(att, def);
        let (melee_att, melee_def) = game
            .melee_exchange_strengths(uid, did)
            .expect("the melee pair exists for the same two units");
        assert_ne!(
            shot,
            expected_damage(melee_att, melee_def),
            "the two pairs price differently, so the route matters"
        );
        // No verb joined and no ledger positions: the archer has ranged
        // strength and stands two tiles off on the board, so it is a shot.
        let by_distance = combat_pairs(&[ledger(20.0)], &mirror);
        assert_eq!(by_distance[0].sim, shot, "by distance on the board");
        // The ledger saw it adjacent when the combat opened (it moved first),
        // but the joined strike verb says RANGE_ATTACK — the verb wins.
        let mut by_verb = ledger(20.0);
        by_verb.ranged_verb = true;
        by_verb.attacker_pos = Some((4, 3));
        by_verb.defender_pos = Some((5, 3));
        assert_eq!(combat_pairs(&[by_verb], &mirror)[0].sim, shot, "by verb");
        // The ledger's own positions, two apart, decide before the board's.
        let mut by_ledger = ledger(20.0);
        by_ledger.attacker_pos = Some((2, 3));
        by_ledger.defender_pos = Some((5, 3));
        assert_eq!(
            combat_pairs(&[by_ledger], &mirror)[0].sim,
            shot,
            "by ledger positions"
        );
        // Beside the defender and no verb joined: an Archer still shoots.
        let mut point_blank = ledger(20.0);
        point_blank.attacker_pos = Some((4, 3));
        point_blank.defender_pos = Some((5, 3));
        assert_eq!(
            combat_pairs(&[point_blank], &mirror)[0].sim,
            shot,
            "point-blank"
        );
    }

    /// It has a Bombard Strength and no Ranged one, and was priced as a melee blow.
    #[test]
    fn a_siege_gun_shoots() {
        let mirror = fight("UNIT_CATAPULT", (3, 3), (5, 3));
        let game = &mirror.game;
        let (uid, did) = (mirror.uid_of[&65536], mirror.foreign_uid_of[&131072]);
        let target = game.units[&did].pos;
        let (att, def) = game.ranged_strike_strengths(uid, did, target).unwrap();
        let shot = expected_damage(att, def);
        assert_eq!(combat_pairs(&[ledger(20.0)], &mirror)[0].sim, shot);
    }

    #[test]
    fn a_religious_fight_is_priced_by_faith_or_not_at_all() {
        let mut mirror = fight("UNIT_APOSTLE", (3, 3), (4, 3));
        let (uid, did) = (mirror.uid_of[&65536], mirror.foreign_uid_of[&131072]);
        let row = |mirror: &LiveMirror| {
            let pairs = combat_pairs(&[ledger(40.0)], mirror);
            pairs.first().map(|pair| pair.sim)
        };
        let set = |mirror: &mut LiveMirror, unit: u32, kind: &str, religion: Option<&str>| {
            let unit = mirror.game.units.get_mut(&unit).expect("on the board");
            unit.kind = civvis::name::Name::new(kind);
            unit.religion = religion.map(str::to_string);
        };
        set(&mut mirror, uid, "apostle", Some("islam"));
        set(&mut mirror, did, "missionary", Some("taoism"));
        let target = mirror.game.units[&did].pos;
        let (dealt, received, _) = mirror
            .game
            .theological_exchange_preview(uid, target)
            .expect("two faiths meet");
        assert!(dealt > received, "an Apostle is the stronger preacher");
        assert_eq!(row(&mirror), Some(dealt));
        // The board does not know the other's faith: no row, and not a guess.
        set(&mut mirror, did, "missionary", None);
        assert_eq!(row(&mirror), None);
    }

    #[test]
    fn religion_names_normalise_across_spellings() {
        assert_eq!(
            normalize_religion("RELIGION_EASTERN_ORTHODOXY"),
            "eastern_orthodoxy"
        );
        assert_eq!(normalize_religion("Eastern Orthodoxy"), "eastern_orthodoxy");
    }
}
