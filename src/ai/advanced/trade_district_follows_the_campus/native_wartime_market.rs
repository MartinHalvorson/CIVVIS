//! Opens a missing second trade slot in a screened Science city at war,
//! without reopening the peacetime claim for trade districts or more slots.

use super::*;

const MIN_CITIES: usize = 5;
const MAX_BUILD_TURNS: f64 = 3.0;

impl AdvancedAi {
    /// Choose at most one host-quoted Market or Lighthouse at an existing
    /// district. The native order desk supplies only the final, fresh
    /// Theater proposals. Everything else keeps the governor's answer.
    pub fn native_wartime_second_trade_slot(
        &self,
        g: &Game,
        pid: usize,
        route_leaving_now: bool,
        theaters: impl IntoIterator<Item = (u32, Pos)>,
    ) -> Option<(u32, Name)> {
        let plan = self.current_plan()?;
        if pid != crate::game::MIRRORED_SEAT
            || !self.trade_district_follows_the_campus
            || !self.rear_cities_grow_through_the_war_hold
            || plan.rush
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || g.observed_trade_capacity.get(&pid) != Some(&1)
            || !(g.active_routes(pid) == 1 || route_leaving_now)
            || g.players[pid].techs.contains(&crate::name!("rocketry"))
            || !g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_minor
                    && !other.is_barbarian
                    && !other.is_free_city
                    && g.is_at_war(pid, other.id)
            })
        {
            return None;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < MIN_CITIES
            || cities.iter().any(|cid| {
                g.cities[cid].queue.iter().any(|item| {
                    matches!(item, Item::Building { building } if g.rules.buildings
                        .get(building).is_some_and(|spec| spec.trade_route_capacity > 0))
                })
            })
        {
            return None;
        }
        let theater = g.civ_district_variant(pid, "theater_square");
        let mut best: Option<(f64, u32, Name)> = None;
        let mut rear = None;
        for (cid, pos) in theaters {
            let Some(city) = g.cities.get(&cid).filter(|city| {
                city.owner == pid
                    && city.queue.is_empty()
                    && city.hp == 200
                    && city.loyalty >= 75.0
                    && !g.city_has_district_family(city, crate::name!("theater_square"))
                    && !((city.pop as f64) + 1.0 >= g.city_housing(city)
                        && BasicAi::civ_building(g, pid, cid, "granary").is_some())
            }) else {
                continue;
            };
            // Observed ruins and paused work are commitments even if the
            // host still offers their district at another position.
            if city.owned_tiles.iter().any(|pos| {
                g.map.get(*pos).is_some_and(|tile| {
                    tile.district_foundation.as_ref().is_some_and(|foundation| {
                        g.district_family(foundation.district) == "theater_square"
                    })
                })
            }) {
                continue;
            }
            let proposed = Item::District {
                district: theater,
                pos,
            };
            let Some(theater_turns) = g.host_production_turns(cid, &proposed) else {
                continue;
            };
            if g.item_invested_production(cid, &proposed) > 0.0 {
                continue;
            }
            let Some(item @ Item::Building { building }) = Self::trade_claim_building(g, pid, cid)
            else {
                continue;
            };
            let Some(turns) = g.host_production_turns(cid, &item) else {
                continue;
            };
            if !(turns > 0.0 && turns <= MAX_BUILD_TURNS && turns <= theater_turns)
                || !g.can_produce(pid, cid, &item)
            {
                continue;
            }
            // Delay the visibility scan until the cheap, host-priced checks
            // find an actual candidate. The same rear screen protects the
            // existing Campus, Trader and housing claims under the war hold.
            if best
                .as_ref()
                .is_none_or(|(old, old_city, _)| (turns, cid) < (*old, *old_city))
                && rear
                    .get_or_insert_with(|| self.rear_cities_under_the_war_hold(g, pid, plan))
                    .contains(&cid)
            {
                best = Some((turns, cid, building));
            }
        }
        best.map(|(_, cid, building)| (cid, building))
    }
}

#[cfg(test)]
mod tests;
