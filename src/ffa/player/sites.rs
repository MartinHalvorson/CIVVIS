//! Price a few immediately affordable civilian investments in a new city.
//! A rich plot is worth nothing until a citizen would work it. Compare the
//! yields of the whole city on the same observed board after each purchase.
use super::{Action, Game, Order};
use civvis::game::City;
use civvis::rules::Yields;
use civvis::shared_sort::SharedSort;

fn value(y: Yields, room: f64, early: bool) -> f64 {
    let food_weight = if room >= 2. {
        1.05
    } else if room >= 1. {
        0.55
    } else {
        0.15
    };
    y.production * 1.35
        + y.food * food_weight
        + y.culture * if early { 1.4 } else { 0.8 }
        + y.gold * 0.32
        + y.science * 1.1
        + y.faith * 0.38
}

fn growth_turns(v: &Game, c: &City, delta: Yields, room: f64) -> f64 {
    let net = delta.food - 2. * c.pop as f64;
    if net <= 0. {
        return 12.;
    }
    let housing = if room >= 2. {
        1.
    } else if room >= 1. {
        0.5
    } else {
        0.25
    };
    let happiness = v.rules.parameters.happiness_at(v.city_amenity_surplus(c));
    let surplus = net * housing * happiness.growth_multiplier();
    ((v.growth_cost(c.pop) - c.food).max(0.) / surplus.max(0.01))
        .ceil()
        .min(12.)
}

pub(super) fn assess(v: &Game, pid: usize, c: &City, offer: &Order, gold: f64) -> Option<f64> {
    // Never sample hidden yields or advance the game clock.
    let mut after = v.speculative_clone();
    after.apply(pid, &offer.action).ok()?;
    if let Action::BuyPlot { pos, .. } = offer.action {
        if !after.city_citizen_plan(c.id).worked_tiles.contains(&pos) {
            return None;
        }
    }
    let before = v.city_yields(c.id);
    let improved = after.city_yields(c.id);
    let room = v.city_housing_headroom(c);
    let raised = after.city_housing_headroom(&after.cities[&c.id]);
    let turns = growth_turns(v, c, before, room)
        - growth_turns(&after, &after.cities[&c.id], improved, raised);
    // Score only the additional yield. Housing has value when there is
    // food for growth. An earlier fourth citizen can unlock a district.
    let space = raised.min(2.);
    let mult = if c.pop == 3 && v.city_specialty_district_count(c) >= 1 {
        1.25
    } else {
        0.65
    };
    let output = value(improved, space, v.turn < 60) - value(before, space, v.turn < 60);
    // Four gold buys about one production. Demand repayment in 12 turns.
    let gain = 12. * output + turns * mult - 0.25 * gold;
    (output >= 0. && gain >= 3.).then_some(gain)
}

pub(super) fn invest(v: &Game, pid: usize) -> Option<Order> {
    if !(17..=90).contains(&v.turn) || v.at_war_with_a_major(pid) {
        return None;
    }
    let p = &v.players[pid];
    let available = p.gold - 75.;
    if available < 15. || p.gold_per_turn <= 0. {
        return None;
    }
    let mut options = Vec::new();
    for city in v.player_city_ids(pid) {
        let c = &v.cities[&city];
        if c.pop > 5 || c.loyalty < 80. || c.hp < 180 || v.city_loyalty_per_turn(c) < -1. {
            continue;
        }
        let room = v.city_housing_headroom(c);
        let yield_here = v.city_yields(city);
        for kind in ["granary", "monument", "water_mill"] {
            if kind == "granary" && (room >= 2. || yield_here.food < 2. * c.pop as f64) {
                continue;
            }
            let Some(cost) = v.building_purchase_cost(pid, city, kind, "gold") else {
                continue;
            };
            if cost > available || cost <= 0. {
                continue;
            }
            let (&building, spec) = v.rules.buildings.get_key_value(kind)?;
            let bid =
                value(spec.yields, room, v.turn < 60) + if kind == "granary" { 1.5 } else { 0. };
            let buy = Order::new(
                Action::BuyBuilding {
                    city,
                    building,
                    currency: "gold".into(),
                },
                "new_city_building",
            );
            options.push((bid, cost, city, buy));
        }
        let worked = v.city_citizen_plan(city).worked_tiles;
        let floor = worked
            .iter()
            .map(|&pos| value(v.workable_tile_yields(pos), room, v.turn < 60))
            .min_by(f64::total_cmp)
            .unwrap_or(0.);
        for pos in v.map.disk(c.pos, 3) {
            if !v.player_can_see(pid, pos) {
                continue;
            }
            let Some(cost) = v.plot_purchase_cost(pid, city, pos) else {
                continue;
            };
            if cost <= 0. || cost > available {
                continue;
            }
            let bid = value(v.workable_tile_yields(pos), room, v.turn < 60) - floor;
            if bid < 1. {
                continue;
            }
            options.push((
                bid,
                cost,
                city,
                Order::new(Action::BuyPlot { city, pos, cost }, "work_new_plot"),
            ));
        }
    }
    options.sort_by_shared(|a, b| (b.0 / b.1).total_cmp(&(a.0 / a.1)));
    options
        .into_iter()
        .take(4)
        .filter_map(|(_, cost, id, order)| {
            assess(v, pid, &v.cities[&id], &order, cost).map(|payoff| (payoff, order))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, order)| order)
}
