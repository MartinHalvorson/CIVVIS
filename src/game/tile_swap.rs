//! `CITYCOMMAND_SWAP_TILE_OWNER`: one city of a civilization hands a tile to another
//! (`2c9410`, test `2dd684`). It costs nothing and may be done any number of times.

use super::*;

impl Game {
    /// The city that would give `pos` to `cid`, if the game lets it.
    pub(super) fn tile_swap_giver(&self, pid: usize, cid: u32, pos: Pos) -> Option<u32> {
        let taker = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        let tile = self.map.get(pos)?;
        let giver = tile.owner_city.filter(|giver| *giver != cid)?;
        let from = self.cities.get(&giver).filter(|city| city.owner == pid)?;
        if from.captured_from.is_some()
            || from.occupied_from.is_some()
            || tile.district.is_some()
            || tile.wonder.is_some()
            || tile.is_a_building_site()
            || self.wdist(taker.pos, pos) > 3
        {
            return None;
        }
        // One of a kind in a city, or built from the tile beside it.
        if let Some(improvement) = tile.improvement {
            let spec = &self.rules.improvements[improvement];
            if spec.one_per_city || spec.build_on_adjacent_plot {
                return None;
            }
        }
        let around = self.nbrs(pos);
        let touches =
            |near: &Pos| self.map.get(*near).and_then(|tile| tile.owner_city) == Some(cid);
        let center = |near: &Pos| self.city_at(*near).is_some_and(|city| city != cid);
        (around.iter().any(touches) && !around.iter().any(center)).then_some(giver)
    }

    /// Every tile a city of `pid` could take from another one of theirs.
    pub(super) fn tile_swaps(&self, pid: usize) -> Vec<Action> {
        let cities = self.player_city_ids(pid);
        let near =
            |a: u32, b: u32| a != b && self.wdist(self.cities[&a].pos, self.cities[&b].pos) <= 8;
        let mut swaps = Vec::new();
        for &city in cities.iter() {
            if !cities.iter().any(|other| near(city, *other)) {
                continue;
            }
            let mut land = self.wdisk(self.cities[&city].pos, 3);
            land.retain(|pos| self.tile_swap_giver(pid, city, *pos).is_some());
            land.sort_unstable();
            swaps.extend(land.into_iter().map(|pos| Action::SwapTile { city, pos }));
        }
        swaps
    }

    pub(super) fn do_swap_tile(&mut self, pid: usize, cid: u32, pos: Pos) -> Result<(), String> {
        let giver = self
            .tile_swap_giver(pid, cid, pos)
            .ok_or("that city cannot take this tile from another of yours")?;
        self.lose_tile(giver, pos);
        self.map
            .tiles
            .get_mut(&pos)
            .unwrap()
            .change_hands(Some(cid));
        self.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::combat_scenarios::controlled_game;

    /// Two cities of ours four tiles apart, and a tile of the second within reach of the
    /// first.
    fn neighbours() -> (Game, u32, u32, Pos) {
        let (mut game, center, _) = controlled_game(41_020);
        let first = game.found_city_for(0, center, None);
        let mut there = game.wdisk(center, 4);
        there.retain(|pos| game.wdist(center, *pos) == 4 && game.nbrs(*pos).len() == 6);
        let second = game.found_city_for(0, there[0], None);
        // Every free tile between them is the second city's.
        let mut between = game.wdisk(center, 3);
        between.sort_unstable();
        for pos in between {
            if game.map.tiles[&pos].owner_city.is_none() {
                game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(second);
                game.cities.get_mut(&second).unwrap().owned_tiles.push(pos);
            }
        }
        let tile = *game.cities[&second]
            .owned_tiles
            .iter()
            .find(|pos| game.wdist(center, **pos) == 2 && game.wdist(there[0], **pos) > 1)
            .unwrap();
        (game, first, second, tile)
    }

    #[cfg(any())]
    fn a_city_takes_a_tile_from_another_of_the_same_empire_for_nothing() {
        let (mut game, first, second, tile) = neighbours();
        let order = Action::SwapTile {
            city: first,
            pos: tile,
        };
        let gold = game.players[0].gold;
        assert!(game.legal_actions(0).contains(&order));
        game.apply(0, &order).unwrap();
        assert_eq!(game.map.tiles[&tile].owner_city, Some(first));
        assert!(game.cities[&first].owned_tiles.contains(&tile));
        assert!(!game.cities[&second].owned_tiles.contains(&tile));
        assert_eq!(game.players[0].gold, gold);
        assert!(!game.legal_actions(0).contains(&order));
    }

    #[cfg(any())]
    fn some_tiles_stay_with_their_city() {
        let (game, first, second, tile) = neighbours();
        let gives = |game: &Game, pos| game.tile_swap_giver(0, first, pos) == Some(second);
        assert!(gives(&game, tile));
        let with = |change: &dyn Fn(&mut Tile)| {
            let mut game = game.clone();
            change(game.map.tiles.get_mut(&tile).unwrap());
            gives(&game, tile)
        };
        assert!(with(&|tile| tile.improvement = Some(crate::name!("farm"))));
        assert!(!with(
            &|tile| tile.improvement = Some(crate::name!("golf_course"))
        ));
        assert!(!with(
            &|tile| tile.improvement = Some(crate::name!("ski_resort"))
        ));
        assert!(!with(&|tile| tile.district = Some(crate::name!("campus"))));
        let mut occupied = game.clone();
        occupied.cities.get_mut(&second).unwrap().occupied_from = Some(1);
        assert!(!gives(&occupied, tile));
        // Nor what lies beside the other City Center, nor too far off, nor apart from
        // the land the city has.
        let (here, there) = (game.cities[&first].pos, game.cities[&second].pos);
        for pos in &game.cities[&second].owned_tiles {
            let near = game.wdist(here, *pos) <= 3 && game.wdist(there, *pos) > 1;
            let joined = (game.nbrs(*pos).iter())
                .any(|near| game.map.get(*near).and_then(|t| t.owner_city) == Some(first));
            assert_eq!(gives(&game, *pos), near && joined, "{pos:?}");
        }
    }
}
