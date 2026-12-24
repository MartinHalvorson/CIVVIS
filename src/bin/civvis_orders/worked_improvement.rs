//! Keep a city's worked improvement when the host offers an equal district site.

use super::*;

pub(super) fn retarget(
    ai: &civvis::ai::AdvancedAi,
    mirror: &mirror::LiveMirror,
    refusals: &HostOrderRefusals,
    turn: u32,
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
        let Some(site) = ai.native_worked_improvement_site(&mirror.game, 0, cid, district, from)
        else {
            continue;
        };
        // Xi'an (060847Z, turn 146) had a tied Campus offer on its only
        // legal Aqueduct plot. Keep the other districts' last options open.
        let Some(offers) = mirror.game.host_district_plots.get(&cid) else {
            continue;
        };
        if offers
            .values()
            .any(|sites| sites.len() == 1 && sites.contains(&site))
        {
            continue;
        }
        let target = civvis::hex::axial_to_offset(site.0, site.1);
        changed += usize::from(select_site_for_filter(order, target, refusals, turn));
    }
    changed
}

// Refusals are keyed by plot. Leave an already withheld source alone.
// If the better plot is on cooldown, the normal outbound filter must
// withhold it too. Falling back to the mill there would buy another three
// retries at the same district (Jenne, 051152Z, turns 158–161).
fn select_site_for_filter(
    order: &mut Order,
    target: (i32, i32),
    refusals: &HostOrderRefusals,
    turn: u32,
) -> bool {
    if refusals.withheld(order, turn).is_some() {
        return false;
    }
    order.pos = Some(target);
    refusals.withheld(order, turn).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worked_improvement_tie_respects_both_plot_cooldowns() {
        let from = (3, 4);
        let to = (4, 4);
        for blocked in [from, to] {
            let mut order = Order {
                kind: "produce",
                subject: Some(9),
                verb: Some("DISTRICT_CAMPUS".to_string()),
                pos: Some(from),
            };
            let mut refusals = HostOrderRefusals::default();
            refusals.seen.insert(
                (
                    order.kind.to_string(),
                    order.verb.clone(),
                    order.subject,
                    Some(blocked),
                ),
                RefusalRecord {
                    strikes: 3,
                    reason: "refused".to_string(),
                    until: Some(80),
                },
            );
            assert!(!select_site_for_filter(&mut order, to, &refusals, 75));
            let state = mirror::StateSnapshot {
                turn: 75,
                ..Default::default()
            };
            let (allowed, withheld) = withhold_refused_orders(vec![order], &state, &mut refusals);
            assert!(allowed.is_empty());
            assert_eq!(withheld.len(), 1);
        }
    }
}
