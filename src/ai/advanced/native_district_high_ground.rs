//! Keep new native specialty districts off flood-prone plots when an equally
//! productive, observed site is on the host's placement menu.

use super::*;
use crate::rules::Yields;

fn keeps_every_yield(site: Yields, old: Yields) -> bool {
    site.food >= old.food
        && site.production >= old.production
        && site.gold >= old.gold
        && site.science >= old.science
        && site.culture >= old.culture
        && site.faith >= old.faith
}

impl AdvancedAi {
    /// The proposed unbuilt Holy Site, Theater Square or Industrial Zone
    /// has a better or equally productive dry site. Keep the type and city,
    /// any placed foundation, all paid work, and all active flood protection.
    /// Campuses and Spaceports retain their separately controlled rules.
    pub fn native_district_high_ground_position(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        proposed: Pos,
    ) -> Option<Pos> {
        let tile = g.map.get(proposed)?;
        if tile.coastal_lowland == 0 || !g.host_observed.contains(&proposed) {
            return None;
        }
        let family = g.district_family(district);
        if !matches!(
            family.as_str(),
            "holy_site" | "theater_square" | "industrial_zone"
        ) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        let barrier = crate::name!("flood_barrier");
        if city.owner != pid
            || g.civ_district_variant(pid, family.as_str()) != district
            || city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier)
            || g.city_has_district_family(city, family)
            || city.queue.iter().any(|item| {
                matches!(item, Item::District { district, .. }
                    if g.district_family(*district) == family)
            })
            || city.owned_tiles.iter().any(|pos| {
                g.map.get(*pos).is_some_and(|site| {
                    site.district
                        .or_else(|| site.district_foundation.as_ref().map(|f| f.district))
                        .is_some_and(|placed| g.district_family(placed) == family)
                })
            })
        {
            return None;
        }

        // A reconstructed legal plot is not sufficient here: both sites
        // must have been offered on this particular city's native menu.
        let menu = g.host_district_plots.get(&cid)?.get(&district)?;
        let item = |pos| Item::District { district, pos };
        if !menu.contains(&proposed)
            || !g.can_produce(pid, cid, &item(proposed))
            || g.item_invested_production(cid, &item(proposed)) > 0.0
        {
            return None;
        }

        // The bridge consults the fresh observed board, where the optional
        // Indonesia site planner has not run. Price its normal special
        // adjacency without modifying that board.
        let nusantara =
            (self.nusantara_reads_the_coast && g.players[pid].civ == "Indonesia").then(|| {
                let mut board = g.clone();
                self.seat_nusantara_site_planner(&mut board, pid);
                board
            });
        let price = |pos| match &nusantara {
            Some(board) => board.district_site_yields(district, pos),
            None => g.district_yields(district, pos),
        };
        let previous = price(proposed);
        menu.iter()
            .copied()
            .filter(|pos| {
                g.host_observed.contains(pos)
                    && g.map.get(*pos).is_some_and(|site| {
                        site.coastal_lowland == 0 && !site.flooded && !site.submerged
                    })
                    && g.can_produce(pid, cid, &item(*pos))
            })
            .filter_map(|pos| {
                let yields = price(pos);
                keeps_every_yield(yields, previous).then_some((pos, yields.total()))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(pos, _)| pos)
    }
}

#[cfg(test)]
mod tests;
