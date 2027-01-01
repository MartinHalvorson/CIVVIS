use super::*;

const HOME: Pos = (6, 8);
const FIELD: Pos = (8, 8);
const AWAY: Pos = (22, 8);
const AWAY_FIELD: Pos = (24, 8);
const RIVAL: Pos = (14, 14);

/// Flat grass: two far cities of player 0 and one of player 1, everything in
/// player 0's sight.
fn world() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 40, 20, 914_358_177, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = game.place_city(0, HOME, None);
    let away = game.place_city(0, AWAY, None);
    game.place_city(1, RIVAL, None);
    (game, home, away)
}

/// Watchers of player 0 on the ground round `spots`, so that it sees there.
fn watch(game: &mut Game, spots: &[Pos]) {
    for spot in spots {
        game.spawn_unit("scout", 0, *spot);
    }
}

fn jumper(game: &mut Game, pos: Pos) -> u32 {
    let unit = game.spawn_unit("spec_ops", 0, pos);
    let full = game.unit_max_moves(unit);
    game.units.get_mut(&unit).unwrap().moves_left = full;
    unit
}

fn drops(game: &Game, unit: u32) -> Vec<Pos> {
    game.paradrop_destinations(0, unit)
}

fn reach(game: &Game, unit: u32) -> i32 {
    let from = game.units[&unit].pos;
    let far = drops(game, unit).into_iter();
    far.map(|to| game.wdist(from, to)).max().unwrap_or(0)
}

fn claim(game: &mut Game, city: u32, pos: Pos) {
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    if tile.owner_city.is_none() {
        tile.owner_city = Some(city);
        game.cities.get_mut(&city).unwrap().owned_tiles.push(pos);
    }
}

/// The tile of `ring` tiles round `home` that is land of player 0.
fn own_land(game: &Game, home: Pos, ring: i32) -> Pos {
    game.wdisk(home, ring)
        .into_iter()
        .find(|pos| game.wdist(home, *pos) == ring && game.territory_owner_at(*pos) == Some(0))
        .unwrap()
}

fn grow_borders(game: &mut Game, city: u32, ring: i32) {
    for pos in game.wdisk(game.cities[&city].pos, ring) {
        claim(game, city, pos);
    }
}

#[test]
fn a_drop_reaches_seven_tiles_and_twelve_from_an_airfield() {
    let (mut game, home, _) = world();
    grow_borders(&mut game, home, 2);
    watch(
        &mut game,
        &[(6, 14), (12, 9), (13, 8), (15, 8), (17, 8), (19, 8)],
    );
    let edge = own_land(&game, HOME, 2);
    let unit = jumper(&mut game, edge);
    assert_eq!(reach(&game, unit), PARADROP_RANGE);

    // The City Center has room for a plane, and so do the tiles round it.
    let beside = own_land(&game, HOME, 1);
    game.relocate(unit, beside);
    assert!(reach(&game, unit) > PARADROP_RANGE);
    assert!(reach(&game, unit) <= PARADROP_RANGE_FROM_AIRFIELD);
}

#[test]
fn a_drop_starts_on_friendly_ground_or_beside_an_airstrip() {
    let (mut game, _, _) = world();
    let wild = (14, 4);
    watch(&mut game, &[(16, 4)]);
    let unit = jumper(&mut game, wild);
    assert_eq!(game.territory_owner_at(wild), None);
    assert!(drops(&game, unit).is_empty());

    let strip = game.nbrs(wild)[0];
    let tile = game.map.tiles.get_mut(&strip).unwrap();
    tile.improvement = Some(crate::name!("airstrip"));
    tile.improvement_owner = Some(1);
    assert!(
        drops(&game, unit).is_empty(),
        "a rival's Airstrip is no use"
    );
    game.map.tiles.get_mut(&strip).unwrap().improvement_owner = Some(0);
    assert!(!drops(&game, unit).is_empty());
    game.map.tiles.get_mut(&strip).unwrap().pillaged = true;
    assert!(drops(&game, unit).is_empty());
}

#[test]
fn a_drop_takes_all_the_movement_and_leaves_none() {
    let (mut game, _, _) = world();
    let unit = jumper(&mut game, HOME);
    let to = drops(&game, unit)[0];
    game.units.get_mut(&unit).unwrap().moves_left -= 1.0;
    assert!(game.do_paradrop(0, unit, to).is_err());
    game.units.get_mut(&unit).unwrap().moves_left += 1.0;

    let builder = game.spawn_unit("builder", 0, HOME);
    game.units.get_mut(&unit).unwrap().linked_to = Some(builder);
    game.units.get_mut(&builder).unwrap().linked_to = Some(unit);
    game.apply(0, &Action::Paradrop { unit, to }).unwrap();
    assert_eq!(game.units[&unit].pos, to);
    assert_eq!(game.units[&unit].moves_left, 0.0);
    assert_eq!(game.units[&unit].linked_to, None);
    assert_eq!(game.units[&builder].linked_to, None);
    assert_eq!(game.units[&builder].pos, HOME);
    assert!(drops(&game, unit).is_empty());
}

#[test]
fn nobody_drops_out_of_an_enemy_zone_of_control() {
    let (mut game, _, _) = world();
    let unit = jumper(&mut game, HOME);
    let near = game.nbrs(HOME)[0];
    game.spawn_unit("warrior", 1, near);
    assert!(!drops(&game, unit).is_empty());
    game.at_war.insert(pair(0, 1));
    assert!(drops(&game, unit).is_empty());
}

#[test]
fn a_drop_comes_down_on_free_land_in_sight() {
    let (mut game, _, _) = world();
    let unit = jumper(&mut game, HOME);
    let spots: Vec<Pos> = drops(&game, unit);
    let [sea, peak, foreign, own, civilian] = spots[..5] else {
        panic!("too few spots: {spots:?}");
    };
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    game.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
    game.spawn_unit("warrior", 1, foreign);
    game.spawn_unit("warrior", 0, own);
    game.spawn_unit("builder", 0, civilian);
    let now = drops(&game, unit);
    for closed in [sea, peak, foreign, own, HOME] {
        assert!(!now.contains(&closed), "{closed:?}");
    }
    assert!(now.contains(&civilian));
    let sight = game.player_visibility(0);
    assert!(now.iter().all(|pos| sight.contains(pos)));

    // A rival's land is closed in peace, once it has Early Empire, and open in
    // war; its city never opens.
    let inside = game.nbrs(RIVAL)[0];
    game.players[1].civics.insert(crate::name!("early_empire"));
    assert_eq!(game.territory_owner_at(inside), Some(1));
    let unit = &game.units[&unit].clone();
    assert!(!game.may_come_down_on(unit, inside));
    game.at_war.insert(pair(0, 1));
    assert!(game.may_come_down_on(unit, inside));
    assert!(!game.may_come_down_on(unit, RIVAL));
}

#[test]
fn only_spec_ops_drop() {
    let (mut game, _, _) = world();
    let soldier = game.spawn_unit("infantry", 0, HOME);
    assert!(drops(&game, soldier).is_empty());
    let unit = jumper(&mut game, HOME);
    let listed = |game: &Game, unit: u32| {
        game.legal_actions(0)
            .iter()
            .filter(|action| matches!(action, Action::Paradrop { unit: who, .. } if *who == unit))
            .count()
    };
    assert_eq!(listed(&game, soldier), 0);
    assert_eq!(listed(&game, unit), drops(&game, unit).len());
}

fn build_airport(game: &mut Game, city: u32, pos: Pos) {
    claim(game, city, pos);
    game.map.tiles.get_mut(&pos).unwrap().district = Some(crate::name!("aerodrome"));
    let city = game.cities.get_mut(&city).unwrap();
    city.districts.insert(crate::name!("aerodrome"), pos);
    city.buildings.push(crate::name!("airport"));
}

#[test]
fn an_airlift_runs_from_beside_one_airport_to_beside_another() {
    let (mut game, home, away) = world();
    build_airport(&mut game, home, FIELD);
    build_airport(&mut game, away, AWAY_FIELD);
    let start = game.nbrs(FIELD)[0];
    let soldier = game.spawn_unit("infantry", 0, start);
    assert!(game.airlift_destinations(0, soldier).is_empty());
    game.players[0]
        .civics
        .insert(crate::name!("rapid_deployment"));

    // A step first does no harm: any movement left will do.
    game.units.get_mut(&soldier).unwrap().moves_left = 1.0;
    let mut landing = game.airlift_destinations(0, soldier);
    landing.sort_unstable();
    let mut round = game.wdisk(AWAY_FIELD, 1);
    round.sort_unstable();
    assert_eq!(landing, round);
    let to = *landing.iter().find(|pos| **pos != AWAY_FIELD).unwrap();
    game.apply(0, &Action::Move { unit: soldier, to }).unwrap();
    assert_eq!(game.units[&soldier].pos, to);
    assert_eq!(game.units[&soldier].moves_left, 0.0);

    let stray = game.spawn_unit("infantry", 0, (14, 4));
    assert!(game.airlift_destinations(0, stray).is_empty());

    let general = game.spawn_unit("great_general", 0, start);
    assert!(!game.airlift_destinations(0, general).is_empty());
    Arc::make_mut(&mut game.great_commanders).push(GreatCommander {
        owner: 0,
        pos: start,
        leads: Leads::Land(2),
        unit: Some(general),
        person: Some(crate::name!("el_cid")),
    });
    assert!(game.airlift_destinations(0, general).is_empty());
}

#[test]
fn an_airstrip_serves_an_airlift_at_either_end() {
    let (mut game, home, _) = world();
    build_airport(&mut game, home, FIELD);
    game.players[0]
        .civics
        .insert(crate::name!("rapid_deployment"));
    let strip = (16, 4);
    let tile = game.map.tiles.get_mut(&strip).unwrap();
    tile.improvement = Some(crate::name!("airstrip"));
    tile.improvement_owner = Some(0);
    let leaving = game.spawn_unit("infantry", 0, FIELD);
    let coming = game.spawn_unit("infantry", 0, strip);
    assert!(!game.airlift_destinations(0, leaving).contains(&strip));
    let beside = game.nbrs(strip)[0];
    assert!(game.airlift_destinations(0, leaving).contains(&beside));
    assert!(game
        .airlift_destinations(0, coming)
        .contains(&game.nbrs(FIELD)[0]));
    let plane = game.spawn_unit("fighter", 0, FIELD);
    assert!(game.airlift_destinations(0, plane).is_empty());
}

/// A Giant Death Robot of player 0 at `pos`, all its movement ahead of it.
fn robot(game: &mut Game, pos: Pos) -> u32 {
    let unit = game.spawn_unit("giant_death_robot", 0, pos);
    let full = game.unit_max_moves(unit);
    game.units.get_mut(&unit).unwrap().moves_left = full;
    unit
}

#[test]
fn a_robot_jumps_once_cybernetics_is_known() {
    let (mut game, _, _) = world();
    let unit = robot(&mut game, FIELD);
    assert!(game.jump_destinations(0, unit).is_empty());
    assert!(game.do_jump(0, unit, (9, 8)).is_err());

    game.players[0].techs.insert(crate::name!("cybernetics"));
    let full = game.unit_max_moves(unit);
    game.units.get_mut(&unit).unwrap().moves_left = full;
    watch(&mut game, &[(11, 8), (13, 8), (15, 8)]);
    let far = |game: &Game| {
        let spots = game.jump_destinations(0, unit).into_iter();
        spots.map(|to| game.wdist(FIELD, to)).max()
    };
    assert_eq!(far(&game), Some(JUMP_RANGE));

    // Nobody else jumps, Spec Ops included.
    let tank = game.spawn_unit("modern_armor", 0, (8, 10));
    let ops = jumper(&mut game, (8, 6));
    let listed = |unit: u32| {
        let legal = game.legal_actions(0);
        let jumps =
            |action: &&Action| matches!(action, Action::Jump { unit: who, .. } if *who == unit);
        legal.iter().filter(jumps).count()
    };
    assert_eq!((listed(tank), listed(ops)), (0, 0));
    assert_eq!(listed(unit), game.jump_destinations(0, unit).len());
}

#[test]
fn a_jump_crosses_mountains_and_cliffs_and_ends_the_move() {
    let (mut game, _, _) = world();
    game.players[0].techs.insert(crate::name!("cybernetics"));
    let start = (14, 4);
    // A wall of mountains all round, two thick: no step leads out.
    for pos in game.wdisk(start, 2) {
        if pos != start {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    let unit = robot(&mut game, start);
    let ring = |game: &Game| {
        let disk = game.wdisk(start, 3).into_iter();
        disk.filter(|pos| game.wdist(start, *pos) == 3)
            .collect::<Vec<_>>()
    };
    let (out, sea) = (ring(&game)[0], ring(&game)[1]);
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let post = ring(&game)[2];
    watch(&mut game, &[post]);
    assert!(game.route_step(unit, out, 0).is_none());
    let spots = game.jump_destinations(0, unit);
    assert!(spots.contains(&out));
    assert!(spots.contains(&sea), "a Robot wades");
    assert!(!spots.iter().any(|pos| game.wdist(start, *pos) <= 2));

    // It takes all the movement, and leaves none.
    game.units.get_mut(&unit).unwrap().moves_left -= 1.0;
    assert!(game.do_jump(0, unit, out).is_err());
    game.units.get_mut(&unit).unwrap().moves_left += 1.0;
    game.apply(0, &Action::Jump { unit, to: out }).unwrap();
    assert_eq!(game.units[&unit].pos, out);
    assert_eq!(game.units[&unit].moves_left, 0.0);
}

#[test]
fn a_robot_does_not_jump_out_of_an_enemy_zone_of_control() {
    let (mut game, _, _) = world();
    game.players[0].techs.insert(crate::name!("cybernetics"));
    let unit = robot(&mut game, HOME);
    let near = game.nbrs(HOME)[0];
    game.spawn_unit("warrior", 1, near);
    assert!(!game.jump_destinations(0, unit).is_empty());
    game.at_war.insert(pair(0, 1));
    assert!(game.jump_destinations(0, unit).is_empty());
}

#[test]
fn enemy_occupied_contaminated_or_ruined_airfields_block_airlifts_and_long_paradrops() {
    let (mut game, home, away) = world();
    grow_borders(&mut game, home, 2);
    build_airport(&mut game, home, FIELD);
    build_airport(&mut game, away, AWAY_FIELD);
    game.players[0]
        .civics
        .insert(crate::name!("rapid_deployment"));
    game.at_war.insert(pair(0, 1));

    let launch = game
        .nbrs(FIELD)
        .into_iter()
        .find(|&p| game.wdist(p, HOME) > 1)
        .unwrap();
    let soldier = game.spawn_unit("infantry", 0, launch);
    assert!(!game.airlift_destinations(0, soldier).is_empty());

    // An enemy civilian Builder on the destination Airport does not hold it,
    // whereas an enemy combat unit disables airlifts into its ring (`aed6ec`).
    let enemy_builder = game.spawn_unit("builder", 1, AWAY_FIELD);
    assert!(!game.airlift_destinations(0, soldier).is_empty());
    game.remove_unit(enemy_builder);

    let enemy_tank = game.spawn_unit("warrior", 1, AWAY_FIELD);
    assert!(game.airlift_destinations(0, soldier).is_empty());
    game.remove_unit(enemy_tank);
    assert!(!game.airlift_destinations(0, soldier).is_empty());

    // Nuclear fallout on the origin Airport likewise disables airlifts (`2acecc`).
    game.map.tiles.get_mut(&FIELD).unwrap().fallout_until = game.turn + 5;
    assert!(game.airlift_destinations(0, soldier).is_empty());
    game.map.tiles.get_mut(&FIELD).unwrap().fallout_until = 0;

    // A nuclear-ruined City Center loses its aircraft slot (`bd5ab8`), dropping
    // an adjacent Spec Ops back from 12-tile airfield range to 7-tile range.
    watch(
        &mut game,
        &[(6, 14), (12, 9), (13, 8), (15, 8), (17, 8), (19, 8)],
    );
    let beside_home = game
        .nbrs(HOME)
        .into_iter()
        .find(|&p| game.wdist(p, FIELD) > 1)
        .unwrap();
    let ops = jumper(&mut game, beside_home);
    assert!(reach(&game, ops) > PARADROP_RANGE);
    game.cities.get_mut(&home).unwrap().center_pillaged = true;
    assert_eq!(reach(&game, ops), PARADROP_RANGE);
}
