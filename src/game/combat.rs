//! Combat: what a unit can attack, how strong it is, and what a fight
//! leaves behind.
//!
//! Attack range and reach (`unit_attack_range`, `attack_reach` and its
//! flood-fill cache), how many attacks a unit has and whether siege can
//! attack after moving, ranged attack strength and the government,
//! governor and ranged defence bonuses, city strikes and city damage, the
//! mass driver, combat XP, combat weariness, and emergency combat records.
//!
//! Experience and promotions: the XP a unit earns, scaled by difficulty
//! (`modified_xp`, `handicap_xp_pct`, `award_xp`), the threshold and
//! pending promotion, the promotions a unit may take and the offer key the
//! host uses, a promotion's or unit ability's effect (`promotion_effect`,
//! `unit_effect`), the Rock Band's any-promotion rule, the
//! versus-class bonus (`vs_bonus`), and formations (`formation_unlocked`,
//! `unit_formation_bonus`). These moved verbatim out of the main
//! `impl Game` block in `game.rs` later the same day.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;
use std::cell::RefCell;

const CU_MILITARY: u8 = 1 << 0;
const CU_MELEE: u8 = 1 << 1;
const CU_RANGED: u8 = 1 << 2;
const CU_AIR: u8 = 1 << 3;
const CU_SEA: u8 = 1 << 4;
const CU_SIEGE: u8 = 1 << 5;
const CU_SIEGE_PROMO: u8 = 1 << 6;
const CU_GDR: u8 = 1 << 7;

#[derive(Clone, Copy, Default)]
struct UnitCombatMeta {
    flags: u8,
    base_range: i32,
    see_through_woods: f64,
}

struct CombatRuleTables {
    unit_meta: Vec<UnitCombatMeta>,
    promo_see_through_woods: Vec<f64>,
    promo_range: Vec<f64>,
}

impl CombatRuleTables {
    fn build(rules: &Rules) -> Self {
        let stw = crate::name!("see_through_woods");
        let range_eff = crate::name!("range");
        let gdr = crate::name!("giant_death_robot");
        let mut unit_meta = Vec::new();
        for (&name, spec) in &rules.units {
            let id = name.id() as usize;
            if id >= unit_meta.len() {
                unit_meta.resize(id + 1, UnitCombatMeta::default());
            }
            let mut flags = 0u8;
            if spec.class == "military" {
                flags |= CU_MILITARY;
            }
            if spec.is_melee_capable() {
                flags |= CU_MELEE;
            }
            if spec.has_ranged_attack() {
                flags |= CU_RANGED;
            }
            if spec.domain.as_deref() == Some("air") {
                flags |= CU_AIR;
            } else if spec.domain.as_deref() == Some("sea") {
                flags |= CU_SEA;
            }
            if spec.siege {
                flags |= CU_SIEGE;
            }
            if spec.promotion_class == "siege" {
                flags |= CU_SIEGE_PROMO;
            }
            if name == gdr {
                flags |= CU_GDR;
            }
            let see_through_woods = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects.get_name(stw).unwrap_or(0.0)
            };
            unit_meta[id] = UnitCombatMeta {
                flags,
                base_range: spec.range.max(1),
                see_through_woods,
            };
        }
        let mut promo_see_through_woods = Vec::new();
        let mut promo_range = Vec::new();
        for (&name, spec) in &rules.promotions {
            if spec.effects.is_empty() {
                continue;
            }
            let id = name.id() as usize;
            let val = spec.effects.get_name(stw).unwrap_or(0.0);
            if val != 0.0 {
                if id >= promo_see_through_woods.len() {
                    promo_see_through_woods.resize(id + 1, 0.0);
                }
                promo_see_through_woods[id] = val;
            }
            let rval = spec.effects.get_name(range_eff).unwrap_or(0.0);
            if rval != 0.0 {
                if id >= promo_range.len() {
                    promo_range.resize(id + 1, 0.0);
                }
                promo_range[id] = rval;
            }
        }
        Self {
            unit_meta,
            promo_see_through_woods,
            promo_range,
        }
    }

    #[inline]
    fn meta_of(&self, kind: Name) -> Option<UnitCombatMeta> {
        self.unit_meta
            .get(kind.id() as usize)
            .copied()
            .filter(|m| m.base_range > 0)
    }

    #[inline]
    fn unit_has_see_through_woods(&self, unit: &Unit, base_stw: f64) -> bool {
        let mut total = base_stw;
        if !unit.promotions.is_empty() && !self.promo_see_through_woods.is_empty() {
            for &promo in &unit.promotions {
                total += self
                    .promo_see_through_woods
                    .get(promo.id() as usize)
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        total > 0.0
    }

    #[inline]
    fn promo_range_bonus(&self, unit: &Unit) -> i32 {
        if unit.promotions.is_empty() || self.promo_range.is_empty() {
            return 0;
        }
        let mut total = 0.0;
        for &promo in &unit.promotions {
            total += self
                .promo_range
                .get(promo.id() as usize)
                .copied()
                .unwrap_or(0.0);
        }
        total as i32
    }
}

struct CachedCombatTables {
    rules_ptr: usize,
    rules_weak: std::sync::Weak<Rules>,
    tables: CombatRuleTables,
}

#[derive(Default)]
struct AttackHeightCache {
    gen: u32,
    blocker_gen: Vec<u32>,
    blocker_val: Vec<i8>,
    target_gen: Vec<u32>,
    target_val: Vec<i8>,
}

impl AttackHeightCache {
    #[inline]
    fn begin(&mut self, len: usize) -> u32 {
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.blocker_gen.fill(0);
            self.target_gen.fill(0);
            self.gen = 1;
        }
        if self.blocker_gen.len() < len {
            self.blocker_gen.resize(len, 0);
            self.blocker_val.resize(len, 0);
            self.target_gen.resize(len, 0);
            self.target_val.resize(len, 0);
        }
        self.gen
    }
}

#[derive(Default)]
struct AttackReachScratch {
    flood: Vec<(usize, Pos, f64)>,
    words: Vec<u64>,
    height_cache: AttackHeightCache,
}

thread_local! {
    static ATTACK_REACH_SCRATCH: RefCell<AttackReachScratch> =
        RefCell::new(AttackReachScratch::default());
    static COMBAT_TABLES_CACHE: RefCell<[Option<CachedCombatTables>; 2]> =
        const { RefCell::new([const { None }; 2]) };
}

#[inline]
fn with_combat_tables<R>(rules: &Arc<Rules>, f: impl FnOnce(&CombatRuleTables) -> R) -> R {
    let ptr = Arc::as_ptr(rules) as usize;
    COMBAT_TABLES_CACHE.with(|cell| {
        let mut slots = cell.borrow_mut();
        // Holding `rules_weak` keeps the old `ArcInner` allocation pinned at
        // `rules_ptr` until `rules_weak` is dropped, so a matching pointer with
        // `strong_count() > 0` guarantees identity without atomic RMWs.
        if let Some(slot) = slots[0].as_ref() {
            if slot.rules_ptr == ptr && slot.rules_weak.strong_count() > 0 {
                return f(&slot.tables);
            }
        }
        if let Some(slot) = slots[1].as_ref() {
            if slot.rules_ptr == ptr && slot.rules_weak.strong_count() > 0 {
                slots.swap(0, 1);
                return f(&slots[0].as_ref().unwrap().tables);
            }
        }
        let tables = CombatRuleTables::build(rules);
        slots[1] = slots[0].take();
        slots[0] = Some(CachedCombatTables {
            rules_ptr: ptr,
            rules_weak: Arc::downgrade(rules),
            tables,
        });
        f(&slots[0].as_ref().unwrap().tables)
    })
}

#[cfg(test)]
mod attack_target_tests;
#[cfg(test)]
mod gaesatae_tests;
#[cfg(test)]
mod strike_boundary_tests;

/// A step that spends the remaining movement on terrain can neither
/// expand nor attack. Its price reads the two endpoints. The envelope
/// already watches every neighbor of the source for unit changes and
/// extends the map watch by at least one tile. A faster route to the
/// same destination still enters the flood.
///
/// Apply the cutoff *before* zones of control. A ZOC stop with movement
/// to spare can still strike in the stricter approach flood. Keeping that
/// zero score here watches the adjacent unit responsible for the stop.
#[cfg(test)]
#[derive(Default)]
struct AttackFootprint(Vec<(Pos, f64)>);

#[cfg(test)]
impl MovementFloodOutput<f64> for AttackFootprint {
    const NEEDS_MOVEMENT_LEFT: bool = true;

    fn reserve_reached(&mut self, count: usize) {
        self.0.reserve(count);
    }

    fn push_reached(&mut self, pos: Pos, remaining: f64) {
        self.0.push((pos, remaining));
    }
}

#[derive(Default)]
struct AttackFootprintIndexed(Vec<(usize, Pos, f64)>);

impl MovementFloodOutput<f64> for AttackFootprintIndexed {
    const NEEDS_MOVEMENT_LEFT: bool = true;

    fn reserve_reached(&mut self, count: usize) {
        self.0.reserve(count);
    }

    fn push_reached(&mut self, pos: Pos, remaining: f64) {
        self.0.push((usize::MAX, pos, remaining));
    }

    #[inline]
    fn push_reached_indexed(&mut self, index: usize, pos: Pos, remaining: f64) {
        self.0.push((index, pos, remaining));
    }
}

#[derive(Default)]
struct IndexedFlood(Vec<(usize, Pos, f64)>);

impl MovementFloodOutput<f64> for IndexedFlood {
    fn reserve_reached(&mut self, count: usize) {
        self.0.reserve(count);
    }

    fn push_reached(&mut self, pos: Pos, remaining: f64) {
        self.0.push((usize::MAX, pos, remaining));
    }

    #[inline]
    fn push_reached_indexed(&mut self, index: usize, pos: Pos, remaining: f64) {
        self.0.push((index, pos, remaining));
    }
}

impl Game {
    /// The Gaesatae's matchup compares the printed melee strength of the
    /// two unit types, not the ranged stat or the current effective strength.
    /// Live Gaul vs Maya T9 t37 and later reports +10 in the native preview.
    pub(super) fn gaesatae_unit_bonus(&self, unit: &Unit, opponent: Name) -> f64 {
        if unit.kind == "gaesatae"
            && self.rules.units[opponent].strength > self.rules.units[unit.kind].strength
        {
            10.0
        } else {
            0.0
        }
    }

    /// Before wounds or a landing penalty. City Centers and freestanding
    /// defending districts share the opponent-is-district rule. Never also
    /// add the stronger-unit bonus for the unit stationed inside.
    pub(super) fn melee_strength_against_district(&self, unit: &Unit, owner: usize) -> f64 {
        self.unit_unembarked_strength(unit)
            + self.vs_bonus(unit.owner, owner)
            + if unit.kind == "gaesatae" { 5.0 } else { 0.0 }
    }

    /// Charge one bout of fighting. `WAR_WEARINESS_PER_COMBAT_IN_FOREIGN_LANDS`
    /// is 2 and `_IN_ALLIED_LANDS` is 1; fighting on your own soil is the
    /// cheapest case. Policy and government reductions apply here, which is
    /// what makes `war_weariness_multiplier` mean anything.
    pub(super) fn accrue_combat_weariness(&mut self, pid: usize, at: Pos) {
        if !self.at_war_with_any_civilization(pid) {
            return;
        }
        let owner = self
            .map
            .get(at)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| self.cities.get(&cid))
            .map(|city| city.owner);
        let home = owner == Some(pid);
        let points = match owner {
            Some(other) if other == pid => 1.0,
            Some(other) if self.are_allied(pid, other) || self.same_team(pid, other) => 1.0,
            _ => 2.0,
        };
        self.add_war_weariness(pid, points * self.war_weariness_multiplier(pid, home));
    }

    /// Whether a siege unit may still attack after moving this turn.
    /// Civilization VI's data gives every siege unit "Cannot move and attack
    /// in the same turn" (`ABILITY_NO_MOVE_AND_SHOOT`), lifted by Expert Crew.
    /// Our own seat was exempt from October 2026 on a measurement that 94 of
    /// 104 such shots resolved. In the 33 live logs of 2026-11-09 and 10 with
    /// siege shots, the host refused 75 of 76, and the exemption left guns
    /// marched into a city's reach to fire shots that never came.
    ///
    /// A player attachment can lift it for every siege unit the player owns:
    /// RHAI v5's AI-only Siege Move-and-Shoot
    /// (`MODIFIER_PLAYER_UNIT_ADJUST_MOVE_AND_ATTACK`; `data/modifiers.json`,
    /// `rhai5`).
    pub(crate) fn siege_may_attack_after_moving(&self, unit: &Unit) -> bool {
        self.promotion_effect(unit, crate::name!("attack_after_move")) > 0.0
            || self.policy_effect(unit.owner, crate::name!("siege_attack_after_move")) > 0.0
    }

    pub(super) fn unit_max_attacks(&self, uid: u32) -> i32 {
        self.units
            .get(&uid)
            .map(|unit| 1 + self.promotion_effect(unit, crate::name!("extra_attacks")) as i32)
            .unwrap_or(1)
    }

    /// Kabul doubles experience from every battle the unit initiates,
    /// including attacks on City Centers and Encampments. Unit-vs-unit
    /// combat applies its strength-sensitive award separately below.
    pub(super) fn award_initiated_combat_xp(&mut self, uid: u32, amount: f64) {
        let multiplier = if self
            .units
            .get(&uid)
            .is_some_and(|unit| self.grants_city_state_unique_bonus(unit.owner, "Kabul"))
        {
            2.0
        } else {
            1.0
        };
        self.award_xp(uid, amount * multiplier);
    }

    /// Unit-vs-unit XP is based on relative base Combat Strength. Kills
    /// double that component. The final, modified award is capped at 8 XP.
    pub(super) fn award_unit_combat_xp(
        &mut self,
        uid: u32,
        opponent: &Unit,
        ranged: bool,
        attacking: bool,
        killed_opponent: bool,
    ) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        if !self.rules.units[unit.kind].earns_xp {
            return;
        }
        if self.promotion_pending(uid) {
            return;
        }
        if self.players[opponent.owner].is_barbarian && unit.level >= 2 {
            // Once a unit has its first promotion, combat with Barbarians and
            // Free Cities grants exactly 1 XP regardless of other modifiers.
            self.units.get_mut(&uid).unwrap().xp += 1;
            return;
        }
        let own = self.rules.units[unit.kind].strength.max(1.0);
        let other = self.rules.units[opponent.kind].strength.max(1.0);
        let mut relative = other / own;
        if killed_opponent {
            relative *= 2.0;
        }
        let mut amount =
            relative + if ranged { 1.0 } else { 2.0 } + if attacking { 1.0 } else { 0.0 };
        if attacking && self.grants_city_state_unique_bonus(unit.owner, "Kabul") {
            amount *= 2.0;
        }
        // The shipped cap on experience from one combat (8 since Rise and Fall).
        let gained = self.modified_xp(uid, amount).min(8);
        self.units.get_mut(&uid).unwrap().xp += gained;
    }

    /// Whether this unit's domain lets it melee that tile at all -- the check
    /// `do_attack` applies before anything else about the fight. A land unit
    /// proposing a shot at a ship never gets past here.
    pub(crate) fn unit_can_melee_target_domain(&self, uid: u32, target: Pos) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let Some(tile) = self.map.get(target) else {
            return false;
        };
        self.melee_target_domain(unit)(tile)
    }

    fn melee_target_domain<'a>(&'a self, unit: &Unit) -> impl Fn(&Tile) -> bool + 'a {
        let land_only = self.rules.units[unit.kind].domain.as_deref() != Some("sea")
            && unit.kind != "giant_death_robot";
        let tables = movement::movement_tables(&self.rules);
        let traversal = if land_only {
            None
        } else {
            self.unit_traversal(unit.id)
        };
        move |tile| {
            // Land units may disembark into a melee attack, but may never
            // initiate one into a water tile.
            if land_only {
                !tables.is_water(tile)
            } else {
                traversal.is_some_and(|class| self.class_can_traverse(class, tile))
            }
        }
    }

    fn oligarchy_applies(spec: &crate::rules::UnitSpec) -> bool {
        matches!(
            spec.promotion_class.as_str(),
            "melee" | "anti_cavalry" | "naval_melee"
        )
    }

    /// The government's Combat Strength, with the two conditions the shipped
    /// abilities carry. Oligarchy's +4 reaches melee, anti-cavalry and naval
    /// melee only. Fascism's is `FASCISM_ATTACK_BUFF`, whose
    /// `FASCISM_REQUIREMENTS` is a single `REQUIREMENT_PLAYER_IS_ATTACKING` —
    /// it is an attacking bonus, and paying it on defence made the domination
    /// government strictly stronger than the one Civ VI ships.
    pub(super) fn government_combat_bonus(&self, u: &Unit, attacking: bool) -> f64 {
        let bonus = self.gov_effects(u.owner).combat_strength;
        match self.players[u.owner].government.as_deref() {
            Some("oligarchy") if !Self::oligarchy_applies(&self.rules.units[u.kind]) => 0.0,
            Some("fascism") if !attacking => 0.0,
            _ => bonus,
        }
    }

    pub(super) fn governor_unit_defense_bonus(&self, unit: &Unit) -> f64 {
        self.map.tiles[&unit.pos]
            .owner_city
            .filter(|city_id| {
                self.cities
                    .get(city_id)
                    .is_some_and(|city| city.owner == unit.owner)
            })
            .map(|city_id| {
                self.governor_effect(unit.owner, city_id, crate::name!("city_unit_defense"))
            })
            .unwrap_or(0.0)
    }

    pub(super) fn ranged_defense_bonus(&self, unit: &Unit, city_attack: bool) -> f64 {
        self.unit_effect(unit, "defend_ranged")
            + if city_attack {
                self.unit_effect(unit, "defend_city_attack")
            } else {
                0.0
            }
    }

    /// Gathering Storm's ABILITY_THE_RAVEN_KING adjusts the strength of
    /// levied units in all land combat, not just when they attack in melee.
    pub(super) fn levied_unit_combat_strength(&self, u: &Unit) -> f64 {
        if u.levied_from.is_some() {
            self.civ_effect(u.owner, crate::name!("levied_unit_combat_strength"))
        } else {
            0.0
        }
    }

    pub fn unit_ranged_strength(&self, u: &Unit) -> f64 {
        let rs = self.rules.units[u.kind].ranged_strength;
        if rs <= 0.0 {
            return 0.0;
        }
        // Ranged Strength is what a unit attacks with.
        rs + self.government_combat_bonus(u, true)
            // Leaders.xml:1463-1465 adjusts unit combat, with no weapon-class
            // restriction. The same difficulty bonus already reaches melee.
            + self.handicap_combat_strength(u.owner)
            + self.mongolian_cavalry_strength(u)
            + self.levied_unit_combat_strength(u)
            + self.unit_formation_bonus(u)
            + self.congress_military_strength_bonus(u)
            + self.religious_combat_belief_bonus(u)
            + (10.0 - u.hp.clamp(0, 100) as f64 / 10.0).round()
                * self.policy_effect(u.owner, crate::name!("wounded_penalty_reduction_pct"))
                / 100.0
            + if self.has_ability(u.owner, "gifts_for_the_tlatoani") {
                self.empire_luxuries(u.owner) as f64
            } else {
                0.0
            }
    }

    pub fn unit_bombard_strength(&self, u: &Unit) -> f64 {
        let bs = self.rules.units[u.kind].bombard_strength;
        if bs <= 0.0 {
            return 0.0;
        }
        // Gathering Storm's CLASS_TARGETTING_ASSIST includes only these two
        // units (Expansion1_Units.xml:37-38), not every Bombard-stat attacker.
        bs + if matches!(u.kind.as_str(), "artillery" | "rocket_artillery") {
            self.adjacent_support_effect(u, "adjacent_siege_bombard")
        } else {
            0.0
        }
            // Bombarding a city is an attack.
            + self.government_combat_bonus(u, true)
            + self.handicap_combat_strength(u.owner)
            + self.levied_unit_combat_strength(u)
            + self.unit_formation_bonus(u)
            + self.congress_military_strength_bonus(u)
            + self.religious_combat_belief_bonus(u)
            + (10.0 - u.hp.clamp(0, 100) as f64 / 10.0).round()
                * self.policy_effect(u.owner, crate::name!("wounded_penalty_reduction_pct"))
                / 100.0
            + if self.has_ability(u.owner, "gifts_for_the_tlatoani") {
                self.empire_luxuries(u.owner) as f64
            } else {
                0.0
            }
    }

    pub fn unit_ranged_attack_strength(&self, u: &Unit) -> f64 {
        self.unit_ranged_strength(u)
            .max(self.unit_bombard_strength(u))
    }

    pub fn city_can_strike(&self, city: &City) -> bool {
        city.wall_hp > 0
            && (!city.struck
                || city.extra_strikes_used
                    < self.governor_effect(city.owner, city.id, crate::name!("city_extra_strike"))
                        as i32)
        // Ranged strikes require standing walls; Embrasure supplies one more.
    }

    /// Route an attack roll into a walled city: walls absorb it (melee does
    /// 15%, ranged 50%, siege 100% of the roll to walls), while the city
    /// itself takes 1 damage behind healthy walls (>=80%), half through
    /// damaged walls, and full damage once breached (<20%) or bare (Civ 6).
    pub(super) fn city_take_damage(
        &mut self,
        attacker: usize,
        cid: u32,
        dmg: i32,
        wall_mult: f64,
        bypass_walls: bool,
    ) {
        let (wall, max) = {
            let c = &self.cities[&cid];
            (c.wall_hp, self.city_max_wall_hp(c))
        };
        let c = self.cities.get_mut(&cid).unwrap();
        c.last_attacked = self.turn;
        let before_hp = c.hp;
        if wall > 0 && max > 0 {
            let frac = wall as f64 / max as f64;
            let through = if bypass_walls {
                dmg // siege tower: attackers pour past the walls (Civ 6)
            } else if frac >= 0.8 {
                1
            } else if frac >= 0.2 {
                dmg / 2
            } else {
                dmg
            };
            c.wall_hp = (wall - ((dmg as f64 * wall_mult).round() as i32).max(1)).max(0);
            c.hp -= through.max(1);
        } else {
            c.hp -= dmg;
        }
        let (after_hp, after_wall) = (c.hp, c.wall_hp);
        self.chronicle.siege.blows += 1;
        self.chronicle.siege.damage += i64::from(before_hp - after_hp);
        if wall > 0 && after_wall == 0 {
            self.chronicle.siege.walls_breached += 1;
        }
        if before_hp > 0 && after_hp <= 0 {
            self.chronicle.siege.cities_reduced += 1;
            let city_pos = self.cities[&cid].pos;
            let melee_on_the_doorstep = self.units.values().any(|unit| {
                unit.owner == attacker
                    && self.wdist(unit.pos, city_pos) <= 1
                    && self.rules.units[unit.kind].is_melee_capable()
            });
            if melee_on_the_doorstep {
                self.chronicle.siege.reduced_with_melee_adjacent += 1;
            }
        }
    }

    /// Throw a slug at a tile instead of landing it as cargo.
    ///
    /// A mass driver on the Moon needs no launcher on the ground and no range
    /// to speak of — a rock leaving lunar orbit reaches anywhere on the world
    /// this civilization can see. What bounds it is the number of drivers and
    /// the ore: one shot per driver per turn, one unit of the aimed ore out of
    /// the stockpile per shot. It leaves no fallout and it is not a device, so
    /// unlike a detonation it earns a war's ordinary grievances rather than
    /// the world's lasting horror.
    pub(super) fn do_mass_driver_strike(&mut self, pid: usize, target: Pos) -> Result<(), String> {
        let drivers = self.mass_drivers(pid);
        if drivers <= 0 {
            return Err("no mass driver on the Moon".into());
        }
        if self.players[pid].mass_driver_shots >= drivers {
            return Err("every mass driver has already fired this turn".into());
        }
        let ore = self.players[pid]
            .mass_driver_ore
            .ok_or_else(|| "the mass drivers are not aimed at an ore".to_string())?;
        if self.strategic_stockpile(pid, ore) < 1.0 {
            return Err("no slug in the stockpile to throw".into());
        }
        if !self.map.tiles.contains_key(&target) {
            return Err("no such tile".into());
        }
        if !self.players[pid].explored.contains(&target) {
            return Err("target tile is unrevealed".into());
        }
        // Same rule a detonation is held to: whatever is standing under it
        // decides whether the order is legal, and dropping a rock on somebody
        // you are at peace with is not.
        let mut aggrieved = BTreeSet::new();
        let owners = self
            .unit_ids_at(target)
            .iter()
            .map(|uid| self.units[uid].owner)
            .chain(self.city_at(target).map(|city| self.cities[&city].owner))
            .chain(
                self.defending_district_at(target)
                    .map(|city| self.cities[&city].owner),
            )
            .chain(self.tile_owner(target));
        for owner in owners {
            if owner == pid || self.players[owner].is_barbarian {
                continue;
            }
            if !self.is_at_war(pid, owner) {
                return Err("cannot strike a civilization you are at peace with".into());
            }
            aggrieved.insert(owner);
        }
        let struck_city = self
            .city_at(target)
            .filter(|city| self.cities[city].owner != pid);
        let exposed: Vec<u32> = self.units_at(target);
        for defender in exposed
            .iter()
            .filter_map(|uid| self.units.get(uid))
            .filter(|unit| unit.owner != pid)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.record_war_unit_participation(&defender, pid);
        }
        let spent = self.strategic_stockpile(pid, ore) - 1.0;
        self.players[pid].strategic_resources.insert(ore, spent);
        self.players[pid].mass_driver_shots += 1;
        bump(&mut self.players[pid], "mass_driver_strikes");
        // One tile, no blast radius: a slug is aimed, not detonated. It hits
        // as hard as a nuclear ground zero because it arrives with the whole
        // of a gravity well behind it, and it does it to exactly one hexagon.
        self.damage_tile_area(target, 100, Some(pid));
        if let Some(city) = struck_city {
            let city = self.cities.get_mut(&city).unwrap();
            city.wall_hp = 0;
            city.pop = (city.pop - 1).max(1);
        }
        let name = struck_city.map(|city| self.cities[&city].name.clone());
        for owner in aggrieved.iter().copied() {
            self.add_grievances(owner, pid, 50.0);
            self.record_war_moment(pid, owner, "mass_driver_strike", name.clone(), Some(target));
        }
        let destroyed = exposed
            .into_iter()
            .filter(|uid| !self.units.contains_key(uid))
            .count();
        let toll = match destroyed {
            0 => String::new(),
            1 => " · 1 unit lost".to_string(),
            count => format!(" · {count} units lost"),
        };
        let place = name
            .clone()
            .or_else(|| {
                aggrieved
                    .iter()
                    .next()
                    .map(|owner| format!("{} territory", self.civ_name(*owner)))
            })
            .unwrap_or_else(|| "open ground".to_string());
        self.note_important(
            pid,
            "War",
            format!("dropped a mass driver slug on {place}{toll}"),
            Some(target),
        );
        for owner in aggrieved {
            self.note_important(
                owner,
                "War",
                format!("{} dropped a slug from the Moon", self.civ_name(pid)),
                Some(target),
            );
        }
        // Throwing rocks at people from orbit is not free at home either,
        // though it is nothing like the price of a detonation.
        self.add_war_weariness(pid, 2.0);
        Ok(())
    }

    pub fn unit_attack_range(&self, uid: u32) -> i32 {
        let unit = &self.units[&uid];
        if let Some((base_range, is_siege_promo, promo_bonus)) =
            with_combat_tables(&self.rules, |ct| {
                ct.meta_of(unit.kind).map(|m| {
                    (
                        m.base_range,
                        (m.flags & CU_SIEGE_PROMO) != 0,
                        ct.promo_range_bonus(unit),
                    )
                })
            })
        {
            base_range
                + promo_bonus
                + if is_siege_promo {
                    self.adjacent_support_effect(unit, "adjacent_siege_range") as i32
                } else {
                    0
                }
        } else {
            let spec = &self.rules.units[unit.kind];
            self.unit_attack_range_for(unit, spec)
        }
    }

    #[inline]
    fn unit_attack_range_for(&self, unit: &Unit, spec: &crate::rules::UnitSpec) -> i32 {
        spec.range.max(1)
            + if unit.promotions.is_empty() {
                0
            } else {
                self.promotion_effect(unit, crate::name!("range")) as i32
            }
            // CLASS_FORWARD_OBSERVER belongs to ground siege. `siege` also
            // marks Bombers for city-targeting, but they receive no Balloon
            // or Drone range bonus (Base Units.xml:611-623).
            + if spec.promotion_class == "siege" {
                self.adjacent_support_effect(unit, "adjacent_siege_range") as i32
            } else {
                0
            }
    }

    pub(crate) fn air_operation_origin(&self, uid: u32) -> Pos {
        let unit = &self.units[&uid];
        unit.air_patrol_pos.unwrap_or(unit.pos)
    }

    /// Every tile this unit could attack on a fresh turn.
    ///
    /// This is the combat counterpart to [`Game::threat_reach`]. It follows
    /// the same terrain, border, cliff, movement-cost, and zone-of-control
    /// rules, then reserves the Movement an actual melee attack needs or the
    /// remaining point a ranged attack needs. Occupying units are deliberately
    /// read through: callers use this as an enemy threat envelope, where a
    /// blocker may move away before the threatened unit's next turn.
    ///
    /// The result is a potential envelope rather than a permission: it does
    /// not require a current target, visibility, or a declaration of war.
    /// Those facts belong to the controller deciding which visible enemies
    /// matter. The returned order is stable for explainers and tests.
    pub fn attack_reach(&self, uid: u32) -> Vec<Pos> {
        self.attack_reach_with_footprint(uid, false, false).0
    }

    /// The cached form of [`Self::attack_reach_from_flood`] for an AI envelope
    /// query. `key` is the caller's full board fingerprint; on a mismatch the
    /// old snapshot is discarded before this unit's reach can be read.
    ///
    /// The answer deliberately remains viewer-independent. Sharing an
    /// already-filtered hostile table would be wrong because different seats
    /// see and fight different units; sharing this raw flood is exact because
    /// `attack_reach_from_flood` receives only `self` and `uid`.
    pub(crate) fn cached_attack_reach_from_flood(
        &self,
        key: (u32, u64),
        uid: u32,
    ) -> Arc<AttackReachFromFlood> {
        let mut cache = self
            .attack_reach_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if cache.key != Some(key) {
            cache.key = Some(key);
            cache.reaches.clear();
        }
        if let Some(reach) = cache.reaches.get(&uid) {
            return Arc::clone(reach);
        }
        let (targets, flood) = self.attack_reach_with_footprint(uid, true, true);
        let reach = Arc::new(AttackReachFromFlood {
            targets: Arc::from(targets),
            flood,
        });
        #[cfg(test)]
        {
            cache.computations += 1;
        }
        cache.reaches.insert(uid, Arc::clone(&reach));
        reach
    }

    #[cfg(test)]
    pub(crate) fn attack_reach_cache_computations(&self) -> u64 {
        self.attack_reach_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .computations
    }

    /// `attack_reach`, and the tiles the unit walked to get there.
    #[cfg(test)]
    pub(crate) fn attack_reach_from_flood(&self, uid: u32) -> (Vec<Pos>, Vec<Pos>) {
        self.attack_reach_with_footprint(uid, false, true)
    }

    fn attack_reach_with_footprint(
        &self,
        uid: u32,
        for_cache: bool,
        need_flood: bool,
    ) -> (Vec<Pos>, Vec<Pos>) {
        let Some(unit) = self.units.get(&uid) else {
            return (vec![], vec![]);
        };
        let (meta_flags, attack_range, see_through_woods) =
            if let Some((flags, base_range, promo_range, stw)) =
                with_combat_tables(&self.rules, |ct| {
                    ct.meta_of(unit.kind).map(|m| {
                        let range_bonus = ct.promo_range_bonus(unit);
                        let stw = (m.flags & CU_RANGED) != 0
                            && (m.base_range + range_bonus >= 2 || (m.flags & CU_SIEGE_PROMO) != 0)
                            && ct.unit_has_see_through_woods(unit, m.see_through_woods);
                        (m.flags, m.base_range, range_bonus, stw)
                    })
                })
            {
                if (flags & CU_MILITARY) == 0 || (flags & (CU_MELEE | CU_RANGED)) == 0 {
                    return (vec![], vec![]);
                }
                let range = base_range
                    + promo_range
                    + if (flags & CU_SIEGE_PROMO) != 0 {
                        self.adjacent_support_effect(unit, "adjacent_siege_range") as i32
                    } else {
                        0
                    };
                (flags, range, (flags & CU_RANGED) != 0 && range >= 2 && stw)
            } else {
                let spec = &self.rules.units[unit.kind];
                if spec.class != "military"
                    || (!spec.is_melee_capable() && !spec.has_ranged_attack())
                {
                    return (vec![], vec![]);
                }
                let mut flags = CU_MILITARY;
                if spec.is_melee_capable() {
                    flags |= CU_MELEE;
                }
                if spec.has_ranged_attack() {
                    flags |= CU_RANGED;
                }
                if spec.domain.as_deref() == Some("air") {
                    flags |= CU_AIR;
                } else if spec.domain.as_deref() == Some("sea") {
                    flags |= CU_SEA;
                }
                if spec.siege {
                    flags |= CU_SIEGE;
                }
                if unit.kind == "giant_death_robot" {
                    flags |= CU_GDR;
                }
                let range = self.unit_attack_range_for(unit, spec);
                let stw = (flags & CU_RANGED) != 0
                    && range >= 2
                    && self.unit_effect(unit, "see_through_woods") > 0.0;
                (flags, range, stw)
            };

        if (meta_flags & CU_AIR) != 0 {
            let origin = unit.air_patrol_pos.unwrap_or(unit.pos);
            let mut targets = Vec::new();
            self.map.for_each_disk(origin, attack_range, |target| {
                if target != origin {
                    targets.push(target);
                }
            });
            targets.sort_unstable();
            targets.dedup();
            return (targets, vec![]);
        }

        let _memo = self.movement_query_memo();
        let start = unit.pos;
        let max_moves = self.unit_max_moves_for(unit);
        let has_ranged = (meta_flags & CU_RANGED) != 0;
        let is_melee = (meta_flags & CU_MELEE) != 0;
        let siege_after_move =
            (meta_flags & CU_SIEGE) == 0 || self.siege_may_attack_after_moving(unit);
        // `targets` is sorted below and the sensitivity cache turns `flood`
        // into a set, so neither consumer observes the ordered-map contract of
        // `flow_past`. Borrow one TLS scratch struct for flood, target bitset,
        // and ranged height cache across the whole invocation.
        ATTACK_REACH_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let scratch = &mut *scratch;
            scratch.flood.clear();
            let positions_buf = std::mem::take(&mut scratch.flood);
            let mut shared_terms: Option<StepTerms> = None;
            let positions =
                if !for_cache && !need_flood && !is_melee && has_ranged && !siege_after_move {
                    // A siege unit that cannot attack after moving can only fire from
                    // `start`; skip the full movement flood when the caller does not
                    // ask for the footprint.
                    let mut buf = positions_buf;
                    if max_moves > 0.0 && !self.formation_movement_locked_by_zoc(uid) {
                        buf.push((
                            self.map.tiles.index_of(start).unwrap_or(usize::MAX),
                            start,
                            max_moves,
                        ));
                    }
                    buf
                } else if for_cache || !need_flood {
                    // `AttackFootprintIndexed` sets `NEEDS_MOVEMENT_LEFT = true`,
                    // pruning terrain-exhausted `remaining == 0.0` tiles inside the
                    // Dijkstra core that the attack loop below immediately skips.
                    let terms = self.step_terms(unit);
                    let mut footprint = AttackFootprintIndexed(positions_buf);
                    self.flow_past_with_max_moves_and_terms_into(
                        uid,
                        start,
                        max_moves,
                        max_moves,
                        &terms,
                        true,
                        &mut footprint,
                    );
                    if is_melee {
                        shared_terms = Some(terms);
                    }
                    footprint.0
                } else {
                    let terms = self.step_terms(unit);
                    let mut flood = IndexedFlood(positions_buf);
                    self.flow_past_with_max_moves_and_terms_into(
                        uid, start, max_moves, max_moves, &terms, true, &mut flood,
                    );
                    if is_melee {
                        shared_terms = Some(terms);
                    }
                    flood.0
                };
            let flood: Vec<Pos> = if need_flood {
                positions.iter().map(|(_, position, _)| *position).collect()
            } else {
                Vec::new()
            };
            if positions.is_empty() {
                scratch.flood = positions;
                return (Vec::new(), flood);
            }
            // Adjacent firing positions offer many of the same targets. Mark a
            // tile only after a legal hit so a blocked line or costly step from
            // one position never rules it out from another. TileGrid indices
            // already have the ascending Pos order the envelope promises.
            let embarked_test = has_ranged.then(|| self.embarkation_test(unit));
            let tables = movement::movement_tables(&self.rules);
            let min_non_road = tables.min_non_road_step_cost;
            let min_road = tables.min_road_step_cost;
            let city_slots = self.city_by_pos.slots().as_slice();
            // Each melee edge is priced for the same unit on the same board.
            // Share its movement terms and attack domain across the whole flood,
            // deferring `step_on_tile` until a non-fresh frontier edge needs it.
            let melee = is_melee.then(|| {
                let land_only = (meta_flags & (CU_SEA | CU_GDR)) == 0;
                let traversal = if land_only {
                    None
                } else {
                    self.unit_traversal(unit.id)
                };
                let terms = shared_terms.unwrap_or_else(|| self.step_terms(unit));
                (land_only, traversal, terms)
            });
            let mut melee_step = None;
            let tiles = self.map.tiles.values().as_slice();
            let word_count = tiles.len().div_ceil(64);
            let words = &mut scratch.words;
            if words.len() < word_count {
                words.resize(word_count, 0);
            }
            let mut min_word = word_count;
            let mut max_word = 0usize;
            #[inline]
            fn mark_word(
                words: &mut [u64],
                min_word: &mut usize,
                max_word: &mut usize,
                idx: usize,
            ) {
                let w = idx >> 6;
                words[w] |= 1u64 << (idx & 63);
                *min_word = (*min_word).min(w);
                *max_word = (*max_word).max(w);
            }
            let flat_ring2_map = self.map.topology.wraps_east_west()
                && self.map.sphere().is_none()
                && !self.map.turns_over()
                && self.map.width > 4;
            let width = self.map.width;
            let height = self.map.height;
            let grid = &self.map.tiles;
            let adj = self.map.cached_neighbor_indices();
            let slots = grid.slot_slice();
            let dense_ring2 = flat_ring2_map
                && grid.is_complete_dense()
                && height > 0
                && slots.len() == (width * height) as usize;
            let direct_range3 = flat_ring2_map && width > attack_range.saturating_mul(2);
            let ring_idx_at = |q: i32, r: i32| -> Option<usize> {
                if dense_ring2 {
                    if r < 0 || r >= height {
                        return None;
                    }
                    let mut col = q + (r >> 1);
                    if col < 0 {
                        col += width;
                    } else if col >= width {
                        col -= width;
                    }
                    debug_assert!((0..width).contains(&col));
                    Some(slots[(r * width + col) as usize] as usize)
                } else {
                    grid.index_of(hex::canon((q, r), width))
                }
            };
            // Any non-start tile reached by `flow_past_into` with
            // `remaining > 0.0` was entered from a flooded predecessor with
            // strictly more remaining movement than `price_step_for_flood` and
            // a legal cliff/domain crossing. Pre-marking these interior tiles
            // lets the melee neighbor loop skip redundant `price_step_for_flood`
            // calls on interior edges and price only the outer frontier ring.
            if let Some((land_only, _, _)) = &melee {
                if *land_only {
                    for &(raw_idx, pos, remaining) in &positions {
                        if remaining > 0.0
                            && pos != start
                            && raw_idx != usize::MAX
                            && !tables.is_water(&tiles[raw_idx])
                        {
                            mark_word(words, &mut min_word, &mut max_word, raw_idx);
                        }
                    }
                } else {
                    for &(raw_idx, pos, remaining) in &positions {
                        if remaining > 0.0 && pos != start && raw_idx != usize::MAX {
                            mark_word(words, &mut min_word, &mut max_word, raw_idx);
                        }
                    }
                }
            }
            let host_unembarked = unit.host_embarked.is_none();
            let use_height_cache = has_ranged && attack_range >= 2 && positions.len() > 1;
            let mut height_gen = 0u32;
            let height_cache = &mut scratch.height_cache;
            for &(raw_idx, from, remaining) in &positions {
                if remaining <= 0.0 {
                    continue;
                }
                let from_idx = if raw_idx != usize::MAX {
                    Some(raw_idx)
                } else {
                    grid.index_of(from)
                };

                if let Some(is_embarked) = &embarked_test {
                    let from_tile = from_idx.map(|i| &tiles[i]);
                    if (from == start || siege_after_move) && !is_embarked(from, from_tile) {
                        if attack_range == 1 {
                            if let Some(i) = from_idx {
                                let fallback_nbrs;
                                let nbr_slice = match adj {
                                    Some(a) => a[i].as_slice(),
                                    None => {
                                        fallback_nbrs = self.map.neighbor_indices(i);
                                        fallback_nbrs.as_slice()
                                    }
                                };
                                for &nb in nbr_slice {
                                    mark_word(words, &mut min_word, &mut max_word, nb as usize);
                                }
                            }
                        } else if attack_range >= 2 {
                            if let Some(from_i) = from_idx.filter(|_| flat_ring2_map) {
                                // Fast branchless interior path when `from` is
                                // at least 2 rows/cols inside the dense grid.
                                let from_col = from.0 + (from.1 >> 1);
                                let interior_ring2 = dense_ring2
                                    && from.1 >= 2
                                    && from.1 + 2 < height
                                    && from_col >= 2
                                    && from_col + 2 < width;
                                // Ring 1: adjacent ranged fire is unconditionally in LOS.
                                let mut ring1_idx = [usize::MAX; 6];
                                let mut ring2_unmarked = [(usize::MAX, 0u8, 0u8); 12];
                                let mut ring2_len = 0usize;
                                if interior_ring2 {
                                    // Unrolled 5-row offsets around `from` in the
                                    // dense flat interior (no wrap/bounds checks).
                                    let r0 = from.1;
                                    let row_m2 = ((r0 - 2) * width) as usize;
                                    let row_m1 = ((r0 - 1) * width) as usize;
                                    let row_0 = (r0 * width) as usize;
                                    let row_p1 = ((r0 + 1) * width) as usize;
                                    let row_p2 = ((r0 + 2) * width) as usize;
                                    let c_m2 = from.0 + ((r0 - 2) >> 1);
                                    let c_m1 = from.0 + ((r0 - 1) >> 1);
                                    let c_0 = from_col;
                                    let c_p1 = from.0 + ((r0 + 1) >> 1);
                                    let c_p2 = from.0 + ((r0 + 2) >> 1);
                                    ring1_idx = [
                                        slots[row_0 + (c_0 + 1) as usize] as usize,
                                        slots[row_m1 + (c_m1 + 1) as usize] as usize,
                                        slots[row_m1 + c_m1 as usize] as usize,
                                        slots[row_0 + (c_0 - 1) as usize] as usize,
                                        slots[row_p1 + (c_p1 - 1) as usize] as usize,
                                        slots[row_p1 + c_p1 as usize] as usize,
                                    ];
                                    for &idx in &ring1_idx {
                                        mark_word(words, &mut min_word, &mut max_word, idx);
                                    }
                                    let ring2_coords: [(usize, u8, u8); 12] = [
                                        (slots[row_0 + (c_0 + 2) as usize] as usize, 0, 0),
                                        (slots[row_m1 + (c_m1 + 2) as usize] as usize, 0, 1),
                                        (slots[row_m2 + (c_m2 + 2) as usize] as usize, 1, 1),
                                        (slots[row_m2 + (c_m2 + 1) as usize] as usize, 1, 2),
                                        (slots[row_m2 + c_m2 as usize] as usize, 2, 2),
                                        (slots[row_m1 + (c_m1 - 1) as usize] as usize, 2, 3),
                                        (slots[row_0 + (c_0 - 2) as usize] as usize, 3, 3),
                                        (slots[row_p1 + (c_p1 - 2) as usize] as usize, 3, 4),
                                        (slots[row_p2 + (c_p2 - 2) as usize] as usize, 4, 4),
                                        (slots[row_p2 + (c_p2 - 1) as usize] as usize, 4, 5),
                                        (slots[row_p2 + c_p2 as usize] as usize, 5, 5),
                                        (slots[row_p1 + (c_p1 + 1) as usize] as usize, 5, 0),
                                    ];
                                    for (idx, k1, k2) in ring2_coords {
                                        if (words[idx >> 6] & (1u64 << (idx & 63))) == 0 {
                                            ring2_unmarked[ring2_len] = (idx, k1, k2);
                                            ring2_len += 1;
                                        }
                                    }
                                } else {
                                    for (k, &(dq, dr)) in
                                        super::visibility::RING1_DIRS.iter().enumerate()
                                    {
                                        if let Some(idx) = ring_idx_at(from.0 + dq, from.1 + dr) {
                                            ring1_idx[k] = idx;
                                            mark_word(words, &mut min_word, &mut max_word, idx);
                                        }
                                    }
                                    // Ring 2: collect only unmarked tiles first so we skip
                                    // attacker/blocker elevation reads when all 12 are already
                                    // covered by an earlier firing position in the flood.
                                    for k in 0..6 {
                                        let (dq1, dr1) = super::visibility::RING1_DIRS[k];
                                        if let Some(idx) =
                                            ring_idx_at(from.0 + dq1 * 2, from.1 + dr1 * 2)
                                        {
                                            if (words[idx >> 6] & (1u64 << (idx & 63))) == 0 {
                                                ring2_unmarked[ring2_len] = (idx, k as u8, k as u8);
                                                ring2_len += 1;
                                            }
                                        }
                                        let next = if k == 5 { 0 } else { k + 1 };
                                        let (dq2, dr2) = super::visibility::RING1_DIRS[next];
                                        if let Some(idx) =
                                            ring_idx_at(from.0 + dq1 + dq2, from.1 + dr1 + dr2)
                                        {
                                            if (words[idx >> 6] & (1u64 << (idx & 63))) == 0 {
                                                ring2_unmarked[ring2_len] =
                                                    (idx, k as u8, next as u8);
                                                ring2_len += 1;
                                            }
                                        }
                                    }
                                }
                                if ring2_len > 0 {
                                    let from_tile_ref = &tiles[from_i];
                                    let attacker_height = if from_tile_ref.district.is_none() {
                                        Self::terrain_sight_level(from_tile_ref)
                                    } else {
                                        self.see_from_level_at(from_i, from_tile_ref)
                                    };
                                    if use_height_cache {
                                        if height_gen == 0 {
                                            height_gen = height_cache.begin(tiles.len());
                                        }
                                        let mut ring1_blocker = [i32::MIN; 6];
                                        let mut blocker_for = |k: usize| -> i32 {
                                            let cached = ring1_blocker[k];
                                            if cached != i32::MIN {
                                                return cached;
                                            }
                                            let idx = ring1_idx[k];
                                            let h = if idx == usize::MAX {
                                                0
                                            } else if height_cache.blocker_gen[idx] == height_gen {
                                                i32::from(height_cache.blocker_val[idx])
                                            } else {
                                                let computed = self.blocker_height_at(
                                                    idx,
                                                    &tiles[idx],
                                                    see_through_woods,
                                                );
                                                height_cache.blocker_gen[idx] = height_gen;
                                                height_cache.blocker_val[idx] = computed as i8;
                                                computed
                                            };
                                            ring1_blocker[k] = h;
                                            h
                                        };
                                        for &(idx, k1, k2) in &ring2_unmarked[..ring2_len] {
                                            let b = if k1 == k2 {
                                                blocker_for(k1 as usize)
                                            } else {
                                                blocker_for(k1 as usize)
                                                    .min(blocker_for(k2 as usize))
                                            };
                                            let hit = if b <= attacker_height {
                                                true
                                            } else {
                                                let th = if height_cache.target_gen[idx]
                                                    == height_gen
                                                {
                                                    i32::from(height_cache.target_val[idx])
                                                } else {
                                                    let computed =
                                                        self.strike_target_height_at(&tiles[idx]);
                                                    height_cache.target_gen[idx] = height_gen;
                                                    height_cache.target_val[idx] = computed as i8;
                                                    computed
                                                };
                                                b < th
                                            };
                                            if hit {
                                                mark_word(words, &mut min_word, &mut max_word, idx);
                                            }
                                        }
                                    } else {
                                        let mut ring1_blocker = [i32::MIN; 6];
                                        let mut blocker_for = |k: usize| -> i32 {
                                            let cached = ring1_blocker[k];
                                            if cached != i32::MIN {
                                                return cached;
                                            }
                                            let idx = ring1_idx[k];
                                            let h = if idx == usize::MAX {
                                                0
                                            } else {
                                                self.blocker_height_at(
                                                    idx,
                                                    &tiles[idx],
                                                    see_through_woods,
                                                )
                                            };
                                            ring1_blocker[k] = h;
                                            h
                                        };
                                        for &(idx, k1, k2) in &ring2_unmarked[..ring2_len] {
                                            let b = if k1 == k2 {
                                                blocker_for(k1 as usize)
                                            } else {
                                                blocker_for(k1 as usize)
                                                    .min(blocker_for(k2 as usize))
                                            };
                                            if b <= attacker_height
                                                || b < self.strike_target_height_at(&tiles[idx])
                                            {
                                                mark_word(words, &mut min_word, &mut max_word, idx);
                                            }
                                        }
                                    }
                                }
                                // Range 3+ lobs shots unconditionally without LOS checks.
                                if attack_range >= 3 {
                                    if direct_range3 && dense_ring2 {
                                        let dr_min = (-attack_range).max(-from.1);
                                        let dr_max = attack_range.min(height - 1 - from.1);
                                        for dr in dr_min..=dr_max {
                                            let r = from.1 + dr;
                                            let row_base = (r * width) as usize;
                                            let col_base = from.0 + (r >> 1);
                                            let abs_dr = dr.abs();
                                            let dq_min = (-attack_range).max(-attack_range - dr);
                                            let dq_max = attack_range.min(attack_range - dr);
                                            for dq in dq_min..=dq_max {
                                                if abs_dr.max(dq.abs()).max((dq + dr).abs()) < 3 {
                                                    continue;
                                                }
                                                let mut col = col_base + dq;
                                                if col < 0 {
                                                    col += width;
                                                } else if col >= width {
                                                    col -= width;
                                                }
                                                let index = slots[row_base + col as usize] as usize;
                                                mark_word(
                                                    words,
                                                    &mut min_word,
                                                    &mut max_word,
                                                    index,
                                                );
                                            }
                                        }
                                    } else if direct_range3 {
                                        for dq in -attack_range..=attack_range {
                                            let dr_min = (-attack_range).max(-attack_range - dq);
                                            let dr_max = attack_range.min(attack_range - dq);
                                            let abs_dq = dq.abs();
                                            for dr in dr_min..=dr_max {
                                                if abs_dq.max(dr.abs()).max((dq + dr).abs()) < 3 {
                                                    continue;
                                                }
                                                if let Some(index) =
                                                    ring_idx_at(from.0 + dq, from.1 + dr)
                                                {
                                                    mark_word(
                                                        words,
                                                        &mut min_word,
                                                        &mut max_word,
                                                        index,
                                                    );
                                                }
                                            }
                                        }
                                    } else {
                                        self.map.for_each_disk(from, attack_range, |target| {
                                            if target == from {
                                                return;
                                            }
                                            if let Some(index) = grid.index_of(target) {
                                                if (words[index >> 6] & (1u64 << (index & 63))) == 0
                                                    && self.wdist_capped(from, target, 2) >= 3
                                                {
                                                    mark_word(
                                                        words,
                                                        &mut min_word,
                                                        &mut max_word,
                                                        index,
                                                    );
                                                }
                                            }
                                        });
                                    }
                                }
                            } else {
                                self.map.for_each_disk(from, attack_range, |target| {
                                    if target == from {
                                        return;
                                    }
                                    if let Some(index) = grid.index_of(target) {
                                        let w = index >> 6;
                                        if (words[w] & (1u64 << (index & 63))) == 0 {
                                            let has_los = if see_through_woods {
                                                self.unit_has_line_of_sight_from(uid, from, target)
                                            } else {
                                                self.has_line_of_sight(from, target, true)
                                            };
                                            if has_los {
                                                mark_word(
                                                    words,
                                                    &mut min_word,
                                                    &mut max_word,
                                                    index,
                                                );
                                            }
                                        }
                                    }
                                });
                            }
                        }
                    }
                }

                if let Some((land_only, traversal, terms)) = &melee {
                    let i = from_idx.expect("flood origin on map");
                    let fresh = from == start && remaining >= max_moves;
                    if !fresh && min_road > 0.0 && remaining < min_road {
                        continue;
                    }
                    // Filter to unmarked neighbor indices using only the
                    // L1-resident adjacency table and target bitset before
                    // loading the 160-byte `origin` tile or computing
                    // `step(origin)` — interior flood tiles typically have all
                    // 6 neighbors already marked.
                    let fallback_nbrs;
                    let nbr_slice = match adj {
                        Some(a) => a[i].as_slice(),
                        None => {
                            fallback_nbrs = self.map.neighbor_indices(i);
                            fallback_nbrs.as_slice()
                        }
                    };
                    let mut unmarked = [0usize; 6];
                    let mut unmarked_len = 0usize;
                    for &index in nbr_slice {
                        let index = index as usize;
                        if (words[index >> 6] & (1u64 << (index & 63))) == 0 {
                            unmarked[unmarked_len] = index;
                            unmarked_len += 1;
                        }
                    }
                    if unmarked_len == 0 {
                        continue;
                    }
                    let origin = &tiles[i];
                    let origin_has_cliff = origin.cliff_edges != [false; 6];
                    if fresh {
                        for &index in &unmarked[..unmarked_len] {
                            let tile = &tiles[index];
                            if *land_only {
                                if tables.is_water(tile) {
                                    continue;
                                }
                            } else if !traversal.is_some_and(|class| {
                                tables.can_traverse_indexed(class, index, tile, city_slots)
                            }) {
                                continue;
                            }
                            if origin_has_cliff
                                && tile.cliff_edges != [false; 6]
                                && !self.unit_can_cross_cliff_between(uid, origin, tile)
                            {
                                continue;
                            }
                            mark_word(words, &mut min_word, &mut max_word, index);
                        }
                        continue;
                    }
                    let cur_road = origin.road;
                    let min_out = if cur_road > 0 { min_road } else { min_non_road };
                    if min_out > 0.0 && remaining < min_out {
                        continue;
                    }
                    let need_road_on_dest =
                        cur_road > 0 && min_non_road > 0.0 && remaining < min_non_road;
                    let source_is_water = tables.is_water(origin);
                    let fast_flat_land = *land_only
                        && host_unembarked
                        && !source_is_water
                        && origin.river_edges == [false; 6]
                        && remaining >= 1.0;
                    let mut source_opt = None;
                    let mut cur_river_check = false;
                    let mut cur_is_ggb = false;
                    let mut cur_embark_fac: Option<bool> = None;
                    for &index in &unmarked[..unmarked_len] {
                        let tile = &tiles[index];
                        if need_road_on_dest && tile.road == 0 {
                            continue;
                        }
                        if *land_only {
                            if tables.is_water(tile) {
                                continue;
                            }
                        } else if !traversal.is_some_and(|class| {
                            tables.can_traverse_indexed(class, index, tile, city_slots)
                        }) {
                            continue;
                        }
                        if origin_has_cliff
                            && tile.cliff_edges != [false; 6]
                            && !self.unit_can_cross_cliff_between(uid, origin, tile)
                        {
                            continue;
                        }
                        if fast_flat_land
                            && (terms.ignores_terrain_movement_cost
                                || remaining >= tables.move_cost(&self.rules, tile))
                        {
                            mark_word(words, &mut min_word, &mut max_word, index);
                            continue;
                        }
                        let step = melee_step.get_or_insert_with(|| self.step_on_tile(unit));
                        let source = *source_opt.get_or_insert_with(|| {
                            cur_river_check = origin.river_edges != [false; 6]
                                && !source_is_water
                                && terms.amphibious <= 0.0
                                && !terms.ignores_river_movement_cost;
                            cur_is_ggb = origin.wonder == Some(tables.golden_gate_bridge);
                            step(origin)
                        });
                        if remaining
                            >= self.price_step_for_flood(
                                terms,
                                tables,
                                source,
                                i,
                                cur_road,
                                cur_river_check,
                                cur_is_ggb,
                                &mut cur_embark_fac,
                                step(tile),
                                index,
                                city_slots,
                            )
                        {
                            mark_word(words, &mut min_word, &mut max_word, index);
                        }
                    }
                }
            }
            scratch.flood = positions;
            if min_word > max_word {
                return (Vec::new(), flood);
            }
            let total_bits: usize = words[min_word..=max_word]
                .iter()
                .map(|w| w.count_ones() as usize)
                .sum();
            let mut out = Vec::with_capacity(total_bits);
            for (word_idx, word) in words
                .iter_mut()
                .enumerate()
                .take(max_word + 1)
                .skip(min_word)
            {
                let mut bits = *word;
                if bits == 0 {
                    continue;
                }
                *word = 0;
                let base = word_idx << 6;
                while bits != 0 {
                    let tz = bits.trailing_zeros() as usize;
                    out.push(tiles[base + tz].pos);
                    bits &= bits - 1;
                }
            }
            (out, flood)
        })
    }

    /// The movement flood in traversal-discovery order. This is private to the
    /// attack-envelope path, whose two consumers either sort later or use set
    /// membership and therefore do not observe `flow_past`'s ordered-map
    /// contract.
    #[cfg(test)]
    pub(super) fn flow_past_unordered(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        through_units: bool,
    ) -> Vec<(Pos, f64)> {
        let mut positions = Vec::new();
        self.flow_past_into(uid, start, moves, through_units, &mut positions);
        positions
    }

    /// Combat is a stock Emergency contribution even when the attacker never
    /// finishes a turn inside the target's territory. One point records the
    /// attack and a second records a kill; rewards only require a positive
    /// contribution, while the score remains useful for observation/replays.
    pub(super) fn record_emergency_combat(&mut self, member: usize, target: usize, killed: bool) {
        for emergency in &mut self.active_emergencies {
            if emergency.ends > self.turn
                && emergency.target == target
                && emergency.members.contains(&member)
            {
                *emergency.contributions.entry(member).or_insert(0) += 1 + i64::from(killed);
            }
        }
    }

    /// Percentage added to this seat's experience awards.
    pub fn handicap_xp_pct(&self, pid: usize) -> f64 {
        if self.seat_cheat_level(pid).is_some() {
            return self
                .ai_handicap_spec(pid)
                .map_or(0.0, |spec| spec.ai_xp_pct);
        }
        if !self.takes_handicap(pid) {
            return 0.0;
        }
        let spec = self.difficulty_spec();
        if self.is_human_seat(pid) {
            spec.human_xp_pct
        } else {
            spec.ai_xp_pct
        }
    }

    pub fn rock_band_choose_any_promotion(&self, pid: usize) -> bool {
        self.policy_effect(pid, crate::name!("rock_band_any_promotion")) > 0.0
    }

    /// Apply unit-specific experience modifiers, then round to the nearest
    /// integer (with .5 rounding upward) as Civ VI does.
    pub(super) fn modified_xp(&self, uid: u32, amt: f64) -> i64 {
        let (owner, kind, trained_bonus) = match self.units.get(&uid) {
            Some(u) => (u.owner, u.kind, u.xp_bonus_pct),
            None => return 0,
        };
        let spec = &self.rules.units[kind];
        let mut multiplier = 1.0 + self.handicap_xp_pct(owner) / 100.0;
        if self.players[owner].government.as_deref() == Some("oligarchy") {
            multiplier += 0.2;
        }
        if spec.promotion_class == "recon" {
            multiplier += self.policy_effect(owner, crate::name!("recon_xp_pct")) / 100.0;
        }
        multiplier += self.policy_effect(owner, crate::name!("unit_xp_pct")) / 100.0;
        // To Arms! pays its Golden Age half in two parts: POLICY_TO_ARMS_GA_XP
        // is +50% experience beside POLICY_TO_ARMS_GA_PRODUCTION's +25%
        // Production. Only the Production half was modelled, and at 15%.
        if self.dedication_active(owner, "to_arms") {
            multiplier += 0.5;
        }
        multiplier += trained_bonus / 100.0;
        if spec.promotion_class == "ranged" && self.has_ability(owner, "ta_seti") {
            multiplier += 0.5;
        }
        multiplier += self.civ_effect(owner, crate::name!("unit_xp_pct")) / 100.0;
        (amt * multiplier).round() as i64
    }

    pub(super) fn promotion_threshold(level: i32) -> i64 {
        (15 * level as i64 * (level as i64 + 1)) / 2
    }

    pub fn promotion_pending(&self, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            let spec = &self.rules.units[unit.kind];
            let class = &spec.promotion_class;
            if matches!(class.as_str(), "rock_band" | "religious_apostle") {
                if let Some(menu) = self.host_band_promotions.get(&uid) {
                    if menu.held == unit.promotions {
                        return menu
                            .offered
                            .iter()
                            .any(|name| !unit.promotions.contains(name));
                    }
                }
            }
            let level_cap = if class == "rock_band" { 4 } else { 8 };
            spec.earns_xp
                && !class.is_empty()
                && (unit.promotions.is_empty() || unit.level < level_cap)
                && unit.xp >= Self::promotion_threshold(unit.level)
        })
    }

    fn promotion_offer_key(uid: u32, level: i32, name: &str) -> u64 {
        // Stable FNV-1a ranking gives every promotion event a deterministic
        // three-card offer without consuming the simulation RNG merely by
        // opening the action list.
        let mut hash = 0xcbf29ce484222325_u64 ^ uid as u64 ^ ((level as u64) << 32);
        for byte in name.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }

    #[inline]
    pub(crate) fn promotion_effect(
        &self,
        unit: &Unit,
        effect: impl crate::effect_map::EffectKey,
    ) -> f64 {
        if unit.promotions.is_empty() {
            return -0.0;
        }
        let mut total = -0.0;
        for &name in &unit.promotions {
            if let Some(spec) = self.rules.promotions.get_interned(name) {
                if let Some(value) = effect.in_effects(&spec.effects) {
                    total += value;
                }
            }
        }
        total
    }

    /// Numeric abilities inherent to the unit type plus earned promotions.
    #[inline]
    pub(super) fn unit_effect(&self, unit: &Unit, effect: &str) -> f64 {
        let effects = &self.rules.units[unit.kind].effects;
        let base = if effects.is_empty() {
            0.0
        } else {
            effects.get(effect).copied().unwrap_or(0.0)
        };
        if unit.promotions.is_empty() {
            base
        } else {
            base + self.promotion_effect(unit, effect)
        }
    }

    pub fn available_promotions(&self, uid: u32) -> Vec<Name> {
        let Some(unit) = self.units.get(&uid) else {
            return vec![];
        };
        if unit.moves_left <= 0.0 || !self.promotion_pending(uid) {
            return vec![];
        }
        let class = self.rules.units[unit.kind].promotion_class.as_str();
        let mut available: Vec<Name> = self
            .rules
            .promotions
            .iter()
            .filter(|(name, spec)| {
                spec.class == class
                    && !unit.promotions.iter().any(|held| *held == **name)
                    && (spec.requires.is_empty()
                        || spec
                            .requires
                            .iter()
                            .any(|req| unit.promotions.iter().any(|held| *held == *req)))
            })
            .map(|(name, _)| *name)
            .collect();
        // Native bands and Apostles draw their own three choices. A current offer
        // is stronger evidence than simulated randomness or earlier rejected choices.
        if matches!(class, "rock_band" | "religious_apostle") {
            if let Some(menu) = self.host_band_promotions.get(&uid) {
                if menu.held == unit.promotions {
                    available.retain(|name| menu.offered.contains(name));
                    return available;
                }
            }
        }
        // ★★★★★ DROP PROMOTIONS THE HOST HAS ALREADY REFUSED FOR THIS UNIT.
        //
        // Filtered here rather than at the three appliers because every chooser and
        // `do_promote` itself reach the offer through this one function, so one gate
        // covers them all. Native games leave `blocked_promotions` empty and take the
        // fast path below.
        if let Some(blocked) = self.blocked_promotions.get(&uid) {
            // ⚠ TWO DISTINCT REFUSALS MEAN THE UNIT CANNOT PROMOTE AT ALL, not that
            // it should try the next name on the list.
            //
            // Blocking the pair alone is right for a unit the host refused ONE
            // promotion for, and wrong for a Civilization VI Apostle, which takes a
            // single promotion when it is created and can never take another.
            // CIVVIS keeps `promotion_pending` true for it forever, so a pair block
            // just walks the offer down the list: in the gate replay TRANSLATOR fell
            // 67 -> 1 and CHAPLAIN 59 -> 31 while PROSELYTIZER rose 0 -> 83.
            //
            // The threshold is read off the corpus rather than assumed. Of 12 units
            // the host ever refused, the 5 that were asked two or more DISTINCT
            // promotions are all Apostles walking the list; the 7 asked exactly one
            // are 4 Apostles that never got a second name and 3 Pike and Shot
            // refused `PROMOTION_ECHELON`, which the pair block fixes outright.
            if blocked.len() >= 2 {
                return vec![];
            }
            available.retain(|name| !blocked.contains(name));
        }
        let limited_offer = (class == "rock_band"
            && !self.rock_band_choose_any_promotion(unit.owner))
            || (class == "religious_apostle"
                && !self.grants_city_state_unique_bonus(unit.owner, "Yerevan"));
        if limited_offer {
            available.sort_by_key_shared(|name| {
                (Self::promotion_offer_key(unit.id, unit.level, name), *name)
            });
            available.truncate(3);
        }
        available
    }

    /// Whether this civilization has reached the civic for a particular
    /// formation tier. Spain and Shaka replace the ordinary civic gates for
    /// naval and land formations respectively.
    pub(super) fn formation_unlocked(&self, pid: usize, unit: &str, formation: u8) -> bool {
        let Some(spec) = self.rules.units.get(unit) else {
            return false;
        };
        let standard = match formation {
            1 => self.tree_effect(pid, crate::name!("corps_fleets")) > 0.0,
            2 => self.tree_effect(pid, crate::name!("armies_armadas")) > 0.0,
            _ => false,
        };
        if standard {
            return true;
        }
        if spec.domain.as_deref() == Some("sea")
            && self.civ_effect(pid, crate::name!("naval_formation_civic_mercantilism")) > 0.0
        {
            return self.players[pid]
                .civics
                .contains(&crate::name!("mercantilism"));
        }
        if !matches!(spec.domain.as_deref(), Some("sea" | "air")) {
            return match formation {
                1 if self.civ_effect(pid, crate::name!("land_corps_civic_mercenaries")) > 0.0 => {
                    self.players[pid]
                        .civics
                        .contains(&crate::name!("mercenaries"))
                }
                2 if self.civ_effect(pid, crate::name!("land_army_civic_nationalism")) > 0.0 => {
                    self.players[pid]
                        .civics
                        .contains(&crate::name!("nationalism"))
                }
                _ => false,
            };
        }
        false
    }

    pub(super) fn unit_formation_bonus(&self, unit: &Unit) -> f64 {
        let base = match unit.formation {
            1 => 10.0,
            2.. => 17.0,
            _ => 0.0,
        };
        if base > 0.0
            && !matches!(
                self.rules.units[unit.kind].domain.as_deref(),
                Some("sea" | "air")
            )
        {
            base + self.civ_effect(unit.owner, crate::name!("formation_combat_strength"))
        } else {
            base
        }
    }

    pub(super) fn award_xp(&mut self, uid: u32, amt: f64) {
        if self
            .units
            .get(&uid)
            .is_none_or(|unit| !self.rules.units[unit.kind].earns_xp)
        {
            return;
        }
        if self.promotion_pending(uid) {
            return; // XP gain pauses until the pending promotion is selected.
        }
        let gained = self.modified_xp(uid, amt);
        if let Some(unit) = self.units.get_mut(&uid) {
            unit.xp += gained;
        }
    }

    /// Discipline: +5 combat strength when fighting barbarians.
    pub(super) fn vs_bonus(&self, owner: usize, opponent: usize) -> f64 {
        if self.players[opponent].is_barbarian {
            self.policy_effect(owner, crate::name!("barbarian_combat"))
        } else if self.players[owner]
            .alliances
            .iter()
            .any(|(ally, alliance)| {
                alliance.ends > self.turn
                    && alliance.kind == "military"
                    && alliance.level >= 1
                    && self.is_at_war(*ally, opponent)
            })
        {
            5.0
        } else {
            0.0
        }
    }
}
