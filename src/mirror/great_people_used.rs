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
//!
//! A city taken after Newton was used never gets his 2 Science, so the state
//! row before each activation is read as well, for the cities held then.
//!
//! The mod writes the row when it gives the order, and the host may not carry it
//! out: after 2,623 of 10,022 rows in 400 games the person still stood there on
//! the next turn, with every charge. Jane Drew was "used" at (31, 15) on turn 164
//! and really used in Ankara. So the state rows after it have the last word.
//!
//! She had both orders on that one turn. A person who can be ordered again was
//! not used by the order before: in all eight such cases where the city that
//! gained can be told, it was the last one's.

use super::{line_ranges_containing_rc, HostStepCtx, StateSnapshot, EVENTS_READ};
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

/// Those who give every building of a kind something: cities we hold as they
/// are used have it, and so do cities we found later.
const GIVE_BUILDINGS: [&str; 5] = [
    "albert_einstein",
    "hypatia",
    "isaac_newton",
    "james_watt",
    "leonardo_da_vinci",
];

/// He gives to the districts of one city that are finished as he acts, and to
/// none that is finished later.
const GIVES_DISTRICTS: &str = "kenzo_tange";

/// Our cities at one time: the host's id for each, and its name. A city that
/// changes hands gets another id.
type Held = BTreeMap<i64, String>;

/// One row that says somebody was used. The name is CIVVIS's own.
#[derive(Clone, Debug)]
struct Used {
    turn: Option<u32>,
    name: String,
    at: Option<(i32, i32)>,
    /// For [`GIVE_BUILDINGS`], what we held then.
    held: Option<Arc<Held>>,
    /// For [`GIVES_DISTRICTS`], where our finished districts were then, AXIAL.
    finished: Option<Arc<BTreeSet<crate::Pos>>>,
    /// The charges they had before, if they were seen.
    charges: Option<i64>,
    /// The last state row read since shows them with as many: not used.
    stands: bool,
    /// No state row of a later turn has been read yet. One of the same turn can
    /// be written before the person goes.
    open: bool,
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
        held: None,
        finished: None,
        charges: None,
        stands: false,
        open: true,
    })
}

/// What a state row says of our cities and of the Great People on the map.
#[derive(Clone, Debug)]
struct Seen {
    turn: u32,
    held: Arc<Held>,
    /// Where our finished districts are, AXIAL.
    finished: Arc<BTreeSet<crate::Pos>>,
    /// The charges each of ours has left.
    people: BTreeMap<String, i64>,
}

/// `None` for a row that is no state.
fn seen(line: &str) -> Option<Seen> {
    #[derive(Deserialize)]
    struct District {
        x: i32,
        y: i32,
        #[serde(default)]
        complete: bool,
    }
    #[derive(Deserialize)]
    struct City {
        id: i64,
        name: String,
        #[serde(default)]
        districts: Vec<District>,
    }
    #[derive(Deserialize)]
    struct Person {
        individual: Option<String>,
        charges: Option<i64>,
    }
    #[derive(Deserialize)]
    struct Unit {
        great_person: Option<Person>,
    }
    #[derive(Deserialize)]
    struct State {
        kind: String,
        turn: u32,
        cities: Vec<City>,
        #[serde(default)]
        units: Vec<Unit>,
    }
    let state = serde_json::from_str::<State>(line).ok()?;
    if state.kind != "state" {
        return None;
    }
    let finished = (state.cities.iter())
        .flat_map(|city| &city.districts)
        .filter(|district| district.complete)
        .map(|district| crate::hex::offset_to_axial(district.x, district.y));
    let finished = Arc::new(finished.collect());
    let cities = state.cities.into_iter();
    let people = state.units.into_iter().filter_map(|unit| {
        let person = unit.great_person?;
        let name = person.individual?;
        let name = name.strip_prefix("GREAT_PERSON_INDIVIDUAL_")?;
        Some((name.to_ascii_lowercase(), person.charges.unwrap_or(0)))
    });
    Some(Seen {
        turn: state.turn,
        held: Arc::new(cities.map(|city| (city.id, city.name)).collect()),
        finished,
        people: people.collect(),
    })
}

/// What a state row with a city in it always says.
const CITY: &str = "\"original_owner\"";

/// What a prefix of the kept log says. Whether somebody still stands is on a
/// state row only while it is whole, and the Workshop's planner cuts a row down
/// when its turn is over. So each row is read once, while it is new.
#[derive(Clone)]
pub(super) struct Kept {
    people: UsedGreatPeople,
    pub(super) read: ReadTo,
}

/// How far a log has been read.
#[derive(Clone, Copy, Default)]
pub(super) struct ReadTo {
    /// Every activation that starts before this byte.
    pub(super) rows: usize,
    /// Every state row that starts before this byte, or nobody asks for it.
    pub(super) states: usize,
}

impl ReadTo {
    /// Is a board whose line starts at `state` still to come?
    fn allows(self, state: usize) -> bool {
        self.rows <= state
    }
}

/// The activations in this log before the state row that starts at
/// `state_start`, after those of the runs this one goes on from.
pub(super) fn through(path: &Path, raw: &str, state_start: usize) -> UsedGreatPeople {
    // Not left in the log meanwhile: the readers below borrow it themselves.
    let mut kept = EVENTS_READ
        .with_borrow_mut(|slot| {
            let read = slot.as_mut().filter(|read| read.is_current_text(raw))?;
            read.people.take()
        })
        .filter(|kept| kept.read.allows(state_start))
        .unwrap_or_else(|| Kept {
            people: UsedGreatPeople::before(path, raw),
            read: ReadTo::default(),
        });
    kept.read = kept.people.read(raw, kept.read, state_start);
    let all = kept.people.clone();
    EVENTS_READ.with_borrow_mut(|slot| {
        if let Some(read) = slot.as_mut().filter(|read| read.is_current_text(raw)) {
            read.people = Some(kept);
        }
    });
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
    let once: BTreeSet<(u32, &str, (i32, i32))> = all
        .iter()
        .filter_map(|used| Some((used.turn?, used.name.as_str(), used.at?)))
        .collect();
    once.into_iter()
        .map(|(_, name, (x, y))| (name.to_string(), crate::hex::offset_to_axial(x, y)))
        .collect()
}

/// Where [`GIVES_DISTRICTS`] acted, AXIAL, once for each of his charges, with the
/// districts that were finished then.
fn tourist_districts(all: &[Used]) -> Vec<(crate::Pos, BTreeSet<crate::Pos>)> {
    let mut once = BTreeMap::new();
    for used in all.iter().filter(|used| used.name == GIVES_DISTRICTS) {
        if let (Some(turn), Some(at)) = (used.turn, used.at) {
            let stood = used.finished.as_deref().cloned().unwrap_or_default();
            once.entry((turn, at)).or_insert(stood);
        }
    }
    once.into_iter()
        .map(|((_, (x, y)), stood)| (crate::hex::offset_to_axial(x, y), stood))
        .collect()
}

/// Which of [`GIVE_BUILDINGS`] each city of `state` came too late for: taken
/// from somebody after they were used, or lost since and taken back. One we
/// founded since has what they give.
fn missed(all: &[Used], state: &StateSnapshot) -> Vec<(crate::Pos, BTreeSet<String>)> {
    let us = i64::from(state.seat.local_player.max(0));
    state
        .cities
        .iter()
        .filter_map(|city| {
            let founded_here = city.original_owner.is_none_or(|founder| founder == us);
            let missed: BTreeSet<String> = all
                .iter()
                .filter(|used| {
                    used.held.as_ref().is_some_and(|held| {
                        !held.contains_key(&city.id)
                            && (!founded_here || held.values().any(|name| *name == city.name))
                    })
                })
                .map(|used| used.name.clone())
                .collect();
            let at = crate::hex::offset_to_axial(city.x, city.y);
            (!missed.is_empty()).then_some((at, missed))
        })
        .collect()
}

/// The same record for a reader that goes through a log row by row, which is
/// how `live_divergence` compares every turn of a game.
#[derive(Clone, Default)]
pub struct UsedGreatPeople {
    used: Vec<Used>,
    /// The last state row read.
    seen: Option<Seen>,
}

impl UsedGreatPeople {
    /// Those of the runs the log at `path` goes on from.
    pub fn before(path: &Path, raw: &str) -> Self {
        Self {
            used: earlier_runs(path, raw),
            seen: None,
        }
    }

    /// The activations of a log before byte `end`, and the state rows that say
    /// something of them: the last one before each, and those after it up to the
    /// next turn. The row that starts at `end` is one of them. It goes on from
    /// where it stopped before, and says how far it has come.
    fn read(&mut self, raw: &str, from: ReadTo, end: usize) -> ReadTo {
        let states = line_ranges_containing_rc(raw, CITY);
        // What `used` asks of the action. Rarer than the kind, and long enough
        // for the Workshop's index of the log.
        let rows = line_ranges_containing_rc(raw, "\"activated");
        let mut next = states.partition_point(|&(start, _)| start < from.states);
        let new = rows.partition_point(|&(start, _)| start < from.rows);
        for &(start, stop) in rows[new..].iter().take_while(|row| row.0 < end) {
            let line = &raw[start..stop];
            if used(line).is_none() {
                continue;
            }
            let before = states.partition_point(|&(state, _)| state < start);
            for n in next..before {
                if self.is_open() || n + 1 == before {
                    self.observe(&raw[states[n].0..states[n].1]);
                }
            }
            next = before;
            self.observe(line);
        }
        let known = states.partition_point(|&(start, _)| start <= end);
        while next < known && self.is_open() {
            self.observe(&raw[states[next].0..states[next].1]);
            next += 1;
        }
        // Somebody may yet be used before another state row comes: then the last
        // one is read. Of one that has been read this is the end, which stays
        // behind it when the row is cut down.
        let states = match known.checked_sub(1).map(|last| states[last]) {
            Some((start, _)) if next < known => start,
            Some((_, stop)) => stop,
            None => 0,
        };
        ReadTo { rows: end, states }
    }

    fn is_open(&self) -> bool {
        self.used.iter().any(|used| used.open)
    }

    /// A row of this log. Any but an activation and a state changes nothing.
    pub fn observe(&mut self, line: &str) {
        if let Some(mut used) = used(line) {
            if let Some(seen) = &self.seen {
                used.charges = seen.people.get(&used.name).copied();
                if GIVE_BUILDINGS.contains(&used.name.as_str()) {
                    used.held = Some(seen.held.clone());
                }
                if used.name == GIVES_DISTRICTS {
                    used.finished = Some(seen.finished.clone());
                }
            }
            self.used.push(used);
        } else if line.contains(CITY) {
            if let Some(seen) = seen(line) {
                self.judge(&seen);
                self.seen = Some(seen);
            }
        }
    }

    /// Who of those just activated still stands there? Of orders in several
    /// places before one row, the last ones count, one for each charge gone.
    fn judge(&mut self, seen: &Seen) {
        let mut later: BTreeMap<String, Vec<Option<(i32, i32)>>> = BTreeMap::new();
        let mut overtaken = Vec::new();
        for (n, used) in self.used.iter().enumerate().rev() {
            let (true, Some(had)) = (used.open, used.charges) else {
                continue;
            };
            let left = seen.people.get(&used.name).copied().unwrap_or(0);
            let places = later.entry(used.name.clone()).or_default();
            if !places.contains(&used.at) {
                places.push(used.at);
            }
            if left < had && places.len() as i64 > (had - left).max(1) {
                overtaken.push(n);
            }
        }
        // Newest first, so the places before them stay as they are.
        for n in overtaken {
            self.used.remove(n);
        }
        for used in self.used.iter_mut().filter(|used| used.open) {
            let left = seen.people.get(&used.name);
            used.stands = left.is_some_and(|&left| used.charges.is_none_or(|had| left >= had));
            used.open = used.turn == Some(seen.turn);
        }
        self.used.retain(|used| used.open || !used.stands);
    }

    /// Put everyone used so far on `state`.
    pub fn record_on(&self, state: &mut StateSnapshot) {
        let used: Vec<Used> = (self.used.iter())
            .filter(|used| !used.stands)
            .cloned()
            .collect();
        state.great_people_used = names(&used);
        state.great_people_used_at = places(&used);
        state.tourist_districts = tourist_districts(&used);
        state.great_people_missed = missed(&used, state);
    }
}

/// `<runs>/<game>-cont2/events.jsonl` goes on from `<game>-cont1`, and that
/// from `<game>`. Newest first.
pub(super) fn runs_before(path: &Path) -> Vec<PathBuf> {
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
            let mut run = UsedGreatPeople::default();
            run.read(&raw, ReadTo::default(), raw.len());
            Some(Arc::new(FinishedRun {
                first_turn: first_turn(&raw),
                used: run.used,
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

/// Everybody our seat has recruited: those used and those still on the map.
/// Antananarivo pays for each, and so does the score.
fn recruited(ctx: &HostStepCtx<'_>) -> Vec<String> {
    let individuals = ctx.state.units.iter().filter_map(|unit| {
        let individual = unit.great_person.as_ref()?.individual.as_deref()?;
        let name = individual.strip_prefix("GREAT_PERSON_INDIVIDUAL_")?;
        Some(name.to_ascii_lowercase())
    });
    let mut everybody = ctx.state.great_people_used.clone();
    everybody.extend(individuals);
    let ours = &ctx.game.rules.great_people;
    everybody.retain(|name| ours.contains_key(name.as_str()));
    everybody.into_iter().collect()
}

/// Before the strategic income and the city yields are compared with the
/// host's: both corrections are what the model still misses after this.
pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    ctx.game.players[0].great_people = recruited(ctx);
    ctx.game
        .set_used_great_people(0, &ctx.state.great_people_used);
    ctx.game
        .set_city_keepsakes(0, &ctx.state.great_people_used_at);
    ctx.game
        .set_tourist_districts(0, &ctx.state.tourist_districts);
    ctx.game
        .set_missed_great_people(0, &ctx.state.great_people_missed);
}

#[cfg(test)]
mod tests;
