use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

fn project(name: &str) -> Item {
    Item::Project {
        project: Name::new(name),
    }
}

fn competition(game: &Game, kind: &str, left: u32) -> crate::game::HostCompetition {
    crate::game::HostCompetition {
        kind: kind.to_string(),
        ends: game.turn + left,
        ours: 0.0,
        leader: 60.0,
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
#[cfg(any())]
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
#[cfg(any())]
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
#[cfg(any())]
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

/// Only the three Production-for-score projects: a decommissioning (our own
/// power plant, for the Climate Accords) and an ordinary build are not the
/// claim's.
#[cfg(any())]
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
#[cfg(any())]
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
/// leading (or tied at the top) offers nothing, an empty board is taken, and
/// a lead the turns left cannot close is left alone. The Diplomatic seat's
/// claim is unchanged by any of it.
#[cfg(any())]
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
#[cfg(any())]
fn the_racer_reach_counts_the_projects_to_first_place() {
    let board = |ours: f64, leader: f64| crate::game::HostCompetition {
        kind: "EMERGENCY_WORLD_GAMES".to_string(),
        ends: 20,
        ours,
        leader,
    };
    // 100 behind at 50 a project: three projects pass the leader.
    assert!(AdvancedAi::racer_competition_open(
        &board(0.0, 100.0),
        50.0,
        3.0,
        9.0
    ));
    assert!(!AdvancedAi::racer_competition_open(
        &board(0.0, 100.0),
        50.0,
        3.0,
        8.0
    ));
    // Level at the top is not behind; nobody scoring is.
    assert!(!AdvancedAi::racer_competition_open(
        &board(100.0, 100.0),
        50.0,
        1.0,
        20.0
    ));
    assert!(AdvancedAi::racer_competition_open(
        &board(0.0, 0.0),
        50.0,
        1.0,
        20.0
    ));
    // A negative Aid Request score (pollution) behind a zero leader.
    assert!(AdvancedAi::racer_competition_open(
        &board(-420.0, 0.0),
        200.0,
        2.0,
        6.0
    ));
    assert!(!AdvancedAi::racer_competition_open(
        &board(-420.0, 0.0),
        200.0,
        2.0,
        5.0
    ));
    // No score per project, or a city that cannot finish one.
    assert!(!AdvancedAi::racer_competition_open(
        &board(0.0, 60.0),
        0.0,
        1.0,
        20.0
    ));
    assert!(!AdvancedAi::racer_competition_open(
        &board(0.0, 60.0),
        50.0,
        f64::INFINITY,
        20.0
    ));
}

/// `handed-lane-keeps-the-competition`: a racer seat that
/// `diplomatic-lead-takes-the-lane` handed the Diplomatic lane keeps the
/// racer's claim under the racer's rule (a competition it trails, not one at
/// whose top it stands). Without the gene, without the racer's gene, or for
/// an assigned Diplomatic seat that was never handed the lane: nothing.
#[cfg(any())]
fn a_handed_seat_keeps_the_racers_claim() {
    let trailing = racer_board(1_000, 0.0, 60.0);
    let leading = racer_board(1_000, 100.0, 100.0);
    let plan = wonder_plan(GrandStrategy::Diplomacy, trailing.turn);
    let mut racer = AdvancedAi::targeting(VictoryTarget::Science);
    racer.enable_racer_seat_claims_the_competition();
    assert!(
        !offers(&racer, &trailing, &plan).is_empty(),
        "fixture: the racer claims before the handover"
    );
    racer.took_the_diplomatic_lane = true;
    racer.retarget(VictoryTarget::Diplomacy);
    assert!(
        offers(&racer, &trailing, &plan).is_empty(),
        "off: the handover ends the claim"
    );

    let mut seat = racer.clone();
    seat.enable_handed_lane_keeps_the_competition();
    let offered = offers(&seat, &trailing, &plan);
    assert!(!offered.is_empty(), "the handed seat keeps the claim");
    for (_, item, points) in &offered {
        assert_eq!(item, &project("train_athletes"));
        assert_eq!(*points, 1.0);
    }
    let mut claimed = trailing.clone();
    seat.claim_diplo_competition(&mut claimed, 0, &plan);
    let lent = holders(&claimed);
    assert_eq!(lent.len(), 1, "one city is lent to the competition");
    assert!(seat.diplo_competition_holds(&claimed, 0, lent[0], &plan, &project("train_athletes")));
    assert!(
        offers(&seat, &leading, &plan).is_empty(),
        "the racer's rule: not a competition it stands at the top of"
    );

    let mut no_racer = seat.clone();
    no_racer.disable_racer_seat_claims_the_competition();
    assert!(
        offers(&no_racer, &trailing, &plan).is_empty(),
        "nothing to keep without the racer's claim"
    );
    let mut assigned = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    assigned.enable_racer_seat_claims_the_competition();
    assigned.enable_handed_lane_keeps_the_competition();
    assert!(
        offers(&assigned, &trailing, &plan).is_empty(),
        "an assigned Diplomatic seat was never handed the lane"
    );
    let mut off = trailing.clone();
    off.victory_conditions =
        crate::game::VictoryConditions::parse("science,culture,religious,domination,score")
            .unwrap();
    assert!(
        offers(&seat, &off, &plan).is_empty(),
        "the Diplomatic victory is off"
    );
}

/// With the Diplomatic seat's own gene on as well, a handed seat claims
/// every competition, as an assigned one does.
#[cfg(any())]
fn the_diplomatic_seats_gene_still_takes_every_competition() {
    let leading = racer_board(1_000, 100.0, 100.0);
    let plan = wonder_plan(GrandStrategy::Diplomacy, leading.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_racer_seat_claims_the_competition();
    seat.enable_handed_lane_keeps_the_competition();
    seat.took_the_diplomatic_lane = true;
    seat.retarget(VictoryTarget::Diplomacy);
    assert!(offers(&seat, &leading, &plan).is_empty());
    seat.enable_diplo_seat_claims_the_competition();
    assert!(!offers(&seat, &leading, &plan).is_empty());
}
