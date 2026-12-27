//! The Objective Board: what the army is *for* this turn, ranked, and the
//! task forces raised against it — in place of proximity force groups and
//! the posture ladder. Opt-in gene `objective-board`, off, byte-identical
//! when off (`rebuild_force_groups` never reaches this module).
//!
//! **What the shipped layer does.** `rebuild_force_groups` clusters every
//! field unit by proximity (a clique of `command_radius` six), anchors each
//! cluster on its medoid, aims it with `domain_objective` — one objective
//! for the whole empire: the threatened city, else the target city, else the
//! nearest enemy — and hands it a posture from a ladder of ratios. The
//! groups are rebuilt every turn and after every strike; a group's id is its
//! lowest unit, so no group exists for longer than a turn, nothing is ever
//! *asked* of the army, and two cities under pressure at once produce one
//! `threatened_city` and one relief — the argmax flips between them and the
//! second city gets nothing. `docs/LIVE_TACTICS.md` §1 records the shape: a
//! relief column that holds at its centroid, forty cities lost on the King
//! rung, a siege fed to a garrison a unit at a time.
//!
//! **What this does instead.** Once a turn the controller writes a board:
//!
//! - **Rows** ([`Objective`]) — `Defend` a city under pressure (danger at or
//!   over [`BASTION_PRESSURE`]), `Relieve` it from beyond six, `Siege` the
//!   plan's target city and the campaign's cities in order, `Destroy` a
//!   hostile force in the field, `ClearCamp` a barbarian camp within nine of
//!   a city before turn 100, `Escort` a civilian outside our borders,
//!   `Deter` the strongest bordering major while our power is under
//!   [`DETER_POWER_RATIO`] of theirs, and `Recon` an unexplored sector no
//!   scout holds. Every row carries a **value in hammers** — a unit is its
//!   production cost at its hit points, a city the replacement production of
//!   its districts and buildings (the lane's own district at
//!   [`LANE_PREMIUM`]) plus [`POP_VALUE`] a citizen, a settler its cost plus
//!   [`SETTLER_PREMIUM`], a camp [`CAMP_VALUE`] plus its guard — a
//!   **requirement** ([`ForceNeed`]: strength, melee, ranged, siege, bodies)
//!   and, where the board can name one, a **deadline** in turns: for a
//!   Defend, the turns until the city falls at the damage it has been taking
//!   (never under two); for an Escort, the turns until a known raider is in
//!   reach of the civilian.
//! - **Rank.** Rows sort by value over deadline (a row with no deadline is
//!   read at [`NO_DEADLINE_HORIZON`] turns), with two hard rules: a Defend
//!   whose deadline is inside the relief time of the nearest force outranks
//!   every offensive row, and no row ranks above one it depends on (Relieve
//!   after its Defend; the campaign's second city after its first).
//! - **Task forces** ([`TaskForce`]) — kept on the controller across turns,
//!   with an id that does not change when a member dies. Allocation walks
//!   the rows in rank order and takes the best contribution per travel turn
//!   until the row is met: a unit's contribution is its strength toward the
//!   unmet need (and a body toward an unmet melee, ranged, siege or body
//!   count) times an arrival factor — one inside the deadline,
//!   [`LATE_FACTOR`] to the power of the turns late after it. A served row
//!   is never stripped below its need by a lower one; a unit already in a
//!   force stays unless the gain is at least [`HYSTERESIS_GAIN`] or its row
//!   is done; an urgent Defend may pull from lower rows. Whatever is left forms the
//!   **Reserve** at the Deter row's tile, else the frontier city nearest the
//!   strongest met rival, else the capital. Sea units form their own forces
//!   for a coastal Siege, an embarked Escort and a naval Destroy; air units
//!   stay out, as the shipped layer keeps them out.
//! - **Integration.** With the gene on, `rebuild_force_groups` builds
//!   `force_groups` *from* the task forces — one `ForceGroup` per force,
//!   `objective` the row's tile, `anchor` where a standing force stands (the
//!   city for a Defend, the staging side for a mustering Siege, the civilian
//!   for an Escort, the Deter tile for the Reserve), `posture` from the
//!   row's doctrine: Defend/Relieve hold the city and engage on contact;
//!   Siege follows the siege train's stage when that gene is on (Muster
//!   while staging, Advance to invest, Engage to reduce and take), else
//!   musters, advances and engages on contact; Destroy engages when the
//!   exchange is at least [`DESTROY_ENGAGE_EXCHANGE`] and holds defensive
//!   ground otherwise; ClearCamp and Recon advance; Escort and Deter hold. So
//!   `battle_planner.rs`, `siege_train.rs` and the per-unit ladder keep
//!   working unchanged on `force_groups`. No `victory_planning` gate: the
//!   board runs for every major seat.
//! - **The record.** One "Military/Strategy" line a turn lists the top rows
//!   and the census counts rows, forces, reassignments and rows left short;
//!   [`AdvancedAi::requisitions`] publishes the shortfall per kind, which
//!   `war_policy.rs` reads for the declaration and the peace term.
//!
//! Priced on the arena first (`docs/DOCTRINE_ARENA.md`, "The gate for a
//! tactical gene"); the whole-game screen is the no-harm check. See
//! `docs/LIVE_TACTICS.md` §24.

#[allow(unused_imports)]
use crate::ai::knobs::KClamp as _;
use crate::shared_sort::SharedSort;
use std::collections::{BTreeMap, BTreeSet};

use super::city_campaign::NeighbourAppraisal;
use super::{
    AdvancedAi, BasicAi, ForceDomain, ForceGroup, ForcePosture, GrandStrategy, StrategicPlan,
    UnitDoctrine, VictoryTarget, BASTION_PRESSURE, BORDER_PARITY_CONTACT_RADIUS, CITY_MAX_HP,
    THREAT_RELIEF_RADIUS,
};
use crate::game::{effective_strength, City, Game, Unit};
use crate::think;
use crate::world::TileBits;
use crate::Pos;

/// Which units serve which row.
mod allocation;

/// `duel-capital-keeps-the-guard`: see the module.
mod duel_capital_keeps_the_guard;
mod native_breached_capital_clock;
mod native_capital_siege_pair;
mod native_duel_robot_pressure;
/// `force_groups` from the task forces.
mod projection;
/// Where a force gathers.
mod rally;
mod recovery_capital_contact;
/// The rows and their order.
mod rows;

pub(super) use rows::breaker_guns_wanted;

/// A Defend row's requirement is the hostile strength within
/// [`THREAT_RELIEF_RADIUS`] times this, less the city's own strength.
#[allow(non_snake_case)]
#[inline(always)]
pub fn DEFEND_MARGIN() -> f64 { crate::ai::knobs::f(425, 1.2) }
/// `siege-needs-a-breaker`: the most siege guns a walled Siege row asks for.
#[allow(non_snake_case)]
#[inline(always)]
pub fn BREAKER_GUNS_MAX() -> usize { crate::ai::knobs::z(161, 3) }
/// A Siege row's requirement is the campaign bill times this.
#[allow(non_snake_case)]
#[inline(always)]
pub fn SIEGE_MARGIN() -> f64 { crate::ai::knobs::f(1604, 1.25) }

/// A camp's requirement is its guard's strength times this.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMP_MARGIN() -> f64 { crate::ai::knobs::f(218, 1.5) }
/// A Destroy row's requirement is the hostile force's strength times this.
#[allow(non_snake_case)]
#[inline(always)]
pub fn DESTROY_MARGIN() -> f64 { crate::ai::knobs::f(440, 1.5) }
/// A camp is a row while it stands within this of one of our cities…
pub const CAMP_RADIUS: i32 = crate::ai::HOME_CAMP_RADIUS;
/// …before this turn (game-speed scaled).
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMP_TURN_LIMIT() -> u32 { crate::ai::knobs::u(229, 100) }
/// A camp this close to one of our cities is that city's raider nest: its row
/// asks for at least [`CAMP_NEAR_BODIES`] bodies, and an unseen guard is
/// priced as [`CAMP_UNSEEN_GUARD_STRENGTH`]. Live King
/// civvis-20261003T063926Z: the camp six tiles from Bogotá stood on the board
/// from turn 9 to turn 65 at "need 0" -- its guard unseen -- and drew single
/// units that stalled and were pulled back to Defend Bogotá, while the capital
/// spent its opening on Slingers, Warriors and Walls: three cities at turn 77.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMP_NEAR_RADIUS() -> i32 { crate::ai::knobs::i(220, 8) }
/// Bodies a near camp's row asks for.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMP_NEAR_BODIES() -> usize { crate::ai::knobs::z(219, 2) }
/// A near camp whose guard we cannot see is priced as an Ancient Spearman.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMP_UNSEEN_GUARD_STRENGTH() -> f64 { crate::ai::knobs::f(230, 25.0) }
/// The lane's own district counts this much more in a city's value.
#[allow(non_snake_case)]
#[inline(always)]
pub fn LANE_PREMIUM() -> f64 { crate::ai::knobs::f(893, 1.5) }
/// Hammers a citizen is worth.
#[allow(non_snake_case)]
#[inline(always)]
pub fn POP_VALUE() -> f64 { crate::ai::knobs::f(1219, 20.0) }
/// Hammers over its cost a settler is worth: the city it would have been.
#[allow(non_snake_case)]
#[inline(always)]
pub fn SETTLER_PREMIUM() -> f64 { crate::ai::knobs::f(1558, 200.0) }
/// Hammers a camp is worth over its guard: the raids it stops producing.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMP_VALUE() -> f64 { crate::ai::knobs::f(231, 120.0) }
/// A Deter row is worth this share of the contact city.
#[allow(non_snake_case)]
#[inline(always)]
pub fn DETER_SHARE() -> f64 { crate::ai::knobs::f(448, 0.3) }
/// Deter the strongest bordering major while our power is under this share
/// of theirs — `BORDER_PARITY_RATIO`.
#[allow(non_snake_case)]
#[inline(always)]
pub fn DETER_POWER_RATIO() -> f64 { crate::ai::knobs::f(447, 0.8) }
/// The arrival factor per turn late.
#[allow(non_snake_case)]
#[inline(always)]
pub fn LATE_FACTOR() -> f64 { crate::ai::knobs::f(908, 0.7) }
/// A unit leaves its force for another row only for this much more
/// contribution per travel turn. A fifth of the army still changes row at every
/// assessment; read "The army is short, not restless" in
/// `docs/LIVE_TACTICS.md` §24 before raising it.
#[allow(non_snake_case)]
#[inline(always)]
pub fn HYSTERESIS_GAIN() -> f64 { crate::ai::knobs::f(857, 1.25) }
/// A row with no deadline is ranked as if it fell due in this many turns.
#[allow(non_snake_case)]
#[inline(always)]
pub fn NO_DEADLINE_HORIZON() -> f64 { crate::ai::knobs::f(1113, 10.0) }
/// A Destroy force engages at this exchange and holds ground below it.
#[allow(non_snake_case)]
#[inline(always)]
pub fn DESTROY_ENGAGE_EXCHANGE() -> f64 { crate::ai::knobs::f(439, 1.5) }
/// A Defend deadline is never under this.
#[allow(non_snake_case)]
#[inline(always)]
pub fn DEFEND_DEADLINE_FLOOR() -> u32 { crate::ai::knobs::u(424, 2) }
/// `capital-defense-holds`: a hostile military unit this close to a
/// damaged city of ours keeps the city's Defend row on the board whatever
/// the pressure ratio reads, and puts a capital we hold under attack. Live
/// King civvis-20261005T013110Z (game 91): four defenders reached Bogota at
/// turns 38-39, raised the ratio's friendly strength, and the Defend row
/// lapsed at turn 40 with the capital at 20 of 200 and German units beside
/// it; its bodies joined Siege Munich and Bogota fell at turn 42.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAPITAL_DEFENSE_CONTACT() -> i32 { crate::ai::knobs::i(239, 2) }
/// Hostile units this close to each other are one force.
#[allow(non_snake_case)]
#[inline(always)]
pub fn FORCE_LINK() -> i32 { crate::ai::knobs::i(711, 3) }
/// A Destroy force that has lost its exact row keeps its identity for a row
/// within this of where it was aimed.
#[allow(non_snake_case)]
#[inline(always)]
fn DESTROY_REKEY_RADIUS() -> i32 { crate::ai::knobs::i(441, 4) }
/// Recon sectors are this many offset columns and rows square…
#[allow(non_snake_case)]
#[inline(always)]
pub fn SECTOR() -> i32 { crate::ai::knobs::i(1530, 8) }
/// …count as unexplored under this share of explored tiles…
#[allow(non_snake_case)]
#[inline(always)]
pub fn SECTOR_EXPLORED_SHARE() -> f64 { crate::ai::knobs::f(1531, 0.5) }
/// …and are rows only within this of one of our cities.
#[allow(non_snake_case)]
#[inline(always)]
pub fn RECON_REACH() -> i32 { crate::ai::knobs::i(1344, 24) }
/// A Domination war's surplus joins the top Siege row, less this many bodies
/// that keep the Reserve nearest its tile.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMPAIGN_SURPLUS_HOME_KEEP() -> usize { crate::ai::knobs::z(198, 2) }
/// A unit under this strength is not a body for the campaign surplus — the
/// same bar that keeps a scout out of a fight.
#[allow(non_snake_case)]
#[inline(always)]
pub fn CAMPAIGN_SURPLUS_MIN_STRENGTH() -> f64 { crate::ai::knobs::f(199, 15.0) }
/// `siege-force-keeps-its-members`: a Siege force's member may still be
/// taken by a Destroy, Escort or ClearCamp row whose target is this close.
/// A blow it can land on its way costs the siege a turn; a detour across
/// the front costs it the muster. Live King civvis-20261004T025448Z (game
/// 45): from turn 88 to 106 Destroy rows against Nubian warrior monks and
/// crossbowmen took four or five units a turn from the Napata force, which
/// shrank from seven to three, and none of seven to ten bodies came within
/// five tiles of Napata at 5 to 10 times Nubia's power. A member's worth to
/// its own row is discounted by its march to the objective, so a force still
/// staging ten tiles out loses every comparison against a skirmish at hand.
#[allow(non_snake_case)]
#[inline(always)]
pub fn SIEGE_MEMBER_STRIKE_REACH() -> i32 { crate::ai::knobs::i(1605, 2) }
/// A scout within this of a sector's centre holds it.
#[allow(non_snake_case)]
#[inline(always)]
fn RECON_HOLD_RADIUS() -> i32 { crate::ai::knobs::i(1343, 6) }
/// At most this many Recon rows a turn.
#[allow(non_snake_case)]
#[inline(always)]
fn RECON_ROWS_MAX() -> usize { crate::ai::knobs::z(1345, 6) }
/// A body with no army to average has a Warrior's strength.
const DEFAULT_BODY_STRENGTH: f64 = 20.0;
/// Rows the journal line names.
#[allow(non_snake_case)]
#[inline(always)]
fn JOURNAL_ROWS() -> usize { crate::ai::knobs::z(878, 5) }

/// What a row asks the army to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectiveKind {
    Defend,
    Relieve,
    Siege,
    Destroy,
    ClearCamp,
    Escort,
    Deter,
    Recon,
}

impl ObjectiveKind {
    pub const ALL: [ObjectiveKind; 8] = [
        ObjectiveKind::Defend,
        ObjectiveKind::Relieve,
        ObjectiveKind::Siege,
        ObjectiveKind::Destroy,
        ObjectiveKind::ClearCamp,
        ObjectiveKind::Escort,
        ObjectiveKind::Deter,
        ObjectiveKind::Recon,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ObjectiveKind::Defend => "Defend",
            ObjectiveKind::Relieve => "Relieve",
            ObjectiveKind::Siege => "Siege",
            ObjectiveKind::Destroy => "Destroy",
            ObjectiveKind::ClearCamp => "ClearCamp",
            ObjectiveKind::Escort => "Escort",
            ObjectiveKind::Deter => "Deter",
            ObjectiveKind::Recon => "Recon",
        }
    }

    /// Rows that take the fight to the enemy — the ones an urgent Defend
    /// outranks.
    fn offensive(self) -> bool {
        matches!(
            self,
            ObjectiveKind::Siege | ObjectiveKind::Destroy | ObjectiveKind::ClearCamp
        )
    }
}

/// What a row is about — stable across turns, so a task force keeps its
/// row while the row stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectiveKey {
    /// A city of ours, by id.
    Defend(u32),
    Relieve(u32),
    /// An enemy city, by id.
    Siege(u32),
    /// An arena flag, by tile.
    Flag(Pos),
    /// A hostile force, by its lowest unit id.
    Destroy(u32),
    /// A camp, by tile.
    Camp(Pos),
    /// A civilian, by id.
    Escort(u32),
    /// The contact city, by id.
    Deter(u32),
    /// A sector, by index.
    Recon(u32),
    /// `find-the-capital`: the hunt for a rival's unseen original capital,
    /// by the rival's seat.
    FindCapital(usize),
    /// A known fogged native capital, by rival seat and the exact land
    /// spotter chosen for the reachable lookout.
    SpotCapital(usize, u32),
    /// The leftovers.
    Reserve,
}

/// What a row asks of the force that serves it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForceNeed {
    /// Defending strength at hit points, summed over the force.
    pub strength: f64,
    /// Melee-capable units without a ranged attack.
    pub melee: usize,
    /// Ranged units that are not siege.
    pub ranged: usize,
    /// Siege units.
    pub siege: usize,
    /// Any field unit.
    pub bodies: usize,
}

impl ForceNeed {
    fn combine(&mut self, other: &ForceNeed) {
        self.strength += other.strength;
        self.melee += other.melee;
        self.ranged += other.ranged;
        self.siege += other.siege;
        self.bodies += other.bodies;
    }

    fn is_zero(&self) -> bool {
        self.strength <= 1e-9
            && self.melee == 0
            && self.ranged == 0
            && self.siege == 0
            && self.bodies == 0
    }

    /// What `have` leaves unmet.
    fn unmet(&self, have: &ForceNeed) -> ForceNeed {
        ForceNeed {
            strength: (self.strength - have.strength).max(0.0),
            melee: self.melee.saturating_sub(have.melee),
            ranged: self.ranged.saturating_sub(have.ranged),
            siege: self.siege.saturating_sub(have.siege),
            bodies: self.bodies.saturating_sub(have.bodies),
        }
    }

    fn add(&mut self, unit: &UnitFacts) {
        self.strength += unit.strength;
        self.melee += usize::from(unit.melee);
        self.ranged += usize::from(unit.ranged);
        self.siege += usize::from(unit.siege);
        self.bodies += 1;
    }

    fn remove(&mut self, unit: &UnitFacts) {
        self.strength = (self.strength - unit.strength).max(0.0);
        self.melee = self.melee.saturating_sub(usize::from(unit.melee));
        self.ranged = self.ranged.saturating_sub(usize::from(unit.ranged));
        self.siege = self.siege.saturating_sub(usize::from(unit.siege));
        self.bodies = self.bodies.saturating_sub(1);
    }
}

/// Where a row stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// Nothing has been decided about it beyond the board.
    Open,
    /// The siege train's stage, when that gene runs the siege.
    Staging,
    Investing,
    Reducing,
    Taking,
    Held,
}

impl RowState {
    pub fn as_str(self) -> &'static str {
        match self {
            RowState::Open => "open",
            RowState::Staging => "staging",
            RowState::Investing => "investing",
            RowState::Reducing => "reducing",
            RowState::Taking => "taking",
            RowState::Held => "held",
        }
    }
}

/// One row of the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    pub kind: ObjectiveKind,
    pub key: ObjectiveKey,
    pub at: Pos,
    /// Hammers.
    pub value: f64,
    pub requirement: ForceNeed,
    /// Turns, when the board can name one.
    pub deadline: Option<u32>,
    pub state: RowState,
    /// A row this one never ranks above.
    pub depends_on: Option<ObjectiveKey>,
    /// Land units may serve it.
    pub land: bool,
    /// Sea units may serve it, in a force of their own.
    pub sea: bool,
    /// What it is about, for the journal.
    pub label: String,
    /// A Defend whose deadline is inside the relief time of the nearest
    /// force: outranks every offensive row and may pull from lower rows.
    pub urgent: bool,
}

impl Objective {
    /// A row land units may serve, which asks for nothing yet.
    pub(super) fn new(
        kind: ObjectiveKind,
        key: ObjectiveKey,
        at: Pos,
        value: f64,
        label: String,
    ) -> Self {
        Objective {
            kind,
            key,
            at,
            value,
            requirement: ForceNeed::default(),
            deadline: None,
            state: RowState::Open,
            depends_on: None,
            land: true,
            sea: false,
            label,
            urgent: false,
        }
    }

    /// Whether units of this domain may serve the row.
    fn open_to(&self, domain: ForceDomain) -> bool {
        match domain {
            ForceDomain::Land => self.land,
            ForceDomain::Sea => self.sea,
        }
    }

    /// A Deter row is the Reserve's anchor only.
    fn wants_a_force(&self) -> bool {
        self.kind != ObjectiveKind::Deter && !self.requirement.is_zero()
    }

    fn score(&self) -> f64 {
        let horizon = self
            .deadline
            .map_or(NO_DEADLINE_HORIZON(), |deadline| f64::from(deadline.max(1)));
        self.value / horizon
    }
}

/// A force raised against a row, kept across turns.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskForce {
    /// Stable across turns and the death of any member.
    pub id: u32,
    pub objective_key: ObjectiveKey,
    pub domain: ForceDomain,
    pub units: Vec<u32>,
    /// Where a new member joins and where a standing force stands.
    pub rally: Pos,
    /// The posture the force played last, for the record.
    pub doctrine_state: ForcePosture,
    /// Where the row was when the force was last aimed.
    pub aimed_at: Pos,
    /// The turn the force was raised.
    pub formed: u32,
}

/// The shortfall of one row: what production would have to supply.
#[derive(Clone, Debug, PartialEq)]
pub struct Requisition {
    pub kind: ObjectiveKind,
    /// Units short.
    pub count: usize,
    /// The turn they are needed by, when the row has a deadline.
    pub by_turn: Option<u32>,
    /// Our city nearest the row.
    pub city: Option<u32>,
    /// What the row still lacks, by kind and strength.
    pub unmet: ForceNeed,
    /// What the forces serving the row already hold.
    pub have: ForceNeed,
    /// Only sea units may serve the row.
    pub sea_only: bool,
    /// The row's label, for the journal.
    pub label: String,
}

/// The board and its forces, kept on the controller.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectiveBoard {
    pub rows: Vec<Objective>,
    pub forces: Vec<TaskForce>,
    next_force_id: u32,
    /// `(turn, seat)` of the last assessment; once a turn.
    assessed: Option<(u32, usize)>,
    /// The last defense-clock sample for each city.
    city_health: BTreeMap<u32, CityHealthReading>,
    /// Hit points a city has been losing a turn.
    damage_rate: BTreeMap<u32, f64>,
    requisitions: Vec<Requisition>,
}

impl ObjectiveBoard {
    fn row(&self, key: ObjectiveKey) -> Option<&Objective> {
        self.rows.iter().find(|row| row.key == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CityHealthReading {
    turn: u32,
    center: i32,
    walls: i32,
    native_wall_capacity: Option<i32>,
}

impl CityHealthReading {
    fn combined(self) -> i32 {
        self.center + self.walls
    }

    fn damage_since(self, prior: Self) -> f64 {
        if self.turn <= prior.turn {
            return 0.0;
        }
        let mut lost = (prior.combined() - self.combined()).max(0);
        // Native T9 Immortal Chalkidiki went from 199 HP/0 walls to 132
        // HP/100 walls at t64. The old clock saw no net loss and kept its
        // one-HP rate, so a city about to fall read as 232 turns from it.
        // A reported new wall tier contributes endurance, not healing to
        // the center. Ordinary healing/recovery retains the old accounting.
        if self.walls > prior.walls
            && self
                .native_wall_capacity
                .zip(prior.native_wall_capacity)
                .is_some_and(|(now, before)| now > before)
        {
            lost = lost.max(prior.center - self.center);
        }
        f64::from(lost) / f64::from(self.turn - prior.turn)
    }
}

/// The facts about one of our field units the allocation reads.
#[derive(Clone, Copy, Debug)]
struct UnitFacts {
    pos: Pos,
    domain: ForceDomain,
    strength: f64,
    moves: f64,
    melee: bool,
    ranged: bool,
    siege: bool,
    recon: bool,
    /// A fast land body (`UnitDoctrine::Mobile`): it may hunt an unseen
    /// capital under `find-the-capital`.
    mobile: bool,
}

impl UnitFacts {
    fn of(g: &Game, uid: u32) -> Self {
        let unit = &g.units[&uid];
        let spec = &g.rules.units[unit.kind];
        let military = spec.class == "military";
        let ranged_attack = military && spec.has_ranged_attack();
        UnitFacts {
            pos: unit.pos,
            domain: AdvancedAi::force_domain(g, uid),
            strength: if military {
                defending_strength(g, uid)
            } else {
                0.0
            },
            moves: g.unit_max_moves(uid).max(1.0),
            melee: military && spec.is_melee_capable() && !ranged_attack,
            ranged: ranged_attack && !spec.siege,
            siege: ranged_attack && spec.siege,
            recon: BasicAi::unit_doctrine(g, uid) == UnitDoctrine::Recon,
            mobile: BasicAi::unit_doctrine(g, uid) == UnitDoctrine::Mobile,
        }
    }

    /// Turns to stand within `stop` of `to`, by hex distance.
    fn travel_turns(&self, g: &Game, to: Pos, stop: i32) -> u32 {
        let distance = (g.wdist(self.pos, to) - stop).max(0);
        if distance == 0 {
            0
        } else {
            (f64::from(distance) / self.moves).ceil() as u32
        }
    }

    /// Strength toward an unmet need, a body toward an unmet count.
    fn contribution(&self, unmet: &ForceNeed) -> f64 {
        let body = self.strength.max(10.0);
        let mut total = self.strength.min(unmet.strength);
        if unmet.melee > 0 && self.melee {
            total += body;
        }
        if unmet.ranged > 0 && self.ranged {
            total += body;
        }
        if unmet.siege > 0 && self.siege {
            total += body;
        }
        if unmet.bodies > 0 {
            total += body;
        }
        total
    }
}
/// A unit's defending strength at its hit points.
fn defending_strength(g: &Game, uid: u32) -> f64 {
    let unit = &g.units[&uid];
    effective_strength(g.unit_strength(unit, true), unit.hp)
}

/// A unit's production cost at its hit points, in hammers.
fn unit_value(g: &Game, uid: u32) -> f64 {
    let unit = &g.units[&uid];
    g.rules.units[unit.kind].cost * f64::from(unit.hp.kclamp(0, 100)) / 100.0
}

/// The district the lane is built on, whose replacement counts at
/// [`LANE_PREMIUM`].
fn lane_district(strategy: GrandStrategy) -> Option<&'static str> {
    match strategy {
        GrandStrategy::Science => Some("campus"),
        GrandStrategy::Culture => Some("theater_square"),
        GrandStrategy::Religion => Some("holy_site"),
        GrandStrategy::Diplomacy => Some("government_plaza"),
        GrandStrategy::Conquest => Some("encampment"),
        GrandStrategy::Expansion | GrandStrategy::Recovery => None,
    }
}

/// A city's replacement production: its districts and buildings, the
/// lane's district at a premium, plus [`POP_VALUE`] a citizen.
fn city_value(g: &Game, cid: u32, lane: Option<&str>) -> f64 {
    let Some(city) = g.cities.get(&cid) else {
        return 0.0;
    };
    let districts: f64 = city
        .districts
        .keys()
        .map(|name| {
            let cost = g
                .rules
                .districts
                .get_interned(*name)
                .map_or(0.0, |spec| spec.cost);
            if lane.is_some_and(|lane| name.as_str() == lane) {
                cost * LANE_PREMIUM()
            } else {
                cost
            }
        })
        .sum();
    let buildings: f64 = city
        .buildings
        .iter()
        .map(|name| {
            g.rules
                .buildings
                .get_interned(*name)
                .map_or(0.0, |spec| spec.cost)
        })
        .sum();
    districts + buildings + f64::from(city.pop.max(0)) * POP_VALUE()
}

/// Whether `pos` lies inside `pid`'s borders.
fn inside_borders(g: &Game, pid: usize, pos: Pos) -> bool {
    g.map
        .get(pos)
        .and_then(|tile| tile.owner_city)
        .and_then(|cid| g.cities.get(&cid))
        .is_some_and(|city| city.owner == pid)
}

/// The medoid of a set of tiles.
fn medoid(g: &Game, tiles: &[Pos]) -> Option<Pos> {
    tiles.iter().copied().min_by_key(|pos| {
        (
            tiles.iter().map(|other| g.wdist(*pos, *other)).sum::<i32>(),
            *pos,
        )
    })
}
impl AdvancedAi {
    /// Keep the same task forces across a fresh native board. Cities follow
    /// their locations; units follow the bridge's host-unit correspondence.
    /// Missing participants disappear instead of inheriting a reused id.
    pub fn remap_objective_board_memory(
        &mut self,
        previous: &Game,
        next: &Game,
        units: &BTreeMap<u32, u32>,
    ) {
        let cities: BTreeMap<u32, u32> = previous
            .cities
            .iter()
            .filter_map(|(old, city)| next.city_at(city.pos).map(|new| (*old, new)))
            .collect();
        // The bridge's supplied correspondence contains our units. Destroy
        // rows name foreign units, whose host facts carry the native identity
        // too. Include owner: native ids from different seats may coincide.
        let observed: BTreeMap<(usize, i64), u32> = next
            .units
            .values()
            .filter_map(|unit| {
                let native = next.host_unit_facts.get(&unit.id)?.civ6_id?;
                Some(((unit.owner, native), unit.id))
            })
            .collect();
        let hostile = |id| {
            units.get(&id).copied().or_else(|| {
                let old = previous.units.get(&id)?;
                let native = previous.host_unit_facts.get(&id)?.civ6_id?;
                observed.get(&(old.owner, native)).copied()
            })
        };
        let key = |key| match key {
            ObjectiveKey::Defend(id) => cities.get(&id).copied().map(ObjectiveKey::Defend),
            ObjectiveKey::Relieve(id) => cities.get(&id).copied().map(ObjectiveKey::Relieve),
            ObjectiveKey::Siege(id) => cities.get(&id).copied().map(ObjectiveKey::Siege),
            ObjectiveKey::Deter(id) => cities.get(&id).copied().map(ObjectiveKey::Deter),
            ObjectiveKey::Destroy(id) => hostile(id).map(ObjectiveKey::Destroy),
            ObjectiveKey::Escort(id) => units.get(&id).copied().map(ObjectiveKey::Escort),
            ObjectiveKey::SpotCapital(seat, id) => units
                .get(&id)
                .copied()
                .map(|id| ObjectiveKey::SpotCapital(seat, id)),
            other => Some(other),
        };
        let board = &mut self.objective_board_state;
        board.rows = std::mem::take(&mut board.rows)
            .into_iter()
            .filter_map(|mut row| {
                row.key = key(row.key)?;
                row.depends_on = row.depends_on.and_then(key);
                Some(row)
            })
            .collect();
        board.forces = std::mem::take(&mut board.forces)
            .into_iter()
            .filter_map(|mut force| {
                force.objective_key = key(force.objective_key)?;
                force.units = force
                    .units
                    .iter()
                    .filter_map(|id| units.get(id).copied())
                    .collect();
                (!force.units.is_empty() || force.objective_key == ObjectiveKey::Reserve)
                    .then_some(force)
            })
            .collect();
        board.city_health = std::mem::take(&mut board.city_health)
            .into_iter()
            .filter_map(|(id, health)| cities.get(&id).map(|new| (*new, health)))
            .collect();
        board.damage_rate = std::mem::take(&mut board.damage_rate)
            .into_iter()
            .filter_map(|(id, rate)| cities.get(&id).map(|new| (*new, rate)))
            .collect();
        for request in &mut board.requisitions {
            request.city = request.city.and_then(|id| cities.get(&id).copied());
        }
        // Keep the once-per-turn assessment clock. Same-turn replan frames
        // carry coherent rows and history; only their derived force groups
        // need rebuilding against the new unit ids and positions.
        self.force_groups.clear();
        self.force_groups_dirty = true;
    }

    /// The board's shortfall, per row: what production would have to supply
    /// for every row the allocation left short. Empty with the gene off and
    /// before the first assessment. `war_policy.rs` reads it.
    pub fn requisitions(&self) -> Vec<Requisition> {
        self.objective_board_state.requisitions.clone()
    }

    /// Test seam: post a shortfall as if the board had assessed it.
    #[cfg(test)]
    pub(super) fn post_requisition(&mut self, requisition: Requisition) {
        self.objective_board_state.requisitions.push(requisition);
    }

    /// The board as last assessed.
    pub fn objective_board(&self) -> &ObjectiveBoard {
        &self.objective_board_state
    }

    /// `rebuild_force_groups` with the gene on: assess the board once a
    /// turn, then project the task forces onto `force_groups`.
    pub(super) fn board_rebuild_force_groups(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        self.assess_board_if_stale(g, pid, plan);
        self.project_forces(g, pid, plan);
    }

    /// The board assessed once this turn — by the first caller that needs
    /// it, whether the production pass (`requisitions`) or the unit pass.
    pub(super) fn assess_board_if_stale(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if self.objective_board_state.assessed != Some((g.turn, pid)) {
            self.assess_board(g, pid, plan);
            self.objective_board_state.assessed = Some((g.turn, pid));
        }
    }

    /// Our field units: military and support, land and sea, not air, not a
    /// scout with somewhere to explore except one admitted for a capital
    /// hunt, not a guard bound to a settler, not a member of the crossing in
    /// hand under `amphibious-siege-train-3`, not a Religion founder's
    /// charting ship.
    pub(super) fn board_pool(&self, g: &Game, pid: usize) -> Vec<u32> {
        // A free explorer can do the capital hunt itself. Excluding every
        // Recon with fog to explore left this row to combat units while the
        // scouts kept unrelated frontier commitments. Admit one healthy eye;
        // ordinary exploration and civilian protection keep every other eye.
        let capital_scout = self.find_capital_row(g, pid).and_then(|row| match row.key {
            ObjectiveKey::SpotCapital(_, spotter) => Some(spotter),
            _ => g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| self.distance_scout_available(g, pid, *uid))
                .filter(|uid| f64::from(g.units[uid].hp) > self.base.w.withdraw_hp + 10.0)
                .min_by_key(|uid| (g.wdist(g.units[uid].pos, row.at), *uid)),
        });
        // `religion-seat-charts-the-rivals`: the founder's one charting ship
        // is an eye, not a soldier. `None` with the gene off.
        let charting_ship = self.religion_seat_charting_ship(g, pid);
        let mut pool: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                matches!(spec.class.as_str(), "military" | "support")
                    && spec.domain.as_deref() != Some("air")
                    && charting_ship != Some(*uid)
                    && !(BasicAi::unit_doctrine(g, *uid) == UnitDoctrine::Recon
                        && self.base.has_exploration_target(g, pid, *uid)
                        && capital_scout != Some(*uid))
                    && !self.guard_is_reserved_for_civilian(*uid)
                    && (unit.linked_to.is_none()
                        || super::siege_train::linked_support_carrier(g, *uid))
            })
            .collect();
        pool.sort_unstable();
        pool
    }

    /// Whether a unit is in the turn-start frame — the shipped layer's own
    /// test, which is every unit when the controller does not observe.
    pub(super) fn observed(&self, g: &Game, pid: usize, visible: &TileBits, unit: &Unit) -> bool {
        !self.battlefront_observation
            || (g.sees(visible, unit.pos) && self.battlefront_unit_visible(g, pid, unit.id))
    }

    /// `capital-defense-holds`: an observed hostile military unit at war with
    /// us stands within [`CAPITAL_DEFENSE_CONTACT`] of `at`. The pressure
    /// ratio a Defend row is gated on falls as our defenders arrive, so it
    /// retires the row of a city that is still being taken; contact does not.
    pub(super) fn capital_defense_contact(
        &self,
        g: &Game,
        pid: usize,
        at: Pos,
        visible: &TileBits,
    ) -> bool {
        self.hostiles_near(g, pid, at, CAPITAL_DEFENSE_CONTACT(), visible)
            .next()
            .is_some()
    }

    /// Before this turn's objective rebuild, compare the native city with
    /// the immediately preceding board. Do not let a remembered rate from
    /// several turns ago, or a repeated replan frame, justify new production.
    pub(super) fn observed_city_damage_since_last_turn(&self, g: &Game, cid: u32) -> Option<f64> {
        let prior = *self.objective_board_state.city_health.get(&cid)?;
        if prior.turn.checked_add(1) != Some(g.turn) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        let wall_capacity = *g.observed_city_max_wall_hp.get(&cid)?;
        let current = CityHealthReading {
            turn: g.turn,
            center: city.hp.max(0),
            walls: city.wall_hp.max(0),
            native_wall_capacity: Some(wall_capacity),
        };
        let lost = current.damage_since(prior);
        (lost > 0.0).then_some(lost)
    }
    /// The hostile soldiers within `radius` of `at` in the turn-start frame.
    fn hostiles_near<'g>(
        &'g self,
        g: &'g Game,
        pid: usize,
        at: Pos,
        radius: i32,
        visible: &'g TileBits,
    ) -> impl Iterator<Item = &'g Unit> + 'g {
        g.units
            .values()
            .filter(move |unit| unit.owner != pid && g.is_at_war(pid, unit.owner))
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .filter(move |unit| g.wdist(unit.pos, at) <= radius)
            .filter(move |unit| self.observed(g, pid, visible, unit))
    }

    fn hostile_strength_near(
        &self,
        g: &Game,
        pid: usize,
        at: Pos,
        radius: i32,
        visible: &TileBits,
    ) -> f64 {
        self.hostiles_near(g, pid, at, radius, visible)
            .map(|unit| effective_strength(g.unit_strength(unit, false), unit.hp))
            // From +0.0, as the sum with the memory term it once carried
            // was: an empty `sum()` is -0.0.
            .fold(0.0, |total, strength| total + strength)
    }

    /// The board, once a turn: the rows ranked, the forces raised against
    /// them, what they still lack, the census and the journal line.
    fn assess_board(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        let visible = self.battlefront_visibility(g, pid);
        let pool = self.board_pool(g, pid);
        let mut facts: BTreeMap<u32, UnitFacts> = pool
            .iter()
            .map(|uid| (*uid, UnitFacts::of(g, *uid)))
            .collect();
        // `siege-needs-a-breaker`: a gun the battle planner holds out to
        // heal is a body, not the gun a walled Siege row asks for.
        if self.siege_needs_a_breaker {
            for (uid, unit) in facts.iter_mut() {
                unit.siege = unit.siege && self.siege_member_fit(g, *uid);
            }
        }
        let rows = self.ranked_rows(g, pid, plan, &visible, &pool, &facts);
        let (roster, reassigned) = self.raise_forces(g, pid, &rows, &facts);
        let requisitions = roster.requisitions(pid);
        let (forces, next_force_id) = (roster.forces, roster.next_id);

        self.census.board_rows += rows.len() as u32;
        self.census.board_forces += forces.len() as u32;
        self.census.board_reassignments += reassigned;
        self.census.board_short_rows += requisitions.len() as u32;
        let board = &mut self.objective_board_state;
        board.rows = rows;
        board.forces = forces;
        board.next_force_id = next_force_id;
        board.requisitions = requisitions;
        self.journal_board(reassigned);
        // A journal line only; see `journal_open_city_roll`.
        self.journal_open_city_roll(g, pid, &visible);
    }

    /// The turn's one line: the top rows with their forces, the rows by
    /// kind, and what is short.
    fn journal_board(&self, reassigned: u32) {
        if !self.journal().wants(crate::reasoning::Level::Strategy) {
            return;
        }
        let ObjectiveBoard {
            rows,
            forces,
            requisitions,
            ..
        } = &self.objective_board_state;
        let or = |parts: Vec<String>, separator: &str, nothing: &str| {
            if parts.is_empty() {
                nothing.to_string()
            } else {
                parts.join(separator)
            }
        };
        let named = rows
            .iter()
            .take(JOURNAL_ROWS())
            .map(|row| {
                let force = forces
                    .iter()
                    .find(|force| force.objective_key == row.key)
                    .map(|force| format!("force #{} of {}", force.id, force.units.len()))
                    .unwrap_or_else(|| "no force".to_string());
                let deadline = row
                    .deadline
                    .map(|deadline| format!(", deadline {deadline}"))
                    .unwrap_or_default();
                let state = if row.state == RowState::Open {
                    String::new()
                } else {
                    format!(", {}", row.state.as_str())
                };
                format!(
                    "{} {} (value {:.0}, need {:.0}, {force}{deadline}{state})",
                    row.kind.as_str(),
                    row.label,
                    row.value,
                    row.requirement.strength
                )
            })
            .collect();
        let by_kind: Vec<String> = ObjectiveKind::ALL
            .iter()
            .filter_map(|kind| {
                let count = rows.iter().filter(|row| row.kind == *kind).count();
                (count > 0).then(|| format!("{} {}", count, kind.as_str()))
            })
            .collect();
        let shortfall = requisitions
            .iter()
            .map(|requisition| format!("{} {}", requisition.count, requisition.kind.as_str()))
            .collect();
        think!(self.journal(), Military, Strategy,
            "Board: {}", or(named, " · ", "nothing to do");
            "rows {} [{}], {} force(s), {} reassigned, short: {}",
            rows.len(), by_kind.join(", "), forces.len(), reassigned,
            or(shortfall, ", ", "nothing"));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod rebuild_tests;

#[cfg(test)]
#[path = "objective_board/staging_tests.rs"]
mod staging_tests;

#[cfg(test)]
mod defense_priority_tests;

#[cfg(test)]
mod open_city_roll_tests;

#[cfg(test)]
mod siege_member_tests;

#[cfg(test)]
mod breaker_match_tests;

#[cfg(test)]
mod camp_age_tests;

#[cfg(test)]
mod settler_hostage_tests;

#[cfg(test)]
#[path = "taken_settler_is_retaken/board_tests.rs"]
mod taken_settler_board_tests;

#[cfg(test)]
mod camp_stall_tests;
