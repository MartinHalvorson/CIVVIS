//! A housing-bound city can sometimes finish a Granary, Settler or walls one
//! turn sooner without running out of Food. Ask the native governor only
//! when a real worker and a free plot make that schedule possible.

use civvis::{hex, mirror};

/// Match the queue checked again by `CivvisProductionFocus.finishBuild`.
pub(super) const BUILDS: [&str; 5] = [
    "UNIT_SETTLER",
    "BUILDING_GRANARY",
    "BUILDING_WALLS",
    "BUILDING_CASTLE",
    "BUILDING_STAR_FORT",
];

pub(super) fn can_finish_sooner(
    snapshot: &mirror::Snapshot,
    state: &mirror::StateSnapshot,
    city: &mirror::StateCity,
) -> bool {
    if !city
        .producing
        .as_deref()
        .is_some_and(|head| BUILDS.contains(&head))
        || !city.food_surplus.is_finite()
        || city.food_surplus < 3.0
        || !city.growth_turns.is_finite()
        || city.growth_turns <= 1.0
        || state.seat.local_player < 0
    {
        return false;
    }
    let turns = city.production_turns;
    let rate = city.production;
    let left = city.production_cost - city.production_progress;
    // The host may apply a modifier or report a stale queue. Use the plain
    // rate only if it already explains the displayed completion turn.
    if !turns.is_finite()
        || turns <= 1.0
        || turns.fract() != 0.0
        || !rate.is_finite()
        || rate <= 0.0
        || city.production_progress < 0.0
        || !left.is_finite()
        || left <= (turns - 1.0) * rate
        || left > turns * rate
    {
        return false;
    }
    let Some(worked) = city.worked.as_ref() else {
        return false;
    };
    let center = hex::offset_to_axial(city.x, city.y);
    hex::disk(center, 3).into_iter().any(|(q, r)| {
        let pos = hex::axial_to_offset(q, r);
        let Some(plot) = snapshot.plot_observed_since(pos, state.turn) else {
            return false;
        };
        if pos == (city.x, city.y)
            || plot.o != state.seat.local_player
            || plot.oc != Some(city.id)
            || !plot.vis
            || plot.i
            || plot.p
            || plot.d.is_some()
            || plot.wo.is_some()
            || plot.flooded == Some(true)
            || plot.submerged == Some(true)
            || state.cities.iter().any(|other| {
                other
                    .worked
                    .as_ref()
                    .is_some_and(|plots| plots.iter().any(|p| (p.x, p.y) == pos))
            })
        {
            return false;
        }
        let Some(new) = plot.host_yields() else {
            return false;
        };
        // The city centre works for free. Price both yields of the very
        // same citizen and keep at least one Food in reserve after the swap.
        new.food >= 0.0
            && worked.iter().any(|p| {
                (p.x, p.y) != (city.x, city.y)
                    && p.yields.as_ref().is_some_and(|old| {
                        let gain = new.production - old.production;
                        old.production >= 0.0
                            && old.food >= 0.0
                            && gain >= 1.0
                            && city.food_surplus + new.food - old.food >= 1.0
                            && (turns - 1.0) * (rate + gain) >= left
                    })
            })
    })
}
