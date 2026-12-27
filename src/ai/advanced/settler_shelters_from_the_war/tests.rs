use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

/// Two majors with a capital each on flat, explored ground, no units, met.
/// Returns the board, our capital and the rival capital.
fn board() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 30, 20, 8_133, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.remove_unit(settler);
        game.found_city_for(pid, pos, None);
    }
    for unit in game
        .player_unit_ids(0)
        .into_iter()
        .chain(game.player_unit_ids(1))
    {
        game.remove_unit(unit);
    }
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for position in positions {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        game.players[0].explored.insert(position);
    }
    game.barb_camps.clear();
    game.record_contact(0, 1);
    game.current = 0;
    game.turn = 98;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let rival = game.cities[&game.player_city_ids(1)[0]].pos;
    (game, home, rival)
}

/// The tile `from_home` tiles out from our capital, farthest from the rival.
fn open_tile(game: &Game, home: Pos, rival: Pos, from_home: i32) -> Pos {
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| game.wdist(*p, home) == from_home && game.city_at(*p).is_none())
        .collect();
    tiles.sort_by_key(|p| (std::cmp::Reverse(game.wdist(*p, rival)), *p));
    tiles[0]
}

/// A tile exactly `distance` from `at`, not a city, not `at` itself.
fn tile_at(game: &Game, at: Pos, distance: i32, avoid: Pos) -> Pos {
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| {
            game.wdist(*p, at) == distance
                && game.city_at(*p).is_none()
                && game.wdist(*p, avoid) > 1
        })
        .collect();
    tiles.sort_unstable();
    tiles[0]
}

fn sheltering() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_settler_shelters_from_the_war_2();
    ai
}

/// civvis-20261105T044106Z t98-t100: at war, an enemy soldier three tiles
/// from a Settler in the open. Off, the routine keeps the turn; on, the gene
/// takes it, the Settler gets no farther from home, and its target is kept.
#[test]
fn a_settler_in_the_open_near_an_enemy_soldier_heads_home() {
    let (mut game, home, rival) = board();
    game.at_war.insert((0, 1));
    let here = open_tile(&game, home, rival, 3);
    let settler = game.spawn_test_unit("settler", 0, here);
    game.spawn_test_unit("warrior", 1, tile_at(&game, here, 3, home));
    let site = open_tile(&game, home, rival, 6);

    let mut off = AdvancedAi::new();
    off.settler_targets.insert(settler, site);
    assert_eq!(
        off.settler_shelters_from_the_war_step(&mut game.clone(), 0, settler),
        None
    );

    let mut on = sheltering();
    on.settler_targets.insert(settler, site);
    assert_eq!(
        on.settler_shelters_from_the_war_step(&mut game, 0, settler),
        Some(true)
    );
    assert!(game.wdist(game.units[&settler].pos, home) <= 3);
    assert_eq!(on.settler_targets.get(&settler), Some(&site));
}

/// A Settler already in our city holds there while the soldier is near.
#[test]
fn a_settler_in_a_city_stays() {
    let (mut game, home, _rival) = board();
    game.at_war.insert((0, 1));
    let settler = game.spawn_test_unit("settler", 0, home);
    game.spawn_test_unit("warrior", 1, tile_at(&game, home, 3, home));
    let mut on = sheltering();
    assert_eq!(
        on.settler_shelters_from_the_war_step(&mut game, 0, settler),
        Some(true)
    );
    assert_eq!(game.units[&settler].pos, home);
}

/// At peace, beyond the radius, or against a barbarian, the gene stands
/// aside.
#[test]
fn peace_distance_and_barbarians_leave_the_routine_alone() {
    let (base, home, rival) = board();
    let here = open_tile(&base, home, rival, 3);

    let mut peace = base.clone();
    let settler = peace.spawn_test_unit("settler", 0, here);
    peace.spawn_test_unit("warrior", 1, tile_at(&peace, here, 3, home));
    assert_eq!(
        sheltering().settler_shelters_from_the_war_step(&mut peace, 0, settler),
        None
    );

    let mut far = base.clone();
    far.at_war.insert((0, 1));
    let settler = far.spawn_test_unit("settler", 0, here);
    far.spawn_test_unit(
        "warrior",
        1,
        tile_at(&far, here, WAR_SHELTER_RADIUS + 1, home),
    );
    assert_eq!(
        sheltering().settler_shelters_from_the_war_step(&mut far, 0, settler),
        None
    );

    let mut barbarian = base.clone();
    let barb = barbarian
        .players
        .iter()
        .position(|player| player.is_barbarian)
        .expect("the board seats the barbarians");
    let settler = barbarian.spawn_test_unit("settler", 0, here);
    barbarian.spawn_test_unit("warrior", barb, tile_at(&barbarian, here, 2, home));
    assert_eq!(
        sheltering().settler_shelters_from_the_war_step(&mut barbarian, 0, settler),
        None
    );
}

/// Standing on its own target with the city legal, the Settler is left to
/// found: the city is the shelter.
#[test]
fn a_settler_on_its_foundable_site_is_left_to_found() {
    let (mut game, home, rival) = board();
    game.at_war.insert((0, 1));
    let here = open_tile(&game, home, rival, 5);
    let settler = game.spawn_test_unit("settler", 0, here);
    game.spawn_test_unit("warrior", 1, tile_at(&game, here, 3, home));
    assert!(
        game.can_found_city(settler),
        "the test site must be foundable"
    );
    let mut on = sheltering();
    on.settler_targets.insert(settler, here);
    assert_eq!(
        on.settler_shelters_from_the_war_step(&mut game, 0, settler),
        None
    );
}

/// civvis-20261105T132817Z t16-23: a neighbour's Warrior beside the Settler
/// at peace. Version one shelters; version two leaves the walk alone. At war,
/// version two still shelters.
#[test]
fn version_two_shelters_only_from_a_war() {
    let (base, home, rival) = board();
    let here = open_tile(&base, home, rival, 3);
    let mut two = AdvancedAi::new();
    two.enable_settler_shelters_from_the_war_2();

    let mut peace = base.clone();
    let settler = peace.spawn_test_unit("settler", 0, here);
    peace.spawn_test_unit("warrior", 1, tile_at(&peace, here, 2, home));
    assert_eq!(
        two.settler_shelters_from_the_war_step(&mut peace, 0, settler),
        None
    );

    let mut war = base.clone();
    war.at_war.insert((0, 1));
    let settler = war.spawn_test_unit("settler", 0, here);
    war.spawn_test_unit("warrior", 1, tile_at(&war, here, 3, home));
    assert_eq!(
        two.settler_shelters_from_the_war_step(&mut war, 0, settler),
        Some(true)
    );
}

fn version(n: u32) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    match n {
        2 => ai.enable_settler_shelters_from_the_war_2(),
        _ => ai.enable_settler_shelters_from_the_war_3(),
    }
    ai
}

/// The tile `from_home` tiles out from our capital, nearest the rival.
fn toward_rival(game: &Game, home: Pos, rival: Pos, from_home: i32) -> Pos {
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| game.wdist(*p, home) == from_home && game.city_at(*p).is_none())
        .collect();
    tiles.sort_by_key(|p| (game.wdist(*p, rival), *p));
    tiles[0]
}

/// Version three is a family version: opt-in, and enabling it turns version
/// two off.
#[test]
fn version_three_is_opt_in_and_replaces_version_two() {
    opt_in_off_in_both_controllers("settler-shelters-from-the-war-3", |ai| {
        ai.settler_shelters_from_the_war_3
    });
    let mut ai = AdvancedAi::new();
    ai.enable_settler_shelters_from_the_war_2();
    ai.enable_settler_shelters_from_the_war_3();
    assert!(ai.settler_shelters_from_the_war_3 && !ai.settler_shelters_from_the_war_2);
}

/// Hotseat rhai5-match-20261217T100113Z, TouristTrap t149-t170: the Settler
/// held in Dangeil while "a soldier of player 3 stands 6 tiles away". A war
/// Warrior six tiles out on the rival's side, the site four tiles out on the
/// other: version two holds the Settler in the city, version three lets it
/// walk, and the soldier can reach neither end of the walk.
#[test]
fn version_three_walks_out_away_from_a_soldier_that_cannot_reach_the_walk() {
    let (mut game, home, rival) = board();
    game.at_war.insert((0, 1));
    let settler = game.spawn_test_unit("settler", 0, home);
    let warrior_at = toward_rival(&game, home, rival, WAR_SHELTER_RADIUS);
    game.spawn_test_unit("warrior", 1, warrior_at);
    let site = open_tile(&game, home, rival, 4);
    assert!(
        game.wdist(warrior_at, site) >= 9,
        "the site lies on the far side"
    );

    let mut two = version(2);
    two.settler_targets.insert(settler, site);
    assert_eq!(
        two.settler_shelters_from_the_war_step(&mut game.clone(), 0, settler),
        Some(true),
        "version two holds the Settler in the city"
    );

    let mut three = version(3);
    three.settler_targets.insert(settler, site);
    assert_eq!(
        three.war_soldier_reaching_the_walk(&game, 0, settler, site),
        Some(None)
    );
    assert_eq!(
        three.settler_shelters_from_the_war_step(&mut game, 0, settler),
        None,
        "version three leaves the walk to the routine"
    );
    assert_eq!(
        game.units[&settler].pos, home,
        "the gene itself moved nothing"
    );
    assert_eq!(three.settler_targets.get(&settler), Some(&site));
}

/// Hotseat rhai5-match-20261217T100113Z, TouristTrap t163: the "soldier of
/// player 3" six tiles from Dangeil was a Scottish Caravel. A ship cannot
/// step ashore, so it reaches no stop of a walk on land; version two holds
/// the Settler for it, version three lets it walk. A Warrior on the same
/// tile's distance still reaches.
#[test]
fn version_three_lets_a_settler_walk_past_a_war_ship() {
    let (mut game, home, rival) = board();
    game.at_war.insert((0, 1));
    let settler = game.spawn_test_unit("settler", 0, home);
    let site = open_tile(&game, home, rival, 3);
    let sea = tile_at(&game, site, 2, home);
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    assert!(game.wdist(sea, home) <= WAR_SHELTER_RADIUS);
    let ship = game.spawn_test_unit("caravel", 1, sea);
    game.units.get_mut(&ship).unwrap().pos = sea;

    let mut two = version(2);
    two.settler_targets.insert(settler, site);
    assert_eq!(
        two.settler_shelters_from_the_war_step(&mut game.clone(), 0, settler),
        Some(true),
        "version two holds the Settler for the ship"
    );

    let mut three = version(3);
    three.settler_targets.insert(settler, site);
    assert_eq!(
        three.war_soldier_reaching_the_walk(&game, 0, settler, site),
        Some(None)
    );
    assert_eq!(
        three.settler_shelters_from_the_war_step(&mut game.clone(), 0, settler),
        None,
        "version three walks past the ship"
    );

    let mut ashore = game.clone();
    ashore.remove_unit(ship);
    ashore.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("plains");
    ashore.spawn_test_unit("warrior", 1, sea);
    assert!(matches!(
        three.war_soldier_reaching_the_walk(&ashore, 0, settler, site),
        Some(Some((1, _)))
    ));
}

/// In the open, walking away: version two turns the Settler home, version
/// three lets it walk on, so the two tests agree and it never walks out one
/// turn and back the next.
#[test]
fn version_three_lets_a_settler_in_the_open_walk_on_away_from_the_soldier() {
    let (mut game, home, rival) = board();
    game.at_war.insert((0, 1));
    let here = open_tile(&game, home, rival, 2);
    let settler = game.spawn_test_unit("settler", 0, here);
    game.spawn_test_unit("warrior", 1, toward_rival(&game, home, rival, 3));
    let site = open_tile(&game, home, rival, 6);

    let mut two = version(2);
    two.settler_targets.insert(settler, site);
    assert_eq!(
        two.settler_shelters_from_the_war_step(&mut game.clone(), 0, settler),
        Some(true)
    );
    let mut three = version(3);
    three.settler_targets.insert(settler, site);
    assert_eq!(
        three.settler_shelters_from_the_war_step(&mut game, 0, settler),
        None
    );
}

/// A soldier that can reach the walk still shelters the Settler: a Warrior
/// two tiles from the site, and a Horseman five tiles behind a walk of eight
/// that it outpaces.
#[test]
fn version_three_shelters_from_a_soldier_that_can_reach_the_walk() {
    let (base, home, rival) = board();

    let mut near_site = base.clone();
    near_site.at_war.insert((0, 1));
    let settler = near_site.spawn_test_unit("settler", 0, home);
    let site = open_tile(&near_site, home, rival, 4);
    let warrior_at = tile_at(&near_site, site, 2, home);
    assert!(near_site.wdist(warrior_at, home) <= WAR_SHELTER_RADIUS);
    near_site.spawn_test_unit("warrior", 1, warrior_at);
    let mut three = version(3);
    three.settler_targets.insert(settler, site);
    assert_eq!(
        three.war_soldier_reaching_the_walk(&near_site, 0, settler, site),
        Some(Some((1, near_site.wdist(warrior_at, home))))
    );
    assert_eq!(
        three.settler_shelters_from_the_war_step(&mut near_site, 0, settler),
        Some(true)
    );
    assert_eq!(near_site.units[&settler].pos, home);

    let mut rider = base.clone();
    rider.at_war.insert((0, 1));
    let settler = rider.spawn_test_unit("settler", 0, home);
    let horseman = rider.spawn_test_unit("horseman", 1, toward_rival(&rider, home, rival, 5));
    assert!(rider.unit_max_moves(horseman) >= 4.0);
    let far_site = open_tile(&rider, home, rival, 8);
    let mut three = version(3);
    three.settler_targets.insert(settler, far_site);
    assert_eq!(
        three.settler_shelters_from_the_war_step(&mut rider, 0, settler),
        Some(true),
        "a rider that outpaces the Settler reaches a long walk"
    );
}

/// With no site named yet, version three tests the site the routine's own
/// picker would name: a Warrior beside the city reaches any walk out of it,
/// and a Warrior on the rival's side is judged on the picker's site. At
/// peace it stands aside as version two does.
#[test]
fn version_three_without_a_site_tests_the_pickers_site_and_stands_aside_at_peace() {
    let (base, home, rival) = board();

    let mut beside = base.clone();
    beside.at_war.insert((0, 1));
    let settler = beside.spawn_test_unit("settler", 0, home);
    beside.spawn_test_unit("warrior", 1, toward_rival(&beside, home, rival, 1));
    assert_eq!(
        version(3).settler_shelters_from_the_war_step(&mut beside, 0, settler),
        Some(true)
    );

    let mut across = base.clone();
    across.at_war.insert((0, 1));
    let settler = across.spawn_test_unit("settler", 0, home);
    across.spawn_test_unit(
        "warrior",
        1,
        toward_rival(&across, home, rival, WAR_SHELTER_RADIUS),
    );
    let three = version(3);
    let picked = three
        .best_settler_target(&across, 0, settler, 8, None)
        .map(|(site, _)| site)
        .expect("the open board has a site to name");
    let expected = match three.war_soldier_reaching_the_walk(&across, 0, settler, picked) {
        Some(None) => None,
        _ => Some(true),
    };
    let mut three = three;
    assert_eq!(
        three.settler_shelters_from_the_war_step(&mut across, 0, settler),
        expected
    );
    assert!(
        !three.settler_targets.contains_key(&settler),
        "the gene names no site itself"
    );

    let here = open_tile(&base, home, rival, 3);
    let mut peace = base.clone();
    let settler = peace.spawn_test_unit("settler", 0, here);
    peace.spawn_test_unit("warrior", 1, tile_at(&peace, here, 2, home));
    assert_eq!(
        version(3).settler_shelters_from_the_war_step(&mut peace, 0, settler),
        None
    );
}

#[test]
fn barbarian_shelter_holds_unstacked_settler_and_is_noop_when_off() {
    let mut base = Game::new_full(2, 30, 20, 8_133, 120, 0, true);
    let barb_pid = base.barb_pid.expect("fixture has barbarian player");
    for pid in 0..2 {
        let settler = base
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| base.units[unit].kind == "settler")
            .unwrap();
        let pos = base.units[&settler].pos;
        base.remove_unit(settler);
        base.found_city_for(pid, pos, None);
    }
    for uid in base.units.keys().copied().collect::<Vec<_>>() {
        base.remove_unit(uid);
    }
    let positions: Vec<Pos> = base.map.tiles.keys().copied().collect();
    for position in positions {
        let tile = base.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        base.players[0].explored.insert(position);
    }
    base.barb_camps.clear();
    base.record_contact(0, 1);
    base.current = 0;
    base.turn = 98;
    let home = base.cities[&base.player_city_ids(0)[0]].pos;
    let rival = base.cities[&base.player_city_ids(1)[0]].pos;
    let settler = base.spawn_test_unit("settler", 0, home);
    let raider_pos = toward_rival(&base, home, rival, 2);
    base.spawn_test_unit("warrior", barb_pid, raider_pos);
    base.board_written();

    let mut off = version(3);
    assert!(!off.settler_shelters_from_barbarian_raiders);
    assert_eq!(
        off.settler_shelters_from_the_war_step(&mut base.clone(), 0, settler),
        None,
        "gene off ignores Barbarian raiders"
    );

    let mut on = AdvancedAi::new();
    on.enable_settler_shelters_from_barbarian_raiders();
    assert_eq!(
        on.settler_shelters_from_the_war_step(&mut base.clone(), 0, settler),
        Some(true),
        "standalone gene on holds an unstacked Settler inside its city when a Barbarian raider is within 3 tiles"
    );

    // Stacked with a friendly Warrior: does not need to shelter.
    let mut stacked = base;
    stacked.spawn_test_unit("warrior", 0, home);
    assert_eq!(
        on.settler_shelters_from_the_war_step(&mut stacked, 0, settler),
        None,
        "a stacked military guard frees the Settler to march"
    );
}
