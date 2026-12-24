//! The land a seat starts on, in the few numbers that say most about who wins.
//!
//! Read before the first turn, from where its first Settler stands, so nothing
//! a seat does can change it. See `fair_deal`, which takes it out of every
//! gene's column.
use civvis::game::Game;
use std::collections::BTreeSet;

/// How many numbers [`of`] gives a seat.
pub(super) const FACTS: usize = 7;
/// Food and Production that make a tile a good one to work.
const GOOD_TILE: f64 = 4.0;
const HOME: i32 = 3;
const REGION: i32 = 5;
const CITY_STATE_REACH: i32 = 14;

/// Every player's starting land, by player id; empty for a player that is not a
/// major or has no Settler. In order: good tiles within five, city-states
/// within fourteen, different luxuries within five, Production within three,
/// woods and rainforest within three, Science, Culture and Faith within three,
/// and the land no other major starts nearer to (shared where two are as near).
pub(super) fn of(game: &Game) -> Vec<Vec<f64>> {
    let settler = |pid: usize| {
        game.units
            .values()
            .find(|unit| unit.owner == pid && unit.kind == "settler")
            .map(|unit| unit.pos)
    };
    let mut land = vec![Vec::new(); game.players.len()];
    let (mut starts, mut states) = (Vec::new(), Vec::new());
    for player in &game.players {
        let start = settler(player.id);
        if player.is_major() {
            starts.extend(start.map(|pos| (player.id, pos)));
        } else if player.is_minor {
            let city = || game.cities.values().find(|city| city.owner == player.id);
            states.extend(start.or_else(|| city().map(|city| city.pos)));
        }
    }
    let ground =
        |tile: &civvis::world::Tile| !game.rules.is_water(tile) && tile.terrain != "mountain";
    let mut room = vec![0.0; starts.len()];
    for tile in game.map.tiles.values().filter(|tile| ground(tile)) {
        let away: Vec<i32> = starts
            .iter()
            .map(|&(_, start)| game.wdist(start, tile.pos))
            .collect();
        let nearest = away.iter().min().copied().unwrap_or(0);
        let sharing = away.iter().filter(|&&far| far == nearest).count() as f64;
        for (mine, _) in room
            .iter_mut()
            .zip(&away)
            .filter(|(_, &far)| far == nearest)
        {
            *mine += 1.0 / sharing;
        }
    }
    for (&(pid, start), room) in starts.iter().zip(room) {
        let (mut good, mut production, mut woods, mut other) = (0.0, 0.0, 0.0, 0.0);
        let mut luxuries = BTreeSet::new();
        for pos in game.map.disk(start, REGION) {
            let Some(tile) = game.map.tiles.get(&pos) else {
                continue;
            };
            let home = game.wdist(start, pos) <= HOME;
            if let Some(resource) = tile.resource {
                if game.rules.resources[resource].class == "luxury" {
                    luxuries.insert(resource);
                }
            }
            if home
                && tile
                    .feature
                    .is_some_and(|on| on == "forest" || on == "jungle")
            {
                woods += 1.0;
            }
            if ground(tile) {
                let yields = game.modeled_tile_yields(pos);
                if yields.food + yields.production >= GOOD_TILE {
                    good += 1.0;
                }
                if home {
                    production += yields.production;
                    other += yields.science + yields.culture + yields.faith;
                }
            }
        }
        let near = states
            .iter()
            .filter(|&&state| game.wdist(start, state) <= CITY_STATE_REACH)
            .count() as f64;
        let facts: [f64; FACTS] = [
            good,
            near,
            luxuries.len() as f64,
            production,
            woods,
            other,
            room,
        ];
        land[pid] = facts.to_vec();
    }
    land
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_major_and_nobody_else_gets_its_land_read() {
        let game = Game::new_full(4, 44, 28, 20_261_224, 250, 3, true);
        let land = of(&game);
        for player in &game.players {
            let read = if player.is_major() { FACTS } else { 0 };
            assert_eq!(land[player.id].len(), read, "player {}", player.id);
        }
        let ground = game
            .map
            .tiles
            .values()
            .filter(|tile| !game.rules.is_water(tile) && tile.terrain != "mountain")
            .count() as f64;
        let shared: f64 = land.iter().filter_map(|facts| facts.last()).sum();
        assert!((shared - ground).abs() < 1e-6, "{shared} of {ground} tiles");
    }
}
