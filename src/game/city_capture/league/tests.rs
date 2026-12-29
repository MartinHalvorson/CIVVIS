//! League planners respect the lifetime city-state allowance and air targeting rules.

use super::*;

fn table() -> (Game, u32, u32) {
    team_table(BaseRuleset::Bbg)
}

fn team_table(base_ruleset: BaseRuleset) -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        teams: vec![Some(0), Some(0), Some(1), Some(1)],
        turn_structure: TurnStructure::Simultaneous,
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(4, 44, 28, 734_161, 250, 2)
    });
    for p in 0..4 {
        let settler = g
            .player_unit_ids(p)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(p, g.units[&settler].pos, None);
        g.remove_unit(settler);
        for other in 0..p {
            g.record_contact(p, other);
        }
    }
    let minors: Vec<_> = g
        .players
        .iter()
        .filter(|p| p.is_city_state())
        .map(|p| p.id)
        .collect();
    assert_eq!(minors.len(), 2);
    for &p in &minors {
        g.record_contact(0, p);
    }
    let first = g.player_city_ids(minors[0])[0];
    let second = g.player_city_ids(minors[1])[0];
    g.turn = 80;
    (g, first, second)
}

fn petition(g: &mut Game, kind: &str) {
    let target = if crate::game::emergency_is_aid(kind) {
        0
    } else {
        2
    };
    g.current = 0;
    g.players[0].diplomatic_favor = 100.0;
    g.pending_emergencies.push(EmergencyProposal {
        id: 894,
        kind: kind.into(),
        target,
        city: g.player_city_ids(target)[0],
        original_owner: target,
        eligible: [0, 1].into_iter().collect(),
        requested: g.turn,
        religion: None,
        called_by: None,
        taken_from: None,
    });
}

#[cfg(any())]
fn team_planners_leave_aid_and_emergencies_uncalled() {
    let (table, _, _) = table();
    let (practice, _, _) = team_table(BaseRuleset::CplPractice);
    for kind in [
        "military",
        "city_state",
        "religious",
        "betrayal",
        "nuclear",
        "send_aid",
        "send_military_aid",
    ] {
        let mut g = table.clone();
        petition(&mut g, kind);
        let call = Action::CallSpecialSession { request: 894 };
        let mut seat = g.clone();
        seat.set_planning_role(PlanningRole::Seat);
        let mut direct = practice.clone();
        petition(&mut direct, kind);
        for mut board in [seat, direct] {
            assert!(board.requests_open_to(0).is_empty(), "{kind}");
            assert!(!board.legal_actions(0).contains(&call), "{kind}");
            assert!(board.apply(0, &call).is_err());
            assert_eq!(board.players[0].diplomatic_favor, 100.0);
            assert!(board.pending_emergencies[0].called_by.is_none());
        }
        assert!(g.legal_actions(0).contains(&call), "{kind}");
        g.apply(0, &call).unwrap();
        assert_eq!(g.pending_emergencies[0].called_by, Some(0));
    }
}

#[cfg(any())]
fn voting_on_someone_elses_request_is_closed_but_ordinary_congress_remains_open() {
    let (mut g, _, _) = table();
    petition(&mut g, "military");
    g.pending_emergencies[0].called_by = Some(1);
    let special = Game::emergency_resolution_id(894);
    let ordinary = "mercenary_companies";
    g.congress = Some(CongressSession {
        convened: g.turn,
        closes: g.turn + 1,
        resolutions: vec![
            CongressResolution {
                id: special.clone(),
                title: special.clone(),
                choices: vec!["A:support".into(), "B:oppose".into()],
                ballots: Default::default(),
            },
            Game::congress_resolution(ordinary, ordinary, ["production".into()]).unwrap(),
        ],
    });
    let votes = g.congress_affordable_votes(0);
    let vote = |resolution: &str, choice: &str| Action::CongressVote {
        resolution: Name::new(resolution),
        choice: choice.into(),
        votes,
    };
    let mut seat = g.clone();
    seat.set_planning_role(PlanningRole::Seat);
    let (mut direct, _, _) = team_table(BaseRuleset::CplPractice);
    petition(&mut direct, "military");
    direct.pending_emergencies[0].called_by = Some(1);
    direct.congress = g.congress.clone();
    for mut board in [seat, direct] {
        let menu = board.legal_actions(0);
        for choice in ["A:support", "B:oppose"] {
            let order = vote(&special, choice);
            assert!(g.legal_actions(0).contains(&order));
            assert!(!menu.contains(&order));
            assert!(board.apply(0, &order).is_err());
        }
        let order = vote(ordinary, "A:production");
        assert!(menu.contains(&order));
        board.apply(0, &order).unwrap();
    }
    g.apply(0, &vote(&special, "A:support")).unwrap();
}

#[cfg(any())]
fn special_sessions_still_work_outside_simultaneous_league_teams() {
    let (mut table, _, _) = table();
    petition(&mut table, "military");
    table.set_planning_role(PlanningRole::Seat);
    for case in ["sequential", "ordinary", "no team"] {
        let mut g = table.clone();
        match case {
            "sequential" => g.turn_structure = TurnStructure::Sequential,
            "ordinary" => g.base_ruleset = BaseRuleset::Civ6,
            _ => g.players[0].team = None,
        }
        let call = Action::CallSpecialSession { request: 894 };
        assert!(g.legal_actions(0).contains(&call), "{case}");
        g.apply(0, &call).unwrap();
    }
}

#[cfg(any())]
fn only_the_captor_passes_up_another_city_state_after_losing_the_first() {
    let (mut g, first, second) = table();
    let target = g.cities[&second].pos;
    let pos = g
        .nbrs(target)
        .into_iter()
        .find(|p| {
            g.map
                .get(*p)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .unwrap();
    let id = g.spawn_test_unit("swordsman", 0, pos);
    let blocked = |g: &Game| {
        let mut view = g.player_decision_view(0);
        view.set_planning_role(PlanningRole::Seat);
        assert_eq!(view.city_at(target), Some(second));
        view.strike_blocked(id, target)
    };
    assert!(!blocked(&g));
    g.capture_city(first, 0);
    assert!(!g.league_city_state_kept(0));
    assert!(g.city_can_be_razed_by(0, &g.cities[&first]));
    g.do_keep_city(0, first).unwrap();
    assert!(blocked(&g));
    let archer = g.spawn_test_unit("archer", 0, pos);
    let mut view = g.player_decision_view(0);
    view.set_planning_role(PlanningRole::Seat);
    assert!(!view.strike_blocked(archer, target));
    let mut practice = g.clone();
    practice.base_ruleset = BaseRuleset::CplPractice;
    assert!(!blocked(&practice), "the second city can be razed");
    practice.capture_city(second, 0);
    must_raze(practice, second);
    assert!(!g.strike_blocked(id, target), "game rules stay unchanged");
    assert!(!g.league_city_state_kept(1));
    g.turn += 1;
    g.capture_city(first, 2);
    g.do_keep_city(2, first).unwrap();
    assert!(
        !g.league_city_state_kept(2),
        "a later capture from a major is exempt"
    );
    assert!(blocked(&g));
    assert!(!g.strike_blocked(id, g.cities[&first].pos));
    g.turn_structure = TurnStructure::Sequential;
    assert!(!blocked(&g));
    g.turn_structure = TurnStructure::Simultaneous;
    g.base_ruleset = BaseRuleset::Civ6;
    assert!(!blocked(&g));
    g.base_ruleset = BaseRuleset::Bbg;
    g.players[0].team = None;
    assert!(!blocked(&g));
}

#[cfg(any())]
fn both_keepers_are_charged_if_two_armies_enter_in_the_same_turn() {
    let (mut g, city, _) = table();
    g.capture_city(city, 2);
    g.do_keep_city(2, city).unwrap();
    g.capture_city(city, 0);
    g.do_keep_city(0, city).unwrap();
    assert!(g.league_city_state_kept(2));
    assert!(g.league_city_state_kept(0));
    assert!(!g.league_city_state_kept(3));
}

fn must_raze(mut g: Game, city: u32) {
    g.current = 0;
    let raze = Action::RazeCity { city };
    assert_eq!(g.pending_city_capture_actions(0), vec![raze.clone()]);
    for choice in [
        Action::KeepCity { city },
        Action::LiberateCity { city },
        Action::RestoreCity { city },
    ] {
        assert!(!g.legal_actions(0).contains(&choice));
        assert!(g.apply(0, &choice).is_err());
    }
    assert_eq!(g.players[0].counters[KEPT], 1);
    g.apply(0, &raze).unwrap();
    assert!(!g.cities.contains_key(&city));
    assert!(g.pending_city_capture_actions(0).is_empty());
    assert_eq!(g.players[0].counters[KEPT], 1);
}

#[cfg(any())]
fn practice_cannot_keep_a_second_city_state_even_after_loss_and_reload() {
    let (mut g, first, second) = team_table(BaseRuleset::CplPractice);
    g.capture_city(first, 0);
    g.do_keep_city(0, first).unwrap();
    g.turn += 1;
    g.capture_city(first, 2);
    g.do_keep_city(2, first).unwrap();
    let saved = serde_json::to_string(&g).unwrap();
    let mut g: Game = serde_json::from_str(&saved).unwrap();
    assert!(g.league_city_state_kept(0));
    assert!(!g.league_city_state_kept(2));
    let mut teammate = g.clone();
    teammate.capture_city(second, 1);
    teammate.do_keep_city(1, second).unwrap();
    assert!(teammate.league_city_state_kept(1));

    g.capture_city(second, 0);
    let mut bbg = g.clone();
    bbg.base_ruleset = BaseRuleset::Bbg;
    bbg.do_keep_city(0, second).unwrap();
    must_raze(g, second);
}

#[cfg(any())]
fn practice_checks_same_turn_recapture_and_exempts_later_or_peaceful_transfers() {
    let (mut g, first, second) = team_table(BaseRuleset::CplPractice);
    g.capture_city(first, 0);
    g.do_keep_city(0, first).unwrap();
    let mut peaceful = g.clone();
    peaceful.transfer_city(second, 2, false);
    peaceful.capture_city(second, 0);
    peaceful.do_keep_city(0, second).unwrap();
    assert_eq!(peaceful.players[0].counters[KEPT], 1);

    g.capture_city(second, 2);
    g.do_keep_city(2, second).unwrap();
    let mut next = g.clone();
    next.turn += 1;
    next.capture_city(second, 0);
    next.do_keep_city(0, second).unwrap();
    assert_eq!(next.players[0].counters[KEPT], 1);

    g.capture_city(second, 0);
    must_raze(g, second);
}

#[cfg(any())]
fn practice_never_forces_an_impossible_raze_of_a_protected_capital() {
    let (mut g, first, second) = team_table(BaseRuleset::CplPractice);
    g.capture_city(first, 0);
    g.do_keep_city(0, first).unwrap();
    let minor = g.cities[&second].owner;
    let capital = g.player_city_ids(2)[0];
    g.capture_city(capital, minor);
    g.do_keep_city(minor, capital).unwrap();
    g.capture_city(capital, 0);
    assert!(!g.city_can_be_razed_by(0, &g.cities[&capital]));
    assert!(g
        .pending_city_capture_actions(0)
        .contains(&Action::KeepCity { city: capital }));
    g.do_keep_city(0, capital).unwrap();
}

#[cfg(any())]
fn a_peaceful_transfer_and_a_war_for_a_major_city_spend_nothing() {
    let (mut g, city, _) = table();
    g.transfer_city(city, 0, false);
    assert!(!g.league_city_state_kept(0));
    let capital = g.player_city_ids(2)[0];
    g.capture_city(capital, 0);
    g.do_keep_city(0, capital).unwrap();
    assert!(!g.league_city_state_kept(0));
}

#[cfg(any())]
fn practice_returns_a_city_only_to_a_civilization_that_still_has_one() {
    let (mut g, _, _) = team_table(BaseRuleset::CplPractice);
    g.current = 0;
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.city_at(*p).is_none())
        .unwrap();
    // A teammate held the founder's city through peace. The opposing
    // team takes it, which gives us two possible recipients on recapture.
    let city = g.found_city_for(2, pos, None);
    g.capture_city(city, 1);
    g.do_keep_city(1, city).unwrap();
    g.cities.get_mut(&city).unwrap().occupied_from = None;
    g.capture_city(city, 3);
    g.do_keep_city(3, city).unwrap();

    for (recipient, conqueror, choice) in [
        (2, 1, Action::LiberateCity { city }),
        (1, 3, Action::RestoreCity { city }),
    ] {
        let mut living = g.clone();
        living.capture_city(city, 0);
        assert!(living.legal_actions(0).contains(&choice));
        living.apply(0, &choice).unwrap();
        assert_eq!(living.cities[&city].owner, recipient);

        let mut lost = g.clone();
        let capital = lost.player_city_ids(recipient)[0];
        lost.capture_city(capital, conqueror);
        assert!(lost.players[recipient].alive);
        assert!(lost.player_city_ids(recipient).is_empty());
        // The return recipient is fixed at capture. Defeat then ends the
        // occupation, before the player clicks an earlier return option.
        lost.capture_city(city, 0);
        for finalized in [false, true] {
            let mut board = lost.clone();
            if finalized {
                board.do_keep_city(conqueror, capital).unwrap();
                assert!(!board.players[recipient].alive);
            }
            assert!(!board.legal_actions(0).contains(&choice));
            assert!(board.apply(0, &choice).is_err());
            assert_eq!(board.cities[&city].owner, 0);
            board.base_ruleset = BaseRuleset::Bbg;
            board.apply(0, &choice).unwrap();
            assert_eq!(board.cities[&city].owner, recipient);
        }
    }
}

#[cfg(any())]
fn liberation_needs_a_living_founder_and_an_opposing_holder() {
    let (mut g, _, _) = table();
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.city_at(*p).is_none())
        .unwrap();
    let city = g.found_city_for(1, pos, None);
    g.capture_city(city, 2);
    g.do_keep_city(2, city).unwrap();
    let mut alive = g.clone();
    alive.capture_city(city, 0);
    assert!(alive.league_allows_liberation(0, city));
    let capital = g.player_city_ids(1)[0];
    g.capture_city(capital, 2);
    g.do_keep_city(2, capital).unwrap();
    g.capture_city(city, 0);
    assert!(!g.league_allows_liberation(0, city));
    g.turn_structure = TurnStructure::Sequential;
    assert!(g.league_allows_liberation(0, city));
}

fn air_battle(support: &str) -> (Game, u32, Pos) {
    air_battle_with(BaseRuleset::Bbg, support)
}

fn air_battle_with(base_ruleset: BaseRuleset, support: &str) -> (Game, u32, Pos) {
    let (mut g, _, _) = team_table(base_ruleset);
    g.current = 0;
    g.at_war.insert((0, 2));
    let base = g.cities[&g.player_city_ids(0)[0]].pos;
    let target = g
        .nbrs(base)
        .into_iter()
        .find(|p| g.units_at(*p).is_empty() && g.city_at(*p).is_none())
        .unwrap();
    let tile = g.map.tiles.get_mut(&target).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.hills = false;
    tile.feature = None;
    g.spawn_test_unit("modern_armor", 2, target);
    g.spawn_test_unit(support, 2, target);
    let jet = g.spawn_test_unit("jet_fighter", 0, base);
    (g, jet, target)
}

#[cfg(any())]
fn a_league_aircraft_can_target_an_active_gun_and_takes_return_fire() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        for support in ["anti_air_gun", "mobile_sam"] {
            let (mut g, unit, target) = air_battle_with(rules, support);
            let gun = g.priority_support_target_at(0, target).unwrap();
            g.units.get_mut(&gun).unwrap().hp = 1;
            let priority = Action::PriorityTarget { unit, target };
            let mut planner = g.player_decision_view(0);
            planner.set_planning_role(PlanningRole::Seat);
            assert!(planner.legal_actions(0).contains(&priority));
            let mut live = planner.clone();
            live.host_observed = Arc::new(live.map.tiles.keys().copied().collect());
            assert!(live.apply(0, &priority).is_err());
            for board in [&mut planner, &mut g] {
                board.apply(0, &priority).unwrap();
                assert!(!board.units.contains_key(&gun));
                assert!(board.units.get(&unit).is_none_or(|jet| jet.hp < 100));
            }
        }
    }
}

#[cfg(any())]
fn league_aircraft_cannot_pick_off_embarked_anti_air_without_return_fire() {
    for support in ["anti_air_gun", "mobile_sam"] {
        let (mut g, unit, target) = air_battle(support);
        g.map.tiles.get_mut(&target).unwrap().terrain = crate::name!("coast");
        let priority = Action::PriorityTarget { unit, target };
        let direct = Action::AirStrike { unit, target };
        let mut planner = g.player_decision_view(0);
        planner.set_planning_role(PlanningRole::Seat);
        for legal in [
            planner.legal_actions(0),
            planner.legal_unit_strike_actions(0),
            planner.legal_doctrine_actions(0, unit),
        ] {
            assert!(legal.contains(&direct), "{support}");
            assert!(!legal.contains(&priority), "{support}");
        }
        assert!(!planner
            .legal_unit_combat_actions(0, unit)
            .contains(&priority));
        assert!(planner.apply(0, &priority).is_err());
        planner.apply(0, &direct).unwrap();
        // The simulator can still replay a human order on this board.
        assert!(g.legal_actions(0).contains(&priority));
        g.apply(0, &priority).unwrap();
    }
}

#[cfg(any())]
fn practice_rechecks_the_escorted_unit_when_the_air_order_arrives() {
    for kind in ["anti_air_gun", "mobile_sam"] {
        let (mut g, unit, target) = air_battle_with(BaseRuleset::CplPractice, "medic");
        let priority = Action::PriorityTarget { unit, target };
        let strike = Action::AirStrike { unit, target };
        let mut planner = g.player_decision_view(0);
        planner.set_planning_role(PlanningRole::Seat);
        planner.apply(0, &priority).unwrap();
        g.clone().apply(0, &priority).unwrap();

        let medic = g.priority_support_target_at(0, target).unwrap();
        g.remove_unit(medic);
        let anti_air = g.spawn_test_unit(kind, 2, target);
        g.map.tiles.get_mut(&target).unwrap().terrain = crate::name!("coast");
        assert_eq!(g.priority_support_target_at(0, target), Some(anti_air));
        for menu in [
            g.legal_actions(0),
            g.legal_unit_strike_actions(0),
            g.legal_doctrine_actions(0, unit),
            g.legal_unit_combat_actions(0, unit),
        ] {
            assert!(!menu.contains(&priority), "{kind}");
        }
        let hp = g.units[&anti_air].hp;
        assert!(g.apply(0, &priority).is_err());
        assert_eq!(g.units[&anti_air].hp, hp);
        g.clone().apply(0, &strike).unwrap();
        let origin = g.units[&unit].pos;
        let ground = g.spawn_test_unit("spec_ops", 0, origin);
        g.apply(
            0,
            &Action::PriorityTarget {
                unit: ground,
                target,
            },
        )
        .unwrap();
    }
}

#[cfg(any())]
fn a_medic_ground_spec_ops_and_other_formats_retain_priority_target() {
    for case in ["medic", "spec_ops", "standard", "sequential", "no team"] {
        let (mut g, mut unit, target) = air_battle(if case == "medic" {
            "medic"
        } else {
            "mobile_sam"
        });
        match case {
            "spec_ops" => {
                let base = g.units[&unit].pos;
                unit = g.spawn_test_unit("spec_ops", 0, base);
            }
            "standard" => g.base_ruleset = BaseRuleset::Civ6,
            "sequential" => g.turn_structure = TurnStructure::Sequential,
            "no team" => g.players[0].team = None,
            _ => {}
        }
        let priority = Action::PriorityTarget { unit, target };
        g.set_planning_role(PlanningRole::Seat);
        assert!(g.legal_actions(0).contains(&priority), "{case}");
        assert!(g.legal_unit_strike_actions(0).contains(&priority), "{case}");
        assert!(
            g.legal_unit_combat_actions(0, unit).contains(&priority),
            "{case}"
        );
        g.apply(0, &priority).unwrap();
    }
}

#[cfg(any())]
fn cpl_practice_keeps_its_league_rules_and_expanded_deposits_on_reload() {
    let mut game = Game::new_with(GameOptions {
        teams: vec![Some(0), Some(1), Some(1), Some(0)],
        turn_structure: TurnStructure::Simultaneous,
        base_ruleset: BaseRuleset::CplPractice,
        barbarians: false,
        ..GameOptions::new(4, 44, 28, 734_161, 250, 2)
    });
    let pos = (12, 12);
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = Name::new("plains");
    tile.feature = None;
    tile.improvement = None;
    tile.hills = false;
    tile.resource = Some(Name::new("p0k_opal"));
    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.base_ruleset, BaseRuleset::CplPractice);
    assert!(restored.league_team_seat(0));
    assert_eq!(
        restored.rules.tile_yields(&restored.map.tiles[&pos]).gold,
        3.0
    );
    assert_eq!(restored.rules.resources["spices"].yields.gold, 1.0);
}

#[cfg(any())]
fn explicit_cpl_practice_keeps_the_planners_guardrails_at_a_played_table() {
    let (mut game, _, _) = table();
    game.turn_structure = TurnStructure::Sequential;
    assert!(!game.league_team_seat(0));
    game.base_ruleset = BaseRuleset::CplPractice;
    assert!(game.league_team_seat(0));
    assert!(game.league_skips_special_session(0));
    game.set_planning_role(PlanningRole::Seat);
    assert!(game.league_skips_special_session(0));
    game.players[0].team = None;
    assert!(!game.league_team_seat(0));
}

fn practice_board(base_ruleset: BaseRuleset) -> Game {
    let mut g = Game::new_with(GameOptions {
        teams: vec![Some(0), Some(1)],
        turn_structure: TurnStructure::Simultaneous,
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 591_106, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    g.found_city_for(0, (2, 6), None);
    g.found_city_for(1, (22, 6), None);
    g.current = 0;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g
}

const ENTRY: Pos = (10, 6);
const SECOND: Pos = (11, 6);
const GUARD: Pos = (10, 7);

fn mounted_escort(g: &mut Game, kind: &str) -> (u32, u32) {
    let horse = g.spawn_unit("horseman", 0, (9, 6));
    let passenger = g.spawn_unit(kind, 0, (9, 6));
    g.apply(
        0,
        &Action::LinkUnits {
            unit: horse,
            with: passenger,
        },
    )
    .unwrap();
    (horse, passenger)
}

fn walk(unit: u32, to: Pos) -> Action {
    Action::Move { unit, to }
}

#[cfg(any())]
fn practice_escort_may_cross_a_zone_together_but_the_passenger_cannot_walk_on_after_unlink() {
    let mut g = practice_board(BaseRuleset::CplPractice);
    g.spawn_unit("warrior", 1, GUARD);
    let (horse, ram) = mounted_escort(&mut g, "battering_ram");
    assert!(g.in_enemy_zoc(0, ENTRY) && g.in_enemy_zoc(0, SECOND));
    g.apply(0, &walk(horse, ENTRY)).unwrap();
    assert!(g.units[&ram].moves_left > 0.0);
    assert!(!g.units[&ram].zoc_stopped);
    let mut linked = g.clone();
    linked.apply(0, &walk(horse, SECOND)).unwrap();
    assert_eq!(linked.units[&ram].pos, SECOND);

    let saved = serde_json::to_string(&g).unwrap();
    let legacy = saved.replace(",\"escorted_zoc\":true", "");
    assert_ne!(legacy, saved);
    let old: Game = serde_json::from_str(&legacy).unwrap();
    assert!(!old.units[&ram].escorted_zoc);
    for unit in [horse, ram] {
        let mut table: Game = serde_json::from_str(&saved).unwrap();
        let mut planner = table.clone();
        planner.set_planning_role(PlanningRole::Seat);
        for g in [&mut table, &mut planner] {
            g.apply(0, &Action::UnlinkUnits { unit }).unwrap();
            assert_eq!(g.units[&ram].linked_to, None);
            assert!(!g.can_move(ram, SECOND));
            assert!(!g.reachable(ram).contains(&SECOND));
            assert!(!g.legal_actions(0).contains(&walk(ram, SECOND)));
            assert!(g.apply(0, &walk(ram, SECOND)).is_err());
            assert!(g
                .apply(
                    0,
                    &Action::MoveTo {
                        unit: ram,
                        to: SECOND
                    }
                )
                .is_err());
            assert_eq!(g.units[&ram].pos, ENTRY);
            assert!(!g.noncombat_action_blocked_by_zoc(ram));
            g.apply(
                0,
                &Action::LinkUnits {
                    unit: horse,
                    with: ram,
                },
            )
            .unwrap();
            assert!(g.apply(0, &walk(horse, SECOND)).is_err());
            g.apply(0, &Action::UnlinkUnits { unit: horse }).unwrap();
            g.apply(0, &walk(horse, SECOND)).unwrap();
            g.reset_player_units_for_turn(0);
            assert!(!g.units[&ram].escorted_zoc);
            g.apply(0, &walk(ram, SECOND)).unwrap();
        }
    }
}

#[cfg(any())]
fn practice_checks_the_zone_on_entry_not_detachment_and_leaves_other_rules_alone() {
    for (rules, host) in [
        (BaseRuleset::Civ6, false),
        (BaseRuleset::Bbg, false),
        (BaseRuleset::CplPractice, false),
        (BaseRuleset::CplPractice, true),
    ] {
        let mut g = practice_board(rules);
        if host {
            g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        }
        let (horse, civilian) = mounted_escort(&mut g, "builder");
        let arrive_late = !host && rules == BaseRuleset::CplPractice;
        if !arrive_late {
            g.spawn_unit("warrior", 1, GUARD);
        }
        g.apply(0, &walk(horse, ENTRY)).unwrap();
        if arrive_late {
            // An enemy arrives after the escort's move.
            g.spawn_unit("warrior", 1, GUARD);
        }
        assert!(g.in_enemy_zoc(0, ENTRY));
        assert!(!g.units[&civilian].escorted_zoc);
        g.apply(0, &Action::UnlinkUnits { unit: horse }).unwrap();
        g.apply(0, &walk(civilian, SECOND)).unwrap();
        assert_eq!(g.units[&civilian].pos, SECOND);
        assert!(g.units[&civilian].zoc_stopped);
    }
}

#[cfg(any())]
fn practice_checks_a_civilian_entering_a_zone_after_a_melee_kill() {
    let mut g = practice_board(BaseRuleset::CplPractice);
    let (horse, civilian) = mounted_escort(&mut g, "builder");
    let victim = g.spawn_unit("warrior", 1, ENTRY);
    g.units.get_mut(&victim).unwrap().hp = 1;
    g.spawn_unit("warrior", 1, GUARD);
    g.apply(
        0,
        &Action::Attack {
            unit: horse,
            target: ENTRY,
        },
    )
    .unwrap();
    assert_eq!(g.units[&civilian].pos, ENTRY);
    assert!(g.units[&civilian].moves_left > 0.0);
    g.apply(0, &Action::UnlinkUnits { unit: civilian }).unwrap();
    assert!(g.apply(0, &walk(civilian, SECOND)).is_err());
}

#[cfg(any())]
fn practice_generals_cannot_make_a_robot_corps_or_army() {
    // Check each formation grant in the active roster. The person who
    // forms an army can differ between ordinary and league games.
    for rules in [BaseRuleset::Civ6, BaseRuleset::CplPractice] {
        let board = practice_board(rules);
        let mut levels = Vec::new();
        for (id, spec) in board.rules.great_people.iter() {
            let Some(&formation) = spec.effects.get("land_unit_formation") else {
                continue;
            };
            levels.push(formation as u8);
            let mut g = board.clone();
            g.field_commander(0, id.as_str(), spec);
            let general = g.great_commanders.last().unwrap().unit.unwrap();
            g.units.get_mut(&general).unwrap().moves_left = 1.0;
            let here = g.units[&general].pos;
            let robot = g.spawn_unit("giant_death_robot", 0, here);
            let retire = Action::RetireGreatPerson { unit: general };
            assert_eq!(g.great_person_formation_unit(0, "land"), None);
            assert!(!g.legal_actions(0).contains(&retire));
            assert!(g.apply(0, &retire).is_err());
            assert_eq!(g.units[&robot].formation, 0);
            g.remove_unit(robot);
            let soldier = g.spawn_unit("warrior", 0, here);
            assert!(g.legal_actions(0).contains(&retire));
            g.apply(0, &retire).unwrap();
            assert_eq!(g.units[&soldier].formation, formation as u8);
        }
        levels.sort_unstable();
        assert_eq!(levels, [1, 2]);
    }
}

/// The horse can still attack while a passenger is stopped. A winning
/// advance must not carry the passenger farther than an ordinary step.
#[cfg(any())]
fn relinking_after_a_zone_step_cannot_tow_the_stopped_passenger_on_a_kill() {
    for kind in ["battering_ram", "builder"] {
        let mut table = practice_board(BaseRuleset::CplPractice);
        table.spawn_unit("warrior", 1, GUARD);
        let (horse, peer) = mounted_escort(&mut table, kind);
        let victim = table.spawn_unit("warrior", 1, SECOND);
        table.units.get_mut(&victim).unwrap().hp = 1;
        assert!(table.in_enemy_zoc(0, ENTRY) && table.in_enemy_zoc(0, SECOND));
        table.apply(0, &walk(horse, ENTRY)).unwrap();
        let mut planner = table.clone();
        planner.set_planning_role(PlanningRole::Seat);
        for g in [&mut table, &mut planner] {
            g.apply(0, &Action::UnlinkUnits { unit: peer }).unwrap();
            g.apply(
                0,
                &Action::LinkUnits {
                    unit: horse,
                    with: peer,
                },
            )
            .unwrap();
            assert!(g.formation_movement_locked_by_zoc(horse));
            let before = g.units[&peer].moves_left;
            assert!(before > 0.0);
            let attack = Action::Attack {
                unit: horse,
                target: SECOND,
            };
            assert!(g.legal_actions(0).contains(&attack));
            g.apply(0, &attack).unwrap();
            assert!(!g.units.contains_key(&victim));
            assert_eq!(g.units[&horse].pos, SECOND);
            assert_eq!(g.units[&peer].pos, ENTRY, "{kind} crossed twice");
            assert_eq!(g.units[&peer].moves_left, before);
            assert_eq!(g.units[&peer].linked_to, None);
            assert_eq!(g.units[&horse].linked_to, None);
            assert!(g.units[&peer].zoc_stopped);
        }
    }
}
#[cfg(any())]
fn league_melee_keeps_valid_escorts_and_does_not_stop_a_new_turn() {
    for (rules, unlink, reset, host, late) in [
        (BaseRuleset::Civ6, true, false, false, false),
        (BaseRuleset::Bbg, true, false, false, false),
        (BaseRuleset::CplPractice, false, false, false, false),
        (BaseRuleset::CplPractice, true, true, false, false),
        (BaseRuleset::CplPractice, true, false, true, false),
        (BaseRuleset::CplPractice, true, false, false, true),
    ] {
        let mut g = practice_board(rules);
        if host {
            g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        }
        if !late {
            g.spawn_unit("warrior", 1, GUARD);
        }
        let (horse, peer) = mounted_escort(&mut g, "builder");
        g.apply(0, &walk(horse, ENTRY)).unwrap();
        let victim = g.spawn_unit("warrior", 1, SECOND);
        g.units.get_mut(&victim).unwrap().hp = 1;
        if unlink {
            g.apply(0, &Action::UnlinkUnits { unit: horse }).unwrap();
            g.apply(
                0,
                &Action::LinkUnits {
                    unit: horse,
                    with: peer,
                },
            )
            .unwrap();
        }
        if reset {
            g.reset_player_units_for_turn(0);
        }
        g.apply(
            0,
            &Action::Attack {
                unit: horse,
                target: SECOND,
            },
        )
        .unwrap();
        assert_eq!(g.units[&horse].pos, SECOND);
        assert_eq!(g.units[&peer].pos, SECOND);
        assert_eq!(g.units[&peer].linked_to, Some(horse));
    }
}

#[cfg(any())]
fn a_city_capture_leaves_only_the_stopped_member_of_a_larger_formation() {
    let mut g = practice_board(BaseRuleset::CplPractice);
    let city = g.place_city(1, SECOND, None);
    g.cities.get_mut(&city).unwrap().hp = 0;
    g.spawn_unit("warrior", 1, GUARD);
    let (horse, ram) = mounted_escort(&mut g, "battering_ram");
    g.apply(0, &walk(horse, ENTRY)).unwrap();
    g.apply(0, &Action::UnlinkUnits { unit: horse }).unwrap();
    g.apply(
        0,
        &Action::LinkUnits {
            unit: horse,
            with: ram,
        },
    )
    .unwrap();
    let builder = g.spawn_unit("builder", 0, ENTRY);
    g.apply(
        0,
        &Action::LinkUnits {
            unit: horse,
            with: builder,
        },
    )
    .unwrap();
    g.apply(
        0,
        &Action::Attack {
            unit: horse,
            target: SECOND,
        },
    )
    .unwrap();
    assert_eq!(g.cities[&city].owner, 0);
    assert_eq!(g.units[&horse].pos, SECOND);
    assert_eq!(g.units[&builder].pos, SECOND);
    assert_eq!(g.units[&builder].linked_to, Some(horse));
    assert_eq!(g.units[&horse].linked_to, Some(builder));
    assert_eq!(g.units[&ram].pos, ENTRY);
    assert_eq!(g.units[&ram].linked_to, None);
}
