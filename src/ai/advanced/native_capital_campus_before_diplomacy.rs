//! A short first Campus before a fresh diplomatic investment in the native capital.

use super::*;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

const MAX_CAMPUS_TURNS: f64 = 6.0;
const RIVAL_SCIENCE_RATIO: f64 = 2.0;
const MIN_SCIENCE_RUNWAY: u32 = 40;

impl AdvancedAi {
    /// Native Deity Gran Colombia (20261203T232745Z) knew Writing and had no
    /// Campus. After peace, Bogotá chose a Diplomatic Quarter on t86 and a
    /// Consulate on t88 while the host quoted a first Campus in four and six
    /// turns respectively. The Campus began on t101. Defer only the unstarted
    /// diplomatic item, leaving military, growth, and already paid work alone.
    pub(super) fn native_capital_campus_before_diplomacy(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        let Some((capital, campus, turns)) = self.native_capital_campus_option(g, pid, plan) else {
            return;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: capital,
                item: campus,
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                "{} starts the first Campus before more diplomacy",g.cities[&capital].name;
                "the capital is safe at peace, the host confirms {turns:.0} turns for the Campus, and the leading rival is making at least twice our Science");
        }
    }

    fn native_capital_campus_option(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item, f64)> {
        let v = &g.victory_conditions;
        if pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 3
            || !self.conquest_or_score_seat(g)
            || plan.rush
            || plan.strategy == GrandStrategy::Recovery
            || g.max_turns.saturating_sub(g.turn) < MIN_SCIENCE_RUNWAY
            || g.players[pid].gold_per_turn < 0.0
        {
            return None;
        }

        let capital = Self::capital_watch_city(g, pid)?;
        let city = &g.cities[&capital];
        let current = city.queue.first()?;
        let fresh_diplomacy = match current {
            Item::District { district, .. } => g.district_family(*district) == "diplomatic_quarter",
            Item::Building { building } => {
                g.building_is_family(*building, crate::name!("consulate"))
            }
            _ => false,
        };
        if !fresh_diplomacy
            || g.item_invested_production(capital, current) > 0.0
            || city.pop < 4
            || plan.threatened_city == Some(capital)
            || self.hint_city_in_reach_of_war(g, pid, capital)
            || Self::early_settler_raider_near(g, city.pos)
        {
            return None;
        }

        let cities = g.player_city_ids(pid);
        let campus_family = crate::name!("campus");
        if cities.len() < 3
            || cities.iter().any(|cid| {
                let other = &g.cities[cid];
                g.city_has_district_family(other, campus_family)
                    || other.queue.iter().any(|item| {
                        matches!(item, Item::District { district, .. }
                            if g.district_family(*district) == campus_family)
                    })
            })
        {
            return None;
        }
        let rivals: Vec<_> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
                    && !g.same_team(pid, rival.id)
            })
            .collect();
        if rivals.iter().any(|rival| g.is_at_war(pid, rival.id)) {
            return None;
        }
        let ours = Self::seat_science_per_turn(g, pid);
        if !ours.is_finite()
            || ours <= 0.0
            || !rivals.iter().any(|rival| {
                g.has_met(pid, rival.id)
                    && g.observed_yield_adjustments.contains_key(&rival.id)
                    && Self::seat_science_per_turn(g, rival.id) >= RIVAL_SCIENCE_RATIO * ours
            })
        {
            return None;
        }

        let campus = BasicAi::first_campus_item_with_budget(g, pid, capital, MAX_CAMPUS_TURNS)?;
        let turns = g.host_production_turns(capital, &campus)?;
        (turns.is_finite() && turns > 0.0 && turns <= MAX_CAMPUS_TURNS)
            .then_some((capital, campus, turns))
    }
}

#[cfg(test)]
mod tests;
