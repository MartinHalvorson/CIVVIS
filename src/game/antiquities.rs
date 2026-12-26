//! Where Antiquity Sites and Shipwrecks lie, and what a dig brings up.
//!
//! The map carries none when it is made. Every plot remembers the first thing
//! that happened on it: a tribal village taken, a Barbarian camp dispersed, a
//! battle fought, a ship sunk. When the first civilization learns Natural
//! History the world's sites are laid once, by lot, and a plot with a past
//! draws more lots than one without. The Artifact is of the era of that first
//! event and of one of the peoples in it. See `docs/FIDELITY.md`, "Artifacts
//! lie where history happened (2026-12-25)".

use serde::{Deserialize, Serialize};

use super::city::parks::is_unimproved;
use super::Game;
use crate::world::Tile;
use crate::Pos;

/// `ARCHAEOLOGY_SITES_PER_CIV_LAND`.
const LAND_SITES_PER_CIV: usize = 6;
/// `ARCHAEOLOGY_SITES_PER_CIV_SEA`.
const SEA_SITES_PER_CIV: usize = 2;
/// `ARCHAEOLOGY_MAX_ERA`: the Industrial era. `GreatWorks` has no Artifact of
/// a later one.
const LAST_ERA: usize = 4;
/// Lots a plot with a past draws, and one without. No shipped file names them:
/// each pair is the ratio the live logs show.
const LAND_LOTS: [usize; 2] = [4, 1];
const COAST_LOTS: [usize; 2] = [70, 7];
const OCEAN_LOTS: [usize; 2] = [70, 1];

/// What the ground keeps of one event, or of a relic nobody saw left there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Antiquity {
    pub era: usize,
    /// The people who did it: the attacker, or whoever took the village or
    /// the camp.
    pub acting: usize,
    /// The people it was done to, where the event had two sides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<usize>,
}

impl Game {
    /// Keep `acting`'s deed at `pos` in the ground, unless something happened
    /// there before it or the sites are already laid.
    pub(super) fn leave_in_the_ground(&mut self, pos: Pos, acting: usize, target: Option<usize>) {
        if self.antiquities_laid || self.antiquities.contains_key(&pos) || self.is_arena() {
            return;
        }
        let era = self.world_era.min(LAST_ERA);
        self.antiquities.insert(
            pos,
            Antiquity {
                era,
                acting,
                target,
            },
        );
    }

    /// A blow between two units at `pos`. On land any battle leaves something
    /// behind; at sea only a ship that went down.
    pub(super) fn leave_a_battle(&mut self, pos: Pos, acting: usize, target: usize, killed: bool) {
        if killed
            || self
                .map
                .get(pos)
                .is_some_and(|tile| !self.rules.is_water(tile))
        {
            self.leave_in_the_ground(pos, acting, Some(target));
        }
    }

    /// Lay the world's sites, once, for the first major civilization to know
    /// Natural History.
    pub(super) fn lay_antiquities(&mut self) {
        if self.antiquities_laid || self.is_arena() || !self.host_observed.is_empty() {
            return;
        }
        self.antiquities_laid = true;
        let past = std::mem::take(&mut self.antiquities);
        let peoples: Vec<usize> = self
            .players
            .iter()
            .filter(|player| player.is_major())
            .map(|player| player.id)
            .collect();
        for (site, per_civ, apart) in [
            (crate::name!("antiquity_site"), LAND_SITES_PER_CIV, 2),
            (crate::name!("shipwreck"), SEA_SITES_PER_CIV, 1),
        ] {
            let at_sea = per_civ == SEA_SITES_PER_CIV;
            let standing: Vec<Pos> = self
                .map
                .tiles
                .iter()
                .filter(|(_, tile)| tile.resource == Some(site))
                .map(|(&pos, _)| pos)
                .collect();
            let mut plots: Vec<(Pos, usize)> = self
                .map
                .tiles
                .iter()
                .filter(|(_, tile)| {
                    self.rules.is_water(tile) == at_sea && self.can_hold_antiquities(tile)
                })
                .map(|(&pos, tile)| {
                    let [with_a_past, without] = match tile.terrain.as_str() {
                        "ocean" => OCEAN_LOTS,
                        _ if at_sea => COAST_LOTS,
                        _ => LAND_LOTS,
                    };
                    let lots = if past.contains_key(&pos) {
                        with_a_past
                    } else {
                        without
                    };
                    (pos, lots)
                })
                .collect();
            plots.retain(|&(pos, _)| standing.iter().all(|&dug| self.wdist(dug, pos) >= apart));
            for _ in standing.len()..per_civ * peoples.len() {
                let all: usize = plots.iter().map(|&(_, lots)| lots).sum();
                if all == 0 {
                    break;
                }
                let mut lot = self.rng.below(all);
                let drawn = plots
                    .iter()
                    .find(|&&(_, lots)| {
                        let here = lot < lots;
                        lot = lot.saturating_sub(lots);
                        here
                    })
                    .expect("the lot is one of the plots'")
                    .0;
                let left = match past.get(&drawn) {
                    Some(&event) => event,
                    None => self.forgotten_relic(&peoples),
                };
                self.antiquities.insert(drawn, left);
                self.map.tiles.get_mut(&drawn).unwrap().resource = Some(site);
                plots.retain(|&(pos, _)| self.wdist(drawn, pos) >= apart);
            }
        }
    }

    /// Whether a site can be laid on `tile`: any passable plot with nothing on
    /// it. The host keeps to neither terrain nor feature rows of the two
    /// resources: its sites also lie on fissures and volcanic soil, and its
    /// wrecks in the ocean and on reefs.
    fn can_hold_antiquities(&self, tile: &Tile) -> bool {
        tile.resource.is_none()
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

    /// What lies at a site where nothing is remembered: something of a past
    /// era, by one of `peoples`.
    fn forgotten_relic(&mut self, peoples: &[usize]) -> Antiquity {
        Antiquity {
            era: self.rng.below(self.world_era.clamp(1, LAST_ERA + 1)),
            acting: peoples[self.rng.below(peoples.len().max(1))],
            target: None,
        }
    }

    /// The era of the Artifact `pid` digs up at `pos`, and the people it is
    /// of. Where the event had two sides the player picks one: here, the
    /// other side when the acting one already has a piece of that era in the
    /// collection and the other has not, as a themed museum wants three peoples.
    pub(super) fn dig_up(&mut self, pid: usize, pos: Pos) -> (usize, String) {
        let find = match self.antiquities.remove(&pos) {
            Some(find) => find,
            None => {
                let peoples: Vec<usize> = self
                    .players
                    .iter()
                    .filter(|player| player.is_major())
                    .map(|player| player.id)
                    .collect();
                self.forgotten_relic(&peoples)
            }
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
