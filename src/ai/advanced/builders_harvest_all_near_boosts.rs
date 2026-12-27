//! `builders-harvest-all-near-boosts`: general Civ VI tournament Builder
//! improvement Eureka & Inspiration harvesting across every victory lane.
//!
//! **Why (`deity_habits.rs` + `science_road_builds.rs` + `culture_road_triggers.rs`).**
//! - `eureka-chasing-builder-2` only pays a Builder bonus when the boost's
//!   node is the single technology or civic *currently* in the active study
//!   slot (`active_tech == node || active_civic == node`). Because active
//!   study nodes finish in 2-5 turns mid-game, Builders rarely reach a tile in
//!   time — and harvesting a Eureka/Inspiration *before* starting research is
//!   strictly better anyway because it never overshoots the 60% boost line.
//! - Meanwhile `science-road-builds-its-eurekas` and
//!   `culture-road-builds-its-triggers` are off in the live genome and gated
//!   strictly to `VictoryTarget::Science` and `VictoryTarget::Culture`.
//! - Competitive Civ VI play across *every* victory lane harvests concrete,
//!   1-charge-remaining tile boosts (`Masonry` Quarry, `The Wheel` resource
//!   Mine, `Irrigation` resource Farm, `Horseback Riding` Pasture, `Iron
//!   Working` Iron Mine, `Apprenticeship` 3rd Mine, `Craftsmanship` 3rd
//!   improved tile, `Feudalism` 6th Farm, `Mass Production` Lumber Mill,
//!   `Rifling` Niter, `Steel` Coal, `Plastics` Oil) on upcoming near techs and
//!   civics, while never spamming low-yield tiles for 6-step far-future goals
//!   (which hurt the old `eureka-chasing-builder` V1).
//!
//! **What the gene does (100% data-driven on `g.rules.techs` / `g.rules.civics`).**
//! - Hooks into `builder_boost_premium` (`chase_every_boost.rs`) across all
//!   planning seats. Exact no-op when off.
//! - Inspects the already-memoized `eureka_chases(g, pid)` plus the
//!   `improvements` count trigger (`Craftsmanship`) when exactly **1 charge**
//!   completes the boost (`remaining == 1`).
//! - Restricts to **near** nodes: currently studied, currently unlockable (all
//!   prerequisites known), or at most 1 prerequisite away and within
//!   `g.world_era + 1`.
//! - Awards `chase.research * 0.25` capped at `NEAR_BOOST_BUILDER_CAP = 18.0`
//!   (above ordinary tile yields and luxury `+14.0`, strictly below strategic
//!   deposits `+30.0`, and never promoting a negative-value tile).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::AdvancedAi;
use crate::game::Game;
use crate::name::Name;
use crate::Pos;

const NEAR_BOOST_VALUE_PER_POINT: f64 = 0.25;
const NEAR_BOOST_BUILDER_CAP: f64 = 18.0;

impl AdvancedAi {
    fn node_is_near_for_builder_boost(g: &Game, pid: usize, node: Name) -> bool {
        let player = &g.players[pid];
        if player.research.as_deref() == Some(node.as_str())
            || player.civic.as_deref() == Some(node.as_str())
        {
            return true;
        }
        let max_era = g.world_era + 1;
        if let Some(spec) = g.rules.techs.get(node) {
            if spec.era > max_era {
                return false;
            }
            let missing = spec
                .requires
                .iter()
                .filter(|req| !player.techs.contains(*req))
                .count();
            return missing <= 1;
        }
        if let Some(spec) = g.rules.civics.get(node) {
            if spec.era > max_era {
                return false;
            }
            let missing = spec
                .requires
                .iter()
                .filter(|req| !player.civics.contains(*req))
                .count();
            return missing <= 1;
        }
        false
    }

    /// Bounded Builder improvement premium for a 1-step-left Eureka or
    /// Inspiration on a near tech or civic. Zero when off or for negative-value
    /// placements.
    pub(super) fn builders_near_boost_premium(
        &self,
        g: &Game,
        pos: Pos,
        improvement: &str,
        base_value: f64,
    ) -> f64 {
        if !self.builders_harvest_all_near_boosts
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || base_value < 0.0
        {
            return 0.0;
        }
        let tile = &g.map.tiles[&pos];
        let Some(pid) = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner)
        else {
            return 0.0;
        };

        let mut premium: f64 = self
            .eureka_chases(g, pid)
            .iter()
            .filter(|chase| {
                chase.remaining == 1
                    && Self::node_is_near_for_builder_boost(g, pid, chase.node)
                    && if let Some(named) = chase.trigger.strip_prefix("improvement:") {
                        named == improvement
                    } else if let Some(named) =
                        chase.trigger.strip_prefix("improvement_on_resource:")
                    {
                        named == improvement && tile.resource.is_some()
                    } else if let Some(resource) = chase.trigger.strip_prefix("improve_resource:") {
                        tile.resource.as_deref() == Some(resource)
                            && Self::improvement_connects(g, improvement, resource)
                    } else {
                        false
                    }
            })
            .map(|chase| chase.research * NEAR_BOOST_VALUE_PER_POINT)
            .sum();

        // Also reward the final unimproved tile for an `improvements` count
        // trigger (e.g., Craftsmanship's 3 improved tiles) when 1 tile short.
        if tile.improvement.is_none() {
            let player = &g.players[pid];
            let mut improved_count: Option<i64> = None;
            for (&civic, spec) in &g.rules.civics {
                let Some(boost) = spec.boost.as_ref() else {
                    continue;
                };
                if boost.trigger != "improvements"
                    || player.civics.contains(&civic)
                    || player.boosted_civics.contains(&civic)
                    || !Self::node_is_near_for_builder_boost(g, pid, civic)
                {
                    continue;
                }
                let have = *improved_count.get_or_insert_with(|| {
                    g.cities
                        .values()
                        .filter(|city| city.owner == pid)
                        .flat_map(|city| city.owned_tiles.iter())
                        .filter(|p| {
                            g.map
                                .get(**p)
                                .is_some_and(|t| !t.pillaged && t.improvement.is_some())
                        })
                        .count() as i64
                });
                let need = boost.count.max(1);
                if need - have == 1 {
                    let research =
                        g.game_speed.scale(spec.cost) * boost.percent.unwrap_or(40.0) / 100.0;
                    premium += research * NEAR_BOOST_VALUE_PER_POINT;
                }
            }
        }

        premium.min(NEAR_BOOST_BUILDER_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::VictoryTarget;

    fn near_boost_board() -> (Game, Pos) {
        let mut g = Game::new_full(2, 32, 20, 92_301, 250, 0, false);
        g.units.clear();
        g.world_era = 0;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, cap_pos, None);
        let stone_pos = crate::hex::offset_to_axial(11, 10);
        if let Some(tile) = g.map.tiles.get_mut(&stone_pos) {
            tile.resource = Some(crate::name!("stone"));
            tile.owner_city = Some(cap);
            if !g.cities[&cap].owned_tiles.contains(&stone_pos) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(stone_pos);
            }
        }
        g.found_city_for(1, crate::hex::offset_to_axial(24, 12), None);
        // Player is currently researching Pottery (NOT Masonry), while Mining
        // is already known so Masonry (Quarry on resource) is immediately next.
        g.players[0].techs.insert(crate::name!("mining"));
        g.players[0].research = Some("pottery".to_string());
        g.board_written();
        (g, stone_pos)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().builders_harvest_all_near_boosts);
        assert!(!AdvancedAi::legacy().builders_harvest_all_near_boosts);
        let mut ai = AdvancedAi::new();
        ai.enable_builders_harvest_all_near_boosts();
        assert!(ai.builders_harvest_all_near_boosts);
        ai.disable_builders_harvest_all_near_boosts();
        assert!(!ai.builders_harvest_all_near_boosts);
    }

    #[test]
    fn one_step_near_eureka_scores_even_when_not_active_study_across_all_lanes() {
        let (mut g, stone_pos) = near_boost_board();

        let off = AdvancedAi::targeting(VictoryTarget::Domination);
        assert_eq!(
            off.builder_boost_premium(&g, stone_pos, "quarry", 6.0),
            0.0,
            "off: inactive Masonry Quarry boost scores 0"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_builders_harvest_all_near_boosts();
        let near_val = on.builder_boost_premium(&g, stone_pos, "quarry", 6.0);
        assert!(
            near_val >= 5.0 && near_val <= NEAR_BOOST_BUILDER_CAP,
            "on: Domination seat earns near-boost premium for 1-step Masonry Quarry, got {near_val}"
        );

        // Once Masonry is already boosted, the bonus disappears.
        g.players[0].boosted_techs.insert(crate::name!("masonry"));
        g.turn += 1;
        g.board_written();
        assert_eq!(
            on.builder_boost_premium(&g, stone_pos, "quarry", 6.0),
            0.0,
            "already-boosted Masonry earns 0"
        );
    }
}
