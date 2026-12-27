//! One city far from every rival, founded before the late wars, so that the seat still stands
//! when the World Congress of turn 151 decides a Diplomatic game.
//!
//! 1,640 simulated Deity games against RHAI v5: 46% end with the seat eliminated. A free city
//! on far ground at turn 110 raised the wins from 42.4% to 48.8% (z 6.2). This rule pays for
//! its Settler.

use super::{AdvancedAi, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::shared_sort::SharedSort;
use crate::think;
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};

/// First turn, tiles to the nearest rival city that make a refuge, longest route, most cities,
/// tiles from home. Experiment only: `gene_screen --far-refuge 45,12,30,7,0`.
pub static FAR_REFUGE: std::sync::OnceLock<[i32; 5]> = std::sync::OnceLock::new();

/// 1: our ships look for a shore that is not ours while no refuge is charted. 2: a coastal city
/// also lays down the ship when there is none. Experiment only: `gene_screen --far-scout 2`.
pub static FAR_SCOUT: std::sync::OnceLock<i32> = std::sync::OnceLock::new();

/// Experiment only: what the rule does, on the error stream, with `REFUGE=1`.
pub(super) fn notes() -> bool {
    static NOTES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *NOTES.get_or_init(|| std::env::var_os("REFUGE").is_some())
}

/// Experiment only: tiles of road that one raider within reach costs, `REFUGE_RAIDER`.
fn raider_price() -> f64 {
    static PRICE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *PRICE.get_or_init(|| std::env::var("REFUGE_RAIDER").ok().and_then(|n| n.parse().ok()).unwrap_or(2.0))
}

macro_rules! note {
    ($($words:tt)*) => {
        if notes() {
            eprintln!($($words)*);
        }
    };
}

const FIRST_SCOUT: i32 = 30;
/// The last turn that lays down the Settler, and the last that founds.
const LAST_SETTLER: u32 = 138;
const LAST_CLAIM: u32 = 150;
const CONGRESS: u32 = 153;
const LATE: u32 = 135;
const LEAST_GAIN: i32 = 3;
const LEAST_DISTANCE: i32 = 8;
const LONGEST_SEARCH: u32 = 45;

impl AdvancedAi {
    pub(super) fn far_refuge_rival_distance(g: &Game, pid: usize, at: Pos) -> i32 {
        g.cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && !g.players[city.owner].is_minor
                    && g.players[pid].explored.contains(&city.pos)
            })
            .map(|city| g.wdist(city.pos, at))
            .min()
            .unwrap_or(99)
    }

    /// The numbers of the rule while it wants a refuge: `None` once one stands.
    fn far_refuge_wanted(&self, g: &Game, pid: usize) -> Option<([i32; 5], i32)> {
        self.far_refuge_wanted_from(g, pid, FAR_REFUGE.get()?[0])
    }

    /// Before the governor and the units act: whether our ships look for far ground.
    pub(super) fn far_refuge_sets_the_search(&mut self, g: &Game, pid: usize) {
        self.base.shore_search = FAR_SCOUT.get().is_some()
            && self.far_refuge_wanted_from(g, pid, FIRST_SCOUT).is_some()
            && g.player_city_ids(pid).first().is_some_and(|city| {
                self.far_refuge_sites(g, pid, None, g.cities[city].pos).is_empty()
            });
    }

    /// Whether a city lays down the ship for that search.
    pub(super) fn far_refuge_wants_a_ship(&self) -> bool {
        self.base.shore_search && FAR_SCOUT.get().is_some_and(|mode| *mode >= 2)
    }

    fn far_refuge_wanted_from(&self, g: &Game, pid: usize, first: i32) -> Option<([i32; 5], i32)> {
        let numbers = *FAR_REFUGE.get()?;
        if (g.turn as i32) < first
            || g.turn > LAST_CLAIM
            || !g.is_handicap_exempt(pid)
            || self.active_victory_target(g) != Some(VictoryTarget::Diplomacy)
        {
            return None;
        }
        let ours = g.player_city_ids(pid);
        if ours.is_empty() || ours.len() as i32 > numbers[3] {
            return None;
        }
        let best = ours
            .iter()
            .map(|city| {
                let at = g.cities[city].pos;
                let alone = ours.iter().all(|other| other == city || g.wdist(g.cities[other].pos, at) >= numbers[4]);
                // A city beside the others falls with them, however far the rivals are.
                if alone { Self::far_refuge_rival_distance(g, pid, at) } else { 0 }
            })
            .max()?;
        (best < numbers[1]).then_some((numbers, best))
    }

    /// Tiles of road from `origin`, by land and by the water that our Settlers can sail now, never
    /// across a cliff: `future_settler_routes` sends them to shores where they cannot land.
    fn far_refuge_routes(g: &Game, pid: usize, origin: Pos) -> BTreeMap<Pos, usize> {
        let sails = g.has_ability(pid, "mana") || g.tree_effect(pid, "land_unit_embark") > 0.0;
        let deep = g.has_ability(pid, "mana") || g.tree_effect(pid, "ocean_navigation") > 0.0;
        let closed = |owner: usize| owner != pid && !g.is_at_war(pid, owner) && !g.has_open_borders(pid, owner);
        let seen = &g.players[pid].explored;
        let mut road = BTreeMap::from([(origin, 0)]);
        let mut queue = std::collections::VecDeque::from([origin]);
        while let Some(at) = queue.pop_front() {
            let (Some(from), next_road) = (g.map.get(at), road[&at] + 1) else { continue };
            for next in g.nbrs(at) {
                let Some(tile) = g.map.get(next) else { continue };
                let open = if g.rules.is_unknown(tile) {
                    tile.assumed_traversable || (sails && tile.assumed_navigable)
                } else {
                    g.rules.is_passable(tile)
                        && (!g.rules.is_water(tile) || (sails && (tile.terrain != "ocean" || deep)))
                        && !(seen.contains(&at) && seen.contains(&next) && g.crosses_cliff(from, tile))
                };
                let foreign = tile.owner_city.and_then(|city| g.cities.get(&city)).is_some_and(|city| closed(city.owner));
                let town = g.city_at(next).and_then(|city| g.cities.get(&city)).is_some_and(|city| city.owner != pid);
                if open && !foreign && !town && !road.contains_key(&next) {
                    road.insert(next, next_road);
                    queue.push_back(next);
                }
            }
        }
        road
    }

    /// Free, charted ground by what a refuge there is worth: far from the rivals, near by road.
    fn far_refuge_sites(
        &self,
        g: &Game,
        pid: usize,
        uid: Option<u32>,
        origin: Pos,
    ) -> Vec<(f64, usize, Pos)> {
        let Some((numbers, best)) = self.far_refuge_wanted(g, pid) else {
            return Vec::new();
        };
        // Near the Congress any ground that is out of the fighting will do.
        let late = uid.is_some() && g.turn >= LATE;
        let floor = if late { 5 } else { LEAST_DISTANCE.max(best + LEAST_GAIN) };
        let from_home = if late { numbers[4].min(7) } else { numbers[4] };
        let routes: BTreeMap<Pos, usize> = Self::far_refuge_routes(g, pid, origin);
        let mut sites: Vec<(f64, usize, Pos)> = routes
            .into_iter()
            .filter(|(_, route)| *route as i32 <= numbers[2])
            .filter_map(|(site, route)| {
                let tile = g.map.get(site)?;
                if !g.players[pid].explored.contains(&site)
                    || tile.owner_city.is_some()
                    || tile.flooded
                    || tile.submerged
                    || g.rules.is_water(tile)
                    || !g.rules.is_passable(tile)
                    || g.tile_is_natural_wonder(tile)
                    || g.blocked_city_sites.contains(&site)
                    || g.within_city_range(site)
                    || self.settler_capture_scars.contains_key(&site)
                    || self.settler_threat_deferrals.contains_key(&site)
                    || uid.is_some_and(|uid| {
                        self.settler_site_is_dead(uid, site)
                            || self.settler_avoid.get(&uid).is_some_and(|(other, _)| *other == site)
                    })
                {
                    return None;
                }
                let away = Self::far_refuge_rival_distance(g, pid, site);
                if away < floor || Self::far_refuge_home_distance(g, pid, site) < from_home {
                    return None;
                }
                let (fresh, coast) = g.city_site_water(pid, site);
                let water = if fresh { 2.0 } else { f64::from(u8::from(coast)) };
                let worth = f64::from(away.min(16)) - 0.35 * route as f64 + water;
                Some((worth, route, site))
            })
            .collect();
        sites.sort_by_shared(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        sites
    }

    /// The best site that the forecast lets us keep.
    fn far_refuge_site(
        &self,
        g: &Game,
        pid: usize,
        uid: Option<u32>,
        origin: Pos,
    ) -> Option<(usize, Pos)> {
        let mut refused: Vec<Pos> = Vec::new();
        for (_, route, site) in self.far_refuge_sites(g, pid, uid, origin) {
            if refused.len() >= 6 {
                break;
            }
            if refused.iter().any(|other| g.wdist(*other, site) <= 2) {
                continue;
            }
            // The ordinary rule also keeps off the borders of cities we have not seen. The game's
            // own reading of the site has their pressure in it.
            let pressure = g.native_settlement_pressure(pid, site);
            if pressure.is_none_or(|turn| turn > -3.0) && Self::far_refuge_holds(g, pid, site, route) {
                return Some((route, site));
            }
            note!("REFUGE refused {} turn {} site {site:?} route {route} pressure {pressure:?}", g.players[pid].civ, g.turn);
            refused.push(site);
        }
        None
    }

    /// Whether a city there keeps its Loyalty until the World Congress has met. The ordinary rule
    /// refuses every site out of our own reach with fog about it, which is every far one; of the
    /// free far cities 10 tiles from a rival or more, hardly one revolted.
    fn far_refuge_holds(g: &Game, pid: usize, site: Pos, route: usize) -> bool {
        let mut forecast = g.speculative_clone();
        let city = forecast.found_city_for(pid, site, None);
        let turn = forecast.city_loyalty_per_turn(&forecast.cities[&city]);
        let stands = f64::from(CONGRESS.saturating_sub(g.turn + route as u32 / 3));
        turn >= 0.0 || -turn * stands < 90.0
    }

    /// Experiment only: what stands between this Settler and the free far ground of the real map.
    fn far_refuge_census(&self, g: &Game, pid: usize, uid: u32, origin: Pos) {
        let Some((numbers, best)) = self.far_refuge_wanted(g, pid) else { return };
        let floor = LEAST_DISTANCE.max(best + LEAST_GAIN);
        let routes = Self::far_refuge_routes(g, pid, origin);
        let majors: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner != pid && !g.players[city.owner].is_minor)
            .map(|city| city.pos)
            .collect();
        let mut count: BTreeMap<&str, u32> = BTreeMap::new();
        let mut nearest: BTreeMap<&str, (i32, Pos)> = BTreeMap::new();
        let mut loyalty: Vec<String> = Vec::new();
        for (&at, tile) in g.map.tiles.iter() {
            let rival = majors.iter().map(|city| g.wdist(*city, at)).min().unwrap_or(99);
            if tile.owner_city.is_some()
                || !g.terrain_allows_founding(tile)
                || g.within_city_range(at)
                || Self::far_refuge_home_distance(g, pid, at) < numbers[4]
                || rival < LEAST_DISTANCE
            {
                continue;
            }
            let why = if !g.players[pid].explored.contains(&at) {
                "fog"
            } else if !routes.contains_key(&at) {
                "no-road"
            } else if routes[&at] as i32 > numbers[2] {
                "long-road"
            } else if self.settler_capture_scars.contains_key(&at) {
                "scar"
            } else if self.settler_threat_deferrals.contains_key(&at) {
                "deferred"
            } else if self.settler_site_is_dead(uid, at) {
                "dead"
            } else if Self::far_refuge_rival_distance(g, pid, at) < floor {
                "floor"
            } else {
                if loyalty.len() < 6 {
                    let mut forecast = g.speculative_clone();
                    let city = forecast.found_city_for(pid, at, None);
                    let turn = forecast.city_loyalty_per_turn(&forecast.cities[&city]);
                    loyalty.push(format!("{at:?} rival {rival} {turn:+.1}"));
                }
                "site"
            };
            *count.entry(why).or_insert(0) += 1;
            let away = g.wdist(origin, at);
            if nearest.get(why).is_none_or(|(least, _)| away < *least) {
                nearest.insert(why, (away, at));
            }
        }
        note!("REFUGE census {} turn {} unit {uid} at {origin:?} floor {floor} ground {count:?} nearest {nearest:?} loyalty {loyalty:?}", g.players[pid].civ, g.turn);
    }

    fn far_refuge_settler_in_hand(g: &Game, pid: usize) -> bool {
        let item = Self::far_refuge_item();
        g.units.values().any(|unit| unit.owner == pid && unit.kind == "settler")
            || g.player_city_ids(pid).iter().any(|city| g.cities[city].queue.contains(&item))
    }

    fn far_refuge_item() -> Item {
        Item::Unit {
            unit: crate::name!("settler"),
        }
    }

    /// Train the Settler in the idle city that has it on the ground first.
    pub(super) fn claim_far_refuge(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) -> bool {
        if notes() && g.is_handicap_exempt(pid) && FAR_REFUGE.get().is_some() && g.turn >= 55 {
            let queued: Vec<String> = g.player_city_ids(pid).iter().filter(|c| g.cities[c].queue.contains(&Self::far_refuge_item())).map(|c| g.cities[c].name.clone()).collect();
            let field: Vec<(u32, Pos, bool)> = g.units.values().filter(|u| u.owner == pid && u.kind == "settler").map(|u| (u.id, u.pos, g.city_at(u.pos).is_some())).collect();
            note!("REFUGE hold {} turn {} cities {} queued {queued:?} field {field:?} threatened {:?}", g.players[pid].civ, g.turn, g.player_city_ids(pid).len(), plan.threatened_city.and_then(|c| g.cities.get(&c)).map(|c| c.name.clone()));
        }
        if g.turn > LAST_SETTLER || self.far_refuge_wanted(g, pid).is_none() {
            return false;
        }
        if Self::far_refuge_settler_in_hand(g, pid) {
            return false;
        }
        let item = Self::far_refuge_item();
        let mut factories: Vec<(f64, u32)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|city| {
                let source = &g.cities[city];
                plan.threatened_city != Some(*city)
                    && source.queue.is_empty()
                    && source.pop >= 2
                    && g.can_produce(pid, *city, &item)
            })
            .map(|city| (self.production_build_turns(g, pid, city, &item), city))
            .filter(|(turns, _)| turns.is_finite() && *turns <= 15.0)
            .collect();
        factories.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let Some((turns, city)) = factories.first().copied() else {
            return false;
        };
        let from = g.cities[&city].pos;
        let Some((route, site)) = self
            .far_refuge_site(g, pid, None, from)
            .or_else(|| self.far_refuge_lookout(g, pid, from, None))
        else {
            note!("REFUGE no-site {} turn {} pid {pid} charted {}", g.players[pid].civ, g.turn, g.players[pid].explored.len());
            return false;
        };
        let order = Action::Produce { city, item };
        if g.apply(pid, &order).is_err() {
            return false;
        }
        note!("REFUGE train {} turn {} pid {pid} turns {turns:.1} route {route} rival {} cities {} cost {:.0} gold-price {:?} treasury {:.0}",
            g.players[pid].civ, g.turn, Self::far_refuge_rival_distance(g, pid, site), g.player_city_ids(pid).len(),
            g.item_cost_for_city(pid, city, &Self::far_refuge_item()),
            g.unit_purchase_cost(pid, city, "settler", "gold"), g.players[pid].gold);
        think!(self.journal(), Expansion, Detail,
               "{} trains a Settler for a city far from every rival", g.cities[&city].name;
               "the seat has no city out of their reach, and it has to stand when the \
                World Congress decides the game"; site);
        true
    }

    pub(super) fn far_refuge_queue_committed(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        g.cities[&cid].queue.first() == Some(&Self::far_refuge_item())
            && plan.threatened_city != Some(cid)
            && self.far_refuge_wanted(g, pid).is_some()
    }

    /// Whether `uid` is the Settler on its way to the refuge.
    pub(super) fn is_far_refuge_settler(&self, uid: u32) -> bool {
        self.far_refuge_target.is_some_and(|(settler, _)| settler == uid)
    }

    /// Give the refuge to a Settler without a target, or keep the one that it has.
    pub(super) fn far_refuge_settler_target(&mut self, g: &Game, pid: usize, uid: u32) {
        if FAR_REFUGE.get().is_none() {
            return;
        }
        let kept = self.far_refuge_target.filter(|(settler, _)| {
            g.units.get(settler).is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
        });
        if kept.is_none() {
            if let Some((settler, site)) = self.far_refuge_target.take() {
                note!("REFUGE settler-gone {} turn {} pid {pid} unit {settler} city-there {}", g.players[pid].civ, g.turn, g.city_at(site).is_some());
            }
        }
        if let Some((settler, site)) = kept {
            let stands = !g.within_city_range(site) && g.map.get(site).is_some_and(|tile| tile.owner_city.is_none() && !g.rules.is_water(tile) && g.rules.is_passable(tile));
            if settler != uid || stands {
                return;
            }
            note!("REFUGE site-taken {} turn {} unit {uid}", g.players[pid].civ, g.turn);
            self.far_refuge_target = None;
        }
        if self.far_refuge_wanted(g, pid).is_none() {
            return;
        }
        let from = g.units[&uid].pos;
        if self.settler_targets.get(&uid).is_some_and(|site| g.wdist(*site, from) <= 2) {
            return;
        }
        if let Some((route, site)) = self.far_refuge_site(g, pid, Some(uid), from) {
            note!("REFUGE sent {} turn {} pid {pid} unit {uid} route {route} rival {} home {}", g.players[pid].civ, g.turn, Self::far_refuge_rival_distance(g, pid, site), Self::far_refuge_home_distance(g, pid, site));
            self.far_refuge_target = Some((uid, site));
            self.settler_targets.insert(uid, site);
        }
    }

    /// Whether `uid` is the Settler of the refuge, chosen here when there is none.
    pub(super) fn far_refuge_takes(&mut self, g: &Game, pid: usize, uid: u32) -> bool {
        self.far_refuge_settler_target(g, pid, uid);
        if self.far_refuge_target.is_some() {
            return self.is_far_refuge_settler(uid);
        }
        let walks = |unit: u32| g.units.get(&unit).is_some_and(|unit| unit.owner == pid && unit.kind == "settler");
        match self.far_refuge_search {
            Some((settler, _, _)) if walks(settler) => settler == uid,
            _ => self.far_refuge_may_search(g, pid, uid) && self.far_refuge_wanted(g, pid).is_some(),
        }
    }

    /// A Settler without a site, or one that would sit out the war in a city.
    fn far_refuge_may_search(&self, g: &Game, pid: usize, uid: u32) -> bool {
        let at = g.units[&uid].pos;
        !self.settler_targets.contains_key(&uid)
            || (g.city_at(at).is_some() && Self::war_shelter_threat(g, pid, at).is_some())
    }

    fn far_refuge_home_distance(g: &Game, pid: usize, at: Pos) -> i32 {
        g.player_city_ids(pid).iter().map(|city| g.wdist(g.cities[city].pos, at)).min().unwrap_or(99)
    }

    /// The signs of land that is not ours: charted ground no charted walk joins to our cities, free
    /// and away from the rivals, and charted shallows with no charted land beside them.
    fn far_refuge_signs(g: &Game, pid: usize) -> (BTreeSet<Pos>, BTreeSet<Pos>) {
        let seen = &g.players[pid].explored;
        let dry = |at: Pos| seen.contains(&at) && g.map.get(at).is_some_and(|tile| !g.rules.is_water(tile));
        let mut queue: Vec<Pos> = g.player_city_ids(pid).iter().map(|city| g.cities[city].pos).collect();
        let mut home: BTreeSet<Pos> = queue.iter().copied().collect();
        while let Some(at) = queue.pop() {
            for next in g.nbrs(at) {
                if dry(next) && home.insert(next) {
                    queue.push(next);
                }
            }
        }
        let (mut foreign, mut hints) = (BTreeSet::new(), BTreeSet::new());
        for (&at, tile) in g.map.tiles.iter() {
            if !seen.contains(&at) || tile.owner_city.is_some() {
                continue;
            }
            if dry(at) {
                if !home.contains(&at) && g.rules.is_passable(tile) && Self::far_refuge_rival_distance(g, pid, at) >= LEAST_DISTANCE {
                    foreign.insert(at);
                }
            } else if tile.terrain == "coast"
                && g.nbrs(at).into_iter().all(|next| !dry(next))
                && g.nbrs(at).into_iter().any(|next| g.map.get(next).is_some() && !seen.contains(&next))
            {
                hints.insert(at);
            }
        }
        (foreign, hints)
    }

    /// Where to look for far ground: the charted tile at the edge of the fog that lies far from
    /// the rivals and near by road. `keep` stays the answer while it is still at the edge.
    fn far_refuge_lookout(&self, g: &Game, pid: usize, origin: Pos, keep: Option<Pos>) -> Option<(usize, Pos)> {
        let explored = &g.players[pid].explored;
        let routes = Self::far_refuge_routes(g, pid, origin);
        let edge = |at: Pos| explored.contains(&at) && g.nbrs(at).into_iter().any(|next| g.map.get(next).is_some() && !explored.contains(&next));
        // A waypoint is kept until the Settler is beside it: the fog there lifts sooner, and a
        // new one at every step sends the Settler around in circles.
        if let Some(at) = keep.filter(|at| g.wdist(*at, origin) > 1) {
            if let Some(route) = routes.get(&at) {
                return Some((*route, at));
            }
        }
        let (foreign, hints) = Self::far_refuge_signs(g, pid);
        let mut best: Option<(f64, usize, Pos)> = None;
        for (at, route) in routes {
            if at == origin || route > 40 || !edge(at) || g.city_at(at).is_some() {
                continue;
            }
            let away = Self::far_refuge_rival_distance(g, pid, at).min(18);
            let fog = g.map.disk(at, 3).iter().filter(|next| !explored.contains(next)).count();
            let land = g.map.disk(at, 3).iter().filter(|next| foreign.contains(next)).count().min(6);
            let near = g.map.disk(at, 3).iter().filter(|next| hints.contains(next)).count().min(4);
            let home = Self::far_refuge_home_distance(g, pid, at).min(12);
            let worth = f64::from(away + home) + 0.3 * fog as f64 + 2.0 * land as f64 + 3.0 * near as f64 - 0.6 * route as f64;
            if best.is_none_or(|(least, _, _)| worth > least) {
                best = Some((worth, route, at));
            }
        }
        best.map(|(_, route, at)| (route, at))
    }

    /// A Settler with no target looks for far ground itself, for [`LONGEST_SEARCH`] turns.
    pub(super) fn far_refuge_search_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        FAR_REFUGE.get()?;
        if self.far_refuge_target.is_some() {
            return None;
        }
        let (lookout, since) = match self.far_refuge_search {
            Some((settler, at, since)) if settler == uid => (Some(at), since),
            Some((settler, _, _)) if g.units.get(&settler).is_some_and(|unit| unit.owner == pid && unit.kind == "settler") => return None,
            gone => {
                if let Some((settler, _, since)) = gone {
                    note!("REFUGE searcher-gone {} turn {} unit {settler} since {since}", g.players[pid].civ, g.turn);
                    self.far_refuge_search = None;
                }
                if !self.far_refuge_may_search(g, pid, uid) {
                    return None;
                }
                self.settler_targets.remove(&uid);
                (None, g.turn)
            }
        };
        if self.far_refuge_wanted(g, pid).is_none() || g.turn > since + LONGEST_SEARCH {
            if lookout.is_some() {
                note!("REFUGE search-over {} turn {} unit {uid} since {since}", g.players[pid].civ, g.turn);
                self.far_refuge_search = None;
            }
            return None;
        }
        let from = g.units[&uid].pos;
        if notes() && (g.turn - since) % 5 == 0 {
            self.far_refuge_census(g, pid, uid, from);
        }
        let (route, at) = self.far_refuge_lookout(g, pid, from, lookout)?;
        if lookout != Some(at) {
            note!("REFUGE search {} turn {} unit {uid} since {since} route {route} rival {} charted {}", g.players[pid].civ, g.turn, Self::far_refuge_rival_distance(g, pid, at), g.players[pid].explored.len());
        }
        self.far_refuge_search = Some((uid, at, since));
        Some(self.far_refuge_march(g, pid, uid, at))
    }

    /// The whole turn of the refuge Settler; `None` leaves it to the ordinary rules.
    pub(super) fn far_refuge_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if g.cities.values().all(|city| city.owner != pid) || !self.far_refuge_takes(g, pid, uid) {
            return None;
        }
        let Some((_, site)) = self.far_refuge_target.filter(|(settler, _)| *settler == uid) else {
            return self.far_refuge_search_step(g, pid, uid);
        };
        self.settler_targets.insert(uid, site);
        let current = g.units[&uid].pos;
        if current == site && g.can_found_city(uid) {
            return Some(self.settler_founds_here(g, pid, uid, current));
        }
        Some(self.far_refuge_march(g, pid, uid, site))
    }

    /// Walk or sail to `goal`, a whole move at a time. A tile that raiders can reach costs some
    /// tiles of road for each of the first two, and a turn spent waiting one and a half: the
    /// Settler goes around a danger, but no siege holds it for long, and it asks no escort for
    /// the crossing.
    fn far_refuge_march(&mut self, g: &mut Game, pid: usize, uid: u32, goal: Pos) -> bool {
        let current = g.units[&uid].pos;
        let waited = match self.far_refuge_wait {
            (settler, at, since) if settler == uid && at == current => g.turn - since,
            _ => {
                self.far_refuge_wait = (uid, current, g.turn);
                0
            }
        };
        let left = Self::far_refuge_routes(g, pid, goal);
        let reach = self.barbarian_reach(g, pid, current, super::civilian_safety::REACH_SCAN_RADIUS);
        let price = |at: Pos| -> Option<f64> {
            let road = if at == goal { 0 } else { *left.get(&at)? };
            let safe = self.civilian_safe_at(g, pid, uid, at, &reach);
            let raiders = if safe { 0 } else { reach.raiders_covering(g, at).clamp(1, 2) };
            Some(road as f64 + raider_price() * raiders as f64)
        };
        let stay = price(current).unwrap_or(60.0) + 1.5 * f64::from(waited);
        let best = g
            .reachable(uid)
            .into_iter()
            .filter(|at| *at != current)
            .filter_map(|at| price(at).map(|cost| (cost, at)))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let water = |at: Pos| g.map.get(at).is_some_and(|t| g.rules.is_water(t));
        let in_city = g.city_at(current).is_some();
        let Some((cost, at)) = best else {
            note!("REFUGE march {} turn {} unit {uid} NO-OPTION moves {} in-city {in_city} stay {stay:.0} road {:?}", g.players[pid].civ, g.turn, g.units[&uid].moves_left, left.get(&current));
            return false;
        };
        note!("REFUGE march {} turn {} unit {uid} {} moves {} in-city {in_city} water {} stay {stay:.0} road {:?} raiders {} best {cost:.0} road {:?} raiders {} to-water {}", g.players[pid].civ, g.turn,
            if cost < stay { "GO" } else { "WAIT" }, g.units[&uid].moves_left, water(current), left.get(&current), reach.raiders_covering(g, current), left.get(&at), reach.raiders_covering(g, at), water(at));
        cost < stay && self.base.path_move(g, pid, uid, at)
    }
}
