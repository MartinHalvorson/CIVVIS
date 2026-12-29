//! A short river from the inland end of a shared bank to the sea.
//! BBM 1.40.1, ApplyMinimalCoastalTiles and AddCoastalRiver in docs/CPL_MAPS.md.

use super::*;
use crate::rules::StartPlacement;
use crate::setup::PREMIER_MAPS;

#[cfg(test)]
mod tests;

/// Only on a new league table. Bias assignment has already put the right
/// civilization on each site. No unit has been placed or seen the map yet.
pub(in crate::game::new_game) fn balance(
    game: &mut Game,
    options: &GameOptions,
    sites: &mut [Pos],
) {
    let teams = options.base_ruleset == BaseRuleset::CplPractice
        && options.players == 8
        && options.teams == PREMIER_TEAMS.map(Some)
        && options.map_topology == MapTopology::Flat
        && options.start_position == StartPosition::Balanced
        && PREMIER_MAPS.contains(&options.map_script.id());
    if !teams && game.duel_trades != Some(DuelTrades::CplFfa) {
        return;
    }
    for seat in 0..sites.len() {
        let placement = game
            .rules
            .civs
            .get(&game.players[seat].civ)
            .and_then(|civ| civ.start_bias.as_ref())
            .and_then(|bias| bias.placement);
        if placement == Some(StartPlacement::IAmSalty) {
            continue;
        }
        let mut site = sites[seat];
        if game.rules.is_water(&game.map.tiles[&site]) {
            continue;
        }
        // A natural wonder can be passable and have fresh water but
        // cannot hold the capital. A narrow isthmus can lack a river bank.
        if !game.terrain_allows_founding(&game.map.tiles[&site])
            || (!game.has_full_opening_water(seat, site)
                && game.city_site_water(seat, site).1
                && river_bank(game, site).is_none())
        {
            let Some(next) = alternative(game, sites, seat) else {
                continue;
            };
            sites[seat] = next;
            site = next;
        }
        if let Some(bank) = river_bank(game, site) {
            game.map.set_river_edge(site, bank, true);
        }
    }
}

/// Keep the assigned coast, continent, terrain and East-West role. Among
/// adjacent legal sites prefer existing fresh water, then more workable
/// land next door. The city-state placement pass sees these final sites.
fn alternative(game: &Game, sites: &[Pos], seat: usize) -> Option<Pos> {
    let site = sites[seat];
    let center = &game.map.tiles[&site];
    let coast = game.city_site_water(seat, site).1;
    game.nbrs(site)
        .into_iter()
        .filter_map(|pos| {
            let tile = &game.map.tiles[&pos];
            if tile.terrain != center.terrain
                || tile.continent != center.continent
                || tile.resource.is_some()
                || tile.improvement.is_some()
                || !game.terrain_allows_founding(tile)
                || game.wdisk(pos, 2).len() != 19
                || sites
                    .iter()
                    .enumerate()
                    .any(|(i, &at)| i != seat && game.wdist(at, pos) < 10)
            {
                return None;
            }
            if game.map_script == MapScript::EastWest
                && game.duel_trades != Some(DuelTrades::CplFfa)
            {
                let west = PREMIER_TEAMS[seat] == game.seed as usize % 2;
                let x = crate::hex::axial_to_offset(pos.0, pos.1).0;
                if !mapgen::in_east_west_band(game.map.width, x, west, seat < 4) {
                    return None;
                }
            }
            let (fresh, coastal) = game.city_site_water(seat, pos);
            if coastal != coast || (!fresh && river_bank(game, pos).is_none()) {
                return None;
            }
            let land = game
                .nbrs(pos)
                .into_iter()
                .filter(|p| {
                    let tile = &game.map.tiles[p];
                    game.rules.is_passable(tile) && !game.rules.is_water(tile)
                })
                .count();
            Some((fresh, land, pos))
        })
        .max()
        .map(|(_, _, pos)| pos)
}

/// A river divides two land plots. Exactly one end must reach water.
/// Try the six banks in BBM order, beginning with the southwest bank.
/// A missing neighbor, an island or a spit can still require a remap.
pub(super) fn river_bank(game: &Game, site: Pos) -> Option<Pos> {
    let map = &game.map;
    let index = map.tiles.index_of(site)?;
    if game.rules.is_water(&map.tiles[&site])
        || game.city_site_water_indexed(site, index, false) != (false, true)
    {
        return None;
    }
    let mut water = [false; 6];
    for (heading, wet) in water.iter_mut().enumerate() {
        let beside = map.step(site, heading)?;
        *wet = game.rules.is_water(&map.tiles[&beside]);
    }
    // hex::DIRS is east, southeast, southwest, west, northwest, northeast.
    let edge = [2, 3, 4, 5, 0, 1]
        .into_iter()
        .find(|&d| !water[d] && water[(d + 5) % 6] != water[(d + 1) % 6])?;
    map.step(site, edge)
}
