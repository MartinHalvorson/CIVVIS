//! Cut one round home board from a flat world of the map asked for, then copy
//! it once per major seat. The board is a circle, so its gates are not all the
//! same walk from the starting settler, but every seat has the same ones.
//!
//! The board is a piece of the map and not a small map of its own, so what
//! fills it is what a flat world of that type is made of, at the scale and in
//! the latitudes it has there. Only the ways out are laid by hand.

use super::*;
use crate::setup::MapSize;

/// Rows a sheet has beyond the board cut from it, which is how far the board
/// can be moved north or south to stand on a good start.
const SPARE_ROWS: i32 = 6;

/// How many places on the sheet are looked at for the capital. The best of
/// them all would be the same spot of the same Earth every game.
const SITES_TRIED: usize = 24;

#[allow(clippy::too_many_arguments)]
pub(super) fn generate(
    rules: &Rules,
    width: i32,
    height: i32,
    majors: usize,
    minors: usize,
    script: MapScript,
    poles: MapPoles,
    world_age: WorldAge,
    rng: &mut Rng,
) -> (WorldMap, Vec<Pos>) {
    let count = majors.max(1);
    let radius = zone_radius(width, height, count);
    let (mut home, zone) = WorldMap::portal_template(count, radius);
    let center = zone.center;
    cut_from_sheet(
        &mut home, center, radius, rules, script, poles, world_age, rng,
    );

    let kept = open_the_gates(&mut home, &zone);
    water_the_capital(&mut home, center, &kept, rng);
    let rows = Rows::of(None);
    resources::place_resources(&mut home, rules, script, MapOptions::default(), rows, rng);

    // Deal city states in rounds. A partial round adds at most one extra
    // neighbor, with the same site free on the other boards.
    let mut sites = vec![center];
    for _ in 0..minors.div_ceil(count) {
        let site = minor_site(rules, &home, &sites, &kept)
            .or_else(|| raise_islet(&mut home, &sites, &kept));
        let Some(site) = site else { break };
        sites.push(site);
    }
    for site in &sites {
        let tile = home.tiles.get_mut(site).unwrap();
        tile.feature = None;
        tile.resource = None;
    }
    starts::add_goodies(rules, &mut home, &sites, &mut rng.clone());
    let (world, centers) = WorldMap::repeat_zone(&home, count, radius);
    let mut starts = centers[..majors].to_vec();
    for &site in sites.iter().skip(1) {
        for &(q, r) in &centers {
            if starts.len() == majors + minors {
                break;
            }
            starts.push((q + site.0 - center.0, r + site.1 - center.1));
        }
    }
    (world, starts)
}

/// The radius that gives each zone its share of a map this big. Even the
/// largest lobby must leave at least one distinct rim tile per rival.
pub fn zone_radius(width: i32, height: i32, count: usize) -> i32 {
    // A zone of radius r is a circle of √3/2 r tiles: 2.72 r² of them.
    let area = width.max(0) as usize * height.max(0) as usize / count;
    let radius = (area as f64 / 2.72).sqrt().round() as usize;
    radius.max(8).max((count - 1).div_ceil(6)) as i32
}

/// Roll a flat world of the type asked for and lay a round piece of it, with
/// a good start in the middle, on the home board.
#[allow(clippy::too_many_arguments)]
fn cut_from_sheet(
    home: &mut WorldMap,
    center: Pos,
    radius: i32,
    rules: &Rules,
    script: MapScript,
    poles: MapPoles,
    world_age: WorldAge,
    rng: &mut Rng,
) {
    // In a flat map's proportions, and never under the smallest one the
    // game's own scripts draw. Six zones or fewer are cut from Tiny, 60x38.
    let height = home.height + SPARE_ROWS;
    let width = height * 8 / 5;
    let size = MapSize::for_players(4);
    // No natural wonders: a wonder in every zone is the same wonder many times.
    let (sheet, _) = generate_with_script_and_leader_starts(
        rules,
        width,
        height,
        size.default_players,
        0,
        0,
        size.continents,
        script,
        MapTopology::Flat,
        poles,
        &[],
        &[],
        MapOptions {
            world_age,
            ..MapOptions::default()
        },
        rng,
    );
    // The whole disk fits on the sheet, clear of its seam and its polar rows.
    let inside = |edge: i32, at: i32| (radius + 2..edge - radius - 2).contains(&at);
    let ground: Vec<Pos> = sheet
        .tiles
        .iter()
        .filter(|(&(q, r), tile)| {
            let (col, row) = hex::axial_to_offset(q, r);
            inside(width, col)
                && inside(height, row)
                && !rules.is_water(tile)
                && rules.is_passable(tile)
        })
        .map(|(&pos, _)| pos)
        .collect();
    let tried: Vec<Pos> = (0..SITES_TRIED.min(ground.len()))
        .map(|_| ground[rng.below(ground.len())])
        .collect();
    let cut = tried
        .into_iter()
        .max_by_key(|&pos| (starts::start_quality(rules, &sheet, pos), pos));
    // A sheet with no land in its middle is open sea, and the start is an
    // island raised in it.
    let from = cut.unwrap_or_else(|| hex::offset_to_axial(width / 2, height / 2));
    let board: Vec<Pos> = home.tiles.keys().copied().collect();
    for &pos in &board {
        let mut tile = sheet.tiles[&(pos.0 - center.0 + from.0, pos.1 - center.1 + from.1)];
        tile.pos = pos;
        // Dealt again below, so that every zone has its share of everything.
        tile.resource = None;
        tile.improvement = None;
        tile.continent = tile.continent.map(|_| 0);
        // What ran on past the cut ends at the rim.
        for (edge, neighbor) in hex::neighbors(pos).into_iter().enumerate() {
            if !home.tiles.contains_key(&neighbor) {
                tile.river_edges[edge] = false;
                tile.cliff_edges[edge] = false;
            }
        }
        *home.tiles.get_mut(&pos).unwrap() = tile;
    }
    if cut.is_none() {
        for pos in home.disk(center, 2) {
            lay_ground(home, pos);
        }
    }
}

/// Make every gate one a player can use, and return the tiles nothing may
/// stand on if it is to stay one.
///
/// A gate's two ends are different gates of the one board, so both are given
/// the same element: whichever the map already has more of on the way to
/// them. A land gate can be walked to from the settler. A sea gate has
/// shallow water from its lanes to the settler's own shore.
fn open_the_gates(home: &mut WorldMap, zone: &crate::world::PortalZone) -> BTreeSet<Pos> {
    let center = zone.center;
    let salt =
        |home: &WorldMap, pos: Pos| matches!(home.tiles[&pos].terrain.as_str(), "coast" | "ocean");
    // The shortest way in from the middle of each gate, by the existing
    // valleys where there is a choice.
    let paths: Vec<Vec<Pos>> = zone
        .gates
        .iter()
        .map(|gate| {
            let mut path = vec![gate.tiles[gate.tiles.len() / 2]];
            while hex::distance(path[path.len() - 1], center) > 1 {
                let at = path[path.len() - 1];
                let step = home
                    .neighbors(at)
                    .into_iter()
                    .filter(|&p| hex::distance(p, center) < hex::distance(at, center))
                    .min_by_key(|p| (home.tiles[p].terrain == "mountain", home.tiles[p].hills, *p))
                    .expect("a disk's rim always has a step inward");
                path.push(step);
            }
            path
        })
        .collect();
    let gates = zone.gates.len();
    let at_sea: Vec<bool> = (0..gates)
        .map(|i| {
            let way: Vec<Pos> = [i, gates - 1 - i]
                .into_iter()
                .flat_map(|end| zone.gates[end].tiles.iter().chain(&paths[end]).copied())
                .collect();
            2 * way.iter().filter(|&&pos| salt(home, pos)).count() > way.len()
        })
        .collect();

    let mut kept = BTreeSet::from([center]);
    for (i, gate) in zone.gates.iter().enumerate() {
        if at_sea[i] {
            for &pos in &gate.tiles {
                lay_shallows(home, pos);
                kept.insert(pos);
            }
            continue;
        }
        for &pos in gate.tiles.iter().chain(&paths[i]) {
            lay_ground(home, pos);
            kept.insert(pos);
        }
        for pos in &gate.tiles {
            home.tiles.get_mut(pos).unwrap().hills = false;
        }
    }
    // The sea gates last, so the shore they reach is the finished one.
    let mut own = BTreeSet::from([center]);
    let mut queue = VecDeque::from([center]);
    while let Some(at) = queue.pop_front() {
        for next in home.neighbors(at) {
            let terrain = home.tiles[&next].terrain;
            let ground = !matches!(terrain.as_str(), "mountain" | "coast" | "ocean" | "lake");
            if ground && own.insert(next) {
                queue.push_back(next);
            }
        }
    }
    for (path, _) in paths.iter().zip(&at_sea).filter(|(_, at_sea)| **at_sea) {
        for (&pos, &next) in path.iter().zip(path[1..].iter().chain([&center])) {
            lay_shallows(home, pos);
            kept.insert(pos);
            if own.contains(&next) {
                break;
            }
        }
    }
    kept
}

/// Every capital has fresh water, whatever the map: a pond beside it where it
/// has none, or a bend of river where a pond would be in the way or in the sea.
fn water_the_capital(home: &mut WorldMap, center: Pos, kept: &BTreeSet<Pos>, rng: &mut Rng) {
    let mut around = hex::neighbors(center).to_vec();
    around.rotate_left(rng.below(6));
    let is = |home: &WorldMap, pos: Pos, terrains: &[&str]| {
        terrains.contains(&home.tiles[&pos].terrain.as_str())
    };
    if home.tiles[&center].has_river() || around.iter().any(|&p| is(home, p, &["lake"])) {
        return;
    }
    let pond = around.iter().copied().find(|&pos| {
        !kept.contains(&pos)
            && !is(home, pos, &["coast", "ocean"])
            && !home
                .neighbors(pos)
                .into_iter()
                .any(|p| is(home, p, &["coast", "ocean"]))
    });
    if let Some(pos) = pond {
        lay_shallows(home, pos);
        home.tiles.get_mut(&pos).unwrap().terrain = "lake".into();
        return;
    }
    around.retain(|&p| !is(home, p, &["coast", "ocean"]));
    for &bank in around.iter().take(3) {
        home.set_river_edge(center, bank, true);
    }
}

/// Make a tile ground a settler can walk over, if it is not already.
fn lay_ground(home: &mut WorldMap, pos: Pos) {
    let terrain = home.tiles[&pos].terrain;
    if !matches!(terrain.as_str(), "mountain" | "coast" | "ocean" | "lake") {
        return;
    }
    let neighbors = home.neighbors(pos);
    let like = neighbors
        .into_iter()
        .map(|p| home.tiles[&p].terrain)
        .find(|t| !matches!(t.as_str(), "mountain" | "coast" | "ocean" | "lake"));
    for neighbor in neighbors {
        home.set_cliff_edge(pos, neighbor, false);
        let tile = home.tiles.get_mut(&neighbor).unwrap();
        // The sea beside land is always shelf.
        if tile.terrain == "ocean" {
            tile.terrain = "coast".into();
        }
    }
    let tile = home.tiles.get_mut(&pos).unwrap();
    tile.terrain = like.unwrap_or_else(|| "grassland".into());
    tile.hills = false;
    tile.feature = None;
    tile.continent = Some(0);
}

/// Make a tile open shallow water, whatever stood there.
fn lay_shallows(home: &mut WorldMap, pos: Pos) {
    for neighbor in home.neighbors(pos) {
        home.set_river_edge(pos, neighbor, false);
        home.set_cliff_edge(pos, neighbor, false);
        // Floodplains do not outlive the river that made them.
        let bank = home.tiles.get_mut(&neighbor).unwrap();
        if !bank.has_river()
            && bank
                .feature
                .is_some_and(|feature| feature.as_str().ends_with("floodplains"))
        {
            bank.feature = None;
        }
    }
    let mut tile = Tile::new(pos);
    tile.terrain = "coast".into();
    *home.tiles.get_mut(&pos).unwrap() = tile;
}

/// Whether the board goes on for two tiles all round.
fn clear_of_the_rim(home: &WorldMap, pos: Pos) -> bool {
    home.disk(pos, 2).len() == 19
}

/// The land farthest from everyone already seated, and the best of that.
fn minor_site(rules: &Rules, home: &WorldMap, sites: &[Pos], kept: &BTreeSet<Pos>) -> Option<Pos> {
    let apart = |p: Pos| sites.iter().map(|&s| hex::distance(s, p)).min().unwrap();
    home.tiles
        .iter()
        .filter(|(&p, tile)| {
            !rules.is_water(tile)
                && rules.is_passable(tile)
                && clear_of_the_rim(home, p)
                && !kept.contains(&p)
                && apart(p) >= starts::MIN_START_SEPARATION
        })
        .map(|(&p, _)| p)
        .max_by_key(|&p| (apart(p), starts::start_quality(rules, home, p)))
}

/// An island for a city state the sea has left no room for.
fn raise_islet(home: &mut WorldMap, sites: &[Pos], kept: &BTreeSet<Pos>) -> Option<Pos> {
    let apart = |p: Pos| sites.iter().map(|&s| hex::distance(s, p)).min().unwrap();
    let site = home
        .tiles
        .keys()
        .copied()
        .filter(|&p| clear_of_the_rim(home, p) && home.disk(p, 1).iter().all(|q| !kept.contains(q)))
        .max_by_key(|&p| (apart(p), p))?;
    for pos in home.disk(site, 1) {
        lay_ground(home, pos);
    }
    Some(site)
}

#[cfg(test)]
mod tests;
