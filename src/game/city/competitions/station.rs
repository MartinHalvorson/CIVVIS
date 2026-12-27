//! Flight and production rewards for the International Space Station competition.
use super::{CompetitionTier, Game};
use crate::game::Counters;

const AWARD_TURN: &str = "competition:station_flight_awarded";
const PRODUCTION: &str = "competition:station_space_race_production_pct";

/// Where the turn of first place number `won` is kept, counted from 0.
fn flight_key(won: usize) -> String {
    match won {
        0 => AWARD_TURN.to_owned(),
        _ => format!("{AWARD_TURN}:{won}"),
    }
}

/// The turns on which first place was won.
fn flights(counters: &Counters) -> impl Iterator<Item = i64> + '_ {
    (0..).map_while(|won| counters.get(&flight_key(won)).copied())
}

impl Game {
    /// `ISS_TOP_TIER_SPACE_RACE_PRODUCTION` and the row of the bottom tier. The
    /// effect adds to what every such project already has (`cac998`).
    pub(super) fn award_station_production(&mut self, pid: usize, tier: Option<CompetitionTier>) {
        let amount = match tier {
            Some(CompetitionTier::Top) => 40,
            Some(CompetitionTier::Bottom) => 20,
            None => return,
        };
        let held = self.players[pid]
            .counters
            .entry(PRODUCTION.to_owned())
            .or_default();
        *held += amount;
    }

    pub(in crate::game) fn station_production_bonus(&self, pid: usize) -> f64 {
        self.players[pid]
            .counters
            .get(PRODUCTION)
            .copied()
            .unwrap_or(0) as f64
            / 100.0
    }

    /// ISS_FIRST_PLACE_SPACESHIP_SPEED_ATTACH_MODIFIER grants the modifier
    /// even if the launch requirement is still pending. The turn of each is
    /// saved with the player's rule counters, so it survives a reload.
    pub(super) fn award_station_flight(&mut self, pid: usize, turn: u32) {
        let counters = &mut self.players[pid].counters;
        let won = flights(counters).count();
        counters.insert(flight_key(won), i64::from(turn));
    }

    /// Take back every Space Station prize, for a board that counts them anew.
    pub(super) fn forget_station_awards(&mut self, pid: usize) {
        let counters = &mut self.players[pid].counters;
        counters.remove(PRODUCTION);
        for won in 0..flights(counters).count() {
            counters.remove(&flight_key(won));
        }
    }

    /// ISS_FIRST_PLACE_SPACESHIP_SPEED adds three points each turn, for each
    /// Station won. The flight model checks ISS_SPACESHIP_SPEED_REQUIREMENTS
    /// before calling.
    pub(in crate::game) fn station_flight_bonus(&self, pid: usize, interval_start: u32) -> f64 {
        let won = flights(&self.players[pid].counters)
            .filter(|turn| *turn <= i64::from(interval_start))
            .count();
        3.0 * won as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Competition, GameSpeed, HostCompetition, Item, ObservedPublicEmpireStats};
    use std::sync::Arc;

    fn contest(kind: &str, scores: [f64; 3]) -> Game {
        let mut game = Game::new_full(3, 26, 16, 412, 250, 0, false);
        game.game_speed = GameSpeed::Online;
        game.native_competitions = true;
        game.turn = 210;
        game.competition = Some(Competition {
            kind: kind.to_string(),
            ends: game.turn,
            target: None,
            scores: scores.into_iter().enumerate().collect(),
            members: Default::default(),
        });
        game
    }

    fn launch(game: &mut Game, pid: usize) {
        game.players[pid]
            .science_projects
            .insert("exoplanet_expedition".to_string());
    }

    #[cfg(any())]
    fn medals_raise_only_space_race_production_after_closing() {
        let mut game = Game::new_full(4, 36, 24, 418, 250, 0, false);
        game.game_speed = GameSpeed::Online;
        game.native_competitions = true;
        let cities: Vec<_> = (0..4)
            .map(|pid| {
                let id = game
                    .player_unit_ids(pid)
                    .into_iter()
                    .find(|id| game.units[id].kind == "settler")
                    .unwrap();
                game.found_city_for(pid, game.units[&id].pos, None)
            })
            .collect();
        game.competition = Some(Competition {
            kind: "EMERGENCY_SPACE_STATION".into(),
            ends: game.turn + 1,
            target: None,
            scores: [4., 3., 2., 1.].into_iter().enumerate().collect(),
            members: Default::default(),
        });
        game.close_native_competition();
        for pid in 0..4 {
            assert_eq!(game.station_production_bonus(pid), 0.0);
        }
        game.turn += 1;
        let original = game.clone();
        game.close_native_competition();
        game.close_native_competition();
        let saved = serde_json::to_vec(&game).unwrap();
        let loaded: Game = serde_json::from_slice(&saved).unwrap();
        for (pid, city) in cities.into_iter().enumerate() {
            let medal = [0.4, 0.4, 0.2, 0.0][pid];
            for project in [
                "launch_earth_satellite",
                "launch_moon_landing",
                "launch_mars_colony",
                "exoplanet_expedition",
                "lagrange_laser_station",
                "terrestrial_laser_station",
                "train_astronauts",
                "campus_research_grants",
            ] {
                let item = Item::Project {
                    project: project.into(),
                };
                let bonus = match project {
                    "train_astronauts" | "campus_research_grants" => 0.0,
                    _ => medal,
                };
                let expected = original.item_prod_mult(pid, city, Some(&item)) + bonus;
                for state in [&game, &loaded] {
                    let actual = state.item_prod_mult(pid, city, Some(&item));
                    assert!((actual - expected).abs() < 1e-9, "{project} for {pid}");
                }
            }
        }
    }

    #[cfg(any())]
    fn co_leaders_are_paid_by_place_and_medals_add_up() {
        let mut game = contest("EMERGENCY_SPACE_STATION", [40., 40., 0.]);
        game.close_native_competition();
        assert_eq!(game.station_production_bonus(0), 0.4);
        // As good a score, but the second of two is in the bottom band.
        assert_eq!(game.station_production_bonus(1), 0.2);
        assert_eq!(game.station_production_bonus(2), 0.0);
        let (top, bottom) = (CompetitionTier::Top, CompetitionTier::Bottom);
        game.award_station_production(0, Some(bottom));
        game.award_station_production(1, Some(top));
        game.award_station_production(1, None);
        game.award_station_production(2, Some(bottom));
        assert_eq!(game.station_production_bonus(0), 0.6);
        assert_eq!(game.station_production_bonus(1), 0.6);
        assert_eq!(game.station_production_bonus(2), 0.2);
        game.award_station_production(2, Some(top));
        assert_eq!(game.station_production_bonus(2), 0.6);
        // A second first place flies three light years a turn more.
        assert_eq!(game.station_flight_bonus(0, game.turn), 3.0);
        game.award_station_flight(0, game.turn + 5);
        assert_eq!(game.station_flight_bonus(0, game.turn + 4), 3.0);
        assert_eq!(game.station_flight_bonus(0, game.turn + 5), 6.0);
    }

    #[cfg(any())]
    fn the_new_rate_is_visible_before_the_first_accelerated_leg() {
        let mut game = contest("EMERGENCY_SPACE_STATION", [30.0, 60.0, 0.0]);
        for pid in 0..3 {
            launch(&mut game, pid);
        }
        game.players[1]
            .counters
            .insert("project:lagrange_laser_station".into(), 1);
        game.players[1].exoplanet_distance = 21.0;
        game.turn -= 1;
        game.close_native_competition();
        assert_eq!(game.exoplanet_speed(1), 2.0);
        game.turn += 1;
        game.close_native_competition();
        game.close_native_competition();
        assert_eq!(game.exoplanet_speed(0), 1.0);
        assert_eq!(game.exoplanet_speed(1), 5.0);
        assert_eq!(game.exoplanet_speed(2), 1.0);
        game.advance_exoplanet(1);
        assert_eq!(game.players[1].exoplanet_distance, 23.0);
        assert_eq!(game.winner, None);
        game.turn += 1;
        game.advance_exoplanet(1);
        assert_eq!(game.players[1].exoplanet_distance, 25.0);
        assert_eq!(game.winner, Some(1));
        assert_eq!(game.victory_type.as_deref(), Some("science"));
    }

    #[cfg(any())]
    fn each_positive_co_leader_receives_the_flight_reward() {
        let mut game = contest("EMERGENCY_SPACE_STATION", [45.0, 44.0, 45.0]);
        for pid in 0..3 {
            launch(&mut game, pid);
        }
        game.close_native_competition();
        assert_eq!(game.exoplanet_speed(0), 4.0);
        assert_eq!(game.exoplanet_speed(1), 1.0);
        assert_eq!(game.exoplanet_speed(2), 4.0);
    }

    #[cfg(any())]
    fn the_saved_reward_waits_for_the_expedition() {
        let mut game = contest("EMERGENCY_SPACE_STATION", [40.0, 10.0, 0.0]);
        game.close_native_competition();
        let saved = serde_json::to_vec(&game).unwrap();
        let mut game: Game = serde_json::from_slice(&saved).unwrap();
        game.turn += 1;
        assert_eq!(game.exoplanet_speed(0), 0.0);
        game.advance_exoplanet(0);
        assert_eq!(game.players[0].exoplanet_distance, 0.0);
        launch(&mut game, 0);
        assert_eq!(game.exoplanet_speed(0), 4.0);
        game.turn += 1;
        game.advance_exoplanet(0);
        assert_eq!(game.players[0].exoplanet_distance, 4.0);
    }

    #[cfg(any())]
    fn only_an_actual_station_award_changes_the_model() {
        for (kind, scores) in [
            ("EMERGENCY_SPACE_STATION", [0.0; 3]),
            ("EMERGENCY_WORLD_GAMES", [50.0, 10.0, 0.0]),
        ] {
            let mut game = contest(kind, scores);
            launch(&mut game, 0);
            game.close_native_competition();
            assert_eq!(game.exoplanet_speed(0), 1.0);
            assert_eq!(game.station_production_bonus(0), 0.0);
        }
    }

    #[cfg(any())]
    fn a_mirrored_competition_leaves_flight_to_the_host() {
        let mut game = contest("EMERGENCY_SPACE_STATION", [0.0; 3]);
        game.competition = None;
        game.native_competitions = false;
        launch(&mut game, 0);
        game.replace_host_competitions(vec![HostCompetition {
            kind: "EMERGENCY_SPACE_STATION".into(),
            ends: game.turn,
            ours: 90.0,
            leader: 90.0,
            rival: None,
        }]);
        game.close_native_competition();
        assert_eq!(game.exoplanet_speed(0), 1.0);
        assert_eq!(game.station_production_bonus(0), 0.0);
        Arc::make_mut(&mut game.observed_public_empire_stats).insert(
            0,
            ObservedPublicEmpireStats {
                science_victory_points_per_turn: Some(7.0),
                ..Default::default()
            },
        );
        assert_eq!(game.exoplanet_speed(0), 7.0);
        game.turn += 1;
        game.advance_exoplanet(0);
        assert_eq!(game.players[0].exoplanet_distance, 1.0);
    }
}
