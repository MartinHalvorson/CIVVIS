//! What the planner inside the Steam mod does with refusals when it plans a turn before
//! that turn opens (`session/ahead.rs`). A file of its own, since `wasm-qualify.yml` replays
//! whole games for every change to a file with a branch for that planner.
#![cfg(any(test, target_arch = "wasm32"))]

use super::*;

impl HostMoveRefusals {
    /// Forget a production order of this turn that was withheld after all. Planned
    /// ahead of the turn, it asked a busy city to switch. By the time the turn
    /// opens that city can stand idle, and then the same order has to go out.
    pub(in super::super) fn keep_issued_production(&mut self, issued: &[IssuedOrder]) {
        self.same_turn_production_orders.retain(|city, lease| {
            issued.iter().any(|order| {
                order.kind == "produce"
                    && order.subject == Some(*city)
                    && order.verb.as_ref() == Some(&lease.verb)
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Replaying `civvis-t12-20261221T010720Z`, a plan made ahead of turn 12 wanted
    /// city 65536 to switch from its Slinger to a Settler. The order was withheld, the
    /// Slinger finished, and the later look at the turn left the city idle.
    #[test]
    fn a_withheld_early_order_leaves_the_city_free_when_its_build_is_done() {
        let settler = || {
            vec![Order {
                kind: "produce",
                subject: Some(65536),
                verb: Some("UNIT_SETTLER".to_string()),
                pos: None,
            }]
        };
        let sent = || {
            let mut sent = settler();
            let order = sent.remove(0);
            IssuedOrder {
                kind: order.kind.to_string(),
                subject: order.subject,
                verb: order.verb,
                pos: order.pos,
            }
        };
        for (issued, dropped) in [(vec![], 0), (vec![sent()], 1)] {
            let mut refusals = HostMoveRefusals::default();
            let mut ours = std::collections::BTreeMap::new();
            let mut state = civvis::mirror::StateSnapshot {
                turn: 12,
                ..Default::default()
            };
            refusals.suppress_same_turn_replays(&mut settler(), &state, &mut ours);
            refusals.keep_issued_production(&issued);
            (state.frame, state.planned_ahead) = (1, true);
            let mut later = settler();
            let held = refusals.suppress_same_turn_replays(&mut later, &state, &mut ours);
            assert_eq!((held, later.len()), (dropped, 1 - dropped));
        }
    }
}
