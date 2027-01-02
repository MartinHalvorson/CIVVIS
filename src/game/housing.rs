//! Housing: how much of it a city has, and what that does to its growth. What
//! its water, buildings, districts, improvements, cards and government each
//! give is in `housing/sources.rs`.

use super::*;

mod sources;

#[cold]
#[inline(never)]
fn stored_city_matches_fields(stored: &City, city: &City) -> bool {
    stored.owner == city.owner
        && stored.pos == city.pos
        && stored.is_capital == city.is_capital
        && stored.palace == city.palace
        && stored.encampment_pillaged == city.encampment_pillaged
        && stored.buildings == city.buildings
        && stored.pillaged_buildings == city.pillaged_buildings
        && stored.ruined == city.ruined
        && stored.districts.0 == city.districts.0
        && stored.wonders == city.wonders
        && stored.owned_tiles == city.owned_tiles
        && stored.pressure == city.pressure
        && stored.products == city.products
        && stored.keepsakes == city.keepsakes
}

impl Game {
    /// Mohenjo-Daro's Suzerain bonus: every city of `pid` has fresh water.
    /// The one thing [`Self::city_site_water`] reads that is not the site's
    /// own ground.
    pub(crate) fn mohenjo_daro_waters_every_city(&self, pid: usize) -> bool {
        self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Mohenjo-Daro")
    }

    /// Water a ship may enter, a lake's included. Under Sea Ice there is none.
    #[inline]
    pub(crate) fn is_open_water(&self, tile: &Tile) -> bool {
        self.rules.is_water(tile) && self.rules.is_passable(tile)
    }

    /// Open water that is no lake.
    #[inline]
    pub(crate) fn is_open_sea(&self, tile: &Tile) -> bool {
        [crate::name!("coast"), crate::name!("ocean")].contains(&tile.terrain)
            && self.rules.is_passable(tile)
    }

    /// Water that makes the land beside it coastal (`Plot::IsCoastalLand`): the open
    /// sea, and a lake that is a Natural Wonder. The game asks for a body of 10 plots,
    /// and the Dead Sea has the size of the land it was laid on.
    #[inline]
    pub(crate) fn makes_a_coast(&self, tile: &Tile) -> bool {
        self.is_open_sea(tile)
            || tile
                .feature
                .is_some_and(|feature| self.rules.features[feature].lake)
    }

    /// Whether one of the plots beside `pos` is what `wanted` asks for.
    #[inline]
    pub(crate) fn plot_borders(&self, pos: Pos, wanted: impl Fn(&Tile) -> bool) -> bool {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return false;
        };
        let tiles = self.map.tiles.values().as_slice();
        match self.map.cached_neighbor_indices() {
            Some(adj) => (adj[index].as_slice().iter()).any(|&n| wanted(&tiles[n as usize])),
            None => (self.map.neighbor_indices(index).as_slice().iter())
                .any(|&n| wanted(&tiles[n as usize])),
        }
    }

    #[inline]
    pub(crate) fn city_site_water_indexed(
        &self,
        pos: Pos,
        index: usize,
        mohenjo_daro: bool,
    ) -> (bool, bool) {
        let tiles = self.map.tiles.values().as_slice();
        let center = &tiles[index];
        let observed_fresh = if self.observed_fresh_water.is_empty() {
            None
        } else {
            self.observed_fresh_water.get(&pos).copied()
        };
        // The host's answer is the plot's own. Mohenjo-Daro waters the city on
        // top of it: `housing_from_water` 5 on plots that answer false.
        let mut fresh = mohenjo_daro || observed_fresh.unwrap_or_else(|| center.has_river());
        let need_fresh_nbr = observed_fresh.is_none() && !fresh;
        let mut coastal = false;
        let fallback_nbrs;
        let nbrs = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(index);
                fallback_nbrs.as_slice()
            }
        };
        for &n in nbrs {
            let t = &tiles[n as usize];
            if need_fresh_nbr && !fresh && self.rules.is_fresh_water_source(t) {
                fresh = true;
            }
            if !coastal && self.makes_a_coast(t) {
                coastal = true;
            }
            if coastal && (!need_fresh_nbr || fresh) {
                break;
            }
        }
        (fresh, coastal)
    }

    /// Whether an existing or prospective city centre stands on fresh water,
    /// and whether it is coastal.
    ///
    /// Both decide the housing floor. Keeping this at a position instead of
    /// only on [`City`] lets settlement scoring ask the same question before
    /// founding, including the host's observed `Plot:IsFreshWater()` result.
    pub(crate) fn city_site_water(&self, pid: usize, pos: Pos) -> (bool, bool) {
        let index = self
            .map
            .tiles
            .index_of(pos)
            .expect("tile position outside the world map");
        let (mut fresh, coastal) = self.city_site_water_indexed(pos, index, false);
        if !fresh && self.mohenjo_daro_waters_every_city(pid) {
            fresh = true;
        }
        (fresh, coastal)
    }

    /// Whether the city centre stands on fresh water, and whether it is
    /// coastal. Both decide the housing floor, and an Aqueduct's whole worth
    /// is the gap between the two floors — so the test lives in one place and
    /// `city_housing` reads it from here.
    pub(super) fn city_water(&self, city: &City) -> (bool, bool) {
        self.city_site_water(city.owner, city.pos)
    }

    /// `BBG_FERTILITY_HOUSING_MODIFIER`, the league's Fertility Rites: Housing where
    /// the City Center's own plot has no fresh water.
    fn pantheon_dry_city_housing(&self, city: &City) -> f64 {
        let housing = self.pantheon_effect(city.owner, crate::name!("dry_city_housing"));
        if housing == 0.0 {
            return 0.0;
        }
        let site = self.map.tiles.index_of(city.pos);
        let watered = site.is_some_and(|i| self.city_site_water_indexed(city.pos, i, false).0);
        if watered {
            0.0
        } else {
            housing
        }
    }

    /// The housing a city centre carries before any building, improvement or
    /// district adds to it: fresh water 5, coastal 3, otherwise 2, and an
    /// Aqueduct raises the floor to 7 on fresh water or 6 without it (Civ 6).
    pub(crate) fn city_housing_floor(fresh: bool, coastal: bool, has_aqueduct: bool) -> f64 {
        if has_aqueduct {
            if fresh {
                7.0
            } else {
                6.0
            }
        } else if fresh {
            5.0
        } else if coastal {
            3.0
        } else {
            2.0
        }
    }

    /// Housing headroom: what the city may still grow into before
    /// `housing_growth_mult` starts throttling it. Negative once population
    /// has overrun the ceiling.
    pub fn city_housing_headroom(&self, city: &City) -> f64 {
        self.city_housing(city) - city.pop as f64
    }

    pub fn city_housing(&self, city: &City) -> f64 {
        // A mirrored board reads the host's ceiling: the mirror stores
        // `host - model` here, so the number beside population is the one the
        // host grows against, while a planned building still moves it by its
        // modeled amount. Empty on a native game.
        let adj = if self.observed_city_housing_adjustments.is_empty() {
            0.0
        } else {
            self.observed_city_housing_adjustments
                .get(&city.id)
                .copied()
                .unwrap_or(0.0)
        };
        self.city_housing_sources(city).total() + adj + self.exp_gift_housing(city.owner)
    }

    /// Where this city's housing comes from, in the categories the host reports.
    ///
    /// ⚠⚠ THE HOST HAS ALWAYS EXPORTED ITS OWN BREAKDOWN AND WE COMPARED ONLY
    /// THE TOTAL. Every `state` record carries `housing_from_water`,
    /// `_buildings`, `_districts`, `_improvements`, `_civics`, `_great_people`,
    /// `_great_works` and `_starting_era`, and they sum exactly to `housing`.
    /// `civ6_yield_drift.py` compared one number against one number, so a
    /// persistent ±2 in Rome was a mystery for as long as it stood rather than a
    /// named category, and the live bridge's per-turn correction hid it
    /// everywhere except the instrument nobody could act on.
    ///
    /// The arithmetic here is exactly `city_housing`'s former body with each
    /// term written to a named field instead of one accumulator, so the total
    /// cannot drift from the parts — `city_housing` now derives from this.
    ///
    /// Two mappings are worth stating because they are not one-to-one:
    ///
    /// * **The Aqueduct counts as WATER to the host, not as a district.** An
    ///   Aqueduct grants its city fresh water, so Civilization VI folds its
    ///   lift into `housing_from_water` and leaves `housing_from_districts` to
    ///   the Neighborhoods and the rest. This was written the other way round
    ///   first, and the per-source comparison found it within one run: every
    ///   aqueduct city reported `districts` and `water` wrong by exactly equal
    ///   and opposite amounts, and those amounts were exactly the aqueduct
    ///   lifts this ruleset gives — +2 fresh, +3 coastal, +4 dry. A total-only
    ///   comparison could not have seen it at all, because the total was right.
    /// * **`other` has no host counterpart.** Resource industries and the
    ///   government's wall-level housing are CIVVIS terms with nowhere to go in
    ///   the host's list. They are reported separately rather than hidden
    ///   inside a category the host also fills, because a category that mixes
    ///   comparable and incomparable terms cannot be compared at all.
    pub fn city_housing_sources(&self, city: &City) -> HousingSources {
        // The citizen plan and the growth and production forecasts often
        // price the same city. Only the stored city can use its id as a key
        // in `memo.housing` / `kept_housing_sources`, since a projected
        // city may carry that id with a different set of plots or buildings.
        // A policy trace needs every original lookup.
        if self.query_memo.policy_reads_on.get() {
            return self.city_housing_sources_uncached(city);
        }
        let is_stored_city = self.cities.get(&city.id).is_some_and(|stored| {
            std::ptr::eq(stored, city) || stored_city_matches_fields(stored, city)
        });
        if is_stored_city {
            if let Some(cached) = self.memo.housing.get(&city.id) {
                return cached;
            }
            if let Some(kept) = self.kept_housing_sources(city) {
                self.memo.housing.keep(city.id, kept);
                return kept;
            }
        }
        let sources = self.city_housing_sources_uncached(city);
        if is_stored_city {
            self.memo.housing.keep(city.id, sources);
            self.keep_housing_sources(city, sources);
        }
        sources
    }

    /// Housing left (Housing minus Population) throttles growth at the three
    /// shipped steps: `CITY_HOUSING_LEFT_50PCT_GROWTH` 1,
    /// `CITY_HOUSING_LEFT_25PCT_GROWTH` 0 and `CITY_HOUSING_LEFT_ZERO_GROWTH`
    /// -4. GetHousingGrowthModifier still pays a quarter at -4 and stops
    /// below it (population 17, Housing 13 in civvis-t11-20261212T002226Z).
    pub(crate) fn housing_growth_mult(headroom: f64) -> f64 {
        if headroom >= 2.0 {
            1.0
        } else if headroom >= 1.0 {
            0.5
        } else if headroom >= -4.0 {
            0.25
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod sweep_tests;

#[cfg(test)]
mod belief_housing_key_tests {
    use super::*;

    fn capital_of_seat_zero(seed: u64) -> (Game, u32) {
        let mut game = Game::new_full(2, 24, 16, seed, 200, 0, false);
        let mut cities = Vec::new();
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            let city = game.found_city_for(pid, game.units[&settler].pos, None);
            game.remove_unit(settler);
            cities.push(city);
        }
        (game, cities[0])
    }

    /// The proxy game that found it: a rival city with a Shrine whose
    /// majority faith flipped to one with Feed the World inside a turn, no
    /// tile written in between, kept reading the old faith's housing.
    #[test]
    fn a_city_whose_faith_changes_reads_the_new_faiths_belief_housing() {
        let plain = "Plain Faith".to_string();
        let fed = "Fed Faith".to_string();
        for seed in 91_760..91_776u64 {
            let (mut game, city) = capital_of_seat_zero(seed);
            game.players[0].religion = Some(plain.clone());
            game.players[0].religion_beliefs = Vec::new();
            game.players[1].religion = Some(fed.clone());
            game.players[1].religion_beliefs = vec![crate::name!("feed_the_world")];
            let center = game.cities[&city].pos;
            let site = game.cities[&city]
                .owned_tiles
                .iter()
                .copied()
                .find(|pos| {
                    *pos != center
                        && game.map.tiles[pos].district.is_none()
                        && game.map.tiles[pos].wonder.is_none()
                })
                .unwrap();
            let tile = game.map.tiles.get_mut(&site).unwrap();
            tile.district = Some(crate::name!("holy_site"));
            tile.improvement = None;
            tile.pillaged = false;
            let stored = game.cities.get_mut(&city).unwrap();
            stored.districts.insert(crate::name!("holy_site"), site);
            stored
                .buildings
                .extend([crate::name!("shrine"), crate::name!("temple")]);
            stored.pressure.insert(plain.clone(), 145.0);
            stored.pressure.insert(fed.clone(), 7.0);
            let before = game.city_housing_sources(&game.cities[&city]);
            assert_eq!(
                before,
                game.city_housing_sources_uncached(&game.cities[&city]),
                "seed {seed}"
            );

            let stored = game.cities.get_mut(&city).unwrap();
            stored.pressure.insert(plain.clone(), 108.0);
            stored.pressure.insert(fed.clone(), 227.0);
            let after = game.city_housing_sources(&game.cities[&city]);
            assert_eq!(
                after,
                game.city_housing_sources_uncached(&game.cities[&city]),
                "seed {seed}: the cache kept the old faith's housing"
            );
            assert_eq!(after.buildings, before.buildings + 4.0, "seed {seed}");
        }
    }
}
