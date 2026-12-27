//! A Corporation Product is a project on the build menu and a numbered
//! Great Work in the city. Both refer to the same luxury in the planner.

use super::StateGreatWork;
use crate::{name::Name, rules::Rules};

pub(super) fn luxury(rules: &Rules, suffix: &str) -> Option<Name> {
    let short = suffix.to_ascii_lowercase();
    let (name, resource) = rules.resources.get_key_value(short.as_str())?;
    (resource.class == "luxury").then_some(*name)
}

/// The five copies in the Firaxis Monopolies database have distinct names.
/// Preserve the work instance in the host state for the actual transfer.
pub fn product_resource(rules: &Rules, work: &StateGreatWork) -> Option<Name> {
    if work.object != "GREATWORKOBJECT_PRODUCT" {
        return None;
    }
    let (resource, copy) = work
        .kind
        .strip_prefix("GREATWORK_PRODUCT_")?
        .rsplit_once('_')?;
    if !matches!(copy, "1" | "2" | "3" | "4" | "5") {
        return None;
    }
    luxury(rules, resource)
}

#[cfg(test)]
mod tests;
