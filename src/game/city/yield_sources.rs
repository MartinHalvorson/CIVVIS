//! The two longest sources of a city's yields: its buildings and the trade
//! routes it sends.
//!
//! `city_yields_inner` adds up everything a city makes, one source after the
//! next. These two loops were over 500 of its lines; each reads the city and
//! adds to the running total, so each is a method here.
//!
//! Moved verbatim out of `city_yields_inner` in `game/city.rs` (2026-11-06).

use super::*;
use std::sync::OnceLock;

struct YieldSourceNames {
    campus: Name,
    commercial_hub: Name,
    theater_square: Name,
    holy_site: Name,
    harbor: Name,
    government_plaza: Name,
    encampment: Name,
    city_center: Name,
    library: Name,
    university: Name,
    research_lab: Name,
    workshop: Name,
    military_academy: Name,
    seaport: Name,
    renaissance_walls: Name,
    coal_power_plant: Name,
    oil_power_plant: Name,
    nuclear_power_plant: Name,
    forest: Name,
    jungle: Name,
    marsh: Name,
    coast: Name,
    lake: Name,
    electricity: Name,
    faith_per_era_since_built: Name,
    full_loyalty_culture: Name,
    golden_age_faith_tourism_pct: Name,
    campus_building_science_pct: Name,
    commercial_building_gold_pct: Name,
    theater_building_culture_pct: Name,
    holy_site_building_faith_pct: Name,
    late_military_building_science: Name,
    late_building_culture: Name,
    late_building_gold: Name,
    coastal_or_lake_tile_science: Name,
    culture_per_population: Name,
    electricity_culture: Name,
    production_equal_harbor_adjacency: Name,
    production_equal_industrial_adjacency: Name,
    faith_equal_campus_adjacency: Name,
    science_equal_harbor_adjacency: Name,
    gold_equal_campus_adjacency: Name,
    culture_equal_commercial_adjacency: Name,
    trade_gold: Name,
    trade_production: Name,
    trade_faith: Name,
    domestic_trade_food: Name,
    domestic_trade_production: Name,
    domestic_same_continent_trade_food: Name,
    domestic_same_continent_trade_production: Name,
    international_trade_culture: Name,
    international_trade_science: Name,
    international_luxury_gold: Name,
    international_strategic_gold: Name,
    trade_gold_per_holy_building: Name,
    city_state_route_gold: Name,
    domestic_route_gold: Name,
    international_route_production: Name,
    university_of_sankore: Name,
    domestic_route_city_faith: Name,
    incoming_foreign_route_science: Name,
    incoming_foreign_route_gold: Name,
    great_zimbabwe: Name,
    origin_route_bonus_resource_range: Name,
    origin_route_bonus_resource_gold: Name,
    torre_de_belem: Name,
    origin_international_luxury_gold: Name,
    allied_suzerain_trade_food: Name,
    allied_suzerain_trade_production: Name,
}

#[inline]
fn yield_source_names() -> &'static YieldSourceNames {
    static NAMES: OnceLock<YieldSourceNames> = OnceLock::new();
    NAMES.get_or_init(|| YieldSourceNames {
        campus: Name::new("campus"),
        commercial_hub: Name::new("commercial_hub"),
        theater_square: Name::new("theater_square"),
        holy_site: Name::new("holy_site"),
        harbor: Name::new("harbor"),
        government_plaza: Name::new("government_plaza"),
        encampment: Name::new("encampment"),
        city_center: Name::new("city_center"),
        library: Name::new("library"),
        university: Name::new("university"),
        research_lab: Name::new("research_lab"),
        workshop: Name::new("workshop"),
        military_academy: Name::new("military_academy"),
        seaport: Name::new("seaport"),
        renaissance_walls: Name::new("renaissance_walls"),
        coal_power_plant: Name::new("coal_power_plant"),
        oil_power_plant: Name::new("oil_power_plant"),
        nuclear_power_plant: Name::new("nuclear_power_plant"),
        forest: Name::new("forest"),
        jungle: Name::new("jungle"),
        marsh: Name::new("marsh"),
        coast: Name::new("coast"),
        lake: Name::new("lake"),
        electricity: Name::new("electricity"),
        faith_per_era_since_built: Name::new("faith_per_era_since_built"),
        full_loyalty_culture: Name::new("full_loyalty_culture"),
        golden_age_faith_tourism_pct: Name::new("golden_age_faith_tourism_pct"),
        campus_building_science_pct: Name::new("campus_building_science_pct"),
        commercial_building_gold_pct: Name::new("commercial_building_gold_pct"),
        theater_building_culture_pct: Name::new("theater_building_culture_pct"),
        holy_site_building_faith_pct: Name::new("holy_site_building_faith_pct"),
        late_military_building_science: Name::new("late_military_building_science"),
        late_building_culture: Name::new("late_building_culture"),
        late_building_gold: Name::new("late_building_gold"),
        coastal_or_lake_tile_science: Name::new("coastal_or_lake_tile_science"),
        culture_per_population: Name::new("culture_per_population"),
        electricity_culture: Name::new("electricity_culture"),
        production_equal_harbor_adjacency: Name::new("production_equal_harbor_adjacency"),
        production_equal_industrial_adjacency: Name::new("production_equal_industrial_adjacency"),
        faith_equal_campus_adjacency: Name::new("faith_equal_campus_adjacency"),
        science_equal_harbor_adjacency: Name::new("science_equal_harbor_adjacency"),
        gold_equal_campus_adjacency: Name::new("gold_equal_campus_adjacency"),
        culture_equal_commercial_adjacency: Name::new("culture_equal_commercial_adjacency"),
        trade_gold: Name::new("trade_gold"),
        trade_production: Name::new("trade_production"),
        trade_faith: Name::new("trade_faith"),
        domestic_trade_food: Name::new("domestic_trade_food"),
        domestic_trade_production: Name::new("domestic_trade_production"),
        domestic_same_continent_trade_food: Name::new("domestic_same_continent_trade_food"),
        domestic_same_continent_trade_production: Name::new(
            "domestic_same_continent_trade_production",
        ),
        international_trade_culture: Name::new("international_trade_culture"),
        international_trade_science: Name::new("international_trade_science"),
        international_luxury_gold: Name::new("international_luxury_gold"),
        international_strategic_gold: Name::new("international_strategic_gold"),
        trade_gold_per_holy_building: Name::new("trade_gold_per_holy_building"),
        city_state_route_gold: Name::new("city_state_route_gold"),
        domestic_route_gold: Name::new("domestic_route_gold"),
        international_route_production: Name::new("international_route_production"),
        university_of_sankore: Name::new("university_of_sankore"),
        domestic_route_city_faith: Name::new("domestic_route_city_faith"),
        incoming_foreign_route_science: Name::new("incoming_foreign_route_science"),
        incoming_foreign_route_gold: Name::new("incoming_foreign_route_gold"),
        great_zimbabwe: Name::new("great_zimbabwe"),
        origin_route_bonus_resource_range: Name::new("origin_route_bonus_resource_range"),
        origin_route_bonus_resource_gold: Name::new("origin_route_bonus_resource_gold"),
        torre_de_belem: Name::new("torre_de_belem"),
        origin_international_luxury_gold: Name::new("origin_international_luxury_gold"),
        allied_suzerain_trade_food: Name::new("allied_suzerain_trade_food"),
        allied_suzerain_trade_production: Name::new("allied_suzerain_trade_production"),
    })
}

impl Game {
    /// Gathering Storm pays a building multiplier once for population and
    /// once for the district's own adjacency. Use the placed district (e.g.
    /// Seowon) and exclude the doubling granted by Natural Philosophy.
    pub(crate) fn building_policy_halves(&self, city: &City, family: Name) -> u8 {
        let names = yield_source_names();
        if family != names.campus
            && family != names.commercial_hub
            && family != names.theater_square
            && family != names.holy_site
        {
            return 0;
        }
        let population = u8::from(city.pop >= 15);
        let Some(position) = self.city_district_family_position(city, family) else {
            return population;
        };
        let placed = self.map.tiles[&position].district.unwrap_or(family);
        let adjacency = self.district_base_adjacency(placed, position);
        let base = if family == names.campus {
            adjacency.science
        } else if family == names.commercial_hub {
            adjacency.gold
        } else if family == names.theater_square {
            adjacency.culture
        } else if family == names.holy_site {
            adjacency.faith
        } else {
            return 0;
        };
        population + u8::from(base >= 4.0)
    }

    /// A Campus by itself has no building yield for Rationalism to multiply.
    pub(crate) fn city_qualifies_for_rationalism(&self, city: &City) -> bool {
        let campus = yield_source_names().campus;
        city.buildings.iter().any(|building| {
            self.rules.buildings[building].district == Some(campus)
                && !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building)
        }) && self.building_policy_halves(city, campus) > 0
    }

    /// What `city`'s buildings pay it, skipping any that are pillaged or whose
    /// district is not active.
    pub(super) fn add_building_yields(&self, city: &City, ys: &mut Yields) {
        if city.buildings.is_empty() {
            return;
        }
        let names = yield_source_names();
        let player = &self.players[city.owner];
        let has_pillaged = !city.pillaged_buildings.is_empty();
        let full_loyalty = city.loyalty >= 100.0 - f64::EPSILON;
        let is_golden_or_heroic = matches!(player.age.as_str(), "golden" | "heroic");
        let is_vietnam = player.civ == "Vietnam";
        let no_attachments = player.attached_modifiers.is_empty();
        let skip_policies =
            player.policies.is_empty() && no_attachments && !self.query_memo.policy_reads_on.get();
        let wildcard_modifies = self.rules.effect_index.modifies_building_yields("*");
        let (gp_library, gp_university, gp_research_lab, gp_workshop) =
            if player.counters.is_empty() {
                (0.0, 0.0, 0.0, 0.0)
            } else {
                (
                    player
                        .counters
                        .get("great_person:library_science")
                        .copied()
                        .unwrap_or(0) as f64,
                    player
                        .counters
                        .get("great_person:university_science")
                        .copied()
                        .unwrap_or(0) as f64,
                    player
                        .counters
                        .get("great_person:research_lab_science")
                        .copied()
                        .unwrap_or(0) as f64,
                    player
                        .counters
                        .get("great_person:workshop_culture")
                        .copied()
                        .unwrap_or(0) as f64,
                )
            };
        let any_gp_building = gp_library != 0.0
            || gp_university != 0.0
            || gp_research_lab != 0.0
            || gp_workshop != 0.0;
        let mut policy_halves: [Option<u8>; 4] = [None; 4];

        for b in &city.buildings {
            if has_pillaged && city.pillaged_buildings.contains(b) {
                continue;
            }
            let building = &self.rules.buildings[b];
            if city.encampment_pillaged && building.district == Some(names.encampment) {
                continue;
            }
            if let Some(family) = building.district {
                if family != names.city_center {
                    let active = city
                        .districts
                        .positions(family)
                        .iter()
                        .any(|&pos| self.district_is_active(city, family, pos))
                        || {
                            let wanted = self.district_family(family);
                            city.districts.iter().any(|(district, position)| {
                                self.district_family(*district) == wanted
                                    && self.district_is_active(city, district, *position)
                            })
                        };
                    if !active {
                        continue;
                    }
                }
            }
            let mut yields = if building.regional_range > 0 {
                Yields::default()
            } else {
                building.yields
            };
            let has_effects = !building.effects.is_empty();
            if has_effects {
                if let Some(per_era) = building.effects.get_name(names.faith_per_era_since_built) {
                    let built_era = city.building_eras.get(b).copied().unwrap_or(self.world_era);
                    yields.faith += per_era * self.world_era.saturating_sub(built_era) as f64;
                }
                if full_loyalty {
                    if let Some(culture) = building.effects.get_name(names.full_loyalty_culture) {
                        yields.culture += culture;
                    }
                }
                if is_golden_or_heroic {
                    if let Some(pct) = building
                        .effects
                        .get_name(names.golden_age_faith_tourism_pct)
                    {
                        yields.faith *= 1.0 + pct / 100.0;
                    }
                }
            }
            yields.add(self.district_building_yields_for_spec(city, building));
            // Only powered_* effects enter add_powered_building_yields.
            // Most buildings can skip the city's supply and demand query.
            if has_effects
                && building.regional_range <= 0
                && building
                    .effects
                    .keys()
                    .any(|key| key.starts_with("powered_"))
                && self.city_is_powered(city)
            {
                Self::add_powered_building_yields(building, &mut yields);
            }
            if any_gp_building {
                if gp_library != 0.0 && self.building_is_family(b, names.library) {
                    yields.science += gp_library;
                }
                if gp_university != 0.0 && self.building_is_family(b, names.university) {
                    yields.science += gp_university;
                }
                if gp_research_lab != 0.0 && self.building_is_family(b, names.research_lab) {
                    yields.science += gp_research_lab;
                }
                if gp_workshop != 0.0 && self.building_is_family(b, names.workshop) {
                    yields.culture += gp_workshop;
                }
            }
            // Rationalism, Free Market, Grand Opera and Simultaneum each pay
            // in two halves in Gathering Storm rather than one flat double:
            // half where the city has 15 Population, half where the district
            // already earns 4 of that yield from adjacency —
            // REQUIREMENT_CITY_HAS_HIGH_ADJACENCY_DISTRICT Amount=4, read on
            // the district's OWN adjacency, before Natural Philosophy and its
            // kin double it: live Ostia's Campus showed "+6" (3 doubled) and
            // Antium's "+4" (2 doubled) with Rationalism slotted, and neither
            // city's Library or University earned a point from it (run
            // civvis-20260816T233226Z t153-169).
            if !skip_policies {
                if let Some(family) = building.district {
                    let (key, yield_of) = if family == names.campus {
                        (names.campus_building_science_pct, 0)
                    } else if family == names.commercial_hub {
                        (names.commercial_building_gold_pct, 1)
                    } else if family == names.theater_square {
                        (names.theater_building_culture_pct, 2)
                    } else if family == names.holy_site {
                        (names.holy_site_building_faith_pct, 3)
                    } else {
                        (names.city_center, usize::MAX)
                    };
                    if yield_of != usize::MAX {
                        let half = self.policy_effect(city.owner, key) / 2.0;
                        // Skip assembling the district's sources without the card.
                        if half != 0.0 {
                            let halves = *policy_halves[yield_of]
                                .get_or_insert_with(|| self.building_policy_halves(city, family));
                            let pct = half * f64::from(halves);
                            let multiplier = 1.0 + pct / 100.0;
                            match yield_of {
                                0 => yields.science *= multiplier,
                                1 => yields.gold *= multiplier,
                                2 => yields.culture *= multiplier,
                                _ => yields.faith *= multiplier,
                            }
                        }
                    }
                }
            }
            if has_effects {
                self.add_building_adjacency(city, building, &mut yields);
            }
            if is_vietnam {
                if let Some(family) = building.district {
                    let family = self.district_family(family);
                    if self
                        .rules
                        .districts
                        .get_interned(family)
                        .is_some_and(|district| district.specialty)
                    {
                        if let Some(position) = self.city_district_family_position(city, family) {
                            let amount = if self.world_era >= 4 {
                                3.0
                            } else if self.world_era >= 2 {
                                2.0
                            } else {
                                1.0
                            };
                            if let Some(feat) = self.map.tiles[&position].feature {
                                if feat == names.forest {
                                    yields.culture += amount;
                                } else if feat == names.jungle {
                                    yields.science += amount;
                                } else if feat == names.marsh {
                                    yields.production += amount;
                                }
                            }
                        }
                    }
                }
            }
            if !skip_policies {
                let bn = *b;
                if bn == names.military_academy
                    || bn == names.seaport
                    || bn == names.renaissance_walls
                {
                    yields.science +=
                        self.policy_effect(city.owner, names.late_military_building_science);
                }
                if bn == names.military_academy
                    || bn == names.research_lab
                    || bn == names.coal_power_plant
                    || bn == names.oil_power_plant
                    || bn == names.nuclear_power_plant
                {
                    yields.culture += self.policy_effect(city.owner, names.late_building_culture);
                    yields.gold += self.policy_effect(city.owner, names.late_building_gold);
                }
            }
            // Only a building with this effect needs the city's tile count.
            if has_effects {
                if let Some(per_tile) = building
                    .effects
                    .get_name(names.coastal_or_lake_tile_science)
                {
                    yields.science += per_tile
                        * city
                            .owned_tiles
                            .iter()
                            .filter(|position| {
                                let t = self.map.tiles[position].terrain;
                                t == names.coast || t == names.lake
                            })
                            .count() as f64;
                }
                if let Some(per_pop) = building.effects.get_name(names.culture_per_population) {
                    yields.culture += per_pop * city.pop as f64;
                }
                if let Some(culture) = building.effects.get_name(names.electricity_culture) {
                    if self.has_tech(city.owner, names.electricity) {
                        yields.culture += culture;
                    }
                }
            }
            if !no_attachments
                || wildcard_modifies
                || self.rules.effect_index.modifies_building_yields(b.as_str())
                || building
                    .replaces
                    .is_some_and(|r| self.rules.effect_index.modifies_building_yields(r.as_str()))
            {
                yields.add(self.building_modifier_yields(city, b));
            }
            ys.add(yields);
        }
    }

    /// Check the building's own effects before locating the district or
    /// deriving its yields. Take the placed district's base out exactly as
    /// for the original payout, including when it replaces the usual one.
    fn add_building_adjacency(
        &self,
        city: &City,
        building: &crate::rules::BuildingSpec,
        yields: &mut Yields,
    ) {
        let Some(family) = building.district else {
            return;
        };
        let names = yield_source_names();
        let amount = |key| building.effects.get_name(key).unwrap_or(0.0);
        let harbor_production = amount(names.production_equal_harbor_adjacency);
        let industrial_production = amount(names.production_equal_industrial_adjacency);
        let campus_faith = amount(names.faith_equal_campus_adjacency);
        let harbor_science = amount(names.science_equal_harbor_adjacency);
        let campus_gold = amount(names.gold_equal_campus_adjacency);
        let commercial_culture = amount(names.culture_equal_commercial_adjacency);
        if harbor_production == 0.0
            && industrial_production == 0.0
            && campus_faith == 0.0
            && harbor_science == 0.0
            && campus_gold == 0.0
            && commercial_culture == 0.0
        {
            return;
        }
        let Some(position) = self.city_district_family_position(city, family) else {
            return;
        };
        let placed = self.map.tiles[&position].district.unwrap_or(family);
        let paid = self.district_yields(placed, position);
        let base = self.rules.districts[placed].yields;
        let gold = paid.gold - base.gold;
        let science = paid.science - base.science;
        yields.production += harbor_production * gold;
        yields.production += industrial_production * (paid.production - base.production);
        yields.faith += campus_faith * science;
        yields.science += harbor_science * gold;
        yields.gold += campus_gold * science;
        yields.culture += commercial_culture * gold;
    }

    /// What the trade routes `cid` sends pay it.
    pub(super) fn add_trade_route_yields(&self, cid: u32, city: &City, ys: &mut Yields) {
        if self.routes.is_empty() {
            return;
        }
        let mut routes = self.routes.iter().filter(|r| r.origin == cid).peekable();
        if routes.peek().is_none() {
            return;
        }
        let names = yield_source_names();
        let has_observed_routes = !self.observed_route_yields.is_empty();
        let has_city_buildings = !city.buildings.is_empty();
        let has_city_wonders = !city.wonders.is_empty();
        let owner = city.owner;
        let skip_policies = self.players[owner].policies.is_empty()
            && self.players[owner].attached_modifiers.is_empty()
            && !self.query_memo.policy_reads_on.get();
        let mut common_pol: Option<(f64, f64, f64, f64)> = None;
        let mut domestic_pol: Option<(f64, f64, f64)> = None;
        let mut domestic_same_cont_pol: Option<(f64, f64)> = None;
        let mut intl_pol: Option<[f64; 6]> = None;
        let mut cs_route_pol: Option<f64> = None;
        let mut cs_route_emergency: Option<f64> = None;
        let mut allied_pol: Option<(f64, f64)> = None;
        let mut chinguetti_faith: Option<f64> = None;
        let mut has_hunza: Option<bool> = None;
        let mut kumasi_specialty: Option<f64> = None;
        let mut has_venice: Option<bool> = None;
        let mut trading_dome_gold: Option<f64> = None;
        let mut religious_community_gold: Option<f64> = None;
        let mut has_reform_coinage: Option<bool> = None;
        let mut domestic_building_gold: Option<f64> = None;
        let mut intl_building_prod: Option<f64> = None;
        let mut great_zimbabwe_gold: Option<f64> = None;
        let mut torre_per_luxury: Option<f64> = None;
        let mut gov_cache = None;
        let mut trading_post_ctx = None;
        let mut route_gold_wonder: Option<bool> = None;
        for r in routes {
            if let Some(dc) = self.cities.get(&r.dest) {
                // Trade Overview's CalculateOriginYields… already includes
                // every bonus, even from hidden districts (Ostia's +1 Science
                // from Stockholm, civvis-20260816T233226Z t177+).
                if has_observed_routes {
                    if let Some(observed) = self.observed_route_yields.get(&(cid, r.dest)) {
                        ys.add(*observed);
                        continue;
                    }
                }
                let domestic = dc.owner == owner;
                let mut rys = self.trade_route_yields_for_city(owner, dc, domestic);
                let post_ctx =
                    *trading_post_ctx.get_or_insert_with(|| self.trading_post_route_ctx(owner));
                rys.gold += self.trading_post_route_gold_with_ctx(owner, city, dc, post_ctx);
                let chinguetti = *chinguetti_faith.get_or_insert_with(|| {
                    if !self.grants_city_state_unique_bonus(owner, "Chinguetti") {
                        return 0.0;
                    }
                    self.players[owner]
                        .religion
                        .as_deref()
                        .or_else(|| self.city_religion(city))
                        .map_or(0.0, |religion| {
                            self.religious_followers_in_city(city, religion)
                        })
                });
                if chinguetti != 0.0 {
                    rys.faith += chinguetti;
                }
                if *has_hunza
                    .get_or_insert_with(|| self.grants_city_state_unique_bonus(owner, "Hunza"))
                {
                    rys.gold += (self.wdist(city.pos, dc.pos) / 5) as f64;
                }
                if !domestic
                    && self.players[dc.owner].is_minor
                    && !self.players[dc.owner].is_barbarian
                {
                    let specialty_districts = *kumasi_specialty.get_or_insert_with(|| {
                        if !self.grants_city_state_unique_bonus(owner, "Kumasi") {
                            return 0.0;
                        }
                        city.districts
                            .iter()
                            .filter(|(district, position)| {
                                self.district_is_active(city, district, **position)
                                    && self
                                        .rules
                                        .districts
                                        .get_interned(**district)
                                        .is_some_and(|spec| spec.specialty)
                            })
                            .count() as f64
                    });
                    if specialty_districts != 0.0 {
                        rys.culture += 2.0 * specialty_districts;
                        rys.gold += specialty_districts;
                    }
                }
                let route_multiplier =
                    if *route_gold_wonder.get_or_insert_with(|| self.route_gold_wonder_stands()) {
                        self.route_district_gold_multiplier(city.pos, dc.pos)
                    } else {
                        1.0
                    };
                if route_multiplier > 1.0 {
                    let district_gold = dc
                        .districts
                        .iter()
                        .filter(|(district, position)| {
                            self.district_is_active(dc, district, **position)
                        })
                        .map(|(district, _)| {
                            let fam = self.district_family(*district);
                            if fam == names.commercial_hub || fam == names.harbor {
                                3.0
                            } else if fam == names.government_plaza {
                                2.0
                            } else {
                                0.0
                            }
                        })
                        .sum::<f64>();
                    rys.gold += district_gold * (route_multiplier - 1.0);
                }
                let (trade_gold, trade_food, trade_prod, trade_faith) = *common_pol
                    .get_or_insert_with(|| {
                        if skip_policies {
                            (0.0, 0.0, 0.0, 0.0)
                        } else {
                            (
                                self.policy_effect(owner, names.trade_gold),
                                self.policy_effect(owner, crate::name!("trade_food")),
                                self.policy_effect(owner, names.trade_production),
                                self.policy_effect(owner, names.trade_faith),
                            )
                        }
                    });
                rys.gold += trade_gold;
                rys.food += trade_food;
                rys.production += trade_prod;
                if domestic {
                    // Isolationism pays only at home, and pays all three.
                    let (dom_food, dom_prod, dom_gold) = *domestic_pol.get_or_insert_with(|| {
                        if skip_policies {
                            (0.0, 0.0, 0.0)
                        } else {
                            (
                                self.policy_effect(owner, names.domestic_trade_food),
                                self.policy_effect(owner, names.domestic_trade_production),
                                self.policy_effect(owner, crate::name!("domestic_trade_gold")),
                            )
                        }
                    });
                    rys.food += dom_food;
                    // Isolationism's rows carry `Intercontinental=0`: only a
                    // domestic route that stays on one continent pays them.
                    if self.same_continent(city.pos, dc.pos) {
                        let (sc_food, sc_prod) = *domestic_same_cont_pol.get_or_insert_with(|| {
                            if skip_policies {
                                (0.0, 0.0)
                            } else {
                                (
                                    self.policy_effect(
                                        owner,
                                        names.domestic_same_continent_trade_food,
                                    ),
                                    self.policy_effect(
                                        owner,
                                        names.domestic_same_continent_trade_production,
                                    ),
                                )
                            }
                        });
                        rys.food += sc_food;
                        rys.production += sc_prod;
                    }
                    rys.production += dom_prod;
                    rys.gold += dom_gold;
                }
                if !domestic {
                    if *has_venice
                        .get_or_insert_with(|| self.grants_city_state_unique_bonus(owner, "Venice"))
                    {
                        rys.gold +=
                            dc.owned_tiles
                                .iter()
                                .filter(|position| {
                                    self.map.tiles[position].resource.as_ref().is_some_and(
                                        |resource| self.rules.resources[resource].class == "luxury",
                                    )
                                })
                                .count() as f64;
                    }
                    rys.gold += *trading_dome_gold
                        .get_or_insert_with(|| self.trading_dome_origin_route_gold(cid));
                    // E-Commerce pays only on international routes.
                    let [ig, ip, ic, is, luxury, strategic] = *intl_pol.get_or_insert_with(|| {
                        if skip_policies {
                            [0.0; 6]
                        } else {
                            [
                                self.policy_effect(owner, crate::name!("international_trade_gold")),
                                self.policy_effect(
                                    owner,
                                    crate::name!("international_trade_production"),
                                ),
                                self.policy_effect(owner, names.international_trade_culture),
                                self.policy_effect(owner, names.international_trade_science),
                                self.policy_effect(owner, names.international_luxury_gold),
                                self.policy_effect(owner, names.international_strategic_gold),
                            ]
                        }
                    });
                    rys.gold += ig;
                    rys.production += ip;
                    rys.culture += ic;
                    rys.science += is;
                    // Market Economy's Gold is not a flat amount: it ships as
                    // PER_DESTINATION_LUXURY_RESOURCE and
                    // PER_DESTINATION_STRATEGIC_RESOURCE, one Gold each, so it
                    // is worth what the far city actually owns.
                    if luxury != 0.0 || strategic != 0.0 {
                        let (mut lux_n, mut strat_n) = (0usize, 0usize);
                        for position in &dc.owned_tiles {
                            if let Some(resource) = self.map.tiles[position].resource {
                                let class = self.rules.resources[resource].class.as_str();
                                if class == "luxury" {
                                    lux_n += 1;
                                } else if class == "strategic" {
                                    strat_n += 1;
                                }
                            }
                        }
                        rys.gold += luxury * lux_n as f64 + strategic * strat_n as f64;
                    }
                }
                rys.faith += trade_faith;
                if !domestic {
                    let rc_gold = *religious_community_gold.get_or_insert_with(|| {
                        if !self.city_has_active_district_family(city, names.holy_site) {
                            return 0.0;
                        }
                        let religious_community = self
                            .city_religion_belief_effect(city, names.trade_gold_per_holy_building);
                        if religious_community <= 0.0 {
                            return 0.0;
                        }
                        let holy_site_buildings = city
                            .buildings
                            .iter()
                            .filter(|building| {
                                !city.pillaged_buildings.contains(*building)
                                    && self.building_district_is_active(city, building)
                            })
                            .filter(|building| {
                                self.rules.buildings[building]
                                    .district
                                    .is_some_and(|district| {
                                        self.district_is_family(district, names.holy_site)
                                    })
                            })
                            .count();
                        religious_community * (1 + holy_site_buildings) as f64
                    });
                    if rc_gold != 0.0 {
                        rys.gold += rc_gold;
                    }
                }
                // Reform the Coinage's Golden Age half is
                // `COMMEMORATION_ECONOMIC_GA_TRADE_ROUTE_YIELDS`: +3 Gold PER
                // SPECIALTY DISTRICT in the destination, international routes
                // only — not a flat 3 on every route.
                if !domestic
                    && *has_reform_coinage
                        .get_or_insert_with(|| self.dedication_active(owner, "reform_the_coinage"))
                {
                    rys.gold += 3.0 * self.city_specialty_district_count(dc) as f64;
                }
                if !domestic {
                    if let Some(alliance) = self.alliance_with(owner, dc.owner) {
                        match alliance.kind.as_str() {
                            "research" => rys.science += 2.0,
                            "cultural" => rys.culture += 2.0,
                            "economic" => rys.gold += 4.0,
                            "religious" => rys.faith += 2.0,
                            _ => {}
                        }
                    }
                }
                if self.players[dc.owner].is_minor {
                    rys.gold += *cs_route_pol.get_or_insert_with(|| {
                        if skip_policies {
                            0.0
                        } else {
                            self.policy_effect(owner, names.city_state_route_gold)
                        }
                    });
                    rys.gold += *cs_route_emergency.get_or_insert_with(|| {
                        if self.players[owner].counters.is_empty() {
                            0.0
                        } else {
                            self.players[owner]
                                .counters
                                .get("emergency_city_state_route_gold")
                                .copied()
                                .unwrap_or(0) as f64
                        }
                    });
                }
                if has_city_buildings {
                    if domestic {
                        rys.gold += *domestic_building_gold.get_or_insert_with(|| {
                            self.city_building_effect(city, names.domestic_route_gold)
                        });
                    } else {
                        rys.production += *intl_building_prod.get_or_insert_with(|| {
                            self.city_building_effect(city, names.international_route_production)
                        });
                    }
                }
                if !dc.wonders.is_empty() && dc.wonders.contains_key(&names.university_of_sankore) {
                    let effects = &self.rules.wonders[names.university_of_sankore].effects;
                    if domestic {
                        rys.faith += effects
                            .get_name(names.domestic_route_city_faith)
                            .unwrap_or(0.0);
                    } else {
                        rys.science += effects
                            .get_name(names.incoming_foreign_route_science)
                            .unwrap_or(0.0);
                        rys.gold += effects
                            .get_name(names.incoming_foreign_route_gold)
                            .unwrap_or(0.0);
                    }
                }
                if has_city_wonders {
                    let gz_gold = *great_zimbabwe_gold.get_or_insert_with(|| {
                        if !city.wonders.contains_key(&names.great_zimbabwe) {
                            return 0.0;
                        }
                        let spec = &self.rules.wonders[names.great_zimbabwe];
                        let range = spec
                            .effects
                            .get_name(names.origin_route_bonus_resource_range)
                            .unwrap_or(0.0) as i32;
                        let per_resource = spec
                            .effects
                            .get_name(names.origin_route_bonus_resource_gold)
                            .unwrap_or(0.0);
                        per_resource
                            * city
                                .owned_tiles
                                .iter()
                                .filter(|position| self.wdist(city.pos, **position) <= range)
                                .filter(|position| {
                                    self.map.tiles[position].resource.as_ref().is_some_and(
                                        |resource| self.rules.resources[resource].class == "bonus",
                                    )
                                })
                                .count() as f64
                    });
                    if gz_gold != 0.0 {
                        rys.gold += gz_gold;
                    }
                    if !domestic {
                        let per_resource = *torre_per_luxury.get_or_insert_with(|| {
                            if !city.wonders.contains_key(&names.torre_de_belem) {
                                return 0.0;
                            }
                            self.rules.wonders[names.torre_de_belem]
                                .effects
                                .get_name(names.origin_international_luxury_gold)
                                .unwrap_or(0.0)
                        });
                        if per_resource != 0.0 {
                            rys.gold += per_resource
                                * dc.owned_tiles
                                    .iter()
                                    .filter(|position| {
                                        self.map.tiles[position].resource.as_ref().is_some_and(
                                            |resource| {
                                                self.rules.resources[resource].class == "luxury"
                                            },
                                        )
                                    })
                                    .count() as f64;
                        }
                    }
                }
                let government = gov_cache.get_or_insert_with(|| self.gov_effects(owner));
                rys.food += government.trade_food;
                rys.production += government.trade_production;
                if self.government_trade_partner(owner, dc.owner) {
                    rys.food += government.allied_suzerain_trade_food;
                    rys.production += government.allied_suzerain_trade_production;
                    // Wisselbanken is Democracy's policy twin at half rate: it
                    // ships the same eight rows, ORIGIN and DESTINATION halves
                    // of _FOR_ALLY_ROUTE and _FOR_SUZERAIN_ROUTE. This is the
                    // origin half, paid to the city sending the route.
                    let (allied_food, allied_prod) = *allied_pol.get_or_insert_with(|| {
                        if skip_policies {
                            (0.0, 0.0)
                        } else {
                            (
                                self.policy_effect(owner, names.allied_suzerain_trade_food),
                                self.policy_effect(owner, names.allied_suzerain_trade_production),
                            )
                        }
                    });
                    rys.food += allied_food;
                    rys.production += allied_prod;
                }
                ys.add(rys);
            }
        }
    }
}

#[cfg(test)]
mod tests;
