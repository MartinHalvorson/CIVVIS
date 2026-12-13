//! Keep a city's worked improvement when the host offers an equal district site.

use super::*;

pub(super) fn retarget(
    ai: &civvis::ai::AdvancedAi,
    mirror: &mirror::LiveMirror,
    orders: &mut [Order],
) -> usize {
    let mut changed = 0;
    for order in orders {
        // Future queues may have different workers and different legal sites.
        if order.kind != "produce" {
            continue;
        }
        let district = match order.verb.as_deref() {
            Some("DISTRICT_CAMPUS") => civvis::name!("campus"),
            Some("DISTRICT_INDUSTRIAL_ZONE") => civvis::name!("industrial_zone"),
            _ => continue,
        };
        let (Some(host), Some((x, y))) = (order.subject, order.pos) else {
            continue;
        };
        let Some(&cid) = mirror.cid_of.get(&host) else {
            continue;
        };
        let from = civvis::hex::offset_to_axial(x, y);
        if let Some((q, r)) =
            ai.native_worked_improvement_site(&mirror.game, 0, cid, district, from)
        {
            order.pos = Some(civvis::hex::axial_to_offset(q, r));
            changed += 1;
        }
    }
    changed
}
