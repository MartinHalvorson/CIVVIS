//! The local battle as plain data, and the rules that play it forward.
//!
//! Nothing here knows about `Game`. `assault_forecast` reads every number
//! from the engine's own arithmetic once; from then on a turn costs
//! microseconds instead of a board clone.

use super::dice::{blow_scale, effective_strength, CombatRules};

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
    pub adjacent_shot: f32,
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
    pub zoc: bool,
}

/// Everything about a battle that does not change while it is fought.
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub combat: CombatRules,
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
    /// Heal per turn by tile and side for a soldier with supplies.
    pub heal: Vec<[u8; 2]>,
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
    fn healing(&self, unit: usize, tile: usize, side: usize) -> u8 {
        if self.supplied[unit] {
            self.heal[tile][side]
        } else {
            0
        }
    }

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

#[derive(Clone, Debug)]
pub struct State {
    pub units: Vec<Unit>,
    /// Tile → unit standing there, or `NO_UNIT`.
    pub occ: Vec<u16>,
    pub city_hp: Vec<i16>,
    pub city_wall: Vec<i16>,
    pub city_side: Vec<u8>,
    /// Per city, the `SUPPORT_*` bits of our support units beside it.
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

/// What the scripted players go by.
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    /// Enemy retreat threshold in rollouts.
    pub enemy_retreat_hp: i16,
    /// Our retreat threshold in rollouts.
    pub our_retreat_hp: i16,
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

/// The rollout engine: one state plus the scratch space to play it.
const TF_ZOC: u8 = 1;
const TF_ENEMY_OCC: u8 = 2;
const TF_FRIEND_OCC: u8 = 4;

#[derive(Clone, Copy, Default)]
struct SeenLeft {
    stamp: u32,
    left: u16,
    expanded_left: u16,
}

// The embedded planner plays many dice on a single, immutable siege
// board. On symmetric boards flood_cached reads occupancy and zones only
// through tile_flags. Match the whole array for the mover's side, plus the
// start, budget, movement class and ability to ignore zones. Keep the stop
// order too: a tie between firing stands goes to the first one discovered.
#[cfg(any(test, feature = "embedded-orders"))]
#[derive(Default)]
struct FloodEntry {
    key: (u16, u8, bool),
    flags: Vec<u8>,
    reach: Vec<(u16, u16)>,
    seen_left: Vec<SeenLeft>,
    stamp: u32,
}

#[cfg(any(test, feature = "embedded-orders"))]
#[derive(Default)]
struct FloodBucket {
    entries: Vec<FloodEntry>,
    next: usize,
}

pub struct Sim<'b> {
    b: &'b Board,
    pub s: State,
    w: Weights,
    seed: u64,
    /// The city our side is to take, if any.
    objective: Option<u8>,
    stamp: u32,
    seen_left: Vec<SeenLeft>,
    queue: Vec<u16>,
    reach: Vec<(u16, u16)>,
    #[cfg(any(test, feature = "embedded-orders"))]
    floods: Vec<FloodBucket>,
    order: Vec<u16>,
    /// The board's costs are immutable across resets. A hand-built
    /// board can have free edges, even though extracted boards do not.
    cheapest_edge: u16,
    /// Draws made by each unit so far: its own stream of dice.
    draws: Vec<u32>,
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
    pub fn new(b: &'b Board, s: &State, w: Weights, objective: Option<u8>) -> Self {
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
            objective,
            stamp: 0,
            seen_left: vec![SeenLeft::default(); b.tiles],
            queue: Vec::with_capacity(b.tiles),
            reach: Vec::with_capacity(b.tiles),
            // A radius-four siege uses 61 tiles. Skip large custom boards.
            #[cfg(any(test, feature = "embedded-orders"))]
            floods: if symmetric_nbrs && b.tiles <= 64 {
                (0..b.tiles).map(|_| FloodBucket::default()).collect()
            } else {
                Vec::new()
            },
            order: Vec::with_capacity(s.units.len()),
            cheapest_edge: b.edge.iter().copied().min().unwrap_or(IMPASSABLE),
            draws: vec![0; s.units.len()],
            tile_flags: vec![0; b.tiles],
            zoc_side: u8::MAX,
            symmetric_nbrs,
            enemy_tiles: Vec::with_capacity(s.units.len()),
            order_melee: Vec::with_capacity(s.units.len()),
            active_enemies: Vec::with_capacity(s.units.len()),
        }
    }

    /// Back to `s`, with `seed`'s dice.
    pub fn reset(&mut self, s: &State, seed: u64) {
        self.s.copy_from(s);
        self.seed = seed;
        self.zoc_side = u8::MAX;
        self.draws.fill(0);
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
    fn damage(&mut self, att: f32, def: f32, unit: usize) -> i16 {
        let rolled = blow_scale(att, def) * self.roll(unit);
        (rolled.round() as i32).clamp(1, 100) as i16
    }

    /// `damage_to_city`: a blow on a city runs to its whole health.
    #[inline]
    fn damage_to_city(&mut self, att: f32, def: f32, unit: usize) -> i16 {
        let rolled = blow_scale(att, def) * self.roll(unit);
        (rolled.round() as i32).clamp(1, crate::game::CITY_BLOW_CAP) as i16
    }

    /// `blow_on_a_city`: one roll for the city, one for its walls.
    fn blow_on_a_city(&mut self, att: f32, def: f32, unit: usize) -> (i16, i16) {
        let city = self.damage_to_city(att, def, unit);
        (city, self.damage_to_city(att, def, unit))
    }

    #[inline]
    fn adjacent_friends(&self, side: u8, tile: u16, exclude: usize) -> u32 {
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
        (
            effective_strength(att, a.hp as i32),
            effective_strength(def, d.hp as i32),
        )
    }

    /// `ranged_strike_strengths`, read from the model.
    pub fn ranged_strengths(&self, i: usize, j: usize) -> (f32, f32) {
        self.ranged_strengths_from(i, j, self.s.units[i].tile)
    }

    fn ranged_strengths_from(&self, i: usize, j: usize, stand: u16) -> (f32, f32) {
        let (a, d) = (self.s.units[i], self.s.units[j]);
        let n = self.b.n;
        let mut attack = self.b.ranged_att[i * n + j];
        if a.adjacent_shot != 0.0 && self.b.d(stand, d.tile) == 1 {
            attack += a.adjacent_shot;
        }
        (
            effective_strength(attack, a.hp as i32),
            effective_strength(
                self.b.ranged_def[i * n + j]
                    + self.b.combat.fortification(d.fort)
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
        let (out, back) = crate::game::settle_melee(
            i32::from(out),
            i32::from(self.s.units[j].hp),
            i32::from(back),
            i32::from(self.s.units[i].hp),
        );
        self.s.units[j].hp -= out as i16;
        self.s.units[i].hp -= back as i16;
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
    fn city_takes(&mut self, c: usize, blow: (i16, i16), wall_mult: f32, bypass: bool) {
        let (dmg, on_walls) = blow;
        let (wall, max) = (self.s.city_wall[c], self.b.cities[c].wall_max);
        if wall > 0 && max > 0 {
            let through = if bypass {
                dmg
            } else {
                crate::game::Game::city_damage_through_walls(dmg as i32, wall as i32, max as i32)
                    as i16
            };
            let hit = crate::game::Game::wall_loss(on_walls as i32, wall_mult as f64) as i16;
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
        self.zoc_side = u8::MAX;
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
            self.s.units[i].hp as i32,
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
            self.s.units[i].hp as i32,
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
            #[cfg(any(test, feature = "embedded-orders"))]
            if let Some(bucket) = self.floods.get(start as usize) {
                let key = (unit.mp, unit.class, ignores);
                if let Some(entry) = bucket
                    .entries
                    .iter()
                    .find(|e| e.key == key && e.flags == self.tile_flags)
                {
                    // Restore the complete stamped array together with its
                    // counter. No newer marks can survive into the next walk.
                    self.reach.clone_from(&entry.reach);
                    self.seen_left.clone_from(&entry.seen_left);
                    self.stamp = entry.stamp;
                    return;
                }
            }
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
        #[cfg(any(test, feature = "embedded-orders"))]
        if let Some(bucket) = self.floods.get_mut(start as usize) {
            // Replace the oldest result once this start has eight positions.
            const WAYS: usize = 8;
            if bucket.entries.len() < WAYS {
                bucket.entries.push(FloodEntry::default());
            }
            let entry = &mut bucket.entries[bucket.next];
            bucket.next = (bucket.next + 1) % WAYS;
            entry.key = (unit.mp, unit.class, ignores);
            entry.flags.clone_from(&self.tile_flags);
            entry.reach.clone_from(&self.reach);
            entry.seen_left.clone_from(&self.seen_left);
            entry.stamp = self.stamp;
        }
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
                        && (!me.fires_after_moving()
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
                    // A Tiger moving to fire needs the actual stand first.
                    if best.is_some() && (in_range || me.adjacent_shot == 0.0) {
                        let (att, def) = self.ranged_strengths(i, j);
                        let dealt = self.b.combat.mean_damage(att, def);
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
                        let (att, def) = self.ranged_strengths_from(i, j, stand);
                        let dealt = self.b.combat.mean_damage(att, def);
                        self.blow_value(i, dealt, 0.0, other.hp, other.value)
                    });
                    if v > best_value {
                        best_value = v;
                        best = Some((stand, Aim::Unit(j as u16)));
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
                        let v = self.blow_value(i, dealt, taken, other.hp, other.value);
                        if v <= best_value {
                            continue;
                        }
                        pre_v = Some(v);
                    }
                    // The cheapest stand beside the target, preferring cover.
                    let mut stand: Option<(u16, f32)> = None;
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
                    let dealt = self.b.combat.mean_city_damage(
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
                } else if me.has(F_MELEE) {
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
                let bonus =
                    self.b.healing(i, ti, side as usize) as f32 * 0.1 + self.b.defense[ti] * 0.1;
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

    /// A garrison cannot be struck while its city stands: the blow lands on
    /// the city (`combat_forecast`, `do_attack`).
    #[inline]
    pub fn garrisoned(&self, unit: &Unit) -> bool {
        let c = self.b.city_at[unit.tile as usize];
        c != NO_CITY && self.s.city_side[c as usize] == unit.side && self.s.city_hp[c as usize] > 0
    }

    #[inline]
    fn city_pull(&self, c: usize, side: u8) -> f32 {
        if side == OURS && self.objective == Some(c as u8) {
            40.0
        } else {
            10.0
        }
    }

    fn goal(&self, side: u8, near: u16) -> u16 {
        match self.objective {
            Some(c) if side == OURS => self.b.cities[c as usize].tile,
            _ => near,
        }
    }

    /// Start of a side's turn: `turn.rs`'s heal, fresh moves, fortify.
    #[inline(never)]
    pub fn begin_side(&mut self, side: u8) {
        let side_idx = side as usize;
        for (i, u) in self.s.units.iter_mut().enumerate() {
            if !u.alive() || u.side != side {
                continue;
            }
            if !u.acted {
                if u.hp < 100 {
                    let heal = i16::from(self.b.healing(i, u.tile as usize, side_idx));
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
                            + self.b.combat.fortification(self.s.units[j].fort)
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
    pub fn side_turn(&mut self, side: u8) {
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
            self.act_with_active_enemies(i);
        }
    }
}

#[cfg(test)]
mod rollout_tests;
