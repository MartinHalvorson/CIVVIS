//! Where Antiquity Sites and Shipwrecks lie, and what a dig brings up.
//!
//! The map carries none when it is made. Every plot remembers the first thing
//! that happened on it: a tribal village taken, a Barbarian camp dispersed, a
//! battle fought, a ship sunk. The first civilization to learn Natural History
//! has the world's Antiquity Sites laid, the first to learn Cultural Heritage
//! its Shipwrecks. Both go where something happened or right beside it, and
//! only when that is not enough anywhere else. The Artifact is of the era of
//! that event and of one of the peoples in it.
//!
//! The game does this in its library (`566c58` and the seven functions after
//! it), read on 2026-12-26. See `docs/FIDELITY.md`, "Artifacts lie where
//! history happened (2026-12-25)".

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::city::parks::is_unimproved;
use super::Game;
use crate::shared_sort::SharedSort;
use crate::world::Tile;
use crate::Pos;

/// `ARCHAEOLOGY_SITES_PER_CIV_LAND`.
const LAND_SITES_PER_CIV: usize = 6;
/// `ARCHAEOLOGY_SITES_PER_CIV_SEA`.
const SEA_SITES_PER_CIV: usize = 2;
/// `ARCHAEOLOGY_MAX_ERA`: the Industrial era. `GreatWorks` has no Artifact of
/// a later one.
const LAST_ERA: usize = 4;
/// What a plot counts for where the event was, beside it, and anywhere else.
const THE_VERY_PLOT: usize = 100;
const BESIDE_IT: usize = 50;
const ANYWHERE: usize = 1;
/// The game's order of a plot's neighbours, clockwise from the north-east, as
/// headings of `WorldMap::compass_step`.
const CLOCKWISE: [usize; 6] = [1, 0, 5, 4, 3, 2];

/// What the ground keeps of one event, or of a relic nobody saw left there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Antiquity {
    /// The older of the eras the two peoples had reached.
    pub era: usize,
    /// The people who did it: the attacker, or whoever took the village or
    /// the camp.
    pub acting: usize,
    /// The people it was done to, where the event had two sides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<usize>,
}

/// The first thing of its kind to happen on a plot. The game goes through them
/// in the order they came.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastEvent {
    pub turn: u32,
    pub left: Antiquity,
}

/// A plot that may get a site: what it counts for, and what lies there.
struct Candidate {
    pos: Pos,
    score: usize,
    left: Option<Antiquity>,
}

impl Game {
    /// Keep `acting`'s deed at `pos` in the ground, unless something happened
    /// there before it or the sites are already laid.
    pub(super) fn leave_in_the_ground(&mut self, pos: Pos, acting: usize, target: Option<usize>) {
        self.remember_an_event(pos, false, acting, target);
    }

    /// A blow struck at `pos`. A wreck is left only where one of the two went
    /// down at sea; any other battle, at sea too, may leave a site on land.
    pub(super) fn leave_a_battle(&mut self, pos: Pos, acting: usize, target: usize, killed: bool) {
        let at_sea = |tile| self.rules.is_water(tile);
        let sunk = killed && self.map.get(pos).is_some_and(at_sea);
        self.remember_an_event(pos, sunk, acting, Some(target));
    }

    fn remember_an_event(&mut self, pos: Pos, sunk: bool, acting: usize, target: Option<usize>) {
        let laid = if sunk {
            self.wrecks_laid
        } else {
            self.antiquities_laid
        };
        if laid || self.past_events.contains_key(&(pos, sunk)) || self.is_arena() {
            return;
        }
        let other = target.map_or(LAST_ERA, |side| self.player_era(side));
        let left = Antiquity {
            era: self.player_era(acting).min(other).min(LAST_ERA),
            acting,
            target,
        };
        let turn = self.turn;
        self.past_events
            .insert((pos, sunk), PastEvent { turn, left });
    }

    /// A major civilization has finished `civic`: the first to know Natural
    /// History has the Antiquity Sites laid, the first to know Cultural
    /// Heritage the Shipwrecks.
    pub(super) fn lay_antiquities_for(&mut self, civic: &str) {
        match civic {
            "natural_history" => self.lay_antiquities(false),
            "cultural_heritage" => self.lay_antiquities(true),
            _ => {}
        }
    }

    /// Lay the world's sites, or its wrecks, once.
    fn lay_antiquities(&mut self, at_sea: bool) {
        let laid = if at_sea {
            self.wrecks_laid
        } else {
            self.antiquities_laid
        };
        if laid || self.is_arena() || !self.host_observed.is_empty() {
            return;
        }
        let (site, per_civ) = if at_sea {
            self.wrecks_laid = true;
            (crate::name!("shipwreck"), SEA_SITES_PER_CIV)
        } else {
            self.antiquities_laid = true;
            (crate::name!("antiquity_site"), LAND_SITES_PER_CIV)
        };
        let majors = self.players.iter().filter(|player| player.is_major());
        let standing = self.map.tiles.values();
        let standing = standing.filter(|tile| tile.resource == Some(site)).count();
        let wanted = (per_civ * majors.count()).saturating_sub(standing);

        let mut chosen = self.places_for_antiquities(at_sea, wanted);
        // The best first, and the first on the map where they are level.
        chosen.sort_by_key_shared(|place| std::cmp::Reverse(place.score));
        chosen.truncate(wanted);
        let mut named = vec![0; self.players.len()];
        for left in chosen.iter().filter_map(|place| place.left) {
            named[left.acting] += 1;
            if let Some(target) = left.target {
                named[target] += 1;
            }
        }
        for Candidate { pos, left, .. } in chosen {
            let left = left.unwrap_or_else(|| self.forgotten_relic(pos, &mut named));
            self.antiquities.insert(pos, left);
            self.map.tiles.get_mut(&pos).unwrap().resource = Some(site);
        }
        self.past_events.retain(|(_, sunk), _| *sunk != at_sea);
    }

    /// Every plot a site may take, no two of them neighbours, in the map's
    /// order. An event offers its own plot, or else those beside it. The rest
    /// of the world is asked only when the events offer too few.
    fn places_for_antiquities(&self, at_sea: bool, wanted: usize) -> Vec<Candidate> {
        let mut events: Vec<(Pos, PastEvent)> = self
            .past_events
            .iter()
            .filter(|((_, sunk), _)| *sunk == at_sea)
            .map(|((pos, _), event)| (*pos, *event))
            .collect();
        events.sort_by_key_shared(|(_, event)| event.turn);

        let mut places: BTreeMap<usize, Candidate> = BTreeMap::new();
        for (pos, event) in events {
            let left = Some(event.left);
            if self.offer_a_place(&mut places, at_sea, pos, THE_VERY_PLOT, left) {
                continue;
            }
            for heading in CLOCKWISE {
                if let Some(beside) = self.map.compass_step(pos, heading) {
                    self.offer_a_place(&mut places, at_sea, beside, BESIDE_IT, left);
                }
            }
        }
        if places.len() < wanted {
            for pos in self.map.tiles.keys() {
                self.offer_a_place(&mut places, at_sea, *pos, ANYWHERE, None);
            }
        }
        places.into_values().collect()
    }

    /// Put `pos` among the places unless it cannot hold a site, or is one of
    /// them or beside one already. Whether it is one of them now.
    fn offer_a_place(
        &self,
        places: &mut BTreeMap<usize, Candidate>,
        at_sea: bool,
        pos: Pos,
        worth: usize,
        left: Option<Antiquity>,
    ) -> bool {
        let Some(number) = self.map.tiles.index_of(pos) else {
            return false;
        };
        if places.contains_key(&number) {
            return true;
        }
        let tile = &self.map.tiles[&pos];
        let taken = |beside: Pos| {
            let beside = self.map.tiles.index_of(beside);
            beside.is_some_and(|beside| places.contains_key(&beside))
        };
        if !self.can_hold_antiquities(tile, at_sea)
            || self.map.neighbors(pos).into_iter().any(taken)
        {
            return false;
        }
        let score = worth * self.antiquity_priority(number, tile);
        places.insert(number, Candidate { pos, score, left });
        true
    }

    /// What a plot counts for by itself: `AntiquityPriority` of its terrain and
    /// its feature and the last digit of its number; twice that without a
    /// road, three times on nobody's land and twice on a civilization's, and
    /// twice with nobody standing there.
    fn antiquity_priority(&self, number: usize, tile: &Tile) -> usize {
        let terrain = match tile.terrain.as_str() {
            "desert" => 5,
            "tundra" => 3,
            "grassland" | "plains" | "coast" => 2,
            "snow" => 1,
            _ => 0,
        };
        let feature = match tile.feature.as_deref() {
            Some("jungle") => 5,
            Some("forest" | "oasis" | "marsh") => 2,
            Some(
                "floodplains"
                | "grassland_floodplains"
                | "plains_floodplains"
                | "geothermal_fissure"
                | "volcanic_soil"
                | "burning_forest"
                | "burnt_forest"
                | "burning_jungle"
                | "burnt_jungle",
            ) => 1,
            _ => 0,
        };
        let owner = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| self.players[city.owner].is_major());
        let land = match owner {
            None => 3,
            Some(true) => 2,
            Some(false) => 1,
        };
        let no_road = 1 + usize::from(tile.road == 0);
        let nobody_there = 1 + usize::from(self.unit_ids_at(tile.pos).is_empty());
        (terrain + feature + number % 10) * no_road * land * nobody_there
    }

    /// Whether a site can be laid on `tile`: any passable plot with nothing on
    /// it, and for a wreck any but a lake. The host keeps to neither terrain
    /// nor feature rows of the two resources: its sites also lie on fissures
    /// and volcanic soil, and its wrecks in the ocean and on reefs.
    fn can_hold_antiquities(&self, tile: &Tile, at_sea: bool) -> bool {
        self.rules.is_water(tile) == at_sea
            && tile.terrain != "lake"
            && tile.resource.is_none()
            && is_unimproved(tile)
            && tile.district.is_none()
            && !tile.is_a_building_site()
            && tile.wonder.is_none()
            && !tile.flooded
            && !tile.submerged
            && self.rules.is_passable(tile)
            && tile.feature.is_none_or(|feature| {
                feature != "ice" && !self.rules.features[feature].natural_wonder
            })
    }

    /// What lies at a site where nothing is remembered: a battle or a wreck of
    /// two peoples that started near, city-states among them, each the less
    /// likely the more sites it already has. The era is any the first of them
    /// has reached, the older ones likelier.
    fn forgotten_relic(&mut self, pos: Pos, named: &mut [usize]) -> Antiquity {
        let nearest = |besides: Option<usize>| {
            self.players
                .iter()
                .filter(|player| !player.is_barbarian && !player.is_free_city)
                .filter(|player| besides != Some(player.id))
                .filter_map(|player| Some((player.id, self.where_it_started(player.id)?)))
                .min_by_key(|(id, start)| self.wdist(*start, pos) as usize + 2 * named[*id])
                .map(|(id, _)| id)
        };
        let acting = nearest(None).unwrap_or(0);
        let target = nearest(Some(acting));
        for side in std::iter::once(acting).chain(target) {
            named[side] += 1;
        }
        // An era `n` back from the present one has `n + 2` lots.
        let present = self.player_era(acting);
        let mut lot = self.rng.below((2..present + 3).sum());
        let mut era = 0;
        while lot >= present + 2 - era {
            lot -= present + 2 - era;
            era += 1;
        }
        Antiquity {
            era: era.min(LAST_ERA),
            acting,
            target,
        }
    }

    /// About where a people started: at the first city it founded, or at its
    /// first unit while it has none.
    fn where_it_started(&self, pid: usize) -> Option<Pos> {
        let mut cities = self.cities.values();
        let first = cities.find(|city| city.original_owner == pid);
        first.map(|city| city.pos).or_else(|| {
            let mut units = self.units.values();
            units.find(|unit| unit.owner == pid).map(|unit| unit.pos)
        })
    }

    /// The era of the Artifact `pid` digs up at `pos`, and the people it is
    /// of. Where the event had two sides the player picks one: here, the
    /// other side when the acting one already has a piece of that era in the
    /// collection and the other has not, as a themed museum wants three peoples.
    pub(super) fn dig_up(&mut self, pid: usize, pos: Pos) -> (usize, String) {
        let find = match self.antiquities.remove(&pos) {
            Some(find) => find,
            None => self.forgotten_relic(pos, &mut vec![0; self.players.len()]),
        };
        let name = |side: usize| self.players[side].civ.clone();
        let held = |people: &str| {
            self.players[pid].great_work_pieces.iter().any(|piece| {
                piece.kind == "artifact" && piece.era == find.era && piece.creator == people
            })
        };
        let acting = name(find.acting);
        let people = match find.target.map(name) {
            Some(target) if held(&acting) && !held(&target) => target,
            _ => acting,
        };
        (find.era, people)
    }
}

#[cfg(test)]
mod tests;
