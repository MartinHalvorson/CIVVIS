//! Where a Great General or Admiral has to stand to retire. A person who is no
//! unit in a simulated game has no place, and no line.
//!
//! The conditions are `Game::retires_at` (`game/great_commanders/field.rs`).
//! Every line begins with [`RETIRES`], by which the unit panel finds it.

use crate::pedia::title;
use crate::rules::{GreatPersonErrand, GreatPersonSpec};

const RETIRES: &str = "Retires";

pub(super) fn place(spec: &GreatPersonSpec) -> Option<String> {
    let sea = match spec.kind.as_str() {
        "general" => false,
        "admiral" => true,
        _ => return None,
    };
    let errand = spec.gifts.as_deref().and_then(|gifts| gifts.errand);
    let has = |effect: &str| spec.effects.contains_key(effect);
    let place = spec.retires.as_deref().cloned().unwrap_or_default();
    let at = if errand == Some(GreatPersonErrand::AdjacentBarbarians) {
        "next to a Barbarian unit".to_string()
    } else if errand == Some(GreatPersonErrand::EnemyDistricts) {
        "inside that city's borders".to_string()
    } else if errand == Some(GreatPersonErrand::BecomeSuzerain) {
        "inside that city-state's borders, if you are not at war with it".to_string()
    } else if place.with.is_some() {
        let soldier = if sea {
            "naval units"
        } else {
            "military land units"
        };
        let which = match (place.promotable, place.single, sea) {
            (true, _, _) => " that can still earn a promotion",
            (_, true, true) => " that is not a Fleet or an Armada",
            (_, true, false) => " that is not a Corps or an Army",
            _ => "",
        };
        format!("on a tile with one of your {soldier}{which}")
    } else if let Some(district) = place.district {
        format!("at one of your {}s", title(&district))
    } else if place.alone {
        "on a tile with no military unit".to_string()
    } else if has("plot_luxury") {
        "on the tile of that Luxury resource".to_string()
    } else if has("relics") {
        "anywhere, once you have a free slot for the Relic".to_string()
    } else if has("great_work_writing") {
        "inside your borders, once you have a free slot for the Great Work".to_string()
    } else {
        "anywhere".to_string()
    };
    Some(format!("{RETIRES} {at}"))
}

#[cfg(test)]
mod tests {
    use super::place;
    use crate::rules::Rules;

    #[test]
    fn every_general_and_admiral_says_where() {
        let rules = Rules::shipped();
        for (id, spec) in &rules.great_people {
            let commander = matches!(spec.kind.as_str(), "general" | "admiral");
            assert_eq!(place(spec).is_some(), commander, "{id}");
        }
        for (id, says) in [
            ("boudica", "Retires next to a Barbarian unit"),
            ("tupac_amaru", "Retires inside that city's borders"),
            (
                "matthew_perry",
                "Retires inside that city-state's borders, if you are not at war with it",
            ),
            (
                "hannibal_barca",
                "Retires on a tile with one of your military land units that can still earn a promotion",
            ),
            (
                "napoleon_bonaparte",
                "Retires on a tile with one of your military land units that is not a Corps or an Army",
            ),
            (
                "santa_cruz",
                "Retires on a tile with one of your naval units that is not a Fleet or an Armada",
            ),
            ("zheng_he", "Retires at one of your Harbors"),
            ("aethelflaed", "Retires at one of your City Centers"),
            ("marina_raskova", "Retires at one of your Aerodromes"),
            ("gustavus_adolphus", "Retires on a tile with no military unit"),
            (
                "ferdinand_magellan",
                "Retires on the tile of that Luxury resource",
            ),
            (
                "joan_of_arc",
                "Retires anywhere, once you have a free slot for the Relic",
            ),
            (
                "sun_tzu",
                "Retires inside your borders, once you have a free slot for the Great Work",
            ),
            ("grace_hopper", "Retires anywhere"),
        ] {
            assert_eq!(place(&rules.great_people[id]).as_deref(), Some(says));
        }
    }
}
