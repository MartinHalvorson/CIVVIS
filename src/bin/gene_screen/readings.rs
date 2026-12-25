//! What is read of a game while it is played, a turn at a time, for the rows
//! written when it ends.

use super::*;
use civvis::reasoning::{Journal, Level};
use std::collections::btree_map::Entry;

/// The majors of one game, by player id.
pub(super) struct Seating {
    /// Every major, in the order the profile numbers them.
    pub(super) majors: Vec<usize>,
    /// The seats that draw a genome and are measured.
    pub(super) measured: Vec<usize>,
    /// The rival chairs.
    pub(super) chairs: BTreeSet<usize>,
}

/// One number of every player, read on the first turn at or after `turn`.
struct AtTurn<T> {
    turn: u32,
    read: fn(&Game, usize) -> T,
    players: Option<Vec<T>>,
}

impl<T: Copy> AtTurn<T> {
    fn new(turn: u32, read: fn(&Game, usize) -> T) -> AtTurn<T> {
        AtTurn {
            turn,
            read,
            players: None,
        }
    }

    fn note(&mut self, game: &Game) {
        if self.players.is_none() && game.turn >= self.turn {
            let players = 0..game.players.len();
            self.players = Some(players.map(|pid| (self.read)(game, pid)).collect());
        }
    }

    /// The reading, or `None` when the game ended before the turn.
    fn of(&self, pid: usize) -> Option<T> {
        self.players.as_ref().map(|players| players[pid])
    }

    /// The reading, or the final number of a game that ended before the turn.
    fn or_final(&self, world: &Game, pid: usize) -> T {
        self.of(pid).unwrap_or_else(|| (self.read)(world, pid))
    }
}

fn techs(game: &Game, pid: usize) -> usize {
    game.players[pid].techs.len()
}

fn cities(game: &Game, pid: usize) -> usize {
    game.player_city_ids(pid).len()
}

/// The cities `pid` founded and somebody else holds, and those it has taken.
pub(super) fn cities_lost_and_taken(game: &Game, pid: usize) -> (usize, usize) {
    let lost = game
        .cities
        .values()
        .filter(|city| city.original_owner == pid && city.owner != pid)
        .count();
    (lost, counter(game, pid, "captures"))
}

/// One of `pid`'s running counts, zero when the game never opened it.
pub(super) fn counter(game: &Game, pid: usize, name: &str) -> usize {
    let count = game.players[pid].counters.get(name).copied();
    count.unwrap_or(0).max(0) as usize
}

/// ⭐ `--journal`: the reasoning of the measured seats and of the seat
/// `--live-genome` pins, drained every turn so the ring
/// (`reasoning::RING_CAPACITY`) never drops one.
struct JournalLog {
    journal: Journal,
    cursor: u64,
    lines: Vec<String>,
}

impl JournalLog {
    fn note(&mut self) {
        self.cursor = drain_journal(&self.journal, self.cursor, &mut self.lines);
    }
}

/// What one major did, as its row will tell it.
#[derive(Clone, Default)]
struct SeatReadings {
    /// The land it started on.
    starting_land: Vec<f64>,
    trajectory: Vec<civvis::ai::player::PaceSample>,
    trace: Vec<TraceSample>,
    /// ⭐ The edge ledger's marks (`edge_ledger::MARKS`), on the game's clock.
    edge_marks: Vec<edge_ledger::EdgeMark>,
    /// The turn each space project was first seen finished.
    project_turns: BTreeMap<String, u32>,
    war_starts: Vec<u32>,
    /// The first and last turn of each war both sides outlived.
    war_peaces: Vec<[u32; 2]>,
    /// The majors it is at war with, and since when.
    at_war_with: BTreeMap<usize, u32>,
    /// The turns it founded its second and third city.
    city_milestones: [Option<u32>; 2],
    statue: StatueRoad,
    aid_requests: Vec<AidRequest>,
    race_log: Vec<String>,
}

pub(super) struct Readings<'a> {
    profile: &'a Profile,
    seating: &'a Seating,
    /// By player id; only the majors' are written.
    seats: Vec<SeatReadings>,
    moods: rival_moods::Census,
    journal: Option<JournalLog>,
    edge_due: Vec<(u32, u32)>,
    /// ⭐ THE SCIENCE-PACE READ: every seat's tech count at the start of the
    /// turn equivalent to Standard turn `SCIENCE_PACE_STANDARD_TURN` on this
    /// batch's clock. The row of a game that ends before it carries the final
    /// count, which is what the seat knew then.
    techs_at_pace: AtTurn<usize>,
    cities_at_pace: AtTurn<usize>,
    built_at_pace: AtTurn<(usize, f64)>,
    /// The opening band, read the same way at its own mark. See
    /// `OPENING_BAND_STANDARD_TURN`.
    cities_at_band: AtTurn<usize>,
    /// The same two readings at the RAW turns the live ladder uses, for the
    /// fidelity ledger. See `LIVE_BAND_GAME_TURN`.
    cities_at_live_band: AtTurn<usize>,
    techs_at_live_pace: AtTurn<usize>,
    /// ⭐ The live ladder's war census ends at raw turn 100.
    lost_and_taken_at_100: AtTurn<(usize, usize)>,
}

impl<'a> Readings<'a> {
    pub(super) fn new(
        world: &Game,
        profile: &'a Profile,
        seating: &'a Seating,
        moods: rival_moods::Census,
        journal: Option<Journal>,
    ) -> Readings<'a> {
        let pace = world.standard_duration(SCIENCE_PACE_STANDARD_TURN);
        let band = world.standard_duration(OPENING_BAND_STANDARD_TURN);
        Readings {
            profile,
            seating,
            seats: starting_land::of(world)
                .into_iter()
                .map(|starting_land| SeatReadings {
                    starting_land,
                    ..SeatReadings::default()
                })
                .collect(),
            moods,
            journal: journal.map(|journal| JournalLog {
                journal,
                cursor: 0,
                lines: Vec::new(),
            }),
            edge_due: edge_ledger::due_marks(world.game_speed),
            techs_at_pace: AtTurn::new(pace, techs),
            cities_at_pace: AtTurn::new(pace, cities),
            built_at_pace: AtTurn::new(pace, unit_ledger::built),
            cities_at_band: AtTurn::new(band, cities),
            cities_at_live_band: AtTurn::new(LIVE_BAND_GAME_TURN, cities),
            techs_at_live_pace: AtTurn::new(LIVE_PACE_GAME_TURN, techs),
            lost_and_taken_at_100: AtTurn::new(100, cities_lost_and_taken),
        }
    }

    /// ⭐ `--trace` / `--rival-war-pace`: whether each measured seat's row
    /// carries the live ladder's war census.
    fn counts_wars(&self) -> bool {
        self.profile.trace
            || self.profile.rival_war_pace.is_some()
            || self.profile.rival_walls.is_some()
    }

    /// Read the board as a turn opens.
    pub(super) fn note(&mut self, game: &Game) {
        test_observe(game);
        if self.profile.rival_mod.is_some() {
            for &seat in &self.seating.measured {
                let chairs = self.seating.chairs.iter().copied();
                self.moods.note(game, seat, chairs);
            }
        }
        if self.counts_wars() {
            self.note_wars(game);
            self.lost_and_taken_at_100.note(game);
        }
        if let Some(journal) = &mut self.journal {
            journal.note();
        }
        for &seat in &self.seating.majors {
            let readings = &mut self.seats[seat];
            if self.profile.trace {
                for project in &game.players[seat].science_projects {
                    readings
                        .project_turns
                        .entry(project.to_string())
                        .or_insert(game.turn);
                }
                if TRACE_TURNS.contains(&game.turn) {
                    readings.trace.push(TraceSample::observe(game, seat));
                }
            }
            if game.turn.is_multiple_of(25) {
                let sample = civvis::ai::player::PaceSample::observe(game, seat);
                readings.trajectory.push(sample);
            }
            note_city_milestones(&mut readings.city_milestones, cities(game, seat), game.turn);
            note_statue_marks(&mut readings.statue, game, seat);
            note_aid_request(&mut readings.aid_requests, game, seat);
            if self.seating.measured.contains(&seat) {
                note_race(&mut readings.race_log, game, seat);
            }
        }
        while let Some(&(mark, turn)) = self.edge_due.first() {
            if game.turn < turn {
                break;
            }
            self.edge_due.remove(0);
            for (seat, sample) in edge_ledger::observe(game, &self.seating.majors, mark) {
                self.seats[seat].edge_marks.push(sample);
            }
        }
        self.techs_at_pace.note(game);
        self.cities_at_pace.note(game);
        self.built_at_pace.note(game);
        self.cities_at_band.note(game);
        self.cities_at_live_band.note(game);
        self.techs_at_live_pace.note(game);
    }

    /// The turns each measured seat entered a war with another major, and
    /// the wars that ended with both alive.
    fn note_wars(&mut self, game: &Game) {
        for &seat in &self.seating.measured {
            let readings = &mut self.seats[seat];
            for &other in &self.seating.majors {
                let at_war = other != seat && game.is_at_war(seat, other);
                if !at_war {
                    if let Some(start) = readings.at_war_with.remove(&other) {
                        if game.players[seat].alive && game.players[other].alive {
                            readings.war_peaces.push([start, game.turn]);
                        }
                    }
                } else if let Entry::Vacant(war) = readings.at_war_with.entry(other) {
                    war.insert(game.turn);
                    readings.war_starts.push(game.turn);
                }
            }
        }
    }

    /// Take the last thoughts of the game and write the journal to `path`.
    pub(super) fn write_journal(&mut self, path: &str) {
        let Some(journal) = &mut self.journal else {
            return;
        };
        journal.note();
        if let Err(error) = std::fs::write(path, journal.lines.join("\n") + "\n") {
            eprintln!("cannot write {path}: {error}");
        }
    }

    /// Move what was read of `seat` onto its row. `world` is the finished game.
    pub(super) fn write_onto(&mut self, row: &mut Row, world: &Game, seat: usize) {
        let counts_wars = self.counts_wars() && self.seating.measured.contains(&seat);
        let readings = std::mem::take(&mut self.seats[seat]);
        row.starting_land = readings.starting_land;
        row.trajectory = readings.trajectory;
        row.trace = readings.trace;
        row.edge_marks = readings.edge_marks;
        row.project_turns = readings.project_turns;
        row.race_log = readings.race_log;
        (row.rival_moods, row.rival_openings, row.rival_contacts) = self.moods.take(seat);
        if counts_wars {
            row.war_starts = readings.war_starts;
            row.war_peaces = readings.war_peaces;
            let marks = self.lost_and_taken_at_100.of(seat);
            row.cities_lost_100 = marks.map(|(lost, _)| lost);
            row.cities_taken_100 = marks.map(|(_, taken)| taken);
        }
        row.techs_150 = Some(self.techs_at_pace.or_final(world, seat));
        row.cities_60 = Some(self.cities_at_band.or_final(world, seat));
        row.cities_150 = Some(self.cities_at_pace.or_final(world, seat));
        let (districts, production) = self.built_at_pace.or_final(world, seat);
        row.districts_150 = Some(districts);
        row.production_150 = Some(production);
        // ⚠ `None` rather than the final count when the game ended before the
        // mark: the live side records nothing for a run that never reached it,
        // and a fallback here would compare a finished game with an unfinished
        // one.
        row.cities_at_game_turn_60 = self.cities_at_live_band.of(seat);
        row.techs_at_game_turn_150 = self.techs_at_live_pace.of(seat);
        [row.city_two_turn, row.city_three_turn] = readings.city_milestones;
        let statue = readings.statue;
        [
            row.statue_civic_turn,
            row.statue_harbor_turn,
            row.statue_started_turn,
            row.statue_built_turn,
        ] = statue.marks;
        if statue.building_turns > 0 {
            row.statue_build_turns = Some(statue.building_turns);
            row.statue_city_production =
                Some(statue.building_production / f64::from(statue.building_turns));
        }
        row.aid_requests = readings.aid_requests;
    }
}

/// One seat's road to the Statue of Liberty: the first turn of each step
/// (Civil Engineering, a Harbor, Production in the Statue, the finished
/// Statue; see `Row::statue_civic_turn`), and the turns and Production its
/// building city put in.
#[derive(Clone, Copy, Default)]
struct StatueRoad {
    marks: [Option<u32>; 4],
    building_turns: u32,
    building_production: f64,
}

/// Record the first turn of each step on a seat's road to the Statue, and every
/// turn one of its cities has the Statue at the head of its queue.
fn note_statue_marks(road: &mut StatueRoad, game: &Game, seat: usize) {
    if let Some(city) = game.player_city_ids(seat).into_iter().find(|cid| {
            game.cities.get(cid).is_some_and(|city| {
                city.queue.first().is_some_and(|item| {
                    matches!(item, civvis::game::Item::Wonder { wonder, .. } if wonder.as_str() == "statue_of_liberty")
                })
            })
        }) {
            road.building_turns += 1;
            road.building_production += game.city_yields(city).production;
        }
    let mark = &mut road.marks;
    if mark.iter().all(Option::is_some) {
        return;
    }
    let cities: Vec<_> = game
        .player_city_ids(seat)
        .into_iter()
        .filter_map(|cid| game.cities.get(&cid))
        .collect();
    let reached = [
        game.players[seat]
            .civics
            .contains(&civvis::name!("civil_engineering")),
        cities
            .iter()
            .any(|city| game.city_has_district_family(city, civvis::name!("harbor"))),
        statue_progress(game, seat) > 0.0,
        cities.iter().any(|city| {
            city.wonders
                .keys()
                .any(|wonder| wonder.as_str() == "statue_of_liberty")
        }),
    ];
    for (slot, now) in mark.iter_mut().zip(reached) {
        if slot.is_none() && now {
            *slot = Some(game.turn);
        }
    }
}

/// Follow the Aid Request that is running, for one seat: a new entry the turn
/// it opens, and its scores every turn after.
fn note_aid_request(requests: &mut Vec<AidRequest>, game: &Game, seat: usize) {
    let Some(running) = game.aid_requests.last() else {
        return;
    };
    if requests.last().is_none_or(|last| last.ends != running.ends) {
        requests.push(AidRequest {
            opened: game.turn,
            ends: running.ends,
            target: running.target,
            ..AidRequest::default()
        });
    }
    let request = requests.last_mut().expect("just pushed");
    request.ours = running.scores.get(&seat).copied().unwrap_or(0.0);
    request.best_rival = running
        .scores
        .iter()
        .filter(|(pid, _)| **pid != seat)
        .map(|(_, score)| *score)
        .fold(0.0, f64::max);
}

/// Note the turns a seat founded its second and third city: the turn before the
/// first one that opens with `count` cities.
pub(super) fn note_city_milestones(marks: &mut [Option<u32>; 2], count: usize, turn: u32) {
    for (mark, needed) in marks.iter_mut().zip([2, 3]) {
        if mark.is_none() && count >= needed {
            *mark = Some(turn.saturating_sub(1));
        }
    }
}

pub(super) fn drain_journal(journal: &Journal, cursor: u64, lines: &mut Vec<String>) -> u64 {
    let delta = journal.since(cursor);
    for thought in delta.thoughts {
        if thought.level > Level::Decision {
            continue;
        }
        let detail = if thought.detail.is_empty() {
            String::new()
        } else {
            format!(" | {}", thought.detail)
        };
        lines.push(format!(
            "t{} p{} {:?} {}{detail}",
            thought.turn, thought.player, thought.topic, thought.headline
        ));
    }
    delta.cursor
}

/// Scratch: what the next launch waits for, one line a turn from the first
/// Rocketry on.
fn note_race(log: &mut Vec<String>, game: &Game, seat: usize) {
    let player = &game.players[seat];
    // One line for each technology learned: its turn, its cost here, and the
    // first launch goal that needs it.
    if player.alive {
        let road = |goal: &str| {
            let mut need = std::collections::BTreeSet::new();
            let mut open = vec![goal.to_string()];
            while let Some(tech) = open.pop() {
                if need.insert(tech.clone()) {
                    let spec = game.rules.techs.iter().find(|(n, _)| n.as_str() == tech);
                    if let Some((_, spec)) = spec {
                        open.extend(spec.requires.iter().map(|n| n.to_string()));
                    }
                }
            }
            need
        };
        let known: std::collections::BTreeSet<String> = log
            .iter()
            .filter_map(|line| line.strip_prefix("L ")?.split(' ').nth(1).map(str::to_string))
            .collect();
        let new: Vec<String> = player
            .techs
            .iter()
            .map(|tech| tech.to_string())
            .filter(|tech| !known.contains(tech))
            .collect();
        for tech in new {
            let cost = game
                .rules
                .techs
                .iter()
                .find(|(n, _)| n.as_str() == tech)
                .map_or(0.0, |(_, spec)| spec.cost);
            log.push(format!("L {} {tech} {cost:.0}", game.turn));
        }
        if game.turn % 10 == 0 || log.len() < 3 {
            log.retain(|line| !line.starts_with("R "));
            for goal in ["rocketry", "satellites", "nanotechnology", "smart_materials", "offworld_mission"] {
                let need: Vec<String> = road(goal).into_iter().collect();
                log.push(format!("R {goal} {}", need.join(",")));
            }
        }
    }
    if !player.alive || !player.techs.contains(&civvis::name!("rocketry")) {
        return;
    }
    let next = [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
        "exoplanet_expedition",
        "terrestrial_laser_station",
    ]
    .into_iter()
    .find(|project| !player.science_projects.contains(*project))
    .unwrap_or("none");
    let known = game
        .rules
        .projects
        .iter()
        .find(|(name, _)| name.as_str() == next)
        .and_then(|(_, spec)| spec.tech)
        .is_none_or(|tech| player.techs.contains(&tech));
    let rank = {
        let mut all: Vec<(f64, u32)> = game
            .player_city_ids(seat)
            .into_iter()
            .map(|cid| (game.city_yields(cid).production, cid))
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all
    };
    let mut pads = Vec::new();
    for (index, (production, cid)) in rank.iter().enumerate() {
        let city = &game.cities[cid];
        let pad = game.city_has_district_family(city, civvis::name!("spaceport"));
        let building_pad = city.queue.first().is_some_and(|item| format!("{item:?}").contains("spaceport"));
        if !pad && !building_pad {
            continue;
        }
        let item = city.queue.first();
        let shown = item.map(|item| format!("{item:?}")).unwrap_or_default();
        let cost = item.map_or(0.0, |item| game.item_cost_for_city(seat, *cid, item));
        pads.push(format!(
            "{{{}rank {} prod {:.0} stock {:.0} cost {:.0} doing {}}}",
            if pad { "" } else { "BUILDING-PAD " },
            index + 1,
            production,
            city.production,
            cost,
            shown
        ));
    }
    let mut spent: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (production, cid) in &rank {
        let city = &game.cities[cid];
        let campus = game.city_has_district_family(city, civvis::name!("campus"));
        let kind = city.queue.first().map_or("nothing".to_string(), |item| {
            let shown = format!("{item:?}");
            let name = shown.split('"').nth(1).unwrap_or("").to_string();
            let kind = shown.split(' ').next().unwrap_or("").to_string();
            if kind == "Project" || matches!(name.as_str(), "spaceport" | "library" | "university" | "research_lab") {
                name
            } else {
                kind
            }
        });
        let entry = spent.entry(kind).or_default();
        entry.0 += production;
        if campus {
            entry.1 += production;
        }
    }
    log.push(format!(
        "S t{} next={next} known={known} {}",
        game.turn,
        spent
            .iter()
            .map(|(kind, (all, campus))| format!("{kind}:{all:.0}:{campus:.0}"))
            .collect::<Vec<_>>()
            .join(" ")
    ));
    log.push(format!(
        "t{} next={next} known={known} techs={} speed={:.0} dist={:.0} best={:.0} total={:.0} sci={:.0} treasury={:.0} research={:?} pads={}",
        game.turn,
        player.techs.len(),
        game.exoplanet_speed(seat),
        game.science_victory_points(seat),
        rank.first().map_or(0.0, |x| x.0),
        rank.iter().map(|x| x.0).sum::<f64>(),
        rank.iter().map(|x| game.city_yields(x.1).science).sum::<f64>(),
        player.gold,
        player.research,
        pads.join(" ")
    ));
}
