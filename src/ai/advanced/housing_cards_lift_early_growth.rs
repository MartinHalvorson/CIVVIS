//! `housing-cards-lift-early-growth`:
//!
//! Bridges the Classical/Medieval Housing policy gap before `medina_quarter`
//! (3 specialty districts at Medieval Faires) and lifts `civil_prestige` and
//! `new_deal` into active policy consideration across all victory lanes:
//!
//! 1. **`insulae`** (`housing_at_2_districts: +1`, Classical `games_recreation`):
//!    Absent from `policies/deck.rs`. When `>= 2` cities with `>= 2` specialty
//!    districts are Housing-throttled (`housing - pop < 2.0`) and the empire
//!    is not Amenity-short (`< 2` cities with negative surplus), slots
//!    `insulae` so growth does not stall at 50% during t45–t100.
//! 2. **`civil_prestige`** (`governor_housing: +2`, `governor_amenity: +1`,
//!    Medieval `civil_service`): Currently only named in `Recovery` and the
//!    dead-Settler fallback. Because it supplies BOTH `+2` Housing and `+1`
//!    Amenity to every actively governed core city, it lifts growth caps
//!    without causing an Amenity deficit.
//! 3. **`new_deal`** (`housing_at_3_districts: +4`, `amenity_at_3_districts: +2`,
//!    Democracy): Elevates `new_deal` when `>= 2` cities with `>= 3` specialty
//!    districts need Housing or Amenities rather than leaving it buried near
//!    the end of `plan_cards`.
//!
//! At most one Housing policy card (`new_deal` > `civil_prestige` > `insulae`)
//! is added per review so core victory-lane Economic multipliers keep their
//! seats.
//!
//! Opt-in; off by default.

use super::*;

/// Housing headroom below which Civ VI applies the -50% / -75% growth throttle.
const HOUSING_THROTTLE_HEADROOM: f64 = 2.0;
/// Minimum qualifying cities required to claim an early/mid Housing card.
const MIN_QUALIFYING_CITIES: usize = 2;
/// Maximum Amenity-short cities tolerated before `insulae` stands down (same
/// discipline as `medina-yields-to-the-amenities`).
const MAX_AMENITY_SHORT_FOR_INSULAE: usize = 2;

impl AdvancedAi {
    fn city_has_active_governor_for_prestige(g: &Game, pid: usize, cid: u32) -> bool {
        g.players[pid].governors.contains(&cid)
            && g.players[pid].governor_roster.values().any(|state| {
                state.city == Some(cid)
                    && g.turn >= state.disabled_until
                    && !state.promotions.is_empty()
            })
    }

    /// Hook in `src/ai/advanced/policies/deck.rs`: promote at most one
    /// high-value Housing/Amenity Economic policy (`new_deal` >
    /// `civil_prestige` > `insulae`) when the empire's cities are genuinely
    /// Housing-throttled (or Amenity-tight for dual Housing+Amenity cards).
    pub(super) fn apply_early_housing_cards(
        &self,
        g: &Game,
        pid: usize,
        timely: &mut Vec<&'static str>,
    ) {
        if !self.housing_cards_lift_early_growth || !self.plays_planning_rules() {
            return;
        }
        let available = g.available_policies(pid);
        let offered = |card: &str| available.contains(&Name::new(card));
        let held = |card: &str| g.players[pid].policies.contains(&Name::new(card));
        let cids = g.player_city_ids(pid);
        if cids.len() < MIN_QUALIFYING_CITIES {
            return;
        }

        // Priority 1: `new_deal` (+4 Housing, +2 Amenities at 3+ districts).
        if offered("new_deal") {
            let own_h = if held("new_deal") { 4.0 } else { 0.0 };
            let own_a = if held("new_deal") { 2 } else { 0 };
            let qualifying = cids
                .iter()
                .filter(|cid| {
                    let city = &g.cities[*cid];
                    g.city_has_active_specialty_districts(city, 3)
                        && (g.city_housing(city) - own_h - (city.pop as f64)
                            < HOUSING_THROTTLE_HEADROOM
                            || g.city_amenity_surplus(city) - own_a < 1)
                })
                .count();
            if qualifying >= MIN_QUALIFYING_CITIES {
                if !timely.contains(&"new_deal") {
                    timely.push("new_deal");
                }
                return;
            }
        }

        // Priority 2: `civil_prestige` (+2 Housing, +1 Amenity in governed cities).
        if offered("civil_prestige") {
            let own_h = if held("civil_prestige") { 2.0 } else { 0.0 };
            let own_a = if held("civil_prestige") { 1 } else { 0 };
            let mut active_governed = 0usize;
            let mut qualifying = 0usize;
            for &cid in &cids {
                if !Self::city_has_active_governor_for_prestige(g, pid, cid) {
                    continue;
                }
                active_governed += 1;
                let city = &g.cities[&cid];
                let housing_tight =
                    g.city_housing(city) - own_h - (city.pop as f64) < HOUSING_THROTTLE_HEADROOM;
                let amenity_tight = g.city_amenity_surplus(city) - own_a < 1;
                if housing_tight || amenity_tight {
                    qualifying += 1;
                }
            }
            if active_governed >= MIN_QUALIFYING_CITIES && qualifying >= MIN_QUALIFYING_CITIES {
                if !timely.contains(&"civil_prestige") {
                    timely.push("civil_prestige");
                }
                return;
            }
        }

        // Priority 3: `insulae` (+1 Housing in cities with 2+ specialty
        // districts, Classical Era before Medieval Faires retires it).
        if offered("insulae") {
            let amenity_short = cids
                .iter()
                .filter(|cid| g.city_amenity_surplus(&g.cities[*cid]) < 0)
                .count();
            if amenity_short >= MAX_AMENITY_SHORT_FOR_INSULAE {
                return;
            }
            let own_h = if held("insulae") { 1.0 } else { 0.0 };
            let qualifying = cids
                .iter()
                .filter(|cid| {
                    let city = &g.cities[*cid];
                    g.city_has_active_specialty_districts(city, 2)
                        && g.city_housing(city) - own_h - (city.pop as f64)
                            < HOUSING_THROTTLE_HEADROOM
                })
                .count();
            if qualifying >= MIN_QUALIFYING_CITIES && !timely.contains(&"insulae") {
                timely.push("insulae");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_city_housing_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_993, 240, 0, false);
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
        let p1 = crate::hex::offset_to_axial(6, 8);
        let p2 = crate::hex::offset_to_axial(12, 8);
        let c1 = g.found_city_for(0, p1, None);
        let c2 = g.found_city_for(0, p2, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);

        for &cid in &[c1, c2] {
            let center = g.cities[&cid].pos;
            let ring: Vec<Pos> = g.nbrs(center).into_iter().collect();
            let d1 = ring[0];
            let d2 = ring[2];
            for &(pos, dist) in &[
                (d1, crate::name!("campus")),
                (d2, crate::name!("commercial_hub")),
            ] {
                if let Some(t) = g.map.tiles.get_mut(&pos) {
                    t.owner_city = Some(cid);
                    t.district = Some(dist);
                }
                let city = g.cities.get_mut(&cid).unwrap();
                if !city.owned_tiles.contains(&pos) {
                    city.owned_tiles.push(pos);
                }
                city.districts.insert(dist, pos);
            }
        }
        // Grant two luxuries so both cities stay Content/Happy (surplus >= 0).
        let lux_ring: Vec<Pos> = g.nbrs(p1).into_iter().collect();
        for &(pos, res, imp) in &[
            (
                lux_ring[3],
                crate::name!("wine"),
                crate::name!("plantation"),
            ),
            (
                lux_ring[4],
                crate::name!("silk"),
                crate::name!("plantation"),
            ),
        ] {
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(c1);
                t.resource = Some(res);
                t.improvement = Some(imp);
            }
            let city = g.cities.get_mut(&c1).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
        }
        g.board_written();
        // Set both cities right at their post-plantation Housing cap so
        // `housing - pop < 2.0` holds for both cities.
        for &cid in &[c1, c2] {
            let housing = g.city_housing(&g.cities[&cid]);
            g.cities.get_mut(&cid).unwrap().pop = (housing.floor() as i32).max(4);
        }
        g.board_written();
        (g, c1, c2)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, _, _) = two_city_housing_fixture();
        g.players[0].civics.insert(crate::name!("games_recreation"));
        g.board_written();
        let ai = AdvancedAi::new();
        assert!(!ai.housing_cards_lift_early_growth);
        assert!(!AdvancedAi::legacy().housing_cards_lift_early_growth);
        let mut timely = Vec::new();
        ai.apply_early_housing_cards(&g, 0, &mut timely);
        assert!(timely.is_empty());
    }

    #[test]
    fn classical_empire_at_housing_cap_slots_insulae() {
        let (mut g, _, _) = two_city_housing_fixture();
        g.players[0].civics.insert(crate::name!("games_recreation"));
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_housing_cards_lift_early_growth();
        let mut timely = Vec::new();
        ai.apply_early_housing_cards(&g, 0, &mut timely);
        assert_eq!(
            timely,
            vec!["insulae"],
            "Two 2-district cities at Housing cap should slot insulae"
        );
    }

    #[test]
    fn medieval_governed_empire_prefers_civil_prestige_over_insulae() {
        let (mut g, c1, c2) = two_city_housing_fixture();
        g.turn = 90;
        g.players[0].civics.insert(crate::name!("games_recreation"));
        g.players[0].civics.insert(crate::name!("civil_service"));
        g.players[0].governors.push(c1);
        g.players[0].governors.push(c2);
        g.players[0].governor_roster.insert(
            "pingala".to_string(),
            crate::game::GovernorState {
                city: Some(c1),
                assigned_turn: 40,
                disabled_until: 0,
                promotions: BTreeSet::from(["researcher".to_string()]),
            },
        );
        g.players[0].governor_roster.insert(
            "magnus".to_string(),
            crate::game::GovernorState {
                city: Some(c2),
                assigned_turn: 50,
                disabled_until: 0,
                promotions: BTreeSet::from(["surplus_logistics".to_string()]),
            },
        );
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_housing_cards_lift_early_growth();
        let mut timely = Vec::new();
        ai.apply_early_housing_cards(&g, 0, &mut timely);
        assert_eq!(
            timely,
            vec!["civil_prestige"],
            "Two governed Housing-tight cities should choose civil_prestige (+2 Housing, +1 Amenity) ahead of insulae"
        );
    }
}
