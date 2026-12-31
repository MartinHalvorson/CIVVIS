use super::{Action, Game};

#[test]
fn per_player_wonder_effect_aggregate_matches_the_scalar_path() {
    let mut game = Game::new_full(1, 20, 14, 91_483, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("the fixture has a starting Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("the starting Settler can found the capital");
    let city = game.player_city_ids(0)[0];
    let position = game.cities[&city].pos;
    game.cities.get_mut(&city).unwrap().wonders.extend([
        (crate::name!("angkor_wat"), position),
        (crate::name!("alhambra"), position),
        (crate::name!("colossus"), position),
        (crate::name!("forbidden_city"), position),
        (crate::name!("kilwa_kisiwani"), position),
        (crate::name!("taj_mahal"), position),
    ]);
    let effects = [
        "empire_housing",
        "historic_moment_bonus",
        "military_policy_slots",
        "suzerain_type_empire_bonus_pct",
        "trade_route_capacity",
    ];
    let scalar: Vec<f64> = effects
        .iter()
        .map(|effect| game.empire_wonder_effect(0, effect))
        .collect();

    {
        let _memo = game.query_memo();
        let cached: Vec<f64> = effects
            .iter()
            .map(|effect| game.empire_wonder_effect(0, effect))
            .collect();
        assert_eq!(cached, scalar);
        assert_eq!(
            game.memo
                .wonder_effects
                .entries()
                .expect("the guard opens the wonder aggregate")
                .len(),
            1
        );
    }
    assert!(!game.memo.wonder_effects.is_open());

    // A later world state gets a fresh aggregate rather than retaining a
    // city's old wonder contribution across the memo boundary.
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .remove(&crate::name!("taj_mahal"));
    let without_taj = game.empire_wonder_effect(0, crate::name!("historic_moment_bonus"));
    assert_eq!(without_taj, 0.0);
    let with_new_memo = {
        let _memo = game.query_memo();
        game.empire_wonder_effect(0, crate::name!("historic_moment_bonus"))
    };
    assert_eq!(with_new_memo, without_taj);
}

#[test]
fn every_wonder_effect_is_what_the_wonders_of_the_empire_add_up_to() {
    let mut game = Game::new_full(3, 28, 18, 91_484, 120, 0, false);
    let wonders: Vec<_> = game.rules.wonders.keys().copied().collect();
    let mut homes = Vec::new();
    for pid in 0..2 {
        let settler = (game.player_unit_ids(pid).into_iter())
            .find(|unit| game.units[unit].kind == "settler")
            .expect("the fixture has a starting Settler");
        homes.push(game.found_city_for(pid, game.units[&settler].pos, None));
    }
    let added_up = |game: &Game, pid: usize, effect| -> f64 {
        let homes = game.cities.values().filter(|city| city.owner == pid);
        homes
            .flat_map(|city| city.working_wonders())
            .filter_map(|(wonder, _)| game.rules.wonders[wonder].effects.get_name(effect))
            .sum()
    };
    let check = |game: &Game| {
        for (&effect, _) in game.rules.effect_index.wonders.iter() {
            for pid in 0..3 {
                let expected = added_up(game, pid, effect);
                assert_eq!(game.empire_wonder_effect(pid, effect), expected, "{effect}");
                let _memo = game.query_memo();
                assert_eq!(game.empire_wonder_effect(pid, effect), expected, "{effect}");
            }
        }
    };
    check(&game);
    // One after the other, by turns: every one is alone with its effects for a moment.
    for (turn, &wonder) in wonders.iter().enumerate() {
        let home = homes[turn % 2];
        let at = game.cities[&home].pos;
        let city = game.cities.get_mut(&home).unwrap();
        if turn % 5 == 4 {
            city.wonders.clear();
        }
        city.wonders.insert(wonder, at);
        check(&game);
        assert_eq!(game.cities.clone().wonders_held_by(turn % 2), {
            game.cities.wonders_held_by(turn % 2)
        });
    }
    // In ruins it pays nothing, and with another owner it pays that one.
    let last = *game.cities[&homes[0]].wonders.keys().next().unwrap();
    let city = game.cities.get_mut(&homes[0]).unwrap();
    city.ruined.insert(last);
    check(&game);
    game.cities.get_mut(&homes[0]).unwrap().owner = 2;
    check(&game);
    assert!(!game.cities.player_has_any_wonder(0));
    assert!(game.cities.player_has_any_wonder(2));
}
