//! `encampment-buildings-price-caps-and-xp`: price the real Civ VI Gathering
//! Storm effects of Encampment (`barracks`, `stable`, `armory`,
//! `military_academy`) and Harbor (`seaport`) buildings in `Item::Building`:
//!
//! 1. **`+10` Strategic Resource stockpile cap (`strategic_stockpile: 10`)** —
//!    Each Barracks/Stable, Armory, and Military Academy expands the empire's
//!    global strategic stockpile cap by +10 (critical in mid/late-game wars and
//!    modern upgrades — observed live in Series 3 Game 3 where both `p1` and
//!    `p4` stalled waiting on 33 Oil for Artillery against the default cap!).
//! 2. **`+25%` Combat XP (`all_land_unit_xp_pct`, `melee_anti_cavalry_ranged_xp_pct`,
//!    `cavalry_siege_xp_pct`, `naval_unit_xp_pct`)** — Compounds directly with
//!    frontline promotions and free heals.
//! 3. **`-25%` Corps/Army (`corps_army_production_pct`) and Fleet/Armada
//!    (`fleet_armada_production_pct`) direct-training unlock** on Military
//!    Academy and Seaport (+10/+17 Combat Strength without extra upkeep!).
//! 4. **Armory unlocking Military Engineers** for Flood Barriers, Dams, and
//!    Railroads once Military Engineering is researched.
//!
//! **Why (general Civ VI tournament mastery + `advanced.rs:21661` audit).**
//! - `data/buildings.json` defines `strategic_stockpile: 10`,
//!   `all_land_unit_xp_pct: 25`, `corps_army_production_pct: 25`,
//!   `naval_unit_xp_pct: 25`, and `fleet_armada_production_pct: 25`, yet stock
//!   `Item::Building` (`src/ai/advanced.rs:21661`) scores none of these effects,
//!   leaving Encampment buildings and Seaports severely underpriced even in
//!   high-Production hubs and empires bumping against their Oil/Coal/Aluminum
//!   stockpile caps.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via a zero-deletion additive term in `Item::Building`
//!   (`src/ai/advanced.rs`).
//! - Exact `0.0` no-op when the gene is off, when planning rules are inactive,
//!   or when the city is threatened (never outbids immediate Walls/defenders).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::game::City;
use crate::rules::BuildingSpec;

impl AdvancedAi {
    /// Whether `pid` is near its strategic resource stockpile cap (or holds
    /// active Coal/Oil/Aluminum/Uranium income/techs where cap headroom prevents
    /// upgrade stalls and wasted resource overflow).
    fn strategic_cap_pressure(&self, g: &Game, pid: usize) -> f64 {
        let cap = g.strategic_stockpile_capacity(pid).max(1.0);
        let mut pressure: f64 = 0.0;
        for res in [
            "horses", "iron", "niter", "coal", "oil", "aluminum", "uranium",
        ] {
            let stock = g.strategic_stockpile(pid, Name::new(res));
            let rate = g.strategic_resource_rate(pid, res).max(0.0);
            if stock >= cap * 0.72 && rate > 0.0 {
                // Actively overflowing or close to overflowing our stockpile cap.
                pressure = pressure.max(1.0);
            } else if stock >= cap * 0.50 && rate >= 2.0 {
                pressure = pressure.max(0.65);
            }
        }
        // Late-game modern military techs need higher caps to upgrade multiple
        // Artillery/Tanks/Battleships/Bombers in one wave.
        let techs = &g.players[pid].techs;
        if techs.contains(&crate::name!("industrialization"))
            || techs.contains(&crate::name!("steel"))
            || techs.contains(&crate::name!("refining"))
            || techs.contains(&crate::name!("flight"))
        {
            let cap_shortfall = ((70.0 - cap).max(0.0) / 30.0).clamp(0.0, 1.0);
            pressure = pressure.max(0.45 + 0.55 * cap_shortfall);
        }
        pressure
    }

    /// Additive `Item::Building` bonus for Encampment buildings (`barracks`,
    /// `stable`, `armory`, `military_academy`) and Harbor `seaport` reflecting
    /// their Gathering Storm strategic stockpile cap, combat XP, Military
    /// Engineer unlock, and Corps/Army/Fleet/Armada direct-training discounts.
    /// Exact `0.0` when off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encampment_and_seaport_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        building: Name,
        spec: &BuildingSpec,
        strategy: GrandStrategy,
        threatened: bool,
    ) -> f64 {
        if !self.encampment_buildings_price_caps_and_xp
            || !self.plays_planning_rules()
            || threatened
        {
            return 0.0;
        }
        let stockpile_add = spec
            .effects
            .get("strategic_stockpile")
            .copied()
            .unwrap_or(0.0);
        let land_xp = spec
            .effects
            .get("all_land_unit_xp_pct")
            .copied()
            .unwrap_or(0.0)
            .max(
                spec.effects
                    .get("melee_anti_cavalry_ranged_xp_pct")
                    .copied()
                    .unwrap_or(0.0),
            )
            .max(
                spec.effects
                    .get("cavalry_siege_xp_pct")
                    .copied()
                    .unwrap_or(0.0),
            );
        let naval_xp = spec
            .effects
            .get("naval_unit_xp_pct")
            .copied()
            .unwrap_or(0.0);
        let corps_army = spec
            .effects
            .get("corps_army_production_pct")
            .copied()
            .unwrap_or(0.0);
        let fleet_armada = spec
            .effects
            .get("fleet_armada_production_pct")
            .copied()
            .unwrap_or(0.0);

        if stockpile_add <= 0.0
            && land_xp <= 0.0
            && naval_xp <= 0.0
            && corps_army <= 0.0
            && fleet_armada <= 0.0
        {
            return 0.0;
        }

        let at_major_war = g
            .players
            .iter()
            .any(|p| p.alive && p.is_major() && g.is_at_war(pid, p.id));
        let martial_mult = if strategy == GrandStrategy::Conquest || at_major_war {
            1.45
        } else if matches!(strategy, GrandStrategy::Science | GrandStrategy::Recovery) {
            1.05
        } else {
            0.85
        };

        let mut bonus = 0.0;

        // 1. +10 global Strategic Resource stockpile cap (especially valuable
        //    when approaching cap or entering Coal/Oil/Aluminum era).
        if stockpile_add > 0.0 {
            let cap_pressure = self.strategic_cap_pressure(g, pid);
            bonus += stockpile_add * (4.5 + cap_pressure * 11.5) * martial_mult;
        }

        // 2. +25% Combat XP scales with this city's production capacity (units
        //    trained in productive cities benefit most).
        let city_prod = g.city_yields(city.id).production.clamp(4.0, 50.0);
        let hub_factor = (city_prod / 18.0).clamp(0.45, 1.5);
        if land_xp > 0.0 {
            bonus += (land_xp / 25.0) * 65.0 * hub_factor * martial_mult;
        }
        if naval_xp > 0.0 {
            let coastal_cities = g
                .cities
                .values()
                .filter(|c| {
                    c.owner == pid
                        && (c
                            .districts
                            .keys()
                            .any(|d| g.district_family(*d) == crate::name!("harbor"))
                            || g.nbrs(c.pos)
                                .into_iter()
                                .any(|p| g.map.tiles.get(&p).is_some_and(|t| g.rules.is_water(t))))
                })
                .count();
            if coastal_cities > 0 {
                bonus += (naval_xp / 25.0) * 50.0 * hub_factor * martial_mult;
            }
        }

        // 3. -25% Corps/Army (Military Academy) and Fleet/Armada (Seaport)
        //    direct-training unlocks (even stronger once Nationalism/Mobilization
        //    are unlocked or on Conquest/war!).
        let has_corps_civic = g.players[pid].civics.contains(&crate::name!("nationalism"))
            || g.players[pid]
                .civics
                .contains(&crate::name!("mobilization"));
        if corps_army > 0.0 {
            let civic_mult = if has_corps_civic { 1.35 } else { 0.85 };
            bonus += (corps_army / 25.0) * 140.0 * hub_factor * martial_mult * civic_mult;
        }
        if fleet_armada > 0.0 {
            let civic_mult = if has_corps_civic { 1.25 } else { 0.80 };
            bonus += (fleet_armada / 25.0) * 110.0 * hub_factor * martial_mult * civic_mult;
        }

        // 4. First Armory unlocks Military Engineers for Flood Barriers, Dams,
        //    and Steam Power Railroads.
        if building == "armory"
            && g.players[pid]
                .techs
                .contains(&crate::name!("military_engineering"))
            && !g
                .cities
                .values()
                .any(|c| c.owner == pid && c.buildings.contains(&crate::name!("armory")))
        {
            bonus += 130.0;
        }

        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encampment_city_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_973, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 160;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = Some(crate::name!("mine"));
            tile.district = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);

        let enc_pos = g.nbrs(cap_pos)[0];
        if let Some(tile) = g.map.tiles.get_mut(&enc_pos) {
            tile.owner_city = Some(cap);
            tile.improvement = None;
            tile.district = Some(crate::name!("encampment"));
        }
        let city = g.cities.get_mut(&cap).unwrap();
        city.pop = 10;
        if !city.owned_tiles.contains(&enc_pos) {
            city.owned_tiles.push(enc_pos);
        }
        city.districts.insert(crate::name!("encampment"), enc_pos);
        city.buildings.push(crate::name!("barracks"));

        g.players[0]
            .techs
            .insert(crate::name!("military_engineering"));
        g.players[0].techs.insert(crate::name!("military_science"));
        g.players[0].techs.insert(crate::name!("steel"));
        g.players[0].civics.insert(crate::name!("nationalism"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("oil"), 45.0);
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().encampment_buildings_price_caps_and_xp);
        assert!(!AdvancedAi::legacy().encampment_buildings_price_caps_and_xp);
        let mut ai = AdvancedAi::new();
        ai.enable_encampment_buildings_price_caps_and_xp();
        assert!(ai.encampment_buildings_price_caps_and_xp);
        ai.disable_encampment_buildings_price_caps_and_xp();
        assert!(!ai.encampment_buildings_price_caps_and_xp);
    }

    #[test]
    fn armory_and_military_academy_price_stockpile_cap_xp_and_formations() {
        let (g, cap) = encampment_city_fixture();
        let off = AdvancedAi::targeting(VictoryTarget::Domination);
        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_encampment_buildings_price_caps_and_xp();

        let city = &g.cities[&cap];
        let armory = crate::name!("armory");
        let academy = crate::name!("military_academy");
        let granary = crate::name!("granary");

        assert_eq!(
            off.encampment_and_seaport_building_bonus(
                &g,
                0,
                city,
                armory,
                &g.rules.buildings[armory],
                GrandStrategy::Conquest,
                false,
            ),
            0.0,
            "off: zero Encampment building bonus"
        );

        let armory_on = on.encampment_and_seaport_building_bonus(
            &g,
            0,
            city,
            armory,
            &g.rules.buildings[armory],
            GrandStrategy::Conquest,
            false,
        );
        let academy_on = on.encampment_and_seaport_building_bonus(
            &g,
            0,
            city,
            academy,
            &g.rules.buildings[academy],
            GrandStrategy::Conquest,
            false,
        );
        let granary_on = on.encampment_and_seaport_building_bonus(
            &g,
            0,
            city,
            granary,
            &g.rules.buildings[granary],
            GrandStrategy::Conquest,
            false,
        );
        let threatened_on = on.encampment_and_seaport_building_bonus(
            &g,
            0,
            city,
            academy,
            &g.rules.buildings[academy],
            GrandStrategy::Conquest,
            true,
        );

        assert!(
            armory_on >= 250.0 && academy_on >= 300.0,
            "on: Armory ({armory_on:.1}) and Military Academy ({academy_on:.1}) price stockpile cap, XP, and formations"
        );
        assert_eq!(granary_on, 0.0, "unrelated buildings receive 0.0");
        assert_eq!(
            threatened_on, 0.0,
            "threatened cities never prioritize Encampment buildings over defense"
        );
    }
}
