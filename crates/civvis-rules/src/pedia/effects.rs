//! What a building or a wonder does, in words.
//!
//! The rules hold an effect as a key and a figure (`city_desert_gold: 2`). The
//! Civilopedia prints a sentence for each, with the figure read from the rules
//! in play, so a mod that changes the figure changes the page.

use super::{number, yields_summary};
use crate::effect_map::EffectMap;
use crate::rules::Yields;

/// An effect and what it does. `{}` is its figure, `{key}` another effect's,
/// `{s}` the plural of the figure and `{ies}` that of a word like "Amenity". An
/// empty sentence is a figure that another sentence already gives.
const WORDS: &[(&str, &str)] = &[
    // Paid once, when it is built.
    ("diplomatic_victory_points", "+{} Diplomatic Victory Point{s}"),
    ("envoys", "+{} Envoy{s}"),
    ("governor_titles", "+{} Governor Title{s}"),
    ("free_builder", "A free Builder"),
    ("free_trader", "A free Trader"),
    ("free_great_prophet", "A free Great Prophet, or an Apostle if you already have a religion"),
    ("apostles", "{} free Apostle{s}"),
    ("missionaries", "{} free Missionar{ies}"),
    ("gurus", "{} free Guru{s}"),
    ("free_warrior_monks", "{} free Warrior Monk{s}"),
    ("free_archers", "{} free Archer{s}"),
    ("free_spearmen", "{} free Spearmen"),
    ("free_battering_rams", "{} free Battering Ram{s}"),
    ("free_rock_bands", "{} free Rock Band{s}"),
    ("relics", "{} free Relic{s}"),
    ("free_random_techs", "{} free technologies, chosen at random"),
    ("free_random_civics", "{} free civics, chosen at random"),
    ("free_adjacent_canals", "Up to {} free Canals beside it"),
    ("empire_population", "+{} Population in each city you have when it is built"),
    ("treasury_gold_pct", "+{}% to the Gold you hold when it is built"),
    ("promote_all_current_units", "A promotion for each unit you have when it is built"),
    ("promote_current_land_units", "A promotion for each land unit you have when it is built"),
    ("promote_current_ships", "A promotion for each ship you have when it is built"),
    ("ancient_classical_tech_boosts", "A Eureka for every Ancient and Classical technology you lack"),
    ("free_atomic_civic_boosts", "An Inspiration for one Atomic era civic, chosen at random"),
    ("free_foreign_continent_city_center_building",
     "Each of your cities on another continent gets its cheapest City Center building free"),
    // Government.
    ("military_policy_slots", "+{} Military policy slot{s}"),
    ("economic_policy_slots", "+{} Economic policy slot{s}"),
    ("diplomatic_policy_slots", "+{} Diplomatic policy slot{s}"),
    ("wildcard_policy_slots", "+{} Wildcard policy slot{s}"),
    ("influence_points", "+{} Influence Point{s} a turn"),
    ("influence_pct", "+{}% Influence Points a turn"),
    ("diplomatic_favor", "+{} Diplomatic Favor a turn"),
    ("suzerain_diplomatic_favor_pct", "+{}% Diplomatic Favor from the city-states you are Suzerain of"),
    ("envoys_per_wonder", "+{} Envoy{s} for each wonder built in this city, this one included"),
    ("suzerain_type_city_bonus_pct",
     "+{}% in this city to the yield of a city-state's type while you are its Suzerain, such as Science for a scientific one"),
    ("suzerain_type_empire_bonus_pct",
     "+{}% to that yield in all your cities while you are Suzerain of two or more of the type"),
    ("levy_discount_pct", "Hiring a city-state's army costs {}% less"),
    ("levied_unit_combat_strength",
     "+{} Combat Strength for the units of city-states you are Suzerain of, hired ones included"),
    // Growth, housing, amenities, loyalty.
    ("empire_growth_pct", "All your cities grow {}% faster"),
    ("empire_housing", "+{} Housing in all your cities"),
    ("regional_housing", "+{} Housing in each of your cities within {regional_housing_range} tiles, this one included"),
    ("regional_housing_range", ""),
    ("coastal_city_housing", "+{} Housing if the city is beside the Coast"),
    ("governor_city_housing", "+{} Housing in each city with a Governor"),
    ("governor_city_food", "+{} Food in each city with a Governor"),
    ("governor_city_amenity", "+{} Amenit{ies} in each city with a Governor"),
    ("no_governor_loyalty", "{} Loyalty a turn in each city without a Governor"),
    ("improvement_amenity_range", "+1 Amenity from each Camp, Pasture and Plantation within {} tiles, for the city that owns it"),
    ("adjacent_lake_amenity", "+{} Amenit{ies} for each Lake tile beside it"),
    ("city_luxury_amenity", "+{} Amenit{ies} for each Luxury this city has improved"),
    ("powered_amenity", "+{} Amenit{ies} while the city has the Power it needs"),
    ("geothermal_fissure_amenity", "+{} Amenit{ies} if the city has a Geothermal Fissure"),
    ("loyalty_per_turn", "+{} Loyalty a turn"),
    ("full_loyalty_culture", "+{} Culture while the city's Loyalty is full"),
    ("regional_full_loyalty_range", "Your cities within {} tiles are always fully loyal"),
    // Yields that no place below covers.
    ("city_production_pct", "+{}% Production in this city"),
    ("city_science_pct", "+{}% Science in this city"),
    ("city_culture_pct", "+{}% Culture in this city"),
    ("city_faith_pct", "+{}% Faith in this city"),
    ("golden_age_gold_pct", "+{}% Gold in all your cities in a Golden Age"),
    ("empire_science_pct", "+{}% Science in all your cities"),
    ("empire_production_pct", "+{}% Production in all your cities"),
    ("snow_condition_double", "Twice that in a city with {} or more of your Snow tiles within 3 tiles"),
    ("tundra_condition_double", "Twice that in a city with {} or more of your Tundra tiles within 3 tiles"),
    ("governor_foreign_continent_yields_pct",
     "+{}% Production, Gold and Faith in each city with a Governor on another continent than your first Capital"),
    ("regional_faith", "+{} Faith in each of your cities within {regional_faith_range} tiles"),
    ("regional_faith_range", ""),
    ("culture_per_population", "+{} Culture for each citizen"),
    ("faith_per_era_since_built", "+{} Faith for each era since it was built or last repaired"),
    ("faith_equal_campus_adjacency", "Faith equal to the Campus's adjacency bonus"),
    ("gold_equal_campus_adjacency", "Gold equal to the Campus's adjacency bonus"),
    ("culture_equal_commercial_adjacency", "Culture equal to the Commercial Hub's adjacency bonus"),
    ("production_equal_harbor_adjacency", "Production equal to the Harbor's adjacency bonus"),
    ("production_equal_industrial_adjacency", "Production equal to the Industrial Zone's adjacency bonus"),
    ("mountain_commercial_industrial_theater_adjacency",
     "Mountains give an adjacency bonus to your Commercial Hubs, Industrial Zones and Theater Squares"),
    ("holy_site_woods_adjacency", "+{} more Faith for the Holy Site from each Woods beside it"),
    ("capture_city_production_pct",
     "+{}% Production in all your cities for {capture_city_duration} turns after you capture a city"),
    ("capture_city_duration", ""),
    ("mitigated_flood_faith", "+{} Faith on this city's Floodplains each time a flood is held back"),
    // Trade.
    ("trade_route_capacity", "+{} Trade Route{s}"),
    ("harbor_trade_route_capacity", "+{} Trade Route{s} if the city has a Harbor"),
    ("trade_route_portal", "Trade Routes that pass through it earn more Gold"),
    ("origin_route_bonus_resource_gold",
     "+{} Gold on each Trade Route from this city for every Bonus resource it owns within {origin_route_bonus_resource_range} tiles"),
    ("origin_route_bonus_resource_range", ""),
    ("origin_international_luxury_gold",
     "+{} Gold on each Trade Route from this city to another civilization for every Luxury there"),
    // Resources and Power.
    ("iron_per_turn", "+{} Iron a turn"),
    ("strategic_resource_accumulation", "Every source of a Strategic resource in this city gives {} more a turn for each different kind the city has improved"),
    ("strategic_stockpile", "Room to store {} more of each Strategic resource (at Standard speed)"),
    ("product_slots", "{} slots for Products, in the Monopolies and Corporations mode"),
    ("coal_per_power", "1 Coal makes {power_generated} Power for cities within {regional_range} tiles that need it"),
    ("oil_per_power", "1 Oil makes {power_generated} Power for cities within {regional_range} tiles that need it"),
    ("uranium_per_power",
     "1 Uranium makes {power_generated} Power for cities within {regional_range} tiles that need it"),
    ("power_generated", ""),
    ("co2_per_power", "{} CO₂ for each Power it makes"),
    ("reactor_accident_risk", "An aging reactor can have a nuclear accident"),
    ("renewable_power_generated", "+{} Power for this city, from water"),
    ("renewable_power_pct", "+{}% Power from your solar, wind, geothermal and hydroelectric plants"),
    ("renewable_power_tourism", "Tourism equal to the Power those plants make"),
    // Great People and Great Works.
    ("city_district_gpp", "+{} Great Person point{s} a turn from each district in this city, of the district's own kind"),
    ("great_person_faith_patronage_discount_pct", "Great People cost {}% less Faith"),
    ("great_engineer_charges", "+{} charge{s} for each Great Engineer"),
    ("rival_scientist_tech_boosts", "A Eureka each time another player recruits a Great Scientist"),
    ("historic_moment_bonus", "+{} Era Score for each later Historic Moment worth 2 or more"),
    // Religion.
    ("religion_founding_site", "A Great Prophet can found a religion here"),
    ("religious_spread_charges", "Your Missionaries and Apostles can spread religion {} more time{s}"),
    ("religious_unit_spread_charges",
     "Missionaries and Apostles from this city can spread religion {} more time{s}"),
    ("guru_purchase_discount_pct", "Gurus cost {}% less"),
    ("guru_adjacent_religious_strength", "+{} Religious Strength for your religious units beside a Guru"),
    ("guru_adjacent_religious_movement", "+{} Movement for your religious units beside a Guru"),
    // Training and building.
    ("builder_charges", "+{} build charge{s} for each Builder"),
    ("free_builder_new_city", "A free Builder in each city you found"),
    ("settler_production_pct", "+{}% Production toward Settlers in this city"),
    ("naval_unit_production_pct", "+{}% Production toward ships in this city"),
    ("empire_naval_unit_production_pct", "+{}% Production toward ships in all your cities"),
    ("anti_cavalry_production_pct", "+{}% Production toward anti-cavalry units"),
    ("corps_army_production_pct", "Corps and Armies can be trained here, for {}% less"),
    ("fleet_armada_production_pct", "Fleets and Armadas can be trained here, for {}% less"),
    ("duplicate_naval_units", "A second ship each time you train one"),
    ("science_per_unit_cost_pct", "Science equal to {}% of the cost of each unit trained here, except civilians"),
    ("faith_purchase_land_units", "Land units can be bought with Faith"),
    ("builder_charge_space_project_pct",
     "A Builder can be spent on a district project, once a turn in each city: {}% of its cost for each charge left"),
    ("melee_anti_cavalry_ranged_xp_pct", "+{}% experience for melee, anti-cavalry and ranged units trained here"),
    ("cavalry_siege_xp_pct", "+{}% experience for cavalry and siege units trained here"),
    ("hetairoi_siege_xp_pct", "+{}% experience for Hetairoi and siege units trained here"),
    ("all_land_unit_xp_pct", "+{}% experience for land units trained here"),
    ("naval_unit_xp_pct", "+{}% experience for ships trained here"),
    ("air_unit_xp_pct", "+{}% experience for aircraft trained here"),
    ("air_slots", "Room for {} more aircraft"),
    ("airlift", "Land units can fly from here to another Airport, once you have Rapid Deployment"),
    // War and movement.
    ("defense", "+{} Combat Strength for a unit that defends this tile"),
    ("grant_fortification", "A unit on this tile is fortified at once"),
    ("heal_on_unit_kill", "Your units heal {} HP when they kill a unit"),
    ("cavalry_movement", "+{} Movement for cavalry trained here"),
    ("naval_movement", "+{} Movement for all your ships"),
    ("battering_ram_immunity", "Battering Rams do nothing against it"),
    ("siege_support_immunity", "Battering Rams and Siege Towers do nothing against it"),
    ("bridge_passage", "Land units can walk across it"),
    ("naval_passage", "Ships can sail through it"),
    ("archaeologist_open_borders", "Your Archaeologists can enter any country"),
    ("pillage_improvement_faith", "{} Faith each time you pillage an improvement"),
    ("pillage_district_faith", "{} Faith each time you pillage a district"),
    // Spies.
    ("spy_capacity", "A free Spy, and you can have {} more"),
    ("spy_production_pct", "+{}% Production toward Spies in all your cities"),
    ("offensive_spy_level", "Your Spies do missions as if {} level{s} higher"),
    ("enemy_spy_level_reduction",
     "Enemy Spies work as if {} level{s} lower here and in your cities with an Encampment"),
    ("spy_capture_or_kill_science_per_level", "{} Science for each level of an enemy Spy you capture or kill"),
    // Disasters.
    ("flood_immunity", "Floods on this river do no damage, but enrich the land half as often"),
    ("protect_coastal_lowlands", "Keeps the rising sea off this city's low coast"),
    ("cost_per_coastal_lowland", "Costs more for each low coastal tile and as the sea rises"),
    ("not_pillaged", "Cannot be pillaged"),
    // Appeal and Tourism.
    ("empire_appeal", "+{} Appeal on all your tiles"),
    ("city_appeal", "+{} Appeal on every tile of this city"),
    ("rainforest_marsh_adjacent_appeal", "+{} Appeal beside each Rainforest and Marsh you own"),
    ("tourism", "+{} Tourism"),
    ("tourism_after_conservation", "+{} Tourism once you have Conservation"),
    ("population_10_tourism", "+{} Tourism at 10 Population"),
    ("population_20_tourism", "+{} more Tourism at 20 Population"),
    ("population_10_tourism_after_flight", "+{} Tourism at 10 Population, once you have Flight"),
    ("population_20_tourism_after_flight", "+{} more Tourism at 20 Population, once you have Flight"),
    ("feature_tourism_after_flight",
     "+{} Tourism on each tile of this city with a feature or natural wonder, once you have Flight"),
    ("geothermal_fissure_tourism", "+{} Tourism if the city has a Geothermal Fissure"),
    ("coastal_wonder_tourism", "+{} Tourism for each wonder of this city on or beside the Coast"),
    ("golden_age_faith_tourism_pct", "+{}% to its Faith and Tourism in a Golden Age"),
    ("modern_civ_tourism_pct", "+{}% Tourism from this city to other civilizations, from the Modern era on"),
    ("city_religious_tourism_pct", "+{}% religious Tourism from this city"),
    ("religious_tourism_unreduced",
     "Your Relics and Holy Cities keep their full Tourism against players with The Enlightenment"),
    ("seaside_resort_tourism_pct", "+{}% Tourism from your Seaside Resorts"),
    ("city_improvement_park_tourism_pct", "+{}% Tourism from this city's improvements and National Parks"),
    ("rock_concert_tourism", "A Rock Band's concert here is worth {} Tourism more"),
];

/// The effects that say who can build it rather than what it does.
const REQUIREMENTS: &[(&str, &str)] = &[
    ("requires_river_city", "A city beside a river"),
    (
        "requires_hermetic_order",
        "Membership of the Hermetic Order",
    ),
    (
        "requires_owls_of_minerva",
        "Membership of the Owls of Minerva",
    ),
    ("requires_voidsingers", "Membership of the Voidsingers"),
];

/// Where a yield lands: `city_desert_food`, `_gold` and `_production` are one
/// sentence, "+2 Food, +1 Production, +2 Gold on each Desert tile …".
const PLACES: &[(&str, &str)] = &[
    ("empire_marsh", "on each Marsh in your empire"),
    ("empire_shrine", "from each Shrine in your empire"),
    (
        "empire_woods_rainforest",
        "on each Woods and Rainforest tile in your empire",
    ),
    ("empire_lake", "on each Lake tile in your empire"),
    ("empire_rainforest", "on each Rainforest in your empire"),
    (
        "empire_floodplain",
        "on each Floodplains tile in your empire",
    ),
    ("empire_route", "on each of your Trade Routes"),
    ("origin_route", "on each Trade Route from this city"),
    (
        "destination_route",
        "for whoever sends a Trade Route to this city",
    ),
    ("farm", "on each Farm in this city"),
    ("terrace_farm", "on each Terrace Farm in this city"),
    ("fishery", "on each Fishery in this city"),
    (
        "fresh_water_improved",
        "on each tile with fresh water and an improvement other than a Farm in this city",
    ),
    ("city_floodplain", "on each Floodplains tile in this city"),
    ("city_coast", "on each Coast tile in this city"),
    (
        "city_desert",
        "on each Desert tile in this city, Floodplains aside",
    ),
    ("city_rainforest", "on each Rainforest in this city"),
    ("city_tundra", "on each Tundra tile in this city"),
    ("city_mine_quarry", "from each Mine and Quarry in this city"),
    (
        "incoming_route_city",
        "for each foreign Trade Route that ends in this city",
    ),
    (
        "domestic_route_city",
        "on your own Trade Routes that end in this city",
    ),
    (
        "incoming_foreign_route",
        "to other civilizations on the Trade Routes they send here",
    ),
    (
        "domestic_route",
        "on each Trade Route from this city to another city of yours",
    ),
    (
        "international_route",
        "on each Trade Route from this city to another civilization",
    ),
    ("citizen", "from each specialist in this district"),
    ("building", "from each building in it"),
    (
        "foreign_continent",
        "if it is on another continent than your first Capital",
    ),
    ("powered", "while the city has the Power it needs"),
    ("electricity", "once you have Electricity"),
    (
        "cereal_resource",
        "from each Bonus resource with a Farm in this city",
    ),
    (
        "fresh_water_tile",
        "on each tile with fresh water in this city",
    ),
    ("coast_tile", "on each Coast tile in this city"),
    (
        "coastal_or_lake_tile",
        "on each Coast and Lake tile in this city",
    ),
    (
        "unimproved_coast",
        "on each unimproved Coast and Lake tile in this city",
    ),
    ("coastal_resource", "on each sea resource in this city"),
    ("visible_resource", "on each visible resource in this city"),
    ("coast_resource", "on each sea resource in this city"),
    ("reef", "on each Reef in this city"),
    (
        "rainforest_marsh",
        "on each Rainforest and Marsh in this city",
    ),
    (
        "passable_feature",
        "on each tile of this city with a natural wonder or feature that units can enter",
    ),
    (
        "charming_adjacent",
        "on each unimproved Charming tile beside it",
    ),
    (
        "breathtaking_adjacent",
        "on each unimproved Breathtaking tile beside it",
    ),
];

/// What these effects ask of the city or the player who builds it.
pub(super) fn requirement_words(effects: &EffectMap) -> Vec<String> {
    REQUIREMENTS
        .iter()
        .filter(|(key, _)| effects.get(key).is_some_and(|value| *value > 0.0))
        .map(|(_, words)| words.to_string())
        .collect()
}

/// The words for an effect that means the same wherever it stands.
pub(super) fn words_for(key: &str) -> Option<&'static str> {
    WORDS
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, words)| *words)
}

/// `words` with its marks filled in: `figure` is the effect's own, `other`
/// looks up the rest.
pub(super) fn fill(words: &str, figure: f64, other: &dyn Fn(&str) -> Option<f64>) -> String {
    let one = figure.abs() == 1.0;
    let mut line = words
        .replace("{}", &number(figure))
        .replace("{s}", if one { "" } else { "s" })
        .replace("{ies}", if one { "y" } else { "ies" });
    while let Some((before, rest)) = line.split_once('{') {
        let Some((key, after)) = rest.split_once('}') else {
            break;
        };
        line = format!("{before}{}{after}", number(other(key).unwrap_or(0.0)));
    }
    line
}

/// The sentences of the effects that are a yield and a place.
pub(super) fn place_words(effect: &dyn Fn(&str) -> Option<f64>) -> Vec<String> {
    // The page asks this of every building, wonder and district, and most have
    // none of these effects: so the figure is looked for first, by a name
    // written over the one before it.
    let mut key = String::new();
    PLACES
        .iter()
        .filter_map(|(place, words)| {
            let mut figure = |kind: &str| {
                key.clear();
                key.extend([place, "_", kind]);
                // A key with words of its own is no place's.
                effect(&key)
                    .filter(|_| words_for(&key).is_none())
                    .unwrap_or(0.0)
            };
            yields_summary(Yields {
                food: figure("food"),
                production: figure("production"),
                gold: figure("gold"),
                science: figure("science"),
                culture: figure("culture"),
                faith: figure("faith"),
            })
            .map(|yields| format!("{yields} {words}"))
        })
        .collect()
}

/// Every sentence for these effects, in the order of the tables above. A mod's
/// effect that has none is left out.
pub(super) fn effect_words(effects: &EffectMap, regional_range: i32) -> Vec<String> {
    let mut lines = place_words(&|key| effects.get(key).copied());
    for (key, words) in WORDS {
        let Some(&figure) = effects.get(key) else {
            continue;
        };
        if words.is_empty() {
            continue;
        }
        lines.push(fill(words, figure, &|key| {
            if key == "regional_range" {
                Some(f64::from(regional_range))
            } else {
                effects.get(key).copied()
            }
        }));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;

    /// Whether the tables say anything of `key`, or say that another does.
    fn has_words(key: &str) -> bool {
        WORDS
            .iter()
            .chain(REQUIREMENTS)
            .any(|(known, _)| *known == key)
            || PLACES.iter().any(|(place, _)| {
                key.strip_prefix(place).is_some_and(|kind| {
                    [
                        "_food",
                        "_production",
                        "_gold",
                        "_science",
                        "_culture",
                        "_faith",
                    ]
                    .contains(&kind)
                })
            })
    }

    #[test]
    fn every_effect_of_a_building_or_a_wonder_has_words() {
        let rules = Rules::shipped();
        let effects = rules
            .buildings
            .iter()
            .map(|(id, spec)| (id, &spec.effects))
            .chain(rules.wonders.iter().map(|(id, spec)| (id, &spec.effects)));
        let missing: Vec<String> = effects
            .flat_map(|(id, effects)| effects.keys().map(move |key| format!("{id}: {key}")))
            .filter(|named| !has_words(named.split_once(": ").unwrap().1))
            .collect();
        assert!(missing.is_empty(), "no words for {missing:?}");
    }

    #[test]
    fn no_sentence_is_left_with_a_hole_in_it() {
        let rules = Rules::shipped();
        for (id, spec) in &rules.buildings {
            for line in effect_words(&spec.effects, spec.regional_range) {
                assert!(!line.contains(['{', '}']), "{id}: {line}");
            }
        }
        for (id, spec) in &rules.wonders {
            for line in effect_words(&spec.effects, spec.regional_range) {
                assert!(!line.contains(['{', '}']), "{id}: {line}");
            }
        }
    }
}
