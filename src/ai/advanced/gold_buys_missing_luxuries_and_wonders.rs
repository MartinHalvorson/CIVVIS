//! `gold-buys-missing-luxuries-and-wonders`: admit border plot purchases for
//! **brand-new unowned Luxury resources** (+4 empire Amenities for ~50–110
//! Gold!) and **Natural Wonder** tiles directly into the gold-purchase
//! shortlist without requiring the arbitrary +200 Gold extra surplus buffer or
//! waiting for every other building/unit candidate to disappear.
//!
//! **Why (audit of `src/ai/advanced.rs:16107-16325`).**
//! - Outside planned district sites (`district_planning`), `BuyPlot` is gated
//!   behind TWO severe bottlenecks:
//!   1. `bank >= reserve + 200.0 + cost` (demanding +200 Gold EXTRA beyond the
//!      treasury reserve!).
//!   2. `if candidates.is_empty()` (only considered when zero buildings or
//!      units qualify for Gold purchase!).
//! - Even when reached, `raw_plot_options` assigns the exact same flat `260.0`
//!   to a 4th duplicate copy of a Luxury as to a **brand-new unowned Luxury**
//!   that immediately grants **+4 Amenities across 4 cities** (lifting Science,
//!   Culture, Production, and Growth empire-wide by +10% to +20% for a single
//!   ~70 Gold plot buy!).
//! - Strategic resource plot purchases are already handled by peer work
//!   (`siege_resource_purchase.rs`); this gene focuses purely on unowned
//!   Luxuries and Natural Wonders with zero overlap.
//!
//! **What the gene does.**
//! - Hooks inside the `Action::BuyPlot` branch of `advanced_gold_purchase`
//!   (`src/ai/advanced.rs`) when `self.gold_buys_missing_luxuries_and_wonders`
//!   is enabled.
//! - If `bank >= reserve + cost` (respecting the full treasury reserve!) and
//!   the border plot holds either:
//!   1. A revealed Luxury resource with **0 copies currently owned** by our
//!      empire (and at least one city has `city_amenity_surplus <= 1` or we
//!      hold 2+ cities), OR
//!   2. A **Natural Wonder** tile,
//!   scores it as a first-class Gold candidate so the empire claims +4
//!   Amenities or high-yield Natural Wonder tiles immediately instead of
//!   waiting 20+ turns for passive border growth.
//!
//! Opt-in; off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`.

use super::*;

impl AdvancedAi {
    fn empire_owns_luxury_tile(g: &Game, pid: usize, resource: Name) -> bool {
        g.player_city_ids(pid).into_iter().any(|cid| {
            g.cities[&cid].owned_tiles.iter().any(|pos| {
                g.map
                    .tiles
                    .get(pos)
                    .is_some_and(|tile| tile.resource == Some(resource))
            })
        })
    }

    /// Hook in `src/ai/advanced.rs` (`BuyPlot` arm of gold spending): score
    /// border plots holding a brand-new unowned Luxury resource or a Natural
    /// Wonder without requiring the +200 Gold extra surplus buffer.
    pub(super) fn missing_luxury_or_wonder_plot_score(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        action: &Action,
        reserve: f64,
    ) -> Option<f64> {
        if !self.gold_buys_missing_luxuries_and_wonders || !self.plays_planning_rules() {
            return None;
        }
        let Action::BuyPlot { pos, cost, .. } = *action else {
            return None;
        };
        if g.players[pid].gold + f64::EPSILON < reserve + cost {
            return None;
        }
        let tile = g.map.tiles.get(&pos)?;

        let mut score = 0.0_f64;

        // 1. Brand-new unowned Luxury resource (+4 Amenities across 4 cities!).
        if let Some(res_name) = tile.resource {
            if let Some(spec) = g.rules.resources.get(res_name) {
                let visible = spec
                    .tech
                    .as_ref()
                    .is_none_or(|t| g.players[pid].techs.contains(t))
                    && spec
                        .civic
                        .as_ref()
                        .is_none_or(|c| g.players[pid].civics.contains(c));
                if visible
                    && spec.class == "luxury"
                    && !Self::empire_owns_luxury_tile(g, pid, res_name)
                {
                    let cids = g.player_city_ids(pid);
                    let tight_cities = cids
                        .iter()
                        .filter(|cid| g.city_amenity_surplus(&g.cities[cid]) <= 1)
                        .count() as f64;
                    if tight_cities > 0.0 || cids.len() >= 2 {
                        let yields = self.yield_value(g.rules.tile_yields(tile), strategy) * 14.0;
                        score =
                            score.max(360.0 + tight_cities.min(5.0) * 65.0 + yields - cost * 0.45);
                    }
                }
            }
        }

        // 2. Natural Wonder border tile.
        if let Some(feat) = tile.feature {
            if g.rules
                .features
                .get(feat)
                .is_some_and(|spec| spec.natural_wonder)
            {
                let yields = self.yield_value(g.rules.tile_yields(tile), strategy) * 20.0;
                score = score.max(340.0 + yields - cost * 0.45);
            }
        }

        (score >= 160.0).then_some(score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luxury_plot_fixture() -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 24, 16, 43_038, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(8, 8), None);
        g.found_city_for(0, crate::hex::offset_to_axial(13, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        // Ring-2 unowned border plot next to c1 holding an unowned Luxury (silk).
        let center = g.cities[&c1].pos;
        let ring2 = crate::hex::offset_to_axial(10, 8);
        assert_eq!(g.wdist(center, ring2), 2);
        if let Some(t) = g.map.tiles.get_mut(&ring2) {
            t.owner_city = None;
            t.resource = Some(crate::name!("silk"));
        }
        g.players[0].gold = 180.0;
        g.board_written();
        (g, c1, ring2)
    }

    #[test]
    fn off_is_silent() {
        let (g, c1, ring2) = luxury_plot_fixture();
        let action = Action::BuyPlot {
            city: c1,
            pos: ring2,
            cost: 65.0,
        };
        let ai = AdvancedAi::new();
        assert!(!ai.gold_buys_missing_luxuries_and_wonders);
        assert!(!AdvancedAi::legacy().gold_buys_missing_luxuries_and_wonders);
        assert!(ai
            .missing_luxury_or_wonder_plot_score(&g, 0, GrandStrategy::Science, &action, 100.0)
            .is_none());
    }

    #[test]
    fn buys_new_luxury_without_200g_buffer_and_skips_duplicate_luxury() {
        let (mut g, c1, ring2) = luxury_plot_fixture();
        let action = Action::BuyPlot {
            city: c1,
            pos: ring2,
            cost: 65.0,
        };
        let mut ai = AdvancedAi::new();
        ai.enable_gold_buys_missing_luxuries_and_wonders();

        // Gold=180, reserve=100, cost=65 -> above reserve+cost (165) but below reserve+200+cost (365).
        let new_lux =
            ai.missing_luxury_or_wonder_plot_score(&g, 0, GrandStrategy::Science, &action, 100.0);
        assert!(
            new_lux.is_some_and(|s| s >= 300.0),
            "Brand-new unowned Silk luxury should score strongly without +200g extra buffer (got {new_lux:?})"
        );

        // Once the empire already owns Silk inside its borders, duplicate Silk is skipped.
        let owned_pos = g.nbrs(g.cities[&c1].pos).into_iter().next().unwrap();
        g.map.tiles.get_mut(&owned_pos).unwrap().resource = Some(crate::name!("silk"));
        g.board_written();
        let dup_lux =
            ai.missing_luxury_or_wonder_plot_score(&g, 0, GrandStrategy::Science, &action, 100.0);
        assert!(
            dup_lux.is_none(),
            "Duplicate already-owned Luxury should not bypass the +200g surplus plot buffer"
        );
    }
}
