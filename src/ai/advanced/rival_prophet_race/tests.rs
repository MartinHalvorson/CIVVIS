use super::*;

/// Four majors on a fresh board at turn 20, no religion founded, our capital
/// standing, at Deity.
fn deity_board() -> Game {
    let mut game = Game::new_full(4, 44, 26, 936_431, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    game.turn = 20;
    game.difficulty = "deity".to_string();
    game
}

/// The deployment's race genes on a seat aiming at `target`, as a faithful
/// chair or not.
fn chair(target: VictoryTarget, faithful: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_immortal_skips_the_prophet_race();
    ai.enable_enter_the_prophet_race_2();
    ai.enable_skip_the_prophet_race_2();
    if faithful {
        ai.set_rival_races_for_the_prophet();
    }
    ai
}

/// At Deity our genome keeps a Culture seat out of the race and a Science
/// seat out of it on every tier; a faithful chair races on both lanes.
#[test]
fn a_faithful_chair_races_on_every_lane_at_deity() {
    let game = deity_board();
    let culture = chair(VictoryTarget::Culture, false);
    assert!(
        !culture.prophet_race_open_for(&game, 0),
        "fixture: at Deity our Culture seat sits the race out"
    );
    let science = chair(VictoryTarget::Science, false);
    assert!(
        !science.prophet_race_enabled_for(Some(VictoryTarget::Science)),
        "fixture: our Science seat never enters the race"
    );
    for target in [VictoryTarget::Culture, VictoryTarget::Science] {
        let rival = chair(target, true);
        assert!(rival.prophet_race_open_for(&game, 0), "{target:?}: open");
        assert!(
            rival.prophet_race_enabled_for(Some(target)),
            "{target:?}: enabled"
        );
        assert!(
            !rival.skip_prophet_race_2_for(&game, 0, Some(target)),
            "{target:?}: v2 never withdraws it"
        );
    }
}

/// The race still closes for a faithful chair once it has a religion, and
/// still opens for a Prophet it holds.
#[test]
fn a_faithful_chair_keeps_the_races_own_limits() {
    let mut founded = deity_board();
    founded.players[0].religion = Some("Ours".to_string());
    assert!(!chair(VictoryTarget::Science, true).prophet_race_open_for(&founded, 0));
    let mut pending = deity_board();
    pending.players[0].prophet_pending = true;
    assert!(chair(VictoryTarget::Culture, false).prophet_race_open_for(&pending, 0));
}

/// No measured seat carries the flag: a fresh agent does not race on the
/// Science lane.
#[test]
fn a_measured_seat_is_not_a_faithful_chair() {
    let ai = AdvancedAi::new();
    assert!(!ai.rival_races_for_the_prophet);
}
