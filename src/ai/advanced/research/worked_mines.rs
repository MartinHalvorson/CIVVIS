//! Count the Production a Science prerequisite adds to mines already worked.

use super::*;

impl AdvancedAi {
    pub(super) fn worked_mine_value(
        &self,
        g: &Game,
        pid: usize,
        tech: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        // Improvement_BonusYieldChanges pays one Production per Mine at
        // Apprenticeship, Industrialization and Smart Materials. Use the
        // same per-node effect as the engine. Never look for hidden Coal.
        let Some(&gain) = g.rules.techs[tech].effects.get("mine_production") else {
            return 0.0;
        };
        if self.active_victory_target(g) != Some(VictoryTarget::Science)
            || Self::at_war_with_a_major(g, pid)
        {
            return 0.0;
        }
        // city_citizen_plan reads Firaxis assignments on a mirror and
        // the governor's current assignment in a simulated game.
        let mines = g
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|city| g.city_citizen_plan(city).worked_tiles)
            .filter_map(|pos| g.map.tiles.get(&pos))
            .filter(|tile| {
                tile.improvement == Some(crate::name!("mine"))
                    && !tile.pillaged
                    && !tile.flooded
                    && tile.fallout_until <= g.turn
                    && tile.district_foundation.is_none()
            })
            .count();
        // The improvement yield weight in tech_value, without its one-time
        // unlock bonus. The normal cost and Eureka factors still apply.
        self.yield_value(
            Yields {
                production: gain * mines as f64,
                ..Yields::default()
            },
            strategy,
        ) * 10.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn board() -> (Game, AdvancedAi, u32, Vec<Pos>) {
        let mut game = Game::new_full(2, 24, 16, 7299, 300, 0, false);
        let city = game.found_city_for(0, (6, 8), None);
        let mines = game.nbrs(game.cities[&city].pos).to_vec();
        for pos in &mines {
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = true;
            tile.resource = None;
            tile.improvement = Some(crate::name!("mine"));
            tile.pillaged = false;
        }
        game.cities.get_mut(&city).unwrap().pop = mines.len() as i32;
        Arc::make_mut(&mut game.observed_city_worked_tiles).insert(city, mines.clone());
        game.at_war.clear();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_beeline_orders_by_value();
        (game, ai, city, mines)
    }

    #[test]
    fn only_working_mines_pay_and_hidden_coal_does_not() {
        let (mut g, ai, city, mines) = board();
        g.map.tiles.get_mut(&mines[0]).unwrap().resource = Some(crate::name!("coal"));
        g.map.tiles.get_mut(&mines[1]).unwrap().pillaged = true;
        g.map.tiles.get_mut(&mines[2]).unwrap().flooded = true;
        g.map.tiles.get_mut(&mines[3]).unwrap().fallout_until = g.turn + 1;
        g.map.tiles.get_mut(&mines[4]).unwrap().improvement = Some(crate::name!("quarry"));
        Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, mines[..5].to_vec());
        for tech in ["apprenticeship", "industrialization", "smart_materials"] {
            assert_eq!(
                ai.worked_mine_value(&g, 0, tech, GrandStrategy::Science),
                20.0
            );
        }
        assert_eq!(
            ai.worked_mine_value(&g, 0, "mining", GrandStrategy::Science),
            0.0
        );
    }

    #[test]
    fn ordinary_choices_other_lanes_and_wartime_keep_their_scores() {
        let (mut g, ai, city, mines) = board();
        let score = |seat: &AdvancedAi, g: &Game, comparing| {
            seat.score_technology(g, 0, "industrialization", GrandStrategy::Science, comparing)
        };
        let ordinary = ai.tech_value(&g, 0, "industrialization", GrandStrategy::Science);
        assert_eq!(score(&ai, &g, false), ordinary);
        assert!(score(&ai, &g, true) > ordinary);
        let culture = AdvancedAi::targeting(VictoryTarget::Culture);
        assert_eq!(score(&culture, &g, true), score(&culture, &g, false));
        g.at_war.insert((0, 1));
        assert_eq!(score(&ai, &g, true), score(&ai, &g, false));
        g.at_war.clear();
        Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, vec![]);
        assert_eq!(score(&ai, &g, true), score(&ai, &g, false));
        Arc::make_mut(&mut g.observed_city_worked_tiles).remove(&city);
        let plan = g.city_citizen_plan(city);
        assert!(plan.worked_tiles.iter().any(|pos| mines.contains(pos)));
        assert!(score(&ai, &g, true) > score(&ai, &g, false));
    }
}
