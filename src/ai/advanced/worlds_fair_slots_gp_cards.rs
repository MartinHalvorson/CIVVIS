//! `worlds-fair-slots-gp-cards`: promote unlocked Great Person Point policy
//! cards while `EMERGENCY_WORLDS_FAIR` is active and not yet safely won.
//!
//! **Why.** In Gathering Storm (`src/game/city/competitions.rs:599-619`),
//! `EMERGENCY_WORLDS_FAIR` awards `+1` Diplomatic Victory Point, `+100` Great
//! Person Points in every class, and `2` late-era Inspirations to first place,
//! and scores `1` point per Great Person Point generated per turn across all
//! classes. Slotting unlocked GPP cards (`nobel_prize`, `laissez_faire`,
//! `invention`, `inspiration`, `frescoes`, `literary_tradition`, `symphonies`,
//! `traveling_merchants`, `military_organization`, `navigation`, `revelation`,
//! `strategos`) spikes per-turn competition score by `+15..+40` points/turn
//! for the duration of the fair.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

const WORLDS_FAIR_GP_CARDS: &[&str] = &[
    "nobel_prize",
    "laissez_faire",
    "invention",
    "inspiration",
    "frescoes",
    "literary_tradition",
    "symphonies",
    "traveling_merchants",
    "military_organization",
    "navigation",
    "revelation",
    "strategos",
];

const WORLDS_FAIR_SAFE_LEAD: f64 = 30.0;

impl AdvancedAi {
    /// Promote unlocked Great Person Point policy cards when
    /// `EMERGENCY_WORLDS_FAIR` is running and we do not yet hold a comfortable
    /// first-place margin. Exact no-op while off.
    pub(super) fn promote_worlds_fair_gp_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cards: &mut Vec<&'static str>,
    ) {
        if !self.worlds_fair_slots_gp_cards
            || !self.plays_planning_rules()
            || objective == GrandStrategy::Recovery
        {
            return;
        }
        let Some(comp) = g.host_competition(pid, "EMERGENCY_WORLDS_FAIR") else {
            return;
        };
        if comp.ends <= g.turn {
            return;
        }
        let safely_ahead = match comp.rival {
            Some(rival) => comp.ours >= rival + WORLDS_FAIR_SAFE_LEAD,
            None => comp.leader > 0.0 && comp.ours > comp.leader + WORLDS_FAIR_SAFE_LEAD,
        };
        if safely_ahead {
            return;
        }
        let unlocked = g.available_policies(pid);
        let promote: Vec<&'static str> = WORLDS_FAIR_GP_CARDS
            .iter()
            .copied()
            .filter(|card| unlocked.contains(&Name::new(card)))
            .collect();
        if promote.is_empty() {
            return;
        }

        // Preserve top Diplomatic/loyalty/defense guards ahead of GPP surge cards.
        let keep_ahead = |card: &str| {
            matches!(
                card,
                "future_victory_diplomatic"
                    | "future_victory_science"
                    | "future_victory_culture"
                    | "future_victory_domination"
                    | "cryptography"
                    | "communications_office"
                    | "praetorium"
                    | "limitanei"
                    | "music_censorship"
                    | "integrated_space_cell"
            )
        };
        cards.retain(|c| !promote.contains(c));
        let insert_at = cards
            .iter()
            .position(|c| !keep_ahead(c))
            .unwrap_or(cards.len());
        cards.splice(insert_at..insert_at, promote);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::HostCompetition;

    fn fair_board() -> Game {
        let mut g = Game::new_full(2, 24, 16, 254_001, 200, 0, false);
        g.turn = 150;
        g.players[0].civics.insert(crate::name!("humanism"));
        g.players[0].civics.insert(crate::name!("enlightenment"));
        g.players[0].civics.insert(crate::name!("ideology"));
        g.replace_host_competitions(vec![HostCompetition {
            kind: "EMERGENCY_WORLDS_FAIR".to_string(),
            ends: 180,
            ours: 40.0,
            leader: 55.0,
            rival: Some(55.0),
        }]);
        g
    }

    #[test]
    fn worlds_fair_cards_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().worlds_fair_slots_gp_cards);
        assert!(!AdvancedAi::legacy().worlds_fair_slots_gp_cards);

        let g = fair_board();
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        frozen.enable_worlds_fair_slots_gp_cards();
        frozen.set_rival_rules_frozen();
        let mut cards = vec!["cryptography", "new_deal"];
        frozen.promote_worlds_fair_gp_cards(&g, 0, GrandStrategy::Diplomacy, &mut cards);
        assert_eq!(cards, vec!["cryptography", "new_deal"]);
    }

    #[test]
    fn promotes_unlocked_gp_cards_behind_cryptography_during_worlds_fair() {
        let g = fair_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_worlds_fair_slots_gp_cards();
        let mut cards = vec!["cryptography", "new_deal"];
        on.promote_worlds_fair_gp_cards(&g, 0, GrandStrategy::Diplomacy, &mut cards);
        assert_eq!(cards[0], "cryptography");
        assert!(
            cards.contains(&"invention") || cards.contains(&"frescoes"),
            "expected GPP cards promoted, got {cards:?}"
        );
        let new_deal_pos = cards.iter().position(|c| *c == "new_deal").unwrap();
        assert!(
            new_deal_pos > 1,
            "GPP cards should rank ahead of routine cards: {cards:?}"
        );
    }
}
