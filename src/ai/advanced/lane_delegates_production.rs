//! `lane-delegates-production-2`: an assigned lane's cities take the
//! unassigned seat's production dispatch for the whole game.
//!
//! The turn driver hands an assigned lane's every city to the strategic scorer
//! (`advanced_production`). An unassigned seat runs that scorer only in
//! Recovery, under `expansion_dispatch`, or for an appointed war, and gives
//! every remaining queue to `advanced_support_production` and the baseline
//! city governor (`delegated_cities`), which also spends its Gold. On 32
//! paired King games the Science lane put 32% of its Production into Settlers
//! and soldiers by turn 100 against the unassigned seat's 21%, and stood at
//! 1.8 trade routes against 3.0.
//!
//! With this gene the Science lane gained +2.35 pp (z +4.78) of score share on
//! the same seeds. Version one, which returned the cities to the scorer at the
//! halfway mark, lost 1.42 pp of wins over thirty batches (z -23.8) and was
//! removed on 2026-12-17.
//!
//! The lane's reservations and victory purchases still run ahead of the
//! routine governors. An appointed war and Recovery keep the scorer, as they
//! do for an unassigned seat.
use super::{AdvancedAi, VictoryTarget};

impl AdvancedAi {
    /// Whether an assigned lane's cities take the unassigned seat's production
    /// dispatch: the gene is on and a lane is assigned.
    pub(super) fn lane_delegates_now(&self, active_victory_target: Option<VictoryTarget>) -> bool {
        active_victory_target.is_some() && self.lane_delegates_production_2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{run_game, Ai};
    use crate::game::{Game, GameOptions};

    #[test]
    fn only_an_assigned_lane_delegates() {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(
            !ai.lane_delegates_now(Some(VictoryTarget::Science)),
            "off by default"
        );
        ai.enable_lane_delegates_production_2();
        assert!(ai.lane_delegates_now(Some(VictoryTarget::Science)));
        assert!(
            !ai.lane_delegates_now(None),
            "an unassigned seat already takes this dispatch"
        );
    }

    fn played(target: Option<VictoryTarget>, gene: bool) -> String {
        let seed = crate::rng::fixture_seed("LANEDELEGATES", 92_416);
        // After hidden deposits stopped paying early, the first 20 turns
        // of this opening had identical queues under both managers. Give
        // expansion time to reach a contested production choice.
        let mut game = Game::new_with(GameOptions::new(3, 32, 20, seed, 80, 1));
        let mut ais: Vec<AdvancedAi> = game
            .players
            .iter()
            .map(|_| {
                let mut ai = match target {
                    Some(target) => AdvancedAi::targeting(target),
                    None => AdvancedAi::new(),
                };
                if gene {
                    ai.enable_lane_delegates_production_2();
                }
                ai
            })
            .collect();
        assert!(!ais[0].uses_player_observation());
        run_game(&mut game, &mut ais);
        serde_json::to_string(&game.log).expect("the action log serializes")
    }

    /// Pinned by the whole decision stream: the gene changes what an
    /// assigned lane builds and nothing an unassigned seat does.
    #[test]
    fn the_gene_moves_an_assigned_lane_and_leaves_an_unassigned_seat_alone() {
        assert_ne!(
            played(Some(VictoryTarget::Science), true),
            played(Some(VictoryTarget::Science), false),
            "an assigned lane's queues change hands"
        );
        assert_eq!(
            played(None, true),
            played(None, false),
            "an unassigned seat already takes the dispatch"
        );
    }
}
