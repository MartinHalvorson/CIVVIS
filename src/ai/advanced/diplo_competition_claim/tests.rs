use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

fn project(name: &str) -> Item {
    Item::Project {
        project: Name::new(name),
    }
}

fn competition(game: &Game, kind: &str, left: u32) -> HostCompetition {
    HostCompetition {
        kind: kind.to_string(),
        ends: game.turn + left,
        ours: 0.0,
        leader: 60.0,
        rival: None,
    }
}

/// The wonder claim's own empire with the seat a member of a World Games
/// that has `left` turns to run (a thousand where the fixture's one-citizen
/// cities must be able to finish a project).
fn games_board(left: u32) -> Game {
    let (mut game, _) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let games = competition(&game, "EMERGENCY_WORLD_GAMES", left);
    game.replace_host_competitions(vec![games]);
    game
}

fn offers(seat: &AdvancedAi, game: &Game, plan: &StrategicPlan) -> Vec<(u32, Item, f64)> {
    game.player_city_ids(0)
        .into_iter()
        .filter_map(|cid| {
            seat.diplo_competition_item(game, 0, cid, plan)
                .map(|(item, points, _)| (cid, item, points))
        })
        .collect()
}

fn holders(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            game.cities[cid]
                .queue
                .first()
                .is_some_and(competition_project)
        })
        .collect()
}

/// One city is lent to the competition, the claim holds while the
/// competition runs, and it is made once.
#[test]
fn a_diplomatic_seat_claims_the_competitions_project_in_one_city() {
    let game = games_board(1_000);
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    assert!(offers(&seat, &game, &plan).is_empty(), "off: nothing");
    let mut untouched = game.clone();
    seat.claim_diplo_competition(&mut untouched, 0, &plan);
    assert!(holders(&untouched).is_empty(), "off: no claim");

    seat.enable_diplo_seat_claims_the_competition();
    let offered = offers(&seat, &game, &plan);
    assert!(
        !offered.is_empty(),
        "fixture: some city can train athletes in time"
    );
    for (_, item, points) in &offered {
        assert_eq!(item, &project("train_athletes"));
        assert_eq!(*points, 1.0, "the World Games pay one point");
    }

    let mut claimed = game.clone();
    seat.claim_diplo_competition(&mut claimed, 0, &plan);
    let lent = holders(&claimed);
    assert_eq!(lent.len(), 1, "one city is lent to the competition");
    let athletes = project("train_athletes");
    assert!(seat.diplo_competition_holds(&claimed, 0, lent[0], &plan, &athletes));

    // One lane: with the project at a head, nothing more is claimed.
    let before = claimed.clone();
    seat.claim_diplo_competition(&mut claimed, 0, &plan);
    for cid in claimed.player_city_ids(0) {
        assert_eq!(
            claimed.cities[&cid].queue.first(),
            before.cities[&cid].queue.first()
        );
    }

    // The competition over, the project is no longer held.
    claimed.replace_host_competitions(Vec::new());
    assert!(!seat.diplo_competition_holds(&claimed, 0, lent[0], &plan, &athletes));
}

/// Another target, a lost lane and a threatened city claim nothing; a
/// competition too close to its end offers nothing.
#[test]
fn only_an_unthreatened_diplomatic_seat_with_time_left_claims() {
    let game = games_board(1_000);
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_claims_the_competition();
    let offered = offers(&seat, &game, &plan);
    assert!(!offered.is_empty(), "fixture");

    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_diplo_seat_claims_the_competition();
    assert!(offers(&culture, &game, &plan).is_empty(), "a Culture seat");
    let mut lost = seat.clone();
    lost.lane_lost = true;
    assert!(offers(&lost, &game, &plan).is_empty(), "a lost lane");

    let city = offered[0].0;
    let threatened = StrategicPlan {
        threatened_city: Some(city),
        ..plan.clone()
    };
    assert!(
        seat.diplo_competition_item(&game, 0, city, &threatened)
            .is_none(),
        "a threatened city is not lent"
    );
    assert!(
        !seat.diplo_competition_holds(&game, 0, city, &threatened, &project("train_athletes")),
        "nor held"
    );

    // No turns left to finish a project in: nothing is offered or claimed.
    let mut ending = games_board(0);
    assert!(offers(&seat, &ending, &plan).is_empty());
    seat.claim_diplo_competition(&mut ending, 0, &plan);
    assert!(holders(&ending).is_empty());
}

/// An Aid Request pays two points and the World Games one: with both
/// running the city is lent to Send Aid.
#[test]
fn the_aid_request_outranks_the_world_games() {
    let mut game = games_board(1_000);
    let aid = competition(&game, "EMERGENCY_SEND_AID", 1_000);
    let games = competition(&game, "EMERGENCY_WORLD_GAMES", 1_000);
    game.replace_host_competitions(vec![aid, games]);
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_claims_the_competition();
    let offered = offers(&seat, &game, &plan);
    assert!(!offered.is_empty(), "fixture");
    for (_, item, points) in &offered {
        assert_eq!(item, &project("send_aid"));
        assert_eq!(*points, 2.0);
    }
    seat.claim_diplo_competition(&mut game, 0, &plan);
    let lent = holders(&game);
    assert_eq!(lent.len(), 1);
    assert_eq!(
        game.cities[&lent[0]].queue.first(),
        Some(&project("send_aid"))
    );
}

#[test]
fn a_city_can_only_enter_a_competition_with_an_offered_project() {
    let mut base = games_board(1_000);
    let aid = competition(&base, "EMERGENCY_SEND_AID", 1_000);
    let games = competition(&base, "EMERGENCY_WORLD_GAMES", 1_000);
    base.replace_host_competitions(vec![aid, games]);
    let plan = wonder_plan(GrandStrategy::Diplomacy, base.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_claims_the_competition();
    let cid = offers(&seat, &base, &plan)[0].0;
    let mut game = base.clone();
    let aid = project("send_aid");
    let games = project("train_athletes");
    std::sync::Arc::make_mut(&mut game.blocked_production)
        .entry(cid)
        .or_default()
        .insert(Game::production_block_key(&aid));
    let items = game.producible_items(0, cid);
    assert!(!items.contains(&aid) && items.contains(&games));
    let pick = |g: &Game| seat.diplo_competition_item(g, 0, cid, &plan).map(|v| v.0);
    assert_eq!(pick(&game), Some(games));
    let mut closed = game.clone();
    std::sync::Arc::make_mut(&mut closed.host_buildable).insert(cid, Default::default());
    assert!(pick(&closed).is_none());
}

/// Only the three Production-for-score projects: a decommissioning (our own
/// power plant, for the Climate Accords) and an ordinary build are not the
/// claim's.
#[test]
fn only_the_three_score_projects_are_claimed() {
    for name in ["send_aid", "train_athletes", "train_astronauts"] {
        assert!(competition_project(&project(name)), "{name}");
    }
    for name in [
        "decommission_coal_power_plant",
        "decommission_oil_power_plant",
        "decommission_nuclear_power_plant",
        "carbon_recapture",
    ] {
        assert!(!competition_project(&project(name)), "{name}");
    }
    assert!(!competition_project(&Item::Building {
        building: crate::name!("granary"),
    }));
}

/// `racer-seat-claims-the-competition`: a World Games of `left` turns with
/// our score and the leader's (the leader counting us).
fn racer_board(left: u32, ours: f64, leader: f64) -> Game {
    let mut game = games_board(left);
    let mut games = competition(&game, "EMERGENCY_WORLD_GAMES", left);
    games.ours = ours;
    games.leader = leader;
    game.replace_host_competitions(vec![games]);
    game
}

/// A Science seat racing the Congress: nothing from the Diplomatic seat's
/// gene; with its own, the same one-city claim while it trails, also with
/// its lane lost; nothing once the game's Diplomatic victory is off.
#[test]
fn a_racer_seat_claims_the_competition_it_trails() {
    let game = racer_board(1_000, 0.0, 60.0);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_diplo_seat_claims_the_competition();
    assert!(
        offers(&seat, &game, &plan).is_empty(),
        "the Diplomatic seat's gene alone does not act for a Science seat"
    );
    let mut untouched = game.clone();
    seat.claim_diplo_competition(&mut untouched, 0, &plan);
    assert!(holders(&untouched).is_empty());

    seat.enable_racer_seat_claims_the_competition();
    let offered = offers(&seat, &game, &plan);
    assert!(
        !offered.is_empty(),
        "fixture: some city can train athletes in time"
    );
    for (_, item, points) in &offered {
        assert_eq!(item, &project("train_athletes"));
        assert_eq!(*points, 1.0);
    }
    let mut claimed = game.clone();
    seat.claim_diplo_competition(&mut claimed, 0, &plan);
    let lent = holders(&claimed);
    assert_eq!(lent.len(), 1, "one city is lent to the competition");
    assert!(seat.diplo_competition_holds(&claimed, 0, lent[0], &plan, &project("train_athletes")));

    let mut lost = seat.clone();
    lost.lane_lost = true;
    assert!(
        !offers(&lost, &game, &plan).is_empty(),
        "a lost race still takes the points"
    );

    for target in [VictoryTarget::Culture, VictoryTarget::Religion] {
        let mut other = AdvancedAi::targeting(target);
        other.enable_racer_seat_claims_the_competition();
        assert!(!offers(&other, &game, &plan).is_empty(), "{target:?}");
    }
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_racer_seat_claims_the_competition();
    assert!(
        offers(&domination, &game, &plan).is_empty(),
        "not a Domination seat"
    );

    let mut off = game.clone();
    off.victory_conditions =
        crate::game::VictoryConditions::parse("science,culture,religious,domination,score")
            .unwrap();
    assert!(
        offers(&seat, &off, &plan).is_empty(),
        "the Diplomatic victory is off"
    );
    seat.claim_diplo_competition(&mut off, 0, &plan);
    assert!(holders(&off).is_empty());
}

/// The racer keeps its Production when first place is ours or out of reach:
/// leading offers nothing, an empty board is taken, and
/// a lead the turns left cannot close is left alone. The Diplomatic seat's
/// claim is unchanged by any of it.
#[test]
fn a_racer_seat_leaves_a_won_or_lost_competition() {
    let plan = wonder_plan(GrandStrategy::Science, 0);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_racer_seat_claims_the_competition();
    let mut diplomat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplomat.enable_diplo_seat_claims_the_competition();

    let leading = racer_board(1_000, 100.0, 100.0);
    assert!(
        offers(&seat, &leading, &plan).is_empty(),
        "at the top: nothing"
    );
    let mut kept = leading.clone();
    seat.claim_diplo_competition(&mut kept, 0, &plan);
    assert!(holders(&kept).is_empty());
    assert!(
        !offers(&diplomat, &leading, &plan).is_empty(),
        "the Diplomatic seat still claims"
    );

    let empty = racer_board(1_000, 0.0, 0.0);
    assert!(
        !offers(&seat, &empty, &plan).is_empty(),
        "nobody has scored: taken"
    );

    // A leader fifteen hundred projects ahead with a thousand turns left (a
    // project takes at least a turn).
    let far = racer_board(1_000, 0.0, 50.0 * 1_500.0);
    assert!(
        offers(&seat, &far, &plan).is_empty(),
        "out of reach: nothing"
    );
    assert!(
        !offers(&diplomat, &far, &plan).is_empty(),
        "the Diplomatic seat still claims"
    );
}

/// The reach rule by itself: the projects that pass the leader, at the
/// city's turns each, must fit in the turns left.
#[test]
fn the_racer_reach_counts_the_projects_to_first_place() {
    let board = |ours: f64, leader: f64, rival: Option<f64>| HostCompetition {
        kind: "EMERGENCY_WORLD_GAMES".to_string(),
        ends: 20,
        ours,
        leader,
        rival,
    };
    // A city of its own, in a seat whose cities finish `together` projects.
    let open = |board: &HostCompetition, per_project, turns_each, left, together: f64| {
        AdvancedAi::racer_competition_open(board, per_project, turns_each, left, 1.0, || together)
    };
    // 100 behind at 50 a project: three projects pass the leader.
    let behind = board(0.0, 100.0, Some(100.0));
    assert!(open(&behind, 50.0, 3.0, 9.0, 0.0));
    assert!(!open(&behind, 50.0, 3.0, 8.0, 2.0));
    // Two cities that finish three between them share it.
    assert!(open(&behind, 50.0, 3.0, 8.0, 3.0));
    // Alone at the top, by our own score or with the others' unknown.
    assert!(!open(
        &board(100.0, 100.0, Some(50.0)),
        50.0,
        1.0,
        20.0,
        9.0
    ));
    assert!(!open(&board(100.0, 100.0, None), 50.0, 1.0, 20.0, 9.0));
    // A rival level with us is one project from passed.
    let level = board(100.0, 100.0, Some(100.0));
    assert!(open(&level, 50.0, 2.0, 2.0, 0.0));
    assert!(!open(&level, 50.0, 2.0, 1.0, 0.0));
    // Nobody has scored.
    assert!(open(&board(0.0, 0.0, Some(0.0)), 50.0, 1.0, 20.0, 0.0));
    assert!(open(&board(0.0, 0.0, None), 50.0, 1.0, 20.0, 0.0));
    // A negative Aid Request score (pollution) behind a zero leader.
    let polluter = board(-420.0, 0.0, Some(0.0));
    assert!(open(&polluter, 200.0, 2.0, 6.0, 0.0));
    assert!(!open(&polluter, 200.0, 2.0, 5.0, 0.0));
    // Seven projects for one point is more than the cities share, whatever
    // they finish; one city that does it alone still may.
    let far = board(0.0, 300.0, Some(300.0));
    assert!(!open(&far, 50.0, 3.0, 20.0, 99.0));
    assert!(open(&far, 50.0, 2.0, 20.0, 0.0));
    // No score per project, or a city that cannot finish one.
    assert!(!open(&behind, 0.0, 1.0, 20.0, 9.0));
    assert!(!open(&behind, 50.0, f64::INFINITY, 20.0, 9.0));
}

/// A tie with a rival is claimed; a lead over the best rival is not.
#[test]
fn a_racer_seat_claims_a_tied_competition() {
    let tied = |rival: f64| {
        let mut game = games_board(1_000);
        let mut games = competition(&game, "EMERGENCY_WORLD_GAMES", 1_000);
        games.ours = 200.0;
        games.leader = 200.0;
        games.rival = Some(rival);
        game.replace_host_competitions(vec![games]);
        game
    };
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_racer_seat_claims_the_competition();
    for (rival, claims) in [(200.0, 1), (150.0, 0)] {
        let mut game = tied(rival);
        let plan = wonder_plan(GrandStrategy::Religion, game.turn);
        seat.claim_diplo_competition(&mut game, 0, &plan);
        assert_eq!(holders(&game).len(), claims, "best rival at {rival}");
    }
}

/// With a project in production a second city is lent only while the first
/// finishes too few to take first place, and never past the cities needed.
#[test]
fn a_racer_seat_shares_the_projects_one_city_cannot_finish() {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_racer_seat_claims_the_competition();
    let athletes = project("train_athletes");
    let start = racer_board(1_000, 0.0, 0.0);
    let plan = wonder_plan(GrandStrategy::Religion, start.turn);
    let able: Vec<u32> = start
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| start.can_produce(0, *cid, &athletes))
        .collect();
    assert!(able.len() >= 2, "fixture: two cities can train athletes");
    let turns = |cid: u32| AdvancedAi::project_turns(&start, 0, cid, &athletes);
    // Time for every city to finish at least one project.
    let left = able.iter().map(|cid| turns(*cid)).fold(0.0, f64::max);
    let finishes = |cid: u32| finished_in(left, turns(cid));
    let left = left as u32;

    let claims = |behind: f64| {
        let mut game = racer_board(left, 0.0, behind);
        let mut lent = Vec::new();
        for _ in 0..4 {
            seat.claim_diplo_competition(&mut game, 0, &plan);
            lent.push(holders(&game).len());
        }
        lent
    };
    // One project takes it: one city, however often it is asked.
    assert_eq!(claims(0.0), [1, 1, 1, 1]);
    // One more than that city finishes: a second on the next turn, no third.
    let mut lone = racer_board(left, 0.0, 0.0);
    seat.claim_diplo_competition(&mut lone, 0, &plan);
    let first = finishes(holders(&lone)[0]);
    assert!(first < SHARED_PROJECTS_A_POINT, "fixture: it needs help");
    assert_eq!(claims(50.0 * first), [1, 2, 2, 2]);
    // One more than all our cities finish: nothing is started.
    let together: f64 = able.iter().map(|cid| finishes(*cid)).sum();
    assert_eq!(claims(50.0 * together), [0, 0, 0, 0]);
}

#[test]
fn competition_claim_spares_held_spaceport_and_keeps_frozen_parity() {
    let mut game = games_board(1_000);
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_claims_the_competition();
    seat.enable_launch_pad_holds_its_queue();

    let mut probe = game.clone();
    seat.claim_diplo_competition(&mut probe, 0, &plan);
    let first = holders(&probe)[0];

    game.players[0].techs.extend(
        game.rules.tech_ancestors["rocketry"]
            .iter()
            .map(|tech| Name::new(tech)),
    );
    game.players[0].techs.insert(crate::name!("rocketry"));
    let center = game.cities[&first].pos;
    let flat_pos = game
        .wdisk(center, 1)
        .into_iter()
        .find(|pos| {
            *pos != center
                && game
                    .map
                    .tiles
                    .get(pos)
                    .is_some_and(|tile| tile.owner_city == Some(first))
        })
        .expect("fixture: owned tile beside first city");
    {
        let tile = game.map.tiles.get_mut(&flat_pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
    }
    game.board_written();
    let pad_pos = *game
        .district_sites(first, crate::name!("spaceport"))
        .first()
        .expect("fixture: legal flat Spaceport site");
    let pad = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_pos,
    };
    game.apply(
        0,
        &Action::Produce {
            city: first,
            item: pad.clone(),
        },
    )
    .expect("fixture: start Spaceport in first city");
    assert!(
        seat.launch_pad_holds_city(&game, 0, first),
        "fixture: launch-pad-holds-its-queue holds the Spaceport city"
    );

    let mut live = game.clone();
    seat.claim_diplo_competition(&mut live, 0, &plan);
    assert_eq!(
        live.cities[&first].queue.first(),
        Some(&pad),
        "live planning seat spares the held Spaceport instead of bouncing"
    );
    let lent = holders(&live);
    assert_eq!(lent.len(), 1, "another city takes the competition claim");
    assert_ne!(lent[0], first);

    let mut frozen_g = game.clone();
    let mut frozen = seat.clone();
    frozen.set_rival_rules_frozen();
    frozen.claim_diplo_competition(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&first].queue.first(),
        Some(&project("train_athletes")),
        "frozen rival keeps pre-fix competition-claim parity"
    );
}

#[test]
fn competition_claim_spares_held_factory_and_keeps_frozen_parity() {
    let mut game = games_board(1_000);
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_claims_the_competition();
    seat.enable_industrial_zone_claims_the_factory();

    let mut probe = game.clone();
    seat.claim_diplo_competition(&mut probe, 0, &plan);
    let first = holders(&probe)[0];

    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    let center = game.cities[&first].pos;
    let iz_pos =
        game.wdisk(center, 1)
            .into_iter()
            .find(|pos| {
                *pos != center
                    && game.map.tiles.get(pos).is_some_and(|tile| {
                        tile.owner_city == Some(first) && tile.district.is_none()
                    })
            })
            .expect("fixture: owned tile beside first city");
    game.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
    game.cities
        .get_mut(&first)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_pos);
    game.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("workshop"));
    let factory = Item::Building {
        building: crate::name!("factory"),
    };
    game.cities.get_mut(&first).unwrap().queue = vec![factory.clone()];
    game.board_written();
    assert!(
        seat.factory_claim_holds(&game, 0, first, &plan, &factory),
        "fixture: factory-claim holds the Factory head"
    );

    let mut live = game.clone();
    seat.claim_diplo_competition(&mut live, 0, &plan);
    assert_eq!(
        live.cities[&first].queue.first(),
        Some(&factory),
        "live planning seat spares the held Factory/Power Plant instead of bouncing"
    );
    let lent = holders(&live);
    assert_eq!(lent.len(), 1, "another city takes the competition claim");
    assert_ne!(lent[0], first);

    let mut frozen_g = game.clone();
    let mut frozen = seat.clone();
    frozen.set_rival_rules_frozen();
    frozen.claim_diplo_competition(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&first].queue.first(),
        Some(&project("train_athletes")),
        "frozen rival keeps pre-fix competition-claim parity"
    );
}

#[test]
fn competition_claim_stands_down_during_recovery_and_keeps_frozen_parity() {
    let game = games_board(1_000);
    let recovery = wonder_plan(GrandStrategy::Recovery, game.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_racer_seat_claims_the_competition();

    let mut live = game.clone();
    seat.claim_diplo_competition(&mut live, 0, &recovery);
    assert!(
        holders(&live).is_empty(),
        "live planning seat must not claim World Games during Recovery"
    );
    let cid = game.player_city_ids(0)[0];
    assert!(
        !seat.diplo_competition_holds(&game, 0, cid, &recovery, &project("train_athletes")),
        "live planning seat releases held competition project on entering Recovery"
    );

    let mut frozen_g = game.clone();
    let mut frozen = seat.clone();
    frozen.set_rival_rules_frozen();
    frozen.claim_diplo_competition(&mut frozen_g, 0, &recovery);
    assert_eq!(
        holders(&frozen_g).len(),
        1,
        "frozen rival retains pre-fix Recovery competition claim parity"
    );
}

#[test]
fn adaptive_seat_and_multi_city_diplomat_evaluate_aid_request_expected_value() {
    // 1. Adaptive seat (victory_target == None) with racer-seat-claims-the-competition
    // claims a winnable Aid Request (+2 DVP).
    let mut adaptive = AdvancedAi::new();
    adaptive.enable_racer_seat_claims_the_competition();
    let mut aid_board = games_board(1_000);
    let mut aid = competition(&aid_board, "EMERGENCY_SEND_AID", 1_000);
    aid.ours = 0.0;
    aid.leader = 200.0;
    aid.rival = Some(200.0);
    aid_board.replace_host_competitions(vec![aid]);
    let plan = wonder_plan(GrandStrategy::Science, aid_board.turn);
    adaptive.claim_diplo_competition(&mut aid_board, 0, &plan);
    assert_eq!(holders(&aid_board).len(), 1);
    assert_eq!(
        aid_board.cities[&holders(&aid_board)[0]].queue.first(),
        Some(&project("send_aid"))
    );

    // 2. Assigned Diplomacy seat lends a second city when 1 city cannot overtake
    // the Aid Request leader in time, and skips an impossible observed deficit.
    let send_aid = project("send_aid");
    let mut start = games_board(1_000);
    let init_aid = competition(&start, "EMERGENCY_SEND_AID", 1_000);
    start.replace_host_competitions(vec![init_aid]);
    let able: Vec<u32> = start
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| start.can_produce(0, *cid, &send_aid))
        .collect();
    assert!(able.len() >= 2);
    let left = able
        .iter()
        .map(|cid| AdvancedAi::project_turns(&start, 0, *cid, &send_aid))
        .fold(0.0, f64::max) as u32;

    let mut diplomat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    diplomat.enable_diplo_seat_claims_the_competition();
    let diplo_plan = wonder_plan(GrandStrategy::Diplomacy, start.turn);

    let mut probe = games_board(left);
    let mut one_aid = competition(&probe, "EMERGENCY_SEND_AID", left);
    one_aid.ours = 0.0;
    one_aid.leader = 0.0;
    one_aid.rival = Some(0.0);
    probe.replace_host_competitions(vec![one_aid]);
    diplomat.claim_diplo_competition(&mut probe, 0, &diplo_plan);
    let first_finishes = finished_in(
        left as f64,
        AdvancedAi::project_turns(&probe, 0, holders(&probe)[0], &send_aid),
    );

    let mut shared = games_board(left);
    let mut two_aid = competition(&shared, "EMERGENCY_SEND_AID", left);
    two_aid.ours = 0.0;
    two_aid.leader = 200.0 * first_finishes;
    two_aid.rival = Some(200.0 * first_finishes);
    shared.replace_host_competitions(vec![two_aid]);
    diplomat.claim_diplo_competition(&mut shared, 0, &diplo_plan);
    assert_eq!(holders(&shared).len(), 1);
    diplomat.claim_diplo_competition(&mut shared, 0, &diplo_plan);
    assert_eq!(
        holders(&shared).len(),
        2,
        "assigned Diplomacy seat lends a second city when 1 city cannot overtake Aid Request leader"
    );

    let mut impossible = games_board(left);
    let mut unwinnable = competition(&impossible, "EMERGENCY_SEND_AID", left);
    unwinnable.ours = 0.0;
    unwinnable.leader = 200.0 * 500.0;
    unwinnable.rival = Some(200.0 * 500.0);
    impossible.replace_host_competitions(vec![unwinnable]);
    diplomat.claim_diplo_competition(&mut impossible, 0, &diplo_plan);
    assert!(
        holders(&impossible).is_empty(),
        "assigned Diplomacy seat skips observed mathematically unwinnable competition deficit"
    );
}
