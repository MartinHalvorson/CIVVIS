//! What it costs to change policy cards while the deck is closed.
//!
//! The deck is open, and free, on the turn a civic is completed and while a
//! slot stands empty. At any other time the game sells the change for Gold
//! (`GetCostToUnlockPolicies`). `GameSpeeds` names the three amounts, each of
//! which grows with the game's progress to ten times itself: the price on the
//! turn after the last change, what it falls by each turn, and where it stops.
//! `docs/FIDELITY.md`, "Changing policy cards between civics costs Gold".

use super::*;

/// When a civilization last changed its cards, and what opened its deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyClock {
    /// The last turn a card was put in or taken out.
    pub changed: Option<u32>,
    /// The turn the deck was last opened, free or paid. It stays open until
    /// that turn ends.
    pub opened: Option<u32>,
    /// The turn a civic was last completed.
    pub civic: Option<u32>,
}

impl PolicyClock {
    pub(super) fn is_unset(&self) -> bool {
        *self == Self::default()
    }
}

impl Game {
    /// Gold to change policy cards now: 0 while the deck is open.
    ///
    /// A named host window already says whether cards may change, and a
    /// mirrored board leaves the price to the host. A deck nobody has changed
    /// yet has no clock to price by.
    pub fn policy_change_cost(&self, pid: usize) -> f64 {
        let player = &self.players[pid];
        let clock = player.policy_clock;
        let Some(changed) = clock.changed else {
            return 0.0;
        };
        if clock.opened == Some(self.turn)
            || clock.civic == Some(self.turn)
            || !player.is_major()
            || !self.host_observed.is_empty()
            || self.host_policy_change_window(pid).is_some()
            || self.in_anarchy(pid)
            || self.has_open_policy_slot(pid)
        {
            return 0.0;
        }
        let progress = (self.game_progress_ratio(pid) * 100.0).round() as u32;
        let grown = |amount: u32| amount + 9 * amount * progress / 100;
        let (most, drop, least) = self.game_speed.policy_unlock_gold();
        let turns = self.turn.saturating_sub(changed + 1);
        let price = grown(most)
            .saturating_sub(turns.saturating_mul(grown(drop)))
            .max(grown(least));
        f64::from(price / 5 * 5)
    }

    /// `GetNumPolicySlotsOpen() > 0`.
    pub(crate) fn has_open_policy_slot(&self, pid: usize) -> bool {
        let slots = self.gov_slots(pid);
        let total = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        (self.players[pid].policies.len() as i64) < total
    }

    /// Whether a card change now would be refused or cost Gold. The
    /// controllers wait for an open deck.
    pub(crate) fn policy_deck_closed(&self, pid: usize) -> bool {
        self.host_policy_change_blocked(pid) || self.policy_change_cost(pid) > 0.0
    }

    /// Whether a card change is on offer, at whatever it costs.
    pub(super) fn can_change_policies(&self, pid: usize) -> bool {
        if self.host_policy_change_blocked(pid) {
            return false;
        }
        let price = self.policy_change_cost(pid);
        price == 0.0 || price <= self.players[pid].gold
    }

    /// Open the deck for the rest of the turn, paying if it was closed, and
    /// start the price again. The caller has checked the change itself.
    pub(super) fn open_policy_deck(&mut self, pid: usize) -> Result<(), String> {
        let price = self.policy_change_cost(pid);
        if price > 0.0 && price > self.players[pid].gold {
            return Err(format!("changing policy cards costs {price} Gold now"));
        }
        let turn = self.turn;
        let player = &mut self.players[pid];
        player.gold -= price;
        player.policy_clock.opened = Some(turn);
        player.policy_clock.changed = Some(turn);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
