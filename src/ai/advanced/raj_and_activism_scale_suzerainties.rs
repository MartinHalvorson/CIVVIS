//! `raj-and-activism-scale-suzerainties`: dynamically promote
//! `international_space_agency` (+5% Science/Suzerainty),
//! `collective_activism` (+5% Culture/Suzerainty), and `raj` (+2 Sci/Cul/
//! Faith/Gold per Suzerainty) across every non-Recovery planning lane when
//! holding at least three City-State Suzerainties.
//!
//! **Why.** In `policies/deck.rs`, `raj` is absent from Science, Culture,
//! and Conquest portfolios, `collective_activism` is absent from Science,
//! Religion, and Conquest, and `international_space_agency` is absent from
//! Culture, Religion, and Conquest. At 3+ Suzerainties these three
//! Diplomatic-slot cards grant >= +15% Science, >= +15% Culture (accelerating
//! civics and Domestic Tourists defense), and >= +24 raw yields/turn without
//! competing for Economic or Military policy slots.
//!
//! **What the gene does.** When enabled on a non-Recovery planning controller
//! holding >= 3 live City-State Suzerainties, promotes available qualifying
//! cards among `international_space_agency`, `collective_activism`, and `raj`
//! (ordered by lane synergy) behind any existing Diplomatic defense/loyalty
//! cards (`music_censorship`, `praetorium`, `communications_office`) and
//! ahead of routine Diplomatic filler.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

/// Minimum active City-State Suzerainties before promoting Suzerainty multipliers.
const SUZERAINTY_CARD_MIN_SUZERAINS: usize = 3;

const DIPLOMATIC_DEFENSE_CARDS: [&str; 3] =
    ["music_censorship", "praetorium", "communications_office"];

impl AdvancedAi {
    /// Promote `international_space_agency`, `collective_activism`, and `raj`
    /// when holding >= 3 City-State Suzerainties. Exact no-op while off.
    pub(super) fn promote_suzerainty_multiplier_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cards: &mut Vec<&'static str>,
    ) {
        if !self.raj_and_activism_scale_suzerainties
            || !self.plays_planning_rules()
            || objective == GrandStrategy::Recovery
        {
            return;
        }
        let suzerains = g
            .players
            .iter()
            .filter(|p| p.alive && p.is_city_state() && g.suzerain_of(p.id) == Some(pid))
            .count();
        if suzerains < SUZERAINTY_CARD_MIN_SUZERAINS {
            return;
        }

        let available = g.available_policies(pid);
        let slotted = &g.players[pid].policies;
        let order: [&'static str; 3] = match objective {
            GrandStrategy::Culture | GrandStrategy::Diplomacy => {
                ["collective_activism", "international_space_agency", "raj"]
            }
            _ => ["international_space_agency", "collective_activism", "raj"],
        };

        let promoted: Vec<&'static str> = order
            .into_iter()
            .filter(|&card| {
                let n = Name::new(card);
                available.contains(&n) || slotted.contains(&n)
            })
            .collect();
        if promoted.is_empty() {
            return;
        }

        cards.retain(|c| !promoted.contains(c));
        // Keep any already-leading Diplomatic defense/loyalty cards ahead.
        let insert_at = cards
            .iter()
            .rposition(|c| DIPLOMATIC_DEFENSE_CARDS.contains(c))
            .map_or(0, |idx| idx + 1);
        cards.splice(insert_at..insert_at, promoted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suzerain_board(count: usize) -> Game {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 213_001, 200, 4));
        for idx in 0..g.players.len() {
            g.players[idx].envoys.clear();
        }
        let minors: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.alive && p.is_city_state())
            .map(|p| p.id)
            .take(count)
            .collect();
        assert_eq!(minors.len(), count);
        for cs in minors {
            g.players[0].envoys.push((cs, 5));
        }
        g.players[0].civics.insert(crate::name!("colonialism"));
        g.players[0].civics.insert(crate::name!("globalization"));
        g.players[0].civics.insert(crate::name!("social_media"));
        g.board_written();
        g
    }

    #[test]
    fn raj_and_activism_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().raj_and_activism_scale_suzerainties);
        assert!(!AdvancedAi::legacy().raj_and_activism_scale_suzerainties);

        let g = suzerain_board(3);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_raj_and_activism_scale_suzerainties();
        frozen.set_rival_rules_frozen();
        let mut cards = vec!["charismatic_leader", "cryptography"];
        frozen.promote_suzerainty_multiplier_cards(&g, 0, GrandStrategy::Science, &mut cards);
        assert_eq!(cards, vec!["charismatic_leader", "cryptography"]);
    }

    #[test]
    fn promotes_suzerain_cards_at_three_suzerainties_and_respects_defense_and_threshold() {
        // Below threshold (2 suzerainties): no change.
        let g2 = suzerain_board(2);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_raj_and_activism_scale_suzerainties();
        let mut cards2 = vec!["charismatic_leader", "cryptography"];
        on.promote_suzerainty_multiplier_cards(&g2, 0, GrandStrategy::Science, &mut cards2);
        assert_eq!(cards2, vec!["charismatic_leader", "cryptography"]);

        // At 3 suzerainties: promotes ISA, Collective Activism, and Raj behind music_censorship.
        let g3 = suzerain_board(3);
        let mut cards3 = vec!["music_censorship", "charismatic_leader", "cryptography"];
        on.promote_suzerainty_multiplier_cards(&g3, 0, GrandStrategy::Science, &mut cards3);
        assert_eq!(
            cards3[..4],
            [
                "music_censorship",
                "international_space_agency",
                "collective_activism",
                "raj"
            ]
        );

        // Recovery skips promotion.
        let mut cards_rec = vec!["charismatic_leader", "cryptography"];
        on.promote_suzerainty_multiplier_cards(&g3, 0, GrandStrategy::Recovery, &mut cards_rec);
        assert_eq!(cards_rec, vec!["charismatic_leader", "cryptography"]);
    }
}
