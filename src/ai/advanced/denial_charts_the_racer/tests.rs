use super::*;

/// A coastal seat at turn 160 with no city-states and its starting units gone;
/// player 1 holds three cities, met but none seen. Returns the game and the
/// rival's city tiles, capital first.
fn racer() -> (Game, Vec<Pos>) {
    racer_with_seats(2)
}

fn racer_with_seats(players: usize) -> (Game, Vec<Pos>) {
    let mut refusals = Vec::new();
    for seed in 0..60u64 {
        let mut game = Game::new_full(players, 40, 24, 911_300 + seed, 250, 0, false);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.current = 0;
        let mut land: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .collect();
        land.sort();
        let Some(home) = land.iter().copied().find(|pos| {
            game.nbrs(*pos).into_iter().any(|next| {
                game.map
                    .get(next)
                    .is_some_and(|tile| game.rules.is_water(tile))
            })
        }) else {
            refusals.push(format!("{seed}: no coastal site"));
            continue;
        };
        let mut sites: Vec<Pos> = Vec::new();
        for pos in land {
            if sites.len() == 3 {
                break;
            }
            if game.wdist(pos, home) >= 6 && sites.iter().all(|site| game.wdist(pos, *site) >= 4) {
                sites.push(pos);
            }
        }
        if sites.len() < 3 {
            refusals.push(format!("{seed}: room for {} rival cities", sites.len()));
            continue;
        }
        game.place_city(0, home, None);
        for site in &sites {
            game.place_city(1, *site, None);
        }
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        for site in &sites {
            game.players[0].explored.remove(site);
        }
        game.turn = 160;
        if !BasicAi::empire_is_coastal(&game, 0) {
            refusals.push(format!("{seed}: home is not coastal"));
            continue;
        }
        return (game, sites);
    }
    panic!("fixture: no seed gave a coastal seat and its rival: {refusals:?}");
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_denial_charts_the_racer();
    }
    ai
}

#[test]
fn the_leading_science_rival_is_charted_until_every_city_is_seen() {
    let (mut game, sites) = racer();
    assert!(game.victory_conditions.science);
    for target in [VictoryTarget::Culture, VictoryTarget::Domination] {
        assert_eq!(
            seat(target, true).denial_racer(&game, 0),
            Some(1),
            "{target:?}"
        );
        assert_eq!(
            seat(target, false).denial_racer(&game, 0),
            None,
            "{target:?}"
        );
    }
    assert_eq!(
        seat(VictoryTarget::Science, true).denial_racer(&game, 0),
        None
    );
    assert_eq!(
        seat(VictoryTarget::Religion, true).denial_racer(&game, 0),
        None
    );
    // Before turn 100 Online, and with no rival on the Science clock: nothing.
    let mut early = game.clone();
    early.turn = 60;
    assert_eq!(
        seat(VictoryTarget::Culture, true).denial_racer(&early, 0),
        None
    );
    // Two of three seen: still charted; all three: done.
    for site in &sites[..2] {
        game.players[0].explored.insert(*site);
    }
    assert_eq!(
        seat(VictoryTarget::Culture, true).denial_racer(&game, 0),
        Some(1)
    );
    game.players[0].explored.insert(sites[2]);
    assert_eq!(
        seat(VictoryTarget::Culture, true).denial_racer(&game, 0),
        None
    );
}

/// The lanes that chart nobody still pay to see the racer's cities.
#[test]
fn a_diplomacy_and_a_religion_seat_pay_for_the_passage_alone() {
    let (mut game, sites) = racer();
    let price = Some(super::super::find_the_capital::FIND_CAPITAL_PASSAGE_GOLD);
    let mut early = game.clone();
    early.turn = 60;
    for target in [VictoryTarget::Diplomacy, VictoryTarget::Religion] {
        let on = seat(target, true);
        assert_eq!(on.find_the_capital_passage_gold(&game, 0, 1), price);
        assert_eq!(on.denial_racer(&game, 0), None, "{target:?} charts nobody");
        assert!(!on.lane_charts_the_water(&game, 0), "{target:?}");
        assert_eq!(on.find_the_capital_passage_gold(&early, 0, 1), None);
        let off = seat(target, false);
        assert_eq!(off.find_the_capital_passage_gold(&game, 0, 1), None);
    }
    game.players[0].explored.extend(sites);
    assert_eq!(
        seat(VictoryTarget::Diplomacy, true).find_the_capital_passage_gold(&game, 0, 1),
        None,
        "every city seen"
    );
}

#[test]
fn the_gap_and_the_water_parts_act_for_the_racer() {
    let (mut game, sites) = racer();
    game.players[0].explored.insert(sites[1]);
    assert!(!BasicAi::contact_fleet_gap(&game, 0), "met and located");
    let mut on = seat(VictoryTarget::Culture, true);
    on.base.lane_charting_gap = on.lane_charts_the_water(&game, 0);
    assert!(on.base.contact_gap_open(&game, 0));
    assert!(on.seat_charts_the_water(&game, 0));
    let mut off = seat(VictoryTarget::Culture, false);
    off.base.lane_charting_gap = off.lane_charts_the_water(&game, 0);
    assert!(!off.base.contact_gap_open(&game, 0));
    assert!(!off.seat_charts_the_water(&game, 0));
}

#[test]
fn the_hunt_row_walks_into_the_racer_once_its_ground_is_open() {
    let (mut game, sites) = racer();
    game.players[0].explored.insert(sites[1]);
    let on = seat(VictoryTarget::Culture, true);
    // Closed borders: the passage is worth paying for, and no row yet.
    assert!(on.find_capital_row(&game, 0).is_none());
    assert_eq!(
        on.find_the_capital_passage_gold(&game, 0, 1),
        Some(super::super::find_the_capital::FIND_CAPITAL_PASSAGE_GOLD)
    );
    assert_eq!(
        seat(VictoryTarget::Culture, false).find_the_capital_passage_gold(&game, 0, 1),
        None
    );
    let until = game.turn + 30;
    game.players[1].open_borders_until.insert(0, until);
    let row = on.find_capital_row(&game, 0).expect("a hunt row once open");
    assert!(!game.players[0].explored.contains(&row.at));
    assert!(seat(VictoryTarget::Culture, false)
        .find_capital_row(&game, 0)
        .is_none());
}

#[test]
fn native_science_scouts_for_an_unseen_launch_pad_until_it_has_a_real_post() {
    let (mut g, sites) = racer();
    let mut on = seat(VictoryTarget::Science, true);
    let home = g.player_city_ids(0)[0];
    let rival_city = g.city_at(sites[1]).unwrap();
    let spy_id = 9001;
    g.players[0].explored.insert(sites[1]);
    g.spies.insert(
        spy_id,
        crate::game::Spy {
            id: spy_id,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: Some(home),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    g.players[1].techs.insert(crate::name!("rocketry"));
    assert_eq!(on.denial_racer(&g, 0), None, "the model is unchanged");
    g.host_observed = std::sync::Arc::new([g.cities[&home].pos].into());
    assert_eq!(
        seat(VictoryTarget::Science, false).denial_racer(&g, 0),
        None
    );
    assert_eq!(on.denial_racer(&g, 0), Some(1));
    assert_eq!(
        on.find_the_capital_passage_gold(&g, 0, 1),
        Some(super::super::find_the_capital::FIND_CAPITAL_PASSAGE_GOLD)
    );
    assert!(
        on.find_capital_row(&g, 0).is_none(),
        "never walks through sealed borders"
    );
    let until = g.turn + 15;
    g.players[1].open_borders_until.insert(0, until);
    assert!(
        on.find_capital_row(&g, 0).is_some(),
        "uses the existing recon row"
    );

    // A named Science-denial row must reach the free Scout's real movement
    // priority even with the Domination-specific capital hunt switched off.
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.units.clear();
    let scout = g.spawn_test_unit("scout", 0, g.nbrs(sites[1])[0]);
    on.enable_objective_board();
    on.enable_explore_commit();
    on.disable_find_the_capital();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    on.board_rebuild_force_groups(&g, 0, &plan);
    let first = on.find_capital_goal(&g, 0, 1).unwrap();
    assert_eq!(on.rival_lead_goal(&g, 0, scout), Some(first));
    // A shore cell later resolved as ocean must not repeat the unusable
    // first pick. Recalculate within the same rival's known ground.
    g.map.tiles.get_mut(&first).unwrap().terrain = crate::name!("ocean");
    assert!(!g.unit_can_traverse(scout, first));
    let next = on.rival_lead_goal(&g, 0, scout).unwrap();
    assert_ne!(next, first);
    assert!(g.unit_can_traverse(scout, next));
    g.players[1].open_borders_until.clear();
    assert!(on.rival_lead_goal(&g, 0, scout).is_none());
    g.players[1].open_borders_until.insert(0, until);

    g.spies.get_mut(&spy_id).unwrap().captured_by = Some(1);
    assert_eq!(on.denial_racer(&g, 0), None, "no spy to use the post");
    g.spies.get_mut(&spy_id).unwrap().captured_by = None;
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert_eq!(on.denial_racer(&g, 0), None, "we have already pulled ahead");
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert_eq!(on.denial_racer(&g, 0), Some(1));

    g.spies.get_mut(&spy_id).unwrap().city = Some(rival_city);
    std::sync::Arc::make_mut(&mut g.host_unit_facts)
        .entry(spy_id)
        .or_default()
        .spy_missions = Some(["disrupt_rocketry".to_owned()].into());
    assert_eq!(
        on.denial_racer(&g, 0),
        None,
        "the host already quotes the launch pad"
    );
    std::sync::Arc::make_mut(&mut g.host_unit_facts).clear();
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    assert_eq!(
        on.denial_racer(&g, 0),
        None,
        "too late to stop the expedition"
    );
}

#[test]
fn a_covered_leader_does_not_hide_an_uncovered_native_co_racer() {
    use std::sync::Arc;

    let (mut g, sites) = racer_with_seats(3);
    let home = g.player_city_ids(0)[0];
    let covered_city = g.city_at(sites[1]).unwrap();
    let remote = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && sites.iter().all(|site| g.wdist(**pos, *site) >= 4)
                && g.wdist(**pos, g.cities[&home].pos) >= 4
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("space for the co-racer");
    g.place_city(2, remote, None);
    g.players[0].met.insert(2);
    g.players[2].met.insert(0);
    g.players[0].explored.insert(sites[1]);
    g.players[0].explored.insert(remote);
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        2,
        crate::game::ObservedPublicEmpireStats {
            city_count: Some(11),
            ..Default::default()
        },
    );
    g.players[1].science_projects.extend([
        "launch_earth_satellite".to_owned(),
        "launch_moon_landing".to_owned(),
    ]);
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_owned());
    let spy = 9003;
    g.spies.insert(
        spy,
        crate::game::Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: Some(covered_city),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    Arc::make_mut(&mut g.host_unit_facts)
        .entry(spy)
        .or_default()
        .spy_missions = Some(["disrupt_rocketry".to_owned()].into());

    let culture = seat(VictoryTarget::Culture, true);
    let science = seat(VictoryTarget::Science, true);
    assert_eq!(culture.denial_racer(&g, 0), Some(1), "model is unchanged");
    assert_eq!(science.denial_racer(&g, 0), None);

    g.host_observed = Arc::new([g.cities[&home].pos].into());
    assert!(AdvancedAi::racer_under_seen(&g, 0, 1));
    assert_eq!(culture.denial_racer(&g, 0), Some(2));
    assert_eq!(science.denial_racer(&g, 0), Some(2));
    assert_eq!(
        seat(VictoryTarget::Culture, false).denial_racer(&g, 0),
        None
    );
    assert_eq!(
        seat(VictoryTarget::Religion, true).denial_racer(&g, 0),
        None
    );

    g.players[2]
        .science_projects
        .insert("exoplanet_expedition".into());
    assert_eq!(
        science.denial_racer(&g, 0),
        None,
        "too late to find its pad"
    );
}
