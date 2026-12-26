//! The ground a wonder takes on the day it is begun.
//!
//! The game lays a wonder out at once: what grew and stood there goes, no
//! citizen works the tile, and nothing else may be built on it, whether the
//! city goes on with the wonder or puts it aside. The tile comes back when
//! somebody else finishes the wonder first. The counts are in
//! `docs/FIDELITY.md`, "A wonder takes its tile the day it is begun".

use super::*;

impl Game {
    /// Begin `wonder` on `pos`, or go on with it there.
    pub(in crate::game) fn begin_wonder(&mut self, cid: u32, wonder: Name, pos: Pos) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        if tile.wonder_foundation == Some(wonder) {
            return true;
        }
        if !self.wonder_sites(cid, &wonder).contains(&pos) {
            return false;
        }
        let stands_on_a_feature = !self.rules.wonders[wonder].feature.is_empty();
        self.clear_for_building(pos, stands_on_a_feature);
        self.map.tiles.get_mut(&pos).unwrap().wonder_foundation = Some(wonder);
        if self.rules.wonders[wonder]
            .effects
            .contains_key("free_adjacent_canals")
        {
            let owner = self.cities[&cid].owner;
            for site in self.panama_canal_cuts(owner, pos) {
                // Its own Canals leave the Woods or Rainforest they cross.
                self.clear_for_building(site, true);
                self.map.tiles.get_mut(&site).unwrap().wonder_foundation =
                    Some(crate::name!("canal"));
            }
        }
        true
    }

    /// Once a player has begun `wonder`, it has one site and one city that may
    /// go on with it. `None` while it has not; `Some(None)` for its other cities
    /// and while the site itself is under water or fallout.
    pub(in crate::game) fn site_of_a_begun_wonder(
        &self,
        cid: u32,
        wonder: Name,
        begun: &[(Name, u32, Pos)],
    ) -> Option<Option<Pos>> {
        let &(_, city, pos) = begun.iter().find(|(name, _, _)| *name == wonder)?;
        let tile = &self.map.tiles[&pos];
        let open = city == cid
            && !tile.flooded
            && tile.fallout_until <= self.turn
            && self.wonder_keeps_its_neighbour(wonder, pos);
        Some(open.then_some(pos))
    }

    /// Whether `tile` holds a district of the `family` a Wonder has to stand
    /// beside, whoever owns it. A pillaged one will not do: with every such
    /// district near a city of ours pillaged, the host's menu left the Wonder out
    /// on 3,689 city-turns and listed it on 60.
    pub(in crate::game) fn is_wonder_neighbour(
        &self,
        tile: &crate::world::Tile,
        family: Name,
    ) -> bool {
        tile.district.is_some_and(|district| {
            self.district_is_family(district, family) && self.can_host_a_wonder_beside(tile, family)
        })
    }

    /// Whether the district on `tile`, one of `family`, is not pillaged. A city
    /// keeps its Encampment's own state apart from the tile's.
    #[inline]
    pub(in crate::game) fn can_host_a_wonder_beside(
        &self,
        tile: &crate::world::Tile,
        family: Name,
    ) -> bool {
        let holder = || tile.owner_city.and_then(|holder| self.cities.get(&holder));
        !tile.pillaged
            && (family != crate::name!("encampment")
                || holder().is_none_or(|city| !city.encampment_pillaged))
    }

    /// Whether a `wonder` begun at `pos` still has the district it needs beside it.
    pub(in crate::game) fn wonder_keeps_its_neighbour(&self, wonder: Name, pos: Pos) -> bool {
        let spec = self.rules.wonders.get_interned(wonder);
        let family = spec.and_then(|spec| spec.adjacent_district);
        family.is_none_or(|family| {
            family == crate::name!("city_center")
                || self.nbrs(pos).into_iter().any(|at| {
                    self.map
                        .get(at)
                        .is_some_and(|tile| self.is_wonder_neighbour(tile, family))
                })
        })
    }

    /// The Canals laid out beside a Panama Canal at `pos`.
    fn canals_laid_out_beside(&self, pos: Pos) -> Vec<Pos> {
        let canal = Some(crate::name!("canal"));
        self.nbrs(pos)
            .into_iter()
            .filter(|at| self.map.tiles[at].wonder_foundation == canal)
            .collect()
    }

    /// The Panama Canal at `pos` stands, and its own Canals with it. One may lie
    /// on the land of another city of the same empire.
    pub(in crate::game) fn open_canals_beside(&mut self, pos: Pos) {
        for site in self.canals_laid_out_beside(pos) {
            let canal = crate::name!("canal");
            let tile = self.map.tiles.get_mut(&site).unwrap();
            tile.wonder_foundation = None;
            let Some(holder) = tile.owner_city else {
                continue;
            };
            tile.district = Some(canal);
            if let Some(city) = self.cities.get_mut(&holder) {
                city.districts.insert(canal, site);
            }
        }
    }

    /// The World Wonder `wonder` is about to be razed with its city or drowned.
    /// The host leaves bare ground and never offers it to anybody again
    /// (docs/FIDELITY.md, "A Wonder razed or drowned").
    pub(in crate::game) fn lose_wonder(&mut self, wonder: Name) {
        if wonder == crate::name!("temple_artemis") {
            self.outlive_the_temple_of_artemis();
        }
        self.lost_wonders.insert(wonder);
    }

    /// Give back the ground of a wonder under way at `pos`.
    pub(in crate::game) fn free_wonder_ground(&mut self, pos: Pos) {
        let begun = self
            .map
            .tiles
            .get_mut(&pos)
            .and_then(|tile| tile.wonder_foundation.take());
        if begun == Some(crate::name!("panama_canal")) {
            for site in self.canals_laid_out_beside(pos) {
                self.map.tiles.get_mut(&site).unwrap().wonder_foundation = None;
            }
        }
    }

    /// `wonder` stands: everybody else who had begun it gets the tile back.
    pub(in crate::game) fn free_ground_of_the_beaten(&mut self, wonder: Name) {
        for pos in self.ground_begun_for(wonder) {
            self.free_wonder_ground(pos);
        }
    }
}

#[cfg(test)]
mod tests;
