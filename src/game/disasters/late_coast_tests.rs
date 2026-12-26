//! The sea that rises to a city, and what a coastal city has: `docs/FIDELITY.md`,
//! "A coast that comes late".
use crate::game::combat_scenarios::controlled_game;
use crate::game::*;

/// A city of `civ` on open land, and the plot beside it the sea will take.
fn inland(civ: &str) -> (Game, u32, Pos) {
    let (mut game, center, ring) = controlled_game(727_821);
    game.players[0].civ = civ.into();
    let city = game.found_city_for(0, center, None);
    game.map.tiles.get_mut(&ring[0]).unwrap().coastal_lowland = 1;
    (game, city, ring[0])
}

fn the_sea_comes(game: &mut Game, plot: Pos) {
    game.apply_climate_phase(2);
    game.apply_climate_phase(4);
    assert!(game.map.tiles[&plot].submerged);
}

fn housing(game: &mut Game, city: u32) -> f64 {
    game.board_written();
    game.city_housing(&game.cities[&city])
}

/// `civvis-t12-20261217T010130Z`: Perth went from 2 Housing for its water to 3
/// on turn 208 and had 3 to the end, 42 turns later.
#[test]
fn a_late_coast_waters_an_australian_city_and_brings_no_housing_of_its_own() {
    let (mut game, city, plot) = inland("Australia");
    let before = housing(&mut game, city);
    the_sea_comes(&mut game, plot);
    assert_eq!(housing(&mut game, city), before + 1.0);

    // Whoever founds or takes a city on that coast has all of it.
    let mut taken = game.clone();
    taken.players[1].civ = "Australia".into();
    taken.transfer_city(city, 1, true);
    assert_eq!(taken.cities[&city].keepsakes.sea_came_late, 0);
    let (mut founded, _, plot) = inland("Rome");
    the_sea_comes(&mut founded, plot);
    let site = (founded.nbrs(plot).into_iter())
        .find(|at| {
            founded
                .cities
                .values()
                .all(|city| founded.wdist(city.pos, *at) > 1)
        })
        .unwrap();
    let mut romes = founded.clone();
    let rome = romes.found_city_for(0, site, None);
    founded.players[0].civ = "Australia".into();
    let ours = founded.found_city_for(0, site, None);
    let more = housing(&mut founded, ours) - housing(&mut romes, rome);
    assert_eq!(more, 3.0);
}

/// The Lighthouses of Pella, Muscat and Nagara Jayasri stood when the sea came
/// and paid 1 Housing afterwards as before. Those built on such a coast pay 3.
#[test]
fn a_lighthouse_older_than_the_coast_pays_as_it_did() {
    let lighthouse = crate::name!("lighthouse");
    let paid = |first: bool| {
        let (mut game, city, plot) = inland("Rome");
        let shore = game.nbrs(game.cities[&city].pos)[3];
        let harbor = crate::name!("harbor");
        game.map.tiles.get_mut(&shore).unwrap().district = Some(harbor);
        game.cities
            .get_mut(&city)
            .unwrap()
            .districts
            .insert(harbor, shore);
        let item = Item::Building {
            building: lighthouse,
        };
        if first {
            assert!(game.complete_item(0, city, &item));
        }
        the_sea_comes(&mut game, plot);
        if !first {
            assert!(game.complete_item(0, city, &item));
        }
        let with = housing(&mut game, city);
        let kept = game.cities[&city].keepsakes;
        assert_eq!(kept.lighthouse_came_first, i16::from(first));
        let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(saved.cities[&city].keepsakes, kept);
        let city_now = game.cities.get_mut(&city).unwrap();
        city_now.buildings.retain(|name| *name != lighthouse);
        with - housing(&mut game, city)
    };
    assert_eq!(paid(true), 1.0);
    assert_eq!(paid(false), 3.0);
}
