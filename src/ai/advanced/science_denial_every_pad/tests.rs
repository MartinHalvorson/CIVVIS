use std::collections::BTreeSet;
use std::sync::Arc;

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};
use crate::game::HostUnitFacts;

/// Three majors at peace and mutually known, seat 0 the denier. Seat 1 gets a
/// second city, so it can stand two pads.
fn board() -> (Game, u32, u32) {
    let mut g = Game::new_full(3, 30, 20, 79_208, 250, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = g.units[&settler].pos;
        g.found_city_for(pid, position, None);
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    let first = g.player_city_ids(1)[0];
    let centre = g.cities[&first].pos;
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            let tile = &g.map.tiles[pos];
            tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.cities.values().all(|city| g.wdist(city.pos, *pos) >= 5)
        })
        .min_by_key(|pos| (g.wdist(centre, *pos), *pos))
        .expect("the fixture map has room for a second city");
    let second = g.found_city_for(1, site, None);
    g.current = 0;
    g.turn = 180;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for cid in g.cities.keys().copied().collect::<Vec<_>>() {
        let centre = g.cities[&cid].pos;
        g.players[0].explored.insert(centre);
    }
    // The Moon landed: two space projects.
    for project in ["launch_earth_satellite", "launch_moon_landing"] {
        g.players[1].science_projects.insert(project.to_string());
    }
    (g, first, second)
}

/// A Spaceport on a free owned land tile of `cid`, filed under `filed_under`
/// (normally `cid` itself), and seen by seat 0.
fn give_pad(g: &mut Game, cid: u32, filed_under: u32) -> Pos {
    let centre = g.cities[&cid].pos;
    let pad = g
        .wdisk(centre, 1)
        .into_iter()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city has a free land neighbour");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(filed_under);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&filed_under)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    pad
}

/// A level-0 spy of seat 0 standing in `city`, free to act this turn, its
/// sources there already gained (so neither a promotion nor Gain Sources is
/// the order the pass gives it).
fn idle_spy(g: &mut Game, city: u32) -> u32 {
    let id = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        id,
        crate::game::Spy {
            id,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(city),
            ready_turn: g.turn,
            mission: None,
            sources_city: Some(city),
            sources_until: g.turn + 20,
            captured_by: None,
        },
    );
    id
}

/// The host's own operation menu for `spy`.
fn host_menu(g: &mut Game, spy: u32, missions: &[&str]) {
    Arc::make_mut(&mut g.host_unit_facts).insert(
        spy,
        HostUnitFacts {
            spy_missions: Some(missions.iter().map(|mission| mission.to_string()).collect()),
            ..Default::default()
        },
    );
}

/// The war plan's Conquest target, as G398 played it.
fn conquest_on(target: usize) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(target),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

fn stock() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Domination)
}

fn every_pad() -> AdvancedAi {
    let mut ai = stock();
    ai.enable_science_denial_every_pad();
    ai
}

fn mission(g: &Game, spy: u32) -> Option<String> {
    g.spies[&spy]
        .mission
        .as_ref()
        .map(|mission| mission.kind.clone())
}

fn native_launched_racer() -> (Game, u32, Pos) {
    let (mut g, first, _) = board();
    let pad = give_pad(&mut g, first, first);
    let scout_spy = idle_spy(&mut g, first);
    g.players[1]
        .science_projects
        .extend(["launch_mars_colony".into(), "exoplanet_expedition".into()]);
    g.players[1].techs.insert(crate::name!("offworld_mission"));
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        1,
        crate::game::ObservedPublicEmpireStats {
            science_victory_points: Some(11.0),
            science_victory_points_per_turn: Some(1.0),
            science_victory_points_needed: Some(25.0),
            ..Default::default()
        },
    );
    host_menu(&mut g, scout_spy, &["disrupt_rocketry"]);
    Arc::make_mut(&mut g.host_unit_facts)
        .get_mut(&scout_spy)
        .unwrap()
        .spy_targets = Some(std::collections::BTreeMap::from([(
        "disrupt_rocketry".to_string(),
        crate::game::HostSpyTarget {
            observed_turn: None,
            turns: None,
            pos: pad,
            success: Some(0.625),
            fail: Some(0.277_344),
        },
    )]));
    (g, scout_spy, pad)
}

#[test]
fn a_quoted_laser_pad_disruption_can_still_work_after_launch() {
    let (g, spy, pad) = native_launched_racer();
    let mut ai = every_pad();
    let legal = g.legal_spy_actions(0, spy);
    let order = Action::SpyMission {
        spy,
        mission: "disrupt_rocketry".into(),
        target: pad,
    };
    assert!(legal.contains(&order), "the host can run this order");
    ai.enable_racer_keeps_the_spies();
    assert!(ai
        .native_active_laser_disruption(&g, 0, spy, &legal)
        .is_none());
    ai.enable_seen_pad_starts_the_denial();
    assert_eq!(
        ai.native_active_laser_disruption(&g, 0, spy, &legal),
        Some(order)
    );
    assert!(ai.native_active_laser_disruption(&g, 0, spy, &[]).is_none());
}

#[test]
fn a_short_host_quote_opens_the_last_safe_disruption_window() {
    let (mut g, spy, _) = native_launched_racer();
    let mut ai = every_pad();
    ai.enable_racer_keeps_the_spies();
    ai.enable_seen_pad_starts_the_denial();
    let legal = g.legal_spy_actions(0, spy);
    // Four turns left. Three turns plus the one-turn safety margin is too late.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .science_victory_points = Some(21.0);
    let turn = g.turn;
    for (turns, fits) in [(3, false), (2, true)] {
        let offer = Arc::make_mut(&mut g.host_unit_facts)
            .get_mut(&spy)
            .unwrap()
            .spy_targets
            .as_mut()
            .unwrap()
            .get_mut("disrupt_rocketry")
            .unwrap();
        offer.observed_turn = Some(turn);
        offer.turns = Some(turns);
        let order = ai.native_active_laser_disruption(&g, 0, spy, &legal);
        assert_eq!(order.is_some(), fits);
        if let Some(order) = order {
            g.apply(0, &order).unwrap();
            assert_eq!(g.spies[&spy].mission.as_ref().unwrap().ends, g.turn + turns);
        }
    }
}

#[test]
fn the_laser_post_keeps_ordinary_orders_when_time_or_host_evidence_is_missing() {
    let (g, spy, _) = native_launched_racer();
    let mut ai = every_pad();
    ai.enable_racer_keeps_the_spies();
    ai.enable_seen_pad_starts_the_denial();
    let legal = g.legal_spy_actions(0, spy);
    let mut unknown = g.clone();
    Arc::make_mut(&mut unknown.observed_public_empire_stats).clear();
    assert!(ai
        .native_active_laser_disruption(&unknown, 0, spy, &legal)
        .is_none());
    let mut unfunded = g.clone();
    unfunded.players[1]
        .techs
        .remove(&crate::name!("offworld_mission"));
    assert!(ai
        .native_active_laser_disruption(&unfunded, 0, spy, &legal)
        .is_none());
    let mut too_late = g;
    Arc::make_mut(&mut too_late.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .science_victory_points = Some(23.0);
    assert!(ai
        .native_active_laser_disruption(&too_late, 0, spy, &legal)
        .is_none());
}

#[test]
fn a_laser_disruption_does_not_tie_up_a_second_agent_on_the_same_pad() {
    let (mut g, spy, pad) = native_launched_racer();
    let mut ai = every_pad();
    ai.enable_racer_keeps_the_spies();
    ai.enable_seen_pad_starts_the_denial();
    let legal = g.legal_spy_actions(0, spy);
    let city = g.spies[&spy].city.unwrap();
    let partner = idle_spy(&mut g, city);
    g.spies.get_mut(&partner).unwrap().mission = Some(crate::game::SpyMission {
        kind: "disrupt_rocketry".into(),
        city,
        target: pad,
        started: g.turn,
        ends: g.turn + 2,
    });
    assert!(ai
        .native_active_laser_disruption(&g, 0, spy, &legal)
        .is_none());
}

#[test]
#[ignore = "read-only Gaul capture-board validation; requires an external events prefix"]
fn the_native_gaul_post_has_one_actionable_spy_before_the_acceleration() {
    let directory = std::path::PathBuf::from(std::env::var("CIVVIS_LASER_REPLAY_DIR").unwrap());
    let mut ai = every_pad();
    ai.enable_racer_keeps_the_spies();
    ai.enable_seen_pad_starts_the_denial();
    for turn in [160, 166, 168, 169, 170, 176] {
        let events = directory.join(format!("t{turn}f0/events.jsonl"));
        let snapshot = crate::mirror::snapshot_from_events(&events).unwrap();
        let state = crate::mirror::state_from_events(&events, None).unwrap();
        assert_eq!((state.turn, state.frame), (turn, 0));
        let mirror = crate::mirror::LiveMirror::new(&snapshot, &state, 6, 1, 250, 6);
        let g = &mirror.game;
        let actionable: Vec<_> = mirror
            .uid_of
            .iter()
            .filter_map(|(&native, &spy)| {
                ai.native_active_laser_disruption(g, 0, spy, &g.legal_spy_actions(0, spy))
                    .map(|action| (native, action))
            })
            .collect();
        if turn == 169 {
            let spy = mirror.uid_of[&7274503];
            assert_eq!(
                actionable,
                vec![(
                    7274503,
                    Action::SpyMission {
                        spy,
                        mission: "disrupt_rocketry".into(),
                        target: crate::hex::offset_to_axial(22, 31),
                    },
                )],
            );
        } else {
            assert!(actionable.is_empty(), "t{turn}: {actionable:?}");
        }
    }
}

#[test]
fn every_pad_is_opt_in() {
    opt_in_off_in_both_controllers("science-denial-every-pad", |ai| ai.science_denial_every_pad);
}

#[test]
fn the_rival_qualifies_at_the_moon_landing() {
    let (mut g, _, _) = board();
    assert!(stock().every_pad_threats(&g, 0).is_empty(), "off: nothing");
    assert_eq!(every_pad().every_pad_threats(&g, 0), BTreeSet::from([1]));
    g.players[1].science_projects.remove("launch_moon_landing");
    assert!(
        every_pad().every_pad_threats(&g, 0).is_empty(),
        "one project landed is not yet the decisive race"
    );
}

#[test]
fn the_disruption_outranks_the_unrest() {
    // G398's shape: Conquest on the racer, a spy with sources in its pad
    // city. Value times chance prefers Foment Unrest (320 x 0.76 against
    // 190 x 0.40); the gene runs the disruption.
    let run = |mut ai: AdvancedAi| {
        let (mut g, first, _) = board();
        give_pad(&mut g, first, first);
        let spy = idle_spy(&mut g, first);
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        mission(&g, spy)
    };
    let off = run(stock());
    assert!(
        off.as_deref() != Some("disrupt_rocketry"),
        "stock: the table picks {off:?}"
    );
    assert_eq!(run(every_pad()).as_deref(), Some("disrupt_rocketry"));
}

#[test]
fn the_host_menu_files_a_tied_pad_under_the_spys_city() {
    // The board filed the pad under the sibling city; the host offers the
    // disruption from the city the spy stands in.
    let run = |mut ai: AdvancedAi| {
        let (mut g, first, second) = board();
        let pad = give_pad(&mut g, first, second);
        let spy = idle_spy(&mut g, first);
        host_menu(
            &mut g,
            spy,
            &["foment_unrest", "listening_post", "disrupt_rocketry"],
        );
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (
            mission(&g, spy),
            g.spies[&spy].mission.as_ref().map(|m| m.target),
            pad,
        )
    };
    let (off, _, _) = run(stock());
    assert_eq!(
        off.as_deref(),
        Some("foment_unrest"),
        "stock: the board offers no disruption here"
    );
    let (on, target, pad) = run(every_pad());
    assert_eq!(on.as_deref(), Some("disrupt_rocketry"));
    assert_eq!(
        target,
        Some(pad),
        "the disruption is aimed at the pad itself"
    );
}

#[test]
fn two_spies_in_one_pad_city_spread_to_the_second_pad() {
    let run = |mut ai: AdvancedAi| {
        let (mut g, first, second) = board();
        give_pad(&mut g, first, first);
        give_pad(&mut g, second, second);
        let holder = idle_spy(&mut g, first);
        let extra = idle_spy(&mut g, first);
        // The holder is already running something; the extra spy is idle.
        g.spies.get_mut(&holder).unwrap().mission = Some(crate::game::SpyMission {
            kind: "disrupt_rocketry".to_string(),
            city: first,
            target: g.cities[&first].pos,
            started: g.turn,
            ends: g.turn + 4,
        });
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (g.spies[&extra].city, first, second)
    };
    let (city, first, _) = run(stock());
    assert_eq!(
        city,
        Some(first),
        "stock: the second spy stays in the held city"
    );
    let (city, _, second) = run(every_pad());
    assert_eq!(city, Some(second), "the gene: it leaves for the free pad");
}

#[test]
fn spies_at_home_post_one_to_each_pad() {
    let (mut g, first, second) = board();
    give_pad(&mut g, first, first);
    give_pad(&mut g, second, second);
    let home = g.player_city_ids(0)[0];
    let a = idle_spy(&mut g, home);
    let b = idle_spy(&mut g, home);
    every_pad().advanced_spies(&mut g, 0, &conquest_on(1));
    let posted: BTreeSet<Option<u32>> = [a, b].iter().map(|spy| g.spies[spy].city).collect();
    assert_eq!(posted, BTreeSet::from([Some(first), Some(second)]));
}

#[test]
fn a_pad_city_the_host_refuses_is_left_for_the_free_one() {
    // G408's shape: the spy holds a pad city whose host menu lists no
    // Disrupt Rocketry with the pad standing — the board filed a tied pad
    // under the wrong city — while the rival's other pad city is free.
    let run = |mut ai: AdvancedAi| {
        let (mut g, first, second) = board();
        give_pad(&mut g, first, first);
        give_pad(&mut g, second, second);
        let spy = idle_spy(&mut g, first);
        host_menu(&mut g, spy, &["foment_unrest", "listening_post"]);
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        let refused = ai.science_denial_refused_pads.contains_key(&first);
        (g.spies[&spy].city, refused, first, second)
    };
    let (city, refused, first, _) = run(stock());
    assert_eq!(city, Some(first), "stock: the spy stays");
    assert!(!refused, "stock: nothing is remembered");
    let (city, refused, _, second) = run(every_pad());
    assert_eq!(city, Some(second), "the gene: it leaves for the free pad");
    assert!(refused, "and the refusing city is remembered");
}

#[test]
fn a_running_operation_is_no_refusal() {
    let (mut g, first, second) = board();
    give_pad(&mut g, first, first);
    give_pad(&mut g, second, second);
    let worker = idle_spy(&mut g, first);
    let spare = idle_spy(&mut g, first);
    host_menu(&mut g, spare, &["foment_unrest", "listening_post"]);
    Arc::make_mut(&mut g.host_unit_facts)
        .entry(worker)
        .or_default()
        .spy_operation = Some("disrupt_rocketry".to_string());
    let mut ai = every_pad();
    let mut pads = BTreeSet::from([first, second]);
    ai.every_pad_drop_refused(&g, 0, &mut pads);
    assert_eq!(
        pads,
        BTreeSet::from([first, second]),
        "the disruption already running there is why"
    );
}

fn confirm_pad_offer(g: &mut Game, spy: u32, pad: Pos) {
    host_menu(g, spy, &["disrupt_rocketry"]);
    Arc::make_mut(&mut g.host_unit_facts)
        .get_mut(&spy)
        .unwrap()
        .spy_targets = Some(BTreeMap::from([(
        "disrupt_rocketry".into(),
        crate::game::HostSpyTarget {
            observed_turn: None,
            turns: None,
            pos: pad,
            success: Some(0.625),
            fail: Some(0.277_344),
        },
    )]));
}

#[test]
fn exact_native_quote_keeps_the_real_post_and_clears_its_old_refusal() {
    let (mut g, actual, guessed) = board();
    let pad = give_pad(&mut g, actual, guessed);
    let spy = idle_spy(&mut g, actual);
    let threats = BTreeSet::from([1]);
    let mut ai = every_pad();
    let ambiguous = BTreeSet::from([actual, guessed]);
    assert_eq!(AdvancedAi::every_pad_cities(&g, 0, &threats), ambiguous);
    g.host_observed = Arc::new([pad].into_iter().collect());
    // A general menu does not tell us which of the mapped pads it means.
    host_menu(&mut g, spy, &["disrupt_rocketry"]);
    assert_eq!(AdvancedAi::every_pad_cities(&g, 0, &threats), ambiguous);
    confirm_pad_offer(&mut g, spy, pad);
    let mut pads = AdvancedAi::every_pad_cities(&g, 0, &threats);
    assert_eq!(pads, BTreeSet::from([actual]));
    ai.science_denial_refused_pads.insert(actual, g.turn - 9);
    ai.every_pad_drop_refused(&g, 0, &mut pads);
    assert_eq!(pads, BTreeSet::from([actual]));
    assert!(!ai.science_denial_refused_pads.contains_key(&actual));
    // A real second pad of the same empire still gets coverage.
    let second_pad = give_pad(&mut g, guessed, guessed);
    // The District map's legacy single-slot insert above replaced one value.
    // Preserve the separately observed original alongside it.
    g.cities
        .get_mut(&actual)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    assert_ne!(pad, second_pad);
    assert_eq!(AdvancedAi::every_pad_cities(&g, 0, &threats), ambiguous);
}

#[test]
fn a_stale_order_or_unsurveyed_quote_does_not_prune_pad_candidates() {
    let (mut g, actual, guessed) = board();
    let pad = give_pad(&mut g, actual, guessed);
    let spy = idle_spy(&mut g, actual);
    let threats = BTreeSet::from([1]);
    let ambiguous = BTreeSet::from([actual, guessed]);
    confirm_pad_offer(&mut g, spy, pad);
    assert_eq!(AdvancedAi::every_pad_cities(&g, 0, &threats), ambiguous);
    g.host_observed = Arc::new([pad].into_iter().collect());
    Arc::make_mut(&mut g.host_unit_facts)
        .get_mut(&spy)
        .unwrap()
        .spy_operation = Some("listening_post".into());
    assert_eq!(AdvancedAi::every_pad_cities(&g, 0, &threats), ambiguous);
}

/// Hotseat `rhai5-match-20261217T051110Z`: HolyRoller trained Spies against
/// MoonshotMaven's space race and journalled "Countering Scotland's launch
/// with war" from turn 169, though MoonshotMaven was another CIVVIS seat of
/// the table and its Science win at turn 212 counted as ours. A seat the
/// board marks as a fellow seat is no racer to deny; an AI still is, and a
/// board with no mark (every single-player game) reads as before.
#[test]
fn a_fellow_seats_landing_is_no_race_to_deny() {
    let (mut g, _, _) = board();
    assert_eq!(
        every_pad().decisive_space_racers(&g, 0),
        BTreeSet::from([1])
    );
    assert_eq!(every_pad().every_pad_threats(&g, 0), BTreeSet::from([1]));
    Arc::make_mut(&mut g.observed_fellow_seats).insert(1);
    assert!(g.shares_the_win(0, 1) && g.shares_the_win(1, 0));
    assert!(
        !g.same_team(0, 1),
        "the rules of the game still see two sides"
    );
    assert!(!g.shares_the_win(0, 2) && !g.shares_the_win(2, 1));
    assert!(!g.shares_the_win(1, 1), "a seat is not its own fellow");
    assert!(every_pad().decisive_space_racers(&g, 0).is_empty());
    assert!(every_pad().every_pad_threats(&g, 0).is_empty());
    assert!(every_pad().denial_spy_racers(&g, 0).is_empty());
    for project in ["launch_earth_satellite", "launch_moon_landing"] {
        g.players[2].science_projects.insert(project.to_string());
    }
    assert_eq!(
        every_pad().decisive_space_racers(&g, 0),
        BTreeSet::from([2]),
        "an AI's landing is still the race"
    );
    Arc::make_mut(&mut g.observed_fellow_seats).clear();
    assert_eq!(
        every_pad().decisive_space_racers(&g, 0),
        BTreeSet::from([1, 2])
    );
}

/// `rivals[].fellow_seat` crosses without a schema gap; a rival the export
/// marks is a fellow seat, our own seat and an unmapped player never are, and
/// the set is read afresh from every export.
#[test]
fn the_fellow_seat_mark_crosses_into_its_own_set() {
    use crate::mirror::{apply_fellow_seats, state_from_json, StateRival, StateSnapshot};
    use std::collections::BTreeMap;
    for (raw, expected) in [(r#"{}"#, None), (r#"{"fellow_seat":true}"#, Some(true))] {
        let state = state_from_json(&format!(r#"{{"turn":12,"rivals":[{raw}]}}"#)).unwrap();
        assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
        assert_eq!(state.rivals[0].fellow_seat, expected);
    }
    let mut game = Game::new_full(4, 24, 16, 7_923, 300, 0, false);
    // Host ids 10, 11, 12 are seats 1, 2, 3; our host id 9 is seat 0.
    let seat_of_host: BTreeMap<usize, usize> =
        [(9, 0), (10, 1), (11, 2), (12, 3)].into_iter().collect();
    let rival = |player: usize, fellow_seat: Option<bool>| StateRival {
        player,
        fellow_seat,
        ..StateRival::default()
    };
    let mut state = StateSnapshot {
        rivals: vec![
            rival(10, Some(true)),
            rival(11, None),
            rival(40, Some(true)),
        ],
        ..StateSnapshot::default()
    };
    apply_fellow_seats(&mut game, &state, &seat_of_host);
    assert_eq!(
        game.observed_fellow_seats
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1]
    );
    state.rivals = vec![rival(9, Some(true)), rival(12, Some(true))];
    apply_fellow_seats(&mut game, &state, &seat_of_host);
    assert_eq!(
        game.observed_fellow_seats
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![3],
        "our own seat is never a fellow seat, and the set is rebuilt"
    );
    state.rivals.clear();
    apply_fellow_seats(&mut game, &state, &seat_of_host);
    assert!(game.observed_fellow_seats.is_empty());
}

#[test]
fn an_early_disruption_can_cover_the_only_flight_with_a_hidden_tech_tree() {
    let (mut g, spy, pad) = native_launched_racer();
    let mut ai = every_pad();
    ai.enable_racer_keeps_the_spies();
    ai.enable_seen_pad_starts_the_denial();
    g.players[1].techs.clear();
    Arc::make_mut(&mut g.host_observed).insert(pad);
    let offer = |game: &mut Game, odds: f64, turns: u32| {
        let turn = game.turn;
        let quote = Arc::make_mut(&mut game.host_unit_facts)
            .get_mut(&spy)
            .unwrap()
            .spy_targets
            .as_mut()
            .unwrap()
            .get_mut("disrupt_rocketry")
            .unwrap();
        quote.observed_turn = Some(turn);
        quote.success = Some(odds);
        quote.turns = Some(turns);
    };
    offer(&mut g, 0.738281, 4);
    let chosen = |game: &Game| {
        ai.native_active_laser_disruption(game, 0, spy, &game.legal_spy_actions(0, spy))
    };
    assert!(matches!(chosen(&g), Some(Action::SpyMission { target, .. }) if target == pad));
    let mut known = g.clone();
    known.players[1].techs.insert(crate::name!("rocketry"));
    assert!(chosen(&known).is_none());
    let mut foreign = g.clone();
    let other_city = foreign.player_city_ids(2)[0];
    foreign.map.tiles.get_mut(&pad).unwrap().owner_city = Some(other_city);
    assert!(chosen(&foreign).is_none());
    let mut stale = g.clone();
    stale.turn += 1;
    assert!(chosen(&stale).is_none());
    let mut damaged = g.clone();
    damaged.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert!(chosen(&damaged).is_none());
    let mut unseen = g.clone();
    Arc::make_mut(&mut unseen.host_observed).remove(&pad);
    assert!(chosen(&unseen).is_none());
    let mut risky = g.clone();
    offer(&mut risky, 0.496094, 4);
    assert!(chosen(&risky).is_none());
    let mut late = g.clone();
    offer(&mut late, 0.738281, 7);
    assert!(chosen(&late).is_none());
    for other in [0, 2] {
        let mut contested = g.clone();
        contested.players[other]
            .science_projects
            .insert("exoplanet_expedition".into());
        assert!(chosen(&contested).is_none());
    }
}
