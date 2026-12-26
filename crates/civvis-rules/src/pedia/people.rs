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
    ("city_state_envoys", "Counts as {} Envoy{s} in a city-state"),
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
        "district_attack_strength_nearby",
        "+{} Combat Strength against defended districts, for units within 10 tiles",
    ),
    (
        "district_production_pct",
        "+{}% Production toward districts",
    ),
    ("enemy_spy_level", "Enemy Spies here work {} level{s} lower"),
    (
        "faith_purchase_districts",
        "Districts can be bought with Faith",
    ),
    ("fishery", "The city can build Fisheries"),
    (
        "foreign_city_loyalty",
        "Cities within 9 tiles that are not yours lose {} Loyalty a turn",
    ),
    ("garrison_strength", "+{} Combat Strength for the garrison"),
    ("gold_per_pop", "+{} Gold for each Citizen"),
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
        "incoming_foreign_trade_gold",
        "+{} Gold from each foreign Trade Route that passes through the city or ends there",
    ),
    (
        "incoming_trade_food",
        "Your Trade Routes ending here give their starting city +{} Food",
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

/// The Suzerain bonuses whose own row leaves a reader guessing.
const SUZERAIN_WORDS: &[(&str, &str)] = &[
    (
        "Bologna",
        "Each district with a building earns +1 Great Person point of its type. A Theater Square earns one for each of Great Writer, Great Artist and Great Musician.",
    ),
    (
        "Chinguetti",
        "Your Trade Routes earn +1 Faith for each follower of your religion in the city they start from. If you have founded none, the city's main religion counts.",
    ),
    (
        "Lahore",
        "Your cities can buy the Nihang with Faith: a unit with promotions of its own, and stronger once you have a Barracks, an Armory and a Military Academy.",
    ),
    (
        "Vilnius",
        "Your Theater Squares earn 50% more from adjacency for each level of your highest Alliance.",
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
        let mut used = std::collections::BTreeSet::new();
        for spec in rules.governors.values() {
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
        for line in words.values().flatten() {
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
