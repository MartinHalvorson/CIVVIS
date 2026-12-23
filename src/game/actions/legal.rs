//! Legal actions: every action a seat may take this turn.
//!
//! `legal_actions` and `legal_actions_within` enumerate them for a player
//! or a region. The per-family enumerators sit beside them: city
//! dispositions, doctrines, unit upgrades, and purchases (with the
//! per-city price memo). So do the helpers only enumeration uses: the deals
//! a seat could offer (`quick_deals`), quoting a payment or an asset trade,
//! a unit's purchase cost, whether a melee order is legal, and a rock
//! concert's tourism.
//!
//! Moved verbatim out of the `impl Game` block in `game/actions.rs`
//! (2026-11-05). Methods the rest of the action layer calls are
//! `pub(super)`; methods the rest of `game` calls keep that reach as
//! `pub(in crate::game)`; public ones stay public. The code is otherwise
//! unchanged.

use super::*;
use crate::shared_sort::SharedSort;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct PurchaseNames {
    spy: Name,
    warrior_monk: Name,
    rock_band: Name,
    naturalist: Name,
    nihang: Name,
    missionary: Name,
    apostle: Name,
    guru: Name,
    inquisitor: Name,
    settler: Name,
    builder: Name,
    trader: Name,
    archaeologist: Name,
    holy_site: Name,
    city_center: Name,
    government_plaza: Name,
    campus: Name,
    theater_square: Name,
    military_academy: Name,
    seaport: Name,
    ikanda: Name,
    faith_purchase_districts: Name,
    gold_purchase_districts: Name,
    faith_purchase_science_culture_buildings: Name,
    faith_purchase_land_units: Name,
    corps_fleets: Name,
    armies_armadas: Name,
    naval_formation_civic_mercantilism: Name,
    mercantilism: Name,
    land_corps_civic_mercenaries: Name,
    mercenaries: Name,
    land_army_civic_nationalism: Name,
    nationalism: Name,
    encampment: Name,
    unit_purchase_cost_pct: Name,
    religious_unit_faith_discount_pct: Name,
    guru_purchase_discount_pct: Name,
    no_settling: Name,
    tagma: Name,
    knight: Name,
}

impl PurchaseNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<PurchaseNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            spy: crate::name!("spy"),
            warrior_monk: crate::name!("warrior_monk"),
            rock_band: crate::name!("rock_band"),
            naturalist: crate::name!("naturalist"),
            nihang: crate::name!("nihang"),
            missionary: crate::name!("missionary"),
            apostle: crate::name!("apostle"),
            guru: crate::name!("guru"),
            inquisitor: crate::name!("inquisitor"),
            settler: crate::name!("settler"),
            builder: crate::name!("builder"),
            trader: crate::name!("trader"),
            archaeologist: crate::name!("archaeologist"),
            holy_site: crate::name!("holy_site"),
            city_center: crate::name!("city_center"),
            government_plaza: crate::name!("government_plaza"),
            campus: crate::name!("campus"),
            theater_square: crate::name!("theater_square"),
            military_academy: crate::name!("military_academy"),
            seaport: crate::name!("seaport"),
            ikanda: crate::name!("ikanda"),
            faith_purchase_districts: crate::name!("faith_purchase_districts"),
            gold_purchase_districts: crate::name!("gold_purchase_districts"),
            faith_purchase_science_culture_buildings: crate::name!(
                "faith_purchase_science_culture_buildings"
            ),
            faith_purchase_land_units: crate::name!("faith_purchase_land_units"),
            corps_fleets: crate::name!("corps_fleets"),
            armies_armadas: crate::name!("armies_armadas"),
            naval_formation_civic_mercantilism: crate::name!("naval_formation_civic_mercantilism"),
            mercantilism: crate::name!("mercantilism"),
            land_corps_civic_mercenaries: crate::name!("land_corps_civic_mercenaries"),
            mercenaries: crate::name!("mercenaries"),
            land_army_civic_nationalism: crate::name!("land_army_civic_nationalism"),
            nationalism: crate::name!("nationalism"),
            encampment: crate::name!("encampment"),
            unit_purchase_cost_pct: crate::name!("unit_purchase_cost_pct"),
            religious_unit_faith_discount_pct: crate::name!("religious_unit_faith_discount_pct"),
            guru_purchase_discount_pct: crate::name!("guru_purchase_discount_pct"),
            no_settling: crate::name!("no_settling"),
            tagma: crate::name!("tagma"),
            knight: crate::name!("knight"),
        })
    }
}

#[cfg(test)]
mod building_quote_tests;

const PU_RELIGIOUS: u16 = 1 << 0;
const PU_WARRIOR_MONK: u16 = 1 << 1;
const PU_NIHANG: u16 = 1 << 2;
const PU_INQUISITOR: u16 = 1 << 3;
const PU_SPECIAL_FAITH: u16 = 1 << 4;
const PU_BUILDABLE: u16 = 1 << 5;
const PU_HAS_UNIQUE_TO: u16 = 1 << 6;
const PU_SETTLER: u16 = 1 << 7;
const PU_HAS_REPLACEMENT_OR_TAGMA: u16 = 1 << 8;
const PU_SEA: u16 = 1 << 9;
const PU_AIR: u16 = 1 << 10;
const PU_MILITARY: u16 = 1 << 11;
const PU_LAND_MILITARY: u16 = 1 << 12;
const PU_MONUMENTALITY: u16 = 1 << 13;
const PU_FAITH_PURCHASABLE: u16 = 1 << 14;
const PU_HAS_MOD_DISCOUNT: u16 = 1 << 15;

struct PurchaseBuildingRule {
    building: Name,
    spec_idx: usize,
    req_family: Option<Name>,
    buildable: bool,
    has_unique_to: bool,
    tech_mask: u128,
    civic_mask: u128,
    exact_bits: bool,
}

struct PurchaseUnitRule {
    unit: Name,
    spec_idx: usize,
    req_district_family: Option<Name>,
    flags: u16,
    tech_mask: u128,
    civic_mask: u128,
    obsolete_mask: u128,
    exact_bits: bool,
    has_obsolete_tech: bool,
    upgrade_to: Option<Name>,
    upgrade_target_buildable: bool,
    upgrade_target_tech_mask: u128,
    upgrade_target_civic_mask: u128,
    upgrade_target_exact_bits: bool,
    upgrade_target_resource: Option<Name>,
}

type FaithBuildingCandidate = (Name, Option<Name>, Option<Name>);
type FaithLandCombatBuilding = (Name, Option<Name>, bool, f64);

pub(crate) struct PurchaseRuleTables {
    gold_buildings: Vec<PurchaseBuildingRule>,
    /// `(building, req_family, worship_belief)`.
    faith_buildings: Vec<FaithBuildingCandidate>,
    valletta_faith_buildings: Vec<FaithBuildingCandidate>,
    units: Vec<PurchaseUnitRule>,
    /// Per-civ `(base_unit, replacement_unit)` pairs pre-indexed from `rules.unit_replacements`.
    civ_unit_replacements: crate::fast_map::FastMap<Box<str>, Box<[(Name, Name)]>>,
    /// Buildings granting `faith_purchase_land_units`: `(building, req_district_non_cc, req_has_repl, value)`.
    faith_land_combat_buildings: Box<[FaithLandCombatBuilding]>,
    mercantilism_bit: (u128, bool),
    mercenaries_bit: (u128, bool),
    nationalism_bit: (u128, bool),
}

impl PurchaseRuleTables {
    fn resolve_district_family(rules: &Rules, district: Name) -> Name {
        let mut current = district;
        for _ in 0..rules.districts.len() {
            let Some(parent) = rules
                .districts
                .get_interned(current)
                .and_then(|spec| spec.replaces)
            else {
                break;
            };
            current = parent;
        }
        current
    }

    fn bit_for_tech(rules: &Rules, tech: Option<Name>) -> (u128, bool) {
        match tech {
            None => (0, true),
            Some(name) => match rules.techs.position_of(name) {
                Some(idx) if idx < 128 => (1u128 << idx, true),
                _ => (0, false),
            },
        }
    }

    fn bit_for_civic(rules: &Rules, civic: Option<Name>) -> (u128, bool) {
        match civic {
            None => (0, true),
            Some(name) => match rules.civics.position_of(name) {
                Some(idx) if idx < 128 => (1u128 << idx, true),
                _ => (0, false),
            },
        }
    }

    fn build(rules: &Rules) -> Self {
        let names = PurchaseNames::get();
        let tagma = crate::name!("tagma");
        let mut gold_buildings = Vec::with_capacity(rules.buildings.len());
        let mut faith_buildings = Vec::with_capacity(16);
        let mut valletta_faith_buildings = Vec::with_capacity(rules.buildings.len());
        let mut faith_land_combat_buildings = Vec::new();
        for (spec_idx, (&building, spec)) in rules.buildings.iter().enumerate() {
            let family = spec
                .district
                .map(|d| Self::resolve_district_family(rules, d));
            let req_family = family.filter(|&f| f != names.city_center);
            if !spec.effects.is_empty() {
                let flc = spec
                    .effects
                    .get_name(names.faith_purchase_land_units)
                    .unwrap_or(0.0);
                if flc != 0.0 {
                    let req_district = spec.district.filter(|&d| d != names.city_center);
                    let req_has_repl = req_district.is_some_and(|req| {
                        let fam = Self::resolve_district_family(rules, req);
                        fam != req || rules.districts.values().any(|s| s.replaces == Some(fam))
                    });
                    faith_land_combat_buildings.push((building, req_district, req_has_repl, flc));
                }
            }
            if !spec.wonder
                && !spec.purchase_only
                && spec.outer_defense == 0
                && family != Some(names.government_plaza)
                && spec
                    .effects
                    .get("protect_coastal_lowlands")
                    .copied()
                    .unwrap_or(0.0)
                    <= 0.0
            {
                let (tech_mask, tech_ok) = Self::bit_for_tech(rules, spec.tech);
                let (civic_mask, civic_ok) = Self::bit_for_civic(rules, spec.civic);
                gold_buildings.push(PurchaseBuildingRule {
                    building,
                    spec_idx,
                    req_family,
                    buildable: spec.buildable,
                    has_unique_to: spec.unique_to.is_some(),
                    tech_mask,
                    civic_mask,
                    exact_bits: tech_ok && civic_ok,
                });
            }
            let worship_belief = spec.worship_belief;
            if worship_belief.is_some()
                || matches!(family, Some(f) if f == names.campus || f == names.theater_square)
            {
                faith_buildings.push((building, req_family, worship_belief));
            }
            valletta_faith_buildings.push((building, req_family, worship_belief));
        }

        let mut units = Vec::with_capacity(rules.units.len());
        for (spec_idx, (&unit, spec)) in rules.units.iter().enumerate() {
            if unit == names.spy {
                continue;
            }
            let religious = spec.class == "religious";
            let warrior_monk = unit == names.warrior_monk;
            let rock_band = unit == names.rock_band;
            let naturalist = unit == names.naturalist;
            let is_nihang = unit == names.nihang;
            let special_faith = religious || warrior_monk || rock_band || naturalist;
            let is_sea = spec.domain.as_deref() == Some("sea");
            let is_air = spec.domain.as_deref() == Some("air");
            let is_military = spec.class == "military";
            let is_land_military = is_military && !is_sea && !is_air;
            let mut flags = 0u16;
            if religious {
                flags |= PU_RELIGIOUS;
            }
            if warrior_monk {
                flags |= PU_WARRIOR_MONK;
            }
            if is_nihang {
                flags |= PU_NIHANG;
            }
            if religious && unit == names.inquisitor {
                flags |= PU_INQUISITOR;
            }
            if special_faith {
                flags |= PU_SPECIAL_FAITH;
            }
            if spec.buildable {
                flags |= PU_BUILDABLE;
            }
            if spec.unique_to.is_some() {
                flags |= PU_HAS_UNIQUE_TO;
            }
            if unit == names.settler {
                flags |= PU_SETTLER;
            }
            if unit == tagma || rules.unit_replacements.get_interned(unit).is_some() {
                flags |= PU_HAS_REPLACEMENT_OR_TAGMA;
            }
            if is_sea {
                flags |= PU_SEA;
            }
            if is_air {
                flags |= PU_AIR;
            }
            if is_military {
                flags |= PU_MILITARY;
            }
            if is_land_military {
                flags |= PU_LAND_MILITARY;
            }
            if unit == names.builder
                || unit == names.settler
                || unit == names.trader
                || unit == names.archaeologist
            {
                flags |= PU_MONUMENTALITY;
            }
            if spec.faith_purchasable {
                flags |= PU_FAITH_PURCHASABLE;
            }
            if rules.effect_index.discounts_unit_purchase(unit.as_str())
                || rules.effect_index.discounts_unit_purchase("*")
                || spec
                    .replaces
                    .is_some_and(|r| rules.effect_index.discounts_unit_purchase(r.as_str()))
            {
                flags |= PU_HAS_MOD_DISCOUNT;
            }
            let (tech_mask, tech_ok) = Self::bit_for_tech(rules, spec.tech);
            let (civic_mask, civic_ok) = Self::bit_for_civic(rules, spec.civic);
            let (obsolete_mask, obs_ok) = Self::bit_for_tech(rules, spec.obsolete_tech);
            let req_district_family = spec
                .requires_district
                .map(|d| Self::resolve_district_family(rules, d))
                .filter(|&f| f != names.city_center);
            let (
                upgrade_target_buildable,
                upgrade_target_tech_mask,
                upgrade_target_civic_mask,
                upgrade_target_exact_bits,
                upgrade_target_resource,
            ) = if let Some(target) = spec.upgrade_to {
                if let Some(tspec) = rules.units.get_interned(target) {
                    let (utm, utok) = Self::bit_for_tech(rules, tspec.tech);
                    let (ucm, ucok) = Self::bit_for_civic(rules, tspec.civic);
                    (
                        tspec.buildable,
                        utm,
                        ucm,
                        utok && ucok,
                        tspec.requires_resource,
                    )
                } else {
                    (false, 0, 0, true, None)
                }
            } else {
                (false, 0, 0, true, None)
            };
            units.push(PurchaseUnitRule {
                unit,
                spec_idx,
                req_district_family,
                flags,
                tech_mask,
                civic_mask,
                obsolete_mask,
                exact_bits: tech_ok && civic_ok && obs_ok,
                has_obsolete_tech: spec.obsolete_tech.is_some(),
                upgrade_to: spec.upgrade_to,
                upgrade_target_buildable,
                upgrade_target_tech_mask,
                upgrade_target_civic_mask,
                upgrade_target_exact_bits,
                upgrade_target_resource,
            });
        }

        let mut civ_repl_builders: crate::fast_map::FastMap<Box<str>, Vec<(Name, Name)>> =
            crate::fast_map::FastMap::default();
        for (&base, candidates) in &rules.unit_replacements {
            for &cand in candidates {
                if cand == base {
                    continue;
                }
                if let Some(civ) = rules.units[cand].unique_to.as_deref() {
                    let entry = civ_repl_builders.entry(civ.into()).or_default();
                    if !entry.iter().any(|&(b, _)| b == base) {
                        entry.push((base, cand));
                    }
                }
            }
        }
        let civ_unit_replacements = civ_repl_builders
            .into_iter()
            .map(|(civ, pairs)| (civ, pairs.into_boxed_slice()))
            .collect();
        let mercantilism_bit = Self::bit_for_civic(rules, Some(names.mercantilism));
        let mercenaries_bit = Self::bit_for_civic(rules, Some(names.mercenaries));
        let nationalism_bit = Self::bit_for_civic(rules, Some(names.nationalism));

        Self {
            gold_buildings,
            faith_buildings,
            valletta_faith_buildings,
            units,
            civ_unit_replacements,
            faith_land_combat_buildings: faith_land_combat_buildings.into_boxed_slice(),
            mercantilism_bit,
            mercenaries_bit,
            nationalism_bit,
        }
    }
}

#[inline]
fn purchase_rule_tables(rules: &Rules) -> &PurchaseRuleTables {
    rules
        .purchase_rule_tables
        .get_or_init(|| PurchaseRuleTables::build(rules))
}

struct GoldBuildingPrefilter<'a> {
    building: Name,
    req_family: Option<Name>,
    spec: &'a crate::rules::BuildingSpec,
}

struct UnitPrefilter<'a> {
    unit: Name,
    spec: &'a crate::rules::UnitSpec,
    req_district_family: Option<Name>,
    can_gold: bool,
    can_faith: bool,
    religious: bool,
    is_nihang: bool,
    special_faith: bool,
    is_land_military: bool,
    is_sea: bool,
    is_air: bool,
    has_mod_discount: bool,
}

struct PurchasePrefilter<'a> {
    tech_civic_bits: Option<(u128, u128)>,
    annexes_tiles: bool,
    plot_r12_cost: f64,
    plot_r3_cost: f64,
    has_lahore: bool,
    faith_buys_beyond_belief: bool,
    has_warrior_monks: bool,
    has_monumentality: bool,
    has_faith_land_combat: bool,
    has_corps_std: bool,
    has_armies_std: bool,
    has_naval_fleet_civic: bool,
    has_land_corps_civic: bool,
    has_land_army_civic: bool,
    any_land_formation: bool,
    any_sea_formation: bool,
    has_inquisition: bool,
    blocked_purchases_empty: bool,
    host_purchasable_empty: bool,
    host_plot_purchases_empty: bool,
    fast_unit_production_gate: bool,
    has_ngazargamu: bool,
    gold_gov_discount: f64,
    faith_gov_discount: f64,
    unit_purchase_cost_pct: Option<f64>,
    merc_gold_mult: f64,
    merc_faith_mult: f64,
    guru_wonder_discount: f64,
    /// Player-level unlocked gold-purchasable buildings in ruleset order,
    /// paired with their pre-resolved district family (`None` for city-center
    /// or district-less buildings) and borrowed spec. Used on non-host cities
    /// so each city skips scanning the full building catalog.
    gold_buildings: Vec<GoldBuildingPrefilter<'a>>,
    /// Player-level unlocked faith-purchasable building candidates in ruleset
    /// order: `(building, district_family, worship_belief)`.
    faith_buildings: &'a [FaithBuildingCandidate],
    /// Player-level candidate units in ruleset order for non-host cities,
    /// carrying pre-decoded flags and borrowed spec.
    units: Vec<UnitPrefilter<'a>>,
}

impl PurchasePrefilter<'_> {
    #[inline]
    fn formation_unlocked(&self, is_sea: bool, formation: u8) -> bool {
        match formation {
            1 => {
                self.has_corps_std
                    || if is_sea {
                        self.has_naval_fleet_civic
                    } else {
                        self.has_land_corps_civic
                    }
            }
            2 => self.has_armies_std || (!is_sea && self.has_land_army_civic),
            _ => false,
        }
    }
}

impl Game {
    /// Captured-city decisions are mandatory and exclusive, so callers that
    /// only need to resolve one should not generate the rest of the turn's
    /// action space merely to discover whether a decision is pending.
    pub(crate) fn legal_city_disposition_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            Vec::new()
        } else {
            self.pending_city_capture_actions(pid)
        }
    }

    /// Generate only the unit-local actions used by the AI's raider and air
    /// doctrines. Calling `legal_actions` for this decision also evaluates
    /// every city's production, purchases, diplomacy, and every other unit,
    /// even though none of those actions can be selected here.
    pub(crate) fn legal_doctrine_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return Vec::new();
        }
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        if u.owner != pid || self.noncombat_action_blocked_by_zoc(uid) {
            return Vec::new();
        }
        let spec = &self.rules.units[u.kind];
        let mut actions = Vec::new();
        if spec.domain.as_deref() == Some("air") {
            if u.moves_left > 0.0 {
                let range = self.unit_attack_range(uid);
                let origin = self.air_operation_origin(uid);
                for target in self.wdisk(origin, range) {
                    if target != origin
                        && u.attacks_left > 0
                        && !self.strike_blocked(uid, target)
                        && self.enemy_air_strike_target_at(pid, target)
                    {
                        actions.push(Action::AirStrike { unit: uid, target });
                    }
                    if target != origin
                        && spec.promotion_class == "air_bomber"
                        && u.attacks_left > 0
                        && !self.strike_blocked(uid, target)
                        && (u.hp >= 50
                            || self.promotion_effect(u, crate::name!("air_pillage_at_low_health"))
                                > 0.0)
                        && self.air_pillageable_at(pid, target)
                    {
                        actions.push(Action::AirPillage { unit: uid, target });
                    }
                    if target != origin
                        && u.attacks_left > 0
                        && self.unit_has_priority_target(u)
                        && self.priority_support_target_at(pid, target).is_some()
                    {
                        actions.push(Action::PriorityTarget { unit: uid, target });
                    }
                }
                for base in self.wdisk(u.pos, self.air_rebase_range(uid)) {
                    if base != u.pos && self.can_air_base_at(pid, base, Some(uid)) {
                        actions.push(Action::AirRebase {
                            unit: uid,
                            to: base,
                        });
                    }
                }
                if !spec.siege && u.attacks_left > 0 {
                    for to in self.wdisk(u.pos, spec.moves.floor() as i32) {
                        if self.can_air_patrol_at(pid, to) {
                            actions.push(Action::AirPatrol { unit: uid, to });
                        }
                    }
                }
            }
            return actions;
        }
        if self.can_unit_pillage(pid, u) {
            actions.push(Action::Pillage { unit: uid });
        }
        if self.can_coastal_raid(pid, u) && u.moves_left > 0.0 {
            for target in self.nbrs(u.pos) {
                if self.pillageable_at(pid, target) {
                    actions.push(Action::CoastalRaid { unit: uid, target });
                }
            }
        }
        actions
    }

    pub(crate) fn legal_unit_upgrade_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return Vec::new();
        }
        self.player_unit_ids(pid)
            .into_iter()
            .filter_map(|unit| {
                self.unit_gold_upgrade_offer(pid, unit)
                    .map(|_| Action::UpgradeUnit { unit })
            })
            .collect()
    }

    /// Generate only the religious special orders (`TheologicalAttack`,
    /// `HealReligious`, `RemoveHeresy`, `LaunchInquisition`, `EvangelizeBelief`)
    /// that `uid` may legally take right now, in the exact order
    /// [`Self::legal_actions_within`] emits them.
    ///
    /// Calling `legal_actions_within(UNITS)` inside every religious unit's step
    /// computed team visibility and enumerated every move, strike, and builder
    /// job across the entire empire only to inspect one unit's special orders
    /// (3.8% of a site game, with plain Missionaries discarding the whole list).
    pub(crate) fn legal_religious_unit_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return Vec::new();
        }
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        if u.owner != pid
            || u.moves_left <= 0.0
            || !matches!(u.kind.as_str(), "apostle" | "inquisitor" | "guru")
            || self.rules.units[u.kind].domain.as_deref() == Some("air")
            || self.noncombat_action_blocked_by_zoc(uid)
        {
            return Vec::new();
        }
        let mut acts = Vec::new();
        self.push_religious_special_actions(pid, &self.players[pid], uid, u, &mut acts);
        acts
    }

    /// The special religious orders for one unit, shared verbatim between
    /// [`Self::push_unit_order_actions`] and [`Self::legal_religious_unit_actions`].
    fn push_religious_special_actions(
        &self,
        pid: usize,
        p: &Player,
        uid: u32,
        u: &Unit,
        acts: &mut Vec<Action>,
    ) {
        if matches!(u.kind.as_str(), "apostle" | "inquisitor")
            && u.moves_left > 0.0
            && u.attacks_left > 0
        {
            for target in self.nbrs(u.pos) {
                let rival = self.unit_ids_at(target).iter().any(|id| {
                    let other = &self.units[id];
                    self.rules.units[other.kind].class == "religious"
                        && other.owner != pid
                        && other.religion.is_some()
                        && u.religion.is_some()
                        && other.religion != u.religion
                });
                if rival && self.theological_target_open(uid, target) {
                    acts.push(Action::TheologicalAttack { unit: uid, target });
                }
            }
        }
        if u.kind == "guru" && u.charges > 0 && u.moves_left > 0.0 {
            let damaged = self
                .wdisk(u.pos, 1)
                .into_iter()
                .flat_map(|pos| self.unit_ids_at(pos))
                .any(|id| self.units[id].religion == u.religion && self.units[id].hp < 100);
            if damaged {
                acts.push(Action::HealReligious { unit: uid });
            }
        }
        if u.kind == "inquisitor"
            && u.charges > 0
            && u.moves_left > 0.0
            && self
                .city_at(u.pos)
                .is_some_and(|cid| self.cities[&cid].owner == pid)
        {
            acts.push(Action::RemoveHeresy { unit: uid });
        }
        if u.kind == "apostle"
            && u.moves_left > 0.0
            && p.counters.get("inquisition").copied().unwrap_or(0) == 0
            && p.holy_city
                .and_then(|cid| self.cities.get(&cid))
                .is_some_and(|city| self.wdist(u.pos, city.pos) <= 1)
        {
            acts.push(Action::LaunchInquisition { unit: uid });
        }
        if u.kind == "apostle"
            && u.moves_left > 0.0
            && u.religion == p.religion
            && self.religion_belief_count(pid) < 4
        {
            let taken = |belief: Name| {
                self.players
                    .iter()
                    .any(|player| player.religion_beliefs.contains(&belief))
            };
            let beliefs = &self.rules.beliefs;
            for &belief in beliefs
                .enhancer
                .keys()
                .chain(beliefs.worship.keys())
                .chain(beliefs.founder.keys())
                .filter(|belief| {
                    !taken(**belief) && self.belief_class_open(&p.religion_beliefs, belief)
                })
            {
                acts.push(Action::EvangelizeBelief { unit: uid, belief });
            }
        }
    }

    /// Generate only the combat strike orders (`Attack`, `Ranged`, `AirStrike`,
    /// `PriorityTarget`) for every unit of `pid`, in the exact order
    /// [`Self::legal_actions_within`] emits them.
    pub(crate) fn legal_unit_strike_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let mut visibility: Option<(Arc<TileBits>, BTreeSet<usize>)> = None;
        let mut acts = Vec::new();
        for uid in self.player_unit_ids(pid) {
            self.push_unit_strike_actions_for_unit(pid, uid, true, &mut visibility, &mut acts);
        }
        acts
    }

    /// Generate only the `Attack`, `Ranged`, and `PriorityTarget` orders for
    /// one unit `uid`, in the exact order [`Self::legal_actions_within`] emits
    /// them, avoiding empire-wide unit enumeration and unnecessary vision scans.
    pub(crate) fn legal_unit_combat_actions(&self, pid: usize, uid: u32) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            return Vec::new();
        }
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        if u.owner != pid || u.moves_left <= 0.0 || u.attacks_left <= 0 {
            return Vec::new();
        }
        let spec = &self.rules.units[u.kind];
        if spec.domain.as_deref() != Some("air") && spec.class != "military" {
            return Vec::new();
        }
        if !self.pending_city_capture_actions(pid).is_empty() {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let mut visibility: Option<(Arc<TileBits>, BTreeSet<usize>)> = None;
        let mut acts = Vec::new();
        self.push_unit_strike_actions_for_unit(pid, uid, false, &mut visibility, &mut acts);
        acts
    }

    fn push_unit_strike_actions_for_unit(
        &self,
        pid: usize,
        uid: u32,
        include_air_strike: bool,
        visibility: &mut Option<(Arc<TileBits>, BTreeSet<usize>)>,
        acts: &mut Vec<Action>,
    ) {
        let Some(u) = self.units.get(&uid) else {
            return;
        };
        if u.owner != pid || u.moves_left <= 0.0 || u.attacks_left <= 0 {
            return;
        }
        let spec = &self.rules.units[u.kind];
        let is_air = spec.domain.as_deref() == Some("air");
        if !is_air && spec.class != "military" {
            return;
        }
        if self.noncombat_action_blocked_by_zoc(uid) {
            return;
        }
        if is_air {
            let priority_target = self.unit_has_priority_target(u);
            if !include_air_strike && !priority_target {
                return;
            }
            let range = self.unit_attack_range(uid);
            let origin = self.air_operation_origin(uid);
            for target in self.wdisk(origin, range) {
                if target == origin {
                    continue;
                }
                if include_air_strike
                    && !self.strike_blocked(uid, target)
                    && self.enemy_air_strike_target_at(pid, target)
                {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.combat_target_visible_at(
                        pid,
                        target,
                        current_visibility,
                        visibility_viewers,
                    ) {
                        acts.push(Action::AirStrike { unit: uid, target });
                    }
                }
                if priority_target && self.priority_support_target_at(pid, target).is_some() {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.combat_target_visible_at(
                        pid,
                        target,
                        current_visibility,
                        visibility_viewers,
                    ) {
                        acts.push(Action::PriorityTarget { unit: uid, target });
                    }
                }
            }
            return;
        }
        if spec.has_ranged_attack()
            && !self.is_embarked(u)
            && (!spec.siege || !u.moved || self.siege_may_attack_after_moving(u))
            && !self.shooter_stacked_in_city(uid)
        {
            let priority_target = self.unit_has_priority_target(u);
            let range = self.unit_attack_range(uid);
            for pos in self.wdisk(u.pos, range) {
                if pos == u.pos || !self.map.tiles.contains_key(&pos) {
                    continue;
                }
                if self.enemy_ranged_target_at(pid, pos) {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.combat_target_visible_at(
                        pid,
                        pos,
                        current_visibility,
                        visibility_viewers,
                    ) && self.unit_has_line_of_sight(uid, pos)
                        && !self.strike_blocked(uid, pos)
                    {
                        acts.push(Action::Ranged {
                            unit: uid,
                            target: pos,
                        });
                    }
                }
                if priority_target && self.priority_support_target_at(pid, pos).is_some() {
                    let (current_visibility, visibility_viewers) =
                        visibility.get_or_insert_with(|| {
                            (self.player_vision_frame(pid), self.visibility_viewers(pid))
                        });
                    if self.combat_target_visible_at(
                        pid,
                        pos,
                        current_visibility,
                        visibility_viewers,
                    ) && self.unit_has_line_of_sight(uid, pos)
                    {
                        acts.push(Action::PriorityTarget {
                            unit: uid,
                            target: pos,
                        });
                    }
                }
            }
        }
        if spec.is_melee_capable() {
            for pos in self.nbrs(u.pos) {
                if self.melee_order_is_legal(pid, uid, pos) {
                    acts.push(Action::Attack {
                        unit: uid,
                        target: pos,
                    });
                }
            }
        }
    }

    /// Generate only the free `RecruitGreatPerson` actions `pid` may take right
    /// now, matching [`Self::legal_actions_within`] without enumerating city
    /// faith purchases, governors, policies, or envoys.
    pub(crate) fn legal_great_person_recruit_actions(&self, pid: usize) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || self.is_arena()
            || self.players[pid].is_minor
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let p = &self.players[pid];
        let mut acts = Vec::new();
        for kind in self.rules.great_people_by_kind.keys() {
            let kind_str = kind.as_str();
            let points = p.gpp.get(kind_str).copied().unwrap_or(0.0);
            if self.current_great_person(kind_str).is_none()
                || !self.great_person_class_offered_now(pid, kind_str)
            {
                continue;
            }
            let missing = (self.gp_cost(pid, kind_str) - points).max(0.0);
            if missing > 0.0 || !self.can_activate_current_great_person(pid, kind_str) {
                continue;
            }
            acts.push(Action::RecruitGreatPerson {
                kind: kind_str.to_string(),
            });
        }
        acts
    }

    /// Generate only `ReassignGovernor` actions for `pid` (optionally narrowed
    /// to a single destination city), matching [`Self::legal_actions_within`].
    pub(crate) fn legal_governor_reassign_actions(
        &self,
        pid: usize,
        target_city: Option<u32>,
    ) -> Vec<Action> {
        if self.is_finished()
            || self.current != pid
            || self.is_arena()
            || self.players[pid].is_minor
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            return Vec::new();
        }
        let p = &self.players[pid];
        if p.governor_roster.is_empty() {
            return Vec::new();
        }
        let mut acts = Vec::new();
        if let Some(city) = target_city {
            if !self.cities.get(&city).is_some_and(|c| c.owner == pid)
                || p.governor_roster
                    .values()
                    .any(|other| other.city == Some(city))
            {
                return acts;
            }
            for (governor, state) in &p.governor_roster {
                if state.city != Some(city) {
                    acts.push(Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    });
                }
            }
            return acts;
        }
        let cities = self.player_city_ids(pid);
        for (governor, state) in &p.governor_roster {
            for &city in &cities {
                if state.city != Some(city)
                    && !p
                        .governor_roster
                        .values()
                        .any(|other| other.city == Some(city))
                {
                    acts.push(Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    });
                }
            }
        }
        acts
    }

    /// Cities whose purchase menus may be enumerated independently.
    ///
    /// A pending capture replaces the whole legal-action space, just as it
    /// does in [`legal_actions_within`]. Keeping that gate here lets the AI
    /// distribute only city-local work without first paying for the full
    /// empire action list it intends to discard.
    pub(crate) fn purchase_action_city_ids(&self, pid: usize) -> Vec<u32> {
        if self.is_finished()
            || self.current != pid
            || !self.pending_city_capture_actions(pid).is_empty()
        {
            Vec::new()
        } else {
            self.player_city_ids(pid)
        }
    }

    /// Purchase actions contributed by one city, separated into the stock
    /// PURCHASES block and the later EMPIRE block.
    ///
    /// The two vectors must stay separate: callers flatten every city's first
    /// vector before any city's second vector, reproducing the order of
    /// `legal_actions_within(PURCHASES | EMPIRE)` after non-purchase actions
    /// are filtered away. That stable order is an AI tie-break input.
    pub(crate) fn legal_purchase_actions_for_city(
        &self,
        pid: usize,
        cid: u32,
    ) -> (Vec<Action>, Vec<Action>) {
        let prefilter = self.purchase_prefilter(pid);
        self.legal_purchase_actions_for_city_with_price_memo(pid, cid, true, &prefilter)
    }

    fn purchase_prefilter(&self, pid: usize) -> PurchasePrefilter<'_> {
        let names = PurchaseNames::get();
        let p = &self.players[pid];
        let tech_civic_bits = self.player_tech_civic_bits(pid);
        let annexes_tiles = self.annexes_tiles_with_own_yields(pid);
        let (plot_r12_cost, plot_r3_cost) = if annexes_tiles {
            (
                self.tile_purchase_cost(pid, 50.0),
                self.tile_purchase_cost(pid, 75.0),
            )
        } else {
            (f64::INFINITY, f64::INFINITY)
        };
        let can_cs = self.player_can_have_cs_bonus(pid);
        let has_lahore = can_cs && self.grants_city_state_unique_bonus(pid, "Lahore");
        let faith_buys_beyond_belief = (can_cs
            && self.grants_city_state_unique_bonus(pid, "Valletta"))
            || self.buys_commercial_buildings_with_faith(pid);
        let has_warrior_monks = self.player_has_warrior_monks_belief(pid);
        let has_monumentality =
            !p.dedications.is_empty() && self.dedication_active(pid, "monumentality");
        let rt = purchase_rule_tables(&self.rules);
        let has_faith_land_combat = p.government.as_deref() == Some("theocracy")
            || (!rt.faith_land_combat_buildings.is_empty()
                && self.cities.with_ids_for_owner(pid, |cids| {
                    let flc = rt.faith_land_combat_buildings.as_ref();
                    if let &[(target, req_district, req_has_repl, val)] = flc {
                        val > 0.0
                            && cids.iter().any(|cid| {
                                let city = &self.cities[cid];
                                if city.buildings.is_empty() {
                                    return false;
                                }
                                if let Some(req) = req_district {
                                    if !req_has_repl
                                        && !city.districts.0.iter().any(|&(d, _)| d == req)
                                    {
                                        return false;
                                    }
                                }
                                city.buildings.contains(&target)
                                    && !city.pillaged_buildings.contains(&target)
                                    && self.building_district_is_active(city, target)
                            })
                    } else {
                        cids.iter().any(|cid| {
                            let city = &self.cities[cid];
                            !city.buildings.is_empty()
                                && self.city_building_effect(city, names.faith_purchase_land_units)
                                    > 0.0
                        })
                    }
                }));
        let no_tree = p.techs.is_empty() && p.civics.is_empty();
        let has_corps_std = !no_tree && self.tree_effect(pid, names.corps_fleets) > 0.0;
        let has_armies_std = !no_tree && self.tree_effect(pid, names.armies_armadas) > 0.0;
        let has_civic_fast = |bit: (u128, bool), name: Name| -> bool {
            if let Some((_, cb)) = tech_civic_bits {
                if bit.1 {
                    return (cb & bit.0) != 0;
                }
            }
            self.has_civic_with_bits(pid, tech_civic_bits, name)
        };
        let has_naval_fleet_civic = !p.civics.is_empty()
            && has_civic_fast(rt.mercantilism_bit, names.mercantilism)
            && self.civ_effect(pid, names.naval_formation_civic_mercantilism) > 0.0;
        let has_land_corps_civic = !p.civics.is_empty()
            && has_civic_fast(rt.mercenaries_bit, names.mercenaries)
            && self.civ_effect(pid, names.land_corps_civic_mercenaries) > 0.0;
        let has_land_army_civic = !p.civics.is_empty()
            && has_civic_fast(rt.nationalism_bit, names.nationalism)
            && self.civ_effect(pid, names.land_army_civic_nationalism) > 0.0;
        let any_land_formation =
            has_corps_std || has_armies_std || has_land_corps_civic || has_land_army_civic;
        let any_sea_formation = has_corps_std || has_armies_std || has_naval_fleet_civic;
        let has_ngazargamu = can_cs && self.grants_city_state_unique_bonus(pid, "Ngazargamu");
        let gov = self.gov_effects(pid);
        let unit_purchase_cost_pct = if self.query_memo.policy_reads_on.get() {
            None
        } else if p.policies.is_empty() && p.attached_modifiers.is_empty() {
            Some(0.0)
        } else {
            Some(self.policy_effect(pid, names.unit_purchase_cost_pct))
        };
        let (merc_gold_mult, merc_faith_mult) = if self.active_congress_effects.is_empty() {
            (1.0, 1.0)
        } else {
            let gold = if self.congress_effect_active("mercenary_companies", "A", "gold") {
                2.0
            } else if self.congress_effect_active("mercenary_companies", "B", "gold") {
                0.5
            } else {
                1.0
            };
            let faith = if self.congress_effect_active("mercenary_companies", "A", "faith") {
                2.0
            } else if self.congress_effect_active("mercenary_companies", "B", "faith") {
                0.5
            } else {
                1.0
            };
            (gold, faith)
        };
        let guru_wonder_discount = if self.cities.player_has_any_wonder(pid) {
            self.empire_wonder_effect(pid, names.guru_purchase_discount_pct)
        } else {
            0.0
        };
        let is_indonesia = p.civ == "Indonesia";
        let has_inquisition = !p.counters.rules().is_empty()
            && p.counters.rules().get("inquisition").copied().unwrap_or(0) > 0;
        let player_society_none = p.secret_society.is_none();
        let mut gold_buildings = Vec::with_capacity(24);
        let faith_buildings: &[FaithBuildingCandidate] = if p.is_minor {
            &[]
        } else if faith_buys_beyond_belief {
            &rt.valletta_faith_buildings
        } else {
            &rt.faith_buildings
        };
        let fast_unit_production_gate = !self.is_arena()
            && self.blocked_production.is_empty()
            && self.host_buildable.is_empty();
        let tracing_policies = self.query_memo.policy_reads_on.get();
        let minor_or_barb = p.is_minor || p.is_barbarian;
        let uses_civ6 = !minor_or_barb && self.uses_civ6_content(pid);
        let has_no_settling = if !tracing_policies && !p.is_minor {
            (!p.policies.is_empty() || !p.attached_modifiers.is_empty())
                && self.policy_effect(pid, names.no_settling) > 0.0
        } else {
            false
        };
        let mut unit_repl_pairs: [(Name, Name); 4] = [(names.spy, names.spy); 4];
        let mut unit_repl_len = 0usize;
        let mut unit_repl_overflow: Vec<(Name, Name)> = Vec::new();
        let borrowed_unit_repl: &[(Name, Name)] =
            if fast_unit_production_gate && !minor_or_barb && uses_civ6 {
                let non_basil_byz = p.civ == "Byzantium" && !self.byzantium_uses_basil_kit(pid);
                let raw = rt
                    .civ_unit_replacements
                    .get(p.civ.as_str())
                    .map_or(&[][..], |slice| slice.as_ref());
                if !non_basil_byz {
                    raw
                } else {
                    let mut push_pair = |from: Name, to: Name| {
                        if !unit_repl_overflow.is_empty() {
                            unit_repl_overflow.push((from, to));
                        } else if unit_repl_len < unit_repl_pairs.len() {
                            unit_repl_pairs[unit_repl_len] = (from, to);
                            unit_repl_len += 1;
                        } else {
                            unit_repl_overflow.extend_from_slice(&unit_repl_pairs);
                            unit_repl_overflow.push((from, to));
                        }
                    };
                    push_pair(names.tagma, names.knight);
                    for &(base, cand) in raw {
                        if base != names.knight {
                            push_pair(base, cand);
                        }
                    }
                    if unit_repl_overflow.is_empty() {
                        &unit_repl_pairs[..unit_repl_len]
                    } else {
                        unit_repl_overflow.as_slice()
                    }
                }
            } else {
                &[]
            };
        let resolve_unit_repl = |u: Name| -> Name {
            for &(from, to) in borrowed_unit_repl {
                if from == u {
                    return to;
                }
            }
            u
        };
        let mut units = Vec::with_capacity(24);
        for row in &rt.gold_buildings {
            if !row.buildable && player_society_none {
                continue;
            }
            let unlocked = if let Some((tb, cb)) = tech_civic_bits {
                if row.exact_bits {
                    (tb & row.tech_mask) == row.tech_mask && (cb & row.civic_mask) == row.civic_mask
                } else {
                    let spec = self.rules.buildings.value_at(row.spec_idx).unwrap();
                    self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                }
            } else {
                let spec = self.rules.buildings.value_at(row.spec_idx).unwrap();
                self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
            };
            if !unlocked {
                continue;
            }
            let spec = self.rules.buildings.value_at(row.spec_idx).unwrap();
            if row.has_unique_to && spec.unique_to.as_deref().is_some_and(|civ| civ != p.civ) {
                continue;
            }
            gold_buildings.push(GoldBuildingPrefilter {
                building: row.building,
                req_family: row.req_family,
                spec,
            });
        }
        for row in &rt.units {
            let flags = row.flags;
            let religious = (flags & PU_RELIGIOUS) != 0;
            let is_nihang = (flags & PU_NIHANG) != 0;
            let special_faith = (flags & PU_SPECIAL_FAITH) != 0;
            let spec = if is_nihang {
                if !has_lahore {
                    continue;
                }
                self.rules.units.value_at(row.spec_idx).unwrap()
            } else {
                if (flags & PU_WARRIOR_MONK) != 0 && !has_warrior_monks {
                    continue;
                }
                if (flags & PU_INQUISITOR) != 0 && !has_inquisition {
                    continue;
                }
                let unlocked = if let Some((tb, cb)) = tech_civic_bits {
                    if row.exact_bits {
                        (tb & row.tech_mask) == row.tech_mask
                            && (cb & row.civic_mask) == row.civic_mask
                    } else {
                        let spec = self.rules.units.value_at(row.spec_idx).unwrap();
                        self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    }
                } else {
                    let spec = self.rules.units.value_at(row.spec_idx).unwrap();
                    self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                };
                if !unlocked {
                    continue;
                }
                if !special_faith && fast_unit_production_gate {
                    if (flags & PU_BUILDABLE) == 0 {
                        continue;
                    }
                    if (flags & PU_SETTLER) != 0 && (p.is_minor || has_no_settling) {
                        continue;
                    }
                    if row.has_obsolete_tech {
                        let obsolete = if let Some((tb, _)) = tech_civic_bits {
                            if row.exact_bits {
                                (tb & row.obsolete_mask) != 0
                            } else {
                                let spec = self.rules.units.value_at(row.spec_idx).unwrap();
                                spec.obsolete_tech.is_some_and(|tech| {
                                    self.has_tech_with_bits(pid, tech_civic_bits, tech)
                                })
                            }
                        } else {
                            let spec = self.rules.units.value_at(row.spec_idx).unwrap();
                            spec.obsolete_tech.is_some_and(|tech| {
                                self.has_tech_with_bits(pid, tech_civic_bits, tech)
                            })
                        };
                        if obsolete {
                            continue;
                        }
                    }
                    let spec = self.rules.units.value_at(row.spec_idx).unwrap();
                    if (flags & PU_HAS_UNIQUE_TO) != 0
                        && spec
                            .unique_to
                            .as_deref()
                            .is_some_and(|civ| !(uses_civ6 && civ == p.civ.as_str()))
                    {
                        continue;
                    }
                    if !minor_or_barb
                        && (flags & PU_HAS_REPLACEMENT_OR_TAGMA) != 0
                        && resolve_unit_repl(row.unit) != row.unit
                    {
                        continue;
                    }
                    if let Some(base) = row.upgrade_to {
                        let target = if minor_or_barb {
                            base
                        } else {
                            resolve_unit_repl(base)
                        };
                        if target == base {
                            if row.upgrade_target_buildable {
                                let target_unlocked = if let Some((tb, cb)) = tech_civic_bits {
                                    if row.upgrade_target_exact_bits {
                                        (tb & row.upgrade_target_tech_mask)
                                            == row.upgrade_target_tech_mask
                                            && (cb & row.upgrade_target_civic_mask)
                                                == row.upgrade_target_civic_mask
                                    } else {
                                        self.rules.units.get_interned(target).is_some_and(|ts| {
                                            self.unlocked_with_bits(
                                                pid,
                                                tech_civic_bits,
                                                &ts.tech,
                                                &ts.civic,
                                            )
                                        })
                                    }
                                } else {
                                    self.rules.units.get_interned(target).is_some_and(|ts| {
                                        self.unlocked_with_bits(
                                            pid,
                                            tech_civic_bits,
                                            &ts.tech,
                                            &ts.civic,
                                        )
                                    })
                                };
                                if target_unlocked
                                    && row.upgrade_target_resource.is_none_or(|resource| {
                                        self.strategic_stockpile(pid, resource) > 0.0
                                    })
                                {
                                    continue;
                                }
                            }
                        } else if let Some(target_spec) = self.rules.units.get_interned(target) {
                            if target_spec.buildable
                                && self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &target_spec.tech,
                                    &target_spec.civic,
                                )
                                && target_spec.requires_resource.is_none_or(|resource| {
                                    self.strategic_stockpile(pid, resource) > 0.0
                                })
                            {
                                continue;
                            }
                        }
                    }
                    spec
                } else {
                    self.rules.units.value_at(row.spec_idx).unwrap()
                }
            };
            let is_sea = (flags & PU_SEA) != 0;
            let is_air = (flags & PU_AIR) != 0;
            let is_military = (flags & PU_MILITARY) != 0;
            let is_land_military = (flags & PU_LAND_MILITARY) != 0;
            let can_gold = !special_faith && !is_nihang;
            let can_faith = special_faith
                || (is_nihang && has_lahore)
                || (has_monumentality && (flags & PU_MONUMENTALITY) != 0)
                || (has_faith_land_combat
                    && is_land_military
                    && (flags & PU_FAITH_PURCHASABLE) != 0)
                || (is_indonesia && is_military && is_sea);
            if can_gold || can_faith {
                units.push(UnitPrefilter {
                    unit: row.unit,
                    spec,
                    req_district_family: row.req_district_family,
                    can_gold,
                    can_faith,
                    religious,
                    is_nihang,
                    special_faith,
                    is_land_military,
                    is_sea,
                    is_air,
                    has_mod_discount: (flags & PU_HAS_MOD_DISCOUNT) != 0,
                });
            }
        }
        PurchasePrefilter {
            tech_civic_bits,
            annexes_tiles,
            plot_r12_cost,
            plot_r3_cost,
            has_lahore,
            faith_buys_beyond_belief,
            has_warrior_monks,
            has_monumentality,
            has_faith_land_combat,
            has_corps_std,
            has_armies_std,
            has_naval_fleet_civic,
            has_land_corps_civic,
            has_land_army_civic,
            any_land_formation,
            any_sea_formation,
            has_inquisition,
            blocked_purchases_empty: self.blocked_purchases.is_empty(),
            host_purchasable_empty: self.host_purchasable.is_empty(),
            host_plot_purchases_empty: self.host_plot_purchases.is_empty(),
            fast_unit_production_gate,
            has_ngazargamu,
            gold_gov_discount: gov.gold_purchase_discount_pct,
            faith_gov_discount: gov.faith_purchase_discount_pct,
            unit_purchase_cost_pct,
            merc_gold_mult,
            merc_faith_mult,
            guru_wonder_discount,
            gold_buildings,
            faith_buildings,
            units,
        }
    }

    /// The inner purchase-menu sweep, optionally sharing price quotes with an
    /// enclosing read-only query.
    ///
    /// One menu asks each ordinary `(city, unit, formation, currency)` quote
    /// once. A top-level menu therefore gains nothing by constructing and
    /// populating [`QueryCache::purchase_price`] for every one of those
    /// unique keys; callers that already hold a [`QueryMemo`] retain the
    /// cache, because a second menu in that surrounding read-only pass can
    /// reuse the quotes exactly.
    #[cold]
    #[inline(never)]
    fn push_host_menu_building_purchases(
        &self,
        pid: usize,
        cid: u32,
        p: &Player,
        purchases: &mut Vec<Action>,
    ) {
        for (building, _) in &self.rules.buildings {
            if self
                .building_gold_purchase_cost(pid, cid, building)
                .is_some_and(|cost| p.gold + f64::EPSILON >= cost)
            {
                purchases.push(Action::BuyBuilding {
                    city: cid,
                    building: *building,
                    currency: "gold".to_string(),
                });
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn push_governor_district_purchases(
        &self,
        pid: usize,
        cid: u32,
        p: &Player,
        faith_districts: bool,
        gold_districts: bool,
        purchases: &mut Vec<Action>,
    ) {
        let producible = self.producible_items(pid, cid);
        for item in &producible {
            let Item::District { district, pos } = item else {
                continue;
            };
            if self.map.tiles[pos].district_foundation.is_some() {
                continue;
            }
            let modelled = self
                .game_speed
                .scale(self.district_cost_for_placement(pid, district, true))
                * 4.0;
            // The host's purchase menu prices a district too, when present.
            let priced = |currency: &str| match self.host_purchase_price(cid, item, currency) {
                Some(host) => host,
                None => Some(modelled),
            };
            if faith_districts && priced("faith").is_some_and(|cost| p.faith + f64::EPSILON >= cost)
            {
                purchases.push(Action::BuyDistrict {
                    city: cid,
                    district: *district,
                    pos: *pos,
                    currency: "faith".to_string(),
                });
            }
            if gold_districts && priced("gold").is_some_and(|cost| p.gold + f64::EPSILON >= cost) {
                purchases.push(Action::BuyDistrict {
                    city: cid,
                    district: *district,
                    pos: *pos,
                    currency: "gold".to_string(),
                });
            }
        }
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn push_host_menu_unit_purchases(
        &self,
        pid: usize,
        cid: u32,
        p: &Player,
        city: &City,
        names: &PurchaseNames,
        prefilter: &PurchasePrefilter<'_>,
        unit_purchase_ctx: &super::UnitPurchaseFastCtx,
        cache_unit_prices: bool,
        has_city_religion: bool,
        city_owned: bool,
        formations_land: bool,
        formations_sea: bool,
        coastal_cache: &mut Option<bool>,
        purchases: &mut Vec<Action>,
    ) {
        let land_combat_slot_open = unit_purchase_ctx.land_combat_slot_open;
        for (&unit, spec) in &self.rules.units {
            if unit == names.spy {
                continue;
            }
            let religious = spec.class == "religious";
            let warrior_monk = unit == names.warrior_monk;
            let rock_band = unit == names.rock_band;
            let naturalist = unit == names.naturalist;
            let is_nihang = unit == names.nihang;
            let special_faith = religious || warrior_monk || rock_band || naturalist;
            let host_priced = if !is_nihang {
                let plain = Item::Unit { unit };
                ["gold", "faith"].iter().any(|currency| {
                    matches!(
                        self.host_purchase_price(cid, &plain, currency),
                        Some(Some(_))
                    )
                })
            } else {
                false
            };
            let mut verified_unit_producible = false;
            if !host_priced && !is_nihang {
                if !self.unlocked_with_bits(pid, prefilter.tech_civic_bits, &spec.tech, &spec.civic)
                {
                    continue;
                }
                if warrior_monk && !prefilter.has_warrior_monks {
                    continue;
                }
                if religious
                    && (!has_city_religion
                        || (unit == names.inquisitor && !prefilter.has_inquisition))
                {
                    continue;
                }
                if unit == names.settler && city.pop < 2 {
                    continue;
                }
                let is_land_military = spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"));
                if is_land_military && !land_combat_slot_open {
                    continue;
                }
                if !special_faith {
                    let ok = if prefilter.fast_unit_production_gate && city_owned {
                        let coastal_hint = (spec.domain.as_deref() == Some("sea")).then(|| {
                            *coastal_cache.get_or_insert_with(|| self.city_is_coastal(city))
                        });
                        self.can_produce_unit_spec_with_bits(
                            pid,
                            cid,
                            city,
                            unit,
                            spec,
                            true,
                            0.0,
                            coastal_hint,
                            prefilter.tech_civic_bits,
                        )
                    } else {
                        self.can_produce(pid, cid, &Item::Unit { unit })
                    };
                    if !ok {
                        continue;
                    }
                    verified_unit_producible = true;
                }
            }
            let is_sea = spec.domain.as_deref() == Some("sea");
            let is_air = spec.domain.as_deref() == Some("air");
            let allow_formations = !special_faith
                && !is_nihang
                && spec.can_formations
                && spec.class == "military"
                && !is_air
                && if is_sea {
                    formations_sea
                } else {
                    formations_land
                };
            for formation in 0..=2 {
                if formation > 0
                    && (!allow_formations || !prefilter.formation_unlocked(is_sea, formation))
                {
                    continue;
                }
                if formation == 0 || !special_faith {
                    let cost = if cache_unit_prices {
                        crate::game::remembered(
                            &self.query_memo.purchase_price,
                            (pid, cid, unit, formation, true),
                            || {
                                self.unit_purchase_cost_for_formation_with_ctx(
                                    pid,
                                    cid,
                                    city,
                                    unit,
                                    spec,
                                    formation,
                                    "gold",
                                    verified_unit_producible,
                                    true,
                                    unit_purchase_ctx,
                                )
                            },
                        )
                    } else {
                        self.unit_purchase_cost_for_formation_with_ctx(
                            pid,
                            cid,
                            city,
                            unit,
                            spec,
                            formation,
                            "gold",
                            verified_unit_producible,
                            true,
                            unit_purchase_ctx,
                        )
                    };
                    if cost.is_some_and(|cost| p.gold + f64::EPSILON >= cost) {
                        purchases.push(Action::Buy {
                            city: cid,
                            unit,
                            formation,
                            currency: "gold".to_string(),
                        });
                    }
                }
                let cost = if cache_unit_prices {
                    crate::game::remembered(
                        &self.query_memo.purchase_price,
                        (pid, cid, unit, formation, false),
                        || {
                            self.unit_purchase_cost_for_formation_with_ctx(
                                pid,
                                cid,
                                city,
                                unit,
                                spec,
                                formation,
                                "faith",
                                verified_unit_producible,
                                true,
                                unit_purchase_ctx,
                            )
                        },
                    )
                } else {
                    self.unit_purchase_cost_for_formation_with_ctx(
                        pid,
                        cid,
                        city,
                        unit,
                        spec,
                        formation,
                        "faith",
                        verified_unit_producible,
                        true,
                        unit_purchase_ctx,
                    )
                };
                if cost.is_some_and(|cost| p.faith + f64::EPSILON >= cost) {
                    purchases.push(Action::Buy {
                        city: cid,
                        unit,
                        formation,
                        currency: "faith".to_string(),
                    });
                }
            }
        }
    }

    fn legal_purchase_actions_for_city_with_price_memo(
        &self,
        pid: usize,
        cid: u32,
        cache_unit_prices: bool,
        prefilter: &PurchasePrefilter<'_>,
    ) -> (Vec<Action>, Vec<Action>) {
        let names = PurchaseNames::get();
        let p = &self.players[pid];
        let city = &self.cities[&cid];
        let mut purchases = Vec::new();
        self.push_legal_plot_purchases_with(pid, cid, prefilter, &mut purchases);

        // Precompute this city's district families once so building, faith,
        // and Holy Site checks avoid repeated BTreeMap walks over districts.
        let mut district_stack = [names.city_center; 16];
        let mut district_heap: Vec<Name> = Vec::new();
        let mut city_district_mask = 0u64;
        let district_kinds_len = city.districts.0.len();
        let city_district_families: &[Name] = if district_kinds_len == 0 {
            &[]
        } else {
            super::city::with_district_adj_cache(&self.rules, |dcache| {
                let dist_family = |d: Name| -> Name {
                    dcache
                        .map(|c| c.family(d))
                        .unwrap_or_else(|| self.district_family(d))
                };
                if district_kinds_len <= district_stack.len() {
                    for (slot, &(district, _)) in
                        district_stack.iter_mut().zip(city.districts.0.iter())
                    {
                        let fam = dist_family(district);
                        city_district_mask |= 1u64 << (fam.id() & 63);
                        *slot = fam;
                    }
                    &district_stack[..district_kinds_len]
                } else {
                    district_heap.reserve(district_kinds_len);
                    for &(district, _) in &city.districts.0 {
                        let fam = dist_family(district);
                        city_district_mask |= 1u64 << (fam.id() & 63);
                        district_heap.push(fam);
                    }
                    district_heap.as_slice()
                }
            })
        };

        let prod_tables = super::city::ProductionRuleTables::get(&self.rules);
        let host_menu =
            !prefilter.host_purchasable_empty && self.host_purchasable.contains_key(&cid);
        let mut built_stack = [names.city_center; 32];
        let mut built_len = 0usize;
        let mut built_heap: Vec<Name> = Vec::new();
        let mut city_buildings_mask = 0u64;
        let mut built_building_mask = 0u64;
        if !host_menu
            && !city.buildings.is_empty()
            && (!prefilter.gold_buildings.is_empty() || !prefilter.units.is_empty())
        {
            let mut push_built = |name: Name| {
                built_building_mask |= 1u64 << (name.id() & 63);
                if !built_heap.is_empty() {
                    built_heap.push(name);
                } else if built_len < built_stack.len() {
                    built_stack[built_len] = name;
                    built_len += 1;
                } else {
                    built_heap.reserve(built_len + 16);
                    built_heap.extend_from_slice(&built_stack);
                    built_heap.push(name);
                }
            };
            for &built in &city.buildings {
                city_buildings_mask |= 1u64 << (built.id() & 63);
                push_built(built);
                if let Some(replaces) = prod_tables.building_replaces_of(built) {
                    push_built(replaces);
                }
            }
        }
        let built_building_families: &[Name] = if built_heap.is_empty() {
            &built_stack[..built_len]
        } else {
            built_heap.as_slice()
        };
        let has_district_family = |family: Name| -> bool {
            (city_district_mask & (1u64 << (family.id() & 63))) != 0
                && city_district_families.contains(&family)
        };
        let has_built_family = |family: Name| -> bool {
            (built_building_mask & (1u64 << (family.id() & 63))) != 0
                && built_building_families.contains(&family)
        };
        let city_district_discount = if city.districts.0.is_empty() {
            0.0
        } else {
            self.city_district_effect(city, "gold_faith_purchase_discount_pct")
        };
        if !host_menu {
            if !prefilter.gold_buildings.is_empty() {
                let gold_building_discount_factor = 1.0
                    - (city_district_discount + prefilter.gold_gov_discount).clamp(0.0, 100.0)
                        / 100.0;
                for entry in &prefilter.gold_buildings {
                    if let Some(family) = entry.req_family {
                        if !has_district_family(family) {
                            continue;
                        }
                    }
                    let building = entry.building;
                    if (city_buildings_mask & (1u64 << (building.id() & 63))) != 0
                        && city.buildings.contains(&building)
                    {
                        continue;
                    }
                    let spec = entry.spec;
                    if !spec.requires.iter().all(|req| has_built_family(*req))
                        || (!spec.requires_any.is_empty()
                            && !spec.requires_any.iter().any(|req| has_built_family(*req)))
                        || spec.excludes.iter().any(|ex| has_built_family(*ex))
                    {
                        continue;
                    }
                    if self
                        .building_gold_purchase_cost_prefiltered(
                            pid,
                            cid,
                            building,
                            gold_building_discount_factor,
                            prefilter.blocked_purchases_empty,
                        )
                        .is_some_and(|cost| p.gold + f64::EPSILON >= cost)
                    {
                        purchases.push(Action::BuyBuilding {
                            city: cid,
                            building,
                            currency: "gold".to_string(),
                        });
                    }
                }
            }
        } else {
            self.push_host_menu_building_purchases(pid, cid, p, &mut purchases);
        }

        let (faith_districts, gold_districts) = if p.governor_roster.is_empty()
            || !p.governor_roster.values().any(|s| s.city == Some(cid))
        {
            (false, false)
        } else {
            (
                self.governor_effect(pid, cid, names.faith_purchase_districts) > 0.0,
                self.governor_effect(pid, cid, names.gold_purchase_districts) > 0.0,
            )
        };
        if faith_districts || gold_districts {
            self.push_governor_district_purchases(
                pid,
                cid,
                p,
                faith_districts,
                gold_districts,
                &mut purchases,
            );
        }

        let has_holy_site = has_district_family(names.holy_site);
        let city_religion = (has_holy_site && !city.pressure.is_empty())
            .then(|| self.city_religion(city))
            .flatten();
        let has_city_religion = city_religion.is_some();
        let need_unit_ctx =
            host_menu || !prefilter.units.is_empty() || (!p.is_minor && has_city_religion);
        let unit_purchase_ctx = need_unit_ctx.then(|| {
            let land_combat_slot_open = self.land_combat_purchase_slot_open(pid, city);
            let religious_unit_faith_discount_pct = city_religion
                .map(|religion| {
                    self.religion_belief_effect(religion, names.religious_unit_faith_discount_pct)
                })
                .unwrap_or(0.0);
            let ngazargamu_discount = if prefilter.has_ngazargamu && !city.buildings.is_empty() {
                let encampment_buildings = city
                    .buildings
                    .iter()
                    .filter(|&&building| {
                        !city.pillaged_buildings.contains(&building)
                            && prod_tables.building_district_family_of(building)
                                == Some(names.encampment)
                            && self.building_district_is_active(city, building)
                    })
                    .count() as f64;
                20.0 * encampment_buildings
            } else {
                0.0
            };
            super::UnitPurchaseFastCtx {
                district_discount: city_district_discount,
                gold_gov_discount: prefilter.gold_gov_discount,
                faith_gov_discount: prefilter.faith_gov_discount,
                unit_purchase_cost_pct: prefilter.unit_purchase_cost_pct,
                monumentality: prefilter.has_monumentality,
                ngazargamu_discount,
                merc_gold_mult: prefilter.merc_gold_mult,
                merc_faith_mult: prefilter.merc_faith_mult,
                has_faith_land_combat: prefilter.has_faith_land_combat,
                has_lahore: prefilter.has_lahore,
                has_warrior_monks: prefilter.has_warrior_monks,
                has_holy_site,
                has_city_religion,
                religious_unit_faith_discount_pct,
                guru_wonder_discount: prefilter.guru_wonder_discount,
                land_combat_slot_open,
                has_inquisition: prefilter.has_inquisition,
                tech_civic_bits: prefilter.tech_civic_bits,
                host_purchasable_empty: prefilter.host_purchasable_empty,
                has_no_attachments: p.attached_modifiers.is_empty(),
            }
        });
        let run_units = host_menu || !prefilter.units.is_empty();
        let has_building_family_fast = |family: Name| -> bool {
            if !host_menu {
                has_built_family(family)
            } else {
                self.city_has_building_family(city, family)
            }
        };
        let formations_land = run_units
            && !p.is_minor
            && prefilter.any_land_formation
            && ((!city.buildings.is_empty() && has_building_family_fast(names.military_academy))
                || city
                    .districts
                    .positions(names.ikanda)
                    .iter()
                    .any(|&position| self.district_is_active(city, names.ikanda, position)));
        let formations_sea = run_units
            && !p.is_minor
            && prefilter.any_sea_formation
            && !city.buildings.is_empty()
            && has_building_family_fast(names.seaport);
        let mut coastal_cache: Option<bool> = None;
        let city_owned = city.owner == pid;
        let has_strategic = !p.strategic_resources.is_empty();
        let mut stockpile_cache = [f64::NAN; 16];
        let mut stockpile_fast = |resource: Name| -> f64 {
            if !has_strategic {
                return 0.0;
            }
            if let Some(slot) = prod_tables
                .resource_slot_of(resource)
                .filter(|&s| s < stockpile_cache.len())
            {
                let cached = stockpile_cache[slot];
                if !cached.is_nan() {
                    return cached;
                }
                let v = self.strategic_stockpile(pid, resource);
                stockpile_cache[slot] = v;
                v
            } else {
                self.strategic_stockpile(pid, resource)
            }
        };

        if !host_menu {
            if let Some(unit_purchase_ctx) = unit_purchase_ctx.as_ref() {
                let land_combat_slot_open = unit_purchase_ctx.land_combat_slot_open;
                for entry in &prefilter.units {
                    let unit = entry.unit;
                    let spec = entry.spec;
                    let can_gold = entry.can_gold;
                    let can_faith = entry.can_faith;
                    let is_nihang = entry.is_nihang;
                    let special_faith = entry.special_faith;
                    let mut verified_unit_producible = false;
                    if !is_nihang {
                        if entry.religious && !has_city_religion {
                            continue;
                        }
                        if unit == names.settler && city.pop < 2 {
                            continue;
                        }
                        if entry.is_land_military && !land_combat_slot_open {
                            continue;
                        }
                        if !special_faith {
                            let ok = if prefilter.fast_unit_production_gate && city_owned {
                                let settler_ok = unit != names.settler
                                    || !self.query_memo.policy_reads_on.get()
                                    || self.policy_effect(pid, names.no_settling) <= 0.0;
                                let sea_ok = !entry.is_sea
                                    || *coastal_cache
                                        .get_or_insert_with(|| self.city_is_coastal(city));
                                let building_ok =
                                    spec.requires_building.is_none_or(has_built_family);
                                let district_ok =
                                    entry.req_district_family.is_none_or(has_district_family);
                                settler_ok
                                    && sea_ok
                                    && building_ok
                                    && district_ok
                                    && spec.requires_resource.is_none_or(|resource| {
                                        let item = Item::Unit { unit };
                                        let resource_cost = self.unit_resource_cost(cid, &item);
                                        resource_cost <= 0.0
                                            || (!city.strategic_resource_commitments.is_empty()
                                                && self.unit_resource_is_committed(cid, &item))
                                            || stockpile_fast(resource) + f64::EPSILON
                                                >= resource_cost
                                    })
                            } else {
                                self.can_produce(pid, cid, &Item::Unit { unit })
                            };
                            if !ok {
                                continue;
                            }
                            verified_unit_producible = true;
                        }
                    }
                    let is_sea = entry.is_sea;
                    let allow_formations = !special_faith
                        && !is_nihang
                        && spec.can_formations
                        && !entry.is_air
                        && (entry.is_land_military || (is_sea && spec.class == "military"))
                        && if is_sea {
                            formations_sea
                        } else {
                            formations_land
                        };
                    let max_formation = if allow_formations { 2 } else { 0 };
                    for formation in 0..=max_formation {
                        if formation > 0 && !prefilter.formation_unlocked(is_sea, formation) {
                            continue;
                        }
                        if can_gold && (formation == 0 || !special_faith) {
                            let cost = if cache_unit_prices {
                                crate::game::remembered(
                                    &self.query_memo.purchase_price,
                                    (pid, cid, unit, formation, true),
                                    || {
                                        self.unit_purchase_cost_for_formation_with_ctx(
                                            pid,
                                            cid,
                                            city,
                                            unit,
                                            spec,
                                            formation,
                                            "gold",
                                            verified_unit_producible,
                                            entry.has_mod_discount,
                                            unit_purchase_ctx,
                                        )
                                    },
                                )
                            } else {
                                self.unit_purchase_cost_for_formation_with_ctx(
                                    pid,
                                    cid,
                                    city,
                                    unit,
                                    spec,
                                    formation,
                                    "gold",
                                    verified_unit_producible,
                                    entry.has_mod_discount,
                                    unit_purchase_ctx,
                                )
                            };
                            if cost.is_some_and(|cost| p.gold + f64::EPSILON >= cost) {
                                purchases.push(Action::Buy {
                                    city: cid,
                                    unit,
                                    formation,
                                    currency: "gold".to_string(),
                                });
                            }
                        }
                        if can_faith {
                            let cost = if cache_unit_prices {
                                crate::game::remembered(
                                    &self.query_memo.purchase_price,
                                    (pid, cid, unit, formation, false),
                                    || {
                                        self.unit_purchase_cost_for_formation_with_ctx(
                                            pid,
                                            cid,
                                            city,
                                            unit,
                                            spec,
                                            formation,
                                            "faith",
                                            verified_unit_producible,
                                            entry.has_mod_discount,
                                            unit_purchase_ctx,
                                        )
                                    },
                                )
                            } else {
                                self.unit_purchase_cost_for_formation_with_ctx(
                                    pid,
                                    cid,
                                    city,
                                    unit,
                                    spec,
                                    formation,
                                    "faith",
                                    verified_unit_producible,
                                    entry.has_mod_discount,
                                    unit_purchase_ctx,
                                )
                            };
                            if cost.is_some_and(|cost| p.faith + f64::EPSILON >= cost) {
                                purchases.push(Action::Buy {
                                    city: cid,
                                    unit,
                                    formation,
                                    currency: "faith".to_string(),
                                });
                            }
                        }
                    }
                }
            }
        } else {
            let unit_purchase_ctx = unit_purchase_ctx
                .as_ref()
                .expect("host menu builds unit purchase ctx");
            self.push_host_menu_unit_purchases(
                pid,
                cid,
                p,
                city,
                names,
                prefilter,
                unit_purchase_ctx,
                cache_unit_prices,
                has_city_religion,
                city_owned,
                formations_land,
                formations_sea,
                &mut coastal_cache,
                &mut purchases,
            );
        }

        let mut empire = Vec::new();
        if !p.is_minor {
            if host_menu || has_city_religion {
                let ctx = unit_purchase_ctx
                    .as_ref()
                    .expect("religious purchase menu builds unit purchase ctx");
                for unit in [
                    names.missionary,
                    names.apostle,
                    names.guru,
                    names.inquisitor,
                ] {
                    if !host_menu && unit == names.inquisitor && !prefilter.has_inquisition {
                        continue;
                    }
                    let Some(spec) = self.rules.units.get_interned(unit) else {
                        continue;
                    };
                    let cost = if cache_unit_prices {
                        crate::game::remembered(
                            &self.query_memo.purchase_price,
                            (pid, cid, unit, 0u8, false),
                            || {
                                self.unit_purchase_cost_for_formation_with_ctx(
                                    pid, cid, city, unit, spec, 0, "faith", false, true, ctx,
                                )
                            },
                        )
                    } else {
                        self.unit_purchase_cost_for_formation_with_ctx(
                            pid, cid, city, unit, spec, 0, "faith", false, true, ctx,
                        )
                    };
                    if cost.is_some_and(|cost| p.faith + f64::EPSILON >= cost) {
                        empire.push(Action::Buy {
                            city: cid,
                            unit,
                            formation: 0,
                            currency: "faith".to_string(),
                        });
                    }
                }
            }
            if host_menu || !prefilter.faith_buildings.is_empty() {
                self.push_faith_building_purchases_with(
                    pid,
                    cid,
                    host_menu,
                    prefilter.faith_buys_beyond_belief,
                    Some(prefilter.faith_buildings),
                    city_district_families,
                    &mut empire,
                );
            }
        }
        if !prefilter.blocked_purchases_empty {
            purchases.retain(|action| !self.purchase_action_is_blocked(action));
            empire.retain(|action| !self.purchase_action_is_blocked(action));
        }
        (purchases, empire)
    }

    /// Narrow the catalogue once per city. The original quote still decides
    /// eligibility, prerequisites and price in both action menus.
    fn push_faith_building_purchases(&self, pid: usize, cid: u32, acts: &mut Vec<Action>) {
        let host_menu =
            !self.host_purchasable.is_empty() && self.host_purchasable.contains_key(&cid);
        let faith_buys_beyond_belief = self.grants_city_state_unique_bonus(pid, "Valletta")
            || self.buys_commercial_buildings_with_faith(pid);
        let city_district_families: Vec<Name> = self
            .cities
            .get(&cid)
            .map(|city| {
                city.districts
                    .keys()
                    .map(|&district| self.district_family(district))
                    .collect()
            })
            .unwrap_or_default();
        self.push_faith_building_purchases_with(
            pid,
            cid,
            host_menu,
            faith_buys_beyond_belief,
            None,
            &city_district_families,
            acts,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_faith_building_purchases_with(
        &self,
        pid: usize,
        cid: u32,
        host_menu: bool,
        faith_buys_beyond_belief: bool,
        prefiltered: Option<&[FaithBuildingCandidate]>,
        city_district_families: &[Name],
        acts: &mut Vec<Action>,
    ) {
        let names = PurchaseNames::get();
        let Some(city) = self.cities.get(&cid) else {
            return;
        };
        // The host, Valletta and Mali can offer buildings without a majority
        // religion. Otherwise only Jesuit Education and Worship can pay.
        let mut founder_beliefs: Option<&[Name]> = None;
        let worship_only = if host_menu || faith_buys_beyond_belief {
            false
        } else {
            let Some(religion) = self.city_religion(city) else {
                return;
            };
            let Some(founder) = self.religion_founder(religion) else {
                return;
            };
            let beliefs = self.players[founder].religion_beliefs.as_slice();
            if beliefs.is_empty() {
                return;
            }
            founder_beliefs = Some(beliefs);
            let jesuit = self
                .rules
                .effect_index
                .beliefs
                .get_key_value(names.faith_purchase_science_culture_buildings)
                .is_some_and(|(&effect_name, ())| {
                    self.founder_belief_effect_named(founder, effect_name) > 0.0
                });
            !jesuit
        };
        let faith = self.players[pid].faith;
        if !host_menu {
            if let Some(candidates) = prefiltered {
                for &(building, req_family, worship_belief) in candidates {
                    if worship_only {
                        let Some(wb) = worship_belief else {
                            continue;
                        };
                        if founder_beliefs.is_some_and(|beliefs| !beliefs.contains(&wb)) {
                            continue;
                        }
                    } else if !faith_buys_beyond_belief {
                        if let Some(wb) = worship_belief {
                            if founder_beliefs.is_some_and(|beliefs| !beliefs.contains(&wb)) {
                                continue;
                            }
                        }
                    }
                    if let Some(family) = req_family {
                        if !city_district_families.contains(&family) {
                            continue;
                        }
                    }
                    if city.buildings.contains(&building) {
                        continue;
                    }
                    if self
                        .building_faith_purchase_cost(pid, cid, &building)
                        .is_some_and(|cost| faith + f64::EPSILON >= cost)
                    {
                        acts.push(Action::BuyBuilding {
                            city: cid,
                            building,
                            currency: "faith".to_string(),
                        });
                    }
                }
                return;
            }
        }
        for (building, spec) in &self.rules.buildings {
            if worship_only && spec.worship_belief.is_none() {
                continue;
            }
            if city.buildings.contains(building) {
                continue;
            }
            if !host_menu {
                if let Some(district) = spec.district {
                    let family = self.district_family(district);
                    if family != names.city_center && !city_district_families.contains(&family) {
                        continue;
                    }
                    if !faith_buys_beyond_belief
                        && spec.worship_belief.is_none()
                        && family != names.campus
                        && family != names.theater_square
                    {
                        continue;
                    }
                } else if !faith_buys_beyond_belief && spec.worship_belief.is_none() {
                    continue;
                }
            }
            if self
                .building_faith_purchase_cost(pid, cid, building)
                .is_some_and(|cost| faith + f64::EPSILON >= cost)
            {
                acts.push(Action::BuyBuilding {
                    city: cid,
                    building: *building,
                    currency: "faith".to_string(),
                });
            }
        }
    }

    /// Purchase-only projection of
    /// `legal_actions_within(PURCHASES | EMPIRE)`, in identical relative
    /// order and under one query-memo scope.
    /// The plots one city may buy, by position: the head of that city's
    /// block of the purchase menu.
    fn push_legal_plot_purchases_with(
        &self,
        pid: usize,
        cid: u32,
        prefilter: &PurchasePrefilter<'_>,
        purchases: &mut Vec<Action>,
    ) {
        if !prefilter.annexes_tiles {
            return;
        }
        let gold = self.players[pid].gold;
        let city = &self.cities[&cid];
        if city.owner != pid {
            return;
        }
        if !prefilter.host_plot_purchases_empty && self.host_plot_purchases.contains_key(&cid) {
            let mut plots = self
                .wdisk(city.pos, 3)
                .into_iter()
                .filter_map(|position| {
                    self.plot_purchase_cost(pid, cid, position)
                        .filter(|cost| gold + f64::EPSILON >= *cost)
                        .map(|cost| (position, cost))
                })
                .collect::<Vec<_>>();
            plots.sort_unstable_by_key_shared(|(position, _)| *position);
            for (pos, cost) in plots {
                purchases.push(Action::BuyPlot {
                    city: cid,
                    pos,
                    cost,
                });
            }
            return;
        }
        if gold + f64::EPSILON < prefilter.plot_r12_cost {
            return;
        }
        let max_ring = if gold + f64::EPSILON >= prefilter.plot_r3_cost {
            3
        } else {
            2
        };
        let explored = &self.players[pid].explored;
        let tiles = self.map.tiles.values().as_slice();
        let adj = self.map.cached_neighbor_indices();
        let mut plots = Vec::new();
        self.map.for_each_disk(city.pos, max_ring, |position| {
            let Some(idx) = self.map.tiles.index_of(position) else {
                return;
            };
            let tile = &tiles[idx];
            if tile.owner_city.is_some() || !explored.contains(&position) {
                return;
            }
            let cost = match self.wdist(city.pos, position) {
                1 | 2 => prefilter.plot_r12_cost,
                3 => prefilter.plot_r3_cost,
                _ => return,
            };
            if gold + f64::EPSILON < cost {
                return;
            }
            let fallback_nbrs;
            let nbr_slice = match adj {
                Some(a) => a[idx].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(idx);
                    fallback_nbrs.as_slice()
                }
            };
            if nbr_slice
                .iter()
                .any(|&n| tiles[n as usize].owner_city == Some(cid))
            {
                plots.push((position, cost));
            }
        });
        plots.sort_unstable_by_key_shared(|(position, _)| *position);
        for (pos, cost) in plots {
            purchases.push(Action::BuyPlot {
                city: cid,
                pos,
                cost,
            });
        }
    }

    /// The plots on [`Self::legal_purchase_actions`], in the order it lists
    /// them, without the rest of the menu.
    ///
    /// A caller that shops only for land was listing every unit, building
    /// and district every city could buy, each with a `can_produce` and a
    /// price, to keep the plots and drop the rest. The plots are the head of
    /// each city's block and no other block holds one, so walking the cities
    /// in the menu's order and taking only that head gives the same plots in
    /// the same order.
    pub(crate) fn legal_plot_purchases(&self, pid: usize) -> Vec<Action> {
        let _memo = self.query_memo();
        let prefilter = self.purchase_prefilter(pid);
        if !prefilter.annexes_tiles {
            return Vec::new();
        }
        let mut plots = Vec::new();
        for cid in self.purchase_action_city_ids(pid) {
            self.push_legal_plot_purchases_with(pid, cid, &prefilter, &mut plots);
        }
        plots
    }

    pub(crate) fn legal_purchase_actions(&self, pid: usize) -> Vec<Action> {
        let city_ids = self.purchase_action_city_ids(pid);
        if city_ids.is_empty() {
            return Vec::new();
        }
        let memo = self.query_memo();
        let prefilter = self.purchase_prefilter(pid);
        // A price memo has useful hits only when a caller already holds the
        // read-only scope around this menu. Otherwise each ordinary quote is
        // unique to this one enumeration, and the BTreeMap key plus insertion
        // is pure overhead.
        let cache_unit_prices = !memo.outermost;
        let mut actions = Vec::new();
        let mut empire_actions = Vec::new();
        for cid in city_ids {
            let (mut purchases, mut empire) = self.legal_purchase_actions_for_city_with_price_memo(
                pid,
                cid,
                cache_unit_prices,
                &prefilter,
            );
            actions.append(&mut purchases);
            empire_actions.append(&mut empire);
        }
        actions.append(&mut empire_actions);
        actions
    }

    /// Every action `pid` could legally take right now.
    pub fn legal_actions(&self, pid: usize) -> Vec<Action> {
        self.legal_actions_within(pid, ActionFamilies::ALL)
    }

    /// `legal_actions`, skipping the enumeration of families the caller does
    /// not need.
    ///
    /// The named families let a caller avoid unrelated work: an agent looking
    /// for purchases no longer also walks every unit, prices every upgrade,
    /// builds live visibility, or values every diplomatic offer. `EndTurn` is
    /// retained for every non-capture query; all other returned actions belong
    /// to a requested family. See [`ActionFamilies`] for the mapping.
    pub fn legal_actions_within(&self, pid: usize, families: ActionFamilies) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            return vec![];
        }
        // Enumerating what a civilization may do asks the same questions of
        // the same cities many times over — what each produces, what each is
        // worth, how content each is. One memo scope over the whole
        // enumeration answers each of them once.
        let _memo = self.query_memo();
        let capture_actions = self.pending_city_capture_actions(pid);
        if !capture_actions.is_empty() {
            return capture_actions;
        }
        // A battlefield is decided by the fighting. The empire game around
        // a war — governments and policies, governors, religion, Great
        // People, envoys and trade routes, deals, the ballots of a Congress
        // that never convenes here, declarations against a rival the arena
        // already has at war — is never put to a seat on an arena, so a
        // player there is asked for orders and nothing else. Research and
        // civics are handled below: the arena picks its own research
        // (`arena_auto_research`) and pays no Culture at all.
        let families = if self.is_arena() {
            families.without(ActionFamilies::OFF_THE_BATTLEFIELD)
        } else {
            families
        };
        let p = &self.players[pid];
        let want_core = families.has(ActionFamilies::CORE);
        let want_units = families.has(ActionFamilies::UNITS);
        let mut acts = if want_core {
            self.legal_unit_upgrade_actions(pid)
        } else {
            Vec::new()
        };
        let needs_visibility = want_core || want_units;
        let current_visibility = if needs_visibility {
            self.player_vision_frame(pid)
        } else {
            Arc::new(TileBits::default())
        };
        let visibility_viewers = if needs_visibility {
            self.visibility_viewers(pid)
        } else {
            BTreeSet::new()
        };
        if want_core {
            for spy_id in self
                .spies
                .values()
                .filter(|spy| spy.owner == pid)
                .map(|spy| spy.id)
            {
                acts.extend(self.legal_spy_actions(pid, spy_id));
            }
        }
        let unit_order_ids = if want_units {
            self.player_unit_ids(pid)
        } else {
            Vec::new()
        };
        self.push_unit_order_actions(
            pid,
            p,
            unit_order_ids,
            &current_visibility,
            &visibility_viewers,
            &mut acts,
        );
        if families.has(ActionFamilies::CORPORATIONS) && self.game_mode("monopolies") {
            for city in self.cities.values().filter(|city| city.owner == pid) {
                for position in &city.owned_tiles {
                    if self.can_found_corporation(pid, *position) {
                        acts.push(Action::FoundCorporation { pos: *position });
                    }
                }
            }
        }
        if families.has(ActionFamilies::PRODUCTS) && self.game_mode("monopolies") {
            for city in self.cities.values().filter(|city| city.owner == pid) {
                for product in &city.products {
                    for target in self.cities.values().filter(|target| {
                        target.owner == pid
                            && target.id != city.id
                            && target.products.len() < self.product_capacity(target)
                    }) {
                        acts.push(Action::MoveProduct {
                            from: city.id,
                            to: target.id,
                            product: Name::new(product),
                        });
                    }
                }
            }
        }
        if families.has(ActionFamilies::FORMATIONS) {
            let owned_units = self.player_unit_ids(pid);
            // Releasing an escort belongs with the action that forms it.  In
            // particular, callers that ask only for FORMATIONS must be able
            // to both create and dissolve an escort formation.
            for &uid in &owned_units {
                if self.units[&uid].linked_to.is_some()
                    && !self.noncombat_action_blocked_by_zoc(uid)
                {
                    acts.push(Action::UnlinkUnits { unit: uid });
                }
            }
            for (index, &uid) in owned_units.iter().enumerate() {
                let u1 = &self.units[&uid];
                if u1.linked_to.is_some() {
                    continue;
                }
                let u1_can_combine = u1.moves_left > 0.0 && u1.levied_from.is_none();
                for &other in &owned_units[index + 1..] {
                    let u2 = &self.units[&other];
                    if u2.linked_to.is_some() {
                        continue;
                    }
                    if u1_can_combine
                        && u1.kind == u2.kind
                        && u2.moves_left > 0.0
                        && u2.levied_from.is_none()
                        && self.can_combine_units(pid, uid, other).is_some()
                    {
                        acts.push(Action::CombineUnits {
                            unit: uid,
                            with: other,
                        });
                    }
                    if u1.pos == u2.pos && self.can_link_units(pid, uid, other) {
                        let uid_military = self.rules.units[u1.kind].class == "military";
                        let (unit, with) = if uid_military {
                            (uid, other)
                        } else {
                            (other, uid)
                        };
                        acts.push(Action::LinkUnits { unit, with });
                    }
                }
            }
        }
        let want_purchases = families.has(ActionFamilies::PURCHASES);
        let purchasable_units: Vec<Name> = if want_purchases {
            self.rules.units.keys().cloned().collect()
        } else {
            Vec::new()
        };
        let purchase_city_ids = if want_purchases {
            self.player_city_ids(pid)
        } else {
            Vec::new()
        };
        self.push_city_purchase_actions(pid, p, purchase_city_ids, purchasable_units, &mut acts);
        if want_core {
            self.push_core_actions(pid, p, &current_visibility, &visibility_viewers, &mut acts);
        }
        if families.has(ActionFamilies::EMPIRE) && !p.is_minor {
            self.push_empire_actions(pid, p, &mut acts);
        }
        if families.has(ActionFamilies::DEALS) && !p.is_minor && !p.is_barbarian {
            self.push_deal_actions(pid, &mut acts);
        }
        if families.has(ActionFamilies::DIPLOMACY) && !p.is_barbarian {
            self.push_diplomacy_actions(pid, p, &mut acts);
        }
        acts.push(Action::EndTurn);
        if !self.blocked_purchases.is_empty()
            && (families.has(ActionFamilies::PURCHASES) || families.has(ActionFamilies::EMPIRE))
        {
            acts.retain(|action| !self.purchase_action_is_blocked(action));
        }
        acts
    }

    /// The orders each of `pid`'s units could take this turn.
    fn push_unit_order_actions(
        &self,
        pid: usize,
        p: &Player,
        unit_order_ids: Vec<u32>,
        current_visibility: &Arc<TileBits>,
        visibility_viewers: &BTreeSet<usize>,
        acts: &mut Vec<Action>,
    ) {
        for uid in unit_order_ids {
            let u = &self.units[&uid];
            let spec = &self.rules.units[u.kind];
            let embarked = self.is_embarked(u);
            if self.noncombat_action_blocked_by_zoc(uid) {
                continue;
            }
            for promotion in self.available_promotions(uid) {
                acts.push(Action::Promote {
                    unit: uid,
                    promotion: Name::new(&promotion),
                });
            }
            if spec.domain.as_deref() == Some("air") {
                if u.moves_left > 0.0 {
                    let range = self.unit_attack_range(uid);
                    let origin = self.air_operation_origin(uid);
                    for target in self.wdisk(origin, range) {
                        if target != origin
                            && u.attacks_left > 0
                            && !self.strike_blocked(uid, target)
                            && self.enemy_air_strike_target_at(pid, target)
                            && self.combat_target_visible_at(
                                pid,
                                target,
                                current_visibility,
                                visibility_viewers,
                            )
                        {
                            acts.push(Action::AirStrike { unit: uid, target });
                        }
                        if target != origin
                            && spec.promotion_class == "air_bomber"
                            && u.attacks_left > 0
                            && !self.strike_blocked(uid, target)
                            && (u.hp >= 50
                                || self
                                    .promotion_effect(u, crate::name!("air_pillage_at_low_health"))
                                    > 0.0)
                            && self.sees(current_visibility, target)
                            && self.air_pillageable_at(pid, target)
                        {
                            acts.push(Action::AirPillage { unit: uid, target });
                        }
                        if target != origin
                            && u.attacks_left > 0
                            && self.unit_has_priority_target(u)
                            && self.priority_support_target_at(pid, target).is_some()
                            && self.combat_target_visible_at(
                                pid,
                                target,
                                current_visibility,
                                visibility_viewers,
                            )
                        {
                            acts.push(Action::PriorityTarget { unit: uid, target });
                        }
                    }
                    for base in self.wdisk(u.pos, self.air_rebase_range(uid)) {
                        if base != u.pos && self.can_air_base_at(pid, base, Some(uid)) {
                            acts.push(Action::AirRebase {
                                unit: uid,
                                to: base,
                            });
                        }
                    }
                    if !spec.siege && u.attacks_left > 0 {
                        for to in self.wdisk(u.pos, spec.moves.floor() as i32) {
                            if self.can_air_patrol_at(pid, to) {
                                acts.push(Action::AirPatrol { unit: uid, to });
                            }
                        }
                    }
                }
                continue;
            }
            if u.moves_left > 0.0 {
                for n in self.nbrs(u.pos) {
                    if self.can_move(uid, n) {
                        acts.push(Action::Move { unit: uid, to: n });
                    }
                }
                for destination in self.airlift_destinations(pid, uid) {
                    acts.push(Action::Move {
                        unit: uid,
                        to: destination,
                    });
                }
                if spec.class == "military" {
                    if !embarked
                        && spec.has_ranged_attack()
                        && u.attacks_left > 0
                        && (!spec.siege || !u.moved || self.siege_may_attack_after_moving(u))
                        && !self.shooter_stacked_in_city(uid)
                    {
                        let range = self.unit_attack_range(uid);
                        for pos in self.wdisk(u.pos, range) {
                            if pos == u.pos || !self.map.tiles.contains_key(&pos) {
                                continue;
                            }
                            if self.enemy_ranged_target_at(pid, pos)
                                && self.combat_target_visible_at(
                                    pid,
                                    pos,
                                    current_visibility,
                                    visibility_viewers,
                                )
                                && self.unit_has_line_of_sight(uid, pos)
                                && !self.strike_blocked(uid, pos)
                            {
                                acts.push(Action::Ranged {
                                    unit: uid,
                                    target: pos,
                                });
                            }
                            if self.unit_has_priority_target(u)
                                && self.priority_support_target_at(pid, pos).is_some()
                                && self.combat_target_visible_at(
                                    pid,
                                    pos,
                                    current_visibility,
                                    visibility_viewers,
                                )
                                && self.unit_has_line_of_sight(uid, pos)
                            {
                                acts.push(Action::PriorityTarget {
                                    unit: uid,
                                    target: pos,
                                });
                            }
                        }
                    }
                    if spec.is_melee_capable() && u.attacks_left > 0 {
                        for pos in self.nbrs(u.pos) {
                            if self.melee_order_is_legal(pid, uid, pos) {
                                acts.push(Action::Attack {
                                    unit: uid,
                                    target: pos,
                                });
                            }
                        }
                    }
                }
            }
            // Founding needs movement left too; see `do_found_city`.
            if u.kind == "settler" && !p.is_minor && u.moves_left > 0.0 && self.can_found_city(uid)
            {
                acts.push(Action::FoundCity { unit: uid });
            }
            // ⚠ MOVEMENT IS REQUIRED TO BUILD, AND BUILDING SPENDS ALL OF IT.
            //
            // Civilization VI refuses `BUILD_IMPROVEMENT` from a unit with no
            // movement left, and completing one zeroes the unit's movement. So a
            // builder that has already improved a tile this turn cannot improve
            // another, and CIVVIS was proposing exactly that.
            //
            // Measured on live run `civvis-20260804T091315Z`: **all 19
            // `improve_refused` events** in the game had the right improvement for
            // the terrain, on a tile we owned, with the enabling tech researched,
            // with build charges remaining, and with the builder standing on the
            // target — and every one had `moves=0` after spending a charge that
            // same turn. Nothing else distinguished them.
            //
            // The project branch four lines below already required `moves_left`;
            // this one did not, which is what made the omission visible.
            if (u.kind == "builder" || !spec.builds.is_empty())
                && u.charges > 0
                && u.moves_left > 0.0
            {
                for imp in self.valid_improvements(pid, u.pos) {
                    if (u.kind == "builder" && !self.rules.improvements[&imp].builder_buildable)
                        || (u.kind != "builder" && !spec.builds.contains(&imp))
                    {
                        continue;
                    }
                    acts.push(Action::Improve {
                        unit: uid,
                        improvement: Name::new(&imp),
                    });
                }
                if u.kind == "builder" {
                    for operation in self.builder_operations(pid, u.pos) {
                        acts.push(Action::Improve {
                            unit: uid,
                            improvement: Name::new(&operation),
                        });
                    }
                }
            }
            if u.kind == "builder" && u.charges > 0 && u.moves_left > 0.0 {
                for city in self.player_city_ids(pid) {
                    if self.can_contribute_project(pid, uid, city) {
                        acts.push(Action::ContributeProject { unit: uid, city });
                    }
                }
            }
            if (u.kind == "military_engineer"
                || (u.kind == "builder" && self.owns_civ_unique(pid, "Aztec")))
                && u.charges > 0
                && u.moves_left > 0.0
            {
                for city in self.player_city_ids(pid) {
                    if self.can_contribute_district(pid, uid, city) {
                        acts.push(Action::ContributeDistrict { unit: uid, city });
                    }
                }
            }
            if self.can_build_railroad(pid, uid) {
                acts.push(Action::BuildRailroad { unit: uid });
            }
            if self.rock_concert_tourism(pid, uid).is_some() {
                acts.push(Action::PerformConcert { unit: uid });
            }
            if self.can_repair_improvement(pid, uid) {
                acts.push(Action::RepairImprovement { unit: uid });
            }
            if self.can_clear_contamination(pid, uid) {
                acts.push(Action::ClearContamination { unit: uid });
            }
            if self.can_unit_pillage(pid, u) {
                acts.push(Action::Pillage { unit: uid });
            }
            if self.can_coastal_raid(pid, u) && u.moves_left > 0.0 {
                for target in self.nbrs(u.pos) {
                    if self.pillageable_at(pid, target) {
                        acts.push(Action::CoastalRaid { unit: uid, target });
                    }
                }
            }
            if spec.religious_spread > 0.0 && u.charges > 0 && u.moves_left > 0.0 {
                let near_city = self.city_at(u.pos).is_some()
                    || self
                        .nbrs(u.pos)
                        .iter()
                        .any(|position| self.city_at(*position).is_some());
                if near_city {
                    acts.push(Action::Spread { unit: uid });
                }
            }
            if spec.class == "military" && !embarked && u.moves_left > 0.0 {
                for target_unit in self.unit_ids_at(u.pos) {
                    let target = &self.units[target_unit];
                    if target.owner != pid
                        && self.rules.units[target.kind].class == "religious"
                        && (self.is_at_war(pid, target.owner)
                            || target.religion.as_deref().is_some_and(|religion| {
                                self.congress_effect_active("world_religion", "B", religion)
                            }))
                    {
                        acts.push(Action::CondemnHeretic {
                            unit: uid,
                            target_unit: *target_unit,
                        });
                    }
                }
            }
            self.push_religious_special_actions(pid, p, uid, u, acts);
            if u.kind == "apostle"
                && u.moves_left > 0.0
                && u.charges > 0
                && self.promotion_effect(u, crate::name!("convert_barbarians")) > 0.0
                && self.barb_pid.is_some_and(|barbarian| {
                    self.wdisk(u.pos, 1)
                        .into_iter()
                        .flat_map(|position| self.unit_ids_at(position))
                        .any(|other| self.units[other].owner == barbarian)
                })
            {
                acts.push(Action::ConvertBarbarians { unit: uid });
            }
        }
    }

    /// What each of `pid`'s cities could buy: plots, producible items, the
    /// districts a governor opens to Gold or Faith, and units.
    fn push_city_purchase_actions(
        &self,
        pid: usize,
        p: &Player,
        purchase_city_ids: Vec<u32>,
        purchasable_units: Vec<Name>,
        acts: &mut Vec<Action>,
    ) {
        if purchase_city_ids.is_empty() {
            return;
        }
        let prefilter = self.purchase_prefilter(pid);
        for cid in purchase_city_ids {
            self.push_legal_plot_purchases_with(pid, cid, &prefilter, acts);
            let producible = self.producible_items(pid, cid);
            for item in &producible {
                acts.push(Action::Produce {
                    city: cid,
                    item: item.clone(),
                });
                if let Item::Building { building } = item {
                    if self
                        .building_gold_purchase_cost(pid, cid, building)
                        .is_some_and(|cost| p.gold + f64::EPSILON >= cost)
                        && !self.purchase_is_blocked(cid, item)
                    {
                        acts.push(Action::BuyBuilding {
                            city: cid,
                            building: *building,
                            currency: "gold".to_string(),
                        });
                    }
                }
            }
            let faith_districts =
                self.governor_effect(pid, cid, crate::name!("faith_purchase_districts")) > 0.0;
            let gold_districts =
                self.governor_effect(pid, cid, crate::name!("gold_purchase_districts")) > 0.0;
            if faith_districts || gold_districts {
                for item in &producible {
                    if let Item::District { district, pos } = item {
                        if self.map.tiles[pos].district_foundation.is_some() {
                            continue;
                        }
                        if self.purchase_is_blocked(cid, item) {
                            continue;
                        }
                        let modelled = self
                            .game_speed
                            .scale(self.district_cost_for_placement(pid, district, true))
                            * 4.0;
                        // The host's purchase menu prices a district too, when present.
                        let priced =
                            |currency: &str| match self.host_purchase_price(cid, item, currency) {
                                Some(host) => host,
                                None => Some(modelled),
                            };
                        if faith_districts
                            && priced("faith").is_some_and(|cost| p.faith + f64::EPSILON >= cost)
                        {
                            acts.push(Action::BuyDistrict {
                                city: cid,
                                district: *district,
                                pos: *pos,
                                currency: "faith".to_string(),
                            });
                        }
                        if gold_districts
                            && priced("gold").is_some_and(|cost| p.gold + f64::EPSILON >= cost)
                        {
                            acts.push(Action::BuyDistrict {
                                city: cid,
                                district: *district,
                                pos: *pos,
                                currency: "gold".to_string(),
                            });
                        }
                    }
                }
            }
            for unit in &purchasable_units {
                for formation in 0..=2 {
                    let item = if formation == 0 {
                        Item::Unit { unit: *unit }
                    } else {
                        Item::Formation {
                            unit: *unit,
                            formation,
                        }
                    };
                    if self.purchase_is_blocked(cid, &item) {
                        continue;
                    }
                    for (currency, bank) in [("gold", p.gold), ("faith", p.faith)] {
                        if self
                            .unit_purchase_cost_for_formation(pid, cid, unit, formation, currency)
                            .is_some_and(|cost| bank + f64::EPSILON >= cost)
                        {
                            acts.push(Action::Buy {
                                city: cid,
                                unit: *unit,
                                formation,
                                currency: currency.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    /// The rest of `CORE`: city-state actions, the research and civic choices,
    /// and what `pid`'s units and cities can do besides move.
    fn push_core_actions(
        &self,
        pid: usize,
        p: &Player,
        current_visibility: &Arc<TileBits>,
        visibility_viewers: &BTreeSet<usize>,
        acts: &mut Vec<Action>,
    ) {
        for city_state in self.players.iter().filter(|player| {
            player.is_minor
                && !player.is_barbarian
                && player.alive
                && self.suzerain_of(player.id) == Some(pid)
        }) {
            if self
                .levy_cost(pid, city_state.id)
                .is_some_and(|cost| p.gold >= cost)
            {
                acts.push(Action::LevyMilitary {
                    player: city_state.id,
                });
            }
        }
        if p.research.is_none() && !self.is_arena() {
            for t in self.available_techs(pid) {
                acts.push(Action::Research {
                    tech: Name::new(&t),
                });
            }
        }
        if p.civic.is_none() && !self.is_arena() {
            for c in self.available_civics(pid) {
                acts.push(Action::Civic {
                    civic: Name::new(&c),
                });
            }
        }
        for uid in self.player_unit_ids(pid) {
            let u = self.units[&uid].clone();
            if self.unit_can_fortify(&u) && u.moves_left > 0.0 && !u.fortified {
                acts.push(Action::Fortify { unit: uid });
            }
        }
        for cid in self.player_city_ids(pid) {
            if self.city_can_strike(&self.cities[&cid]) {
                let cpos = self.cities[&cid].pos;
                for pos in self.wdisk(cpos, 2) {
                    if !self.map.tiles.contains_key(&pos) {
                        continue;
                    }
                    // See `peaceful_foreign_unit_at`: a city strike is a
                    // plot order too, and the host picks its defender.
                    let hit = !self.peaceful_foreign_unit_at(pid, pos)
                        && self.unit_ids_at(pos).iter().any(|oid| {
                            let o = &self.units[oid];
                            o.owner != pid
                                && self.is_at_war(pid, o.owner)
                                && self.rules.units[o.kind].class == "military"
                        });
                    if hit
                        && self.city_at(pos).is_none()
                        && self.defending_district_at(pos).is_none()
                        && self.combat_target_visible_at(
                            pid,
                            pos,
                            current_visibility,
                            visibility_viewers,
                        )
                        && self.has_line_of_sight(cpos, pos, true)
                    {
                        acts.push(Action::CityStrike {
                            city: cid,
                            target: pos,
                        });
                    }
                }
            }
            let city = &self.cities[&cid];
            for district in self.defending_districts(city) {
                if !self.defending_district_can_strike(city, &district) {
                    continue;
                }
                let source = district.pos;
                for pos in self.wdisk(source, 2) {
                    // See `peaceful_foreign_unit_at`: same plot order, same
                    // host-chosen defender, same surprise war.
                    let hit = !self.peaceful_foreign_unit_at(pid, pos)
                        && self.unit_ids_at(pos).iter().any(|id| {
                            let other = &self.units[id];
                            other.owner != pid
                                && self.is_at_war(pid, other.owner)
                                && self.rules.units[other.kind].class == "military"
                        });
                    if hit
                        && self.city_at(pos).is_none()
                        && self.defending_district_at(pos).is_none()
                        && self.combat_target_visible_at(
                            pid,
                            pos,
                            current_visibility,
                            visibility_viewers,
                        )
                        && self.has_line_of_sight(source, pos, true)
                    {
                        acts.push(self.defending_district_strike_action(cid, &district, pos));
                    }
                }
            }
        }
    }

    /// Empire-wide choices: government and policies, trade routes, Envoys,
    /// nuclear strikes, the Moon, Great People, governors and the rest of
    /// `EMPIRE`.
    fn push_empire_actions(&self, pid: usize, p: &Player, acts: &mut Vec<Action>) {
        for (g, spec) in &self.rules.governments {
            let ok = spec
                .civic
                .as_ref()
                .map(|c| p.civics.contains(c))
                .unwrap_or(true);
            // A second change has to wait out the Anarchy the first one
            // caused.
            if ok && p.government.as_deref() != Some(g.as_str()) && p.anarchy_turns == 0 {
                acts.push(Action::Government {
                    government: Name::new(g),
                });
            }
        }
        if !self.host_policy_change_blocked(pid) {
            for card in self.available_policies(pid) {
                let mut next = p.policies.clone();
                next.insert(Name::new(&card));
                if self.policies_fit(pid, &next) {
                    acts.push(Action::SlotPolicy {
                        policy: Name::new(&card),
                    });
                }
            }
            for card in &p.policies {
                acts.push(Action::UnslotPolicy {
                    policy: Name::new(card),
                });
            }
        }
        // An idle Trader may change its origin city with no route slot free.
        for uid in self.player_unit_ids(pid) {
            if self.units[&uid].kind != "trader" {
                continue;
            }
            for city in self.player_city_ids(pid) {
                if self.can_transfer_trader(pid, uid, city) {
                    acts.push(Action::TransferTrader { unit: uid, city });
                }
            }
        }
        if self.active_routes(pid) < self.trade_capacity(pid) {
            for uid in self.player_unit_ids(pid) {
                if self.units[&uid].kind != "trader" {
                    continue;
                }
                let origin = match self.city_at(self.units[&uid].pos) {
                    Some(cid) if self.cities[&cid].owner == pid => cid,
                    _ => continue,
                };
                // Ask the one validator `do_trade_route` will consult,
                // not a looser paraphrase of it. The inline filter here
                // used to skip `blocked_trade_routes` and the World
                // Congress embargo, so run civvis-20260815T081505Z
                // reported "routes=2" in its notes for 54 straight turns
                // while the trader idled — both destinations had been
                // host-refused at t25/t26 and the actual picker rightly
                // proposed nothing. An action this enumeration offers
                // must be one the engine would take.
                for dest in self.cities.keys() {
                    if !self.can_establish_trade_route(pid, origin, *dest) {
                        continue;
                    }
                    acts.push(Action::TradeRoute {
                        unit: uid,
                        city: *dest,
                    });
                }
            }
        }
        if p.envoys_free > 0 {
            for m in &self.players {
                if self.can_send_envoy(pid, m.id) {
                    acts.push(Action::SendEnvoy { player: m.id });
                }
            }
        }
        // Nuclear strikes are enumerated against enemy city centers some
        // platform can reach; arbitrary revealed tiles remain legal through
        // apply.
        for (device_key, thermonuclear, weapon) in [
            ("project_effect:nuclear_devices", false, "nuclear_device"),
            (
                "project_effect:thermonuclear_devices",
                true,
                "thermonuclear_device",
            ),
        ] {
            if p.counters.get(device_key).copied().unwrap_or(0) <= 0 {
                continue;
            }
            let range = self.rules.wmds[weapon].icbm_strike_range;
            // Hoisted once rather than rebuilt per candidate target: a
            // carrier's reach does not depend on which city the order names,
            // and rescanning every unit inside a doubly-nested city loop
            // would put the whole roster in a hot enumeration path.
            let carriers = self.wmd_carriers(pid, thermonuclear);
            let launchers: Vec<(u32, Vec<Pos>)> = self
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .map(|city| {
                    let silos = city
                        .owned_tiles
                        .iter()
                        .copied()
                        .filter(|position| {
                            self.map.tiles.get(position).is_some_and(|tile| {
                                tile.improvement.as_deref() == Some("missile_silo")
                                    && !tile.pillaged
                            })
                        })
                        .collect();
                    (city.id, silos)
                })
                .collect();
            for enemy in self.cities.values() {
                if !self.is_at_war(pid, enemy.owner) || !p.explored.contains(&enemy.pos) {
                    continue;
                }
                let mut offered = false;
                for (launch, silos) in &launchers {
                    if silos
                        .iter()
                        .any(|position| self.wdist(*position, enemy.pos) <= range)
                    {
                        offered = true;
                        acts.push(Action::WmdStrike {
                            city: *launch,
                            target: enemy.pos,
                            thermonuclear,
                        });
                    }
                }
                // A carrier in range makes the target reachable whichever city
                // the order names, so offer the shot once rather than per city.
                if !offered
                    && carriers
                        .iter()
                        .any(|(_, from, reach)| self.wdist(*from, enemy.pos) <= *reach)
                {
                    if let Some((launch, _)) = launchers.first() {
                        acts.push(Action::WmdStrike {
                            city: *launch,
                            target: enemy.pos,
                            thermonuclear,
                        });
                    }
                }
            }
        }
        // The Moon, when the Modified Future Era put ore on it. Aiming is
        // offered as one order per ore per city center and a strike as one
        // per enemy city center: a driver can land on or hit any tile at
        // all, and the arbitrary ones stay legal through `apply`, but a
        // catalog with every owned hexagon in it several times over is not
        // a decision anybody — person, agent or search — can read.
        if self.mass_drivers(pid) > 0 {
            let ores: Vec<Name> = self
                .moon_ores()
                .into_iter()
                .filter(|ore| {
                    self.moon_deposit(ore) >= 1.0 && self.resource_visible_to(pid, ore.as_str())
                })
                .collect();
            if !ores.is_empty() {
                for city in self.cities.values().filter(|city| city.owner == pid) {
                    for ore in &ores {
                        if p.mass_driver_site == Some(city.pos)
                            && p.mass_driver_ore.as_ref() == Some(ore)
                        {
                            continue;
                        }
                        acts.push(Action::AimMassDriver {
                            site: city.pos,
                            ore: *ore,
                        });
                    }
                }
            }
            let armed = p
                .mass_driver_ore
                .is_some_and(|ore| self.strategic_stockpile(pid, ore) >= 1.0);
            if armed && p.mass_driver_shots < self.mass_drivers(pid) {
                for enemy in self.cities.values() {
                    if self.is_at_war(pid, enemy.owner) && p.explored.contains(&enemy.pos) {
                        acts.push(Action::MassDriverStrike { target: enemy.pos });
                    }
                }
            }
        }
        for kind in self.rules.great_people_by_kind.keys() {
            let kind_str = kind.as_str();
            let Some(_) = self.current_great_person(kind_str) else {
                continue;
            };
            if !self.great_person_class_offered_now(pid, kind_str) {
                continue;
            }
            if !self.can_activate_current_great_person(pid, kind_str) {
                continue;
            }
            let points = p.gpp.get(kind_str).copied().unwrap_or(0.0);
            let missing = (self.gp_cost(pid, kind_str) - points).max(0.0);
            if missing <= 0.0 {
                acts.push(Action::RecruitGreatPerson {
                    kind: kind_str.to_string(),
                });
            } else {
                if self
                    .great_person_patronage_price(pid, kind_str, "gold")
                    .is_some_and(|price| p.gold + f64::EPSILON >= price)
                {
                    acts.push(Action::PatronizeGreatPerson {
                        kind: kind_str.to_string(),
                        currency: "gold".to_string(),
                    });
                }
                if self
                    .great_person_patronage_price(pid, kind_str, "faith")
                    .is_some_and(|price| p.faith + f64::EPSILON >= price)
                {
                    acts.push(Action::PatronizeGreatPerson {
                        kind: kind_str.to_string(),
                        currency: "faith".to_string(),
                    });
                }
            }
        }
        if self.game_mode("secret_societies")
            && p.secret_society.is_none()
            && p.civics.contains(&crate::name!("code_of_laws"))
        {
            for society in ["hermetic_order", "owls_of_minerva", "voidsingers"] {
                acts.push(Action::ChooseSecretSociety {
                    society: Name::new(society),
                });
            }
        }
        if !p.is_minor
            && !p.is_barbarian
            && p.pantheon.is_none()
            && p.faith >= self.pantheon_faith_cost()
        {
            for b in self.rules.beliefs.pantheon.keys() {
                if !self
                    .players
                    .iter()
                    .any(|o| o.pantheon.as_deref() == Some(b.as_str()))
                {
                    acts.push(Action::ChoosePantheon { belief: *b });
                }
            }
        }
        if p.prophet_pending && self.religions_founded() < self.max_religions() {
            let taken = |b: &str| {
                self.players
                    .iter()
                    .any(|o| o.religion_beliefs.iter().any(|x| x == b))
            };
            for fo in self.rules.beliefs.follower.keys().filter(|b| !taken(b)) {
                let beliefs = &self.rules.beliefs;
                for fu in beliefs
                    .founder
                    .keys()
                    .chain(beliefs.enhancer.keys())
                    .chain(beliefs.worship.keys())
                    .filter(|b| !taken(b))
                {
                    acts.push(Action::FoundReligion {
                        follower: *fo,
                        founder: *fu,
                    });
                }
            }
        }
        if p.governor_roster.is_empty() && p.governors.len() < self.governor_titles(pid) {
            for cid in self.player_city_ids(pid) {
                if !p.governors.contains(&cid) {
                    acts.push(Action::AssignGovernor { city: cid });
                }
            }
        }
        if p.governor_titles_spent < self.governor_titles(pid) {
            for governor in self.rules.governors.keys() {
                if !p.governor_roster.contains_key(governor) {
                    for city in self.player_city_ids(pid) {
                        if !p
                            .governor_roster
                            .values()
                            .any(|state| state.city == Some(city))
                        {
                            acts.push(Action::AppointGovernor {
                                governor: Name::new(governor),
                                city,
                            });
                        }
                    }
                } else {
                    for promotion in self.available_governor_promotions(pid, governor) {
                        acts.push(Action::PromoteGovernor {
                            governor: Name::new(governor),
                            promotion: Name::new(&promotion),
                        });
                    }
                }
            }
        }
        for (governor, state) in &p.governor_roster {
            for city in self.player_city_ids(pid) {
                if state.city != Some(city)
                    && !p
                        .governor_roster
                        .values()
                        .any(|other| other.city == Some(city))
                {
                    acts.push(Action::ReassignGovernor {
                        governor: Name::new(governor),
                        city,
                    });
                }
            }
        }
        for cid in self.player_city_ids(pid) {
            for unit in ["missionary", "apostle", "guru", "inquisitor"] {
                if self
                    .unit_purchase_cost(pid, cid, unit, "faith")
                    .is_some_and(|cost| p.faith + f64::EPSILON >= cost)
                {
                    acts.push(Action::Buy {
                        city: cid,
                        unit: Name::new(unit),
                        formation: 0,
                        currency: "faith".to_string(),
                    });
                }
            }
            self.push_faith_building_purchases(pid, cid, acts);
        }
    }

    /// Deals to answer or offer, Dedications, and the World Congress.
    fn push_deal_actions(&self, pid: usize, acts: &mut Vec<Action>) {
        for deal in self
            .pending_deals
            .iter()
            .filter(|deal| deal.to == pid && deal.expires >= self.turn)
        {
            // A peace clause is only acceptable while the war it settles
            // is being fought and has run its minimum turns; offering the
            // acceptance anyway would advertise an action that can only
            // fail. Rejecting a dead offer stays available either way.
            let settleable = !deal.peace
                || (self.is_at_war(deal.from, deal.to)
                    && self.peace_available_at(deal.from, deal.to).is_none());
            if settleable {
                acts.push(Action::AcceptDeal { deal: deal.id });
            }
            acts.push(Action::RejectDeal { deal: deal.id });
        }
        for deal in self.quick_deals(pid) {
            acts.push(Action::Trade {
                player: deal.partner,
                offer: Box::new(deal.offer),
                request: Box::new(deal.request),
            });
        }
        for dedication in self.available_dedications(pid) {
            acts.push(Action::ChooseDedication {
                dedication: Name::new(&dedication),
            });
        }
        if let Some(congress) = self
            .congress
            .as_ref()
            .filter(|session| self.turn < session.closes)
        {
            let max_votes = self.congress_affordable_votes(pid);
            for resolution in &congress.resolutions {
                if resolution.ballots.contains_key(&pid) {
                    continue;
                }
                for choice in &resolution.choices {
                    if let Some(proposal) = self.emergency_proposal_for_resolution(&resolution.id) {
                        let (outcome, target) = Self::congress_choice_parts(choice);
                        let allowed = (proposal.eligible.contains(&pid)
                            && ((outcome, target) == ("A", "support")
                                || (outcome, target) == ("B", "oppose")))
                            || (proposal.target == pid && (outcome, target) == ("B", "oppose"));
                        if !allowed {
                            continue;
                        }
                    }
                    acts.push(Action::CongressVote {
                        resolution: Name::new(&resolution.id),
                        choice: choice.clone(),
                        votes: max_votes,
                    });
                }
            }
        }
    }

    /// The diplomatic acts open toward every civilization `pid` has met.
    fn push_diplomacy_actions(&self, pid: usize, p: &Player, acts: &mut Vec<Action>) {
        for o in &self.players {
            // Diplomacy needs a counterpart. Until the two civilizations
            // have met there is no embassy to send a demand to, no peace
            // to sign and nobody to denounce, so none of the acts below
            // exist against an empire this one has never heard of.
            if o.id != pid && o.alive && !o.is_barbarian && self.has_met(pid, o.id) {
                if self.is_at_war(pid, o.id) {
                    // A city-state can be at war only because its
                    // Suzerain is. That derived war must be ended with the
                    // Suzerain, not through an inapplicable bilateral
                    // peace action against the city-state itself.
                    if self.at_war.contains(&pair(pid, o.id))
                        && !self.emergency_war_pair(pid, o.id)
                        && self.peace_available_at(pid, o.id).is_none()
                    {
                        acts.push(Action::MakePeace { player: o.id });
                    }
                } else if !p.is_minor && !o.is_minor {
                    // A peace treaty is binding while it runs: no casus
                    // belli reopens the war before it expires. Emergency
                    // coalition partners are equally bound while they
                    // prosecute their shared objective.
                    let non_aggression = self.peace_treaty_until(pid, o.id).is_some()
                        || self.emergency_coalition_pair(pid, o.id);
                    if !non_aggression
                        && !self.host_blocks_war(pid, o.id)
                        && !self.are_friends(pid, o.id)
                        && !self.are_allied(pid, o.id)
                    {
                        if self.host_war_type_permission(pid, o.id, "surprise_war") != Some(false) {
                            acts.push(Action::DeclareWar { player: o.id });
                        }
                        for casus_belli in [
                            "formal_war",
                            "holy_war",
                            "reconquest_war",
                            "protectorate_war",
                            "liberation_war",
                            "colonial_war",
                            "territorial_war",
                            "golden_age_war",
                            "retribution_war",
                            "ideological_war",
                        ] {
                            if !self.casus_belli_available(pid, o.id, casus_belli) {
                                continue;
                            }
                            acts.push(Action::DeclareWarWithCasusBelli {
                                player: o.id,
                                casus_belli: casus_belli.to_string(),
                            });
                        }
                    }
                    if !self.denounced_active(pid, o.id) && !self.are_friends(pid, o.id) {
                        acts.push(Action::Denounce { player: o.id });
                    }
                    if p.gold + f64::EPSILON >= DELEGATION_GOLD
                        && self.diplomatic_mission_to(pid, o.id).is_none()
                    {
                        acts.push(Action::SendDelegation { player: o.id });
                    }
                    if p.gold + f64::EPSILON >= EMBASSY_GOLD
                        && p.civics.contains(&crate::name!("diplomatic_service"))
                        && !self
                            .diplomatic_mission_to(pid, o.id)
                            .is_some_and(|mission| mission.kind == "embassy")
                    {
                        acts.push(Action::SendEmbassy { player: o.id });
                    }
                    if o.gold > 0.0 && self.demand_available(pid, o.id) {
                        acts.push(Action::DemandGold {
                            player: o.id,
                            gold: o.gold.min(25.0),
                        });
                    }
                    for promise in [
                        "no_settling",
                        "no_conversion",
                        "no_spying",
                        "no_city_state_attack",
                    ] {
                        if self.promise_request_available(pid, o.id, promise) {
                            acts.push(Action::RequestPromise {
                                player: o.id,
                                promise: promise.to_string(),
                            });
                        }
                    }
                    if !self.are_friends(pid, o.id) {
                        acts.push(Action::ProposeDeal {
                            player: o.id,
                            give_gold: 0.0,
                            request_gold: 0.0,
                            open_borders: false,
                            friendship: true,
                            peace: false,
                            alliance: None,
                        });
                    }
                    if p.civics.contains(&crate::name!("civil_service"))
                        && o.civics.contains(&crate::name!("civil_service"))
                        && !self.are_allied(pid, o.id)
                    {
                        for kind in ["research", "cultural", "economic", "military", "religious"] {
                            if kind == "research"
                                && (self.tree_effect(pid, "research_agreements") <= 0.0
                                    || self.tree_effect(o.id, "research_agreements") <= 0.0)
                            {
                                continue;
                            }
                            acts.push(Action::ProposeDeal {
                                player: o.id,
                                give_gold: 0.0,
                                request_gold: 0.0,
                                open_borders: self.tree_effect(pid, "open_borders") > 0.0,
                                friendship: true,
                                peace: false,
                                alliance: Some(kind.to_string()),
                            });
                        }
                    }
                    if self.defensive_pact_available(pid, o.id) {
                        acts.push(Action::ProposeDefensivePact { player: o.id });
                    }
                    for target in self.players.iter().filter(|target| {
                        target.id != pid
                            && target.id != o.id
                            && target.alive
                            && !target.is_minor
                            && !target.is_barbarian
                    }) {
                        if self.joint_war_available(pid, o.id, target.id) {
                            acts.push(Action::ProposeJointWar {
                                player: o.id,
                                target: target.id,
                            });
                        }
                    }
                } else if !p.is_minor
                    && !self.host_blocks_war(pid, o.id)
                    && !self.are_friends(pid, o.id)
                    && !self.are_allied(pid, o.id)
                    && self.peace_treaty_until(pid, o.id).is_none()
                {
                    acts.push(Action::DeclareWar { player: o.id });
                }
            }
        }
    }

    /// Whether the engine will accept `Attack { unit: uid, target }` right
    /// now — `legal_actions_within`'s own melee predicates plus the hostile
    /// target check, exactly as `do_attack` applies them. See
    /// `ranged_order_is_legal` for why a picker asks before proposing; the
    /// same census counted 17 authoritative melee refusals ("unit cannot
    /// attack into that domain", "not enough movement to attack", "no combat
    /// target"), all from the same candidate loop.
    pub(crate) fn melee_order_is_legal(&self, pid: usize, uid: u32, target: Pos) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        self.rules.units[unit.kind].is_melee_capable()
            && (!self.is_embarked(unit)
                || self
                    .map
                    .get(target)
                    .is_some_and(|tile| !self.rules.is_water(tile)))
            && unit.moves_left > 0.0
            && unit.attacks_left > 0
            && self.wdist(unit.pos, target) == 1
            && self.enemy_combat_target_at(pid, target)
            && self.unit_can_melee_target_domain(uid, target)
            && self.can_pay_melee_entry(uid, target)
            && !self.strike_blocked(uid, target)
    }

    pub(crate) fn rock_concert_tourism(&self, pid: usize, uid: u32) -> Option<f64> {
        let unit = self.units.get(&uid)?;
        if unit.owner != pid
            || unit.kind != "rock_band"
            || unit.promotions.is_empty()
            || unit.moves_left <= 0.0
        {
            return None;
        }
        self.rock_concert_venue_details(pid, Some(unit), unit.pos)
            .map(|(tourism, _, _)| {
                // Flower Power: ROCK_BAND_TOURISM_BOMB_VALUE_PEACE +50%.
                tourism
                    * (1.0
                        + self.policy_effect(pid, crate::name!("rock_band_concert_tourism_pct"))
                            / 100.0)
            })
    }

    /// Authoritative Gold/Faith quote for a unit purchase. Action enumeration
    /// and execution share this path, so an AI can see an action made
    /// affordable by Holy Order, Monumentality, a Product, or a generic
    /// per-unit modifier instead of learning about the discount only after it
    /// tries to apply the action.
    pub fn unit_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        unit: &str,
        currency: &str,
    ) -> Option<f64> {
        self.unit_purchase_cost_for_formation(pid, cid, unit, 0, currency)
    }

    /// [`Self::quoted_payment`], except on a quote `viewer` asks for while
    /// it is [`Game::lump_quote_viewer`]: then a payer whose treasury covers
    /// the price rounded up, above the same reserve, pays exactly that lump
    /// and nothing per turn. Otherwise the ordinary quote.
    pub(in crate::game) fn viewer_quoted_payment(
        &self,
        viewer: usize,
        payer: usize,
        price: f64,
    ) -> Option<DealItems> {
        if self.lump_quote_viewer == Some(viewer) && price.is_finite() && price > 0.0 {
            let lump = price.ceil();
            let reserve = (self.players[payer].gold * 0.30).min(40.0);
            if self.players[payer].gold - reserve >= lump {
                return Some(DealItems {
                    gold: lump,
                    ..DealItems::default()
                });
            }
        }
        self.quoted_payment(payer, price)
    }

    pub(in crate::game) fn quoted_payment(&self, payer: usize, price: f64) -> Option<DealItems> {
        if !price.is_finite() || price <= 0.0 {
            return None;
        }
        let reserve = (self.players[payer].gold * 0.30).min(40.0);
        let lump = (self.players[payer].gold - reserve)
            .max(0.0)
            .min(price)
            .floor();
        let remaining = (price - lump).max(0.0);
        let gpt = ((remaining / 25.0) * 10.0).ceil() / 10.0;
        if gpt > self.empire_gold_per_turn(payer).max(0.0) || lump + gpt > self.players[payer].gold
        {
            return None;
        }
        Some(DealItems {
            gold: lump,
            gold_per_turn: gpt,
            ..DealItems::default()
        })
    }

    pub(in crate::game) fn quote_asset_trade(
        &self,
        viewer: usize,
        partner: usize,
        category: &str,
        item: &str,
        direction: &str,
        asset: DealItems,
    ) -> Option<QuickDeal> {
        let (offer, request) = if direction == "sell" {
            let minimum = self.give_items_cost(viewer, partner, &asset);
            let maximum = self.receive_items_value(partner, viewer, &asset);
            if maximum <= minimum + 1.0 {
                return None;
            }
            let payment = self.viewer_quoted_payment(viewer, partner, (minimum + maximum) / 2.0)?;
            (asset, payment)
        } else {
            let minimum = self.give_items_cost(partner, viewer, &asset);
            let maximum = self.receive_items_value(viewer, partner, &asset);
            if maximum <= minimum + 1.0 {
                return None;
            }
            let payment = self.viewer_quoted_payment(viewer, viewer, (minimum + maximum) / 2.0)?;
            (payment, asset)
        };
        let (my_value, partner_value) = self
            .validate_trade(viewer, partner, &offer, &request)
            .ok()?;
        Some(QuickDeal {
            partner,
            category: category.to_string(),
            item: item.to_string(),
            direction: direction.to_string(),
            offer,
            request,
            my_value,
            partner_value,
        })
    }

    /// Gather every AI's acceptable resource, Great Work, Favor, and Open
    /// Borders quote and sort it by benefit to the requesting player,
    /// matching Quick Deals' compare-all-counterparties workflow.
    pub fn quick_deals(&self, viewer: usize) -> Vec<QuickDeal> {
        if viewer >= self.players.len() || !self.players[viewer].alive {
            return Vec::new();
        }
        let partners: Vec<usize> = self
            .players
            .iter()
            .filter(|player| {
                player.id != viewer
                    && player.alive
                    && !player.is_minor
                    && !player.is_barbarian
                    // There is nobody to negotiate with until the two
                    // civilizations have found each other.
                    && self.has_met(viewer, player.id)
                    && !self.is_at_war(viewer, player.id)
            })
            .map(|player| player.id)
            .collect();
        if partners.is_empty() {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let resources: Vec<(Name, &crate::rules::ResourceSpec)> = self
            .rules
            .resources
            .iter()
            .filter(|(_, spec)| {
                matches!(spec.class.as_str(), "luxury" | "strategic")
                    && self.unlocked(viewer, &spec.tech, &spec.civic)
            })
            .map(|(name, spec)| (*name, spec))
            .collect();
        // How much of each resource the asking player holds does not depend on
        // who they are asking, and counting it from a single holdings census
        // walks each city once for the whole round of offers rather than once
        // per resource per counterparty.
        let viewer_holdings = self.luxury_holdings(viewer);
        let viewer_holds: Vec<i32> = resources
            .iter()
            .map(|&(resource, spec)| {
                self.resource_access_count_with_holdings(viewer, resource, spec, &viewer_holdings)
            })
            .collect();
        const GREAT_WORK_KINDS: [&str; 6] = [
            "writing",
            "art",
            "religious_art",
            "artifact",
            "music",
            "relic",
        ];
        let count_housed = |pid: usize| -> [usize; 6] {
            let housed = self.housed_great_works(pid);
            let mut counts = [0usize; 6];
            for works in housed.values() {
                for (slot, kind) in GREAT_WORK_KINDS.iter().enumerate() {
                    if let Some(&n) = works.get(*kind) {
                        counts[slot] += n;
                    }
                }
            }
            counts
        };
        let viewer_works = count_housed(viewer);
        let viewer_open_borders = self.tree_effect(viewer, "open_borders") > 0.0;
        let viewer_favor_sell = self.players[viewer].diplomatic_favor >= 20.0;
        let mut deals = Vec::new();
        for partner in partners {
            let partner_holdings = self.luxury_holdings(partner);
            for (&(resource, spec), &held) in resources.iter().zip(&viewer_holds) {
                if !self.unlocked(partner, &spec.tech, &spec.civic) {
                    continue;
                }
                let class = spec.class.as_str();
                let quantity = if class == "strategic" { 10 } else { 1 };
                let can_sell = held > quantity;
                let can_buy = held == 0;
                if !can_sell && !can_buy {
                    continue;
                }
                let partner_holds = self.resource_access_count_with_holdings(
                    partner,
                    resource,
                    spec,
                    &partner_holdings,
                );
                if can_sell && partner_holds == 0 {
                    let mut asset = DealItems::default();
                    asset.resources.insert(resource.to_string(), quantity);
                    if let Some(deal) = self.quote_asset_trade(
                        viewer,
                        partner,
                        class,
                        resource.as_str(),
                        "sell",
                        asset,
                    ) {
                        deals.push(deal);
                    }
                }
                if can_buy && partner_holds > quantity {
                    let mut asset = DealItems::default();
                    asset.resources.insert(resource.to_string(), quantity);
                    if let Some(deal) = self.quote_asset_trade(
                        viewer,
                        partner,
                        class,
                        resource.as_str(),
                        "buy",
                        asset,
                    ) {
                        deals.push(deal);
                    }
                }
            }

            let partner_works = count_housed(partner);
            for (slot, &kind) in GREAT_WORK_KINDS.iter().enumerate() {
                // Keep a civilization's last work of each kind out of the
                // automatic market. A singleton remains manually tradable
                // when the buyer's modifiers justify the seller's scarcity
                // premium, but Quick Deals exposes only genuine duplicates.
                if viewer_works[slot] > 1 {
                    let mut asset = DealItems::default();
                    asset.great_works.insert(kind.to_string(), 1);
                    if let Some(deal) =
                        self.quote_asset_trade(viewer, partner, "great_work", kind, "sell", asset)
                    {
                        deals.push(deal);
                    }
                }
                if partner_works[slot] > 1 {
                    let mut asset = DealItems::default();
                    asset.great_works.insert(kind.to_string(), 1);
                    if let Some(deal) =
                        self.quote_asset_trade(viewer, partner, "great_work", kind, "buy", asset)
                    {
                        deals.push(deal);
                    }
                }
            }

            if !self.spies.is_empty() {
                for spy in self.spies.values() {
                    let (direction, category) =
                        if spy.owner == viewer && spy.captured_by == Some(partner) {
                            ("buy", "recover_spy")
                        } else if spy.owner == partner && spy.captured_by == Some(viewer) {
                            ("sell", "release_spy")
                        } else {
                            continue;
                        };
                    let mut asset = DealItems::default();
                    asset.captured_spies.push(spy.id);
                    if let Some(deal) = self.quote_asset_trade(
                        viewer,
                        partner,
                        category,
                        &spy.id.to_string(),
                        direction,
                        asset,
                    ) {
                        deals.push(deal);
                    }
                }
            }

            if viewer_favor_sell {
                let favor = DealItems {
                    diplomatic_favor: 10.0,
                    ..DealItems::default()
                };
                if let Some(deal) = self.quote_asset_trade(
                    viewer,
                    partner,
                    "favor",
                    "diplomatic_favor",
                    "sell",
                    favor,
                ) {
                    deals.push(deal);
                }
            }
            if self.players[partner].diplomatic_favor >= 20.0 {
                let favor = DealItems {
                    diplomatic_favor: 10.0,
                    ..DealItems::default()
                };
                if let Some(deal) = self.quote_asset_trade(
                    viewer,
                    partner,
                    "favor",
                    "diplomatic_favor",
                    "buy",
                    favor,
                ) {
                    deals.push(deal);
                }
            }

            if viewer_open_borders && self.tree_effect(partner, "open_borders") > 0.0 {
                if !self.has_open_borders(partner, viewer) {
                    let borders = DealItems {
                        open_borders: true,
                        ..DealItems::default()
                    };
                    if let Some(deal) = self.quote_asset_trade(
                        viewer,
                        partner,
                        "agreement",
                        "open_borders",
                        "sell",
                        borders,
                    ) {
                        deals.push(deal);
                    }
                }
                if !self.has_open_borders(viewer, partner) {
                    let borders = DealItems {
                        open_borders: true,
                        ..DealItems::default()
                    };
                    if let Some(deal) = self.quote_asset_trade(
                        viewer,
                        partner,
                        "agreement",
                        "open_borders",
                        "buy",
                        borders,
                    ) {
                        deals.push(deal);
                    }
                }
            }
        }
        deals.sort_by_shared(|left, right| {
            right
                .my_value
                .partial_cmp(&left.my_value)
                .unwrap()
                .then_with(|| {
                    right
                        .partner_value
                        .partial_cmp(&left.partner_value)
                        .unwrap()
                })
                .then_with(|| left.partner.cmp(&right.partner))
                .then_with(|| left.item.cmp(&right.item))
        });
        deals
    }
}
