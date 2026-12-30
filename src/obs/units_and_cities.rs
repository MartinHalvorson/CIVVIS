//! The units and cities of an observation.

use super::*;
use crate::fast_map::FastMap;

/// Every unit `viewer` knows of, as text for the page or as a tree.
pub(super) fn units(viewer: &Viewer, for_the_page: bool) -> Listed {
    let g = viewer.g;
    let mut units = Listed::with_capacity(for_the_page, g.units.len(), 320);
    let mut list_unit = |u: &Unit| units.push_onto(u, |fields| unit_extras(viewer, u, fields));
    if viewer.omniscient {
        g.units.values().for_each(&mut list_unit);
    } else {
        known_units(viewer).into_values().for_each(&mut list_unit);
    }
    units
}

/// The units a seat knows of: its own, those it can make out, and while it is
/// acting those it has met this turn and lost sight of since.
fn known_units<'a>(viewer: &Viewer<'a>) -> BTreeMap<u32, &'a Unit> {
    let (g, pid) = (viewer.g, viewer.pid);
    let in_sight = |u: &Unit| {
        let observed_pos = u.air_patrol_pos.unwrap_or(u.pos);
        viewer.in_sight.contains(&observed_pos)
    };
    let mut known: BTreeMap<u32, &Unit> = g
        .units
        .values()
        .filter(|u| u.owner == pid || (in_sight(u) && viewer.makes_out(u.id)))
        .map(|unit| (unit.id, unit))
        .collect();
    if g.current == pid {
        for unit in viewer.player().turn_units.values() {
            if !in_sight(unit) {
                known.entry(unit.id).or_insert(unit);
            }
        }
    }
    known
}

/// What an observation says of a unit besides the unit's own fields.
fn unit_extras(viewer: &Viewer, u: &Unit, out: &mut Fields) {
    let (g, pid) = (viewer.g, viewer.pid);
    out.put("embarked", g.is_embarked(u));
    if let Some(person) = g.commander_person(u.id) {
        out.put("person", person);
    }
    // Reachability is an interactive-player affordance. Computing it
    // for every unit of the currently observed AI can dominate late-
    // game spectator responses even though spectate mode has no legal
    // movement actions.
    if u.owner == pid && viewer.interactive {
        let board = viewer.planning_board(u.id);
        out.put("reachable", board.reachable(u.id));
        // What it has at the start of a turn, with a leader's, a Great
        // General's or a promotion's share. The type's own Movement read "5/4".
        out.put("max_moves", g.unit_max_moves(u.id));
        // The per-edge companion: which single steps the remaining
        // movement affords, so a client can draw how the range is
        // entered. Only the engine knows step costs, rivers and ZOC,
        // so the client must not re-derive these from `reachable`.
        out.put("reach_steps", board.reach_steps(u.id));
        if let Some((target, gold, _)) = g.unit_gold_upgrade_offer(pid, u.id) {
            out.put("upgrade", json!({ "to": target, "gold": gold }));
        }
    }
    // Whether the unit has been left behind by the ruleset is worth
    // showing even when the upgrade itself is out of reach this turn.
    if u.owner == pid || viewer.omniscient {
        out.put("obsolete", g.unit_is_obsolete(u.owner, u.kind));
    }
}

/// What the standings average, by city.
pub(super) type CityMetrics = FastMap<u32, CityObsMetrics>;

enum KnownCity<'a> {
    Live(&'a City),
    Remembered(&'a RememberedCity),
}

/// Every city `viewer` knows of, as text for the page or as a tree, and what
/// the standings average of those it sees the inside of.
pub(super) fn cities(viewer: &Viewer, for_the_page: bool) -> (Listed, CityMetrics) {
    let (g, pid) = (viewer.g, viewer.pid);
    let mut city_metrics = CityMetrics::default();
    let mut cities = Listed::with_capacity(for_the_page, g.cities.len(), 768);
    let list_city = |city: KnownCity<'_>| match city {
        KnownCity::Remembered(city) => {
            let mut memory = city.clone();
            g.refresh_defending_district_memory(&mut memory, &viewer.in_sight);
            // Access opens a city whether or not anybody stands in sight of it.
            let inside = g
                .cities
                .get(&city.id)
                .filter(|now| now.owner == city.owner && g.sees_inside_city(pid, now));
            if let Some(now) = inside {
                memory.pop = now.pop;
            }
            cities.push(|fields| {
                remembered_city(&memory, fields);
                if let Some(now) = inside {
                    city_inside(g, now, fields);
                }
            });
        }
        KnownCity::Live(city) => {
            let metrics = cities.push(|fields| {
                live_city(g, pid, city, viewer.omniscient, &viewer.in_sight, fields)
            });
            if let Some(metrics) = metrics {
                city_metrics.insert(city.id, metrics);
            }
        }
    };
    if viewer.omniscient {
        g.cities.values().map(KnownCity::Live).for_each(list_city);
    } else {
        known_cities(viewer).into_values().for_each(list_city);
    }
    (cities, city_metrics)
}

/// The cities a seat knows of: its own and those in sight as they are, the
/// others as whoever saw them last remembers them.
fn known_cities<'a>(viewer: &Viewer<'a>) -> BTreeMap<u32, KnownCity<'a>> {
    let mut freshest: BTreeMap<u32, &RememberedCity> = BTreeMap::new();
    for seat in viewer.watching_seats() {
        for memory in seat.remembered_cities.values() {
            if viewer.has_explored(&memory.pos) && !viewer.in_sight.contains(&memory.pos) {
                let known = freshest.entry(memory.id).or_insert(memory);
                if memory.seen_turn > known.seen_turn {
                    *known = memory;
                }
            }
        }
    }
    let mut known: BTreeMap<u32, KnownCity> = freshest
        .into_iter()
        .map(|(id, memory)| (id, KnownCity::Remembered(memory)))
        .collect();
    for city in viewer.g.cities.values() {
        if city.owner == viewer.pid || viewer.in_sight.contains(&city.pos) {
            known.insert(city.id, KnownCity::Live(city));
        }
    }
    known
}

/// Whose each city the seat knows of is, as far as it knows.
pub(super) fn known_city_owners(viewer: &Viewer) -> BTreeMap<u32, usize> {
    let owner = |city: KnownCity| match city {
        KnownCity::Remembered(city) => city.owner,
        KnownCity::Live(city) => city.owner,
    };
    let known = known_cities(viewer).into_iter();
    known.map(|(id, city)| (id, owner(city))).collect()
}
