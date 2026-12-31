//! Pay for a new city's first extra citizen or the empire's first
//! working copy of a luxury. Keep the army's mobilization reserve.
use super::{Action, Game, Order};
use civvis::game::{City, Item};
use civvis::name::Name;
use civvis::rules::Yields;
use civvis::shared_sort::SharedSort;
use civvis::Pos;
use std::collections::BTreeSet;

fn next_amenity(v: &Game, c: &City) -> f64 {
    let surplus = v.city_amenity_surplus(c);
    let now = v.rules.parameters.happiness_at(surplus);
    let then = v.rules.parameters.happiness_at(surplus + 1);
    let delta = then.yield_multiplier() / now.yield_multiplier().max(0.01) - 1.;
    let growth = then.growth_multiplier() - now.growth_multiplier();
    let y = v.city_yields(c.id);
    let nonfood = y.production + y.science + y.culture + (y.gold + y.faith) * 0.25;
    let extra_food = (y.food - 2. * c.pop as f64).max(0.);
    (delta * nonfood + growth * extra_food).max(0.)
}

fn luxury_value(v: &Game, pid: usize, ids: &[u32]) -> f64 {
    let mut priority = ids
        .iter()
        .map(|id| {
            let c = &v.cities[id];
            (v.city_amenity_surplus(c), *id)
        })
        .collect::<Vec<_>>();
    priority.sort_unstable();
    let served = if v.has_ability(pid, "gifts_for_the_tlatoani") {
        6
    } else {
        4
    };
    priority
        .into_iter()
        .take(served)
        .map(|(_, id)| next_amenity(v, &v.cities[&id]))
        .sum()
}

fn new_luxury(v: &Game, pid: usize, pos: Pos) -> Option<Name> {
    let tile = v.map.get(pos)?;
    let resource = tile.resource?;
    (v.rules.resources.get(resource)?.class == "luxury"
        && v.resource_visible_to(pid, resource)
        && v.resource_access_count(pid, resource.as_str()) == 0)
        .then_some(resource)
}

fn connector(v: &Game, pid: usize, pos: Pos, resource: Name) -> Option<Name> {
    v.valid_builder_improvements(pid, pos)
        .into_iter()
        .find(|i| {
            v.rules
                .improvements
                .get(i)
                .is_some_and(|imp| imp.resources.contains(&resource))
        })
}

// Preserve the builder if a raid has begun, the amenity break is too
// small, or the builder could only reach the resource on a later turn.
pub(super) fn connect(v: &Game, pid: usize, builders: &[u32]) -> Option<Order> {
    for &unit in builders {
        let b = &v.units[&unit];
        if b.moves_left <= 0. || b.charges == 0 {
            continue;
        }
        for pos in v.map.disk(b.pos, 2) {
            let Some(resource) = new_luxury(v, pid, pos) else {
                continue;
            };
            let Some(tile) = v.map.get(pos) else {
                continue;
            };
            if !tile
                .owner_city
                .is_some_and(|id| v.cities.get(&id).is_some_and(|c| c.owner == pid))
                || tile.improvement.is_some()
                || tile.district.is_some()
            {
                continue;
            }
            let Some(improvement) = connector(v, pid, pos, resource) else {
                continue;
            };
            if pos == b.pos {
                return Some(Order::new(
                    Action::Improve { unit, improvement },
                    "secure_luxury",
                ));
            }
            if v.reachable(unit).contains(&pos)
                && !v.in_enemy_zoc(pid, pos)
                && v.map.distance(pos, b.pos) > 0
            {
                return Some(Order::new(Action::MoveTo { unit, to: pos }, "reach_luxury"));
            }
        }
    }
    None
}

fn client(v: &Game, pid: usize) -> Option<Order> {
    if v.players[pid].envoys_free <= 0 {
        return None;
    }
    for m in v
        .players
        .iter()
        .filter(|m| m.alive && m.is_city_state() && v.has_met(pid, m.id) && !v.is_at_war(pid, m.id))
    {
        let minor = m.id;
        let ours = v.envoys_at(pid, minor);
        if ours < 2 || v.suzerain_of(minor) == Some(pid) {
            continue;
        }
        let other = v
            .players
            .iter()
            .filter(|p| p.id != pid && p.is_major())
            .map(|p| v.envoys_at(p.id, minor))
            .max()
            .unwrap_or(0);
        if other > ours {
            continue;
        }
        for id in v.player_city_ids(minor) {
            for pos in v.map.disk(v.cities[&id].pos, 3) {
                let Some(resource) = new_luxury(v, pid, pos) else {
                    continue;
                };
                if v.map.get(pos).is_some_and(|t| t.owner_city == Some(id))
                    && v.connected_resource_count(minor, resource.as_str()) > 0
                {
                    return Some(Order::new(
                        Action::SendEnvoy { player: minor },
                        "luxury_suzerain",
                    ));
                }
            }
        }
    }
    None
}

fn bid(v: &Game, city: &City, y: Yields) -> f64 {
    let surplus = v.city_yields(city.id).food - 2. * city.pop as f64;
    let remaining = (v.growth_cost(city.pop) - city.food).max(0.);
    let eta = |extra: f64| (remaining / (surplus + extra).max(0.1)).ceil().min(12.);
    let grows = v.city_housing_headroom(city) >= 2. && v.city_amenity_surplus(city) >= -1;
    let turns = if grows {
        (eta(0.) - eta(y.food)).max(0.)
    } else {
        0.
    };
    let district =
        city.pop % 3 == 0 && v.city_specialty_district_count(city) >= city.pop as usize / 3;
    let scarce = if city.pop <= 3 { 2. } else { 1. };
    let food = if grows { 1.25 } else { 0.20 };
    (y.production * 1.5 + y.food * food) * scarce
        + turns * if district { 1.4 } else { 0.55 }
        + y.culture
        + y.science
        + 0.3 * y.gold
        + 0.35 * y.faith
}

fn route(v: &Game, pid: usize, traders: &[u32], spend: f64) -> Option<Order> {
    if v.trade_capacity(pid) <= v.active_routes(pid) {
        return None;
    }
    let queued = v
        .player_city_ids(pid)
        .iter()
        .filter(|id| matches!(v.cities[*id].queue.first(), Some(Item::Unit { unit }) if unit == "trader"))
        .count();
    let idle = traders.iter().find_map(|&uid| {
        let u = &v.units[&uid];
        let city = v.city_at(u.pos)?;
        (v.cities[&city].owner == pid && u.moves_left > 0.).then_some((uid, city))
    });
    let have = queued + traders.len();
    let can_buy = (v.trade_capacity(pid) - v.active_routes(pid)) > have as i64;
    if idle.is_none() && !can_buy {
        return None;
    }
    let mut best = 0.0_f64;
    let mut choice = None;
    let routes = v
        .player_city_ids(pid)
        .into_iter()
        .filter(|city| v.cities[city].loyalty >= 80. && v.cities[city].pop <= 6)
        .flat_map(|city| {
            let offers = v.route_offers_from(city).into_iter();
            offers.map(move |(dest, y)| (city, dest, y))
        });
    for (city, dest, y) in routes {
        // A legal route can appear on the trade panel without a city
        // in our current view. Only invest in a verified domestic pair.
        let (Some(c), Some(to)) = (v.cities.get(&city), v.cities.get(&dest)) else {
            continue;
        };
        if to.owner != pid || y.production <= 0. {
            continue;
        }
        let mut value = bid(v, c, y);
        let order = if let Some((unit, origin)) = idle {
            if city == origin {
                Order::new(Action::TradeRoute { unit, city: dest }, "grow_route")
            } else {
                value -= 4.;
                Order::new(Action::TransferTrader { unit, city }, "seed_route")
            }
        } else {
            if !v
                .unit_purchase_cost(pid, city, "trader", "gold")
                .is_some_and(|price| price <= spend)
            {
                continue;
            }
            value -= 2.;
            Order::new(
                Action::Buy {
                    city,
                    unit: civvis::name!("trader"),
                    formation: 0,
                    currency: "gold".into(),
                },
                "launch_trader",
            )
        };
        if value > best.max(7.) {
            best = value;
            choice = Some(order);
        }
    }
    choice
}

fn builder(
    v: &Game,
    pid: usize,
    ids: &[u32],
    builders: &[u32],
    spend: f64,
    lux: f64,
) -> Option<Order> {
    if spend <= 0. || builders.len() >= ids.len().div_ceil(3) {
        return None;
    }
    let queued = ids
        .iter()
        .filter(
            |id| matches!(v.cities[*id].queue.first(),Some(Item::Unit{unit}) if unit=="builder"),
        )
        .count();
    let boosted = v.has_policy(pid, "serfdom") || v.has_policy(pid, "public_works");
    if queued > 0 || (!boosted && lux < 2.) {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut best = 0.0_f64;
    let mut buy = None;
    for &city in ids {
        let c = &v.cities[&city];
        if c.loyalty < 80.
            || builders
                .iter()
                .any(|uid| v.map.distance(v.units[uid].pos, c.pos) <= 3)
            || !v
                .unit_purchase_cost(pid, city, "builder", "gold")
                .is_some_and(|price| price <= spend)
        {
            continue;
        }
        let mut jobs = 0;
        let mut first = false;
        for pos in v.map.disk(c.pos, 3) {
            let Some(t) = v.map.get(pos) else {
                continue;
            };
            if t.owner_city != Some(city)
                || t.improvement.is_some()
                || t.district.is_some()
                || !seen.insert(pos)
            {
                continue;
            }
            if let Some(res) = new_luxury(v, pid, pos) {
                first |= connector(v, pid, pos, res).is_some();
            }
            let y = v.workable_tile_yields(pos);
            if (t.resource.is_some() || y.food + y.production >= 3.)
                && v.has_valid_builder_improvement(pid, pos)
            {
                jobs += 1;
            }
        }
        if !first && (!boosted || jobs < 3 || c.pop < 3) {
            continue;
        }
        let score = jobs.min(c.pop) as f64 + if first { lux * 2. } else { 0. };
        if score > best {
            best = score;
            buy = Some(Order::new(
                Action::Buy {
                    city,
                    unit: civvis::name!("builder"),
                    formation: 0,
                    currency: "gold".into(),
                },
                if first { "luxury_crew" } else { "serfdom_crew" },
            ));
        }
    }
    buy
}

pub(super) fn orders(v: &Game, pid: usize) -> Vec<Order> {
    let mut plan = Vec::new();
    if !(14..=105).contains(&v.turn) || v.at_war_with_a_major(pid) {
        return plan;
    }
    let ids = v.player_city_ids(pid);
    if ids.len() < 2 {
        return plan;
    }
    let units = v.player_unit_ids(pid);
    let by_kind = |kind: &str| {
        units
            .iter()
            .copied()
            .filter(|uid| v.units[uid].kind == kind)
            .collect::<Vec<_>>()
    };
    let builders = by_kind("builder");
    let p = &v.players[pid];
    let spend = if p.gold_per_turn >= 0. {
        p.gold - 65.
    } else {
        0.
    };
    let lux = luxury_value(v, pid, &ids);
    if lux > 0.5 {
        plan.extend(connect(v, pid, &builders));
        plan.extend(client(v, pid));
    }
    if let Some(buy) = builder(v, pid, &ids, &builders, spend, lux) {
        plan.push(buy);
        return plan;
    }
    if v.turn <= 85 {
        plan.extend(route(v, pid, &by_kind("trader"), spend));
    }
    plan
}

// Each candidate here is a quote visible to this buyer now, including
// on the first trade turn after a contract expires. Do not reconstruct
// unlisted copies from an opponent's land or unseen city growth.
pub(super) fn spare(
    v: &Game,
    pid: usize,
    leaders: &BTreeSet<usize>,
    cooldown: &BTreeSet<usize>,
) -> Option<Order> {
    if v.turn % 6 != pid as u32 % 6 {
        return None;
    }
    let menu = v.quick_deals(pid);
    let mut alternatives = menu
        .into_iter()
        .filter(|d| {
            !cooldown.contains(&d.partner)
                && d.category == "luxury"
                && d.direction == "swap"
                && v.has_met(pid, d.partner)
                && d.my_value > 0.
                && d.offer
                    .resources
                    .iter()
                    .all(|(item, &count)| v.resource_access_count(pid, item) > count)
        })
        .collect::<Vec<_>>();
    if alternatives.len() < 2 {
        return None;
    }
    // Prefer a rival who isn't finishing, then whoever is behind on
    // the public scoreboard. Price only genuinely equivalent offers.
    alternatives.sort_by_shared(|a, b| {
        b.my_value
            .total_cmp(&a.my_value)
            .then_with(|| {
                leaders
                    .contains(&a.partner)
                    .cmp(&leaders.contains(&b.partner))
            })
            .then_with(|| v.score(a.partner).cmp(&v.score(b.partner)))
    });
    let deal = alternatives.remove(0);
    Some(Order::new(
        Action::Trade {
            player: deal.partner,
            offer: Box::new(deal.offer),
            request: Box::new(deal.request),
        },
        "choose_barter_partner",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn only_use_known_domestic_endpoints_even_if_the_panel_has_other_quotes() {
        let mut g = super::super::tests::situation();
        let here = g.player_city_ids(0)[0];
        let there = g.player_city_ids(0)[1];
        let abroad = g.player_city_ids(1)[0];
        let pos = g.cities[&here].pos;
        let trader = g.spawn_unit("trader", 0, pos);
        Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 1);
        let quote = |production| Yields {
            production,
            ..Default::default()
        };
        for pair in [
            (here, u32::MAX),
            (u32::MAX, there),
            (here, abroad),
            (abroad, there),
        ] {
            Arc::make_mut(&mut g.observed_route_options).insert(pair, quote(20.));
        }
        assert!(route(&g, 0, &[trader], 0.).is_none());
        Arc::make_mut(&mut g.observed_route_options).insert((here, there), quote(6.));
        assert!(matches!(
            route(&g,0,&[trader],0.).map(|o|o.action),
            Some(Action::TradeRoute{unit,city}) if unit==trader && city==there
        ));
    }
}
