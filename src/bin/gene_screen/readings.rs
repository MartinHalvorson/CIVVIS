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
    /// The deepest level a line is kept at: decisions, or with
    /// `--journal-detail` the working under them too.
    depth: Level,
    lines: Vec<String>,
}

impl JournalLog {
    fn note(&mut self) {
        self.cursor = drain_journal(&self.journal, self.cursor, self.depth, &mut self.lines);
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
    /// What became of every seat's Settlers (`settler_fates.rs`).
    settlers: settler_fates::Tally,
    /// The raw turn each world era after the first began.
    world_eras: Vec<u32>,
    mahabodhi: MahabodhiRace,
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
                depth: if profile.journal_detail {
                    Level::Detail
                } else {
                    Level::Decision
                },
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
            settlers: settler_fates::Tally::default(),
            world_eras: Vec::new(),
            mahabodhi: MahabodhiRace::default(),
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
        let board = settler_fates::Board::of(game);
        self.settlers.note(&board, |a, b| game.wdist(a, b));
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
        if std::env::var_os("HX_SETL").is_some() && game.turn <= 125 {
            for u in game.units.values().filter(|u| u.kind.as_str() == "settler") {
                let foe = game
                    .units
                    .values()
                    .filter(|e| game.is_at_war(u.owner, e.owner) && e.owner != u.owner)
                    .map(|e| game.wdist(e.pos, u.pos))
                    .min()
                    .unwrap_or(99);
                let guard = game.units.values().any(|e| {
                    e.owner == u.owner && e.id != u.id && e.pos == u.pos && e.kind.as_str() != "builder"
                });
                println!("SET {} {} {} {} {} {} foe {} guard {}", hx_seed(), game.turn, u.owner, u.id, u.pos.0, u.pos.1, foe, guard);
            }
            for c in game.cities.values() {
                println!("CITY {} {} {} {} {} {}", hx_seed(), game.turn, c.owner, c.id, c.pos.0, c.pos.1);
            }
        }
        if std::env::var_os("HX_WASTE").is_some() && game.turn % 25 == 0 {
            HX_LINES.with_borrow_mut(|lines| {
                for &seat in &self.seating.majors {
                    let mut kinds = std::collections::BTreeMap::<String, f64>::new();
                    let mut made = 0.0;
                    for c in game.cities.values().filter(|c| c.owner == seat) {
                        made += game.city_yields(c.id).production;
                        for (key, value) in &c.production_progress {
                            let kind = key.split(':').next().unwrap_or("?").to_string();
                            *kinds.entry(kind).or_default() += *value;
                        }
                    }
                    let count = |name: &str| game.players[seat].counters.get(name).copied().unwrap_or(0);
                    lines.push(format!("W {} {seat} {made:.0} {} {} {kinds:.0?} F {:.0} {} G {:.0}", game.turn, count("hx_wonders_lost"),
                        count("hx_wonder_lost"), game.players[seat].faith, game.players[seat].religion.is_some(), game.players[seat].gold));
                }
            });
        }
        if std::env::var_os("HX_LUX").is_some() && game.turn % 5 == 0 && game.turn <= 80 {
            // Each seat: luxuries owned and unimproved, by whether they can be improved now, and what they are.
            for &seat in &self.seating.majors {
                let cities: Vec<_> = game.cities.values().filter(|c| c.owner == seat).collect();
                let mut can = Vec::new();
                let mut cannot = Vec::new();
                for c in &cities {
                    for pos in &c.owned_tiles {
                        let Some(t) = game.map.get(*pos).filter(|t| t.improvement.is_none() && t.district.is_none() && t.wonder.is_none() && *pos != c.pos) else { continue };
                        let Some(r) = t.resource.filter(|r| game.rules.resources.get(r.as_str()).is_some_and(|x| x.class == "luxury")) else { continue };
                        if game.has_valid_builder_improvement(seat, *pos) { can.push(r.to_string()) } else { cannot.push(r.to_string()) }
                    }
                }
                let builders: i64 = game.units.values().filter(|u| u.owner == seat && u.kind.as_str() == "builder").map(|u| i64::from(u.charges)).sum();
                println!("LUX {} {seat} cities {} short {} builders {builders} can {} cannot {}", game.turn, cities.len(), cities.iter().filter(|c| game.city_amenity_surplus(c) < 0).count(),
                    if can.is_empty() { "-".into() } else { can.join(",") }, if cannot.is_empty() { "-".into() } else { cannot.join(",") });
            }
        }
        if std::env::var_os("HX_AUD").is_some() && game.turn % 25 == 0 {
            let lux = |t: &civvis::world::Tile| {
                t.resource.filter(|r| game.rules.resources.get(r.as_str()).is_some_and(|x| x.class == "luxury"))
            };
            let mut hold = std::collections::BTreeMap::<usize, std::collections::BTreeMap<String, usize>>::new();
            for &seat in &self.seating.majors {
                let own = hold.entry(seat).or_default();
                for c in game.cities.values().filter(|c| c.owner == seat) {
                    for pos in &c.owned_tiles {
                        if let Some(t) = game.map.get(*pos) {
                            if let Some(r) = lux(t) {
                                if t.improvement.is_some() && !t.pillaged || *pos == c.pos {
                                    *own.entry(r.to_string()).or_default() += 1;
                                }
                            }
                        }
                    }
                }
            }
            for &seat in &self.seating.majors {
                let cities: Vec<_> = game.cities.values().filter(|c| c.owner == seat).collect();
                if cities.is_empty() { continue; }
                let (mut raw, mut fresh) = (0, std::collections::BTreeSet::new());
                for c in &cities {
                    for pos in &c.owned_tiles {
                        if let Some(r) = game.map.get(*pos).filter(|t| t.improvement.is_none() && t.district.is_none() && t.wonder.is_none() && *pos != c.pos).and_then(|t| lux(t)) {
                            raw += 1;
                            if !hold[&seat].contains_key(r.as_str()) { fresh.insert(r.to_string()); }
                        }
                    }
                }
                let spare = hold[&seat].values().map(|n| n - 1).sum::<usize>();
                let wanted = hold[&seat].iter().filter(|(k, n)| **n > 1 && self.seating.majors.iter().any(|o| *o != seat && !game.is_at_war(seat, *o) && game.players[seat].met.contains(o) && !hold[o].contains_key(*k))).count();
                let sur: Vec<String> = cities.iter().map(|c| format!("{}:{}:{:.1}", c.pop, game.city_amenity_surplus(c), game.city_housing_headroom(c))).collect();
                println!("AUD {} {seat} kinds {} bought {} raw {raw} newraw {} spare {spare} wanted {wanted} gold {:.0} cities {}", game.turn, hold[&seat].len(), game.bought_luxuries(seat), fresh.len(), game.players[seat].gold, sur.join(","));
            }
        }
        if std::env::var_os("HX_BLD").is_some() && game.turn <= 140 {
            HX_LINES.with_borrow_mut(|lines| {
                for &seat in &self.seating.majors {
                    let mut line = format!("B {} {}", game.turn, seat);
                    let (mut open, mut worked) = (0, 0);
                    for c in game.cities.values().filter(|c| c.owner == seat) {
                        worked += c.pop;
                        for pos in &c.owned_tiles {
                            let plain = game.map.get(*pos).is_some_and(|t| t.improvement.is_none());
                            if plain && game.has_valid_builder_improvement(seat, *pos) {
                                open += 1;
                            }
                        }
                    }
                    line += &format!(" {open} {worked} {}", game.unimproved_worked_tiles_hx(seat));
                    for u in game.units.values() {
                        if u.owner == seat && u.kind.as_str() == "builder" {
                            line += &format!(" {},{},{},{}", u.id, u.pos.0, u.pos.1, u.charges);
                        }
                    }
                    lines.push(line);
                }
            });
        }
        if std::env::var_os("HX_DUMP").is_some() && [25, 50, 75, 100, 125].contains(&game.turn) {
            for &seat in &self.seating.majors {
                hx_dump(game, seat);
            }
        }
        note_world_eras(&mut self.world_eras, game.world_era, game.turn);
        self.mahabodhi.note(game);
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
        if seat == 0 {
            row.scratch = HX_LINES.take();
        }
        row.trace = readings.trace;
        row.edge_marks = readings.edge_marks;
        row.project_turns = readings.project_turns;
        row.world_era_turns = self.world_eras.clone();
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
        self.mahabodhi.write_onto(row, world, seat);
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
        let board = settler_fates::Board::of(world);
        self.settlers.close(&board, |a, b| world.wdist(a, b));
        row.settler_fates = Some(self.settlers.of(seat));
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

/// Note the turn each world era after the first is first seen: `eras[0]` is
/// the turn the second era began. A game that opens in a later era, or skips
/// one between two readings, dates the eras it passed with the turn it was
/// seen past them.
pub(super) fn note_world_eras(eras: &mut Vec<u32>, world_era: usize, turn: u32) {
    while eras.len() < world_era {
        eras.push(turn);
    }
}

/// Who first built the Mahabodhi Temple and on which raw turn, read from the
/// real board as each turn opens (`Row::mahabodhi_temple`).
#[derive(Clone, Copy, Default)]
pub(super) struct MahabodhiRace(Option<(u32, usize)>);

impl MahabodhiRace {
    pub(super) fn note(&mut self, game: &Game) {
        if self.0.is_none() {
            self.0 = wonder_owner(game, MAHABODHI_TEMPLE).map(|builder| (game.turn, builder));
        }
    }

    /// Name the builder on `seat`'s row, not the last holder: a wonder can
    /// drown or burn with its city, and its points stay where they went. A
    /// wonder never seen standing leaves the row as the finished board has it.
    pub(super) fn write_onto(&self, row: &mut Row, world: &Game, seat: usize) {
        if let Some((turn, builder)) = self.0 {
            row.mahabodhi_built_turn = Some(turn);
            row.mahabodhi_temple = Some(whose(world, seat, builder));
        }
    }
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

/// `--journal`: append every thought after `cursor` that is no deeper than
/// `depth`, as `t<turn> p<player> <topic> <headline> | <detail>`. A line of
/// working under a decision (`Level::Detail`) carries `·` before its headline
/// and the tile it is about after it. Returns the cursor to ask with next.
pub(super) fn drain_journal(
    journal: &Journal,
    cursor: u64,
    depth: Level,
    lines: &mut Vec<String>,
) -> u64 {
    let delta = journal.since(cursor);
    for thought in delta.thoughts {
        if thought.level > depth {
            continue;
        }
        let working = thought.level > Level::Decision;
        let detail = if thought.detail.is_empty() {
            String::new()
        } else {
            format!(" | {}", thought.detail)
        };
        let mark = if working { "· " } else { "" };
        let at = match thought.focus {
            Some(tile) if working => format!(" @ {tile:?}"),
            _ => String::new(),
        };
        lines.push(format!(
            "t{} p{} {:?} {mark}{}{detail}{at}",
            thought.turn, thought.player, thought.topic, thought.headline
        ));
    }
    delta.cursor
}

/// Throwaway: one seat's empire, city by city.
thread_local! {
    static HX_LINES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn hx_dump(g: &Game, pid: usize) {
    let p = &g.players[pid];
    let units = |kind: &str| {
        g.units.values().filter(|u| u.owner == pid && u.kind.as_str() == kind).count()
    };
    println!(
        "== S{} T{} seat {} {} techs {} civics {} gold {:.0} (+{:.0}) faith {:.0} favor {:.0} routes {}/{} builders {} settlers {} units {} gov {:?} pol {:?} governors {}",
        g.seed, g.turn, pid, p.civ, p.techs.len(), p.civics.len(), p.gold, p.gold_per_turn, p.faith,
        p.diplomatic_favor, units("trader"), g.trade_capacity(pid), units("builder"),
        units("settler"), g.units.values().filter(|u| u.owner == pid).count(), p.government,
        p.policies, p.governors.len()
    );
    for c in g.cities.values().filter(|c| c.owner == pid) {
        let y = g.city_yields(c.id);
        let mut improved = 0;
        let mut plain = 0;
        for pos in &c.owned_tiles {
            if let Some(t) = g.map.get(*pos) {
                if t.improvement.is_some() { improved += 1 } else { plain += 1 }
            }
        }
        println!(
            "   {:14} pop {:2} hous {:4.1} amen {:+} | f{:.0} p{:.0} g{:.0} s{:.0} c{:.0} f{:.0} | tiles {} improved {} | {:?} | {:?} | {:?} | {:?}",
            c.name, c.pop, g.city_housing(c),
            g.city_amenities(c) - Game::city_amenities_required(c),
            y.food, y.production, y.gold, y.science, y.culture, y.faith,
            improved + plain, improved,
            c.districts.keys().map(|n| n.to_string()).collect::<Vec<_>>(),
            c.buildings.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
            c.wonders.keys().map(|n| n.to_string()).collect::<Vec<_>>(),
            c.queue.first(),
        );
    }
}


fn hx_seed() -> u64 {
    civvis::game::HX_TRUE_SEED.get()
}
