use super::*;
use crate::game::GovernorState;

fn two_major_board() -> Game {
    let mut g = Game::new_full(2, 32, 20, 99_993, 250, 2, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, crate::hex::offset_to_axial(5, 10), None);
    g.found_city_for(1, crate::hex::offset_to_axial(26, 10), None);
    g.turn = 80;
    g
}

// Every native read reports the minimum establishment age, even when the
// same governor has been in this city for decades. Refresh before every
// decision, including an extra frame while the assignment is in flight.
fn check_live_post(template: &Game, plan: &StrategicPlan, name: &str, wait: u32, to: u32) {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.live_governor_assignment_adapter = true;
    ai.disable_pingala_earns_the_launch();
    ai.disable_pingala_follows_research();
    ai.disable_magnus_follows_settlers();
    let from = template.players[0].governor_roster[name].city.unwrap();
    let age = template.governor_establishment_turns(template.rules.governors[name].establish_turns);
    let due = template.turn + wait - age;
    let decide = |ai: &mut AdvancedAi, turn: u32| {
        let mut fresh = template.clone();
        fresh.turn = turn;
        fresh.players[0]
            .governor_roster
            .get_mut(name)
            .unwrap()
            .assigned_turn = turn - age;
        ai.plan_governors(&mut fresh, 0, plan);
        fresh.players[0].governor_roster[name].city.unwrap()
    };
    for turn in template.turn..due {
        assert_eq!(decide(&mut ai, turn), from);
        assert_eq!(decide(&mut ai, turn), from);
    }
    assert_eq!(decide(&mut ai, due), to, "{name} at age {wait}");
    assert_eq!(decide(&mut ai, due), from, "one request on a lagging host");
    assert_eq!(
        decide(&mut ai, due + 1),
        to,
        "the old post is still confirmed"
    );
}

#[test]
fn amani_targets_contested_suzerain_flip_over_locked_lead_and_legacy_stays_unchanged() {
    let mut g = two_major_board();
    let mut minors = Vec::new();
    for idx in 0..g.players.len() {
        if g.players[idx].is_city_state() {
            g.players[idx].civ = "Geneva".into();
            g.players[idx].alive = true;
            minors.push(g.players[idx].id);
        }
    }
    assert!(minors.len() >= 2, "fixture requires two city-states");
    let locked = minors[0];
    let flip = minors[1];
    let locked_city = g.found_city_for(locked, crate::hex::offset_to_axial(10, 5), None);
    let flip_city = g.found_city_for(flip, crate::hex::offset_to_axial(16, 5), None);
    for minor in [locked, flip] {
        g.players[0].met.insert(minor);
        g.players[minor].met.insert(0);
        g.players[1].met.insert(minor);
        g.players[minor].met.insert(1);
    }
    for cid in [locked_city, flip_city] {
        let pos = g.cities[&cid].pos;
        g.players[0].explored.insert(pos);
    }
    // Locked CS: we already hold 7 envoys vs rival 0 (Amani adds zero value).
    // Contested CS: we hold 2 envoys vs rival 3 (Amani's +2 flips Suzerainty 4 > 3).
    g.players[0].envoys.push((locked, 7));
    g.players[0].envoys.push((flip, 2));
    g.players[1].envoys.push((flip, 3));

    let modern = AdvancedAi::targeting(VictoryTarget::Science);
    let legacy = AdvancedAi::legacy();
    let modern_locked =
        modern.amani_city_state_placement_score(&g, 0, locked, false, GrandStrategy::Science);
    let modern_flip =
        modern.amani_city_state_placement_score(&g, 0, flip, false, GrandStrategy::Science);
    let legacy_locked =
        legacy.amani_city_state_placement_score(&g, 0, locked, false, GrandStrategy::Science);
    let legacy_flip =
        legacy.amani_city_state_placement_score(&g, 0, flip, false, GrandStrategy::Science);
    assert!(
        modern_flip > modern_locked,
        "modern AI must prefer Suzerain flip ({modern_flip}) over locked lead ({modern_locked})"
    );
    assert!(
        legacy_locked > legacy_flip,
        "legacy AI must preserve original envoys*55 ranking"
    );

    // Relocation: established Amani on locked CS moves to flip CS.
    g.players[0].governor_roster.insert(
        "amani".into(),
        GovernorState {
            city: Some(locked_city),
            assigned_turn: 40,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        desired_cities: 4,
        target_player: None,
        threatened_city: None,
        target_city: None,
        assessed_turn: 80,
    };
    check_live_post(&g, &plan, "amani", 10, flip_city);
    // A planned Envoy may never cross the bridge. Without this one the
    // destination would only tie 3-3, or we would leave a one-Envoy lead.
    for player in [flip, locked] {
        let mut pending = g.clone();
        let mut live = AdvancedAi::targeting(VictoryTarget::Science);
        live.live_governor_assignment_adapter = true;
        if player == locked {
            pending.players[1].envoys.push((locked, 5));
        }
        pending.players[0]
            .envoys
            .iter_mut()
            .find(|e| e.0 == player)
            .unwrap()
            .1 -= 1;
        pending.players[0].envoys_free = 1;
        pending.apply(0, &Action::SendEnvoy { player }).unwrap();
        let mut confirmed = g.clone();
        confirmed.players[1].envoys = pending.players[1].envoys.clone();
        live.plan_governors(&mut pending, 0, &plan);
        assert_eq!(
            pending.players[0].governor_roster["amani"].city,
            Some(locked_city)
        );
        live.plan_governors(&mut confirmed, 0, &plan);
        assert_eq!(
            confirmed.players[0].governor_roster["amani"].city,
            Some(flip_city)
        );
    }
    modern.relocate_governors_for_payoff(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].governor_roster["amani"].city,
        Some(flip_city),
        "Amani should relocate from locked CS to Suzerain flip CS"
    );
}

#[test]
fn vertical_integration_magnus_relocates_to_spaceport_with_overlapping_izs() {
    let mut g = two_major_board();
    let cap = g.player_city_ids(0)[0];
    let sp_city = g.found_city_for(0, crate::hex::offset_to_axial(15, 10), None);
    let iz_helper = g.found_city_for(0, crate::hex::offset_to_axial(18, 10), None);

    // Place unpillaged Industrial Zones + Factories within 6 hexes of sp_city (and >6 from cap).
    for cid in [sp_city, iz_helper] {
        let site = g.cities[&cid].owned_tiles[1];
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), site);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("factory"));
    }
    let sp_site = g.cities[&sp_city].owned_tiles[2];
    g.cities
        .get_mut(&sp_city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), sp_site);

    g.players[0].governor_roster.insert(
        "magnus".into(),
        GovernorState {
            city: Some(cap),
            assigned_turn: 40,
            disabled_until: 0,
            promotions: BTreeSet::from(["vertical_integration".to_string()]),
        },
    );
    g.players[0].governors = vec![cap];

    let modern = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(AdvancedAi::regional_iz_sources_in_range(&g, 0, sp_city), 2);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        desired_cities: 4,
        target_player: None,
        threatened_city: None,
        target_city: None,
        assessed_turn: 80,
    };
    check_live_post(&g, &plan, "magnus", 12, sp_city);
    let mut endangered = plan.clone();
    endangered.threatened_city = Some(sp_city);
    check_live_post(&g, &endangered, "magnus", 12, cap);
    modern.relocate_governors_for_payoff(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].governor_roster["magnus"].city,
        Some(sp_city),
        "Vertical Integration Magnus should relocate to the Spaceport city with 2 overlapping IZs"
    );
}

#[test]
fn curator_pingala_scores_great_work_hub_above_empty_city() {
    let mut g = two_major_board();
    let city_a = g.player_city_ids(0)[0];
    let city_b = g.found_city_for(0, crate::hex::offset_to_axial(14, 10), None);
    let mut works: HousedGreatWorks = HousedGreatWorks::new();
    works.insert(
        city_b,
        BTreeMap::from([("art".to_string(), 3), ("writing".to_string(), 2)]),
    );

    let modern = AdvancedAi::targeting(VictoryTarget::Culture);
    let a_bonus = modern.pingala_curator_placement_bonus(
        &g,
        Some(&works),
        city_a,
        true,
        GrandStrategy::Culture,
    );
    let b_bonus = modern.pingala_curator_placement_bonus(
        &g,
        Some(&works),
        city_b,
        true,
        GrandStrategy::Culture,
    );
    assert_eq!(a_bonus, 0.0);
    assert!(
        b_bonus >= 1000.0,
        "Curator Pingala must heavily value 5 housed Great Works: {b_bonus}"
    );
    g.observed_great_work_housing = Some(works.into());
    g.players[0].governor_roster.insert(
        "pingala".into(),
        GovernorState {
            city: Some(city_a),
            assigned_turn: 40,
            disabled_until: 0,
            promotions: BTreeSet::from(["curator".to_string()]),
        },
    );
    g.players[0].governors = vec![city_a];
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        desired_cities: 4,
        target_player: None,
        threatened_city: None,
        target_city: None,
        assessed_turn: g.turn,
    };
    check_live_post(&g, &plan, "pingala", 12, city_b);

    // Turn 225 in the recorded game ending 20261214T224818Z: Olympia
    // had more works but needed loyalty relief, and Washington had one
    // turn left on its laser. Test each reason to stay independently.
    let mut captured = g.clone();
    captured.cities.get_mut(&city_b).unwrap().loyalty = 50.0;
    check_live_post(&captured, &plan, "pingala", 12, city_a);
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .promotions
        .insert("space_initiative".into());
    let capital = g.cities.get_mut(&city_a).unwrap();
    capital
        .districts
        .insert(crate::name!("spaceport"), capital.pos);
    capital.queue = vec![Item::Project {
        project: crate::name!("terrestrial_laser_station"),
    }];
    check_live_post(&g, &plan, "pingala", 12, city_a);
}

#[test]
fn bbg_curator_moksha_relocates_to_great_work_hub() {
    let mut options = crate::game::GameOptions::new(2, 32, 20, 99_994, 250, 2);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.barbarians = false;
    let mut g = Game::new_with(options);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let city_a = g.found_city_for(0, crate::hex::offset_to_axial(5, 10), None);
    let city_b = g.found_city_for(0, crate::hex::offset_to_axial(14, 10), None);
    g.found_city_for(1, crate::hex::offset_to_axial(26, 10), None);
    g.turn = 80;
    let mut works: HousedGreatWorks = HousedGreatWorks::new();
    works.insert(
        city_b,
        BTreeMap::from([("art".to_string(), 3), ("writing".to_string(), 2)]),
    );
    g.observed_great_work_housing = Some(works.into());
    g.players[0].governor_roster.insert(
        "moksha".into(),
        GovernorState {
            city: Some(city_a),
            assigned_turn: 40,
            disabled_until: 0,
            promotions: BTreeSet::from(["curator".to_string()]),
        },
    );
    g.players[0].governors = vec![city_a];
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        desired_cities: 4,
        target_player: None,
        threatened_city: None,
        target_city: None,
        assessed_turn: g.turn,
    };
    let modern = AdvancedAi::targeting(VictoryTarget::Culture);
    modern.relocate_governors_for_payoff(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].governor_roster["moksha"].city,
        Some(city_b),
        "BBG Curator Moksha must relocate to the Great Work hub"
    );
}

#[test]
fn eleanor_border_court_and_seondeok_hwarang_boost_governor_placement_with_parity() {
    let mut g = two_major_board();
    let interior = g.player_city_ids(0)[0];
    let border = g.found_city_for(0, crate::hex::offset_to_axial(18, 10), None);
    let rival_pos = g.cities[&g.player_city_ids(1)[0]].pos;
    g.players[0].explored.insert(rival_pos);

    let mut works: HousedGreatWorks = HousedGreatWorks::new();
    works.insert(interior, BTreeMap::from([("writing".to_string(), 2)]));
    works.insert(border, BTreeMap::from([("writing".to_string(), 2)]));

    std::sync::Arc::make_mut(&mut g.observed_leader_types)
        .insert(0, "LEADER_ELEANOR_FRANCE".to_string());
    let modern = AdvancedAi::targeting(VictoryTarget::Culture);
    let interior_score = modern.pingala_curator_placement_bonus(
        &g,
        Some(&works),
        interior,
        true,
        GrandStrategy::Culture,
    );
    let border_score = modern.pingala_curator_placement_bonus(
        &g,
        Some(&works),
        border,
        true,
        GrandStrategy::Culture,
    );
    assert_eq!(
        border_score - interior_score,
        360.0,
        "Eleanor border city within 10 tiles of an explored foreign major gets +180/work"
    );
    let mut frozen = modern.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.pingala_curator_placement_bonus(
            &g,
            Some(&works),
            border,
            true,
            GrandStrategy::Culture,
        ),
        0.0
    );

    // Seondeok Hwarang adds +3% Science & Culture per Governor title, whereas Sejong does not.
    g.players[0].civ = "Korea".to_string();
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_SEONDEOK".to_string());
    g.players[0].governor_roster.insert(
        "pingala".into(),
        GovernorState {
            city: Some(interior),
            assigned_turn: 40,
            disabled_until: 0,
            promotions: BTreeSet::from(["librarian".to_string(), "connoisseur".to_string()]),
        },
    );
    let seondeok_score =
        modern.pingala_curator_placement_bonus(&g, None, interior, false, GrandStrategy::Science);
    assert!(
        seondeok_score > 0.0,
        "Seondeok Hwarang prices 3 Governor titles on high-yield city: {seondeok_score}"
    );
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_SEJONG".to_string());
    let sejong_score =
        modern.pingala_curator_placement_bonus(&g, None, interior, false, GrandStrategy::Science);
    assert_eq!(
        sejong_score, 0.0,
        "Sejong leads Korea with Hangul rather than Hwarang"
    );
}
