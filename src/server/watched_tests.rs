//! What the Simulator's turn buttons promise: a turn gone back to is the turn
//! that was played, to the last bit, and going on from it plays the same game.

use serde_json::{json, Value};

use super::super::{stock_opening_params, MapScript, MapTopology, Params, Session};
use super::*;

/// A small table that plays itself, quick enough to play again and again.
fn table(seed: u64) -> Session {
    let mut params: Params = stock_opening_params(seed);
    params.num_players = 2;
    params.num_city_states = 1;
    params.width = 24;
    params.height = 16;
    params.map_topology = MapTopology::Flat;
    params.map_script = MapScript::Pangaea;
    Session::new(params)
}

/// [`table`] with its two players named. Whom a table deals follows the
/// published ratings, and a duel this small between two others can be over
/// before the turn a test plays to.
fn table_of(seed: u64, players: [&str; 2]) -> Session {
    let mut session = table(seed);
    for (seat, name) in players.into_iter().enumerate() {
        let row = crate::strategies::find(name).expect("an agent of the roster");
        session.ais[seat] = row.build();
        session.seat_strategies[seat] = Some(row);
    }
    crate::strategies::announce(&session.seat_strategies, &mut session.ais);
    for ai in &mut session.ais {
        ai.attach_journal(session.journal.handle());
    }
    session.seat_fog();
    session
}

/// The whole world as a save would carry it.
fn world(session: &Session) -> String {
    crate::protocol::save_value(&session.game)
        .expect("a game can be saved")
        .to_string()
}

fn play_to(session: &mut Session, turn: u32) {
    while session.game.turn < turn {
        assert!(!session.game.is_finished(), "the game ended too soon");
        session.step_quietly();
    }
}

/// Ask until the answer says it is there, as the page does.
fn go(session: &mut Session, asked: Value) -> Value {
    let (mut out, _) = session.seek(&asked);
    while out["done"] == json!(false) {
        assert_eq!(out["error"], Value::Null, "{out}");
        let next = if out["to"].is_u64() {
            json!({"to": out["to"]})
        } else {
            json!({"to_era": out["to_era"]})
        };
        out = session.seek(&next).0;
    }
    out
}

#[test]
fn a_turn_gone_back_to_is_the_turn_that_was_played() {
    let mut session = table(7);
    let mut worlds = vec![world(&session)];
    for turn in 2..=48 {
        play_to(&mut session, turn);
        worlds.push(world(&session));
    }
    let at = |turn: u32| &worlds[turn as usize - 1];
    // Back ten and one, on ten and one, and the ends of the row, over turns
    // that are marks and turns that are not.
    let mut turn = 48_i64;
    for by in [-10, -1, -1, 10, 1, -10, -10, -1, 10, 1, 10, -10] {
        turn = (turn + by).min(48);
        let out = go(&mut session, json!({"by": by}));
        assert_eq!(out["turn"], json!(turn), "by {by}: {out}");
        assert_eq!(&world(&session), at(turn as u32), "turn {turn}");
    }
    let out = go(&mut session, json!({"by": -1000}));
    assert_eq!(out["turn"], json!(1));
    assert_eq!(&world(&session), at(1));
    // Played on by the watching loop it is the same game too.
    for turn in 2..=48 {
        play_to(&mut session, turn);
        assert_eq!(&world(&session), at(turn), "turn {turn} played again");
    }
}

#[test]
fn a_round_half_played_is_left_whole() {
    let mut session = table(3);
    play_to(&mut session, 12);
    let twelve = world(&session);
    session.step_quietly();
    assert_eq!(session.game.turn, 12, "one seat of the round has played");
    go(&mut session, json!({"by": -1}));
    assert_eq!(session.game.turn, 11);
    go(&mut session, json!({"by": 1}));
    assert_eq!(world(&session), twelve);
}

#[test]
fn the_eras_are_gone_to_by_their_first_turn() {
    let mut session = table(7);
    let mut dawn = 1;
    while session.game.world_era == 0 {
        session.step_quietly();
        dawn = session.game.turn;
        assert!(!session.game.is_finished(), "no second era");
    }
    let opened = world(&session);
    play_to(&mut session, dawn + 7);
    assert_eq!(
        session.state()["trail"]["eras"],
        json!([[1, 0], [dawn, 1]]),
        "the page is told where the eras begin"
    );
    // To where this era began, and from there to the one before.
    assert_eq!(go(&mut session, json!({"era": -1}))["turn"], json!(dawn));
    assert_eq!(world(&session), opened);
    assert_eq!(go(&mut session, json!({"era": -1}))["turn"], json!(1));
    // On to it again, which is known, in one request.
    let (out, moved) = session.seek(&json!({"era": 1}));
    assert!(moved);
    assert_eq!((&out["turn"], &out["done"]), (&json!(dawn), &json!(true)));
    assert_eq!(world(&session), opened);
    // The era after has not been played yet: it comes in pieces, from the
    // last turn that is known.
    let known = session.trail.marks.last().unwrap().turn;
    let (out, _) = session.seek(&json!({"era": 1, "most": 2}));
    assert_eq!(out["to_era"], json!(2));
    assert_eq!(
        (&out["turn"], &out["done"]),
        (&json!(known + 2), &json!(false))
    );
}

#[test]
fn what_a_mark_does_not_know_of_lets_go_of_the_turns_ahead() {
    let mut session = table(5);
    play_to(&mut session, 30);
    go(&mut session, json!({"to": 12}));
    assert!(session.trail.marks.iter().any(|mark| mark.turn > 12));
    session.set_disaster_frequency(30.0).unwrap();
    assert!(session.trail.marks.iter().all(|mark| mark.turn <= 12));
    // Marks from before the dial was turned carry the old one, and the table
    // keeps the viewer's.
    go(&mut session, json!({"by": -5}));
    assert_eq!(session.game.turn, 7);
    assert_eq!(session.game.disaster_frequency(), 30.0);
}

#[test]
fn going_on_ends_where_the_game_does_and_going_back_undoes_the_result() {
    let mut params = table(9).params;
    params.max_turns = 14;
    let mut session = Session::new(params);
    let out = go(&mut session, json!({"by": 100}));
    assert_eq!(out["finished"], json!(true));
    assert!(session.game.is_finished());
    let out = go(&mut session, json!({"by": -3}));
    assert_eq!(out["finished"], json!(false));
    assert!(!session.game.is_finished());
    assert!(
        !session.seek(&json!({"by": 0})).1,
        "nowhere to go is not a move"
    );
}

#[test]
fn before_a_result_played_on_past_the_way_on_ends_at_it_again() {
    let mut params = table(9).params;
    params.max_turns = 14;
    let mut session = Session::new(params);
    go(&mut session, json!({"by": 100}));
    let result = session.game.turn;
    let decided = world(&session);
    assert!(session.play_on(crate::game::PlayOnMode::LastCivStanding));
    go(&mut session, json!({"to": result + 12}));
    assert_eq!(session.game.turn, result + 12);
    // Back to a turn after the result is still the game played on.
    go(&mut session, json!({"to": result + 7}));
    go(&mut session, json!({"to": result + 11}));
    assert_eq!(session.game.turn, result + 11);
    go(&mut session, json!({"to": 6}));
    let out = go(&mut session, json!({"to": result + 11}));
    assert_eq!(out["finished"], json!(true));
    assert_eq!(world(&session), decided);
}

#[test]
fn a_long_game_keeps_a_bounded_trail() {
    let mut trail = Trail::default();
    let opening = table(1);
    let mark = |turn| Mark {
        turn,
        game: KeptGame::of(&opening.game, None),
        seats: Vec::new(),
        census: SimultaneousCensus::default(),
    };
    let turns = |trail: &Trail| trail.marks.iter().map(|m| m.turn).collect::<Vec<_>>();
    for turn in (1..=2000).filter(|turn| *turn == 1 || turn % STRIDE == 0) {
        if turn % 300 == 0 {
            trail.eras.push((turn, trail.eras.len()));
        }
        trail.marks.push(mark(turn));
        trail.thin(turn, MOST_MARKS);
        assert!(trail.marks.len() <= MOST_MARKS);
        assert_eq!(trail.marks[0].turn, 1, "the first turn is always kept");
        if turn > DENSE_MARKS as u32 * STRIDE {
            let near: Vec<_> = (0..DENSE_MARKS as u32).map(|n| turn - n * STRIDE).collect();
            assert!(near.iter().all(|near| turns(&trail).contains(near)));
        }
    }
    // Gone back to a turn between two far marks, the ones on the way there are
    // the near ones now, and the last turn reached is still kept.
    let far = 2000 - 10 * COARSE_STRIDE;
    for turn in [far - 15, far - 10, far - 5] {
        let at = trail.marks.partition_point(|kept| kept.turn < turn);
        trail.marks.insert(at, mark(turn));
        trail.thin(turn, MOST_MARKS);
        assert!(turns(&trail).contains(&turn));
        assert_eq!(turns(&trail).last(), Some(&2000));
    }
    // Short of memory, few are left, and the first among them.
    trail.thin(2000, FEWEST_MARKS);
    assert_eq!((trail.marks.len(), trail.marks[0].turn), (FEWEST_MARKS, 1));
}

#[test]
fn a_thought_of_a_turn_taken_back_is_let_go_of() {
    let mut session = table(7);
    play_to(&mut session, 20);
    let thoughts = |session: &Session| -> Vec<u64> {
        session.reasoning_json(0)["thoughts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|thought| thought["turn"].as_u64().unwrap())
            .collect()
    };
    let before = thoughts(&session);
    assert!(before.iter().any(|turn| *turn >= 14));
    let cursor = session.reasoning_json(0)["cursor"].clone();
    go(&mut session, json!({"to": 14}));
    assert!(thoughts(&session).iter().all(|turn| *turn < 14));
    play_to(&mut session, 20);
    assert_eq!(thoughts(&session), before, "thought again, once each");
    let again = session.reasoning_json(cursor.as_u64().unwrap());
    assert_eq!(again["reset"], json!(false), "a reader's cursor stays good");
}

#[test]
fn a_game_somebody_plays_is_the_debuggers_to_walk() {
    let mut params = table(1).params;
    params.spectate = false;
    let mut session = Session::new(params);
    let (out, moved) = session.seek(&json!({"by": 1}));
    assert!(out["error"].is_string());
    assert!(!moved);
    assert!(session.state().get("trail").is_none());
    for nonsense in [json!({}), json!({"era": 4}), json!({"by": "ten"})] {
        let (out, moved) = table(1).seek(&nonsense);
        assert!(out["error"].is_string(), "{nonsense}");
        assert!(!moved);
    }
}

fn preview(session: &mut Session, turns: u32) -> Value {
    let mut state = json!({});
    session.add_unit_paths(&format!("/state?paths={turns}"), &mut state);
    state
}

#[test]
fn unit_paths_are_the_next_walks_without_advancing_the_table_or_its_journal() {
    for simultaneous in [false, true] {
        let mut session = table(7);
        if simultaneous {
            session.game.turn_structure = crate::setup::TurnStructure::Simultaneous;
        }
        play_to(&mut session, 8);
        if !simultaneous {
            session.step_quietly();
        }
        let now = (session.game.turn, session.game.current);
        let before = world(&session);
        let thoughts = session.journal.len();
        let units = session.game.units.clone();
        let far = preview(&mut session, 6);
        assert_eq!(far["unit_future_turns"], 5);
        let near = preview(&mut session, 1);
        assert_eq!(world(&session), before);
        assert_eq!(session.journal.len(), thoughts);
        assert!(session.trail.preview.as_ref().unwrap().cursor().0 >= now.0 + 5);
        assert!(!near["unit_future_paths"].as_array().unwrap().is_empty());
        let mut walked = Vec::new();
        for (length, expected) in [(1, near), (5, far)] {
            while (session.game.turn, session.game.current) < (now.0 + length, now.1) {
                let old = session.game.chronicle.unit_move_trails.len();
                session.step_quietly();
                for trail in session.game.chronicle.unit_move_trails.iter().skip(old) {
                    if units.contains_key(&trail.unit) {
                        walked.push(trail.clone());
                    }
                }
            }
            assert_eq!(expected["unit_future_paths"], json!(walked));
        }
    }
}

#[test]
fn a_traders_future_becomes_its_tail_out_and_back() {
    let mut session = table(7);
    let game = &mut session.game;
    // A four-tile route, one round trip left.
    for pos in (4..=8).map(|x| (x, 6)) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.river_edges = [false; 6];
    }
    game.place_city(0, (4, 6), None);
    let city = game.place_city(0, (8, 6), None);
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    let unit = game.spawn_test_unit("trader", 0, (4, 6));
    game.apply(0, &crate::game::Action::TradeRoute { unit, city })
        .unwrap();
    assert!(!game.units.contains_key(&unit));
    let start = game.turn;
    game.routes[0].ends = start + 8;
    let steps = |state: &Value, key: &str| {
        state[key]
            .as_array()
            .unwrap()
            .iter()
            .filter(|walk| walk["unit"] == unit)
            .cloned()
            .collect::<Vec<_>>()
    };
    let future = |session: &mut Session, span| steps(&preview(session, span), "unit_future_paths");
    let tail = |session: &Session| steps(&session.state(), "unit_move_trails");
    let first = future(&mut session, 1);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["path"], json!([[4, 6], [5, 6]]));
    assert!(tail(&session).is_empty());
    session.step_quietly();
    assert_eq!(session.game.turn, start);
    assert_eq!(tail(&session), first);
    let at = session.state()["road_traders"][0]["pos"].clone();
    assert_eq!(at, first[0]["path"][1]);
    let next = future(&mut session, 5);
    assert_eq!(next.len(), 5);
    assert_eq!(next[0]["path"][0], at);
    assert_eq!(next[0]["turn"], start + 1);
    assert_eq!(next[2]["path"], json!([[7, 6], [8, 6]]));
    assert_eq!(next[3]["path"], json!([[8, 6], [7, 6]]));
    session.set_view_player(Some(1)).unwrap();
    assert!(future(&mut session, 5).is_empty());
    session.set_view_player(Some(0)).unwrap();
    assert_eq!(future(&mut session, 5), next);
    play_to(&mut session, start + 6);
    assert_eq!(tail(&session)[1..], next);
    let last = future(&mut session, 5);
    assert_eq!(last.len(), 2);
    assert_eq!(last[1]["path"], json!([[5, 6], [4, 6]]));
    assert!(session.take_turn_ahead());
    assert_eq!(tail(&session).last(), last.first());
}

#[test]
fn unit_paths_follow_the_view_and_are_discarded_on_rewind_or_off() {
    let mut session = table(7);
    play_to(&mut session, 10);
    let all = preview(&mut session, 2);
    let paths = all["unit_future_paths"].as_array().unwrap();
    assert!(paths.iter().any(|path| path["owner"] != 0));
    session.set_view_player(Some(0)).unwrap();
    let own: Vec<_> = paths.iter().filter(|path| path["owner"] == 0).collect();
    assert!(!own.is_empty());
    assert_eq!(preview(&mut session, 2)["unit_future_paths"], json!(own));
    go(&mut session, json!({"by": -1}));
    assert!(session.trail.preview.is_none());
    assert_eq!(preview(&mut session, 1)["unit_future_turns"], 1);
    assert_eq!(preview(&mut session, 0), json!({}));
    assert!(session.trail.preview.is_none());
    session.params.spectate = false;
    assert_eq!(preview(&mut session, 1), json!({}));
    assert!(session.trail.preview.is_none());
}

/// Go on to the next turn as a page at Lightning does that shows the units'
/// next `turns`: by the turn played ahead where there is one.
fn page_turn(session: &mut Session, turns: u32) -> (bool, Value) {
    let turn = session.game.turn;
    let ahead = session.take_turn_ahead();
    while session.game.turn == turn && !session.game.is_finished() {
        assert!(!ahead, "a turn taken is a whole one");
        session.step_quietly();
    }
    (ahead, preview(session, turns))
}

/// Everything the table is made of: the world, what a page is told of it, what
/// the agents thought and the marks behind it.
fn table_top(session: &mut Session) -> (String, Value, crate::reasoning::Delta, Vec<u32>) {
    (
        world(session),
        session.state(),
        session.journal.since(0),
        session.trail.marks.iter().map(|mark| mark.turn).collect(),
    )
}

#[test]
fn a_turn_played_ahead_is_the_turn_the_table_plays() {
    for (seed, players, simultaneous) in [
        (7, ["holy", "siege"], false),
        (8, ["jack", "holy"], false),
        (8, ["holy", "siege"], true),
    ] {
        let mut page = table_of(seed, players);
        let mut plain = table_of(seed, players);
        if simultaneous {
            for session in [&mut page, &mut plain] {
                session.game.turn_structure = crate::setup::TurnStructure::Simultaneous;
            }
        }
        let mut taken = 0;
        for turn in 2..=40 {
            let (ahead, shown) = page_turn(&mut page, 1);
            taken += usize::from(ahead);
            play_to(&mut plain, turn);
            assert_eq!(table_top(&mut page), table_top(&mut plain), "turn {turn}");
            // The paths are those of a copy made there and then.
            plain.trail.preview = None;
            assert_eq!(shown, preview(&mut plain, 1), "turn {turn}");
        }
        assert_eq!(taken, 38, "every turn after the first shown");
        // Beyond the recent turns, both tables rebuild from the same
        // mark, giving the thoughts the same fresh journal ids.
        for session in [&mut page, &mut plain] {
            go(session, json!({"by": -17}));
        }
        // And to its end, which is played by the seats themselves.
        while !plain.game.is_finished() {
            let turn = plain.game.turn;
            while plain.game.turn == turn && !plain.game.is_finished() {
                plain.step_quietly();
            }
            page_turn(&mut page, 1);
            assert_eq!(table_top(&mut page), table_top(&mut plain), "turn {turn}");
        }
    }
}

#[test]
fn a_turn_is_not_taken_from_a_copy_of_another_game() {
    let mut page = table(7);
    play_to(&mut page, 10);
    assert!(!page.take_turn_ahead(), "nothing is played ahead");
    preview(&mut page, 1);
    // Every change from outside the game.
    let changes: [fn(&mut Session); 4] = [
        |session| session.set_fog_honest(!session.fog_honest()),
        |session| session.set_disaster_frequency(3.0).unwrap(),
        |session| {
            go(session, json!({"by": -1}));
        },
        |session| {
            preview(session, 0);
        },
    ];
    for (which, change) in changes.into_iter().enumerate() {
        let mut changed = table(7);
        play_to(&mut changed, 10);
        preview(&mut changed, 1);
        change(&mut changed);
        assert!(!changed.take_turn_ahead(), "change {which}");
    }
    // With the round half played the copy is on its way to the same seat of
    // the next, and that is no turn's opening.
    page.step_quietly();
    preview(&mut page, 1);
    assert!(!page.take_turn_ahead());
    // Of two turns played ahead, only the first one goes on the table.
    let mut far = table(7);
    play_to(&mut far, 10);
    preview(&mut far, 2);
    assert!(far.take_turn_ahead());
    assert_eq!(far.game.turn, 11);
    // Then the seats play, and it is the same game whatever was shown.
    let mut plain = table(7);
    play_to(&mut plain, 30);
    for session in [&mut page, &mut far] {
        for shown in [2, 1, 5, 0, 1, 1, 3, 1].into_iter().cycle() {
            if session.game.turn == 30 {
                break;
            }
            page_turn(session, shown);
        }
        assert_eq!(table_top(session), table_top(&mut plain));
    }
}

#[test]
fn arrows_exchange_recent_rounds_with_their_walks_and_thoughts() {
    for simultaneous in [false, true] {
        let mut table = table_of(7, ["holy", "siege"]);
        if simultaneous {
            table.game.turn_structure = crate::setup::TurnStructure::Simultaneous;
        }
        let mut seen = Vec::new();
        let read = |table: &mut Session| {
            let mut thoughts = table.journal.since(0).thoughts;
            for thought in &mut thoughts {
                thought.id = 0; // A reader keeps its cursor when a turn is taken back.
            }
            (world(table), preview(table, 1), thoughts)
        };
        for _ in 1..=22 {
            seen.push(read(&mut table));
            assert!(table.take_turn_ahead());
        }
        seen.push(read(&mut table));
        assert_eq!(table.trail.recent.past.len(), 12);
        for step in 1..=12 {
            let (out, moved) = table.seek(&json!({"by": -1, "most": 1}));
            assert!(moved && out["done"] == true);
            assert_eq!(table.trail.recent.future.len(), step + 1);
            assert_eq!(read(&mut table), seen[22 - step]);
            assert!(
                table.trail.preview.is_none(),
                "no second simulation for the paths"
            );
        }
        table.set_view_player(Some(0)).unwrap();
        let paths = preview(&mut table, 1);
        let own: Vec<_> = seen[10].1["unit_future_paths"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|walk| walk["owner"] == 0)
            .collect();
        assert_eq!(paths["unit_future_paths"], json!(own));
        table.set_view_player(None).unwrap();
        for (step, expected) in seen.iter().enumerate().skip(11) {
            if step % 2 == 0 {
                assert!(table.take_turn_ahead());
            } else {
                go(&mut table, json!({"by": 1}));
            }
            assert_eq!(table.trail.recent.future.len(), 23 - step);
            assert_eq!(&read(&mut table), expected);
        }
        assert!(table.take_turn_ahead());
        assert_eq!(table.game.turn, 24);
    }
}

#[test]
fn a_return_to_the_last_picture_does_not_replay_its_paths() {
    for span in [1, 3, 5] {
        let mut page = table_of(7, ["holy", "siege"]);
        let mut plain = table_of(7, ["holy", "siege"]);
        for _ in 1..20 {
            preview(&mut page, span);
            assert!(page.take_turn_ahead());
        }
        play_to(&mut plain, 20);
        let paths = preview(&mut page, span);
        assert_eq!(paths, preview(&mut plain, span));
        for by in [1, 10] {
            go(&mut page, json!({"by": -by}));
            for _ in 0..by {
                preview(&mut page, span);
                assert!(page.take_turn_ahead());
            }
            assert_eq!(preview(&mut page, span), paths);
            assert!(page.trail.preview.is_none(), "all the walks were held");
            assert_eq!(world(&page), world(&plain));
        }
        // When a new walk is needed, start after the last one already
        // played. The table itself stays where it was.
        assert_eq!(UnitPreview::new(&page).unwrap().game.turn, 20 + span);
        for _ in 0..=span {
            assert!(page.take_turn_ahead());
            play_to(&mut plain, page.game.turn);
            assert_eq!(preview(&mut page, span), preview(&mut plain, span));
            assert_eq!(world(&page), world(&plain));
        }
    }
}

#[test]
fn a_long_rewind_keeps_the_return_trip_only_when_asked() {
    for (seed, simultaneous, span) in [(7, false, 1), (8, true, 5)] {
        let mut page = table_of(seed, ["holy", "siege"]);
        if simultaneous {
            page.game.turn_structure = crate::setup::TurnStructure::Simultaneous;
        }
        let read = |page: &mut Session| {
            let mut thoughts = page.journal.since(0).thoughts;
            for thought in &mut thoughts {
                thought.id = 0;
            }
            (world(page), preview(page, span), thoughts)
        };
        let mut pictures = vec![read(&mut page)];
        for _ in 1..33 {
            assert!(page.take_turn_ahead());
            pictures.push(read(&mut page));
        }
        assert_eq!(page.trail.recent.past.len(), RECENT_TURNS);
        // A gap longer than the ordinary history and several requests
        // from a single press. Every opening on either side must agree.
        page.trail
            .marks
            .retain(|mark| mark.turn == 1 || mark.turn == 20);
        for to in (1..33).rev() {
            let request = json!({"to": to, "most": 2, "retain": 100});
            for _ in 0..COARSE_STRIDE {
                let (answer, _) = page.seek(&request);
                assert!(answer["error"].is_null());
                if answer["done"] == true {
                    break;
                }
            }
            assert_eq!(page.game.turn as usize, to);
            assert_eq!(read(&mut page), pictures[to - 1], "back to {to}");
            assert_eq!(page.trail.recent.future.len(), 33 - to + span as usize);
        }
        for picture in pictures.iter().skip(1) {
            assert!(page.take_turn_ahead());
            assert_eq!(&read(&mut page), picture);
            assert!(page.trail.preview.is_none());
        }
        assert!(page.trail.recent.beyond.is_empty());
        // Turn around once more. None of the 32 steps, either way,
        // should have to play from a mark or make a new preview.
        assert_eq!(page.trail.recent.past.len(), 32);
        assert!(page.rewind_recent(1));
        assert_eq!(read(&mut page), pictures[0]);
        for picture in pictures.iter().skip(1) {
            assert!(page.take_turn_ahead());
            assert_eq!(&read(&mut page), picture);
            assert!(page.trail.preview.is_none());
        }
        // Fresh play goes straight back to the usual memory allowance,
        // including when the next opening was in the old unit paths.
        assert!(page.take_turn_ahead());
        assert_eq!(page.trail.recent.past.len(), RECENT_TURNS);
    }
}

#[test]
fn an_empty_journal_gets_the_saved_decisions_before_a_rewound_opening() {
    let mut page = table_of(7, ["holy", "siege"]);
    for _ in 1..7 {
        preview(&mut page, 1);
        assert!(page.take_turn_ahead());
    }
    let mut first = page.journal.since(0);
    first.thoughts.retain(|thought| thought.turn < 5);
    assert!(!first.thoughts.is_empty());
    // The last few thousand decisions have fallen out of the ring.
    page.journal.take();
    assert!(page.rewind_recent(5));
    let mut again = page.journal.since(first.cursor);
    assert!(!again.reset);
    assert!(again.cursor > first.cursor);
    for thought in first.thoughts.iter_mut().chain(&mut again.thoughts) {
        thought.id = 0;
    }
    assert_eq!(first.thoughts, again.thoughts);
    assert!(page.rewind_recent(4));
    assert!(page.journal.since(again.cursor).thoughts.is_empty());
}

#[test]
fn a_change_while_rebuilding_a_gap_discards_the_rounds_beyond_it() {
    let mut page = table_of(7, ["holy", "siege"]);
    for _ in 1..23 {
        preview(&mut page, 1);
        assert!(page.take_turn_ahead());
    }
    preview(&mut page, 1);
    page.trail.marks.truncate(1);
    go(&mut page, json!({"by":-12, "retain":100}));
    let (out, _) = page.seek(&json!({"by":-1, "most":1, "retain":100}));
    assert_eq!(out["done"], false);
    assert!(!page.trail.recent.beyond.is_empty());
    page.set_disaster_frequency(10.0).unwrap();
    assert!(page.trail.recent.beyond.is_empty());
    assert!(page.trail.changed > page.trail.marks[0].turn);
}

#[test]
fn the_return_trip_fits_the_request_and_the_remaining_memory() {
    let limit = |turns, mib| Recent::return_limit(&json!({"retain":turns}), mib);
    assert_eq!(limit(0, 50), 0);
    assert_eq!(limit(30, 100), 37);
    assert!(limit(30, 140) < 30);
    assert_eq!(limit(30, 144), 0);
    assert_eq!(limit(100, 220), 107);
    assert_eq!(limit(100, 224), 37);
    assert!(limit(100, 240) < 100);
    assert_eq!(limit(100, 250), 0);
    assert_eq!(limit(1000, 50), 0);
}

#[test]
fn a_different_setting_or_one_seat_played_breaks_the_chain() {
    let mut table = table(7);
    for _ in 0..5 {
        preview(&mut table, 1);
        go(&mut table, json!({"by": 1}));
    }
    go(&mut table, json!({"by": -1}));
    assert_eq!(table.trail.recent.future.len(), 1);
    table.set_disaster_frequency(10.0).unwrap();
    assert!(!table.take_turn_ahead());
    assert!(table.trail.recent.past.is_empty());
    preview(&mut table, 1);
    assert!(table.take_turn_ahead());
    go(&mut table, json!({"by": -1}));
    table.step_quietly();
    assert!(!table.take_turn_ahead());
    assert!(table.trail.recent.past.is_empty());
    assert!(table.trail.recent.future.is_empty());
}

#[test]
fn longer_paths_play_each_round_once_and_keep_the_same_game() {
    for simultaneous in [false, true] {
        let mut page = table_of(7, ["holy", "siege"]);
        let mut plain = table_of(7, ["holy", "siege"]);
        if simultaneous {
            for session in [&mut page, &mut plain] {
                session.game.turn_structure = crate::setup::TurnStructure::Simultaneous;
            }
        }
        for turn in 1..=24 {
            let span = 2 + turn % 4;
            plain.trail.preview = None;
            plain.trail.recent.clear();
            assert_eq!(preview(&mut page, span), preview(&mut plain, span));
            assert!(page.trail.recent.future.len() < 5);
            assert!(page.take_turn_ahead(), "used the next of {span} at {turn}");
            plain.trail.preview = None;
            plain.trail.recent.clear();
            play_to(&mut plain, turn + 1);
            assert_eq!(table_top(&mut page), table_top(&mut plain), "turn {turn}");
        }
    }
}

#[test]
fn walking_past_the_recent_turns_keeps_the_rounds_replayed_from_a_mark() {
    let mut page = table_of(7, ["holy", "siege"]);
    let mut seen = Vec::new();
    for _ in 1..=32 {
        seen.push(world(&page));
        preview(&mut page, 1);
        assert!(page.take_turn_ahead());
    }
    // Rebuild from an older mark, one round per request. The next back
    // press should have the round that just played.
    go(&mut page, json!({"to": 9, "most": 1}));
    assert_eq!(world(&page), seen[8]);
    assert!(!page.trail.recent.past.is_empty());
    go(&mut page, json!({"by": -1}));
    assert_eq!(page.trail.recent.future.len(), 1);
    assert_eq!(world(&page), seen[7]);
    page.step_quietly();
    go(&mut page, json!({"by": -1}));
    assert_eq!(world(&page), seen[6]);
    assert!(page.trail.recent.future.is_empty());
    page_turn(&mut page, 1);
    assert_eq!(world(&page), seen[7]);
}

#[test]
fn the_last_picture_can_be_taken_back_and_played_to_the_same_result() {
    let mut params = table(9).params;
    params.max_turns = 14;
    let mut page = Session::new(params);
    let mut seen = Vec::new();
    preview(&mut page, 1);
    while !page.game.is_finished() {
        seen.push(world(&page));
        page_turn(&mut page, 1);
    }
    let result = world(&page);
    let last = page.game.turn;
    for turn in (last - 10..last).rev() {
        assert!(!page.trail.recent.past.is_empty());
        go(&mut page, json!({"by": -1}));
        assert_eq!(world(&page), seen[turn as usize - 1]);
    }
    while !page.game.is_finished() {
        page_turn(&mut page, 1);
    }
    assert_eq!(world(&page), result);
}

#[test]
fn an_arrow_catches_up_with_a_page_two_pictures_behind() {
    let mut page = table_of(7, ["holy", "siege"]);
    let mut seen = Vec::new();
    for _ in 1..=22 {
        seen.push(world(&page));
        preview(&mut page, 1);
        assert!(page.take_turn_ahead());
    }
    // The page shows 21 and asks for 20. The engine already has 23.
    // There is a mark at 20 that would throw away the whole chain.
    for turn in (11..=20).rev() {
        let (out, moved) = page.seek(&json!({"to": turn, "most": 4}));
        assert!(moved && out["done"] == true);
        assert_eq!(world(&page), seen[turn - 1]);
        assert_eq!(page.trail.recent.future.len(), 23 - turn);
    }
    for expected in &seen[11..] {
        assert!(page.take_turn_ahead());
        assert_eq!(&world(&page), expected);
    }
}
