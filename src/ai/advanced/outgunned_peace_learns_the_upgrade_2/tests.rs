use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Version 1's board: two majors who have met, our city and theirs six tiles
/// apart, two of our Archers at home (their upgrade is the Crossbowman, at
/// Machinery), inside the window, the rival at 2.5 times our power.
fn neighbours() -> Option<Game> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    let home = game.cities[&ours].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| game.wdist(**pos, home) == 6 && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let site = *sites.first()?;
    game.place_city(1, site, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.spawn_test_unit("archer", 0, home);
    game.spawn_test_unit("archer", 0, home);
    game.turn = game.standard_duration(
        super::super::outgunned_peace_learns_the_upgrade::OUTGUNNED_UPGRADE_FROM,
    ) + 5;
    for (pid, value) in [(0, 100.0), (1, 250.0)] {
        std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
    }
    Some(game)
}

fn land(game: &mut Game) {
    game.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
}

fn seat(target: VictoryTarget, version_1: bool, version_2: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if version_1 {
        ai.enable_outgunned_peace_learns_the_upgrade();
    }
    if version_2 {
        ai.enable_outgunned_peace_learns_the_upgrade_2();
    }
    ai
}

#[cfg(any())]
fn outgunned_peace_learns_the_upgrade_2_is_opt_in() {
    opt_in_off_in_both_controllers("outgunned-peace-learns-the-upgrade-2", |ai| {
        ai.outgunned_peace_learns_the_upgrade_2
    });
}

#[cfg(any())]
fn before_a_landing_version_2_names_version_1_s_upgrade() {
    let Some(game) = neighbours() else { return };
    let ai = seat(VictoryTarget::Science, false, true);
    assert_eq!(
        ai.outgunned_peace_rival(&game, 0).map(|(rival, _)| rival),
        Some(1)
    );
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("machinery")
    );
}

#[cfg(any())]
fn a_rival_s_landed_launch_stands_the_arm_down_on_a_science_seat() {
    let Some(mut game) = neighbours() else { return };
    land(&mut game);
    let ai = seat(VictoryTarget::Science, true, true);
    assert!(ai.outgunned_peace_yields_to_the_launch(&game, 0));
    assert_eq!(ai.outgunned_peace_rival(&game, 0), None);
    assert_eq!(ai.outgunned_peace_upgrade_tech(&game, 0), None);
    assert_eq!(
        ai.outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery"),
        None
    );
}

#[cfg(any())]
fn version_1_alone_or_another_lane_keeps_the_arm() {
    for (target, version_1, version_2) in [
        (VictoryTarget::Science, true, false),
        (VictoryTarget::Domination, false, true),
    ] {
        let Some(mut game) = neighbours() else { return };
        land(&mut game);
        let ai = seat(target, version_1, version_2);
        assert!(
            !ai.outgunned_peace_yields_to_the_launch(&game, 0),
            "{target:?}"
        );
        assert_eq!(
            ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
            Some("machinery"),
            "{target:?} {version_1} {version_2}"
        );
    }
}
