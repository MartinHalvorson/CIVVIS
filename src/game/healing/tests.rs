use super::*;

/// One civilization with a city, every technology and no strategic resource
/// on its land, so the Oil stockpile is exactly what a test puts there.
fn fuel_game() -> (Game, Pos) {
    let mut game = Game::new_full(2, 24, 16, 912_447, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        let techs = game.rules.techs.keys().cloned().collect();
        game.players[pid].techs = techs;
        for city in game.player_city_ids(pid) {
            for position in game.cities[&city].owned_tiles.clone() {
                let tile = game.map.tiles.get_mut(&position).unwrap();
                tile.resource = None;
                tile.improvement = None;
                tile.pillaged = false;
            }
        }
    }
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let city = game.player_city_ids(0)[0];
    let pos = game.cities[&city].pos;
    (game, pos)
}

fn wounded(game: &mut Game, kind: &str, pos: Pos) -> u32 {
    let uid = game.spawn_unit(kind, 0, pos);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.hp = 50;
    unit.acted = false;
    uid
}

fn set_oil(game: &mut Game, amount: f64) {
    game.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), amount);
}

#[cfg(any())]
fn a_unit_on_an_empty_fuel_stockpile_does_not_heal() {
    let (mut game, pos) = fuel_game();
    let tank = wounded(&mut game, "tank", pos);
    let warrior = wounded(&mut game, "warrior", pos);
    let garrison = game.unit_heal_rate(warrior);
    assert!(garrison > 0, "the control unit heals in its own city");

    set_oil(&mut game, 0.0);
    assert!(game.unit_fuel_starved(&game.units[&tank]));
    assert_eq!(game.unit_heal_rate(tank), 0, "no Oil, no healing");
    assert_eq!(game.unit_heal_rate(warrior), garrison);

    set_oil(&mut game, 0.5);
    assert_eq!(game.unit_heal_rate(tank), 0, "less than one is still empty");

    set_oil(&mut game, MIN_STOCKPILE_FOR_UNIT_HEALING);
    assert!(!game.unit_fuel_starved(&game.units[&tank]));
    assert_eq!(
        game.unit_heal_rate(tank),
        garrison,
        "one Oil heals at the full rate"
    );
}

#[cfg(any())]
fn the_turn_heals_only_on_what_the_stockpile_holds_after_upkeep() {
    let (mut game, pos) = fuel_game();
    let tanks = [
        wounded(&mut game, "tank", pos),
        wounded(&mut game, "tank", pos),
    ];
    // Two Oil pays both tanks' upkeep and leaves nothing: neither heals.
    set_oil(&mut game, 2.0);
    game.begin_turn(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 0.0);
    for tank in tanks {
        assert_eq!(game.units[&tank].hp, 50, "the upkeep emptied the stockpile");
    }

    // Three pays both and leaves one: both heal.
    for tank in tanks {
        game.units.get_mut(&tank).unwrap().acted = false;
    }
    set_oil(&mut game, 3.0);
    let rate = game.unit_heal_rate(tanks[0]);
    assert!(rate > 0);
    game.begin_turn(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 1.0);
    for tank in tanks {
        assert_eq!(game.units[&tank].hp, 50 + rate);
    }
}

#[cfg(any())]
fn waived_upkeep_still_heals_but_an_empty_iron_stockpile_blocks_recovery() {
    let (mut game, pos) = fuel_game();
    set_oil(&mut game, 0.0);
    let gifted = wounded(&mut game, "tank", pos);
    game.units.get_mut(&gifted).unwrap().free_upkeep = true;
    assert!(!game.unit_fuel_starved(&game.units[&gifted]));
    assert!(game.unit_heal_rate(gifted) > 0);

    let iron = crate::name!("iron");
    game.players[0].strategic_resources.insert(iron, 0.0);
    let warrior = wounded(&mut game, "warrior", pos);
    let healthy_rate = game.unit_heal_rate(warrior);
    assert!(healthy_rate > 0);
    for kind in ["man_at_arms", "knight"] {
        let uid = wounded(&mut game, kind, pos);
        assert_eq!(
            game.rules.units[&game.units[&uid].kind].resource_maintenance,
            0.0
        );
        for stock in [0.0, 0.5, 1.0, 2.0] {
            game.players[0].strategic_resources.insert(iron, stock);
            let expected = if stock < 1.0 { 0 } else { healthy_rate };
            assert_eq!(
                game.unit_heal_rate(uid),
                expected,
                "{kind} with {stock} Iron"
            );
            assert_eq!(game.unit_heal_rate_at(uid, pos), expected);
            assert_eq!(game.unit_heal_rate(warrior), healthy_rate);
        }
    }
}

#[cfg(any())]
fn the_first_iron_income_can_only_heal_next_turn() {
    let (mut game, pos) = fuel_game();
    let iron = crate::name!("iron");
    game.players[0].strategic_resources.insert(iron, 0.0);
    let city = game.player_city_ids(0)[0];
    let deposit = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|p| **p != pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&deposit).unwrap();
    tile.resource = Some(iron);
    tile.improvement = Some(crate::name!("mine"));
    game.board_written();
    let uid = wounded(&mut game, "man_at_arms", pos);
    let survivor = wounded(&mut game, "warrior", pos);
    assert_eq!(game.strategic_resource_rate(0, "iron"), 2.0);
    game.begin_turn(0);
    assert_eq!(game.strategic_stockpile(0, iron), 2.0);
    assert_eq!(game.units[&uid].hp, 50);
    assert!(game.units[&survivor].hp > 50);
    let rate = game.unit_heal_rate(uid);
    assert!(rate > 0);
    game.begin_turn(0);
    assert_eq!(game.units[&uid].hp, 50 + rate);
    assert_eq!(game.strategic_stockpile(0, iron), 4.0);
}

#[cfg(any())]
fn iron_recovery_preserves_exemptions_and_other_rules() {
    let (mut game, pos) = fuel_game();
    let knight = wounded(&mut game, "knight", pos);
    let iron = crate::name!("iron");
    game.players[0].strategic_resources.insert(iron, 0.0);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("horses"), 10.0);
    assert_eq!(game.unit_heal_rate(knight), 0, "Horses cannot replace Iron");

    game.units.get_mut(&knight).unwrap().free_upkeep = true;
    assert!(game.unit_heal_rate(knight) > 0);
    game.units.get_mut(&knight).unwrap().free_upkeep = false;
    game.observed_by = Some(1);
    assert!(
        game.unit_heal_rate(knight) > 0,
        "private stock on a rival view"
    );
    game.observed_by = Some(0);
    assert_eq!(game.unit_heal_rate(knight), 0);
    game.observed_by = None;
    game.base_ruleset = BaseRuleset::Bbg;
    assert!(game.unit_heal_rate(knight) > 0);
    game.base_ruleset = BaseRuleset::Civ6;
    game.map_script = MapScript::Battlefield;
    game.tactics.heal = true;
    assert!(game.unit_heal_rate(knight) > 0);
}

#[cfg(any())]
fn buying_one_iron_restores_recovery_after_a_same_material_upgrade() {
    let (mut game, pos) = fuel_game();
    let iron = crate::name!("iron");
    game.players[0].civ = "India".into();
    game.players[0].techs.clear();
    game.players[0].techs.insert(crate::name!("iron_working"));
    game.players[0].techs.insert(crate::name!("apprenticeship"));
    game.players[0].gold = 500.0;
    game.players[0].strategic_resources.insert(iron, 0.0);
    game.players[1].strategic_resources.insert(iron, 2.0);
    let uid = wounded(&mut game, "swordsman", pos);
    assert_eq!(game.unit_gold_upgrade_offer(0, uid).unwrap().2, 0.0);
    game.apply(0, &Action::UpgradeUnit { unit: uid }).unwrap();
    assert_eq!(game.units[&uid].kind, "man_at_arms");
    assert_eq!(game.unit_heal_rate(uid), 0);
    game.record_contact(0, 1);
    let mut goods = DealItems::default();
    goods.resources.insert("iron".into(), 1);
    let payment = DealItems {
        gold: 24.0,
        ..Default::default()
    };
    game.do_trade(1, 0, &goods, &payment).unwrap();
    assert_eq!(game.strategic_resource_rate(0, "iron"), 0.0);
    let rate = game.unit_heal_rate(uid);
    assert!(rate > 0);
    game.units.get_mut(&uid).unwrap().acted = false;
    game.begin_turn(0);
    assert_eq!(game.units[&uid].hp, 50 + rate);
    assert_eq!(game.strategic_stockpile(0, iron), 1.0);
}

#[cfg(any())]
fn twilight_valor_heals_nobody_outside_our_own_land() {
    let (mut game, home) = fuel_game();
    let rival = game.cities[&game.player_city_ids(1)[0]].pos;
    let wild = game
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .unwrap();
    let abroad = game
        .nbrs(rival)
        .into_iter()
        .find(|pos| game.healing_location(0, *pos) == HealingLocation::EnemyTerritory)
        .unwrap();
    let soldier = wounded(&mut game, "warrior", home);
    let rates = |game: &Game| [home, wild, abroad].map(|pos| game.unit_heal_rate_at(soldier, pos));
    let before = rates(&game);
    assert!(before.iter().all(|rate| *rate > 0), "{before:?}");

    game.players[0].age = "dark".to_string();
    game.players[0]
        .policies
        .insert(crate::name!("twilight_valor"));
    assert_eq!(rates(&game), [before[0], 0, 0]);
}

#[cfg(any())]
fn a_land_unit_at_sea_heals_at_the_lands_rate_at_home() {
    let (mut game, home) = fuel_game();
    let shore = game.nbrs(home)[0];
    game.map.tiles.get_mut(&shore).unwrap().terrain = crate::name!("coast");
    let soldier = wounded(&mut game, "warrior", shore);
    let ship = wounded(&mut game, "galley", shore);
    assert_eq!(game.unit_heal_rate(soldier), 15);
    assert_eq!(game.unit_heal_rate(ship), 20);

    // On a Harbor's tile as well, where a land unit ashore would heal 20.
    game.map.tiles.get_mut(&shore).unwrap().district = Some(crate::name!("harbor"));
    assert_eq!(game.unit_heal_rate(soldier), 15);
}
