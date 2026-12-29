use super::*;

fn armor_game() -> (Game, u32, u32) {
    armor_game_with(BaseRuleset::Civ6)
}

fn armor_game_with(base_ruleset: BaseRuleset) -> (Game, u32, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 20, 14, 3_880_001, 300, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".to_string();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.hills = false;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|pos| game.wdisk(**pos, 2).len() == 19)
        .unwrap();
    let robot = game.spawn_unit("giant_death_robot", 1, center);
    let armor = game.spawn_unit("modern_armor", 0, game.nbrs(center)[0]);
    game.at_war.insert(pair(0, 1));
    (game, robot, armor)
}

#[cfg(any())]
fn smart_materials_does_not_increase_gdr_attack_or_nominal_strength() {
    let (mut game, robot, armor) = armor_game();
    let nominal = game.unit_strength(&game.units[&robot], false);
    let melee = game.melee_exchange_strengths(robot, armor).unwrap();
    let ranged = game
        .ranged_strike_strengths(robot, armor, game.units[&armor].pos)
        .unwrap();
    game.players[1]
        .techs
        .insert(crate::name!("smart_materials"));
    assert_eq!(game.unit_strength(&game.units[&robot], false), nominal);
    assert_eq!(game.melee_exchange_strengths(robot, armor).unwrap(), melee);
    assert_eq!(
        game.ranged_strike_strengths(robot, armor, game.units[&armor].pos)
            .unwrap(),
        ranged
    );
}

#[cfg(any())]
fn smart_materials_preserves_ten_strength_against_ground_melee_and_ranged() {
    let (mut game, robot, armor) = armor_game();
    let ranged = game.spawn_unit("machine_gun", 0, game.units[&armor].pos);
    let melee_before = game.melee_exchange_strengths(armor, robot).unwrap();
    let ranged_before = game
        .ranged_strike_strengths(ranged, robot, game.units[&robot].pos)
        .unwrap();
    game.players[1]
        .techs
        .insert(crate::name!("smart_materials"));
    let melee_after = game.melee_exchange_strengths(armor, robot).unwrap();
    let ranged_after = game
        .ranged_strike_strengths(ranged, robot, game.units[&robot].pos)
        .unwrap();
    assert_eq!(melee_after.0, melee_before.0);
    assert_eq!(melee_after.1, melee_before.1 + 10.0);
    assert_eq!(ranged_after.0, ranged_before.0);
    assert_eq!(ranged_after.1, ranged_before.1 + 10.0);
}

#[cfg(any())]
fn smart_materials_does_not_stack_on_dedicated_air_defense() {
    let (mut game, robot, _) = armor_game();
    let before = game.unit_anti_air_strength(&game.units[&robot]);
    game.players[1]
        .techs
        .insert(crate::name!("smart_materials"));
    assert_eq!(game.unit_anti_air_strength(&game.units[&robot]), before);
    game.players[1].techs.insert(crate::name!("robotics"));
    game.players[1].techs.insert(crate::name!("advanced_ai"));
    assert_eq!(
        game.unit_anti_air_strength(&game.units[&robot]),
        before + 40.0
    );
}

#[cfg(any())]
fn advanced_ai_uses_the_rulesets_robot_upgrade_in_air_defense() {
    for (rules, guns, upgrade) in [
        (BaseRuleset::Civ6, 90.0, 40.0),
        (BaseRuleset::Bbg, 120.0, 20.0),
        (BaseRuleset::CplPractice, 120.0, 20.0),
    ] {
        let (mut game, robot, _) = armor_game_with(rules);
        let target = game.units[&robot].pos;
        game.players[1].techs.insert(crate::name!("robotics"));
        let base = game.anti_air_defense(&game.units[&robot], target);
        let attack = game.unit_strength(&game.units[&robot], false);
        assert_eq!(game.anti_air_guns(&game.units[&robot]), guns);
        game.attach_modifier_to_player(1, "gdr_aa_defense_upgrade")
            .unwrap();
        assert_eq!(game.anti_air_guns(&game.units[&robot]), guns + upgrade);
        game.detach_modifier_from_player(1, "gdr_aa_defense_upgrade");
        assert_eq!(game.anti_air_guns(&game.units[&robot]), guns);
        game.players[1].techs.insert(crate::name!("advanced_ai"));
        assert_eq!(
            game.anti_air_guns(&game.units[&robot]),
            guns + upgrade,
            "{rules:?}"
        );
        assert_eq!(
            game.anti_air_defense(&game.units[&robot], target),
            base + upgrade
        );
        assert_eq!(game.unit_strength(&game.units[&robot], false), attack);
    }
}

#[cfg(any())]
fn mobile_sams_use_their_own_anti_air_strength() {
    for (rules, guns) in [
        (BaseRuleset::Civ6, 100.0),
        (BaseRuleset::Bbg, 125.0),
        (BaseRuleset::CplPractice, 125.0),
    ] {
        let (mut game, robot, _) = armor_game_with(rules);
        let target = game.units[&robot].pos;
        game.remove_unit(robot);
        let sam = game.spawn_unit("mobile_sam", 1, target);
        game.players[1].techs.insert(crate::name!("robotics"));
        game.players[1].techs.insert(crate::name!("advanced_ai"));
        assert_eq!(
            game.anti_air_defense(&game.units[&sam], target),
            guns,
            "{rules:?}"
        );
    }
}

#[cfg(any())]
fn smart_materials_does_not_add_armor_to_other_unit_types() {
    let (mut game, _, armor) = armor_game();
    let attacking = game.unit_strength(&game.units[&armor], false);
    let defending = game.unit_strength(&game.units[&armor], true);
    game.players[0]
        .techs
        .insert(crate::name!("smart_materials"));
    assert_eq!(game.unit_strength(&game.units[&armor], false), attacking);
    assert_eq!(game.unit_strength(&game.units[&armor], true), defending);
}

#[cfg(any())]
fn smart_materials_does_not_increase_gdr_melee_city_attack() {
    let (mut game, robot, armor) = armor_game();
    let city = game.found_city_for(0, game.units[&armor].pos, None);
    let before = game.city_melee_exchange_strengths(robot, city).unwrap();
    game.players[1]
        .techs
        .insert(crate::name!("smart_materials"));
    assert_eq!(
        game.city_melee_exchange_strengths(robot, city).unwrap(),
        before
    );
}

/// `CLASS_GIANT_DEATH_ROBOT` is its one tag, and `PROMOTION_CLASS_GIANT_DEATH_ROBOT`
/// its class. Live, it struck two AT Crews and a Modern AT without a bonus.
#[cfg(any())]
fn a_robot_neither_has_nor_meets_what_is_for_melee_units() {
    let (mut game, robot, armor) = armor_game();
    let ring = game.nbrs(game.units[&robot].pos);
    let crew = game.spawn_unit("at_crew", 0, ring[2]);
    let foot = game.spawn_unit("infantry", 1, ring[3]);
    let against = |game: &Game, uid: u32, other: u32, attacking: bool| {
        game.matchup_bonus(uid, &game.units[&other], attacking)
    };
    assert_eq!(against(&game, robot, crew, true), 0.0);
    assert_eq!(against(&game, foot, crew, true), 5.0);

    let spec = game.rules.units["giant_death_robot"].clone();
    assert!(!Game::oligarchy_applies(&spec));
    assert!(Game::oligarchy_applies(&game.rules.units["infantry"]));

    // Thrust and Battlecry name classes the robot is not of.
    let naming = |game: &Game, effect: &str| {
        let found = game
            .rules
            .promotions
            .iter()
            .find(|(_, promotion)| promotion.effects.contains_key(effect));
        *found.unwrap().0
    };
    let thrust = naming(&game, "vs_melee");
    let battlecry = naming(&game, "attack_vs_melee_ranged");
    for (uid, promotion) in [(crew, thrust), (armor, battlecry)] {
        game.units
            .get_mut(&uid)
            .unwrap()
            .promotions
            .insert(promotion);
        assert_eq!(against(&game, uid, robot, true), 0.0, "{promotion}");
        assert!(against(&game, uid, foot, true) > 0.0, "{promotion}");
    }
}

/// `GDR_SIEGE_LASER` ignores the penalty of a shot at a district and
/// `GDR_SIEGE_LASER_RANGE_STR` adds 30; the text calls the shot "100% effective".
#[cfg(any())]
fn the_siege_cannon_is_fully_effective_against_a_city() {
    let (mut game, robot, armor) = armor_game();
    let city = game.found_city_for(0, game.units[&armor].pos, None);
    let base = |game: &Game| game.city_pair_bases(robot, city).unwrap().1;
    let share = |game: &Game| game.ranged_wall_share(&game.units[&robot]);
    let shot = game.ranged_city_strengths(robot, city).unwrap().0;
    let melee = |game: &Game| game.city_pair_bases(robot, city).unwrap().0;
    let blow = |game: &Game| game.city_melee_exchange_strengths(robot, city).unwrap().0;
    assert_eq!((melee(&game), blow(&game)), (130.0, 130.0));
    assert_eq!(base(&game), 120.0 - 17.0);
    assert_eq!(shot, 120.0 - 17.0);
    assert_eq!(share(&game), 0.5);
    game.players[1]
        .techs
        .insert(crate::name!("advanced_power_cells"));
    // `GDR_SIEGE_LASER_RANGE_STR` asks only that the opponent is a district.
    assert_eq!((melee(&game), blow(&game)), (160.0, 160.0));
    assert_eq!(base(&game), 120.0 + 30.0);
    assert_eq!(game.ranged_city_strengths(robot, city).unwrap().0, 150.0);
    assert_eq!(share(&game), 1.0);
    // A ship is no district: the shot at one still loses 17.
    let sea = game.nbrs(game.units[&robot].pos)[4];
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let ship = game.spawn_unit("battleship", 0, sea);
    let at_sea = game.ranged_strike_strengths(robot, ship, sea).unwrap().0;
    assert_eq!(at_sea, 120.0 - 17.0);
}

#[cfg(any())]
fn an_encampments_wall_takes_the_siege_cannon_whole() {
    let struck = |cannon: bool| {
        let (mut game, robot, armor) = armor_game();
        game.remove_unit(armor);
        let near = game.nbrs(game.units[&robot].pos);
        let camp = near[0];
        let center = *game
            .nbrs(camp)
            .iter()
            .find(|pos| game.wdist(**pos, game.units[&robot].pos) == 2)
            .unwrap();
        let city = game.found_city_for(0, center, None);
        for pos in [camp, center] {
            game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city);
        }
        game.map.tiles.get_mut(&camp).unwrap().district = Some(crate::name!("encampment"));
        let held = game.cities.get_mut(&city).unwrap();
        held.districts.insert(crate::name!("encampment"), camp);
        held.buildings.push(crate::name!("walls"));
        held.encampment_hp = 100;
        held.encampment_wall_hp = 100;
        if cannon {
            game.players[1]
                .techs
                .insert(crate::name!("advanced_power_cells"));
        }
        game.current = 1;
        game.do_encampment_ranged(robot, city, camp).unwrap();
        100 - game.cities[&city].encampment_wall_hp
    };
    let (plain, cannon) = (struck(false), struck(true));
    assert!(
        cannon > 2 * plain && plain > 0,
        "{plain} without the cannon and {cannon} with it"
    );
}
