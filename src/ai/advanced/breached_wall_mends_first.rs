//! `breached-wall-mends-first` (opt-in): a city whose outer wall is broken
//! mends it before it builds anything else, as soon as the game offers the
//! repair and while that takes no more than [`MEND_WITHIN_TURNS`] turns.
//!
//! **Why (91 live Deity games, 2026-12-18..24).** Walls never heal by
//! themselves. Three turns after the last blow the city is offered Repair
//! Outer Defenses, which mends [`WALL_PER_PRODUCTION`] points of wall for one
//! of Production: the whole of Ancient Walls for 10. The offer was left open
//! five turns or more in 131 of 349 cases. Of 262 cities lost, 99 had the offer
//! in their last 25 turns, and 49 of them were still missing a quarter or more
//! of the wall when it was last made, 13 of them all of it.
//!
//! The governor does price the repair, but the writers that follow it do not
//! know about it. In `civvis-t12-20261224T200507Z` (out on turn 63) it was
//! chosen on turn 52 and an Archer took the queue back within the turn; on
//! turns 51, 54 and 58 the queue went to a Settler. So this is asked last.
//!
//! **What keeps its place.** Work that finishes this turn, a repair already at
//! the head, and a Wonder or a launch while no enemy is in reach of the city.
//! Everything else is put aside with its progress kept.

use super::AdvancedAi;
use crate::game::{Action, Game, Item};
use crate::think;

/// Points of wall one point of Production mends
/// (`COMBAT_HEAL_CITY_OUTER_DEFENSES`). The host's quote is lower than what it
/// takes at Online speed, so the turns are counted from this.
pub(crate) const WALL_PER_PRODUCTION: f64 = 10.0;

/// The share of the wall that has to be missing.
pub(crate) const BREACH: f64 = 0.10;

/// The longest a repair may hold the queue.
pub(crate) const MEND_WITHIN_TURNS: f64 = 3.0;

impl AdvancedAi {
    /// Put the repair at the head of every city that should mend its wall now.
    /// Asked after every other writer of the queues.
    pub(super) fn claim_breached_wall_repairs(&self, g: &mut Game, pid: usize) {
        if !self.breached_wall_mends_first {
            return;
        }
        for city in g.player_city_ids(pid) {
            let Some((missing, turns)) = self.breach_to_mend(g, pid, city) else {
                continue;
            };
            let item = Self::outer_wall_repair();
            if g.apply(pid, &Action::Produce { city, item }).is_ok() {
                think!(self.journal(), Military, Decision,
                       "Mending the walls of {}", g.cities[&city].name;
                       "breached-wall-mends-first: {missing} points of wall missing, \
                        mended in {turns:.0} turns");
            }
        }
    }

    fn outer_wall_repair() -> Item {
        Item::Project {
            project: crate::name!("repair_outer_defenses"),
        }
    }

    /// The wall `city` is missing and the turns it takes to mend, where the
    /// repair should take the queue.
    fn breach_to_mend(&self, g: &Game, pid: usize, city: u32) -> Option<(i32, f64)> {
        let site = g.cities.get(&city)?;
        let whole = g.city_max_wall_hp(site);
        let missing = whole - site.wall_hp;
        if whole <= 0 || f64::from(missing) < BREACH * f64::from(whole) {
            return None;
        }
        let repair = Self::outer_wall_repair();
        if site.queue.first() == Some(&repair) || !g.can_produce(pid, city, &repair) {
            return None;
        }
        let made = g.city_yields(city).production.max(0.5);
        let turns = (f64::from(missing) / (WALL_PER_PRODUCTION * made)).ceil();
        if turns > MEND_WITHIN_TURNS {
            return None;
        }
        if let Some(head) = site.queue.first() {
            if g.item_remaining_cost_for_city(pid, city, head)
                <= g.city_production_for_item(city, head)
            {
                return None;
            }
            let a_race = matches!(head, Item::Wonder { .. })
                || super::royal_society_feeds_the_launch::is_space_project_head(Some(head));
            if a_race && !self.hint_city_in_reach_of_war(g, pid, city) {
                return None;
            }
        }
        Some((missing, turns))
    }
}

#[cfg(test)]
mod tests;
