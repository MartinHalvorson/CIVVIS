//! The launches that win a Science victory.
//!
//! Gathering Storm puts a colony on Mars and then sends a ship to another star,
//! which takes its turns to arrive. Before it the colony was the end of the race:
//! it goes up in three parts, each behind a technology of its own and in any
//! order, and the third of them wins on the spot. The names of the one race do
//! not exist in the other, so a list of what has been launched says by itself
//! which race it is.

use super::RuleSheet;
use std::collections::BTreeSet;

/// The race of Gathering Storm, each launch behind the one before it.
pub const SPACE_RACE: [&str; 4] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
];

/// The parts of the older colony, the one with the least research first.
pub const MARS_PARTS: [&str; 3] = [
    "launch_mars_habitation",
    "launch_mars_hydroponics",
    "launch_mars_reactor",
];

/// The race before Gathering Storm: the parts wait for the Moon, not for each
/// other.
pub const OLDER_SPACE_RACE: [&str; 5] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    MARS_PARTS[0],
    MARS_PARTS[1],
    MARS_PARTS[2],
];

/// Every launch of either race.
pub const LAUNCHES: [&str; 7] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
    MARS_PARTS[0],
    MARS_PARTS[1],
    MARS_PARTS[2],
];

/// The technologies the launches wait for, in the order they are needed.
pub const SPACE_RACE_TECHS: [&str; 5] = [
    "rocketry",
    "satellites",
    "nanotechnology",
    "smart_materials",
    "offworld_mission",
];
pub const OLDER_SPACE_RACE_TECHS: [&str; 5] = [
    "rocketry",
    "satellites",
    "robotics",
    "nanotechnology",
    "nuclear_fusion",
];

impl RuleSheet {
    /// Whether the race ends on Mars, with a colony in three parts.
    pub fn mars_in_parts(&self) -> bool {
        self.projects.contains_key(MARS_PARTS[0])
    }

    /// The launches that win under these rules, in the order they are built.
    pub fn space_race(&self) -> &'static [&'static str] {
        if self.mars_in_parts() {
            &OLDER_SPACE_RACE
        } else {
            &SPACE_RACE
        }
    }

    /// The technologies that open them, in the order they are needed.
    pub fn space_race_techs(&self) -> [&'static str; 5] {
        if self.mars_in_parts() {
            OLDER_SPACE_RACE_TECHS
        } else {
            SPACE_RACE_TECHS
        }
    }
}

/// How many parts of the older colony stand.
pub fn mars_parts(launched: &BTreeSet<String>) -> usize {
    MARS_PARTS
        .iter()
        .filter(|part| launched.contains(**part))
        .count()
}

/// Whether anything of ours stands on Mars: the colony, or a part of one.
pub fn reached_mars(launched: &BTreeSet<String>) -> bool {
    launched.contains("launch_mars_colony") || mars_parts(launched) > 0
}

/// How far up the launches have come, 0 to 4: a satellite, the Moon, Mars, the
/// ship to another star. Two parts of the older colony are no more than one: the
/// last rung is what cannot be stopped at the launch pad any more.
pub fn launch_stages(launched: &BTreeSet<String>) -> usize {
    let single = SPACE_RACE
        .iter()
        .filter(|launch| launched.contains(**launch))
        .count();
    single + usize::from(mars_parts(launched) > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;
    use crate::setup::BaseRuleset;

    #[test]
    fn each_rule_set_has_the_launches_and_technologies_of_its_race() {
        for base in BaseRuleset::ALL {
            let rules = Rules::base(base);
            let older = matches!(base, BaseRuleset::RiseAndFall | BaseRuleset::Standard);
            assert_eq!(rules.mars_in_parts(), older, "{base:?}");
            for launch in LAUNCHES {
                assert_eq!(
                    rules.projects.contains_key(launch),
                    rules.space_race().contains(&launch),
                    "{base:?} {launch}"
                );
            }
            // A launch comes behind what it requires, and its technology is one
            // of the race's, not later than the launch.
            let techs = rules.space_race_techs();
            for (at, launch) in rules.space_race().iter().enumerate() {
                let spec = &rules.projects[*launch];
                for needed in &spec.requires {
                    assert!(rules.space_race()[..at].contains(&needed.as_str()));
                }
                let tech = spec.tech.expect("a launch waits for a technology");
                assert_eq!(techs[at], tech.as_str(), "{base:?} {launch}");
            }
            assert!(techs.iter().all(|tech| rules.techs.contains_key(*tech)));
        }
    }

    #[test]
    fn the_parts_of_a_colony_are_one_rung() {
        let launched = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let stages = |names: &[&str]| launch_stages(&launched(names));
        assert_eq!(stages(&[]), 0);
        assert_eq!(stages(&["launch_earth_satellite"]), 1);
        assert_eq!(stages(&SPACE_RACE[..2]), 2);
        assert_eq!(stages(&SPACE_RACE[..3]), 3);
        assert_eq!(stages(&SPACE_RACE), 4);
        assert_eq!(stages(&OLDER_SPACE_RACE[..3]), 3);
        assert_eq!(stages(&OLDER_SPACE_RACE[..4]), 3);
        assert!(!reached_mars(&launched(&SPACE_RACE[..2])));
        assert!(reached_mars(&launched(&SPACE_RACE[..3])));
        assert!(reached_mars(&launched(&OLDER_SPACE_RACE[..3])));
        assert_eq!(mars_parts(&launched(&OLDER_SPACE_RACE[..4])), 2);
    }
}
