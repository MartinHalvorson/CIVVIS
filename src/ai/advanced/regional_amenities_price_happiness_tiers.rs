//! `regional-amenities-price-happiness-tiers`: price the counterfactual Happy
//! (`+3`, +10% non-food yields) and Ecstatic (`+5`, +20% non-food yields)
//! yield-multiplier jump that local and regional Amenity buildings (`arena`,
//! `zoo`, `stadium`, `ferris_wheel`, `aquarium`, `aquatics_center`, including
//! powered amenities) unlock across every non-overlapping city in range.
//!
//! **Why.** In `src/ai/advanced.rs:14598`, `regional_amenity_reach` only prices
//! a small flat constant (`30 * discount`) for non-negative cities, ignoring
//! both `powered_amenity` (+2 extra Amenities on powered Stadiums and Aquatics
//! Centers) and the actual `+10%` Happy / `+20%` Ecstatic multiplier jump on
//! covered cities' Science, Culture, Production, Gold, and Faith. Across Series
//! 3 Games 5 and 6, CIVVIS held 0 Ecstatic cities and only 4 Happy cities out
//! of ~140 city-snapshots.
//!
//! **What the gene does.** When enabled on a planning controller inside
//! `Item::Building` scoring (`production_value`), computes the total Amenity
//! delta (`spec.amenity` plus `powered_amenity` when `g.city_is_powered(city)`)
//! and sums the exact counterfactual non-Food yield gain
//! `(mult_after - mult_before) * yield_value(non_food_yields)` across the home
//! city and every non-overlapping covered own city within `spec.regional_range`
//! (scaled on the standard `* 42.0` building-yield scale, discounted for
//! distant cities, and capped at `900.0`).
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

/// Maximum bonus added by counterfactual happiness-tier lift on a single building.
const HAPPINESS_TIER_BONUS_CAP: f64 = 900.0;

/// Discount factor for distant cities within regional range vs the home city.
const REGIONAL_TIER_DISTANCE_DISCOUNT: f64 = 0.75;

impl AdvancedAi {
    /// Counterfactual Happy (+10%) / Ecstatic (+20%) yield-multiplier bonus for
    /// a building providing local or regional Amenities (including powered
    /// Amenities when the city is powered). Exact `0.0` while the gene is off.
    pub(super) fn regional_happiness_tier_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        building: &Name,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.regional_amenities_price_happiness_tiers || !self.plays_planning_rules() {
            return 0.0;
        }
        let powered_extra = if g.city_is_powered(city) {
            spec.effects.get("powered_amenity").copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let total_delta = (spec.amenity + powered_extra).round() as i64;
        if total_delta <= 0 {
            return 0.0;
        }

        let range = spec.regional_range;
        let own: Vec<&crate::game::City> = g
            .cities
            .values()
            .filter(|other| other.owner == pid)
            .collect();

        let mut total_score = 0.0_f64;
        for &target in &own {
            let is_home = target.id == city.id;
            if !is_home {
                if range <= 0 || g.wdist(city.pos, target.pos) > range {
                    continue;
                }
                // Non-stacking: a city already covered by a standing copy gains nothing.
                if own.iter().any(|source| {
                    source.buildings.contains(building) && g.wdist(source.pos, target.pos) <= range
                }) {
                    continue;
                }
            }
            let before = g.city_amenity_surplus(target);
            let mult_before = g.rules.parameters.happiness_at(before).yield_multiplier();
            let mult_after = g
                .rules
                .parameters
                .happiness_at(before + total_delta)
                .yield_multiplier();
            let delta_mult = (mult_after - mult_before).max(0.0);
            if delta_mult <= f64::EPSILON {
                continue;
            }
            let y = g.city_yields(target.id);
            let extra = crate::rules::Yields {
                food: 0.0,
                production: y.production * delta_mult,
                gold: y.gold * delta_mult,
                science: y.science * delta_mult,
                culture: y.culture * delta_mult,
                faith: y.faith * delta_mult,
            };
            let weight = if is_home {
                1.0
            } else {
                REGIONAL_TIER_DISTANCE_DISCOUNT
            };
            total_score += self.yield_value(extra, strategy).max(0.0) * 42.0 * weight;
        }
        total_score.min(HAPPINESS_TIER_BONUS_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cluster_fixture() -> (Game, u32) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 204_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        // Add a second city within 6 tiles (Zoo/Stadium regional radius).
        let pos2 = g
            .map
            .tiles
            .iter()
            .find(|(&p, t)| {
                !g.rules.is_water(t)
                    && t.terrain != "mountain"
                    && t.feature.as_deref() != Some("ice")
                    && g.wdist(cap_pos, p) >= 4
                    && g.wdist(cap_pos, p) <= 6
            })
            .map(|(&p, _)| p)
            .expect("nearby second city plot");
        let s2 = g.spawn_unit("settler", 0, pos2);
        g.apply(0, &Action::FoundCity { unit: s2 }).unwrap();

        for cid in g.player_city_ids(0) {
            let cur = g.city_amenity_surplus(&g.cities[&cid]);
            // Sit at +2 so a +1 Zoo pushes both cities over +3 Happy (+10% yields).
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, 2 - cur);
        }
        g.board_written();
        (g, cap)
    }

    #[test]
    fn regional_amenities_price_happiness_tiers_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().regional_amenities_price_happiness_tiers);
        assert!(!AdvancedAi::legacy().regional_amenities_price_happiness_tiers);

        let (g, cap) = cluster_fixture();
        let zoo = crate::name!("zoo");
        let spec = &g.rules.buildings[&zoo];
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_regional_amenities_price_happiness_tiers();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.regional_happiness_tier_bonus(
                &g,
                0,
                &g.cities[&cap],
                &zoo,
                spec,
                GrandStrategy::Science
            ),
            0.0
        );
    }

    #[test]
    fn prices_happy_tier_jump_across_home_and_regional_cities() {
        let (mut g, cap) = cluster_fixture();
        let zoo = crate::name!("zoo");
        let spec = g.rules.buildings[&zoo].clone();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_regional_amenities_price_happiness_tiers();

        assert_eq!(
            off.regional_happiness_tier_bonus(
                &g,
                0,
                &g.cities[&cap],
                &zoo,
                &spec,
                GrandStrategy::Science
            ),
            0.0
        );
        let bonus = on.regional_happiness_tier_bonus(
            &g,
            0,
            &g.cities[&cap],
            &zoo,
            &spec,
            GrandStrategy::Science,
        );
        assert!(
            bonus > 50.0,
            "Zoo crossing +3 Happy in two cities should score strongly, got {bonus}"
        );

        // Already Ecstatic (+5) cities gain zero multiplier lift from +1 Amenity.
        for cid in g.player_city_ids(0) {
            let cur = g.city_amenity_surplus(&g.cities[&cid]);
            let prev = g
                .observed_city_amenity_adjustments
                .get(&cid)
                .copied()
                .unwrap_or(0);
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
                .insert(cid, prev + (5 - cur));
        }
        g.board_written();
        assert_eq!(
            on.regional_happiness_tier_bonus(
                &g,
                0,
                &g.cities[&cap],
                &zoo,
                &spec,
                GrandStrategy::Science
            ),
            0.0
        );
    }
}
