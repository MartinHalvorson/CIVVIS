//! A war of choice is fought by the army. The rest of the empire keeps
//! playing for the seat's own victory.
//!
//! Two rules send a seat with another victory to win to war for a city it can spare the
//! soldiers for: `lane-takes-the-weak-neighbour` turns the seat to Domination
//! while its campaign lasts, and `idle-army-takes-the-open-city` gives it a
//! Conquest plan with that city as its objective. Every step of the turn read
//! that plan, so the seat also changed its government, civics, policy cards and
//! Great People for a war it already outweighed the enemy in.
//!
//! In the filmed game `rhai5-ffa-20261226T004901Z` the Culture seat left for
//! China on turn 112 with 467 power against 149 and took no city by turn 139.
//! It went to Communism and then Fascism, held Total War and Lightning Warfare,
//! and made 312 Culture a turn when it left and 377 on turn 135. Back on
//! Culture it changed to Democracy, took Satellite Broadcasts, and made 513 on
//! turn 140 and 641 on turn 145.
//!
//! While one of the two runs, these steps read the plan of the victory the seat
//! will return to: research and civics, envoys, Governors, government, policy
//! cards, Great People and Faith. The war keeps production, Gold upgrades,
//! diplomacy and every unit. A seat in Recovery keeps its own plan, and so does
//! one at war for any other reason: to stop a rival about to win, or on a
//! Domination seat.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::Game;

/// The plan the empire follows at home, and the victory it is for.
pub(super) type HomePlan = Option<(VictoryTarget, StrategicPlan)>;

impl AdvancedAi {
    /// The victory the seat is away from for a war of choice.
    fn victory_left_at_home(&self, g: &Game) -> Option<VictoryTarget> {
        if let Some(campaign) = &self.neighbour_campaign {
            return Some(campaign.lane);
        }
        self.active_victory_target(g).filter(|target| {
            self.takes_a_spare_city.get()
                && matches!(
                    target,
                    VictoryTarget::Science | VictoryTarget::Culture | VictoryTarget::Diplomacy
                )
        })
    }

    /// See the module. `None` when the whole empire follows `plan`.
    pub(super) fn plan_at_home(&self, g: &Game, plan: &StrategicPlan) -> HomePlan {
        if plan.strategy != GrandStrategy::Conquest {
            return None;
        }
        let victory = self.victory_left_at_home(g)?;
        let home = StrategicPlan {
            strategy: victory.strategy(),
            ..plan.clone()
        };
        Some((victory, home))
    }

    /// Runs one step of the turn on the plan at home, or on `plan` without one.
    pub(super) fn at_home<R>(
        &mut self,
        home: &HomePlan,
        plan: &StrategicPlan,
        step: impl FnOnce(&mut Self, &StrategicPlan) -> R,
    ) -> R {
        let Some((victory, home)) = home else {
            return step(self, plan);
        };
        let away = self.victory_target.replace(*victory);
        let done = step(self, home);
        self.victory_target = away;
        done
    }
}

#[cfg(test)]
mod tests;
