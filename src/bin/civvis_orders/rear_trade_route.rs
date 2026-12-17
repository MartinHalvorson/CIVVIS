//! Replaces a single fresh native Theater order with a short rear-city
//! Market or Lighthouse when Science needs its next trade slot.

use super::*;

pub(super) fn apply(
    ai: &civvis::ai::AdvancedAi,
    mirror: &mirror::LiveMirror,
    orders: &mut [Order],
    ours: &mut std::collections::BTreeMap<i64, String>,
) -> bool {
    let g = &mirror.game;
    if g.observed_trade_capacity.get(&0) != Some(&1)
        || orders.iter().any(|order| {
            matches!(
                order.kind,
                "produce" | "produce_next" | "purchase" | "purchase_faith"
            ) && matches!(
                order.verb.as_deref(),
                Some("BUILDING_MARKET" | "BUILDING_LIGHTHOUSE" | "BUILDING_GILDED_VAULT")
            )
        })
    {
        return false;
    }
    let theater = civ6_district_type(&g.civ_district_variant(0, "theater_square"));
    let is_theater =
        |order: &Order| order.kind == "produce" && order.verb.as_deref() == Some(theater.as_str());
    let proposals = orders.iter().filter_map(|order| {
        let host_city = order.subject?;
        let (x, y) = order.pos?;
        if !is_theater(order)
            || orders
                .iter()
                .filter(|other| other.kind == "produce" && other.subject == Some(host_city))
                .count()
                != 1
        {
            return None;
        }
        let cid = mirror.cid_of.get(&host_city).copied()?;
        Some((cid, civvis::hex::offset_to_axial(x, y)))
    });
    let route_leaving_now = orders
        .iter()
        .any(|order| order.kind == "unit" && order.verb.as_deref() == Some("TRADE_ROUTE"));
    let Some((cid, building)) =
        ai.native_wartime_second_trade_slot(g, 0, route_leaving_now, proposals)
    else {
        return false;
    };
    let Some(order) = orders.iter_mut().find(|order| {
        is_theater(order) && order.subject.and_then(|host| mirror.cid_of.get(&host)) == Some(&cid)
    }) else {
        return false;
    };
    let demand = civ6_building_type(&building);
    if let Some(host_city) = order.subject {
        ours.insert(host_city, demand.clone());
    }
    order.verb = Some(demand);
    order.pos = None;
    true
}
