//! `safe-cities-keep-victory-progress-during-war`: keep safe interior cities
//! building victory-closing infrastructure (first Spaceport, Space Race
//! projects, Theater Squares, Campuses, Diplomatic Quarters, Holy Sites) when
//! a border war temporarily shifts `plan.strategy` to `Recovery` or `Conquest`.
//!
//! **Why (general Civ VI tournament mastery + Series 3 Game 3 live forensics).**
//! - In Series 3 Game 3 (`t212`, `p1` Mali targeting Science with Rocketry
//!   unlocked and `best lane science at 100% progress`), a frontier war pushed
//!   `plan.strategy` to `GrandStrategy::Recovery`.
//! - Because `strategic_family` in `src/ai/advanced/production_arms.rs` matches
//!   solely on `plan.strategy` (`(GrandStrategy::Science, "spaceport") => 3_000.0`),
//!   flipping to `Recovery` dropped `spaceport` straight to `0.0` — causing
//!   `Awdaghust` to abandon its Spaceport for `train_athletes` (`355`)!
//! - The exact same drop affects Culture (`theater_square`: `850 -> 0`),
//!   Science (`campus`: `170 -> 0` and Space Race projects `-650`),
//!   Diplomacy (`diplomatic_quarter`: `360 -> 0`), and Religion
//!   (`holy_site`: `210 -> 0`) across safe rear cities far from the fighting.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Front-line or recently attacked cities (`threatened`, `plan.threatened_city`,
//!   attacked within 6 turns, or any visible hostile military unit within 6
//!   tiles) ALWAYS receive `0.0` so defensive Walls and troops keep full
//!   priority where danger actually exists.
//! - Safe interior cities (`!threatened` and clear within 6 tiles) during
//!   `Recovery` or `Conquest` receive an additive continuity bonus for their
//!   underlying victory target's core district (`spaceport`, `campus`,
//!   `theater_square`, `diplomatic_quarter`, `holy_site`) and Space Race
//!   projects.
//! - Two zero-deletion additive hooks in `src/ai/advanced/production_arms.rs`.
//! - Exact `0.0` no-op when the gene is off or planning rules are inactive.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::game::City;

/// Radius within which any visible hostile military unit disqualifies a city
/// from counting as a safe interior city during wartime.
const SAFE_REAR_HOSTILE_RADIUS: i32 = 6;

impl AdvancedAi {
    /// Whether `city` is genuinely a safe interior city during a war — not
    /// currently threatened, not attacked in the last 6 turns, and with no
    /// visible hostile military unit within `SAFE_REAR_HOSTILE_RADIUS`.
    fn is_safe_interior_city(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> bool {
        if threatened || plan.threatened_city == Some(city.id) {
            return false;
        }
        if city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 6 {
            return false;
        }
        let visible = self.battlefront_visibility(g, pid);
        !g.units.values().any(|u| {
            u.owner != pid
                && g.is_at_war(pid, u.owner)
                && g.rules.units[u.kind].class == "military"
                && g.wdist(city.pos, u.pos) <= SAFE_REAR_HOSTILE_RADIUS
                && g.sees(&visible, u.pos)
                && g.unit_visible_to(u.id, pid)
        })
    }

    /// Underlying peaceful victory lane to preserve in safe rear cities during
    /// temporary `Recovery` or `Conquest` postures.
    fn wartime_preserved_victory_lane(&self, g: &Game, pid: usize) -> Option<GrandStrategy> {
        match self.victory_target {
            Some(VictoryTarget::Science) if g.victory_conditions.science => {
                Some(GrandStrategy::Science)
            }
            Some(VictoryTarget::Culture) if g.victory_conditions.culture => {
                Some(GrandStrategy::Culture)
            }
            Some(VictoryTarget::Diplomacy) if g.victory_conditions.diplomatic => {
                Some(GrandStrategy::Diplomacy)
            }
            Some(VictoryTarget::Religion) if g.victory_conditions.religious => {
                Some(GrandStrategy::Religion)
            }
            Some(VictoryTarget::Domination) => None,
            None => {
                // Adaptive / open-lane seats with Rocketry unlocked should not
                // drop their first Spaceport in a safe rear city during war.
                if g.victory_conditions.science
                    && g.players[pid].techs.contains(&crate::name!("rocketry"))
                {
                    Some(GrandStrategy::Science)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Additive district production bonus for safe interior cities during
    /// `Recovery` / `Conquest` so wartime posture shifts never zero out
    /// victory-closing districts far from the front. Exact `0.0` when off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn safe_city_war_victory_district_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        family: &str,
        spaceport_count: Option<usize>,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> f64 {
        if !self.safe_cities_keep_victory_progress_during_war
            || !self.plays_planning_rules()
            || !matches!(
                plan.strategy,
                GrandStrategy::Recovery | GrandStrategy::Conquest
            )
        {
            return 0.0;
        }
        let Some(lane) = self.wartime_preserved_victory_lane(g, pid) else {
            return 0.0;
        };
        if !self.is_safe_interior_city(g, pid, city, plan, threatened) {
            return 0.0;
        }
        match (lane, family) {
            (GrandStrategy::Science, "spaceport") => {
                let resuming = Self::unfinished_launch_pad_site(g, pid) == Some(city.id);
                if resuming {
                    2_600.0
                } else if spaceport_count == Some(0) {
                    let pad_ok = !self.one_launch_pad
                        || self.launch_pad_site(g, pid).is_none_or(|id| id == city.id);
                    if pad_ok {
                        2_400.0
                    } else {
                        200.0
                    }
                } else {
                    180.0
                }
            }
            (GrandStrategy::Science, "campus") => {
                // `air_surge_2` already gives Conquest +140 for Campus; cover Recovery too.
                if plan.strategy == GrandStrategy::Recovery {
                    150.0
                } else {
                    0.0
                }
            }
            (GrandStrategy::Culture, "theater_square") => 550.0,
            (GrandStrategy::Diplomacy, "diplomatic_quarter") => 280.0,
            (GrandStrategy::Religion, "holy_site") => 180.0,
            _ => 0.0,
        }
    }

    /// Additive Space Race project bonus for safe interior Science cities
    /// during `Recovery` / `Conquest`. Exact `0.0` when off.
    pub(super) fn safe_city_war_victory_project_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> f64 {
        if !self.safe_cities_keep_victory_progress_during_war
            || !self.plays_planning_rules()
            || !matches!(
                plan.strategy,
                GrandStrategy::Recovery | GrandStrategy::Conquest
            )
        {
            return 0.0;
        }
        if self.wartime_preserved_victory_lane(g, pid) != Some(GrandStrategy::Science) {
            return 0.0;
        }
        if !self.is_safe_interior_city(g, pid, city, plan, threatened) {
            return 0.0;
        }
        650.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wartime_science_empire_fixture() -> (Game, u32, u32, Pos) {
        let mut g = Game::new_full(2, 32, 20, 42_971, 250, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 195;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let rear_pos = crate::hex::offset_to_axial(5, 8);
        let front_pos = crate::hex::offset_to_axial(18, 8);
        let enemy_pos = crate::hex::offset_to_axial(26, 8);
        let rear = g.found_city_for(0, rear_pos, None);
        let front = g.found_city_for(0, front_pos, None);
        g.found_city_for(1, enemy_pos, None);

        g.cities.get_mut(&rear).unwrap().pop = 12;
        g.cities.get_mut(&front).unwrap().pop = 8;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.apply(0, &Action::DeclareWar { target: 1 }).unwrap();
        g.players[0].techs.insert(crate::name!("rocketry"));

        // Put an enemy Tank right outside `front`, far away from `rear` (distance > 12).
        let enemy_tank_pos = g.nbrs(front_pos)[0];
        g.spawn_unit("tank", 1, enemy_tank_pos);
        g.cities.get_mut(&front).unwrap().last_attacked = 194;
        let pad_pos = g.nbrs(rear_pos)[0];
        if let Some(tile) = g.map.tiles.get_mut(&pad_pos) {
            tile.owner_city = Some(rear);
        }
        g.cities.get_mut(&rear).unwrap().owned_tiles.push(pad_pos);
        g.board_written();
        (g, rear, front, pad_pos)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().safe_cities_keep_victory_progress_during_war);
        assert!(!AdvancedAi::legacy().safe_cities_keep_victory_progress_during_war);
        let mut ai = AdvancedAi::new();
        ai.enable_safe_cities_keep_victory_progress_during_war();
        assert!(ai.safe_cities_keep_victory_progress_during_war);
        ai.disable_safe_cities_keep_victory_progress_during_war();
        assert!(!ai.safe_cities_keep_victory_progress_during_war);
    }

    #[test]
    fn safe_rear_city_keeps_spaceport_priority_in_recovery_while_frontline_stays_zero() {
        let (g, rear, front, _pad_pos) = wartime_science_empire_fixture();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_safe_cities_keep_victory_progress_during_war();

        let mut plan = on.assess(&g, 0);
        plan.strategy = GrandStrategy::Recovery;
        plan.threatened_city = Some(front);

        assert_eq!(
            off.safe_city_war_victory_district_bonus(
                &g,
                0,
                &g.cities[&rear],
                "spaceport",
                Some(0),
                &plan,
                false
            ),
            0.0,
            "off: zero Spaceport continuity bonus during Recovery"
        );
        let rear_pad = on.safe_city_war_victory_district_bonus(
            &g,
            0,
            &g.cities[&rear],
            "spaceport",
            Some(0),
            &plan,
            false,
        );
        let front_pad = on.safe_city_war_victory_district_bonus(
            &g,
            0,
            &g.cities[&front],
            "spaceport",
            Some(0),
            &plan,
            true,
        );
        assert!(
            rear_pad >= 2_000.0,
            "on: safe rear city keeps first Spaceport priority during Recovery, got {rear_pad:.1}"
        );
        assert_eq!(
            front_pad, 0.0,
            "on: threatened front-line city gets zero Spaceport override so defense wins"
        );

        let rear_proj =
            on.safe_city_war_victory_project_bonus(&g, 0, &g.cities[&rear], &plan, false);
        let front_proj =
            on.safe_city_war_victory_project_bonus(&g, 0, &g.cities[&front], &plan, true);
        assert_eq!(rear_proj, 650.0);
        assert_eq!(front_proj, 0.0);
    }
}
