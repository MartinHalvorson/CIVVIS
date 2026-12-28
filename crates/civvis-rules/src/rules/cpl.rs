//! Placement rules for the CPL practice overlay.
//!
//! BBG Expanded 2.1 lists individual terrain types in Resource_ValidTerrains.
//! Grassland and its hills are separate rows. A single hills-only switch
//! cannot express Pomegranates, Opal or Plums.

use super::{Name, ResourceSpec};
use serde::{Deserialize, Serialize};

/// Additional rows when one civilization has features or resources in
/// several tiers. Negative features are avoided at their own priority.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AdditionalBias {
    pub tier: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feature: Vec<Name>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resource: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid_feature: Vec<Name>,
}

/// Custom placements loaded in a Premier game. Unknown values fail to load.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum StartPlacement {
    ContinentSplit,
    IAmSalty,
    Hydrophobic,
    KingOfTheNorth,
    MountainLover,
}

impl ResourceSpec {
    /// Bare terrain list for the elevation of the plot. The global hills
    /// restriction also applies to feature placements and is checked there.
    pub fn on_bare_ground(&self, terrain: Name, hills: bool) -> bool {
        if hills {
            if let Some(listed) = &self.hill_terrain {
                return listed.contains(&terrain);
            }
        }
        self.terrain.contains(&terrain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;
    use crate::setup::BaseRuleset;

    #[test]
    fn resolved_placement_overrides_are_isolated() {
        let rules = Rules::base(BaseRuleset::CplPractice);
        let regular = Rules::better_balanced_game();
        assert!(regular.civs["Maori"].starts_at_sea);
        assert!(!rules.civs["Maori"].starts_at_sea);
        let placement = |civ: &str| rules.civs[civ].start_bias.as_ref().unwrap();
        assert_eq!(placement("Scythia").resource_tier, 3);
        assert_eq!(placement("Scythia").additional[0].tier, 4);
        assert_eq!(placement("Kongo").feature_tier, 3);
        assert_eq!(placement("Kongo").additional[0].tier, 5);
        assert_eq!(
            placement("Maya").placement,
            Some(StartPlacement::Hydrophobic)
        );
        assert_eq!(placement("Australia").additional[0].avoid_feature.len(), 3);
        for spec in rules.civs.values() {
            if let Some(bias) = &spec.start_bias {
                for row in &bias.additional {
                    for name in row.feature.iter().chain(&row.avoid_feature) {
                        assert!(rules.features.contains_key(name.as_str()), "{name}");
                    }
                    for name in &row.resource {
                        assert!(rules.resources.contains_key(name.as_str()), "{name}");
                    }
                }
            }
        }
    }

    #[test]
    fn practice_resolves_the_whole_wonder_pool_before_exclusions() {
        let rules = Rules::base(BaseRuleset::CplPractice);
        let bbg = Rules::better_balanced_game();
        let count = |rules: &Rules| rules.features.values().filter(|f| f.natural_wonder).count();
        assert_eq!(count(&bbg), 34);
        assert_eq!(count(&rules), 54);
        let excluded = ["bermuda_triangle", "matterhorn", "namib_sand_sea"];
        for name in excluded {
            assert!(rules.features[name].natural_wonder);
        }
        assert_eq!(count(&rules) - excluded.len(), 51);
        assert_eq!(rules.features["barringer_crater"].yields.science, 3.0);
        assert_eq!(rules.features["cerro_de_potosi"].adjacent_yields.gold, 3.0);
        assert!(rules.features["krakatoa"].volcano);
        for name in ["dead_sea", "lake_retba"] {
            assert!(!bbg.features[name].fresh_water);
            assert!(rules.features[name].fresh_water);
            assert_eq!(rules.features[name].yields.food, 2.0);
        }
        assert!(!bbg.features.contains_key("gibraltar"));
    }

    #[test]
    fn practice_structures_are_absent_from_standard_and_bbg_rules() {
        let practice = Rules::base(BaseRuleset::CplPractice);
        for ordinary in [Rules::shared(), Rules::better_balanced_game()] {
            for key in ["coffee_house", "hlaiw", "pillar_tomb", "royal_tomb"] {
                let spec = &practice.buildings[key];
                assert!(practice.buildings.contains_key(spec.replaces.unwrap()));
                assert!(!ordinary.buildings.contains_key(key));
            }
            for key in ["dzong", "taino_batey", "pochteca_enclave"] {
                let spec = &practice.districts[key];
                assert!(practice.districts.contains_key(spec.replaces.unwrap()));
                assert!(!ordinary.districts.contains_key(key));
            }
            for key in ["conuco", "hunters_house"] {
                assert!(practice.improvements.contains_key(key));
                assert!(!ordinary.improvements.contains_key(key));
            }
        }
    }

    #[test]
    fn explicit_practice_adds_six_improvable_luxuries_without_altering_bbg() {
        let profile = BaseRuleset::from_id("cpl_practice").unwrap();
        assert!(profile.uses_bbg());
        let rules = Rules::base(profile);
        let bbg = Rules::better_balanced_game();
        assert_eq!(rules.resources.len(), bbg.resources.len() + 6);
        assert_eq!(rules.resources["spices"].yields.gold, 1.0);
        for (name, job, label) in [
            ("p0k_maple", "plantation", "Maple"),
            ("p0k_opal", "mine", "Opal"),
            ("p0k_papyrus", "plantation", "Papyrus"),
            ("p0k_penguins", "camp", "Penguins"),
            ("p0k_plums", "plantation", "Plums"),
            ("cvs_pomegranates", "plantation", "Pomegranates"),
        ] {
            let id = Name::new(name);
            let row = &rules.resources[id];
            assert!(!bbg.resources.contains_key(name));
            assert_eq!(crate::pedia::title(name), label);
            assert_eq!(row.class, "luxury");
            assert_eq!(
                (row.frequency, row.sea_frequency),
                (2, u32::from(name == "p0k_penguins"))
            );
            assert_eq!(row.improvement, job);
            let associations = &rules.improvements[job].resources;
            assert!(associations.contains(&id));
            for resource in &bbg.improvements[job].resources {
                assert!(associations.contains(resource));
            }
        }
        assert_eq!(rules.resources["p0k_opal"].yields.gold, 3.0);
        assert!(rules.improvements["fishing_boats"]
            .resources
            .contains(&crate::name!("p0k_penguins")));
        assert_eq!(rules.resources["p0k_penguins"].yields.food, 1.0);
        assert_eq!(rules.resources["p0k_papyrus"].yields.production, 1.0);
        assert_eq!(rules.resources["cvs_pomegranates"].yields.faith, 1.0);
        assert_eq!(rules.resources["p0k_plums"].yields.culture, 1.0);
    }
}
