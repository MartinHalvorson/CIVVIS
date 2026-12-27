//! `beliefs-price-holy-sites-and-buildings`:
//!
//! Follower and Founder religious beliefs add substantial real yields and
//! Housing to Holy Sites, Shrines, Temples, Campuses, Commercial Hubs, and
//! Theater Squares in every city following that religion — regardless of
//! victory lane and even when a rival founded the religion and spread it into
//! our cities:
//!
//! 1. **Work Ethic (`holy_site_production_from_adjacency`):** Holy Site Faith
//!    adjacency produces equal Production (`+3..+8` Production, doubled with
//!    Scripture). Stock `district_production_value` prices zero Production for
//!    Holy Sites outside a Religion plan.
//! 2. **Feed the World (`shrine_food`, `temple_food`, `shrine_housing`,
//!    `temple_housing`):** `+3` Food and `+2` Housing on every Shrine and
//!    Temple (`+6` Food and `+4` Housing per Holy Site city). Stock
//!    `Item::Building` ignores all four effects.
//! 3. **Choral Music (`holy_building_culture`):** Shrines (`+2`) and Temples
//!    (`+4`) add Culture equal to their Faith (`+6` Culture per city). Stock
//!    `Item::Building` ignores `holy_building_culture`.
//! 4. **Founder district beliefs (`stewardship`, `lay_ministry`):** When we
//!    founded the city's majority religion, `+1` Science on Campuses, `+1`
//!    Gold on Commercial Hubs, `+1` Faith on Holy Sites, and `+1` Culture on
//!    Theater Squares are priced directly at district placement.
//!
//! Opt-in; off by default.

use super::*;
use crate::game::City;

/// Discount on future Shrine + Temple Follower-belief yields when pricing a
/// Holy Site that unlocks them.
const HOLY_SITE_FOLLOWER_BUILDING_UNLOCK_WEIGHT: f64 = 0.30;

#[derive(Default)]
struct CityBeliefEffects {
    founder_is_self: bool,
    holy_building_culture: f64,
    shrine_food: f64,
    shrine_housing: f64,
    temple_food: f64,
    temple_housing: f64,
    work_ethic: f64,
    science_per_campus: f64,
    gold_per_commercial_hub: f64,
    faith_per_holy_site: f64,
    culture_per_theater_square: f64,
}

impl AdvancedAi {
    fn city_belief_effects(g: &Game, pid: usize, city: &City) -> Option<CityBeliefEffects> {
        let religion = g.city_religion(city)?;
        let founder = g
            .players
            .iter()
            .find(|player| player.religion.as_deref() == Some(religion))?;
        let mut out = CityBeliefEffects {
            founder_is_self: founder.id == pid,
            ..CityBeliefEffects::default()
        };
        for belief in &founder.religion_beliefs {
            let Some(spec) = g
                .rules
                .beliefs
                .founder
                .get(belief.as_str())
                .or_else(|| g.rules.beliefs.follower.get(belief.as_str()))
                .or_else(|| g.rules.beliefs.enhancer.get(belief.as_str()))
                .or_else(|| g.rules.beliefs.worship.get(belief.as_str()))
            else {
                continue;
            };
            if spec.effects.is_empty() {
                continue;
            }
            let get = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
            out.holy_building_culture += get("holy_building_culture");
            out.shrine_food += get("shrine_food");
            out.shrine_housing += get("shrine_housing");
            out.temple_food += get("temple_food");
            out.temple_housing += get("temple_housing");
            out.work_ethic += get("holy_site_production_from_adjacency");
            if out.founder_is_self {
                out.science_per_campus += get("science_per_campus");
                out.gold_per_commercial_hub += get("gold_per_commercial_hub");
                out.faith_per_holy_site += get("faith_per_holy_site");
                out.culture_per_theater_square += get("culture_per_theater_square");
            }
        }
        Some(out)
    }

    /// Hook 1 (`Item::Building` in `src/ai/advanced.rs`): prices Feed the
    /// World (`shrine_food`/`temple_food`, `shrine_housing`/`temple_housing`)
    /// and Choral Music (`holy_building_culture`) on Shrines and Temples in
    /// cities following a religion with those beliefs.
    pub(super) fn belief_holy_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        building: Name,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.beliefs_price_holy_sites_and_buildings || !self.plays_planning_rules() {
            return 0.0;
        }
        let is_shrine = g.building_is_family(building, crate::name!("shrine"));
        let is_temple = !is_shrine && g.building_is_family(building, crate::name!("temple"));
        if !is_shrine && !is_temple {
            return 0.0;
        }
        let Some(effects) = Self::city_belief_effects(g, pid, city) else {
            return 0.0;
        };
        let Some(spec) = g.rules.buildings.get(building.as_str()) else {
            return 0.0;
        };
        let (food, housing) = if is_shrine {
            (effects.shrine_food, effects.shrine_housing)
        } else {
            (effects.temple_food, effects.temple_housing)
        };
        let culture = spec.yields.faith * effects.holy_building_culture;
        if food <= 0.0 && culture <= 0.0 && housing <= 0.0 {
            return 0.0;
        }
        let housing_need = (city.pop as f64 + 1.0 - g.city_housing(city)).max(0.0);
        let yields = Yields {
            food,
            culture,
            ..Yields::default()
        };
        self.yield_value(yields, strategy) * 42.0 + housing * (22.0 + housing_need * 18.0)
    }

    /// Hook 2 (`district_production_value` in
    /// `src/ai/advanced/production_arms.rs`): prices Work Ethic Holy Site
    /// Production, Feed the World / Choral Music Holy Site building unlocks,
    /// and Founder district yield beliefs (`stewardship`, `lay_ministry`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn belief_district_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        district: Name,
        family: &str,
        pos: Pos,
        pricing_lane: GrandStrategy,
    ) -> f64 {
        if !self.beliefs_price_holy_sites_and_buildings || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(effects) = Self::city_belief_effects(g, pid, city) else {
            return 0.0;
        };
        let mut direct_yields = Yields::default();
        let mut unlock_bonus = 0.0;
        match family {
            "holy_site" => {
                if effects.work_ethic > 0.0 {
                    let faith_adj = g.district_yields(district, pos).faith;
                    direct_yields.production += faith_adj * effects.work_ethic;
                }
                direct_yields.faith += effects.faith_per_holy_site;
                // Discounted unlock credit for Feed the World / Choral Music
                // Shrine + Temple yields unlocked by this Holy Site.
                let shrine_faith = g
                    .rules
                    .buildings
                    .get("shrine")
                    .map_or(2.0, |s| s.yields.faith);
                let temple_faith = g
                    .rules
                    .buildings
                    .get("temple")
                    .map_or(4.0, |s| s.yields.faith);
                let building_yields = Yields {
                    food: effects.shrine_food + effects.temple_food,
                    culture: (shrine_faith + temple_faith) * effects.holy_building_culture,
                    ..Yields::default()
                };
                let building_housing = effects.shrine_housing + effects.temple_housing;
                if building_yields.food > 0.0
                    || building_yields.culture > 0.0
                    || building_housing > 0.0
                {
                    let housing_need = (city.pop as f64 + 2.0 - g.city_housing(city)).max(0.0);
                    unlock_bonus += (self.yield_value(building_yields, pricing_lane) * 42.0
                        + building_housing * (22.0 + housing_need * 18.0))
                        * HOLY_SITE_FOLLOWER_BUILDING_UNLOCK_WEIGHT;
                }
            }
            "campus" => {
                direct_yields.science += effects.science_per_campus;
            }
            "commercial_hub" => {
                direct_yields.gold += effects.gold_per_commercial_hub;
            }
            "theater_square" => {
                direct_yields.culture += effects.culture_per_theater_square;
            }
            _ => {}
        }
        self.yield_value(direct_yields, pricing_lane) * 60.0 + unlock_bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn belief_fixture(beliefs: &[&str], founder_pid: usize) -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 24, 16, 42_985, 240, 0, false);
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
        let cap_pos = crate::hex::offset_to_axial(8, 8);
        let hs_pos = crate::hex::offset_to_axial(10, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);

        // Surround hs_pos with 3 mountains so Holy Site has +3 Faith adjacency.
        let ring: Vec<Pos> = g.nbrs(hs_pos).into_iter().collect();
        for &m in ring.iter().take(3) {
            if let Some(t) = g.map.tiles.get_mut(&m) {
                t.terrain = crate::name!("mountain");
            }
        }
        if let Some(t) = g.map.tiles.get_mut(&hs_pos) {
            t.owner_city = Some(cap);
        }
        g.cities.get_mut(&cap).unwrap().owned_tiles.push(hs_pos);
        g.cities.get_mut(&cap).unwrap().pop = 5;

        let rel_name = "TestFaith".to_string();
        g.players[founder_pid].religion = Some(rel_name.clone());
        g.players[founder_pid].religion_beliefs = beliefs.iter().map(|b| Name::new(b)).collect();
        g.cities
            .get_mut(&cap)
            .unwrap()
            .pressure
            .insert(rel_name, 500.0);
        g.board_written();
        (g, cap, hs_pos)
    }

    #[test]
    fn off_is_silent_on_both_hooks() {
        let (g, cap, hs_pos) = belief_fixture(&["work_ethic", "feed_the_world", "choral_music"], 0);
        let ai = AdvancedAi::new();
        assert!(!ai.beliefs_price_holy_sites_and_buildings);
        assert!(!AdvancedAi::legacy().beliefs_price_holy_sites_and_buildings);
        let city = g.cities[&cap].clone();
        assert_eq!(
            ai.belief_holy_building_bonus(
                &g,
                0,
                &city,
                crate::name!("shrine"),
                GrandStrategy::Science
            ),
            0.0
        );
        assert_eq!(
            ai.belief_district_bonus(
                &g,
                0,
                &city,
                crate::name!("holy_site"),
                "holy_site",
                hs_pos,
                GrandStrategy::Science
            ),
            0.0
        );
    }

    #[test]
    fn prices_work_ethic_feed_the_world_and_choral_music_even_from_rival_religion() {
        // Rival (pid 1) founded the religion and spread it to our city (pid 0).
        let (g, cap, hs_pos) = belief_fixture(&["work_ethic", "feed_the_world", "choral_music"], 1);
        let mut ai = AdvancedAi::new();
        ai.enable_beliefs_price_holy_sites_and_buildings();
        let city = g.cities[&cap].clone();

        let shrine = ai.belief_holy_building_bonus(
            &g,
            0,
            &city,
            crate::name!("shrine"),
            GrandStrategy::Science,
        );
        let temple = ai.belief_holy_building_bonus(
            &g,
            0,
            &city,
            crate::name!("temple"),
            GrandStrategy::Science,
        );
        let holy_site = ai.belief_district_bonus(
            &g,
            0,
            &city,
            crate::name!("holy_site"),
            "holy_site",
            hs_pos,
            GrandStrategy::Science,
        );
        assert!(
            shrine > 150.0,
            "Feed the World + Choral Music Shrine should score strongly, got {shrine}"
        );
        assert!(
            temple > shrine,
            "Temple (+4 Culture vs +2) should outscore Shrine under Choral Music + Feed the World: temple={temple}, shrine={shrine}"
        );
        assert!(
            holy_site > 350.0,
            "Work Ethic +3 Mountain Holy Site + follower unlocks should score strongly on Science lane, got {holy_site}"
        );
    }

    #[test]
    fn founder_stewardship_prices_campus_only_for_founder() {
        let (g_self, cap_self, hs_pos) = belief_fixture(&["stewardship"], 0);
        let (g_rival, cap_rival, _) = belief_fixture(&["stewardship"], 1);
        let mut ai = AdvancedAi::new();
        ai.enable_beliefs_price_holy_sites_and_buildings();

        let own = ai.belief_district_bonus(
            &g_self,
            0,
            &g_self.cities[&cap_self],
            crate::name!("campus"),
            "campus",
            hs_pos,
            GrandStrategy::Science,
        );
        let foreign = ai.belief_district_bonus(
            &g_rival,
            0,
            &g_rival.cities[&cap_rival],
            crate::name!("campus"),
            "campus",
            hs_pos,
            GrandStrategy::Science,
        );
        assert!(
            own > 50.0,
            "Founder should price Stewardship +1 Science on Campus, got {own}"
        );
        assert_eq!(
            foreign, 0.0,
            "Non-founder must not price Founder belief Stewardship"
        );
    }
}
