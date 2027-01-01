//! The capture forecast: the chance a siege force takes its city within each
//! of the next [`HORIZON`] turns, the units it should expect to lose doing
//! it, and the one extra unit that would raise that chance most.
//!
//! Two opt-in genes read it, both off and byte-identical when off:
//!
//! - `assault-forecast-is-read` computes it for every siege the train
//!   assesses and writes one `Military/Decision` journal line. It changes no
//!   decision; it is there to calibrate the forecast on live games.
//! - `siege-goes-on-the-forecast` (implies the reading) lets the train act on
//!   it in `assess_siege`: Stage moves to Invest when P(capture within
//!   [`GO_HORIZON`]) reaches [`GO_P`] whatever the bill, the breaker and the
//!   damage budget say; a forecast at or above [`HOLD_P`] vetoes the invested
//!   train's abort; [`HOPELESS_STREAK`] gathered assessments in a row under
//!   [`HOPELESS_P`] that no one more unit would lift stand the siege down for
//!   [`HOPELESS_STAND_DOWN_TURNS`] (the train does not muster for it and the
//!   Objective Board leaves its row out); and the board ranks Siege rows by
//!   value × P / expected turns.
//!
//! Why: over 62 live Deity games on 2026-11-12 the siege planner made 873
//! decisions, 795 of them `stage` (631 reading "nothing to open the walls"),
//! and over 45 games the seat was at war with an unwalled city in reach on
//! 408 war-turns and took one. Both siege bills (`siege_bill` and the
//! campaign bill behind `siege_requirement`) are linear strength sums, and the
//! Stage -> Invest gate is a conjunction of them patched by a dozen genes;
//! none of it is a probability of taking the city.
//!
//! **The model** is a Game-free board
//! (`fight_model::model`): exact dice with the wound penalty, walls routing
//! blows by `city_take_damage`'s rule, the city's strike, its heal unless
//! besieged, garrison, zones of control and capture, with every strength read
//! once from the engine (`Game::melee_pair_bases` and its kin). The board is
//! every tile within [`GROUND_RADIUS`] of the city. Both sides play the Press
//! posture for [`HORIZON`] turns, [`ROLLOUTS`] times on common dice. A member
//! of the force, or a hostile in sight within [`HOSTILE_REACH`], that stands
//! off the board walks in: it enters on the edge tile its cheapest route
//! reaches, at the end of the turn that route takes (movement costs from
//! `Game::battle_step_cost`, a reverse search from the edge), and is never
//! dropped while it can arrive inside the horizon. The forecast drives
//! `Sim::side_turn` itself and places arrivals on its state. Our side walks
//! to the city when no enemy soldier is left, our melee wait for the walls
//! to fall to the train's `MELEE_WALL_FRACTION` as the taker does
//! (`melee_breach_share`), and the enemy acts every turn ([`KNOBS`]).
//!
//! **What it is short of** is found by running the same rollouts again with
//! one hypothetical unit added, spawned on a clone of the board so the engine
//! reads its strengths: our best melee taker, our best siege gun, or one more
//! of the force's most common unit, entering when the force's median member
//! does. The kind whose addition raises P(capture within [`HORIZON`]) most,
//! by at least [`SHORT_OF_GAIN`], is named.
//!
//! **What it does not see:** units the city's owner will build or bring from
//! out of reach, units out of sight, ships and aircraft, a Battering Ram or
//! Siege Tower being killed on its way (it works from the turn its walk
//! would bring it beside the city), and promotions earned during the fight.
//! Its enemy is greedy on blow value. On 1,200 posed sieges
//! (`docs/ASSAULT_FORECAST.md`) it is right where it reads under 20% (4%
//! taken) and overconfident above 80% (44% taken as #5195 ran them, 81% with
//! the seats kept solvent): read it as "this force could take this city", not
//! "this train will". The reading gene is there to calibrate it on live
//! games.
//!
//! **For callers** (`docs/ASSAULT_FORECAST.md`, all callable with both genes
//! off): `assault_forecast` (at war), `assault_forecast_at_peace` (as if the
//! war began this turn), `assault_forecast_recruiting` (plus hypothetical
//! units arriving at the board's edge), `assault_corps_for` (the smallest
//! subset of a pool that reaches a chance), and the provisional
//! `AssaultForecast::calibrated_within`. A Battering Ram or Siege Tower in
//! the force works the engine's way (`Game::siege_support_effects`).
//!
//! A forecast is cached for the turn by the city's tile and the signature of
//! the force and the hostiles (kind, tile, health), so a turn pays once; the
//! hopeless streak is kept by the city's tile, as live city ids change
//! between frames.

use crate::shared_sort::SharedSort;
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::fight_model::dice::{blow_scale, CombatRules};
use super::fight_model::model::{
    Board, CitySpec, Sim, State, Unit, Weights, F_CAPTURES, F_IGNORES_ZOC, F_MELEE,
    F_MOVE_AND_FIRE, F_RANGED, F_SIEGE, F_WALL_SUPPORTED, F_ZOC, IMPASSABLE, MP, NO_CITY, NO_TILE,
    NO_UNIT, OURS, SUPPORT_RAM, SUPPORT_TOWER, THEIRS,
};
use super::AdvancedAi;
use crate::fast_map::FastMap;
use crate::game::{BattleWalk, City, Game, Item};
use crate::name::Name;
use crate::rules::UnitSpec;
use crate::think;
use crate::Pos;

/// Turns the forecast looks ahead: P(capture within k turns), k = 1..=12.
pub(crate) const HORIZON: usize = 12;
/// Rollouts per forecast, and per hypothetical variant on the same dice.
pub(crate) const ROLLOUTS: u32 = 64;
/// The board: every tile within this many of the city.
pub(crate) const GROUND_RADIUS: i32 = 4;
/// Hostiles in sight within this many tiles of the city join the fight.
pub(crate) const HOSTILE_REACH: i32 = 8;
/// The farthest a member may stand and still be routed in.
pub(crate) const ROUTE_REACH: i32 = 24;
/// Members read, nearest the city first.
pub(crate) const MAX_MEMBERS: usize = 20;
const MAX_HOSTILES: usize = 24;
/// The least gain in P(capture within the horizon) that names a unit the
/// force is short of.
pub(crate) const SHORT_OF_GAIN: f32 = 0.05;
/// A member on the board within this many turns counts as gathered.
const GATHERED_TURNS: u8 = 3;
/// A held-out unit's entry round.
const NEVER: u8 = u8::MAX;

/// `siege-goes-on-the-forecast`: Stage moves to Invest at or above this
/// P(capture within [`GO_HORIZON`]).
pub(crate) const GO_P: f32 = 0.55;
/// The horizon the go and hold readings use.
pub(crate) const GO_HORIZON: usize = 10;
/// At or above this P(capture within [`GO_HORIZON`]) an invested train does
/// not abort.
pub(crate) const HOLD_P: f32 = 0.4;
/// Under this P(capture within [`HORIZON`]) a gathered assessment is
/// hopeless.
pub(crate) const HOPELESS_P: f32 = 0.1;
/// Hopeless gathered assessments in a row that stand the siege down.
pub(crate) const HOPELESS_STREAK: u32 = 3;
/// How long a hopeless siege stays down.
pub(crate) const HOPELESS_STAND_DOWN_TURNS: u32 = 10;
/// A falling city (walls down, at most half its health) is never stood down.
const FALLING_CITY_HP: i32 = 100;

/// The extra unit a force is short of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortOf {
    Nothing,
    Taker,
    Breaker,
    Bodies,
}

impl ShortOf {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ShortOf::Nothing => "nothing",
            ShortOf::Taker => "taker",
            ShortOf::Breaker => "breaker",
            ShortOf::Bodies => "bodies",
        }
    }
}

/// One forecast of one siege.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AssaultForecast {
    /// P(captured by the end of our turn `k`) at index `k - 1`.
    pub(crate) by_turn: [f32; HORIZON],
    /// Own units expected lost before the capture or the horizon; zero where
    /// only the captures were asked for ([`Asked`]).
    pub(crate) units_lost: f32,
    /// The mean turn of the captures; `None` with none.
    pub(crate) mean_turn: Option<f32>,
    /// What one more unit would help most; `None` when not asked.
    pub(crate) short_of: Option<ShortOf>,
    /// Members on the board now, and members walking in.
    pub(crate) present: usize,
    pub(crate) arriving: usize,
    /// Members on the board within [`GATHERED_TURNS`] turns.
    pub(crate) gathered: usize,
    pub(crate) hostiles: usize,
    pub(crate) rollouts: u32,
    /// The city's health and walls at the end of each turn (after its
    /// owner's), averaged over the rollouts; a taken city counts zero. What
    /// a press on this board does to the city, turn by turn. All zero where
    /// only the captures were asked for ([`Asked`]).
    pub(crate) city_health: [f32; HORIZON],
}

impl AssaultForecast {
    /// P(capture within `turns` turns), `turns` clamped to `1..=HORIZON`.
    pub(crate) fn within(&self, turns: usize) -> f32 {
        self.by_turn[turns.clamp(1, HORIZON) - 1]
    }

    /// P(capture within [`HORIZON`]).
    pub(crate) fn p(&self) -> f32 {
        self.within(HORIZON)
    }

    pub(crate) fn members(&self) -> usize {
        self.present + self.arriving
    }

    /// Three in four of the members stand on the board within
    /// [`GATHERED_TURNS`]: a low reading is about the city, not the march.
    pub(crate) fn gathered(&self) -> bool {
        self.members() > 0 && self.gathered * 4 >= self.members() * 3
    }

    /// Captures per turn: P over the expected turn of a capture. The Siege
    /// row's rank weight under `siege-goes-on-the-forecast`.
    pub(crate) fn rate(&self) -> f64 {
        match self.mean_turn {
            Some(turn) if self.p() > 0.0 => f64::from(self.p()) / f64::from(turn.max(1.0)),
            _ => 0.0,
        }
    }

    /// PROVISIONAL. A conservative P(capture within `turns`) for a caller
    /// that turns the chance into an expected value, against a city whose
    /// wall pool is `walls`. A raw reading under [`CALIBRATED_FROM`] passes
    /// through: low readings were right. Above it the reading is pulled
    /// down, linearly, to the rate the high bin was realized at for that
    /// wall tier ([`HIGH_BIN_TAKEN`], `docs/ASSAULT_FORECAST.md`), and never
    /// raised. To be replaced once #5207 fixes the cause of the gap.
    #[allow(
        dead_code,
        reason = "an entry point for the Score lane's target board; no caller in this tree yet"
    )]
    pub(crate) fn calibrated_within(&self, turns: usize, walls: i32) -> f32 {
        let raw = self.within(turns);
        if raw < CALIBRATED_FROM {
            return raw;
        }
        let tier = if walls < 50 {
            0
        } else if walls < 150 {
            1
        } else if walls < 250 {
            2
        } else {
            3
        };
        let (_, read_high, taken) = HIGH_BIN_TAKEN[tier];
        let top = taken as f32 / read_high as f32;
        let calibrated = CALIBRATED_FROM
            + (raw - CALIBRATED_FROM) / (1.0 - CALIBRATED_FROM) * (top - CALIBRATED_FROM);
        calibrated.min(raw)
    }

    /// The first turn by which nine tenths of the horizon's chance is in.
    pub(crate) fn turn_by(&self) -> usize {
        let p = self.p();
        if p <= 0.0 {
            return HORIZON;
        }
        (1..=HORIZON)
            .find(|k| self.within(*k) >= 0.9 * p)
            .unwrap_or(HORIZON)
    }
}

/// `AssaultForecast::calibrated_within`: readings under this pass through.
pub(crate) const CALIBRATED_FROM: f32 = 0.2;
/// PROVISIONAL, `docs/ASSAULT_FORECAST.md`: of the 1,200 posed sieges with
/// solvent seats (#5207, CI run 43303003805 on c908fea4c6), per wall pool,
/// the sieges read at P(capture within 12) >= 0.8 and how many were taken
/// within 12 turns. A test holds these to the doc's table.
pub(crate) const HIGH_BIN_TAKEN: [(i32, u32, u32); 4] =
    [(0, 165, 141), (100, 113, 94), (200, 109, 86), (400, 86, 60)];

/// What a caller reads of a forecast. Its sieges are played no further than
/// that takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Asked {
    /// All of it, and what the force is short of.
    All,
    /// The chance of a capture turn by turn, and the captures' mean turn.
    Captures,
    /// What a siege under way asks ([`AdvancedAi::siege_forecast`]).
    Siege,
}

/// The turn's forecasts, by city tile, the force and hostile signature and
/// what was asked.
#[derive(Clone, Default)]
pub(crate) struct ForecastFrame {
    turn: u32,
    entries: BTreeMap<(Pos, u64, Asked), AssaultForecast>,
    corps: BTreeMap<(Pos, u64), CorpsSearch>,
    /// Forecasts computed (not served from the cache) this turn.
    pub(crate) computed: u32,
}

/// `siege-goes-on-the-forecast`: one city's run of hopeless readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HopelessRun {
    pub(crate) streak: u32,
    pub(crate) last: u32,
    /// Stood down while the turn is under this.
    pub(crate) down_until: u32,
}

/// The forecast's own settings on the model's board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Knobs {
    /// `Board::melee_breach_share`.
    pub(crate) melee_breach_share: f32,
    /// `Weights::enemy_aggression`.
    pub(crate) enemy_aggression: f32,
}

/// What the forecast plays: our melee wait for the breach as the train's
/// taker does (`siege_train::MELEE_WALL_FRACTION`), and the enemy acts on
/// every turn rather than half of them: on 1,200 posed sieges that
/// scored the better Brier at 12, 10 and 5 turns (`docs/ASSAULT_FORECAST.md`).
pub(crate) const KNOBS: Knobs = Knobs {
    melee_breach_share: super::siege_train::MELEE_WALL_FRACTION as f32,
    enemy_aggression: 1.0,
};

// CI scaffolding: the forecast settings this thread reads, `KNOBS` unless
// set.
#[cfg(test)]
thread_local! {
    pub(crate) static FORECAST_KNOBS: std::cell::Cell<Option<Knobs>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn knobs() -> Knobs {
    FORECAST_KNOBS.with(|k| k.get()).unwrap_or(KNOBS)
}

#[cfg(not(test))]
fn knobs() -> Knobs {
    KNOBS
}

/// CI scaffolding: variants of `siege-goes-on-the-forecast` for the
/// whole-world experiment (`world_tests`), set per thread. Outside tests,
/// and by default, the gene as written.
#[cfg(test)]
pub(crate) mod variant {
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) struct Variant {
        /// Hopeless readings in a row that stand a siege down; `None` is
        /// `HOPELESS_STREAK`.
        pub(crate) streak: Option<u32>,
        /// A reading under `HOPELESS_P` counts whatever one more unit would
        /// do.
        pub(crate) any_short_of: bool,
        /// The stand-down alone: no go, no held abort.
        pub(crate) stand_down_only: bool,
    }

    impl Variant {
        pub(crate) const MERGED: Variant = Variant {
            streak: None,
            any_short_of: false,
            stand_down_only: false,
        };
    }

    thread_local! {
        static VARIANT: Cell<Variant> = const { Cell::new(Variant::MERGED) };
    }

    pub(crate) fn set(variant: Variant) {
        VARIANT.with(|cell| cell.set(variant));
    }

    pub(crate) fn get() -> Variant {
        VARIANT.with(Cell::get)
    }
}

/// Gathered hopeless readings in a row that stand a siege down.
fn hopeless_streak() -> u32 {
    #[cfg(test)]
    {
        variant::get().streak.unwrap_or(HOPELESS_STREAK)
    }
    #[cfg(not(test))]
    {
        HOPELESS_STREAK
    }
}

/// Whether a hopeless reading needs no one more unit to lift it.
fn hopeless_needs_nothing_short() -> bool {
    #[cfg(test)]
    {
        !variant::get().any_short_of
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Whether the forecast's go and held abort act (the stand-down always does).
pub(super) fn forecast_goes_and_holds() -> bool {
    #[cfg(test)]
    {
        !variant::get().stand_down_only
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// A land soldier the model plays: no ships, aircraft or embarked units, as
/// `assault_forecast` reads one.
fn plays_on_land(g: &Game, uid: u32) -> bool {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    spec.class == "military"
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && !g.is_embarked(unit)
        && (spec.is_melee_capable() || spec.has_ranged_attack())
}

/// A land melee unit that can take a city: not a gun and not a shooter.
fn melee_taker(spec: &UnitSpec) -> bool {
    spec.class == "military"
        && !spec.siege
        && spec.is_melee_capable()
        && !spec.has_ranged_attack()
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

/// A land siege gun.
fn siege_gun(spec: &UnitSpec) -> bool {
    spec.class == "military" && spec.siege && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

#[inline]
fn mix(a: u64) -> u64 {
    let mut z = a.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// FNV-1a over the words given: deterministic on every machine.
fn fnv(words: impl Iterator<Item = u64>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for w in words {
        for byte in w.to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// The members the forecast reads: land soldiers of ours in `force`, nearest
/// the city first, within [`ROUTE_REACH`].
fn members_of(g: &Game, pid: usize, center: Pos, force: &[u32]) -> Vec<u32> {
    let mut members: Vec<u32> = force
        .iter()
        .copied()
        .filter(|uid| {
            g.units
                .get(uid)
                .is_some_and(|unit| unit.owner == pid && g.wdist(unit.pos, center) <= ROUTE_REACH)
                && plays_on_land(g, *uid)
        })
        .collect();
    members.sort_unstable();
    members.dedup();
    members.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, center), *uid));
    members.truncate(MAX_MEMBERS);
    members
}

/// The hostiles in sight within [`HOSTILE_REACH`] of the city, nearest first.
fn hostiles_of(g: &Game, pid: usize, center: Pos) -> Vec<u32> {
    let mut hostiles: Vec<u32> = g
        .units
        .values()
        .filter(|unit| {
            unit.owner != pid
                && g.wdist(unit.pos, center) <= HOSTILE_REACH
                && g.is_at_war(pid, unit.owner)
                && plays_on_land(g, unit.id)
                && g.unit_visible_to(unit.id, pid)
        })
        .map(|unit| unit.id)
        .collect();
    hostiles.sort_by_key_shared(|uid| (g.wdist(g.units[uid].pos, center), *uid));
    hostiles.truncate(MAX_HOSTILES);
    hostiles
}

fn signature(g: &Game, pid: usize, members: &[u32], hostiles: &[u32]) -> u64 {
    let unit_words = |uid: &u32| {
        let unit = &g.units[uid];
        [
            u64::from(unit.kind.id()),
            ((unit.pos.0 as u32 as u64) << 32) | (unit.pos.1 as u32 as u64),
            // A purchase can restore healing between two readings of the
            // same front, before anybody moves or gains hit points.
            unit.hp as u32 as u64 | (u64::from(g.unit_fuel_starved(unit)) << 32),
        ]
    };
    let mut ours: Vec<[u64; 3]> = members.iter().map(unit_words).collect();
    ours.sort_unstable();
    let mut theirs: Vec<[u64; 3]> = hostiles.iter().map(unit_words).collect();
    theirs.sort_unstable();
    fnv(std::iter::once(pid as u64)
        .chain(ours.into_iter().flatten())
        .chain(std::iter::once(u64::MAX))
        .chain(theirs.into_iter().flatten()))
}

/// Resumable reverse Dijkstra from the board's edge for one `(rep, reach)`.
///
/// Because every edge costs at least one twelfth, once a tile is popped from
/// the min-heap its `(cost, origin)` is final. Stopping immediately when the
/// last wanted tile is popped stores that tile in `deferred` so a subsequent
/// `settle` call on the same `(rep, reach)` expands its outgoing edges before
/// continuing the heap, yielding the exact same search tree as a fresh run.
struct RouteSearch {
    cost: Vec<u32>,
    origin: Vec<Pos>,
    settled: Vec<bool>,
    heap: BinaryHeap<Reverse<(u32, Pos)>>,
    deferred: Option<(u32, Pos)>,
}

/// Who walks in a [`RouteSearch`], and how far from the city.
struct Walk<'g> {
    steps: Option<BattleWalk<'g>>,
    to_center: crate::world::Ruler<'g>,
    reach: i32,
}

impl RouteSearch {
    fn new(g: &Game, center: Pos) -> Self {
        let n = g.map.tiles.len();
        let mut cost = vec![u32::MAX; n];
        let mut origin = vec![(0, 0); n];
        let settled = vec![false; n];
        let mut heap: BinaryHeap<Reverse<(u32, Pos)>> = BinaryHeap::new();
        for edge in g.wring(center, GROUND_RADIUS) {
            if let Some(idx) = g.map.tiles.index_of(edge) {
                if cost[idx] == u32::MAX {
                    cost[idx] = 0;
                    origin[idx] = edge;
                    heap.push(Reverse((0, edge)));
                }
            }
        }
        Self {
            cost,
            origin,
            settled,
            heap,
            deferred: None,
        }
    }

    /// Goes on from the tile at `at`, `cost` from the edge, to those that lead onto it.
    fn relax_from(&mut self, g: &Game, walk: &Walk<'_>, cost: u32, at: usize) {
        let tiles = g.map.tiles.values().as_slice();
        // Read once one of them asks: whether anybody can go there, and as what.
        let onto = std::cell::LazyCell::new(|| walk.steps.as_ref()?.onto(at));
        let origin = self.origin[at];
        for &from_idx in g.map.neighbor_indices(at).as_slice() {
            let from_idx = from_idx as usize;
            // Each edge costs at least one twelfth after rounding below.
            // Equal arrivals keep their first entry tile.
            let previous = self.cost[from_idx];
            if previous <= cost + 1 {
                continue;
            }
            let from = tiles[from_idx].pos;
            let distance = walk.to_center.to(from);
            if distance <= GROUND_RADIUS || distance > walk.reach {
                continue;
            }
            let (Some(steps), Some(onto)) = (&walk.steps, &*onto) else {
                return;
            };
            let next = cost + steps.price_in(MP, from_idx, onto).max(1);
            if next < previous {
                self.cost[from_idx] = next;
                self.origin[from_idx] = origin;
                self.heap.push(Reverse((next, from)));
            }
        }
    }

    fn settle(&mut self, g: &Game, rep: u32, center: Pos, wanted: &[Pos], reach: i32) {
        if (self.heap.is_empty() && self.deferred.is_none()) || wanted.is_empty() {
            return;
        }
        let mut remaining = 0usize;
        let mut need = Vec::new();
        for &pos in wanted {
            match g.map.tiles.index_of(pos) {
                Some(idx) if !self.settled[idx] => {
                    need.push(idx);
                }
                None => {
                    remaining += 1;
                }
                _ => {}
            }
        }
        if need.is_empty() && remaining == 0 {
            return;
        }
        let mut wanted_mask = vec![false; self.cost.len()];
        for idx in need {
            if !wanted_mask[idx] {
                wanted_mask[idx] = true;
                remaining += 1;
            }
        }
        let walk = Walk {
            steps: g.battle_walk(rep),
            to_center: g.map.ruler(center),
            reach,
        };
        if let Some((cost, at)) = self.deferred.take() {
            if let Some(at_idx) = g.map.tiles.index_of(at) {
                self.relax_from(g, &walk, cost, at_idx);
            }
        }
        while let Some(Reverse((cost, at))) = self.heap.pop() {
            let Some(at_idx) = g.map.tiles.index_of(at) else {
                continue;
            };
            if self.cost[at_idx] < cost || self.settled[at_idx] {
                continue;
            }
            self.settled[at_idx] = true;
            if wanted_mask[at_idx] {
                wanted_mask[at_idx] = false;
                remaining -= 1;
                if remaining == 0 {
                    self.deferred = Some((cost, at));
                    break;
                }
            }
            self.relax_from(g, &walk, cost, at_idx);
        }
    }

    #[inline]
    fn get(&self, g: &Game, pos: Pos) -> Option<(u32, Pos)> {
        let idx = g.map.tiles.index_of(pos)?;
        let c = self.cost[idx];
        (c != u32::MAX).then_some((c, self.origin[idx]))
    }

    #[cfg(test)]
    fn into_map(self, g: &Game) -> FastMap<Pos, (u32, Pos)> {
        let tiles = g.map.tiles.values().as_slice();
        let mut out = FastMap::default();
        for (idx, &c) in self.cost.iter().enumerate() {
            if c != u32::MAX {
                out.insert(tiles[idx].pos, (c, self.origin[idx]));
            }
        }
        out
    }
}

/// Movement twelfths from each tile off the board (within `reach` of the
/// city) to the board's edge, walking as `rep` walks, and the edge tile the
/// cheapest walk enters by. A reverse search from the edge; it stops once
/// every tile in `wanted` is settled.
fn routes_in_search(g: &Game, rep: u32, center: Pos, wanted: &[Pos], reach: i32) -> RouteSearch {
    let mut search = RouteSearch::new(g, center);
    search.settle(g, rep, center, wanted, reach);
    search
}

#[cfg(test)]
fn routes_in(
    g: &Game,
    rep: u32,
    center: Pos,
    wanted: &[Pos],
    reach: i32,
) -> FastMap<Pos, (u32, Pos)> {
    routes_in_search(g, rep, center, wanted, reach).into_map(g)
}

/// City damage confirmed by one round of speculative sorties. Wall damage
/// never spills over into health if the ground force has already breached.
#[derive(Clone, Copy)]
pub(super) struct AirVolley {
    pub(super) walls: i16,
    pub(super) health: i16,
}

/// A siege laid out on the model's board.
struct Posed {
    board: Board,
    /// Start of every rollout: units not yet on the board are dead and off
    /// the tile table until they enter.
    state: State,
    city: usize,
    /// Per unit: the round at whose end it stands on the board; 0 = there
    /// now; [`NEVER`] = held out (a hypothetical outside its own variant).
    enter: Vec<u8>,
    entry_hp: Vec<i32>,
    entry_tile: Vec<u32>,
    /// Per class and tile: a unit of the class may stand there.
    standable: Vec<Vec<bool>>,
    /// Members are units `0..members`.
    members: usize,
    /// The hypothetical units, by index.
    extras: Vec<(ShortOf, usize)>,
    /// The round at whose end our Battering Ram, and our Siege Tower, stand
    /// beside the city; [`NEVER`] without one (`support_rounds`).
    support: [u8; 2],
    present: usize,
    arriving: usize,
    gathered: usize,
    hostiles: usize,
}

/// Precomputed unit properties shared across every candidate subset of one
/// `corps_search`.
struct UnitTemplate {
    kind: Name,
    pos: Pos,
    hp: i32,
    entry_hp: i32,
    max_mp: u32,
    max_moves_mp: f64,
    value: f32,
    max_attacks: u8,
    fort: u8,
    flags: u32,
    range: u32,
    acted: bool,
    diag_def: f32,
    city_melee: Vec<f32>,
    city_ranged: Vec<f32>,
}

/// Geometry, city specs, hostile arrivals, and lazy per-class / per-pair
/// tables shared across every candidate subset posed inside one
/// [`AdvancedAi::corps_search`].
///
/// Every subset posed through this cache constructs the exact same [`Posed`]
/// board, unit table, arrival schedule, and strength matrices as a fresh call
/// to [`pose`].
struct CorpsPoseCache<'a> {
    g: &'a Game,
    center: Pos,
    ground: Vec<Pos>,
    tile_index: Vec<u32>,
    tiles: usize,
    nbrs: Vec<[u32; 6]>,
    river: Vec<u8>,
    defense: Vec<f32>,
    land: Vec<bool>,
    blocked: Vec<bool>,
    dist: Vec<u32>,
    city_at: Vec<u32>,
    cities: Vec<CitySpec>,
    city_ids: Vec<u32>,
    city_state: Vec<(i32, i32, u32)>,
    city: usize,
    flank: [f32; 2],
    hostiles: Vec<u32>,
    hostile_arrivals: Vec<Option<(u8, u32)>>,
    heal_theirs: Vec<u32>,
    support_turns: FastMap<u32, (usize, u8)>,
    routes_ours: FastMap<(u32, i32), RouteSearch>,
    class_edges: FastMap<u32, (Vec<u32>, Vec<bool>)>,
    heal_ours: FastMap<u32, Vec<u32>>,
    unit_templates: FastMap<u32, UnitTemplate>,
    pair_bases: FastMap<(u32, u32), (f32, f32, f32, f32)>,
}

impl<'a> CorpsPoseCache<'a> {
    fn new(g: &'a Game, pid: usize, cid: u32, supports: &[u32], hostiles: &[u32]) -> Option<Self> {
        let target = g.cities.get(&cid)?;
        let center = target.pos;
        let mut ground: Vec<Pos> = g
            .wdisk(center, GROUND_RADIUS)
            .into_iter()
            .filter(|pos| g.map.get(*pos).is_some())
            .collect();
        ground.sort_unstable();
        ground.dedup();
        let tiles = ground.len();
        let mut tile_index = vec![NO_TILE; g.map.tiles.len()];
        for (k, pos) in ground.iter().enumerate() {
            if let Some(idx) = g.map.tiles.index_of(*pos) {
                tile_index[idx] = k as u32;
            }
        }
        let tile_of = |pos: Pos| -> Option<u32> {
            let idx = g.map.tiles.index_of(pos)?;
            let local = tile_index[idx];
            (local != NO_TILE).then_some(local)
        };

        let mut nbrs = vec![[NO_TILE; 6]; tiles];
        let mut river = vec![0u8; tiles];
        let mut defense = vec![0.0f32; tiles];
        let mut land = vec![false; tiles];
        let mut blocked = vec![false; tiles];
        for (t, pos) in ground.iter().enumerate() {
            for (d, nb) in g.nbrs(*pos).into_iter().enumerate().take(6) {
                if let Some(k) = tile_of(nb) {
                    nbrs[t][d] = k;
                    if g.battle_crosses_river(*pos, nb) {
                        river[t] |= 1 << d;
                    }
                }
            }
            defense[t] = g.tile_defense_bonus(*pos) as f32;
            land[t] = g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile));
            blocked[t] = g.unit_ids_at(*pos).iter().any(|id| {
                let other = &g.units[id];
                other.owner != pid
                    && !g.is_at_war(pid, other.owner)
                    && g.rules.units[other.kind].class == "military"
            }) || g.city_at(*pos).is_some_and(|other| {
                let owner = g.cities[&other].owner;
                owner != pid && !g.is_at_war(pid, owner)
            });
        }
        let mut dist = vec![0u32; tiles * tiles];
        for a in 0..tiles {
            let from = ground[a];
            for b in (a + 1)..tiles {
                let d = g.wdist(from, ground[b]).min(250) as u32;
                dist[a * tiles + b] = d;
                dist[b * tiles + a] = d;
            }
        }

        let mut city_at = vec![NO_CITY; tiles];
        let mut cities = Vec::new();
        let mut city_ids = Vec::new();
        let mut city_state = Vec::new();
        for (id, city) in g.cities.iter() {
            let Some(tile) = tile_of(city.pos) else {
                continue;
            };
            let side = if city.owner == pid {
                OURS
            } else if g.is_at_war(pid, city.owner) {
                THEIRS
            } else {
                continue;
            };
            city_at[tile as usize] = cities.len() as u32;
            let wound = (10.0 - f64::from(city.hp.clamp(0, 200)) / 20.0).round();
            cities.push(CitySpec {
                tile,
                strength: (g.city_strength(*id) + wound) as f32,
                wall_max: g.city_max_wall_hp(city),
                strike: if city.wall_hp > 0 {
                    g.city_ranged_strength(*id) as f32
                } else {
                    0.0
                },
                zoc: true,
            });
            city_ids.push(*id);
            city_state.push((city.hp, city.wall_hp, side));
        }
        let city = city_ids.iter().position(|id| *id == cid)?;

        let mut hostile_arrivals = vec![None; hostiles.len()];
        let mut routing_theirs: BTreeMap<Name, Vec<usize>> = BTreeMap::new();
        for (k, uid) in hostiles.iter().enumerate() {
            let unit = &g.units[uid];
            if let Some(tile) = tile_of(unit.pos) {
                hostile_arrivals[k] = Some((0, tile));
            } else {
                routing_theirs.entry(unit.kind).or_default().push(k);
            }
        }
        for ks in routing_theirs.values() {
            let rep = hostiles[ks[0]];
            let wanted: Vec<Pos> = ks.iter().map(|k| g.units[&hostiles[*k]].pos).collect();
            let reach = wanted
                .iter()
                .map(|pos| g.wdist(*pos, center) + 1)
                .max()
                .unwrap_or(0)
                .min(ROUTE_REACH);
            let routes = routes_in_search(g, rep, center, &wanted, reach);
            for k in ks {
                let uid = hostiles[*k];
                let Some((cost, edge)) = routes.get(g, g.units[&uid].pos) else {
                    continue;
                };
                let moves = (g.unit_max_moves(uid) * f64::from(MP)).round().max(1.0);
                let turns = (f64::from(cost) / moves).ceil().max(1.0);
                if turns <= HORIZON as f64 {
                    hostile_arrivals[*k] = Some((turns as u8, tile_of(edge)?));
                }
            }
        }

        let rep_theirs = hostiles
            .iter()
            .zip(&hostile_arrivals)
            .find_map(|(uid, arr)| {
                (arr.is_some() && !g.unit_fuel_starved(&g.units[uid])).then_some(*uid)
            });
        let mut heal_theirs = vec![0u32; tiles];
        if let Some(uid) = rep_theirs {
            for (t, pos) in ground.iter().enumerate() {
                heal_theirs[t] = g.unit_heal_rate_at(uid, *pos).clamp(0, 100) as u32;
            }
        }

        let mut support_turns_map = FastMap::default();
        for (k, kind) in SUPPORT_KINDS.iter().enumerate() {
            if !g.city_allows_siege_support(cid, kind) {
                continue;
            }
            let name = Name::new(kind);
            for &uid in supports {
                if g.units
                    .get(&uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind == name)
                {
                    if let Some(turns) = support_turns(g, uid, center) {
                        if turns <= HORIZON as u32 {
                            support_turns_map.insert(uid, (k, turns as u8));
                        }
                    }
                }
            }
        }

        let flanks = |owner: usize| {
            if g.battle_flanks_unlocked(owner) {
                2.0
            } else {
                0.0
            }
        };
        let flank = [flanks(pid), flanks(target.owner)];

        Some(Self {
            g,
            center,
            ground,
            tile_index,
            tiles,
            nbrs,
            river,
            defense,
            land,
            blocked,
            dist,
            city_at,
            cities,
            city_ids,
            city_state,
            city,
            flank,
            hostiles: hostiles.to_vec(),
            hostile_arrivals,
            heal_theirs,
            support_turns: support_turns_map,
            routes_ours: FastMap::default(),
            class_edges: FastMap::default(),
            heal_ours: FastMap::default(),
            unit_templates: FastMap::default(),
            pair_bases: FastMap::default(),
        })
    }

    #[inline]
    fn tile_of(&self, pos: Pos) -> Option<u32> {
        let idx = self.g.map.tiles.index_of(pos)?;
        let local = self.tile_index[idx];
        (local != NO_TILE).then_some(local)
    }

    fn support_rounds_for(&self, units: &[u32]) -> [u8; 2] {
        let mut rounds = [NEVER; 2];
        for uid in units {
            if let Some(&(k, turns)) = self.support_turns.get(uid) {
                rounds[k] = rounds[k].min(turns);
            }
        }
        rounds
    }

    fn ensure_template(&mut self, uid: u32, side: u32) {
        if self.unit_templates.contains_key(&uid) {
            return;
        }
        let g = self.g;
        let u = &g.units[&uid];
        let spec = &g.rules.units[u.kind];
        let mut flags = 0u32;
        if g.exerts_zoc(u) {
            flags |= F_ZOC;
        }
        if g.unit_ignores_zoc(uid) {
            flags |= F_IGNORES_ZOC;
        }
        if spec.siege {
            flags |= F_SIEGE;
        } else if spec.has_ranged_attack() {
            flags |= F_RANGED;
        } else if spec.is_melee_capable() {
            flags |= F_MELEE | F_CAPTURES;
        }
        if g.siege_may_attack_after_moving(u) {
            flags |= F_MOVE_AND_FIRE;
        }
        if side == OURS && matches!(spec.promotion_class.as_str(), "melee" | "anti_cavalry") {
            flags |= F_WALL_SUPPORTED;
        }
        let max_moves_mp = (g.unit_max_moves(uid) * f64::from(MP)).round();
        let max_mp = max_moves_mp as u32;
        let max_attacks = g.battle_max_attacks(uid).clamp(1, 5) as u8;
        let diag_def =
            (g.unit_strength(u, true) - g.rules.parameters.fortification(u.fortify_turns)) as f32;
        let city_n = self.city_ids.len();
        let mut city_melee = vec![0.0f32; city_n];
        let mut city_ranged = vec![0.0f32; city_n];
        for (c, id) in self.city_ids.iter().enumerate() {
            if let Some((melee, ranged)) = g.city_pair_bases(uid, *id) {
                city_melee[c] = melee as f32;
                city_ranged[c] = ranged as f32;
            }
        }
        self.unit_templates.insert(
            uid,
            UnitTemplate {
                kind: u.kind,
                pos: u.pos,
                hp: u.hp,
                entry_hp: u.hp.clamp(1, 100),
                max_mp,
                max_moves_mp: max_moves_mp.max(1.0),
                value: spec.cost as f32,
                max_attacks,
                fort: u
                    .fortify_turns
                    .clamp(0, i32::from(CombatRules::of(g).fort_limit)) as u8,
                flags,
                range: if spec.has_ranged_attack() {
                    g.unit_attack_range(uid).clamp(1, 8) as u32
                } else {
                    1
                },
                acted: u.acted,
                diag_def,
                city_melee,
                city_ranged,
            },
        );
    }

    fn ensure_class_edges(&mut self, rep: u32) {
        if self.class_edges.contains_key(&rep) {
            return;
        }
        let tiles = self.tiles;
        let mut edge = vec![IMPASSABLE; tiles * 6];
        let mut standable = vec![false; tiles];
        let step_cost = self.g.battle_step_costs(rep);
        for (t, pos) in self.ground.iter().enumerate() {
            for (d, &k) in self.nbrs[t].iter().enumerate() {
                if k == NO_TILE || self.blocked[k as usize] {
                    continue;
                }
                if let Some(cost) = step_cost(*pos, self.ground[k as usize]) {
                    edge[t * 6 + d] = (cost * f64::from(MP)).round().max(1.0) as u32;
                    standable[k as usize] = true;
                }
            }
        }
        self.class_edges.insert(rep, (edge, standable));
    }

    fn ensure_heal_ours(&mut self, rep: u32) {
        if self.heal_ours.contains_key(&rep) {
            return;
        }
        let mut heal = vec![0u32; self.tiles];
        for (t, pos) in self.ground.iter().enumerate() {
            heal[t] = self.g.unit_heal_rate_at(rep, *pos).clamp(0, 100) as u32;
        }
        self.heal_ours.insert(rep, heal);
    }

    fn pose_subset(&mut self, soldiers: &[u32]) -> Option<Posed> {
        let g = self.g;
        let center = self.center;
        let mut soldier_arrivals: Vec<Option<(u8, u32)>> = vec![None; soldiers.len()];
        let mut routing_ours: BTreeMap<Name, Vec<usize>> = BTreeMap::new();
        for (k, &uid) in soldiers.iter().enumerate() {
            self.ensure_template(uid, OURS);
            let tmpl = &self.unit_templates[&uid];
            if let Some(tile) = self.tile_of(tmpl.pos) {
                soldier_arrivals[k] = Some((0, tile));
            } else {
                routing_ours.entry(tmpl.kind).or_default().push(k);
            }
        }
        for ks in routing_ours.values() {
            let rep = soldiers[ks[0]];
            let wanted: Vec<Pos> = ks
                .iter()
                .map(|k| self.unit_templates[&soldiers[*k]].pos)
                .collect();
            let reach = wanted
                .iter()
                .map(|pos| g.wdist(*pos, center) + 1)
                .max()
                .unwrap_or(0)
                .min(ROUTE_REACH);
            let search = self
                .routes_ours
                .entry((rep, reach))
                .or_insert_with(|| RouteSearch::new(g, center));
            search.settle(g, rep, center, &wanted, reach);
            for k in ks {
                let uid = soldiers[*k];
                let tmpl = &self.unit_templates[&uid];
                let Some((cost, edge)) = search.get(g, tmpl.pos) else {
                    continue;
                };
                let turns = (f64::from(cost) / tmpl.max_moves_mp).ceil().max(1.0);
                if turns <= HORIZON as f64 {
                    let idx = g.map.tiles.index_of(edge)?;
                    let edge_tile = self.tile_index[idx];
                    if edge_tile == NO_TILE {
                        return None;
                    }
                    soldier_arrivals[*k] = Some((turns as u8, edge_tile));
                }
            }
        }

        let mut ids: Vec<u32> = Vec::with_capacity(soldiers.len() + self.hostiles.len());
        let mut sides: Vec<u32> = Vec::with_capacity(soldiers.len() + self.hostiles.len());
        let mut enter: Vec<u8> = Vec::with_capacity(soldiers.len() + self.hostiles.len());
        let mut entry_tile: Vec<u32> = Vec::with_capacity(soldiers.len() + self.hostiles.len());
        for (k, &uid) in soldiers.iter().enumerate() {
            if let Some((round, tile)) = soldier_arrivals[k] {
                ids.push(uid);
                sides.push(OURS);
                enter.push(round);
                entry_tile.push(tile);
            }
        }
        let member_count = ids.len();
        for k in 0..self.hostiles.len() {
            if let Some((round, tile)) = self.hostile_arrivals[k] {
                let uid = self.hostiles[k];
                self.ensure_template(uid, THEIRS);
                ids.push(uid);
                sides.push(THEIRS);
                enter.push(round);
                entry_tile.push(tile);
            }
        }
        let hostile_count = ids.len() - member_count;
        let n = ids.len();

        let mut classes: Vec<(Name, u32, u32)> = Vec::new();
        let class: Vec<u32> = ids
            .iter()
            .zip(&sides)
            .map(|(uid, side)| {
                let kind = self.unit_templates[uid].kind;
                match classes
                    .iter()
                    .position(|(k, s, _)| *k == kind && *s == *side)
                {
                    Some(c) => c as u32,
                    None => {
                        classes.push((kind, *side, *uid));
                        (classes.len() - 1) as u32
                    }
                }
            })
            .collect();
        let classes_n = classes.len().max(1);

        let mut units = Vec::with_capacity(n);
        let mut entry_hp = Vec::with_capacity(n);
        for (i, uid) in ids.iter().enumerate() {
            let tmpl = &self.unit_templates[uid];
            let here = enter[i] == 0;
            units.push(Unit {
                tile: entry_tile[i],
                hp: if here { tmpl.hp } else { 0 },
                mp: tmpl.max_mp,
                max_mp: tmpl.max_mp,
                value: tmpl.value,
                side: sides[i],
                attacks: tmpl.max_attacks,
                max_attacks: tmpl.max_attacks,
                fort: if here { tmpl.fort } else { 0 },
                flags: tmpl.flags,
                range: tmpl.range,
                adjacent_shot: g.adjacent_unit_shot_bonus(&g.units[uid]) as f32,
                class: class[i],
                acted: if here { tmpl.acted } else { true },
            });
            entry_hp.push(tmpl.entry_hp);
        }

        let tiles = self.tiles;
        let mut edge = vec![IMPASSABLE; classes_n * tiles * 6];
        let mut standable = vec![vec![false; tiles]; classes_n];
        for (c, &(_, _, rep)) in classes.iter().enumerate() {
            self.ensure_class_edges(rep);
            let (ref rep_edge, ref rep_standable) = self.class_edges[&rep];
            let start = c * tiles * 6;
            edge[start..start + tiles * 6].copy_from_slice(rep_edge);
            standable[c].copy_from_slice(rep_standable);
        }

        let supplied = supplies(self.g, &ids);
        let rep_ours = ids[..member_count]
            .iter()
            .zip(&supplied)
            .find_map(|(&id, &ready)| ready.then_some(id));
        if let Some(uid) = rep_ours {
            self.ensure_heal_ours(uid);
        }
        let mut heal = vec![[0u32; 2]; tiles];
        if let Some(uid) = rep_ours {
            let ours = &self.heal_ours[&uid];
            for ((slot, &our_heal), &their_heal) in heal.iter_mut().zip(ours).zip(&self.heal_theirs)
            {
                *slot = [our_heal, their_heal];
            }
        } else {
            for (slot, &their_heal) in heal.iter_mut().zip(&self.heal_theirs) {
                *slot = [0, their_heal];
            }
        }

        let city_n = self.cities.len();
        let mut melee_att = vec![0.0f32; n * n];
        let mut melee_def = vec![0.0f32; n * n];
        let mut ranged_att = vec![0.0f32; n * n];
        let mut ranged_def = vec![0.0f32; n * n];
        let mut city_melee = vec![0.0f32; n * city_n];
        let mut city_ranged = vec![0.0f32; n * city_n];
        for (i, &a) in ids.iter().enumerate() {
            let tmpl_a = &self.unit_templates[&a];
            melee_def[i * n + i] = tmpl_a.diag_def;
            let row = i * city_n;
            city_melee[row..row + city_n].copy_from_slice(&tmpl_a.city_melee);
            city_ranged[row..row + city_n].copy_from_slice(&tmpl_a.city_ranged);
            let is_ranged_or_siege = (tmpl_a.flags & (F_RANGED | F_SIEGE)) != 0;
            for (j, &d) in ids.iter().enumerate() {
                if i == j || sides[i] == sides[j] {
                    continue;
                }
                let (ma, md, ra, rd) = *self.pair_bases.entry((a, d)).or_insert_with(|| {
                    // `Sim` reads only `ranged_*` for ranged/siege attackers
                    // and only `melee_*` for melee attackers (diagonal
                    // `melee_def` is filled above for city strikes).
                    if is_ranged_or_siege {
                        let (ra, rd) = g
                            .ranged_pair_bases(a, d)
                            .map_or((0.0, 0.0), |(att, def)| (att as f32, def as f32));
                        (0.0, 0.0, ra, rd)
                    } else {
                        let (ma, md) = g
                            .melee_pair_bases(a, d)
                            .map_or((0.0, 0.0), |(att, def)| (att as f32, def as f32));
                        (ma, md, 0.0, 0.0)
                    }
                });
                melee_att[i * n + j] = ma;
                melee_def[i * n + j] = md;
                ranged_att[i * n + j] = ra;
                ranged_def[i * n + j] = rd;
            }
        }

        let board = Board {
            combat: CombatRules::of(g),
            tiles,
            nbrs: self.nbrs.clone(),
            river: self.river.clone(),
            defense: self.defense.clone(),
            land: self.land.clone(),
            dist: self.dist.clone(),
            edge,
            city_at: self.city_at.clone(),
            cities: self.cities.clone(),
            heal,
            supplied,
            flank: self.flank,
            support: self.flank,
            n,
            melee_att,
            melee_def,
            ranged_att,
            ranged_def,
            city_melee,
            city_ranged,
            melee_breach_share: knobs().melee_breach_share,
        };
        let state = State::new(&board, units, self.city_state.clone());
        let member_rounds = &enter[..member_count];
        let present = member_rounds.iter().filter(|r| **r == 0).count();
        let gathered = member_rounds
            .iter()
            .filter(|r| **r <= GATHERED_TURNS)
            .count();
        Some(Posed {
            board,
            state,
            city: self.city,
            enter,
            entry_hp,
            entry_tile,
            standable,
            members: member_count,
            extras: Vec::new(),
            support: [NEVER; 2],
            present,
            arriving: member_count - present,
            gathered,
            hostiles: hostile_count,
        })
    }
}

/// Intermediate layout kept alongside [`Posed`] so [`forecast_of`] can
/// extend an already-posed base board with hypothetical extra units instead of
/// cloning `Game` and re-posing the whole board before knowing whether `base`
/// can even be beaten by [`SHORT_OF_GAIN`].
struct PoseLayout {
    posed: Posed,
    ground: Vec<Pos>,
    tile_index: Vec<u32>,
    blocked: Vec<bool>,
    ids: Vec<u32>,
    sides: Vec<u32>,
    classes: Vec<(Name, u32, u32)>,
    city_ids: Vec<u32>,
    city_state: Vec<(i32, i32, u32)>,
    units: Vec<Unit>,
}

/// Lay the siege of `cid` out: `members` and `hostiles` (read off this
/// board), then `extras`, held out of every run but their own.
#[cfg(test)]
fn pose(
    g: &Game,
    pid: usize,
    cid: u32,
    members: &[u32],
    hostiles: &[u32],
    extras: &[(ShortOf, u32)],
    arrive: &BTreeMap<u32, u8>,
) -> Option<Posed> {
    pose_layout(g, pid, cid, members, hostiles, extras, arrive).map(|layout| layout.posed)
}

// Each side can share its terrain table. Whether a soldier has the
// resource it needs to use that table is individual, even on the same tile.
fn supplies(g: &Game, ids: &[u32]) -> Vec<bool> {
    ids.iter()
        .map(|id| !g.unit_fuel_starved(&g.units[id]))
        .collect()
}

fn pose_layout(
    g: &Game,
    pid: usize,
    cid: u32,
    members: &[u32],
    hostiles: &[u32],
    extras: &[(ShortOf, u32)],
    arrive: &BTreeMap<u32, u8>,
) -> Option<PoseLayout> {
    let target = g.cities.get(&cid)?;
    let center = target.pos;
    let mut ground: Vec<Pos> = g
        .wdisk(center, GROUND_RADIUS)
        .into_iter()
        .filter(|pos| g.map.get(*pos).is_some())
        .collect();
    ground.sort_unstable();
    ground.dedup();
    let tiles = ground.len();
    let mut tile_index = vec![NO_TILE; g.map.tiles.len()];
    for (k, &pos) in ground.iter().enumerate() {
        if let Some(idx) = g.map.tiles.index_of(pos) {
            tile_index[idx] = k as u32;
        }
    }
    let tile_of = |pos: Pos| -> Option<u32> {
        let idx = g.map.tiles.index_of(pos)?;
        let local = tile_index[idx];
        (local != NO_TILE).then_some(local)
    };

    // Who stands off the board, and when their route brings them on.
    let candidates: Vec<(u32, u32)> = members
        .iter()
        .map(|uid| (*uid, OURS))
        .chain(hostiles.iter().map(|uid| (*uid, THEIRS)))
        .collect();
    let mut arrival: Vec<Option<(u8, u32)>> = vec![None; candidates.len()];
    let mut routing: BTreeMap<(Name, u32), Vec<usize>> = BTreeMap::new();
    for (k, (uid, side)) in candidates.iter().enumerate() {
        let unit = &g.units[uid];
        if let (Some(round), Some(tile)) = (arrive.get(uid), tile_of(unit.pos)) {
            // A recruit: it stands on its entry tile and walks in on its
            // round.
            if *round <= HORIZON as u8 {
                arrival[k] = Some((*round, tile));
            }
        } else if let Some(tile) = tile_of(unit.pos) {
            arrival[k] = Some((0, tile));
        } else {
            routing.entry((unit.kind, *side)).or_default().push(k);
        }
    }
    for ks in routing.values() {
        let rep = candidates[ks[0]].0;
        let wanted: Vec<Pos> = ks.iter().map(|k| g.units[&candidates[*k].0].pos).collect();
        let reach = wanted
            .iter()
            .map(|pos| g.wdist(*pos, center) + 1)
            .max()
            .unwrap_or(0)
            .min(ROUTE_REACH);
        let routes = routes_in_search(g, rep, center, &wanted, reach);
        for k in ks {
            let uid = candidates[*k].0;
            let Some((cost, edge)) = routes.get(g, g.units[&uid].pos) else {
                continue;
            };
            let moves = (g.unit_max_moves(uid) * f64::from(MP)).round().max(1.0);
            let turns = (f64::from(cost) / moves).ceil().max(1.0);
            if turns <= HORIZON as f64 {
                arrival[*k] = Some((turns as u8, tile_of(edge)?));
            }
        }
    }

    // The units that play: those that arrive, then the hypotheticals last,
    // so a run without them rolls the same dice as a board without them.
    let mut ids: Vec<u32> = Vec::new();
    let mut sides: Vec<u32> = Vec::new();
    let mut enter: Vec<u8> = Vec::new();
    let mut entry_tile: Vec<u32> = Vec::new();
    for (k, (uid, side)) in candidates.iter().enumerate() {
        if let Some((round, tile)) = arrival[k] {
            ids.push(*uid);
            sides.push(*side);
            enter.push(round);
            entry_tile.push(tile);
        }
    }
    let member_count = sides.iter().filter(|side| **side == OURS).count();
    let hostile_count = sides.len() - member_count;
    let mut extra_index = Vec::new();
    for (what, uid) in extras {
        let Some(tile) = g.units.get(uid).and_then(|unit| tile_of(unit.pos)) else {
            continue;
        };
        extra_index.push((*what, ids.len()));
        ids.push(*uid);
        sides.push(OURS);
        enter.push(NEVER);
        entry_tile.push(tile);
    }
    let n = ids.len();

    // Classes: one per kind and side, read off its first unit.
    let mut classes: Vec<(Name, u32, u32)> = Vec::new();
    let class: Vec<u32> = ids
        .iter()
        .zip(&sides)
        .map(|(uid, side)| {
            let kind = g.units[uid].kind;
            match classes
                .iter()
                .position(|(k, s, _)| *k == kind && *s == *side)
            {
                Some(c) => c as u32,
                None => {
                    classes.push((kind, *side, *uid));
                    (classes.len() - 1) as u32
                }
            }
        })
        .collect();
    let classes_n = classes.len().max(1);

    let mut units = Vec::with_capacity(n);
    let mut entry_hp = Vec::with_capacity(n);
    for (i, uid) in ids.iter().enumerate() {
        let u = &g.units[uid];
        let spec = &g.rules.units[u.kind];
        let mut flags = 0u32;
        if g.exerts_zoc(u) {
            flags |= F_ZOC;
        }
        if g.unit_ignores_zoc(*uid) {
            flags |= F_IGNORES_ZOC;
        }
        if spec.siege {
            flags |= F_SIEGE;
        } else if spec.has_ranged_attack() {
            flags |= F_RANGED;
        } else if spec.is_melee_capable() {
            flags |= F_MELEE | F_CAPTURES;
        }
        if g.siege_may_attack_after_moving(u) {
            flags |= F_MOVE_AND_FIRE;
        }
        if sides[i] == OURS && matches!(spec.promotion_class.as_str(), "melee" | "anti_cavalry") {
            flags |= F_WALL_SUPPORTED;
        }
        let here = enter[i] == 0;
        let max_mp = (g.unit_max_moves(*uid) * f64::from(MP)).round() as u32;
        let max_attacks = g.battle_max_attacks(*uid).clamp(1, 5) as u8;
        units.push(Unit {
            tile: entry_tile[i],
            hp: if here { u.hp } else { 0 },
            mp: max_mp,
            max_mp,
            value: spec.cost as f32,
            side: sides[i],
            attacks: max_attacks,
            max_attacks,
            fort: if here {
                u.fortify_turns
                    .clamp(0, i32::from(CombatRules::of(g).fort_limit)) as u8
            } else {
                0
            },
            flags,
            range: if spec.has_ranged_attack() {
                g.unit_attack_range(*uid).clamp(1, 8) as u32
            } else {
                1
            },
            class: class[i],
            adjacent_shot: g.adjacent_unit_shot_bonus(u) as f32,
            acted: if here { u.acted } else { true },
        });
        entry_hp.push(u.hp.clamp(1, 100));
    }

    // Ground: neighbours, rivers, footing; a neutral soldier or city is a
    // wall.
    let mut nbrs = vec![[NO_TILE; 6]; tiles];
    let mut river = vec![0u8; tiles];
    let mut defense = vec![0.0f32; tiles];
    let mut land = vec![false; tiles];
    let mut blocked = vec![false; tiles];
    for (t, pos) in ground.iter().enumerate() {
        for (d, nb) in g.nbrs(*pos).into_iter().enumerate().take(6) {
            if let Some(k) = tile_of(nb) {
                nbrs[t][d] = k;
                if g.battle_crosses_river(*pos, nb) {
                    river[t] |= 1 << d;
                }
            }
        }
        defense[t] = g.tile_defense_bonus(*pos) as f32;
        land[t] = g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile));
        blocked[t] = g.unit_ids_at(*pos).iter().any(|id| {
            let other = &g.units[id];
            other.owner != pid
                && !g.is_at_war(pid, other.owner)
                && g.rules.units[other.kind].class == "military"
        }) || g.city_at(*pos).is_some_and(|other| {
            let owner = g.cities[&other].owner;
            owner != pid && !g.is_at_war(pid, owner)
        });
    }
    let mut edge = vec![IMPASSABLE; classes_n * tiles * 6];
    let mut standable = vec![vec![false; tiles]; classes_n];
    for (c, (_, _, rep)) in classes.iter().enumerate() {
        let step_cost = g.battle_step_costs(*rep);
        for (t, pos) in ground.iter().enumerate() {
            for (d, &k) in nbrs[t].iter().enumerate() {
                if k == NO_TILE || blocked[k as usize] {
                    continue;
                }
                if let Some(cost) = step_cost(*pos, ground[k as usize]) {
                    edge[(c * tiles + t) * 6 + d] = (cost * f64::from(MP)).round().max(1.0) as u32;
                    standable[c][k as usize] = true;
                }
            }
        }
    }
    let mut dist = vec![0u32; tiles * tiles];
    for a in 0..tiles {
        let from = ground[a];
        for b in (a + 1)..tiles {
            let d = g.wdist(from, ground[b]).min(250) as u32;
            dist[a * tiles + b] = d;
            dist[b * tiles + a] = d;
        }
    }

    // Cities on the ground: ours and those we are at war with.
    let mut city_at = vec![NO_CITY; tiles];
    let mut cities = Vec::new();
    let mut city_ids = Vec::new();
    let mut city_state = Vec::new();
    for (id, city) in g.cities.iter() {
        let Some(tile) = tile_of(city.pos) else {
            continue;
        };
        let side = if city.owner == pid {
            OURS
        } else if g.is_at_war(pid, city.owner) {
            THEIRS
        } else {
            continue;
        };
        city_at[tile as usize] = cities.len() as u32;
        let wound = (10.0 - f64::from(city.hp.clamp(0, 200)) / 20.0).round();
        cities.push(CitySpec {
            tile,
            strength: (g.city_strength(*id) + wound) as f32,
            wall_max: g.city_max_wall_hp(city),
            strike: if city.wall_hp > 0 {
                g.city_ranged_strength(*id) as f32
            } else {
                0.0
            },
            zoc: true,
        });
        city_ids.push(*id);
        city_state.push((city.hp, city.wall_hp, side));
    }
    let city = city_ids.iter().position(|id| *id == cid)?;

    // Read the terrain rate from a soldier that can actually heal.
    let supplied = supplies(g, &ids);
    let representative = |side| {
        ids.iter()
            .enumerate()
            .find_map(|(i, &uid)| (sides[i] == side && supplied[i]).then_some(uid))
    };
    let rep_ours = representative(OURS);
    let rep_theirs = representative(THEIRS);
    let mut heal = vec![[0u32; 2]; tiles];
    for (t, pos) in ground.iter().enumerate() {
        if let Some(uid) = rep_ours {
            heal[t][OURS as usize] = g.unit_heal_rate_at(uid, *pos).clamp(0, 100) as u32;
        }
        if let Some(uid) = rep_theirs {
            heal[t][THEIRS as usize] = g.unit_heal_rate_at(uid, *pos).clamp(0, 100) as u32;
        }
    }

    // Strength tables, as the engine reads each pair.
    let city_n = cities.len();
    let mut melee_att = vec![0.0f32; n * n];
    let mut melee_def = vec![0.0f32; n * n];
    let mut ranged_att = vec![0.0f32; n * n];
    let mut ranged_def = vec![0.0f32; n * n];
    let mut city_melee = vec![0.0f32; n * city_n];
    let mut city_ranged = vec![0.0f32; n * city_n];
    for (i, a) in ids.iter().enumerate() {
        let shoots = units[i].flags & (F_RANGED | F_SIEGE) != 0;
        for (j, d) in ids.iter().enumerate() {
            if i == j {
                // The diagonal holds a unit's plain defence, for city strikes.
                let u = &g.units[d];
                melee_def[i * n + j] = (g.unit_strength(u, true)
                    - g.rules.parameters.fortification(u.fortify_turns))
                    as f32;
                continue;
            }
            if sides[i] == sides[j] {
                continue;
            }
            if shoots {
                if let Some((att, def)) = g.ranged_pair_bases(*a, *d) {
                    ranged_att[i * n + j] = att as f32;
                    ranged_def[i * n + j] = def as f32;
                }
            } else if let Some((att, def)) = g.melee_pair_bases(*a, *d) {
                melee_att[i * n + j] = att as f32;
                melee_def[i * n + j] = def as f32;
            }
        }
        for (c, id) in city_ids.iter().enumerate() {
            if let Some((melee, ranged)) = g.city_pair_bases(*a, *id) {
                city_melee[i * city_n + c] = melee as f32;
                city_ranged[i * city_n + c] = ranged as f32;
            }
        }
    }
    let flanks = |owner: usize| {
        if g.battle_flanks_unlocked(owner) {
            2.0
        } else {
            0.0
        }
    };
    let board = Board {
        combat: CombatRules::of(g),
        tiles,
        nbrs,
        river,
        defense,
        land,
        dist,
        edge,
        city_at,
        cities,
        heal,
        supplied,
        flank: [flanks(pid), flanks(target.owner)],
        support: [flanks(pid), flanks(target.owner)],
        n,
        melee_att,
        melee_def,
        ranged_att,
        ranged_def,
        city_melee,
        city_ranged,
        melee_breach_share: knobs().melee_breach_share,
    };
    let state = State::new(&board, units.clone(), city_state.clone());
    let member_rounds = &enter[..member_count];
    let present = member_rounds.iter().filter(|r| **r == 0).count();
    let gathered = member_rounds
        .iter()
        .filter(|r| **r <= GATHERED_TURNS)
        .count();
    let posed = Posed {
        board,
        state,
        city,
        enter,
        entry_hp,
        entry_tile,
        standable,
        members: member_count,
        extras: extra_index,
        support: [NEVER; 2],
        present,
        arriving: member_count - present,
        gathered,
        hostiles: hostile_count,
    };
    Some(PoseLayout {
        posed,
        ground,
        tile_index,
        blocked,
        ids,
        sides,
        classes,
        city_ids,
        city_state,
        units,
    })
}

/// Append freshly spawned hypothetical `extras` (on `board`, a clone of `g`
/// with only `extras` added) to a `PoseLayout` posed without extras, producing
/// the exact same [`Posed`] as posing `&board` with `&extras` from scratch.
fn extend_posed_with_extras(layout: &mut PoseLayout, board: &Game, extras: &[(ShortOf, u32)]) {
    let old_n = layout.ids.len();
    let old_classes_len = layout.classes.len();
    let tiles = layout.ground.len();
    let mut added_extras: Vec<(ShortOf, u32, u32)> = Vec::with_capacity(extras.len());
    for &(what, uid) in extras {
        let Some(pos) = board.units.get(&uid).map(|u| u.pos) else {
            continue;
        };
        let Some(idx) = board.map.tiles.index_of(pos) else {
            continue;
        };
        let tile = layout.tile_index[idx];
        if tile == NO_TILE {
            continue;
        }
        added_extras.push((what, uid, tile));
    }
    if added_extras.is_empty() {
        return;
    }

    for &(what, uid, tile) in &added_extras {
        let idx = layout.ids.len();
        layout.posed.extras.push((what, idx));
        layout.ids.push(uid);
        layout.sides.push(OURS);
        layout.posed.enter.push(NEVER);
        layout.posed.entry_tile.push(tile);

        let u = &board.units[&uid];
        layout
            .posed
            .board
            .supplied
            .push(!board.unit_fuel_starved(u));
        let spec = &board.rules.units[u.kind];
        let class_idx = match layout
            .classes
            .iter()
            .position(|(k, s, _)| *k == u.kind && *s == OURS)
        {
            Some(c) => c as u32,
            None => {
                layout.classes.push((u.kind, OURS, uid));
                (layout.classes.len() - 1) as u32
            }
        };
        let mut flags = 0u32;
        if board.exerts_zoc(u) {
            flags |= F_ZOC;
        }
        if board.unit_ignores_zoc(uid) {
            flags |= F_IGNORES_ZOC;
        }
        if spec.siege {
            flags |= F_SIEGE;
        } else if spec.has_ranged_attack() {
            flags |= F_RANGED;
        } else if spec.is_melee_capable() {
            flags |= F_MELEE | F_CAPTURES;
        }
        if board.siege_may_attack_after_moving(u) {
            flags |= F_MOVE_AND_FIRE;
        }
        if matches!(spec.promotion_class.as_str(), "melee" | "anti_cavalry") {
            flags |= F_WALL_SUPPORTED;
        }
        let max_mp = (board.unit_max_moves(uid) * f64::from(MP)).round() as u32;
        let max_attacks = board.battle_max_attacks(uid).clamp(1, 5) as u8;
        layout.units.push(Unit {
            tile,
            hp: 0,
            mp: max_mp,
            max_mp,
            value: spec.cost as f32,
            side: OURS,
            attacks: max_attacks,
            max_attacks,
            fort: 0,
            flags,
            range: if spec.has_ranged_attack() {
                board.unit_attack_range(uid).clamp(1, 8) as u32
            } else {
                1
            },
            class: class_idx,
            adjacent_shot: board.adjacent_unit_shot_bonus(u) as f32,
            acted: true,
        });
        layout.posed.entry_hp.push(u.hp.clamp(1, 100));
    }

    if layout.classes.len() > old_classes_len {
        let new_classes_n = layout.classes.len().max(1);
        layout
            .posed
            .board
            .edge
            .resize(new_classes_n * tiles * 6, IMPASSABLE);
        layout
            .posed
            .standable
            .resize_with(new_classes_n, || vec![false; tiles]);
        for c in old_classes_len..layout.classes.len() {
            let rep = layout.classes[c].2;
            let step_cost = board.battle_step_costs(rep);
            for (t, pos) in layout.ground.iter().enumerate() {
                for (d, &k) in layout.posed.board.nbrs[t].iter().enumerate() {
                    if k == NO_TILE || layout.blocked[k as usize] {
                        continue;
                    }
                    if let Some(cost) = step_cost(*pos, layout.ground[k as usize]) {
                        layout.posed.board.edge[(c * tiles + t) * 6 + d] =
                            (cost * f64::from(MP)).round().max(1.0) as u32;
                        layout.posed.standable[c][k as usize] = true;
                    }
                }
            }
        }
    }

    let representative = layout
        .sides
        .iter()
        .zip(&layout.posed.board.supplied)
        .position(|(&side, &ready)| side == OURS && ready);
    if let Some(index) = representative.filter(|&index| index >= old_n) {
        let first_extra = layout.ids[index];
        for (t, pos) in layout.ground.iter().enumerate() {
            layout.posed.board.heal[t][OURS as usize] =
                board.unit_heal_rate_at(first_extra, *pos).clamp(0, 100) as u32;
        }
    }

    let new_n = layout.ids.len();
    let city_n = layout.city_ids.len();
    let mut melee_att = vec![0.0f32; new_n * new_n];
    let mut melee_def = vec![0.0f32; new_n * new_n];
    let mut ranged_att = vec![0.0f32; new_n * new_n];
    let mut ranged_def = vec![0.0f32; new_n * new_n];
    for i in 0..old_n {
        let old_row = i * old_n;
        let new_row = i * new_n;
        melee_att[new_row..new_row + old_n]
            .copy_from_slice(&layout.posed.board.melee_att[old_row..old_row + old_n]);
        melee_def[new_row..new_row + old_n]
            .copy_from_slice(&layout.posed.board.melee_def[old_row..old_row + old_n]);
        ranged_att[new_row..new_row + old_n]
            .copy_from_slice(&layout.posed.board.ranged_att[old_row..old_row + old_n]);
        ranged_def[new_row..new_row + old_n]
            .copy_from_slice(&layout.posed.board.ranged_def[old_row..old_row + old_n]);
    }
    for i in 0..old_n {
        if layout.sides[i] == OURS {
            continue;
        }
        let a = layout.ids[i];
        let shoots = layout.units[i].flags & (F_RANGED | F_SIEGE) != 0;
        for j in old_n..new_n {
            let d = layout.ids[j];
            if shoots {
                if let Some((att, def)) = board.ranged_pair_bases(a, d) {
                    ranged_att[i * new_n + j] = att as f32;
                    ranged_def[i * new_n + j] = def as f32;
                }
            } else if let Some((att, def)) = board.melee_pair_bases(a, d) {
                melee_att[i * new_n + j] = att as f32;
                melee_def[i * new_n + j] = def as f32;
            }
        }
    }
    layout.posed.board.city_melee.resize(new_n * city_n, 0.0);
    layout.posed.board.city_ranged.resize(new_n * city_n, 0.0);
    for i in old_n..new_n {
        let a = layout.ids[i];
        let u = &board.units[&a];
        melee_def[i * new_n + i] = (board.unit_strength(u, true)
            - board.rules.parameters.fortification(u.fortify_turns))
            as f32;
        let shoots = layout.units[i].flags & (F_RANGED | F_SIEGE) != 0;
        for j in 0..old_n {
            if layout.sides[j] == OURS {
                continue;
            }
            let d = layout.ids[j];
            if shoots {
                if let Some((att, def)) = board.ranged_pair_bases(a, d) {
                    ranged_att[i * new_n + j] = att as f32;
                    ranged_def[i * new_n + j] = def as f32;
                }
            } else if let Some((att, def)) = board.melee_pair_bases(a, d) {
                melee_att[i * new_n + j] = att as f32;
                melee_def[i * new_n + j] = def as f32;
            }
        }
        for (c, id) in layout.city_ids.iter().enumerate() {
            if let Some((melee, ranged)) = board.city_pair_bases(a, *id) {
                layout.posed.board.city_melee[i * city_n + c] = melee as f32;
                layout.posed.board.city_ranged[i * city_n + c] = ranged as f32;
            }
        }
    }

    layout.posed.board.n = new_n;
    layout.posed.board.melee_att = melee_att;
    layout.posed.board.melee_def = melee_def;
    layout.posed.board.ranged_att = ranged_att;
    layout.posed.board.ranged_def = ranged_def;
    layout.posed.state = State::new(
        &layout.posed.board,
        layout.units.clone(),
        layout.city_state.clone(),
    );
}

/// What a set of rollouts saw.
#[derive(Default)]
struct Tally {
    captured: [u32; HORIZON],
    lost: u32,
    turn_sum: u32,
    taken: u32,
    runs: u32,
    health: [f32; HORIZON],
}

impl Tally {
    fn p(&self) -> f32 {
        if self.runs == 0 {
            0.0
        } else {
            self.captured[HORIZON - 1] as f32 / self.runs as f32
        }
    }

    fn forecast(&self, posed: &Posed) -> AssaultForecast {
        let runs = self.runs.max(1) as f32;
        let mut by_turn = [0.0f32; HORIZON];
        for (p, count) in by_turn.iter_mut().zip(&self.captured) {
            *p = *count as f32 / runs;
        }
        AssaultForecast {
            by_turn,
            units_lost: self.lost as f32 / runs,
            mean_turn: (self.taken > 0).then(|| self.turn_sum as f32 / self.taken as f32),
            short_of: None,
            present: posed.present,
            arriving: posed.arriving,
            gathered: posed.gathered,
            hostiles: posed.hostiles,
            rollouts: self.runs,
            city_health: self.health.map(|sum| sum / runs),
        }
    }
}

/// Put unit `i` on the board at its entry tile, or the nearest free tile a
/// unit of its class may stand on, two or more from the city. False when the
/// board has no room this turn.
fn place(sim: &mut Sim, posed: &Posed, i: usize) -> bool {
    let b = &posed.board;
    let class = sim.s.units[i].class as usize;
    let city_tile = b.cities[posed.city].tile;
    let want = posed.entry_tile[i];
    let free = |t: u32| {
        sim.s.occ[t as usize] == NO_UNIT
            && b.city_at[t as usize] == NO_CITY
            && posed.standable[class][t as usize]
    };
    let tile = if free(want) {
        Some(want)
    } else {
        // The nearest, and the first of those as near.
        (sim.near(want).iter().copied()).find(|t| free(*t) && b.d(*t, city_tile) >= 2)
    };
    let Some(tile) = tile else {
        return false;
    };
    let unit = &mut sim.s.units[i];
    unit.hp = posed.entry_hp[i];
    unit.tile = tile;
    unit.mp = 0;
    unit.attacks = 0;
    unit.fort = 0;
    unit.acted = true;
    sim.s.occ[tile as usize] = i as u32;
    true
}

/// [`ROLLOUTS`] sieges played forward from `posed`, with `extra` (a
/// hypothetical's index and its entry round) on the board too.
fn play_out(
    posed: &Posed,
    extra: Option<(usize, u8)>,
    seed: u64,
    rollouts: u32,
    air_volleys: &[AirVolley],
) -> Tally {
    play_out_inner(posed, extra, seed, rollouts, air_volleys, Reads::Everything)
}

/// Whether the besieged city is sure to stand: no luck of ours, and no order
/// of our blows, brings its health to nothing in the turns that are left.
///
/// Every soldier counts as unhurt and beside the city from the turn after it
/// arrives (`enter`), and lands every attack at the highest roll. Each turn's
/// blows count at the walls and wounds the city has at the end of that turn,
/// where they do the most. The city's healing is left out. A rollout never does
/// better, so where this is true none records a capture.
///
/// It is asked again and again in every rollout, so what a set of soldiers
/// does in a turn is added up once and kept until the set changes.
struct LastStand<'a> {
    posed: &'a Posed,
    enter: &'a [u8],
    air_volleys: &'a [AirVolley],
    strikers: Vec<Striker>,
    /// The walls count as breached at this much or less.
    breach: i32,
    /// The turn's blows of those that strike, by the city's wounds, where
    /// `added` holds `set`.
    sums: [Blows; WOUNDS],
    added: [u32; WOUNDS],
    set: u32,
}

/// The strengths a city's wounds can cost it: 0 to 10 (`Sim::city_strength`).
const WOUNDS: usize = 11;

/// The strength the wounds of a city at `hp` of 200 cost it, in whole numbers.
fn wounds_at(hp: i32) -> usize {
    ((210 - hp.clamp(0, 200)) / 20) as usize
}

/// How a soldier's blows meet the walls.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Strikes {
    /// From range: it wears the walls down and the city behind them.
    Shot,
    /// Hand to hand, and a Battering Ram or Siege Tower works for it.
    Helped,
    /// Hand to hand, once the walls are breached.
    Plain,
}

/// What one soldier's turn does to the city at the highest rolls.
struct Striker {
    /// Its index among the units.
    unit: usize,
    /// The first turn it strikes in; [`NEVER_STRIKES`] where it is dead or
    /// comes too late.
    from: u32,
    attacks: i32,
    how: Strikes,
    /// One blow, by the city's wounds.
    blows: [i32; WOUNDS],
    /// What the turn's blows take off the walls without a Ram.
    off_walls: [i32; WOUNDS],
}

const NEVER_STRIKES: u32 = u32::MAX;

/// One turn's blows, by how they meet the walls ([`Strikes`]): in full, and
/// what they take off the walls without a Ram.
#[derive(Clone, Copy, Default)]
struct Blows {
    full: [i32; 3],
    off_walls: [i32; 3],
    /// How many there are.
    count: [i32; 3],
}

impl<'a> LastStand<'a> {
    fn new(posed: &'a Posed, enter: &'a [u8], air_volleys: &'a [AirVolley]) -> Self {
        let (b, c) = (&posed.board, posed.city);
        let spec = &b.cities[c];
        let top_roll = b.combat.low + b.combat.faces.saturating_sub(1) as f32;
        let ours = posed.state.units.iter().enumerate();
        let strikers = ours
            .filter(|(_, unit)| unit.side == OURS)
            .map(|(i, unit)| {
                let at = i * b.cities.len() + c;
                let (shoots, attacks) = (unit.shoots(), i32::from(unit.max_attacks));
                let strength = if shoots {
                    b.city_ranged[at]
                } else {
                    b.city_melee[at]
                };
                let share = if unit.has(F_SIEGE) {
                    1.0
                } else if shoots {
                    0.5
                } else {
                    0.15
                };
                let blows = std::array::from_fn(|wounds| {
                    let defence = (spec.strength - wounds as f32).max(0.0);
                    let most = blow_scale(strength.max(0.0), defence) * top_roll;
                    (most.round() as i32).clamp(1, crate::game::CITY_BLOW_CAP)
                });
                Striker {
                    unit: i,
                    from: NEVER_STRIKES,
                    attacks,
                    how: if shoots {
                        Strikes::Shot
                    } else if unit.has(F_WALL_SUPPORTED) {
                        Strikes::Helped
                    } else {
                        Strikes::Plain
                    },
                    blows,
                    off_walls: blows.map(|blow| attacks * Game::wall_loss(blow, share)),
                }
            })
            .collect();
        Self {
            posed,
            enter,
            air_volleys,
            strikers,
            breach: if b.melee_breach_share <= 0.0 {
                i32::MAX
            } else {
                (b.melee_breach_share * spec.wall_max as f32).floor() as i32
            },
            sums: [Blows::default(); WOUNDS],
            added: [0; WOUNDS],
            set: 1,
        }
    }

    /// The blows of `round` against a city with these `wounds`.
    fn blows(&mut self, wounds: usize, round: u32) -> &Blows {
        if self.added[wounds] != self.set {
            self.added[wounds] = self.set;
            let mut sum = Blows::default();
            for s in self.strikers.iter().filter(|s| s.from <= round) {
                let how = s.how as usize;
                sum.full[how] += s.attacks * s.blows[wounds];
                sum.off_walls[how] += s.off_walls[wounds];
                sum.count[how] += s.attacks;
            }
            self.sums[wounds] = sum;
        }
        &self.sums[wounds]
    }

    /// What the blows of `round` that meet the walls as `held` says do to a
    /// city with these `wounds`, behind walls that keep back `standing` 256ths
    /// (`Game::city_damage_through_walls`).
    fn through_walls(&self, wounds: usize, round: u32, held: [bool; 3], standing: i32) -> i32 {
        let mut felt = 0;
        for s in self.strikers.iter().filter(|s| s.from <= round) {
            if held[s.how as usize] {
                let blow = s.blows[wounds];
                felt += s.attacks * (blow - ((blow * standing) >> 8)).max(1);
            }
        }
        felt
    }

    /// The first turn the city might fall in, of our turns `first` to `last`
    /// from the board `now` before them; `None` where it is sure to stand. A
    /// soldier that is not `on_board` is still to come; one that is and does
    /// not live strikes no more.
    fn may_fall(&mut self, now: &State, on_board: &[bool], first: u8, last: u8) -> Option<u8> {
        let (b, c) = (&self.posed.board, self.posed.city);
        let wall_max = b.cities[c].wall_max;
        let (mut hp, mut wall) = (now.city_hp[c], now.city_wall[c]);
        if hp <= 0 || now.city_side[c] == OURS {
            return Some(first);
        }
        let (first_turn, last_turn) = (u32::from(first), u32::from(last));
        let (mut changed, mut to_come) = (false, false);
        for s in &mut self.strikers {
            let from = if !on_board[s.unit] {
                u32::from(self.enter[s.unit]) + 1
            } else if now.units[s.unit].alive() {
                0
            } else {
                NEVER_STRIKES
            };
            let from = if from <= first_turn {
                // Which turn it came in no longer matters.
                0
            } else if from <= last_turn {
                to_come = true;
                from
            } else {
                NEVER_STRIKES
            };
            changed |= from != s.from;
            s.from = from;
        }
        // Where one is to come, the sums are those of a later turn.
        if changed || to_come {
            self.set += 1;
        }
        let given = now.city_support.get(c).copied().unwrap_or(0);
        for round in first..=last {
            let turn = u32::from(round);
            if to_come && round > first && self.strikers.iter().any(|s| s.from == turn) {
                self.set += 1;
            }
            let mut help = given;
            for (k, bit) in [SUPPORT_RAM, SUPPORT_TOWER].into_iter().enumerate() {
                if self.posed.support[k] < round {
                    help |= bit;
                }
            }
            let (ram, tower) = (help & SUPPORT_RAM != 0, help & SUPPORT_TOWER != 0);
            if let Some(volley) = self.air_volleys.get(usize::from(round) - 1) {
                wall = (wall - i32::from(volley.walls)).max(0);
                hp = (hp - i32::from(volley.health)).max(1);
            }
            // How wounded the city ends the turn depends on the blows, and they
            // on that. Read them on a city at no health, then once more on the
            // health it is sure to keep. The first reading may be a rough one,
            // of more than they do.
            let (mut left, mut wall_left) = (0, wall);
            let mut exact = false;
            for rough in [true, false] {
                let wounds = wounds_at(left);
                if exact && wounds == wounds_at(0) {
                    break;
                }
                let Blows {
                    full,
                    off_walls,
                    count,
                } = *self.blows(wounds, turn);
                let [shot, helped, plain] = [0, 1, 2];
                // Melee without a Ram or Tower waits for the breach
                // (`Board::melee_breach_share`), which only the others can open.
                wall_left = wall - off_walls[shot];
                let mut waiting = off_walls[plain];
                if ram {
                    wall_left -= full[helped];
                } else if tower {
                    wall_left -= off_walls[helped];
                } else {
                    waiting += off_walls[helped];
                }
                let breached = wall_left.max(0) <= self.breach;
                if breached {
                    wall_left -= waiting;
                }
                wall_left = wall_left.max(0);
                // A Siege Tower's soldiers pass the walls.
                let held = [true, !tower && (ram || breached), breached];
                let meeting = |of: [i32; 3]| {
                    of[shot]
                        + if held[helped] { of[helped] } else { 0 }
                        + if held[plain] { of[plain] } else { 0 }
                };
                exact = true;
                let felt = if wall_left <= 0 || wall_max <= 0 {
                    meeting(full)
                } else if wall_left >= wall_max {
                    // Whole walls let a single point of each blow through.
                    meeting(count)
                } else {
                    let standing = wall_left * 256 / wall_max;
                    if rough {
                        // What the walls keep of a blow is cut to a whole
                        // number, and at least a point of it is felt.
                        exact = false;
                        let all = meeting(full);
                        all - ((all * standing) >> 8) + meeting(count)
                    } else {
                        self.through_walls(wounds, turn, held, standing)
                    }
                };
                left = hp - felt - if tower { full[helped] } else { 0 };
                if exact && left <= 0 {
                    return Some(round);
                }
            }
            (hp, wall) = (left, wall_left);
        }
        None
    }

    /// When to ask again after the answer before `turn` that the city might
    /// fall in `falls`: the longer it stands at the worst, the sooner a loss of
    /// ours can settle it.
    fn ask_again(turn: u8, falls: u8, last: u8) -> u8 {
        turn + ((last + 1).saturating_sub(falls) / 2).max(1)
    }
}

/// What is read of a set of rollouts.
#[derive(Clone, Copy)]
enum Reads<'a> {
    /// The captures, our losses and the city's health, over all [`HORIZON`]
    /// turns.
    Everything,
    /// The captures alone. Before each rollout this is asked, with what the
    /// ones before saw and how many are left, for the last turn that matters:
    /// `None` once the answer is settled, and never a later turn than before.
    Captures(&'a dyn Fn(&Tally, u32) -> Option<usize>),
}

/// [`Reads::Captures`] within `turns`, for a caller that has no use for fewer
/// than `least` of them.
fn captures(turns: usize, least: u32) -> impl Fn(&Tally, u32) -> Option<usize> {
    let turns = turns.clamp(1, HORIZON);
    move |seen, left| (seen.captured[turns - 1] + left >= least).then_some(turns)
}

/// The captures in [`ROLLOUTS`] that read as `chance` or more.
fn captures_for(chance: f32) -> u32 {
    (0..=ROLLOUTS)
        .find(|count| *count as f32 / ROLLOUTS as f32 >= chance)
        .unwrap_or(ROLLOUTS + 1)
}

/// [`play_out`] for a caller that reads less than everything.
///
/// Where only the captures are read, a siege ends when no more can come: our
/// side has nobody left who could take the city, on the board or on the way,
/// or the city is sure to stand for the turns that are left ([`LastStand`]).
/// Air volleys alone take no city. No siege is played once the answer is
/// settled; `Tally::runs` says how many were.
fn play_out_inner(
    posed: &Posed,
    extra: Option<(usize, u8)>,
    seed: u64,
    rollouts: u32,
    air_volleys: &[AirVolley],
    reads: Reads<'_>,
) -> Tally {
    let seen = Tally::default();
    play_on(posed, extra, seed, seen, rollouts, air_volleys, reads)
}

/// [`play_out_inner`] up to `rollouts`, from the ones `seen` already: the first
/// `seen.runs` of the same siege, read for the same turns.
fn play_on(
    posed: &Posed,
    extra: Option<(usize, u8)>,
    seed: u64,
    seen: Tally,
    rollouts: u32,
    air_volleys: &[AirVolley],
    reads: Reads<'_>,
) -> Tally {
    let capture_only = matches!(reads, Reads::Captures(_));
    let last_turn = |seen: &Tally, left: u32| match reads {
        Reads::Everything => Some(HORIZON as u8),
        Reads::Captures(ask) => ask(seen, left).map(|turn| turn.clamp(1, HORIZON) as u8),
    };
    if posed.members == 0 && extra.is_none() {
        if capture_only || rollouts == 0 {
            return Tally {
                runs: rollouts,
                ..Tally::default()
            };
        }
        if rollouts > 1 && air_volleys.is_empty() {
            // With zero OURS units and no air volleys, no combat occurs and
            // enemy city healing is 100% deterministic across all rollouts.
            let mut single = play_out_inner(posed, None, seed, 1, air_volleys, reads);
            let scale = rollouts as f32;
            for h in &mut single.health {
                *h *= scale;
            }
            single.runs = rollouts;
            return single;
        }
    }
    let mut tally = seen;
    let Some(farthest) = last_turn(&tally, rollouts - tally.runs) else {
        return tally;
    };
    let mut enter_owned;
    let enter: &[u8] = if let Some((i, round)) = extra {
        enter_owned = posed.enter.clone();
        enter_owned[i] = round;
        &enter_owned
    } else {
        &posed.enter
    };
    let n = posed.state.units.len();
    // Nobody yet: each soldier strikes from the turn after its arrival.
    let mut on_board = vec![false; n];
    let mut first_question = 2;
    let mut last_stand = capture_only.then(|| LastStand::new(posed, enter, air_volleys));
    // In `fight_model`, only an `OURS` unit with `F_CAPTURES` can capture a
    // city (`strike_city_melee`). Reinforcements placed at `at == round` act
    // starting on `round + 1`, so a capturer can only take the city within
    // `farthest` turns if it starts alive on board (`at == 0`) or arrives before
    // the last of them. When `capture_only` is set and no such capturer exists,
    // every rollout records zero captures.
    if capture_only && posed.state.city_side[posed.city] != OURS {
        let any_capturer = (0..posed.members).chain(extra.map(|(i, _)| i)).any(|i| {
            let unit = &posed.state.units[i];
            unit.side == OURS
                && unit.has(F_CAPTURES)
                && ((enter[i] == 0 && unit.alive()) || enter[i] < farthest)
        });
        let stand = last_stand.as_mut().filter(|_| any_capturer);
        let Some(falls) =
            stand.and_then(|stand| stand.may_fall(&posed.state, &on_board, 1, farthest))
        else {
            return Tally {
                runs: rollouts,
                ..Tally::default()
            };
        };
        first_question = LastStand::ask_again(1, falls, farthest);
    }
    let weights = Weights {
        enemy_aggression: knobs().enemy_aggression,
        ..Weights::default()
    };
    let mut sim = Sim::new(&posed.board, &posed.state, weights, Some(posed.city as u32));
    let mut deferred_ours = 0usize;
    let mut deferred_theirs = 0usize;
    for (&at, unit) in enter.iter().zip(&posed.state.units) {
        if at > 0 && at <= farthest {
            if unit.side == OURS {
                deferred_ours += 1;
            } else {
                deferred_theirs += 1;
            }
        }
    }
    for run in tally.runs..rollouts {
        let Some(last) = last_turn(&tally, rollouts - run) else {
            break;
        };
        sim.reset(
            &posed.state,
            mix(seed ^ u64::from(run + 1).wrapping_mul(0xA24B_AED4_963E_E407)),
        );
        let mut rem_ours = deferred_ours;
        let mut rem_theirs = deferred_theirs;
        for (flag, (round, unit)) in on_board
            .iter_mut()
            .zip(enter.iter().zip(&posed.state.units))
        {
            *flag = *round == 0 && unit.alive();
            if *round == 0 && !unit.alive() {
                if unit.side == OURS {
                    rem_ours += 1;
                } else {
                    rem_theirs += 1;
                }
            }
        }
        if let Some((i, 0)) = extra {
            let was_on = on_board[i];
            let placed = place(&mut sim, posed, i);
            on_board[i] = placed;
            let rem = if posed.state.units[i].side == OURS {
                &mut rem_ours
            } else {
                &mut rem_theirs
            };
            if !was_on && placed {
                *rem = rem.saturating_sub(1);
            } else if was_on && !placed {
                *rem += 1;
            }
        }
        let mut taken = None;
        let mut question = first_question;
        for round in 1..=last {
            // The first turn was asked about above, for every siege at once.
            if let Some(stand) = last_stand.as_mut().filter(|_| round >= question) {
                let Some(falls) = stand.may_fall(&sim.s, &on_board, round, last) else {
                    break;
                };
                question = LastStand::ask_again(round, falls, last);
            }
            // Our Battering Ram and Siege Tower work from the turn after
            // they stand beside the city.
            for (k, bit) in [SUPPORT_RAM, SUPPORT_TOWER].into_iter().enumerate() {
                if posed.support[k] < round {
                    sim.s.city_support[posed.city] |= bit;
                }
            }
            if round == 1 {
                // This turn's moves are still ours; the heal came at its start.
                for unit in sim.s.units.iter_mut() {
                    if unit.alive() && unit.side == OURS {
                        unit.mp = unit.max_mp;
                        unit.attacks = unit.max_attacks;
                    }
                }
            } else {
                sim.begin_side(OURS);
            }
            // Sorties precede our ground actions. A bomber can strip walls
            // or reduce a city to one health, but it cannot take it. The
            // enemy still moves, heals, and shoots during every air round.
            if let Some(volley) = air_volleys.get(usize::from(round) - 1) {
                let city = posed.city;
                sim.s.city_wall[city] = (sim.s.city_wall[city] - i32::from(volley.walls)).max(0);
                sim.s.city_hp[city] = (sim.s.city_hp[city] - i32::from(volley.health)).max(1);
            }
            sim.side_turn(OURS);
            if sim.s.city_side[posed.city] == OURS {
                taken = Some(round);
                break;
            }
            if capture_only {
                if round == last {
                    break;
                }
                let capturer_left = (0..posed.members).chain(extra.map(|(i, _)| i)).any(|i| {
                    let u = &sim.s.units[i];
                    u.side == OURS
                        && u.has(F_CAPTURES)
                        && (u.alive() || (!on_board[i] && enter[i] < last))
                });
                if !capturer_left {
                    break;
                }
            }
            if rem_ours > 0 {
                for (i, &at) in enter.iter().enumerate() {
                    if at <= round && sim.s.units[i].side == OURS && !on_board[i] {
                        let placed = place(&mut sim, posed, i);
                        on_board[i] = placed;
                        if placed {
                            rem_ours -= 1;
                            if rem_ours == 0 {
                                break;
                            }
                        }
                    }
                }
            }
            sim.begin_side(THEIRS);
            sim.side_turn(THEIRS);
            if rem_theirs > 0 {
                for (i, &at) in enter.iter().enumerate() {
                    // A unit the board had no room for tries again next turn.
                    if at <= round && sim.s.units[i].side == THEIRS && !on_board[i] {
                        let placed = place(&mut sim, posed, i);
                        on_board[i] = placed;
                        if placed {
                            rem_theirs -= 1;
                            if rem_theirs == 0 {
                                break;
                            }
                        }
                    }
                }
            }
            if !capture_only {
                tally.health[round as usize - 1] +=
                    (sim.s.city_hp[posed.city].max(0) + sim.s.city_wall[posed.city].max(0)) as f32;
            } else if round < last {
                let capturer_left = (0..posed.members).chain(extra.map(|(i, _)| i)).any(|i| {
                    let u = &sim.s.units[i];
                    u.side == OURS
                        && u.has(F_CAPTURES)
                        && (u.alive() || (!on_board[i] && enter[i] < last))
                });
                if !capturer_left {
                    break;
                }
            }
        }
        if !capture_only {
            let ours = (0..posed.members).chain(extra.map(|(i, _)| i));
            tally.lost += ours
                .filter(|i| on_board[*i] && !sim.s.units[*i].alive())
                .count() as u32;
        }
        if let Some(round) = taken {
            for count in tally.captured[(round as usize - 1)..].iter_mut() {
                *count += 1;
            }
            tally.turn_sum += u32::from(round);
            tally.taken += 1;
        }
        tally.runs += 1;
    }
    tally
}

/// The dice for a city's forecast this turn.
fn seed_for(center: Pos, turn: u32) -> u64 {
    mix(((center.0 as u32 as u64) << 32) ^ (center.1 as u32 as u64) ^ (u64::from(turn) << 52))
}

/// Whether `pid` can lay `kind` down in any city now.
fn buildable_now(g: &Game, pid: usize, cities: &[u32], kind: Name, spec: &UnitSpec) -> bool {
    spec.buildable
        && spec
            .tech
            .as_ref()
            .is_none_or(|tech| g.players[pid].techs.contains(tech))
        && spec
            .civic
            .as_ref()
            .is_none_or(|civic| g.players[pid].civics.contains(civic))
        && spec
            .unique_to
            .as_deref()
            .is_none_or(|civ| g.owns_civ_unique(pid, civ))
        && cities
            .iter()
            .any(|&cid| g.can_produce(pid, cid, &Item::Unit { unit: kind }))
}

/// The strongest kind `fits` takes, by `key`, among the kinds `pid` fields
/// or can build now.
fn best_kind(
    g: &Game,
    pid: usize,
    cities: &[u32],
    fits: fn(&UnitSpec) -> bool,
    key: fn(&UnitSpec) -> f64,
) -> Option<Name> {
    let fielded: BTreeSet<Name> = g
        .units
        .values()
        .filter(|unit| unit.owner == pid && fits(&g.rules.units[unit.kind]))
        .map(|unit| unit.kind)
        .collect();
    let mut kinds: Vec<(Name, f64)> = g
        .rules
        .units
        .iter()
        .filter(|(_, spec)| fits(spec))
        .map(|(kind, spec)| (*kind, key(spec)))
        .collect();
    kinds.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    kinds
        .into_iter()
        .find(|(kind, _)| {
            fielded.contains(kind) || buildable_now(g, pid, cities, *kind, &g.rules.units[*kind])
        })
        .map(|(kind, _)| kind)
}

/// The force's most common kind, the stronger on a tie.
fn body_kind(g: &Game, members: &[u32]) -> Option<Name> {
    let mut counts: BTreeMap<Name, usize> = BTreeMap::new();
    for uid in members {
        *counts.entry(g.units[uid].kind).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| {
                    g.rules.units[a.0]
                        .strength
                        .total_cmp(&g.rules.units[b.0].strength)
                })
                .then_with(|| b.0.cmp(&a.0))
        })
        .map(|(kind, _)| kind)
}

/// Rollouts per candidate in the corps search's ranking; the corps it
/// settles on is read with the full [`ROLLOUTS`].
const SEARCH_ROLLOUTS: u32 = 24;
/// The corps search reads a candidate set in full once its quick reading is
/// within this of the chance asked for.
const SEARCH_MARGIN: f32 = 0.15;

/// The support units a reading counts: a Battering Ram works on walls under
/// Medieval Walls, a Siege Tower under Renaissance Walls
/// (`Game::city_allows_siege_support`).
const SUPPORT_KINDS: [&str; 2] = ["battering_ram", "siege_tower"];

/// Hypothetical units a reading adds to the force: `count` of `kind`,
/// arriving `turns` from now at the edge of the board nearest our cities.
/// A Battering Ram or Siege Tower among them stands beside the city on the
/// turn its walk from that edge brings it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Recruit {
    pub(crate) kind: Name,
    pub(crate) count: u32,
    pub(crate) turns: u32,
}

/// A unit the corps search may add.
struct Candidate {
    uid: u32,
    cost: f64,
    /// The nearer the city, the more.
    near: i32,
    /// The captures it was last seen to bring the corps, as a share.
    hope: f32,
}

impl Candidate {
    /// What decides between two that read alike.
    fn tie(&self) -> (f64, i32, Reverse<u32>) {
        (self.cost, self.near, Reverse(self.uid))
    }
}

/// What one corps search found: the corps it ended with, and whether its
/// reading reached the chance asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CorpsSearch {
    reached: bool,
    corps: Option<AssaultCorps>,
}

/// The smallest corps a pool offers against a city, and its reading.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AssaultCorps {
    /// Land soldiers and support units of the pool, in the order the search
    /// took them.
    pub(crate) members: Vec<u32>,
    /// The captures within the turns the search was asked for, and no more.
    pub(crate) forecast: AssaultForecast,
}

struct CorpsGoal<'a> {
    want_p: f32,
    horizon: usize,
    air_volleys: &'a [AirVolley],
}

/// The board a reading plays: `g` itself at war, or a copy with the war
/// declared.
fn war_board(g: &Game, pid: usize, owner: usize) -> Option<Game> {
    if g.is_at_war(pid, owner) {
        return None;
    }
    let mut board = g.clone();
    board.at_war.insert((pid.min(owner), pid.max(owner)));
    Some(board)
}

/// Turns for a support unit standing at `pos` to stand beside the city:
/// its route to the board's edge, then the walk in.
fn support_turns(g: &Game, uid: u32, center: Pos) -> Option<u32> {
    let unit = g.units.get(&uid)?;
    let moves = g.unit_max_moves(uid).max(1.0);
    let walk_in = |tiles: i32| (f64::from(tiles.max(0)) / moves).ceil() as u32;
    let d = g.wdist(unit.pos, center);
    if d <= GROUND_RADIUS {
        return Some(walk_in(d - 1));
    }
    let routes = routes_in_search(g, uid, center, &[unit.pos], (d + 1).min(ROUTE_REACH));
    let (cost, _) = routes.get(g, unit.pos)?;
    let to_edge = (f64::from(cost) / (moves * f64::from(MP))).ceil() as u32;
    Some(to_edge + walk_in(GROUND_RADIUS - 1))
}

/// The round at whose end our Battering Ram, and our Siege Tower, stand
/// beside city `cid`, from the support units in `units` and `recruits`;
/// [`NEVER`] without one, or where the city's walls are beyond it.
fn support_rounds(
    g: &Game,
    pid: usize,
    cid: u32,
    center: Pos,
    units: &[u32],
    recruits: &[Recruit],
) -> [u8; 2] {
    let mut rounds = [NEVER; 2];
    for (k, kind) in SUPPORT_KINDS.iter().enumerate() {
        if !g.city_allows_siege_support(cid, kind) {
            continue;
        }
        let name = Name::new(kind);
        let fielded = units
            .iter()
            .filter(|uid| {
                g.units
                    .get(uid)
                    .is_some_and(|unit| unit.owner == pid && unit.kind == name)
            })
            .filter_map(|uid| support_turns(g, *uid, center));
        let moves = g
            .rules
            .units
            .get(kind)
            .map_or(2.0, |spec| spec.moves.max(1.0));
        let walk_in = (f64::from(GROUND_RADIUS - 1) / moves).ceil() as u32;
        let recruited = recruits
            .iter()
            .filter(|recruit| recruit.kind == name && recruit.count > 0)
            .map(|recruit| recruit.turns + walk_in);
        if let Some(turns) = fielded.chain(recruited).min() {
            if turns <= HORIZON as u32 {
                rounds[k] = turns as u8;
            }
        }
    }
    rounds
}

/// Spawn the fighting recruits on `board` at free tiles of the board's edge
/// nearest our cities; their entry rounds go in `arrive`.
fn spawn_recruits(
    board: &mut Game,
    pid: usize,
    center: Pos,
    recruits: &[Recruit],
    arrive: &mut BTreeMap<u32, u8>,
) -> Vec<u32> {
    let anchor = board
        .player_city_ids(pid)
        .into_iter()
        .map(|id| board.cities[&id].pos)
        .min_by_key(|pos| (board.wdist(*pos, center), *pos))
        .unwrap_or(center);
    let free = |g: &Game, pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            && g.city_at(pos).is_none()
            && g.unit_ids_at(pos).is_empty()
    };
    let mut spots: Vec<Pos> = [GROUND_RADIUS, GROUND_RADIUS - 1]
        .into_iter()
        .flat_map(|r| board.wring(center, r))
        .filter(|pos| free(board, *pos))
        .collect();
    spots.sort_by_key_shared(|pos| (board.wdist(*pos, anchor), *pos));
    spots.dedup();
    let mut spots = spots.into_iter();
    let mut spawned = Vec::new();
    for recruit in recruits {
        let Some(spec) = board.rules.units.get(recruit.kind.as_str()) else {
            continue;
        };
        let fights = spec.class == "military"
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && (spec.is_melee_capable() || spec.has_ranged_attack());
        if !fights || recruit.turns > HORIZON as u32 {
            continue;
        }
        for _ in 0..recruit.count {
            let Some(spot) = spots.next() else {
                return spawned;
            };
            let uid = board.spawn_unit(recruit.kind.as_str(), pid, spot);
            arrive.insert(uid, recruit.turns as u8);
            spawned.push(uid);
        }
    }
    spawned
}

/// Minimum integer captures in `0..=rollouts` needed for
/// `c as f32 / rollouts as f32 - base_p` to be `>= SHORT_OF_GAIN` and strictly
/// `> best_gain`. Returns `rollouts + 1` when no count can qualify.
fn min_short_of_captures(base_p: f32, best_gain: f32, rollouts: u32) -> u32 {
    let runs = rollouts as f32;
    for c in 0..=rollouts {
        let gain = c as f32 / runs - base_p;
        if gain >= SHORT_OF_GAIN && gain > best_gain {
            return c;
        }
    }
    rollouts + 1
}

/// What a siege under way asks of its rollouts: whether the captures within
/// [`GO_HORIZON`] come to [`GO_P`] and to [`HOLD_P`] and, where a hopeless
/// reading counts (`counts`), whether those within [`HORIZON`] come to
/// [`HOPELESS_P`]. A reading that may be hopeless is played in full.
fn siege_answers(counts: bool) -> impl Fn(&Tally, u32) -> Option<usize> {
    let [go, hold, hope] = [GO_P, HOLD_P, HOPELESS_P].map(captures_for);
    move |seen, left| {
        let soon = seen.captured[GO_HORIZON - 1];
        let known = |needed: u32| soon >= needed || soon + left < needed;
        if counts && seen.captured[HORIZON - 1] < hope {
            Some(HORIZON)
        } else {
            (!known(go) || !known(hold)).then_some(GO_HORIZON)
        }
    }
}

/// A reading of `members` before `cid` on `g`'s board, as far as it is
/// `asked` for. What the force is short of takes the same rollouts again with
/// one hypothetical unit of each kind, spawned on a clone of the board only
/// when the base curve leaves enough headroom for [`SHORT_OF_GAIN`].
/// `stood_down` is a siege that waits whatever this reads.
#[allow(clippy::too_many_arguments)]
fn forecast_of(
    g: &Game,
    pid: usize,
    cid: u32,
    members: &[u32],
    hostiles: &[u32],
    arrive: &BTreeMap<u32, u8>,
    support: [u8; 2],
    asked: Asked,
    stood_down: bool,
) -> Option<AssaultForecast> {
    let city = g.cities.get(&cid)?;
    let mut layout = pose_layout(g, pid, cid, members, hostiles, &[], arrive)?;
    layout.posed.support = support;
    let posed = &layout.posed;
    let seed = seed_for(city.pos, g.turn);
    let play = |reads: Reads<'_>| play_out_inner(posed, None, seed, ROLLOUTS, &[], reads);
    let (base, short_of) = match asked {
        Asked::All => (play_out(posed, None, seed, ROLLOUTS, &[]), true),
        Asked::Captures => (play(Reads::Captures(&captures(HORIZON, 0))), false),
        Asked::Siege => {
            let counts = !stood_down && can_be_hopeless(city, &Tally::default().forecast(posed));
            let mut base = play(Reads::Captures(&siege_answers(counts)));
            // The rollouts it did without count as no capture: the answers
            // are the same.
            base.runs = ROLLOUTS;
            let hopeless = counts && base.p() < HOPELESS_P;
            (base, hopeless)
        }
    };
    let mut forecast = base.forecast(posed);
    if short_of {
        let base_p = base.p();
        let settled = base_p >= 1.0 || min_short_of_captures(base_p, 0.0, ROLLOUTS) > ROLLOUTS;
        forecast.short_of = Some(if settled {
            ShortOf::Nothing
        } else {
            let any = asked == Asked::Siege;
            probe_short_of_extras(g, pid, city.pos, members, &mut layout, seed, base_p, any)
        });
    }
    Some(forecast)
}

/// Whether a low reading of a siege is one of the city: the force has
/// gathered, and the city is not falling already.
fn can_be_hopeless(city: &City, forecast: &AssaultForecast) -> bool {
    let falling = city.wall_hp <= 0 && city.hp <= FALLING_CITY_HP;
    !falling && forecast.gathered()
}

/// Whether a siege's reading is low enough to stand it down, if no one more
/// unit would lift it: P(capture) is under [`HOPELESS_P`] where that counts.
fn looks_hopeless(city: &City, forecast: &AssaultForecast) -> bool {
    can_be_hopeless(city, forecast) && forecast.p() < HOPELESS_P
}

/// The extra unit that lifts P(capture) the most from `base_p`, if any lifts
/// it by [`SHORT_OF_GAIN`]; with `any`, the first found that does.
#[allow(clippy::too_many_arguments)]
fn probe_short_of_extras(
    g: &Game,
    pid: usize,
    center: Pos,
    members: &[u32],
    layout: &mut PoseLayout,
    seed: u64,
    base_p: f32,
    any: bool,
) -> ShortOf {
    let player_cities = g.player_city_ids(pid);
    let taker = best_kind(g, pid, &player_cities, melee_taker, |spec| spec.strength);
    let breaker = best_kind(g, pid, &player_cities, siege_gun, |spec| {
        spec.bombard_strength
    });
    let bodies = body_kind(g, members).or(taker);
    let wanted = [
        (ShortOf::Taker, taker),
        (ShortOf::Breaker, breaker),
        (ShortOf::Bodies, bodies),
    ];
    // The extras stand on free ground inside the board's edge, on the side
    // the force comes from.
    let anchor = if members.is_empty() {
        player_cities
            .iter()
            .map(|id| g.cities[id].pos)
            .min_by_key(|pos| (g.wdist(*pos, center), *pos))
            .unwrap_or(center)
    } else {
        let (sx, sy) = members.iter().fold((0i64, 0i64), |(x, y), uid| {
            let pos = g.units[uid].pos;
            (x + i64::from(pos.0), y + i64::from(pos.1))
        });
        let count = members.len() as i64;
        let mean = ((sx / count) as i32, (sy / count) as i32);
        g.wring(center, GROUND_RADIUS)
            .into_iter()
            .min_by_key(|pos| (g.wdist(*pos, mean), *pos))
            .unwrap_or(center)
    };
    let mut spots: Vec<Pos> = g
        .wring(center, GROUND_RADIUS - 1)
        .into_iter()
        .filter(|pos| {
            g.map
                .get(*pos)
                .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
                && g.city_at(*pos).is_none()
                && g.unit_ids_at(*pos).is_empty()
        })
        .collect();
    spots.sort_by_key_shared(|pos| (g.wdist(*pos, anchor), *pos));
    let mut board = g.clone();
    let mut extras = Vec::new();
    let mut spots = spots.into_iter();
    for (what, kind) in wanted {
        let Some(kind) = kind else {
            continue;
        };
        let Some(spot) = spots.next() else {
            break;
        };
        let uid = board.spawn_unit(kind.as_str(), pid, spot);
        extras.push((what, uid));
    }
    extend_posed_with_extras(layout, &board, &extras);
    let posed = &layout.posed;
    // A hypothetical arrives with the force: on the median member's round.
    let mut rounds: Vec<u8> = posed.enter[..posed.members].to_vec();
    rounds.sort_unstable();
    let with_the_force = rounds.get(rounds.len() / 2).copied().unwrap_or(0);
    let mut short_of = (ShortOf::Nothing, 0.0f32);
    let mut need_cap = min_short_of_captures(base_p, 0.0, ROLLOUTS);
    for &(what, i) in &posed.extras {
        if need_cap > ROLLOUTS {
            break;
        }
        let ask = |seen: &Tally, left: u32| {
            let taken = seen.captured[HORIZON - 1];
            (taken + left >= need_cap && !(any && taken >= need_cap)).then_some(HORIZON)
        };
        let tally = play_out_inner(
            posed,
            Some((i, with_the_force)),
            seed,
            ROLLOUTS,
            &[],
            Reads::Captures(&ask),
        );
        if any && tally.captured[HORIZON - 1] >= need_cap {
            return what;
        }
        if tally.runs == ROLLOUTS {
            let gain = tally.p() - base_p;
            if gain >= SHORT_OF_GAIN && gain > short_of.1 {
                short_of = (what, gain);
                need_cap = min_short_of_captures(base_p, short_of.1, ROLLOUTS);
            }
        }
    }
    short_of.0
}

impl AdvancedAi {
    /// Either gene reads the forecast.
    pub(super) fn assault_forecast_read(&self) -> bool {
        self.assault_forecast_is_read || self.siege_goes_on_the_forecast
    }

    /// P(capture of `city` within each of the next [`HORIZON`] turns by
    /// `force`, expected losses, and what one more unit would help most.
    /// `None` for a city of ours, one we are not at war with, or one gone.
    pub(crate) fn assault_forecast(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        force: &[u32],
    ) -> Option<AssaultForecast> {
        self.read(g, pid, city, force, &[], Asked::All, false)
    }

    /// [`Self::assault_forecast`] for a siege under way. The journal's line
    /// prints all of it. Where nobody writes one, the siege asks for no more
    /// than it acts on: whether P(capture within [`GO_HORIZON`]) comes to
    /// [`GO_P`] and to [`HOLD_P`], and [`Self::note_forecast_hopeless`]
    /// whether a gathered force stands under [`HOPELESS_P`] and, unless it is
    /// stood down already, whether one more unit would help. Those answers are
    /// those of the full reading. The chances behind them are not: they leave
    /// out the captures of the rollouts that could not change an answer, and
    /// `short_of` names a unit that helps, not the one that helps most.
    pub(super) fn siege_forecast(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        force: &[u32],
    ) -> Option<AssaultForecast> {
        if self.journal().wants(crate::reasoning::Level::Decision) {
            return self.assault_forecast(g, pid, cid, force);
        }
        self.read(g, pid, cid, force, &[], Asked::Siege, false)
    }

    /// [`Self::assault_forecast`] for the captures alone: without the limiting
    /// factor, the losses and the city's health.
    pub(crate) fn assault_capture_curve(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        force: &[u32],
    ) -> Option<AssaultForecast> {
        self.read(g, pid, city, force, &[], Asked::Captures, false)
    }

    /// The reading `assault_forecast` gives, read as if the war with the
    /// city's owner (a major or a city-state) began this turn when it has
    /// not: the owner's units in sight are hostiles, and its borders open.
    /// At war, exactly `assault_forecast`. `None` for a city of ours or one
    /// gone.
    #[allow(
        dead_code,
        reason = "an entry point for the Score lane's target board; no caller in this tree yet"
    )]
    pub(crate) fn assault_forecast_at_peace(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        force: &[u32],
    ) -> Option<AssaultForecast> {
        self.read(g, pid, city, force, &[], Asked::All, true)
    }

    /// [`Self::assault_forecast_at_peace`] with `recruits` added to `force`:
    /// "the force plus 4 Legions and a Battering Ram arriving in 8 turns".
    #[allow(
        dead_code,
        reason = "an entry point for the Score lane's target board; no caller in this tree yet"
    )]
    pub(crate) fn assault_forecast_recruiting(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        force: &[u32],
        recruits: &[Recruit],
    ) -> Option<AssaultForecast> {
        self.read(g, pid, city, force, recruits, Asked::All, true)
    }

    /// Every reading: `assume_war` reads a city we are at peace with as if
    /// the war began this turn.
    #[allow(clippy::too_many_arguments)]
    fn read(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        force: &[u32],
        recruits: &[Recruit],
        asked: Asked,
        assume_war: bool,
    ) -> Option<AssaultForecast> {
        let target = g.cities.get(&city)?;
        if target.owner == pid || (!assume_war && !g.is_at_war(pid, target.owner)) {
            return None;
        }
        let center = target.pos;
        let mut owned = war_board(g, pid, target.owner);
        let declared = owned.is_some();
        let hostiles = hostiles_of(owned.as_ref().unwrap_or(g), pid, center);
        let mut arrive = BTreeMap::new();
        let mut force: Vec<u32> = force.to_vec();
        if !recruits.is_empty() {
            let board = owned.get_or_insert_with(|| g.clone());
            force.extend(spawn_recruits(board, pid, center, recruits, &mut arrive));
        }
        let board = owned.as_ref().unwrap_or(g);
        let members = members_of(board, pid, center, &force);
        let support = support_rounds(board, pid, city, center, &force, recruits);
        // The at-war reading of a force with no support unit keeps the key
        // it always had.
        let variant = if !declared && recruits.is_empty() && support == [NEVER; 2] {
            0
        } else {
            fnv([
                u64::from(declared),
                u64::from(support[0]),
                u64::from(support[1]),
            ]
            .into_iter()
            .chain(recruits.iter().flat_map(|r| {
                [
                    u64::from(r.kind.id()),
                    u64::from(r.count),
                    u64::from(r.turns),
                ]
            }))
            .chain(
                arrive
                    .iter()
                    .map(|(uid, round)| (u64::from(*uid) << 8) | u64::from(*round)),
            ))
        };
        let signed = signature(board, pid, &members, &hostiles) ^ variant;
        let stood_down = self.forecast_stood_down_at(g, center);
        {
            let mut frame = self.assault_forecast_frame.borrow_mut();
            if frame.turn != g.turn {
                frame.turn = g.turn;
                frame.entries.clear();
                frame.corps.clear();
                frame.computed = 0;
            }
            // A reading of everything answers whatever is asked, and the
            // captures answer a siege that need not know what it is short of.
            let kept = |read: Asked| frame.entries.get(&(center, signed, read));
            let enough = |curve: &&AssaultForecast| stood_down || !looks_hopeless(target, curve);
            let known = (kept(Asked::All).or_else(|| kept(asked))).or_else(|| {
                let siege = asked == Asked::Siege;
                siege
                    .then(|| kept(Asked::Captures))
                    .flatten()
                    .filter(enough)
            });
            if let Some(hit) = known {
                return Some(hit.clone());
            }
        }
        let forecast = forecast_of(
            board, pid, city, &members, &hostiles, &arrive, support, asked, stood_down,
        )?;
        let mut frame = self.assault_forecast_frame.borrow_mut();
        frame.computed += 1;
        frame
            .entries
            .insert((center, signed, asked), forecast.clone());
        Some(forecast)
    }

    /// The smallest set of `pool` whose reading reaches `want_p` within
    /// `horizon` turns (1..=[`HORIZON`]), at war or as if the war began this
    /// turn; `None` when the whole pool falls short, or no city reads (one
    /// of ours, or gone). [`Self::assault_corps_best`] then gives the best
    /// the pool reached, from the same search. Greedy: each step takes the
    /// land soldier or support unit of the pool that raises the chance most
    /// (a quick reading of [`SEARCH_ROLLOUTS`]), the dearer then the nearer
    /// on a tie, up to [`MAX_MEMBERS`] soldiers; the first set whose full
    /// reading reaches `want_p` is the answer. One search a turn per city,
    /// pool, chance and horizon, cached like the readings.
    #[allow(
        dead_code,
        reason = "an entry point for the Score lane's target board; no caller in this tree yet"
    )]
    pub(crate) fn assault_corps_for(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        pool: &[u32],
        want_p: f32,
        horizon: usize,
    ) -> Option<AssaultCorps> {
        let search = self.corps_search(
            g,
            pid,
            city,
            pool,
            CorpsGoal {
                want_p,
                horizon,
                air_volleys: &[],
            },
        );
        search.corps.filter(|_| search.reached)
    }

    /// The corps [`Self::assault_corps_for`]'s search ended with: the corps
    /// that reaches `want_p`, or else the best reading the pool reached, for
    /// the caller to log. `None` only when no city reads.
    #[allow(
        dead_code,
        reason = "an entry point for the Score lane's target board; no caller in this tree yet"
    )]
    pub(crate) fn assault_corps_best(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        pool: &[u32],
        want_p: f32,
        horizon: usize,
    ) -> Option<AssaultCorps> {
        self.corps_search(
            g,
            pid,
            city,
            pool,
            CorpsGoal {
                want_p,
                horizon,
                air_volleys: &[],
            },
        )
        .corps
    }

    /// Read the same army while a prepared wing hits its city. Include all
    /// volley rounds in the search, with the live wall tier and defenders.
    #[allow(
        clippy::too_many_arguments,
        reason = "same corps query with a separate volley witness"
    )]
    pub(super) fn assault_corps_with_air(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        pool: &[u32],
        want_p: f32,
        horizon: usize,
        air_volleys: &[AirVolley],
    ) -> Option<AssaultCorps> {
        self.corps_search(
            g,
            pid,
            city,
            pool,
            CorpsGoal {
                want_p,
                horizon,
                air_volleys,
            },
        )
        .corps
    }

    fn corps_search(
        &self,
        g: &Game,
        pid: usize,
        city: u32,
        pool: &[u32],
        goal: CorpsGoal<'_>,
    ) -> CorpsSearch {
        let want_p = goal.want_p;
        let horizon = goal.horizon.clamp(1, HORIZON);
        let Some(target) = g.cities.get(&city).filter(|city| city.owner != pid) else {
            return CorpsSearch {
                reached: false,
                corps: None,
            };
        };
        let center = target.pos;
        let owned = war_board(g, pid, target.owner);
        let board = owned.as_ref().unwrap_or(g);
        let hostiles = hostiles_of(board, pid, center);
        let fighters = members_of(board, pid, center, pool);
        let supports: Vec<u32> = SUPPORT_KINDS
            .iter()
            .filter_map(|kind| {
                let name = Name::new(kind);
                pool.iter()
                    .copied()
                    .filter(|uid| {
                        board.units.get(uid).is_some_and(|unit| {
                            unit.owner == pid
                                && unit.kind == name
                                && board.wdist(unit.pos, center) <= ROUTE_REACH
                        })
                    })
                    .min_by_key(|uid| (board.wdist(board.units[uid].pos, center), *uid))
            })
            .collect();
        let key = (
            center,
            signature(board, pid, &fighters, &hostiles)
                ^ fnv(supports
                    .iter()
                    .map(|uid| u64::from(*uid))
                    .chain([u64::from(want_p.to_bits()), horizon as u64]))
                ^ if goal.air_volleys.is_empty() {
                    0
                } else {
                    fnv([u64::MAX, target.hp as u64, target.wall_hp as u64]
                        .into_iter()
                        .chain(goal.air_volleys.iter().map(|v| {
                            (u64::from(v.walls as u16) << 16) | u64::from(v.health as u16)
                        })))
                },
        );
        {
            let mut frame = self.assault_forecast_frame.borrow_mut();
            if frame.turn != g.turn {
                frame.turn = g.turn;
                frame.entries.clear();
                frame.corps.clear();
                frame.computed = 0;
            }
            if let Some(hit) = frame.corps.get(&key) {
                return hit.clone();
            }
        }
        let seed = seed_for(center, g.turn);
        let mut chosen: Vec<u32> = Vec::new();
        let mut left: Vec<Candidate> = (fighters.iter().chain(&supports))
            .map(|uid| {
                let unit = &board.units[uid];
                Candidate {
                    uid: *uid,
                    cost: board.rules.units[unit.kind].cost,
                    near: -board.wdist(unit.pos, center),
                    hope: 0.0,
                }
            })
            .collect();
        let mut best: Option<AssaultCorps> = None;
        // A full reading is of use from here: it reaches the chance asked for,
        // or is better than the best before it.
        let mut useful = 0;
        let mut found = None;
        let mut cache = if left.is_empty() {
            None
        } else {
            CorpsPoseCache::new(board, pid, city, &supports, &hostiles)
        };
        let mut soldiers_buf: Vec<u32> = Vec::with_capacity(MAX_MEMBERS);
        let mut set_buf: Vec<u32> = Vec::with_capacity(MAX_MEMBERS + supports.len());
        while !left.is_empty()
            && chosen.iter().filter(|uid| fighters.contains(uid)).count() < MAX_MEMBERS
        {
            // The best is the same in any order. The sooner a good one is read,
            // the sooner a worse one is dropped, so those that did best beside
            // the last corps come first.
            left.sort_by_shared(|a, b| {
                (b.hope.total_cmp(&a.hope))
                    .then_with(|| b.tie().partial_cmp(&a.tie()).unwrap_or(Ordering::Equal))
            });
            // Its chance, the captures behind it, and which it is.
            let mut pick: Option<(f32, Tally, usize)> = None;
            for k in 0..left.len() {
                let uid = left[k].uid;
                set_buf.clear();
                set_buf.extend_from_slice(&chosen);
                set_buf.push(uid);
                soldiers_buf.clear();
                soldiers_buf.extend(
                    set_buf
                        .iter()
                        .copied()
                        .filter(|candidate| fighters.contains(candidate)),
                );
                let wins_a_tie = |best: usize| left[k].tie() > left[best].tie();
                let min_cap = pick.as_ref().map_or(0, |(_, tally, best)| {
                    tally.captured[horizon - 1] + u32::from(!wins_a_tie(*best))
                });
                let mut tally = Tally::default();
                let p = if soldiers_buf.is_empty() {
                    0.0
                } else if min_cap > SEARCH_ROLLOUTS {
                    -1.0
                } else if let Some(cache) = cache.as_mut() {
                    if let Some(mut posed) = cache.pose_subset(&soldiers_buf) {
                        posed.support = cache.support_rounds_for(&set_buf);
                        tally = play_out_inner(
                            &posed,
                            None,
                            seed,
                            SEARCH_ROLLOUTS,
                            goal.air_volleys,
                            Reads::Captures(&captures(horizon, min_cap)),
                        );
                        if tally.runs == SEARCH_ROLLOUTS {
                            tally.forecast(&posed).within(horizon)
                        } else {
                            // Aborted early because this candidate could not
                            // beat `pick` even if every remaining run captured.
                            -1.0
                        }
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                left[k].hope = tally.captured[horizon - 1] as f32 / tally.runs.max(1) as f32;
                let better = pick.as_ref().is_none_or(|(held, _, best)| {
                    p > *held || (p == *held && left[k].tie() > left[*best].tie())
                });
                if better {
                    pick = Some((p, tally, k));
                }
            }
            let Some((quick, picked, k)) = pick else {
                break;
            };
            chosen.push(left.remove(k).uid);
            let last = left.is_empty()
                || chosen.iter().filter(|uid| fighters.contains(uid)).count() >= MAX_MEMBERS;
            if quick + SEARCH_MARGIN < want_p && !last {
                continue;
            }
            soldiers_buf.clear();
            soldiers_buf.extend(
                chosen
                    .iter()
                    .copied()
                    .filter(|candidate| fighters.contains(candidate)),
            );
            let Some(cache) = cache.as_mut() else {
                break;
            };
            let Some(mut posed) = cache.pose_subset(&soldiers_buf) else {
                break;
            };
            posed.support = cache.support_rounds_for(&chosen);
            // The search played the first of these.
            let full = play_on(
                &posed,
                None,
                seed,
                picked,
                ROLLOUTS,
                goal.air_volleys,
                Reads::Captures(&captures(horizon, useful)),
            );
            if full.runs < ROLLOUTS {
                continue;
            }
            let corps = AssaultCorps {
                members: chosen.clone(),
                forecast: full.forecast(&posed),
            };
            if corps.forecast.within(horizon) >= want_p {
                found = Some(corps);
                break;
            }
            if best
                .as_ref()
                .is_none_or(|b| corps.forecast.within(horizon) > b.forecast.within(horizon))
            {
                useful = (full.captured[horizon - 1] + 1).min(captures_for(want_p));
                best = Some(corps);
            }
        }
        let answer = CorpsSearch {
            reached: found.is_some(),
            corps: found.or(best),
        };
        let mut frame = self.assault_forecast_frame.borrow_mut();
        frame.computed += 1;
        frame.corps.insert(key, answer.clone());
        answer
    }

    /// Forecasts computed this turn, not served from the cache.
    #[cfg(test)]
    pub(crate) fn assault_forecasts_computed(&self, g: &Game) -> u32 {
        let frame = self.assault_forecast_frame.borrow();
        if frame.turn == g.turn {
            frame.computed
        } else {
            0
        }
    }

    /// The reading's journal line for one assessed siege.
    pub(super) fn journal_assault_forecast(&self, g: &Game, cid: u32, forecast: &AssaultForecast) {
        let Some(city) = g.cities.get(&cid) else {
            return;
        };
        let curve: Vec<String> = forecast
            .by_turn
            .iter()
            .map(|p| format!("{:.0}", p * 100.0))
            .collect();
        let computed = self.assault_forecast_frame.borrow().computed;
        think!(self.journal(), Military, Decision,
            "Assault forecast for {}: {:.0}% by turn +{}, {:.1} units lost, short of: {}",
            city.name, forecast.p() * 100.0, forecast.turn_by(), forecast.units_lost,
            forecast.short_of.map_or("unread", ShortOf::as_str);
            "P% by turn +1..+{HORIZON}: {}; {} members on the board, {} walking in ({} within {GATHERED_TURNS} turns), \
             {} hostiles; walls {}/{}, city {}/200; {} rollouts, {computed} forecast(s) computed this turn{}",
            curve.join("/"), forecast.present, forecast.arriving, forecast.gathered,
            forecast.hostiles, city.wall_hp, g.city_max_wall_hp(city), city.hp, forecast.rollouts,
            forecast.mean_turn.map_or_else(String::new, |turn| format!(", captures at turn {turn:.1} on average"));
            city.pos);
    }

    /// `siege-goes-on-the-forecast`: whether the city at `pos` stands down
    /// on a hopeless forecast. False with the gene off.
    pub(super) fn forecast_stood_down_at(&self, g: &Game, pos: Pos) -> bool {
        self.siege_goes_on_the_forecast
            && self
                .siege_forecast_hopeless
                .get(&pos)
                .is_some_and(|run| g.turn < run.down_until)
    }

    /// `siege-goes-on-the-forecast`: one assessment's reading of the
    /// hopeless streak. True on the assessment that stands the siege down.
    /// A reading is hopeless when the force has gathered, P(capture within
    /// [`HORIZON`]) is under [`HOPELESS_P`], and no one more taker, breaker
    /// or body would lift it by [`SHORT_OF_GAIN`]: a siege short of one
    /// unit is waiting for it, not hopeless. Anything else, or a falling
    /// city, resets the streak.
    ///
    /// The last clause is the evidence's: as first specified (any gathered
    /// reading under [`HOPELESS_P`]), the stand-down cost cities on both
    /// posed sets (`docs/ASSAULT_FORECAST.md`: 132 to 119 with one enemy
    /// city, every lost one taken after the twelfth turn; 132 to 123 with
    /// two), and with the clause it read 134 against 132.
    pub(super) fn note_forecast_hopeless(
        &mut self,
        g: &Game,
        cid: u32,
        forecast: &AssaultForecast,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let (pos, name) = (city.pos, city.name.clone());
        let low = looks_hopeless(city, forecast);
        let turn = g.turn;
        self.siege_forecast_hopeless
            .retain(|_, run| run.last + HOPELESS_STAND_DOWN_TURNS >= turn || turn < run.down_until);
        let hopeless =
            low && (!hopeless_needs_nothing_short() || forecast.short_of == Some(ShortOf::Nothing));
        let run = self.siege_forecast_hopeless.entry(pos).or_default();
        if turn < run.down_until {
            return false;
        }
        if !hopeless {
            run.streak = 0;
            run.last = turn;
            return false;
        }
        if run.last != turn {
            run.streak += 1;
            run.last = turn;
        }
        if run.streak < hopeless_streak() {
            return false;
        }
        run.down_until = turn + HOPELESS_STAND_DOWN_TURNS;
        run.streak = 0;
        think!(self.journal(), Military, Decision,
            "Siege of {} stands down: the forecast reads it hopeless", name;
            "siege-goes-on-the-forecast: {} gathered assessments in a row under {:.0}% within {HORIZON} turns \
             that no one more taker, breaker or body lifts (now {:.0}%, {} members); down for {HOPELESS_STAND_DOWN_TURNS} turns",
            hopeless_streak(), HOPELESS_P * 100.0, forecast.p() * 100.0, forecast.members();
            pos);
        true
    }

    /// `siege-goes-on-the-forecast`: a Siege row's rank weight, captures per
    /// turn, read with the board's pool: its land soldiers nearest the city.
    /// `None` where no forecast reads (a city we are not at war with).
    pub(super) fn forecast_siege_rate(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        pool: &[u32],
    ) -> Option<f64> {
        self.assault_capture_curve(g, pid, cid, pool)
            .map(|forecast| forecast.rate())
    }
}

#[cfg(test)]
mod calibration;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod world_tests;

#[cfg(test)]
mod corps_cache_parity_tests {
    use super::*;

    /// The siege planner builds its board twice: for the initial forecast
    /// and the cached search over subsets of the force.
    #[test]
    fn league_rollouts_follow_the_forecast_and_the_attack_on_fortified_units() {
        use crate::game::{Action, GameOptions};
        use crate::setup::BaseRuleset;
        for (rules, fort_steps, defence) in [
            (BaseRuleset::Civ6, 2, 6.0),
            (BaseRuleset::Bbg, 1, 4.0),
            (BaseRuleset::CplPractice, 1, 4.0),
        ] {
            let mut game = Game::new_with(GameOptions {
                base_ruleset: rules,
                barbarians: false,
                ..GameOptions::new(2, 36, 22, 4_175, 300, 0)
            });
            for id in game.units.keys().copied().collect::<Vec<_>>() {
                game.remove_unit(id);
            }
            for tile in game.map.tiles.values_mut() {
                *tile = crate::world::Tile::new(tile.pos);
                tile.terrain = crate::name!("grassland");
            }
            game.map.clear_rivers();
            game.found_city_for(0, (2, 8), None);
            let city = game.found_city_for(1, (18, 8), None);
            game.record_contact(0, 1);
            game.at_war.insert((0, 1));
            game.current = 0;
            for (kind, ranged) in [
                ("warrior", false),
                ("archer", true),
                ("crouching_tiger", true),
            ] {
                let mut g = game.clone();
                let target = (16, 8);
                let unit = g.spawn_test_unit(kind, 0, (15, 8));
                let guard = g.spawn_test_unit("warrior", 1, target);
                let base = g.combat_forecast(0, unit, target, ranged).unwrap();
                g.units.get_mut(&guard).unwrap().fortify_turns = 2;
                let preview = g.combat_forecast(0, unit, target, ranged).unwrap();
                assert_eq!(preview.defender_strength - base.defender_strength, defence);

                let mut cache = CorpsPoseCache::new(&g, 0, city, &[], &[guard]).unwrap();
                let cached = cache.pose_subset(&[unit]).unwrap();
                let fresh = pose(&g, 0, city, &[unit], &[guard], &[], &BTreeMap::new()).unwrap();
                let action = if ranged {
                    Action::Ranged { unit, target }
                } else {
                    Action::Attack { unit, target }
                };
                g.apply(0, &action).unwrap();
                for posed in [cached, fresh] {
                    let mut sim = Sim::new(&posed.board, &posed.state, Weights::default(), None);
                    let expected = (
                        preview.attacker_strength as f32,
                        preview.defender_strength as f32,
                    );
                    assert_eq!(sim.s.units[1].fort, fort_steps);
                    if ranged {
                        assert_eq!(sim.ranged_strengths(0, 1), expected);
                        sim.strike_ranged(0, 1);
                    } else {
                        assert_eq!(sim.melee_strengths(0, 1), expected);
                        sim.strike_melee(0, 1);
                    }
                    if rules.uses_bbg() {
                        assert_eq!(i32::from(sim.s.units[0].hp), g.units[&unit].hp);
                        assert_eq!(i32::from(sim.s.units[1].hp), g.units[&guard].hp);
                    }
                }
            }
        }
    }

    #[test]
    fn corps_pose_cache_and_horizon_playout_match_uncached_bit_for_bit() {
        let mut g = Game::new_full(2, 36, 22, 4_175, 300, 0, false);
        let ids: Vec<_> = g.units.keys().copied().collect();
        for id in ids {
            g.remove_unit(id);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        g.found_city_for(0, (2, 8), None);
        let target = g.found_city_for(1, (18, 8), None);
        if let Some(city) = g.cities.get_mut(&target) {
            city.buildings.push(crate::name!("walls"));
            city.wall_hp = 100;
        }
        for pid in 0..2 {
            g.players[pid].met.insert(1 - pid);
        }
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.current = 0;
        g.turn = 80;

        // Mix on-board and off-board fighters of shared and distinct kinds,
        // support units, and both on-board and off-board hostiles.
        let s1 = g.spawn_test_unit("swordsman", 0, (16, 8));
        let s2 = g.spawn_test_unit("swordsman", 0, (11, 8));
        let s3 = g.spawn_test_unit("swordsman", 0, (8, 8));
        let a1 = g.spawn_test_unit("catapult", 0, (15, 9));
        let a2 = g.spawn_test_unit("archer", 0, (10, 9));
        let ram = g.spawn_test_unit("battering_ram", 0, (12, 8));
        let _h1 = g.spawn_test_unit("archer", 1, (19, 8));
        let _h2 = g.spawn_test_unit("warrior", 1, (24, 8));

        let center = g.cities[&target].pos;
        let hostiles = hostiles_of(&g, 0, center);
        let supports = vec![ram];
        let mut cache =
            CorpsPoseCache::new(&g, 0, target, &supports, &hostiles).expect("cache builds");
        let empty = BTreeMap::new();
        let seed = seed_for(center, g.turn);
        let volleys = [
            AirVolley {
                walls: 25,
                health: 10,
            },
            AirVolley {
                walls: 25,
                health: 20,
            },
        ];

        let subsets: Vec<(Vec<u32>, Vec<u32>)> = vec![
            (vec![], vec![ram]),
            (vec![s2], vec![s2]),
            (vec![s2, s3], vec![s2, s3, ram]),
            (vec![s3, s2, a2], vec![s3, s2, a2]),
            (vec![s1, s2, s3, a1, a2], vec![s1, s2, s3, a1, a2, ram]),
            (vec![a2, s1], vec![a2, s1, ram]),
        ];

        for (soldiers, full_set) in subsets {
            let mut expected =
                pose(&g, 0, target, &soldiers, &hostiles, &[], &empty).expect("uncached pose");
            expected.support = support_rounds(&g, 0, target, center, &full_set, &[]);

            let mut actual = cache.pose_subset(&soldiers).expect("cached pose");
            actual.support = cache.support_rounds_for(&full_set);

            assert_eq!(actual.support, expected.support);
            assert_eq!(actual.city, expected.city);
            assert_eq!(actual.enter, expected.enter);
            assert_eq!(actual.entry_hp, expected.entry_hp);
            assert_eq!(actual.entry_tile, expected.entry_tile);
            assert_eq!(actual.standable, expected.standable);
            assert_eq!(actual.members, expected.members);
            assert_eq!(actual.present, expected.present);
            assert_eq!(actual.arriving, expected.arriving);
            assert_eq!(actual.gathered, expected.gathered);
            assert_eq!(actual.hostiles, expected.hostiles);
            assert_eq!(actual.board.tiles, expected.board.tiles);
            assert_eq!(actual.board.nbrs, expected.board.nbrs);
            assert_eq!(actual.board.river, expected.board.river);
            assert_eq!(actual.board.defense, expected.board.defense);
            assert_eq!(actual.board.land, expected.board.land);
            assert_eq!(actual.board.dist, expected.board.dist);
            assert_eq!(actual.board.edge, expected.board.edge);
            assert_eq!(actual.board.city_at, expected.board.city_at);
            assert_eq!(actual.board.heal, expected.board.heal);
            assert_eq!(actual.board.supplied, expected.board.supplied);
            assert_eq!(actual.board.flank, expected.board.flank);
            assert_eq!(actual.board.melee_att, expected.board.melee_att);
            assert_eq!(actual.board.melee_def, expected.board.melee_def);
            assert_eq!(actual.board.ranged_att, expected.board.ranged_att);
            assert_eq!(actual.board.ranged_def, expected.board.ranged_def);
            assert_eq!(actual.board.city_melee, expected.board.city_melee);
            assert_eq!(actual.board.city_ranged, expected.board.city_ranged);

            for air in [&[][..], &volleys[..]] {
                let full_expected = play_out(&expected, None, seed, SEARCH_ROLLOUTS, air);
                let full_actual = play_out(&actual, None, seed, SEARCH_ROLLOUTS, air);
                assert_eq!(
                    full_actual.forecast(&actual),
                    full_expected.forecast(&expected)
                );
                for horizon in [1, 4, 7, 10, HORIZON] {
                    let ask = captures(horizon, 0);
                    let reads = Reads::Captures(&ask);
                    let quick = play_out_inner(&actual, None, seed, SEARCH_ROLLOUTS, air, reads);
                    assert_eq!(
                        quick.forecast(&actual).within(horizon).to_bits(),
                        full_expected.forecast(&expected).within(horizon).to_bits(),
                        "horizon {horizon} mismatch for soldiers={soldiers:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn extend_posed_and_short_of_fast_path_match_fresh_pose_bit_for_bit() {
        let mut g = Game::new_full(2, 34, 18, 88_221, 300, 0, false);
        let ids: Vec<_> = g.units.keys().copied().collect();
        for id in ids {
            g.remove_unit(id);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        g.found_city_for(0, (5, 8), None);
        let target = g.found_city_for(1, (18, 8), None);
        for pid in 0..2 {
            g.players[pid].met.insert(1 - pid);
        }
        g.record_contact(0, 1);
        g.at_war.insert((0, 1));
        g.current = 0;
        g.turn = 80;
        g.players[0].techs.insert(crate::name!("iron_working"));
        g.players[0].techs.insert(crate::name!("engineering"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 40.0);

        let s1 = g.spawn_test_unit("swordsman", 0, (16, 8));
        let a1 = g.spawn_test_unit("archer", 0, (15, 9));
        let _h1 = g.spawn_test_unit("archer", 1, (19, 8));
        let center = g.cities[&target].pos;
        let hostiles = hostiles_of(&g, 0, center);
        let empty = BTreeMap::new();

        for members in [vec![], vec![a1], vec![s1, a1]] {
            let mut board = g.clone();
            let e1 = board.spawn_unit("swordsman", 0, (14, 8));
            let e2 = board.spawn_unit("catapult", 0, (14, 9));
            let extras = vec![(ShortOf::Taker, e1), (ShortOf::Breaker, e2)];
            let fresh =
                pose(&board, 0, target, &members, &hostiles, &extras, &empty).expect("fresh pose");
            let mut layout =
                pose_layout(&g, 0, target, &members, &hostiles, &[], &empty).expect("base layout");
            extend_posed_with_extras(&mut layout, &board, &extras);
            let extended = &layout.posed;
            assert_eq!(extended.extras, fresh.extras);
            assert_eq!(extended.enter, fresh.enter);
            assert_eq!(extended.entry_hp, fresh.entry_hp);
            assert_eq!(extended.entry_tile, fresh.entry_tile);
            assert_eq!(extended.standable, fresh.standable);
            assert_eq!(extended.board.n, fresh.board.n);
            assert_eq!(extended.board.edge, fresh.board.edge);
            assert_eq!(extended.board.heal, fresh.board.heal);
            assert_eq!(extended.board.supplied, fresh.board.supplied);
            assert_eq!(extended.board.melee_att, fresh.board.melee_att);
            assert_eq!(extended.board.melee_def, fresh.board.melee_def);
            assert_eq!(extended.board.ranged_att, fresh.board.ranged_att);
            assert_eq!(extended.board.ranged_def, fresh.board.ranged_def);
            assert_eq!(extended.board.city_melee, fresh.board.city_melee);
            assert_eq!(extended.board.city_ranged, fresh.board.city_ranged);
        }
    }
}
