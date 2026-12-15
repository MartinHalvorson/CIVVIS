use super::super::outgunned_peace_learns_the_upgrade::OUTGUNNED_UPGRADE_FROM;
use super::*;

/// Two majors who have met, our city and theirs six tiles apart, two of our
/// Archers in our city (their upgrade is the Crossbowman, at Machinery),
/// Rome at 2.5 times our power, inside the window. Returns the game.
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
    game.turn = game.standard_duration(OUTGUNNED_UPGRADE_FROM) + 5;
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 250.0);
    game.players[0].techs.remove(&crate::name!("writing"));
    Some(game)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn waits_for_writing() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_peace_upgrade_waits_for_writing();
    ai
}

fn version_1() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_outgunned_peace_learns_the_upgrade();
    ai
}

#[cfg(any())]
fn the_gene_ships_off() {
    assert!(!AdvancedAi::new().peace_upgrade_waits_for_writing);
}

#[cfg(any())]
fn the_peace_arm_names_writing_before_the_archers_upgrade() {
    let Some(game) = neighbours() else { return };
    let ai = waits_for_writing();
    assert!(
        ai.outgunned_peace_rival(&game, 0).is_some(),
        "the gene opens the arm by itself"
    );
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("writing")
    );
    let reason = ai
        .outgunned_peace_upgrade_reason(&game, 0, "most valuable", "writing")
        .expect("the gene names its reason");
    assert!(
        reason.starts_with("peace-upgrade-waits-for-writing:"),
        "{reason}"
    );
    assert!(reason.contains("2.5x our power"), "{reason}");
    assert!(reason.contains("Campus"), "{reason}");
}

#[cfg(any())]
fn version_1_alone_still_names_the_upgrade() {
    let Some(game) = neighbours() else { return };
    let ai = version_1();
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("machinery")
    );
    let reason = ai
        .outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery")
        .expect("version 1 names its reason");
    assert!(
        reason.starts_with("outgunned-peace-learns-the-upgrade:"),
        "{reason}"
    );
}

#[cfg(any())]
fn with_writing_known_the_upgrade_comes_back() {
    let Some(mut game) = neighbours() else {
        return;
    };
    game.players[0].techs.insert(crate::name!("writing"));
    let mut ai = waits_for_writing();
    ai.enable_outgunned_peace_learns_the_upgrade();
    assert_eq!(ai.outgunned_peace_writes_first(&game, 0), None);
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("machinery")
    );
    let reason = ai
        .outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery")
        .expect("version 1's reason");
    assert!(
        reason.starts_with("outgunned-peace-learns-the-upgrade:"),
        "{reason}"
    );
}

#[cfg(any())]
fn no_neighbour_no_army_or_a_war_names_no_writing() {
    let Some(mut game) = neighbours() else {
        return;
    };
    let ai = waits_for_writing();
    power(&mut game, 1, 150.0);
    assert_eq!(ai.outgunned_peace_upgrade_tech(&game, 0), None, "under 2x");
    assert_eq!(
        ai.outgunned_peace_writes_first_reason(&game, 0, "most valuable"),
        None
    );
    power(&mut game, 1, 250.0);
    let archer = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "archer")
        .unwrap();
    game.remove_unit(archer);
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0),
        None,
        "a lone Archer is no army to upgrade, so no slot to take"
    );
    let Some(mut game) = neighbours() else {
        return;
    };
    game.at_war.insert((0, 1));
    assert_eq!(ai.outgunned_peace_upgrade_tech(&game, 0), None);
    assert_eq!(
        ai.wartime_modernization_tech(&game, 0).as_deref(),
        Some("machinery"),
        "a war's upgrade is untouched"
    );
}

#[cfg(any())]
fn off_nothing_changes() {
    let Some(game) = neighbours() else { return };
    let ai = AdvancedAi::new();
    assert_eq!(ai.outgunned_peace_writes_first(&game, 0), None);
    assert_eq!(ai.outgunned_peace_upgrade_tech(&game, 0), None);
    assert_eq!(
        ai.outgunned_peace_writes_first_reason(&game, 0, "most valuable"),
        None
    );
}

#[cfg(any())]
fn research_takes_a_step_toward_writing_at_peace() {
    let Some(mut game) = neighbours() else {
        return;
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut path = vec![crate::name!("writing")];
    let mut at = 0;
    while at < path.len() {
        for need in &game.rules.techs[path[at]].requires {
            if !path.contains(need) {
                path.push(*need);
            }
        }
        at += 1;
    }
    game.players[0].research = None;
    waits_for_writing().advanced_research(&mut game, 0, &plan);
    let pick = game.players[0].research.clone().expect("a research pick");
    assert!(
        path.iter().any(|tech| tech.as_str() == pick),
        "{pick} is not on the way to Writing: {path:?}"
    );
}
