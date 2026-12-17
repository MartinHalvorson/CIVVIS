//! Keep the first usable Temple when a Domination founder must resist conversion.
use super::*;

impl AdvancedAi {
    /// A Temple's Relic slot does not make this defensive unlock a cultural
    /// diversion. This is one existing founder reservation, not a new faith
    /// economy: other lanes, safe founders, and further Temples keep their bids.
    pub(super) fn domination_defensive_temple(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
