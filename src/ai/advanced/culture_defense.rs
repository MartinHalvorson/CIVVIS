//! `culture-defense-theater` as a production reservation.
//!
//! The gene's `BasicAi::pick_item` step sits after the military floor, so on
//! a Domination seat at war it never binds. Live King 2026-10-03T081800Z
//! armed it and held ZERO Theater Squares at t132 with Culture 24 against
//! 126-150. A replay of every other turn from t125 to t161 shows the step
//! never reached: each delegated pick returned at the lent war floor ("13
//! military for 7 cities against a target of 2.0 each"), a Builder, a Spy or a
//! Caravel. Culture lost four of five games before it, so the Theater is
//! claimed here instead, ahead of the delegated governor, like the
//! higher-level investments: one idle, unthreatened city per call, at its
//! best site, while the empire's Culture trails and fewer than half its
//! cities hold or have queued one (`BasicAi::culture_defense_theater_item`).
//!
//! Only a city that already holds a Campus, and that the Settler step would
//! not send a Settler from, is claimed. Live King
//! 2026-10-03T090618Z, the first game with the reservation, claimed Quito at
//! t48 and the capital at t50, with 3 cities wanting 9 and no Campus anywhere:
//! a King rival's early Culture is four times ours, so the trailing rule holds
//! from Drama and Poetry on, while the culture victories it answers come after
//! t150. The Theater is a later district, never the first.
//!
//! Version 2 (`culture-defense-theater-2`) leaves a housing-bound city whose
//! next housing is a Granary to the governor. In 16 live King games
//! 2026-10-04/05, 11 of the 55 cities at their housing (food surplus 2+, no
//! Granary) were building this Theater at t75; 41 of the 45 capped cities at
//! t75 had no Granary, and the mean housing growth multiplier at t100 was 0.58.
//!
//! Version two also asks whether more domestic tourists here could raise
//! another player's victory target. When two other sides are far ahead,
//! each faces at least the other side's count. Leave a new defensive
//! Theater to the ordinary governor then. A Culture plan still wants Great
//! Works, and an already placed district has already cost a slot.
//!
//! Under `campus-buildings-first` the claimed city builds its next Campus
//! building (Library, University, Research Lab) in the Theater's slot: live
//! Emperor 2026-10-06 (35 games) started 71 of these Theaters in a city whose
//! Library was buildable and 48 in one whose University was.
//!
//! Under `industrial-zone-in-the-producers` a city that step would give its
//! Industrial Zone or Workshop is passed over and the Theater goes to the
//! next idle city: the reservation claims the most productive idle Campus
//! city, which is the zone's city.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::ai::BasicAi;
use crate::game::{Action, Game};
use crate::think;

impl AdvancedAi {
    /// Use the same three-quarters threshold as `culture_defense_urgency`.
    /// One high domestic count alone proves nothing: that player can win
    /// against our smaller count. Two players on the same team can too.
    fn can_raise_culture_target(g: &Game, pid: usize) -> bool {
        if !g.victory_conditions.culture {
            return false;
        }
        let ours = g.domestic_tourists(pid) as f64;
        let mut ahead = g.players.iter().filter(|p| {
            p.id != pid
                && p.alive
                && !p.is_minor
                && !p.is_barbarian
                && !p.is_free_city
                && !g.same_team(pid, p.id)
                && g.has_met(pid, p.id)
                && ours < 0.75 * g.domestic_tourists(p.id) as f64
        });
        let Some(first) = ahead.next() else {
            return true;
        };
        ahead.all(|other| g.same_team(first.id, other.id))
    }

    pub(super) fn reserve_culture_defense_theater(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !(self.culture_defense_theater || self.culture_defense_theater_2)
            || self.base.minor
            || self.base.barb
        {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        // The economic-recovery bar `BasicAi::pick_item` uses: an empire
        // already paying more than it earns does not add a district's upkeep.
        let recovery_reserve = 100.0 + 25.0 * city_ids.len() as f64;
        if g.players[pid].gold_per_turn < -0.5 && g.players[pid].gold < recovery_reserve {
            return;
        }
        // A city the Settler step would send out a Settler from keeps it:
        // live King 2026-10-03T113755Z held 3 cities from t42 to t100 while
        // Theaters, Campuses and ships took the queues ahead of the walkers.
        let settlers = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| g.units[unit].kind == "settler")
            .count()
            + city_ids
                .iter()
                .filter(|cid| {
                    matches!(g.cities[cid].queue.first(),
                        Some(crate::game::Item::Unit { unit }) if unit == "settler")
                })
                .count();
        // Choosing the city is a read: one memo for the whole sweep, dropped
        // before the claim below writes. See `Game::query_memo`.
        let memo = g.query_memo();
        let mut best = None;
        for &cid in &city_ids {
            let city = &g.cities[&cid];
            if !city.queue.is_empty()
                || !g.city_has_district_family(city, crate::name!("campus"))
                || self.base.settler_due(g, pid, cid, city_ids.len(), settlers)
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            {
                continue;
            }
            // Version 2: a city at its housing whose next housing is a
            // Granary grows first; the governor's housing reserve builds it.
            if self.culture_defense_theater_2
                && matches!(
                    BasicAi::housing_reserve_item(g, pid, cid),
                    Some(crate::game::Item::Building { .. })
                )
            {
                continue;
            }
            // `industrial-zone-in-the-producers`: a producer due its
            // Industrial Zone or Workshop keeps its slot for the zone; the
            // Theater goes to the next idle city.
            if self.industrial_zone_in_the_producers
                && self
                    .base
                    .industrial_zone_producer_item(
                        g,
                        pid,
                        cid,
                        city_ids.len(),
                        plan.threatened_city,
                    )
                    .is_some()
            {
                continue;
            }
            let Some(item) = BasicAi::culture_defense_theater_item(g, pid, cid, city_ids.len())
            else {
                continue;
            };
            let production = g.city_yields(cid).production;
            if best.as_ref().is_none_or(|(top, _, _)| production > *top) {
                best = Some((production, cid, item));
            }
        }
        drop(memo);
        let Some((_, cid, item)) = best else {
            return;
        };
        let item = self.base.race_takes_the_district_slot(g, pid, cid, item);
        let theater = matches!(
            &item,
            crate::game::Item::District { district, .. }
                if g.district_family(*district) == "theater_square"
        );
        // `campus-buildings-first`: the claimed city's next Campus building
        // takes the Theater's slot.
        let campus = if theater && self.campus_buildings_first {
            BasicAi::campus_building_item(g, pid, cid)
        } else {
            None
        };
        if let Some(campus) = campus {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: campus.clone(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Economy, Decision,
                    "{} builds its Campus's {} before a Theater Square", g.cities[&cid].name,
                    BasicAi::item_label(&campus);
                    "campus-buildings-first: the culture reservation's city builds its Campus building first");
            }
            return;
        }
        // Keep a Campus building or a race district that took this slot.
        // Only the extra reservation of a fresh Theater is discretionary.
        if theater
            && self.culture_defense_theater_2
            && plan.strategy != GrandStrategy::Culture
            && self.active_victory_target(g) != Some(VictoryTarget::Culture)
            && g.item_invested_production(cid, &item) <= 0.0
            && !g.city_has_district_or_foundation_family(
                &g.cities[&cid],
                crate::name!("theater_square"),
            )
            && !Self::can_raise_culture_target(g, pid)
        {
            return;
        }
        let item = self.seowon_protection_reserved_site(g, pid, cid, item, plan);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
            && theater
        {
            think!(self.journal(), Economy, Decision,
                "{} starts a Theater Square while our Culture trails", g.cities[&cid].name;
                "culture-defense-theater: one idle queue, ahead of the delegated governor");
        }
    }
}

#[cfg(test)]
mod tests;
