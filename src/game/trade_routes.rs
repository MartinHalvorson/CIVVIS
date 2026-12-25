//! Trade routes: establishing, pricing, running and cancelling them.
//!
//! Whether a route can be established (`validate_trade_route_destination`,
//! `can_establish_trade_route`), the `do_trade_route` order, a route's
//! duration, yields and district/Trading Post/Trading Dome gold, the cities
//! it passes, the turn's `process_routes`, and recalling or cancelling
//! routes.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::sync::OnceLock;

use super::*;

struct TradeRouteNames {
    campus: Name,
    holy_site: Name,
    theater_square: Name,
    entertainment_complex: Name,
    water_park: Name,
    encampment: Name,
    industrial_zone: Name,
    commercial_hub: Name,
    harbor: Name,
    government_plaza: Name,
    diplomatic_quarter: Name,
    incoming_trade_food: Name,
    own_trading_post_route_gold: Name,
    free_trading_posts: Name,
    feitoria: Name,
    trading_dome: Name,
    market: Name,
    lighthouse: Name,
    gilded_vault: Name,
    route_district_gold_multiplier: Name,
}

#[inline]
fn fmt_usize_stack(mut n: usize, buf: &mut [u8; 20]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    std::str::from_utf8(&buf[i..]).expect("ASCII decimal digits")
}

impl TradeRouteNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<TradeRouteNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            campus: crate::name!("campus"),
            holy_site: crate::name!("holy_site"),
            theater_square: crate::name!("theater_square"),
            entertainment_complex: crate::name!("entertainment_complex"),
            water_park: crate::name!("water_park"),
            encampment: crate::name!("encampment"),
            industrial_zone: crate::name!("industrial_zone"),
            commercial_hub: crate::name!("commercial_hub"),
            harbor: crate::name!("harbor"),
            government_plaza: crate::name!("government_plaza"),
            diplomatic_quarter: crate::name!("diplomatic_quarter"),
            incoming_trade_food: crate::name!("incoming_trade_food"),
            own_trading_post_route_gold: crate::name!("own_trading_post_route_gold"),
            free_trading_posts: crate::name!("free_trading_posts"),
            feitoria: crate::name!("feitoria"),
            trading_dome: crate::name!("trading_dome"),
            market: crate::name!("market"),
            lighthouse: crate::name!("lighthouse"),
            gilded_vault: crate::name!("gilded_vault"),
            route_district_gold_multiplier: crate::name!("route_district_gold_multiplier"),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct TradingPostRouteCtx {
    pub(super) own_post_gold: f64,
    pub(super) free_own_posts: bool,
    pub(super) has_foreign_posts: bool,
    pub(super) foreign_post_gold: f64,
}

impl Game {
    /// Foreign Trade, leader abilities and trade buildings grant route slots.
    /// Commercial Hubs and Harbors unlock their respective trade building.
    pub fn trade_capacity(&self, pid: usize) -> i64 {
        if let Some(capacity) = self.observed_trade_capacity.get(&pid) {
            return *capacity;
        }
        let p = &self.players[pid];
        // TRAIT_JOAO_TRADE_ROUTE_ON_MEET grants one slot on first contact
        // with each major. The permanent contact set remembers even an
        // eliminated rival. In civvis-t11-20261208T225622Z Portugal has a
        // slot on t15, six turns before Foreign Trade unlocks the Trader.
        let contacts = if self.owns_civ_unique(pid, "Portugal")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_JOAO_III")
        {
            p.met
                .iter()
                .filter(|&&other| {
                    other != pid
                        && self.players.get(other).is_some_and(|player| {
                            !player.is_minor && !player.is_barbarian && !player.is_free_city
                        })
                })
                .count() as i64
        } else {
            0
        };
        let leader_routes = contacts
            + self.golden_age_trade_routes(pid)
            + self.pax_britannica_trade_routes(pid)
            + self.satrapies_trade_routes(pid)
            + self.drake_trade_routes(pid)
            + self.founder_of_carthage_trade_routes(pid)
            + self.nihithaw_trade_routes(pid);
        let tree_capacity = self.tree_effect(pid, "trade_route_capacity") as i64;
        if tree_capacity <= 0 {
            return leader_routes;
        }
        let names = TradeRouteNames::get();
        let has_carthage = self.grants_city_state_unique_bonus(pid, "Carthage");
        let mut cap = tree_capacity + leader_routes;
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
                // Market and Lighthouse are the same either/or capacity tier.
                // This follows the installed rules database: both attach
                // MODIFIER_PLAYER_ADJUST_TRADE_ROUTE_CAPACITY, while the base
                // Commercial Hub and Harbor district rows attach no such modifier.
                if self.city_has_active_building_family(city, names.market)
                    || self.city_has_active_building_family(city, names.lighthouse)
                {
                    cap += 1;
                }
                // The Owls of Minerva Gilded Vault is the explicit exception: a
                // Harbor in the same city grants one additional route.
                if !city.buildings.is_empty()
                    && city.buildings.iter().any(|&building| {
                        building == names.gilded_vault
                            && (city.pillaged_buildings.is_empty()
                                || !city.pillaged_buildings.contains(&building))
                            && self.building_district_is_active(city, building)
                    })
                    && self.city_has_district_family(city, names.harbor)
                {
                    cap += self.rules.buildings[names.gilded_vault]
                        .effects
                        .get("harbor_trade_route_capacity")
                        .copied()
                        .unwrap_or(0.0) as i64;
                }
                if has_carthage && self.city_has_active_district_family(city, names.encampment) {
                    cap += 1;
                }
            }
        });
        if self.cities.player_has_any_wonder(pid) {
            cap += self.empire_wonder_effect(pid, crate::name!("trade_route_capacity")) as i64;
        }
        if !p.policies.is_empty()
            || !p.attached_modifiers.is_empty()
            || self.query_memo.policy_reads_on.get()
        {
            cap += self.policy_effect(pid, crate::name!("policy_trade_route_capacity")) as i64;
        }
        cap += self.gov_effects(pid).trade_route_capacity as i64;
        if !p.counters.is_empty() {
            cap += p
                .counters
                .rules()
                .get("great_person_trade_capacity")
                .copied()
                .unwrap_or(0);
        }
        if !self.active_congress_effects.is_empty() {
            let mut pid_buf = [0u8; 20];
            if self.congress_effect_active("trade_policy", "A", fmt_usize_stack(pid, &mut pid_buf))
            {
                cap += 1;
            }
        }
        cap
    }

    pub fn active_routes(&self, pid: usize) -> i64 {
        self.routes.iter().filter(|r| r.owner == pid).count() as i64
    }

    /// TRADE_ROUTE_TURN_DURATION_BASE and Eras_XP2.TradeRouteMinimumEndTurnChange.
    /// Online halves the minimum, while the Trader still moves one tile per turn.
    fn trade_route_minimum(speed: GameSpeed, world_era: usize) -> u32 {
        let extra = match world_era {
            0 | 1 => 0,
            2 | 3 => 10,
            4..=6 => 20,
            _ => 30,
        };
        (20 + extra) * speed.cost_percent() / 100
    }

    /// The first complete round trip strictly beyond the current minimum.
    pub(crate) fn trade_route_duration(&self, one_way_distance: u32, world_era: usize) -> u32 {
        let minimum = Self::trade_route_minimum(self.game_speed, world_era);
        Self::round_trip_duration(one_way_distance, minimum)
    }

    fn round_trip_duration(one_way_distance: u32, minimum: u32) -> u32 {
        let round_trip = one_way_distance.max(1).saturating_mul(2);
        round_trip.saturating_mul(minimum / round_trip + 1)
    }

    /// A route due home this turn completed its last step in the old era.
    /// A later return must clear the new minimum. For an unchanged path,
    /// the difference between the two durations is exactly the extra laps.
    /// This preserves the original departure even across multiple era changes.
    pub(super) fn extend_trade_routes_for_era(&mut self, previous: usize) {
        let old = Self::trade_route_minimum(self.game_speed, previous);
        let new = Self::trade_route_minimum(self.game_speed, self.world_era);
        if new <= old {
            return;
        }
        let mut routes = std::mem::take(&mut self.routes);
        for route in &mut routes {
            if route.ends <= self.turn {
                continue;
            }
            let (Some(a), Some(b)) = (self.cities.get(&route.origin), self.cities.get(&route.dest))
            else {
                continue;
            };
            let steps = self.trader_steps(a.pos, b.pos);
            let before = Self::round_trip_duration(steps, old);
            // A mirrored route has a placeholder deadline beyond the game.
            if route.ends - self.turn > before {
                continue;
            }
            let after = Self::round_trip_duration(steps, new);
            route.ends = route.ends.saturating_add(after - before);
        }
        self.routes = routes;
    }

    /// Origin yields from the destination's districts and governor.
    pub fn route_yields(&self, dest: u32, domestic: bool) -> Yields {
        self.route_yields_for_city(&self.cities[&dest], domestic)
    }

    pub(super) fn route_yields_for_city(&self, city: &City, domestic: bool) -> Yields {
        let names = TradeRouteNames::get();
        let mut ys = Yields::default();
        if domestic {
            // City center
            ys.food += 1.0;
            ys.production += 1.0;

            // SURPLUS_LOGISTICS_TRADE_ROUTE_FOOD is Domestic=1. Count it
            // here so a preview and the origin's food budget see it too.
            if !self.players[city.owner].governor_roster.is_empty() {
                ys.food += self.governor_effect(city.owner, city.id, names.incoming_trade_food);
            }
        } else {
            ys.gold += 3.0;
        }
        // Every completed destination district pays its row, PILLAGED OR NOT:
        // Rome's pillaged Holy Site and Campus kept paying Cumae's domestic
        // route "+6 from Outgoing Trade Routes" for t81-95 of run
        // civvis-20260816T200454Z (the model, skipping them, read +4/+5), and
        // the ledger fell back into step exactly as each was repaired.
        if !city.districts.is_empty() {
            let by_table = super::city::BuildingYieldTable::get(&self.rules);
            for (d, _) in city.districts.iter() {
                let fam = by_table.district_family_of(*d);
                if fam == names.campus {
                    if domestic {
                        ys.food += 1.0;
                    } else {
                        ys.science += 1.0;
                    }
                } else if fam == names.holy_site {
                    if domestic {
                        ys.food += 1.0;
                    } else {
                        ys.faith += 1.0;
                    }
                } else if fam == names.theater_square {
                    if domestic {
                        ys.food += 1.0;
                    } else {
                        ys.culture += 1.0;
                    }
                } else if fam == names.entertainment_complex || fam == names.water_park {
                    ys.food += 1.0;
                } else if fam == names.encampment || fam == names.industrial_zone {
                    ys.production += 1.0;
                } else if fam == names.commercial_hub || fam == names.harbor {
                    if domestic {
                        ys.production += 1.0;
                    } else {
                        ys.gold += 3.0;
                    }
                } else if fam == names.government_plaza {
                    if domestic {
                        ys.food += 1.0;
                        ys.production += 1.0;
                    } else {
                        ys.gold += 2.0;
                    }
                } else if fam == names.diplomatic_quarter {
                    if domestic {
                        ys.food += 1.0;
                        ys.production += 1.0;
                    } else {
                        ys.culture += 1.0;
                    }
                }
            }
        }
        ys
    }

    /// Origin yields that depend on both the route owner and destination.
    /// This keeps Great Person modifiers visible to city processing, AI route
    /// valuation, and any future preview/UI consumer through one calculation.
    pub fn trade_route_yields(&self, owner: usize, dest: u32) -> Yields {
        let city = &self.cities[&dest];
        self.trade_route_yields_for_city(owner, city, city.owner == owner)
    }

    /// The same from a known origin, with what the origin's own land adds to
    /// a route abroad.
    pub(crate) fn trade_route_yields_from(&self, owner: usize, origin: u32, dest: u32) -> Yields {
        let mut yields = self.trade_route_yields(owner, dest);
        let dest = &self.cities[&dest];
        if let Some(origin) = self.cities.get(&origin) {
            if dest.owner != owner {
                yields.gold += self.origin_land_route_gold(origin);
            }
            yields = self.with_leader_route_yields(origin, dest, yields);
        }
        yields
    }

    pub(super) fn trade_route_yields_for_city(
        &self,
        owner: usize,
        city: &City,
        domestic: bool,
    ) -> Yields {
        let names = TradeRouteNames::get();
        let mut yields = self.route_yields_for_city(city, domestic);
        let player = &self.players[owner];
        if !domestic {
            // Gathering Storm ships city-state `SEND_TRADE_ROUTE_BONUS` rows,
            // but the host does not apply those rows to origin route yields.
            // Keep this absent for host parity; Sovereignty A consequently has
            // no route-yield change in the installed game either.
            yields.gold += city.great_person_foreign_route_gold;
            // A Feitoria belongs to the foreign destination rather than the
            // route's origin. Every Portuguese international route arriving
            // at that city receives its production-and-gold contract bonus.
            if player.civ == "Portugal" {
                let feitorias = city
                    .owned_tiles
                    .iter()
                    .filter(|position| {
                        let tile = &self.map.tiles[position];
                        tile.improvement == Some(names.feitoria) && !tile.pillaged
                    })
                    .count() as f64;
                let effects = &self.rules.improvements[names.feitoria].effects;
                yields.gold +=
                    feitorias * effects.get("foreign_route_gold").copied().unwrap_or(0.0);
                yields.production += feitorias
                    * effects
                        .get("foreign_route_production")
                        .copied()
                        .unwrap_or(0.0);
            }
        }
        if !player.counters.is_empty() {
            let gp_strategic_gold = player
                .counters
                .get("great_person:strategic_destination_trade_gold")
                .copied()
                .unwrap_or(0) as f64;
            if gp_strategic_gold != 0.0 {
                yields.gold +=
                    gp_strategic_gold * self.city_connected_strategic_resources(city) as f64;
            }
        }
        yields
    }

    /// Samarkand: each unpillaged Trading Dome in the origin city adds one
    /// Gold to that city's outgoing international routes.
    #[cfg(test)]
    pub(super) fn trading_dome_origin_route_gold(&self, origin: u32) -> f64 {
        self.trading_dome_origin_route_gold_for_city(&self.cities[&origin])
    }

    pub(super) fn trading_dome_origin_route_gold_for_city(&self, city: &City) -> f64 {
        if !self.trading_dome_stands() {
            return 0.0;
        }
        let dome = TradeRouteNames::get().trading_dome;
        let tiles = self.map.tiles.values().as_slice();
        let count = city
            .owned_tiles
            .iter()
            .filter(|&&position| {
                let tile = self
                    .map
                    .tiles
                    .index_of(position)
                    .map(|i| &tiles[i])
                    .unwrap_or_else(|| &self.map.tiles[&position]);
                !tile.pillaged && tile.improvement == Some(dome)
            })
            .count();
        if count == 0 {
            return 0.0;
        }
        count as f64
            * self.rules.improvements[dome]
                .effects
                .get("international_trade_gold_at_origin")
                .copied()
                .unwrap_or(0.0)
    }

    /// Improved strategic-resource copies controlled by one city. Great
    /// Person trade effects count copies at the destination, not empire-wide
    /// access or resources imported through diplomacy.
    pub(super) fn city_connected_strategic_resources(&self, city: &City) -> usize {
        let tiles = self.map.tiles.values().as_slice();
        city.owned_tiles
            .iter()
            .filter(|&&position| {
                let tile = self
                    .map
                    .tiles
                    .index_of(position)
                    .map(|i| &tiles[i])
                    .unwrap_or_else(|| &self.map.tiles[&position]);
                let Some(resource) = tile.resource else {
                    return false;
                };
                let Some(spec) = self.rules.resources.get_interned(resource) else {
                    return false;
                };
                spec.class == "strategic"
                    && self.tile_connects_resource(tile, resource, position == city.pos)
            })
            .count()
    }

    fn validate_trade_route_destination(
        &self,
        pid: usize,
        origin: u32,
        dest: u32,
    ) -> Result<(), String> {
        let origin_city = self
            .cities
            .get(&origin)
            .filter(|city| city.owner == pid)
            .ok_or_else(|| "route must originate in one of your cities".to_string())?;
        let dc = self
            .cities
            .get(&dest)
            .ok_or_else(|| "no such city".to_string())?;
        if dest == origin {
            return Err("destination is the origin".into());
        }
        if self.is_at_war(pid, dc.owner) {
            return Err("cannot trade with an enemy".into());
        }
        if !self.blocked_trade_routes.is_empty()
            && self
                .blocked_trade_routes
                .contains(&(origin_city.pos, dc.pos))
        {
            return Err("host rejected that trade route".into());
        }
        if !self.active_congress_effects.is_empty() && self.trade_ban_covers(pid, dc.owner) {
            let mut pid_buf = [0u8; 20];
            let mut dest_buf = [0u8; 20];
            if self.congress_effect_active("trade_policy", "B", fmt_usize_stack(pid, &mut pid_buf))
                || self.congress_effect_active(
                    "trade_policy",
                    "B",
                    fmt_usize_stack(dc.owner, &mut dest_buf),
                )
            {
                return Err("World Congress embargoes that trade route".into());
            }
        }
        // The native chooser's CanStartRoute offers account for extended
        // range and trading posts. A current offer for this exact pair is
        // stronger evidence than the search of `trade_routes/range.rs`.
        if !self.observed_route_options.contains_key(&(origin, dest)) {
            if !self.trade_route_reaches(pid, origin_city.pos, dc.pos) {
                return Err("destination out of range".into());
            }
            // `TRAIT_FORBID_INTERNATIONAL_LAND_ROUTES`: Portugal trades abroad
            // from shore to shore, and a Harbor is a shore.
            if dc.owner != pid
                && self.owns_civ_unique(pid, "Portugal")
                && ![origin_city, dc].into_iter().all(|city| {
                    self.embarkation_facility_at(city.pos)
                        || self.city_has_district_family(city, crate::name!("harbor"))
                })
            {
                return Err("Portugal trades abroad between coastal cities only".into());
            }
        }
        // TradeRouteChooser.lua:227 asks CanStartRoute for a directed
        // city pair. Firaxis offers a destination already served from a
        // different city, including our own capital.
        if self
            .routes
            .iter()
            .any(|route| route.owner == pid && route.origin == origin && route.dest == dest)
        {
            return Err("route already active".into());
        }
        Ok(())
    }

    /// Whether this empire could legally assign an available Trader from the
    /// given origin to the destination. Capacity and the unit itself are
    /// intentionally excluded so AI planning can count concrete route
    /// opportunities before deciding how many Traders to build.
    pub(crate) fn can_establish_trade_route(&self, pid: usize, origin: u32, dest: u32) -> bool {
        self.validate_trade_route_destination(pid, origin, dest)
            .is_ok()
    }

    /// Whether this idle Trader may transfer to `to`: it stands in one of our
    /// cities with movement left, and `to` is another of them. A Trader linked
    /// to an escort may not, as for an airlift: the escort's next step would
    /// pull it back across the map. Civilians already in `to` do not refuse
    /// it: recorded live games show Traders on one plot with Builders,
    /// Settlers and other Traders.
    pub(crate) fn can_transfer_trader(&self, pid: usize, uid: u32, to: u32) -> bool {
        let Some(unit) = self
            .units
            .get(&uid)
            .filter(|unit| unit.owner == pid && unit.kind == "trader" && unit.moves_left > 0.0)
            .filter(|unit| unit.linked_to.is_none())
        else {
            return false;
        };
        let ours = |cid: &u32| self.cities.get(cid).is_some_and(|city| city.owner == pid);
        self.city_at(unit.pos)
            .is_some_and(|from| from != to && ours(&from))
            && ours(&to)
    }

    pub(super) fn do_transfer_trader(
        &mut self,
        pid: usize,
        uid: u32,
        to: u32,
    ) -> Result<(), String> {
        self.own_unit(pid, uid)?;
        if !self.can_transfer_trader(pid, uid, to) {
            return Err("only an unlinked Trader with movement left, in one of your cities, can transfer to another of them".into());
        }
        let there = self.cities[&to].pos;
        self.relocate(uid, there);
        self.units.get_mut(&uid).unwrap().moves_left = 0.0;
        Ok(())
    }

    pub(super) fn do_trade_route(&mut self, pid: usize, uid: u32, dest: u32) -> Result<(), String> {
        let u = self.own_unit(pid, uid)?;
        if u.kind != "trader" {
            return Err("only traders run routes".into());
        }
        let origin = self
            .city_at(u.pos)
            .filter(|cid| self.cities[cid].owner == pid)
            .ok_or_else(|| "trader must be in one of your cities".to_string())?;
        self.validate_trade_route_destination(pid, origin, dest)?;
        if self.active_routes(pid) >= self.trade_capacity(pid) {
            return Err("no trading capacity".into());
        }
        // On a native board the host owns the roads. Firaxis lays them as
        // the Trader travels; painting the full route now makes later orders
        // on this same response rely on roads the host has not built. The
        // pure CIVVIS engine retains its immediate-road trade rule.
        if pid != MIRRORED_SEAT || self.host_observed.is_empty() {
            let level = self.road_level_for(pid);
            self.build_road(self.cities[&origin].pos, self.cities[&dest].pos, level);
        }
        self.claim_nihithaw_land(pid, self.cities[&origin].pos, self.cities[&dest].pos);
        let steps = self.trader_steps(self.cities[&origin].pos, self.cities[&dest].pos);
        let ends = self
            .turn
            .saturating_add(self.trade_route_duration(steps, self.world_era));
        self.routes.push(TradeRoute {
            origin,
            dest,
            owner: pid,
            ends,
        });
        self.remove_unit(uid); // the trader services the route until it ends
        self.plant_ortoo_post(pid, dest);
        Ok(())
    }

    /// The best route the shipped Routes table lets this civilization's
    /// traders lay: Medieval from the Classical era, Industrial and Modern
    /// from their namesake eras (each route's PrereqEra). Railroads are
    /// never trader-laid - they are engineer-built only.
    pub(super) fn road_level_for(&self, pid: usize) -> u8 {
        let level = match self.player_era(pid) {
            era if era >= 5 => 4,
            era if era >= 4 => 3,
            era if era >= 1 => 2,
            _ => 1,
        };
        (level + self.satrapies_road_level(pid)).min(4)
    }

    /// Lay a road of the given route level along a greedy shortest walk
    /// between two cities (traders build roads as they go in Civ 6, and a
    /// later-era route upgrades whatever it passes over, never downgrades).
    pub(super) fn build_road(&mut self, from: Pos, to: Pos, level: u8) {
        let mut cur = from;
        for _ in 0..40 {
            if self
                .map
                .tiles
                .get(&cur)
                .is_some_and(|t| !self.rules.terrains[t.terrain].water && t.road < level)
            {
                if let Some(t) = self.map.tiles.get_mut(&cur) {
                    t.road = level;
                }
            }
            if cur == to {
                break;
            }
            let next = self
                .nbrs(cur)
                .into_iter()
                .filter(|n| self.rules.is_passable(&self.map.tiles[n]))
                .min_by_key(|n| (self.wdist(*n, to), *n));
            match next {
                Some(n) if self.wdist(n, to) < self.wdist(cur, to) => cur = n,
                _ => break,
            }
        }
    }

    /// Reconstruct the deterministic path used when a route lays its road and
    /// return the strongest Panama/Golden Gate district-Gold multiplier it
    /// crosses. TradeRoute remains compact in saves while wonder behavior is
    /// still derived from the actual route geometry.
    pub(super) fn route_district_gold_multiplier(&self, from: Pos, to: Pos) -> f64 {
        // Only a wonder on the walk can lift the multiplier above 1. Until one
        // that can (the Golden Gate Bridge, the Panama Canal) stands anywhere
        // on the map, no walk can find one, and every city's every route paid
        // up to forty steps of it on every derivation of its yields.
        if !self.route_gold_wonder_stands() {
            return 1.0;
        }
        // The walk's first forty tiles: its start and the first 39 steps.
        let walk = self.route_walk(from, to);
        let mut multiplier: f64 = 1.0;
        for current in std::iter::once(from).chain(walk.iter().copied().take(39)) {
            if let Some(wonder) = self.map.tiles[&current].wonder.as_deref() {
                let effects = &self.rules.wonders[wonder].effects;
                if !effects.is_empty() {
                    multiplier = multiplier.max(
                        effects
                            .get_name(crate::name!("route_district_gold_multiplier"))
                            .unwrap_or(1.0),
                    );
                }
            }
        }
        multiplier
    }

    /// The greedy straight walk a route takes from `from` toward `to`: each
    /// step to the passable neighbour nearest `to` (ties to the smaller
    /// position), at most forty steps, stopping on `to` or where no neighbour
    /// is passable. The tiles stepped onto, in order; `from` is not among them.
    ///
    /// ★★ IT WAS WALKED AGAIN FOR EVERY ROUTE ON EVERY DERIVATION OF A CITY'S
    /// YIELDS: `trading_post_route_gold` always, `route_district_gold_multiplier`
    /// once a Golden Gate Bridge or Panama Canal stands. Forty steps of six
    /// passability reads and six wrapped distances each, about 1.8% of a
    /// site game under `add_trade_route_yields`. The walk reads only the map
    /// (passability) and the two ends, so it is kept by its ends for as long
    /// as the tile grid's epoch stands; any write to any tile drops every
    /// kept walk, and a cloned game starts with none (`QueryCache::clone`).
    pub(super) fn route_walk(&self, from: Pos, to: Pos) -> std::sync::Arc<[Pos]> {
        let epoch = self.map.tiles.epoch();
        {
            let kept = self.query_memo.route_walks.borrow();
            if kept.0 == epoch {
                if let Some(walk) = kept.1.get(&(from, to)) {
                    return walk.clone();
                }
            }
        }
        let walk: std::sync::Arc<[Pos]> = self.route_walk_uncached(from, to).into();
        let mut kept = self.query_memo.route_walks.borrow_mut();
        if kept.0 != epoch {
            kept.1.clear();
            kept.0 = epoch;
        }
        kept.1.insert((from, to), walk.clone());
        walk
    }

    /// `route_walk`, walked.
    pub(super) fn route_walk_uncached(&self, from: Pos, to: Pos) -> Vec<Pos> {
        let mut current = from;
        let mut walk = Vec::new();
        let tiles = self.map.tiles.values().as_slice();
        if let (Some(adj), Some(mut cur_idx)) = (
            self.map.cached_neighbor_indices(),
            self.map.tiles.index_of(from),
        ) {
            for _ in 0..40 {
                if current == to {
                    break;
                }
                let mut best: Option<(usize, i32, Pos)> = None;
                for &nb in adj[cur_idx].as_slice() {
                    let nidx = nb as usize;
                    let tile = &tiles[nidx];
                    if !self.rules.is_passable(tile) {
                        continue;
                    }
                    let pos = tile.pos;
                    let dist = self.wdist(pos, to);
                    if best.is_none_or(|(_, bd, bp)| (dist, pos) < (bd, bp)) {
                        best = Some((nidx, dist, pos));
                    }
                }
                let Some((next_idx, _, next_pos)) = best else {
                    break;
                };
                cur_idx = next_idx;
                current = next_pos;
                walk.push(current);
            }
            return walk;
        }
        for _ in 0..40 {
            if current == to {
                break;
            }
            let Some(next) = self
                .nbrs(current)
                .into_iter()
                .filter(|position| self.rules.is_passable(&self.map.tiles[position]))
                .min_by_key(|position| (self.wdist(*position, to), *position))
            else {
                break;
            };
            current = next;
            walk.push(current);
        }
        walk
    }

    /// Gold a route earns from the Trading Posts it passes through, as the
    /// shipped rules pay it.
    ///
    /// Two host parameters and one trait, all read from the game database:
    /// `TRADING_POST_GOLD_IN_FOREIGN_CITY = 1` pays one Gold per foreign city
    /// on the route where the owner already holds a Trading Post — CIVVIS
    /// records those as `trading_post_city:<id>` when a route completes;
    /// `TRADING_POST_GOLD_IN_OWN_CITY = 0` pays nothing at home; and Rome's
    /// `TRAIT_GOLD_FROM_DOMESTIC_TRADING_POSTS`
    /// (`MODIFIER_PLAYER_ADJUST_TRADE_ROUTE_YIELD_PER_POST_IN_OWN_CITY`, 1 Gold)
    /// pays one Gold per OWN city on the route, every Roman city holding a
    /// post from founding (`TRAIT_FREE_TRADING_POSTS`). Both are
    /// `own_trading_post_route_gold` / `free_trading_posts` in `civs.json`.
    ///
    /// Measured before it was modelled, on live Rome/Trajan run
    /// civvis-20260816T011314Z: a domestic route Antium -> Rome read **+1 Gold**
    /// in the host and 0 in the model from the turn it opened (t33) to the turn
    /// it closed (t47), and Antium -> Arpinum through Ostia read **+2** — one per
    /// Roman city on the way. Nothing else in the route ledger moved.
    /// Whether any tile holds a wonder with `route_district_gold_multiplier`,
    /// and whether any tile holds a `trading_dome` improvement.
    ///
    /// Tracked incrementally across both per-board writes and fresh
    /// `player_decision_view` / cloned boards via a 16-slot MRU TLS cache using
    /// zero-allocation `single_writes_since_state`, eliminating full-map scans
    /// on every fresh decision view.
    #[inline]
    fn route_wonder_audit_enabled() -> bool {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_ROUTE_WONDER_AUDIT").is_some())
    }

    #[inline]
    fn tile_has_route_gold_wonder(&self, tile: &crate::world::Tile) -> bool {
        let Some(wonder) = tile.wonder else {
            return false;
        };
        let route_mult_key = TradeRouteNames::get().route_district_gold_multiplier;
        self.rules.wonders.get_interned(wonder).is_some_and(|spec| {
            !spec.effects.is_empty() && spec.effects.get_name(route_mult_key).is_some()
        })
    }

    fn route_map_flags(&self) -> (bool, bool) {
        struct RouteMapFlagsEntry {
            rules_weak: std::sync::Weak<crate::rules::Rules>,
            grid_weak: crate::world::TileGridWeak,
            state_id: u64,
            chain: u64,
            tiles_len: usize,
            route_gold_wonder_indices: Vec<usize>,
            trading_dome_indices: Vec<usize>,
        }
        thread_local! {
            static ROUTE_MAP_FLAGS_TLS: std::cell::RefCell<[Option<RouteMapFlagsEntry>; 16]> =
                const { std::cell::RefCell::new([const { None }; 16]) };
        }
        let grid = &self.map.tiles;
        let chain = grid.write_chain();
        let state_id = grid.state_id();
        let tiles_len = grid.len();
        let rules_ptr = std::sync::Arc::as_ptr(&self.rules);
        let dome = TradeRouteNames::get().trading_dome;
        let tiles = grid.values().as_slice();
        let result = ROUTE_MAP_FLAGS_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|e| {
                    e.state_id == state_id
                        && e.chain == chain
                        && e.tiles_len == tiles_len
                        && std::ptr::eq(e.rules_weak.as_ptr(), rules_ptr)
                        && e.grid_weak.matches(grid)
                })
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                let e = slots[0].as_ref().expect("matched route map flags slot");
                return (
                    !e.route_gold_wonder_indices.is_empty(),
                    !e.trading_dome_indices.is_empty(),
                );
            }
            if state_id != 0 {
                let mut matched = None;
                for (pos, slot) in slots.iter().enumerate() {
                    let Some(e) = slot.as_ref() else {
                        continue;
                    };
                    if e.state_id == 0
                        || e.tiles_len != tiles_len
                        || !std::ptr::eq(e.rules_weak.as_ptr(), rules_ptr)
                    {
                        continue;
                    }
                    if let Some(writes) = grid.single_writes_since_state(e.state_id) {
                        if writes.len() <= 256 {
                            matched = Some((pos, e.chain == chain, writes));
                            if e.chain == chain {
                                break;
                            }
                        }
                    }
                }
                if let Some((pos, same_chain, writes)) = matched {
                    let update_indices =
                        |wonders: &mut Vec<usize>, domes: &mut Vec<usize>| -> bool {
                            for &(_, _, pos_opt) in writes {
                                let Some(idx) = pos_opt.and_then(|p| grid.index_of(p)) else {
                                    return false;
                                };
                                let tile = &tiles[idx];
                                if self.tile_has_route_gold_wonder(tile) {
                                    if !wonders.contains(&idx) {
                                        wonders.push(idx);
                                    }
                                } else if !wonders.is_empty() {
                                    if let Some(i) = wonders.iter().position(|&x| x == idx) {
                                        wonders.swap_remove(i);
                                    }
                                }
                                if tile.improvement == Some(dome) {
                                    if !domes.contains(&idx) {
                                        domes.push(idx);
                                    }
                                } else if !domes.is_empty() {
                                    if let Some(i) = domes.iter().position(|&x| x == idx) {
                                        domes.swap_remove(i);
                                    }
                                }
                            }
                            true
                        };
                    if same_chain {
                        let e = slots[pos].as_mut().unwrap();
                        if update_indices(
                            &mut e.route_gold_wonder_indices,
                            &mut e.trading_dome_indices,
                        ) {
                            e.state_id = state_id;
                            e.chain = chain;
                            e.grid_weak = grid.weak_token();
                            let out = (
                                !e.route_gold_wonder_indices.is_empty(),
                                !e.trading_dome_indices.is_empty(),
                            );
                            if pos != 0 {
                                slots[..=pos].rotate_right(1);
                            }
                            return out;
                        }
                    } else {
                        let mut wonders = slots[pos]
                            .as_ref()
                            .unwrap()
                            .route_gold_wonder_indices
                            .clone();
                        let mut domes = slots[pos].as_ref().unwrap().trading_dome_indices.clone();
                        if update_indices(&mut wonders, &mut domes) {
                            let out = (!wonders.is_empty(), !domes.is_empty());
                            slots.rotate_right(1);
                            slots[0] = Some(RouteMapFlagsEntry {
                                rules_weak: std::sync::Arc::downgrade(&self.rules),
                                grid_weak: grid.weak_token(),
                                state_id,
                                chain,
                                tiles_len,
                                route_gold_wonder_indices: wonders,
                                trading_dome_indices: domes,
                            });
                            return out;
                        }
                    }
                }
            }
            let mut route_gold_wonder_indices = Vec::new();
            let mut trading_dome_indices = Vec::new();
            for (idx, tile) in tiles.iter().enumerate() {
                if self.tile_has_route_gold_wonder(tile) {
                    route_gold_wonder_indices.push(idx);
                }
                if tile.improvement == Some(dome) {
                    trading_dome_indices.push(idx);
                }
            }
            let out = (
                !route_gold_wonder_indices.is_empty(),
                !trading_dome_indices.is_empty(),
            );
            slots.rotate_right(1);
            slots[0] = Some(RouteMapFlagsEntry {
                rules_weak: std::sync::Arc::downgrade(&self.rules),
                grid_weak: grid.weak_token(),
                state_id,
                chain,
                tiles_len,
                route_gold_wonder_indices,
                trading_dome_indices,
            });
            out
        });
        if Self::route_wonder_audit_enabled() {
            let fresh_wonder = tiles.iter().any(|t| self.tile_has_route_gold_wonder(t));
            assert_eq!(
                result.0, fresh_wonder,
                "CIVVIS_ROUTE_WONDER_AUDIT: route_gold_wonder mismatch on turn {}",
                self.turn
            );
            let fresh_dome = tiles.iter().any(|t| t.improvement == Some(dome));
            if !result.1 {
                assert!(
                    !fresh_dome,
                    "CIVVIS_ROUTE_WONDER_AUDIT: missed trading_dome on turn {}",
                    self.turn
                );
            }
        }
        result
    }

    pub(super) fn trading_dome_stands(&self) -> bool {
        self.route_map_flags().1
    }

    pub(super) fn route_gold_wonder_stands(&self) -> bool {
        let chain = self.map.tiles.write_chain();
        let kept = &self.query_memo.route_gold_wonders;
        let prev = kept.get();
        if let Some((at_chain, stands)) = prev {
            if at_chain == chain {
                return stands;
            }
        }
        let stands = if let Some((at_chain, false)) = prev {
            if let Some(writes) = self.map.tiles.single_writes_since_chain(at_chain) {
                let tiles = self.map.tiles.values().as_slice();
                let found = writes.iter().any(|&(_, _, pos_opt)| {
                    pos_opt
                        .and_then(|pos| self.map.tiles.index_of(pos))
                        .is_some_and(|idx| self.tile_has_route_gold_wonder(&tiles[idx]))
                });
                if Self::route_wonder_audit_enabled() {
                    let fresh = tiles.iter().any(|t| self.tile_has_route_gold_wonder(t));
                    assert_eq!(
                        found, fresh,
                        "CIVVIS_ROUTE_WONDER_AUDIT: chain-delta route_gold_wonder mismatch on turn {}",
                        self.turn
                    );
                }
                found
            } else {
                self.route_map_flags().0
            }
        } else {
            self.route_map_flags().0
        };
        kept.set(Some((chain, stands)));
        stands
    }

    pub(super) fn trading_post_route_ctx(&self, owner: usize) -> TradingPostRouteCtx {
        let names = TradeRouteNames::get();
        let own_post_gold = self.civ_effect(owner, names.own_trading_post_route_gold);
        let free_own_posts =
            own_post_gold != 0.0 && self.civ_effect(owner, names.free_trading_posts) > 0.0;
        let counters = &self.players[owner].counters;
        let has_foreign_posts = counters.has_trading_post_rules()
            && counters.has_rule_in_range("trading_post_city:", "trading_post_city;");
        let foreign_post_gold =
            if has_foreign_posts && self.grants_city_state_unique_bonus(owner, "Bandar Brunei") {
                2.0
            } else {
                1.0
            };
        TradingPostRouteCtx {
            own_post_gold,
            free_own_posts,
            has_foreign_posts,
            foreign_post_gold,
        }
    }

    pub(super) fn trading_post_route_gold_with_ctx(
        &self,
        owner: usize,
        origin_city: &City,
        dest_city: &City,
        ctx: TradingPostRouteCtx,
    ) -> f64 {
        if let Some(&(own, foreign)) = (!self.observed_route_posts.is_empty())
            .then(|| {
                self.observed_route_posts
                    .get(&(origin_city.id, dest_city.id))
            })
            .flatten()
        {
            let foreign_post_gold = if self.grants_city_state_unique_bonus(owner, "Bandar Brunei") {
                2.0
            } else {
                1.0
            };
            return own as f64 * ctx.own_post_gold + foreign as f64 * foreign_post_gold;
        }
        if !ctx.free_own_posts && !ctx.has_foreign_posts {
            return 0.0;
        }
        let counters = &self.players[owner].counters;
        let mut gold = 0.0;
        let mut key_buf = [0u8; 32];
        const PREFIX: &[u8] = b"trading_post_city:";
        key_buf[..PREFIX.len()].copy_from_slice(PREFIX);
        let walk = self.route_walk(origin_city.pos, dest_city.pos);
        let mut seen = [0u32; 8];
        let mut seen_len = 0usize;
        let mut seen_overflow: Vec<u32> = Vec::new();
        for pos in walk.iter().copied().chain(std::iter::once(dest_city.pos)) {
            let Some(cid) = self.city_at(pos) else {
                continue;
            };
            if seen[..seen_len].contains(&cid)
                || (!seen_overflow.is_empty() && seen_overflow.contains(&cid))
            {
                continue;
            }
            if seen_len < seen.len() {
                seen[seen_len] = cid;
                seen_len += 1;
            } else {
                seen_overflow.push(cid);
            }
            let Some(city) = self.cities.get(&cid) else {
                continue;
            };
            if city.owner == owner {
                // A post at home pays only where the trait says so, and the
                // trait's cities all hold one from founding.
                if ctx.free_own_posts {
                    gold += ctx.own_post_gold;
                }
            } else if ctx.has_foreign_posts {
                let mut digits = [0u8; 10];
                let mut n = cid;
                let mut pos = digits.len();
                loop {
                    pos -= 1;
                    digits[pos] = b'0' + (n % 10) as u8;
                    n /= 10;
                    if n == 0 {
                        break;
                    }
                }
                let digit_len = digits.len() - pos;
                let total = PREFIX.len() + digit_len;
                key_buf[PREFIX.len()..total].copy_from_slice(&digits[pos..]);
                if std::str::from_utf8(&key_buf[..total])
                    .is_ok_and(|key| counters.contains_key(key))
                {
                    gold += ctx.foreign_post_gold;
                }
            }
        }
        gold
    }

    #[cfg(test)]
    pub(super) fn trading_post_route_gold(&self, owner: usize, origin: u32, dest: u32) -> f64 {
        let (Some(origin_city), Some(dest_city)) =
            (self.cities.get(&origin), self.cities.get(&dest))
        else {
            return 0.0;
        };
        let ctx = self.trading_post_route_ctx(owner);
        self.trading_post_route_gold_with_ctx(owner, origin_city, dest_city, ctx)
    }

    /// Route upkeep at the owner's turn start: expire finished routes and
    /// hand the trader back to its origin city.
    pub(super) fn process_routes(&mut self, pid: usize) {
        let turn = self.turn;
        let expired: Vec<TradeRoute> = self
            .routes
            .iter()
            .filter(|r| r.owner == pid && turn >= r.ends)
            .cloned()
            .collect();
        // Only a route that ran its course counts as completed; the other
        // paths into `recall_trade_routes` are war, embargo and city transfer.
        let completed = expired.len() as i64;
        for route in &expired {
            self.note_completed_trade_route_moments(pid, route);
        }
        self.recall_trade_routes(expired);
        self.dedication_trigger(pid, "trade_route", completed);
    }

    pub(super) fn note_completed_trade_route_moments(&mut self, pid: usize, route: &TradeRoute) {
        self.establish_trading_post(pid, route.origin);
        self.establish_trading_post(pid, route.dest);
    }

    /// A Trading Post of `pid`'s in a city at either end of a finished route,
    /// be it `pid`'s own, a city-state's or a civilization's, with the moments
    /// the first in another civilization earns.
    pub(super) fn establish_trading_post(&mut self, pid: usize, city: u32) {
        let Some(owner) = self.cities.get(&city).map(|city| city.owner) else {
            return;
        };
        self.players[pid]
            .counters
            .entry(format!("trading_post_city:{city}"))
            .or_insert(1);
        if owner == pid || !self.players[owner].is_major() {
            return;
        }
        let post_key = format!("trading_post_in:{owner}");
        let added = match self.players[pid].counters.entry(post_key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(1);
                true
            }
            std::collections::btree_map::Entry::Occupied(_) => false,
        };
        if added {
            self.add_historic_moment(pid, "MOMENT_TRADING_POST_CONSTRUCTED_IN_OTHER_CIV");
            self.boost_from_first_post(pid);
        }
        let every_other_major = self
            .players
            .iter()
            .filter(|player| player.id != pid && player.alive && player.is_major())
            .all(|player| {
                self.players[pid]
                    .counters
                    .contains_key(&format!("trading_post_in:{}", player.id))
            });
        if every_other_major {
            self.first_historic_moment(
                pid,
                "trading_posts_in_every_civilization",
                Some("MOMENT_TRADING_POST_CONSTRUCTED_IN_EVERY_CIV"),
                Some("MOMENT_TRADING_POST_CONSTRUCTED_IN_EVERY_CIV_FIRST_IN_WORLD"),
            );
        }
    }

    /// Whether a Trade Policy ban on either owner reaches a route between them:
    /// `INTERNATIONAL_MAJOR_TRADE_ROUTES_DISABLED` leaves routes at home and to
    /// city-states alone.
    pub(super) fn trade_ban_covers(&self, sender: usize, host: usize) -> bool {
        sender != host && self.players[sender].is_major() && self.players[host].is_major()
    }

    /// Cancel routes without destroying their Traders. Normal completion,
    /// war, an embargo, and a city ownership change all return each Trader to
    /// its origin when possible, or another city still owned by that player.
    pub(super) fn recall_trade_routes(&mut self, recalled: Vec<TradeRoute>) {
        self.routes.retain(|route| !recalled.contains(route));
        for route in recalled {
            let city = self
                .cities
                .get(&route.origin)
                .filter(|city| city.owner == route.owner)
                .map(|city| city.id)
                .or_else(|| self.player_city_ids(route.owner).first().copied());
            if let Some(city) = city {
                self.place_new_unit("trader", route.owner, self.cities[&city].pos);
            }
        }
    }

    pub(super) fn cancel_routes_with(&mut self, a: usize, b: usize) {
        let recalled = self
            .routes
            .iter()
            .filter(|r| {
                let downer = self.cities.get(&r.dest).map(|c| c.owner);
                (r.owner == a && downer == Some(b))
                    || (r.owner == b && downer == Some(a))
                    || !self.cities.contains_key(&r.origin)
                    || downer.is_none()
            })
            .cloned()
            .collect();
        self.recall_trade_routes(recalled);
    }

    /// End the routes to cities at war with the route's owner. A declaration
    /// ends those between its own two sides; a city-state follows its Suzerain
    /// into a war, or takes a new one, without any.
    pub(super) fn recall_routes_to_enemies(&mut self) {
        if self.at_war.is_empty() {
            return;
        }
        let to_an_enemy = |route: &&TradeRoute| {
            let dest = self.cities.get(&route.dest);
            dest.is_some_and(|city| self.is_at_war(route.owner, city.owner))
        };
        let recalled: Vec<TradeRoute> = self.routes.iter().filter(to_an_enemy).cloned().collect();
        self.recall_trade_routes(recalled);
    }

    // -------------------------------------------------- religion

    pub(super) const RELIGION_NAMES: [&'static str; 51] = [
        "Buddhism",
        "Christianity",
        "Confucianism",
        "Hinduism",
        "Islam",
        "Judaism",
        "Protestantism",
        "Shinto",
        "Taoism",
        "Zoroastrianism",
        "Jainism",
        "Sikhism",
        "Bon",
        "Tengrism",
        "Manichaeism",
        "Mithraism",
        "Druidism",
        "Asatru",
        "Vodun",
        "Candomble",
        "Santeria",
        "Bahai",
        "Yazidism",
        "Mandaeism",
        "Samaritanism",
        "Rastafari",
        "Cao Dai",
        "Tenrikyo",
        "Hermeticism",
        "Gnosticism",
        "Arianism",
        "Nestorianism",
        "Catharism",
        "Bogomilism",
        "Sufism",
        "Ismailism",
        "Alevism",
        "Druzism",
        "Orthodoxy",
        "Catholicism",
        "Lutheranism",
        "Calvinism",
        "Anglicanism",
        "Methodism",
        "Quakerism",
        "Unitarianism",
        "Theravada",
        "Mahayana",
        "Vajrayana",
        "Animism",
        "Shaivism",
    ];
}

mod leader_routes;
mod nihithaw;
mod plunder;
mod range;
pub(super) use range::TradeReaches;
#[cfg(test)]
mod range_tests;
#[cfg(test)]
mod tests;
