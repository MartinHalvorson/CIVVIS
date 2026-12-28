//! Keep in-place operations on their chosen plots when host walks are held or shortened.

use std::collections::{BTreeMap, BTreeSet};

use civvis::{game::Game, hex::axial_to_offset, mirror::StateSnapshot, Pos};

use super::Order;

#[derive(Default)]
pub(super) struct BoundSites {
    plots: BTreeMap<(i64, (i32, i32)), BTreeSet<String>>,
    spreads: BTreeMap<i64, Vec<(i32, i32)>>,
}

impl BoundSites {
    pub(super) fn bind(&mut self, order: &mut Order, site: Pos) {
        if order.kind != "unit" || order.pos.is_some() {
            return;
        }
        let (Some(actor), Some(verb)) = (order.subject, order.verb.as_deref()) else {
            return;
        };
        if !(verb.starts_with("IMPROVE:")
            || matches!(
                verb,
                "REPAIR"
                    | "REMOVE_FEATURE"
                    | "HARVEST_RESOURCE"
                    | "PLANT_FOREST"
                    | "CLEAR_CONTAMINATION"
                    | "EXCAVATE"
                    | "DESIGNATE_PARK"
                    | "TOURISM_BOMB"
            ))
        {
            return;
        }
        let target = axial_to_offset(site.0, site.1);
        order.pos = Some(target);
        self.plots
            .entry((actor, target))
            .or_default()
            .insert(verb.to_string());
    }

    /// A spread names no city in the host order. On turns 133 and 134
    /// a unit meant for Thăng Long lost a charge at Quy Nhơn each time
    /// its walk was held. Other walks stop early but still reach the
    /// right city. Keep every such landing, including the center.
    pub(super) fn bind_spread(&mut self, actor: i64, intended: Pos, game: &Game) {
        let city = |at| {
            game.city_at(at).or_else(|| {
                let mut nearby = game.nbrs(at).into_iter().filter_map(|p| game.city_at(p));
                let first = nearby.next()?;
                nearby.next().is_none().then_some(first)
            })
        };
        let Some(target) = city(intended) else {
            return;
        };
        let center = game.cities[&target].pos;
        let sites = std::iter::once(center)
            .chain(game.nbrs(center))
            .filter(|&pos| city(pos) == Some(target))
            .map(|(x, y)| axial_to_offset(x, y))
            .collect();
        self.spreads.insert(actor, sites);
    }

    /// Run after the last path rewrite. If its walk was coalesced, held, cut
    /// short, or removed, the operation cannot quietly fall back to the plot
    /// the unit still occupies. Keep walks that really lead to work.
    pub(super) fn defer_unreached(&self, orders: &mut Vec<Order>, state: &StateSnapshot) -> usize {
        if self.plots.is_empty() && self.spreads.is_empty() {
            return 0;
        }
        let mut expected: BTreeMap<_, _> = state
            .units
            .iter()
            .map(|unit| (unit.id, (unit.x, unit.y)))
            .collect();
        let before = orders.len();
        orders.retain(|order| {
            if order.kind != "unit" {
                return true;
            }
            if let (Some(actor), Some("SPREAD_RELIGION")) = (order.subject, order.verb.as_deref()) {
                return self
                    .spreads
                    .get(&actor)
                    .is_none_or(|sites| expected.get(&actor).is_some_and(|p| sites.contains(p)));
            }
            let (Some(actor), Some(pos), Some(verb)) = (order.subject, order.pos, &order.verb)
            else {
                return true;
            };
            if verb == "MOVE_TO" {
                expected.insert(actor, pos);
                return true;
            }
            expected.get(&actor) == Some(&pos)
                || !self
                    .plots
                    .get(&(actor, pos))
                    .is_some_and(|verbs| verbs.contains(verb.as_str()))
        });
        before - orders.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::hex::offset_to_axial;
    use civvis::mirror::StateUnit;

    const BUILDER: i64 = 5308446;

    fn order(verb: &str, pos: Option<(i32, i32)>) -> Order {
        Order {
            kind: "unit",
            subject: Some(BUILDER),
            verb: Some(verb.into()),
            pos,
        }
    }

    fn observed() -> StateSnapshot {
        let (_, mut state) = super::super::tests::local_barbarian_defense_board();
        state.units = vec![StateUnit {
            id: BUILDER,
            x: 15,
            y: 9,
            ..StateUnit::default()
        }];
        state
    }

    #[test]
    fn a_cut_back_builder_walk_does_not_rebuild_the_crab_boats() {
        // Native Genghis t117: the Builder stands on already improved crabs
        // and the next order intended to improve a different coastal plot.
        let mut bound = BoundSites::default();
        let mut work = order("IMPROVE:IMPROVEMENT_FISHING_BOATS", None);
        bound.bind(&mut work, offset_to_axial(17, 4));
        assert_eq!(work.pos, Some((17, 4)));
        let at_target = || order("IMPROVE:IMPROVEMENT_FISHING_BOATS", Some((17, 4)));
        let mut orders = vec![order("MOVE_TO", Some((15, 8))), at_target()];
        assert_eq!(bound.defer_unreached(&mut orders, &observed()), 1);
        assert_eq!(orders[0].pos, Some((15, 8)));
        assert_eq!(orders.len(), 1);

        let mut no_walk = vec![at_target()];
        assert_eq!(bound.defer_unreached(&mut no_walk, &observed()), 1);
        let mut real_walk = vec![order("MOVE_TO", Some((17, 4))), work];
        assert_eq!(bound.defer_unreached(&mut real_walk, &observed()), 0);
        assert_eq!(real_walk.len(), 2);
    }

    #[test]
    fn only_the_units_own_walk_can_deliver_a_culture_operation() {
        // civvis-t11-20261211T003041Z t172. With the walk to the Campus
        // removed, four replans tried to play on a plantation at (57,20).
        let band = 6881293;
        let mut state = observed();
        state.units[0].id = band;
        state.units[0].x = 57;
        state.units[0].y = 20;
        for verb in ["TOURISM_BOMB", "EXCAVATE", "DESIGNATE_PARK"] {
            let mut bound = BoundSites::default();
            let band_order = |verb, pos| {
                let mut row = order(verb, pos);
                row.subject = Some(band);
                row
            };
            let mut row = band_order(verb, None);
            bound.bind(&mut row, offset_to_axial(59, 22));
            let site = Some((59, 22));
            assert_eq!(row.pos, site);
            assert_eq!(bound.defer_unreached(&mut vec![row], &state), 1);
            let mut wrong_walk = vec![order("MOVE_TO", site), band_order(verb, site)];
            assert_eq!(bound.defer_unreached(&mut wrong_walk, &state), 1);
            assert_eq!(wrong_walk.len(), 1);
            let mut right_walk = vec![band_order("MOVE_TO", site), band_order(verb, site)];
            assert_eq!(bound.defer_unreached(&mut right_walk, &state), 0);
            let mut here = band_order(verb, None);
            bound.bind(&mut here, offset_to_axial(57, 20));
            assert_eq!(bound.defer_unreached(&mut vec![here], &state), 0);
        }
    }

    #[test]
    fn current_plot_work_and_adjacent_ski_construction_are_untouched() {
        let mut bound = BoundSites::default();
        let mut work = order("REPAIR", None);
        bound.bind(&mut work, offset_to_axial(15, 9));
        let ski = order("IMPROVE:IMPROVEMENT_SKI_RESORT", Some((16, 9)));
        let mut both = vec![work, ski];
        assert_eq!(bound.defer_unreached(&mut both, &observed()), 0);
        assert_eq!(both[0].pos, Some((15, 9)));
        assert_eq!(both[1].pos, Some((16, 9)));
    }

    #[test]
    fn a_builder_cannot_get_credit_for_the_boats_it_left_behind() {
        use super::super::{IssuedOrder, Later, Readback, Verdict};
        use civvis::mirror::{Snapshot, TilesChunk};
        use serde_json::json;
        let mut before = observed();
        before.turn = 192;
        before.units[0].kind = "UNIT_BUILDER".into();
        before.units[0].build_charges = Some(1);
        let mut after = before.clone();
        after.turn += 1;
        after.units[0].x = 14;
        after.units[0].y = 8;
        let boats = "IMPROVEMENT_FISHING_BOATS";
        let work = IssuedOrder {
            kind: "unit".into(),
            subject: Some(BUILDER),
            verb: Some(format!("IMPROVE:{boats}")),
            pos: Some((15, 6)),
        };
        let check = |observed_turn, at_start, at_target, events: &[serde_json::Value]| {
            let tiles = Snapshot::from_chunks(&[TilesChunk {
                turn: observed_turn,
                width: 30,
                height: 20,
                chunk: 1,
                plots: serde_json::from_value(json!([
                    {"x":15,"y":9,"im":at_start,"w":true},
                    {"x":15,"y":6,"im":at_target,"w":true}
                ]))
                .unwrap(),
            }]);
            Readback {
                before: &before,
                after: &after,
                order: &work,
                turn: 192,
                evidence: events,
                tiles: &tiles,
                later: Later {
                    same_turn_orders: std::slice::from_ref(&work),
                    ..Default::default()
                },
            }
            .verdict()
        };
        let failed = Verdict::failed("no_improvement");
        let built = |y, im: &str| json!({"kind":"improved","turn":192,"x":15,"y":y,"im":im});
        assert_eq!(check(192, Some(boats), None, &[]), failed);
        assert_eq!(
            check(192, None, Some(boats), &[]),
            failed,
            "a cached target is not new evidence"
        );
        assert_eq!(check(193, None, Some(boats), &[]), Verdict::Verified);
        assert_eq!(
            check(192, None, None, &[built(6, boats)]),
            Verdict::Verified
        );
        assert_eq!(
            check(
                192,
                None,
                None,
                &[built(9, boats), built(6, "IMPROVEMENT_FARM")]
            ),
            failed
        );
        let cleared = |y| json!({"kind":"improvement_replacement_started","turn":192,"unit":BUILDER,"want":boats,"x":15,"y":y,"previous":"IMPROVEMENT_FARM"});
        assert_eq!(check(192, None, None, &[cleared(9)]), failed);
        assert_eq!(check(192, None, None, &[cleared(6)]), Verdict::Verified);
    }

    #[test]
    fn a_dropped_walk_does_not_strike_the_untried_job_out() {
        use super::super::{
            ledger_evidence_and_states, settle_pending_orders, HostOrderRefusals, IssuedOrder,
            PendingOrders, ReceiptNeeds,
        };
        use civvis::mirror::Snapshot;
        use serde_json::json;
        let mut before = observed();
        before.turn = 192;
        before.frame = 0;
        before.seat.order_queue = true;
        before.units[0].kind = "UNIT_BUILDER".into();
        before.units[0].build_charges = Some(1);
        let mut after = before.clone();
        after.turn += 1;
        after.units[0].x = 14;
        after.units[0].y = 8;
        let verb = "IMPROVE:IMPROVEMENT_FISHING_BOATS";
        let work = IssuedOrder {
            kind: "unit".into(),
            subject: Some(BUILDER),
            verb: Some(verb.into()),
            pos: Some((15, 6)),
        };
        let tmp =
            std::env::temp_dir().join(format!("civvis-dropped-work-{}.jsonl", std::process::id()));
        let judge = |event: serde_json::Value, orders| {
            std::fs::write(&tmp, format!("{event}\n")).unwrap();
            let mut pending = vec![PendingOrders {
                turn: 192,
                frame: 0,
                before: before.clone(),
                orders,
            }];
            let rows = settle_pending_orders(
                &mut pending,
                &tmp,
                &after,
                &Snapshot::from_chunks(&[]),
                &mut HostOrderRefusals::default(),
            );
            assert!(pending.is_empty());
            let ack = rows.last().unwrap();
            assert_eq!(ack.kind, "turn_verified");
            ack.verb.clone().unwrap()
        };
        let check = |event| judge(event, vec![work.clone()]);
        let event = json!({"kind":"queue_follow_up_unlanded","unit":BUILDER,"turn":192,"want":[15,6],"at":[14,8],"next_verb":verb});
        assert!(check(event.clone()).contains("verified=0 failed=0 unverifiable=1"));
        assert!(
            ledger_evidence_and_states(&tmp, &[192], ReceiptNeeds::default())
                .0
                .is_empty()
        );
        for (key, value) in [
            ("want", json!([15, 9])),
            ("unit", json!(BUILDER + 1)),
            ("turn", json!(191)),
            ("next_verb", json!("IMPROVE:IMPROVEMENT_MINE")),
        ] {
            let mut other = event.clone();
            other[key] = value;
            assert!(check(other).contains("failed=1"));
        }
        // Turn 124, a Pike and Shot one turn from the planned Farm.
        let held = json!({"kind":"order_refused","ctx":"agent","unit":BUILDER,"unit_kind":"UNIT_BUILDER",
            "turn":192,"issued_frame":0,"verb":"MOVE_TO","why":"builder_barbarian_capture_hold","issued_want":[15,6]});
        let walk = IssuedOrder {
            verb: Some("MOVE_TO".into()),
            ..work.clone()
        };
        let follow = |event| judge(event, vec![walk.clone(), work.clone()]);
        assert!(follow(held.clone()).contains("unverifiable=1"));
        assert!(check(held.clone()).contains("failed=1"));
        for (key, value) in [
            ("issued_frame", json!(1)),
            ("issued_want", json!([14, 8])),
            ("why", json!("other")),
        ] {
            let mut other = held.clone();
            other[key] = value;
            assert!(follow(other).contains("unverifiable=0"));
        }
        assert!(judge(event, vec![work.clone(), work.clone()]).contains("unverifiable=0"));
        std::fs::remove_file(tmp).unwrap();
    }
}
