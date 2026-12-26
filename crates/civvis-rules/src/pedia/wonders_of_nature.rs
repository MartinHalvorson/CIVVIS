//! What a Natural Wonder gives beyond the yields in its row.
//!
//! The figures that are not in the rules are the engine's own: units that
//! visit are `game/wonder_visits.rs`, the land of an owner or a neighbor is
//! `game/city/natural_wonder_gifts.rs`.

use super::number;
use crate::rules::Rules;

pub(super) fn gifts(rules: &Rules, id: &str) -> Vec<String> {
    let mut lines: Vec<String> = match id {
        "matterhorn" => vec![
            "A land combat unit that comes beside it gains +3 Combat Strength on Hills, and climbs them at no extra cost, for good".into(),
        ],
        "mount_everest" => vec![
            "A religious unit that comes beside it climbs Hills at no extra cost, for good".into(),
        ],
        "giants_causeway" => vec![format!(
            "A land combat unit that comes beside it gains +{} Combat Strength, for good",
            number(rules.abilities.spear_of_fionn_adjust_combat_strength)
        )],
        "fountain_of_youth" => {
            vec!["A land combat unit that enters it heals 10 more HP a turn, for good".into()]
        }
        "lysefjord" => {
            vec!["A ship that comes beside it has the experience for its next promotion, once".into()]
        }
        "dead_sea" => vec!["A land unit that rests beside it heals fully".into()],
        "ik_kil" => vec!["+50% Production toward districts and wonders on tiles beside it".into()],
        "paititi" => vec![
            "+4 Gold on each Trade Route to another civilization from the city that owns it".into(),
        ],
        "zhangye_danxia" => vec![
            "+2 Great General and +2 Great Merchant points a turn for the player who owns it".into(),
        ],
        "eye_of_the_sahara" => {
            vec!["+1 Production and +3 Science more on its tiles from the Atomic era on".into()]
        }
        _ => Vec::new(),
    };
    let row = &rules.features[id];
    if row.doubles_adjacent_ground {
        lines.push("The land beside it gives twice its yields".into());
    }
    for (key, whose) in [
        ("city_amenity", "for the city that owns it"),
        (
            "entertainment_complex_adjacent_amenity",
            "for that city if its City Center is beside an Entertainment Complex",
        ),
    ] {
        if let Some(amenity) = row.effects.get(key) {
            lines.push(format!(
                "+{} Amenit{} {whose}",
                number(*amenity),
                if *amenity == 1.0 { "y" } else { "ies" }
            ));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gift for a name the rules do not hold would never be read.
    #[test]
    fn every_gift_belongs_to_a_natural_wonder() {
        let rules = Rules::shipped();
        for id in [
            "matterhorn",
            "mount_everest",
            "giants_causeway",
            "fountain_of_youth",
            "lysefjord",
            "dead_sea",
            "ik_kil",
            "paititi",
            "zhangye_danxia",
            "eye_of_the_sahara",
            "torres_del_paine",
            "pamukkale",
        ] {
            assert!(rules.features[id].natural_wonder, "{id}");
            assert!(!gifts(&rules, id).is_empty(), "{id}");
        }
        assert!(gifts(&rules, "forest").is_empty());
    }
}
