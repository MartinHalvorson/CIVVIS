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
//! bonuses sees both. Combat Strength depends on the unit and is added up here.

use super::strength_reach::Reach;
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

    /// What each of `pid`'s legacy cards keeps of the government that left it.
    #[inline]
    pub(super) fn government_legacies(&self, pid: usize) -> impl Iterator<Item = &GovEffects> {
        if self.query_memo.policy_reads_on.get() {
            self.note_government_legacy_reads();
        }
        let holds_some = |player: &&Player| {
            !player.policies.is_empty()
                && player.anarchy_turns == 0
                && self.deck_fact(pid).holds_legacy
        };
        (self.players.get(pid).filter(holds_some))
            .into_iter()
            .flat_map(|player| player.policies.iter())
            .filter_map(|&card| {
                let card = self.rules.policies.get_interned(card)?;
                card.legacy_effects.as_deref()
            })
    }

    /// Whether `owner` holds this legacy card, outside Anarchy.
    #[inline]
    pub(super) fn holds_legacy_card(&self, owner: usize, card: Name) -> bool {
        self.note_policy_card_read(card);
        let player = &self.players[owner];
        !player.policies.is_empty() && player.anarchy_turns == 0 && player.policies.contains(&card)
    }

    /// The sum of `read` over `pid`'s government and the cards of those it has
    /// left: one number of [`Self::gov_effects`] without the others.
    #[inline]
    pub(super) fn government_sum(&self, pid: usize, read: impl Fn(&GovEffects) -> f64) -> f64 {
        let own = self
            .player_gov_spec(pid)
            .map_or(0.0, |spec| read(&spec.effects));
        own + self.government_legacies(pid).map(read).sum::<f64>()
    }

    /// The units of [`Reach::Card`], and those a government adds to them.
    fn government_reaches(&self, effects: &GovEffects, u: &Unit) -> bool {
        self.reaches(Reach::Card, u)
            || match self.rules.units[u.kind].promotion_class.as_str() {
                "giant_death_robot" | "warrior_monk" => effects.strength_reaches_robots > 0.0,
                "naval_carrier" => effects.strength_reaches_carriers > 0.0,
                _ => false,
            }
    }

    #[inline]
    fn strength_from(&self, effects: &GovEffects, u: &Unit) -> f64 {
        let mut strength = 0.0;
        if effects.combat_strength != 0.0 && self.government_reaches(effects, u) {
            strength += effects.combat_strength;
        }
        if effects.melee_combat_strength != 0.0
            && Self::oligarchy_applies(&self.rules.units[u.kind])
        {
            strength += effects.melee_combat_strength;
        }
        if effects.promotion_combat_strength != 0.0 && !u.promotions.is_empty() {
            let spec = &self.rules.units[u.kind];
            if spec.class == "military" && spec.promotion_class != "giant_death_robot" {
                strength += effects.promotion_combat_strength * u.promotions.len() as f64;
            }
        }
        strength
    }

    #[inline]
    fn attack_strength_from(&self, effects: &GovEffects, u: &Unit) -> f64 {
        if effects.attack_combat_strength != 0.0 && self.government_reaches(effects, u) {
            effects.attack_combat_strength
        } else {
            0.0
        }
    }

    /// Combat Strength `u` has of its government and of the cards of those its
    /// owner has left, whoever attacks.
    #[inline]
    pub(super) fn government_strength(&self, u: &Unit) -> f64 {
        self.government_sum(u.owner, |effects| self.strength_from(effects, u))
            + self.previewed_oligarchic_strength(u)
    }

    /// ... and what it has more when it attacks: Fascism's
    /// `FASCISM_REQUIREMENTS` is a single `REQUIREMENT_PLAYER_IS_ATTACKING`.
    #[inline]
    pub(super) fn government_attack_strength(&self, u: &Unit) -> f64 {
        self.government_sum(u.owner, |effects| self.attack_strength_from(effects, u))
    }

    /// [`Self::government_strength`] and [`Self::government_attack_strength`], read together.
    #[inline]
    pub(super) fn government_strengths(&self, u: &Unit) -> (f64, f64) {
        let read = |effects: &GovEffects| {
            (
                self.strength_from(effects, u),
                self.attack_strength_from(effects, u),
            )
        };
        let own = self.player_gov_spec(u.owner);
        let (always, attacking) = own.map_or((0.0, 0.0), |spec| read(&spec.effects));
        let (mut kept, mut kept_attacking) = (0.0, 0.0);
        for (always, attacking) in self.government_legacies(u.owner).map(read) {
            kept += always;
            kept_attacking += attacking;
        }
        (
            always + kept + self.previewed_oligarchic_strength(u),
            attacking + kept_attacking,
        )
    }

    /// ... and in a fight on `ground`, the tile under attack, if that is not its
    /// owner's own land. An embarked unit has nothing of a card.
    #[inline]
    pub(super) fn government_ground_strength(&self, u: &Unit, ground: Pos) -> f64 {
        self.government_sum(u.owner, |effects| {
            if effects.away_combat_strength != 0.0
                && self.government_reaches(effects, u)
                && self.territory_owner_at(ground) != Some(u.owner)
                && !(ground == u.pos && self.is_embarked(u))
            {
                effects.away_combat_strength
            } else {
                0.0
            }
        })
    }
}

#[cfg(test)]
mod league_tests;
#[cfg(test)]
mod tests;
