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
    /// EXPERIMENT: the districts whose site was weighed, by city and tile.
    weighed_sites: BTreeSet<(u32, civvis::Pos)>,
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
                // EXPERIMENT: Oxford University's steps, and the technologies of the last
                // launches.
                {
                    let oxford = civvis::name!("oxford_university");
                    let urbanization = civvis::name!("urbanization");
                    if game.players[seat].civics.contains(&urbanization) {
                        readings
                            .project_turns
                            .entry("ox:civic".to_string())
                            .or_insert(game.turn);
                    }
                    for cid in game.player_city_ids(seat) {
                        let city = &game.cities[&cid];
                        let begun = matches!(city.queue.first(), Some(civvis::game::Item::Wonder { wonder, .. }) if *wonder == oxford);
                        for (step, done) in [
                            ("ox:begun", begun),
                            ("ox:held", city.wonders.contains_key(&oxford)),
                        ] {
                            if done {
                                readings
                                    .project_turns
                                    .entry(step.to_string())
                                    .or_insert(game.turn);
                            }
                        }
                    }
                    // Every civic and its turn: what is bought before a third-tier government.
                    for civic in game.players[seat].civics.iter() {
                        let key = format!("spcivic:{}", civic.as_str());
                        readings.project_turns.entry(key).or_insert(game.turn);
                    }
                    for tech in [
                        civvis::name!("satellites"),
                        civvis::name!("nanotechnology"),
                        civvis::name!("smart_materials"),
                        civvis::name!("offworld_mission"),
                        civvis::name!("military_engineering"),
                        civvis::name!("metal_casting"),
                        civvis::name!("ballistics"),
                        civvis::name!("siege_tactics"),
                        civvis::name!("industrialization"),
                        civvis::name!("steel"),
                        civvis::name!("combustion"),
                        civvis::name!("chemistry"),
                        civvis::name!("flight"),
                    ] {
                        if game.players[seat].techs.contains(&tech) {
                            let key = format!("sptech:{}", tech.as_str());
                            readings.project_turns.entry(key).or_insert(game.turn);
                        }
                    }
                }
                // EXPERIMENT: every Great Person and the turn they came, and who was on offer.
                for person in &game.players[seat].great_people {
                    let key = format!("gp:{person}");
                    readings.project_turns.entry(key).or_insert(game.turn);
                }
                if counter(game, seat, "exp_ledger") > 0
                    && game.turn >= 60
                    && game.turn.is_multiple_of(5)
                {
                    for (name, sum) in game.exp_people_report(seat) {
                        let key = format!("gpo{}:{name}", game.turn);
                        readings.project_turns.insert(key, sum.max(0.0) as u32);
                    }
                }
                // EXPERIMENT: the turn each step to the Colosseum is done.
                if counter(game, seat, "exp_colosseum") > 0 && game.turn < 120 {
                    for (step, made) in steps_to_the_colosseum(game, seat) {
                        readings
                            .project_turns
                            .entry(step.to_string())
                            .or_insert(made);
                    }
                    if let Some(why) = what_holds_the_colosseum(game, seat) {
                        *readings.project_turns.entry(why).or_insert(0) += 1;
                    }
                }
                // EXPERIMENT: each district's points against the best site its city had,
                // on the turn it is founded; tenths, with 10,000 added.
                if game.turn <= 125 {
                    let mark = [60, 80, 100, 125].contains(&game.turn);
                    let mut told: BTreeMap<String, f64> = BTreeMap::new();
                    for (cid, name, family, pos, done, now) in game.exp_paid_districts(seat) {
                        let family = family.as_str();
                        if mark && done {
                            let key = format!("am{}:ad:{family}", game.turn);
                            *told.entry(format!("{key}:n")).or_insert(0.0) += 1.0;
                            *told.entry(format!("{key}:now")).or_insert(0.0) += now;
                        }
                        if !readings.weighed_sites.insert((cid, pos)) {
                            continue;
                        }
                        let Some(points) = game.exp_site_points(cid, name, pos) else {
                            continue;
                        };
                        let [got, most] = game.exp_together_room(cid, name, pos);
                        for (what, sum) in [("n", 1.0), ("got", got), ("own", most)] {
                            *told.entry(format!("room:{family}:{what}")).or_insert(0.0) += sum;
                        }
                        let [here, own, near] = points;
                        for (what, sum) in [("n", 1.0), ("got", here), ("own", own), ("near", near)]
                        {
                            *told.entry(format!("site:{family}:{what}")).or_insert(0.0) += sum;
                        }
                    }
                    if mark {
                        let mut friends = 0.0;
                        let mut allies = 0.0;
                        let mut levels = 0.0;
                        for &other in &self.seating.majors {
                            if other == seat {
                                continue;
                            }
                            friends += f64::from(u8::from(game.are_friends(seat, other)));
                            if let Some(alliance) = game.alliance_with(seat, other) {
                                allies += 1.0;
                                levels += f64::from(alliance.level);
                            }
                        }
                        for (what, sum) in
                            [("friends", friends), ("allies", allies), ("levels", levels)]
                        {
                            told.insert(format!("am{}:{what}", game.turn), sum);
                        }
                    }
                    for (key, sum) in told {
                        let tenths = (sum * 10.0).round() as i64;
                        let held = readings.project_turns.entry(key).or_insert(10_000);
                        *held = (i64::from(*held) + tenths).max(0) as u32;
                    }
                }
                // EXPERIMENT: tenths, with 10,000 added so that a loss fits.
                if [20, 40, 60, 80, 100, 120, 140].contains(&game.turn) {
                    for (name, sum) in game.exp_amenity_report(seat) {
                        let told = (sum * 10.0).round() as i64 + 10_000;
                        let key = format!("am{}:{name}", game.turn);
                        readings.project_turns.insert(key, told.max(0) as u32);
                    }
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
        row.trace = readings.trace;
        row.edge_marks = readings.edge_marks;
        row.project_turns = readings.project_turns;
        // EXPERIMENT: Great Scientists taken, and the Eurekas the Great Library
        // paid this seat for its rivals' ones, by its own Wonder and as a gift.
        for name in [
            "exp_scientists",
            "exp_library_own",
            "exp_library_given",
            "exp_colosseum",
            "exp_oracle",
            "exp_librule",
            "exp_arenas_begun",
            "exp_oxford",
            "exp_two_techs",
            "exp_last_chops",
            "exp_hub",
            "exp_traders_moved",
            "exp_allied",
            "exp_setups",
            "exp_republic",
            "exp_setups_moved",
            "exp_setups_begun",
            "exp_mills",
            "exp_labs",
            "exp_digs",
            "exp_free_culture",
            "exp_free_third",
            "exp_free_sankore",
            "exp_free_forbidden",
            "exp_together",
            "exp_wonders",
            "exp_housing",
            "exp_points_campus",
            "exp_points_zone",
            "exp_points_gold",
            "exp_sites",
            "exp_count_campus",
            "exp_count_campus_more",
            "exp_count_gold",
            "exp_learn_mid",
            "exp_learn_early",
            "exp_medina",
            "exp_commit",
            "exp_commit_sooner",
            "exp_conquest_soon",
            "exp_conquest_late",
            "exp_conquest_taken",
            "exp_army",
            "exp_army_given",
            "exp_liang",
            "exp_liang_first",
            "exp_park:titles",
            "exp_park:unposted",
            "exp_park:moving",
            "exp_park:farm",
            "exp_park:settling",
            "exp_park:no_builder",
            "exp_park:walking",
            "exp_park:there",
            "exp_free_parks",
            "exp_parks_soon",
            "exp_parks_given",
            "exp_no_rush",
            "exp_slot_food",
            "exp_slot_food_given",
            "exp_chopped_exoplanet_expedition",
            "exp_chopped_lagrange_laser_station",
            "exp_chopped_terrestrial_laser_station",
        ] {
            let count = counter(world, seat, name) as u32;
            row.project_turns.insert(name.to_string(), count);
        }
        for (key, paid) in world.exp_ledger_lines(seat) {
            row.project_turns.insert(key, paid.max(0) as u32);
        }
        let holds = (world.player_city_ids(seat).iter())
            .any(|city| (world.cities[city].wonders).contains_key(&civvis::name!("great_library")));
        row.project_turns
            .insert("exp_library_held".to_string(), u32::from(holds));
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

/// EXPERIMENT: with an Arena in one of its cities and the Wonder begun nowhere, what
/// keeps `seat` from beginning it this turn, for the best placed of those cities.
fn what_holds_the_colosseum(game: &Game, seat: usize) -> Option<String> {
    use civvis::game::Item;
    let colosseum = civvis::name!("colosseum");
    let complex = civvis::name!("entertainment_complex");
    if (game.map.tiles.values()).any(|tile| tile.wonder == Some(colosseum)) {
        return None;
    }
    let cities = game.player_city_ids(seat);
    let begun = |cid: &u32| matches!(game.cities[cid].queue.first(), Some(Item::Wonder { wonder, .. }) if *wonder == colosseum);
    if cities.iter().any(begun) {
        return None;
    }
    let mut told: Option<(u32, String)> = None;
    for cid in cities {
        let city = &game.cities[&cid];
        if !city.buildings.contains(&civvis::name!("arena")) {
            continue;
        }
        let hit = city.last_attacked > 0 && game.turn.saturating_sub(city.last_attacked) <= 4;
        let (rank, why) = if game.wonder_sites(cid, "colosseum").is_empty() {
            // What stands on the flat ground beside its Complex.
            let mut kinds: BTreeSet<&str> = BTreeSet::new();
            for by in city.districts.iter().filter(|(name, _)| **name == complex) {
                for at in game.nbrs(*by.1) {
                    let Some(tile) = game.map.get(at) else {
                        continue;
                    };
                    let what = if at == city.pos {
                        continue;
                    } else if tile.district.is_some() || tile.district_foundation.is_some() {
                        "built"
                    } else if tile.wonder.is_some() {
                        "wonder"
                    } else if tile.owner_city != Some(cid) {
                        "foreign"
                    } else if game.wdist(at, city.pos) > 3 {
                        "far"
                    } else if tile.hills {
                        "hills"
                    } else if tile.resource.is_some() {
                        "resource"
                    } else if tile.feature.is_some() {
                        "feature"
                    } else {
                        "other"
                    };
                    kinds.insert(what);
                }
            }
            let kinds: Vec<&str> = kinds.into_iter().collect();
            (1, format!("nosite:{}", kinds.join("+")))
        } else if hit {
            (2, "hit".to_string())
        } else {
            let head = match city.queue.first() {
                Some(Item::Unit { unit }) if *unit == "settler" => "settler",
                Some(Item::Unit { .. }) => "unit",
                Some(Item::District { .. }) => "district",
                Some(Item::Wonder { .. }) => "wonder",
                Some(Item::Building { .. }) => "building",
                Some(_) => "other",
                None => "empty",
            };
            (3, format!("site:{head}"))
        };
        if told.as_ref().is_none_or(|(most, _)| rank > *most) {
            told = Some((rank, why));
        }
    }
    told.map(|(_, why)| format!("col:why:{why}"))
}

/// EXPERIMENT: the steps `seat` has done, each with this turn, and with the Arena the
/// Production of its city and whether a Settler held that city's queue.
fn steps_to_the_colosseum(game: &Game, seat: usize) -> Vec<(&'static str, u32)> {
    let mut done = Vec::new();
    if (game.players[seat].civics).contains(&civvis::name!("games_recreation")) {
        done.push(("col:civic", game.turn));
    }
    for cid in game.player_city_ids(seat) {
        let city = &game.cities[&cid];
        if (city.districts).contains_key(civvis::name!("entertainment_complex")) {
            done.push(("col:complex", game.turn));
        }
        if city.buildings.contains(&civvis::name!("arena")) {
            done.push(("col:arena", game.turn));
            let made = game.city_yields(cid).production.round() as u32;
            done.push(("col:arena_city_makes", made));
        }
        if (city.wonders).contains_key(&civvis::name!("colosseum")) {
            done.push(("col:wonder", game.turn));
        }
        if matches!(city.queue.first(), Some(civvis::game::Item::Wonder { wonder, .. }) if *wonder == civvis::name!("colosseum"))
        {
            done.push(("col:wonder_begun", game.turn));
        }
    }
    done
}
