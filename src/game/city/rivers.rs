//! Rivers: the edges a river runs along, the components they form, and dams.
//!
//! The canonical form of a river edge and the edges at a tile, the
//! two sides a river has to run along, whether a dam has a river available
//! (`dam_has_available_river`) and what a finished one takes away,
//! and the pantheon's river Holy Site check
//! (`pantheon_river_holy_site`). Generating rivers is in
//! `mapgen/rivers.rs`.
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;

type RiverEdgeSet = std::collections::HashSet<
    (Pos, Pos),
    std::hash::BuildHasherDefault<crate::fast_map::FastHasher>,
>;

#[derive(Default)]
struct DamRiverScratch {
    examined: RiverEdgeSet,
    frontier: Vec<(Pos, Pos)>,
}

thread_local! {
    static DAM_RIVER_SCRATCH: std::cell::RefCell<DamRiverScratch> =
        std::cell::RefCell::new(DamRiverScratch::default());
}

impl Game {
    /// What River Goddess pays a district standing where the belief asks.
    ///
    /// ★ One predicate for both halves of the belief: Gathering Storm ships
    /// `RIVER_GODDESS_HOLY_SITE_AMENITIES` and `RIVER_GODDESS_HOLY_SITE_HOUSING`
    /// as two modifiers with the SAME subject requirement set,
    /// `PLOT_HAS_HOLY_SITE_RIVER_REQUIREMENTS` (`REQUIRES_PLOT_HAS_HOLY_SITE`
    /// and `REQUIRES_PLOT_ADJACENT_TO_RIVER`, tested ALL), so the plot test
    /// lives here once and the caller names which yield it is collecting.
    ///
    /// ⚠ `Expansion2_RemoveData.xml` DELETES the base game's
    /// `RIVER_GODDESS_HOLY_SITE_AMENITY` — a different id, +1 Amenity through
    /// `MODIFIER_CITY_DISTRICTS_ADJUST_CITY_AMENITIES_FROM_RELIGION` and no
    /// Housing at all. Reading the base row would underpay the Amenity and
    /// miss the Housing outright.
    pub(in crate::game) fn pantheon_river_holy_site(
        &self,
        district: &str,
        position: Pos,
        effect: &str,
    ) -> f64 {
        // ⚠ River first, and the district family last. This is asked once per
        // district per city on every Housing and Amenity read, and
        // `Name::new` takes a read lock on the global name registry — the
        // plot's own six river edges settle it for almost every caller
        // without interning anything.
        let Some(tile) = self.map.get(position) else {
            return 0.0;
        };
        if !tile.has_river() {
            return 0.0;
        }
        let Some(amount) = tile
            .owner_city
            .and_then(|city_id| self.cities.get(&city_id))
            .map(|city| self.pantheon_effect(city.owner, effect))
            .filter(|amount| *amount != 0.0)
        else {
            return 0.0;
        };
        if !self.district_is_family(Name::new(district), crate::name!("holy_site")) {
            return 0.0;
        }
        amount
    }

    #[inline]
    pub(in crate::game) fn pantheon_river_holy_site_by_family(
        &self,
        family: Name,
        position: Pos,
        effect: Name,
    ) -> f64 {
        if family != crate::name!("holy_site") {
            return 0.0;
        }
        let Some(tile) = self.map.get(position) else {
            return 0.0;
        };
        if !tile.has_river() {
            return 0.0;
        }
        tile.owner_city
            .and_then(|city_id| self.cities.get(&city_id))
            .map(|city| self.pantheon_effect(city.owner, effect))
            .unwrap_or(0.0)
    }

    pub(in crate::game) fn canonical_river_edge(a: Pos, b: Pos) -> (Pos, Pos) {
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    }

    /// A Dam needs two sides on one river, and a floodplain of that river
    /// that no Dam has taken.
    pub(in crate::game) fn dam_has_available_river(&self, position: Pos) -> bool {
        let builder = self.map.get(position).and_then(|tile| self.owner_of(tile));
        self.one_river_runs_along_two_sides(position)
            && self
                .map
                .floodplains_at(position)
                .iter()
                .any(|floodplain| !self.a_dam_has_taken(floodplain, builder))
    }

    /// "Only one may be built along each river's floodplain (whichever player
    /// completes one first)": the first one finished takes the river, and other
    /// players' foundations do not. One of `builder`'s own does
    /// (docs/FIDELITY.md, "a Dam holds its whole river").
    fn a_dam_has_taken(&self, floodplain: &[Pos], builder: Option<usize>) -> bool {
        floodplain
            .iter()
            .filter_map(|position| self.map.get(*position))
            .any(|tile| {
                tile.district.is_some_and(|district| self.is_dam(district))
                    || self.dam_foundation(tile).is_some() && self.owner_of(tile) == builder
            })
    }

    /// The Dam finished on `position` takes its river. Every foundation of
    /// another on that floodplain comes off the map with the work in it.
    pub(in crate::game) fn clear_dams_that_lost_the_river(&mut self, position: Pos) {
        let beside: BTreeSet<Pos> = self
            .map
            .floodplains_at(position)
            .iter()
            .flat_map(|floodplain| floodplain.iter().copied())
            .collect();
        for site in beside {
            let tile = &self.map.tiles[&site];
            let (Some(foundation), Some(city)) = (self.dam_foundation(tile), tile.owner_city)
            else {
                continue;
            };
            // Shared ground may lie on a second river that is still open.
            let rivers = self.map.floodplains_at(site);
            if rivers
                .iter()
                .any(|river| !self.a_dam_has_taken(river, None))
            {
                continue;
            }
            self.map.tiles.get_mut(&site).unwrap().district_foundation = None;
            self.drop_drowned_work(city, site, Some(foundation));
        }
    }

    fn is_dam(&self, district: Name) -> bool {
        self.district_is_family(district, crate::name!("dam"))
    }

    fn dam_foundation(&self, tile: &crate::world::Tile) -> Option<Name> {
        let foundation = tile.district_foundation.as_ref()?.district;
        self.is_dam(foundation).then_some(foundation)
    }

    fn owner_of(&self, tile: &crate::world::Tile) -> Option<usize> {
        self.cities.get(&tile.owner_city?).map(|city| city.owner)
    }

    fn one_river_runs_along_two_sides(&self, position: Pos) -> bool {
        let mut sides = [((0, 0), (0, 0)); 6];
        let mut count = 0usize;
        for neighbor in self.nbrs(position) {
            if self.map.has_river_edge(position, neighbor) {
                sides[count] = Self::canonical_river_edge(position, neighbor);
                count += 1;
            }
        }
        let sides = &sides[..count];
        if sides.len() < 2 {
            return false;
        }
        DAM_RIVER_SCRATCH.with(|cell| {
            let scratch = &mut *cell.borrow_mut();
            scratch.examined.clear();
            for &side in sides {
                scratch.examined.insert(side);
                scratch.frontier.clear();
                scratch.frontier.push(side);
                while let Some((a, b)) = scratch.frontier.pop() {
                    let b_neighbors = self.nbrs(b);
                    for common in self
                        .nbrs(a)
                        .into_iter()
                        .filter(|pos| *pos != b && b_neighbors.contains(pos))
                    {
                        for next in [
                            Self::canonical_river_edge(a, common),
                            Self::canonical_river_edge(b, common),
                        ] {
                            if self.map.has_river_edge(next.0, next.1)
                                && scratch.examined.insert(next)
                            {
                                if sides.contains(&next) {
                                    return true;
                                }
                                scratch.frontier.push(next);
                            }
                        }
                    }
                }
            }
            false
        })
    }
}
