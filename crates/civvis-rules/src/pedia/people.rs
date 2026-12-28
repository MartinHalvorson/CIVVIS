//! Beliefs, city-states and Governors.
//!
//! The figures come from the rules in play. Those of the Envoys, of a pantheon
//! and of a Suzerain are the engine's own, and a test beside the engine holds
//! these pages to them.

use super::{any_of, number, title, Builder};
use crate::name::Name;
use crate::rules::{CityStateSpec, GovernorSpec, Rules};
use crate::shared_sort::SharedSort;
use std::collections::BTreeMap;

use super::effects::fill;

type Facts = Vec<(String, String)>;

/// What a Governor or a promotion does. `{}` is the effect's figure without its
/// sign, `{s}` the plural of it.
const GOVERNOR_WORDS: &[(&str, &str)] = &[
    (
        "air_defense",
        "+{} Combat Strength for anti-air units defending here",
    ),
    (
        "apostle_extra_promotion",
        "Apostles and Warrior Monks trained here get {} extra promotion{s}",
    ),
    ("appeal", "+{} Appeal on tiles beside unimproved features"),
    ("border_growth_pct", "Borders grow {}% faster"),
    (
        "all_district_production_pct",
        "+{}% Production toward districts",
    ),
    (
        "building_production_pct",
        "+{}% Production toward buildings",
    ),
    ("factory_production", "+{} Production from a Factory"),
    (
        "incoming_trade_production",
        "Your domestic Trade Routes ending here give their starting city +{} Production",
    ),
    (
        "incoming_trade_science",
        "Your domestic Trade Routes ending here give their starting city +{} Science",
    ),
    ("library_science", "+{} Science from a Library"),
    ("research_lab_science", "+{} Science from a Research Lab"),
    ("unit_production_pct", "+{}% Production toward units"),
    ("university_science", "+{} Science from a University"),
    ("workshop_production", "+{} Production from a Workshop"),
    (
        "builder_charges",
        "Builders trained here get {} extra charge{s}",
    ),
    (
        "building_completion_faith_pct",
        "Finishing a building pays {}% of its cost in Faith",
    ),
    (
        "canal_dam_amenity",
        "+{} Amenit{ies} from each Canal and Dam",
    ),
    ("city_extra_strike", "{} extra Ranged Strike{s} a turn"),
    ("city_park", "The city can build City Parks"),
    ("city_siege_immunity", "The city cannot be put under siege"),
    (
        "city_state_route_food",
        "+{} Food in your cities with a Trade Route to this city-state",
    ),
    (
        "city_state_route_production",
        "+{} Production in your cities with a Trade Route to this city-state",
    ),
    (
        "revealed_strategic_per_turn",
        "+{} of each revealed strategic resource per turn",
    ),
    (
        "favor_per_plaza_tier",
        "+{} Diplomatic Favor per turn for each tier of Government Plaza buildings",
    ),
    (
        "influence_per_plaza_tier",
        "+{} Influence per turn for each tier of Government Plaza buildings",
    ),
    ("city_state_envoys", "Counts as {} Envoy{s} in a city-state"),
    (
        "trade_route_envoys",
        "Each Envoy sent to a city-state connected by a trade route adds {} more",
    ),
    (
        "nearby_commercial_district_production_pct",
        "+{}% Production toward Commercial Hubs and Harbors in your cities within 15 tiles",
    ),
    (
        "nearby_commercial_building_production_pct",
        "+{}% Production toward City Center, Commercial Hub and Harbor buildings in your cities within 15 tiles",
    ),
    (
        "nearby_levied_unit_strength",
        "+{} Combat Strength for your levied units within 10 tiles",
    ),
    (
        "suzerain_favor_per_city_state",
        "Each eligible city-state pays its Suzerain +{} Diplomatic Favor per turn",
    ),
    (
        "city_state_envoys_multiplier",
        "Your Envoys in the city-state count double",
    ),
    (
        "city_state_resource_access",
        "You collect the city-state's Strategic resources",
    ),
    (
        "city_unit_defense",
        "+{} Combat Strength for your units fighting in the city's territory",
    ),
    (
        "campus_building_production_pct",
        "+{}% Production toward Campus buildings",
    ),
    ("city_amenities", "+{} Amenities"),
    ("city_center_housing", "+{} Housing from the City Center"),
    ("nearby_unit_movement", "+{} Movement for your units within 10 tiles"),
    (
        "commercial_harbor_adjacency_pct",
        "+{}% adjacency bonuses of Commercial Hubs and Harbors",
    ),
    ("culture_pct", "+{}% Culture"),
    ("culture_per_pop", "+{} Culture for each Citizen"),
    (
        "disaster_immunity",
        "Disasters cannot damage its improvements, buildings and districts",
    ),
    (
        "district_amenity",
        "+{} Amenity for each district and Wonder",
    ),
    (
        "district_attack_strength_nearby",
        "+{} Combat Strength against defended districts, for units within 10 tiles",
    ),
    (
        "district_housing",
        "+{} Housing for each district and Wonder",
    ),
    (
        "district_production_pct",
        "+{}% Production toward districts",
    ),
    ("enemy_spy_level", "Enemy Spies here work {} level{s} lower"),
    (
        "entertainment_building_production_pct",
        "+{}% Production toward Entertainment Complex and Water Park buildings",
    ),
    (
        "faith_purchase_districts",
        "Districts can be bought with Faith",
    ),
    ("fishery", "The city can build Fisheries"),
    (
        "floodplain_volcanic_production",
        "+{} Production on Floodplains and Volcanic Soil",
    ),
    (
        "foreign_city_loyalty",
        "Cities within 9 tiles that are not yours lose {} Loyalty a turn",
    ),
    ("garrison_strength", "+{} Combat Strength for the garrison"),
    ("gold_per_pop", "+{} Gold for each Citizen"),
    ("building_purchase_discount_pct", "Purchasing a building costs {}% less"),
    ("support_purchase_discount_pct", "Purchasing a support unit costs {}% less"),
    ("forestry_gold", "+{} Gold on tiles with an unimproved feature or Breathtaking Appeal"),
    ("trade_route_capacity", "+{} Trade Route capacity"),
    ("market_lighthouse_capacity", "+{} Trade Route capacity if the city has both a Market and a Lighthouse"),
    ("foreign_exchange", "+{} Science and Culture for each foreign Trade Route entering or crossing this city"),
    ("economics_foreign_exchange", "With Economics, +{} more Science and Culture from each such route"),
    (
        "gold_purchase_districts",
        "Districts can be bought with Gold",
    ),
    ("great_people_pct", "+{}% Great People points"),
    ("great_work_tourism_pct", "+{}% Tourism from Great Works"),
    ("growth_pct", "+{}% growth"),
    (
        "harvest_pct",
        "+{}% yields from harvests and removed features",
    ),
    (
        "holy_site_building_production_pct",
        "+{}% Production toward Holy Site buildings",
    ),
    (
        "host_alliance_points",
        "+{} Alliance Points a turn with the ally whose Capital this is",
    ),
    (
        "host_grievance_fade",
        "The city's owner's Grievances against you fade {} faster a turn",
    ),
    (
        "host_loyalty_pressure_ignored",
        "The city's owner puts no Loyalty pressure on your cities",
    ),
    (
        "ignore_foreign_religious_pressure",
        "Religions you did not found put no pressure on the city",
    ),
    (
        "improved_resource_food",
        "+{} Food on resources with an improvement or a City Center",
    ),
    (
        "improved_resource_production",
        "+{} Production on resources with an improvement or a City Center",
    ),
    (
        "incoming_foreign_trade_gold",
        "+{} Gold from each foreign Trade Route that passes through the city or ends there",
    ),
    (
        "incoming_trade_food",
        "Your Trade Routes ending here give their starting city +{} Food",
    ),
    (
        "industrial_zone_building_production_pct",
        "+{}% Production toward Industrial Zone buildings",
    ),
    (
        "infrastructure_production_pct",
        "+{}% Production toward Government Plaza buildings, the Granary, the Monument, \
         the Sewer and the Water Mill",
    ),
    ("loyalty", "+{} Loyalty a turn"),
    (
        "luxury_resources",
        "You get a copy of the city-state's Luxury resources",
    ),
    (
        "military_free_promotion",
        "Military units trained here start with a promotion",
    ),
    (
        "military_unit_production_pct",
        "+{}% Production toward military units",
    ),
    (
        "nearby_city_loyalty",
        "+{} Loyalty a turn in your other cities within 9 tiles",
    ),
    (
        "neighborhood_aqueduct_housing",
        "+{} Housing from each Neighborhood and Aqueduct",
    ),
    (
        "nuclear_armament_production_pct",
        "+{}% Production toward nuclear projects",
    ),
    (
        "power_per_resource_bonus",
        "Power Plants make {} more Power from each resource",
    ),
    ("power_plant_production", "+{} Production from Power Plants"),
    (
        "regional_industry_all",
        "The city gains from every Industrial Zone in range, not only the best",
    ),
    (
        "religious_pressure_pct",
        "+{}% religious pressure from the city",
    ),
    (
        "religious_unit_heal_full",
        "Your religious units here heal fully in one turn",
    ),
    (
        "renewable_gold",
        "+{} Gold from each renewable power source",
    ),
    (
        "renewable_power_bonus",
        "+{} Power from each renewable power source",
    ),
    ("science_pct", "+{}% Science"),
    ("science_per_pop", "+{} Science for each Citizen"),
    (
        "science_from_faith_pct",
        "Science equal to {}% of the city's Faith",
    ),
    (
        "culture_from_faith_pct",
        "Culture equal to {}% of the city's Faith",
    ),
    (
        "nearby_holy_site_faith",
        "+{} Faith in your cities with a Holy Site within six tiles of this post",
    ),
    (
        "holy_site_prophet_points",
        "+{} Great Prophet points from this city's Holy Site",
    ),
    (
        "incoming_trade_culture",
        "Domestic routes to this city give their origin +{} Culture",
    ),
    (
        "district_purchase_discount_pct",
        "Purchasing a district costs {}% less",
    ),
    (
        "settler_no_population",
        "Settlers trained here cost no Population",
    ),
    (
        "space_project_production_pct",
        "+{}% Production toward space race projects",
    ),
    (
        "specialty_district_faith",
        "+{} Faith from each specialty district",
    ),
    (
        "strategic_resource_accumulation",
        "+{} a turn of each Strategic resource the city collects",
    ),
    (
        "strategic_resource_discount_pct",
        "Units need {}% less of their Strategic resource",
    ),
    (
        "strategic_resource_production",
        "+{} Production from each Strategic resource of the city",
    ),
    (
        "theater_square_building_production_pct",
        "+{}% Production toward Theater Square buildings",
    ),
    (
        "theological_strength",
        "+{} Religious Strength in theological combat here",
    ),
    (
        "unimproved_feature_gold",
        "+{} Gold from each unimproved feature",
    ),
    ("unit_heal_full", "Your units here heal fully in one turn"),
];

/// A sentence for each effect. One that has no words yet reads as its name.
fn effect_lines(effects: &crate::effect_map::EffectMap) -> Vec<String> {
    let line = |(key, figure): (&String, &f64)| {
        let words = GOVERNOR_WORDS.iter().find(|(known, _)| known == key);
        words.map_or_else(
            || title(key),
            |(_, words)| fill(words, figure.abs(), &|_| None),
        )
    };
    effects.iter().map(line).collect()
}

/// What every Governor does (`amani`) and every promotion (`amani/emissary`),
/// a line for each thing. The Governors screen prints these too.
pub fn governor_words(rules: &Rules) -> BTreeMap<String, Vec<String>> {
    let mut words = BTreeMap::new();
    for (id, spec) in &rules.governors {
        words.insert(id.to_string(), effect_lines(&spec.effects));
        for (promotion, row) in &spec.promotions {
            words.insert(format!("{id}/{promotion}"), effect_lines(&row.effects));
        }
    }
    words
}

fn governor_facts(rules: &Rules, spec: &GovernorSpec) -> (Facts, Vec<String>) {
    let mut facts: Facts = Vec::new();
    let mut links = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    if let Some(civ) = &spec.unique_to {
        say("Only for", title(civ));
        links.push(format!("civs/{civ}"));
    }
    say(
        "Settling in",
        format!(
            "{} turns in a city before the effects below begin",
            spec.establish_turns
        ),
    );
    for line in effect_lines(&spec.effects) {
        say("Effect", line);
    }
    let mut promotions: Vec<_> = spec.promotions.iter().collect();
    promotions.sort_by_shared(|(left, a), (right, b)| (a.tier, left).cmp(&(b.tier, right)));
    for (id, row) in promotions {
        let mut line = effect_lines(&row.effects).join(". ");
        if !row.requires.is_empty() {
            line += &format!(". Needs {}", any_of(&row.requires));
        }
        say(&title(id), line);
        for made in ["fishery", "city_park"] {
            if row.effects.contains_key(made) && rules.improvements.contains_key(made) {
                links.push(format!("improvements/{made}"));
            }
        }
    }
    (facts, links)
}

/// A city-state's type: the yield its Envoys pay, what the Production goes to,
/// and the buildings of the second and third steps after those of the first.
struct EnvoyKind {
    kind: &'static str,
    gain: &'static str,
    each: f64,
    from: [&'static str; 3],
    buildings: &'static [&'static str],
}

const ENVOY_KINDS: &[EnvoyKind] = &[
    EnvoyKind {
        kind: "scientific",
        gain: "Science",
        each: 1.0,
        from: ["Library", "University", "Research Lab"],
        buildings: &["library", "university", "research_lab"],
    },
    EnvoyKind {
        kind: "cultural",
        gain: "Culture",
        each: 1.0,
        from: [
            "Amphitheater",
            "Art Museum or Archaeological Museum",
            "Broadcast Center",
        ],
        buildings: &[
            "amphitheater",
            "art_museum",
            "archaeological_museum",
            "broadcast_center",
        ],
    },
    EnvoyKind {
        kind: "religious",
        gain: "Faith",
        each: 1.0,
        from: ["Shrine", "Temple", "worship building, such as a Cathedral"],
        buildings: &["shrine", "temple"],
    },
    EnvoyKind {
        kind: "militaristic",
        gain: "Production toward units",
        each: 1.0,
        from: ["Barracks or Stable", "Armory", "Military Academy"],
        buildings: &["barracks", "stable", "armory", "military_academy"],
    },
    EnvoyKind {
        kind: "industrial",
        gain: "Production toward buildings, districts and wonders",
        each: 1.0,
        from: ["Workshop", "Factory", "Power Plant"],
        buildings: &["workshop", "factory"],
    },
    EnvoyKind {
        kind: "trade",
        gain: "Gold",
        each: 2.0,
        from: [
            "Market or Lighthouse",
            "Bank or Shipyard",
            "Stock Exchange or Seaport",
        ],
        buildings: &[
            "market",
            "lighthouse",
            "bank",
            "shipyard",
            "stock_exchange",
            "seaport",
        ],
    },
];

/// Every Suzerain bonus in a sentence that says whose cities and units it is for.
/// The row's own `effect` is the game's shorter text.
const SUZERAIN_WORDS: &[(&str, &str)] = &[
    (
        "Akkad",
        "Your melee and anti-cavalry units do full damage to city walls.",
    ),
    (
        "Anshan",
        "+2 Science from each of your Great Works of Writing, and +1 Science from each of your Relics and Artifacts.",
    ),
    (
        "Antananarivo",
        "+2% Culture in all your cities for each Great Person you have ever earned, up to +30%.",
    ),
    (
        "Armagh",
        "Your Builders can build Monasteries: +2 Faith, +1 Faith for every 2 districts beside it, and +1 Housing (1 more with Colonialism). A religious unit of yours that rests on one heals 15 HP more. No two can be side by side.",
    ),
    (
        "Auckland",
        "+1 Production on each of your Coast and Lake tiles, and 1 more from the Industrial era on.",
    ),
    (
        "Ayutthaya",
        "Each building you finish pays Culture equal to 10% of its cost.",
    ),
    (
        "Bandar Brunei",
        "+1 Gold on your Trade Routes for each foreign city with a Trading Post of yours that they pass through or end in.",
    ),
    (
        "Bologna",
        "Each of your districts with a building earns +1 Great Person point of its type. A Theater Square earns one for each of Great Writer, Great Artist and Great Musician.",
    ),
    (
        "Brussels",
        "+15% Production toward wonders in your cities.",
    ),
    (
        "Buenos Aires",
        "Your Bonus resources count as Luxuries: each kind gives +1 Amenity.",
    ),
    (
        "Caguana",
        "Your Builders can build Bateys: +1 Culture, and +1 more for each Bonus resource and Entertainment Complex beside it (+2 with Exploration). Tourism from its Culture once you have Flight. No two can be side by side.",
    ),
    (
        "Cahokia",
        "Your Builders can build Cahokia Mounds: +3 Gold and +1 Housing (1 more with Cultural Heritage). The first in a city gives +1 Amenity, and so does the second with Natural History. With Feudalism, +1 Food for every 2 districts beside it, and with Replaceable Parts for each. No two can be side by side.",
    ),
    (
        "Cardiff",
        "Your cities get +2 Power for each building in their Harbor.",
    ),
    (
        "Chinguetti",
        "Your Trade Routes earn +1 Faith for each follower of your religion in the city they start from. If you have founded none, the city's main religion counts.",
    ),
    (
        "Fez",
        "The first time a religious unit of yours converts a city to the religion you founded, you earn 20 Science for each Citizen in it (at Standard speed).",
    ),
    (
        "Geneva",
        "+15% Science in your cities while you are not at war with any civilization.",
    ),
    (
        "Granada",
        "Your Builders can build Alcázares: +2 Culture, and Science equal to half the tile's Appeal. A unit on it gets +4 Combat Strength when attacked, and is fortified at once. Tourism from its Culture once you have Flight. No two can be side by side.",
    ),
    (
        "Hattusa",
        "You get 2 a turn of each Strategic resource that you can see on the map and have not improved.",
    ),
    (
        "Hong Kong",
        "+20% Production toward projects in your cities.",
    ),
    (
        "Hunza",
        "+1 Gold on each of your Trade Routes for every 5 tiles it travels.",
    ),
    (
        "Jerusalem",
        "Your cities with a Holy Site spread their religion as a Holy City does: with 4 times the pressure on cities within 10 tiles.",
    ),
    (
        "Johannesburg",
        "Your cities get +1 Production for each kind of resource they have improved, or +2 once you have Industrialization.",
    ),
    (
        "Kabul",
        "Your units earn +100% experience in battles they start.",
    ),
    (
        "Kandy",
        "You get a Relic for each natural wonder you discover, and your Relics give 50% more Faith.",
    ),
    (
        "Kumasi",
        "Your Trade Routes to any city-state earn +2 Culture and +1 Gold for each specialty district in the city they start from.",
    ),
    (
        "La Venta",
        "Your Builders can build Colossal Heads: +2 Faith, and +1 more for every 2 Rainforest and every 2 Woods tiles beside it (for each one with Humanism). Tourism from its Faith once you have Flight. Never on Snow.",
    ),
    (
        "Lahore",
        "Your cities can buy the Nihang with Faith: a unit with promotions of its own, and stronger once you have a Barracks, an Armory and a Military Academy.",
    ),
    (
        "Mexico City",
        "What your Industrial Zones, Entertainment Complexes and Water Parks give to cities around them reaches 3 tiles farther.",
    ),
    (
        "Mitla",
        "Your cities with a Campus grow 15% faster.",
    ),
    (
        "Mogadishu",
        "Your Traders cannot be plundered on water.",
    ),
    (
        "Mohenjo-Daro",
        "Your cities have the Housing of a city beside a river, wherever they stand.",
    ),
    (
        "Muscat",
        "+1 Amenity in your cities with a Commercial Hub.",
    ),
    (
        "Nalanda",
        "Your Builders can build Mahaviharas: +2 Science, +1 Housing, +1 Faith for each Holy Site and +1 Science for each Campus beside it (+2 with Scientific Theory). Your first one teaches you a random technology. Only on flat land, and no two side by side.",
    ),
    (
        "Nan Madol",
        "+2 Culture from each of your districts on or beside a Coast or Lake tile.",
    ),
    (
        "Nazca",
        "Your Builders can build Nazca Lines on flat Desert. They help the tiles beside them: +1 Faith (2 with a resource) and +1 Appeal. With Civil Service, Desert there also gets +1 Food, and with Mass Production flat tiles get +1 Production. Nobody can work the Lines themselves.",
    ),
    (
        "Ngazargamu",
        "In each of your cities, land combat and support units cost 20% less Gold to buy for each building in its Encampment.",
    ),
    (
        "Preslav",
        "+2 Loyalty a turn in each of your cities for each building in its Encampment.",
    ),
    (
        "Rapa Nui",
        "Your Builders can build Moai on flat or hilly Plains and Grassland, and on Volcanic Soil, never beside Woods or Rainforest: +1 Culture, +1 for every 2 Moai beside it, +2 on or beside Volcanic Soil, and +1 beside the Coast or a Lake. Later they bring more Culture, and Tourism.",
    ),
    (
        "Samarkand",
        "Your Builders can build Trading Domes: +2 Gold, and +1 for each Luxury resource beside it. Each one adds +1 Gold to the Trade Routes from its city to other civilizations and city-states. No two can be side by side.",
    ),
    (
        "Singapore",
        "Your cities get +2 Production for each foreign civilization they have a Trade Route to.",
    ),
    (
        "Taruga",
        "+5% Science in each of your cities for each kind of Strategic resource it has improved.",
    ),
    (
        "Valletta",
        "You can buy City Center and Encampment buildings with Faith. Ancient, Medieval and Renaissance Walls then cost less, but only Faith can buy them.",
    ),
    (
        "Vatican City",
        "When a Great Person of yours is used, every city within 10 tiles of your largest city gets 400 pressure for the religion you founded. If you founded none, that city's main religion counts.",
    ),
    (
        "Venice",
        "Your Trade Routes to other civilizations' cities earn +1 Gold for each Luxury resource there.",
    ),
    (
        "Vilnius",
        "Your Theater Squares earn 50% more from adjacency for each level of your highest Alliance.",
    ),
    (
        "Wolin",
        "Each unit your land units kill earns Great General points, and each one your ships kill Great Admiral points: 25% of its Combat Strength (at Standard speed).",
    ),
    (
        "Yerevan",
        "Your Apostles can take any of their promotions, not just one of a few dealt at random.",
    ),
    (
        "Zanzibar",
        "You have Cinnamon and Cloves, Luxury resources found nowhere else. Each gives +1 Amenity in 6 of your cities.",
    ),
];

/// What Envoys and being Suzerain bring, by label.
fn city_state_facts(seat: &CityStateSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    if let Some(row) = ENVOY_KINDS.iter().find(|row| row.kind == seat.kind) {
        let gain = |step: f64| format!("+{} {}", number(step * row.each), row.gain);
        let [first, second, third] = row.from;
        facts.push((
            "1 Envoy".to_string(),
            format!("{} in your Capital, and from each {first}", gain(1.0)),
        ));
        facts.push((
            "3 Envoys".to_string(),
            format!(
                "{} from each {second}, and in the city with a Consulate",
                gain(2.0)
            ),
        ));
        facts.push((
            "6 Envoys".to_string(),
            format!(
                "{} from each {third}, and in the city with a Chancery",
                gain(3.0)
            ),
        ));
    }
    let own = SUZERAIN_WORDS.iter().find(|(name, _)| *name == seat.name);
    let suzerain = own.map_or(seat.effect.as_str(), |(_, words)| words);
    facts.push(("As Suzerain".to_string(), suzerain.to_string()));
    facts.push((
        "How to be Suzerain".to_string(),
        "Have 3 Envoys or more here, and more than any other player".to_string(),
    ));
    facts
}

/// The city-states that have a page: those with a Suzerain bonus. The others
/// are seated only by a game that asks for more than those.
fn documented(rules: &Rules) -> impl Iterator<Item = &CityStateSpec> {
    let roster = rules.city_states.roster.iter();
    roster.filter(|seat| seat.implemented && !seat.effect.is_empty())
}

/// What every city-state brings, for its card on the City-States screen.
pub fn city_state_words(rules: &Rules) -> BTreeMap<String, Facts> {
    documented(rules)
        .map(|seat| (seat.name.clone(), city_state_facts(seat)))
        .collect()
}

/// The page of the city-state `name`, if it has one.
pub(super) fn city_state_link(rules: &Rules, name: &str) -> Option<String> {
    documented(rules)
        .any(|seat| seat.name == name)
        .then(|| format!("city_states/{name}"))
}

/// The kinds of belief: what one is called, whom it helps and how it is chosen.
fn belief_kind(group: &str) -> [&'static str; 3] {
    match group {
        "pantheon" => [
            "Pantheon belief",
            "You alone, from the turn you choose it. You need no religion for it",
            "One for each player, for good, and no two players have the same",
        ],
        "follower" => [
            "Follower belief",
            "Every city where the religion is the main one, whoever owns the city",
            "When you found a religion with a Great Prophet",
        ],
        "founder" => [
            "Founder belief",
            "Only the player who founded the religion",
            "When you found a religion, or later with an Apostle",
        ],
        "enhancer" => [
            "Enhancer belief",
            "The religion itself and the player who founded it",
            "When you found a religion, or later with an Apostle",
        ],
        _ => [
            "Worship belief",
            "Cities where the religion is the main one can buy the building with Faith",
            "When you found a religion, or later with an Apostle",
        ],
    }
}

pub(super) fn beliefs(rules: &Rules, b: &mut Builder) {
    let groups = [
        ("pantheon", &rules.beliefs.pantheon),
        ("follower", &rules.beliefs.follower),
        ("founder", &rules.beliefs.founder),
        ("enhancer", &rules.beliefs.enhancer),
        ("worship", &rules.beliefs.worship),
    ];
    for (group, beliefs) in groups {
        let [kind, helps, chosen] = belief_kind(group);
        for (id, spec) in beliefs {
            let mut facts = vec![("Kind".to_string(), kind.to_string())];
            if group == "pantheon" {
                facts.push(("Cost".to_string(), format!("{PANTHEON_FAITH} Faith")));
            }
            facts.push(("Helps".to_string(), helps.to_string()));
            facts.push(("Chosen".to_string(), chosen.to_string()));
            let house = |belief: &Option<Name>| belief.as_ref() == Some(id);
            let links = rules
                .buildings
                .iter()
                .filter(|(_, building)| house(&building.worship_belief))
                .map(|(building, _)| format!("buildings/{building}"))
                .collect();
            b.push("beliefs", id, spec.note.clone(), facts, links);
        }
    }
}

/// What a pantheon costs at Standard speed: the engine's
/// `PANTHEON_FAITH_STANDARD`.
const PANTHEON_FAITH: u32 = 25;

pub(super) fn city_states(rules: &Rules, b: &mut Builder) {
    for seat in documented(rules) {
        let mut links: Vec<String> = ENVOY_KINDS
            .iter()
            .filter(|row| row.kind == seat.kind)
            .flat_map(|row| row.buildings)
            .filter(|id| rules.buildings.contains_key(**id))
            .map(|id| format!("buildings/{id}"))
            .collect();
        let owned = |owner: &Option<String>| owner.as_deref() == Some(seat.name.as_str());
        for (id, spec) in &rules.improvements {
            if owned(&spec.unique_to) && spec.is_in_play(id) {
                links.insert(0, format!("improvements/{id}"));
            }
        }
        if seat.name == "Lahore" && rules.units.contains_key("nihang") {
            links.insert(0, "units/nihang".to_string());
        }
        let summary = format!("{} city-state", title(&seat.kind));
        b.push(
            "city_states",
            &seat.name,
            summary,
            city_state_facts(seat),
            links,
        );
        b.named(&seat.name);
    }
}

pub(super) fn governors(rules: &Rules, b: &mut Builder) {
    for (id, spec) in &rules.governors {
        let (facts, links) = governor_facts(rules, spec);
        let summary = format!(
            "{}. A Governor Title appoints a Governor, or promotes one you have",
            spec.title
        );
        b.push("governors", id, summary, facts, links);
        b.named(&spec.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every effect of a Governor has its words, and the table has no others.
    #[test]
    fn every_governor_effect_has_words() {
        let rules = Rules::shipped();
        let older = Rules::base(crate::setup::BaseRuleset::RiseAndFall);
        let mut used = std::collections::BTreeSet::new();
        let league = Rules::base(crate::setup::BaseRuleset::CplPractice);
        for spec in rules
            .governors
            .values()
            .chain(older.governors.values())
            .chain(league.governors.values())
        {
            let own = spec.effects.iter();
            let earned = spec.promotions.values().flat_map(|row| row.effects.iter());
            used.extend(own.chain(earned).map(|(key, _)| key.to_string()));
        }
        let known = GOVERNOR_WORDS.iter().map(|(key, _)| key.to_string());
        assert_eq!(used, known.collect());
        let words = governor_words(&rules);
        assert_eq!(
            words["amani/local_informants"],
            ["Enemy Spies here work 3 levels lower"]
        );
        assert_eq!(
            words["magnus"],
            [
                "+50% yields from harvests and removed features",
                "+8 Loyalty a turn"
            ]
        );
        let then = governor_words(&older);
        assert_eq!(
            then["liang/infrastructure"],
            [
                "+30% Production toward Government Plaza buildings, the Granary, the Monument, \
              the Sewer and the Water Mill"
            ]
        );
        for line in words.values().chain(then.values()).flatten() {
            assert!(!line.contains(['{', '}']), "{line}");
        }
    }

    #[test]
    fn a_page_says_what_a_belief_a_city_state_and_a_governor_bring() {
        let rules = Rules::shipped();
        let pages = super::super::entries(&rules);
        let page = |key: &str| {
            let mut found = pages.iter().filter(|page| page.key == key);
            found.next().unwrap_or_else(|| panic!("no page {key}"))
        };
        let fact = |key: &str, label: &str| {
            let mut facts = page(key).facts.iter().filter(|(known, _)| known == label);
            facts
                .next()
                .unwrap_or_else(|| panic!("{key}: no {label}"))
                .1
                .clone()
        };
        let count = |category: &str| {
            let pages = pages.iter().filter(|page| page.category == category);
            pages.count()
        };
        assert_eq!(count("governors"), rules.governors.len());
        assert_eq!(count("city_states"), 48);
        let beliefs = &rules.beliefs;
        assert_eq!(
            count("beliefs"),
            [
                &beliefs.pantheon,
                &beliefs.follower,
                &beliefs.founder,
                &beliefs.enhancer,
                &beliefs.worship
            ]
            .iter()
            .map(|group| group.len())
            .sum::<usize>()
        );
        for page in &pages {
            let subject = matches!(
                page.category.as_str(),
                "beliefs" | "city_states" | "governors"
            );
            assert!(!subject || !page.summary.is_empty(), "{}", page.key);
        }
        // Each worship belief leads to its building.
        for id in rules.beliefs.worship.keys() {
            assert_eq!(page(&format!("beliefs/{id}")).links.len(), 1, "{id}");
        }
        assert_eq!(
            fact("city_states/Geneva", "3 Envoys"),
            "+2 Science from each University, and in the city with a Consulate"
        );
        assert_eq!(
            fact("city_states/Venice", "1 Envoy"),
            "+2 Gold in your Capital, and from each Market or Lighthouse"
        );
        assert!(page("city_states/Armagh")
            .links
            .contains(&"improvements/monastery".to_string()));
        assert_eq!(fact("governors/ibrahim", "Only for"), "Ottomans");
        assert_eq!(
            fact("governors/amani", "Puppeteer"),
            "Your Envoys in the city-state count double. Needs Local Informants or Foreign Investor"
        );
    }

    /// The bonuses reworded here belong to city-states that exist.
    #[test]
    fn every_reworded_bonus_is_somebodys() {
        let rules = Rules::shipped();
        for (name, _) in SUZERAIN_WORDS {
            assert!(documented(&rules).any(|seat| seat.name == *name), "{name}");
        }
    }
}
