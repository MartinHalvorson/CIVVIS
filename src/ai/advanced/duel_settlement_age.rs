//! Stress-test a native duel's frontier settlement through an imminent new age.

use super::*;

// Firaxis's countdown carries the final ten current-age turns. Before that
// countdown, the score gap is not actionable.
const COUNTDOWN_WINDOW: u32 = 10;
// A founding can earn several Historic Moments, and the existing age closer
// can bridge a small gap. A genuinely close race is not a reason to hold land.
const MIN_NORMAL_AGE_GAP: i64 = 5;
const MAX_TURNS_FROM_TRANSITION_TO_REVOLT: f64 = 16.0;

impl AdvancedAi {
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
        if until == 0 || until > COUNTDOWN_WINDOW || boundary >= g.max_turns {
            return None;
        }
        let own = &g.players[pid];
        if own.golden_age_threshold <= own.normal_age_threshold
            || own.normal_age_threshold.saturating_sub(own.era_score) < MIN_NORMAL_AGE_GAP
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
        (turns <= MAX_TURNS_FROM_TRANSITION_TO_REVOLT).then(|| {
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
