//! Conservative overland settlement checks for Premier League openings.
//!
//! Match the private Firaxis observer in tools/civ6_control/cpl_remap.lua.
//! Only this report sees the whole board. No route is given to an AI.

use super::{Game, MapScript};
use serde::Serialize;

#[cfg(test)]
mod tests;

type Pos = (i32, i32);

/// A Settler has two movement points per turn. Founding on turn seven
/// requires at least one of the fourteen points to remain after travel.
const LIMIT: usize = 13;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
/// An independent journey from a capital to a possible new city.
pub struct Site {
    pos: Pos,
    turn: usize,
}

/// Number of sites required beyond the capital on this map.
pub fn additional_cities(map: MapScript) -> usize {
    match map {
        MapScript::RichHighlands
        | MapScript::RichRiverlands
        | MapScript::EastWest
        | MapScript::Lakes
        | MapScript::Pangaea
        | MapScript::SevenSeas => 3,
        _ => 2,
    }
}

fn arrival(spent: usize, cost: f64, crossing: bool) -> usize {
    if crossing || cost > 1.0 {
        // A full Settler can enter a costly tile. With only one point left
        // it must first wait for the next turn.
        spent + spent % 2 + 2
    } else {
        spent + 1
    }
}

/// Check actual compatible sets. The first legal site can be too close to
/// *both* of the only two mutually compatible sites.
fn choose(game: &Game, candidates: &[Site], remaining: usize, picked: &mut Vec<Site>) -> bool {
    if remaining == 0 {
        return true;
    }
    for (i, site) in candidates.iter().enumerate() {
        if candidates.len() - i < remaining {
            break;
        }
        if picked.iter().any(|p| game.wdist(site.pos, p.pos) <= 3) {
            continue;
        }
        picked.push(*site);
        if choose(game, &candidates[i + 1..], remaining - 1, picked) {
            return true;
        }
        picked.pop();
    }
    false
}

/// Find mutually compatible settlements, ignoring future borders and bonuses.
pub fn sites(game: &Game, origin: Pos, occupied: &[Pos], needed: usize) -> Option<Vec<Site>> {
    let tiles = &game.map.tiles;
    if game.rules.is_water(&tiles[&origin]) {
        return None;
    }
    let mut queue: [Vec<Pos>; LIMIT + 1] = std::array::from_fn(|_| Vec::new());
    let mut best = vec![usize::MAX; tiles.len()];
    for &at in occupied {
        best[tiles.index_of(at)?] = 0;
    }
    best[tiles.index_of(origin)?] = 0;
    queue[0].push(origin);
    let mut candidates = Vec::new();
    let mut picked = Vec::with_capacity(needed);
    for spent in 0..=LIMIT {
        for at in std::mem::take(&mut queue[spent]) {
            if best[tiles.index_of(at)?] != spent {
                continue;
            }
            if spent > 0
                && game.terrain_allows_founding(&tiles[&at])
                && occupied.iter().all(|&other| game.wdist(at, other) > 3)
            {
                candidates.push(Site {
                    pos: at,
                    turn: spent / 2 + 1,
                });
            }
            if spent == LIMIT {
                continue;
            }
            for to in game.nbrs(at) {
                let i = tiles.index_of(to)?;
                let tile = &tiles[&to];
                if best[i] <= spent + 1
                    || tile.owner_city.is_some()
                    || game.rules.is_water(tile)
                    || !game.rules.is_passable(tile)
                {
                    continue;
                }
                let next = arrival(
                    spent,
                    game.rules.move_cost(tile),
                    game.map.has_river_edge(at, to),
                );
                if next <= LIMIT && next < best[i] {
                    best[i] = next;
                    queue[next].push(to);
                }
            }
        }
        // A proof this early suffices. A failure still searches all seven turns.
        if candidates.len() >= needed && choose(game, &candidates, needed, &mut picked) {
            return Some(picked);
        }
    }
    None
}
