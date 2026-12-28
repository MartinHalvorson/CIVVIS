//! `climate-accords-claims-decommission`: during an active
//! `EMERGENCY_CLIMATE_ACCORDS` competition (+2 Diplomatic Victory Points and
//! 100 Favor for first place), a seat within striking distance of Diplomatic
//! Victory claims a Power Plant decommission project in one safe,
//! non-Spaceport Industrial Zone city when decommissioning eligible plants can
//! overtake the competition leader before the deadline.
//!
//! **Why.** In Gathering Storm, `EMERGENCY_CLIMATE_ACCORDS` fires in the
//! Information Era and awards +2 Diplomatic Victory Points — the largest
//! single late-game DVP payout alongside Aid Requests — while decommissioning
//! a Coal or Oil Power Plant both scores +100 competition points immediately
//! and eliminates that plant's CO2 emissions (raising passive CO2 score and
//! reducing Diplomatic Favor CO2 penalties). Stock `production_arms.rs` and
//! `diplo_competition_claim.rs` both skip `consumes_buildings` projects
//! unconditionally, leaving +2 DVP uncontested even when a seat sits at 14-19
//! DVP and has spare non-Spaceport power plants.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). When enabled on a
//! planning seat with Diplomatic Victory on, outside `GrandStrategy::Recovery`,
//! at `>= 12` DVP (or `>= 8` DVP on a Diplomatic seat/lane), with at least
//! three cities and an active `EMERGENCY_CLIMATE_ACCORDS` competition where
//! the seat trails or nobody has scored:
//! - Scans unthreatened, recently unattacked cities that have **no Spaceport**
//!   and whose current queue head is not protected (sparing Wonders, Walls,
//!   launch pads, repairs, paused districts, and held claims).
//! - Requires that the combined `competition_score` across all eligible cities
//!   can actually overtake `competition.leader` before `competition.ends`.
//! - Picks one city at a time, preferring Coal -> Oil -> Nuclear decommission
//!   (maximizing CO2 reduction per project) and the lowest-Production eligible
//!   city that still finishes in time so the empire's strongest core cities
//!   stay on primary work.

use super::*;

const CLIMATE_ACCORDS_KIND: &str = "EMERGENCY_CLIMATE_ACCORDS";
const CLIMATE_ACCORDS_MIN_CITIES: usize = 3;
const CLIMATE_ACCORDS_DVP_FLOOR: i64 = 12;
const CLIMATE_ACCORDS_DIPLO_DVP_FLOOR: i64 = 8;

/// Decommission projects ordered from highest to lowest CO2 relief.
const DECOMMISSION_PROJECTS: [&str; 3] = [
    "decommission_coal_power_plant",
    "decommission_oil_power_plant",
    "decommission_nuclear_power_plant",
];

fn is_decommission_project(item: &Item) -> bool {
    matches!(item, Item::Project { project } if DECOMMISSION_PROJECTS.contains(&project.as_str()))
}

impl AdvancedAi {
    fn climate_accords_decommission_active(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.climate_accords_claims_decommission
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || plan.strategy == GrandStrategy::Recovery
        {
            return false;
        }
        let diplo_lane = plan.strategy == GrandStrategy::Diplomacy
            || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        let floor = if diplo_lane {
            CLIMATE_ACCORDS_DIPLO_DVP_FLOOR
        } else {
            CLIMATE_ACCORDS_DVP_FLOOR
        };
        g.players[pid].dvp >= floor && g.player_city_ids(pid).len() >= CLIMATE_ACCORDS_MIN_CITIES
    }

    fn climate_accords_city_protected(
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
            || city.districts.contains_key(crate::name!("spaceport"))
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

    fn climate_accords_city_offer(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        left: f64,
    ) -> Option<(usize, Item, f64, f64)> {
        let prod = g.city_yields(cid).production.max(0.5);
        for (rank, name) in DECOMMISSION_PROJECTS.iter().enumerate() {
            let project = Name::new(name);
            let Some(spec) = g.rules.projects.get(&project) else {
                continue;
            };
            if spec.competition_score <= 0.0 {
                continue;
            }
            let item = Item::Project { project };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                let remaining =
                    g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
                remaining.max(0.0) / prod
            });
            if turns.is_finite() && turns <= left {
                return Some((rank, item, spec.competition_score, turns));
            }
        }
        None
    }

    /// See the module: claim one Power Plant decommission project during an
    /// active `EMERGENCY_CLIMATE_ACCORDS` when trailing and within catching
    /// distance near Diplomatic Victory. Exact no-op while the gene is off.
    pub(super) fn claim_climate_accords_decommission(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.climate_accords_decommission_active(g, pid, plan) {
            return;
        }
        let Some(comp) = g.host_competition(pid, CLIMATE_ACCORDS_KIND) else {
            return;
        };
        let left = comp.ends.saturating_sub(g.turn) as f64;
        if left < 1.0 || (comp.leader > 0.0 && comp.ours >= comp.leader) {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.iter().any(|cid| {
            g.cities[cid]
                .queue
                .first()
                .is_some_and(is_decommission_project)
        }) {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let _memo = g.query_memo();
        let mut total_possible = 0.0;
        let mut best: Option<(usize, f64, f64, u32, Item)> = None;
        for cid in city_ids {
            if self.climate_accords_city_protected(g, pid, cid, plan, at_major_war) {
                continue;
            }
            let Some((rank, item, score, turns)) =
                self.climate_accords_city_offer(g, pid, cid, left)
            else {
                continue;
            };
            total_possible += score;
            let prod = g.city_yields(cid).production;
            let better =
                best.as_ref()
                    .is_none_or(|(best_rank, best_prod, best_turns, best_cid, _)| {
                        (rank < *best_rank)
                            || (rank == *best_rank
                                && (prod < *best_prod
                                    || (prod == *best_prod
                                        && (turns < *best_turns
                                            || (turns == *best_turns && cid < *best_cid)))))
                    });
            if better {
                best = Some((rank, prod, turns, cid, item));
            }
        }
        if total_possible <= 0.0 || (comp.leader > 0.0 && comp.ours + total_possible <= comp.leader)
        {
            return;
        }
        drop(_memo);
        let Some((_, prod, turns, cid, item)) = best else {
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
                "{name} claims {:?} for Climate Accords", item;
                "climate-accords-claims-decommission: {:.1}t at {:.1} prod/t (ours {:.0} vs leader {:.0}, {:.0}t left, {} DVP)",
                turns, prod, comp.ours, comp.leader, left, g.players[pid].dvp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::tests::{strategic_wonder_fixture, wonder_plan};
    use super::*;
    use crate::game::HostCompetition;

    fn climate_board(dvp: i64, ours: f64, leader: f64, left: u32) -> (Game, u32, u32) {
        let (mut g, _) = strategic_wonder_fixture(91_601, "mahabodhi_temple");
        g.victory_conditions.diplomatic = true;
        g.players[0].dvp = dvp;
        g.players[0].techs.insert(crate::name!("industrialization"));
        g.players[0].techs.insert(crate::name!("rocketry"));
        let cids = g.player_city_ids(0);
        assert!(cids.len() >= 3);
        let pad_city = cids[0];
        let spare_city = cids[1];
        for &cid in &[pad_city, spare_city] {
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
            g.cities.get_mut(&cid).unwrap().buildings.extend([
                crate::name!("workshop"),
                crate::name!("factory"),
                crate::name!("coal_power_plant"),
            ]);
            std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
                cid,
                crate::rules::Yields {
                    production: 80.0,
                    ..Default::default()
                },
            );
        }
        let sp_pos = g.cities[&pad_city]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| {
                p != g.cities[&pad_city].pos
                    && g.map.tiles[&p].district.is_none()
                    && !g.rules.is_water(&g.map.tiles[&p])
            })
            .unwrap();
        g.cities
            .get_mut(&pad_city)
            .unwrap()
            .districts
            .insert(crate::name!("spaceport"), sp_pos);
        g.map.tiles.get_mut(&sp_pos).unwrap().district = Some(crate::name!("spaceport"));
        g.replace_host_competitions(vec![HostCompetition {
            kind: CLIMATE_ACCORDS_KIND.to_string(),
            ends: g.turn + left,
            ours,
            leader,
            rival: None,
        }]);
        g.board_written();
        (g, pad_city, spare_city)
    }

    #[test]
    fn climate_accords_decommission_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("climate-accords-claims-decommission", |ai| {
            ai.climate_accords_claims_decommission
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.climate_accords_claims_decommission);
    }

    #[test]
    fn claims_decommission_in_non_spaceport_city_near_match_point() {
        let (mut g, pad_city, spare_city) = climate_board(14, 0.0, 50.0, 1_000);
        let plan = wonder_plan(GrandStrategy::Science, g.turn);

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut untouched = g.clone();
        off.claim_climate_accords_decommission(&mut untouched, 0, &plan);
        assert!(untouched.cities[&spare_city].queue.is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_climate_accords_claims_decommission();
        on.claim_climate_accords_decommission(&mut g, 0, &plan);

        assert!(
            g.cities[&pad_city].queue.is_empty(),
            "spares Spaceport city"
        );
        assert_eq!(
            g.cities[&spare_city].queue.first(),
            Some(&Item::Project {
                project: crate::name!("decommission_coal_power_plant"),
            })
        );
    }

    #[test]
    fn skips_when_low_dvp_leading_unreachable_or_in_recovery() {
        // Low DVP on non-Diplomacy seat
        let (mut low_dvp, _, spare) = climate_board(6, 0.0, 50.0, 1_000);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_climate_accords_claims_decommission();
        let t1 = low_dvp.turn;
        on.claim_climate_accords_decommission(
            &mut low_dvp,
            0,
            &wonder_plan(GrandStrategy::Science, t1),
        );
        assert!(low_dvp.cities[&spare].queue.is_empty());

        // Already leading
        let (mut leading, _, spare2) = climate_board(14, 120.0, 100.0, 1_000);
        let t2 = leading.turn;
        on.claim_climate_accords_decommission(
            &mut leading,
            0,
            &wonder_plan(GrandStrategy::Science, t2),
        );
        assert!(leading.cities[&spare2].queue.is_empty());

        // Unreachable leader (only 1 non-Spaceport city = 100 max, leader 500)
        let (mut hopeless, _, spare3) = climate_board(14, 0.0, 500.0, 1_000);
        let t3 = hopeless.turn;
        on.claim_climate_accords_decommission(
            &mut hopeless,
            0,
            &wonder_plan(GrandStrategy::Science, t3),
        );
        assert!(hopeless.cities[&spare3].queue.is_empty());

        // Recovery posture
        let (mut recovery, _, spare4) = climate_board(16, 0.0, 50.0, 1_000);
        let t4 = recovery.turn;
        on.claim_climate_accords_decommission(
            &mut recovery,
            0,
            &wonder_plan(GrandStrategy::Recovery, t4),
        );
        assert!(recovery.cities[&spare4].queue.is_empty());
    }
}
