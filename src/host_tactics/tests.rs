//! The switch refuses only what it holds, the census reads a turn as the
//! fit reads the host's, and an unset seat is the bare AI.

use super::*;
use crate::hex;

fn at(col: i32, row: i32) -> Pos {
    hex::offset_to_axial(col, row)
}

/// An arena (permanently at war, no economy) with both sides' units removed.
fn field() -> Game {
    let mut g = crate::doctrine::build(
        crate::doctrine::position("the_reserve").expect("fixture"),
        3,
    )
    .expect("buildable");
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    assert!(g.is_at_war(0, 1));
    g.current = 1;
    g
}

fn gate(player: usize, victims: Vec<usize>) -> Gate {
    Gate {
        player,
        victims,
        ..Gate::default()
    }
}

/// The free neighbour of `from` nearest to, or farthest from, `of`.
fn step_tile(g: &Game, from: Pos, of: Pos, closer: bool) -> Pos {
    let mut tiles: Vec<Pos> = g
        .nbrs(from)
        .into_iter()
        .filter(|p| g.unit_ids_at(*p).is_empty() && g.map.get(*p).is_some())
        .collect();
    tiles.sort_by_key(|p| (g.wdist(*p, of), *p));
    if closer {
        tiles[0]
    } else {
        *tiles.last().unwrap()
    }
}

#[test]
fn the_gate_refuses_a_held_blow_and_nothing_else() {
    let mut g = field();
    let ours = at(9, 6);
    g.spawn_unit("warrior", 0, ours);
    let theirs = g.spawn_unit("warrior", 1, at(10, 6));
    let mut held = gate(1, vec![0]);
    held.no_unit_strike.insert(theirs);
    g.host_gate = Some(Box::new(held));
    let blow = Action::Attack {
        unit: theirs,
        target: ours,
    };
    let refused = g.apply(1, &blow).unwrap_err();
    assert!(refused.contains("holds its blow"), "{refused}");
    // The same order from a seat the gate does not govern is not its business.
    assert!(gate_refuses(&mut g, 0, &blow).is_none());
    // With the gate gone the blow is the engine's to judge, and it lands.
    g.host_gate = None;
    assert!(g.apply(1, &blow).is_ok());
}

#[test]
fn a_governed_unit_is_moved_by_the_harness_not_its_ai() {
    let mut g = field();
    let ours = at(5, 6);
    g.spawn_unit("warrior", 0, ours);
    let held = g.spawn_unit("warrior", 1, at(9, 6));
    let free = g.spawn_unit("warrior", 1, at(9, 9));
    let mut rules = gate(1, vec![0]);
    rules.hold.insert(held);
    g.host_gate = Some(Box::new(rules));
    let walk = Action::Move {
        unit: held,
        to: step_tile(&g, at(9, 6), ours, true),
    };
    let refused = g.apply(1, &walk).unwrap_err();
    assert!(refused.contains("the harness's"), "{refused}");
    // A unit the gate does not hold walks as its AI says.
    let other = Action::Move {
        unit: free,
        to: step_tile(&g, at(9, 9), ours, false),
    };
    assert!(g.apply(1, &other).is_ok());
}

#[test]
fn the_harness_step_closes_and_backs_off() {
    let mut g = field();
    let ours = at(5, 6);
    g.spawn_unit("warrior", 0, ours);
    let walker = g.spawn_unit("warrior", 1, at(9, 6));
    let before = g.wdist(at(9, 6), ours);
    assert!(step(&mut g, 1, walker, &[ours], true));
    let after = g.wdist(g.units[&walker].pos, ours);
    assert!(after < before, "{before} -> {after}");
    let mut g2 = field();
    g2.spawn_unit("warrior", 0, ours);
    let backer = g2.spawn_unit("warrior", 1, at(9, 6));
    assert!(step(&mut g2, 1, backer, &[ours], false));
    assert!(g2.wdist(g2.units[&backer].pos, ours) > before);
}

#[test]
fn a_unit_refused_again_and_again_is_spent_so_a_retry_loop_ends() {
    let mut g = field();
    let ours = at(5, 6);
    g.spawn_unit("warrior", 0, ours);
    let held = g.spawn_unit("warrior", 1, at(9, 6));
    let mut rules = gate(1, vec![0]);
    rules.hold.insert(held);
    g.host_gate = Some(Box::new(rules));
    let walk = Action::Move {
        unit: held,
        to: step_tile(&g, at(9, 6), ours, true),
    };
    for _ in 0..VALVE {
        assert!(g.apply(1, &walk).is_err());
    }
    assert_eq!(g.units[&held].moves_left, 0.0);
    assert_eq!(g.units[&held].attacks_left, 0);
    let spent = g
        .host_gate
        .as_deref()
        .and_then(|gate| gate.as_any().downcast_ref::<Gate>())
        .unwrap();
    assert_eq!((spent.refusals, spent.valves), (VALVE, 1));
}

#[test]
fn the_census_reads_a_blow_from_the_action_log() {
    let mut g = field();
    let ours = at(9, 6);
    let victim = g.spawn_unit("warrior", 0, ours);
    let theirs = g.spawn_unit("warrior", 1, at(10, 6));
    let host = HostTactics {
        seed: 7,
        victims: vec![0],
        gate: false,
        rates: FIRAXIS_RATES,
    };
    let watch = Watch::begin(&g, 1, &host);
    assert_eq!(watch.rows.len(), 1);
    assert_eq!(watch.rows[0].targets.len(), 1);
    assert!(
        watch.rows[0].targets[0].4,
        "adjacent: in reach without moving"
    );
    g.apply(
        1,
        &Action::Attack {
            unit: theirs,
            target: ours,
        },
    )
    .expect("the blow lands");
    let mut census = TacticsCensus::default();
    watch.finish(&g, 1, &mut census);
    let rate = |key: &str| census.rows.get(key).copied().unwrap_or_default();
    assert_eq!(rate("strike | in reach"), Tally { hits: 1.0, rows: 1 });
    assert_eq!(rate("strike | in reach without moving").rows, 1);
    assert_eq!(rate("strike | must move first").rows, 0);
    assert_eq!(
        rate("closes | struck nothing").rows,
        0,
        "a unit that struck is not a closing row"
    );
    let _ = victim;
}

#[test]
fn the_census_reads_a_unit_that_held_and_one_that_closed() {
    let mut g = field();
    let ours = at(5, 6);
    g.spawn_unit("warrior", 0, ours);
    // Both two tiles off, in the warrior's sight.
    let still = g.spawn_unit("warrior", 1, at(7, 6));
    let walker = g.spawn_unit("warrior", 1, at(5, 8));
    assert_eq!(g.wdist(at(7, 6), ours), 2);
    assert_eq!(g.wdist(at(5, 8), ours), 2);
    let host = HostTactics {
        seed: 7,
        victims: vec![0],
        gate: false,
        rates: FIRAXIS_RATES,
    };
    let watch = Watch::begin(&g, 1, &host);
    assert_eq!(watch.rows.len(), 2, "both in sight");
    let to = step_tile(&g, at(5, 8), ours, true);
    g.apply(1, &Action::Move { unit: walker, to })
        .expect("a step");
    let mut census = TacticsCensus::default();
    watch.finish(&g, 1, &mut census);
    let closes = census.rows["closes | struck nothing"];
    assert_eq!(closes.rows, 2);
    assert_eq!(closes.hits, 1.0);
    let _ = still;
}

#[test]
fn a_governed_turn_strikes_or_holds_by_the_draw_and_sets_the_gate() {
    let mut g = field();
    let ours = at(9, 6);
    g.spawn_unit("warrior", 0, ours);
    let theirs = g.spawn_unit("warrior", 1, at(10, 6));
    let mut struck = 0;
    for seed in 0..40u64 {
        let mut world = g.clone();
        let host = HostTactics {
            seed,
            victims: vec![0],
            gate: true,
            rates: FIRAXIS_RATES,
        };
        let mut counts = GateCounts::default();
        let mut share = ReachShare::default();
        govern(&mut world, 1, &host, &mut counts, &mut share);
        assert_eq!(counts.units, 1);
        let set = world
            .host_gate
            .as_deref()
            .and_then(|gate| gate.as_any().downcast_ref::<Gate>())
            .expect("a gate for the turn");
        assert!(set.no_unit_strike.contains(&theirs) && set.hold.contains(&theirs));
        if counts.strikes_drawn == 1 {
            assert_eq!(counts.strikes_landed + counts.strikes_failed, 1);
            struck += counts.strikes_landed;
        } else {
            assert!(
                world.units[&theirs].attacks_left > 0,
                "no blow drawn, none played"
            );
        }
    }
    // Adjacent, healthy, even: the fitted chance is near two in five.
    assert!((3..=30).contains(&struck), "{struck} of 40");
}

#[test]
fn a_governed_unit_beside_a_city_of_ours_strikes_it_at_the_live_rate() {
    let mut g = field();
    let city = at(9, 6);
    g.found_city_for(0, city, None);
    // A garrison: the harness governs a chair's unit near one of ours, and a
    // unit in its own city is no unit target (the blow lands on the city).
    g.spawn_unit("warrior", 0, city);
    let theirs = g.spawn_unit("warrior", 1, at(10, 6));
    let mut drawn = 0;
    for seed in 0..400u64 {
        let mut world = g.clone();
        let host = HostTactics {
            seed,
            victims: vec![0],
            gate: true,
            rates: FIRAXIS_RATES,
        };
        let mut counts = GateCounts::default();
        let mut share = ReachShare::default();
        govern(&mut world, 1, &host, &mut counts, &mut share);
        assert_eq!(counts.units, 1);
        assert_eq!(counts.assault_chances, 1);
        assert_eq!(
            counts.city_strikes_drawn, counts.assaults,
            "alone, it is the assault"
        );
        assert_eq!(
            counts.city_strikes_landed + counts.city_strikes_failed,
            counts.city_strikes_drawn
        );
        if counts.city_strikes_drawn == 1 {
            assert_eq!(
                counts.city_strikes_landed, 1,
                "beside the city, the blow lands"
            );
            assert!(world.units.get(&theirs).is_none_or(|u| u.attacks_left == 0));
            drawn += 1;
        }
    }
    // One unit in reach: the live host's assault rate for one, 5.9%.
    let expected = LIVE_ASSAULT[0] * 400.0;
    assert!(
        (drawn as f64 - expected).abs() < 12.0,
        "{drawn} of 400 against {expected}"
    );
}

#[test]
fn a_chair_at_rhais_rates_starts_an_assault_rarely_and_goes_on() {
    let mut g = field();
    let city = at(9, 6);
    g.found_city_for(0, city, None);
    g.spawn_unit("warrior", 0, city);
    g.spawn_unit("warrior", 1, at(10, 6));
    let struck = |rates: HostRates, last_turn: bool| {
        (0..400u64)
            .filter(|&seed| {
                let mut world = g.clone();
                let host = HostTactics {
                    seed,
                    victims: vec![0],
                    gate: true,
                    rates,
                };
                let mut counts = GateCounts::default();
                let mut share = ReachShare {
                    siege: last_turn.then_some((world.turn - 1, city)),
                    ..ReachShare::default()
                };
                govern(&mut world, 1, &host, &mut counts, &mut share);
                counts.city_strikes_landed == 1
            })
            .count() as f64
    };
    // One unit in reach, and the board lets it strike: the rate for one, by
    // the factor alone.
    let expected = RHAI_RATES.assault[0] * RHAI_RATES.assault_factor * 400.0;
    let fresh = struck(RHAI_RATES, false);
    assert!(
        (fresh - expected).abs() < 12.0,
        "{fresh} against {expected}"
    );
    // The factor does not touch an assault that goes on.
    let expected = RHAI_RATES.siege_holds * 400.0;
    let (rhai, firaxis) = (struck(RHAI_RATES, true), struck(FIRAXIS_RATES, true));
    assert!((rhai - expected).abs() < 25.0, "{rhai} against {expected}");
    assert!(rhai > 1.4 * firaxis, "{rhai} against {firaxis}");
    // At the ten-player table an assault starts five times as often.
    let expected = RHAI_SIEGE_RATES.assault[0] * RHAI_SIEGE_RATES.assault_factor * 400.0;
    let sieges = struck(RHAI_SIEGE_RATES, false);
    assert!(
        (sieges - expected).abs() < 25.0,
        "{sieges} against {expected}"
    );
    assert!(sieges > 3.0 * fresh, "{sieges} against {fresh}");
    // And so does the Firaxis AI's at Deity, twice as often as at its own rates.
    let expected = FIRAXIS_SIEGE_RATES.assault[0] * FIRAXIS_SIEGE_RATES.assault_factor * 400.0;
    let sieges = struck(FIRAXIS_SIEGE_RATES, false);
    assert!(
        (sieges - expected).abs() < 25.0,
        "{sieges} against {expected}"
    );
    let plain = struck(FIRAXIS_RATES, false);
    assert!(sieges > 1.4 * plain, "{sieges} against {plain}");
}

#[test]
fn a_chair_at_rhais_rates_has_its_ships_governed_and_the_firaxis_ai_does_not() {
    let mut g = field();
    let city = at(9, 6);
    g.found_city_for(0, city, None);
    let ship = g.spawn_unit("galley", 1, at(10, 6));
    let governed = |rates: HostRates| {
        let mut world = g.clone();
        let host = HostTactics {
            seed: 7,
            victims: vec![0],
            gate: true,
            rates,
        };
        let mut counts = GateCounts::default();
        let mut share = ReachShare::default();
        govern(&mut world, 1, &host, &mut counts, &mut share);
        let held = world
            .host_gate
            .as_deref()
            .and_then(|gate| gate.as_any().downcast_ref::<Gate>())
            .is_some_and(|gate| gate.hold.contains(&ship));
        (counts.units, held)
    };
    assert_eq!(governed(RHAI_RATES), (1, true));
    assert_eq!(governed(FIRAXIS_RATES), (0, false));
}

#[test]
fn four_units_beside_a_city_of_ours_strike_it_together() {
    let mut g = field();
    let city = at(9, 6);
    g.found_city_for(0, city, None);
    g.spawn_unit("warrior", 0, city);
    for pos in hex::neighbors(city).into_iter().take(4) {
        g.spawn_unit("warrior", 1, pos);
    }
    let (mut assaults, mut strikes) = (0, 0);
    for seed in 0..400u64 {
        let mut world = g.clone();
        let host = HostTactics {
            seed,
            victims: vec![0],
            gate: true,
            rates: FIRAXIS_RATES,
        };
        let mut counts = GateCounts::default();
        let mut share = ReachShare::default();
        govern(&mut world, 1, &host, &mut counts, &mut share);
        assert_eq!(counts.assault_chances, 1, "one chance a chair-turn");
        if counts.assaults == 0 {
            assert_eq!(counts.city_strikes_drawn, 0, "no assault, no city strike");
        } else {
            assert!(counts.city_strikes_drawn >= 1, "an assault strikes");
        }
        assaults += counts.assaults;
        strikes += counts.city_strikes_drawn;
    }
    // Four in reach: the live 36.6% of turns, and the blows come together
    // (four still melee at 42.1%: 1.79 an assault; one at a time would be 1).
    let expected = LIVE_ASSAULT[3] * 400.0;
    assert!(
        (assaults as f64 - expected).abs() < 30.0,
        "{assaults} of 400 against {expected}"
    );
    let together = strikes as f64 / assaults as f64;
    assert!(together > 1.4, "{together} strikes an assault");
}

#[test]
fn a_chair_that_struck_a_city_last_turn_holds_the_siege() {
    let mut g = field();
    g.turn = 10;
    let city = at(9, 6);
    g.found_city_for(0, city, None);
    g.spawn_unit("warrior", 0, city);
    g.spawn_unit("warrior", 1, at(10, 6));
    let (mut held, mut alone) = (0, 0);
    for seed in 0..400u64 {
        let host = HostTactics {
            seed,
            victims: vec![0],
            gate: true,
            rates: FIRAXIS_RATES,
        };
        for (struck_last_turn, tally) in [(true, &mut held), (false, &mut alone)] {
            let mut world = g.clone();
            let mut counts = GateCounts::default();
            let mut share = ReachShare {
                siege: struck_last_turn.then_some((9, city)),
                ..ReachShare::default()
            };
            govern(&mut world, 1, &host, &mut counts, &mut share);
            assert_eq!(counts.siege_chances, u32::from(struck_last_turn));
            assert_eq!(
                counts.sieges_held,
                if struck_last_turn { counts.assaults } else { 0 }
            );
            *tally += counts.assaults;
            if counts.city_strikes_landed == 1 && counts.cities_taken == 0 {
                assert_eq!(
                    share.siege,
                    Some((10, city)),
                    "the struck city is remembered"
                );
            }
        }
    }
    // One unit in reach: 5.9% fresh, the live 53.5% when the siege holds.
    let expected = LIVE_SIEGE_HOLDS * 400.0;
    assert!(
        (held as f64 - expected).abs() < 35.0,
        "{held} of 400 against {expected}"
    );
    assert!(
        (alone as f64 - LIVE_ASSAULT[0] * 400.0).abs() < 12.0,
        "{alone} of 400 fresh"
    );
}

#[test]
fn a_melee_blow_on_a_city_at_no_hit_points_takes_it() {
    let mut g = field();
    let city = at(9, 6);
    let cid = g.found_city_for(0, city, None);
    g.spawn_unit("warrior", 0, city);
    g.spawn_unit("warrior", 1, at(10, 6));
    g.cities.get_mut(&cid).expect("the city").hp = 0;
    let taken = (0..400u64).any(|seed| {
        let mut world = g.clone();
        let host = HostTactics {
            seed,
            victims: vec![0],
            gate: true,
            rates: FIRAXIS_RATES,
        };
        let mut counts = GateCounts::default();
        let mut share = ReachShare::default();
        govern(&mut world, 1, &host, &mut counts, &mut share);
        counts.cities_taken == 1 && world.cities[&cid].owner == 1
    });
    assert!(taken, "some draw strikes, and the blow takes the city");
}

#[test]
fn the_live_assault_rates_are_the_census() {
    let turns = [
        (60.0, 1025.0),
        (135.0, 724.0),
        (151.0, 538.0),
        (145.0, 396.0),
        (121.0, 241.0),
        (228.0, 401.0),
    ];
    assert!((LIVE_SIEGE_HOLDS - 551.0 / 1030.0).abs() < 0.0005);
    for (rate, (hits, rows)) in LIVE_ASSAULT.iter().zip(turns) {
        assert!(
            (rate - hits / rows).abs() < 0.0005,
            "{rate} against {hits}/{rows}"
        );
    }
    let census = [
        [(359.0, 1622.0), (548.0, 1303.0)],
        [(38.0, 156.0), (434.0, 699.0)],
    ];
    for (row, counts) in LIVE_ASSAULT_STRIKE.iter().zip(census) {
        for (rate, (hits, rows)) in row.iter().zip(counts) {
            assert!(
                (rate - hits / rows).abs() < 0.0005,
                "{rate} against {hits}/{rows}"
            );
        }
    }
}

#[test]
fn the_live_city_strike_rates_are_the_census() {
    // `[melee, shooter][must move, without moving]`, hits over rows.
    let census = [
        [(359.0, 5050.0), (548.0, 2897.0)],
        [(38.0, 626.0), (434.0, 1380.0)],
    ];
    for (row, counts) in LIVE_CITY_STRIKE.iter().zip(census) {
        for (rate, (hits, rows)) in row.iter().zip(counts) {
            assert!(
                (rate - hits / rows).abs() < 0.0005,
                "{rate} against {hits}/{rows}"
            );
        }
    }
}

#[test]
fn draws_are_fixed_by_seed_turn_unit_and_purpose() {
    let a = draw(1, 2, 3, 4);
    assert_eq!(a, draw(1, 2, 3, 4));
    assert_ne!(a, draw(1, 2, 3, 5));
    assert_ne!(a, draw(2, 2, 3, 4));
    let mean = (0..2000).map(|k| draw(9, 1, k, 1)).sum::<f64>() / 2000.0;
    assert!((0.45..0.55).contains(&mean), "{mean}");
    assert!((0..2000).all(|k| (0.0..1.0).contains(&draw(9, 1, k, 1))));
}

#[test]
fn the_live_table_is_the_fit_tools_rates() {
    // `tools/fit_host_enemy.py rates`: a quarter of in-reach turns struck,
    // 43% without moving, 11% when it had to move first.
    let rate = |key: &str| {
        let (_, hits, rows, _, _) = LIVE.iter().find(|row| row.0 == key).unwrap();
        hits / *rows as f64
    };
    assert!((rate("strike | in reach") - 0.250).abs() < 0.001);
    assert!((rate("strike | in reach without moving") - 0.430).abs() < 0.001);
    assert!((rate("strike | must move first") - 0.110).abs() < 0.001);
    assert!((rate("target: nearest") - 0.879).abs() < 0.001);
}

#[test]
fn a_merged_census_sums_every_gate_counter() {
    // Every field by name: a counter added later fails to compile here until
    // it is summed. The siege's four city counters were once left out, so a
    // 30-game report read 0 city strikes while the games were full of them.
    let one = GateCounts {
        units: 1,
        strikes_drawn: 2,
        strikes_landed: 3,
        strikes_failed: 4,
        held: 5,
        closed: 6,
        stepped_away: 7,
        city_strikes_drawn: 8,
        city_strikes_landed: 9,
        city_strikes_failed: 10,
        cities_taken: 11,
        assault_chances: 12,
        assaults: 13,
        siege_chances: 14,
        sieges_held: 15,
        siege_units: 16,
        siege_queued: 17,
        refusals: 18,
        valves: 19,
    };
    let game = TacticsCensus {
        gate: one,
        ..TacticsCensus::default()
    };
    let mut all = TacticsCensus::default();
    all.absorb(&game);
    all.absorb(&game);
    assert_eq!(
        all.gate,
        GateCounts {
            units: 2,
            strikes_drawn: 4,
            strikes_landed: 6,
            strikes_failed: 8,
            held: 10,
            closed: 12,
            stepped_away: 14,
            city_strikes_drawn: 16,
            city_strikes_landed: 18,
            city_strikes_failed: 20,
            cities_taken: 22,
            assault_chances: 24,
            assaults: 26,
            siege_chances: 28,
            sieges_held: 30,
            siege_units: 32,
            siege_queued: 34,
            refusals: 36,
            valves: 38,
        }
    );
}

fn two_cities_at_peace() -> Game {
    let seed = crate::rng::fixture_seed("SIEGETRAIN", 7);
    let mut g = Game::new_full(2, 30, 18, seed, 300, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("a settler");
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    g.record_contact(0, 1);
    g.current = 1;
    assert!(!g.is_at_war(0, 1));
    g
}

#[test]
fn a_chair_at_war_without_siege_queues_its_strongest_siege_unit() {
    let mut g = two_cities_at_peace();
    g.apply(1, &Action::DeclareWar { player: 0 }).expect("war");
    for tech in ["engineering", "military_engineering"] {
        g.players[1].techs.insert(crate::name::Name::new(tech));
    }
    let city = g.player_city_ids(1)[0];
    let pos = g.cities[&city].pos;
    g.spawn_unit("warrior", 1, pos);
    let host = HostTactics {
        seed: 1,
        victims: vec![0],
        gate: true,
        rates: FIRAXIS_RATES,
    };
    let mut counts = GateCounts::default();
    // Out of its turn the order is refused: the harness trains it in turn.
    g.current = 0;
    train_siege(&mut g, 1, &host, &mut counts);
    assert_eq!(counts.siege_queued, 0, "not the chair's turn");
    g.current = 1;
    train_siege(&mut g, 1, &host, &mut counts);
    assert_eq!(counts.siege_queued, 1);
    assert!(
        matches!(g.cities[&city].queue.first(), Some(crate::game::Item::Unit { unit }) if *unit == "trebuchet"),
        "the strongest siege unit it can train, at the front: {:?}",
        g.cities[&city].queue.first()
    );
    // One at a time: a queued siege unit waits for its turn.
    train_siege(&mut g, 1, &host, &mut counts);
    assert_eq!(counts.siege_queued, 1);
    // At peace, or at the live share, the chair trains what it chose.
    let mut peace = GateCounts::default();
    let host_elsewhere = HostTactics {
        seed: 1,
        victims: vec![],
        gate: true,
        rates: FIRAXIS_RATES,
    };
    g.cities.get_mut(&city).expect("city").queue.clear();
    train_siege(&mut g, 1, &host_elsewhere, &mut peace);
    assert_eq!(peace.siege_queued, 0);
}

#[test]
fn the_census_counts_city_attacks_by_ships_even_if_a_ship_sinks() {
    let mut g = field();
    let city = at(9, 6);
    g.found_city_for(0, city, None);
    let ship = g.spawn_unit("galley", 1, at(10, 6));
    let soldier = g.spawn_unit("warrior", 1, at(8, 6));
    let host = HostTactics {
        seed: 7,
        victims: vec![0],
        gate: false,
        rates: RHAI_RATES,
    };
    g.turn = 100;
    let watch = Watch::begin(&g, 1, &host);
    assert!(watch.rows.iter().all(|row| row.uid != ship));
    g.log.push(
        1,
        Action::Attack {
            unit: ship,
            target: city,
        },
    );
    g.remove_unit(ship);
    g.log.push(
        1,
        Action::Attack {
            unit: soldier,
            target: city,
        },
    );
    g.log.push(
        1,
        Action::Attack {
            unit: soldier,
            target: at(7, 6),
        },
    );
    let mut census = TacticsCensus::default();
    watch.finish(&g, 1, &mut census);
    g.turn = 101;
    let watch = Watch::begin(&g, 1, &host);
    let plane = g.spawn_unit("bomber", 1, at(10, 6));
    g.log.push(
        1,
        Action::AirStrike {
            unit: plane,
            target: city,
        },
    );
    let frigate = g.spawn_unit("frigate", 1, at(10, 7));
    for _ in 0..2 {
        g.log.push(
            1,
            Action::Ranged {
                unit: frigate,
                target: city,
            },
        );
    }
    g.log.push(
        1,
        Action::Attack {
            unit: soldier,
            target: city,
        },
    );
    watch.finish(&g, 1, &mut census);
    let report = census.report();
    assert_eq!(report["city strikes with known domain"], [6.0, 6.0]);
    assert_eq!(report["naval share of city strikes"], [3.0, 6.0]);
    assert_eq!(
        report["naval share of city strikes through turn 100"],
        [1.0, 2.0]
    );
    assert!(!report.contains_key("naval share of city strikes through turn 60"));
}

#[test]
fn the_city_census_counts_a_declaration_turn_and_flags_unseen_attackers() {
    let mut g = two_cities_at_peace();
    let city = g.cities[&g.player_city_ids(0)[0]].pos;
    let host = HostTactics {
        seed: 8,
        victims: vec![0],
        gate: false,
        rates: RHAI_RATES,
    };
    let mut census = TacticsCensus::default();
    g.turn = 60;
    let watch = Watch::begin(&g, 1, &host);
    assert!(watch.rows.is_empty());
    g.apply(1, &Action::DeclareWar { player: 0 }).expect("war");
    let ship = g.spawn_unit("frigate", 1, at(10, 7));
    g.log.push(
        1,
        Action::Ranged {
            unit: ship,
            target: city,
        },
    );
    // Bought and lost before the watch closes. The domain is unknown.
    let lost = g.spawn_unit("galley", 1, at(11, 7));
    g.log.push(
        1,
        Action::Attack {
            unit: lost,
            target: city,
        },
    );
    g.remove_unit(lost);
    watch.finish(&g, 1, &mut census);
    g.turn = 61;
    let watch = Watch::begin(&g, 1, &host);
    g.log.push(
        1,
        Action::Ranged {
            unit: ship,
            target: city,
        },
    );
    watch.finish(&g, 1, &mut census);
    let report = census.report();
    assert_eq!(report["city strikes with known domain"], [2.0, 3.0]);
    assert_eq!(
        report["naval share of city strikes through turn 60"],
        [1.0, 1.0]
    );
    assert_eq!(
        report["naval share of city strikes through turn 100"],
        [2.0, 2.0]
    );
    assert_eq!(report["naval share of city strikes"], [2.0, 2.0]);
}
