//! `military-engineers-rush-dams-barriers-and-rails`: allow cities with an
//! Armory to train Military Engineers when the empire can immediately turn
//! them into high-ROI infrastructure tempo — rushing Flood Barriers, Dams,
//! Aqueducts, and Canals (`20%` Production per build charge) or laying a
//! Steam Power Railroad network (`0` charge cost, `0.25 MP/tile` army transit,
//! Trade Route Gold, and `+3` Era Score on first city connection).
//!
//! **Why (general Civ VI tournament mastery + `production_values.rs:944` audit).**
//! - `BasicAi` and `src/game/actions.rs` already fully implement Military
//!   Engineer rushing (`district_contribution_target`: Flood Barriers, Dams,
//!   Aqueducts, Canals) and Railroad laying (`can_build_railroad`), and unit
//!   tests verify idle Military Engineers lay stockpile-safe Railroads.
//! - Yet `AdvancedAi::support_unit_value` (`src/ai/advanced/production_values.rs:944`)
//!   unconditionally returns `-10_000.0` for `unit == "military_engineer"`,
//!   meaning empires outside `forward_airfield_project` (airstrips) never
//!   train a single Military Engineer — leaving 25–40-turn Flood Barriers
//!   unrushed while coastal tiles sink, leaving Dams/Aqueducts/Canals slow,
//!   and leaving Railroad networks unbuilt.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via a zero-deletion call at the top of `support_unit_value` in
//!   `src/ai/advanced/production_values.rs` when `unit == "military_engineer"`.
//! - Exact `-10_000.0` stock behavior when the gene is off, when planning rules
//!   are inactive, when the training city is threatened, or when the empire
//!   already has enough Military Engineers (`counts.military_engineers >= desired`).
//! - Prices 1–2 Military Engineers across all victory lanes when:
//!   1. One or more own cities are building a rushable `flood_barrier`
//!      (`+520` base + `+160` per additional barrier) or `dam` / `aqueduct` /
//!      `canal` (`+300` base + `+90` per additional project), with a proximity
//!      bonus when the Armory city sits within 6 tiles of a rush site.
//!   2. Computers is unlocked and coastal cities with unsubmerged lowland tiles
//!      still lack a `flood_barrier` (pre-staging 1 engineer ready to rush).
//!   3. Steam Power is unlocked with spare Iron & Coal stockpiles (`>= 5.0` each)
//!      and our empire has `>= 2` cities lacking a Railroad network (`tile.road < 5`).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Production value of training a `military_engineer` in `cid` to rush
    /// Flood Barriers / Dams / Aqueducts / Canals or lay Steam Power Railroads.
    /// Returns `-10_000.0` (exact stock veto) when the gene is off or unneeded.
    pub(super) fn military_engineer_production_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        counts: &EmpireCounts,
    ) -> f64 {
        if !self.military_engineers_rush_dams_barriers_and_rails
            || !self.plays_planning_rules()
            || plan.threatened_city == Some(cid)
        {
            return -10_000.0;
        }
        let Some(trainer_pos) = g.cities.get(&cid).map(|c| c.pos) else {
            return -10_000.0;
        };

        let mut flood_barrier_queues = 0usize;
        let mut engineering_district_queues = 0usize;
        let mut nearest_rush_dist = i32::MAX;
        let mut exposed_coastal_cities = 0usize;
        let mut own_cities = 0usize;
        let mut railroaded_cities = 0usize;

        for city in g.cities.values().filter(|c| c.owner == pid) {
            own_cities += 1;
            if g.map.get(city.pos).is_some_and(|t| t.road >= 5) {
                railroaded_cities += 1;
            }
            if let Some(target_pos) = g.district_contribution_target(pid, city.id) {
                let dist = g.wdist(trainer_pos, target_pos);
                nearest_rush_dist = nearest_rush_dist.min(dist);
                match city.queue.first() {
                    Some(Item::Building { building }) if *building == "flood_barrier" => {
                        flood_barrier_queues += 1;
                    }
                    Some(Item::District { .. }) => {
                        engineering_district_queues += 1;
                    }
                    _ => {}
                }
            }
            if !city.buildings.contains(&crate::name!("flood_barrier"))
                && city.owned_tiles.iter().any(|pos| {
                    g.map
                        .get(*pos)
                        .is_some_and(|t| t.coastal_lowland > 0 && !t.submerged)
                })
            {
                exposed_coastal_cities += 1;
            }
        }

        let has_computers = g.players[pid].techs.contains(&crate::name!("computers"));
        let has_steam_power = g.players[pid].techs.contains(&crate::name!("steam_power"));
        let iron_stock = g.strategic_stockpile(pid, crate::name!("iron"));
        let coal_stock = g.strategic_stockpile(pid, crate::name!("coal"));
        let wants_railroad = has_steam_power
            && own_cities >= 2
            && railroaded_cities < own_cities.min(4)
            && iron_stock >= 5.0
            && coal_stock >= 5.0;
        let wants_barrier_prestage = has_computers && exposed_coastal_cities > 0;

        let active_rushes = flood_barrier_queues + engineering_district_queues;
        let desired = if active_rushes >= 2 || (flood_barrier_queues >= 1 && wants_railroad) {
            2
        } else if active_rushes >= 1 || wants_barrier_prestage || wants_railroad {
            1
        } else {
            0
        };

        // Count engineers already standing or queued in other cities.
        let queued_elsewhere = g
            .cities
            .values()
            .filter(|c| c.owner == pid && c.id != cid)
            .filter(|c| {
                matches!(
                    c.queue.first(),
                    Some(Item::Unit { unit }) if unit.as_str() == "military_engineer"
                )
            })
            .count();
        if desired == 0 || counts.military_engineers + queued_elsewhere >= desired {
            return -10_000.0;
        }

        let mut score = 0.0;
        if flood_barrier_queues > 0 {
            score += 540.0 + (flood_barrier_queues.saturating_sub(1).min(3) as f64) * 160.0;
        }
        if engineering_district_queues > 0 {
            score += 310.0 + (engineering_district_queues.saturating_sub(1).min(3) as f64) * 90.0;
        }
        if nearest_rush_dist <= 6 {
            score += 95.0;
        }
        if flood_barrier_queues == 0 && wants_barrier_prestage {
            score += 240.0 + (exposed_coastal_cities.min(3) as f64) * 35.0;
        }
        if wants_railroad {
            let unrailed = own_cities.saturating_sub(railroaded_cities).min(6) as f64;
            let rail_lane_bonus = match plan.strategy {
                GrandStrategy::Conquest | GrandStrategy::Science | GrandStrategy::Diplomacy => 80.0,
                _ => 40.0,
            };
            score += 300.0 + unrailed * 28.0 + rail_lane_bonus;
        }

        // Second engineer pays slightly less than the first so we never crowd
        // out core buildings for a luxury second engineer.
        if counts.military_engineers + queued_elsewhere >= 1 {
            score *= 0.72;
        }
        if score > 0.0 {
            score
        } else {
            -10_000.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn armory_city_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_970, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 165;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.coastal_lowland = 0;
        }
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let c2_pos = crate::hex::offset_to_axial(13, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        let _c2 = g.found_city_for(0, c2_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);

        let enc_pos = g.nbrs(cap_pos)[0];
        if let Some(tile) = g.map.tiles.get_mut(&enc_pos) {
            tile.owner_city = Some(cap);
            tile.district = Some(crate::name!("encampment"));
        }
        let city = g.cities.get_mut(&cap).unwrap();
        city.pop = 10;
        if !city.owned_tiles.contains(&enc_pos) {
            city.owned_tiles.push(enc_pos);
        }
        city.districts.insert(crate::name!("encampment"), enc_pos);
        city.buildings.push(crate::name!("barracks"));
        city.buildings.push(crate::name!("armory"));

        g.players[0]
            .techs
            .insert(crate::name!("military_engineering"));
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().military_engineers_rush_dams_barriers_and_rails);
        assert!(!AdvancedAi::legacy().military_engineers_rush_dams_barriers_and_rails);
        let mut ai = AdvancedAi::new();
        ai.enable_military_engineers_rush_dams_barriers_and_rails();
        assert!(ai.military_engineers_rush_dams_barriers_and_rails);
        ai.disable_military_engineers_rush_dams_barriers_and_rails();
        assert!(!ai.military_engineers_rush_dams_barriers_and_rails);
    }

    #[test]
    fn flood_barrier_queue_and_steam_power_rails_lift_military_engineer_veto() {
        let (mut g, cap) = armory_city_fixture();
        // Mark a coastal lowland tile and queue a Flood Barrier in the second city.
        let c2 = g
            .player_city_ids(0)
            .into_iter()
            .find(|&id| id != cap)
            .unwrap();
        let c2_pos = g.cities[&c2].pos;
        let low = g.nbrs(c2_pos)[0];
        if let Some(tile) = g.map.tiles.get_mut(&low) {
            tile.owner_city = Some(c2);
            tile.coastal_lowland = 1;
        }
        g.cities.get_mut(&c2).unwrap().owned_tiles.push(low);
        g.cities.get_mut(&c2).unwrap().queue.push(Item::Building {
            building: crate::name!("flood_barrier"),
        });
        g.players[0].techs.insert(crate::name!("computers"));
        g.board_written();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_military_engineers_rush_dams_barriers_and_rails();

        let plan = on.assess(&g, 0);
        let counts = on.counts(&g, 0);
        let off_val = off.support_unit_value(&g, 0, cap, "military_engineer", &plan, &counts);
        let on_val = on.support_unit_value(&g, 0, cap, "military_engineer", &plan, &counts);
        assert_eq!(off_val, -10_000.0, "off: stock vetoes military_engineer");
        assert!(
            on_val >= 500.0,
            "on: active Flood Barrier rush strongly prices Military Engineer, got {on_val:.1}"
        );

        // Once the engineer exists and no second rush/railroad exists, cap returns to veto.
        g.spawn_unit("military_engineer", 0, g.cities[&cap].pos);
        g.board_written();
        let counts_after = on.counts(&g, 0);
        assert_eq!(
            on.support_unit_value(&g, 0, cap, "military_engineer", &plan, &counts_after),
            -10_000.0,
            "on: respects desired Military Engineer cap"
        );
    }

    #[test]
    fn steam_power_with_iron_and_coal_prices_railroad_engineer() {
        let (mut g, cap) = armory_city_fixture();
        g.players[0].techs.insert(crate::name!("steam_power"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("iron"), 20.0);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 20.0);
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_military_engineers_rush_dams_barriers_and_rails();
        let plan = on.assess(&g, 0);
        let counts = on.counts(&g, 0);
        let val = on.support_unit_value(&g, 0, cap, "military_engineer", &plan, &counts);
        assert!(
            val >= 350.0,
            "on: Steam Power with Iron & Coal prices a Railroad Military Engineer, got {val:.1}"
        );
    }
}
