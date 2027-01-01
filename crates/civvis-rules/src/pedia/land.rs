//! What a district or a tile improvement does and where it can stand, in
//! words.
//!
//! As in `effects.rs`, a sentence is written once and its figures are read from
//! the rules in play.

use super::effects::{fill, place_words, words_for};
use super::{any_of, number, signed, title, title_in, with_article, yields_summary};
use crate::rules::{DistrictSpec, ImprovementSpec, Rules, Yields};
use crate::shared_sort::SharedSort;
use std::collections::BTreeMap;

type Facts = Vec<(String, String)>;
type Words = &'static [(&'static str, &'static str)];

/// A district's effects. The marks are those of `effects::WORDS`, which has the
/// words for any effect missing here.
const DISTRICTS: Words = &[
    (
        "zone_of_control",
        "Enemy units that come beside it must stop there (a zone of control)",
    ),
    (
        "geothermal_amenity",
        "+{} Amenit{ies} if it is beside a Geothermal Fissure",
    ),
    (
        "drought_protection",
        "The city loses no Food in a drought",
    ),
    ("flood_protection", "Floods on this river do no damage, but enrich the land half as often"),
    (
        "envoy_if_adjacent_city_center",
        "+{} Envoy{s} if it is beside the City Center",
    ),
    (
        "spy_defense_levels",
        "Enemy Spies work as if {} level{s} lower here and in the districts beside it",
    ),
    (
        "diplomatic_favor_per_foreign_mission",
        "+{} Diplomatic Favor a turn for each player with a Delegation or an Embassy in your Capital",
    ),
    (
        "culture_bomb",
        "The city takes the tiles beside it (a Culture Bomb)",
    ),
    (
        "border_growth_on_great_person",
        "Each Great Person you recruit adds a tile to your largest city with a Lavra",
    ),
    (
        "corps_army_discount_pct",
        "Corps and Armies trained in this city cost {}% less",
    ),
    (
        "corps_army_discount_civic_pct",
        "{}% less again with each of Mercenaries, Nationalism, Mobilization and Ideology",
    ),
    (
        "tourism_after_flight",
        "Tourism equal to its Culture once you have Flight",
    ),
    (
        "gold_faith_purchase_discount_pct",
        "What you buy in this city, with Gold or Faith, costs {}% less",
    ),
    (
        "naval_settler_production_pct",
        "+{}% Production toward ships and Settlers in this city",
    ),
    (
        "naval_heal_full",
        "Your ships inside this city's borders heal fully each turn",
    ),
    (
        "naval_movement",
        "+{} Movement for each ship trained in this city",
    ),
    (
        "foreign_continent_loyalty",
        "+{} Loyalty a turn for the city if it is on another continent than your first Capital",
    ),
    (
        "unlock_apprenticeship",
        "You learn Apprenticeship when it is finished",
    ),
    (
        "free_heavy_cavalry",
        "A free heavy cavalry unit when it is finished, and another with each building in it",
    ),
    // `appeal_housing` has the figures.
    ("appeal_housing_max", ""),
];

/// An improvement's effects. A key that means one thing for most and another
/// for one is written `improvement/key` for that one.
const IMPROVEMENTS: Words = &[
    (
        "drought_protection",
        "Its city loses no Food in a drought",
    ),
    // What stands beside it.
    (
        "adjacent_sea_resource_food",
        "+{} Food for each sea resource beside it",
    ),
    (
        "adjacent_bonus_culture",
        "+{} Culture for each Bonus resource beside it (+{adjacent_bonus_culture_after_exploration} once you have Exploration)",
    ),
    ("adjacent_bonus_culture_after_exploration", ""),
    (
        "batey/adjacent_entertainment_complex_culture",
        "+{} Culture for each Entertainment Complex beside it (+{adjacent_entertainment_complex_culture_after_exploration} once you have Exploration)",
    ),
    (
        "adjacent_entertainment_complex_culture_after_exploration",
        "",
    ),
    (
        "adjacent_entertainment_complex_culture",
        "+{} Culture for each Entertainment Complex beside it",
    ),
    (
        "mekewap/adjacent_luxury_gold",
        "+{} Gold if a Luxury resource is beside it",
    ),
    (
        "adjacent_luxury_gold",
        "+{} Gold for each Luxury resource beside it",
    ),
    (
        "adjacent_luxury_gold_after_cartography",
        "+{} more Gold for each Luxury resource beside it once you have Cartography",
    ),
    (
        "adjacent_bonus_pair_food",
        "+{} Food for every 2 Bonus resources beside it, or for each one once you have Conservation",
    ),
    ("adjacent_bonus_food_after_conservation", ""),
    (
        "adjacent_district_pair_food_after_feudalism",
        "+{} Food for every 2 districts beside it once you have Feudalism, or for each one once you have Replaceable Parts",
    ),
    ("adjacent_district_food_after_replaceable_parts", ""),
    (
        "adjacent_district_pair_faith",
        "+{} Faith for every 2 districts beside it",
    ),
    (
        "adjacent_fishing_boats_production",
        "+{} Production for each Fishing Boats beside it, and each of those gets as much",
    ),
    (
        "adjacent_fishing_boats_food",
        "+{} Food for each Fishing Boats beside it",
    ),
    (
        "adjacent_reef_culture",
        "+{} Culture, and as much Tourism, for each Reef beside it",
    ),
    (
        "adjacent_city_center_gold",
        "+{} Gold for each City Center beside it",
    ),
    (
        "adjacent_city_center_culture",
        "+{} Culture for each City Center beside it",
    ),
    (
        "adjacent_commercial_hub_gold",
        "+{} Gold for each Commercial Hub beside it",
    ),
    (
        "adjacent_holy_site_culture",
        "+{} Culture for each Holy Site beside it",
    ),
    (
        "adjacent_holy_site_faith",
        "+{} Faith for each Holy Site beside it",
    ),
    (
        "adjacent_theater_square_culture",
        "+{} Culture for each Theater Square beside it",
    ),
    (
        "adjacent_campus_science",
        "+{} Science for each Campus beside it (+{adjacent_campus_science_after_scientific_theory} once you have Scientific Theory)",
    ),
    ("adjacent_campus_science_after_scientific_theory", ""),
    (
        "adjacent_campus_holy_site_science",
        "+{} Science for each Campus and Holy Site beside it",
    ),
    (
        "adjacent_stadium_culture",
        "+{} Culture for each Entertainment Complex with a Stadium beside it",
    ),
    (
        "adjacent_aqueduct_production",
        "+{} Production for each Aqueduct beside it",
    ),
    (
        "fresh_water_production",
        "+{} Production beside fresh water, if no Aqueduct is beside it",
    ),
    (
        "adjacent_wonder_faith",
        "+{} Faith if a wonder is beside it",
    ),
    (
        "adjacent_wonder_culture",
        "+{} Culture for each wonder beside it (+{adjacent_wonder_culture_after_flight} once you have Flight)",
    ),
    ("adjacent_wonder_culture_after_flight", ""),
    (
        "adjacent_hill_mountain_faith",
        "+{} Faith for each Hills and Mountain tile beside it",
    ),
    (
        "adjacent_mountain_food",
        "+{} Food for each Mountain beside it",
    ),
    (
        "adjacent_tundra_snow_culture",
        "+{} Culture for each Tundra and Snow tile beside it",
    ),
    (
        "adjacent_coast_lake_culture",
        "+{} Culture beside the Coast or a Lake",
    ),
    (
        "volcanic_adjacent_or_on_culture",
        "+{} Culture on or beside Volcanic Soil",
    ),
    (
        "adjacent_woods_rainforest_pair_faith",
        "+{} Faith for every 2 Woods beside it and for every 2 Rainforests, or for each one once you have Humanism",
    ),
    ("adjacent_woods_rainforest_faith_after_humanism", ""),
    (
        "adjacent_great_wall_gold",
        "+{} Gold for each Great Wall beside it",
    ),
    (
        "adjacent_pasture_faith",
        "+{} Faith for each Pasture beside it (+{adjacent_pasture_faith_after_stirrups} once you have Stirrups)",
    ),
    ("adjacent_pasture_faith_after_stirrups", ""),
    (
        "adjacent_pasture_food",
        "+{} Food for each Pasture beside it",
    ),
    (
        "adjacent_pasture_production_after_steam_power",
        "+{} Production for each Pasture beside it, on the Pasture's tile, once you have Steam Power",
    ),
    (
        "adjacent_outback_pair_production_after_steam_power",
        "+{} Production for every 2 Outback Stations beside it once you have Steam Power",
    ),
    (
        "adjacent_outback_pair_food_after_rapid_deployment",
        "+{} Food for every 2 Outback Stations beside it once you have Rapid Deployment",
    ),
    (
        "adjacent_plantation_pair_food",
        "+{} Food for every 2 Plantations beside it, or for each one once you have Replaceable Parts",
    ),
    ("adjacent_plantation_food_after_replaceable_parts", ""),
    (
        "adjacent_hacienda_pair_production",
        "+{} Production, here and on Plantations, for every 2 Haciendas beside the tile, or for each one once you have Rapid Deployment",
    ),
    ("adjacent_hacienda_production_after_rapid_deployment", ""),
    (
        "adjacent_polder_food",
        "+{} Food for each Polder beside it (+{adjacent_polder_food_after_replaceable_parts} once you have Replaceable Parts)",
    ),
    ("adjacent_polder_food_after_replaceable_parts", ""),
    (
        "adjacent_polder_production_after_replaceable_parts",
        "+{} Production for each Polder beside it once you have Replaceable Parts",
    ),
    ("adjacent_farm_food", "+{} Food for each Farm beside it"),
    (
        "adjacent_terrace_farm_pair_food_after_feudalism",
        "+{} Food for every 2 Terrace Farms beside it once you have Feudalism, or for each one once you have Replaceable Parts",
    ),
    ("adjacent_terrace_farm_food_after_replaceable_parts", ""),
    (
        "adjacent_moai_pair_culture",
        "+{} Culture for every 2 Moai beside it, or for each one once you have Medieval Faires",
    ),
    ("adjacent_moai_culture_after_medieval_faires", ""),
    // The Nazca Line pays the tiles around it.
    ("adjacent_tile_faith", "+{} Faith on each tile beside it"),
    (
        "adjacent_resource_faith",
        "+{} more Faith on each tile beside it with a resource",
    ),
    (
        "adjacent_desert_food_after_civil_service",
        "+{} Food on each Desert tile beside it once you have Civil Service",
    ),
    (
        "adjacent_flat_production_after_mass_production",
        "+{} Production on each flat land tile beside it once you have Mass Production",
    ),
    // The ground it stands on.
    ("flat_production", "+{} Production on flat land"),
    ("floodplains_culture", "+{} Culture on Floodplains"),
    ("river_culture", "+{} Culture beside a river"),
    ("river_gold", "+{} Gold beside a river"),
    ("appeal_science_percent", "Science equal to {}% of its Appeal"),
    ("appeal_culture_percent", "Culture equal to {}% of its Appeal"),
    ("appeal_gold", "Gold equal to its Appeal"),
    ("appeal_faith", "Faith equal to its Appeal"),
    (
        "national_park/appeal_tourism",
        "Tourism equal to the Appeal of its four tiles",
    ),
    ("appeal_tourism", "Tourism equal to its Appeal"),
    ("gold_tourism", "Tourism equal to the Gold it adds"),
    (
        "faith_tourism_after_flight",
        "Tourism equal to its Faith once you have Flight",
    ),
    (
        "food_tourism_after_flight",
        "Tourism equal to its Food once you have Flight",
    ),
    // The city.
    (
        "liang_production",
        "+{} Production while Liang governs the city and has Aquaculture",
    ),
    (
        "liang_culture",
        "+{} Culture while Liang governs the city and has Parks and Recreation",
    ),
    ("amenity", ""),
    ("amenity_after_guilds", "+{} Amenit{ies} once you have Guilds"),
    ("adjacent_entertainment_complex_amenity", "+{} Amenit{ies} beside an Entertainment Complex"),
    (
        "adjacent_water_amenity",
        "+{} Amenit{ies} for the city if it is beside water",
    ),
    (
        "city_amenity",
        "+{} Amenit{ies} for the city from each of these in it, up to {city_amenity_limit} of them, or up to {city_amenity_limit_after_natural_history} once you have Natural History",
    ),
    ("city_amenity_limit", ""),
    ("city_amenity_limit_after_natural_history", ""),
    (
        "host_city_amenity",
        "+{} Amenit{ies} for its city, and +{nearby_city_amenity} for each of your {nearby_city_count} cities nearest to it",
    ),
    ("nearby_city_amenity", ""),
    ("nearby_city_count", ""),
    ("city_loyalty", "+{} Loyalty a turn for the city"),
    (
        "foreign_continent_city_loyalty",
        "+{} Loyalty a turn for the city if it is on another continent than your first Capital",
    ),
    (
        "city_distinct_terrain_culture",
        "+{} Culture, and as much Tourism, for each kind of terrain that at least one of your cities stands on",
    ),
    ("power", "+{} Power for the city"),
    ("power_after_synthetic_materials", "+{} Power once you have Synthetic Materials"),
    ("great_merchant_points", "+{} Great Merchant point{s} a turn"),
    (
        "international_trade_gold_at_origin",
        "+{} Gold on each Trade Route from the city to another civilization",
    ),
    (
        "foreign_route_gold",
        "+{} Gold and +{foreign_route_production} Production on each Trade Route you send to the city it is in",
    ),
    ("foreign_route_production", ""),
    (
        "first_build_random_tech",
        "The first one you build teaches you {} technology, chosen at random",
    ),
    // Units.
    (
        "religious_unit_heal_rate",
        "Your religious units on it heal {} HP a turn",
    ),
    ("maori_heal_after_action", "Your units on it heal even after they move or fight"),
    ("air_slots", "Room for {} aircraft"),
    (
        "passage",
        "A unit beside it can go in and come out beside this or any other tunnel in the same mountains, for 2 Movement or less",
    ),
    ("movement_change", "+{} Movement to enter"),
    ("unworkable", "The city's citizens cannot work this tile"),
    // Said under its own label.
    ("adjacent_appeal", ""),
    // No rule of this game reads these.
    ("hostile_movement_penalty", ""),
    ("ai_value", ""),
];

/// The yields a key can end in, in the order a page prints them.
pub(super) const YIELDS: [&str; 6] = ["food", "production", "gold", "science", "culture", "faith"];

/// The land a Builder can work, in the order the pages name it.
const LAND: [&str; 5] = ["desert", "grassland", "plains", "tundra", "snow"];

fn of_kind(kind: &str, amount: f64) -> Yields {
    let mut yields = Yields::default();
    match kind {
        "food" => yields.food = amount,
        "production" => yields.production = amount,
        "gold" => yields.gold = amount,
        "science" => yields.science = amount,
        "culture" => yields.culture = amount,
        _ => yields.faith = amount,
    }
    yields
}

/// What two of the same source pay.
fn doubled(mut yields: Yields) -> Yields {
    yields.scale(2.0);
    yields
}

/// "Desert, Grassland or Plains".
fn either(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// The name of a technology or civic.
fn node_title(rules: &Rules, node: &str) -> Option<String> {
    if rules.techs.contains_key(node) {
        Some(title(node))
    } else {
        rules
            .civics
            .contains_key(node)
            .then(|| title_in("civics", node))
    }
}

/// `production_after_civil_service`: what a technology or civic adds, when the
/// key says no more than that.
fn later_words(rules: &Rules, key: &str, figure: f64) -> Option<String> {
    let (what, node) = key.split_once("_after_")?;
    let node = node_title(rules, node)?;
    let gain = if what == "housing" {
        format!("+{} Housing", number(figure))
    } else {
        YIELDS.contains(&what).then_some(())?;
        yields_summary(of_kind(what, figure))?
    };
    Some(format!("{gain} once you have {node}"))
}

/// Every sentence for these effects. A mod's effect that has none is left out.
fn lines(rules: &Rules, own: Words, id: &str, effects: &BTreeMap<String, f64>) -> Vec<String> {
    let figure = |key: &str| effects.get(key).copied();
    let mut lines = place_words(&figure);
    for (key, amount) in effects {
        let for_this_one = format!("{id}/{key}");
        let words = own
            .iter()
            .find(|(known, _)| *known == for_this_one)
            .or_else(|| own.iter().find(|(known, _)| *known == key))
            .map(|(_, words)| *words)
            .or_else(|| words_for(key));
        match words {
            Some("") => {}
            Some(words) => lines.push(fill(words, *amount, &figure)),
            None => lines.extend(later_words(rules, key, *amount)),
        }
    }
    lines
}

/// What a source of an adjacency bonus is called, for one and for two.
fn source_names(source: &str) -> (String, String) {
    let named = |one: &str, two: &str| (one.to_string(), two.to_string());
    match source {
        "district" => named("district", "districts"),
        "wonder" => named("wonder", "wonders"),
        "natural_wonder" => named("natural wonder tile", "natural wonder tiles"),
        "resource" => named("resource", "resources"),
        "coast_resource" | "sea_resource" => named("sea resource", "sea resources"),
        "strategic_resource" => named("Strategic resource", "Strategic resources"),
        "luxury_resource" => named("Luxury resource", "Luxury resources"),
        "forest" | "woods" => named("Woods", "Woods"),
        "pamukkale" | "great_barrier_reef" => (
            format!("{} tile", title(source)),
            format!("{} tiles", title(source)),
        ),
        _ => (title(source), format!("{}s", title(source))),
    }
}

/// One source's gain: "+2 Science", or "+1 Faith for every 2" where the rules
/// pay half.
pub(super) fn adjacency_gain(yields: Yields) -> Option<String> {
    if yields.total().abs() < 1.0 {
        Some(format!("{} for every 2", yields_summary(doubled(yields))?))
    } else {
        yields_summary(yields)
    }
}

/// The name a feature goes by among the sources of an adjacency bonus.
pub(super) fn adjacency_source(feature: &str) -> &str {
    match feature {
        "jungle" => "rainforest",
        other => other,
    }
}

/// Districts whose own bonus comes on top of the one every district gives.
const ALSO_A_DISTRICT: &[&str] = &[
    "city_center",
    "government_plaza",
    "entertainment_complex",
    "water_park",
];

/// The adjacency bonuses of a district, one line for each amount. A half pays
/// for each full pair: `add_adjacency` drops what is left over.
fn adjacency_words(adjacency: &BTreeMap<String, Yields>) -> Vec<String> {
    let mut lines = Vec::new();
    let mut each: Vec<(String, f64, Vec<String>)> = Vec::new();
    // Where every district pays in full, these pay their own bonus besides.
    let any_district = adjacency.get("district");
    let any_district = any_district.is_some_and(|yields| yields.total() >= 1.0);
    for (source, yields) in adjacency {
        let total = yields.total();
        let half = total.abs() < 1.0;
        let Some(mut gain) = yields_summary(if half { doubled(*yields) } else { *yields }) else {
            continue;
        };
        if any_district && ALSO_A_DISTRICT.contains(&source.as_str()) {
            gain.push_str(" more");
        }
        let (one, two) = source_names(source);
        // The rules pay the Great Barrier Reef as they do any Reef.
        let great = (source == "reef").then(|| source_names("great_barrier_reef").0);
        let ones = great.into_iter().chain([one]);
        if half {
            lines.push(format!("{gain} for every 2 {two} beside it"));
            continue;
        }
        match source.as_str() {
            "self" => lines.insert(0, format!("{gain} wherever it stands")),
            "river" => lines.insert(0, format!("{gain} beside a river")),
            _ => match each.iter_mut().find(|(known, ..)| *known == gain) {
                Some((.., names)) => names.extend(ones),
                None => each.push((gain, total, ones.collect())),
            },
        }
    }
    each.sort_by_shared(|a, b| b.1.total_cmp(&a.1));
    // "+1 more for a City Center" comes after what every district pays.
    if any_district {
        let every = |row: &(String, f64, Vec<String>)| !row.2.contains(&"district".to_string());
        each.sort_by_key_shared(every);
    }
    let whole = each
        .into_iter()
        .map(|(gain, _, names)| format!("{gain} for each {} beside it", either(&names)));
    let first = lines
        .iter()
        .take_while(|line| !line.contains("every 2"))
        .count();
    lines.splice(first..first, whole);
    lines
}

/// The districts that earn more beside `source`, which is a district or an
/// improvement: "+2 Production for an Industrial Zone beside it".
fn helps(rules: &Rules, source: &str) -> Vec<String> {
    rules
        .districts
        .iter()
        .filter(|(_, spec)| spec.unique_to.is_none())
        .filter_map(|(id, spec)| {
            let yields = spec.adjacency.get(source)?;
            let what = with_article(id);
            Some(if yields.total().abs() < 1.0 {
                let two = source_names(source).1;
                let gain = yields_summary(doubled(*yields))?;
                format!("{gain} for {what} beside 2 {two}")
            } else {
                format!("{} for {what} beside it", yields_summary(*yields)?)
            })
        })
        .collect()
}

/// Housing that follows the tile's Appeal (`Game::district_housing_with_spec`).
fn appeal_housing(most: f64) -> String {
    let steps: &[(&str, f64)] = if most >= 6.0 {
        &[
            ("Breathtaking", 6.0),
            ("Charming", 5.0),
            ("Average", 4.0),
            ("Uninviting", 3.0),
            ("Disgusting", 2.0),
        ]
    } else {
        &[("Breathtaking", 3.0), ("Charming", 2.0), ("Average", 1.0)]
    };
    let steps: Vec<String> = steps
        .iter()
        .map(|(appeal, housing)| format!("{} if {appeal}", number(housing.min(most))))
        .collect();
    format!("By the tile's Appeal: {}", steps.join(", "))
}

fn district_placement(spec: &DistrictSpec) -> Option<&'static str> {
    Some(match spec.placement.as_str() {
        "coast" | "water_park" => "on a Coast or Lake tile beside land, but not on a Reef",
        "flat_land" => "on flat land",
        "hills" => "on Hills",
        "hills_adjacent_city" => "on Hills beside the City Center",
        "not_adjacent_city" => "on land that is not beside a City Center",
        "forest" => "on Woods or Rainforest",
        "vietnam_feature" => "on Woods, Rainforest or Marsh",
        "aqueduct" => "beside the City Center, and beside a river, a Lake, an Oasis or a Mountain",
        "dam" => "on Floodplains where the river runs along two or more sides of the tile",
        "canal" => "on flat land where it can join two waters, or a water and a City Center, never beside another Canal",
        _ if spec.buildable => "on land",
        _ => return None,
    })
}

/// Everything a district's page says after its price and what unlocks it.
pub(super) fn district_facts(rules: &Rules, id: &str, spec: &DistrictSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    if spec.maintenance > 0.0 {
        say("Maintenance", format!("{} Gold", number(spec.maintenance)));
    }
    if let Some(placement) = district_placement(spec) {
        say("Placement", placement.to_string());
    }
    if spec.buildable {
        say(
            "District limit",
            if spec.specialty {
                "It counts: a city can have 1, and 1 more at 4, 7, 10 Population and so on"
            } else {
                "It does not count, so a city can have it at any Population"
            }
            .to_string(),
        );
        let family = spec.replaces.map_or(id, |base| base.as_str());
        match (spec.max_per_empire, spec.max_per_city) {
            (Some(1), _) => say("How many", "One in your empire".to_string()),
            _ if family == "dam" => say("How many", "One on each river".to_string()),
            (_, None) => say("How many", "As many as you like in a city".to_string()),
            _ => say("How many", "One in each city".to_string()),
        }
    }
    if let Some(yields) = yields_summary(spec.yields) {
        say("Yields", yields);
    }
    for line in adjacency_words(&spec.adjacency) {
        say("Adjacency bonus", line);
    }
    // A unique district's specialists are paid as those of the one it replaces.
    let family = spec
        .replaces
        .and_then(|base| rules.districts.get(base.as_str()))
        .unwrap_or(spec);
    if let Some(yields) = yields_summary(family.citizen_yields) {
        say("Each specialist", yields);
    }
    for (label, value) in super::people_and_works(&spec.great_person_points, &BTreeMap::new()) {
        say(&label, value);
    }
    if let Some(most) = spec.effects.get("appeal_housing_max") {
        say("Housing", appeal_housing(*most));
    }
    let family = spec.replaces.map_or(id, |base| base.as_str());
    if family == "aqueduct" {
        say(
            "Housing",
            "The city's own rises to 7 with fresh water (from 5), or to 6 without (from 3 on the Coast, 2 elsewhere)"
                .to_string(),
        );
    }
    for (label, value) in [("Housing", spec.housing), ("Amenities", spec.amenity)] {
        if value != 0.0 {
            say(label, signed(value));
        }
    }
    if spec.appeal != 0.0 {
        say("Appeal beside it", signed(spec.appeal));
    }
    if spec.loyalty != 0.0 {
        say(
            "Effect",
            format!("{} Loyalty a turn for the city", signed(spec.loyalty)),
        );
    }
    if spec.trade_route_capacity > 0 {
        say(
            "Effect",
            format!("+{} Trade Route capacity", spec.trade_route_capacity),
        );
    }
    if spec.air_slots > 0 {
        say("Effect", format!("Room for {} aircraft", spec.air_slots));
    }
    if spec.defense > 0.0 {
        say(
            "Effect",
            "Enemies must attack it to take it, and it can shoot at them once the city has walls"
                .to_string(),
        );
    }
    if family == "spaceport" {
        say(
            "Effect",
            "The city can build the space projects that win a Science Victory".to_string(),
        );
    }
    if id == "lavra" {
        say(
            "Effect",
            "A religious unit of the city's religion defends better on or beside it, by its Faith and that of its buildings"
                .to_string(),
        );
    }
    for line in lines(rules, DISTRICTS, id, &spec.effects) {
        say("Effect", line);
    }
    for line in helps(rules, family) {
        say("Helps", line);
    }
    if !spec.excludes.is_empty() {
        say("Never with", any_of(&spec.excludes));
    }
    if let Some(base) = spec.replaces {
        say("Replaces", title(&base));
    }
    facts
}

/// The land an improvement can be built on, without what must be beside it.
fn ground(spec: &ImprovementSpec) -> Option<String> {
    let has = |name: &str| spec.terrain.iter().any(|terrain| terrain == name);
    if has("mountain") {
        return Some("on a Mountain".to_string());
    }
    if spec.resource_only {
        return Some(
            if spec.water {
                "on a water tile with one of its resources"
            } else {
                "on a land tile with one of its resources"
            }
            .to_string(),
        );
    }
    let missing: Vec<&str> = LAND.into_iter().filter(|land| !has(land)).collect();
    let land = match missing.as_slice() {
        [] => "land".to_string(),
        [one] => format!("land that is not {}", title(one)),
        _ => either(
            &spec
                .terrain
                .iter()
                .map(|name| match spec.flat_terrain.contains(name) {
                    true => format!("flat {}", title(name)),
                    false => title(name),
                })
                .collect::<Vec<_>>(),
        ),
    };
    let hills = spec.requires_hills
        || spec.hills_or_resource
        || spec.hills_or_resource_or_feature
        || spec.hills_or_feature;
    let mut ground: Vec<String> = Vec::new();
    if !land.is_empty() {
        ground.push(match (hills, spec.requires_flat, missing.len()) {
            (true, _, 0) => "on Hills".to_string(),
            (true, _, 1) => format!("on Hills that are not {}", title(missing[0])),
            (true, ..) => format!("on {land} Hills"),
            (_, true, _) => format!("on flat {land}"),
            _ => format!("on {land}"),
        });
    }
    // The kinds of Floodplains are one to the reader.
    let mut features: Vec<String> = Vec::new();
    for feature in &spec.feature {
        let shown = if feature.ends_with("floodplains") {
            "Floodplains".to_string()
        } else if feature == "geothermal_fissure" {
            with_article(feature)
        } else {
            title(feature)
        };
        if !features.contains(&shown) {
            features.push(shown);
        }
    }
    if !features.is_empty() {
        ground.push(format!("on {}", either(&features)));
    }
    for (feature, civic) in &spec.feature_after_civic {
        ground.push(format!(
            "on {} once you have {}",
            title(feature),
            title_in("civics", civic)
        ));
    }
    if !spec.resources.is_empty() {
        ground.push("on a tile with one of its resources".to_string());
    }
    (!ground.is_empty()).then(|| ground.join(", or "))
}

fn improvement_placement(id: &str, spec: &ImprovementSpec) -> String {
    let mut placement: Vec<String> = match id {
        "national_park" => vec![
            "on four tiles of one city that make a diamond, with nothing built on them, each of them a Mountain, a natural wonder or a tile of Charming or Breathtaking Appeal"
                .to_string(),
        ],
        _ => ground(spec).into_iter().collect(),
    };
    let classes: Vec<String> = spec
        .requires_adjacent_resource_classes
        .iter()
        .map(|class| title(class))
        .collect();
    if !classes.is_empty() {
        placement.push(format!("beside a {} resource", either(&classes)));
    }
    if spec.requires_adjacent_water_resource {
        placement.push("beside a sea resource".to_string());
    }
    match spec.requires_adjacent_passable_land {
        0 => {}
        1 => placement.push("beside land".to_string()),
        least => placement.push(format!(
            "beside {least} or more land tiles that units can enter"
        )),
    }
    match id {
        "seaside_resort" => {
            placement.push("beside water".to_string());
            placement.push("with Breathtaking Appeal".to_string());
        }
        "great_wall" => {
            placement.push("along the edge of your land, in a line".to_string());
        }
        _ => {}
    }
    if let Some(least) = spec.min_appeal {
        placement.push(match least {
            4 => "with Breathtaking Appeal".to_string(),
            2 => "with Charming Appeal or better".to_string(),
            _ => format!("with an Appeal of {least} or more"),
        });
    }
    if !spec.forbids_adjacent_features.is_empty() {
        let features: Vec<String> = spec
            .forbids_adjacent_features
            .iter()
            .map(|feature| title(feature))
            .collect();
        placement.push(format!("not beside {}", either(&features)));
    }
    if !spec.same_adjacent_valid {
        placement.push("not beside another one".to_string());
    }
    if spec.requires_foreign_territory {
        placement.push(if spec.requires_open_borders {
            "in the land of another civilization or a city-state that lets your units in"
                .to_string()
        } else {
            "in another player's land".to_string()
        });
    } else if spec.can_build_outside_territory {
        placement.push("in your land or land nobody owns".to_string());
    }
    placement.join(", ")
}

/// What technologies and civics add to an improvement's own yields: the trees
/// hold them as `mine_production`.
fn tree_words(rules: &Rules, id: &str) -> Vec<String> {
    let mut lines = Vec::new();
    // Each with its era, so that a page names the earliest first.
    let sources = |key: &str| -> Vec<(String, f64, usize)> {
        rules
            .tree_effects
            .get(key)
            .map(|sources| {
                let techs = sources.techs.iter();
                techs
                    .chain(&sources.civics)
                    .filter_map(|(node, amount)| {
                        let row = rules.techs.get(node).or_else(|| rules.civics.get(node))?;
                        Some((node_title(rules, node)?, *amount, row.era))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    for kind in YIELDS {
        let mut nodes = sources(&format!("{id}_{kind}"));
        if kind == "production" && matches!(id, "oil_well" | "offshore_oil_rig") {
            nodes.extend(sources("oil_improvement_production"));
        }
        nodes.sort_by_key_shared(|(_, _, era)| *era);
        let Some(((first, amount, _), rest)) = nodes.split_first() else {
            continue;
        };
        let Some(gain) = yields_summary(of_kind(kind, *amount)) else {
            continue;
        };
        let mut line = format!("{gain} once you have {first}");
        for (node, amount, _) in rest {
            line += &format!(", {} more with {node}", signed(*amount));
        }
        lines.push(line);
    }
    if id == "farm" {
        let pairs = sources("farm_pair_adjacency_food");
        let singles = sources("farm_adjacency_food");
        if let (Some((pair, food, _)), Some((single, ..))) = (pairs.first(), singles.first()) {
            lines.push(format!(
                "+{} Food for every 2 Farms beside it once you have {pair}, or for each one once you have {single}",
                number(*food)
            ));
        }
        for (node, ..) in sources("hill_farms") {
            lines.push(format!("It can be built on Hills once you have {node}"));
        }
    }
    if id == "great_wall" {
        for (node, culture, _) in sources("great_wall_culture_adjacency") {
            lines.push(format!(
                "+{} Culture for each Great Wall beside it once you have {node}",
                number(culture)
            ));
        }
    }
    lines
}

/// What the row of an improvement does not hold: the engine's own rules.
fn engine_words(id: &str) -> &'static [&'static str] {
    match id {
        "nubian_pyramid" => &[
            "+1 Food for each City Center beside it",
            "+1 of its own yield for each Campus, Commercial Hub, Harbor, Holy Site, Industrial Zone and Theater Square beside it, such as Science for a Campus",
        ],
        "missile_silo" => &["Nuclear and Thermonuclear Devices can be launched from it"],
        "barbarian_camp" => &[
            "Barbarian units come from it until a military unit moves in and clears it",
        ],
        "goody_hut" => &["The first unit to enter it gets a reward for its player, once"],
        "meteor_goody" => &["The first unit to enter it gets a free heavy cavalry unit"],
        "industry" => &[
            "Only in the Monopolies and Corporations mode",
            "It takes the place of the improvement on a Luxury you have two or more of, one to a city",
        ],
        "corporation" => &[
            "Only in the Monopolies and Corporations mode",
            "A Great Merchant turns an Industry into it",
        ],
        _ => &[],
    }
}

/// Everything an improvement's page says after its yields and what unlocks it.
pub(super) fn improvement_facts(rules: &Rules, id: &str, spec: &ImprovementSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    if spec.unbuildable {
        say("Built by", "Nobody".to_string());
    } else {
        let mut builders: Vec<String> = rules
            .units
            .iter()
            .filter(|(_, unit)| unit.builds.iter().any(|built| built == id))
            .map(|(unit, _)| title(unit))
            .collect();
        if spec.builder_buildable {
            builders.insert(0, title("builder"));
        }
        if !builders.is_empty() {
            say("Built by", either(&builders));
        }
        let placement = improvement_placement(id, spec);
        if !placement.is_empty() {
            say("Placement", placement);
        }
        if spec.build_on_adjacent_plot {
            say("Built from", "A tile beside it".to_string());
        }
    }
    if spec.one_per_city {
        say("How many", "One in each city".to_string());
    }
    match id {
        "fishery" => say(
            "Requires",
            "Liang governs the city and has Aquaculture".into(),
        ),
        "city_park" => say(
            "Requires",
            "Liang governs the city and has Parks and Recreation".into(),
        ),
        "archaeological_dig" | "shipwreck_excavation" => {
            say(
                "Requires",
                "An empty Great Work slot for an artifact".into(),
            );
        }
        _ => {}
    }
    if spec.housing != 0.0 {
        say("Housing", signed(spec.housing));
    }
    if let Some(amenity) = spec.effects.get("amenity") {
        say("Amenities", signed(*amenity));
    }
    if let Some(appeal) = spec.effects.get("adjacent_appeal") {
        say("Appeal beside it", signed(*appeal));
    }
    for line in engine_words(id) {
        say("Effect", line.to_string());
    }
    for line in lines(rules, IMPROVEMENTS, id, &spec.effects) {
        say("Effect", line);
    }
    for line in tree_words(rules, id) {
        say("Effect", line);
    }
    if crate::rules::CULTURE_DRAWS_AFTER_FLIGHT.contains(&id) {
        for (node, _) in rules
            .tree_effects
            .get("improvement_culture_tourism")
            .iter()
            .flat_map(|sources| sources.techs.iter().chain(&sources.civics))
        {
            if let Some(node) = node_title(rules, node) {
                say(
                    "Effect",
                    format!("Tourism equal to the Culture of its tile beyond what the bare land gives, once you have {node}"),
                );
            }
        }
    }
    for line in helps(rules, id) {
        say("Helps", line);
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each district and improvement a game can have, with its table.
    fn rows(rules: &Rules) -> Vec<(&str, Words, &BTreeMap<String, f64>)> {
        let districts = rules
            .districts
            .iter()
            .map(|(id, spec)| (id.as_str(), DISTRICTS, &spec.effects));
        let improvements = rules
            .improvements
            .iter()
            .filter(|(id, spec)| spec.is_in_play(id))
            .map(|(id, spec)| (id.as_str(), IMPROVEMENTS, &spec.effects));
        districts.chain(improvements).collect()
    }

    fn facts(id: &str, label: &str) -> Vec<String> {
        let rules = Rules::shipped();
        let all = match rules.districts.get(id) {
            Some(spec) => district_facts(&rules, id, spec),
            None => improvement_facts(&rules, id, &rules.improvements[id]),
        };
        all.into_iter()
            .filter(|(known, _)| known == label)
            .map(|(_, value)| value)
            .collect()
    }

    #[test]
    fn every_effect_of_a_district_or_an_improvement_has_words() {
        let rules = Rules::shipped();
        let mut missing = Vec::new();
        for (id, own, effects) in rows(&rules) {
            for (key, amount) in effects {
                let named = own
                    .iter()
                    .any(|(known, _)| known == key || *known == format!("{id}/{key}"))
                    || words_for(key).is_some();
                let alone = BTreeMap::from([(key.clone(), *amount)]);
                if !named && lines(&rules, own, id, &alone).is_empty() {
                    missing.push(format!("{id}: {key}"));
                }
            }
        }
        assert!(missing.is_empty(), "no words for {missing:?}");
    }

    #[test]
    fn no_line_names_a_figure_the_rules_do_not_have() {
        let rules = Rules::shipped();
        for (id, own, effects) in rows(&rules) {
            for line in lines(&rules, own, id, effects) {
                assert!(!line.contains(['{', '}']), "{id}: {line}");
                assert!(!line.contains("+0"), "{id}: {line}");
            }
        }
    }

    #[test]
    fn a_district_says_where_it_stands_and_what_it_earns() {
        assert_eq!(
            facts("campus", "Adjacency bonus"),
            [
                "+2 Science for each Geothermal Fissure, Pamukkale tile, Great Barrier Reef tile or Reef beside it",
                "+1 Science for each Government Plaza or Mountain beside it",
                "+1 Science for every 2 districts beside it",
                "+1 Science for every 2 Rainforests beside it",
            ]
        );
        // Its specialists are those of the district it replaces.
        assert_eq!(facts("seowon", "Each specialist"), ["+2 Science"]);
        assert_eq!(facts("dam", "How many"), ["One on each river"]);
        assert!(facts("lavra", "Effect")[0].starts_with("A religious unit"));
        assert_eq!(
            facts("mine", "Helps"),
            ["+1 Production for an Industrial Zone beside 2 Mines"]
        );
        for (id, spec) in &Rules::shipped().districts {
            assert_eq!(facts(id, "Placement").is_empty(), !spec.buildable, "{id}");
        }
    }

    #[test]
    fn an_improvement_says_who_builds_it_and_where() {
        assert_eq!(facts("fort", "Built by"), ["Military Engineer"]);
        assert_eq!(
            facts("farm", "Placement"),
            ["on flat Grassland or Plains, or on Floodplains or Volcanic Soil, or on a tile with one of its resources"]
        );
        assert_eq!(
            facts("outback_station", "Placement"),
            ["on Desert, flat Grassland or flat Plains"]
        );
        assert_eq!(
            facts("pasture", "Effect"),
            [
                "+1 Food once you have Stirrups, +1 more with Robotics",
                "+1 Production once you have Replaceable Parts",
                "Tourism equal to the Culture of its tile beyond what the bare land gives, once you have Flight",
            ]
        );
        assert_eq!(
            facts("open_air_museum", "Effect"),
            [
                "+2 Culture, and as much Tourism, for each kind of terrain that at least one of your cities stands on",
                "+2 Loyalty a turn for the city",
            ]
        );
        assert_eq!(
            facts("kurgan", "Effect")[0],
            "+1 Faith for each Pasture beside it (+2 once you have Stirrups)"
        );
        // Whatever a player can build has a place to stand.
        let rules = Rules::shipped();
        for (id, spec) in rules
            .improvements
            .iter()
            .filter(|(id, spec)| spec.is_in_play(id))
        {
            assert_eq!(facts(id, "Placement").is_empty(), spec.unbuildable, "{id}");
        }
    }
}
