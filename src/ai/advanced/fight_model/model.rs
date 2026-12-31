//! The local battle as plain data, and the rules that play it forward.
//!
//! Nothing here knows about `Game`. `assault_forecast` reads every number
//! from the engine's own arithmetic once; from then on a turn costs
//! microseconds instead of a board clone.

use std::cell::OnceCell;

use super::dice::{blow_scale, effective_strength, CombatRules};

// Tiles, units, costs and distances are whole words, small as they are. The
// Steam mod plays these sieges in Lua, on a memory of words: there a field of
// one or two bytes has to be cut out of its word at each read, and put back
// into it at each write.
pub const NO_TILE: u32 = u32::MAX;
pub const NO_UNIT: u32 = u32::MAX;
pub const NO_CITY: u32 = u32::MAX;
/// Fixed-point movement: one movement point. Twelfths are exact for the
/// engine's 1, 1/2, 1/3 and 1/4 route costs.
pub const MP: u32 = 12;
pub const IMPASSABLE: u32 = u32::MAX;

pub const F_ZOC: u32 = 1;
pub const F_IGNORES_ZOC: u32 = 2;
pub const F_MELEE: u32 = 4;
pub const F_RANGED: u32 = 8;
pub const F_SIEGE: u32 = 16;
pub const F_MOVE_AND_FIRE: u32 = 32;
pub const F_CAPTURES: u32 = 64;
/// A melee or anti-cavalry unit: the class a Battering Ram or Siege Tower
/// beside a city works for (`Game::siege_support_effects`). Only
/// `assault_forecast` sets it.
pub const F_WALL_SUPPORTED: u32 = 128;
/// `State::city_support` bits: our Battering Ram, our Siege Tower beside
/// the city.
pub const SUPPORT_RAM: u8 = 1;
pub const SUPPORT_TOWER: u8 = 2;

pub const OURS: u32 = 0;
pub const THEIRS: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub tile: u32,
    pub hp: i32,
    pub mp: u32,
    pub max_mp: u32,
    pub value: f32,
    pub side: u32,
    pub flags: u32,
    pub range: u32,
    pub adjacent_shot: f32,
    pub class: u32,
    pub attacks: u8,
    pub max_attacks: u8,
    pub fort: u8,
    pub acted: bool,
}

impl Unit {
    #[inline]
    pub fn alive(&self) -> bool {
        self.hp > 0
    }
    #[inline]
    pub fn has(&self, flag: u32) -> bool {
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
    pub tile: u32,
    /// Melee and ranged defence before the city's own wound penalty.
    pub strength: f32,
    pub wall_max: i32,
    /// The city's own strike, zero when it has none.
    pub strike: f32,
    pub zoc: bool,
}

/// Everything about a battle that does not change while it is fought.
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub combat: CombatRules,
    pub tiles: usize,
    pub nbrs: Vec<[u32; 6]>,
    /// Bit `d`: the edge to `nbrs[tile][d]` crosses a river.
    pub river: Vec<u8>,
    pub defense: Vec<f32>,
    pub land: Vec<bool>,
    /// `tiles`×`tiles` hex distance.
    pub dist: Vec<u32>,
    /// `classes`×`tiles`×6 movement cost to enter each neighbour.
    pub edge: Vec<u32>,
    pub city_at: Vec<u32>,
    pub cities: Vec<CitySpec>,
    /// Heal per turn by tile and side for a soldier with supplies.
    pub heal: Vec<[u32; 2]>,
    /// A missing strategic resource blocks only the soldier that needs it.
    pub supplied: Vec<bool>,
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
    /// Our melee strike a walled city only once its walls are at or under
    /// this share of their pool, as the siege train's taker waits for the
    /// breach (`siege_train::MELEE_WALL_FRACTION`). Zero lets them swing at
    /// any wall.
    pub melee_breach_share: f32,
}

impl Board {
    #[inline]
    fn healing(&self, unit: usize, tile: usize, side: usize) -> u32 {
        if self.supplied[unit] {
            self.heal[tile][side]
        } else {
            0
        }
    }

    #[inline]
    pub fn d(&self, a: u32, b: u32) -> u32 {
        self.dist[a as usize * self.tiles + b as usize]
    }
    #[cfg(test)]
    #[inline]
    pub fn edge_cost(&self, class: u32, tile: u32, dir: usize) -> u32 {
        self.edge[(class as usize * self.tiles + tile as usize) * 6 + dir]
    }
    #[inline]
    pub fn crosses_river(&self, from: u32, to: u32) -> bool {
        self.nbrs[from as usize]
            .iter()
            .position(|n| *n == to)
            .is_some_and(|d| self.river[from as usize] & (1 << d) != 0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aim {
    None,
    Unit(u32),
    City(u32),
}

/// One unit's whole turn: where it ends, and what it strikes from there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    pub tile: u32,
    pub aim: Aim,
}

#[derive(Clone, Debug)]
pub struct State {
    pub units: Vec<Unit>,
    /// Tile → unit standing there, or `NO_UNIT`.
    pub occ: Vec<u32>,
    pub city_hp: Vec<i32>,
    pub city_wall: Vec<i32>,
    pub city_side: Vec<u32>,
    /// Per city, the `SUPPORT_*` bits of our support units beside it.
    pub city_support: Vec<u8>,
}

impl State {
    pub fn new(board: &Board, units: Vec<Unit>, cities: Vec<(i32, i32, u32)>) -> Self {
        let mut occ = vec![NO_UNIT; board.tiles];
        for (i, unit) in units.iter().enumerate() {
            if unit.alive() {
                occ[unit.tile as usize] = i as u32;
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

/// What the scripted players go by.
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    /// Enemy retreat threshold in rollouts.
    pub enemy_retreat_hp: i32,
    /// Our retreat threshold in rollouts.
    pub our_retreat_hp: i32,
    /// Chance a modelled enemy acts on a given round rather than standing.
    /// Below one because the real AI does not press every chance it has:
    /// over 115 live Deity games it struck well under half the units it
    /// could reach.
    pub enemy_aggression: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            enemy_retreat_hp: 25,
            our_retreat_hp: 30,
            enemy_aggression: 0.5,
        }
    }
}

const TF_ZOC: u32 = 1;
const TF_ENEMY_OCC: u32 = 2;
const TF_FRIEND_OCC: u32 = 4;
/// No side: the flags of no tile are up to date.
const NO_SIDE: u32 = u32::MAX;
/// Farther than any two tiles of a board.
const FAR: u32 = u8::MAX as u32;

/// One search of where a soldier can go ([`Sim::flood`]).
#[derive(Default)]
struct Search {
    /// Moves, movement class, and whether it ignores zones of control.
    key: (u32, u32, bool),
    /// Each tile it asked the flags of, with the answer. On the same answers
    /// it goes the same way, whatever has changed elsewhere.
    looked: Vec<(u32, u32)>,
    /// Every tile the soldier may stop on, its own first, in the order they
    /// were found: a tie between firing stands goes to the first.
    reach: Vec<u32>,
    /// By tile, a stamp and the moves left there. They are this search's
    /// where the stamp is `stamp`.
    seen_left: Vec<(u32, u32)>,
    stamp: u32,
}

impl Search {
    fn new(tiles: usize) -> Self {
        Self {
            looked: Vec::with_capacity(tiles),
            reach: Vec::with_capacity(tiles),
            seen_left: vec![(0, 0); tiles],
            ..Self::default()
        }
    }
}

/// The searches kept that start on one tile, by their place in
/// [`Sim::searches`]. The embedded planner plays many dice on one board, and
/// the same soldier stands on the same ground again and again.
#[derive(Clone, Default)]
struct Kept {
    places: Vec<usize>,
    /// The place to use next once there are [`Kept::WAYS`].
    next: usize,
}

impl Kept {
    const WAYS: usize = 8;
}

/// The rollout engine: one state plus the scratch space to play it.
pub struct Sim<'b> {
    b: &'b Board,
    pub s: State,
    w: Weights,
    seed: u64,
    /// The city our side is to take, if any.
    objective: Option<u32>,
    stamp: u32,
    queue: Vec<u32>,
    /// By tile, the moves the search under way last went on from it with.
    expanded: Vec<u32>,
    /// The first is for a search that is not kept.
    searches: Vec<Search>,
    /// The search in use, by its place in `searches`.
    search: usize,
    /// By the tile they start on. Empty where none are kept.
    kept: Vec<Kept>,
    /// See [`Self::near`].
    near: Vec<OnceCell<Vec<u32>>>,
    order: Vec<u32>,
    /// The board's costs are immutable across resets. A hand-built
    /// board can have free edges, even though extracted boards do not.
    cheapest_edge: u32,
    /// Draws made by each unit so far: its own stream of dice.
    draws: Vec<u32>,
    /// Per-tile occupancy + zone-of-control flags for `zoc_side` ([`NO_SIDE`] when stale).
    tile_flags: Vec<u32>,
    zoc_side: u32,
    /// True when `b.nbrs` is undirected (every real hex board), allowing O(enemies)
    /// ZOC cache fills instead of per-tile 6-neighbor scans during `flood`.
    symmetric_nbrs: bool,
    /// What a tile is worth to a soldier that retreats, besides its distance
    /// from the enemy: with supplies by side, and without.
    rest: [Vec<f32>; 3],
    most_rest: [f32; 3],
    /// What its cover is worth to one that advances.
    cover: Vec<f32>,
    most_cover: f32,
    /// Alive enemy tiles for retreat scoring, and how far each tile is from
    /// the nearest, where its stamp is `gap_stamp`.
    enemy_tiles: Vec<u32>,
    gaps: Vec<(u32, u32)>,
    gap_stamp: u32,
    /// An enemy has moved or died since `enemy_tiles` was listed.
    gaps_stale: bool,
    /// Scratch buffer for non-shooters during `side_turn` single-pass ordering.
    order_melee: Vec<u32>,
    /// Alive opposing unit indices populated at the start of `side_turn` (or
    /// fallback `act`), in ascending unit index order.
    active_enemies: Vec<u32>,
}

impl<'b> Sim<'b> {
    pub fn new(b: &'b Board, s: &State, w: Weights, objective: Option<u32>) -> Self {
        let symmetric_nbrs = (0..b.tiles).all(|t| {
            let here = t as u32;
            b.nbrs[t]
                .iter()
                .all(|&n| n == NO_TILE || b.nbrs[n as usize].contains(&here))
        });
        let rest = [OURS, THEIRS].map(|side| {
            (b.heal.iter().zip(&b.defense))
                .map(|(heal, defense)| heal[side as usize] as f32 * 0.1 + defense * 0.1)
                .collect::<Vec<f32>>()
        });
        let [ours, theirs] = rest;
        let rest = [ours, theirs, b.defense.iter().map(|d| d * 0.1).collect()];
        let cover: Vec<f32> = b.defense.iter().map(|d| d * 0.05).collect();
        let most = |of: &Vec<f32>| of.iter().copied().fold(0.0, f32::max);
        Self {
            b,
            s: s.clone(),
            w,
            seed: 0,
            objective,
            stamp: 0,
            queue: Vec::with_capacity(b.tiles),
            searches: vec![Search::new(b.tiles)],
            expanded: vec![u32::MAX; b.tiles],
            search: 0,
            // A radius-four siege uses 61 tiles. Skip large custom boards.
            kept: if cfg!(any(test, feature = "embedded-orders")) && symmetric_nbrs && b.tiles <= 64
            {
                vec![Kept::default(); b.tiles]
            } else {
                Vec::new()
            },
            near: vec![OnceCell::new(); b.tiles],
            order: Vec::with_capacity(s.units.len()),
            cheapest_edge: b.edge.iter().copied().min().unwrap_or(IMPASSABLE),
            draws: vec![0; s.units.len()],
            tile_flags: vec![0; b.tiles],
            zoc_side: NO_SIDE,
            symmetric_nbrs,
            most_rest: [most(&rest[0]), most(&rest[1]), most(&rest[2])],
            rest,
            most_cover: most(&cover),
            cover,
            enemy_tiles: Vec::with_capacity(s.units.len()),
            gaps: vec![(0, 0); b.tiles],
            gap_stamp: 0,
            gaps_stale: true,
            order_melee: Vec::with_capacity(s.units.len()),
            active_enemies: Vec::with_capacity(s.units.len()),
        }
    }

    /// Back to `s`, with `seed`'s dice.
    pub fn reset(&mut self, s: &State, seed: u64) {
        self.s.copy_from(s);
        self.seed = seed;
        self.zoc_side = NO_SIDE;
        self.gaps_stale = true;
        self.draws.fill(0);
    }

    /// The tiles by their distance from `from`, and by number where they are
    /// as near.
    pub fn near(&self, from: u32) -> &[u32] {
        let from = from as usize;
        self.near[from].get_or_init(|| {
            let tiles = self.b.tiles;
            let row = &self.b.dist[from * tiles..(from + 1) * tiles];
            let mut near = Vec::with_capacity(tiles);
            for away in 0..=row.iter().copied().max().unwrap_or(0) {
                near.extend(
                    (0u32..)
                        .zip(row)
                        .filter(|(_, d)| **d == away)
                        .map(|(t, _)| t),
                );
            }
            near
        })
    }

    /// One die per (unit, the unit's own draw count): a change to one unit
    /// leaves every other unit's rolls alone, so two variants compare on the
    /// same luck.
    #[inline]
    fn chance(&mut self, unit: usize) -> f32 {
        self.draws[unit] = self.draws[unit].wrapping_add(1);
        let key = self.seed ^ ((unit as u64) << 40) ^ (self.draws[unit] as u64 & 0xff_ffff);
        (mix(key) >> 40) as f32 / 16_777_216.0
    }

    /// One face of the game's die. Keep the draw even for a fixed blow.
    #[inline]
    fn roll(&mut self, unit: usize) -> f32 {
        let die = self.b.combat;
        die.low + (self.chance(unit) * die.faces as f32).floor()
    }

    #[inline]
    fn damage(&mut self, att: f32, def: f32, unit: usize) -> i32 {
        let rolled = blow_scale(att, def) * self.roll(unit);
        (rolled.round() as i32).clamp(1, 100)
    }

    /// `damage_to_city`: a blow on a city runs to its whole health.
    #[inline]
    fn damage_to_city(&mut self, att: f32, def: f32, unit: usize) -> i32 {
        let rolled = blow_scale(att, def) * self.roll(unit);
        (rolled.round() as i32).clamp(1, crate::game::CITY_BLOW_CAP)
    }

    /// `blow_on_a_city`: one roll for the city, one for its walls.
    fn blow_on_a_city(&mut self, att: f32, def: f32, unit: usize) -> (i32, i32) {
        let city = self.damage_to_city(att, def, unit);
        (city, self.damage_to_city(att, def, unit))
    }

    #[inline]
    fn adjacent_friends(&self, side: u32, tile: u32, exclude: usize) -> u32 {
        let mut count = 0;
        for n in &self.b.nbrs[tile as usize] {
            if *n == NO_TILE {
                continue;
            }
            let at = self.s.occ[*n as usize];
            if at != NO_UNIT && at as usize != exclude && self.s.units[at as usize].side == side {
                count += 1;
            }
        }
        count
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
            let mut flank_count = 0u32;
            let mut support_count = 0u32;
            for &nb in &self.b.nbrs[target_idx] {
                if nb == NO_TILE {
                    continue;
                }
                let at = self.s.occ[nb as usize];
                if at == NO_UNIT {
                    continue;
                }
                let at_idx = at as usize;
                let side = self.s.units[at_idx].side;
                if side == a_side && at_idx != i {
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
                flank_rate * self.adjacent_friends(a.side, target, i) as f32
            } else {
                0.0
            };
            let support = if support_rate != 0.0 {
                support_rate * self.adjacent_friends(d.side, target, j) as f32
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
            + self.b.combat.fortification(d.fort)
            + self.b.defense[target as usize]
            + support
            + river;
        (effective_strength(att, a.hp), effective_strength(def, d.hp))
    }

    /// `ranged_strike_strengths`, read from the model.
    pub fn ranged_strengths(&self, i: usize, j: usize) -> (f32, f32) {
        self.ranged_strengths_from(i, j, self.s.units[i].tile)
    }

    fn ranged_strengths_from(&self, i: usize, j: usize, stand: u32) -> (f32, f32) {
        let (a, d) = (self.s.units[i], self.s.units[j]);
        let n = self.b.n;
        let mut attack = self.b.ranged_att[i * n + j];
        if a.adjacent_shot != 0.0 && self.b.d(stand, d.tile) == 1 {
            attack += a.adjacent_shot;
        }
        (
            effective_strength(attack, a.hp),
            effective_strength(
                self.b.ranged_def[i * n + j]
                    + self.b.combat.fortification(d.fort)
                    + self.b.defense[d.tile as usize],
                d.hp,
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
        self.gaps_stale = true;
        if self.s.occ[tile] == j as u32 {
            self.s.occ[tile] = NO_UNIT;
        }
        if self.zoc_side != NO_SIDE {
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
                    self.zoc_side = NO_SIDE;
                }
            } else if self.s.occ[tile] == NO_UNIT {
                let city = self.b.city_at[tile];
                if city == NO_CITY || self.s.city_side[city as usize] == zoc_side {
                    self.tile_flags[tile] &= !TF_ENEMY_OCC;
                }
            }
        }
    }

    fn relocate(&mut self, i: usize, to: u32) {
        let unit = self.s.units[i];
        let from = unit.tile as usize;
        if self.s.occ[from] == i as u32 {
            self.s.occ[from] = NO_UNIT;
        }
        self.s.units[i].tile = to;
        let to_idx = to as usize;
        self.s.occ[to_idx] = i as u32;
        if self.zoc_side != NO_SIDE {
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
                    self.zoc_side = NO_SIDE;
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
        let (out, back) =
            crate::game::settle_melee(out, self.s.units[j].hp, back, self.s.units[i].hp);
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
    fn city_takes(&mut self, c: usize, blow: (i32, i32), wall_mult: f32, bypass: bool) {
        let (dmg, on_walls) = blow;
        let (wall, max) = (self.s.city_wall[c], self.b.cities[c].wall_max);
        if wall > 0 && max > 0 {
            let through = if bypass {
                dmg
            } else {
                crate::game::Game::city_damage_through_walls(dmg, wall, max)
            };
            let hit = crate::game::Game::wall_loss(on_walls, wall_mult as f64);
            self.s.city_wall[c] = (wall - hit).max(0);
            self.s.city_hp[c] -= through;
        } else {
            self.s.city_hp[c] -= dmg;
        }
    }

    fn capture(&mut self, i: usize, c: usize) {
        let side = self.s.units[i].side;
        self.s.city_side[c] = side;
        self.s.city_hp[c] = self.s.city_hp[c].max(1);
        self.zoc_side = NO_SIDE;
        self.relocate(i, self.b.cities[c].tile);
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
            self.s.units[i].hp,
        );
        let def = self.city_strength(c);
        let back = self.damage(def, att, i);
        let out = self.blow_on_a_city(att, def, i);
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
            self.s.units[i].hp,
        );
        let def = self.city_strength(c);
        let was = self.s.city_hp[c];
        let dmg = self.blow_on_a_city(att, def, i);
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
    fn in_zoc(&self, side: u32, tile: u32, ignores: bool) -> bool {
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
    fn ensure_tile_flags(&mut self, side: u32) {
        if self.zoc_side == side {
            return;
        }
        self.tile_flags.fill(0);
        for (idx, unit) in self.s.units.iter().enumerate() {
            if !unit.alive() {
                continue;
            }
            let tile = unit.tile as usize;
            if self.s.occ[tile] == idx as u32 {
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

    fn flood_cached<const CHECK_ZOC: bool>(&mut self, start: u32, mp: u32, edge_base: usize) {
        let n_tiles = self.b.tiles;
        let cheapest_edge = self.cheapest_edge;
        let max_expand_dist = mp.checked_div(cheapest_edge).unwrap_or(u32::MAX);
        let can_expand = max_expand_dist > 1;
        let stamp = self.stamp;
        let b = self.b;
        let nbrs_all = &b.nbrs[..n_tiles];
        let edge_all = &b.edge[edge_base * 6..(edge_base + n_tiles) * 6];
        let flags = &self.tile_flags[..n_tiles];
        let search = &mut self.searches[self.search];
        let seen_left = &mut search.seen_left[..n_tiles];
        let reach = &mut search.reach;
        let looked = &mut search.looked;
        let expanded = &mut self.expanded[..n_tiles];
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
                    looked.push((next, tf));
                    continue;
                }
                let kept = mp - cost;
                let sl = &mut seen_left[next_idx];
                let fresh = sl.0 != stamp;
                if !fresh && sl.1 >= kept {
                    continue;
                }
                if fresh {
                    looked.push((next, tf));
                    if tf & TF_FRIEND_OCC == 0 {
                        reach.push(next);
                    }
                }
                *sl = (stamp, kept);
            }
            return;
        }
        if max_expand_dist == 2 {
            // Every step from a ring-1 tile leaves `<= mp - 2*cheapest_edge < cheapest_edge`,
            // so no ring-1 tile with `< cheapest_edge` and no ring-2 tile can ever expand.
            let mut ring1 = [0u32; 6];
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
                    looked.push((next, tf));
                    continue;
                }
                let kept = mp - cost;
                let sl = &mut seen_left[next_idx];
                let fresh = sl.0 != stamp;
                if !fresh && sl.1 >= kept {
                    continue;
                }
                if fresh {
                    looked.push((next, tf));
                    if tf & TF_FRIEND_OCC == 0 {
                        reach.push(next);
                    }
                }
                if fresh {
                    expanded[next_idx] = u32::MAX;
                }
                *sl = (stamp, kept);
                if (!CHECK_ZOC || tf & TF_ZOC == 0) && kept >= cheapest_edge {
                    ring1[ring1_len] = next;
                    ring1_len += 1;
                }
            }
            for &tile in &ring1[..ring1_len] {
                let tile_idx = tile as usize;
                let have = seen_left[tile_idx].1;
                if expanded[tile_idx] == have && have != u32::MAX {
                    continue;
                }
                expanded[tile_idx] = have;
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
                        looked.push((next, tf));
                        continue;
                    }
                    let kept = have - cost;
                    let sl = &mut seen_left[next_idx];
                    let fresh = sl.0 != stamp;
                    if !fresh && sl.1 >= kept {
                        continue;
                    }
                    if fresh {
                        looked.push((next, tf));
                        if tf & TF_FRIEND_OCC == 0 {
                            reach.push(next);
                        }
                    }
                    *sl = (stamp, kept);
                }
            }
            return;
        }
        let start_dist_row = &b.dist[start as usize * n_tiles..(start as usize + 1) * n_tiles];
        let queue = &mut self.queue;
        queue.push(start);
        let mut head = 0;
        while head < queue.len() {
            let tile = queue[head];
            head += 1;
            let tile_idx = tile as usize;
            let have = seen_left[tile_idx].1;
            // Keep the queue position. Another route may improve a tile
            // before this visit, which can affect first-discovery order; skip
            // only duplicate pops whose budget was already expanded.
            if have < cheapest_edge || (expanded[tile_idx] == have && have != u32::MAX) {
                continue;
            }
            expanded[tile_idx] = have;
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
                    looked.push((next, tf));
                    continue;
                }
                let kept = have - cost;
                let sl = &mut seen_left[next_idx];
                let fresh = sl.0 != stamp;
                if !fresh && sl.1 >= kept {
                    continue;
                }
                if fresh {
                    looked.push((next, tf));
                    if tf & TF_FRIEND_OCC == 0 {
                        reach.push(next);
                    }
                }
                if fresh {
                    expanded[next_idx] = u32::MAX;
                }
                *sl = (stamp, kept);
                if (!CHECK_ZOC || tf & TF_ZOC == 0)
                    && (kept >= cheapest_edge || start_dist_row[next_idx] < max_expand_dist)
                {
                    queue.push(next);
                }
            }
        }
    }

    /// Search where this unit can go: every tile it may stop on, its own tile
    /// included, and the moves it keeps there. Stops at a zone of control but
    /// keeps the movement for the blow, as `approach_reach` does.
    #[inline(never)]
    fn flood(&mut self, i: usize) {
        let unit = self.s.units[i];
        let start = unit.tile;
        let ignores = unit.has(F_IGNORES_ZOC);
        let moves = unit.mp != 0 && unit.mp >= self.cheapest_edge;
        self.search = 0;
        if moves && self.symmetric_nbrs {
            self.ensure_tile_flags(unit.side);
            if !self.kept.is_empty() {
                let key = (unit.mp, unit.class, ignores);
                if self.searched_before(start as usize, key) {
                    return;
                }
                self.search = self.place_to_keep(start as usize);
                self.searches[self.search].key = key;
            }
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            // Marks of long ago would pass for new ones, and those of the
            // searches kept for old ones.
            for search in &mut self.searches {
                search.seen_left.fill((0, 0));
                search.stamp = 0;
            }
            self.stamp = 1;
        }
        let search = &mut self.searches[self.search];
        search.stamp = self.stamp;
        search.looked.clear();
        search.reach.clear();
        search.reach.push(start);
        search.seen_left[start as usize] = (self.stamp, unit.mp);
        self.expanded[start as usize] = u32::MAX;
        if !moves {
            return;
        }
        self.queue.clear();
        let n_tiles = self.b.tiles;
        let edge_base = unit.class as usize * n_tiles;
        if !self.symmetric_nbrs {
            self.flood_uncached(unit, edge_base);
        } else if ignores {
            self.flood_cached::<false>(start, unit.mp, edge_base);
        } else {
            self.flood_cached::<true>(start, unit.mp, edge_base);
        }
    }

    /// Whether this search was done before on the same ground. It is then the
    /// one in use.
    #[inline]
    fn searched_before(&mut self, start: usize, key: (u32, u32, bool)) -> bool {
        let flags = &self.tile_flags;
        let known = self.kept[start].places.iter().copied().find(|place| {
            let search = &self.searches[*place];
            search.key == key
                && search.stamp != 0
                && (search.looked.iter()).all(|&(t, was)| flags[t as usize] == was)
        });
        if let Some(place) = known {
            self.search = place;
        }
        known.is_some()
    }

    /// Where to keep a search from `start`: a new place, or that of the oldest.
    fn place_to_keep(&mut self, start: usize) -> usize {
        let kept = &mut self.kept[start];
        if kept.places.len() < Kept::WAYS {
            kept.places.push(self.searches.len());
            self.searches.push(Search::new(self.b.tiles));
        }
        let place = kept.places[kept.next];
        kept.next = (kept.next + 1) % Kept::WAYS;
        place
    }

    /// [`Self::flood_cached`] for a board where a step may have no way back.
    fn flood_uncached(&mut self, unit: Unit, edge_base: usize) {
        let ignores = unit.has(F_IGNORES_ZOC);
        let (start, side) = (unit.tile, unit.side);
        let n_tiles = self.b.tiles;
        let cheapest_edge = self.cheapest_edge;
        let max_expand_dist = unit.mp.checked_div(cheapest_edge).unwrap_or(u32::MAX);
        let stamp = self.stamp;
        let mut head = 0;
        let start_dist_row = &self.b.dist[start as usize * n_tiles..];
        self.queue.push(start);
        while head < self.queue.len() {
            let tile = self.queue[head];
            head += 1;
            let tile_idx = tile as usize;
            let have = self.searches[self.search].seen_left[tile_idx].1;
            if have < cheapest_edge || (self.expanded[tile_idx] == have && have != u32::MAX) {
                continue;
            }
            self.expanded[tile_idx] = have;
            if !ignores && tile != start && self.in_zoc(side, tile, false) {
                continue;
            }
            let max_cost = have.min(IMPASSABLE - 1);
            let nbrs = self.b.nbrs[tile as usize];
            let costs = &self.b.edge[(edge_base + tile as usize) * 6..][..6];
            let search = &mut self.searches[self.search];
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
                let sl = &mut search.seen_left[next_idx];
                let fresh = sl.0 != stamp;
                if !fresh && sl.1 >= kept {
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
                if fresh {
                    if at == NO_UNIT {
                        search.reach.push(next);
                    }
                    self.expanded[next_idx] = u32::MAX;
                }
                *sl = (stamp, kept);
                let leaf_by_dist =
                    kept < cheapest_edge && start_dist_row[next_idx] >= max_expand_dist;
                if !leaf_by_dist {
                    self.queue.push(next);
                }
            }
        }
    }

    /// The moves the last search leaves on `tile`, if it gets there.
    #[inline]
    fn reachable_with(&self, tile: u32) -> Option<u32> {
        let search = &self.searches[self.search];
        let (stamp, left) = search.seen_left[tile as usize];
        (stamp == search.stamp).then_some(left)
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
    fn blow_value(&self, i: usize, dealt: f32, taken: f32, hp: i32, target_value: f32) -> f32 {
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

    /// Whether [`Self::blow_value`] is sure to be no more than `best`: the
    /// same sum in double precision, wrong by less than a millionth of the two
    /// values. The Steam mod has to round every step in single precision by
    /// hand, and most blows a unit weighs are far from its best.
    fn falls_short(
        &self,
        i: usize,
        (dealt, taken): (f32, f32),
        hp: i32,
        target_value: f32,
        best: f32,
    ) -> bool {
        const KILL: f64 = 0.8_f32 as f64;
        let me = &self.s.units[i];
        let (hp, my_hp) = (f64::from(hp), f64::from(me.hp));
        let (dealt, taken) = (f64::from(dealt), f64::from(taken));
        let (target_value, my_value) = (f64::from(target_value), f64::from(me.value));
        let killed = dealt >= hp;
        let gain = if killed {
            hp / 100.0 + KILL
        } else {
            dealt / 100.0
        };
        let loss = if taken < my_hp {
            taken / 100.0
        } else if killed {
            my_hp / 100.0
        } else {
            my_hp / 100.0 + KILL
        };
        let margin = (target_value.abs() + my_value.abs()) * 2e-6;
        gain * target_value - loss * my_value + margin <= f64::from(best)
    }

    fn enemy_near_active(&self, tile: u32) -> (u32, u32) {
        let mut best = (NO_TILE, FAR);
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

    /// The scripted player's turn for one unit, assuming `self.active_enemies`
    /// already holds all alive opposing units in ascending unit index order.
    #[inline(never)]
    fn act_with_active_enemies(&mut self, i: usize) {
        let me = self.s.units[i];
        if !me.alive() || me.mp == 0 {
            return;
        }
        // The scripted enemy sometimes stands. Its flood and target
        // comparisons use mean damage and consume no draws. This is the
        // same first roll even when there is nothing in reach.
        if me.side == THEIRS
            && self.w.enemy_aggression < 1.0
            && self.chance(i) >= self.w.enemy_aggression
        {
            return;
        }
        let side = me.side;
        let retreat_hp = if side == OURS {
            self.w.our_retreat_hp
        } else {
            self.w.enemy_retreat_hp
        };
        let mut low = me.hp <= retreat_hp;
        // Something it could hit stands in reach, whatever the trade.
        let mut contact = false;
        // Flood lazily only when a strike check actually inspects `reach` /
        // `reachable_with`, or when the unit falls through to movement. This
        // skips the flood altogether for shooters that strike in place and
        // for defending units with no enemy on the board yet.
        let mut flooded = false;
        // The best blow within reach. An even trade is a blow worth striking:
        // whoever hits first leaves the other weaker for its answer, and a
        // scripted line that refuses even trades never closes at all.
        let mut best_value = -12.0f32;
        let mut best: Option<(u32, Aim)> = None;
        let mut nearest_enemy: (u32, u32) = (NO_TILE, FAR);
        let n_tiles = self.b.tiles;
        let me_dist_base = me.tile as usize * n_tiles;
        let max_shoot_steps = me
            .mp
            .saturating_sub(1)
            .checked_div(self.cheapest_edge)
            .map_or(i32::MAX, |steps| steps as i32);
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
                        && (!me.fires_after_moving()
                            || (max_shoot_steps < i32::MAX
                                && range as i32 > me.range as i32 + max_shoot_steps))
                    {
                        continue;
                    }
                    // When a strike has already beaten `best_value`, `contact`
                    // no longer affects retreat fallback (`best.is_none()` is
                    // false), so price the blow before flooding or scanning
                    // its reach for a firing stand.
                    let mut pre_v: Option<f32> = None;
                    // A Tiger moving to fire needs the actual stand first.
                    if best.is_some() && (in_range || me.adjacent_shot == 0.0) {
                        let (att, def) = self.ranged_strengths(i, j);
                        let dealt = self.b.combat.mean_damage(att, def);
                        let blow = (dealt, 0.0);
                        if self.falls_short(i, blow, other.hp, other.value, best_value) {
                            continue;
                        }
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
                        let mut best_stand: Option<(u32, u32)> = None;
                        let mut best_d = FAR;
                        let search = &self.searches[self.search];
                        for &t in search.reach.get(1..).unwrap_or(&[]) {
                            let at = t as usize;
                            let d = me_row[at];
                            if d < best_d && other_row[at] <= me_range && search.seen_left[at].1 > 0
                            {
                                best_d = d;
                                best_stand = Some((t, d));
                                if d <= 1 {
                                    break;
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
                        let (att, def) = self.ranged_strengths_from(i, j, stand);
                        let dealt = self.b.combat.mean_damage(att, def);
                        self.blow_value(i, dealt, 0.0, other.hp, other.value)
                    });
                    if v > best_value {
                        best_value = v;
                        best = Some((stand, Aim::Unit(j as u32)));
                    }
                } else if me.has(F_MELEE) {
                    if max_shoot_steps < i32::MAX
                        && range as i32 > max_shoot_steps.saturating_add(1)
                    {
                        continue;
                    }
                    let mut pre_v: Option<f32> = None;
                    if best.is_some() {
                        let (att, def) = self.melee_strengths(i, j);
                        let dealt = self.b.combat.mean_damage(att, def);
                        let taken = self.b.combat.mean_damage(def, att);
                        let blow = (dealt, taken);
                        if self.falls_short(i, blow, other.hp, other.value, best_value) {
                            continue;
                        }
                        let v = self.blow_value(i, dealt, taken, other.hp, other.value);
                        if v <= best_value {
                            continue;
                        }
                        pre_v = Some(v);
                    }
                    // The cheapest stand beside the target, preferring cover.
                    let mut stand: Option<(u32, f32)> = None;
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
                    let Some((stand, _)) = stand else {
                        continue;
                    };
                    contact = true;
                    let v = pre_v.unwrap_or_else(|| {
                        let (att, def) = self.melee_strengths(i, j);
                        let dealt = self.b.combat.mean_damage(att, def);
                        let taken = self.b.combat.mean_damage(def, att);
                        self.blow_value(i, dealt, taken, other.hp, other.value)
                    });
                    if v > best_value {
                        best_value = v;
                        best = Some((stand, Aim::Unit(j as u32)));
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
                    let dealt = self.b.combat.mean_city_damage(
                        effective_strength(self.b.city_ranged[i * self.b.cities.len() + c], me.hp),
                        self.city_strength(c),
                    );
                    let v = dealt * 0.6 + self.city_pull(c, side);
                    if v > best_value {
                        best_value = v;
                        best = Some((me.tile, Aim::City(c as u32)));
                    }
                } else if me.has(F_MELEE) {
                    if range > 3
                        || (max_shoot_steps < i32::MAX
                            && range as i32 > max_shoot_steps.saturating_add(1))
                    {
                        continue;
                    }
                    if self.b.melee_breach_share > 0.0
                        && side == OURS
                        && self.s.city_wall[c] as f32
                            > self.b.melee_breach_share * self.b.cities[c].wall_max as f32
                        && self.wall_support(i, c) == (false, false)
                    {
                        continue;
                    }
                    let city_str = self.city_strength(c);
                    let me_city_att =
                        effective_strength(self.b.city_melee[i * self.b.cities.len() + c], me.hp);
                    let taken = self.b.combat.mean_damage(city_str, me_city_att);
                    if self.s.city_wall[c] > 0
                        && self.s.city_hp[c] > 30
                        && taken * 2.0 > me.hp as f32
                    {
                        continue;
                    }
                    let dealt = self.b.combat.mean_city_damage(me_city_att, city_str);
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
                    best = Some((stand, Aim::City(c as u32)));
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
        if best.is_none() && contact {
            low = true;
        }
        // Nothing to strike: move.
        let near = if me.attacks > 0 {
            nearest_enemy.0
        } else {
            self.enemy_near_active(me.tile).0
        };
        if near == NO_TILE && (low || side != OURS || self.objective.is_none()) {
            return;
        }
        if !flooded {
            self.flood(i);
        }
        let goal = if low { NO_TILE } else { self.goal(side, near) };
        let mut pick = me.tile;
        let mut pick_score = f32::MIN;
        if low {
            if self.gaps_stale {
                self.enemy_tiles.clear();
                for &j in &self.active_enemies {
                    let other = &self.s.units[j as usize];
                    if other.alive() {
                        self.enemy_tiles.push(other.tile);
                    }
                }
                self.gap_stamp += 1;
                self.gaps_stale = false;
            }
            let tiles = self.b.tiles;
            let kind = if self.b.supplied[i] { side as usize } else { 2 };
            let (rest, most_rest) = (&self.rest[kind], self.most_rest[kind]);
            // A tile this near the enemy scores no more than the pick, however
            // well one rests there.
            let mut too_near = -1i32;
            for &t in &self.searches[self.search].reach {
                let ti = t as usize;
                let gap = &mut self.gaps[ti];
                if gap.0 != self.gap_stamp {
                    let row = &self.b.dist[ti * tiles..(ti + 1) * tiles];
                    let nearest = (self.enemy_tiles.iter()).map(|et| row[*et as usize]);
                    *gap = (self.gap_stamp, nearest.fold(FAR, u32::min));
                }
                let gap = gap.1;
                if gap as i32 <= too_near {
                    continue;
                }
                let score = gap as f32 * 3.0 + rest[ti];
                if score > pick_score {
                    pick_score = score;
                    pick = t;
                    too_near = ((pick_score - most_rest) / 3.0 - 0.001).floor() as i32;
                }
            }
        } else {
            let wanted = if me.shoots() { me.range } else { 1 };
            let goal_row = &self.b.dist[goal as usize * self.b.tiles..];
            // A tile this far from where it wants to be scores no more than
            // the pick, however good its cover.
            let mut too_far = u32::MAX;
            for &t in &self.searches[self.search].reach {
                let off = goal_row[t as usize].abs_diff(wanted);
                if off >= too_far {
                    continue;
                }
                let score = -(off as f32) + self.cover[t as usize];
                if score > pick_score {
                    pick_score = score;
                    pick = t;
                    too_far = (self.most_cover - pick_score + 0.001).ceil() as u32;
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

    /// A garrison cannot be struck while its city stands: the blow lands on
    /// the city (`combat_forecast`, `do_attack`).
    #[inline]
    pub fn garrisoned(&self, unit: &Unit) -> bool {
        let c = self.b.city_at[unit.tile as usize];
        c != NO_CITY && self.s.city_side[c as usize] == unit.side && self.s.city_hp[c as usize] > 0
    }

    #[inline]
    fn city_pull(&self, c: usize, side: u32) -> f32 {
        if side == OURS && self.objective == Some(c as u32) {
            40.0
        } else {
            10.0
        }
    }

    fn goal(&self, side: u32, near: u32) -> u32 {
        match self.objective {
            Some(c) if side == OURS => self.b.cities[c as usize].tile,
            _ => near,
        }
    }

    /// Start of a side's turn: `turn.rs`'s heal, fresh moves, fortify.
    #[inline(never)]
    pub fn begin_side(&mut self, side: u32) {
        let side_idx = side as usize;
        for (i, u) in self.s.units.iter_mut().enumerate() {
            if !u.alive() || u.side != side {
                continue;
            }
            if !u.acted {
                if u.hp < 100 {
                    let heal = self.b.healing(i, u.tile as usize, side_idx) as i32;
                    u.hp = (u.hp + heal).min(100);
                }
                if u.fort < self.b.combat.fort_limit {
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
                let mut lowest = i32::MAX;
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
                            + self.b.combat.fortification(self.s.units[j].fort)
                            + self.b.defense[self.s.units[j].tile as usize],
                        self.s.units[j].hp,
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

    fn in_zoc_of_units(&self, side: u32, tile: u32) -> bool {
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
    pub fn side_turn(&mut self, side: u32) {
        self.gaps_stale = true;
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
                    self.order.push(i as u32);
                } else {
                    self.order_melee.push(i as u32);
                }
            } else {
                self.active_enemies.push(i as u32);
            }
        }
        self.order.extend_from_slice(&self.order_melee);
        for k in 0..self.order.len() {
            let i = self.order[k] as usize;
            self.act_with_active_enemies(i);
        }
    }
}

#[cfg(test)]
mod rollout_tests;
