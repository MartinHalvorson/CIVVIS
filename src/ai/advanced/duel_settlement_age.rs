//! Price measured native frontier pressure and a duel's imminent age transition.

use super::*;

// Firaxis's countdown carries the final ten current-age turns. Before that
// countdown, the score gap is not actionable.
#[allow(non_snake_case)]
#[inline(always)]
fn COUNTDOWN_WINDOW() -> u32 { crate::ai::knobs::u(358, 10) }
// A founding can earn several Historic Moments, and the existing age closer
// can bridge a small gap. A genuinely close race is not a reason to hold land.
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_NORMAL_AGE_GAP() -> i64 { crate::ai::knobs::i6(1034, 5) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_TURNS_FROM_TRANSITION_TO_REVOLT() -> f64 { crate::ai::knobs::f(1000, 16.0) }

impl AdvancedAi {
    /// The ordinary, relaxed and watchdog arrivals share the same native
    /// protections. Neither rule interprets an absent host reading as zero.
    pub(super) fn native_settlement_risk_verdict(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<String> {
        self.measured_three_player_frontier_risk(g, pid, site)
            .or_else(|| self.duel_settlement_age_verdict(g, pid, site))
            // `person-units-threaten-civilians` (a person's game): a site the
            // lens gives no reading, beside a plot it condemns. See
            // `lens_reads_beside_the_site.rs`.
            .or_else(|| self.lens_beside_the_site_verdict(g, pid, site))
    }

    /// The Firaxis seat saw -5 on the Caracas founding plot before settlement
    /// at turn 63. Home and Mali both had a city four hexes away. No age timer
    /// had started yet, so the duel countdown scenario could not help. The
    /// city revolted on turn 81 despite sending a Governor later.
    fn measured_three_player_frontier_risk(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<String> {
        use crate::setup::{GameSpeed, MapScript};

        let v = &g.victory_conditions;
        if !self.frontier_loyalty
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != GameSpeed::Online
            || g.map_script != MapScript::Pangaea
            || g.difficulty != "deity"
            || crate::mirror::modeled_major_player_count(g) != 3
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.diplomatic
            || v.religious
            || g.max_turns.saturating_sub(g.turn) <= 20
        {
            return None;
        }
        let pressure = g
            .native_settlement_pressure(pid, site)
            .filter(|rate| *rate <= -4.0)?;
        let closest_own = g
            .player_city_ids(pid)
            .into_iter()
            .map(|id| g.wdist(site, g.cities[&id].pos))
            .min()?;
        let rival_distance = g
            .cities
            .values()
            .filter(|city| {
                let player = &g.players[city.owner];
                city.owner != pid
                    && player.alive
                    && player.is_major()
                    && !g.same_team(pid, city.owner)
            })
            .map(|city| g.wdist_capped(site, city.pos, 9))
            .min()?;
        (rival_distance <= 9 && rival_distance <= closest_own).then(|| {
            format!(
                "the host measures {pressure:+.1} nearby-city Loyalty pressure here, \
                 and a known rival city is at least as close as our own"
            )
        })
    }

    /// Montezuma's native t62 Xochicalco was gaining 0.8 Loyalty on founding.
    /// A counted transition nine turns away took it to -10.1, then it was
    /// lost before war. The rival's next-age threshold is not exported: an
    /// opponent already Golden or ahead of our Golden threshold gets a
    /// Golden *scenario*, not a claim about that opponent's true threshold.
    pub(super) fn duel_settlement_age_verdict(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
    ) -> Option<String> {
        let v = &g.victory_conditions;
        if !self.frontier_loyalty
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != crate::setup::GameSpeed::Online
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.diplomatic
            || v.religious
        {
            return None;
        }
        let boundary = g.world_era_countdown_end?;
        let until = boundary.checked_sub(g.turn)?;
        if until == 0 || until > COUNTDOWN_WINDOW() || boundary >= g.max_turns {
            return None;
        }
        let own = &g.players[pid];
        if own.golden_age_threshold <= own.normal_age_threshold
            || own.normal_age_threshold.saturating_sub(own.era_score) < MIN_NORMAL_AGE_GAP()
            || crate::mirror::modeled_major_player_count(g) != 2
        {
            return None;
        }
        let rival = &g.players[1];
        let golden_scenario = matches!(rival.age.as_str(), "golden" | "heroic")
            || rival.era_score >= own.golden_age_threshold;
        if !g
            .cities
            .values()
            .any(|c| c.owner == 1 && g.wdist_capped(c.pos, site, 9) <= 9)
        {
            return None;
        }

        g.map.get(site)?;
        let mut projection = g.speculative_clone();
        let id = projection.found_city_for(pid, site, None);
        if projection.players[pid].era_score >= own.normal_age_threshold {
            return None;
        }
        let city = &projection.cities[&id];
        let current_rate = projection.settlement_loyalty_per_turn(city);
        let at_change = city.loyalty + current_rate.min(0.0) * f64::from(until);
        if at_change <= 0.0 {
            // The ordinary native/observed Loyalty check owns immediate losses.
            return None;
        }
        projection.players[pid].age = "dark".into();
        if golden_scenario {
            projection.players[1].age = "golden".into();
        }
        // Today's native plot quote describes today's ages. It must not be
        // reused as next age's pressure. This is a scenario on seen cities.
        let after = projection.city_loyalty_per_turn(&projection.cities[&id]);
        if after >= -f64::EPSILON {
            return None;
        }
        let turns = at_change / -after;
        (turns <= MAX_TURNS_FROM_TRANSITION_TO_REVOLT()).then(|| {
            let ages = if golden_scenario {
                "a Dark/Golden"
            } else {
                "our Dark Age"
            };
            format!(
                "the era changes in {until} turns; under {ages} scenario the city would lose \
                 {:.1} Loyalty a turn and revolt about {:.0} turns into the next age",
                -after,
                turns.ceil()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRONTIER: Pos = (17, 10);
    const HOME: Pos = (10, 14);

    fn board() -> (Game, AdvancedAi) {
        let mut game = Game::new(2, 38, 24, 971, 250, 0);
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let home = game.place_city(0, (10, 10), None);
        let rival = game.place_city(1, (22, 10), None);
        game.cities.get_mut(&home).unwrap().pop = 8;
        game.cities.get_mut(&rival).unwrap().pop = 5;
        // Only a civilization that has met us presses on our cities.
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        game.turn = 62;
        game.game_speed = crate::setup::GameSpeed::Online;
        game.victory_conditions =
            crate::game::VictoryConditions::parse("domination,score").unwrap();
        game.host_observed = std::sync::Arc::new(game.wdisk(FRONTIER, 9).into_iter().collect());
        game.world_era_countdown_end = Some(71);
        game.players[0].age = "normal".into();
        game.players[0].era_score = 32;
        game.players[0].normal_age_threshold = 41;
        game.players[0].golden_age_threshold = 52;
        game.players[1].age = "normal".into();
        game.players[1].era_score = 75;
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.frontier_loyalty = true;
        (game, ai)
    }

    #[test]
    fn a_currently_holdable_frontier_must_also_survive_the_age_scenario() {
        let (game, ai) = board();
        assert!(AdvancedAi::settle_site_forecast_revolt(&game, 0, FRONTIER).is_none());
        let reason = ai.duel_settlement_age_verdict(&game, 0, FRONTIER).unwrap();
        assert!(reason.contains("era changes in 9 turns"), "{reason}");
        assert!(reason.contains("Dark/Golden"), "{reason}");
        assert!(ai.duel_settlement_age_verdict(&game, 0, HOME).is_none());
        assert!(ai
            .relaxed_arrival_verdict(&game, 0, FRONTIER)
            .unwrap()
            .contains("Dark/Golden"));
        assert_eq!(game.players[0].age, "normal");
        assert_eq!(game.players[1].age, "normal");
    }

    #[test]
    fn no_countdown_close_score_or_non_duel_keeps_the_normal_forecast() {
        let (game, ai) = board();
        for variant in 0..7 {
            let mut changed = game.clone();
            match variant {
                0 => changed.world_era_countdown_end = None,
                1 => changed.world_era_countdown_end = Some(73),
                2 => changed.world_era_countdown_end = Some(62),
                3 => changed.players[0].era_score = 39,
                4 => changed.host_observed = std::sync::Arc::default(),
                5 => changed.victory_conditions.science = true,
                _ => changed.players[1].era_score = 37,
            }
            assert!(
                ai.duel_settlement_age_verdict(&changed, 0, FRONTIER)
                    .is_none(),
                "variant {variant}"
            );
        }
    }
}

#[cfg(test)]
mod measured_pressure_tests {
    use super::*;
    use crate::game::{NativeSettlementPressure, VictoryConditions};
    use crate::setup::{GameSpeed, MapScript};
    use std::sync::Arc;

    const SITE: Pos = (14, 10);

    fn board() -> (Game, AdvancedAi) {
        let mut g = Game::new_full(3, 40, 24, 6357, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        g.found_city_for(0, (10, 10), None);
        g.found_city_for(1, (18, 10), None);
        g.found_city_for(2, (28, 14), None);
        g.turn = 63;
        g.difficulty = "deity".into();
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.wdisk(SITE, 10).into_iter().collect());
        g.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
            player: 0,
            turn: g.turn,
            plots: vec![(SITE, -5.0)],
        }));
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.frontier_loyalty = true;
        (g, ai)
    }

    #[test]
    fn negative_native_pressure_and_a_rival_equally_close_reject_the_site() {
        let (g, ai) = board();
        assert!(g.world_era_countdown_end.is_none());
        let expected = ai.native_settlement_risk_verdict(&g, 0, SITE).unwrap();
        assert!(expected.contains("-5.0 nearby-city Loyalty pressure"));
        // This toy board can also be rejected by the older speculative
        // rate check. The exact Caracas replay separately isolates the new
        // route decision when the old forecast lets the Settler found.
        assert!(ai.settle_site_loyalty_verdict(&g, 0, SITE).is_some());
        assert!(ai.relaxed_arrival_verdict(&g, 0, SITE).is_some());
    }

    #[test]
    fn this_rule_does_not_claim_unknown_positive_home_or_irrelevant_pressure() {
        let (g, ai) = board();
        for case in 0..7 {
            let mut g = g.clone();
            match case {
                0 => g.observed_settlement_loyalty = None,
                1 => g.turn += 1,
                2 => {
                    Arc::make_mut(g.observed_settlement_loyalty.as_mut().unwrap()).plots[0].1 = -3.0
                }
                3 => {
                    g.found_city_for(0, (13, 10), None);
                }
                4 => {
                    g.victory_conditions.science = true;
                }
                5 => {
                    g.host_observed = Arc::default();
                }
                6 => {
                    g.turn = 230;
                    Arc::make_mut(g.observed_settlement_loyalty.as_mut().unwrap()).turn = 230;
                }
                _ => unreachable!(),
            }
            assert!(
                ai.native_settlement_risk_verdict(&g, 0, SITE).is_none(),
                "case {case}"
            );
        }
    }
}
