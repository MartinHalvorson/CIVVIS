use super::*;

// The original ranked allocation is an independent oracle for the shortcut.
fn ranked_allocations(game: &Game, pid: usize) -> BTreeMap<u32, i64> {
    let cities: Vec<&City> = game
        .cities
        .values()
        .filter(|city| city.owner == pid)
        .collect();
    let mut allocations: BTreeMap<u32, i64> = cities.iter().map(|city| (city.id, 0)).collect();
    let mut surplus: BTreeMap<u32, i64> = cities
        .iter()
        .map(|city| {
            (
                city.id,
                game.city_local_amenities(city) - Game::city_amenities_required(city),
            )
        })
        .collect();
    // How many Amenities each has to give, and whether it goes round again.
    let mut helpings: Vec<(usize, bool)> = Vec::new();
    let aztec = game.has_ability(pid, "gifts_for_the_tlatoani");
    for luxury in game.amenity_kinds(pid) {
        if game.congress_effect_active("luxury_policy", "B", &luxury) {
            continue;
        }
        let copies = if game.congress_effect_active("luxury_policy", "A", &luxury) {
            game.resource_access_count(pid, &luxury).max(1) as usize
        } else {
            1_usize
        };
        let each = if game.is_bonus(luxury) {
            1
        } else if matches!(luxury.as_str(), "cinnamon" | "cloves") {
            6
        } else {
            4
        };
        // The Aztecs' own serve two more, however many copies count.
        let own = aztec && game.connected_resource_census(pid).contains_key(&luxury);
        helpings.push((each * copies + if own { 2 } else { 0 }, copies > 1));
    }
    // The widest go first, down one queue that each luxury sorts again: cities
    // level with each other stay as the last one left them.
    helpings.sort_by_key(|(give, _)| std::cmp::Reverse(*give));
    let mut queue: Vec<u32> = cities.iter().map(|city| city.id).collect();
    queue.sort_by_key(|cid| game.cities[cid].roster_place);
    for (give, again) in helpings {
        queue.sort_by_key(|cid| surplus[cid]);
        let rounds = if again { give } else { give.min(queue.len()) };
        for cid in queue.iter().cycle().take(rounds) {
            *allocations.get_mut(cid).unwrap() += 1;
            *surplus.get_mut(cid).unwrap() += 1;
        }
    }
    allocations
}

fn board(count: usize) -> Game {
    let mut game = Game::new_full(1, 48, 32, 913_3549, 300, 0, false);
    game.players[0].civ = "Rome".to_string();
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    for index in 0..count {
        let position = game
            .map
            .tiles
            .iter()
            .find_map(|(pos, tile)| {
                (tile.owner_city.is_none()
                    && game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, *pos) >= 4))
                .then_some(*pos)
            })
            .expect("fixture has room for cities");
        let cid = game.found_city_for(0, position, None);
        game.cities.get_mut(&cid).unwrap().pop = 1 + (index * 5 % 17) as i32;
    }
    game
}

fn give_luxuries(game: &mut Game) {
    let positions: Vec<_> = game.cities.values().map(|city| city.pos).collect();
    for (pos, luxury) in positions
        .into_iter()
        .zip(["silk", "silk", "spices", "diamonds"])
    {
        game.map.tiles.get_mut(&pos).unwrap().resource = Some(Name::new(luxury));
    }
}

fn assert_allocation(game: &Game) {
    let expected = ranked_allocations(game, 0);
    // With no scope open the split opens its own over the empire's cities,
    // and leaves none open behind it.
    assert!(game.query_memo.yields.borrow().is_none());
    assert_eq!(game.luxury_amenity_allocations_uncached(0), expected);
    assert!(game.query_memo.yields.borrow().is_none());
    assert!(game.query_memo.amenities.borrow().is_none());
    assert!(game.query_memo.regional_slots.borrow().is_none());
    let parks = game.established_national_parks_uncached(0);
    let memo = game.query_memo();
    // Inside a caller's scope it uses that one, and closes nothing.
    assert_eq!(game.luxury_amenity_allocations_uncached(0), expected);
    assert!(game.query_memo.yields.borrow().is_some());
    for _ in 0..2 {
        for city in game.cities.values() {
            assert_eq!(game.city_luxury_amenities(city), expected[&city.id]);
            assert_eq!(
                game.city_is_powered(city),
                game.city_is_powered_uncached(city)
            );
        }
        assert_eq!(game.established_national_parks(0), parks);
    }
    drop(memo);
    assert!(game.query_memo.lux_alloc.borrow().is_none());
    assert!(game.query_memo.powered.borrow().is_none());
    assert!(game.query_memo.national_parks.borrow().is_none());
}

#[test]
fn luxury_allocation_matches_ranked_oracle_across_reach_and_congress_boundaries() {
    for cities in [0, 1, 4, 5, 6, 7, 10] {
        let mut game = board(cities);
        assert_allocation(&game);
        give_luxuries(&mut game);
        for civilization in ["Rome", "Aztec"] {
            game.players[0].civ = civilization.to_string();
            assert_eq!(
                game.has_ability(0, "gifts_for_the_tlatoani"),
                civilization == "Aztec"
            );
            for outcome in [None, Some("A"), Some("B")] {
                game.active_congress_effects.clear();
                if let Some(outcome) = outcome {
                    game.active_congress_effects.push(CongressEffect {
                        resolution: "luxury_policy".to_string(),
                        outcome: outcome.to_string(),
                        target: "silk".to_string(),
                        expires: game.turn + 10,
                    });
                }
                assert_allocation(&game);
            }
        }
        game.active_congress_effects.clear();
        game.players[0].civ = "Rome".to_string();
        let minor = game.players.len();
        game.players.push(Player::new(minor, "Zanzibar", true));
        game.players[0].envoys.push((minor, 3));
        assert!(game
            .empire_luxury_names(0)
            .contains(&crate::name!("cinnamon")));
        assert_allocation(&game);
    }
}

/// Logged games led Buenos Aires on 197 turns: one Amenity for each kind of
/// bonus resource, in one city, and no Luxury.
#[test]
fn a_bonus_resource_of_buenos_aires_serves_one_city() {
    for (cities, luxuries) in [(1, false), (3, false), (4, false), (6, true), (8, true)] {
        let mut game = board(cities);
        if luxuries {
            give_luxuries(&mut game);
        }
        let supply = |game: &Game| -> i64 {
            let _memo = game.query_memo();
            game.cities
                .values()
                .filter(|city| city.owner == 0)
                .map(|city| game.city_luxury_amenities(city))
                .sum()
        };
        let (before, luxuries) = (supply(&game), game.empire_luxuries(0));
        let centers: Vec<Pos> = game.cities.values().map(|city| city.pos).collect();
        let mut kinds = 0;
        for (center, resource) in centers.iter().rev().zip(["wheat", "stone", "wheat"]) {
            let tile = game.map.tiles.get_mut(center).unwrap();
            if tile.resource.is_none() {
                tile.resource = Some(Name::new(resource));
                kinds = (kinds + 1).min(2);
            }
        }
        assert!(kinds > 0, "{cities} cities: a center without a resource");
        assert_eq!(supply(&game), before, "nobody leads Buenos Aires");

        let minor = game.players.len();
        game.players.push(Player::new(minor, "Buenos Aires", true));
        game.players[0].envoys.push((minor, 3));
        assert_eq!(supply(&game), before + kinds, "{cities} cities");
        assert_eq!(game.empire_luxuries(0), luxuries);
        assert_allocation(&game);

        // A client's own bonus resource is not its Suzerain's.
        let site = (game.map.tiles.iter())
            .find(|(at, tile)| tile.owner_city.is_none() && game.city_at(**at).is_none())
            .map(|(at, _)| *at)
            .expect("free ground");
        game.found_city_for(minor, site, None);
        game.map.tiles.get_mut(&site).unwrap().resource = Some(crate::name!("deer"));
        assert_eq!(game.suzerain_of(minor), Some(0));
        assert_eq!(
            supply(&game),
            before + kinds,
            "{cities} cities and a client"
        );
    }
}

#[test]
fn universal_luxuries_skip_city_valuations_and_memo_expires_before_mutation() {
    for count in [1, 4, 7] {
        let mut game = board(count);
        {
            let _memo = game.query_memo();
            let city = game.cities.values().next().unwrap();
            assert_eq!(game.city_luxury_amenities(city), 0);
            assert!(game
                .query_memo
                .amenities
                .borrow()
                .as_ref()
                .unwrap()
                .is_empty());
        }
        give_luxuries(&mut game);
        {
            let _memo = game.query_memo();
            let values: Vec<_> = game
                .cities
                .values()
                .map(|city| game.city_luxury_amenities(city))
                .collect();
            assert!(
                values.iter().sum::<i64>() > 0,
                "new scope must see newly connected luxuries"
            );
            if count <= 4 {
                assert!(game
                    .query_memo
                    .amenities
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .is_empty());
                assert!(values
                    .iter()
                    .all(|value| *value == game.empire_luxury_names(0).len() as i64));
            } else {
                assert_eq!(
                    game.query_memo.amenities.borrow().as_ref().unwrap().len(),
                    count
                );
            }
        }
    }
}
