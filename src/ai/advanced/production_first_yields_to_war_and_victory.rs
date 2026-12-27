//! `production-first-yields-to-war-and-victory`: keep `production-first`'s
//! peacetime economic payback engine while stopping it from starving active
//! wars, wartime research modernization, Statue of Liberty chains, Royal
//! Society launches, and Spaceport cities.
//!
//! **Why.** `production-first` (`advanced/production_first.rs`) is on in the
//! default genome for every non-Diplomacy seat (`Diplomacy` opts out via
//! `production_first_stands_aside`). It was tuned on peaceful Prince
//! self-play (`docs/PRODUCTION_FIRST.md`: *"It pays for them out of its army
//! (22% less spent by turn 80) ... No seat of either agent was eliminated"*)
//! and left three documented regressions on Deity/RHAI tables:
//!
//! 1. **Wartime queue starvation.** `production_first_city_free` never checks
//!    `at_war_with_a_major` or `GrandStrategy::Recovery | Conquest`. During
//!    major wars, `claim_production_first_builder` and
//!    `claim_production_first_queues` snatch empty non-threatened cities before
//!    `advanced_production` can train defenders, walls, and reinforcements —
//!    and for `VictoryTarget::Science` (which both `science` and `civvis`
//!    play), `production_first_learning` never shuts off after `OPENING_SHARE`.
//! 2. **Wartime & Statue research hijack.** In `research/technology.rs`,
//!    `production_first_tech_goal` (`Apprenticeship -> Education ->
//!    Industrialization`) owns `production_slot` ahead of `goals.modernization`,
//!    ahead of `goals.wartime_defense_lifeline` (for Apprenticeship/Education),
//!    and ahead of `statue_road_research_value` (`celestial_navigation`).
//!    `docs/PRODUCTION_FIRST.md` recorded Statues of Liberty dropping from
//!    `231 -> 184` (Diplomacy, `-44` wins / `z = -4.1`) and `123 -> 79`
//!    (Religion) because the Harbor came 26 turns later.
//! 3. **Victory-chain queue preemption.** In `run_idle_queue_claims`,
//!    `claim_production_first_queues` runs ahead of `claim_native_royal_society`,
//!    `claim_royal_society_launch`, `claim_statue_harbor`, `claim_diplo_wonder`,
//!    and `claim_diplo_competition`, filling coastal or launch cities' queues
//!    before those victory claims ever inspect them.
//!
//! **The rule.** While armed on a planning seat (`self.plays_planning_rules()`):
//! - Pause `claim_production_first_builder` and `claim_production_first_queues`
//!   during any active major war or `GrandStrategy::Recovery | Conquest`.
//! - Yield `production_first_tech_goal` during any active major war,
//!   `GrandStrategy::Recovery | Conquest`, or while
//!   `statue_road_research_value(g, pid, "celestial_navigation") > 0.0`.
//! - Inside `run_idle_queue_claims`, run the victory-chain claims
//!   (Royal Society, Statue Harbor, Diplomatic-point wonders, winnable
//!   competitions) before `claim_production_first_queues`.
//! - In `claim_production_first_queues`, spare any city with a Spaceport or
//!   Spaceport foundation once Rocketry is known and Science victory is open.
//!
//! 100% general, fog-honest, exact no-op when off, on `AdvancedAi::legacy()`,
//! and on frozen rival chairs.

use super::*;

impl AdvancedAi {
    /// Pause `production-first` Builder and economic queue claims while an
    /// active major war, Recovery posture, or Conquest mobilization needs every
    /// idle city for defense, walls, or the campaign army.
    pub(super) fn production_first_paused_for_war(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.production_first_yields_to_war_and_victory
            && self.plays_planning_rules()
            && (g.at_war_with_a_major(pid)
                || matches!(
                    plan.strategy,
                    GrandStrategy::Recovery | GrandStrategy::Conquest
                ))
    }

    /// Yield `production_first_tech_goal` (`Apprenticeship -> Education ->
    /// Industrialization`) when a major war / Recovery / Conquest needs army
    /// modernization or defense lifelines, or when a coastal Congress-racing
    /// seat needs `celestial_navigation` for its Statue of Liberty Harbor.
    pub(super) fn production_first_tech_yields(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.production_first_yields_to_war_and_victory || !self.plays_planning_rules() {
            return false;
        }
        g.at_war_with_a_major(pid)
            || matches!(
                plan.strategy,
                GrandStrategy::Recovery | GrandStrategy::Conquest
            )
            || self.statue_road_research_value(g, pid, "celestial_navigation") > 0.0
    }

    /// Whether victory-chain idle claims (Royal Society, Statue Harbor,
    /// Diplomatic-point wonders, and winnable scored competitions) run ahead
    /// of `claim_production_first_queues`.
    pub(super) fn production_first_yields_victory_claims_first(&self) -> bool {
        self.production_first_yields_to_war_and_victory && self.plays_planning_rules()
    }

    /// Do not let `production-first`'s late Science queue loop hijack a city
    /// with a standing Spaceport or Spaceport foundation once Rocketry is
    /// known and Science victory is open.
    pub(super) fn production_first_spares_spaceport_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        self.production_first_yields_to_war_and_victory
            && self.plays_planning_rules()
            && g.victory_conditions.science
            && g.players[pid].techs.contains(&crate::name!("rocketry"))
            && (Self::city_has_spaceport(g, cid) || Self::city_has_spaceport_foundation(g, cid))
    }
}

#[cfg(test)]
#[path = "production_first_yields_to_war_and_victory/tests.rs"]
mod tests;
