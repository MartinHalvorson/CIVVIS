//! When a civilization may change its policy cards and its form of government,
//! and what the change costs while the deck is closed.
//!
//! The deck is open, and free, on the turn a civic is completed and while a
//! slot stands empty. At any other time the game sells the change for Gold
//! (`GetCostToUnlockPolicies`). `GameSpeeds` names the three amounts, each of
//! which grows with the game's progress to ten times itself: the price on the
//! turn after the last change, what it falls by each turn, and where it stops.
//! `docs/FIDELITY.md`, "Changing policy cards between civics costs Gold".
//!
//! A government changes on fewer turns than a card: an empty slot does not
//! open it. `docs/FIDELITY.md`, "A government changes on a civic's turn".

use super::*;

/// When a civilization last changed its cards, and what opened its deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyClock {
    /// The last turn a card was put in or taken out.
    pub changed: Option<u32>,
    /// The turn the deck was last opened, free or paid. It stays open until
    /// that turn ends.
    pub opened: Option<u32>,
    /// The last turn on which the game counted a civic as completed: one was,
    /// a Wonder or a resolution changed the policy slots, or the deck was paid
    /// for (`SetCivicCompletedThisTurn`).
    pub civic: Option<u32>,
    /// The last turn the form of government was changed.
    #[serde(default)]
    pub governed: Option<u32>,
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
        let progress = self.game_progress_percent(pid) as u32;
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
        if price > 0.0 {
            player.policy_clock.civic = Some(turn);
        }
        Ok(())
    }

    /// The policy slots of a civilization changed from outside its government,
    /// which opens its deck and its government for the turn.
    pub(super) fn note_policy_slots_changed(&mut self, pid: usize) {
        self.players[pid].policy_clock.civic = Some(self.turn);
    }

    /// The same for the new owner of a Wonder that holds a policy slot.
    pub(super) fn note_wonder_slots(&mut self, pid: usize, wonder: Name) {
        let Some(spec) = self.rules.wonders.get(&wonder) else {
            return;
        };
        let holds_a_slot = [
            crate::name!("military_policy_slots"),
            crate::name!("economic_policy_slots"),
            crate::name!("diplomatic_policy_slots"),
            crate::name!("wildcard_policy_slots"),
        ]
        .into_iter()
        .any(|slots| spec.effects.get_name(slots).unwrap_or(0.0) > 0.0);
        if holds_a_slot {
            self.note_policy_slots_changed(pid);
        }
    }

    /// Gold to change the form of government now, or `None` on a turn it
    /// cannot be changed (`IsAbleToChangeGovernment`): once a turn, and only
    /// without a government, on a turn that counts as a civic's, or after
    /// paying what a card change costs. A mirrored board leaves it to the
    /// host.
    pub fn government_change_cost(&self, pid: usize) -> Option<f64> {
        let player = &self.players[pid];
        let clock = player.policy_clock;
        if !self.host_observed.is_empty() || !player.is_major() {
            return Some(0.0);
        }
        if clock.governed == Some(self.turn) || self.in_anarchy(pid) {
            return None;
        }
        if player.government.is_none() || clock.civic == Some(self.turn) {
            return Some(0.0);
        }
        let price = self.policy_change_cost(pid);
        (price > 0.0).then_some(price)
    }

    /// Make this turn one on which a civic was completed.
    #[cfg(test)]
    pub(crate) fn open_government(&mut self, pid: usize) {
        let clock = &mut self.players[pid].policy_clock;
        (clock.civic, clock.governed) = (Some(self.turn), None);
    }

    /// Whether the government can be changed now for nothing. The controllers
    /// wait for such a turn.
    pub(crate) fn government_is_free_to_change(&self, pid: usize) -> bool {
        self.government_change_cost(pid) == Some(0.0)
    }
}

#[cfg(test)]
mod tests;
