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
    offered_or_all(g, pid, origin, g.trade_route_destinations(pid, origin))
        .map(|city| &g.cities[&city])
}

/// A quoted pair already passes the range test. Asking for every route
/// before filtering to these pairs can trace a path across the whole map
/// for a destination we will discard. The menu and the city roster both
/// visit destinations in increasing city ID order.
fn offered_or_all<'a>(
    g: &'a Game,
    pid: usize,
    origin: u32,
    mut all: impl Iterator<Item = u32> + 'a,
) -> impl Iterator<Item = u32> + 'a {
    let offers = &g.observed_route_options;
    let mut current = offers
        .range((origin, 0)..=(origin, u32::MAX))
        .filter_map(move |(&(_, dest), _)| {
            g.can_establish_trade_route(pid, origin, dest)
                .then_some(dest)
        })
        .peekable();
    let use_menu = pid == MIRRORED_SEAT && !offers.is_empty() && current.peek().is_some();
    std::iter::from_fn(move || if use_menu { current.next() } else { all.next() })
}

#[cfg(test)]
mod tests;
