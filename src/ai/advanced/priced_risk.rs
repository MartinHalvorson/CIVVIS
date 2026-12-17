//! `risk-is-priced`: one survival reading for every pathed move, a price for
//! the unit in hammers, and an allowance of risk bought by what the unit is
//! for.
//!
//! **Verdict (2026-11-12, PR #5196): opt-in, not to be armed on an
//! out-teched seat.** On the Emperor world shape it loses fewer units and no
//! more cities (-3.06 ± 1.01 combat units lost a world, cities lost
//! -0.50 ± 0.39, 16 paired worlds). On the out-teched Immortal shape it loses
//! more units and takes fewer cities (+6.12 ± 2.35 combat units lost,
//! cities taken -0.44 ± 0.22). A refusal protects the unit refused: on
//! identical boards, 8 of 13 units that walked onto the refused tile died
//! within two turns, 3 of 13 when refused. The world still reads worse; the
//! ablation by allowance class (`priced_risk::ablation`, `driver_tests`)
//! puts the harm in the engaged classes (hold-back, fight, hold), not the
//! march class. The reading, the price and the journal are the service;
//! this gene is its consumer.
//!
//! **Why.** 62 live Deity games of 2026-11-12 lost 1,295 of our units; 63% of
//! those killed defending were at 50+ hp when the fight began, and Warriors,
//! Archers, Scouts and Heavy Chariots were 48% of the losses. An earlier
//! census of 765 losses found 580 dead to one hit, typically a healthy,
//! out-teched unit that had moved next to a visible stronger enemy (the killer
//! was visible at our turn end 77% of the time). Survival was seven separate
//! rules that disagree and are not all honoured by every mover, and the two
//! unit-level vetoes failed both ways when measured: `guns-stay-out-of-reach-2`
//! (no step where one upper-roll blow kills, every land unit) read negative on
//! every line of 12 paired games because home defenders must close on their
//! attackers, and `siege-post-yields-to-one-blow` cut captures because a siege
//! needs shooters on the ring. A veto per unit cannot tell those cases from a
//! Warrior marching past a Line Infantry; the mission can.
//!
//! **The reading** ([`death_chance`]). The chance a unit standing on a tile is
//! dead before our next turn. Every visible at-war hostile whose strike reach
//! covers the tile (the battle planner's `strike-reach` flood, one move plus a
//! blow, zone of control included) hits it with the host AI's own fitted odds
//! (`battle_solver::host_enemy`, #5197: 17,669 live Deity unit-turns): the
//! chance it strikes at all (`strike_probability`, read on its class, owner,
//! health, home, best strength edge, targets in reach and whether one is in
//! reach without moving) times the chance it picks this unit among ours in its
//! reach (`target_utility`, a conditional logit that prefers the unit in front
//! of it). A walled enemy City Center or Encampment within two tiles strikes
//! at [`CITY_STRIKE_P`], shared over our units within two of it. Each source
//! is independent; the damage is the engine's exact roll distribution with the
//! wound penalty compounding inside the volley (`battle_solver::dice`), and a
//! known hazard (fire, fallout) lands first at its planning damage. The pairs
//! are the field's own (`DangerField::blow_pairs_at_hp`). Read once a frame
//! per (unit, tile) over every tile the unit can reach this turn, each blow
//! kept with its source and its chance, so a hostile killed or a city taken
//! later in the frame stops counting and a unit wounded since is re-read at
//! its health. The target shares are the frame's: our other units are read
//! where they stood when it was read.
//!
//! **The price** ([`unit_price`]): production cost times the hp share, plus
//! [`PROMOTION_PREMIUM`] of the cost per promotion, times
//! [`OBSOLETE_PRICE_SHARE`] when the unit's strength is
//! [`OBSOLETE_STRENGTH_GAP`] or more under the strongest visible hostile's.
//!
//! **The allowance** ([`Mission`]): what the unit is for this frame, read from
//! its Objective Board row when the board holds it and from the shipped force
//! group otherwise. A Defend or Relieve member, an active siege post (the
//! siege train's, or an engaged group's unit within [`ASSAULT_RING_RADIUS`]
//! of the enemy city it is aimed at), or any unit within
//! [`HOME_RELIEF_RADIUS`] of a city of ours with a visible hostile at it, may
//! buy up to [`HOLD_ALLOWANCE`]; a Destroy, Escort or engaged unit
//! [`FIGHT_ALLOWANCE`];
//! marching, staging, mustering or held-back, Reserve, Deter, Recon, ClearCamp,
//! healing and exploring units [`MARCH_ALLOWANCE`]; a scout
//! [`SCOUT_ALLOWANCE`].
//!
//! **The rule.** A move whose death chance exceeds the allowance is refused
//! unless it lowers the unit's current death chance. Among allowed moves the
//! one-ply movers subtract `death chance x price` from each tile's score, in
//! the mover's own units: the mover charges `mv_threat x caution` for each hit
//! point of expected damage, so a death is charged as the price's worth of
//! the unit's own hit points (`price / (cost / 100)`). A siege gun standing
//! over its allowance steps to the nearest tile within it.
//!
//! **Where.** `BasicAi::path_step_allowed` (every pathed step and walk),
//! `tactical_step` and `coordinated_tactical_step` (filter and score), the
//! campaign staging and wartime reinforcement walks (their raw final step).
//! Units the battle planner or the battle solver ordered this turn are left
//! alone, and `guns-stay-out-of-reach` v1/v2/v3 do not mark a unit this
//! frame reads (no double veto). Every refusal writes one
//! journal line naming the unit, the tile, the death chance and the
//! allowance. Off by default; nothing is read or written with the gene off.

use std::sync::Arc;

use super::battle_planner::{wounded_penalty, BlowPair, DangerField, STRUCTURE_SOURCE};
use super::battle_solver::dice::VolleyDist;
use super::battle_solver::host_enemy::{
    strike_probability, target_utility, HostClass, Owner, StrikeFeatures, TargetFeatures,
};
use super::objective_board::ObjectiveKey;
use super::{AdvancedAi, ForcePosture, ForceRole, StrategicPlan};
use crate::ai::{BasicAi, UnitDoctrine};
use crate::game::{expected_damage, Game};
use crate::think;
use crate::Pos;

/// The chance a walled City Center or Encampment strikes one of our units
/// within two tiles, before it is shared over them. The host fit (#5197) reads
/// units, not cities; its units' no-move strike rate (0.43) stands in.
pub(crate) const CITY_STRIKE_P: f64 = 0.43;
/// A Defend or Relieve member, an active siege post, or a unit standing by a
/// contested city of ours.
pub(crate) const HOLD_ALLOWANCE: f64 = 0.6;
/// A Destroy or Escort member, or a unit whose group is engaged.
pub(crate) const FIGHT_ALLOWANCE: f64 = 0.3;
/// Marching, staging, mustering, Reserve, Deter, Recon, ClearCamp, healing
/// and exploring units.
pub(crate) const MARCH_ALLOWANCE: f64 = 0.1;
/// A scout (the recon line without a ranged attack).
pub(crate) const SCOUT_ALLOWANCE: f64 = 0.05;
/// A promotion's worth, as a share of the unit's production cost.
pub(crate) const PROMOTION_PREMIUM: f64 = 0.25;
/// Strength under the strongest visible hostile's at which a unit is
/// obsolete.
pub(crate) const OBSOLETE_STRENGTH_GAP: f64 = 15.0;
/// What an obsolete unit is worth, as a share of its price.
pub(crate) const OBSOLETE_PRICE_SHARE: f64 = 0.4;
/// Under this health a fighting unit is healing: [`MARCH_ALLOWANCE`].
pub(crate) const HEALING_HP: i32 = 50;
/// A city of ours is contested when a visible at-war hostile stands within
/// this of it, and a unit within this of a contested city is defending it.
pub(crate) const HOME_THREAT_RADIUS: i32 = 3;
/// A unit beyond [`HOME_THREAT_RADIUS`] and within this of a contested city
/// of ours is relieving it: `THREAT_RELIEF_RADIUS`, inside which the shipped
/// layer counts a group part of the defence rather than a column marching.
pub(crate) const HOME_RELIEF_RADIUS: i32 = super::THREAT_RELIEF_RADIUS;
/// A unit of an engaged group within this of the enemy city its group is
/// aimed at is on the assault ring: an active siege post without the train.
pub(crate) const ASSAULT_RING_RADIUS: i32 = 3;
/// The city id under the structure tags (`STRUCTURE_SOURCE` and the
/// Encampment bit below it); city ids stay below both.
const CITY_ID_MASK: u32 = (1 << 30) - 1;

/// What a unit is for this frame, which sets how much risk it may buy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mission {
    Defend,
    Relieve,
    SiegePost,
    Destroy,
    Escort,
    Engaged,
    Staging,
    Muster,
    March,
    Reserve,
    Deter,
    Recon,
    ClearCamp,
    Healing,
    Scout,
}

impl Mission {
    pub(crate) fn allowance(self) -> f64 {
        match self {
            Mission::Defend | Mission::Relieve | Mission::SiegePost => HOLD_ALLOWANCE,
            Mission::Destroy | Mission::Escort | Mission::Engaged => FIGHT_ALLOWANCE,
            Mission::Staging
            | Mission::Muster
            | Mission::March
            | Mission::Reserve
            | Mission::Deter
            | Mission::Recon
            | Mission::ClearCamp
            | Mission::Healing => MARCH_ALLOWANCE,
            Mission::Scout => SCOUT_ALLOWANCE,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Mission::Defend => "defend",
            Mission::Relieve => "relieve",
            Mission::SiegePost => "siege post",
            Mission::Destroy => "destroy",
            Mission::Escort => "escort",
            Mission::Engaged => "engaged",
            Mission::Staging => "staging",
            Mission::Muster => "muster",
            Mission::March => "march",
            Mission::Reserve => "reserve",
            Mission::Deter => "deter",
            Mission::Recon => "recon",
            Mission::ClearCamp => "clear camp",
            Mission::Healing => "healing",
            Mission::Scout => "scout",
        }
    }
}

/// Test-only ablation of the allowance classes (`driver_tests`): a class left
/// out of the thread's mask is not read at all, as with the gene off. Every
/// class is read outside tests and by default.
#[cfg(test)]
pub(crate) mod ablation {
    use super::Mission;
    use std::cell::Cell;

    pub(crate) const SCOUT: u8 = 1;
    pub(crate) const HEALING: u8 = 1 << 1;
    /// Staging, mustering or held back, Reserve, Deter: not yet engaged.
    pub(crate) const HOLD_BACK: u8 = 1 << 2;
    /// Marching or reinforcing (Advance, alone), Recon, ClearCamp.
    pub(crate) const MARCH: u8 = 1 << 3;
    /// Engaged, Destroy, Escort.
    pub(crate) const FIGHT: u8 = 1 << 4;
    /// Defend, Relieve, siege posts.
    pub(crate) const HOLD: u8 = 1 << 5;
    pub(crate) const ALL: u8 = SCOUT | HEALING | HOLD_BACK | MARCH | FIGHT | HOLD;

    thread_local! {
        static CLASSES: Cell<u8> = const { Cell::new(ALL) };
    }

    /// Read only these classes on this thread from now on.
    pub(crate) fn set(classes: u8) {
        CLASSES.with(|mask| mask.set(classes));
    }

    pub(crate) fn class(mission: Mission) -> u8 {
        match mission {
            Mission::Scout => SCOUT,
            Mission::Healing => HEALING,
            Mission::Staging | Mission::Muster | Mission::Reserve | Mission::Deter => HOLD_BACK,
            Mission::March | Mission::Recon | Mission::ClearCamp => MARCH,
            Mission::Engaged | Mission::Destroy | Mission::Escort => FIGHT,
            Mission::Defend | Mission::Relieve | Mission::SiegePost => HOLD,
        }
    }

    pub(crate) fn reads(mission: Mission) -> bool {
        CLASSES.with(|mask| mask.get() & class(mission) != 0)
    }
}

/// Whether the frame reads a unit on this mission: always, outside the
/// test-only ablation.
fn class_is_read(mission: Mission) -> bool {
    #[cfg(test)]
    {
        ablation::reads(mission)
    }
    #[cfg(not(test))]
    {
        let _ = mission;
        true
    }
}

/// Who a blow comes from, so a source gone from the board stops counting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Unit(u32),
    City(u32),
}

impl Source {
    fn stands(self, g: &Game, owner: usize) -> bool {
        match self {
            Source::Unit(id) => g.units.get(&id).is_some_and(|unit| unit.owner != owner),
            Source::City(cid) => g
                .cities
                .get(&cid)
                .is_some_and(|city| city.owner != owner && g.is_at_war(owner, city.owner)),
        }
    }
}

/// One blow on one tile: its source, the striker's strength, our unit's
/// defence before its own wound penalty (re-read at its health by the dice),
/// and the chance this source lands it on this unit here.
#[derive(Clone, Copy, Debug)]
struct Blow {
    source: Source,
    att: f32,
    def_base: f32,
    p: f64,
}

/// One tile's reading for one unit.
#[derive(Clone, Debug)]
struct TileRisk {
    hazard: f64,
    blows: Vec<Blow>,
    /// The death chance at the health the frame was read at, every source
    /// standing.
    death: f64,
}

/// A refused move, for the journal.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Refusal {
    pub(crate) death: f64,
    pub(crate) here: f64,
    pub(crate) allowance: f64,
    pub(crate) mission: Mission,
    pub(crate) price: f64,
}

/// One unit's frame: what it is for, what it is worth, and its death chance
/// on every tile it can reach this turn where anything can land.
#[derive(Clone, Debug)]
pub(crate) struct UnitRisk {
    pub(crate) mission: Mission,
    pub(crate) allowance: f64,
    /// Hammers.
    pub(crate) price: f64,
    /// The price in the unit's own hit points: `price / (cost / 100)`.
    pub(crate) hp_equivalent: f64,
    hp: i32,
    tiles: crate::fast_map::FastMap<Pos, TileRisk>,
}

/// Every covered unit's frame, keyed by unit. Shared, so a clone of the
/// controller for a parallel unit plan is cheap.
pub(crate) type PricedRiskMap = Arc<crate::fast_map::FastMap<u32, UnitRisk>>;

/// The chance a unit at `hp` is dead before our next turn: `hazard` lands
/// first, then each `(att, def_base, p)` blow lands with probability `p`,
/// independently, through the exact roll distribution with the wound penalty
/// compounding (`dice::VolleyDist`). With every `p` one this is
/// `dice::kill_probability` of the hazard-wounded unit.
pub(crate) fn death_chance(hp: i32, hazard: f64, blows: &[(f32, f32, f64)]) -> f64 {
    let start = hp - hazard.round() as i32;
    if start <= 0 {
        return 1.0;
    }
    if blows.is_empty() {
        return 0.0;
    }
    let mut dist = VolleyDist::new(start);
    for &(att, def_base, p) in blows {
        if p == 0.0 {
            continue;
        }
        if p == 1.0 {
            dist.strike(att, def_base);
            continue;
        }
        let mut struck = dist.clone();
        struck.strike(att, def_base);
        for (stood, hit) in dist.hp.iter_mut().zip(struck.hp.iter()) {
            *stood = (1.0 - p) * *stood + p * *hit;
        }
    }
    dist.p_killed()
}

/// A visible hostile as the host fit reads it, with the units of ours in its
/// reach where they stand this frame.
struct Striker {
    pos: Pos,
    range: i32,
    features: StrikeFeatures,
    /// Our units in its reach: (unit, target utility, strength edge, in reach
    /// without moving).
    targets: Vec<(u32, f32, f32, bool)>,
}

impl Striker {
    fn read(g: &Game, id: u32) -> Self {
        let unit = &g.units[&id];
        let spec = &g.rules.units[unit.kind];
        let class = if spec.siege {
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
        };
        let player = &g.players[unit.owner];
        let owner = if player.is_barbarian {
            Owner::Barbarian
        } else if player.is_minor {
            Owner::CityState
        } else {
            Owner::Major
        };
        let home = g.map.disk_any(unit.pos, 1, |pos| {
            g.city_at(pos)
                .is_some_and(|cid| g.cities[&cid].owner == unit.owner)
        });
        Striker {
            pos: unit.pos,
            range: if spec.has_ranged_attack() {
                g.unit_attack_range(id).max(1)
            } else {
                1
            },
            features: StrikeFeatures {
                class,
                owner,
                hp: unit.hp.clamp(0, 100) as i16,
                home,
                edge: 0.0,
                targets: 1,
                still: false,
            },
            targets: Vec::new(),
        }
    }

    /// One unit of ours at `at`, under the pair this striker resolves on it:
    /// (target utility, strength edge, in reach without moving).
    #[inline]
    fn target_with(
        &self,
        g: &Game,
        unit_hp: i32,
        is_shooter: bool,
        at: Pos,
        att: f64,
        def: f64,
    ) -> (f32, f32, bool) {
        let distance = g.wdist(self.pos, at);
        let still = distance <= self.range;
        let utility = target_utility(&TargetFeatures {
            hp: unit_hp.clamp(0, 100) as i16,
            dealt: expected_damage(att, def) as f32,
            shooter: is_shooter,
            distance: distance.clamp(0, 255) as u8,
            still,
        });
        (utility, (att - def) as f32, still)
    }

    /// The chance this striker lands its blow on `uid` standing at `at`: it
    /// strikes at all, and it picks `uid` over the others in its reach.
    #[allow(clippy::too_many_arguments)]
    fn lands_on_with(
        &self,
        g: &Game,
        uid: u32,
        unit_hp: i32,
        is_shooter: bool,
        at: Pos,
        att: f64,
        def: f64,
    ) -> f64 {
        let (utility, edge, still) = self.target_with(g, unit_hp, is_shooter, at, att, def);
        let others = self.targets.iter().filter(|(other, ..)| *other != uid);
        let mut features = self.features;
        features.edge = edge;
        features.targets = 1;
        features.still = still;
        let mut weight = 0.0_f64;
        for &(_, other_utility, other_edge, other_still) in others {
            features.edge = features.edge.max(other_edge);
            features.targets += 1;
            features.still |= other_still;
            weight += f64::from(other_utility - utility).exp();
        }
        f64::from(strike_probability(&features)) / (1.0 + weight)
    }
}

/// What the frame knows about the hostiles: each visible striker, and where
/// our units that a city could strike stand.
struct Frame {
    strikers: crate::fast_map::FastMap<u32, Striker>,
    /// Our units a structure could strike: not garrisoned, on land.
    exposed: Vec<(u32, Pos)>,
}

impl Frame {
    fn read(
        g: &Game,
        pid: usize,
        hostiles: &[u32],
        field: &mut DangerField,
        pairs_buf: &mut Vec<(Option<u32>, BlowPair)>,
    ) -> Self {
        let mut strikers: crate::fast_map::FastMap<u32, Striker> =
            crate::fast_map::FastMap::default();
        strikers.reserve(hostiles.len());
        for &id in hostiles {
            strikers.insert(id, Striker::read(g, id));
        }
        let check_strikers = field.has_unit_reaches() && !strikers.is_empty();
        let mut exposed = Vec::new();
        g.units.with_owner_ids(pid, |own_ids| {
            for &uid in own_ids {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military"
                    || matches!(spec.domain.as_deref(), Some("air"))
                    || g.is_embarked(unit)
                    || g.city_at(unit.pos).is_some()
                    || g.defending_district_at(unit.pos).is_some()
                {
                    continue;
                }
                exposed.push((uid, unit.pos));
                if !check_strikers {
                    continue;
                }
                let is_shooter = spec.has_ranged_attack();
                field.blow_pairs_at_hp_into(unit.pos, uid, unit.hp, pairs_buf);
                for &(source, pair) in pairs_buf.iter() {
                    let (Some(id), BlowPair::Strike { att, def }) = (source, pair) else {
                        continue;
                    };
                    if let Some(striker) = strikers.get_mut(&id) {
                        let (utility, edge, still) =
                            striker.target_with(g, unit.hp, is_shooter, unit.pos, att, def);
                        striker.targets.push((uid, utility, edge, still));
                    }
                }
            }
        });
        Frame { strikers, exposed }
    }

    /// The chance a structure of city `cid` lands its strike on `uid` at
    /// `at`: [`CITY_STRIKE_P`] shared over our exposed units within two.
    fn city_lands_on(&self, g: &Game, cid: u32, uid: u32, at: Pos) -> f64 {
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let others = self
            .exposed
            .iter()
            .filter(|(other, pos)| *other != uid && g.wdist_capped(*pos, city.pos, 3) <= 2)
            .count();
        let me = usize::from(g.wdist_capped(at, city.pos, 3) <= 2);
        CITY_STRIKE_P / (others + me).max(1) as f64
    }
}

impl TileRisk {
    fn read(
        g: &Game,
        frame: Option<&Frame>,
        uid: u32,
        is_shooter: bool,
        tile: Pos,
        pairs: &[(Option<u32>, BlowPair)],
        hp: i32,
    ) -> Self {
        let mut hazard = 0.0;
        let mut blows = Vec::new();
        for (source, pair) in pairs {
            match *pair {
                BlowPair::Hazard(damage) => hazard += damage,
                BlowPair::Strike { att, def } => {
                    let Some(id) = *source else {
                        continue;
                    };
                    let (source, p) = if id & STRUCTURE_SOURCE != 0 {
                        let cid = id & CITY_ID_MASK;
                        (
                            Source::City(cid),
                            frame.map_or(0.0, |f| f.city_lands_on(g, cid, uid, tile)),
                        )
                    } else {
                        let p = frame
                            .and_then(|f| f.strikers.get(&id))
                            .map_or(0.0, |striker| {
                                striker.lands_on_with(g, uid, hp, is_shooter, tile, att, def)
                            });
                        (Source::Unit(id), p)
                    };
                    blows.push(Blow {
                        source,
                        att: att as f32,
                        // The field reads our defence through the wound at
                        // `hp`; the dice want it before, to re-read it after
                        // every hit.
                        def_base: (def + wounded_penalty(hp)) as f32,
                        p,
                    });
                }
            }
        }
        let death = if blows.len() <= 12 {
            let mut volley_stack = [(0.0_f32, 0.0_f32, 0.0_f64); 12];
            for (slot, b) in volley_stack.iter_mut().zip(blows.iter()) {
                *slot = (b.att, b.def_base, b.p);
            }
            death_chance(hp, hazard, &volley_stack[..blows.len()])
        } else {
            let volley: Vec<(f32, f32, f64)> =
                blows.iter().map(|b| (b.att, b.def_base, b.p)).collect();
            death_chance(hp, hazard, &volley)
        };
        TileRisk {
            hazard,
            blows,
            death,
        }
    }
}

impl UnitRisk {
    /// The unit's death chance on `tile` now: the frame's reading while its
    /// health and every source are as read, otherwise re-read from the
    /// sources still standing at its health.
    pub(crate) fn death_at(&self, g: &Game, uid: u32, tile: Pos) -> f64 {
        let Some(risk) = self.tiles.get(&tile) else {
            return 0.0;
        };
        let Some(unit) = g.units.get(&uid) else {
            return 0.0;
        };
        let all_stand = risk
            .blows
            .iter()
            .all(|blow| blow.source.stands(g, unit.owner));
        if unit.hp == self.hp && all_stand {
            return risk.death;
        }
        let mut volley_stack = [(0.0_f32, 0.0_f32, 0.0_f64); 12];
        let mut volley_len = 0usize;
        let mut volley_overflow: Vec<(f32, f32, f64)> = Vec::new();
        for blow in &risk.blows {
            if !blow.source.stands(g, unit.owner) {
                continue;
            }
            let entry = (blow.att, blow.def_base, blow.p);
            if volley_overflow.is_empty() && volley_len < volley_stack.len() {
                volley_stack[volley_len] = entry;
                volley_len += 1;
            } else {
                if volley_overflow.is_empty() {
                    volley_overflow.reserve(risk.blows.len());
                    volley_overflow.extend_from_slice(&volley_stack[..volley_len]);
                }
                volley_overflow.push(entry);
            }
        }
        let volley = if volley_overflow.is_empty() {
            &volley_stack[..volley_len]
        } else {
            volley_overflow.as_slice()
        };
        death_chance(unit.hp, risk.hazard, volley)
    }

    /// Why the move `from -> to` is refused, if it is: its death chance is
    /// over the allowance and no lower than where the unit stands.
    fn refusal(&self, g: &Game, uid: u32, from: Pos, to: Pos) -> Option<Refusal> {
        if from == to {
            return None;
        }
        let death = self.death_at(g, uid, to);
        if death <= self.allowance {
            return None;
        }
        let here = self.death_at(g, uid, from);
        (death >= here).then_some(Refusal {
            death,
            here,
            allowance: self.allowance,
            mission: self.mission,
            price: self.price,
        })
    }
}

/// A unit's strength as a fighter: the better of its melee and ranged.
fn fighting_strength(g: &Game, uid: u32) -> f64 {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    let melee = g.unit_strength(unit, false);
    if spec.has_ranged_attack() {
        melee.max(g.unit_ranged_attack_strength(unit))
    } else {
        melee
    }
}

fn unit_price_with_spec(
    g: &Game,
    unit: &crate::game::Unit,
    spec: &crate::rules::UnitSpec,
    strongest_hostile: f64,
) -> f64 {
    let cost = spec.cost;
    let mut price = cost * f64::from(unit.hp.clamp(0, 100)) / 100.0
        + PROMOTION_PREMIUM * cost * unit.promotions.len() as f64;
    if strongest_hostile >= OBSOLETE_STRENGTH_GAP {
        let melee = g.unit_strength(unit, false);
        let strength = if spec.has_ranged_attack() {
            melee.max(g.unit_ranged_attack_strength(unit))
        } else {
            melee
        };
        if strongest_hostile - strength >= OBSOLETE_STRENGTH_GAP {
            price *= OBSOLETE_PRICE_SHARE;
        }
    }
    price
}

/// What losing `uid` costs, in hammers: production cost at its hit points, a
/// premium per promotion, and a fraction of that once it is obsolete against
/// `strongest_hostile` (the strongest visible hostile's fighting strength).
#[cfg(test)]
pub(crate) fn unit_price(g: &Game, uid: u32, strongest_hostile: f64) -> f64 {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    unit_price_with_spec(g, unit, spec, strongest_hostile)
}

fn terrain_step_bounds(rules: &Arc<crate::rules::Rules>) -> (bool, f64) {
    struct TerrainStepCacheEntry {
        rules_ptr: usize,
        rules_weak: std::sync::Weak<crate::rules::Rules>,
        zero_cost_terrain: bool,
        min_terrain_step: f64,
    }
    thread_local! {
        static TERRAIN_STEP_TLS: std::cell::RefCell<Box<[Option<TerrainStepCacheEntry>; 4]>> =
            std::cell::RefCell::new(Box::new([None, None, None, None]));
    }
    let ptr = Arc::as_ptr(rules) as usize;
    TERRAIN_STEP_TLS.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some(pos) = slots.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|e| e.rules_ptr == ptr && e.rules_weak.strong_count() > 0)
        }) {
            if pos != 0 {
                slots[..=pos].rotate_right(1);
            }
            let e = slots[0].as_ref().unwrap();
            return (e.zero_cost_terrain, e.min_terrain_step);
        }
        let mut zero_cost_terrain = false;
        let mut min_terrain_step = f64::INFINITY;
        for spec in rules.terrains.values() {
            if spec.passable {
                if spec.move_cost <= 0.0 {
                    zero_cost_terrain = true;
                } else if spec.move_cost < min_terrain_step {
                    min_terrain_step = spec.move_cost;
                }
            }
        }
        slots.rotate_right(1);
        slots[0] = Some(TerrainStepCacheEntry {
            rules_ptr: ptr,
            rules_weak: Arc::downgrade(rules),
            zero_cost_terrain,
            min_terrain_step,
        });
        (zero_cost_terrain, min_terrain_step)
    })
}

/// The land military units the reading covers: on land, not embarked, with
/// movement left.
fn covered_unit(g: &Game, uid: u32) -> bool {
    let Some(unit) = g.units.get(&uid) else {
        return false;
    };
    if unit.moves_left <= 0.0 {
        return false;
    }
    let spec = &g.rules.units[unit.kind];
    spec.class == "military"
        && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        && !g.is_embarked(unit)
}

/// Visible at-war hostile soldiers, as the danger field counts them.
fn collect_visible_hostiles(g: &Game, pid: usize) -> Vec<u32> {
    let mut out = Vec::new();
    let by_owner = g.units.by_owner_arc();
    if let Some(mut war_mask) = g.war_mask_cached(pid) {
        while war_mask != 0 {
            let other = war_mask.trailing_zeros() as usize;
            war_mask &= war_mask - 1;
            if let Some(uids) = by_owner.get(other) {
                for &uid in uids {
                    let unit = &g.units[&uid];
                    let spec = &g.rules.units[unit.kind];
                    if spec.class == "military"
                        && (spec.is_melee_capable() || spec.has_ranged_attack())
                        && g.unit_visible_to(unit.id, pid)
                    {
                        out.push(uid);
                    }
                }
            }
        }
        out.sort_unstable();
        return out;
    }
    for (other, uids) in by_owner.iter().enumerate() {
        if other == pid || uids.is_empty() || !g.is_at_war(pid, other) {
            continue;
        }
        for &uid in uids {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if spec.class == "military"
                && (spec.is_melee_capable() || spec.has_ranged_attack())
                && g.unit_visible_to(unit.id, pid)
            {
                out.push(uid);
            }
        }
    }
    out.sort_unstable();
    out
}

#[inline]
fn road_min_step_tier(road: u8) -> usize {
    if road >= 5 {
        3
    } else if road == 4 {
        2
    } else if road == 3 {
        1
    } else {
        0
    }
}

#[inline]
fn min_step_from_road_tiers(has_ggb: bool, road_tier_counts: [u32; 4]) -> f64 {
    if has_ggb || road_tier_counts[3] > 0 {
        0.25
    } else if road_tier_counts[2] > 0 {
        0.5
    } else if road_tier_counts[1] > 0 {
        0.75
    } else {
        1.0
    }
}

struct PricedRiskMapScanEntry {
    grid_weak: crate::world::TileGridWeak,
    state_id: u64,
    chain: u64,
    tiles_len: usize,
    tile_roads: Vec<u8>,
    road_tier_counts: [u32; 4],
    fallout_tiles: Vec<(usize, u32)>,
    burning_indices: Vec<usize>,
    ggb_indices: Vec<usize>,
}

impl PricedRiskMapScanEntry {
    fn from_tiles(
        grid: &crate::world::TileGrid,
        burning_forest: crate::name::Name,
        burning_jungle: crate::name::Name,
        ggb: crate::name::Name,
    ) -> Self {
        let tiles = grid.values().as_slice();
        let mut tile_roads = Vec::with_capacity(tiles.len());
        let mut road_tier_counts = [0u32; 4];
        let mut fallout_tiles = Vec::new();
        let mut burning_indices = Vec::new();
        let mut ggb_indices = Vec::new();
        for (idx, t) in tiles.iter().enumerate() {
            tile_roads.push(t.road);
            road_tier_counts[road_min_step_tier(t.road)] += 1;
            if t.fallout_until > 0 {
                fallout_tiles.push((idx, t.fallout_until));
            }
            if matches!(t.feature, Some(f) if f == burning_forest || f == burning_jungle) {
                burning_indices.push(idx);
            }
            if t.wonder == Some(ggb) {
                ggb_indices.push(idx);
            }
        }
        Self {
            grid_weak: grid.weak_token(),
            state_id: grid.state_id(),
            chain: grid.write_chain(),
            tiles_len: tiles.len(),
            tile_roads,
            road_tier_counts,
            fallout_tiles,
            burning_indices,
            ggb_indices,
        }
    }

    fn apply_writes(
        &mut self,
        grid: &crate::world::TileGrid,
        writes: &[(u64, u64, Option<Pos>)],
        burning_forest: crate::name::Name,
        burning_jungle: crate::name::Name,
        ggb: crate::name::Name,
    ) -> bool {
        let tiles = grid.values().as_slice();
        if self.tile_roads.len() != tiles.len() {
            return false;
        }
        for &(_, _, pos_opt) in writes {
            let Some(idx) = pos_opt.and_then(|p| grid.index_of(p)) else {
                return false;
            };
            let t = &tiles[idx];
            let old_road = self.tile_roads[idx];
            if old_road != t.road {
                self.road_tier_counts[road_min_step_tier(old_road)] -= 1;
                self.road_tier_counts[road_min_step_tier(t.road)] += 1;
                self.tile_roads[idx] = t.road;
            }
            if t.fallout_until > 0 {
                if let Some(slot) = self.fallout_tiles.iter_mut().find(|(i, _)| *i == idx) {
                    slot.1 = t.fallout_until;
                } else {
                    self.fallout_tiles.push((idx, t.fallout_until));
                }
            } else if !self.fallout_tiles.is_empty() {
                if let Some(pos) = self.fallout_tiles.iter().position(|(i, _)| *i == idx) {
                    self.fallout_tiles.swap_remove(pos);
                }
            }
            let is_burning =
                matches!(t.feature, Some(f) if f == burning_forest || f == burning_jungle);
            if is_burning {
                if !self.burning_indices.contains(&idx) {
                    self.burning_indices.push(idx);
                }
            } else if !self.burning_indices.is_empty() {
                if let Some(pos) = self.burning_indices.iter().position(|&i| i == idx) {
                    self.burning_indices.swap_remove(pos);
                }
            }
            let is_ggb = t.wonder == Some(ggb);
            if is_ggb {
                if !self.ggb_indices.contains(&idx) {
                    self.ggb_indices.push(idx);
                }
            } else if !self.ggb_indices.is_empty() {
                if let Some(pos) = self.ggb_indices.iter().position(|&i| i == idx) {
                    self.ggb_indices.swap_remove(pos);
                }
            }
        }
        self.grid_weak = grid.weak_token();
        self.state_id = grid.state_id();
        self.chain = grid.write_chain();
        true
    }

    #[inline]
    fn summary(&self, turn: u32) -> (bool, f64) {
        let has_tile_hazard = !self.burning_indices.is_empty()
            || self.fallout_tiles.iter().any(|&(_, until)| until > turn);
        let min_step =
            min_step_from_road_tiers(!self.ggb_indices.is_empty(), self.road_tier_counts);
        (has_tile_hazard, min_step)
    }
}

fn priced_risk_scan_audit_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_PRICED_RISK_SCAN_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

/// Cached O(1)/O(writes) summary of the map-wide hazard and fastest-road step
/// bounds read by [`AdvancedAi::mark_priced_risk`].
fn priced_risk_map_scan_cached(g: &Game) -> (bool, f64) {
    thread_local! {
        static PRICED_RISK_MAP_SCAN_TLS: std::cell::RefCell<[Option<PricedRiskMapScanEntry>; 16]> =
            const { std::cell::RefCell::new([const { None }; 16]) };
    }
    let burning_forest = crate::name!("burning_forest");
    let burning_jungle = crate::name!("burning_jungle");
    let ggb = crate::name!("golden_gate_bridge");
    let grid = &g.map.tiles;
    let chain = grid.write_chain();
    let state_id = grid.state_id();
    let tiles_len = grid.len();
    let (has_tile_hazard, min_step) = PRICED_RISK_MAP_SCAN_TLS.with(|cell| {
        let mut slots = cell.borrow_mut();
        if let Some(pos) = slots.iter().position(|slot| {
            slot.as_ref().is_some_and(|e| {
                e.tiles_len == tiles_len
                    && e.chain == chain
                    && e.state_id == state_id
                    && e.grid_weak.matches(grid)
            })
        }) {
            if pos != 0 {
                slots[..=pos].rotate_right(1);
            }
            return slots[0]
                .as_ref()
                .expect("matched priced risk map scan slot")
                .summary(g.turn);
        }
        if state_id != 0 {
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|e| {
                    e.state_id != 0
                        && e.tiles_len == tiles_len
                        && e.chain == chain
                        && grid
                            .single_writes_since_state(e.state_id)
                            .is_some_and(|w| w.len() <= 256)
                })
            }) {
                let writes = grid
                    .single_writes_since_state(slots[pos].as_ref().unwrap().state_id)
                    .unwrap();
                if slots[pos].as_mut().unwrap().apply_writes(
                    grid,
                    writes,
                    burning_forest,
                    burning_jungle,
                    ggb,
                ) {
                    if pos != 0 {
                        slots[..=pos].rotate_right(1);
                    }
                    return slots[0].as_ref().unwrap().summary(g.turn);
                }
            }
        }
        let fresh = PricedRiskMapScanEntry::from_tiles(grid, burning_forest, burning_jungle, ggb);
        let summary = fresh.summary(g.turn);
        slots.rotate_right(1);
        slots[0] = Some(fresh);
        summary
    });
    if priced_risk_scan_audit_enabled() {
        let mut exp_hazard = false;
        let mut exp_max_road = 0u8;
        let mut exp_ggb = false;
        for t in g.map.tiles.values().as_slice() {
            if !exp_hazard
                && (t.fallout_until > g.turn
                    || matches!(t.feature, Some(f) if f == burning_forest || f == burning_jungle))
            {
                exp_hazard = true;
            }
            if t.road > exp_max_road {
                exp_max_road = t.road;
            }
            if t.wonder == Some(ggb) {
                exp_ggb = true;
            }
        }
        let exp_min_step: f64 = if exp_ggb || exp_max_road >= 5 {
            0.25
        } else if exp_max_road == 4 {
            0.5
        } else if exp_max_road == 3 {
            0.75
        } else {
            1.0
        };
        assert_eq!(
            (has_tile_hazard, min_step),
            (exp_hazard, exp_min_step),
            "CIVVIS_PRICED_RISK_SCAN_AUDIT mismatch on turn {}",
            g.turn
        );
    }
    (!g.storms.is_empty() || has_tile_hazard, min_step)
}

impl AdvancedAi {
    /// Whether the reading covers `uid` this frame: the gene on, a land
    /// military unit with movement left, and not one the battle planner or
    /// the battle solver ordered.
    pub(super) fn priced_risk_covers(&self, g: &Game, uid: u32) -> bool {
        self.risk_is_priced && !self.battle_planner_ordered.contains(&uid) && covered_unit(g, uid)
    }

    /// The last frame's reading goes before anything moves this frame.
    pub(super) fn clear_priced_risk(&mut self) {
        if !self.base.priced_risk.is_empty() {
            self.base.priced_risk = PricedRiskMap::default();
        }
    }

    /// What `uid` is for this frame. `contested` holds our cities with a
    /// visible at-war hostile within [`HOME_THREAT_RADIUS`].
    pub(super) fn priced_risk_mission(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        contested: &[Pos],
    ) -> Mission {
        let unit = &g.units[&uid];
        let spec = &g.rules.units[unit.kind];
        if BasicAi::unit_doctrine(g, uid) == UnitDoctrine::Recon && !spec.has_ranged_attack() {
            return Mission::Scout;
        }
        if self.active_siege_member(g, pid, uid) {
            return Mission::SiegePost;
        }
        let group = self
            .force_groups
            .iter()
            .find(|group| group.units.contains(&uid));
        let engaged = group.is_some_and(|group| group.posture == ForcePosture::Engage);
        let row = self
            .objective_board_state
            .forces
            .iter()
            .find(|force| force.units.contains(&uid))
            .map(|force| force.objective_key);
        let mission = match row {
            Some(ObjectiveKey::Defend(_)) => Mission::Defend,
            Some(ObjectiveKey::Relieve(_)) => Mission::Relieve,
            Some(ObjectiveKey::Siege(_)) if self.staging_siege_member(g, pid, uid) => {
                Mission::Staging
            }
            Some(ObjectiveKey::Siege(_)) if engaged => Mission::Engaged,
            Some(ObjectiveKey::Siege(_)) => Mission::March,
            Some(ObjectiveKey::Destroy(_) | ObjectiveKey::Flag(_)) => Mission::Destroy,
            Some(ObjectiveKey::Escort(_)) => Mission::Escort,
            Some(ObjectiveKey::Camp(_)) => Mission::ClearCamp,
            Some(ObjectiveKey::Deter(_)) => Mission::Deter,
            Some(
                ObjectiveKey::Recon(_)
                | ObjectiveKey::FindCapital(_)
                | ObjectiveKey::SpotCapital(_, _),
            ) => Mission::Recon,
            Some(ObjectiveKey::Reserve) => Mission::Reserve,
            None if self.staging_siege_member(g, pid, uid) => Mission::Staging,
            None => match group {
                Some(group)
                    if g.city_at(group.objective)
                        .is_some_and(|cid| g.cities[&cid].owner == pid)
                        || plan
                            .threatened_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|city| city.pos == group.objective) =>
                {
                    Mission::Relieve
                }
                // Engaged on the ring of the enemy city it is aimed at: the
                // assault holds its posts as the train's would.
                Some(group)
                    if group.posture == ForcePosture::Engage
                        && g.wdist(unit.pos, group.objective) <= ASSAULT_RING_RADIUS
                        && g.city_at(group.objective).is_some_and(|cid| {
                            let owner = g.cities[&cid].owner;
                            owner != pid && g.is_at_war(pid, owner)
                        }) =>
                {
                    Mission::SiegePost
                }
                Some(group) => match group.posture {
                    ForcePosture::Engage => Mission::Engaged,
                    ForcePosture::Recover => Mission::Healing,
                    // Gathering, or held back: not yet going anywhere.
                    ForcePosture::Muster | ForcePosture::Hold => Mission::Muster,
                    ForcePosture::Advance => Mission::March,
                },
                // Exploring, marching alone: the march allowance.
                None => Mission::March,
            },
        };
        // A unit standing by a city of ours with the attacker at it is
        // defending that city, and one within the relief radius is relieving
        // it, whatever row it serves.
        let home = contested
            .iter()
            .map(|city| g.wdist(*city, unit.pos))
            .min()
            .unwrap_or(i32::MAX);
        let mission = if mission.allowance() >= HOLD_ALLOWANCE {
            mission
        } else if home <= HOME_THREAT_RADIUS {
            Mission::Defend
        } else if home <= HOME_RELIEF_RADIUS {
            Mission::Relieve
        } else {
            mission
        };
        if unit.hp < HEALING_HP
            && matches!(
                mission,
                Mission::Destroy | Mission::Escort | Mission::Engaged
            )
        {
            Mission::Healing
        } else {
            mission
        }
    }

    /// Read this frame: for every covered unit, its mission, allowance and
    /// price, and its death chance on each tile it can reach this turn. Left
    /// in `BasicAi::priced_risk` for `path_step_allowed` and the movers.
    /// Nothing with the gene off.
    pub(super) fn mark_priced_risk(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if !self.risk_is_priced {
            return;
        }
        self.clear_priced_risk();
        let at_war = match g.war_mask_cached(pid) {
            Some(mask) => mask != 0,
            None => g
                .players
                .iter()
                .any(|player| player.id != pid && player.alive && g.is_at_war(pid, player.id)),
        };
        if !at_war {
            return;
        }
        let mut units = Vec::new();
        g.units.with_owner_ids(pid, |own_ids| {
            for &uid in own_ids {
                if self.priced_risk_covers(g, uid) {
                    units.push(uid);
                }
            }
        });
        if units.is_empty() {
            return;
        }
        let hostiles = collect_visible_hostiles(g, pid);
        let strongest = hostiles
            .iter()
            .map(|id| fighting_strength(g, *id))
            .fold(0.0_f64, f64::max);
        let mut contested = Vec::new();
        if !hostiles.is_empty() {
            g.cities.with_ids_for_owner(pid, |cids| {
                for &cid in cids {
                    let Some(city) = g.cities.get(&cid) else {
                        continue;
                    };
                    if hostiles.iter().any(|id| {
                        g.wdist_capped(g.units[id].pos, city.pos, HOME_THREAT_RADIUS + 1)
                            <= HOME_THREAT_RADIUS
                    }) {
                        contested.push(city.pos);
                    }
                }
            });
        }
        let mut field = self.danger_field(g, pid, true);
        let _memo = g.movement_query_memo();
        let mut pairs_buf: Vec<(Option<u32>, BlowPair)> = Vec::new();
        let has_combat_threat = field.has_any_combat_threat();
        let frame =
            has_combat_threat.then(|| Frame::read(g, pid, &hostiles, &mut field, &mut pairs_buf));
        let (any_map_hazard, mut min_step) = priced_risk_map_scan_cached(g);
        let (zero_cost_terrain, min_terrain_step) = terrain_step_bounds(&g.rules);
        if min_terrain_step < min_step {
            min_step = min_terrain_step;
        }
        let mut map = crate::fast_map::FastMap::default();
        map.reserve(units.len());
        for uid in units {
            let unit = &g.units[&uid];
            let hp = unit.hp;
            let mission = self.priced_risk_mission(g, pid, uid, plan, &contested);
            if !class_is_read(mission) {
                continue;
            }
            let spec = &g.rules.units[unit.kind];
            let is_shooter = spec.has_ranged_attack();
            let cost = spec.cost.max(1.0);
            let price = unit_price_with_spec(g, unit, spec, strongest);
            let mut tiles = crate::fast_map::FastMap::default();
            let skip_flood = !any_map_hazard && {
                if !has_combat_threat {
                    true
                } else if zero_cost_terrain {
                    false
                } else {
                    let max_steps =
                        ((unit.moves_left.max(0.0) / min_step).ceil() as i32).saturating_add(1);
                    !field.may_threaten_within(g, unit.pos, max_steps)
                }
            };
            if !skip_flood {
                for tile in std::iter::once(unit.pos)
                    .chain(g.reachable(uid).into_iter().filter(|&p| p != unit.pos))
                {
                    field.blow_pairs_at_hp_into(tile, uid, hp, &mut pairs_buf);
                    if pairs_buf.is_empty() {
                        continue;
                    }
                    tiles.insert(
                        tile,
                        TileRisk::read(g, frame.as_ref(), uid, is_shooter, tile, &pairs_buf, hp),
                    );
                }
            }
            map.insert(
                uid,
                UnitRisk {
                    mission,
                    allowance: mission.allowance(),
                    price,
                    hp_equivalent: price * 100.0 / cost,
                    hp,
                    tiles,
                },
            );
        }
        self.base.priced_risk = Arc::new(map);
    }

    /// A covered siege gun whose own tile reads over its allowance steps to
    /// the nearest tile it can reach within it, or else to the tile that
    /// lowers its death chance most. Guns have no mover that prices the tile
    /// they stand on (version one of `guns-stay-out-of-reach` stepped them
    /// out for the same reason). Nothing with the gene off.
    pub(super) fn priced_risk_guns_step_out(&mut self, g: &mut Game, pid: usize) {
        if !self.risk_is_priced || self.base.priced_risk.is_empty() {
            return;
        }
        let risks = Arc::clone(&self.base.priced_risk);
        let mut guns: Vec<u32> = risks
            .keys()
            .copied()
            .filter(|uid| {
                g.units.contains_key(uid) && matches!(Self::force_role(g, *uid), ForceRole::Siege)
            })
            .collect();
        guns.sort_unstable();
        for uid in guns {
            let risk = &risks[&uid];
            let pos = g.units[&uid].pos;
            let here = risk.death_at(g, uid, pos);
            if here <= risk.allowance {
                continue;
            }
            let read: Vec<(Pos, f64)> = g
                .reachable(uid)
                .into_iter()
                .filter(|tile| *tile != pos)
                .map(|tile| (tile, risk.death_at(g, uid, tile)))
                .collect();
            let to = read
                .iter()
                .filter(|(_, death)| *death <= risk.allowance)
                .min_by_key(|(tile, _)| (g.wdist(pos, *tile), *tile))
                .or_else(|| {
                    read.iter()
                        .filter(|(_, death)| *death < here)
                        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                })
                .copied();
            let Some((to, death)) = to else {
                continue;
            };
            if self.base.path_walk_to(g, pid, uid, to) {
                think!(self.journal(), Military, Decision,
                    "The {} steps out of a {:.0}% death chance", g.units[&uid].kind, here * 100.0;
                    "risk-is-priced: {:?} reads {:.2} against the {} allowance {:.2}; {:?} reads {:.2}",
                    pos, here, risk.mission.as_str(), risk.allowance, to, death;
                    to);
            }
        }
    }
}

impl BasicAi {
    /// `risk-is-priced`: why the move `from -> to` is refused for `uid`, if
    /// it is. `None` for a unit the frame did not read, and always with the
    /// gene off.
    pub(in crate::ai) fn priced_risk_refusal(
        &self,
        g: &Game,
        uid: u32,
        from: Pos,
        to: Pos,
    ) -> Option<Refusal> {
        self.priced_risk.get(&uid)?.refusal(g, uid, from, to)
    }

    /// The refusal's journal line: the unit, the tile, the death chance and
    /// the allowance.
    pub(in crate::ai) fn note_priced_risk_refusal(
        &self,
        g: &Game,
        uid: u32,
        to: Pos,
        refusal: &Refusal,
    ) {
        let kind = g.units.get(&uid).map(|unit| unit.kind.to_string());
        think!(self.journal, Military, Decision,
            "The {} {} does not step to {:?}: {:.0}% to die there",
            kind.as_deref().unwrap_or("unit"), uid, to, refusal.death * 100.0;
            "risk-is-priced: death chance {:.2} over the {} allowance {:.2} (here {:.2}); priced at {:.0} hammers",
            refusal.death, refusal.mission.as_str(), refusal.allowance, refusal.here, refusal.price;
            to);
    }

    /// Whether the move is refused, writing the journal line when it is.
    pub(in crate::ai) fn priced_risk_refuses(
        &self,
        g: &Game,
        uid: u32,
        from: Pos,
        to: Pos,
    ) -> bool {
        let Some(refusal) = self.priced_risk_refusal(g, uid, from, to) else {
            return false;
        };
        self.note_priced_risk_refusal(g, uid, to, &refusal);
        true
    }

    /// `death chance x price` on `tile`, in a mover's units: `per_hp` is
    /// what the mover charges for one hit point of expected damage. Zero for
    /// a unit the frame did not read.
    pub(in crate::ai) fn priced_risk_cost(
        &self,
        g: &Game,
        uid: u32,
        tile: Pos,
        per_hp: f64,
    ) -> f64 {
        self.priced_risk.get(&uid).map_or(0.0, |risk| {
            risk.death_at(g, uid, tile) * risk.hp_equivalent * per_hp
        })
    }
}

#[cfg(test)]
mod driver_tests;
#[cfg(test)]
mod tests;
