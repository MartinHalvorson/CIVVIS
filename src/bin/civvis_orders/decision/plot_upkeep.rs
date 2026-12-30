//! Single Player checks the treasury again before it buys land. On an
//! Information Era start a second 150 Gold plot left 16 against 20.6 in
//! upkeep. The controller refused it, but the plan already owned the tile.

use super::{Game, StateSnapshot};
use civvis::game::HostPlotPurchaseEntry;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Narrow only the private planning copy of the host's price list. Preserve
/// an empty list for a city whose last quote is gone, or the simulator
/// will offer its own plots. The controller still checks the exact price
/// and balance after any preceding orders, including a change of policy.
pub(super) fn reserve(plan: &mut Game, state: &StateSnapshot) {
    let Some(net) = state.gold_per_turn.filter(|n| n.is_finite() && *n < 0.0) else {
        return;
    };
    if state.gold < 0 {
        return;
    }
    // The host rounds down the treasury for export. Leave marginal calls
    // to the controller. A plot beyond today's balance already fails the
    // purchase test and may still be useful for a future district plan.
    let balance = state.gold as f64;
    let refused = |q: &HostPlotPurchaseEntry| {
        q.gold > 0.0 && q.gold <= balance && balance - q.gold + net < -1.0
    };
    if !plan.host_plot_purchases.values().flatten().any(refused) {
        return;
    }

    for quotes in Arc::make_mut(&mut plan.host_plot_purchases).values_mut() {
        // Two prices for one plot are ambiguous. Removing only the higher
        // quote would turn the other into an apparent permission to buy.
        let closed: BTreeSet<_> = quotes
            .iter()
            .filter(|q| refused(q))
            .map(|q| q.pos)
            .collect();
        if !closed.is_empty() {
            quotes.retain(|q| !closed.contains(&q.pos));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(pos: (i32, i32), gold: f64) -> HostPlotPurchaseEntry {
        HostPlotPurchaseEntry {
            pos,
            gold,
            can_have_acropolis: None,
        }
    }

    #[test]
    fn second_plot_leaves_too_little_for_upkeep() {
        let mut board = Game::new(2, 12, 12, 1, 50, 0);
        let menu = Arc::make_mut(&mut board.host_plot_purchases);
        menu.insert(1, vec![quote((1, 2), 150.0)]);
        let safe = vec![
            quote((3, 2), 100.0),
            quote((3, 3), 0.0),
            quote((3, 4), 200.0),
        ];
        let mut other = safe.clone();
        other.extend([quote((2, 2), 100.0), quote((2, 2), 150.0)]);
        menu.insert(2, other);
        let mut plan = board.clone_for_live_orders();
        let state = StateSnapshot {
            gold: 166,
            gold_per_turn: Some(-20.6016),
            ..StateSnapshot::default()
        };
        reserve(&mut plan, &state);
        assert!(plan.host_plot_purchases[&1].is_empty());
        assert_eq!(plan.host_plot_purchases[&2], safe);
        assert_eq!(board.host_plot_purchases[&1].len(), 1);
        assert_eq!(board.host_plot_purchases[&2].len(), 5);
    }

    #[test]
    fn leave_missing_and_fractional_readings_to_the_controller() {
        let mut plan = Game::new(2, 12, 12, 1, 50, 0);
        Arc::make_mut(&mut plan.host_plot_purchases).insert(1, vec![quote((1, 2), 150.0)]);
        let original = Arc::clone(&plan.host_plot_purchases);
        for (gold, net) in [
            (166, Some(-16.6)),
            (166, Some(-16.0)),
            (316, Some(-33.0)),
            (166, Some(1.0)),
            (166, Some(f64::NEG_INFINITY)),
            (166, None),
            (-1, Some(-20.6)),
        ] {
            let state = StateSnapshot {
                gold,
                gold_per_turn: net,
                ..StateSnapshot::default()
            };
            reserve(&mut plan, &state);
            assert!(Arc::ptr_eq(&plan.host_plot_purchases, &original));
        }
    }
}
