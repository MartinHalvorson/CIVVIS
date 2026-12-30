//! Where a Barbarian camp is founded, and when.
//!
//! The shipped files hold the distances and the share. How the game weighs one
//! plot against another is in its library alone (docs/FIDELITY.md, "Where a
//! Barbarian camp stands").

use super::*;

/// `BARBARIAN_CAMP_FIRST_TURN_PERCENT_OF_TARGET_TO_ADD`.
const OPENING_PERCENT: usize = 33;
/// `BARBARIAN_CAMP_EXTRA_DISTANCE_PER_LOW_DIFFICULTY`, for each level below
/// Prince.
const MORE_ROOM_PER_LOW_LEVEL: i32 = 1;
/// `DIFFICULTY_PRINCE`, counted from Settler.
const PRINCE: i32 = 3;
/// A continent of this many tiles or fewer has no camps, unless it is part of a
/// larger landmass. Islands count with the continent they belong to.
const TOO_SMALL_FOR_A_CAMP: usize = 10;

/// A plot's steps to the nearest and to the second nearest of some places.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Steps {
    nearest: Option<i32>,
    second: Option<i32>,
}

impl Game {
    /// The Barbarians' turn for new camps. Until there has been one, a third
    /// of what the world wants comes at once. From there it gets
    /// one on every turn that finds it short.
    pub(in crate::game) fn found_barbarian_camps(&mut self) {
        if self.barb_camps.len() >= self.barbarian_camp_target() {
            return;
        }
        let short = self
            .barbarian_camps_wanted(&self.watched_by_civilizations())
            .saturating_sub(self.barb_camps.len());
        if short == 0 {
            return;
        }
        let first = self.barb_camp_sites.is_empty() && self.barb_camps.is_empty();
        let camps = if first {
            // Three short is none at all this turn: the share is rounded down.
            // A game for one civilization, which the real one does not have,
            // never wants more than three, so it gets its first camp here.
            let share = short * OPENING_PERCENT / 100;
            share.max(usize::from(self.barbarian_camp_target() <= 3))
        } else {
            1
        };
        self.found_camps_on_the_best_plots(camps, &self.watched_by_anyone());
    }

    /// Up to `camps` camps on the best plots of the board as it stands, no two
    /// of them on one continent. One drawn too near another is not founded, and
    /// nothing takes its place.
    fn found_camps_on_the_best_plots(&mut self, camps: usize, watched: &TileBits) {
        let mut best = self.best_camp_plots(watched);
        let mut founded: Vec<Pos> = Vec::new();
        for _ in 0..camps {
            if best.is_empty() {
                return;
            }
            let camp = best[self.rng.below(best.len())];
            let continent = self.map.tiles[&camp].continent;
            best.retain(|at| self.map.tiles[at].continent != continent);
            let apart = BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP;
            if founded
                .iter()
                .all(|other| self.wdist_capped(camp, *other, apart) > apart)
            {
                self.seat_barbarian_camp(camp);
                founded.push(camp);
            }
        }
    }

    /// The plots no other beats: far from every camp, and near a city but not
    /// too near.
    fn best_camp_plots(&self, watched: &TileBits) -> Vec<Pos> {
        let areas = self.founding_land_areas();
        let (mut on_area, mut on_continent) = (BTreeMap::new(), BTreeMap::new());
        for (area, tile) in areas.iter().zip(self.map.tiles.values()) {
            *on_area.entry(*area).or_insert(0usize) += 1;
            *on_continent.entry(tile.continent).or_insert(0usize) += 1;
        }
        let standing: Vec<Pos> = self.barb_camps.keys().copied().collect();
        let founded: Vec<Pos> = self.barb_camp_sites.keys().copied().collect();
        let from_a_camp = self.steps_from_each(&standing);
        let from_a_site = self.steps_from_each(&founded);
        let by_a_city = self.farthest_city_in_reach();
        let mut best = (i32::MIN, Vec::new());
        for at in self.barbarian_camp_plots(watched) {
            let Some(slot) = self.map.tiles.index_of(at) else {
                continue;
            };
            let tile = &self.map.tiles[&at];
            if on_area[&areas[slot]].max(on_continent[&tile.continent]) <= TOO_SMALL_FOR_A_CAMP
                || !Self::barbarian_camp_can_stand_on(tile)
            {
                continue;
            }
            let camp = from_a_camp[slot];
            let score = (camp.nearest.unwrap_or(-1)
                + camp.second.unwrap_or(-1)
                + from_a_site[slot].nearest.unwrap_or(0))
            .max(0)
                + by_a_city[slot];
            if score > best.0 {
                best = (score, Vec::new());
            }
            if score == best.0 {
                best.1.push(at);
            }
        }
        best.1
    }

    /// For each tile, how far the farthest City Center of a full civilization
    /// is that stands within reach of a camp there, or 0.
    fn farthest_city_in_reach(&self) -> Vec<i32> {
        let mut farthest = vec![0; self.map.tiles.len()];
        for city in self.cities.values() {
            if !self.players[city.owner].is_major() {
                continue;
            }
            for steps in 1..=BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP {
                for at in self.wring(city.pos, steps) {
                    if let Some(slot) = self.map.tiles.index_of(at) {
                        farthest[slot] = farthest[slot].max(steps);
                    }
                }
            }
        }
        farthest
    }

    /// Steps from every tile to the two nearest of `places`, by tile index. One
    /// sweep of the map, because a globe answers a long `wdist` with a path
    /// search.
    fn steps_from_each(&self, places: &[Pos]) -> Vec<Steps> {
        let far = Steps {
            nearest: None,
            second: None,
        };
        let mut steps = vec![far; self.map.tiles.len()];
        // The place each tile's nearest is counted from.
        let mut whose = vec![usize::MAX; steps.len()];
        let slots = places.iter().map(|at| self.map.tiles.index_of(*at));
        let slots = slots
            .zip(0..)
            .filter_map(|(slot, place)| Some((slot?, place)));
        let mut edge: Vec<(usize, usize)> = slots.collect();
        let mut step = 0;
        while !edge.is_empty() {
            let mut next = Vec::new();
            for (slot, place) in edge {
                let here = &mut steps[slot];
                if here.nearest.is_none() {
                    here.nearest = Some(step);
                    whose[slot] = place;
                } else if here.second.is_none() && whose[slot] != place {
                    here.second = Some(step);
                } else {
                    continue;
                }
                for near in self.map.neighbor_indices(slot).as_slice() {
                    let near = *near as usize;
                    if steps[near].second.is_none() && whose[near] != place {
                        next.push((near, place));
                    }
                }
            }
            edge = next;
            step += 1;
        }
        steps
    }

    /// How much farther off a person's cities a camp has to stay when somebody
    /// plays below Prince.
    pub(super) fn more_room_round(&self, owner: usize) -> i32 {
        if !self.is_human_seat(owner) {
            return 0;
        }
        let level = self.difficulty_spec().order as i32;
        MORE_ROOM_PER_LOW_LEVEL * (PRINCE - level).max(0)
    }

    /// The board after the Barbarians have founded their first camps.
    #[cfg(test)]
    pub(crate) fn with_opening_camps(mut self) -> Self {
        self.found_barbarian_camps();
        self
    }
}

#[cfg(test)]
#[path = "camp_place_tests.rs"]
mod tests;
