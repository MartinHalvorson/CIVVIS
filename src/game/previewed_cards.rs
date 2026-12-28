//! The policy cards a live host has shown a rival to hold.
//!
//! The host does not list a rival's cards, but the preview of a blow names a
//! card's bonus on the unit that would take it. `mirror/previewed_cards.rs`
//! reads them; what they are worth in a fight is here. A planning view blanks a
//! rival's own `policies`, so these are kept with the other host facts, which
//! it does not. Empty in native games.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PreviewedCard {
    /// `POLICY_GOV_OLIGARCHY`: Oligarchy's bonus, kept under a later
    /// government.
    OligarchicLegacy,
    /// `POLICY_WARS_OF_RELIGION`.
    WarsOfReligion,
}

impl Game {
    #[inline]
    fn previewed_card(&self, owner: usize, card: PreviewedCard) -> bool {
        !self.observed_rival_cards.is_empty() && self.observed_rival_cards.contains(&(owner, card))
    }

    /// Oligarchy's bonus on a unit whose owner has left it, where a preview
    /// showed its card and the owner's deck does not.
    #[inline]
    pub(super) fn previewed_oligarchic_strength(&self, u: &Unit) -> f64 {
        if !self.previewed_card(u.owner, PreviewedCard::OligarchicLegacy)
            || !Self::oligarchy_applies(&self.rules.units[u.kind])
            || self.holds_legacy_card(u.owner, crate::name!("gov_oligarchy"))
        {
            return 0.0;
        }
        let oligarchy = &self.rules.governments["oligarchy"].effects;
        oligarchy.melee_combat_strength
    }

    /// Wars of Religion, from `owner`'s deck or as a preview showed it.
    pub(super) fn wars_of_religion_strength(&self, owner: usize, opponent: usize) -> f64 {
        let effect = crate::name!("different_religion_combat");
        let strength = if self.previewed_card(owner, PreviewedCard::WarsOfReligion) {
            self.rules.policies["wars_of_religion"]
                .effects
                .get_name(effect)
                .unwrap_or(0.0)
        } else {
            self.policy_effect(owner, effect)
        };
        if strength != 0.0 && self.of_another_religion(owner, opponent) {
            strength
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
