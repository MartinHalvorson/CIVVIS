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

    /// The Great Library, and by its own coin the Oracle, which costs 145 Production here
    /// and won 5 more of 100 games given away at turn 48 (error 2.0).
    pub(super) fn claim_the_great_library(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.claim_a_wonder(g, pid, plan, "exp_librule", "great_library", LATEST_START);
        self.claim_a_wonder(g, pid, plan, "exp_oracle", "oracle", 80);
        self.claim_a_wonder(g, pid, plan, "exp_oxford", "oxford_university", 135);
    }

    /// Oxford University brings two technologies at once, where research brings one a turn
    /// at most. Its civic comes ahead of what does not lead there once the Enlightenment,
    /// which opens the road to it, is known.
    pub(super) fn oxford_claim_wants_its_civic(&self, g: &Game, pid: usize) -> bool {
        let civics = &g.players[pid].civics;
        g.players[pid].counters.contains_key("exp_oxford")
            && g.turn <= 135
            && civics.contains(&crate::name!("the_enlightenment"))
            && !civics.contains(&crate::name!("urbanization"))
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && Self::the_space_race_decides(g, pid)
    }

    /// The city that finishes it soonest takes it, over a head that can wait.
    fn claim_a_wonder(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        coin: &str,
        claimed: &str,
        latest: u32,
    ) {
        if !g.players[pid].counters.contains_key(coin)
            || g.turn > latest
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || !Self::the_space_race_decides(g, pid)
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
        {
            return;
        }
        let is_it = |item: &Item| matches!(item, Item::Wonder { wonder, .. } if *wonder == claimed);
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
                   "{name} starts {claimed}";
                   "{turns:.0} turns; claimed ahead of a head that can wait");
        }
    }
}
