//! The opening's one strong soldier, for `outgunned-seat-opens-armed`.
//!
//! A city defends with the strongest land or naval soldier its owner ever
//! owned, less 10 (`Game::militia_or_garrison_strength`), so the first soldier
//! of a better tier strengthens every city at once and the second adds
//! nothing.

use super::{AdvancedAi, OPENING_ARCHERS};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::rules::UnitSpec;
use crate::think;

/// What the soldier must add to every city's strength.
pub(crate) const SOLDIER_LIFT: f64 = 5.0;

/// The claim's window, in standard turns: live turns 13 to 107 at Online.
pub(crate) const SOLDIER_FROM_STANDARD: u32 = 20;
pub(crate) const SOLDIER_UNTIL_STANDARD: u32 = 160;

/// The longest it may take to train, in standard turns: 13 live turns.
pub(crate) const SOLDIER_MAX_BUILD_STANDARD: u32 = 20;

impl AdvancedAi {
    /// The strongest soldier we ever owned, as our cities read it, while the
    /// opening asks for a better one: after Archery, the first shooters' tech.
    fn soldier_to_beat(&self, g: &Game, pid: usize) -> Option<f64> {
        let window = g.standard_duration(SOLDIER_FROM_STANDARD)
            ..=g.standard_duration(SOLDIER_UNTIL_STANDARD);
        (window.contains(&g.turn)
            && self.outgunned_by_the_difficulty(g, pid)
            && g.players[pid].techs.contains(&crate::name!("archery")))
        .then(|| Self::city_lift_basis(g, pid).0)
    }

    fn lifts_every_city(spec: &UnitSpec, best: f64) -> bool {
        spec.class == "military"
            && spec.domain.as_deref().unwrap_or("land") == "land"
            && spec.strength - best >= SOLDIER_LIFT
    }

    /// Train the soldier where it adds the most for the wait. A Settler keeps
    /// its queue; anything else keeps its progress. One at a time: the first
    /// to finish raises the bar for the next.
    pub(crate) fn claim_strong_soldier(&self, g: &mut Game, pid: usize) {
        let Some(best) = self.soldier_to_beat(g, pid) else {
            return;
        };
        let lifts = |unit: &Name| {
            g.rules
                .units
                .get(*unit)
                .is_some_and(|spec| Self::lifts_every_city(spec, best))
        };
        let cities = g.player_city_ids(pid);
        if cities.iter().any(
            |cid| matches!(g.cities[cid].queue.first(), Some(Item::Unit { unit }) if lifts(unit)),
        ) {
            return;
        }
        let units: Vec<Name> = g.rules.units.keys().copied().filter(lifts).collect();
        let longest = f64::from(g.standard_duration(SOLDIER_MAX_BUILD_STANDARD));
        let mut pick: Option<(f64, f64, u32, Name)> = None;
        for city in cities {
            let settler = Item::Unit {
                unit: crate::name!("settler"),
            };
            if g.cities[&city].queue.first() == Some(&settler) {
                continue;
            }
            let made = g.city_yields(city).production.max(0.5);
            for unit in &units {
                let item = Item::Unit { unit: *unit };
                if !g.can_produce(pid, city, &item) {
                    continue;
                }
                let left = g.item_cost_for_city(pid, city, &item)
                    - Game::saved_item_progress(&g.cities[&city], &item);
                let turns = (left / made).ceil().max(1.0);
                let value = (g.rules.units[*unit].strength - best) / (turns + 2.0);
                if turns <= longest && pick.is_none_or(|(old, ..)| value > old + 1e-9) {
                    pick = Some((value, turns, city, *unit));
                }
            }
        }
        let Some((_, turns, city, unit)) = pick else {
            return;
        };
        let item = Item::Unit { unit };
        // On the live board, Walls due within two turns finish first here too.
        if Self::finish_before_opening_archer(g, pid, city, &item, OPENING_ARCHERS) {
            return;
        }
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            let lift = g.rules.units[unit].strength - best;
            think!(self.journal(), Military, Decision,
                   "{} trains a {} to strengthen every city", g.cities[&city].name, crate::reasoning::plain(unit.as_str());
                   "outgunned-seat-opens-armed: every city defends with our strongest soldier ever, \
                    and this one is {lift:.0} stronger; ready in {turns:.0} turns");
        }
    }
}

#[cfg(test)]
#[path = "strong_soldier_tests.rs"]
mod tests;
