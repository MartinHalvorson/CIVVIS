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

use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::city_campaign::NeighbourAppraisal;
use super::siege_train::SiegeStage;
use super::{
    AdvancedAi, BasicAi, ForceDomain, ForceGroup, ForcePosture, GrandStrategy, StrategicPlan,
    UnitDoctrine, VictoryTarget, BASTION_PRESSURE, BELIEF_PRESSURE_HORIZON,
    BORDER_PARITY_CONTACT_RADIUS, THREAT_RELIEF_RADIUS,
};
use crate::game::{effective_strength, Game};
use crate::think;
use crate::Pos;

/// `duel-capital-keeps-the-guard`: see the module.
mod duel_capital_keeps_the_guard;
mod native_breached_capital_clock;
mod native_capital_siege_pair;
mod native_duel_robot_pressure;
mod recovery_capital_contact;
/// `reserve-marches-to-the-short-defence`: see the module.
mod reserve_marches_to_the_short_defence;

/// A Defend row's requirement is the hostile strength within
/// How far, in land steps, a siege rally is searched for from its force.
const SIEGE_RALLY_LAND_REACH: i32 = 60;
/// Land steps past the nearest reachable ring tile still on the near side.
const SIEGE_RALLY_LAND_SLACK: i32 = 2;

/// Reusable generation-stamped BFS buffers for [`best_siege_rally_by_land_steps`].
struct LandStepBfs {
    gen: u32,
    cand_gen: u32,
    seen_gen: Vec<u32>,
    cand_mark: Vec<u32>,
    dist: Vec<i32>,
    queue: VecDeque<(usize, i32)>,
}

struct ObservedHostile {
    id: u32,
    pos: Pos,
    owner: usize,
    is_air: bool,
    strength: f64,
}

#[derive(Default)]
struct BoardHostiles {
    visible: Vec<(Pos, f64)>,
    observed: Vec<ObservedHostile>,
}

impl LandStepBfs {
    const fn new() -> Self {
        Self {
            gen: 0,
            cand_gen: 0,
            seen_gen: Vec::new(),
            cand_mark: Vec::new(),
            dist: Vec::new(),
            queue: VecDeque::new(),
        }
    }
}

thread_local! {
    static LAND_STEP_BFS: RefCell<LandStepBfs> = const { RefCell::new(LandStepBfs::new()) };
}

/// Land steps from `from` to every passable land tile within `reach`,
/// ignoring units and borders. Empty when `from` is not on land.
#[cfg(test)]
fn land_steps(g: &Game, from: Pos, reach: i32) -> BTreeMap<Pos, i32> {
    let land = |pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
    };
    let mut steps = BTreeMap::new();
    if !land(from) {
        return steps;
    }
    steps.insert(from, 0);
    let mut queue = VecDeque::from([from]);
    while let Some(pos) = queue.pop_front() {
        let here = steps[&pos];
        if here >= reach {
            continue;
        }
        for next in g.nbrs(pos) {
            if !steps.contains_key(&next) && land(next) {
                steps.insert(next, here + 1);
                queue.push_back(next);
            }
        }
    }
    steps
}

/// Choose the highest-scoring land-reachable candidate within `reach` steps of
/// `from` and within `slack` steps of the nearest reachable candidate. Stops
/// expanding once `nearest + slack` is reached instead of flooding the whole
/// map out to `reach`.
fn best_siege_rally_by_land_steps(
    g: &Game,
    from: Pos,
    reach: i32,
    slack: i32,
    candidates: &[Pos],
    enemy: Option<Pos>,
) -> Option<Pos> {
    if candidates.is_empty() {
        return None;
    }
    let tiles = g.map.tiles.values().as_slice();
    let from_idx = g.map.tiles.index_of(from)?;
    let from_tile = &tiles[from_idx];
    if !g.rules.is_passable(from_tile) || g.rules.is_water(from_tile) {
        return None;
    }
    LAND_STEP_BFS.with(|cell| {
        let mut bfs = cell.borrow_mut();
        let n = tiles.len();
        if bfs.seen_gen.len() < n {
            bfs.seen_gen.resize(n, 0);
            bfs.cand_mark.resize(n, 0);
            bfs.dist.resize(n, 0);
        }
        bfs.gen = bfs.gen.wrapping_add(1);
        if bfs.gen == 0 {
            bfs.seen_gen.fill(0);
            bfs.gen = 1;
        }
        bfs.cand_gen = bfs.cand_gen.wrapping_add(1);
        if bfs.cand_gen == 0 {
            bfs.cand_mark.fill(0);
            bfs.cand_gen = 1;
        }
        let cur_gen = bfs.gen;
        let cand_gen = bfs.cand_gen;
        let mut any_cand = false;
        for &pos in candidates {
            if let Some(idx) = g.map.tiles.index_of(pos) {
                bfs.cand_mark[idx] = cand_gen;
                any_cand = true;
            }
        }
        if !any_cand {
            return None;
        }
        bfs.queue.clear();
        bfs.seen_gen[from_idx] = cur_gen;
        bfs.dist[from_idx] = 0;
        let mut nearest = i32::MAX;
        let mut limit = reach;
        if bfs.cand_mark[from_idx] == cand_gen {
            nearest = 0;
            limit = limit.min(slack);
        }
        bfs.queue.push_back((from_idx, 0));
        while let Some((idx, here)) = bfs.queue.pop_front() {
            if here >= limit {
                continue;
            }
            let next_dist = here + 1;
            for &nb_raw in g.map.neighbor_indices(idx).as_slice() {
                let nb_idx = nb_raw as usize;
                if bfs.seen_gen[nb_idx] == cur_gen {
                    continue;
                }
                let nb_tile = &tiles[nb_idx];
                if !g.rules.is_passable(nb_tile) || g.rules.is_water(nb_tile) {
                    continue;
                }
                bfs.seen_gen[nb_idx] = cur_gen;
                bfs.dist[nb_idx] = next_dist;
                if bfs.cand_mark[nb_idx] == cand_gen && next_dist < nearest {
                    nearest = next_dist;
                    limit = limit.min(nearest + slack);
                }
                if next_dist < limit {
                    bfs.queue.push_back((nb_idx, next_dist));
                }
            }
        }
        if nearest == i32::MAX {
            return None;
        }
        let near_side = nearest + slack;
        candidates
            .iter()
            .copied()
            .filter_map(|pos| {
                let idx = g.map.tiles.index_of(pos)?;
                if bfs.seen_gen[idx] == cur_gen && bfs.dist[idx] <= near_side {
                    Some((pos, bfs.dist[idx]))
                } else {
                    None
                }
            })
            .max_by_key(|&(pos, steps)| (enemy.map_or(0, |e| g.wdist(pos, e)), -steps, pos))
            .map(|(pos, _)| pos)
    })
}

/// `siege-rally-holds`: how much better, in tiles, a fresh siege rally must
/// score before the force abandons the one it is marching to. See
/// `AdvancedAi::held_siege_rally`.
const SIEGE_RALLY_SWITCH_MARGIN: i32 = 2;

/// [`THREAT_RELIEF_RADIUS`] times this, less the city's own strength.
pub const DEFEND_MARGIN: f64 = 1.2;
/// `siege-needs-a-breaker`: the most siege guns a walled Siege row asks for.
pub const BREAKER_GUNS_MAX: usize = 3;
/// A Siege row's requirement is the campaign bill times this.
pub const SIEGE_MARGIN: f64 = 1.25;
/// `siege-ranged-floor`: the ranged bodies a Siege row asks for whatever its
/// bill. The bill prices the defenders, not the city: live King
/// 2026-10-03T115745Z sieged unwalled Pest on a bill of 31-79 with two to
/// four bodies while ten held in reserve at home, landed one Archer shot a
/// turn (11-14 damage, below the city's heal), and Pest walled at turn 78
/// with the city at 183 of 200. Three shooters out-damage the heal.
pub const SIEGE_RANGED_FLOOR: usize = 3;
/// `siege-ranged-floor`: the field bodies a Siege row asks for, the shooters
/// and a melee taker with a spare.
pub const SIEGE_BODY_FLOOR: usize = 5;
/// `capital-keeps-its-defender-3`: a stronger major's soldier this close to
/// an early city at peace is a threat to it (the surprise armies of 11-05
/// parked one to four tiles out before declaring).
pub const SURPRISE_TILES: i32 = 4;

/// `capital-keeps-its-defender-2`: a Defend force below this share of the
/// local hostile strength holds its city instead of engaging in the field.
pub const DEFEND_HOLD_RATIO: f64 = 0.5;

/// `capital-keeps-its-defender-2`: the first this many cities we founded —
/// the operator's early_city_lost restart reads the same three.
pub const EARLY_CITIES: usize = 3;

/// `capital-keeps-its-defender-2`: the first [`EARLY_CITIES`] cities `pid`
/// founded and still holds — its own cities never captured, lowest id first
/// (ids grow with founding).
pub(super) fn early_cities(g: &Game, pid: usize) -> Vec<u32> {
    let mut founded: Vec<u32> = g
        .cities
        .values()
        .filter(|city| city.original_owner == pid && city.captured_from.is_none())
        .map(|city| city.id)
        .collect();
    founded.sort_unstable();
    founded.truncate(EARLY_CITIES);
    founded.retain(|cid| g.cities[cid].owner == pid);
    founded
}

/// A camp's requirement is its guard's strength times this.
pub const CAMP_MARGIN: f64 = 1.5;
/// A Destroy row's requirement is the hostile force's strength times this.
pub const DESTROY_MARGIN: f64 = 1.5;
/// A camp is a row while it stands within this of one of our cities…
pub const CAMP_RADIUS: i32 = crate::ai::HOME_CAMP_RADIUS;
/// …before this turn (game-speed scaled).
pub const CAMP_TURN_LIMIT: u32 = 100;
/// A camp this close to one of our cities is that city's raider nest: its row
/// asks for at least [`CAMP_NEAR_BODIES`] bodies, and an unseen guard is
/// priced as [`CAMP_UNSEEN_GUARD_STRENGTH`]. Live King
/// civvis-20261003T063926Z: the camp six tiles from Bogotá stood on the board
/// from turn 9 to turn 65 at "need 0" -- its guard unseen -- and drew single
/// units that stalled and were pulled back to Defend Bogotá, while the capital
/// spent its opening on Slingers, Warriors and Walls: three cities at turn 77.
pub const CAMP_NEAR_RADIUS: i32 = 8;
/// Bodies a near camp's row asks for.
pub const CAMP_NEAR_BODIES: usize = 2;
/// A near camp whose guard we cannot see is priced as an Ancient Spearman.
pub const CAMP_UNSEEN_GUARD_STRENGTH: f64 = 25.0;
/// The lane's own district counts this much more in a city's value.
pub const LANE_PREMIUM: f64 = 1.5;
/// Hammers a citizen is worth.
pub const POP_VALUE: f64 = 20.0;
/// Hammers over its cost a settler is worth: the city it would have been.
pub const SETTLER_PREMIUM: f64 = 200.0;
/// Hammers a camp is worth over its guard: the raids it stops producing.
pub const CAMP_VALUE: f64 = 120.0;
/// A Deter row is worth this share of the contact city.
pub const DETER_SHARE: f64 = 0.3;
/// Deter the strongest bordering major while our power is under this share
/// of theirs — `border_parity`'s own ratio.
pub const DETER_POWER_RATIO: f64 = 0.8;
/// The arrival factor per turn late.
pub const LATE_FACTOR: f64 = 0.7;
/// A unit leaves its force for another row only for this much more
/// contribution per travel turn.
pub const HYSTERESIS_GAIN: f64 = 1.25;
/// A row with no deadline is ranked as if it fell due in this many turns.
pub const NO_DEADLINE_HORIZON: f64 = 10.0;
/// A Destroy force engages at this exchange and holds ground below it.
pub const DESTROY_ENGAGE_EXCHANGE: f64 = 1.5;
/// A Defend deadline is never under this.
pub const DEFEND_DEADLINE_FLOOR: u32 = 2;
/// `capital-defense-holds`: a hostile military unit this close to a
/// damaged city of ours keeps the city's Defend row on the board whatever
/// the pressure ratio reads, and puts a capital we hold under attack. Live
/// King civvis-20261005T013110Z (game 91): four defenders reached Bogota at
/// turns 38-39, raised the ratio's friendly strength, and the Defend row
/// lapsed at turn 40 with the capital at 20 of 200 and German units beside
/// it; its bodies joined Siege Munich and Bogota fell at turn 42.
pub const CAPITAL_DEFENSE_CONTACT: i32 = 2;
/// Hostile units this close to each other are one force.
pub const FORCE_LINK: i32 = 3;
/// A Destroy force that has lost its exact row keeps its identity for a row
/// within this of where it was aimed.
const DESTROY_REKEY_RADIUS: i32 = 4;
/// Recon sectors are this many offset columns and rows square…
pub const SECTOR: i32 = 8;
/// …count as unexplored under this share of explored tiles…
pub const SECTOR_EXPLORED_SHARE: f64 = 0.5;
/// …and are rows only within this of one of our cities.
pub const RECON_REACH: i32 = 24;
/// A Domination war's surplus joins the top Siege row, less this many bodies
/// that keep the Reserve nearest its tile.
pub const CAMPAIGN_SURPLUS_HOME_KEEP: usize = 2;
/// A unit under this strength is not a body for the campaign surplus — the
/// same bar that keeps a scout out of a fight.
pub const CAMPAIGN_SURPLUS_MIN_STRENGTH: f64 = 15.0;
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
pub const SIEGE_MEMBER_STRIKE_REACH: i32 = 2;
/// A scout within this of a sector's centre holds it.
const RECON_HOLD_RADIUS: i32 = 6;
/// At most this many Recon rows a turn.
const RECON_ROWS_MAX: usize = 6;
/// A body with no army to average has a Warrior's strength.
const DEFAULT_BODY_STRENGTH: f64 = 20.0;
/// Rows the journal line names.
const JOURNAL_ROWS: usize = 5;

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
    fn score(&self) -> f64 {
        let horizon = self
            .deadline
            .map_or(NO_DEADLINE_HORIZON, |deadline| f64::from(deadline.max(1)));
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
                effective_strength(g.unit_strength(unit, true), unit.hp)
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

/// `siege-needs-a-breaker`: the siege guns a Siege row asks for against a
/// city's standing walls — one a hundred points, at least one and at most
/// [`BREAKER_GUNS_MAX`]. One gun before Medieval Walls is the one target the
/// city strikes every turn it stands at range: live King
/// civvis-20261003T135713Z's one assigned Bombard spent ten of Kwadukuza's
/// turns healing while the two built after it waited in the Reserve.
pub(super) fn breaker_guns_wanted(city: &crate::game::City) -> usize {
    if city.wall_hp <= 0 {
        return 0;
    }
    (city.wall_hp as usize)
        .div_ceil(100)
        .clamp(1, BREAKER_GUNS_MAX)
}

/// `breakers-stay-with-the-siege`: whether a walled Siege row on the board
/// asks for guns. While one does, a siege gun is the walls' breaker and
/// nothing else: a Defend, Relieve, Destroy, Escort or camp row takes it as
/// strength and a body, and a gun is the weakest body there is. Live King
/// civvis-20261005T024614Z (game 94) fielded Catapults at turn 103
/// ("Reinforcing the campaign with catapult | the front at (11, 21) is 12
/// tiles away") that went to the Guayaquil anvil and the heal rotations at
/// (18-23, 29-31) while Lisbon's siege held for "a wall-breaker on its way".
fn breaker_rows_ask(rows: &[Objective]) -> bool {
    rows.iter()
        .any(|row| row.kind == ObjectiveKind::Siege && row.requirement.siege > 0)
}

/// A unit's production cost at its hit points, in hammers.
fn unit_value(g: &Game, uid: u32) -> f64 {
    let unit = &g.units[&uid];
    g.rules.units[unit.kind].cost * f64::from(unit.hp.clamp(0, 100)) / 100.0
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
                cost * LANE_PREMIUM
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
    districts + buildings + f64::from(city.pop.max(0)) * POP_VALUE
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
    /// before the first assessment. Published for a production consumer;
    /// nothing reads it yet.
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
    /// hand under `amphibious-siege-train-2`, not a Religion founder's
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
                .filter(|uid| !self.amphibious_locked(*uid))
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
                    && !self.amphibious_locked(*uid)
                    && (unit.linked_to.is_none()
                        || super::siege_train::linked_support_carrier(g, *uid))
            })
            .collect();
        pool.sort_unstable();
        pool
    }

    /// Whether a unit is in the turn-start frame — the shipped layer's own
    /// test, which is every unit when the controller does not observe.
    pub(super) fn observed(
        &self,
        g: &Game,
        pid: usize,
        visible: &crate::world::TileBits,
        unit: &crate::game::Unit,
    ) -> bool {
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
        visible: &crate::world::TileBits,
    ) -> bool {
        g.units
            .values()
            .filter(|unit| unit.owner != pid && g.is_at_war(pid, unit.owner))
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .filter(|unit| g.wdist(unit.pos, at) <= CAPITAL_DEFENSE_CONTACT)
            .any(|unit| self.observed(g, pid, visible, unit))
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

    /// `city-under-fire-ranks-first`: our city `cid` is under fire. It is
    /// damaged (hit points or walls), the board has read it losing health
    /// within the last three turns (`damage_rate` keeps a rate until the city
    /// goes three turns unstruck), and an observed hostile soldier stands
    /// within [`CAPITAL_DEFENSE_CONTACT`]. False with the gene off.
    pub(super) fn city_under_fire(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        visible: &crate::world::TileBits,
    ) -> bool {
        if !self.city_under_fire_ranks_first {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        city.owner == pid
            && (city.hp < super::CITY_MAX_HP || city.wall_hp < g.city_max_wall_hp(city))
            && self
                .objective_board_state
                .damage_rate
                .get(&cid)
                .is_some_and(|rate| *rate > 0.0)
            && self.capital_defense_contact(g, pid, city.pos, visible)
    }

    /// Hostile military strength within `radius` of `at`, visible in the
    /// turn-start frame, with the remembered term the belief arm adds.
    fn hostile_strength_near(
        &self,
        g: &Game,
        pid: usize,
        at: Pos,
        radius: i32,
        visible: &crate::world::TileBits,
    ) -> f64 {
        let seen: f64 = g
            .units
            .values()
            .filter(|unit| unit.owner != pid && g.is_at_war(pid, unit.owner))
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .filter(|unit| g.wdist(unit.pos, at) <= radius)
            .filter(|unit| self.observed(g, pid, visible, unit))
            .map(|unit| effective_strength(g.unit_strength(unit, false), unit.hp))
            .sum();
        let remembered = if self.belief_pressure {
            self.belief.remembered_hidden_military_threat(
                g,
                pid,
                at,
                radius,
                BELIEF_PRESSURE_HORIZON,
            )
        } else {
            0.0
        };
        seen + remembered
    }

    /// The strongest bordering major we are not at war with, while our power
    /// is under [`DETER_POWER_RATIO`] of theirs: `(rival, our contact city)`.
    fn deter_target(
        &self,
        g: &Game,
        pid: usize,
        our_cities: &[(u32, Pos)],
    ) -> Option<(usize, u32)> {
        if our_cities.is_empty() {
            return None;
        }
        let at_war = g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && !player.is_barbarian
                && !player.is_minor
                && g.is_at_war(pid, player.id)
        });
        if at_war {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let mut strongest: Option<(f64, usize, u32)> = None;
        for city in g.cities.values() {
            let owner = city.owner;
            if owner == pid {
                continue;
            }
            let player = &g.players[owner];
            if !player.alive
                || player.is_barbarian
                || player.is_minor
                || g.same_team(pid, owner)
                || !g.has_met(pid, owner)
            {
                continue;
            }
            let Some((contact, distance)) = our_cities
                .iter()
                .map(|(cid, pos)| (*cid, g.wdist(*pos, city.pos)))
                .min_by_key(|(cid, distance)| (*distance, *cid))
            else {
                continue;
            };
            if distance > BORDER_PARITY_CONTACT_RADIUS {
                continue;
            }
            let power = g.military_power(owner);
            if strongest.is_none_or(|(best, _, _)| power > best) {
                strongest = Some((power, owner, contact));
            }
        }
        let (theirs, rival, contact) = strongest?;
        (ours < DETER_POWER_RATIO * theirs).then_some((rival, contact))
    }

    /// The Siege requirement: the campaign's own bill for the city, times
    /// [`SIEGE_MARGIN`], a melee taker, and siege if the city has walls.
    pub(super) fn siege_requirement(&self, g: &Game, pid: usize, cid: u32) -> ForceNeed {
        let city = &g.cities[&cid];
        let owner = city.owner;
        let appraisal = self.appraise_neighbour(g, pid, owner).unwrap_or_else(|| {
            let mine = g.player_city_ids(pid);
            let distance = mine
                .iter()
                .map(|ours| g.wdist(g.cities[ours].pos, city.pos))
                .min()
                .unwrap_or(0);
            NeighbourAppraisal {
                rival: owner,
                power_ratio: g.military_power(pid) / g.military_power(owner).max(1.0),
                tech_lead: g.players[pid].techs.len() as i64
                    - g.players
                        .get(owner)
                        .map_or(0, |player| player.techs.len() as i64),
                distance,
            }
        });
        let army = self.campaign_field_army(g, pid);
        let average_body = if army.is_empty() {
            DEFAULT_BODY_STRENGTH
        } else {
            Self::campaign_strength_of(g, &army) / army.len() as f64
        };
        let bill = self.campaign_city_requirement(g, pid, cid, &appraisal, average_body);
        let (ranged, bodies) = if self.siege_ranged_floor {
            (SIEGE_RANGED_FLOOR, SIEGE_BODY_FLOOR)
        } else {
            (0, 0)
        };
        ForceNeed {
            strength: bill.strength * SIEGE_MARGIN,
            melee: 1,
            ranged,
            siege: if self.siege_needs_a_breaker {
                breaker_guns_wanted(city)
            } else {
                usize::from(city.wall_hp > 0)
            },
            bodies,
        }
    }

    /// Pre-collected observed hostile military unit for one `board_rows` pass,
    /// avoiding repeated full `g.units.values()` + `g.rules.units` scans across
    /// every city and force check.
    fn collect_board_hostiles(
        &self,
        g: &Game,
        pid: usize,
        visible: &crate::world::TileBits,
    ) -> BoardHostiles {
        if g.war_mask_cached(pid) == Some(0) {
            return BoardHostiles::default();
        }
        let mut visible_hostiles = Vec::new();
        let mut observed_hostiles = Vec::new();
        for unit in g.units.values() {
            if unit.owner == pid || !g.is_at_war(pid, unit.owner) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" {
                continue;
            }
            let is_visible = g.sees(visible, unit.pos) && g.unit_visible_to(unit.id, pid);
            let is_observed = self.observed(g, pid, visible, unit);
            if !is_visible && !is_observed {
                continue;
            }
            let strength = effective_strength(g.unit_strength(unit, false), unit.hp);
            if is_visible {
                visible_hostiles.push((unit.pos, strength));
            }
            if is_observed {
                observed_hostiles.push(ObservedHostile {
                    id: unit.id,
                    pos: unit.pos,
                    owner: unit.owner,
                    is_air: spec.domain.as_deref() == Some("air"),
                    strength,
                });
            }
        }
        BoardHostiles {
            visible: visible_hostiles,
            observed: observed_hostiles,
        }
    }

    fn hostile_forces_from_observed(
        &self,
        g: &Game,
        pid: usize,
        our_cities: &[(u32, Pos)],
        field_settlers: &[Pos],
        observed_hostiles: &[ObservedHostile],
    ) -> Vec<Vec<u32>> {
        let arena = g.is_arena();
        let mut hostiles: Vec<(u32, Pos)> = observed_hostiles
            .iter()
            .filter(|h| !h.is_air)
            .filter(|h| {
                if arena {
                    return true;
                }
                let barbarian = Some(h.owner) == g.barb_pid;
                if barbarian && BasicAi::is_barbarian_scout(g, h.id) {
                    return false;
                }
                if !barbarian {
                    return true;
                }
                let home = our_cities
                    .iter()
                    .any(|(_, cpos)| g.wdist(*cpos, h.pos) <= THREAT_RELIEF_RADIUS);
                let holds =
                    super::raiders_holding_a_settler::holds_a_settler(g, h.pos, field_settlers);
                let captor = self.holds_a_taken_civilian(g, pid, h.pos);
                home || holds || captor
            })
            .map(|h| (h.id, h.pos))
            .collect();
        hostiles.sort_unstable();
        let n = hostiles.len();
        let mut visited = vec![false; n];
        let mut forces: Vec<Vec<u32>> = Vec::new();
        let mut frontier: Vec<usize> = Vec::new();
        for start in 0..n {
            if visited[start] {
                continue;
            }
            visited[start] = true;
            let mut force = vec![hostiles[start].0];
            frontier.clear();
            frontier.push(start);
            while let Some(fi) = frontier.pop() {
                let from_pos = hostiles[fi].1;
                for j in 0..n {
                    if !visited[j] && g.wdist(from_pos, hostiles[j].1) <= FORCE_LINK {
                        visited[j] = true;
                        force.push(hostiles[j].0);
                        frontier.push(j);
                    }
                }
            }
            force.sort_unstable();
            forces.push(force);
        }
        forces
    }

    /// Every row of the board this turn, unranked.
    fn board_rows(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        visible: &crate::world::TileBits,
        pool: &[u32],
        screened_capital: Option<u32>,
    ) -> Vec<Objective> {
        let mut rows: Vec<Objective> = Vec::new();
        let lane = lane_district(plan.strategy);
        let our_cities: Vec<(u32, Pos)> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| (cid, g.cities[&cid].pos))
            .collect();
        let arena = g.is_arena();
        let turn = g.turn;
        let BoardHostiles {
            visible: visible_hostiles,
            observed: observed_hostiles,
        } = self.collect_board_hostiles(g, pid, visible);
        let early_defence = self.capital_keeps_its_defender_2 || self.capital_keeps_its_defender_3;
        let early_city_ids: Vec<u32> = if early_defence {
            early_cities(g, pid)
        } else {
            Vec::new()
        };

        // Defend and Relieve: every city under pressure.
        let mut defended: BTreeSet<u32> = BTreeSet::new();
        // `duel-capital-keeps-the-guard`: in a duel our original capital
        // keeps its row every turn. `None` with the gene off.
        let duel_guard = self.duel_capital_guard(g, pid);
        for (cid, pos) in &our_cities {
            let city = &g.cities[cid];
            let sample = CityHealthReading {
                turn,
                center: city.hp.max(0),
                walls: city.wall_hp.max(0),
                native_wall_capacity: if self.city_under_fire_ranks_first {
                    g.observed_city_max_wall_hp.get(cid).copied()
                } else {
                    None
                },
            };
            let health = sample.combined();
            let rate = self
                .objective_board_state
                .city_health
                .get(cid)
                .map_or(0.0, |prior| sample.damage_since(*prior));
            if rate > 0.0 {
                self.objective_board_state.damage_rate.insert(*cid, rate);
            } else if city.last_attacked == 0 || turn.saturating_sub(city.last_attacked) > 3 {
                self.objective_board_state.damage_rate.remove(cid);
            }
            self.objective_board_state.city_health.insert(*cid, sample);
            let danger = self.city_pressure_with_belief_from_hostiles(
                g,
                pid,
                *cid,
                visible,
                &visible_hostiles,
            );
            let has_contact = observed_hostiles
                .iter()
                .any(|h| g.wdist(h.pos, *pos) <= CAPITAL_DEFENSE_CONTACT);
            // `capital-defense-holds`: a damaged city with a hostile beside it
            // keeps its row through the pressure gate, and a capital we hold
            // with a hostile beside it, damaged or pressed, is an urgent
            // Defend. Damage counts the walls: a walled city keeps its hit
            // points whole until they fall. All three read false when off.
            let adjacent_contact = self.capital_defense_holds && has_contact;
            let damaged_raw =
                city.hp < super::CITY_MAX_HP || city.wall_hp < g.city_max_wall_hp(city);
            let damaged = self.capital_defense_holds && damaged_raw;
            let contact = adjacent_contact
                || (damaged && self.native_recovery_capital_contact(g, pid, plan, *cid, visible));
            // `city-under-fire-ranks-first`: a city losing health with a
            // hostile beside it keeps its row through the pressure gate. Off,
            // `under_fire` reads false.
            let under_fire = self.city_under_fire_ranks_first
                && damaged_raw
                && has_contact
                && self
                    .objective_board_state
                    .damage_rate
                    .get(cid)
                    .is_some_and(|r| *r > 0.0);
            let breached_capital = Self::native_breached_capital_has_taker(g, pid, *cid);
            // `capital-keeps-its-defender-2`: an early city with a hostile
            // soldier in relief range has its row before the pressure gate.
            let early = early_defence && early_city_ids.contains(cid);
            let mut cached_hostile_near: Option<f64> = None;
            let mut hostile_near = || -> f64 {
                *cached_hostile_near.get_or_insert_with(|| {
                    let seen: f64 = observed_hostiles
                        .iter()
                        .filter(|h| g.wdist(h.pos, *pos) <= THREAT_RELIEF_RADIUS)
                        .map(|h| h.strength)
                        .sum();
                    let remembered = if self.belief_pressure {
                        self.belief.remembered_hidden_military_threat(
                            g,
                            pid,
                            *pos,
                            THREAT_RELIEF_RADIUS,
                            BELIEF_PRESSURE_HORIZON,
                        )
                    } else {
                        0.0
                    };
                    seen + remembered
                })
            };
            let early_threat = early && hostile_near() > 0.0;
            // `capital-keeps-its-defender-3`: a stronger major's soldier
            // parked within SURPRISE_TILES of an early city at peace.
            let surprise = if early && self.capital_keeps_its_defender_3 {
                self.surprise_strength_near(g, pid, *pos)
            } else {
                (0.0, 0.0)
            };
            let early_threat = early_threat || surprise.0 > 0.0;
            let capital_screen = screened_capital == Some(*cid);
            let guarded = duel_guard == Some(*cid);
            if danger < BASTION_PRESSURE
                && !(contact && damaged)
                && !under_fire
                && !early_threat
                && !capital_screen
                && !breached_capital
                && !guarded
            {
                continue;
            }
            let capital_under_attack =
                city.is_capital && contact && (damaged || danger >= BASTION_PRESSURE);
            defended.insert(*cid);
            // `capital-keeps-its-defender-3`: the parked strength counts.
            let hostile = hostile_near() + surprise.1;
            // `capital-defense-holds`: a damaged city answers for only the
            // share of its strength its hit points still hold. Bogota at 20
            // of 200 subtracted its full strength and asked for 24, two
            // bodies, where at turns 38-39 it had asked for 50-56.
            let own_strength = if damaged {
                g.city_strength(*cid) * f64::from(city.hp.max(0)) / f64::from(super::CITY_MAX_HP)
            } else {
                g.city_strength(*cid)
            };
            let need = ForceNeed {
                strength: (hostile * DEFEND_MARGIN - own_strength).max(0.0),
                melee: 1,
                ranged: usize::from(guarded),
                siege: 0,
                bodies: if guarded {
                    Self::duel_capital_guard_bodies(pool.len())
                } else {
                    0
                },
            };
            let deadline = match self.objective_board_state.damage_rate.get(cid) {
                Some(rate) if *rate > 0.0 => {
                    // `city-under-fire-ranks-first`: a city that falls before
                    // our next turn is due in one turn, not two. Live Emperor
                    // civvis-20261014T204453Z t51-52: Guayaquil at 32 and 20
                    // of 200 read deadline 2, the same as Bogota untouched.
                    let floor = if under_fire { 1 } else { DEFEND_DEADLINE_FLOOR };
                    ((f64::from(health) / rate).ceil() as u32).max(floor)
                }
                _ => {
                    // Not yet hit: the turns the nearest hostile needs to
                    // reach the city, never under the floor.
                    let nearest = observed_hostiles
                        .iter()
                        .map(|h| g.wdist(h.pos, *pos))
                        .filter(|distance| *distance <= THREAT_RELIEF_RADIUS)
                        .min();
                    nearest
                        .map(|distance| {
                            ((f64::from(distance) / 2.0).ceil() as u32).max(DEFEND_DEADLINE_FLOOR)
                        })
                        .unwrap_or(THREAT_RELIEF_RADIUS as u32)
                }
            };
            let deadline = if capital_screen {
                deadline.min(2)
            } else {
                deadline
            };
            // A capture attempt can end the game on the next enemy turn
            // even when the recorded bombardment trend just slowed down.
            let deadline = if breached_capital { 1 } else { deadline };
            let value = city_value(g, *cid, lane).max(POP_VALUE);
            rows.push(Objective {
                kind: ObjectiveKind::Defend,
                key: ObjectiveKey::Defend(*cid),
                at: *pos,
                value,
                requirement: need,
                deadline: Some(deadline),
                state: RowState::Open,
                depends_on: None,
                land: true,
                sea: false,
                label: city.name.clone(),
                urgent: breached_capital
                    || capital_under_attack
                    || under_fire
                    || capital_screen
                    || self.first_capital_defense_is_urgent(g, pid, *cid, plan),
            });
            // Relieve: what the units within reach cannot supply.
            let local: f64 = pool
                .iter()
                .filter(|uid| g.wdist(g.units[uid].pos, *pos) <= THREAT_RELIEF_RADIUS)
                .map(|uid| UnitFacts::of(g, *uid).strength)
                .sum();
            let relief = need.strength - local;
            if relief > 0.0 {
                rows.push(Objective {
                    kind: ObjectiveKind::Relieve,
                    key: ObjectiveKey::Relieve(*cid),
                    at: *pos,
                    value,
                    requirement: ForceNeed {
                        strength: relief,
                        melee: 0,
                        ranged: 0,
                        siege: 0,
                        bodies: 0,
                    },
                    deadline: Some(deadline),
                    state: RowState::Open,
                    depends_on: Some(ObjectiveKey::Defend(*cid)),
                    land: true,
                    sea: false,
                    label: city.name.clone(),
                    urgent: false,
                });
            }
        }

        // Siege: the plan's target city and the campaign's cities, in order,
        // while their owner is at war with us; the arena's flag.
        let mut siege_cities: Vec<u32> = Vec::new();
        if let Some(target) = plan.target_city {
            // `city-campaign-3`: one objective per war, and none in a war
            // that reads no-go. `false` with the gene off. See
            // `advanced/city_campaign.rs`.
            if self.campaign_withholds_the_siege(g, pid, target) {
                think!(self.journal(), Military, Detail,
                "No Siege row on {}", g.cities[&target].name;
                "city-campaign-3: {} — the army holds rather than walk into the walls a unit at a time",
                if self.campaign.as_ref().is_some_and(|campaign| campaign.target == g.cities[&target].owner) {
                    "the campaign takes another city of theirs first, everything at once"
                } else {
                    "no city of theirs is one the field army can take and hold"
                });
            } else {
                siege_cities.push(target);
            }
        }
        if self.city_campaign_stands(g, pid) {
            if let Some(campaign) = self.campaign.as_ref() {
                for cid in &campaign.cities {
                    if !siege_cities.contains(cid) {
                        siege_cities.push(*cid);
                    }
                }
            }
        }
        if arena {
            // An arena poses at most a city or two, and the fight is over it.
            let mut theirs: Vec<u32> = g
                .cities
                .values()
                .filter(|city| city.owner != pid && g.is_at_war(pid, city.owner))
                .map(|city| city.id)
                .collect();
            theirs.sort_unstable();
            for cid in theirs {
                if !siege_cities.contains(&cid) {
                    siege_cities.push(cid);
                }
            }
        }
        // `siege-goes-on-the-forecast`: Siege rows rank by value x P /
        // expected turns, read with the board's pool. The cities are put in
        // that order first, since each Siege row depends on the one before
        // it. Empty with the gene off. See `advanced/assault_forecast.rs`.
        let mut siege_rates: BTreeMap<u32, f64> = BTreeMap::new();
        if self.siege_goes_on_the_forecast && !arena {
            for cid in &siege_cities {
                if let Some(rate) = self.forecast_siege_rate(g, pid, *cid, pool) {
                    siege_rates.insert(*cid, rate);
                }
            }
            let weight = |cid: &u32| {
                siege_rates
                    .get(cid)
                    .map_or(0.0, |rate| city_value(g, *cid, lane).max(POP_VALUE) * rate)
            };
            siege_cities.sort_by_shared(|a, b| weight(b).total_cmp(&weight(a)));
            if !siege_rates.is_empty() {
                let read: Vec<String> = siege_cities
                    .iter()
                    .filter_map(|cid| {
                        let rate = siege_rates.get(cid)?;
                        Some(format!(
                            "{} {:.2} a turn x {:.0}",
                            g.cities[cid].name,
                            rate,
                            city_value(g, *cid, lane).max(POP_VALUE)
                        ))
                    })
                    .collect();
                think!(self.journal(), Military, Detail,
                    "Siege rows rank on the forecast";
                    "siege-goes-on-the-forecast: captures a turn x value: {}", read.join(", "));
            }
        }
        let mut previous_siege: Option<ObjectiveKey> = None;
        // `siege-at-the-walls-dies-first`: while a gun or a taker stands at
        // our walls, outside a Conquest plan, no Siege row is raised and the
        // army stays to kill it. False with the gene off. See
        // `advanced/siege_at_the_walls_dies_first.rs`.
        let walls_hold = self.siege_at_the_walls_dies_first
            && !arena
            && plan.strategy != GrandStrategy::Conquest
            && g.units.values().any(|unit| {
                self.observed(g, pid, visible, unit)
                    && self.wall_threat_scale(g, pid, unit.id) > 0.0
            });
        if walls_hold && !siege_cities.is_empty() {
            think!(self.journal(), Military, Decision,
                "Siege rows stand down: a gun or a taker stands at our walls";
                "siege-at-the-walls-dies-first: {} Siege row(s) held while it lives; the army stays home",
                siege_cities.len());
        }
        // `recovery-holds-the-muster`: under Recovery (or within a few turns
        // of it) a siege the train has not invested raises no row. False
        // with the gene off. See `advanced/recovery_holds_the_muster.rs`.
        let recovery_hold = self.recovery_muster_held(g, plan);
        if recovery_hold && !walls_hold {
            let held: Vec<String> = siege_cities
                .iter()
                .filter(|cid| self.recovery_holds_the_siege(g, **cid))
                .filter_map(|cid| g.cities.get(cid))
                .filter(|city| city.owner != pid && g.is_at_war(pid, city.owner))
                .map(|city| city.name.clone())
                .collect();
            if !held.is_empty() {
                think!(self.journal(), Military, Decision,
                    "Siege rows stand down: losing ground at home";
                    "recovery-holds-the-muster: no muster for {} while the plan reads Recovery; the army stays home",
                    held.join(", "));
            }
        }
        // `outclassed-siege-stands-down`: cities whose Siege row is left out
        // this assessment. They still cover their neighbourhood against
        // Destroy rows below. Empty with the gene off.
        let mut stood_down: Vec<Pos> = Vec::new();
        for cid in siege_cities {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if city.owner == pid || !g.is_at_war(pid, city.owner) {
                continue;
            }
            let city_pos = city.pos;
            if walls_hold {
                stood_down.push(city_pos);
                continue;
            }
            if recovery_hold && self.recovery_holds_the_siege(g, cid) {
                stood_down.push(city_pos);
                continue;
            }
            if self.siege_stands_down(g, pid, cid, pool) {
                stood_down.push(city_pos);
                continue;
            }
            // `siege-goes-on-the-forecast`: a hopeless siege stands down the
            // same way. False with the gene off.
            if self.forecast_stood_down_at(g, city_pos) {
                stood_down.push(city_pos);
                continue;
            }
            // `futile-siege-stands-down`: a staging siege that takes nothing
            // off an outmatching owner's city. False with the gene off.
            if self.futile_siege_stood_down(g, pid, cid) {
                stood_down.push(city_pos);
                continue;
            }
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let state = if self.siege_train {
                match self.sieges.get(&cid).map(|siege| siege.stage) {
                    Some(SiegeStage::Stage) => RowState::Staging,
                    Some(SiegeStage::Invest) => RowState::Investing,
                    Some(SiegeStage::Reduce) => RowState::Reducing,
                    Some(SiegeStage::Take) => RowState::Taking,
                    Some(SiegeStage::Hold) => RowState::Held,
                    None => RowState::Open,
                }
            } else {
                RowState::Open
            };
            let key = ObjectiveKey::Siege(cid);
            let mut requirement = self.siege_requirement(g, pid, cid);
            // `breakers-match-the-walls`: the campaign target's walls ask the
            // guns that breach and take it at our best gun's blow.
            if self.breakers_match_the_walls && plan.target_city == Some(cid) {
                requirement.siege = self.breakers_match_the_row(g, pid, cid, requirement.siege);
            }
            // `siege-goes-on-the-forecast`: a row whose score is value x P /
            // expected turns (`score` divides by `NO_DEADLINE_HORIZON`).
            let value = city_value(g, cid, lane).max(POP_VALUE);
            let value = siege_rates
                .get(&cid)
                .map_or(value, |rate| value * rate * NO_DEADLINE_HORIZON);
            rows.push(Objective {
                kind: ObjectiveKind::Siege,
                key,
                at: city.pos,
                value,
                requirement,
                deadline: None,
                state,
                depends_on: previous_siege,
                land: true,
                sea: BasicAi::city_is_coastal(g, cid),
                label: city.name.clone(),
                urgent: false,
            });
            previous_siege = Some(key);
        }
        if arena {
            let from = pool.first().map_or((0, 0), |uid| g.units[uid].pos);
            if let Some(flag) = g.arena_enemy_flag(pid, from) {
                rows.push(Objective {
                    kind: ObjectiveKind::Siege,
                    key: ObjectiveKey::Flag(flag),
                    at: flag,
                    value: 1_000.0,
                    requirement: ForceNeed {
                        strength: 0.0,
                        melee: 1,
                        ranged: 0,
                        siege: 0,
                        bodies: 0,
                    },
                    deadline: None,
                    state: RowState::Open,
                    depends_on: None,
                    land: true,
                    sea: false,
                    label: "the flag".to_string(),
                    urgent: false,
                });
            }
        }

        // Destroy: hostile forces in the field not covered by a Defend, and
        // not the defenders of a city under Siege — the campaign bill already
        // counts those.
        let siege_at: Vec<Pos> = rows
            .iter()
            .filter(|row| row.kind == ObjectiveKind::Siege)
            .map(|row| row.at)
            .chain(stood_down.iter().copied())
            .collect();
        // `raiders-holding-a-settler-are-hunted`: our Settlers in the field;
        // empty with the gene off. See `advanced/raiders_holding_a_settler.rs`.
        let field_settlers = self.settlers_in_the_field(g, pid);
        for force in self.hostile_forces_from_observed(
            g,
            pid,
            &our_cities,
            &field_settlers,
            &observed_hostiles,
        ) {
            let tiles: Vec<Pos> = force.iter().map(|uid| g.units[uid].pos).collect();
            let Some(at) = medoid(g, &tiles) else {
                continue;
            };
            let hostage =
                super::raiders_holding_a_settler::settler_hostage_value(g, &force, &field_settlers);
            // `taken-settler-is-retaken`: the civilians taken from us that a
            // body of the force stands on. Zero with the gene off. See
            // `advanced/taken_settler_is_retaken.rs`.
            let taken = self.taken_civilian_value_in(g, pid, &force);
            // A Defend force holds its city; it does not walk out to free a
            // Settler, so a nearby Defend row does not cover these raiders.
            let covered = hostage <= 0.0
                && taken <= 0.0
                && our_cities.iter().any(|(cid, pos)| {
                    defended.contains(cid) && g.wdist(*pos, at) <= THREAT_RELIEF_RADIUS
                })
                || siege_at
                    .iter()
                    .any(|pos| g.wdist(*pos, at) <= THREAT_RELIEF_RADIUS);
            if covered {
                continue;
            }
            if hostage > 0.0 {
                think!(self.journal(), Military, Detail,
                    "Raiders holding a settler are hunted";
                    "raiders-holding-a-settler-are-hunted: {} hostile(s) within {} tiles of a Settler \
                     of ours in the field; the Destroy row carries the Settler's {:.0}",
                    force.len(), super::raiders_holding_a_settler::SETTLER_HOLD_RADIUS, hostage; at);
            }
            if taken > 0.0 {
                think!(self.journal(), Military, Detail,
                    "The captor of our civilian is hunted";
                    "taken-settler-is-retaken: {} hostile(s) stand on a civilian taken from us; \
                     the Destroy row carries its {:.0}",
                    force.len(), taken; at);
            }
            let strength: f64 = force
                .iter()
                .map(|uid| {
                    effective_strength(g.unit_strength(&g.units[uid], true), g.units[uid].hp)
                })
                .sum();
            let value: f64 =
                force.iter().map(|uid| unit_value(g, *uid)).sum::<f64>() + hostage + taken;
            let naval = force.iter().any(|uid| BasicAi::waterborne(g, *uid));
            let land = force.iter().any(|uid| !BasicAi::waterborne(g, *uid));
            let kind = &g.units[&force[0]].kind;
            // A body in the field falls due when the nearest unit of ours can
            // reach it: the nearer body ranks first at equal value, as the
            // central position asks, and a farther one outranks it only by
            // being worth proportionally more.
            let reach = pool
                .iter()
                .map(|uid| UnitFacts::of(g, *uid).travel_turns(g, at, 1))
                .min()
                .unwrap_or(1)
                .max(1);
            rows.push(Objective {
                kind: ObjectiveKind::Destroy,
                key: ObjectiveKey::Destroy(force[0]),
                at,
                value: value.max(1.0),
                requirement: ForceNeed {
                    strength: strength * DESTROY_MARGIN,
                    melee: 1,
                    ranged: 0,
                    siege: 0,
                    bodies: 0,
                },
                deadline: Some(reach),
                state: RowState::Open,
                depends_on: None,
                land: land || !naval,
                sea: naval,
                label: format!("{} of {}", force.len(), crate::reasoning::plain(kind)),
                urgent: false,
            });
        }

        // ClearCamp: camps within reach of a city, early.
        // `home-war-calls-off-the-camp`: no camp is chased while a major's
        // army stands at a city whose Defend row is short. `false` with the
        // gene off. See `advanced/home_war_calls_off_the_camp.rs`.
        let home_war = self.home_war_calls_off_the_camps(g, pid, &rows, visible);
        if !arena && !home_war && turn < g.standard_duration(CAMP_TURN_LIMIT) {
            // `camps-close-the-age`: a seat a camp or two short of a Normal
            // Age raises every ClearCamp row, asks two bodies of each, and
            // dates them to the era's end. See `advanced/camps_close_the_age.rs`.
            let camp_age = self.camp_age_short(g, pid).is_some();
            // `camps-close-the-age-2`: the party brings a shooter and a wider
            // margin.
            let camp_age_armed =
                camp_age && (self.camps_close_the_age_2 || self.camps_close_the_age_3);
            let camp_age_deadline = camp_age.then(|| self.camp_age_deadline(g)).flatten();
            for camp in g.barb_camps.keys() {
                let home = our_cities
                    .iter()
                    .any(|(_, pos)| g.wdist(*pos, *camp) <= CAMP_RADIUS);
                if !home || self.base.camp_is_a_neighbours_problem(g, pid, *camp) {
                    continue;
                }
                // `camp-stall-goes-home`: a party that stood beside this camp
                // three turns without a blow has gone home for ten. `false`
                // with the gene off. See `advanced/camp_stall_goes_home.rs`.
                if self.camp_stall_closes_the_row(g, *camp) {
                    continue;
                }
                let guard = g
                    .unit_ids_at(*camp)
                    .iter()
                    .filter(|uid| {
                        let unit = &g.units[uid];
                        Some(unit.owner) == g.barb_pid
                            && g.rules.units[unit.kind].class == "military"
                    })
                    .max_by(|a, b| {
                        let power = |uid: &u32| {
                            effective_strength(
                                g.unit_strength(&g.units[uid], true),
                                g.units[uid].hp,
                            )
                        };
                        power(a).total_cmp(&power(b)).then_with(|| b.cmp(a))
                    })
                    .copied();
                let (guard_strength, guard_cost) = guard.map_or((0.0, 0.0), |uid| {
                    (
                        effective_strength(g.unit_strength(&g.units[&uid], true), g.units[&uid].hp),
                        g.rules.units[g.units[&uid].kind].cost,
                    )
                });
                let near = our_cities
                    .iter()
                    .any(|(_, pos)| g.wdist(*pos, *camp) <= CAMP_NEAR_RADIUS);
                let guard_strength = if near && guard.is_none() {
                    CAMP_UNSEEN_GUARD_STRENGTH
                } else {
                    guard_strength
                };
                let bodies = if near { CAMP_NEAR_BODIES } else { 0 };
                // `camps-close-the-age-3`: a near camp is raised and armed in
                // any era, while its guard is small.
                let near_clear = self.camps_close_the_age_3 && near;
                let camp_age = camp_age || near_clear;
                let camp_age_armed = camp_age_armed || near_clear;
                rows.push(Objective {
                    kind: ObjectiveKind::ClearCamp,
                    key: ObjectiveKey::Camp(*camp),
                    at: *camp,
                    value: CAMP_VALUE
                        + guard_cost
                        + if camp_age {
                            super::camps_close_the_age::CAMP_AGE_PREMIUM
                        } else {
                            0.0
                        },
                    requirement: ForceNeed {
                        strength: guard_strength
                            * CAMP_MARGIN
                            * if camp_age_armed {
                                super::camps_close_the_age::CAMP_AGE_MARGIN
                            } else {
                                1.0
                            },
                        melee: 1,
                        ranged: if camp_age_armed {
                            super::camps_close_the_age::CAMP_AGE_SHOOTERS
                        } else {
                            0
                        },
                        siege: 0,
                        bodies: if camp_age {
                            bodies.max(super::camps_close_the_age::CAMP_AGE_BODIES)
                        } else {
                            bodies
                        },
                    },
                    deadline: camp_age_deadline,
                    state: RowState::Open,
                    depends_on: None,
                    land: true,
                    sea: false,
                    label: format!("camp at {camp:?}"),
                    urgent: false,
                });
            }
        }

        // Escort: every settler and builder outside our borders.
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let settler = unit.kind == "settler";
            if !(settler || unit.kind == "builder") || inside_borders(g, pid, unit.pos) {
                continue;
            }
            let cost = g.rules.units[unit.kind].cost;
            let value = if settler {
                cost + SETTLER_PREMIUM
            } else {
                cost
            };
            let remembered =
                self.hostile_strength_near(g, pid, unit.pos, THREAT_RELIEF_RADIUS, visible) > 0.0;
            let nearest =
                self.nearest_barbarian_distance(g, pid, unit.pos, THREAT_RELIEF_RADIUS + 2);
            let deadline =
                (nearest < i32::MAX).then(|| ((f64::from(nearest) / 2.0).ceil() as u32).max(1));
            // A guard already bound to the settler serves the row.
            let guarded = g.player_unit_ids(pid).into_iter().any(|guard| {
                g.units[&guard].linked_to == Some(uid)
                    && g.rules.units[g.units[&guard].kind].class == "military"
            });
            let embarked = g.is_embarked(unit);
            rows.push(Objective {
                kind: ObjectiveKind::Escort,
                key: ObjectiveKey::Escort(uid),
                at: unit.pos,
                value,
                requirement: ForceNeed {
                    strength: 0.0,
                    melee: usize::from(!guarded),
                    ranged: usize::from(remembered),
                    siege: 0,
                    bodies: 0,
                },
                deadline,
                state: RowState::Open,
                depends_on: None,
                land: !embarked,
                sea: embarked,
                label: crate::reasoning::plain(&unit.kind),
                urgent: false,
            });
        }

        // Deter: the strongest bordering major, while we are the weaker.
        if !arena {
            if let Some((_, contact)) = self.deter_target(g, pid, &our_cities) {
                if let Some(city) = g.cities.get(&contact) {
                    rows.push(Objective {
                        kind: ObjectiveKind::Deter,
                        key: ObjectiveKey::Deter(contact),
                        at: city.pos,
                        value: DETER_SHARE * city_value(g, contact, lane).max(POP_VALUE),
                        requirement: ForceNeed::default(),
                        deadline: None,
                        state: RowState::Open,
                        depends_on: None,
                        land: true,
                        sea: false,
                        label: city.name.clone(),
                        urgent: false,
                    });
                }
            }
        }

        // Recon: unexplored sectors near home that no scout holds.
        if !arena && !our_cities.is_empty() {
            let scouts: Vec<Pos> = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| BasicAi::unit_doctrine(g, *uid) == UnitDoctrine::Recon)
                .map(|uid| g.units[&uid].pos)
                .collect();
            let explored = &g.players[pid].explored;
            let scout_value = g.rules.units.get("scout").map_or(30.0, |spec| spec.cost);
            let columns = (g.map.width + SECTOR - 1) / SECTOR;
            let mut sectors: Vec<(i32, u32, Pos)> = Vec::new();
            for row in 0..(g.map.height + SECTOR - 1) / SECTOR {
                for column in 0..columns {
                    let centre = crate::hex::offset_to_axial(
                        (column * SECTOR + SECTOR / 2).min(g.map.width - 1),
                        (row * SECTOR + SECTOR / 2).min(g.map.height - 1),
                    );
                    let home = our_cities
                        .iter()
                        .map(|(_, pos)| g.wdist(*pos, centre))
                        .min()
                        .unwrap_or(i32::MAX);
                    if home > RECON_REACH {
                        continue;
                    }
                    if scouts
                        .iter()
                        .any(|pos| g.wdist(*pos, centre) <= RECON_HOLD_RADIUS)
                    {
                        continue;
                    }
                    let mut tiles = 0usize;
                    let mut land = 0usize;
                    let mut seen = 0usize;
                    for r in row * SECTOR..((row + 1) * SECTOR).min(g.map.height) {
                        for c in column * SECTOR..((column + 1) * SECTOR).min(g.map.width) {
                            let pos = crate::hex::offset_to_axial(c, r);
                            let Some(tile) = g.map.get(pos) else {
                                continue;
                            };
                            tiles += 1;
                            if !g.rules.is_water(tile) {
                                land += 1;
                            }
                            if explored.contains(&pos) {
                                seen += 1;
                            }
                        }
                    }
                    if tiles == 0 || land * 3 < tiles {
                        continue;
                    }
                    if seen as f64 >= SECTOR_EXPLORED_SHARE * tiles as f64 {
                        continue;
                    }
                    sectors.push((home, (row * columns + column) as u32, centre));
                }
            }
            sectors.sort_unstable();
            for (_, index, centre) in sectors.into_iter().take(RECON_ROWS_MAX) {
                rows.push(Objective {
                    kind: ObjectiveKind::Recon,
                    key: ObjectiveKey::Recon(index),
                    at: centre,
                    value: scout_value,
                    requirement: ForceNeed {
                        strength: 0.0,
                        melee: 0,
                        ranged: 0,
                        siege: 0,
                        bodies: 1,
                    },
                    deadline: None,
                    state: RowState::Open,
                    depends_on: None,
                    land: true,
                    sea: false,
                    label: format!("sector {index}"),
                    urgent: false,
                });
            }
        }
        // `find-the-capital`: the hunt for an unseen rival capital a
        // Domination plan needs, once that rival's ground is open to us;
        // `denial-charts-the-racer`: the same hunt in the leading Science
        // rival's ground for its unseen cities.
        if (self.find_the_capital
            || self.denial_charts_the_racer
            || self.duel_scout_charts_the_rival)
            && !arena
        {
            if let Some(row) = self.find_capital_row(g, pid) {
                if let ObjectiveKey::SpotCapital(_, spotter) = row.key {
                    think!(self.journal(), Military, Detail,
                        "Regaining {}", row.label;
                        "the last known capital is in fog; unit #{spotter} can reach a lookout at {:?}", row.at; row.at);
                } else {
                    think!(self.journal(), Military, Detail,
                        "Hunting {}", row.label;
                        "Domination needs that original capital, or the Science racer's cities, and they have never been seen; the nearest fog in the middle of their known ground is at {:?}", row.at; row.at);
                }
                rows.push(row);
            }
        }
        rows
    }

    /// `city-under-fire-ranks-first`: every Defend row of a city under fire
    /// (see [`Self::city_under_fire`]) ahead of every other row, keeping the
    /// ranked order within each group. The shipped order is value over
    /// deadline, and both a quiet city's reach deadline and a burning city's
    /// health deadline floor at two turns, so the larger city always won:
    /// live Emperor civvis-20261014T204453Z t48-52, Defend Guayaquil (value
    /// 160, the only city hit, 200 to 20 health) ranked under Defend Bogota
    /// (463, untouched, no hostile within four) and Defend Quito (295), drew
    /// no force or one body, and Guayaquil fell to Cardiff at t52 and was
    /// razed. In 170 live runs from 10-13, 78 of 201 cities lost had their
    /// Defend row under a manned row of an undamaged city in the last three
    /// boards. Moving a Defend up keeps its Relieve after it and every urgent
    /// defense above offense, so the dependency and urgency rules still hold.
    fn city_under_fire_first(
        &mut self,
        g: &Game,
        pid: usize,
        visible: &crate::world::TileBits,
        rows: &mut Vec<Objective>,
    ) {
        let burning: BTreeSet<ObjectiveKey> = rows
            .iter()
            .filter_map(|row| match row.key {
                ObjectiveKey::Defend(cid) if self.city_under_fire(g, pid, cid, visible) => {
                    Some(row.key)
                }
                _ => None,
            })
            .collect();
        if burning.is_empty() {
            return;
        }
        let passed: Vec<String> = rows
            .iter()
            .take_while(|row| !burning.contains(&row.key))
            .filter(|row| row.kind == ObjectiveKind::Defend)
            .map(|row| row.label.clone())
            .collect();
        Self::rows_first(rows, &burning);
        if passed.is_empty() {
            return;
        }
        for row in rows.iter().filter(|row| burning.contains(&row.key)) {
            let ObjectiveKey::Defend(cid) = row.key else {
                continue;
            };
            let city = &g.cities[&cid];
            let rate = self
                .objective_board_state
                .damage_rate
                .get(&cid)
                .copied()
                .unwrap_or(0.0);
            think!(self.journal(), Military, Decision,
                "{} is under fire: its defense ranks first", row.label;
                "city-under-fire-ranks-first: {} of {} health and {} of {} walls, losing {:.0} a turn with a hostile within {}; ahead of Defend {}",
                city.hp.max(0), super::CITY_MAX_HP, city.wall_hp.max(0), g.city_max_wall_hp(city),
                rate, CAPITAL_DEFENSE_CONTACT, passed.join(", "));
        }
    }

    /// `capital-keeps-its-defender`: our capital's Defend row, when the board
    /// has one, becomes urgent and ranks first. Live Lv 7 Immortal Standard
    /// 11-04: in 4 of the 5 capitals lost before turn 100 the capital held no
    /// soldier of ours within a tile for the 1-4 turns before it fell, while
    /// its Defend row stood on the board unserved behind a secondary city
    /// under fire, a settler's Escort and a Recon (190341Z t44: "Defend
    /// Bogota, value 60, need 76, no force"). Urgency alone holds back only
    /// offensive rows, and the allocation serves rows in rank order, so the
    /// row must lead. Its Relieve follows it as before (a dependency). With
    /// the gene off nothing is read.
    pub(super) fn capital_defend_first(&mut self, g: &Game, pid: usize, rows: &mut Vec<Objective>) {
        let Some(index) = rows.iter().position(|row| match row.key {
            ObjectiveKey::Defend(cid) => g
                .cities
                .get(&cid)
                .is_some_and(|city| city.owner == pid && city.is_capital),
            _ => false,
        }) else {
            return;
        };
        rows[index].urgent = true;
        if index == 0 {
            return;
        }
        let passed: Vec<String> = rows[..index]
            .iter()
            .map(|row| format!("{} {}", row.kind.as_str(), row.label))
            .collect();
        let row = rows.remove(index);
        let label = row.label.clone();
        rows.insert(0, row);
        think!(self.journal(), Military, Decision,
            "{} keeps its defender: the capital's defense ranks first", label;
            "capital-keeps-its-defender: ahead of {}", passed.join(", "));
    }

    /// `capital-keeps-its-defender-2`: the Defend rows of the first
    /// [`EARLY_CITIES`] cities we founded go ahead of every other row,
    /// urgent, ordered among themselves by risk — the visible hostile
    /// strength in relief range over the city's own strength at its health,
    /// highest first. Version one put the capital first and, at Deity under
    /// the early_city_lost restart, stripped the second and third cities
    /// that then fell while the capital never did.
    pub(super) fn early_cities_defend_first(
        &mut self,
        g: &Game,
        pid: usize,
        visible: &crate::world::TileBits,
        rows: &mut Vec<Objective>,
    ) {
        let early = early_cities(g, pid);
        let mut lead: Vec<(f64, Objective)> = Vec::new();
        let mut rest: Vec<Objective> = Vec::new();
        for row in std::mem::take(rows) {
            match row.key {
                ObjectiveKey::Defend(cid) if early.contains(&cid) => {
                    let city = &g.cities[&cid];
                    let health = f64::from(city.hp.max(1)) / f64::from(super::CITY_MAX_HP);
                    let own = (g.city_strength(cid) * health).max(1.0);
                    let surprise = if self.capital_keeps_its_defender_3 {
                        self.surprise_strength_near(g, pid, city.pos).1
                    } else {
                        0.0
                    };
                    let hostile =
                        self.hostile_strength_near(g, pid, city.pos, THREAT_RELIEF_RADIUS, visible)
                            + surprise;
                    lead.push((hostile / own, row));
                }
                _ => rest.push(row),
            }
        }
        if lead.is_empty() {
            *rows = rest;
            return;
        }
        lead.sort_by_shared(|(a, row_a), (b, row_b)| {
            b.total_cmp(a).then_with(|| row_a.key.cmp(&row_b.key))
        });
        let order: Vec<String> = lead
            .iter()
            .map(|(risk, row)| format!("{} {risk:.2}", row.label))
            .collect();
        for (_, row) in &mut lead {
            row.urgent = true;
        }
        *rows = lead.into_iter().map(|(_, row)| row).chain(rest).collect();
        think!(self.journal(), Military, Decision,
            "The early cities' defense ranks first: {}", order.join(", ");
            "capital-keeps-its-defender-2: risk = hostile strength in relief range over the city's own at its health; losing any of the first {EARLY_CITIES} cities ends the game");
    }

    /// `capital-keeps-its-defender-3`: the visible soldiers of stronger
    /// majors we are at peace with near `at` — `(within SURPRISE_TILES,
    /// within THREAT_RELIEF_RADIUS)`, each as its effective strength. The
    /// first reading gates an early city's Defend row; the second enters the
    /// row's need and the early cities' risk. A major already at war with
    /// us is the at-war reading's, not this one's.
    pub(super) fn surprise_strength_near(&self, g: &Game, pid: usize, at: Pos) -> (f64, f64) {
        let mut close = 0.0;
        let mut relief = 0.0;
        // `four-faces-bars-the-surprise`: the same list with the gene off.
        for uid in self.base.surprise_soldiers(g, pid) {
            let unit = &g.units[&uid];
            if g.is_at_war(pid, unit.owner) {
                continue;
            }
            let distance = g.wdist(unit.pos, at);
            let strength = effective_strength(g.unit_strength(unit, false), unit.hp);
            if distance <= SURPRISE_TILES {
                close += strength;
            }
            if distance <= THREAT_RELIEF_RADIUS {
                relief += strength;
            }
        }
        (close, relief)
    }

    /// `capital-keeps-its-defender-2`: a Defend force below
    /// [`DEFEND_HOLD_RATIO`] of the local hostile strength holds its city —
    /// city strength, walls and the city's strike — instead of engaging the
    /// threat in the field. Live Lv 8 Deity Korea (-af's trace): Defend
    /// forces engaged at local strength 0.06-0.25 outside the city in four
    /// early-city losses; 210549Z sent Yangsan's only unit five tiles out at
    /// 0.15 and 0.06, and the empty city fell at turn 27. A Relieve force
    /// still marches. Off on an arena (nothing stands still there).
    pub(super) fn defend_holds_when_outclassed(
        &self,
        arena: bool,
        kind: Option<ObjectiveKind>,
        local_strength_ratio: f64,
    ) -> bool {
        (self.capital_keeps_its_defender_2 || self.capital_keeps_its_defender_3)
            && !arena
            && kind == Some(ObjectiveKind::Defend)
            && local_strength_ratio < DEFEND_HOLD_RATIO
    }

    /// Keep the last local melee body of an early city's existing Defend
    /// force under version three. Urgency may move its surplus to another
    /// city, but not erase the melee floor of a lower-ranked defense.
    fn early_city_keeps_last_melee(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        force: &TaskForce,
        facts: &BTreeMap<u32, UnitFacts>,
    ) -> bool {
        if !self.capital_keeps_its_defender_3 || g.is_arena() || force.domain != ForceDomain::Land {
            return false;
        }
        let ObjectiveKey::Defend(cid) = force.objective_key else {
            return false;
        };
        if !early_cities(g, pid).contains(&cid) {
            return false;
        }
        let city = &g.cities[&cid];
        let local_melee = |id: &u32| {
            facts
                .get(id)
                .is_some_and(|unit| unit.melee && !unit.recon && g.wdist(unit.pos, city.pos) <= 1)
        };
        local_melee(&uid)
            && !force
                .units
                .iter()
                .any(|other| *other != uid && local_melee(other))
    }

    /// Move the rows keyed in `first` ahead of the rest, each group in its
    /// existing order.
    fn rows_first(rows: &mut Vec<Objective>, first: &BTreeSet<ObjectiveKey>) {
        let (mut lead, rest): (Vec<Objective>, Vec<Objective>) = std::mem::take(rows)
            .into_iter()
            .partition(|row| first.contains(&row.key));
        lead.extend(rest);
        *rows = lead;
    }

    /// Rank the rows: value over deadline, an urgent Defend above every
    /// offensive row, and no row above one it depends on.
    fn rank_rows(
        g: &Game,
        rows: &mut Vec<Objective>,
        pool: &[u32],
        facts: &BTreeMap<u32, UnitFacts>,
    ) {
        // A Defend is urgent when its deadline is inside the relief time of
        // the nearest body that is not already within reach of the city.
        for row in rows.iter_mut() {
            if row.kind != ObjectiveKind::Defend {
                continue;
            }
            let Some(deadline) = row.deadline else {
                continue;
            };
            let relief = pool
                .iter()
                .filter_map(|uid| facts.get(uid))
                .filter(|unit| g.wdist(unit.pos, row.at) > THREAT_RELIEF_RADIUS)
                .map(|unit| unit.travel_turns(g, row.at, THREAT_RELIEF_RADIUS))
                .min()
                .unwrap_or(u32::MAX);
            // `capital-defense-holds` marks a capital under attack urgent at
            // the row's creation; every other row is built not urgent.
            row.urgent = row.urgent || deadline <= relief;
        }
        Self::order_board_rows(rows);
    }

    fn order_board_rows(rows: &mut Vec<Objective>) {
        rows.sort_by_shared(|a, b| {
            b.score()
                .total_cmp(&a.score())
                .then_with(|| a.key.cmp(&b.key))
        });
        // Urgency holds back offense, not a more valuable or earlier-due
        // defense. Select the highest-scoring eligible row so the dependency
        // and urgent-defense constraints cannot make the comparator cyclic.
        let mut pending = std::mem::take(rows);
        while !pending.is_empty() {
            let urgent_defense = pending.iter().any(|row| row.urgent);
            let next = pending.iter().position(|row| {
                !(urgent_defense && row.kind.offensive())
                    && !row.depends_on.is_some_and(|dependency| {
                        pending.iter().any(|other| other.key == dependency)
                    })
            });
            // The generated board is acyclic. Preserve deterministic score
            // order if an invalid dependency cycle ever reaches this layer.
            rows.push(pending.remove(next.unwrap_or(0)));
        }
    }

    /// The board, once a turn: rows, rank, allocation, requisitions, the
    /// census and the journal line.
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
                if unit.siege && !self.siege_member_fit(g, *uid) {
                    unit.siege = false;
                }
            }
        }
        let robot_threatened_capital = self.native_duel_robot_pressure(g, pid, &visible);
        let siege_pair = self.native_capital_siege_pair(g, pid, &visible);
        let screened_capital = robot_threatened_capital.or(siege_pair);
        let mut rows = self.board_rows(g, pid, plan, &visible, &pool, screened_capital);
        Self::rank_rows(g, &mut rows, &pool, &facts);
        if self.city_under_fire_ranks_first {
            self.city_under_fire_first(g, pid, &visible, &mut rows);
        }
        // `capital-keeps-its-defender`: after every other reordering, so a
        // secondary city under fire ranks behind the capital.
        if self.capital_keeps_its_defender {
            self.capital_defend_first(g, pid, &mut rows);
        }
        // `capital-keeps-its-defender-2`: the early cities first, by risk.
        if self.capital_keeps_its_defender_2 || self.capital_keeps_its_defender_3 {
            self.early_cities_defend_first(g, pid, &visible, &mut rows);
        }
        // `safe-capital-yields-the-falling-city`: after the capital's
        // promotion, before the native screens (which still put a capital
        // they see threatened first). A no-op with the gene off.
        self.safe_capital_yields_the_falling_city(g, pid, &mut rows);
        self.native_duel_robot_screen_first(robot_threatened_capital, &mut rows);
        self.native_siege_pair_screen_first(siege_pair, &mut rows);
        // `duel-capital-keeps-the-guard`: last, so the duel's one deciding
        // city leads the board. A no-op with the gene off.
        let duel_guard = self.duel_capital_guard(g, pid);
        self.duel_capital_guard_first(g, pid, duel_guard, &mut rows);

        // Last turn's forces, less the dead and the departed.
        let pool_set: BTreeSet<u32> = pool.iter().copied().collect();
        let mut forces = std::mem::take(&mut self.objective_board_state.forces);
        let previous_key: BTreeMap<u32, ObjectiveKey> = forces
            .iter()
            .flat_map(|force| {
                force
                    .units
                    .iter()
                    .map(move |uid| (*uid, force.objective_key))
            })
            .collect();
        for force in &mut forces {
            force.units.retain(|uid| pool_set.contains(uid));
        }
        // `breakers-stay-with-the-siege`: see `breaker_rows_ask`. A gun last
        // turn's board sent elsewhere comes back to the pool for the siege.
        let breakers_stay = self.breakers_stay_with_the_siege && breaker_rows_ask(&rows);
        if breakers_stay {
            for force in &mut forces {
                if !matches!(
                    force.objective_key,
                    ObjectiveKey::Siege(_) | ObjectiveKey::Reserve
                ) {
                    force
                        .units
                        .retain(|uid| !facts.get(uid).is_some_and(|unit| unit.siege));
                }
            }
        }
        // Match forces to rows: by key, a Destroy by where it was aimed, the
        // Reserve always.
        let mut taken_rows: BTreeSet<(ObjectiveKey, bool)> = BTreeSet::new();
        let row_keys: BTreeSet<ObjectiveKey> = rows.iter().map(|row| row.key).collect();
        for force in &mut forces {
            if force.objective_key == ObjectiveKey::Reserve {
                continue;
            }
            if row_keys.contains(&force.objective_key)
                && taken_rows.insert((force.objective_key, force.domain == ForceDomain::Sea))
            {
                continue;
            }
            if let ObjectiveKey::Destroy(_) = force.objective_key {
                let rekey = rows
                    .iter()
                    .filter(|row| matches!(row.key, ObjectiveKey::Destroy(_)))
                    .filter(|row| {
                        !taken_rows.contains(&(row.key, force.domain == ForceDomain::Sea))
                    })
                    .filter(|row| g.wdist(row.at, force.aimed_at) <= DESTROY_REKEY_RADIUS)
                    .min_by_key(|row| (g.wdist(row.at, force.aimed_at), row.key))
                    .map(|row| row.key);
                if let Some(key) = rekey {
                    force.objective_key = key;
                    taken_rows.insert((key, force.domain == ForceDomain::Sea));
                    continue;
                }
            }
            // The row is gone: the force dissolves.
            force.units.clear();
        }
        forces.retain(|force| {
            !force.units.is_empty() || force.objective_key == ObjectiveKey::Reserve
        });

        // Allocation.
        let mut assignment: BTreeMap<u32, usize> = BTreeMap::new();
        for (index, force) in forces.iter().enumerate() {
            for uid in &force.units {
                assignment.insert(*uid, index);
            }
        }
        let row_rank: BTreeMap<ObjectiveKey, usize> = rows
            .iter()
            .enumerate()
            .map(|(rank, row)| (row.key, rank))
            .collect();
        let need_of = |key: ObjectiveKey, rows: &[Objective]| -> ForceNeed {
            rows.iter()
                .find(|row| row.key == key)
                .map_or(ForceNeed::default(), |row| row.requirement)
        };
        let have_of = |force: &TaskForce, facts: &BTreeMap<u32, UnitFacts>| -> ForceNeed {
            let mut have = ForceNeed::default();
            for uid in &force.units {
                if let Some(unit) = facts.get(uid) {
                    have.add(unit);
                }
            }
            have
        };
        let mut next_id = self.objective_board_state.next_force_id.max(1);
        for rank in 0..rows.len() {
            let row = rows[rank].clone();
            if row.kind == ObjectiveKind::Deter || row.requirement.is_zero() {
                continue;
            }
            for domain in [ForceDomain::Land, ForceDomain::Sea] {
                let eligible = match domain {
                    ForceDomain::Land => row.land,
                    ForceDomain::Sea => row.sea,
                };
                if !eligible {
                    continue;
                }
                let mut force_index = forces
                    .iter()
                    .position(|force| force.objective_key == row.key && force.domain == domain);
                let mut have = force_index.map_or(ForceNeed::default(), |index| {
                    have_of(&forces[index], &facts)
                });
                loop {
                    let unmet = row.requirement.unmet(&have);
                    if unmet.is_zero() {
                        break;
                    }
                    let stop = match row.kind {
                        ObjectiveKind::Defend | ObjectiveKind::Relieve => 2,
                        ObjectiveKind::Siege => 3,
                        _ => 1,
                    };
                    let mut best: Option<(f64, u32)> = None;
                    for uid in &pool {
                        let unit = &facts[uid];
                        if unit.domain != domain {
                            continue;
                        }
                        let named_spotter = match row.key {
                            ObjectiveKey::SpotCapital(_, spotter) if spotter != *uid => continue,
                            ObjectiveKey::SpotCapital(_, _) => true,
                            _ => false,
                        };
                        if row.kind == ObjectiveKind::Recon
                            && !unit.recon
                            && !named_spotter
                            // `find-the-capital`: a fast body may hunt it too.
                            && !(unit.mobile && matches!(row.key, ObjectiveKey::FindCapital(_)))
                            // `unseen-capital-is-unseen`: so may any land body
                            // but a siege gun. Replayed G090439Z t130 and
                            // G201550Z t170, the hunt rows for Cree's and
                            // Hungary's capitals read "no force" at war.
                            && !(self.unseen_capital_is_unseen
                                && !unit.siege
                                && matches!(row.key, ObjectiveKey::FindCapital(_)))
                        {
                            continue;
                        }
                        if unit.recon
                            && row.kind != ObjectiveKind::Recon
                            && ((row.requirement.strength > 0.0 && unit.strength < 15.0)
                                // `early-conquest-opening`: the opening's eyes
                                // take no fight at all. Live King
                                // 2026-10-03T081800Z: a "Destroy 1 of scout"
                                // row recruited our Scout at turns 5 and 28 --
                                // non-lethal swings that left it at 42 and 10
                                // health -- and no rival city was seen before
                                // turn 67, past the opening's deadline.
                                || self.early_conquest_opening)
                        {
                            // A scout is not a body for a fight.
                            continue;
                        }
                        // See `breaker_rows_ask`.
                        if breakers_stay && unit.siege && row.kind != ObjectiveKind::Siege {
                            continue;
                        }
                        let distance = g.wdist(unit.pos, row.at);
                        // See `SIEGE_MEMBER_STRIKE_REACH`.
                        if self.siege_force_keeps_its_members
                            && !row.urgent
                            && matches!(
                                row.kind,
                                ObjectiveKind::Destroy
                                    | ObjectiveKind::Escort
                                    | ObjectiveKind::ClearCamp
                            )
                            && distance > SIEGE_MEMBER_STRIKE_REACH
                            && assignment.get(uid).is_some_and(|current| {
                                matches!(forces[*current].objective_key, ObjectiveKey::Siege(_))
                            })
                        {
                            continue;
                        }
                        // `opening-force-keeps-its-members`: the same rule for
                        // the undeclared opening's strike force, which has no
                        // row of its own and gathers as the Reserve. Live King
                        // civvis-20261004T070716Z (game 49) had all six bodies
                        // by turn 30; a ClearCamp row and Destroy rows against
                        // raiders kept four at home, and Kyoto's opening
                        // released at turn 40 with two at the rally.
                        if !row.urgent
                            && matches!(
                                row.kind,
                                ObjectiveKind::Destroy
                                    | ObjectiveKind::Escort
                                    | ObjectiveKind::ClearCamp
                            )
                            && distance > SIEGE_MEMBER_STRIKE_REACH
                            // `edge-unit-takes-the-soft-city`: its mustering
                            // force too. `false` with that gene off.
                            && (self.conquest_force_member(*uid)
                                || self.edge_unit_force_member(g, *uid))
                        {
                            continue;
                        }
                        match row.kind {
                            // `duel-capital-keeps-the-guard`: the guard calls
                            // its bodies home from anywhere; the army far from
                            // the capital is the case it answers.
                            ObjectiveKind::Defend
                                if !row.urgent
                                    && distance > THREAT_RELIEF_RADIUS
                                    && !duel_guard.is_some_and(|cid| {
                                        row.key == ObjectiveKey::Defend(cid)
                                    }) =>
                            {
                                continue
                            }
                            ObjectiveKind::Relieve if distance <= THREAT_RELIEF_RADIUS => continue,
                            _ => {}
                        }
                        let here = unit.contribution(&unmet);
                        if here <= 0.0 {
                            continue;
                        }
                        let travel = unit.travel_turns(g, row.at, stop);
                        let late = row
                            .deadline
                            .map_or(0, |deadline| travel.saturating_sub(deadline));
                        let arrival = LATE_FACTOR.powi(late as i32);
                        let score_here = here * arrival / (1.0 + f64::from(travel));
                        if let Some(current) = assignment.get(uid).copied() {
                            if current == force_index.unwrap_or(usize::MAX) {
                                continue;
                            }
                            let there = &forces[current];
                            if there.objective_key != ObjectiveKey::Reserve {
                                // Native Korea 20261105T062514Z t33: urgent
                                // Jinju took the capital's last Warrior; its
                                // Defend row became "no force" and it fell t41.
                                if self.early_city_keeps_last_melee(g, pid, *uid, there, &facts) {
                                    continue;
                                }
                                // What the unit is worth where it stands: its
                                // contribution to what its row would lack
                                // without it.
                                let need_there = need_of(there.objective_key, &rows);
                                let mut have_there = have_of(there, &facts);
                                have_there.remove(unit);
                                let unmet_there = need_there.unmet(&have_there);
                                let contribution_there = unit.contribution(&unmet_there);
                                let travel_there = unit.travel_turns(g, there.aimed_at, 1);
                                let score_there =
                                    contribution_there / (1.0 + f64::from(travel_there));
                                let higher = row_rank
                                    .get(&there.objective_key)
                                    .is_some_and(|other| *other < rank);
                                // Urgency may bypass reassignment hysteresis,
                                // but cannot take needed defenders from a
                                // higher-ranked objective.
                                if higher && contribution_there > 0.0 {
                                    continue;
                                }
                                if !row.urgent && score_here < HYSTERESIS_GAIN * score_there {
                                    continue;
                                }
                            }
                        }
                        if best.is_none_or(|(score, id)| {
                            score_here > score || (score_here == score && *uid < id)
                        }) {
                            best = Some((score_here, *uid));
                        }
                    }
                    let Some((_, uid)) = best else {
                        break;
                    };
                    // Move the unit.
                    if let Some(current) = assignment.remove(&uid) {
                        forces[current].units.retain(|other| *other != uid);
                    }
                    let index = match force_index {
                        Some(index) => index,
                        None => {
                            forces.push(TaskForce {
                                id: next_id,
                                objective_key: row.key,
                                domain,
                                units: Vec::new(),
                                rally: row.at,
                                doctrine_state: ForcePosture::Muster,
                                aimed_at: row.at,
                                formed: g.turn,
                            });
                            next_id += 1;
                            force_index = Some(forces.len() - 1);
                            forces.len() - 1
                        }
                    };
                    forces[index].units.push(uid);
                    forces[index].aimed_at = row.at;
                    assignment.insert(uid, index);
                    have.add(&facts[&uid]);
                }
            }
        }
        // Every force re-aimed at its row.
        for force in &mut forces {
            if let Some(row) = rows.iter().find(|row| row.key == force.objective_key) {
                force.aimed_at = row.at;
            }
        }
        // `reserve-marches-to-the-short-defence`: a Defend row still short
        // takes the Reserve's soldiers from beyond six. Empty when off.
        for (label, count) in self.reserve_marches_to_the_short_defence(
            g,
            &rows,
            &pool,
            &facts,
            &mut forces,
            &mut assignment,
            &mut next_id,
        ) {
            think!(self.journal(), Military, Decision,
                "The Reserve marches to Defend {label}";
                "reserve-marches-to-the-short-defence: the row was short after the allocation, so {count} Reserve soldier(s) within {} tiles join it",
                reserve_marches_to_the_short_defence::RESERVE_MARCH_REACH);
        }
        // On an arena nothing is coming and there is nothing to hold, so the
        // army is one force per domain, aimed at the top-ranked row — the
        // shipped layer's own one-group doctrine, with the board choosing the
        // objective. `central_position` found the alternative: two hostile
        // bodies, two Destroy rows, and an army split between them lost 184 a
        // seed against the one that struck the nearer body with everything.
        let arena = g.is_arena();
        let top_force: BTreeMap<bool, usize> = if arena {
            let mut order: Vec<usize> = (0..forces.len())
                .filter(|index| !forces[*index].units.is_empty())
                .collect();
            order.sort_by_key_shared(|index| {
                (
                    row_rank
                        .get(&forces[*index].objective_key)
                        .copied()
                        .unwrap_or(usize::MAX),
                    forces[*index].id,
                )
            });
            let mut top = BTreeMap::new();
            for index in order {
                let sea = forces[index].domain == ForceDomain::Sea;
                let Some(&leader) = top.get(&sea) else {
                    top.insert(sea, index);
                    continue;
                };
                let moved = std::mem::take(&mut forces[index].units);
                for uid in &moved {
                    assignment.insert(*uid, leader);
                }
                forces[leader].units.extend(moved);
            }
            top
        } else {
            BTreeMap::new()
        };
        let reserve_at = self.reserve_tile(g, pid, &rows);
        // A Domination war's surplus marches with the campaign. A Siege row
        // is met on paper by the campaign bill, and every body the bill does
        // not name used to wait at the Reserve tile for a threat that never
        // came: on King `civvis-20260930T211803Z` turn 205, ten land units
        // held the Reserve at home while the Siege of Istanbul had six, one
        // of them staged, against a 5x power lead. The Reserve keeps
        // `CAMPAIGN_SURPLUS_HOME_KEEP` bodies, and nothing moves while a
        // Deter row says a neighbour outguns us or a Defend or Relieve row is
        // still short.
        if !arena {
            if let Some(index) =
                self.campaign_surplus_force(g, pid, &rows, &mut forces, &facts, &mut next_id)
            {
                // Last turn's Reserve members are seeded into `assignment`
                // with the Reserve's index, as the leftovers pass below
                // records; they are the surplus, not taken bodies. Live King
                // civvis-20261003T115745Z declared on Hungary at turn 72 with
                // the army already sitting in the Reserve from peacetime: the
                // Siege of Pest held two to four bodies while seven to eight
                // stayed home, and only a fresh board (every replay, and the
                // test above) moved them.
                let reserve_seeded = |uid: &u32| {
                    assignment
                        .get(uid)
                        .is_none_or(|index| forces[*index].objective_key == ObjectiveKey::Reserve)
                };
                let mut surplus: Vec<u32> = pool
                    .iter()
                    .copied()
                    .filter(|uid| {
                        let unit = &facts[uid];
                        unit.domain == ForceDomain::Land
                            && !unit.recon
                            && unit.strength >= CAMPAIGN_SURPLUS_MIN_STRENGTH
                            && reserve_seeded(uid)
                    })
                    .collect();
                // `siege-needs-a-breaker`: the bodies kept home are not
                // the guns. The two nearest the Reserve tile are usually the
                // newest units, and live King civvis-20261003T135713Z's
                // newest were the Bombards a walled siege was waiting for.
                surplus.sort_by_key_shared(|uid| {
                    (
                        self.siege_needs_a_breaker && facts[uid].siege,
                        g.wdist(facts[uid].pos, reserve_at),
                        *uid,
                    )
                });
                for uid in surplus.into_iter().skip(CAMPAIGN_SURPLUS_HOME_KEEP) {
                    assignment.insert(uid, index);
                    forces[index].units.push(uid);
                }
            }
        }
        // `siege-needs-a-breaker`: a ram or tower is no body by strength, so
        // it never met a row's need and never counted as surplus: it waited
        // in the Reserve while a siege against the walls it opens went
        // without it (live King civvis-20261003T135713Z, Kwadukuza's
        // Medieval Walls). One whose effect works on the top walled Siege
        // row's city joins that row's land force.
        if self.siege_needs_a_breaker && !arena {
            self.breach_support_joins_the_siege(
                g,
                &rows,
                &pool,
                &facts,
                &mut forces,
                &mut assignment,
            );
        }
        // Leftovers: the Reserve, per domain — on an arena, the top force.
        for domain in [ForceDomain::Land, ForceDomain::Sea] {
            // ⚠ Last turn's Reserve members were seeded into `assignment`
            // with the Reserve's own index, and the Reserve is rewritten from
            // the leftovers below. Counting them as assigned dropped them
            // from every force: live King civvis-20261001T080758Z's Reserve
            // alternated [36, 37, 39, 41, 42] and [38, 40] every turn
            // (turns 32-36), and the dropped units drifted with no orders
            // while the opening's force never gathered.
            let reserve_index = forces.iter().position(|force| {
                force.objective_key == ObjectiveKey::Reserve && force.domain == domain
            });
            let leftovers: Vec<u32> = pool
                .iter()
                .copied()
                .filter(|uid| {
                    facts[uid].domain == domain
                        && assignment
                            .get(uid)
                            .is_none_or(|index| Some(*index) == reserve_index)
                })
                .collect();
            if let Some(&leader) = top_force.get(&(domain == ForceDomain::Sea)) {
                for uid in &leftovers {
                    assignment.insert(*uid, leader);
                }
                forces[leader].units.extend(leftovers);
                continue;
            }
            let existing = forces.iter().position(|force| {
                force.objective_key == ObjectiveKey::Reserve && force.domain == domain
            });
            match (existing, leftovers.is_empty()) {
                (Some(index), _) => {
                    forces[index].units = leftovers;
                    forces[index].aimed_at = reserve_at;
                    forces[index].rally = reserve_at;
                }
                (None, false) => {
                    forces.push(TaskForce {
                        id: next_id,
                        objective_key: ObjectiveKey::Reserve,
                        domain,
                        units: leftovers,
                        rally: reserve_at,
                        doctrine_state: ForcePosture::Hold,
                        aimed_at: reserve_at,
                        formed: g.turn,
                    });
                    next_id += 1;
                }
                (None, true) => {}
            }
        }
        forces.retain(|force| !force.units.is_empty());
        for force in &mut forces {
            force.units.sort_unstable();
        }
        forces.sort_by_key_shared(|force| force.id);

        // Reassignments: a unit whose force changed row.
        let reassignments = forces
            .iter()
            .flat_map(|force| {
                force
                    .units
                    .iter()
                    .map(move |uid| (*uid, force.objective_key))
            })
            .filter(|(uid, key)| previous_key.get(uid).is_some_and(|before| before != key))
            .count() as u32;

        // Requisitions: what every row still lacks.
        let average_body = {
            let strengths: Vec<f64> = facts
                .values()
                .map(|unit| unit.strength)
                .filter(|s| *s > 0.0)
                .collect();
            if strengths.is_empty() {
                DEFAULT_BODY_STRENGTH
            } else {
                strengths.iter().sum::<f64>() / strengths.len() as f64
            }
        };
        let mut requisitions = Vec::new();
        let mut short_rows = 0u32;
        for row in &rows {
            if row.kind == ObjectiveKind::Deter || row.requirement.is_zero() {
                continue;
            }
            let mut have = ForceNeed::default();
            for force in forces.iter().filter(|force| force.objective_key == row.key) {
                let part = have_of(force, &facts);
                have.strength += part.strength;
                have.melee += part.melee;
                have.ranged += part.ranged;
                have.siege += part.siege;
                have.bodies += part.bodies;
            }
            let unmet = row.requirement.unmet(&have);
            if unmet.is_zero() {
                continue;
            }
            short_rows += 1;
            let counted = unmet.melee + unmet.ranged + unmet.siege + unmet.bodies;
            let by_strength = if unmet.strength > 0.0 {
                (unmet.strength / average_body.max(1.0)).ceil() as usize
            } else {
                0
            };
            let city = g
                .player_city_ids(pid)
                .into_iter()
                .min_by_key(|cid| (g.wdist(g.cities[cid].pos, row.at), *cid));
            requisitions.push(Requisition {
                kind: row.kind,
                count: counted.max(by_strength).max(1),
                by_turn: row.deadline.map(|deadline| g.turn + deadline),
                city,
                unmet,
                have,
                sea_only: row.sea && !row.land,
                label: row.label.clone(),
            });
        }
        // The census and the record.
        self.census.board_rows += rows.len() as u32;
        self.census.board_forces += forces.len() as u32;
        self.census.board_reassignments += reassignments;
        self.census.board_short_rows += short_rows;
        if self.journal().wants(crate::reasoning::Level::Strategy) {
            let named: Vec<String> = rows
                .iter()
                .take(JOURNAL_ROWS)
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
            let shortfall: Vec<String> = requisitions
                .iter()
                .map(|requisition| format!("{} {}", requisition.count, requisition.kind.as_str()))
                .collect();
            think!(self.journal(), Military, Strategy,
                "Board: {}", if named.is_empty() { "nothing to do".to_string() } else { named.join(" · ") };
                "rows {} [{}], {} force(s), {} reassigned, short: {}",
                rows.len(), by_kind.join(", "), forces.len(), reassignments,
                if shortfall.is_empty() { "nothing".to_string() } else { shortfall.join(", ") });
        }

        let board = &mut self.objective_board_state;
        board.rows = rows;
        board.forces = forces;
        board.next_force_id = next_id;
        board.requisitions = requisitions;
        // A journal line only; see `journal_open_city_roll`.
        self.journal_open_city_roll(g, pid, &visible);
    }

    /// `siege-needs-a-breaker`: every free Battering Ram and Siege Tower
    /// whose effect works on the city of the top-ranked Siege row with walls
    /// a melee blow cannot open joins that row's land force, if it has one.
    fn breach_support_joins_the_siege(
        &self,
        g: &Game,
        rows: &[Objective],
        pool: &[u32],
        facts: &BTreeMap<u32, UnitFacts>,
        forces: &mut [TaskForce],
        assignment: &mut BTreeMap<u32, usize>,
    ) {
        let Some((key, cid)) = rows.iter().find_map(|row| match row.key {
            ObjectiveKey::Siege(cid) if row.kind == ObjectiveKind::Siege && row.land => {
                let city = g.cities.get(&cid)?;
                let max = g.city_max_wall_hp(city);
                (max > 0
                    && f64::from(city.wall_hp)
                        > super::siege_train::MELEE_WALL_FRACTION * f64::from(max))
                .then_some((row.key, cid))
            }
            _ => None,
        }) else {
            return;
        };
        let Some(index) = forces
            .iter()
            .position(|force| force.objective_key == key && force.domain == ForceDomain::Land)
        else {
            return;
        };
        // A ram or tower works only for a melee or anti-cavalry blow; a
        // force with no such member would march it to the walls alone.
        let users = forces[index].units.iter().any(|uid| {
            g.units.get(uid).is_some_and(|unit| {
                crate::ai::siege_support::eligible_attacker(&g.rules.units[unit.kind])
            })
        });
        if !users {
            return;
        }
        for uid in pool {
            let unit = &g.units[uid];
            let free = assignment
                .get(uid)
                .is_none_or(|current| forces[*current].objective_key == ObjectiveKey::Reserve);
            if facts[uid].domain != ForceDomain::Land
                || !matches!(unit.kind.as_str(), "battering_ram" | "siege_tower")
                || unit.linked_to.is_some()
                || !g.city_allows_siege_support(cid, unit.kind.as_str())
                || !free
            {
                continue;
            }
            if let Some(current) = assignment.insert(*uid, index) {
                if current != index {
                    forces[current].units.retain(|other| other != uid);
                }
            }
            if !forces[index].units.contains(uid) {
                forces[index].units.push(*uid);
            }
        }
    }

    /// The land force of the top-ranked Siege row, raised if it has none,
    /// when a Domination war's surplus should march with it: the seat is on
    /// the Domination lane, its top Siege row aims at a major it is at war
    /// with, no Deter row stands and every Defend and Relieve row is served.
    fn campaign_surplus_force(
        &self,
        g: &Game,
        pid: usize,
        rows: &[Objective],
        forces: &mut Vec<TaskForce>,
        facts: &BTreeMap<u32, UnitFacts>,
        next_id: &mut u32,
    ) -> Option<usize> {
        // `score-seat-takes-what-pays`: or a Score seat's paying city.
        if !(self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || self.score_take_names_a_city(g))
            || rows.iter().any(|row| row.kind == ObjectiveKind::Deter)
        {
            return None;
        }
        let served = |row: &Objective| {
            let mut have = ForceNeed::default();
            for force in forces
                .iter()
                .filter(|force| force.objective_key == row.key && force.domain == ForceDomain::Land)
            {
                for uid in &force.units {
                    if let Some(unit) = facts.get(uid) {
                        have.add(unit);
                    }
                }
            }
            row.requirement.unmet(&have).is_zero()
        };
        if rows
            .iter()
            .filter(|row| {
                matches!(row.kind, ObjectiveKind::Defend | ObjectiveKind::Relieve) && row.land
            })
            .any(|row| !served(row))
        {
            return None;
        }
        let row = rows
            .iter()
            .find(|row| row.kind == ObjectiveKind::Siege && row.land)?;
        let ObjectiveKey::Siege(cid) = row.key else {
            return None;
        };
        let owner = g.cities.get(&cid)?.owner;
        let rival = g.players.get(owner)?;
        if rival.is_minor || rival.is_barbarian || !g.is_at_war(pid, owner) {
            return None;
        }
        if let Some(index) = forces
            .iter()
            .position(|force| force.objective_key == row.key && force.domain == ForceDomain::Land)
        {
            return Some(index);
        }
        forces.push(TaskForce {
            id: *next_id,
            objective_key: row.key,
            domain: ForceDomain::Land,
            units: Vec::new(),
            rally: row.at,
            doctrine_state: ForcePosture::Muster,
            aimed_at: row.at,
            formed: g.turn,
        });
        *next_id += 1;
        Some(forces.len() - 1)
    }

    /// Where the Reserve stands: the Deter row's tile, else the frontier
    /// city nearest the strongest met rival, else the capital.
    fn reserve_tile(&self, g: &Game, pid: usize, rows: &[Objective]) -> Pos {
        if let Some(row) = rows.iter().find(|row| row.kind == ObjectiveKind::Deter) {
            return row.at;
        }
        // See `early-conquest-opening`: the strike force has no row of its own
        // before the war, so it falls into the leftovers and held the Reserve
        // at home -- live King 2026-10-01T022028Z had all six reserved bodies
        // trained by turn 28 and released the opening on turn 40 "before the
        // force ever assembled" with every one of them inside the home ring.
        // While the opening gathers, the Reserve gathers at its rally.
        if let Some(rally) = self.conquest_staging_rally(g) {
            return rally;
        }
        // `edge-unit-takes-the-soft-city`: the same while its force musters
        // at the soft city. `None` with the gene off.
        if let Some(rally) = self.edge_unit_staging_rally(g, pid) {
            return rally;
        }
        let ours = g.player_city_ids(pid);
        let strongest = g
            .players
            .iter()
            .filter(|player| {
                player.id != pid
                    && player.alive
                    && !player.is_minor
                    && !player.is_barbarian
                    && g.has_met(pid, player.id)
            })
            .max_by(|a, b| {
                g.military_power(a.id)
                    .total_cmp(&g.military_power(b.id))
                    .then_with(|| b.id.cmp(&a.id))
            })
            .map(|player| player.id);
        if let Some(rival) = strongest {
            let theirs: Vec<Pos> = g
                .player_city_ids(rival)
                .into_iter()
                .map(|cid| g.cities[&cid].pos)
                .collect();
            if let Some(frontier) = ours
                .iter()
                .filter_map(|cid| {
                    let pos = g.cities[cid].pos;
                    theirs
                        .iter()
                        .map(|other| g.wdist(pos, *other))
                        .min()
                        .map(|distance| (distance, *cid, pos))
                })
                .min()
            {
                return frontier.2;
            }
        }
        ours.iter()
            .find(|cid| g.cities[cid].is_capital)
            .or(ours.first())
            .map(|cid| g.cities[cid].pos)
            .or_else(|| {
                let units = g.player_unit_ids(pid);
                let tiles: Vec<Pos> = units.iter().map(|uid| g.units[uid].pos).collect();
                medoid(g, &tiles)
            })
            .unwrap_or((0, 0))
    }

    /// The far side of `objective` from the enemy near it: a passable land
    /// tile two or three out, farthest from the hostile centroid, nearest
    /// the force. The force's own medoid when nothing hostile is in sight.
    /// Siege forces prefer land on their approach side before pricing safety:
    /// a refuge beyond the enemy city is not a place to muster for taking it.
    /// If terrain leaves no approach-side land, retain the available ring.
    /// The medoid of the hostile soldiers we can see around `objective`.
    fn rally_enemy(
        &self,
        g: &Game,
        pid: usize,
        objective: Pos,
        visible: &crate::world::TileBits,
    ) -> Option<Pos> {
        let hostile: Vec<Pos> = g
            .units
            .values()
            .filter(|unit| unit.owner != pid && g.is_at_war(pid, unit.owner))
            .filter(|unit| g.rules.units[unit.kind].class == "military")
            .filter(|unit| g.wdist(unit.pos, objective) <= THREAT_RELIEF_RADIUS + 2)
            .filter(|unit| self.observed(g, pid, visible, unit))
            .map(|unit| unit.pos)
            .collect();
        medoid(g, &hostile)
    }

    /// `siege-rally-holds`: keep last turn's siege rally while it is still a
    /// land tile on the city's staging ring and the fresh `far_side` pick is
    /// not better by [`SIEGE_RALLY_SWITCH_MARGIN`] (distance from the
    /// defenders less distance from the force). The fresh pick reads two
    /// moving inputs, the defenders and a force whose membership changes
    /// every turn, so it flips across the city. Live King
    /// civvis-20261003T081800Z mustered for unwalled Helsingborg from turn 68
    /// to 150: the anchor jumped between (1, 20) and (5, 18) or (6, 16), the
    /// force was 0% ready on almost every turn, and its soldiers stood 9-12
    /// tiles out.
    #[allow(clippy::too_many_arguments)]
    fn held_siege_rally(
        &self,
        g: &Game,
        pid: usize,
        objective: Pos,
        force_medoid: Pos,
        visible: &crate::world::TileBits,
        prior: Pos,
        fresh: Pos,
    ) -> Pos {
        let on_ring = |pos: Pos| {
            (2..=3).contains(&g.wdist(pos, objective))
                && g.map
                    .get(pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        };
        if prior == fresh || !on_ring(prior) {
            return fresh;
        }
        let enemy = self.rally_enemy(g, pid, objective, visible);
        let score =
            |pos: Pos| enemy.map_or(0, |enemy| g.wdist(pos, enemy)) - g.wdist(pos, force_medoid);
        if score(fresh) >= score(prior) + SIEGE_RALLY_SWITCH_MARGIN {
            fresh
        } else {
            prior
        }
    }

    fn far_side(
        &self,
        g: &Game,
        pid: usize,
        objective: Pos,
        force_medoid: Pos,
        visible: &crate::world::TileBits,
        approach_only: bool,
    ) -> Pos {
        let enemy = self.rally_enemy(g, pid, objective, visible);
        // A siege still needs to reach its city when no defending units are
        // visible. Mustering at the remote force center can otherwise keep
        // SiegeStage::Stage from ever gathering units near the objective.
        // Defensive rallies retain their existing no-contact fallback.
        if enemy.is_none() && !approach_only {
            return force_medoid;
        }
        let mut candidates: Vec<Pos> = Vec::with_capacity(30);
        g.map.for_each_disk(objective, 3, |pos| {
            if g.wdist(pos, objective) >= 2
                && g.map
                    .get(pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            {
                candidates.push(pos);
            }
        });
        // A siege rally the force can walk to. The straight-line approach
        // side can lie across water: live King civvis-20261003T131343Z
        // (game 37) mustered 17-25 bodies for coastal Bristol at a rally on
        // its side of a bay, the army stood on the far shore for twelve turns
        // ("0 of 17-22 units staged"), and the only road rounded the bay 37
        // steps away (diagnosed by -60). Read the ring by land path from the
        // force; where no ring tile is reachable by land, keep the line.
        if approach_only {
            if let Some(pos) = best_siege_rally_by_land_steps(
                g,
                force_medoid,
                SIEGE_RALLY_LAND_REACH,
                SIEGE_RALLY_LAND_SLACK,
                &candidates,
                enemy,
            ) {
                return pos;
            }
        }
        let approach_distance = g.wdist(force_medoid, objective);
        let approach_available = approach_only
            && candidates
                .iter()
                .any(|pos| g.wdist(*pos, force_medoid) < approach_distance);
        candidates
            .into_iter()
            .filter(|pos| !approach_available || g.wdist(*pos, force_medoid) < approach_distance)
            .max_by_key(|pos| {
                (
                    enemy.map_or(0, |enemy| g.wdist(*pos, enemy)),
                    -g.wdist(*pos, force_medoid),
                    *pos,
                )
            })
            .unwrap_or(force_medoid)
    }

    /// `force_groups` from the task forces: one group per force, the row's
    /// tile as objective, the posture from the row's doctrine.
    /// 🔬 THE ARMY NEVER HOLDS THE FORTIFICATION IT IS TOLD TO TAKE.
    ///
    /// Measured over the recorded live runs of 2026-09-10/11 (the accounting is
    /// on `later_moved_units` in `src/bin/civvis_orders.rs`). Of every FORTIFY
    /// that read `not_fortified`, following the subject into the NEXT turn:
    ///
    /// ```text
    ///     64.6%  the decider MOVED IT AGAIN next turn   (n = 2,507)
    ///     29.2%  fortified on a later frame after all
    ///      6.2%  neither
    /// ```
    ///
    /// and only ~1% was a host refusal, which `operation_refused` now names. So
    /// the order lands; the decider takes it back one turn later. Civilization
    /// VI pays fortification at +3 after one turn and +6 after two, and a unit
    /// that moves loses it, so **the defence bonus is almost never collected**.
    ///
    /// ⭐ AND THE MOVES ARE A SHUFFLE, NOT A REDEPLOYMENT. Of the 2,008 churned
    /// units with a position two turns later, **14.1% are back on the tile they
    /// started from**, and of those that went elsewhere the net displacement is
    /// 1 tile for 596, 2 for 603 and 3 for 320 — about seven in ten within two
    /// tiles of the post they were told to dig into. It is spread across every
    /// military kind (Archer 29.8%, Warrior 17.3%, Spearman 6.2%, a long tail),
    /// so it is general behaviour rather than one role's bug.
    ///
    /// ⚠⚠ THIS IS `settler_target_hysteresis`' DEFECT ON MILITARY UNITS, AND NO
    /// GENE ANSWERS IT. That note records "ONE SETTLER, TWO SITES, TWENTY-NINE
    /// TURNS" — a settler alternating between two sites, walking a step toward
    /// each in turn — and fixes it by retiring a dropped target for a few turns
    /// so the next pick cannot flip straight back. The registry has
    /// `settler-target-hysteresis`, `settler-guard-holds` and `escort-cap-holds`
    /// for the civilian side and **nothing for a military post**;
    /// `chokepoint-garrison` chooses where to stand, not whether to stay.
    ///
    /// The shape a gene would take, so the next reader starts from the
    /// measurement rather than rediscovering it: a force whose objective the
    /// board reassigns keeps the old one for a few turns unless the new row is
    /// worth materially more, exactly as the settler path retires a dropped
    /// site. ⚠ It is NOT a free win — `civvis-the-champion-churns-more-not-less`
    /// records that motion and strength are not the same axis, so it wants a
    /// screen and not a promotion on this note.
    ///
    /// ## 🛑 AND THE BOARD'S OWN CENSUS SAYS IT IS SCARCITY, NOT STICKINESS
    ///
    /// The paragraph above prescribes hysteresis. **This census argues against
    /// it**, and it is the board's own number rather than a bridge inference.
    /// `board_reassignments` is printed on every evaluation as "rows N, F
    /// force(s), R reassigned, short: S". Over 6,165 of those lines in the live
    /// runs of 2026-09-10/11:
    ///
    /// ```text
    ///     rows        median 8    mean 8.1
    ///     forces      median 2    mean 2.1
    ///     reassigned  median 1    mean 1.71   (56% of evaluations move someone)
    ///     rows short  median 1    mean 1.9
    /// ```
    ///
    /// ⭐ Roughly **a fifth of the army changes objective on every evaluation**,
    /// and ~2 rows are left short every time regardless. The units are not
    /// flapping between two equally good homes; they are being pulled around by
    /// rows that cannot all be filled.
    ///
    /// ⚠ An earlier draft of this paragraph read "most of the army" off the
    /// two-force median. That was wrong — a force holds several units, not one.
    /// Counted directly from the state frames of the same runs, our military
    /// unit total is:
    ///
    /// ```text
    ///     turns     0-39   40-79   80-119  120-159  160-199  200-239  240-279
    ///     median       2       5        8        8        8        8        6
    /// ```
    ///
    /// So ~8 units in ~2 forces, and 1.71 reassignments is about 21% of them
    /// per evaluation. Still high, and not "most".
    ///
    /// ## ⭐⭐ AND THE ARMY NEVER GROWS
    ///
    /// It reaches eight by turn 80 and is still eight at turn 240, while
    /// **about a third of everything the empire produces is military units**
    /// (49% of city-turns carry a unit, of which Builders are 10.8% and
    /// Settlers 7.1%). Over the same runs the combat ledger records 601 of our
    /// units lost. An empire that spends a third of its output on an army and
    /// holds eight units is on a treadmill, not building a force.
    ///
    /// ⚠ And it is not that the army loses its fights. Filtered the way
    /// `docs/LIVE_TACTICS.md`'s junk-row rule prescribes — both sides real
    /// units, and only combats we are actually in — the exchange is **roughly one
    /// kill per loss** (188 against 199). We trade evenly and still cannot
    /// accumulate, which points at what a unit COSTS us rather than at how it
    /// fights, and lands back on the conversion gap the rest of the record
    /// keeps finding.
    ///
    /// ⚠⚠ So `HYSTERESIS_GAIN` is not missing here — it already asks 25% more
    /// contribution before a unit leaves a served force. Raising it, or adding
    /// a cooldown on top, would mostly **freeze whichever row grabbed a unit
    /// first and keep the short rows short**. That is a plausible way to make
    /// the seat worse while making the churn metric better, which is exactly
    /// the trap `civvis-a-defects-drama-and-its-elo-are-unrelated` names.
    ///
    /// The honest reading is that this is the same shortage the rest of the
    /// record keeps finding: an Emperor seat at 0.45 kills per loss whose
    /// military ratio never clears the campaign bar. **Price a hysteresis gene
    /// against `rows short`, not against the reassignment count** — and expect
    /// the answer to be that the board needs more army, not stickier orders.
    fn project_forces(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        self.force_groups.clear();
        let visible = self.battlefront_visibility(g, pid);
        let enemies: Vec<usize> = g
            .players
            .iter()
            .filter(|player| {
                player.id != pid
                    && player.alive
                    && !player.is_barbarian
                    && g.is_at_war(pid, player.id)
            })
            .map(|player| player.id)
            .collect();
        let mut hostile_seats = enemies.clone();
        if let Some(barb) = g.barb_pid {
            if !hostile_seats.contains(&barb) {
                hostile_seats.push(barb);
            }
        }
        let objective_enemies = self.one_war_objective_enemies(g, plan.threatened_city, &enemies);
        let arena = g.is_arena();
        let muster_radius = self.base.w.muster_radius.round().max(1.0) as i32;
        // Pre-filter observed hostile military units once outside the per-force
        // loop instead of scanning every unit in the world for every unit in
        // every force group.
        let observed_hostiles: Vec<(Pos, u32)> = g
            .units
            .values()
            .filter(|unit| {
                hostile_seats.contains(&unit.owner)
                    && g.rules.units[unit.kind].class == "military"
                    && self.observed(g, pid, &visible, unit)
            })
            .map(|unit| (unit.pos, unit.id))
            .collect();
        let mut forces = std::mem::take(&mut self.objective_board_state.forces);
        let rows = self.objective_board_state.rows.clone();
        for force in &mut forces {
            force
                .units
                .retain(|uid| g.units.get(uid).is_some_and(|unit| unit.owner == pid));
            if force.units.is_empty() {
                continue;
            }
            let units = force.units.clone();
            let row = rows.iter().find(|row| row.key == force.objective_key);
            let tiles: Vec<Pos> = units.iter().map(|uid| g.units[uid].pos).collect();
            let force_medoid = medoid(g, &tiles).unwrap_or(force.aimed_at);
            let objective = match row {
                Some(row) => row.at,
                // The reserve on an arena has one thing to do: the nearest
                // enemy, as the shipped objective falls back to it.
                None if arena => observed_hostiles
                    .iter()
                    .min_by_key(|&&(pos, id)| (g.wdist(force_medoid, pos), id))
                    .map_or(force.aimed_at, |&(pos, _)| pos),
                None => force.aimed_at,
            };
            let kind = row.map(|row| row.kind);
            // Where the group is sent: the row's tile, except that a Defend
            // that engages is sent at the threat, as the shipped objective
            // aims a relief at the nearest besieger.
            let mut group_objective = objective;
            let focus_target = self.force_focus_target(g, pid, &units, &objective_enemies, plan);
            let local_strength_ratio =
                self.local_strength_ratio(g, pid, &units, &hostile_seats, objective);
            let average_hp = units.iter().map(|uid| g.units[uid].hp).sum::<i32>() as f64
                / units.len().max(1) as f64;
            let contact = !observed_hostiles.is_empty()
                && tiles.iter().any(|&unit_pos| {
                    observed_hostiles
                        .iter()
                        .any(|&(enemy_pos, _)| g.wdist(unit_pos, enemy_pos) <= 2)
                });
            let forcing_focus = focus_target.is_some_and(|target| {
                let low_hp_unit = g.unit_ids_at(target).iter().any(|unit| {
                    hostile_seats.contains(&g.units[unit].owner)
                        && self.observed(g, pid, &visible, &g.units[unit])
                        && g.units[unit].hp <= 35
                });
                let capturable_city = g.city_at(target).is_some_and(|city| {
                    enemies.contains(&g.cities[&city].owner)
                        && (!self.battlefront_observation || g.sees(&visible, target))
                        && g.cities[&city].hp <= 40
                        && g.cities[&city].wall_hp <= 0
                        && units.iter().any(|unit| {
                            g.rules.units[g.units[unit].kind].is_melee_capable()
                                && g.wdist(g.units[unit].pos, target) <= 1
                        })
                });
                low_hp_unit || capturable_city
            });
            let force_strength: f64 = units
                .iter()
                .map(|uid| {
                    effective_strength(g.unit_strength(&g.units[uid], true), g.units[uid].hp)
                })
                .sum();
            let rally = match kind {
                Some(ObjectiveKind::Siege | ObjectiveKind::Defend | ObjectiveKind::Relieve) => {
                    let fresh = self.far_side(
                        g,
                        pid,
                        objective,
                        force_medoid,
                        &visible,
                        kind == Some(ObjectiveKind::Siege),
                    );
                    if self.siege_rally_holds && kind == Some(ObjectiveKind::Siege) {
                        self.held_siege_rally(
                            g,
                            pid,
                            objective,
                            force_medoid,
                            &visible,
                            force.rally,
                            fresh,
                        )
                    } else {
                        fresh
                    }
                }
                _ => force_medoid,
            };
            force.rally = rally;
            // The posture, and where a standing force stands.
            let (posture, anchor) = if !arena && average_hp <= self.base.w.withdraw_hp + 10.0 {
                (ForcePosture::Recover, force_medoid)
            } else {
                match kind {
                    Some(ObjectiveKind::Defend | ObjectiveKind::Relieve)
                        if self.defend_holds_when_outclassed(arena, kind, local_strength_ratio) =>
                    {
                        // `capital-keeps-its-defender-2`: an outclassed
                        // defence holds the city instead of sallying.
                        (ForcePosture::Hold, objective)
                    }
                    Some(ObjectiveKind::Defend | ObjectiveKind::Relieve) => {
                        // On an arena nothing stands still (the shipped
                        // ladder's own exception): the defence engages the
                        // threat. In a game it holds the city until contact.
                        if arena || contact || forcing_focus {
                            let threat = observed_hostiles
                                .iter()
                                .filter(|&&(pos, _)| {
                                    g.wdist(pos, objective) <= THREAT_RELIEF_RADIUS + 2
                                })
                                .min_by_key(|&&(pos, id)| {
                                    (g.wdist(pos, objective), g.wdist(pos, force_medoid), id)
                                })
                                .map(|&(pos, _)| pos);
                            group_objective = threat.unwrap_or(objective);
                            (ForcePosture::Engage, objective)
                        } else {
                            (ForcePosture::Hold, objective)
                        }
                    }
                    Some(ObjectiveKind::Siege) => {
                        let stage = match force.objective_key {
                            ObjectiveKey::Siege(cid) if self.siege_train => {
                                self.sieges.get(&cid).map(|siege| siege.stage)
                            }
                            _ => None,
                        };
                        match stage {
                            Some(SiegeStage::Stage) => (ForcePosture::Muster, rally),
                            Some(SiegeStage::Invest) => (ForcePosture::Advance, force_medoid),
                            Some(SiegeStage::Reduce | SiegeStage::Take) => {
                                (ForcePosture::Engage, force_medoid)
                            }
                            Some(SiegeStage::Hold) => (ForcePosture::Hold, objective),
                            None => {
                                let readiness = units
                                    .iter()
                                    .filter(|uid| {
                                        g.wdist(g.units[uid].pos, rally) <= muster_radius
                                            && g.units[uid].hp as f64 > self.base.w.withdraw_hp
                                    })
                                    .count() as f64
                                    / units.len().max(1) as f64;
                                if contact || forcing_focus {
                                    (ForcePosture::Engage, force_medoid)
                                } else if !arena
                                    && units.len() > 1
                                    && readiness + 1e-9 < self.base.w.muster_readiness
                                    && g.wdist(force_medoid, objective) > THREAT_RELIEF_RADIUS
                                {
                                    (ForcePosture::Muster, rally)
                                } else {
                                    (ForcePosture::Advance, force_medoid)
                                }
                            }
                        }
                    }
                    Some(ObjectiveKind::Destroy) => {
                        let hostile =
                            self.hostile_strength_near(g, pid, objective, FORCE_LINK, &visible);
                        let exchange = if hostile <= 0.0 {
                            f64::INFINITY
                        } else {
                            force_strength / hostile
                        };
                        if arena || forcing_focus || exchange >= DESTROY_ENGAGE_EXCHANGE {
                            (ForcePosture::Engage, force_medoid)
                        } else if contact {
                            // Hold defensive ground: the nearest city of ours
                            // within reach, else where the force stands.
                            let ground = g
                                .cities
                                .values()
                                .filter(|city| city.owner == pid)
                                .map(|city| city.pos)
                                .filter(|pos| g.wdist(*pos, force_medoid) <= THREAT_RELIEF_RADIUS)
                                .min_by_key(|pos| (g.wdist(*pos, force_medoid), *pos))
                                .unwrap_or(force_medoid);
                            (ForcePosture::Hold, ground)
                        } else {
                            (ForcePosture::Hold, force_medoid)
                        }
                    }
                    Some(ObjectiveKind::ClearCamp) | Some(ObjectiveKind::Recon) => {
                        if forcing_focus {
                            (ForcePosture::Engage, force_medoid)
                        } else {
                            (ForcePosture::Advance, force_medoid)
                        }
                    }
                    Some(ObjectiveKind::Escort) => (ForcePosture::Hold, objective),
                    Some(ObjectiveKind::Deter) | None => {
                        if arena {
                            (ForcePosture::Engage, force_medoid)
                        } else {
                            (ForcePosture::Hold, force.aimed_at)
                        }
                    }
                }
            };
            force.doctrine_state = posture;
            let readiness = units
                .iter()
                .filter(|uid| {
                    g.wdist(g.units[uid].pos, anchor) <= muster_radius
                        && g.units[uid].hp as f64 > self.base.w.withdraw_hp
                })
                .count() as f64
                / units.len().max(1) as f64;
            self.force_groups.push(ForceGroup {
                id: force.id,
                domain: force.domain,
                units,
                anchor,
                objective: group_objective,
                focus_target,
                posture,
                readiness,
                local_strength_ratio,
            });
        }
        forces.retain(|force| !force.units.is_empty());
        self.objective_board_state.forces = forces;
        self.force_groups.sort_by_key_shared(|group| group.id);
        if self.journal().wants(crate::reasoning::Level::Decision) {
            for group in &self.force_groups {
                let row = self
                    .objective_board_state
                    .forces
                    .iter()
                    .find(|force| force.id == group.id)
                    .and_then(|force| rows.iter().find(|row| row.key == force.objective_key));
                let what = row.map_or("the reserve".to_string(), |row| {
                    format!("{} {}", row.kind.as_str(), row.label)
                });
                think!(self.journal(), Military, Decision,
                    "Task force #{}: a {} force of {} will {} for {what}",
                    group.id, group.domain.as_str(), group.units.len(), group.posture.as_str();
                    "objective {:?}, anchor {:?}, {:.0}% ready, {:.2} local strength",
                    group.objective, group.anchor, group.readiness * 100.0, group.local_strength_ratio;
                    group.objective);
            }
        }
        for group in &self.force_groups {
            self.census.count_posture(group.posture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::name;

    /// A flat board of `majors` empires, every starting unit cleared, the
    /// map explored and everyone met; each capital founded at the position
    /// given, nobody at war, turn 60.
    pub(super) fn flat_board(seed: u64, capitals: &[Pos], barbarians: bool) -> Game {
        let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, barbarians);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        game.barb_camps.clear();
        game.barb_naval_camps.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        for (pid, pos) in capitals.iter().enumerate() {
            game.found_city_for(pid, *pos, None);
        }
        for pid in 0..capitals.len() {
            for other in 0..capitals.len() {
                if pid != other {
                    game.players[pid].met.insert(other);
                }
            }
            game.players[pid]
                .explored
                .extend(game.map.tiles.keys().copied());
        }
        game.at_war.clear();
        game.turn = 60;
        game.current = 0;
        game
    }

    pub(super) fn at(col: i32, row: i32) -> Pos {
        crate::hex::offset_to_axial(col, row)
    }

    pub(super) fn war(g: &mut Game, a: usize, b: usize) {
        g.at_war.insert((a.min(b), a.max(b)));
    }

    fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
        let uid = g.spawn_test_unit(kind, pid, pos);
        let moves = g.unit_max_moves(uid);
        let unit = g.units.get_mut(&uid).unwrap();
        unit.moves_left = moves;
        unit.attacks_left = 1;
        uid
    }

    pub(super) fn conquest(g: &Game, target: Option<u32>) -> StrategicPlan {
        StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: target.map(|cid| g.cities[&cid].owner),
            target_city: target,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: g.turn,
            rush: false,
        }
    }

    pub(super) fn on() -> AdvancedAi {
        let mut ai = AdvancedAi::new();
        ai.enable_objective_board();
        ai
    }

    fn city_of(g: &Game, pid: usize, pos: Pos) -> u32 {
        g.city_at(pos)
            .filter(|cid| g.cities[cid].owner == pid)
            .expect("a city of ours")
    }

    fn row(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&Objective> {
        ai.objective_board().rows.iter().find(|row| row.key == key)
    }

    fn force_for(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&TaskForce> {
        ai.objective_board()
            .forces
            .iter()
            .find(|force| force.objective_key == key)
    }

    #[test]
    fn the_gene_ships_off_and_is_registered() {
        let ai = AdvancedAi::new();
        assert!(!ai.objective_board, "an opt-in ships off");
        assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
            && gene.tag == "objective-board"
            && gene.field == "objective_board"));
        let mut on = AdvancedAi::new();
        on.enable_objective_board();
        assert!(on.objective_board);
        on.disable_objective_board();
        assert!(!on.objective_board);
        super::super::test_support::opt_in_off_in_both_controllers("objective-board", |ai| {
            ai.objective_board
        });
        assert!(ai.requisitions().is_empty());
    }

    /// Off, the shipped layer runs and the board is never written.
    #[test]
    fn off_the_board_is_never_written() {
        let mut g = flat_board(11, &[at(6, 8), at(28, 8)], false);
        war(&mut g, 0, 1);
        spawn(&mut g, "warrior", 0, at(8, 8));
        spawn(&mut g, "warrior", 1, at(9, 8));
        let mut ai = AdvancedAi::new();
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        assert!(ai.objective_board().rows.is_empty());
        assert!(ai.objective_board().forces.is_empty());
        assert_eq!(ai.force_groups.len(), 1, "the shipped proximity group");
    }

    #[test]
    fn siege_rally_stays_on_the_armys_approach_side() {
        let objective = at(24, 10);
        let approach = at(12, 10);
        let mut g = flat_board(91_620, &[at(6, 10), objective], false);
        war(&mut g, 0, 1);
        let target = city_of(&g, 1, objective);
        g.cities.get_mut(&target).unwrap().pop = 20;
        // A defender on the near side used to send the whole force around the
        // city: distance from this enemy outranked the army's approach.
        spawn(&mut g, "warrior", 1, at(22, 10));
        for _ in 0..12 {
            spawn(&mut g, "warrior", 0, approach);
        }
        let mut ai = on();
        ai.battlefront_observation = false;
        ai.rebuild_force_groups(&g, 0, &conquest(&g, Some(target)));
        let force = force_for(&ai, ObjectiveKey::Siege(target)).expect("siege force");
        assert_ne!(force.rally, approach, "the defender must affect the rally");
        assert!(
            g.wdist(approach, force.rally) < g.wdist(approach, objective),
            "rally {:?} must be on the army's side of {:?}",
            force.rally,
            objective
        );
        let group = ai
            .force_groups
            .iter()
            .find(|group| group.objective == objective)
            .expect("projected siege group");
        assert_eq!(group.posture, ForcePosture::Muster);
        assert_eq!(group.anchor, force.rally);
    }

    /// See `held_siege_rally`: a siege rally on the staging ring holds until
    /// a fresh pick is better by the switch margin; an off-ring prior (the
    /// row's own tile on the force's first turn) never holds.
    #[test]
    fn a_siege_rally_holds_until_a_clearly_better_one_appears() {
        let objective = at(24, 10);
        let mut g = flat_board(91_623, &[at(6, 10), objective], false);
        war(&mut g, 0, 1);
        let mut ai = on();
        ai.battlefront_observation = false;
        ai.enable_siege_rally_holds();
        let visible = ai.battlefront_visibility(&g, 0);
        let ring: Vec<Pos> = g
            .wdisk(objective, 3)
            .into_iter()
            .filter(|pos| (2..=3).contains(&g.wdist(*pos, objective)))
            .collect();
        let medoid = at(12, 10);
        let nearest = *ring
            .iter()
            .min_by_key(|pos| (g.wdist(**pos, medoid), **pos))
            .unwrap();
        let one_worse = *ring
            .iter()
            .find(|pos| g.wdist(**pos, medoid) == g.wdist(nearest, medoid) + 1)
            .expect("fixture: a ring tile one step farther");
        let far = *ring
            .iter()
            .max_by_key(|pos| (g.wdist(**pos, medoid), **pos))
            .unwrap();
        assert!(g.wdist(far, medoid) >= g.wdist(nearest, medoid) + 2);
        let held =
            |prior, fresh| ai.held_siege_rally(&g, 0, objective, medoid, &visible, prior, fresh);
        // A fresh pick better by less than the margin does not move the force.
        assert_eq!(held(one_worse, nearest), one_worse);
        // A clearly better one does.
        assert_eq!(held(far, nearest), nearest);
        // A prior off the ring (the row's tile) never holds.
        assert_eq!(held(objective, nearest), nearest);
    }

    /// See `far_side`: a siege across a bay rallies where the army can walk,
    /// on the near side of the land road around the water, not on the
    /// straight-line approach that lies across it (Bristol, game 37).
    #[test]
    fn a_siege_across_a_bay_rallies_on_the_land_road() {
        let objective = at(24, 10);
        let approach = at(12, 10);
        let mut g = flat_board(91_624, &[at(4, 10), objective], false);
        war(&mut g, 0, 1);
        // A bay of water columns 16-21, closed except a land bridge at the
        // southern rows.
        for tile in g.map.tiles.values_mut() {
            let (col, row) = crate::hex::axial_to_offset(tile.pos.0, tile.pos.1);
            if (16..=21).contains(&col) && row < 18 {
                tile.terrain = name!("coast");
            }
        }
        let mut ai = on();
        ai.battlefront_observation = false;
        let visible = ai.battlefront_visibility(&g, 0);
        let rally = ai.far_side(&g, 0, objective, approach, &visible, true);
        let land = land_steps(&g, approach, SIEGE_RALLY_LAND_REACH);
        let nearest = g
            .wdisk(objective, 3)
            .into_iter()
            .filter(|pos| g.wdist(*pos, objective) >= 2)
            .filter_map(|pos| land.get(&pos).copied())
            .min()
            .expect("the ring is reachable around the bay");
        let steps = *land.get(&rally).expect("the rally is reachable by land");
        assert!(
            steps <= nearest + SIEGE_RALLY_LAND_SLACK,
            "rally {rally:?} at {steps} steps, nearest {nearest}"
        );
    }

    #[test]
    fn defensive_rally_can_still_shelter_beyond_the_objective() {
        let objective = at(24, 10);
        let approach = at(12, 10);
        let mut g = flat_board(91_621, &[objective, at(6, 10)], false);
        war(&mut g, 0, 1);
        spawn(&mut g, "warrior", 1, at(22, 10));
        let mut ai = on();
        ai.battlefront_observation = false;
        let visible = ai.battlefront_visibility(&g, 0);
        let rally = ai.far_side(&g, 0, objective, approach, &visible, false);
        assert!(g.wdist(approach, rally) > g.wdist(approach, objective));
    }

    #[test]
    fn siege_rally_keeps_the_only_land_when_no_approach_ring_exists() {
        let objective = at(24, 10);
        let approach = at(12, 10);
        let landing = at(27, 10);
        let mut g = flat_board(91_622, &[at(6, 10), objective], false);
        war(&mut g, 0, 1);
        spawn(&mut g, "warrior", 1, objective);
        for pos in g.wdisk(objective, 3) {
            if g.wdist(pos, objective) >= 2 && pos != landing {
                g.map.tiles.get_mut(&pos).unwrap().terrain = name!("coast");
            }
        }
        let mut ai = on();
        ai.battlefront_observation = false;
        let visible = ai.battlefront_visibility(&g, 0);
        assert_eq!(
            ai.far_side(&g, 0, objective, approach, &visible, true),
            landing
        );
    }

    /// Two cities under pressure at once produce two Defend rows, and both
    /// are served — the argmax-flip failure of `threatened_city` is gone.
    #[test]
    fn two_pressured_cities_produce_two_defend_rows_both_served() {
        let mut g = flat_board(3, &[at(6, 8), at(30, 8)], false);
        war(&mut g, 0, 1);
        let second = g.found_city_for(0, at(6, 16), None);
        let first = city_of(&g, 0, at(6, 8));
        // Two enemy warriors at each city, and two of ours beside each.
        for pos in [at(8, 8), at(7, 9)] {
            spawn(&mut g, "warrior", 1, pos);
        }
        for pos in [at(8, 16), at(7, 17)] {
            spawn(&mut g, "warrior", 1, pos);
        }
        let ours_first: Vec<u32> = [at(5, 8), at(5, 9)]
            .iter()
            .map(|pos| spawn(&mut g, "warrior", 0, *pos))
            .collect();
        let ours_second: Vec<u32> = [at(5, 16), at(5, 17)]
            .iter()
            .map(|pos| spawn(&mut g, "warrior", 0, *pos))
            .collect();
        let mut ai = on();
        let plan = conquest(&g, None);
        assert!(AdvancedAi::city_pressure(&g, 0, first) >= BASTION_PRESSURE);
        assert!(AdvancedAi::city_pressure(&g, 0, second) >= BASTION_PRESSURE);
        ai.rebuild_force_groups(&g, 0, &plan);
        let defend_first =
            row(&ai, ObjectiveKey::Defend(first)).expect("a Defend row for the first city");
        let defend_second =
            row(&ai, ObjectiveKey::Defend(second)).expect("a Defend row for the second city");
        assert!(defend_first.deadline.is_some() && defend_second.deadline.is_some());
        let force_first = force_for(&ai, ObjectiveKey::Defend(first)).expect("served");
        let force_second = force_for(&ai, ObjectiveKey::Defend(second)).expect("served");
        assert!(force_first.units.iter().all(|uid| ours_first.contains(uid)));
        assert!(force_second
            .units
            .iter()
            .all(|uid| ours_second.contains(uid)));
        assert!(!force_first.units.is_empty() && !force_second.units.is_empty());
        // And the projection: one group per force, standing at its own city
        // and holding it or engaging the threat beside it.
        assert_eq!(ai.force_groups.len(), 2);
        for group in &ai.force_groups {
            assert!(matches!(
                group.posture,
                ForcePosture::Hold | ForcePosture::Engage
            ));
            assert!(group.anchor == g.cities[&first].pos || group.anchor == g.cities[&second].pos);
            assert!(g.wdist(group.objective, group.anchor) <= THREAT_RELIEF_RADIUS + 2);
        }
    }

    /// A row served first keeps its need: a lower row cannot strip it.
    #[test]
    fn a_force_is_not_stripped_below_its_need_by_a_lower_row() {
        let mut g = flat_board(5, &[at(6, 8), at(30, 8)], false);
        war(&mut g, 0, 1);
        let home = city_of(&g, 0, at(6, 8));
        // Three enemy warriors at our city: a Defend that needs everyone.
        for pos in [at(8, 8), at(7, 9), at(7, 7)] {
            spawn(&mut g, "warrior", 1, pos);
        }
        // One enemy warrior in the field, fifteen tiles out, seen by a scout
        // of ours (no body for a fight): a Destroy row with nothing free.
        let stray = spawn(&mut g, "warrior", 1, at(18, 14));
        let scout = spawn(&mut g, "scout", 0, at(16, 14));
        let ours: Vec<u32> = [at(5, 8), at(5, 9), at(4, 8)]
            .iter()
            .map(|pos| spawn(&mut g, "warrior", 0, *pos))
            .collect();
        let mut ai = on();
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        let board = ai.objective_board();
        let defend = board
            .rows
            .iter()
            .position(|row| row.key == ObjectiveKey::Defend(home))
            .expect("a Defend row");
        let destroy = board
            .rows
            .iter()
            .position(|row| row.key == ObjectiveKey::Destroy(stray))
            .expect("a Destroy row for the stray");
        assert!(defend < destroy, "the Defend ranks above the Destroy");
        let force = force_for(&ai, ObjectiveKey::Defend(home)).expect("served");
        assert_eq!(force.units, ours, "every warrior holds the city");
        assert!(
            force_for(&ai, ObjectiveKey::Destroy(stray)).is_none(),
            "nothing left to strip"
        );
        assert!(!force.units.contains(&scout));
        assert!(ai
            .requisitions()
            .iter()
            .any(|req| req.kind == ObjectiveKind::Destroy));
    }

    /// A Domination war's surplus marches with the campaign: the Siege row
    /// is met on paper by its bill, but every other body used to wait at the
    /// Reserve tile. Two stay home; the rest join the siege force. Another
    /// lane, or a Domination seat at peace, keeps the old Reserve.
    #[test]
    fn a_domination_wars_surplus_joins_the_top_siege_and_keeps_two_home() {
        let mut g = flat_board(91_640, &[at(6, 8), at(30, 8)], false);
        let target = city_of(&g, 1, at(30, 8));
        let ours: Vec<u32> = (0..8)
            .map(|index| spawn(&mut g, "warrior", 0, at(8 + index % 4, 7 + index / 4)))
            .collect();
        let plan = conquest(&g, Some(target));
        let run = |g: &Game, mut ai: AdvancedAi| {
            ai.enable_objective_board();
            ai.battlefront_observation = false;
            ai.rebuild_force_groups(g, 0, &plan);
            let siege = force_for(&ai, ObjectiveKey::Siege(target)).map_or(0, |f| f.units.len());
            let reserve = force_for(&ai, ObjectiveKey::Reserve).map_or(0, |f| f.units.len());
            (siege, reserve)
        };

        let mut at_war = g.clone();
        war(&mut at_war, 0, 1);
        let (bill_only, home) = run(&at_war, AdvancedAi::new());
        assert!(
            home > CAMPAIGN_SURPLUS_HOME_KEEP,
            "the bill leaves a surplus: {home}"
        );
        assert_eq!(
            bill_only + home,
            ours.len(),
            "every warrior is on the board"
        );

        let (siege, reserve) = run(&at_war, AdvancedAi::targeting(VictoryTarget::Domination));
        assert_eq!(reserve, CAMPAIGN_SURPLUS_HOME_KEEP);
        assert_eq!(siege, ours.len() - CAMPAIGN_SURPLUS_HOME_KEEP);

        let peace = run(&g, AdvancedAi::targeting(VictoryTarget::Domination));
        assert!(
            peace.1 > CAMPAIGN_SURPLUS_HOME_KEEP,
            "no campaign surplus without a war: {peace:?}"
        );
    }

    /// `siege-needs-a-breaker`: a walled Siege row asks for its guns by the
    /// wall still standing, counts only guns fit to fire, keeps infantry home
    /// rather than the guns, and takes the Siege Tower that opens its walls.
    /// Live King civvis-20261003T135713Z: Kwadukuza's row held one healing
    /// Bombard while two fresh ones and the Tower stood in the Reserve.
    #[test]
    fn a_walled_siege_row_claims_its_guns_and_the_tower_that_opens_its_walls() {
        let mut g = flat_board(91_641, &[at(6, 8), at(30, 8)], false);
        war(&mut g, 0, 1);
        let target = city_of(&g, 1, at(30, 8));
        let walled = g.cities.get_mut(&target).unwrap();
        walled.buildings = vec![name!("walls"), name!("medieval_walls")];
        walled.wall_hp = 200;
        // The guns and the Tower are the newest units, beside home.
        let guns: Vec<u32> = [at(7, 8), at(7, 9)]
            .iter()
            .map(|pos| spawn(&mut g, "bombard", 0, *pos))
            .collect();
        let tower = spawn(&mut g, "siege_tower", 0, at(6, 9));
        let infantry: Vec<u32> = (0..6)
            .map(|index| spawn(&mut g, "man_at_arms", 0, at(9 + index % 3, 7 + index / 3)))
            .collect();
        let plan = conquest(&g, Some(target));
        let run = |ai: &mut AdvancedAi| {
            ai.enable_objective_board();
            ai.battlefront_observation = false;
            ai.rebuild_force_groups(&g, 0, &plan);
            let units = |key| force_for(ai, key).map_or(Vec::new(), |force| force.units.clone());
            (
                units(ObjectiveKey::Siege(target)),
                units(ObjectiveKey::Reserve),
            )
        };

        let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
        let (_, home) = run(&mut off);
        assert!(
            home.contains(&tower),
            "a Tower is no surplus body: {home:?}"
        );
        assert!(
            guns.iter().any(|gun| home.contains(gun)),
            "the newest guns stay home"
        );

        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_siege_needs_a_breaker();
        let row = ai.siege_requirement(&g, 0, target);
        assert_eq!(row.siege, 2, "two guns against 200 walls");
        let (siege, home) = run(&mut ai);
        assert!(guns.iter().all(|gun| siege.contains(gun)), "{siege:?}");
        assert!(siege.contains(&tower), "{siege:?}");
        assert_eq!(home.len(), CAMPAIGN_SURPLUS_HOME_KEEP);
        assert!(home.iter().all(|uid| infantry.contains(uid)), "{home:?}");

        // A gun the planner holds out to heal is a body, not the gun.
        let mut healing = AdvancedAi::targeting(VictoryTarget::Domination);
        healing.enable_siege_needs_a_breaker();
        healing.battle_planner_recovering.insert(guns[0]);
        healing.enable_objective_board();
        healing.battlefront_observation = false;
        healing.rebuild_force_groups(&g, 0, &plan);
        assert!(healing
            .requisitions()
            .iter()
            .any(|req| req.kind == ObjectiveKind::Siege && req.unmet.siege == 1));
    }

    /// A task force keeps its id across turns and across the death of its
    /// lowest-id member.
    #[test]
    fn a_task_force_id_survives_the_death_of_its_lowest_member() {
        let mut g = flat_board(7, &[at(6, 8), at(30, 8)], false);
        war(&mut g, 0, 1);
        let home = city_of(&g, 0, at(6, 8));
        for pos in [at(8, 8), at(7, 9)] {
            spawn(&mut g, "warrior", 1, pos);
        }
        let ours: Vec<u32> = [at(5, 8), at(5, 9), at(4, 8)]
            .iter()
            .map(|pos| spawn(&mut g, "warrior", 0, *pos))
            .collect();
        let mut ai = on();
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        let before = force_for(&ai, ObjectiveKey::Defend(home))
            .expect("served")
            .clone();
        // Two warriors meet the need; the third is the reserve.
        assert_eq!(before.units, ours[..2].to_vec());
        assert!(force_for(&ai, ObjectiveKey::Reserve)
            .is_some_and(|reserve| reserve.units == vec![ours[2]]));
        let lowest = *before.units.iter().min().unwrap();
        g.remove_unit(lowest);
        g.turn += 1;
        ai.rebuild_force_groups(&g, 0, &plan);
        let after = force_for(&ai, ObjectiveKey::Defend(home)).expect("still served");
        assert_eq!(after.id, before.id, "the force's id is stable");
        assert!(!after.units.contains(&lowest));
        // The row is short again, so the reserve warrior is pulled in.
        assert_eq!(after.units, vec![ours[1], ours[2]]);
        assert_eq!(ai.census.board_reassignments, 1, "one unit changed row");
        let group = ai
            .force_groups
            .iter()
            .find(|group| group.id == before.id)
            .expect("the group carries the force's id");
        assert_eq!(group.units, after.units);
    }

    /// Last turn's Reserve stays in the Reserve. Its members are seeded as
    /// assigned to the Reserve, and the Reserve is rewritten from the
    /// leftovers, which used to drop them from every force on alternate turns.
    #[test]
    fn the_reserve_keeps_its_members_from_turn_to_turn() {
        let mut g = flat_board(7, &[at(6, 8), at(30, 8)], false);
        let ours: Vec<u32> = [at(5, 8), at(5, 9), at(4, 8)]
            .iter()
            .map(|pos| spawn(&mut g, "warrior", 0, *pos))
            .collect();
        let mut ai = on();
        let plan = conquest(&g, None);
        for _ in 0..3 {
            ai.rebuild_force_groups(&g, 0, &plan);
            let reserve = force_for(&ai, ObjectiveKey::Reserve).expect("a reserve");
            assert_eq!(reserve.units, ours, "turn {}", g.turn);
            g.turn += 1;
        }
    }

    /// The surplus is found on a persistent board too: an army that sat in
    /// the peacetime Reserve joins the siege when the war opens, not only one
    /// a fresh board allocates.
    #[test]
    fn a_peacetime_reserve_joins_the_siege_when_the_war_opens() {
        let mut g = flat_board(91_640, &[at(6, 8), at(30, 8)], false);
        let target = city_of(&g, 1, at(30, 8));
        let ours: Vec<u32> = (0..8)
            .map(|index| spawn(&mut g, "warrior", 0, at(8 + index % 4, 7 + index / 4)))
            .collect();
        let plan = conquest(&g, Some(target));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_objective_board();
        ai.battlefront_observation = false;
        ai.rebuild_force_groups(&g, 0, &plan);
        let reserve = force_for(&ai, ObjectiveKey::Reserve).map_or(0, |f| f.units.len());
        assert!(
            reserve > CAMPAIGN_SURPLUS_HOME_KEEP,
            "peace keeps the army home: {reserve}"
        );

        war(&mut g, 0, 1);
        g.turn += 1;
        ai.rebuild_force_groups(&g, 0, &plan);
        let siege = force_for(&ai, ObjectiveKey::Siege(target)).map_or(0, |f| f.units.len());
        let reserve = force_for(&ai, ObjectiveKey::Reserve).map_or(0, |f| f.units.len());
        assert_eq!(reserve, CAMPAIGN_SURPLUS_HOME_KEEP, "two stay home");
        assert_eq!(
            siege,
            ours.len() - CAMPAIGN_SURPLUS_HOME_KEEP,
            "the rest march"
        );
    }

    /// A Siege row asks the campaign's own bill times the margin, with a
    /// melee taker and siege while the walls stand.
    #[test]
    fn a_siege_rows_requirement_is_the_campaign_bill_times_the_margin_with_a_taker() {
        let mut g = flat_board(9, &[at(6, 8), at(20, 8)], false);
        war(&mut g, 0, 1);
        let target = city_of(&g, 1, at(20, 8));
        g.cities.get_mut(&target).unwrap().wall_hp = 50;
        for pos in [at(21, 8), at(19, 8)] {
            spawn(&mut g, "warrior", 1, pos);
        }
        for pos in [at(8, 8), at(8, 9), at(7, 8), at(9, 8)] {
            spawn(&mut g, "warrior", 0, pos);
        }
        let mut ai = on();
        let plan = conquest(&g, Some(target));
        ai.rebuild_force_groups(&g, 0, &plan);
        let siege = row(&ai, ObjectiveKey::Siege(target)).expect("a Siege row");
        let appraisal = ai.appraise_neighbour(&g, 0, 1).expect("a neighbour");
        let army = ai.campaign_field_army(&g, 0);
        let average = AdvancedAi::campaign_strength_of(&g, &army) / army.len() as f64;
        let bill = ai.campaign_city_requirement(&g, 0, target, &appraisal, average);
        assert!((siege.requirement.strength - bill.strength * SIEGE_MARGIN).abs() < 1e-9);
        assert_eq!(siege.requirement.melee, 1, "a melee taker");
        assert_eq!(siege.requirement.siege, 1, "siege while the walls stand");
        assert!(siege.value > 0.0);
        let force = force_for(&ai, ObjectiveKey::Siege(target)).expect("a siege force");
        assert!(!force.units.is_empty());
        assert!(ai
            .force_groups
            .iter()
            .any(|group| group.objective == g.cities[&target].pos));
    }

    /// `siege-ranged-floor`: the Siege row asks three shooters and five
    /// bodies whatever its bill; off, the shipped requirement stands.
    #[test]
    fn the_ranged_floor_asks_three_shooters_of_a_siege() {
        let mut g = flat_board(9, &[at(6, 8), at(20, 8)], false);
        war(&mut g, 0, 1);
        let target = city_of(&g, 1, at(20, 8));
        let mut ai = on();
        assert_eq!(ai.siege_requirement(&g, 0, target).ranged, 0);
        assert_eq!(ai.siege_requirement(&g, 0, target).bodies, 0);
        ai.enable_siege_ranged_floor();
        let need = ai.siege_requirement(&g, 0, target);
        assert_eq!(need.ranged, SIEGE_RANGED_FLOOR);
        assert_eq!(need.bodies, SIEGE_BODY_FLOOR);
        assert_eq!(need.melee, 1, "the taker stays");
    }

    /// A Defend whose deadline is inside the relief time outranks a Siege of
    /// far higher value.
    #[test]
    fn a_defend_inside_relief_time_outranks_a_siege_of_higher_value() {
        let mut g = flat_board(13, &[at(6, 8), at(30, 8)], false);
        war(&mut g, 0, 1);
        let home = city_of(&g, 0, at(6, 8));
        let target = city_of(&g, 1, at(30, 8));
        // Their capital is worth a great deal…
        {
            let city = g.cities.get_mut(&target).unwrap();
            city.pop = 20;
            for _ in 0..3 {
                city.buildings.push(name!("monument"));
            }
        }
        // …and ours is under the gun, taking damage.
        for pos in [at(8, 8), at(7, 9), at(7, 7)] {
            spawn(&mut g, "warrior", 1, pos);
        }
        let ours: Vec<u32> = [at(5, 8), at(5, 9), at(18, 8)]
            .iter()
            .map(|pos| spawn(&mut g, "warrior", 0, *pos))
            .collect();
        let mut ai = on();
        let plan = conquest(&g, Some(target));
        ai.rebuild_force_groups(&g, 0, &plan);
        // A turn of damage gives the Defend its rate and deadline.
        g.cities.get_mut(&home).unwrap().hp = 140;
        g.cities.get_mut(&home).unwrap().last_attacked = g.turn;
        g.turn += 1;
        ai.rebuild_force_groups(&g, 0, &plan);
        let board = ai.objective_board();
        let defend = board
            .rows
            .iter()
            .position(|row| row.key == ObjectiveKey::Defend(home))
            .expect("Defend");
        let siege = board
            .rows
            .iter()
            .position(|row| row.key == ObjectiveKey::Siege(target))
            .expect("Siege");
        assert!(
            board.rows[siege].value > board.rows[defend].value,
            "the siege is worth more"
        );
        assert!(
            board.rows[defend].urgent,
            "the deadline is inside the relief time"
        );
        assert!(defend < siege, "and the Defend ranks first");
        assert!(board.rows[defend]
            .deadline
            .is_some_and(|deadline| deadline >= DEFEND_DEADLINE_FLOOR));
        // The far warrior is pulled home by the urgent Defend.
        let force = force_for(&ai, ObjectiveKey::Defend(home)).expect("served");
        assert!(
            force.units.contains(&ours[2]),
            "an urgent Defend pulls anyone"
        );
    }

    /// A near camp with no guard in sight asks for two bodies and a guard's
    /// strength; a far one keeps the plain rule.
    #[test]
    fn a_near_camp_asks_for_a_real_party_even_when_its_guard_is_unseen() {
        let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
        let near = at(12, 10);
        g.barb_camps.insert(near, g.turn);
        assert!(g.wdist(near, at(6, 8)) <= CAMP_NEAR_RADIUS);
        spawn(&mut g, "warrior", 0, at(7, 8));
        let mut ai = on();
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        let near_row = row(&ai, ObjectiveKey::Camp(near)).expect("a ClearCamp row");
        assert_eq!(near_row.requirement.bodies, CAMP_NEAR_BODIES);
        assert!(near_row.requirement.strength >= CAMP_UNSEEN_GUARD_STRENGTH * CAMP_MARGIN - 1e-9);
        let far = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| {
                let d = g.wdist(*pos, at(6, 8));
                d > CAMP_NEAR_RADIUS
                    && d <= CAMP_RADIUS
                    && g.wdist(*pos, at(30, 8)) > g.wdist(*pos, at(6, 8)) + 4
                    && g.city_at(*pos).is_none()
                    && g.map
                        .get(*pos)
                        .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            })
            .expect("a tile in the outer camp band");
        g.barb_camps.clear();
        g.barb_camps.insert(far, g.turn);
        let beside = g
            .nbrs(far)
            .into_iter()
            .find(|pos| g.unit_ids_at(*pos).is_empty())
            .unwrap();
        spawn(&mut g, "warrior", 0, beside);
        g.turn += 1;
        ai.rebuild_force_groups(&g, 0, &plan);
        let far_row = row(&ai, ObjectiveKey::Camp(far)).expect("a far ClearCamp row");
        assert_eq!(
            far_row.requirement.bodies, 0,
            "a far camp keeps the plain rule"
        );
    }

    /// `home-war-calls-off-the-camp`: with a major's army at our capital and
    /// its Defend row short, the board posts no ClearCamp row; off, it does.
    /// Barbarian raiders alone at the capital never call the camp off.
    #[test]
    fn a_home_war_calls_off_the_camp() {
        let board = |gene: bool, raiders: bool| {
            let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
            war(&mut g, 0, 1);
            let home = city_of(&g, 0, at(6, 8));
            let camp = at(12, 10);
            g.barb_camps.insert(camp, g.turn);
            let attacker = if raiders {
                g.barb_pid.expect("barbarians")
            } else {
                1
            };
            for pos in [at(7, 8), at(7, 9), at(7, 7)] {
                spawn(&mut g, "warrior", attacker, pos);
            }
            spawn(&mut g, "warrior", 0, at(11, 10));
            let mut ai = on();
            if gene {
                ai.enable_home_war_calls_off_the_camp();
            }
            let plan = conquest(&g, None);
            ai.rebuild_force_groups(&g, 0, &plan);
            g.cities.get_mut(&home).unwrap().hp = 140;
            g.cities.get_mut(&home).unwrap().last_attacked = g.turn;
            g.turn += 1;
            ai.rebuild_force_groups(&g, 0, &plan);
            let defend = row(&ai, ObjectiveKey::Defend(home))
                .expect("a Defend row")
                .requirement
                .strength;
            assert!(defend > 0.0, "the Defend row is short");
            row(&ai, ObjectiveKey::Camp(camp)).is_some()
        };
        assert!(board(false, false), "off, the camp keeps its row");
        assert!(!board(true, false), "on, a major's army calls it off");
        assert!(board(true, true), "raiders alone leave the camp row");
    }

    /// Under `early-conquest-opening` a Scout is never recruited for a
    /// Destroy row, whatever its strength reads.
    #[test]
    fn the_opening_keeps_its_scout_out_of_destroy_rows() {
        let assigned = |opening: bool| {
            let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
            let barb = g.barb_pid.expect("barbarians");
            let enemy = spawn(&mut g, "scout", barb, at(10, 8));
            let ours = spawn(&mut g, "scout", 0, at(9, 8));
            g.units.get_mut(&ours).unwrap().hp = 100;
            let mut ai = on();
            if opening {
                ai.enable_early_conquest_opening();
            }
            let plan = conquest(&g, None);
            ai.rebuild_force_groups(&g, 0, &plan);
            let _ = enemy;
            ai.objective_board()
                .forces
                .iter()
                .filter(|force| !matches!(force.objective_key, ObjectiveKey::Reserve))
                .any(|force| force.units.contains(&ours))
        };
        assert!(!assigned(true), "the opening's scout takes no fight row");
    }

    /// A camp within nine of a city is a row before turn 100 and not after.
    #[test]
    fn a_camp_within_nine_is_a_row_before_turn_100_and_not_after() {
        let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
        let camp = at(12, 10);
        g.barb_camps.insert(camp, g.turn);
        assert!(g.wdist(camp, at(6, 8)) <= CAMP_RADIUS);
        spawn(&mut g, "warrior", 0, at(7, 8));
        spawn(&mut g, "warrior", 0, at(7, 9));
        let mut ai = on();
        let plan = conquest(&g, None);
        g.turn = g.standard_duration(CAMP_TURN_LIMIT) - 1;
        ai.rebuild_force_groups(&g, 0, &plan);
        let camp_row = row(&ai, ObjectiveKey::Camp(camp)).expect("a ClearCamp row before turn 100");
        assert_eq!(camp_row.kind, ObjectiveKind::ClearCamp);
        assert!(
            (camp_row.value - CAMP_VALUE).abs() < 1e-9,
            "an unguarded camp is worth the base"
        );
        assert_eq!(camp_row.requirement.melee, 1);
        let force = force_for(&ai, ObjectiveKey::Camp(camp)).expect("a force walks to it");
        assert_eq!(force.doctrine_state, ForcePosture::Advance);
        g.turn = g.standard_duration(CAMP_TURN_LIMIT);
        ai.rebuild_force_groups(&g, 0, &plan);
        assert!(
            row(&ai, ObjectiveKey::Camp(camp)).is_none(),
            "no row after turn 100"
        );
        assert!(ai
            .objective_board()
            .forces
            .iter()
            .all(|force| force.objective_key == ObjectiveKey::Reserve));
    }

    /// On an arena — `central_position`, our army between two hostile
    /// bodies — the board raises one land force, not one per body: nothing
    /// is coming, so a force under its row's bill joins the top force and so
    /// do the leftovers, and nothing stands still.
    #[test]
    fn on_an_arena_the_army_is_one_force_and_nothing_stands_still() {
        let g = crate::doctrine::build(
            crate::doctrine::position("central_position").expect("known"),
            3,
        )
        .expect("buildable");
        assert!(g.is_arena());
        let mut ai = on();
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        let land: Vec<&TaskForce> = ai
            .objective_board()
            .forces
            .iter()
            .filter(|force| force.domain == ForceDomain::Land)
            .collect();
        assert_eq!(land.len(), 1, "one land force on an arena");
        assert!(!land[0].units.is_empty());
        assert!(land[0].units.iter().all(|uid| g.units[uid].owner == 0));
        assert!(ai
            .force_groups
            .iter()
            .all(|group| matches!(group.posture, ForcePosture::Engage | ForcePosture::Advance)));
    }

    /// A settler outside our borders is an Escort row; its shortfall is a
    /// requisition.
    #[test]
    fn a_settler_outside_the_borders_is_an_escort_row_and_a_requisition() {
        let mut g = flat_board(19, &[at(6, 8), at(30, 8)], false);
        let settler = spawn(&mut g, "settler", 0, at(16, 14));
        assert!(!inside_borders(&g, 0, at(16, 14)));
        let mut ai = on();
        let plan = conquest(&g, None);
        ai.rebuild_force_groups(&g, 0, &plan);
        let escort = row(&ai, ObjectiveKey::Escort(settler)).expect("an Escort row");
        let cost = g.rules.units.get("settler").unwrap().cost;
        assert!((escort.value - (cost + SETTLER_PREMIUM)).abs() < 1e-9);
        assert_eq!(escort.requirement.melee, 1);
        let requisitions = ai.requisitions();
        assert!(requisitions
            .iter()
            .any(|req| req.kind == ObjectiveKind::Escort && req.count == 1));
    }

    /// `siege-at-the-walls-dies-first`: a Catapult in reach of our capital
    /// stands the Siege row down outside a Conquest plan, so the army stays
    /// home; a Conquest plan keeps its siege, and off nothing changes.
    #[test]
    fn a_gun_at_our_walls_stands_the_siege_down() {
        let mut g = flat_board(91_650, &[at(6, 8), at(30, 8)], false);
        war(&mut g, 0, 1);
        let target = city_of(&g, 1, at(30, 8));
        let capital = g.cities[&city_of(&g, 0, at(6, 8))].pos;
        for index in 0..6 {
            spawn(&mut g, "warrior", 0, at(8 + index % 3, 7 + index / 3));
        }
        let gun_at = g
            .wdisk(capital, 2)
            .into_iter()
            .filter(|pos| g.wdist(*pos, capital) == 2 && g.unit_ids_at(*pos).is_empty())
            .min()
            .expect("a free tile two from the capital");
        spawn(&mut g, "catapult", 1, gun_at);
        let recovery = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            ..conquest(&g, Some(target))
        };
        let siege = |ai: AdvancedAi, plan: &StrategicPlan| {
            let mut ai = ai;
            ai.enable_objective_board();
            ai.battlefront_observation = false;
            ai.rebuild_force_groups(&g, 0, plan);
            (
                row(&ai, ObjectiveKey::Siege(target)).is_some(),
                force_for(&ai, ObjectiveKey::Siege(target)).map_or(0, |f| f.units.len()),
            )
        };
        let gene = || {
            let mut ai = AdvancedAi::new();
            ai.enable_siege_at_the_walls_dies_first();
            ai
        };
        assert!(siege(AdvancedAi::new(), &recovery).0, "off: the row stands");
        assert_eq!(siege(gene(), &recovery), (false, 0), "on: it stands down");
        assert!(
            siege(gene(), &conquest(&g, Some(target))).0,
            "a Conquest plan keeps its siege"
        );
        let mut quiet = g.clone();
        let gun = quiet.unit_ids_at(gun_at)[0];
        quiet.remove_unit(gun);
        let mut ai = gene();
        ai.enable_objective_board();
        ai.battlefront_observation = false;
        ai.rebuild_force_groups(&quiet, 0, &recovery);
        assert!(
            row(&ai, ObjectiveKey::Siege(target)).is_some(),
            "no gun, no stand-down"
        );
    }
}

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
mod capital_defender_tests;

#[cfg(test)]
mod early_city_last_melee_tests;

#[cfg(test)]
mod camp_stall_tests;

#[cfg(test)]
mod reserve_march_tests;
