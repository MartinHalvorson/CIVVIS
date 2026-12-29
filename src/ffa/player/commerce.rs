//! A Trader needs the building, a reachable destination and a spare
//! route slot. Price the time to get that slot before tying up a city.
use super::{Action, Game, Order};
use civvis::game::{City, Item};
use civvis::name::Name;

fn opens_route(v: &Game, building: Name) -> bool {
    let Some(row) = v.rules.buildings.get(building) else {
        return false;
    };
    matches!(
        row.replaces.unwrap_or(building).as_str(),
        "market" | "lighthouse"
    )
}

fn has_investment(v: &Game, c: &City) -> bool {
    c.buildings.iter().any(|&name| opens_route(v, name))
        || c.queue
            .iter()
            .any(|i| matches!(i, Item::Building { building } if opens_route(v, *building)))
}

fn ready_site(v: &Game, c: &City) -> bool {
    v.city_has_district_family(c, civvis::name!("commercial_hub"))
        || v.city_has_district_family(c, civvis::name!("harbor"))
}

fn is_building_site(v: &Game, pid: usize, c: &City) -> bool {
    c.queue.iter().any(|item| match item {
        Item::District { district, .. } => {
            *district == v.civ_district_variant(pid, "commercial_hub")
                || *district == v.civ_district_variant(pid, "harbor")
        }
        _ => false,
    })
}

fn payback(v: &Game, id: u32, item: &Item) -> f64 {
    let c = &v.cities[&id];
    let needed = (v.item_cost_for_city(c.owner, id, item) - c.production).max(1.);
    let rate = v.city_yields(id).production * v.item_prod_mult(c.owner, id, Some(item));
    (needed / rate.max(0.1)).ceil()
}

pub(super) fn prepare(v: &Game, pid: usize) -> Option<Order> {
    if !(18..=67).contains(&v.turn) || v.at_war_with_a_major(pid) {
        return None;
    }
    let cap = v.trade_capacity(pid);
    let routes = v.active_routes(pid);
    if cap <= 0 || routes + 1 < cap || cap >= 5 {
        return None;
    }
    let cities = v.player_city_ids(pid);
    if cities.len() < 3 || cities.iter().any(|id| v.cities[id].hp < 150) {
        return None;
    }
    let reserved = cities
        .iter()
        .filter(|id| {
            let c = &v.cities[*id];
            has_investment(v, c) || ready_site(v, c) || is_building_site(v, pid, c)
        })
        .count();
    let start_new = reserved < 3 && reserved <= cities.len() / 2;
    let mut best = None;
    let mut high = 0.;
    for &city in &cities {
        let c = &v.cities[&city];
        if !c.queue.is_empty()
            || c.hp < 185
            || c.loyalty < 85.
            || has_investment(v, c)
            || v.city_loyalty_per_turn(c) < -1.
        {
            continue;
        }
        if ready_site(v, c) {
            for &building in v.rules.buildings.keys().filter(|&&k| opens_route(v, k)) {
                let item = Item::Building { building };
                if !v.can_produce(pid, city, &item) {
                    continue;
                }
                let cost = payback(v, city, &item);
                let value = 24. - cost;
                if cost <= 8. && value > high {
                    high = value;
                    best = Some(Order::new(Action::Produce { city, item }, "open_route"));
                }
            }
        } else if start_new && city != cities[0] && c.pop >= 2 && v.turn <= 57 {
            let worked = v.city_citizen_plan(city);
            for family in ["commercial_hub", "harbor"] {
                let district = v.civ_district_variant(pid, family);
                for pos in v.district_sites(city, district) {
                    let tile = &v.map.tiles[&pos];
                    if tile.resource.is_some()
                        || tile.improvement.is_some()
                        || tile.owner_city != Some(city)
                        || !v.player_can_see(pid, pos)
                        || worked.worked_tiles.contains(&pos)
                    {
                        continue;
                    }
                    let item = Item::District { district, pos };
                    if !v.can_produce(pid, city, &item) {
                        continue;
                    }
                    let turns = payback(v, city, &item);
                    if turns > 8. {
                        continue;
                    }
                    let gold = v.district_yields(district, pos).gold;
                    let value = 10. - turns + 0.8 * gold;
                    if value > high {
                        high = value;
                        best = Some(Order::new(Action::Produce { city, item }, "trade_district"));
                    }
                }
            }
        }
    }
    best
}
