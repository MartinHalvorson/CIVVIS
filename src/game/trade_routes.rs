//! Trade routes: establishing, pricing, running and cancelling them.
//!
//! Whether a route can be established (`validate_trade_route`,
//! `can_establish_trade_route`), the `do_trade_route` order, a route's
//! duration, yields and district/Trading Post/Trading Dome gold, the cities
//! it passes, the turn's `process_routes`, and recalling or cancelling
//! routes.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use crate::small_list::SmallList;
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
}

#[inline]
pub(super) fn fmt_usize_stack(mut n: usize, buf: &mut [u8; 20]) -> &str {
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

/// `TRADE_ROUTE_GOLD_CULTURAL_DOMINANCE`, for a route to a civilization its sender
/// culturally dominates.
const CULTURAL_DOMINANCE_ROUTE_GOLD: f64 = 4.0;

impl Game {
    /// These Governor grants last only while Reyna holds a post. The
    /// Harbormaster check uses the buildings of that city alone.
    fn reyna_trade_capacity(&self, pid: usize) -> i64 {
        if !self.base_ruleset.uses_bbg() || self.players[pid].governor_roster.is_empty() {
            return 0;
        }
        let Some(cid) = self.established_governor_city(pid, crate::name!("reyna")) else {
            return 0;
        };
        let mut slots = self.governor_effect(pid, cid, crate::name!("trade_route_capacity"));
        let both = self.governor_effect(pid, cid, crate::name!("market_lighthouse_capacity"));
        if both > 0.0 {
            let city = &self.cities[&cid];
            let names = TradeRouteNames::get();
            if self.city_has_active_building_family(city, names.market)
                && self.city_has_active_building_family(city, names.lighthouse)
            {
                slots += both;
            }
        }
        slots as i64
    }

    /// Foreign Trade, leader abilities and trade buildings grant route slots.
    /// Commercial Hubs and Harbors unlock their respective trade building.
    pub fn trade_capacity(&self, pid: usize) -> i64 {
        if let Some(capacity) = self.observed_trade_capacity.get(&pid) {
            return *capacity;
        }
        let p = &self.players[pid];
        let leader_routes = self.joao_trade_routes(pid)
            + self.reyna_trade_capacity(pid)
            + self.sahel_merchants_trade_routes(pid)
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
                cap += self.husuni_capacity(city);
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
    fn trade_route_minimum(&self, world_era: usize) -> u32 {
        let extra = match world_era {
            _ if !self.rules.parameters.trade_routes_lengthen_by_era => 0,
            0 | 1 => 0,
            2 | 3 => 10,
            4..=6 => 20,
            _ => 30,
        };
        (20 + extra) * self.game_speed.cost_percent() / 100
    }

    /// The first complete round trip strictly beyond the current minimum.
    pub(crate) fn trade_route_duration(&self, one_way_distance: u32, world_era: usize) -> u32 {
        let minimum = self.trade_route_minimum(world_era);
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
        let old = self.trade_route_minimum(previous);
        let new = self.trade_route_minimum(self.world_era);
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
            // A route without a way of its own is an old save's or the host's.
            let steps = self.kept_way(route.origin, route.dest).map_or_else(
                || self.wdist(a.pos, b.pos).max(1) as u32,
                |way| way.tiles.len() as u32,
            );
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
                ys.production += self.governor_effect(
                    city.owner,
                    city.id,
                    crate::name!("incoming_trade_production"),
                );
                ys.science += self.governor_effect(
                    city.owner,
                    city.id,
                    crate::name!("incoming_trade_science"),
                );
                ys.culture += self.governor_effect(
                    city.owner,
                    city.id,
                    crate::name!("incoming_trade_culture"),
                );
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
            for (d, _) in city.districts.iter() {
                let fam = self.rules.district_family_of(*d);
                if fam == names.campus {
                    if domestic {
                        ys.food += 1.0;
                    } else {
                        ys.science += 1.0;
                    }
                } else if fam == names.holy_site
                    || (self.base_ruleset.uses_bbg() && fam == crate::name!("preserve"))
                {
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
                } else if fam == names.encampment
                    || fam == names.industrial_zone
                    || (self.base_ruleset.uses_bbg() && fam == crate::name!("aerodrome"))
                {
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
                } else if fam == names.diplomatic_quarter && *d != crate::name!("pochteca_enclave")
                {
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
        let offered = |origin: &City, dest: &City| self.offered_way_gold(owner, origin, dest);
        self.trade_route_yields_by_way(owner, origin, dest, offered)
    }

    /// What a route on the road pays, an alliance's part with it: as the offer of the same
    /// route, but by the way its Trader took.
    pub(crate) fn running_route_yields(&self, route: &TradeRoute) -> Yields {
        let owner = route.owner;
        let taken = |origin: &City, dest: &City| self.taken_way_gold(owner, origin, dest);
        let yields = self.trade_route_yields_by_way(owner, route.origin, route.dest, taken);
        self.with_alliance_route_yields(owner, route.dest, yields)
    }

    /// The yields of a route with `way_gold` for its way, asked for a route abroad alone.
    fn trade_route_yields_by_way(
        &self,
        owner: usize,
        origin: u32,
        dest: u32,
        way_gold: impl FnOnce(&City, &City) -> f64,
    ) -> Yields {
        let mut yields = self.trade_route_yields(owner, dest);
        let dest = &self.cities[&dest];
        if let Some(origin) = self.cities.get(&origin) {
            if dest.owner != owner {
                yields.gold += self.origin_land_route_gold(origin);
                yields.gold += way_gold(origin, dest);
            }
            yields = self.with_leader_route_yields(origin, dest, yields);
            self.expanded_route_yields(origin, dest, &mut yields);
        }
        yields
    }

    /// EXPERIMENT: what a route from `origin` to `dest` would pay its city if it left now, as
    /// it is paid on the road. `trade_route_yields_from` leaves out the owner's policy cards,
    /// its government and its city-states.
    pub(crate) fn exp_offered_route_yields(&self, owner: usize, origin: u32, dest: u32) -> Yields {
        let (Some(from), Some(to)) = (self.cities.get(&origin), self.cities.get(&dest)) else {
            return Yields::default();
        };
        let route = TradeRoute {
            origin,
            dest,
            owner,
            ends: self.turn,
        };
        let mut paid = self.whole_route_yields(&route);
        if self.kept_way(origin, dest).is_none() {
            paid.gold += self.offered_way_gold(owner, from, to);
        }
        paid
    }

    /// EXPERIMENT: whether Wisselbanken and Democracy pay a route between these two.
    pub(crate) fn exp_partner_route(&self, owner: usize, dest: u32) -> bool {
        self.cities.get(&dest).is_some_and(|city| {
            city.owner != owner && self.government_trade_partner(owner, city.owner)
        })
    }

    /// What Sovereignty's first option adds to a Trade Route to a city-state of its type.
    ///
    /// `MINOR_CIV_*_SEND_TRADE_ROUTE_BONUS` gives every such route 1 of the type's yield, or
    /// 2 Gold. `GameCore_XP2.dll` (`b5d6e0`) adds the row only while the resolution is in
    /// force for the type, and doubles it then; without it a route gets nothing of the kind.
    fn sovereignty_route_yields(&self, host: usize) -> Yields {
        let mut paid = Yields::default();
        let host = &self.players[host];
        if !host.is_city_state() {
            return paid;
        }
        let kind = self.cs_type(&host.civ);
        if host.civ == "Free Cities" || !self.congress_effect_active("sovereignty", "A", kind) {
            return paid;
        }
        match kind {
            "scientific" => paid.science = 2.0,
            "cultural" => paid.culture = 2.0,
            "religious" => paid.faith = 2.0,
            "industrial" | "militaristic" => paid.production = 2.0,
            "trade" => paid.gold = 4.0,
            _ => {}
        }
        paid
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
            if !self.active_congress_effects.is_empty() {
                yields.add(self.sovereignty_route_yields(city.owner));
            }
            yields.gold += city.great_person_foreign_route_gold;
            // The league's Trade Policy, which may take more than there is.
            if let Some(policy) = self.congress_side_on("trade_policy", city.owner) {
                yields.gold += policy.guest_route_gold;
            }
            if let Some(policy) = self.congress_side_on("trade_policy", owner) {
                yields.gold += policy.own_route_gold;
            }
            // A Feitoria belongs to the foreign destination rather than the
            // route's origin. Every Portuguese international route arriving
            // at that city receives its production-and-gold contract bonus.
            if player.civ == "Portugal" {
                let feitorias = self
                    .count_tiles_in_reach(city, |tile| tile.improvement == Some(names.feitoria));
                let effects = &self.rules.improvements[names.feitoria].effects;
                yields.gold +=
                    feitorias * effects.get("foreign_route_gold").copied().unwrap_or(0.0);
                yields.production += feitorias
                    * effects
                        .get("foreign_route_production")
                        .copied()
                        .unwrap_or(0.0);
            }
            if self.culturally_dominates(owner, city.owner) {
                yields.gold += CULTURAL_DOMINANCE_ROUTE_GOLD;
            }
        }
        if !player.counters.is_empty() {
            let gp_strategic_gold = player
                .counters
                .get("great_person:strategic_destination_trade_gold")
                .copied()
                .unwrap_or(0) as f64;
            if gp_strategic_gold != 0.0 {
                yields.gold += gp_strategic_gold * self.route_resources(city, "strategic");
            }
            if domestic {
                // Raja Todar Mal: half a Gold a specialty district there.
                let each = player
                    .counters
                    .get("great_person:domestic_route_gold_per_specialty_pct")
                    .copied()
                    .unwrap_or(0) as f64
                    / 100.0;
                if each != 0.0 {
                    yields.gold += each * self.city_specialty_district_count(city) as f64;
                }
            }
        }
        yields
    }

    /// Samarkand: each unpillaged Trading Dome in the origin city adds one
    /// Gold to that city's outgoing international routes.
    #[cfg(test)]
    pub(super) fn trading_dome_origin_route_gold(&self, origin: u32) -> f64 {
        self.trading_dome_origin_yields(&self.cities[&origin]).0
    }

    /// Gold and Faith from one scan of the unpillaged Trading Domes.
    pub(super) fn trading_dome_origin_yields(&self, city: &City) -> (f64, f64) {
        if !self.trading_dome_stands() {
            return (0.0, 0.0);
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
            return (0.0, 0.0);
        }
        if self.base_ruleset.uses_bbg() {
            return if self.grants_city_state_unique_bonus(city.owner, "Samarkand") {
                (2.0 * count as f64, count as f64)
            } else {
                (0.0, 0.0)
            };
        }
        let gold = count as f64
            * self.rules.improvements[dome]
                .effects
                .get("international_trade_gold_at_origin")
                .copied()
                .unwrap_or(0.0);
        (gold, 0.0)
    }

    /// Whether `pid` may start a route between the two cities, and if not, why.
    /// `reaches` answers whether a Trader gets from the one to the other.
    pub(super) fn validate_trade_route(
        &self,
        pid: usize,
        origin: u32,
        dest: u32,
        reaches: impl FnOnce(Pos, Pos) -> bool,
    ) -> Result<(), &'static str> {
        let origin_city = self
            .cities
            .get(&origin)
            .filter(|city| city.owner == pid)
            .ok_or("route must originate in one of your cities")?;
        let dc = self.cities.get(&dest).ok_or("no such city")?;
        if dest == origin {
            return Err("destination is the origin");
        }
        if self.is_at_war(pid, dc.owner) {
            return Err("cannot trade with an enemy");
        }
        if !self.blocked_trade_routes.is_empty()
            && self
                .blocked_trade_routes
                .contains(&(origin_city.pos, dc.pos))
        {
            return Err("host rejected that trade route");
        }
        if let Some(menu) = &self.route_menu {
            if menu.bars(origin_city.pos, dc.pos) {
                return Err("no Trader gets there");
            }
        }
        if !self.active_congress_effects.is_empty() && self.trade_ban_covers(pid, dc.owner) {
            let banned = |of| {
                let policy = self.congress_side_on("trade_policy", of);
                policy.is_some_and(|side| side.embargo)
            };
            if banned(pid) || banned(dc.owner) {
                return Err("World Congress embargoes that trade route");
            }
        }
        // The native chooser's CanStartRoute offers account for extended
        // range and trading posts. A current offer for this exact pair is
        // stronger evidence than the search of `trade_routes/range.rs`.
        // TradeRouteChooser.lua:227 asks CanStartRoute for a directed
        // city pair. Firaxis offers a destination already served from a
        // different city, including our own capital.
        let active = || {
            self.routes
                .iter()
                .any(|route| route.owner == pid && route.origin == origin && route.dest == dest)
        };
        if self.route_offer(origin, dest).is_none() {
            if self.observed_empty_route_menus.contains(&origin) {
                return Err("host offers no routes from this city");
            }
            // Asked before the search, which is long.
            if active() {
                return Err("route already active");
            }
            if !reaches(origin_city.pos, dc.pos) {
                return Err("destination out of range");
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
                return Err("Portugal trades abroad between coastal cities only");
            }
        }
        if active() {
            return Err("route already active");
        }
        Ok(())
    }

    /// Whether this empire could legally assign an available Trader from the
    /// given origin to the destination. Capacity and the unit itself are
    /// intentionally excluded so AI planning can count concrete route
    /// opportunities before deciding how many Traders to build.
    pub(crate) fn can_establish_trade_route(&self, pid: usize, origin: u32, dest: u32) -> bool {
        let reaches = |from, to| self.trade_route_reaches(pid, from, to);
        self.validate_trade_route(pid, origin, dest, reaches)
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
        if self.ffa_operation_lacks_movement(&u) {
            return Err("starting a trade route needs movement left".into());
        }
        let origin = self
            .city_at(u.pos)
            .filter(|cid| self.cities[cid].owner == pid)
            .ok_or_else(|| "trader must be in one of your cities".to_string())?;
        let reaches = |from, to| self.trade_route_reaches(pid, from, to);
        self.validate_trade_route(pid, origin, dest, reaches)?;
        if self.active_routes(pid) >= self.trade_capacity(pid) {
            return Err("no trading capacity".into());
        }
        let way = self.trade_route_way(pid, self.cities[&origin].pos, self.cities[&dest].pos);
        let steps = way.map_or_else(
            || {
                self.wdist(self.cities[&origin].pos, self.cities[&dest].pos)
                    .max(1) as u32
            },
            |way| way.tiles.len() as u32,
        );
        let ends = self
            .turn
            .saturating_add(self.trade_route_duration(steps, self.world_era));
        self.routes.push(TradeRoute {
            origin,
            dest,
            owner: pid,
            ends,
        });
        self.keep_route_way(pid, origin, dest);
        if self.host_observed.is_empty() {
            let start = self.cities[&origin].pos;
            self.lay_road(start, self.road_level_at(pid, start));
        }
        self.remove_unit(uid); // the trader services the route until it ends
        self.plant_ortoo_post(pid, dest);
        let host = self.cities[&dest].owner;
        self.quest_is_met_by(pid, host, "send_trade_route");
        Ok(())
    }

    /// The best route the shipped Routes table lets this civilization's
    /// traders lay: Medieval from the Classical era, Industrial and Modern
    /// from their namesake eras (each route's PrereqEra). Railroads are
    /// never trader-laid - they are engineer-built only.
    pub(super) fn road_level_for(&self, pid: usize) -> u8 {
        Self::road_level_of(self.player_era(pid))
    }

    /// The road `pid` lays on `pos`: the best it knows, and one level better on Persia's
    /// land, whoever lays it (`ac95d4` asks the tile's owner).
    pub(super) fn road_level_at(&self, pid: usize, pos: Pos) -> u8 {
        let landlord = self.territory_owner_at(pos);
        let better = landlord.map_or(0, |owner| self.satrapies_road_level(owner));
        (self.road_level_for(pid) + better).min(4)
    }

    fn road_level_of(era: usize) -> u8 {
        match era {
            era if era >= 5 => 4,
            era if era >= 4 => 3,
            era if era >= 1 => 2,
            _ => 1,
        }
    }

    /// The first technology or civic of an era with a better road makes every
    /// road on `pid`'s land one, there and then. A worse road that joins the
    /// empire later waits for the next such era, or for a Trader. `node` is
    /// already known. The host does this itself on a board that mirrors it.
    pub(super) fn better_roads_for_a_new_era(&mut self, pid: usize, technology: bool, node: &str) {
        if !self.host_observed.is_empty() {
            return;
        }
        let player = &self.players[pid];
        let techs = player
            .techs
            .iter()
            .filter(|name| !technology || name.as_str() != node)
            .filter_map(|name| self.rules.techs.get_interned(*name).map(|spec| spec.era));
        let civics = player
            .civics
            .iter()
            .filter(|name| technology || name.as_str() != node)
            .filter_map(|name| self.rules.civics.get_interned(*name).map(|spec| spec.era));
        let before = techs.chain(civics).max().unwrap_or(0).max(self.start_era);
        if Self::road_level_of(self.player_era(pid)) <= Self::road_level_of(before) {
            return;
        }
        let level = (self.road_level_for(pid) + self.satrapies_road_level(pid)).min(4);
        let worse: Vec<Pos> = self
            .player_city_ids(pid)
            .iter()
            .flat_map(|cid| &self.cities[cid].owned_tiles)
            .copied()
            .filter(|pos| {
                let tile = &self.map.tiles[pos];
                tile.road > 0 || tile.pillaged_road > 0
            })
            .collect();
        for pos in worse {
            let tile = self.map.tiles.get_mut(&pos).unwrap();
            if tile.pillaged_road > 0 {
                // Bettered with the rest, and still pillaged.
                tile.pillaged_road = tile.pillaged_road.max(level);
            } else {
                self.lay_road(pos, level);
            }
        }
    }

    /// Lay a road of the given route level on one tile of land. One as good
    /// already there stays, pillaged or not.
    pub(super) fn lay_road(&mut self, pos: Pos, level: u8) {
        let worse = |tile: &Tile| {
            !self.rules.terrains[tile.terrain].water && tile.road.max(tile.pillaged_road) < level
        };
        if self.map.get(pos).is_some_and(worse) {
            self.map.tiles.get_mut(&pos).unwrap().build_road(level);
        }
    }

    /// `pid`'s Traders take their step, as its turn ends. A Trader lays the best
    /// road its owner knows on the land it steps onto, and a Cree one claims it.
    /// On a board that mirrors the host, the host moves them and lays the roads.
    pub(super) fn traders_step(&mut self, pid: usize) {
        let steps: Vec<Pos> = self
            .routes
            .iter()
            .filter(|route| route.owner == pid)
            .filter_map(|route| self.trader_after(route, 1))
            .collect();
        if steps.is_empty() {
            return;
        }
        for pos in steps {
            self.lay_road(pos, self.road_level_at(pid, pos));
            self.claim_nihithaw_land(pid, pos);
        }
        self.value_route_ways(pid);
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
    /// Whether any tile holds a `trading_dome` improvement.
    ///
    /// Tracked incrementally across both per-board writes and fresh
    /// `player_decision_view` / cloned boards via a 16-slot MRU TLS cache using
    /// zero-allocation `single_writes_since_state`, eliminating full-map scans
    /// on every fresh decision view.
    #[inline]
    fn trading_dome_audit_enabled() -> bool {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_TRADING_DOME_AUDIT").is_some())
    }

    pub(super) fn trading_dome_stands(&self) -> bool {
        struct RouteMapFlagsEntry {
            rules_weak: std::sync::Weak<crate::rules::Rules>,
            grid_weak: crate::world::TileGridWeak,
            state_id: u64,
            chain: u64,
            tiles_len: usize,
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
                return !e.trading_dome_indices.is_empty();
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
                    let update_indices = |domes: &mut Vec<usize>| -> bool {
                        for &(_, _, pos_opt) in writes {
                            let Some(idx) = pos_opt.and_then(|p| grid.index_of(p)) else {
                                return false;
                            };
                            if tiles[idx].improvement == Some(dome) {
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
                        if update_indices(&mut e.trading_dome_indices) {
                            e.state_id = state_id;
                            e.chain = chain;
                            e.grid_weak = grid.weak_token();
                            let out = !e.trading_dome_indices.is_empty();
                            if pos != 0 {
                                slots[..=pos].rotate_right(1);
                            }
                            return out;
                        }
                    } else {
                        let mut domes = slots[pos].as_ref().unwrap().trading_dome_indices.clone();
                        if update_indices(&mut domes) {
                            let out = !domes.is_empty();
                            slots.rotate_right(1);
                            slots[0] = Some(RouteMapFlagsEntry {
                                rules_weak: std::sync::Arc::downgrade(&self.rules),
                                grid_weak: grid.weak_token(),
                                state_id,
                                chain,
                                tiles_len,
                                trading_dome_indices: domes,
                            });
                            return out;
                        }
                    }
                }
            }
            let mut trading_dome_indices = Vec::new();
            for (idx, tile) in tiles.iter().enumerate() {
                if tile.improvement == Some(dome) {
                    trading_dome_indices.push(idx);
                }
            }
            let out = !trading_dome_indices.is_empty();
            slots.rotate_right(1);
            slots[0] = Some(RouteMapFlagsEntry {
                rules_weak: std::sync::Arc::downgrade(&self.rules),
                grid_weak: grid.weak_token(),
                state_id,
                chain,
                tiles_len,
                trading_dome_indices,
            });
            out
        });
        if Self::trading_dome_audit_enabled() && !result {
            assert!(
                !tiles.iter().any(|t| t.improvement == Some(dome)),
                "CIVVIS_TRADING_DOME_AUDIT: missed trading_dome on turn {}",
                self.turn
            );
        }
        result
    }

    pub(super) fn trading_post_route_ctx(&self, owner: usize) -> TradingPostRouteCtx {
        let names = TradeRouteNames::get();
        let own_post_gold = self.civ_effect(owner, names.own_trading_post_route_gold);
        let free_own_posts =
            own_post_gold != 0.0 && self.civ_effect(owner, names.free_trading_posts) > 0.0;
        let has_foreign_posts = !self.players[owner].counters.trading_posts().is_empty();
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
        let posts = self.players[owner].counters.trading_posts();
        let mut gold = 0.0;
        let offered;
        let way: &[Pos] = match self.way_on_the_road(origin_city.id, dest_city.id) {
            Some(way) => &way.tiles,
            None => {
                offered = self.trade_route_way(owner, origin_city.pos, dest_city.pos);
                offered.as_ref().map_or(&[], |way| &way.tiles)
            }
        };
        let mut seen = SmallList::<u32, 8>::new(0);
        for pos in way.iter().copied().chain(std::iter::once(dest_city.pos)) {
            let Some(cid) = self.city_at(pos) else {
                continue;
            };
            if !seen.push_new(cid) {
                continue;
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
            } else if posts.binary_search(&cid).is_ok() {
                gold += ctx.foreign_post_gold;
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
        // Once for each civilization (`616d78`), and for the last of them the Moment of a
        // post with every living one in its place: 30 of 30 logged ones came alone.
        let post_in = |game: &Self, host: usize, but: Option<u32>| {
            let posts = &game.players[pid].counters;
            game.player_city_ids(host).into_iter().any(|cid| {
                Some(cid) != but && posts.contains_key(&format!("trading_post_city:{cid}"))
            })
        };
        if post_in(self, owner, Some(city)) {
            return;
        }
        let post_key = format!("trading_post_in:{owner}");
        let first_here = self.players[pid].counters.insert(post_key, 1).is_none();
        let everywhere = (self.players.iter())
            .filter(|player| player.id != pid && player.alive && player.is_major())
            .all(|player| post_in(self, player.id, None));
        if everywhere {
            self.first_historic_moment(
                pid,
                "trading_posts_in_every_civilization",
                Some("MOMENT_TRADING_POST_CONSTRUCTED_IN_EVERY_CIV"),
                Some("MOMENT_TRADING_POST_CONSTRUCTED_IN_EVERY_CIV_FIRST_IN_WORLD"),
            );
        } else if first_here {
            self.add_historic_moment(pid, "MOMENT_TRADING_POST_CONSTRUCTED_IN_OTHER_CIV");
        }
        if first_here {
            self.boost_from_first_post(pid);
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
pub use range::RouteWay;
pub(super) use range::{TradeReaches, TradeWays};
#[cfg(test)]
mod range_tests;
#[cfg(test)]
mod tests;
