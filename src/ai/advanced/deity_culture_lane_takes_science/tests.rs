use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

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
