//! ⭐ `--rival-war-pace PCT` (2026-11-04): the rival chairs open wars on the
//! measured seats at the rate the live Firaxis AI opens them on ours.
//!
//! **Why.** At Standard speed the calibrated harness (`--rivals
//! firaxis-faithful --handicap rivals --rival-rung -2 --rival-pace`) is a
//! nearly peaceful world. Paired reads on 11-04 took 0.00-0.06 cities per
//! measured seat by turn 220-250 and showed a war in 3 of 16 trajectories,
//! the first at turn 175. The live Gran Colombia seat at Standard Immortal
//! (26 games, 11-04 10:44Z-18:30Z) had a war declared on it by turn 60 in 19%
//! of games, by turn 100 in 58% and by turn 250 in 92%. It faced 2.1 such wars
//! per game, lost 0.46 cities by turn 100 and 1.54 by turn 250, and took 0.69.
//! So every Standard read priced defensive and domination genes in a world
//! where nobody attacks.
//!
//! **Model.** -5f's 10-turn declaration hazard, fitted on 68 live games and
//! 119 wars (AUC 0.83, PR #4344): the logit is
//!
//! ```text
//! −4.96 + 1.53·[their city within 7 tiles of ours] + 0.24·[within 8-10]
//!       + 1.15·min(n, 4)/4   (n = their land soldiers within 4 of our cities)
//!       + 0.24·[a denouncement either way] − 1.41·[friends]
//!       + 0.13·ln(their power / ours) + 0.79·[late game]
//! ```
//!
//! The plain power ratio barely predicted a declaration, so proximity and
//! soldiers carry the model. The hazard is per RAW turn: live wars landed at
//! the same raw turn at Online and Standard (-af, 11-04: t42.5 against t43).
//! The per-turn chance is `1 − (1 − p10)^(1/10)`, and PCT scales the odds,
//! which is the calibration dial (100 = the fitted model as it stands).
//!
//! **Harness only.** The roll is a hash of (seed, turn, rival, target), so it
//! never draws from the game's own RNG. With the flag absent no seat is
//! wrapped and a game is byte-for-byte what it was. A declaration is a plain
//! `Action::DeclareWar`, which the engine may refuse (unmet, a peace treaty
//! still running). After that the rival chair's own AI fights the war.
//!
//! **The Deity opening (2026-12-15).** The fit came from Immortal games and
//! misses the Deity AI's early rush. In the live 6-player Continents Deity
//! ladder (12-08..15, 178 games; first turn a major rival is `at_war` with
//! us on the export), a rival was at war with our seat by turn 30 in 7% of
//! games, by 45 in 21%, by 60 in 26%, by 100 in 42% and by 150 in 57%. The
//! calibrated Deity proxy at PCT 100 (150 games) stood at 1%, 3%, 9%, 29%
//! and 49%. Its cumulative hazard trails by 0.21 at turn 45. From there to
//! turn 150 it grows as fast as the live one. Those early wars carry the
//! eliminations: live seats with three or fewer cities at turn 60 were
//! invaded at a median turn 40, won 0 of 25 and were eliminated in 11. So at
//! Deity ([`Pace::opening`]), through raw turn [`OPENING_RAW_TURN`], the
//! logit gains [`OPENING`]. That is the odds of an opening war, sized from
//! the census, and later turns are untouched. Off Deity nothing changes.
//!
//! **War footing (2026-12-16).** A war the knob declares is one the chair's
//! own AI never chose. A faithful chair keeps its drawn Science, Culture or
//! Religion lane at war, and the assessment hands a lane its plan ahead of
//! the "already at war" Conquest branch, so the chair's army stays home.
//! The live Firaxis AI declares in order to attack. In the live 6-player
//! Deity ladder our seat lost 1.54 cities a game in the all-victories lane
//! (0.54 by turn 100) and was eliminated in 24% of games. The proxy with the
//! opening above lost 0.17 cities a game and was never eliminated, though
//! its wars now start on time and its chairs field 3.0x our military at
//! turn 50 and 2.0x at 100, close to the live 2.8x at 60 and 2.4x at 100.
//! (Lifting `--rival-host-tactics` takes fewer cities, not more: 0.05 a game
//! against 0.38 over 21 paired games.) So at Deity a knob declaration
//! puts the chair on a war footing: it drops its lane (`AdvancedAi::adapt`),
//! so the assessment's at-war branch takes Conquest, for
//! [`WAR_FOOTING_TURNS`] raw turns or until it is at peace with every seat
//! it declared on. Then the drawn lane returns (`AdvancedAi::retarget`). A
//! chair with no lane (own choice) already fought its wars. Off Deity
//! nothing changes.
//!
//! **No friendships below Deity.** A chair turns down a measured seat's
//! friendship, alliance or defensive pact, and its own such offers to one
//! are withdrawn. The live Immortal AI almost never befriends our seat (91%
//! of rivals were Unfriendly by turn 10, and 0 of 555 rival-turns were
//! allied). Without this the seat's friendship offers bought peace from every
//! chair, and a friendship blocks any declaration until it expires.
//!
//! **Friendships at the live Deity rate (2026-12-18).** The live Deity AI
//! does befriend our seat. In the T11 Deity ladder (97 vanilla 6-player
//! games, 12-04..16, 453 rival pairs, 35,162 met rival-turns at peace) a
//! rival was a declared friend in 1% of those turns through turn 30, 13% at
//! 31-60, 37% at 61-90 and 46% at 91-150; 47% of pairs became friends at
//! some point. No rival ever declared war on a friend, so the proxy without
//! friendships fought far more wars than live: an 80-game oldguard Deity
//! read had a rival at war with our seat by turns 30/45/60/100/150 in
//! 19/36/38/68/89% of games against live 7/21/26/42/57%. Live friendships
//! start only from the Friendly state and, once struck, hold: 507 of the 590
//! that ended were renewed within two turns, and after a pair's first
//! friendship it was friends in 87% of its turns at peace. So at Deity
//! ([`Pace::opening`]) each chair keeps a *warm* set of measured seats. A
//! cold pair turns warm on a met turn at peace with no
//! denouncement either way with the chance [`WARM_HAZARD`] of its raw-turn
//! band: the live chance that such a never-friend pair struck its first
//! friendship the next turn. A warm chair accepts the seat's friendship,
//! offers its own every turn they are not friends, and keeps the chair AI's
//! own friendship offers. When a friendship lapses the pair stays warm with
//! [`RENEWAL`], and a war between them makes it cold; a cold pair turns
//! warm again on the same chance. Alliances and pacts are still turned down.
//! Below Deity nothing changes.
//!
//! **An oldguard chair declares for itself after the opening (2026-12-18).**
//! The fit above is every live declaration on our seat, so a chair whose own
//! AI also declares counts twice. The `oldguard` chair does: since it guards
//! its civilians (`AdvancedAi::oldguard_rival_chair`) its own declarations
//! alone reach our Science seat by turn 100 in 29% of Deity games and by 150
//! in 46% (40 games, the knob held to the base hazard), against live totals
//! of 38% and 48%, and the knob on top read 82% and 92% with the opening.
//! So at Deity an oldguard chair ([`Pace::own_wars`]) rolls only through
//! [`OPENING_RAW_TURN`], the Deity rush its own AI never fights (its own
//! declarations reached 3% of games by turn 45 against live's 23%), and
//! without the [`OPENING`] lift, which was sized on chairs that declare
//! nothing for themselves: with it the knob alone had 40% of games at war by
//! turn 30 against live's 6%.
//!
//! **An RHAI chair declares at one rate all game (2026-12-24).** Live RHAI
//! v5.222 opened 1.6, 2.1 and 1.6 wars on our seat per 100 rival-turns met and
//! at peace in turns 1-30, 31-60 and 61-100 (36 Deity games, 12-20..23): no
//! rush. With the [`OPENING`] lift at PCT 1200 the `rhai-5-live` chairs opened
//! 6.5, 5.0 and 2.0, and 89% of seats were at war by turn 45 against 42% live.
//! The lift was always too much for them, and meeting our seat sooner made it
//! worse: on the same 47 maps the build of the day before had 64% at war by
//! then, and this one 72% without the chairs' Scouts
//! (`AdvancedAi::set_rival_scouts`). So a [`Pace::live_army`] chair rolls
//! without the lift, at the rate `docs/CHEAT_SCALE.md` gives.
//!
//! **And it befriends our seat under a third as often (2026-12-24).**
//! [`WARM_HAZARD`] was counted on Firaxis' own AI. In the same 36 RHAI games
//! the same count gives 0 first friendships in 349 rival-turns through turn 30
//! and 23 in 5,256 after ([`RHAI_WARM_HAZARD`]). At the Firaxis rate the chairs
//! were our friends in 16% of their turns at peace in turns 31-60 and 27% in
//! 61-90, against 3% and 9% live. Of 33 friendships that ended live, 26 were
//! struck again within two turns, so [`RENEWAL`] stands. A friend declares no
//! war, so fewer friends open more: PCT went from 800 to 525 with this.
//!
//! **And it seldom attacks together (2026-12-24).** Live, when a rival opened
//! war on our seat, another that could have done so on the same turn did in 13
//! of 160 cases, and on the turn after in 2 of 313 (43 six-player Deity games).
//! A chair used to join at 35%, and rolled again for each war that opened, so
//! from turn 76 half of all wars came within a turn of another, against 15%.
//! Fitting the logit above to the 129 wars in 8,235 live rival-turns, a rival
//! declares more readily while another is at war with the seat ([`RHAI_ALSO`]).
//! The fit also asks for fewer wars from turn 76 on (-0.92 log-odds), but the
//! chairs open the live number then without it and half of it with it. (Two
//! days of merges later they opened 1.3 where live opens 0.9, and the term is
//! in: see 2026-12-26 below.)
//!
//! **And its odds follow the distance live RHAI keeps (2026-12-26).** The logit
//! at the top is Firaxis' own AI at Immortal: a city within 7 tiles is worth
//! +1.53 and one 8 to 10 tiles away +0.24, odds x3.6 across that line. Live
//! RHAI v5 has no such line. In 47 six-player Deity games (from 12-20; 11,116
//! rival-turns met and at peace, 145 wars opened on our seat) a rival opened
//! 2.43 wars per 100 turns with a city of its own that we had seen within 7
//! tiles of one of ours, 2.54 at 8 to 10 tiles, 1.50 at 11 to 15 and 0.41
//! beyond; fitted with the terms above, 7 tiles and under is +0.70 and 8 to 10
//! is +1.09. So a rule that kept our cities eight tiles from a rival's won
//! simulated games by the old line alone. An RHAI chair now rolls
//! [`rhai_logit`], a chance per turn fitted on those games with what the live
//! log can count: the nearest city of the rival's that our seat has seen
//! ([`RHAI_NEAR`] within [`RHAI_NEAR_TILES`], [`RHAI_UNSEEN`] when it has seen
//! none), the soldiers it sees near its cities ([`RHAI_SOLDIERS`]), another
//! major at war with it ([`RHAI_ALSO`]) and the turn: from raw turn 76 to 150
//! live RHAI opens 1.2 wars per 100 turns in which it could where it opens 2.5
//! before ([`RHAI_MIDDLE`]), and the chairs kept the early rate. The army ratio
//! adds nothing (+0.06, standard error 0.11) and is left out. So is a
//! denouncement (+0.77, standard error 0.18): the chairs do not denounce by the
//! live record, and the wars it stands for are in the other terms.
//!
//! The fit reads only the turns on which a live rival could declare, and the
//! chair rolls only on those: not a declared friend or ally (no war in 1,980
//! live turns) and not inside the peace treaty of its last war on the seat (none
//! in 533). The engine refuses both, and a chair that rolled through its
//! treaties lost 28 of 140 wars it drew to them.
//!
//! One count is not the live one. The chairs keep three soldiers in the seat's
//! sight near its cities for each one a live rival keeps (0.79, 1.46 and 0.98 a
//! chair-turn in turns 1-30, 31-60 and 61-100 on 48 maps, against 0.29, 0.42
//! and 0.43 live), Scouts that never go home among them. Rolled on its own
//! count a chair had 26% of seats at war by turn 30 against 13% live, so its
//! soldiers count three to one ([`RHAI_SOLDIERS_SEEN`]).
//!
//! `--rival-war-pace 560`, the number every profile and saved command line
//! carries, plays the fit as it stands ([`RHAI_FITTED_PCT`]); other numbers
//! scale the odds from there. `python3 tools/rhai_war_fit.py` reads the ledger
//! again, prints these tables and puts the fit beside the constants here.
//!
//! **A duel has its own clock (2026-12-27).** The fit above is of six-player
//! games, whose quiet years, turns 76 to 150, a duel does not have. In 64 live
//! duels against RHAI v5 (4,487 turns met and free to declare, 112 wars) those
//! turns read +0.18, standard error 0.23, where six players read -0.80. And the
//! duels rolled a fifth of that fit, so their wars came from the chair's own
//! AI, which opens most of them by turn 110 and few after: on 48 maps a King
//! chair opened none in turns 110-139, where live v5 opened 30 per 1,000 turns
//! of peace. So with two civilizations the chair rolls [`rhai_duel_logit`],
//! fitted on the 64 duels, and only that roll opens a war on the seat: its AI's
//! own declarations are held ([`hold_own_wars`]). `--rival-war-pace 120`, which
//! every duel command passes, plays the fit as it stands
//! ([`RHAI_DUEL_FITTED_PCT`]).
//!
//! **And it fights the other chairs (2026-12-24).** Live, a rival our seat had
//! met was at war with another major on 21% of its turns in turns 46-59, on 50%
//! in 80-99 and on 69% in 120-150, and 1 of 89 was eliminated by turn 150. The
//! chairs were each other's friends and never fought. Now each pair goes to war
//! and makes peace at the live rate ([`RHAI_PAIR_WAR`], [`RHAI_PAIR_PEACE`]).
//!
//! **And it takes city-states (2026-12-24).** Live, a rival with a city within
//! six tiles of a city-state took it 4.0 times in 1,000 turns from turn 46 on,
//! one 7 to 12 tiles away 0.9 times (65 games), and of the city-states our seat
//! had met by turn 40 rivals held 16% at turn 100 and 33% at 150. The chairs
//! took about 1%. Now they go to war for them ([`RHAI_TAKES_A_CITY_STATE`]);
//! two such wars in three end with the city taken.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::ai::{AdvancedAi, Ai, PlanReport, VictoryTarget};
use crate::game::{Action, DiplomaticDeal, Game, Item};
use crate::reasoning::Journal;

pub mod rival_arms;
pub mod rival_army;
pub mod rival_cities;
pub mod rival_eras;
pub mod rival_moods;
pub mod rival_wonders;

use self::rival_moods::Moods;

/// The fitted logit's terms. See the module documentation.
const BIAS: f64 = -4.96;
pub const NEAR_CITY_TILES: i32 = 7;
const NEAR_CITY: f64 = 1.53;
const MID_CITY_TILES: i32 = 10;
const MID_CITY: f64 = 0.24;
const SOLDIER_TILES: i32 = 4;
const SOLDIER_CAP: usize = 4;
const SOLDIERS: f64 = 1.15;
const DENOUNCED: f64 = 0.24;
const FRIENDS: f64 = -1.41;
const POWER_RATIO: f64 = 0.13;
const LATE: f64 = 0.79;
/// Online turn 160 of 250 was the fitted "late" mark; on this game's own
/// clock that is Standard turn 320.
const LATE_STANDARD_TURN: u32 = 320;
/// The fitted window, in turns.
const WINDOW: f64 = 10.0;
/// The Deity opening's extra log-odds (see the module): about eight times
/// the fitted odds, which lifts the proxy's wars by turn 45 from 3% of games
/// toward the live 21%.
pub const OPENING: f64 = 2.1;
/// The last raw turn of the Deity opening. Live wars by turn 45 are 21% of
/// games and by turn 60 26%; the proxy's own hazard keeps pace from here.
pub const OPENING_RAW_TURN: u32 = 45;
/// How long a Deity chair stays on its war footing after a knob
/// declaration, in raw turns (see the module).
pub const WAR_FOOTING_TURNS: u32 = 30;
/// The last raw turn of every friendship band but the open last one: 1-30,
/// 31-60, 61-90, 91-120, 121-150 and 151 on.
pub const BOND_BANDS: [u32; 5] = [30, 60, 90, 120, 150];
/// Live Deity, per band of [`BOND_BANDS`]: the chance that a rival pair that
/// had never been friends, met, at peace and with no denouncement either way,
/// struck its first friendship on the next turn (3/1024, 35/2930, 41/2567,
/// 63/2676, 34/2775 and 35/2415 rival-turns). See the module.
pub const WARM_HAZARD: [f64; 6] = [0.0029, 0.0119, 0.0160, 0.0235, 0.0123, 0.0145];
/// [`WARM_HAZARD`] for a chair that plays RHAI ([`Pace::live_army`]): 0/349
/// rival-turns through turn 30, then 5/1042, 5/1401, 5/1447, 8/1011 and 0/355.
/// Too few to tell the later bands apart, so they share one rate, 23/5256.
pub const RHAI_WARM_HAZARD: [f64; 6] = [0.0, 0.0044, 0.0044, 0.0044, 0.0044, 0.0044];
/// Live Deity: of 590 friendships that ended, 507 were struck again within
/// two turns. The chance a warm pair stays warm when its friendship lapses.
pub const RENEWAL: f64 = 0.86;
/// [`keyed_roll`] salts: the war roll ("WARPACE"), a pair turning warm and a
/// lapsed friendship's renewal.
const WAR_SALT: u64 = 0x57_4152_5041_4345;
const WARM_SALT: u64 = 0x57_4152_4D50_4149;
const RENEWAL_SALT: u64 = 0x52_454E_4557_414C;
/// An offer of peace taken ("PEACE").
const PEACE_SALT: u64 = 0x50_4541_4345;
const PAIR_WAR_SALT: u64 = 0x50_4149_5257_4152;
const PAIR_PEACE_SALT: u64 = 0x50_4149_5250_4143;
const PREY_SALT: u64 = 0x43_5357_4152;

/// One declaration the knob made: `(turn, rival, target)`.
pub type Declaration = (u32, usize, usize);

/// What one rival chair needs to roll its declarations.
#[derive(Clone, Debug)]
pub struct Pace {
    /// The odds multiplier, in percent; 0 is no declarations.
    pub pct: u32,
    /// `--rival-walls`: the share of this chair's cities, in percent, that
    /// may raise walls; `None` leaves every city free to.
    pub walls_pct: Option<u32>,
    /// The game's seed, for the hash.
    pub seed: u64,
    /// The measured seats this chair may declare on.
    pub targets: Vec<usize>,
    /// The game is at Deity: through [`OPENING_RAW_TURN`] the logit gains
    /// [`OPENING`], a declaration puts the chair on its war footing, and the
    /// chair befriends the measured seats at the live Deity rate. See the
    /// module.
    pub opening: bool,
    /// The chair's own AI declares on the measured seats at about the live
    /// rate after the opening (the `oldguard` chair at Deity): the knob rolls
    /// only through [`OPENING_RAW_TURN`], without the [`OPENING`] lift. See
    /// the module.
    pub own_wars: bool,
    /// `--rival-mod rhai-5-live`: the chair keeps the live army
    /// (`rival_army`) and joins a war just opened on a measured seat at
    /// [`JOINS`]. At Deity and Online speed among four players or more it also
    /// settles at the live pace (`rival_cities`) and reaches each era when a
    /// live rival does (`rival_eras`).
    pub live_army: bool,
    /// `--rival-mod rhai-5-moods`: the chair's wars and friendships follow its
    /// relationship with each measured seat (`rival_moods`), in place of the
    /// hazard, the opening lift, [`JOINS`] and the warm set here.
    pub moods: bool,
    /// `--rival-peace-rate`: the chance in a thousand that the chair takes a
    /// peace offer of a measured seat on its turn, in place of its own AI's
    /// answer. `None` leaves the answer to the AI.
    pub peace_rate: Option<u32>,
}

/// ⭐ `--rival-peace-rate` (2026-12-24): RHAI's `DIPLOMACY_WAR_MIN_TURNS`
/// (`RH_Ops.sql`; the shipped game's is 10), ten turns at Online. Live, none of
/// 96 wars with RHAI ended sooner.
const RHAI_WAR_MIN_TURNS: u32 = 15;

/// The chance a [`Pace::live_army`] chair joins a war that opened on a measured
/// seat since its last turn, unless its own hazard is higher. See the module.
const JOINS: f64 = 0.08;
/// A [`Pace::live_army`] chair's log-odds per turn of opening a war on a seat
/// it has met and may declare on, with no city of its own within
/// [`RHAI_NEAR_TILES`] of the seat's that the seat has seen, no soldier in the
/// seat's sight near its cities, no other war on the seat, before raw turn 76
/// or after 150 (standard error 0.33). Fitted with the terms below on 145 wars
/// in 8,603 live rival-turns (47 six-player Deity games against RHAI v5; a
/// friend's turns and those inside a peace treaty left out); errors are
/// clustered by game. `tools/rhai_war_fit.py` fits them again from the ledger
/// and reads these constants by name. See the module.
const RHAI_BIAS: f64 = -4.93;
/// Tiles between the rival's nearest city the seat has seen and one of the
/// seat's within which the odds are [`RHAI_NEAR`]. Live they are level out to
/// here (5 and under +1.21, 6 to 10 +1.13, 11 to 15 +0.94) and drop beyond.
pub const RHAI_NEAR_TILES: i32 = 15;
/// See [`RHAI_NEAR_TILES`] (standard error 0.31).
const RHAI_NEAR: f64 = 1.13;
/// The seat has seen no city of the rival's (standard error 0.32): 19 of the
/// 70 live wars to turn 75 came from such rivals.
const RHAI_UNSEEN: f64 = 0.37;
/// Four or more of the rival's soldiers in the seat's sight within
/// [`SOLDIER_TILES`] of its cities; fewer count in proportion (standard error
/// 0.29).
const RHAI_SOLDIERS: f64 = 2.06;
/// The chair's soldiers in the seat's sight near its cities for each one a
/// live rival keeps there. See the module.
pub const RHAI_SOLDIERS_SEEN: f64 = 3.0;
/// Another major is at war with the seat (standard error 0.20).
const RHAI_ALSO: f64 = 0.46;
/// From raw turn [`RHAI_MIDDLE_TURNS`]`.0` through `.1` (standard error 0.18).
/// After it the live odds are the early ones again (-0.19, standard error
/// 0.29, on 513 rival-turns).
const RHAI_MIDDLE: f64 = -0.80;
const RHAI_MIDDLE_TURNS: (u32, u32) = (76, 150);
/// The `--rival-war-pace` at which a [`Pace::live_army`] chair plays
/// [`rhai_logit`] as it stands. 560 is what the old shape needed, and what
/// every profile and saved command line passes.
pub const RHAI_FITTED_PCT: f64 = 560.0;

/// [`rhai_duel_logit`] once the seat has seen a city of the rival's. On a duel
/// map every such city that came with a war stood within [`RHAI_NEAR_TILES`].
const RHAI_DUEL_SEEN: f64 = -3.99;
/// [`rhai_duel_logit`] before that.
const RHAI_DUEL_UNSEEN: f64 = -5.63;
/// [`RHAI_SOLDIERS`] in a duel (standard error 0.41).
const RHAI_DUEL_SOLDIERS: f64 = 1.23;
/// [`RHAI_FITTED_PCT`] in a duel: what its commands have passed since 12-22.
pub const RHAI_DUEL_FITTED_PCT: f64 = 120.0;

/// Live, per band of [`BOND_BANDS`]: the chance that two RHAI rivals at peace
/// went to war with each other on the next turn (0/69, 10/742, 52/2870,
/// 92/5177, 110/4532 and 43/1508 pair-turns, 43 six-player Deity games).
pub const RHAI_PAIR_WAR: [f64; 6] = [0.0, 0.0135, 0.0181, 0.0178, 0.0243, 0.0285];
/// Such a war ends on a turn from its tenth on with this chance: live, half of
/// 341 lasted 15 turns or less, a tenth 10 or less and a tenth over 25.
const RHAI_PAIR_PEACE: f64 = 0.10;
const RHAI_PAIR_WAR_MIN_TURNS: u32 = 10;

/// The chance a turn that a chair with a city-state in [`PREY_TILES`] of its
/// cities goes to war to take it, from raw turn [`PREY_FROM`]. See the module.
const RHAI_TAKES_A_CITY_STATE: f64 = 0.03;
const PREY_TILES: i32 = 6;
const PREY_FROM: u32 = 45;

impl Pace {
    /// Whether the knob rolls a declaration on raw `turn`: every turn, but an
    /// [`Pace::own_wars`] chair's only through the opening.
    pub fn rolls_on(&self, turn: u32) -> bool {
        self.pct > 0 && !(self.own_wars && turn > OPENING_RAW_TURN)
    }

    /// Whether the roll carries the Deity opening's [`OPENING`] lift. An RHAI
    /// chair's does not: see the module.
    pub fn lifts_the_opening(&self) -> bool {
        self.opening && !self.own_wars && !self.live_army
    }

    /// The log-odds the chair adds to the hazard: the Deity opening's lift.
    /// An RHAI chair rolls [`rhai_turn_chance`] and adds nothing here.
    fn lift(&self, g: &Game) -> f64 {
        opening_logit(self.lifts_the_opening(), g.turn)
    }

    /// Whether `deal` is a bond or a peace between two chairs.
    fn between_chairs(&self, deal: &DiplomaticDeal) -> bool {
        (binds(deal) || deal.peace)
            && !self.targets.contains(&deal.from)
            && !self.targets.contains(&deal.to)
    }

    /// The chance that a cold pair turns warm on raw `turn`.
    fn warm_hazard(&self, turn: u32) -> f64 {
        let rates = if self.live_army {
            RHAI_WARM_HAZARD
        } else {
            WARM_HAZARD
        };
        rates[bond_band(turn)]
    }

    /// Whether the chair befriends the measured seats at the live Deity rate.
    fn befriends(&self) -> bool {
        self.opening && self.pct > 0 && !self.moods
    }
}

/// A seat's AI, with the knob's roll ahead of its turn when `pace` is set.
#[derive(Clone)]
pub struct PacedSeat {
    pub ai: AdvancedAi,
    pub pace: Option<Pace>,
    pub declared: Vec<Declaration>,
    /// [`Pace::live_army`]: the majors at war with each measured seat at this
    /// chair's last turn, to see a war open.
    foes_before: BTreeMap<usize, BTreeSet<usize>>,
    /// [`Pace::peace_rate`]: the turn this chair first saw each measured seat
    /// at war with it, for as long as the war runs.
    at_war_since: BTreeMap<usize, u32>,
    /// Experiment: the same for the chairs before this one, by (chair, seat).
    earlier_wars: BTreeMap<(usize, usize), u32>,
    /// [`Pace::live_army`]: the other chairs at war with this one and since
    /// when, and those of them this one declared on.
    rival_wars: BTreeMap<usize, u32>,
    rivals_attacked: BTreeSet<usize>,
    /// [`Pace::live_army`]: the chairs this one has offered peace this turn.
    rivals_asked: BTreeSet<usize>,
    /// [`Pace::opening`]: the measured seats whose own declaration this chair
    /// is answering, for as long as that war runs. See
    /// [`PacedSeat::answer_the_seats_wars`].
    answered: BTreeSet<usize>,
    /// [`Pace::live_army`]: the city-state this chair went to war to take.
    prey: Option<usize>,
    /// [`Pace::live_army`]: what this chair is short of the live army for the
    /// soldiers the measured seats killed. See [`rival_army::Losses`].
    pub losses: rival_army::Losses,
    /// Friendships, alliances and pacts the knob turned down or withdrew.
    pub refused: u32,
    /// Wall builds `--rival-walls` turned into a soldier.
    pub vetoed_walls: u32,
    /// The war footing in force: the lane to return to and the last raw turn
    /// of the footing. See the module.
    pub footing: Option<(Option<VictoryTarget>, u32)>,
    /// Deity: the measured seats this chair is warm to (see the module).
    pub warm: BTreeSet<usize>,
    /// Deity: the measured seats this chair was friends with at its last
    /// turn, to see a friendship lapse.
    friends_before: BTreeSet<usize>,
    /// [`Pace::moods`]: what this chair is to each measured seat.
    pub moods: Moods,
    /// Friendships with a measured seat the knob struck or offered.
    pub befriended: u32,
    /// The friendship census, per measured seat and band of [`BOND_BANDS`]:
    /// this chair's turns met and at peace with it, and of those the turns
    /// they were friends.
    pub bond_census: BTreeMap<usize, [[u32; 2]; 6]>,
    /// [`stops_the_leader`]: the turn this chair first saw each measured seat
    /// close to its win.
    near_since: BTreeMap<usize, u32>,
}

impl PacedSeat {
    pub fn new(ai: AdvancedAi, pace: Option<Pace>) -> PacedSeat {
        PacedSeat {
            ai,
            pace,
            declared: Vec::new(),
            foes_before: BTreeMap::new(),
            at_war_since: BTreeMap::new(),
            earlier_wars: BTreeMap::new(),
            rival_wars: BTreeMap::new(),
            rivals_attacked: BTreeSet::new(),
            rivals_asked: BTreeSet::new(),
            answered: BTreeSet::new(),
            prey: None,
            losses: rival_army::Losses::default(),
            near_since: BTreeMap::new(),
            refused: 0,
            vetoed_walls: 0,
            footing: None,
            warm: BTreeSet::new(),
            friends_before: BTreeSet::new(),
            moods: Moods::default(),
            befriended: 0,
            bond_census: BTreeMap::new(),
        }
    }

    /// Offset this chair's rival-war-pace RNG seed for CRN multi-rollout
    /// counterfactual evaluation (`decision_corpus --rollout-repeats R`).
    /// `repeat_index == 0` is an exact no-op so `R = 1` stays bit-identical.
    pub fn reseed_for_rollout(&mut self, repeat_index: usize) {
        if repeat_index == 0 {
            return;
        }
        if let Some(pace) = self.pace.as_mut() {
            pace.seed = rollout_seed_offset(pace.seed, repeat_index);
        }
    }
}

impl PacedSeat {
    /// The bonds on the table at the start of the chair's turn. At Deity the
    /// chair befriends the measured seats at the live rate (see the module):
    /// warmth first, then the census of this turn's bonds. The live Firaxis
    /// AI at Immortal almost never befriends our seat (91% of rivals
    /// Unfriendly by turn 10; 0 of 555 rival-turns allied), while a CIVVIS
    /// chair accepts the seat's friendship and the engine then refuses every
    /// war until it expires. So the chair turns down a friendship, alliance
    /// or defensive pact from a measured seat (its own such offers to one are
    /// withdrawn after its turn); at Deity a warm chair takes the seat's
    /// friendship instead, and offers its own.
    fn settle_bonds(&mut self, g: &mut Game, pid: usize, pace: &Pace) {
        if pace.moods {
            let (struck, refused) = self.moods.begin(g, pid, &pace.targets, pace.seed);
            self.befriended += struck;
            self.refused += refused;
            self.note_bonds(g, pid, pace);
            return;
        }
        let befriends = pace.befriends();
        if befriends {
            self.warm_up(g, pid, pace);
        }
        if pace.pct > 0 {
            self.note_bonds(g, pid, pace);
        }
        let bonds: Vec<(u32, bool)> = g
            .pending_deals
            .iter()
            .filter(|deal| {
                pace.pct > 0 && deal.to == pid && pace.targets.contains(&deal.from) && binds(deal)
            })
            .map(|deal| {
                let take = befriends && friendship_only(deal) && self.warm.contains(&deal.from);
                (deal.id, take)
            })
            .collect();
        for (deal, take) in bonds {
            if take {
                if g.apply(pid, &Action::AcceptDeal { deal }).is_ok() {
                    self.befriended += 1;
                }
            } else if g.apply(pid, &Action::RejectDeal { deal }).is_ok() {
                self.refused += 1;
            }
        }
        if befriends {
            self.offer_friendships(g, pid, pace);
        }
    }

    /// Deity: a war makes a pair cold; a lapsed friendship stays warm with
    /// [`RENEWAL`]; a cold pair with the bond open turns warm with
    /// [`Pace::warm_hazard`]. See the module.
    fn warm_up(&mut self, g: &Game, pid: usize, pace: &Pace) {
        for &target in &pace.targets {
            let friends = g.are_friends(pid, target);
            if g.is_at_war(pid, target) {
                self.warm.remove(&target);
            } else if self.friends_before.contains(&target) && !friends {
                if keyed_roll(pace.seed, g.turn, pid, target, RENEWAL_SALT) >= RENEWAL {
                    self.warm.remove(&target);
                }
            } else if !friends
                && !self.warm.contains(&target)
                && bond_open(g, pid, target)
                && keyed_roll(pace.seed, g.turn, pid, target, WARM_SALT) < pace.warm_hazard(g.turn)
            {
                self.warm.insert(target);
            }
            if friends {
                self.friends_before.insert(target);
            } else {
                self.friends_before.remove(&target);
            }
        }
    }

    /// Deity: a warm chair offers friendship to a measured seat it is not
    /// friends with, unless one is already on the table between them.
    fn offer_friendships(&mut self, g: &mut Game, pid: usize, pace: &Pace) {
        for &target in &pace.targets {
            if !self.warm.contains(&target)
                || g.are_friends(pid, target)
                || !bond_open(g, pid, target)
                || g.pending_deals.iter().any(|deal| {
                    deal.friendship
                        && ((deal.from == pid && deal.to == target)
                            || (deal.from == target && deal.to == pid))
                })
            {
                continue;
            }
            let offer = Action::ProposeDeal {
                player: target,
                give_gold: 0.0,
                give_gpt: 0.0,
                request_gold: 0.0,
                request_gpt: 0.0,
                open_borders: false,
                friendship: true,
                peace: false,
                alliance: None,
            };
            if g.apply(pid, &offer).is_ok() {
                self.befriended += 1;
            }
        }
    }

    /// ⭐ `--rival-peace-rate`: answer the measured seats' peace offers at the
    /// given rate, whatever the terms, once the war is as old as RHAI lets a
    /// war end. A refused offer is taken off the table, so the chair's own AI
    /// never sees it.
    fn answer_peace(&mut self, g: &mut Game, pid: usize, pace: &Pace, rate: u32) {
        let youngest = g.standard_duration(RHAI_WAR_MIN_TURNS);
        for &target in &pace.targets {
            // Experiment: the live fault #12706 repaired. Of the offers a seat
            // makes in one turn only the first, in player order, is heard.
            let mut heard = true;
            for other in 0..pid {
                let fights = other != target
                    && g.players[other].alive
                    && g.players[other].is_major()
                    && g.is_at_war(other, target);
                if fights {
                    let since = *self.earlier_wars.entry((other, target)).or_insert(g.turn);
                    heard &= g.turn.saturating_sub(since) < youngest;
                } else {
                    self.earlier_wars.remove(&(other, target));
                }
            }
            if !g.is_at_war(pid, target) {
                self.at_war_since.remove(&target);
                continue;
            }
            let since = *self.at_war_since.entry(target).or_insert(g.turn);
            let Some(offer) = g
                .pending_deals
                .iter()
                .find(|deal| deal.peace && deal.from == target && deal.to == pid)
                .map(|deal| deal.id)
            else {
                continue;
            };
            let takes = heard
                && g.turn.saturating_sub(since) >= youngest
                && keyed_roll(pace.seed, g.turn, pid, target, PEACE_SALT)
                    < f64::from(rate) / 1000.0;
            if !takes || g.apply(pid, &Action::AcceptDeal { deal: offer }).is_err() {
                g.pending_deals.retain(|deal| deal.id != offer);
            }
        }
    }

    /// The wars between RHAI's chairs, at the live rate (see the module): peace
    /// from [`RHAI_PAIR_WAR_MIN_TURNS`] on, war by [`RHAI_PAIR_WAR`], and no
    /// bond or peace of their own making. The later chair signs what the earlier
    /// one offers on the same turn.
    fn fight_the_rivals(&mut self, g: &mut Game, pid: usize, pace: &Pace) {
        let offers: Vec<(u32, bool)> = g
            .pending_deals
            .iter()
            .filter(|deal| deal.to == pid && pace.between_chairs(deal))
            .map(|deal| (deal.id, deal.peace))
            .collect();
        for (deal, peace) in offers {
            if !peace || g.apply(pid, &Action::AcceptDeal { deal }).is_err() {
                let _ = g.apply(pid, &Action::RejectDeal { deal });
            }
        }
        self.rivals_asked.clear();
        for other in 0..g.players.len() {
            let player = &g.players[other];
            if other == pid
                || !player.alive
                || !player.is_major()
                || pace.targets.contains(&other)
                || g.winner.is_some()
            {
                self.rival_wars.remove(&other);
                self.rivals_attacked.remove(&other);
                continue;
            }
            if g.is_at_war(pid, other) {
                let since = *self.rival_wars.entry(other).or_insert(g.turn);
                if pid < other
                    && g.turn >= since + RHAI_PAIR_WAR_MIN_TURNS
                    && keyed_roll(pace.seed, g.turn, pid, other, PAIR_PEACE_SALT) < RHAI_PAIR_PEACE
                {
                    let _ = g.apply(pid, &Action::offer_peace(other));
                    self.rivals_asked.insert(other);
                }
                continue;
            }
            self.rival_wars.remove(&other);
            self.rivals_attacked.remove(&other);
            // Both sides roll, so each takes half of the pair's rate.
            let chance = RHAI_PAIR_WAR[bond_band(g.turn)] / 2.0;
            if g.has_met(pid, other)
                && keyed_roll(pace.seed, g.turn, pid, other, PAIR_WAR_SALT) < chance
                && g.apply(pid, &Action::DeclareWar { player: other }).is_ok()
                && g.is_at_war(pid, other)
            {
                self.rival_wars.insert(other, g.turn);
                self.rivals_attacked.insert(other);
                self.take_war_footing(g.turn);
            }
        }
    }

    /// Whether the city-state the chair went to war to take still stands and
    /// fights.
    fn hunts(&self, g: &Game, pid: usize) -> bool {
        self.prey
            .is_some_and(|prey| g.players[prey].alive && g.is_at_war(pid, prey))
    }

    /// One city-state at a time: the nearest within [`PREY_TILES`] of a city of
    /// the chair, on a roll of [`RHAI_TAKES_A_CITY_STATE`] a turn. See the
    /// module.
    fn take_a_city_state(&mut self, g: &mut Game, pid: usize, seed: u64) {
        if self.hunts(g, pid) {
            return;
        }
        self.prey = None;
        if g.turn < PREY_FROM || g.winner.is_some() {
            return;
        }
        let near = g
            .cities
            .values()
            .filter(|city| {
                let owner = &g.players[city.owner];
                owner.is_city_state() && owner.alive && !g.is_at_war(pid, city.owner)
            })
            .filter_map(|city| {
                let gap = g
                    .cities
                    .values()
                    .filter(|own| own.owner == pid)
                    .map(|own| g.wdist(own.pos, city.pos))
                    .min()?;
                (gap <= PREY_TILES).then_some((gap, city.owner))
            })
            .min();
        let Some((_, prey)) = near else {
            return;
        };
        if keyed_roll(seed, g.turn, pid, prey, PREY_SALT) < RHAI_TAKES_A_CITY_STATE
            && g.apply(pid, &Action::DeclareWar { player: prey }).is_ok()
        {
            self.prey = Some(prey);
            self.take_war_footing(g.turn);
        }
    }

    /// A war a measured seat opened on this chair puts the chair on the same
    /// footing as one the chair opened. Until 2026-12-26 only the chair's own
    /// declarations did, so a seat that raided a calibrated rival was answered
    /// from the rival's drawn lane, and a rule that opens a war screened better
    /// than it would play. The game's war record says who declared.
    fn answer_the_seats_wars(&mut self, g: &Game, pid: usize, pace: &Pace) {
        self.answered.retain(|&seat| g.is_at_war(pid, seat));
        for &seat in &pace.targets {
            if self.answered.contains(&seat) || !g.is_at_war(pid, seat) {
                continue;
            }
            let opened_by_the_seat = g
                .wars
                .values()
                .any(|war| war.aggressor == seat && war.defender == pid);
            if opened_by_the_seat {
                self.answered.insert(seat);
                self.take_war_footing(g.turn);
            }
        }
    }

    /// Drop the drawn lane for the war just declared. See the module.
    fn take_war_footing(&mut self, turn: u32) {
        if self.footing.is_none() {
            self.footing = Some((self.ai.victory_target(), turn + WAR_FOOTING_TURNS));
            self.ai.adapt();
        }
    }

    /// Whether another major has gone to war with `target` since this chair's
    /// last turn. Reads and renews `foes_before`.
    fn a_war_opened(&mut self, g: &Game, pid: usize, target: usize) -> bool {
        let foes: BTreeSet<usize> = foes_of(g, target).filter(|&foe| foe != pid).collect();
        let before = self.foes_before.insert(target, foes.clone());
        foes.iter()
            .any(|foe| !before.as_ref().is_some_and(|known| known.contains(foe)))
    }

    /// The friendship census: this chair's turn met and at peace with each
    /// measured seat, and whether they are friends.
    fn note_bonds(&mut self, g: &Game, pid: usize, pace: &Pace) {
        let band = bond_band(g.turn);
        for &target in &pace.targets {
            let (Some(us), Some(them)) = (g.players.get(target), g.players.get(pid)) else {
                continue;
            };
            if target == pid
                || !us.alive
                || !them.alive
                || !g.has_met(pid, target)
                || g.is_at_war(pid, target)
            {
                continue;
            }
            let cell = &mut self.bond_census.entry(target).or_insert([[0; 2]; 6])[band];
            cell[0] += 1;
            if g.are_friends(pid, target) {
                cell[1] += 1;
            }
        }
    }
}

impl Ai for PacedSeat {
    fn uses_player_observation(&self) -> bool {
        Ai::uses_player_observation(&self.ai)
    }

    fn take_turn(&mut self, g: &mut Game, pid: usize) {
        if let Some(pace) = self.pace.clone() {
            self.settle_bonds(g, pid, &pace);
            if let Some(rate) = pace.peace_rate {
                self.answer_peace(g, pid, &pace, rate);
            }
            // ⚠ Ahead of the chair's own turn: `AdvancedAi::take_turn` ends
            // the turn itself, so nothing after it can still act as the chair.
            if let Some(walls_pct) = pace.walls_pct {
                self.vetoed_walls += veto_walls(g, pid, pace.seed, walls_pct);
            }
            if pace.live_army {
                // Ahead of the army: it leaves a city alone that trains a unit.
                // Six at Deity and every duel from Prince up have a live curve.
                rival_cities::keep(g, pid);
                if let Some(cap) = rival_cities::city_cap(g, pid) {
                    self.ai.set_rival_city_cap(cap);
                }
                if rival_cities::follows(g) {
                    rival_eras::keep(g, pid, pace.seed, &pace.targets);
                    // Ahead of the army: it trains what the chair can build.
                    rival_arms::keep(g, pid, pace.seed);
                }
                rival_army::keep(g, pid, pace.seed, &mut self.losses, &pace.targets);
                rival_wonders::keep(g, pid, &pace.targets);
            }
            // A measured seat's own declaration is answered on the same
            // footing. See `answer_the_seats_wars`.
            if pace.opening {
                self.answer_the_seats_wars(g, pid, &pace);
            }
            // The war footing ends on its clock or at peace with every seat
            // the knob declared on; the drawn lane returns.
            if let Some((lane, until)) = self.footing {
                let still_at_war = self
                    .declared
                    .iter()
                    .any(|&(_, _, target)| g.is_at_war(pid, target))
                    || self.answered.iter().any(|&seat| g.is_at_war(pid, seat))
                    || self.hunts(g, pid)
                    || self
                        .rivals_attacked
                        .iter()
                        .any(|&rival| g.is_at_war(pid, rival));
                if footing_ends(g.turn, until, still_at_war) {
                    match lane {
                        Some(lane) => self.ai.retarget(lane),
                        None => self.ai.adapt(),
                    }
                    self.footing = None;
                }
            }
            if pace.live_army && pace.pct > 0 {
                self.take_a_city_state(g, pid, pace.seed);
                self.fight_the_rivals(g, pid, &pace);
            }
            let rolls = pace.rolls_on(g.turn);
            for &target in pace.targets.iter().filter(|_| rolls) {
                if g.winner.is_some() {
                    break;
                }
                let joins = pace.live_army && self.a_war_opened(g, pid, target);
                let (chance, join) = if pace.moods {
                    let mood = self.moods.stance(target, g.turn);
                    let chance = rival_moods::turn_chance(g, pid, target, mood, pace.pct);
                    (chance, rival_moods::joins(mood))
                } else if pace.live_army {
                    let also = foes_of(g, target).any(|foe| foe != pid);
                    (rhai_turn_chance(g, pid, target, pace.pct, also), JOINS)
                } else {
                    let lift = pace.lift(g);
                    (turn_chance(g, pid, target, pace.pct, lift), JOINS)
                };
                let Some(chance) = chance else {
                    continue;
                };
                let chance = if joins { chance.max(join) } else { chance };
                let chance = if pace.live_army && close_to_its_win(g, target) {
                    let since = *self.near_since.entry(target).or_insert(g.turn);
                    chance.max(stops_the_leader(g.turn - since))
                } else {
                    chance
                };
                if roll(pace.seed, g.turn, pid, target) < chance
                    && g.apply(pid, &Action::DeclareWar { player: target }).is_ok()
                    && g.is_at_war(pid, target)
                {
                    self.declared.push((g.turn, pid, target));
                    if pace.opening {
                        self.take_war_footing(g.turn);
                    }
                }
            }
            if pace.live_army && pace.pct > 0 && rival_army::is_a_duel(g) {
                hold_own_wars(g, pid, &pace.targets);
            }
        }
        Ai::take_turn(&mut self.ai, g, pid);
        // The chair's turn has ended here (`AdvancedAi::take_turn` sends
        // `EndTurn`); its pending offers to the seat are still on the table.
        if let Some(pace) = &self.pace {
            if pace.moods {
                self.moods.settle(g, pid, &pace.targets, pace.seed);
            }
            let before = g.pending_deals.len();
            let befriends = pace.befriends();
            let warm = &self.warm;
            g.pending_deals.retain(|deal| {
                pace.pct == 0
                    || !(deal.from == pid && pace.targets.contains(&deal.to) && binds(deal))
                    || (befriends && friendship_only(deal) && warm.contains(&deal.to))
            });
            self.refused += (before - g.pending_deals.len()) as u32;
            if pace.live_army && pace.pct > 0 {
                let asked = &self.rivals_asked;
                g.pending_deals.retain(|deal| {
                    !(deal.from == pid && pace.between_chairs(deal))
                        || (deal.peace && asked.contains(&deal.to))
                });
            }
            // The rate is of the seat's own offers: the chair sues for none.
            if pace.peace_rate.is_some() {
                g.pending_deals.retain(|deal| {
                    !(deal.peace && deal.from == pid && pace.targets.contains(&deal.to))
                });
            }
        }
    }

    fn strategy_label(&self) -> Option<&'static str> {
        Ai::strategy_label(&self.ai)
    }

    fn plan_report(&self) -> Option<PlanReport> {
        Ai::plan_report(&self.ai)
    }

    fn review_census(&self) -> Option<crate::strategic::ReviewCensus> {
        Ai::review_census(&self.ai)
    }

    fn attach_journal(&mut self, journal: Journal) {
        Ai::attach_journal(&mut self.ai, journal);
    }
}

/// ⭐ `--rival-walls PCT` (2026-11-04): only PCT percent of a chair's cities,
/// keyed by city, may build walls; the rest build their strongest land
/// soldier instead. The CIVVIS chairs wall far faster than the live Firaxis
/// field: 70% of their cities stood walled at turn 100, 84% at 150 and 86%
/// at 200 (4 games at `--rival-war-pace 200`), against 38%, 53% and 64% of
/// the live field's known cities. The measured seat took no city in 18
/// war-paced games (live 0.69 by turn 250), with sieges reading "walls
/// 100/100 … breakers: 0 gun(s) fit". Returns the builds it turned.
pub fn veto_walls(g: &mut Game, pid: usize, seed: u64, walls_pct: u32) -> u32 {
    let share = walls_pct.min(100) as f64 / 100.0;
    let mut vetoed = 0;
    for cid in g.player_city_ids(pid) {
        let walling = g.cities.get(&cid).is_some_and(|city| {
            matches!(city.queue.first(), Some(Item::Building { building }) if g.rules.is_wall(*building))
        });
        if !walling || city_roll(seed, cid) < share {
            continue;
        }
        let soldier = g
            .rules
            .units
            .iter()
            .filter(|(_, def)| {
                def.strength > 0.0 && !matches!(def.domain.as_deref(), Some("sea" | "air"))
            })
            .map(|(name, def)| (*name, def.strength))
            .filter(|(name, _)| g.can_produce(pid, cid, &Item::Unit { unit: *name }))
            .max_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then_with(|| b.0.as_str().cmp(a.0.as_str()))
            });
        if let Some((unit, _)) = soldier {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: Item::Unit { unit },
                },
            )
            .is_ok()
            {
                // The engine banks the paused wall's progress, and the chair
                // re-picks walls on its own turn and resumes it. Move the
                // banked wall progress into the soldier instead: the city
                // loses no production, and the wall never stands.
                let rules = g.rules.clone();
                let is_wall = |key: &str| {
                    key.strip_prefix("building:")
                        .is_some_and(|name| rules.is_wall(crate::name::Name::new(name)))
                };
                if let Some(city) = g.cities.get_mut(&cid) {
                    let banked: Vec<String> = city
                        .production_progress
                        .keys()
                        .filter(|key| is_wall(key))
                        .cloned()
                        .collect();
                    for key in banked {
                        if let Some(progress) = city.production_progress.remove(&key) {
                            city.production += progress;
                        }
                    }
                }
                vetoed += 1;
            }
        }
    }
    vetoed
}

/// Whether `target` is close enough to a win for the live field to turn on it:
/// three space projects done, or three quarters of the visitors it needs.
fn close_to_its_win(g: &Game, target: usize) -> bool {
    g.turn >= 60
        && (g.players[target].science_projects.len() >= 3
            || g.victory_races(target, i64::MAX).culture >= 75.0)
}

/// This turn's chance that a chair opens a war on a seat it has seen close to
/// its win for `age` turns. Of 58 live rivals at peace with such a seat and no
/// friend of it, 40 were at war with it within three turns (24 such seats in the
/// Hot Seat games of 2026-12-17 to 12-29); of 28 friends and allies one was.
/// A chair here takes no friendship below Deity, so the third of the live
/// rivals that are friends is taken off.
fn stops_the_leader(age: u32) -> f64 {
    match age {
        0 => 0.30,
        1 => 0.17,
        2 => 0.12,
        _ => 0.02,
    }
}

/// A uniform draw in `[0, 1)` per city for `--rival-walls`.
fn city_roll(seed: u64, city: u32) -> f64 {
    roll(seed ^ 0x5741_4C4C_5300, u32::MAX, city as usize, 0)
}

/// A deal that would bind the two players out of war: a friendship or an
/// alliance.
fn binds(deal: &DiplomaticDeal) -> bool {
    deal.friendship || deal.alliance.is_some()
}

/// A friendship with no alliance on it: the bond a warm Deity chair
/// takes.
fn friendship_only(deal: &DiplomaticDeal) -> bool {
    deal.friendship && deal.alliance.is_none()
}

/// The band of [`BOND_BANDS`] raw `turn` falls in.
pub fn bond_band(turn: u32) -> usize {
    BOND_BANDS
        .iter()
        .position(|&end| turn <= end)
        .unwrap_or(BOND_BANDS.len())
}

/// The living majors at war with `target`.
fn foes_of(g: &Game, target: usize) -> impl Iterator<Item = usize> + '_ {
    (0..g.players.len()).filter(move |&foe| {
        let player = &g.players[foe];
        foe != target && player.alive && player.is_major() && g.is_at_war(foe, target)
    })
}

/// Whether a friendship between `rival` and `target` could be struck this
/// turn: both alive, met, at peace and no denouncement in force either way.
fn bond_open(g: &Game, rival: usize, target: usize) -> bool {
    let (Some(us), Some(them)) = (g.players.get(target), g.players.get(rival)) else {
        return false;
    };
    rival != target
        && us.alive
        && them.alive
        && g.has_met(rival, target)
        && !g.is_at_war(rival, target)
        && !them
            .denounced_until
            .get(&target)
            .is_some_and(|until| *until > g.turn)
        && !us
            .denounced_until
            .get(&rival)
            .is_some_and(|until| *until > g.turn)
}

/// This turn's chance that `rival` declares on `target`, or `None` when a
/// declaration is not on the table at all (same seat, dead, unmet, at war).
/// `lift`: log-odds on top of the hazard (see [`Pace::lift`]).
pub fn turn_chance(g: &Game, rival: usize, target: usize, pct: u32, lift: f64) -> Option<f64> {
    if pct == 0 {
        return None;
    }
    let (nearest, soldiers, ratio) = reach(g, rival, target, false)?;
    let (us, them) = (&g.players[target], &g.players[rival]);
    let denounced = them
        .denounced_until
        .get(&target)
        .is_some_and(|until| *until > g.turn)
        || us
            .denounced_until
            .get(&rival)
            .is_some_and(|until| *until > g.turn);
    let logit = hazard_logit(
        nearest,
        soldiers,
        denounced,
        g.are_friends(rival, target),
        ratio,
        g.turn >= g.standard_duration(LATE_STANDARD_TURN),
    ) + lift
        + crate::math::ln(pct as f64 / 100.0);
    Some(per_turn(logit))
}

/// This turn's chance that an RHAI chair ([`Pace::live_army`]) opens a war on
/// `target`, or `None` when no war is on the table (same seat, dead, unmet, at
/// war, friends, or inside the peace treaty of their last war). `also`:
/// another major is at war with `target`. `pct` scales the odds from
/// [`RHAI_FITTED_PCT`]. The chair's soldiers count at [`RHAI_SOLDIERS_SEEN`]
/// to one. See the module.
pub fn rhai_turn_chance(
    g: &Game,
    rival: usize,
    target: usize,
    pct: u32,
    also: bool,
) -> Option<f64> {
    if pct == 0
        || g.are_friends(rival, target)
        || g.are_allied(rival, target)
        || g.peace_treaty_until(rival, target).is_some()
    {
        return None;
    }
    let (_, soldiers, _) = reach(g, rival, target, true)?;
    let soldiers = soldiers as f64 / RHAI_SOLDIERS_SEEN;
    let nearest = nearest_seen_city(g, rival, target);
    let (logit, fitted) = if rival_army::is_a_duel(g) {
        (
            rhai_duel_logit(nearest.is_some(), soldiers),
            RHAI_DUEL_FITTED_PCT,
        )
    } else {
        (rhai_logit(nearest, soldiers, also, g.turn), RHAI_FITTED_PCT)
    };
    let logit = logit + crate::math::ln(f64::from(pct) / fitted);
    Some(1.0 / (1.0 + crate::math::exp(-logit)))
}

/// The fitted log-odds per turn that a live RHAI rival opens a war:
/// `nearest_seen` is [`nearest_seen_city`], `soldiers` those of the rival the
/// seat sees within [`SOLDIER_TILES`] of its cities as a live rival keeps them,
/// `also` another major at war with the seat, `turn` the raw turn. See the
/// module.
pub fn rhai_logit(nearest_seen: Option<i32>, soldiers: f64, also: bool, turn: u32) -> f64 {
    let mut logit = RHAI_BIAS;
    logit += match nearest_seen {
        Some(tiles) if tiles <= RHAI_NEAR_TILES => RHAI_NEAR,
        Some(_) => 0.0,
        None => RHAI_UNSEEN,
    };
    logit += RHAI_SOLDIERS * soldiers.min(SOLDIER_CAP as f64) / SOLDIER_CAP as f64;
    if also {
        logit += RHAI_ALSO;
    }
    if (RHAI_MIDDLE_TURNS.0..=RHAI_MIDDLE_TURNS.1).contains(&turn) {
        logit += RHAI_MIDDLE;
    }
    logit
}

/// [`rhai_logit`] in a game of two civilizations: `seen` says whether the seat
/// has seen a city of the rival's. No turn is quieter than another. See the
/// module.
pub fn rhai_duel_logit(seen: bool, soldiers: f64) -> f64 {
    let base = if seen {
        RHAI_DUEL_SEEN
    } else {
        RHAI_DUEL_UNSEEN
    };
    base + RHAI_DUEL_SOLDIERS * soldiers.min(SOLDIER_CAP as f64) / SOLDIER_CAP as f64
}

/// In a duel the clock alone opens the chair's wars on the measured seats: for
/// this turn the chair `pid`'s own AI may not declare one.
fn hold_own_wars(g: &mut Game, pid: usize, targets: &[usize]) {
    let turn = g.turn;
    let blocks = Arc::make_mut(&mut Arc::make_mut(&mut g.host).host_war_blocks);
    blocks.retain(|&(by, _, on)| by != pid || on == turn);
    blocks.extend(targets.iter().map(|&target| (pid, target, turn)));
}

/// Tiles from the nearest city of `rival`'s that `target` has seen (its tile
/// is on `target`'s explored map, which is when the live log first lists it) to
/// one of `target`'s own; `None` when `target` has seen none or holds no city.
pub fn nearest_seen_city(g: &Game, rival: usize, target: usize) -> Option<i32> {
    let explored = &g.players.get(target)?.explored;
    let ours: Vec<_> = g
        .cities
        .values()
        .filter(|city| city.owner == target)
        .map(|city| city.pos)
        .collect();
    g.cities
        .values()
        .filter(|city| city.owner == rival && explored.contains(&city.pos))
        .flat_map(|city| ours.iter().map(move |&pos| g.wdist(city.pos, pos)))
        .min()
}

/// How `rival` stands to `target` on the map: the distance from its nearest
/// city to one of ours, its land soldiers within [`SOLDIER_TILES`] of our
/// cities, and ln(its power / ours). `None` when it cannot declare at all (same
/// seat, dead, unmet, at war, or no city of ours). With `seen_only` the soldiers
/// are those `target` sees, which is all the live ledger can count.
pub fn reach(
    g: &Game,
    rival: usize,
    target: usize,
    seen_only: bool,
) -> Option<(Option<i32>, usize, f64)> {
    if rival == target {
        return None;
    }
    let (Some(us), Some(them)) = (g.players.get(target), g.players.get(rival)) else {
        return None;
    };
    if !us.alive || !them.alive || !g.has_met(rival, target) || g.is_at_war(rival, target) {
        return None;
    }
    let ours: Vec<_> = g
        .cities
        .values()
        .filter(|city| city.owner == target)
        .map(|city| city.pos)
        .collect();
    if ours.is_empty() {
        return None;
    }
    let nearest = g
        .cities
        .values()
        .filter(|city| city.owner == rival)
        .flat_map(|city| ours.iter().map(move |&pos| (city.pos, pos)))
        .map(|(a, b)| g.wdist(a, b))
        .min();
    let soldiers = g
        .units
        .values()
        .filter(|unit| {
            let def = &g.rules.units[unit.kind];
            unit.owner == rival
                && def.strength > 0.0
                && !matches!(def.domain.as_deref(), Some("sea" | "air"))
                && ours
                    .iter()
                    .any(|&pos| g.wdist(unit.pos, pos) <= SOLDIER_TILES)
                && (!seen_only || g.player_can_see(target, unit.pos))
        })
        .count();
    let ratio =
        crate::math::ln(g.military_power(rival).max(1.0) / g.military_power(target).max(1.0));
    Some((nearest, soldiers, ratio))
}

/// Whether a war footing that runs through raw turn `until` ends on `turn`:
/// on its clock, or once the chair is at peace with every seat it declared
/// on.
pub fn footing_ends(turn: u32, until: u32, still_at_war: bool) -> bool {
    turn > until || !still_at_war
}

/// The Deity opening's extra log-odds on raw `turn`: [`OPENING`] through
/// [`OPENING_RAW_TURN`] at Deity, else nothing. See the module.
pub fn opening_logit(opening: bool, turn: u32) -> f64 {
    if opening && turn <= OPENING_RAW_TURN {
        OPENING
    } else {
        0.0
    }
}

/// The fitted 10-turn logit for one rival and one target.
pub fn hazard_logit(
    nearest_city: Option<i32>,
    soldiers: usize,
    denounced: bool,
    friends: bool,
    ln_power_ratio: f64,
    late: bool,
) -> f64 {
    let mut logit = BIAS;
    match nearest_city {
        Some(d) if d <= NEAR_CITY_TILES => logit += NEAR_CITY,
        Some(d) if d <= MID_CITY_TILES => logit += MID_CITY,
        _ => {}
    }
    logit += SOLDIERS * soldiers.min(SOLDIER_CAP) as f64 / SOLDIER_CAP as f64;
    if denounced {
        logit += DENOUNCED;
    }
    if friends {
        logit += FRIENDS;
    }
    logit += POWER_RATIO * ln_power_ratio;
    if late {
        logit += LATE;
    }
    logit
}

/// The per-turn chance from a 10-turn logit.
pub fn per_turn(logit: f64) -> f64 {
    let window = 1.0 / (1.0 + crate::math::exp(-logit));
    1.0 - crate::math::powf(1.0 - window, 1.0 / WINDOW)
}

/// A uniform draw in `[0, 1)` from the game's seed and this rival-target
/// turn, independent of the game's own RNG (splitmix64).
pub fn roll(seed: u64, turn: u32, rival: usize, target: usize) -> f64 {
    keyed_roll(seed, turn, rival, target, WAR_SALT)
}

/// Deterministic splitmix64 seed offset for CRN-paired multi-rollout
/// counterfactual evaluation (`decision_corpus --rollout-repeats R`).
///
/// `repeat_index == 0` returns `base_seed` unchanged so single-rollout runs
/// (`R = 1`) and `gene_screen` remain bit-for-bit identical.
pub fn rollout_seed_offset(base_seed: u64, repeat_index: usize) -> u64 {
    if repeat_index == 0 {
        return base_seed;
    }
    let mut z = base_seed
        ^ (repeat_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ 0x524F_4C4C_4F55_5431;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// [`roll`] under another `salt`, so the friendship draws never move a war
/// roll.
pub fn keyed_roll(seed: u64, turn: u32, rival: usize, target: usize, salt: u64) -> f64 {
    let mut z = seed
        ^ (turn as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((rival as u64) << 48)
        ^ ((target as u64) << 40)
        ^ salt;
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fitted_baseline_is_a_rare_war() {
        // No city in reach, no soldiers, parity: 0.7% a window.
        let p = per_turn(hazard_logit(None, 0, false, false, 0.0, false));
        assert!((0.0006..0.0008).contains(&p), "{p}");
    }

    #[test]
    fn a_crowded_border_with_soldiers_is_a_likely_war() {
        let calm = per_turn(hazard_logit(Some(12), 0, false, false, 0.0, false));
        let crowded = per_turn(hazard_logit(Some(6), 4, false, false, 0.0, false));
        assert!(crowded > 10.0 * calm, "{crowded} against {calm}");
        // Friendship cuts it by about four.
        let friends = per_turn(hazard_logit(Some(6), 4, false, true, 0.0, false));
        assert!(friends < crowded / 3.0, "{friends} against {crowded}");
    }

    #[test]
    fn the_deity_opening_lifts_only_the_first_turns() {
        let base = hazard_logit(Some(12), 0, false, false, 0.0, false);
        let plain = per_turn(base + opening_logit(false, 30));
        let deity = per_turn(base + opening_logit(true, 30));
        assert!(
            deity > 7.0 * plain && deity < 9.0 * plain,
            "{deity} vs {plain}"
        );
        assert_eq!(opening_logit(true, OPENING_RAW_TURN), OPENING);
        assert_eq!(opening_logit(true, OPENING_RAW_TURN + 1), 0.0);
        assert_eq!(opening_logit(false, 1), 0.0);
        // One met neighbour through the opening at the bare baseline: about
        // one game in five sees its war, against one in thirty without it.
        let over = |p: f64| 1.0 - (1.0 - p).powi(OPENING_RAW_TURN as i32);
        let with = over(per_turn(
            hazard_logit(None, 0, false, false, 0.0, false) + OPENING,
        ));
        let without = over(per_turn(hazard_logit(None, 0, false, false, 0.0, false)));
        assert!((0.15..0.30).contains(&with), "{with}");
        assert!((0.02..0.05).contains(&without), "{without}");
    }

    /// Seven live rivals in ten that are no friend of a seat three projects
    /// into the Space Race were at war with it within three turns.
    #[test]
    fn the_field_turns_on_a_seat_close_to_its_win() {
        let within = |turns| {
            1.0 - (0..turns)
                .map(|age| 1.0 - stops_the_leader(age))
                .product::<f64>()
        };
        assert!((0.45..0.52).contains(&within(3)), "{}", within(3));
        assert!(stops_the_leader(30) < 0.05, "the rest stay out of it");
        let mut g = Game::new_full(4, 60, 38, 5_600_000, 250, 0, false);
        g.turn = 110;
        assert!(!close_to_its_win(&g, 0));
        for project in ["launch_satellite", "moon_landing", "mars_colony"] {
            g.players[0].science_projects.insert(project.into());
        }
        assert!(close_to_its_win(&g, 0) && !close_to_its_win(&g, 1));
        g.turn = 59;
        assert!(!close_to_its_win(&g, 0), "none was seen that early");
    }

    #[test]
    fn the_war_footing_ends_on_its_clock_or_at_peace() {
        let until = 40 + WAR_FOOTING_TURNS;
        assert!(!footing_ends(41, until, true));
        assert!(!footing_ends(until, until, true));
        assert!(footing_ends(until + 1, until, true));
        assert!(footing_ends(41, until, false));
    }

    #[test]
    fn a_footing_drops_the_lane_and_the_lane_returns() {
        // The calls the footing makes on the chair: `adapt` clears the lane
        // so the at-war branch plans Conquest; `retarget` restores it.
        let mut ai = AdvancedAi::new();
        ai.retarget(VictoryTarget::Science);
        let saved = ai.victory_target();
        ai.adapt();
        assert_eq!(ai.victory_target(), None);
        match saved {
            Some(lane) => ai.retarget(lane),
            None => ai.adapt(),
        }
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    }

    #[test]
    fn the_pace_scales_the_odds() {
        let base = hazard_logit(Some(6), 2, false, false, 0.5, false);
        let doubled = per_turn(base + crate::math::ln(2.0));
        let plain = per_turn(base);
        assert!(
            doubled > 1.8 * plain && doubled < 2.0 * plain,
            "{doubled} vs {plain}"
        );
    }

    #[test]
    fn the_city_draw_is_spread() {
        let under = (0..10_000u32)
            .filter(|city| city_roll(44_700_000, *city) < 0.55)
            .count();
        assert!((5_300..5_700).contains(&under), "{under}");
    }

    #[test]
    fn the_roll_is_uniform_and_keyed() {
        let draws: Vec<f64> = (0..20_000).map(|t| roll(44_400_000, t, 1, 0)).collect();
        let mean = draws.iter().sum::<f64>() / draws.len() as f64;
        assert!((0.49..0.51).contains(&mean), "{mean}");
        assert!(draws.iter().all(|d| (0.0..1.0).contains(d)));
        assert_ne!(roll(1, 50, 1, 0), roll(1, 50, 2, 0));
        assert_ne!(roll(1, 50, 1, 0), roll(2, 50, 1, 0));
        assert_eq!(roll(7, 9, 3, 0), roll(7, 9, 3, 0));
    }

    /// Two majors met and at peace: the chair (player 1) paced on the
    /// measured seat (player 0), at Deity or not, on raw `turn`, the chair to
    /// move.
    fn bonded(turn: u32, deity: bool, seed: u64) -> (Game, PacedSeat, Pace) {
        let mut g = Game::new_full(2, 40, 30, 44_800_000, 250, 0, false);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.turn = turn;
        g.current = 1;
        let pace = Pace {
            pct: 100,
            walls_pct: None,
            seed,
            targets: vec![0],
            opening: deity,
            own_wars: false,
            live_army: false,
            moods: false,
            peace_rate: None,
        };
        (
            g,
            PacedSeat::new(AdvancedAi::new(), Some(pace.clone())),
            pace,
        )
    }

    /// A war the measured seat opened puts the chair on its war footing, at
    /// Deity; one the chair opened is left to the roll that declared it, and
    /// a rung below Deity keeps the lane.
    #[test]
    fn a_war_the_seat_opened_is_answered_on_the_war_footing() {
        let (mut g, mut chair, pace) = bonded(40, true, 7);
        chair.answer_the_seats_wars(&g, 1, &pace);
        assert!(chair.footing.is_none(), "no war, no footing");
        g.current = 0;
        g.apply(0, &Action::DeclareWar { player: 1 })
            .expect("the seat may declare");
        g.current = 1;
        chair.answer_the_seats_wars(&g, 1, &pace);
        assert!(chair.answered.contains(&0));
        assert_eq!(
            chair.footing.map(|(_, until)| until),
            Some(40 + WAR_FOOTING_TURNS)
        );

        let (mut g, mut chair, pace) = bonded(40, true, 7);
        g.apply(1, &Action::DeclareWar { player: 0 })
            .expect("the chair may declare");
        chair.answer_the_seats_wars(&g, 1, &pace);
        assert!(
            chair.answered.is_empty(),
            "the chair's own war is not an answer"
        );
        assert!(chair.footing.is_none());
    }

    fn friendship_from(g: &mut Game, from: usize, to: usize) {
        let mover = g.current;
        g.current = from;
        g.apply(
            from,
            &Action::ProposeDeal {
                player: to,
                give_gold: 0.0,
                give_gpt: 0.0,
                request_gold: 0.0,
                request_gpt: 0.0,
                open_borders: false,
                friendship: true,
                peace: false,
                alliance: None,
            },
        )
        .expect("fixture: a friendship offer");
        g.current = mover;
    }

    /// The turns, counted from the start of its war on the seat, on which a
    /// chair at `rate` ends it, the seat offering peace on every turn.
    fn peace_after(rate: u32, seed: u64, turns: u32) -> Option<u32> {
        let (mut g, mut seat, pace) = bonded(40, true, seed);
        g.apply(1, &Action::DeclareWar { player: 0 })
            .expect("fixture: the chair's war");
        for age in 0..=turns {
            g.turn = 40 + age;
            g.pending_deals
                .retain(|deal| !(deal.peace && deal.from == 0));
            g.current = 0;
            let _ = g.apply(
                0,
                &Action::ProposeDeal {
                    player: 1,
                    give_gold: 0.0,
                    give_gpt: 0.0,
                    request_gold: 0.0,
                    request_gpt: 0.0,
                    open_borders: false,
                    friendship: false,
                    peace: true,
                    alliance: None,
                },
            );
            g.current = 1;
            seat.answer_peace(&mut g, 1, &pace, rate);
            assert!(
                g.pending_deals.iter().all(|deal| !deal.peace),
                "an answered offer is off the table"
            );
            if !g.is_at_war(0, 1) {
                return Some(age);
            }
        }
        None
    }

    #[test]
    fn a_chair_takes_peace_at_the_rate_and_not_before_rhais_minimum() {
        let (g, ..) = bonded(40, true, 1);
        let youngest = g.standard_duration(RHAI_WAR_MIN_TURNS);
        assert_eq!(peace_after(1_000, 1, youngest + 5), Some(youngest));
        // One in ten a turn: the war runs a while, and not for ever.
        let ends: Vec<u32> = (0..200)
            .filter_map(|seed| peace_after(100, seed, youngest + 9))
            .collect();
        assert!(ends.iter().all(|&age| age >= youngest), "{ends:?}");
        // 1 - 0.9^10 = 65% of the wars.
        assert!((110..=150).contains(&ends.len()), "{}", ends.len());
    }

    #[test]
    fn a_chair_sees_a_war_open_on_the_seat_once() {
        let mut g = Game::new_full(3, 40, 30, 44_800_000, 250, 0, false);
        g.players[0].met.insert(2);
        g.players[2].met.insert(0);
        let mut seat = PacedSeat::new(AdvancedAi::new(), None);
        assert!(!seat.a_war_opened(&g, 1, 0));
        g.current = 2;
        g.apply(2, &Action::DeclareWar { player: 0 })
            .expect("fixture: another chair's war");
        assert!(!seat.a_war_opened(&g, 2, 0), "its own war is not another's");
        assert!(seat.a_war_opened(&g, 1, 0));
        assert!(!seat.a_war_opened(&g, 1, 0), "seen last turn");
    }

    #[test]
    fn a_warm_deity_chair_takes_the_seats_friendship() {
        let (mut g, mut seat, pace) = bonded(100, true, 7);
        seat.warm.insert(0);
        friendship_from(&mut g, 0, 1);
        seat.settle_bonds(&mut g, 1, &pace);
        assert!(g.are_friends(1, 0));
        assert_eq!((seat.befriended, seat.refused), (1, 0));
        // The friendship blocks any declaration.
        assert!(g.apply(1, &Action::DeclareWar { player: 0 }).is_err());
    }

    #[test]
    fn a_cold_or_sub_deity_chair_turns_the_friendship_down() {
        for deity in [false, true] {
            let (mut g, mut seat, pace) = bonded(10, deity, 7);
            friendship_from(&mut g, 0, 1);
            seat.settle_bonds(&mut g, 1, &pace);
            assert!(seat.warm.is_empty(), "the fixture's pair stays cold");
            assert!(!g.are_friends(1, 0));
            assert_eq!((seat.befriended, seat.refused), (0, 1));
            assert!(g.pending_deals.is_empty());
        }
    }

    #[test]
    fn a_warm_chair_offers_its_friendship_once() {
        let (mut g, mut seat, pace) = bonded(100, true, 7);
        seat.warm.insert(0);
        seat.settle_bonds(&mut g, 1, &pace);
        seat.settle_bonds(&mut g, 1, &pace);
        let offers: Vec<_> = g
            .pending_deals
            .iter()
            .filter(|deal| deal.from == 1 && deal.to == 0 && friendship_only(deal))
            .collect();
        assert_eq!(offers.len(), 1);
        assert_eq!(seat.befriended, 1);
    }

    #[test]
    fn a_war_cools_the_pair_and_a_lapse_mostly_renews() {
        let (mut g, mut seat, pace) = bonded(100, true, 7);
        seat.warm.insert(0);
        g.apply(1, &Action::DeclareWar { player: 0 })
            .expect("fixture: a war");
        seat.warm_up(&g, 1, &pace);
        assert!(seat.warm.is_empty());
        // A friendship that lapsed at peace: the pair stays warm about 86%
        // of the time.
        let (g, _, _) = bonded(100, true, 0);
        let kept = (0..4_000u64)
            .filter(|&seed| {
                let pace = Pace {
                    seed,
                    ..pace.clone()
                };
                let mut seat = PacedSeat::new(AdvancedAi::new(), Some(pace.clone()));
                seat.warm.insert(0);
                seat.friends_before.insert(0);
                seat.warm_up(&g, 1, &pace);
                seat.warm.contains(&0)
            })
            .count();
        assert!((3_300..3_580).contains(&kept), "{kept}");
    }

    #[test]
    fn a_cold_pair_warms_at_the_live_band_rate_and_never_when_denounced() {
        let warmed = |turn: u32, denounced: bool| {
            let (mut g, _, pace) = bonded(turn, true, 0);
            if denounced {
                g.players[0].denounced_until.insert(1, turn + 10);
            }
            (0..20_000u64)
                .filter(|&seed| {
                    let pace = Pace {
                        seed,
                        ..pace.clone()
                    };
                    let mut seat = PacedSeat::new(AdvancedAi::new(), Some(pace.clone()));
                    seat.warm_up(&g, 1, &pace);
                    seat.warm.contains(&0)
                })
                .count()
        };
        // Band 91-120: 2.35%; band 1-30: 0.29%.
        let late = warmed(100, false);
        assert!((400..540).contains(&late), "{late}");
        let early = warmed(10, false);
        assert!((30..90).contains(&early), "{early}");
        assert_eq!(warmed(100, true), 0);
    }

    #[test]
    fn the_census_counts_met_turns_at_peace_and_friends() {
        let (mut g, mut seat, pace) = bonded(100, true, 7);
        seat.settle_bonds(&mut g, 1, &pace);
        seat.warm.insert(0);
        friendship_from(&mut g, 0, 1);
        seat.settle_bonds(&mut g, 1, &pace);
        let band = seat.bond_census[&0][bond_band(100)];
        assert_eq!(band, [2, 0]);
        g.turn = 101;
        seat.settle_bonds(&mut g, 1, &pace);
        assert_eq!(seat.bond_census[&0][bond_band(101)], [3, 1]);
    }

    #[test]
    fn the_bands_and_the_salts() {
        assert_eq!(bond_band(1), 0);
        assert_eq!(bond_band(30), 0);
        assert_eq!(bond_band(31), 1);
        assert_eq!(bond_band(150), 4);
        assert_eq!(bond_band(151), 5);
        assert_eq!(bond_band(400), 5);
        assert_eq!(WARM_HAZARD.len(), BOND_BANDS.len() + 1);
        assert_eq!(RHAI_WARM_HAZARD.len(), WARM_HAZARD.len());
        // The war roll is the one it always was; the friendship draws are
        // their own.
        assert_eq!(roll(7, 9, 3, 0), keyed_roll(7, 9, 3, 0, WAR_SALT));
        assert_ne!(roll(7, 9, 3, 0), keyed_roll(7, 9, 3, 0, WARM_SALT));
        assert_ne!(
            keyed_roll(7, 9, 3, 0, WARM_SALT),
            keyed_roll(7, 9, 3, 0, RENEWAL_SALT)
        );
    }

    #[test]
    fn an_rhai_chair_rolls_all_game_and_without_the_lift() {
        let (_, _, pace) = bonded(30, true, 0);
        let rhai = Pace {
            live_army: true,
            ..pace.clone()
        };
        assert!(pace.lifts_the_opening());
        assert!(!rhai.lifts_the_opening());
        assert!(rhai.rolls_on(1) && rhai.rolls_on(OPENING_RAW_TURN + 1));
    }

    #[test]
    fn an_rhai_chair_weighs_the_other_wars() {
        let alone = rhai_logit(Some(9), 0.0, false, 30);
        let beside = rhai_logit(Some(9), 0.0, true, 30);
        assert!(
            (beside - alone - RHAI_ALSO).abs() < 1e-12,
            "{beside} v {alone}"
        );
        // Who counts as another: any living major at war with the seat but
        // the chair itself.
        let mut g = Game::new_full(3, 40, 30, 44_800_001, 250, 0, false);
        g.players[0].met.insert(2);
        g.players[2].met.insert(0);
        g.current = 2;
        g.apply(2, &Action::DeclareWar { player: 0 })
            .expect("fixture: another chair's war");
        assert!(foes_of(&g, 0).any(|foe| foe != 1), "chair 1 sees it");
        assert!(
            !foes_of(&g, 0).any(|foe| foe != 2),
            "its own is not another's"
        );
        assert_eq!(rhai_turn_chance(&g, 2, 0, 560, false), None, "at war");
    }

    #[test]
    fn an_rhai_chair_has_no_line_at_seven_tiles() {
        // Live RHAI opened as many wars with a city 8 to 15 tiles from ours as
        // with one within 7; the old shape had odds x3.6 across that line.
        let at = |tiles| rhai_logit(Some(tiles), 0.0, false, 40);
        assert_eq!(at(3), at(7));
        assert_eq!(at(7), at(8));
        assert_eq!(at(8), at(RHAI_NEAR_TILES));
        let step = at(RHAI_NEAR_TILES) - at(RHAI_NEAR_TILES + 1);
        assert!((step - RHAI_NEAR).abs() < 1e-12, "{step}");
        // A rival whose cities the seat has never seen sits between the two.
        let unseen = rhai_logit(None, 0.0, false, 40);
        assert!(at(40) < unseen && unseen < at(7));
        let old = |tiles| hazard_logit(Some(tiles), 0, false, false, 0.0, false);
        assert!(old(7) - old(8) > 1.2, "the Firaxis shape keeps its line");
    }

    #[test]
    fn an_rhai_chair_opens_the_live_wars_per_hundred_turns() {
        // The live rates the fit came from, per 100 rival-turns in which the
        // rival could declare: 2.5 to turn 75 and 1.2 from 76 to 150, with a
        // soldier or more in sight near our cities on a quarter of them.
        let chance = |tiles, soldiers: f64, turn| {
            let logit = rhai_logit(tiles, soldiers, false, turn);
            100.0 / (1.0 + crate::math::exp(-logit))
        };
        let far = chance(Some(30), 0.0, 40);
        let near = chance(Some(9), 0.0, 40);
        let massed = chance(Some(9), 4.0, 40);
        assert!((0.5..0.9).contains(&far), "{far}");
        assert!((1.8..2.6).contains(&near), "{near}");
        assert!((12.0..18.0).contains(&massed), "{massed}");
        let middle = chance(Some(9), 0.0, 100);
        assert!(
            (0.40..0.50).contains(&(middle / near)),
            "{middle} against {near}"
        );
        assert_eq!(chance(Some(9), 0.0, 75), near);
        assert_eq!(chance(Some(9), 0.0, 76), middle);
        assert_eq!(chance(Some(9), 0.0, 150), middle);
        assert_eq!(chance(Some(9), 0.0, 151), near);
        // Soldiers count in proportion up to four.
        assert_eq!(chance(Some(9), 9.0, 40), massed);
        assert!(chance(Some(9), 2.0, 40) > near && chance(Some(9), 2.0, 40) < massed);
    }

    #[test]
    fn an_rhai_chair_reads_only_the_cities_our_seat_has_seen() {
        let mut g = Game::new_full(3, 40, 30, 44_800_004, 250, 0, false);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        for pid in [0, 1] {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .expect("fixture: a settler");
            g.current = pid;
            g.apply(pid, &Action::FoundCity { unit: settler })
                .expect("fixture: a city");
        }
        let their_city = g
            .cities
            .values()
            .find(|city| city.owner == 1)
            .map(|city| city.pos)
            .expect("fixture: their city stands");
        let our_city = g
            .cities
            .values()
            .find(|city| city.owner == 0)
            .map(|city| city.pos)
            .expect("fixture: our city stands");
        let (true_nearest, soldiers, _) = reach(&g, 1, 0, true).expect("met and at peace");
        assert_eq!(true_nearest, Some(g.wdist(their_city, our_city)));
        assert!(
            !g.players[0].explored.contains(&their_city),
            "fixture: the two capitals start out of each other's sight"
        );
        assert_eq!(nearest_seen_city(&g, 1, 0), None, "unseen: no distance");
        let unseen = rhai_turn_chance(&g, 1, 0, 560, false).expect("met and at peace");
        let soldiers = soldiers as f64 / RHAI_SOLDIERS_SEEN;
        let logit = rhai_logit(None, soldiers, false, g.turn);
        assert!(
            (unseen - 1.0 / (1.0 + crate::math::exp(-logit))).abs() < 1e-12,
            "{unseen}"
        );
        g.players[0].explored.insert(their_city);
        assert_eq!(nearest_seen_city(&g, 1, 0), true_nearest);
        // Pace 560 is the fit as it stands; half the pace is half the odds.
        let odds = |p: f64| p / (1.0 - p);
        let full = rhai_turn_chance(&g, 1, 0, 560, false).expect("met and at peace");
        let half = rhai_turn_chance(&g, 1, 0, 280, false).expect("met and at peace");
        let logit = rhai_logit(nearest_seen_city(&g, 1, 0), soldiers, false, g.turn);
        assert!(
            (full - 1.0 / (1.0 + crate::math::exp(-logit))).abs() < 1e-12,
            "{full}"
        );
        assert!(
            (odds(half) / odds(full) - 0.5).abs() < 1e-9,
            "{half} against {full}"
        );
        assert_eq!(rhai_turn_chance(&g, 1, 0, 0, false), None);
        // Inside the peace treaty of their last war it cannot declare, live
        // or here, and does not roll.
        g.peace_treaties.insert((0, 1), g.turn + 10);
        assert_eq!(rhai_turn_chance(&g, 1, 0, 560, false), None);
        g.turn += 10;
        assert_eq!(rhai_turn_chance(&g, 1, 0, 560, false), Some(full));
    }

    #[test]
    fn a_duel_chair_opens_wars_on_its_own_clock_alone() {
        let chance = |logit: f64| 1.0 / (1.0 + crate::math::exp(-logit));
        // Live v5 opened 14 to 30 wars per 1,000 turns of peace in a duel.
        assert!((0.0180..0.0184).contains(&chance(rhai_duel_logit(true, 0.0))));
        assert!((0.058..0.062).contains(&chance(rhai_duel_logit(true, 4.0))));
        assert!((0.0035..0.0037).contains(&chance(rhai_duel_logit(false, 0.0))));

        let mut g = Game::new_full(2, 40, 30, 44_800_005, 250, 0, false);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        g.current = 0;
        g.apply(0, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
        let seen = nearest_seen_city(&g, 1, 0).is_some();
        let (_, soldiers, _) = reach(&g, 1, 0, true).expect("met and at peace");
        let fit = chance(rhai_duel_logit(seen, soldiers as f64 / RHAI_SOLDIERS_SEEN));
        for turn in [40, 100, 200] {
            g.turn = turn;
            let rolled = rhai_turn_chance(&g, 1, 0, 120, false).expect("met and at peace");
            assert!(
                (rolled - fit).abs() < 1e-12,
                "turn {turn}: {rolled} v {fit}"
            );
        }

        // The roll comes first; after it the chair's own AI may open none, on
        // this turn only, and the seat may still declare on the chair.
        g.turn = 100;
        let declares = |g: &Game, by: usize, on: usize| {
            let mut board = g.clone();
            board.current = by;
            board.apply(by, &Action::DeclareWar { player: on }).is_ok()
        };
        assert!(declares(&g, 1, 0));
        hold_own_wars(&mut g, 1, &[0]);
        assert!(!declares(&g, 1, 0));
        assert!(declares(&g, 0, 1));
        g.turn += 1;
        assert!(declares(&g, 1, 0));
    }

    #[test]
    fn an_rhai_chair_counts_three_of_its_soldiers_as_one() {
        // The chairs keep three soldiers in our sight near our cities for
        // each one a live rival keeps, so three of theirs are the fit's one.
        let mut g = Game::new_full(3, 40, 30, 44_800_005, 250, 0, false);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        for pid in [0, 1] {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .expect("fixture: a settler");
            g.current = pid;
            g.apply(pid, &Action::FoundCity { unit: settler })
                .expect("fixture: a city");
        }
        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        let beside = g.nbrs(home);
        let theirs: Vec<u32> = g
            .player_unit_ids(1)
            .into_iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].strength > 0.0)
            .collect();
        assert!(
            !theirs.is_empty(),
            "fixture: the chair starts with a soldier"
        );
        let before = rhai_turn_chance(&g, 1, 0, 560, false).expect("met and at peace");
        for (uid, &pos) in theirs.iter().zip(&beside) {
            g.units.get_mut(uid).expect("fixture: its soldier").pos = pos;
        }
        let (_, soldiers, _) = reach(&g, 1, 0, true).expect("met and at peace");
        assert_eq!(
            soldiers,
            theirs.len().min(beside.len()),
            "seen beside our city"
        );
        let after = rhai_turn_chance(&g, 1, 0, 560, false).expect("met and at peace");
        let logit = rhai_logit(
            nearest_seen_city(&g, 1, 0),
            soldiers as f64 / RHAI_SOLDIERS_SEEN,
            false,
            g.turn,
        );
        assert!(
            (after - 1.0 / (1.0 + crate::math::exp(-logit))).abs() < 1e-12,
            "{after}"
        );
        let odds = |p: f64| p / (1.0 - p);
        let step = crate::math::ln(odds(after) / odds(before));
        let want = RHAI_SOLDIERS * soldiers as f64 / RHAI_SOLDIERS_SEEN / SOLDIER_CAP as f64;
        assert!((step - want).abs() < 1e-9, "{step} against {want}");
    }

    #[test]
    fn rhai_chairs_fight_each_other_and_make_peace() {
        let mut g = Game::new_full(3, 40, 30, 44_800_002, 250, 0, false);
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            g.players[a].met.insert(b);
            g.players[b].met.insert(a);
        }
        let (_, mut seat, pace) = bonded(30, true, 3);
        let pace = Pace {
            live_army: true,
            ..pace
        };
        g.turn = 30;
        g.current = 2;
        let friendship = |player| Action::ProposeDeal {
            player,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
        };
        g.apply(2, &friendship(1)).expect("fixture: an offer");
        g.current = 1;
        seat.fight_the_rivals(&mut g, 1, &pace);
        assert!(g.pending_deals.is_empty(), "chairs strike no bond");
        assert!(!g.is_at_war(1, 2), "no war in the first 30 turns");

        let (_, mut other, _) = bonded(30, true, 3);
        let mut war = Vec::new();
        for turn in 31..=250 {
            g.turn = turn;
            seat.fight_the_rivals(&mut g, 1, &pace);
            assert!(!g.is_at_war(1, 0), "the measured seat is not its business");
            if g.peace_offer_waits(1, 2) {
                assert!(g.is_at_war(1, 2), "an offer ends nothing by itself");
                g.current = 2;
                other.fight_the_rivals(&mut g, 2, &pace);
                g.current = 1;
            }
            if g.is_at_war(1, 2) {
                war.push(turn);
                assert!(seat.footing.is_some(), "it attacks where it declares");
            } else if !war.is_empty() {
                break;
            }
        }
        assert!(
            war.len() >= RHAI_PAIR_WAR_MIN_TURNS as usize && war.len() < 100,
            "at war on turns {war:?}"
        );
    }

    #[test]
    fn an_rhai_chair_goes_to_war_for_a_city_state_beside_it() {
        let mut g = Game::new_full(2, 40, 30, 44_800_003, 250, 1, false);
        let prey = (0..g.players.len())
            .find(|&pid| g.players[pid].is_city_state())
            .expect("fixture: a city-state");
        let there = g.cities[&g.player_city_ids(prey)[0]].pos;
        let (_, mut seat, _) = bonded(30, true, 3);
        let declares = |seat: &mut PacedSeat, g: &mut Game, turns: std::ops::Range<u32>| {
            turns.into_iter().any(|turn| {
                g.turn = turn;
                g.current = 1;
                seat.take_a_city_state(g, 1, 3);
                g.is_at_war(1, prey)
            })
        };
        g.players[1].met.insert(prey);
        g.players[prey].met.insert(1);
        assert!(!declares(&mut seat, &mut g, 45..250), "it has no city near");
        let home = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|&pos| g.wdist(pos, there) == PREY_TILES)
            .expect("fixture: a tile six away");
        g.place_city(1, home, None);
        assert!(!declares(&mut seat, &mut g, 1..PREY_FROM), "too early");
        assert!(declares(&mut seat, &mut g, PREY_FROM..250));
        assert_eq!(seat.prey, Some(prey));
        assert!(seat.footing.is_some(), "it attacks where it declares");
        assert!(seat.hunts(&g, 1));
        g.players[prey].alive = false;
        assert!(!seat.hunts(&g, 1), "taken");
    }

    #[test]
    fn an_rhai_chair_warms_to_the_seat_at_its_own_rate() {
        let (g, _, pace) = bonded(100, true, 0);
        // Seeds on which a cold pair turns warm on this one turn.
        let warmed = |live_army: bool, turn: u32| {
            let mut g = g.clone();
            g.turn = turn;
            (0..4_000)
                .filter(|seed| {
                    let pace = Pace {
                        live_army,
                        seed: *seed,
                        ..pace.clone()
                    };
                    let mut seat = PacedSeat::new(AdvancedAi::new(), Some(pace.clone()));
                    seat.warm_up(&g, 1, &pace);
                    !seat.warm.is_empty()
                })
                .count()
        };
        // 0.0235 against 0.0044 a turn; none before turn 31.
        assert!((70..=120).contains(&warmed(false, 100)));
        assert!((8..=30).contains(&warmed(true, 100)));
        assert_eq!(warmed(true, 30), 0);
    }

    #[test]
    fn an_oldguard_chair_rolls_only_the_opening_and_without_the_lift() {
        let (_, _, pace) = bonded(30, true, 0);
        assert!(pace.rolls_on(30) && pace.rolls_on(OPENING_RAW_TURN + 1));
        assert!(pace.lifts_the_opening());
        let own = Pace {
            own_wars: true,
            ..pace.clone()
        };
        assert!(own.rolls_on(1) && own.rolls_on(OPENING_RAW_TURN));
        assert!(!own.rolls_on(OPENING_RAW_TURN + 1));
        assert!(!own.lifts_the_opening(), "the base hazard alone");
        let off = Pace {
            pct: 0,
            ..own.clone()
        };
        assert!(!off.rolls_on(1), "PCT 0 never rolls");
        // What the roll adds in the opening: the lift, or nothing.
        assert_eq!(opening_logit(pace.lifts_the_opening(), 30), OPENING);
        assert_eq!(opening_logit(own.lifts_the_opening(), 30), 0.0);
    }

    #[test]
    fn rollout_seed_offset_preserves_repeat_zero_and_separates_higher_repeats() {
        let base = 95_210_007_u64;
        assert_eq!(rollout_seed_offset(base, 0), base);
        let r1 = rollout_seed_offset(base, 1);
        let r2 = rollout_seed_offset(base, 2);
        assert_ne!(r1, base);
        assert_ne!(r2, base);
        assert_ne!(r1, r2);
        assert_eq!(rollout_seed_offset(base, 1), r1);

        let (_, mut seat0, _) = bonded(30, true, base);
        seat0.reseed_for_rollout(0);
        assert_eq!(seat0.pace.as_ref().unwrap().seed, base);
        seat0.reseed_for_rollout(2);
        assert_eq!(seat0.pace.as_ref().unwrap().seed, r2);
    }
}
