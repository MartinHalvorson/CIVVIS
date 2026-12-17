//! The local battle as plain data, and the rules that play it forward.
//!
//! Nothing here knows about `Game`. A snapshot (`extract.rs`) reads every
//! number from the engine's own arithmetic once; from then on a turn costs
//! microseconds instead of a board clone, which is what lets the search look
//! several turns out and still play fast. `extract_tests.rs` holds the model
//! to the engine on real positions so the two cannot drift.

use super::dice::{effective_strength, mean_damage};
use super::host_enemy::{self, HostClass, Owner, Situation, StrikeFeatures, TargetFeatures};
use crate::shared_sort::SharedSort;

pub const NO_TILE: u16 = u16::MAX;
pub const NO_UNIT: u16 = u16::MAX;
pub const NO_CITY: u8 = u8::MAX;
/// Fixed-point movement: one movement point. Twelfths are exact for the
/// engine's 1, 1/2, 1/3 and 1/4 route costs.
pub const MP: u16 = 12;
pub const IMPASSABLE: u16 = u16::MAX;

pub const F_ZOC: u8 = 1;
pub const F_IGNORES_ZOC: u8 = 2;
pub const F_MELEE: u8 = 4;
pub const F_RANGED: u8 = 8;
pub const F_SIEGE: u8 = 16;
pub const F_MOVE_AND_FIRE: u8 = 32;
pub const F_CAPTURES: u8 = 64;
/// A melee or anti-cavalry unit: the class a Battering Ram or Siege Tower
/// beside a city works for (`Game::siege_support_effects`). Only
/// `assault_forecast` sets it.
pub const F_WALL_SUPPORTED: u8 = 128;
/// `State::city_support` bits: our Battering Ram, our Siege Tower beside
/// the city.
pub const SUPPORT_RAM: u8 = 1;
pub const SUPPORT_TOWER: u8 = 2;

pub const OURS: u8 = 0;
pub const THEIRS: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub tile: u16,
    pub hp: i16,
    pub mp: u16,
    pub max_mp: u16,
    pub value: f32,
    pub side: u8,
    pub attacks: u8,
    pub max_attacks: u8,
    pub fort: u8,
    pub flags: u8,
    pub range: u8,
    pub class: u8,
    pub acted: bool,
}

impl Unit {
    #[inline]
    pub fn alive(&self) -> bool {
        self.hp > 0
    }
    #[inline]
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
    #[inline]
    pub fn shoots(&self) -> bool {
        self.flags & (F_RANGED | F_SIEGE) != 0
    }
    #[inline]
    pub fn fires_after_moving(&self) -> bool {
        !self.has(F_SIEGE) || self.has(F_MOVE_AND_FIRE)
    }
}

#[derive(Clone, Debug)]
pub struct CitySpec {
    pub tile: u16,
    /// Melee and ranged defence before the city's own wound penalty.
    pub strength: f32,
    pub wall_max: i16,
    /// The city's own strike, zero when it has none.
    pub strike: f32,
    pub value: f32,
    pub zoc: bool,
}

/// Everything about a battle that does not change while it is fought.
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub tiles: usize,
    pub nbrs: Vec<[u16; 6]>,
    /// Bit `d`: the edge to `nbrs[tile][d]` crosses a river.
    pub river: Vec<u8>,
    pub defense: Vec<f32>,
    pub land: Vec<bool>,
    /// `tiles`×`tiles` hex distance.
    pub dist: Vec<u8>,
    /// `classes`×`tiles`×6 movement cost to enter each neighbour.
    pub edge: Vec<u16>,
    pub city_at: Vec<u8>,
    pub cities: Vec<CitySpec>,
    /// Heal per turn by tile and side.
    pub heal: Vec<[u8; 2]>,
    pub flank: [f32; 2],
    pub support: [f32; 2],
    pub n: usize,
    /// `n`×`n`, attacker then defender: strength before position and wounds.
    pub melee_att: Vec<f32>,
    pub melee_def: Vec<f32>,
    pub ranged_att: Vec<f32>,
    pub ranged_def: Vec<f32>,
    /// `n`×cities: a unit's strength against each city.
    pub city_melee: Vec<f32>,
    pub city_ranged: Vec<f32>,
    /// Exact first-turn reach of each unit from the engine: `(tile, moves
    /// kept)`. Empty for a unit the snapshot left to the model's flood.
    pub reach0: Vec<Vec<(u16, u16)>>,
    /// Sorted `(from, to)` pairs with line of sight, for this turn's shots.
    pub los0: Vec<(u16, u16)>,
    /// Whether `los0` is populated; a test board with none skips the check.
    pub has_los: bool,
    /// Our side walks on a city it is to take when no enemy soldier is left
    /// on the board. Off for the solver, whose fights always start with one;
    /// `assault_forecast` sets it, since a siege of an empty city is the
    /// march. Off, `act` returns as it always did.
    pub march_on_objective: bool,
    /// Our melee strike a walled city only once its walls are at or under
    /// this share of their pool, as the siege train's taker waits for the
    /// breach (`siege_train::MELEE_WALL_FRACTION`). Zero, as every solver
    /// board has it, lets them swing at any wall.
    pub melee_breach_share: f32,
    /// Each unit's class and owner as `host_enemy` reads them. Empty on a
    /// board that does not carry them: the class is then read from the
    /// flags, and the owner is a major.
    pub host: Vec<(HostClass, Owner)>,
}

impl Board {
    #[inline]
    pub fn d(&self, a: u16, b: u16) -> u8 {
        self.dist[a as usize * self.tiles + b as usize]
    }
    #[cfg(test)]
    #[inline]
    pub fn edge_cost(&self, class: u8, tile: u16, dir: usize) -> u16 {
        self.edge[(class as usize * self.tiles + tile as usize) * 6 + dir]
    }
    #[inline]
    pub fn crosses_river(&self, from: u16, to: u16) -> bool {
        self.nbrs[from as usize]
            .iter()
            .position(|n| *n == to)
            .is_some_and(|d| self.river[from as usize] & (1 << d) != 0)
    }
    #[inline]
    pub fn shot_visible(&self, from: u16, to: u16) -> bool {
        !self.has_los || self.los0.binary_search(&(from, to)).is_ok()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aim {
    None,
    Unit(u16),
    City(u8),
}

/// One unit's whole turn: where it ends, and what it strikes from there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    pub tile: u16,
    pub aim: Aim,
}

/// How our side plays the turns after the one being decided.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Posture {
    /// Strike what can be reached and press the objective.
    Press,
    /// Strike what comes into reach; give no ground and take none.
    Hold,
    /// Break contact; shoot only what can be shot for free.
    Withdraw,
}

/// What this battle is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Objective {
    /// Destroy what is here at the best exchange.
    Field,
    /// Take this city.
    Capture(u8),
    /// Keep this city.
    Hold(u8),
}

#[derive(Clone, Debug)]
pub struct State {
    pub units: Vec<Unit>,
    /// Tile → unit standing there, or `NO_UNIT`.
    pub occ: Vec<u16>,
    pub city_hp: Vec<i16>,
    pub city_wall: Vec<i16>,
    pub city_side: Vec<u8>,
    /// Per city, the `SUPPORT_*` bits of our support units beside it. Zero
    /// on every solver board.
    pub city_support: Vec<u8>,
}

impl State {
    pub fn new(board: &Board, units: Vec<Unit>, cities: Vec<(i16, i16, u8)>) -> Self {
        let mut occ = vec![NO_UNIT; board.tiles];
        for (i, unit) in units.iter().enumerate() {
            if unit.alive() {
                occ[unit.tile as usize] = i as u16;
            }
        }
        Self {
            units,
            occ,
            city_hp: cities.iter().map(|c| c.0).collect(),
            city_wall: cities.iter().map(|c| c.1).collect(),
            city_side: cities.iter().map(|c| c.2).collect(),
            city_support: vec![0; cities.len()],
        }
    }

    fn copy_from(&mut self, other: &State) {
        if self.units.len() == other.units.len() {
            self.units.copy_from_slice(&other.units);
        } else {
            self.units.clear();
            self.units.extend_from_slice(&other.units);
        }
        if self.occ.len() == other.occ.len() {
            self.occ.copy_from_slice(&other.occ);
        } else {
            self.occ.clear();
            self.occ.extend_from_slice(&other.occ);
        }
        if self.city_hp.len() == other.city_hp.len() {
            self.city_hp.copy_from_slice(&other.city_hp);
            self.city_wall.copy_from_slice(&other.city_wall);
            self.city_side.copy_from_slice(&other.city_side);
            self.city_support.copy_from_slice(&other.city_support);
        } else {
            self.city_hp.clear();
            self.city_hp.extend_from_slice(&other.city_hp);
            self.city_wall.clear();
            self.city_wall.extend_from_slice(&other.city_wall);
            self.city_side.clear();
            self.city_side.extend_from_slice(&other.city_side);
            self.city_support.clear();
            self.city_support.extend_from_slice(&other.city_support);
        }
    }
}

#[inline]
fn mix(a: u64) -> u64 {
    let mut z = a.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Weights the rollouts score the end of the battle with, in hammers.
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    /// What a lost hammer of ours costs against an enemy hammer destroyed.
    pub loss: f32,
    /// A share of a unit's value that its hit points do not touch: a wounded
    /// unit that lives is worth more than its hit points say.
    pub alive_floor: f32,
    /// Extra hammers for reaching the objective, on top of the city's value.
    pub objective_bonus: f32,
    /// Per-turn discount on the objective bonus: sooner is worth more.
    pub haste: f32,
    /// Enemy retreat threshold in rollouts.
    pub enemy_retreat_hp: i16,
    /// Our retreat threshold in rollouts.
    pub our_retreat_hp: i16,
    /// Weight on the enemy value destroyed on the turn being decided. Damage
    /// dealt now is worth more than the same damage dealt later: it is banked
    /// against anything the rollout cannot see arriving. Breaks the tie
    /// between shooting now and stepping back to shoot next turn.
    pub tempo: f32,
    /// What taking an objective city's health and walls down is worth, as
    /// shares of `objective_bonus`. A short horizon cannot see a capture
    /// that is five turns of bombardment away, so progress toward it has to
    /// be scored or the search walks past the city to kill units.
    pub siege_hp: f32,
    pub siege_wall: f32,
    /// Chance a modelled enemy acts on a given round rather than standing.
    /// Below one because the real AI does not press every chance it has:
    /// over 115 live Deity games it struck well under half the units it
    /// could reach.
    pub enemy_aggression: f32,
    /// Gene `solver-plays-the-host`: the enemy strikes, picks its target and
    /// closes by the tables fitted to the live host (`host_enemy`), not by
    /// the greedy pick and `enemy_aggression`.
    pub host_enemy: bool,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            loss: 1.25,
            alive_floor: 0.6,
            objective_bonus: 150.0,
            haste: 0.92,
            enemy_retreat_hp: 25,
            our_retreat_hp: 30,
            siege_hp: 0.8,
            siege_wall: 0.4,
            enemy_aggression: 0.5,
            tempo: 0.4,
            host_enemy: false,
        }
    }
}

/// The rollout engine: one state plus the scratch space to play it.
const TF_ZOC: u8 = 1;
const TF_ENEMY_OCC: u8 = 2;
const TF_FRIEND_OCC: u8 = 4;

#[derive(Clone, Copy)]
struct HostTarget {
    unit: u16,
    stand: u16,
    hp: i16,
    att: f32,
    def: f32,
    shooter: bool,
    distance: u8,
    still: bool,
}

#[derive(Clone, Copy, Default)]
struct SeenLeft {
    stamp: u32,
    left: u16,
    expanded_left: u16,
}

pub struct Sim<'b> {
    b: &'b Board,
    pub s: State,
    w: Weights,
    seed: u64,
    round: u32,
    objective: Objective,
    /// Round at which the objective was reached.
    pub reached: Option<u32>,
    enemy_worth_at_start: f32,
    enemy_worth_after_plan: f32,
    stamp: u32,
    seen_left: Vec<SeenLeft>,
    queue: Vec<u16>,
    reach: Vec<(u16, u16)>,
    order: Vec<u16>,
    plan_order: Vec<(usize, Line)>,
    melee_priority: Vec<f32>,
    /// The board's costs are immutable across resets. A hand-built
    /// board can have free edges, even though extracted boards do not.
    cheapest_edge: u16,
    /// Draws made by each unit so far: its own stream of dice.
    draws: Vec<u32>,
    /// Scratch for `act_as_host`: each unit of ours in reach, the stand it
    /// is struck from, and the raw strengths needed if `host_pick` runs.
    host_targets: Vec<HostTarget>,
    /// Scratch for `host_utility` softmax utilities.
    host_utility: Vec<f32>,
    /// Per-tile occupancy + zone-of-control flags for `zoc_side` (`u8::MAX` when stale).
    tile_flags: Vec<u8>,
    zoc_side: u8,
    /// True when `b.nbrs` is undirected (every real hex board), allowing O(enemies)
    /// ZOC cache fills instead of per-tile 6-neighbor scans during `flood`.
    symmetric_nbrs: bool,
    /// Scratch list of alive enemy tiles for retreat scoring in `act`.
    enemy_tiles: Vec<u16>,
    /// Scratch buffer for non-shooters during `side_turn` single-pass ordering.
    order_melee: Vec<u16>,
    /// Alive opposing unit indices populated at the start of `side_turn` (or
    /// fallback `act`), in ascending unit index order.
    active_enemies: Vec<u16>,
}

impl<'b> Sim<'b> {
    pub fn new(b: &'b Board, s: &State, w: Weights, objective: Objective) -> Self {
        let symmetric_nbrs = (0..b.tiles).all(|t| {
            let t16 = t as u16;
            b.nbrs[t]
                .iter()
                .all(|&n| n == NO_TILE || b.nbrs[n as usize].contains(&t16))
        });
        Self {
            b,
            s: s.clone(),
            w,
            seed: 0,
            round: 0,
            objective,
            reached: None,
            enemy_worth_at_start: 0.0,
            enemy_worth_after_plan: 0.0,
            stamp: 0,
            seen_left: vec![SeenLeft::default(); b.tiles],
            queue: Vec::with_capacity(b.tiles),
            reach: Vec::with_capacity(b.tiles),
            order: Vec::with_capacity(s.units.len()),
            plan_order: Vec::new(),
            melee_priority: Vec::new(),
            cheapest_edge: b.edge.iter().copied().min().unwrap_or(IMPASSABLE),
            draws: vec![0; s.units.len()],
            host_targets: Vec::new(),
            host_utility: Vec::new(),
            tile_flags: vec![0; b.tiles],
            zoc_side: u8::MAX,
            symmetric_nbrs,
            enemy_tiles: Vec::with_capacity(s.units.len()),
            order_melee: Vec::with_capacity(s.units.len()),
            active_enemies: Vec::with_capacity(s.units.len()),
        }
    }

    pub fn reset(&mut self, s: &State, seed: u64) {
        self.s.copy_from(s);
        self.seed = seed;
        self.round = 0;
        self.reached = None;
        self.zoc_side = u8::MAX;
        self.draws.fill(0);
        self.enemy_worth_at_start = self.enemy_worth();
        self.enemy_worth_after_plan = self.enemy_worth_at_start;
    }

    /// [`Self::reset`] reusing a precomputed `enemy_worth` of `s`.
    pub fn reset_with_enemy_worth(&mut self, s: &State, seed: u64, init_enemy_worth: f32) {
        self.s.copy_from(s);
        self.seed = seed;
        self.round = 0;
        self.reached = None;
        self.zoc_side = u8::MAX;
        self.draws.fill(0);
        self.enemy_worth_at_start = init_enemy_worth;
        self.enemy_worth_after_plan = init_enemy_worth;
    }

    pub fn current_enemy_worth(&self) -> f32 {
        self.enemy_worth()
    }

    fn worth(&self, unit: &Unit) -> f32 {
        unit.value * (self.w.alive_floor + (1.0 - self.w.alive_floor) * unit.hp as f32 / 100.0)
    }

    fn enemy_worth(&self) -> f32 {
        self.s
            .units
            .iter()
            .filter(|u| u.alive() && u.side == THEIRS)
            .map(|u| self.worth(u))
            .sum()
    }

    /// One die per (unit, round, the unit's own draw count): a plan that
    /// changes one unit leaves every other unit's rolls alone, so two plans
    /// compare on the same luck.
    #[inline]
    fn roll(&mut self, unit: usize) -> f32 {
        self.draws[unit] = self.draws[unit].wrapping_add(1);
        let key = self.seed
            ^ ((unit as u64) << 40)
            ^ ((self.round as u64) << 28)
            ^ (self.draws[unit] as u64 & 0xff_ffff);
        0.8 + 0.4 * ((mix(key) >> 40) as f32 / 16_777_216.0)
    }

    #[inline]
    fn damage(&mut self, att: f32, def: f32, unit: usize) -> i16 {
        let rolled = 30.0 * ((att - def) / 25.0).exp() * self.roll(unit);
        (rolled.round() as i32).clamp(1, 100) as i16
    }

    #[inline]
    fn adjacent_friends(&self, side: u8, tile: u16, exclude: usize, skip_river: bool) -> u32 {
        let mut count = 0;
        for (d, n) in self.b.nbrs[tile as usize].iter().enumerate() {
            if *n == NO_TILE {
                continue;
            }
            let at = self.s.occ[*n as usize];
            if at == NO_UNIT || at as usize == exclude {
                continue;
            }
            let other = &self.s.units[at as usize];
            if other.side != side {
                continue;
            }
            if skip_river && self.b.river[tile as usize] & (1 << d) != 0 {
                continue;
            }
            count += 1;
        }
        count
    }

    /// A blow's strengths for the exact volley: the attacker's after its
    /// wound penalty, the defence before the target's.
    pub fn blow_bases(&self, i: usize, j: usize) -> (f32, f32) {
        let (a, d) = (self.s.units[i], self.s.units[j]);
        let n = self.b.n;
        if a.shoots() {
            (
                effective_strength(self.b.ranged_att[i * n + j], a.hp as i32),
                self.b.ranged_def[i * n + j]
                    + 3.0 * d.fort as f32
                    + self.b.defense[d.tile as usize],
            )
        } else {
            let (att, _) = self.melee_strengths(i, j);
            let support = self.b.support[d.side as usize]
                * self.adjacent_friends(d.side, d.tile, j, false) as f32;
            let river = if self.b.crosses_river(a.tile, d.tile) {
                5.0
            } else {
                0.0
            };
            (
                att,
                self.b.melee_def[i * n + j]
                    + 3.0 * d.fort as f32
                    + self.b.defense[d.tile as usize]
                    + support
                    + river,
            )
        }
    }

    /// `melee_exchange_strengths`, read from the model.
    pub fn melee_strengths(&self, i: usize, j: usize) -> (f32, f32) {
        let a = &self.s.units[i];
        let d = &self.s.units[j];
        let n = self.b.n;
        let target = d.tile;
        let flank_rate = self.b.flank[a.side as usize];
        let support_rate = self.b.support[d.side as usize];
        let (flank, support) = if flank_rate != 0.0 && support_rate != 0.0 {
            let target_idx = target as usize;
            let a_side = a.side;
            let d_side = d.side;
            let river_mask = self.b.river[target_idx];
            let mut flank_count = 0u32;
            let mut support_count = 0u32;
            for (dir, &nb) in self.b.nbrs[target_idx].iter().enumerate() {
                if nb == NO_TILE {
                    continue;
                }
                let at = self.s.occ[nb as usize];
                if at == NO_UNIT {
                    continue;
                }
                let at_idx = at as usize;
                let side = self.s.units[at_idx].side;
                if side == a_side && at_idx != i && (river_mask & (1 << dir)) == 0 {
                    flank_count += 1;
                } else if side == d_side && at_idx != j {
                    support_count += 1;
                }
            }
            (
                flank_rate * flank_count as f32,
                support_rate * support_count as f32,
            )
        } else {
            let flank = if flank_rate != 0.0 {
                flank_rate * self.adjacent_friends(a.side, target, i, true) as f32
            } else {
                0.0
            };
            let support = if support_rate != 0.0 {
                support_rate * self.adjacent_friends(d.side, target, j, false) as f32
            } else {
                0.0
            };
            (flank, support)
        };
        let river = if self.b.crosses_river(a.tile, target) {
            5.0
        } else {
            0.0
        };
        let att = self.b.melee_att[i * n + j] + flank;
        let def = self.b.melee_def[i * n + j]
            + 3.0 * d.fort as f32
            + self.b.defense[target as usize]
            + support
            + river;
        (
            effective_strength(att, a.hp as i32),
            effective_strength(def, d.hp as i32),
        )
    }

    /// `ranged_strike_strengths`, read from the model.
    pub fn ranged_strengths(&self, i: usize, j: usize) -> (f32, f32) {
        let (a, d) = (self.s.units[i], self.s.units[j]);
        let n = self.b.n;
        (
            effective_strength(self.b.ranged_att[i * n + j], a.hp as i32),
            effective_strength(
                self.b.ranged_def[i * n + j]
                    + 3.0 * d.fort as f32
                    + self.b.defense[d.tile as usize],
                d.hp as i32,
            ),
        )
    }

    #[inline]
    pub fn city_strength(&self, c: usize) -> f32 {
        let wounded = (10.0 - self.s.city_hp[c].clamp(0, 200) as f32 / 20.0).round();
        (self.b.cities[c].strength - wounded).max(0.0)
    }

    fn kill(&mut self, j: usize) {
        let unit = self.s.units[j];
        let tile = unit.tile as usize;
        self.s.units[j].hp = 0;
        if self.s.occ[tile] == j as u16 {
            self.s.occ[tile] = NO_UNIT;
        }
        if self.zoc_side != u8::MAX {
            let zoc_side = self.zoc_side;
            if unit.side == zoc_side {
                if self.s.occ[tile] == NO_UNIT {
                    self.tile_flags[tile] &= !TF_FRIEND_OCC;
                }
            } else if unit.has(F_ZOC) {
                if self.symmetric_nbrs {
                    if self.s.occ[tile] == NO_UNIT {
                        let city = self.b.city_at[tile];
                        if city == NO_CITY || self.s.city_side[city as usize] == zoc_side {
                            self.tile_flags[tile] &= !TF_ENEMY_OCC;
                        }
                    }
                    for n in self.b.nbrs[tile] {
                        if n != NO_TILE && !self.in_zoc(zoc_side, n, false) {
                            self.tile_flags[n as usize] &= !TF_ZOC;
                        }
                    }
                } else {
                    self.zoc_side = u8::MAX;
                }
            } else if self.s.occ[tile] == NO_UNIT {
                let city = self.b.city_at[tile];
                if city == NO_CITY || self.s.city_side[city as usize] == zoc_side {
                    self.tile_flags[tile] &= !TF_ENEMY_OCC;
                }
            }
        }
    }

    fn relocate(&mut self, i: usize, to: u16) {
        let unit = self.s.units[i];
        let from = unit.tile as usize;
        if self.s.occ[from] == i as u16 {
            self.s.occ[from] = NO_UNIT;
        }
        self.s.units[i].tile = to;
        let to_idx = to as usize;
        self.s.occ[to_idx] = i as u16;
        if self.zoc_side != u8::MAX {
            let zoc_side = self.zoc_side;
            if unit.side == zoc_side {
                if self.s.occ[from] == NO_UNIT {
                    self.tile_flags[from] &= !TF_FRIEND_OCC;
                }
                self.tile_flags[to_idx] |= TF_FRIEND_OCC;
            } else if unit.has(F_ZOC) {
                if self.symmetric_nbrs {
                    if self.s.occ[from] == NO_UNIT {
                        let city = self.b.city_at[from];
                        if city == NO_CITY || self.s.city_side[city as usize] == zoc_side {
                            self.tile_flags[from] &= !TF_ENEMY_OCC;
                        }
                    }
                    self.tile_flags[to_idx] |= TF_ENEMY_OCC;
                    for n in self.b.nbrs[from] {
                        if n != NO_TILE && !self.in_zoc(zoc_side, n, false) {
                            self.tile_flags[n as usize] &= !TF_ZOC;
                        }
                    }
                    for n in self.b.nbrs[to_idx] {
                        if n != NO_TILE {
                            self.tile_flags[n as usize] |= TF_ZOC;
                        }
                    }
                } else {
                    self.zoc_side = u8::MAX;
                }
            } else {
                if self.s.occ[from] == NO_UNIT {
                    let city = self.b.city_at[from];
                    if city == NO_CITY || self.s.city_side[city as usize] == zoc_side {
                        self.tile_flags[from] &= !TF_ENEMY_OCC;
                    }
                }
                self.tile_flags[to_idx] |= TF_ENEMY_OCC;
            }
        }
    }

    fn spend_attack(&mut self, i: usize) {
        let unit = &mut self.s.units[i];
        unit.attacks = unit.attacks.saturating_sub(1);
        if unit.attacks == 0 {
            unit.mp = 0;
        }
        unit.fort = 0;
        unit.acted = true;
    }

    /// `do_attack` against a unit.
    pub fn strike_melee(&mut self, i: usize, j: usize) {
        let (att, def) = self.melee_strengths(i, j);
        let out = self.damage(att, def, i);
        let back = self.damage(def, att, i);
        self.s.units[j].hp -= out;
        self.s.units[i].hp -= back;
        self.spend_attack(i);
        let target = self.s.units[j].tile;
        let dead = self.s.units[j].hp <= 0;
        if dead {
            self.kill(j);
        }
        if self.s.units[i].hp <= 0 {
            self.kill(i);
            return;
        }
        if dead
            && self.s.occ[target as usize] == NO_UNIT
            && self.b.city_at[target as usize] == NO_CITY
        {
            self.relocate(i, target);
        }
    }

    /// `do_ranged` against a unit.
    pub fn strike_ranged(&mut self, i: usize, j: usize) {
        let (att, def) = self.ranged_strengths(i, j);
        let out = self.damage(att, def, i);
        self.s.units[j].hp -= out;
        self.spend_attack(i);
        if self.s.units[j].hp <= 0 {
            self.kill(j);
        }
    }

    /// The Battering Ram and Siege Tower working for unit `i` against city
    /// `c`, as `Game::siege_support_effects` reads them.
    #[inline]
    fn wall_support(&self, i: usize, c: usize) -> (bool, bool) {
        if !self.s.units[i].has(F_WALL_SUPPORTED) {
            return (false, false);
        }
        let bits = self.s.city_support.get(c).copied().unwrap_or(0);
        (bits & SUPPORT_RAM != 0, bits & SUPPORT_TOWER != 0)
    }

    /// `city_take_damage`: a Siege Tower's blow (`bypass`) passes the walls.
    fn city_takes(&mut self, c: usize, dmg: i16, wall_mult: f32, bypass: bool) {
        let (wall, max) = (self.s.city_wall[c], self.b.cities[c].wall_max);
        if wall > 0 && max > 0 {
            let frac = wall as f32 / max as f32;
            let through = if bypass {
                dmg
            } else if frac >= 0.8 {
                1
            } else if frac >= 0.2 {
                dmg / 2
            } else {
                dmg
            };
            let hit = ((dmg as f32 * wall_mult).round() as i16).max(1);
            self.s.city_wall[c] = (wall - hit).max(0);
            self.s.city_hp[c] -= through.max(1);
        } else {
            self.s.city_hp[c] -= dmg;
        }
    }

    fn capture(&mut self, i: usize, c: usize) {
        let side = self.s.units[i].side;
        self.s.city_side[c] = side;
        self.s.city_hp[c] = self.s.city_hp[c].max(1);
        self.zoc_side = u8::MAX;
        self.relocate(i, self.b.cities[c].tile);
        let reached = match self.objective {
            Objective::Capture(city) => city as usize == c && side == OURS,
            _ => false,
        };
        if reached && self.reached.is_none() {
            self.reached = Some(self.round);
        }
    }

    /// `do_attack` against a city; captures when it brings the city down.
    pub fn strike_city_melee(&mut self, i: usize, c: usize) {
        if self.s.city_hp[c] <= 0 {
            self.spend_attack(i);
            if self.s.units[i].has(F_CAPTURES) {
                self.capture(i, c);
            }
            return;
        }
        let att = effective_strength(
            self.b.city_melee[i * self.b.cities.len() + c],
            self.s.units[i].hp as i32,
        );
        let def = self.city_strength(c);
        let out = self.damage(att, def, i);
        let back = self.damage(def, att, i);
        // A Battering Ram beside the city: full damage to the walls.
        let (ram, tower) = self.wall_support(i, c);
        self.city_takes(c, out, if ram { 1.0 } else { 0.15 }, tower);
        self.s.units[i].hp -= back;
        self.spend_attack(i);
        if self.s.units[i].hp <= 0 {
            self.kill(i);
            self.s.city_hp[c] = self.s.city_hp[c].max(1);
            return;
        }
        if self.s.city_hp[c] <= 0 && self.s.units[i].has(F_CAPTURES) {
            self.capture(i, c);
        }
    }

    /// `do_ranged` against a city.
    pub fn strike_city_ranged(&mut self, i: usize, c: usize) {
        let att = effective_strength(
            self.b.city_ranged[i * self.b.cities.len() + c],
            self.s.units[i].hp as i32,
        );
        let def = self.city_strength(c);
        let was = self.s.city_hp[c];
        let dmg = self.damage(att, def, i);
        let siege = self.s.units[i].has(F_SIEGE);
        self.city_takes(c, dmg, if siege { 1.0 } else { 0.5 }, false);
        self.s.city_hp[c] = if was <= 0 || (self.s.city_hp[c] <= 0 && siege) {
            0
        } else {
            self.s.city_hp[c].max(1)
        };
        self.spend_attack(i);
    }

    #[inline]
    fn in_zoc(&self, side: u8, tile: u16, ignores: bool) -> bool {
        if ignores {
            return false;
        }
        for n in self.b.nbrs[tile as usize] {
            if n == NO_TILE {
                continue;
            }
            let at = self.s.occ[n as usize];
            if at != NO_UNIT {
                let other = &self.s.units[at as usize];
                if other.side != side && other.has(F_ZOC) {
                    return true;
                }
            }
            let c = self.b.city_at[n as usize];
            if c != NO_CITY && self.b.cities[c as usize].zoc && self.s.city_side[c as usize] != side
            {
                return true;
            }
        }
        false
    }

    #[inline(never)]
    fn ensure_tile_flags(&mut self, side: u8) {
        if self.zoc_side == side {
            return;
        }
        self.tile_flags.fill(0);
        for (idx, unit) in self.s.units.iter().enumerate() {
            if !unit.alive() {
                continue;
            }
            let tile = unit.tile as usize;
            if self.s.occ[tile] == idx as u16 {
                if unit.side == side {
                    self.tile_flags[tile] |= TF_FRIEND_OCC;
                } else {
                    self.tile_flags[tile] |= TF_ENEMY_OCC;
                }
            }
            if unit.side != side && unit.has(F_ZOC) {
                for n in self.b.nbrs[tile] {
                    if n != NO_TILE {
                        self.tile_flags[n as usize] |= TF_ZOC;
                    }
                }
            }
        }
        for (c, city) in self.b.cities.iter().enumerate() {
            if self.s.city_side[c] != side {
                self.tile_flags[city.tile as usize] |= TF_ENEMY_OCC;
                if city.zoc {
                    for n in self.b.nbrs[city.tile as usize] {
                        if n != NO_TILE {
                            self.tile_flags[n as usize] |= TF_ZOC;
                        }
                    }
                }
            }
        }
        self.zoc_side = side;
    }

    fn flood_cached<const CHECK_ZOC: bool>(
        &mut self,
        start: u16,
        mp: u16,
        edge_base: usize,
    ) -> bool {
        let n_tiles = self.b.tiles;
        let cheapest_edge = self.cheapest_edge;
        let max_expand_dist = mp.checked_div(cheapest_edge).unwrap_or(u16::MAX);
        let can_expand = max_expand_dist > 1;
        let stamp = self.stamp;
        let b = self.b;
        let nbrs_all = &b.nbrs[..n_tiles];
        let edge_all = &b.edge[edge_base * 6..(edge_base + n_tiles) * 6];
        let flags = &self.tile_flags[..n_tiles];
        let seen_left = &mut self.seen_left[..n_tiles];
        let reach = &mut self.reach;
        let mut improved_stop = false;
        if !can_expand {
            let start_idx = start as usize;
            let max_cost = mp.min(IMPASSABLE - 1);
            let nbrs = &nbrs_all[start_idx];
            let edge_off = start_idx * 6;
            let costs = &edge_all[edge_off..edge_off + 6];
            for dir in 0..6 {
                let cost = costs[dir];
                if cost > max_cost {
                    continue;
                }
                let next = nbrs[dir];
                if next == NO_TILE {
                    continue;
                }
                let next_idx = next as usize;
                let tf = flags[next_idx];
                if tf & TF_ENEMY_OCC != 0 {
                    continue;
                }
                let kept = mp - cost;
                let sl = &mut seen_left[next_idx];
                let fresh = sl.stamp != stamp;
                if !fresh && sl.left >= kept {
                    continue;
                }
                if tf & TF_FRIEND_OCC == 0 {
                    if fresh {
                        reach.push((next, kept));
                    } else {
                        improved_stop = true;
                    }
                }
                sl.stamp = stamp;
                sl.left = kept;
                sl.expanded_left = u16::MAX;
            }
            return improved_stop;
        }
        if max_expand_dist == 2 {
            // Every step from a ring-1 tile leaves `<= mp - 2*cheapest_edge < cheapest_edge`,
            // so no ring-1 tile with `< cheapest_edge` and no ring-2 tile can ever expand.
            let mut ring1 = [0u16; 6];
            let mut ring1_len = 0usize;
            let start_idx = start as usize;
            let max_cost = mp.min(IMPASSABLE - 1);
            let nbrs = &nbrs_all[start_idx];
            let edge_off = start_idx * 6;
            let costs = &edge_all[edge_off..edge_off + 6];
            for dir in 0..6 {
                let cost = costs[dir];
                if cost > max_cost {
                    continue;
                }
                let next = nbrs[dir];
                if next == NO_TILE {
                    continue;
                }
                let next_idx = next as usize;
                let tf = flags[next_idx];
                if tf & TF_ENEMY_OCC != 0 {
                    continue;
                }
                let kept = mp - cost;
                let sl = &mut seen_left[next_idx];
                let fresh = sl.stamp != stamp;
                if !fresh && sl.left >= kept {
                    continue;
                }
                if tf & TF_FRIEND_OCC == 0 {
                    if fresh {
                        reach.push((next, kept));
                    } else {
                        improved_stop = true;
                    }
                }
                if fresh {
                    sl.stamp = stamp;
                    sl.expanded_left = u16::MAX;
                }
                sl.left = kept;
                if (!CHECK_ZOC || tf & TF_ZOC == 0) && kept >= cheapest_edge {
                    ring1[ring1_len] = next;
                    ring1_len += 1;
                }
            }
            for &tile in &ring1[..ring1_len] {
                let tile_idx = tile as usize;
                let sl = &mut seen_left[tile_idx];
                let have = sl.left;
                if sl.expanded_left == have && have != u16::MAX {
                    continue;
                }
                sl.expanded_left = have;
                let max_cost = have.min(IMPASSABLE - 1);
                let nbrs = &nbrs_all[tile_idx];
                let edge_off = tile_idx * 6;
                let costs = &edge_all[edge_off..edge_off + 6];
                for dir in 0..6 {
                    let cost = costs[dir];
                    if cost > max_cost {
                        continue;
                    }
                    let next = nbrs[dir];
                    if next == NO_TILE {
                        continue;
                    }
                    let next_idx = next as usize;
                    let tf = flags[next_idx];
                    if tf & TF_ENEMY_OCC != 0 {
                        continue;
                    }
                    let kept = have - cost;
                    let sl = &mut seen_left[next_idx];
                    let fresh = sl.stamp != stamp;
                    if !fresh && sl.left >= kept {
                        continue;
                    }
                    if tf & TF_FRIEND_OCC == 0 {
                        if fresh {
                            reach.push((next, kept));
                        } else {
                            improved_stop = true;
                        }
                    }
                    sl.stamp = stamp;
                    sl.left = kept;
                }
            }
            return improved_stop;
        }
        let start_dist_row = &b.dist[start as usize * n_tiles..(start as usize + 1) * n_tiles];
        let queue = &mut self.queue;
        queue.push(start);
        let mut head = 0;
        while head < queue.len() {
            let tile = queue[head];
            head += 1;
            let tile_idx = tile as usize;
            let sl = &mut seen_left[tile_idx];
            let have = sl.left;
            // Keep the queue position. Another route may improve a tile
            // before this visit, which can affect first-discovery order; skip
            // only duplicate pops whose budget was already expanded.
            if have < cheapest_edge || (sl.expanded_left == have && have != u16::MAX) {
                continue;
            }
            sl.expanded_left = have;
            let max_cost = have.min(IMPASSABLE - 1);
            let nbrs = &nbrs_all[tile_idx];
            let edge_off = tile_idx * 6;
            let costs = &edge_all[edge_off..edge_off + 6];
            for dir in 0..6 {
                let cost = costs[dir];
                if cost > max_cost {
                    continue;
                }
                let next = nbrs[dir];
                if next == NO_TILE {
                    continue;
                }
                let next_idx = next as usize;
                let tf = flags[next_idx];
                if tf & TF_ENEMY_OCC != 0 {
                    continue;
                }
                let kept = have - cost;
                let sl = &mut seen_left[next_idx];
                let fresh = sl.stamp != stamp;
                if !fresh && sl.left >= kept {
                    continue;
                }
                if tf & TF_FRIEND_OCC == 0 {
                    if fresh {
                        reach.push((next, kept));
                    } else {
                        improved_stop = true;
                    }
                }
                if fresh {
                    sl.stamp = stamp;
                    sl.expanded_left = u16::MAX;
                }
                sl.left = kept;
                if (!CHECK_ZOC || tf & TF_ZOC == 0)
                    && (kept >= cheapest_edge
                        || u16::from(start_dist_row[next_idx]) < max_expand_dist)
                {
                    queue.push(next);
                }
            }
        }
        improved_stop
    }

    /// Flood this unit's movement into `self.reach`: `(tile, moves kept)`
    /// for every tile it may stop on, its own tile included. Stops at a zone
    /// of control but keeps the movement for the blow, as `approach_reach`
    /// does.
    #[inline(never)]
    fn flood(&mut self, i: usize) {
        let unit = self.s.units[i];
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            for sl in &mut self.seen_left {
                sl.stamp = 0;
            }
            self.stamp = 1;
        }
        self.reach.clear();
        self.queue.clear();
        let start = unit.tile;
        self.seen_left[start as usize] = SeenLeft {
            stamp: self.stamp,
            left: unit.mp,
            expanded_left: u16::MAX,
        };
        self.reach.push((start, unit.mp));
        if unit.mp == 0 || unit.mp < self.cheapest_edge {
            return;
        }
        let ignores = unit.has(F_IGNORES_ZOC);
        let n_tiles = self.b.tiles;
        let edge_base = unit.class as usize * n_tiles;
        let improved_stop = if self.symmetric_nbrs {
            self.ensure_tile_flags(unit.side);
            if ignores {
                self.flood_cached::<false>(start, unit.mp, edge_base)
            } else {
                self.flood_cached::<true>(start, unit.mp, edge_base)
            }
        } else {
            self.queue.push(start);
            let cheapest_edge = self.cheapest_edge;
            let max_expand_dist = unit.mp.checked_div(cheapest_edge).unwrap_or(u16::MAX);
            let stamp = self.stamp;
            let side = unit.side;
            let mut improved_stop = false;
            let mut head = 0;
            let start_dist_row = &self.b.dist[start as usize * n_tiles..];
            while head < self.queue.len() {
                let tile = self.queue[head];
                head += 1;
                let sl = &mut self.seen_left[tile as usize];
                let have = sl.left;
                if have < cheapest_edge || (sl.expanded_left == have && have != u16::MAX) {
                    continue;
                }
                sl.expanded_left = have;
                if !ignores && tile != start && self.in_zoc(side, tile, false) {
                    continue;
                }
                let max_cost = have.min(IMPASSABLE - 1);
                let nbrs = self.b.nbrs[tile as usize];
                let costs = &self.b.edge[(edge_base + tile as usize) * 6..][..6];
                for dir in 0..6 {
                    let cost = costs[dir];
                    if cost > max_cost {
                        continue;
                    }
                    let next = nbrs[dir];
                    if next == NO_TILE {
                        continue;
                    }
                    let next_idx = next as usize;
                    let kept = have - cost;
                    let fresh = self.seen_left[next_idx].stamp != stamp;
                    if !fresh && self.seen_left[next_idx].left >= kept {
                        continue;
                    }
                    let at = self.s.occ[next_idx];
                    if at != NO_UNIT && self.s.units[at as usize].side != side {
                        continue;
                    }
                    let city = self.b.city_at[next_idx];
                    if city != NO_CITY && self.s.city_side[city as usize] != side {
                        continue;
                    }
                    if at == NO_UNIT {
                        if fresh {
                            self.reach.push((next, kept));
                        } else {
                            improved_stop = true;
                        }
                    }
                    if fresh {
                        self.seen_left[next_idx] = SeenLeft {
                            stamp,
                            left: kept,
                            expanded_left: u16::MAX,
                        };
                    } else {
                        self.seen_left[next_idx].left = kept;
                    }
                    let leaf_by_dist = kept < cheapest_edge
                        && u16::from(start_dist_row[next_idx]) >= max_expand_dist;
                    if !leaf_by_dist {
                        self.queue.push(next);
                    }
                }
            }
            improved_stop
        };
        // The queue reads left, and only the caller reads reach. Publish
        // final budgets in first-discovery order once all routes are in.
        if improved_stop {
            for (tile, kept) in &mut self.reach {
                *kept = self.seen_left[*tile as usize].left;
            }
        }
    }

    /// [`Self::flood`] for the search's own reading of a unit's reach.
    pub fn flood_public(&mut self, i: usize) {
        self.flood(i);
    }

    pub fn reach_public(&self) -> &[(u16, u16)] {
        &self.reach
    }

    #[inline]
    fn reachable_with(&self, tile: u16) -> Option<u16> {
        let sl = self.seen_left[tile as usize];
        (sl.stamp == self.stamp).then_some(sl.left)
    }

    /// Walk to a stand and strike: the turn a `Line` describes.
    pub fn play_line(&mut self, i: usize, line: Line) -> bool {
        let unit = self.s.units[i];
        if !unit.alive() {
            return false;
        }
        if line.tile != unit.tile {
            let free = self.s.occ[line.tile as usize] == NO_UNIT;
            if !free {
                return false;
            }
            self.relocate(i, line.tile);
            self.s.units[i].fort = 0;
            self.s.units[i].acted = true;
        }
        match line.aim {
            Aim::None => true,
            Aim::Unit(j) => {
                let j = j as usize;
                let target = self.s.units[j];
                if !target.alive() || self.s.units[i].attacks == 0 || self.garrisoned(&target) {
                    return false;
                }
                let d = self.b.d(self.s.units[i].tile, target.tile);
                if unit.shoots() {
                    if d as i32 > unit.range as i32 {
                        return false;
                    }
                    self.strike_ranged(i, j);
                } else {
                    if d != 1 {
                        return false;
                    }
                    self.strike_melee(i, j);
                }
                true
            }
            Aim::City(c) => {
                let c = c as usize;
                if self.s.city_side[c] == unit.side || self.s.units[i].attacks == 0 {
                    return false;
                }
                let d = self.b.d(self.s.units[i].tile, self.b.cities[c].tile);
                if unit.shoots() {
                    if d as i32 > unit.range as i32 {
                        return false;
                    }
                    self.strike_city_ranged(i, c);
                } else {
                    if d != 1 {
                        return false;
                    }
                    self.strike_city_melee(i, c);
                }
                true
            }
        }
    }

    /// The price of a blow to the scripted player: damage dealt less damage
    /// taken, in hammers, with a kill counted whole.
    fn blow_value(&self, i: usize, dealt: f32, taken: f32, hp: i16, target_value: f32) -> f32 {
        let me = self.s.units[i];
        let killed = dealt >= hp as f32;
        let dies = taken >= me.hp as f32 && !killed;
        let mut v = (dealt.min(hp as f32) / 100.0) * target_value;
        if killed {
            v += 0.8 * target_value;
        }
        v -= (taken.min(me.hp as f32) / 100.0) * me.value;
        if dies {
            v -= 0.8 * me.value;
        }
        v
    }

    fn enemy_near_active(&self, tile: u16) -> (u16, u8) {
        let mut best = (NO_TILE, u8::MAX);
        let row = &self.b.dist[tile as usize * self.b.tiles..];
        for &j in &self.active_enemies {
            let other = &self.s.units[j as usize];
            if other.alive() {
                let d = row[other.tile as usize];
                if d < best.1 {
                    best = (other.tile, d);
                }
            }
        }
        best
    }

    fn refresh_active_enemies(&mut self, side: u8) {
        self.active_enemies.clear();
        for (j, other) in self.s.units.iter().enumerate() {
            if other.alive() && other.side != side {
                self.active_enemies.push(j as u16);
            }
        }
    }

    /// The scripted player's turn for one unit. Refreshes `active_enemies` for
    /// direct callers; `side_turn` populates `active_enemies` once and invokes
    /// [`Self::act_with_active_enemies`].
    fn act(&mut self, i: usize, posture: Posture) {
        let me = self.s.units[i];
        if !me.alive() || me.mp == 0 {
            return;
        }
        self.refresh_active_enemies(me.side);
        self.act_with_active_enemies(i, posture);
    }

    /// The scripted player's turn for one unit, assuming `self.active_enemies`
    /// already holds all alive opposing units in ascending unit index order.
    #[inline(never)]
    fn act_with_active_enemies(&mut self, i: usize, posture: Posture) {
        let me = self.s.units[i];
        if !me.alive() || me.mp == 0 {
            return;
        }
        if me.side == THEIRS && self.w.host_enemy {
            self.act_as_host(i);
            return;
        }
        // The scripted enemy sometimes stands. Its flood and target
        // comparisons use mean damage and consume no draws. This is the
        // same first roll even when there is nothing in reach.
        if me.side == THEIRS
            && self.w.enemy_aggression < 1.0
            && (self.roll(i) - 0.8) / 0.4 >= self.w.enemy_aggression
        {
            return;
        }
        let side = me.side;
        let retreat_hp = if side == OURS {
            self.w.our_retreat_hp
        } else {
            self.w.enemy_retreat_hp
        };
        let breaking = side == OURS && posture == Posture::Withdraw;
        let mut low = me.hp <= retreat_hp;
        // Something it could hit stands in reach, whatever the trade.
        let mut contact = false;
        let holds = side == OURS && posture == Posture::Hold;
        // A holding healthy unit never walks to a unit target and returns
        // without moving; skip the movement flood unless it is melee with an
        // enemy city within melee-approach distance.
        if holds && !low && me.attacks == 0 {
            return;
        }
        // Flood lazily only when a strike check actually inspects `reach` /
        // `reachable_with`, or when the unit falls through to movement. This
        // skips the flood altogether for shooters that strike in place and
        // for defending units with no enemy on the board yet.
        let mut flooded = false;
        // The best blow within reach. An even trade is a blow worth striking:
        // whoever hits first leaves the other weaker for its answer, and a
        // scripted line that refuses even trades never closes at all.
        let mut best_value = if side == THEIRS || posture == Posture::Press {
            -12.0f32
        } else {
            0.0f32
        };
        let mut best: Option<(u16, Aim)> = None;
        let mut nearest_enemy: (u16, u8) = (NO_TILE, u8::MAX);
        let n_tiles = self.b.tiles;
        let me_dist_base = me.tile as usize * n_tiles;
        let max_shoot_steps = me
            .mp
            .saturating_sub(1)
            .checked_div(self.cheapest_edge)
            .map_or(i32::MAX, i32::from);
        if me.attacks > 0 {
            for e_idx in 0..self.active_enemies.len() {
                let j = self.active_enemies[e_idx] as usize;
                let other = self.s.units[j];
                if !other.alive() {
                    continue;
                }
                let range = self.b.dist[me_dist_base + other.tile as usize];
                if range < nearest_enemy.1 {
                    nearest_enemy = (other.tile, range);
                }
                if range > 8 || self.garrisoned(&other) {
                    continue;
                }
                if me.shoots() {
                    let in_range = range as i32 <= me.range as i32;
                    if !in_range
                        && (holds
                            || !me.fires_after_moving()
                            || (max_shoot_steps < i32::MAX
                                && range as i32 > me.range as i32 + max_shoot_steps))
                    {
                        continue;
                    }
                    // When a strike has already beaten `best_value`, `contact`
                    // no longer affects retreat fallback (`best.is_none()` is
                    // false), so price the blow before flooding or scanning
                    // `self.reach` for a firing stand.
                    let mut pre_v: Option<f32> = None;
                    if best.is_some() {
                        let (att, def) = self.ranged_strengths(i, j);
                        let dealt = mean_damage(att, def);
                        let v = self.blow_value(i, dealt, 0.0, other.hp, other.value);
                        if v <= best_value {
                            continue;
                        }
                        pre_v = Some(v);
                    }
                    // The shooter's stand: its own tile if in range, else the
                    // nearest reach tile that is, movement left to fire.
                    let stand = if in_range {
                        Some(me.tile)
                    } else {
                        if !flooded {
                            self.flood(i);
                            flooded = true;
                        }
                        let other_row = &self.b.dist[other.tile as usize * n_tiles..];
                        let me_row = &self.b.dist[me_dist_base..];
                        let me_range = me.range;
                        let mut best_stand: Option<(u16, u8)> = None;
                        let mut best_d = u8::MAX;
                        for &(t, kept) in self.reach.get(1..).unwrap_or(&[]) {
                            if kept > 0 {
                                let d = me_row[t as usize];
                                if d < best_d && other_row[t as usize] <= me_range {
                                    best_d = d;
                                    best_stand = Some((t, d));
                                    if d <= 1 {
                                        break;
                                    }
                                }
                            }
                        }
                        best_stand.map(|(t, _)| t)
                    };
                    let Some(stand) = stand else {
                        continue;
                    };
                    contact = true;
                    let v = pre_v.unwrap_or_else(|| {
                        let (att, def) = self.ranged_strengths(i, j);
                        let dealt = mean_damage(att, def);
                        self.blow_value(i, dealt, 0.0, other.hp, other.value)
                    });
                    if v > best_value {
                        best_value = v;
                        best = Some((stand, Aim::Unit(j as u16)));
                    }
                } else if me.has(F_MELEE) {
                    if breaking {
                        continue;
                    }
                    if holds {
                        if range != 1 {
                            continue;
                        }
                    } else if max_shoot_steps < i32::MAX
                        && range as i32 > max_shoot_steps.saturating_add(1)
                    {
                        continue;
                    }
                    let mut pre_v: Option<f32> = None;
                    if best.is_some() {
                        let (att, def) = self.melee_strengths(i, j);
                        let dealt = mean_damage(att, def);
                        let taken = mean_damage(def, att);
                        let v = self.blow_value(i, dealt, taken, other.hp, other.value);
                        if v <= best_value {
                            continue;
                        }
                        pre_v = Some(v);
                    }
                    // The cheapest stand beside the target, preferring cover.
                    let mut stand: Option<(u16, f32)> = None;
                    if holds {
                        stand = Some((me.tile, self.b.defense[me.tile as usize]));
                    } else {
                        let nbrs = self.b.nbrs[other.tile as usize];
                        if !flooded {
                            let me_row = &self.b.dist[me_dist_base..];
                            if range == 1 {
                                let me_def = self.b.defense[me.tile as usize];
                                let mut seen_me = false;
                                let mut need_flood = false;
                                for &t in &nbrs {
                                    if t == me.tile {
                                        seen_me = true;
                                        continue;
                                    }
                                    if max_shoot_steps == 0
                                        || t == NO_TILE
                                        || self.s.occ[t as usize] != NO_UNIT
                                        || (max_shoot_steps < i32::MAX
                                            && me_row[t as usize] as i32 > max_shoot_steps)
                                    {
                                        continue;
                                    }
                                    let d = self.b.defense[t as usize];
                                    if (!seen_me && d >= me_def) || (seen_me && d > me_def) {
                                        need_flood = true;
                                        break;
                                    }
                                }
                                if seen_me && !need_flood {
                                    stand = Some((me.tile, me_def));
                                }
                            }
                            if stand.is_none() {
                                let any_free = nbrs.iter().any(|&t| {
                                    t == me.tile
                                        || (t != NO_TILE
                                            && self.s.occ[t as usize] == NO_UNIT
                                            && max_shoot_steps > 0
                                            && (max_shoot_steps == i32::MAX
                                                || me_row[t as usize] as i32 <= max_shoot_steps))
                                });
                                if !any_free {
                                    continue;
                                }
                                self.flood(i);
                                flooded = true;
                            }
                        }
                        if stand.is_none() {
                            for &t in &nbrs {
                                if t == NO_TILE {
                                    continue;
                                }
                                let free = self.s.occ[t as usize] == NO_UNIT || t == me.tile;
                                if !free {
                                    continue;
                                }
                                let Some(kept) = self.reachable_with(t) else {
                                    continue;
                                };
                                if kept == 0 && t != me.tile {
                                    continue;
                                }
                                let score = self.b.defense[t as usize];
                                if stand.is_none_or(|(_, s)| score > s) {
                                    stand = Some((t, score));
                                }
                            }
                        }
                    }
                    let Some((stand, _)) = stand else {
                        continue;
                    };
                    contact = true;
                    let v = pre_v.unwrap_or_else(|| {
                        let (att, def) = self.melee_strengths(i, j);
                        let dealt = mean_damage(att, def);
                        let taken = mean_damage(def, att);
                        self.blow_value(i, dealt, taken, other.hp, other.value)
                    });
                    if v > best_value {
                        best_value = v;
                        best = Some((stand, Aim::Unit(j as u16)));
                    }
                }
            }
            // Cities.
            for c in 0..self.b.cities.len() {
                if self.s.city_side[c] == side {
                    continue;
                }
                let tile = self.b.cities[c].tile;
                let range = self.b.d(me.tile, tile);
                if me.shoots() && (range as i32) <= me.range as i32 {
                    let dealt = mean_damage(
                        effective_strength(
                            self.b.city_ranged[i * self.b.cities.len() + c],
                            me.hp as i32,
                        ),
                        self.city_strength(c),
                    );
                    let v = dealt * 0.6 + self.city_pull(c, side);
                    if v > best_value {
                        best_value = v;
                        best = Some((me.tile, Aim::City(c as u8)));
                    }
                } else if me.has(F_MELEE) && !breaking {
                    if range > 3
                        || (max_shoot_steps < i32::MAX
                            && range as i32 > max_shoot_steps.saturating_add(1))
                    {
                        continue;
                    }
                    if self.b.melee_breach_share > 0.0
                        && side == OURS
                        && f32::from(self.s.city_wall[c])
                            > self.b.melee_breach_share * f32::from(self.b.cities[c].wall_max)
                        && self.wall_support(i, c) == (false, false)
                    {
                        continue;
                    }
                    let city_str = self.city_strength(c);
                    let me_city_att = effective_strength(
                        self.b.city_melee[i * self.b.cities.len() + c],
                        me.hp as i32,
                    );
                    let taken = mean_damage(city_str, me_city_att);
                    if self.s.city_wall[c] > 0
                        && self.s.city_hp[c] > 30
                        && taken * 2.0 > me.hp as f32
                    {
                        continue;
                    }
                    let dealt = mean_damage(me_city_att, city_str);
                    let v = (dealt - taken) * 0.5 + self.city_pull(c, side);
                    if v <= best_value {
                        continue;
                    }
                    let nbrs = self.b.nbrs[tile as usize];
                    let mut stand = None;
                    if !flooded {
                        let me_row = &self.b.dist[me_dist_base..];
                        if range == 1 {
                            let mut seen_me = false;
                            let mut earlier_candidate = false;
                            for &t in &nbrs {
                                if t == me.tile {
                                    seen_me = true;
                                    break;
                                }
                                if max_shoot_steps > 0
                                    && t != NO_TILE
                                    && self.s.occ[t as usize] == NO_UNIT
                                    && (max_shoot_steps == i32::MAX
                                        || me_row[t as usize] as i32 <= max_shoot_steps)
                                {
                                    earlier_candidate = true;
                                    break;
                                }
                            }
                            if seen_me && !earlier_candidate {
                                stand = Some(me.tile);
                            }
                        }
                        if stand.is_none() {
                            let any_free = nbrs.iter().any(|&t| {
                                t == me.tile
                                    || (t != NO_TILE
                                        && self.s.occ[t as usize] == NO_UNIT
                                        && max_shoot_steps > 0
                                        && (max_shoot_steps == i32::MAX
                                            || me_row[t as usize] as i32 <= max_shoot_steps))
                            });
                            if !any_free {
                                continue;
                            }
                            self.flood(i);
                            flooded = true;
                        }
                    }
                    if stand.is_none() {
                        for t in nbrs {
                            if t == NO_TILE {
                                continue;
                            }
                            let free = self.s.occ[t as usize] == NO_UNIT || t == me.tile;
                            if free
                                && self
                                    .reachable_with(t)
                                    .is_some_and(|k| k > 0 || t == me.tile)
                            {
                                stand = Some(t);
                                break;
                            }
                        }
                    }
                    let Some(stand) = stand else { continue };
                    best_value = v;
                    best = Some((stand, Aim::City(c as u8)));
                }
            }
        }
        if let Some((stand, aim)) = best {
            if !low || matches!(aim, Aim::Unit(_)) {
                self.play_line(i, Line { tile: stand, aim });
                return;
            }
        }
        // A soldier in reach of a fight it would lose does not walk into it:
        // it gets out, as a wounded one does.
        if best.is_none() && contact && !holds {
            low = true;
        }
        if holds && !low {
            return;
        }
        // Nothing to strike: move.
        let near = if me.attacks > 0 {
            nearest_enemy.0
        } else {
            self.enemy_near_active(me.tile).0
        };
        if near == NO_TILE && !self.marches_on(side, low || breaking) {
            return;
        }
        if !flooded {
            self.flood(i);
        }
        let goal = if low || breaking {
            NO_TILE
        } else {
            self.goal(side, near)
        };
        let mut pick = me.tile;
        let mut pick_score = f32::MIN;
        if low || breaking {
            self.enemy_tiles.clear();
            for &j in &self.active_enemies {
                let other = &self.s.units[j as usize];
                if other.alive() {
                    self.enemy_tiles.push(other.tile);
                }
            }
            let tiles = self.b.tiles;
            for &(t, _) in &self.reach {
                let ti = t as usize;
                let bonus = self.b.heal[ti][side as usize] as f32 * 0.1 + self.b.defense[ti] * 0.1;
                let prune_d: i32 = if pick_score == f32::MIN {
                    -1
                } else {
                    let mut d = ((pick_score - bonus) / 3.0).floor().clamp(-1.0, 255.0) as i32;
                    while d < 255 && (d + 1) as f32 * 3.0 + bonus <= pick_score {
                        d += 1;
                    }
                    while d >= 0 && d as f32 * 3.0 + bonus > pick_score {
                        d -= 1;
                    }
                    d
                };
                let row = &self.b.dist[ti * tiles..];
                let mut enemy_gap = u8::MAX;
                let mut pruned = false;
                for &et in &self.enemy_tiles {
                    let d = row[et as usize];
                    if i32::from(d) <= prune_d {
                        pruned = true;
                        break;
                    }
                    if d < enemy_gap {
                        enemy_gap = d;
                    }
                }
                if pruned {
                    continue;
                }
                let score = enemy_gap as f32 * 3.0 + bonus;
                if score > pick_score {
                    pick_score = score;
                    pick = t;
                }
            }
        } else {
            let wanted = if me.shoots() { me.range as f32 } else { 1.0 };
            let goal_row = &self.b.dist[goal as usize * self.b.tiles..];
            for &(t, _) in &self.reach {
                let closes = goal_row[t as usize] as f32;
                let score = -(closes - wanted).abs() + self.b.defense[t as usize] * 0.05;
                if score > pick_score {
                    pick_score = score;
                    pick = t;
                }
            }
        }
        if pick != me.tile {
            self.play_line(
                i,
                Line {
                    tile: pick,
                    aim: Aim::None,
                },
            );
        }
    }

    /// A uniform draw on `[0, 1)` from the unit's own dice.
    #[inline]
    fn uniform(&mut self, unit: usize) -> f32 {
        ((self.roll(unit) - 0.8) / 0.4).clamp(0.0, 1.0)
    }

    /// Unit `i`'s class and owner as `host_enemy` reads them.
    fn host_traits(&self, i: usize) -> (HostClass, Owner) {
        if let Some(traits) = self.b.host.get(i) {
            return *traits;
        }
        let unit = &self.s.units[i];
        let class = if unit.has(F_SIEGE) {
            HostClass::Siege
        } else if unit.has(F_RANGED) {
            HostClass::Ranged
        } else {
            HostClass::Melee
        };
        (class, Owner::Major)
    }

    /// Where unit `i` strikes unit `j` from this turn, if it can. A unit
    /// that can strike from where it stands does (the host's habit, and what
    /// the fit's "no move needed" reads); otherwise the stock enemy's stand
    /// (`act`): the nearest tile in range with movement left for a shooter,
    /// the free stand beside the target with the best cover for melee.
    /// Runs `flood(i)` lazily only when a movement stand is needed and within
    /// `max_shoot_steps`.
    fn host_stand(
        &mut self,
        i: usize,
        j: usize,
        distance: u8,
        max_shoot_steps: i32,
        flooded: &mut bool,
    ) -> Option<u16> {
        let me = self.s.units[i];
        let other = self.s.units[j];
        if me.shoots() {
            if distance as i32 <= me.range as i32 {
                return Some(me.tile);
            }
            if !me.fires_after_moving()
                || (max_shoot_steps < i32::MAX
                    && distance as i32 > me.range as i32 + max_shoot_steps)
            {
                return None;
            }
            if !*flooded {
                self.flood(i);
                *flooded = true;
            }
            let n_tiles = self.b.tiles;
            let other_row = &self.b.dist[other.tile as usize * n_tiles..];
            let me_row = &self.b.dist[me.tile as usize * n_tiles..];
            let me_range = me.range;
            let mut best_stand: Option<(u16, u8)> = None;
            let mut best_d = u8::MAX;
            for &(t, kept) in self.reach.get(1..).unwrap_or(&[]) {
                if kept > 0 {
                    let d = me_row[t as usize];
                    if d < best_d && other_row[t as usize] <= me_range {
                        best_d = d;
                        best_stand = Some((t, d));
                        if d <= 1 {
                            break;
                        }
                    }
                }
            }
            return best_stand.map(|(t, _)| t);
        }
        if !me.has(F_MELEE) {
            return None;
        }
        if distance == 1 {
            return Some(me.tile);
        }
        if max_shoot_steps < i32::MAX && distance as i32 > max_shoot_steps.saturating_add(1) {
            return None;
        }
        let nbrs = self.b.nbrs[other.tile as usize];
        if !*flooded {
            let me_row = &self.b.dist[me.tile as usize * self.b.tiles..];
            let any_free = nbrs.iter().any(|&t| {
                t == me.tile
                    || (t != NO_TILE
                        && self.s.occ[t as usize] == NO_UNIT
                        && max_shoot_steps > 0
                        && (max_shoot_steps == i32::MAX
                            || me_row[t as usize] as i32 <= max_shoot_steps))
            });
            if !any_free {
                return None;
            }
            self.flood(i);
            *flooded = true;
        }
        let mut stand: Option<(u16, f32)> = None;
        for t in nbrs {
            if t == NO_TILE || (self.s.occ[t as usize] != NO_UNIT && t != me.tile) {
                continue;
            }
            let Some(kept) = self.reachable_with(t) else {
                continue;
            };
            if kept == 0 && t != me.tile {
                continue;
            }
            let score = self.b.defense[t as usize];
            if stand.is_none_or(|(_, s)| score > s) {
                stand = Some((t, score));
            }
        }
        stand.map(|(t, _)| t)
    }

    /// The stock enemy's blow at a city of ours (`act`'s city half), for a
    /// unit with no unit of ours in reach.
    fn host_city_blow(
        &mut self,
        i: usize,
        max_shoot_steps: i32,
        flooded: &mut bool,
    ) -> Option<(u16, Aim)> {
        let me = self.s.units[i];
        if me.attacks == 0 {
            return None;
        }
        let cities = self.b.cities.len();
        let mut best_value = -12.0f32;
        let mut best = None;
        for c in 0..cities {
            if self.s.city_side[c] == me.side {
                continue;
            }
            let tile = self.b.cities[c].tile;
            let range = self.b.d(me.tile, tile);
            let ranged = self.b.city_ranged[i * cities + c];
            let melee = self.b.city_melee[i * cities + c];
            if me.shoots() && (range as i32) <= me.range as i32 {
                let dealt = mean_damage(
                    effective_strength(ranged, me.hp as i32),
                    self.city_strength(c),
                );
                let v = dealt * 0.6 + self.city_pull(c, me.side);
                if v > best_value {
                    best_value = v;
                    best = Some((me.tile, Aim::City(c as u8)));
                }
            } else if me.has(F_MELEE) {
                if range > 3
                    || (max_shoot_steps < i32::MAX
                        && range as i32 > max_shoot_steps.saturating_add(1))
                {
                    continue;
                }
                let city_str = self.city_strength(c);
                let att = effective_strength(melee, me.hp as i32);
                let taken = mean_damage(city_str, att);
                if self.s.city_wall[c] > 0 && self.s.city_hp[c] > 30 && taken * 2.0 > me.hp as f32 {
                    continue;
                }
                let dealt = mean_damage(att, city_str);
                let v = (dealt - taken) * 0.5 + self.city_pull(c, me.side);
                if v <= best_value {
                    continue;
                }
                let nbrs = self.b.nbrs[tile as usize];
                let mut stand = None;
                if !*flooded {
                    let me_row = &self.b.dist[me.tile as usize * self.b.tiles..];
                    if range == 1 {
                        let mut seen_me = false;
                        let mut earlier_candidate = false;
                        for &t in &nbrs {
                            if t == me.tile {
                                seen_me = true;
                                break;
                            }
                            if max_shoot_steps > 0
                                && t != NO_TILE
                                && self.s.occ[t as usize] == NO_UNIT
                                && (max_shoot_steps == i32::MAX
                                    || me_row[t as usize] as i32 <= max_shoot_steps)
                            {
                                earlier_candidate = true;
                                break;
                            }
                        }
                        if seen_me && !earlier_candidate {
                            stand = Some(me.tile);
                        }
                    }
                    if stand.is_none() {
                        let any_free = nbrs.iter().any(|&t| {
                            t == me.tile
                                || (t != NO_TILE
                                    && self.s.occ[t as usize] == NO_UNIT
                                    && max_shoot_steps > 0
                                    && (max_shoot_steps == i32::MAX
                                        || me_row[t as usize] as i32 <= max_shoot_steps))
                        });
                        if !any_free {
                            continue;
                        }
                        self.flood(i);
                        *flooded = true;
                    }
                }
                if stand.is_none() {
                    stand = nbrs.into_iter().find(|t| {
                        *t != NO_TILE
                            && (self.s.occ[*t as usize] == NO_UNIT || *t == me.tile)
                            && self
                                .reachable_with(*t)
                                .is_some_and(|k| k > 0 || *t == me.tile)
                    });
                }
                let Some(stand) = stand else { continue };
                best_value = v;
                best = Some((stand, Aim::City(c as u8)));
            }
        }
        best
    }

    /// The host's choice among the units in reach: a draw on the fitted
    /// weights (`host_enemy::target_utility`), not the best trade.
    fn host_pick(&mut self, i: usize, targets: &[HostTarget]) -> usize {
        if targets.len() < 2 {
            return 0;
        }
        let mut utility = std::mem::take(&mut self.host_utility);
        utility.clear();
        let mut top = f32::MIN;
        for t in targets {
            let u = host_enemy::target_utility(&TargetFeatures {
                hp: t.hp,
                dealt: mean_damage(t.att, t.def),
                shooter: t.shooter,
                distance: t.distance,
                still: t.still,
            });
            if u > top {
                top = u;
            }
            utility.push(u);
        }
        let mut total = 0.0f32;
        for u in &mut utility {
            let w = (*u - top).exp();
            *u = w;
            total += w;
        }
        let mut left = self.uniform(i) * total;
        let mut chosen = targets.len() - 1;
        for (k, &w) in utility.iter().enumerate() {
            left -= w;
            if left < 0.0 {
                chosen = k;
                break;
            }
        }
        self.host_utility = utility;
        chosen
    }

    /// The enemy's turn as the live host plays it (gene
    /// `solver-plays-the-host`, tables in `host_enemy`). With a unit of ours
    /// in reach it strikes at the fitted chance and draws its target on the
    /// fitted weights; with none, a city of ours in reach is struck at the
    /// stock rate (the fit has no city model). A unit that struck nothing
    /// closes on us at the fitted chance and otherwise holds. There is no
    /// wounded retreat: the host's units at 25 hp or less that struck nothing
    /// stepped back on about one turn in five and held on two in five.
    #[inline(never)]
    fn act_as_host(&mut self, i: usize) {
        let me = self.s.units[i];
        let mut flooded = false;
        let n_tiles = self.b.tiles;
        let me_dist_base = me.tile as usize * n_tiles;
        let max_shoot_steps = me
            .mp
            .saturating_sub(1)
            .checked_div(self.cheapest_edge)
            .map_or(i32::MAX, i32::from);
        let (class, owner) = self.host_traits(i);
        let mut targets = std::mem::take(&mut self.host_targets);
        targets.clear();
        let mut edge = f32::MIN;
        let mut nearest_enemy: (u16, u8) = (NO_TILE, u8::MAX);
        if me.attacks > 0 {
            let me_shoots = me.shoots();
            let max_reach_dist = if me_shoots {
                if !me.fires_after_moving() {
                    i32::from(me.range)
                } else if max_shoot_steps < i32::MAX {
                    i32::from(me.range).saturating_add(max_shoot_steps)
                } else {
                    8
                }
            } else if me.has(F_MELEE) {
                if max_shoot_steps < i32::MAX {
                    max_shoot_steps.saturating_add(1)
                } else {
                    8
                }
            } else {
                0
            }
            .min(8);
            for e_idx in 0..self.active_enemies.len() {
                let j = self.active_enemies[e_idx] as usize;
                let other = self.s.units[j];
                if !other.alive() {
                    continue;
                }
                let distance = self.b.dist[me_dist_base + other.tile as usize];
                if distance < nearest_enemy.1 {
                    nearest_enemy = (other.tile, distance);
                }
                if i32::from(distance) > max_reach_dist || self.garrisoned(&other) {
                    continue;
                }
                let Some(stand) = self.host_stand(i, j, distance, max_shoot_steps, &mut flooded)
                else {
                    continue;
                };
                let (att, def) = if me_shoots {
                    self.ranged_strengths(i, j)
                } else {
                    self.melee_strengths(i, j)
                };
                edge = edge.max(att - def);
                targets.push(HostTarget {
                    unit: j as u16,
                    stand,
                    hp: other.hp,
                    att,
                    def,
                    shooter: other.shoots(),
                    distance,
                    still: stand == me.tile,
                });
            }
        } else {
            nearest_enemy = self.enemy_near_active(me.tile);
        }
        let situation = if targets.is_empty() {
            if let Some((stand, aim)) = self.host_city_blow(i, max_shoot_steps, &mut flooded) {
                if self.uniform(i) < self.w.enemy_aggression {
                    self.host_targets = targets;
                    self.play_line(i, Line { tile: stand, aim });
                    return;
                }
            }
            Situation::Gap(nearest_enemy.1)
        } else {
            let home = self.b.cities.iter().enumerate().any(|(c, city)| {
                self.s.city_side[c] == me.side && self.b.d(me.tile, city.tile) <= 1
            });
            let features = StrikeFeatures {
                class,
                owner,
                hp: me.hp,
                home,
                edge,
                targets: targets.len(),
                still: targets.iter().any(|t| t.still),
            };
            if self.uniform(i) < host_enemy::strike_probability(&features) {
                let picked = targets[self.host_pick(i, &targets)];
                self.host_targets = targets;
                self.play_line(
                    i,
                    Line {
                        tile: picked.stand,
                        aim: Aim::Unit(picked.unit),
                    },
                );
                return;
            }
            Situation::Declined
        };
        self.host_targets = targets;
        if self.uniform(i) >= host_enemy::advance_probability(me.hp, situation) {
            return;
        }
        // Close on us: the stock enemy's step toward the nearest unit of
        // ours or the city it holds.
        let near = nearest_enemy.0;
        if near == NO_TILE {
            return;
        }
        if !flooded {
            self.flood(i);
        }
        let goal = self.goal(me.side, near);
        let wanted = if me.shoots() { me.range as f32 } else { 1.0 };
        let goal_row = &self.b.dist[goal as usize * n_tiles..];
        let mut pick = me.tile;
        let mut pick_score = f32::MIN;
        for &(t, _) in &self.reach {
            let score =
                -(goal_row[t as usize] as f32 - wanted).abs() + self.b.defense[t as usize] * 0.05;
            if score > pick_score {
                pick_score = score;
                pick = t;
            }
        }
        if pick != me.tile {
            self.play_line(
                i,
                Line {
                    tile: pick,
                    aim: Aim::None,
                },
            );
        }
    }

    /// A garrison cannot be struck while its city stands: the blow lands on
    /// the city (`combat_forecast`, `do_attack`).
    #[inline]
    pub fn garrisoned(&self, unit: &Unit) -> bool {
        let c = self.b.city_at[unit.tile as usize];
        c != NO_CITY && self.s.city_side[c as usize] == unit.side && self.s.city_hp[c as usize] > 0
    }

    /// [`Board::march_on_objective`]: our side, not falling back, with a
    /// city to take.
    #[inline]
    fn marches_on(&self, side: u8, falling_back: bool) -> bool {
        self.b.march_on_objective
            && side == OURS
            && !falling_back
            && matches!(self.objective, Objective::Capture(_))
    }

    #[inline]
    fn city_pull(&self, c: usize, side: u8) -> f32 {
        match self.objective {
            Objective::Capture(city) if city as usize == c && side == OURS => 40.0,
            Objective::Hold(city) if city as usize == c && side == THEIRS => 40.0,
            _ => 10.0,
        }
    }

    fn goal(&self, side: u8, near: u16) -> u16 {
        match self.objective {
            Objective::Capture(c) if side == OURS => self.b.cities[c as usize].tile,
            Objective::Hold(c) if side == THEIRS => self.b.cities[c as usize].tile,
            _ => near,
        }
    }

    /// Start of a side's turn: `turn.rs`'s heal, fresh moves, fortify.
    #[inline(never)]
    pub fn begin_side(&mut self, side: u8) {
        let side_idx = side as usize;
        for u in &mut self.s.units {
            if !u.alive() || u.side != side {
                continue;
            }
            if !u.acted {
                if u.hp < 100 {
                    let heal = self.b.heal[u.tile as usize][side_idx] as i16;
                    u.hp = (u.hp + heal).min(100);
                }
                if u.fort < 2 {
                    u.fort += 1;
                }
            }
            u.mp = u.max_mp;
            u.attacks = u.max_attacks;
            u.acted = false;
        }
        let n_tiles = self.b.tiles;
        for c in 0..self.b.cities.len() {
            if self.s.city_side[c] != side {
                continue;
            }
            if self.s.city_hp[c] < 200 && !self.besieged(c) {
                self.s.city_hp[c] = (self.s.city_hp[c] + 20).min(200);
            }
            // A city with walls standing strikes the most wounded unit in
            // range: the host AI's and our own habit.
            let strike = self.b.cities[c].strike;
            if strike > 0.0 && self.s.city_wall[c] > 0 {
                let tile_row = &self.b.dist[self.b.cities[c].tile as usize * n_tiles..];
                let mut target = None;
                let mut lowest = i16::MAX;
                for j in 0..self.s.units.len() {
                    let other = &self.s.units[j];
                    if other.alive()
                        && other.side != side
                        && other.hp < lowest
                        && tile_row[other.tile as usize] <= 2
                    {
                        lowest = other.hp;
                        target = Some(j);
                    }
                }
                if let Some(j) = target {
                    let def = effective_strength(
                        self.b.melee_def[j * self.b.n + j]
                            + 3.0 * self.s.units[j].fort as f32
                            + self.b.defense[self.s.units[j].tile as usize],
                        self.s.units[j].hp as i32,
                    );
                    let dmg = self.damage(strike, def, j);
                    self.s.units[j].hp -= dmg;
                    if self.s.units[j].hp <= 0 {
                        self.kill(j);
                    }
                }
            }
        }
    }

    /// `district_under_siege`: every land neighbour held or covered.
    fn besieged(&self, c: usize) -> bool {
        let tile = self.b.cities[c].tile;
        let side = self.s.city_side[c];
        for n in self.b.nbrs[tile as usize] {
            if n == NO_TILE || !self.b.land[n as usize] {
                continue;
            }
            let at = self.s.occ[n as usize];
            let enemy_on = at != NO_UNIT && self.s.units[at as usize].side != side;
            if !enemy_on && !self.in_zoc_of_units(side, n) {
                return false;
            }
        }
        true
    }

    fn in_zoc_of_units(&self, side: u8, tile: u16) -> bool {
        self.b.nbrs[tile as usize].iter().any(|n| {
            *n != NO_TILE && {
                let at = self.s.occ[*n as usize];
                at != NO_UNIT && {
                    let other = &self.s.units[at as usize];
                    other.side != side && other.has(F_ZOC)
                }
            }
        })
    }

    /// One side's whole scripted turn: shooters first, then the line.
    pub fn side_turn(&mut self, side: u8, posture: Posture) {
        self.order.clear();
        self.order_melee.clear();
        self.active_enemies.clear();
        // Both groups occur in ascending unit index. Finish the lists before
        // acting so every unit is classified on the same state.
        for (i, unit) in self.s.units.iter().enumerate() {
            if !unit.alive() {
                continue;
            }
            if unit.side == side {
                if unit.shoots() {
                    self.order.push(i as u16);
                } else {
                    self.order_melee.push(i as u16);
                }
            } else {
                self.active_enemies.push(i as u16);
            }
        }
        self.order.extend_from_slice(&self.order_melee);
        for k in 0..self.order.len() {
            let i = self.order[k] as usize;
            self.act_with_active_enemies(i, posture);
        }
    }

    /// Order `plan` once for repeated rollouts of the same candidate turn.
    pub fn prepare_plan(&mut self, plan: &[(usize, Line)]) {
        self.plan_order.clear();
        self.plan_order.extend_from_slice(plan);
        if self.plan_order.len() > 1 {
            // Compare the immutable board's strongest matchup for each
            // unit. A reset changes the position but never this table.
            if self.melee_priority.is_empty() {
                self.melee_priority = self
                    .b
                    .melee_att
                    .chunks_exact(self.b.n)
                    .map(|row| row.iter().copied().fold(0.0f32, f32::max))
                    .collect();
            }
            // Stable ties keep the planner's input order.
            let priority = &self.melee_priority;
            self.plan_order
                .sort_by_shared(|a, b| priority[a.0].total_cmp(&priority[b.0]));
        }
    }

    fn play_prepared_plan(&mut self) {
        let ordered = std::mem::take(&mut self.plan_order);
        for pass in 0..3 {
            for &(i, line) in &ordered {
                let unit = self.s.units[i];
                let wanted = match pass {
                    0 => unit.shoots() && line.aim != Aim::None,
                    1 => !unit.shoots() && line.aim != Aim::None,
                    _ => line.aim == Aim::None,
                };
                if !wanted || !unit.alive() {
                    continue;
                }
                let played = self.play_line(i, line);
                if !played && pass < 2 {
                    // Its target fell to an earlier blow: a real turn
                    // re-plans here, so the rollout does too.
                    self.act(i, Posture::Press);
                }
            }
        }
        self.plan_order = ordered;
    }

    /// Our plan for this turn, in the order that gives each blow its best
    /// chance: shots first, then the melee, then everyone who only moves.
    #[cfg(test)]
    pub fn play_plan(&mut self, plan: &[(usize, Line)]) {
        self.prepare_plan(plan);
        self.play_prepared_plan();
    }

    /// Play `plan` this turn, then `horizon` rounds of reply and follow-up.
    #[cfg(test)]
    pub fn rollout(&mut self, plan: &[(usize, Line)], posture: Posture, horizon: u32) {
        self.prepare_plan(plan);
        self.rollout_prepared(posture, horizon);
    }

    /// Play the plan ordered by [`Self::prepare_plan`], then `horizon` rounds.
    pub fn rollout_prepared(&mut self, posture: Posture, horizon: u32) {
        self.round = 0;
        self.play_prepared_plan();
        self.enemy_worth_after_plan = self.enemy_worth();
        for round in 0..horizon {
            self.round = round + 1;
            self.begin_side(THEIRS);
            self.side_turn(THEIRS, Posture::Press);
            if round + 1 == horizon {
                break;
            }
            self.begin_side(OURS);
            self.side_turn(OURS, posture);
        }
    }

    /// Hammers on the board, from our side, at the end of a rollout.
    pub fn score(&self) -> f32 {
        let mut v = 0.0f32;
        for unit in &self.s.units {
            if !unit.alive() {
                continue;
            }
            let worth = self.worth(unit);
            if unit.side == OURS {
                v += worth * self.w.loss;
            } else {
                v -= worth;
            }
        }
        for (c, city) in self.b.cities.iter().enumerate() {
            let ours = self.s.city_side[c] == OURS;
            if ours {
                v += city.value;
            } else {
                // A city we have worn down is worth a share of having it.
                let worn = 1.0 - self.s.city_hp[c] as f32 / 200.0;
                v -= city.value * (1.0 - 0.25 * worn);
            }
        }
        v += self.w.tempo * (self.enemy_worth_at_start - self.enemy_worth_after_plan);
        match self.objective {
            Objective::Capture(c) if self.s.city_side[c as usize] == OURS => {
                let at = self.reached.unwrap_or(0) as i32;
                v += self.w.objective_bonus * self.w.haste.powi(at);
            }
            Objective::Capture(c) => {
                let c = c as usize;
                let city = &self.b.cities[c];
                let hp_gone = 1.0 - (self.s.city_hp[c] as f32 / 200.0).clamp(0.0, 1.0);
                let wall_gone = if city.wall_max > 0 {
                    1.0 - (self.s.city_wall[c] as f32 / city.wall_max as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                v += self.w.objective_bonus
                    * (self.w.siege_hp * hp_gone + self.w.siege_wall * wall_gone);
            }
            Objective::Hold(c) if self.s.city_side[c as usize] == OURS => {
                v += self.w.objective_bonus;
            }
            _ => {}
        }
        v
    }

    pub fn own_alive(&self) -> usize {
        self.s
            .units
            .iter()
            .filter(|u| u.alive() && u.side == OURS)
            .count()
    }

    pub fn enemy_alive(&self) -> usize {
        self.s
            .units
            .iter()
            .filter(|u| u.alive() && u.side == THEIRS)
            .count()
    }

    /// Whether the objective holds at the end of the rollout.
    pub fn objective_met(&self) -> bool {
        match self.objective {
            Objective::Field => self.enemy_alive() == 0,
            Objective::Capture(c) => self.s.city_side[c as usize] == OURS,
            Objective::Hold(c) => self.s.city_side[c as usize] == OURS,
        }
    }
}

#[cfg(test)]
mod rollout_tests;
