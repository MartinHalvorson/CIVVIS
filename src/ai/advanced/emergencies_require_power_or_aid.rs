//! `emergencies-require-power-or-aid`: stops outgunned or near-victory
//! peaceful seats from voting into suicidal war emergencies or spending 30
//! Diplomatic Favor to call war Special Sessions (which also defer the next
//! regular World Congress session).
//!
//! **Why.** Stock `diplomacy.rs::request_choice` supports every war emergency
//! whenever `proposal.kind == "city_state"`, `strategy == Diplomacy`,
//! `grievance >= 25`, or `my_power * 1.75 + 20 >= target_power` — and
//! `call_special_session` spends 30 Favor to summon a Special Session for
//! every request it supports. Against stronger rivals this triggers three
//! self-inflicted losses at once: burning 30 Favor, deferring the regular
//! World Congress that delivers Diplomatic Victory Points, and forcing an
//! outgunned peaceful seat into a 30-turn war that breaks Open Borders, Trade
//! Routes, and Alliances.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). Always keeps
//! `"A:support"` for Aid Requests (+2 DVP) and non-war Religious Emergencies.
//! For war emergencies (`emergency_is_a_war`), requires:
//! - Not in `GrandStrategy::Recovery`,
//! - True military parity (`my_power * 1.15 + 20 >= target_power`), or an
//!   imminent match-point victory threat (`threat >= 85` with `1.5x` floor),
//! - Peaceful seats close to Diplomatic Victory (`dvp >= 12`) decline
//!   non-match-point war emergencies rather than throwing away peace and
//!   Congress tempo,
//! - `call_special_session` never spends 30 Favor calling a *war* Special
//!   Session when Diplomatic Victory is on and `dvp >= 10` (unless `threat >=
//!   85`), while continuing to call Aid Requests normally.

use super::*;
use crate::game::EmergencyProposal;

const EMERGENCY_PARITY_MULT: f64 = 1.15;
const EMERGENCY_MATCH_POINT_THREAT: i32 = 85;
const EMERGENCY_MATCH_POINT_MULT: f64 = 1.50;
const EMERGENCY_PEACEFUL_DVP_FLOOR: i64 = 12;
const EMERGENCY_CALL_SESSION_DVP_FLOOR: i64 = 10;

impl AdvancedAi {
    /// War-emergency support decision under `emergencies-require-power-or-aid`.
    pub(super) fn guarded_war_emergency_support(
        &self,
        g: &Game,
        pid: usize,
        proposal: &EmergencyProposal,
        strategy: GrandStrategy,
    ) -> bool {
        if strategy == GrandStrategy::Recovery {
            return false;
        }
        let my_power = g.military_power(pid);
        let target_power = g.military_power(proposal.target);
        let threat = self.rival_victory_pressure(g, proposal.target).progress;
        let peaceful_dvp_close = g.victory_conditions.diplomatic
            && g.players[pid].dvp >= EMERGENCY_PEACEFUL_DVP_FLOOR
            && matches!(
                strategy,
                GrandStrategy::Diplomacy
                    | GrandStrategy::Culture
                    | GrandStrategy::Science
                    | GrandStrategy::Religion
                    | GrandStrategy::Expansion
            );
        if peaceful_dvp_close && threat < EMERGENCY_MATCH_POINT_THREAT {
            return false;
        }
        if threat >= EMERGENCY_MATCH_POINT_THREAT
            && my_power * EMERGENCY_MATCH_POINT_MULT + 20.0 >= target_power
        {
            return true;
        }
        let parity = my_power * EMERGENCY_PARITY_MULT + 20.0 >= target_power;
        if !parity {
            return false;
        }
        let grievance = g.players[pid]
            .grievances
            .get(&proposal.target)
            .copied()
            .unwrap_or(0.0);
        proposal.kind == "city_state"
            || grievance >= 25.0
            || threat >= 55
            || my_power >= target_power * 1.1
    }

    /// Whether `call_special_session` should pay 30 Favor to summon a Special
    /// Session for `request` when `emergencies-require-power-or-aid` is on.
    pub(super) fn may_call_guarded_special_session(
        &self,
        g: &Game,
        pid: usize,
        request: &EmergencyProposal,
        strategy: GrandStrategy,
    ) -> bool {
        if self.request_choice(g, pid, request, strategy).as_deref() != Some("A:support") {
            return false;
        }
        if !self.emergencies_require_power_or_aid || !self.plays_planning_rules() {
            return true;
        }
        if !crate::game::emergency_is_a_war(&request.kind) {
            return true;
        }
        if g.victory_conditions.diplomatic
            && g.players[pid].dvp >= EMERGENCY_CALL_SESSION_DVP_FLOOR
            && self.rival_victory_pressure(g, request.target).progress
                < EMERGENCY_MATCH_POINT_THREAT
        {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    fn war_proposal(kind: &str, target: usize, city: u32) -> EmergencyProposal {
        EmergencyProposal {
            id: 77,
            kind: kind.to_string(),
            target,
            city,
            original_owner: 2,
            eligible: BTreeSet::from([0]),
            requested: 10,
            religion: None,
            called_by: None,
            taken_from: None,
        }
    }

    #[test]
    fn emergencies_guard_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("emergencies-require-power-or-aid", |ai| {
            ai.emergencies_require_power_or_aid
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.emergencies_require_power_or_aid);
    }

    #[test]
    fn outgunned_seat_opposes_city_state_war_emergency_when_on() {
        let mut g = Game::new_full(2, 24, 16, 92_001, 300, 0, false);
        let settler0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&settler0].pos;
        let c0 = g.found_city_for(0, center, None);
        let settler1 = g
            .player_unit_ids(1)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let c1_pos = g.units[&settler1].pos;
        let c1 = g.found_city_for(1, c1_pos, None);
        g.record_contact(0, 1);
        // Give rival 1 overwhelming military power vs seat 0.
        let spawn = g.nbrs(c1_pos);
        for &pos in spawn.iter().take(4) {
            if !g.rules.is_water(&g.map.tiles[&pos]) {
                g.spawn_unit(crate::name!("tank"), 1, pos);
            }
        }
        let _ = c0;
        let prop = war_proposal("city_state", 1, c1);

        let stock = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            stock
                .request_choice(&g, 0, &prop, GrandStrategy::Science)
                .as_deref(),
            Some("A:support"),
            "stock blindly supports city_state war emergency even when heavily outgunned"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_emergencies_require_power_or_aid();
        assert_eq!(
            on.request_choice(&g, 0, &prop, GrandStrategy::Science)
                .as_deref(),
            Some("B:oppose"),
            "guarded gene refuses suicidal war emergency against stronger rival"
        );
    }

    #[test]
    fn strong_seat_supports_city_state_emergency_but_high_dvp_saves_congress() {
        let mut g = Game::new_full(2, 24, 16, 92_002, 300, 0, false);
        let settler0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&settler0].pos;
        let c0 = g.found_city_for(0, center, None);
        let settler1 = g
            .player_unit_ids(1)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let c1_pos = g.units[&settler1].pos;
        let c1 = g.found_city_for(1, c1_pos, None);
        g.record_contact(0, 1);
        g.victory_conditions.diplomatic = true;
        // Seat 0 clearly outguns rival 1.
        for &pos in g.nbrs(center).iter().take(3) {
            if !g.rules.is_water(&g.map.tiles[&pos]) {
                g.spawn_unit(crate::name!("tank"), 0, pos);
            }
        }
        let _ = c0;
        let war = war_proposal("city_state", 1, c1);
        let aid = EmergencyProposal {
            id: 78,
            kind: "send_aid".to_string(),
            target: 0,
            city: c0,
            original_owner: 0,
            eligible: BTreeSet::from([1]),
            requested: 10,
            religion: None,
            called_by: None,
            taken_from: None,
        };

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_emergencies_require_power_or_aid();

        // Low DVP + superior army: supports and may call war emergency.
        g.players[0].dvp = 4;
        assert_eq!(
            on.request_choice(&g, 0, &war, GrandStrategy::Science)
                .as_deref(),
            Some("A:support")
        );
        assert!(on.may_call_guarded_special_session(&g, 0, &war, GrandStrategy::Science));

        // Near Diplomatic Victory: refuses war emergency and preserves Favor/Congress clock,
        // while still supporting and calling its own Aid Request.
        g.players[0].dvp = 14;
        assert_eq!(
            on.request_choice(&g, 0, &war, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("B:oppose")
        );
        assert!(!on.may_call_guarded_special_session(&g, 0, &war, GrandStrategy::Diplomacy));
        assert_eq!(
            on.request_choice(&g, 0, &aid, GrandStrategy::Diplomacy)
                .as_deref(),
            Some("A:support")
        );
        assert!(on.may_call_guarded_special_session(&g, 0, &aid, GrandStrategy::Diplomacy));
    }
}
