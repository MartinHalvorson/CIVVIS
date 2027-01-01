//! Civ VI's standalone decision worker. One instance owns one seat, including its
//! pending orders, host receipts, revealed terrain and cross-turn AI memory.
//!
//! The first line in the input buffer is a JSON request header. The remaining
//! UTF-8 bytes are newly published lines of the normal events.jsonl protocol.
//! The caller reserves input bytes with input(n), writes them, calls decide(n)
//! and reads output_len() bytes at its result. Buffers belong to this instance.
//! Call reset() before a load or a change of seat.

use civvis_foundation::fast_map::FastSet;
use serde::Deserialize;
use std::cell::RefCell;
use std::fmt::Write;
use std::sync::OnceLock;

use super::{genome_line, live_agent, mirror, Options, Session};

#[derive(Deserialize)]
struct Request {
    seat: u32,
    turn: u32,
    #[serde(default)]
    frame: u32,
    plan: String,
    #[serde(default)]
    format: Output,
    #[serde(default)]
    with: Vec<String>,
    #[serde(default)]
    without: Vec<String>,
    /// Who else of ours plays in this game: `civvis::strategies::sit_at`.
    #[serde(default)]
    table: Option<String>,
    /// Plan this seat's next turn before it opens: `session/ahead.rs`. The
    /// early board is the last line.
    #[serde(default)]
    ahead: bool,
    /// The turn planned ahead opened differently. Forget that plan first.
    #[serde(default)]
    undo: bool,
    /// Only a civic, a technology or a Governor title is new since the last look at this
    /// turn: `decision/learned.rs`.
    #[serde(default)]
    learned: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Output {
    #[default]
    Json,
    Tsv,
    Genome,
    Roster,
}

fn tags(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .flat_map(|line| {
            line.split('#')
                .next()
                .unwrap_or_default()
                .split(|c: char| c == ',' || c.is_ascii_whitespace())
        })
        .filter(|tag| !tag.is_empty())
}

fn family(tag: &str) -> &str {
    tag.rsplit_once('-')
        .filter(|(_, n)| n.parse::<u32>().is_ok_and(|v| v >= 2))
        .map_or(tag, |(name, _)| name)
}

/// The plans of the mod's competition tactics.
const LANES: [&str; 8] = [
    "production",
    "civvis",
    "science",
    "culture",
    "religious",
    "diplomatic",
    "domination",
    "score",
];

/// [`deployment`] of every lane. The build works them out: a rival finds them in the
/// memory that it starts with.
fn deployments() -> &'static [Vec<&'static str>; 8] {
    static KEPT: OnceLock<[Vec<&'static str>; 8]> = OnceLock::new();
    KEPT.get_or_init(|| LANES.map(deployment))
}

/// Competition lanes use the live table, including its per-goal additions.
/// A named roster entry supplies its own genome via --workshop-agent.
fn deployment(lane: &str) -> Vec<&'static str> {
    let mut named = FastSet::default();
    let mut defaults: Vec<_> = tags(include_str!("../../../deploy/live-force-on.txt"))
        .chain(tags(include_str!("../../../deploy/hotseat-force-on.txt")))
        .filter(|tag| named.insert(*tag))
        .collect();
    let mut families: FastSet<_> = defaults.iter().map(|tag| family(tag)).collect();
    let extra = match lane {
        "science" => include_str!("../../../deploy/lane-force-on/science.txt"),
        "culture" => include_str!("../../../deploy/lane-force-on/culture.txt"),
        "religious" => include_str!("../../../deploy/lane-force-on/religious.txt"),
        "diplomatic" => include_str!("../../../deploy/lane-force-on/diplomatic.txt"),
        "domination" => include_str!("../../../deploy/lane-force-on/domination.txt"),
        _ => "",
    };
    for tag in tags(extra) {
        // Hundreds of names are held, and few share a family with one that a goal adds.
        let of = family(tag);
        let conflict = families.contains(of)
            && defaults.iter().any(|held| {
                family(held) == of
                    && !(tag == "embassy-finds-the-capital-2"
                        && *held == "embassy-finds-the-capital")
            });
        if !conflict {
            families.insert(of);
            defaults.push(tag);
        }
    }
    defaults
}

fn options(request: &Request) -> Result<Options, String> {
    let mut args = vec![
        "--mirror".to_owned(),
        "/seat".to_owned(),
        "--serve".to_owned(),
        "--fresh-board".to_owned(),
    ];
    if let Some(id) = request.plan.strip_prefix("workshop:") {
        args.extend(["--workshop-agent".to_owned(), id.to_owned()]);
    } else {
        let plan = request.plan.as_str();
        let Some(lane) = LANES.iter().position(|lane| *lane == plan) else {
            return Err("unknown seat plan".to_owned());
        };
        if plan == "production" {
            args.extend([
                "--victory".to_owned(),
                "civvis".to_owned(),
                "--industry-first".to_owned(),
            ]);
        } else {
            args.extend(["--victory".to_owned(), plan.to_owned()]);
        }
        for &tag in &deployments()[lane] {
            if !request.without.iter().any(|held| held == tag) {
                args.extend(["--with".to_owned(), tag.to_owned()]);
            }
        }
    }
    for (flag, list) in [("--with", &request.with), ("--without", &request.without)] {
        for tag in list {
            if civvis::ai::gene(tag).is_none() {
                return Err(format!("unknown treatment {tag}"));
            }
            args.extend([flag.to_owned(), tag.to_owned()]);
        }
    }
    if let Some(table) = &request.table {
        args.extend(["--table".to_owned(), table.clone()]);
    }
    Options::read(args)
}

/// Whether a request is proper UTF-8. The Workshop package has this one written by
/// hand, in `Natives.lua`, under this name: the request is still there as the string
/// it was sent as, and Lua searches strings much faster than this memory.
#[inline(never)]
fn is_utf8(request: &[u8]) -> bool {
    std::str::from_utf8(request).is_ok()
}

struct Worker {
    first: Request,
    session: Session,
    last: Option<(u32, u32)>,
    /// `last` before the plan made ahead of its turn.
    before: Option<(u32, u32)>,
    /// A board was answered. After a load even the first one can be an early board: taken
    /// back, it leaves the map that was told with it, and no `last`.
    told: bool,
}

impl Worker {
    fn ask(slot: &mut Option<Box<Self>>, bytes: Vec<u8>) -> Result<String, String> {
        // Only take the byte-wise, repairing path when a localized name or
        // another mod actually supplied broken UTF-8.
        let text = if is_utf8(&bytes) {
            // SAFETY: that is what was just asked.
            std::borrow::Cow::Borrowed(unsafe { std::str::from_utf8_unchecked(&bytes) })
        } else {
            String::from_utf8_lossy(&bytes)
        };
        let (header, lines) = text.split_once('\n').unwrap_or((&text, ""));
        let request: Request = serde_json::from_str(header).map_err(|err| err.to_string())?;
        let stamp = (request.turn, request.frame);
        if matches!(request.format, Output::Roster) {
            use civvis::strategies::{Chassis, ROSTER};
            let players: std::collections::BTreeMap<_, _> = ROSTER
                .iter()
                .filter(|row| row.chassis == Chassis::Deployment && !row.by_name_only())
                .map(|row| (row.id, row.handle))
                .collect();
            return serde_json::to_string(&players).map_err(|err| err.to_string());
        }
        if matches!(request.format, Output::Genome) {
            let opts = options(&request)?;
            return Ok(genome_line(&opts, &live_agent(&opts)?).to_string());
        }
        if lines.is_empty() {
            return Err("missing board events".to_owned());
        }
        let compact = matches!(request.format, Output::Tsv);
        let (ahead, learned) = (request.ahead, request.learned);
        if ahead && !compact {
            return Err("only a compact answer is planned ahead".to_owned());
        }
        if let Some(worker) = slot.as_mut() {
            if worker.first.seat != request.seat
                || worker.first.plan != request.plan
                || worker.first.with != request.with
                || worker.first.without != request.without
                || worker.first.table != request.table
            {
                return Err("reset required before changing seats or plans".to_owned());
            }
            worker.settle_the_early_plan(request.undo);
            if worker.last.is_some_and(|last| stamp <= last) {
                return Err("frame already answered or reset required".to_owned());
            }
        } else {
            let opts = options(&request)?;
            let ai = live_agent(&opts)?;
            *slot = Some(Box::new(Worker {
                first: request,
                session: Session::new(opts, ai, None),
                last: None,
                before: None,
                told: false,
            }));
        }
        let worker = slot.as_mut().unwrap();
        let path = std::path::Path::new("/seat/events.jsonl");
        mirror::append_embedded_board(path, lines, !worker.told, stamp.0);
        if ahead {
            // Only the board, its last row, can be taken back. The rest are facts.
            worker.session.set_aside()?;
        }
        // The journal has them now. Lua keeps every byte this memory ever grew
        // to, times four, so nothing stays that the decision does not need.
        drop(text);
        drop(bytes);
        let answer = worker
            .session
            .embedded_turn(stamp, worker.first.seat, compact, learned);
        civvis::ai::workshop_boards::forget();
        if ahead {
            if answer.is_err() {
                worker.session.take_back();
                return answer;
            }
            worker.before = worker.last;
        } else if answer.is_ok() {
            worker.session.compact_journal(stamp.0);
        } else {
            return answer;
        }
        worker.last = Some(stamp);
        worker.told = true;
        answer
    }

    /// The first request after an early plan says what became of it.
    fn settle_the_early_plan(&mut self, undo: bool) {
        if !self.session.is_ahead() {
            return;
        }
        if undo {
            self.session.take_back();
            self.last = self.before.take();
        } else if let Some((turn, _)) = self.last {
            if self.session.went_ahead(turn) {
                self.session.compact_journal(turn);
            }
        }
    }
}

/// The five columns consumed by the existing Civ VI order dispatcher, in
/// plan order followed by verdicts. An empty cell denotes a SQL NULL.
/// Individual orders whose kind or verb contains TSV control characters
/// (`\t`, `\r`, `\n`, e.g. from a malformed modded identifier) are skipped
/// rather than failing the entire turn batch.
pub(super) fn tsv(stamp: (u32, u32), rows: &[super::Order]) -> Result<String, String> {
    let valid: Vec<&super::Order> = rows
        .iter()
        .filter(|row| {
            let verb = row.verb.as_deref().unwrap_or_default();
            !row.kind.contains(['\t', '\r', '\n']) && !verb.contains(['\t', '\r', '\n'])
        })
        .collect();
    let mut result = format!("{}\t{}\t{}\n", stamp.0, stamp.1, valid.len());
    for row in valid {
        let verb = row.verb.as_deref().unwrap_or_default();
        result.push_str(row.kind);
        result.push('\t');
        if let Some(subject) = row.subject {
            write!(result, "{subject}").unwrap();
        }
        result.push('\t');
        result.push_str(verb);
        result.push('\t');
        if let Some((x, y)) = row.pos {
            write!(result, "{x}\t{y}").unwrap();
        } else {
            result.push('\t');
        }
        result.push('\n');
    }
    Ok(result)
}

#[derive(Default)]
struct Bridge {
    input: Vec<u8>,
    output: String,
    worker: Option<Box<Worker>>,
}
thread_local! {
    static BRIDGE: RefCell<Bridge> = RefCell::new(Bridge::default());
}

/// Only the immutable data shared by all games. A build host can capture the
/// resulting memory image before any seat, map, turn or agent has been created.
#[no_mangle]
pub extern "C" fn init() {
    let _ = civvis::rules::Rules::shared();
    let _ = civvis::leader_roster::all();
    let _ = mirror::Vocabulary::embedded();
    let _ = civvis::ai::ledger_default_on("no-city-limit");
    let _ = deployments();
}

#[no_mangle]
pub extern "C" fn input(bytes: usize) -> *mut u8 {
    BRIDGE.with_borrow_mut(|bridge| {
        bridge.input.resize(bytes, 0);
        bridge.input.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn decide(bytes: usize) -> *const u8 {
    BRIDGE.with_borrow_mut(|bridge| {
        let result = if bytes == bridge.input.len() {
            Worker::ask(&mut bridge.worker, std::mem::take(&mut bridge.input))
        } else {
            Err("request size mismatch".to_owned())
        };
        bridge.output =
            result.unwrap_or_else(|error| serde_json::json!({"error":error}).to_string());
        bridge.output.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    BRIDGE.with_borrow(|bridge| bridge.output.len())
}

#[no_mangle]
pub extern "C" fn reset() {
    BRIDGE.with_borrow_mut(|bridge| *bridge = Bridge::default());
    mirror::append_embedded_events(std::path::Path::new("/seat/events.jsonl"), "", true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsv_skips_malformed_modded_verbs_without_aborting_batch() {
        let rows = vec![
            super::super::Order {
                kind: "research",
                subject: None,
                verb: Some("TECH_POTTERY".into()),
                pos: None,
            },
            super::super::Order {
                kind: "produce",
                subject: Some(65536),
                verb: Some("BUILDING_BAD\tNAME".into()),
                pos: None,
            },
            super::super::Order {
                kind: "civic",
                subject: None,
                verb: Some("CIVIC_CODE_OF_LAWS".into()),
                pos: None,
            },
        ];
        let out = tsv((10, 1), &rows).expect("valid orders must survive a malformed modded verb");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "10\t1\t2");
        assert_eq!(lines.len(), 3);
        assert!(lines[1].starts_with("research\t\tTECH_POTTERY\t"));
        assert!(lines[2].starts_with("civic\t\tCIVIC_CODE_OF_LAWS\t"));
    }
}
