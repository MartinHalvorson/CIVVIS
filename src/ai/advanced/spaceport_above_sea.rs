//! A new native Spaceport need not occupy a coastal lowland when another
//! legal site exists. In the resumed 171007Z Science win, the original pad
//! was built on known one-metre lowland despite four other native offers.
//! Its tile flooded at t176 and was submerged at t191. This opt-in changes
//! only a proposed fresh site's position; it makes no saved-turn claim.
//! The modeled production chooser can also reject a lowland only while
//! the same city still has an unprotected new pad and an offered dry site.

use super::*;

impl AdvancedAi {
    /// The simulator's production policy, not a placement restriction. A
    /// legal pad on lowland still beats no pad, and one already paid for
    /// is a commitment. Live Firaxis keeps its existing separate opt-in.
    pub(super) fn modeled_spaceport_avoids_lowland(
        g: &Game,
        pid: usize,
        cid: u32,
        proposed: Pos,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let pad = crate::name!("spaceport");
        let barrier = crate::name!("flood_barrier");
        if !g.host_observed.is_empty()
            || !g.victory_conditions.science
            || city.owner != pid
            || city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier)
            || !g
                .map
                .get(proposed)
                .is_some_and(|tile| tile.coastal_lowland > 0)
            || Self::city_has_spaceport_commitment(g, cid)
            || g.item_invested_production(
                cid,
                &Item::District {
                    district: pad,
                    pos: proposed,
                },
            ) > 0.0
        {
            return false;
        }
        g.district_sites(cid, pad).into_iter().any(|pos| {
            g.map
                .get(pos)
                .is_some_and(|tile| tile.coastal_lowland == 0 && !tile.flooded && !tile.submerged)
                && g.can_produce(pid, cid, &Item::District { district: pad, pos })
        })
    }

    pub fn native_spaceport_above_sea_position(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        proposed: Pos,
    ) -> Option<Pos> {
        if !self.spaceport_above_the_sea {
            return None;
        }
        let city = g.cities.get(&cid)?;
        let pad = crate::name!("spaceport");
        if city.owner != pid
            || Self::city_has_spaceport_commitment(g, cid)
            || (city.buildings.contains(&crate::name!("flood_barrier"))
                && !city
                    .pillaged_buildings
                    .contains(&crate::name!("flood_barrier")))
            || g.map.get(proposed)?.coastal_lowland == 0
            || !g.can_produce(
                pid,
                cid,
                &Item::District {
                    district: pad,
                    pos: proposed,
                },
            )
        {
            return None;
        }
        // The host-constrained production menu supplies legality. Keep the
        // existing positional tie-break among safe sites, never invent a plot
        // or switch the producing city. No safe offer releases the override.
        g.producible_items(pid, cid)
            .into_iter()
            .filter_map(|item| match item {
                Item::District { district, pos } if g.district_family(district) == pad => g
                    .map
                    .get(pos)
                    .filter(|tile| tile.coastal_lowland == 0 && !tile.flooded && !tile.submerged)
                    .map(|_| pos),
                _ => None,
            })
            .min()
    }
}

#[cfg(test)]
mod tests;
