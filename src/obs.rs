//! JSON observation builder (fog-of-war view for a player) — feeds the GUI
//! and any external agent speaking the JSON protocol.
use crate::shared_sort::SharedSort;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::game::{
    City, Game, Item, RememberedCity, Unit, UnitMoveTrail, DIPLOMATIC_VICTORY_POINTS,
    EXOPLANET_TARGETS,
};
use crate::name::Name;
use crate::world::Tile;
use crate::Pos;

pub fn observation(g: &Game, pid: usize) -> Value {
    obs_impl(g, pid, false, true)
}

/// The technology that teaches a people to read their bearing off the sky.
///
/// Sailing put them out of sight of the coast and astrology gave them the
/// figures to steer by; together they are the point at which a civilization can
/// say which way is north rather than only which way it came from. Until then a
/// map faces the direction it was first seen from, which the viewer keeps in
/// `found_north` below — a presentation rule, so it is reported rather than
/// enforced, but it is reported from here so the client is not left deciding
/// which discovery it was.
pub const NORTH_TECH: &str = "celestial_navigation";

/// The discoveries at which a people can say their world is a ball.
///
/// Two civilizations reach it two different ways and both are here: the sailors
/// who came home from the west having set out to the east, and the scholars who
/// read the round shadow the Earth throws on the Moon. Either is proof, so
/// either opens it — a naval empire and a scholarly one both get there, by
/// their own road. Hypatia edited the tables the second argument is made from,
/// and brings it forward for whoever recruits her.
///
/// Until one of them lands, a Planet world is drawn as a surface with no edge a
/// viewer can find: the camera stops while the horizon is still off-frame, so
/// there is no silhouette, no space around it, and nothing in the sky. Like
/// `NORTH_TECH` this is a presentation rule — nothing in the simulation turns
/// on it — but it is decided here rather than in the viewer so the client is
/// not left inventing which discovery it was.
pub const GLOBE_TECHS: [&str; 2] = ["cartography", "astronomy"];
pub const GLOBE_GREAT_PERSON: &str = "hypatia";

/// The project that puts an eye above the air.
///
/// The Moon and Mars are naked-eye objects: a people who know their own world
/// is a ball can place them, and they stand in the sky from that moment. A
/// planet around another star is not visible from the ground at all — it takes
/// an instrument above the atmosphere to know there is one — so the far end of
/// the system opens only once a civilization has actually put something up
/// there.
pub const EXOPLANET_EYE: &str = "launch_earth_satellite";

/// Whether this civilization has the round world, by discovery, by recruit, or
/// by having sailed round it: a people who set out west and came home from the
/// east have proved the thing on the water, and do not also need to read it in
/// a book.
pub fn knows_globe(p: &crate::game::Player) -> bool {
    p.went_around
        || GLOBE_TECHS
            .iter()
            .any(|tech| p.techs.contains(&Name::new(tech)))
        || p.great_people
            .iter()
            .any(|id| id.as_str() == GLOBE_GREAT_PERSON)
}

/// The instruments that reach past what an eye can see.
///
/// The five wandering stars are naked-eye objects and always were: Mercury,
/// Venus, Mars, Jupiter and Saturn are in every sky anybody has ever looked at,
/// and a people who know their world is a ball can place all five of them. The
/// rung above is the one the telescope opened, and it opened as one rung —
/// Uranus in 1781, Ceres in 1801, Neptune in 1846 by being predicted before it
/// was looked for, and in 1838 the first measured distance to another star. So
/// this gate hands over the outer system and a neighbourhood with real
/// distances in it at the same moment, because that is when both arrived.
///
/// Newton is the recruit who does it without the discovery, for the same reason
/// Hypatia opens the globe: he built the reflecting telescope every one of
/// those findings was made with a descendant of.
pub const OUTER_SYSTEM_TECHS: [&str; 1] = ["scientific_theory"];
pub const OUTER_SYSTEM_GREAT_PERSON: &str = "isaac_newton";

/// Whether this civilization can see past the five wanderers. A people who have
/// not proved their world round are not handed the outer planets by a tech:
/// there is no system to put them in yet.
pub fn sees_outer_system(p: &crate::game::Player) -> bool {
    knows_globe(p)
        && (OUTER_SYSTEM_TECHS
            .iter()
            .any(|tech| p.techs.contains(&Name::new(tech)))
            || p.great_people
                .iter()
                .any(|id| id.as_str() == OUTER_SYSTEM_GREAT_PERSON)
            || p.science_projects.contains(EXOPLANET_EYE))
}

/// The shape of a Planet world, for a client that has to draw it.
///
/// A globe cannot be drawn from tile coordinates the way a flat map can: the
/// storage rectangle is not a picture of anything. This hands over the real
/// thing — where each tile sits on the sphere and what its outline is — once,
/// keyed by the subdivision frequency it belongs to, so a client asks for it
/// when it first sees a Planet game and never again. It is left out of the
/// ordinary observation, which is already close to a megabyte and is polled
/// every turn.
///
/// Corners are shared by the three tiles that meet at them and are sent once
/// each, as thousandths, with every tile naming its own by index. The order of
/// a tile's corners is the order of its neighbours, counter-clockwise seen
/// from outside the globe.
///
/// A tetrahedron's is the same message with its faces added, as outward unit
/// normals, its corners, and how far a face is from the centre.
pub fn planet_geometry(g: &Game) -> Option<Value> {
    const SCALE: f64 = 10_000.0;
    let sphere = g.map.sphere()?;
    let mut corners: Vec<i64> = Vec::new();
    let mut seen: BTreeMap<[i64; 3], usize> = BTreeMap::new();
    let mut cells: Vec<Vec<i64>> = Vec::with_capacity(sphere.len());
    for cell in sphere.cells() {
        let mut entry = vec![cell.pos.0 as i64, cell.pos.1 as i64];
        for corner in &cell.corners {
            let key = [
                (corner[0] * SCALE).round() as i64,
                (corner[1] * SCALE).round() as i64,
                (corner[2] * SCALE).round() as i64,
            ];
            let next = seen.len();
            let index = *seen.entry(key).or_insert_with(|| {
                corners.extend_from_slice(&key);
                next
            });
            entry.push(index as i64);
        }
        cells.push(entry);
    }
    let mut geometry = json!({
        "frequency": sphere.frequency(),
        "scale": SCALE,
        "corners": corners,
        "cells": cells,
    });
    // A solid drawn with flat faces says which faces. Its corners are still
    // directions, as a globe's are: the page puts each back on its face, and
    // anything that only wants directions keeps the round lattice.
    let solid = sphere.solid();
    let faces = solid.faces();
    if !faces.is_empty() {
        geometry["solid"] = json!(solid.id());
        geometry["faces"] = json!(faces);
        geometry["vertices"] = json!(solid.vertices());
        geometry["inradius"] = json!(solid.inradius());
    }
    Some(geometry)
}

/// Fog-free view of the whole world from `pid`'s empire perspective —
/// feeds the spectator (watch-the-AIs) GUI mode.
pub fn observation_spectator(g: &Game, pid: usize) -> Value {
    obs_impl(g, pid, true, false)
}

/// The played seat's observation with the fog lifted: everything an
/// omniscient spectator is shown, and still the seat's own reach to act with.
/// The Sim debugger's reveal view (`server/debugger.rs`); the rules are not
/// changed by looking, only what the page is told.
pub fn observation_revealed(g: &Game, pid: usize) -> Value {
    obs_impl(g, pid, true, true)
}

/// Currently visible and ever-explored tile sets for `pid`, including
/// Level-2+ military-alliance shared vision. Every fog-honest observation
/// surface (the JSON protocol and the tensor builder) derives from this one
/// contract.
pub fn visibility(g: &Game, pid: usize) -> (BTreeSet<Pos>, BTreeSet<Pos>) {
    let p = &g.players[pid];
    let vis = g.player_visibility(pid);
    let mut explored = p.explored.to_btree();
    for (partner, alliance) in &p.alliances {
        if alliance.ends > g.turn && alliance.kind == "military" && alliance.level >= 2 {
            explored.extend(g.players[*partner].explored.iter().copied());
        }
    }
    (vis, explored)
}

/// What can be read off one unit by somebody looking at it: how far it
/// reaches on a turn's movement, and what it can see from where it stands.
///
/// The observation deliberately does not carry this for every unit — one
/// flow per unit per frame dominated late-game spectator responses, which is
/// why `reachable` is built only for the seat that can actually act. So it is
/// asked for one unit at a time, when a viewer points at one.
///
/// `viewer` is the seat the question is asked on behalf of, or `None` for the
/// omniscient spectator, and it is the *same* seat the observation was built
/// for — otherwise this hands back ground that view has never been shown. Two
/// rules follow from that and neither is optional:
///
/// * A unit nobody in that view can see is not a unit to ask about. The answer
///   is an error rather than an empty range, because "no range" is itself a
///   claim about a unit the viewer is not entitled to have located.
/// * Both sets are clipped to ground that view has explored. A Knight's reach
///   runs over country its owner knows and the watcher may not, and the
///   perimeter of that reach would draw the coastline of a continent nobody
///   in this game has sailed to.
///
/// The movement set spends a whole turn's allowance and reads through other
/// units on purpose — see [`Game::threat_reach`]. The sight set is real,
/// terrain and promotions included, which is what makes a hill worth pointing
/// at.
pub fn unit_intel(g: &Game, viewer: Option<usize>, uid: u32) -> Value {
    let Some(unit) = g.units.get(&uid) else {
        return json!({"error": "no such unit"});
    };
    let seen: Option<BTreeSet<Pos>> = match viewer {
        None => None,
        Some(pid) => {
            let (vis, explored) = visibility(g, pid);
            let at = unit.air_patrol_pos.unwrap_or(unit.pos);
            let watched = unit.owner == pid
                || (vis.contains(&at)
                    && g.visibility_viewers(pid)
                        .into_iter()
                        .any(|watcher| g.unit_visible_to(uid, watcher)));
            if !watched {
                return json!({"error": "that unit is not in view"});
            }
            Some(explored)
        }
    };
    let known = |tiles: Vec<Pos>| -> Vec<Value> {
        tiles
            .into_iter()
            .filter(|pos| seen.as_ref().is_none_or(|explored| explored.contains(pos)))
            .map(|pos| json!([pos.0, pos.1]))
            .collect()
    };
    json!({
        "error": Value::Null,
        "unit": uid,
        "owner": unit.owner,
        "kind": unit.kind,
        "pos": [unit.pos.0, unit.pos.1],
        "moves_left": round1(unit.moves_left),
        "sight": g.unit_sight(uid),
        "reachable": known(g.threat_reach(uid)),
        "vision": known(g.unit_visible_tiles(uid).into_iter().collect()),
    })
}

/// Read-only, fog-of-war view used when a spectator chooses a civilization's
/// perspective. It intentionally omits expensive interactive affordances such
/// as per-unit reachability because the AI remains in control of the seat.
pub fn observation_player_view(g: &Game, pid: usize) -> Value {
    obs_impl(g, pid, false, false)
}

fn obs_impl(g: &Game, pid: usize, omniscient: bool, interactive: bool) -> Value {
    let p = &g.players[pid];
    let viewers: Vec<usize> = if omniscient {
        Vec::new()
    } else {
        g.visibility_viewers(pid).into_iter().collect()
    };
    let vis: BTreeSet<Pos> = if omniscient {
        BTreeSet::new()
    } else {
        g.player_visibility(pid)
    };
    // A spectator has explored exactly the visible map. Only a fogged
    // perspective needs a separate set for remembered ground.
    let remembered = (!omniscient).then(|| {
        let mut explored = p.explored.to_btree();
        for viewer in &viewers {
            if *viewer != pid {
                explored.extend(g.players[*viewer].explored.iter().copied());
            }
        }
        explored
    });
    let explored = remembered.as_ref().unwrap_or(&vis);
    // Where this player's cities are currently building districts. Adjacency
    // matters most before the district exists, so a site under construction
    // reports what it will be worth.
    let planned: BTreeMap<Pos, Name> = g
        .cities
        .values()
        // Build queues are private, and this is read off one: the same rule
        // `live_city_json` applies to `queue` applies here.
        .filter(|city| omniscient || city.owner == pid)
        .flat_map(|city| city.queue.iter())
        .filter_map(|item| match item {
            Item::District { district, pos } => Some((*pos, *district)),
            _ => None,
        })
        .collect();
    // A seated player gets only their own Tourism sources, matching Civ VI's
    // Tourism lens. The omniscient spectator combines every major empire so
    // the same lens remains useful while watching the whole world.
    let tourism_by_tile = if omniscient {
        let mut combined = BTreeMap::new();
        for player in &g.players {
            if !player.is_minor && !player.is_barbarian {
                for (position, amount) in g.tourism_by_tile(player.id) {
                    *combined.entry(position).or_default() += amount;
                }
            }
        }
        combined
    } else {
        g.tourism_by_tile(pid)
    };
    // What each civilization has made over the game so far, for the
    // standings to set beside what it makes a turn.
    let totals = yield_totals(g);
    let revealed = revealed_resources(g, pid, omniscient);
    let marks_asked = tile_marks_asked();
    let for_the_page = marks_asked
        .as_ref()
        .is_some_and(|request| request.whole_map_as_text);
    let _left_out = for_the_page.then(ForThePage::begin);
    let as_marks = marks_asked.is_some();
    // In a full spectator frame, both sight lists are the positions of the
    // tiles in this very order. Only a reader that can restore the lists
    // after applying its tile patch may use this representation.
    let mut sight_from_tiles = omniscient
        && !interactive
        && marks_asked
            .as_ref()
            .is_some_and(|request| request.sight_from_tiles);
    if omniscient {
        g.prepare_map_tile_queries();
    }
    let tile_ctx = TileObsCtx {
        g,
        revealed: &revealed,
        tourism_by_tile: &tourism_by_tile,
    };
    let mut camps_from_docs: Vec<Value> = Vec::new();
    let tiles: Vec<Value> = if omniscient {
        let dense = g.map.tiles.is_complete_dense();
        let tile_count = g.map.tiles.len();
        if let Some(request) = marks_asked {
            let prior_held = request.held;
            let held_slice = prior_held
                .as_deref()
                .filter(|held| held.len() == tile_count);
            let mut marks = Vec::with_capacity(tile_count);
            // A page that holds no tiles is sent every one of them, and a
            // caller that can carry them as text is spared a tree of each.
            let mut text = (request.whole_map_as_text && held_slice.is_none())
                .then(|| WholeMapText::with_capacity(tile_count));
            let mut values = Vec::with_capacity(if text.is_some() { 0 } else { tile_count });
            let mut skipped = false;
            for tile in g.map.tiles.values() {
                if !dense && !g.map.tiles.contains_key(&tile.pos) {
                    skipped = true;
                    continue;
                }
                let at = marks.len();
                let owner_city = tile.owner_city.and_then(|city| g.cities.get(&city));
                let owner = TileOwner {
                    owner: owner_city.map(|city| city.owner),
                    city_name: owner_city.map(|city| city.name.as_str()),
                };
                let tile_planned = if planned.is_empty() {
                    None
                } else {
                    planned.get(&tile.pos).copied()
                };
                let doc = tile_doc(
                    &tile_ctx,
                    tile,
                    owner,
                    TileLiveness::Live { on_map: true },
                    tile_planned,
                );
                if doc.improvement == Some(crate::name!("barbarian_camp")) {
                    camps_from_docs.push(json!(doc.pos));
                }
                let mark = tile_mark::mark_of(&doc);
                marks.push(mark);
                if let Some(text) = &mut text {
                    text.push(&doc);
                    continue;
                }
                let emit = skipped || held_slice.is_none_or(|held| held[at] != mark);
                values.push(emit.then(|| serde_json::to_value(&doc).unwrap_or(Value::Null)));
            }
            if skipped && held_slice.is_some() {
                for (at, tile) in g
                    .map
                    .tiles
                    .values()
                    .filter(|tile| dense || g.map.tiles.contains_key(&tile.pos))
                    .enumerate()
                {
                    if values[at].is_none() {
                        let owner_city = tile.owner_city.and_then(|city| g.cities.get(&city));
                        let owner = TileOwner {
                            owner: owner_city.map(|city| city.owner),
                            city_name: owner_city.map(|city| city.name.as_str()),
                        };
                        let tile_planned = if planned.is_empty() {
                            None
                        } else {
                            planned.get(&tile.pos).copied()
                        };
                        let doc = tile_doc(
                            &tile_ctx,
                            tile,
                            owner,
                            TileLiveness::Live { on_map: true },
                            tile_planned,
                        );
                        values[at] = Some(serde_json::to_value(&doc).unwrap_or(Value::Null));
                    }
                }
            }
            sight_from_tiles &= marks.len() == tile_count;
            TILE_MARKS.with(|slot| {
                *slot.borrow_mut() = Some(MarkRequest::Answered(FrameTileMarks {
                    marks,
                    values,
                    text,
                    units: None,
                    #[cfg(any(target_arch = "wasm32", test))]
                    held: prior_held,
                    #[cfg(any(target_arch = "wasm32", test))]
                    places: Vec::new(),
                    #[cfg(any(target_arch = "wasm32", test))]
                    added: None,
                }))
            });
            Vec::new()
        } else {
            let mut out = Vec::with_capacity(tile_count);
            for tile in g.map.tiles.values() {
                if !dense && !g.map.tiles.contains_key(&tile.pos) {
                    continue;
                }
                let owner_city = tile.owner_city.and_then(|city| g.cities.get(&city));
                let owner = TileOwner {
                    owner: owner_city.map(|city| city.owner),
                    city_name: owner_city.map(|city| city.name.as_str()),
                };
                let tile_planned = if planned.is_empty() {
                    None
                } else {
                    planned.get(&tile.pos).copied()
                };
                let doc = tile_doc(
                    &tile_ctx,
                    tile,
                    owner,
                    TileLiveness::Live { on_map: true },
                    tile_planned,
                );
                out.push(serde_json::to_value(&doc).unwrap_or(Value::Null));
            }
            out
        }
    } else {
        let mut tile_docs: Vec<TileDoc> = if as_marks {
            Vec::with_capacity(explored.len())
        } else {
            Vec::new()
        };
        let out: Vec<Value> = explored
            .iter()
            .filter_map(|pos| {
                let live = vis.contains(pos);
                let (tile, owner, liveness) = if live {
                    let tile = g.map.get(*pos)?;
                    let owner_city = tile.owner_city.and_then(|city| g.cities.get(&city));
                    let owner = TileOwner {
                        owner: owner_city.map(|city| city.owner),
                        city_name: owner_city.map(|city| city.name.as_str()),
                    };
                    let on_map = tile.pos == *pos || g.map.tiles.contains_key(&tile.pos);
                    (tile, owner, TileLiveness::Live { on_map })
                } else {
                    // Whose memory of this hex is the freshest. The stamp sits
                    // beside the remembered map rather than inside it.
                    let (memory, _) = viewers
                        .iter()
                        .filter_map(|viewer| {
                            let seat = &g.players[*viewer];
                            seat.remembered_tiles
                                .get(pos)
                                .map(|memory| (memory, seat.remembered_tiles.seen_turn(pos)))
                        })
                        .max_by_key(|(_, seen)| *seen)?;
                    (
                        &memory.tile,
                        TileOwner {
                            owner: memory.owner,
                            city_name: None,
                        },
                        TileLiveness::Remembered,
                    )
                };
                let tile_planned = if live && !planned.is_empty() {
                    planned.get(pos).copied()
                } else {
                    None
                };
                if as_marks {
                    sight_from_tiles &= tile.pos == *pos;
                    tile_docs.push(tile_doc(&tile_ctx, tile, owner, liveness, tile_planned));
                    return None;
                }
                let doc = tile_doc(&tile_ctx, tile, owner, liveness, tile_planned);
                Some(serde_json::to_value(&doc).unwrap_or(Value::Null))
            })
            .collect();
        if let Some(request) = marks_asked {
            sight_from_tiles &= tile_docs.len() == vis.len();
            let marks: Vec<u64> = tile_docs.iter().map(tile_mark::mark_of).collect();
            let places: Vec<Pos> = tile_docs.iter().map(|doc| doc.pos.into()).collect();
            let prior_held = request.held;
            let added = prior_held
                .as_deref()
                .and_then(|held| tiles_added(&request.places, held.len(), &places));
            let held = prior_held
                .as_deref()
                .filter(|held| held.len() == marks.len() || added.is_some());
            // How many of the new tiles stand before the one being written: the
            // page's own list is that much shorter there.
            let mut new_before = 0;
            let values = tile_docs
                .iter()
                .enumerate()
                .map(|(at, doc)| {
                    if doc.improvement == Some(crate::name!("barbarian_camp")) {
                        camps_from_docs.push(json!(doc.pos));
                    }
                    let is_new = added
                        .as_ref()
                        .is_some_and(|added| added.get(new_before) == Some(&at));
                    new_before += usize::from(is_new);
                    (is_new || held.is_none_or(|held| held[at - new_before] != marks[at]))
                        .then(|| serde_json::to_value(doc).unwrap_or(Value::Null))
                })
                .collect();
            TILE_MARKS.with(|slot| {
                *slot.borrow_mut() = Some(MarkRequest::Answered(FrameTileMarks {
                    marks,
                    values,
                    text: None,
                    units: None,
                    #[cfg(any(target_arch = "wasm32", test))]
                    held: prior_held,
                    #[cfg(any(target_arch = "wasm32", test))]
                    places,
                    #[cfg(any(target_arch = "wasm32", test))]
                    added,
                }))
            });
        }
        out
    };
    let unit_list = |units: &mut dyn Iterator<Item = &Unit>| {
        if for_the_page {
            answer_units_as_text(units_text(g, pid, units, omniscient, interactive));
            return Value::Null;
        }
        units
            .map(|u| unit_obs_json(g, pid, u, omniscient, interactive))
            .collect()
    };
    let units = if omniscient {
        unit_list(&mut g.units.values())
    } else {
        let mut known_units: BTreeMap<u32, &Unit> = g
            .units
            .values()
            .filter(|u| {
                let observed_pos = u.air_patrol_pos.unwrap_or(u.pos);
                u.owner == pid
                    || (vis.contains(&observed_pos)
                        && viewers
                            .iter()
                            .any(|viewer| g.unit_visible_to(u.id, *viewer)))
            })
            .map(|unit| (unit.id, unit))
            .collect();
        if g.current == pid {
            for unit in p.turn_units.values() {
                let observed_pos = unit.air_patrol_pos.unwrap_or(unit.pos);
                if !vis.contains(&observed_pos) {
                    known_units.entry(unit.id).or_insert(unit);
                }
            }
        }
        unit_list(&mut known_units.into_values())
    };
    let mut unit_counts: Vec<(usize, usize)> = vec![(0, 0); g.players.len()];
    for unit in g.units.values() {
        if let Some(counts) = unit_counts.get_mut(unit.owner) {
            counts.0 += 1;
            if g.rules
                .units
                .get_interned(unit.kind)
                .is_some_and(|spec| spec.class == "military")
            {
                counts.1 += 1;
            }
        }
    }
    let mut cities_by_owner: Vec<Vec<&City>> = vec![Vec::new(); g.players.len()];
    for city in g.cities.values() {
        if let Some(bucket) = cities_by_owner.get_mut(city.owner) {
            bucket.push(city);
        }
    }
    let spies: Vec<Value> = g
        .spies
        .values()
        .filter(|spy| omniscient || spy.owner == pid || spy.captured_by == Some(pid))
        .map(|spy| serde_json::to_value(spy).unwrap())
        .collect();
    let mut empire = [0.0f64; 6]; // food, prod, gold, sci, cul, faith
    for city in &cities_by_owner[pid] {
        let yields = g.city_yields(city.id);
        empire[0] += yields.food;
        empire[1] += yields.production;
        empire[2] += yields.gold;
        empire[3] += yields.science;
        empire[4] += yields.culture;
        empire[5] += yields.faith;
    }
    if let Some(adjustment) = g.observed_yield_adjustments.get(&pid) {
        empire[0] += adjustment.food;
        empire[1] += adjustment.production;
        empire[2] += adjustment.gold;
        empire[3] += adjustment.science;
        empire[4] += adjustment.culture;
        empire[5] += adjustment.faith;
    }
    // Founder-belief income and the Faith paid for unused Great Person
    // points are collected by the empire, not by any city; the top bar
    // shows them with the city sum, and so does this.
    {
        let extras = g.player_yield_extras(pid);
        empire[2] += extras.gold;
        empire[3] += extras.science;
        empire[4] += extras.culture;
        empire[5] += extras.faith;
    }

    let mut city_metrics: crate::fast_map::FastMap<u32, CityObsMetrics> =
        crate::fast_map::FastMap::default();
    let cities: Vec<Value> = if omniscient {
        city_metrics.reserve(g.cities.len());
        g.cities
            .values()
            .map(|city| {
                let (value, metrics) = live_city_json_with_metrics(g, pid, city, true, &vis);
                if let Some(metrics) = metrics {
                    city_metrics.insert(city.id, metrics);
                }
                value
            })
            .collect()
    } else {
        enum KnownCity<'a> {
            Live(&'a City),
            Remembered(&'a RememberedCity),
        }
        let mut known_cities: BTreeMap<u32, KnownCity<'_>> = BTreeMap::new();
        for viewer in &viewers {
            for memory in g.players[*viewer].remembered_cities.values() {
                if explored.contains(&memory.pos) && !vis.contains(&memory.pos) {
                    known_cities
                        .entry(memory.id)
                        .and_modify(|known| {
                            if matches!(known, KnownCity::Remembered(old) if memory.seen_turn > old.seen_turn)
                            {
                                *known = KnownCity::Remembered(memory);
                            }
                        })
                        .or_insert(KnownCity::Remembered(memory));
                }
            }
        }
        for city in g.cities.values() {
            if city.owner == pid || vis.contains(&city.pos) {
                known_cities.insert(city.id, KnownCity::Live(city));
            }
        }
        known_cities
            .into_values()
            .map(|known| match known {
                KnownCity::Remembered(city) => {
                    let mut memory = city.clone();
                    g.refresh_defending_district_memory(&mut memory, &vis);
                    remembered_city_json(&memory)
                }
                KnownCity::Live(city) => {
                    let (value, metrics) = live_city_json_with_metrics(g, pid, city, false, &vis);
                    if let Some(metrics) = metrics {
                        city_metrics.insert(city.id, metrics);
                    }
                    value
                }
            })
            .collect()
    };
    let camps: Vec<Value> = if as_marks {
        camps_from_docs
    } else {
        tiles
            .iter()
            .filter(|tile| tile["improvement"] == "barbarian_camp")
            .map(|tile| tile["pos"].clone())
            .collect()
    };
    let leading_score = g
        .players
        .iter()
        .filter(|player| !player.is_minor && !player.is_barbarian)
        .map(|player| g.team_score_rank_key(player.id).0)
        .max()
        .unwrap_or(0);
    // What the Domination meter fills against: every city on the map, a
    // city-state's and a free city's included. A host's public count stands in
    // for a rival whose cities a mirrored board cannot all see, and an empire
    // the seat has not met is on no ledger, this one included.
    let city_total: usize = g
        .players
        .iter()
        .filter(|player| omniscient || g.has_met(pid, player.id))
        .map(|player| {
            g.observed_public_empire_stats
                .get(&player.id)
                .and_then(|stats| stats.city_count)
                .unwrap_or(cities_by_owner[player.id].len())
        })
        .sum();
    // The religion count is global, even in a host's fogged view. Only
    // pair it with the city total when that ledger covers the whole map.
    let religious_city_total = (omniscient
        || g.players
            .iter()
            .all(|player| !player.alive || g.has_met(pid, player.id)))
    .then_some(city_total);
    let mut minor_suzerain: Vec<Option<usize>> = vec![None; g.players.len()];
    let mut suzerain_counts: Vec<usize> = vec![0; g.players.len()];
    for player in &g.players {
        if player.is_minor && !player.is_barbarian {
            let suzerain = g.suzerain_of(player.id);
            minor_suzerain[player.id] = suzerain;
            if let Some(count) = player
                .alive
                .then_some(suzerain)
                .flatten()
                .and_then(|patron| suzerain_counts.get_mut(patron))
            {
                *count += 1;
            }
        }
    }
    let (monopoly_gold, monopoly_tourism) = g.monopoly_bonuses(pid);
    let exoplanet_target = g.exoplanet_target(pid);
    // Move the large arrays in afterwards. Naming them inside `json!` would
    // serialize every document and coordinate pair a second time.
    let mut observation = json!({
        "turn": g.turn,
        "max_turns": g.max_turns,
        // `max_turns` remains the setup value a successor game should inherit.
        // This nullable field is the live rule: playing on explicitly removes
        // that cap, so clients must display infinity rather than a stale turn.
        "turn_limit": g.turn_limit(),
        "seed": g.seed,
        "game_speed": g.game_speed.id(),
        // The setup panel can faithfully read a running arena back after a
        // reload, including its selected deadline. Worlds carry the stock
        // value but never consult it.
        "tactics": g.tactics,
        // Where each side's flag stands, on the arena shape that plants
        // them. Published to every viewer **through the fog**, deliberately:
        // a flag is the battle's objective and its position is common
        // ground — both commanders marched in knowing where the other's
        // flag was, and a capture-the-flag battle in which you must first go
        // and find the thing you are capturing is a different game. What the
        // fog still hides is everything around it: whose army is standing
        // there and in what strength.
        "arena_flags": g.arena_flags
            .iter()
            .map(|(owner, at)| json!({"owner": owner, "pos": at}))
            .collect::<Vec<_>>(),
        // The handicap the game is being played on. The save list has always
        // reported this for games nobody is playing; without it here the setup
        // panel could not tell a reloaded page which difficulty the game on
        // screen was started at, and offered to restart it at the stock one.
        "difficulty": g.difficulty,
        // The seats dealt their own place on the scale of cheating (0 to 6,
        // `Game::seat_cheat_levels`), by seat. Empty on an ordinary table.
        "seat_cheat_levels": g.seat_cheat_levels,
        "world_era": g.world_era,
        // The bomb is invented once, for the whole world. This says only that
        // somebody has finished the research that unlocks nuclear devices —
        // never who — so it is a fact about the age like `world_era` beside it
        // rather than a look inside a rival's tech tree. Nothing un-invents it:
        // a world that has built the bomb has built it even after the empire
        // that did is gone. Which research it is comes from the rules, so the
        // tech's name is not written down a second time here.
        "nuclear_weapons_unlocked": g.rules.projects.get("build_nuclear_device")
            .and_then(|spec| spec.tech.as_ref())
            .is_some_and(|tech| g.players.iter().any(|p| p.techs.contains(tech))),
        "climate_phase": g.climate_phase,
        "climate_points": g.climate_points(),
        "disaster_intensity": g.disaster_intensity(),
        // Weather is only reported where the player can actually see it, and
        // a drought is trimmed to the tiles they can see it on.
        "storms": g
            .storms
            .iter()
            .filter(|storm| omniscient || vis.contains(&storm.pos))
            .map(|storm| {
                json!({
                    "kind": storm.kind,
                    "pos": [storm.pos.0, storm.pos.1],
                    "severity": storm.severity,
                    "ends": storm.ends,
                })
            })
            .collect::<Vec<_>>(),
        "droughts": g
            .droughts
            .iter()
            .filter_map(|drought| {
                let tiles: Vec<[i32; 2]> = drought
                    .tiles
                    .iter()
                    .filter(|pos| omniscient || vis.contains(*pos))
                    .map(|pos| [pos.0, pos.1])
                    .collect();
                (!tiles.is_empty()).then(|| {
                    json!({
                        "tiles": tiles,
                        "severity": drought.severity,
                        "ends": drought.ends,
                    })
                })
            })
            .collect::<Vec<_>>(),
        "player": pid,
        "current": g.current,
        "map": {
            "size": g.map_size().id,
            "size_name": g.map_size().name,
            "script": g.map_script.id(),
            // The world's shape, which the browser needs in order to know
            // whether it is drawing a rectangle or a globe. It is read off the
            // map rather than off the setup, so a loaded save answers too.
            "shape": crate::setup::MapTopology::of_world(&g.map).id(),
            // Whether east and west are the same edge. A Tactics arena is the
            // one shape where they are not, and the browser cannot infer that
            // from `shape`: an arena is flat like every stock script and only
            // its walls tell it apart. Without this the chart unrolls a walled
            // field, and a unit at the east wall is drawn past the west one.
            "wrap_x": g.map.wraps_east_west(),
            "poles": g.map_poles.id(),
            "width": g.map.width,
            "height": g.map.height,
            "default_players": g.map_size().default_players,
            "max_players": g.map_size().max_players,
            "default_city_states": g.map_size().default_city_states,
            "max_city_states": g.map_size().max_city_states,
            "max_religions": g.max_religions(),
            "natural_wonders": g.map_size().natural_wonders,
            "continents": g.map_size().continents,
        },
        "camps": camps,
        "spies": spies,
        "me": {
            "team": p.team,
            "gold": round1(p.gold), "faith": round1(p.faith),
            "gold_per_turn": round1(p.gold_per_turn),
            "bankruptcy_amenity_penalty": p.bankruptcy_amenity_penalty,
            "techs": p.techs, "research": p.research,
            "research_progress": round1(p.research_progress),
            // A spectator watches from above the world rather than inside it,
            // so it is never the party that has to find north.
            "found_north": omniscient || p.techs.contains(&Name::new(NORTH_TECH)),
            "north_tech": NORTH_TECH,
            // Whether this people's knowledge has ever run the whole way round
            // the world, which is how a civilization finds out that it does
            // come back on itself and how far round it is. Until then their
            // chart is an open sheet that stops where they have stopped, and
            // the world does not helpfully repeat past the edge of it. A
            // spectator is not living in the world and is told at once.
            "went_around": omniscient || p.went_around,
            // The same arrangement one step further out: a spectator is above
            // the world rather than on it, so it was never in any doubt about
            // the shape of the thing or about what else is out there.
            "knows_globe": omniscient || knows_globe(p),
            "globe_techs": GLOBE_TECHS,
            "globe_great_person": GLOBE_GREAT_PERSON,
            // The middle rung: the outer system, and the neighbourhood with
            // real distances on it. Reported the same way and for the same
            // reason as the two either side of it.
            "sees_outer_system": omniscient || sees_outer_system(p),
            "outer_system_techs": OUTER_SYSTEM_TECHS,
            "outer_system_great_person": OUTER_SYSTEM_GREAT_PERSON,
            "sees_exoplanet": omniscient || p.science_projects.contains(EXOPLANET_EYE),
            "exoplanet_eye": EXOPLANET_EYE,
            "civics": p.civics, "civic": p.civic,
            "civic_progress": round1(p.civic_progress),
            "government": p.government,
            "anarchy_turns": p.anarchy_turns,
            "pending_government": p.pending_government,
            "past_governments": p.past_governments,
            "influence": round1(p.influence),
            "envoys_free": p.envoys_free,
            "envoys": p.envoys,
            // What each met city-state is asking this civilization for, and
            // the Envoy it pays. Per pair: a rival's quest from the same
            // city-state is its own business.
            "city_state_quests": p.quests.iter().map(|(minor, quest)| {
                serde_json::json!({
                    "city_state": minor,
                    "kind": quest.kind,
                    "target": quest.target,
                    "name": Game::quest_name(&quest.kind),
                    "description": g.quest_description(quest),
                })
            }).collect::<Vec<_>>(),
            "diplomatic_favor": round1(p.diplomatic_favor),
            "power_fuel_consumed": p.power_fuel_consumed,
            "co2_emissions": round1(p.co2_emissions),
            "global_co2": round1(g.global_co2_emissions()),
            "trade_capacity": g.trade_capacity(pid),
            "gpp": p.gpp,
            "gp_claimed": p.gp_claimed,
            // Which named person each kind is currently offering, and what it
            // costs. This is a world fact — it depends on who every other
            // civilization has retired — so a client cannot derive it, and
            // without it a Great People screen can only say "a Great
            // Merchant" where Civ 6 says "Marco Polo, 60 Faith".
            "great_person_offers": p.gpp.keys()
                .filter_map(|kind| {
                    let (id, spec) = g.current_great_person(kind)?;
                    Some((kind.clone(), json!({
                        "id": id,
                        "name": spec.name,
                        "era": spec.era,
                        "points": round1(g.gp_cost(pid, kind)),
                        "gold": g.great_person_patronage_price(pid, kind, "gold").map(round1),
                        "faith": g.great_person_patronage_price(pid, kind, "faith").map(round1),
                        "effects": spec.effects.keys().collect::<Vec<_>>(),
                        // Enough points is not always enough: a Great
                        // Scientist wants a Campus, a Great Writer wants an
                        // open Great Work slot. Say which, or the card reads
                        // as broken.
                        "blocked": g.great_person_blocker(pid, kind),
                    })))
                })
                .collect::<serde_json::Map<_, _>>(),
            "great_people": p.great_people,
            // Every Great Work this empire holds, as the piece it is — kind,
            // the era it was made in, who made it — so the Great Works
            // screen can say what the collection is rather than how big.
            "great_work_pieces": p.great_work_pieces,
            "era_score": p.era_score,
            "normal_age_threshold": p.normal_age_threshold,
            "golden_age_threshold": p.golden_age_threshold,
            "dedications": p.dedications,
            "dedication_choices": p.dedication_choices,
            "available_dedications": g.available_dedications(pid),
            "governors": p.governors,
            "governor_roster": p.governor_roster,
            "governor_titles": g.governor_titles(pid),
            "governor_titles_available": g.governor_titles_available(pid),
            "dvp": p.dvp,
            "grievances": p.grievances,
            "denounced_until": p.denounced_until,
            "denounced_since": p.denounced_since,
            "friends_until": p.friends_until,
            "open_borders_until": p.open_borders_until,
            "alliances": p.alliances,
            "diplomatic_missions": p.diplomatic_missions,
            "defensive_pacts": p.defensive_pacts,
            "promises": p.promises,
            "diplomatic_incidents": p.diplomatic_incidents,
            "broken_promises_until": p.broken_promises_until,
            "age": p.age,
            "tourism": round1(p.tourism_lifetime),
            "religious_tourism": round1(p.religious_tourism_lifetime),
            "tourism_pressure": g.players.iter()
                .filter(|target| target.id != pid && !target.is_minor && !target.is_barbarian)
                .map(|target| (target.id.to_string(), round1(g.tourism_pressure_against(pid, target.id))))
                .collect::<BTreeMap<_, _>>(),
            "monopoly_gold_per_turn": round1(monopoly_gold),
            "monopoly_tourism_pct": round1(monopoly_tourism),
            "secret_society": p.secret_society,
            "domestic_tourists": g.domestic_tourists(pid),
            "foreign_tourists": g.foreign_tourists(pid),
            "science_projects": p.science_projects,
            "exoplanet_distance": round1(g.science_victory_points(pid)),
            "exoplanet_speed": round1(g.exoplanet_speed(pid)),
            // Which world this expedition is aimed at, and how much of the
            // neighbourhood this civilization has found. Before the launch the
            // target is what it *would* set out for, which is what makes the
            // survey legible while there is still time to deepen it.
            "exoplanet_target": exoplanet_target.id,
            "exoplanet_target_name": exoplanet_target.name,
            "exoplanet_target_ly": exoplanet_target.light_years,
            "exoplanet_launched": p.exoplanet_target.is_some(),
            "exoplanet_surveyed": g.exoplanet_survey(pid).len(),
            "exoplanet_roster": EXOPLANET_TARGETS.len(),
            // The Moon, in the Modified Future Era. The piles are one shared
            // body rather than this civilization's holdings, so they are
            // reported to everybody who can see the Moon at all — knowing how
            // much a rival has already taken out is most of what makes the
            // race a race. Empty in a classic game, where the Moon has no ore.
            "moon_deposits": g.moon_ores().iter()
                .map(|ore| json!({"id": ore, "left": round1(g.moon_deposit(ore))}))
                .collect::<Vec<_>>(),
            "mass_drivers": g.mass_drivers(pid),
            "mass_driver_site": p.mass_driver_site,
            "mass_driver_ore": p.mass_driver_ore,
            "mass_driver_shots": p.mass_driver_shots,
            "pantheon": p.pantheon,
            "religion": p.religion,
            "religion_beliefs": p.religion_beliefs,
            "prophet_pending": p.prophet_pending,
            "routes": g.routes.iter().filter(|r| r.owner == pid)
                .map(|r| json!({"origin": r.origin, "dest": r.dest, "ends": r.ends}))
                .collect::<Vec<_>>(),
            "resources": g.rules.resources.iter()
                .filter(|(_, spec)| matches!(spec.class.as_str(), "luxury" | "strategic"))
                .filter(|(resource, _)| g.resource_visible_to(pid, resource))
                .map(|(resource, spec)| json!({
                    "id": resource,
                    "class": spec.class,
                    "native": g.connected_resource_count(pid, resource),
                    "available": g.resource_access_count(pid, resource),
                    "controlled": (spec.class == "luxury")
                        .then(|| g.controlled_resource_count(pid, resource)),
                    "stockpile": (spec.class == "strategic")
                        .then(|| round1(g.strategic_stockpile(pid, resource))),
                    "capacity": (spec.class == "strategic")
                        .then(|| round1(g.strategic_stockpile_capacity(pid))),
                    "per_turn": (spec.class == "strategic")
                        .then(|| round1(g.strategic_resource_rate(pid, resource))),
                    "shortage": (spec.class == "strategic").then(|| {
                        p.strategic_resource_shortages
                            .get(resource)
                            .copied()
                            .unwrap_or(0)
                    }),
                }))
                .collect::<Vec<_>>(),
            "policies": p.policies,
            "policy_slots": g.gov_slots(pid),
            "available_policies": g.available_policies(pid),
            "boosted_techs": p.boosted_techs,
            "boosted_civics": p.boosted_civics,
            "yields": {
                "food": round1(empire[0]), "production": round1(empire[1]),
                "gold": round1(empire[2]), "science": round1(empire[3]),
                "culture": round1(empire[4]), "faith": round1(empire[5]),
            },
        },
        "players": g.players.iter().map(|o| {
            // An empire nobody has met is not on anybody's ledger. Civ VI
            // keeps an unmet civilization off the diplomacy ribbon, the
            // victory tracker and the score list alike, so the whole
            // dashboard below is withheld until contact rather than merely
            // hidden by the client — an agent reading this protocol is owed
            // the same fog a browser is. What survives is the seat's
            // identity: its id and civ decide the jersey its cities fly, and
            // whether it is still standing is already told by `wars`, which
            // is deliberately reported whole. An omniscient spectator sees
            // everyone, as it always has.
            if !omniscient && !g.has_met(pid, o.id) {
                return json!({
                    "id": o.id,
                    "civ": o.civ,
                    "met": false,
                    "alive": o.alive,
                    "is_minor": o.is_minor,
                    "is_barbarian": o.is_barbarian,
                    "is_free_city": o.is_free_city,
                    "team": o.team,
                    "teammate": false,
                });
            }
            // Civ VI's diplomacy ribbon keeps every major's broad empire
            // output visible.  These are aggregate public indicators rather
            // than hidden city details, and make spectator comparisons useful.
            let owner_cities = &cities_by_owner[o.id];
            let public_stats = g.observed_public_empire_stats.get(&o.id);
            let output = empire_output_for_cities(g, o.id, owner_cities);
            let modeled_population: i32 = owner_cities.iter().map(|city| city.pop).sum();
            let city_count = public_stats
                .and_then(|stats| stats.city_count)
                .unwrap_or(owner_cities.len());
            let total_population = public_stats
                .and_then(|stats| stats.population)
                .unwrap_or(modeled_population);
            let military = g.military_power(o.id).round() as i64;
            // How many units this civilization fields, and how many of them
            // fight. A native world counts its own roster. A mirrored board
            // holds only the rival units the seat can see, so there the host's
            // count of the whole roster is the figure, and an export from
            // before the host sent one leaves the cell empty rather than
            // passing a fogged count off as an army.
            let (unit_count, military_unit_count) = match public_stats {
                Some(stats) => (stats.unit_count, stats.military_unit_count),
                None => {
                    let (all, fighting) = unit_counts[o.id];
                    (Some(all), Some(fighting))
                }
            };
            // Four per-city averages for the standings (operator 2026-11-26:
            // "to the right of city let's track avg loyalty. to the right of
            // pop, lets track avg housing surplus. . to the right of food,
            // lets track avg happiness", then "lets change food to avg food
            // surplus"). Food surplus is what the cities grow less the two
            // Food each citizen eats, Civ VI's Food Surplus before growth
            // modifiers, read off the same public figures FOOD always was, so
            // a mirrored rival has it too. Loyalty, spare housing and
            // amenities over need (happiness) are city details Civ VI shows
            // only to the city's owner: a seat reads its own, the spectator
            // reads everyone's, and a mirrored board, whose host does not send
            // them, leaves the cells empty rather than averaging a fogged one.
            let avg_food_surplus = (city_count > 0).then(|| {
                round1((output.food - 2.0 * f64::from(total_population)) / city_count as f64)
            });
            let city_detail_visible = (omniscient || o.id == pid) && public_stats.is_none();
            let (avg_loyalty_per_turn, avg_housing_surplus, avg_amenity_surplus, p10_happiness) =
                if city_detail_visible && !owner_cities.is_empty() {
                    let mut loyalty_sum = 0.0_f64;
                    let mut housing_sum = 0.0_f64;
                    let mut amenity_sum = 0_i64;
                    let mut happiness: Vec<(u32, i64)> = Vec::with_capacity(owner_cities.len());
                    for city in owner_cities {
                        let metrics = city_metrics.get(&city.id).copied().unwrap_or_else(|| {
                            CityObsMetrics {
                                housing_headroom: g.city_housing_headroom(city),
                                loyalty_per_turn: g.city_loyalty_per_turn(city),
                                amenity_surplus: g.city_amenity_surplus(city),
                            }
                        });
                        loyalty_sum += metrics.loyalty_per_turn;
                        housing_sum += metrics.housing_headroom;
                        amenity_sum += metrics.amenity_surplus;
                        happiness.push((city.id, metrics.amenity_surplus));
                    }
                    let count = owner_cities.len() as f64;
                    (
                        Some(round1(loyalty_sum / count)),
                        Some(round1(housing_sum / count)),
                        Some(round1(amenity_sum as f64 / count)),
                        tenth_percentile(happiness),
                    )
                } else {
                    (None, None, None, None)
                };
            let mission_to_them = g.diplomatic_mission_to(pid, o.id);
            let mission_to_me = g.diplomatic_mission_to(o.id, pid);
            // A finished device is an empire-scale fact of the same kind as
            // military strength, and it goes on the public ledger for the same
            // reason: the standings ribbon compares empires somebody has met.
            // The two classes are reported apart because they are two different
            // weapons — one blast ring against two, and a maintenance bill to
            // match — and the browser adds them for the one figure it shows.
            let devices = |key: &str| o.counters.get(key).copied().unwrap_or(0).max(0);
            // The FPT asterisk marks every civilization that founded a
            // religion. It used to require a city that still follows the
            // faith, and in a mirrored game the seat cannot see a fogged
            // rival city's religion: G235353Z at t149 marked Portugal (our
            // own cities are Catholic) and missed Nubia's Islam and Hungary's
            // Confucianism. Founding is public history, so the host's founder
            // list (`apply_player_religion`) is the whole answer. The key
            // keeps its name for recorded replays.
            let founded_religion_exists = o.religion.is_some();
            json!({
                "id": o.id, "civ": o.civ,
                "met": true,
                "leader": g.observed_leader_types.get(&o.id)
                    .map(|leader| leader
                        .trim_start_matches("LEADER_")
                        .replace('_', " ")
                        .to_lowercase()
                        .split_whitespace()
                        .map(|word| {
                            let mut chars = word.chars();
                            chars.next().map(|first| first.to_uppercase().collect::<String>()
                                + chars.as_str()).unwrap_or_default()
                        })
                        .collect::<Vec<_>>()
                        .join(" "))
                    .or_else(|| g.rules.civs.get(&o.civ).map(|c| c.leader.clone())),
                "leader_type": g.observed_leader_types.get(&o.id),
                // A leader's agenda is public knowledge in Civ VI once you
                // have met them, and so is roughly how they feel about you.
                "agenda": g.agenda_of(o.id).map(|agenda| json!({
                    "name": agenda.name,
                    "description": agenda.description,
                })),
                "opinion_of_me": round1(g.agenda_opinion(o.id, pid)),
                "relationship_opinion_of_me": round1(g.relationship_opinion(o.id, pid)),
                "alive": o.alive,
                "is_minor": o.is_minor,
                "is_barbarian": o.is_barbarian,
                "is_free_city": o.is_free_city,
                "cs_type": if o.is_minor && !o.is_barbarian {
                    Some(g.cs_type(&o.civ))
                } else {
                    None
                },
                "suzerain": minor_suzerain[o.id],
                "my_envoys": g.envoys_at(pid, o.id),
                "dvp": o.dvp,
                "domestic_tourists": g.domestic_tourists(o.id),
                "foreign_tourists": g.foreign_tourists(o.id),
                "science_projects": o.science_projects,
                // Lagrange Laser Stations this civilization has put up to
                // hurry its expedition. The project is repeatable, so it is a
                // count and no row of `science_projects`, and the viewer
                // launches one rocket for each it sees added. A Terrestrial
                // Laser Station is not counted: it is built where it stands
                // and nothing leaves the ground.
                "laser_stations": devices("project:lagrange_laser_station"),
                "exoplanet_distance": round1(g.science_victory_points(o.id)),
                "government": o.government,
                "anarchy_turns": o.anarchy_turns,
                "age": o.age,
                "score": g.score(o.id),
                "cities": city_count,
                "population": total_population,
                "avg_loyalty_per_turn": avg_loyalty_per_turn,
                "avg_housing_surplus": avg_housing_surplus,
                "avg_food_surplus": avg_food_surplus,
                "avg_amenity_surplus": avg_amenity_surplus,
                "p10_amenity_surplus": p10_happiness.map(|(_, surplus)| surplus),
                "p10_amenity_city": p10_happiness.map(|(city, _)| city),
                "suzerain_count": public_stats
                    .and_then(|stats| stats.suzerain_count)
                    .unwrap_or(suzerain_counts[o.id]),
                "wonder_count": public_stats
                    .and_then(|stats| stats.wonder_count)
                    .unwrap_or_else(|| owner_cities.iter()
                        .map(|city| city.wonders.len())
                        .sum::<usize>()),
                "victories": if !o.is_minor && !o.is_barbarian {
                    Some(victory_progress_json(
                        g,
                        o.id,
                        leading_score,
                        city_count,
                        city_total,
                        religious_city_total,
                    ))
                } else {
                    None
                },
                "gold": round1(o.gold),
                "gold_per_turn": round1(o.gold_per_turn),
                "bankruptcy_amenity_penalty": o.bankruptcy_amenity_penalty,
                "faith": round1(o.faith),
                "founded_religion_exists": founded_religion_exists,
                "yields": yields_json(&output),
                // The yields added up over the turns this world has played.
                // A mirrored board's rivals are read from the host, which
                // keeps no such record, so they have none.
                "totals": (public_stats.is_none() && !o.is_minor && !o.is_barbarian)
                    .then(|| totals_json(&totals[o.id])),
                "tourism_per_turn": round1(public_stats
                    .and_then(|stats| stats.tourism_per_turn)
                    .unwrap_or_else(|| g.tourism_per_turn(o.id))),
                "military": military,
                "unit_count": unit_count,
                "military_unit_count": military_unit_count,
                "nuclear_devices": public_stats
                    .and_then(|stats| stats.nuclear_devices)
                    .unwrap_or_else(|| devices("project_effect:nuclear_devices")),
                "thermonuclear_devices": public_stats
                    .and_then(|stats| stats.thermonuclear_devices)
                    .unwrap_or_else(|| devices("project_effect:thermonuclear_devices")),
                // ⚠ WHAT THE HOST SAID, kept apart from what CIVVIS MODELS.
                // `military` above is `military_power`, which is deliberately
                // `max(observed, our own strength sum)` — so for our OWN seat,
                // where we can see every unit, our sum can win the max and the
                // figure legitimately exceeds the host's. For a RIVAL the sum is
                // fog-limited, so the host's number wins.
                //
                // That makes `military` the wrong thing for `civ6_mirror_check`
                // to compare: it reported `seat 0 military Civ6=520 CIVVIS=545`
                // as a DISAGREEMENT when the mapping was perfect and only the
                // model differed. A check that cries wolf gets ignored.
                //
                // This is the mapped value alone, so the checker can verify the
                // BRIDGE (did the export land?) rather than the MODEL.
                "observed_military": g
                    .observed_military_power
                    .get(&o.id)
                    .copied()
                    .map(|value| value.round() as i64),
                // The domination lane's own number on the shipped overview:
                // the army without the treasury, where `military` folds Gold in.
                "military_no_treasury": public_stats
                    .and_then(|stats| stats.military_no_treasury)
                    .map(|value| value.round() as i64),
                "team": o.team,
                "teammate": g.same_team(pid, o.id),
                "at_war_with_me": g.is_at_war(pid, o.id),
                "grievances_against_me": o.grievances.get(&pid).copied().unwrap_or(0.0),
                "my_grievances": p.grievances.get(&o.id).copied().unwrap_or(0.0),
                "friend": g.are_friends(pid, o.id),
                "allied": g.are_allied(pid, o.id),
                "alliance": g.alliance_with(pid, o.id),
                "relationship": g.relationship_state(pid, o.id),
                "their_relationship": g.relationship_state(o.id, pid),
                "defensive_pact": g.defensive_pact_until(pid, o.id),
                // Keep the old delegation-named fields for API consumers,
                // but publish neutral names too: an Embassy replaces a
                // Delegation and is not a second kind of delegation.
                "mission_to_them": mission_to_them,
                "mission_to_me": mission_to_me,
                "delegation_to_them": mission_to_them,
                "delegation_to_me": mission_to_me,
                "diplomatic_visibility": round1(g.diplomatic_visibility(pid, o.id)),
                "open_borders_to_me": g.has_open_borders(pid, o.id),
                "my_open_borders_to_them": g.has_open_borders(o.id, pid),
            })
        }).collect::<Vec<_>>(),
        "quick_deals": if omniscient { Vec::new() } else { g.quick_deals(pid) },
        "active_trade_deals": g.active_trade_deals.iter()
            .filter(|deal| deal.from == pid || deal.to == pid)
            .collect::<Vec<_>>(),
        "pending_deals": g.pending_deals.iter()
            .filter(|deal| deal.from == pid || deal.to == pid)
            .collect::<Vec<_>>(),
        "congress": g.congress,
        "active_congress_effects": g.active_congress_effects,
        "pending_emergencies": g.pending_emergencies,
        "active_emergencies": g.active_emergencies,
        "barbarian_alerts": g.barb_alerted_until.iter()
            .filter(|(camp, _)| {
                if omniscient {
                    g.map.tiles.contains_key(camp)
                } else {
                    vis.contains(camp)
                }
            })
            .map(|(camp, until)| json!({
                "camp": [camp.0, camp.1],
                "target": g.barb_camp_targets.get(camp).map(|target| [target.0, target.1]),
                "until": until,
            }))
            .collect::<Vec<_>>(),
        // Who is fighting whom, since when, and at what cost. War is the one
        // part of the world every civilization can see from the outside, and
        // the diplomacy panel above already names every player, so this is
        // shown whole rather than through the viewer's fog.
        "wars": wars_json(g, (!omniscient).then_some(explored)),
        // Who stands with whom right now, pair by pair: the world-level
        // answer `players[]` cannot give, because each row there only says
        // how that civilization stands with the seat being observed.
        "world_politics": world_politics_json(g, pid, omniscient),
        // Every detonation, newest last. Shown whole for the same reason wars
        // are: a mushroom cloud is not a thing one civilization keeps to
        // itself, and a client needs the account to place the blast on the map
        // rather than inferring one from a ring of fallout.
        "nuclear_strikes": nuclear_strikes_json(g),
        // Every black swan struck on this world, oldest first, and whether
        // some part of it is still going on (`game/black_swan.rs`). World
        // news, like a detonation: empty in a game nobody struck one on.
        "black_swans": g.black_swans.iter().map(|swan| swan.json(g.turn)).collect::<Vec<_>>(),
        // The whole game, turn by turn, for the result screen's graphs. Only
        // a finished game sends it: the story is over, so nothing in it is
        // still fog, and a running game's frames do not carry the weight.
        "game_stats": if g.is_finished() { game_stats_json(g) } else { Value::Null },
        // Where each unit has walked lately, oldest first. The client draws
        // these as movement tails and walks its move animations along them.
        // Unlike wars and strikes this is exactly the kind of thing fog is
        // for, so a seated view gets its own routes whole and everyone
        // else's clipped to the stretches it can currently see.
        "unit_move_trails": unit_move_trails_json(g, pid, omniscient, &vis),
        "winner": g.winner,
        "winners": g.winning_players(),
        // A terminal Tactics draw has no winner, so clients must not infer
        // liveness from `winner` alone. `draw` makes that one result explicit;
        // `finished` is the generic lifecycle answer every driver needs.
        "finished": g.is_finished(),
        "draw": g.is_draw(),
        "victory_type": g.victory_type,
        // How that result is written: the type for every ordinary victory, and
        // the Mercy Rule's lane notation for a mercy ending, composed here so
        // every surface says the same thing about the same game. Empty while a
        // game is live, exactly as `victory_type` is.
        "victory_label": g.victory_label(),
        // The turn a finished game is reported on, which is usually the live
        // turn of a victory. A score tiebreak or Tactics draw is settled on
        // the wrap out of the final turn, so a 250-turn game reads turn 250
        // and not the turn 251 nobody plays. Empty while a game is live.
        "victory_turn": g.is_finished().then(|| g.reported_turn()),
        // The result this world was already given, if it was asked for one
        // more turn. The game is live again, so `winner` is empty; this is how
        // a viewer is still told whose victory the extra turns are borrowed
        // from, and what can end the continuation.
        // The only civilization left, once there is one. "One more turn" means
        // playing to this point, so a result already here has no turn to give.
        "last_civ_standing": g.last_side_standing(),
        "decided": g.decided.as_ref().map(|decided| json!({
            "winner": decided.winner,
            "civ": g.players.get(decided.winner).map(|player| player.civ.clone()),
            "victory_type": decided.victory_type,
            "victory_label": decided.victory_label(),
            "turn": decided.turn,
            "mode": decided.mode.as_str(),
        })),
        // What has happened to this civilization lately, newest last. An
        // omniscient viewer watches whichever seat it is observing, so the
        // spectator log follows the same seat as the rest of the frame.
        "events": recent_events(g, pid, omniscient),
    });
    observation["map"]["tiles"] = Value::Array(tiles);
    if let Some(zones) = g.map.portal_zones() {
        observation["map"]["zones"] = json!(zones);
    }
    observation["units"] = units;
    observation["cities"] = Value::Array(cities);
    if sight_from_tiles {
        observation["map"]["sight_from_tiles"] = Value::Bool(true);
        return observation;
    }
    // The spectator set comes straight from the tile keys. A player's
    // remembered positions still need to be clipped to the current map.
    let on_map = |pos: &&Pos| omniscient || g.map.tiles.contains_key(pos);
    let coordinate = |&(x, y): &Pos| Value::Array(vec![x.into(), y.into()]);
    let visible = if omniscient {
        Value::Array(g.map.tiles.keys().map(coordinate).collect())
    } else {
        Value::Array(vis.iter().filter(on_map).map(coordinate).collect())
    };
    // The sight perimeter uses exact visibility. Until End Turn the acting
    // player also keeps the ground seen earlier this turn, in map order.
    observation["turn_visible"] = if !omniscient && g.current == pid && !p.turn_visible.is_empty() {
        Value::Array(
            vis.union(&p.turn_visible)
                .filter(on_map)
                .map(coordinate)
                .collect(),
        )
    } else {
        visible.clone()
    };
    observation["visible"] = visible;
    observation
}

fn unit_obs_json(g: &Game, pid: usize, u: &Unit, omniscient: bool, interactive: bool) -> Value {
    let mut v = serde_json::to_value(u).unwrap();
    unit_extras(g, pid, u, omniscient, interactive, |name, value| {
        v[name] = value;
    });
    v
}

/// The units a page is sent, as the text of the document's `units`.
///
/// ★★★ TWO HUNDRED UNITS A TURN WERE A TREE OF 6,800 ALLOCATED KEYS, and half
/// of what they said is read by no page ([`no_page_reads`]).
fn units_text(
    g: &Game,
    pid: usize,
    units: &mut dyn Iterator<Item = &Unit>,
    omniscient: bool,
    interactive: bool,
) -> Vec<u8> {
    let mut text = b"[".to_vec();
    for unit in units {
        if text.len() > 1 {
            text.push(b',');
        }
        let start = text.len();
        if serde_json::to_writer(&mut text, unit).is_err() {
            text.truncate(start);
            text.extend_from_slice(b"null");
            continue;
        }
        // What is added to the unit's own fields goes in front of its brace.
        text.pop();
        unit_extras(g, pid, unit, omniscient, interactive, |name, value| {
            text.extend_from_slice(format!(",\"{name}\":{value}").as_bytes());
        });
        text.push(b'}');
    }
    text.push(b']');
    text
}

/// What an observation says of a unit besides the unit's own fields.
fn unit_extras(
    g: &Game,
    pid: usize,
    u: &Unit,
    omniscient: bool,
    interactive: bool,
    mut add: impl FnMut(&'static str, Value),
) {
    add("embarked", json!(g.is_embarked(u)));
    // Reachability is an interactive-player affordance. Computing it
    // for every unit of the currently observed AI can dominate late-
    // game spectator responses even though spectate mode has no legal
    // movement actions.
    if u.owner == pid && interactive {
        let reachable = g.reachable(u.id);
        add(
            "reachable",
            reachable.iter().map(|p| json!([p.0, p.1])).collect(),
        );
        // The per-edge companion: which single steps the remaining
        // movement affords, so a client can draw how the range is
        // entered. Only the engine knows step costs, rivers and ZOC,
        // so the client must not re-derive these from `reachable`.
        let steps = g.reach_steps(u.id);
        add(
            "reach_steps",
            steps
                .iter()
                .map(|(a, b)| json!([[a.0, a.1], [b.0, b.1]]))
                .collect(),
        );
        if let Some((target, gold, _)) = g.unit_gold_upgrade_offer(pid, u.id) {
            add("upgrade", json!({ "to": target, "gold": gold }));
        }
    }
    // Whether the unit has been left behind by the ruleset is worth
    // showing even when the upgrade itself is out of reach this turn.
    if u.owner == pid || omniscient {
        add("obsolete", json!(g.unit_is_obsolete(u.owner, u.kind)));
    }
}

/// The standing relationships between the world's major civilizations, one
/// row per pair: its strongest bond (an alliance outranks the friendship it
/// grew from) or the war between them.
///
/// A seat is told about pairs it has met both sides of, as in Civilization
/// VI's own diplomacy screen; a spectator sees them all. City-states,
/// barbarians and Free Cities have no place here: those last two are at war
/// with everybody by definition, and a city-state follows its Suzerain, so
/// listing them buries the pairs this exists to show. A battlefield is one
/// undeclared war with nothing to negotiate, so it reports nothing.
///
/// A mirrored game knows its seat's own pacts and the wars between met rivals,
/// but the host's export has never named a pact between two rivals. `partial`
/// says so, so that a viewer does not read an empty list as a world without
/// alliances.
///
/// `attitudes` adds what each leader makes of each other one, which unlike a
/// pact can differ between the two sides of a pair.
fn world_politics_json(g: &Game, pid: usize, omniscient: bool) -> Value {
    let mut alliances = Vec::new();
    let mut friendships = Vec::new();
    let mut wars = Vec::new();
    let mut attitudes = json!({"civs": [], "rows": []});
    if !g.is_arena() {
        let majors: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.alive && !p.is_minor && !p.is_barbarian && !p.is_free_city)
            .filter(|p| omniscient || g.has_met(pid, p.id))
            .map(|p| p.id)
            .collect();
        attitudes = world_politics_attitudes(g, majors.clone());
        for (index, &first) in majors.iter().enumerate() {
            for &second in &majors[index + 1..] {
                if g.rivals_at_war(first, second) {
                    // A war the host reported between two rivals has no
                    // record here, so it has no known first turn.
                    let since = g
                        .wars
                        .get(&(first.min(second), first.max(second)))
                        .filter(|war| war.ended.is_none())
                        .map(|war| war.started);
                    wars.push((since, first, second));
                } else if g.same_team(first, second) {
                    alliances.push(json!({"first": first, "second": second, "kind": "team"}));
                } else if let Some(alliance) = g.alliance_with(first, second) {
                    alliances.push(json!({
                        "first": first,
                        "second": second,
                        "kind": "alliance",
                        "alliance": alliance.kind,
                        "level": alliance.level,
                        "until": alliance.ends,
                    }));
                } else if g.are_friends(first, second) {
                    friendships.push(json!({
                        "first": first,
                        "second": second,
                        "kind": "friendship",
                        "until": g.players[first].friends_until.get(&second),
                    }));
                }
            }
        }
    }
    wars.sort_by_key_shared(|&(since, first, second)| (since.unwrap_or(u32::MAX), first, second));
    alliances.append(&mut friendships);
    json!({
        "bonds": alliances,
        "wars": wars
            .into_iter()
            .map(|(since, first, second)| json!({"first": first, "second": second, "since": since}))
            .collect::<Vec<_>>(),
        "attitudes": attitudes,
        "partial": !g.observed_leader_types.is_empty(),
    })
}

/// One string for each of `civs` and one letter for each cell, this being the
/// largest table in the panel: `F`riendly, `N`eutral, `U`nfriendly or
/// `D`enounced, for what that row's leader makes of that column's. A `?` is a
/// pair who have not met, of whom the ledger's reading would mean nothing. A
/// `-` is the civilization itself, a pair already named among the bonds or
/// wars, or a state nobody knows.
///
/// Civilization VI gives a mirrored game one state per rival, the one it holds
/// toward our seat, so that state fills both of that pair's cells and every
/// pair of rivals stays unknown, whether they have met included. The local
/// ledger would otherwise invent them.
fn world_politics_attitudes(g: &Game, civs: Vec<usize>) -> Value {
    let letter = |state: &str| match state {
        "friendly" => 'F',
        "neutral" => 'N',
        "unfriendly" => 'U',
        "denounced" => 'D',
        _ => '-',
    };
    let rows: Vec<String> = if g.observed_leader_types.is_empty() {
        g.relationship_states_among(&civs)
            .into_iter()
            .enumerate()
            .map(|(row, states)| {
                states
                    .into_iter()
                    .enumerate()
                    .map(|(column, state)| {
                        if row == column {
                            '-'
                        } else if !g.has_met(civs[row], civs[column]) {
                            '?'
                        } else {
                            letter(state)
                        }
                    })
                    .collect()
            })
            .collect()
    } else {
        civs.iter()
            .map(|&row| {
                civs.iter()
                    .map(|&column| match (row, column) {
                        (0, rival) | (rival, 0) if rival != 0 && !g.has_met(0, rival) => '?',
                        (0, rival) | (rival, 0) if rival != 0 => g.players[rival]
                            .observed_diplomatic_state
                            .get(&0)
                            .map_or('-', |state| letter(&state.to_ascii_lowercase())),
                        _ => '-',
                    })
                    .collect()
            })
            .collect()
    };
    json!({"civs": civs, "rows": rows})
}

/// Every conflict in progress, longest-running first, followed by the most
/// recently concluded conflicts. A declaration can open several bilateral
/// fronts through teams and defensive alliances; `WarRecord::conflict` folds
/// those fronts into one durable, Wikipedia-style account here rather than
/// asking each browser to guess which records belong together.
fn wars_json(g: &Game, explored: Option<&BTreeSet<Pos>>) -> Vec<Value> {
    const RECENT_CONFLICTS: usize = 12;
    let mut grouped: BTreeMap<u32, Vec<&crate::game::WarRecord>> = BTreeMap::new();
    for war in g.wars.values().chain(g.chronicle.concluded_wars.iter()) {
        grouped.entry(war.conflict).or_default().push(war);
    }
    let mut conflicts: Vec<Vec<&crate::game::WarRecord>> = grouped.into_values().collect();
    conflicts.sort_by_key_shared(|records| {
        let ongoing = records.iter().any(|war| war.ended.is_none());
        let started = records.iter().map(|war| war.started).min().unwrap_or(0);
        let ended = records
            .iter()
            .filter_map(|war| war.ended)
            .max()
            .unwrap_or(0);
        (!ongoing, if ongoing { started } else { u32::MAX - ended })
    });

    let mut concluded_seen = 0;
    conflicts
        .into_iter()
        .filter(|records| {
            if records.iter().any(|war| war.ended.is_none()) {
                true
            } else if concluded_seen < RECENT_CONFLICTS {
                concluded_seen += 1;
                true
            } else {
                false
            }
        })
        .map(|records| {
            let anchor = records
                .iter()
                .copied()
                .find(|war| war.aggressor == war.declarer && war.defender == war.target)
                .unwrap_or(records[0]);
            let started = records.iter().map(|war| war.started).min().unwrap_or(0);
            let ongoing = records.iter().any(|war| war.ended.is_none());
            let ended = (!ongoing)
                .then(|| records.iter().filter_map(|war| war.ended).max())
                .flatten();
            let casus_belli = records.iter().find_map(|war| war.casus_belli.as_deref());
            let joint_war_until = records.iter().filter_map(|war| war.joint_war_until).max();

            let mut losses: BTreeMap<usize, crate::game::WarLosses> = BTreeMap::new();
            for war in &records {
                for (player, toll) in &war.losses {
                    let total = losses.entry(*player).or_default();
                    total.units += toll.units;
                    total.cities += toll.cities;
                    total.city_names.extend(toll.city_names.iter().cloned());
                    total.city_losses.extend(toll.city_losses.iter().cloned());
                    for (kind, count) in &toll.unit_kinds {
                        *total.unit_kinds.entry(kind.clone()).or_insert(0) += count;
                    }
                }
            }

            // One belligerent is one entry, however many fronts it fought on and
            // however many times it entered. A participant appearing in several
            // fronts at once is the same interval seen twice; a city-state whose
            // Suzerain changes leaves the war and comes back, which is the same
            // belligerent with a second interval. Both merge here so the log can
            // give an entity one section listing its whole involvement, and so
            // the effort it spent is counted per unit across every interval
            // rather than once per row.
            let mut participation: BTreeMap<(usize, bool), Vec<&crate::game::WarParticipation>> =
                BTreeMap::new();
            for participant in records.iter().flat_map(|war| &war.participants) {
                participation
                    .entry((participant.player, participant.declarer_side))
                    .or_default()
                    .push(participant);
            }
            let mut side_losses = [
                crate::game::WarLosses::default(),
                crate::game::WarLosses::default(),
            ];
            for (player, toll) in &losses {
                let declarer_side = participation
                    .keys()
                    .find(|(participant, _)| participant == player)
                    .map(|(_, side)| *side)
                    .unwrap_or(*player == anchor.declarer);
                let total = &mut side_losses[if declarer_side { 0 } else { 1 }];
                total.units += toll.units;
                total.cities += toll.cities;
            }
            let parties = participation
                .into_iter()
                .map(|((player, declarer_side), entries)| {
                    // Keyed by entry turn, so the two copies of one interval a
                    // pair of fronts produces collapse while a real re-entry
                    // stays its own interval. Still being in on one front is
                    // still being in.
                    let mut intervals: BTreeMap<u32, Option<u32>> = BTreeMap::new();
                    let mut saw_action_units: BTreeMap<u32, i64> = BTreeMap::new();
                    let mut peak_strength: Option<i64> = None;
                    for participant in &entries {
                        intervals
                            .entry(participant.entered)
                            .and_modify(|exited| {
                                *exited = match (*exited, participant.exited) {
                                    (Some(first), Some(second)) => Some(first.max(second)),
                                    _ => None,
                                };
                            })
                            .or_insert(participant.exited);
                        peak_strength = match (peak_strength, participant.peak_strength) {
                            (Some(first), Some(second)) => Some(first.max(second)),
                            (known, None) | (None, known) => known,
                        };
                        for (unit, value) in &participant.saw_action_units {
                            saw_action_units
                                .entry(*unit)
                                .and_modify(|known| *known = (*known).max(*value))
                                .or_insert(*value);
                        }
                    }
                    let entered = intervals.keys().next().copied().unwrap_or(started);
                    // Strength on first entering the war, not the largest of
                    // several entries: this is the "before" of the comparison.
                    let strength = entries
                        .iter()
                        .filter(|participant| participant.entered == entered)
                        .map(|participant| participant.strength)
                        .max()
                        .unwrap_or(0);
                    // A belligerent has left only if its latest interval closed.
                    let exited = intervals.values().next_back().copied().flatten();
                    let suzerain = entries
                        .iter()
                        .filter(|participant| participant.entered == entered)
                        .find_map(|participant| participant.suzerain)
                        .or_else(|| entries.iter().find_map(|participant| participant.suzerain));
                    let toll = losses.get(&player).cloned().unwrap_or_default();
                    let saw_action_strength = saw_action_units.values().sum::<i64>();
                    json!({
                        "player": player,
                        "declarer_side": declarer_side,
                        "suzerain": suzerain,
                        "entered": entered,
                        "exited": exited,
                        "intervals": intervals
                            .iter()
                            .map(|(entered, exited)| json!({
                                "entered": entered,
                                "exited": exited,
                            }))
                            .collect::<Vec<_>>(),
                        "strength": strength,
                        "strength_start": strength,
                        "strength_peak": peak_strength,
                        "strength_saw_action": saw_action_strength,
                        "units_lost": toll.units,
                        "cities_lost": toll.cities,
                        "unit_kinds": toll.unit_kinds,
                        "city_names": toll.city_names,
                        "city_losses": toll.city_losses,
                    })
                })
                .collect::<Vec<_>>();

            let mut highlights = records
                .iter()
                .flat_map(|war| war.highlights.iter())
                .collect::<Vec<_>>();
            highlights.sort_by_key_shared(|moment| {
                (
                    moment.turn,
                    moment.kind.as_str(),
                    moment.actor,
                    moment.subject,
                )
            });
            highlights.dedup_by(|a, b| {
                a.turn == b.turn
                    && a.kind == b.kind
                    && a.actor == b.actor
                    && a.subject == b.subject
                    && a.city == b.city
            });
            let victor = highlights
                .iter()
                .rev()
                .find(|moment| moment.kind == "conquest")
                .map(|moment| moment.actor);
            let outcome = ended.and_then(|_| {
                if victor.is_some() {
                    Some("conquest".to_string())
                } else {
                    highlights
                        .iter()
                        .rev()
                        .find(|moment| matches!(moment.kind.as_str(), "peace" | "coalition"))
                        .map(|moment| moment.kind.clone())
                }
            });

            let mut settlements = BTreeMap::new();
            for peace in records.iter().flat_map(|war| &war.peace_terms) {
                settlements
                    .entry((
                        peace.turn,
                        peace.first,
                        peace.second,
                        peace.terms.join("\u{1f}"),
                    ))
                    .or_insert(peace);
            }
            // The ledger's bounded action tail remains in the save, but the
            // browser needs the current/final theater rather than a map-wide
            // tour of every place a long war ever touched.  Keep the last
            // visit to each explored site, then the last eight turns of action
            // overall; after the war ends this exact tail remains stable while
            // the world continues around it.
            let mut theater_by_pos = BTreeMap::new();
            for site in records
                .iter()
                .flat_map(|war| war.theater.iter().copied())
                // A public war is not public reconnaissance.  A seated player
                // may return only to battlefield ground their civilization has
                // actually explored; the omniscient spectator's explored set
                // already contains the complete world.
                .filter(|site| {
                    explored.map_or_else(
                        || g.map.tiles.contains_key(&site.pos),
                        |set| set.contains(&site.pos),
                    )
                })
            {
                theater_by_pos
                    .entry(site.pos)
                    .and_modify(|turn: &mut u32| *turn = (*turn).max(site.turn))
                    .or_insert(site.turn);
            }
            let mut theater = theater_by_pos
                .into_iter()
                .map(|(pos, turn)| crate::game::WarTheaterSite { turn, pos })
                .collect::<Vec<_>>();
            theater.sort_by_key_shared(|site| (site.turn, site.pos));
            if let Some(latest) = theater.last().map(|site| site.turn) {
                let cutoff = latest.saturating_sub(8);
                theater.retain(|site| site.turn >= cutoff);
            }
            const THEATER_SITES_SENT: usize = 24;
            if theater.len() > THEATER_SITES_SENT {
                theater.drain(..theater.len() - THEATER_SITES_SENT);
            }
            json!({
                "conflict": anchor.conflict,
                "aggressor": anchor.declarer,
                "defender": anchor.target,
                "casus_belli": casus_belli,
                "joint_war_until": joint_war_until,
                "started": started,
                "ended": ended,
                "turns": ended.unwrap_or(g.turn).saturating_sub(started),
                "outcome": outcome,
                "victor": victor,
                "theater": theater.into_iter().map(|site| json!({
                    "turn": site.turn,
                    "pos": [site.pos.0, site.pos.1],
                })).collect::<Vec<_>>(),
                "sides": [
                    {"player": anchor.declarer, "units_lost": side_losses[0].units,
                     "cities_lost": side_losses[0].cities},
                    {"player": anchor.target, "units_lost": side_losses[1].units,
                     "cities_lost": side_losses[1].cities},
                ],
                "parties": parties,
                "highlights": highlights.into_iter().map(|highlight| json!({
                    "turn": highlight.turn,
                    "kind": highlight.kind,
                    "actor": highlight.actor,
                    "subject": highlight.subject,
                    "city": highlight.city,
                })).collect::<Vec<_>>(),
                "peace_terms": settlements.into_values().map(|peace| json!({
                    "turn": peace.turn,
                    "first": peace.first,
                    "second": peace.second,
                    "terms": peace.terms,
                })).collect::<Vec<_>>(),
                "fronts": records.iter().map(|war| front_json(g, war, explored)).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// One front of a conflict on its own: the pair fighting it and what each
/// side has lost on it.
///
/// `sides` and `parties` fold a conflict's fronts together, which is the
/// account a war card wants. A view that follows one civilization's wars
/// pair by pair cannot take it apart again: in a war of three against one,
/// the one's losses are a single sum over three fronts. Each front is one
/// bilateral record (`WarRecord`), so it is told here as it is kept.
///
/// A city-state fighting in its Suzerain's front has its own row. Where the
/// front last saw action is given only on ground this view has explored, as
/// the conflict's `theater` is. The turn alone gives no ground away.
fn front_json(g: &Game, war: &crate::game::WarRecord, explored: Option<&BTreeSet<Pos>>) -> Value {
    let mut players = vec![war.aggressor, war.defender];
    players.extend(
        war.losses
            .keys()
            .copied()
            .filter(|player| *player != war.aggressor && *player != war.defender),
    );
    let last = war.theater.iter().max_by_key(|site| site.turn);
    json!({
        "aggressor": war.aggressor,
        "defender": war.defender,
        "started": war.started,
        "ended": war.ended,
        "losses": players.into_iter().map(|player| {
            let toll = war.losses_for(player);
            json!({
                "player": player,
                "units_lost": toll.units,
                "cities_lost": toll.cities,
                "unit_kinds": toll.unit_kinds,
                "city_losses": toll.city_losses,
            })
        }).collect::<Vec<_>>(),
        "last_action": last.map(|site| site.turn),
        "last_action_at": last
            .filter(|site| {
                explored.map_or_else(
                    || g.map.tiles.contains_key(&site.pos),
                    |set| set.contains(&site.pos),
                )
            })
            .map(|site| [site.pos.0, site.pos.1]),
    })
}

/// The tail of a civilization's event stream. Bounded because an observation
/// is sent every frame and a long game accumulates thousands.
///
/// The omniscient feed rotates through every seat, so per-item "researched"
/// and "adopted" entries would multiply by the number of civilizations and
/// drown the combined chronicle; its science and culture story is told by the
/// era-first world events instead. A civilization's own perspective keeps its
/// full personal log.
fn recent_events(g: &Game, pid: usize, omniscient: bool) -> Vec<Value> {
    const RECENT: usize = 60;
    let mut events: Vec<_> = g
        .chronicle
        .events
        .iter()
        .rev()
        .filter(|event| {
            event.player == pid
                && (!omniscient || !matches!(event.category.as_str(), "Science" | "Culture"))
        })
        .take(RECENT)
        .collect();
    events.reverse();
    events
        .into_iter()
        .map(|event| {
            json!({
                "turn": event.turn,
                // Whose event this is. The omniscient feed rotates through the
                // seats, so "the civilization being observed" is a different
                // answer on the next frame and the browser cannot infer this
                // from the frame it arrived on — which is what the event log's
                // civ filter needs, and the text only spells out in prose.
                "player": event.player,
                "category": event.category,
                "text": event.text,
                "pos": event.pos.map(|pos| [pos.0, pos.1]),
                "important": event.important,
            })
        })
        .collect()
}

/// The detonations this game has seen, oldest first. `id` is what lets a client
/// tell a fresh blast from one it has already shown without comparing fields —
/// two devices can land on the same tile on the same turn.
/// The result screen's history: one turn axis shared by every major
/// civilization, and per civilization a series for each figure, `null` on a
/// turn it did not play (not yet founded, or already gone). Whole numbers,
/// because a graph two hundred turns wide cannot show a tenth.
fn game_stats_json(g: &Game) -> Value {
    let rows = g.chronicle.turn_stats.as_slice();
    let mut turns: Vec<u32> = rows.iter().map(|row| row.turn).collect();
    turns.sort_unstable();
    turns.dedup();
    let column = |turn: u32| turns.binary_search(&turn).ok();
    let mut players: BTreeMap<u16, [Vec<Value>; 6]> = BTreeMap::new();
    for row in rows {
        let Some(index) = column(row.turn) else {
            continue;
        };
        let series = players
            .entry(row.player)
            .or_insert_with(|| std::array::from_fn(|_| vec![Value::Null; turns.len()]));
        let figures = [
            row.science,
            row.culture,
            row.production,
            row.faith,
            row.gold,
            f32::from(row.cities),
        ];
        for (line, figure) in series.iter_mut().zip(figures) {
            line[index] = json!(figure.round() as i64);
        }
    }
    json!({
        "turns": turns,
        "players": players.into_iter().map(|(player, [science, culture, production, faith, gold, cities])| json!({
            "id": player,
            "science": science, "culture": culture, "production": production,
            "faith": faith, "gold": gold, "cities": cities,
        })).collect::<Vec<_>>(),
    })
}

/// What each civilization has made so far, indexed by player id: its rows of
/// the result screen's record (`turn_stats`) added up, one row for each turn
/// it has collected. Production, Science, Culture and Faith as collected;
/// Gold net of upkeep, as the record keeps it. The record goes back and
/// branches with the world it is part of, so a world walked back to an
/// earlier turn, or copied onto another timeline, carries the totals of its
/// own past. A world that keeps no record adds up to nothing.
fn yield_totals(g: &Game) -> Vec<[f64; 5]> {
    let mut totals = vec![[0.0; 5]; g.players.len()];
    for row in g.chronicle.turn_stats.iter() {
        if let Some(sum) = totals.get_mut(usize::from(row.player)) {
            let figures = [
                row.production,
                row.science,
                row.culture,
                row.gold,
                row.faith,
            ];
            for (total, figure) in sum.iter_mut().zip(figures) {
                *total += f64::from(figure);
            }
        }
    }
    totals
}

fn totals_json(sum: &[f64; 5]) -> Value {
    json!({
        "production": round1(sum[0]), "science": round1(sum[1]),
        "culture": round1(sum[2]), "gold": round1(sum[3]), "faith": round1(sum[4]),
    })
}

fn nuclear_strikes_json(g: &Game) -> Vec<Value> {
    g.chronicle
        .nuclear_strikes
        .iter()
        .map(|strike| {
            json!({
                "id": strike.id,
                "turn": strike.turn,
                "attacker": strike.attacker,
                "target": [strike.target.0, strike.target.1],
                "thermonuclear": strike.thermonuclear,
                "platform": strike.platform,
                "launched_from": [strike.launched_from.0, strike.launched_from.1],
                "blast_radius": strike.blast_radius,
                "fallout_until": strike.fallout_until,
                "victims": strike.victims,
                "cities": strike.cities,
                "units_destroyed": strike.units_destroyed,
            })
        })
        .collect()
}

/// The walked-route ledger, through the viewer's fog. The omniscient
/// spectator and a unit's own player read a route whole; anyone else gets it
/// cut down to the visible stretches, each emitted as its own trail so a
/// client never has to reason about gaps — a route that dips into fog simply
/// arrives as two shorter ones.
fn unit_move_trails_json(
    g: &Game,
    pid: usize,
    omniscient: bool,
    vis: &BTreeSet<Pos>,
) -> Vec<Value> {
    let trail_json = |trail: &UnitMoveTrail, path: &[Pos]| {
        json!({
            "unit": trail.unit,
            "owner": trail.owner,
            "turn": trail.turn,
            "path": path.iter().map(|p| [p.0, p.1]).collect::<Vec<_>>(),
        })
    };
    let mut out = Vec::new();
    for trail in g.chronicle.unit_move_trails.iter() {
        if omniscient || trail.owner == pid {
            out.push(trail_json(trail, &trail.path));
            continue;
        }
        let mut run: Vec<Pos> = Vec::new();
        for &pos in &trail.path {
            if vis.contains(&pos) {
                run.push(pos);
                continue;
            }
            if run.len() > 1 {
                out.push(trail_json(trail, &run));
            }
            run.clear();
        }
        if run.len() > 1 {
            out.push(trail_json(trail, &run));
        }
    }
    out
}

/// Public victory-screen metrics. Each progress value is normalized to
/// 0..100 for sorting and meter width, while the underlying counts let the UI
/// describe the actual victory requirement instead of showing a vague percent.
///
/// Domination is two figures: the original capitals that decide it, and the
/// cities this civilization holds out of every city on the map, which is the
/// meter the tracker draws.
fn victory_progress_json(
    g: &Game,
    pid: usize,
    leading_score: i64,
    cities: usize,
    city_total: usize,
    religious_city_total: Option<usize>,
) -> Value {
    // The arithmetic lives on `Game` so the victory tracker and the AI read the
    // same standings; this only formats them.
    let r = g.victory_races(pid, leading_score);
    json!({
        "science": {
            "progress": round1(r.science),
            "projects": r.science_projects,
            "project_target": r.science_project_target,
            "distance": round1(r.exoplanet_distance),
            "distance_target": round1(r.exoplanet_distance_target),
            "speed": round1(r.exoplanet_speed),
            "techs": r.techs,
            "tech_total": r.tech_total,
        },
        "culture": {
            "progress": round1(r.culture),
            "tourists": r.foreign_tourists,
            "target": r.culture_target,
            "civics": r.civics,
            "civic_total": r.civic_total,
            "domestic": r.domestic_tourists,
            "rival_domestic": r.rival_domestic,
            "leading_domestic": r.leading_domestic,
        },
        "religious": {
            "progress": round1(r.religious),
            "converted": r.converted_civs,
            "target": r.religious_target,
            "cities_following": r.cities_following_religion,
            "city_total": religious_city_total,
        },
        "diplomatic": {
            "progress": round1(r.diplomatic),
            "points": r.diplomatic_points,
            "target": DIPLOMATIC_VICTORY_POINTS,
        },
        "domination": {
            "progress": round1(r.domination),
            "capitals": r.controlled_capitals,
            "target": r.capital_target,
            "cities": cities,
            "city_total": city_total,
        },
        "score": {
            "progress": round1(r.score),
            "points": r.score_points,
            "leader": leading_score,
        },
    })
}

/// The resources a tile view may name. A seated player is shown what its own
/// research has uncovered; the omniscient spectator is shown what the *first*
/// civilization to get there has uncovered, so an Iron deposit is nowhere on
/// the world map until somebody researches Bronze Working. Tournament Civ VI
/// hands its spectator every deposit at once, but a map that fills in as the
/// world learns to read it is the more honest picture of what the players are
/// actually deciding on.
///
/// Only majors count: a city-state never leads anyone to a resource. Whether
/// the discoverer is still alive does not matter — knowledge does not leave
/// the world with the civilization that found it, and a deposit that vanished
/// when its finder was conquered would be a very odd map.
///
/// Computed once per observation because it is read for every tile on the map.
struct RevealedResources {
    revealed: Vec<bool>,
    gated: Vec<bool>,
}

fn revealed_resources(g: &Game, pid: usize, omniscient: bool) -> RevealedResources {
    let len = g.rules.resources.len();
    let mut revealed = vec![false; len];
    let mut gated = vec![false; len];
    let majors: Vec<usize> = if omniscient {
        g.players
            .iter()
            .filter(|player| !player.is_minor && !player.is_barbarian)
            .map(|player| player.id)
            .collect()
    } else {
        Vec::new()
    };
    for (index, (resource, spec)) in g.rules.resources.iter().enumerate() {
        let has_gate = spec.tech.is_some() || spec.civic.is_some();
        gated[index] = has_gate;
        revealed[index] = if !has_gate {
            !omniscient || !majors.is_empty()
        } else if omniscient {
            majors
                .iter()
                .any(|&major| g.resource_visible_to(major, *resource))
        } else {
            g.resource_visible_to(pid, *resource)
        };
    }
    RevealedResources { revealed, gated }
}

/// One tile of a frame document, typed: the document's keys, in the sorted
/// order `serde_json`'s map gives them, each holding the value `json!` used to
/// be handed. So `to_value` of it is the tile's `Value`, and its serialized
/// bytes parse back to that same `Value` (the same `Serialize` impls, and
/// numbers round-trip).
#[derive(Serialize)]
struct TileDoc<'a> {
    adjacency: Option<Vec<AdjacencyDoc>>,
    appeal: Option<i32>,
    cliff_edges: [bool; 6],
    coastal_lowland: u8,
    continent: Option<usize>,
    disaster_yields: DisasterDoc,
    district: Option<Name>,
    district_yields: Option<YieldsDoc>,
    drought: bool,
    fallout_until: u32,
    feature: Option<Name>,
    flooded: bool,
    hills: bool,
    improvement: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    improvement_yields: Option<Box<YieldsDoc>>,
    owner: Option<usize>,
    owner_city: Option<u32>,
    owner_city_name: Option<&'a str>,
    pillaged: bool,
    planned_district: Option<PlannedDoc<'a>>,
    pos: [i32; 2],
    resource: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    resource_inactive: bool,
    river: bool,
    river_edges: [bool; 6],
    road: u8,
    storm: &'a Option<Name>,
    submerged: bool,
    terrain: Name,
    tourism: Option<f64>,
    wonder: Option<Name>,
    yields: Option<YieldsDoc>,
}

#[derive(Serialize)]
struct DisasterDoc {
    faith: f64,
    food: f64,
    production: f64,
}

#[derive(Serialize)]
struct PlannedDoc<'a> {
    adjacency: Vec<AdjacencyDoc>,
    district: &'a str,
    yields: YieldsDoc,
}

/// [`crate::rules::Yields`] with its fields in the order a `Value` keeps them,
/// so a tile written straight out is the text its tree would have been.
#[derive(Serialize)]
struct YieldsDoc {
    culture: f64,
    faith: f64,
    food: f64,
    gold: f64,
    production: f64,
    science: f64,
}

impl From<crate::rules::Yields> for YieldsDoc {
    fn from(yields: crate::rules::Yields) -> Self {
        let crate::rules::Yields {
            food,
            production,
            gold,
            science,
            culture,
            faith,
        } = yields;
        Self {
            culture,
            faith,
            food,
            gold,
            production,
            science,
        }
    }
}

/// [`crate::game::AdjacencySource`], in the same order for the same reason.
#[derive(Serialize)]
struct AdjacencyDoc {
    count: usize,
    percent: f64,
    raw: YieldsDoc,
    source: String,
    yields: YieldsDoc,
}

impl From<crate::game::AdjacencySource> for AdjacencyDoc {
    fn from(line: crate::game::AdjacencySource) -> Self {
        let crate::game::AdjacencySource {
            source,
            count,
            percent,
            yields,
            raw,
        } = line;
        Self {
            count,
            percent,
            raw: raw.into(),
            source,
            yields: yields.into(),
        }
    }
}

struct TileObsCtx<'a> {
    g: &'a Game,
    revealed: &'a RevealedResources,
    tourism_by_tile: &'a BTreeMap<Pos, f64>,
}

#[derive(Clone, Copy)]
struct TileOwner<'a> {
    owner: Option<usize>,
    city_name: Option<&'a str>,
}

#[derive(Clone, Copy)]
enum TileLiveness {
    Remembered,
    Live { on_map: bool },
}

fn tile_doc<'a>(
    ctx: &TileObsCtx<'a>,
    tile: &'a Tile,
    owner: TileOwner<'a>,
    liveness: TileLiveness,
    planned: Option<Name>,
) -> TileDoc<'a> {
    let g = ctx.g;
    let (live, on_map) = match liveness {
        TileLiveness::Remembered => (false, false),
        TileLiveness::Live { on_map } => (true, on_map),
    };
    let resource_entry = tile.resource.and_then(|res| {
        let idx = g.rules.resources.position_of(res)?;
        ctx.revealed.revealed[idx].then_some((res, idx))
    });
    let resource = resource_entry.map(|(res, _)| res.as_str());
    let (district_yields, adjacency) = tile
        .district
        .filter(|district| live && g.rules.districts.contains_name(*district))
        .map(|district| {
            (
                Some(g.district_yields(district, tile.pos).into()),
                Some(adjacency_docs(g, district, tile.pos)),
            )
        })
        .unwrap_or((None, None));
    let planned_district = planned
        .filter(|district| tile.district.is_none() && g.rules.districts.contains_name(*district))
        .map(|district| PlannedDoc {
            adjacency: adjacency_docs(g, district, tile.pos),
            district: district.as_str(),
            yields: g.district_yields(district, tile.pos).into(),
        });
    TileDoc {
        adjacency,
        appeal: live.then(|| g.tile_appeal(tile.pos)),
        cliff_edges: tile.cliff_edges,
        coastal_lowland: tile.coastal_lowland,
        continent: tile.continent,
        disaster_yields: DisasterDoc {
            faith: tile.disaster_faith,
            food: tile.disaster_food,
            production: tile.disaster_production,
        },
        district: tile.district,
        district_yields,
        drought: tile.drought,
        fallout_until: tile.fallout_until,
        feature: tile.feature,
        flooded: tile.flooded,
        hills: tile.hills,
        improvement: tile.improvement,
        // Only a live Pasture needs a research-aware override. Do not send
        // a current owner's research through a remembered tile.
        improvement_yields: (live && tile.improvement == Some(crate::name!("pasture")))
            .then(|| Box::new(g.pasture_yields(tile, owner.owner).into())),
        owner: owner.owner,
        owner_city: tile.owner_city,
        owner_city_name: if live { owner.city_name } else { None },
        pillaged: tile.pillaged,
        planned_district,
        pos: [tile.pos.0, tile.pos.1],
        resource,
        // The world map can name a deposit as soon as one major knows
        // it. Only the owner can unlock the payment. Never infer a rival's
        // missing research from an incomplete host roster or a fog memory.
        resource_inactive: live
            && g.observed_leader_types.is_empty()
            && resource_entry
                .zip(owner.owner)
                .is_some_and(|((res, idx), pid)| {
                    ctx.revealed.gated[idx] && !g.resource_visible_to(pid, res)
                }),
        river: tile.has_river(),
        river_edges: tile.river_edges,
        road: tile.road,
        storm: &tile.storm,
        submerged: tile.submerged,
        terrain: tile.terrain,
        tourism: live.then(|| {
            let value = if ctx.tourism_by_tile.is_empty() {
                0.0
            } else {
                ctx.tourism_by_tile.get(&tile.pos).copied().unwrap_or(0.0)
            };
            round1(value)
        }),
        wonder: tile.wonder,
        yields: on_map.then(|| {
            if tile.resource.is_some() && resource.is_none() {
                g.unrevealed_tile_yields(tile).into()
            } else {
                g.workable_tile_yields(tile.pos).into()
            }
        }),
    }
}

fn adjacency_docs(g: &Game, district: Name, pos: Pos) -> Vec<AdjacencyDoc> {
    g.district_adjacency_sources(district, pos)
        .into_iter()
        .map(AdjacencyDoc::from)
        .collect()
}

#[cfg(test)]
fn tile_json(
    g: &Game,
    tile: &Tile,
    owner: Option<usize>,
    revealed: &RevealedResources,
    live: bool,
    tourism_by_tile: &BTreeMap<Pos, f64>,
    planned: Option<&str>,
) -> Value {
    let owner_city_name = live
        .then(|| {
            tile.owner_city
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.name.as_str())
        })
        .flatten();
    let liveness = if live {
        TileLiveness::Live {
            on_map: g.map.tiles.contains_key(&tile.pos),
        }
    } else {
        TileLiveness::Remembered
    };
    let ctx = TileObsCtx {
        g,
        revealed,
        tourism_by_tile,
    };
    serde_json::to_value(tile_doc(
        &ctx,
        tile,
        TileOwner {
            owner,
            city_name: owner_city_name,
        },
        liveness,
        planned.map(Name::new),
    ))
    .unwrap_or(Value::Null)
}

/// A frame's tiles for delivery: every tile's mark, and the tile itself as a
/// `Value` for each tile the frame sends.
///
/// ★★★ A FRAME BUILT EVERY TILE'S JSON TO SEND THE FEW THAT CHANGED. A page is
/// sent only the tiles whose mark moved since the frame it holds, but marking
/// them meant building every tile as a `serde_json::Value` (thirty-one keys,
/// each an allocated string in a tree) and walking it, every frame: on a whole
/// site game the frame document was 10.8% of the engine thread. Now each tile
/// is marked straight off its typed document (`tile_mark::mark_of`), and a
/// `Value` is built only for a tile whose mark differs from the one the page
/// holds, or for every tile when the page holds none.
pub(crate) struct FrameTileMarks {
    pub(crate) marks: Vec<u64>,
    values: Vec<Option<Value>>,
    /// Every tile already written out, for a caller that asked for a whole map
    /// as text ([`with_whole_map_as_text`]). `values` is empty then.
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    text: Option<WholeMapText>,
    /// The document's `units`, for the same caller ([`units_text`]).
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    units: Option<Vec<u8>>,
    #[cfg(any(target_arch = "wasm32", test))]
    held: Option<Vec<u64>>,
    /// Where each tile stands, for a seated view, whose list grows as it
    /// explores. Empty for a spectator, who has every tile from the start.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) places: Vec<Pos>,
    /// The tiles of this frame that the page's shorter list lacks, when it has
    /// all the others in the same order ([`tiles_added`]).
    #[cfg(any(target_arch = "wasm32", test))]
    added: Option<Vec<usize>>,
}

/// Where the tiles a page lacks belong in this frame's list, when what it holds
/// (`held` tiles at `places`) is this list without them; `None` otherwise.
///
/// ★★★ EVERY TILE FOUND SENT THE WHOLE MAP AGAIN. A patch was made only between
/// lists of one length, which holds for a spectator. A seat finds new land on
/// most turns, and each of those sent all of its tiles, a megabyte of the 1.3
/// on the site's globe, for the hundred that had changed.
fn tiles_added(places: &[Pos], held: usize, now: &[Pos]) -> Option<Vec<usize>> {
    if places.len() != held || held >= now.len() {
        return None;
    }
    let mut added = Vec::with_capacity(now.len() - held);
    let mut next = 0;
    for (at, place) in now.iter().enumerate() {
        if places.get(next) == Some(place) {
            next += 1;
        } else {
            added.push(at);
        }
    }
    (next == held).then_some(added)
}

impl FrameTileMarks {
    /// See [`FrameTileMarks::added`].
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn take_added(&mut self) -> Option<Vec<usize>> {
        self.added.take()
    }

    /// Every tile this frame built, with its place in the list.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn take_built(&mut self) -> Vec<(usize, Value)> {
        let built = self.values.iter_mut().enumerate();
        built
            .filter_map(|(at, tile)| Some((at, tile.take()?)))
            .collect()
    }

    /// The tile at `at` as the document carries it. Built for every tile the
    /// frame sends, as decided by the marks the page was found to hold.
    pub(crate) fn take(&mut self, at: usize) -> Value {
        self.values[at].take().unwrap_or(Value::Null)
    }

    /// The whole map as text, when that is how it was built.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn take_text(&mut self) -> Option<WholeMapText> {
        self.text.take()
    }

    /// The units as text, whose place in the document holds nothing.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn take_units(&mut self) -> Option<Vec<u8>> {
        self.units.take()
    }

    /// Reclaim the `held` mark vector handed to [`with_whole_map_as_text`] so a
    /// single-viewer caller (`wasm.rs`) can compare it without cloning it twice.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn take_held(&mut self) -> Option<Vec<u64>> {
        self.held.take()
    }
}

/// Every tile of a map as the JSON array `map.tiles` holds.
///
/// A first frame carries all of them (3,242 on the site's globe). Each was
/// built as a tree of thirty-one allocated keys, written out from that tree
/// and dropped again; the fields of [`TileDoc`] are declared in the tree's
/// order, so the text can be written from the tile itself and is the same,
/// byte for byte.
pub(crate) struct WholeMapText(Vec<u8>);

impl WholeMapText {
    fn with_capacity(tiles: usize) -> Self {
        // A tile of the site's opening world is about 700 bytes.
        let mut text = Vec::with_capacity(tiles * 768 + 2);
        text.push(b'[');
        Self(text)
    }

    fn push(&mut self, tile: &TileDoc) {
        if self.0.len() > 1 {
            self.0.push(b',');
        }
        let start = self.0.len();
        if serde_json::to_writer(&mut self.0, tile).is_err() {
            self.0.truncate(start);
            self.0.extend_from_slice(b"null");
        }
    }

    /// How many bytes [`write_document`] adds to the document's own.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn len(&self) -> usize {
        self.0.len() + 1
    }
}

/// Write `document` with what its route wrote out itself where placeholders
/// stand: `whole_map` in `map.tiles`, each of `parts` under its own key.
/// Everything else is written as `serde_json` writes it.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn write_document(
    out: &mut Vec<u8>,
    document: &Value,
    whole_map: Option<&WholeMapText>,
    parts: &[(&str, Vec<u8>)],
) -> serde_json::Result<()> {
    frame_text::write_fields(out, document, |out, key, value| {
        if let Some((_, text)) = parts.iter().find(|(part, _)| *part == key) {
            out.extend_from_slice(text);
            return Ok(());
        }
        match (key, whole_map) {
            ("map", Some(tiles)) => frame_text::write_fields(out, value, |out, key, value| {
                if key != "tiles" {
                    return frame_text::write(out, value);
                }
                out.extend_from_slice(&tiles.0);
                out.push(b']');
                Ok(())
            }),
            _ => frame_text::write(out, value),
        }
    })
}

struct TileRequest {
    /// The marks of the tiles the page holds, if it holds a frame.
    held: Option<Vec<u64>>,
    /// Where those tiles stand, if its frame was a seat's ([`tiles_added`]).
    places: Vec<Pos>,
    sight_from_tiles: bool,
    /// Whether a whole map may come back as [`WholeMapText`].
    whole_map_as_text: bool,
}

enum MarkRequest {
    Asked(TileRequest),
    Answered(FrameTileMarks),
}

thread_local! {
    static TILE_MARKS: std::cell::RefCell<Option<MarkRequest>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `observe` with the first observation it makes marking its tiles into
/// [`FrameTileMarks`] (and leaving the document's `map.tiles` empty), given the
/// marks of the tiles the page holds (`held`, `None` when it holds none or
/// cannot be sent a patch). A tile is built as a `Value` when the page holds
/// no tiles, holds a different number of them, or holds a different mark for
/// it: exactly the tiles a delivery comparing the same marks sends.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_tile_marks<T>(
    held: Option<Vec<u64>>,
    observe: impl FnOnce() -> T,
) -> (T, Option<FrameTileMarks>) {
    with_frame_tiles(held, false, observe)
}

/// Mark a frame's tiles and optionally let a full-map spectator derive
/// visibility from them. Seated views always carry their own sight lists.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_frame_tiles<T>(
    held: Option<Vec<u64>>,
    sight_from_tiles: bool,
    observe: impl FnOnce() -> T,
) -> (T, Option<FrameTileMarks>) {
    let request = TileRequest {
        held,
        places: Vec::new(),
        sight_from_tiles,
        whole_map_as_text: false,
    };
    observe_with_tiles(request, observe)
}

/// [`with_frame_tiles`] for a caller that writes its own answer: a page that
/// holds no tiles gets a spectator's whole map as [`WholeMapText`].
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn with_whole_map_as_text<T>(
    held: Option<Vec<u64>>,
    places: Vec<Pos>,
    sight_from_tiles: bool,
    observe: impl FnOnce() -> T,
) -> (T, Option<FrameTileMarks>) {
    let request = TileRequest {
        held,
        places,
        sight_from_tiles,
        whole_map_as_text: true,
    };
    observe_with_tiles(request, observe)
}

fn observe_with_tiles<T>(
    request: TileRequest,
    observe: impl FnOnce() -> T,
) -> (T, Option<FrameTileMarks>) {
    TILE_MARKS.with(|slot| *slot.borrow_mut() = Some(MarkRequest::Asked(request)));
    let answer = observe();
    let tiles = TILE_MARKS.with(|slot| match slot.borrow_mut().take() {
        Some(MarkRequest::Answered(tiles)) => Some(tiles),
        _ => None,
    });
    (answer, tiles)
}

/// Hand the units over beside the tiles this observation has already marked.
fn answer_units_as_text(text: Vec<u8>) {
    TILE_MARKS.with(|slot| {
        if let Some(MarkRequest::Answered(tiles)) = slot.borrow_mut().as_mut() {
            tiles.units = Some(text);
        }
    });
}

thread_local! {
    static FOR_THE_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While one of these lives, what is written is for the site's own page.
struct ForThePage;

impl ForThePage {
    fn begin() -> Self {
        FOR_THE_PAGE.with(|page| page.set(true));
        Self
    }
}

impl Drop for ForThePage {
    fn drop(&mut self) {
        FOR_THE_PAGE.with(|page| page.set(false));
    }
}

/// Whether to leave out a field of a unit or a city that no page names: 58 of
/// a turn's 117 KB of units and 16 of its 105 KB of cities (2026-12-23), nearly
/// all of it zeros. Only a frame of the browser build leaves them out. A save
/// and every other reader of the document has them. A page that starts to read
/// one fails `what_a_page_is_not_sent_is_named_by_no_page`.
pub(crate) fn no_page_reads<T>(_: &T) -> bool {
    FOR_THE_PAGE.with(std::cell::Cell::get)
}

/// The request, if this observation is the first asked to mark its tiles.
fn tile_marks_asked() -> Option<TileRequest> {
    TILE_MARKS.with(|slot| {
        let mut slot = slot.borrow_mut();
        match slot.take() {
            Some(MarkRequest::Asked(request)) => Some(request),
            other => {
                *slot = other;
                None
            }
        }
    })
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) mod frame_text;
mod tile_mark;

struct PublicCity<'a> {
    id: u32,
    name: &'a str,
    owner: usize,
    pos: Pos,
    pop: i32,
    hp: i32,
    is_capital: bool,
    original_owner: usize,
    captured_from: Option<usize>,
    occupied_from: Option<usize>,
    wall_hp: i32,
    wall_max: i32,
    encampment_hp: i32,
    encampment_wall_hp: i32,
    encampment_pillaged: bool,
    defending_districts: &'a [crate::game::DefendingDistrict],
    religion: Option<&'a str>,
}

fn public_city_json(city: PublicCity<'_>) -> Value {
    let mut value = json!({
        "id": city.id,
        "name": city.name,
        "owner": city.owner,
        "pos": [city.pos.0, city.pos.1],
        "pop": city.pop,
        "hp": city.hp,
        "is_capital": city.is_capital,
        "original_owner": city.original_owner,
        "wall_hp": city.wall_hp,
        "wall_max": city.wall_max,
        "religion": city.religion,
    });
    if !no_page_reads(&city) {
        let unread = json!({
            "captured_from": city.captured_from,
            "occupied_from": city.occupied_from,
            "encampment_hp": city.encampment_hp,
            "encampment_wall_hp": city.encampment_wall_hp,
            "encampment_pillaged": city.encampment_pillaged,
            "defending_districts": city.defending_districts.iter().map(|d| json!({
                "kind": d.kind, "pos": d.pos, "hp": d.hp, "wall_hp": d.wall_hp,
                "pillaged": d.pillaged,
            })).collect::<Vec<_>>(),
        });
        merge(&mut value, unread);
    }
    value
}

fn remembered_city_json(city: &RememberedCity) -> Value {
    public_city_json(PublicCity {
        id: city.id,
        name: &city.name,
        owner: city.owner,
        pos: city.pos,
        pop: city.pop,
        hp: city.hp,
        is_capital: city.is_capital,
        original_owner: city.original_owner,
        captured_from: city.captured_from,
        occupied_from: city.occupied_from,
        wall_hp: city.wall_hp,
        wall_max: city.wall_max,
        encampment_hp: city.encampment_hp,
        encampment_wall_hp: city.encampment_wall_hp,
        encampment_pillaged: city.encampment_pillaged,
        defending_districts: &city.defending_districts,
        religion: city.religion.as_deref(),
    })
}

/// The Governor this viewer has posted to a city, including whether that
/// Governor's local effects are live yet. Assignments belong to the player
/// rather than to public map knowledge, so the omniscient spectator does not
/// need a city-by-city copy of them; a player does, including Amani's posting
/// to a city-state the player can currently see.
fn viewer_governor_json(g: &Game, pid: usize, city: u32, omniscient: bool) -> Value {
    if omniscient {
        return Value::Null;
    }
    let Some((id, state)) = g.players[pid]
        .governor_roster
        .iter()
        .find(|(_, governor)| governor.city == Some(city))
    else {
        return Value::Null;
    };
    let Some(spec) = g.rules.governors.get(id) else {
        return Value::Null;
    };
    let establishes_turn =
        state.assigned_turn + g.governor_establishment_turns(spec.establish_turns);
    let active_turn = establishes_turn.max(state.disabled_until);
    let status = if state.disabled_until > g.turn {
        "disabled"
    } else if establishes_turn > g.turn {
        "establishing"
    } else {
        "established"
    };
    json!({
        "id": id,
        "name": spec.name,
        "title": spec.title,
        "status": status,
        "established": status == "established",
        "active_turn": active_turn,
        "turns_remaining": active_turn.saturating_sub(g.turn),
        "promotions": state.promotions,
    })
}

#[derive(Clone, Copy)]
struct CityObsMetrics {
    housing_headroom: f64,
    loyalty_per_turn: f64,
    amenity_surplus: i64,
}

#[inline]
fn happiness_from_surplus(surplus: i64) -> &'static str {
    match surplus {
        5.. => "ecstatic",
        3..=4 => "happy",
        0..=2 => "content",
        -2..=-1 => "displeased",
        -4..=-3 => "unhappy",
        -6..=-5 => "unrest",
        _ => "revolt",
    }
}

#[cfg(test)]
fn live_city_json(
    g: &Game,
    pid: usize,
    city: &City,
    omniscient: bool,
    visible: &BTreeSet<Pos>,
) -> Value {
    live_city_json_with_metrics(g, pid, city, omniscient, visible).0
}

fn live_city_json_with_metrics(
    g: &Game,
    pid: usize,
    city: &City,
    omniscient: bool,
    visible: &BTreeSet<Pos>,
) -> (Value, Option<CityObsMetrics>) {
    let memory =
        (city.owner != pid && !omniscient).then(|| g.remember_city_for_viewer(city, pid, visible));
    let mut value = public_city_json(PublicCity {
        id: city.id,
        name: &city.name,
        owner: city.owner,
        pos: city.pos,
        pop: city.pop,
        hp: city.hp,
        is_capital: city.is_capital,
        original_owner: city.original_owner,
        captured_from: city.captured_from,
        occupied_from: city.occupied_from,
        wall_hp: city.wall_hp,
        wall_max: g.city_max_wall_hp(city),
        encampment_hp: city.encampment_hp,
        encampment_wall_hp: city.encampment_wall_hp,
        encampment_pillaged: city.encampment_pillaged,
        defending_districts: memory
            .as_ref()
            .map_or(city.defending_districts.as_slice(), |known| {
                known.defending_districts.as_slice()
            }),
        religion: g.city_religion(city),
    });
    // Religious pressure is visible with the city itself. Remembered cities
    // intentionally omit it, so a lens never reveals conversions under fog.
    value["religious_pressure"] = json!(city.pressure);
    value["atheist_pressure"] = json!(round1(city.atheist_pressure));
    let governor_assignment = viewer_governor_json(g, pid, city.id, omniscient);
    if !governor_assignment.is_null() {
        value["governor_assignment"] = governor_assignment;
    }
    if city.owner != pid && !omniscient {
        return (value, None);
    }

    let citizens = g.city_citizen_plan(city.id);
    let yields = g.city_yields(city.id);
    let housing = g.city_housing(city);
    let amenities = g.city_amenities(city);
    let amenities_required = Game::city_amenities_required(city);
    let amenity_surplus =
        amenities - amenities_required - g.players[city.owner].bankruptcy_amenity_penalty;
    let happiness = happiness_from_surplus(amenity_surplus);
    let power_demand = g.city_power_demand(city);
    let power_supply = g.city_power_supply(city);
    let powered = power_demand <= 0.0 || power_supply + 1e-9 >= power_demand;
    let loyalty_per_turn = g.city_loyalty_per_turn(city);
    let private = json!({
        "food": round1(city.food),
        "production": round1(city.production),
        "queue": city.queue,
        "buildings": city.buildings,
        "products": city.products,
        "districts": city.districts,
        "wonders": city.wonders,
        "owned_tiles": city.owned_tiles.iter()
            .map(|tile| json!([tile.0, tile.1])).collect::<Vec<_>>(),
        "yields": yields_json(&yields),
        "housing": housing,
        "amenities": amenities,
        "amenities_required": amenities_required,
        "amenity_surplus": amenity_surplus,
        "happiness": happiness,
        "power_demand": power_demand,
        "power_supply": power_supply,
        "powered": powered,
        "growth_need": g.growth_cost(city.pop),
        "queue_cost": city.queue.first()
            .map(|item| g.item_cost_for_city(city.owner, city.id, item)),
        "loyalty": round1(city.loyalty),
        "loyalty_per_turn": round1(loyalty_per_turn),
        "defense": round1(g.city_strength(city.id)),
        "loyalty_state": Game::loyalty_state(city.loyalty),
        "governor": g.players[city.owner].governors.contains(&city.id),
        "citizens": {
            "focus": citizens.strategy.focus,
            "weights": yields_json(&citizens.strategy.weights),
            "food_target": round1(citizens.strategy.food_target),
            // What the seat's own focus adds to those appetites, yield by
            // yield: zero is no opinion, above it favoured, below disfavoured.
            "emphasis": yields_json(
                &g.players[city.owner]
                    .citizen_focus
                    .get(&city.id)
                    .copied()
                    .unwrap_or_default(),
            ),
            "worked_tiles": citizens.worked_tiles.iter()
                .map(|tile| json!([tile.0, tile.1])).collect::<Vec<_>>(),
            "specialists": citizens.specialists,
            // Each district's specialist slots, where it stands, and how many
            // the seat has filled by hand.
            "specialist_slots": g.city_specialist_slots(city.id).into_iter()
                .map(|(family, tile, slots)| json!({
                    "placed": g.players[city.owner].specialist_locks.get(&city.id)
                        .and_then(|held| held.get(&family)).copied().unwrap_or(0),
                    "family": family, "pos": [tile.0, tile.1], "slots": slots,
                }))
                .collect::<Vec<_>>(),
            // Tiles the seat has placed a citizen on by hand.
            "locked": g.players[city.owner]
                .citizen_locks
                .get(&city.id)
                .map(|held| held.iter().map(|tile| json!([tile.0, tile.1])).collect::<Vec<_>>())
                .unwrap_or_default(),
        },
    });
    merge(&mut value, private);
    if !no_page_reads(city) {
        let unread = json!({
            "product_capacity": g.product_capacity(city),
            "reactor_age": city.reactor_age,
            "reactor_accident_risk": round1(100.0 * g.reactor_accident_risk(city.id)),
            "can_strike": g.city_can_strike(city),
            "free_city": g.players[city.owner].is_free_city,
        });
        merge(&mut value, unread);
    }
    // Nearly always empty, so it is left out rather than sent as an empty
    // array per city per frame.
    if !city.pillaged_buildings.is_empty() {
        value["pillaged_buildings"] = json!(city.pillaged_buildings);
    }
    (
        value,
        Some(CityObsMetrics {
            housing_headroom: housing - city.pop as f64,
            loyalty_per_turn,
            amenity_surplus,
        }),
    )
}

/// The tile a finished building stands on. A city's buildings are held per
/// city, so one in a district family it has twice is seated on the first.
fn building_site(g: &Game, city: &City, building: Name) -> Pos {
    let home = g
        .rules
        .buildings
        .get_interned(building)
        .and_then(|spec| spec.district)
        .filter(|home| *home != "city_center");
    let Some(home) = home else {
        return city.pos;
    };
    let family = g.district_family(home);
    city.districts
        .iter()
        .find(|(district, _)| g.district_family(**district) == family)
        .map_or(city.pos, |(_, pos)| *pos)
}

/// The buildings Map Search can find in other empires' cities, tile by tile.
///
/// Civ VI's panel walks every plot the player has revealed and lists what
/// stands on it, whoever owns the city and however long ago the plot was last
/// in sight (`GetPlotInfo` in `MapSearchPanel.lua`). A site says only that: a
/// tile, its owner and the buildings there, and it takes the tile being
/// revealed to earn one. A city whose centre was never seen answers for the
/// Campus that was, and not for its Monument. The one rule stricter than the
/// panel is contact: [`Game::has_met`] governs everything else this viewer is
/// told about an empire.
///
/// `viewer` is the seat the observation was built for, or `None` for the
/// omniscient spectator, whose observation already holds all of this. The page
/// asks only while a search is open, because the observation is rebuilt every
/// frame and its size is already a large share of the worker's time.
pub fn map_search_buildings(g: &Game, viewer: Option<usize>) -> Value {
    let Some(pid) = viewer else {
        return json!({ "sites": [] });
    };
    let seats = g.visibility_viewers(pid);
    let revealed = |pos: &Pos| {
        seats
            .iter()
            .any(|seat| g.players[*seat].explored.contains(pos))
    };
    let mut sites: BTreeMap<Pos, (usize, Vec<Name>, Vec<Name>)> = BTreeMap::new();
    for city in g
        .cities
        .values()
        .filter(|city| city.owner != pid && g.has_met(pid, city.owner))
    {
        for building in &city.buildings {
            let pos = building_site(g, city, *building);
            if !revealed(&pos) {
                continue;
            }
            let site = sites
                .entry(pos)
                .or_insert_with(|| (city.owner, Vec::new(), Vec::new()));
            site.1.push(*building);
            if city.pillaged_buildings.contains(building) {
                site.2.push(*building);
            }
        }
    }
    let sites: Vec<Value> = sites
        .into_iter()
        .map(|(pos, (owner, buildings, pillaged))| {
            json!({
                "pos": [pos.0, pos.1],
                "owner": owner,
                "buildings": buildings,
                "pillaged": pillaged,
            })
        })
        .collect();
    json!({ "sites": sites })
}

/// What a civilization makes a turn, as the standings show it: its cities'
/// yields, what the host said to add to them, and what the empire collects
/// that no city does.
fn empire_output_for_cities(g: &Game, pid: usize, cities: &[&City]) -> crate::rules::Yields {
    let mut output = crate::rules::Yields::default();
    for city in cities {
        output.add(g.city_yields(city.id));
    }
    if let Some(adjustment) = g.observed_yield_adjustments.get(&pid) {
        output.add(*adjustment);
    }
    output.add(g.player_yield_extras(pid));
    // An arena grants Gold and Science to the side rather than to a
    // city, so summing cities alone would report zero of both while
    // the treasury filled and the tree opened — and would report a
    // side with no city as having no economy at all. Add the grants
    // where they are actually collected, so the panel says what the
    // turn is about to do.
    output.add(g.arena_side_yields(pid));
    output
}

pub(crate) fn empire_output(g: &Game, pid: usize) -> crate::rules::Yields {
    let mut output = crate::rules::Yields::default();
    for cid in g.player_city_ids(pid) {
        output.add(g.city_yields(cid));
    }
    if let Some(adjustment) = g.observed_yield_adjustments.get(&pid) {
        output.add(*adjustment);
    }
    output.add(g.player_yield_extras(pid));
    output.add(g.arena_side_yields(pid));
    output
}

/// How one civilization stands on the open turn, in the numbers its row of
/// the standings shows: score, cities, population, net Gold a turn and what
/// it makes a turn. It is what something that plays many futures of a world
/// compares them by (`server/debugger.rs`, a lean answer's `seat` and the
/// `readings` of `play`), so it is a reading of the world and is given
/// whether or not anybody has met the civilization. A game the debugger
/// walks is never a mirrored one, so the counts are the board's own.
///
/// CIVVIS: Moneyball reads a seat's futures by it too (operator 2026-11-27:
/// "rows are different stats. cities, mil strength, food, happiness, hous,
/// prod, science yield, culture yield, etc."), so it also carries what the
/// standings' other columns show: military strength, the four city averages
/// (amenities over need, spare housing, loyalty a turn and Food Surplus, as
/// the player HUD reads them), and the techs, civics and tourism earned.
/// Each average is `None` with no city to average.
pub(crate) fn standing(g: &Game, pid: usize) -> Value {
    let player = &g.players[pid];
    let city_ids = g.player_city_ids(pid);
    let population: i32 = city_ids.iter().map(|&cid| g.cities[&cid].pop).sum();
    let output = empire_output(g, pid);
    let mean = |reading: &dyn Fn(&crate::game::City) -> f64| {
        (!city_ids.is_empty()).then(|| {
            round1(
                city_ids
                    .iter()
                    .map(|cid| reading(&g.cities[cid]))
                    .sum::<f64>()
                    / city_ids.len() as f64,
            )
        })
    };
    let food_surplus = (!city_ids.is_empty())
        .then(|| round1((output.food - 2.0 * f64::from(population)) / city_ids.len() as f64));
    json!({
        "turn": g.turn,
        "alive": player.alive,
        "score": g.score(pid),
        "cities": city_ids.len(),
        "population": population,
        "gold_per_turn": round1(player.gold_per_turn),
        "yields": yields_json(&output),
        "military": g.military_power(pid).round(),
        "amenities": mean(&|city| g.city_amenity_surplus(city) as f64),
        "housing": mean(&|city| g.city_housing_headroom(city)),
        "loyalty": mean(&|city| g.city_loyalty_per_turn(city)),
        "food_surplus": food_surplus,
        "techs": player.techs.len(),
        "civics": player.civics.len(),
        "tourism": round1(player.tourism_lifetime),
    })
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The tenth percentile of a civ's city readings, `(city, reading)` in the
/// civ's own city order, and the city that stands at it: P10 HAP. It is the
/// usual inclusive reading (Excel's PERCENTILE, numpy's default), so with ten
/// cities or fewer it falls between the least happy city and the next and
/// one unhappy outlier no longer sets the figure alone. The city is the one
/// nearest that point, the unhappier one at an even split; equal readings
/// keep the civ's order. `None` when there is no city to read.
fn tenth_percentile(mut readings: Vec<(u32, i64)>) -> Option<(u32, f64)> {
    let last = readings.len().checked_sub(1)?;
    readings.sort_by_key_shared(|&(_, reading)| reading);
    let at = 0.1 * last as f64;
    let low = at.floor() as usize;
    let part = at - low as f64;
    let high = (low + 1).min(last);
    let value = readings[low].1 as f64 + part * (readings[high].1 - readings[low].1) as f64;
    let city = readings[if part > 0.5 { high } else { low }].0;
    Some((city, round1(value)))
}

fn yields_json(ys: &crate::rules::Yields) -> Value {
    json!({
        "food": round1(ys.food), "production": round1(ys.production),
        "gold": round1(ys.gold), "science": round1(ys.science),
        "culture": round1(ys.culture), "faith": round1(ys.faith),
    })
}

fn merge(base: &mut Value, ext: Value) {
    if let (Value::Object(b), Value::Object(e)) = (base, ext) {
        b.extend(e);
    }
}

#[cfg(test)]
mod tests;
