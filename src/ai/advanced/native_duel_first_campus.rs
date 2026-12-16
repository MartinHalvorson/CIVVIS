//! Start one short first Campus and keep it ahead of deferrable native duel queues.
//!
//! In Vietnam 001145Z the duel stayed at war from turn 36. On turn 56
//! one Settler was walking and a second was in training. The rear capital
//! ordered a third (six turns) ahead of its first Campus (five turns).
//! A prolonged war can defer this extra Settler, never a defender.

use super::*;

const FIRST_CAMPUS_CITIES: usize = 4;
const CAMPUS_DEBT_RATIO: f64 = 1.5;
const MAX_NATIVE_CAMPUS_TURNS: f64 = 8.0;
const CAMPUS_BEFORE_SETTLER_TURNS: f64 = 7.0;
const RESEARCH_PAYBACK_TURNS: i64 = 32;
const WAR_BEFORE_EXTRA_SETTLER: u32 = 10;

#[derive(Default)]
pub(super) struct NativeDuelFirstCampusQueues {
    idle: Vec<u32>,
    active: Option<(u32, Item)>,
}

impl AdvancedAi {
    /// Expanding native Deity and Immortal seats repeatedly started a new
    /// Monument despite being able to finish a first Campus in 5–8 turns.
    /// Cree t40, England t46 and Khmer t40 are examples. Broader Campus
    /// claims also displaced Settlers, Walls and siege on the same cohort.
    /// Read the board before the ordinary writers. A first start can trade
    /// only a fresh Monument in an idle queue. Once a short Campus is the
    /// observed head, a Monument claim should not undo that choice next turn.
    pub(super) fn native_duel_first_campus_queues(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> NativeDuelFirstCampusQueues {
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
            || g.max_turns as i64 - i64::from(g.turn) < RESEARCH_PAYBACK_TURNS
            || g.players[pid].gold_per_turn < 1.0
        {
            return NativeDuelFirstCampusQueues::default();
        }
        let Some(rival) = g
            .players
            .iter()
            .find(|p| p.id != pid && p.alive && !p.is_barbarian && !p.is_minor && !p.is_free_city)
        else {
            return NativeDuelFirstCampusQueues::default();
        };
        let cities = g.player_city_ids(pid);
        let at_war = g.is_at_war(pid, rival.id);
        if cities.len() < FIRST_CAMPUS_CITIES
            || !g.has_met(pid, rival.id)
            || (!at_war && plan.strategy == GrandStrategy::Recovery)
            || (at_war && !self.native_duel_spare_settler_in_war(g, pid))
            || !g.observed_yield_adjustments.contains_key(&rival.id)
            || !cities.iter().any(|cid| {
                g.cities[cid]
                    .buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("monument")))
            })
            || cities
                .iter()
                .any(|cid| g.city_has_district_family(&g.cities[cid], crate::name!("campus")))
        {
            return NativeDuelFirstCampusQueues::default();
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
            return NativeDuelFirstCampusQueues::default();
        }
        let active =
            cities
                .iter()
                .filter_map(|&cid| {
                    let city = &g.cities[&cid];
                    let item @ Item::District { district, .. } = city.queue.first()? else {
                        return None;
                    };
                    if g.district_family(*district) != "campus" {
                        return None;
                    }
                    if !self.native_duel_first_campus_city_safe(g, pid, cid, plan, at_war) {
                        return None;
                    }
                    let turns = g.host_production_turns(cid, item)?;
                    (turns.is_finite() && turns > 0.0 && turns <= MAX_NATIVE_CAMPUS_TURNS)
                        .then_some((turns, cid, item.clone()))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                .map(|(_, cid, item)| (cid, item));
        let idle = if Self::native_duel_has_campus(g, &cities) {
            Vec::new()
        } else {
            cities
                .into_iter()
                .filter(|cid| g.cities[cid].queue.is_empty())
                .collect()
        };
        NativeDuelFirstCampusQueues { idle, active }
    }

    fn native_duel_spare_settler_in_war(&self, g: &Game, pid: usize) -> bool {
        self.first_campus_before_the_settler
            && self
                .major_war_since
                .is_some_and(|since| g.turn.saturating_sub(since) >= WAR_BEFORE_EXTRA_SETTLER)
            && Self::early_settler_census(g, pid).0 > 0
    }

    fn native_duel_first_campus_city_safe(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        at_war: bool,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        city.owner == pid
            && city.pop >= 3
            && (!at_war
                || (city.hp >= CITY_MAX_HP
                    && city.wall_hp >= g.city_max_wall_hp(city)
                    && (city.last_attacked == 0 || g.turn.saturating_sub(city.last_attacked) > 4)))
            && plan.threatened_city != Some(cid)
            && !self.hint_city_in_reach_of_war(g, pid, cid)
            && !Self::early_settler_raider_near(g, city.pos)
            && Self::capital_watch_seen(
                g,
                pid,
                city.pos,
                capital_walls_before_the_surprise::CAPITAL_DOOR_TILES,
            )
            .next()
            .is_none()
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

    /// The T9 fleet already arms `first-campus-before-the-settler`, but not
    /// a broad Campus queue owner. Scythia v Brazil 20261203T064548Z t48
    /// chose a new four-turn Settler instead of a three-turn first Campus
    /// with four cities and another Settler already on the map. A broad
    /// Campus arm took the site but also changed its Archer queues. Give
    /// just the newly proposed spare Settler this native handoff instead.
    fn native_duel_first_campus_defers_settler(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        campus_turns: f64,
    ) -> bool {
        self.first_campus_before_the_settler
            && head == &Self::early_settler_item()
            && g.item_invested_production(cid, head) == 0.0
            && campus_turns.is_finite()
            && (0.0 < campus_turns && campus_turns <= CAMPUS_BEFORE_SETTLER_TURNS)
            && g.host_production_turns(cid, head)
                .is_some_and(|turns| turns.is_finite() && turns > 2.0 && turns > campus_turns)
            && Self::early_settler_census(g, pid).0 > 0
    }

    pub(super) fn claim_native_duel_first_campus(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        queues: &NativeDuelFirstCampusQueues,
    ) {
        if queues.active.is_none() && queues.idle.is_empty() {
            return;
        }
        // A declaration or a Settler founding during this plan can close
        // the window between the opening snapshot and the queue choice.
        let at_war = g.players.iter().any(|p| {
            p.id != pid
                && p.alive
                && !p.is_minor
                && !p.is_barbarian
                && !p.is_free_city
                && g.is_at_war(pid, p.id)
        });
        if at_war && !self.native_duel_spare_settler_in_war(g, pid) {
            return;
        }
        if let Some((cid, campus)) = &queues.active {
            // Keep the original head, not a paused foundation or a new site.
            // A Monument's banked hammers remain available afterward. A new
            // Trader may wait for the Campus only if another route is already
            // earning. The first route and paid Traders retain their priority.
            let routine_replacement =
                g.cities
                    .get(cid)
                    .and_then(|c| c.queue.first())
                    .is_some_and(|item| match item {
                        Item::Building { building } if !at_war => {
                            g.building_is_family(*building, crate::name!("monument"))
                        }
                        Item::Unit { unit } if !at_war && *unit == "trader" => {
                            g.active_routes(pid) > 0
                                && g.item_invested_production(*cid, item) <= 0.0
                        }
                        Item::Unit { unit } if *unit == "settler" => {
                            g.host_production_turns(*cid, campus).is_some_and(|turns| {
                                self.native_duel_first_campus_defers_settler(
                                    g, pid, *cid, item, turns,
                                )
                            })
                        }
                        _ => false,
                    });
            if routine_replacement
                && self.native_duel_first_campus_city_safe(g, pid, *cid, plan, at_war)
                && g.apply(
                    pid,
                    &Action::Produce {
                        city: *cid,
                        item: campus.clone(),
                    },
                )
                .is_ok()
            {
                think!(self.journal(), Economy, Decision,
                    "{} keeps the first Campus ahead of a routine queue change", g.cities[cid].name;
                    "native production already confirmed this short Campus; the displaced item can follow afterward");
            }
            return;
        }
        if queues.idle.is_empty() || Self::native_duel_has_campus(g, &g.player_city_ids(pid)) {
            return;
        }
        let memo = g.query_memo();
        let best = queues
            .idle
            .iter()
            .filter_map(|&cid| {
                let city = g.cities.get(&cid)?;
                let head = city.queue.first()?;
                let monument = matches!(head, Item::Building { building }
                if g.building_is_family(*building, crate::name!("monument")));
                if (at_war && monument)
                    || (!monument && head != &Self::early_settler_item())
                    || g.item_invested_production(cid, head) != 0.0
                    || !self.native_duel_first_campus_city_safe(g, pid, cid, plan, at_war)
                {
                    return None;
                }
                let item =
                    BasicAi::first_campus_item_with_budget(g, pid, cid, MAX_NATIVE_CAMPUS_TURNS)?;
                let turns = g.host_production_turns(cid, &item)?;
                ((turns.is_finite() && turns > 0.0 && turns <= MAX_NATIVE_CAMPUS_TURNS)
                    && (monument
                        || (self
                            .native_duel_first_campus_defers_settler(g, pid, cid, head, turns)
                            && !Self::empire_has_a_campus(g, pid))))
                .then_some((turns, cid, item, monument))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        drop(memo);
        let Some((turns, city, item, monument)) = best else {
            return;
        };
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            let displaced = if monument {
                "Monument"
            } else {
                "follow-up Settler"
            };
            think!(self.journal(), Economy, Decision,
                "{} starts its first Campus in {turns:.0} host turns instead of a fresh {displaced}", g.cities[&city].name;
                "the safe native duel has four founded cities, existing culture, and a known science gap; committed work and final defence queues stay ahead");
        }
    }
}

#[cfg(test)]
mod tests;
