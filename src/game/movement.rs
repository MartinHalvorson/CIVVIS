//! Movement: what a step costs, how far a unit moves, and where it may go
//! and stop.
//!
//! Step costs: terrain and roads (`step_cost`, `unit_step_cost`), crossing
//! rivers and cliffs. Movement points: a unit's base and capped maximum
//! moves (`unit_max_moves`, `unit_max_moves_at`). Traversal: a unit's
//! traversal class and whether that class can cross a tile
//! (`unit_can_traverse`, `class_can_traverse`), the passage improvements
//! and enemy air patrols it reads, and the land and naval move terms.
//! Legality: whether a step can be paid for and taken (`can_pay_step`,
//! `can_move_step`), entering, passing and stopping (`can_enter`,
//! `can_pass`, `can_stop`, `entry_at`), stacking layers and linked escort
//! pairs. Borders: territory access, closed borders, and displacing units
//! that a closing border leaves inside (`reconcile_closed_border_units`).
//! `docs/MOVEMENT.md` describes the rules these implement.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use super::leader_combat::LeaderCombat;
use super::*;
use std::sync::OnceLock;

const MOV_T_UNKNOWN: u8 = 1;
const MOV_T_PASSABLE: u8 = 2;
const MOV_T_WATER: u8 = 4;
const MOV_T_OCEAN: u8 = 8;
const MOV_T_MOUNTAIN: u8 = 16;

const MOV_D_NAVAL_PASSAGE: u8 = 1;
const MOV_D_DEFENSIBLE: u8 = 2;

const MOV_U_AIR: u8 = 1;
const MOV_U_SEA: u8 = 2;
const MOV_U_RELIGIOUS: u8 = 4;
const MOV_U_MILITARY: u8 = 8;
const MOV_U_CIVILIAN: u8 = 16;
const MOV_U_IGNORES_TERRAIN: u8 = 32;
const MOV_U_IGNORES_RIVER: u8 = 64;
const MOV_U_EMBARKS: u8 = 128;

const MOV_U16_GDR: u16 = 1 << 8;
const MOV_U16_CLEAR_START: u16 = 1 << 9;
const MOV_U16_CLEAR_CHARIOT: u16 = 1 << 10;
/// The unit type itself may move after attacking.
const MOV_U16_MOVES_AFTER_ATTACK: u16 = 1 << 11;
/// The unit type itself ignores shore embark/disembark movement cost (`ADJUST_UNIT_IGNORE_SHORES`).
const MOV_U16_IGNORE_SHORES: u16 = 1 << 12;
const MOV_U16_NAVAL_RAIDER: u16 = 1 << 13;

#[inline]
fn civ_prefix8(bytes: &[u8]) -> u64 {
    let mut buf = [0u8; 8];
    let n = bytes.len().min(8);
    buf[..n].copy_from_slice(&bytes[..n]);
    u64::from_ne_bytes(buf)
}

#[inline]
fn matches_civ_prefix(civ: &str, prefix: u64, full: &str) -> bool {
    let cb = civ.as_bytes();
    let fb = full.as_bytes();
    if cb.len() != fb.len() {
        return false;
    }
    if civ_prefix8(cb) != prefix {
        return false;
    }
    cb.len() <= 8 || cb[8..] == fb[8..]
}

struct CivMovementSpecial {
    prefix: u64,
    name: Box<str>,
    unit_movement: f64,
    levied_unit_movement: f64,
}

#[cfg_attr(test, allow(dead_code))]
struct MovementTreeEffect {
    tech_mask: u128,
    civic_mask: u128,
    tech_bits: Box<[(u8, f64)]>,
    civic_bits: Box<[(u8, f64)]>,
    all_positive: bool,
}

#[cfg_attr(test, allow(dead_code))]
impl MovementTreeEffect {
    fn from_rules(rules: &crate::rules::Rules, effect: Name) -> Option<Self> {
        let sources = rules.tree_effects.get_key_value(effect)?.1;
        if !sources.all_in_mask {
            return None;
        }
        let all_positive = sources.tech_bits.iter().all(|&(_, v)| v > 0.0)
            && sources.civic_bits.iter().all(|&(_, v)| v > 0.0);
        Some(Self {
            tech_mask: sources.tech_mask,
            civic_mask: sources.civic_mask,
            tech_bits: sources.tech_bits.clone().into_boxed_slice(),
            civic_bits: sources.civic_bits.clone().into_boxed_slice(),
            all_positive,
        })
    }

    #[inline]
    fn is_positive(&self, tb: u128, cb: u128) -> bool {
        let tm = tb & self.tech_mask;
        let cm = cb & self.civic_mask;
        if tm == 0 && cm == 0 {
            return false;
        }
        if self.all_positive {
            return true;
        }
        self.eval(tb, cb) > 0.0
    }

    #[inline]
    fn eval(&self, tb: u128, cb: u128) -> f64 {
        let tm = tb & self.tech_mask;
        let cm = cb & self.civic_mask;
        if tm == 0 && cm == 0 {
            return -0.0;
        }
        let mut total = -0.0;
        if tm != 0 {
            for &(bit, value) in &self.tech_bits {
                if (tm & (1u128 << bit)) != 0 {
                    total += value;
                }
            }
        }
        if cm != 0 {
            for &(bit, value) in &self.civic_bits {
                if (cm & (1u128 << bit)) != 0 {
                    total += value;
                }
            }
        }
        total
    }
}

/// A Trader's entry in [`MovementTables::unit_class_id`]: it shares a tile with anybody.
const TRADER_CLASS: u8 = u8::MAX;

pub(crate) struct MovementTables {
    terrain_flags: Vec<u8>,
    terrain_move_cost: Vec<f64>,
    feature_impassable: Vec<bool>,
    feature_move_cost: Vec<f64>,
    /// `Improvements.MovementChange`, which only the Polder has.
    improvement_move_cost: Vec<(Name, f64)>,
    passage_improvement: PassageTable,
    district_flags: Vec<u8>,
    wonder_naval_passage: Vec<bool>,
    unit_class_flags: Vec<u16>,
    unit_class_id: Vec<u8>,
    unit_moves: Vec<f64>,
    unit_clear_terrain_start_movement: Vec<f64>,
    unit_woods_move_cost: Vec<f64>,
    unit_hills_move_cost: Vec<f64>,
    promo_movement: Vec<f64>,
    promo_woods_move_cost: Vec<f64>,
    promo_hills_move_cost: Vec<f64>,
    promo_amphibious: Vec<f64>,
    promo_ignore_shores: Vec<f64>,
    promo_move_after_attack: Vec<f64>,
    promo_scale_cliffs: Vec<f64>,
    /// `effects["adjacent_movement"]` for `spec.class == "support"` units, indexed by `Name::id()`.
    unit_support_adj_movement: Vec<f64>,
    any_support_adj_movement: bool,
    /// Only civs with non-zero `effects["unit_movement"]` or `effects["levied_unit_movement"]`,
    /// stored with an 8-byte prefix word for zero-`memcmp` matching.
    civ_movement_special: Box<[CivMovementSpecial]>,
    /// Bitmask over `(civ.as_bytes()[0] & 63)` for entries in `civ_movement_special`.
    civ_movement_first_mask: u64,
    /// Prefix-packed civ names with `ability == "knarr"` / `"mana"` (zero `RefCell` / `memcmp`).
    civ_knarr_names: Box<[(u64, Box<str>)]>,
    civ_mana_names: Box<[(u64, Box<str>)]>,
    civ_knarr_first_mask: u64,
    civ_mana_first_mask: u64,
    rules_grant_knarr: bool,
    rules_grant_mana: bool,
    #[cfg_attr(test, allow(dead_code))]
    ocean_nav_tree: Option<MovementTreeEffect>,
    #[cfg_attr(test, allow(dead_code))]
    naval_move_tree: Option<MovementTreeEffect>,
    #[cfg_attr(test, allow(dead_code))]
    embarked_move_tree: Option<MovementTreeEffect>,
    gdr_move_tree: Option<MovementTreeEffect>,
    builder_embark_tree: Option<MovementTreeEffect>,
    trader_embark_tree: Option<MovementTreeEffect>,
    land_embark_tree: Option<MovementTreeEffect>,
    naval_move_wonders: Box<[(Name, f64)]>,
    guru_adj_wonders: Box<[(Name, f64)]>,
    strictly_positive_moves_and_costs: bool,
    pub(super) min_non_road_step_cost: f64,
    pub(super) min_road_step_cost: f64,
    pub(super) golden_gate_bridge: Name,
    /// Pre-computed `(tech_mask, civic_mask, exact)` unlock bits for mountain traversal improvements.
    ski_resort_bits: (u128, u128, bool),
    qhapaq_nan_bits: (u128, u128, bool),
    mountain_tunnel_bits: (u128, u128, bool),
    shipbuilding_bit: (u128, bool),
}

impl MovementTables {
    fn build(rules: &crate::rules::Rules) -> Self {
        let names = movement_names();
        let city_center = crate::name!("city_center");

        let mut strictly_positive_moves_and_costs = true;
        let mut min_terrain_cost = f64::INFINITY;

        let mut terrain_flags = Vec::new();
        let mut terrain_move_cost = Vec::new();
        for (&name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
                terrain_move_cost.resize(id + 1, 1.0);
            }
            let mut flags = 0u8;
            if spec.unknown {
                flags |= MOV_T_UNKNOWN;
            }
            if spec.passable {
                flags |= MOV_T_PASSABLE;
            }
            if spec.water {
                flags |= MOV_T_WATER;
            }
            if name == names.ocean {
                flags |= MOV_T_OCEAN;
            }
            if name == names.mountain {
                flags |= MOV_T_MOUNTAIN;
            }
            terrain_flags[id] = flags;
            terrain_move_cost[id] = spec.move_cost;
            if spec.move_cost <= 0.0 || spec.move_cost.is_nan() {
                strictly_positive_moves_and_costs = false;
            } else if spec.move_cost < min_terrain_cost {
                min_terrain_cost = spec.move_cost;
            }
        }

        let mut feature_impassable = Vec::new();
        let mut feature_move_cost = Vec::new();
        for (&name, spec) in &rules.features {
            let id = name.id() as usize;
            if id >= feature_impassable.len() {
                feature_impassable.resize(id + 1, false);
                feature_move_cost.resize(id + 1, 0.0);
            }
            feature_impassable[id] = spec.impassable;
            feature_move_cost[id] = spec.move_cost;
            if spec.move_cost < 0.0 {
                strictly_positive_moves_and_costs = false;
            }
        }

        let mut passage_improvement = Vec::new();
        for (&name, spec) in &rules.improvements {
            let id = name.id() as usize;
            if id >= passage_improvement.len() {
                passage_improvement.resize(id + 1, false);
            }
            if spec.effects.get("passage").copied().unwrap_or(0.0) > 0.0 {
                passage_improvement[id] = true;
            }
        }
        let passage_improvement: PassageTable = Arc::new(passage_improvement);

        let mut district_flags = Vec::new();
        for (&name, spec) in &rules.districts {
            let id = name.id() as usize;
            if id >= district_flags.len() {
                district_flags.resize(id + 1, 0);
            }
            let mut flags = 0u8;
            if !spec.effects.is_empty()
                && spec.effects.get("naval_passage").copied().unwrap_or(0.0) > 0.0
            {
                flags |= MOV_D_NAVAL_PASSAGE;
            }
            if name != city_center && spec.defense > 0.0 {
                flags |= MOV_D_DEFENSIBLE;
            }
            district_flags[id] = flags;
        }

        let mut wonder_naval_passage = Vec::new();
        for (&name, spec) in &rules.wonders {
            let id = name.id() as usize;
            if id >= wonder_naval_passage.len() {
                wonder_naval_passage.resize(id + 1, false);
            }
            wonder_naval_passage[id] = !spec.effects.is_empty()
                && spec.effects.get_name(names.naval_passage).unwrap_or(0.0) > 0.0;
            if spec.effects.get_name(names.naval_movement).unwrap_or(0.0) < 0.0
                || spec
                    .effects
                    .get_name(names.guru_adjacent_religious_movement)
                    .unwrap_or(0.0)
                    < 0.0
            {
                strictly_positive_moves_and_costs = false;
            }
        }

        let mut unit_class_flags = Vec::new();
        let mut unit_class_id = Vec::new();
        let trader = Name::new("trader");
        let mut unit_moves = Vec::new();
        let mut unit_clear_terrain_start_movement = Vec::new();
        let mut unit_woods_move_cost = Vec::new();
        let mut unit_hills_move_cost = Vec::new();
        let mut unit_support_adj_movement = Vec::new();
        let mut any_support_adj_movement = false;
        let mut class_names: Vec<&str> = Vec::new();
        for (&name, spec) in &rules.units {
            let id = name.id() as usize;
            if id >= unit_class_flags.len() {
                unit_class_flags.resize(id + 1, 0);
                unit_class_id.resize(id + 1, 0);
                unit_moves.resize(id + 1, 0.0);
                unit_clear_terrain_start_movement.resize(id + 1, 0.0);
                unit_woods_move_cost.resize(id + 1, 0.0);
                unit_hills_move_cost.resize(id + 1, 0.0);
                unit_support_adj_movement.resize(id + 1, 0.0);
            }
            let domain = spec.domain.as_deref();
            let mut flags = 0u16;
            if domain == Some("air") {
                flags |= u16::from(MOV_U_AIR);
            }
            if domain == Some("sea") {
                flags |= u16::from(MOV_U_SEA);
            }
            if spec.class == "religious" {
                flags |= u16::from(MOV_U_RELIGIOUS);
            }
            if spec.class == "military" {
                flags |= u16::from(MOV_U_MILITARY);
            }
            if spec.class == "civilian" {
                flags |= u16::from(MOV_U_CIVILIAN);
            }
            if spec.ignores_terrain_movement_cost
                || spec
                    .effects
                    .get("ignore_terrain_cost")
                    .copied()
                    .unwrap_or(0.0)
                    > 0.0
            {
                flags |= u16::from(MOV_U_IGNORES_TERRAIN);
            }
            if spec.ignores_river_movement_cost {
                flags |= u16::from(MOV_U_IGNORES_RIVER);
            }
            if !matches!(domain, Some("sea" | "air")) && name != names.giant_death_robot {
                flags |= u16::from(MOV_U_EMBARKS);
            }
            if name == names.giant_death_robot {
                flags |= MOV_U16_GDR;
            }
            if spec.clear_terrain_start_movement > 0.0 {
                flags |= MOV_U16_CLEAR_START;
            }
            if name == names.war_cart || name == names.maryannu_chariot_archer {
                flags |= MOV_U16_CLEAR_CHARIOT;
            }
            if spec
                .effects
                .get_name(names.move_after_attack)
                .unwrap_or(0.0)
                > 0.0
            {
                flags |= MOV_U16_MOVES_AFTER_ATTACK;
            }
            if spec.effects.get("ignore_shores").copied().unwrap_or(0.0) > 0.0 {
                flags |= MOV_U16_IGNORE_SHORES;
            }
            if spec.promotion_class == "naval_raider" {
                flags |= MOV_U16_NAVAL_RAIDER;
            }
            unit_class_flags[id] = flags;
            let cid = if name == trader {
                TRADER_CLASS
            } else if let Some(pos) = class_names.iter().position(|&c| c == spec.class.as_str()) {
                (pos + 1) as u8
            } else if class_names.len() < 250 {
                class_names.push(spec.class.as_str());
                class_names.len() as u8
            } else {
                0
            };
            unit_class_id[id] = cid;
            unit_moves[id] = spec.moves;
            unit_clear_terrain_start_movement[id] = spec.clear_terrain_start_movement;
            if !spec.effects.is_empty() {
                unit_woods_move_cost[id] =
                    spec.effects.get("woods_move_cost").copied().unwrap_or(0.0);
                unit_hills_move_cost[id] =
                    spec.effects.get("hills_move_cost").copied().unwrap_or(0.0);
                let adj_mv = spec
                    .effects
                    .get("adjacent_movement")
                    .copied()
                    .unwrap_or(0.0);
                if spec.class == "support" && adj_mv != 0.0 {
                    unit_support_adj_movement[id] = adj_mv;
                    if adj_mv > 0.0 {
                        any_support_adj_movement = true;
                    }
                }
                if adj_mv < 0.0 {
                    strictly_positive_moves_and_costs = false;
                }
            }
            if spec.clear_terrain_start_movement < 0.0 {
                strictly_positive_moves_and_costs = false;
            }
        }

        let mut promo_movement = Vec::new();
        let mut promo_woods_move_cost = Vec::new();
        let mut promo_hills_move_cost = Vec::new();
        let mut promo_amphibious = Vec::new();
        let mut promo_ignore_shores = Vec::new();
        let mut promo_move_after_attack = Vec::new();
        let mut promo_scale_cliffs = Vec::new();
        for (&name, spec) in &rules.promotions {
            let id = name.id() as usize;
            if id >= promo_movement.len() {
                promo_movement.resize(id + 1, 0.0);
                promo_woods_move_cost.resize(id + 1, 0.0);
                promo_hills_move_cost.resize(id + 1, 0.0);
                promo_amphibious.resize(id + 1, 0.0);
                promo_ignore_shores.resize(id + 1, 0.0);
                promo_move_after_attack.resize(id + 1, 0.0);
                promo_scale_cliffs.resize(id + 1, 0.0);
            }
            if !spec.effects.is_empty() {
                let mv = spec.effects.get_name(names.movement).unwrap_or(0.0);
                promo_movement[id] = mv;
                if mv < 0.0 {
                    strictly_positive_moves_and_costs = false;
                }
                promo_woods_move_cost[id] =
                    spec.effects.get("woods_move_cost").copied().unwrap_or(0.0);
                promo_hills_move_cost[id] =
                    spec.effects.get("hills_move_cost").copied().unwrap_or(0.0);
                promo_amphibious[id] = spec.effects.get_name(names.amphibious).unwrap_or(0.0);
                promo_ignore_shores[id] = spec.effects.get("ignore_shores").copied().unwrap_or(0.0);
                promo_move_after_attack[id] = spec
                    .effects
                    .get_name(names.move_after_attack)
                    .unwrap_or(0.0);
                promo_scale_cliffs[id] = spec.effects.get_name(names.scale_cliffs).unwrap_or(0.0);
            }
        }

        let mut civ_movement_special = Vec::new();
        let mut civ_movement_first_mask = 0u64;
        let mut civ_knarr_names = Vec::new();
        let mut civ_mana_names = Vec::new();
        let mut civ_knarr_first_mask = 0u64;
        let mut civ_mana_first_mask = 0u64;
        for (civ_name, civ) in &rules.civs {
            let um = if civ.effects.is_empty() {
                0.0
            } else {
                civ.effects.get_name(names.unit_movement).unwrap_or(0.0)
            };
            let lm = if civ.effects.is_empty() {
                0.0
            } else {
                civ.effects
                    .get_name(names.levied_unit_movement)
                    .unwrap_or(0.0)
            };
            if um < 0.0 || lm < 0.0 {
                strictly_positive_moves_and_costs = false;
            }
            if um != 0.0 || lm != 0.0 {
                if let Some(&b) = civ_name.as_bytes().first() {
                    civ_movement_first_mask |= 1u64 << (b & 63);
                }
                civ_movement_special.push(CivMovementSpecial {
                    prefix: civ_prefix8(civ_name.as_bytes()),
                    name: civ_name.as_str().into(),
                    unit_movement: um,
                    levied_unit_movement: lm,
                });
            }
            if civ.ability == "knarr" {
                if let Some(&b) = civ_name.as_bytes().first() {
                    civ_knarr_first_mask |= 1u64 << (b & 63);
                }
                civ_knarr_names.push((civ_prefix8(civ_name.as_bytes()), civ_name.as_str().into()));
            }
            if civ.ability == "mana" {
                if let Some(&b) = civ_name.as_bytes().first() {
                    civ_mana_first_mask |= 1u64 << (b & 63);
                }
                civ_mana_names.push((civ_prefix8(civ_name.as_bytes()), civ_name.as_str().into()));
            }
        }
        let rules_grant_knarr = rules.effect_index.grants_ability("knarr");
        let rules_grant_mana = rules.effect_index.grants_ability("mana");
        let ocean_nav_tree = MovementTreeEffect::from_rules(rules, names.ocean_navigation);
        let naval_move_tree = MovementTreeEffect::from_rules(rules, names.naval_movement);
        let embarked_move_tree = MovementTreeEffect::from_rules(rules, names.embarked_movement);
        let gdr_move_tree = MovementTreeEffect::from_rules(rules, names.gdr_movement);
        let builder_embark_tree = MovementTreeEffect::from_rules(rules, names.builder_embark);
        let trader_embark_tree = MovementTreeEffect::from_rules(rules, names.trader_embark);
        let land_embark_tree = MovementTreeEffect::from_rules(rules, names.land_unit_embark);
        let mut naval_move_wonders = Vec::new();
        let mut guru_adj_wonders = Vec::new();
        for (&wonder_name, spec) in &rules.wonders {
            if let Some(bonus) = spec.effects.get_name(names.naval_movement) {
                if bonus != 0.0 {
                    naval_move_wonders.push((wonder_name, bonus));
                }
            }
            if let Some(bonus) = spec
                .effects
                .get_name(names.guru_adjacent_religious_movement)
            {
                if bonus != 0.0 {
                    guru_adj_wonders.push((wonder_name, bonus));
                }
            }
        }
        if strictly_positive_moves_and_costs {
            for spec in rules.techs.values().chain(rules.civics.values()) {
                if spec.effects.get("naval_movement").copied().unwrap_or(0.0) < 0.0
                    || spec
                        .effects
                        .get("embarked_movement")
                        .copied()
                        .unwrap_or(0.0)
                        < 0.0
                    || spec.effects.get("gdr_movement").copied().unwrap_or(0.0) < 0.0
                {
                    strictly_positive_moves_and_costs = false;
                    break;
                }
            }
        }

        let (min_non_road_step_cost, min_road_step_cost) =
            if strictly_positive_moves_and_costs && min_terrain_cost.is_finite() {
                let non_road = min_terrain_cost.min(1.0);
                (non_road, non_road.min(0.25))
            } else {
                (0.0, 0.0)
            };

        let imp_unlock_bits = |imp: Name| -> (u128, u128, bool) {
            let Some(spec) = rules.improvements.get_interned(imp) else {
                return (0, 0, false);
            };
            let (tm, tok) = match spec.tech {
                None => (0u128, true),
                Some(t) => match rules.techs.position_of(t) {
                    Some(idx) if idx < 128 => (1u128 << idx, true),
                    _ => (0, false),
                },
            };
            let (cm, cok) = match spec.civic {
                None => (0u128, true),
                Some(c) => match rules.civics.position_of(c) {
                    Some(idx) if idx < 128 => (1u128 << idx, true),
                    _ => (0, false),
                },
            };
            (tm, cm, tok && cok)
        };
        let ski_resort_bits = imp_unlock_bits(names.ski_resort);
        let qhapaq_nan_bits = imp_unlock_bits(names.qhapaq_nan);
        let mountain_tunnel_bits = imp_unlock_bits(names.mountain_tunnel);
        let shipbuilding_bit = match rules.techs.position_of(names.shipbuilding) {
            Some(idx) if idx < 128 => (1u128 << idx, true),
            _ => (0, false),
        };

        Self {
            terrain_flags,
            terrain_move_cost,
            feature_impassable,
            feature_move_cost,
            improvement_move_cost: rules
                .improvements
                .iter()
                .filter_map(|(&name, spec)| {
                    let change = *spec.effects.get("movement_change")?;
                    Some((name, change))
                })
                .collect(),
            passage_improvement,
            district_flags,
            wonder_naval_passage,
            unit_class_flags,
            unit_class_id,
            unit_moves,
            unit_clear_terrain_start_movement,
            unit_woods_move_cost,
            unit_hills_move_cost,
            promo_movement,
            promo_woods_move_cost,
            promo_hills_move_cost,
            promo_amphibious,
            promo_ignore_shores,
            promo_move_after_attack,
            promo_scale_cliffs,
            unit_support_adj_movement,
            any_support_adj_movement,
            civ_movement_special: civ_movement_special.into_boxed_slice(),
            civ_movement_first_mask,
            civ_knarr_names: civ_knarr_names.into_boxed_slice(),
            civ_mana_names: civ_mana_names.into_boxed_slice(),
            civ_knarr_first_mask,
            civ_mana_first_mask,
            rules_grant_knarr,
            rules_grant_mana,
            ocean_nav_tree,
            naval_move_tree,
            embarked_move_tree,
            gdr_move_tree,
            builder_embark_tree,
            trader_embark_tree,
            land_embark_tree,
            naval_move_wonders: naval_move_wonders.into_boxed_slice(),
            guru_adj_wonders: guru_adj_wonders.into_boxed_slice(),
            strictly_positive_moves_and_costs,
            min_non_road_step_cost,
            min_road_step_cost,
            golden_gate_bridge: names.golden_gate_bridge,
            ski_resort_bits,
            qhapaq_nan_bits,
            mountain_tunnel_bits,
            shipbuilding_bit,
        }
    }

    #[inline]
    pub(crate) fn is_water(&self, tile: &Tile) -> bool {
        (self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0)
            & MOV_T_WATER)
            != 0
    }

    #[inline]
    pub(crate) fn is_unknown(&self, tile: &Tile) -> bool {
        (self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0)
            & MOV_T_UNKNOWN)
            != 0
    }

    #[cold]
    #[inline(never)]
    fn terrain_move_cost_fallback(rules: &crate::rules::Rules, terrain: Name) -> f64 {
        rules.terrains[terrain].move_cost
    }

    #[cold]
    #[inline(never)]
    fn feature_move_cost_fallback(rules: &crate::rules::Rules, feature: Name) -> f64 {
        rules.features[feature].move_cost
    }

    #[inline]
    fn feature_slows(&self, rules: &crate::rules::Rules, feature: Name) -> f64 {
        self.feature_move_cost
            .get(feature.id() as usize)
            .copied()
            .unwrap_or_else(|| Self::feature_move_cost_fallback(rules, feature))
    }

    #[inline]
    pub(crate) fn move_cost(&self, rules: &crate::rules::Rules, t: &Tile) -> f64 {
        let tid = t.terrain.id() as usize;
        let mut c = if tid < self.terrain_move_cost.len() {
            self.terrain_move_cost[tid]
        } else {
            Self::terrain_move_cost_fallback(rules, t.terrain)
        };
        if t.hills {
            c += 1.0;
        }
        if let Some(f) = t.feature {
            let fid = f.id() as usize;
            c += if fid < self.feature_move_cost.len() {
                self.feature_move_cost[fid]
            } else {
                Self::feature_move_cost_fallback(rules, f)
            };
        }
        if let Some(improvement) = t.improvement {
            for &(name, change) in &self.improvement_move_cost {
                if name == improvement {
                    c += change;
                }
            }
        }
        c
    }

    #[inline]
    fn district_is_defensible(&self, district: Name) -> bool {
        (self
            .district_flags
            .get(district.id() as usize)
            .copied()
            .unwrap_or(0)
            & MOV_D_DEFENSIBLE)
            != 0
    }

    #[inline]
    fn unit_flags_u16(&self, kind: Name) -> u16 {
        self.unit_class_flags
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub(super) fn unit_flags(&self, kind: Name) -> u8 {
        self.unit_flags_u16(kind) as u8
    }

    #[inline]
    fn unit_moves(&self, kind: Name) -> f64 {
        self.unit_moves
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(0.0)
    }

    #[inline]
    fn unit_clear_terrain_start_movement(&self, kind: Name) -> f64 {
        self.unit_clear_terrain_start_movement
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(0.0)
    }

    #[inline]
    fn unit_woods_move_cost(&self, kind: Name) -> f64 {
        self.unit_woods_move_cost
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(0.0)
    }

    #[inline]
    fn unit_hills_move_cost(&self, kind: Name) -> f64 {
        self.unit_hills_move_cost
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(0.0)
    }

    #[inline]
    fn promo_sum(table: &[f64], promotions: &BTreeSet<Name>) -> f64 {
        if promotions.is_empty() {
            return 0.0;
        }
        let mut total = 0.0;
        for &promo in promotions {
            total += table.get(promo.id() as usize).copied().unwrap_or(0.0);
        }
        total
    }

    #[inline]
    fn is_embarked_on(&self, unit: &Unit, tile: &Tile) -> bool {
        if let Some((observed_at, embarked)) = unit.host_embarked {
            if observed_at == tile.pos {
                return embarked;
            }
        }
        (self.unit_flags(unit.kind) & MOV_U_EMBARKS) != 0
            && self.is_water(tile)
            && tile.wonder != Some(self.golden_gate_bridge)
    }

    #[inline]
    fn is_passable_non_water(&self, tile: &Tile) -> bool {
        let tf = self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0);
        if tf & MOV_T_WATER != 0 {
            return false;
        }
        if tf & MOV_T_UNKNOWN != 0 {
            return tile.assumed_traversable;
        }
        (tf & MOV_T_PASSABLE != 0)
            && !tile.feature.is_some_and(|feature| {
                self.feature_impassable
                    .get(feature.id() as usize)
                    .copied()
                    .unwrap_or(false)
            })
    }

    #[inline]
    fn shares_stacking_layer_kinds(&self, a: Name, b: Name) -> Option<bool> {
        let ca = self
            .unit_class_id
            .get(a.id() as usize)
            .copied()
            .unwrap_or(0);
        let cb = self
            .unit_class_id
            .get(b.id() as usize)
            .copied()
            .unwrap_or(0);
        if ca == 0 || cb == 0 {
            return None;
        }
        if ca == TRADER_CLASS || cb == TRADER_CLASS {
            return Some(false);
        }
        let bf = self.unit_flags(b);
        if (bf & MOV_U_AIR) != 0 {
            return Some(false);
        }
        if ca != cb {
            return Some(false);
        }
        let af = self.unit_flags(a);
        let separate_military =
            (af & MOV_U_MILITARY) != 0 && ((af & MOV_U_SEA) != 0) != ((bf & MOV_U_SEA) != 0);
        Some(!separate_military)
    }

    #[cold]
    #[inline(never)]
    fn class_can_traverse_slow(
        &self,
        game: Option<&Game>,
        class: TraversalClass,
        tile: &Tile,
        tf: u8,
        has_city: bool,
    ) -> bool {
        let passable = (tf & MOV_T_PASSABLE != 0)
            && !tile.feature.is_some_and(|feature| {
                self.feature_impassable
                    .get(feature.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
        if !passable && !((tf & MOV_T_MOUNTAIN != 0) && class.mountain) {
            let improvement_passage = !tile.pillaged
                && tile.improvement.is_some_and(|improvement| match game {
                    Some(game) => game
                        .passage_improvements()
                        .get(improvement.id() as usize)
                        .copied()
                        .unwrap_or(false),
                    None => self
                        .passage_improvement
                        .get(improvement.id() as usize)
                        .copied()
                        .unwrap_or(false),
                });
            if !improvement_passage {
                return false;
            }
        }
        let water = tf & MOV_T_WATER != 0;
        if water && (tf & MOV_T_OCEAN != 0) && !class.ocean {
            return false;
        }
        if class.sea {
            water
                || has_city
                || (!tile.pillaged
                    && tile.district.is_some_and(|district| {
                        (self
                            .district_flags
                            .get(district.id() as usize)
                            .copied()
                            .unwrap_or(0)
                            & MOV_D_NAVAL_PASSAGE)
                            != 0
                    }))
                || tile.wonder.is_some_and(|wonder| {
                    self.wonder_naval_passage
                        .get(wonder.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
        } else {
            !water || class.embark || tile.wonder == Some(self.golden_gate_bridge)
        }
    }

    #[inline]
    fn class_can_traverse_with_city(
        &self,
        game: Option<&Game>,
        class: TraversalClass,
        tile: &Tile,
        has_city: impl FnOnce() -> bool,
    ) -> bool {
        let tf = self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0);
        if !class.sea {
            if (tf & (MOV_T_UNKNOWN | MOV_T_WATER | MOV_T_PASSABLE)) == MOV_T_PASSABLE
                && !tile.feature.is_some_and(|feature| {
                    self.feature_impassable
                        .get(feature.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
            {
                return true;
            }
            if (tf & MOV_T_UNKNOWN) != 0 {
                return tile.assumed_traversable;
            }
            if (tf & MOV_T_WATER) != 0 {
                if !class.embark && tile.wonder != Some(self.golden_gate_bridge) {
                    return false;
                }
                if (tf & MOV_T_OCEAN) != 0 && !class.ocean {
                    return false;
                }
                if class.embark
                    && (tf & MOV_T_PASSABLE) != 0
                    && !tile.feature.is_some_and(|feature| {
                        self.feature_impassable
                            .get(feature.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    })
                {
                    return true;
                }
            } else if (tf & MOV_T_PASSABLE) == 0 && !class.mountain && tile.improvement.is_none() {
                return false;
            }
        } else {
            if (tf & (MOV_T_UNKNOWN | MOV_T_WATER | MOV_T_PASSABLE))
                == (MOV_T_WATER | MOV_T_PASSABLE)
                && (class.ocean || (tf & MOV_T_OCEAN) == 0)
                && !tile.feature.is_some_and(|feature| {
                    self.feature_impassable
                        .get(feature.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
            {
                return true;
            }
            if (tf & MOV_T_UNKNOWN) != 0 {
                return tile.assumed_traversable || tile.assumed_navigable;
            }
            if (tf & MOV_T_WATER) != 0 {
                if (tf & MOV_T_OCEAN) != 0 && !class.ocean {
                    return false;
                }
            } else if tile.district.is_none() && tile.wonder.is_none() {
                if !has_city() {
                    return false;
                }
                return self.class_can_traverse_slow(game, class, tile, tf, true);
            } else {
                return self.class_can_traverse_slow(game, class, tile, tf, has_city());
            }
        }
        self.class_can_traverse_slow(game, class, tile, tf, false)
    }

    #[inline]
    pub(super) fn can_traverse_indexed(
        &self,
        class: TraversalClass,
        index: usize,
        tile: &Tile,
        city_slots: &[u32],
    ) -> bool {
        self.class_can_traverse_with_city(None, class, tile, || {
            pos_map::CityIndex::names_a_city(city_slots.get(index))
        })
    }

    pub(super) fn fill_traversable_slice(
        &self,
        class: TraversalClass,
        tiles: &[Tile],
        city_slots: &[u32],
    ) -> Vec<u8> {
        let mut out = Vec::with_capacity(tiles.len());
        self.fill_traversable_slice_into(class, tiles, city_slots, &mut out);
        out
    }

    pub(super) fn fill_traversable_slice_into(
        &self,
        class: TraversalClass,
        tiles: &[Tile],
        city_slots: &[u32],
        out: &mut Vec<u8>,
    ) {
        out.clear();
        out.reserve(tiles.len());
        let terrain_flags = self.terrain_flags.as_slice();
        let feature_impassable = self.feature_impassable.as_slice();
        let passage_improvement = self.passage_improvement.as_slice();
        let can_mountain = class.mountain;
        let can_ocean = class.ocean;
        if !class.sea {
            const LAND_NEVER: u8 = 0;
            const LAND_ALWAYS: u8 = 1;
            const LAND_UNKNOWN: u8 = 2;
            const LAND_PASSABLE: u8 = 3;
            const LAND_IMPASSABLE: u8 = 4;
            const LAND_WATER_GGB: u8 = 5;

            let can_embark = class.embark;
            let ggb = Some(self.golden_gate_bridge);
            let mut mode_stack = [LAND_IMPASSABLE; 64];
            let mut mode_heap = Vec::new();
            let modes: &mut [u8] = if terrain_flags.len() <= mode_stack.len() {
                &mut mode_stack[..terrain_flags.len()]
            } else {
                mode_heap.resize(terrain_flags.len(), LAND_IMPASSABLE);
                &mut mode_heap
            };
            for (dst, &tf) in modes.iter_mut().zip(terrain_flags.iter()) {
                *dst = if (tf & MOV_T_UNKNOWN) != 0 {
                    LAND_UNKNOWN
                } else if (tf & MOV_T_WATER) != 0 {
                    if (tf & MOV_T_OCEAN) != 0 && !can_ocean {
                        LAND_NEVER
                    } else if !can_embark {
                        LAND_WATER_GGB
                    } else if (tf & MOV_T_PASSABLE) != 0 {
                        LAND_PASSABLE
                    } else {
                        LAND_IMPASSABLE
                    }
                } else if (tf & MOV_T_MOUNTAIN) != 0 && can_mountain {
                    LAND_ALWAYS
                } else if (tf & MOV_T_PASSABLE) != 0 {
                    LAND_PASSABLE
                } else {
                    LAND_IMPASSABLE
                };
            }
            let modes: &[u8] = modes;
            for tile in tiles {
                let mode = modes
                    .get(tile.terrain.id() as usize)
                    .copied()
                    .unwrap_or(LAND_IMPASSABLE);
                let ok = match mode {
                    LAND_NEVER => false,
                    LAND_ALWAYS => true,
                    LAND_UNKNOWN => tile.assumed_traversable,
                    LAND_PASSABLE => {
                        let passable = !tile.feature.is_some_and(|feature| {
                            feature_impassable
                                .get(feature.id() as usize)
                                .copied()
                                .unwrap_or(false)
                        });
                        passable
                            || (!tile.pillaged
                                && tile.improvement.is_some_and(|improvement| {
                                    passage_improvement
                                        .get(improvement.id() as usize)
                                        .copied()
                                        .unwrap_or(false)
                                }))
                    }
                    LAND_WATER_GGB => {
                        if tile.wonder != ggb {
                            false
                        } else {
                            let tf = terrain_flags
                                .get(tile.terrain.id() as usize)
                                .copied()
                                .unwrap_or(0);
                            let passable = (tf & MOV_T_PASSABLE != 0)
                                && !tile.feature.is_some_and(|feature| {
                                    feature_impassable
                                        .get(feature.id() as usize)
                                        .copied()
                                        .unwrap_or(false)
                                });
                            passable
                                || (!tile.pillaged
                                    && tile.improvement.is_some_and(|improvement| {
                                        passage_improvement
                                            .get(improvement.id() as usize)
                                            .copied()
                                            .unwrap_or(false)
                                    }))
                        }
                    }
                    _ => {
                        !tile.pillaged
                            && tile.improvement.is_some_and(|improvement| {
                                passage_improvement
                                    .get(improvement.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            })
                    }
                };
                out.push(ok as u8);
            }
        } else {
            const SEA_NEVER: u8 = 0;
            const SEA_UNKNOWN: u8 = 1;
            const SEA_WATER_PASSABLE: u8 = 2;
            const SEA_WATER_IMPASSABLE: u8 = 3;
            const SEA_LAND: u8 = 4;

            let district_flags = self.district_flags.as_slice();
            let wonder_naval_passage = self.wonder_naval_passage.as_slice();
            let mut mode_stack = [SEA_LAND; 64];
            let mut mode_heap = Vec::new();
            let modes: &mut [u8] = if terrain_flags.len() <= mode_stack.len() {
                &mut mode_stack[..terrain_flags.len()]
            } else {
                mode_heap.resize(terrain_flags.len(), SEA_LAND);
                &mut mode_heap
            };
            for (dst, &tf) in modes.iter_mut().zip(terrain_flags.iter()) {
                *dst = if (tf & MOV_T_UNKNOWN) != 0 {
                    SEA_UNKNOWN
                } else if (tf & MOV_T_WATER) != 0 {
                    if (tf & MOV_T_OCEAN) != 0 && !can_ocean {
                        SEA_NEVER
                    } else if (tf & MOV_T_PASSABLE) != 0 {
                        SEA_WATER_PASSABLE
                    } else {
                        SEA_WATER_IMPASSABLE
                    }
                } else {
                    SEA_LAND
                };
            }
            let modes: &[u8] = modes;
            for (index, tile) in tiles.iter().enumerate() {
                let mode = modes
                    .get(tile.terrain.id() as usize)
                    .copied()
                    .unwrap_or(SEA_LAND);
                let ok = match mode {
                    SEA_NEVER => false,
                    SEA_UNKNOWN => tile.assumed_traversable || tile.assumed_navigable,
                    SEA_WATER_PASSABLE => {
                        let passable = !tile.feature.is_some_and(|feature| {
                            feature_impassable
                                .get(feature.id() as usize)
                                .copied()
                                .unwrap_or(false)
                        });
                        passable
                            || (!tile.pillaged
                                && tile.improvement.is_some_and(|improvement| {
                                    passage_improvement
                                        .get(improvement.id() as usize)
                                        .copied()
                                        .unwrap_or(false)
                                }))
                    }
                    SEA_WATER_IMPASSABLE => {
                        !tile.pillaged
                            && tile.improvement.is_some_and(|improvement| {
                                passage_improvement
                                    .get(improvement.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            })
                    }
                    _ => {
                        let sea_ok = pos_map::CityIndex::names_a_city(city_slots.get(index))
                            || (!tile.pillaged
                                && tile.district.is_some_and(|district| {
                                    (district_flags
                                        .get(district.id() as usize)
                                        .copied()
                                        .unwrap_or(0)
                                        & MOV_D_NAVAL_PASSAGE)
                                        != 0
                                }))
                            || tile.wonder.is_some_and(|wonder| {
                                wonder_naval_passage
                                    .get(wonder.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            });
                        if !sea_ok {
                            false
                        } else {
                            let tf = terrain_flags
                                .get(tile.terrain.id() as usize)
                                .copied()
                                .unwrap_or(0);
                            let passable = (tf & MOV_T_PASSABLE != 0)
                                && !tile.feature.is_some_and(|feature| {
                                    feature_impassable
                                        .get(feature.id() as usize)
                                        .copied()
                                        .unwrap_or(false)
                                });
                            passable
                                || ((tf & MOV_T_MOUNTAIN != 0) && can_mountain)
                                || (!tile.pillaged
                                    && tile.improvement.is_some_and(|improvement| {
                                        passage_improvement
                                            .get(improvement.id() as usize)
                                            .copied()
                                            .unwrap_or(false)
                                    }))
                        }
                    }
                };
                out.push(ok as u8);
            }
        }
    }
}

#[inline]
pub(super) fn movement_tables(rules: &crate::rules::Rules) -> &MovementTables {
    rules
        .movement_tables
        .get_or_init(|| MovementTables::build(rules))
}

#[inline]
fn with_movement_tables<R>(rules: &crate::rules::Rules, f: impl FnOnce(&MovementTables) -> R) -> R {
    f(movement_tables(rules))
}

struct MovementNames {
    forest: Name,
    jungle: Name,
    golden_gate_bridge: Name,
    war_cart: Name,
    maryannu_chariot_archer: Name,
    viking_longship: Name,
    berserker: Name,
    settler: Name,
    marsh: Name,
    coast: Name,
    lake: Name,
    giant_death_robot: Name,
    builder: Name,
    military_engineer: Name,
    guru: Name,
    trader: Name,
    rock_band: Name,
    archaeologist: Name,
    aircraft_carrier: Name,
    mountain: Name,
    ocean: Name,
    shipbuilding: Name,
    ski_resort: Name,
    qhapaq_nan: Name,
    mountain_tunnel: Name,
    religious_flat_movement: Name,
    amphibious: Name,
    scale_cliffs: Name,
    movement: Name,
    unit_movement: Name,
    levied_unit_movement: Name,
    naval_movement: Name,
    embarked_movement: Name,
    guru_adjacent_religious_movement: Name,
    gdr_movement: Name,
    ocean_navigation: Name,
    builder_embark: Name,
    trader_embark: Name,
    land_unit_embark: Name,
    move_after_attack: Name,
    archaeologist_open_borders: Name,
    block_foreign_rock_bands: Name,
    naval_passage: Name,
}

#[inline]
fn movement_names() -> &'static MovementNames {
    static NAMES: OnceLock<MovementNames> = OnceLock::new();
    NAMES.get_or_init(|| MovementNames {
        forest: Name::new("forest"),
        jungle: Name::new("jungle"),
        golden_gate_bridge: Name::new("golden_gate_bridge"),
        war_cart: Name::new("war_cart"),
        maryannu_chariot_archer: Name::new("maryannu_chariot_archer"),
        viking_longship: Name::new("viking_longship"),
        berserker: Name::new("berserker"),
        settler: Name::new("settler"),
        marsh: Name::new("marsh"),
        coast: Name::new("coast"),
        lake: Name::new("lake"),
        giant_death_robot: Name::new("giant_death_robot"),
        builder: Name::new("builder"),
        military_engineer: Name::new("military_engineer"),
        guru: Name::new("guru"),
        trader: Name::new("trader"),
        rock_band: Name::new("rock_band"),
        archaeologist: Name::new("archaeologist"),
        aircraft_carrier: Name::new("aircraft_carrier"),
        mountain: Name::new("mountain"),
        ocean: Name::new("ocean"),
        shipbuilding: Name::new("shipbuilding"),
        ski_resort: Name::new("ski_resort"),
        qhapaq_nan: Name::new("qhapaq_nan"),
        mountain_tunnel: Name::new("mountain_tunnel"),
        religious_flat_movement: Name::new("religious_flat_movement"),
        amphibious: Name::new("amphibious"),
        scale_cliffs: Name::new("scale_cliffs"),
        movement: Name::new("movement"),
        unit_movement: Name::new("unit_movement"),
        levied_unit_movement: Name::new("levied_unit_movement"),
        naval_movement: Name::new("naval_movement"),
        embarked_movement: Name::new("embarked_movement"),
        guru_adjacent_religious_movement: Name::new("guru_adjacent_religious_movement"),
        gdr_movement: Name::new("gdr_movement"),
        ocean_navigation: Name::new("ocean_navigation"),
        builder_embark: Name::new("builder_embark"),
        trader_embark: Name::new("trader_embark"),
        land_unit_embark: Name::new("land_unit_embark"),
        move_after_attack: Name::new("move_after_attack"),
        archaeologist_open_borders: Name::new("archaeologist_open_borders"),
        block_foreign_rock_bands: Name::new("block_foreign_rock_bands"),
        naval_passage: Name::new("naval_passage"),
    })
}

#[cfg(test)]
mod flood_tests;

#[cfg(test)]
mod step_price_tests;

/// `GlobalParameters.MOVEMENT_RIVER_COST`: what a crossing adds to the step.
/// A City Center at either end waives it, and so does a route both tiles have
/// that carries `Routes.SupportsBridges` (Medieval and later).
const RIVER_CROSSING_COST: f64 = 2.0;

/// The terrain costs a unit does not pay. See `Game::ground_cost`.
#[derive(Clone, Copy)]
struct GroundWaivers {
    all: bool,
    woods: bool,
    hills: bool,
}

impl GroundWaivers {
    #[inline]
    fn of(terms: &StepTerms) -> Self {
        Self {
            all: terms.ignores_terrain_movement_cost || terms.religious_flat_movement,
            woods: terms.woods_move_cost > 0.0,
            hills: terms.hills_move_cost > 0.0,
        }
    }
}

/// The same square can have a different embarkation state for two units,
/// or for the host's observation and the terrain model.
#[derive(Clone, Copy)]
pub(super) struct StepPosition<'a> {
    tile: &'a Tile,
    pub(super) embarked: bool,
}

#[derive(Clone, Copy)]
enum AllowanceTerrain {
    Ordinary,
    Embarked,
    ClearChariot,
}

/// All destination-dependent inputs to a single unit's movement allowance.
/// The starting tile of the turn, promotions, bonuses and support are fixed
/// throughout a flood.
#[derive(Clone, Copy)]
struct AllowanceConditions {
    terrain: AllowanceTerrain,
    emergency: bool,
    /// Points from [`FavoredGround`], 0 to 2.
    favored: u8,
}

/// Ground that speeds up one civilization's units, or one kind of unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FavoredGround {
    /// `ABILITY_TRIEU_FEATURES`: Vietnam's land units in Woods, Rainforest and
    /// Marsh, 2 on its own land and 1 off it. In 11 live games 2,239 of 2,284
    /// units had the 2, and 482 of 483 the 1; the rest were mostly aircraft.
    Trieu,
    /// `LONGSHIP_FASTER_COAST`: 1 on the coast (110 of 110 live, and none of 30
    /// on Ocean or in a city).
    Longship,
    /// `BERSERKER_FASTER_ENEMY_TERRITORY`: 2 on an enemy's land.
    Berserker,
}

impl Game {
    /// Static terrain/domain portion of unit movement. Occupancy and
    /// diplomacy are checked separately by `can_enter`.
    pub fn unit_can_traverse(&self, uid: u32, pos: Pos) -> bool {
        self.unit_traversal(uid)
            .is_some_and(|class| self.class_can_enter(class, pos))
    }

    /// The unit half of [`Game::unit_can_traverse`]: the class `uid` steps
    /// across tiles as, or `None` for a unit that never steps tile to tile
    /// (absent, or an aircraft, which uses rebase and strike missions).
    ///
    /// Outside a memo scope `traversal_class` is derived afresh on every
    /// call, from the owner's techs and the unit's abilities, so a flood
    /// asking `unit_can_traverse` of every neighbour it expands derived the
    /// same class hundreds of times. Such a flood reads this once and asks
    /// [`Game::class_can_enter`] per tile.
    #[inline]
    pub(crate) fn unit_traversal(&self, uid: u32) -> Option<TraversalClass> {
        let unit = self.units.get(&uid)?;
        self.unit_traversal_for(unit, movement_tables(&self.rules))
    }

    #[inline]
    pub(super) fn unit_traversal_for(
        &self,
        unit: &Unit,
        tables: &MovementTables,
    ) -> Option<TraversalClass> {
        let uflags = tables.unit_flags(unit.kind);
        if (uflags & MOV_U_AIR) != 0 {
            return None;
        }
        crate::game::remembered(&self.query_memo.traversal, unit.id, || {
            Some(self.traversal_class_for(unit, (uflags & MOV_U_SEA) != 0))
        })
    }

    /// Precomputed movement/traversal rule tables for this game's ruleset.
    #[inline]
    pub(crate) fn movement_tables(&self) -> &MovementTables {
        movement_tables(&self.rules)
    }

    /// Lightweight query memo for movement/pathfinding/exploration scopes that
    /// only read traversal, movement, territory access, suzerainty, and
    /// tech/civic tree effects.
    #[inline]
    pub(crate) fn scoped_movement_query_memo(&self) -> QueryMemo<'_> {
        self.movement_query_memo()
    }

    /// City id standing on `index` in `self.map.tiles`, if any.
    #[inline]
    pub(crate) fn city_id_at_index(&self, index: usize) -> Option<u32> {
        self.city_by_pos.get_index(index)
    }

    /// Indexed equivalent of [`Self::class_can_enter`] for floods that already
    /// hold `(index, tile)` in `self.map.tiles` and `tables`.
    #[inline]
    pub(crate) fn class_can_enter_index(
        &self,
        tables: &MovementTables,
        class: TraversalClass,
        index: usize,
        tile: &Tile,
    ) -> bool {
        let city_slots = self.city_by_pos.slots().as_slice();
        tables.class_can_traverse_with_city(None, class, tile, || {
            pos_map::CityIndex::names_a_city(city_slots.get(index))
        })
    }

    /// The tile half of [`Game::unit_can_traverse`]: whether a unit moving
    /// as `class` could stand on `pos`. Delegating to the class predicate
    /// keeps this answer and the cached connectivity regions incapable of
    /// disagreeing.
    #[inline]
    pub(crate) fn class_can_enter(&self, class: TraversalClass, pos: Pos) -> bool {
        self.map
            .get(pos)
            .is_some_and(|tile| self.class_can_traverse(class, tile))
    }

    /// The [`TraversalClass`] a unit moves as, folding its kind and its
    /// owner's unlocks into the flags the tile predicate reads.
    #[inline]
    pub(crate) fn traversal_class(&self, uid: u32) -> TraversalClass {
        // Region queries take an existing unit and have always classified
        // aircraft as non-naval. That does not give them a surface step.
        self.unit_traversal(uid)
            .unwrap_or_else(|| self.traversal_class_for(&self.units[&uid], false))
    }

    /// Every unit flying a patrol right now, as `(owner, tile)`.
    ///
    /// The open-coded scan this replaces sat in `can_enter_past`, which
    /// `flow_past` calls once per neighbour of every tile it expands — so one
    /// unit's movement flood walked `units` hundreds of times to learn a fact
    /// about the whole board. Inside a `&self` query the board cannot change,
    /// so the answer is computed once per memo scope and shared.
    ///
    /// Outside a memo scope there is nothing to hold it against, so it is
    /// rebuilt per call — exactly the work the open-coded scan did, never
    /// more. `query_memo.yields` is the discriminator for "a scope is live",
    /// the same one `query_memo()` itself uses.
    pub(super) fn air_patrols(&self) -> AirPatrols {
        if let Some(cached) = self.query_memo.air_patrols.borrow().as_ref() {
            return Arc::clone(cached);
        }
        let roster = self.units.patrol_epoch();
        let stable = self.query_memo.air_patrols_stable.borrow();
        let reusable = stable
            .as_ref()
            .filter(|(epoch, _)| *epoch == roster)
            .map(|(_, patrols)| Arc::clone(patrols));
        drop(stable);
        let patrols: AirPatrols = reusable.unwrap_or_else(|| {
            let built: AirPatrols = Arc::new(
                self.units
                    .values()
                    .filter(|unit| unit.air_patrol)
                    .filter_map(|unit| unit.air_patrol_pos.map(|pos| (unit.owner, pos)))
                    .collect(),
            );
            *self.query_memo.air_patrols_stable.borrow_mut() = Some((roster, Arc::clone(&built)));
            built
        });
        if self.query_memo.yields.borrow().is_some() {
            *self.query_memo.air_patrols.borrow_mut() = Some(Arc::clone(&patrols));
        }
        patrols
    }

    #[inline]
    fn non_empty_air_patrols(&self) -> Option<AirPatrols> {
        let roster = self.units.patrol_epoch();
        if let Some((_, patrols)) = self
            .query_memo
            .air_patrols_stable
            .borrow()
            .as_ref()
            .filter(|(epoch, _)| *epoch == roster)
        {
            return (!patrols.is_empty()).then(|| Arc::clone(patrols));
        }
        self.non_empty_air_patrols_slow()
    }

    #[cold]
    #[inline(never)]
    fn non_empty_air_patrols_slow(&self) -> Option<AirPatrols> {
        let patrols = self.air_patrols();
        (!patrols.is_empty()).then_some(patrols)
    }

    #[inline]
    fn has_any_air_patrols(&self) -> bool {
        let roster = self.units.patrol_epoch();
        if let Some((_, patrols)) = self
            .query_memo
            .air_patrols_stable
            .borrow()
            .as_ref()
            .filter(|(epoch, _)| *epoch == roster)
        {
            return !patrols.is_empty();
        }
        !self.air_patrols().is_empty()
    }

    #[cold]
    #[inline(never)]
    fn air_patrol_blocks_entry(&self, owner: usize, pos: Pos) -> bool {
        self.non_empty_air_patrols().is_some_and(|patrols| {
            patrols.iter().any(|&(patrol_owner, at)| {
                at == pos && patrol_owner != owner && self.is_at_war(owner, patrol_owner)
            })
        })
    }

    /// `true` at `Name::id` for every improvement whose `passage` effect is
    /// positive — the test `class_can_traverse` makes per tile.
    ///
    /// Sized to the largest improvement id, so an id past the end simply names
    /// something that is not an improvement and reads `false`, which is what
    /// the `BTreeMap` miss it replaces returned.
    pub(super) fn passage_improvements(&self) -> PassageTable {
        if let Some(cached) = self.query_memo.passage_improvements.borrow().as_ref() {
            return Arc::clone(cached);
        }
        let table = Arc::clone(&movement_tables(&self.rules).passage_improvement);
        if self.query_memo.yields.borrow().is_some() {
            *self.query_memo.passage_improvements.borrow_mut() = Some(Arc::clone(&table));
        }
        table
    }

    /// The unit's half of a step cost, from the memo when a scope is live.
    ///
    /// `flow_past` calls `unit_step_cost` once per neighbour of every tile it
    /// expands, and three of that function's five tests name only the unit —
    /// each one a `BTreeMap<String, f64>` descent, a `memcmp` per level, for
    /// an answer the flood cannot change. So, exactly as
    /// [`Game::traversal_class`] already does for the same reason, they are
    /// derived once per unit per memo scope.
    ///
    /// Outside a memo scope there is nothing to hold the answer against, so it
    /// is rebuilt per call — precisely the work the open-coded version did,
    /// never more. That "never more" is why the three groups of
    /// [`MovementProfile`] are separate: see its documentation.
    pub(super) fn step_terms(&self, unit: &Unit) -> StepTerms {
        self.step_terms_with_tables(unit, movement_tables(&self.rules))
    }

    #[cold]
    #[inline(never)]
    fn player_has_ability_slow(&self, pid: usize, ability: &str) -> bool {
        self.has_ability(pid, ability)
    }

    #[inline]
    fn player_has_knarr(&self, pid: usize, tables: &MovementTables) -> bool {
        let Some(p) = self.players.get(pid) else {
            return false;
        };
        if p.civ
            .as_bytes()
            .first()
            .is_some_and(|&b| (tables.civ_knarr_first_mask & (1u64 << (b & 63))) != 0)
            && tables
                .civ_knarr_names
                .iter()
                .any(|(prefix, full)| matches_civ_prefix(&p.civ, *prefix, full))
            && self.uses_civ6_content(pid)
        {
            return true;
        }
        if !tables.rules_grant_knarr && p.attached_modifiers.is_empty() {
            return false;
        }
        self.player_has_ability_slow(pid, "knarr")
    }

    /// `EFFECT_ADJUST_UNIT_IGNORE_SHORES`, promotions aside: every row imported
    /// into `data/modifiers.json` (`redcoat_disembark` on `data/units.json`,
    /// `knarr_ignore_embark_disembark_cost` on Norway,
    /// `mediterranean_colonies_ignore_embark_disembark_cost` on Phoenicia,
    /// `gitarja_religious_no_embark_disembark_cost` on Indonesia, plus any
    /// runtime `player_units` attachment), with a fallback to custom-mod
    /// `knarr` abilities.
    fn unit_ignores_shores(&self, unit: &Unit, tables: &MovementTables) -> bool {
        (tables.unit_flags_u16(unit.kind) & MOV_U16_IGNORE_SHORES) != 0
            || self.unit_ignores_shores_from_modifiers(unit)
            || self.player_has_knarr(unit.owner, tables)
    }

    /// `ABILITY_MEDITERRANEAN_COLONIES`: 2 more Movement embarked, and no price
    /// for boarding or landing.
    #[inline]
    fn is_phoenician_settler(&self, unit: &Unit) -> bool {
        unit.kind == movement_names().settler
            && self.players[unit.owner].civ.starts_with('P')
            && self.has_ability(unit.owner, "mediterranean_colonies")
    }

    #[inline]
    fn player_has_mana(&self, pid: usize, tables: &MovementTables) -> bool {
        let Some(p) = self.players.get(pid) else {
            return false;
        };
        if p.civ
            .as_bytes()
            .first()
            .is_some_and(|&b| (tables.civ_mana_first_mask & (1u64 << (b & 63))) != 0)
            && tables
                .civ_mana_names
                .iter()
                .any(|(prefix, full)| matches_civ_prefix(&p.civ, *prefix, full))
            && self.uses_civ6_content(pid)
        {
            return true;
        }
        if !tables.rules_grant_mana && p.attached_modifiers.is_empty() {
            return false;
        }
        self.player_has_ability_slow(pid, "mana")
    }

    #[inline]
    fn eval_movement_tree_effect(
        &self,
        pid: usize,
        cached: Option<&MovementTreeEffect>,
        effect: Name,
    ) -> f64 {
        #[cfg(not(test))]
        if let Some(src) = cached {
            if let Some((tb, cb)) = self.player_tech_civic_bits(pid) {
                return src.eval(tb, cb);
            }
        }
        #[cfg(test)]
        let _ = cached;
        self.tree_effect(pid, effect)
    }

    fn step_terms_with_tables(&self, unit: &Unit, tables: &MovementTables) -> StepTerms {
        let memo_active = {
            let guard = self.query_memo.movement.borrow();
            if let Some(memo) = guard.as_ref() {
                if let Some(terms) = memo.get(&unit.id).and_then(|profile| profile.step) {
                    return terms;
                }
                true
            } else {
                false
            }
        };
        let names = movement_names();
        let uflags = tables.unit_flags(unit.kind);
        let terms = StepTerms {
            religious_flat_movement: (uflags & MOV_U_RELIGIOUS) != 0
                && self.own_religion_effect(unit.owner, names.religious_flat_movement) > 0.0,
            ignores_terrain_movement_cost: (uflags & MOV_U_IGNORES_TERRAIN) != 0
                || self.unit_ignores_terrain_from_modifiers(unit),
            ignores_river_movement_cost: (uflags & MOV_U_IGNORES_RIVER) != 0,
            woods_move_cost: tables.unit_woods_move_cost(unit.kind)
                + MovementTables::promo_sum(&tables.promo_woods_move_cost, &unit.promotions)
                + self.unit_woods_move_cost_from_modifiers(unit),
            hills_move_cost: tables.unit_hills_move_cost(unit.kind)
                + MovementTables::promo_sum(&tables.promo_hills_move_cost, &unit.promotions)
                + self.unit_hills_move_cost_from_modifiers(unit),
            amphibious: MovementTables::promo_sum(&tables.promo_amphibious, &unit.promotions),
            ignores_shores: ((uflags & MOV_U_EMBARKS) != 0 || unit.host_embarked.is_some())
                && (MovementTables::promo_sum(&tables.promo_ignore_shores, &unit.promotions) > 0.0
                    || self.unit_ignores_shores(unit, tables)),
        };
        if memo_active {
            if let Some(memo) = self.query_memo.movement.borrow_mut().as_mut() {
                memo.entry(unit.id).or_default().step = Some(terms);
            }
        }
        terms
    }

    /// The tile-independent terms of a unit's movement allowance.
    ///
    /// `flow_past` re-derives the allowance at every neighbour it relaxes, and
    /// the support aura alone sweeps the occupancy of seven tiles to find out
    /// whether anything is standing next to a unit that has not moved.
    fn move_terms_with_tables(
        &self,
        unit: &Unit,
        tables: &MovementTables,
        origin_idx: Option<usize>,
    ) -> MoveTerms {
        let memo_active = {
            let guard = self.query_memo.movement.borrow();
            if let Some(memo) = guard.as_ref() {
                if let Some(terms) = memo.get(&unit.id).and_then(|profile| profile.moves) {
                    return terms;
                }
                true
            } else {
                false
            }
        };
        let names = movement_names();
        let uflags = tables.unit_flags(unit.kind);
        let is_religious = (uflags & MOV_U_RELIGIOUS) != 0;
        let owner_player = &self.players[unit.owner];
        let civilization_movement = if !owner_player.is_minor
            && !owner_player.is_barbarian
            && owner_player
                .civ
                .as_bytes()
                .first()
                .is_some_and(|&b| (tables.civ_movement_first_mask & (1u64 << (b & 63))) != 0)
        {
            let civ_str = owner_player.civ.as_str();
            let (um, lm) = tables
                .civ_movement_special
                .iter()
                .find(|entry| matches_civ_prefix(civ_str, entry.prefix, &entry.name))
                .map_or((0.0, 0.0), |entry| {
                    (entry.unit_movement, entry.levied_unit_movement)
                });
            if (um != 0.0 || lm != 0.0) && self.uses_civ6_content(unit.owner) {
                um + if unit.levied_from.is_some() { lm } else { 0.0 }
            } else {
                0.0
            }
        } else {
            0.0
        };
        let mut resolved_origin: Option<Option<usize>> = origin_idx.map(Some);
        let mut origin_index = || -> Option<usize> {
            *resolved_origin.get_or_insert_with(|| self.map.tiles.index_of(unit.pos))
        };
        // `SUPPLY_CONVOY_MOVEMENT_REQUIREMENTS` names land units, embarked ones
        // too. Live, 11 of 110 ships beside a Convoy had its 1.
        let adjacent_movement = if !tables.any_support_adj_movement || (uflags & MOV_U_SEA) != 0 {
            0.0
        } else {
            let mask = self.units.support_owners_mask(&self.rules);
            let bit = if unit.owner < 63 {
                1u64 << unit.owner
            } else {
                1u64 << 63
            };
            if mask & bit == 0 {
                0.0
            } else if let Some(origin) = origin_index() {
                let mut best = 0.0f64;
                let adj_tbl = tables.unit_support_adj_movement.as_slice();
                let origin_occ = self.occ.get_index(origin);
                if !origin_occ.is_empty() {
                    for &other in origin_occ {
                        if other == unit.id {
                            let val = adj_tbl.get(unit.kind.id() as usize).copied().unwrap_or(0.0);
                            if val > best {
                                best = val;
                            }
                            continue;
                        }
                        let u = &self.units[&other];
                        if u.owner == unit.owner {
                            let val = adj_tbl.get(u.kind.id() as usize).copied().unwrap_or(0.0);
                            if val > best {
                                best = val;
                            }
                        }
                    }
                }
                let fallback_nbrs;
                let nbr_slice = match self.map.cached_neighbor_indices() {
                    Some(adj) => adj[origin].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(origin);
                        fallback_nbrs.as_slice()
                    }
                };
                for &neighbor in nbr_slice {
                    let occ = self.occ.get_index(neighbor as usize);
                    if !occ.is_empty() {
                        for &other in occ {
                            let u = &self.units[&other];
                            if u.owner == unit.owner {
                                let val = adj_tbl.get(u.kind.id() as usize).copied().unwrap_or(0.0);
                                if val > best {
                                    best = val;
                                }
                            }
                        }
                    }
                }
                best
            } else {
                self.adjacent_support_effect(unit, "adjacent_movement")
            }
        };
        let terms = MoveTerms {
            promotion_movement: MovementTables::promo_sum(&tables.promo_movement, &unit.promotions),
            civilization_movement,
            guru_adjacent: is_religious
                && self.cities.player_has_any_wonder(unit.owner)
                && origin_index().is_some_and(|origin| {
                    let has_guru = |slot: usize| {
                        self.occ.get_index(slot).iter().any(|&other| {
                            if other == unit.id {
                                return unit.kind == names.guru;
                            }
                            let u = &self.units[&other];
                            u.owner == unit.owner
                                && u.kind == names.guru
                                && u.religion == unit.religion
                        })
                    };
                    if has_guru(origin) {
                        return true;
                    }
                    let fallback_nbrs;
                    let nbr_slice = match self.map.cached_neighbor_indices() {
                        Some(adj) => adj[origin].as_slice(),
                        None => {
                            fallback_nbrs = self.map.neighbor_indices(origin);
                            fallback_nbrs.as_slice()
                        }
                    };
                    nbr_slice
                        .iter()
                        .any(|&neighbor| has_guru(neighbor as usize))
                }),
            monumentality_builder: unit.kind == names.builder
                && !owner_player.dedications.is_empty()
                && self.dedication_active(unit.owner, "monumentality"),
            exodus_religious: is_religious
                && !owner_player.dedications.is_empty()
                && self.dedication_active(unit.owner, "exodus_of_the_evangelists"),
            adjacent_movement,
        };
        if memo_active {
            if let Some(memo) = self.query_memo.movement.borrow_mut().as_mut() {
                memo.entry(unit.id).or_default().moves = Some(terms);
            }
        }
        terms
    }

    #[inline]
    fn eval_movement_wonder_effect(&self, pid: usize, wonders: &[(Name, f64)]) -> f64 {
        if wonders.is_empty() || !self.cities.player_has_any_wonder(pid) {
            return 0.0;
        }
        self.cities.with_ids_for_owner(pid, |ids| {
            let mut total = 0.0;
            if let [(target, bonus)] = wonders {
                for &cid in ids {
                    if let Some(city) = self.cities.get(&cid) {
                        if !city.wonders.is_empty() && city.wonders.contains_key(target) {
                            total += *bonus;
                        }
                    }
                }
            } else {
                for &cid in ids {
                    if let Some(city) = self.cities.get(&cid) {
                        if !city.wonders.is_empty() {
                            for wonder in city.wonders.keys() {
                                if let Some(&(_, bonus)) =
                                    wonders.iter().find(|(name, _)| name == wonder)
                                {
                                    total += bonus;
                                }
                            }
                        }
                    }
                }
            }
            total
        })
    }

    /// The movement unlocks a naval or embarked unit adds. Derived only from
    /// inside that branch, so a land unit on land never pays for it.
    pub(super) fn naval_move_terms(&self, unit: &Unit) -> NavalMoveTerms {
        let memo_active = {
            let guard = self.query_memo.movement.borrow();
            if let Some(memo) = guard.as_ref() {
                if let Some(terms) = memo.get(&unit.id).and_then(|profile| profile.naval) {
                    return terms;
                }
                true
            } else {
                false
            }
        };
        let names = movement_names();
        let tables = movement_tables(&self.rules);
        #[cfg(not(test))]
        let bits = self.player_tech_civic_bits(unit.owner);
        #[cfg(not(test))]
        let (naval_movement_tree, embarked_movement_tree) = match bits {
            Some((tb, cb)) => (
                match tables.naval_move_tree.as_ref() {
                    Some(src) => src.eval(tb, cb),
                    None => self.tree_effect(unit.owner, names.naval_movement),
                },
                match tables.embarked_move_tree.as_ref() {
                    Some(src) => src.eval(tb, cb),
                    None => self.tree_effect(unit.owner, names.embarked_movement),
                },
            ),
            None => (
                self.tree_effect(unit.owner, names.naval_movement),
                self.tree_effect(unit.owner, names.embarked_movement),
            ),
        };
        #[cfg(test)]
        let (naval_movement_tree, embarked_movement_tree) = (
            self.tree_effect(unit.owner, names.naval_movement),
            self.tree_effect(unit.owner, names.embarked_movement),
        );
        // `COMMEMORATION_EXPLORATION_GA_SEA_MOVEMENT` for a naval unit and
        // `..._EMBARKED_MOVEMENT` for an embarked one, 2 each: a unit is one or
        // the other, so it has the 2 once.
        let exploration_age = if !self.players[unit.owner].dedications.is_empty()
            && self.dedication_active(unit.owner, "hic_sunt_dracones")
        {
            2.0
        } else {
            0.0
        };
        let terms = NavalMoveTerms {
            naval_movement_tree,
            embarked_movement_tree,
            exploration_age,
            embarks_faster: self.player_has_mana(unit.owner, tables)
                || self.is_phoenician_settler(unit),
            naval_movement_wonder: self
                .eval_movement_wonder_effect(unit.owner, &tables.naval_move_wonders),
            raider_card: if (tables.unit_flags_u16(unit.kind) & MOV_U16_NAVAL_RAIDER) != 0 {
                self.policy_effect(unit.owner, crate::name!("naval_raider_movement"))
            } else {
                0.0
            },
        };
        if memo_active {
            if let Some(memo) = self.query_memo.movement.borrow_mut().as_mut() {
                memo.entry(unit.id).or_default().naval = Some(terms);
            }
        }
        terms
    }

    /// Leif Erikson, `EFFECT_ADJUST_UNIT_VALID_TERRAIN`: his nation's ships,
    /// and not its embarked units, sail Ocean without the technology.
    #[inline]
    pub(crate) fn erikson_opened_the_ocean(&self, pid: usize) -> bool {
        self.players[pid].counters.has_seafarer_rules()
            && self.great_person_bonus(pid, "great_person:naval_ocean_access") > 0.0
    }

    /// A unit's traversal class costs a ruleset effect sum over every tech
    /// and civic it owns plus two improvement unlocks, and a route search
    /// asks for it once per tile it examines — hence the memo above.
    pub(super) fn traversal_class_for(&self, unit: &Unit, sea: bool) -> TraversalClass {
        let names = movement_names();
        let tables = movement_tables(&self.rules);
        // Cartography is the stock gate for every naval and embarked unit.
        // Knarr substitutes Shipbuilding for Norway, for ships and embarked
        // units alike; Mana lets Māori cross Ocean from the opening turn.
        let crosses_without_research =
            unit.kind == names.giant_death_robot || self.player_has_mana(unit.owner, tables);
        let is_builder = unit.kind == names.builder;
        let is_mil_eng = !is_builder && unit.kind == names.military_engineer;
        let owner_player = &self.players[unit.owner];
        let bits = if owner_player.techs.is_empty() && owner_player.civics.is_empty() {
            Some((0u128, 0u128))
        } else if crosses_without_research && !(is_builder || is_mil_eng) {
            None
        } else {
            self.player_tech_civic_bits(unit.owner)
        };
        let ocean = crosses_without_research
            || {
                #[cfg(not(test))]
                {
                    match (tables.ocean_nav_tree.as_ref(), bits) {
                        (Some(src), Some((tb, cb))) => src.is_positive(tb, cb),
                        _ => self.tree_effect(unit.owner, names.ocean_navigation) > 0.0,
                    }
                }
                #[cfg(test)]
                {
                    self.tree_effect(unit.owner, names.ocean_navigation) > 0.0
                }
            }
            || (self.player_has_knarr(unit.owner, tables)
                && match (bits, tables.shipbuilding_bit) {
                    (Some((tb, _)), (mask, true)) => (tb & mask) != 0,
                    _ => owner_player.techs.contains(&names.shipbuilding),
                })
            || (sea && self.erikson_opened_the_ocean(unit.owner));
        // The observed host blocks a Builder on bare peaks after either
        // unlock. Foreign Trade opens Qhapaq Nan long before Ski Resorts.
        // A finished passage is checked separately on the tile.
        let mountain = if (is_builder && !self.observed_builders_avoid_mountains) || is_mil_eng {
            let imp_unlocked = |unlock: (u128, u128, bool), imp: Name| -> bool {
                if let Some((tb, cb)) = bits {
                    if unlock.2 {
                        return (tb & unlock.0) == unlock.0 && (cb & unlock.1) == unlock.1;
                    }
                }
                self.unlocked_with_bits(
                    unit.owner,
                    bits,
                    &self.rules.improvements[imp].tech,
                    &self.rules.improvements[imp].civic,
                )
            };
            (is_builder && imp_unlocked(tables.ski_resort_bits, names.ski_resort))
                // Qhapaq Nan is built by a Builder *on* a mountain. The
                // ordinary mountain passage comes from the finished route,
                // but an Incan Builder must be able to reach the first site
                // when Foreign Trade unlocks it.
                || (is_builder
                    && owner_player.civ == "Inca"
                    && imp_unlocked(tables.qhapaq_nan_bits, names.qhapaq_nan))
                || (is_mil_eng
                    && imp_unlocked(tables.mountain_tunnel_bits, names.mountain_tunnel))
        } else {
            false
        };
        let embark = !sea
            && (crosses_without_research || {
                #[cfg(not(test))]
                {
                    let cached = if is_builder {
                        tables.builder_embark_tree.as_ref()
                    } else if unit.kind == names.trader {
                        tables.trader_embark_tree.as_ref()
                    } else {
                        tables.land_embark_tree.as_ref()
                    };
                    match (cached, bits) {
                        (Some(src), Some((tb, cb))) => src.is_positive(tb, cb),
                        _ => self.embarkation_from_research(unit.owner, &unit.kind),
                    }
                }
                #[cfg(test)]
                {
                    let _ = (
                        &tables.builder_embark_tree,
                        &tables.trader_embark_tree,
                        &tables.land_embark_tree,
                    );
                    self.embarkation_from_research(unit.owner, &unit.kind)
                }
            });
        TraversalClass {
            sea,
            embark,
            ocean,
            mountain,
        }
    }

    /// Whether a unit moving as `class` could ever stand on `tile`. The
    /// static half of [`Game::unit_can_traverse`], and the predicate the
    /// cached connectivity regions are flooded from.
    pub(super) fn class_can_traverse(&self, class: TraversalClass, tile: &Tile) -> bool {
        self.class_can_traverse_with_city(class, tile, || self.city_at(tile.pos).is_some())
    }

    #[inline]
    fn class_can_traverse_with_city(
        &self,
        class: TraversalClass,
        tile: &Tile,
        has_city: impl FnOnce() -> bool,
    ) -> bool {
        with_movement_tables(&self.rules, |tables| {
            tables.class_can_traverse_with_city(Some(self), class, tile, has_city)
        })
    }

    /// Terrain MP to step between adjacent tiles. The unit-aware wrapper
    /// applies bridge technology and promotion exceptions.
    pub fn step_cost(&self, from: Pos, to: Pos) -> f64 {
        let t = &self.map.tiles[&to];
        let mut c = self.rules.move_cost(t);
        if self.crosses_river(from, to) {
            c += 2.0;
        }
        c
    }

    pub(super) fn unit_step_cost(&self, uid: u32, from: Pos, to: Pos) -> f64 {
        let unit = &self.units[&uid];
        let tables = movement_tables(&self.rules);
        let tiles_slice = self.map.tiles.values().as_slice();
        let from_tile = match self.map.tiles.index_of(from) {
            Some(idx) => &tiles_slice[idx],
            None => &self.map.tiles[&from],
        };
        let to_tile = match self.map.tiles.index_of(to) {
            Some(idx) => &tiles_slice[idx],
            None => &self.map.tiles[&to],
        };
        let cached_terms = self
            .query_memo
            .movement
            .borrow()
            .as_ref()
            .and_then(|memo| memo.get(&uid))
            .and_then(|profile| profile.step);
        if let Some(terms) = cached_terms {
            let source = StepPosition {
                tile: from_tile,
                embarked: tables.is_embarked_on(unit, from_tile),
            };
            let destination = StepPosition {
                tile: to_tile,
                embarked: tables.is_embarked_on(unit, to_tile),
            };
            self.price_step_with_tables(
                unit,
                &terms,
                tables,
                source,
                tables.is_water(from_tile),
                destination,
            )
        } else {
            self.price_single_step_lazy(unit, tables, from_tile, to_tile)
        }
    }

    pub(super) fn step_position(&self, unit: &Unit, pos: Pos) -> StepPosition<'_> {
        let tile = &self.map.tiles[&pos];
        let tables = movement_tables(&self.rules);
        StepPosition {
            tile,
            embarked: tables.is_embarked_on(unit, tile),
        }
    }

    /// The flood already walks the tile slice by index. Keep that borrow
    /// through river, road, terrain and movement allowance calculations.
    pub(super) fn step_on_tile<'a>(
        &'a self,
        unit: &Unit,
    ) -> impl Fn(&'a Tile) -> StepPosition<'a> + 'a {
        let tables = movement_tables(&self.rules);
        let observed = unit.host_embarked;
        let embarks = (tables.unit_flags(unit.kind) & MOV_U_EMBARKS) != 0;
        move |tile| {
            let embarked = if let Some((observed_at, flag)) = observed {
                if observed_at == tile.pos {
                    flag
                } else {
                    embarks
                        && tables.is_water(tile)
                        && tile.wonder != Some(tables.golden_gate_bridge)
                }
            } else {
                embarks && tables.is_water(tile) && tile.wonder != Some(tables.golden_gate_bridge)
            };
            StepPosition { tile, embarked }
        }
    }

    pub(super) fn price_step(
        &self,
        unit: &Unit,
        terms: &StepTerms,
        source: StepPosition<'_>,
        destination: StepPosition<'_>,
    ) -> f64 {
        let tables = movement_tables(&self.rules);
        self.price_step_with_tables(
            unit,
            terms,
            tables,
            source,
            tables.is_water(source.tile),
            destination,
        )
    }

    /// What the ground of `tile` costs to enter, before any road or river.
    ///
    /// * A City Center costs 1 whatever it stands on (`CITY_MOVEMENT_COST`).
    /// * `MODIFIER_PLAYER_UNIT_ADJUST_IGNORE_TERRAIN_COST` names what it
    ///   lifts. `ALL` leaves 1 (helicopters, Missionary Zeal), `FOREST` and
    ///   `HILLS` lift that one penalty: with Alpine a wooded hill costs 2, as
    ///   it did on all 79 such steps of 130 live games. Rivers have a modifier
    ///   of their own, so none of these waives a crossing.
    #[inline]
    fn ground_cost(
        &self,
        tables: &MovementTables,
        tile: &Tile,
        waivers: GroundWaivers,
        is_city: impl FnOnce() -> bool,
    ) -> f64 {
        if waivers.all {
            return 1.0;
        }
        let cost = tables.move_cost(&self.rules, tile);
        if cost <= 1.0 {
            return cost;
        }
        if is_city() {
            return 1.0;
        }
        let mut lifted = 0.0;
        if waivers.hills && tile.hills {
            lifted += 1.0;
        }
        if waivers.woods {
            let names = movement_names();
            if let Some(feature) = tile
                .feature
                .filter(|feature| *feature == names.forest || *feature == names.jungle)
            {
                lifted += tables.feature_slows(&self.rules, feature);
            }
        }
        (cost - lifted).max(1.0)
    }

    #[inline]
    pub(super) fn price_step_with_tables(
        &self,
        _unit: &Unit,
        terms: &StepTerms,
        tables: &MovementTables,
        source: StepPosition<'_>,
        source_is_water: bool,
        destination: StepPosition<'_>,
    ) -> f64 {
        let (origin, tile) = (source.tile, destination.tile);
        let (from, to) = (origin.pos, tile.pos);
        // Medieval and later routes bridge rivers (SupportsBridges); Ancient
        // roads leave the crossing penalty in place. Skip the river lookup
        // completely when the crossing penalty is already waived.
        let river_waived = (origin.road >= 2 && tile.road >= 2)
            || terms.amphibious > 0.0
            || terms.ignores_river_movement_cost;
        let mut cost = self.ground_cost(tables, tile, GroundWaivers::of(terms), || {
            self.city_at(to).is_some()
        });
        if origin.road > 0 && tile.road > 0 {
            // The shipped route ladder (`Base/Assets/Gameplay/Data/Routes.xml`),
            // per tile: Ancient and Medieval roads cost 1 MP, Industrial 0.75,
            // Modern 0.5, Railroads 0.25. Stepping across mixed route tiers pays
            // the slower of the two connected routes (`min(origin.road, tile.road)`).
            let mut route: f64 = match origin.road.min(tile.road) {
                5 => 0.25,
                4 => 0.5,
                3 => 0.75,
                _ => 1.0,
            };
            if (origin.wonder.is_some() || tile.wonder.is_some())
                && (origin.wonder == Some(tables.golden_gate_bridge)
                    || tile.wonder == Some(tables.golden_gate_bridge))
            {
                route = route.min(0.5);
            }
            cost = cost.min(route);
        }
        // After the route: a road replaces the ground's cost, not the river's.
        if !river_waived
            && origin.river_edges != [false; 6]
            && !source_is_water
            && !tables.is_water(tile)
            && self
                .map
                .direction_to(from, to)
                .is_some_and(|d| origin.river_edges[d])
            && self.city_at(from).is_none()
            && self.city_at(to).is_none()
        {
            cost += RIVER_CROSSING_COST;
        }
        let changes_embarkation = source.embarked != destination.embarked;
        if changes_embarkation
            && terms.amphibious <= 0.0
            && !terms.ignores_shores
            && !self.embarkation_facility_at(from)
            && !(source.embarked && self.embarkation_facility_at(to))
        {
            // Civ VI (`Base/Assets/Gameplay/Data/GlobalParameters.xml:402`
            // `MOVEMENT_EMBARK_COST = 2`) adds a two-point embark/disembark
            // surcharge to the destination terrain cost. `FreeEmbark="true"`
            // (`Districts.xml:43,47,63`) waives it when embarking FROM a
            // coastal City Center or Harbor, or disembarking from a Harbor /
            // into a coastal City Center (not embarking from open land into a
            // water Harbor). A full-movement unit can still take one
            // otherwise-unaffordable step, as with other rough terrain.
            cost += 2.0;
        }
        // A step never grants movement. `flow` and `path_to` terminate because
        // each relaxation leaves strictly less movement than it started with;
        // a negative cost restores movement instead, so a two-tile route loop
        // regains MP on every crossing and the search stops being bounded by
        // the unit's budget. That is a memory fault, not a movement quirk, so
        // the invariant is kept here rather than assumed of every rule above.
        debug_assert!(
            cost >= 0.0,
            "step {from:?} -> {to:?} costs {cost}, which would grant movement"
        );
        cost.max(0.0)
    }

    /// Flood-specialized twin of [`Self::price_step_with_tables`] that reuses
    /// per-source invariants (`cur_road`, `cur_river_check`, `cur_is_ggb`, and
    /// lazily evaluated `cur_embark_fac`) across all 6 outgoing edges of a
    /// popped tile and fast-skips `embarkation_facility_at` on tiles with no
    /// city and no district.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn price_step_for_flood(
        &self,
        terms: &StepTerms,
        tables: &MovementTables,
        source: StepPosition<'_>,
        source_index: usize,
        cur_road: u8,
        cur_river_check: bool,
        cur_is_ggb: bool,
        cur_embark_fac: &mut Option<bool>,
        destination: StepPosition<'_>,
        dest_index: usize,
        city_slots: &[u32],
    ) -> f64 {
        let (origin, tile) = (source.tile, destination.tile);
        let mut cost = self.ground_cost(tables, tile, GroundWaivers::of(terms), || {
            pos_map::CityIndex::names_a_city(city_slots.get(dest_index))
        });
        if cur_road > 0 && tile.road > 0 {
            let mut route: f64 = match cur_road.min(tile.road) {
                5 => 0.25,
                4 => 0.5,
                3 => 0.75,
                _ => 1.0,
            };
            if cur_is_ggb || tile.wonder == Some(tables.golden_gate_bridge) {
                route = route.min(0.5);
            }
            cost = cost.min(route);
        }
        if cur_river_check
            && !(cur_road >= 2 && tile.road >= 2)
            && !tables.is_water(tile)
            && self
                .map
                .direction_to(origin.pos, tile.pos)
                .is_some_and(|d| origin.river_edges[d])
            && !pos_map::CityIndex::names_a_city(city_slots.get(source_index))
            && !pos_map::CityIndex::names_a_city(city_slots.get(dest_index))
        {
            cost += RIVER_CROSSING_COST;
        }
        if source.embarked != destination.embarked
            && terms.amphibious <= 0.0
            && !terms.ignores_shores
        {
            cost += self.embarkation_surcharge_for_flood(
                source,
                source_index,
                cur_embark_fac,
                (tile, dest_index),
                city_slots,
            );
        }
        debug_assert!(
            cost >= 0.0,
            "step {:?} -> {:?} costs {cost}, which would grant movement",
            origin.pos,
            tile.pos
        );
        cost.max(0.0)
    }

    #[cold]
    #[inline(never)]
    fn embarkation_surcharge_for_flood(
        &self,
        source: StepPosition<'_>,
        source_index: usize,
        cur_embark_fac: &mut Option<bool>,
        destination: (&Tile, usize),
        city_slots: &[u32],
    ) -> f64 {
        let origin = source.tile;
        let (tile, dest_index) = destination;
        let from_fac = *cur_embark_fac.get_or_insert_with(|| {
            (origin.district.is_some()
                || pos_map::CityIndex::names_a_city(city_slots.get(source_index))
                || (source.embarked && origin.owner_city.is_some()))
                && self.embarkation_facility_at(origin.pos)
        });
        if from_fac {
            return 0.0;
        }
        if !source.embarked {
            return 2.0;
        }
        let to_fac = (tile.district.is_some()
            || pos_map::CityIndex::names_a_city(city_slots.get(dest_index)))
            && self.embarkation_facility_at(tile.pos);
        if to_fac {
            0.0
        } else {
            2.0
        }
    }

    pub(super) fn crosses_river(&self, from: Pos, to: Pos) -> bool {
        let Some(a) = self.map.get(from) else {
            return false;
        };
        let Some(b) = self.map.get(to) else {
            return false;
        };
        self.river_between_tiles(a, b)
    }

    #[inline]
    fn river_between_tiles(&self, a: &Tile, b: &Tile) -> bool {
        // Most hexes have no river edges at all; check the inline 6-byte flag
        // array before terrain lookups or `direction_to`, and read `a.river_edges`
        // directly instead of re-looking up `a.pos` inside `has_river_edge`.
        if a.river_edges == [false; 6] {
            return false;
        }
        let tables = movement_tables(&self.rules);
        !tables.is_water(a)
            && !tables.is_water(b)
            && self
                .map
                .direction_to(a.pos, b.pos)
                .is_some_and(|d| a.river_edges[d])
    }

    fn crosses_cliff(&self, from: &Tile, to: &Tile) -> bool {
        // has_cliff_edge requires a flag at both ends. Most origins have
        // none, so avoid testing both terrains on every outgoing step.
        if from.cliff_edges == [false; 6] || to.cliff_edges == [false; 6] {
            return false;
        }
        let tables = movement_tables(&self.rules);
        tables.is_water(from) != tables.is_water(to) && self.map.has_cliff_edge(from.pos, to.pos)
    }

    pub(super) fn unit_can_cross_cliff(&self, uid: u32, from: Pos, to: Pos) -> bool {
        let (Some(a), Some(b)) = (self.map.get(from), self.map.get(to)) else {
            return true;
        };
        self.unit_can_cross_cliff_between(uid, a, b)
    }

    #[cold]
    #[inline(never)]
    pub(super) fn unit_can_cross_cliff_between(&self, uid: u32, from: &Tile, to: &Tile) -> bool {
        if !self.crosses_cliff(from, to) {
            return true;
        }
        let unit = &self.units[&uid];
        let tables = movement_tables(&self.rules);
        // A City Center on the land side opens its own cliffs; a Harbor on the
        // water side opens none. Host moves, 2026-12-22: 169 of 188 ordered
        // steps between a Hills city and the water went straight across, as on
        // flat ground, and 24 of 75 between open Hills and a Harbor.
        let land_side = if tables.is_water(from) {
            to.pos
        } else {
            from.pos
        };
        let ggb = Some(tables.golden_gate_bridge);
        from.wonder == ggb
            || to.wonder == ggb
            || MovementTables::promo_sum(&tables.promo_scale_cliffs, &unit.promotions) > 0.0
            || self.city_at(land_side).is_some()
    }

    #[cold]
    #[inline(never)]
    fn unit_can_cross_cliff_from(&self, uid: u32, from: Pos, to_tile: &Tile) -> bool {
        self.map.get(from).is_none_or(|from_tile| {
            from_tile.cliff_edges == [false; 6]
                || self.unit_can_cross_cliff_between(uid, from_tile, to_tile)
        })
    }

    #[inline]
    pub(super) fn unit_base_max_moves_for(&self, u: &Unit, pos: Pos) -> f64 {
        let tables = movement_tables(&self.rules);
        if let Some(pos_idx) = self.map.tiles.index_of(pos) {
            let tile = &self.map.tiles.values().as_slice()[pos_idx];
            self.unit_base_max_moves_on_tile_indexed(u, tile, Some(pos_idx), tables)
        } else {
            let tile = &self.map.tiles[&pos];
            self.unit_base_max_moves_on_tile_indexed(u, tile, None, tables)
        }
    }

    #[inline]
    fn unit_base_max_moves_on_tile_indexed(
        &self,
        u: &Unit,
        tile: &Tile,
        tile_idx: Option<usize>,
        tables: &MovementTables,
    ) -> f64 {
        let at = StepPosition {
            tile,
            embarked: tables.is_embarked_on(u, tile),
        };
        let is_start = tile.pos == u.pos;
        let start_tile = is_start.then_some(tile);
        let origin_idx = if is_start { tile_idx } else { None };
        self.unit_allowance_with_tables(
            u,
            self.allowance_conditions_with_tables(u, at, tables),
            tables,
            start_tile,
            origin_idx,
        )
    }

    #[inline]
    pub(super) fn unit_base_max_moves_at(&self, uid: u32, pos: Pos) -> f64 {
        let u = &self.units[&uid];
        self.unit_base_max_moves_for(u, pos)
    }

    #[inline]
    fn favored_ground(&self, u: &Unit, tables: &MovementTables) -> Option<FavoredGround> {
        // Read for every unit's allowance, so the civilization's initial goes
        // before the look at its leader.
        if self.players[u.owner].civ.starts_with('V')
            && (tables.unit_flags(u.kind) & MOV_U_EMBARKS) != 0
            && self.leader_combat(u.owner) == Some(LeaderCombat::Trieu)
        {
            return Some(FavoredGround::Trieu);
        }
        let names = movement_names();
        if u.kind == names.viking_longship {
            Some(FavoredGround::Longship)
        } else if u.kind == names.berserker {
            Some(FavoredGround::Berserker)
        } else {
            None
        }
    }

    fn favored_points(&self, ground: FavoredGround, owner: usize, tile: &Tile) -> u8 {
        let names = movement_names();
        let landowner = || tile.owner_city.and_then(|city| self.cities.owner_of(city));
        match ground {
            FavoredGround::Trieu => {
                let wooded = tile.feature.is_some_and(|feature| {
                    feature == names.forest || feature == names.jungle || feature == names.marsh
                });
                match (wooded, landowner() == Some(owner)) {
                    (false, _) => 0,
                    (true, false) => 1,
                    (true, true) => 2,
                }
            }
            FavoredGround::Longship => {
                u8::from(tile.terrain == names.coast || tile.terrain == names.lake)
            }
            FavoredGround::Berserker => {
                let enemy = landowner()
                    .is_some_and(|landlord| landlord != owner && self.is_at_war(owner, landlord));
                2 * u8::from(enemy)
            }
        }
    }

    /// Ground that speeds up a Heavy Chariot, Tank or Modern Armor starting its
    /// turn there: a city, or flat land no feature slows. In 134 live games the
    /// bonus came in all 673 turns begun in a city on Hills, and in 194 of 212
    /// begun in Marsh it did not.
    #[inline]
    fn is_open_start(&self, tile: &Tile, tables: &MovementTables) -> bool {
        (!tile.hills
            && tile
                .feature
                .is_none_or(|feature| tables.feature_slows(&self.rules, feature) <= 0.0))
            || self.city_at(tile.pos).is_some()
    }

    #[inline]
    fn allowance_conditions_with_tables(
        &self,
        u: &Unit,
        at: StepPosition<'_>,
        tables: &MovementTables,
    ) -> AllowanceConditions {
        let tile = at.tile;
        let terrain = if at.embarked {
            AllowanceTerrain::Embarked
        } else if (tables.unit_flags_u16(u.kind) & MOV_U16_CLEAR_CHARIOT) != 0
            && self.is_open_start(tile, tables)
        {
            AllowanceTerrain::ClearChariot
        } else {
            AllowanceTerrain::Ordinary
        };
        let emergency = !self.active_emergencies.is_empty() && {
            let territory_owner = tile.owner_city.and_then(|city| self.cities.owner_of(city));
            self.active_emergencies.iter().any(|emergency| {
                emergency.ends > self.turn
                    && emergency.arms_its_members()
                    && emergency.members.contains(&u.owner)
                    && territory_owner == Some(emergency.target)
            })
        };
        let favored = self
            .favored_ground(u, tables)
            .map_or(0, |ground| self.favored_points(ground, u.owner, tile));
        AllowanceConditions {
            terrain,
            emergency,
            favored,
        }
    }

    fn unit_allowance(&self, u: &Unit, conditions: AllowanceConditions) -> f64 {
        self.unit_allowance_with_tables(u, conditions, movement_tables(&self.rules), None, None)
    }

    fn unit_allowance_with_tables(
        &self,
        u: &Unit,
        conditions: AllowanceConditions,
        tables: &MovementTables,
        start_tile: Option<&Tile>,
        origin_idx: Option<usize>,
    ) -> f64 {
        let uflags16 = tables.unit_flags_u16(u.kind);
        let uflags = uflags16 as u8;
        let terms = self.move_terms_with_tables(u, tables, origin_idx);
        let embarked = matches!(conditions.terrain, AllowanceTerrain::Embarked);
        let mut moves = match conditions.terrain {
            AllowanceTerrain::Embarked => 2.0,
            AllowanceTerrain::ClearChariot => 4.0,
            AllowanceTerrain::Ordinary => tables.unit_moves(u.kind),
        };
        moves += terms.promotion_movement + u.bonus_moves;
        moves += terms.civilization_movement;
        moves += self.leader_war_movement(u.owner);
        // Ships and embarked land units have separate unlocks. Mathematics is
        // a ship's only (`MATHEMATICS_ADJUST_SEA_MOVEMENT`): in 600 live games
        // embarked units with it moved 2, then 3 at Square Rigging, 5 at Steam
        // Power and 6 at Combustion.
        if (uflags & MOV_U_SEA) != 0 || embarked {
            let naval = self.naval_move_terms(u);
            if embarked {
                moves += naval.embarked_movement_tree;
                if naval.embarks_faster {
                    moves += 2.0;
                }
            } else {
                moves += naval.naval_movement_tree;
            }
            moves += naval.naval_movement_wonder;
            moves += naval.exploration_age;
            moves += naval.raider_card;
        }
        if terms.guru_adjacent
            || (uflags16 & (MOV_U16_GDR | MOV_U16_CLEAR_START)) != 0
            || terms.monumentality_builder
            || terms.exodus_religious
        {
            moves = self
                .add_unit_allowance_special_bonuses(u, uflags16, &terms, tables, start_tile, moves);
        }
        if conditions.emergency {
            moves += 1.0;
        }
        moves += f64::from(conditions.favored);
        moves += terms.adjacent_movement;
        moves
    }

    #[cold]
    #[inline(never)]
    fn add_unit_allowance_special_bonuses(
        &self,
        u: &Unit,
        uflags16: u16,
        terms: &MoveTerms,
        tables: &MovementTables,
        start_tile: Option<&Tile>,
        mut moves: f64,
    ) -> f64 {
        if terms.guru_adjacent {
            moves += self.eval_movement_wonder_effect(u.owner, &tables.guru_adj_wonders);
        }
        if (uflags16 & MOV_U16_GDR) != 0
            && self.unit_modifier_grants_promotion(u, "gdr_bonus_movement")
        {
            let names = movement_names();
            moves += self
                .eval_movement_tree_effect(
                    u.owner,
                    tables.gdr_move_tree.as_ref(),
                    names.gdr_movement,
                )
                .max(3.0);
        }
        if (uflags16 & MOV_U16_CLEAR_START) != 0 {
            let clear_bonus = tables.unit_clear_terrain_start_movement(u.kind);
            if clear_bonus > 0.0
                && start_tile
                    .or_else(|| self.map.get(u.pos))
                    .is_some_and(|tile| {
                        self.is_open_start(tile, tables) && tables.is_passable_non_water(tile)
                    })
            {
                moves += clear_bonus;
            }
        }
        if terms.monumentality_builder {
            moves += 2.0;
        }
        if terms.exodus_religious {
            moves += 2.0;
        }
        moves
    }

    #[cfg(test)]
    pub(super) fn unit_base_max_moves(&self, uid: u32) -> f64 {
        let u = &self.units[&uid];
        self.unit_base_max_moves_for(u, u.pos)
    }

    /// Whose allowance [`Game::unit_max_moves_at`] reads on a tile, decided
    /// without naming one — a linked pair, an escort's mobility promotion and
    /// the unit's own class are all facts about the units, so a flood settles
    /// this once and then only reads tiles. See [`MovesCap`].
    #[inline]
    pub(super) fn unit_moves_cap_for(&self, unit: &Unit) -> MovesCap {
        let Some(linked) = unit.linked_to.and_then(|id| self.units.get(&id)) else {
            return MovesCap::Own;
        };
        let is_military =
            (movement_tables(&self.rules).unit_flags(unit.kind) & MOV_U_MILITARY) != 0;
        if !is_military && self.unit_shares_escort_movement(linked) {
            MovesCap::Peer(linked.id)
        } else if !is_military || self.unit_shares_escort_movement(unit) {
            MovesCap::Own
        } else {
            MovesCap::Min(linked.id)
        }
    }

    #[cfg(test)]
    #[inline]
    pub(super) fn unit_moves_cap(&self, uid: u32) -> MovesCap {
        self.unit_moves_cap_for(&self.units[&uid])
    }

    /// The tile half of [`Game::unit_max_moves_at`], once the unit half is
    /// settled.
    #[inline]
    pub(super) fn capped_moves_at(&self, uid: u32, cap: &MovesCap, pos: Pos) -> f64 {
        match *cap {
            MovesCap::Own => self.unit_base_max_moves_at(uid, pos),
            MovesCap::Peer(peer) => self.unit_base_max_moves_at(peer, pos),
            MovesCap::Min(peer) => self
                .unit_base_max_moves_at(uid, pos)
                .min(self.unit_base_max_moves_at(peer, pos)),
        }
    }

    /// When a flood's unembarked non-emergency allowance is identical to the
    /// unit's already-computed `max_moves`, return it so `relax_movement_indexed_core`
    /// can clamp unembarked destinations directly without calling `allowance_conditions`.
    #[inline]
    pub(super) fn flood_ordinary_allowance_for(
        &self,
        unit: &Unit,
        max_moves: f64,
        start_embarked: bool,
    ) -> Option<f64> {
        if unit.linked_to.is_some()
            || !self.host_unit_facts.is_empty()
            || !self.active_emergencies.is_empty()
            || start_embarked
        {
            return None;
        }
        let names = movement_names();
        if unit.kind == names.war_cart
            || unit.kind == names.maryannu_chariot_archer
            || self
                .favored_ground(unit, movement_tables(&self.rules))
                .is_some()
        {
            return None;
        }
        Some(max_moves)
    }

    /// Reuse the allowance only while the formation and board are fixed.
    /// A peer can have different embarkation or terrain bonuses at this very
    /// destination, so linked caps that read it still use the full rule.
    pub(super) fn flood_allowance_for<'a>(
        &'a self,
        unit: &'a Unit,
    ) -> impl FnMut(StepPosition<'_>) -> f64 + 'a {
        let uid = unit.id;
        let cap = self.unit_moves_cap_for(unit);
        let tables = movement_tables(&self.rules);
        let names = movement_names();
        let is_chariot = unit.kind == names.war_cart || unit.kind == names.maryannu_chariot_archer;
        let has_emergencies = !self.active_emergencies.is_empty();
        let ground = self.favored_ground(unit, tables);
        let mut allowances = [[[None; 3]; 3]; 2];
        move |at| {
            if !matches!(cap, MovesCap::Own) {
                return self.capped_moves_at(uid, &cap, at.tile.pos);
            }
            let terrain = if at.embarked {
                AllowanceTerrain::Embarked
            } else if is_chariot && self.is_open_start(at.tile, tables) {
                AllowanceTerrain::ClearChariot
            } else {
                AllowanceTerrain::Ordinary
            };
            let emergency = has_emergencies && {
                let territory_owner = at
                    .tile
                    .owner_city
                    .and_then(|city| self.cities.owner_of(city));
                self.active_emergencies.iter().any(|emergency| {
                    emergency.ends > self.turn
                        && emergency.arms_its_members()
                        && emergency.members.contains(&unit.owner)
                        && territory_owner == Some(emergency.target)
                })
            };
            let favored =
                ground.map_or(0, |ground| self.favored_points(ground, unit.owner, at.tile));
            let conditions = AllowanceConditions {
                terrain,
                emergency,
                favored,
            };
            let slot = &mut allowances[emergency as usize][terrain as usize][usize::from(favored)];
            *slot.get_or_insert_with(|| self.unit_allowance(unit, conditions))
        }
    }

    #[cfg(test)]
    pub(super) fn flood_allowance(&self, uid: u32) -> impl FnMut(StepPosition<'_>) -> f64 + '_ {
        self.flood_allowance_for(&self.units[&uid])
    }

    #[inline]
    pub(super) fn unit_max_moves_at(&self, uid: u32, pos: Pos) -> f64 {
        let unit = &self.units[&uid];
        match self.unit_moves_cap_for(unit) {
            MovesCap::Own => self.unit_base_max_moves_for(unit, pos),
            MovesCap::Peer(peer) => self.unit_base_max_moves_at(peer, pos),
            MovesCap::Min(peer) => self
                .unit_base_max_moves_for(unit, pos)
                .min(self.unit_base_max_moves_at(peer, pos)),
        }
    }

    #[inline]
    pub(super) fn unit_ignores_embark_disembark_cost(&self, unit: &Unit) -> bool {
        let tables = movement_tables(&self.rules);
        let uflags = tables.unit_flags(unit.kind);
        MovementTables::promo_sum(&tables.promo_amphibious, &unit.promotions) > 0.0
            || MovementTables::promo_sum(&tables.promo_ignore_shores, &unit.promotions) > 0.0
            || (((uflags & MOV_U_EMBARKS) != 0 || unit.host_embarked.is_some())
                && self.unit_ignores_shores(unit, tables))
    }

    #[inline]
    pub(super) fn unit_max_moves_for(&self, unit: &Unit) -> f64 {
        if !self.host_unit_facts.is_empty()
            && unit
                .host_embarked
                .is_none_or(|(_, observed)| observed == self.is_embarked(unit))
        {
            if let Some(moves) = self
                .host_unit_facts
                .get(&unit.id)
                .and_then(|facts| facts.max_moves)
                .filter(|moves| *moves > 0.0)
            {
                return moves;
            }
        }
        if unit.linked_to.is_none() {
            return self.unit_base_max_moves_for(unit, unit.pos);
        }
        match self.unit_moves_cap_for(unit) {
            MovesCap::Own => self.unit_base_max_moves_for(unit, unit.pos),
            MovesCap::Peer(peer) => self.unit_base_max_moves_at(peer, unit.pos),
            MovesCap::Min(peer) => self
                .unit_base_max_moves_for(unit, unit.pos)
                .min(self.unit_base_max_moves_at(peer, unit.pos)),
        }
    }

    /// Full movement allowance for a fresh turn, including embarkation, tech,
    /// policy, wonder, road, formation, and support effects. The live mirror
    /// uses this after rebuilding a board because Civilization VI's exported
    /// movement field is a remaining-movement observation, not a fresh-turn
    /// allowance.
    #[inline]
    pub(crate) fn unit_max_moves(&self, uid: u32) -> f64 {
        // `Unit:GetMaxMoves()` (`UnitPanel.lua:2242`) when the host exported
        // it: the allowance with every road, promotion, Great General, policy
        // and embarkation effect the host applies, in place of the board's
        // model of them. Zero or less is no reading, not an immobile unit.
        // Only valid while the unit stays in its observed embarkation state:
        // once a Builder disembarks from water (5 MP) onto land (2 MP), the
        // host's embarked reading no longer applies.
        let unit = &self.units[&uid];
        if !self.host_unit_facts.is_empty()
            && unit
                .host_embarked
                .is_none_or(|(_, observed)| observed == self.is_embarked(unit))
        {
            if let Some(moves) = self
                .host_unit_facts
                .get(&uid)
                .and_then(|facts| facts.max_moves)
                .filter(|moves| *moves > 0.0)
            {
                return moves;
            }
        }
        if unit.linked_to.is_none() {
            return self.unit_base_max_moves_for(unit, unit.pos);
        }
        match self.unit_moves_cap_for(unit) {
            MovesCap::Own => self.unit_base_max_moves_for(unit, unit.pos),
            MovesCap::Peer(peer) => self.unit_base_max_moves_at(peer, unit.pos),
            MovesCap::Min(peer) => self
                .unit_base_max_moves_for(unit, unit.pos)
                .min(self.unit_base_max_moves_at(peer, unit.pos)),
        }
    }

    /// Whether `uid` could finish one observed host step from `from` at `to`.
    ///
    /// A live-state export can be older than an input event, so a conformance
    /// audit cannot assume that the unit still stands at the position in its
    /// latest mirror frame.  This creates an isolated branch, places the
    /// moving formation at the host-reported source, and grants it a fresh
    /// movement allowance.  The answer therefore covers structural movement
    /// legality (terrain, borders, stacking, hostile units, and zone of
    /// control) without treating previously spent movement as a disagreement.
    ///
    /// `None` means the observation cannot be represented by this board: the
    /// unit or either endpoint is absent, or the event is not one map edge.
    /// The authoritative game is never changed.
    pub fn can_move_observed_step(&self, uid: u32, from: Pos, to: Pos) -> Option<bool> {
        Some(self.observed_step_probe(uid, from, to)?.can_move(uid, to))
    }

    /// [`Self::can_move_observed_step`] for an edge the unit walked on from: a
    /// tile it crossed, where a friend may stand, and not one it finished on.
    pub fn can_cross_observed_step(&self, uid: u32, from: Pos, to: Pos) -> Option<bool> {
        let probe = self.observed_step_probe(uid, from, to)?;
        Some(probe.can_move_step(uid, to, false))
    }

    /// The isolated branch both readings of a host-observed edge are asked on.
    fn observed_step_probe(&self, uid: u32, from: Pos, to: Pos) -> Option<Game> {
        if !self.units.contains_key(&uid)
            || !self.map.tiles.contains_key(&from)
            || !self.map.tiles.contains_key(&to)
            || self.wdist(from, to) != 1
        {
            return None;
        }

        let mut probe = self.clone();
        // A linked support unit shares its leader's tile and movement test.
        // Rebase both halves so a state frame from before the formation moved
        // does not manufacture a false formation mismatch.
        let mut movers = vec![uid];
        if let Some(peer) = probe.units[&uid]
            .linked_to
            .filter(|peer| probe.units.contains_key(peer))
        {
            movers.push(peer);
        }
        for mover in movers {
            probe.relocate(mover, from);
            let attacks = probe.unit_max_attacks(mover);
            let unit = probe.units.get_mut(&mover).expect("checked above");
            unit.moves_left = 1_000.0;
            unit.attacks_left = attacks;
            unit.moved = false;
            unit.acted = false;
            unit.zoc_stopped = false;
            unit.fortified = false;
            unit.fortify_turns = 0;
            // This host reading is tied to its old coordinate.  At a replayed
            // source, let the board's terrain rule decide embarkation instead.
            unit.host_embarked = None;
            unit.started_turn_in_zoc = false;
        }
        Some(probe)
    }

    /// `can_move` for a hex in the middle of a longer walk, where the unit is
    /// crossing rather than arriving.
    ///
    /// `stopping` is the whole difference and it asks exactly one rule: may
    /// this unit be left standing here. See [`Game::entry_at`] — Civilization
    /// VI checks the stacking layer at the end of a move, so a friendly unit
    /// blocks an arrival and not a crossing. Only [`Game::do_move_to`], which
    /// executes a whole path in one action, passes `false`.
    /// True when `self.unit_max_moves(uid)` is guaranteed strictly positive
    /// without computing the full allowance, so `(moves_left - cost).max(0.0)`
    /// equal to `0.0` stays `0.0` after `.min(max_moves)`.
    #[inline]
    pub(super) fn unit_max_moves_positive_fast(&self, uid: u32) -> bool {
        let tables = movement_tables(&self.rules);
        if !tables.strictly_positive_moves_and_costs {
            return false;
        }
        let u = &self.units[&uid];
        if u.bonus_moves < 0.0 || tables.unit_moves(u.kind) <= 0.0 {
            return false;
        }
        if let Some(peer_id) = u.linked_to {
            let Some(peer) = self.units.get(&peer_id) else {
                return false;
            };
            if peer.bonus_moves < 0.0 || tables.unit_moves(peer.kind) <= 0.0 {
                return false;
            }
        }
        true
    }

    /// `ADJUST_UNIT_ATTACK_AND_MOVE`: of the unit's own kind (Cossack, Voi
    /// Chien) or of a promotion.
    pub(super) fn moves_after_attacking(&self, u: &Unit) -> bool {
        let tables = movement_tables(&self.rules);
        (tables.unit_flags_u16(u.kind) & MOV_U16_MOVES_AFTER_ATTACK) != 0
            || MovementTables::promo_sum(&tables.promo_move_after_attack, &u.promotions) > 0.0
    }

    pub(super) fn can_move_step(&self, uid: u32, pos: Pos, stopping: bool) -> bool {
        self.can_move_step_with_cost(uid, pos, stopping, false)
            .is_some()
    }

    /// Check whether `uid` may take one adjacent step to `pos` and return its
    /// exact step cost (`Game::unit_step_cost`) when admitted. `zoc_checked`
    /// skips the `formation_movement_locked_by_zoc_for` test when the caller
    /// already verified it on the unchanged board.
    pub(super) fn can_move_step_with_cost(
        &self,
        uid: u32,
        pos: Pos,
        stopping: bool,
        zoc_checked: bool,
    ) -> Option<f64> {
        let u = &self.units[&uid];
        let tables = movement_tables(&self.rules);
        if u.linked_to.is_none()
            && u.moves_left <= 0.0
            && tables.strictly_positive_moves_and_costs
            && u.bonus_moves >= 0.0
            && tables.unit_moves(u.kind) > 0.0
        {
            return None;
        }
        if u.promotions.is_empty()
            && u.attacks_left < 1
            && (tables.unit_flags_u16(u.kind) & MOV_U16_MOVES_AFTER_ATTACK) == 0
        {
            return None;
        }
        if u.linked_to.is_some() && !self.is_linked_leader(uid) {
            return None;
        }
        if self.wdist_capped(u.pos, pos, 1) != 1 {
            return None;
        }
        if !zoc_checked && self.formation_movement_locked_by_zoc_for(u) {
            return None;
        }
        if !u.promotions.is_empty()
            && u.attacks_left < self.unit_max_attacks(uid)
            && !self.moves_after_attacking(u)
        {
            return None;
        }
        let to_index = self.map.tiles.index_of(pos)?;
        let tiles_slice = self.map.tiles.values().as_slice();
        let to_tile = &tiles_slice[to_index];
        let entry = self.entry_at_neighbor_resolved(
            u,
            self.unit_traversal_for(u, tables),
            tables,
            u.pos,
            to_index,
            to_tile,
            false,
        );
        let admitted = if stopping {
            entry == Entry::Stop
        } else {
            entry != Entry::Blocked
        };
        if !admitted {
            return None;
        }
        let from_index = self.map.tiles.index_of(u.pos);
        let from_tile = match from_index {
            Some(idx) => &tiles_slice[idx],
            None => &self.map.tiles[&u.pos],
        };
        let cost = self.can_pay_step_tiles_cost(u, tables, from_index, from_tile, to_tile)?;
        if let Some(peer) = u.linked_to {
            let peer_unit = &self.units[&peer];
            let peer_pos = peer_unit.pos;
            if self.wdist_capped(peer_pos, pos, 1) != 1 {
                return None;
            }
            let peer_entry = self.entry_at_neighbor_resolved(
                peer_unit,
                self.unit_traversal_for(peer_unit, tables),
                tables,
                peer_pos,
                to_index,
                to_tile,
                false,
            );
            let peer_admitted = if stopping {
                peer_entry == Entry::Stop
            } else {
                peer_entry != Entry::Blocked
            };
            if !peer_admitted {
                return None;
            }
            let (peer_from_idx, peer_from_tile) = if peer_pos == u.pos {
                (from_index, from_tile)
            } else {
                let idx = self.map.tiles.index_of(peer_pos);
                let tile = match idx {
                    Some(i) => &tiles_slice[i],
                    None => &self.map.tiles[&peer_pos],
                };
                (idx, tile)
            };
            self.can_pay_step_tiles_cost(
                peer_unit,
                tables,
                peer_from_idx,
                peer_from_tile,
                to_tile,
            )?;
        }
        Some(cost)
    }

    /// MP is paid before entering (Civ VI): a unit needs the full step cost,
    /// except that one untouched unit may always take one step.
    pub(super) fn can_pay_step(&self, uid: u32, from: Pos, to: Pos) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        self.can_pay_step_for(unit, from, to)
    }

    fn can_pay_step_for(&self, unit: &Unit, from: Pos, to: Pos) -> bool {
        let Some(to_tile) = self.map.get(to) else {
            return false;
        };
        let from_tile = &self.map.tiles[&from];
        self.can_pay_step_tiles(unit, movement_tables(&self.rules), from_tile, to_tile)
    }

    #[inline]
    fn price_single_step_lazy(
        &self,
        unit: &Unit,
        tables: &MovementTables,
        origin: &Tile,
        tile: &Tile,
    ) -> f64 {
        let uflags = tables.unit_flags(unit.kind);
        let source_is_water = tables.is_water(origin);
        let dest_is_water = tables.is_water(tile);
        let mut cost = tables.move_cost(&self.rules, tile);
        if cost > 1.0 {
            let ignores_all = (uflags & MOV_U_IGNORES_TERRAIN) != 0
                || self.unit_ignores_terrain_from_modifiers(unit)
                || ((uflags & MOV_U_RELIGIOUS) != 0
                    && self
                        .own_religion_effect(unit.owner, movement_names().religious_flat_movement)
                        > 0.0);
            let waivers = GroundWaivers {
                all: ignores_all,
                woods: !ignores_all
                    && tables.unit_woods_move_cost(unit.kind)
                        + MovementTables::promo_sum(
                            &tables.promo_woods_move_cost,
                            &unit.promotions,
                        )
                        + self.unit_woods_move_cost_from_modifiers(unit)
                        > 0.0,
                hills: !ignores_all
                    && tables.unit_hills_move_cost(unit.kind)
                        + MovementTables::promo_sum(
                            &tables.promo_hills_move_cost,
                            &unit.promotions,
                        )
                        + self.unit_hills_move_cost_from_modifiers(unit)
                        > 0.0,
            };
            cost = self.ground_cost(tables, tile, waivers, || self.city_at(tile.pos).is_some());
        }
        let mut amphibious: Option<f64> = None;
        if origin.road > 0 && tile.road > 0 {
            let mut route: f64 = match origin.road.min(tile.road) {
                5 => 0.25,
                4 => 0.5,
                3 => 0.75,
                _ => 1.0,
            };
            if (origin.wonder.is_some() || tile.wonder.is_some())
                && (origin.wonder == Some(tables.golden_gate_bridge)
                    || tile.wonder == Some(tables.golden_gate_bridge))
            {
                route = route.min(0.5);
            }
            cost = cost.min(route);
        }
        if !(origin.road >= 2 && tile.road >= 2)
            && (uflags & MOV_U_IGNORES_RIVER) == 0
            && origin.river_edges != [false; 6]
            && !source_is_water
            && !dest_is_water
            && self
                .map
                .direction_to(origin.pos, tile.pos)
                .is_some_and(|d| origin.river_edges[d])
            && self.city_at(origin.pos).is_none()
            && self.city_at(tile.pos).is_none()
        {
            let amph = *amphibious.get_or_insert_with(|| {
                MovementTables::promo_sum(&tables.promo_amphibious, &unit.promotions)
            });
            if amph <= 0.0 {
                cost += RIVER_CROSSING_COST;
            }
        }
        let source_embarked = tables.is_embarked_on(unit, origin);
        if source_embarked != tables.is_embarked_on(unit, tile) {
            let amph = *amphibious.get_or_insert_with(|| {
                MovementTables::promo_sum(&tables.promo_amphibious, &unit.promotions)
            });
            if amph <= 0.0
                && MovementTables::promo_sum(&tables.promo_ignore_shores, &unit.promotions) <= 0.0
                && !self.unit_ignores_shores(unit, tables)
                && !self.embarkation_facility_at(origin.pos)
                && !(source_embarked && self.embarkation_facility_at(tile.pos))
            {
                cost += 2.0;
            }
        }
        debug_assert!(
            cost >= 0.0,
            "step {:?} -> {:?} costs {cost}, which would grant movement",
            origin.pos,
            tile.pos
        );
        cost.max(0.0)
    }

    #[inline]
    fn can_pay_step_tiles(
        &self,
        unit: &Unit,
        tables: &MovementTables,
        from_tile: &Tile,
        to_tile: &Tile,
    ) -> bool {
        self.can_pay_step_tiles_cost(unit, tables, None, from_tile, to_tile)
            .is_some()
    }

    #[inline]
    fn can_pay_step_tiles_cost(
        &self,
        unit: &Unit,
        tables: &MovementTables,
        from_idx: Option<usize>,
        from_tile: &Tile,
        to_tile: &Tile,
    ) -> Option<f64> {
        let cached_terms = self
            .query_memo
            .movement
            .borrow()
            .as_ref()
            .and_then(|memo| memo.get(&unit.id))
            .and_then(|profile| profile.step);
        let cost = if let Some(terms) = cached_terms {
            let source = StepPosition {
                tile: from_tile,
                embarked: tables.is_embarked_on(unit, from_tile),
            };
            let destination = StepPosition {
                tile: to_tile,
                embarked: tables.is_embarked_on(unit, to_tile),
            };
            self.price_step_with_tables(
                unit,
                &terms,
                tables,
                source,
                tables.is_water(from_tile),
                destination,
            )
        } else {
            self.price_single_step_lazy(unit, tables, from_tile, to_tile)
        };
        // Both tests are pure, so their order cannot change the answer. The
        // step's cost is the cheaper one and nearly always passes; the whole
        // allowance (the full-movement exception) is only needed when it fails.
        if unit.moves_left >= cost {
            return Some(cost);
        }
        let max_moves = if self.host_unit_facts.is_empty() && unit.linked_to.is_none() {
            if from_tile.pos == unit.pos {
                self.unit_base_max_moves_on_tile_indexed(unit, from_tile, from_idx, tables)
            } else {
                self.unit_base_max_moves_for(unit, unit.pos)
            }
        } else {
            self.unit_max_moves_for(unit)
        };
        (unit.moves_left >= max_moves).then_some(cost)
    }

    pub(super) fn territory_owner_at(&self, pos: Pos) -> Option<usize> {
        self.map
            .get(pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|city| self.cities.owner_of(city))
    }

    /// Whether [`Game::closed_borders`] binds a unit of `owner`. The set is
    /// ground closed to one seat: on a seat's observation (its decision view,
    /// or the live seat's planning board) that seat's, so it binds that seat's
    /// units and no one else's. A Barbarian or a Free City is at war with
    /// every owner and walks in; a rival's standing with a border this seat
    /// cannot attribute is unknown, and its reach is not cut at our closed
    /// ground. Bound for every unit, an 8-player Immortal game's barbarian
    /// Spearman stopped at an unseen border in our planning view, and the
    /// envelope kept from before that tile was sealed reached past it
    /// (`CIVVIS_ENVELOPE_AUDIT`, turn 54).
    #[inline]
    pub(super) fn closed_borders_bind(&self, owner: usize) -> bool {
        !self.closed_borders.is_empty() && self.observed_by.is_none_or(|seat| seat == owner)
    }

    /// Units which Gathering Storm lets cross an enforced border without a
    /// diplomatic grant. Traders and religious units always ignore closed
    /// borders; Rock Bands use Music Censorship instead; Terracotta Army gives
    /// the same exception to Archaeologists.
    #[inline]
    pub(super) fn unit_ignores_closed_borders(&self, unit: &Unit) -> bool {
        let names = movement_names();
        unit.kind == names.trader
            || unit.kind == names.rock_band
            || (movement_tables(&self.rules).unit_flags(unit.kind) & MOV_U_RELIGIOUS) != 0
            || (unit.kind == names.archaeologist
                && self.empire_wonder_effect(unit.owner, names.archaeologist_open_borders) > 0.0)
    }

    /// The complete territory gate shared by immediate movement, future route
    /// segments, and displacement when a temporary grant ends.
    ///
    /// A Rock Band is shut out of land closed to bands before anything else
    /// is asked: Music Censorship holds at war and under Open Borders alike.
    /// It used to be checked only on the step itself, so a route planned
    /// straight through a censoring rival and the band froze at its border.
    #[inline]
    pub(super) fn unit_territory_access_class(&self, unit: &Unit) -> u8 {
        if unit.kind == movement_names().rock_band {
            2
        } else if self.unit_ignores_closed_borders(unit) {
            1
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn unit_has_territory_access(&self, unit: &Unit, territory_owner: usize) -> bool {
        if territory_owner == unit.owner {
            return true;
        }
        if unit.kind == movement_names().rock_band
            && self.bars_foreign_rock_bands(territory_owner, unit.owner)
        {
            return false;
        }
        self.unit_ignores_closed_borders(unit)
            || self.is_at_war(unit.owner, territory_owner)
            || self.has_open_borders(unit.owner, territory_owner)
    }

    /// Whether `host` keeps `owner`'s Rock Bands out of its land: its own
    /// Music Censorship, or on a live mirror the host's word for it
    /// ([`Game::rock_band_barred_hosts`]), since the export never shows a
    /// rival's policies.
    pub(crate) fn bars_foreign_rock_bands(&self, host: usize, owner: usize) -> bool {
        host != owner
            && (self.policy_effect(host, movement_names().block_foreign_rock_bands) > 0.0
                || (!self.rock_band_barred_hosts.is_empty()
                    && self.rock_band_barred_hosts.contains(&(owner, host))))
    }

    /// Whether this unit may take a one-hex step onto `pos` **and finish
    /// there** — the question a single `Move` action asks.
    pub(super) fn can_enter(&self, uid: u32, from: Pos, pos: Pos) -> bool {
        self.entry_at(uid, from, pos, false) == Entry::Stop
    }

    /// [`Self::can_enter`] for a destination returned directly by
    /// [`Self::nbrs`] for `from`.
    pub(super) fn can_enter_neighbor(&self, uid: u32, from: Pos, pos: Pos) -> bool {
        self.entry_at_neighbor(uid, from, pos, false) == Entry::Stop
    }

    /// Whether this unit may cross `pos` on its way somewhere else.
    ///
    /// Weaker than [`Game::can_enter`] by exactly one rule: a tile held by one
    /// of this unit's own units on the same stacking layer, or a peaceful
    /// foreign unit, may be crossed without permitting an occupied arrival.
    pub(crate) fn can_pass(&self, uid: u32, from: Pos, pos: Pos) -> bool {
        self.entry_at(uid, from, pos, false) != Entry::Blocked
    }

    /// [`Self::can_pass`] for a destination returned directly by
    /// [`Self::nbrs`] for `from`.
    pub(super) fn can_pass_neighbor(&self, uid: u32, from: Pos, pos: Pos) -> bool {
        self.entry_at_neighbor(uid, from, pos, false) != Entry::Blocked
    }

    /// `entry_at_neighbor(uid, …) != Entry::Blocked` for one flood of one
    /// unit: the unit and its `unit_traversal` are read once here instead of
    /// once per neighbour, which is exact because a flood runs over a board
    /// it cannot change. Build it inside the flood's memo scope so the
    /// traversal class is that scope's.
    #[cfg(test)]
    pub(super) fn neighbor_passer(
        &self,
        uid: u32,
        through_units: bool,
    ) -> impl Fn(Pos, Pos) -> bool + '_ {
        let unit = self.units.get(&uid);
        let traversal = self.unit_traversal(uid);
        move |from, pos| {
            let entry = match unit {
                Some(unit) => self.entry_at_neighbor_as(unit, traversal, from, pos, through_units),
                None => self.entry_at_neighbor(uid, from, pos, through_units),
            };
            entry != Entry::Blocked
        }
    }

    /// Indexed version of [`Self::neighbor_passer`] for movement floods that
    /// already hold both tile slots and `&Tile` references. Hoists unit-level
    /// patrol, territory-access, city-slot, and stacking invariants once per
    /// flood instead of re-deriving them and hashing coordinates per neighbor.
    /// Bitmask of every player `pid` is currently at war with (when
    /// `self.players.len() <= 64`). Scans `self.at_war` once instead of
    /// hashing `at_war` and probing city-state suzerains for every opponent.
    #[inline]
    pub(super) fn war_mask_for(&self, pid: usize) -> Option<u64> {
        let n = self.players.len();
        if n > 64 || pid >= n {
            return None;
        }
        let p = &self.players[pid];
        let p_team = p.team;
        let mut mask = 0u64;
        if p.is_free_city || self.barb_pid == Some(pid) || self.is_arena() {
            for other in 0..n {
                if other != pid && !(p_team.is_some() && p_team == self.players[other].team) {
                    mask |= 1u64 << other;
                }
            }
            return Some(mask);
        }
        let last_civ = self.plays_to_the_last_civ();
        if self.at_war.is_empty() {
            if let Some(barb) = self.barb_pid {
                if barb != pid
                    && barb < n
                    && !(p_team.is_some() && p_team == self.players[barb].team)
                {
                    mask |= 1u64 << barb;
                }
            }
            if p_team.is_none() && !last_civ {
                for (other, op) in self.players.iter().enumerate() {
                    if op.is_free_city && other != pid {
                        mask |= 1u64 << other;
                    }
                }
            } else {
                for other in 0..n {
                    if other == pid {
                        continue;
                    }
                    let op = &self.players[other];
                    if p_team.is_some() && p_team == op.team {
                        continue;
                    }
                    if op.is_free_city
                        || (last_civ && self.major_diplomatic_counterpart(pid, other))
                    {
                        mask |= 1u64 << other;
                    }
                }
            }
            return Some(mask);
        }
        let p_client = p.is_city_state();
        let mut direct_mask = 0u64;
        let mut ctrl_mask = 0u64;
        let pid_ctrl = if p_client {
            self.suzerain_of(pid).unwrap_or(pid)
        } else {
            pid
        };
        if pid_ctrl == pid {
            for &(a, b) in &self.at_war {
                if a == pid && b < n {
                    direct_mask |= 1u64 << b;
                } else if b == pid && a < n {
                    direct_mask |= 1u64 << a;
                }
            }
            ctrl_mask = direct_mask;
            if p_team.is_none() && !last_civ {
                mask = direct_mask;
                if let Some(barb) = self.barb_pid {
                    if barb < n {
                        mask |= 1u64 << barb;
                    }
                }
                for (other, op) in self.players.iter().enumerate() {
                    if op.is_free_city {
                        mask |= 1u64 << other;
                    } else if ctrl_mask != 0 && op.is_city_state() && (mask & (1u64 << other)) == 0
                    {
                        if let Some(other_ctrl) = self.suzerain_of(other) {
                            if other_ctrl != pid
                                && other_ctrl < n
                                && (ctrl_mask & (1u64 << other_ctrl)) != 0
                            {
                                mask |= 1u64 << other;
                            }
                        }
                    }
                }
                mask &= !(1u64 << pid);
                return Some(mask);
            }
        } else {
            for &(a, b) in &self.at_war {
                if a == pid && b < n {
                    direct_mask |= 1u64 << b;
                } else if b == pid && a < n {
                    direct_mask |= 1u64 << a;
                }
                if a == pid_ctrl && b < n {
                    ctrl_mask |= 1u64 << b;
                } else if b == pid_ctrl && a < n {
                    ctrl_mask |= 1u64 << a;
                }
            }
        }
        for other in 0..n {
            if other == pid {
                continue;
            }
            let op = &self.players[other];
            if p_team.is_some() && p_team == op.team {
                continue;
            }
            let at_war = self.barb_pid == Some(other)
                || op.is_free_city
                || (last_civ && self.major_diplomatic_counterpart(pid, other))
                || (direct_mask & (1u64 << other)) != 0
                || (ctrl_mask != 0 && {
                    let other_client = op.is_city_state();
                    if other_client {
                        let other_ctrl = self.suzerain_of(other).unwrap_or(other);
                        pid_ctrl != other_ctrl
                            && (pid_ctrl != pid || other_ctrl != other)
                            && other_ctrl < n
                            && (ctrl_mask & (1u64 << other_ctrl)) != 0
                    } else {
                        pid_ctrl != pid && pid_ctrl != other && (ctrl_mask & (1u64 << other)) != 0
                    }
                });
            if at_war {
                mask |= 1u64 << other;
            }
        }
        Some(mask)
    }

    #[cold]
    #[inline(never)]
    fn enemy_patrol_blocks_tile(
        &self,
        patrols: &[(usize, Pos)],
        owner: usize,
        war_mask: Option<u64>,
        pos: Pos,
    ) -> bool {
        patrols.iter().any(|&(patrol_owner, at)| {
            at == pos
                && patrol_owner != owner
                && match war_mask {
                    Some(mask) => (mask & (1u64 << patrol_owner)) != 0,
                    None => self.is_at_war(owner, patrol_owner),
                }
        })
    }

    #[cold]
    #[inline(never)]
    fn city_owner_fallback(&self, cid: u32) -> Option<usize> {
        self.cities.get(&cid).map(|c| c.owner)
    }

    #[cold]
    #[inline(never)]
    fn foreign_great_person_blocks(&self, pos: Pos, owner: usize) -> bool {
        self.great_person_plots
            .get(&pos)
            .is_some_and(|&gp_owner| gp_owner != owner)
    }

    /// Whether `u` takes an enemy civilian or support unit on `tile` by walking
    /// in. An embarked unit takes nobody: 0 of 16 live CAPTURE orders from land
    /// onto water landed (40 Deity games, 2026-12). Ships and the Giant Death
    /// Robot never embark. The step and every route search ask here.
    #[inline]
    pub(super) fn takes_civilians_on(
        &self,
        tables: &MovementTables,
        u: &Unit,
        uflags: u8,
        tile: &Tile,
    ) -> bool {
        (uflags & MOV_U_MILITARY) != 0
            && ((uflags & MOV_U_SEA) != 0
                || !tables.is_water(tile)
                || !self.unit_is_embarked_at(u, tile.pos))
    }

    #[cold]
    #[inline(never)]
    fn enemy_occ_blocks_slow(
        &self,
        tables: &MovementTables,
        owner: usize,
        unit_is_religious: bool,
        can_capture_here: bool,
        occ: &[u32],
    ) -> bool {
        for oid in occ {
            let o = &self.units[oid];
            if o.owner == owner || !self.is_at_war(owner, o.owner) {
                continue;
            }
            let oflags = tables.unit_flags(o.kind);
            if (oflags & MOV_U_AIR) != 0 || unit_is_religious != ((oflags & MOV_U_RELIGIOUS) != 0) {
                continue;
            }
            if (oflags & MOV_U_MILITARY) != 0 || !can_capture_here {
                return true;
            }
        }
        false
    }

    pub(super) fn neighbor_passer_indexed_with<'a>(
        &'a self,
        u: &'a Unit,
        traversal: Option<TraversalClass>,
        precomputed_access: Option<&[bool]>,
        through_units: bool,
    ) -> impl Fn(usize, usize, &Tile, &Tile) -> bool + 'a {
        let tables = movement_tables(&self.rules);
        let patrols = self.non_empty_air_patrols();
        let war_mask = if through_units && patrols.is_none() {
            None
        } else {
            self.war_mask_cached(u.owner)
        };
        let has_enemy_patrols = patrols.as_ref().is_some_and(|patrols| {
            patrols.iter().any(|&(owner, _)| {
                owner != u.owner
                    && match war_mask {
                        Some(mask) => (mask & (1u64 << owner)) != 0,
                        None => self.is_at_war(u.owner, owner),
                    }
            })
        });
        let enemy_patrols = if has_enemy_patrols { patrols } else { None };
        let access_class = self.unit_territory_access_class(u);
        let has_cities = !self.cities.is_empty();
        let players_fit_u64 = self.players.len() <= 64;
        let has_foreign_cities = if !has_cities {
            false
        } else {
            let owners = self.cities.owners_mask();
            if u.owner < 63 {
                (owners & !(1u64 << u.owner)) != 0
            } else {
                owners != 0
            }
        };
        let pack_denied = |slice: &[bool]| -> u64 {
            let mut denied = 0u64;
            for (owner, &ok) in slice.iter().enumerate() {
                if !ok {
                    denied |= 1u64 << owner;
                }
            }
            denied
        };
        let (denied_mask, territory_access_fallback) = if !has_foreign_cities {
            (0u64, None)
        } else if players_fit_u64 {
            let denied = if let Some(slice) = precomputed_access {
                pack_denied(slice)
            } else if access_class == 1 {
                0u64
            } else {
                let key = (u.owner, access_class);
                let cached = self
                    .query_memo
                    .unit_territory_access
                    .borrow()
                    .as_ref()
                    .and_then(|memo| memo.get(&key))
                    .map(|access| pack_denied(access.as_slice()));
                cached.unwrap_or_else(|| {
                    let access = self.unit_territory_access(u);
                    pack_denied(access.as_slice())
                })
            };
            (denied, None)
        } else {
            let access = match precomputed_access {
                Some(slice) => slice.to_vec(),
                None => self.unit_territory_access(u).as_ref().clone(),
            };
            (0u64, Some(access))
        };
        let any_territory_denied = denied_mask != 0
            || territory_access_fallback
                .as_ref()
                .is_some_and(|access| access.iter().any(|&ok| !ok));
        let closed_bounds = if access_class == 0 && self.closed_borders_bind(u.owner) {
            self.closed_borders
                .first()
                .copied()
                .zip(self.closed_borders.last().copied())
        } else {
            None
        };
        let check_territory = any_territory_denied || closed_bounds.is_some();
        let city_slots = self.city_by_pos.slots().as_slice();
        let city_owners = if has_foreign_cities {
            self.cities.dense_owners()
        } else {
            None
        };
        let has_great_person_plots = !through_units && !self.great_person_plots.is_empty();
        let uflags = if through_units {
            0
        } else {
            tables.unit_flags(u.kind)
        };
        let unit_is_religious = (uflags & MOV_U_RELIGIOUS) != 0;
        let uid = u.id;
        move |_from_index, to_index, from_tile, to_tile| {
            let Some(class) = traversal else {
                return false;
            };
            if !tables.class_can_traverse_with_city(None, class, to_tile, || {
                pos_map::CityIndex::names_a_city(city_slots.get(to_index))
            }) {
                return false;
            }
            let pos = to_tile.pos;
            if let Some(patrols) = enemy_patrols.as_deref() {
                if self.enemy_patrol_blocks_tile(patrols, u.owner, war_mask, pos) {
                    return false;
                }
            }
            if from_tile.cliff_edges != [false; 6]
                && to_tile.cliff_edges != [false; 6]
                && !self.unit_can_cross_cliff_between(uid, from_tile, to_tile)
            {
                return false;
            }
            let owner_of = |cid: u32| -> Option<usize> {
                match city_owners.as_deref() {
                    Some(table) => table
                        .get(cid as usize)
                        .copied()
                        .filter(|&o| o != u16::MAX)
                        .map(usize::from),
                    None => self.city_owner_fallback(cid),
                }
            };
            let mut resolved_tile_owner: Option<Option<usize>> = None;
            if check_territory {
                let to_owner = to_tile.owner_city.and_then(owner_of);
                resolved_tile_owner = Some(to_owner);
                match to_owner {
                    Some(owner) => {
                        if let Some(access) = territory_access_fallback.as_ref() {
                            if !access[owner] {
                                return false;
                            }
                        } else if (denied_mask & (1u64 << owner)) != 0 {
                            return false;
                        }
                    }
                    None => {
                        if let Some((min_pos, max_pos)) = closed_bounds {
                            if pos >= min_pos
                                && pos <= max_pos
                                && self.closed_borders.contains(&pos)
                            {
                                return false;
                            }
                        }
                    }
                }
            }
            if has_foreign_cities {
                let city_slot = city_slots.get(to_index);
                if pos_map::CityIndex::names_a_city(city_slot)
                    && owner_of(*city_slot.unwrap()).is_some_and(|owner| owner != u.owner)
                {
                    return false;
                }
                if let Some(district) = to_tile.district {
                    if !to_tile.pillaged && tables.district_is_defensible(district) {
                        let dist_owner = match resolved_tile_owner {
                            Some(owner) => owner,
                            None => to_tile.owner_city.and_then(owner_of),
                        };
                        if dist_owner.is_some_and(|owner| owner != u.owner)
                            && self.defending_district_at(pos).is_some()
                        {
                            return false;
                        }
                    }
                }
            }
            if through_units {
                return true;
            }
            if has_great_person_plots
                && !unit_is_religious
                && self.foreign_great_person_blocks(pos, u.owner)
            {
                return false;
            }
            if let Some(mask) = war_mask {
                if mask != 0 {
                    let occ = self.occ.get_index(to_index);
                    if !occ.is_empty() {
                        let can_capture_here = self.takes_civilians_on(tables, u, uflags, to_tile);
                        for oid in occ {
                            let o = &self.units[oid];
                            if (mask & (1u64 << o.owner)) == 0 {
                                continue;
                            }
                            let oflags = tables.unit_flags(o.kind);
                            if (oflags & MOV_U_AIR) != 0
                                || unit_is_religious != ((oflags & MOV_U_RELIGIOUS) != 0)
                            {
                                continue;
                            }
                            if (oflags & MOV_U_MILITARY) != 0 || !can_capture_here {
                                return false;
                            }
                        }
                    }
                }
            } else {
                let occ = self.occ.get_index(to_index);
                if !occ.is_empty() {
                    let can_capture_here = self.takes_civilians_on(tables, u, uflags, to_tile);
                    if self.enemy_occ_blocks_slow(
                        tables,
                        u.owner,
                        unit_is_religious,
                        can_capture_here,
                        occ,
                    ) {
                        return false;
                    }
                }
            }
            true
        }
    }

    #[inline]
    pub(super) fn neighbor_passer_indexed_for<'a>(
        &'a self,
        u: &'a Unit,
        through_units: bool,
    ) -> impl Fn(usize, usize, &Tile, &Tile) -> bool + 'a {
        let tables = movement_tables(&self.rules);
        self.neighbor_passer_indexed_with(
            u,
            self.unit_traversal_for(u, tables),
            None,
            through_units,
        )
    }

    /// Whether two units belonging to one player contend for a single
    /// stacking layer, and so may not end a turn on the same tile. A Trader
    /// stands with anybody, another Trader included.
    pub(super) fn shares_stacking_layer(&self, kind: Name, other: Name) -> bool {
        let trader = crate::name!("trader");
        if kind == trader || other == trader {
            return false;
        }
        let (spec, ospec) = (&self.rules.units[kind], &self.rules.units[other]);
        // Based aircraft occupy a slot, not the land/naval stacking layer.
        if ospec.domain.as_deref() == Some("air") {
            return false;
        }
        if ospec.class != spec.class {
            return false;
        }
        // Land and naval military units use separate stacking layers,
        // including when the land unit is embarked.
        let separate_military_layers = spec.class == "military"
            && (spec.domain.as_deref() == Some("sea")) != (ospec.domain.as_deref() == Some("sea"));
        !separate_military_layers
    }

    /// Whether two units on the board would contest one stacking layer if they
    /// stood on the same tile. False for an unknown id.
    pub fn units_share_stacking_layer(&self, unit: u32, other: u32) -> bool {
        let (Some(a), Some(b)) = (self.units.get(&unit), self.units.get(&other)) else {
            return false;
        };
        self.shares_stacking_layer(a.kind, b.kind)
    }

    /// Whether this unit may **end its movement** on `pos`.
    ///
    /// The stacking layer is the only rule that separates finishing a move
    /// from crossing a tile, and it is a fact about the destination alone:
    /// nothing here depends on which neighbour the unit arrives from, which is
    /// why a flood can decide it once per tile. Everything a step must satisfy
    /// on the way — terrain, cliffs, borders, zone of control, foreign units —
    /// belongs to [`Game::entry_at`].
    pub(crate) fn can_stop(&self, uid: u32, pos: Pos) -> bool {
        let Some(u) = self.units.get(&uid) else {
            return false;
        };
        let has_gp = !self.great_person_plots.is_empty();
        let occupants = self.unit_ids_at(pos);
        if !has_gp && occupants.is_empty() {
            return true;
        }
        let tables = movement_tables(&self.rules);
        let uflags = tables.unit_flags(u.kind);
        let u_religious = (uflags & MOV_U_RELIGIOUS) != 0;
        // A Great Person the host has on this plot but CIVVIS has no unit for
        // holds the civilian layer for its owner. See `great_person_plots`.
        if has_gp
            && self
                .great_person_plots
                .get(&pos)
                .is_some_and(|owner| *owner == u.owner && (uflags & MOV_U_CIVILIAN) != 0)
        {
            return false;
        }
        for oid in occupants {
            if *oid == uid {
                continue; // where it already stands is somewhere it may stand
            }
            let o = &self.units[oid];
            if o.owner != u.owner {
                let oflags = tables.unit_flags(o.kind);
                // Peace permits crossing, not ending on the foreign unit.
                // Preserve the independent aircraft and religious layers.
                // A foreign Trader is travelling its route and holds no tile:
                // over 28 live games (December 23 and 24, 2026) our
                // soldiers began 202 turns on one's tile at peace, and
                // our Builders 69.
                if (oflags & MOV_U_AIR) == 0
                    && o.kind != movement_names().trader
                    && u_religious == ((oflags & MOV_U_RELIGIOUS) != 0)
                    && !self.is_at_war(u.owner, o.owner)
                {
                    return false;
                }
                continue;
            }
            let stacked = tables
                .shares_stacking_layer_kinds(u.kind, o.kind)
                .unwrap_or_else(|| self.shares_stacking_layer(u.kind, o.kind));
            if stacked {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(super) fn can_stop_indexed_for(
        &self,
        u: &Unit,
        war_mask: Option<u64>,
        has_gp_plots: bool,
        index: usize,
        pos: Pos,
    ) -> bool {
        let tables = movement_tables(&self.rules);
        self.can_stop_indexed_with_tables(
            u,
            tables,
            tables.unit_flags(u.kind),
            war_mask,
            has_gp_plots,
            index,
            pos,
        )
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn can_stop_indexed_with_tables(
        &self,
        u: &Unit,
        tables: &MovementTables,
        uflags: u8,
        war_mask: Option<u64>,
        has_gp_plots: bool,
        index: usize,
        pos: Pos,
    ) -> bool {
        let occupants = self.occ.get_index(index);
        if !has_gp_plots && occupants.is_empty() {
            return true;
        }
        let u_religious = (uflags & MOV_U_RELIGIOUS) != 0;
        if has_gp_plots
            && self
                .great_person_plots
                .get(&pos)
                .is_some_and(|owner| *owner == u.owner && (uflags & MOV_U_CIVILIAN) != 0)
        {
            return false;
        }
        for oid in occupants {
            if *oid == u.id {
                continue;
            }
            let o = &self.units[oid];
            if o.owner != u.owner {
                let oflags = tables.unit_flags(o.kind);
                let at_war = match war_mask {
                    Some(mask) => (mask & (1u64 << o.owner)) != 0,
                    None => self.is_at_war(u.owner, o.owner),
                };
                if !at_war
                    && (oflags & MOV_U_AIR) == 0
                    && o.kind != movement_names().trader
                    && u_religious == ((oflags & MOV_U_RELIGIOUS) != 0)
                {
                    return false;
                }
                continue;
            }
            let stacked = tables
                .shares_stacking_layer_kinds(u.kind, o.kind)
                .unwrap_or_else(|| self.shares_stacking_layer(u.kind, o.kind));
            if stacked {
                return false;
            }
        }
        true
    }

    /// What a one-hex step onto `pos` is allowed to do.
    ///
    /// ★★★★★ CIVILIZATION VI CHECKS THE STACKING LAYER AT THE END OF A MOVE,
    /// NOT AT EVERY STEP. A unit may walk **through** a tile held by its own
    /// unit of the same layer as long as it has the Movement to leave again,
    /// and may not finish its move there. The shipped game's own end-turn
    /// blocker `ENDTURN_BLOCKING_STACKED_UNITS` — which this repository's
    /// Civilization VI bridge already handles, see
    /// `docs/CIV6_COMPUTER_CONTROL.md` — exists precisely because units are
    /// allowed to be stacked in the middle of a turn. Reference basis: the
    /// in-game Civilopedia "Movement" entry,
    /// <https://www.civilopedia.net/en-US/standard-rules/concepts/movement_3/>.
    /// The rule is pinned by `src/game/movement_rule_tests.rs`; the rest of it
    /// is written down in `docs/MOVEMENT.md`.
    ///
    /// ⚠ This was one boolean for both questions until 2026-08-26, and the
    /// whole engine consequently read a friendly unit as a wall: `flow`,
    /// `path_to` and the multi-turn `route_step` all refused to expand across
    /// one, so no column ever filed through a defile and no front line ever
    /// rotated. It was found by a person playing the Tactics arena, not by any
    /// test, screen or ladder — every A/B in this repository plays both arms
    /// under the same rules, so a rule error is invisible to all of them.
    ///
    /// Everything else a step has to satisfy binds identically at every hex of
    /// a path — terrain, cliffs, rivers, borders, zone of control, hostile
    /// cities, and hostile units. Peaceful foreign occupancy permits transit
    /// but still blocks arrival; see the official Civ VI manual, page 72, and
    /// the recorded neutral-warrior passage in `movement_rule_tests`.
    ///
    /// `through_units` drops occupancy altogether and nothing the rules decide
    /// sets it. It exists for the question somebody watching asks about a unit
    /// that is not theirs: how far can that thing reach, given that whatever
    /// is parked in front of it can walk away or die before it matters.
    pub(super) fn entry_at(&self, uid: u32, from: Pos, pos: Pos, through_units: bool) -> Entry {
        if self.wdist(from, pos) != 1 {
            return Entry::Blocked;
        }
        self.entry_at_neighbor(uid, from, pos, through_units)
    }

    /// [`Self::entry_at`] after the caller has obtained `pos` directly from
    /// [`Self::nbrs`] for `from`.
    ///
    /// The one-step check in the general entry gate is vital for ordinary
    /// callers, but repeating it inside a movement flood is redundant: each
    /// candidate is already an in-map neighbor, including across a wrap seam
    /// or around the globe. Keep this helper private so that precondition
    /// remains local to the few loops that establish it.
    pub(super) fn entry_at_neighbor(
        &self,
        uid: u32,
        from: Pos,
        pos: Pos,
        through_units: bool,
    ) -> Entry {
        let u = &self.units[&uid];
        self.entry_at_neighbor_as(u, self.unit_traversal(uid), from, pos, through_units)
    }

    /// [`Self::entry_at_neighbor`] for a caller that has already read the
    /// unit and its `unit_traversal`. A flood steps one unit over a board it
    /// cannot change, so it reads both once rather than once per neighbour.
    pub(super) fn entry_at_neighbor_as(
        &self,
        u: &crate::game::Unit,
        traversal: Option<TraversalClass>,
        from: Pos,
        pos: Pos,
        through_units: bool,
    ) -> Entry {
        let Some(to_index) = self.map.tiles.index_of(pos) else {
            return Entry::Blocked;
        };
        let to_tile = &self.map.tiles.values().as_slice()[to_index];
        self.entry_at_neighbor_resolved(
            u,
            traversal,
            movement_tables(&self.rules),
            from,
            to_index,
            to_tile,
            through_units,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn entry_at_neighbor_resolved(
        &self,
        u: &crate::game::Unit,
        traversal: Option<TraversalClass>,
        tables: &MovementTables,
        from: Pos,
        to_index: usize,
        to_tile: &Tile,
        through_units: bool,
    ) -> Entry {
        let uid = u.id;
        let Some(class) = traversal else {
            return Entry::Blocked;
        };
        let pos = to_tile.pos;
        if !self.class_can_enter_index(tables, class, to_index, to_tile) {
            return Entry::Blocked;
        }
        // Only a fighter actually flying a patrol over this very tile can
        // block the step, and deciding a war is far from free — a city-state's
        // belligerence follows its Suzerain, which is derived from every
        // major's envoys. `has_any_air_patrols` skips cloning the Arc and
        // avoids the patrol loop in every game that fields no fighter.
        if self.has_any_air_patrols() && self.air_patrol_blocks_entry(u.owner, pos) {
            return Entry::Blocked;
        }
        if to_tile.cliff_edges != [false; 6] && !self.unit_can_cross_cliff_from(uid, from, to_tile)
        {
            return Entry::Blocked;
        }
        // Music Censorship is part of the territory gate below, so the route
        // planner and this step can no longer disagree about it.
        let to_territory_owner = to_tile.owner_city.and_then(|cid| self.cities.owner_of(cid));
        match to_territory_owner {
            // The owner is on the board, so ordinary diplomacy is authoritative.
            Some(owner) => {
                if owner != u.owner && !self.unit_has_territory_access(u, owner) {
                    return Entry::Blocked;
                }
            }
            // Nobody on this board holds it — but a live host may still say
            // somebody does, and a border whose owning city has never been seen
            // resolves to `None` here. See [`Game::closed_borders`]: without this
            // arm a scout re-sends the same one-hex step for fifty turns while
            // the empire goes blind. Empty in an ordinary CIVVIS game.
            None => {
                if self.closed_borders_bind(u.owner)
                    && self.closed_borders.contains(&pos)
                    && !self.unit_ignores_closed_borders(u)
                {
                    return Entry::Blocked;
                }
            }
        }
        let city_slot = self.city_by_pos.slots().get(to_index);
        if pos_map::CityIndex::names_a_city(city_slot)
            && self
                .cities
                .owner_of(*city_slot.unwrap())
                .is_some_and(|owner| owner != u.owner)
        {
            return Entry::Blocked;
        }
        if let Some(district) = to_tile.district {
            if !to_tile.pillaged
                && to_territory_owner.is_some_and(|owner| owner != u.owner)
                && tables.district_is_defensible(district)
                && self.defending_district_at(pos).is_some()
            {
                return Entry::Blocked;
            }
        }
        if through_units {
            return Entry::Stop;
        }
        let occ = self.occ.get_index(to_index);
        if occ.is_empty() && self.great_person_plots.is_empty() {
            return Entry::Stop;
        }
        self.entry_from_occupants(u, tables, to_tile, occ)
    }

    #[inline(never)]
    fn entry_from_occupants(
        &self,
        u: &crate::game::Unit,
        tables: &MovementTables,
        to_tile: &Tile,
        occ: &[u32],
    ) -> Entry {
        let pos = to_tile.pos;
        let uflags = tables.unit_flags(u.kind);
        let u_religious = (uflags & MOV_U_RELIGIOUS) != 0;
        let can_capture_here = self.takes_civilians_on(tables, u, uflags, to_tile);
        // One of our own on the layer we would finish on: the step is legal
        // and the arrival is not.
        let mut stacked = false;
        // A Great Person the host has on this plot but CIVVIS has no unit for,
        // read from the plot map. A foreign one blocks every unit but a
        // religious one, at war or not: Firaxis captures no Great Person, and
        // religious units hold a layer of their own (28 live games,
        // December 23 and 24, 2026: Missionaries, Apostles and Gurus entered a
        // rival Great Person's plot 84 times in 18 of them). Live King
        // civvis-20261004T160213Z (game 65) ordered a helicopter MOVE_TO
        // (44,20), a Babylonian Great Scientist's plot beside Kar-Shamash, on
        // turns 193-195 at war with Babylon: the host left it where it stood
        // each turn and its ATTACK on the city struck nothing. One of ours
        // holds the civilian layer against arrival. See `great_person_plots`.
        if !self.great_person_plots.is_empty() {
            if let Some(owner) = self.great_person_plots.get(&pos) {
                if *owner != u.owner {
                    if !u_religious {
                        return Entry::Blocked;
                    }
                } else if (uflags & MOV_U_CIVILIAN) != 0 {
                    stacked = true;
                }
            }
        }
        // Read the occupancy list in place: `units_at` copies it into a fresh
        // `Vec`, and `flow_past` asks this once per neighbour of every tile.
        for oid in occ {
            let o = &self.units[oid];
            if o.owner != u.owner {
                let oflags = tables.unit_flags(o.kind);
                // Based aircraft occupy a slot, not the land/naval stacking
                // layer. A hostile ground unit may enter the base and
                // subsequently pillage it, which triggers forced aircraft
                // scattering.
                if (oflags & MOV_U_AIR) != 0 {
                    continue;
                }
                // Religious units occupy their own layer and may share a tile
                // with any non-religious unit, regardless of diplomacy.
                if u_religious != ((oflags & MOV_U_RELIGIOUS) != 0) {
                    continue;
                }
                if !self.is_at_war(u.owner, o.owner) {
                    if o.kind == movement_names().trader {
                        continue; // see `can_stop`
                    }
                    // Official Civ VI manual p72: passage is legal with enough
                    // movement to leave. Native run 20260909T055408Z t9/t12
                    // crosses a neutral city-state warrior in exactly this way.
                    // Keep scanning: a hostile occupant can still block transit.
                    stacked = true;
                    continue;
                }
                if (oflags & MOV_U_MILITARY) != 0 || !can_capture_here {
                    return Entry::Blocked;
                }
            } else if tables
                .shares_stacking_layer_kinds(u.kind, o.kind)
                .unwrap_or_else(|| self.shares_stacking_layer(u.kind, o.kind))
            {
                // ⚠ Keep scanning. A tile holding one of ours can also hold a
                // foreign religious unit, which blocks the step outright.
                stacked = true;
            }
        }
        if stacked {
            Entry::Pass
        } else {
            Entry::Stop
        }
    }

    /// Whether one unit can be displaced to `pos` without capturing anything,
    /// entering a hostile district, or violating the ordinary stacking layer.
    /// Border expulsion is a teleport, not a move or attack, so enemy units are
    /// never resolved as casualties along the way.
    fn legal_border_displacement(
        &self,
        uid: u32,
        pos: Pos,
        moving: &BTreeSet<u32>,
        forbidden_owner: Option<usize>,
    ) -> bool {
        let open = self.territory_owner_at(pos).is_none_or(|owner| {
            let unit = &self.units[&uid];
            Some(owner) != forbidden_owner
                && (owner == unit.owner
                    || (!self.is_at_war(unit.owner, owner)
                        && self.unit_has_territory_access(unit, owner)))
        });
        open && self.fits_when_displaced(uid, pos, moving)
    }

    /// [`Self::legal_border_displacement`] on anybody's ground.
    pub(super) fn fits_when_displaced(&self, uid: u32, pos: Pos, moving: &BTreeSet<u32>) -> bool {
        let unit = &self.units[&uid];
        let spec = &self.rules.units[unit.kind];
        if spec.domain.as_deref() == Some("air") || !self.unit_can_traverse(uid, pos) {
            return false;
        }
        if self
            .city_at(pos)
            .is_some_and(|city| self.cities[&city].owner != unit.owner)
            || self
                .defending_district_at(pos)
                .is_some_and(|city| self.cities[&city].owner != unit.owner)
        {
            return false;
        }
        self.unit_ids_at(pos).iter().all(|other_id| {
            if moving.contains(other_id) {
                return true;
            }
            let other = &self.units[other_id];
            let other_spec = &self.rules.units[other.kind];
            if other_spec.domain.as_deref() == Some("air") {
                return true;
            }
            if other.owner != unit.owner {
                return false;
            }
            if other_spec.class != spec.class {
                return true;
            }
            spec.class == "military"
                && (spec.domain.as_deref() == Some("sea"))
                    != (other_spec.domain.as_deref() == Some("sea"))
        })
    }

    /// Where Civ VI puts a unit that closing borders turn out: the nearest plot
    /// it may stand on. Home gets no preference. Of 1,008 live units with
    /// neutral ground nearer than their own, 965 landed on the neutral ground;
    /// with both equally near, 91 did and 82 landed at home.
    pub(super) fn border_displacement_destination(
        &self,
        uid: u32,
        forbidden_owner: Option<usize>,
    ) -> Option<Pos> {
        self.nearest_displacement(uid, |member, position, moving| {
            self.legal_border_displacement(member, position, moving, forbidden_owner)
        })
    }

    /// Where a unit goes when the city it stands in passes to someone else: the
    /// nearest plot it fits on, whoever owns the ground, and dry for a land
    /// unit. Level plots go by their coordinates, as the game's own search: 115
    /// of 127 live soldiers passed none that looked free, 25 passed water.
    pub(super) fn turned_out_destination(&self, uid: u32) -> Option<Pos> {
        self.nearest_displacement(uid, |member, position, moving| {
            let spec = &self.rules.units[self.units[&member].kind];
            let at_sea = spec.domain.as_deref() == Some("sea");
            let wet = |tile| self.rules.is_water(tile);
            self.map
                .get(position)
                .is_some_and(|tile| at_sea || !wet(tile))
                && self.fits_when_displaced(member, position, moving)
        })
    }

    /// Whether `uid` may stay where it stands though the ground changed hands.
    pub(super) fn may_stay_put(&self, uid: u32) -> bool {
        let unit = &self.units[&uid];
        let moving: BTreeSet<u32> = std::iter::once(uid).chain(unit.linked_to).collect();
        self.fits_when_displaced(uid, unit.pos, &moving)
    }

    /// The nearest plot that suits `uid` and the unit linked to it.
    pub(super) fn nearest_displacement(
        &self,
        uid: u32,
        suits: impl Fn(u32, Pos, &BTreeSet<u32>) -> bool,
    ) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let moving: BTreeSet<u32> = std::iter::once(uid).chain(unit.linked_to).collect();
        let mut nearest: Option<(i32, Pos)> = None;
        for position in self.map.tiles.keys().copied() {
            let here = (self.wdist(unit.pos, position), position);
            if nearest.is_some_and(|found| found <= here) {
                continue;
            }
            if moving
                .iter()
                .all(|member| suits(*member, position, &moving))
            {
                nearest = Some(here);
            }
        }
        nearest.map(|(_, position)| position)
    }

    pub(super) fn displace_unit_from_closed_border(
        &mut self,
        uid: u32,
        forbidden_owner: Option<usize>,
    ) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        if unit.linked_to.is_some() && !self.is_linked_leader(uid) {
            return;
        }
        let Some(destination) = self.border_displacement_destination(uid, forbidden_owner) else {
            return;
        };
        let company = self.company_of(uid);
        for member in &company {
            self.relocate(*member, destination);
        }
        for member in company {
            let maximum = self.unit_max_moves(member);
            self.units.get_mut(&member).unwrap().moves_left =
                self.units[&member].moves_left.min(maximum);
        }
    }

    /// `can_stop` for a unit and the one linked to it.
    pub(super) fn pair_can_stop(&self, uid: u32, pos: Pos) -> bool {
        let peer = self.units.get(&uid).and_then(|unit| unit.linked_to);
        self.can_stop(uid, pos) && peer.is_none_or(|peer| self.can_stop(peer, pos))
    }

    /// `uid` and all that goes where it goes from its tile: the unit linked to
    /// it, and a carrier's aircraft.
    pub(super) fn company_of(&self, uid: u32) -> Vec<u32> {
        let unit = &self.units[&uid];
        let carrier = unit.kind == movement_names().aircraft_carrier;
        let here = self.unit_ids_at(unit.pos).iter().copied();
        let along = here.filter(|id| {
            let other = &self.units[id];
            let aboard = carrier
                && other.owner == unit.owner
                && self.rules.units[other.kind].domain.as_deref() == Some("air");
            *id != uid && (unit.linked_to == Some(*id) || aboard)
        });
        std::iter::once(uid).chain(along).collect()
    }

    /// Civ VI expels units when an access grant lapses. Reconcile one mover at
    /// the start of its turn, and all movers when Early Empire first changes a
    /// territory owner's borders from universally open to enforced.
    pub(super) fn reconcile_closed_border_units(&mut self, mover: Option<usize>) {
        let mut displaced: Vec<(u32, usize)> = self
            .units
            .values()
            .filter(|unit| mover.is_none_or(|owner| unit.owner == owner))
            .filter(|unit| self.rules.units[unit.kind].domain.as_deref() != Some("air"))
            .filter_map(|unit| {
                let territory_owner = self.territory_owner_at(unit.pos)?;
                (!self.unit_has_territory_access(unit, territory_owner))
                    .then_some((unit.id, territory_owner))
            })
            .collect();
        displaced.sort_unstable();
        for (uid, territory_owner) in displaced {
            self.displace_unit_from_closed_border(uid, Some(territory_owner));
        }
    }

    pub(super) fn is_linked_leader(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let Some(peer) = unit.linked_to.and_then(|id| self.units.get(&id)) else {
            return false;
        };
        if peer.owner != unit.owner || peer.pos != unit.pos || peer.linked_to != Some(uid) {
            return false;
        }
        let tables = movement_tables(&self.rules);
        let uf = tables.unit_flags(unit.kind);
        let pf = tables.unit_flags(peer.kind);
        (uf & MOV_U_MILITARY) != 0
            && ((pf & MOV_U_MILITARY) == 0 || ((uf & MOV_U_SEA) != 0 && (pf & MOV_U_SEA) == 0))
    }
}

#[cfg(test)]
mod helicopter_native_movement_tests {
    use super::*;

    fn open_ground() -> Game {
        let mut game = Game::new_full(2, 40, 24, 154247, 250, 0, false);
        let initial: Vec<_> = game.units.keys().copied().collect();
        for uid in initial {
            game.remove_unit(uid);
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.road = 0;
        }
        game.current = 0;
        game
    }

    #[test]
    fn helicopter_native_movement_keeps_roads_and_ignores_rough_terrain_and_rivers() {
        let mut game = open_ground();
        let a = (14, 10);
        let b = (15, 10);
        let tile = game.map.tiles.get_mut(&b).unwrap();
        tile.hills = true;
        tile.feature = Some(crate::name!("forest"));
        assert!(game.map.set_river_edge(a, b, true));
        let helicopter = game.spawn_test_unit("helicopter", 0, a);
        let cavalry = game.spawn_test_unit("cavalry", 0, a);

        assert!(game.unit_step_cost(cavalry, a, b) > 3.0);
        assert_eq!(game.unit_step_cost(helicopter, a, b), 1.0);
        game.map.tiles.get_mut(&a).unwrap().road = 5;
        game.map.tiles.get_mut(&b).unwrap().road = 5;
        assert_eq!(game.unit_step_cost(helicopter, a, b), 0.25);

        game.map.tiles.get_mut(&b).unwrap().road = 0;
        game.map.tiles.get_mut(&b).unwrap().terrain = crate::name!("mountain");
        assert!(!game.unit_can_traverse(helicopter, b));
    }

    #[test]
    fn helicopter_native_movement_spends_the_archived_approachs_four_then_one() {
        let mut game = open_ground();
        let a = (12, 10);
        let water = (13, 10);
        let shore = (14, 10);
        let ring = (15, 10);
        for pos in [a, water] {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        }
        let shore_tile = game.map.tiles.get_mut(&shore).unwrap();
        shore_tile.hills = true;
        shore_tile.feature = Some(crate::name!("forest"));
        game.map.tiles.get_mut(&ring).unwrap().hills = true;
        // Amsterdam's late-game embarked allowance is six. The three naval
        // upgrades keep the first water step from clipping it to the early
        // game's two-point cap before it reaches the wooded shore.
        for tech in [
            crate::name!("shipbuilding"),
            crate::name!("square_rigging"),
            crate::name!("steam_power"),
            crate::name!("combustion"),
        ] {
            game.players[0].techs.insert(tech);
        }
        let uid = game.spawn_test_unit("helicopter", 0, a);
        let embarked_allowance = game.unit_max_moves_at(uid, a);
        assert_eq!(embarked_allowance, 6.0);
        assert_eq!(game.unit_max_moves_at(uid, water), 6.0);
        assert_eq!(game.unit_max_moves_at(uid, shore), 4.0);
        game.units.get_mut(&uid).unwrap().moves_left = embarked_allowance;
        assert!(game.is_embarked(&game.units[&uid]));
        assert_eq!(game.unit_step_cost(uid, a, water), 1.0);
        assert_eq!(game.unit_step_cost(uid, water, shore), 3.0);
        assert_eq!(game.unit_step_cost(uid, shore, ring), 1.0);
        assert_eq!(game.path_to(uid, shore), Some(vec![water, shore]));
        game.apply(
            0,
            &Action::MoveTo {
                unit: uid,
                to: shore,
            },
        )
        .unwrap();
        assert_eq!(game.units[&uid].pos, shore);
        assert!(!game.is_embarked(&game.units[&uid]));
        // Pre-clamping to the 4-MP land allowance before deducting the 3-MP
        // disembark leaves 1.0 MP (sufficient to enter the next hill for 1.0).
        assert_eq!(game.units[&uid].moves_left, 1.0);
        game.apply(
            0,
            &Action::MoveTo {
                unit: uid,
                to: ring,
            },
        )
        .unwrap();
        assert_eq!(game.units[&uid].moves_left, 0.0);
        game.remove_unit(uid);

        // With a +1 land movement aura/bonus (5 MP on land, e.g. Supply Convoy
        // or Great General in a late-game siege), the same landing retains 2.0
        // MP and still holds 1.0 MP after entering the ring hill to strike.
        let uid2 = game.spawn_test_unit("helicopter", 0, a);
        game.units.get_mut(&uid2).unwrap().bonus_moves = 1.0;
        game.units.get_mut(&uid2).unwrap().moves_left = game.unit_max_moves_at(uid2, a);
        assert_eq!(game.unit_max_moves_at(uid2, shore), 5.0);
        game.apply(
            0,
            &Action::MoveTo {
                unit: uid2,
                to: shore,
            },
        )
        .unwrap();
        assert_eq!(game.units[&uid2].moves_left, 2.0);
        game.apply(
            0,
            &Action::MoveTo {
                unit: uid2,
                to: ring,
            },
        )
        .unwrap();
        assert_eq!(game.units[&uid2].moves_left, 1.0);
    }

    #[test]
    fn a_linked_pair_that_must_turn_back_stays_together() {
        let (from, through, to) = ((10, 10), (11, 10), (12, 10));
        // Another support unit at the goal turns the siege tower away there, and
        // what stands on the tile before it lets one of the pair stay, or none.
        for between in ["battering_ram", "archer"] {
            let mut game = open_ground();
            for tile in game.map.tiles.values_mut() {
                if ![from, through, to].contains(&tile.pos) {
                    tile.terrain = crate::name!("mountain");
                }
            }
            let warrior = game.spawn_test_unit("warrior", 0, from);
            let tower = game.spawn_test_unit("siege_tower", 0, from);
            game.do_link_units(0, warrior, tower).unwrap();
            game.spawn_test_unit(between, 0, through);
            game.spawn_test_unit("battering_ram", 0, to);

            let order = Action::MoveTo { unit: warrior, to };
            game.apply(0, &order).unwrap();

            for unit in [warrior, tower] {
                assert_eq!(game.units[&unit].pos, from, "past a {between}");
                assert_eq!(game.units[&unit].moves_left, 0.0);
            }
        }
    }

    #[test]
    fn mixed_road_step_charges_the_slower_connected_route() {
        // Shipped `Base/Assets/Gameplay/Data/Routes.xml`: Ancient/Medieval 1.0,
        // Industrial 0.75, Modern 0.5, Railroad 0.25. Live Phoenicia t104: a
        // Builder walking Medieval -> Medieval -> Industrial spends 1.0 + 1.0 =
        // 2.0 MP, leaving 0.0 (not 0.25) so no follow-up IMPROVE is legal.
        let mut game = open_ground();
        let a = (10, 10);
        let b = (11, 10);
        let c = (12, 10);
        game.map.tiles.get_mut(&a).unwrap().road = 2; // Medieval
        game.map.tiles.get_mut(&b).unwrap().road = 2; // Medieval
        game.map.tiles.get_mut(&c).unwrap().road = 3; // Industrial
        game.map.tiles.get_mut(&c).unwrap().hills = true;
        let uid = game.spawn_test_unit("builder", 0, a);
        assert_eq!(game.unit_step_cost(uid, a, b), 1.0);
        assert_eq!(game.unit_step_cost(uid, b, c), 1.0);
        assert_eq!(game.unit_step_cost(uid, c, b), 1.0);

        game.apply(0, &Action::MoveTo { unit: uid, to: c }).unwrap();
        assert_eq!(game.units[&uid].pos, c);
        assert_eq!(game.units[&uid].moves_left, 0.0);

        // Industrial (0.75) <-> Modern (0.5) pays 0.75 in both directions.
        game.map.tiles.get_mut(&b).unwrap().road = 4; // Modern
        assert_eq!(game.unit_step_cost(uid, b, c), 0.75);
        assert_eq!(game.unit_step_cost(uid, c, b), 0.75);
    }

    #[test]
    fn disembark_preclamps_to_land_max_and_invalidates_host_embarked_max_moves() {
        // Live England t123 (Royal Navy Dockyard -> Tundra Forest) & t139
        // (Coast -> Tundra Forest): an embarked Builder (5/5 MP) landing onto
        // 2-MP terrain pre-clamps to its 2-MP land allowance before paying cost,
        // leaving 0.0 MP (not 2.0 or 3.0 from stale host embarked `max_moves`).
        let mut game = open_ground();
        let sea = (10, 10);
        let shore = (11, 10);
        let inland = (12, 10);
        game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        game.map.tiles.get_mut(&sea).unwrap().district = Some(crate::name!("harbor"));
        game.map.tiles.get_mut(&shore).unwrap().feature = Some(crate::name!("forest"));
        for tech in [
            crate::name!("shipbuilding"),
            crate::name!("square_rigging"),
            crate::name!("steam_power"),
        ] {
            game.players[0].techs.insert(tech);
        }
        let uid = game.spawn_test_unit("builder", 0, sea);
        assert_eq!(game.unit_max_moves_at(uid, sea), 5.0);
        assert_eq!(game.unit_max_moves_at(uid, shore), 2.0);
        game.units.get_mut(&uid).unwrap().moves_left = 5.0;
        game.units.get_mut(&uid).unwrap().host_embarked = Some((sea, true));
        std::sync::Arc::make_mut(&mut game.host_unit_facts).insert(
            uid,
            crate::game::HostUnitFacts {
                max_moves: Some(5.0),
                ..Default::default()
            },
        );
        // Flood must know landing on `shore` leaves 0 MP, so `inland` is
        // unreachable this turn and `flow` reports 0.0 MP left at `shore`.
        assert!(!game.reachable(uid).contains(&inland));
        let landed_moves = game
            .flow(uid, sea, 5.0)
            .into_iter()
            .find(|(pos, _)| *pos == shore)
            .map(|(_, rem)| rem);
        assert_eq!(landed_moves, Some(0.0));

        game.apply(
            0,
            &Action::MoveTo {
                unit: uid,
                to: shore,
            },
        )
        .unwrap();
        assert_eq!(game.units[&uid].pos, shore);
        assert!(!game.is_embarked(&game.units[&uid]));
        assert_eq!(game.unit_max_moves(uid), 2.0);
        assert_eq!(game.units[&uid].moves_left, 0.0);
    }

    #[test]
    fn embark_preclamps_and_open_land_into_harbor_pays_surcharge() {
        // Shipped `GlobalParameters.xml:402` (`MOVEMENT_EMBARK_COST = 2`) and
        // `Districts.xml:43,47,63` (`FreeEmbark="true"`).
        // Embarking from open land onto a Harbor pays the +2 surcharge (4/4 ->
        // min(4, 3) - 3 = 0), while embarking from a coastal City Center onto
        // Coast waives the surcharge and pre-clamps (4/4 -> min(4, 3) - 1 = 2).
        let mut game = open_ground();
        let land = (10, 10);
        let harbor = (11, 10);
        let coast = (11, 11);
        let city_pos = (10, 11);
        game.map.tiles.get_mut(&harbor).unwrap().terrain = crate::name!("coast");
        game.map.tiles.get_mut(&harbor).unwrap().district = Some(crate::name!("harbor"));
        game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
        game.place_city(0, city_pos, Some("Port".into()));
        for tech in [crate::name!("shipbuilding"), crate::name!("square_rigging")] {
            game.players[0].techs.insert(tech);
        }

        let horse_land = game.spawn_test_unit("horseman", 0, land);
        assert_eq!(game.unit_max_moves_at(horse_land, land), 4.0);
        assert_eq!(game.unit_max_moves_at(horse_land, harbor), 3.0);
        assert_eq!(game.unit_step_cost(horse_land, land, harbor), 3.0);
        game.apply(
            0,
            &Action::MoveTo {
                unit: horse_land,
                to: harbor,
            },
        )
        .unwrap();
        assert_eq!(game.units[&horse_land].moves_left, 0.0);

        let horse_city = game.spawn_test_unit("horseman", 0, city_pos);
        assert_eq!(game.unit_step_cost(horse_city, city_pos, coast), 1.0);
        game.apply(
            0,
            &Action::MoveTo {
                unit: horse_city,
                to: coast,
            },
        )
        .unwrap();
        assert_eq!(game.units[&horse_city].moves_left, 2.0);
    }

    #[test]
    fn moving_sole_spotter_trims_stale_host_observed_ranged_target() {
        // Live Phoenicia t146: a Battleship (`BaseSightRange = 2`, `Range = 3`,
        // `Base/Assets/Gameplay/Data/Units.xml`) starts at distance 1 from an
        // enemy city (`host_observed` contains the city from frame start) and
        // sails to distance 3 with no other spotter. The city must drop out of
        // `host_observed` so `ranged_order_is_legal` refuses the blind shot.
        let mut game = open_ground();
        let city = (14, 10);
        let near = (13, 10);
        let mid = (12, 10);
        let far = (11, 10);
        for pos in [near, mid, far] {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        }
        game.place_city(1, city, Some("Target".into()));
        game.at_war.insert((0, 1));
        let ship = game.spawn_test_unit("battleship", 0, near);
        // Opening frame `host_observed` includes the city because `ship` stood at `near`.
        game.mark_observed_by(0);
        game.host_observed = std::sync::Arc::new(std::collections::BTreeSet::from([near, city]));
        {
            let vis = game.player_vision_frame(0);
            let viewers = game.visibility_viewers(0);
            assert!(game.ranged_order_is_legal(0, ship, city, &vis, &viewers));
        }

        game.apply(
            0,
            &Action::MoveTo {
                unit: ship,
                to: far,
            },
        )
        .unwrap();
        assert!(!game.host_observed.is_empty());
        assert!(!game.host_observed.contains(&city));
        let vis = game.player_vision_frame(0);
        let viewers = game.visibility_viewers(0);
        assert!(!game.ranged_order_is_legal(0, ship, city, &vis, &viewers));
    }
}
