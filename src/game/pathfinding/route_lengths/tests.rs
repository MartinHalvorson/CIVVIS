use crate::game::{Game, Pos};
use crate::rng::Rng;

/// A board of three seats with six cities, some at war.
fn board(seed: u64, rng: &mut Rng, change: impl FnOnce(&mut Game, &mut Rng)) -> (Game, Vec<Pos>) {
    let mut game = Game::new_full(3, 36, 22, 9_100 + seed, 250, 2, false);
    change(&mut game, rng);
    let tiles = game.map.tiles.values().as_slice().iter();
    let walks = |tile: &&crate::world::Tile| {
        let terrain = &game.rules.terrains[&tile.terrain];
        !terrain.water && terrain.passable
    };
    let land: Vec<Pos> = tiles.filter(walks).map(|tile| tile.pos).collect();
    for owner in 0..3 {
        for _ in 0..2 {
            let pos = land[rng.randint(0, land.len() as i32 - 1) as usize];
            if game
                .map
                .get(pos)
                .is_some_and(|tile| tile.owner_city.is_none())
            {
                game.found_city_for(owner, pos, None);
            }
        }
    }
    if seed % 3 == 0 {
        game.at_war.insert((0, 1));
    }
    (game, land)
}

/// Four walkers, each with somebody beside it, so that some first steps are
/// taken. They stand on a tile of `first` while there is one.
fn walkers(game: &mut Game, rng: &mut Rng, land: &[Pos], first: &[Pos]) -> Vec<u32> {
    let mut walkers = Vec::new();
    for (at, (kind, owner)) in [
        ("rock_band", 0),
        ("warrior", 0),
        ("settler", 1),
        ("rock_band", 2),
    ]
    .into_iter()
    .enumerate()
    {
        let anywhere = land[rng.randint(0, land.len() as i32 - 1) as usize];
        let pos = first.get(at).copied().unwrap_or(anywhere);
        walkers.push(game.spawn_test_unit(kind, owner, pos));
        if let Some(&beside) = game.map.neighbors(pos).first() {
            game.spawn_test_unit("warrior", (owner + 1) % 3, beside);
        }
    }
    walkers
}

#[derive(Default)]
struct Seen {
    asked: usize,
    far: usize,
    none: usize,
    shut: usize,
    /// Fewer steps than tiles: only a trip through the mountains does that.
    trips: usize,
    /// The unit's next step is the trip.
    at_once: usize,
    /// The road of fewest turns has more steps than the shortest.
    longer: usize,
}

/// The steps to the nearest tile within `range` of `to`, read off the walk.
fn nearest(game: &Game, walked: &super::Walked, to: Pos, range: i32) -> Option<usize> {
    if game.wdist(walked.start, to) <= range {
        return Some(0);
    }
    let tiles = game.map.tiles.values().as_slice().iter();
    tiles
        .zip(&walked.steps)
        .filter(|(tile, &steps)| steps != super::UNREACHED && game.wdist(tile.pos, to) <= range)
        .map(|(_, &steps)| usize::from(steps))
        .min()
}

/// The walk reaches what a search for each tile does, and in no more steps:
/// the search takes the road of fewest turns.
fn compare(game: &Game, walkers: &[u32], seen: &mut Seen, board: &str) {
    let tiles: Vec<_> = game.map.tiles.keys().copied().collect();
    for &uid in walkers {
        let start = game.units[&uid].pos;
        let lengths = game.route_lengths(uid);
        let walked = lengths.walked.as_ref().expect("one walk is enough here");
        for (at, &to) in tiles.iter().enumerate() {
            let searched = game.route_distance(uid, to, 0);
            let fewest = lengths.to(game, to);
            let agree = |fewest: Option<usize>, searched: Option<usize>| {
                fewest.is_some() == searched.is_some() && fewest <= searched
            };
            assert!(
                agree(fewest, searched),
                "{board}, unit {uid} from {start:?} to {to:?}: {fewest:?} {searched:?}"
            );
            // A search that may stop short of its goal looks ahead as well.
            let range = 1 + (at % 3) as i32;
            if at % 4 == 0 {
                let searched = game.route_distance(uid, to, range);
                let fewest = nearest(game, walked, to, range);
                assert!(
                    agree(fewest, searched),
                    "{board}, unit {uid} from {start:?} to {range} from {to:?}: {fewest:?} {searched:?}"
                );
            }
            seen.asked += 1;
            seen.far += usize::from(searched.is_some_and(|steps| steps > 8));
            seen.none += usize::from(searched.is_none());
            seen.shut += usize::from(
                searched.is_none()
                    && game
                        .map
                        .get(to)
                        .is_some_and(|tile| tile.owner_city.is_some()),
            );
            let away = game.wdist(start, to) as usize;
            seen.trips += usize::from(fewest.is_some_and(|steps| steps < away));
            seen.at_once += usize::from(fewest == Some(1) && away > 1);
            seen.longer += usize::from(fewest < searched);
        }
    }
}

/// On boards with water, mountains, borders, wars and units in the way.
#[test]
fn one_walk_measures_what_a_search_for_each_tile_does() {
    let mut rng = Rng::new(20_261_226);
    let mut seen = Seen::default();
    for seed in 0..12u64 {
        let (mut game, land) = board(seed, &mut rng, |_, _| {});
        let walkers = walkers(&mut game, &mut rng, &land, &[]);
        compare(&game, &walkers, &mut seen, &format!("board {seed}"));
    }
    // The boards have something to say.
    assert!(seen.asked > 30_000 && seen.far > 1_000 && seen.none > 1_000 && seen.shut > 20);
    assert_eq!((seen.trips, seen.at_once), (0, 0));
    assert!(
        seen.longer > 100,
        "the quickest road is not always the shortest"
    );
}

#[test]
fn a_walk_without_a_neighbor_table_measures_the_same_steps() {
    let mut rng = Rng::new(20_261_231);
    let (mut game, land) = board(5, &mut rng, |_, _| {});
    let units = walkers(&mut game, &mut rng, &land, &[]);
    let distances = |game: &Game| {
        units
            .iter()
            .map(|&uid| game.route_lengths(uid).walked.unwrap().steps)
            .collect::<Vec<_>>()
    };
    // Changing the topology by hand leaves the old wrapping table in place.
    game.map.topology = crate::world::Topology::Rectangle;
    assert!(game.map.cached_neighbor_indices().is_none());
    let uncached = distances(&game);
    assert!(uncached
        .iter()
        .flatten()
        .any(|&n| (8..super::UNREACHED).contains(&n)));
    game.map = game.map.walled();
    assert!(game.map.cached_neighbor_indices().is_some());
    assert_eq!(distances(&game), uncached);
}

/// The same where a wall of mountains with tunnels in it crosses the map, and
/// a few mountains elsewhere have one too.
#[test]
fn one_walk_goes_through_the_mountains_as_a_search_does() {
    let mut rng = Rng::new(20_261_227);
    let mut seen = Seen::default();
    for seed in 0..12u64 {
        let mut holes = Vec::new();
        let (mut game, land) = board(seed, &mut rng, |game, rng| {
            let wall = |pos: &Pos| pos.1 == 10 || pos.1 == 11;
            for (pos, tile) in &mut game.map.tiles {
                if wall(&pos) {
                    tile.terrain = crate::name!("mountain");
                    (tile.feature, tile.resource, tile.improvement) = (None, None, None);
                    tile.hills = false;
                }
            }
            let tiles = game.map.tiles.values().as_slice().iter();
            let peaks: Vec<Pos> = tiles
                .filter(|tile| tile.terrain == "mountain")
                .map(|tile| tile.pos)
                .collect();
            for _ in 0..7 {
                let hole = peaks[rng.randint(0, peaks.len() as i32 - 1) as usize];
                game.map.tiles.get_mut(&hole).unwrap().improvement =
                    Some(crate::name!("mountain_tunnel"));
                holes.push(hole);
            }
        });
        // Two of the four start beside a tunnel.
        let mut doors: Vec<Pos> = holes.iter().flat_map(|&hole| game.nbrs(hole)).collect();
        doors.retain(|door| land.contains(door) && game.city_at(*door).is_none());
        doors.truncate(2);
        assert!(game.tunnels().is_some());
        let walkers = walkers(&mut game, &mut rng, &land, &doors);
        compare(&game, &walkers, &mut seen, &format!("board {seed}"));
    }
    assert!(seen.asked > 30_000 && seen.far > 1_000 && seen.none > 1_000 && seen.shut > 20);
    assert!(
        seen.trips > 1_000 && seen.at_once > 20,
        "{} {}",
        seen.trips,
        seen.at_once
    );
}
