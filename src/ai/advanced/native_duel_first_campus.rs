//! A short first Campus can take a fresh Monument queue in a safe native duel.

use super::*;

const FIRST_CAMPUS_CITIES: usize = 4;
const CAMPUS_DEBT_RATIO: f64 = 1.5;
const MAX_NATIVE_CAMPUS_TURNS: f64 = 8.0;
const RESEARCH_PAYBACK_TURNS: i64 = 32;

impl AdvancedAi {
    /// Expanding native Deity and Immortal seats repeatedly started a new
    /// Monument despite being able to finish a first Campus in 5–8 turns.
    /// Cree t40, England t46 and Khmer t40 are examples. Broader Campus
    /// claims also displaced Settlers, Walls and siege on the same cohort.
    /// Remember only queues that were idle before ordinary production chose
    /// anything. A host Monument already underway is never the trade here.
    pub(super) fn native_duel_first_campus_idle(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Vec<u32> {
        let v = &g.victory_conditions;
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !matches!(g.difficulty.as_str(), "deity" | "immortal")
            || g.game_speed != crate::setup::GameSpeed::Online
            || crate::mirror::modeled_major_player_count(g) != 2
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || !self.conquest_or_score_seat(g)
            || plan.rush
            || plan.strategy == GrandStrategy::Recovery
            || g.max_turns as i64 - i64::from(g.turn) < RESEARCH_PAYBACK_TURNS
            || g.players[pid].gold_per_turn < 1.0
        {
            return Vec::new();
        }
        let Some(rival) = g
            .players
            .iter()
            .find(|p| p.id != pid && p.alive && !p.is_barbarian && !p.is_minor && !p.is_free_city)
        else {
            return Vec::new();
        };
        let cities = g.player_city_ids(pid);
        if cities.len() < FIRST_CAMPUS_CITIES
            || !g.has_met(pid, rival.id)
            || g.is_at_war(pid, rival.id)
            || !g.observed_yield_adjustments.contains_key(&rival.id)
            || !cities.iter().any(|cid| {
                g.cities[cid]
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("monument")))
            })
            || Self::native_duel_has_campus(g, &cities)
        {
            return Vec::new();
        }
        // Match the public empire totals, including the host correction for
        // income the modeled cities do not know about.
        let _memo = g.query_memo();
        let science = |seat| {
            g.player_city_ids(seat)
                .into_iter()
                .map(|cid| g.city_yields(cid).science)
                .sum::<f64>()
                + g.player_yield_extras(seat).science
                + g.arena_side_yields(seat).science
                + g.observed_yield_adjustments
                    .get(&seat)
                    .map_or(0.0, |y| y.science)
        };
        let (ours, theirs) = (science(pid), science(rival.id));
        if !ours.is_finite()
            || ours <= 0.0
            || !theirs.is_finite()
            || theirs < ours * CAMPUS_DEBT_RATIO
        {
            return Vec::new();
        }
        cities
            .into_iter()
            .filter(|cid| g.cities[cid].queue.is_empty())
            .collect()
    }

    fn native_duel_has_campus(g: &Game, cities: &[u32]) -> bool {
        cities.iter().any(|cid| {
            let city = &g.cities[cid];
            g.city_has_district_family(city, crate::name!("campus"))
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. } if g.district_family(*district) == "campus")
                })
        })
    }

    pub(super) fn claim_native_duel_first_campus(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        previously_idle: &[u32],
    ) {
        if previously_idle.is_empty() || Self::native_duel_has_campus(g, &g.player_city_ids(pid)) {
            return;
        }
        let memo = g.query_memo();
        let best = previously_idle.iter().filter_map(|&cid| {
            let city = g.cities.get(&cid)?;
            let head = city.queue.first()?;
            if city.owner != pid
                || city.pop < 3
                || !matches!(head, Item::Building { building } if g.building_is_family(*building, crate::name!("monument")))
                || g.item_invested_production(cid, head) > 0.0
                || plan.threatened_city == Some(cid)
                || self.hint_city_in_reach_of_war(g, pid, cid)
                || Self::early_settler_raider_near(g, city.pos)
                || Self::capital_watch_seen(g, pid, city.pos, capital_walls_before_the_surprise::CAPITAL_DOOR_TILES).next().is_some()
            {
                return None;
            }
            let item = BasicAi::first_campus_item_with_budget(g, pid, cid, MAX_NATIVE_CAMPUS_TURNS)?;
            let turns = g.host_production_turns(cid, &item)?;
            (turns.is_finite() && turns > 0.0 && turns <= MAX_NATIVE_CAMPUS_TURNS)
                .then_some((turns, cid, item))
        }).min_by(|a,b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        drop(memo);
        let Some((turns, city, item)) = best else {
            return;
        };
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Economy, Decision,
                "{} starts its first Campus in {turns:.0} host turns instead of a fresh Monument", g.cities[&city].name;
                "the safe native duel has four founded cities, existing culture, and a known science gap; committed work and final defence queues stay ahead");
        }
    }
}

#[cfg(test)]
mod tests;
