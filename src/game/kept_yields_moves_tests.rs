//! Kept city yields across an ordinary unit move: what survives and what the
//! move's watch must notice. See the ordinary-move note in `Game::apply`.

use super::*;

/// Two capitals, with seat 0 to act, keeping both seats' yields.
fn two_capitals() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 24, 16, 91_174, 100, 0, false);
    for pid in 0..2 {
        while game.current != pid {
            let current = game.current;
            game.apply(current, &Action::EndTurn)
                .expect("a seat with nothing to decide ends its turn");
        }
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("the opening roster includes a settler");
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("found the opening city");
    }
    while game.current != 0 {
        let current = game.current;
        game.apply(current, &Action::EndTurn)
            .expect("the round comes back to seat 0");
    }
    game.keep_rival_yields(true);
    game.keep_own_yields(true);
    let ours = game.player_city_ids(0)[0];
    let theirs = game.player_city_ids(1)[0];
    (game, ours, theirs)
}

fn kept(game: &Game) -> (Vec<u32>, Vec<u32>) {
    let keys = |held: &std::cell::RefCell<KeptDerivations>| {
        held.borrow().yields.keys().copied().collect::<Vec<_>>()
    };
    (
        keys(&game.query_memo.rival_yields),
        keys(&game.query_memo.own_yields),
    )
}

/// A seat-0 warrior on open land two steps from our capital, and a free
/// neighbouring tile that is not a city centre.
fn walker(game: &mut Game, ours: u32) -> (u32, Pos) {
    let centre = game.cities[&ours].pos;
    let open = |game: &Game, pos: Pos| {
        game.city_at(pos).is_none()
            && game.unit_ids_at(pos).is_empty()
            && game
                .map
                .get(pos)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
    };
    let start = game
        .wring(centre, 2)
        .into_iter()
        .find(|pos| {
            open(game, *pos)
                && game
                    .nbrs(*pos)
                    .into_iter()
                    .any(|next| open(game, next) && game.wdist(next, centre) >= 2)
        })
        .expect("open land two steps out");
    let uid = game.spawn_test_unit("warrior", 0, start);
    let step = game
        .nbrs(start)
        .into_iter()
        .find(|next| open(game, *next) && game.wdist(*next, centre) >= 2)
        .expect("an open step that keeps clear of the centre");
    (uid, step)
}

#[test]
fn an_ordinary_move_and_a_fortify_keep_every_kept_yield() {
    let (mut game, ours, theirs) = two_capitals();
    let (uid, step) = walker(&mut game, ours);
    let (rival, own) = (game.city_yields(theirs), game.city_yields(ours));
    assert_eq!(kept(&game), (vec![theirs], vec![ours]));

    game.apply(
        0,
        &Action::Move {
            unit: uid,
            to: step,
        },
    )
    .expect("the warrior steps");
    assert_eq!(
        kept(&game),
        (vec![theirs], vec![ours]),
        "a quiet step keeps both"
    );
    assert_eq!(game.city_yields(theirs), rival);
    assert_eq!(game.city_yields(ours), own);

    let _ = game.apply(0, &Action::Fortify { unit: uid });
    assert_eq!(
        kept(&game),
        (vec![theirs], vec![ours]),
        "fortifying writes only the unit"
    );
}

/// A soldier in the Encampment is the city's garrison too.
#[test]
fn moving_onto_or_off_an_encampment_with_retainers_drops_them() {
    let (mut game, ours, theirs) = two_capitals();
    game.players[0].policies.insert(crate::name!("retainers"));
    let (uid, step) = walker(&mut game, ours);
    let start = game.units[&uid].pos;
    game.cities
        .get_mut(&ours)
        .unwrap()
        .districts
        .insert(crate::name!("encampment"), step);
    let tile = game.map.tiles.get_mut(&step).unwrap();
    tile.district = Some(crate::name!("encampment"));
    tile.owner_city = Some(ours);
    tile.pillaged = false;
    let before = game.city_amenities(&game.cities[&ours]);
    for to in [step, start] {
        game.units.get_mut(&uid).unwrap().moves_left = game.unit_max_moves(uid);
        game.city_yields(theirs);
        game.city_yields(ours);
        assert_eq!(kept(&game), (vec![theirs], vec![ours]));
        game.apply(0, &Action::Move { unit: uid, to }).unwrap();
        assert_eq!(kept(&game), (Vec::new(), Vec::new()));
        assert_eq!(
            game.city_amenities(&game.cities[&ours]),
            before + i64::from(to == step)
        );
    }
}

fn capital_and_approach(game: &mut Game, ours: u32) -> (Pos, Pos) {
    let centre = game.cities[&ours].pos;
    let beside =
        game.nbrs(centre)
            .into_iter()
            .find(|pos| {
                game.unit_ids_at(*pos).is_empty()
                    && game.map.get(*pos).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("open land beside the capital");
    for uid in game.unit_ids_at(centre).to_vec() {
        game.remove_unit(uid);
    }
    (centre, beside)
}

#[test]
fn a_builder_crossing_the_centre_leaves_the_garrison_in_place() {
    for garrisoned in [false, true] {
        let (mut game, ours, theirs) = two_capitals();
        let (centre, beside) = capital_and_approach(&mut game, ours);
        game.players[0].policies.insert(crate::name!("retainers"));
        if garrisoned {
            game.spawn_test_unit("warrior", 0, centre);
        }
        let builder = game.spawn_test_unit("builder", 0, beside);
        game.board_written();
        game.audit_rival_yields(true);
        let before = [game.city_yields(ours), game.city_yields(theirs)];
        for to in [centre, beside] {
            game.units.get_mut(&builder).unwrap().moves_left = game.unit_max_moves(builder);
            game.apply(0, &Action::Move { unit: builder, to }).unwrap();
            assert_eq!(kept(&game), (vec![theirs], vec![ours]));
            assert_eq!(
                game.garrison_formation(&game.cities[&ours]).is_some(),
                garrisoned
            );
            assert_eq!([game.city_yields(ours), game.city_yields(theirs)], before);
        }
    }
}

#[test]
fn garrison_changes_keep_yields_when_the_card_cannot_pay() {
    for anarchy in [false, true] {
        let (mut game, ours, theirs) = two_capitals();
        let (centre, beside) = capital_and_approach(&mut game, ours);
        if anarchy {
            game.players[0].policies.insert(crate::name!("retainers"));
            game.players[0].anarchy_turns = 1;
        }
        let uid = game.spawn_test_unit("warrior", 0, beside);
        game.board_written();
        game.audit_rival_yields(true);
        let before = [game.city_yields(ours), game.city_yields(theirs)];
        for to in [centre, beside] {
            game.units.get_mut(&uid).unwrap().moves_left = game.unit_max_moves(uid);
            game.apply(0, &Action::Move { unit: uid, to }).unwrap();
            assert_eq!(
                game.garrison_formation(&game.cities[&ours]).is_some(),
                to == centre
            );
            assert_eq!(kept(&game), (vec![theirs], vec![ours]));
            assert_eq!([game.city_yields(ours), game.city_yields(theirs)], before);
        }
    }
}

#[test]
fn a_builders_escort_counts_as_a_garrison() {
    let (mut game, ours, theirs) = two_capitals();
    let (centre, beside) = capital_and_approach(&mut game, ours);
    game.players[0].policies.insert(crate::name!("retainers"));
    let escort = game.spawn_test_unit("warrior", 0, beside);
    let builder = game.spawn_test_unit("builder", 0, beside);
    game.apply(
        0,
        &Action::LinkUnits {
            unit: escort,
            with: builder,
        },
    )
    .unwrap();
    game.city_yields(ours);
    game.city_yields(theirs);
    let before = game.city_amenities(&game.cities[&ours]);
    game.apply(
        0,
        &Action::Move {
            unit: escort,
            to: centre,
        },
    )
    .unwrap();
    assert_eq!(game.units[&builder].pos, centre);
    assert_eq!(game.units[&escort].pos, centre);
    assert_eq!(kept(&game), (Vec::new(), Vec::new()));
    assert_eq!(game.city_amenities(&game.cities[&ours]), before + 1);
}

#[test]
fn a_move_onto_or_off_a_city_centre_drops_them() {
    let (mut game, ours, theirs) = two_capitals();
    let (centre, beside) = capital_and_approach(&mut game, ours);
    game.players[0].policies.insert(crate::name!("retainers"));
    let uid = game.spawn_test_unit("warrior", 0, beside);
    game.city_yields(theirs);
    game.city_yields(ours);
    game.apply(
        0,
        &Action::Move {
            unit: uid,
            to: centre,
        },
    )
    .expect("the warrior garrisons the capital");
    assert_eq!(kept(&game), (vec![], vec![]), "a garrison arrived");

    game.city_yields(theirs);
    game.city_yields(ours);
    game.units.get_mut(&uid).unwrap().moves_left = game.unit_max_moves(uid);
    game.apply(
        0,
        &Action::Move {
            unit: uid,
            to: beside,
        },
    )
    .expect("the warrior steps out again");
    assert_eq!(kept(&game), (vec![], vec![]), "a garrison left");
}

/// What `Game::apply` reads around an ordinary move: the unit roster's
/// epoch, the city roster's generation and the seats' epoch beyond sight.
fn move_signals(game: &Game) -> (u64, u64, u64) {
    (
        game.units.roster_epoch(),
        game.cities.generation(),
        game.players.epoch_beyond_sight(),
    )
}

/// ★ Each thing a move can do to a kept city yield moves one of the signals
/// `Game::apply` reads around it: a meeting, a capture, a unit leaving the
/// board, a city changing hands. Nothing written moves none.
#[test]
fn the_move_signals_notice_a_meeting_a_capture_and_a_unit_leaving() {
    let (mut game, ours, _) = two_capitals();
    let (uid, _) = walker(&mut game, ours);
    let before = move_signals(&game);
    assert_eq!(move_signals(&game), before, "nothing written");

    let mut met = game.clone();
    if met.players[0].met.contains(&1) {
        met.players[0].met.remove(&1);
    } else {
        met.record_contact(0, 1);
    }
    assert_ne!(move_signals(&met).2, before.2, "first contact");

    let mut taken = game.clone();
    taken.units.get_mut(&uid).unwrap().owner = 1;
    assert_ne!(move_signals(&taken).0, before.0, "a capture");

    let mut gone = game.clone();
    let other = gone
        .player_unit_ids(1)
        .into_iter()
        .next()
        .expect("seat 1 has a unit");
    gone.remove_unit(other);
    assert_ne!(move_signals(&gone).0, before.0, "a unit left the board");

    let mut lost = game.clone();
    lost.cities.get_mut(&ours).unwrap().owner = 1;
    assert_ne!(move_signals(&lost).1, before.1, "a city changed hands");
}
