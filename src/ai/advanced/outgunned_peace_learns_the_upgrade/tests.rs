use super::*;

/// Two majors who have met, our city and theirs `gap` tiles apart, two of
/// our Archers in our city (their upgrade is the Crossbowman, at Machinery),
/// inside the window. Returns the game.
fn neighbours(gap: i32) -> Option<Game> {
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
        .filter(|(pos, tile)| game.wdist(**pos, home) == gap && !game.rules.is_water(tile))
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
    Some(game)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_outgunned_peace_learns_the_upgrade();
    ai
}

#[cfg(any())]
fn the_gene_ships_off() {
    assert!(!AdvancedAi::new().outgunned_peace_learns_the_upgrade);
}

#[cfg(any())]
fn the_bar_is_twice_our_power_from_standard_turn_45() {
    assert_eq!(OUTGUNNED_UPGRADE_RATIO, 2.0);
    assert_eq!(OUTGUNNED_UPGRADE_FROM, 45);
}

#[cfg(any())]
fn a_neighbour_at_twice_our_power_names_the_archers_upgrade() {
    let Some(game) = neighbours(6) else { return };
    let ai = armed();
    let (rival, ratio) = ai.outgunned_peace_rival(&game, 0).expect("Rome outguns us");
    assert_eq!(rival, 1);
    assert!((ratio - 2.5).abs() < 1e-9, "{ratio}");
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("machinery")
    );
    assert_eq!(
        ai.wartime_modernization_tech(&game, 0),
        None,
        "no war, no wartime pick"
    );
    let reason = ai
        .outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery")
        .expect("the gene names its reason");
    assert!(
        reason.starts_with("outgunned-peace-learns-the-upgrade:"),
        "{reason}"
    );
    assert!(reason.contains("2.5x our power"), "{reason}");
}

#[cfg(any())]
fn off_the_gene_names_nothing() {
    let Some(game) = neighbours(6) else { return };
    let ai = AdvancedAi::new();
    assert_eq!(ai.outgunned_peace_rival(&game, 0), None);
    assert_eq!(ai.outgunned_peace_upgrade_tech(&game, 0), None);
    assert_eq!(
        ai.outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery"),
        None
    );
}

#[cfg(any())]
fn under_twice_our_power_names_nothing() {
    let Some(mut game) = neighbours(6) else {
        return;
    };
    power(&mut game, 1, 199.0);
    assert_eq!(armed().outgunned_peace_upgrade_tech(&game, 0), None);
    power(&mut game, 1, 200.0);
    assert_eq!(
        armed().outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("machinery")
    );
}

#[cfg(any())]
fn a_far_friendly_or_early_rival_names_nothing() {
    let ai = armed();
    if let Some(game) = neighbours(DETERRENCE_NEAR_TILES + 1) {
        assert_eq!(
            ai.outgunned_peace_rival(&game, 0),
            None,
            "eleven tiles off is not a neighbour"
        );
    }
    let Some(mut game) = neighbours(6) else {
        return;
    };
    game.players[0].friends_until.insert(1, game.turn + 10);
    assert_eq!(
        ai.outgunned_peace_rival(&game, 0),
        None,
        "a declared friend cannot declare"
    );
    game.players[0].friends_until.clear();
    let open = game.standard_duration(OUTGUNNED_UPGRADE_FROM);
    game.turn = open - 1;
    assert_eq!(
        ai.outgunned_peace_rival(&game, 0),
        None,
        "before the window"
    );
    game.turn = open;
    assert!(ai.outgunned_peace_rival(&game, 0).is_some());
}

#[cfg(any())]
fn a_war_leaves_the_pick_to_the_wartime_modernization() {
    let Some(mut game) = neighbours(6) else {
        return;
    };
    let ai = armed();
    game.at_war.insert((0, 1));
    assert_eq!(ai.outgunned_peace_rival(&game, 0), None);
    assert_eq!(
        ai.wartime_modernization_tech(&game, 0).as_deref(),
        Some("machinery")
    );
}

#[cfg(any())]
fn a_lone_archer_is_no_army_to_upgrade() {
    let Some(mut game) = neighbours(6) else {
        return;
    };
    let archer = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "archer")
        .unwrap();
    game.remove_unit(archer);
    let ai = armed();
    assert!(ai.outgunned_peace_rival(&game, 0).is_some());
    assert_eq!(ai.outgunned_peace_upgrade_tech(&game, 0), None);
}

/// Machinery and every technology it needs, transitively.
fn machinery_path(game: &Game) -> Vec<Name> {
    let mut path = vec![crate::name!("machinery")];
    let mut at = 0;
    while at < path.len() {
        for need in &game.rules.techs[path[at]].requires {
            if !path.contains(need) {
                path.push(*need);
            }
        }
        at += 1;
    }
    path
}

#[cfg(any())]
fn research_takes_a_step_toward_the_upgrade_at_peace() {
    let Some(mut game) = neighbours(6) else {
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
    let path = machinery_path(&game);
    game.players[0].research = None;
    armed().advanced_research(&mut game, 0, &plan);
    let pick = game.players[0].research.clone().expect("a research pick");
    assert!(
        path.iter().any(|tech| tech.as_str() == pick),
        "{pick} is not on the way to Machinery: {path:?}"
    );
}
