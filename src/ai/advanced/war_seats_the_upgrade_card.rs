//! `war-seats-the-upgrade-card`: a seat at war with a major slots the
//! half-price upgrade card while two soldiers wait for an upgrade, whatever
//! victory it plays for.
//!
//! **Why (114 live games against RHAI, 2026-12).** In the last turns of the
//! 334 cities lost at war our soldiers near the city had a mean strength of
//! 35 and theirs 51: Archers, Heavy Chariots and Warriors against Line
//! Infantry and Crossbowmen. The successor's technology was often known. From
//! t75 to t124 the host refused 65-77% of our wartime upgrade offers for want
//! of Gold (an Archer to a Crossbowman costs 125 at Online speed).
//!
//! Professional Army halves that bill. On the 711 war turns where the card was
//! known and two or more upgrades waited, the cheapest was within reach on 45%
//! of them, and at half price on 82%. The card was slotted on 2% of war turns:
//! only a Domination seat asks for it
//! ([`AdvancedAi::domination_upgrade_policy`]).
//!
//! **What the gene does.** Every seat at war with a major counts its waiting
//! upgrades as a Domination seat does
//! ([`AdvancedAi::upgrade_card_applies`]), so the same three rules follow:
//! - the card takes an ordinary military seat while two upgrades wait, and
//!   leaves when none do;
//! - an upgrade is bought down to the wartime floor against the plan's target;
//! - Mercenaries, the card's civic, becomes a goal, but for these seats only
//!   when it is the next civic: its path is too long to start in a war.
//!
//! The protected cards, the material check and the host's own refusals hold as
//! before. Off, or at peace, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether this seat's waiting upgrades ask for the discount card.
    pub(super) fn upgrade_card_applies(&self, g: &Game, pid: usize) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || self.war_seat_wants_the_card(g, pid)
    }

    /// The gene's own case: at war with a living major.
    fn war_seat_wants_the_card(&self, g: &Game, pid: usize) -> bool {
        self.war_seats_the_upgrade_card
            && g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && g.is_at_war(pid, other.id)
            })
    }

    /// Whether Mercenaries is too far off to be this seat's goal. Never so for
    /// a Domination seat.
    pub(super) fn upgrade_civic_is_too_far(&self, g: &Game, pid: usize) -> bool {
        self.active_victory_target(g) != Some(VictoryTarget::Domination)
            && !g
                .available_civics(pid)
                .contains(&crate::name!("mercenaries"))
    }
}

#[cfg(test)]
mod tests;
