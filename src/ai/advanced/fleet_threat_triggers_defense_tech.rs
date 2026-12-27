//! `fleet-threat-triggers-defense-tech`: include visible hostile warships in
//! wartime home-reach & defense-lifeline threat checks, and add a peacetime
//! Industrial-era defensive technology deterrent (`Ballistics` / `Steel`) when
//! facing a materially stronger non-allied major.
//!
//! **Why (Series 3 Game 2 live evidence + `research/technology.rs`).**
//! - In `src/ai/advanced/research/technology.rs`, both
//!   `wartime_major_in_home_reach` (line 658) and
//!   `wartime_defense_lifeline_goal` (line 1349) explicitly filter out
//!   `Some("sea")` warships (`!matches!(spec.domain.as_deref(), Some("sea" | "air"))`).
//! - On Small Continents, Archipelago, Islands, and coastal Pangaea starts
//!   (such as Series 3 Game 2, where Sweden's 70-CS Ironclads and 55-RCS
//!   Frigates broke Rome, Antium, and Cumae), visible enemy fleets registered
//!   as `0.0` CS and failed to trigger `Ballistics` (60-RCS resource-free
//!   Field Cannons + city ranged strike lift) or `Steel` (automatic 400-HP
//!   Urban Defenses empire-wide for zero Production).
//! - Furthermore, once the world enters the Industrial Era (`world_era >= 4`),
//!   waiting until after a materially stronger rival declares war often leaves
//!   coastal and border cities facing Frigates/Ironclads/Artillery with
//!   Renaissance or Medieval walls and 40-CS Crossbowmen.
//!
//! **What the gene does (100% tournament-legal: strictly visible enemy ships
//! and public `g.military_power` of met majors).**
//! 1. In `wartime_major_in_home_reach`: a visible wartime major warship
//!    within 10 tiles of any owned city immediately qualifies as a home-war
//!    threat (even before the first bombardment turns `recently_attacked` true
//!    and even before `plan.strategy` flips to `Recovery`).
//! 2. In `wartime_defense_lifeline_goal`: includes visible enemy `sea`
//!    warships in `visible_enemy_cs` so Frigates (55 RCS) and Ironclads
//!    (70 CS) immediately trigger `Ballistics` and `Steel`.
//! 3. Adds `peacetime_industrial_defense_goal` (slotted right beside
//!    `standing_archers_machinery` in `lane_technology`, behind urgent war,
//!    Campus, and Science launch priorities): when `world_era >= 4`, we know
//!    at least 16 techs, and a met alive non-friend, non-ally major has
//!    `>= 1.35x` our public military power, queues one-step `Steel` (when
//!    `Rifling` is known), `Ballistics` (when `Machinery` is known and city
//!    ranged strike `< 60`), or Industrial/Modern `Steel` (when `Ballistics`
//!    is known and any city lacks Renaissance Walls).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Whether `unit`'s domain counts toward `visible_enemy_cs` and home-reach
    /// checks in `wartime_defense_lifeline_goal`. When
    /// `fleet-threat-triggers-defense-tech` is enabled, `sea` warships count;
    /// `air` remains handled by the dedicated anti-air path.
    pub(super) fn defense_tech_counts_unit_domain(&self, domain: Option<&str>) -> bool {
        if self.fleet_threat_triggers_defense_tech {
            !matches!(domain, Some("air"))
        } else {
            !matches!(domain, Some("sea" | "air"))
        }
    }

    /// True when any visible wartime major warship (`sea` military unit) is
    /// within 10 tiles of one of `pid`'s cities.
    pub(super) fn wartime_fleet_in_home_reach(
        &self,
        g: &Game,
        pid: usize,
        wartime_enemies: &[usize],
        city_ids: &[u32],
    ) -> bool {
        if !self.fleet_threat_triggers_defense_tech || wartime_enemies.is_empty() {
            return false;
        }
        let visible = g.player_visibility(pid);
        g.units.values().any(|unit| {
            wartime_enemies.contains(&unit.owner)
                && unit.hp > 0
                && visible.contains(&unit.pos)
                && g.rules.units.get(unit.kind).is_some_and(|spec| {
                    spec.class == "military" && spec.domain.as_deref() == Some("sea")
                })
                && city_ids
                    .iter()
                    .any(|cid| g.wdist_capped(g.cities[cid].pos, unit.pos, 10) <= 10)
        })
    }

    /// Peacetime Industrial-era defensive deterrence goal (`Ballistics` or
    /// `Steel`) when facing a materially stronger (`>= 1.35x` public military
    /// power) met non-friend, non-ally major.
    pub(super) fn peacetime_industrial_defense_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.fleet_threat_triggers_defense_tech || !self.plays_planning_rules() {
            return None;
        }
        let player = g.players.get(pid)?;
        if !player.is_major() || g.world_era < 4 || player.techs.len() < 16 {
            return None;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.is_empty() {
            return None;
        }
        let our_power = g.military_power(pid).max(1.0);
        let looming_rival = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && other.is_major()
                && player.met.contains(&other.id)
                && !g.are_friends(pid, other.id)
                && !g.are_allied(pid, other.id)
                && g.military_power(other.id) >= our_power * 1.35
        });
        if !looming_rival {
            return None;
        }

        let science = Self::war_science_per_turn(g, pid);
        let turns_left = f64::from(g.max_turns.saturating_sub(g.turn));
        let within = |tech: Name, standard_cap: f64| -> bool {
            let remaining = Self::war_remaining_research_cost(g, pid, tech);
            let turns = (remaining / science).ceil();
            turns > 0.0 && turns <= g.game_speed.scale(standard_cap) && turns < turns_left
        };
        let known = &player.techs;
        let steel = crate::name!("steel");
        let needs_urban_defenses = !known.contains(&steel)
            && city_ids.iter().any(|cid| {
                !g.cities[cid]
                    .buildings
                    .contains(&crate::name!("renaissance_walls"))
            });

        // 1. One-step Urban Defenses (`Rifling` already known -> `Steel`).
        if known.contains(&crate::name!("rifling")) && needs_urban_defenses && within(steel, 16.0) {
            return Some("steel");
        }
        // 2. Resource-free 60-RCS Field Cannons (`Ballistics`), lifting every
        // city's ranged defense strike from 40 to 60.
        let machinery = crate::name!("machinery");
        let ballistics = crate::name!("ballistics");
        if known.contains(&machinery)
            && !known.contains(&ballistics)
            && Self::city_lift_basis(g, pid).1 < 60.0
            && within(ballistics, 22.0)
        {
            return Some("ballistics");
        }
        // 3. Modern-era empire-wide 400-HP Urban Defenses (`Steel`).
        if known.contains(&ballistics)
            && needs_urban_defenses
            && g.world_era >= 5
            && within(steel, 24.0)
        {
            return Some("steel");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naval_war_board() -> Game {
        let mut g = Game::new_full(4, 40, 24, 75_301, 330, 0, false);
        g.units.clear();
        g.game_speed = crate::setup::GameSpeed::Quick;
        g.world_era = 3;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let city_pos = crate::hex::offset_to_axial(10, 10);
        let sea_a = crate::hex::offset_to_axial(8, 10);
        let sea_b = crate::hex::offset_to_axial(9, 10);
        for sea in [sea_a, sea_b] {
            g.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
        }
        let city_positions = [
            city_pos,
            crate::hex::offset_to_axial(14, 10),
            crate::hex::offset_to_axial(18, 10),
            crate::hex::offset_to_axial(14, 14),
            crate::hex::offset_to_axial(18, 14),
            crate::hex::offset_to_axial(22, 12),
        ];
        for pos in city_positions {
            let cid = g.found_city_for(0, pos, None);
            g.cities.get_mut(&cid).unwrap().pop = 4;
            crate::game::install_test_district(&mut g, cid, "campus");
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("library"));
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("university"));
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("research_lab"));
            std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
                cid,
                crate::rules::Yields {
                    science: 30.0,
                    ..Default::default()
                },
            );
        }
        g.found_city_for(1, crate::hex::offset_to_axial(34, 18), None);
        for tech in [
            "pottery",
            "animal_husbandry",
            "mining",
            "archery",
            "writing",
            "masonry",
            "wheel",
            "bronze_working",
            "iron_working",
            "engineering",
            "apprenticeship",
            "machinery",
            "stirrups",
            "military_engineering",
            "metal_casting",
            "printing",
            "gunpowder",
        ] {
            g.players[0].techs.insert(Name::new(tech));
        }
        g.players[0].met.insert(1);
        g.at_war.insert((0, 1));
        g.spawn_test_unit("frigate", 1, sea_a);
        g.spawn_test_unit("ironclad", 1, sea_b);
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().fleet_threat_triggers_defense_tech);
        assert!(!AdvancedAi::legacy().fleet_threat_triggers_defense_tech);
        let mut ai = AdvancedAi::new();
        ai.enable_fleet_threat_triggers_defense_tech();
        assert!(ai.fleet_threat_triggers_defense_tech);
        ai.disable_fleet_threat_triggers_defense_tech();
        assert!(!ai.fleet_threat_triggers_defense_tech);
    }

    #[test]
    fn visible_enemy_fleet_triggers_ballistics_lifeline() {
        let g = naval_war_board();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            off.wartime_defense_lifeline_goal(&g, 0, &plan),
            None,
            "off: wartime defense lifeline ignores visible coastal fleet"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_fleet_threat_triggers_defense_tech();
        assert_eq!(
            on.wartime_defense_lifeline_goal(&g, 0, &plan),
            Some("ballistics"),
            "on: visible Frigate + Ironclad fleet triggers Ballistics lifeline"
        );
    }

    #[test]
    fn peacetime_industrial_deterrent_queues_steel_when_outgunned() {
        let mut g = naval_war_board();
        g.at_war.clear();
        g.world_era = 4;
        for anc in g
            .rules
            .tech_ancestors
            .get("steel")
            .cloned()
            .unwrap_or_default()
        {
            g.players[0].techs.insert(Name::new(&anc));
        }
        g.players[0].techs.insert(crate::name!("ballistics"));
        g.players[0].techs.insert(crate::name!("rifling"));
        g.board_written();

        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        assert_eq!(off.peacetime_industrial_defense_goal(&g, 0), None);

        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_fleet_threat_triggers_defense_tech();
        assert_eq!(
            on.peacetime_industrial_defense_goal(&g, 0),
            Some("steel"),
            "on: outgunned peacetime Industrial empire queues one-step Steel (Urban Defenses)"
        );
    }
}
