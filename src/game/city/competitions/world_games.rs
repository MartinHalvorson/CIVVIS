//! District Tourism earned in the World Games.
use super::{CompetitionFinish, CompetitionTier, Game};

/// First places won, and the Tourism each venue has from the bands reached.
const FIRST: &str = "competition:world_games_first";
const VENUE: &str = "competition:world_games_venue_tourism";
/// Saves from before prizes added up have the best band here: 2 the top one, 3
/// the bottom one, 1 the top one with first place.
const MEDAL: &str = "competition:world_games_medal";

impl Game {
    /// The rows add their `Amount` to what a district already draws (`c98788`),
    /// so a second win pays again.
    pub(super) fn award_world_games_tourism(&mut self, pid: usize, finish: CompetitionFinish) {
        let counters = &mut self.players[pid].counters;
        if finish.first {
            *counters.entry(FIRST.to_owned()).or_insert(0) += 1;
        }
        let venue = match finish.tier {
            Some(CompetitionTier::Top) => 2,
            Some(CompetitionTier::Bottom) => 1,
            None => return,
        };
        *counters.entry(VENUE.to_owned()).or_insert(0) += venue;
    }

    /// Take back every World Games prize, for a board that counts them anew.
    pub(super) fn forget_world_games_tourism(&mut self, pid: usize) {
        for key in [FIRST, VENUE, MEDAL] {
            self.players[pid].counters.remove(key);
        }
    }

    /// Per Campus and per qualifying venue, respectively:
    /// `WORLD_GAMES_FIRST_PLACE_CAMPUS_TOURISM` and the two rows for a band.
    pub(in crate::game) fn world_games_tourism(&self, pid: usize) -> (i64, i64) {
        let counters = &self.players[pid].counters;
        let count = |key: &str| counters.get(key).copied().unwrap_or(0);
        let (old_first, old_venue) = match count(MEDAL) {
            1 => (1, 2),
            2 => (0, 2),
            3 => (0, 1),
            _ => (0, 0),
        };
        (2 * (count(FIRST) + old_first), count(VENUE) + old_venue)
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

    #[test]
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
        // As good a score, but the second of two is in the bottom band.
        assert_eq!(game.world_games_tourism(1), (2, 1));
    }

    #[test]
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

    #[test]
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

    /// `civvis-t12-20261213T141326Z` won on turns 153 and 233: 4 Campuses took
    /// its Tourism from 8 to 16, and later 6 took it from 20 to 32.
    #[test]
    fn a_later_medal_pays_again() {
        let mut game = contest(&[1., 2., 3., 4.]);
        let (top, bottom) = (CompetitionTier::Top, CompetitionTier::Bottom);
        for (first, tier, expected) in [
            (false, Some(bottom), (0, 1)),
            (true, None, (2, 1)),
            (false, Some(top), (2, 3)),
            (false, None, (2, 3)),
            (true, Some(top), (4, 5)),
        ] {
            game.award_world_games_tourism(0, CompetitionFinish { first, tier });
            assert_eq!(game.world_games_tourism(0), expected);
        }
    }

    #[test]
    fn a_save_with_only_the_best_medal_keeps_what_it_paid() {
        for (medal, expected) in [(1, (2, 2)), (2, (0, 2)), (3, (0, 1))] {
            let mut game = contest(&[0.; 2]);
            let counters = &mut game.players[0].counters;
            counters.insert(MEDAL.to_owned(), medal);
            assert_eq!(game.world_games_tourism(0), expected);
        }
    }

    #[test]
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

    /// `GameOptions::ai_leaves_the_statue` (`gene_screen`'s calibrated rival chairs): such
    /// a seat trains no athletes in part of the World Games, and its own view has no
    /// contest to plan for then. The measured seat and an ordinary game keep them all.
    #[test]
    fn a_calibrated_rival_seat_leaves_part_of_the_world_games() {
        let mut game = contest(&[0.0, 0.0, 0.0]);
        game.competition.as_mut().unwrap().ends = game.turn + 20;
        game.handicap_exempt.insert(0);
        let trains = |game: &Game, pid: usize| {
            (0..600u64)
                .filter(|seed| {
                    let mut one = game.clone();
                    one.seed = *seed;
                    let takes_part = one.host_competition(pid, "EMERGENCY_WORLD_GAMES").is_some();
                    assert_eq!(
                        one.competition_shown_to(pid).is_some(),
                        takes_part,
                        "{seed}"
                    );
                    takes_part
                })
                .count() as f64
                / 6.0
        };
        game.difficulty = "deity".into();
        assert_eq!(trains(&game, 1), 100.0, "an ordinary game changes nothing");

        game.ai_leaves_the_statue = true;
        assert!((trains(&game, 1) - 55.0).abs() < 7.0);
        assert_eq!(trains(&game, 0), 100.0, "the measured seat");
        game.difficulty = "king".into();
        assert!((trains(&game, 1) - 17.0).abs() < 6.0);
    }
}
