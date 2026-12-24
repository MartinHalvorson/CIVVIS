//! Boosts: eurekas and inspirations, and the tree progress they buy.
//!
//! Whether a boost's trigger is met (`boost_met`) and how far along it is
//! (`boost_progress`); the turn's `check_boosts`; sharing a technology
//! boost with a team; the credit a boost is worth for a node
//! (`node_boost_credit`); granting random boosts and completing
//! random nodes; and finishing a tree node (`apply_tree_completion`).
//!

use super::*;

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
    GovernmentSlots,
    NaturalWonder,
    MetCiv,
    MetCityStates,
    DiscoverContinent,
    AirbaseForeignContinent,
    UnitsOf(Name),
    District(Name),
    Building(Name),
    Tech(Name),
    Civic(Name),
    Improvement(Name),
    ImprovementOnResource(Name),
    ImproveResource {
        resource: Name,
        req_imp: Name,
        alt_imps: Vec<Name>,
    },
    GreatPersonOf(Box<str>),
    ThemedBuildings,
    DistrictAppeal(Name),
    BuildingNearMountain {
        building: Name,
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
    rules: std::sync::Weak<crate::rules::Rules>,
    techs: Vec<ParsedNodeBoost>,
    civics: Vec<ParsedNodeBoost>,
    by_trigger: crate::fast_map::FastMap<Box<str>, ParsedBoostTrigger>,
    unit_flags: Vec<u8>,
}

type BoostRulesSlot = Option<std::sync::Arc<CachedBoostRules>>;

thread_local! {
    static BOOST_RULES_CACHE: std::cell::RefCell<[BoostRulesSlot; 4]> =
        const { std::cell::RefCell::new([None, None, None, None]) };
    static BOOST_TURN_SCRATCH: std::cell::RefCell<BoostTurnCache> =
        std::cell::RefCell::new(BoostTurnCache::new());
}

fn parse_boost_trigger(rules: &crate::rules::Rules, trig: &str) -> ParsedBoostTrigger {
    match trig {
        "kills" | "improvements" | "camps" | "captures" | "barbs_killed" | "received_dow"
        | "casus_belli" | "national_park" | "great_people" => {
            ParsedBoostTrigger::Counter(trig.into())
        }
        "artifacts" => ParsedBoostTrigger::Artifacts,
        "cities" => ParsedBoostTrigger::Cities,
        "districts" => ParsedBoostTrigger::Districts,
        "specialty_districts" => ParsedBoostTrigger::SpecialtyDistricts,
        "pop" => ParsedBoostTrigger::Pop,
        "total_pop" => ParsedBoostTrigger::TotalPop,
        "units" => ParsedBoostTrigger::Units,
        "land_units" => ParsedBoostTrigger::LandUnits,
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
        "government_slots" => ParsedBoostTrigger::GovernmentSlots,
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
                ParsedBoostTrigger::Building(Name::new(bn))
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
                let alt_imps: Vec<Name> = rules
                    .improvements
                    .iter()
                    .filter(|(&imp, spec)| imp != req_imp && spec.resources.iter().any(|c| c == r))
                    .map(|(&imp, _)| imp)
                    .collect();
                ParsedBoostTrigger::ImproveResource {
                    resource: res_name,
                    req_imp,
                    alt_imps,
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
fn build_cached_boost_rules(rules: &Arc<crate::rules::Rules>) -> Arc<CachedBoostRules> {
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
    Arc::new(CachedBoostRules {
        rules: Arc::downgrade(rules),
        techs,
        civics,
        by_trigger,
        unit_flags,
    })
}

fn cached_boost_rules(rules: &Arc<crate::rules::Rules>) -> Arc<CachedBoostRules> {
    if Arc::strong_count(rules) > 1 {
        let ptr = Arc::as_ptr(rules);
        return BOOST_RULES_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(idx) = slots.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|s| std::ptr::eq(s.rules.as_ptr(), ptr))
            }) {
                if idx > 0 {
                    slots[..=idx].rotate_right(1);
                }
                return Arc::clone(slots[0].as_ref().unwrap());
            }
            let built = build_cached_boost_rules(rules);
            slots.rotate_right(1);
            slots[0] = Some(Arc::clone(&built));
            built
        });
    }
    build_cached_boost_rules(rules)
}

#[inline]
fn with_cached_boost_rules<R>(
    rules: &Arc<crate::rules::Rules>,
    f: impl FnOnce(&CachedBoostRules) -> R,
) -> R {
    if Arc::strong_count(rules) > 1 {
        let ptr = Arc::as_ptr(rules);
        return BOOST_RULES_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(idx) = slots.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|s| std::ptr::eq(s.rules.as_ptr(), ptr))
            }) {
                if idx > 0 {
                    slots[..=idx].rotate_right(1);
                }
                return f(slots[0].as_ref().unwrap());
            }
            let built = build_cached_boost_rules(rules);
            slots.rotate_right(1);
            slots[0] = Some(built);
            f(slots[0].as_ref().unwrap())
        });
    }
    let built = build_cached_boost_rules(rules);
    f(&built)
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
    imp_counts: Vec<(Name, i64)>,
    imp_on_res_counts: Vec<(Name, i64)>,
    res_imp_tiles: Vec<(Name, Name)>,
    airbase_continents: Vec<usize>,

    gov_slots_total: Option<i64>,
    trade_routes: Option<i64>,
}

impl BoostTurnCache {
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
            imp_counts: Vec::new(),
            imp_on_res_counts: Vec::new(),
            res_imp_tiles: Vec::new(),
            airbase_continents: Vec::new(),
            gov_slots_total: None,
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
        self.imp_counts.clear();
        self.imp_on_res_counts.clear();
        self.res_imp_tiles.clear();
        self.airbase_continents.clear();
        self.gov_slots_total = None;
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
        let by_table = super::BuildingYieldTable::get(&g.rules);
        let mut spec_seen = [crate::name!(""); 16];
        let mut spec_len = 0usize;
        let mut spec_overflow: Vec<Name> = Vec::new();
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
                    let fam = by_table.district_family_of(d);
                    bump_name_count(&mut self.district_family_counts, fam);
                    if !spec_seen[..spec_len].contains(&fam)
                        && !spec_overflow.contains(&fam)
                        && g.rules
                            .districts
                            .get_interned(fam)
                            .is_some_and(|spec| spec.specialty)
                    {
                        if spec_len < spec_seen.len() {
                            spec_seen[spec_len] = fam;
                            spec_len += 1;
                        } else {
                            spec_overflow.push(fam);
                        }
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
                        let era = g.wonder_era(w.as_str()) as i64;
                        if era > self.max_wonder_era {
                            self.max_wonder_era = era;
                        }
                    }
                }
            }
        });
        self.specialty_districts = (spec_len + spec_overflow.len()) as i64;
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
                if u.formation >= 1 {
                    self.corps += 1;
                    if u.formation >= 2 {
                        self.armies += 1;
                    }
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
                        if let Some(imp) = tile.improvement {
                            bump_name_count(&mut self.imp_counts, imp);
                            if let Some(res) = tile.resource {
                                bump_name_count(&mut self.imp_on_res_counts, imp);
                                self.res_imp_tiles.push((res, imp));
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

impl Game {
    /// Pay a Eureka at the price in force when the trigger fires.
    /// Later changes to the world era reprice the technology, while the
    /// beakers in GetResearchProgress stay put (TechTree.lua:1114).
    pub(super) fn grant_eureka(&mut self, pid: usize, tech: Name) {
        if self.eurekas_pay_in_full(pid) {
            return self.learn_from_eureka(pid, tech);
        }
        let player = &mut self.players[pid];
        if player.techs.contains(&tech) || !player.boosted_techs.insert(tech) {
            return;
        }
        let credit = self.node_boost_credit(pid, tech, true);
        if self.players[pid].research.as_deref() == Some(tech.as_str()) {
            self.players[pid].research_progress += credit;
        } else if !self.add_to_host_research_bank(pid, tech, credit) {
            self.players[pid].banked_eurekas.insert(tech, credit);
        }
    }

    /// Babylon's Enuma Anu Enlil: `EFFECT_ADJUST_TECHNOLOGY_BOOST` 100, "Eurekas
    /// provide all of the Science for technologies". Inspirations are ordinary.
    pub(crate) fn eurekas_pay_in_full(&self, pid: usize) -> bool {
        self.has_ability(pid, "enuma_anu_enlil")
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

    pub(super) fn eureka_progress(&self, pid: usize, tech: Name) -> f64 {
        let player = &self.players[pid];
        if !player.boosted_techs.contains(&tech) {
            return 0.0;
        }
        // Legacy saves and exports without a quote carry only the flag.
        player
            .banked_eurekas
            .get(&tech)
            .copied()
            .unwrap_or_else(|| self.node_boost_credit(pid, tech, true))
    }

    pub(super) fn inspiration_progress(&self, pid: usize, civic: Name) -> f64 {
        let player = &self.players[pid];
        if !player.boosted_civics.contains(&civic) {
            return 0.0;
        }
        player
            .banked_inspirations
            .get(&civic)
            .copied()
            .unwrap_or_else(|| self.node_boost_credit(pid, civic, false))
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
            self.eureka_progress(pid, tech)
        };
        (self.tech_cost(tech.as_str()) - progress).max(0.0)
    }

    /// Unpaid Culture, with the same grant the Civic action will consume.
    pub(crate) fn culture_left(&self, pid: usize, civic: Name) -> f64 {
        let player = &self.players[pid];
        let progress = if player.civic.as_deref() == Some(civic.as_str()) {
            player.civic_progress
        } else {
            self.inspiration_progress(pid, civic)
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
        let cost = quoted.unwrap_or_else(|| self.tree_cost(spec.cost, spec.era));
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
            bonus += 10.0;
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

    /// An Inspiration adds to the civilization's lifetime Culture when it is
    /// awarded, even before that civic is selected. Store the same credit
    /// for selection so a change of era cannot reprice past Culture.
    pub(super) fn grant_civic_inspiration(&mut self, pid: usize, node: Name) {
        if self.players[pid].civics.contains(&node)
            || !self.players[pid].boosted_civics.insert(node)
        {
            return;
        }
        let credit = self.node_boost_credit(pid, node, false);
        // Battlefield uses a fixed tactical economy with no lifetime Culture.
        // Incidental boost bookkeeping must not create a Culture economy there.
        let earns_lifetime_culture = !self.is_arena();
        let player = &mut self.players[pid];
        if earns_lifetime_culture {
            player.culture_lifetime += credit;
        }
        if player.civic.as_deref() == Some(node.as_str()) {
            player.civic_progress += credit;
        } else {
            player.banked_inspirations.insert(node, credit);
        }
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
        let effects = if technology {
            // A free technology can skip selection altogether.
            self.players[pid].banked_eurekas.remove(&Name::new(node));
            self.rules.techs[node].effects.clone()
        } else {
            self.players[pid]
                .banked_inspirations
                .remove(&Name::new(node));
            self.rules.civics[node].effects.clone()
        };
        *self.players[pid]
            .counters
            .entry(format!("tree_completions:{node}"))
            .or_insert(0) += 1;
        if !technology && first && node == "early_empire" {
            self.reconcile_closed_border_units(None);
        }
        if first {
            self.note_era_first_tree_node(pid, technology, node);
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
            }
            self.players[pid].envoys_free +=
                effects.get("free_envoys").copied().unwrap_or(0.0) as i64;
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += effects.get("governor_titles").copied().unwrap_or(0.0) as i64;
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
    }

    pub(super) fn check_boosts(&mut self, pid: usize) {
        if self.players[pid].is_minor {
            return;
        }
        let parsed = cached_boost_rules(&self.rules);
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
            ParsedBoostTrigger::GovernmentSlots => {
                let total = *cache.gov_slots_total.get_or_insert_with(|| {
                    let slots = self.gov_slots(pid);
                    slots.military + slots.economic + slots.diplomatic + slots.wildcard
                });
                (total, n)
            }
            ParsedBoostTrigger::NaturalWonder => flag(!p.discovered_natural_wonders.is_empty()),
            ParsedBoostTrigger::MetCiv => flag(self.cities.values().any(|c| {
                let o = &self.players[c.owner];
                o.id != pid
                    && o.alive
                    && !o.is_barbarian
                    && !o.is_minor
                    && p.explored.contains(&c.pos)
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
                (get_name_count(&cache.unit_kind_counts, *kind), n)
            }
            ParsedBoostTrigger::District(fam) => {
                cache.ensure_cities(self, pid);
                (get_name_count(&cache.district_family_counts, *fam), n)
            }
            ParsedBoostTrigger::Building(b_name) => {
                cache.ensure_cities(self, pid);
                (get_name_count(&cache.building_counts, *b_name), n)
            }
            ParsedBoostTrigger::Tech(t) => flag(p.techs.contains(t)),
            ParsedBoostTrigger::Civic(c) => flag(p.civics.contains(c)),
            ParsedBoostTrigger::Improvement(imp_name) => {
                cache.ensure_tiles(self, pid);
                (get_name_count(&cache.imp_counts, *imp_name), n)
            }
            ParsedBoostTrigger::ImprovementOnResource(imp_name) => {
                cache.ensure_tiles(self, pid);
                (get_name_count(&cache.imp_on_res_counts, *imp_name), n)
            }
            ParsedBoostTrigger::ImproveResource {
                resource,
                req_imp,
                alt_imps,
            } => {
                cache.ensure_tiles(self, pid);
                let count = cache
                    .res_imp_tiles
                    .iter()
                    .filter(|&&(res, imp)| {
                        res == *resource && (imp == *req_imp || alt_imps.contains(&imp))
                    })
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
                if p.great_work_pieces.len() < 3 {
                    return (0, n);
                }
                cache.ensure_cities(self, pid);
                if !cache.has_museum {
                    return (0, n);
                }
                let housed = self.housed_great_work_pieces(pid);
                if housed.is_empty() {
                    (0, n)
                } else {
                    (
                        self.cities.with_ids_for_owner(pid, |cids| {
                            cids.iter()
                                .map(|&cid| {
                                    housed
                                        .get(&cid)
                                        .filter(|pieces| pieces.len() >= 3)
                                        .map(|pieces| {
                                            self.great_work_extras(pid, cid, pieces.as_slice())
                                                .themed
                                                as i64
                                        })
                                        .unwrap_or(0)
                                })
                                .sum::<i64>()
                        }),
                        n,
                    )
                }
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
            ParsedBoostTrigger::BuildingNearMountain { building, host } => {
                cache.ensure_cities(self, pid);
                if get_name_count(&cache.building_counts, *building) == 0 {
                    (0, 1)
                } else {
                    flag(self.boost_building_near_mountain(pid, *building, *host))
                }
            }
            ParsedBoostTrigger::UnitAndImprove {
                unit,
                resource,
                req_imp,
            } => {
                cache.ensure_units(self, pid, unit_flags);
                if get_name_count(&cache.unit_kind_counts, *unit) == 0 {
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
            let mut seen_stack = [crate::name!(""); 16];
            let mut seen_len = 0usize;
            let mut seen_overflow: Vec<Name> = Vec::new();
            for &cid in cids {
                for &d in self.cities[&cid].districts.keys() {
                    let family = self.district_family(d);
                    if seen_stack[..seen_len].contains(&family) || seen_overflow.contains(&family) {
                        continue;
                    }
                    if self
                        .rules
                        .districts
                        .get_interned(family)
                        .is_some_and(|spec| spec.specialty)
                    {
                        if seen_len < seen_stack.len() {
                            seen_stack[seen_len] = family;
                            seen_len += 1;
                        } else {
                            seen_overflow.push(family);
                        }
                    }
                }
            }
            (seen_len + seen_overflow.len()) as i64
        })
    }

    fn boost_has_coastal_city(&self, pid: usize) -> bool {
        let tiles = self.map.tiles.values().as_slice();
        let cached_nbs = self.map.cached_neighbor_indices();
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().any(|cid| {
                let c = &self.cities[cid];
                if let Some(idx) = self.map.tiles.index_of(c.pos) {
                    if let Some(all_nbs) = cached_nbs {
                        all_nbs[idx]
                            .as_slice()
                            .iter()
                            .any(|&nb| self.rules.is_water(&tiles[nb as usize]))
                    } else {
                        self.map
                            .neighbor_indices(idx)
                            .as_slice()
                            .iter()
                            .any(|&nb| self.rules.is_water(&tiles[nb as usize]))
                    }
                } else {
                    self.nbrs(c.pos).iter().any(|nb| {
                        self.map
                            .get(*nb)
                            .map(|t| self.rules.is_water(t))
                            .unwrap_or(false)
                    })
                }
            })
        })
    }

    fn boost_met_city_states_count(&self, pid: usize) -> i64 {
        let p = &self.players[pid];
        if self.players.len() <= 64 {
            let mut mask = 0u64;
            for c in self.cities.values() {
                let bit = 1u64 << c.owner;
                if mask & bit != 0 {
                    continue;
                }
                let o = &self.players[c.owner];
                if o.is_minor && o.alive && p.explored.contains(&c.pos) {
                    mask |= bit;
                }
            }
            mask.count_ones() as i64
        } else {
            let mut met = vec![false; self.players.len()];
            let mut total = 0i64;
            for c in self.cities.values() {
                if met[c.owner] {
                    continue;
                }
                let o = &self.players[c.owner];
                if o.is_minor && o.alive && p.explored.contains(&c.pos) {
                    met[c.owner] = true;
                    total += 1;
                }
            }
            total
        }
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

    fn boost_building_near_mountain(&self, pid: usize, b_name: Name, host: Name) -> bool {
        let mountain = crate::name!("mountain");
        let tiles = self.map.tiles.values().as_slice();
        let cached_nbs = self.map.cached_neighbor_indices();
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().any(|cid| {
                let c = &self.cities[cid];
                c.buildings.contains(&b_name)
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
    /// `captures`, `improvements`, `trained:*`) reads `have = 0` on the host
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

    pub(crate) fn boost_progress(&self, pid: usize, b: &crate::rules::BoostSpec) -> (i64, i64) {
        with_cached_boost_rules(&self.rules, |cached| {
            if let Some(parsed) = cached.by_trigger.get(b.trigger.as_str()) {
                self.boost_progress_single(pid, b.count, parsed, &cached.unit_flags)
            } else {
                let parsed = parse_boost_trigger(&self.rules, b.trigger.as_str());
                self.boost_progress_single(pid, b.count, &parsed, &cached.unit_flags)
            }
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
                        .filter(|uid| self.units[uid].formation >= 1)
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
                        .map(|wonder| self.wonder_era(wonder) as i64)
                        .max()
                        .unwrap_or(i64::MIN)
                }),
                n,
            ),
            ParsedBoostTrigger::GovernmentSlots => {
                let slots = self.gov_slots(pid);
                (
                    slots.military + slots.economic + slots.diplomatic + slots.wildcard,
                    n,
                )
            }
            ParsedBoostTrigger::NaturalWonder => flag(!p.discovered_natural_wonders.is_empty()),
            ParsedBoostTrigger::MetCiv => flag(self.cities.values().any(|c| {
                let o = &self.players[c.owner];
                o.id != pid
                    && o.alive
                    && !o.is_barbarian
                    && !o.is_minor
                    && p.explored.contains(&c.pos)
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
            ParsedBoostTrigger::UnitsOf(kind) => (
                self.units.with_owner_ids(pid, |uids| {
                    uids.iter()
                        .filter(|uid| self.units[uid].kind == *kind)
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::District(fam) => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .flat_map(|cid| self.cities[cid].districts.keys())
                        .filter(|have| self.district_family(**have) == *fam)
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::Building(b_name) => (
                self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter()
                        .filter(|cid| self.cities[cid].buildings.contains(b_name))
                        .count() as i64
                }),
                n,
            ),
            ParsedBoostTrigger::Tech(t) => flag(p.techs.contains(t)),
            ParsedBoostTrigger::Civic(c) => flag(p.civics.contains(c)),
            ParsedBoostTrigger::Improvement(imp_name) => (
                self.boost_owned_tiles_where(pid, |tile| tile.improvement == Some(*imp_name)),
                n,
            ),
            ParsedBoostTrigger::ImprovementOnResource(imp_name) => (
                self.boost_owned_tiles_where(pid, |tile| {
                    tile.improvement == Some(*imp_name) && tile.resource.is_some()
                }),
                n,
            ),
            ParsedBoostTrigger::ImproveResource {
                resource,
                req_imp,
                alt_imps,
            } => (
                self.boost_owned_tiles_where(pid, |tile| {
                    tile.resource == Some(*resource)
                        && tile
                            .improvement
                            .is_some_and(|imp| imp == *req_imp || alt_imps.contains(&imp))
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
                if p.great_work_pieces.len() < 3 {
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
                if !has_museum {
                    return (0, n);
                }
                let housed = self.housed_great_work_pieces(pid);
                if housed.is_empty() {
                    (0, n)
                } else {
                    (
                        self.cities.with_ids_for_owner(pid, |cids| {
                            cids.iter()
                                .map(|&cid| {
                                    housed
                                        .get(&cid)
                                        .filter(|pieces| pieces.len() >= 3)
                                        .map(|pieces| {
                                            self.great_work_extras(pid, cid, pieces.as_slice())
                                                .themed
                                                as i64
                                        })
                                        .unwrap_or(0)
                                })
                                .sum::<i64>()
                        }),
                        n,
                    )
                }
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
            ParsedBoostTrigger::BuildingNearMountain { building, host } => {
                flag(self.boost_building_near_mountain(pid, *building, *host))
            }
            ParsedBoostTrigger::UnitAndImprove {
                unit,
                resource,
                req_imp,
            } => flag(
                self.units.with_owner_ids(pid, |uids| {
                    uids.iter().any(|uid| self.units[uid].kind == *unit)
                }) && self.boost_owned_tiles_where(pid, |tile| {
                    tile.resource == Some(*resource) && tile.improvement == Some(*req_imp)
                }) >= 1,
            ),
            ParsedBoostTrigger::Unknown => (0, 1),
        }
    }

    /// A free technology can also finish the current research and give
    /// teammates a Eureka. Do not pay those effects again for a known node.
    pub(super) fn grant_free_technology(&mut self, pid: usize, node: Name) {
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

    pub(super) fn complete_random_nodes(&mut self, pid: usize, amount: usize, technologies: bool) {
        for _ in 0..amount {
            let candidates: Vec<Name> = if technologies {
                self.rules
                    .techs
                    .keys()
                    .filter(|node| !self.players[pid].techs.contains(*node))
                    .cloned()
                    .collect()
            } else {
                self.rules
                    .civics
                    .keys()
                    .filter(|node| !self.players[pid].civics.contains(*node))
                    .cloned()
                    .collect()
            };
            if candidates.is_empty() {
                break;
            }
            let node = candidates[self.rng.below(candidates.len())];
            if technologies {
                self.grant_free_technology(pid, node);
            } else {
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
