use super::*;

const LIMIT: u32 = 250;

fn plan_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    ai.play_for_points();
    ai
}

/// Three majors that have met and seen each other's capitals, in a lobby only
/// the count can end.
fn table() -> Game {
    let mut game = Game::new_full(3, 40, 24, 7_923, LIMIT, 0, false);
    let rules = &mut game.victory_conditions;
    (rules.science, rules.culture, rules.religious) = (false, false, false);
    (rules.diplomatic, rules.domination, rules.score) = (false, false, true);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 1..3 {
        game.record_contact(0, pid);
        let capital = game.cities[&game.player_city_ids(pid)[0]].pos;
        game.players[0].explored.insert(capital);
    }
    game.turn = 60;
    game
}

fn tiles_to(game: &Game, rival: usize) -> i32 {
    let capital = |pid: usize| game.cities[&game.player_city_ids(pid)[0]].pos;
    game.wdist(capital(0), capital(rival))
}

#[test]
fn the_war_opens_after_the_peaceful_half_with_domination_off() {
    let mut game = table();
    let mut ai = plan_seat();
    game.turn = 104;
    ai.go_to_war_for_points(&game);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));

    game.turn = 105;
    ai.go_to_war_for_points(&game);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
    assert_eq!(
        ai.active_victory_target(&game),
        Some(VictoryTarget::Domination),
        "the lobby has Domination off and the war goes on"
    );
    ai.release_disabled_target(&game);
    ai.hand_over_a_stalled_conquest(&game, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));

    ai.plan = Some(ai.assess(&game, 0));
    assert_eq!(ai.plan_report().unwrap().victory_target, Some("score"));
}

#[test]
fn a_seat_that_only_aims_at_score_plays_none_of_it() {
    let mut game = table();
    game.turn = LIMIT - 5;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    ai.go_to_war_for_points(&game);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
    assert_eq!(ai.points_sprint_left(&game), None);
    assert!((1..3).all(|rival| !ai.is_kept_as_prey(&game, 0, rival)));

    // Nor does the plan act on a seat told to win some other way.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.play_for_points();
    ai.go_to_war_for_points(&game);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    assert_eq!(ai.points_sprint_left(&game), None);
}

/// Any other open victory ends the game before the war is paid back.
#[test]
fn the_plan_waits_for_a_game_only_the_count_can_end() {
    type Open = fn(&mut Game) -> &mut bool;
    let others: [Open; 5] = [
        |game| &mut game.victory_conditions.science,
        |game| &mut game.victory_conditions.culture,
        |game| &mut game.victory_conditions.religious,
        |game| &mut game.victory_conditions.diplomatic,
        |game| &mut game.victory_conditions.domination,
    ];
    for open in others {
        let mut game = table();
        *open(&mut game) = true;
        game.turn = LIMIT - 5;
        let mut ai = plan_seat();
        ai.go_to_war_for_points(&game);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
        assert_eq!(ai.points_sprint_left(&game), None);
        assert!((1..3).all(|rival| !ai.is_kept_as_prey(&game, 0, rival)));
    }
}

/// At turn 80 of 250 the seat turns to the first of its victories that is open,
/// and stays with Score where none of them is.
#[test]
fn the_points_turn_on_an_open_victory() {
    let cases: [(&[&str], Option<VictoryTarget>); 5] = [
        (&["science", "diplomatic"], Some(VictoryTarget::Science)),
        (&["culture", "diplomatic"], Some(VictoryTarget::Diplomacy)),
        (&["culture"], Some(VictoryTarget::Culture)),
        (&["religious", "domination"], None),
        (&[], None),
    ];
    for (open, victory) in cases {
        let mut game = table();
        let rules = &mut game.victory_conditions;
        rules.science = open.contains(&"science");
        rules.culture = open.contains(&"culture");
        rules.religious = open.contains(&"religious");
        rules.diplomatic = open.contains(&"diplomatic");
        rules.domination = open.contains(&"domination");
        let mut ai = plan_seat();
        game.turn = 79;
        ai.turn_to_a_victory(&game, 0);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
        game.turn = 80;
        ai.turn_to_a_victory(&game, 0);
        assert_eq!(ai.victory_target, victory.or(Some(VictoryTarget::Score)));

        let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
        ai.turn_to_a_victory(&game, 0);
        assert_eq!(
            ai.victory_target,
            Some(VictoryTarget::Score),
            "not its plan"
        );
    }
}

#[test]
fn one_neighbour_is_kept_as_prey_and_the_other_may_be_a_friend() {
    let mut game = table();
    let ai = plan_seat();
    let near = if tiles_to(&game, 1) <= tiles_to(&game, 2) {
        1
    } else {
        2
    };
    let far = 3 - near;
    for pid in 0..3 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    assert!(ai.is_kept_as_prey(&game, 0, near));
    assert!(ai.campaign_bars_pact(&game, 0, near));
    assert!(!ai.campaign_bars_pact(&game, 0, far));

    // An army there makes the other the better prey, if it is not far off.
    let home = game.cities[&game.player_city_ids(near)[0]].pos;
    for _ in 0..6 {
        game.spawn_test_unit("warrior", near, home);
    }
    let gap = f64::from(tiles_to(&game, far) - tiles_to(&game, near));
    let expected = if gap < PREY_POWER_TILES * PREY_POWER_CAP {
        far
    } else {
        near
    };
    assert_eq!(ai.points_prey(&game, 0), Some(expected));
}

#[test]
fn nobody_unmet_is_prey() {
    let mut game = table();
    game.players[0].met.clear();
    assert_eq!(plan_seat().points_prey(&game, 0), None);
}

#[test]
fn the_sprint_opens_twenty_online_turns_before_the_count() {
    let mut game = table();
    let ai = plan_seat();
    let window = game.standard_duration(TALLY_SPRINT_STANDARD_TURNS);
    game.turn = LIMIT - window - 1;
    assert_eq!(ai.points_sprint_left(&game), None);
    game.turn = LIMIT - window;
    assert_eq!(ai.points_sprint_left(&game), Some(window + 1));
    game.turn = LIMIT;
    assert_eq!(ai.points_sprint_left(&game), Some(1));
}

/// The project a late city was on gives way to something the count pays for.
#[test]
fn a_late_city_drops_its_project_for_points() {
    let mut game = table();
    let city = game.player_city_ids(0)[0];
    for tech in [
        "pottery",
        "writing",
        "bronze_working",
        "masonry",
        "currency",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.cities.get_mut(&city).unwrap().pop = 7;
    let project = Item::Project {
        project: Name::new("bread_and_circuses"),
    };
    let queue = |game: &mut Game| {
        let home = game.cities.get_mut(&city).unwrap();
        home.queue.clear();
        home.queue.push(project.clone());
    };
    game.turn = LIMIT - 20;
    for (ai, keeps) in [
        (AdvancedAi::targeting(VictoryTarget::Score), true),
        (plan_seat(), false),
    ] {
        queue(&mut game);
        let plan = ai.assess(&game, 0);
        ai.claim_score_sprint_queues(&mut game, 0, &plan);
        assert_eq!(game.cities[&city].queue.first() == Some(&project), keeps);
    }
}
