//! Give a new Wonder a dry plot its city can spare, before orders go to the host.

use super::*;

pub(super) fn retarget(
    ai: &civvis::ai::AdvancedAi,
    mirror: &mirror::LiveMirror,
    orders: &mut [Order],
) -> usize {
    let g = &mirror.game;
    let builds = |order: &Order| matches!(order.kind, "produce" | "produce_next");
    let mut changed = 0;
    for index in 0..orders.len() {
        let order = &orders[index];
        // Of the buildings only a Wonder is ordered onto a tile.
        let (true, Some(native_city), Some((x, y)), Some(verb)) = (
            builds(order),
            order.subject,
            order.pos,
            order.verb.as_deref(),
        ) else {
            continue;
        };
        if !verb.starts_with("BUILDING_") {
            continue;
        }
        let Some(wonder) = g
            .rules
            .wonders
            .keys()
            .copied()
            .find(|wonder| civ6_building_type(wonder) == verb)
        else {
            continue;
        };
        let Some(cid) = mirror.cid_of.get(&native_city).copied() else {
            continue;
        };
        let taken: Vec<civvis::Pos> = orders
            .iter()
            .enumerate()
            .filter(|(other, order)| *other != index && builds(order))
            .filter_map(|(_, order)| order.pos)
            .map(|(x, y)| civvis::hex::offset_to_axial(x, y))
            .collect();
        let proposed = civvis::hex::offset_to_axial(x, y);
        if let Some((q, r)) = ai.wonder_ground_position(g, 0, cid, wonder, proposed, &taken) {
            orders[index].pos = Some(civvis::hex::axial_to_offset(q, r));
            changed += 1;
        }
    }
    changed
}
