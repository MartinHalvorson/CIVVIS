use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::Ai;
use crate::game::Game;
use crate::name;

/// A flat grassland board of `capitals.len()` empires, every starting unit
/// cleared, the map explored and everyone met, nobody at war, turn 60. (The
/// objective board's test board.)
fn flat_board(seed: u64, capitals: &[Pos]) -> Game {
    let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        game.found_city_for(pid, *pos, None);
    }
    for pid in 0..capitals.len() {
        for other in 0..capitals.len() {
            if pid != other {
                game.players[pid].met.insert(other);
            }
        }
        game.players[pid]
            .explored
            .extend(game.map.tiles.keys().copied());
    }
    game.at_war.clear();
    game.turn = 60;
    game.current = 0;
    game
}

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a.min(b), a.max(b)));
}

fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    refresh(g, uid);
    uid
}

/// A new turn's movement and attack for `uid`.
fn refresh(g: &mut Game, uid: u32) {
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
}

fn gene_on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_shooters_man_the_capital();
    ai
}

/// Our original capital at (10,10), a rival's city at (28,10) and a third
/// major's at (20,18), everyone at peace, every tile within fourteen of our
/// capital in sight.
fn watch_board() -> (Game, Pos) {
    let home = at(10, 10);
    let seed = crate::rng::fixture_seed("SHOOTERSWATCH", 14);
    let mut g = flat_board(seed, &[home, at(28, 10), at(20, 18)]);
    let cid = g.city_at(home).expect("our capital");
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.is_capital = true;
        city.original_owner = 0;
    }
    g.host_observed = Arc::new(g.wdisk(home, 14).into_iter().collect());
    assert_eq!(AdvancedAi::capital_watch_city(&g, 0), Some(cid));
    (g, home)
}

/// A free tile exactly `distance` from `home`, the lowest first, that is
/// also `from_other` or more from `other`.
fn tile_at(g: &Game, home: Pos, distance: i32, other: Pos, from_other: i32) -> Pos {
    let mut ring: Vec<Pos> = g
        .wdisk(home, distance)
        .into_iter()
        .filter(|pos| {
            g.wdist(*pos, home) == distance
                && g.wdist(*pos, other) >= from_other
                && g.unit_ids_at(*pos).is_empty()
                && g.city_at(*pos).is_none()
                && g.map.get(*pos).is_some()
        })
        .collect();
    ring.sort();
    *ring.first().expect("a free tile on the ring")
}

/// The tile `steps` east of `home` along the row.
fn east(home: Pos, g: &Game, steps: i32) -> Pos {
    let mut row: Vec<Pos> = g
        .wdisk(home, steps)
        .into_iter()
        .filter(|pos| g.wdist(*pos, home) == steps && pos.1 == home.1 && pos.0 > home.0)
        .collect();
    row.sort();
    row[0]
}

fn west(home: Pos, g: &Game, steps: i32) -> Pos {
    let mut row: Vec<Pos> = g
        .wdisk(home, steps)
        .into_iter()
        .filter(|pos| g.wdist(*pos, home) == steps && pos.1 == home.1 && pos.0 < home.0)
        .collect();
    row.sort();
    row[0]
}

fn spawn_east(g: &mut Game, kind: &str, pid: usize, home: Pos, steps: i32) -> u32 {
    let pos = east(home, g, steps);
    spawn(g, kind, pid, pos)
}

fn spawn_west(g: &mut Game, kind: &str, pid: usize, home: Pos, steps: i32) -> u32 {
    let pos = west(home, g, steps);
    spawn(g, kind, pid, pos)
}

/// A unit on the lowest free tile `distance` from `home` and `from_other` or
/// more from `other`.
fn spawn_ring(
    g: &mut Game,
    kind: &str,
    pid: usize,
    home: Pos,
    distance: i32,
    other: Pos,
    from_other: i32,
) -> u32 {
    let pos = tile_at(g, home, distance, other, from_other);
    spawn(g, kind, pid, pos)
}

/// Every unit's (id, position, health, owner) and every city's: what a pass
/// that did nothing leaves unchanged.
fn board_print(g: &Game) -> Vec<(u32, Pos, i32, usize)> {
    let mut out: Vec<(u32, Pos, i32, usize)> = g
        .units
        .values()
        .map(|unit| (unit.id, unit.pos, unit.hp, unit.owner))
        .collect();
    out.extend(
        g.cities
            .values()
            .map(|city| (city.id, city.pos, city.hp, city.owner)),
    );
    out.sort();
    out
}

#[test]
fn shooters_man_the_capital_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("shooters-man-the-capital", |ai| ai.shooters_man_the_capital);
}

#[test]
fn off_reads_nothing_and_leaves_the_board() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    spawn_east(&mut g, "catapult", 1, home, 2);
    spawn_east(&mut g, "swordsman", 1, home, 3);
    spawn_west(&mut g, "archer", 0, home, 4);
    let mut ai = AdvancedAi::legacy();
    let before = board_print(&g);
    assert_eq!(ai.shooters_man_reading(&g, 0), None);
    assert!(ai.plan_shooters_man_the_capital(&mut g, 0).is_empty());
    assert_eq!(board_print(&g), before, "legacy leaves the board untouched");
}

#[test]
fn victory_planning_defends_at_war_only_and_legacy_stays_off() {
    let (mut g, home) = watch_board();
    spawn_east(&mut g, "catapult", 1, home, 2);
    spawn_east(&mut g, "swordsman", 1, home, 3);
    let archer = spawn(&mut g, "archer", 0, home);

    // At peace, default victory-planning seats do not pull shooters home,
    // while explicit `shooters-man-the-capital` still watches the engine.
    let mut vp = AdvancedAi::new();
    let mut legacy = AdvancedAi::legacy();
    let before_peace = board_print(&g);
    assert_eq!(vp.shooters_man_reading(&g, 0), None);
    assert!(vp.plan_shooters_man_the_capital(&mut g, 0).is_empty());
    assert_eq!(board_print(&g), before_peace);
    assert!(gene_on().shooters_man_reading(&g, 0).is_some());

    // At war, default victory-planning seats read the siege gun and fire on
    // it, while legacy stays completely off.
    war(&mut g, 0, 1);
    let before_war = board_print(&g);
    assert_eq!(legacy.shooters_man_reading(&g, 0), None);
    assert!(legacy.plan_shooters_man_the_capital(&mut g, 0).is_empty());
    assert_eq!(board_print(&g), before_war);

    let reading = vp
        .shooters_man_reading(&g, 0)
        .expect("victory-planning reads hostile siege gun at war");
    assert!(reading.war);
    assert_eq!(reading.guns.len(), 1);
    let gun = reading.guns[0];
    let held = vp.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    assert!(
        g.units[&gun].hp < 100,
        "victory-planning shoots the siege gun at war"
    );
}

#[test]
fn a_party_at_peace_is_watched_from_two_soldiers() {
    let (mut g, home) = watch_board();
    let ai = gene_on();
    assert_eq!(ai.shooters_man_reading(&g, 0), None, "an empty board");
    spawn_east(&mut g, "swordsman", 1, home, 5);
    assert_eq!(
        ai.shooters_man_reading(&g, 0),
        None,
        "one soldier at peace is a passer-by"
    );
    // A second soldier of ANOTHER major does not make a party.
    let other = spawn_west(&mut g, "swordsman", 2, home, 5);
    assert_eq!(ai.shooters_man_reading(&g, 0), None);
    g.remove_unit(other);
    // A Scout, and a soldier beyond six tiles, are not counted.
    spawn_east(&mut g, "scout", 1, home, 4);
    spawn_east(&mut g, "swordsman", 1, home, 7);
    assert_eq!(ai.shooters_man_reading(&g, 0), None);
    spawn_east(&mut g, "swordsman", 1, home, 6);
    let reading = ai.shooters_man_reading(&g, 0).expect("a party of two");
    assert_eq!(reading.home, home);
    assert!(!reading.war);
    assert_eq!(
        (reading.engines, reading.soldiers, reading.owner),
        (0, 2, 1)
    );
    assert_eq!(reading.wanted, 3, "the party and one more");
    assert!(reading.guns.is_empty(), "nothing to shoot at peace");
    // A declared friend cannot open a war on us.
    let until = g.turn + 30;
    g.players[0].friends_until.insert(1, until);
    g.players[1].friends_until.insert(0, until);
    assert_eq!(ai.shooters_man_reading(&g, 0), None, "a friend's party");
}

#[test]
fn an_engine_at_peace_calls_every_shooter() {
    for engine in ["catapult", "battering_ram", "siege_tower"] {
        let (mut g, home) = watch_board();
        let ai = gene_on();
        let far = spawn_east(&mut g, engine, 1, home, 9);
        assert_eq!(
            ai.shooters_man_reading(&g, 0),
            None,
            "{engine} nine tiles out"
        );
        g.remove_unit(far);
        spawn_east(&mut g, engine, 1, home, 8);
        let reading = ai
            .shooters_man_reading(&g, 0)
            .unwrap_or_else(|| panic!("{engine} eight tiles out is watched"));
        assert!(!reading.war);
        assert_eq!((reading.engines, reading.soldiers), (1, 0));
        assert_eq!(reading.wanted, usize::MAX, "an engine calls everyone");
        assert!(reading.guns.is_empty(), "no target at peace");
    }
}

#[test]
fn the_capital_alone_is_watched_and_only_what_we_see() {
    let (mut g, home) = watch_board();
    let ai = gene_on();
    spawn_east(&mut g, "catapult", 1, home, 3);
    assert!(ai.shooters_man_reading(&g, 0).is_some());
    // Out of sight, nothing is read.
    let mut dark = g.clone();
    dark.host_observed = Arc::new(dark.wdisk(home, 1).into_iter().collect());
    assert_eq!(
        ai.shooters_man_reading(&dark, 0),
        None,
        "an engine we do not see"
    );
    // A capital we took is not the original capital.
    let cid = g.city_at(home).unwrap();
    g.cities.get_mut(&cid).unwrap().original_owner = 1;
    assert_eq!(ai.shooters_man_reading(&g, 0), None);
}

#[test]
fn war_is_watched_from_the_first_soldier_and_a_gun_is_the_target() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let ai = gene_on();
    spawn_east(&mut g, "warrior", 1, home, 6);
    let reading = ai.shooters_man_reading(&g, 0).expect("a soldier at war");
    assert!(reading.war);
    assert_eq!((reading.engines, reading.soldiers), (0, 1));
    assert_eq!(reading.wanted, MAN_GUARD_MIN);
    let gun = spawn_east(&mut g, "catapult", 1, home, 3);
    let reading = ai.shooters_man_reading(&g, 0).expect("a gun at war");
    assert_eq!(reading.guns, vec![gun]);
    assert_eq!(reading.wanted, usize::MAX);
    // A barbarian is no party.
    let (mut g, home) = watch_board();
    if let Some(barb) = g.barb_pid {
        spawn_east(&mut g, "warrior", barb, home, 3);
        spawn_east(&mut g, "warrior", barb, home, 4);
        assert_eq!(ai.shooters_man_reading(&g, 0), None);
    }
}

#[test]
fn the_nearest_free_shooters_are_called() {
    let (mut g, home) = watch_board();
    let ai = gene_on();
    // A party of two: three shooters wanted.
    spawn_east(&mut g, "swordsman", 1, home, 5);
    spawn_east(&mut g, "swordsman", 1, home, 6);
    let far_side = east(home, &g, 6);
    let near = spawn_ring(&mut g, "archer", 0, home, 1, far_side, 6);
    let mid = spawn_ring(&mut g, "crossbowman", 0, home, 3, far_side, 7);
    let out = spawn_ring(&mut g, "archer", 0, home, 5, far_side, 8);
    let farther = spawn_ring(&mut g, "archer", 0, home, 7, far_side, 9);
    // Not shooters of the capital: a Slinger (reach one), a Warrior, a
    // Catapult of ours, and an Archer holding another city of ours.
    spawn_ring(&mut g, "slinger", 0, home, 2, far_side, 6);
    spawn_ring(&mut g, "warrior", 0, home, 2, far_side, 6);
    spawn_ring(&mut g, "catapult", 0, home, 2, far_side, 6);
    let second = tile_at(&g, home, 4, far_side, 8);
    g.found_city_for(0, second, None);
    let garrison = spawn(&mut g, "archer", 0, second);
    let reading = ai.shooters_man_reading(&g, 0).expect("a party");
    assert_eq!(reading.wanted, 3);
    assert_eq!(
        ai.shooters_man_called(&g, 0, &reading),
        vec![near, mid, out],
        "the three nearest shooters"
    );
    // An engine calls every free shooter within twelve tiles, and still
    // not the other city's garrison.
    spawn_east(&mut g, "catapult", 1, home, 8);
    let beyond = spawn_east(&mut g, "archer", 0, home, 13);
    let reading = ai.shooters_man_reading(&g, 0).expect("an engine");
    let called = ai.shooters_man_called(&g, 0, &reading);
    assert_eq!(called, vec![near, mid, out, farther]);
    assert!(!called.contains(&garrison) && !called.contains(&beyond));
}

#[test]
fn at_peace_the_called_shooters_walk_home_and_hold() {
    let (mut g, home) = watch_board();
    let mut ai = gene_on();
    let party = [
        spawn_east(&mut g, "swordsman", 1, home, 5),
        spawn_east(&mut g, "swordsman", 1, home, 6),
    ];
    let far_side = east(home, &g, 6);
    let archers = [
        spawn_ring(&mut g, "archer", 0, home, 4, far_side, 8),
        spawn_ring(&mut g, "archer", 0, home, 5, far_side, 9),
        spawn_ring(&mut g, "archer", 0, home, 6, far_side, 10),
    ];
    let mut distances: Vec<i32> = Vec::new();
    for _ in 0..4 {
        for uid in archers {
            refresh(&mut g, uid);
        }
        let held = ai.plan_shooters_man_the_capital(&mut g, 0);
        assert_eq!(held, archers.into_iter().collect::<BTreeSet<u32>>());
        distances = archers
            .iter()
            .map(|uid| g.wdist(g.units[uid].pos, home))
            .collect();
    }
    assert!(
        distances.iter().all(|distance| *distance <= 1),
        "all three in or beside the City Center after four turns: {distances:?}"
    );
    assert!(
        distances.contains(&0),
        "the empty City Center takes a shooter: {distances:?}"
    );
    for uid in party {
        assert_eq!(g.units[&uid].hp, 100, "nobody is shot at peace");
    }
    // In place, the pass moves nobody.
    for uid in archers {
        refresh(&mut g, uid);
    }
    let before = board_print(&g);
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert_eq!(held.len(), 3, "still held while the watch reads");
    assert_eq!(board_print(&g), before);
}

#[test]
fn a_gun_in_reach_is_shot_before_a_soldier() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let mut ai = gene_on();
    // Our Archer holds the City Center. A Catapult stands two tiles east, and
    // a Warrior at 10 health (a certain kill) stands beside the centre.
    let archer = spawn(&mut g, "archer", 0, home);
    let gun = spawn_east(&mut g, "catapult", 1, home, 2);
    let warrior = spawn_west(&mut g, "warrior", 1, home, 1);
    g.units.get_mut(&warrior).unwrap().hp = 10;
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    assert!(
        g.units[&gun].hp < 100,
        "the Catapult takes the shot: {}",
        g.units[&gun].hp
    );
    assert_eq!(
        g.units.get(&warrior).map(|unit| unit.hp),
        Some(10),
        "the kill on the Warrior is passed over"
    );
    assert_eq!(g.units[&archer].pos, home, "it fired from the centre");
}

// Stockholm, turn 63 of civvis-t12-20261224T194046Z. No walls and
// 20 HP. Two Trebuchets could reduce the city to zero, but only one
// Warrior could enter. The capital watch split its fire.
#[test]
fn a_warrior_landing_at_a_broken_capital_comes_before_the_gun() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let city = g.city_at(home).unwrap();
    g.cities.get_mut(&city).unwrap().hp = 20;
    let archer = spawn(&mut g, "archer", 0, home);
    let gun = spawn_east(&mut g, "trebuchet", 1, home, 2);
    let coast = west(home, &g, 1);
    g.map.tiles.get_mut(&coast).unwrap().terrain = name!("coast");
    let warrior = spawn(&mut g, "warrior", 1, coast);
    g.units.get_mut(&warrior).unwrap().hp = 70;
    assert!(g.is_embarked(&g.units[&warrior]));
    let held = gene_on().plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    assert_eq!(g.units[&archer].pos, home);
    assert!(g.units.get(&warrior).is_none_or(|unit| unit.hp < 70));
    assert_eq!(g.units[&gun].hp, 100);
}

#[test]
fn the_second_shooter_uses_its_shot_before_moving_toward_a_gun() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let city = g.city_at(home).unwrap();
    g.cities.get_mut(&city).unwrap().hp = 20;
    let archer = spawn_west(&mut g, "archer", 0, home, 2);
    let stand = g.units[&archer].pos;
    let gun = spawn_east(&mut g, "catapult", 1, home, 2);
    let attacker = spawn_west(&mut g, "swordsman", 1, home, 1);
    let held = gene_on().plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    assert_eq!(g.units[&archer].pos, stand);
    assert!(g.units[&attacker].hp < 100);
    assert_eq!(g.units[&gun].hp, 100);
}

#[test]
fn after_the_only_taker_falls_the_next_archer_hits_the_gun() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let city = g.city_at(home).unwrap();
    g.cities.get_mut(&city).unwrap().hp = 20;
    spawn(&mut g, "archer", 0, home);
    spawn_east(&mut g, "archer", 0, home, 1);
    let gun = spawn_east(&mut g, "catapult", 1, home, 2);
    let warrior = spawn_west(&mut g, "warrior", 1, home, 1);
    g.units.get_mut(&warrior).unwrap().hp = 1;
    gene_on().plan_shooters_man_the_capital(&mut g, 0);
    assert!(!g.units.contains_key(&warrior));
    assert!(g.units[&gun].hp < 100);
}

#[test]
fn keep_shooting_the_gun_with_walls_health_or_no_melee_threat() {
    for (hp, wall, kind) in [(20, 45, "warrior"), (20, 0, "archer"), (41, 0, "warrior")] {
        let (mut g, home) = watch_board();
        war(&mut g, 0, 1);
        let city = g.city_at(home).unwrap();
        let capital = g.cities.get_mut(&city).unwrap();
        capital.hp = hp;
        capital.wall_hp = wall;
        spawn(&mut g, "archer", 0, home);
        let gun = spawn_east(&mut g, "catapult", 1, home, 2);
        let neighbour = spawn_west(&mut g, kind, 1, home, 1);
        gene_on().plan_shooters_man_the_capital(&mut g, 0);
        assert_eq!(g.units[&neighbour].hp, 100);
        assert!(g.units[&gun].hp < 100);
    }
}

#[test]
fn without_a_gun_in_reach_it_takes_its_best_shot() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let mut ai = gene_on();
    let archer = spawn(&mut g, "archer", 0, home);
    let warrior = spawn_east(&mut g, "warrior", 1, home, 2);
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    assert!(
        g.units.get(&warrior).is_none_or(|unit| unit.hp < 100),
        "the Warrior is shot from the centre"
    );
    assert_eq!(g.units[&archer].pos, home);
}

#[test]
fn a_shooter_takes_a_stand_in_reach_of_the_gun_and_fires() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let mut ai = gene_on();
    // A melee soldier of ours holds the centre, so the stands are the tiles
    // beside it. The Catapult stands two tiles east of the centre.
    spawn(&mut g, "warrior", 0, home);
    let gun_at = east(home, &g, 2);
    let gun = spawn(&mut g, "catapult", 1, gun_at);
    // A stand beside the centre two tiles from the gun, and a start one step
    // from that stand, two from the centre and out of the Archer's reach.
    let stand = g
        .nbrs(home)
        .into_iter()
        .filter(|pos| g.wdist(*pos, gun_at) == 2)
        .min()
        .expect("a stand beside the centre");
    let start = g
        .nbrs(stand)
        .into_iter()
        .filter(|pos| {
            g.wdist(*pos, home) == 2 && g.wdist(*pos, gun_at) == 3 && g.city_at(*pos).is_none()
        })
        .min()
        .expect("a start one step out");
    let archer = spawn(&mut g, "archer", 0, start);
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    let pos = g.units[&archer].pos;
    assert_eq!(g.wdist(pos, home), 1, "it stands beside the City Center");
    assert!(g.wdist(pos, gun_at) <= 2, "with the gun in reach");
    assert!(
        g.units[&gun].hp < 100,
        "and fires the turn it arrives: {}",
        g.units[&gun].hp
    );
}

#[test]
fn a_shooter_far_out_walks_toward_the_capital_at_war() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let mut ai = gene_on();
    spawn_east(&mut g, "catapult", 1, home, 3);
    let start = west(home, &g, 6);
    let archer = spawn(&mut g, "archer", 0, start);
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&archer));
    let distance = g.wdist(g.units[&archer].pos, home);
    assert!(distance < 6, "it walks toward the capital: {distance}");
}

#[test]
fn a_settlers_guard_on_the_centre_fires_from_it_and_is_not_held() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let mut ai = gene_on();
    // The Archer on the centre is linked to the Settler waiting there.
    let archer = spawn(&mut g, "archer", 0, home);
    let settler = spawn(&mut g, "settler", 0, home);
    g.units.get_mut(&archer).unwrap().linked_to = Some(settler);
    g.units.get_mut(&settler).unwrap().linked_to = Some(archer);
    refresh(&mut g, archer);
    assert!(ai.man_guard(&g, archer), "fixture: a civilian's guard");
    let gun = spawn_east(&mut g, "catapult", 1, home, 2);
    let reading = ai.shooters_man_reading(&g, 0).expect("a gun at war");
    assert!(
        ai.shooters_man_called(&g, 0, &reading).is_empty(),
        "a guard is not called"
    );
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.is_empty(), "and not held");
    assert!(
        g.units[&gun].hp < 100,
        "it fires on the gun from the centre: {}",
        g.units[&gun].hp
    );
    assert_eq!(g.units[&archer].pos, home);
    assert_eq!(g.units[&settler].pos, home);
}

#[test]
fn a_siege_member_answers_the_call_only_at_war() {
    let (mut g, home) = watch_board();
    let ai = gene_on();
    let archer = spawn_west(&mut g, "archer", 0, home, 3);
    assert!(ai.man_free_shooter(&g, 0, archer, home, false));
    assert!(ai.man_free_shooter(&g, 0, archer, home, true));
    // A Slinger and a Catapult of ours are no shooters of the capital.
    let slinger = spawn_west(&mut g, "slinger", 0, home, 2);
    let gun = spawn_west(&mut g, "catapult", 0, home, 4);
    for war in [false, true] {
        assert!(!ai.man_free_shooter(&g, 0, slinger, home, war));
        assert!(!ai.man_free_shooter(&g, 0, gun, home, war));
    }
}

/// A whole turn of the seat with the battle planner on: where the three
/// Archers (two, three and three tiles out) end it, the Catapult's health,
/// and the gene's journal lines followed by the board.
fn a_turn(on: bool) -> (Vec<i32>, i32, Vec<String>) {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let gun = spawn_east(&mut g, "catapult", 1, home, 2);
    spawn_east(&mut g, "swordsman", 1, home, 3);
    let far_side = east(home, &g, 3);
    let archers = [
        spawn_ring(&mut g, "archer", 0, home, 2, far_side, 4),
        spawn_ring(&mut g, "archer", 0, home, 3, far_side, 5),
        spawn_ring(&mut g, "archer", 0, home, 3, far_side, 5),
    ];
    let mut ai = if on {
        let mut ai = AdvancedAi::new();
        ai.enable_shooters_man_the_capital();
        ai
    } else {
        AdvancedAi::legacy()
    };
    ai.enable_battle_planner_2();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.take_turn(&mut g, 0);
    let mut notes: Vec<String> = ai
        .base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains("shooters-man-the-capital"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect();
    // Who stands where at the end of the turn, for a failure's message.
    let mut board: Vec<String> = g
        .units
        .values()
        .map(|unit| {
            format!(
                "board: {} of {} at {:?}, {} from the centre, {} moves left",
                unit.kind.as_str(),
                unit.owner,
                unit.pos,
                g.wdist(unit.pos, home),
                unit.moves_left
            )
        })
        .collect();
    board.sort();
    notes.extend(board);
    (
        archers
            .iter()
            .filter_map(|uid| g.units.get(uid))
            .map(|unit| g.wdist(unit.pos, home))
            .collect(),
        g.units.get(&gun).map_or(0, |unit| unit.hp),
        notes,
    )
}

#[test]
fn a_whole_turn_leaves_the_called_shooters_at_the_capital() {
    let (on, _, notes) = a_turn(true);
    assert_eq!(on.len(), 3, "nobody is lost on our own turn");
    assert!(
        notes.iter().any(|note| note.contains("3 called")),
        "the watch read and called all three: {notes:#?}"
    );
    // The seat plans on its own view of the board (remembered terrain, not
    // this fixture's flattened one), so a turn's walk is one tile or two.
    assert!(
        on.iter().zip([2, 3, 3]).all(|(end, start)| *end < start),
        "on, every called shooter ends the turn nearer the centre: {on:?} {notes:#?}"
    );
    assert_eq!(
        notes
            .iter()
            // The nearest reaches the City Center with a shot in hand.
            .filter(|note| note.contains("comes home to the capital")
                || note.contains("takes its stand at the capital"))
            .count(),
        3,
        "each walk is journalled: {notes:#?}"
    );
    let (_, _, quiet) = a_turn(false);
    assert!(
        !quiet.iter().any(|note| note.contains("shooters-man")),
        "off, the gene journals nothing"
    );
    // The same turn twice is the same turn.
    assert_eq!(a_turn(true), a_turn(true));
    assert_eq!(a_turn(false), a_turn(false));
}

fn exposed_second_city() -> (Game, Pos, Pos, u32, u32) {
    let (mut g, home) = watch_board();
    let town = east(home, &g, 5);
    g.found_city_for(0, town, None);
    war(&mut g, 0, 1);
    // The capital sees a party on one side, another soldier is pressing
    // our town from just outside the ordinary watch radius.
    spawn_west(&mut g, "warrior", 1, home, 4);
    spawn_east(&mut g, "warrior", 1, home, 7);
    let guard = spawn(&mut g, "archer", 0, home);
    let spare = spawn_east(&mut g, "archer", 0, home, 3);
    (g, home, town, guard, spare)
}

#[test]
fn only_the_spare_goes_to_the_city_under_attack() {
    let (mut g, home, town, guard, spare) = exposed_second_city();
    let mut ai = gene_on();
    let called = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert_eq!(called, [guard, spare].into_iter().collect());
    assert_eq!(g.units[&guard].pos, home);
    assert_eq!(g.units[&spare].pos, town);
}

#[test]
fn an_exposed_capital_keeps_the_whole_watch() {
    let (g, home, _, guard, spare) = exposed_second_city();
    let ai = gene_on();
    let post = |g: &Game| {
        let reading = ai.shooters_man_reading(g, 0).unwrap();
        let units = ai.shooters_man_called(g, 0, &reading);
        ai.man_relief_post(g, 0, &reading, &units)
    };
    assert_eq!(post(&g).unwrap().0, spare);
    let mut alone = g.clone();
    alone.remove_unit(guard);
    assert_eq!(post(&alone), None);
    let mut close = g.clone();
    spawn_west(&mut close, "warrior", 1, home, 3);
    assert_eq!(post(&close), None);
    let mut siege = g.clone();
    spawn_west(&mut siege, "catapult", 1, home, 5);
    assert_eq!(post(&siege), None);
    let mut damaged = g.clone();
    damaged
        .cities
        .get_mut(&g.city_at(home).unwrap())
        .unwrap()
        .hp -= 1;
    assert_eq!(post(&damaged), None);
}

#[test]
fn distant_enemy_garrison_engine_does_not_recall_active_siege_shooters() {
    // 1. An enemy Catapult defending its own city 7 tiles from our capital
    // does not trigger a capital recall for planning seats, while frozen
    // rivals retain legacy behavior.
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let enemy_city_pos = east(home, &g, 7);
    g.found_city_for(1, enemy_city_pos, None);
    spawn(&mut g, "catapult", 1, enemy_city_pos);
    let ai = gene_on();
    assert_eq!(
        ai.shooters_man_reading(&g, 0),
        None,
        "enemy engine garrisoned in its own city 7 tiles out is defending that city"
    );
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.shooters_man_reading(&g, 0).is_some(),
        "frozen rival chair preserves legacy garrison-engine reading"
    );

    // 2. A lone enemy Catapult in open ground 7 tiles from an undamaged
    // capital calls non-siege home shooters without yanking an active siege
    // member off its assault, until the engine closes within 5 tiles.
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let enemy_city_pos = east(home, &g, 11);
    let enemy_city = g.found_city_for(1, enemy_city_pos, None);
    let distant_gun = spawn_east(&mut g, "catapult", 1, home, 7);
    let home_archer = spawn_west(&mut g, "archer", 0, home, 2);
    let siege_archer = spawn_east(&mut g, "crossbowman", 0, home, 8);
    let mut ai = gene_on();
    ai.retarget(VictoryTarget::Domination);
    ai.enable_siege_train();
    ai.force_groups.push(ForceGroup {
        id: 1,
        domain: ForceDomain::Land,
        units: vec![siege_archer],
        anchor: g.units[&siege_archer].pos,
        objective: g.cities[&enemy_city].pos,
        focus_target: None,
        posture: ForcePosture::Engage,
        readiness: 1.0,
        local_strength_ratio: 2.0,
    });
    ai.sieges.insert(
        enemy_city,
        super::super::siege_train::Siege {
            stage: super::super::siege_train::SiegeStage::Invest,
            entered: g.turn,
            assessed: g.turn,
            taker: None,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    assert!(ai.active_siege_member(&g, 0, siege_archer));

    let reading = ai
        .shooters_man_reading(&g, 0)
        .expect("open-field engine 7 tiles out is still watched");
    let called = ai.shooters_man_called(&g, 0, &reading);
    assert!(
        called.contains(&home_archer),
        "free home shooter still answers"
    );
    assert!(
        !called.contains(&siege_archer),
        "distant unsupported gun 7 tiles out must not yank active siege shooter off its siege"
    );

    // Once the engine closes to 5 tiles, the active siege shooter IS recalled.
    g.relocate(distant_gun, east(home, &g, 5));
    let reading = ai
        .shooters_man_reading(&g, 0)
        .expect("closing engine 5 tiles out is watched");
    let called = ai.shooters_man_called(&g, 0, &reading);
    assert!(
        called.contains(&siege_archer),
        "closing engine within 5 tiles must recall active siege shooter"
    );
    let _ = enemy_city;
}

/// A Catapult in its own city six tiles off is no engine on the march, and no
/// soldier of a party either: with the one Swordsman beside it, it made two.
#[test]
fn a_garrisoned_engine_is_not_counted_as_a_soldier() {
    let (mut g, home) = watch_board();
    war(&mut g, 0, 1);
    let enemy_city_pos = east(home, &g, 6);
    g.found_city_for(1, enemy_city_pos, None);
    spawn(&mut g, "catapult", 1, enemy_city_pos);
    spawn_east(&mut g, "swordsman", 1, home, 5);
    let reading = gene_on().shooters_man_reading(&g, 0).unwrap();
    assert_eq!((reading.engines, reading.soldiers), (0, 1));
}

/// Guarda on turn 31. The Georgian party is closer to the unwalled
/// second city than to Lisbon. A local Archer can take the empty centre.
fn frontier_opening() -> (Game, AdvancedAi, Pos, u32, u32) {
    let (mut g, home) = watch_board();
    g.turn = 31;
    let town = at(14, 10);
    g.found_city_for(0, town, None);
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 100.0), (1, 370.0)]);
    let local = spawn(&mut g, "archer", 0, at(15, 10));
    let other = spawn(&mut g, "archer", 0, at(12, 10));
    spawn(&mut g, "warrior", 1, at(16, 10));
    spawn(&mut g, "archer", 1, at(15, 9));
    assert_eq!(g.cities[&g.city_at(home).unwrap()].owner, 0);
    (g, gene_on(), town, local, other)
}

#[test]
fn an_opening_recall_leaves_one_shooter_inside_the_exposed_city() {
    let (mut g, mut ai, town, local, other) = frontier_opening();
    let called = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(called.contains(&local) && called.contains(&other));
    assert_eq!(g.units[&local].pos, town);
    assert!(g.wdist(g.units[&other].pos, at(10, 10)) <= 1);

    g.turn += 1;
    refresh(&mut g, local);
    refresh(&mut g, other);
    let held = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert!(held.contains(&local), "keep the post while the party stays");
    assert_eq!(g.units[&local].pos, town);

    g.turn += 1;
    refresh(&mut g, local);
    g.players[1].observed_diplomatic_state.clear();
    assert!(!ai.plan_shooters_man_the_capital(&mut g, 0).contains(&local));
}

#[test]
fn a_visible_invasion_can_unlock_archery_before_the_war() {
    let (mut g, mut ai, _, local, other) = frontier_opening();
    g.remove_unit(local);
    g.remove_unit(other);
    g.players[0].techs.clear();
    g.players[0].techs.insert(name!("animal_husbandry"));
    assert_eq!(ai.opening_archery_goal(&g, 0), None);
    ai.base.garrison_under_fire = true;
    assert_eq!(ai.opening_archery_goal(&g, 0), Some(name!("archery")));
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.base.garrison_under_fire = true;
    assert_eq!(religion.opening_archery_goal(&g, 0), None);
    g.players[0].techs.insert(name!("astrology"));
    assert_eq!(religion.opening_archery_goal(&g, 0), Some(name!("archery")));
    g.players[1].observed_diplomatic_state.clear();
    assert_eq!(ai.opening_archery_goal(&g, 0), None);
}

#[test]
fn an_opening_alarm_requires_visible_capturers_and_a_stronger_hostile_major() {
    let (g, ai, town, _, _) = frontier_opening();
    let cid = g.city_at(town).unwrap();
    let alarm = |g: &Game| ai.opening_invasion_at(g, 0, cid, 1);
    assert!(alarm(&g));
    let mut missing = g.clone();
    Arc::make_mut(&mut missing.observed_military_power).clear();
    assert!(!alarm(&missing));
    let mut weak = g.clone();
    Arc::make_mut(&mut weak.observed_military_power).insert(1, 200.0);
    assert!(!alarm(&weak));
    let mut fog = g.clone();
    Arc::make_mut(&mut fog.host_observed).remove(&at(16, 10));
    assert!(!alarm(&fog));
    let mut distant = g.clone();
    let capturer = distant.unit_ids_at(at(16, 10))[0];
    distant.remove_unit(capturer);
    spawn(&mut distant, "warrior", 1, at(18, 10));
    assert!(!alarm(&distant));
    spawn(&mut distant, "archer", 1, at(16, 10));
    assert!(!alarm(&distant), "two ranged units cannot capture");
    let mut walled = g.clone();
    Arc::make_mut(&mut walled.observed_city_max_wall_hp).insert(cid, 100);
    assert!(!alarm(&walled));
    let mut treaty = g.clone();
    treaty.peace_treaties.insert((0, 1), g.turn + 3);
    assert!(!alarm(&treaty));
    let mut peaceful = g.clone();
    peaceful.players[1].observed_diplomatic_state.clear();
    assert!(!alarm(&peaceful));
    war(&mut peaceful, 0, 1);
    assert!(alarm(&peaceful));
}

#[test]
fn a_local_post_never_empties_the_capital_or_displaces_an_existing_guard() {
    let (g, ai, town, local, other) = frontier_opening();
    let reading = ai.shooters_man_reading(&g, 0).unwrap();
    let post = |g: &Game| ai.opening_relief_post(g, 0, &reading, &[local, other]);
    assert_eq!(post(&g), Some((local, town)));
    assert_eq!(ai.opening_relief_post(&g, 0, &reading, &[local]), None);
    let mut damaged = g.clone();
    let capital = g.city_at(reading.home).unwrap();
    damaged.cities.get_mut(&capital).unwrap().hp -= 1;
    assert_eq!(post(&damaged), None);
    let mut fighting = g.clone();
    war(&mut fighting, 0, 1);
    let wartime = ai.shooters_man_reading(&fighting, 0).unwrap();
    assert_eq!(
        ai.opening_relief_post(&fighting, 0, &wartime, &[local, other]),
        None
    );
    let mut occupied = g.clone();
    spawn(&mut occupied, "warrior", 0, town);
    assert_eq!(post(&occupied), None);
    let mut pressure = g.clone();
    spawn(&mut pressure, "warrior", 1, at(11, 10));
    assert_eq!(post(&pressure), None);
    let mut spent = g.clone();
    spent.units.get_mut(&local).unwrap().moves_left = 0.0;
    assert_eq!(post(&spent), None);
    let mut late = g.clone();
    late.players[0].techs.insert(name!("military_science"));
    assert_eq!(post(&late), None);
}
