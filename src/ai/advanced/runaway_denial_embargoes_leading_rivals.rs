//! `runaway-denial-embargoes-leading-rivals` (opt-in): stops handing free
//! victory acceleration to the table's runaway leader across every lane using
//! strictly public victory-progress and explored board state:
//!
//! 1. **Trade Route Embargo (`trade_route_destination_value_from`):** penalizes
//!    sending international Trade Routes to a non-allied runaway major (giving
//!    them +25% Tourism multiplier and free Science/Gold) unless WE are racing
//!    Culture and need the Tourism link ourselves, steering Traders toward
//!    Allies, City-States, or Domestic production hubs instead.
//! 2. **Diplomatic Deal Embargo (`incoming_deal_value`):** refuses non-peace
//!    deals that hand a non-allied runaway rival Open Borders (+25% Tourism),
//!    a new Alliance/Friendship, or late-game strategic fuels (`coal`, `oil`,
//!    `aluminum`, `uranium`).
//!
//! Directly targets the empirically proven `rival wins held back 10 turns`
//! (+19 wins, 0 lost) lever under 100% Civ VI tournament rules.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `runaway-denial-embargoes-leading-rivals:`.

use super::*;

/// Public victory-progress score threshold (0..=100) marking a runaway rival.
const RUNAWAY_PRESSURE_FLOOR: u32 = 62;
/// Technology lead after standard turn 90 marking a Science runaway.
const RUNAWAY_SCIENCE_TECH_LEAD: usize = 5;
const RUNAWAY_SCIENCE_START_STANDARD: u32 = 90;
/// Diplomatic Victory Points threshold marking a Diplomatic runaway.
const RUNAWAY_DIPLO_POINTS_FLOOR: i64 = 13;

impl AdvancedAi {
    /// Whether `other` is a living non-allied, non-teammate major visibly
    /// running away on Science, Culture, Religion, or Diplomacy. Reads strictly
    /// public victory-progress and explored/completed-project state.
    pub(super) fn is_embargoed_runaway(&self, g: &Game, pid: usize, other: usize) -> bool {
        if !self.runaway_denial_embargoes_leading_rivals || !self.plays_planning_rules() {
            return false;
        }
        let Some(rival) = g.players.get(other) else {
            return false;
        };
        if other == pid
            || !rival.alive
            || !rival.is_major()
            || !g.has_met(pid, other)
            || g.same_team(pid, other)
            || g.alliance_with(pid, other).is_some()
        {
            return false;
        }
        if self.rival_victory_pressure(g, other).progress >= RUNAWAY_PRESSURE_FLOOR {
            return true;
        }
        if g.victory_conditions.diplomatic && rival.dvp >= RUNAWAY_DIPLO_POINTS_FLOOR {
            return true;
        }
        if g.victory_conditions.science {
            let launched = rival.science_projects.iter().any(|project| {
                matches!(
                    project.as_str(),
                    "launch_earth_satellite"
                        | "launch_moon_landing"
                        | "launch_mars_colony"
                        | "launch_exoplanet_expedition"
                )
            });
            if launched {
                return true;
            }
            if g.turn >= g.standard_duration(RUNAWAY_SCIENCE_START_STANDARD)
                && rival.techs.len() >= g.players[pid].techs.len() + RUNAWAY_SCIENCE_TECH_LEAD
            {
                return true;
            }
        }
        false
    }

    /// Penalty applied in `trade_route_destination_value_from` when routing an
    /// international Trader to an embargoed runaway rival (exempts our own
    /// Culture race when we need the +25% Tourism link). Zero when off/frozen.
    pub(super) fn runaway_trade_route_penalty(
        &self,
        g: &Game,
        pid: usize,
        dest_owner: usize,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.is_embargoed_runaway(g, pid, dest_owner) {
            return 0.0;
        }
        let objective = self.decision_objective(strategy);
        if objective == GrandStrategy::Culture {
            return 0.0;
        }
        -55.0
    }

    /// Whether a non-peace incoming deal from `partner` hands a runaway rival
    /// Open Borders, a pact/alliance, or late-game strategic fuels.
    pub(super) fn runaway_embargo_refuses_deal(
        &self,
        g: &Game,
        pid: usize,
        partner: usize,
        deal: &DiplomaticDeal,
        plan: &StrategicPlan,
    ) -> bool {
        if deal.peace || !self.is_embargoed_runaway(g, pid, partner) {
            return false;
        }
        let seeking_culture = plan.strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture);
        if (deal.open_borders && !seeking_culture) || deal.friendship || deal.alliance.is_some() {
            return true;
        }
        if let Some(terms) = deal.trade.as_deref() {
            if terms.request.open_borders && !seeking_culture {
                return true;
            }
            let requests_strategic_fuel = terms.request.resources.iter().any(|(res, amt)| {
                *amt > 0 && matches!(res.as_str(), "coal" | "oil" | "aluminum" | "uranium")
            });
            if requests_strategic_fuel {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
