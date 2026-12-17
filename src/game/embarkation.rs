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
    flags: u8,
}

impl Default for EmbarkUnitMeta {
    fn default() -> Self {
        Self {
            base_strength: 1.0,
            maintenance_resource: None,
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
}

type CivCombatSpecial = (u64, Box<str>, u8, f64);
type GovCombatEntry = (u64, Box<str>, f64, bool);

pub(crate) struct EmbarkUnitTables {
    unit_meta: Vec<EmbarkUnitMeta>,
    pub(super) unit_religious_combat_exempt: Vec<bool>,
    terrain_water: Vec<bool>,
    adj_combat: Vec<f64>,
    promo_combat_all: Vec<f64>,
    promo_no_wounded_penalty: Vec<f64>,
    policy_friendly_combat: Vec<f64>,
    policy_wounded_reduction: Vec<f64>,
    friendly_combat_cards: Box<[(Name, f64)]>,
    wounded_reduction_cards: Box<[(Name, f64)]>,
    any_policy_friendly_combat: bool,
    any_policy_wounded_reduction: bool,
    pub(super) belief_combat_bonuses: Vec<(f64, f64)>,
    combat_belief_cards: Box<[Name]>,
    building_levied_cs: Vec<f64>,
    any_levied_cs_building: bool,
    prince_cs: Option<(f64, f64)>,
    deity_cs: Option<(f64, f64)>,
    /// Only Civ VI civs (`uses_civ6_mechanics`) with `ability == "taxis"` (`bit 0`),
    /// `"gifts_for_the_tlatoani"` (`bit 1`), `"Mongolia"` (`bit 2`), or non-zero
    /// `effects["combat_strength"]`, paired with an 8-byte inline prefix for
    /// zero-`memcmp` lookups.
    civ_combat_special: Box<[CivCombatSpecial]>,
    /// Bitmask over `(civ.as_bytes()[0] & 63)` for entries in `civ_combat_special`.
    civ_combat_first_mask: u64,
    /// Only governments with non-zero `effects.combat_strength`, plus `is_oligarchy`,
    /// paired with an 8-byte inline prefix for zero-`memcmp` lookups.
    gov_combat: Box<[GovCombatEntry]>,
    /// Bitmask over `(gov.as_bytes()[0] & 63)` for entries in `gov_combat`.
    gov_combat_first_mask: u64,
    /// `(name, human_combat_strength, ai_combat_strength)` across all ruleset difficulties.
    difficulty_cs: Box<[(Box<str>, f64, f64)]>,
    /// Unit promotion class (`Name`) indexed by unit `Name::id()`.
    unit_promo_class: Vec<Option<Name>>,
    golden_gate_bridge: Name,
    any_belief_combat_bonus: bool,
    any_adj_combat: bool,
    has_taxis_effect: bool,
    has_tlatoani_effect: bool,
    grants_taxis: bool,
    grants_tlatoani: bool,
}

#[inline]
fn str_prefix_u64(s: &str) -> u64 {
    let bytes = s.as_bytes();
    if bytes.len() >= 8 {
        u64::from_le_bytes(bytes[..8].try_into().unwrap())
    } else {
        let mut buf = [0u8; 8];
        buf[..bytes.len()].copy_from_slice(bytes);
        u64::from_le_bytes(buf)
    }
}

#[inline]
fn str_eq_with_prefix(
    candidate: &str,
    candidate_prefix: u64,
    query: &str,
    query_prefix: u64,
) -> bool {
    candidate.len() == query.len()
        && candidate_prefix == query_prefix
        && (query.len() <= 8 || candidate.as_bytes()[8..] == query.as_bytes()[8..])
}

impl EmbarkUnitTables {
    const CIV_TAXIS: u8 = 1;
    const CIV_TLATOANI: u8 = 2;
    const CIV_MONGOLIA: u8 = 4;

    fn build(rules: &Rules) -> Self {
        let names = EmbarkationNames::get();
        let adj_effect = names.adjacent_combat_strength;
        let gdr = names.giant_death_robot;
        let mut unit_meta = Vec::new();
        let mut unit_religious_combat_exempt = Vec::new();
        let mut adj_combat = Vec::new();
        let mut unit_promo_class = Vec::new();
        let mut any_adj_combat = false;
        let keshig = crate::name!("keshig");
        for (&name, spec) in &rules.units {
            let id = name.id() as usize;
            if id >= unit_meta.len() {
                unit_meta.resize(id + 1, EmbarkUnitMeta::default());
                unit_religious_combat_exempt.resize(id + 1, false);
                adj_combat.resize(id + 1, 0.0);
                unit_promo_class.resize(id + 1, None);
            }
            let is_land = !matches!(spec.domain.as_deref(), Some("sea" | "air"));
            let religious_exempt = matches!(
                spec.class.as_str(),
                "religious" | "religious_apostle" | "support"
            );
            let mut flags = 0u8;
            if is_land {
                flags |= EmbarkUnitMeta::LAND_UNIT;
                if name != gdr {
                    flags |= EmbarkUnitMeta::EMBARKS_UNIT;
                }
            }
            if matches!(
                spec.promotion_class.as_str(),
                "melee" | "anti_cavalry" | "naval_melee"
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
            unit_meta[id] = EmbarkUnitMeta {
                base_strength: spec.strength.max(1.0),
                maintenance_resource: (spec.resource_maintenance > 0.0)
                    .then_some(spec.requires_resource)
                    .flatten(),
                flags,
            };
            unit_religious_combat_exempt[id] = religious_exempt;
            if !spec.promotion_class.is_empty() {
                unit_promo_class[id] = Some(Name::new(&spec.promotion_class));
            }
            if !spec.effects.is_empty() {
                if let Some(val) = spec.effects.get_name(adj_effect) {
                    adj_combat[id] = val;
                    if val > 0.0 {
                        any_adj_combat = true;
                    }
                }
            }
        }
        let mut terrain_water = Vec::new();
        for (&name, spec) in &rules.terrains {
            if spec.water {
                let id = name.id() as usize;
                if id >= terrain_water.len() {
                    terrain_water.resize(id + 1, false);
                }
                terrain_water[id] = true;
            }
        }
        let mut promo_combat_all = Vec::new();
        let mut promo_no_wounded_penalty = Vec::new();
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
                let id = name.id() as usize;
                if id >= promo_combat_all.len() {
                    promo_combat_all.resize(id + 1, 0.0);
                }
                promo_combat_all[id] = ca;
            }
            if nwp != 0.0 {
                let id = name.id() as usize;
                if id >= promo_no_wounded_penalty.len() {
                    promo_no_wounded_penalty.resize(id + 1, 0.0);
                }
                promo_no_wounded_penalty[id] = nwp;
            }
        }
        let mut policy_friendly_combat = Vec::new();
        let mut policy_wounded_reduction = Vec::new();
        let mut friendly_combat_cards = Vec::new();
        let mut wounded_reduction_cards = Vec::new();
        let mut any_policy_friendly_combat = false;
        let mut any_policy_wounded_reduction = false;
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
                let id = name.id() as usize;
                if id >= policy_friendly_combat.len() {
                    policy_friendly_combat.resize(id + 1, 0.0);
                }
                policy_friendly_combat[id] = fc;
                friendly_combat_cards.push((name, fc));
                any_policy_friendly_combat = true;
            }
            if wr != 0.0 {
                let id = name.id() as usize;
                if id >= policy_wounded_reduction.len() {
                    policy_wounded_reduction.resize(id + 1, 0.0);
                }
                policy_wounded_reduction[id] = wr;
                wounded_reduction_cards.push((name, wr));
                any_policy_wounded_reduction = true;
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
                    str_prefix_u64(gov_name.as_str()),
                    gov_name.as_str().into(),
                    spec.effects.combat_strength,
                    gov_name.as_str() == "oligarchy",
                ));
            }
        }
        let mut civ_combat_special = Vec::new();
        let mut civ_combat_first_mask = 0u64;
        for (civ_name, spec) in &rules.civs {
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
                civ_combat_special.push((
                    str_prefix_u64(civ_name.as_str()),
                    civ_name.as_str().into(),
                    flags,
                    cs,
                ));
            }
        }
        let friendly_city_cs = crate::name!("friendly_city_combat_strength");
        let foreign_city_cs = crate::name!("foreign_city_combat_strength");
        let mut belief_combat_bonuses = Vec::new();
        // Populate in reverse precedence (`worship -> enhancer -> follower -> founder`)
        // to match `Game::belief_spec_for` lookup order identically.
        for map in [
            &rules.beliefs.worship,
            &rules.beliefs.enhancer,
            &rules.beliefs.follower,
            &rules.beliefs.founder,
        ] {
            for (&name, spec) in map {
                let id = name.id() as usize;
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
                if id >= belief_combat_bonuses.len() {
                    if fb != 0.0 || ob != 0.0 {
                        belief_combat_bonuses.resize(id + 1, (0.0, 0.0));
                        belief_combat_bonuses[id] = (fb, ob);
                    }
                } else {
                    belief_combat_bonuses[id] = (fb, ob);
                }
            }
        }
        let mut building_levied_cs = Vec::new();
        let mut any_levied_cs_building = false;
        for (&name, spec) in &rules.buildings {
            if spec.effects.is_empty() {
                continue;
            }
            let val = spec
                .effects
                .get_name(names.levied_unit_combat_strength)
                .unwrap_or(0.0);
            if val != 0.0 {
                let id = name.id() as usize;
                if id >= building_levied_cs.len() {
                    building_levied_cs.resize(id + 1, 0.0);
                }
                building_levied_cs[id] = val;
                any_levied_cs_building = true;
            }
        }
        let mut combat_belief_cards = Vec::new();
        for map in [
            &rules.beliefs.worship,
            &rules.beliefs.enhancer,
            &rules.beliefs.follower,
            &rules.beliefs.founder,
        ] {
            for &name in map.keys() {
                let id = name.id() as usize;
                if belief_combat_bonuses
                    .get(id)
                    .is_some_and(|&(fb, ob)| fb != 0.0 || ob != 0.0)
                    && !combat_belief_cards.contains(&name)
                {
                    combat_belief_cards.push(name);
                }
            }
        }
        let any_belief_combat_bonus = !combat_belief_cards.is_empty();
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
            unit_meta,
            unit_religious_combat_exempt,
            terrain_water,
            adj_combat,
            promo_combat_all,
            promo_no_wounded_penalty,
            policy_friendly_combat,
            policy_wounded_reduction,
            friendly_combat_cards: friendly_combat_cards.into_boxed_slice(),
            wounded_reduction_cards: wounded_reduction_cards.into_boxed_slice(),
            any_policy_friendly_combat,
            any_policy_wounded_reduction,
            belief_combat_bonuses,
            combat_belief_cards: combat_belief_cards.into_boxed_slice(),
            building_levied_cs,
            any_levied_cs_building,
            prince_cs,
            deity_cs,
            civ_combat_special: civ_combat_special.into_boxed_slice(),
            civ_combat_first_mask,
            gov_combat: gov_combat.into_boxed_slice(),
            gov_combat_first_mask,
            difficulty_cs,
            unit_promo_class,
            golden_gate_bridge: names.golden_gate_bridge,
            any_belief_combat_bonus,
            any_adj_combat,
            has_taxis_effect,
            has_tlatoani_effect,
            grants_taxis,
            grants_tlatoani,
        }
    }

    #[inline]
    fn promo_sum(table: &[f64], promotions: &BTreeSet<Name>) -> f64 {
        let mut total = 0.0;
        for &p in promotions {
            if let Some(&val) = table.get(p.id() as usize) {
                total += val;
            }
        }
        total
    }

    #[inline]
    fn policy_sum(table: &[f64], cards: &[(Name, f64)], policies: &BTreeSet<Name>) -> f64 {
        // Scanning `policies` compares interned `u16` IDs directly inside the
        // small BTree leaf without calling `Name::cmp` (which reads global text
        // slots) or indexing `table`.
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
                    if let Some(&val) = table.get(card.id() as usize) {
                        total += val;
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
            .find(|(name, _, _)| name.as_ref() == self.difficulty.as_str())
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
            .filter(|state| state.alive && state.is_minor && !state.is_barbarian)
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
        if let Some((observed_at, embarked)) = unit.host_embarked {
            if observed_at == pos {
                return embarked;
            }
        }
        let tables = embark_unit_tables(&self.rules);
        let embarks = match tables.unit_meta.get(unit.kind.id() as usize) {
            Some(m) => (m.flags & EmbarkUnitMeta::EMBARKS_UNIT) != 0,
            None => self.unit_embarks_fallback(unit.kind),
        };
        embarks
            && self.map.get(pos).is_some_and(|tile| {
                tables
                    .terrain_water
                    .get(tile.terrain.id() as usize)
                    .copied()
                    .unwrap_or(false)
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
            .unit_meta
            .get(unit.kind.id() as usize)
            .map(|m| (m.flags & EmbarkUnitMeta::EMBARKS_UNIT) != 0)
            .unwrap_or_else(|| {
                let domain = self.rules.units[unit.kind].domain.as_deref();
                !matches!(domain, Some("sea" | "air"))
                    && unit.kind != EmbarkationNames::get().giant_death_robot
            });
        move |pos, tile| {
            if let Some((observed_at, embarked)) = observed {
                if observed_at == pos {
                    return embarked;
                }
            }
            embarks
                && tile.is_some_and(|tile| {
                    tables
                        .terrain_water
                        .get(tile.terrain.id() as usize)
                        .copied()
                        .unwrap_or(false)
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
        if !self.owns_civ_unique(u.owner, "Mongolia")
            || self
                .observed_leader_types
                .get(&u.owner)
                .is_some_and(|leader| leader != "LEADER_GENGHIS_KHAN")
        {
            return 0.0;
        }
        // Without a host leader reading, the rules roster's Mongolian leader
        // is Genghis Khan. A host reading overrides that default on clones too.
        let spec = &self.rules.units[u.kind];
        if matches!(
            spec.promotion_class.as_str(),
            "light_cavalry" | "heavy_cavalry"
        ) || u.kind == "keshig"
        {
            3.0
        } else {
            0.0
        }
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

    #[cold]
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
                .filter(|state| state.alive && state.is_minor && !state.is_barbarian)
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
            if tables.any_levied_cs_building {
                let building_levied_cs = &tables.building_levied_cs;
                bonus += self.cities.with_ids_for_owner(patron, |cids| {
                    let mut total = 0.0;
                    for &cid in cids {
                        let c = &self.cities[&cid];
                        for building in &c.buildings {
                            let value = building_levied_cs
                                .get(building.id() as usize)
                                .copied()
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
        if let (Some(minor), Some(suzerain)) = (city_state_origin, minor_suzerain) {
            bonus += self.envoys_at(suzerain, minor) as f64;
        }
        bonus
    }

    pub(super) fn unit_unembarked_strength(&self, u: &Unit) -> f64 {
        let names = EmbarkationNames::get();
        let tables = embark_unit_tables(&self.rules);
        let id = u.kind.id() as usize;
        let meta = tables.unit_meta.get(id).copied().unwrap_or_default();
        let base_strength = meta.base_strength;
        let land_unit = (meta.flags & EmbarkUnitMeta::LAND_UNIT) != 0;
        let maintenance_resource = meta.maintenance_resource;
        let any_adj_combat = tables.any_adj_combat;
        let owner = &self.players[u.owner];
        let mut s = base_strength
            + if let Some(gov) = owner.government.as_deref() {
                if gov
                    .as_bytes()
                    .first()
                    .is_some_and(|&b| (tables.gov_combat_first_mask & (1u64 << (b & 63))) != 0)
                {
                    let gov_prefix = str_prefix_u64(gov);
                    if let Some(&(_, _, bonus, is_oligarchy)) =
                        tables.gov_combat.iter().find(|(prefix, name, _, _)| {
                            str_eq_with_prefix(name.as_ref(), *prefix, gov, gov_prefix)
                        })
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
            + if u.formation > 0 {
                self.unit_formation_bonus(u)
            } else {
                0.0
            }
            + if u.promotions.is_empty() {
                0.0
            } else {
                EmbarkUnitTables::promo_sum(&tables.promo_combat_all, &u.promotions)
            }
            + if self.active_congress_effects.is_empty() {
                0.0
            } else {
                let mut found_a = false;
                let mut found_b = false;
                let mut class_opt: Option<&str> = None;
                for effect in &self.active_congress_effects {
                    if effect.expires <= self.turn
                        || effect.resolution.as_bytes() != b"military_advisory"
                    {
                        continue;
                    }
                    let class = *class_opt.get_or_insert_with(|| {
                        tables
                            .unit_promo_class
                            .get(id)
                            .and_then(|c| c.map(Name::as_str))
                            .unwrap_or_else(|| self.rules.units[u.kind].promotion_class.as_str())
                    });
                    if effect.target == class {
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
            + if tables.any_belief_combat_bonus {
                if let Some(rel) = owner.religion.as_deref() {
                    if (meta.flags & EmbarkUnitMeta::RELIGIOUS_EXEMPT) == 0 {
                        let combat_cards = tables.combat_belief_cards.as_ref();
                        let founder_has_belief = |founder: &Player| {
                            !founder.religion_beliefs.is_empty()
                                && match combat_cards {
                                    [b0, b1] => founder
                                        .religion_beliefs
                                        .iter()
                                        .any(|&b| b == *b0 || b == *b1),
                                    [b0] => founder.religion_beliefs.contains(b0),
                                    _ => founder.religion_beliefs.iter().any(|b| {
                                        tables
                                            .belief_combat_bonuses
                                            .get(b.id() as usize)
                                            .is_some_and(|&(fb, ob)| fb != 0.0 || ob != 0.0)
                                    }),
                                }
                        };
                        let has_combat_belief = if !owner.religion_beliefs.is_empty() {
                            founder_has_belief(owner)
                        } else {
                            self.players
                                .iter()
                                .take(u.owner + 1)
                                .find(|p| p.religion.as_deref() == Some(rel))
                                .is_some_and(founder_has_belief)
                        };
                        if has_combat_belief {
                            self.religious_combat_belief_bonus(u)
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
            + self.handicap_combat_strength_with_tables(u.owner, tables);
        let tracing_policies = self.query_memo.policy_reads_on.get();
        let has_policies = !owner.policies.is_empty();
        let no_attached = owner.attached_modifiers.is_empty();
        let friendly_bonus = if !tracing_policies && has_policies {
            if no_attached {
                if owner.anarchy_turns == 0 && tables.any_policy_friendly_combat {
                    EmbarkUnitTables::policy_sum(
                        &tables.policy_friendly_combat,
                        &tables.friendly_combat_cards,
                        &owner.policies,
                    )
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
                .adj_combat_owners_mask(&self.rules, &tables.adj_combat)
                & (1u64 << bit))
                != 0
        };
        let mut friendly = false;
        if need_adj_scan || need_friendly_scan {
            let mut adj_bonus = 0.0_f64;
            let adj_combat = &tables.adj_combat;
            if let Some(center) = self.map.tiles.index_of(u.pos) {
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
                                let val = adj_combat
                                    .get(other_u.kind.id() as usize)
                                    .copied()
                                    .unwrap_or(0.0);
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
                    }
                }
            } else {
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
                            let val = adj_combat
                                .get(other_u.kind.id() as usize)
                                .copied()
                                .unwrap_or(0.0);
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
                    }
                }
            }
            s += adj_bonus;
        }
        // Collapse the four per-civ checks (Taxis, Gifts for the Tlatoani,
        // flat civ combat_strength, and Mongolian cavalry) into a single
        // civilization lookup while preserving custom modifier-granted abilities.
        let mut checked_taxis = false;
        let mut checked_tlatoani = false;
        if !owner.is_minor && !owner.is_barbarian {
            let civ_str = owner.civ.as_str();
            let (flags, cs) = if civ_str
                .as_bytes()
                .first()
                .is_some_and(|&b| (tables.civ_combat_first_mask & (1u64 << (b & 63))) != 0)
            {
                let civ_prefix = str_prefix_u64(civ_str);
                tables
                    .civ_combat_special
                    .iter()
                    .find(|(prefix, name, _, _)| {
                        str_eq_with_prefix(name.as_ref(), *prefix, civ_str, civ_prefix)
                    })
                    .map_or((0, 0.0), |&(_, _, flags, cs)| (flags, cs))
            } else {
                (0, 0.0)
            };
            if flags != 0 || cs != 0.0 {
                if (flags & EmbarkUnitTables::CIV_TAXIS) != 0 {
                    checked_taxis = true;
                    s += self.taxis_holy_city_strength(u.owner);
                } else if (flags & EmbarkUnitTables::CIV_TLATOANI) != 0 {
                    checked_tlatoani = true;
                    s += self.empire_luxuries(u.owner) as f64;
                }
                s += cs;
                if (flags & EmbarkUnitTables::CIV_MONGOLIA) != 0
                    && (meta.flags & EmbarkUnitMeta::MONGOLIAN_CAVALRY) != 0
                    && self
                        .observed_leader_types
                        .get(&u.owner)
                        .is_none_or(|leader| leader == "LEADER_GENGHIS_KHAN")
                {
                    s += 3.0;
                }
            }
        }
        let owner_is_minor = owner.is_minor;
        let owner_is_minor_or_barb = owner_is_minor || owner.is_barbarian;
        if !checked_taxis
            && owner.religion.is_some()
            && (tables.grants_taxis
                || !no_attached
                || (owner_is_minor_or_barb && tables.has_taxis_effect))
        {
            s += self.taxis_holy_city_strength(u.owner);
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
            s += self.empire_luxuries(u.owner) as f64;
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
            let wounded_penalty = (10.0 - u.hp.clamp(0, 100) as f64 / 10.0).round();
            if !u.promotions.is_empty()
                && EmbarkUnitTables::promo_sum(&tables.promo_no_wounded_penalty, &u.promotions)
                    > 0.0
            {
                s += wounded_penalty;
            }
            if has_policies || tracing_policies {
                let reduction = if !tracing_policies && no_attached {
                    if owner.anarchy_turns == 0 && tables.any_policy_wounded_reduction {
                        EmbarkUnitTables::policy_sum(
                            &tables.policy_wounded_reduction,
                            &tables.wounded_reduction_cards,
                            &owner.policies,
                        )
                    } else {
                        0.0
                    }
                } else {
                    self.policy_effect(u.owner, names.wounded_penalty_reduction_pct)
                };
                s += wounded_penalty * reduction / 100.0;
            }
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

    /// Harbors and coastal City Centers remove the embark/disembark
    /// surcharge. A pillaged Harbor no longer provides that service.
    pub(super) fn embarkation_facility_at(&self, pos: Pos) -> bool {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return false;
        };
        let tiles = self.map.tiles.values().as_slice();
        if self.city_by_pos.get_index(index).is_some() {
            let terrain_water = &embark_unit_tables(&self.rules).terrain_water;
            let fallback_nbrs;
            let nbr_slice = match self.map.cached_neighbor_indices() {
                Some(adj) => adj[index].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(index);
                    fallback_nbrs.as_slice()
                }
            };
            return nbr_slice.iter().any(|&neighbor| {
                terrain_water
                    .get(tiles[neighbor as usize].terrain.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
        }
        let tile = &tiles[index];
        !tile.pillaged
            && tile
                .district
                .is_some_and(|district| self.district_is_family(district, crate::name!("harbor")))
    }
}
