//! Rivers: the edges a river runs along, the components they form, and dams.
//!
//! The canonical form of a river edge and the edges at a tile, the
//! connected component a river belongs to and whether it already has a
//! dam, whether a dam has a river available (`dam_has_available_river`),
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

    /// River segments meet at the vertices of their shared hex edges. The
    /// generated map stores only edge masks, so recovering this connected
    /// component is the save-compatible equivalent of Civ VI's named river
    /// identity for one-Dam-per-river placement.
    #[allow(dead_code)]
    pub(in crate::game) fn river_component(&self, origin: (Pos, Pos)) -> BTreeSet<(Pos, Pos)> {
        if !self.map.has_river_edge(origin.0, origin.1) {
            return BTreeSet::new();
        }
        let mut component = BTreeSet::from([origin]);
        let mut frontier = VecDeque::from([origin]);
        while let Some((a, b)) = frontier.pop_front() {
            let b_neighbors = self.nbrs(b);
            for common in self
                .nbrs(a)
                .into_iter()
                .filter(|position| *position != b && b_neighbors.contains(position))
            {
                for next in [
                    Self::canonical_river_edge(a, common),
                    Self::canonical_river_edge(b, common),
                ] {
                    if self.map.has_river_edge(next.0, next.1) && component.insert(next) {
                        frontier.push_back(next);
                    }
                }
            }
        }
        component
    }

    #[allow(dead_code)]
    pub(in crate::game) fn river_component_has_dam(
        &self,
        component: &BTreeSet<(Pos, Pos)>,
    ) -> bool {
        let dam = crate::name!("dam");
        let tile_is_dam = |position: Pos| {
            self.map.get(position).is_some_and(|tile| {
                tile.district
                    .is_some_and(|district| self.district_is_family(district, dam))
                    || tile
                        .district_foundation
                        .as_ref()
                        .is_some_and(|foundation| self.district_is_family(foundation.district, dam))
            })
        };
        // A tile has a river edge in `component` if and only if it is one of
        // the two endpoints of an active river edge in `component`. Checking
        // those endpoints directly avoids scanning every tile on the map.
        component
            .iter()
            .any(|&(a, b)| self.map.has_river_edge(a, b) && (tile_is_dam(a) || tile_is_dam(b)))
    }

    /// A Dam needs two edges belonging to the same river, and that river is
    /// reserved as soon as another Dam foundation is placed anywhere on it.
    pub(in crate::game) fn dam_has_available_river(&self, position: Pos) -> bool {
        let Some(tile) = self.map.get(position) else {
            return false;
        };
        if tile.river_edges.iter().filter(|&&present| present).count() < 2 {
            return false;
        }
        let dam = crate::name!("dam");
        let tile_has_dam = |t: &crate::world::Tile| {
            t.district
                .is_some_and(|district| self.district_is_family(district, dam))
                || t.district_foundation
                    .as_ref()
                    .is_some_and(|foundation| self.district_is_family(foundation.district, dam))
        };
        if tile_has_dam(tile) {
            return false;
        }
        let mut incident = [((0, 0), (0, 0)); 6];
        let mut incident_len = 0usize;
        for neighbor in self.nbrs(position) {
            if self.map.has_river_edge(position, neighbor) {
                incident[incident_len] = Self::canonical_river_edge(position, neighbor);
                incident_len += 1;
            }
        }
        let incident = &incident[..incident_len];
        if incident.len() < 2 {
            return false;
        }
        let pos_has_dam = |pos: Pos| self.map.get(pos).is_some_and(tile_has_dam);
        DAM_RIVER_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            scratch.examined.clear();
            scratch.frontier.clear();
            let mut unexamined = incident.len();
            for &origin in incident {
                if scratch.examined.contains(&origin) {
                    continue;
                }
                if unexamined < 2 {
                    return false;
                }
                if !self.map.has_river_edge(origin.0, origin.1) {
                    scratch.examined.insert(origin);
                    let hits = incident.iter().filter(|&&edge| edge == origin).count();
                    unexamined = unexamined.saturating_sub(hits);
                    continue;
                }
                scratch.examined.insert(origin);
                scratch.frontier.push(origin);
                let mut matching = incident.iter().filter(|&&edge| edge == origin).count();
                let mut has_dam = pos_has_dam(origin.0) || pos_has_dam(origin.1);
                while let Some((a, b)) = scratch.frontier.pop() {
                    if has_dam && unexamined.saturating_sub(matching) < 2 {
                        return false;
                    }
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
                                let hits = incident.iter().filter(|&&edge| edge == next).count();
                                if hits > 0 {
                                    matching += hits;
                                }
                                if !has_dam && (pos_has_dam(next.0) || pos_has_dam(next.1)) {
                                    has_dam = true;
                                }
                                scratch.frontier.push(next);
                            }
                        }
                    }
                }
                if matching >= 2 && !has_dam {
                    return true;
                }
                unexamined = unexamined.saturating_sub(matching);
            }
            false
        })
    }
}
