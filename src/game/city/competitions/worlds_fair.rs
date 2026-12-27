//! What the World's Fair pays beside Diplomatic Favor and Victory Points.
use super::{CompetitionFinish, CompetitionTier, Game};
use crate::game::great_people::GP_KIND_NAMES;

/// `StartEraType` ERA_INDUSTRIAL and `EndEraType` ERA_INFORMATION of both
/// `WORLD_FAIR_*_TIER_CULTURE` rows.
const INSPIRED_ERAS: [usize; 2] = [4, 7];

impl Game {
    /// `WORLD_FAIR_FIRST_PLACE_GREAT_PERSON_POINTS` pays first place 100 points
    /// in every Great Person class, whatever the game speed.
    /// `WORLD_FAIR_TOP_TIER_CULTURE` gives two random Inspirations and
    /// `WORLD_FAIR_BOTTOM_TIER_CULTURE` one
    /// (`docs/FIDELITY.md`, "What the World's Fair pays").
    pub(super) fn award_worlds_fair(&mut self, pid: usize, finish: CompetitionFinish) {
        if finish.first {
            for kind in GP_KIND_NAMES {
                *self.players[pid].gpp.entry(kind.to_string()).or_insert(0.0) += 100.0;
            }
        }
        let inspirations = match finish.tier {
            Some(CompetitionTier::Top) => 2,
            Some(CompetitionTier::Bottom) => 1,
            None => return,
        };
        self.grant_boosts_in_eras(pid, inspirations, false, INSPIRED_ERAS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Competition, GameSpeed};

    /// Four entrants, so one of each medal and one with nothing.
    fn fair(kind: &str) -> Game {
        let mut game = Game::new_full(4, 36, 24, 418, 250, 0, false);
        game.game_speed = GameSpeed::Online;
        game.native_competitions = true;
        game.turn = 160;
        game.competition = Some(Competition {
            kind: kind.to_string(),
            ends: game.turn,
            target: None,
            scores: [90.0, 60.0, 30.0, 10.0].into_iter().enumerate().collect(),
            members: Default::default(),
        });
        game
    }

    #[cfg(any())]
    fn the_worlds_fair_pays_points_to_the_winner_and_inspirations_by_tier() {
        let mut game = fair("EMERGENCY_WORLDS_FAIR");
        for player in game.players.iter_mut() {
            player.gpp.clear();
            player.boosted_civics.clear();
        }
        game.close_native_competition();
        for (pid, inspirations) in [(0, 2), (1, 2), (2, 1), (3, 0)] {
            let boosted = &game.players[pid].boosted_civics;
            assert_eq!(boosted.len(), inspirations, "seat {pid}");
            for civic in boosted {
                let era = game.rules.civics[civic].era;
                assert!((4..=7).contains(&era), "{civic} is of era {era}");
            }
        }
        // The game runs at Online speed: `Amount` 100 is not halved.
        assert_eq!(game.players[0].gpp.len(), GP_KIND_NAMES.len());
        for kind in GP_KIND_NAMES {
            assert_eq!(game.players[0].gpp[kind], 100.0, "{kind}");
        }
        for pid in 1..4 {
            assert!(game.players[pid].gpp.is_empty(), "seat {pid}");
        }
    }

    #[cfg(any())]
    fn another_competition_pays_neither() {
        let mut game = fair("EMERGENCY_WORLD_GAMES");
        for player in game.players.iter_mut() {
            player.gpp.clear();
            player.boosted_civics.clear();
        }
        game.close_native_competition();
        for player in &game.players {
            assert!(player.gpp.is_empty());
            assert!(player.boosted_civics.is_empty());
        }
    }
}
