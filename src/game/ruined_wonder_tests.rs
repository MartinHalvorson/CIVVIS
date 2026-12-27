use super::*;

/// A capital with room for Wonders on its own land.
fn capital() -> (Game, u32) {
    let mut game = Game::new_full(1, 30, 20, 880_144, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    let city = game.player_city_ids(0)[0];
    (game, city)
}

fn stand(game: &mut Game, city: u32, wonder: &str) {
    let at = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| {
            *at != game.cities[&city].pos
                && game.map.tiles[at].wonder.is_none()
                && game.map.tiles[at].district.is_none()
        })
        .unwrap();
    let wonder = Name::new(wonder);
    game.map.tiles.get_mut(&at).unwrap().wonder = Some(wonder);
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(wonder, at);
}

fn ruin(game: &mut Game, city: u32, name: &str) {
    let ruined = &mut game.cities.get_mut(&city).unwrap().ruined;
    ruined.insert(Name::new(name));
}

#[cfg(any())]
fn a_ruined_palace_gives_no_yields_housing_or_amenities() {
    let (mut game, city) = capital();
    // Enough Amenities that losing the Palace's 2 leaves the city's mood, and
    // with it the multiplier on every yield, alone.
    game.cities.get_mut(&city).unwrap().keepsakes.amenities += 20;
    let paid = game.city_yields(city);
    let housing = game.city_housing(&game.cities[&city]);
    let amenities = game.city_amenities(&game.cities[&city]);

    ruin(&mut game, city, "palace");
    let left = game.city_yields(city);
    let lost = [
        (paid.gold - left.gold, 5.0),
        (paid.production - left.production, 2.0),
        (paid.science - left.science, 2.0),
        (paid.culture - left.culture, 1.0),
    ];
    let mood = game.amenity_yield_mult(&game.cities[&city]);
    for (lost, row) in lost {
        assert!(
            (lost - row * mood).abs() < 1e-9,
            "{lost} of {row} at {mood}"
        );
    }
    assert_eq!(housing - game.city_housing(&game.cities[&city]), 1.0);
    assert_eq!(amenities - game.city_amenities(&game.cities[&city]), 2);
    // It is still the seat of the empire.
    assert!(game.city_has_palace(&game.cities[&city]));
}

#[cfg(any())]
fn a_ruined_wonder_pays_nothing_at_home_or_across_the_empire() {
    let (mut game, city) = capital();
    let bare = (
        game.city_yields(city),
        game.city_housing(&game.cities[&city]),
        game.city_amenities(&game.cities[&city]),
    );
    for wonder in ["machu_picchu", "great_bath", "colosseum", "orszaghaz"] {
        stand(&mut game, city, wonder);
    }
    let favor =
        |game: &Game| game.empire_wonder_effect(0, crate::name!("suzerain_diplomatic_favor_pct"));
    assert!(game.city_yields(city).gold >= bare.0.gold + 4.0);
    assert!(game.city_housing(&game.cities[&city]) >= bare.1 + 3.0);
    assert!(game.city_amenities(&game.cities[&city]) >= bare.2 + 3);
    assert_eq!(favor(&game), 100.0);

    for wonder in ["machu_picchu", "great_bath", "colosseum", "orszaghaz"] {
        ruin(&mut game, city, wonder);
    }
    let after = game.city_yields(city);
    assert_eq!((after.gold, after.culture), (bare.0.gold, bare.0.culture));
    assert_eq!(game.city_housing(&game.cities[&city]), bare.1);
    assert_eq!(game.city_amenities(&game.cities[&city]), bare.2);
    assert_eq!(favor(&game), 0.0);
    assert_eq!(game.cities[&city].wonders.len(), 4);
}
