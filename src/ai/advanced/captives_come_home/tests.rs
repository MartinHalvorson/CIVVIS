use super::*;

#[cfg(any())]
fn captives_come_home_wants_the_slots_only_when_the_network_is_short() {
    let g = Game::new(3, 32, 22, 71, 250, 0);
    let mut ai = AdvancedAi::new();
    assert!(
        !ai.captives_come_home_wanted(&g, 0, 0, 3),
        "inert with the gene off"
    );
    ai.enable_captives_come_home();
    assert!(ai.captives_come_home_enabled());
    assert!(
        ai.captives_come_home_wanted(&g, 0, 0, 3),
        "none of three held"
    );
    assert!(
        ai.captives_come_home_wanted(&g, 0, 1, 3),
        "one of three is under half"
    );
    assert!(
        !ai.captives_come_home_wanted(&g, 0, 2, 3),
        "two of three held and no racer: the slots can wait"
    );
    assert!(
        !ai.captives_come_home_wanted(&g, 0, 3, 3),
        "a full network wants nothing"
    );
    assert!(
        !ai.captives_come_home_wanted(&g, 0, 0, 0),
        "no capacity, no captive to want"
    );
}

#[cfg(any())]
fn version_two_carries_version_one_and_pays_in_favor() {
    let g = Game::new(3, 32, 22, 71, 250, 0);
    let mut ai = AdvancedAi::new();
    assert!(!ai.captives_come_home_pays_favor());
    ai.enable_captives_come_home_2();
    assert!(ai.captives_come_home_enabled(), "v2 carries v1's ask");
    assert!(ai.captives_come_home_wanted(&g, 0, 0, 3));
    assert!(ai.captives_come_home_pays_favor());
}

#[cfg(any())]
fn version_three_carries_the_family_and_reads_the_space_race() {
    let mut g = Game::new(3, 32, 22, 71, 250, 0);
    g.victory_conditions.science = true;
    g.record_contact(0, 1);
    let mut ai = AdvancedAi::new();
    ai.enable_captives_come_home_3();
    assert!(ai.captives_come_home_enabled(), "v3 carries v1's ask");
    assert!(ai.captives_come_home_pays_favor(), "v3 carries v2's Favor");
    assert!(ai.captives_come_home_wanted(&g, 0, 0, 3));
    assert!(
        !ai.captives_come_home_prices_the_race(&g, 0),
        "no space project landed yet: version 2's ceiling"
    );

    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert!(
        ai.captives_come_home_prices_the_race(&g, 0),
        "a met rival has landed its Earth Satellite"
    );

    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    assert!(
        !ai.captives_come_home_prices_the_race(&g, 0),
        "after its Exoplanet launch no Disrupt Rocketry stops it"
    );
    g.players[1].science_projects.remove("exoplanet_expedition");

    g.victory_conditions.science = false;
    assert!(
        !ai.captives_come_home_prices_the_race(&g, 0),
        "no Science Victory, no race"
    );
    g.victory_conditions.science = true;

    let mut v2 = AdvancedAi::new();
    v2.enable_captives_come_home_2();
    assert!(
        !v2.captives_come_home_prices_the_race(&g, 0),
        "version 2 keeps its own ceiling"
    );

    let mut unmet = Game::new(3, 32, 22, 71, 250, 0);
    unmet.victory_conditions.science = true;
    unmet.players[1]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert!(
        !ai.captives_come_home_prices_the_race(&unmet, 0),
        "a rival we have not met is not read"
    );
}
