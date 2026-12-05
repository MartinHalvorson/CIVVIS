//! Keep planned Builder work attached to its plot when host walks are held or shortened.

use std::collections::{BTreeMap, BTreeSet};

use civvis::{hex::axial_to_offset, mirror::StateSnapshot, Pos};

use super::Order;

#[derive(Default)]
pub(super) struct BoundSites(BTreeMap<(i64, (i32, i32)), BTreeSet<String>>);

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
                "REPAIR" | "REMOVE_FEATURE" | "HARVEST_RESOURCE" | "PLANT_FOREST"
            ))
        {
            return;
        }
        let target = axial_to_offset(site.0, site.1);
        order.pos = Some(target);
        self.0
            .entry((actor, target))
            .or_default()
            .insert(verb.to_string());
    }

    /// Run after the last path rewrite. If its walk was coalesced, held, cut
    /// short, or removed, a work order cannot quietly fall back to the plot
    /// the host Builder still occupies. Keep walks that really lead to work.
    pub(super) fn defer_unreached(&self, orders: &mut Vec<Order>, state: &StateSnapshot) -> usize {
        if self.0.is_empty() {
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
                    .0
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
}
