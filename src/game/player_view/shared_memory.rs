//! What the seats who share their sight remember of the map between them.
//!
//! A suzerain sees what its city-state sees, and team-mates, sharing allies
//! and an emergency's members see each other's sight. Under the fog a tile is
//! as the newest sighting of any of them left it, a later seat's winning a
//! tie. A seat that shares nobody's sight is the one seat here.

use super::*;
use crate::world::{RememberedTile, TileMemory, TileMemoryIter};

pub(super) struct SharedMemory<'a> {
    seats: Vec<(usize, &'a TileMemory)>,
}

impl<'a> SharedMemory<'a> {
    pub(super) fn of(game: &'a Game, viewers: &BTreeSet<usize>) -> Self {
        let memory = |&seat: &usize| (seat, &game.players[seat].remembered_tiles);
        // A city-state remembers nothing, so winning or losing one changes
        // what its suzerain sees and not what the suzerain remembers.
        let kept = |seat: &(usize, &TileMemory)| !seat.1.is_empty();
        Self {
            seats: viewers.iter().map(memory).filter(kept).collect(),
        }
    }

    /// Who remembers, and the state of each memory, for [`Self::writes_since`].
    pub(super) fn epochs(&self) -> Vec<(usize, u64)> {
        let epoch = |&(seat, memory): &(usize, &TileMemory)| (seat, memory.content_epoch());
        self.seats.iter().map(epoch).collect()
    }

    /// Where any memory was written since `epochs`; `None` when that cannot be
    /// told or other seats remembered then.
    pub(super) fn writes_since(&self, epochs: &[(usize, u64)]) -> Option<Vec<Pos>> {
        if epochs.len() != self.seats.len() {
            return None;
        }
        let mut written = Vec::new();
        for (&(seat, memory), &(then, epoch)) in self.seats.iter().zip(epochs) {
            if seat != then {
                return None;
            }
            written.extend(memory.writes_since(epoch)?);
        }
        Some(written)
    }

    /// The newest sighting of `pos`.
    pub(super) fn get(&self, pos: Pos) -> Option<Sighting<'a>> {
        newest(
            self.seats.iter().map(|&(_, seat)| (seat, seat.get(&pos))),
            pos,
        )
    }

    /// The newest sighting of one tile after another, in the map's order.
    pub(super) fn in_order(&self) -> InOrder<'a> {
        InOrder {
            seats: self
                .seats
                .iter()
                .map(|&(_, seat)| (seat, seat.iter().peekable()))
                .collect(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Sighting<'a> {
    pub(super) tile: &'a RememberedTile,
    /// Another seat remembers the tile otherwise. Looking again without
    /// finding a change is no write to a memory, but it can make that seat's
    /// the newest sighting.
    pub(super) disputed: bool,
}

pub(super) struct InOrder<'a> {
    seats: Vec<(&'a TileMemory, std::iter::Peekable<TileMemoryIter<'a>>)>,
}

impl<'a> InOrder<'a> {
    /// Ask for ascending positions.
    pub(super) fn at(&mut self, pos: Pos) -> Option<Sighting<'a>> {
        let found = self.seats.iter_mut().map(|(seat, tiles)| {
            while tiles.next_if(|&(at, _)| *at < pos).is_some() {}
            (
                *seat,
                tiles.next_if(|&(at, _)| *at == pos).map(|(_, tile)| tile),
            )
        });
        newest(found, pos)
    }
}

fn newest<'a>(
    seats: impl Iterator<Item = (&'a TileMemory, Option<&'a RememberedTile>)>,
    pos: Pos,
) -> Option<Sighting<'a>> {
    let mut seats = seats.filter_map(|(seat, tile)| Some((seat, tile?)));
    let (mut holder, mut tile) = seats.next()?;
    let mut disputed = false;
    for (seat, other) in seats {
        disputed |= other.owner != tile.owner || !other.tile.same_contents(&tile.tile);
        if seat.seen_turn(&pos) >= holder.seen_turn(&pos) {
            (holder, tile) = (seat, other);
        }
    }
    Some(Sighting { tile, disputed })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disputed(game: &Game, seat: usize) -> usize {
        let cache = game.query_memo.public_city_rates.borrow();
        let kept = cache.view_tiles.get(seat).and_then(Option::as_ref);
        kept.expect("a seat that shares sight keeps its view's map")
            .disputed
            .len()
    }

    #[cfg(any())]
    fn a_second_look_that_changes_nothing_still_makes_that_seats_memory_the_newest() {
        let mut game = Game::new_full(2, 30, 20, 95_951, 250, 0, false);
        for seat in [0, 1] {
            game.players[seat].team = Some(7);
        }
        assert_eq!(game.visibility_viewers(0), BTreeSet::from([0, 1]));
        game.turn = 3;
        let fogged = |pos: &&Pos| !game.player_can_see(0, **pos);
        let pos = *game.map.tiles.keys().find(fogged).unwrap();
        for (seat, terrain) in [(0, crate::name!("plains")), (1, crate::name!("grassland"))] {
            let mut tile = Tile::new(pos);
            tile.terrain = terrain;
            let memory = RememberedTile {
                tile,
                owner: None,
                seen_turn: 1,
            };
            let player = &mut game.players[seat];
            player.remembered_tiles.remember(pos, memory, 1);
            player.explored.insert(pos);
        }
        let shown = |game: &Game| game.player_decision_view(0).map.tiles[&pos].terrain;
        assert_eq!(shown(&game).as_str(), "grassland");
        assert_eq!(disputed(&game, 0), 1);
        for (seat, turn, newest) in [(0, 2, "plains"), (1, 3, "grassland")] {
            let before = game.players[seat].remembered_tiles.content_epoch();
            game.players[seat].remembered_tiles.mark_seen(pos, turn);
            let after = game.players[seat].remembered_tiles.content_epoch();
            assert_eq!(before, after, "a look is no write");
            assert_eq!(shown(&game).as_str(), newest);
        }
    }

    /// All a view holds but when its seat last looked at each tile: a kept
    /// view may carry last turn's stamps, whoever shares its sight.
    fn all_but_the_stamps(mut view: Game, seat: usize) -> String {
        let memory = &mut view.players[seat].remembered_tiles;
        memory.mark_seen_many(memory.clone().keys().copied(), 0);
        serde_json::to_string(&view).unwrap()
    }

    #[cfg(any())]
    fn a_kept_view_of_shared_sight_is_the_one_a_fresh_board_builds() {
        let mut game = Game::new_full(3, 44, 26, 95_952, 250, 2, false);
        let mut ais: Vec<_> = (0..game.players.len())
            .map(|_| crate::ai::BasicAi::new())
            .collect();
        let (mut views, mut disputes) = (0, 0);
        while game.turn < 70 && !game.is_finished() {
            let seat = game.current;
            crate::ai::Ai::take_turn(&mut ais[seat], &mut game, seat);
            let _ = game.apply(seat, &Action::EndTurn);
            if seat != 0 || game.turn < 20 {
                continue;
            }
            // Team-mates pool their memories; these allies keep their own.
            for (one, other) in [(0, 1), (1, 0)] {
                let alliance = AllianceState {
                    kind: "military".into(),
                    ends: 250,
                    level: 2,
                    points: 0.0,
                };
                game.players[one].alliances.insert(other, alliance);
            }
            // The ally recalls one more fogged tile otherwise, sometimes as the
            // newest to have seen it.
            let own = &game.players[0].remembered_tiles;
            let fogged = |pos: &&Pos| !game.player_can_see(0, **pos);
            let known: Vec<Pos> = own.keys().filter(fogged).copied().collect();
            let pos = known[game.turn as usize * 7 % known.len()];
            let mut memory = *own.get(&pos).unwrap();
            memory.tile.hills = !memory.tile.hills;
            let seen = own.seen_turn(&pos) + game.turn % 2;
            let ally = &mut game.players[1];
            ally.remembered_tiles.remember(pos, memory, seen);
            ally.explored.insert(pos);
            let kept = all_but_the_stamps(game.player_decision_view(0), 0);
            let fresh = all_but_the_stamps(game.clone().player_decision_view(0), 0);
            assert!(kept == fresh, "turn {}", game.turn);
            views += usize::from(game.visibility_viewers(0).len() > 1);
            disputes += disputed(&game, 0);
        }
        assert!(
            views > 40 && disputes > views,
            "{disputes} in {views} views"
        );
    }
}
