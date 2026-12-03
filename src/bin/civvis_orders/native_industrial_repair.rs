//! Reopen a pillaged native Factory through a short repair in an idle city.
//!
//! In the native Colombia/Scythia Score loss civvis-t9-20261203T083737Z,
//! Cuenca's Workshop repair was quoted at one turn from t141, but its
//! idle t143 queue started a Research Lab. Once the Workshop was restored,
//! the t158 idle queue took a Neighborhood instead of the one-turn Factory
//! repair. Factory production stayed offline through t198. The general
//! repair-first gene takes those openings but also tries to displace the
//! almost-complete native Aerodrome and Neighborhood on other boards.
//! Only reserve these short industrial repairs over a new discretionary build.

use super::Order;
use civvis::game::Item;
use civvis::hex::offset_to_axial;
use civvis::mirror::{LiveMirror, StateCity, StateSnapshot};
use civvis::name::Name;
use civvis::Pos;
use std::collections::BTreeMap;

const WORKSHOP: &str = "BUILDING_WORKSHOP";
const FACTORY: &str = "BUILDING_FACTORY";
const MAX_SHORT_REPAIR_TURNS: f64 = 2.0;
const THREAT_RADIUS: i32 = 4;

/// Only ordinary long-horizon civilian builds yield. Unit, outer defense,
/// space, religion, wonder and ongoing production queues do not.
fn discretionary_build(verb: &str) -> bool {
    matches!(
        verb,
        "DISTRICT_NEIGHBORHOOD"
            | "DISTRICT_MBANZA"
            | "BUILDING_RESEARCH_LAB"
            | "BUILDING_STOCK_EXCHANGE"
            | "BUILDING_FOOD_MARKET"
            | "BUILDING_SHOPPING_MALL"
    )
}

fn positive_quote(city: &StateCity, product: &str) -> Option<f64> {
    city.buildable.as_ref()?.iter().find_map(|row| {
        (row.t == product && row.c.is_finite() && row.c > 0.0 && row.p.is_finite() && row.p >= 1.0)
            .then_some(row.p)
    })
}

fn short_repair(
    state: &StateSnapshot,
    city: &StateCity,
    distance: &impl Fn(Pos, Pos) -> i32,
) -> Option<(&'static str, Name, Pos, f64)> {
    // A missing translated item name alone does not establish an idle queue.
    if city.producing.is_some()
        || city.producing_hash != Some(0)
        || !city.damage.is_finite()
        || city.damage != 0.0
    {
        return None;
    }
    let pillaged = city.pillaged_buildings.as_ref()?;
    if !pillaged.iter().any(|b| b == FACTORY) || !city.buildings.iter().any(|b| b == FACTORY) {
        return None;
    }
    let site = city.districts.iter().find(|d| {
        d.complete
            && !d.pillaged
            && matches!(
                d.kind.as_str(),
                "DISTRICT_INDUSTRIAL_ZONE" | "DISTRICT_HANSA" | "DISTRICT_OPPIDUM"
            )
    })?;
    let center = offset_to_axial(city.x, city.y);
    let site = offset_to_axial(site.x, site.y);
    let enemies = state
        .hostiles
        .iter()
        .chain(
            state
                .rivals
                .iter()
                .filter(|r| r.at_war)
                .flat_map(|r| r.units.iter()),
        )
        .chain(
            state
                .minors
                .iter()
                .filter(|m| m.at_war)
                .flat_map(|m| m.units.iter()),
        );
    if enemies
        .filter(|u| u.combat > 0.0 || u.ranged > 0.0)
        .any(|u| {
            let pos = offset_to_axial(u.x, u.y);
            distance(center, pos).min(distance(site, pos)) <= THREAT_RADIUS
        })
    {
        return None;
    }

    let (verb, building) = if pillaged.iter().any(|b| b == WORKSHOP) {
        (WORKSHOP, civvis::name!("workshop"))
    } else {
        (FACTORY, civvis::name!("factory"))
    };
    let turns = positive_quote(city, verb)?;
    (turns <= MAX_SHORT_REPAIR_TURNS).then_some((verb, building, site, turns))
}

fn replace_orders(
    state: &StateSnapshot,
    orders: &mut [Order],
    ours: &mut BTreeMap<i64, String>,
    distance: impl Fn(Pos, Pos) -> i32,
    legal: impl Fn(i64, &Item) -> bool,
) -> usize {
    if state.frame != 0 {
        return 0;
    }
    let mut changed = 0;
    for city in &state.cities {
        let mut city_orders = orders
            .iter_mut()
            .filter(|o| o.subject == Some(city.id))
            .filter(|o| matches!(o.kind, "produce" | "produce_next" | "buy" | "purchase"));
        let Some(order) = city_orders.next() else {
            continue;
        };
        if order.kind != "produce" || city_orders.next().is_some() {
            continue;
        }
        let Some(previous) = order.verb.as_deref().filter(|v| discretionary_build(v)) else {
            continue;
        };
        let Some((verb, repair, pos, turns)) = short_repair(state, city, &distance) else {
            continue;
        };
        if !positive_quote(city, previous).is_some_and(|other| other > turns)
            || !legal(city.id, &Item::Repair { repair, pos })
        {
            continue;
        }
        order.verb = Some(verb.to_owned());
        // Firaxis repairs a building via the same production command as the
        // building itself. Unlike district placement, it does not take a plot.
        order.pos = None;
        ours.insert(city.id, verb.to_owned());
        changed += 1;
    }
    changed
}

pub(super) fn prioritize(
    mirror: &LiveMirror,
    state: &StateSnapshot,
    orders: &mut [Order],
    ours: &mut BTreeMap<i64, String>,
) -> usize {
    replace_orders(
        state,
        orders,
        ours,
        |a, b| mirror.game.wdist(a, b),
        |host_city, item| {
            let Some(&cid) = mirror.cid_of.get(&host_city) else {
                return false;
            };
            let Item::Repair { repair, .. } = item else {
                return false;
            };
            // The native refusal logs BUILDING_WORKSHOP, not Repair, so the
            // bridge's cooldown carries building:workshop, not repair:workshop.
            !mirror
                .game
                .blocked_production
                .get(&cid)
                .is_some_and(|items| items.contains(&format!("building:{repair}")))
                && mirror.game.can_produce(0, cid, item)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot(workshop_pillaged: bool) -> StateSnapshot {
        let (pillaged, name, cost, progress) = if workshop_pillaged {
            (vec![WORKSHOP, FACTORY], WORKSHOP, 97, 72)
        } else {
            (vec![FACTORY], FACTORY, 165, 123)
        };
        serde_json::from_value(json!({
            "turn": 143,
            "cities": [{
                "id": 327684, "x": 16, "y": 10, "producing_hash": 0, "damage": 0,
                "buildings": [WORKSHOP, FACTORY],
                "pillaged_buildings": pillaged,
                "districts": [{"type": "DISTRICT_INDUSTRIAL_ZONE", "x": 14, "y": 9}],
                "buildable": [
                    {"t": name, "p": 1, "c": cost, "pr": progress},
                    {"t": "BUILDING_RESEARCH_LAB", "p": 7, "c": 220},
                    {"t": "DISTRICT_NEIGHBORHOOD", "p": 3, "c": 148}
                ]
            }]
        }))
        .unwrap()
    }

    fn order(verb: &str) -> Order {
        Order {
            kind: "produce",
            subject: Some(327684),
            verb: Some(verb.to_owned()),
            pos: Some((15, 12)),
        }
    }

    fn rewrite(state: &StateSnapshot, orders: &mut [Order]) -> (usize, BTreeMap<i64, String>) {
        let mut ours = BTreeMap::new();
        let n = replace_orders(state, orders, &mut ours, civvis::hex::distance, |_, _| true);
        (n, ours)
    }

    #[test]
    fn native_industrial_repair_uses_prerequisite_then_factory_on_idle_boards() {
        for (damaged_workshop, previous, expected) in [
            (true, "BUILDING_RESEARCH_LAB", WORKSHOP),
            (false, "DISTRICT_NEIGHBORHOOD", FACTORY),
        ] {
            let mut orders = [order(previous)];
            let (n, ours) = rewrite(&snapshot(damaged_workshop), &mut orders);
            assert_eq!(n, 1);
            assert_eq!(orders[0].verb.as_deref(), Some(expected));
            assert_eq!(orders[0].pos, None);
            assert_eq!(ours.get(&327684).map(String::as_str), Some(expected));
        }
    }

    #[test]
    fn native_industrial_repair_keeps_finishing_and_unidentified_host_heads() {
        let mut state = snapshot(true);
        assert_eq!(rewrite(&state, &mut [order("UNIT_BOMBER")]).0, 0);
        state.cities[0].producing = Some("DISTRICT_AERODROME".to_owned());
        state.cities[0].production_turns = 1.0;
        assert_eq!(rewrite(&state, &mut [order("BUILDING_RESEARCH_LAB")]).0, 0);
        state.cities[0].producing = None;
        state.cities[0].producing_hash = Some(-574757430);
        assert_eq!(rewrite(&state, &mut [order("BUILDING_RESEARCH_LAB")]).0, 0);
        state.cities[0].producing_hash = None;
        assert_eq!(rewrite(&state, &mut [order("BUILDING_RESEARCH_LAB")]).0, 0);
    }

    #[test]
    fn native_industrial_repair_defers_to_threats_or_competing_orders() {
        let mut state = snapshot(false);
        let rival = serde_json::from_value(json!({
            "at_war": true, "units": [{"kind": "UNIT_BOMBARD", "x": 13, "y": 9, "combat": 48}]
        }))
        .unwrap();
        state.rivals.push(rival);
        assert_eq!(rewrite(&state, &mut [order("DISTRICT_NEIGHBORHOOD")]).0, 0);
        state.rivals[0].at_war = false;
        let mut orders = [
            order("DISTRICT_NEIGHBORHOOD"),
            Order {
                kind: "buy",
                ..order("UNIT_BOMBER")
            },
        ];
        assert_eq!(rewrite(&state, &mut orders).0, 0);
        assert_eq!(rewrite(&state, &mut [order("DISTRICT_NEIGHBORHOOD")]).0, 1);
    }

    #[test]
    fn native_industrial_repair_requires_short_legal_quote_and_live_damaged_factory() {
        let mut state = snapshot(true);
        let mut orders = [order("BUILDING_RESEARCH_LAB")];
        assert_eq!(
            replace_orders(
                &state,
                &mut orders,
                &mut BTreeMap::new(),
                civvis::hex::distance,
                |_, _| false
            ),
            0
        );
        state.cities[0].buildable.as_mut().unwrap()[0].p = 4.0;
        assert_eq!(rewrite(&state, &mut orders).0, 0);
        state.cities[0].buildable.as_mut().unwrap()[0].p = 1.0;
        state.cities[0].pillaged_buildings = Some(vec![WORKSHOP.to_owned()]);
        assert_eq!(rewrite(&state, &mut orders).0, 0);
    }

    #[test]
    fn native_industrial_repair_obeys_the_native_building_refusal_cooldown() {
        use civvis::mirror::{Snapshot, TilesChunk};

        let mut state = snapshot(true);
        let c = &mut state.cities[0];
        c.pop = 4;
        c.capital = true;
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: state.turn,
            width: 22,
            height: 18,
            chunk: 1,
            plots: [(16, 10), (14, 9)]
                .into_iter()
                .map(|(x, y)| {
                    serde_json::from_value(json!({
                        "x": x, "y": y, "t": "TERRAIN_GRASS", "o": 0, "oc": 327684
                    }))
                    .unwrap()
                })
                .collect(),
        }]);
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let mut orders = [order("BUILDING_RESEARCH_LAB")];
        assert_eq!(
            prioritize(&mirror, &state, &mut orders, &mut BTreeMap::new()),
            1
        );
        state
            .refused_production
            .entry(327684)
            .or_default()
            .insert(WORKSHOP.to_owned());
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let mut orders = [order("BUILDING_RESEARCH_LAB")];
        assert_eq!(
            prioritize(&mirror, &state, &mut orders, &mut BTreeMap::new()),
            0
        );
        assert_eq!(orders[0].verb.as_deref(), Some("BUILDING_RESEARCH_LAB"));
    }
}
