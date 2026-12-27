use super::super::{AdvancedAi, VictoryTarget};
use super::{
    shooter_wall_damage, threatens_our_walls, MIN_WALL_DAMAGE, OPEN_CITY_HP, WALL_GUN_MARGIN,
    WALL_THREAT_DAMAGE_PREMIUM, WALL_THREAT_KILL_PREMIUM,
};
use crate::game::{Action, Game};

/// Two majors at war, each with a city on dry open ground; seat 0's capital
/// walled at full health. Returns the board and the capital's tile.
fn walls() -> (Game, crate::Pos) {
    let mut game = Game::new_full(2, 24, 16, 7_961, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let cid = game.player_city_ids(0)[0];
    game.cities.get_mut(&cid).unwrap().wall_hp = 100;
    let capital = game.cities[&cid].pos;
    (game, capital)
}

/// A free tile exactly `distance` from `from`, off any City Center.
fn free_at(game: &Game, from: crate::Pos, distance: i32) -> crate::Pos {
    game.wdisk(from, distance)
        .into_iter()
        .filter(|pos| {
            game.wdist(*pos, from) == distance
                && game.unit_ids_at(*pos).is_empty()
                && game.city_at(*pos).is_none()
        })
        .min()
        .expect("a free tile at that distance")
}

#[test]
fn a_gun_in_reach_of_our_walls_is_a_threat() {
    let (mut game, capital) = walls();
    let gun = game.spawn_test_unit("catapult", 1, free_at(&game, capital, 2));
    assert!(threatens_our_walls(&game, 0, gun), "in range of the walls");
    let reach = game.unit_attack_range(gun) + WALL_GUN_MARGIN;
    let one_move = game.spawn_test_unit("catapult", 1, free_at(&game, capital, reach));
    assert!(
        threatens_our_walls(&game, 0, one_move),
        "one move from firing"
    );
    let far = game.spawn_test_unit("catapult", 1, free_at(&game, capital, reach + 1));
    assert!(!threatens_our_walls(&game, 0, far), "beyond a move");
    assert!(
        !threatens_our_walls(&game, 1, gun),
        "our own gun is no threat"
    );
    game.at_war.remove(&(0, 1));
    assert!(!threatens_our_walls(&game, 0, gun), "at peace");
}

#[test]
fn a_taker_threatens_only_an_open_city() {
    let (mut game, capital) = walls();
    let cid = game.player_city_ids(0)[0];
    let taker = game.spawn_test_unit("warrior", 1, free_at(&game, capital, 1));
    assert!(
        !threatens_our_walls(&game, 0, taker),
        "walls up, full health"
    );
    game.cities.get_mut(&cid).unwrap().wall_hp = 0;
    assert!(
        !threatens_our_walls(&game, 0, taker),
        "walls down, full health"
    );
    game.cities.get_mut(&cid).unwrap().hp = OPEN_CITY_HP;
    assert!(
        threatens_our_walls(&game, 0, taker),
        "walls down, half its health"
    );
    let shooter = game.spawn_test_unit("archer", 1, free_at(&game, capital, 1));
    assert!(
        !threatens_our_walls(&game, 0, shooter),
        "a shooter takes no city"
    );
    let behind = game.spawn_test_unit("warrior", 1, free_at(&game, capital, 2));
    assert!(!threatens_our_walls(&game, 0, behind), "not yet beside it");
}

#[test]
fn price_the_next_melee_blow_before_the_city_is_at_half_health() {
    let (mut game, capital) = walls();
    game.map.clear_rivers();
    let cid = game.player_city_ids(0)[0];
    let warrior = game.spawn_test_unit("warrior", 1, free_at(&game, capital, 1));
    let tank = game.spawn_test_unit("tank", 1, free_at(&game, capital, 1));
    let mut ai = AdvancedAi::new();
    ai.enable_siege_at_the_walls_dies_first();
    ai.enable_every_shooter_at_the_walls();
    assert!(!ai.wall_threat(&game, 0, tank), "intact walls");
    game.cities.get_mut(&cid).unwrap().wall_hp = 0;
    let weak = ai.wall_threat_scale(&game, 0, warrior);
    let strong = ai.wall_threat_scale(&game, 0, tank);
    assert!(
        weak > 0.0 && weak < strong && strong <= 3.0,
        "{weak}, {strong}"
    );
    assert!(ai.wall_threat(&game, 0, tank));
    assert!(
        ai.wall_threat_premium(&game, 0, tank, 20.0, false)
            > ai.wall_threat_premium(&game, 0, warrior, 20.0, false)
    );
    let mut old = AdvancedAi::legacy();
    old.enable_siege_at_the_walls_dies_first();
    assert!(!old.wall_threat(&game, 0, tank));
    game.cities.get_mut(&cid).unwrap().hp = OPEN_CITY_HP;
    assert!(ai.wall_threat_scale(&game, 0, warrior) >= 1.0);
    assert_eq!(old.wall_threat_scale(&game, 0, warrior), 1.0);
    game.at_war.clear();
    assert!(!ai.wall_threat(&game, 0, tank));
}

#[test]
fn a_taker_two_tiles_away_needs_a_path_and_movement_for_the_blow() {
    let (mut game, capital) = walls();
    game.map.clear_rivers();
    let cid = game.player_city_ids(0)[0];
    game.cities.get_mut(&cid).unwrap().wall_hp = 0;
    let horse = game.spawn_test_unit("horseman", 1, free_at(&game, capital, 2));
    let mut ai = AdvancedAi::new();
    ai.enable_every_shooter_at_the_walls();
    ai.enable_siege_at_the_walls_dies_first();
    assert!(ai.wall_threat(&game, 0, horse), "open ground");
    for pos in game.map.neighbors(capital) {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
    }
    assert!(!ai.wall_threat(&game, 0, horse), "mountain ring");
}

#[test]
fn the_gene_ships_off_and_gates_every_premium() {
    let (mut game, capital) = walls();
    let gun = game.spawn_test_unit("catapult", 1, free_at(&game, capital, 2));
    let off = AdvancedAi::new();
    assert!(!off.siege_at_the_walls_dies_first, "an opt-in ships off");
    assert!(!off.wall_threat(&game, 0, gun));
    assert_eq!(off.wall_threat_premium(&game, 0, gun, 30.0, false), 0.0);
    let mut on_legacy = AdvancedAi::legacy();
    on_legacy.enable_siege_at_the_walls_dies_first();
    assert!(on_legacy.wall_threat(&game, 0, gun));
    assert_eq!(
        on_legacy.wall_threat_premium(&game, 0, gun, 30.0, false),
        30.0 * WALL_THREAT_DAMAGE_PREMIUM
    );
    assert_eq!(
        on_legacy.wall_threat_premium(&game, 0, gun, 0.0, true),
        WALL_THREAT_KILL_PREMIUM
    );
    let mut on = AdvancedAi::new();
    on.enable_siege_at_the_walls_dies_first();
    assert!(on.wall_threat(&game, 0, gun));
    let scale = on.wall_threat_scale(&game, 0, gun);
    assert!(scale > 0.0);
    assert!(
        (on.wall_threat_premium(&game, 0, gun, 30.0, false)
            - 30.0 * WALL_THREAT_DAMAGE_PREMIUM * scale)
            .abs()
            < 1e-9
    );
    assert!(
        (on.wall_threat_premium(&game, 0, gun, 0.0, true) - WALL_THREAT_KILL_PREMIUM * scale).abs()
            < 1e-9
    );
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "siege_at_the_walls_dies_first"));
    super::super::test_support::opt_in_off_in_both_controllers(
        "siege-at-the-walls-dies-first",
        |ai| ai.siege_at_the_walls_dies_first,
    );
}

/// The city's strike: the gun earns the premium, the soldier beside the
/// walls (a full-health city's) does not, and both read the same off.
#[test]
fn the_city_strike_prices_the_gun_first() {
    let (mut game, capital) = walls();
    let cid = game.player_city_ids(0)[0];
    let gun_at = free_at(&game, capital, 2);
    game.spawn_test_unit("catapult", 1, gun_at);
    let raider_at = free_at(&game, capital, 1);
    game.spawn_test_unit("warrior", 1, raider_at);
    let strike = |target| Action::CityStrike { city: cid, target };
    let off = AdvancedAi::new();
    let mut on = AdvancedAi::new();
    on.enable_siege_at_the_walls_dies_first();
    let gun_off = off.defensive_strike_value(&game, 0, &strike(gun_at));
    let gun_on = on.defensive_strike_value(&game, 0, &strike(gun_at));
    assert!(gun_off.is_finite(), "the gun is in the strike's reach");
    assert!(gun_on > gun_off, "{gun_on} > {gun_off}");
    assert_eq!(
        off.defensive_strike_value(&game, 0, &strike(raider_at)),
        on.defensive_strike_value(&game, 0, &strike(raider_at)),
        "a soldier beside walls that stand is priced as before"
    );
    let premium = on.wall_threat_blow_premium(&game, 0, &strike(gun_at));
    assert!(
        (premium - (gun_on - gun_off)).abs() < 1e-6,
        "the ladder's clone reads the same premium: {premium} against {}",
        gun_on - gun_off
    );
    assert_eq!(off.wall_threat_blow_premium(&game, 0, &strike(gun_at)), 0.0);
}

#[test]
fn the_city_strike_gene_ships_off_and_prices_the_gun_alone() {
    let (mut game, capital) = walls();
    let gun = game.spawn_test_unit("catapult", 1, free_at(&game, capital, 2));
    let off = AdvancedAi::new();
    assert!(!off.city_strike_takes_the_gun, "an opt-in ships off");
    let mut on_legacy = AdvancedAi::legacy();
    on_legacy.enable_city_strike_takes_the_gun();
    assert!(
        !on_legacy.wall_threat(&game, 0, gun),
        "the kill plan's reading stays off"
    );
    assert_eq!(
        on_legacy.wall_threat_premium(&game, 0, gun, 0.0, true),
        WALL_THREAT_KILL_PREMIUM,
        "the strike's premium reads either gene"
    );
    let mut on = AdvancedAi::new();
    on.enable_city_strike_takes_the_gun();
    assert!(
        !on.wall_threat(&game, 0, gun),
        "the kill plan's reading stays off"
    );
    let scale = on.wall_threat_scale(&game, 0, gun);
    assert!(
        (on.wall_threat_premium(&game, 0, gun, 0.0, true) - WALL_THREAT_KILL_PREMIUM * scale).abs()
            < 1e-9,
        "victory planning scales the city strike premium by wall damage"
    );
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "city_strike_takes_the_gun"));
    super::super::test_support::opt_in_off_in_both_controllers("city-strike-takes-the-gun", |ai| {
        ai.city_strike_takes_the_gun
    });
}

/// The delegated city loop fires the walls at the first hostile it finds;
/// with the flag it stands aside and the command phase takes the gun.
#[test]
fn the_old_pass_stands_aside_and_the_command_phase_takes_the_gun() {
    let (mut game, capital) = walls();
    let cid = game.player_city_ids(0)[0];
    let gun_at = free_at(&game, capital, 2);
    let gun = game.spawn_test_unit("catapult", 1, gun_at);
    game.spawn_test_unit("warrior", 1, free_at(&game, capital, 1));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_city_strike_takes_the_gun();

    let mut old = game.clone();
    ai.base.city_strikes_left_to_the_planner = false;
    ai.base.cities(&mut old, 0);
    assert!(old.cities[&cid].struck, "the old pass fires the walls");

    let mut board = game.clone();
    ai.base.city_strikes_left_to_the_planner = true;
    ai.base.cities(&mut board, 0);
    assert!(!board.cities[&cid].struck, "the old pass stands aside");
    let hp = board.units[&gun].hp;
    ai.advanced_city_strikes(&mut board, 0);
    assert!(board.cities[&cid].struck, "the command phase fires");
    assert!(
        board.units.get(&gun).is_none_or(|unit| unit.hp < hp),
        "and takes the gun"
    );
}

/// `every-shooter-at-the-walls`: a Field Cannon in reach of our walls is a
/// wall threat priced by the damage its blow would do; off it is none.
#[test]
fn every_shooter_is_priced_by_its_city_damage() {
    let (mut game, capital) = walls();
    let cannon = game.spawn_test_unit("field_cannon", 1, free_at(&game, capital, 2));
    let gun = game.spawn_test_unit("catapult", 1, free_at(&game, capital, 2));
    let far = game.spawn_test_unit("field_cannon", 1, free_at(&game, capital, 4));
    let legacy = AdvancedAi::legacy();
    assert_eq!(
        legacy.wall_threat_scale(&game, 0, cannon),
        0.0,
        "legacy: no gun"
    );
    assert_eq!(legacy.wall_threat_scale(&game, 0, gun), 1.0);
    let vp = AdvancedAi::new();
    assert!(
        vp.wall_threat_scale(&game, 0, cannon) > 0.0,
        "victory planning prices every shooter by its wall damage"
    );
    let mut on = AdvancedAi::legacy();
    on.enable_every_shooter_at_the_walls();
    let walled = shooter_wall_damage(&game, 0, cannon);
    assert!(walled >= MIN_WALL_DAMAGE, "{walled}");
    assert!(on.wall_threat_scale(&game, 0, cannon) > 0.0);
    assert!(on.wall_threat_scale(&game, 0, gun) > 0.0);
    assert_eq!(on.wall_threat_scale(&game, 0, far), 0.0, "beyond a move");
    assert_eq!(
        vp.wall_threat_scale(&game, 0, cannon),
        on.wall_threat_scale(&game, 0, cannon),
        "victory planning matches explicit gene activation"
    );
    let cid = game.player_city_ids(0)[0];
    game.cities.get_mut(&cid).unwrap().wall_hp = 0;
    assert!(
        shooter_wall_damage(&game, 0, cannon) > walled,
        "standing walls halve a shooter's blow"
    );
    super::super::test_support::opt_in_off_in_both_controllers(
        "every-shooter-at-the-walls",
        |ai| ai.every_shooter_at_the_walls,
    );
}

#[test]
fn warships_at_the_walls_gene_ships_off_and_prices_naval_bombarders_and_takers() {
    let (mut game, capital) = walls();
    let cid = game.player_city_ids(0)[0];
    let sea_adj = free_at(&game, capital, 1);
    let sea_range = free_at(&game, capital, 2);
    let land_adj = game
        .wdisk(capital, 1)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, capital) == 1
                && *pos != sea_adj
                && game.unit_ids_at(*pos).is_empty()
                && game.city_at(*pos).is_none()
        })
        .expect("a second adjacent tile");
    for water in [sea_adj, sea_range] {
        let tile = game.map.tiles.get_mut(&water).expect("water tile");
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.hills = false;
    }
    game.board_written();

    let frigate = game.spawn_test_unit("frigate", 1, sea_range);
    let ironclad = game.spawn_test_unit("ironclad", 1, sea_adj);
    let _warrior = game.spawn_test_unit("warrior", 1, land_adj);

    let mut off = AdvancedAi::new();
    off.enable_siege_at_the_walls_dies_first();
    off.enable_every_shooter_at_the_walls();
    assert!(!off.warships_at_the_walls_die_first, "opt-in ships off");
    assert_eq!(off.wall_threat_scale(&game, 0, frigate), 0.0);
    assert_eq!(off.wall_threat_scale(&game, 0, ironclad), 0.0);
    assert!(!off.wall_threat(&game, 0, frigate));

    let mut on = off.clone();
    on.enable_warships_at_the_walls_die_first();
    assert!(
        on.wall_threat(&game, 0, frigate),
        "ranged warship in range of coastal walls is a wall threat"
    );
    assert!(
        on.wall_threat_scale(&game, 0, frigate) > 0.0,
        "frigate receives positive wall-threat scale"
    );
    assert_eq!(
        on.wall_threat_scale(&game, 0, ironclad),
        0.0,
        "melee warship is no taker while walls stand"
    );

    let strike_frigate = Action::CityStrike {
        city: cid,
        target: sea_range,
    };
    let strike_warrior = Action::CityStrike {
        city: cid,
        target: land_adj,
    };
    let frigate_off = off.defensive_strike_value(&game, 0, &strike_frigate);
    let frigate_on = on.defensive_strike_value(&game, 0, &strike_frigate);
    assert!(
        frigate_on > frigate_off,
        "city strike prices the bombarding frigate higher: {frigate_on} > {frigate_off}"
    );
    assert_eq!(
        off.defensive_strike_value(&game, 0, &strike_warrior),
        on.defensive_strike_value(&game, 0, &strike_warrior),
        "landed soldier beside standing walls is unchanged"
    );

    // Once walls fall and city HP drops to OPEN_CITY_HP, the adjacent Ironclad
    // becomes an immediate coastal capture threat (`threatens_our_walls_in`
    // and legacy `wall_threat_scale` without `every-shooter-at-the-walls`).
    let city = game.cities.get_mut(&cid).unwrap();
    city.wall_hp = 0;
    city.hp = OPEN_CITY_HP;
    let mut legacy_off = AdvancedAi::legacy();
    legacy_off.enable_siege_at_the_walls_dies_first();
    let mut legacy_on = legacy_off.clone();
    legacy_on.enable_warships_at_the_walls_die_first();
    assert_eq!(legacy_off.wall_threat_scale(&game, 0, ironclad), 0.0);
    assert_eq!(
        legacy_on.wall_threat_scale(&game, 0, ironclad),
        1.0,
        "melee warship beside open coastal city gets full taker priority"
    );
    assert!(
        on.wall_threat_scale(&game, 0, ironclad) >= 1.0,
        "melee warship beside open coastal city holds at least taker floor 1.0"
    );

    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "warships_at_the_walls_die_first"));
    super::super::test_support::opt_in_off_in_both_controllers(
        "warships-at-the-walls-die-first",
        |ai| ai.warships_at_the_walls_die_first,
    );
}

#[test]
fn ram_and_tower_supported_melee_and_fast_cavalry_takers_threaten_walls() {
    let (mut game, capital) = walls();
    let cid = game.player_city_ids(0)[0];
    game.cities.get_mut(&cid).unwrap().buildings = vec![crate::name!("walls")];
    let melee_pos = free_at(&game, capital, 1);
    let swordsman = game.spawn_test_unit("swordsman", 1, melee_pos);
    assert!(
        !threatens_our_walls(&game, 0, swordsman),
        "unsupported melee beside Ancient Walls is not a wall threat"
    );

    let ram_pos = free_at(&game, capital, 1);
    let ram = game.spawn_test_unit("battering_ram", 1, ram_pos);
    assert!(
        threatens_our_walls(&game, 0, swordsman),
        "Battering Ram turns adjacent melee into a wall threat against Ancient Walls"
    );

    game.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("medieval_walls"));
    assert!(
        !threatens_our_walls(&game, 0, swordsman),
        "Medieval Walls neutralize a Battering Ram"
    );
    game.remove_unit(ram);
    game.spawn_test_unit("siege_tower", 1, ram_pos);
    assert!(
        threatens_our_walls(&game, 0, swordsman),
        "Siege Tower bypasses Medieval Walls for adjacent melee"
    );

    // Fast cavalry two tiles off an open dying city can capture next turn.
    game.cities.get_mut(&cid).unwrap().wall_hp = 0;
    game.cities.get_mut(&cid).unwrap().hp = OPEN_CITY_HP;
    let horseman = game.spawn_test_unit("horseman", 1, free_at(&game, capital, 2));
    let warrior = game.spawn_test_unit("warrior", 1, free_at(&game, capital, 2));
    assert!(
        threatens_our_walls(&game, 0, horseman),
        "fast cavalry two tiles from an open dying city threatens capture"
    );
    assert!(
        !threatens_our_walls(&game, 0, warrior),
        "two-move infantry two tiles away cannot capture on its next turn"
    );
}

#[test]
fn city_strike_prefers_wounded_finish_setup_and_ranged_glass_cannons() {
    let (mut game, capital) = walls();
    let cid = game.player_city_ids(0)[0];
    let full_pos = free_at(&game, capital, 2);
    let full = game.spawn_test_unit("warrior", 1, full_pos);
    let wounded_pos = free_at(&game, capital, 2);
    let wounded = game.spawn_test_unit("warrior", 1, wounded_pos);
    game.units.get_mut(&wounded).unwrap().hp = 55;
    let ai = AdvancedAi::new();
    let full_score = ai.defensive_strike_value(
        &game,
        0,
        &Action::CityStrike {
            city: cid,
            target: full_pos,
        },
    );
    let wounded_score = ai.defensive_strike_value(
        &game,
        0,
        &Action::CityStrike {
            city: cid,
            target: wounded_pos,
        },
    );
    assert!(
        wounded_score > full_score,
        "softening into finish range ({wounded_score}) must beat chipping full-HP ({full_score})"
    );
    game.remove_unit(full);
    game.remove_unit(wounded);

    // Equal-era ranged glass cannon (Archer: 15 def / 25 ranged) vs melee
    // (Warrior: 20 def / 20 melee): Archer's threat strength and fragile
    // defense make it the higher-value city strike target.
    let archer_pos = free_at(&game, capital, 2);
    game.spawn_test_unit("archer", 1, archer_pos);
    let warrior_pos = free_at(&game, capital, 2);
    game.spawn_test_unit("warrior", 1, warrior_pos);
    let archer_score = ai.defensive_strike_value(
        &game,
        0,
        &Action::CityStrike {
            city: cid,
            target: archer_pos,
        },
    );
    let warrior_score = ai.defensive_strike_value(
        &game,
        0,
        &Action::CityStrike {
            city: cid,
            target: warrior_pos,
        },
    );
    assert!(
        archer_score > warrior_score,
        "higher-threat ranged shooter ({archer_score}) must outrank melee ({warrior_score})"
    );
}
