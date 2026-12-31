use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use crate::strategies::{announce, find, line_up};
use VictoryTarget::{Culture, Diplomacy, Religion};

const EVERY: &str = "science,culture,religious,diplomatic,domination,score";

fn lobby(majors: usize, difficulty: &str, victories: &str) -> Game {
    let mut g = Game::new_full(majors, 60, 40, 612_028, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    for player in g.players.iter_mut().take(majors) {
        player.civ = "Rome".to_string();
    }
    g.difficulty = difficulty.to_string();
    g.victory_conditions = VictoryConditions::parse(victories).unwrap();
    g
}

/// The seat of the first name in `line`, once it has read the others and chosen.
/// A name that is not of the roster is somebody nobody knows.
fn seated(g: &Game, line: &str, pid: usize) -> AdvancedAi {
    let rows: Vec<_> = line.split(',').map(find).collect();
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.read_the_line_up(&line_up(&rows));
    ai.choose_early_victory(g, pid);
    ai
}

fn opening(g: &Game, line: &str, pid: usize) -> Option<VictoryTarget> {
    seated(g, line, pid).victory_target()
}

#[test]
fn a_free_seat_takes_the_race_the_named_players_left() {
    let six = lobby(6, "prince", EVERY);
    for (line, expected) in [
        ("jack,holy,tourist,siege,moonshot,foundry", Diplomacy),
        ("jack,swing,tourist,siege,moonshot,foundry", Religion),
        // Both taken: a second seat on Diplomacy.
        ("jack,swing,holy,siege,moonshot,foundry", Diplomacy),
        // The last free seat chooses first.
        ("jack,swing,tourist,siege,moonshot,forward", Diplomacy),
        // Nobody free runs for Culture beside players that fight its leader.
        ("jack,swing,holy,siege,moonshot,forward", Diplomacy),
    ] {
        assert_eq!(opening(&six, line, 0), Some(expected), "{line}");
    }
    let four = lobby(4, "prince", EVERY);
    for (line, expected) in [
        ("jack,holy,tourist,siege", Diplomacy),
        ("jack,swing,tourist,siege", Religion),
        ("jack,swing,holy,siege", Diplomacy),
    ] {
        assert_eq!(opening(&four, line, 0), Some(expected), "{line}");
    }
}

#[test]
fn it_stays_in_a_religion_it_has_to_itself() {
    let g = lobby(6, "prince", EVERY);
    let line = "jack,swing,tourist,siege,moonshot,foundry";
    assert!(!seated(&g, line, 0).chose_its_lane, "as HolyRoller does");
    let line = "jack,holy,tourist,siege,moonshot,foundry";
    assert!(seated(&g, line, 0).chose_its_lane);
}

#[test]
fn a_line_up_without_such_a_player_changes_nothing() {
    let split = |g: &Game, line: &str, why: &str| {
        let majors = line.split(',').count();
        for pid in 0..majors {
            assert_eq!(
                opening(g, line, pid),
                AdvancedAi::split_opening(g, pid, majors),
                "{why}, seat {pid}"
            );
        }
    };
    let six = lobby(6, "prince", EVERY);
    split(&six, "jack,forward,jack,jack,forward,jack", "all free");
    split(&six, "jack,foundry,jack,person,jack,stock", "nobody named");
    let closed = lobby(6, "prince", "science,culture,religious,domination,score");
    split(
        &closed,
        "jack,forward,jack,jack,forward,jack",
        "no Congress",
    );
}

#[test]
fn beside_a_named_player_no_free_seat_runs_for_culture() {
    let six = lobby(6, "prince", EVERY);
    for named in ["tourist", "siege", "moonshot", "swing", "holy"] {
        let line = format!("jack,jack,jack,jack,jack,{named}");
        for pid in 0..5 {
            let race = opening(&six, &line, pid);
            assert!(
                race.is_some() && race != Some(Culture),
                "{line}, seat {pid}"
            );
        }
    }
    // Without a World Congress it goes to space, and without that it stays.
    for (victories, race) in [
        (
            "science,culture,religious,domination,score",
            VictoryTarget::Science,
        ),
        ("science,culture,domination,score", VictoryTarget::Science),
        ("culture,religious,domination,score", Culture),
    ] {
        for majors in [4, 6] {
            let g = lobby(majors, "prince", victories);
            let named = ["jack", "siege", "jack", "jack", "jack", "jack"][..majors].join(",");
            assert_eq!(opening(&g, &named, 0), Some(race), "{victories}, {majors}");
            let free = vec!["jack"; majors].join(",");
            assert_eq!(opening(&g, &free, 0), Some(Culture), "all free, {majors}");
        }
    }
}

#[test]
fn in_a_person_s_chair_it_plays_for_diplomacy() {
    for (majors, line) in [
        (3, "jack,person,civ6:deity"),
        (4, "jack,tourist,siege,civ6:deity"),
        (6, "civ6:deity,jack,tourist,siege,holy,foundry"),
    ] {
        let mut g = lobby(majors, "deity", EVERY);
        let pid = line.split(',').position(|name| name == "jack").unwrap();
        g.human_seats = [pid].into();
        assert_eq!(opening(&g, line, pid), Some(Diplomacy), "{line}");
        // Nobody said who sits where, as when a person hands a game over.
        assert_eq!(opening(&g, "", pid), Some(Diplomacy), "{line}, unread");
        g.victory_conditions =
            VictoryConditions::parse("science,culture,religious,domination,score").unwrap();
        assert_eq!(
            opening(&g, line, pid),
            AdvancedAi::split_opening(&g, pid, majors)
        );
    }
}

#[test]
fn the_seats_of_a_table_are_told() {
    let rows: Vec<_> = ["swing", "jack", "person"].map(find).into();
    let told = line_up(&rows);
    assert_eq!(
        told,
        [
            SeatPlan::PlaysFor(Diplomacy),
            SeatPlan::Free,
            SeatPlan::Unknown
        ]
    );
    assert_eq!(
        line_up(&[find("foundry"), find("stock")]),
        [SeatPlan::Unknown; 2]
    );
    // Through the box each seat is held in.
    let mut agents: Vec<Box<dyn Ai + Send>> = vec![Box::new(Listener::default())];
    announce(&rows, &mut agents);
    assert_eq!(agents[0].strategy_label(), Some("told"));
}

#[derive(Default)]
struct Listener(bool);

impl Ai for Listener {
    fn take_turn(&mut self, _: &mut Game, _: usize) {}

    fn read_the_line_up(&mut self, line_up: &[SeatPlan]) {
        self.0 = line_up.len() == 3;
    }

    fn strategy_label(&self) -> Option<&'static str> {
        self.0.then_some("told")
    }
}

#[test]
fn beside_a_person_the_seats_play_for_science_without_a_congress() {
    let closed = "science,culture,domination,score";
    // The site announces nobody in a person's game; the test tools announce the free
    // seats and leave the person out.
    let race = |victories: &str, majors: usize, pid: usize, told: Option<&str>| {
        let mut g = lobby(majors, "prince", victories);
        g.human_seats = [0].into();
        let mut ai = AdvancedAi::new();
        ai.enable_adaptive_early_victory();
        if let Some(first) = told {
            let mut line = vec!["jack"; majors];
            line[0] = "person";
            line[1] = first;
            let rows: Vec<_> = line.into_iter().map(find).collect();
            ai.read_the_line_up(&line_up(&rows));
        }
        ai.choose_early_victory(&g, pid);
        (
            ai.victory_target(),
            AdvancedAi::split_opening(&g, pid, majors),
        )
    };
    for told in [None, Some("jack")] {
        for pid in 1..6 {
            let (six, split) = race(closed, 6, pid, told);
            assert_eq!(split, Some(Culture), "seat {pid}");
            assert_eq!(six, Some(VictoryTarget::Science), "{told:?}, seat {pid}");
            // With one of the two open, or without a space race, as before.
            for open in [
                EVERY,
                "science,culture,religious,domination,score",
                "science,culture,diplomatic,domination,score",
                "culture,domination,score",
            ] {
                let (race, split) = race(open, 6, pid, told);
                assert_eq!(race, split, "{told:?}, {open}, seat {pid}");
            }
        }
        // And at the sizes next to it.
        for majors in [4, 5, 7] {
            for pid in 1..majors {
                let (race, split) = race(closed, majors, pid, told);
                assert_eq!(race, split, "{told:?}, {majors} players, seat {pid}");
            }
        }
    }
}
