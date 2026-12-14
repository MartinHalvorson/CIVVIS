//! `unbreachable-capital-yields-the-front`: a finishing capital our land guns
//! cannot breach yields the campaign to a city of the same owner they can.
//!
//! `domination-finish-holds-the-front` makes the city whose capture completes
//! Domination the campaign's objective over every committed siege and swap.
//! It was written for the end of a large game, where that city is the last
//! capital still needed. In a two-player game the rival's capital completes
//! Domination from the first turn of any war, so every duel war becomes a
//! siege of the strongest city on the map, and `open-city-is-the-objective`,
//! the capture-opportunity swap and the wing swap all stand aside for it.
//!
//! **Why (live T11, 2026-12-04/05).** `civvis-t11-20261205T145802Z` (Deity
//! duel, Greece against Georgia, Conquest and Score only) was at war from
//! turn 96 to 159 at 1.5 to 5.4 times Georgia's power. Its campaign aimed at
//! Kaspi at turn 94 and moved to Tbilisi when the war opened; "Campaign holds
//! on Tbilisi | its capture completes Domination" was logged 106 times.
//! Tbilisi's 400 walls never took a point of damage: "Siege of Tbilisi: the
//! walls hold the ask at 3 guns | our best gun hits 18.6 a shot against 67"
//! on 49 turns, and the train stood outside the city's reach waiting for a
//! breaker. Meanwhile Kaspi (defence 57, 200 walls) and Tskhumi (defence 45,
//! no walls at turn 115) stood. No city was taken, and Georgia won on Score
//! at turn 251. Across 106 T11 runs, the capital's walls held the ask on 80
//! turns in 9 games; on 72 of them the capital was at full health and the
//! same owner held a city with fewer walls or a defence at least 10 lower.
//! In the one duel of the set we won by conquest (`20261205T025257Z`), the
//! army took three outlying cities (turns 162-181) before the capital at 185.
//!
//! **What the gene does.** When the finishing capital (from
//! `domination_finish_front` or `the-last-two-capitals-come-first`, never a
//! launched racer's) stands at full health behind full walls, and
//! `breakers-match-the-walls` finds no count of guns that breaches and takes
//! it within the train's endurance, the campaign aims instead at the same
//! owner's city that our guns can breach (no walls, or a count that does),
//! with a land staging route, not stood down and not a capture we would defer.
//! The committed objective keeps the campaign while it is one of those
//! cities; otherwise the lowest `campaign_city_value` wins. Once a siege
//! damages the capital, or our guns can breach it, or no such city remains,
//! the capital holds the front as before.
//!
//! Off, nothing changes. Grep the journal for
//! `unbreachable-capital-yields-the-front:`.

use super::*;
use crate::game::City;

impl AdvancedAi {
    /// The city the campaign should besiege instead of the finishing
    /// `capital`, with the reading that shows the capital cannot be breached;
    /// `None` keeps the capital. `committed` is the plan's committed
    /// objective, kept when it is one of the eligible cities.
    pub(super) fn unbreachable_capital_alternative(
        &self,
        g: &Game,
        pid: usize,
        capital_id: u32,
        committed: Option<u32>,
        strategy: GrandStrategy,
    ) -> Option<(u32, siege_production::BreakerMatch)> {
        if !self.unbreachable_capital_yields_the_front {
            return None;
        }
        let capital = g.cities.get(&capital_id)?;
        let owner = capital.owner;
        if owner == pid
            || !g.is_at_war(pid, owner)
            || g.players[owner].is_minor
            || g.players[owner].is_barbarian
            || capital.hp < CITY_MAX_HP
            || capital.wall_hp <= 0
            || capital.wall_hp < g.city_max_wall_hp(capital)
            || self
                .launched_racer_finish(g, pid)
                .is_some_and(|(_, racer)| racer == capital_id)
        {
            return None;
        }
        let reading = self.breakers_matched_to_walls(g, pid, capital_id)?;
        if reading.ask.is_some()
            || self.wing_can_breach_capital(g, pid, capital_id, reading.target_turns)
        {
            return None;
        }
        let eligible = |city: &City| {
            city.owner == owner
                && city.id != capital_id
                && (city.wall_hp <= 0
                    || matches!(
                        self.breakers_matched_to_walls(g, pid, city.id),
                        Some(siege_production::BreakerMatch { ask: Some(_), .. })
                    ))
                && !self.capture_stood_down_holds(g, city.id)
                && !Self::should_defer_city_capture(g, pid, city.id)
                && self.war_staging_route(g, pid, owner, city.pos).is_some()
        };
        let kept = committed
            .and_then(|id| g.cities.get(&id))
            .filter(|city| eligible(city))
            .map(|city| city.id);
        kept.or_else(|| {
            g.cities
                .values()
                .filter(|city| eligible(city))
                .min_by(|left, right| {
                    self.campaign_city_value(g, pid, left, strategy)
                        .total_cmp(&self.campaign_city_value(g, pid, right, strategy))
                        .then(left.id.cmp(&right.id))
                })
                .map(|city| city.id)
        })
        .map(|city| (city, reading))
    }

    /// The journal line for a capital that yields the front to `city`.
    pub(super) fn journal_capital_yield(
        &self,
        g: &Game,
        capital_id: u32,
        city_id: u32,
        reading: &siege_production::BreakerMatch,
    ) {
        let (capital, city) = (&g.cities[&capital_id], &g.cities[&city_id]);
        think!(self.journal(), Strategy, Strategy,
            "Campaign leaves {} for {}", capital.name, city.name;
            "unbreachable-capital-yields-the-front: our best gun hits {:.1} a shot against {:.0}; \
             {} guns cannot breach {}'s {} walls and take it within {:.1} turns, while our guns \
             can breach {} ({} walls)",
            reading.hit, reading.defense, siege_production::BREAKER_MATCH_MAX, capital.name,
            capital.wall_hp, reading.target_turns, city.name, city.wall_hp.max(0);
            city.pos);
    }
}

#[cfg(test)]
mod tests;
