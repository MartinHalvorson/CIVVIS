//! `all-lanes-budget-world-congress-favor` (opt-in): extends the budgeted
//! `world_leader`-first World Congress voting pass (`diplomat_budget_congress_votes`)
//! to every victory target (`Science`, `Culture`, `Domination`, `Religion`,
//! `Score`) whenever Diplomatic Victory is enabled.
//!
//! Currently `diplomat_budgets_congress_active` only fires for Diplomatic and
//! adaptive seats, leaving assigned Science/Culture/Domination/Religion/Score
//! seats to dump 100% of their Favor onto `res_0` or skip `world_leader`
//! prioritization. Extending the budgeted pass lets every lane reliably veto
//! rival Diplomatic match points (`-2 DVP`), claim affordable `+3 DVP`
//! backup-win ballots (e.g., after building Statue of Liberty), and spread
//! remaining Favor cleanly across resolutions.
//!
//! Directly targets the empirically proven `rival wins held back 10 turns`
//! (+19 wins, 0 lost) and Foreign Ministry Favor (+31/864 wins) levers under
//! 100% Civ VI tournament rules. Off by default (`AdvancedAi::legacy()` and
//! frozen rival chairs stay bit-identical).

use super::*;

impl AdvancedAi {
    /// Whether this gene activates budgeted `world_leader`-first Congress
    /// voting for all victory targets when Diplomatic Victory is enabled.
    pub(super) fn all_lanes_budget_congress_active(&self, g: &Game) -> bool {
        self.all_lanes_budget_world_congress_favor
            && self.plays_planning_rules()
            && g.victory_conditions.diplomatic
    }
}

#[cfg(test)]
mod tests;
