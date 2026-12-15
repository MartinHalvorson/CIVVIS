//! Start an early high-adjacency Campus before research raises its price.

use super::*;

impl AdvancedAi {
    pub(super) fn early_campus_queues(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Vec<(u32, f64)> {
        if !self.campus_through_expansion
            || !g.victory_conditions.science
            || !matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Science) | None
            )
            || plan.rush
            || plan.threatened_city.is_some()
            || matches!(plan.strategy, GrandStrategy::Recovery)
            || g.turn > g.standard_duration(200)
            || !g.players[pid].techs.contains(&crate::name!("writing"))
            || Self::at_war_with_a_major(g, pid)
        {
            return Vec::new();
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 {
            return Vec::new();
        }
        cities
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                (city.queue.is_empty()
                    && city.pop >= 2
                    && city.hp == CITY_MAX_HP
                    && city.original_owner == pid
                    && !Self::early_settler_raider_near(g, city.pos)
                    && !g.city_has_district_family(city, crate::name!("campus")))
                .then_some((cid, city.production))
            })
            .collect()
    }

    pub(super) fn open_early_campus(
        &self,
        g: &mut Game,
        pid: usize,
        _plan: &StrategicPlan,
        idle: Vec<(u32, f64)>,
    ) {
        if idle.is_empty() || Self::at_war_with_a_major(g, pid) {
            return;
        }
        let variant = std::env::var("TEST_CAMPUS").unwrap_or_default();
        let mut best: Option<(f64, u32, Item, f64, f64, f64)> = None;
        let district = g.civ_district_variant(pid, "campus");
        for (cid, overflow) in idle {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if city.owner != pid
                || city.pop < 2
                || city.hp < CITY_MAX_HP
                || city.original_owner != pid
                || city.loyalty < 90.0
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || g.city_has_district_family(city, crate::name!("campus"))
                || !self.claim_open_behind_the_front(cid)
            {
                continue;
            }
            let Some(head) = city.queue.first() else {
                continue;
            };
            if variant.contains("economic") && matches!(head, Item::Unit { .. }) {
                continue;
            }
            match head {
                Item::Unit { unit } if variant.contains("lock") && *unit == "settler" => {}
                Item::Building { building }
                    if variant.contains("lock") && *building == "granary" => {}
                Item::Unit { unit } if matches!(unit.as_str(), "builder" | "trader") => {}
                Item::Building { building }
                    if matches!(
                        building.as_str(),
                        "monument"
                            | "water_mill"
                            | "market"
                            | "lighthouse"
                            | "library"
                            | "shrine"
                            | "workshop"
                    ) => {}
                Item::Building { building }
                    if *building == "granary" && g.city_housing(city) > f64::from(city.pop + 1) => {
                }
                _ => continue,
            }
            if (!variant.contains("lock")
                && g.item_invested_production(cid, head) > overflow + 0.01)
                || self
                    .base
                    .race_site_city(g, pid)
                    .is_some_and(|(site_city, _)| site_city == cid)
                || city.owned_tiles.iter().any(|&p| {
                    g.map
                        .get(p)
                        .is_some_and(|tile| tile.district_foundation.is_some())
                })
            {
                continue;
            }
            let mut high = 0.0_f64;
            let mut choice = None;
            for pos in g.district_sites(cid, district) {
                let science = g.district_site_yields(district, pos).science;
                high = high.max(science);
                if science < (if variant.contains("one") { 1.0 } else { 2.0 })
                    || !science.is_finite()
                {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.owner_city != Some(cid)
                    || tile.improvement.is_some()
                    || tile.resource.is_some()
                    || tile.district_foundation.is_some()
                    || Self::site_lowland_risk(g, pos) > 0
                    || (!variant.contains("woods") && tile.feature.is_some())
                    || g.city_citizen_plan(cid).worked_tiles.contains(&pos)
                {
                    continue;
                }
                if !g.host_observed.is_empty()
                    && (!g.host_observed.contains(&pos)
                        || !g
                            .observed_city_worked_tiles
                            .get(&cid)
                            .is_some_and(|w| !w.contains(&pos))
                        || !g
                            .host_district_plots
                            .get(&cid)
                            .and_then(|m| m.get(&district))
                            .is_some_and(|s| s.contains(&pos)))
                {
                    continue;
                }
                let item = Item::District { district, pos };
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                if choice
                    .as_ref()
                    .is_none_or(|&(yield_before, _)| science > yield_before)
                {
                    choice = Some((science, item));
                }
            }
            let Some((science, campus)) = choice else {
                continue;
            };
            if science < high {
                continue;
            }
            let cost = g.item_cost_for_city(pid, cid, &campus);
            let turns = match g.host_production_turns(cid, &campus) {
                Some(turns) => turns,
                None if g.host_observed.is_empty() => {
                    (cost / g.city_yields(cid).production.max(0.5)).ceil()
                }
                None => continue,
            };
            if !cost.is_finite()
                || cost <= 0.0
                || !turns.is_finite()
                || turns <= 0.0
                || turns > self.free_slot_campus_turn_budget(g)
            {
                continue;
            }
            let rate = science / turns;
            if variant.contains("fast") && turns > f64::from(g.standard_duration(8)) * science {
                continue;
            }
            if best.as_ref().is_none_or(|&(old, ..)| rate > old) {
                best = Some((rate, cid, campus, turns, cost, science));
            }
        }
        let Some((_, city, item, turns, cost, science)) = best else {
            return;
        };
        let prior = g.cities[&city].queue.first().unwrap().clone();
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            if variant.contains("lock") {
                assert!(g.apply(pid, &Action::Produce { city, item: prior }).is_ok());
            }
            eprintln!(
                "CAMP placed t{} c{} s{} t{turns} p{cost}",
                g.turn, city, science
            );
            think!(self.journal(), Cities, Decision, "{} starts an early Campus", g.cities[&city].name;
                   "campus-through-expansion: an unworked site gives {science:.1} Science for {cost:.0} Production in {turns:.0} turns, before more research raises the price");
        }
    }
}
