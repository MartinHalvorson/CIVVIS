//! The war and the peace that the planner's report asks for.
//!
//! Most orders are read from the actions the AI applied to its board. An offer
//! of peace that the modelled rival declines is never applied, so it is read
//! from the report, and the real rival answers it.

use super::*;
use civvis::ai::PlanReport;

/// Append the orders of the finished plan, and its line in the reply's note.
///
/// `major_seats` is how many civilizations the model seats
/// (`mirror::modeled_major_player_count`).
pub(super) fn append_planned_war_and_peace(
    plan: Option<&PlanReport>,
    war_from_plan: bool,
    state: &mirror::StateSnapshot,
    major_seats: usize,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) {
    let Some(report) = plan else {
        note_bits.push("plan=none".to_string());
        return;
    };
    note_bits.push(format!(
        "plan strategy={} victory={:?} target_player={:?} desired_cities={}",
        report.strategy, report.victory_target, report.target_player, report.desired_cities
    ));
    // ⚠⚠ RETRACTED AS A DEFAULT, AND THE REASON IS A LOST GAME.
    //
    // This used to declare war whenever CIVVIS's PLAN named a target, on the
    // reasoning that a plan rebuilt every turn never gets far enough to log a
    // `DeclareWar` of its own. But `plan_report().target_player` is who CIVVIS
    // would PREFER to fight, not "declare now" — CIVVIS's own gating had declined,
    // and overriding a decline is me making the decision, which is exactly what
    // this architecture exists to stop.
    //
    // Measured cost on run civvis-20260730T120107Z: three forced declarations
    // (t48, t144, t217) with an army of 2-6 units, the empire ground from 3 cities
    // to 2 to none, and the run ended on the DEFEAT screen at ~t220 with score 161
    // against 892. Being conquered on SETTLER is the strongest possible evidence
    // that the wars were not CIVVIS's idea.
    //
    // Kept behind `--war-from-plan` because it is the right diagnostic when plan
    // continuity is broken — but with the persistent mirror, CIVVIS should reach
    // its own declaration, and if it does not that is information, not a gap to fill.
    if war_from_plan && !orders.iter().any(|order| order.kind == "war") {
        let target = report
            .target_player
            .and_then(|seat| mirror::host_rival_for_seat(state, seat, major_seats))
            .filter(|rival| !rival.at_war);
        if let Some(rival) = target {
            orders.push(Order {
                kind: "war",
                subject: Some(rival.player as i64),
                verb: Some("DECLARE".to_string()),
                pos: None,
            });
            note_bits.push(format!("war_from_plan={}", rival.player));
        }
    }
    // ★ PEACE RIDES THE REPORT, NOT THE LOG — and unlike the retracted
    // war-from-plan above this is NOT the bridge upgrading a preference:
    // the planner DECIDED to offer (it journals "Offering peace" and
    // applies `ProposeDeal { peace: true }`). What declines is CIVVIS's
    // internal MODEL of the rival — winning, so the deal never reaches the
    // applied-action log — but on a mirrored game that answer belongs to
    // the real Civilization VI rival. Run civvis-20260801T221459Z: 106
    // offer decisions from t118, zero orders, the losing war unexitable.
    for seat in &report.peace_offers {
        let Some(rival) = mirror::host_rival_for_seat(state, *seat, major_seats) else {
            continue;
        };
        let subject = Some(rival.player as i64);
        let asked = orders
            .iter()
            .any(|order| order.kind == "peace" && order.subject == subject);
        if !rival.at_war || asked {
            continue;
        }
        let routed = report.peace_routed.contains(seat);
        let cap = peace_tribute_cap(state, routed);
        // `peace-asks-a-city`: `y` 1 asks the agent to add the rival's
        // nearest cedable town to the first ask.
        let ask_city = !routed && report.peace_asks_city.contains(seat);
        orders.push(Order {
            kind: "peace",
            subject,
            verb: Some("MAKE_PEACE".to_string()),
            pos: Some((cap, i32::from(ask_city))),
        });
        note_bits.push(format!("peace_from_plan={}", rival.player));
        if ask_city {
            note_bits.push(format!("peace_city_ask={}", rival.player));
        }
        if cap > 0 {
            note_bits.push(format!("peace_tribute_cap={cap}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Host player 4 is model seat 1, and at war with us; player 6 is seat 2.
    fn board() -> mirror::StateSnapshot {
        serde_json::from_str(
            r#"{"turn":120,"gold":400,"rivals":[
                {"player":4,"at_war":true},{"player":6,"at_war":false}]}"#,
        )
        .expect("a board with two rivals")
    }

    fn report() -> PlanReport {
        PlanReport {
            strategy: "expansion",
            victory_target: Some("science"),
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 8,
            assessed_turn: 120,
            peace_offers: Vec::new(),
            peace_routed: Vec::new(),
            peace_asks_city: Vec::new(),
            forces: Vec::new(),
        }
    }

    /// The orders and the note, without the note's first line, of `report`
    /// after a turn that had already asked for `orders`.
    fn after(
        report: &PlanReport,
        war_from_plan: bool,
        mut orders: Vec<Order>,
    ) -> (Vec<Order>, Vec<String>) {
        let mut note = Vec::new();
        append_planned_war_and_peace(
            Some(report),
            war_from_plan,
            &board(),
            3,
            &mut orders,
            &mut note,
        );
        assert!(note.remove(0).starts_with("plan strategy=expansion"));
        (orders, note)
    }

    #[test]
    fn a_plan_that_names_a_target_declares_war_only_when_told_to() {
        let mut plan = report();
        plan.target_player = Some(2);
        assert!(after(&plan, false, Vec::new()).0.is_empty());

        let (orders, note) = after(&plan, true, Vec::new());
        assert_eq!(orders.len(), 1);
        assert_eq!((orders[0].kind, orders[0].subject), ("war", Some(6)));
        assert_eq!(note, ["war_from_plan=6"]);
        assert_eq!(after(&plan, true, orders).0.len(), 1, "one war a turn");

        plan.target_player = Some(1);
        assert!(
            after(&plan, true, Vec::new()).0.is_empty(),
            "that war is already on"
        );
    }

    #[test]
    fn a_planned_peace_is_asked_of_the_rival_at_war_and_only_once() {
        let mut plan = report();
        plan.peace_offers = vec![1, 2];
        let (orders, note) = after(&plan, false, Vec::new());
        assert_eq!(orders.len(), 1, "seat 2 is not at war with us");
        assert_eq!((orders[0].kind, orders[0].subject), ("peace", Some(4)));
        assert_eq!(orders[0].pos, Some((0, 0)), "white peace");
        assert_eq!(note, ["peace_from_plan=4"]);
        assert_eq!(after(&plan, false, orders).0.len(), 1, "one ask a turn");
    }

    #[test]
    fn a_routed_plan_pays_and_a_strong_one_asks_for_a_city() {
        let mut plan = report();
        plan.peace_offers = vec![1];
        plan.peace_asks_city = vec![1];
        let (orders, note) = after(&plan, false, Vec::new());
        assert_eq!(orders[0].pos, Some((0, 1)));
        assert_eq!(note, ["peace_from_plan=4", "peace_city_ask=4"]);

        plan.peace_routed = vec![1];
        let (orders, note) = after(&plan, false, Vec::new());
        assert_eq!(orders[0].pos, Some((100, 0)), "a quarter of 400 Gold");
        assert_eq!(note, ["peace_from_plan=4", "peace_tribute_cap=100"]);
    }

    #[test]
    fn a_turn_without_a_plan_says_so() {
        let (mut orders, mut note) = (Vec::new(), Vec::new());
        append_planned_war_and_peace(None, true, &board(), 3, &mut orders, &mut note);
        assert!(orders.is_empty());
        assert_eq!(note, ["plan=none"]);
    }
}
