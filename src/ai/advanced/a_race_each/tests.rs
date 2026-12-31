use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use crate::strategies::{planner_named, sit_at};
use std::sync::Arc;
use VictoryTarget::{Culture, Diplomacy, Religion, Science, Score};

/// A rival's board of a six-player Online game at Deity, every victory open.
fn board(turn: u32) -> Game {
    lobby(6, "deity", turn)
}

fn lobby(majors: usize, difficulty: &str, turn: u32) -> Game {
    let mut g = Game::new_full(majors, 60, 40, 611_218, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.turn = turn;
    g.players[0].civ = "Rome".to_string();
    g.difficulty = difficulty.to_string();
    g.victory_conditions =
        VictoryConditions::parse("science,culture,religious,diplomatic,domination,score").unwrap();
    g.host_observed = Arc::new([(0, 0)].into());
    g
}

/// The agent at the place marked `:me`, once it has chosen.
fn seated(g: &Game, table: &str) -> AdvancedAi {
    let me = table.split(',').find(|word| word.contains(":me")).unwrap();
    let (mut ai, _) = planner_named(me.split(':').next().unwrap()).unwrap();
    sit_at(&mut ai, table).unwrap();
    ai.choose_early_victory(g, 0);
    ai
}

fn race(g: &Game, table: &str) -> Option<VictoryTarget> {
    seated(g, table).victory_target()
}

#[test]
fn an_adaptive_seat_leaves_religion_to_a_seat_that_plays_for_it() {
    for (table, expected) in [
        // The Workshop's usual table: a second seat on Culture.
        ("tourist,holy,jack:me,swing,siege", Culture),
        ("moonshot,swing,forward:me,holy", Culture),
        // Religion is what a single seat opens on here, and nobody has it.
        ("moonshot,swing,jack:me,tourist,siege", Religion),
        ("moonshot,swing,jack:me:no-prophet,tourist,siege", Culture),
        // Two on Culture are enough, and three on Science are better than
        // one on Diplomacy.
        ("tourist,holy,jack:me,tourist,swing", Science),
        ("tourist,holy,moonshot,moonshot,jack:me,tourist", Science),
    ] {
        assert_eq!(race(&board(1), table), Some(expected), "{table}");
        // With six civilizations on level terms a single seat opens on Culture.
        let level = lobby(6, "prince", 1);
        let expected = if expected == Religion {
            Culture
        } else {
            expected
        };
        assert_eq!(race(&level, table), Some(expected), "{table}, Prince");
    }
}

#[test]
fn several_adaptive_seats_share_out_the_races() {
    for (difficulty, diplomacy, dealt) in [
        (
            "deity",
            true,
            [Religion, Culture, Culture, Science, Science],
        ),
        (
            "prince",
            true,
            [Culture, Culture, Religion, Science, Science],
        ),
        (
            "prince",
            false,
            [Religion, Culture, Culture, Science, Science],
        ),
    ] {
        let mut g = lobby(6, difficulty, 1);
        g.victory_conditions.diplomatic = diplomacy;
        let races = (0..5).map(|me| {
            let mut table = ["jack"; 5].map(String::from);
            table[me].push_str(":me");
            race(&g, &table.join(","))
        });
        assert!(races.eq(dealt.map(Some)), "{difficulty}");
    }
}

/// Nobody's race is doubled by a rival that is the only one of ours, so it
/// opens as it does among strangers, and a load no longer costs it the plan.
#[test]
fn a_seat_alone_at_the_table_opens_as_before() {
    let every = "science,culture,religious,diplomatic,domination,score";
    let no_diplomacy = "science,culture,religious,domination,score";
    let neither = "science,culture,domination,score";
    for (majors, victories, bonus) in [
        (2, every, 0),
        (3, every, 0),
        (4, every, 0),
        (5, every, 0),
        (6, every, 0),
        (6, no_diplomacy, 0),
        (6, no_diplomacy, 4),
        (6, neither, 0),
    ] {
        for difficulty in ["prince", "deity"] {
            let at = |turn| {
                let mut g = lobby(majors, difficulty, turn);
                g.victory_conditions = VictoryConditions::parse(victories).unwrap();
                g.seat_cheat_levels = [(0, bonus)].into();
                g
            };
            let case = format!("{difficulty}, {majors}, {victories}, {bonus}");
            let (mut stranger, _) = planner_named("jack").unwrap();
            stranger.choose_early_victory(&at(1), 0);
            let opens = stranger.victory_target();
            assert!(opens.is_some(), "{case}");
            for turn in [1, 90] {
                let alone = seated(&at(turn), "jack:me");
                assert_eq!(alone.victory_target(), opens, "{case}, turn {turn}");
                // No other seat of ours leaves the Prophets to it.
                assert!(!alone.table_has_one_faith);
            }
        }
    }
}

#[test]
fn an_assigned_victory_stays_and_a_late_choice_stays_open() {
    let g = board(1);
    assert_eq!(race(&g, "tourist:me,tourist,jack"), Some(Culture));
    assert_eq!(race(&g, "foundry:me,tourist,holy,swing"), None);
    // It counts for no race until it has named one.
    let table = "foundry,foundry,tourist,holy,jack:me";
    assert_eq!(race(&g, table), Some(Culture));
}

#[test]
fn nobody_plays_for_a_closed_race() {
    let mut g = board(1);
    g.victory_conditions.science = false;
    assert_eq!(race(&g, "tourist,holy,jack:me,siege"), Some(Culture));
    // A seat whose own victory is closed takes one like the others, here the
    // second place on Culture.
    let table = "moonshot,tourist,holy,jack:me";
    assert_eq!(race(&g, table), Some(Diplomacy));
    // With no place left anywhere it plays for the first race that is open.
    g.victory_conditions.diplomatic = false;
    assert_eq!(race(&g, table), Some(Religion));
    g.victory_conditions.religious = false;
    assert_eq!(race(&g, table), Some(Culture));
    // With all four closed there is nothing to share out: it opens as it does
    // among strangers.
    g.victory_conditions.culture = false;
    assert_eq!(race(&g, table), Some(Score));
}

#[test]
fn the_deal_is_the_same_after_a_load() {
    let table = "tourist,holy,jack:me,swing,siege";
    for turn in [1, 25, 26, 120, 240] {
        assert_eq!(race(&board(turn), table), Some(Culture), "turn {turn}");
    }
    // Without a table nobody can say what it played for.
    let (mut ai, _) = planner_named("jack").unwrap();
    ai.choose_early_victory(&board(120), 0);
    assert_eq!(ai.victory_target(), None);
    ai.choose_early_victory(&board(1), 0);
    assert_eq!(ai.victory_target(), Some(Religion));
}

#[test]
fn the_table_leaves_the_prophets_to_its_founder() {
    let g = board(1);
    let leaves = |table: &str| seated(&g, table).leaves_the_prophets(&g, 0);
    assert!(leaves("tourist:me,holy,jack"));
    assert!(leaves("tourist,holy,jack:me"));
    assert!(!leaves("tourist,holy:me,jack"));
    // Nobody plays for Religion, so everybody may found one for its beliefs.
    assert!(!leaves("tourist:me,swing,moonshot"));
}

/// With one founder of theirs the rivals turn sooner to the person's faith, so
/// inside Civilization VI too they answer it at once.
#[test]
fn the_persons_faith_is_answered_by_a_table_with_one_founder() {
    let mut g = board(1);
    g.human_seats = [1].into();
    for pid in 0..6 {
        g.found_city_for(pid, (4 + pid as i32 * 8, 8), None);
    }
    g.players[1].religion = Some("Orthodoxy".into());
    g.players[2].religion = Some("Islam".into());
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    let mut later = g.clone();
    later.turn = 40;
    let answers = |table: &str, whose: usize| {
        let mut ai = seated(&g, table);
        ai.reads_the_table(&later, 0);
        ai.meets_the_converter_early(&later, 0, whose)
    };
    assert!(answers("tourist:me,holy,jack", 1));
    assert!(answers("tourist,holy:me,jack", 1));
    assert!(!answers("tourist:me,holy,jack", 2), "a rival's");
    // Nobody plays for Religion, or nobody else at the table is ours.
    assert!(!answers("tourist:me,swing,moonshot", 1));
    assert!(!answers("tourist:me", 1));
    later.players[1].religion = None;
    let mut ai = seated(&g, "tourist:me,holy,jack");
    ai.reads_the_table(&later, 0);
    // Its own flag: `faith-war-at-match-point-2` fights the converter too.
    assert!(!ai.guards_its_faith, "the person founded none");
}

#[test]
fn a_table_it_cannot_read_is_refused() {
    let (mut ai, _) = planner_named("jack").unwrap();
    for table in ["", "jack", "jack:me,jack:me", "nobody:me", "jack:me:late"] {
        assert!(sit_at(&mut ai, table).is_err(), "{table}");
    }
}
