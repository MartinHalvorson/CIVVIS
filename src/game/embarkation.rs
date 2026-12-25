//! Embarkation: whether a unit is embarked, can embark, and what it fights
//! with when it is.
//!
//! `is_embarked`, `unit_is_embarked_at`, `embarkation_from_research`,
//! `embarkation_facility_at` and `unit_unembarked_strength`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::sync::OnceLock;

use super::*;

#[derive(Clone, Copy)]
struct EmbarkUnitMeta {
    base_strength: f64,
    maintenance_resource: Option<Name>,
    promo_class: Option<Name>,
    flags: u8,
}

impl Default for EmbarkUnitMeta {
    fn default() -> Self {
        Self {
            base_strength: 1.0,
            maintenance_resource: None,
            promo_class: None,
            flags: Self::LAND_UNIT | Self::EMBARKS_UNIT,
        }
    }
}

impl EmbarkUnitMeta {
    const LAND_UNIT: u8 = 1 << 0;
    const EMBARKS_UNIT: u8 = 1 << 1;
    const OLIGARCHY_APPLIES: u8 = 1 << 2;
    const RELIGIOUS_EXEMPT: u8 = 1 << 3;
    const MONGOLIAN_CAVALRY: u8 = 1 << 4;
    /// `SAMURAI_NO_REDUCTION_DAMAGE`: wounds take nothing off its strength.
    const NO_WOUNDED_PENALTY: u8 = 1 << 5;
}

type CivCombatSpecial = (Box<str>, u8, f64);
type GovCombatEntry = (Box<str>, f64, bool);

type BuildingLeviedCsEntry = (Name, Option<Name>, bool, f64);

pub(crate) struct EmbarkUnitTables {
    /// Dense slot index (`u16::MAX` = absent) keyed by unit `Name::id()`.
    unit_slot: Vec<u16>,
    unit_meta: Box<[EmbarkUnitMeta]>,
    water_terrains: Box<[Name]>,
    adj_combat_units: Box<[(Name, f64)]>,
    promo_combat_all: Box<[(Name, f64)]>,
    promo_combat_all_mask: u64,
    promo_no_wounded_penalty: Box<[(Name, f64)]>,
    promo_no_wounded_mask: u64,
    friendly_combat_cards: Box<[(Name, f64)]>,
    wounded_reduction_cards: Box<[(Name, f64)]>,
    belief_combat_cards: Box<[(Name, f64, f64)]>,
    /// `(building, req_district_non_cc, req_has_replacement, levied_unit_combat_strength)`.
    building_levied_cs: Box<[BuildingLeviedCsEntry]>,
    prince_cs: Option<(f64, f64)>,
    deity_cs: Option<(f64, f64)>,
    /// Only Civ VI civs (`uses_civ6_mechanics`) with `ability == "taxis"` (`bit 0`),
    /// `"gifts_for_the_tlatoani"` (`bit 1`), `"Mongolia"` (`bit 2`), or non-zero
    /// `effects["combat_strength"]`.
    civ_combat_special: Box<[CivCombatSpecial]>,
    /// Bitmask over `(civ.as_bytes()[0] & 63)` for entries in `civ_combat_special`.
    civ_combat_first_mask: u64,
    /// All civs in `rules.civs` with `ability == "gifts_for_the_tlatoani"`, plus a
    /// first-byte bitmask so minor/barbarian units skip `fallback_taxis_tlatoani_bonus`.
    tlatoani_civs: Box<[Box<str>]>,
    tlatoani_civ_first_mask: u64,
    /// Only governments with non-zero `effects.combat_strength`, plus `is_oligarchy`.
    gov_combat: Box<[GovCombatEntry]>,
    /// Bitmask over `(gov.as_bytes()[0] & 63)` for entries in `gov_combat`.
    gov_combat_first_mask: u64,
    /// `(name, human_combat_strength, ai_combat_strength)` across all ruleset difficulties.
    difficulty_cs: Box<[(Box<str>, f64, f64)]>,
    golden_gate_bridge: Name,
    has_taxis_effect: bool,
    has_tlatoani_effect: bool,
    grants_taxis: bool,
    grants_tlatoani: bool,
}

impl EmbarkUnitTables {
    const CIV_TAXIS: u8 = 1;
    const CIV_TLATOANI: u8 = 2;
    const CIV_MONGOLIA: u8 = 4;

    #[cold]
    #[inline(never)]
    fn build(rules: &Rules) -> Self {
        let names = EmbarkationNames::get();
        let adj_effect = names.adjacent_combat_strength;
        let gdr = names.giant_death_robot;
        let keshig = crate::name!("keshig");

        let max_unit_id = rules
            .units
            .keys()
            .map(|n| n.id() as usize)
            .max()
            .map_or(0, |m| m + 1);
        let mut unit_slot = vec![u16::MAX; max_unit_id];
        let mut unit_meta = Vec::with_capacity(rules.units.len());
        let mut adj_combat_units = Vec::new();
        for (&name, spec) in &rules.units {
            let is_land = !matches!(spec.domain.as_deref(), Some("sea" | "air"));
            let religious_exempt = matches!(
                spec.class.as_str(),
                "religious" | "religious_apostle" | "support"
            )
                // No `CLASS_RELIGIOUS` among its tags: 4 logged Inquisitors had
                // Defender of the Faith, and 40 had Wars of Religion.
                && name != crate::name!("inquisitor");
            let mut flags = 0u8;
            if is_land {
                flags |= EmbarkUnitMeta::LAND_UNIT;
                if name != gdr {
                    flags |= EmbarkUnitMeta::EMBARKS_UNIT;
                }
            }
            if matches!(
                spec.promotion_class.as_str(),
                "melee" | "anti_cavalry" | "naval_melee" | "warrior_monk"
            ) {
                flags |= EmbarkUnitMeta::OLIGARCHY_APPLIES;
            }
            if religious_exempt {
                flags |= EmbarkUnitMeta::RELIGIOUS_EXEMPT;
            }
            if matches!(
                spec.promotion_class.as_str(),
                "light_cavalry" | "heavy_cavalry"
            ) || name == keshig
            {
                flags |= EmbarkUnitMeta::MONGOLIAN_CAVALRY;
            }
            if spec
                .effects
                .get_name(names.no_wounded_penalty)
                .unwrap_or(0.0)
                > 0.0
            {
                flags |= EmbarkUnitMeta::NO_WOUNDED_PENALTY;
            }
            let slot = unit_meta.len() as u16;
            unit_slot[name.id() as usize] = slot;
            unit_meta.push(EmbarkUnitMeta {
                base_strength: spec.strength.max(1.0),
                maintenance_resource: (spec.resource_maintenance > 0.0)
                    .then_some(spec.requires_resource)
                    .flatten(),
                promo_class: (!spec.promotion_class.is_empty())
                    .then(|| Name::new(&spec.promotion_class)),
                flags,
            });
            if !spec.effects.is_empty() {
                if let Some(val) = spec.effects.get_name(adj_effect) {
                    if val > 0.0 {
                        adj_combat_units.push((name, val));
                    }
                }
            }
        }

        let water_terrains: Box<[Name]> = rules
            .terrains
            .iter()
            .filter_map(|(&name, spec)| spec.water.then_some(name))
            .collect();

        let mut promo_combat_all = Vec::new();
        let mut promo_combat_all_mask = 0u64;
        let mut promo_no_wounded_penalty = Vec::new();
        let mut promo_no_wounded_mask = 0u64;
        for (&name, spec) in &rules.promotions {
            if spec.effects.is_empty() {
                continue;
            }
            let ca = spec.effects.get_name(names.combat_all).unwrap_or(0.0);
            let nwp = spec
                .effects
                .get_name(names.no_wounded_penalty)
                .unwrap_or(0.0);
            if ca != 0.0 {
                promo_combat_all.push((name, ca));
                promo_combat_all_mask |= 1u64 << (name.id() & 63);
            }
            if nwp != 0.0 {
                promo_no_wounded_penalty.push((name, nwp));
                promo_no_wounded_mask |= 1u64 << (name.id() & 63);
            }
        }

        let mut friendly_combat_cards = Vec::new();
        let mut wounded_reduction_cards = Vec::new();
        for (&name, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let fc = spec.effects.get_name(names.friendly_combat).unwrap_or(0.0);
            let wr = spec
                .effects
                .get_name(names.wounded_penalty_reduction_pct)
                .unwrap_or(0.0);
            if fc != 0.0 {
                friendly_combat_cards.push((name, fc));
            }
            if wr != 0.0 {
                wounded_reduction_cards.push((name, wr));
            }
        }

        let mut gov_combat = Vec::new();
        let mut gov_combat_first_mask = 0u64;
        for (gov_name, spec) in &rules.governments {
            if spec.effects.combat_strength != 0.0 {
                if let Some(&b) = gov_name.as_bytes().first() {
                    gov_combat_first_mask |= 1u64 << (b & 63);
                }
                gov_combat.push((
                    gov_name.as_str().into(),
                    spec.effects.combat_strength,
                    gov_name.as_str() == "oligarchy",
                ));
            }
        }

        let mut civ_combat_special = Vec::new();
        let mut civ_combat_first_mask = 0u64;
        let mut tlatoani_civs = Vec::new();
        let mut tlatoani_civ_first_mask = 0u64;
        for (civ_name, spec) in &rules.civs {
            if spec.ability == "gifts_for_the_tlatoani" {
                if let Some(&b) = civ_name.as_bytes().first() {
                    tlatoani_civ_first_mask |= 1u64 << (b & 63);
                }
                tlatoani_civs.push(civ_name.as_str().into());
            }
            if !crate::leader_roster::uses_civ6_mechanics(civ_name.as_str()) {
                continue;
            }
            let mut flags = 0u8;
            match spec.ability.as_str() {
                "taxis" => flags |= Self::CIV_TAXIS,
                "gifts_for_the_tlatoani" => flags |= Self::CIV_TLATOANI,
                _ => {}
            }
            if civ_name.as_str() == "Mongolia" {
                flags |= Self::CIV_MONGOLIA;
            }
            let cs = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects.get_name(names.combat_strength).unwrap_or(0.0)
            };
            if flags != 0 || cs != 0.0 {
                if let Some(&b) = civ_name.as_bytes().first() {
                    civ_combat_first_mask |= 1u64 << (b & 63);
                }
                civ_combat_special.push((civ_name.as_str().into(), flags, cs));
            }
        }

        let friendly_city_cs = crate::name!("friendly_city_combat_strength");
        let foreign_city_cs = crate::name!("foreign_city_combat_strength");
        let mut belief_combat_map: crate::fast_map::FastMap<Name, (f64, f64)> =
            crate::fast_map::FastMap::default();
        // Populate in reverse precedence (`worship -> enhancer -> follower -> founder`)
        // to match `Game::belief_spec_for` lookup order identically.
        for map in [
            &rules.beliefs.worship,
            &rules.beliefs.enhancer,
            &rules.beliefs.follower,
            &rules.beliefs.founder,
        ] {
            for (&name, spec) in map {
                let fb = if spec.effects.is_empty() {
                    0.0
                } else {
                    spec.effects.get_name(friendly_city_cs).unwrap_or(0.0)
                };
                let ob = if spec.effects.is_empty() {
                    0.0
                } else {
                    spec.effects.get_name(foreign_city_cs).unwrap_or(0.0)
                };
                if fb != 0.0 || ob != 0.0 {
                    belief_combat_map.insert(name, (fb, ob));
                } else {
                    belief_combat_map.remove(&name);
                }
            }
        }
        let mut belief_combat_cards = Vec::with_capacity(belief_combat_map.len());
        for map in [
            &rules.beliefs.worship,
            &rules.beliefs.enhancer,
            &rules.beliefs.follower,
            &rules.beliefs.founder,
        ] {
            for &name in map.keys() {
                if let Some(&(fb, ob)) = belief_combat_map.get(&name) {
                    if !belief_combat_cards.iter().any(|&(n, _, _)| n == name) {
                        belief_combat_cards.push((name, fb, ob));
                    }
                }
            }
        }

        let city_center = crate::name!("city_center");
        let mut building_levied_cs = Vec::new();
        for (&name, spec) in &rules.buildings {
            if spec.effects.is_empty() {
                continue;
            }
            let val = spec
                .effects
                .get_name(names.levied_unit_combat_strength)
                .unwrap_or(0.0);
            if val != 0.0 {
                let req_district = spec.district.filter(|&d| d != city_center);
                let req_has_repl = req_district.is_some_and(|req| {
                    let fam = rules
                        .districts
                        .get_interned(req)
                        .and_then(|s| s.replaces)
                        .unwrap_or(req);
                    fam != req || rules.districts.values().any(|s| s.replaces == Some(fam))
                });
                building_levied_cs.push((name, req_district, req_has_repl, val));
            }
        }

        let prince_cs = rules
            .difficulties
            .get("prince")
            .map(|spec| (spec.human_combat_strength, spec.ai_combat_strength));
        let deity_cs = rules
            .difficulties
            .get("deity")
            .map(|spec| (spec.human_combat_strength, spec.ai_combat_strength));
        let difficulty_cs: Box<[(Box<str>, f64, f64)]> = rules
            .difficulties
            .iter()
            .map(|(name, spec)| {
                (
                    name.as_str().into(),
                    spec.human_combat_strength,
                    spec.ai_combat_strength,
                )
            })
            .collect();
        let has_taxis_effect = rules.effect_index.any.contains_key("taxis");
        let has_tlatoani_effect = rules
            .effect_index
            .any
            .contains_key("gifts_for_the_tlatoani");
        let grants_taxis = rules.effect_index.grants_ability("taxis");
        let grants_tlatoani = rules.effect_index.grants_ability("gifts_for_the_tlatoani");
        Self {
            unit_slot,
            unit_meta: unit_meta.into_boxed_slice(),
            water_terrains,
            adj_combat_units: adj_combat_units.into_boxed_slice(),
            promo_combat_all: promo_combat_all.into_boxed_slice(),
            promo_combat_all_mask,
            promo_no_wounded_penalty: promo_no_wounded_penalty.into_boxed_slice(),
            promo_no_wounded_mask,
            friendly_combat_cards: friendly_combat_cards.into_boxed_slice(),
            wounded_reduction_cards: wounded_reduction_cards.into_boxed_slice(),
            belief_combat_cards: belief_combat_cards.into_boxed_slice(),
            building_levied_cs: building_levied_cs.into_boxed_slice(),
            prince_cs,
            deity_cs,
            civ_combat_special: civ_combat_special.into_boxed_slice(),
            civ_combat_first_mask,
            tlatoani_civs: tlatoani_civs.into_boxed_slice(),
            tlatoani_civ_first_mask,
            gov_combat: gov_combat.into_boxed_slice(),
            gov_combat_first_mask,
            difficulty_cs,
            golden_gate_bridge: names.golden_gate_bridge,
            has_taxis_effect,
            has_tlatoani_effect,
            grants_taxis,
            grants_tlatoani,
        }
    }

    #[inline]
    fn unit_meta_opt(&self, kind: Name) -> Option<EmbarkUnitMeta> {
        let &slot = self.unit_slot.get(kind.id() as usize)?;
        (slot != u16::MAX).then(|| self.unit_meta[usize::from(slot)])
    }

    #[inline]
    pub(super) fn is_religious_combat_exempt(&self, kind: Name) -> bool {
        self.unit_meta_opt(kind)
            .is_some_and(|m| (m.flags & EmbarkUnitMeta::RELIGIOUS_EXEMPT) != 0)
    }

    #[inline]
    pub(super) fn belief_combat_bonus(&self, belief: Name) -> Option<(f64, f64)> {
        match self.belief_combat_cards.as_ref() {
            [(b0, fb0, ob0), (b1, fb1, ob1)] => {
                if belief == *b0 {
                    Some((*fb0, *ob0))
                } else if belief == *b1 {
                    Some((*fb1, *ob1))
                } else {
                    None
                }
            }
            [(b0, fb0, ob0)] => (belief == *b0).then_some((*fb0, *ob0)),
            slice => slice
                .iter()
                .find_map(|&(n, fb, ob)| (n == belief).then_some((fb, ob))),
        }
    }

    #[inline]
    fn is_water_terrain(&self, terrain: Name) -> bool {
        match self.water_terrains.as_ref() {
            [t0, t1] => terrain == *t0 || terrain == *t1,
            [t0] => terrain == *t0,
            slice => slice.contains(&terrain),
        }
    }

    #[inline]
    fn adj_combat_val(&self, kind: Name) -> f64 {
        match self.adj_combat_units.as_ref() {
            [(k0, v0)] => {
                if kind == *k0 {
                    *v0
                } else {
                    0.0
                }
            }
            [(k0, v0), (k1, v1)] => {
                if kind == *k0 {
                    *v0
                } else if kind == *k1 {
                    *v1
                } else {
                    0.0
                }
            }
            slice => slice
                .iter()
                .find_map(|&(k, v)| (k == kind).then_some(v))
                .unwrap_or(0.0),
        }
    }

    #[inline]
    fn promo_sum(entries: &[(Name, f64)], mask: u64, promotions: &BTreeSet<Name>) -> f64 {
        if entries.is_empty() {
            return 0.0;
        }
        let mut total = 0.0;
        for &p in promotions {
            if (mask & (1u64 << (p.id() & 63))) == 0 {
                continue;
            }
            for &(name, val) in entries {
                if name == p {
                    total += val;
                    break;
                }
            }
        }
        total
    }

    #[inline]
    fn policy_sum(cards: &[(Name, f64)], policies: &BTreeSet<Name>) -> f64 {
        // Scanning `policies` compares interned `u16` IDs directly inside the
        // small BTree leaf without calling `Name::cmp` (which reads global text
        // slots) or indexing a sparse table.
        match cards {
            [(c0, v0)] => {
                for &card in policies {
                    if card == *c0 {
                        return *v0;
                    }
                }
                0.0
            }
            [(c0, v0), (c1, v1)] => {
                let mut total = 0.0;
                for &card in policies {
                    if card == *c0 {
                        total += *v0;
                    } else if card == *c1 {
                        total += *v1;
                    }
                }
                total
            }
            _ => {
                let mut total = 0.0;
                for &card in policies {
                    for &(c, v) in cards {
                        if card == c {
                            total += v;
                            break;
                        }
                    }
                }
                total
            }
        }
    }
}

#[inline]
pub(super) fn embark_unit_tables(rules: &Rules) -> &EmbarkUnitTables {
    rules
        .embark_tables
        .get_or_init(|| EmbarkUnitTables::build(rules))
}

struct EmbarkationNames {
    combat_all: Name,
    friendly_combat: Name,
    adjacent_combat_strength: Name,
    combat_strength: Name,
    nihang: Name,
    barracks: Name,
    armory: Name,
    military_academy: Name,
    lahore_suzerain_combat: Name,
    levied_unit_combat_strength: Name,
    giant_death_robot: Name,
    golden_gate_bridge: Name,
    no_wounded_penalty: Name,
    wounded_penalty_reduction_pct: Name,
}

impl EmbarkationNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<EmbarkationNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            combat_all: Name::new("combat_all"),
            friendly_combat: Name::new("friendly_combat"),
            adjacent_combat_strength: Name::new("adjacent_combat_strength"),
            combat_strength: Name::new("combat_strength"),
            nihang: Name::new("nihang"),
            barracks: Name::new("barracks"),
            armory: Name::new("armory"),
            military_academy: Name::new("military_academy"),
            lahore_suzerain_combat: Name::new("lahore_suzerain_combat"),
            levied_unit_combat_strength: Name::new("levied_unit_combat_strength"),
            giant_death_robot: Name::new("giant_death_robot"),
            golden_gate_bridge: Name::new("golden_gate_bridge"),
            no_wounded_penalty: Name::new("no_wounded_penalty"),
            wounded_penalty_reduction_pct: Name::new("wounded_penalty_reduction_pct"),
        })
    }
}

impl Game {
    /// Flat Combat Strength this seat receives from the difficulty setting.
    #[inline]
    pub fn handicap_combat_strength(&self, pid: usize) -> f64 {
        self.handicap_combat_strength_with_tables(pid, embark_unit_tables(&self.rules))
    }

    #[inline]
    fn handicap_combat_strength_with_tables(&self, pid: usize, tables: &EmbarkUnitTables) -> f64 {
        if self.seat_cheat_level(pid).is_some() {
            return self
                .ai_handicap_spec(pid)
                .map_or(0.0, |spec| spec.ai_combat_strength);
        }
        if !self.takes_handicap(pid) {
            return 0.0;
        }
        let diff_bytes = self.difficulty.as_bytes();
        if diff_bytes == b"deity" {
            if let Some((human_cs, ai_cs)) = tables.deity_cs {
                return if self.is_human_seat(pid) {
                    human_cs
                } else {
                    ai_cs
                };
            }
        } else if diff_bytes == b"prince" {
            if let Some((human_cs, ai_cs)) = tables.prince_cs {
                return if self.is_human_seat(pid) {
                    human_cs
                } else {
                    ai_cs
                };
            }
        } else if let Some(&(_, human_cs, ai_cs)) = tables
            .difficulty_cs
            .iter()
            .find(|(name, _, _)| crate::specmap::same_bytes(name.as_bytes(), diff_bytes))
        {
            return if self.is_human_seat(pid) {
                human_cs
            } else {
                ai_cs
            };
        }
        let spec = self.difficulty_spec();
        if self.is_human_seat(pid) {
            spec.human_combat_strength
        } else {
            spec.ai_combat_strength
        }
    }

    pub(super) fn city_state_envoy_strength(&self, minor: usize) -> f64 {
        self.players
            .get(minor)
            .filter(|state| state.alive && state.is_city_state())
            .and_then(|_| self.suzerain_of(minor))
            .map(|suzerain| self.envoys_at(suzerain, minor) as f64)
            .unwrap_or(0.0)
    }

    #[cold]
    #[inline(never)]
    fn unit_embarks_fallback(&self, kind: Name) -> bool {
        let domain = self.rules.units[kind].domain.as_deref();
        !matches!(domain, Some("sea" | "air")) && kind != EmbarkationNames::get().giant_death_robot
    }

    #[inline]
    pub(super) fn unit_is_embarked_at(&self, unit: &Unit, pos: Pos) -> bool {
        self.unit_is_embarked_at_with_tables(unit, pos, embark_unit_tables(&self.rules))
    }

    #[inline]
    pub(super) fn unit_is_embarked_at_with_tables(
        &self,
        unit: &Unit,
        pos: Pos,
        tables: &EmbarkUnitTables,
    ) -> bool {
        if let Some((observed_at, embarked)) = unit.host_embarked {
            if observed_at == pos {
                return embarked;
            }
        }
        let embarks = match tables.unit_meta_opt(unit.kind) {
            Some(m) => (m.flags & EmbarkUnitMeta::EMBARKS_UNIT) != 0,
            None => self.unit_embarks_fallback(unit.kind),
        };
        embarks
            && self.map.get(pos).is_some_and(|tile| {
                tables.is_water_terrain(tile.terrain)
                    && !tile.still_walked
                    && tile.wonder != Some(tables.golden_gate_bridge)
            })
    }

    /// A single unit can visit many tiles in one search. Its domain stays
    /// fixed. The observed flag wins at the observed position only, even
    /// when the host's tile export is missing or several turns old.
    pub(super) fn embarkation_test(&self, unit: &Unit) -> impl Fn(Pos, Option<&Tile>) -> bool + '_ {
        let observed = unit.host_embarked;
        let tables = embark_unit_tables(&self.rules);
        let ggb = tables.golden_gate_bridge;
        let embarks = tables
            .unit_meta_opt(unit.kind)
            .map(|m| (m.flags & EmbarkUnitMeta::EMBARKS_UNIT) != 0)
            .unwrap_or_else(|| self.unit_embarks_fallback(unit.kind));
        move |pos, tile| {
            if let Some((observed_at, embarked)) = observed {
                if observed_at == pos {
                    return embarked;
                }
            }
            embarks
                && tile.is_some_and(|tile| {
                    tables.is_water_terrain(tile.terrain)
                        && !tile.still_walked
                        && tile.wonder != Some(ggb)
                })
        }
    }

    pub fn is_embarked(&self, unit: &Unit) -> bool {
        self.unit_is_embarked_at(unit, unit.pos)
    }

    /// Whether this unit type has learned how to embark onto Coast tiles.
    /// Sailing unlocks Builders, Celestial Navigation unlocks Traders, and
    /// Shipbuilding unlocks every remaining land unit (Gathering Storm).
    /// The traversal class checks Mana once for both embarkation and Ocean.
    pub(super) fn embarkation_from_research(&self, owner: usize, kind: &str) -> bool {
        match kind {
            "builder" => self.tree_effect(owner, crate::name!("builder_embark")) > 0.0,
            "trader" => self.tree_effect(owner, crate::name!("trader_embark")) > 0.0,
            _ => self.tree_effect(owner, crate::name!("land_unit_embark")) > 0.0,
        }
    }

    /// Expansion1_Leaders.xml: TRAIT_COMBAT_BONUS_FOR_CAVALRY grants
    /// GENGHIS_KHAN_CAVALRY_BONUS (Amount=3) to light/heavy cavalry or the
    /// CLASS_MONGOLIAN_KESHIG tag. Other ranged cavalry do not qualify.
    pub(super) fn mongolian_cavalry_strength(&self, u: &Unit) -> f64 {
        if self.is_cavalry_of_genghis(u) {
            3.0
        } else {
            0.0
        }
    }

    /// `REQUIREMENTS_UNIT_IS_MONGOLIAN_CAVALRY`, in the hands of Genghis Khan.
    pub(super) fn is_cavalry_of_genghis(&self, u: &Unit) -> bool {
        if !self.owns_civ_unique(u.owner, "Mongolia")
            || self
                .observed_leader_types
                .get(&u.owner)
                .is_some_and(|leader| leader != "LEADER_GENGHIS_KHAN")
        {
            return false;
        }
        // Without a host leader reading, the rules roster's Mongolian leader
        // is Genghis Khan. A host reading overrides that default on clones too.
        let spec = &self.rules.units[u.kind];
        matches!(
            spec.promotion_class.as_str(),
            "light_cavalry" | "heavy_cavalry"
        ) || u.kind == "keshig"
    }

    #[cold]
    #[inline(never)]
    fn nihang_combat_strength_bonus(&self, u: &Unit, names: &EmbarkationNames) -> f64 {
        let encampment_buildings = self.cities.with_ids_for_owner(u.owner, |cids| {
            [names.barracks, names.armory, names.military_academy]
                .iter()
                .filter(|&&family| {
                    cids.iter()
                        .any(|cid| self.city_has_building_family(&self.cities[cid], family))
                })
                .count() as f64
        });
        let mut bonus = 15.0 * encampment_buildings;
        if !u.promotions.is_empty() {
            let lahore_bonus = self.promotion_effect(u, names.lahore_suzerain_combat);
            if lahore_bonus > 0.0 && self.grants_city_state_unique_bonus(u.owner, "Lahore") {
                bonus += lahore_bonus;
            }
        }
        bonus
    }

    #[inline(never)]
    fn minor_or_levied_combat_strength_bonus(
        &self,
        u: &Unit,
        owner: &Player,
        tables: &EmbarkUnitTables,
    ) -> f64 {
        let mut bonus = 0.0;
        let owner_is_minor = owner.is_minor;
        let city_state_origin = u.levied_from.or_else(|| owner_is_minor.then_some(u.owner));
        let minor_suzerain = city_state_origin.and_then(|minor| {
            self.players
                .get(minor)
                .filter(|state| state.alive && state.is_city_state())
                .and_then(|_| self.suzerain_of(minor))
        });
        let city_state_patron = if u.levied_from.is_some() {
            Some(u.owner)
        } else {
            minor_suzerain.or_else(|| {
                (!owner.alive || owner.is_barbarian)
                    .then(|| self.suzerain_of(u.owner))
                    .flatten()
            })
        };
        if let Some(patron) = city_state_patron {
            if !tables.building_levied_cs.is_empty() {
                let building_levied_cs = tables.building_levied_cs.as_ref();
                bonus += self.cities.with_ids_for_owner(patron, |cids| {
                    let mut total = 0.0;
                    for &cid in cids {
                        let c = &self.cities[&cid];
                        if c.buildings.is_empty() {
                            continue;
                        }
                        if let &[(target, req_district, req_has_repl, val)] = building_levied_cs {
                            if let Some(req) = req_district {
                                if !req_has_repl && !c.districts.0.iter().any(|&(d, _)| d == req) {
                                    continue;
                                }
                            }
                            let count = c.buildings.iter().filter(|&&b| b == target).count();
                            if count > 0
                                && !c.pillaged_buildings.contains(&target)
                                && self.building_district_is_active(c, target)
                            {
                                total += val * count as f64;
                            }
                            continue;
                        }
                        for building in &c.buildings {
                            let value = building_levied_cs
                                .iter()
                                .find_map(|&(b, _, _, v)| (b == *building).then_some(v))
                                .unwrap_or(0.0);
                            if value != 0.0
                                && !c.pillaged_buildings.contains(building)
                                && self.building_district_is_active(c, building)
                            {
                                total += value;
                            }
                        }
                    }
                    total
                });
            }
        }
        bonus
    }

    #[cold]
    #[inline(never)]
    fn congress_military_advisory_bonus(&self, u: &Unit, meta: EmbarkUnitMeta) -> f64 {
        let mut found_a = false;
        let mut found_b = false;
        let mut class_opt: Option<&str> = None;
        for effect in &self.active_congress_effects {
            if effect.expires <= self.turn
                || !crate::specmap::same_bytes(effect.resolution.as_bytes(), b"military_advisory")
            {
                continue;
            }
            let class = *class_opt.get_or_insert_with(|| {
                meta.promo_class
                    .map(Name::as_str)
                    .unwrap_or_else(|| self.rules.units[u.kind].promotion_class.as_str())
            });
            if crate::specmap::same_bytes(effect.target.as_bytes(), class.as_bytes()) {
                if effect.outcome.as_bytes() == b"A" {
                    found_a = true;
                    break;
                } else if effect.outcome.as_bytes() == b"B" {
                    found_b = true;
                }
            }
        }
        if found_a {
            5.0
        } else if found_b {
            -5.0
        } else {
            0.0
        }
    }

    #[cold]
    #[inline(never)]
    fn unit_religious_combat_belief_bonus(
        &self,
        u: &Unit,
        owner: &Player,
        rel: &str,
        tables: &EmbarkUnitTables,
    ) -> f64 {
        let combat_cards = tables.belief_combat_cards.as_ref();
        let founder_has_belief = |founder: &Player| {
            !founder.religion_beliefs.is_empty()
                && match combat_cards {
                    [(b0, _, _), (b1, _, _)] => founder
                        .religion_beliefs
                        .iter()
                        .any(|&b| b == *b0 || b == *b1),
                    [(b0, _, _)] => founder.religion_beliefs.contains(b0),
                    _ => founder
                        .religion_beliefs
                        .iter()
                        .any(|&b| tables.belief_combat_bonus(b).is_some()),
                }
        };
        let rel_bytes = rel.as_bytes();
        let has_combat_belief = if !owner.religion_beliefs.is_empty() {
            founder_has_belief(owner)
        } else {
            self.players
                .iter()
                .take(u.owner + 1)
                .find(|p| {
                    p.religion
                        .as_deref()
                        .is_some_and(|r| crate::specmap::same_bytes(r.as_bytes(), rel_bytes))
                })
                .is_some_and(founder_has_belief)
        };
        if has_combat_belief {
            self.religious_combat_belief_bonus(u)
        } else {
            0.0
        }
    }

    #[cold]
    #[inline(never)]
    fn scan_unit_adj_and_friendly_fallback(
        &self,
        u: &Unit,
        tables: &EmbarkUnitTables,
        need_adj_scan: bool,
        need_friendly_scan: bool,
    ) -> (f64, bool) {
        let mut adj_bonus = 0.0_f64;
        let mut friendly = false;
        let nbrs = self.nbrs(u.pos);
        for position in std::iter::once(u.pos).chain(nbrs.iter().copied()) {
            if need_adj_scan {
                for &other in self.unit_ids_at(position) {
                    if other == u.id {
                        continue;
                    }
                    let other_u = &self.units[&other];
                    if other_u.owner != u.owner {
                        continue;
                    }
                    let val = tables.adj_combat_val(other_u.kind);
                    if val > adj_bonus {
                        adj_bonus = val;
                    }
                }
            }
            if need_friendly_scan
                && !friendly
                && self
                    .map
                    .get(position)
                    .and_then(|tile| tile.owner_city)
                    .and_then(|cid| self.cities.owner_of(cid))
                    == Some(u.owner)
            {
                friendly = true;
                if !need_adj_scan {
                    break;
                }
            }
        }
        (adj_bonus, friendly)
    }

    #[inline(never)]
    fn scan_unit_adj_and_friendly_combat(
        &self,
        u: &Unit,
        tables: &EmbarkUnitTables,
        need_adj_scan: bool,
        need_friendly_scan: bool,
    ) -> (f64, bool) {
        let Some(center) = self.map.tiles.index_of(u.pos) else {
            return self.scan_unit_adj_and_friendly_fallback(
                u,
                tables,
                need_adj_scan,
                need_friendly_scan,
            );
        };
        let mut adj_bonus = 0.0_f64;
        let mut friendly = false;
        let tiles = self.map.tiles.values().as_slice();
        let fallback_nbrs;
        let nbr_slice = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[center].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(center);
                fallback_nbrs.as_slice()
            }
        };
        for index in std::iter::once(center).chain(nbr_slice.iter().map(|&n| n as usize)) {
            if need_adj_scan {
                let occupants = self.occ.get_index(index);
                if !occupants.is_empty() && !(index == center && occupants.len() <= 1) {
                    for &other in occupants {
                        if other == u.id {
                            continue;
                        }
                        let other_u = &self.units[&other];
                        if other_u.owner != u.owner {
                            continue;
                        }
                        let val = tables.adj_combat_val(other_u.kind);
                        if val > adj_bonus {
                            adj_bonus = val;
                        }
                    }
                }
            }
            if need_friendly_scan
                && !friendly
                && tiles[index]
                    .owner_city
                    .and_then(|cid| self.cities.owner_of(cid))
                    == Some(u.owner)
            {
                friendly = true;
                if !need_adj_scan {
                    break;
                }
            }
        }
        (adj_bonus, friendly)
    }

    #[cold]
    #[inline(never)]
    fn civ_combat_special_bonus(
        &self,
        u: &Unit,
        meta: EmbarkUnitMeta,
        flags: u8,
        cs: f64,
    ) -> (f64, bool, bool) {
        let mut bonus = 0.0;
        let mut checked_taxis = false;
        let mut checked_tlatoani = false;
        if (flags & EmbarkUnitTables::CIV_TAXIS) != 0 {
            checked_taxis = true;
            bonus += self.taxis_holy_city_strength(u.owner);
        } else if (flags & EmbarkUnitTables::CIV_TLATOANI) != 0 {
            checked_tlatoani = true;
            bonus += self.empire_luxuries(u.owner) as f64;
        }
        bonus += cs;
        if (flags & EmbarkUnitTables::CIV_MONGOLIA) != 0
            && (meta.flags & EmbarkUnitMeta::MONGOLIAN_CAVALRY) != 0
            && (self.observed_leader_types.is_empty()
                || self
                    .observed_leader_types
                    .get(&u.owner)
                    .is_none_or(|leader| {
                        crate::specmap::same_bytes(leader.as_bytes(), b"LEADER_GENGHIS_KHAN")
                    }))
        {
            bonus += 3.0;
        }
        (bonus, checked_taxis, checked_tlatoani)
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn fallback_taxis_tlatoani_bonus(
        &self,
        u: &Unit,
        owner: &Player,
        tables: &EmbarkUnitTables,
        checked_taxis: bool,
        checked_tlatoani: bool,
        no_attached: bool,
        owner_is_minor_or_barb: bool,
    ) -> f64 {
        let mut bonus = 0.0;
        if !checked_taxis
            && owner.religion.is_some()
            && (tables.grants_taxis
                || !no_attached
                || (owner_is_minor_or_barb && tables.has_taxis_effect))
        {
            bonus += self.taxis_holy_city_strength(u.owner);
        }
        if !checked_tlatoani
            && (tables.grants_tlatoani
                || !no_attached
                || (owner_is_minor_or_barb
                    && tables.has_tlatoani_effect
                    && self
                        .player_civ_and_pantheon_idx(u.owner)
                        .and_then(|(c, _)| c)
                        .is_some()))
            && self.has_ability(u.owner, "gifts_for_the_tlatoani")
        {
            bonus += self.empire_luxuries(u.owner) as f64;
        }
        bonus
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn wounded_combat_recovery_bonus(
        &self,
        u: &Unit,
        meta: EmbarkUnitMeta,
        owner: &Player,
        tables: &EmbarkUnitTables,
        names: &EmbarkationNames,
        tracing_policies: bool,
        has_policies: bool,
        no_attached: bool,
    ) -> f64 {
        let mut bonus = 0.0;
        let wounded_penalty = super::wounded_penalty(u.hp);
        if (meta.flags & EmbarkUnitMeta::NO_WOUNDED_PENALTY) != 0
            || (!u.promotions.is_empty()
                && EmbarkUnitTables::promo_sum(
                    &tables.promo_no_wounded_penalty,
                    tables.promo_no_wounded_mask,
                    &u.promotions,
                ) > 0.0)
        {
            bonus += wounded_penalty;
        }
        if has_policies || tracing_policies {
            let reduction = if !tracing_policies && no_attached {
                if owner.anarchy_turns == 0 && !tables.wounded_reduction_cards.is_empty() {
                    EmbarkUnitTables::policy_sum(&tables.wounded_reduction_cards, &owner.policies)
                } else {
                    0.0
                }
            } else {
                self.policy_effect(u.owner, names.wounded_penalty_reduction_pct)
            };
            // No recovery gives back more than the wounds took.
            bonus = (bonus + wounded_penalty * reduction / 100.0).min(wounded_penalty);
        }
        bonus
    }

    pub(super) fn unit_unembarked_strength(&self, u: &Unit) -> f64 {
        self.unit_unembarked_strength_with_tables(u, embark_unit_tables(&self.rules))
    }

    pub(super) fn unit_unembarked_strength_with_tables(
        &self,
        u: &Unit,
        tables: &EmbarkUnitTables,
    ) -> f64 {
        let names = EmbarkationNames::get();
        let meta = tables.unit_meta_opt(u.kind).unwrap_or_default();
        let base_strength = meta.base_strength;
        let land_unit = (meta.flags & EmbarkUnitMeta::LAND_UNIT) != 0;
        let maintenance_resource = meta.maintenance_resource;
        let any_adj_combat = !tables.adj_combat_units.is_empty();
        let owner = &self.players[u.owner];
        let mut s = base_strength
            + if let Some(gov) = owner.government.as_deref() {
                let gov_bytes = gov.as_bytes();
                if gov_bytes
                    .first()
                    .is_some_and(|&b| (tables.gov_combat_first_mask & (1u64 << (b & 63))) != 0)
                {
                    if let Some(&(_, bonus, is_oligarchy)) = tables
                        .gov_combat
                        .iter()
                        .find(|(name, _, _)| crate::specmap::same_bytes(name.as_bytes(), gov_bytes))
                    {
                        if !is_oligarchy || (meta.flags & EmbarkUnitMeta::OLIGARCHY_APPLIES) != 0 {
                            bonus
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                } else {
                    0.0
                }
            } else {
                0.0
            }
            + self.oligarchic_legacy_strength(u)
            + self.fascist_legacy_strength(u.owner)
            + if u.formation > 0 {
                self.unit_formation_bonus(u)
            } else {
                0.0
            }
            + if u.promotions.is_empty() {
                0.0
            } else {
                EmbarkUnitTables::promo_sum(
                    &tables.promo_combat_all,
                    tables.promo_combat_all_mask,
                    &u.promotions,
                )
            }
            + if self.active_congress_effects.is_empty() {
                0.0
            } else {
                self.congress_military_advisory_bonus(u, meta)
            }
            + if !tables.belief_combat_cards.is_empty()
                && (meta.flags & EmbarkUnitMeta::RELIGIOUS_EXEMPT) == 0
            {
                match owner.religion.as_deref() {
                    Some(rel) => self.unit_religious_combat_belief_bonus(u, owner, rel, tables),
                    None => 0.0,
                }
            } else {
                0.0
            }
            + self.handicap_combat_strength_with_tables(u.owner, tables)
            + self.seafarer_combat_strength(u);
        let tracing_policies = self.query_memo.policy_reads_on.get();
        let has_policies = !owner.policies.is_empty();
        let no_attached = owner.attached_modifiers.is_empty();
        let friendly_bonus = if !tracing_policies && has_policies {
            if no_attached {
                if owner.anarchy_turns == 0 && !tables.friendly_combat_cards.is_empty() {
                    EmbarkUnitTables::policy_sum(&tables.friendly_combat_cards, &owner.policies)
                } else {
                    0.0
                }
            } else {
                self.policy_effect(u.owner, names.friendly_combat)
            }
        } else {
            0.0
        };
        let need_friendly_scan = tracing_policies || friendly_bonus != 0.0;
        let need_adj_scan = land_unit && any_adj_combat && {
            let bit = if u.owner < 63 { u.owner } else { 63 };
            (self
                .units
                .adj_combat_owners_mask(&self.rules, &tables.adj_combat_units)
                & (1u64 << bit))
                != 0
        };
        let mut friendly = false;
        if need_adj_scan || need_friendly_scan {
            let (adj_bonus, is_friendly) = self.scan_unit_adj_and_friendly_combat(
                u,
                tables,
                need_adj_scan,
                need_friendly_scan,
            );
            friendly = is_friendly;
            s += adj_bonus;
        }
        // Collapse the four per-civ checks (Taxis, Gifts for the Tlatoani,
        // flat civ combat_strength, and Mongolian cavalry) into a single
        // civilization lookup while preserving custom modifier-granted abilities.
        let mut checked_taxis = false;
        let mut checked_tlatoani = false;
        if owner.is_major() {
            let civ_bytes = owner.civ.as_bytes();
            let (flags, cs) = if civ_bytes
                .first()
                .is_some_and(|&b| (tables.civ_combat_first_mask & (1u64 << (b & 63))) != 0)
            {
                tables
                    .civ_combat_special
                    .iter()
                    .find(|(name, _, _)| crate::specmap::same_bytes(name.as_bytes(), civ_bytes))
                    .map_or((0, 0.0), |&(_, flags, cs)| (flags, cs))
            } else {
                (0, 0.0)
            };
            if flags != 0 || cs != 0.0 {
                let (civ_bonus, ct, ctl) = self.civ_combat_special_bonus(u, meta, flags, cs);
                s += civ_bonus;
                checked_taxis = ct;
                checked_tlatoani = ctl;
            }
        }
        let owner_is_minor = owner.is_minor;
        let owner_is_minor_or_barb = owner_is_minor || owner.is_barbarian;
        let minor_needs_fallback = owner_is_minor_or_barb
            && ((tables.has_taxis_effect && owner.religion.is_some())
                || (tables.has_tlatoani_effect
                    && owner.civ.as_bytes().first().is_some_and(|&b| {
                        (tables.tlatoani_civ_first_mask & (1u64 << (b & 63))) != 0
                    })
                    && tables
                        .tlatoani_civs
                        .iter()
                        .any(|c| crate::specmap::same_bytes(c.as_bytes(), owner.civ.as_bytes()))));
        if !no_attached || tables.grants_taxis || tables.grants_tlatoani || minor_needs_fallback {
            s += self.fallback_taxis_tlatoani_bonus(
                u,
                owner,
                tables,
                checked_taxis,
                checked_tlatoani,
                no_attached,
                owner_is_minor_or_barb,
            );
        }
        if u.levied_from.is_some() {
            s += self.levied_unit_combat_strength(u);
        }
        if u.kind == names.nihang {
            s += self.nihang_combat_strength_bonus(u, names);
        }
        // Foreign Ministry: "City State units gain +4 Combat Strength if you
        // are the City State's Suzerain (including Leveraged Units)". Two rows,
        // `BUILDING_GOV_CITYSTATES_UNIT_STRENGTH` for the units a city-state
        // still holds and `_LEVERAGED_UNIT_STRENGTH` for a levied one, whose
        // `owner` is the Suzerain while `levied_from` names the city-state.
        if owner_is_minor || u.levied_from.is_some() {
            s += self.minor_or_levied_combat_strength_bonus(u, owner, tables);
        }
        s += self.leader_unit_strength(u) + self.commander_strength(u) + self.ability_strength(u);
        s += self.wonder_strength(u);
        if !owner.strategic_resource_shortages.is_empty() {
            if let Some(resource) = maintenance_resource {
                s -= self.strategic_shortage_penalty(u.owner, resource) as f64;
            }
        }
        if friendly {
            if tracing_policies {
                s += self.policy_effect(u.owner, names.friendly_combat);
            } else {
                s += friendly_bonus;
            }
        }
        if u.hp < 100 || tracing_policies {
            s += self.wounded_combat_recovery_bonus(
                u,
                meta,
                owner,
                tables,
                names,
                tracing_policies,
                has_policies,
                no_attached,
            );
        }
        s
    }

    fn strategic_shortage_penalty(&self, pid: usize, resource: impl AsName) -> i32 {
        self.players[pid]
            .strategic_resource_shortages
            .get(&resource.as_name())
            .copied()
            .unwrap_or(0)
            .clamp(0, 20)
    }

    /// Harbors, coastal City Centers, and owned water plots remove the
    /// embark/disembark surcharge. A pillaged unowned Harbor does not.
    ///
    /// Shipped Civ VI (`Base/Assets/Gameplay/Data/GlobalParameters.xml:402`
    /// `MOVEMENT_EMBARK_COST = 2`, `Districts.xml:43,47,63` `FreeEmbark="true"`,
    /// and arm64 `GameCore_XP2.dll` `0xaec83c` + `0x82450c` + `0xa8c880`):
    /// `0x82450c` (`InitializePlotFlags`) sets domain flag bit `0x1` on every
    /// owned water plot (`Plot::IsWater()` with `HasOwnershipData()`, covering
    /// Coast, Ocean, Lake, and submerged plots regardless of owner diplomacy),
    /// causing `0xaec83c` (disembark) to return early with zero surcharge.
    /// Unowned water lacks ownership data and always pays `+2`. Embarking from
    /// land into water only queries `embarkation_facility_at` on the land
    /// origin, so open land -> owned water still pays `+2`.
    pub(super) fn embarkation_facility_at(&self, pos: Pos) -> bool {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return false;
        };
        let tiles = self.map.tiles.values().as_slice();
        let tile = &tiles[index];
        if tile.owner_city.is_some() && self.rules.is_water(tile) {
            return true;
        }
        if self.city_by_pos.get_index(index).is_some() {
            let tables = embark_unit_tables(&self.rules);
            let fallback_nbrs;
            let nbr_slice = match self.map.cached_neighbor_indices() {
                Some(adj) => adj[index].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(index);
                    fallback_nbrs.as_slice()
                }
            };
            return nbr_slice
                .iter()
                .any(|&neighbor| tables.is_water_terrain(tiles[neighbor as usize].terrain));
        }
        !tile.pillaged
            && tile
                .district
                .is_some_and(|district| self.district_is_family(district, crate::name!("harbor")))
    }

    /// Whether embarking from land `from` into water `to` waives the `+2`
    /// `MOVEMENT_EMBARK_COST` surcharge via Civ VI's `FreeEmbark` check.
    ///
    /// Shipped Civ VI (`Base/Assets/Gameplay/Data/Districts.xml:47,63` and
    /// `DLC/Expansion2/Data/Expansion2_Districts_Major.xml:12`: `FreeEmbark="true"`
    /// on `DISTRICT_HARBOR`, `DISTRICT_ROYAL_NAVY_DOCKYARD`, `DISTRICT_COTHON`;
    /// arm64 `GameCore_XP2.dll` `0xaec760..0xaec7cc`): at `0xaec79c`, when the
    /// water destination has a district (`0xa8c700` `GetDistrictType != -1`,
    /// covering both complete Harbors and incomplete Harbor foundations),
    /// `0xaec7a4` loads `[x19, #0x8]` (`from_plot`) instead of `[x19, #0x10]`
    /// (`to_plot`) before calling `0xa8c750` (`IsDistrictComplete`, byte
    /// `[District + 0x400]`), then reads `DistrictInfo[to_type].FreeEmbark`
    /// (bit 9 of `[DistrictInfo + 0xe0]`). Embarking from open land or an
    /// incomplete land district into a Harbor still pays `+2`, while embarking
    /// from any complete land district into a Harbor waives `+2`.
    #[inline]
    pub(super) fn land_district_embarks_free_into_harbor(&self, from: &Tile, to: &Tile) -> bool {
        from.district.is_some()
            && to
                .district
                .or_else(|| to.district_foundation.as_ref().map(|f| f.district))
                .is_some_and(|district| self.district_is_family(district, crate::name!("harbor")))
    }
}

#[cfg(test)]
mod owned_water_disembark_tests {
    use super::*;

    fn coastal_disembark_game() -> (Game, Pos, Pos, Pos, u32) {
        let mut game = Game::new_full(2, 24, 18, 42, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.map.clear_rivers();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.owner_city = None;
            tile.district = None;
            tile.road = 0;
            tile.cliff_edges = [false; 6];
        }
        game.current = 0;
        let city_pos = crate::hex::offset_to_axial(6, 6);
        let land = crate::hex::offset_to_axial(7, 6);
        let coast = crate::hex::offset_to_axial(8, 6);
        game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
        let cid = game.place_city(0, city_pos, Some("Port".into()));
        game.players[0].techs.insert(crate::name!("shipbuilding"));
        game.players[0].techs.insert(crate::name!("square_rigging"));
        game.players[1].techs.insert(crate::name!("shipbuilding"));
        game.players[1].techs.insert(crate::name!("square_rigging"));
        (game, city_pos, land, coast, cid)
    }

    #[test]
    fn owned_water_waives_disembark_surcharge_while_unowned_water_and_open_embark_still_pay() {
        let (mut game, _city_pos, land, coast, cid) = coastal_disembark_game();

        // Unowned coast still pays the +2 disembark surcharge (1 terrain + 2 = 3).
        game.map.tiles.get_mut(&coast).unwrap().owner_city = None;
        let warrior_unowned = game.spawn_test_unit("warrior", 0, coast);
        assert_eq!(game.unit_step_cost(warrior_unowned, coast, land), 3.0);
        game.remove_unit(warrior_unowned);

        // Owned coast (own or foreign border) waives the +2 disembark surcharge
        // (`GameCore_XP2.dll` 0xaec83c + 0x82450c), leaving terrain cost 1.0,
        // and still pre-clamps moves to land max (`min(3, 2) - 1 = 1.0`).
        game.map.tiles.get_mut(&coast).unwrap().owner_city = Some(cid);
        let warrior_own = game.spawn_test_unit("warrior", 0, coast);
        assert_eq!(game.unit_step_cost(warrior_own, coast, land), 1.0);
        let reach_rem = game
            .flow(warrior_own, coast, 3.0)
            .into_iter()
            .find(|(pos, _)| *pos == land)
            .map(|(_, rem)| rem);
        assert_eq!(reach_rem, Some(1.0));
        game.apply(
            0,
            &Action::MoveTo {
                unit: warrior_own,
                to: land,
            },
        )
        .unwrap();
        assert_eq!(game.units[&warrior_own].moves_left, 1.0);

        // Embarking from open land into owned water still pays +2 (`0xaec6a8`).
        let open_land = crate::hex::offset_to_axial(8, 5);
        game.map.tiles.get_mut(&open_land).unwrap().terrain = crate::name!("grassland");
        let horse = game.spawn_test_unit("horseman", 0, open_land);
        assert_eq!(game.unit_step_cost(horse, open_land, coast), 3.0);

        // Enemy disembarking from another civ's owned coast also gets the waiver.
        game.at_war.insert(pair(0, 1));
        game.remove_unit(warrior_own);
        let invader = game.spawn_test_unit("warrior", 1, coast);
        assert_eq!(game.unit_step_cost(invader, coast, land), 1.0);
    }

    #[test]
    fn complete_land_district_embarking_into_harbor_waives_surcharge() {
        // Shipped arm64 `GameCore_XP2.dll` `0xaec760..0xaec7cc` (`0xaec7a4`
        // checks `IsDistrictComplete(from_plot)` instead of `to_plot` when
        // reading `to_district.FreeEmbark`):
        // - Open land -> Harbor pays +2 (cost 3.0)
        // - Incomplete land district foundation -> Harbor pays +2 (cost 3.0)
        // - Complete non-Harbor land district -> Harbor (complete OR foundation)
        //   waives +2 (cost 1.0) consistently across `unit_step_cost`, `flow`,
        //   and `apply(Action::MoveTo)`.
        let (mut game, _city_pos, land, coast, _cid) = coastal_disembark_game();
        game.map.tiles.get_mut(&coast).unwrap().district = Some(crate::name!("harbor"));

        // 1. Open land -> complete Harbor pays +2 (cost 3.0).
        let horse_open = game.spawn_test_unit("horseman", 0, land);
        assert_eq!(game.unit_step_cost(horse_open, land, coast), 3.0);
        game.remove_unit(horse_open);

        // 2. Incomplete land district foundation -> complete Harbor still pays +2.
        game.map.tiles.get_mut(&land).unwrap().district_foundation =
            Some(crate::world::DistrictFoundation {
                district: crate::name!("campus"),
                cost: 54.0,
            });
        let horse_found = game.spawn_test_unit("horseman", 0, land);
        assert_eq!(game.unit_step_cost(horse_found, land, coast), 3.0);
        game.remove_unit(horse_found);

        // 3. Complete non-Harbor land district -> complete Harbor waives +2 (cost 1.0).
        let land_tile = game.map.tiles.get_mut(&land).unwrap();
        land_tile.district_foundation = None;
        land_tile.district = Some(crate::name!("campus"));
        let horse_complete = game.spawn_test_unit("horseman", 0, land);
        assert_eq!(game.unit_step_cost(horse_complete, land, coast), 1.0);
        let reach_rem = game
            .flow(horse_complete, land, 4.0)
            .into_iter()
            .find(|(pos, _)| *pos == coast)
            .map(|(_, rem)| rem);
        // Pre-clamp `min(4.0, 3.0) - 1.0 = 2.0` matches `civvis-t12-20261222T134952Z`
        // t170 (Industrial Zone -> Harbor) and `154244Z` t127 (Campus -> Harbor).
        assert_eq!(reach_rem, Some(2.0));
        game.apply(
            0,
            &Action::MoveTo {
                unit: horse_complete,
                to: coast,
            },
        )
        .unwrap();
        assert_eq!(game.units[&horse_complete].moves_left, 2.0);
        game.remove_unit(horse_complete);

        // 4. Complete land district -> incomplete Harbor foundation ALSO waives +2
        // (`civvis-t12-20261222T190129Z` t138 Theater -> Harbor dc=False: 5 -> 4).
        let coast_tile = game.map.tiles.get_mut(&coast).unwrap();
        coast_tile.district = None;
        coast_tile.district_foundation = Some(crate::world::DistrictFoundation {
            district: crate::name!("harbor"),
            cost: 54.0,
        });
        let horse_harbor_found = game.spawn_test_unit("horseman", 0, land);
        assert_eq!(game.unit_step_cost(horse_harbor_found, land, coast), 1.0);
        let reach_rem_found = game
            .flow(horse_harbor_found, land, 4.0)
            .into_iter()
            .find(|(pos, _)| *pos == coast)
            .map(|(_, rem)| rem);
        assert_eq!(reach_rem_found, Some(2.0));
    }
}
