//! Where a new Rock Band could play.

use super::*;

/// The tiles a new band could play: the host's highlights for our bands,
/// else the wonders and Theater Squares of open rivals we have seen.
pub(super) fn band_stages(g: &Game, pid: usize) -> BTreeSet<Pos> {
    let highlighted: BTreeSet<Pos> = g
        .units
        .values()
        .filter(|unit| unit.owner == pid && unit.kind == "rock_band")
        .filter_map(|unit| g.host_unit_facts.get(&unit.id))
        .filter_map(|facts| facts.concert_plots.as_ref())
        .flatten()
        .copied()
        .collect();
    if !highlighted.is_empty() {
        return highlighted;
    }
    g.map
        .tiles
        .iter()
        .filter(|(_, tile)| {
            tile.wonder.is_some()
                || tile
                    .district
                    .is_some_and(|district| g.district_family(district) == "theater_square")
        })
        .filter(|(pos, tile)| {
            let Some(city) = tile.owner_city.and_then(|cid| g.cities.get(&cid)) else {
                return false;
            };
            let owner = &g.players[city.owner];
            city.owner != pid
                && owner.alive
                && !owner.is_minor
                && !owner.is_barbarian
                && g.has_met(pid, city.owner)
                && g.players[pid].explored.contains(pos)
                && !g.is_at_war(pid, city.owner)
                && !g.bars_foreign_rock_bands(city.owner, pid)
        })
        .map(|(pos, _)| *pos)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::HostUnitFacts;
    use crate::name;
    use std::sync::Arc;

    /// Our two cities and, in the east, rival 1's wonder.
    fn board() -> (Game, Pos) {
        let mut game = Game::new_full(2, 40, 16, 472_501, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.owner_city = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
        }
        game.found_city_for(0, (3, 6), None);
        game.found_city_for(0, (20, 6), None);
        let host = game.found_city_for(1, (28, 6), None);
        let wonder = (26, 6);
        let tile = game.map.tiles.get_mut(&wonder).unwrap();
        tile.owner_city = Some(host);
        tile.wonder = Some(name!("pyramids"));
        game.players[0]
            .explored
            .extend(game.map.tiles.keys().copied());
        game.record_contact(0, 1);
        (game, wonder)
    }

    #[cfg(any())]
    fn the_host_highlights_outrank_the_seen_wonders() {
        let (mut game, wonder) = board();
        assert_eq!(band_stages(&game, 0), BTreeSet::from([wonder]));
        // A band of ours whose highlights hold one plot, west of the capital.
        let band = game.spawn_test_unit("rock_band", 0, (5, 6));
        Arc::make_mut(&mut game.host_unit_facts).insert(
            band,
            HostUnitFacts {
                concert_plots: Some(BTreeSet::from([(1, 6)])),
                ..Default::default()
            },
        );
        assert_eq!(band_stages(&game, 0), BTreeSet::from([(1, 6)]));
    }

    #[cfg(any())]
    fn a_closed_rival_offers_no_stage() {
        let (mut game, _) = board();
        game.players[1].policies.insert(name!("music_censorship"));
        assert!(band_stages(&game, 0).is_empty());
    }
}
