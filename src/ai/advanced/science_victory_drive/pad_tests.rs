use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Action;

/// A two-player board with one founded city each, met, on a 200-turn clock:
/// the rival knows more techs, so we do not lead outright.
fn trailing_board() -> Game {
    let mut g = Game::new(2, 24, 16, 71, 200, 0);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.current = pid;
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
    }
    let techs: Vec<Name> = g.rules.techs.keys().take(40).copied().collect();
    for (i, tech) in techs.into_iter().enumerate() {
        if i < 30 {
            g.players[0].techs.insert(tech);
        }
        g.players[1].techs.insert(tech);
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.turn = 150;
    g
}

fn seat(lane: VictoryTarget, pad: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(lane);
    ai.enable_science_victory_drive();
    ai.enable_science_drive_answers_the_launch();
    if pad {
        ai.enable_science_drive_answers_from_the_pad_2();
    }
    ai
}

#[cfg(any())]
fn science_drive_answers_from_the_pad_2_is_opt_in() {
    opt_in_off_in_both_controllers("science-drive-answers-from-the-pad-2", |ai| {
        ai.science_drive_answers_from_the_pad_2
    });
}

/// 095815Z: our Moon against the racer's Mars, one project behind. Version 1
/// waits for level pads; version 2 answers within one, and not two behind.
#[cfg(any())]
fn a_seat_one_project_behind_answers_under_version_2() {
    let mut g = trailing_board();
    for project in ["launch_earth_satellite", "launch_moon_landing"] {
        g.players[0].science_projects.insert(project.to_string());
    }
    for project in [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
    ] {
        g.players[1].science_projects.insert(project.to_string());
    }
    let mut v1 = seat(VictoryTarget::Religion, true);
    v1.disable_science_drive_answers_from_the_pad_2();
    v1.maintain_science_drive(&g, 0);
    assert!(v1.science_drive().is_none(), "v1: one behind is not level");

    let mut v2 = seat(VictoryTarget::Religion, false);
    v2.disable_science_drive_answers_from_the_pad_2();
    v2.enable_science_drive_answers_from_the_pad_2();
    assert!(v2.answer_holds_the_pad(&g, 0));
    v2.maintain_science_drive(&g, 0);
    let drive = v2.science_drive().expect("v2: within one answers");
    assert!(drive.answering && !drive.assigned);

    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    assert!(!v2.answer_holds_the_pad(&g, 0), "two behind");

    g.players[0].science_projects.clear();
    assert!(!v2.answer_holds_the_pad(&g, 0), "no pad of ours");
}
