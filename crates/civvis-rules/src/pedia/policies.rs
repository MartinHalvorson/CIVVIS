//! What a policy card's page says beside its own words: who may slot it, how a
//! Legacy card is earned, and which card takes its place.

use super::{title, title_in};
use crate::name::Name;
use crate::rules::{government_tier, PolicySpec, Rules};

/// Who may slot the card: a government's own cards, the ones a government
/// leaves behind, and the ones that go with a kind of Great Person.
pub(super) fn terms(spec: &PolicySpec, facts: &mut Vec<(String, String)>, links: &mut Vec<String>) {
    if let Some(own) = spec.only_under {
        facts.push(("Only under".to_string(), title_in("governments", &own)));
        links.push(format!("governments/{own}"));
    }
    if let Some(left) = spec.legacy_of {
        let name = title_in("governments", &left);
        if let Some(tier) = government_tier(&left) {
            facts.push((
                "Unlocked by".to_string(),
                format!(
                    "Finishing a Government Plaza building that asks for a tier {tier} \
                     government, with {name} your latest of that tier"
                ),
            ));
        }
        facts.push(("Never under".to_string(), name));
        links.push(format!("governments/{left}"));
    }
    if let Some(kind) = spec.requires_great_person {
        facts.push((
            "Offered".to_string(),
            if kind == "prophet" {
                "While you have no religion and one can still be founded".to_string()
            } else {
                format!("While a Great {} is still to be earned", title(&kind))
            },
        ));
    }
}

/// The cards that take this one's place, each once its civic is known.
pub(super) fn successors(
    rules: &Rules,
    card: Name,
    facts: &mut Vec<(String, String)>,
    links: &mut Vec<String>,
) {
    for (next, spec) in &rules.policies {
        if !spec.replaces.contains(&card) {
            continue;
        }
        let name = title(next);
        facts.push((
            "Replaced by".to_string(),
            match &spec.civic {
                Some(civic) => format!("{name}, once you have {}", title_in("civics", civic)),
                None => name,
            },
        ));
        links.push(format!("policies/{next}"));
    }
}
