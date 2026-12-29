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
fn racing(pid: usize, turn: f64) -> impl Fn(usize) -> Option<f64> {
    move |seat| Some(if seat == pid { turn } else { 200.0 })
}

fn elo(table: &BTreeMap<usize, Forecast>, pid: usize) -> f64 {
    table[&pid].reading.expect("a reading").elo
}

#[test]
fn a_rated_player_starts_the_game_at_its_own_rating() {
    let game = game_of(4, vec![]);
    let ratings = [1200.0, 1400.0, 1600.0, 1800.0];
    let table = table(&game, |pid| Some(ratings[pid]), |_| None).unwrap();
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
        let table = table(&game, |pid| Some([own, rival][pid]), |_| None).unwrap();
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
fn an_unrated_player_is_read_off_the_board_from_the_tenth_turn() {
    let mut game = game_of(4, vec![]);
    let rating = |pid: usize| (pid != 0).then_some(1500.0);
    game.turn = 9;
    let early = table(&game, rating, |_| None).unwrap();
    assert!(early[&0].reading.is_none() && early[&1].reading.is_some());
    game.turn = 60;
    let level = table(&game, rating, racing(0, 200.0)).unwrap()[&0];
    let ahead = table(&game, rating, racing(0, 110.0)).unwrap()[&0];
    let (level, ahead) = (level.reading.unwrap(), ahead.reading.unwrap());
    assert!(!level.rated && ahead.own > level.own && ahead.elo > level.elo);
    // Half as far in at Standard, where a turn is worth half as much.
    game.speed = "standard".into();
    game.turn = 18;
    assert!(table(&game, rating, |_| None).unwrap()[&0]
        .reading
        .is_none());
}

/// No input ever counts against a seat, whatever the next fit finds.
#[test]
fn the_model_never_rewards_having_less() {
    let model = model();
    assert_eq!(model.win.len(), 2 * INPUTS);
    assert_eq!(model.order.len(), 2 * INPUTS);
    assert_eq!(model.play.len(), model.knots.len());
    assert_eq!(model.unsure.len(), model.knots.len());
    assert!(model
        .win
        .iter()
        .chain(&model.order)
        .all(|weight| *weight >= 0.0));
    for row in &model.play {
        assert_eq!(row.len(), INPUTS);
        assert!(row[1..].iter().all(|weight| *weight >= 0.0));
    }
    assert!(NAMES.iter().all(|name| model.floors.contains_key(*name)));
    assert!(model.win_gain + model.place_gain <= 380.0);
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
    assert!(table(&game, rated, |_| None).is_none());
    let mut options = GameOptions::new(2, 10, 10, 90_411, 250, 0);
    options.map_script = crate::setup::MapScript::Battlefield;
    assert!(table(&Game::new_with(options), rated, |_| None).is_none());
}
