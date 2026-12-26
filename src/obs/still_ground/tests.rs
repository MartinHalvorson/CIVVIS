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

#[test]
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

#[test]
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
    game.edit_rules();
    assert_eq!(known(&game), 0);
}

/// What a city and its owner bring changes how tiles read that nobody wrote on,
/// and only theirs are described again.
#[test]
fn an_owned_tile_is_described_again_only_when_its_city_brings_something_else() {
    let mut game = world();
    let home = open_land(&game, &[]);
    let far = open_land(&game, &[home]);
    let farther = open_land(&game, &[home, far]);
    let city = game.place_city(1, home, None);
    let other = game.place_city(1, far, None);
    game.place_city(2, farther, None);
    let plots = game.nbrs(home);
    let lay = |game: &mut Game, at: usize, change: fn(&mut Tile)| {
        let tile = game.map.tiles.get_mut(&plots[at]).unwrap();
        (tile.terrain, tile.hills, tile.feature) = (crate::name!("grassland"), false, None);
        (tile.resource, tile.improvement) = (None, None);
        change(tile);
    };
    lay(&mut game, 0, |tile| {
        tile.feature = Some(crate::name!("forest"))
    });
    lay(&mut game, 1, |tile| {
        tile.hills = true;
        tile.improvement = Some(crate::name!("mine"));
    });
    lay(&mut game, 2, |tile| {
        tile.resource = Some(crate::name!("cattle"));
        tile.improvement = Some(crate::name!("pasture"));
    });
    lay(&mut game, 3, |tile| tile.terrain = crate::name!("coast"));
    lay(&mut game, 4, |tile| tile.drought = true);
    lay(&mut game, 5, |tile| {
        tile.improvement = Some(crate::name!("sphinx"))
    });

    type Change<'a> = Box<dyn Fn(&mut Game) + 'a>;
    let at_home = |change: fn(&mut crate::game::City)| -> Change {
        Box::new(move |game: &mut Game| change(game.cities.get_mut(&city).unwrap()))
    };
    let changes: Vec<(&str, Change)> = vec![
        (
            "a technology for Mines",
            Box::new(|game| {
                game.players[1].techs.insert(crate::name!("apprenticeship"));
            }),
        ),
        (
            "a civic for the Sphinx",
            Box::new(|game| {
                game.players[1]
                    .civics
                    .insert(crate::name!("natural_history"));
            }),
        ),
        (
            "a pantheon for Pastures",
            Box::new(|game| {
                game.players[1].pantheon = Some("god_of_the_open_sky".to_string());
            }),
        ),
        (
            "a Lighthouse",
            at_home(|city| {
                let at = city.pos;
                city.districts.insert(crate::name!("harbor"), at);
                city.buildings.push(crate::name!("lighthouse"));
            }),
        ),
        (
            "a pillaged Lighthouse",
            at_home(|city| {
                city.pillaged_buildings.insert(crate::name!("lighthouse"));
            }),
        ),
        (
            "a Wonder for the Coast",
            at_home(|city| {
                let at = city.pos;
                city.wonders
                    .insert(crate::name!("mausoleum_at_halicarnassus"), at);
            }),
        ),
        (
            "a Wonder of the empire's in another city",
            Box::new(|game| {
                let there = game.cities.get_mut(&other).unwrap();
                let at = there.pos;
                there.wonders.insert(crate::name!("eiffel_tower"), at);
            }),
        ),
        (
            "a Governor's title",
            Box::new(|game| {
                game.turn = 10;
                let reyna = crate::game::GovernorState {
                    city: Some(city),
                    assigned_turn: 0,
                    disabled_until: 0,
                    promotions: ["forestry_management".to_string()].into(),
                };
                let seat = &mut game.players[1];
                seat.governor_roster.insert("reyna".to_string(), reyna);
                seat.governors = vec![city];
            }),
        ),
        (
            "the Governor kept from work",
            Box::new(|game| {
                let seat = &mut game.players[1];
                seat.governor_roster
                    .get_mut("reyna")
                    .unwrap()
                    .disabled_until = 20;
            }),
        ),
        ("the Governor back", Box::new(|game| game.turn = 20)),
        (
            "an Aqueduct in the drought",
            at_home(|city| {
                let at = city.pos;
                city.districts.insert(crate::name!("aqueduct"), at);
            }),
        ),
        (
            "another name",
            at_home(|city| city.name = "Elsewhere".to_string()),
        ),
        ("the city taken", at_home(|city| city.owner = 2)),
    ];
    let tiles = game.map.tiles.len();
    let mut held = frame(&game, None);
    // The drought and the Sphinx are always described.
    assert_eq!(known(&game), tiles - 2);
    for (what, change) in changes {
        change(&mut game);
        game.board_written();
        let kept = frame(&game, Some(held.clone()));
        LAST.take();
        assert!(kept == frame(&game, None), "a mark is stale after {what}");
        assert!(kept != held, "{what} changed nothing");
        // So are the tiles of the two Wonders, for their Tourism.
        assert!(known(&game) >= tiles - 4, "after {what}");
        held = kept;
    }
    // Gold in the treasury, a Citizen more and work in hand are none of a
    // tile's business.
    game.players[1].gold += 50.0;
    let there = game.cities.get_mut(&city).unwrap();
    there.pop += 1;
    there.production += 5.0;
    game.board_written();
    assert!(known(&game) >= tiles - 4);
}

/// Everything a player can learn, one after another, on land that has all a
/// tile's pay asks its owner's knowledge for.
#[test]
fn what_an_owner_learns_changes_no_tile_that_keeps_its_mark() {
    let mut game = world();
    let home = open_land(&game, &[]);
    game.place_city(1, home, None);
    // Each beside the City Center has its partner behind it, and what the two
    // bring each other hangs on research.
    let plots = game.nbrs(home);
    let laid = [
        ("grassland", "farm", None, "farm"),
        ("plains", "plantation", Some("silk"), "hacienda"),
        ("grassland", "pasture", Some("cattle"), "outback_station"),
        ("desert", "camp", Some("deer"), "nazca_line"),
        ("tundra", "mine", Some("uranium"), "lumber_mill"),
        ("plains", "quarry", Some("stone"), "oil_well"),
    ];
    let city = game.city_at(home).unwrap();
    for (plot, (terrain, improvement, resource, partner)) in plots.iter().zip(laid) {
        let behind = (game.nbrs(*plot).into_iter())
            .find(|pos| game.wdist(*pos, home) == 2)
            .unwrap();
        for (pos, improvement) in [(*plot, improvement), (behind, partner)] {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.owner_city = Some(city);
            tile.terrain = Name::new(terrain);
            (tile.hills, tile.feature) = (false, None);
            tile.improvement = Some(Name::new(improvement));
            tile.resource = resource.map(Name::new);
        }
    }
    let rules = Arc::clone(&game.rules);
    let learned = (rules.techs.keys().map(|name| (true, *name)))
        .chain(rules.civics.keys().map(|name| (false, *name)));
    let mut held = frame(&game, None);
    let (mut told, mut kept_all) = (0, 0);
    for (is_tech, name) in learned {
        let player = &mut game.players[1];
        let known = if is_tech {
            &mut player.techs
        } else {
            &mut player.civics
        };
        if !known.insert(name) {
            continue;
        }
        game.board_written();
        let kept = frame(&game, Some(held.clone()));
        LAST.take();
        assert!(kept == frame(&game, None), "a mark is stale after {name}");
        told += usize::from(kept != held);
        kept_all += usize::from(kept == held);
        held = kept;
    }
    assert!(
        told > 15 && kept_all > 60,
        "{told} told, {kept_all} did not"
    );
}
