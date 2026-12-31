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
    let offers = if pid == MIRRORED_SEAT {
        g.route_offers_from(origin)
    } else {
        Vec::new()
    };
    let prefer_offers = offers
        .iter()
        .any(|&(dest, _)| g.can_establish_trade_route(pid, origin, dest));
    g.trade_route_destinations(pid, origin)
        .filter(move |&city| {
            !prefer_offers || offers.binary_search_by_key(&city, |&(dest, _)| dest).is_ok()
        })
        .map(|city| &g.cities[&city])
}

#[cfg(test)]
mod tests;
