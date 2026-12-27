//! `near-done-work-finishes` (opt-in): a head a production writer displaced
//! this turn goes back to the head when it finishes within two turns.
//!
//! **Why (live, 39 Immortal games with `saved-work-is-seen`, 2026-11-03).**
//! The host now reports every paused item's saved work. Of 1,204 items
//! paused, 47% of the saved work sat in items within two turns of finishing
//! when they were paused (177 items within one turn, 257 within two). In the
//! war games, 85% of the lane, `saved-work-is-seen` left stranded work
//! unchanged (5.0% vs 5.2% of city production): 71% of the paused-work
//! city-turns were in undamaged cities outside Recovery, so no resume gate
//! applied. The claims and governors displace the head every turn ("ahead
//! of X (it keeps its progress)"), and the resume path only ever sees an
//! empty queue.
//!
//! **The rule.** The head each city held before any production writer ran
//! is noted. After every ordinary writer (right after
//! `paused-district-finishes`, before the pad holds, the declaration
//! response and the defence handoffs), a city whose head changed gets the
//! old head back when it is still producible, holds saved work and finishes
//! within [`NEAR_DONE_MAX_TURNS`]. The displacing item then follows it, a
//! turn or two later, with the overflow.
//!
//! **Never** under Recovery, in a threatened city or one attacked within
//! four turns. Never when the displacing item is a soldier, a Settler, a
//! defence building (`outer_defense`), a Holy Site or Shrine (the Prophet
//! race), a Spaceport, a Wonder or any project (age-closer-2, Great Person and
//! space projects run against deadlines). Scythia uses the same safe handoff
//! for a half-paid training pair three turns from delivery, even without the
//! ordinary near-done treatment. The urgent replacements still win.

use super::*;

/// A displaced head that finishes within this many turns goes back.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn NEAR_DONE_MAX_TURNS() -> f64 { crate::ai::knobs::f(1090, 2.0) }

/// A city attacked within this many turns keeps its new head.
#[allow(non_snake_case)]
#[inline(always)]
fn NEAR_DONE_ATTACK_MEMORY() -> u32 { crate::ai::knobs::u(1089, 4) }

impl AdvancedAi {
    /// The ordinary heads and Scythia's trained pairs before any writer runs.
    pub(super) fn near_done_heads(&self, g: &Game, pid: usize) -> BTreeMap<u32, Item> {
        if !self.near_done_work_finishes && !g.owns_civ_unique(pid, "Scythia") {
            return BTreeMap::new();
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let item = g.cities[&cid].queue.first()?;
                (self.near_done_work_finishes || Self::is_scythian_pair(g, pid, item))
                    .then(|| (cid, item.clone()))
            })
            .collect()
    }

    fn is_scythian_pair(g: &Game, pid: usize, item: &Item) -> bool {
        matches!(item, Item::Unit { unit } if g.has_scythian_training_copy(pid, *unit))
    }

    /// Whether a displacing item runs against a deadline or a threat, so the
    /// displaced head never takes the queue back from it.
    pub(super) fn near_done_displacer_is_urgent(g: &Game, item: &Item) -> bool {
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                *unit == "settler"
                    || g.rules
                        .units
                        .get(unit)
                        .is_none_or(|spec| spec.class == "military")
            }
            Item::Building { building } => *building == "shrine" || g.rules.is_wall(*building),
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                family == "spaceport" || family == "holy_site"
            }
            _ => true,
        }
    }

    /// Whether `claim_near_done_work_finishes` would immediately put `head`
    /// back over a non-urgent routine claim (such as a Builder or Trader),
    /// wasting a one-per-turn empire claim on `cid` instead of routing it to
    /// another city (observed in Game 4 on `p2` Utrecht t73 and `p3` Changsha
    /// t75).
    pub(super) fn near_done_head_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        if plan.strategy == GrandStrategy::Recovery || plan.threatened_city == Some(cid) {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid {
            return false;
        }
        let attacked = city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= NEAR_DONE_ATTACK_MEMORY();
        let invested = g.item_invested_production(cid, head);
        if attacked || invested <= 0.0 || !g.can_produce(pid, cid, head) {
            return false;
        }
        let turns = self.production_build_turns(g, pid, cid, head);
        if !turns.is_finite() {
            return false;
        }
        let finishing_ordinary = self.near_done_work_finishes && turns <= NEAR_DONE_MAX_TURNS();
        let finishing_pair = turns <= 3.0
            && Self::is_scythian_pair(g, pid, head)
            && g.players[pid].gold_per_turn >= 0.0
            && invested >= 0.5 * g.item_cost_for_city(pid, cid, head);
        finishing_ordinary || finishing_pair
    }

    pub(super) fn claim_near_done_work_finishes(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        heads: &BTreeMap<u32, Item>,
    ) {
        if heads.is_empty() || plan.strategy == GrandStrategy::Recovery {
            return;
        }
        for (cid, item) in heads {
            let Some(city) = g.cities.get(cid) else {
                continue;
            };
            if city.owner != pid {
                continue;
            }
            let Some(current) = city.queue.first().cloned() else {
                continue;
            };
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= NEAR_DONE_ATTACK_MEMORY();
            let invested = g.item_invested_production(*cid, item);
            if current == *item
                || attacked
                || plan.threatened_city == Some(*cid)
                || Self::near_done_displacer_is_urgent(g, &current)
                || !g.can_produce(pid, *cid, item)
                || invested <= 0.0
            {
                continue;
            }
            let turns = self.production_build_turns(g, pid, *cid, item);
            let finishing_ordinary = self.near_done_work_finishes && turns <= NEAR_DONE_MAX_TURNS();
            let finishing_pair = turns <= 3.0
                && Self::is_scythian_pair(g, pid, item)
                && g.players[pid].gold_per_turn >= 0.0
                && invested >= 0.5 * g.item_cost_for_city(pid, *cid, item);
            if !turns.is_finite() || !(finishing_ordinary || finishing_pair) {
                continue;
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: *cid,
                    item: item.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            if self.journal().wants(crate::reasoning::Level::Decision) {
                let city_name = g.cities[cid].name.clone();
                think!(self.journal(), Economy, Decision,
                    "{} finishes {} before {}", city_name,
                    Self::plain_item(item), Self::plain_item(&current);
                    "{}: about {turns:.1} turns left on the displaced head; the displacing item follows it (it keeps its progress)",
                    if finishing_pair { "Scythia's half-paid training pair" } else { "near-done-work-finishes" });
            }
        }
    }
}

#[cfg(test)]
mod tests;
