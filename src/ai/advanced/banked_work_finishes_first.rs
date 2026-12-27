//! A Builder a turn from done and a Settler two turns from done finish first
//! (inside `gold-buys-the-opening-builder`, so a person's game only).
//!
//! **Why (owner's hot seat game `p5-pericles-20261204T0221Z`, seat p2,
//! Macedon, Online speed; replayed in real Civilization VI from its turn-24
//! save with the decider of main `176f4d02`, run
//! `settle-check-new-20261204T0636Z`, 2026-12-03).** Pella's build menu
//! showed a Builder with 23 of 25 Production paid on every turn from 24 to 45
//! and a Settler with 42 of 55 paid from turn 24 to 33. Neither was resumed:
//! the Builder never (no Builder, no improved tile and a capital of two or
//! three people at turn 45, a turn a Standard game reaches at 90), the Settler
//! after five turns behind a fresh Monument. The resume paths that exist ask
//! for an empty queue (`BasicAi::resume_nearly_done_builder`) or a full
//! health capital at peace with a Monument or Granary at the head
//! (`banked_first_backlog_builder`), and here every empty queue went to a
//! claim first: the Archer, the capital's Monument, the Settler floor, the
//! Walls. `near-done-work-finishes` returns only a head displaced on the
//! same turn.
//!
//! **The rule.** After every ordinary production writer and before the
//! defence handoffs, a city of ours at full health that is not threatened,
//! attacked within four turns or about to be struck, outside Recovery:
//!
//! * a Builder with at least half its cost paid that finishes this turn takes
//!   the head from anything but a Settler that does not itself finish this
//!   turn, while the empire has land left to improve;
//! * a Settler with at least half its cost paid that finishes within
//!   [`BANKED_SETTLER_MAX_TURNS`] turns takes the head from an ordinary item
//!   (never a soldier, a defence, a Wonder, a Shrine or a project), while no
//!   Settler of ours is walking or training and the plan still wants cities.
//!
//! The displaced head keeps its progress and follows a turn or two later.
//!
//! **A Settler in training is never displaced (real game
//! `settle-check-v2_10-20261204T0759Z`, the same seat from the owner's turn-10
//! save).** The first version put the Builder ahead of the opening book's
//! Settler on turn 10. The host kept the Settler (`order_failed`,
//! `producing=UNIT_SETTLER`), and on turn 11 the decider read that Settler as
//! a head it had not ordered, released it and trained a Slinger over it: the
//! Settler came out a turn later than with no rule at all and the second
//! city two turns later. The paid first Builder's own rule already orders a
//! Builder and a held Settler (`BasicAi::resume_nearly_done_builder`, #6476).
//! One try per paid amount: a bank the host still shows unchanged on a later
//! turn was not taken, and the city is left to its other writers until the
//! amount moves.

use super::*;

/// A banked Settler this many turns from done takes the queue.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn BANKED_SETTLER_MAX_TURNS() -> f64 { crate::ai::knobs::f(85, 2.0) }
/// The share of its cost an item must hold to count as nearly done.
#[allow(non_snake_case)]
#[inline(always)]
fn BANKED_MIN_SHARE() -> f64 { crate::ai::knobs::f(84, 0.5) }
/// A city attacked within this many turns keeps its head.
#[allow(non_snake_case)]
#[inline(always)]
fn BANKED_ATTACK_MEMORY() -> u32 { crate::ai::knobs::u(82, 4) }

impl AdvancedAi {
    /// The Production already paid toward `item` in `cid`: the host's saved
    /// work on a mirrored board (the build menu's own row), or the city's
    /// bank in the engine's own games.
    fn banked_work(g: &Game, cid: u32, item: &Item) -> f64 {
        let key = Game::item_progress_key(item);
        let host = g
            .host_saved_work
            .get(&cid)
            .and_then(|bank| bank.get(&key))
            .copied()
            .unwrap_or(0.0);
        let modeled = g.cities[&cid]
            .production_progress
            .get(&key)
            .copied()
            .unwrap_or(0.0);
        host.max(modeled)
    }

    /// Turns until `item` with `banked` Production paid is done in `cid`:
    /// the host's own quote on a mirrored board, else the rest of the cost
    /// over the city's Production. `None` when the city produces nothing.
    fn banked_turns_left(g: &Game, pid: usize, cid: u32, item: &Item, banked: f64) -> Option<f64> {
        let quote = (!g.host_observed.is_empty())
            .then(|| g.host_production_turns(cid, item))
            .flatten();
        if let Some(turns) = quote {
            return (turns > 0.0).then_some(turns);
        }
        let rate = g.city_yields(cid).production;
        (rate > 0.0).then(|| {
            ((g.item_cost_for_city(pid, cid, item) - banked).max(0.0) / rate)
                .ceil()
                .max(1.0)
        })
    }

    /// See the module note. Exact no-op while `gold-buys-the-opening-builder`
    /// is off.
    pub(super) fn claim_banked_work_finishes_first(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.gold_buys_the_opening_builder || plan.strategy == GrandStrategy::Recovery {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        self.banked_work_tried
            .retain(|(cid, _), _| city_ids.contains(cid));
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let visible = g.player_vision_frame(pid);
        for cid in city_ids.iter().copied() {
            let city = &g.cities[&cid];
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= BANKED_ATTACK_MEMORY();
            if attacked
                || city.hp < CITY_MAX_HP()
                || plan.threatened_city == Some(cid)
                || Self::imminent_city_attack(g, pid, cid, &visible)
            {
                continue;
            }
            let head = city.queue.first().cloned();
            // A head that itself finishes this turn keeps the queue; the
            // banked item is asked again next turn.
            if head.as_ref().is_some_and(|head| {
                g.item_invested_production(cid, head) > 0.0
                    && self.production_build_turns(g, pid, cid, head) <= 1.0
            }) {
                continue;
            }
            for item in [&builder, &settler] {
                if head.as_ref() == Some(item) {
                    continue;
                }
                let is_builder = item == &builder;
                let banked = Self::banked_work(g, cid, item);
                let cost = g.item_cost_for_city(pid, cid, item);
                if banked <= 0.0 || banked >= cost || banked < BANKED_MIN_SHARE() * cost {
                    continue;
                }
                let Some(turns) = Self::banked_turns_left(g, pid, cid, item, banked) else {
                    continue;
                };
                let wanted = if is_builder {
                    // A Settler in training keeps its head: see the module note.
                    turns <= 1.0
                        && head.as_ref() != Some(&settler)
                        && BasicAi::has_builder_work(g, pid)
                } else {
                    turns <= BANKED_SETTLER_MAX_TURNS()
                        && head
                            .as_ref()
                            .is_none_or(|head| !Self::near_done_displacer_is_urgent(g, head))
                        && self.counts(g, pid).settlers == 0
                        && city_ids.len() < plan.desired_cities
                };
                if !wanted || !g.can_produce(pid, cid, item) {
                    continue;
                }
                // One try per paid amount: see the module note.
                let key = (cid, Game::item_progress_key(item));
                if self
                    .banked_work_tried
                    .get(&key)
                    .is_some_and(|(turn, paid)| g.turn > *turn && banked <= *paid + 1e-6)
                {
                    continue;
                }
                let modeled_paid = g.item_invested_production(cid, item);
                if g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: item.clone(),
                    },
                )
                .is_err()
                {
                    continue;
                }
                // The board's bank may not hold the host's saved work: the
                // forecast counts it once.
                let city = g.cities.get_mut(&cid).expect("produced in an owned city");
                city.production += (banked - modeled_paid).max(0.0);
                self.banked_work_tried.insert(key, (g.turn, banked));
                if self.journal().wants(crate::reasoning::Level::Decision) {
                    let city_name = g.cities[&cid].name.clone();
                    let after = head
                        .as_ref()
                        .map_or_else(|| "an idle queue".to_string(), Self::plain_item);
                    think!(self.journal(), Cities, Decision,
                           "{} finishes its banked {} first", city_name, Self::plain_item(item);
                           "gold-buys-the-opening-builder: {banked:.0} of its {cost:.0} Production \
                            is paid and it is {turns:.0} turn(s) from done, ahead of {after} \
                            (it keeps its progress)");
                }
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;
