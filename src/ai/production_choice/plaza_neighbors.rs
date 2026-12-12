//! Break Government Plaza site ties by the yields paid to adjoining districts.

use super::*;
use crate::game::adjacency::PlanAssumption;
use crate::rules::Yields;

/// The host menu, any existing foundation and the ordinary production
/// decision all stand. Only a fresh site can move, onto idle ground.
pub(super) fn better_site(
    g: &Game,
    pid: usize,
    cid: u32,
    plaza: Name,
    first: Pos,
    sites: &[Pos],
) -> Option<Pos> {
    let item = |pos| Item::District {
        district: plaza,
        pos,
    };
    if sites.len() < 2
        || g.item_invested_production(cid, &item(first)) > 0.0
        || g.host_district_sites
            .get(&cid)
            .is_some_and(|m| m.contains_key(&plaza))
        || sites.iter().any(|p| {
            g.map.tiles[p]
                .district_foundation
                .as_ref()
                .is_some_and(|f| f.district == plaza)
        })
    {
        return None;
    }
    let offered = g.host_district_plots.get(&cid).and_then(|m| m.get(&plaza));
    if g.host_buildable.contains_key(&cid) && offered.is_none() {
        return None;
    }
    let worked = g.city_citizen_plan(cid).worked_tiles;
    let old = &g.map.tiles[&first];
    let bulldozes = old.improvement.is_some() || old.resource.is_some();
    let occupied = worked.contains(&first) || bulldozes;
    let direct = g.district_site_yields(plaza, first);
    let baseline = gains(g, pid, plaza, first);
    // At Puteoli (20261207T005415Z t71) the first site was a Farm,
    // but districts-price-the-improvement already spared it. On tied
    // Plaza yields that pass takes the lowest site without an improvement
    // or resource. Protect its land and neighbors as well as the first's.
    let fallback = if bulldozes {
        sites
            .iter()
            .copied()
            .filter(|pos| {
                let tile = &g.map.tiles[pos];
                tile.improvement.is_none() && tile.resource.is_none()
            })
            .min()
    } else {
        None
    };
    let ground = g.workable_tile_yields(first).total();
    let (ground, alternate) = match fallback {
        Some(pos) => (
            ground.min(g.workable_tile_yields(pos).total()),
            Some(gains(g, pid, plaza, pos)),
        ),
        None => (ground, None),
    };
    sites
        .iter()
        .copied()
        .filter(|&pos| {
            let tile = &g.map.tiles[&pos];
            pos != first
                && tile.owner_city == Some(cid)
                && tile.district.is_none()
                && tile.district_foundation.is_none()
                && tile.improvement.is_none()
                && tile.resource.is_none()
                && tile.feature.is_none()
                && !tile.flooded
                && !tile.submerged
                && tile.coastal_lowland == 0
                && !worked.contains(&pos)
                && offered.is_none_or(|menu| menu.contains(&pos))
                && g.workable_tile_yields(pos).total() <= ground
                && g.district_site_yields(plaza, pos) == direct
        })
        .filter_map(|pos| {
            let pay = gains(g, pid, plaza, pos);
            // Preserve each kind of output. A larger Gold total must not
            // take a point of Science away from a Campus, for instance.
            let preserves = |before: Yields| {
                pay.food >= before.food
                    && pay.production >= before.production
                    && pay.gold >= before.gold
                    && pay.science >= before.science
                    && pay.culture >= before.culture
                    && pay.faith >= before.faith
            };
            let improves = preserves(baseline)
                && alternate.is_none_or(preserves)
                && (occupied || pay != baseline);
            (improves && g.can_produce(pid, cid, &item(pos))).then_some((pay.total(), pos))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, pos)| pos)
}

/// Measure the change at each of our actual or committed neighbors with
/// the same adjacency calculator as the city. This includes the separate
/// district pair, the Plaza bonus, Seowon's penalty and adjacency cards.
fn gains(g: &Game, pid: usize, plaza: Name, pos: Pos) -> Yields {
    let plan = PlanAssumption {
        city_center: None,
        foundations: true,
    };
    let mut placed = g.map.tiles[&pos];
    placed.district = Some(plaza);
    placed.improvement = None;
    placed.pillaged = false;
    if g.players[pid].civ != "Vietnam" || !g.rules.districts[plaza].specialty {
        placed.feature = None;
    }
    let mut gain = Yields::default();
    for at in g.nbrs(pos) {
        let Some(tile) = g.map.get(at) else { continue };
        let Some(district) = tile
            .district
            .or_else(|| tile.district_foundation.as_ref().map(|f| f.district))
        else {
            continue;
        };
        if tile.pillaged
            || tile
                .owner_city
                .and_then(|id| g.cities.get(&id))
                .is_none_or(|city| city.owner != pid)
            || g.rules.districts[district].adjacency.is_empty()
        {
            continue;
        }
        let family = g.district_family(district);
        let mut neighbors = [None; 6];
        let mut slot = None;
        for (index, near) in g.nbrs(at).into_iter().enumerate() {
            neighbors[index] = g.map.get(near);
            if near == pos {
                slot = Some(index);
            }
        }
        let Some(slot) = slot else { continue };
        let read = |ring: &[Option<&crate::world::Tile>; 6]| {
            g.district_adjacency_with_neighbors(district, at, Some(&plan), None, family, ring, None)
        };
        gain.add_scaled(read(&neighbors), -1.0);
        neighbors[slot] = Some(&placed);
        gain.add(read(&neighbors));
    }
    gain
}

#[cfg(test)]
mod tests;
