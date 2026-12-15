use super::*;

fn unit_matchup(foe: &str) -> (Game, u32, u32) {
    let (mut game, city, _, _) = super::super::defending_district_tests::fixture();
    let first = game.cities[&city].pos;
    let second = game.nbrs(first)[0];
    let gaesatae = game.spawn_test_unit("gaesatae", 0, first);
    let opponent = game.spawn_test_unit(foe, 1, second);
    (game, gaesatae, opponent)
}

fn as_warrior(mut game: Game, uid: u32) -> Game {
    game.units.get_mut(&uid).unwrap().kind = crate::name!("warrior");
    game
}

#[cfg(any())]
fn gaesatae_melee_exchange_uses_the_printed_unit_strength_not_health() {
    for (foe, expected) in [("swordsman", 10.0), ("warrior", 0.0), ("archer", 0.0)] {
        // The Archer's ranged strength (25) is higher than 20,
        // but its printed melee strength (15) is not.
        let (mut g, gaesatae, opponent) = unit_matchup(foe);
        g.units.get_mut(&opponent).unwrap().hp = 10;
        let stock = as_warrior(g.clone(), gaesatae);

        let (attack, target) = g.melee_exchange_strengths(gaesatae, opponent).unwrap();
        let (old_attack, old_target) = stock.melee_exchange_strengths(gaesatae, opponent).unwrap();
        assert_eq!(
            (attack - old_attack, target - old_target),
            (expected, 0.0),
            "{foe}"
        );

        let (attack, target) = g.melee_exchange_strengths(opponent, gaesatae).unwrap();
        let (old_attack, old_target) = stock.melee_exchange_strengths(opponent, gaesatae).unwrap();
        assert_eq!(
            (attack - old_attack, target - old_target),
            (0.0, expected),
            "{foe}"
        );

        let base = g.melee_pair_bases(gaesatae, opponent).unwrap().0;
        let old_base = stock.melee_pair_bases(gaesatae, opponent).unwrap().0;
        assert_eq!(base - old_base, expected, "{foe}");
    }
}

#[cfg(any())]
fn gaesatae_defending_ranged_uses_the_same_matchup_in_known_and_nominal_quotes() {
    for (foe, expected) in [("crossbowman", 10.0), ("archer", 0.0)] {
        let (g, gaesatae, shooter) = unit_matchup(foe);
        let pos = g.units[&gaesatae].pos;
        let stock = as_warrior(g.clone(), gaesatae);

        let (attack, target) = g.ranged_strike_strengths(shooter, gaesatae, pos).unwrap();
        let (old_attack, old_target) = stock
            .ranged_strike_strengths(shooter, gaesatae, pos)
            .unwrap();
        assert_eq!(
            (attack - old_attack, target - old_target),
            (0.0, expected),
            "{foe}"
        );
        assert_eq!(
            g.ranged_pair_bases(shooter, gaesatae).unwrap().1
                - stock.ranged_pair_bases(shooter, gaesatae).unwrap().1,
            expected,
            "{foe}",
        );
        let damage = |game: &Game| {
            game.nominal_ranged_damage_from_kind(Name::new(foe), 1, gaesatae, pos)
                .unwrap()
        };
        if expected > 0.0 {
            assert!(damage(&g) < damage(&stock));
        } else {
            assert_eq!(damage(&g), damage(&stock));
        }
    }
}

#[cfg(any())]
fn gaesatae_city_strength_and_solver_quote_share_the_same_five_points() {
    let (mut g, city, _, _) = super::super::defending_district_tests::fixture();
    let center = g.cities[&city].pos;
    let attack_at = g.nbrs(center)[0];
    // Put a stronger garrison in the city. The attack is still against a
    // district, so it receives +5, not the +10 unit-matchup bonus.
    g.spawn_test_unit("swordsman", 0, center);
    let gaesatae = g.spawn_test_unit("gaesatae", 1, attack_at);
    let stock = as_warrior(g.clone(), gaesatae);
    let (attack, defense) = g.city_melee_exchange_strengths(gaesatae, city).unwrap();
    let (old_attack, old_defense) = stock.city_melee_exchange_strengths(gaesatae, city).unwrap();
    assert_eq!((attack - old_attack, defense - old_defense), (5.0, 0.0));
    assert_eq!(
        g.city_pair_bases(gaesatae, city).unwrap().0
            - stock.city_pair_bases(gaesatae, city).unwrap().0,
        5.0,
    );
}

#[cfg(any())]
fn gaesatae_bonus_reaches_a_real_melee_attack_on_an_oppidum() {
    let (mut g, city, _, fort) = super::super::defending_district_tests::fixture();
    let gaesatae = g.spawn_test_unit("gaesatae", 1, (fort.0 + 1, fort.1));
    g.current = 1;
    let mut stock = as_warrior(g.clone(), gaesatae);
    let attack = |board: &mut Game| {
        board
            .apply(
                1,
                &Action::Attack {
                    unit: gaesatae,
                    target: fort,
                },
            )
            .unwrap();
        board.defending_district_state(city, fort).unwrap().wall_hp
    };
    assert!(attack(&mut g) < attack(&mut stock));
}
