//! At a league table of ten a seat that plays for Science lays its Industrial Zones and
//! Aqueducts out for each other (2026-12-31).
//!
//! The league's best players put two Industrial Zones between two Aqueducts: each zone earns
//! 2 points from each, the Craftsmen double them and a coal plant pays them again. Our
//! payback list ([`returns`](super::returns)) has no Dam in it and counts an Aqueduct by its
//! Housing alone, so a zone of ours earned 2.3 points on turn 80 and 2.9 on turn 100, where
//! the players show 5 to 7. Two points more a district, given away, won 17.8 more of 100
//! games.
//!
//! - A zone, an Aqueduct or a Dam goes to the plot of its city where they pay each other
//!   most, foundations and what could still be built counted
//!   (`game/adjacency/zone_layout.rs`).
//! - A city builds the Aqueduct or the Dam once that pays within 30 turns and sooner than
//!   anything else it could build ([`AdvancedAi::claim_the_zone_supports`]).
//!
//! Each Science or free seat of 1,000 league maps was dealt the rule by a coin of its own
//! and compared with the others at its table: 4.0 more wins of 100 (z 2.7), with 5% more
//! Production on turn 100 and on turn 125. `docs/VICTORY_GENES.md`, section 12, has the
//! table. It answers where it was measured: the seats of
//! [`AdvancedAi::plays_the_league_space_race`].

use super::returns::{cheer, item_return, Return, Works, LEARNING};
use super::ATTACK_MEMORY;
use crate::ai::advanced::{AdvancedAi, StrategicPlan};
use crate::ai::BasicAi;
use crate::game::{Action, Game, Item};
use crate::think;

/// The longest payback, in Online turns.
const PAID_WITHIN: f64 = 30.0;
/// The last turn one is begun: a league game ends near turn 150.
const LAST_START: u32 = 125;
/// Housing short of which one more point still speeds growth.
const TIGHT_HOUSING: f64 = 2.0;

impl AdvancedAi {
    /// Name this seat to its planning copy, so that its Industrial Zones, Aqueducts and Dams
    /// are ordered on the plots where they pay each other most.
    pub(in crate::ai::advanced) fn lay_out_the_zones(&self, g: &mut Game, pid: usize) {
        let seat = (self.plays_the_league_space_race(g, pid)).then_some(pid);
        if g.zone_layout_for != seat {
            g.zone_layout_for = seat;
            // EXPERIMENT: what the copy counts for a district may differ from the game.
            g.board_written();
        }
    }

    /// The Aqueduct or Dam of `cid` that serves an Industrial Zone, and what it returns.
    fn zone_support_of(
        g: &Game,
        pid: usize,
        cid: u32,
        family: &str,
        learning: f64,
    ) -> Option<(Item, Return)> {
        let district = BasicAi::civ_district(g, pid, family);
        let (support, pos) = g
            .district_sites(cid, district)
            .into_iter()
            .map(|pos| (g.zone_support_production(pid, pos), pos))
            .filter(|(support, _)| *support > 0.0)
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
        let item = Item::District { district, pos };
        if !g.can_produce(pid, cid, &item) {
            return None;
        }
        let mut gain = support;
        if g.city_housing_headroom(&g.cities[&cid]) < TIGHT_HOUSING {
            gain += 3.0;
        }
        let amenity = g.rules.districts[district].amenity;
        if amenity > 0.0 {
            gain += cheer(g, cid, amenity, learning);
        }
        let cost = g.item_remaining_cost_for_city(pid, cid, &item).max(1.0);
        Some((item, Return { gain, cost }))
    }

    /// One city a turn, the one whose Aqueduct or Dam pays soonest, idle or over a head that
    /// may wait and that would not pay sooner itself.
    pub(in crate::ai::advanced) fn claim_the_zone_supports(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if g.zone_layout_for != Some(pid) || g.turn > LAST_START {
            return;
        }
        let learning = (self.production_first_learning(g, pid)).unwrap_or(LEARNING);
        let mut best: Option<(f64, u32, Item)> = None;
        {
            let _memo = g.query_memo();
            let works = Works::read(g, pid, learning);
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                let hit = city.last_attacked;
                if plan.threatened_city == Some(cid)
                    || (hit > 0 && g.turn.saturating_sub(hit) <= ATTACK_MEMORY)
                {
                    continue;
                }
                let waits = city.queue.first().is_none_or(|head| match head {
                    Item::Project { .. } => true,
                    Item::Unit { unit } if *unit == "settler" => false,
                    Item::District { .. } | Item::Wonder { .. } => false,
                    _ => Self::duel_bargain_may_displace(g, pid, cid, head),
                });
                if !waits {
                    continue;
                }
                let made = g.city_yields(cid).production;
                for family in ["aqueduct", "dam"] {
                    let Some((ours, paid)) = Self::zone_support_of(g, pid, cid, family, learning)
                    else {
                        continue;
                    };
                    let paid = paid.payback(made);
                    if paid > PAID_WITHIN || best.as_ref().is_some_and(|(least, ..)| *least <= paid)
                    {
                        continue;
                    }
                    let sooner = g.producible_items(pid, cid).into_iter().any(|item| {
                        let same = matches!(&item, Item::District { district, .. }
                            if g.district_family(*district) == family);
                        !same
                            && item_return(g, pid, cid, &item, &works)
                                .is_some_and(|other| other.payback(made) < paid)
                    });
                    if !sooner {
                        best = Some((paid, cid, ours));
                    }
                }
            }
        }
        let Some((paid, city, item)) = best else {
            return;
        };
        let name = g.cities[&city].name.clone();
        let what = Self::plain_item(&item);
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Cities, Decision,
                   "{name} starts {what}";
                   "the Industrial Zones beside it pay for it in {paid:.0} turns");
        }
    }
}

#[cfg(test)]
mod tests;
