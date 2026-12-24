use super::*;

const CAPITAL: Pos = (15, 14);
const OUTSIDE: Pos = (15, 15);

fn ulundi_formation(native: bool) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 40, 24, 105_841, 250, 0, false);
    for id in game.player_unit_ids(0) {
        game.remove_unit(id);
    }
    for p in [CAPITAL, OUTSIDE] {
        let tile = game.map.tiles.get_mut(&p).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    game.place_city(0, CAPITAL, None);
    game.players[0].civ = "Zulu".into();
    for civic in ["mercenaries", "nationalism", "mobilization"] {
        game.players[0].civics.insert(Name::new(civic));
    }
    if native {
        game.host_observed = Arc::new([CAPITAL, OUTSIDE].into_iter().collect());
    }
    let actor = game.spawn_test_unit("impi", 0, OUTSIDE);
    let target = game.spawn_test_unit("impi", 0, CAPITAL);
    (game, actor, target)
}

#[cfg(any())]
fn native_ulundi_corps_does_not_invent_a_city_garrison() {
    // Verified native T9 20261203T105841Z t111f0->f1. The outside Impi
    // issued FORM_CORPS to the one in Ulundi and stayed on its outside tile.
    let (mut game, actor, target) = ulundi_formation(true);
    let outside = game.units.get_mut(&actor).unwrap();
    outside.hp = 52;
    outside.xp = 5;
    game.apply(
        0,
        &Action::CombineUnits {
            unit: actor,
            with: target,
        },
    )
    .unwrap();

    assert!(game.units.get(&target).is_none());
    let corps = &game.units[&actor];
    assert_eq!(
        (corps.pos, corps.formation, corps.hp, corps.xp),
        (OUTSIDE, 1, 76, 5)
    );
    assert_eq!(game.unit_ids_at(OUTSIDE), &[actor]);
    assert!(game.unit_ids_at(CAPITAL).is_empty());
}

#[cfg(any())]
fn native_capital_actor_can_keep_its_plot_and_inherit_the_better_experience() {
    let (mut game, outside, centre) = ulundi_formation(true);
    let experienced = game.units.get_mut(&outside).unwrap();
    experienced.xp = 26;
    experienced.level = 2;
    experienced.promotions.insert(crate::name!("thrust"));
    game.apply(
        0,
        &Action::CombineUnits {
            unit: centre,
            with: outside,
        },
    )
    .unwrap();

    assert!(game.units.get(&outside).is_none());
    let corps = &game.units[&centre];
    assert_eq!(
        (corps.pos, corps.formation, corps.xp, corps.level),
        (CAPITAL, 1, 26, 2)
    );
    assert!(corps.promotions.contains(&crate::name!("thrust")));
    assert_eq!(game.unit_ids_at(CAPITAL), &[centre]);
}

#[cfg(any())]
fn native_army_stays_on_the_actor_even_when_the_target_is_a_veteran_corps() {
    let (mut game, actor, target) = ulundi_formation(true);
    let corps = game.units.get_mut(&target).unwrap();
    corps.formation = 1;
    // Native Shaka 20261203T082234Z t182: full single plus 7 HP corps.
    corps.hp = 7;
    corps.xp = 4;
    game.apply(
        0,
        &Action::CombineUnits {
            unit: actor,
            with: target,
        },
    )
    .unwrap();

    assert!(game.units.get(&target).is_none());
    let army = &game.units[&actor];
    assert_eq!(
        (army.pos, army.formation, army.hp, army.xp),
        (OUTSIDE, 2, 54, 4)
    );
    assert_eq!((army.moves_left, army.attacks_left), (0.0, 0));
}

#[cfg(any())]
fn standalone_formation_retains_the_veteran_on_the_selected_target_plot() {
    let (mut game, actor, target) = ulundi_formation(false);
    game.units.get_mut(&actor).unwrap().xp = 20;
    game.apply(
        0,
        &Action::CombineUnits {
            unit: actor,
            with: target,
        },
    )
    .unwrap();

    assert!(game.units.get(&target).is_none());
    assert_eq!(game.units[&actor].pos, CAPITAL);
    assert_eq!(game.units[&actor].xp, 20);
    assert_eq!(game.unit_ids_at(CAPITAL), &[actor]);
}

#[cfg(any())]
fn native_corps_rounds_half_health_up() {
    let (mut game, actor, target) = ulundi_formation(true);
    game.units.get_mut(&actor).unwrap().hp = 93;
    game.apply(
        0,
        &Action::CombineUnits {
            unit: actor,
            with: target,
        },
    )
    .unwrap();
    assert_eq!(game.units[&actor].hp, 97);
}

#[cfg(any())]
fn standalone_army_still_weights_health_by_constituent_count() {
    let (mut game, actor, target) = ulundi_formation(false);
    game.units.get_mut(&actor).unwrap().xp = 20;
    let corps = game.units.get_mut(&target).unwrap();
    corps.formation = 1;
    corps.hp = 7;
    game.apply(
        0,
        &Action::CombineUnits {
            unit: actor,
            with: target,
        },
    )
    .unwrap();
    let army = &game.units[&actor];
    assert_eq!((army.pos, army.formation, army.hp), (CAPITAL, 2, 38));
}
