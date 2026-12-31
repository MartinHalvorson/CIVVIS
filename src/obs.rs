//! JSON observation builder (fog-of-war view for a player) — feeds the GUI
//! and any external agent speaking the JSON protocol.
use crate::shared_sort::SharedSort;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::game::{
    AskingPrice, City, DealItems, Game, Item, RememberedCity, Unit, UnitMoveTrail,
    DIPLOMATIC_VICTORY_POINTS, EXOPLANET_TARGETS,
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
/// what allies share (`Game::alliance_shares_sight`). Every fog-honest observation
/// surface (the JSON protocol and the tensor builder) derives from this one
/// contract.
pub fn visibility(g: &Game, pid: usize) -> (BTreeSet<Pos>, BTreeSet<Pos>) {
    let p = &g.players[pid];
    let vis = g.player_visibility(pid);
    let mut explored = p.explored.to_btree();
    for (partner, alliance) in &p.alliances {
        if g.alliance_shares_sight(pid, *partner, alliance) {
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
    let viewer = Viewer::new(g, pid, omniscient, interactive);
    let page_request = tile_marks_asked();
    let for_the_page = page_request.is_some();
    let _left_out = for_the_page.then(ForThePage::begin);
    // The tiles first: they answer the page's request, and the other lists are
    // handed over beside them.
    let MapTiles {
        tiles,
        camps,
        sight_from_tiles,
    } = MapTiles::known_to(&viewer, page_request);
    let units = units_and_cities::units(&viewer, for_the_page);
    let (cities, city_metrics) = units_and_cities::cities(&viewer, for_the_page);
    let players = Standings::new(g, pid, omniscient, city_metrics).rows();

    let mut observation = world(&viewer);
    // Moved in, not written in the literal of `world`: `json!` copies whatever
    // value it is given, and these are the document's largest.
    observation["me"] = own_empire(&viewer);
    observation["players"] = Value::Array(players);
    // Where each unit has walked lately, oldest first. The client draws
    // these as movement tails and walks its move animations along them.
    // Unlike wars and strikes this is exactly the kind of thing fog is
    // for, so a seated view gets its own routes whole and everyone
    // else's clipped to the stretches it can currently see.
    observation["unit_move_trails"] = if for_the_page && omniscient {
        // A spectator reads every trail as the engine keeps it.
        let mut text =
            Vec::with_capacity(g.chronicle.unit_move_trails.len().saturating_mul(96) + 2);
        listed::write_value(&mut text, &*g.chronicle.unit_move_trails);
        hand_over("unit_move_trails", text);
        Value::Null
    } else {
        Value::Array(unit_move_trails_json(g, pid, omniscient, &viewer.in_sight))
    };
    // Who is fighting whom, since when, and at what cost. War is the one
    // part of the world every civilization can see from the outside, and
    // the diplomacy panel above already names every player, so this is
    // shown whole rather than through the viewer's fog.
    observation["wars"] = Value::Array(wars_json(g, viewer.explored.as_ref()));
    // Who stands with whom right now, pair by pair: the world-level
    // answer `players[]` cannot give, because each row there only says
    // how that civilization stands with the seat being observed.
    observation["world_politics"] = world_politics_json(g, pid, omniscient);
    observation["camps"] = Value::Array(camps);
    observation["map"]["tiles"] = Value::Array(tiles);
    if let Some(zones) = g.map.portal_zones() {
        observation["map"]["zones"] = json!(zones);
    }
    observation["units"] = units.answer("units");
    observation["cities"] = cities.answer("cities");
    if sight_from_tiles {
        // Both sight lists are the positions of the tiles in this very order.
        // Only a reader that can restore the lists after applying its tile
        // patch may use this representation.
        observation["map"]["sight_from_tiles"] = Value::Bool(true);
        return observation;
    }
    let (visible, turn_visible) = viewer.sight_lists();
    observation["visible"] = visible;
    observation["turn_visible"] = turn_visible;
    observation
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
            .filter(|p| p.alive && p.is_major())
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
                    let mut bond = json!({"first": first, "second": second, "kind": "team"});
                    if let Some(alliance) = g.alliance_with(first, second) {
                        bond["alliance"] = json!(alliance.kind);
                        bond["level"] = json!(alliance.level);
                        bond["until"] = json!(alliance.ends);
                    }
                    alliances.push(bond);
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
        "partial": g.leaders_come_from_a_host(),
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
    let rows: Vec<String> = if !g.leaders_come_from_a_host() {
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
/// The omniscient feed is every civilization's news, whoever is to move: a
/// picture lands at the end of a turn, and the news of that seat alone was
/// one civilization's log under the whole world's name. Its per-item
/// "researched" and "completed the civic" entries would drown the rest, so
/// they are left out. A civilization's own perspective keeps its full log.
fn recent_events(g: &Game, pid: usize, omniscient: bool) -> Vec<Value> {
    const RECENT: usize = 60;
    let mut events: Vec<&crate::game::Event> = Vec::with_capacity(RECENT);
    for event in g.chronicle.events.iter().rev() {
        let wanted = if omniscient {
            !matches!(event.category.as_str(), "Science" | "Culture")
        } else {
            event.player == pid
        };
        // One war or treaty is noted for each side in turn. The world is told once.
        let repeated = omniscient
            && events
                .last()
                .is_some_and(|last| last.turn == event.turn && last.text == event.text);
        if wanted && !repeated {
            events.push(event);
        }
        if events.len() == RECENT {
            break;
        }
    }
    events.reverse();
    events
        .into_iter()
        .map(|event| {
            json!({
                "turn": event.turn,
                // Whose event this is. The omniscient feed holds every seat's,
                // so the browser cannot infer this from the frame it arrived
                // on — which is what the event log's civ filter needs, and the
                // text only spells out in prose.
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
    let mut players: BTreeMap<u16, [Vec<Value>; 7]> = BTreeMap::new();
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
        // `null` all the way for a game whose record was begun without it.
        series[6][index] = json!(row.score);
    }
    json!({
        "turns": turns,
        "players": players.into_iter().map(|(player, [science, culture, production, faith, gold, cities, score])| json!({
            "id": player,
            "science": science, "culture": culture, "production": production,
            "faith": faith, "gold": gold, "cities": cities, "score": score,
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
/// meter the tracker draws. `unmet` is how many civilizations and city-states
/// the seat has not met, whose cities are in no count yet: without it a seat
/// alone on its island held "2 of 2 cities on the map".
fn victory_progress_json(
    g: &Game,
    pid: usize,
    leading_score: i64,
    cities: usize,
    city_total: usize,
    unmet: usize,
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
            "unmet": unmet,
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
#[derive(Clone, PartialEq)]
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
            .filter(|player| player.is_major())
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
    culture: u8,
    faith: f64,
    food: f64,
    production: f64,
    science: u8,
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

impl<'a> TileOwner<'a> {
    /// Whose city `tile` belongs to now.
    fn now(g: &'a Game, tile: &Tile) -> Self {
        let city = tile.owner_city.and_then(|city| g.cities.get(&city));
        Self {
            owner: city.map(|city| city.owner),
            city_name: city.map(|city| city.name.as_str()),
        }
    }
}

#[derive(Clone, Copy)]
enum TileLiveness {
    Remembered,
    Live { on_map: bool },
}

/// A tile as whoever sees it now is told of it.
fn tile_doc_in_sight<'a>(
    ctx: &TileObsCtx<'a>,
    tile: &'a Tile,
    planned: &BTreeMap<Pos, Name>,
) -> TileDoc<'a> {
    let owner = TileOwner::now(ctx.g, tile);
    let live = TileLiveness::Live { on_map: true };
    let planned_here = if planned.is_empty() {
        None
    } else {
        planned.get(&tile.pos).copied()
    };
    tile_doc(ctx, tile, owner, live, planned_here)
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
            culture: tile.disaster_culture,
            faith: tile.disaster_faith,
            food: tile.disaster_food,
            production: tile.disaster_production,
            science: tile.disaster_science,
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
            && !g.leaders_come_from_a_host()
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

/// A frame's tiles for delivery: every tile's mark, and the text of each tile
/// the frame sends.
///
/// ★★★ A FRAME BUILT EVERY TILE'S JSON TO SEND THE FEW THAT CHANGED. A page is
/// sent only the tiles whose mark moved since the frame it holds, but marking
/// them meant building every tile as a `serde_json::Value` (thirty-one keys,
/// each an allocated string in a tree) and walking it, every frame: on a whole
/// site game the frame document was 10.8% of the engine thread. Now each tile
/// is marked straight off its typed document (`tile_mark::mark_of`), and only a
/// tile whose mark differs from the one the page holds is written out, or
/// every tile when the page holds none.
pub(crate) struct FrameTileMarks {
    pub(crate) marks: Vec<u64>,
    /// The tiles to send, written out. `None` once taken.
    text: Option<TileText>,
    /// Other lists of that frame, by their key in the document, which holds
    /// nothing there ([`hand_over`]).
    parts: Vec<(&'static str, Vec<u8>)>,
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

    /// The tiles as text, when that is how they were built.
    pub(crate) fn take_text(&mut self) -> Option<TileText> {
        self.text.take()
    }

    /// The lists that came as text beside the tiles.
    pub(crate) fn take_parts(&mut self) -> Vec<(&'static str, Vec<u8>)> {
        std::mem::take(&mut self.parts)
    }

    /// Reclaim the `held` mark vector handed to [`with_whole_map_as_text`] so a
    /// single-viewer caller (`wasm.rs`) can compare it without cloning it twice.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(crate) fn take_held(&mut self) -> Option<Vec<u64>> {
        self.held.take()
    }
}

/// The tiles of a frame as JSON: every one, as the array `map.tiles` holds, or
/// those a page lacks with their places in its list, as `map.tiles_changed`.
///
/// A first frame carries all of them (3,242 on the site's globe). Each was
/// built as a tree of thirty-one allocated keys, written out from that tree
/// and dropped again; the fields of [`TileDoc`] are declared in the tree's
/// order, so the text can be written from the tile itself and is the same,
/// byte for byte.
pub(crate) struct TileText {
    whole: bool,
    text: Vec<u8>,
}

impl TileText {
    fn new(whole: bool, tiles: usize) -> Self {
        // A tile of the site's opening world is about 700 bytes; a delta frame
        // typically updates a handful of tiles.
        let room = if whole { tiles * 768 + 2 } else { 4096 };
        let mut text = Vec::with_capacity(room);
        text.push(b'[');
        Self { whole, text }
    }

    fn push(&mut self, at: usize, tile: &TileDoc) {
        if self.text.len() > 1 {
            self.text.push(b',');
        }
        if self.whole {
            listed::write_value(&mut self.text, tile);
        } else {
            listed::write_value(&mut self.text, &(at, tile));
        }
    }

    /// The key of the document's `map` it belongs under.
    pub(crate) fn key(&self) -> &'static str {
        if self.whole {
            "tiles"
        } else {
            "tiles_changed"
        }
    }

    /// How many bytes [`write_document`] adds to the document's own.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn len(&self) -> usize {
        self.text.len() + 1
    }
}

/// Write `document` with what its route wrote out itself where placeholders
/// stand: `tiles` in the `map`, each of `parts` under its own key.
/// Everything else is written as `serde_json` writes it.
pub(crate) fn write_document(
    out: &mut Vec<u8>,
    document: &Value,
    tiles: Option<&TileText>,
    parts: &[(&str, Vec<u8>)],
) -> serde_json::Result<()> {
    frame_text::write_fields(out, document, |out, key, value| {
        if let Some((_, text)) = parts.iter().find(|(part, _)| *part == key) {
            out.extend_from_slice(text);
            return Ok(());
        }
        match (key, tiles) {
            ("map", Some(tiles)) => frame_text::write_fields(out, value, |out, key, value| {
                if key != tiles.key() {
                    return frame_text::write(out, value);
                }
                out.extend_from_slice(&tiles.text);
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
}

enum MarkRequest {
    Asked(TileRequest),
    Answered(FrameTileMarks),
}

thread_local! {
    static TILE_MARKS: std::cell::RefCell<Option<MarkRequest>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `observe` with the first observation it makes being the page's own
/// frame: its long lists come back as text ([`TileText`], [`hand_over`]),
/// without what no page reads, and its tiles are marked into
/// [`FrameTileMarks`]. `held` is the marks of the tiles the page holds, `None`
/// when it holds none or cannot be sent a patch, and `places` where they stand
/// when its frame was a seat's. A tile is written when the page holds no
/// tiles, holds a different number of them, or holds a different mark for it.
/// With `sight_from_tiles` a full-map spectator derives visibility from them;
/// seated views always carry their own sight lists.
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
    };
    TILE_MARKS.with(|slot| *slot.borrow_mut() = Some(MarkRequest::Asked(request)));
    let answer = observe();
    let tiles = TILE_MARKS.with(|slot| match slot.borrow_mut().take() {
        Some(MarkRequest::Answered(tiles)) => Some(tiles),
        _ => None,
    });
    (answer, tiles)
}

/// Answer the page's request with this observation's tiles. `held` is what the
/// page said it holds, and `places` and `added` are a seat's: see
/// [`FrameTileMarks`].
fn answer_with_tiles(
    marks: Vec<u64>,
    text: TileText,
    held: Option<Vec<u64>>,
    places: Vec<Pos>,
    added: Option<Vec<usize>>,
) {
    #[cfg(not(any(target_arch = "wasm32", test)))]
    let _ = (held, places, added);
    let frame = FrameTileMarks {
        marks,
        text: Some(text),
        parts: Vec::new(),
        #[cfg(any(target_arch = "wasm32", test))]
        held,
        #[cfg(any(target_arch = "wasm32", test))]
        places,
        #[cfg(any(target_arch = "wasm32", test))]
        added,
    };
    TILE_MARKS.with(|slot| *slot.borrow_mut() = Some(MarkRequest::Answered(frame)));
}

/// Hand a list over as text, beside the tiles this observation has already
/// marked. The document holds nothing under its `key`.
fn hand_over(key: &'static str, text: Vec<u8>) {
    TILE_MARKS.with(|slot| {
        if let Some(MarkRequest::Answered(frame)) = slot.borrow_mut().as_mut() {
            frame.parts.push((key, text));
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
/// one fails `beta/unsent_fields_test.py`.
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

pub(crate) mod frame_text;
mod listed;
use listed::{Fields, Listed};
mod still_ground;
use still_ground::StillGround;
mod tile_mark;

mod map_tiles;
mod own_empire;
mod player_rows;
mod units_and_cities;
mod viewer;
mod world;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use map_tiles::opening_tile_marks;
use map_tiles::MapTiles;
use own_empire::own_empire;
pub(crate) use player_rows::SpectatorRows;
use player_rows::Standings;
use viewer::Viewer;
use world::world;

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

fn public_city(city: PublicCity<'_>, out: &mut Fields) {
    out.put("id", city.id);
    out.put("name", city.name);
    out.put("owner", city.owner);
    out.put("pos", city.pos);
    out.put("pop", city.pop);
    out.put("hp", city.hp);
    out.put("is_capital", city.is_capital);
    out.put("original_owner", city.original_owner);
    out.put("wall_hp", city.wall_hp);
    out.put("wall_max", city.wall_max);
    out.put("religion", city.religion);
    if !no_page_reads(&city) {
        out.put("captured_from", city.captured_from);
        out.put("occupied_from", city.occupied_from);
        out.put("encampment_hp", city.encampment_hp);
        out.put("encampment_wall_hp", city.encampment_wall_hp);
        out.put("encampment_pillaged", city.encampment_pillaged);
        let districts = city.defending_districts.iter().map(|d| {
            json!({
                "kind": d.kind, "pos": d.pos, "hp": d.hp, "wall_hp": d.wall_hp,
                "pillaged": d.pillaged,
            })
        });
        out.put("defending_districts", districts.collect::<Vec<_>>());
    }
}

fn remembered_city(city: &RememberedCity, out: &mut Fields) {
    let public = PublicCity {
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
    };
    public_city(public, out);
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
    /// What it makes a turn, and that taken apart by what it is building.
    made: f64,
    production: crate::game::ProductionRates,
}

#[cfg(test)]
fn live_city_json(
    g: &Game,
    pid: usize,
    city: &City,
    omniscient: bool,
    visible: &BTreeSet<Pos>,
) -> Value {
    let mut fields = Fields::Tree(serde_json::Map::new());
    live_city(g, pid, city, omniscient, visible, &mut fields);
    fields.into_value()
}

fn live_city(
    g: &Game,
    pid: usize,
    city: &City,
    omniscient: bool,
    visible: &BTreeSet<Pos>,
    out: &mut Fields,
) -> Option<CityObsMetrics> {
    let memory =
        (city.owner != pid && !omniscient).then(|| g.remember_city_for_viewer(city, pid, visible));
    let public = PublicCity {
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
    };
    public_city(public, out);
    // Religious pressure is visible with the city itself. Remembered cities
    // intentionally omit it, so a lens never reveals conversions under fog.
    out.put("religious_pressure", &city.pressure);
    out.put("atheist_pressure", round1(city.atheist_pressure));
    let governor_assignment = viewer_governor_json(g, pid, city.id, omniscient);
    if !governor_assignment.is_null() {
        out.put("governor_assignment", governor_assignment);
    }
    if city.owner != pid && !omniscient {
        if g.sees_inside_city(pid, city) {
            city_inside(g, city, out);
        }
        return None;
    }
    if let Some(holder) = city.held_before {
        out.put("held_before", holder);
    }
    let metrics = city_inside(g, city, out);
    city_orders(g, city, out);
    Some(metrics)
}

/// What a city's panel says of it: to its owner, to a spectator, and to a rival
/// whose access reaches so far (`Game::sees_inside_city`).
fn city_inside(g: &Game, city: &City, out: &mut Fields) -> CityObsMetrics {
    let seat = &g.players[city.owner];
    let yields = g.city_yields(city.id);
    let housing = g.city_housing(city);
    let amenities = g.city_amenities(city);
    let amenities_required = Game::city_amenities_required(city);
    let amenity_surplus = amenities - amenities_required - seat.bankruptcy_amenity_penalty;
    let power_demand = g.city_power_demand(city);
    let power_supply = g.city_power_supply(city);
    let powered = power_demand <= 0.0 || power_supply + 1e-9 >= power_demand;
    let loyalty_per_turn = g.city_loyalty_per_turn(city);
    let queue_cost = city.queue.first();
    let queue_cost = queue_cost.map(|item| g.item_cost_for_city(city.owner, city.id, item));
    out.put("food", round1(city.food));
    out.put("production", round1(city.production));
    out.put("queue", &city.queue);
    out.put("buildings", &city.buildings);
    out.put("products", &city.products);
    out.put("districts", &city.districts);
    out.put("wonders", &city.wonders);
    out.put("owned_tiles", &city.owned_tiles);
    out.put("yields", tenths(&yields));
    let production = g.city_production_rates(city, yields.production);
    out.put("production_base", round1(production.base));
    out.put("production_effective", round1(production.effective));
    out.put("housing", housing);
    out.put("amenities", amenities);
    out.put("amenities_required", amenities_required);
    out.put("amenity_surplus", amenity_surplus);
    out.put(
        "happiness",
        g.rules
            .parameters
            .happiness_at(amenity_surplus)
            .name
            .as_str(),
    );
    out.put("power_demand", power_demand);
    out.put("power_supply", power_supply);
    out.put("powered", powered);
    out.put("growth_need", g.growth_cost(city.pop));
    // What is left to grow on once the Citizens have eaten, below 0 where they
    // go hungry. The page divided by all the Food the city makes instead.
    let surplus = g.city_growth_surplus(city.owner, city.id, yields.food, housing, amenity_surplus);
    out.put("food_surplus", (surplus * 100.0).round() / 100.0);
    out.put("queue_cost", queue_cost);
    // How many times its Production goes into the build at hand, where a
    // policy, a wonder or a trait makes it more or less than once.
    let speed = g.item_prod_mult(city.owner, city.id, city.queue.first());
    if speed != 1.0 {
        out.put("queue_speed", (speed * 100.0).round() / 100.0);
    }
    out.put("loyalty", round1(city.loyalty));
    out.put("loyalty_per_turn", round1(loyalty_per_turn));
    out.put("defense", round1(g.city_strength(city.id)));
    out.put("loyalty_state", Game::loyalty_state(city.loyalty));
    out.put("governor", seat.governors.contains(&city.id));
    if !no_page_reads(city) {
        out.put("product_capacity", g.product_capacity(city));
        out.put("reactor_age", city.reactor_age);
        let risk = round1(100.0 * g.reactor_accident_risk(city.id));
        out.put("reactor_accident_risk", risk);
        out.put("can_strike", g.city_can_strike(city));
        out.put("free_city", seat.is_free_city);
    }
    // Nearly always empty, so it is left out rather than sent as an empty
    // array per city per frame.
    if !city.pillaged_buildings.is_empty() {
        out.put("pillaged_buildings", &city.pillaged_buildings);
    }
    CityObsMetrics {
        housing_headroom: housing - city.pop as f64,
        loyalty_per_turn,
        amenity_surplus,
        made: yields.production,
        production,
    }
}

/// How a seat has told a city's Citizens to work, which is nobody else's to read.
fn city_orders(g: &Game, city: &City, out: &mut Fields) {
    let seat = &g.players[city.owner];
    let citizens = g.city_citizen_plan(city.id);
    out.group("citizens", |out| {
        out.put("focus", &citizens.strategy.focus);
        out.put("weights", tenths(&citizens.strategy.weights));
        out.put("food_target", round1(citizens.strategy.food_target));
        // What the seat's own focus adds to those appetites, yield by
        // yield: zero is no opinion, above it favoured, below disfavoured.
        let emphasis = seat.citizen_focus.get(&city.id).copied();
        out.put("emphasis", tenths(&emphasis.unwrap_or_default()));
        out.put("worked_tiles", &citizens.worked_tiles);
        out.put("specialists", &citizens.specialists);
        // Each district's specialist slots, where it stands, and how many
        // the seat has filled by hand. Fields are declared in alphabetical
        // order so JSON output matches the serde_json::Map layout byte-for-byte.
        #[derive(Serialize)]
        struct SpecialistSlotObs {
            family: String,
            placed: usize,
            pos: Pos,
            slots: usize,
        }
        let city_locks = seat.specialist_locks.get(&city.id);
        let slots: Vec<SpecialistSlotObs> = g
            .city_specialist_slots(city.id)
            .into_iter()
            .map(|(family, tile, slots)| {
                let placed = city_locks
                    .and_then(|held| held.get(&family))
                    .copied()
                    .unwrap_or(0);
                SpecialistSlotObs {
                    family,
                    placed,
                    pos: tile,
                    slots,
                }
            })
            .collect();
        out.put("specialist_slots", &slots);
        // Tiles the seat has placed a citizen on by hand.
        if let Some(locked) = seat.citizen_locks.get(&city.id) {
            out.put("locked", locked);
        } else {
            out.put("locked", &[] as &[Pos]);
        }
    });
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
pub(crate) fn empire_output(g: &Game, pid: usize) -> crate::rules::Yields {
    let mut output = crate::rules::Yields::default();
    for cid in g.player_city_ids(pid) {
        output.add(g.city_yields(cid));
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
        "yields": tenths(&output),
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

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The tenth percentile of a civ's city readings, `(city, reading)` in the
/// civ's own city order, and the city that stands at it: P10 HAP. It is the
/// usual inclusive reading (Excel's PERCENTILE, numpy's default), so with ten
/// cities or fewer it falls between the least happy city and the next and
/// one unhappy outlier no longer sets the figure alone. The city is the one
/// nearest that point, the unhappier one at an even split; equal readings
/// keep the civ's order. `None` when there is no city to read.
pub(crate) fn tenth_percentile(mut readings: Vec<(u32, i64)>) -> Option<(u32, f64)> {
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

/// Yields to a tenth, as the document gives a city's.
fn tenths(yields: &crate::rules::Yields) -> YieldsDoc {
    YieldsDoc {
        culture: round1(yields.culture),
        faith: round1(yields.faith),
        food: round1(yields.food),
        gold: round1(yields.gold),
        production: round1(yields.production),
        science: round1(yields.science),
    }
}

#[cfg(test)]
mod tests;
