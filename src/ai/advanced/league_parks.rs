//! EXPERIMENT: Liang goes from city to city and leaves a City Park in each.
//!
//! In the league's rules a City Park pays 3 Science, 2 Culture, an Amenity and two
//! Housing, one in each city, and stays when Liang moves on. The league's players spend
//! three titles on it. Our seats hold her in 4 of 100 games on turn 100 and put titles
//! seven to nine into Moksha and the last of Magnus.
//!
//! By the coin `exp_liang` a Science seat of a league table of ten
//! - takes her right after Magnus and his title for Settlers, as Herson does, or with
//!   `exp_liang_first` before Magnus, and gives her the two titles a Park asks for. Parks
//!   given free won 10.4 of 100 from turn 50 and 4.1 from turn 70, so after Pingala is
//!   too late;
//! - posts her to its largest city that has room for a Park and none yet, and moves her on
//!   as soon as the Park stands;
//! - sends the nearest Builder ahead, so that it waits on the tile when she is settled,
//!   and has her city train one where none is near.
//!   Where all the flat ground is farmed it takes the Farm away first. The first look (40
//!   maps) left that out: 3.4 Parks on turn 120 in 11 cities, as she waited for good in a
//!   city whose only flat ground had a Farm.

use super::*;

/// How far a Builder is called from.
const CALL: i32 = 9;

impl AdvancedAi {
    fn lays_city_parks(&self, g: &Game, pid: usize) -> bool {
        g.players[pid].counters.contains_key("exp_liang")
            && self.plays_the_league_space_race(g, pid)
    }

    /// Open flat ground of the city for its Park: the nearest to the centre, bare before a
    /// Farm's. `None` where the city has one or no room.
    fn park_ground(g: &Game, cid: u32) -> Option<Pos> {
        let park = crate::name!("city_park");
        let farm = Some(crate::name!("farm"));
        let grounds = &g.rules.improvements[park].terrain;
        let city = &g.cities[&cid];
        let tiles = || (city.owned_tiles.iter()).filter_map(|pos| g.map.get(*pos));
        if tiles().any(|tile| tile.improvement == Some(park)) {
            return None;
        }
        tiles()
            .filter(|tile| {
                !tile.hills
                    && grounds.contains(&tile.terrain)
                    && tile.feature.is_none()
                    && tile.resource.is_none()
                    && tile.district.is_none()
                    && !tile.is_a_building_site()
                    && tile.wonder.is_none()
                    && (tile.improvement.is_none() || tile.improvement == farm)
                    && tile.pos != city.pos
                    && g.wdist(tile.pos, city.pos) <= 3
            })
            .min_by_key(|tile| {
                let far = g.wdist(tile.pos, city.pos);
                (tile.improvement.is_some(), far, tile.pos)
            })
            .map(|tile| tile.pos)
    }

    /// The largest city that has room for a Park and no other Governor.
    fn next_park_city(g: &Game, pid: usize) -> Option<u32> {
        let taken: BTreeSet<u32> = (g.players[pid].governor_roster.values())
            .filter_map(|state| state.city)
            .collect();
        (g.player_city_ids(pid).into_iter())
            .filter(|cid| !taken.contains(cid) && Self::park_ground(g, *cid).is_some())
            .max_by_key(|cid| (g.cities[cid].pop, std::cmp::Reverse(*cid)))
    }

    /// Spends one title on her where it is her turn.
    pub(super) fn park_title(&self, g: &mut Game, pid: usize) -> bool {
        if !self.lays_city_parks(g, pid) {
            return false;
        }
        let player = &g.players[pid];
        let has = |governor: &str, title: &str| {
            (player.governor_roster.get(governor))
                .is_some_and(|state| state.promotions.contains(title))
        };
        let first = player.counters.contains_key("exp_liang_first");
        if !first && !has("magnus", "industrialist") {
            return false;
        }
        let governor = crate::name!("liang");
        let act = if !player.governor_roster.contains_key("liang") {
            let Some(city) = Self::next_park_city(g, pid) else {
                return false;
            };
            Action::AppointGovernor { governor, city }
        } else {
            let next = ["reinforced_materials", "parks_and_recreation"]
                .into_iter()
                .find(|title| !has("liang", title));
            let Some(title) = next else {
                return false;
            };
            Action::PromoteGovernor {
                governor,
                promotion: Name::new(title),
            }
        };
        g.apply(pid, &act).is_ok()
    }

    /// Moves her on from a city that has its Park or no room for one.
    pub(super) fn park_round(&self, g: &mut Game, pid: usize) {
        if !self.lays_city_parks(g, pid) {
            return;
        }
        let governor = crate::name!("liang");
        let Some(state) = g.players[pid].governor_roster.get("liang") else {
            return;
        };
        if state.disabled_until > g.turn {
            return;
        }
        let stays = (state.city).is_some_and(|cid| {
            g.cities.get(&cid).is_some_and(|city| city.owner == pid)
                && Self::park_ground(g, cid).is_some()
        });
        if stays {
            return;
        }
        if let Some(city) = Self::next_park_city(g, pid) {
            let _ = g.apply(pid, &Action::ReassignGovernor { governor, city });
        }
    }

    /// Her city trains a Builder where none is near and she is settled or soon will be.
    /// Not over a Settler, a district, a Wonder or what is two turns from done.
    pub(super) fn claim_park_builder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.lays_city_parks(g, pid) {
            return;
        }
        let Some(state) = g.players[pid].governor_roster.get("liang") else {
            return;
        };
        let Some(cid) = state
            .city
            .filter(|_| state.promotions.contains("parks_and_recreation"))
        else {
            return;
        };
        let takes = g.rules.governors[crate::name!("liang")].establish_turns;
        let settled = state.assigned_turn + g.governor_establishment_turns(takes);
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return;
        };
        let hit = city.last_attacked;
        if settled > g.turn + 3
            || plan.threatened_city == Some(cid)
            || (hit > 0 && g.turn.saturating_sub(hit) <= 4)
        {
            return;
        }
        let Some(ground) = Self::park_ground(g, cid) else {
            return;
        };
        let near = (g.units.values()).any(|unit| {
            unit.owner == pid
                && unit.kind == "builder"
                && unit.charges > 0
                && g.wdist(unit.pos, ground) <= CALL
        });
        let item = Item::Unit {
            unit: crate::name!("builder"),
        };
        let made = g.city_yields(cid).production.max(0.5);
        let waits = city.queue.first().is_none_or(|head| match head {
            Item::Unit { unit } if *unit == "settler" || *unit == "builder" => false,
            Item::District { .. } | Item::Wonder { .. } => false,
            _ => g.item_remaining_cost_for_city(pid, cid, head) > 2.0 * made,
        });
        if !near && waits && g.can_produce(pid, cid, &item) {
            let _ = g.apply(pid, &Action::Produce { city: cid, item });
        }
    }

    /// The nearest Builder goes to the ground of her city and lays the Park once she is
    /// settled. `None` for every other Builder.
    pub(super) fn park_builder_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if !self.lays_city_parks(g, pid) {
            return None;
        }
        let state = g.players[pid].governor_roster.get("liang")?;
        if !state.promotions.contains("parks_and_recreation") {
            return None;
        }
        let ground = Self::park_ground(g, state.city?)?;
        let caller = (g.units.values())
            .filter(|unit| unit.owner == pid && unit.kind == "builder" && unit.charges > 0)
            .map(|unit| (g.wdist(unit.pos, ground), unit.id))
            .min()?;
        if caller.1 != uid || caller.0 > CALL {
            return None;
        }
        let takes = g.rules.governors[crate::name!("liang")].establish_turns;
        let settled = state.assigned_turn + g.governor_establishment_turns(takes);
        let wait = settled.saturating_sub(g.turn);
        if g.units[&uid].pos != ground {
            // It leaves in time to be there, and works elsewhere until then.
            if i64::from(wait) > i64::from(caller.0) {
                return None;
            }
            self.builder_targets.insert(uid, ground);
            return self
                .builder_step_toward_job(g, pid, uid, ground)
                .then_some(true);
        }
        self.builder_targets.remove(&uid);
        // A Builder lays nothing over a Farm: it takes the Farm away first, which costs it
        // the turn and no charge, one turn before she is settled or later.
        if g.map.tiles[&ground].improvement.is_some() {
            if wait > 1 {
                return Some(false);
            }
            return Some(
                g.apply(pid, &Action::RemoveImprovement { unit: uid })
                    .is_ok(),
            );
        }
        let improvement = crate::name!("city_park");
        let lay = Action::Improve {
            unit: uid,
            improvement,
        };
        if g.apply(pid, &lay).is_ok() {
            return Some(true);
        }
        (wait > 0 && wait <= 2).then_some(false)
    }
}

#[cfg(test)]
mod tests;
