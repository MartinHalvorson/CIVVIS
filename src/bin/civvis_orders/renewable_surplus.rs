//! Price a replenishing stockpile in an existing native sale.
//! No new offers, partners or items. The host still equalizes the deal and
//! checks the response against the exact items and the carried Gold floor.

use super::Order;
use civvis::{ai::BarterSpare, mirror::StateSnapshot};

const LOT: u32 = 10;
const MIN_STOCK: f64 = 25.0;
// A lot grows back in five turns at the observed rate. The bilateral
// planner asks every six. The reserve check below also accounts for
// committed units, upgrades and upkeep before counting spare stock.
const MIN_INCOME: f64 = 2.0;
const BOOK_FLOOR: i32 = 200;
// Keep at least four Gold per turn by the bridge's 25x valuation. Live
// 064031Z t60 kept 25 Iron and refused six per turn for ten. Still 25 at t65.
const SURPLUS_FLOOR: i32 = 100;

pub(super) fn price_sale(
    state: &StateSnapshot,
    spares: &[BarterSpare],
    orders: &mut [Order],
    capacity: impl Fn() -> f64,
) -> Option<&'static str> {
    if spares.is_empty()
        || state.turn > 120
        || state.seat.speed != "GAMESPEED_ONLINE"
        || state.deals.is_some()
        || state.rivals.iter().any(|r| r.at_war)
    {
        return None;
    }
    let (index, resource) = orders.iter().enumerate().find_map(|(i, order)| {
        if order.kind != "sell" || order.pos != Some((BOOK_FLOOR, 0)) {
            return None;
        }
        match order.verb.as_deref()? {
            "RESOURCE_HORSES=10" => Some((i, "RESOURCE_HORSES")),
            "RESOURCE_IRON=10" => Some((i, "RESOURCE_IRON")),
            _ => None,
        }
    })?;
    let buyer = usize::try_from(orders[index].subject?).ok()?;
    let rival = state.rivals.iter().find(|r| r.player == buyer)?;
    if orders.iter().enumerate().any(|(i, order)| {
        order.kind == "war"
            || (i != index
                && matches!(order.kind, "buy" | "sell")
                && order.verb.as_deref().is_some_and(|v| v.contains(resource)))
    }) {
        return None;
    }
    let stock = *state.strategic_resources.as_ref()?.get(resource)?;
    let income = *state.strategic_resource_income.as_ref()?.get(resource)?;
    if !stock.is_finite()
        || stock < MIN_STOCK
        || !income.is_finite()
        || income < MIN_INCOME
        || !spares
            .iter()
            .any(|s| !s.luxury && s.resource == resource && s.amount >= LOT)
    {
        return None;
    }
    let floor = match rival.diplomatic_state.as_deref()? {
        "DIPLO_STATE_DECLARED_FRIEND" | "DIPLO_STATE_ALLIED" => SURPLUS_FLOOR,
        "DIPLO_STATE_FRIENDLY" | "DIPLO_STATE_NEUTRAL"
            if state.seat.players > 2 && stock == capacity() =>
        {
            // At capacity next turn's income otherwise goes to waste.
            // Value at most that one turn, keeping at least three quarters
            // of the usual price. On 20261214T175201Z t78, ten Iron drew
            // 150 Gold with 25 in store and four more due each turn.
            let replaced = (income / f64::from(LOT)).min(0.25);
            (f64::from(BOOK_FLOOR) * (1.0 - replaced)).ceil() as i32
        }
        _ => return None,
    };
    orders[index].pos = Some((floor, 0));
    Some(resource)
}

#[cfg(test)]
#[path = "renewable_surplus/tests.rs"]
mod tests;
