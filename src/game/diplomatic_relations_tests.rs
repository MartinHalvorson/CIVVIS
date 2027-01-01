use super::*;

fn game_with_contacts(players: usize, seed: u64) -> Game {
    let mut game = Game::new_full(players, 26, 16, seed, 300, 0, false);
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a Settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for first in 0..players {
        for second in first + 1..players {
            game.record_contact(first, second);
        }
    }
    game
}

fn install_alliance(game: &mut Game, first: usize, second: usize) {
    let alliance = AllianceState {
        kind: "military".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 60,
    };
    game.players[first]
        .alliances
        .insert(second, alliance.clone());
    game.players[second].alliances.insert(first, alliance);
}

#[test]
fn casus_belli_profiles_cover_every_published_grievance_multiplier() {
    // The Civilopedia states declaration, capture, and raze penalties as
    // percentages of the Formal-War capture penalty. The engine stores
    // razing against its own 3x baseline, hence Liberation's 600% is 2x.
    for (name, declaration, capture, raze) in [
        ("surprise_war", 1.5, 1.5, 1.5),
        ("formal_war", 1.0, 1.0, 1.0),
        ("holy_war", 0.5, 0.5, 1.0 / 6.0),
        ("joint_war", 1.0, 1.0, 1.0),
        ("reconquest_war", 0.0, 0.0, 0.0),
        ("protectorate_war", 0.0, 1.0, 1.0),
        ("liberation_war", 0.0, 1.0, 2.0),
        ("colonial_war", 0.5, 0.5, 1.0),
        ("territorial_war", 0.75, 0.75, 0.5),
        ("golden_age_war", 0.25, 0.25, 1.0),
        ("retribution_war", 0.5, 0.5, 2.0 / 3.0),
        ("ideological_war", 0.5, 0.5, 0.5),
    ] {
        let profile = casus_belli_profile(name).expect("named casus exists");
        assert_eq!(profile.id, name);
        assert!(
            (profile.declaration_multiplier - declaration).abs() < 1e-9,
            "{name}"
        );
        assert!(
            (profile.capture_multiplier - capture).abs() < 1e-9,
            "{name}"
        );
        assert!((profile.raze_multiplier - raze).abs() < 1e-9, "{name}");
    }
}

/// An alliance may outlast the friendship it was made in.
#[test]
fn nobody_is_offered_to_denounce_an_ally() {
    let mut game = game_with_contacts(2, 91_201);
    game.turn = 40;
    let denounce = Action::Denounce { player: 1 };
    assert!(game.legal_actions(0).contains(&denounce));
    install_alliance(&mut game, 0, 1);
    assert!(!game.are_friends(0, 1));
    assert!(!game.legal_actions(0).contains(&denounce));
    assert!(game.apply(0, &denounce).is_err());
}

/// Whoever is denounced may declare a Formal War on the same turn; the side that
/// denounced waits five turns, and neither can denounce the other again.
#[test]
fn a_denouncement_opens_the_formal_war_at_once_to_the_side_it_names() {
    let mut game = game_with_contacts(2, 91_201);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 40;
    assert!(!game.formal_war_open(0, 1));
    game.current = 1;
    game.apply(1, &Action::Denounce { player: 0 }).unwrap();
    game.current = 0;
    assert!(game.formal_war_open(0, 1), "the denounced side");
    assert!(!game.formal_war_open(1, 0), "the side that denounced");
    assert!(game.apply(0, &Action::Denounce { player: 1 }).is_err());
    assert!(!game
        .legal_actions(0)
        .contains(&Action::Denounce { player: 1 }));
    game.turn = 44;
    assert!(!game.formal_war_open(1, 0));
    game.turn = 45;
    assert!(game.formal_war_open(1, 0));

    // It ends on the denouncer's own turn, the 21st after it on Online.
    game.turn = 61;
    game.current = 0;
    assert!(game.formal_war_open(0, 1), "player 0 moves before that");
    game.current = 1;
    assert!(!game.formal_war_open(0, 1));
    assert!(!game.formal_war_open(1, 0));
}

/// The Protectorate War asks for a denouncement and no wait
/// (`DenouncementTurnsRequired` 0).
#[test]
fn a_protectorate_war_does_not_wait_after_the_denouncement() {
    let mut game = game_with_contacts(2, 91_202);
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Kabul", true));
    game.players[0].envoys.push((minor, 3));
    assert_eq!(game.suzerain_of(minor), Some(0));
    game.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));
    game.at_war.insert(pair(1, minor));
    assert!(!game.casus_belli_available(0, 1, "protectorate_war"));
    game.current = 0;
    game.apply(0, &Action::Denounce { player: 1 }).unwrap();
    assert!(game.casus_belli_available(0, 1, "protectorate_war"));
    assert!(!game.casus_belli_available(0, 1, "formal_war"));
}

/// A deal's length is a number in the deal screen, so it does not change with
/// the game speed; a friendship and an alliance do, and stand on the last turn.
#[test]
fn deals_run_thirty_turns_and_friendships_run_by_the_speed() {
    for (speed, limit) in [
        (crate::setup::GameSpeed::Online, 20),
        (crate::setup::GameSpeed::Standard, 30),
    ] {
        let mut game = game_with_contacts(2, 91_203);
        game.game_speed = speed;
        game.turn = 40;
        assert_eq!(game.diplomatic_deal_turns(), 30, "{speed:?}");
        for pid in 0..2 {
            game.players[pid]
                .civics
                .insert(crate::name!("early_empire"));
        }
        game.current = 0;
        game.apply(
            0,
            &Action::ProposeDeal {
                player: 1,
                give_gold: 0.0,
                give_gpt: 0.0,
                request_gold: 0.0,
                request_gpt: 0.0,
                open_borders: true,
                friendship: true,
                peace: false,
                alliance: None,
            },
        )
        .unwrap();
        let deal = game.pending_deals.last().unwrap().id;
        game.current = 1;
        game.apply(1, &Action::AcceptDeal { deal }).unwrap();
        assert_eq!(game.players[0].open_borders_until[&1], 70, "{speed:?}");
        game.turn = 40 + limit;
        assert!(game.are_friends(0, 1), "{speed:?}: the last turn");
        game.turn += 1;
        assert!(!game.are_friends(0, 1), "{speed:?}: the turn after");
    }
}

/// Military Aid targets a civilization a rival it held 200 grievances against
/// declared war on; its members race the same 200-point Send Aid project.
#[test]
fn native_military_aid_request_requires_prewar_grievance_threshold() {
    let attacker = 0;
    let target = 1;
    let member = 2;
    let aid = Item::Project {
        project: crate::name!("send_aid"),
    };

    let mut under_threshold = game_with_contacts(3, 91_108);
    under_threshold.native_competitions = true;
    under_threshold.world_era = 2;
    under_threshold.add_grievances(target, attacker, MILITARY_AID_REQUEST_GRIEVANCES_MIN - 1.0);
    under_threshold
        .do_declare_war(attacker, target)
        .expect("a surprise war adds declaration grievances after this check");
    assert!(
        under_threshold.pending_emergencies.is_empty(),
        "the declaration's own grievances cannot satisfy Military Aid's pre-war 200-point minimum"
    );

    let mut game = game_with_contacts(4, 91_109);
    game.native_competitions = true;
    game.world_era = 2;
    let target_city = game.player_city_ids(target)[0];
    let member_city = game.player_city_ids(member)[0];
    game.add_grievances(target, attacker, MILITARY_AID_REQUEST_GRIEVANCES_MIN);

    game.do_declare_war(attacker, target)
        .expect("a met major can declare on a target already holding 200 grievances");
    assert!(
        game.players[target]
            .grievances
            .get(&attacker)
            .is_some_and(|grievances| *grievances >= MILITARY_AID_REQUEST_GRIEVANCES_MIN),
        "the target retains the qualifying grievance ledger after the declaration"
    );
    game.pass_every_request();
    let running = &game.aid_requests[0];
    assert_eq!(running.kind, "EMERGENCY_SEND_MILITARY_AID");
    assert_eq!(running.target, Some(target));
    assert_eq!(running.ends, game.turn + game.standard_duration(30));

    assert!(
        game.host_competition(member, "EMERGENCY_SEND_MILITARY_AID")
            .is_some(),
        "another major can join the targeted request"
    );
    assert!(
        game.host_competition(target, "EMERGENCY_SEND_MILITARY_AID")
            .is_none(),
        "the civilization receiving aid cannot score it"
    );
    assert!(game.can_produce(member, member_city, &aid));
    assert!(!game.can_produce(target, target_city, &aid));

    assert!(game.complete_item(member, member_city, &aid));
    assert_eq!(
        game.aid_requests[0].scores[&member], game.rules.projects["send_aid"].competition_score,
        "the request uses Gathering Storm's 200-point Send Aid project"
    );
    let before = game.players[member].dvp;
    game.turn = game.aid_requests[0].ends;
    game.close_native_competition();
    assert_eq!(
        game.players[member].dvp - before,
        2,
        "Military Aid pays its first-place member two Diplomatic Victory Points"
    );
}

#[test]
fn delegations_and_embassies_are_paid_directional_and_non_stacking() {
    let mut game = game_with_contacts(2, 91_101);
    game.players[0].gold = 100.0;
    game.players[1].gold = 0.0;
    // A treasury counts toward military power, which an agenda can read;
    // the host's figures are pinned so the mission is priced on its own.
    std::sync::Arc::make_mut(&mut game.observed_military_power)
        .extend([(0, 1_000.0), (1, 1_000.0)]);
    let visibility_before = game.diplomatic_visibility(0, 1);
    let recipient_opinion_before = game.relationship_opinion(1, 0);
    let sender_opinion_before = game.relationship_opinion(0, 1);

    game.current = 0;
    game.apply(0, &Action::SendDelegation { player: 1 })
        .expect("a met major accepts a paid delegation");
    assert_eq!(game.players[0].gold, 75.0);
    assert_eq!(game.players[1].gold, 25.0);
    assert_eq!(
        game.diplomatic_mission_to(0, 1)
            .map(|mission| mission.kind.as_str()),
        Some("delegation")
    );
    assert_eq!(game.diplomatic_visibility(0, 1), visibility_before + 1.0);
    assert_eq!(
        game.relationship_opinion(1, 0),
        recipient_opinion_before + 5.0
    );
    assert_eq!(game.relationship_opinion(0, 1), sender_opinion_before);

    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    game.apply(0, &Action::SendEmbassy { player: 1 })
        .expect("Diplomatic Service upgrades the mission");
    assert_eq!(game.players[0].gold, 25.0);
    assert_eq!(game.players[1].gold, 75.0);
    assert_eq!(
        game.diplomatic_mission_to(0, 1)
            .map(|mission| mission.kind.as_str()),
        Some("embassy")
    );
    assert_eq!(
        game.diplomatic_visibility(0, 1),
        visibility_before + 1.0,
        "an Embassy replaces, rather than stacks with, a Delegation"
    );
    assert!(game
        .apply(0, &Action::SendDelegation { player: 1 })
        .is_err());

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored.players[0].diplomatic_missions,
        game.players[0].diplomatic_missions
    );
}

/// "The recipient's Capital will be revealed", which a Delegation's text does
/// not promise. The sender alone learns it, and the ground beyond the first
/// ring stays dark.
#[test]
fn an_embassy_shows_the_hosts_capital_and_a_delegation_does_not() {
    let mut game = game_with_contacts(3, 91_101);
    let capital = game.home_capital(1).expect("a founded capital");
    let (city, heart) = (capital.id, capital.pos);
    let ring = game.map.neighbors(heart);
    for seat in [0, 2] {
        game.players[seat].explored = Default::default();
        game.players[seat].remembered_tiles = Default::default();
        game.players[seat].remembered_cities.clear();
        game.forget_last_snapshot_of(seat);
    }
    game.players[0].gold = 500.0;
    game.current = 0;
    game.apply(0, &Action::SendDelegation { player: 1 })
        .unwrap();
    assert!(!game.players[0].remembered_cities.contains_key(&city));

    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    game.apply(0, &Action::SendEmbassy { player: 1 }).unwrap();
    let sender = &game.players[0];
    assert!(sender.remembered_cities.contains_key(&city));
    assert!(sender.explored.contains(&heart));
    assert!(ring.iter().all(|tile| sender.explored.contains(tile)));
    assert!(!game.players[2].remembered_cities.contains_key(&city));
}

/// `InitiatorObsoleteCivic` of the Delegation is the Embassy's
/// `InitiatorPrereqCivic`: 336 logged Delegations of ours ended on the reading
/// that first showed Diplomatic Service, and none was sent after it.
#[test]
fn diplomatic_service_ends_our_delegations_and_only_ours() {
    let mut game = game_with_contacts(3, 91_101);
    for pid in 0..3 {
        game.players[pid].gold = 500.0;
    }
    game.current = 0;
    game.apply(0, &Action::SendDelegation { player: 1 })
        .unwrap();
    game.current = 1;
    game.apply(1, &Action::SendDelegation { player: 0 })
        .unwrap();

    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    game.apply_tree_completion(0, false, "diplomatic_service", true);
    assert!(game.diplomatic_mission_to(0, 1).is_none());
    assert!(game.diplomatic_mission_to(1, 0).is_some());

    game.current = 0;
    let offers = game.legal_actions(0);
    assert!(!offers
        .iter()
        .any(|offer| matches!(offer, Action::SendDelegation { .. })));
    assert!(offers.contains(&Action::SendEmbassy { player: 1 }));
    assert!(game
        .apply(0, &Action::SendDelegation { player: 2 })
        .is_err());
    game.apply(0, &Action::SendEmbassy { player: 1 }).unwrap();
}

/// `DiplomaticStateActions` lists both missions under every relationship but
/// Denounced and War.
#[test]
fn a_denouncement_either_way_closes_both_missions() {
    let mut start = game_with_contacts(2, 91_101);
    start.players[0].gold = 500.0;
    for (denouncer, denounced) in [(0, 1), (1, 0)] {
        for (civic, order) in [
            (None, Action::SendDelegation { player: 1 }),
            (
                Some(crate::name!("diplomatic_service")),
                Action::SendEmbassy { player: 1 },
            ),
        ] {
            let mut game = start.clone();
            game.players[0].civics.extend(civic);
            game.current = 0;
            assert!(game.legal_actions(0).contains(&order));
            let until = game.turn + 30;
            game.players[denouncer]
                .denounced_until
                .insert(denounced, until);
            assert!(!game.legal_actions(0).contains(&order));
            assert!(game.apply(0, &order).is_err());
        }
    }
}

/// Five `Visibilities` rows: none and four levels above it.
#[test]
fn visibility_stops_at_top_secret() {
    let mut game = game_with_contacts(2, 91_101);
    let none = game.diplomatic_visibility(0, 1);
    install_alliance(&mut game, 0, 1);
    assert_eq!(game.diplomatic_visibility(0, 1), none + 1.0);
    game.players[0].techs.insert(crate::name!("printing"));
    game.players[0].diplomatic_missions.insert(
        1,
        DiplomaticMission {
            kind: "delegation".to_string(),
            sent: 1,
        },
    );
    let known = game.diplomatic_visibility(0, 1);
    assert_eq!(known, none + 3.0);
    *game.players[0]
        .counters
        .entry("great_person:diplomatic_visibility".to_string())
        .or_insert(0) += 3;
    assert_eq!(game.diplomatic_visibility(0, 1), 4.0);
}

#[test]
fn grievance_spillover_is_pairwise_and_never_cascades() {
    let mut game = game_with_contacts(4, 91_102);
    install_alliance(&mut game, 1, 2);
    for (first, second) in [(1, 3), (2, 3)] {
        game.players[first]
            .friends_until
            .insert(second, game.turn + 30);
        game.players[second]
            .friends_until
            .insert(first, game.turn + 30);
    }

    game.add_grievances(1, 0, 100.0);
    assert_eq!(game.players[1].grievances.get(&0), Some(&100.0));
    assert_eq!(game.players[2].grievances.get(&0), Some(&50.0));
    assert_eq!(game.players[3].grievances.get(&0), Some(&25.0));
    assert_eq!(
        game.players[3].grievances.get(&0),
        Some(&25.0),
        "a friend of the ally must not receive a second propagated share"
    );
}

/// `SHARE_WAR_GRIEVANCES_*`: in 1,500 live games no third party gained anything
/// from a denouncement or a promise.
#[test]
fn only_what_a_war_does_is_shared_with_allies() {
    let against_the_offender = |game: &Game| -> [f64; 2] {
        [1, 2].map(|pid: usize| game.players[pid].grievances.get(&0).copied().unwrap_or(0.0))
    };
    let mut start = game_with_contacts(3, 91_102);
    install_alliance(&mut start, 1, 2);
    start.current = 0;

    let mut denounced = start.clone();
    denounced.apply(0, &Action::Denounce { player: 1 }).unwrap();
    assert_eq!(against_the_offender(&denounced), [25.0, 0.0]);

    let mut broken = start.clone();
    let until = broken.turn + 30;
    let promises = broken.players[0].promises.entry(1).or_default();
    promises.insert("no_spying".to_string(), until);
    assert!(broken.break_promise(0, 1, "no_spying"));
    assert_eq!(
        against_the_offender(&broken),
        [PROMISE_BROKEN_GRIEVANCES, 0.0]
    );

    start.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    // Half of a quarter: the victim's own 150 is booked before the ally is asked.
    assert_eq!(against_the_offender(&start), [150.0, 18.0]);
}

#[test]
fn grievances_offset_to_one_signed_balance_before_reversing() {
    let mut game = game_with_contacts(2, 911_021);

    game.add_grievances(1, 0, 100.0);
    game.add_grievances(0, 1, 40.0);
    assert_eq!(game.players[1].grievances.get(&0), Some(&60.0));
    assert_eq!(game.players[0].grievances.get(&1), None);

    game.add_grievances(0, 1, 80.0);
    assert_eq!(game.players[1].grievances.get(&0), None);
    assert_eq!(game.players[0].grievances.get(&1), Some(&20.0));
}

#[test]
fn city_state_declaration_charges_its_suzerain_and_other_envoys() {
    let mut game = game_with_contacts(3, 911_022);
    let city_state = game.players.len();
    game.players.push(Player::new(city_state, "Geneva", true));
    game.record_contact(0, city_state);
    game.players[1].envoys.push((city_state, 3));
    game.players[2].envoys.push((city_state, 1));
    assert_eq!(game.suzerain_of(city_state), Some(1));

    game.do_declare_war(0, city_state)
        .expect("a met city-state can be declared on");

    assert_eq!(
        game.players[1].grievances.get(&0),
        Some(&CITY_STATE_SUZERAIN_WAR_GRIEVANCES)
    );
    assert_eq!(
        game.players[2].grievances.get(&0),
        Some(&CITY_STATE_ENVOY_WAR_GRIEVANCES)
    );
}

#[test]
fn city_capture_is_population_scaled_then_charged_again_when_ceded() {
    let mut game = game_with_contacts(2, 911_023);
    let target_position = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .expect("the compact test map has room for one more city");
    let target = game.found_city_for(1, target_position, Some("Border Town".to_string()));
    let attacker_capital = game.player_city_ids(0)[0];
    let defender_capital = game.player_city_ids(1)[0];
    game.cities.get_mut(&attacker_capital).unwrap().pop = 12;
    game.cities.get_mut(&defender_capital).unwrap().pop = 6;
    game.cities.get_mut(&target).unwrap().pop = 4;

    game.do_declare_war(0, 1).unwrap();
    let declaration = game.players[1].grievances[&0];
    game.capture_city(target, 0);
    game.do_keep_city(0, target).unwrap();
    let capture = game.cities[&target].occupation_charges[&1];
    assert!(
        capture > 0.0 && capture < CITY_CAPTURE_GRIEVANCES * 1.5,
        "a below-average city stays below the Surprise-War capture cap"
    );
    assert!((game.players[1].grievances[&0] - declaration - capture).abs() < 1e-9);

    game.turn += game.standard_duration(WAR_MIN_TURNS);
    game.do_make_peace(0, 1).unwrap();

    assert!(
        (game.players[1].grievances[&0] - declaration - 2.0 * capture).abs() < 1e-9,
        "peace recognition repeats the city capture grievance"
    );
    assert_eq!(game.cities[&target].occupied_from, None);
}

/// A captured city taken back in the same war: its holder pays nothing for it, does not
/// occupy it, and the peace gives nothing back. In the logs 56 of 56 such cities left the
/// balance where it was, and so did 7 of 7 peaces after one.
#[test]
fn taking_ones_own_city_back_costs_nothing_and_refunds_nothing() {
    let mut game = game_with_contacts(2, 911_023);
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .expect("the compact test map has room for one more city");
    let target = game.found_city_for(1, site, Some("Border Town".to_string()));
    game.do_declare_war(0, 1).unwrap();
    let declaration = game.players[1].grievances[&0];
    game.capture_city(target, 0);
    game.do_keep_city(0, target).unwrap();
    let charge = game.cities[&target].occupation_charges[&1];
    assert!(charge > 0.0);
    assert!(game.cities[&target].won_in_war);
    assert_eq!(game.cities[&target].occupied_from, Some(1));

    game.capture_city(target, 1);
    game.do_keep_city(1, target).unwrap();
    assert_eq!(game.players[1].grievances[&0], declaration + charge);
    assert_eq!(game.cities[&target].occupied_from, None);
    assert!(game.cities[&target].occupation_charges.is_empty());
    game.turn += game.standard_duration(WAR_MIN_TURNS);
    game.do_make_peace(0, 1).unwrap();
    assert_eq!(game.players[1].grievances[&0], declaration + charge);
    assert!(!game.wars.contains_key(&pair(0, 1)));
}

/// Each civilization is charged its own amount again for a ceded city, and loses it when the
/// city is handed over in a deal. In 23T082112Z (turn 174) the owner of four ceded cities
/// went up by 350, the 100, 100, 50 and 100 it had been charged, and its ally by 84, its own
/// 24, 24, 12 and 24. A civilization's fall cedes what is still occupied from it.
#[test]
fn everybody_charged_for_a_city_is_charged_again_when_it_is_ceded() {
    let mut game = game_with_contacts(4, 911_023);
    let mut sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    sites.sort_unstable();
    let site = sites.into_iter().find(|site| game.city_at(*site).is_none());
    let target = game.found_city_for(1, site.unwrap(), Some("Border Town".to_string()));
    let held = |game: &Game, by: usize| {
        let held = game.players[by].grievances.get(&0);
        held.copied().unwrap_or(0.0)
    };
    let befriend = |game: &mut Game, one: usize, other: usize, until: u32| {
        game.players[one].friends_until.insert(other, until);
        game.players[other].friends_until.insert(one, until);
    };
    let (over, until) = (game.turn, game.turn + 30);
    befriend(&mut game, 1, 2, until);
    game.capture_city(target, 0);
    game.do_keep_city(0, target).unwrap();
    let charges = game.cities[&target].occupation_charges.clone();
    assert_eq!(charges.keys().copied().collect::<Vec<_>>(), [1, 2]);
    assert_eq!((held(&game, 1), held(&game, 2)), (charges[&1], charges[&2]));

    // The friendship is over by then, and seat 3 has become a friend instead.
    befriend(&mut game, 1, 2, over);
    befriend(&mut game, 1, 3, until);
    assert!(!game.are_friends(1, 2) && game.are_friends(1, 3));
    let mut returned = game.clone();
    let mut at_peace = game.clone();
    at_peace.at_war.insert(pair(0, 1));
    at_peace.conclude_peace(0, 1, Vec::new());
    assert_eq!(at_peace.cities[&target].occupied_from, None);
    assert_eq!(held(&at_peace, 1), 2.0 * charges[&1]);
    assert_eq!(held(&at_peace, 2), 2.0 * charges[&2]);
    assert_eq!(held(&at_peace, 3), 0.0);

    let last = game.player_city_ids(1)[0];
    assert_eq!(game.cities[&target].occupied_from, Some(1));
    game.capture_city(last, 3);
    game.do_keep_city(3, last).unwrap();
    assert!(!game.players[1].alive);
    assert_eq!(game.cities[&target].occupied_from, None);
    assert_eq!(held(&game, 2), 2.0 * charges[&2]);
    assert_eq!(held(&game, 3), 0.0);

    let items = DealItems {
        cities: vec![target],
        ..DealItems::default()
    };
    returned.transfer_city_items(0, 1, &items);
    assert_eq!((held(&returned, 1), held(&returned, 2)), (0.0, 0.0));
}

/// The charge asks who held the city before the occupation (`9190b0`), so a city taken
/// from its occupier angers that one and not the occupier. It is occupied only where the
/// two are at war (`2c27e4`).
#[test]
fn a_city_taken_from_its_occupier_is_charged_with_its_holder() {
    let mut game = game_with_contacts(3, 911_023);
    let mut sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    sites.sort_unstable();
    let site = sites.into_iter().find(|site| game.city_at(*site).is_none());
    let target = game.found_city_for(1, site.unwrap(), Some("Border Town".to_string()));
    game.capture_city(target, 2);
    game.do_keep_city(2, target).unwrap();
    let mut at_war = game.clone();
    at_war.at_war.insert(pair(0, 1));
    for (game, occupied) in [(&mut game, None), (&mut at_war, Some(1))] {
        game.capture_city(target, 0);
        game.do_keep_city(0, target).unwrap();
        assert!(game.players[1].grievances[&0] > 0.0);
        assert_eq!(game.players[2].grievances.get(&0), None);
        assert_eq!(game.cities[&target].occupied_from, occupied);
    }
}

/// `927c00` in the shipped library: the war's own row for a city, whoever founded it.
/// Only a Reconquest War, and a war somebody was brought into, give back a city its
/// founder takes for nothing.
#[test]
fn a_retaken_city_is_free_in_the_wars_that_say_so() {
    let world = |casus: &str| {
        let mut game = game_with_contacts(3, 911_023);
        let site = game
            .map
            .tiles
            .keys()
            .copied()
            .find(|position| game.city_at(*position).is_none())
            .expect("the compact test map has room for one more city");
        let target = game.found_city_for(1, site, Some("Border Town".to_string()));
        for city in game.cities.values_mut() {
            city.pop = 4;
        }
        game.start_war(0, 1, casus_belli_profile(casus).unwrap(), None)
            .unwrap();
        (game, target)
    };
    for (casus, founded, kept, razed) in [
        ("surprise_war", true, 75.0, 225.0),
        ("surprise_war", false, 75.0, 225.0),
        ("golden_age_war", true, 12.0, 150.0),
        ("reconquest_war", true, 0.0, 0.0),
        ("reconquest_war", false, 50.0, 150.0),
        ("liberation_war", false, 50.0, 150.0),
        ("protectorate_war", true, 50.0, 150.0),
    ] {
        let (mut game, target) = world(casus);
        if founded {
            game.cities.get_mut(&target).unwrap().original_owner = 0;
        }
        assert_eq!(
            game.city_fate_grievances(0, 1, target, false),
            kept,
            "{casus}, founded {founded}"
        );
        assert_eq!(
            game.city_fate_grievances(0, 1, target, true),
            razed,
            "{casus}, founded {founded}, razed"
        );
    }

    // An ally that answers for the one attacked fights a Defensive Pact.
    let mut game = game_with_contacts(3, 911_023);
    install_alliance(&mut game, 1, 2);
    let held = game.player_city_ids(0)[0];
    game.do_declare_war(0, 1).unwrap();
    assert!(game.is_at_war(0, 2));
    for city in game.cities.values_mut() {
        city.pop = 4;
    }
    assert_eq!(game.city_fate_grievances(2, 0, held, false), 50.0);
    game.cities.get_mut(&held).unwrap().original_owner = 2;
    assert_eq!(game.city_fate_grievances(2, 0, held, false), 0.0);
    assert_eq!(game.city_fate_grievances(2, 0, held, true), 150.0);
}

/// The average runs over the cities of the civilizations, in whole numbers.
#[test]
fn a_small_city_costs_its_share_of_the_average_city() {
    let mut game = game_with_contacts(2, 911_023);
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Geneva", true));
    let mut sites = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| game.city_at(*position).is_none())
        .collect::<Vec<_>>()
        .into_iter();
    let foreign = game.found_city_for(minor, sites.next().unwrap(), None);
    let target = game.found_city_for(1, sites.next_back().unwrap(), None);
    for city in game.cities.values_mut() {
        city.pop = 10;
    }
    game.cities.get_mut(&foreign).unwrap().pop = 40;
    game.cities.get_mut(&target).unwrap().pop = 3;
    // 23 Citizens in three cities: 7 on average, and 4 of 7 of the 50 are taken off.
    assert_eq!(
        game.city_taking_grievances(target, CITY_CAPTURE_GRIEVANCES),
        50.0 - 28.0
    );
}

/// `SHARE_WAR_GRIEVANCES_DEFENSIVE_PERCENT` 25, asked of one player after the other: a
/// friend who comes after the victim finds its charge booked already.
#[test]
fn friends_feel_a_quarter_where_there_are_grievances_already() {
    let felt = |victim: usize, friend: usize, held: f64| {
        let mut game = game_with_contacts(3, 911_023);
        game.players[victim].friends_until.insert(friend, 500);
        game.players[friend].friends_until.insert(victim, 500);
        if held > 0.0 {
            game.players[victim].grievances.insert(0, held);
        }
        game.do_declare_war(0, victim).unwrap();
        assert_eq!(game.players[victim].grievances[&0], 150.0 + held);
        game.players[friend].grievances[&0]
    };
    // A quarter of 150 for a friend, and a quarter of that.
    assert_eq!(felt(2, 1, 0.0), 37.0);
    assert_eq!(felt(2, 1, 20.0), 9.0);
    assert_eq!(felt(1, 2, 0.0), 9.0);

    // A city is felt less when its captor holds Grievances against the loser.
    let taken = |held: f64| {
        let mut game = game_with_contacts(3, 911_023);
        install_alliance(&mut game, 1, 2);
        game.players[0].grievances.insert(2, held);
        game.add_war_grievances(2, 0, 50.0, |balance| balance <= -1.0);
        game.players[1].grievances.get(&0).copied()
    };
    assert_eq!(taken(0.0), Some(25.0));
    assert_eq!(taken(80.0), Some(6.0));
}

/// `RazeCity_Expansion2.lua:42`: 100 for the city and 200 for its owner.
#[test]
fn bringing_a_civilization_back_pays_three_hundred_favor() {
    let mut game = game_with_contacts(3, 911_025);
    let last = game.player_city_ids(1)[0];
    game.capture_city(last, 2);
    game.do_keep_city(2, last).unwrap();
    assert!(!game.players[1].alive);
    game.capture_city(last, 0);
    game.players[0].diplomatic_favor = 0.0;
    game.do_liberate_city(0, last).unwrap();
    assert!(game.players[1].alive);
    assert_eq!(game.players[0].diplomatic_favor, 300.0);
}

#[test]
fn returning_an_occupied_city_relieves_its_former_owner_only() {
    let mut game = game_with_contacts(3, 9_110_231);
    let target_position = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .expect("the compact test map has room for one more city");
    let target = game.found_city_for(1, target_position, Some("Returned Town".to_string()));

    game.capture_city(target, 0);
    game.do_keep_city(0, target).unwrap();
    let charge = game.cities[&target].occupation_charges[&1];
    game.players[2].grievances.insert(0, charge + 30.0);

    game.transfer_city_items(
        0,
        1,
        &DealItems {
            cities: vec![target],
            ..DealItems::default()
        },
    );

    assert_eq!(game.cities[&target].owner, 1);
    assert_eq!(game.players[1].grievances.get(&0), None);
    assert!(
        (game.players[2].grievances[&0] - charge - 30.0).abs() < 1e-9,
        "return is bilateral; global goodwill belongs to liberation"
    );
    // The charges stay with the city, for another deal (`41e7f4`).
    assert_eq!(game.cities[&target].occupation_charges[&1], charge);
}

#[test]
fn liberation_relieves_its_points_without_erasing_unrelated_grievances() {
    let mut game = game_with_contacts(4, 911_024);
    let target_position = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .expect("the compact test map has room for one more city");
    let target = game.found_city_for(1, target_position, Some("Liberation".to_string()));
    game.cities.get_mut(&target).unwrap().pop = 4;

    game.capture_city(target, 2);
    game.do_keep_city(2, target).unwrap();
    game.capture_city(target, 0);
    let relief = LIBERATION_RELIEF;
    game.players[1].grievances.insert(0, relief + 30.0);
    game.players[3].grievances.insert(0, relief + 30.0);

    game.do_liberate_city(0, target).unwrap();

    for observer in [1, 3] {
        assert!(
            (game.players[observer].grievances[&0] - 30.0).abs() < 1e-9,
            "liberation removes its own points for observer {observer}"
        );
    }
}

/// "Allies automatically form a Defensive Pact", and it is one hop: the ally of
/// an ally stays out, and so does the attacker's. In the logged games the ally
/// of a civilization that was struck was at war with the attacker at once, or on
/// the next reading, unless the two were friends.
#[test]
fn an_ally_of_the_one_who_is_struck_joins_and_nobody_else_does() {
    let mut game = game_with_contacts(5, 91_103);
    install_alliance(&mut game, 1, 2);
    install_alliance(&mut game, 2, 3);
    install_alliance(&mut game, 0, 4);
    let mut friends = game.clone();
    let mut started_by_the_ally = game.clone();

    game.do_declare_war(0, 1).unwrap();
    assert!(game.is_at_war(0, 2), "the ally answers");
    assert!(!game.is_at_war(0, 3), "the ally's own ally does not");
    assert!(!game.is_at_war(4, 1) && !game.is_at_war(4, 2));

    friends.players[0].friends_until.insert(2, 500);
    friends.players[2].friends_until.insert(0, 500);
    friends.do_declare_war(0, 1).unwrap();
    assert!(friends.is_at_war(0, 1));
    assert!(
        !friends.is_at_war(0, 2),
        "a friend of the attacker stays out"
    );
    assert!(friends.are_friends(0, 2) && friends.are_allied(1, 2));

    started_by_the_ally.do_declare_war(1, 0).unwrap();
    assert!(
        !started_by_the_ally.is_at_war(0, 2),
        "a war the ally starts is its own"
    );
    assert!(
        started_by_the_ally.is_at_war(1, 4),
        "and the other side's ally answers"
    );
}

/// `DiplomaticStateActions` has the Alliance only among declared friends. The
/// friendship and the Alliance may be agreed on one turn, so one offer may ask
/// for both. No Defensive Pact is signed beside it.
#[test]
fn an_alliance_is_offered_to_a_declared_friend() {
    let mut game = game_with_contacts(2, 91_103);
    for seat in [0, 1] {
        game.players[seat]
            .civics
            .insert(crate::name!("civil_service"));
    }
    let offer = |friendship: bool| Action::ProposeDeal {
        player: 1,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship,
        peace: false,
        alliance: Some("military".to_string()),
    };
    assert!(game.apply(0, &offer(false)).is_err());
    game.clone().apply(0, &offer(true)).unwrap();
    for (seat, other) in [(0, 1), (1, 0)] {
        game.players[seat].friends_until.insert(other, 500);
    }
    game.apply(0, &offer(false)).unwrap();
    let deal = game.pending_deals.last().unwrap().id;
    game.current = 1;
    game.apply(1, &Action::AcceptDeal { deal }).unwrap();
    assert!(game.are_allied(0, 1));
    assert!(game
        .apply(1, &Action::ProposeDefensivePact { player: 0 })
        .is_err());
}

/// `Game::seats_without_pacts`: two of the seats named sign no friendship and no
/// alliance; peace, Open Borders and a pact with anyone else stay open to them.
#[test]
fn seats_without_pacts_sign_none_with_each_other() {
    let mut game = game_with_contacts(3, 91_107);
    let offer = |player: usize, friendship: bool, alliance: bool| Action::ProposeDeal {
        player,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship,
        peace: false,
        alliance: alliance.then(|| "military".to_string()),
    };
    for seat in 0..3 {
        game.players[seat]
            .civics
            .insert(crate::name!("civil_service"));
    }
    game.clone().apply(0, &offer(1, true, false)).unwrap();
    game.clone().apply(0, &offer(1, true, true)).unwrap();
    game.seats_without_pacts = [0, 1].into();
    assert!(game.apply(0, &offer(1, true, false)).is_err());
    assert!(game.apply(0, &offer(1, true, true)).is_err());
    game.clone().apply(0, &offer(2, true, true)).unwrap();
    game.at_war.insert((0, 1));
    let peace = Action::ProposeDeal {
        player: 1,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: false,
        peace: true,
        alliance: None,
    };
    game.apply(0, &peace).unwrap();
}

/// EXPERIMENT: one friend or ally a player. Two offers can wait for one seat, the
/// second lapses once the first is signed, and the two friends may still become allies.
#[test]
fn where_the_lobby_allows_one_friend_the_second_offer_lapses() {
    let mut game = game_with_contacts(3, 91_107);
    let offer = |player: usize, alliance: bool| Action::ProposeDeal {
        player,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: !alliance,
        peace: false,
        alliance: alliance.then(|| "military".to_string()),
    };
    for seat in 0..3 {
        (game.players[seat].civics).insert(crate::name!("civil_service"));
        (game.players[seat].counters).insert("exp_one_friend".to_string(), 1);
    }
    for seat in [0, 2] {
        game.current = seat;
        game.apply(seat, &offer(1, false)).unwrap();
    }
    let offers: Vec<u32> = game.pending_deals.iter().map(|deal| deal.id).collect();
    game.current = 1;
    let sign = |deal: u32| Action::AcceptDeal { deal };
    game.apply(1, &sign(offers[0])).unwrap();
    assert!(game.apply(1, &sign(offers[1])).is_err());
    assert!(game.are_friends(0, 1) && !game.are_friends(1, 2));
    game.current = 2;
    assert!(game.apply(2, &offer(0, false)).is_err());
    game.current = 0;
    game.apply(0, &offer(1, true)).unwrap();
}

/// `LOC_DIPLOACTION_INVALID_REASON_YOU_HAVE_THIS_ALLIANCE`. Both offers were
/// good when they were made.
#[test]
fn the_second_of_two_offers_of_one_alliance_lapses() {
    let mut game = game_with_contacts(3, 91_105);
    for seat in 0..3 {
        game.players[seat]
            .civics
            .insert(crate::name!("civil_service"));
        for other in (0..3).filter(|other| *other != seat) {
            game.players[seat].friends_until.insert(other, 500);
        }
    }
    let mut offers = Vec::new();
    for (seat, kind) in [(0, "research"), (2, "research"), (2, "military")] {
        game.current = seat;
        let offer = Action::ProposeDeal {
            player: 1,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: false,
            peace: false,
            alliance: Some(kind.to_string()),
        };
        game.apply(seat, &offer).unwrap();
        offers.push(game.pending_deals.last().unwrap().id);
    }
    game.current = 1;
    let accept = |deal: u32| Action::AcceptDeal { deal };
    let offered = |game: &Game, deal| game.legal_actions(1).contains(&accept(deal));
    assert!(offers.iter().all(|deal| offered(&game, *deal)));

    game.apply(1, &accept(offers[0])).unwrap();

    assert!(!offered(&game, offers[1]));
    assert!(game.apply(1, &accept(offers[1])).is_err());
    assert!(!game.are_allied(1, 2));
    game.apply(1, &accept(offers[2])).unwrap();
    assert!(game.are_allied(1, 0) && game.are_allied(1, 2));
}

#[test]
fn joint_war_records_both_signatories_and_enforces_its_thirty_turn_term() {
    let mut game = game_with_contacts(3, 91_104);
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.players[1].civics.insert(crate::name!("foreign_trade"));
    game.current = 0;
    game.apply(
        0,
        &Action::ProposeJointWar {
            player: 1,
            target: 2,
        },
    )
    .unwrap();
    let offer = game.pending_deals.last().unwrap().id;

    game.current = 1;
    game.apply(1, &Action::AcceptDeal { deal: offer }).unwrap();
    let until = game.turn + game.standard_duration(STANDARD_DEAL_TURNS);
    for front in [pair(0, 2), pair(1, 2)] {
        let war = &game.wars[&front];
        assert_eq!(war.casus_belli.as_deref(), Some("joint_war"));
        assert_eq!(war.joint_war_until, Some(until));
    }
    assert!(game.do_make_peace(0, 2).is_err());
    game.turn = until - 1;
    assert!(game.do_make_peace(0, 2).is_err());
    game.turn = until;
    game.do_make_peace(0, 2).unwrap();

    let observed = crate::obs::observation(&game, 1);
    assert_eq!(observed["wars"][0]["casus_belli"], "joint_war");
    assert_eq!(observed["wars"][0]["joint_war_until"], until);
}

/// `DIPLOACTION_THIRD_PARTY_WAR`: a civilization at war may ask another to join
/// it, or be asked by one that wants to, unless one has denounced the other.
#[test]
fn a_third_civilization_can_join_an_ongoing_war() {
    // Whether the one at war asks (0) or the one at peace (1).
    for asker in [0, 1] {
        let mut game = game_with_contacts(3, 91_104);
        for pid in [0, 1] {
            game.players[pid]
                .civics
                .insert(crate::name!("foreign_trade"));
        }
        game.do_declare_war(0, 2).unwrap();
        let declared = game.wars[&pair(0, 2)].casus_belli.clone();
        let other = 1 - asker;
        let ask = Action::ProposeJointWar {
            player: other,
            target: 2,
        };
        game.current = asker;
        assert!(game.legal_actions(asker).contains(&ask));
        for (denouncer, denounced) in [(asker, other), (other, asker)] {
            let mut hostile = game.clone();
            hostile.players[denouncer]
                .denounced_until
                .insert(denounced, hostile.turn + 10);
            assert!(!hostile.legal_actions(asker).contains(&ask));
        }

        game.apply(asker, &ask).unwrap();
        let offer = game.pending_deals.last().unwrap().id;
        let owed = game.players[2].grievances.get(&0).copied();
        game.current = other;
        game.apply(other, &Action::AcceptDeal { deal: offer })
            .unwrap();
        let until = game.turn + game.standard_duration(STANDARD_DEAL_TURNS);
        assert!(game.is_at_war(1, 2));
        let joined = &game.wars[&pair(1, 2)];
        assert_eq!(joined.casus_belli.as_deref(), Some("joint_war"));
        assert_eq!(joined.declarer, 1);
        // Both signed for 30 turns; the first war is otherwise what it was.
        for front in [pair(0, 2), pair(1, 2)] {
            assert_eq!(game.wars[&front].joint_war_until, Some(until));
        }
        assert_eq!(game.wars[&pair(0, 2)].casus_belli, declared);
        assert_eq!(game.players[2].grievances.get(&0).copied(), owed);
        assert!(!game.joint_war_available(0, 1, 2), "nobody is left to join");
    }
}

/// `DiplomaticActions_XP2`: asking costs 30 Favor. A refusal gives it back,
/// costs 25 Grievances and stands 30 turns at every speed. Each thing done
/// meanwhile costs 25 more, and a promise broken costs 100.
#[test]
fn a_refused_promise_costs_twenty_five_and_so_does_carrying_on() {
    let owed = |game: &Game| game.players[0].grievances.get(&1).copied().unwrap_or(0.0);
    let ask = Action::RequestPromise {
        player: 1,
        promise: "no_spying".to_string(),
    };
    for speed in [GameSpeed::Standard, GameSpeed::Online] {
        let mut game = game_with_contacts(3, 911_041);
        game.game_speed = speed;
        game.players[0].diplomatic_favor = 45.0;
        game.break_promises_on_spying(1, 0);
        assert_eq!(owed(&game), 0.0, "conduct nobody has complained of");
        game.apply(0, &ask).unwrap();
        assert_eq!(game.players[0].diplomatic_favor, 15.0);
        let deal = game.pending_deals.last().unwrap().id;
        game.current = 1;
        game.apply(1, &Action::RejectDeal { deal }).unwrap();
        assert_eq!(
            (owed(&game), game.players[0].diplomatic_favor),
            (25.0, 45.0)
        );
        game.break_promises_on_spying(1, 0);
        game.break_promises_on_spying(1, 2);
        assert_eq!(owed(&game), 50.0, "the third leader never asked");
        game.at_war.insert((0, 1));
        game.break_promises_on_spying(1, 0);
        assert_eq!(owed(&game), 50.0, "nothing counts between enemies");
        game.at_war.clear();
        game.turn += 29;
        game.break_promises_on_spying(1, 0);
        assert_eq!(owed(&game), 75.0);
        game.turn += 1;
        game.break_promises_on_spying(1, 0);
        assert_eq!(owed(&game), 75.0, "the refusal has lapsed");

        // Accepted this time, and kept for 30 turns.
        for (later, broken) in [(29, true), (30, false)] {
            let mut game = game.clone();
            game.current = 0;
            game.apply(0, &ask).unwrap();
            let deal = game.pending_deals.last().unwrap().id;
            game.current = 1;
            game.apply(1, &Action::AcceptDeal { deal }).unwrap();
            assert_eq!(game.players[0].diplomatic_favor, 15.0);
            game.turn += later;
            game.break_promises_on_spying(1, 0);
            assert_eq!(owed(&game), if broken { 175.0 } else { 75.0 });
        }
    }
}

/// "If you ignore or deny a Request ... the other civilization gets
/// Grievances against you."
#[test]
fn an_unanswered_promise_request_is_a_refusal() {
    let mut game = game_with_contacts(2, 911_042);
    game.players[0].diplomatic_favor = 30.0;
    game.break_promises_on_conversion(1, 0);
    game.do_request_promise(0, 1, "no_conversion").unwrap();
    assert_eq!(game.players[0].diplomatic_favor, 0.0);
    game.turn = game.pending_deals[0].expires + 1;
    game.process_diplomacy(1);
    assert!(game.pending_deals.is_empty());
    assert_eq!(game.players[0].diplomatic_favor, 30.0);
    assert!(game.promise_refused_until(1, 0, "no_conversion") > game.turn);
}

/// `CITY_MIN_DISTANCE_FOR_INCURSION` 8. In 360 live games 131 of 386 cities
/// founded within 8 hexes drew a request, and 1 of 80 at 9.
#[test]
fn a_city_within_eight_hexes_is_settled_too_near() {
    let mut game = game_with_contacts(2, 911_043);
    let theirs = game.cities[&game.player_city_ids(0)[0]].pos;
    for distance in [4, 8, 9] {
        game.players[0].diplomatic_incidents.clear();
        let site = *game
            .map
            .tiles
            .keys()
            .find(|site| game.wdist(theirs, **site) == distance)
            .unwrap();
        game.break_promises_on_settlement(1, site);
        assert_eq!(
            game.promise_request_incident_exists(0, 1, "no_settling"),
            distance <= 8,
            "{distance}"
        );
    }
}

/// Digging on another's land is the fourth thing a leader can ask you to stop.
#[test]
fn an_artifact_dug_up_on_their_land_can_be_complained_of() {
    let mut game = game_with_contacts(2, 911_044);
    let theirs = game.cities[&game.player_city_ids(0)[0]].pos;
    game.break_promises_on_excavating(0, theirs);
    game.break_promises_on_excavating(1, theirs);
    assert!(game.promise_request_incident_exists(0, 1, "no_excavating"));
    assert!(game.players[1].diplomatic_incidents.is_empty());
    assert!(!Game::valid_promise_kind("no_city_state_attack"));
}

#[test]
fn promises_and_demands_feed_the_retribution_and_grievance_ledgers() {
    let mut game = game_with_contacts(2, 91_105);
    game.current = 0;
    game.players[0].diplomatic_favor = 200.0;
    assert!(game
        .apply(
            0,
            &Action::RequestPromise {
                player: 1,
                promise: "no_spying".to_string(),
            },
        )
        .is_err());
    // Discuss promises appear only after the requested leader performed
    // the matching action. Record the same directional incident that a
    // real Spy mission would have created.
    game.record_diplomatic_incident(0, 1, "no_spying");
    game.apply(
        0,
        &Action::RequestPromise {
            player: 1,
            promise: "no_spying".to_string(),
        },
    )
    .unwrap();
    let promise_offer = game.pending_deals.last().unwrap().id;
    game.current = 1;
    game.apply(
        1,
        &Action::AcceptDeal {
            deal: promise_offer,
        },
    )
    .unwrap();
    assert!(game.promise_active(1, 0, "no_spying"));

    assert!(game.break_promise(1, 0, "no_spying"));
    assert_eq!(
        game.players[0].grievances.get(&1),
        Some(&PROMISE_BROKEN_GRIEVANCES)
    );
    game.turn += game.standard_duration(STANDARD_DEAL_TURNS);
    game.current = 0;
    game.apply(
        0,
        &Action::RequestPromise {
            player: 1,
            promise: "no_spying".to_string(),
        },
    )
    .unwrap();
    let repeat_promise_offer = game.pending_deals.last().unwrap().id;
    game.current = 1;
    game.apply(
        1,
        &Action::AcceptDeal {
            deal: repeat_promise_offer,
        },
    )
    .unwrap();
    assert!(game.break_promise(1, 0, "no_spying"));
    assert_eq!(
        game.players[0].grievances.get(&1),
        Some(&(2.0 * PROMISE_BROKEN_GRIEVANCES)),
        "the second broken promise costs what the first did"
    );
    game.players[0].civics.insert(crate::name!("early_empire"));
    game.current = 0;
    game.apply(0, &Action::Denounce { player: 1 }).unwrap();
    game.turn += game.standard_duration(5);
    assert!(game.casus_belli_available(0, 1, "retribution_war"));

    let mut demand = game_with_contacts(2, 91_106);
    demand.players[1].gold = 20.0;
    demand.current = 0;
    assert!(demand
        .apply(
            0,
            &Action::DemandGold {
                player: 1,
                gold: 20.0,
            },
        )
        .is_err());
    demand.apply(0, &Action::Denounce { player: 1 }).unwrap();
    assert!(demand
        .apply(
            0,
            &Action::DemandGold {
                player: 1,
                gold: 21.0,
            },
        )
        .is_err());
    demand
        .apply(
            0,
            &Action::DemandGold {
                player: 1,
                gold: 20.0,
            },
        )
        .unwrap();
    let demand_offer = demand.pending_deals.last().unwrap().id;
    demand.current = 1;
    demand
        .apply(1, &Action::RejectDeal { deal: demand_offer })
        .unwrap();
    // The Grievance log has no line for a refused demand.
    assert_eq!(demand.players[0].grievances.get(&1), None);
    assert_eq!(demand.players[1].grievances.get(&0), Some(&25.0));

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored.players[0].diplomatic_incidents, game.players[0].diplomatic_incidents,
        "the conduct that unlocks a future promise survives save/load"
    );
}

/// A conqueror holds a captured city until it decides, fills the place its
/// Wonder gives, and may then raze it or free it.
#[test]
fn a_card_goes_with_the_wonder_of_a_captured_city_given_up() {
    let mut game = game_with_contacts(4, 911_027);
    let at = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    let target = game.found_city_for(1, at, Some("Lhasa".to_string()));
    let city = game.cities.get_mut(&target).unwrap();
    city.pop = 4;
    city.wonders.insert(crate::name!("potala_palace"), at);
    game.capture_city(target, 2);
    game.do_keep_city(2, target).unwrap();

    // Classical Republic has one Diplomatic place and one wildcard.
    game.players[0].government = Some("classical_republic".to_string());
    let deck = |game: &Game| {
        let mut deck = NameSet::new();
        for card in game.rules.policies.keys() {
            deck.insert(*card);
            if !game.policies_fit(0, &deck) {
                deck.remove(card);
            }
        }
        deck
    };
    game.players[0].policies = deck(&game);
    let held = game.players[0].policies.len();
    game.capture_city(target, 0);
    game.players[0].policies = deck(&game);
    assert_eq!(game.players[0].policies.len(), held + 1);

    let mut razed = game.clone();
    razed.do_raze_city(0, target).unwrap();
    game.do_liberate_city(0, target).unwrap();
    for after in [razed, game] {
        assert_eq!(after.players[0].policies.len(), held);
        assert!(after.policies_fit(0, &after.players[0].policies));
    }
}
