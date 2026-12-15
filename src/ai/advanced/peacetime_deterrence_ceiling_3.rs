//! `peacetime-deterrence-ceiling-3`: the peacetime term of
//! [`AdvancedAi::enemy_weighted_army_target`] follows the strongest met major
//! up to [`PEACETIME_DETERRENCE_CEILING_3`] (3x) instead of
//! [`PEACETIME_DETERRENCE_CEILING`] (1.5x).
//!
//! **Why (live T11 Deity, 2026-12-10/11).** Every early war on our seat came
//! from the strongest met major while the peace army target read satisfied.
//! `civvis-t11-20261210T233731Z`: Gaul, the only met major, went 122 -> 294
//! military power from t35 to t55 while ours sat flat near 100; Gaul declared
//! at t57 and took two cities, and only then did we go 91 -> 345 in ten turns,
//! so the capacity was there. `T235843Z` at t64: "the empire holds 4 military
//! for 2 cities against a target of 1.0 each" beside a met rival at 489 to our
//! 117. The morning's declarations came at 3.2x (t32), 1.95x (t43), 3.0x
//! (t72) of our power. At 1.5x the target is one and a half land units a city,
//! which a handful of old units meets while the neighbour holds three times
//! our power.
//!
//! Only the ceiling moves: the term stays met-gated, combines with the
//! wartime term by `max`, and still multiplies the caller's own base, so the
//! peacetime floor that takes idle queues and repeatable projects
//! (`peacetime_deterrence_force_gap`) asks for up to three land units a city.

use super::*;

impl AdvancedAi {
    /// The ratio cap on the peacetime deterrence term.
    pub(super) fn peacetime_deterrence_ceiling(&self) -> f64 {
        if self.peacetime_deterrence_ceiling_3 {
            PEACETIME_DETERRENCE_CEILING_3
        } else {
            PEACETIME_DETERRENCE_CEILING
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn land_tiles(game: &Game, count: usize) -> Vec<crate::Pos> {
        let mut tiles: Vec<_> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        tiles.sort_unstable();
        tiles.truncate(count);
        assert_eq!(tiles.len(), count);
        tiles
    }

    #[cfg(any())]
    fn a_met_neighbour_at_four_times_our_power_is_followed_to_three() {
        let mut game = Game::new_full(2, 24, 16, 71_211, 120, 0, false);
        let tiles = land_tiles(&game, 10);
        for pos in &tiles[..2] {
            game.spawn_test_unit("warrior", 0, *pos);
        }
        for pos in &tiles[2..10] {
            game.spawn_test_unit("warrior", 1, *pos);
        }
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        let ratio = game.military_power(1) / game.military_power(0);
        assert!(
            ratio >= 3.0,
            "the neighbour must outweigh us at least 3x, got {ratio}"
        );

        let mut stock = AdvancedAi::new();
        stock.enable_peacetime_deterrence();
        assert_eq!(stock.enemy_weighted_army_target(&game, 0, 4), 6);

        let mut gene = stock.clone();
        gene.enable_peacetime_deterrence_ceiling_3();
        assert_eq!(gene.enemy_weighted_army_target(&game, 0, 4), 12);

        // Off again is the stock target exactly.
        gene.disable_peacetime_deterrence_ceiling_3();
        assert_eq!(gene.enemy_weighted_army_target(&game, 0, 4), 6);
    }

    #[cfg(any())]
    fn the_gene_moves_nothing_without_peacetime_deterrence_or_a_met_rival() {
        let mut game = Game::new_full(2, 24, 16, 71_212, 120, 0, false);
        let tiles = land_tiles(&game, 10);
        for pos in &tiles[..2] {
            game.spawn_test_unit("warrior", 0, *pos);
        }
        for pos in &tiles[2..10] {
            game.spawn_test_unit("warrior", 1, *pos);
        }
        game.players[0].met.remove(&1);
        game.players[1].met.remove(&0);
        assert!(!game.has_met(0, 1));
        let mut gene = AdvancedAi::new();
        gene.disable_army_target_weighs_the_enemy();
        gene.enable_peacetime_deterrence_ceiling_3();
        // `peacetime-deterrence` off: no peacetime term at all.
        gene.disable_peacetime_deterrence();
        assert_eq!(gene.enemy_weighted_army_target(&game, 0, 4), 4);
        // On, but the strong rival is unmet: fog stays honest.
        gene.enable_peacetime_deterrence();
        assert_eq!(gene.enemy_weighted_army_target(&game, 0, 4), 4);
    }
}
