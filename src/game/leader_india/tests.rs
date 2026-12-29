use super::*;

/// Three seats with a capital each, the first of them playing `civ`, and
/// everyone acquainted and at peace.
fn board(civ: &str) -> (Game, Vec<u32>) {
    let mut game = Game::new_full(3, 32, 20, 4_177, 300, 0, false);
    for (pid, name) in [civ, "Rome", "Egypt"].into_iter().enumerate() {
        game.players[pid].civ = name.to_string();
    }
    let capitals = (0..3)
        .map(|pid| {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None)
        })
        .collect();
    for a in 0..3 {
        for b in 0..3 {
            if a != b {
                game.players[a].met.insert(b);
            }
        }
    }
    game.at_war.clear();
    (game, capitals)
}

#[cfg(any())]
fn an_indian_missionary_has_two_more_spreads() {
    let spreads = |civ: &str, kind: &str| {
        let (mut game, capitals) = board(civ);
        let unit = game.spawn_unit(kind, 0, game.cities[&capitals[0]].pos);
        game.units[&unit].charges
    };
    assert_eq!(spreads("Rome", "missionary"), 3);
    assert_eq!(spreads("India", "missionary"), 5);
    // `UNIT_IS_MISSIONARY`: an Apostle keeps its three.
    assert_eq!(spreads("India", "apostle"), spreads("Rome", "apostle"));
}

#[cfg(any())]
fn an_indian_trade_route_carries_twice_the_pressure_both_ways() {
    // The pressure one turn of the route adds at its far end and at home.
    let carried = |owner_civ: &str| {
        let (mut game, capitals) = board(owner_civ);
        for (pid, faith) in [(0, "Hinduism"), (1, "Catholicism")] {
            game.players[pid].religion = Some(faith.to_string());
            let city = game.cities.get_mut(&capitals[pid]).unwrap();
            city.pressure.insert(faith.to_string(), 500.0);
        }
        let read = |game: &Game, at: usize, faith: &str| {
            game.cities[&capitals[at]]
                .pressure
                .get(faith)
                .copied()
                .unwrap_or(0.0)
        };
        let run = |route: bool| {
            let mut game = game.clone();
            if route {
                game.routes.push(TradeRoute {
                    origin: capitals[0],
                    dest: capitals[1],
                    owner: 0,
                    ends: 99,
                });
            }
            game.process_pressure(0);
            game.process_pressure(1);
            (read(&game, 1, "Hinduism"), read(&game, 0, "Catholicism"))
        };
        let (with, without) = (run(true), run(false));
        (with.0 - without.0, with.1 - without.1)
    };
    let (there, home) = carried("Rome");
    assert!(there > 0.0 && home > 0.0);
    assert_eq!(carried("India"), (2.0 * there, 2.0 * home));
}

/// A founder's own wars explain what 852 of 862 logged turns paid Gandhi, and its war with
/// India alone 582 of them.
#[cfg(any())]
fn gandhi_is_paid_for_each_founder_that_is_at_war_with_nobody() {
    let (mut game, _) = board("India");
    let faith = |game: &Game| game.player_yield_extras(0).faith;
    let before = faith(&game);
    assert_eq!(game.leader_peaceful_founder_faith(0), 0.0);

    game.players[1].religion = Some("Catholicism".to_string());
    assert_eq!(faith(&game) - before, 5.0);
    // India counts itself.
    game.players[0].religion = Some("Hinduism".to_string());
    assert_eq!(game.leader_peaceful_founder_faith(0), 10.0);
    game.players[2].religion = Some("Islam".to_string());
    assert_eq!(game.leader_peaceful_founder_faith(0), 15.0);
    // A war between two of them ends the share of both.
    game.at_war.insert(pair(1, 2));
    game.board_written();
    assert_eq!(game.leader_peaceful_founder_faith(0), 5.0);
    // A war of India's own ends its own as well.
    game.at_war.clear();
    game.at_war.insert(pair(0, 1));
    game.board_written();
    assert_eq!(game.leader_peaceful_founder_faith(0), 5.0);
    game.at_war.clear();
    // Everybody fights the Free Cities, and a city-state is somebody.
    let other = game.players.len();
    game.players.push(Player::new(other, "Free Cities", true));
    game.players[other].is_free_city = true;
    game.board_written();
    assert_eq!(game.leader_peaceful_founder_faith(0), 15.0);
    game.players[other].is_free_city = false;
    game.at_war.insert(pair(1, other));
    game.board_written();
    assert_eq!(game.leader_peaceful_founder_faith(0), 10.0);
    game.at_war.clear();
    game.board_written();
    // A stranger pays nothing.
    game.players[0].met.remove(&2);
    assert_eq!(game.leader_peaceful_founder_faith(0), 10.0);

    // The trait is Gandhi's and not India's.
    std::sync::Arc::make_mut(&mut game.observed_leader_types)
        .insert(0, "LEADER_CHANDRAGUPTA".to_string());
    assert_eq!(game.leader_peaceful_founder_faith(0), 0.0);
    assert_eq!(game.leader_spread_charges(0, "missionary"), 2);
}

#[cfg(any())]
fn fighting_gandhi_wearies_twice_as_much() {
    let (mut game, capitals) = board("India");
    let place = |pid: usize| game.cities[&capitals[pid]].pos;
    let (india, rome, egypt) = (place(0), place(1), place(2));
    game.at_war.insert(pair(0, 1));
    game.at_war.insert(pair(1, 2));
    let cost = |game: &Game, pid: usize, target: Pos| {
        let mut game = game.clone();
        let blow = game.blow_at(pid, target);
        let attacker = game.player_unit_ids(pid)[0];
        game.weary_of_blow(pid, attacker, blow);
        let accounts = &game.players[pid].war_weariness_by_enemy;
        accounts.values().sum::<f64>()
    };
    let usual = cost(&game, 1, egypt);
    assert!(usual > 0.0);
    assert_eq!(cost(&game, 1, india), 2.0 * usual);
    // India's own side is as tired as any.
    assert_eq!(cost(&game, 0, rome), usual);

    std::sync::Arc::make_mut(&mut game.observed_leader_types)
        .insert(0, "LEADER_CHANDRAGUPTA".to_string());
    assert_eq!(cost(&game, 1, india), usual);
}
