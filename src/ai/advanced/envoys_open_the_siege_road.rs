//! Spend an affordable envoy package on a city-state blocking an existing siege.
//! The package buys passage before the ordinary one-placement economic ranking.
use super::AdvancedAi;

impl AdvancedAi {
    /// The adapter's physical placement cap for one disposable planning board.
    /// Headless play has no cap. Only this opt-in consumes the adapter budget.
    pub fn set_envoy_order_budget(&mut self, placements: Option<usize>) {
        self.envoy_order_budget = placements;
    }
}

#[cfg(test)]
mod tests;
