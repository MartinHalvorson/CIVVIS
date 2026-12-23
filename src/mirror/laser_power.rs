//! Recognize a completed Terrestrial Laser Station drawing Power in a host city.

use super::{civvis_node_name, StateCity};
use crate::rules::Rules;

/// In Gathering Storm the only added required Power beyond Buildings_XP2
/// is PROJECT_COMPLETION_TERRESTRIAL_LASER_REQUIRED_POWER (+5 per completion).
/// Count even pillaged buildings in the upper bound. The project currently
/// in the queue has not earned its own +5 yet.
pub(super) fn needs_project(city: &StateCity, rules: &Rules) -> bool {
    let Some(power) = city.power.as_ref() else {
        return false;
    };
    // Inspect the native queue before the planner can propose work in an
    // empty city. Leave an orbital station or unrelated investment alone.
    if !matches!(
        city.producing.as_deref(),
        None | Some("PROJECT_TERRESTRIAL_LASER" | "PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE")
    ) {
        return false;
    }
    let (Some(required), Some(free), Some(temporary)) =
        (power.required, power.free, power.temporary)
    else {
        return false;
    };
    if required < 5.0
        || ![required, free, temporary]
            .into_iter()
            .all(|n| n.is_finite() && n >= 0.0)
        || free + temporary >= required
        || city.buildings.is_empty()
        || !city
            .districts
            .iter()
            .any(|d| d.kind == "DISTRICT_SPACEPORT" && d.complete && !d.pillaged)
    {
        return false;
    }
    // CityPanelPower.lua:42–55. A project can be the only reason the
    // city is fully powered. Switching it off would strand the same laser.
    match (power.fully_powered, power.fully_powered_by_active_project) {
        (Some(false), Some(false)) => {}
        (Some(true), Some(true))
            if city.producing.as_deref() == Some("PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE") => {}
        _ => return false,
    }
    let mut buildings = 0.0;
    for id in &city.buildings {
        if let Some(name) = civvis_node_name(&rules.buildings, id, "BUILDING_") {
            buildings += rules.buildings[name.as_str()].power;
        } else if civvis_node_name(&rules.wonders, id, "BUILDING_").is_none() {
            // The host also lists Wonders here. All 53 IsWonder entries
            // have zero RequiredPower in the Gathering Storm database.
            // An unknown load must not be mistaken for a station.
            return false;
        }
    }
    required >= buildings + 5.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capital() -> StateCity {
        serde_json::from_value(serde_json::json!({
            "id":65536, "x":48, "y":21, "pop":12,
            "buildings":["BUILDING_FACTORY", "BUILDING_STOCK_EXCHANGE",
                         "BUILDING_RESEARCH_LAB", "BUILDING_FOOD_MARKET"],
            "districts":[{"type":"DISTRICT_SPACEPORT","complete":true}],
            "power":{"free":8,"temporary":0,"required":14,
                     "fully_powered":false,"fully_powered_by_active_project":false},
            "buildable":[{"t":"PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE","c":166,"p":2}]
        }))
        .unwrap()
    }

    #[test]
    fn only_the_finished_station_creates_the_load() {
        let rules = Rules::shared();
        let mut city = capital();
        city.producing = Some("PROJECT_TERRESTRIAL_LASER".into());
        for (load, needs) in [(9.0, false), (13.0, false), (14.0, true), (19.0, true)] {
            city.power.as_mut().unwrap().required = Some(load);
            assert_eq!(needs_project(&city, &rules), needs);
        }
        city.buildings.push("BUILDING_UNKNOWN".into());
        assert!(!needs_project(&city, &rules));
    }

    #[test]
    fn the_host_lists_wonders_beside_buildings_and_keeps_its_committed_work() {
        let rules = Rules::shared();
        let mut city = capital();
        city.buildings.push("BUILDING_CHICHEN_ITZA".into());
        city.buildings.push("BUILDING_APADANA".into());
        assert!(needs_project(&city, &rules));
        city.power.as_mut().unwrap().required = Some(13.0);
        assert!(!needs_project(&city, &rules));
        city.power.as_mut().unwrap().required = Some(14.0);
        for head in ["PROJECT_ORBITAL_LASER", "UNIT_TRADER", "BUILDING_LIBRARY"] {
            city.producing = Some(head.into());
            assert!(!needs_project(&city, &rules));
        }
        city.producing = None;
        city.buildings.push("BUILDING_MODDED".into());
        assert!(!needs_project(&city, &rules));
    }

    #[test]
    fn menu_refresh_tracks_project_power_and_recovers_from_the_shortage() {
        let rules = Rules::shared();
        let ids = [(7, 65536)].into_iter().collect();
        let needs = |city: &StateCity| {
            super::super::host_menus_from(
                std::slice::from_ref(city),
                &ids,
                &rules,
                &Default::default(),
            )
            .laser_power_shortfalls
            .contains(&7)
        };
        let mut city = capital();
        assert!(needs(&city));
        city.producing = Some("PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE".into());
        city.power.as_mut().unwrap().fully_powered = Some(true);
        assert!(!needs(&city));
        city.power.as_mut().unwrap().fully_powered_by_active_project = Some(true);
        assert!(needs(&city));
        city.power.as_mut().unwrap().temporary = Some(6.0);
        assert!(!needs(&city));
        city.power.as_mut().unwrap().temporary = None;
        assert!(!needs(&city));
        city.power = None;
        assert!(!needs(&city));
    }
}
