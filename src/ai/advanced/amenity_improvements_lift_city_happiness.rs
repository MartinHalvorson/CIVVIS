//! `amenity-improvements-lift-city-happiness`: price Amenity-bearing tile
//! improvements (`ski_resort`, water-adjacent `city_park`, `golf_course`,
//! `hockey_rink`, etc.) by their counterfactual Happy (+10%) / Ecstatic
//! (+20%) yield-multiplier jump and deficit repair across every lane.
//!
//! **Why.** `builders.rs::improvement_value_with_parts` never read
//! `spec.effects["amenity"]` or `spec.effects["adjacent_water_amenity"]`, so
//! Science, Diplomacy, Religion, and Conquest seats left `ski_resort` (+1
//! free permanent Amenity on zero-yield Mountains) unbuilt all game.
//!
//! **What the gene does.** When enabled on a planning controller, computes
//! counterfactual city Amenity surplus (subtracting this tile's own Amenity
//! when already standing to prevent teardown/rebuild oscillation) and values
//! both Happiness yield-multiplier jumps (`happiness_at(surplus).yield_multiplier()`)
//! and `< 0` Amenity deficit repair, even on unworkable/ring-4-5 tiles.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

impl AdvancedAi {
    /// Counterfactual Happiness-tier and Amenity-deficit bonus for an
    /// Amenity-granting improvement. Exact `0.0` while the gene is off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn amenity_improvement_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        improvement: &str,
        spec: &crate::rules::ImprovementSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.amenity_improvements_lift_city_happiness || !self.plays_planning_rules() {
            return 0.0;
        }
        let mut delta = spec.effects.get("amenity").copied().unwrap_or(0.0);
        let water_amenity = spec
            .effects
            .get("adjacent_water_amenity")
            .copied()
            .unwrap_or(0.0);
        if water_amenity > 0.0
            && g.map
                .neighbors(pos)
                .into_iter()
                .any(|n| g.map.tiles.get(&n).is_some_and(|nt| g.rules.is_water(nt)))
        {
            delta += water_amenity;
        }
        let delta_i = delta.round() as i64;
        if delta_i <= 0 {
            return 0.0;
        }
        let Some(cid) = tile.owner_city else {
            return 0.0;
        };
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid {
            return 0.0;
        }

        let cur = g.city_amenity_surplus(city);
        let standing = !tile.pillaged && tile.improvement.as_deref() == Some(improvement);
        let before = if standing { cur - delta_i } else { cur };
        let after = before + delta_i;

        let mult_before = g.rules.parameters.happiness_at(before).yield_multiplier();
        let mult_after = g.rules.parameters.happiness_at(after).yield_multiplier();
        let delta_mult = (mult_after - mult_before).max(0.0);

        let mut bonus = 0.0;
        if delta_mult > f64::EPSILON {
            let y = g.city_yields(cid);
            let extra = crate::rules::Yields {
                food: 0.0,
                production: y.production * delta_mult,
                gold: y.gold * delta_mult,
                science: y.science * delta_mult,
                culture: y.culture * delta_mult,
                faith: y.faith * delta_mult,
            };
            bonus += self.yield_value(extra, strategy).max(0.0) * 14.0;
        }
        if before < 0 {
            let repaired = (-before).min(delta_i) as f64;
            bonus += repaired * 25.0;
        } else if before < 5 {
            bonus += (delta_i as f64) * 6.0;
        }
        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mountain_amenity_fixture() -> (Game, u32, Pos) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 231_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let pos = g.cities[&cap].pos;
        let cur = g.city_amenity_surplus(&g.cities[&cap]);
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cap, 2 - cur);
        g.board_written();
        (g, cap, pos)
    }

    #[test]
    fn amenity_improvements_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().amenity_improvements_lift_city_happiness);
        assert!(!AdvancedAi::legacy().amenity_improvements_lift_city_happiness);

        let (g, _cap, pos) = mountain_amenity_fixture();
        let spec = &g.rules.improvements["ski_resort"];
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_amenity_improvements_lift_city_happiness();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.amenity_improvement_bonus(
                &g,
                0,
                pos,
                &g.map.tiles[&pos],
                "ski_resort",
                spec,
                GrandStrategy::Science
            ),
            0.0
        );
    }

    #[test]
    fn prices_ski_resort_happy_tier_jump_on_non_culture_seat() {
        let (mut g, cap, pos) = mountain_amenity_fixture();
        let spec = g.rules.improvements["ski_resort"].clone();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_amenity_improvements_lift_city_happiness();

        assert_eq!(
            off.amenity_improvement_bonus(
                &g,
                0,
                pos,
                &g.map.tiles[&pos],
                "ski_resort",
                &spec,
                GrandStrategy::Science
            ),
            0.0
        );
        let happy_jump = on.amenity_improvement_bonus(
            &g,
            0,
            pos,
            &g.map.tiles[&pos],
            "ski_resort",
            &spec,
            GrandStrategy::Science,
        );
        assert!(
            happy_jump > 15.0,
            "Ski Resort crossing +3 Happy on Science should score strongly, got {happy_jump}"
        );

        // Already Ecstatic (+5): zero additional Amenity bonus.
        let cur = g.city_amenity_surplus(&g.cities[&cap]);
        let prev = g
            .observed_city_amenity_adjustments
            .get(&cap)
            .copied()
            .unwrap_or(0);
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
            .insert(cap, prev + (5 - cur));
        g.board_written();
        assert_eq!(
            on.amenity_improvement_bonus(
                &g,
                0,
                pos,
                &g.map.tiles[&pos],
                "ski_resort",
                &spec,
                GrandStrategy::Science
            ),
            0.0
        );
    }
}
