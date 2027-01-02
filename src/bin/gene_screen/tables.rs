//! The tables one batch deals: the standard six-seat screen, and the ten-seat
//! free-for-all of CPL practice (`docs/CPL_FFA.md`).
//!
//! `--table-mix cpl:70,standard:30` deals each game one of the two from its
//! seed (operator, 2026-12-29: "lets actually run a mix of games. we can start
//! with 70% cpl tournament settings and 30% of games under the existing
//! rules"). A standard game of a mixed batch is the game its seed always
//! played, victory mask and all. A CPL game is `Game::new_ffa_practice`: ten
//! majors and fifteen city-states on the league's maps, its ruleset, its trade
//! terms, simultaneous turns, no barbarians and every victory open.
//!
//! The header's own legs (`players`, `map`, ...) go on describing the standard
//! table. `table_mix` and `tables` say the rest, and a row dealt the CPL table
//! says so in `table`.

use super::*;
use civvis::ai::Ai;
use civvis::setup::{MapSize, PREMIER_MAPS};
use civvis::simultaneous::{
    remember_refused_settlements_on_schedule, step_observed_cycle, step_observed_cycle_with_limit,
    SimultaneousCensus,
};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

pub(super) const CPL: &str = "cpl";
pub(super) const STANDARD: &str = "standard";
const CPL_MAJORS: usize = 10;
const CPL_CITY_STATES: usize = 15;

/// The maps `civvis ffa` practises on: the league's draft and Highlands.
fn cpl_maps() -> Vec<MapScript> {
    PREMIER_MAPS
        .iter()
        .chain(&["highlands"])
        .map(|id| MapScript::from_id(id).expect("a league map is one of the engine's"))
        .collect()
}

/// Optional human-realism stressors on the ten-player CPL table. Off by
/// default so the continuous screen is unchanged; any active stressor marks the
/// batch header as a probe (`shape_of` returns `legacy`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CplStressors {
    pub(super) unstack: bool,
    pub(super) refuse: Option<civvis::ffa::refusals::Refusal>,
    pub(super) inputs: civvis::ffa::inputs::Inputs,
    pub(super) order_limit: Option<NonZeroUsize>,
    pub(super) seconds_per_order: Option<NonZeroUsize>,
    pub(super) raiders: usize,
    pub(super) ffa: usize,
}

impl CplStressors {
    pub(super) fn active(&self) -> bool {
        self.unstack
            || self.refuse.is_some()
            || self.inputs.limited()
            || self.raiders > 0
            || self.ffa > 0
    }

    pub(super) fn chairs(&self) -> usize {
        self.raiders + self.ffa
    }

    pub(super) fn chair_agent(&self, game: usize, index: usize) -> Option<&'static str> {
        let offset = rival_offset(CPL_MAJORS, game, self.chairs(), index)?;
        if offset < self.raiders {
            Some("ffa-raid")
        } else {
            Some("ffa")
        }
    }

    pub(super) fn id(&self) -> String {
        let mut parts = Vec::new();
        if self.unstack {
            parts.push("unstack".to_string());
        }
        if let Some(refuse) = self.refuse {
            parts.push(format!("refuse={}", refuse.id()));
        }
        if let Some(limit) = self.order_limit {
            parts.push(format!("order-limit={limit}"));
        }
        if let Some(seconds) = self.seconds_per_order {
            parts.push(format!("seconds-per-order={seconds}"));
        }
        if self.raiders > 0 {
            parts.push(format!("raiders={}", self.raiders));
        }
        if self.ffa > 0 {
            parts.push(format!("ffa={}", self.ffa));
        }
        parts.join(",")
    }
}

/// How many games in every hundred, or in every so many, each table is dealt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TableMix {
    cpl: usize,
    standard: usize,
}

impl TableMix {
    /// `cpl:70,standard:30`, or `cpl:100` for the CPL table alone.
    pub(super) fn parse(spec: &str) -> Result<TableMix, String> {
        let mut weights: BTreeMap<&str, usize> = BTreeMap::new();
        for entry in spec.split(',') {
            let (table, weight) = entry
                .trim()
                .split_once(':')
                .ok_or_else(|| format!("{entry:?} is not TABLE:WEIGHT"))?;
            if ![CPL, STANDARD].contains(&table) {
                return Err(format!(
                    "unknown table {table:?}; the tables are {CPL} and {STANDARD}"
                ));
            }
            let weight = weight
                .parse()
                .ok()
                .filter(|weight| (1..=1_000).contains(weight))
                .ok_or_else(|| format!("{entry:?}: a weight is a whole number from 1 to 1000"))?;
            if weights.insert(table, weight).is_some() {
                return Err(format!("{table} is named twice"));
            }
        }
        let weight = |table: &str| weights.get(table).copied().unwrap_or(0);
        if weight(CPL) == 0 {
            return Err("a mix deals the cpl table; without one, leave the flag off".into());
        }
        Ok(TableMix {
            cpl: weight(CPL),
            standard: weight(STANDARD),
        })
    }

    pub(super) fn id(&self) -> String {
        if self.standard == 0 {
            return format!("{CPL}:{}", self.cpl);
        }
        format!("{CPL}:{},{STANDARD}:{}", self.cpl, self.standard)
    }

    /// The seeds after which the deal repeats, and the CPL games among them.
    fn cycle(&self) -> (usize, usize) {
        let common = gcd(self.cpl, self.standard);
        ((self.cpl + self.standard) / common, self.cpl / common)
    }

    /// Whether the game on `seed` is a CPL one: exact over any whole number of
    /// cycles, and known before the game is played.
    pub(super) fn deals_cpl(&self, seed: u64) -> bool {
        let (cycle, cpl) = self.cycle();
        seed % (cycle as u64) < cpl as u64
    }

    /// A victory mask is dealt from the seed too. Two deals whose cycles share
    /// a factor go together: at 2:1 beside a cycle of three masks, every
    /// standard game would close the same victories.
    fn clashes_with(&self, masks: usize) -> bool {
        self.standard > 0 && gcd(self.cycle().0, masks) > 1
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// What a batch declares of one of its tables, before its first game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct TableTerms {
    pub(super) players: usize,
    pub(super) city_states: usize,
    pub(super) games: usize,
    /// The league ruleset, or empty for the standard table's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    ruleset: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    maps: Vec<String>,
}

/// The profile each game of a batch is played on.
pub(super) struct Tables {
    pub(super) standard: Profile,
    pub(super) mix: Option<TableMix>,
    cpl: Option<Profile>,
}

impl Tables {
    pub(super) fn new(mut standard: Profile, mix: Option<TableMix>) -> Result<Tables, String> {
        let Some(mix) = mix else {
            if standard.cpl_stressors.active() {
                return Err(format!(
                    "CPL stressors ({}) act on the ten-seat CPL table; pass --table-mix (for example --table-mix cpl:100)",
                    standard.cpl_stressors.id()
                ));
            }
            return Ok(Tables {
                standard,
                mix: None,
                cpl: None,
            });
        };
        let screen = Profile::screen();
        let moved = [
            (standard.players != screen.players, "--players"),
            (standard.map != screen.map, "--map"),
            (standard.speed != screen.speed, "--speed"),
            (standard.turns != screen.turns, "--turns"),
            (standard.city_states != screen.city_states, "--city-states"),
            (standard.width != screen.width, "--width"),
            (standard.height != screen.height, "--height"),
            (!standard.randomize_civs, "--stock-civs"),
            (standard.seat_civ.is_some(), "--seat-civ"),
            (standard.simultaneous.is_some(), "--turn-structure"),
            (standard.rivals, "--rivals"),
            (!standard.field.is_empty(), "--contested"),
            (standard.stop_at.is_some(), "--stop-at"),
            (standard.difficulty != screen.difficulty, "--difficulty"),
            (standard.difficulty_rotate.is_some(), "--difficulty-rotate"),
            (standard.seat_cheat_level.is_some(), "--seat-cheat-level"),
            (standard.victories != screen.victories, "--victories"),
            (!standard.native_competitions, "--no-native-competitions"),
            (BASE_RULESET.get().is_some(), "--base-ruleset"),
            (NO_BARBARIANS.get().is_some(), "--no-barbarians"),
            (BARBARIAN_RUNG.get().is_some(), "--barbarian-difficulty"),
        ];
        if let Some((_, flag)) = moved.iter().find(|(moved, _)| *moved) {
            return Err(format!(
                "--table-mix deals the standard table beside the CPL one, and {flag} changes it"
            ));
        }
        if let Some(mask) = &standard.victory_mask {
            let masks = mask.masks(standard.victories).len();
            if mix.clashes_with(masks) {
                return Err(format!(
                    "--table-mix {} repeats every {} games and the victory mask every {masks}: \
                     the two would be dealt together. Choose weights whose cycle shares no \
                     factor with {masks}",
                    mix.id(),
                    mix.cycle().0
                ));
            }
        }
        // Every seat of the batch its own draw, whichever table it sits at.
        standard.draw_stride = CPL_MAJORS;
        let size = MapSize::for_players(CPL_MAJORS);
        let cpl = Profile {
            cpl: true,
            players: CPL_MAJORS,
            city_states: CPL_CITY_STATES,
            width: size.width,
            height: size.height,
            victory_mask: None,
            ..standard.clone()
        };
        Ok(Tables {
            standard,
            mix: Some(mix),
            cpl: Some(cpl),
        })
    }

    pub(super) fn at(&self, seed: u64) -> &Profile {
        match (&self.mix, &self.cpl) {
            (Some(mix), Some(cpl)) if mix.deals_cpl(seed) => cpl,
            _ => &self.standard,
        }
    }

    /// The seeds of `games` games from `start` that sit at the standard table.
    pub(super) fn standard_seeds(
        &self,
        start: u64,
        games: usize,
    ) -> impl Iterator<Item = u64> + '_ {
        (start..start + games as u64).filter(|&seed| !self.at(seed).cpl)
    }

    /// The measured seats of `games` games from `start`.
    pub(super) fn measured_seats(&self, start: u64, games: usize) -> usize {
        let standard = match self.mix {
            None => games,
            Some(_) => self.standard_seeds(start, games).count(),
        };
        let seats = |profile: &Profile, games: usize| games * profile.measured_seats();
        seats(&self.standard, standard)
            + self
                .cpl
                .as_ref()
                .map_or(0, |cpl| seats(cpl, games - standard))
    }

    /// What the header says of each table; empty for a batch without a mix.
    pub(super) fn terms(&self, start: u64, games: usize) -> BTreeMap<String, TableTerms> {
        let Some(cpl) = &self.cpl else {
            return BTreeMap::new();
        };
        let standard = self.standard_seeds(start, games).count();
        let league = TableTerms {
            players: cpl.players,
            city_states: cpl.city_states,
            games: games - standard,
            ruleset: civvis::setup::BaseRuleset::CplPractice.id().to_string(),
            maps: cpl_maps().iter().map(|map| map.id().to_string()).collect(),
        };
        let ours = TableTerms {
            players: self.standard.players,
            city_states: self.standard.city_states,
            games: standard,
            ..TableTerms::default()
        };
        [(CPL, league), (STANDARD, ours)]
            .into_iter()
            .filter(|(_, terms)| terms.games > 0)
            .map(|(table, terms)| (table.to_string(), terms))
            .collect()
    }
}

/// The CPL board of `seed`. The map follows the seed's tens, so that it goes
/// with no place in the deal; one that cannot seat the table gives way to the
/// next.
pub(super) fn cpl_world(seed: u64) -> Game {
    let maps = cpl_maps();
    let first = (seed / 10) as usize % maps.len();
    let mut whys = Vec::new();
    for map in maps.iter().cycle().skip(first).take(maps.len()) {
        match Game::new_ffa_practice(seed, *map, &[]) {
            Ok(world) => return world,
            Err(why) => whys.push(why),
        }
    }
    panic!("no league map seats the CPL table on seed {seed}: {whys:?}")
}

/// Play a CPL game to its end, each seat planning its turn on what it can see.
/// `observe` reads the board once at the top of every turn, as in a standard
/// game.
///
/// A cycle that cannot be completed ends the batch: the game has no winner, and
/// the reader of the rows counts one for every game.
pub(super) fn run_cpl<A: Ai>(world: &mut Game, seats: &mut [A], mut observe: impl FnMut(&Game)) {
    world.set_fog_memory(true);
    world.set_war_ledger(false);
    let mut census = SimultaneousCensus::default();
    while !world.is_finished() && world.turn <= world.max_turns {
        observe(world);
        let turn = world.turn;
        assert!(
            step_observed_cycle(world, seats, &mut census) && !census.aborted,
            "the CPL game on seed {} stopped in turn {turn}",
            world.seed
        );
    }
    assert!(
        world.winner.is_some(),
        "the CPL game on seed {} ended without a winner",
        world.seed
    );
}

/// Shared handle letting [`run_cpl_with`] wrap a measured [`AdvancedAi`] inside
/// `Box<dyn Ai + Send>` stressors (`hand::Script`, `stacks::First`,
/// `remember_refused_settlements_on_schedule`) and recover the owned seat after
/// the match so its strategy and yield censuses write onto its row unchanged.
struct SharedSeat(Arc<Mutex<AdvancedAi>>);

impl Ai for SharedSeat {
    fn uses_player_observation(&self) -> bool {
        self.0.lock().expect("CPL seat").uses_player_observation()
    }

    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        self.0.lock().expect("CPL seat").take_turn(g, pid);
    }

    fn set_fog_honest(&mut self, on: bool) {
        self.0.lock().expect("CPL seat").set_fog_honest(on);
    }

    fn set_site_shortcuts(&mut self, shortcuts: civvis::ai::SiteShortcuts) {
        self.0
            .lock()
            .expect("CPL seat")
            .set_site_shortcuts(shortcuts);
    }

    fn site_shortcuts(&self) -> civvis::ai::SiteShortcuts {
        self.0.lock().expect("CPL seat").site_shortcuts()
    }

    fn read_the_line_up(&mut self, line_up: &[civvis::ai::SeatPlan]) {
        self.0.lock().expect("CPL seat").read_the_line_up(line_up);
    }

    fn strategy_label(&self) -> Option<&'static str> {
        self.0.lock().expect("CPL seat").strategy_label()
    }

    fn plan_report(&self) -> Option<civvis::ai::PlanReport> {
        self.0.lock().expect("CPL seat").plan_report()
    }

    fn review_census(&self) -> Option<civvis::strategic::ReviewCensus> {
        self.0.lock().expect("CPL seat").review_census()
    }

    fn attach_journal(&mut self, journal: civvis::reasoning::Journal) {
        self.0.lock().expect("CPL seat").attach_journal(journal);
    }

    fn kept_yields_mode(&self) -> ViewYields {
        self.0.lock().expect("CPL seat").kept_yields_mode()
    }
}

/// Play a CPL game under optional human-realism stressors (`--cpl-*`). When no
/// stressor is active, delegates straight to [`run_cpl`] so the continuous
/// screen runs untouched.
pub(super) fn run_cpl_with(
    world: &mut Game,
    seats: &mut [AdvancedAi],
    stressors: &CplStressors,
    chair_agent: impl Fn(usize) -> Option<&'static str>,
    mut observe: impl FnMut(&Game),
) {
    if !stressors.active() {
        return run_cpl(world, seats, observe);
    }
    let (reports, check) = std::sync::mpsc::channel();
    let mut holders: Vec<Option<Arc<Mutex<AdvancedAi>>>> = vec![None; seats.len()];
    let mut wrapped: Vec<Box<dyn Ai + Send>> = Vec::with_capacity(seats.len());
    let mut major_index = 0usize;
    for (pid, slot) in seats.iter_mut().enumerate() {
        if !world.players[pid].is_major() {
            wrapped.push(Box::new(std::mem::replace(slot, AdvancedAi::new())));
            continue;
        }
        let index = major_index;
        major_index += 1;
        let mut ai: Box<dyn Ai + Send> = match chair_agent(index) {
            Some(agent) => {
                let mut opponent = civvis::ffa::player::build(agent, None, stressors.inputs)
                    .unwrap_or_else(|why| panic!("CPL chair {agent}: {why}"));
                opponent.set_fog_honest(true);
                opponent
            }
            None => {
                let shared = Arc::new(Mutex::new(std::mem::replace(slot, AdvancedAi::new())));
                holders[pid] = Some(Arc::clone(&shared));
                let inner: Box<dyn Ai + Send> = Box::new(SharedSeat(shared));
                if stressors.inputs.limited() {
                    Box::new(civvis::ffa::hand::Script {
                        inner,
                        inputs: stressors.inputs,
                    })
                } else {
                    inner
                }
            }
        };
        if stressors.unstack {
            ai = Box::new(civvis::ffa::stacks::First {
                inner: ai,
                reports: reports.clone(),
            });
            let inputs = stressors.inputs;
            ai = remember_refused_settlements_on_schedule(ai, move |turn| inputs.at(turn));
        }
        wrapped.push(ai);
    }
    drop(reports);

    world.set_fog_memory(true);
    world.set_war_ledger(false);
    let mut census = SimultaneousCensus::default();
    while !world.is_finished() && world.turn <= world.max_turns {
        observe(world);
        let turn = world.turn;
        let ran = match stressors.inputs.at(turn) {
            Some(limit) => step_observed_cycle_with_limit(world, &mut wrapped, &mut census, limit),
            None => step_observed_cycle(world, &mut wrapped, &mut census),
        };
        while check.try_recv().is_ok() {}
        assert!(
            ran && !census.aborted,
            "the CPL game on seed {} stopped in turn {turn}",
            world.seed
        );
    }
    drop(wrapped);
    for (pid, holder) in holders.into_iter().enumerate() {
        if let Some(arc) = holder {
            seats[pid] = Arc::try_unwrap(arc)
                .ok()
                .expect("wrapped CPL seat dropped")
                .into_inner()
                .expect("CPL seat mutex");
        }
    }
    assert!(
        world.winner.is_some(),
        "the CPL game on seed {} ended without a winner",
        world.seed
    );
}

impl Row {
    /// Whether the seat sat at the standard table: every row of a batch without
    /// a mix, and of every file from before 2026-12-29.
    pub(super) fn at_the_standard_table(&self) -> bool {
        self.table.is_empty()
    }

    /// The table by the name `--table-mix` gives it.
    pub(super) fn table_name(&self) -> &str {
        if self.at_the_standard_table() {
            STANDARD
        } else {
            &self.table
        }
    }
}

/// One seat's chance of winning before anything is known of it: one in six at
/// the standard table, and over a mixed batch its games among its seats.
pub(super) fn chance(header: &Header, seats: usize, games: usize) -> f64 {
    if header.table_mix.is_empty() || seats == 0 {
        return 1.0 / header.players as f64;
    }
    games as f64 / seats as f64
}

pub(super) fn mix_line(header: &Header) -> String {
    if header.table_mix.is_empty() {
        return "tables: the standard one".to_string();
    }
    let dealt = header
        .tables
        .iter()
        .map(|(table, terms)| {
            format!(
                "{table} {} games of {} seats and {} city-states",
                terms.games, terms.players, terms.city_states
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let mut line = format!(
        "tables: ⭐ MIXED {} — {dealt}; the map, clock and victory-mask lines describe the \
         standard one",
        header.table_mix
    );
    if !header.cpl_stressors.is_empty() {
        line.push_str(&format!(
            " · ⚠ CPL stressors: {} (a probe, not a ledger source)",
            header.cpl_stressors
        ));
    }
    line
}

/// Every gene read at each table alone, beside how that table's games ended.
/// The batch's own columns pool the two, and a gene can help at one and hurt at
/// the other. `null` for a batch without a mix.
pub(super) fn by_table(header: &Header, rows: &[Row]) -> serde_json::Value {
    if header.table_mix.is_empty() {
        return serde_json::Value::Null;
    }
    let mut tables: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.kind == "game") {
        tables.entry(row.table_name()).or_default().push(row);
    }
    tables
        .into_iter()
        .map(|(table, rows)| {
            let mut read = genes_of(header, &rows);
            read["endings"] = endings_of(&rows);
            read["by_target"] = target_census(&rows);
            (table.to_string(), read)
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// The count and median turn of each kind of ending.
fn endings_of(rows: &[&Row]) -> serde_json::Value {
    let games: BTreeMap<GameKey, &Row> = rows.iter().map(|row| (row.game_key(), *row)).collect();
    let mut kinds: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for row in games.values() {
        kinds.entry(&row.victory).or_default().push(row.turn);
    }
    kinds
        .into_iter()
        .map(|(kind, mut turns)| {
            turns.sort_unstable();
            (
                kind.to_string(),
                serde_json::json!({
                    "games": turns.len(),
                    "median_turn": turns[turns.len() / 2],
                }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// The two readings beside each other, printed under the table: the genes the
/// tables tell apart most.
pub(super) fn print_by_table(header: &Header, rows: &[Row]) {
    let serde_json::Value::Object(tables) = by_table(header, rows) else {
        return;
    };
    println!("\nby table:");
    for (table, read) in &tables {
        println!(
            "  {table}: {} games, {} seats, a seat wins {:.1}% · {}",
            read["games"],
            read["seats"],
            100.0 * read["overall_win"].as_f64().unwrap_or(0.0),
            read["endings"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(kind, of)| format!("{kind} {} (t{})", of["games"], of["median_turn"]))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let (Some(cpl), Some(standard)) = (tables.get(CPL), tables.get(STANDARD)) else {
        return;
    };
    let mut apart: Vec<(f64, String)> = Vec::new();
    for (a, b) in cpl["genes"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(standard["genes"].as_array().into_iter().flatten())
    {
        let of = |gene: &serde_json::Value, key: &str| gene[key].as_f64();
        let (Some(da), Some(sa), Some(db), Some(sb)) = (
            of(a, "win_delta_pp"),
            of(a, "win_se_pp"),
            of(b, "win_delta_pp"),
            of(b, "win_se_pp"),
        ) else {
            continue;
        };
        let z = (da - db) / sa.hypot(sb);
        if z.is_finite() {
            apart.push((
                z,
                format!(
                    "{}: cpl {da:+.2} ± {sa:.2} pp, standard {db:+.2} ± {sb:.2} pp (z {z:+.1})",
                    a["tag"].as_str().unwrap_or_default()
                ),
            ));
        }
    }
    apart.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    println!("  furthest apart, of {} genes:", apart.len());
    for (_, line) in apart.iter().take(10) {
        println!("    {line}");
    }
}

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tests;
