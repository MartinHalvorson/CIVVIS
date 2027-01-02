//! Rival chairs that fight like the live host: a harness switch for a
//! simulated opponent's tactics, and the census that measures how any
//! opponent fights.
//!
//! Every tactical gene is judged in paired simulations whose rival chairs are
//! this codebase's own AI, and that AI does not fight like the host. Over 116
//! live Deity games (`docs/HOST_ENEMY_MODEL.md`) the host struck one of ours
//! on a quarter of the turns it had one in reach (43% when it need not move,
//! 11% when it must), took the unit in front of it, and did not retreat when
//! wounded. A gene priced against chairs that strike far more often is priced
//! against an opponent nobody meets live.
//!
//! **The census** ([`TacticsCensus`]) reads a chair's turns with the same
//! definitions as `tools/fit_host_enemy.py`: a row is one of the chair's land
//! fighters at war with a measured seat and on a tile it sees at the start of
//! the chair's turn; reach is open ground; strikes are read from the game's action
//! log; "closer" compares the end of the chair's turn with where the measured
//! seat's units stood. It observes only.
//!
//! **The switch** ([`HostTactics::gate`]) governs a chair's land fighters
//! (and, on [`RHAI_RATES`], its ships)
//! within [`MAX_GAP`] tiles of a measured seat's unit, at the start of the
//! chair's turn, with draws per unit per turn hashed from the game seed. The
//! chair's AI may neither strike a measured seat's unit with a governed unit
//! nor move it that turn; the harness plays the host's turn for it instead:
//!
//! - **Strike.** With a measured seat's unit in reach, it strikes with
//!   `host_enemy::strike_probability` on the fit's own features (open-ground
//!   reach), divided by the share of this chair's open-ground reach that was
//!   exact so far ([`ReachShare`]), so the census reads the fitted rate back.
//!   The target is drawn on the fitted weights (`host_enemy::target_utility`)
//!   among the units in exact reach (the engine's movement flood and line of
//!   sight), struck from its own tile when it can.
//! - **Close, step away or hold.** A unit that struck nothing steps toward
//!   the measured seat with `host_enemy::advance_probability` (a shooter stops
//!   at its range), steps away at the live majors' rate ([`LIVE_AWAY`]), and
//!   otherwise holds. There is no other retreat.
//! - **The siege (2026-12-16).** A measured seat's cities count as its
//!   plots beside its units: a unit within [`MAX_GAP`] of one is governed
//!   and closes on it. Strikes on our cities come as the live host's
//!   assaults: one draw a chair-turn at [`LIVE_ASSAULT`] by the units in
//!   reach, then the units in reach strike at [`LIVE_ASSAULT_STRIKE`]; the
//!   marginal rates are [`LIVE_CITY_STRIKE`]. A chair that struck a city
//!   last turn and still reaches it assaults again at least at
//!   [`LIVE_SIEGE_HOLDS`].
//!   A melee blow on a city at no hit points takes it. The 11-12 fit had no
//!   city model, and the chairs' own AI took almost nothing: the Deity proxy
//!   lost 0.27 cities a game, against 1.54 in the live 6-player Deity
//!   ladder, with the chairs at 3.0x our military at turn 50 (live 2.8x).
//! - **Untouched.** Other strikes on cities and districts (the chair's AI
//!   may still make them from where the unit stands), the cities' own strikes,
//!   units beyond [`MAX_GAP`], every other player, and the measured seat itself.
//!
//! The refusals are made by the engine (`Game::host_gate`, read in
//! `Game::apply`) only while a governed chair plays its turn; with no seat
//! wrapped the field is never set and every game is byte for byte what it
//! was. A unit refused [`VALVE`] times in one turn has its moves and attacks
//! spent, so an AI loop that retries a refused order still ends.

use crate::shared_sort::SharedSort;
use std::collections::{BTreeMap, BTreeSet};

use crate::ai::host_enemy::{
    advance_probability, strike_probability, target_utility, HostClass, Owner, Situation,
    StrikeFeatures, TargetFeatures,
};
use crate::ai::{Ai, PlanReport, SiteShortcuts};
use crate::game::{Action, Game, Item, Unit};
use crate::name::Name;
use crate::reasoning::Journal;
use crate::Pos;

/// A chair's unit this far or farther from every unit of the measured seat is
/// outside the fight: the fit's gap columns stop here.
pub const MAX_GAP: i32 = 8;
/// The live host's majors' rate of ending a turn farther from us after
/// striking nothing: at 25 hp or less, and above (`fit_host_enemy.py rates`
/// on the majors' rows). A governed unit steps away at this rate; there is no
/// other retreat.
pub const LIVE_AWAY: [f64; 2] = [0.239, 0.128];
/// Refusals of one unit in one turn before its moves and attacks are spent.
pub const VALVE: u32 = 12;
/// ⭐ THE SIEGE: how often the live host's land fighter struck a city of
/// ours that stood in its open-ground reach, as
/// `[melee, shooter][must move first, without moving]`. Read on the 178
/// live 6-player Continents Deity games of 2026-12-08..15 with
/// `tools/fit_host_enemy.py`'s extractor, the majors' rows at war: melee
/// 359 of 5,050 rows that had to move and 548 of 2,897 that did not; ranged
/// and siege 38 of 626 and 434 of 1,380. The same rows struck one of our
/// units 13% and 14% (melee) and 18% and 8% (ranged) of the time. The
/// harness draws these strikes as the host's assaults ([`LIVE_ASSAULT`]);
/// a governed unit that strikes no city draws the unit blow as before.
pub const LIVE_CITY_STRIKE: [[f64; 2]; 2] = [[0.0711, 0.1892], [0.0607, 0.3145]];
/// ⭐ THE ASSAULT: the live host's city strikes come together, not one by
/// one. On the same rows, a player-turn with `n` units in reach of our
/// cities struck at least one of them this often, for `n` = 1..5 and 6 or
/// more (60/1,025, 135/724, 151/538, 145/396, 121/241, 228/401). Within such
/// a turn 41% of the units in reach struck, where independent draws at
/// [`LIVE_CITY_STRIKE`] give the walls a turn to mend between blows.
pub const LIVE_ASSAULT: [f64; 6] = [0.0585, 0.1865, 0.2807, 0.3662, 0.5021, 0.5686];
/// How often a unit in reach struck the city in an assault turn, as
/// `[melee, shooter][must move first, without moving]`: melee 359 of 1,622
/// and 548 of 1,303, ranged and siege 38 of 156 and 434 of 699. An assault
/// whose draws strike nothing still strikes with its first unit, as the
/// census counts a turn with a strike.
pub const LIVE_ASSAULT_STRIKE: [[f64; 2]; 2] = [[0.2213, 0.4206], [0.2436, 0.6209]];
/// ⭐ THE SIEGE HOLDS: a live major that struck a city of ours and did not
/// take it struck the same city again the next turn 551 times in 1,030
/// (every combat event against our city centres and encampments in the 178
/// games, not only the rows above). A live capture took a median 5 strikes
/// from 3 units over 3 of its last 5 turns; strikes days apart let the city
/// heal 20 hit points a turn. A chair that struck a city last turn, with a
/// unit still in reach of it, assaults at least this often.
pub const LIVE_SIEGE_HOLDS: f64 = 0.5350;

/// The rates a governed chair attacks our cities at, by whose AI it stands in
/// for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostRates {
    /// An assault, by the chair's units in reach of our cities (1..5, 6+).
    pub assault: [f64; 6],
    /// A unit's strike in an assault, `[melee, shooter][must move, still]`.
    pub strike: [[f64; 2]; 2],
    /// An assault on the city struck last turn, at least. `assault_factor` does
    /// not touch it.
    pub siege_holds: f64,
    /// Read "in reach" as the rates were: open ground. See [`RHAI_RATES`].
    pub open_reach: bool,
    /// The factor on the odds that an assault starts.
    pub assault_factor: f64,
    /// The factor on the fitted chance to step toward us.
    pub close_factor: f64,
    /// Whether the chair's ships are governed as its land fighters are. See
    /// [`RHAI_RATES`].
    pub ships: bool,
    /// The factor on a unit's strike in an assault.
    pub strike_factor: f64,
    /// The share of siege guns a chair at war keeps among its land fighters.
    pub siege_share: f64,
}

/// The Firaxis AI: the rates above, on the units in exact reach.
pub const FIRAXIS_RATES: HostRates = HostRates {
    assault: LIVE_ASSAULT,
    strike: LIVE_ASSAULT_STRIKE,
    siege_holds: LIVE_SIEGE_HOLDS,
    open_reach: false,
    assault_factor: 1.0,
    close_factor: 1.0,
    ships: false,
    strike_factor: 1.0,
    siege_share: LIVE_SIEGE_SHARE,
};

/// ⭐ RHAI v5 (2026-12-22): the same rates on the 35 live 6-player Deity games
/// of 12-20..22 against RHAI v5.222: an assault 58/431, 70/270, 76/202,
/// 78/146, 51/94 and 59/108 by units in reach; in one, melee 120/477 and
/// 240/494, ranged and siege 17/91 and 220/347; the siege held 427/627.
///
/// These rates count a unit in reach over open ground, and the board refuses
/// many of those (rough ground, a zone of control). Drawn on exact reach at
/// face value they gave 0.13 strikes on our cities a war turn against the live
/// 0.43 by land units (0.55 including ships), so the draw counts open
/// reach and divides by the share that was exact.
///
/// Three of the numbers are dials. `close_factor` puts as many of a chair's
/// soldiers within three tiles of our cities as live (2.06 a rival on a war
/// turn). `assault_factor` and `siege_holds` set how often they strike.
///
/// **They start rarely and go on (2026-12-24).** Live, a city struck on one turn
/// was struck again on the next 65% to 68% of the time (34 Deity games). The
/// factor used to multiply that rate as well, so nearly every turn in reach
/// became an assault, twice as many from turn 60 as live. Now it touches the
/// start alone, and is below 1: anything higher gave more blows than live.
/// `siege_holds` is above the live 427/627: drawn at 0.9, a struck city was
/// struck again 54% to 65% of the time. `docs/CHEAT_SCALE.md` compares the
/// resulting attacks, including the gap at sea.
///
/// **Its ships are governed too (2026-12-26).** A fifth to a quarter of the live
/// blows on our City Centers are a ship's, and a chair's own AI landed 1% to 2%
/// of its blows with one, whether or not it had ships. Live RHAI's ships strike
/// a city in reach at least as often as its land units of the same kind (49
/// Deity games: a melee ship 9% when it must move and 31% when it need not, a
/// melee land unit 8% and 24%; a ranged ship 7% and 46%, a ranged land unit 4%
/// and 25%). A governed ship draws on the land units' rates, which is on the
/// low side for a ranged ship that need not move.
pub const RHAI_RATES: HostRates = HostRates {
    assault: [0.1346, 0.2593, 0.3762, 0.5342, 0.5426, 0.5463],
    strike: [[0.2516, 0.4858], [0.1868, 0.6340]],
    siege_holds: 0.9,
    open_reach: true,
    assault_factor: 0.2,
    close_factor: 1.6,
    ships: true,
    strike_factor: 1.0,
    siege_share: LIVE_SIEGE_SHARE,
};

/// ⭐ RHAI v5 at the ten-player table (2026-12-29): [`RHAI_RATES`] with four
/// factors raised until our cities fell as often as they do live. The rates
/// above were fitted on six-player games. Against 200 seats of ours in the
/// logged Hot Seat games on a Large Pangaea (Series 4 and 5: five CIVVIS seats,
/// five RHAI, Online), they took too few of our cities. For each 100 turns one
/// of our seats was at war, by the turn of the game:
///
/// | | cities lost, to T99 | T100-T129 | later | sieges begun, to T99 | T100-T129 | later |
/// |---|---:|---:|---:|---:|---:|---:|
/// | logged | 3.4 | 3.3 | 3.9 | 6.4 | 7.2 | 9.2 |
/// | [`RHAI_RATES`] | 1.2 | 2.1 | 2.4 | 3.8 | 4.5 | 5.0 |
/// | these | 3.3 | 3.4 | 5.5 | 6.3 | 6.4 | 7.9 |
///
/// From turn 130 they take more cities than logged. A logged seat was at war 0.29
/// of the turns before T100, a simulated one 0.56, so the losses in a whole
/// game are still not the same. Our seats win about half as many games against
/// them (5.0% v 9.8%): read an army, a wall or a city rule here, and do not
/// compare its rate of wins with one measured on [`RHAI_RATES`].
pub const RHAI_SIEGE_RATES: HostRates = HostRates {
    assault_factor: 1.0,
    close_factor: 2.72,
    strike_factor: 1.6,
    siege_share: 2.0 * LIVE_SIEGE_SHARE,
    ..RHAI_RATES
};

/// ⭐ The Firaxis AI at Deity, six players (2027-01-01): [`FIRAXIS_RATES`] with
/// its factors raised until our cities fell nearly as often as they do live
/// (`gene_screen --rival-sieges`). War comes as often on that board as live;
/// what was missing is that it takes a city. To turn 100, for each 100 turns
/// our seat was at war:
///
/// | | cities taken | sieges begun | city-turns struck | blows | games with a city taken |
/// |---|---:|---:|---:|---:|---:|
/// | live, 26 games | 3.65 | 8.3 | 29 | 47 | 38% |
/// | [`FIRAXIS_RATES`] | 0.77 | 6.9 | 17 | 22 | 10% |
/// | these, on 150 maps they were not picked on | 2.91 | 9.6 | 34 | 52 | 30% |
///
/// The live column rests on 14 cities, so its first number could be anything
/// from 2.0 to 6.1. More siege guns alone moved nothing; bringing more units up
/// to the city did. A struck city still falls less often than live (9% of its
/// struck turns against 13%).
pub const FIRAXIS_SIEGE_RATES: HostRates = HostRates {
    open_reach: true,
    assault_factor: 2.0,
    close_factor: 2.72,
    strike_factor: 1.6,
    siege_share: 4.0 * LIVE_SIEGE_SHARE,
    ..FIRAXIS_RATES
};

/// ⭐ THE SIEGE TRAIN: of the live host's land fighters at war within reach
/// of the measured seat, siege units (catapult to rocket artillery) were
/// 1,987 of 17,771 major rows (11.2%), and they struck 24% of the blows on
/// our cities before turn 110 (190 of 794: catapults 97, trebuchets 48,
/// bombards 45). The chairs' own AI trains siege guns for a conquest plan
/// only, and the faithful chairs play Science, Culture and Religion lanes:
/// fifteen Deity proxy games drew 32 blows on our cities and none from a
/// siege unit, and a melee swing at a wall lands 15% on it. A chair at war
/// with a measured seat whose siege units are fewer than this share of its
/// land fighters puts its best siege unit at the front of one city's queue
/// (nearest our cities); `Action::Produce` keeps the displaced item's work.
pub const LIVE_SIEGE_SHARE: f64 = 0.112;
/// A siege gun's bombard strength against a land unit (`Game::ranged_pair_bases`).
const SIEGE_VS_UNITS: f64 = 17.0;

/// The live host's behaviour table, `tools/fit_host_enemy.py rates` on the
/// 116 games of `docs/HOST_ENEMY_MODEL.md`: `(row, hits, rows)` over every
/// owner, then over majors only, which is what a rival chair is.
pub const LIVE: &[(&str, f64, u32, f64, u32)] = &[
    ("strike | in reach", 4415.0, 17669, 1601.0, 7821),
    (
        "strike | in reach without moving",
        3324.0,
        7738,
        1093.0,
        3179,
    ),
    ("strike | must move first", 1091.0, 9931, 508.0, 4642),
    ("target: nearest", 2209.0, 2512, 897.0, 1048),
    ("target: nearest (chance)", 1220.55, 2512, 461.615, 1048),
    ("target: weakest", 1349.0, 2512, 571.0, 1048),
    ("target: weakest (chance)", 1265.19, 2512, 532.57, 1048),
    ("target: most damaged", 1263.0, 2512, 548.0, 1048),
    (
        "target: most damaged (chance)",
        1216.92,
        2512,
        508.591,
        1048,
    ),
    ("closes | struck nothing", 5769.0, 17563, 2913.0, 8598),
    ("closes | declined", 3253.0, 9349, 1488.0, 4238),
    ("closes | nothing in reach", 2516.0, 8214, 1425.0, 4360),
    (
        "steps away | hp<=25, struck nothing",
        279.0,
        1309,
        109.0,
        457,
    ),
    ("holds | hp<=25, struck nothing", 530.0, 1309, 180.0, 457),
    (
        "steps away | hp>25, struck nothing",
        1962.0,
        16254,
        1045.0,
        8141,
    ),
];

/// The switch for one chair: whom it fights and whether it is governed.
#[derive(Clone, Debug)]
pub struct HostTactics {
    /// The game's seed: every draw is a hash of it, the turn and the unit.
    pub seed: u64,
    /// The measured seats.
    pub victims: Vec<usize>,
    /// Govern the chair's tactics. False reads the census only.
    pub gate: bool,
    /// How it attacks our cities.
    pub rates: HostRates,
}

/// One count: `hits` of `rows`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub hits: f64,
    pub rows: u32,
}

impl Tally {
    pub fn rate(&self) -> f64 {
        self.hits / self.rows.max(1) as f64
    }
}

/// What the switch did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GateCounts {
    /// Governed unit-turns.
    pub units: u32,
    pub strikes_drawn: u32,
    pub strikes_landed: u32,
    /// Drawn strikes the engine refused (a stand blocked, a shot unseen).
    pub strikes_failed: u32,
    pub held: u32,
    pub closed: u32,
    pub stepped_away: u32,
    /// Strikes on a measured seat's city drawn at [`LIVE_CITY_STRIKE`], those
    /// the engine played, those it refused, and the cities they took.
    pub city_strikes_drawn: u32,
    pub city_strikes_landed: u32,
    pub city_strikes_failed: u32,
    pub cities_taken: u32,
    /// Player-turns with a governed unit in reach of a measured seat's city,
    /// and those drawn as an assault at [`LIVE_ASSAULT`].
    pub assault_chances: u32,
    pub assaults: u32,
    /// Player-turns with last turn's struck city still in reach, and those
    /// drawn as an assault ([`LIVE_SIEGE_HOLDS`]).
    pub siege_chances: u32,
    pub sieges_held: u32,
    /// Governed unit-turns of siege units ([`LIVE_SIEGE_SHARE`]), and siege
    /// units a chair put at the front of a queue.
    pub siege_units: u32,
    pub siege_queued: u32,
    /// Orders the gate refused, and units whose moves it spent at [`VALVE`].
    pub refusals: u32,
    pub valves: u32,
}

/// A chair's turns read as `tools/fit_host_enemy.py` reads the host's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TacticsCensus {
    pub rows: BTreeMap<&'static str, Tally>,
    pub gate: GateCounts,
    /// The switch's [`ReachShare`] at the end of the game.
    pub reach: ReachShare,
}

impl TacticsCensus {
    fn add(&mut self, key: &'static str, hit: bool) {
        self.add_weight(key, if hit { 1.0 } else { 0.0 });
    }

    fn add_weight(&mut self, key: &'static str, hits: f64) {
        let tally = self.rows.entry(key).or_default();
        tally.hits += hits;
        tally.rows += 1;
    }

    /// Fold another census in.
    pub fn absorb(&mut self, other: &TacticsCensus) {
        for (key, tally) in &other.rows {
            let mine = self.rows.entry(key).or_default();
            mine.hits += tally.hits;
            mine.rows += tally.rows;
        }
        let (a, b) = (&mut self.gate, &other.gate);
        a.units += b.units;
        a.strikes_drawn += b.strikes_drawn;
        a.strikes_landed += b.strikes_landed;
        a.strikes_failed += b.strikes_failed;
        a.city_strikes_drawn += b.city_strikes_drawn;
        a.city_strikes_landed += b.city_strikes_landed;
        a.city_strikes_failed += b.city_strikes_failed;
        a.cities_taken += b.cities_taken;
        a.assault_chances += b.assault_chances;
        a.assaults += b.assaults;
        a.siege_chances += b.siege_chances;
        a.sieges_held += b.sieges_held;
        a.siege_units += b.siege_units;
        a.siege_queued += b.siege_queued;
        a.held += b.held;
        a.closed += b.closed;
        a.stepped_away += b.stepped_away;
        a.refusals += b.refusals;
        a.valves += b.valves;
        for (mine, theirs) in self
            .reach
            .strike
            .iter_mut()
            .chain(self.reach.close.iter_mut())
            .zip(other.reach.strike.iter().chain(other.reach.close.iter()))
        {
            mine[0] += theirs[0];
            mine[1] += theirs[1];
        }
    }

    /// The rows as `{row: [hits, rows]}`, and what the switch did as
    /// `{gate: what: [count, governed unit-turns]}`, for a report.
    pub fn report(&self) -> BTreeMap<String, [f64; 2]> {
        let mut out: BTreeMap<String, [f64; 2]> = self
            .rows
            .iter()
            .map(|(key, tally)| (key.to_string(), [tally.hits, tally.rows as f64]))
            .collect();
        let g = &self.gate;
        if g.units > 0 {
            let units = g.units as f64;
            for (name, count) in [
                ("strikes drawn", g.strikes_drawn),
                ("strikes landed", g.strikes_landed),
                ("strikes failed", g.strikes_failed),
                ("held", g.held),
                ("city strikes drawn", g.city_strikes_drawn),
                ("city strikes landed", g.city_strikes_landed),
                ("city strikes failed", g.city_strikes_failed),
                ("cities taken", g.cities_taken),
                ("siege units", g.siege_units),
                ("siege queued", g.siege_queued),
                ("closed", g.closed),
                ("stepped away", g.stepped_away),
                ("refusals", g.refusals),
                ("valves", g.valves),
            ] {
                out.insert(format!("gate: {name}"), [count as f64, units]);
            }
            out.insert(
                "gate: assault turns".to_string(),
                [g.assaults as f64, g.assault_chances as f64],
            );
            out.insert(
                "gate: sieges held".to_string(),
                [g.sieges_held as f64, g.siege_chances as f64],
            );
            for (still, name) in [(0, "must move first"), (1, "in reach without moving")] {
                let [rows, exact] = self.reach.strike[still];
                out.insert(
                    format!("gate: exact reach, {name}"),
                    [exact as f64, rows as f64],
                );
            }
            for (k, name) in ["declined", "gap<=3", "gap4-5", "gap6-8"]
                .iter()
                .enumerate()
            {
                let [rows, could] = self.reach.close[k];
                out.insert(
                    format!("gate: could close, {name}"),
                    [could as f64, rows as f64],
                );
            }
        }
        out
    }
}

/// The table beside the live host's: one line per [`LIVE`] row, then a column
/// per census, each read from a [`TacticsCensus::report`].
pub fn compare(columns: &[(&str, &BTreeMap<String, [f64; 2]>)]) -> String {
    let mut out = format!("{:<38} {:>16} {:>16}", "row", "live host", "live majors");
    for (name, _) in columns {
        out.push_str(&format!(" {name:>22}"));
    }
    out.push('\n');
    for (key, hits, rows, major_hits, major_rows) in LIVE {
        out.push_str(&format!(
            "{key:<38} {:>6.3} ({:>6}) {:>6.3} ({:>6})",
            hits / *rows as f64,
            rows,
            major_hits / *major_rows as f64,
            major_rows
        ));
        for (_, report) in columns {
            let [hits, rows] = report.get(*key).copied().unwrap_or([0.0, 0.0]);
            out.push_str(&format!(
                "       {:>6.3} ({:>6})",
                hits / rows.max(1.0),
                rows
            ));
        }
        out.push('\n');
    }
    out.push_str(
        "\nthe same rows against what the fitted tables give the simulated units themselves (realized / fitted):\n",
    );
    for key in FITTED_ROWS {
        out.push_str(&format!("{key:<38} {:>33}", ""));
        for (_, report) in columns {
            let [hits, rows] = report.get(key).copied().unwrap_or([0.0, 0.0]);
            let [fitted, _] = report
                .get(&format!("fitted: {key}"))
                .copied()
                .unwrap_or([0.0, 0.0]);
            out.push_str(&format!(
                "    {:>6.3} / {:>6.3}",
                hits / rows.max(1.0),
                fitted / rows.max(1.0)
            ));
        }
        out.push('\n');
    }
    out
}

/// The rows the census also prices with the fitted tables.
const FITTED_ROWS: [&str; 6] = [
    "strike | in reach",
    "strike | in reach without moving",
    "strike | must move first",
    "closes | struck nothing",
    "closes | declined",
    "closes | nothing in reach",
];

/// The engine's half of the switch: what a governed chair may not do this
/// turn. Set on `Game::host_gate` by [`HostTacticsSeat`] for the chair's turn
/// only, and read by `Game::apply` through [`gate_refuses`].
#[derive(Clone, Debug, Default)]
pub struct Gate {
    player: usize,
    victims: Vec<usize>,
    /// Units that may not strike a measured seat's unit this turn.
    no_unit_strike: BTreeSet<u32>,
    /// Units that hold their ground this turn.
    hold: BTreeSet<u32>,
    refused: BTreeMap<u32, u32>,
    refusals: u32,
    valves: u32,
}

/// Whether the gate refuses `action`; called by `Game::apply` through
/// [`crate::game::ActionGate`] only while a gate is set. Counts the refusal
/// and spends a unit's moves at [`VALVE`].
impl crate::game::ActionGate for Gate {
    fn refuses(&mut self, g: &mut Game, pid: usize, action: &Action) -> Option<&'static str> {
        if pid != self.player {
            return None;
        }
        let (uid, reason) = match action {
            Action::Attack { unit, target } | Action::Ranged { unit, target } => {
                let on_a_unit = self.no_unit_strike.contains(unit)
                    && g.city_at(*target).is_none()
                    && g.unit_ids_at(*target).iter().any(|id| {
                        g.units
                            .get(id)
                            .is_some_and(|u| self.victims.contains(&u.owner))
                    });
                on_a_unit.then_some((*unit, "host tactics: this unit holds its blow this turn"))
            }
            Action::Move { unit, .. } | Action::MoveTo { unit, .. } => self
                .hold
                .contains(unit)
                .then_some((*unit, "host tactics: this unit's move is the harness's")),
            Action::Swap { unit, .. } => self
                .hold
                .contains(unit)
                .then_some((*unit, "host tactics: this unit's move is the harness's")),
            _ => None,
        }?;
        self.refusals += 1;
        let count = self.refused.entry(uid).or_insert(0);
        *count += 1;
        if *count == VALVE {
            self.valves += 1;
            if let Some(unit) = g.units.get_mut(&uid) {
                unit.moves_left = 0.0;
                unit.attacks_left = 0;
            }
        }
        Some(reason)
    }

    fn clone_box(&self) -> Box<dyn crate::game::ActionGate> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

#[cfg(test)]
pub(crate) fn gate_refuses(g: &mut Game, pid: usize, action: &Action) -> Option<&'static str> {
    g.check_host_gate(pid, action)
}

fn gap(g: &Game, from: Pos, plots: &[Pos]) -> i32 {
    plots
        .iter()
        .map(|p| g.wdist(from, *p))
        .min()
        .unwrap_or(i32::MAX)
}

/// A draw on `[0, 1)` for one game, turn, unit and purpose. A hash, so it
/// never touches the game's own random stream.
fn draw(seed: u64, turn: u32, uid: u32, salt: u64) -> f64 {
    let mut z = seed
        ^ (turn as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (uid as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// `dice::effective_strength`: a tenth of a point of strength per hit point lost.
fn effective(base: f64, hp: i32) -> f64 {
    crate::game::effective_strength(base, hp)
}

/// `dice::mean_damage`.
fn mean_damage(att: f64, def: f64) -> f64 {
    crate::game::expected_damage(att, def)
}

/// A ship that can strike.
fn ship(g: &Game, unit: &Unit) -> bool {
    let spec = &g.rules.units[unit.kind];
    spec.class == "military"
        && spec.domain.as_deref() == Some("sea")
        && (spec.is_melee_capable() || spec.has_ranged_attack())
}

/// A land unit that can strike, on land.
fn land_fighter(g: &Game, unit: &Unit) -> bool {
    let spec = &g.rules.units[unit.kind];
    spec.class == "military"
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && !g.is_embarked(unit)
        && (spec.is_melee_capable() || spec.has_ranged_attack())
}

fn host_class(g: &Game, unit: &Unit) -> HostClass {
    let spec = &g.rules.units[unit.kind];
    if spec.siege {
        HostClass::Siege
    } else if spec.has_ranged_attack() {
        HostClass::Ranged
    } else if matches!(
        spec.promotion_class.as_str(),
        "light_cavalry" | "heavy_cavalry"
    ) {
        HostClass::Cavalry
    } else {
        HostClass::Melee
    }
}

/// The base strength a unit strikes a land unit with, before wounds, as the
/// fit reads it: melee strength, ranged strength, or a siege gun's bombard
/// less 17.
fn attack_base(g: &Game, unit: &Unit) -> f64 {
    let spec = &g.rules.units[unit.kind];
    if spec.siege {
        (spec.bombard_strength.max(spec.ranged_strength) - SIEGE_VS_UNITS).max(0.0)
    } else if spec.has_ranged_attack() {
        spec.ranged_strength
    } else {
        spec.strength
    }
}

/// The blow's edge and expected damage, base strengths and wounds only.
fn blow(g: &Game, attacker: &Unit, defender: &Unit) -> (f64, f64) {
    let att = effective(attack_base(g, attacker), attacker.hp);
    let def = effective(g.rules.units[defender.kind].strength, defender.hp);
    (att - def, mean_damage(att, def))
}

/// A measured seat's unit a blow can land on: a land fighter not standing in
/// its own city (the blow would land on the city).
fn struck_unit_of(g: &Game, unit: &Unit) -> bool {
    land_fighter(g, unit)
        && !g
            .city_at(unit.pos)
            .is_some_and(|cid| g.cities.get(&cid).is_some_and(|c| c.owner == unit.owner))
}

fn shooter(g: &Game, unit: &Unit) -> bool {
    let spec = &g.rules.units[unit.kind];
    spec.siege || spec.has_ranged_attack()
}

/// One unit of the measured seat a governed unit can strike this turn.
#[derive(Clone, Debug)]
struct Target {
    pos: Pos,
    stand: Pos,
    edge: f64,
    features: TargetFeatures,
}

/// Exact reach: from its own tile, or a tile of the engine's movement flood
/// with movement left to strike, free of other units, in line of sight.
fn exact_targets(g: &Game, uid: u32, victims: &[u32]) -> Vec<Target> {
    let unit = &g.units[&uid];
    let shoots = shooter(g, unit);
    let range = if shoots { g.unit_attack_range(uid) } else { 1 };
    let fires_after_moving =
        !g.rules.units[unit.kind].sets_up() || g.siege_may_attack_after_moving(unit);
    let arrivals: Vec<(Pos, f64)> = if unit.moves_left > 0.0 {
        g.approach_arrivals(uid)
            .into_iter()
            .filter(|(pos, kept)| *kept > 0.0 && g.unit_ids_at(*pos).is_empty())
            .collect()
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    for vid in victims {
        let Some(other) = g.units.get(vid) else {
            continue;
        };
        let distance = g.wdist(unit.pos, other.pos);
        if distance > MAX_GAP {
            continue;
        }
        let stand = if shoots {
            if distance <= range && g.unit_has_line_of_sight(uid, other.pos) {
                Some(unit.pos)
            } else if fires_after_moving {
                arrivals
                    .iter()
                    .filter(|(pos, _)| {
                        g.wdist(*pos, other.pos) <= range && g.battle_line_of_sight(*pos, other.pos)
                    })
                    .min_by_key(|(pos, _)| (g.wdist(*pos, unit.pos), *pos))
                    .map(|(pos, _)| *pos)
            } else {
                None
            }
        } else if distance == 1 {
            Some(unit.pos)
        } else {
            arrivals
                .iter()
                .filter(|(pos, _)| g.wdist(*pos, other.pos) == 1 && g.city_at(*pos).is_none())
                .max_by(|a, b| {
                    g.tile_defense_bonus(a.0)
                        .total_cmp(&g.tile_defense_bonus(b.0))
                        .then(b.0.cmp(&a.0))
                })
                .map(|(pos, _)| *pos)
        };
        let Some(stand) = stand else {
            continue;
        };
        let (edge, dealt) = blow(g, unit, other);
        out.push(Target {
            pos: other.pos,
            stand,
            edge,
            features: TargetFeatures {
                hp: other.hp as i16,
                dealt: dealt as f32,
                shooter: shooter(g, other),
                distance: distance.clamp(0, 255) as u8,
                still: stand == unit.pos,
            },
        });
    }
    out
}

/// Play one drawn strike: walk to the stand if it must, then strike.
fn strike(g: &mut Game, pid: usize, uid: u32, target: &Target, shoots: bool) -> bool {
    strike_from(g, pid, uid, target.stand, target.pos, shoots)
}

/// Walk to `stand` if the unit must, then strike `at`: a unit or a city.
fn strike_from(g: &mut Game, pid: usize, uid: u32, stand: Pos, at: Pos, shoots: bool) -> bool {
    if g.units.get(&uid).map(|u| u.pos) != Some(stand) {
        let moved = g
            .apply(
                pid,
                &Action::MoveTo {
                    unit: uid,
                    to: stand,
                },
            )
            .is_ok();
        if !moved || g.units.get(&uid).map(|u| u.pos) != Some(stand) {
            return false;
        }
    }
    let action = if shoots {
        Action::Ranged {
            unit: uid,
            target: at,
        }
    } else {
        Action::Attack {
            unit: uid,
            target: at,
        }
    };
    g.apply(pid, &action).is_ok()
}

/// ⭐ The siege train: a chair at war with a measured seat whose siege units
/// are fewer than [`LIVE_SIEGE_SHARE`] of its land fighters, and has none at
/// the front of a queue, puts its strongest siege unit (bombard strength) at
/// the front of the queue of the city nearest the measured seat's cities that
/// can train one. Played while the turn is the chair's, before its own AI
/// moves (after it, the turn has passed and the order is refused): the AI
/// fills empty queues, and `Produce` keeps the displaced item's work.
fn train_siege(g: &mut Game, pid: usize, host: &HostTactics, counts: &mut GateCounts) {
    let foes = foes(g, pid, &host.victims);
    if foes.is_empty() {
        return;
    }
    let (mut fighters, mut siege) = (0usize, 0usize);
    for uid in g.player_unit_ids(pid) {
        let unit = &g.units[&uid];
        if land_fighter(g, unit) {
            fighters += 1;
            siege += usize::from(g.rules.units[unit.kind].siege);
        }
    }
    let queued = g.cities.values().any(|city| {
        city.owner == pid
            && matches!(city.queue.first(), Some(Item::Unit { unit }) if g.rules.units[unit].siege)
    });
    if fighters == 0 || queued || siege as f64 >= host.rates.siege_share * fighters as f64 {
        return;
    }
    let foe_cities: Vec<Pos> = g
        .cities
        .values()
        .filter(|city| foes.contains(&city.owner))
        .map(|city| city.pos)
        .collect();
    let mut cities: Vec<(i32, u32)> = g
        .cities
        .iter()
        .filter(|(_, city)| city.owner == pid)
        .map(|(&cid, city)| (gap(g, city.pos, &foe_cities), cid))
        .collect();
    cities.sort_by_key_shared(|&key| key);
    let mut guns: Vec<(f64, Name)> = g
        .rules
        .units
        .iter()
        .filter(|(_, spec)| {
            spec.siege
                && spec.class == "military"
                && spec.domain.as_deref().is_none_or(|d| d == "land")
        })
        .map(|(name, spec)| (spec.bombard_strength.max(spec.ranged_strength), *name))
        .collect();
    guns.sort_by_shared(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.as_str().cmp(b.1.as_str()))
    });
    for (_, cid) in cities {
        for (_, gun) in &guns {
            let item = Item::Unit { unit: *gun };
            if g.can_produce(pid, cid, &item)
                && g.apply(pid, &Action::Produce { city: cid, item }).is_ok()
            {
                counts.siege_queued += 1;
                return;
            }
        }
    }
}

/// ⭐ Which governed units strike a city of ours this turn: one draw a
/// chair-turn for an assault, at [`LIVE_ASSAULT`] by the units in reach (at
/// least [`LIVE_SIEGE_HOLDS`] when last turn's struck city is in reach), and
/// in an assault one draw a unit at [`LIVE_ASSAULT_STRIKE`]; an assault whose
/// draws strike nothing strikes with its first unit (shooters first). Read
/// before any unit moves, as the census reads a turn's reach.
fn assault(
    g: &Game,
    pid: usize,
    host: &HostTactics,
    ours: &[u32],
    victim_plots: &[Pos],
    share: ReachShare,
    counts: &mut GateCounts,
) -> BTreeSet<u32> {
    let foes = foes(g, pid, &host.victims);
    let in_reach: Vec<(u32, bool, bool, Pos)> = ours
        .iter()
        .filter_map(|&uid| {
            let unit = g.units.get(&uid)?;
            if gap(g, unit.pos, victim_plots) > MAX_GAP {
                return None;
            }
            let (_, city, still) = city_in_reach(g, uid, &foes)?;
            Some((uid, shooter(g, unit), still, city))
        })
        .collect();
    let mut strikers = BTreeSet::new();
    let Some(&(first, _, _, _)) = in_reach.first() else {
        return strikers;
    };
    counts.assault_chances += 1;
    let rates = &host.rates;
    // The units the rates count, and how many of them the board lets strike.
    let counted = if rates.open_reach {
        open_reach(g, ours, &foes).max(in_reach.len())
    } else {
        in_reach.len()
    };
    let mut odds = rates.assault[counted.min(rates.assault.len()) - 1];
    let holds = share.siege.is_some_and(|(turn, city)| {
        turn + 1 == g.turn && in_reach.iter().any(|&(_, _, _, c)| c == city)
    });
    if rates.open_reach {
        // Turns with a unit in open reach and none in exact reach draw
        // nothing: half the missing share is made up here.
        let exact = in_reach.len() as f64 / counted as f64;
        odds = (odds * rates.assault_factor / (0.5 + 0.5 * exact)).min(1.0);
    }
    if holds {
        counts.siege_chances += 1;
        odds = odds.max(rates.siege_holds);
    }
    if draw(host.seed, g.turn, pid as u32, 6) >= odds {
        return strikers;
    }
    counts.assaults += 1;
    counts.sieges_held += u32::from(holds);
    for &(uid, shoots, still, _) in &in_reach {
        let mut chance = rates.strike[usize::from(shoots)][usize::from(still)];
        if rates.open_reach {
            chance /= STRIKE_SHARE_PRIOR[usize::from(still)];
        }
        chance *= rates.strike_factor;
        if draw(host.seed, g.turn, uid, 5) < chance {
            strikers.insert(uid);
        }
    }
    if strikers.is_empty() {
        strikers.insert(first);
    }
    strikers
}

/// How many of `ours` have a city of `foes` in open-ground reach.
fn open_reach(g: &Game, ours: &[u32], foes: &[usize]) -> usize {
    let cities: Vec<Pos> = g
        .cities
        .values()
        .filter(|city| foes.contains(&city.owner))
        .map(|city| city.pos)
        .collect();
    ours.iter()
        .filter_map(|uid| g.units.get(uid))
        .filter(|unit| {
            cities
                .iter()
                .any(|&city| open_ground(g, unit, g.wdist(unit.pos, city)).0)
        })
        .count()
}

/// A city of `foes` this unit can strike this turn: `(stand, city, still)`,
/// by the reach rules of [`exact_targets`]: a shooter within its range in
/// line of sight, a melee unit beside the city, from its own tile (`still`)
/// or a tile of the movement flood with movement left, free of units and
/// not a city. The nearest city wins, then one struck without moving.
fn city_in_reach(g: &Game, uid: u32, foes: &[usize]) -> Option<(Pos, Pos, bool)> {
    let unit = g.units.get(&uid)?;
    let shoots = shooter(g, unit);
    let range = if shoots { g.unit_attack_range(uid) } else { 1 };
    let fires_after_moving =
        !g.rules.units[unit.kind].sets_up() || g.siege_may_attack_after_moving(unit);
    let mut cities: Vec<Pos> = g
        .cities
        .values()
        .filter(|city| foes.contains(&city.owner) && g.wdist(unit.pos, city.pos) <= MAX_GAP)
        .map(|city| city.pos)
        .collect();
    if cities.is_empty() {
        return None;
    }
    cities.sort_by_key_shared(|pos| (g.wdist(unit.pos, *pos), *pos));
    let arrivals: Vec<Pos> = if unit.moves_left > 0.0 {
        g.approach_arrivals(uid)
            .into_iter()
            .filter(|(pos, kept)| {
                *kept > 0.0 && g.unit_ids_at(*pos).is_empty() && g.city_at(*pos).is_none()
            })
            .map(|(pos, _)| pos)
            .collect()
    } else {
        Vec::new()
    };
    for city in cities {
        let distance = g.wdist(unit.pos, city);
        if shoots {
            if distance <= range && g.unit_has_line_of_sight(uid, city) {
                return Some((unit.pos, city, true));
            }
            if fires_after_moving {
                if let Some(stand) = arrivals
                    .iter()
                    .filter(|pos| {
                        g.wdist(**pos, city) <= range && g.battle_line_of_sight(**pos, city)
                    })
                    .min_by_key(|pos| (g.wdist(**pos, unit.pos), **pos))
                {
                    return Some((*stand, city, false));
                }
            }
        } else if distance == 1 {
            return Some((unit.pos, city, true));
        } else if let Some(stand) = arrivals
            .iter()
            .filter(|pos| g.wdist(**pos, city) == 1)
            .max_by(|a, b| {
                g.tile_defense_bonus(**a)
                    .total_cmp(&g.tile_defense_bonus(**b))
                    .then(b.cmp(a))
            })
        {
            return Some((*stand, city, false));
        }
    }
    None
}

/// The measured seats `pid` is at war with.
fn foes(g: &Game, pid: usize, victims: &[usize]) -> Vec<usize> {
    victims
        .iter()
        .copied()
        .filter(|&v| v != pid && g.is_at_war(pid, v))
        .collect()
}

/// How often what the fit counted was possible on the board, counted as the
/// game goes. The fit's rates are read on open-ground reach and on "closer",
/// both of which count units that could not act: a target rough ground or a
/// zone of control puts out of reach, a unit already beside us that cannot
/// close. The switch acts only where the board allows, so it draws at the
/// fitted rate divided by this share and the census reads the fitted rate
/// back. Each entry is `[rows, possible]`, counted on the units the
/// measured seat sees (the rows the fit and the census read).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReachShare {
    /// Open-ground reach that was exact, indexed by "in reach without moving".
    pub strike: [[u32; 2]; 2],
    /// Units that struck nothing and had a tile that closed on us, by the
    /// advance table's column: declined, then nothing in reach at a gap of 3
    /// or less, 4 to 5, 6 or more.
    pub close: [[u32; 2]; 4],
    /// The turn this chair last struck a city of ours without taking it,
    /// and the city: the siege holds next turn ([`LIVE_SIEGE_HOLDS`]).
    pub siege: Option<(u32, Pos)>,
}

/// The advance table's column for a situation (`host_enemy::ADVANCE`).
fn column(situation: Situation) -> usize {
    match situation {
        Situation::Declined => 0,
        Situation::Gap(gap) if gap <= 3 => 1,
        Situation::Gap(gap) if gap <= 5 => 2,
        Situation::Gap(_) => 3,
    }
}

/// The shares a chair starts from, pooled over every governed unit-turn of
/// the lane recipe (CI, 2026-11-12, 8 worlds, 1,091 unit-turns): exact reach
/// of an open-ground target that must move first 68 of 151, in reach without
/// moving 72 of 77; a tile to close to when declining 75 of 190, at a gap of
/// 3 or less 98 of 228, 4 to 5 222 of 234, 6 or more 368 of 401. A chair
/// meets a handful of such turns a game, so its own count is shrunk toward
/// these.
const STRIKE_SHARE_PRIOR: [f64; 2] = [0.450, 0.935];
const CLOSE_SHARE_PRIOR: [f64; 4] = [0.395, 0.430, 0.949, 0.918];
/// The prior's weight, in unit-turns.
const SHARE_PRIOR_ROWS: f64 = 8.0;

impl ReachShare {
    /// The chair's own share, shrunk toward the pooled one.
    fn share(row: [u32; 2], prior: f64) -> f64 {
        (row[1] as f64 + SHARE_PRIOR_ROWS * prior) / (row[0] as f64 + SHARE_PRIOR_ROWS)
    }
}

/// The fitted chance this unit strikes, on the fit's own features, read on
/// open-ground reach (exact reach where open ground saw none: a road's
/// doing).
fn fitted_strike(
    g: &Game,
    pid: usize,
    unit: &Unit,
    open: &[(InReach, f64)],
    exact: &[Target],
) -> (f64, bool) {
    let still = if open.is_empty() {
        exact.iter().any(|t| t.features.still)
    } else {
        open.iter().any(|t| t.0 .4)
    };
    let edge = if open.is_empty() {
        exact.iter().map(|t| t.edge).fold(f64::MIN, f64::max)
    } else {
        open.iter().map(|t| t.1).fold(f64::MIN, f64::max)
    };
    let features = StrikeFeatures {
        class: host_class(g, unit),
        owner: Owner::Major,
        hp: unit.hp as i16,
        home: g
            .cities
            .values()
            .any(|c| c.owner == pid && g.wdist(c.pos, unit.pos) <= 1),
        edge: edge as f32,
        targets: open.len().max(exact.len()),
        still,
    };
    (strike_probability(&features) as f64, still)
}

/// The open-ground targets of `unit` among `victims`, as the fit reads them,
/// each with its strength edge.
fn open_targets(g: &Game, unit: &Unit, victims: &[&Unit]) -> Vec<(InReach, f64)> {
    let mut out = Vec::new();
    for other in victims {
        let distance = g.wdist(unit.pos, other.pos);
        let (reach, still) = open_ground(g, unit, distance);
        if reach {
            let (edge, dealt) = blow(g, unit, other);
            out.push(((other.id, distance, other.hp, dealt, still), edge));
        }
    }
    out
}

/// Walk one step of the host's move: to the reachable tile that closes most
/// on the measured seat (a shooter stops at its range), or, stepping away, to
/// the one farthest from it. `false` when no tile does better than standing.
fn step(g: &mut Game, pid: usize, uid: u32, plots: &[Pos], closer: bool) -> bool {
    let here = g.units.get(&uid).map(|u| u.pos);
    let Some(to) = step_to(g, uid, plots, closer) else {
        return false;
    };
    g.apply(pid, &Action::MoveTo { unit: uid, to }).is_ok()
        && g.units.get(&uid).map(|u| u.pos) != here
}

/// The tile [`step`] would walk to, if any does better than standing.
fn step_to(g: &Game, uid: u32, plots: &[Pos], closer: bool) -> Option<Pos> {
    let unit = g.units.get(&uid)?;
    let here = unit.pos;
    let wanted = if shooter(g, unit) {
        g.unit_attack_range(uid).max(1)
    } else {
        1
    };
    let now = gap(g, here, plots);
    let tiles: Vec<Pos> = if unit.moves_left > 0.0 {
        g.approach_arrivals(uid)
            .into_iter()
            .map(|(pos, _)| pos)
            .filter(|pos| g.unit_ids_at(*pos).is_empty() && g.city_at(*pos).is_none())
            .collect()
    } else {
        Vec::new()
    };
    if closer {
        tiles
            .into_iter()
            .filter(|t| gap(g, *t, plots) < now && gap(g, *t, plots) >= wanted)
            .min_by(|a, b| {
                (gap(g, *a, plots) - wanted)
                    .abs()
                    .cmp(&(gap(g, *b, plots) - wanted).abs())
                    .then(
                        g.tile_defense_bonus(*b)
                            .total_cmp(&g.tile_defense_bonus(*a)),
                    )
                    .then(a.cmp(b))
            })
    } else {
        tiles
            .into_iter()
            .filter(|t| gap(g, *t, plots) > now)
            .max_by(|a, b| {
                gap(g, *a, plots)
                    .cmp(&gap(g, *b, plots))
                    .then(
                        g.tile_defense_bonus(*a)
                            .total_cmp(&g.tile_defense_bonus(*b)),
                    )
                    .then(b.cmp(a))
            })
    }
}

/// Set the gate for `pid`'s turn and play the strikes and steps it draws.
///
/// Every governed unit: its AI may not strike a measured seat's unit this
/// turn, nor move it. The harness plays what the draws say instead: a
/// strike, else a step toward the measured seat (`advance_probability`), a
/// step away (the live host's rate, [`LIVE_AWAY`]), or nothing.
fn govern(
    g: &mut Game,
    pid: usize,
    host: &HostTactics,
    counts: &mut GateCounts,
    share: &mut ReachShare,
) {
    let foes = foes(g, pid, &host.victims);
    if foes.is_empty() {
        return;
    }
    // ⭐ The measured seat's units and, since the siege (2026-12-16), its
    // cities: a chair's unit beside an empty city of ours is governed, closes
    // on it and can besiege it. With units alone, the units the siege could
    // reach were the ones shadowing our field army: the first five games of
    // a Deity block drew no city strike in 893 governed unit-turns, while
    // the chairs' own AI took six of our cities.
    let victim_plots: Vec<Pos> = g
        .units
        .values()
        .filter(|u| foes.contains(&u.owner))
        .map(|u| u.pos)
        .chain(
            g.cities
                .values()
                .filter(|city| foes.contains(&city.owner))
                .map(|city| city.pos),
        )
        .collect();
    let mut gate = Gate {
        player: pid,
        victims: foes.clone(),
        ..Gate::default()
    };
    // The shares are counted on the units the measured seat sees, the rows
    // the fit and the census read; they apply to every governed unit.
    let seen: BTreeSet<Pos> = foes.iter().flat_map(|&v| g.player_visibility(v)).collect();
    let turn = g.turn;
    let mut ours: Vec<u32> = g
        .player_unit_ids(pid)
        .into_iter()
        .filter(|uid| {
            let unit = &g.units[uid];
            land_fighter(g, unit) || (host.rates.ships && ship(g, unit))
        })
        .collect();
    ours.sort_by_key_shared(|uid| (!shooter(g, &g.units[uid]), *uid));
    let strikers = assault(g, pid, host, &ours, &victim_plots, *share, counts);
    for uid in ours {
        let Some(unit) = g.units.get(&uid).cloned() else {
            continue;
        };
        let start = gap(g, unit.pos, &victim_plots);
        if start > MAX_GAP {
            continue;
        }
        counts.units += 1;
        counts.siege_units += u32::from(g.rules.units[unit.kind].siege);
        gate.no_unit_strike.insert(uid);
        gate.hold.insert(uid);
        // ⭐ The siege: in an assault turn the drawn units strike a city of
        // ours first. See [`assault`].
        if strikers.contains(&uid) {
            if let Some((stand, city, _)) = city_in_reach(g, uid, &foes) {
                counts.city_strikes_drawn += 1;
                if strike_from(g, pid, uid, stand, city, shooter(g, &unit)) {
                    counts.city_strikes_landed += 1;
                    if g.city_at(city)
                        .and_then(|cid| g.cities.get(&cid))
                        .is_some_and(|c| c.owner == pid)
                    {
                        counts.cities_taken += 1;
                        share.siege = None;
                    } else {
                        share.siege = Some((turn, city));
                    }
                } else {
                    counts.city_strikes_failed += 1;
                }
                continue;
            }
        }
        let victim_units: Vec<Unit> = g
            .units
            .values()
            .filter(|u| foes.contains(&u.owner) && struck_unit_of(g, u))
            .cloned()
            .collect();
        let victim_refs: Vec<&Unit> = victim_units.iter().collect();
        let open = open_targets(g, &unit, &victim_refs);
        let ids: Vec<u32> = victim_units.iter().map(|u| u.id).collect();
        let exact = exact_targets(g, uid, &ids);
        let situation = if open.is_empty() && exact.is_empty() {
            Situation::Gap(start.clamp(0, 255) as u8)
        } else {
            let (fitted, still) = fitted_strike(g, pid, &unit, &open, &exact);
            let row = &mut share.strike[usize::from(still)];
            if seen.contains(&unit.pos) {
                row[0] += 1;
                row[1] += u32::from(!exact.is_empty());
            }
            let chance =
                (fitted / ReachShare::share(*row, STRIKE_SHARE_PRIOR[usize::from(still)])).min(1.0);
            if !exact.is_empty() && draw(host.seed, turn, uid, 1) < chance {
                counts.strikes_drawn += 1;
                let utility: Vec<f64> = exact
                    .iter()
                    .map(|t| target_utility(&t.features) as f64)
                    .collect();
                let top = utility.iter().copied().fold(f64::MIN, f64::max);
                let total: f64 = utility.iter().map(|u| crate::math::exp(u - top)).sum();
                let mut left = draw(host.seed, turn, uid, 2) * total;
                let mut pick = exact.len() - 1;
                for (k, u) in utility.iter().enumerate() {
                    left -= crate::math::exp(u - top);
                    if left < 0.0 {
                        pick = k;
                        break;
                    }
                }
                if strike(g, pid, uid, &exact[pick], shooter(g, &unit)) {
                    counts.strikes_landed += 1;
                } else {
                    counts.strikes_failed += 1;
                }
                continue;
            }
            Situation::Declined
        };
        // Close at the fitted rate over the share that could; else step away
        // at the live rate among the rest; else hold.
        let fitted_close = advance_probability(unit.hp as i16, situation) as f64;
        let can_close = step_to(g, uid, &victim_plots, true).is_some();
        let col = column(situation);
        let row = &mut share.close[col];
        if seen.contains(&unit.pos) {
            row[0] += 1;
            row[1] += u32::from(can_close);
        }
        let share = ReachShare::share(*row, CLOSE_SHARE_PRIOR[col]);
        let close = (host.rates.close_factor * fitted_close / share).min(1.0);
        let away = LIVE_AWAY[usize::from(unit.hp > 25)] / (1.0 - fitted_close).max(0.05);
        if can_close && draw(host.seed, turn, uid, 3) < close {
            if step(g, pid, uid, &victim_plots, true) {
                counts.closed += 1;
            }
        } else if draw(host.seed, turn, uid, 4) < away {
            if step(g, pid, uid, &victim_plots, false) {
                counts.stepped_away += 1;
            }
        } else {
            counts.held += 1;
        }
    }
    g.host_gate = Some(Box::new(gate));
}

/// A measured seat's unit in open-ground reach: `(id, distance, hp, expected
/// damage, in reach without moving)`.
type InReach = (u32, i32, i32, f64, bool);

/// One of the chair's units as the census reads it at the start of its turn.
struct Watched {
    uid: u32,
    start: Pos,
    hp: i32,
    gap: Option<i32>,
    /// `(victim uid, distance, hp, expected damage, still)` per unit in
    /// open-ground reach.
    targets: Vec<InReach>,
    /// What the fitted tables give this row: the strike chance (with a
    /// target in reach) and the chance it closes if it strikes nothing.
    fitted_strike: f64,
    fitted_close: f64,
}

/// The census's view of a chair's turn: taken at the start, closed at the end.
struct Watch {
    rows: Vec<Watched>,
    /// City attacks are counted across domains, separately from the
    /// land-only fit. A ship can be lost in the attack it makes.
    ships: BTreeSet<u32>,
    first_new_id: u32,
    turn: u32,
    /// The measured seats' units at the start: tile and id.
    victims_at: BTreeMap<Pos, u32>,
    /// The measured cities and whether we were at war before acting.
    /// A chair may declare war and attack in the very same turn.
    victim_cities: BTreeMap<Pos, bool>,
    victim_plots: Vec<Pos>,
    log_start: usize,
}

/// Open-ground reach, as `tools/fit_host_enemy.py::reaches` has it.
fn open_ground(g: &Game, unit: &Unit, distance: i32) -> (bool, bool) {
    let spec = &g.rules.units[unit.kind];
    let moves = g.unit_max_moves(unit.id).floor().max(1.0) as i32;
    if !shooter(g, unit) {
        return (distance <= moves, distance == 1);
    }
    let range = g.unit_attack_range(unit.id).max(1);
    let still = distance <= range;
    if spec.sets_up() && !g.siege_may_attack_after_moving(unit) {
        return (still, still);
    }
    (distance <= range + (moves - 1).max(0), still)
}

impl Watch {
    fn begin(g: &Game, pid: usize, host: &HostTactics) -> Watch {
        let foes = foes(g, pid, &host.victims);
        // The unit a blow on a tile lands on: its fighter, else whoever is there.
        let mut victims_at: BTreeMap<Pos, u32> = BTreeMap::new();
        for unit in g.units.values().filter(|u| foes.contains(&u.owner)) {
            let fighter = struck_unit_of(g, unit);
            let held = victims_at.get(&unit.pos).is_some_and(|id| {
                g.units
                    .get(id)
                    .is_some_and(|other| struck_unit_of(g, other))
            });
            if fighter || !held {
                victims_at.insert(unit.pos, unit.id);
            }
        }
        let victim_cities: BTreeMap<Pos, bool> = g
            .cities
            .values()
            .filter(|c| c.owner != pid && host.victims.contains(&c.owner))
            .map(|c| (c.pos, foes.contains(&c.owner)))
            .collect();
        let victim_plots: Vec<Pos> = victims_at.keys().copied().collect();
        let struck: Vec<&Unit> = g
            .units
            .values()
            .filter(|u| foes.contains(&u.owner) && struck_unit_of(g, u))
            .collect();
        // The fit saw only what the seat could see.
        let seen: BTreeSet<Pos> = foes.iter().flat_map(|&v| g.player_visibility(v)).collect();
        let mut rows = Vec::new();
        let mut ships = BTreeSet::new();
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            if !victim_cities.is_empty()
                && g.rules.units[unit.kind].domain.as_deref() == Some("sea")
            {
                ships.insert(uid);
            }
            if !land_fighter(g, unit)
                || !seen.contains(&unit.pos)
                || !foes.iter().any(|&v| g.unit_visible_to(uid, v))
            {
                continue;
            }
            let open = open_targets(g, unit, &struck);
            let fitted_strike = if open.is_empty() {
                0.0
            } else {
                fitted_strike(g, pid, unit, &open, &[]).0
            };
            let gap = (!victim_plots.is_empty()).then(|| gap(g, unit.pos, &victim_plots));
            let situation = if open.is_empty() {
                Situation::Gap(gap.unwrap_or(i32::MAX).clamp(0, 255) as u8)
            } else {
                Situation::Declined
            };
            rows.push(Watched {
                uid,
                start: unit.pos,
                hp: unit.hp,
                gap,
                targets: open.into_iter().map(|(t, _)| t).collect(),
                fitted_strike,
                fitted_close: advance_probability(unit.hp as i16, situation) as f64,
            });
        }
        Watch {
            rows,
            ships,
            first_new_id: g.next_id,
            turn: g.turn,
            victims_at,
            victim_cities,
            victim_plots,
            log_start: g.log.len(),
        }
    }

    /// What each watched unit struck this turn, from the action log: a
    /// measured seat's unit (its id), a city of theirs, or someone else.
    fn finish(self, g: &Game, pid: usize, census: &mut TacticsCensus) {
        let mut struck: BTreeMap<u32, Struck> = BTreeMap::new();
        for (seat, action) in g.log.since(self.log_start) {
            if *seat != pid {
                continue;
            }
            let (Action::Attack { unit, target }
            | Action::Ranged { unit, target }
            | Action::AirStrike { unit, target }) = action
            else {
                continue;
            };
            let city = self.victim_cities.get(target);
            if city.is_some() {
                // A ship can sink in the attack. A unit both created and
                // lost within this turn appears in neither roster, and the
                // action log records its id alone. Report the gap explicitly.
                let naval = g
                    .units
                    .get(unit)
                    .map(|u| g.rules.units[u.kind].domain.as_deref() == Some("sea"))
                    .or_else(|| (*unit < self.first_new_id).then(|| self.ships.contains(unit)));
                census.add("city strikes with known domain", naval.is_some());
                if let Some(naval) = naval {
                    census.add("naval share of city strikes", naval);
                    if self.turn <= 100 {
                        census.add("naval share of city strikes through turn 100", naval);
                    }
                    if self.turn <= 60 {
                        census.add("naval share of city strikes through turn 60", naval);
                    }
                }
            }
            // Preserve the original per-land-unit fit against the enemies
            // at turn start, regardless of what the all-domain census saw.
            if matches!(action, Action::AirStrike { .. }) {
                continue;
            }
            let what = if city == Some(&true) {
                Struck::City
            } else if let Some(vid) = self.victims_at.get(target) {
                Struck::Unit(*vid)
            } else {
                Struck::Other
            };
            let entry = struck.entry(*unit).or_insert(what);
            if !matches!(entry, Struck::Unit(_)) && matches!(what, Struck::Unit(_)) {
                *entry = what;
            }
        }
        for row in self.rows {
            let hit = struck.get(&row.uid).copied();
            let on_ours = match hit {
                Some(Struck::Unit(vid)) => Some(vid),
                _ => None,
            };
            if !row.targets.is_empty() {
                let still = row.targets.iter().any(|t| t.4);
                census.add("strike | in reach", on_ours.is_some());
                census.add(
                    if still {
                        "strike | in reach without moving"
                    } else {
                        "strike | must move first"
                    },
                    on_ours.is_some(),
                );
                census.add_weight("fitted: strike | in reach", row.fitted_strike);
                census.add_weight(
                    if still {
                        "fitted: strike | in reach without moving"
                    } else {
                        "fitted: strike | must move first"
                    },
                    row.fitted_strike,
                );
                if let Some(vid) = on_ours {
                    if row.targets.len() >= 2 {
                        if let Some(chosen) = row.targets.iter().find(|t| t.0 == vid) {
                            let n = row.targets.len() as f64;
                            let near = row.targets.iter().map(|t| t.1).min().unwrap_or(0);
                            let weak = row.targets.iter().map(|t| t.2).min().unwrap_or(0);
                            let hurt = row.targets.iter().map(|t| t.3).fold(f64::MIN, f64::max);
                            let tied = |pred: &dyn Fn(&InReach) -> bool| -> f64 {
                                row.targets.iter().filter(|t| pred(t)).count() as f64 / n
                            };
                            census.add("target: nearest", chosen.1 == near);
                            census.add_weight("target: nearest (chance)", tied(&|t| t.1 == near));
                            census.add("target: weakest", chosen.2 == weak);
                            census.add_weight("target: weakest (chance)", tied(&|t| t.2 == weak));
                            census.add("target: most damaged", chosen.3 == hurt);
                            census.add_weight(
                                "target: most damaged (chance)",
                                tied(&|t| t.3 == hurt),
                            );
                        }
                    }
                }
            }
            let Some(gap_then) = row.gap else {
                continue;
            };
            if hit.is_some() || (row.targets.is_empty() && gap_then > MAX_GAP) {
                continue;
            }
            let Some(now) = g.units.get(&row.uid).map(|u| u.pos) else {
                continue;
            };
            let gap_now = gap(g, now, &self.victim_plots);
            let closer = now != row.start && gap_now < gap_then;
            let away = now != row.start && gap_now > gap_then;
            census.add("closes | struck nothing", closer);
            census.add(
                if row.targets.is_empty() {
                    "closes | nothing in reach"
                } else {
                    "closes | declined"
                },
                closer,
            );
            census.add_weight("fitted: closes | struck nothing", row.fitted_close);
            census.add_weight(
                if row.targets.is_empty() {
                    "fitted: closes | nothing in reach"
                } else {
                    "fitted: closes | declined"
                },
                row.fitted_close,
            );
            if row.hp <= 25 {
                census.add("steps away | hp<=25, struck nothing", away);
                census.add("holds | hp<=25, struck nothing", now == row.start);
            } else {
                census.add("steps away | hp>25, struck nothing", away);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Struck {
    Unit(u32),
    City,
    Other,
}

/// A seat's AI with the switch around it. With `host` unset it is the bare
/// AI; a game whose seats are all unset plays exactly as it did.
pub struct HostTacticsSeat<A> {
    pub inner: A,
    pub host: Option<HostTactics>,
    pub census: TacticsCensus,
    /// What share of this chair's open-ground reach was exact, so far.
    pub reach_share: ReachShare,
}

impl<A> HostTacticsSeat<A> {
    pub fn new(inner: A, host: Option<HostTactics>) -> HostTacticsSeat<A> {
        HostTacticsSeat {
            inner,
            host,
            census: TacticsCensus::default(),
            reach_share: ReachShare::default(),
        }
    }
}

impl<A: Ai> Ai for HostTacticsSeat<A> {
    fn uses_player_observation(&self) -> bool {
        self.inner.uses_player_observation()
    }

    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        let Some(host) = self.host.clone() else {
            self.inner.take_turn(g, pid);
            return;
        };
        let watch = Watch::begin(g, pid, &host);
        if host.gate {
            govern(g, pid, &host, &mut self.census.gate, &mut self.reach_share);
            self.census.reach = self.reach_share;
            train_siege(g, pid, &host, &mut self.census.gate);
        }
        self.inner.take_turn(g, pid);
        if let Some(gate) = g
            .host_gate
            .take()
            .and_then(|gate| gate.into_any().downcast::<Gate>().ok())
        {
            self.census.gate.refusals += gate.refusals;
            self.census.gate.valves += gate.valves;
        }
        watch.finish(g, pid, &mut self.census);
    }

    fn set_site_shortcuts(&mut self, shortcuts: SiteShortcuts) {
        self.inner.set_site_shortcuts(shortcuts);
    }

    fn site_shortcuts(&self) -> SiteShortcuts {
        self.inner.site_shortcuts()
    }

    fn set_fog_honest(&mut self, on: bool) {
        self.inner.set_fog_honest(on);
    }

    fn strategy_label(&self) -> Option<&'static str> {
        self.inner.strategy_label()
    }

    fn plan_report(&self) -> Option<PlanReport> {
        self.inner.plan_report()
    }

    fn review_census(&self) -> Option<crate::strategic::ReviewCensus> {
        self.inner.review_census()
    }

    fn attach_journal(&mut self, journal: Journal) {
        self.inner.attach_journal(journal);
    }
}

#[cfg(test)]
mod tests;
