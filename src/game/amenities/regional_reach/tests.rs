use super::*;

/// Every slot of `pid` that reaches `city`, by the distance alone.
fn by_distance(game: &Game, slots: &[RegionalSlot], city: &City) -> Vec<(u32, Name)> {
    let near = |slot: &&RegionalSlot| game.wdist(slot.origin, city.pos) <= slot.range;
    let named = |slot: &RegionalSlot| (slot.source, slot.building);
    slots.iter().filter(near).map(named).collect()
}

/// Checks every city of the game against every empire, its own or not.
fn check(game: &Game, pid: usize) -> usize {
    let slots = game.regional_slots(pid);
    let mut near = 0;
    for city in game.cities.values() {
        let reaching = slots.reaching(game, city);
        let reaching: Vec<_> = reaching.map(|it| (it.source, it.building)).collect();
        assert_eq!(reaching, by_distance(game, &slots, city), "{}", city.id);
        near += reaching.len();
    }
    near
}

fn build(game: &mut Game, cid: u32, buildings: &[&str]) {
    let at = game.nbrs(game.cities[&cid].pos)[0];
    let city = game.cities.get_mut(&cid).unwrap();
    for building in buildings {
        let building = Name::new(building);
        let family = game.rules.buildings[&building].district.unwrap();
        city.districts.insert(family, at);
        city.buildings.push(building);
    }
}

/// A new city of `pid`'s, `away` tiles from `from`.
fn found(game: &mut Game, pid: usize, away: i32, from: Pos) -> u32 {
    let free = |(at, tile): (&Pos, &Tile)| {
        let there = tile.owner_city.is_none() && game.wdist(from, *at) == away;
        there.then_some(*at)
    };
    let at = game.map.tiles.iter().find_map(free).unwrap();
    game.place_city(pid, at, None)
}

/// Two players and nothing but grassland.
fn board(map: WorldMap) -> Game {
    let mut game = Game::new_full(2, 24, 18, 9143271, 120, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.clear_mirror_cities();
    game.map = map;
    for tile in game.map.tiles.values_mut() {
        *tile = Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    game
}

fn kept(game: &Game, pid: usize) -> Arc<RegionalReach> {
    Arc::clone(&game.regional_slots(pid).reach)
}

#[test]
fn what_reaches_a_city_is_what_its_distance_says() {
    for map in [WorldMap::new(40, 28), WorldMap::globe(6)] {
        let mut game = board(map);
        let start = *game.map.tiles.keys().nth(200).unwrap();
        let home = game.place_city(0, start, None);
        for away in [4, 6, 8, 11] {
            found(&mut game, 0, away, start);
        }
        found(&mut game, 1, 5, start);
        assert_eq!(check(&game, 0), 0);

        build(&mut game, home, &["factory", "zoo"]);
        assert!(check(&game, 0) > 2);
        let first = kept(&game, 0);
        // The same buildings and the same cities: nothing is measured again.
        game.turn += 1;
        assert!(Arc::ptr_eq(&first, &kept(&game, 0)));
        let copy = game.clone();
        assert!(Arc::ptr_eq(&first, &kept(&copy, 0)));

        // Another city, another building, one city fewer, one building fewer.
        let last = found(&mut game, 0, 7, start);
        check(&game, 0);
        assert!(!Arc::ptr_eq(&first, &kept(&game, 0)));
        build(&mut game, last, &["factory"]);
        let two = check(&game, 0);
        game.cities.get_mut(&last).unwrap().owner = 1;
        check(&game, 0);
        assert!(check(&game, 1) > 0);
        game.cities.get_mut(&last).unwrap().owner = 0;
        assert_eq!(check(&game, 0), two);
        game.cities.get_mut(&home).unwrap().buildings.clear();
        assert!(check(&game, 0) < two);
        // The copy still answers for its own board.
        check(&copy, 0);
    }
}
