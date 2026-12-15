//! Place the first high-yield site the district planner wants while its
//! quote still reflects today's research. The district is a commitment. Use
//! an idle city's new routine build as the window, never break a paid queue.
//! Keep the build, its bank and this turn's production exactly as selected.

use super::*;
use crate::game::Action;

impl AdvancedAi {
    pub(in crate::ai::advanced) fn empty_queues_for_district_plan(
        &self,
        g: &Game,
        pid: usize,
    ) -> Vec<u32> {
        if !self.district_planning_3
            || g.is_arena()
            || g.world_era > 5
            || g.players[pid].is_minor
            || g.players[pid].is_barbarian
            || g.players.iter().any(|p| {
                p.id != pid && p.alive && !p.is_barbarian && !p.is_minor && g.is_at_war(pid, p.id)
            })
        {
            return Vec::new();
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                let city = &g.cities[&cid];
                city.queue.is_empty()
                    && !city
                        .owned_tiles
                        .iter()
                        .any(|p| g.map.tiles[p].district_foundation.is_some())
            })
            .collect()
    }

    fn early_planned_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, Item)> {
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || city.queue.len() != 1
            || plan.threatened_city == Some(cid)
            || plan.rush
        {
            return None;
        }
        let keep = city.queue.first()?;
        match keep {
            Item::Building { .. } => {}
            Item::Unit { unit } if matches!(unit.as_str(), "builder" | "settler" | "trader") => {}
            _ => return None,
        }
        if !g.can_produce(pid, cid, keep)
            || city
                .owned_tiles
                .iter()
                .any(|p| g.map.tiles[p].district_foundation.is_some())
        {
            return None;
        }
        let first = self
            .city_district_plan(g, pid, plan, cid)
            .into_iter()
            .next()?;
        let pos = first.pos;
        let tile = g.map.get(pos)?;
        if first.purchase.is_some()
            || first.support
            || !city.owned_tiles.contains(&pos)
            || tile.improvement.is_some()
            || tile.resource.is_some()
            || tile.feature.is_some()
            || tile.district_foundation.is_some()
            || tile.district.is_some()
            || Self::site_lowland_risk(g, pos) > 0
            || g.observed_city_worked_tiles
                .get(&cid)
                .is_some_and(|worked| worked.contains(&pos))
            || g.city_citizen_plan(cid).worked_tiles.contains(&pos)
        {
            return None;
        }
        let district = first.district;
        if (plan.strategy == GrandStrategy::Religion
            || self.active_victory_target(g) == Some(VictoryTarget::Religion))
            && g.players[pid].religion.is_none()
            && first.family != "holy_site"
        {
            return None;
        }
        let y = Self::projected_district_yields(g, district, pos);
        let benefit = match first.family.as_str() {
            "campus" => y.science,
            "industrial_zone" => y.production,
            "theater_square" => y.culture,
            "holy_site" => y.faith,
            "commercial_hub" | "harbor" => y.gold,
            _ => return None,
        };
        let site = Item::District { district, pos };
        (benefit >= 2.0 && g.can_produce(pid, cid, &site)).then(|| (site, keep.clone()))
    }

    pub(in crate::ai::advanced) fn place_early_planned_sites(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        idle: &[u32],
    ) {
        if !self.district_planning_3 || idle.is_empty() || g.current != pid || g.winner.is_some() {
            return;
        }
        for &cid in idle {
            let Some((site, keep)) = self.early_planned_site(g, pid, cid, plan) else {
                continue;
            };
            let cost = g.item_cost_for_city(pid, cid, &site);
            let progress = g.cities[&cid].production;
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: site.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            let resumed = g
                .apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: keep.clone(),
                    },
                )
                .is_ok();
            debug_assert!(resumed && g.cities[&cid].production == progress);
            if resumed {
                think!(self.journal(), Cities, Decision,
                    "{} reserves {site:?} at {cost:.0} Production", g.cities[&cid].name;
                    "district-planning-3: the first clean site is ready now, {keep:?} stays on the queue");
            }
        }
    }
}
