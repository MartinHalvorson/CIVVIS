//! Keep a Campus out of the first ring of a volcano when a comparable site exists.

use super::*;

impl BasicAi {
    pub(super) fn exposed_to_eruption(g: &Game, pos: Pos) -> bool {
        g.nbrs(pos).into_iter().any(|p| {
            g.host_observed.contains(&p)
                && g.map.get(p).is_some_and(|tile| g.rules.is_volcano(tile))
        })
    }

    /// In 030430Z Uruk and Kish built Campuses on opposite sides of the
    /// same volcano. Both Universities needed repairs on turns 117 and 124.
    /// Use only the visible feature and the offered sites. The simulator's
    /// seed cannot tell us which volcano is active in a host game.
    pub(super) fn sheltered_campus_site(
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        best: Pos,
        sites: Option<&[Pos]>,
    ) -> Pos {
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !g.volcanoes_erupt()
            || !g.host_observed.contains(&best)
            || !Self::exposed_to_eruption(g, best)
            || g.item_invested_production(
                cid,
                &Item::District {
                    district,
                    pos: best,
                },
            ) > 0.0
        {
            return best;
        }
        // The production scorer visits many sites. Enumerate alternatives
        // there only when the candidate actually borders a visible volcano.
        let legal;
        let sites = match sites {
            Some(sites) => sites,
            None => {
                legal = g.district_sites(cid, district);
                &legal
            }
        };
        let offers = g.host_district_plots.get(&cid);
        let top = g.district_yields(district, best).science;
        let worked = |pos| {
            g.observed_city_worked_tiles
                .values()
                .any(|tiles| tiles.contains(&pos))
        };
        let better_ground = |pos| {
            let yields = g.workable_tile_yields(pos);
            yields.production + yields.food
        };
        let current = better_ground(best);
        let clears_bonus = g
            .map
            .get(best)
            .and_then(|tile| tile.resource)
            .is_some_and(|resource| g.rules.resources[resource].class == "bonus");
        let mut pick = None;
        for &pos in sites {
            if pos == best
                || !g.host_observed.contains(&pos)
                || Self::exposed_to_eruption(g, pos)
                || offers.is_some_and(|menu| {
                    menu.values()
                        .any(|plots| plots.len() == 1 && plots.contains(&pos))
                })
                || g.map.get(pos).is_none_or(|tile| {
                    tile.improvement.is_some()
                        // A Campus already clearing a bonus (Uruk's Wheat)
                        // may trade it for a less productive one (Maize).
                        || tile.resource.is_some_and(|resource|{
                            !clears_bonus || g.rules.resources[resource].class != "bonus"
                        })
                        || tile.coastal_lowland != 0
                        || tile.is_a_building_site()
                })
            {
                continue;
            }
            let science = g.district_yields(district, pos).science;
            // Never give up the adjacency threshold for Rationalism, 4 as shipped.
            // Trading one point also has to leave productive ground free.
            let high = g.rules.abilities.requires_campus_has_high_adjacency;
            if science + 1.0 < top || (science < high && top >= high) {
                continue;
            }
            let ground = better_ground(pos);
            if ground > current
                || (worked(pos) && !worked(best))
                || (science < top && ground == current && !worked(best))
            {
                continue;
            }
            let candidate = (science, -ground, pos);
            if pick.is_none_or(|other| candidate > other) {
                pick = Some(candidate);
            }
        }
        pick.map_or(best, |(_, _, pos)| pos)
    }
}

#[cfg(test)]
mod tests;
