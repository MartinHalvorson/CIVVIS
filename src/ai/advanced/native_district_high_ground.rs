//! Keep new native districts off flood-prone plots when a dry, observed site
//! about as good is on the host's placement menu.
//!
//! A coastal lowland floods and then sinks as the climate warms. The district
//! on it stops working when it floods, the host offers no repair, and a few
//! turns later the district and its buildings are gone. In four long Single
//! Player games of 2026-12-24 the engine's three seats put 25 of 629 districts
//! on lowland, 22 of them with a dry site on the same menu; 20 flooded or sank
//! from turn 90 on, eight Campuses among them. In 60 ladder games of
//! 2026-12-22 it was 43 of 1,169 (33 with a dry site), and 25 went under.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

/// Adjacency a dry site may give up. A sunken district loses its adjacency,
/// its buildings and the Production paid for them, so a point or two of
/// adjacency until then does not pay for it.
const DRY_GROUND_SLACK: f64 = 2.0;

impl AdvancedAi {
    /// The land districts whose plot matters only for yields. An Encampment's
    /// plot is a matter of defence, a Neighborhood's and a Preserve's of
    /// appeal, an Aqueduct, Dam or Canal has few plots to choose from, and a
    /// Spaceport has its own rule.
    pub const HIGH_GROUND_FAMILIES: [&'static str; 9] = [
        "campus",
        "holy_site",
        "theater_square",
        "industrial_zone",
        "commercial_hub",
        "entertainment_complex",
        "aerodrome",
        "government_plaza",
        "diplomatic_quarter",
    ];

    /// A dry site for a proposed, unbuilt district on coastal lowland: the
    /// best on this city's menu that gives up no more than `DRY_GROUND_SLACK`.
    /// Keep the type and city, any placed foundation, all paid work, and all
    /// active flood protection. `campus-above-the-sea` has moved a Science
    /// seat's Campus before this is asked.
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
        if !Self::HIGH_GROUND_FAMILIES.contains(&family.as_str()) {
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

        let floor = Self::placed_district_worth(g, cid, district, proposed) - DRY_GROUND_SLACK;
        let ground = |pos| g.workable_tile_yields(pos).total();
        menu.iter()
            .copied()
            .filter(|pos| {
                g.host_observed.contains(pos)
                    && g.map.get(*pos).is_some_and(|site| {
                        site.coastal_lowland == 0 && !site.flooded && !site.submerged
                    })
                    && !BasicAi::exposed_to_eruption(g, *pos)
                    && g.can_produce(pid, cid, &item(*pos))
            })
            .map(|pos| (pos, Self::placed_district_worth(g, cid, district, pos)))
            .filter(|(_, worth)| *worth >= floor)
            // Equal sites: the one that covers the poorer ground.
            .max_by(|a, b| {
                a.1.chip_cmp(&b.1)
                    .then_with(|| ground(b.0).chip_cmp(&ground(a.0)))
                    .then(a.0.cmp(&b.0))
            })
            .map(|(pos, _)| pos)
    }
}

#[cfg(test)]
mod tests;
