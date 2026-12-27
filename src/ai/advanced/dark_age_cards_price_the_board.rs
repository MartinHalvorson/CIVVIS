//! `dark-age-cards-price-the-board`: price every Gathering Storm Dark Age
//! Wildcard policy against the actual empire board across all victory lanes
//! instead of hard-coding only a small subset (`monasticism`, `inquisition`,
//! `elite_forces`, `isolationism`, `robber_barons`).
//!
//! **Why (general Civ VI tournament mastery + `policies/deck.rs` audit).**
//! - `add_the_cards_of_the_age` (`src/ai/advanced/policies/deck.rs:861`) never
//!   considers FIVE high-impact Dark Age Wildcards already implemented in the
//!   rules engine (`data/policies.json`):
//!   1. **`collectivism`** (Modern-Atomic): **`+100%` Industrial Zone
//!      adjacency** (stacking with Craftsmen/Five-Year Plan and doubling again
//!      with Coal Power Plants!), **`+2` Housing** in all cities, and **`+1`
//!      Food** on every worked Farm, for `-50%` Great Person points.
//!   2. **`automated_workforce`** (Information-Future): **`+20%` Production
//!      toward all Projects** (Exoplanet / Laser Stations / Carbon Recapture /
//!      District Projects), for `-1` Amenity and `-5` Loyalty/turn.
//!   3. **`cyber_warfare`** (Information-Future): **`+10` Combat Strength** vs
//!      Information/Future Era units during active major wars, for non-decaying
//!      Grievances.
//!   4. **`disinformation_campaign`** (Information-Future): **`+3` Diplomatic
//!      Favor/turn per Broadcast Center**, for `-10%` Science & `-10%` Culture.
//!   5. **`flower_power`** (Atomic-Future): **`+50%` Rock Band concert
//!      Tourism** while keeping Rock Band Faith costs intact, for `-100%` unit
//!      Production and `+100%` other-unit purchase cost.
//! - Meanwhile, stock `add_the_cards_of_the_age`:
//!   - Slots **`isolationism`** (blocking all Settlers!) whenever
//!     `expansion_complete` is true even when the empire has **zero** active
//!     same-continent domestic Trade Routes (zero Food/Production payoff!).
//!   - Restricts **`monasticism`** (`+75%` Science in Holy Site cities, `-25%`
//!     Culture empire-wide) strictly to `GrandStrategy::Science` with half the
//!     empire holding Holy Sites, missing strong counterfactual payoffs on
//!     non-Culture lanes or tall Holy-Site Science cores.
//!   - Restricts **`robber_barons`** (`+25%` Factory Prod, `+50%` Stock
//!     Exchange Gold, `-2` Amenities) off `Diplomacy` and `Conquest` even when
//!     every city safely absorbs the Amenity cost.
//!
//! **The rule (100% Civ VI tournament-legal, FOW-clean, all lanes).**
//! - Hooks via a zero-deletion call in `add_the_cards_of_the_age` right before
//!   `timely` is spliced into the policy deck.
//! - Evaluates each offered Dark Age card against the empire's actual
//!   districts, yields, trade routes, amenities, loyalty, queues, and visible
//!   military threats, and prunes zero-yield `isolationism`.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Minimum total Industrial Zone Production adjacency for `collectivism`
/// (`+100%` IZ adjacency) to pay on Production alone.
const COLLECTIVISM_MIN_IZ_ADJ: f64 = 5.0;

/// Lower IZ adjacency threshold when `collectivism` also relieves housing
/// pressure or boosts worked Farms across the empire.
const COLLECTIVISM_COMBO_IZ_ADJ: f64 = 3.0;

/// Minimum counterfactual Science/turn gain for `monasticism` across
/// non-Culture objectives.
const MONASTICISM_MIN_SCIENCE_GAIN: f64 = 6.0;

/// Minimum Science-gain-to-Culture-loss ratio for `monasticism` to pay.
const MONASTICISM_SCIENCE_TO_CULTURE_RATIO: f64 = 1.4;

/// Minimum working Broadcast Centers for `disinformation_campaign` (`+3`
/// Favor/turn each, so `>= +6` Favor/turn).
const DISINFORMATION_MIN_BROADCAST_CENTERS: usize = 2;

/// Minimum diplomatic victory points for a non-Diplomacy lane to slot
/// `disinformation_campaign` to close out a Congress race.
const DISINFORMATION_CLOSER_DVP: i64 = 12;

impl AdvancedAi {
    fn dark_age_card_offered(g: &Game, pid: usize, card: &str) -> bool {
        g.rules
            .policies
            .get(card)
            .is_some_and(|spec| spec.offered(&g.players[pid].age, g.world_era))
    }

    fn same_continent_domestic_route_count(g: &Game, pid: usize) -> usize {
        g.routes
            .iter()
            .filter(|route| route.owner == pid)
            .filter(|route| {
                let (Some(origin), Some(dest)) =
                    (g.cities.get(&route.origin), g.cities.get(&route.dest))
                else {
                    return false;
                };
                if dest.owner != pid {
                    return false;
                }
                match (
                    g.map.get(origin.pos).and_then(|tile| tile.continent),
                    g.map.get(dest.pos).and_then(|tile| tile.continent),
                ) {
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                }
            })
            .count()
    }

    /// Whether `collectivism` (`+100%` IZ adjacency, `+2` Housing, `+1` Farm
    /// Food, `-50%` GP points) pays on the current empire board.
    pub(super) fn collectivism_pays(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cities: &[u32],
    ) -> bool {
        if !Self::dark_age_card_offered(g, pid, "collectivism") || cities.is_empty() {
            return false;
        }
        // Culture seats actively racing Great Writers/Artists/Musicians and
        // un-founded Religion seats chasing a Great Prophet avoid `-50%` GPP.
        if objective == GrandStrategy::Culture && !self.lane_lost {
            return false;
        }
        if objective == GrandStrategy::Religion && g.players[pid].religion.is_none() {
            return false;
        }

        let iz_family = crate::name!("industrial_zone");
        let farm_imp = crate::name!("farm");
        let coal_plant = crate::name!("coal_power_plant");
        let mut total_iz_adj = 0.0_f64;
        let mut housing_tight = 0usize;
        let mut farms = 0usize;

        for &cid in cities {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if (city.pop as f64) + 1.5 >= g.city_housing(city) {
                housing_tight += 1;
            }
            let has_coal_plant = city
                .buildings
                .iter()
                .any(|b| *b == coal_plant && !city.pillaged_buildings.contains(b));
            let mut city_farms = 0usize;
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.pillaged {
                    continue;
                }
                if let Some(district) = tile.district {
                    if g.district_family(district) == iz_family {
                        let base_adj = g
                            .district_adjacency_assuming(district, pos, None, None)
                            .production
                            .max(0.0);
                        // Coal Power Plant doubles the IZ adjacency bonus a second time.
                        total_iz_adj += if has_coal_plant {
                            base_adj * 2.0
                        } else {
                            base_adj
                        };
                    }
                }
                if tile.improvement == Some(farm_imp) {
                    city_farms += 1;
                }
            }
            farms += city_farms.min(city.pop.max(0) as usize);
        }

        total_iz_adj >= COLLECTIVISM_MIN_IZ_ADJ
            || (total_iz_adj >= COLLECTIVISM_COMBO_IZ_ADJ && (housing_tight >= 2 || farms >= 4))
    }

    /// Whether `automated_workforce` (`+20%` Project Production, `-1` Amenity,
    /// `-5` Loyalty/turn) pays safely for active Space Race / empire Projects.
    pub(super) fn automated_workforce_pays(g: &Game, pid: usize, cities: &[u32]) -> bool {
        if !Self::dark_age_card_offered(g, pid, "automated_workforce") || cities.is_empty() {
            return false;
        }
        let running_project = cities.iter().any(|cid| {
            g.cities
                .get(cid)
                .and_then(|c| c.queue.first())
                .is_some_and(|item| matches!(item, Item::Project { .. }))
        });
        if !running_project {
            return false;
        }
        let held = g.players[pid]
            .policies
            .contains(&crate::name!("automated_workforce"));
        let min_loyalty = if held { 75.0 } else { 90.0 };
        let min_amenity = if held { -1 } else { 0 };
        let _memo = g.query_memo();
        cities.iter().all(|cid| {
            g.cities.get(cid).is_some_and(|city| {
                city.loyalty >= min_loyalty && g.city_amenity_surplus(city) >= min_amenity
            })
        })
    }

    /// Whether `cyber_warfare` (`+10` CS vs Information+ Era units, no
    /// grievance decay) pays in an active late-game major war.
    pub(super) fn cyber_warfare_pays(
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        at_major_war: bool,
        for_domination: bool,
    ) -> bool {
        if !at_major_war || !Self::dark_age_card_offered(g, pid, "cyber_warfare") {
            return false;
        }
        let own_military = g
            .units
            .values()
            .filter(|u| {
                u.owner == pid
                    && g.rules
                        .units
                        .get(u.kind)
                        .is_some_and(|spec| spec.class == "military")
            })
            .count();
        if own_military < 3 {
            return false;
        }
        if for_domination || objective == GrandStrategy::Conquest {
            return true;
        }
        // On non-Conquest defensive wars, require at least one visible hostile
        // Information/Future Era unit (strictly FOW-clean).
        let visible = g.player_vision_frame(pid);
        g.units.values().any(|u| {
            u.owner != pid
                && g.players[u.owner].alive
                && g.players[u.owner].is_major()
                && g.is_at_war(pid, u.owner)
                && g.sees(&visible, u.pos)
                && g.unit_visible_to(u.id, pid)
                && g.rules.units.get(u.kind).is_some_and(|spec| {
                    let tech_era = spec
                        .tech
                        .and_then(|t| g.rules.techs.get(t))
                        .map_or(0, |t| t.era);
                    let civic_era = spec
                        .civic
                        .and_then(|c| g.rules.civics.get(c))
                        .map_or(0, |c| c.era);
                    spec.class == "military" && tech_era.max(civic_era) >= 7
                })
        })
    }

    /// Whether `disinformation_campaign` (`+3` Favor/turn per Broadcast Center,
    /// `-10%` Science & Culture) pays for Diplomatic Victory or Congress closure.
    pub(super) fn disinformation_campaign_pays(
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cities: &[u32],
    ) -> bool {
        if !g.victory_conditions.diplomatic
            || !Self::dark_age_card_offered(g, pid, "disinformation_campaign")
        {
            return false;
        }
        if objective != GrandStrategy::Diplomacy && g.players[pid].dvp < DISINFORMATION_CLOSER_DVP {
            return false;
        }
        let bc_family = crate::name!("broadcast_center");
        let broadcast_centers = cities
            .iter()
            .filter(|cid| {
                g.cities.get(cid).is_some_and(|city| {
                    city.buildings.iter().any(|b| {
                        g.building_is_family(*b, bc_family) && !city.pillaged_buildings.contains(b)
                    })
                })
            })
            .count();
        broadcast_centers >= DISINFORMATION_MIN_BROADCAST_CENTERS
    }

    /// Whether `flower_power` (`+50%` Rock Band concert Tourism, `-100%` unit
    /// Production, `+100%` other-unit purchase cost) pays safely at peace.
    pub(super) fn flower_power_pays(
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cities: &[u32],
        at_major_war: bool,
    ) -> bool {
        if at_major_war
            || objective != GrandStrategy::Culture
            || !Self::dark_age_card_offered(g, pid, "flower_power")
        {
            return false;
        }
        let has_rock_band = g
            .units
            .values()
            .any(|u| u.owner == pid && u.kind == "rock_band");
        if !has_rock_band {
            return false;
        }
        // Never stall active unit queues with `-100%` unit Production.
        !cities.iter().any(|cid| {
            g.cities
                .get(cid)
                .and_then(|c| c.queue.first())
                .is_some_and(|item| matches!(item, Item::Unit { .. }))
        })
    }

    /// Counterfactual board check for `monasticism` (`+75%` Science in Holy
    /// Site cities, `-25%` Culture in all cities) across all non-Culture lanes.
    pub(super) fn monasticism_board_pays(
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cities: &[u32],
    ) -> bool {
        if objective == GrandStrategy::Culture
            || !Self::dark_age_card_offered(g, pid, "monasticism")
            || cities.is_empty()
        {
            return false;
        }
        let holy_site = crate::name!("holy_site");
        let mut science_gain = 0.0_f64;
        let mut culture_loss = 0.0_f64;
        for &cid in cities {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let yields = g.city_yields(cid);
            culture_loss += yields.culture * 0.25;
            let has_working_holy_site = g
                .city_district_family_position(city, holy_site)
                .and_then(|pos| g.map.get(pos))
                .is_some_and(|tile| !tile.pillaged);
            if has_working_holy_site {
                science_gain += yields.science * 0.75;
            }
        }
        science_gain >= MONASTICISM_MIN_SCIENCE_GAIN
            && science_gain >= culture_loss * MONASTICISM_SCIENCE_TO_CULTURE_RATIO
    }

    /// Whether `robber_barons` (`+25%` Factory Prod, `+50%` Stock Exchange Gold,
    /// `-2` Amenities) pays safely on `Diplomacy` or `Conquest` too.
    pub(super) fn robber_barons_extra_lane_pays(
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cities: &[u32],
    ) -> bool {
        if !matches!(
            objective,
            GrandStrategy::Diplomacy | GrandStrategy::Conquest
        ) || !Self::dark_age_card_offered(g, pid, "robber_barons")
            || cities.is_empty()
        {
            return false;
        }
        let has_working = cities.iter().any(|cid| {
            g.cities.get(cid).is_some_and(|city| {
                city.buildings.iter().any(|b| {
                    matches!(b.as_str(), "factory" | "stock_exchange")
                        && !city.pillaged_buildings.contains(b)
                })
            })
        });
        if !has_working {
            return false;
        }
        let held = g.players[pid]
            .policies
            .contains(&crate::name!("robber_barons"));
        let min_amenity = if held { 0 } else { 2 };
        let _memo = g.query_memo();
        cities.iter().all(|cid| {
            g.cities
                .get(cid)
                .is_some_and(|city| g.city_amenity_surplus(city) >= min_amenity)
        })
    }

    /// Hook called from `add_the_cards_of_the_age` when
    /// `dark-age-cards-price-the-board` is enabled. Exact no-op when off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_priced_dark_age_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        cities: &[u32],
        at_major_war: bool,
        for_domination: bool,
        timely: &mut Vec<&'static str>,
    ) {
        if !self.dark_age_cards_price_the_board
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return;
        }

        // Prune `isolationism` if we hold zero active same-continent domestic
        // Trade Routes so we never lock out Settlers for zero Food/Production.
        if timely.contains(&"isolationism")
            && Self::same_continent_domestic_route_count(g, pid) == 0
        {
            timely.retain(|&card| card != "isolationism");
        }

        let mut push_unique = |card: &'static str| {
            if !timely.contains(&card) {
                timely.push(card);
            }
        };

        if self.collectivism_pays(g, pid, objective, cities) {
            push_unique("collectivism");
        }
        if Self::automated_workforce_pays(g, pid, cities) {
            push_unique("automated_workforce");
        }
        if Self::cyber_warfare_pays(g, pid, objective, at_major_war, for_domination) {
            push_unique("cyber_warfare");
        }
        if Self::disinformation_campaign_pays(g, pid, objective, cities) {
            push_unique("disinformation_campaign");
        }
        if Self::flower_power_pays(g, pid, objective, cities, at_major_war) {
            push_unique("flower_power");
        }
        if Self::monasticism_board_pays(g, pid, objective, cities) {
            push_unique("monasticism");
        }
        if Self::robber_barons_extra_lane_pays(g, pid, objective, cities) {
            push_unique("robber_barons");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dark_age_fixture(world_era: usize) -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 97_401, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(8, 8);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.world_era = world_era;
        g.players[0].age = "dark".into();
        g.players[0].gold = 500.0;
        g.players[0].gold_per_turn = 40.0;
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().dark_age_cards_price_the_board);
        assert!(!AdvancedAi::legacy().dark_age_cards_price_the_board);
        let mut ai = AdvancedAi::new();
        ai.enable_dark_age_cards_price_the_board();
        assert!(ai.dark_age_cards_price_the_board);
        ai.disable_dark_age_cards_price_the_board();
        assert!(!ai.dark_age_cards_price_the_board);
    }

    #[test]
    fn collectivism_fires_in_modern_dark_age_with_strong_iz_adjacency() {
        let (mut g, cap) = dark_age_fixture(5);
        let center = g.cities[&cap].pos;
        let nbrs: Vec<Pos> = g.nbrs(center).into_iter().collect();
        let iz_pos = nbrs[0];
        let aq_pos = nbrs
            .iter()
            .copied()
            .find(|&p| p != iz_pos && g.wdist(p, iz_pos) == 1)
            .expect("ring-1 Aqueduct hex adjacent to IZ");
        for &p in &[iz_pos, aq_pos] {
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
            g.map.tiles.get_mut(&p).unwrap().owner_city = Some(cap);
        }
        g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        g.map.tiles.get_mut(&aq_pos).unwrap().district = Some(crate::name!("aqueduct"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("aqueduct"), aq_pos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("coal_power_plant"));
        // Add 4 surrounding mines beside the IZ (+2) + Aqueduct (+2) = +4 base,
        // doubled by Coal Power Plant to +8 >= COLLECTIVISM_MIN_IZ_ADJ.
        let mut mines_placed = 0;
        for nb in g.nbrs(iz_pos) {
            if nb != center && nb != aq_pos {
                if let Some(tile) = g.map.tiles.get_mut(&nb) {
                    tile.hills = true;
                    tile.improvement = Some(crate::name!("mine"));
                    mines_placed += 1;
                    if mines_placed >= 4 {
                        break;
                    }
                }
            }
        }
        g.board_written();

        let cities = vec![cap];
        let off = AdvancedAi::new();
        let mut timely_off = vec!["isolationism"];
        off.apply_priced_dark_age_cards(
            &g,
            0,
            GrandStrategy::Science,
            &cities,
            false,
            false,
            &mut timely_off,
        );
        assert_eq!(timely_off, vec!["isolationism"], "off is exact no-op");

        let mut on = AdvancedAi::new();
        on.enable_dark_age_cards_price_the_board();
        let mut timely_on = vec!["isolationism"];
        on.apply_priced_dark_age_cards(
            &g,
            0,
            GrandStrategy::Science,
            &cities,
            false,
            false,
            &mut timely_on,
        );
        assert!(
            !timely_on.contains(&"isolationism"),
            "zero domestic same-continent trade routes prunes isolationism"
        );
        assert!(
            timely_on.contains(&"collectivism"),
            "high IZ adjacency selects collectivism in Modern Dark Age, got {timely_on:?}"
        );
    }

    #[test]
    fn automated_workforce_and_cyber_warfare_fire_in_information_dark_age() {
        let (mut g, cap) = dark_age_fixture(7);
        g.cities.get_mut(&cap).unwrap().loyalty = 100.0;
        g.cities.get_mut(&cap).unwrap().queue = vec![Item::Project {
            project: crate::name!("launch_earth_satellite"),
        }];
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("arena"));
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
        let pos = g.cities[&cap].pos;
        for _ in 0..3 {
            g.spawn_unit("tank", 0, pos);
        }
        g.board_written();

        let mut on = AdvancedAi::new();
        on.enable_dark_age_cards_price_the_board();
        let cities = vec![cap];
        let mut timely = Vec::new();
        on.apply_priced_dark_age_cards(
            &g,
            0,
            GrandStrategy::Conquest,
            &cities,
            true,
            true,
            &mut timely,
        );
        assert!(
            timely.contains(&"automated_workforce"),
            "safe loyalty/amenity project city selects automated_workforce, got {timely:?}"
        );
        assert!(
            timely.contains(&"cyber_warfare"),
            "Information-era major war selects cyber_warfare, got {timely:?}"
        );
    }

    #[test]
    fn disinformation_campaign_fires_with_two_broadcast_centers() {
        let (mut g, cap) = dark_age_fixture(7);
        let second = g.found_city_for(0, crate::hex::offset_to_axial(12, 8), None);
        for cid in [cap, second] {
            g.cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("broadcast_center"));
        }
        g.victory_conditions.diplomatic = true;
        g.board_written();

        let mut on = AdvancedAi::new();
        on.enable_dark_age_cards_price_the_board();
        let cities = vec![cap, second];
        let mut timely = Vec::new();
        on.apply_priced_dark_age_cards(
            &g,
            0,
            GrandStrategy::Diplomacy,
            &cities,
            false,
            false,
            &mut timely,
        );
        assert!(
            timely.contains(&"disinformation_campaign"),
            "2 Broadcast Centers on Diplomacy seat select disinformation_campaign, got {timely:?}"
        );
    }
}
