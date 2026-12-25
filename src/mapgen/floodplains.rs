//! Floodplains: `TerrainBuilder.GenerateFloodplains`, one to a river.
//!
//! The call is compiled, and all its script says is the least and the most
//! plots it lays, 4 and 10. The rest is read off the maps of recorded games.
//! List a river's banks from its source down, each plot where the river first
//! meets it, then read that list from the mouth up. The first four or more
//! plots in a row that are flat Grassland, Plains or Desert are the
//! floodplain, and it stops at ten. A river with no such stretch has none, and
//! no other stretch of the same river floods.
//!
//! Of 634 recorded rivers seen whole, with no tributary, 628 are laid by that
//! rule plot for plot (2026-12-24). So are 70 of 78 rivers with one tributary,
//! which is a river of its own. Ground the main river has already flooded
//! counts towards the tributary's stretch.

use super::*;

#[cfg(test)]
mod tests;

/// `iMinFloodplainSize` and `iMaxFloodplainSize`.
const FEWEST_PLOTS: usize = 4;
const MOST_PLOTS: usize = 10;

/// Lay every river's floodplain. `courses` are the rivers' edges, each from
/// its source down, in the order the rivers were made.
pub(super) fn add_floodplains(wm: &mut WorldMap, land: &BTreeSet<Pos>, courses: &[Vec<RiverEdge>]) {
    let mut rivers = Vec::new();
    for course in courses {
        let banks = banks_from_the_source(wm, course);
        let stretch = stretch_nearest_the_mouth(wm, land, &banks);
        for pos in &stretch {
            let tile = wm.tiles.get_mut(pos).unwrap();
            tile.feature = floodplain_of(&tile.terrain).map(Name::from);
        }
        if !stretch.is_empty() {
            rivers.push(stretch);
        }
    }
    wm.set_floodplains(rivers);
}

/// The feature a flat plot of this terrain floods into.
fn floodplain_of(terrain: &str) -> Option<&'static str> {
    match terrain {
        "desert" => Some("floodplains"),
        "grassland" => Some("grassland_floodplains"),
        "plains" => Some("plains_floodplains"),
        _ => None,
    }
}

fn banks_from_the_source(wm: &WorldMap, course: &[RiverEdge]) -> Vec<Pos> {
    let mut banks = Vec::new();
    let mut met = BTreeSet::new();
    // An edge that became a shoreline is no river any more.
    for (a, b) in course.iter().filter(|(a, b)| wm.has_river_edge(*a, *b)) {
        // Only at the source are both banks new. The game's edges belong to
        // the plot north or west of them, and that plot comes first.
        let owner_is_b = b.1 > a.1 || (b.1 == a.1 && hex::canon((b.0 + 1, b.1), wm.width) == *a);
        let pair = if owner_is_b { [*b, *a] } else { [*a, *b] };
        banks.extend(pair.into_iter().filter(|bank| met.insert(*bank)));
    }
    banks
}

fn stretch_nearest_the_mouth(wm: &WorldMap, land: &BTreeSet<Pos>, banks: &[Pos]) -> Vec<Pos> {
    let floods = |pos: &Pos| {
        let tile = &wm.tiles[pos];
        let floodplain = floodplain_of(&tile.terrain);
        land.contains(pos)
            && !tile.hills
            && floodplain.is_some()
            && tile
                .feature
                .is_none_or(|feature| Some(feature.as_str()) == floodplain)
    };
    let mut stretch = Vec::new();
    for bank in banks.iter().rev() {
        if floods(bank) {
            stretch.push(*bank);
            if stretch.len() == MOST_PLOTS {
                break;
            }
        } else if stretch.len() >= FEWEST_PLOTS {
            break;
        } else {
            stretch.clear();
        }
    }
    if stretch.len() < FEWEST_PLOTS {
        stretch.clear();
    }
    stretch
}
