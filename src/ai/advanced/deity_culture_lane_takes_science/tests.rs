use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

#[cfg(any())]
fn deity_culture_lane_takes_science_is_opt_in() {
    opt_in_off_in_both_controllers("deity-culture-lane-takes-science", |ai| {
        ai.deity_culture_lane_takes_science
    });
}

/// At Deity the Culture lane goes to Science; with the gene off, below Deity,
/// without Science or on another target, it does not.
#[cfg(any())]
fn a_deity_culture_seat_plays_science() {
    let mut g = Game::new_full(6, 60, 40, 936_811, 650, 0, false);
    g.turn = 30;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);

    g.difficulty = "deity".into();
    ai.hand_over_the_deity_culture_lane(&g);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "off");

    ai.enable_deity_culture_lane_takes_science();
    g.difficulty = "immortal".into();
    ai.hand_over_the_deity_culture_lane(&g);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "below Deity"
    );

    g.difficulty = "deity".into();
    g.victory_conditions =
        crate::game::VictoryConditions::parse("culture,domination,score").unwrap();
    ai.hand_over_the_deity_culture_lane(&g);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "no Science"
    );

    g.victory_conditions =
        crate::game::VictoryConditions::parse("science,culture,domination,score").unwrap();
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_deity_culture_lane_takes_science();
    religion.hand_over_the_deity_culture_lane(&g);
    assert_eq!(
        religion.victory_target,
        Some(VictoryTarget::Religion),
        "other target"
    );

    ai.hand_over_the_deity_culture_lane(&g);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}
