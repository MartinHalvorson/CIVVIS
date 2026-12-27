//! A Spy goes to guard our own Spaceport.
//!
//! A Science seat keeps one Spy at home on Counterspy, but only a Spy that
//! already stood in the Spaceport's city was ever given the post: nothing sent
//! one there. In the filmed game `rhai5-ffa-20261225T120025Z` seat 2 finished
//! its pad on turn 127, a new Spy stood idle in another of its cities on turn
//! 129 and left for a rival's, and on turn 142 an Inca Spy pillaged the pad
//! with the Moon Landing at 521 of 750. The pad was out until turn 147.
//!
//! In the Hot Seat games against RHAI v5 of 2026-12-17 to 25, 21 seats had a
//! Spaceport and six ever had a Counterspy at it. A pad with one was pillaged
//! on 3 of 265 turns, a pad without on 12 of 561. All five Disrupt Rocketry
//! missions the host reported against our pads, three of them successful, met
//! no Spy of ours.
//!
//! While the seat plays for Science and no Spy of ours holds or travels to a
//! city of ours with a Spaceport, one idle Spy goes to such a city, the one
//! building for the space race first. A Spy at home goes before one abroad,
//! and a Spy in a space racer's city is left to its disruption. The home
//! Counterspy order in `advanced/diplomacy.rs` then keeps it there.
//!
//! Live Game 5 (`rhai5-ffa-20261227T140851Z` seat 5 Khmer, turns 173–195)
//! exposed the remaining gap: when we lead the Space Race (no rival has
//! Rocketry yet, so `science-denial-trains-spies` stands down) and existing
//! Spies are busy or captured abroad, nothing claimed a city queue to train
//! a home Counterspy even with open Spy capacity. Angkor Wat stood unguarded
//! for 15 turns until Gaul's Spy ran Disrupt Rocketry on turn 188, pillaging
//! the launch pad during Mars Colony. Under `plays_planning_rules()`,
//! `claim_queue_for_spaceport_guard` trains one Counterspy in the fastest safe
//! non-Spaceport city whenever a standing Spaceport is uncovered, no idle Spy
//! can take the post, and Spy capacity is open.

use super::*;

/// Turns since a city was last attacked under which it keeps its queue.
const GUARD_SPY_ATTACK_MEMORY: u32 = 4;

impl AdvancedAi {
    /// Whether our Science seat holds at least one standing Spaceport with no
    /// Spy covering or heading to any Spaceport city, has no idle Spy ready to
    /// take the post, and still has open Spy capacity.
    pub(super) fn needs_spaceport_guard_spy(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.strategy != GrandStrategy::Science
            || !g.victory_conditions.science
            || self.spy_losses_pause_training(g)
        {
            return false;
        }
        let capacity = g.spy_capacity(pid).max(0) as usize;
        if capacity == 0 || g.spy_agents(pid) >= capacity {
            return false;
        }
        let pads: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::holds_a_spaceport(g, *cid))
            .collect();
        if pads.is_empty()
            || pads
                .iter()
                .any(|cid| Self::spy_post_is_covered(g, pid, *cid))
        {
            return false;
        }
        // If an idle Spy is already available to take the post this turn,
        // let `spaceport_guard_post` move it instead of training another.
        let racers = self.denial_spy_racers(g, pid);
        self.spaceport_guard_post(g, pid, plan, &racers).is_none()
    }

    /// Keep a running home Counterspy at the head of its queue while a
    /// standing Spaceport remains uncovered and Spy capacity is still open.
    pub(super) fn spaceport_guard_spy_committed(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !matches!(item, Item::Unit { unit } if unit == "spy")
            || !self.needs_spaceport_guard_spy(g, pid, plan)
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        city.queue.first() == Some(item)
            && plan.threatened_city != Some(cid)
            && !(city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= GUARD_SPY_ATTACK_MEMORY)
            && Self::production_commitment_is_legal(g, pid, cid, item)
    }

    /// Claim one safe non-Spaceport city queue for a home Counterspy when a
    /// standing Spaceport is uncovered, no idle Spy can take the post, no Spy
    /// is already queued, and Spy capacity is open.
    pub(super) fn claim_queue_for_spaceport_guard(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.needs_spaceport_guard_spy(g, pid, plan) {
            return;
        }
        let spy = Item::Unit {
            unit: crate::name!("spy"),
        };
        let city_ids = g.player_city_ids(pid);
        if city_ids
            .iter()
            .any(|cid| g.cities[cid].queue.contains(&spy))
        {
            return;
        }
        let best = city_ids
            .into_iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                let attacked = city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= GUARD_SPY_ATTACK_MEMORY;
                let busy_with_space = Self::holds_a_spaceport(g, *cid)
                    || Self::city_has_spaceport_foundation(g, *cid)
                    || city.queue.iter().any(|item| {
                        Self::space_race_item(g, item)
                            || matches!(
                                item,
                                Item::District { district, .. }
                                    if g.district_family(*district) == "spaceport"
                            )
                    });
                let head_ok = city.queue.first().is_none_or(|head| {
                    Self::spy_displaces(g, head)
                        && !matches!(head, Item::Unit { unit } if *unit == "builder")
                });
                plan.threatened_city != Some(*cid)
                    && !attacked
                    && !busy_with_space
                    && head_ok
                    && g.can_produce(pid, *cid, &spy)
            })
            .max_by(|a, b| {
                g.city_yields(*a)
                    .production
                    .total_cmp(&g.city_yields(*b).production)
                    .then_with(|| b.cmp(a))
            });
        let Some(city) = best else {
            return;
        };
        let production = g.city_yields(city).production;
        let city_name = g.cities[&city].name.clone();
        if g.apply(pid, &Action::Produce { city, item: spy }).is_ok() {
            *g.players[pid]
                .counters
                .entry("spaceport_guard_spies_trained".to_string())
                .or_insert(0) += 1;
            think!(self.journal(), Military, Decision,
                "{city_name} trains a Counterspy to guard our Spaceport";
                "home-counterspy: standing Spaceport has no Spy covering it and Spy capacity is open ({production:.0} Production a turn here)");
        }
    }

    /// The Spy to send home and the Spaceport city it guards.
    pub(super) fn spaceport_guard_post(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        racers: &BTreeSet<usize>,
    ) -> Option<(u32, u32)> {
        if plan.strategy != GrandStrategy::Science || !g.victory_conditions.science {
            return None;
        }
        let pads: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| Self::holds_a_spaceport(g, *cid))
            .collect();
        if pads.is_empty()
            || pads
                .iter()
                .any(|cid| Self::spy_post_is_covered(g, pid, *cid))
        {
            return None;
        }
        let post = pads.into_iter().max_by_key(|cid| {
            let city = &g.cities[cid];
            let races = city
                .queue
                .first()
                .is_some_and(|item| Self::space_race_item(g, item));
            (races, city.pop, std::cmp::Reverse(*cid))
        })?;
        let owner_of_post = |spy: &crate::game::Spy| {
            spy.city
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.owner)
        };
        let spy = g
            .spies
            .values()
            .filter(|spy| {
                spy.owner == pid
                    && spy.captured_by.is_none()
                    && spy.mission.is_none()
                    && spy.ready_turn <= g.turn
                    && !(self.spy_mission_patience && self.spy_orders_until.contains_key(&spy.id))
                    && owner_of_post(spy).is_none_or(|owner| !racers.contains(&owner))
            })
            .min_by_key(|spy| (owner_of_post(spy) != Some(pid), spy.id))?;
        Some((spy.id, post))
    }

    /// Whether a city holds a Spaceport of any civilization's kind.
    pub(super) fn holds_a_spaceport(g: &Game, cid: u32) -> bool {
        g.cities.get(&cid).is_some_and(|city| {
            city.districts
                .keys()
                .any(|district| g.district_family(*district) == "spaceport")
        })
    }
}

#[cfg(test)]
mod tests;
