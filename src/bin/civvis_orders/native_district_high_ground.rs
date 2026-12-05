//! Honor equally productive dry native district sites before orders go to the host.

use super::*;

pub(super) fn retarget(
    ai: &civvis::ai::AdvancedAi,
    mirror: &mirror::LiveMirror,
    orders: &mut [Order],
) -> usize {
    let g = &mirror.game;
    let mut variants = None;
    let mut changed = 0;
    for order in orders {
        if !matches!(order.kind, "produce" | "produce_next") {
            continue;
        }
        let (Some(native_city), Some((x, y)), Some(verb)) =
            (order.subject, order.pos, order.verb.as_deref())
        else {
            continue;
        };
        if !verb.starts_with("DISTRICT_") {
            continue;
        }
        let district_types = variants.get_or_insert_with(|| {
            ["holy_site", "theater_square", "industrial_zone"].map(|family| {
                let district = g.civ_district_variant(0, family);
                (civ6_district_type(&district), district)
            })
        });
        let Some((_, district)) = district_types.iter().find(|(v, _)| v == verb) else {
            continue;
        };
        let Some(cid) = mirror.cid_of.get(&native_city).copied() else {
            continue;
        };
        let proposed = civvis::hex::offset_to_axial(x, y);
        if let Some((q, r)) =
            ai.native_district_high_ground_position(g, 0, cid, *district, proposed)
        {
            order.pos = Some(civvis::hex::axial_to_offset(q, r));
            changed += 1;
        }
    }
    changed
}
