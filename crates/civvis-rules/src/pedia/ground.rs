//! The ground: terrains and what lies on them.
//!
//! The figures come from the rules in play. What Hills add, how a fire burns
//! and what a flood or an eruption does are the engine's own
//! (`game/fires.rs`, `game/disasters.rs`), and a test beside the engine holds
//! these pages to them.

use super::land::{adjacency_gain, adjacency_source};
use super::{number, signed, title, title_in, wonders_of_nature, yields_summary, Builder};
use crate::rules::{FeatureSpec, Rules, TerrainSpec, Yields};

type Facts = Vec<(String, String)>;

/// Shown nowhere but where the real game's Apocalypse mode has dropped a
/// comet: no game of ours has one.
const NOT_IN_PLAY: &[&str] = &["impact_zone"];

/// What a tile earns the districts beside it, by district. The rules pay it
/// under each of the names in `sources`, one on top of the other. A unique
/// district is named only where it earns something else than the one it
/// replaces.
fn beside(rules: &Rules, sources: &[&str]) -> Option<String> {
    let gain = |district: &str| {
        let row = &rules.districts.get(district)?.adjacency;
        let mut sum = Yields::default();
        for paid in sources.iter().filter_map(|source| row.get(*source)) {
            sum.add(*paid);
        }
        adjacency_gain(sum)
    };
    let gains: Vec<String> = rules
        .districts
        .iter()
        .filter_map(|(district, row)| {
            let own = gain(district)?;
            let usual = row.replaces.and_then(|base| gain(base.as_str()));
            (usual.as_ref() != Some(&own)).then(|| format!("{} {own}", title(district)))
        })
        .collect();
    (!gains.is_empty()).then(|| gains.join("; "))
}

fn terrain_facts(rules: &Rules, id: &str, spec: &TerrainSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    if spec.passable {
        let yields = yields_summary(spec.yields);
        say("Yields", yields.unwrap_or_else(|| "None".to_string()));
    }
    if spec.passable && !spec.water {
        say(
            "On Hills",
            format!(
                "+1 Production, +3 Combat Strength for the defender, and {} Movement to enter",
                number(spec.move_cost + 1.0)
            ),
        );
    }
    let movement = match (spec.passable, spec.water) {
        (false, _) => "Units cannot enter, but a Mountain Tunnel takes them through".to_string(),
        (true, true) => format!("{} for a ship", number(spec.move_cost)),
        (true, false) => format!("{} to enter flat land", number(spec.move_cost)),
    };
    say("Movement", movement);
    match id {
        "coast" | "lake" => say(
            "Crossing it",
            "Builders can once you have Sailing, Traders with Celestial Navigation, and your other land units with Shipbuilding"
                .to_string(),
        ),
        "ocean" => say(
            "Crossing it",
            "Ships and land units can once you have Cartography".to_string(),
        ),
        _ => {}
    }
    if id == "lake" {
        say("Fresh water", "For cities beside it".to_string());
    }
    if let Some(gains) = beside(rules, &[id]) {
        say("To districts beside it", gains);
    }
    if matches!(id, "coast" | "lake" | "mountain") {
        say("Appeal beside it", "+1".to_string());
    }
    facts
}

pub(super) fn terrains(rules: &Rules, b: &mut Builder) {
    for (id, spec) in &rules.terrains {
        let summary = if spec.unknown {
            "Unknown terrain"
        } else if spec.water {
            "Water terrain"
        } else if !spec.passable {
            "Impassable terrain"
        } else {
            "Land terrain"
        };
        let facts = if spec.unknown {
            Vec::new()
        } else {
            terrain_facts(rules, id, spec)
        };
        b.push("terrains", id, summary, facts, Vec::new());
    }
}

/// What happens on it, or what made it.
fn events(id: &str) -> &'static [&'static str] {
    match id {
        "floodplains" | "grassland_floodplains" | "plains_floodplains" => &[
            "Its river can flood: that pillages or destroys what is built here and hurts units, but can leave the tile with more Food or Production for good",
            "A Dam or the Great Bath on the river stops the damage",
        ],
        "volcano" => &[
            "It can wake, and then erupt: that pillages or destroys what is built beside it and hurts units, but can leave the ground there richer for good",
        ],
        "volcanic_soil" => &[
            "Left where an eruption made the ground richer. The tile keeps the yields it gained",
        ],
        "burning_forest" | "burning_jungle" => &[
            "It burns for 2 turns: improvements are pillaged, civilians die, and other units lose 50 to 100 HP a turn",
            "The fire can spread to tiles of the same kind beside it",
        ],
        "burnt_forest" | "burnt_jungle" => &[
            "It grows back 4 turns after the fire, and the tile then has +1 Food and +1 Production more than before",
        ],
        _ => &[],
    }
}

/// What the tile has to say of its own yields when its row has none.
fn plain_yields(id: &str) -> Option<&'static str> {
    match id {
        "grassland_floodplains" => Some("Those of Grassland, until a flood adds to them"),
        "plains_floodplains" => Some("Those of Plains, until a flood adds to them"),
        _ => None,
    }
}

/// The technology that lets Builders take the feature off the map.
fn cleared_with(rules: &Rules, id: &str) -> Option<String> {
    let key = match id {
        "forest" => "chop_woods",
        "jungle" => "chop_rainforest",
        "marsh" => "clear_marsh",
        _ => return None,
    };
    let mut techs = rules.techs.iter();
    let (tech, _) = techs.find(|(_, spec)| spec.effects.contains_key(key))?;
    Some(title_in("techs", tech))
}

fn feature_facts(rules: &Rules, id: &str, spec: &FeatureSpec) -> Facts {
    let mut facts: Facts = Vec::new();
    let mut say = |label: &str, value: String| facts.push((label.to_string(), value));
    let own = yields_summary(spec.yields).or_else(|| plain_yields(id).map(str::to_string));
    if let Some(yields) = own {
        say("Yields", yields);
    }
    if let Some(adjacent) = yields_summary(spec.adjacent_yields) {
        say("To adjacent tiles", adjacent);
    }
    // The Great Barrier Reef is a Reef too, and every natural wonder pays as one
    // besides what it pays under its own name.
    let mut sources = vec![adjacency_source(id)];
    if id == "great_barrier_reef" {
        sources.push("reef");
    }
    if spec.natural_wonder {
        sources.push("natural_wonder");
    }
    if let Some(gains) = beside(rules, &sources) {
        say("To districts beside it", gains);
    }
    if spec.appeal != 0.0 {
        say("Appeal beside it", signed(spec.appeal));
    }
    if spec.fresh_water {
        say("Fresh water", "For cities beside it".to_string());
    }
    if spec.defense != 0.0 {
        say(
            "Combat Strength on it",
            format!("{} for the defender", signed(spec.defense)),
        );
    }
    // A tile's cost to enter is its terrain's and this on top.
    let movement = if spec.impassable {
        "Units cannot enter".to_string()
    } else if spec.move_cost != 0.0 {
        format!("{} to enter", signed(spec.move_cost))
    } else {
        "No extra cost to enter".to_string()
    };
    say("Movement", movement);
    if !spec.chop.is_empty() {
        let gains: Vec<String> = spec
            .chop
            .iter()
            .map(|(kind, amount)| format!("{} {}", number(*amount), title(kind)))
            .collect();
        let once = cleared_with(rules, id)
            .map_or_else(String::new, |tech| format!(". You need {tech} for it"));
        say(
            "Removing it gives",
            format!(
                "{}, and more as the game goes on{once}",
                gains.join(" and ")
            ),
        );
    }
    if spec.natural_wonder && spec.placement.tiles > 1 {
        say("Size", format!("{} tiles", spec.placement.tiles));
    }
    for line in events(id) {
        say("Effect", line.to_string());
    }
    for line in wonders_of_nature::gifts(rules, id) {
        say("Effect", line);
    }
    facts
}

pub(super) fn features(rules: &Rules, b: &mut Builder) {
    for (id, spec) in &rules.features {
        if NOT_IN_PLAY.contains(&id.as_str()) {
            continue;
        }
        let summary = match (spec.natural_wonder, spec.volcano, spec.lake) {
            (true, true, _) => "Natural wonder and volcano",
            (true, _, true) => "Natural wonder and lake",
            (true, _, _) => "Natural wonder",
            _ => "Terrain feature",
        };
        b.push(
            "features",
            id,
            summary,
            feature_facts(rules, id, spec),
            Vec::new(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(rules: &Rules, id: &str, label: &str) -> String {
        let facts = match rules.features.get(id) {
            Some(spec) => feature_facts(rules, id, spec),
            None => terrain_facts(rules, id, &rules.terrains[id]),
        };
        let lines = facts.into_iter().filter(|(known, _)| known == label);
        lines
            .map(|(_, words)| words)
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// Half a point reads as one for every two, a unique district only where it
    /// differs, and the Great Barrier Reef as the Reef it is.
    #[test]
    fn a_tile_says_what_it_earns_the_districts_beside_it() {
        let rules = Rules::shipped();
        let districts = |id: &str| said(&rules, id, "To districts beside it");
        assert_eq!(districts("forest"), "Holy Site +1 Faith for every 2");
        assert_eq!(districts("jungle"), "Campus +1 Science for every 2");
        assert_eq!(
            districts("great_barrier_reef"),
            "Campus +2 Science; Holy Site +2 Faith"
        );
        assert_eq!(districts("matterhorn"), "Holy Site +2 Faith");
        assert_eq!(
            districts("mountain"),
            "Campus +1 Science; Holy Site +1 Faith"
        );
        // Its own 1 Faith, and 2 as the natural wonder it is.
        assert!(districts("pamukkale").contains("Holy Site +3 Faith"));
    }

    #[test]
    fn ground_that_gives_nothing_or_changes_says_so() {
        let rules = Rules::shipped();
        assert_eq!(said(&rules, "desert", "Yields"), "None");
        assert!(said(&rules, "marsh", "Removing it gives").ends_with("You need Irrigation for it"));
        for (id, _) in &rules.features {
            let bare = ["volcan", "burn", "plains"]
                .iter()
                .any(|word| id.contains(word));
            if bare {
                assert!(!said(&rules, id, "Effect").is_empty(), "{id}");
            }
        }
    }
}
