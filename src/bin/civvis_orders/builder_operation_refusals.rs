//! Do not spend a planned Builder turn on clearing the host already refused.
//!
//! Native 014048Z kept Builder 3080216 on (44, 8), with three charges and
//! full movement, through t95-104. It repeatedly planned HARVEST_RESOURCE;
//! the output guard withheld the failed operation, after it had already
//! displaced other work. Apply that same, expiring guard before planning.

use super::{HostOrderRefusals, Order};
use civvis::{
    game::Game,
    hex::axial_to_offset,
    mirror::{BuilderWorkVerb, StateSnapshot},
    name::Name,
    Pos,
};
use std::collections::{BTreeMap, BTreeSet};

/// These names are the reverse of `translate(Action::Improve)` and
/// `translate(Action::RepairImprovement)`. REMOVE_FEATURE cannot distinguish
/// the three clearings, so all three share its cooldown.
pub(super) fn refused_operations(
    game: &Game,
    mapped: &BTreeMap<u32, i64>,
    state: &StateSnapshot,
    refusals: &HostOrderRefusals,
) -> BTreeMap<u32, BTreeMap<Option<Pos>, BTreeSet<Name>>> {
    let mut blocked: BTreeMap<u32, BTreeMap<Option<Pos>, BTreeSet<Name>>> = BTreeMap::new();
    for (uid, host) in mapped {
        let Some(unit) = game
            .units
            .get(uid)
            .filter(|unit| unit.owner == 0 && unit.kind == "builder" && unit.charges > 0)
        else {
            continue;
        };
        for (operation, names) in [
            (BuilderWorkVerb::HarvestResource, &["harvest_resource"][..]),
            (
                BuilderWorkVerb::RemoveFeature,
                &["chop_woods", "chop_rainforest", "clear_marsh"][..],
            ),
            (BuilderWorkVerb::PlantForest, &["plant_woods"][..]),
            (
                BuilderWorkVerb::ClearContamination,
                &["clear_contamination"][..],
            ),
            (BuilderWorkVerb::Repair, &["repair"][..]),
        ] {
            let mut order = Order {
                kind: "unit",
                subject: Some(*host),
                verb: Some(operation.wire().into()),
                pos: None,
            };
            let legacy_hold = refusals.withheld(&order, state.turn).is_some();
            let offset = axial_to_offset(unit.pos.0, unit.pos.1);
            order.pos = Some(offset);
            if legacy_hold
                || refusals.withheld(&order, state.turn).is_some()
                || state
                    .refused_builder_sites
                    .contains(&(*host, offset, operation))
            {
                blocked
                    .entry(*uid)
                    .or_default()
                    .entry((!legacy_hold).then_some(unit.pos))
                    .or_default()
                    .extend(names.iter().map(|name| Name::new(name)));
            }
        }
    }
    blocked
}

/// A queued copy must not bypass the planner's exact same-turn exclusion.
pub(super) fn is_current_denial(order: &Order, state: &StateSnapshot) -> bool {
    if order.kind != "unit" || state.refused_builder_sites.is_empty() {
        return false;
    }
    match (
        order.subject,
        order.pos,
        order.verb.as_deref().and_then(BuilderWorkVerb::from_wire),
    ) {
        (Some(unit), Some(pos), Some(verb)) => {
            state.refused_builder_sites.contains(&(unit, pos, verb))
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "builder_operation_refusals/tests.rs"]
mod tests;
