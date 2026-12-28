//! `worlds-fair-claims-gpp-projects`: during an active `EMERGENCY_WORLDS_FAIR`
//! competition (+1 Diplomatic Victory Point, +50 Favor, +100 GPP across every
//! Great Person class, and 2 Inspirations for first place), claims one fast
//! district Great Person Point project in a safe, non-Spaceport city when
//! trailing and catchup is feasible before the deadline.
//!
//! **Why.** Finishing a district project (`campus_research_grants`,
//! `theater_square_festival`, `industrial_zone_logistics`,
//! `commercial_hub_investment`, `harbor_shipping`, `holy_site_prayers`)
//! immediately scores its `project_completion_gpp_awards` total into
//! `EMERGENCY_WORLDS_FAIR` (`src/game/completion/items.rs`). Under
//! `lane-delegates-production-2`, `diplo_competition_claim.rs` only claims
//! `send_aid`, `train_athletes`, and `train_astronauts`, so assigned lanes
//! never run a district GPP project to overtake the World's Fair leader.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). While Diplomatic
//! Victory is enabled, `EMERGENCY_WORLDS_FAIR` is active, the seat holds at
//! least three cities, is not in `GrandStrategy::Recovery`, and trails (or
//! nobody has scored yet):
//! - Checks whether any city already runs a district GPP project; if so, keeps
//!   it to one dedicated city so the rest of the empire keeps building.
//! - Scans unthreatened, recently unattacked cities (sparing Spaceport launch
//!   pads, Wonders, Walls, repairs, paused districts, and held claims) for
//!   legal district GPP projects finishable within `min(left, 10)` turns.
//! - Requires that repeated runs plus a modest passive GPP buffer can close
//!   the deficit before `competition.ends` so hopeless World's Fairs never
//!   consume queues.
//! - Picks the city/project maximizing `completion_gpp / turns`.

use super::*;

const WORLDS_FAIR_KIND: &str = "EMERGENCY_WORLDS_FAIR";
const WORLDS_FAIR_MIN_CITIES: usize = 3;
const WORLDS_FAIR_MAX_PROJECT_TURNS: f64 = 10.0;
const WORLDS_FAIR_PASSIVE_BUFFER: f64 = 30.0;

impl AdvancedAi {
    fn worlds_fair_project_gpp(g: &Game, pid: usize, item: &Item) -> f64 {
        let Item::Project { project } = item else {
            return 0.0;
        };
        if Game::is_space_race_project(project.as_str()) || project.as_str() == "carbon_recapture" {
            return 0.0;
        }
        let Some(spec) = g.rules.projects.get(project) else {
            return 0.0;
        };
        if !spec.consumes_buildings.is_empty() || spec.requires_host_competition() {
            return 0.0;
        }
        g.project_completion_gpp_awards(pid, project)
            .values()
            .copied()
            .sum()
    }

    fn worlds_fair_city_protected(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        at_major_war: bool,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return true;
        };
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || self.launch_pad_holds_city(g, pid, cid)
            || self.every_pad_holds_city(g, pid, cid)
            || self.pillaged_repair_item(g, pid, cid).is_some()
            || self.paused_district_finish_item(g, pid, cid).is_some()
        {
            return true;
        }
        let Some(head) = city.queue.first() else {
            return false;
        };
        matches!(head, Item::Wonder { .. })
            || self.early_settler_floor_holds(g, pid, cid, plan)
            || self.bound_granary_holds(g, pid, cid, plan, head)
            || self.deterrence_unit_holds(g, pid, head)
            || self.idle_route_trader_holds(g, pid, cid, plan, head)
            || self.backlog_builder_holds(g, pid, cid, plan, head)
            || self.capped_aqueduct_holds(g, pid, cid, plan, head)
            || self.diplo_wonder_holds(g, pid, cid, plan, head)
            || self.statue_harbor_holds(g, pid, cid, plan, head)
            || self.diplo_competition_holds(g, pid, cid, plan, head)
            || self.near_done_head_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
            || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
            || self.science_road_build_holds(g, pid, cid, plan, head)
            || self.factory_claim_holds(g, pid, cid, plan, head)
            || self.producer_zone_claim_holds(g, pid, cid, plan, head)
            || Self::queued_wall_breaker(g, head)
            || !Self::culture_theater_may_defer(g, pid, cid, head, at_major_war)
    }

    /// See the module: claim one fast district GPP project during an active
    /// `EMERGENCY_WORLDS_FAIR` when trailing and within catching distance.
    /// Exact no-op while the gene is off.
    pub(super) fn claim_worlds_fair_gpp_project(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.worlds_fair_claims_gpp_projects
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let Some(comp) = g.host_competition(pid, WORLDS_FAIR_KIND) else {
            return;
        };
        let left = comp.ends.saturating_sub(g.turn) as f64;
        if left < 1.0 || (comp.leader > 0.0 && comp.ours >= comp.leader) {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.len() < WORLDS_FAIR_MIN_CITIES {
            return;
        }
        if city_ids.iter().any(|cid| {
            g.cities[cid]
                .queue
                .first()
                .is_some_and(|head| Self::worlds_fair_project_gpp(g, pid, head) > 0.0)
        }) {
            return;
        }
        let deficit = (comp.leader - comp.ours).max(0.0);
        let at_major_war = g.at_war_with_a_major(pid);
        let _memo = g.query_memo();
        let mut best: Option<(f64, f64, u32, Item, f64)> = None;
        for cid in city_ids {
            if self.worlds_fair_city_protected(g, pid, cid, plan, at_major_war) {
                continue;
            }
            let prod = g.city_yields(cid).production.max(0.5);
            for item in g.producible_items(pid, cid) {
                let award = Self::worlds_fair_project_gpp(g, pid, &item);
                if award <= 0.0 {
                    continue;
                }
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let remaining = g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item);
                    remaining.max(0.0) / prod
                });
                if !turns.is_finite() || turns > left || turns > WORLDS_FAIR_MAX_PROJECT_TURNS {
                    continue;
                }
                let runs = (left / turns.max(1.0)).floor().max(1.0);
                if runs * award + WORLDS_FAIR_PASSIVE_BUFFER < deficit {
                    continue;
                }
                let rate = award / turns.max(1.0);
                let better =
                    best.as_ref()
                        .is_none_or(|(best_rate, best_turns, best_cid, best_item, _)| {
                            rate > *best_rate
                                || (rate == *best_rate
                                    && (turns < *best_turns
                                        || (turns == *best_turns
                                            && (cid < *best_cid
                                                || (cid == *best_cid
                                                    && format!("{item:?}")
                                                        < format!("{best_item:?}"))))))
                        });
                if better {
                    best = Some((rate, turns, cid, item, award));
                }
            }
        }
        drop(_memo);
        let Some((rate, turns, cid, item, award)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                "{name} claims {:?} for World's Fair", item;
                "worlds-fair-claims-gpp-projects: {:.1} GPP in {:.1}t ({:.1} GPP/t; ours {:.0} vs leader {:.0}, {:.0}t left)",
                award, turns, rate, comp.ours, comp.leader, left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::tests::{strategic_wonder_fixture, wonder_plan};
    use super::*;
    use crate::game::HostCompetition;

    fn fair_board(ours: f64, leader: f64, left: u32) -> (Game, u32) {
        let (mut g, _) = strategic_wonder_fixture(94_001, "mahabodhi_temple");
        g.speed = "online".to_string();
        g.victory_conditions.diplomatic = true;
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].techs.insert(crate::name!("apprenticeship"));
        g.players[0].techs.insert(crate::name!("industrialization"));
        let cid = g.player_city_ids(0)[0];
        let campus_pos = g.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| {
                p != g.cities[&cid].pos
                    && g.map.tiles[&p].district.is_none()
                    && !g.rules.is_water(&g.map.tiles[&p])
            })
            .unwrap();
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), campus_pos);
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
        let iz_pos = g.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| {
                p != g.cities[&cid].pos
                    && g.map.tiles[&p].district.is_none()
                    && !g.rules.is_water(&g.map.tiles[&p])
            })
            .unwrap();
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        for b in ["workshop", "factory"] {
            g.cities.get_mut(&cid).unwrap().buildings.push(Name::new(b));
        }
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 80.0,
                ..Default::default()
            },
        );
        g.replace_host_competitions(vec![HostCompetition {
            kind: WORLDS_FAIR_KIND.to_string(),
            ends: g.turn + left,
            ours,
            leader,
            rival: None,
        }]);
        g.board_written();
        (g, cid)
    }

    #[test]
    fn worlds_fair_gpp_projects_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("worlds-fair-claims-gpp-projects", |ai| {
            ai.worlds_fair_claims_gpp_projects
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.worlds_fair_claims_gpp_projects);
    }

    #[test]
    fn claims_district_gpp_project_when_trailing_in_worlds_fair() {
        let (mut g, cid) = fair_board(10.0, 45.0, 20);
        let t = g.turn;
        let plan = wonder_plan(GrandStrategy::Science, t);

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut untouched = g.clone();
        off.claim_worlds_fair_gpp_project(&mut untouched, 0, &plan);
        assert!(untouched.cities[&cid].queue.is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_worlds_fair_claims_gpp_projects();
        on.claim_worlds_fair_gpp_project(&mut g, 0, &plan);

        let head = g.cities[&cid]
            .queue
            .first()
            .expect("expected district GPP project claimed for World's Fair");
        assert!(
            AdvancedAi::worlds_fair_project_gpp(&g, 0, head) > 0.0,
            "claimed item should award Great Person points, got {head:?}"
        );
    }

    #[test]
    fn skips_when_leading_hopeless_or_in_recovery() {
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_worlds_fair_claims_gpp_projects();

        let (mut leading, cid1) = fair_board(80.0, 60.0, 20);
        let t1 = leading.turn;
        on.claim_worlds_fair_gpp_project(&mut leading, 0, &wonder_plan(GrandStrategy::Science, t1));
        assert!(leading.cities[&cid1].queue.is_empty());

        let (mut hopeless, cid2) = fair_board(0.0, 5_000.0, 2);
        let t2 = hopeless.turn;
        on.claim_worlds_fair_gpp_project(
            &mut hopeless,
            0,
            &wonder_plan(GrandStrategy::Science, t2),
        );
        assert!(hopeless.cities[&cid2].queue.is_empty());

        let (mut rec, cid3) = fair_board(10.0, 45.0, 20);
        let t3 = rec.turn;
        on.claim_worlds_fair_gpp_project(&mut rec, 0, &wonder_plan(GrandStrategy::Recovery, t3));
        assert!(rec.cities[&cid3].queue.is_empty());
    }
}
