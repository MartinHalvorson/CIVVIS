//! Put a new Wonder on dry ground, on the tile its city misses least.
//!
//! The build menu names a Wonder on the first two legal tiles by coordinate,
//! and nothing downstream compares tiles, so its plot was a matter of the map's
//! axes. In 60 ladder games of 2026-12-22 and four long Single Player games of
//! 2026-12-24 our seats raised 397 Wonders: the tile under them was as good as
//! any other of the city (47th and 49th percentile), and 82 covered a finished
//! improvement, most often a Lumber Mill. 20 stood on coastal lowland, and the
//! sea had destroyed 13 of those by the last turn logged, the Taj Mahal, the
//! Great Library and the Temple of Artemis among them.
//!
//! The Wonder, its city and its turn are as the planner chose them. Only the
//! plot changes, and only before any work has gone into it.

use super::*;

/// A tile must be missed less by this much a turn before the Wonder moves.
#[allow(non_snake_case)]
#[inline(always)]
fn GROUND_MARGIN() -> f64 { crate::ai::knobs::f(769, 1.0) }
/// What the Builder's charge in a standing improvement is worth beside the
/// tile's yields a turn.
#[allow(non_snake_case)]
#[inline(always)]
fn IMPROVEMENT_CHARGE() -> f64 { crate::ai::knobs::f(866, 1.0) }

impl AdvancedAi {
    /// A better plot for a proposed Wonder that has no work in it yet: a dry
    /// one if the proposed one will flood, else the one its city misses least.
    /// `taken` holds the plots this turn's other orders name.
    pub fn wonder_ground_position(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        wonder: Name,
        proposed: Pos,
        taken: &[Pos],
    ) -> Option<Pos> {
        let city = g.cities.get(&cid)?;
        let item = |pos| Item::Wonder { wonder, pos };
        if city.owner != pid
            || !g.host_observed.contains(&proposed)
            || g.item_invested_production(cid, &item(proposed)) > 0.0
            || city
                .queue
                .iter()
                .any(|head| Game::same_item_work(head, &item(proposed)))
            || !g.can_produce(pid, cid, &item(proposed))
        {
            return None;
        }
        let _memo = g.query_memo();
        let barrier = crate::name!("flood_barrier");
        let guarded =
            city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier);
        // A tile the sea has taken already is coast, and nothing more happens
        // to a Wonder on it.
        let floods = |pos: Pos| {
            !guarded
                && g.map.get(pos).is_some_and(|tile| {
                    !tile.submerged && (tile.coastal_lowland > 0 || tile.flooded)
                })
        };
        let builder = crate::name!("builder");
        let now = (
            floods(proposed),
            self.wonder_ground_loss(g, pid, cid, wonder, proposed),
        );
        let best = g
            .wonder_sites(cid, wonder.as_str())
            .into_iter()
            .filter(|pos| {
                *pos != proposed
                    && !taken.contains(pos)
                    && g.host_observed.contains(pos)
                    // A Builder on the tile is about to improve it.
                    && !g.unit_ids_at(*pos).iter().any(|uid| g.units[uid].kind == builder)
                    && g.can_produce(pid, cid, &item(*pos))
            })
            .map(|pos| {
                (
                    floods(pos),
                    self.wonder_ground_loss(g, pid, cid, wonder, pos),
                    pos,
                )
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))?;
        let better = if best.0 == now.0 {
            best.1 <= now.1 - GROUND_MARGIN()
        } else {
            now.0
        };
        better.then_some(best.2)
    }

    /// What the city gives up a turn for a Wonder on `site`: the tile's own
    /// yields, the improvement on it, what the districts beside it lose or
    /// gain, and the edge it has over the other plots for a district the city
    /// still lacks. Gold and Faith count half.
    fn wonder_ground_loss(&self, g: &Game, pid: usize, cid: u32, wonder: Name, site: Pos) -> f64 {
        let Some(tile) = g.map.get(site) else {
            return f64::INFINITY;
        };
        let weigh = |yields: Yields| yields.total() - 0.5 * (yields.gold + yields.faith);
        let improvement = if tile.improvement.is_some() && !tile.pillaged {
            IMPROVEMENT_CHARGE()
        } else {
            0.0
        };

        let mut placed = g.speculative_clone();
        if let Some(tile) = placed.map.tiles.get_mut(&site) {
            tile.wonder = Some(wonder);
            tile.improvement = None;
        }
        // A Theater Square gains beside a Wonder; an Industrial Zone loses the
        // Lumber Mill or the Mine that stood there.
        let beside: f64 = g
            .nbrs(site)
            .into_iter()
            .filter_map(|pos| {
                let tile = g.map.get(pos)?;
                let district = tile
                    .district
                    .or_else(|| tile.district_foundation.as_ref().map(|f| f.district))?;
                (g.cities.get(&tile.owner_city?)?.owner == pid).then(|| {
                    weigh(Self::projected_district_yields(&placed, district, pos))
                        - weigh(Self::projected_district_yields(g, district, pos))
                })
            })
            .sum();

        let city = &g.cities[&cid];
        let plot = g.host_district_plots.get(&cid).map_or(0.0, |menu| {
            menu.iter()
                .filter(|(district, sites)| {
                    let family = g.district_family(**district);
                    sites.contains(&site)
                        && Self::HIGH_GROUND_FAMILIES.contains(&family.as_str())
                        && !g.city_has_district_family(city, family)
                })
                .map(|(district, sites)| {
                    let worth = |pos| weigh(Self::projected_district_yields(g, *district, pos));
                    let elsewhere = sites
                        .iter()
                        .filter(|pos| **pos != site)
                        .map(|pos| worth(*pos))
                        .fold(0.0, f64::max);
                    (worth(site) - elsewhere).max(0.0)
                })
                .fold(0.0, f64::max)
        });
        weigh(g.workable_tile_yields(site)) + improvement + plot - beside
    }
}

#[cfg(test)]
mod tests;
