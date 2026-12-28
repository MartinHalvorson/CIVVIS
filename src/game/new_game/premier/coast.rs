//! A short river from the inland end of a shared bank to the sea.
//! BBM 1.40.1, ApplyMinimalCoastalTiles and AddCoastalRiver in docs/CPL_MAPS.md.

use super::*;
use crate::rules::StartPlacement;
use crate::setup::PREMIER_MAPS;

#[cfg(test)]
mod tests;

/// Only on a new league table. Bias assignment has already put the right
/// civilization on each site. No unit has been placed or seen the map yet.
pub(in crate::game::new_game) fn balance(game: &mut Game, options: &GameOptions, sites: &[Pos]) {
    if options.base_ruleset != BaseRuleset::CplPractice
        || options.players != 8
        || options.teams != PREMIER_TEAMS.map(Some)
        || options.map_topology != MapTopology::Flat
        || options.start_position != StartPosition::Balanced
        || !PREMIER_MAPS.contains(&options.map_script.id())
    {
        return;
    }
    for (seat, &site) in sites.iter().enumerate() {
        let placement = game
            .rules
            .civs
            .get(&game.players[seat].civ)
            .and_then(|civ| civ.start_bias.as_ref())
            .and_then(|bias| bias.placement);
        if placement == Some(StartPlacement::IAmSalty) {
            continue;
        }
        if let Some(bank) = river_bank(game, site) {
            game.map.set_river_edge(site, bank, true);
        }
    }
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
