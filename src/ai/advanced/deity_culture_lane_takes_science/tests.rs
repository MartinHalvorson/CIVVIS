use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;
use crate::setup::GameSpeed;

#[test]
fn deity_culture_lane_takes_science_is_opt_in() {
    opt_in_off_in_both_controllers("deity-culture-lane-takes-science", |ai| {
        ai.deity_culture_lane_takes_science
    });
}

/// At Deity the Culture lane goes to Science; with the gene off, below Deity,
/// without Science or on another target, it does not.
#[test]
fn a_deity_culture_seat_plays_science() {
    let mut g = Game::new_full(6, 60, 40, 936_811, 650, 0, false);
    g.turn = 30;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);

    g.difficulty = "deity".into();
    ai.hand_over_the_deity_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "off");

    ai.enable_deity_culture_lane_takes_science();
    g.difficulty = "immortal".into();
    ai.hand_over_the_deity_culture_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "below Deity"
    );

    g.difficulty = "deity".into();
    g.victory_conditions =
        crate::game::VictoryConditions::parse("culture,domination,score").unwrap();
    ai.hand_over_the_deity_culture_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "no Science"
    );

    g.victory_conditions =
        crate::game::VictoryConditions::parse("science,culture,domination,score").unwrap();
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_deity_culture_lane_takes_science();
    religion.hand_over_the_deity_culture_lane(&g, 0);
    assert_eq!(
        religion.victory_target,
        Some(VictoryTarget::Religion),
        "other target"
    );

    ai.hand_over_the_deity_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// At a table of ten without Barbarians the Culture lane goes to Science with
/// no gene where the rivals hold a bonus, and stays on level terms, at a
/// smaller table and without Science.
#[test]
fn a_culture_seat_at_a_large_table_plays_science() {
    let table = |players: usize, difficulty: &str| {
        let mut g = Game::new_full(players, 96, 60, 936_812, 250, 0, false);
        g.difficulty = difficulty.into();
        g
    };
    let lane = |g: &Game| {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.hand_over_the_deity_culture_lane(g, 0);
        ai.victory_target
    };
    let mut g = table(10, "emperor");
    assert!(g.barb_pid.is_none(), "the fixture has no Barbarians");
    assert_eq!(lane(&g), Some(VictoryTarget::Science));
    assert_eq!(
        lane(&table(10, "prince")),
        Some(VictoryTarget::Culture),
        "level terms"
    );
    assert_eq!(
        lane(&table(6, "emperor")),
        Some(VictoryTarget::Culture),
        "six players"
    );
    g.victory_conditions =
        crate::game::VictoryConditions::parse("culture,domination,score").unwrap();
    assert_eq!(lane(&g), Some(VictoryTarget::Culture), "no Science");
}

/// Beside other CIVVIS rivals in Civilization VI it goes on level terms and
/// with Barbarians too, from eight players on. A seat alone among the game's
/// own computers, a smaller table and teams keep Culture.
#[test]
fn a_culture_rival_of_the_mod_at_a_large_table_plays_science() {
    let lane = |players: usize, seats: usize, live: bool, teams: bool| {
        let mut g = Game::new_full(players, 96, 60, 936_812, 250, 0, true);
        g.difficulty = "prince".into();
        if teams {
            for player in g.players.iter_mut().take(players) {
                player.team = Some(player.id % 2);
            }
        }
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        if live {
            ai.set_keeps_its_assignment();
        }
        let seat = TableSeat {
            victory: Some(VictoryTarget::Culture),
            names_it_late: false,
            no_prophet: false,
        };
        ai.sit_at(vec![seat; seats], 0);
        ai.hand_over_the_deity_culture_lane(&g, 0);
        ai.victory_target
    };
    let culture = Some(VictoryTarget::Culture);
    assert_eq!(lane(8, 7, true, false), Some(VictoryTarget::Science));
    assert_eq!(lane(7, 6, true, false), culture, "seven players");
    assert_eq!(lane(8, 1, true, false), culture, "alone of ours");
    assert_eq!(lane(8, 7, false, false), culture, "on civvis.ai");
    assert_eq!(lane(8, 7, true, true), culture, "in teams");
}

/// At a large league table whose rivals hold a bonus the seat plays for Science until
/// Online turn 60 and for Culture from then on, also where the planner starts later. A
/// table on the base game's rules stays on Science.
#[test]
fn a_culture_seat_at_a_large_league_table_comes_back_to_culture() {
    let table = |ruleset: crate::setup::BaseRuleset| {
        let mut options = crate::game::GameOptions::new(10, 96, 60, 936_812, 250, 0);
        options.barbarians = false;
        options.base_ruleset = ruleset;
        options.speed = "online".into();
        let mut g = Game::new_with(options);
        g.difficulty = "emperor".into();
        g
    };
    let (culture, science) = (Some(VictoryTarget::Culture), Some(VictoryTarget::Science));
    for (ruleset, late) in [
        (crate::setup::BaseRuleset::CplPractice, culture),
        (crate::setup::BaseRuleset::Civ6, science),
    ] {
        let mut g = table(ruleset);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        for (turn, lane) in [(1, science), (59, science), (60, late), (61, late)] {
            g.turn = turn;
            ai.open_science_for_culture(&g, 0);
            ai.hand_over_the_deity_culture_lane(&g, 0);
            assert_eq!(ai.victory_target, lane, "{ruleset:?} turn {turn}");
        }
        let mut restarted = AdvancedAi::targeting(VictoryTarget::Culture);
        restarted.hand_over_the_deity_culture_lane(&g, 0);
        assert_eq!(restarted.victory_target, late, "{ruleset:?} restarted");
        let mut moonshot = AdvancedAi::targeting(VictoryTarget::Science);
        moonshot.hand_over_the_deity_culture_lane(&g, 0);
        assert_eq!(moonshot.victory_target, science, "a Science seat stays");
    }
}

fn arena(players: usize) -> Game {
    let mut g = Game::new_full(players, 60, 40, 936_813, 250, 0, false);
    g.difficulty = "prince".into();
    g.game_speed = GameSpeed::Online;
    g
}

#[test]
fn cultureshock_opens_on_science_and_returns_to_culture() {
    let mut g = arena(6);
    let (mut ai, _) = crate::strategies::planner_named("tourist").unwrap();
    assert_eq!(g.turn, 1);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    ai.plan_observed_turn(&mut g.clone(), 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    assert!(ai.culture_waits);
    g.turn = 80;
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    assert!(!ai.culture_waits);
}

#[test]
fn the_opening_scales_with_costs_and_only_returns_once() {
    for (players, speed, back) in [
        (4, GameSpeed::Online, 80),
        (5, GameSpeed::Quick, 108),
        (6, GameSpeed::Standard, 160),
        (6, GameSpeed::Epic, 240),
    ] {
        let mut g = arena(players);
        g.game_speed = speed;
        g.max_turns = speed.turn_limit();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        for turn in [1, 1, back - 1] {
            g.turn = turn;
            ai.open_science_for_culture(&g, 0);
            assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
        }
        g.turn = back;
        ai.open_science_for_culture(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
        ai.retarget(VictoryTarget::Science);
        g.turn += 1;
        ai.open_science_for_culture(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    }
}

#[test]
fn the_arena_opening_needs_time_both_races_and_a_solo_seat_on_level_terms() {
    let stays = |g: &Game| {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.open_science_for_culture(g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
        assert!(!ai.culture_waits);
    };
    for seats in [2, 3, 7, 8] {
        stays(&arena(seats));
    }
    let g = arena(6);
    let excluded: &[fn(&mut Game)] = &[
        |g| g.turn = 2,
        |g| g.start_era = 1,
        |g| g.max_turns = 199,
        |g| g.victory_conditions.science = false,
        |g| g.victory_conditions.culture = false,
        |g| g.difficulty = "king".into(),
        |g| g.difficulty = "deity".into(),
        |g| g.base_ruleset = crate::setup::BaseRuleset::Bbg,
        |g| {
            g.players[0].team = Some(0);
            g.players[1].team = Some(0);
        },
        |g| {
            std::sync::Arc::make_mut(&mut g.host_observed).insert((4, 8));
        },
    ];
    for exclude in excluded {
        let mut other = g.clone();
        exclude(&mut other);
        stays(&other);
    }
}

#[test]
fn a_free_seat_a_live_seat_and_an_explicit_counter_keep_their_choices() {
    let mut g = arena(4);
    let mut free = AdvancedAi::new();
    free.enable_adaptive_early_victory();
    free.plan_observed_turn(&mut g.clone(), 0);
    assert!(!free.culture_waits);
    let assigned = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut live = assigned.clone();
    live.set_keeps_its_assignment();
    let mut frozen = assigned.clone();
    frozen.set_rival_rules_frozen();
    let mut counter = assigned.clone();
    counter.retarget_against(VictoryTarget::Culture, 1);
    let mut chosen = assigned;
    chosen.chose_its_lane = true;
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    for turn in [1, 80] {
        g.turn = turn;
        for ai in [&mut live, &mut frozen, &mut counter, &mut chosen] {
            ai.open_science_for_culture(&g, 0);
            assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
            assert!(!ai.culture_waits);
        }
        science.open_science_for_culture(&g, 0);
        assert_eq!(science.victory_target(), Some(VictoryTarget::Science));
        assert_eq!(counter.forced_target_player(), Some(1));
    }
}

#[test]
fn changing_plans_during_the_opening_cancels_the_return() {
    let mut g = arena(4);
    let mut opening = AdvancedAi::targeting(VictoryTarget::Culture);
    opening.open_science_for_culture(&g, 0);
    assert!(opening.culture_waits);
    let mut urgent = opening.clone();
    urgent.retarget_against(VictoryTarget::Science, 1);
    let mut switched = opening.clone();
    switched.retarget(VictoryTarget::Diplomacy);
    g.turn = 30;
    switched.open_science_for_culture(&g, 0);
    assert!(!switched.culture_waits);
    switched.retarget(VictoryTarget::Science);
    g.turn = 80;
    for ai in [&mut urgent, &mut switched] {
        ai.open_science_for_culture(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
        assert!(!ai.culture_waits);
    }
    assert_eq!(urgent.forced_target_player(), Some(1));
    g.victory_conditions.culture = false;
    opening.open_science_for_culture(&g, 0);
    assert_eq!(opening.victory_target(), Some(VictoryTarget::Science));
    assert!(!opening.culture_waits);
}
