use super::*;

fn team_game(players: usize, teams: Vec<Option<usize>>, seed: u64) -> Game {
    Game::new_with(GameOptions {
        barbarians: false,
        teams,
        ..GameOptions::new(players, 24, 16, seed, 80, 0)
    })
}

fn found_capitals(game: &mut Game) -> Vec<u32> {
    let players: Vec<usize> = (0..game.players.len())
        .filter(|pid| game.players[*pid].is_major())
        .collect();
    let mut capitals = Vec::with_capacity(players.len());
    for pid in players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let city = game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
        capitals.push(city);
    }
    capitals
}

#[cfg(any())]
fn teams_persist_share_sight_and_grant_completed_technology_eurekas() {
    let mut game = team_game(4, vec![Some(0), Some(0), Some(1), Some(1)], 88_001);
    assert!(game.same_team(0, 1));
    assert!(!game.same_team(0, 2));
    assert!(game.are_allied(0, 1));
    assert!(game.are_friends(0, 1));
    assert!(game.has_open_borders(0, 1));
    assert!(game.do_declare_war(0, 1).is_err());

    let scout = game.player_unit_ids(0)[0];
    let seen = game.units[&scout].pos;
    for unit in game
        .units
        .keys()
        .copied()
        .filter(|unit| *unit != scout)
        .collect::<Vec<_>>()
    {
        game.remove_unit(unit);
    }
    assert!(game.player_visibility(1).contains(&seen));
    assert!(!game.player_visibility(2).contains(&seen));

    game.players[1].research = Some("pottery".to_string());
    game.players[1].research_progress = 0.0;
    game.share_team_technology_boost(0, "pottery");
    assert!(game.players[1]
        .boosted_techs
        .contains(&crate::name!("pottery")));
    assert_eq!(game.tech_cost("pottery"), 25.0);
    assert_eq!(game.players[1].research_progress, 9.0);
    assert!(!game.players[2]
        .boosted_techs
        .contains(&crate::name!("pottery")));

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.team_members(0), vec![0, 1]);
    assert_eq!(restored.players[2].team, Some(1));
}

#[cfg(any())]
fn declaring_and_ending_war_moves_both_complete_teams() {
    let mut game = team_game(4, vec![Some(0), Some(0), Some(1), Some(1)], 88_002);
    game.record_contact(0, 2);
    game.do_declare_war(0, 2).unwrap();
    for attacker in [0, 1] {
        for defender in [2, 3] {
            assert!(game.is_at_war(attacker, defender));
        }
    }
    assert!(!game.is_at_war(0, 1));
    assert!(!game.is_at_war(2, 3));
    assert_eq!(game.at_war.len(), 4);

    // A war runs its shipped minimum before either side may settle it.
    game.turn += 10;
    game.do_make_peace(1, 3).unwrap();
    for attacker in [0, 1] {
        for defender in [2, 3] {
            assert!(!game.is_at_war(attacker, defender));
        }
    }
    assert!(game.at_war.is_empty());
}

#[cfg(any())]
fn teammate_population_is_neutral_to_loyalty_pressure() {
    let mut teamed = team_game(2, vec![Some(0), Some(0)], 88_003);
    let cities = found_capitals(&mut teamed);
    let own = cities[0];
    let teammate = cities[1];
    // Place the teammate inside the pressure radius and make its
    // population overwhelming. Only the relationship differs below.
    let own_pos = teamed.cities[&own].pos;
    let near = teamed
        .wdisk(own_pos, 2)
        .into_iter()
        .find(|position| *position != own_pos)
        .unwrap();
    let old = teamed.cities[&teammate].pos;
    teamed.city_by_pos.remove(&teamed.map.tiles, old);
    teamed.city_by_pos.insert(&teamed.map.tiles, near, teammate);
    teamed.cities.get_mut(&teammate).unwrap().pos = near;
    teamed.cities.get_mut(&teammate).unwrap().pop = 20;
    teamed.cities.get_mut(&own).unwrap().loyalty = 50.0;
    let mut rival = teamed.clone();
    rival.players[1].team = Some(1);
    // Only a civilization that has met us presses on our cities.
    rival.players[0].met.insert(1);
    rival.players[1].met.insert(0);

    teamed.process_loyalty(0);
    rival.process_loyalty(0);
    assert!(teamed.cities[&own].loyalty > rival.cities[&own].loyalty);
    assert_eq!(teamed.cities[&own].owner, 0);
}

#[cfg(any())]
fn team_domination_religion_score_and_terminal_credit_follow_stock_rules() {
    let mut domination = team_game(4, vec![Some(0), Some(0), Some(1), Some(1)], 88_004);
    let capitals = found_capitals(&mut domination);
    // Every original Capital has to be somebody's on the team. The other
    // side's do not count as lost to each other, and it does not matter which
    // of us holds which.
    domination.cities.get_mut(&capitals[2]).unwrap().owner = 3;
    domination.cities.get_mut(&capitals[3]).unwrap().owner = 2;
    domination.check_domination();
    assert_eq!(domination.winner, None);
    // The tracker counts them the same way: it read 4 of 4 here, and no win.
    let held = |game: &Game| {
        let races = game.victory_races(0, 1);
        (races.controlled_capitals, races.capital_target)
    };
    assert_eq!(held(&domination), (2, 4));
    for (capital, holder) in [(2, 0), (3, 1), (0, 1), (1, 0)] {
        domination.cities.get_mut(&capitals[capital]).unwrap().owner = holder;
    }
    assert_eq!(held(&domination), (4, 4));
    domination.check_domination();
    assert_eq!(domination.winner, Some(0));
    assert_eq!(domination.winning_players(), vec![0, 1]);

    let mut religion = team_game(4, vec![Some(0), Some(0), Some(1), Some(1)], 88_005);
    let capitals = found_capitals(&mut religion);
    religion.players[0].religion = Some("First Faith".to_string());
    religion.players[1].religion = Some("Second Faith".to_string());
    for (city, faith) in [(capitals[2], "First Faith"), (capitals[3], "Second Faith")] {
        let city = religion.cities.get_mut(&city).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure = BTreeMap::from([(faith.to_string(), 1_000.0)]);
    }
    // Two rivals to convert, not two and the seat itself.
    let races = religion.victory_races(0, 1);
    assert_eq!((races.converted_civs, races.religious_target), (2, 2));
    religion.check_religious_victory();
    assert_eq!(religion.winning_players(), vec![0, 1]);

    let team_score = religion.team_score_rank_key(0).0;
    assert_eq!(team_score, religion.score(0) + religion.score(1));
    religion.players[1].alive = false;
    assert_eq!(religion.team_score_rank_key(0).0, religion.score(0));
}

/// They fill the pool of who sends them and beat the other side's, not each other.
#[cfg(any())]
fn a_teammates_tourists_count() {
    let mut game = team_game(4, vec![Some(0), Some(0), Some(1), Some(1)], 88_006);
    for (a, b) in [(0, 1), (0, 2), (0, 3)] {
        game.record_contact(a, b);
    }
    game.players[0].tourism_pressure.insert(1, 1_600.0);
    for (pid, culture) in [(1, 900.0), (2, 100.0), (3, 100.0)] {
        game.players[pid].culture_lifetime = culture;
    }
    assert_eq!(game.foreign_tourists(0), 2);
    assert_eq!(game.domestic_tourists(1), 7);
    game.check_culture_victory();
    assert_eq!(game.winner, Some(0), "the teammate keeps more at home");
}

/// Two that are friends, for the thirty turns a Declaration of Friendship runs.
fn befriend(game: &mut Game, first: usize, second: usize) {
    game.record_contact(first, second);
    let until = game.agreement_end();
    game.players[first].friends_until.insert(second, until);
    game.players[second].friends_until.insert(first, until);
}

fn declares_on(game: &Game, pid: usize) -> BTreeSet<usize> {
    game.legal_actions(pid)
        .into_iter()
        .filter_map(|action| match action {
            Action::DeclareWar { player } | Action::DeclareWarWithCasusBelli { player, .. } => {
                Some(player)
            }
            _ => None,
        })
        .collect()
}

/// `LOC_DIPLOMACY_ACTION_FAILURE_REASON_FRIENDLY_TEAM_MEMBERS`: "Some member of
/// your team is a friend or ally of a member of this player's team."
#[cfg(any())]
fn one_friendship_across_the_teams_keeps_both_teams_from_war() {
    let mut game = team_game(4, vec![Some(0), Some(0), Some(1), Some(1)], 88_005);
    found_capitals(&mut game);
    game.record_contact(0, 2);
    game.record_contact(0, 3);
    assert_eq!(declares_on(&game, 0), BTreeSet::from([2, 3]));

    // Neither the one who declares nor the one declared on signed it, and a
    // justified war is refused like any other.
    game.do_denounce(0, 2).unwrap();
    game.turn += 6;
    befriend(&mut game, 1, 3);
    assert!(game.casus_belli_available(0, 2, "formal_war"));
    assert!(game.do_declare_war(0, 2).is_err());
    assert!(game.do_declare_war(2, 0).is_err());
    assert!(game
        .do_declare_war_with_casus_belli(0, 2, "formal_war")
        .is_err());
    assert!(game.at_war.is_empty());
    assert!(game.are_friends(1, 3), "and the friendship still stands");
    assert_eq!(declares_on(&game, 0), BTreeSet::new());
    // The panel gives the reason, so a seat deciding from its own view knows.
    assert_eq!(
        declares_on(&game.player_decision_view(0), 0),
        BTreeSet::new()
    );

    // It lasts as long as the friendship does.
    game.turn = game.players[1].friends_until[&3];
    assert_eq!(declares_on(&game, 0), BTreeSet::from([2, 3]));
    game.do_declare_war(0, 2).unwrap();
    assert!(game.is_at_war(1, 3));
}

fn alliance_kinds_offered(game: &Game, pid: usize, other: usize) -> Vec<String> {
    game.legal_actions(pid)
        .into_iter()
        .filter_map(|action| match action {
            Action::ProposeDeal {
                player,
                alliance,
                friendship,
                ..
            } if player == other => {
                assert!(!friendship, "teammates have no friendship to declare");
                alliance
            }
            _ => None,
        })
        .collect()
}

fn ally(game: &mut Game, from: usize, to: usize, kind: &str) -> Result<(), String> {
    game.do_propose_deal(
        from,
        to,
        0.0,
        0.0,
        0.0,
        0.0,
        false,
        false,
        false,
        Some(kind),
    )?;
    let deal = game.pending_deals.last().unwrap().id;
    game.do_accept_deal(to, deal)
}

/// `DiplomaticStateActions` lists each kind of Alliance under
/// `DIPLO_STATE_ALLIED` with `TeamOnly="true"`: being on one team is an
/// alliance without a kind, and teammates may sign one that has a kind.
#[cfg(any())]
fn teammates_sign_each_kind_of_alliance_and_one_at_a_time() {
    let mut game = team_game(4, vec![Some(0), Some(0), Some(0), Some(1)], 88_006);
    found_capitals(&mut game);
    assert_eq!(alliance_kinds_offered(&game, 0, 1), Vec::<String>::new());
    assert!(
        ally(&mut game, 0, 1, "research").is_err(),
        "no Civil Service"
    );
    for player in 0..3 {
        game.players[player]
            .civics
            .insert(crate::name!("civil_service"));
    }
    let kinds = ["research", "cultural", "economic", "military", "religious"];
    assert_eq!(alliance_kinds_offered(&game, 0, 1), kinds);

    // Two offers that cross: the second finds the pair allied already.
    game.do_propose_deal(
        1,
        0,
        0.0,
        0.0,
        0.0,
        0.0,
        false,
        false,
        false,
        Some("military"),
    )
    .unwrap();
    let crossed = game.pending_deals.last().unwrap().id;
    ally(&mut game, 0, 1, "research").unwrap();
    assert!(game.do_accept_deal(0, crossed).is_err());
    assert_eq!(game.alliance_with(0, 1).unwrap().kind, "research");
    // One alliance to a pair, and one of each kind to a civilization.
    assert_eq!(alliance_kinds_offered(&game, 0, 1), Vec::<String>::new());
    assert!(ally(&mut game, 0, 1, "military").is_err());
    assert_eq!(game.alliance_with(0, 1).unwrap().kind, "research");
    assert_eq!(alliance_kinds_offered(&game, 0, 2), kinds[1..]);

    // They are still teammates when it runs out.
    game.turn = game.alliance_with(0, 1).unwrap().ends;
    assert!(game.alliance_with(0, 1).is_none());
    assert!(game.are_allied(0, 1));
    assert_eq!(alliance_kinds_offered(&game, 0, 1), kinds);
}

#[cfg(any())]
fn premier_faith_victory_waits_for_the_fourth_opponent_and_skips_secular_teammates() {
    use crate::setup::{
        BaseRuleset, GameSpeed, MapScript, MapTopology, StartPosition, TurnStructure, WorldAge,
        PREMIER_EXCLUSIONS, PREMIER_TEAMS,
    };

    let mut game = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        map_script: MapScript::Lakes,
        map_topology: MapTopology::Flat,
        start_position: StartPosition::Balanced,
        world_age: WorldAge::New,
        excluded_natural_wonders: PREMIER_EXCLUSIONS,
        disaster_intensity: 0,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_string(),
        teams: PREMIER_TEAMS.map(Some).to_vec(),
        difficulty: "prince".into(),
        seat_cheat_levels: (0..8).map(|seat| (seat, 0)).collect(),
        barbarians: false,
        ..GameOptions::new(8, 84, 54, 88008, 250, 12)
    });
    let capital = found_capitals(&mut game);
    let first = "Catholicism";
    let second = "Islam";
    game.players[0].religion = Some(first.into());
    game.players[3].religion = Some(second.into());

    let convert = |game: &mut Game, id: u32, faith: &str| {
        let city = game.cities.get_mut(&id).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure = BTreeMap::from([(faith.to_string(), 1000.0)]);
    };
    for (seat, faith) in [(0, first), (3, second), (1, first), (2, first), (4, second)] {
        convert(&mut game, capital[seat], faith);
    }
    let check = |game: &mut Game, expected: usize| {
        for seat in [0, 3, 5, 6] {
            let races = game.victory_races(seat, 1);
            assert_eq!(
                (races.converted_civs, races.religious_target),
                (expected, 4)
            );
        }
        game.check_religious_victory();
        if expected < 4 {
            assert_eq!(game.winner, None);
        } else {
            assert_eq!(game.victory_type.as_deref(), Some("religious"));
            assert_eq!(game.winning_players(), vec![0, 3, 5, 6]);
        }
    };
    check(&mut game, 3);
    let mut one_city = game.clone();
    convert(&mut one_city, capital[7], second);
    check(&mut one_city, 4);

    // A single civilization must have a majority for one faith, even
    // when both religions were founded by members of the same team.
    let pos = game
        .map
        .tiles
        .iter()
        .find(|(pos, t)| {
            game.terrain_allows_founding(t)
                && t.owner_city.is_none()
                && !game.within_city_range(**pos)
        })
        .map(|(pos, _)| *pos)
        .unwrap();
    let extra = game.found_city_for(7, pos, None);
    convert(&mut game, capital[7], second);
    convert(&mut game, extra, first);
    check(&mut game, 3);
    convert(&mut game, extra, second);
    check(&mut game, 4);
}
