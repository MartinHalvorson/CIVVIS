//! `national-parks-lift-empire-amenities`: spend surplus late-game Faith on
//! non-Culture, non-Religion planning seats to purchase a `naturalist` when a
//! legal National Park site exists and at least one city is below Ecstatic.
//!
//! **Why.** Each National Park permanently grants `+2` Amenities to its owning
//! city and `+1` Amenity to the 4 closest cities (`+6` empire-wide Amenities),
//! lifting cities into Happy (`+10%` all yields) or Ecstatic (`+20%` all
//! yields) while also adding Domestic Tourists against rival Culture wins.
//! Previously only `GrandStrategy::Culture` ever purchased Naturalists, leaving
//! Science, Diplomacy, and Conquest seats sitting on thousands of idle Faith.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

const PARK_FAITH_RESERVE: f64 = 200.0;
const ECSTATIC_NET_AMENITIES: i64 = 5;

impl AdvancedAi {
    /// Buy one `naturalist` with surplus Faith on non-Culture, non-Religion
    /// planning seats whenever a legal National Park site exists and at least
    /// one city is below Ecstatic. Exact no-op while off.
    pub(super) fn buy_empire_amenity_naturalist(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.national_parks_lift_empire_amenities || !self.plays_planning_rules() {
            return false;
        }
        if matches!(
            self.active_victory_target(g),
            Some(VictoryTarget::Culture | VictoryTarget::Religion)
        ) || matches!(
            plan.strategy,
            GrandStrategy::Culture | GrandStrategy::Religion | GrandStrategy::Recovery
        ) {
            return false;
        }
        let already_active = g
            .units
            .values()
            .any(|u| u.owner == pid && u.kind == "naturalist");
        if already_active {
            return false;
        }
        let sites = g.national_park_sites(pid);
        if sites.is_empty() {
            return false;
        }
        let needs_amenities = g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            g.city_amenities(city) - Game::city_amenities_required(city) < ECSTATIC_NET_AMENITIES
        });
        if !needs_amenities {
            return false;
        }
        let reserve = PARK_FAITH_RESERVE
            + self.inquisition_faith_reserve(g, pid)
            + self.counterweight_bank_held(g, pid);
        let faith = g.players[pid].faith;

        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let price = g.unit_purchase_cost(pid, cid, "naturalist", "faith")?;
                if faith + f64::EPSILON < price + reserve {
                    return None;
                }
                let cpos = g.cities[&cid].pos;
                let dist = sites
                    .iter()
                    .map(|park| g.wdist(cpos, park[0]))
                    .min()
                    .unwrap_or(99);
                Some((dist, price.round() as i64, cid, price))
            })
            .min_by_key(|(dist, price_key, cid, _)| (*dist, *price_key, *cid));

        let Some((_, _, cid, price)) = best else {
            return false;
        };
        let cname = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("naturalist"),
                formation: 0,
                currency: "faith".to_string(),
            },
        )
        .is_ok()
        {
            think!(
                self.journal(),
                Cities,
                Decision,
                "{cname} Faith-buys a Naturalist for National Park amenities";
                "national-parks-lift-empire-amenities: {price:.0} Faith, {} legal sites",
                sites.len()
            );
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn park_amenity_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 243_001, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let home = g.found_city_for(0, (4, 4), None);
        let _enemy = g.found_city_for(1, (16, 8), None);
        g.cities.get_mut(&home).unwrap().pop = 12;

        // Valid 4-tile National Park diamond owned by `home`.
        let site = [(6, 4), (5, 5), (6, 5), (5, 6)];
        for pos in site {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("mountain");
            tile.owner_city = Some(home);
            tile.resource = None;
            tile.district = None;
            tile.wonder = None;
            tile.improvement = None;
            if !g.cities[&home].owned_tiles.contains(&pos) {
                g.cities.get_mut(&home).unwrap().owned_tiles.push(pos);
            }
        }
        g.map.tiles.get_mut(&site[0]).unwrap().terrain = crate::name!("grassland");
        g.players[0].civics.insert(crate::name!("conservation"));
        g.players[0].faith = 5_000.0;
        g.current = 0;
        g.turn = 140;
        g.board_written();
        (g, home)
    }

    fn plan(strategy: GrandStrategy, turn: u32) -> StrategicPlan {
        StrategicPlan {
            strategy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: turn,
        }
    }

    #[test]
    fn national_parks_amenities_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().national_parks_lift_empire_amenities);
        assert!(!AdvancedAi::legacy().national_parks_lift_empire_amenities);

        let (mut g, _) = park_amenity_fixture();
        let p = plan(GrandStrategy::Science, g.turn);
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_national_parks_lift_empire_amenities();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.buy_empire_amenity_naturalist(&mut g, 0, &p));
    }

    #[test]
    fn buys_naturalist_on_sub_ecstatic_science_seat_and_skips_culture_lane() {
        let (mut g, _) = park_amenity_fixture();
        assert!(
            !g.national_park_sites(0).is_empty(),
            "fixture has legal park"
        );
        let p_sci = plan(GrandStrategy::Science, g.turn);

        let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
        culture.enable_national_parks_lift_empire_amenities();
        let mut g_cul = g.clone();
        let t_cul = g_cul.turn;
        assert!(!culture.buy_empire_amenity_naturalist(
            &mut g_cul,
            0,
            &plan(GrandStrategy::Culture, t_cul)
        ));

        let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
        sci.enable_national_parks_lift_empire_amenities();
        assert!(sci.buy_empire_amenity_naturalist(&mut g, 0, &p_sci));
        assert_eq!(
            g.units
                .values()
                .filter(|u| u.owner == 0 && u.kind == "naturalist")
                .count(),
            1
        );
    }
}
