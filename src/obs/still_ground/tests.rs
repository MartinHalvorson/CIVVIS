//! A frame that keeps marks against one that describes every tile.

use super::*;
use crate::game::GameOptions;
use crate::setup::{MapSize, MapTopology};

/// The marks of a frame for a page that holds `held`.
fn frame(game: &Game, held: Option<Vec<u64>>) -> Vec<u64> {
    let view = || observation_spectator(game, 0);
    let (_, marked) = with_whole_map_as_text(held, Vec::new(), true, view);
    marked.expect("a frame marks its tiles").marks
}

/// How many marks the next frame of `game` has without describing a tile.
fn known(game: &Game) -> usize {
    let revealed = revealed_resources(game, 0, true);
    let still = StillGround::read(game, &revealed, &BTreeMap::new(), &BTreeMap::new());
    let tiles = game.map.tiles.len();
    let count = (0..tiles).filter(|at| still.mark(*at).is_some()).count();
    // Reading takes the frame before: put one back.
    frame(game, None);
    count
}

fn world() -> Game {
    let map_topology = MapTopology::Planet;
    let (width, height) = MapSize::for_players(3).dimensions(map_topology);
    let seed = crate::rng::fixture_seed("STILLGROUND", 77_041);
    let mut game = Game::new_with(GameOptions {
        map_topology,
        ..GameOptions::new(3, width, height, seed, 120, 0)
    });
    game.units.clear();
    game
}

/// Land nobody owns, with none of anybody's beside it, away from `not`.
fn open_land(game: &Game, not: &[Pos]) -> Pos {
    let free = |pos: &Pos| game.map.tiles[pos].owner_city.is_none();
    *game
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            !game.rules.is_water(tile)
                && tile.terrain != "mountain"
                && free(pos)
                && game.nbrs(**pos).iter().all(free)
                && not.iter().all(|other| game.wdist(**pos, *other) > 4)
        })
        .expect("open land")
        .0
}

#[cfg(any())]
fn a_frame_that_keeps_marks_marks_as_one_that_describes_every_tile() {
    let mut game = world();
    let home = open_land(&game, &[]);
    let city = game.place_city(0, home, None);
    let spot = open_land(&game, &[home]);
    let beside = game.nbrs(spot)[0];
    let other = open_land(&game, &[home, spot]);
    type Change = Box<dyn Fn(&mut Game)>;
    let on = |pos: Pos, change: fn(&mut Tile)| -> Change {
        Box::new(move |game: &mut Game| change(game.map.tiles.get_mut(&pos).unwrap()))
    };
    let changes: Vec<(&str, Change)> = vec![
        ("nothing", Box::new(|_| {})),
        ("a road", on(spot, |tile| tile.road = 1)),
        (
            "a neighbour's Woods",
            on(beside, |tile| tile.feature = Some(crate::name!("forest"))),
        ),
        (
            "a camp",
            on(spot, |tile| {
                tile.improvement = Some(crate::name!("barbarian_camp"))
            }),
        ),
        (
            "a pillaged neighbour",
            on(beside, |tile| tile.pillaged = true),
        ),
        ("fallout", on(other, |tile| tile.fallout_until = 3)),
        ("the fallout's end", Box::new(|game| game.turn = 3)),
        (
            "a Natural Wonder",
            on(other, |tile| {
                tile.feature = Some(crate::name!("eye_of_the_sahara"))
            }),
        ),
        ("the Atomic Era", Box::new(|game| game.world_era = 6)),
        (
            "Iron nobody sees",
            on(spot, |tile| tile.resource = Some(crate::name!("iron"))),
        ),
        (
            "Iron",
            Box::new(|game| {
                game.players[1].techs.insert(crate::name!("bronze_working"));
            }),
        ),
        (
            "a second city",
            Box::new(move |game| {
                game.place_city(1, spot, None);
            }),
        ),
        (
            "a planned district",
            Box::new(move |game| {
                let item = Item::District {
                    district: crate::name!("campus"),
                    pos: other,
                };
                game.cities.get_mut(&city).unwrap().queue.push(item);
            }),
        ),
        (
            "no planned district",
            Box::new(move |game| {
                game.cities.get_mut(&city).unwrap().queue.clear();
            }),
        ),
        (
            "the city taken",
            Box::new(move |game| {
                game.cities.get_mut(&city).unwrap().owner = 2;
            }),
        ),
    ];
    let mut held = frame(&game, None);
    assert!(known(&game) > game.map.tiles.len() / 2);
    let mut moved = 0;
    for (what, change) in changes {
        change(&mut game);
        let kept = frame(&game, Some(held.clone()));
        LAST.take();
        assert_eq!(kept, frame(&game, None), "after {what}");
        moved += usize::from(kept != held);
        held = kept;
    }
    assert!(moved >= 11, "{moved} changes showed");
}

#[cfg(any())]
fn marks_are_kept_only_from_a_frame_of_the_same_world() {
    let mut game = world();
    let all = game.map.tiles.len();
    frame(&game, None);
    assert_eq!(known(&game), all);
    // Another game, and then this one again.
    let mut other = world();
    other
        .map
        .tiles
        .get_mut(&open_land(&game, &[]))
        .unwrap()
        .road = 3;
    assert_eq!(known(&other), 0);
    assert_eq!(known(&game), 0);
    assert_eq!(known(&game), all);
    // A tile opened for writing, and those around it, are described again.
    let spot = open_land(&game, &[]);
    game.map.tiles.get_mut(&spot).unwrap();
    assert_eq!(known(&game), all - 1 - game.nbrs(spot).len());
    // So is every tile once the whole map was opened.
    for tile in game.map.tiles.values_mut() {
        tile.road = 0;
    }
    assert_eq!(known(&game), 0);
    // Rules of its own are other rules.
    let rules = (*game.rules).clone();
    game.rules = Arc::new(rules);
    assert_eq!(known(&game), 0);
}
