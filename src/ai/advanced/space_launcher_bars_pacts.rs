//! `space-launcher-bars-pacts`: refuse offering or accepting Friendship and
//! Alliance pacts with any met major rival that has publicly landed a Space
//! Race project.
//!
//! **Why.** In Civ VI Gathering Storm, signing a Declaration of Friendship or
//! Alliance with an active Space Race rival locks out war/pillage for 30 turns,
//! blocks all offensive Spy missions (including `Disrupt Rocketry`) against an
//! Ally, and risks handing them Research Alliance Science. CIVVIS already pairs
//! `faith_war_v2_bars_pact` and `culture_leader_bars_pact` across all six
//! incoming and outgoing pact gates, yet lacked the symmetric Space Race guard
//! (observed live in Series 3 Game 5 turn 229 when `score-seat-keeps-friends`
//! offered Friendship to a Space launcher two turns after deploying a Disrupt
//! Rocketry Spy against them).
//!
//! **What the gene does.** When enabled on a planning controller with Science
//! Victory enabled, returns `true` for any met, living, non-team major rival
//! with `!rival.science_projects.is_empty()` (strictly public World Rankings
//! information), wired alongside `culture_leader_bars_pact` in incoming deal
//! evaluation, alliance offers, `score-seat-keeps-friends`, protective
//! friendship, coalition alliances, and military alliance shield.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Whether `rival` is a met, living, non-team major that has publicly landed
    /// at least one Space Race project, barring new Friendship and Alliance
    /// pacts while `space-launcher-bars-pacts` is enabled. Exact `false` off.
    pub(super) fn space_launcher_bars_pact(&self, g: &Game, pid: usize, rival: usize) -> bool {
        if !self.space_launcher_bars_pacts
            || !self.plays_planning_rules()
            || !g.victory_conditions.science
            || rival == pid
            || g.same_team(pid, rival)
            || !g.has_met(pid, rival)
        {
            return false;
        }
        g.players
            .get(rival)
            .is_some_and(|p| p.alive && p.is_major() && !p.science_projects.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::DealItems;

    fn space_pact_board() -> Game {
        let mut g = Game::new_full(3, 30, 20, 197_001, 250, 0, false);
        for pid in 0..3 {
            g.current = pid;
            let unit = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| g.units[uid].kind == "settler")
                .unwrap();
            g.apply(pid, &Action::FoundCity { unit }).unwrap();
        }
        g.current = 0;
        g.turn = 180;
        g.at_war.clear();
        g.record_contact(0, 1);
        g.record_contact(0, 2);
        g.players[1]
            .science_projects
            .insert("earth_satellite".to_string());
        g.board_written();
        g
    }

    #[test]
    fn space_launcher_bars_pacts_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().space_launcher_bars_pacts);
        assert!(!AdvancedAi::legacy().space_launcher_bars_pacts);

        let g = space_pact_board();
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_space_launcher_bars_pacts();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.space_launcher_bars_pact(&g, 0, 1));
    }

    #[test]
    fn bars_pacts_with_space_launcher_across_incoming_deals_and_lease() {
        let g = space_pact_board();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Diplomacy,
            target_rival: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };

        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_space_launcher_bars_pacts();

        // Blocks player 1 (landed earth_satellite), allows player 2 (no launches).
        assert!(!off.space_launcher_bars_pact(&g, 0, 1));
        assert!(on.space_launcher_bars_pact(&g, 0, 1));
        assert!(!on.space_launcher_bars_pact(&g, 0, 2));

        // Incoming Friendship deal from player 1 is rejected when on.
        let friend_deal = DealItems {
            friendship: true,
            ..DealItems::default()
        };
        assert!(off.deal_items_value(&g, 0, 1, &friend_deal, &plan) > 0.0);
        assert_eq!(on.deal_items_value(&g, 0, 1, &friend_deal, &plan), -1_000.0);
        assert!(on.deal_items_value(&g, 0, 2, &friend_deal, &plan) > 0.0);

        // Score-seat-keeps-friends lease spares player 1 when on.
        let mut score_on = AdvancedAi::targeting(VictoryTarget::Score);
        score_on.enable_score_seat_keeps_friends();
        score_on.enable_space_launcher_bars_pacts();
        let spared = score_on.score_seat_keeps_friends_lease(&g, 0).unwrap();
        assert!(spared.contains(&1));
        assert!(!spared.contains(&2));
    }
}
