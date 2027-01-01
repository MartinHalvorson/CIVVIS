//! A city that finished its old job can start a build it would not switch to.
//!
//! Mediolanum kept a Settler through three requests for a Spaceport. On turn
//! 191 the Settler was gone and the city offered that Spaceport at (55, 14).
//! The replacement cooldown still silenced the city's only production order.

use super::Order;
use civvis::mirror::StateSnapshot;

/// A fresh opening menu can confirm a start. Replans can carry a menu
/// from an earlier frame. Keep the ledger intact for those frames and
/// let a verified start clear the old cooldown.
pub(super) fn can_start(order: &Order, state: &StateSnapshot, reason: &str) -> bool {
    if order.kind != "produce" || !state.shows_the_opening() {
        return false;
    }
    let (Some(id), Some(item), Some(previous)) = (
        order.subject,
        order.verb.as_deref(),
        reason.strip_prefix("producing="),
    ) else {
        return false;
    };
    if previous.is_empty()
        || previous == "nothing"
        || previous == item
        || state
            .refused_production
            .get(&id)
            .is_some_and(|items| items.contains(item))
    {
        return false;
    }
    let Some(city) = super::own_city(state, id) else {
        return false;
    };
    city.producing_hash == Some(0)
        && city.producing.is_none()
        && city.buildable.iter().flatten().any(|row| {
            // A Corps or Army row can share the base unit's type.
            row.t == item
                && row.f.unwrap_or(0) == 0
                && match (order.pos, row.s.as_deref()) {
                    (None, None) => true,
                    (Some(pos), Some(sites)) => sites.iter().any(|site| (site.x, site.y) == pos),
                    _ => false,
                }
        })
}
