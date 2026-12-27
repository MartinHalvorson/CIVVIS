//! `governors-relocate-to-peak-cities`: actively relocate Pingala, Magnus
//! (`vertical_integration`), and Liang (`guildmaster`) when the empire's
//! population, industrial grid, or tile-development center of gravity shifts.
//!
//! **Why (general Civ VI tournament mastery + `policies/governor_placement.rs` audit).**
//! - Stock `relocate_governors_for_payoff` (`src/ai/advanced/policies/governor_placement.rs:212`)
//!   relocates ONLY three narrow cases:
//!   1. Amani to flip a contested City-State Suzerainty.
//!   2. Curator Pingala for Great Works.
//!   3. Vertical Integration Magnus — **strictly to a Spaceport city**!
//! - As a result, three high-leverage mid/late-game Governor moves never fire:
//!   1. **Pingala (`researcher` / `connoisseur` / `+15%` Science & Culture)**
//!      stays parked in the early founding capital even after a lush river or
//!      conquered metropolis outgrows it by `>= 4` Citizens and stronger Campus
//!      + Theater infrastructure (costing `+6..+15` Science+Culture/turn).
//!   2. **Magnus (`vertical_integration`)** never relocates to the city in
//!      range of the most Factories / Power Plants on Culture, Domination,
//!      Diplomacy, Religion, or pre-Rocketry Science empires (costing
//!      `+12..+24` Production/turn!).
//!   3. **Liang (`guildmaster` `+1` Builder charge)** stays in a fully
//!      developed city instead of moving to a fresh expansion / Builder-training
//!      hub with many unimproved workable tiles.
//!
//! **The rule (100% Civ VI tournament-legal, FOW-clean, all lanes).**
//! - Hooks via a zero-deletion call at the end of `relocate_governors_for_payoff`.
//! - Respects existing cooldowns (`governor_can_move_after`), safety checks
//!   (`governor_dividend_safe_city`), Spaceport/Curator locks on Pingala,
//!   active Settler queues on Magnus, and active Builder queues on Liang so
//!   governors never thrash or abandon critical assignments.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Minimum turns between payoff relocations for Pingala, Magnus, and Liang so
/// a 5-turn transfer cooldown always pays back decisively.
const PEAK_RELOCATION_COOLDOWN: u32 = 15;

impl AdvancedAi {
    fn pingala_city_yield_score(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        state: &crate::game::GovernorState,
        plan: &StrategicPlan,
    ) -> f64 {
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid {
            return 0.0;
        }
        let yields = g.city_yields(cid);
        let sci_w = match plan.strategy {
            GrandStrategy::Science => 1.35,
            GrandStrategy::Culture => 0.85,
            _ => 1.0,
        };
        let cul_w = match plan.strategy {
            GrandStrategy::Culture => 1.35,
            GrandStrategy::Science => 0.90,
            _ => 1.0,
        };
        let pop = city.pop.max(0) as f64;
        let base_sci = yields.science * 0.15
            + if state.promotions.contains("researcher") {
                pop
            } else {
                0.0
            };
        let base_cul = yields.culture * 0.15
            + if state.promotions.contains("connoisseur") {
                pop
            } else {
                0.0
            };
        base_sci * sci_w + base_cul * cul_w
    }

    fn city_unimproved_land_tiles(g: &Game, cid: u32) -> usize {
        let Some(city) = g.cities.get(&cid) else {
            return 0;
        };
        city.owned_tiles
            .iter()
            .filter(|&&pos| {
                pos != city.pos
                    && g.wdist(city.pos, pos) <= 3
                    && g.map.get(pos).is_some_and(|tile| {
                        !g.rules.is_water(tile)
                            && tile.terrain != "mountain"
                            && tile.district.is_none()
                            && tile.wonder.is_none()
                            && (tile.improvement.is_none() || tile.pillaged)
                    })
            })
            .count()
    }

    fn relocate_pingala_to_peak_yield_city(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        occupied: &mut BTreeSet<u32>,
    ) {
        let Some(state) = g.players[pid].governor_roster.get("pingala").cloned() else {
            return;
        };
        let Some(cur_city) = state.city else {
            return;
        };
        let Some(old) = g.cities.get(&cur_city) else {
            return;
        };
        if state.disabled_until > g.turn
            || old.owner != pid
            || !self.governor_can_move_after(g, pid, "pingala", PEAK_RELOCATION_COOLDOWN)
            || !self.governor_dividend_safe_city(g, pid, cur_city, plan)
        {
            return;
        }
        // Never pull Pingala off a Spaceport launch city when holding Space Initiative.
        if state.promotions.contains("space_initiative")
            && old
                .districts
                .keys()
                .any(|d| g.district_family(*d) == "spaceport")
        {
            return;
        }
        // Never pull Curator Pingala off a city housing >= 3 Great Works.
        if state.promotions.contains("curator") {
            let housed = g.housed_great_works(pid);
            if Self::city_curator_great_works(Some(&housed), cur_city) >= 3 {
                return;
            }
        }

        let cur_score = self.pingala_city_yield_score(g, pid, cur_city, &state, plan);
        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                cid != cur_city
                    && !occupied.contains(&cid)
                    && g.may_post_governor(pid, crate::name!("pingala"), cid)
                    && self.governor_dividend_safe_city(g, pid, cid, plan)
            })
            .map(|cid| {
                (
                    cid,
                    self.pingala_city_yield_score(g, pid, cid, &state, plan),
                )
            })
            .filter(|&(_, score)| score >= cur_score + 4.5 && score >= cur_score * 1.35)
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(cid, _)| cid);

        if let Some(target_city) = best {
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: crate::name!("pingala"),
                    city: target_city,
                },
            )
            .is_ok()
            {
                occupied.remove(&cur_city);
                occupied.insert(target_city);
            }
        }
    }

    fn relocate_magnus_to_peak_iz_hub_all_lanes(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        occupied: &mut BTreeSet<u32>,
    ) {
        let Some(state) = g.players[pid].governor_roster.get("magnus").cloned() else {
            return;
        };
        let Some(cur_city) = state.city else {
            return;
        };
        if state.disabled_until > g.turn
            || !self.governor_can_move_after(g, pid, "magnus", PEAK_RELOCATION_COOLDOWN)
            || !state.promotions.contains("vertical_integration")
            || !self.governor_dividend_safe_city(g, pid, cur_city, plan)
        {
            return;
        }
        let Some(old) = g.cities.get(&cur_city) else {
            return;
        };
        if old.owner != pid
            || matches!(old.queue.first(), Some(Item::Unit { unit }) if unit == "settler")
        {
            return;
        }
        // Keep Magnus on an established Spaceport with >= 2 overlapping IZs.
        let cur_iz = Self::regional_iz_sources_in_range(g, pid, cur_city);
        if cur_iz >= 2
            && old
                .districts
                .keys()
                .any(|d| g.district_family(*d) == "spaceport")
        {
            return;
        }

        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                cid != cur_city
                    && !occupied.contains(&cid)
                    && g.may_post_governor(pid, crate::name!("magnus"), cid)
                    && self.governor_dividend_safe_city(g, pid, cid, plan)
            })
            .map(|cid| {
                let iz = Self::regional_iz_sources_in_range(g, pid, cid);
                let prod = g.city_yields(cid).production;
                (cid, iz, prod)
            })
            .filter(|&(_, iz, _)| iz >= cur_iz + 2 && iz >= 2)
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| a.2.total_cmp(&b.2))
                    .then_with(|| b.0.cmp(&a.0))
            })
            .map(|(cid, _, _)| cid);

        if let Some(target_city) = best {
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: crate::name!("magnus"),
                    city: target_city,
                },
            )
            .is_ok()
            {
                occupied.remove(&cur_city);
                occupied.insert(target_city);
            }
        }
    }

    fn relocate_liang_to_builder_hub(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        occupied: &mut BTreeSet<u32>,
    ) {
        let Some(state) = g.players[pid].governor_roster.get("liang").cloned() else {
            return;
        };
        let Some(cur_city) = state.city else {
            return;
        };
        if state.disabled_until > g.turn
            || !self.governor_can_move_after(g, pid, "liang", PEAK_RELOCATION_COOLDOWN)
            || !self.governor_dividend_safe_city(g, pid, cur_city, plan)
        {
            return;
        }
        let Some(old) = g.cities.get(&cur_city) else {
            return;
        };
        if old.owner != pid
            || matches!(old.queue.first(), Some(Item::Unit { unit }) if unit == "builder")
        {
            return;
        }
        let cur_unimproved = Self::city_unimproved_land_tiles(g, cur_city);
        if cur_unimproved > 2 {
            return;
        }

        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                cid != cur_city
                    && !occupied.contains(&cid)
                    && g.may_post_governor(pid, crate::name!("liang"), cid)
                    && self.governor_dividend_safe_city(g, pid, cid, plan)
            })
            .map(|cid| {
                let building_builder = matches!(
                    g.cities[&cid].queue.first(),
                    Some(Item::Unit { unit }) if unit == "builder"
                );
                let unimproved = Self::city_unimproved_land_tiles(g, cid);
                let score = unimproved + if building_builder { 6 } else { 0 };
                (cid, building_builder, unimproved, score)
            })
            .filter(|&(_, building_builder, unimproved, _)| {
                building_builder || (unimproved >= cur_unimproved + 5 && unimproved >= 6)
            })
            .max_by_key(|&(cid, _, _, score)| (score, std::cmp::Reverse(cid)))
            .map(|(cid, _, _, _)| cid);

        if let Some(target_city) = best {
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: crate::name!("liang"),
                    city: target_city,
                },
            )
            .is_ok()
            {
                occupied.remove(&cur_city);
                occupied.insert(target_city);
            }
        }
    }

    /// Hook called at the end of `relocate_governors_for_payoff` when
    /// `governors-relocate-to-peak-cities` is enabled. Exact no-op when off.
    pub(super) fn relocate_governors_to_peak_cities(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        occupied: &mut BTreeSet<u32>,
    ) {
        if !self.governors_relocate_to_peak_cities || !self.governor_payoff_placement_on() {
            return;
        }
        self.relocate_pingala_to_peak_yield_city(g, pid, plan, occupied);
        self.relocate_magnus_to_peak_iz_hub_all_lanes(g, pid, plan, occupied);
        self.relocate_liang_to_builder_hub(g, pid, plan, occupied);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn governor_relocation_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 28, 18, 97_559, 250, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 120;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(12, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(23, 8), None);
        g.cities.get_mut(&c1).unwrap().pop = 4;
        g.cities.get_mut(&c2).unwrap().pop = 14;
        g.cities.get_mut(&c2).unwrap().loyalty = 100.0;
        g.cities.get_mut(&c1).unwrap().loyalty = 100.0;
        g.players[0].governor_roster.insert(
            "pingala".to_string(),
            crate::game::GovernorState {
                city: Some(c1),
                assigned_turn: 40,
                disabled_until: 0,
                promotions: ["researcher".to_string(), "connoisseur".to_string()]
                    .into_iter()
                    .collect(),
            },
        );
        g.board_written();
        (g, c1, c2)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().governors_relocate_to_peak_cities);
        assert!(!AdvancedAi::legacy().governors_relocate_to_peak_cities);
        let mut ai = AdvancedAi::new();
        ai.enable_governors_relocate_to_peak_cities();
        assert!(ai.governors_relocate_to_peak_cities);
        ai.disable_governors_relocate_to_peak_cities();
        assert!(!ai.governors_relocate_to_peak_cities);
    }

    #[test]
    fn pingala_relocates_from_small_city_to_high_pop_metropolis() {
        let (mut g_off, c1, c2) = governor_relocation_fixture();
        let mut g_on = g_off.clone();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let plan_off = off.assess(&g_off, 0);
        off.relocate_governors_for_payoff(&mut g_off, 0, &plan_off);
        assert_eq!(
            g_off.players[0].governor_roster["pingala"].city,
            Some(c1),
            "off: Pingala stays in the pop-4 city"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_governors_relocate_to_peak_cities();
        let plan_on = on.assess(&g_on, 0);
        on.relocate_governors_for_payoff(&mut g_on, 0, &plan_on);
        assert_eq!(
            g_on.players[0].governor_roster["pingala"].city,
            Some(c2),
            "on: Pingala relocates to the pop-14 metropolis"
        );
    }

    #[test]
    fn vertical_integration_magnus_relocates_to_iz_hub_without_spaceport() {
        let (mut g, c1, c2) = governor_relocation_fixture();
        // Add a third city beside c2, and place Factories in c2 and c3 (both within 6 tiles of c2,
        // far from c1). Neither city has a Spaceport!
        let c3 = g.found_city_for(0, crate::hex::offset_to_axial(15, 11), None);
        g.cities.get_mut(&c3).unwrap().loyalty = 100.0;
        for cid in [c2, c3] {
            crate::game::install_test_district(&mut g, cid, "industrial_zone");
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("factory"));
        }
        // Move c1 far enough away that it is outside 6 tiles of both IZs.
        g.players[0].governor_roster.remove("pingala");
        g.players[0].governor_roster.insert(
            "magnus".to_string(),
            crate::game::GovernorState {
                city: Some(c1),
                assigned_turn: 40,
                disabled_until: 0,
                promotions: ["vertical_integration".to_string()].into_iter().collect(),
            },
        );
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_governors_relocate_to_peak_cities();
        let plan = on.assess(&g, 0);
        // Move c1's position only if needed; check regional IZ counts first.
        let iz1 = AdvancedAi::regional_iz_sources_in_range(&g, 0, c1);
        let iz2 = AdvancedAi::regional_iz_sources_in_range(&g, 0, c2);
        assert!(
            iz2 >= iz1 + 2,
            "fixture must give c2 ({iz2}) at least +2 more regional IZs than c1 ({iz1})"
        );
        on.relocate_governors_for_payoff(&mut g, 0, &plan);
        let dest = g.players[0].governor_roster["magnus"].city;
        assert!(
            dest == Some(c2) || dest == Some(c3),
            "Magnus relocates off low-IZ c1 ({c1}) to non-Spaceport IZ hub (c2={c2} or c3={c3}) on Culture lane, got {dest:?}"
        );
    }
}
