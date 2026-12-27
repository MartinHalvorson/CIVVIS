use super::*;

#[cfg(any())]
fn the_penalty_is_the_unpaid_share_of_twenty() {
    // (paid, needed, what the host's combat preview took off), each the
    // commonest reading for that bill.
    for (paid, needed, penalty) in [
        (0.0, 1.0, 20),
        (0.0, 5.0, 20),
        (2.0, 5.0, 11),
        (2.0, 4.0, 10),
        (3.0, 7.0, 11),
        (5.0, 9.0, 8),
        (4.0, 7.0, 8),
        (3.0, 5.0, 7),
        (4.0, 6.0, 6),
        (3.0, 4.0, 5),
        (4.0, 5.0, 3),
        (4.0, 18.0, 15),
        (4.0, 9.0, 10),
        (1.0, 7.0, 16),
        (5.0, 5.0, 0),
        (9.0, 5.0, 0),
        (0.0, 0.0, 0),
    ] {
        assert_eq!(
            unpaid_fuel_penalty(paid, needed),
            penalty,
            "{paid} of {needed}"
        );
    }
}

/// Each way a unit that burns a resource strikes, and how it is struck.
#[cfg(any())]
fn a_unit_without_fuel_shoots_and_flies_weaker_too() {
    let read = |kind: &str, short: i32| {
        let mut game = Game::new_full(2, 24, 16, 620_519, 250, 2, false);
        for id in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(id);
        }
        game.at_war.insert((0, 1));
        let ours = game.spawn_test_unit(kind, 0, (4, 4));
        let theirs = game.spawn_test_unit("warrior", 1, (5, 4));
        if let Some(fuel) = game.rules.units[kind].requires_resource {
            game.players[0]
                .strategic_resource_shortages
                .insert(fuel, short);
        }
        let shoots = game.unit_ranged_attack_strength(&game.units[&ours]) > 0.0;
        let strikes = if shoots {
            game.ranged_strike_strengths(ours, theirs, (5, 4))
        } else {
            game.melee_exchange_strengths(ours, theirs)
        };
        let struck = game.melee_exchange_strengths(theirs, ours);
        [
            strikes.unwrap().0,
            struck.unwrap().1,
            game.unit_anti_air_strength(&game.units[&ours]),
        ]
    };
    for kind in [
        "tank",
        "artillery",
        "bomber",
        "jet_bomber",
        "battleship",
        "missile_cruiser",
        "giant_death_robot",
    ] {
        let (paid, unpaid) = (read(kind, 0), read(kind, 11));
        for way in 0..3 {
            assert_eq!(paid[way] - unpaid[way], 11.0, "{kind} {way}");
        }
    }
    // Iron is paid once, for the unit.
    assert_eq!(read("swordsman", 11), read("swordsman", 0));
}
