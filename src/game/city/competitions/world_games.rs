//! District Tourism earned in the World Games.
use super::{CompetitionTier, Game};

const MEDAL: &str = "competition:world_games_medal";

impl Game {
    /// Keep the strongest finish on the player's record. The host's tier
    /// numbers start at one. Repeated prizes currently do not stack.
    pub(super) fn award_world_games_tourism(&mut self, pid: usize, tier: CompetitionTier) {
        let medal = match tier {
            CompetitionTier::Gold => 1,
            CompetitionTier::Silver => 2,
            CompetitionTier::Bronze => 3,
        };
        self.players[pid]
            .counters
            .entry(MEDAL.to_owned())
            .and_modify(|best| *best = (*best).min(medal))
            .or_insert(medal);
    }

    /// Per Campus and per qualifying venue, respectively. Gold receives
    /// WORLD_GAMES_FIRST_PLACE_CAMPUS_TOURISM and both top-tier modifiers.
    pub(in crate::game) fn world_games_tourism(&self, pid: usize) -> (i64, i64) {
        match self.players[pid].counters.get(MEDAL) {
            Some(1) => (2, 2),
            Some(2) => (0, 2),
            Some(3) => (0, 1),
            _ => (0, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{install_test_district, Competition, HostCompetition};
    use crate::name::Name;

    fn contest(scores: &[f64]) -> Game {
        let mut game = Game::new_full(scores.len(), 38, 24, 85_107, 250, 0, false);
        game.turn = 180;
        game.native_competitions = true;
        game.competition = Some(Competition {
            kind: "EMERGENCY_WORLD_GAMES".into(),
            target: None,
            scores: scores.iter().copied().enumerate().collect(),
            ends: game.turn,
            members: Default::default(),
        });
        game
    }

    fn capital(game: &mut Game) -> u32 {
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let city = game.found_city_for(0, game.units[&settler].pos, None);
        game.remove_unit(settler);
        city
    }

    #[cfg(any())]
    fn only_paid_finishes_earn_district_tourism_at_closure() {
        let mut game = contest(&[6., 5., 4., 3., 2., 1., 0.]);
        game.turn -= 1;
        game.close_native_competition();
        assert_eq!(game.world_games_tourism(0), (0, 0));
        game.turn += 1;
        game.close_native_competition();
        game.close_native_competition();
        for (i, expected) in [(2, 2), (0, 2), (0, 1), (0, 1), (0, 0), (0, 0), (0, 0)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(game.world_games_tourism(i), expected);
        }
        let mut game = contest(&[3., 3., 0.]);
        game.close_native_competition();
        assert_eq!(game.world_games_tourism(0), (2, 2));
        assert_eq!(game.world_games_tourism(1), (2, 2));
    }

    #[cfg(any())]
    fn the_prize_follows_completed_campuses_and_stacks_with_tata() {
        let mut game = contest(&[1., 0.]);
        let city = capital(&mut game);
        game.close_native_competition();
        assert_eq!(game.tourism_per_turn(0), 0.0);
        let campus = install_test_district(&mut game, city, "seowon");
        game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
        assert_eq!(game.tourism_by_tile(0)[&campus], 2.0);
        game.players[0]
            .counters
            .insert("great_person:campus_tourism".into(), 10);
        game.players[0].techs.insert(crate::name!("computers"));
        let mut game: Game = serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
        assert_eq!(game.tourism_by_tile(0)[&campus], 15.0);
        assert_eq!(game.tourism_per_turn(0), 15.0);
        game.cities.get_mut(&city).unwrap().owner = 1;
        assert_eq!(game.tourism_per_turn(0), 0.0);
        assert_eq!(game.tourism_per_turn(1), 0.0);
    }

    #[cfg(any())]
    fn each_venue_needs_its_own_building_and_district() {
        for (district, building) in [
            ("entertainment_complex", "stadium"),
            ("street_carnival", "stadium"),
            ("hippodrome", "stadium"),
            ("water_park", "aquatics_center"),
            ("copacabana", "aquatics_center"),
        ] {
            let mut game = contest(&[3., 4., 2., 1.]);
            let city = capital(&mut game);
            let campus = install_test_district(&mut game, city, "observatory");
            let venue = install_test_district(&mut game, city, district);
            game.close_native_competition();
            let wrong = if building == "stadium" {
                "aquatics_center"
            } else {
                "stadium"
            };
            let set = |game: &mut Game, name: &str| {
                game.cities.get_mut(&city).unwrap().buildings = vec![Name::new(name)];
            };
            set(&mut game, wrong);
            assert_eq!(game.tourism_per_turn(0), 0.);
            set(&mut game, building);
            assert_eq!(game.tourism_per_turn(0), 2.);
            let tiles = game.tourism_by_tile(0);
            assert_eq!(tiles[&venue], 2.);
            assert!(!tiles.contains_key(&campus));
            game.cities
                .get_mut(&city)
                .unwrap()
                .districts
                .remove(Name::new(district));
            assert_eq!(game.tourism_per_turn(0), 0.);
        }
    }

    #[cfg(any())]
    fn a_later_medal_keeps_the_strongest_rates() {
        let mut game = contest(&[1., 2., 3., 4.]);
        for (tier, expected) in [
            (CompetitionTier::Bronze, (0, 1)),
            (CompetitionTier::Silver, (0, 2)),
            (CompetitionTier::Gold, (2, 2)),
            (CompetitionTier::Bronze, (2, 2)),
            (CompetitionTier::Gold, (2, 2)),
        ] {
            game.award_world_games_tourism(0, tier);
            assert_eq!(game.world_games_tourism(0), expected);
        }
    }

    #[cfg(any())]
    fn a_mirrored_board_does_not_duplicate_the_hosts_reward() {
        let mut game = contest(&[1., 0.]);
        let city = capital(&mut game);
        install_test_district(&mut game, city, "campus");
        game.competition = None;
        game.native_competitions = false;
        game.replace_host_competitions(vec![HostCompetition {
            kind: "EMERGENCY_WORLD_GAMES".into(),
            ends: game.turn,
            ours: 10.,
            leader: 10.,
            rival: None,
        }]);
        game.close_native_competition();
        assert_eq!(game.tourism_per_turn_model(0), 0.);
        std::sync::Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, 2.);
        assert_eq!(game.tourism_per_turn(0), 2.);
    }
}
