//! Among ten or more a Science seat builds the Great Library as soon as it can.
//!
//! Its second half pays a Eureka each time a rival recruits a Great Scientist, some
//! 22 times a game from turn 58 at a league table of ten. Given away, that won 11
//! more of 100 games for the seats that race for space (error 2.2, 400 maps). The
//! scorer prices only the first half, the early technologies still missing.
//!
//! EXPERIMENT: by coin, see `game/exp_gifts.rs`.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::think;

/// The last turn it is started: half the Scientists are gone by then.
const LATEST_START: u32 = 100;
/// The most turns a city may need for it.
const LONGEST: f64 = 22.0;
/// Turns a city whose queue may not be broken counts as further away.
const BUSY: f64 = 3.0;

impl AdvancedAi {
    /// Its civic comes right after the first government: at t50 the median seat had it,
    /// and the holders were paid 14 of the 22 Eurekas.
    pub(super) fn library_claim_wants_drama(&self, g: &Game, pid: usize) -> bool {
        g.players[pid].counters.contains_key("exp_librule")
            && g.turn <= LATEST_START
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && Self::the_space_race_decides(g, pid)
            && !(g.players[pid].civics).contains(&crate::name!("drama_poetry"))
    }

    /// The city that finishes it soonest takes it, over a head that can wait.
    pub(super) fn claim_the_great_library(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !g.players[pid].counters.contains_key("exp_librule")
            || g.turn > LATEST_START
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || !Self::the_space_race_decides(g, pid)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
        {
            return;
        }
        let library = crate::name!("great_library");
        let is_it = |item: &Item| matches!(item, Item::Wonder { wonder, .. } if *wonder == library);
        let cities = g.player_city_ids(pid);
        if cities.len() < 3
            || cities
                .iter()
                .any(|city| g.cities[city].queue.first().is_some_and(is_it))
        {
            return;
        }
        let mut best: Option<(f64, bool, u32, Item)> = None;
        {
            let _memo = g.query_memo();
            for cid in cities {
                let production = g.city_yields(cid).production.max(0.5);
                let busy = g.cities[&cid].queue.first().is_some_and(|head| match head {
                    Item::Project { .. } => false,
                    Item::Unit { unit } if *unit == "settler" => true,
                    _ => !Self::duel_bargain_may_displace(g, pid, cid, head),
                });
                for item in g.producible_items(pid, cid) {
                    if !is_it(&item) {
                        continue;
                    }
                    let turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                    let waits = turns + if busy { BUSY } else { 0.0 };
                    if turns <= LONGEST && best.as_ref().is_none_or(|(old, ..)| waits < *old) {
                        best = Some((waits, busy, cid, item));
                    }
                }
            }
        }
        let Some((turns, false, city, item)) = best else {
            return;
        };
        let name = g.cities[&city].name.clone();
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Cities, Decision,
                   "{name} starts the Great Library";
                   "{turns:.0} turns; it pays a Eureka for each Great Scientist a rival recruits");
        }
    }
}
