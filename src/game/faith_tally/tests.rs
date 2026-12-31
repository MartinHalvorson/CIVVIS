use super::*;

/// Every count and majority against a look at each city, as they were read
/// before, while Pressure, Citizens, owners and cities change under them.
#[test]
fn the_tally_agrees_with_a_look_at_every_city() {
    let mut game = Game::new_full(4, 44, 26, 914_011, 250, 2, false);
    let land: Vec<_> = (game.map.tiles.values())
        .filter(|tile| !game.rules.terrains[tile.terrain].water)
        .map(|tile| tile.pos)
        .collect();
    for (n, pos) in land.iter().step_by(land.len() / 24).enumerate() {
        game.place_city(n % 4, *pos, None);
    }
    let ids: Vec<u32> = game.cities.keys().copied().collect();
    assert!(ids.len() >= 20);
    let faiths = ["Buddhism", "Hinduism", "Islam", "Taoism"];
    let mut state = 11_u64;
    let mut roll = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) as usize % below
    };
    let (mut converted, mut divided) = (0, 0);
    for _ in 0..400 {
        for _ in 0..1 + roll(4) {
            let city = game.cities.get_mut(&ids[roll(ids.len())]).unwrap();
            match roll(8) {
                0 => city.owner = roll(4),
                1 => city.pop = roll(12) as i32,
                2 => city.pressure.clear(),
                3 => city.atheist_pressure = roll(300) as f64,
                _ => {
                    let spread = 1 + roll(faiths.len());
                    let faith = faiths[roll(spread)];
                    city.pressure.insert(faith.to_owned(), roll(900) as f64);
                }
            }
        }
        // A copy starts with the same tally and changes alone.
        let mut copy = game.clone();
        copy.cities
            .get_mut(&ids[roll(ids.len())])
            .unwrap()
            .pressure
            .clear();
        for board in [&game, &copy] {
            for owner in 0..5 {
                let mut most = None;
                let held = board
                    .cities
                    .values()
                    .filter(|city| city.owner == owner)
                    .count();
                for faith in faiths {
                    let follows = |city: &&City| board.city_religion(city) == Some(faith);
                    let all = board.cities.values().filter(follows);
                    let own = all.clone().filter(|city| city.owner == owner).count();
                    assert_eq!(board.cities_that_follow(faith), all.count());
                    assert_eq!(board.cities_of_that_follow(owner, faith), own);
                    if own * 2 > held {
                        most = Some(faith);
                    }
                }
                assert_eq!(board.faith_of_most_cities(owner), most);
                converted += usize::from(most.is_some());
                divided += usize::from(held > 0 && most.is_none());
            }
        }
    }
    assert!(converted > 100 && divided > 100, "{converted} {divided}");
    assert_eq!(game.cities_that_follow("Zoroastrianism"), 0);
    game.cities.clear();
    assert_eq!(game.cities_that_follow(faiths[0]), 0);
    assert_eq!(game.faith_of_most_cities(0), None);
}
