//! `adaptive-and-diplomat-monuments`: extends the locally-held three-city
//! Monument claim to adaptive (`civvis`) and Diplomatic seats, and stops an
//! adaptive seat from building speculative Holy Sites once the Great Prophet
//! race is closed.
//!
//! **Why (768-game calibrated baseline, 2026-12-14).**
//! - At t100 on Deity, Science averaged 53.5 Culture/turn (backed by
//!   `science-seat-monuments`) and Domination averaged 53.4 Culture/turn (backed
//!   by `domination-seat-monuments`), while adaptive `civvis` averaged only 36.6
//!   Culture/turn and Diplomatic averaged 42.0 Culture/turn — neither lane had
//!   any Monument claim, delaying tier-2/tier-3 governments and key policy cards.
//! - Simultaneously, adaptive `civvis` averaged 21.5 Faith/turn at t100 (versus
//!   8.0 for Science) because `production_arms.rs` only vets speculative Holy
//!   Sites for `VictoryTarget::Science`. Even after every Great Prophet slot
//!   was claimed without us founding a religion, adaptive seats continued
//!   spending specialty district slots on Holy Sites instead of Campuses and
//!   Theater Squares.
//!
//! **Design.**
//! 1. **Monuments for adaptive and Diplomatic seats**: via
//!    [`AdvancedAi::culture_monument_lane`], when `adaptive-and-diplomat-monuments`
//!    is enabled and `active_victory_target(g)` is `None` (adaptive `civvis`) or
//!    `Some(VictoryTarget::Diplomacy)`, the seat runs the same locally-held
//!    three-city Monument claim as `science-seat-monuments` — never displacing
//!    Settlers, Campuses, trade-district claims, Walls, Wonders, Projects,
//!    Traders, Builders, Aqueducts, or soldiers at war.
//! 2. **Post-Prophet Holy Site discipline for adaptive seats**: in
//!    [`AdvancedAi::adaptive_skips_lost_prophet_holy_site`], when this gene is
//!    enabled, `victory_target` is `None`, the Prophet race is closed without
//!    us founding a religion (`Self::religion_race_lost`), the current grand
//!    strategy is neither Culture nor Religion, and no rival is already near a
//!    Religious Victory, generic `holy_site` district scoring returns `-10_000`.
//!
//! Exact no-op when off.

use super::*;

impl AdvancedAi {
    /// Whether this seat uses the `adaptive-and-diplomat-monuments` Monument
    /// claim (`None` / adaptive `civvis`, or `Some(VictoryTarget::Diplomacy)`).
    pub(super) fn adaptive_or_diplomat_monument_active(&self, g: &Game) -> bool {
        self.adaptive_and_diplomat_monuments
            && matches!(
                self.active_victory_target(g),
                None | Some(VictoryTarget::Diplomacy)
            )
    }

    /// Whether an adaptive (`civvis`) seat should skip generic Holy Site
    /// districts because the Prophet race is already closed without our
    /// religion and neither Culture nor Religion nor an urgent religious
    /// counterweight demands one.
    pub(super) fn adaptive_skips_lost_prophet_holy_site(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        family: &str,
    ) -> bool {
        if !self.adaptive_and_diplomat_monuments
            || self.victory_target.is_some()
            || family != "holy_site"
            || matches!(
                plan.strategy,
                GrandStrategy::Culture | GrandStrategy::Religion
            )
            || !Self::religion_race_lost(g, pid)
        {
            return false;
        }
        // Keep Holy Sites legal if Religious Victory is on and a rival has
        // already converted at least half of the living majors so defensive
        // counter-faith options remain open.
        if g.victory_conditions.religious && self.rival_near_religious_victory(g, pid) {
            return false;
        }
        true
    }

    fn rival_near_religious_victory(&self, g: &Game, pid: usize) -> bool {
        g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && other.religion.is_some()
                && {
                    let (converted, living) = self.religious_conversion_tally(g, other.id);
                    living > 0 && converted * 2 >= living
                }
        })
    }
}

#[cfg(test)]
mod tests;
