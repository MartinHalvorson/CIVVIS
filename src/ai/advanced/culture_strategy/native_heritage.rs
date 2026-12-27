//! Native Culture can double the Tourism from its existing museum inventory
//! before studying another government that supplies no new policy slots yet.

use super::super::BasicAi;
use super::{AdvancedAi, Game, Name, StrategicPlan, VictoryTarget};
use crate::{reasoning::plain, think};

#[allow(non_snake_case)]
#[inline(always)]
fn FILLED_MUSEUMS_WORTH() -> usize { crate::ai::knobs::z(677, 6) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_RESEARCH_STANDARD() -> u32 { crate::ai::knobs::u(992, 20) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_PAYOFF_STANDARD() -> u32 { crate::ai::knobs::u(1035, 10) }

impl AdvancedAi {
    /// Bias only a free slot, with Cold War and the eight policy slots already
    /// available. Native France began Professional Sports at t153 with eleven
    /// housed works and Cultural Heritage legal, but did not slot Heritage
    /// Tourism until t186. A Culture seat without observed museum stock still
    /// follows the ordinary government and tourism roadmap.
    pub(in crate::ai::advanced) fn native_heritage_civic(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        if pid != crate::game::MIRRORED_SEAT
            || self.lane_lost
            || !g.victory_conditions.culture
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let observed = g.observed_great_work_housing.as_deref()?;
        let player = &g.players[pid];
        let heritage = crate::name!("cultural_heritage");
        let conservation = crate::name!("conservation");
        if player.civic.is_some()
            || !player.civics.contains(&crate::name!("cold_war"))
            || player.civics.contains(&heritage)
        {
            return None;
        }
        let slots = g.gov_slots(pid);
        if slots.economic < 2
            || slots.military + slots.economic + slots.diplomatic + slots.wildcard < 8
        {
            return None;
        }
        let works: usize = observed
            .iter()
            .filter(|(city, _)| g.cities.get(city).is_some_and(|c| c.owner == pid))
            .map(|(_, housed)| {
                ["art", "religious_art", "artifact"]
                    .into_iter()
                    .map(|kind| housed.get(kind).copied().unwrap_or(0))
                    .sum::<usize>()
            })
            .sum();
        if works < FILLED_MUSEUMS_WORTH() {
            return None;
        }
        let next = if available.contains(&heritage) {
            "cultural_heritage"
        } else if available.contains(&conservation)
            && g.rules.civics[heritage]
                .requires
                .iter()
                .all(|need| *need == conservation || player.civics.contains(need))
        {
            "conservation"
        } else {
            return None;
        };

        let mut deadline = if g.max_turns == 0 {
            f64::INFINITY
        } else {
            g.max_turns.saturating_sub(g.turn) as f64
        };
        for rival in g.players.iter().filter(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.same_team(pid, rival.id)
                && g.has_met(pid, rival.id)
        }) {
            if g.is_at_war(pid, rival.id) {
                return None;
            }
            if g.victory_conditions.science {
                if let Some(turns) = Self::science_expedition_clock(g, rival.id) {
                    deadline = deadline.min(turns);
                }
            }
        }
        let rate = BasicAi::seat_culture_per_turn(g, pid)
            + g.player_yield_extras(pid).culture
            + g.arena_side_yields(pid).culture;
        if !rate.is_finite() || rate <= 0.0 {
            return None;
        }
        let turns = |civic| {
            let boost = if Self::boost_in_hand(g, pid, civic, false) {
                Self::boost_frac(g, civic, false)
            } else {
                0.0
            };
            (g.civic_cost(civic) * (1.0 - boost) / rate).ceil().max(1.0)
        };
        let eta = turns("cultural_heritage")
            + if next == "conservation" {
                turns(next)
            } else {
                0.0
            };
        if eta > f64::from(g.standard_duration(MAX_RESEARCH_STANDARD()))
            || eta + f64::from(g.standard_duration(MIN_PAYOFF_STANDARD())) >= deadline
        {
            return None;
        }
        think!(self.journal(), Research, Decision,
               "{} opens Heritage Tourism for the existing collection", plain(next);
               "{} observed art and artifacts; about {:.0} turns to the card", works, eta);
        Some(next)
    }
}

#[cfg(test)]
mod tests;
