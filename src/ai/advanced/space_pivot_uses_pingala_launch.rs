//! `space-pivot-uses-pingala-launch`: unlock Pingala's Space Initiative
//! promotion (+30% Space Race project Production) and counterfactual Spaceport
//! relocation across *all* victory lanes that pivot into a Space Race (such as
//! Domination, Adaptive, Culture, Diplomacy, or Religion seats building
//! Spaceports and Space Race projects).
//!
//! **Why (Series 3 Game 2 live telemetry + `governor_dividends/pingala_launch.rs`).**
//! - In Series 3 Game 2, `SiegeTheDay` (`Domination`) pivoted into Science
//!   Victory at turn 178 and spent 61 turns completing the Space Race (winning
//!   on turn 239) — yet never promoted Pingala to `Space Initiative` (+30%
//!   Space Race projects) and never moved Pingala into its Spaceport city.
//! - `governor_dividends/pingala_launch.rs` hard-gates both entry points on
//!   `self.pingala_earns_the_launch` (which is off in `deploy/live-force-on.txt`)
//!   AND `self.active_victory_target(g) == Some(VictoryTarget::Science)`,
//!   excluding every non-Science seat that pivots to Science.
//!
//! **What the gene does (100% general Civ VI endgame execution).**
//! 1. **All-lane Space Race eligibility** (`pingala_launch_enabled`,
//!    `pingala_launch_lane_ok`): enables `relocate_pingala_for_launch` on any
//!    planning lane where `VictoryTarget::Science`,
//!    `science_endgame_lane_committed(g, pid)`, or an active Space Race project
//!    at the head of a city's queue is present.
//! 2. **Space Initiative title priority** (`promote_pingala_for_space_launch`):
//!    once Rocketry is known or any city holds a Spaceport (or is actively
//!    running a Space Race project) and Pingala is already appointed without
//!    `space_initiative`, spends available Governor Titles along Pingala's
//!    legal prerequisite chain (`researcher` -> `connoisseur` -> `grants` ->
//!    `space_initiative`) to unlock the +30% Space Race project bonus ahead of
//!    filler promotions on other governors.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::think;

const PINGALA_LAUNCH_CHAIN: [&str; 4] = ["researcher", "connoisseur", "grants", "space_initiative"];

impl AdvancedAi {
    /// Whether Pingala Spaceport launch relocation is enabled on this seat.
    pub(super) fn pingala_launch_enabled(&self) -> bool {
        self.pingala_earns_the_launch || self.space_pivot_uses_pingala_launch
    }

    /// Whether `pid` is actively racing Space Race projects (either assigned
    /// Science, or any lane that pivoted into Science / is running a Space
    /// Race project when `space-pivot-uses-pingala-launch` is on).
    pub(super) fn pingala_launch_lane_ok(&self, g: &Game, pid: usize) -> bool {
        if self.active_victory_target(g) == Some(VictoryTarget::Science) {
            return true;
        }
        if !self.space_pivot_uses_pingala_launch || !self.plays_planning_rules() {
            return false;
        }
        if self.science_endgame_lane_committed(g, pid) {
            return true;
        }
        g.player_city_ids(pid).into_iter().any(|cid| {
            matches!(
                g.cities[&cid].queue.first(),
                Some(Item::Project { project }) if Game::is_space_project(project)
            )
        })
    }

    /// Whether `pid` has reached the Spaceport/Rocketry stage where unlocking
    /// Pingala's `space_initiative` (+30% Space Race project Production) pays
    /// immediately.
    fn space_launch_stage_ready(&self, g: &Game, pid: usize) -> bool {
        if !g.victory_conditions.science {
            return false;
        }
        if g.players[pid].techs.contains(&crate::name!("rocketry")) {
            return true;
        }
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.districts
                .keys()
                .any(|d| g.district_family(*d) == "spaceport")
                || matches!(
                    city.queue.first(),
                    Some(Item::Project { project }) if Game::is_space_project(project)
                )
        })
    }

    /// Spend an available Governor Title on Pingala's legal prerequisite chain
    /// toward `space_initiative` once any lane is in the Space Race stage.
    /// Returns `true` if a promotion was applied. Exact no-op when off.
    pub(super) fn promote_pingala_for_space_launch(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.space_pivot_uses_pingala_launch
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.strategy == GrandStrategy::Recovery
            || g.governor_titles_available(pid) == 0
            || !self.pingala_launch_lane_ok(g, pid)
            || !self.space_launch_stage_ready(g, pid)
        {
            return false;
        }
        let Some(state) = g.players[pid].governor_roster.get("pingala") else {
            return false;
        };
        if state.city.is_none() || state.promotions.contains("space_initiative") {
            return false;
        }
        for promo in PINGALA_LAUNCH_CHAIN {
            if g.players[pid].governor_roster["pingala"]
                .promotions
                .contains(promo)
            {
                continue;
            }
            if g.apply(
                pid,
                &Action::PromoteGovernor {
                    governor: Name::new("pingala"),
                    promotion: Name::new(promo),
                },
            )
            .is_ok()
            {
                think!(
                    self.journal(),
                    Government,
                    Decision,
                    "Promoting Pingala with {} for the Space Race",
                    promo;
                    "space-pivot-uses-pingala-launch: unlocking Space Initiative (+30% Space Race projects)"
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

    fn space_pivot_board() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 32, 20, 94_501, 330, 0, false);
        g.units.clear();
        g.turn = 180;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap = g.found_city_for(0, crate::hex::offset_to_axial(8, 10), None);
        let pad = g.found_city_for(0, crate::hex::offset_to_axial(16, 10), None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        g.cities.get_mut(&cap).unwrap().pop = 12;
        g.cities.get_mut(&pad).unwrap().pop = 12;
        g.cities.get_mut(&cap).unwrap().loyalty = 100.0;
        g.cities.get_mut(&pad).unwrap().loyalty = 100.0;
        for (dx, dy) in [(-1, 1), (0, 1), (1, 1), (-1, -1), (0, -1), (1, -1)] {
            let pos = crate::hex::offset_to_axial(16 + dx, 10 + dy);
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("plains");
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                tile.owner_city = Some(pad);
                if !g.cities[&pad].owned_tiles.contains(&pos) {
                    g.cities.get_mut(&pad).unwrap().owned_tiles.push(pos);
                }
            }
        }
        crate::game::install_test_district(&mut g, pad, "spaceport");
        g.players[0].techs.insert(crate::name!("rocketry"));
        g.cities.get_mut(&pad).unwrap().queue = vec![Item::Project {
            project: crate::name!("launch_earth_satellite"),
        }];
        g.players[0]
            .counters
            .insert("district_governor_titles".to_string(), 6);
        g.apply(
            0,
            &Action::AppointGovernor {
                governor: Name::new("pingala"),
                city: cap,
            },
        )
        .unwrap();
        let state = g.players[0].governor_roster.get_mut("pingala").unwrap();
        state.assigned_turn = 100;
        state.promotions.insert("researcher".to_string());
        state.promotions.insert("connoisseur".to_string());
        state.promotions.insert("grants".to_string());
        g.board_written();
        (g, cap, pad)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().space_pivot_uses_pingala_launch);
        assert!(!AdvancedAi::legacy().space_pivot_uses_pingala_launch);
        let mut ai = AdvancedAi::new();
        ai.enable_space_pivot_uses_pingala_launch();
        assert!(ai.space_pivot_uses_pingala_launch);
        ai.disable_space_pivot_uses_pingala_launch();
        assert!(!ai.space_pivot_uses_pingala_launch);
    }

    #[test]
    fn domination_space_pivot_unlocks_space_initiative_and_moves_pingala() {
        let (mut g_off, cap, pad) = space_pivot_board();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g_off.turn,
        };
        let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
        assert!(!off.relocate_pingala_for_launch(&mut g_off, 0, &plan));
        assert_eq!(g_off.players[0].governor_roster["pingala"].city, Some(cap));

        let (mut g_on, _cap, _) = space_pivot_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_space_pivot_uses_pingala_launch();
        assert!(
            on.promote_pingala_for_space_launch(&mut g_on, 0, &plan),
            "on: promotes Pingala to space_initiative for Domination Space Race pivot"
        );
        assert!(g_on.players[0].governor_roster["pingala"]
            .promotions
            .contains("space_initiative"));
        assert!(
            on.relocate_pingala_for_launch(&mut g_on, 0, &plan),
            "on: relocates Pingala to the Spaceport city for Domination Space Race pivot"
        );
        assert_eq!(
            g_on.players[0].governor_roster["pingala"].city,
            Some(pad),
            "Pingala moved into Spaceport city"
        );
    }
}
