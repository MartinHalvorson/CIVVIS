//! `all-lanes-gold-buys-core-buildings`: extend peacetime Gold building
//! purchases above the defense and upgrade floor (`science_library_gold_floor`)
//! from Science-only Libraries (`science-gold-buys-the-library`) to core
//! yield-compounding buildings across EVERY victory lane.
//!
//! **Why (Series 3 Games 1 & 2 live evidence + `science_gold_buys_the_library.rs`).**
//! - `science-gold-buys-the-library` is hard-coded to `VictoryTarget::Science`
//!   and only enabled in `lane_forced["science"]`.
//! - Meanwhile `advanced_gold_spending` holds a high per-city reserve
//!   (`250 + 75 * cities`, e.g., 850 Gold on an 8-city empire), so Culture,
//!   Domination, Diplomacy, Religion, and Adaptive seats sit on 400-800 Gold
//!   while standing Campuses wait 20-35 turns for Libraries/Universities,
//!   Theater Squares wait for Amphitheaters/Art Museums, Industrial Zones wait
//!   for Workshops/Factories, and fresh pop-1 expansion cities wait 20+ turns
//!   for a Monument (+2 Culture, +1 Loyalty, border growth) or housing Granary.
//! - In Series 3 Game 2, falling behind in Science cost `JackOfAllTrades` and
//!   `SiegeTheDay` 15-25 Combat Strength against Industrial-era units.
//!
//! **What the gene does.**
//! - Runs in `empire_turn.rs` right after `science_library_purchase` while no
//!   city is threatened and keeping the full `science_library_gold_floor`
//!   (deficit cover, wartime emergency defender, upgrade/upkeep floor,
//!   threatened-city reserve, watched-capital defender reserve). One purchase
//!   per turn, skipping cities attacked within 4 turns and builds finishing
//!   within 2 turns.
//! - Tiered priority (longest hand-build turns saved within each tier):
//!   0. Culture lane: standing Theater Square `amphitheater` -> `art_museum`
//!      -> `broadcast_center` (or unique replacements).
//!   1. All lanes: standing Campus `library` -> `university` -> `research_lab`.
//!   2. All lanes: standing Industrial Zone `workshop` -> `factory` (plus
//!      `coal_power_plant` when Coal is available and not refused by Diplomacy).
//!   3. All lanes (fresh cities with `pop <= 3` and `>= 5` build turns left):
//!      `monument` or housing-capped `granary`.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

const CORE_BUILDING_ATTACK_MEMORY: u32 = 4;
const CORE_BUILDING_MIN_TURNS: f64 = 2.0;
const FRESH_CITY_BUILDING_MIN_STANDARD_TURNS: f64 = 6.0;
const COAL_PLANT_MIN_STOCK: f64 = 4.0;

/// Sort key: (tier, sub_rank, -turns*100, price_cents, cid).
type CoreBuildingPick = ((u8, u8, i64, i64, u32), Name, f64, f64);

impl AdvancedAi {
    fn parent_district_healthy(g: &Game, city: &crate::game::City, building: Name) -> bool {
        let Some(parent_family) = g
            .rules
            .buildings
            .get(building)
            .and_then(|spec| spec.district)
        else {
            return true;
        };
        if parent_family == "city_center" {
            return true;
        }
        city.districts.iter().any(|(d, pos)| {
            g.district_family(*d) == parent_family
                && g.map.get(*pos).is_none_or(|tile| !tile.pillaged)
        })
    }

    /// The core building `all-lanes-gold-buys-core-buildings` would buy this
    /// turn above `science_library_gold_floor`.
    pub(super) fn core_building_gold_purchase_pick(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Name, f64, f64)> {
        if !self.all_lanes_gold_buys_core_buildings
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let _memo = g.query_memo();
        let budget = g.players[pid].gold - self.science_library_gold_floor(g, pid, plan);
        if budget <= 0.0 {
            return None;
        }
        let is_culture = self.active_victory_target(g) == Some(VictoryTarget::Culture)
            || plan.strategy == GrandStrategy::Culture;
        let coal_ready = !self.diplomatic_lane_refuses_fossil_power("coal_power_plant")
            && (g.strategic_resource_rate(pid, "coal") > 0.0
                || g.strategic_stockpile(pid, crate::name!("coal")) >= COAL_PLANT_MIN_STOCK);

        let mut best: Option<CoreBuildingPick> = None;
        let mut consider = |tier: u8, sub_rank: u8, cid: u32, item: Item, min_turns: f64| {
            let Item::Building { building } = item else {
                return;
            };
            let city = &g.cities[&cid];
            if !Self::parent_district_healthy(g, city, building) {
                return;
            }
            let Some(price) = g.building_gold_purchase_cost(pid, cid, building.as_str()) else {
                return;
            };
            if !price.is_finite() || price <= 0.0 || price > budget + 1e-9 {
                return;
            }
            let remaining = (g.item_cost_for_city(pid, cid, &item)
                - g.item_invested_production(cid, &item))
            .max(0.0);
            let turns = remaining / g.city_yields(cid).production.max(0.5);
            if turns <= min_turns {
                return;
            }
            let key = (
                tier,
                sub_rank,
                -((turns * 100.0).round() as i64),
                (price * 100.0).round() as i64,
                cid,
            );
            if best.as_ref().is_none_or(|(old, ..)| key < *old) {
                best = Some((key, building, price, turns));
            }
        };

        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.owner != pid
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= CORE_BUILDING_ATTACK_MEMORY)
            {
                continue;
            }
            // Tier 0 (Culture): Theater Square buildings.
            if is_culture && g.city_has_district_family(city, crate::name!("theater_square")) {
                for (rank, family) in ["amphitheater", "art_museum", "broadcast_center"]
                    .into_iter()
                    .enumerate()
                {
                    if let Some(item) = BasicAi::civ_building(g, pid, cid, family) {
                        consider(0, rank as u8, cid, item, CORE_BUILDING_MIN_TURNS);
                        break;
                    }
                }
            }
            // Tier 1 (All lanes): Campus buildings.
            if g.city_has_district_family(city, crate::name!("campus")) {
                for (rank, family) in ["library", "university", "research_lab"]
                    .into_iter()
                    .enumerate()
                {
                    if let Some(item) = BasicAi::civ_building(g, pid, cid, family) {
                        consider(1, rank as u8, cid, item, CORE_BUILDING_MIN_TURNS);
                        break;
                    }
                }
            }
            // Tier 2 (All lanes): Industrial Zone buildings.
            if g.city_has_district_family(city, crate::name!("industrial_zone")) {
                let iz_chain: &[&str] = if coal_ready {
                    &["workshop", "factory", "coal_power_plant"]
                } else {
                    &["workshop", "factory"]
                };
                for (rank, family) in iz_chain.iter().copied().enumerate() {
                    if let Some(item) = BasicAi::civ_building(g, pid, cid, family) {
                        consider(2, rank as u8, cid, item, CORE_BUILDING_MIN_TURNS);
                        break;
                    }
                }
            }
            // Tier 3 (Fresh expansion cities): Monument or housing-capped Granary.
            if city.pop <= 3 {
                let fresh_min_turns = g
                    .game_speed
                    .scale(FRESH_CITY_BUILDING_MIN_STANDARD_TURNS)
                    .max(CORE_BUILDING_MIN_TURNS);
                let housing_capped = (city.pop as f64) + 1.0 >= g.city_housing(city);
                if housing_capped {
                    if let Some(item) = BasicAi::civ_building(g, pid, cid, "granary") {
                        consider(3, 0, cid, item, fresh_min_turns);
                    }
                }
                if let Some(item) = BasicAi::civ_building(g, pid, cid, "monument") {
                    consider(3, 1, cid, item, fresh_min_turns);
                }
            }
        }
        best.map(|((_, _, _, _, cid), building, price, turns)| (cid, building, price, turns))
    }

    /// Execute one core building Gold purchase when
    /// `all-lanes-gold-buys-core-buildings` is enabled. Exact no-op when off.
    pub(in crate::ai::advanced) fn core_building_gold_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cid, building, price, turns)) =
            self.core_building_gold_purchase_pick(g, pid, plan)
        else {
            return false;
        };
        let bank = g.players[pid].gold;
        if g.apply(
            pid,
            &Action::BuyBuilding {
                city: cid,
                building,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys its {} with Gold", g.cities[&cid].name,
            Self::plain_item(&Item::Building { building });
            "all-lanes-gold-buys-core-buildings: {price:.0} of {bank:.0} Gold, {:.0} kept \
             (saves {turns:.1} turns of production)",
            g.players[pid].gold);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_board(gold: f64) -> (Game, u32) {
        let mut g = Game::new_full(2, 32, 20, 62_801, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cid = g.found_city_for(0, crate::hex::offset_to_axial(8, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].civics.insert(crate::name!("code_of_laws"));
        g.players[0].civics.insert(crate::name!("drama_poetry"));
        g.players[0].gold = gold;
        g.players[0].gold_per_turn = 25.0;
        g.board_written();
        (g, cid)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_gold_buys_core_buildings);
        assert!(!AdvancedAi::legacy().all_lanes_gold_buys_core_buildings);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_gold_buys_core_buildings();
        assert!(ai.all_lanes_gold_buys_core_buildings);
        ai.disable_all_lanes_gold_buys_core_buildings();
        assert!(!ai.all_lanes_gold_buys_core_buildings);
    }

    #[test]
    fn domination_buys_library_and_culture_buys_amphitheater_above_floor() {
        let (mut dom_g, cid) = test_board(800.0);
        crate::game::install_test_district(&mut dom_g, cid, "campus");
        dom_g.board_written();
        let dom_plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: dom_g.turn,
        };
        let off = AdvancedAi::targeting(VictoryTarget::Domination);
        assert!(!off.core_building_gold_purchase(&mut dom_g, 0, &dom_plan));

        let mut dom_on = AdvancedAi::targeting(VictoryTarget::Domination);
        dom_on.enable_all_lanes_gold_buys_core_buildings();
        assert!(dom_on.core_building_gold_purchase(&mut dom_g, 0, &dom_plan));
        assert!(dom_g.cities[&cid]
            .buildings
            .contains(&crate::name!("library")));

        let (mut cul_g, cul_cid) = test_board(800.0);
        crate::game::install_test_district(&mut cul_g, cul_cid, "theater_square");
        crate::game::install_test_district(&mut cul_g, cul_cid, "campus");
        cul_g.board_written();
        let cul_plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: cul_g.turn,
        };
        let mut cul_on = AdvancedAi::targeting(VictoryTarget::Culture);
        cul_on.enable_all_lanes_gold_buys_core_buildings();
        assert!(cul_on.core_building_gold_purchase(&mut cul_g, 0, &cul_plan));
        assert!(
            cul_g.cities[&cul_cid]
                .buildings
                .contains(&crate::name!("amphitheater")),
            "Culture prioritizes Amphitheater in standing Theater Square"
        );
    }

    #[test]
    fn fresh_expansion_city_buys_monument_and_skips_when_threatened() {
        let (mut g, cap) = test_board(1200.0);
        // Found a fresh pop-1 non-capital expansion city without a free
        // Monument (e.g. if civ 0 is Rome) so it faces a real Monument build.
        let fresh = g.found_city_for(0, crate::hex::offset_to_axial(14, 8), None);
        if !g.cities[&cap].buildings.contains(&crate::name!("monument")) {
            g.cities
                .get_mut(&cap)
                .unwrap()
                .buildings
                .push(crate::name!("monument"));
        }
        g.cities
            .get_mut(&fresh)
            .unwrap()
            .buildings
            .retain(|b| *b != crate::name!("monument") && *b != crate::name!("granary"));
        g.cities
            .get_mut(&fresh)
            .unwrap()
            .buildings
            .push(crate::name!("granary"));
        g.board_written();
        let mut plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: Some(fresh),
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        ai.enable_all_lanes_gold_buys_core_buildings();
        assert!(
            !ai.core_building_gold_purchase(&mut g, 0, &plan),
            "skips while any city is threatened"
        );
        plan.threatened_city = None;
        assert!(
            ai.core_building_gold_purchase(&mut g, 0, &plan),
            "fresh pop-1 expansion city buys Monument"
        );
        assert!(g.cities[&fresh]
            .buildings
            .contains(&crate::name!("monument")));
    }
}
