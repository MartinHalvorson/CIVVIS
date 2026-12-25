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

use super::*;

impl AdvancedAi {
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
