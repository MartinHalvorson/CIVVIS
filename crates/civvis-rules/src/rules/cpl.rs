//! Resource placement for the CPL practice overlay.
//!
//! BBG Expanded 2.1 lists individual terrain types in Resource_ValidTerrains.
//! Grassland and its hills are separate rows. A single hills-only switch
//! cannot express Pomegranates, Opal or Plums.

use super::{Name, ResourceSpec};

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
            assert_eq!((row.frequency, row.sea_frequency), (2, 0));
            assert_eq!(row.improvement, job);
            let associations = &rules.improvements[job].resources;
            assert!(associations.contains(&id));
            for resource in &bbg.improvements[job].resources {
                assert!(associations.contains(resource));
            }
        }
        assert_eq!(rules.resources["p0k_opal"].yields.gold, 3.0);
        assert_eq!(rules.resources["cvs_pomegranates"].yields.faith, 1.0);
        assert_eq!(rules.resources["p0k_plums"].yields.culture, 1.0);
    }
}
