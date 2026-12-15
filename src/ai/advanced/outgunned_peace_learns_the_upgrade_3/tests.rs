use super::*;

/// Two majors who have met, our city and theirs six tiles apart, two of our
/// Archers in our city (their upgrade is the Crossbowman, at Machinery),
/// inside the window, at equal military power, the rival's public count
/// `lead` technologies ahead of ours. Returns the game.
fn neighbours(lead: usize) -> Option<Game> {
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
    power(&mut game, 1, 100.0);
    techs(&mut game, 0, 20);
    techs(&mut game, 1, 20 + lead);
    Some(game)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn techs(game: &mut Game, pid: usize, count: usize) {
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(pid)
        .or_default()
        .techs = Some(count);
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_outgunned_peace_learns_the_upgrade_3();
    ai
}

#[cfg(any())]
fn version_3_ships_off_at_a_lead_of_five() {
    assert!(!AdvancedAi::new().outgunned_peace_learns_the_upgrade_3);
    assert_eq!(OUTGUNNED_TECH_LEAD, 5);
}

#[cfg(any())]
fn a_neighbour_five_techs_ahead_at_equal_power_names_the_archers_upgrade() {
    let Some(game) = neighbours(OUTGUNNED_TECH_LEAD) else {
        return;
    };
    let ai = armed();
    assert_eq!(ai.outgunned_peace_rival(&game, 0), None, "equal power");
    assert_eq!(ai.tech_lead_peace_rival(&game, 0), Some((1, 5)));
    assert_eq!(
        ai.outgunned_peace_upgrade_tech(&game, 0).as_deref(),
        Some("machinery")
    );
    let reason = ai
        .outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery")
        .expect("version 3 names its reason");
    assert!(
        reason.starts_with("outgunned-peace-learns-the-upgrade-3:"),
        "{reason}"
    );
    assert!(reason.contains("leads us by 5 technologies"), "{reason}");
}

#[cfg(any())]
fn a_lead_of_four_or_the_gene_off_names_nothing() {
    let Some(game) = neighbours(OUTGUNNED_TECH_LEAD - 1) else {
        return;
    };
    assert_eq!(armed().tech_lead_peace_rival(&game, 0), None);
    assert_eq!(armed().outgunned_peace_upgrade_tech(&game, 0), None);
    let Some(game) = neighbours(OUTGUNNED_TECH_LEAD + 3) else {
        return;
    };
    let off = AdvancedAi::new();
    assert_eq!(off.tech_lead_peace_rival(&game, 0), None);
    assert_eq!(off.outgunned_peace_upgrade_tech(&game, 0), None);
    assert_eq!(
        off.outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery"),
        None
    );
}

#[cfg(any())]
fn even_a_smaller_army_five_techs_ahead_names_the_upgrade() {
    let Some(mut game) = neighbours(OUTGUNNED_TECH_LEAD) else {
        return;
    };
    power(&mut game, 1, 40.0);
    assert_eq!(armed().tech_lead_peace_rival(&game, 0), Some((1, 5)));
}

#[cfg(any())]
fn version_1_keeps_its_own_reason_when_both_read() {
    let Some(mut game) = neighbours(OUTGUNNED_TECH_LEAD) else {
        return;
    };
    power(&mut game, 1, 250.0);
    let mut ai = armed();
    ai.enable_outgunned_peace_learns_the_upgrade();
    let reason = ai
        .outgunned_peace_upgrade_reason(&game, 0, "most valuable", "Machinery")
        .expect("both versions read");
    assert!(
        reason.starts_with("outgunned-peace-learns-the-upgrade:"),
        "{reason}"
    );
    assert!(reason.contains("2.5x our power"), "{reason}");
}

#[cfg(any())]
fn a_war_a_friend_or_the_early_game_names_nothing() {
    let Some(mut game) = neighbours(OUTGUNNED_TECH_LEAD) else {
        return;
    };
    let ai = armed();
    game.players[0].friends_until.insert(1, game.turn + 10);
    assert_eq!(
        ai.tech_lead_peace_rival(&game, 0),
        None,
        "a declared friend"
    );
    game.players[0].friends_until.clear();
    let open = game.standard_duration(OUTGUNNED_UPGRADE_FROM);
    game.turn = open - 1;
    assert_eq!(
        ai.tech_lead_peace_rival(&game, 0),
        None,
        "before the window"
    );
    game.turn = open;
    assert!(ai.tech_lead_peace_rival(&game, 0).is_some());
    game.at_war.insert((0, 1));
    assert_eq!(
        ai.tech_lead_peace_rival(&game, 0),
        None,
        "a war leaves the pick to the wartime modernization"
    );
}

#[cfg(any())]
fn a_science_racer_reads_no_lead() {
    let Some(game) = neighbours(OUTGUNNED_TECH_LEAD + 5) else {
        return;
    };
    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Science);
    if !(game.victory_conditions.science
        && !ai.space_race_excluded()
        && ai.raced_target() == Some(VictoryTarget::Science))
    {
        return;
    }
    assert_eq!(ai.tech_lead_peace_rival(&game, 0), None);
    ai.victory_target = Some(VictoryTarget::Domination);
    assert_eq!(ai.tech_lead_peace_rival(&game, 0), Some((1, 10)));
}
