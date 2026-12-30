use super::*;
use crate::game::GameOptions;

fn game_of(players: usize, teams: Vec<Option<usize>>) -> Game {
    let seed = crate::rng::fixture_seed("GAMEELOTABLE", 4_772);
    let mut options = GameOptions::new(players, 32, 22, seed, 250, 0);
    options.barbarians = false;
    options.teams = teams;
    let mut game = Game::new_with(options);
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every seat starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
    }
    game
}

fn rated(_: usize) -> Option<f64> {
    Some(1500.0)
}

/// Every seat's soonest win is on turn 200 but for `pid`'s, on `turn`.
fn racing(pid: usize, turn: f64) -> impl Fn(usize) -> Vec<Clock> {
    by("science", pid, turn)
}

fn by(road: &'static str, pid: usize, turn: f64) -> impl Fn(usize) -> Vec<Clock> {
    move |seat| vec![(road, if seat == pid { turn } else { 200.0 })]
}

fn elo(table: &BTreeMap<usize, Forecast>, pid: usize) -> f64 {
    table[&pid].reading.expect("a reading").elo
}

#[test]
fn a_rated_player_starts_the_game_at_its_own_rating() {
    let game = game_of(4, vec![]);
    let ratings = [1200.0, 1400.0, 1600.0, 1800.0];
    let table = table(&game, |pid| Some(ratings[pid]), |_| vec![]).unwrap();
    for (pid, own) in ratings.iter().enumerate() {
        assert!((elo(&table, pid) - own).abs() < 1.0, "{:?}", table[&pid]);
        assert!((table[&pid].now - table[&pid].start).abs() < 1e-9);
    }
    // And the stronger player had the better chance.
    assert!(table[&3].start > table[&2].start && table[&2].start > table[&0].start);
}

#[test]
fn the_reading_lies_between_the_two_ends_and_follows_the_board() {
    let mut game = game_of(4, vec![]);
    game.turn = 100;
    let level = table(&game, rated, racing(0, 200.0)).unwrap();
    let ahead = table(&game, rated, racing(0, 130.0)).unwrap();
    assert!(elo(&ahead, 0) > elo(&level, 0) + 20.0);
    assert!(elo(&ahead, 1) < elo(&level, 1));
    for seat in ahead.values() {
        let reading = seat.reading.unwrap();
        assert!(reading.if_lost <= reading.own && reading.own < reading.if_won);
        assert!(reading.if_lost <= reading.elo && reading.elo <= reading.if_won);
    }
    let total: f64 = ahead.values().map(|seat| seat.now).sum();
    assert!((total - 1.0).abs() < 1e-9);
}

/// What the page may promise: whoever wins ends above its own rating, and so above
/// everybody rated no higher; nobody else does; and one game never makes a 1500
/// player a 2100 one.
#[test]
fn the_result_agrees_with_the_outcome_and_is_bounded() {
    for (winner, ratings) in [
        (0, [1500.0; 4]),
        (0, [800.0, 1900.0, 1900.0, 1900.0]),
        (3, [800.0, 800.0, 800.0, 1900.0]),
    ] {
        let mut game = game_of(4, vec![]);
        game.turn = 150;
        game.winner = Some(winner);
        let table = table(&game, |pid| Some(ratings[pid]), racing(1, 155.0)).unwrap();
        for (pid, seat) in &table {
            let reading = seat.reading.unwrap();
            let change = reading.elo - reading.own;
            assert_eq!(change > 0.0, *pid == winner, "seat {pid}: {reading:?}");
            assert!(change.abs() <= 380.0, "seat {pid}: {reading:?}");
            assert_eq!(seat.now, f64::from(u8::from(*pid == winner)));
        }
    }
}

/// Beating stronger players is worth more, and so is losing to weaker ones.
#[test]
fn a_win_is_worth_what_it_took() {
    let mut game = game_of(2, vec![]);
    game.turn = 150;
    game.winner = Some(0);
    let change = |own: f64, rival: f64| {
        let table = table(&game, |pid| Some([own, rival][pid]), |_| vec![]).unwrap();
        elo(&table, 0) - own
    };
    assert!(change(1200.0, 1600.0) > change(1500.0, 1500.0) + 50.0);
    assert!(change(1500.0, 1500.0) > change(1600.0, 1200.0) + 50.0);
}

#[test]
fn whoever_did_not_win_is_placed_by_how_close_it_came() {
    let mut game = game_of(4, vec![]);
    game.turn = 150;
    game.winner = Some(0);
    let table = table(&game, rated, racing(1, 153.0)).unwrap();
    assert!(elo(&table, 1) > elo(&table, 2) + 20.0);
    assert!(elo(&table, 0) > elo(&table, 1));
}

#[test]
fn a_finish_counts_the_rivals_left_behind() {
    let mut game = game_of(4, vec![]);
    game.turn = 150;
    let clocks = |pid: usize| vec![("science", [190.0, 153.0, 170.0, 200.0][pid])];
    let stopped = finish(&game, clocks).unwrap();
    assert_eq!(stopped[&1], 1.0, "the closest, when nobody won");
    assert!(stopped[&1] > stopped[&2] && stopped[&2] > stopped[&0] && stopped[&0] > stopped[&3]);
    game.winner = Some(3);
    let won = finish(&game, clocks).unwrap();
    assert_eq!(won[&3], 1.0, "whoever wins has beaten everybody");
    assert_eq!(
        won.values().sum::<f64>(),
        2.0,
        "half the pairs, whoever they are"
    );
    assert!(won[&1] > won[&2] && won[&2] > won[&0]);
    game.players[1].alive = false;
    assert_eq!(
        finish(&game, clocks).unwrap()[&1],
        0.0,
        "out of the game is last"
    );
    // The place the reading of a finished game goes by is the same one.
    let table = table(&game, rated, clocks).unwrap();
    assert!(elo(&table, 2) > elo(&table, 0) && elo(&table, 0) > elo(&table, 1));
}

#[test]
fn an_unrated_player_is_read_off_the_board_from_the_tenth_turn() {
    let mut game = game_of(4, vec![]);
    let rating = |pid: usize| (pid != 0).then_some(1500.0);
    game.turn = 9;
    let early = table(&game, rating, |_| vec![]).unwrap();
    assert!(early[&0].reading.is_none() && early[&1].reading.is_some());
    game.turn = 60;
    let level = table(&game, rating, racing(0, 200.0)).unwrap()[&0];
    let ahead = table(&game, rating, racing(0, 110.0)).unwrap()[&0];
    let (level, ahead) = (level.reading.unwrap(), ahead.reading.unwrap());
    assert!(!level.rated && ahead.own > level.own && ahead.elo > level.elo);
    // Half as far in at Standard, where a turn is worth half as much.
    game.speed = "standard".into();
    game.turn = 18;
    assert!(table(&game, rating, |_| vec![]).unwrap()[&0]
        .reading
        .is_none());
}

/// No input ever counts against a seat, whatever the next fit finds.
#[test]
fn the_model_never_rewards_having_less() {
    let model = model();
    for size in SIZES {
        for rule in ["", " bonus", " faithless", " bonus faithless"] {
            let table = &model.tables[&format!("{size}{rule}")];
            assert!(table.strength.iter().all(|worth| *worth > 0.0));
            assert_eq!(
                (table.win.len(), table.order.len()),
                (2 * INPUTS, 2 * INPUTS)
            );
            let mut weights = table.win.iter().chain(&table.order);
            assert!(weights.all(|weight| *weight >= 0.0), "{size}{rule}");
        }
    }
    assert_eq!(model.play.len(), model.knots.len());
    assert_eq!(model.unsure.len(), model.knots.len());
    for row in &model.play {
        assert_eq!(row.len(), SIZES.len() + 2 * BOARD + 2);
        assert!(row[SIZES.len()..].iter().all(|weight| *weight >= 0.0));
    }
    assert!(NAMES.iter().all(|name| model.floors.contains_key(*name)));
    assert!(model.win_gain + model.place_gain <= 380.0);
}

/// Where the turn limit crowns the top Score, the Score says more as it nears. The
/// leader's own clock, which reads the limit, says nothing the others' do not.
#[test]
fn the_score_decides_as_the_limit_nears() {
    let mut game = game_of(4, vec![]);
    game.victory_conditions = crate::game::VictoryConditions::parse("score").unwrap();
    let edge = |game: &Game| {
        let even = table(game, rated, |_| vec![]).unwrap();
        let held = table(game, rated, |pid| {
            vec![("score", 250.0); usize::from(pid == 0)]
        })
        .unwrap();
        for pid in 0..4 {
            assert!((even[&pid].now - held[&pid].now).abs() < 1e-9);
        }
        let best = (0..4).max_by_key(|pid| game.score(*pid)).unwrap();
        let worst = (0..4).min_by_key(|pid| game.score(*pid)).unwrap();
        assert!(
            game.score(best) > game.score(worst),
            "the fixture has a leader"
        );
        even[&best].now - even[&worst].now
    };
    let city = game.player_city_ids(2)[0];
    game.cities.get_mut(&city).unwrap().pop = 12;
    game.turn = 120;
    let early = edge(&game);
    game.turn = 245;
    assert!(edge(&game) > early && early > 0.0);
}

/// A bonus is not skill: with the same empire, whoever had less help has played better.
#[test]
fn help_is_taken_off_an_unrated_players_reading() {
    let mut game = game_of(4, vec![]);
    game.turn = 80;
    let own = |game: &Game| {
        let rating = |pid: usize| (pid != 0).then_some(1500.0);
        table(game, rating, racing(0, 200.0)).unwrap()[&0]
            .reading
            .unwrap()
            .own
    };
    let level = own(&game);
    game.difficulty = "deity".into();
    game.human_seats.insert(0);
    assert!(own(&game) > level + 50.0);
}

#[test]
fn teammates_share_a_chance_and_are_not_rivals() {
    let mut game = game_of(4, vec![Some(0), Some(0), Some(1), Some(1)]);
    game.turn = 100;
    let table = table(&game, rated, racing(0, 120.0)).unwrap();
    assert_eq!(table[&0].now, table[&1].now);
    assert!((table[&0].now + table[&2].now - 1.0).abs() < 1e-9);
    assert!(elo(&table, 1) > elo(&table, 2));
}

#[test]
fn a_board_the_fit_never_saw_has_no_reading() {
    let mut game = game_of(4, vec![]);
    game.start_era = 2;
    assert!(table(&game, rated, |_| vec![]).is_none());
    let mut options = GameOptions::new(2, 10, 10, 90_411, 250, 0);
    options.map_script = crate::setup::MapScript::Battlefield;
    assert!(table(&Game::new_with(options), rated, |_| vec![]).is_none());
}

/// A religious win said to be near for a hundred turns is not as near as it was
/// when the clock first said so.
#[test]
fn a_religious_clock_is_believed_less_as_the_game_goes_on() {
    let mut game = game_of(4, vec![]);
    game.max_turns = 1000;
    let pace = stretch(&game);
    // Online turns to a win that its clock says is twenty of them off.
    let near = |game: &Game, road| soonest(game, &[(road, f64::from(game.turn) + 20.0 * pace)]);
    let at = |game: &mut Game, online: f64| game.turn = (online * pace) as u32;
    at(&mut game, 60.0);
    assert!(near(&game, "religious") < 20.0 && (near(&game, "science") - 20.0).abs() < 1e-9);
    at(&mut game, 160.0);
    assert!(near(&game, "religious") > 30.0 && (near(&game, "science") - 20.0).abs() < 1e-9);
    // One that is there is there.
    assert_eq!(soonest(&game, &[("religious", f64::from(game.turn))]), 0.0);
}

/// One seat against the site's own rivals is a person's table, bonuses or not. With a
/// rated agent among the rivals it is not, and every kind has its numbers.
#[test]
fn a_persons_table_is_a_kind_of_its_own() {
    let mut game = game_of(4, vec![]);
    let named = |game: &Game, rating: &dyn Fn(usize) -> Option<Rated>| {
        kind(game, &seated(game, rating, |_| vec![]))
    };
    let rivals = house();
    let house = |pid: usize| if pid == 0 { None } else { rivals };
    let chosen = |pid: usize| if pid < 2 { Some(1500.0.into()) } else { rivals };
    assert_eq!(named(&game, &house), "4 house");
    assert_eq!(named(&game, &chosen), "4");
    game.difficulty = "deity".to_string();
    game.human_seats.insert(0);
    assert_eq!(named(&game, &house), "4 house");
    assert_eq!(named(&game, &chosen), "4 bonus");
    game.victory_conditions.religious = false;
    assert_eq!(named(&game, &house), "4 house faithless");
    for size in SIZES {
        for rule in ["", " bonus", " house"] {
            for faith in ["", " faithless"] {
                assert!(model().tables.contains_key(&format!("{size}{rule}{faith}")));
            }
        }
    }
}

/// Between agents the chances go by how each plays now at such a table, and the reading
/// still starts from the published rating.
#[test]
fn an_even_table_goes_by_how_the_agents_play_now() {
    let mut game = game_of(6, vec![]);
    let agents = ["holy", "swing", "jack", "forward", "foundry"];
    let rated = |pid: usize| {
        let agent = agents.get(pid).copied();
        agent.map(|agent| Rated {
            elo: 1500.0,
            agent: Some(agent),
        })
    };
    let none = |_: usize| vec![];
    let known = &setups()["continents6"].elo;
    let chances = |game: &Game| -> Vec<(f64, f64)> {
        let table = table(game, rated, none).unwrap();
        let seats = (0..5).map(|pid| (known[agents[pid]], table[&pid].start));
        seats.collect()
    };
    let even = chances(&game);
    for (form, chance) in &even {
        for (other, its) in &even {
            assert_eq!(form > other, chance > its, "{even:?}");
        }
    }
    for pid in 0..5 {
        let read = table(&game, rated, none).unwrap()[&pid].reading.unwrap();
        assert_eq!((read.own, read.rated), (1500.0, true));
    }
    // Nobody measured how they do where some have a bonus, so there the rating counts.
    game.difficulty = "deity".to_string();
    game.human_seats.insert(5);
    let uneven = chances(&game);
    assert!(uneven.iter().all(|(_, chance)| *chance == uneven[0].1));
}

/// A table is read as the measured kind nearest to it, by size and then by victories.
#[test]
fn a_table_is_read_as_the_nearest_measured_kind() {
    let nearest = |game: &Game| {
        let of = form(game);
        let found = setups()
            .iter()
            .find(|(_, setup)| std::ptr::eq(&setup.elo, of));
        found.unwrap().0.as_str()
    };
    assert_eq!(nearest(&game_of(2, vec![])), "pangaea2");
    assert_eq!(nearest(&game_of(4, vec![])), "default4");
    let mut game = game_of(8, vec![]);
    assert_eq!(nearest(&game), "continents6");
    game.victory_conditions.diplomatic = false;
    assert_eq!(nearest(&game), "continents6_no_diplo");
    game.victory_conditions.religious = false;
    assert_eq!(nearest(&game), "continents6_no_diplo_religion");
    game.victory_conditions.culture = false;
    game.victory_conditions.science = false;
    assert_eq!(nearest(&game), "continents6_domination");
}
