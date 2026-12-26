//! What a promotion's page says beside its own words: which units can take it,
//! how far up its class it is, and what the unit must have first.

use super::{any_of, title, units};
use crate::rules::{PromotionSpec, Rules};
use crate::shared_sort::SharedSort;

/// The page's facts, and the pages they lead to.
pub(super) fn facts(rules: &Rules, spec: &PromotionSpec) -> (Vec<(String, String)>, Vec<String>) {
    let mut facts = vec![("Class".to_string(), title(&spec.class))];
    let mut links = Vec::new();
    let (mut common, unique): (Vec<_>, Vec<_>) = rules
        .units
        .iter()
        .filter(|(id, unit)| unit.promotion_class == spec.class && !units::is_barbarian(id))
        .partition(|(_, unit)| unit.unique_to.is_none());
    if !common.is_empty() {
        common.sort_by_shared(|a, b| a.1.cost.total_cmp(&b.1.cost).then(a.0.cmp(b.0)));
        let mut names: Vec<String> = common.iter().map(|(id, _)| title(id)).collect();
        if !unique.is_empty() {
            names.push("and the unique units of this class".to_string());
        }
        facts.push(("Units".to_string(), names.join(", ")));
        links.extend(common.iter().map(|(id, _)| format!("units/{id}")));
    }
    let top = rules
        .promotions
        .values()
        .filter(|other| other.class == spec.class)
        .map(|other| other.tier)
        .max()
        .unwrap_or(spec.tier);
    // A Spy, an Apostle and a Rock Band choose from one tier.
    if top > 1 {
        facts.push(("Tier".to_string(), format!("{} of {top}", spec.tier)));
    }
    if !spec.requires.is_empty() {
        // Any one of them opens it (`Game::available_promotions`).
        facts.push(("Requires".to_string(), any_of(&spec.requires)));
        links.extend(spec.requires.iter().map(|id| format!("promotions/{id}")));
    }
    (facts, links)
}
