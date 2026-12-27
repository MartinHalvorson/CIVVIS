//! `non-conquest-unchosen-war-seeks-peace`: extend `unchosen-war-takes-the-first-peace`'s
//! peaceful-lane bypass from Culture and Religion to every non-Domination seat
//! not running an intentional Conquest campaign against that rival.
//!
//! **Why (300-game live baseline, `rhai-5-live-whole`).** `unchosen-war-takes-the-first-peace`
//! already exempts `Culture` and `Religion` seats from the `cities >= desired_cities`
//! and paper `war_policy_siege_against` blocks when a major declares war on
//! them, because an unchosen war drains War Weariness Amenities, Trade Routes,
//! and momentum without advancing their victory. `Diplomacy`, `Science`,
//! `Score`, and untargeted non-Conquest seats (`production`, `civvis`) still
//! hit both blocks as soon as they hold their target city count or a paper
//! roster — leaving them stuck in unchosen wars with Emperor/Deity aggressors
//! (`production` 51.4% dead, `science` 47.2% dead, vs `religious` 32.4% dead).
//!
//! **What it does.** When enabled on a planning seat (`plays_planning_rules`),
//! any non-Domination target (`active_victory_target(g) != Some(Domination)`)
//! whose plan is not a `Conquest` campaign against `rival` counts as a
//! `peaceful_lane` inside `unchosen_war_peace_since`. Every downstream veto
//! (`host_minimum`, `on_a_neighbour_campaign`, `launcher_keeps_the_war`,
//! `holdout_keeps_the_faith_war`, `faith_war_before_the_flip`,
//! `open_city_keeps_the_war`, `duel_lead_keeps_the_offensive`) remains intact.
//!
//! Off by default; `AdvancedAi::legacy()` and frozen rival chairs are
//! unchanged.

use super::*;

impl AdvancedAi {
    /// Whether `non-conquest-unchosen-war-seeks-peace` treats this seat as a
    /// peaceful lane against `rival` for an unchosen war.
    pub(super) fn non_conquest_unchosen_peace_lane(
        &self,
        g: &Game,
        rival: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.non_conquest_unchosen_war_seeks_peace
            && self.plays_planning_rules()
            && self.active_victory_target(g) != Some(VictoryTarget::Domination)
            && (plan.strategy != GrandStrategy::Conquest || plan.target_player != Some(rival))
    }
}

#[cfg(test)]
mod tests;
