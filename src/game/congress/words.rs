//! What each side of a World Congress resolution does, in a player's words.
//!
//! The page prints these on the ballot and beside the resolutions in force
//! (`congress_words` of `/rules`). They say what this engine does: Trade
//! Policy pays the city a route arrives at (docs/FIDELITY.md), and the A side
//! of Sovereignty pays nothing yet.

use crate::rules::{Parameters, ResolutionSide, Rules};
use std::collections::BTreeMap;

/// The words for the resolutions these rules have. A side that does something else
/// than in the stock game says so in its own numbers.
pub fn congress_words(rules: &Rules) -> BTreeMap<&'static str, [String; 2]> {
    let stock = &Parameters::shipped().world_congress;
    let said = |now: &ResolutionSide, was: &ResolutionSide, words: &str| {
        if now == was {
            words.to_string()
        } else {
            side_words(now)
        }
    };
    CONGRESS_WORDS
        .iter()
        .filter_map(|&(id, a, b)| {
            let (now, was) = (rules.parameters.world_congress.get(id)?, &stock[id]);
            Some((id, [said(&now.a, &was.a, a), said(&now.b, &was.b, b)]))
        })
        .collect()
}

/// A side by its amounts.
fn side_words(side: &ResolutionSide) -> String {
    let more_or_less = |pct: f64| {
        let word = if pct > 0.0 { "more" } else { "less" };
        format!("{}% {word}", pct.abs())
    };
    let mut words = Vec::new();
    if side.combat_strength != 0.0 {
        let strength = side.combat_strength;
        words.push(format!(
            "{strength:+} Combat Strength for every unit of this class: {{}}."
        ));
    }
    if side.soldier_cost_pct != 0.0 {
        let cost = more_or_less(side.soldier_cost_pct);
        words.push(format!(
            "Military units cost {cost} when paid for with {{}}."
        ));
    }
    if side.no_work_tourism {
        words.push("No Tourism from this kind of Great Work: {}.".to_string());
    }
    if side.work_tourism_pct != 0.0 {
        let tourism = side.work_tourism_pct;
        words.push(format!(
            "{tourism:+}% Tourism from this kind of Great Work: {{}}."
        ));
    }
    if side.bans_district_buildings {
        words.push("Nobody may build in this district: {}.".to_string());
    }
    if side.district_building_production_pct != 0.0 {
        let production = side.district_building_production_pct;
        words.push(format!(
            "{production:+}% Production toward buildings in this district: {{}}."
        ));
    }
    if side.culture_bombs {
        words
            .push("Each new district of {} takes the land around it (a Culture Bomb).".to_string());
    }
    if side.tile_price_pct != 0.0 {
        let price = more_or_less(side.tile_price_pct);
        words.push(format!("Tiles cost {{}} {price} Gold."));
    }
    if side.guest_route_gold != 0.0 {
        let gold = side.guest_route_gold;
        words.push(format!(
            "{gold:+} Gold for each Trade Route another civilization sends {{}}."
        ));
    }
    if side.host_route_gold != 0.0 {
        let gold = side.host_route_gold;
        words.push(format!(
            "{{}} earns {gold} Gold a turn from each, and can run 1 more of its own."
        ));
    }
    if side.own_route_gold != 0.0 {
        let gold = side.own_route_gold;
        words.push(format!("{gold:+} Gold for each that {{}} sends abroad."));
    }
    if side.embargo {
        words.push(
            "Trade Routes between {} and other civilizations end, and no new ones may start."
                .to_string(),
        );
    }
    words.join(" ")
}

/// A resolution's id, its A side and its B side in the stock game. `{}` is the
/// chosen target.
const CONGRESS_WORDS: [(&str, &str, &str); 19] = [
    (
        "arms_control",
        "Every civilization ends up with as many nuclear weapons as {} has.",
        "{} loses all its nuclear weapons.",
    ),
    (
        "border_control_treaty",
        "Each new district of {} takes the land around it (a Culture Bomb).",
        "The borders of {} no longer grow from Culture.",
    ),
    (
        "deforestation_treaty",
        "Nobody may clear {}.",
        "Clearing {} also pays Gold, as much as the Production and Food it gives.",
    ),
    (
        "espionage_pact",
        "Spies on the mission {} work as if they were 2 levels higher.",
        "No Spy may run the mission {}.",
    ),
    (
        "global_energy_treaty",
        "Nobody may build a {}.",
        "+100% Production toward a {}.",
    ),
    (
        "heritage_organization",
        "Double Tourism from this kind of Great Work: {}.",
        "No Tourism from this kind of Great Work: {}.",
    ),
    (
        "luxury_policy",
        "Every copy of {} gives Amenities, not only the first.",
        "{} gives no Amenities.",
    ),
    (
        "mercenary_companies",
        "Military units cost twice as much when paid for with {}.",
        "Military units cost half as much when paid for with {}.",
    ),
    (
        "migration_treaty",
        "Cities of {} grow 20% faster, but lose 5 Loyalty a turn.",
        "Cities of {} gain 5 Loyalty a turn, but grow 20% slower.",
    ),
    (
        "military_advisory",
        "+5 Combat Strength for every unit of this class: {}.",
        "-5 Combat Strength for every unit of this class: {}.",
    ),
    (
        "patronage",
        "Double points toward every Great {}.",
        "No points toward any Great {}.",
    ),
    (
        "public_relations",
        "Grievances between {} and everyone else grow twice as fast.",
        "Grievances between {} and everyone else grow half as fast.",
    ),
    (
        "public_works_program",
        "+100% Production toward the project {}.",
        "-50% Production toward the project {}.",
    ),
    (
        "sovereignty",
        "Each Trade Route to {} city-states earns +2 of the yield they give, or +4 if it is Gold.",
        "{} city-states give their Suzerain no special bonus.",
    ),
    (
        "trade_policy",
        "{} earns 4 Gold a turn from each Trade Route another civilization sends it, and can run 1 more of its own.",
        "Trade Routes between {} and other civilizations end, and no new ones may start.",
    ),
    (
        "urban_development_treaty",
        "+100% Production toward buildings in this district: {}.",
        "Nobody may build in this district: {}.",
    ),
    (
        "world_ideology",
        "This government gains 1 Wildcard policy slot: {}.",
        "This government loses 1 Wildcard policy slot: {}.",
    ),
    (
        "world_leader",
        "{} gains 2 Diplomatic Victory Points.",
        "{} loses 2 Diplomatic Victory Points.",
    ),
    (
        "world_religion",
        "+10 Religious Strength for units of {}.",
        "Anyone may condemn units of {}, and earns 25 Diplomatic Favor each time.",
    ),
];
