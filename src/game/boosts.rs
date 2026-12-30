//! Boosts: eurekas and inspirations, and the tree progress they buy.
//!
//! Whether a boost's trigger is met (`boost_met`) and how far along it is
//! (`boost_progress`); the turn's `check_boosts`; sharing a technology
//! boost with a team; the credit a boost is worth for a node
//! (`node_boost_credit`); granting random boosts and completing
//! random nodes; and finishing a tree node (`apply_tree_completion`).
//!

use super::*;
use crate::game::city::parks::is_unimproved;
use crate::small_list::SmallList;

pub(in crate::game) mod at_once;

#[derive(Clone)]
enum ParsedBoostTrigger {
    Counter(Box<str>),
    Artifacts,
    Cities,
    Districts,
    SpecialtyDistricts,
    Pop,
    TotalPop,
    Units,
    LandUnits,
    LandUnitLevel,
    Corps,
    Armies,
    CoastalCity,
    War,
    Alliances,
    AllianceLevel,
    Pantheon,
    Religion,
    ReligionCities,
    TradeRoutes,
    Wonders,
    WonderEra,
    GovernmentTier,
    NaturalWonder,
    MetCiv,
    MetCityStates,
    DiscoverContinent,
    AirbaseForeignContinent,
    UnitsOf(Name),
    District(Name),
    /// A building, and the ones civilizations build in its place.
    Building(Name, Vec<Name>),
    Tech(Name),
    Civic(Name),
    ImprovedTiles,
    Improvement(Name),
    ImprovementOnResource(Name),
    ImproveResource {
        resource: Name,
        req_imp: Name,
    },
    GreatPersonOf(Box<str>),
    ThemedBuildings,
    DistrictAppeal(Name),
    BuildingNearMountain {
        building: Name,
        uniques: Vec<Name>,
        host: Name,
    },
    UnitAndImprove {
        unit: Name,
        resource: Name,
        req_imp: Name,
    },
    Unknown,
}

#[derive(Clone)]
struct ParsedNodeBoost {
    node: Name,
    count: i64,
    trigger: ParsedBoostTrigger,
}

const UF_MILITARY: u8 = 1 << 0;
const UF_LAND_MILITARY: u8 = 1 << 1;

struct CachedBoostRules {
    techs: Vec<ParsedNodeBoost>,
    civics: Vec<ParsedNodeBoost>,
    /// What finding a second continent boosts.
    of_a_continent: Vec<Name>,
    by_trigger: crate::fast_map::FastMap<Box<str>, ParsedBoostTrigger>,
    unit_flags: Vec<u8>,
}

thread_local! {
    static BOOST_TURN_SCRATCH: std::cell::RefCell<BoostTurnCache> =
        std::cell::RefCell::new(BoostTurnCache::new());
}

/// The buildings a civilization of its own builds in place of `building`.
fn replacing(rules: &crate::rules::Rules, building: Name) -> Vec<Name> {
    rules
        .buildings
        .iter()
        .filter(|(_, spec)| spec.replaces == Some(building))
        .map(|(&name, _)| name)
        .collect()
}

fn parse_boost_trigger(rules: &crate::rules::Rules, trig: &str) -> ParsedBoostTrigger {
    match trig {
        "kills" | "camps" | "captures" | "barbs_killed" | "received_dow" | "casus_belli"
        | "national_park" | "great_people" => ParsedBoostTrigger::Counter(trig.into()),
        "improvements" => ParsedBoostTrigger::ImprovedTiles,
        "artifacts" => ParsedBoostTrigger::Artifacts,
        "cities" => ParsedBoostTrigger::Cities,
        "districts" => ParsedBoostTrigger::Districts,
        "specialty_districts" => ParsedBoostTrigger::SpecialtyDistricts,
        "pop" => ParsedBoostTrigger::Pop,
        "total_pop" => ParsedBoostTrigger::TotalPop,
        "units" => ParsedBoostTrigger::Units,
        "land_units" => ParsedBoostTrigger::LandUnits,
        "land_unit_level" => ParsedBoostTrigger::LandUnitLevel,
        "corps" => ParsedBoostTrigger::Corps,
        "armies" => ParsedBoostTrigger::Armies,
        "coastal_city" => ParsedBoostTrigger::CoastalCity,
        "war" => ParsedBoostTrigger::War,
        "alliances" => ParsedBoostTrigger::Alliances,
        "alliance_level" => ParsedBoostTrigger::AllianceLevel,
        "pantheon" => ParsedBoostTrigger::Pantheon,
        "religion" => ParsedBoostTrigger::Religion,
        "religion_cities" => ParsedBoostTrigger::ReligionCities,
        "trade_routes" => ParsedBoostTrigger::TradeRoutes,
        "wonders" => ParsedBoostTrigger::Wonders,
        "wonder_era" => ParsedBoostTrigger::WonderEra,
        "government_tier" => ParsedBoostTrigger::GovernmentTier,
        "natural_wonder" => ParsedBoostTrigger::NaturalWonder,
        "met_civ" => ParsedBoostTrigger::MetCiv,
        "met_city_states" => ParsedBoostTrigger::MetCityStates,
        "discover_continent" => ParsedBoostTrigger::DiscoverContinent,
        "airbase_foreign_continent" => ParsedBoostTrigger::AirbaseForeignContinent,
        "themed_buildings" => ParsedBoostTrigger::ThemedBuildings,
        _ => {
            if let Some(t) = trig.strip_prefix("units_of:") {
                ParsedBoostTrigger::UnitsOf(Name::new(t))
            } else if let Some(d) = trig.strip_prefix("district:") {
                ParsedBoostTrigger::District(Name::new(d))
            } else if let Some(bn) = trig.strip_prefix("building:") {
                let name = Name::new(bn);
                ParsedBoostTrigger::Building(name, replacing(rules, name))
            } else if let Some(t) = trig.strip_prefix("tech:") {
                ParsedBoostTrigger::Tech(Name::new(t))
            } else if let Some(c) = trig.strip_prefix("civic:") {
                ParsedBoostTrigger::Civic(Name::new(c))
            } else if let Some(i) = trig.strip_prefix("improvement:") {
                ParsedBoostTrigger::Improvement(Name::new(i))
            } else if let Some(i) = trig.strip_prefix("improvement_on_resource:") {
                ParsedBoostTrigger::ImprovementOnResource(Name::new(i))
            } else if let Some(r) = trig.strip_prefix("improve_resource:") {
                let res_name = Name::new(r);
                let req_imp = rules
                    .resources
                    .get(r)
                    .map(|spec| Name::new(&spec.improvement))
                    .unwrap_or_else(|| crate::name!(""));
                ParsedBoostTrigger::ImproveResource {
                    resource: res_name,
                    req_imp,
                }
            } else if let Some(kind) = trig.strip_prefix("great_person_of:") {
                ParsedBoostTrigger::GreatPersonOf(kind.into())
            } else if trig.starts_with("kill_with:")
                || trig.starts_with("kill_kind:")
                || trig.starts_with("trained:")
            {
                ParsedBoostTrigger::Counter(trig.into())
            } else if let Some(d) = trig.strip_prefix("district_appeal:") {
                ParsedBoostTrigger::DistrictAppeal(Name::new(d))
            } else if let Some(bn) = trig.strip_prefix("building_near_mountain:") {
                let b_name = Name::new(bn);
                let host = rules
                    .buildings
                    .get_interned(b_name)
                    .and_then(|spec| spec.district)
                    .unwrap_or_else(|| crate::name!(""));
                ParsedBoostTrigger::BuildingNearMountain {
                    building: b_name,
                    uniques: replacing(rules, b_name),
                    host,
                }
            } else if let Some(spec) = trig.strip_prefix("unit_and_improve:") {
                if let Some((unit, resource)) = spec.split_once(':') {
                    let req_imp = rules
                        .resources
                        .get(resource)
                        .map(|r| Name::new(&r.improvement))
                        .unwrap_or_else(|| crate::name!(""));
                    ParsedBoostTrigger::UnitAndImprove {
                        unit: Name::new(unit),
                        resource: Name::new(resource),
                        req_imp,
                    }
                } else {
                    ParsedBoostTrigger::Unknown
                }
            } else {
                ParsedBoostTrigger::Unknown
            }
        }
    }
}

#[cold]
#[inline(never)]
fn build_cached_boost_rules(rules: &crate::rules::Rules) -> CachedBoostRules {
    let mut by_trigger: crate::fast_map::FastMap<Box<str>, ParsedBoostTrigger> =
        crate::fast_map::FastMap::default();
    let mut techs = Vec::new();
    for (&node, spec) in &rules.techs {
        if let Some(boost) = &spec.boost {
            let parsed = by_trigger
                .get(boost.trigger.as_str())
                .cloned()
                .unwrap_or_else(|| {
                    let p = parse_boost_trigger(rules, &boost.trigger);
                    by_trigger.insert(boost.trigger.as_str().into(), p.clone());
                    p
                });
            techs.push(ParsedNodeBoost {
                node,
                count: boost.count,
                trigger: parsed,
            });
        }
    }
    let mut civics = Vec::new();
    for (&node, spec) in &rules.civics {
        if let Some(boost) = &spec.boost {
            let parsed = by_trigger
                .get(boost.trigger.as_str())
                .cloned()
                .unwrap_or_else(|| {
                    let p = parse_boost_trigger(rules, &boost.trigger);
                    by_trigger.insert(boost.trigger.as_str().into(), p.clone());
                    p
                });
            civics.push(ParsedNodeBoost {
                node,
                count: boost.count,
                trigger: parsed,
            });
        }
    }
    let mut max_u = 0usize;
    for &u in rules.units.keys() {
        max_u = max_u.max(u.id() as usize + 1);
    }
    let mut unit_flags = vec![0u8; max_u];
    for (&u, spec) in &rules.units {
        if spec.class == "military" {
            let mut f = UF_MILITARY;
            if !matches!(spec.domain.as_deref(), Some("sea") | Some("air")) {
                f |= UF_LAND_MILITARY;
            }
            unit_flags[u.id() as usize] = f;
        }
    }
    let of_a_continent = techs
        .iter()
        .chain(&civics)
        .filter(|entry| matches!(entry.trigger, ParsedBoostTrigger::DiscoverContinent))
        .map(|entry| entry.node)
        .collect();
    CachedBoostRules {
        techs,
        civics,
        of_a_continent,
        by_trigger,
        unit_flags,
    }
}

#[inline]
fn cached_boost_rules(rules: &crate::rules::Rules) -> &CachedBoostRules {
    rules
        .cached_boost_rules
        .get_or_init(|| build_cached_boost_rules(rules))
}

#[inline]
fn with_cached_boost_rules<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&CachedBoostRules) -> R,
) -> R {
    f(cached_boost_rules(rules))
}

#[inline]
fn bump_name_count(counts: &mut Vec<(Name, i64)>, name: Name) {
    for (k, v) in counts.iter_mut() {
        if *k == name {
            *v += 1;
            return;
        }
    }
    counts.push((name, 1));
}

#[inline]
fn get_name_count(counts: &[(Name, i64)], name: Name) -> i64 {
    for &(k, v) in counts {
        if k == name {
            return v;
        }
    }
    0
}

struct BoostTurnCache {
    cities_ready: bool,
    city_count: i64,
    district_count: i64,
    max_pop: i64,
    total_pop: i64,
    wonder_count: i64,
    max_wonder_era: i64,
    specialty_districts: i64,
    has_museum: bool,
    building_counts: Vec<(Name, i64)>,
    district_family_counts: Vec<(Name, i64)>,

    units_ready: bool,
    military_units: i64,
    land_military_units: i64,
    corps: i64,
    armies: i64,
    unit_kind_counts: Vec<(Name, i64)>,

    tiles_ready: bool,
    improved_tiles: i64,
    imp_counts: Vec<(Name, i64)>,
    res_imp_tiles: Vec<(Name, Name)>,
    airbase_continents: Vec<usize>,

    trade_routes: Option<i64>,
}

impl BoostTurnCache {
    /// How many of `building`, or of what a civilization builds in its place.
    fn buildings_like(&self, building: Name, uniques: &[Name]) -> i64 {
        std::iter::once(&building)
            .chain(uniques)
            .map(|&name| get_name_count(&self.building_counts, name))
            .sum()
    }

    fn new() -> Self {
        Self {
            cities_ready: false,
            city_count: 0,
            district_count: 0,
            max_pop: 0,
            total_pop: 0,
            wonder_count: 0,
            max_wonder_era: i64::MIN,
            specialty_districts: 0,
            has_museum: false,
            building_counts: Vec::new(),
            district_family_counts: Vec::new(),
            units_ready: false,
            military_units: 0,
            land_military_units: 0,
            corps: 0,
            armies: 0,
            unit_kind_counts: Vec::new(),
            tiles_ready: false,
            improved_tiles: 0,
            imp_counts: Vec::new(),
            res_imp_tiles: Vec::new(),
            airbase_continents: Vec::new(),
            trade_routes: None,
        }
    }

    fn reset(&mut self) {
        self.cities_ready = false;
        self.building_counts.clear();
        self.district_family_counts.clear();
        self.units_ready = false;
        self.unit_kind_counts.clear();
        self.tiles_ready = false;
        self.improved_tiles = 0;
        self.imp_counts.clear();
        self.res_imp_tiles.clear();
        self.airbase_continents.clear();
        self.trade_routes = None;
    }

    fn ensure_cities(&mut self, g: &Game, pid: usize) {
        if self.cities_ready {
            return;
        }
        self.cities_ready = true;
        self.city_count = 0;
        self.district_count = 0;
        self.max_pop = 0;
        self.total_pop = 0;
        self.wonder_count = 0;
        self.max_wonder_era = i64::MIN;
        self.specialty_districts = 0;
        self.has_museum = false;
        let art_museum = crate::name!("art_museum");
        let arch_museum = crate::name!("archaeological_museum");
        let mut specialty = SmallList::<Name, 16>::new(crate::name!(""));
        g.cities.with_ids_for_owner(pid, |cids| {
            self.city_count = cids.len() as i64;
            for &cid in cids {
                let c = &g.cities[&cid];
                let pop = c.pop as i64;
                if pop > self.max_pop {
                    self.max_pop = pop;
                }
                self.total_pop += pop;
                self.district_count += c.districts.len() as i64;
                for &d in c.districts.keys() {
                    let fam = g.rules.district_family_of(d);
                    bump_name_count(&mut self.district_family_counts, fam);
                    if !specialty.contains(&fam)
                        && g.rules
                            .districts
                            .get_interned(fam)
                            .is_some_and(|spec| spec.specialty)
                    {
                        specialty.push(fam);
                    }
                }
                for &b in &c.buildings {
                    if b == art_museum || b == arch_museum {
                        self.has_museum = true;
                    }
                    bump_name_count(&mut self.building_counts, b);
                }
                if !c.wonders.is_empty() {
                    self.wonder_count += c.wonders.len() as i64;
                    for &w in c.wonders.keys() {
                        let era = g.wonder_boost_era(w.as_str());
                        if era > self.max_wonder_era {
                            self.max_wonder_era = era;
                        }
                    }
                }
            }
        });
        self.specialty_districts = specialty.len() as i64;
    }

    fn ensure_units(&mut self, g: &Game, pid: usize, unit_flags: &[u8]) {
        if self.units_ready {
            return;
        }
        self.units_ready = true;
        self.military_units = 0;
        self.land_military_units = 0;
        self.corps = 0;
        self.armies = 0;
        g.units.with_owner_ids(pid, |uids| {
            for &uid in uids {
                let u = &g.units[&uid];
                let uf = unit_flags.get(u.kind.id() as usize).copied().unwrap_or(0);
                if (uf & UF_MILITARY) != 0 {
                    self.military_units += 1;
                    if (uf & UF_LAND_MILITARY) != 0 {
                        self.land_military_units += 1;
                    }
                }
                if u.formation == 1 && (uf & UF_LAND_MILITARY) != 0 {
                    self.corps += 1;
                }
                if u.formation >= 2 {
                    self.armies += 1;
                }
                bump_name_count(&mut self.unit_kind_counts, u.kind);
            }
        });
    }

    fn ensure_tiles(&mut self, g: &Game, pid: usize) {
        if self.tiles_ready {
            return;
        }
        self.tiles_ready = true;
        let tiles = g.map.tiles.values().as_slice();
        let airstrip = crate::name!("airstrip");
        let aerodrome = crate::name!("aerodrome");
        g.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                for &pos in &g.cities[&cid].owned_tiles {
                    if let Some(idx) = g.map.tiles.index_of(pos) {
                        let tile = &tiles[idx];
                        if tile.pillaged {
                            continue;
                        }
                        if let Some(imp) = tile.improvement.filter(|_| !is_unimproved(tile)) {
                            self.improved_tiles += 1;
                            bump_name_count(&mut self.imp_counts, imp);
                            if let Some(res) = tile.resource {
                                if g.resource_visible_to(pid, res) {
                                    self.res_imp_tiles.push((res, imp));
                                }
                            }
                        }
                        if tile.improvement == Some(airstrip)
                            || tile
                                .district
                                .is_some_and(|d| d == aerodrome || d.starts_with("aerodrome"))
                        {
                            if let Some(cont) = tile.continent {
                                self.airbase_continents.push(cont);
                            }
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod babylon_tests;
#[cfg(test)]
mod eureka_tests;
#[cfg(test)]
mod inspiration_tests;
#[cfg(test)]
mod random_node_tests;
#[cfg(test)]
mod study_switch_tests;
#[cfg(test)]
mod unique_tests;

impl Game {
    /// Pay a Eureka at the price in force when the trigger fires.
    /// Later changes to the world era reprice the technology, while the
    /// beakers in GetResearchProgress stay put (TechTree.lua:1114).
    pub(super) fn grant_eureka(&mut self, pid: usize, tech: Name) {
        if self.eurekas_pay_in_full(pid) {
            if !self.players[pid].techs.contains(&tech) {
                self.learn_from_eureka(pid, tech);
                self.quest_is_met(pid, "trigger_tech_boost", tech.as_str());
            }
            return;
        }
        // A Eureka pays no more than the technology still asks.
        let left = self.science_left(pid, tech);
        let player = &mut self.players[pid];
        if player.techs.contains(&tech) || !player.boosted_techs.insert(tech) {
            return;
        }
        let credit = self.node_boost_credit(pid, tech, true).min(left);
        if self.players[pid].research.as_deref() == Some(tech.as_str()) {
            self.players[pid].research_progress += credit;
        } else if !self.add_to_host_research_bank(pid, tech, credit) {
            let bank = &mut self.players[pid].banked_eurekas;
            let worked = bank.get(&tech).copied().unwrap_or(0.0);
            bank.insert(tech, worked + credit);
        }
        self.kinich_eureka(pid);
        self.quest_is_met(pid, "trigger_tech_boost", tech.as_str());
    }

    /// Babylon's Enuma Anu Enlil: `EFFECT_ADJUST_TECHNOLOGY_BOOST` 100, "Eurekas
    /// provide all of the Science for technologies". Inspirations are ordinary.
    /// BBG removed it, and the Science penalty with it, for one Eureka from each
    /// Library ([`Game::library_eureka`]).
    pub(crate) fn eurekas_pay_in_full(&self, pid: usize) -> bool {
        !self.base_ruleset.uses_bbg() && self.has_ability(pid, "enuma_anu_enlil")
    }

    /// A Eureka that pays in full is the technology, on the spot and whether or
    /// not its prerequisites are known: a rival Babylon held Computers on turn 93
    /// of civvis-20261222T113401Z-cont1 and had no Electricity until 109. In the
    /// logs kept to 2026-12-22 it gained 32 of 101 technologies that way.
    fn learn_from_eureka(&mut self, pid: usize, tech: Name) {
        let player = &mut self.players[pid];
        if !player.techs.insert(tech) {
            return;
        }
        player.boosted_techs.remove(&tech);
        if player.research.as_deref() == Some(tech.as_str()) {
            player.research = None;
            // Science already spent on it is not lost.
            player.research_overflow += std::mem::take(&mut player.research_progress);
        }
        self.note(
            pid,
            "Science",
            format!("learned {} from its Eureka", pretty(tech.as_str())),
            None,
        );
        self.apply_tree_completion(pid, true, &tech, true);
        self.share_team_technology_boost(pid, &tech);
        for city in self.player_city_ids(pid) {
            self.modernize_unit_queue(pid, city);
        }
        self.drop_obsolete_production(pid);
    }

    /// Science waiting on a technology that is not under study: its Eureka,
    /// and what was put into it before the player turned to another.
    pub(crate) fn banked_science(&self, pid: usize, tech: Name) -> f64 {
        let player = &self.players[pid];
        match player.banked_eurekas.get(&tech) {
            Some(&bank) => bank,
            // Legacy saves and exports without a quote carry only the flag.
            None if player.boosted_techs.contains(&tech) => self.node_boost_credit(pid, tech, true),
            None => 0.0,
        }
    }

    /// Culture waiting on a civic that is not under study.
    pub(crate) fn banked_culture(&self, pid: usize, civic: Name) -> f64 {
        let player = &self.players[pid];
        match player.banked_inspirations.get(&civic) {
            Some(&bank) => bank,
            None if player.boosted_civics.contains(&civic) => {
                self.node_boost_credit(pid, civic, false)
            }
            None => 0.0,
        }
    }

    /// Unpaid Science on one missing node. A path spends unassigned overflow
    /// only once. The active bank already includes boosts and any past overflow.
    pub(crate) fn science_left(&self, pid: usize, tech: Name) -> f64 {
        let player = &self.players[pid];
        let active = player.research.as_deref() == Some(tech.as_str());
        if let Some(quote) = self
            .host_research_quotes
            .get(&pid)
            .and_then(|q| q.get(&tech))
        {
            if let (Some(remaining), Some(cost)) = (quote.remaining(), quote.cost) {
                if !active {
                    return remaining;
                }
                // A local rollout may have advanced beyond the snapshot.
                return (cost - player.research_progress).max(0.0);
            }
        }
        let progress = if active {
            player.research_progress
        } else {
            self.banked_science(pid, tech)
        };
        (self.tech_cost(tech.as_str()) - progress).max(0.0)
    }

    /// Unpaid Culture, with the same grant the Civic action will consume.
    pub(crate) fn culture_left(&self, pid: usize, civic: Name) -> f64 {
        let player = &self.players[pid];
        let progress = if player.civic.as_deref() == Some(civic.as_str()) {
            player.civic_progress
        } else {
            self.banked_culture(pid, civic)
        };
        (self.civic_cost(civic.as_str()) - progress).max(0.0)
    }

    /// Price a boost for its recipient, including grants from huts and
    /// Great People on nodes with no ordinary boost row.
    pub(crate) fn node_boost_credit(&self, pid: usize, node: Name, techs: bool) -> f64 {
        let spec = if techs {
            &self.rules.techs[&node]
        } else {
            &self.rules.civics[&node]
        };
        // The live Future tree can assign a different price to the same
        // technology. Use its full cost, even when it is partially researched.
        let quoted = if techs {
            self.host_research_quotes
                .get(&pid)
                .and_then(|quotes| quotes.get(&node))
                .filter(|quote| quote.remaining().is_some())
                .and_then(|quote| quote.cost)
        } else {
            None
        };
        let cost = quoted.unwrap_or_else(|| {
            if techs {
                self.tech_cost(&node)
            } else {
                self.civic_cost(&node)
            }
        });
        if cost <= 0.0 {
            return 0.0;
        }
        if techs && self.eurekas_pay_in_full(pid) {
            return cost;
        }
        // TechTree.GetResearchProgress and CivicsTree.GetCulturalProgress:
        // the base grant is whole points, expressed in 256ths of this cost.
        // Scientific Theory at 372 Science pays 148 -> 101/256 -> 146
        // (civvis-t11-20261206T134125Z t129). Keep any earlier fraction.
        let percent = spec.boost.as_ref().and_then(|b| b.percent).unwrap_or(40.0);
        let base = (cost * percent / 100.0).floor();
        let units = (base * 256.0 / cost).floor();
        let mut bonus = 0.0;
        if self.has_ability(pid, "dynastic_cycle") {
            let amounts = &self.rules.abilities;
            bonus += if techs {
                amounts.trait_technology_boost
            } else {
                amounts.trait_civic_boost
            };
        }
        // The BBG Geneva bonus is on Eurekas at the time they fire, in or out of war.
        if techs
            && self.base_ruleset.uses_bbg()
            && self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Geneva")
        {
            bonus += 5.0;
        }
        // COMMEMORATION_SCIENTIFIC_GA_BOOSTS and its CULTURAL counterpart
        // add ten percentage points in the age when the boost is earned.
        let dedication = if techs {
            "free_inquiry"
        } else {
            "pen_brush_and_voice"
        };
        if self.dedication_active(pid, dedication) {
            bonus += 10.0;
        }
        // Add the percentage-point bonuses after quantizing the base.
        (cost * (units * 100.0 + bonus * 256.0) / 25_600.0).floor()
    }

    /// Eureka (techs) or Inspiration (civics) boosts on `n` random
    /// not-yet-boosted entries.
    pub(super) fn grant_random_boosts(&mut self, pid: usize, n: usize, techs: bool) {
        self.grant_boosts_in_eras(pid, n, techs, [0, usize::MAX]);
    }

    pub(super) fn grant_boosts_in_eras(
        &mut self,
        pid: usize,
        n: usize,
        techs: bool,
        [start, end]: [usize; 2],
    ) {
        if n == 0 {
            return;
        }
        let p = &self.players[pid];
        let (tree, learned, boosted) = if techs {
            (&self.rules.techs, &p.techs, &p.boosted_techs)
        } else {
            (&self.rules.civics, &p.civics, &p.boosted_civics)
        };
        let mut candidates: Vec<Name> = tree
            .iter()
            .filter(|(name, node)| {
                (start..=end).contains(&node.era)
                    && !learned.contains(*name)
                    && !boosted.contains(*name)
            })
            .map(|(name, _)| *name)
            .collect();
        // One scan per award. Preserve the order of the remaining nodes so
        // the same random draw still picks the same technology or civic.
        for _ in 0..n.min(candidates.len()) {
            let name = candidates.remove(self.rng.below(candidates.len()));
            if techs {
                self.grant_eureka(pid, name);
            } else {
                self.grant_civic_inspiration(pid, name);
            }
        }
    }

    /// An Inspiration counts as Culture put into its civic when it is awarded,
    /// even before that civic is selected. Store the same credit for selection
    /// so a change of era cannot reprice past Culture. It pays no more than the
    /// civic still asks.
    pub(super) fn grant_civic_inspiration(&mut self, pid: usize, node: Name) {
        let left = self.culture_left(pid, node);
        if self.players[pid].civics.contains(&node)
            || !self.players[pid].boosted_civics.insert(node)
        {
            return;
        }
        let credit = self.node_boost_credit(pid, node, false).min(left);
        self.count_culture_spent(pid, credit);
        let player = &mut self.players[pid];
        if player.civic.as_deref() == Some(node.as_str()) {
            player.civic_progress += credit;
        } else {
            let bank = &mut player.banked_inspirations;
            let worked = bank.get(&node).copied().unwrap_or(0.0);
            bank.insert(node, worked + credit);
        }
        self.quest_is_met(pid, "trigger_civic_boost", node.as_str());
    }

    /// Civ VI teams do not pool Science. Completing a technology instead
    /// grants its normal Eureka to every teammate who neither owns nor has
    /// already boosted it; an actively researched node receives the progress
    /// immediately.
    pub(super) fn share_team_technology_boost(&mut self, source: usize, technology: &str) {
        let recipients: Vec<usize> = self
            .team_members(source)
            .into_iter()
            .filter(|recipient| {
                *recipient != source
                    && self.players[*recipient].alive
                    && !self.players[*recipient]
                        .techs
                        .contains(&Name::new(technology))
                    && !self.players[*recipient]
                        .boosted_techs
                        .contains(&Name::new(technology))
            })
            .collect();
        for recipient in recipients {
            self.grant_eureka(recipient, Name::new(technology));
            self.note(
                recipient,
                "Science",
                format!(
                    "received the {} Eureka from teammate {}",
                    pretty(technology),
                    self.civ_name(source)
                ),
                None,
            );
        }
    }

    pub(super) fn apply_tree_completion(
        &mut self,
        pid: usize,
        technology: bool,
        node: &str,
        first: bool,
    ) {
        self.compare_every_district_family(pid);
        let effects = if technology {
            // A free technology can skip selection altogether.
            self.players[pid].banked_eurekas.remove(&Name::new(node));
            self.rules.techs[node].effects.clone()
        } else {
            self.players[pid]
                .banked_inspirations
                .remove(&Name::new(node));
            self.players[pid].policy_clock.civic = Some(self.turn);
            self.rules.civics[node].effects.clone()
        };
        *self.players[pid]
            .counters
            .entry(format!("tree_completions:{node}"))
            .or_insert(0) += 1;
        if !technology && first && node == "early_empire" {
            self.reconcile_closed_border_units(None);
            self.trajans_column_at_early_empire(pid);
        }
        if !technology && first && node == "diplomatic_service" {
            self.recall_delegations(pid);
        }
        if !technology && first && self.players[pid].is_major() {
            self.lay_antiquities_for(node);
        }
        if first {
            self.better_roads_for_a_new_era(pid, technology, node);
            self.note_era_first_tree_node(pid, technology, node);
            if technology {
                self.pay_sejong_for_an_era(pid, node);
            } else if node == "defensive_tactics" {
                self.defensive_tactics_bring_a_spy(pid);
            }
            if let Some(&grant) = effects.get("urban_defenses").filter(|&&grant| grant > 0.0) {
                let total = self.tree_effect(pid, "urban_defenses");
                // The node is already recorded. Only grant the new capacity
                // on the first transition to an active Urban Defenses effect.
                if total > 0.0 && total <= grant {
                    self.grant_urban_defenses(pid);
                }
            }
        }
        if first {
            if !technology {
                self.retire_civic_policies(pid, node);
                if node == "code_of_laws" {
                    self.caesar_adopts_code_of_laws(pid);
                }
            }
            self.players[pid].envoys_free +=
                effects.get("free_envoys").copied().unwrap_or(0.0) as i64;
            let hwarang = !technology
                && node == "feudalism"
                && self.league_seondeok(pid)
                && !self.host_gives_to(pid);
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) +=
                effects.get("governor_titles").copied().unwrap_or(0.0) as i64 + i64::from(hwarang);
            if technology {
                if node == "castles" {
                    self.castles_bring_a_spy(pid);
                }
                let titles = self.leader_governor_titles(pid, node);
                if titles > 0 {
                    *self.players[pid]
                        .counters
                        .entry("district_governor_titles".to_string())
                        .or_insert(0) += titles;
                }
            }
            let points = effects
                .get("diplomatic_victory_points")
                .copied()
                .unwrap_or(0.0) as i64;
            self.players[pid].dvp += points;
            self.tally_dvp(pid, "tech_or_civic", points);
        }
        let first_civic_title = !technology
            && first
            && self
                .rules
                .civics
                .get(node)
                .is_some_and(|spec| spec.governor_title > 0);
        if !first_civic_title {
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += effects
                .get("governor_titles_per_completion")
                .copied()
                .unwrap_or(0.0) as i64;
        }
        let favor = effects
            .get("diplomatic_favor_per_completion")
            .copied()
            .unwrap_or(0.0);
        *self.players[pid]
            .counters
            .entry("diplomatic_favor".to_string())
            .or_insert(0) += favor as i64;
        self.players[pid].diplomatic_favor += favor;
        if self.players[pid].dvp >= DIPLOMATIC_VICTORY_POINTS {
            self.set_winner(pid, "diplomatic");
        }
        if technology && first && node == "pottery" {
            self.grant_nihithaw_trader(pid);
        }
        if first {
            self.others_are_helped_to(pid, technology, Name::new(node));
        }
    }

    /// EXPERIMENT, never merged: which of four groups of boosts this seat is given,
    /// one bit each: half the seats at a table of ten or more, by a hash of seed and
    /// seat, in the real game only.
    fn exp_given_boosts(&self, pid: usize) -> u64 {
        if self.planning_role != PlanningRole::Off
            || self.players.iter().filter(|p| p.is_major()).count() < 10
        {
            return 0;
        }
        let mut x = self.seed.wrapping_mul(16).wrapping_add(pid as u64);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (x ^ (x >> 31)) & 15
    }

    /// EXPERIMENT, never merged: 0 the trigger mostly comes a few turns late, 1 it
    /// asks for units, 2 for something built or a Great Person, 3 anything else.
    fn exp_boost_group(node: &str) -> u64 {
        match node {
            "engineering"
            | "cold_war"
            | "civil_service"
            | "games_recreation"
            | "recorded_history"
            | "state_workforce"
            | "the_enlightenment"
            | "mercenaries"
            | "mercantilism"
            | "writing"
            | "urbanization"
            | "mass_media"
            | "social_media"
            | "nationalism"
            | "robotics"
            | "computers"
            | "celestial_navigation"
            | "masonry" => 0,
            "shipbuilding" | "exploration" | "metal_casting" | "replaceable_parts"
            | "siege_tactics" | "scorched_earth" | "mobilization" | "advanced_flight"
            | "machinery" | "electricity" | "composites" | "lasers" | "combined_arms" => 1,
            "construction"
            | "irrigation"
            | "feudalism"
            | "cartography"
            | "gunpowder"
            | "steam_power"
            | "divine_right"
            | "buttress"
            | "drama_poetry"
            | "natural_history"
            | "satellites"
            | "sanitation"
            | "synthetic_materials"
            | "advanced_ballistics"
            | "globalization"
            | "rapid_deployment"
            | "radio"
            | "education"
            | "humanism"
            | "military_engineering"
            | "economics"
            | "ballistics"
            | "flight" => 2,
            _ => 3,
        }
    }

    /// EXPERIMENT, never merged: the open technologies and civics whose boost is given.
    fn exp_boosts_due(
        &self,
        pid: usize,
        groups: u64,
        rules: &crate::rules::Rules,
    ) -> (Vec<Name>, Vec<Name>) {
        let p = &self.players[pid];
        let parsed = cached_boost_rules(rules);
        let given = |node: &Name| groups >> Self::exp_boost_group(node.as_str()) & 1 == 1;
        let techs = parsed.techs.iter().map(|entry| entry.node);
        let civics = parsed.civics.iter().map(|entry| entry.node);
        (
            techs
                .filter(|node| {
                    given(node)
                        && !p.techs.contains(node)
                        && !p.boosted_techs.contains(node)
                        && rules.techs[node]
                            .requires
                            .iter()
                            .all(|r| p.techs.contains(&Name::new(r)))
                })
                .collect(),
            civics
                .filter(|node| {
                    given(node)
                        && !p.civics.contains(node)
                        && !p.boosted_civics.contains(node)
                        && rules.civics[node]
                            .requires
                            .iter()
                            .all(|r| p.civics.contains(&Name::new(r)))
                })
                .collect(),
        )
    }

    pub(super) fn check_boosts(&mut self, pid: usize) {
        if self.players[pid].is_minor {
            return;
        }
        let rules = Arc::clone(&self.rules);
        let groups = self.exp_given_boosts(pid);
        if groups != 0 {
            let (techs, civics) = self.exp_boosts_due(pid, groups, &rules);
            for node in techs {
                self.grant_eureka(pid, node);
            }
            for node in civics {
                self.grant_civic_inspiration(pid, node);
            }
        }
        let parsed = cached_boost_rules(&rules);
        BOOST_TURN_SCRATCH.with(|cell| {
            let mut turn_cache = cell.borrow_mut();
            turn_cache.reset();
            for entry in &parsed.techs {
                let p = &self.players[pid];
                if p.techs.contains(&entry.node) || p.boosted_techs.contains(&entry.node) {
                    continue;
                }
                let (have, need) = self.boost_progress_parsed(
                    pid,
                    entry.count,
                    &entry.trigger,
                    &mut turn_cache,
                    &parsed.unit_flags,
                );
                if have >= need {
                    self.grant_eureka(pid, entry.node);
                    self.dedication_trigger(pid, "eureka", 1);
                }
            }
            for entry in &parsed.civics {
                let p = &self.players[pid];
                if p.civics.contains(&entry.node) || p.boosted_civics.contains(&entry.node) {
                    continue;
                }
                let (have, need) = self.boost_progress_parsed(
                    pid,
                    entry.count,
                    &entry.trigger,
                    &mut turn_cache,
                    &parsed.unit_flags,
                );
                if have >= need {
                    self.grant_civic_inspiration(pid, entry.node);
                    self.dedication_trigger(pid, "inspiration", 1);
                }
            }
        });
    }

    fn boost_progress_parsed(
        &self,
        pid: usize,
        n: i64,
        trigger: &ParsedBoostTrigger,
        cache: &mut BoostTurnCache,
        unit_flags: &[u8],
    ) -> (i64, i64) {
        let p = &self.players[pid];
        let flag = |met: bool| (i64::from(met), 1);
        match trigger {
            ParsedBoostTrigger::Counter(key) => (
                if p.counters.rules().is_empty() {
                    0
                } else {
                    p.counters.rules().get(key.as_ref()).copied().unwrap_or(0)
                },
                n,
            ),
            ParsedBoostTrigger::Artifacts => (
                if !p.counters.has_great_work_rules() {
                    0
                } else {
                    p.counters
                        .rules()
                        .get("great_work:artifact")
                        .copied()
                        .unwrap_or(0)
                },
                n,
            ),
            ParsedBoostTrigger::Cities => {
                cache.ensure_cities(self, pid);
                (cache.city_count, n)
            }
            ParsedBoostTrigger::Districts => {
                cache.ensure_cities(self, pid);
                (cache.district_count, n)
            }
            ParsedBoostTrigger::SpecialtyDistricts => {
                cache.ensure_cities(self, pid);
                (cache.specialty_districts, n)
            }
            ParsedBoostTrigger::Pop => {
                cache.ensure_cities(self, pid);
                (cache.max_pop, n)
            }
            ParsedBoostTrigger::TotalPop => {
                cache.ensure_cities(self, pid);
                (cache.total_pop, n)
            }
            ParsedBoostTrigger::Units => {
                cache.ensure_units(self, pid, unit_flags);
                (cache.military_units, n)
            }
            ParsedBoostTrigger::LandUnitLevel => (self.land_unit_promotions(pid, unit_flags), n),
            ParsedBoostTrigger::LandUnits => {
                cache.ensure_units(self, pid, unit_flags);
                (cache.land_military_units, n)
            }
            ParsedBoostTrigger::Corps => {
                cache.ensure_units(self, pid, unit_flags);
                (cache.corps, n)
            }
            ParsedBoostTrigger::Armies => {
                cache.ensure_units(self, pid, unit_flags);
                (cache.armies, n)
            }
            ParsedBoostTrigger::CoastalCity => flag(self.boost_has_coastal_city(pid)),
            ParsedBoostTrigger::War => flag(
                self.players
                    .iter()
                    .any(|o| o.id != pid && !o.is_barbarian && self.is_at_war(pid, o.id)),
            ),
            ParsedBoostTrigger::Alliances => (
                p.alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .count() as i64,
                n,
            ),
            ParsedBoostTrigger::AllianceLevel => (
                p.alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .map(|alliance| alliance.level as i64)
                    .max()
                    .unwrap_or(i64::MIN),
                n,
            ),
            ParsedBoostTrigger::Pantheon => flag(p.pantheon.is_some()),
            ParsedBoostTrigger::Religion => flag(p.religion.is_some()),
            ParsedBoostTrigger::ReligionCities => (
                p.religion
                    .as_deref()
                    .map(|religion| {
                        self.cities
                            .values()
                            .filter(|c| self.city_religion(c) == Some(religion))
                            .count() as i64
                    })
                    .unwrap_or(0),
                n,
            ),
            ParsedBoostTrigger::TradeRoutes => {
                let count = *cache.trade_routes.get_or_insert_with(|| {
                    self.routes
                        .iter()
                        .filter(|route| route.owner == pid && route.ends > self.turn)
                        .count() as i64
                });
                (count, n)
            }
            ParsedBoostTrigger::Wonders => {
                cache.ensure_cities(self, pid);
                (cache.wonder_count, n)
            }
            ParsedBoostTrigger::WonderEra => {
                cache.ensure_cities(self, pid);
                (cache.max_wonder_era, n)
            }
            ParsedBoostTrigger::GovernmentTier => flag(self.governs_at_tier(pid, n)),
            ParsedBoostTrigger::NaturalWonder => flag(!p.discovered_natural_wonders.is_empty()),
            ParsedBoostTrigger::MetCiv => flag(self.players.iter().any(|other| {
                other.id != pid && other.alive && other.is_major() && p.met.contains(&other.id)
            })),
            ParsedBoostTrigger::MetCityStates => (self.boost_met_city_states_count(pid), n),
            ParsedBoostTrigger::DiscoverContinent => flag(self.boost_discovered_continent(pid)),
            ParsedBoostTrigger::AirbaseForeignContinent => {
                let home = self.home_continent(pid);
                let have = if let Some(home_c) = home {
                    cache.ensure_tiles(self, pid);
                    cache
                        .airbase_continents
                        .iter()
                        .filter(|&&c| c != home_c)
                        .count() as i64
                } else {
                    0
                };
                (have, 1)
            }
            ParsedBoostTrigger::UnitsOf(kind) => {
                cache.ensure_units(self, pid, unit_flags);
                let own = self.player_unit_replacement(pid, *kind);
                (get_name_count(&cache.unit_kind_counts, own), n)
            }
            ParsedBoostTrigger::District(fam) => {
                cache.ensure_cities(self, pid);
                (get_name_count(&cache.district_family_counts, *fam), n)
            }
            ParsedBoostTrigger::Building(b_name, uniques) => {
                cache.ensure_cities(self, pid);
                (cache.buildings_like(*b_name, uniques), n)
            }
            ParsedBoostTrigger::Tech(t) => flag(p.techs.contains(t)),
            ParsedBoostTrigger::Civic(c) => flag(p.civics.contains(c)),
            ParsedBoostTrigger::ImprovedTiles => {
                cache.ensure_tiles(self, pid);
                (cache.improved_tiles, n)
            }
            ParsedBoostTrigger::Improvement(imp_name) => {
                cache.ensure_tiles(self, pid);
                (get_name_count(&cache.imp_counts, *imp_name), n)
            }
            ParsedBoostTrigger::ImprovementOnResource(imp_name) => {
                (self.built_on_resource(pid, *imp_name), n)
            }
            ParsedBoostTrigger::ImproveResource { resource, req_imp } => {
                cache.ensure_tiles(self, pid);
                let count = cache
                    .res_imp_tiles
                    .iter()
                    .filter(|&&(res, imp)| res == *resource && imp == *req_imp)
                    .count() as i64;
                (count, 1)
            }
            ParsedBoostTrigger::GreatPersonOf(kind) => (
                if p.gp_claimed.is_empty() {
                    0
                } else {
                    p.gp_claimed.get(kind.as_ref()).copied().unwrap_or(0)
                },
                n,
            ),
            ParsedBoostTrigger::ThemedBuildings => {
                let own = self.themes_its_own_halls(pid);
                if p.great_work_pieces.len() < if own { 2 } else { 3 } {
                    return (0, n);
                }
                cache.ensure_cities(self, pid);
                if !cache.has_museum && !own {
                    return (0, n);
                }
                (self.themed_buildings(pid), n)
            }
            ParsedBoostTrigger::DistrictAppeal(fam) => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .flat_map(|cid| self.cities[cid].districts.iter())
                        .filter(|(have, _)| self.district_family(**have) == *fam)
                        .map(|(_, pos)| self.tile_appeal(*pos) as i64)
                        .max()
                        .unwrap_or(i64::MIN)
                }),
                n,
            ),
            ParsedBoostTrigger::BuildingNearMountain {
                building,
                uniques,
                host,
            } => {
                cache.ensure_cities(self, pid);
                if cache.buildings_like(*building, uniques) == 0 {
                    (0, 1)
                } else {
                    flag(self.boost_building_near_mountain(pid, *building, uniques, *host))
                }
            }
            ParsedBoostTrigger::UnitAndImprove {
                unit,
                resource,
                req_imp,
            } => {
                cache.ensure_units(self, pid, unit_flags);
                let own = self.player_unit_replacement(pid, *unit);
                if get_name_count(&cache.unit_kind_counts, own) == 0 {
                    (0, 1)
                } else {
                    cache.ensure_tiles(self, pid);
                    flag(
                        cache
                            .res_imp_tiles
                            .iter()
                            .any(|&(res, imp)| res == *resource && imp == *req_imp),
                    )
                }
            }
            ParsedBoostTrigger::Unknown => (0, 1),
        }
    }

    fn boost_specialty_district_count(&self, pid: usize) -> i64 {
        self.cities.with_ids_for_owner(pid, |cids| {
            let mut seen = SmallList::<Name, 16>::new(crate::name!(""));
            for &cid in cids {
                for &d in self.cities[&cid].districts.keys() {
                    let family = self.district_family(d);
                    if seen.contains(&family) {
                        continue;
                    }
                    if self
                        .rules
                        .districts
                        .get_interned(family)
                        .is_some_and(|spec| spec.specialty)
                    {
                        seen.push(family);
                    }
                }
            }
            seen.len() as i64
        })
    }

    /// `BOOST_TRIGGER_HAVE_GOVERNMENT_TIER` compares the tier of the government
    /// just adopted with the row's own and reads no count of slots, whatever
    /// its text says: with a slot more from the Alhambra or the Forbidden City,
    /// 8 under a Monarchy never brought Computers in the logged games.
    fn governs_at_tier(&self, pid: usize, tier: i64) -> bool {
        !self.in_anarchy(pid)
            && (self.players[pid].government.as_deref())
                .and_then(crate::rules::government_tier)
                .is_some_and(|held| i64::from(held) == tier)
    }

    /// The unit `kind` is a civilization's own version of.
    pub(super) fn replaced_unit(&self, kind: &str) -> Option<&'static str> {
        let base = self.rules.units.get(kind)?.replaces?;
        Some(base.as_str())
    }

    /// `pid` won a fight with a `weapon`: it brought down a unit, or a city or
    /// an Encampment (`BOOST_TRIGGER_KILL_WITH` asks for either). A Hoplite's
    /// victory is a Spearman's too.
    pub(super) fn tally_kill_with(&mut self, pid: usize, weapon: &str) {
        let base = self.replaced_unit(weapon);
        if !self.visibility_suppressed {
            for name in std::iter::once(weapon).chain(base) {
                bump(&mut self.players[pid], &format!("kill_with:{name}"));
            }
            return;
        }
        // A search branch keeps only the count a pending boost still reads.
        if !self.players[pid].is_major() {
            return;
        }
        let kind = base.unwrap_or(weapon);
        let player = &self.players[pid];
        let tech =
            |name: Name| !player.techs.contains(&name) && !player.boosted_techs.contains(&name);
        let civic =
            |name: Name| !player.civics.contains(&name) && !player.boosted_civics.contains(&name);
        let pending = match kind {
            "slinger" => tech(crate::name!("archery")),
            "spearman" => tech(crate::name!("military_tactics")),
            "musketman" => tech(crate::name!("square_rigging")),
            "knight" => tech(crate::name!("military_science")),
            "quadrireme" => civic(crate::name!("naval_tradition")),
            // BBG awards Guidance Systems for a kill by a Fighter. Stock
            // counts a fallen Fighter separately in record_kill.
            "fighter" => {
                let node = crate::name!("guidance_systems");
                tech(node)
                    && self
                        .rules
                        .techs
                        .get_interned(node)
                        .and_then(|spec| spec.boost.as_ref())
                        .is_some_and(|boost| boost.trigger == "kill_with:fighter")
            }
            _ => false,
        };
        if pending {
            bump(&mut self.players[pid], &format!("kill_with:{kind}"));
        }
    }

    /// Sailing asks for a city on the sea: of the first cities in the logged
    /// games that had water beside them, 117 of 117 by the sea brought the
    /// Eureka and 2 of 49 by a lake did. It has to be founded: a city that
    /// comes from another player is left out (`58440` in the installed library).
    fn boost_has_coastal_city(&self, pid: usize) -> bool {
        self.cities.with_ids_for_owner(pid, |cids| {
            (cids.iter().map(|cid| &self.cities[cid]))
                .filter(|city| city.original_owner == pid)
                .any(|city| self.plot_borders(city.pos, |t| self.makes_a_coast(t)))
        })
    }

    /// "Meet 3 city-states": contact, by unit or by city, is the condition.
    /// Seeing the city is only one way to make it. One that has fallen since
    /// was met all the same: 10 logged games had the Inspiration with three met
    /// and two left, and none went without.
    fn boost_met_city_states_count(&self, pid: usize) -> i64 {
        let met = |minor: &&usize| {
            (self.players.get(**minor))
                .is_some_and(|state| state.is_city_state() && !state.is_free_city)
        };
        self.players[pid].met.iter().filter(met).count() as i64
    }

    /// Whether finding a second continent would still boost something: the only boost that
    /// reads which tiles a player has seen.
    fn seeks_a_continent(&self, pid: usize) -> bool {
        let p = &self.players[pid];
        let has = |node: &Name| {
            p.techs.contains(node)
                || p.boosted_techs.contains(node)
                || p.civics.contains(node)
                || p.boosted_civics.contains(node)
        };
        !cached_boost_rules(&self.rules)
            .of_a_continent
            .iter()
            .all(has)
    }

    fn boost_discovered_continent(&self, pid: usize) -> bool {
        let Some(home) = self.home_continent(pid) else {
            return false;
        };
        let p = &self.players[pid];
        let tiles = self.map.tiles.values().as_slice();
        let dense_flat = self.map.sphere().is_none()
            && self.map.tiles.is_complete_dense()
            && matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        if dense_flat {
            let width = self.map.width;
            let height = self.map.height;
            let wraps = self.map.topology == crate::world::Topology::Cylinder;
            let slot_slice = self.map.tiles.slot_slice();
            if width <= 128 && height <= 256 {
                let bits = p.explored.inline_offset_bits();
                let inline_count: usize = bits.iter().map(|w| w.count_ones() as usize).sum();
                if inline_count == p.explored.len() {
                    let row_words = (height as usize) * 2;
                    for (wi, &word) in bits.iter().take(row_words).enumerate() {
                        let mut w = word;
                        if w == 0 {
                            continue;
                        }
                        let row = (wi >> 1) as i32;
                        let col_base = ((wi & 1) << 6) as i32;
                        let row_off = row * width;
                        while w != 0 {
                            let bit = w.trailing_zeros() as i32;
                            w &= w - 1;
                            let mut col = col_base + bit;
                            if col >= width {
                                if wraps {
                                    col %= width;
                                } else {
                                    continue;
                                }
                            }
                            let idx = slot_slice[(row_off + col) as usize] as usize;
                            let tile = &tiles[idx];
                            if tile.continent.is_some() && tile.continent != Some(home) {
                                return true;
                            }
                        }
                    }
                    return false;
                }
            }
            p.explored.iter().any(|&pos| {
                if pos.1 < 0 || pos.1 >= height {
                    return false;
                }
                let mut col = pos.0 + (pos.1 >> 1);
                if wraps {
                    if col < 0 || col >= width {
                        col = col.rem_euclid(width);
                    }
                } else if col < 0 || col >= width {
                    return false;
                }
                let idx = slot_slice[(pos.1 * width + col) as usize] as usize;
                let tile = &tiles[idx];
                tile.continent.is_some() && tile.continent != Some(home)
            })
        } else {
            p.explored.iter().any(|pos| {
                self.map.tiles.index_of(*pos).is_some_and(|idx| {
                    let tile = &tiles[idx];
                    tile.continent.is_some() && tile.continent != Some(home)
                })
            })
        }
    }

    fn boost_building_near_mountain(
        &self,
        pid: usize,
        b_name: Name,
        uniques: &[Name],
        host: Name,
    ) -> bool {
        let mountain = crate::name!("mountain");
        let tiles = self.map.tiles.values().as_slice();
        let cached_nbs = self.map.cached_neighbor_indices();
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().any(|cid| {
                let c = &self.cities[cid];
                c.buildings
                    .iter()
                    .any(|have| *have == b_name || uniques.contains(have))
                    && c.districts.iter().any(|(have, pos)| {
                        self.district_family(*have) == host
                            && if let Some(idx) = self.map.tiles.index_of(*pos) {
                                if let Some(all_nbs) = cached_nbs {
                                    all_nbs[idx]
                                        .as_slice()
                                        .iter()
                                        .any(|&nb| tiles[nb as usize].terrain == mountain)
                                } else {
                                    self.map
                                        .neighbor_indices(idx)
                                        .as_slice()
                                        .iter()
                                        .any(|&nb| tiles[nb as usize].terrain == mountain)
                                }
                            } else {
                                self.nbrs(*pos).iter().any(|nb| {
                                    self.map.get(*nb).is_some_and(|t| t.terrain == mountain)
                                })
                            }
                    })
            })
        })
    }

    /// How often `pid` has built `improvement` on a resource then in sight.
    fn built_on_resource(&self, pid: usize, improvement: Name) -> i64 {
        (self.players[pid].resource_builds.get(&improvement)).map_or(0, |&built| i64::from(built))
    }

    /// Count `improvement`, just built by `pid` at `pos`, for the Eurekas that
    /// ask for one on a resource (`RequiresResource`). The host looks once, as
    /// the improvement goes up. A Mine that stood on Iron before Bronze Working
    /// found it never brings the Wheel's, and neither does a Mine built later on
    /// bare ground.
    pub(super) fn note_built_on_resource(&mut self, pid: usize, improvement: Name, pos: Pos) {
        let in_sight = (self.map.get(pos))
            .and_then(|tile| tile.resource)
            .is_some_and(|resource| self.resource_visible_to(pid, resource));
        if in_sight {
            *(self.players[pid].resource_builds)
                .entry(improvement)
                .or_default() += 1;
        }
    }

    /// Nobody saw the improvements of a board rebuilt from a live game go up.
    /// Take those standing on a resource in sight for built there, but stay one
    /// short of a Eureka the host has not given: one of them was there first.
    pub(crate) fn recall_resource_builds(&mut self, pid: usize) {
        let mut built: BTreeMap<Name, u32> = BTreeMap::new();
        for city in self.player_city_ids(pid) {
            for pos in &self.cities[&city].owned_tiles {
                let Some(tile) = self.map.get(*pos) else {
                    continue;
                };
                if let (Some(improvement), Some(resource)) = (tile.improvement, tile.resource) {
                    if self.resource_visible_to(pid, resource) {
                        *built.entry(improvement).or_default() += 1;
                    }
                }
            }
        }
        let rules = Arc::clone(&self.rules);
        let player = &mut self.players[pid];
        for entry in &cached_boost_rules(&rules).techs {
            let ParsedBoostTrigger::ImprovementOnResource(improvement) = &entry.trigger else {
                continue;
            };
            if player.techs.contains(&entry.node) || player.boosted_techs.contains(&entry.node) {
                continue;
            }
            if let Some(standing) = built.get_mut(improvement) {
                *standing = (*standing).min((entry.count - 1).max(0) as u32);
            }
        }
        built.retain(|_, standing| *standing > 0);
        player.resource_builds = built;
    }

    #[cfg(test)]
    pub(crate) fn boost_met(&self, pid: usize, b: &crate::rules::BoostSpec) -> bool {
        let (have, need) = self.boost_progress(pid, b);
        have >= need
    }

    /// The positive, observable gap for a boost planner. A completed trigger
    /// is not a forecast. Neither is an empty maximum (no alliance, wonder
    /// or qualifying tile), which `boost_progress` represents with `i64::MIN`.
    pub(crate) fn boost_shortfall(have: i64, need: i64) -> Option<i64> {
        need.max(1).checked_sub(have).filter(|&short| short > 0)
    }

    /// How far `pid` stands toward a boost trigger, as `(have, need)`: the
    /// trigger is met exactly when `have >= need`, and `boost_met` is that
    /// one comparison. Every arm of the old boolean maps to a pair — a count
    /// against the row's `count`, an "any city / any wonder" test against
    /// the best single value, a yes/no test as `(0 or 1, 1)` — so the engine
    /// keeps a single definition of "met" and a planner chasing a boost can
    /// read the same arm for how much is left. `improve_resource:` and
    /// `airbase_foreign_continent` need one tile whatever the row's count
    /// says, exactly as before. An unknown trigger is `(0, 1)`: never met.
    ///
    /// Live, `player.counters` is never populated by the mirror, so every
    /// counter-backed arm (`kills`, `barbs_killed`, `kill_with:*`, `camps`,
    /// `captures`, `trained:*`) reads `have = 0` on the host
    /// seat. That is the truthful answer for a chase table: the host itself
    /// says when such a boost fires (`boosted_techs` / `boosted_civics`
    /// arrive already-fired), and until then the chase stays open.
    #[inline]
    fn boost_owned_tiles_where(
        &self,
        pid: usize,
        want: impl Fn(&crate::world::Tile) -> bool,
    ) -> i64 {
        let tiles = self.map.tiles.values().as_slice();
        let mut count = 0i64;
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                for &pos in &self.cities[&cid].owned_tiles {
                    if let Some(idx) = self.map.tiles.index_of(pos) {
                        let tile = &tiles[idx];
                        if !tile.pillaged && want(tile) {
                            count += 1;
                        }
                    }
                }
            }
        });
        count
    }

    pub fn boost_progress(&self, pid: usize, b: &crate::rules::BoostSpec) -> (i64, i64) {
        with_cached_boost_rules(&self.rules, |cached| {
            if let Some(parsed) = cached.by_trigger.get(b.trigger.as_str()) {
                self.boost_progress_single(pid, b.count, parsed, &cached.unit_flags)
            } else {
                let parsed = parse_boost_trigger(&self.rules, b.trigger.as_str());
                self.boost_progress_single(pid, b.count, &parsed, &cached.unit_flags)
            }
        })
    }

    /// BBG's LOC_BOOST_TRIGGER_NATIONALISM counts promotions on one land
    /// combat unit or Spy. A fresh soldier already displays level one.
    fn land_unit_promotions(&self, pid: usize, unit_flags: &[u8]) -> i64 {
        self.units.with_owner_ids(pid, |uids| {
            uids.iter()
                .map(|uid| &self.units[uid])
                .filter(|unit| {
                    unit_flags
                        .get(unit.kind.id() as usize)
                        .is_some_and(|flags| flags & UF_LAND_MILITARY != 0)
                })
                .map(|unit| unit.promotions.len())
                .chain(
                    self.spies
                        .values()
                        .filter(|spy| spy.owner == pid)
                        .map(|spy| spy.promotions.len()),
                )
                .max()
                .unwrap_or(0) as i64
        })
    }

    fn boost_progress_single(
        &self,
        pid: usize,
        n: i64,
        trigger: &ParsedBoostTrigger,
        unit_flags: &[u8],
    ) -> (i64, i64) {
        let p = &self.players[pid];
        let flag = |met: bool| (i64::from(met), 1);
        match trigger {
            ParsedBoostTrigger::Counter(key) => (
                if p.counters.rules().is_empty() {
                    0
                } else {
                    p.counters.rules().get(key.as_ref()).copied().unwrap_or(0)
                },
                n,
            ),
            ParsedBoostTrigger::Artifacts => (
                if !p.counters.has_great_work_rules() {
                    0
                } else {
                    p.counters
                        .rules()
                        .get("great_work:artifact")
                        .copied()
                        .unwrap_or(0)
                },
                n,
            ),
            ParsedBoostTrigger::Cities => (
                self.cities
                    .with_ids_for_owner(pid, |cids| cids.len() as i64),
                n,
            ),
            ParsedBoostTrigger::Districts => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .map(|cid| self.cities[cid].districts.len() as i64)
                        .sum::<i64>()
                }),
                n,
            ),
            ParsedBoostTrigger::SpecialtyDistricts => (self.boost_specialty_district_count(pid), n),
            ParsedBoostTrigger::Pop => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .map(|cid| self.cities[cid].pop as i64)
                        .max()
                        .unwrap_or(0)
                }),
                n,
            ),
            ParsedBoostTrigger::TotalPop => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .map(|cid| self.cities[cid].pop as i64)
                        .sum::<i64>()
                }),
                n,
            ),
            ParsedBoostTrigger::Units => (
                self.units.with_owner_ids(pid, |uids| {
                    uids.iter()
                        .filter(|uid| {
                            (unit_flags
                                .get(self.units[uid].kind.id() as usize)
                                .copied()
                                .unwrap_or(0)
                                & UF_MILITARY)
                                != 0
                        })
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::LandUnitLevel => (self.land_unit_promotions(pid, unit_flags), n),
            ParsedBoostTrigger::LandUnits => (
                self.units.with_owner_ids(pid, |uids| {
                    uids.iter()
                        .filter(|uid| {
                            (unit_flags
                                .get(self.units[uid].kind.id() as usize)
                                .copied()
                                .unwrap_or(0)
                                & UF_LAND_MILITARY)
                                != 0
                        })
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::Corps => (
                self.units.with_owner_ids(pid, |uids| {
                    uids.iter()
                        .filter(|uid| {
                            let unit = &self.units[uid];
                            let flags = unit_flags.get(unit.kind.id() as usize);
                            unit.formation == 1
                                && flags.is_some_and(|flags| flags & UF_LAND_MILITARY != 0)
                        })
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::Armies => (
                self.units.with_owner_ids(pid, |uids| {
                    uids.iter()
                        .filter(|uid| self.units[uid].formation >= 2)
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::CoastalCity => flag(self.boost_has_coastal_city(pid)),
            ParsedBoostTrigger::War => flag(
                self.players
                    .iter()
                    .any(|o| o.id != pid && !o.is_barbarian && self.is_at_war(pid, o.id)),
            ),
            ParsedBoostTrigger::Alliances => (
                p.alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .count() as i64,
                n,
            ),
            ParsedBoostTrigger::AllianceLevel => (
                p.alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .map(|alliance| alliance.level as i64)
                    .max()
                    .unwrap_or(i64::MIN),
                n,
            ),
            ParsedBoostTrigger::Pantheon => flag(p.pantheon.is_some()),
            ParsedBoostTrigger::Religion => flag(p.religion.is_some()),
            ParsedBoostTrigger::ReligionCities => (
                p.religion
                    .as_deref()
                    .map(|religion| {
                        self.cities
                            .values()
                            .filter(|c| self.city_religion(c) == Some(religion))
                            .count() as i64
                    })
                    .unwrap_or(0),
                n,
            ),
            ParsedBoostTrigger::TradeRoutes => (
                self.routes
                    .iter()
                    .filter(|route| route.owner == pid && route.ends > self.turn)
                    .count() as i64,
                n,
            ),
            ParsedBoostTrigger::Wonders => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .map(|cid| self.cities[cid].wonders.len() as i64)
                        .sum::<i64>()
                }),
                n,
            ),
            ParsedBoostTrigger::WonderEra => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .flat_map(|cid| self.cities[cid].wonders.keys())
                        .map(|wonder| self.wonder_boost_era(wonder))
                        .max()
                        .unwrap_or(i64::MIN)
                }),
                n,
            ),
            ParsedBoostTrigger::GovernmentTier => flag(self.governs_at_tier(pid, n)),
            ParsedBoostTrigger::NaturalWonder => flag(!p.discovered_natural_wonders.is_empty()),
            ParsedBoostTrigger::MetCiv => flag(self.players.iter().any(|other| {
                other.id != pid && other.alive && other.is_major() && p.met.contains(&other.id)
            })),
            ParsedBoostTrigger::MetCityStates => (self.boost_met_city_states_count(pid), n),
            ParsedBoostTrigger::DiscoverContinent => flag(self.boost_discovered_continent(pid)),
            ParsedBoostTrigger::AirbaseForeignContinent => {
                let home = self.home_continent(pid);
                let airstrip = crate::name!("airstrip");
                let have = if home.is_some() {
                    self.owned_tiles_where(pid, |tile| {
                        tile.continent.is_some()
                            && tile.continent != home
                            && (tile.improvement == Some(airstrip)
                                || tile.district.is_some_and(|d| d.starts_with("aerodrome")))
                    })
                } else {
                    0
                };
                (have, 1)
            }
            ParsedBoostTrigger::UnitsOf(kind) => {
                let own = self.player_unit_replacement(pid, *kind);
                let held = self.units.with_owner_ids(pid, |uids| {
                    uids.iter()
                        .filter(|uid| self.units[uid].kind == own)
                        .count() as i64
                });
                (held, n)
            }
            ParsedBoostTrigger::District(fam) => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .flat_map(|cid| self.cities[cid].districts.keys())
                        .filter(|have| self.district_family(**have) == *fam)
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::Building(b_name, uniques) => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .flat_map(|cid| self.cities[cid].buildings.iter())
                        .filter(|have| *have == b_name || uniques.contains(have))
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::Tech(t) => flag(p.techs.contains(t)),
            ParsedBoostTrigger::Civic(c) => flag(p.civics.contains(c)),
            ParsedBoostTrigger::ImprovedTiles => (
                self.boost_owned_tiles_where(pid, |tile| !is_unimproved(tile)),
                n,
            ),
            ParsedBoostTrigger::Improvement(imp_name) => (
                self.boost_owned_tiles_where(pid, |tile| tile.improvement == Some(*imp_name)),
                n,
            ),
            ParsedBoostTrigger::ImprovementOnResource(imp_name) => {
                (self.built_on_resource(pid, *imp_name), n)
            }
            ParsedBoostTrigger::ImproveResource { resource, req_imp } => (
                self.boost_owned_tiles_where(pid, |tile| {
                    tile.resource == Some(*resource)
                        && self.resource_visible_to(pid, *resource)
                        && tile.improvement == Some(*req_imp)
                }),
                1,
            ),
            ParsedBoostTrigger::GreatPersonOf(kind) => (
                if p.gp_claimed.is_empty() {
                    0
                } else {
                    p.gp_claimed.get(kind.as_ref()).copied().unwrap_or(0)
                },
                n,
            ),
            ParsedBoostTrigger::ThemedBuildings => {
                let own = self.themes_its_own_halls(pid);
                if p.great_work_pieces.len() < if own { 2 } else { 3 } {
                    return (0, n);
                }
                let art_museum = crate::name!("art_museum");
                let arch_museum = crate::name!("archaeological_museum");
                let has_museum = self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter().any(|&cid| {
                        let b = &self.cities[&cid].buildings;
                        b.contains(&art_museum) || b.contains(&arch_museum)
                    })
                });
                if !has_museum && !own {
                    return (0, n);
                }
                (self.themed_buildings(pid), n)
            }
            ParsedBoostTrigger::DistrictAppeal(fam) => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .flat_map(|cid| self.cities[cid].districts.iter())
                        .filter(|(have, _)| self.district_family(**have) == *fam)
                        .map(|(_, pos)| self.tile_appeal(*pos) as i64)
                        .max()
                        .unwrap_or(i64::MIN)
                }),
                n,
            ),
            ParsedBoostTrigger::BuildingNearMountain {
                building,
                uniques,
                host,
            } => flag(self.boost_building_near_mountain(pid, *building, uniques, *host)),
            ParsedBoostTrigger::UnitAndImprove {
                unit,
                resource,
                req_imp,
            } => flag(
                self.units.with_owner_ids(pid, |uids| {
                    let own = self.player_unit_replacement(pid, *unit);
                    uids.iter().any(|uid| self.units[uid].kind == own)
                }) && self.boost_owned_tiles_where(pid, |tile| {
                    tile.resource == Some(*resource) && tile.improvement == Some(*req_imp)
                }) >= 1,
            ),
            ParsedBoostTrigger::Unknown => (0, 1),
        }
    }

    /// A free technology can also finish the current research and give
    /// teammates a Eureka. Do not pay those effects again for a known node.
    pub(crate) fn grant_free_technology(&mut self, pid: usize, node: Name) {
        let player = &mut self.players[pid];
        if !player.techs.insert(node) {
            return;
        }
        player.boosted_techs.remove(&node);
        if player.research.as_deref() == Some(node.as_str()) {
            player.research = None;
            player.research_progress = 0.0;
        }
        self.apply_tree_completion(pid, true, &node, true);
        self.share_team_technology_boost(pid, &node);
    }

    /// Learn random technologies (or civics) for free: the Oxford University,
    /// the Bolshoi Theatre, a tribal village, Nalanda, Grace Hopper and Paula
    /// Santander all use `MODIFIER_PLAYER_GRANT_RANDOM_TECHNOLOGY` or its civic
    /// twin.
    ///
    /// The draw is among the nodes the player could research now, asked again
    /// for each one. In 592 live games (to 2026-12-24) the turns that finished
    /// 23 Oxford Universities and 35 Bolshoi Theatres brought 105 nodes, none
    /// missing a prerequisite, when about half of the unknown nodes were.
    /// Drawn from the whole tree, as it was, a village taught Guidance Systems
    /// on turn 53.
    pub(super) fn complete_random_nodes(&mut self, pid: usize, amount: usize, technologies: bool) {
        for _ in 0..amount {
            let (mut candidates, known) = if technologies {
                (self.available_techs(pid), &self.players[pid].techs)
            } else {
                (self.available_civics(pid), &self.players[pid].civics)
            };
            // A repeatable node stays available once it is known.
            candidates.retain(|node| !known.contains(node));
            if candidates.is_empty() {
                break;
            }
            let node = candidates[self.rng.below(candidates.len())];
            if technologies {
                self.grant_free_technology(pid, node);
            } else {
                // A free civic counts as Culture spent, all that it still asked.
                let left = self.culture_left(pid, node);
                self.count_culture_spent(pid, left);
                let first = self.players[pid].civics.insert(node);
                self.players[pid].boosted_civics.remove(&node);
                if self.players[pid].civic.as_deref() == Some(node.as_str()) {
                    self.players[pid].civic = None;
                    self.players[pid].civic_progress = 0.0;
                }
                self.apply_tree_completion(pid, false, &node, first);
            }
        }
    }
}
