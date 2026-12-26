//! The card a government leaves behind.
//!
//! `Governments.PolicyToUnlock` names a wildcard card for each government of
//! the first three tiers. The Government Plaza building of a tier
//! (`UnlocksGovernmentPolicy`) earns the card of the government held when it
//! is finished, or, if none of that tier is, of the last one that was. The card
//! keeps the government's own bonus, but not its percentage (Autocracy's
//! Wonders, Monarchy's Envoys), and cannot sit beside the government itself.
//!
//! What a card pays is data (`PolicySpec::legacy_effects`). `Game::gov_effects`
//! adds it to the government in power, so every reader of a government's
//! bonuses sees both. Combat Strength depends on the unit and is added here.

use super::*;
use crate::rules::GovEffects;

impl Player {
    /// The government that `tier`'s Plaza building fixes a card for, and
    /// whether it is fixed.
    fn legacy_of_tier(&mut self, tier: u8) -> Option<(&mut Option<Name>, &mut bool)> {
        match tier {
            1 => Some((
                &mut self.tier_one_government,
                &mut self.tier_one_legacy_unlocked,
            )),
            2 => Some((
                &mut self.tier_two_government,
                &mut self.tier_two_legacy_unlocked,
            )),
            3 => Some((
                &mut self.tier_three_government,
                &mut self.tier_three_legacy_unlocked,
            )),
            _ => None,
        }
    }

    fn earned_legacy_of(&self, government: Name) -> bool {
        [
            (self.tier_one_government, self.tier_one_legacy_unlocked),
            (self.tier_two_government, self.tier_two_legacy_unlocked),
            (self.tier_three_government, self.tier_three_legacy_unlocked),
        ]
        .contains(&(Some(government), true))
    }
}

impl Game {
    /// Keep `government` as the one its tier's Plaza building will honour,
    /// unless that building already stands.
    pub(super) fn remember_government_of_tier(&mut self, pid: usize, government: &str) {
        let Some(tier) = self.government_tier(pid) else {
            return;
        };
        if let Some((held, false)) = self.players[pid]
            .legacy_of_tier(tier)
            .map(|(held, fixed)| (held, *fixed))
        {
            *held = Some(Name::new(government));
        }
    }

    /// A Plaza building of `tier` is finished: the card is earned.
    pub(super) fn earn_government_legacy(&mut self, pid: usize, tier: u8) {
        if let Some((_, fixed)) = self.players[pid].legacy_of_tier(tier) {
            *fixed = true;
        }
    }

    /// Whether a card left by `legacy_of` may be slotted: not under that
    /// government, and only once earned. A host's menu lists only earned cards,
    /// so it stands in for a history a fresh mirror has not seen. Any other
    /// card passes.
    pub(super) fn legacy_card_open(
        player: &Player,
        legacy_of: Option<Name>,
        on_host_menu: bool,
    ) -> bool {
        legacy_of.is_none_or(|left| {
            player.government.as_deref() != Some(left.as_str())
                && (on_host_menu || player.earned_legacy_of(left))
        })
    }

    /// Add what `pid`'s legacy cards keep to the government in power.
    #[inline]
    pub(super) fn add_government_legacies(&self, pid: usize, effects: &mut GovEffects) {
        if self.query_memo.policy_reads_on.get() {
            self.note_government_legacy_reads();
        }
        let Some(player) = self.players.get(pid) else {
            return;
        };
        if player.policies.is_empty()
            || player.anarchy_turns > 0
            || !self.deck_fact(pid).holds_legacy
        {
            return;
        }
        for card in &player.policies {
            if let Some(kept) = self
                .rules
                .policies
                .get_interned(*card)
                .and_then(|spec| spec.legacy_effects.as_deref())
            {
                effects.add_legacy(kept);
            }
        }
    }

    /// Whether `owner` holds this legacy card, outside Anarchy.
    #[inline]
    pub(super) fn holds_legacy_card(&self, owner: usize, card: Name) -> bool {
        self.note_policy_card_read(card);
        let player = &self.players[owner];
        !player.policies.is_empty() && player.anarchy_turns == 0 && player.policies.contains(&card)
    }

    /// Fascism's card, `FASCISM_LEGACY_ATTACK_BUFF`: like the government's own
    /// bonus, for the attacker only.
    #[inline]
    pub(super) fn fascist_legacy_strength(&self, u: &Unit) -> f64 {
        if self.holds_legacy_card(u.owner, crate::name!("gov_fascism"))
            && self.reaches(strength_reach::Reach::Card, u)
        {
            self.rules.governments["fascism"].effects.combat_strength
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
