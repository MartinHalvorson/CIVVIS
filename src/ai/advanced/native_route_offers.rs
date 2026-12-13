//! Prefer routes the host offers from this Trader's city.
//!
//! At Viseu on turns 72–77 of 062517Z, the Trader kept trying destinations
//! in geometric range that the host refused. Three domestic routes each
//! offered one Food and one Production on turn 72.
//!
//! The control mod asks CanStartRoute for each pair and reports up to the
//! twelve highest-yielding destinations at each origin. Presence is positive
//! evidence. Absence can also mean a truncated list or a missing yield quote.

use crate::game::{City, Game, MIRRORED_SEAT};

/// Keep both the Culture claim and ordinary valuation on the same choices.
/// The host menu predates this plan. A route assigned to another Trader in
/// the meantime, a refusal, or an embargo can invalidate a quoted pair.
pub(super) fn destinations(g: &Game, pid: usize, origin: u32) -> impl Iterator<Item = &City> {
    let offers = &g.observed_route_options;
    let prefer_offers = pid == MIRRORED_SEAT
        && !offers.is_empty()
        && offers
            .range((origin, 0)..=(origin, u32::MAX))
            .any(|(&(_, dest), _)| g.can_establish_trade_route(pid, origin, dest));
    g.cities.values().filter(move |city| {
        (!prefer_offers || offers.contains_key(&(origin, city.id)))
            && g.can_establish_trade_route(pid, origin, city.id)
    })
}

#[cfg(test)]
mod tests;
