//! What a Great Person does, in a player's words and with the amounts.
//!
//! `data/great_people.json` holds effects by key and gifts by field. The Great
//! People screen and the Civilopedia both print these lines, so a person says
//! the same thing in both.

use crate::pedia::{number, title};
use crate::rules::{
    CityKeepsakes, GreatPersonBoostTargets, GreatPersonErrand, GreatPersonGifts, GreatPersonSpec,
    GreatPersonUnitSite, ERA_NAMES,
};

mod places;

/// "1 Envoy", "3 Envoys".
fn count(amount: f64, one: &str) -> String {
    format!(
        "{} {one}{}",
        number(amount),
        if amount == 1.0 { "" } else { "s" }
    )
}

fn list(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [only] => only.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

fn eras([from, to]: [usize; 2]) -> String {
    let name = |era: usize| title(ERA_NAMES.get(era).copied().unwrap_or("future"));
    if from == to {
        format!("the {} era", name(from))
    } else if from + 1 == to {
        format!("the {} or {} era", name(from), name(to))
    } else {
        format!("the {} to {} eras", name(from), name(to))
    }
}

/// The Eurekas and Inspirations `amount` stands for.
fn boosts(amount: f64, targets: Option<&GreatPersonBoostTargets>) -> String {
    let random = |n: f64, what: &str, from: Option<[usize; 2]>| {
        let from = from.map_or_else(String::new, |span| format!(" from {}", eras(span)));
        let what = match (what, n == 1.0) {
            (one, true) => one.to_string(),
            ("technology", false) => "technologies".to_string(),
            (one, false) => format!("{one}s"),
        };
        format!("{} random {what}{from}", number(n))
    };
    let eureka = if amount == 1.0 {
        "The Eureka"
    } else {
        "The Eurekas"
    };
    let Some(targets) = targets else {
        return format!("{eureka} for {}", random(amount, "technology", None));
    };
    let mut parts: Vec<String> = targets
        .technologies
        .iter()
        .map(|tech| title(tech))
        .collect();
    let left = amount - parts.len() as f64;
    if left > 0.0 {
        parts.push(random(left, "technology", targets.eras));
    }
    let mut said = format!("{eureka} for {}", list(&parts));
    if targets.grant_if_boosted {
        said.push_str(". A technology whose Eureka you already have is completed instead");
    }
    if targets.inspirations > 0 {
        let civics = random(targets.inspirations as f64, "civic", targets.eras);
        said.push_str(&format!(", and the Inspiration for {civics}"));
    }
    said
}

/// One effect of `effects`, or nothing for a key that has no line here.
fn effect(key: &str, n: f64, spec: &GreatPersonSpec) -> Option<String> {
    let amount = number(n);
    let once = |what: &str| format!("{amount} {what} (at Standard speed)");
    Some(match key {
        "gold" => once("Gold"),
        "faith" => once("Faith"),
        "science" => once("Science"),
        "culture" => once("Culture"),
        "envoys" => count(n, "Envoy"),
        "governor_titles" => count(n, "Governor Title"),
        "relics" => count(n, "Relic"),
        "trade_capacity" => count(n, "more Trade Route"),
        "annex_tile" => "Claims 1 more tile for your largest city".into(),
        "plot_luxury" => "A copy of a Luxury resource from the map for your Capital".into(),
        "free_trader" => "A free Trader".into(),
        "free_quadrireme" => "A free Quadrireme".into(),
        "free_library" => "A free Library".into(),
        "free_university" => "A free University".into(),
        "free_lighthouse" => "A free Lighthouse".into(),
        "free_shipyard" => "A free Shipyard".into(),
        "found_religion" => "Founds a religion".into(),
        "great_work_writing" => format!("{} of Writing", count(n, "Great Work")),
        "great_work_art" => format!("{} of Art", count(n, "Great Work")),
        "great_work_music" => format!("{} of Music", count(n, "Great Work")),
        "tech_boosts" => boosts(n, spec.boost_targets.as_deref()),
        "modern_atomic_tech_boosts" | "modern_tech_boosts" => {
            let span = [5, if key == "modern_tech_boosts" { 5 } else { 6 }];
            let targets = GreatPersonBoostTargets {
                technologies: Vec::new(),
                grant_if_boosted: false,
                eras: Some(span),
                inspirations: 0,
            };
            boosts(n, Some(&targets))
        }
        "rocketry_boost" => "The Eureka for Rocketry".into(),
        "free_technologies" => {
            format!("Completes {amount} random technologies you could research now")
        }
        "great_person_points" => {
            format!("{amount} points toward every kind of Great Person (at Standard speed)")
        }
        "wonder_production" => {
            let old = spec.effects.get("ancient_classical_wonder_multiplier");
            let twice = old.map_or_else(String::new, |times| {
                let times = match *times {
                    2.0 => "twice".to_string(),
                    other => format!("{} times", number(other)),
                };
                format!(", {times} that for an Ancient or Classical one")
            });
            format!("{amount} Production toward a wonder{twice} (at Standard speed)")
        }
        "wonder_purchase" => {
            "Spends your Gold on the wonder you are building, 2 for each Production it still needs"
                .into()
        }
        "space_race_production" => {
            format!("{amount} Production toward a space race project (at Standard speed)")
        }
        "space_race_production_pct" => format!("+{amount}% Production toward space race projects"),
        "naval_ranged_production_pct" => format!("+{amount}% Production toward naval ranged units"),
        "naval_raider_production_pct" => format!("+{amount}% Production toward naval raiders"),
        "libraries_science" => format!("+{amount} Science from each Library"),
        "universities_science" => format!("+{amount} Science from each University"),
        "research_labs_science" => format!("+{amount} Science from each Research Lab"),
        "workshops_culture" => format!("+{amount} Culture from each Workshop"),
        "factories_production" => format!("+{amount} Production from each Factory"),
        "campus_tourism" => format!("+{amount} Tourism from each Campus"),
        "industrial_zone_tourism" => format!("+{amount} Tourism from each Industrial Zone"),
        "industrial_zone_culture_bomb" => {
            "Each new Industrial Zone claims the tiles around it".into()
        }
        "oil_per_turn" => format!("+{amount} Oil a turn"),
        "reveals_oil" => "Shows Oil on the map, whatever you have researched".into(),
        "city_state_route_faith" => {
            format!("+{amount} Faith from each of your Trade Routes to a city-state")
        }
        "promoted_unit_xp_pct" => {
            format!("That unit earns {amount}% more experience from then on")
        }
        "coal_per_turn" => format!("+{amount} Coal a turn"),
        "aluminum_per_turn" => format!("+{amount} Aluminum a turn"),
        "uranium_per_turn" => format!("+{amount} Uranium a turn"),
        "destination_foreign_trade_gold" => {
            format!(
                "One of your cities gets +{amount} Gold from each foreign Trade Route that comes to it, and the city that sent it gets +{amount} Gold too"
            )
        }
        "strategic_destination_trade_gold" => format!(
            "+{amount} Gold on your Trade Routes for each Strategic resource in the city they reach"
        ),
        // Hundredths of a Gold.
        "domestic_route_gold_per_specialty_pct" => format!(
            "+{} Gold on domestic Trade Routes for each specialty district in the city they reach",
            number(n / 100.0)
        ),
        "trade_partner_tourism_pct" => {
            format!("+{amount}% Tourism toward civilizations you have a Trade Route to")
        }
        "artifact_tourism_pct" => format!("+{amount}% Tourism from Artifacts"),
        "science_per_artifact" => once("Science for each Artifact in the city of yours that holds the most"),
        "science_per_natural_wonder" => {
            once("Science for each natural wonder tile on or beside one land tile, the best you have seen")
        }
        "science_per_rainforest" => {
            once("Science for each Rainforest tile on or beside one land tile, the best you have seen")
        }
        "science_per_adjacent_mountain" => {
            once("Science for each Mountain beside one land tile, the best you have seen")
        }
        "land_unit_promotion_level" => format!("{} for a land unit", count(n, "promotion")),
        "naval_unit_promotion_level" => format!("{} for a naval unit", count(n, "promotion")),
        "land_unit_formation" if n >= 2.0 => "Turns a land unit into an Army".into(),
        "land_unit_formation" => "Turns a land unit into a Corps".into(),
        "naval_unit_formation" if n >= 2.0 => "Turns a naval unit into an Armada".into(),
        "naval_unit_formation" => "Turns a naval unit into a Fleet".into(),
        "land_unit_heal" => format!("Your wounded land units heal {amount} more HP a turn"),
        "land_flanking_bonus_pct" => format!("+{amount}% flanking bonus for land units"),
        "naval_flanking_bonus_pct" => format!("+{amount}% flanking bonus for naval units"),
        "naval_combat_strength" => format!("+{amount} Combat Strength for naval units"),
        "naval_sight" => format!("Your naval units see {} farther", count(n, "tile")),
        "naval_ocean_access" => {
            "Naval units can cross Ocean before you have the technology for it".into()
        }
        "naval_trade_plunder_pct" => format!("+{amount}% Gold when a naval unit of yours plunders a Trade Route"),
        "war_weariness_reduction_pct" => format!("{amount}% less war weariness"),
        "diplomatic_victory_points" => format!("+{amount} Diplomatic Victory Point"),
        "research_lab_production_pct" => format!("+{amount}% Production toward Research Labs"),
        "diplomatic_visibility" => {
            format!(
                "+{} of Diplomatic Visibility with every other civilization",
                count(n, "level")
            )
        }
        // Said with the Production it multiplies.
        "ancient_classical_wonder_multiplier" => return None,
        _ => return None,
    })
}

/// What a city keeps, as "2 Housing and 1 Amenity".
fn keepsakes(kept: &CityKeepsakes) -> Vec<String> {
    let mut plain = Vec::new();
    for (amount, one, many) in [
        (kept.housing, "Housing", "Housing"),
        (kept.amenities, "Amenity", "Amenities"),
        (kept.loyalty, "Loyalty a turn", "Loyalty a turn"),
        (
            kept.appeal,
            "Appeal on every tile it owns",
            "Appeal on every tile it owns",
        ),
        (
            kept.breathtaking_gold,
            "Gold on each Breathtaking tile",
            "Gold on each Breathtaking tile",
        ),
        (
            kept.district_slots,
            "more district than its Population allows",
            "more districts than its Population allows",
        ),
        (
            kept.air_slots,
            "more aircraft slot in its Aerodrome",
            "more aircraft slots in its Aerodrome",
        ),
        (
            kept.bank_works,
            "Great Work slot in its Bank",
            "Great Work slots in its Bank",
        ),
    ] {
        if amount != 0 {
            plain.push(format!("{amount} {}", if amount == 1 { one } else { many }));
        }
    }
    for (amount, luxury) in [
        (kept.jeans, "Jeans"),
        (kept.perfume, "Perfume"),
        (kept.cosmetics, "Cosmetics"),
        (kept.toys, "Toys"),
    ] {
        if amount != 0 {
            let copies = if amount == 1 { "copy" } else { "copies" };
            plain.push(format!("{amount} {copies} of {luxury}, a Luxury resource"));
        }
    }
    let mut said = Vec::new();
    if !plain.is_empty() {
        said.push(format!("One of your cities gets {}", list(&plain)));
    }
    for (amount, reach, yields, of) in [
        (
            kept.industry_production,
            kept.industry_reach,
            "Production",
            "Industrial Zone",
        ),
        (
            kept.entertainment_amenities,
            kept.entertainment_reach,
            "Amenity",
            "Entertainment Complex",
        ),
    ] {
        if amount != 0 || reach != 0 {
            said.push(format!(
                "In one of your cities, the {of} buildings that serve other cities too give {amount} more {yields} and reach {reach} tiles farther"
            ));
        }
    }
    if kept.holy_site_science != 0 {
        said.push(
            "One of your Holy Sites pays its adjacency bonus in Science as well as Faith".into(),
        );
    }
    if kept.adjacency_tourism != 0 {
        said.push("In one of your cities, each district's adjacency bonus pays Tourism too (half as much for Gold and Faith)".into());
    }
    if kept.happiness_yield_pct != 0 {
        said.push(format!(
            "Your Happy cities make {}% more of every yield but Food, and your Ecstatic cities {}% more",
            kept.happiness_yield_pct,
            2 * kept.happiness_yield_pct
        ));
    }
    if kept.military_unit_production_pct != 0 {
        said.push(format!(
            "+{}% Production toward military units in the cities you have now",
            kept.military_unit_production_pct
        ));
    }
    said
}

fn gifts(gifts: &GreatPersonGifts) -> Vec<String> {
    let mut said = Vec::new();
    match gifts.errand {
        Some(GreatPersonErrand::AdjacentBarbarians) => {
            said.push("Every Barbarian unit next to this person joins you".into());
        }
        Some(GreatPersonErrand::BecomeSuzerain) => {
            said.push(
                "Makes you Suzerain of a city-state and removes everybody else's Envoys there"
                    .into(),
            );
        }
        Some(GreatPersonErrand::AbsorbCityState) => {
            said.push(format!(
                "A city-state you are Suzerain of joins your empire, and gets {} Loyalty a turn",
                gifts.keeps.loyalty
            ));
        }
        Some(GreatPersonErrand::EnemyDistricts) => {
            if let Some(unit) = &gifts.unit {
                let unit = title(unit);
                said.push(format!(
                    "A free {unit} on each empty, undefended district of an enemy city your troops have entered"
                ));
            }
        }
        Some(GreatPersonErrand::OwnDistrict) | None => {
            let trained = if gifts.unit_promoted {
                " with a promotion"
            } else {
                ""
            };
            let faster = match gifts.unit_movement {
                0.0 => String::new(),
                more => format!(" with {} more Movement", number(more)),
            };
            let site = match gifts.unit_site {
                Some(GreatPersonUnitSite::Capital) => " in your capital",
                Some(GreatPersonUnitSite::NearestCity) => " in your nearest city",
                None => "",
            };
            if let Some(unit) = &gifts.unit {
                said.push(format!("A free {}{trained}{faster}{site}", title(unit)));
            }
            if let Some(class) = &gifts.unit_class {
                let class = title(class).to_lowercase();
                said.push(format!(
                    "A free unit{trained}{faster}{site}, the newest {class} one you can train"
                ));
            }
        }
    }
    if !gifts.buildings.is_empty() {
        let names: Vec<String> = gifts.buildings.iter().map(|name| title(name)).collect();
        said.push(format!("Free buildings in a city: {}", list(&names)));
    }
    // Raffles's city was named with his errand.
    if !matches!(gifts.errand, Some(GreatPersonErrand::AbsorbCityState)) {
        said.extend(keepsakes(&gifts.keeps));
    }
    said.extend(keepsakes(&gifts.every_city));
    said
}

/// Every line a Great Person's card has, in a steady order.
pub fn great_person_words(spec: &GreatPersonSpec) -> Vec<String> {
    let mut said: Vec<String> = spec
        .effects
        .iter()
        .filter(|(_, amount)| **amount != 0.0)
        .filter_map(|(key, amount)| effect(key, *amount, spec))
        .collect();
    said.extend(spec.gifts.as_deref().map(gifts).unwrap_or_default());
    said.extend(places::place(spec));
    if spec.charges > 1 {
        said.push(format!(
            "{} charges: each one does all of this",
            spec.charges
        ));
    }
    said
}

/// What each of Bolívar's Comandante Generals does when he retires, and where
/// he can. The game deals them out by era, so they stand in no list of people
/// to recruit (`game/comandantes.rs`, whose `comandante_retires_at` is where).
pub const COMANDANTES: [(&str, [&str; 2]); 10] = [
    (
        "antonio_jose_de_sucre",
        [
            "Raises the strongest land unit you can train, with a promotion. It never costs a strategic resource to keep",
            "Retires on a tile with no military unit",
        ],
    ),
    (
        "antonio_narino",
        ["1 Trade Route, and a Trader for it", "Retires anywhere"],
    ),
    (
        "francisco_de_paula_santander",
        ["1 Governor Title", "Retires anywhere"],
    ),
    (
        "gregor_macgregor",
        [
            "A promotion for the unit on this tile, and half the Gold it costs to buy one",
            "Retires on a tile with one of your military land units that can still earn a promotion",
        ],
    ),
    (
        "jose_antonio_paez",
        [
            "+4 Combat Strength for your cavalry within 2 tiles, for good",
            "Retires within 2 tiles of one of your cavalry units",
        ],
    ),
    (
        "jose_felix_ribas",
        [
            "Enemy units within 2 tiles lose 30 health",
            "Retires within 2 tiles of an enemy's military unit",
        ],
    ),
    (
        "manuel_piar",
        [
            "+7 Combat Strength for the unit on this tile, for good",
            "Retires on a tile with one of your military land units",
        ],
    ),
    (
        "mariano_montilla",
        [
            "+4 Combat Strength against districts for your land units within 2 tiles, for good",
            "Retires within 2 tiles of one of your military land units",
        ],
    ),
    (
        "rafael_urdaneta",
        [
            "Your land units within 2 tiles can move and attack again this turn",
            "Retires within 2 tiles of one of your military land units",
        ],
    ),
    (
        "santiago_marino",
        [
            "+4 Combat Strength for your melee and anti-cavalry units within 2 tiles, for good",
            "Retires within 2 tiles of one of your melee or anti-cavalry units",
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::{effect, great_person_words};
    use crate::rules::Rules;

    #[test]
    fn everybody_says_everything_they_do() {
        let rules = Rules::shipped();
        for (id, spec) in &rules.great_people {
            assert!(!great_person_words(spec).is_empty(), "{id} says nothing");
            for (key, amount) in &spec.effects {
                assert!(
                    key == "ancient_classical_wonder_multiplier"
                        || effect(key, *amount, spec).is_some(),
                    "{id}: {key} has no words"
                );
            }
        }
        for (id, [_, place]) in super::COMANDANTES {
            assert!(place.starts_with("Retires "), "{id}");
        }
        let says = |id: &str| great_person_words(&rules.great_people[id]).join(" · ");
        assert_eq!(says("homer"), "2 Great Works of Writing");
        assert_eq!(
            says("euclid"),
            "The Eurekas for Mathematics and 1 random technology from the Medieval era"
        );
        assert_eq!(
            says("john_a_roebling"),
            "One of your cities gets 2 Housing and 1 Amenity · 2 charges: each one does all of this"
        );
        assert_eq!(
            says("gustavus_adolphus"),
            "A free Bombard with a promotion · Retires on a tile with no military unit"
        );
        assert_eq!(
            says("stamford_raffles"),
            "A city-state you are Suzerain of joins your empire, and gets 10 Loyalty a turn"
        );
        assert_eq!(
            says("zhang_heng"),
            "The Eurekas for Celestial Navigation, Engineering and Mathematics. \
             A technology whose Eureka you already have is completed instead"
        );
        assert_eq!(
            says("alvar_aalto"),
            "One of your cities gets 1 Appeal on every tile it owns"
        );
        assert_eq!(
            says("ibn_khaldun"),
            "One of your cities gets 2 Housing and 1 Amenity · Your Happy cities make 2% more of \
             every yield but Food, and your Ecstatic cities 4% more"
        );
    }
}
