//! Extra placement preferences read from the resolved practice rules.
//! The BBM checks are scored against actual, reachable simulator sites.
use super::{most_first, Pos, WorldMap};
use crate::rules::StartPlacement;

pub(super) fn choose(wm: &WorldMap, sites: &[Pos], condition: StartPlacement) -> Vec<Pos> {
    let terrain = |p: Pos| wm.tiles[&p].terrain.as_str();
    let count = |p: Pos, r, kind| wm.disk_count(p, r, |at| terrain(at) == kind);
    let on_coast = |p| wm.neighbors(p).into_iter().any(|at| terrain(at) == "coast");
    most_first(sites, |start| {
        let positive = |n| (n > 0).then_some(n);
        match condition {
            StartPlacement::MountainLover => positive(count(start, 3, "mountain")),
            StartPlacement::KingOfTheNorth => positive(count(start, 6, "tundra")),
            StartPlacement::IAmSalty => on_coast(start).then_some(1),
            StartPlacement::ContinentSplit => {
                let home = wm.tiles[&start].continent?;
                let land = reachable(wm, start, 4);
                positive(
                    land.into_iter()
                        .filter(|at| wm.tiles[at].continent.is_some_and(|c| c != home))
                        .count(),
                )
            }
            StartPlacement::Hydrophobic => {
                if wm.disk_any(start, 3, on_coast) {
                    return None;
                }
                let land = reachable(wm, start, 6);
                (land.len() * 100 > 45 * wm.disk(start, 6).len()).then_some(land.len())
            }
        }
    })
}

fn reachable(wm: &WorldMap, start: Pos, range: usize) -> std::collections::BTreeSet<Pos> {
    let mut open = vec![start];
    let mut seen = std::collections::BTreeSet::from([start]);
    for _ in 0..range {
        let mut next = Vec::new();
        for at in open {
            for p in wm.neighbors(at) {
                let t = &wm.tiles[&p];
                if !matches!(t.terrain.as_str(), "mountain" | "ocean" | "coast" | "lake")
                    && seen.insert(p)
                {
                    next.push(p);
                }
            }
        }
        open = next;
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hex, name::Name};

    #[test]
    fn the_five_custom_preferences_read_their_own_geography() {
        let mut wm = WorldMap::new(44, 26);
        for t in wm.tiles.values_mut() {
            t.terrain = Name::new("grassland");
            t.continent = Some(0);
        }
        let [a, b] = [hex::offset_to_axial(8, 10), hex::offset_to_axial(24, 10)];
        let tile = |p: Pos, d| (p.0 + d, p.1);
        wm.tiles.get_mut(&tile(a, 1)).unwrap().terrain = Name::new("coast");
        wm.tiles.get_mut(&tile(a, 2)).unwrap().terrain = Name::new("mountain");
        wm.tiles.get_mut(&tile(b, 5)).unwrap().terrain = Name::new("tundra");
        wm.tiles.get_mut(&tile(b, 4)).unwrap().continent = Some(1);
        for (condition, expected) in [
            (StartPlacement::IAmSalty, a),
            (StartPlacement::MountainLover, a),
            (StartPlacement::KingOfTheNorth, b),
            (StartPlacement::Hydrophobic, b),
            (StartPlacement::ContinentSplit, b),
        ] {
            assert_eq!(choose(&wm, &[a, b], condition), [expected], "{condition:?}");
        }
        // The other continent is still four hexes away but no longer reachable.
        for p in wm.neighbors(tile(b, 4)) {
            wm.tiles.get_mut(&p).unwrap().terrain = Name::new("mountain");
        }
        assert!(choose(&wm, &[a, b], StartPlacement::ContinentSplit).is_empty());
    }
}
