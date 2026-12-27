//! Spend working peacetime/solvent Gold above the strict defense floor on
//! high-ROI core district and growth buildings across all victory lanes
//! (`plays_planning_rules`).
//!
//! Ordinary `advanced_gold_spending` withholds `250 + 50..75 * cities` Gold,
//! which sits above the mid-game treasury on 8+ city empires and leaves
//! Libraries, Universities, Research Labs, Markets/Lighthouses (+1 Trade
//! Route immediately!), Amphitheaters/Museums, Workshops/Factories, and
//! housing-capped Granaries unbought across hundreds of city-turns.
//!
//! `planning_core_building_purchase` runs at the end of `buy_at_peace` (after
//! opening Builders, Acropolis sites, armed `science_library_purchase`,
//! production tiles, idle Traders, Archaeologists, and backlog Builders),
//! keeping the full defense/upkeep/watched-capital floor (plus an extra
//! wartime upgrade buffer when at war with a major), and buys at most one
//! high-ROI building per turn when its city would otherwise take more than
//! 2.5 turns to build it.

use super::*;

const CORE_BUILDING_ATTACK_MEMORY: u32 = 4;
const CORE_BUILDING_MIN_TURNS: f64 = 2.5;

type CoreBuildingPick = ((u8, i64, u32), Name, f64, f64);

impl AdvancedAi {
    fn city_has_trade_capacity_building(city: &crate::game::City) -> bool {
        city.buildings.iter().any(|building| {
            matches!(
                building.as_str(),
                "market" | "sukiennice" | "grand_bazaar" | "lighthouse"
            )
        })
    }

    pub(super) fn planning_core_building_gold_floor(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> f64 {
        let base = self.science_library_gold_floor(g, pid, plan);
        let our_power = g.military_power(pid).max(1.0);
        let outgunned_by_unfriendly = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && g.players[pid].met.contains(&other.id)
                && !g.are_friends(pid, other.id)
                && g.alliance_with(pid, other.id).is_none()
                && g.military_power(other.id) >= 1.35 * our_power
        });
        if outgunned_by_unfriendly {
            base + g.game_speed.scale(300.0)
        } else {
            base
        }
    }

    pub(super) fn planning_core_building_purchase_pick(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Name, f64, f64)> {
        if !self.plays_planning_rules()
            || self.victory_target.is_none()
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || g.at_war_with_a_major(pid)
        {
            return None;
        }
        let cids = g.player_city_ids(pid);
        if cids.len() < 2 && g.turn < 45 {
            return None;
        }
        let _memo = g.query_memo();
        let budget = g.players[pid].gold - self.planning_core_building_gold_floor(g, pid, plan);
        if budget <= 0.0 {
            return None;
        }

        let target = self.active_victory_target(g);
        let is_culture =
            target == Some(VictoryTarget::Culture) || plan.strategy == GrandStrategy::Culture;
        let is_religion =
            target == Some(VictoryTarget::Religion) || plan.strategy == GrandStrategy::Religion;

        let mut best: Option<CoreBuildingPick> = None;
        let consider = |best: &mut Option<CoreBuildingPick>,
                        cid: u32,
                        priority: u8,
                        family: &str,
                        min_turns: f64| {
            let Some(item) = BasicAi::civ_building(g, pid, cid, family) else {
                return;
            };
            let Item::Building { building } = item else {
                return;
            };
            let Some(price) = g.building_gold_purchase_cost(pid, cid, building.as_str()) else {
                return;
            };
            if !price.is_finite() || price <= 0.0 || price > budget + 1e-9 {
                return;
            }
            let remaining =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            let turns = remaining.max(0.0) / g.city_yields(cid).production.max(0.5);
            if turns <= min_turns {
                return;
            }
            let key = (priority, -((turns * 100.0).round() as i64), cid);
            if best.as_ref().is_none_or(|(old, ..)| key < *old) {
                *best = Some((key, building, price, turns));
            }
        };

        for cid in cids {
            let city = &g.cities[&cid];
            if city.owner != pid
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= CORE_BUILDING_ATTACK_MEMORY)
            {
                continue;
            }

            // Tier 0 (All Lanes): first Market or Lighthouse in a city unlocks
            // an immediate +1 Trade Route capacity (they do not stack in one city).
            if !Self::city_has_trade_capacity_building(city) {
                if g.city_has_district_family(city, crate::name!("commercial_hub")) {
                    consider(&mut best, cid, 0, "market", CORE_BUILDING_MIN_TURNS);
                }
                if g.city_has_district_family(city, crate::name!("harbor")) {
                    consider(&mut best, cid, 0, "lighthouse", CORE_BUILDING_MIN_TURNS);
                }
            }

            // Tier 1-2: Lane-primary core district buildings.
            if is_culture && g.city_has_district_family(city, crate::name!("theater_square")) {
                consider(&mut best, cid, 1, "amphitheater", CORE_BUILDING_MIN_TURNS);
                consider(&mut best, cid, 2, "art_museum", CORE_BUILDING_MIN_TURNS);
                consider(
                    &mut best,
                    cid,
                    2,
                    "archaeological_museum",
                    CORE_BUILDING_MIN_TURNS,
                );
                consider(
                    &mut best,
                    cid,
                    2,
                    "broadcast_center",
                    CORE_BUILDING_MIN_TURNS,
                );
            }
            if is_religion && g.city_has_district_family(city, crate::name!("holy_site")) {
                consider(&mut best, cid, 1, "shrine", CORE_BUILDING_MIN_TURNS);
                consider(&mut best, cid, 2, "temple", CORE_BUILDING_MIN_TURNS);
            }

            // All-lane Science compounding (tier 1-2 for Science/Domination/Diplo/Adaptive,
            // tier 3-4 for Culture/Religion so they never fall eras behind in tech).
            if g.city_has_district_family(city, crate::name!("campus")) {
                let (lib_prio, high_prio) = if is_culture || is_religion {
                    (3, 4)
                } else {
                    (1, 2)
                };
                consider(&mut best, cid, lib_prio, "library", CORE_BUILDING_MIN_TURNS);
                consider(
                    &mut best,
                    cid,
                    high_prio,
                    "university",
                    CORE_BUILDING_MIN_TURNS,
                );
                consider(
                    &mut best,
                    cid,
                    high_prio,
                    "research_lab",
                    CORE_BUILDING_MIN_TURNS,
                );
            }

            // Tier 5: Production compounding in Industrial Zones.
            if g.city_has_district_family(city, crate::name!("industrial_zone")) {
                consider(&mut best, cid, 5, "workshop", CORE_BUILDING_MIN_TURNS);
                consider(&mut best, cid, 5, "factory", CORE_BUILDING_MIN_TURNS);
            }

            // Tier 6: Housing-capped Granaries.
            if f64::from(city.pop) + 1.0 >= g.city_housing(city) {
                consider(&mut best, cid, 6, "granary", 4.0);
            }
        }

        best.map(|((_, _, cid), building, price, turns)| (cid, building, price, turns))
    }

    pub(super) fn planning_core_building_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cid, building, price, turns)) =
            self.planning_core_building_purchase_pick(g, pid, plan)
        else {
            return false;
        };
        let bank = g.players[pid].gold;
        if g.apply(
            pid,
            &Action::BuyBuilding {
                city: cid,
                building,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys its {} with working treasury", g.cities[&cid].name,
            Self::plain_item(&Item::Building { building });
            "core building buy: {price:.0} of {bank:.0} Gold, {:.0} kept; \
             the city would take {turns:.1} turns to build it",
            g.players[pid].gold);
        true
    }
}
