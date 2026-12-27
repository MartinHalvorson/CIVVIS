//! `government-plaza-claims-tier-three-finishers`: claim Tier-3 Government
//! Plaza finishers (`national_history_museum` on Culture, `war_department` on
//! Conquest) when unlocked and buildable in our Government Plaza city.
//!
//! **Why.** Science seats already claim `royal_society`, yet Culture's
//! `national_history_museum` (4 universal Great Work slots) and Conquest's
//! `war_department` (+20 HP healed on every unit kill) had no queue claim.
//!
//! **What the gene does.** When enabled on a non-Recovery planning seat,
//! checks the safe Government Plaza city for `national_history_museum` (on
//! Culture, or Diplomacy with `>= 4` Great Works) or `war_department` (on
//! Conquest, or non-Science/non-Culture at major war with `>= 6` military
//! units) and claims it when buildable within `12` turns without interrupting
//! Wonders, Space projects, Walls, or held builds.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;
use crate::ai::advanced::hint_runs_the_claims::HINT_ATTACK_MEMORY;

const PLAZA_TIER3_MAX_TURNS: f64 = 12.0;

impl AdvancedAi {
    /// Claim `national_history_museum` (Culture) or `war_department`
    /// (Conquest) in our Government Plaza city. Exact no-op while off.
    pub(super) fn claim_tier_three_plaza_finisher(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.government_plaza_claims_tier_three_finishers
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let target = self.active_victory_target(g);
        if plan.strategy == GrandStrategy::Science || target == Some(VictoryTarget::Science) {
            return;
        }
        let at_major_war = g
            .players
            .iter()
            .any(|p| p.alive && !p.is_city_state() && p.id != pid && g.is_at_war(pid, p.id));
        let military_units = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].class == "military")
            .count();
        let wanted: &str = if plan.strategy == GrandStrategy::Culture
            || target == Some(VictoryTarget::Culture)
            || (plan.strategy == GrandStrategy::Diplomacy
                && g.players[pid].great_work_pieces.len() >= 4)
        {
            "national_history_museum"
        } else if plan.strategy == GrandStrategy::Conquest
            || target == Some(VictoryTarget::Domination)
            || (at_major_war && military_units >= 6)
        {
            "war_department"
        } else {
            return;
        };

        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if !g.city_has_district_family(city, crate::name!("government_plaza")) {
                continue;
            }
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= HINT_ATTACK_MEMORY
            {
                return;
            }
            if let Some(head) = city.queue.first() {
                if matches!(head, Item::Building { building } if *building == wanted)
                    || matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::Project { project } if Game::is_space_project(project))
                    || self.diplo_wonder_holds(g, pid, cid, plan, head)
                    || self.diplo_competition_holds(g, pid, cid, plan, head)
                    || self.near_done_head_holds(g, pid, cid, plan, head)
                    || self.capital_door_defender_holds(g, pid, cid, head)
                    || self.post_peace_defender_holds(g, pid, head)
                    || Self::queued_wall_breaker(g, head)
                {
                    return;
                }
            }
            let production = g.city_yields(cid).production.max(0.5);
            let Some((item, turns)) = g.producible_items(pid, cid).into_iter().find_map(|item| {
                let Item::Building { building } = &item else {
                    return None;
                };
                if *building != wanted {
                    return None;
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                (turns <= PLAZA_TIER3_MAX_TURNS).then_some((item, turns))
            }) else {
                return;
            };
            let cname = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Cities,
                    Decision,
                    "{cname} claims {wanted} in Government Plaza";
                    "government-plaza-claims-tier-three-finishers: {production:.0} Prod, {turns:.1} turns"
                );
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plaza_fixture(gov: &str) -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 223_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, cap, "government_plaza");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("intelligence_agency"));
        g.players[0].government = Some(gov.to_string());
        g.edit_rules()
            .buildings
            .get_mut("national_history_museum")
            .expect("nhm")
            .cost = 15.0;
        g.edit_rules()
            .buildings
            .get_mut("war_department")
            .expect("wd")
            .cost = 15.0;
        g.board_written();
        (g, cap)
    }

    fn plan(strategy: GrandStrategy, turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: turn,
        }
    }

    #[test]
    fn plaza_tier_three_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().government_plaza_claims_tier_three_finishers);
        assert!(!AdvancedAi::legacy().government_plaza_claims_tier_three_finishers);

        let (mut g, cap) = plaza_fixture("democracy");
        let p = plan(GrandStrategy::Culture, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
        frozen.enable_government_plaza_claims_tier_three_finishers();
        frozen.set_rival_rules_frozen();
        frozen.claim_tier_three_plaza_finisher(&mut g, 0, &p);
        assert!(g.cities[&cap].queue.is_empty());
    }

    #[test]
    fn claims_national_history_museum_on_culture_and_war_department_on_conquest() {
        let (mut g_cul, cap) = plaza_fixture("democracy");
        let p_cul = plan(GrandStrategy::Culture, g_cul.turn);
        let mut off = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut g_off = g_cul.clone();
        off.claim_tier_three_plaza_finisher(&mut g_off, 0, &p_cul);
        assert!(g_off.cities[&cap].queue.is_empty());

        let mut on_cul = AdvancedAi::targeting(VictoryTarget::Culture);
        on_cul.enable_government_plaza_claims_tier_three_finishers();
        on_cul.claim_tier_three_plaza_finisher(&mut g_cul, 0, &p_cul);
        assert!(matches!(
            g_cul.cities[&cap].queue.first(),
            Some(Item::Building { building }) if *building == "national_history_museum"
        ));

        let (mut g_war, cap_w) = plaza_fixture("fascism");
        let p_war = plan(GrandStrategy::Conquest, g_war.turn);
        let mut on_war = AdvancedAi::targeting(VictoryTarget::Domination);
        on_war.enable_government_plaza_claims_tier_three_finishers();
        on_war.claim_tier_three_plaza_finisher(&mut g_war, 0, &p_war);
        assert!(matches!(
            g_war.cities[&cap_w].queue.first(),
            Some(Item::Building { building }) if *building == "war_department"
        ));
    }
}
