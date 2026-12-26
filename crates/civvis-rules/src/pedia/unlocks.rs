//! What a technology or a civic opens, by kind, and for whom.

use super::effects::requirement_words;
use super::title_in;
use crate::rules::{Rules, TechSpec};

/// Each kind of unlock, in the order it is read, under the words before it.
const KINDS: &[(&str, &str, &str)] = &[
    ("unit", "units", "Unlocks units"),
    ("district", "districts", "Unlocks districts"),
    ("building", "buildings", "Unlocks buildings"),
    ("wonder", "wonders", "Unlocks wonders"),
    ("improvement", "improvements", "Unlocks improvements"),
    ("project", "projects", "Unlocks projects"),
    ("government", "governments", "Unlocks governments"),
    ("policy", "policies", "Unlocks policy cards"),
    ("resource", "resources", "Reveals"),
];

/// Who alone may have it: a civilization, the Suzerain of a city-state, or the
/// members of a secret society.
fn owner(rules: &Rules, kind: &str, id: &str) -> Option<String> {
    let owner = match kind {
        "unit" => rules.units.get(id)?.unique_to.as_ref(),
        "district" => rules.districts.get(id)?.unique_to.as_ref(),
        "building" => {
            let spec = rules.buildings.get(id)?;
            let society = requirement_words(&spec.effects);
            if let Some(society) = society.iter().find_map(|line| line.split_once(" of the ")) {
                return Some(society.1.to_string());
            }
            spec.unique_to.as_ref()
        }
        "improvement" => rules.improvements.get(id)?.unique_to.as_ref(),
        _ => None,
    }?;
    Some(if rules.civs.contains_key(owner) {
        owner.clone()
    } else {
        format!("the Suzerain of {owner}")
    })
}

/// "Archer, Hul'che (Maya only)": what everyone gets, then what some do.
pub(super) fn facts(rules: &Rules, spec: &TechSpec) -> Vec<(String, String)> {
    let mut facts = Vec::new();
    for (kind, category, label) in KINDS {
        let mut everyone = Vec::new();
        let mut some = Vec::new();
        for unlock in spec.unlocks.iter().filter(|unlock| unlock.kind == *kind) {
            let name = title_in(category, &unlock.id);
            match owner(rules, kind, &unlock.id) {
                Some(owner) => some.push(format!("{name} ({owner} only)")),
                None => everyone.push(name),
            }
        }
        everyone.append(&mut some);
        if !everyone.is_empty() {
            facts.push((label.to_string(), everyone.join(", ")));
        }
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(rules: &Rules, id: &str, label: &str) -> String {
        let (techs, civics) = (&rules.techs, &rules.civics);
        let spec = techs.get(id).or_else(|| civics.get(id)).unwrap();
        let facts = facts(rules, spec);
        let words = facts.into_iter().find(|(known, _)| known == label);
        words.map_or_else(String::new, |(_, words)| words)
    }

    /// What one player alone can have says whose it is, after what all can.
    #[test]
    fn an_unlock_for_one_player_names_the_player() {
        let rules = Rules::shipped();
        assert_eq!(
            said(&rules, "archery", "Unlocks units"),
            "Archer, Hul'che (Maya only), Pítati Archer (Nubia only)"
        );
        assert_eq!(
            said(&rules, "archery", "Unlocks wonders"),
            "Temple of Artemis"
        );
        assert_eq!(
            said(&rules, "banking", "Unlocks buildings"),
            "Bank, Gilded Vault (Owls of Minerva only), Grand Bazaar (Ottomans only)"
        );
        assert_eq!(said(&rules, "bronze_working", "Reveals"), "Iron");
        assert_eq!(
            said(&rules, "class_struggle", "Unlocks governments"),
            "Communism"
        );
    }

    /// No unlock is of a kind this page would leave out.
    #[test]
    fn every_unlock_is_on_its_page() {
        let rules = Rules::shipped();
        for spec in rules.techs.values().chain(rules.civics.values()) {
            for unlock in &spec.unlocks {
                assert!(
                    KINDS.iter().any(|(kind, ..)| *kind == unlock.kind),
                    "{}: {}",
                    unlock.kind,
                    unlock.id
                );
            }
        }
    }
}
