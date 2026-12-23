//! Roll one land-and-lakes home board, then copy it once per major seat.
//! Every gate is exactly one board radius from the starting settler.

use super::*;

pub(super) fn generate(
    rules: &Rules,
    width: i32,
    height: i32,
    majors: usize,
    minors: usize,
    rng: &mut Rng,
) -> (WorldMap, Vec<Pos>) {
    // A hex disk holds 3r(r+1)+1 tiles. Even the largest lobby must
    // leave at least one distinct rim tile per rival.
    let count = majors.max(1);
    let area = (width.max(0) as usize * height.max(0) as usize) / count;
    let radius = (area / 3).isqrt().max(8).max((count - 1).div_ceil(6)) as i32;
    let (mut home, zone) = WorldMap::portal_template(count, radius);
    let center = zone.center;
    let rows = Rows::of(None);
    let plots = rows.south_to_north(&home);
    let mut land = plots.iter().copied().collect();
    apply_tectonics(&mut home, &land, MapScript::LandOnly, rng);
    assign_biomes(&mut home, &plots, MapPoles::Randomized, rng);

    // Reserve a shortest land path to each gate and keep every lane open.
    // Prefer the existing valleys. No player needs a ship or a mountain
    // tunnel to get out, even when a ridge cuts right across the board.
    let mut dry: BTreeSet<_> = home.disk(center, 2).into_iter().collect();
    let mut approaches = BTreeSet::new();
    for gate in &zone.gates {
        dry.extend(gate.tiles.iter().copied());
        let mut at = gate.tiles[gate.tiles.len() / 2];
        while hex::distance(at, center) > 1 {
            at = home
                .neighbors(at)
                .into_iter()
                .filter(|&p| hex::distance(p, center) < hex::distance(at, center))
                .min_by_key(|p| (home.tiles[p].terrain == "mountain", home.tiles[p].hills, *p))
                .expect("a disk's rim always has a step inward");
            dry.insert(at);
        }
        approaches.insert(at);
    }
    for &pos in &dry {
        let tile = home.tiles.get_mut(&pos).unwrap();
        if tile.terrain == "mountain" || hex::distance(pos, center) <= 1 {
            tile.terrain = "grassland".into();
        }
        if hex::distance(pos, center) == radius {
            tile.hills = false;
        }
    }
    // Keep fresh water beside the capital without blocking a path. If
    // all six first steps are needed, use a river bend instead of a lake.
    let mut adjacent = hex::neighbors(center);
    adjacent.rotate_left(rng.below(6));
    let spring = adjacent.iter().find(|p| !approaches.contains(*p));
    if let Some(pos) = spring {
        land.remove(pos);
        let tile = home.tiles.get_mut(pos).unwrap();
        tile.terrain = "coast".into();
        tile.hills = false;
    }
    add_lakes(&mut home, &mut land, 4, &dry, rng);
    let plots: Vec<_> = plots.into_iter().filter(|p| land.contains(p)).collect();
    generate_rivers(&mut home, &plots, rng);
    if spring.is_none() && !home.tiles[&center].has_river() {
        for &bank in &adjacent[..3] {
            home.set_river_edge(center, bank, true);
        }
    }
    classify_lakes(&mut home);
    remove_water_boundary_rivers(&mut home);
    add_features(&mut home, &land, rows, rng);
    for &pos in &land {
        home.tiles.get_mut(&pos).unwrap().continent = Some(0);
    }
    resources::place_resources(&mut home, rules, MapScript::Portals, rows, rng);

    // Deal city states in rounds. A partial round adds at most one extra
    // neighbor, with the same site free on the other boards.
    let mut sites = vec![center];
    for _ in 0..minors.div_ceil(count) {
        let Some(site) = land
            .iter()
            .copied()
            .filter(|&p| {
                rules.is_passable(&home.tiles[&p])
                    && hex::distance(p, center) <= radius - 2
                    && !sites.contains(&p)
            })
            .max_by_key(|&p| {
                (
                    sites.iter().map(|&s| hex::distance(s, p)).min(),
                    start_quality(rules, &home, p),
                )
            })
        else {
            break;
        };
        sites.push(site);
    }
    for site in &sites {
        let tile = home.tiles.get_mut(site).unwrap();
        tile.feature = None;
        tile.resource = None;
    }
    place_artifact_quotas(rules, &mut home, 1, &sites.iter().copied().collect(), rng);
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

#[cfg(test)]
mod tests;
