//! Borders: how a city's territory grows.
//!
//! The culture cost of a city's next tile (`border_influence_cost`),
//! growing its borders by one tile (`expand_borders`), and the culture
//! bomb that claims the ring around a new district or improvement
//! (`culture_bomb`).
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;

impl Game {
    /// Claim the tiles around `center` for `cid`, as the Civilopedia has it
    /// (`CULTURE_5`): within three tiles of the city, and also land another
    /// player owns, unless a City Center, a finished district or a Wonder
    /// stands there or it is part of a National Park (`0xae00f0`). What is still being built there is lost. `Mines` and the
    /// Preserve have `CaptureOwnedTerritory` 0 and take unowned land only.
    pub(super) fn culture_bomb(&mut self, cid: u32, center: Pos, takes_owned: bool) {
        let (home, owner) = (self.cities[&cid].pos, self.cities[&cid].owner);
        let claims: Vec<Pos> = self
            .nbrs(center)
            .into_iter()
            .filter(|position| self.wdist(*position, home) <= 3)
            .filter(|position| {
                self.map
                    .get(*position)
                    .is_some_and(|tile| match tile.owner_city {
                        None => true,
                        Some(other) => {
                            takes_owned
                                && tile.district.is_none()
                                && tile.wonder.is_none()
                                && tile.improvement != Some(crate::name!("national_park"))
                                && self.cities.get(&other).is_some_and(|city| {
                                    city.owner != owner && city.pos != *position
                                })
                        }
                    })
            })
            .collect();
        let mut losers = BTreeSet::new();
        for &position in &claims {
            if let Some(loser) = self.map.tiles[&position].owner_city {
                self.lose_tile(loser, position);
                losers.insert(loser);
            }
            let claimed = self.map.tiles.get_mut(&position).unwrap();
            claimed.change_hands(Some(cid));
            claimed.improvement_owner = claimed.improvement.map(|_| owner);
            if !self.cities[&cid].owned_tiles.contains(&position) {
                self.cities
                    .get_mut(&cid)
                    .unwrap()
                    .owned_tiles
                    .push(position);
            }
        }
        self.take_sites_inside(cid, &claims);
        self.culture_bomb_converts(owner, &losers);
    }

    /// `cid` gives up `position`, with what it was building there.
    pub(super) fn lose_tile(&mut self, cid: u32, position: Pos) {
        let foundation = self
            .map
            .tiles
            .get_mut(&position)
            .and_then(|tile| tile.district_foundation.take())
            .map(|foundation| foundation.district);
        self.drop_drowned_work(cid, position, foundation);
        self.free_wonder_ground(position);
        let owner = self.cities[&cid].owner;
        if let Some(city) = self.cities.get_mut(&cid) {
            city.owned_tiles.retain(|tile| *tile != position);
        }
        if let Some(locks) = self.players[owner].citizen_locks.get_mut(&cid) {
            locks.remove(&position);
        }
    }

    /// The tiles `cid` could take next, all of them equally cheap, in the order
    /// of their positions. The game asks the same for a tile grown by Culture and
    /// for one a new city opens with (library `2ddc74`).
    pub(super) fn next_border_tiles(&self, cid: u32) -> Vec<Pos> {
        let city_pos = self.cities[&cid].pos;
        let mut candidates = BTreeSet::new();
        for pos in &self.cities[&cid].owned_tiles {
            for n in self.nbrs(*pos) {
                let t = match self.map.get(n) {
                    Some(t) => t,
                    None => continue,
                };
                // Cultural expansion reaches two rings beyond the workable
                // radius in Civ VI. Gold purchases remain capped at ring 3.
                if t.owner_city.is_some() || self.wdist(n, city_pos) > 5 {
                    continue;
                }
                candidates.insert(n);
            }
        }

        let owner = self.cities[&cid].owner;
        let mut scored: Vec<(Pos, f64)> = candidates
            .into_iter()
            .map(|position| {
                (
                    position,
                    self.border_influence_cost(owner, city_pos, position),
                )
            })
            .collect();
        let costs = scored.iter().map(|(_, score)| *score);
        let Some(best_score) = costs.min_by(f64::total_cmp) else {
            return Vec::new();
        };
        scored.retain(|(_, score)| *score == best_score);
        // Sorted, so a fixed game seed remains reproducible across save loads.
        scored.sort_by_key_shared(|(position, _)| *position);
        scored.into_iter().map(|(position, _)| position).collect()
    }

    pub(super) fn expand_borders(&mut self, cid: u32) -> bool {
        let next = self.next_border_tiles(cid);
        if next.is_empty() {
            return false;
        }
        // Stock chooses randomly among exactly tied influence scores.
        let n = next[self.rng.below(next.len())];
        {
            let claimed = self.map.tiles.get_mut(&n).unwrap();
            claimed.change_hands(Some(cid));
            let city = self.cities.get_mut(&cid).unwrap();
            city.owned_tiles.push(n);
        }
        self.take_sites_inside(cid, &[n]);
        true
    }

    /// Lower is more attractive to Civ VI's cultural tile picker, as `owner`
    /// sees the board.
    ///
    /// The shipped `PLOT_INFLUENCE_*` values. A ring out from the City Center
    /// costs `DISTANCE_MULTIPLIER` 100 and `RING_COST` 100, so nothing outbids
    /// a free tile of a nearer ring: a Resource takes 105 off and a Natural
    /// Wonder another. Within a ring a Resource its owner can see goes first,
    /// at sea too; water without one costs 25; an improvement takes 5 off and a
    /// Barbarian Camp costs 100; and each raw yield point takes 1 off, as does
    /// each free tile beside it with a Resource or a Natural Wonder. What lies
    /// under Ice yields nothing.
    ///
    /// 1,331 of the 1,350 tiles ten logged players' cities took by Culture are
    /// the cheapest, or tied for it, by these numbers (`docs/FIDELITY.md`,
    /// "Which tile a city's borders take next").
    pub(super) fn border_influence_cost(&self, owner: usize, city_pos: Pos, position: Pos) -> f64 {
        let tile = &self.map.tiles[&position];
        let shows_resource = |tile: &Tile| {
            tile.resource
                .is_some_and(|resource| self.resource_visible_to(owner, resource))
        };
        let mut cost = 200.0 * self.wdist(position, city_pos) as f64;
        if shows_resource(tile) {
            cost -= 105.0;
        } else if self.rules.is_water(tile) {
            cost += 25.0;
        }
        match tile.improvement.as_deref() {
            Some("barbarian_camp") => cost += 100.0,
            Some(_) => cost -= 5.0,
            None => {}
        }
        if self.tile_is_natural_wonder(tile) {
            cost -= 105.0;
        }
        if tile.feature.as_deref() != Some("ice") {
            cost -= self.rules.tile_yields(tile).total();
        }
        for neighbor in self.nbrs(position) {
            let adjacent = &self.map.tiles[&neighbor];
            if adjacent.owner_city.is_some() {
                continue;
            }
            if self.tile_is_natural_wonder(adjacent) {
                cost -= 1.0;
            }
            if self.wdist(neighbor, city_pos) <= 5 && shows_resource(adjacent) {
                cost -= 1.0;
            }
        }
        cost
    }
}

#[cfg(test)]
mod tests;
