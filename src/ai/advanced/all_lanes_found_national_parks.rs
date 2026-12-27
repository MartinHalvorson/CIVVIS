//! `all-lanes-found-national-parks`: every non-Culture victory lane converts
//! surplus late-game Faith (after Conservation) into National Parks for
//! permanent empire-wide Amenities (+2 in the founding city, +1 in four
//! nearby cities = +6 Amenities), Era Score (+4 first / +3 subsequent), and
//! domestic Tourism defense.
//!
//! **Why (general Civ VI tournament mastery + codebase audit).**
//! - Stock `culture_spending` (`src/ai/advanced.rs:16828`) is only called when
//!   `plan.strategy == GrandStrategy::Culture`, `culture_lane_spends`, or
//!   `lane_lost`. Every Science, Domination, Diplomacy, Religion, Expansion,
//!   and Adaptive seat therefore ignores `Naturalist` purchases even after
//!   unlocking Conservation, sitting on 1,000+ idle Faith while half its
//!   cities stand Displeased (-10% to all yields) or short of Happy/Ecstatic
//!   (+10% / +20% to all yields).
//! - Meanwhile `BasicAi::naturalist_step` (`src/ai.rs:8668`) already routes any
//!   Naturalist owned by any lane to the highest-appeal legal National Park
//!   site and founds the park automatically.
//!
//! **What the gene does (100% general Civ VI Faith & Amenity optimization).**
//! - Runs after Great People patronage, religious spending, Faith building
//!   purchases, and military Faith spending (`military_faith_spending`).
//! - Never runs on Culture seats (which manage their own Naturalist vs Rock
//!   Band bank) or during `GrandStrategy::Recovery`.
//! - When Conservation is unlocked, no Naturalist is already afield, at least
//!   one legal National Park site exists, and Faith clears the Naturalist cost
//!   plus religious/emergency reserves, buys a Naturalist in the nearest safe
//!   city whenever the empire benefits from the +6 Amenities (any Displeased
//!   city or >= 2 cities below Happy), is within 6 Era Score of a Golden Age,
//!   or holds surplus idle Faith.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game};
use crate::shared_sort::SharedSort;
use crate::think;

/// Minimum Faith reserve kept on non-Religious lanes (Standard speed, scaled).
const NON_RELIGIOUS_FAITH_BUFFER_STANDARD: f64 = 200.0;
/// Higher Faith reserve kept on Religion seats so Apostles are never starved.
const RELIGION_FAITH_BUFFER_STANDARD: f64 = 900.0;
/// Additional surplus above cost + reserve that triggers converting idle Faith
/// on non-Religious seats even when cities are already Happy.
const IDLE_FAITH_SURPLUS_STANDARD: f64 = 450.0;

impl AdvancedAi {
    /// Buy a Naturalist with surplus Faith on non-Culture lanes once
    /// Conservation unlocks and a legal National Park site stands inside our
    /// borders. Returns `true` if a Naturalist was purchased.
    /// Exact no-op (`false`) when `all-lanes-found-national-parks` is off.
    pub(super) fn maybe_buy_amenity_national_park(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.all_lanes_found_national_parks
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || plan.strategy == GrandStrategy::Culture
            || self.active_victory_target(g) == Some(VictoryTarget::Culture)
        {
            return false;
        }
        if !g.players[pid]
            .civics
            .contains(&crate::name!("conservation"))
        {
            return false;
        }
        let active_naturalists = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == "naturalist")
            .count();
        if active_naturalists > 0 {
            return false;
        }
        let sites = g.national_park_sites(pid);
        if sites.is_empty() {
            return false;
        }

        let is_religion = plan.strategy == GrandStrategy::Religion
            || self.active_victory_target(g) == Some(VictoryTarget::Religion);
        let base_buffer = g.game_speed.scale(if is_religion {
            RELIGION_FAITH_BUFFER_STANDARD
        } else {
            NON_RELIGIOUS_FAITH_BUFFER_STANDARD
        });
        let reserve = base_buffer
            + self.counterweight_faith_reserve(g, pid)
            + self.inquisition_faith_reserve(g, pid)
            + self.counterweight_bank_held(g, pid);
        let cost = g.naturalist_purchase_cost(pid);
        let faith = g.players[pid].faith;
        if faith + f64::EPSILON < cost + reserve {
            return false;
        }

        // Check concrete strategic payoff: Amenities (+6 across 5 cities),
        // Golden Age closing (+3/+4 Era Score), or idle Faith conversion.
        let mut displeased = 0usize;
        let mut below_happy = 0usize;
        for cid in g.player_city_ids(pid) {
            let surplus = g.city_amenity_surplus(&g.cities[&cid]);
            if surplus < 0 {
                displeased += 1;
            }
            if surplus < 3 {
                below_happy += 1;
            }
        }
        let player = &g.players[pid];
        let golden_gap = player.golden_age_threshold - player.era_score;
        let closes_golden_age = golden_gap > 0 && golden_gap <= 6;
        let amenity_need = displeased >= 1 || below_happy >= 2;
        let idle_faith_conversion = !is_religion
            && faith >= cost + reserve + g.game_speed.scale(IDLE_FAITH_SURPLUS_STANDARD);
        if !amenity_need && !closes_golden_age && !idle_faith_conversion {
            return false;
        }

        // Target the highest-appeal legal National Park site and purchase the
        // Naturalist in the closest safe city so it founds the park promptly.
        let Some(best_anchor) = sites
            .iter()
            .filter_map(|site| {
                let appeal: i32 = site.iter().map(|&p| g.tile_appeal(p).max(0)).sum();
                let anchor = site
                    .iter()
                    .copied()
                    .find(|&p| g.rules.is_passable(&g.map.tiles[&p]))?;
                Some((appeal, anchor))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, anchor)| anchor)
        else {
            return false;
        };

        let mut cities: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                plan.threatened_city != Some(cid)
                    && !(g.cities[&cid].last_attacked > 0
                        && g.turn.saturating_sub(g.cities[&cid].last_attacked) <= 4)
            })
            .collect();
        cities.sort_by_key_shared(|&cid| (g.wdist(g.cities[&cid].pos, best_anchor), cid));

        for city in cities {
            if g.apply(
                pid,
                &Action::Buy {
                    city,
                    unit: crate::name!("naturalist"),
                    formation: 0,
                    currency: "faith".to_string(),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Economy,
                    Decision,
                    "Buying a Naturalist in {} with Faith for a National Park",
                    g.cities[&city].name;
                    "all-lanes-found-national-parks: +6 empire Amenities and Era Score (displeased={displeased}, below_happy={below_happy}, golden_gap={golden_gap})"
                );
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn park_ready_board() -> (Game, u32) {
        let mut g = Game::new_full(2, 36, 24, 95_501, 250, 0, false);
        g.units.clear();
        g.turn = 170;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        let site = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|top| g.wdist(*top, center) >= 4)
            .find_map(|top| g.national_park_diamond(top))
            .expect("map has a valid National Park diamond");
        for position in g.nbrs(site[0]) {
            if let Some(tile) = g.map.tiles.get_mut(&position) {
                tile.terrain = crate::name!("mountain");
                tile.feature = None;
                tile.improvement = None;
                tile.district = None;
                tile.wonder = None;
            }
        }
        for position in site {
            let tile = g.map.tiles.get_mut(&position).unwrap();
            tile.owner_city = Some(cap);
            tile.terrain = crate::name!("mountain");
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
            tile.pillaged = false;
            if !g.cities[&cap].owned_tiles.contains(&position) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(position);
            }
        }
        g.map.tiles.get_mut(&site[0]).unwrap().terrain = crate::name!("plains");
        g.cities.get_mut(&cap).unwrap().pop = 8; // Displeased without luxuries -> amenity_need = true
        g.players[0].civics.insert(crate::name!("conservation"));
        g.players[0].faith = 1_500.0;
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_found_national_parks);
        assert!(!AdvancedAi::legacy().all_lanes_found_national_parks);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_found_national_parks();
        assert!(ai.all_lanes_found_national_parks);
        ai.disable_all_lanes_found_national_parks();
        assert!(!ai.all_lanes_found_national_parks);
    }

    #[test]
    fn science_seat_buys_naturalist_for_amenities_when_park_site_exists() {
        let (mut g_off, _cap) = park_ready_board();
        assert!(
            !g_off.national_park_sites(0).is_empty(),
            "fixture must have at least one legal National Park diamond"
        );
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g_off.turn,
        };

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(!off.military_faith_spending(&mut g_off, 0, &plan));
        assert!(
            !g_off
                .units
                .values()
                .any(|u| u.owner == 0 && u.kind == "naturalist"),
            "off: Science seat buys no Naturalist"
        );

        let (mut g_on, _) = park_ready_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_all_lanes_found_national_parks();
        assert!(
            on.military_faith_spending(&mut g_on, 0, &plan),
            "on: Science seat buys a Naturalist with surplus Faith for +6 Amenities"
        );
        assert!(
            g_on.units
                .values()
                .any(|u| u.owner == 0 && u.kind == "naturalist"),
            "on: Naturalist spawned on the board"
        );
    }
}
