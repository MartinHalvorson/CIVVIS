use super::*;

/// The full ledger that the two public columns used to read.
fn all_yields(game: &Game, pid: usize) -> Yields {
    let _memo = game.query_memo();
    let mut total = game.player_yield_extras(pid);
    for id in game.player_city_ids(pid) {
        total.add(game.city_yields(id));
    }
    total
}

#[cfg(any())]
fn public_rates_match_the_full_ledger_and_unused_points_still_pay_faith() {
    let mut game = Game::new_full(2, 40, 26, 379_301, 500, 1, false);
    let minor = game
        .players
        .iter()
        .find(|p| p.is_minor && !p.is_barbarian)
        .unwrap()
        .id;
    game.record_contact(1, minor);
    game.players[1].envoys = vec![(minor, 6)];
    game.players[1].policies.insert(crate::name!("raj"));
    assert!(game.player_policy_yields(1).science > 0.0);
    assert!(game.player_policy_yields(1).culture > 0.0);

    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let id = game.found_city_for(1, center, None);
    game.remove_unit(settler);
    let city = game.cities.get_mut(&id).unwrap();
    let plot = *city.owned_tiles.iter().find(|&&pos| pos != center).unwrap();
    city.districts.insert(crate::name!("campus"), plot);
    game.map.tiles.get_mut(&plot).unwrap().district = Some(crate::name!("campus"));
    game.players[1].live_great_person_exhausted =
        Some(["scientist".to_string()].into_iter().collect());
    let faith = game.unused_great_person_faith(1);
    assert!(faith > 0.0);
    assert_eq!(
        game.player_yield_extras(1).faith,
        game.player_policy_yields(1).faith + faith
    );
    game.players[0].met.remove(&1);
    game.players[1].met.remove(&0);
    assert!(!game.has_met(0, 1));
    assert!(!game
        .player_decision_view(0)
        .observed_yield_adjustments
        .contains_key(&1));

    game.record_contact(0, 1);
    let view = game.player_decision_view(0);
    for board in [&game, &view] {
        for pid in [0, 1, minor] {
            let (science, culture) = board.public_science_and_culture(pid);
            let full = all_yields(board, pid);
            assert_eq!(science.to_bits(), full.science.to_bits());
            assert_eq!(culture.to_bits(), full.culture.to_bits());
        }
    }
    let observed = all_yields(&game, 1);
    let modeled = all_yields(&view, 1);
    assert_eq!(
        view.observed_yield_adjustments[&1],
        Yields {
            science: observed.science - modeled.science,
            culture: observed.culture - modeled.culture,
            ..Yields::default()
        }
    );
    assert!(game.unused_great_person_faith(1) > 0.0);
}
