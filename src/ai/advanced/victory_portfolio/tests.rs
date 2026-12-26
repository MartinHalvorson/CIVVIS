use super::*;
use crate::game::GameOptions;
use std::sync::Arc;

fn world() -> Game {
    seated(3, 40, 28)
}

/// The table the fitted clocks were recorded at: six majors at Online speed.
fn table() -> Game {
    let size = crate::setup::MapSize::for_players(6);
    seated(6, size.width, size.height)
}

/// An Online game in which every major has founded its capital and met
/// every other.
fn seated(players: usize, width: i32, height: i32) -> Game {
    founded(Game::new_with(GameOptions {
        speed: "online".into(),
        ..GameOptions::new(players, width, height, 914_356_900, 250, 0)
    }))
}

fn founded(mut g: Game) -> Game {
    let players = g.players.iter().filter(|p| p.is_major()).count();
    for pid in 0..players {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
        for other in 0..players {
            g.record_contact(pid, other);
        }
    }
    g.current = 0;
    g
}

fn plan(strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

fn expedition(g: &mut Game, pid: usize, distance: f64) {
    g.players[pid].science_projects.extend(
        [
            "launch_earth_satellite",
            "launch_moon_landing",
            "launch_mars_colony",
            "exoplanet_expedition",
        ]
        .into_iter()
        .map(str::to_string),
    );
    g.players[pid].exoplanet_distance = distance;
}

fn forecast(g: &Game, target: VictoryTarget) -> VictoryEstimate {
    AdvancedAi::victory_forecasts(g, 0)
        .into_iter()
        .find(|forecast| forecast.target == target)
        .unwrap()
}

fn published(g: &Game, target: VictoryTarget) -> VictoryEstimate {
    AdvancedAi::victory_clocks(g, 0)
        .into_iter()
        .find(|forecast| forecast.target == target)
        .unwrap()
}

/// A clock as the standings show it: held to the game's last turn
/// (`last_turn::hold`).
fn held(g: &Game, mut clock: VictoryEstimate) -> VictoryEstimate {
    last_turn::hold(g, 0, std::slice::from_mut(&mut clock));
    clock
}

/// A finish turn as the standings show it: the turn limit at the latest.
fn by_the_limit(g: &Game, turn: Option<f64>) -> Option<f64> {
    turn.map(|turn| turn.min(f64::from(g.max_turns)))
}

/// The forecaster's own clock with the economy still growing: what a road
/// publishes where no fitted clock stands in for it, as far as the last turn.
fn growing(g: &Game, target: VictoryTarget) -> VictoryEstimate {
    held(
        g,
        AdvancedAi::forecast_portfolio(g, 0, YieldGrowth::EXPECTED)
            .into_iter()
            .find(|forecast| forecast.target == target)
            .unwrap(),
    )
}

/// Everything researched, a pad standing, and the economy set by hand, so the
/// only clocks left are launch production and the flight.
fn ready_to_launch(turn: u32, science: f64) -> Game {
    launch_ready(world(), turn, science)
}

fn launch_ready(mut g: Game, turn: u32, science: f64) -> Game {
    g.turn = turn;
    g.players[0].techs = g.rules.techs.keys().cloned().collect();
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid].pos;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pos);
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        0,
        Yields {
            science,
            ..Yields::default()
        },
    );
    g
}

#[cfg(any())]
fn growth_is_a_shorter_clock_that_flat_income_leaves_alone() {
    assert_eq!(grown_turns(40.0, 12.0, 0.0, 100.0), 40.0);
    assert_eq!(grown_turns(0.0, 12.0, 1.25, 100.0), 0.0);
    let grown = grown_turns(40.0, 0.0, 1.25, 100.0);
    assert!(grown < 40.0 && grown > 30.0, "{grown}");
    assert!(
        grown_turns(40.0, 30.0, 1.25, 100.0) < grown,
        "a build begun later is paid for by a larger economy"
    );
}

#[cfg(any())]
fn growth_reads_the_same_at_every_game_speed() {
    let online = grown_turns(60.0, 10.0, 1.25, 100.0);
    let standard = grown_turns(120.0, 20.0, 1.25, 200.0);
    assert!(
        (standard - 2.0 * online).abs() < 1e-9,
        "{online} {standard}"
    );
}

#[cfg(any())]
fn a_young_empire_is_not_extrapolated_from_turn_one() {
    let mut g = world();
    g.turn = 1;
    assert_eq!(growth_origin(&g), 25.0);
    g.turn = 90;
    assert_eq!(growth_origin(&g), 90.0);
}

#[cfg(any())]
fn the_growing_science_clock_expects_growth_and_the_planner_does_not() {
    let g = ready_to_launch(100, 20.0);
    let planner = forecast(&g, VictoryTarget::Science);
    let shown = growing(&g, VictoryTarget::Science);
    let (planner_finish, shown_finish) = (planner.finish_turn.unwrap(), shown.finish_turn.unwrap());
    assert!(shown_finish < planner_finish);
    assert!(
        shown_finish
            > 100.0 + g.science_victory_points_needed(0) * YieldGrowth::EXPECTED.flight_unlaunched,
        "no amount of growth skips the flight"
    );
    assert_eq!(shown.bottleneck, planner.bottleneck);
    assert_eq!(shown.confidence, planner.confidence);
}

#[cfg(any())]
fn a_growing_flight_counts_the_lasers_still_to_come() {
    let mut g = world();
    g.turn = 180;
    expedition(&mut g, 0, 20.0);
    // Online's trip is 25 light-years, so 20 travelled leaves 5.
    assert_eq!(
        forecast(&g, VictoryTarget::Science).finish_turn,
        Some(185.0)
    );
    assert_eq!(
        growing(&g, VictoryTarget::Science).finish_turn,
        Some(180.0 + 5.0 * YieldGrowth::EXPECTED.flight_in_progress)
    );
}

#[cfg(any())]
fn a_long_science_clock_bends_toward_the_pivot_and_a_short_one_does_not() {
    let g = world();
    // Online's pivot is 75 turns.
    assert_eq!(bent_turns(&g, 40.0, 0.5), 40.0);
    assert_eq!(bent_turns(&g, 75.0, 0.5), 75.0);
    assert!((bent_turns(&g, 300.0, 0.5) - 150.0).abs() < 1e-9);
    assert_eq!(bent_turns(&g, 300.0, 1.0), 300.0, "no bend is no change");
    assert!(
        bent_turns(&g, 301.0, 0.5) > bent_turns(&g, 300.0, 0.5),
        "order is kept"
    );
}

#[cfg(any())]
fn the_flat_planner_and_the_audit_grid_carry_no_calibration() {
    for growth in [YieldGrowth::FLAT, YieldGrowth::uniform(1.5)] {
        assert_eq!(growth.flight_unlaunched, 1.0);
        assert_eq!(growth.flight_in_progress, 1.0);
        assert_eq!(growth.science_bend, 1.0);
        assert_eq!(growth.domination_scale, 1.0);
        assert_eq!(growth.religious_scale, 1.0);
        assert_eq!(growth.diplomacy_power, None);
    }
}

#[cfg(any())]
fn a_growing_diplomatic_clock_reads_the_points_on_the_square_of_the_turn() {
    let mut g = world();
    g.turn = 150;
    g.players[0].dvp = 0;
    assert_eq!(
        growing(&g, VictoryTarget::Diplomacy).finish_turn,
        None,
        "no points, no clock"
    );
    g.players[0].dvp = 10;
    // Half the points by turn 150 is all of them by 150 × √2.
    let shown = growing(&g, VictoryTarget::Diplomacy);
    assert!((shown.finish_turn.unwrap() - 150.0 * 2f64.sqrt()).abs() < 1e-9);
    assert!(shown.committed);
    assert_eq!(
        forecast(&g, VictoryTarget::Diplomacy).finish_turn,
        None,
        "the planner still waits for an observed pace"
    );
    g.players[0].dvp = 20;
    assert_eq!(
        growing(&g, VictoryTarget::Diplomacy).finish_turn,
        Some(150.0)
    );
}

#[cfg(any())]
fn a_growing_clock_with_no_road_stays_without_one() {
    let g = world();
    assert_eq!(growing(&g, VictoryTarget::Religion).finish_turn, None);
    assert_eq!(forecast(&g, VictoryTarget::Religion).finish_turn, None);
}

#[cfg(any())]
fn expedition_uses_the_observed_finish_line_and_speed() {
    let mut g = world();
    g.turn = 180;
    expedition(&mut g, 0, 20.0);
    let baseline = forecast(&g, VictoryTarget::Science);
    assert_eq!(baseline.finish_turn, Some(185.0));
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default();
    observed.science_victory_points = Some(60.0);
    observed.science_victory_points_needed = Some(100.0);
    observed.science_victory_points_per_turn = Some(4.0);
    assert_eq!(
        forecast(&g, VictoryTarget::Science).finish_turn,
        Some(190.0)
    );
}

#[cfg(any())]
fn science_accounts_for_project_work_and_banked_production() {
    let mut g = world();
    g.turn = 140;
    g.players[0].techs = g.rules.techs.keys().cloned().collect();
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid].pos;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pos);
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        0,
        Yields {
            science: 500.0,
            ..Yields::default()
        },
    );
    let before = forecast(&g, VictoryTarget::Science).finish_turn.unwrap();
    let item = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    let cost = g.item_cost_for_city(0, cid, &item);
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![item];
    city.production = cost * 0.9;
    let after = forecast(&g, VictoryTarget::Science);
    assert!(after.finish_turn.unwrap() < before);
    assert!(after.committed);
    assert!(
        after.finish_turn.unwrap() > 140.0 + 50.0,
        "a pad is not a completed project chain"
    );
}

#[cfg(any())]
fn science_research_prerequisites_are_counted_once_and_current_progress_is_used() {
    let mut g = world();
    let goal = crate::name!("rocketry");
    let owed = |g: &Game, goals: &[Name]| {
        let mut research = ResearchOwed::read(g, 0);
        goals.iter().for_each(|goal| research.toward(*goal));
        research.total()
    };
    let work = owed(&g, &[goal]);
    let path = &g.rules.tech_paths[g.rules.techs.position_of(goal).unwrap()];
    let costs = g.rules.techs.keys().enumerate();
    let sum: f64 = costs
        .filter(|(at, _)| {
            path.iter()
                .any(|on_the_way| usize::from(*on_the_way) == *at)
        })
        .map(|(_, tech)| g.tech_cost(tech))
        .sum();
    assert!(work > 0.0 && (work - sum).abs() < 1e-6);
    // A goal passed on the way, or named twice, adds nothing.
    let flight = crate::name!("flight");
    let both = owed(&g, &[flight, goal]);
    assert_eq!(owed(&g, &[goal, flight, goal]), both);
    assert!(both <= work + owed(&g, &[flight]));
    g.players[0].research = Some("rocketry".into());
    g.players[0].research_progress = 50.0;
    assert!((owed(&g, &[goal]) - (work - 50.0)).abs() < 1e-6);
    g.players[0].techs = g.rules.techs.keys().cloned().collect();
    assert_eq!(owed(&g, &[goal]), 0.0);
}

#[cfg(any())]
fn culture_must_overtake_a_growing_defender() {
    let mut g = world();
    g.turn = 150;
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default()
        .foreign_tourists = Some(50);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .domestic_tourists = Some(100);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default()
        .domestic_tourists = Some(90);
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 600.0);
    let slow = forecast(&g, VictoryTarget::Culture);
    assert!(slow.finish_turn.is_some());
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        2,
        Yields {
            culture: 10_000.0,
            ..Yields::default()
        },
    );
    let fast = forecast(&g, VictoryTarget::Culture);
    assert_eq!(
        fast.finish_turn, None,
        "a currently smaller defender can still outgrow tourism"
    );
    assert_eq!(fast.bottleneck, "tourism_growth");
    assert_eq!(
        growing(&g, VictoryTarget::Culture).finish_turn,
        None,
        "growth cannot invent a finish the defenders still outrun"
    );
}

#[cfg(any())]
fn the_growing_culture_clock_closes_the_gap_on_a_rising_curve() {
    let mut g = world();
    g.turn = 150;
    let mut observe = |pid: usize, foreign: Option<usize>, domestic: Option<usize>| {
        let seat = Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(pid)
            .or_default();
        seat.foreign_tourists = foreign;
        seat.domestic_tourists = domestic;
    };
    observe(0, Some(50), None);
    observe(1, None, Some(100));
    observe(2, None, Some(90));
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 600.0);
    let planner = forecast(&g, VictoryTarget::Culture).finish_turn.unwrap();
    let shown = growing(&g, VictoryTarget::Culture).finish_turn.unwrap();
    assert!(shown < planner && shown > 150.0, "{planner} {shown}");
}

/// A board the fitted clocks can read every road of, at the table they were
/// recorded at: everything researched, a pad standing, some science, and
/// points on the Diplomatic road.
fn late_board() -> Game {
    let mut g = launch_ready(table(), 150, 300.0);
    g.players[0].dvp = 8;
    g
}

#[cfg(any())]
fn a_road_with_a_fitted_clock_publishes_it_and_the_planner_keeps_its_own() {
    let g = late_board();
    let yields = empire_yields(&g, 0);
    let seat = learned_clock::Seat::read(&g, 0);
    let now = f64::from(g.turn);
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
    ] {
        assert!(
            learned_clock::fitted(learned_clock::Fit::Played, target),
            "{target:?} has a fit checked in"
        );
        assert_eq!(
            published(&g, target).finish_turn,
            by_the_limit(
                &g,
                learned_clock::turns_left(&g, 0, target, yields, &seat).map(|turns| now + turns)
            ),
            "{target:?}"
        );
    }
    // A road with no fit keeps the forecaster's clock: the Domination road
    // until enough recorded games are won by it. The Score road has no fit
    // either: it ends on the turn limit, for the top score of the table.
    let played = learned_clock::Fit::Played;
    assert!(!learned_clock::fitted(played, VictoryTarget::Score));
    assert_eq!(
        published(&g, VictoryTarget::Score),
        growing(&g, VictoryTarget::Score)
    );
    let domination = published(&g, VictoryTarget::Domination);
    if learned_clock::fitted(played, VictoryTarget::Domination) {
        assert_eq!(
            domination.finish_turn,
            learned_clock::turns_left(&g, 0, VictoryTarget::Domination, yields, &seat)
                .map(|turns| now + turns)
        );
    } else {
        assert_eq!(domination, growing(&g, VictoryTarget::Domination));
    }
    assert_eq!(
        AdvancedAi::victory_forecasts(&g, 0),
        AdvancedAi::forecast_portfolio(&g, 0, YieldGrowth::FLAT),
        "the planner reads no fitted clock"
    );
}

/// Where a winner needs more than one victory type, a road its seat has
/// finished has no clock left to fit: it keeps the forecaster's word, and
/// the seat's other roads their fitted clocks.
#[cfg(any())]
fn a_road_its_seat_has_finished_keeps_the_forecasters_clock() {
    let mut g = late_board();
    assert!(learned_clock::fitted_for(&g));
    g.victories_won
        .entry(0)
        .or_default()
        .insert(VictoryTarget::Culture.as_str().to_string());
    assert_eq!(
        published(&g, VictoryTarget::Culture),
        growing(&g, VictoryTarget::Culture)
    );
    let yields = empire_yields(&g, 0);
    let seat = learned_clock::Seat::read(&g, 0);
    let now = f64::from(g.turn);
    assert_eq!(
        published(&g, VictoryTarget::Science).finish_turn,
        learned_clock::turns_left(&g, 0, VictoryTarget::Science, yields, &seat)
            .map(|turns| now + turns)
    );
}

/// In a game that asks two victories of its winner a seat finishes one road
/// and then the other. With neither finished, every road behind its soonest
/// fitted clock waits the record's turns; one road short of winning, none
/// waits. The clocks are published where the record has a fit speak for a
/// game that asks two, and the forecaster's are everywhere else.
#[cfg(any())]
fn a_seat_two_roads_short_waits_behind_its_soonest_road() {
    let mut g = late_board();
    g.required_victory_types = 2;
    assert_eq!(g.effective_required_victories(), 2);
    let yields = empire_yields(&g, 0);
    let seat = learned_clock::Seat::read(&g, 0);
    let forecasts = AdvancedAi::forecast_portfolio(&g, 0, YieldGrowth::EXPECTED);
    let alone: Vec<(usize, f64)> = forecasts
        .iter()
        .enumerate()
        .filter_map(|(slot, forecast)| {
            Some((
                slot,
                learned_clock::turns_left(&g, 0, forecast.target, yields, &seat)?,
            ))
        })
        .collect();
    assert!(alone.len() >= 4, "{alone:?}");
    let soonest = alone
        .iter()
        .map(|&(_, turns)| turns)
        .fold(f64::INFINITY, f64::min);
    let wait = clock_model::WAIT_BEHIND * f64::from(g.game_speed.turn_limit()) / 250.0;
    let waited = learned_clock::fitted_clocks(&g, 0, yields, &forecasts);
    assert_eq!(waited.len(), alone.len());
    for (&(slot, turns), &(same, shown)) in alone.iter().zip(&waited) {
        assert_eq!(slot, same);
        let behind = if turns == soonest { 0.0 } else { wait };
        assert_eq!(shown, turns + behind, "{:?}", forecasts[slot].target);
    }
    let two = (learned_clock::Setting::VictoriesNeeded, 2);
    let listed =
        clock_model::PLAYED_READS.contains(&two) || clock_model::SET_UP_READS.contains(&two);
    assert_eq!(learned_clock::fitted_for(&g), listed);
    let now = f64::from(g.turn);
    for &(slot, turns) in &waited {
        let target = forecasts[slot].target;
        if listed {
            assert_eq!(
                published(&g, target).finish_turn,
                by_the_limit(&g, Some(now + turns)),
                "{target:?}"
            );
        } else {
            assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
        }
    }
    // One road finished: the seat is one short of winning, and the road it
    // has left reads as it would alone.
    g.victories_won
        .entry(0)
        .or_default()
        .insert(VictoryTarget::Culture.as_str().to_string());
    let seat = learned_clock::Seat::read(&g, 0);
    let one_short = learned_clock::fitted_clocks(&g, 0, yields, &forecasts);
    assert_eq!(one_short.len(), alone.len() - 1);
    for &(slot, shown) in &one_short {
        let target = forecasts[slot].target;
        assert_ne!(target, VictoryTarget::Culture);
        assert_eq!(
            Some(shown),
            learned_clock::turns_left(&g, 0, target, yields, &seat),
            "{target:?}"
        );
    }
}

/// With more things of the player's own at once than read closer on every
/// road, the fit speaks only where the forecaster has a clock of its own: a
/// road the forecaster has none for keeps none, as many at once as the
/// record carries so, and the forecaster's clocks stand past that.
#[cfg(any())]
fn many_things_set_at_once_show_the_fit_only_where_the_forecaster_has_a_clock() {
    let mut g = late_board();
    g.start_era = 2;
    g.max_turns = 400;
    g.required_victory_types = 2;
    for id in 0..6 {
        g.players[id].team = Some(id / 2);
    }
    let four = [
        (learned_clock::Setting::StartEra, 2),
        (learned_clock::Setting::LongerTurnLimit, 1),
        (learned_clock::Setting::VictoriesNeeded, 2),
        (learned_clock::Setting::Teams, 1),
    ];
    let carried = four
        .iter()
        .all(|setting| clock_model::SET_UP_READS.contains(setting));
    let at_once = clock_model::SET_UP_TOGETHER_WHERE_PRICED;
    assert!(at_once >= clock_model::SET_UP_TOGETHER);
    assert_eq!(
        learned_clock::fitted_for(&g),
        carried && four.len() <= at_once
    );
    let yields = empire_yields(&g, 0);
    let forecasts = AdvancedAi::forecast_portfolio(&g, 0, YieldGrowth::EXPECTED);
    let fitted = learned_clock::fitted_clocks(&g, 0, yields, &forecasts);
    let only_priced = four.len() > clock_model::SET_UP_TOGETHER;
    let now = f64::from(g.turn);
    for (slot, forecast) in forecasts.iter().enumerate() {
        let shown = published(&g, forecast.target);
        let fit = fitted
            .iter()
            .find(|&&(at, _)| at == slot)
            .map(|&(_, turns)| turns);
        let priced = forecast.finish_turn.is_some();
        match fit {
            Some(turns) if learned_clock::fitted_for(&g) && (priced || !only_priced) => {
                assert_eq!(
                    shown.finish_turn,
                    Some(now + turns),
                    "{:?}",
                    forecast.target
                );
            }
            _ => assert_eq!(&shown, forecast, "{:?}", forecast.target),
        }
    }
    // A road the fit has a clock for and the forecaster, here by hand, none.
    let &(slot, turns) = fitted.first().expect("a road with a fitted clock");
    let mut by_hand = forecasts.clone();
    by_hand[slot].finish_turn = None;
    by_hand[slot].optimistic_finish_turn = None;
    learned_clock::publish(&g, 0, yields, &mut by_hand);
    assert_eq!(
        by_hand[slot].finish_turn,
        (learned_clock::fitted_for(&g) && !only_priced).then_some(now + turns)
    );
}

/// A game set up unlike any recorded one keeps the forecaster's clocks:
/// here three majors on a map no number of majors is dealt by default.
#[cfg(any())]
fn a_table_the_fit_never_saw_keeps_the_forecasters_clocks() {
    let mut g = ready_to_launch(150, 300.0);
    g.players[0].dvp = 8;
    assert_eq!(g.players.iter().filter(|p| !p.is_minor).count(), 3);
    assert!(!learned_clock::fitted_for(&g));
    for target in VictoryTarget::ALL {
        assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
    }
}

/// A game mirrored from Civilization VI is read by the fit made on mirrored
/// games. Where that fit is not published, the stock table among them
/// (Prince, whose rivals have no bonus of the difficulty), a mirror borrows
/// the fit of the engine's own games at the tables the record shows it the
/// closer at on the mirrored games recorded there, and keeps the
/// forecaster's clocks at every other.
#[cfg(any())]
fn a_mirrored_game_borrows_the_engines_own_fit_only_where_the_record_lends_it() {
    let mirrored = |mut g: Game| {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(1)
            .or_default()
            .domestic_tourists = Some(40);
        g
    };
    let level = |name: &str| {
        crate::civ6::DIFFICULTIES
            .iter()
            .position(|rung| rung.civvis == name)
            .expect("a difficulty of the game")
    };
    let read = |shape: &(usize, u32, usize)| {
        (
            super::clock_model::MIRROR_TABLES.contains(shape),
            super::clock_model::MIRROR_BORROWED_TABLES.contains(shape),
        )
    };
    let played = learned_clock::Fit::Played;

    let g = late_board();
    assert_ne!(
        published(&g, VictoryTarget::Diplomacy).finish_turn,
        growing(&g, VictoryTarget::Diplomacy).finish_turn
    );
    let g = mirrored(g);
    let (own, lent) = read(&(6, 250, level("prince")));
    assert_eq!(learned_clock::fitted_for(&g), own || lent);
    if lent {
        assert_eq!(learned_clock::Fit::of(&g), played);
        let yields = empire_yields(&g, 0);
        let seat = learned_clock::Seat::read(&g, 0);
        let now = f64::from(g.turn);
        for target in VictoryTarget::ALL {
            if learned_clock::fitted(played, target) {
                assert_eq!(
                    published(&g, target).finish_turn,
                    by_the_limit(
                        &g,
                        learned_clock::turns_left(&g, 0, target, yields, &seat)
                            .map(|turns| now + turns)
                    ),
                    "{target:?}"
                );
            } else {
                assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
            }
        }
        assert_ne!(
            published(&g, VictoryTarget::Diplomacy).finish_turn,
            growing(&g, VictoryTarget::Diplomacy).finish_turn
        );
    } else if !own {
        for target in VictoryTarget::ALL {
            assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
        }
    }

    // A table neither fit speaks for on a mirror keeps the forecaster's
    // clocks, though the engine's own game there shows the fitted ones.
    let size = crate::setup::MapSize::for_players(6);
    let mut spoken_for = 0;
    for name in ["king", "emperor", "immortal"] {
        if read(&(6, 250, level(name))) != (false, false) {
            spoken_for += 1;
            continue;
        }
        let dealt = Game::new_with(GameOptions {
            speed: "online".into(),
            difficulty: name.into(),
            ..GameOptions::new(6, size.width, size.height, 914_356_900, 250, 0)
        });
        let mut g = launch_ready(founded(dealt), 150, 300.0);
        g.players[0].dvp = 8;
        assert!(learned_clock::fitted_for(&g), "the engine's own at {name}");
        let g = mirrored(g);
        assert!(!learned_clock::fitted_for(&g), "a mirror at {name}");
        for target in VictoryTarget::ALL {
            assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
        }
    }
    assert!(spoken_for < 3, "no table left to show a mirror unread at");
}

/// At a table mirrored games were recorded at, a mirrored game publishes the
/// clocks fitted to them: the same board gives another clock once it carries
/// what a host showed its seat.
#[cfg(any())]
fn a_mirrored_game_at_a_recorded_table_publishes_the_mirrored_fit() {
    let size = crate::setup::MapSize::for_players(6);
    let dealt = Game::new_with(GameOptions {
        speed: "online".into(),
        difficulty: "deity".into(),
        ..GameOptions::new(6, size.width, size.height, 914_356_900, 250, 0)
    });
    let mut g = launch_ready(founded(dealt), 150, 300.0);
    g.players[0].dvp = 8;
    let own = published(&g, VictoryTarget::Science);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .domestic_tourists = Some(40);
    let mirror = learned_clock::Fit::Mirrored;
    assert_eq!(learned_clock::Fit::of(&g), mirror);
    if !learned_clock::fitted_for(&g) {
        // No mirrored game recorded at six majors, Online, Deity.
        for target in VictoryTarget::ALL {
            assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
        }
        return;
    }
    let yields = empire_yields(&g, 0);
    let seat = learned_clock::Seat::read(&g, 0);
    let now = f64::from(g.turn);
    for target in VictoryTarget::ALL {
        if learned_clock::fitted(mirror, target) {
            assert_eq!(
                published(&g, target).finish_turn,
                learned_clock::turns_left(&g, 0, target, yields, &seat).map(|turns| now + turns),
                "{target:?}"
            );
        } else {
            assert_eq!(published(&g, target), growing(&g, target), "{target:?}");
        }
    }
    assert!(learned_clock::fitted(mirror, VictoryTarget::Science));
    assert_ne!(
        published(&g, VictoryTarget::Science).finish_turn,
        own.finish_turn,
        "the mirrored fit is another table"
    );
}

#[cfg(any())]
fn more_points_are_a_sooner_published_diplomatic_clock() {
    let mut g = table();
    g.turn = 150;
    let mut last = f64::INFINITY;
    for points in [2, 6, 10, 14, 17, 19] {
        g.players[0].dvp = points;
        let finish = published(&g, VictoryTarget::Diplomacy).finish_turn.unwrap();
        assert!(finish < last, "{points} points: {finish} after {last}");
        assert!(finish >= 150.0);
        last = finish;
    }
    assert!(
        last < 150.0 + 40.0,
        "a point from winning is not far: {last}"
    );
    g.players[0].dvp = 0;
    assert!(
        published(&g, VictoryTarget::Diplomacy).finish_turn.unwrap() > last,
        "no points yet is the long way round, and still a clock"
    );
}

#[cfg(any())]
fn a_published_flight_lands_about_when_its_distance_runs_out() {
    let mut g = table();
    g.turn = 180;
    // Online's trip is 25 light-years, so 20 travelled leaves 5.
    expedition(&mut g, 0, 20.0);
    let near = published(&g, VictoryTarget::Science).finish_turn.unwrap();
    assert!((181.0..=192.0).contains(&near), "{near}");
    expedition(&mut g, 0, 5.0);
    let far = published(&g, VictoryTarget::Science).finish_turn.unwrap();
    assert!(far > near, "{far} {near}");
}

#[cfg(any())]
fn research_still_to_do_is_a_later_published_science_clock() {
    let done = launch_ready(table(), 150, 150.0);
    let mut owed = done.clone();
    owed.players[0].techs = table().players[0].techs.clone();
    let (done, owed) = (
        published(&done, VictoryTarget::Science)
            .finish_turn
            .unwrap(),
        published(&owed, VictoryTarget::Science)
            .finish_turn
            .unwrap(),
    );
    assert!(done > 150.0 && done + 20.0 < owed, "{done} {owed}");
}

/// The forecaster blanks a Culture clock while a rival is unmet, because
/// the planner must not act on a bar it cannot see. The published clock is
/// fitted on boards that count every living rival, as the victory does.
#[cfg(any())]
fn a_rival_not_yet_met_does_not_blank_the_published_culture_clock() {
    let mut g = table();
    g.turn = 150;
    g.players[0].met.remove(&2);
    assert_eq!(forecast(&g, VictoryTarget::Culture).finish_turn, None);
    assert_eq!(
        growing(&g, VictoryTarget::Culture).bottleneck,
        "unmet_rivals"
    );
    let shown = published(&g, VictoryTarget::Culture);
    assert!(shown.finish_turn.unwrap() > 150.0);
    assert_ne!(shown.bottleneck, "unmet_rivals");
}

#[cfg(any())]
fn a_religious_clock_needs_a_religion_or_one_still_to_found() {
    let mut g = table();
    g.turn = 60;
    assert!(g.religions_founded() < g.max_religions());
    assert!(
        published(&g, VictoryTarget::Religion).finish_turn.unwrap() > 60.0 + 50.0,
        "a religion still to found is a long road, and a road"
    );
    for pid in 1..6 {
        if g.religions_founded() < g.max_religions() {
            g.players[pid].religion = Some(format!("faith {pid}"));
        }
    }
    assert!(g.religions_founded() >= g.max_religions());
    assert_eq!(
        published(&g, VictoryTarget::Religion).finish_turn,
        None,
        "every religion founded by somebody else"
    );
}

#[cfg(any())]
fn unavailable_religion_and_unknown_capitals_are_not_fictitious_finishes() {
    let g = world();
    assert_eq!(forecast(&g, VictoryTarget::Religion).finish_turn, None);
    let mut hidden = g.clone();
    let cid = hidden.player_city_ids(2)[0];
    hidden.cities.remove(&cid);
    let estimate = forecast(&hidden, VictoryTarget::Domination);
    assert_eq!(estimate.finish_turn, None);
    assert_eq!(estimate.bottleneck, "capital_access");
}

#[cfg(any())]
fn score_requires_a_real_clock() {
    let mut g = world();
    g.max_turns = 0;
    assert_eq!(forecast(&g, VictoryTarget::Score).finish_turn, None);
}

#[cfg(any())]
fn unmet_rivals_prevent_a_false_culture_finish() {
    let mut g = world();
    g.players[0].met.remove(&2);
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 100_000.0);
    let culture = forecast(&g, VictoryTarget::Culture);
    assert_eq!(culture.finish_turn, None);
    assert_eq!(culture.bottleneck, "unmet_rivals");
}

#[cfg(any())]
fn rollout_value_sees_a_finish_instead_of_only_score() {
    let mut g = world();
    g.turn = 180;
    let economy = 0.33;
    assert_eq!(AdvancedAi::victory_finish_value(&g, 0, economy), economy);
    expedition(&mut g, 0, 49.0);
    assert!(AdvancedAi::victory_finish_value(&g, 0, economy) > 0.6);
    g.players[0].science_projects.clear();
    expedition(&mut g, 1, 49.0);
    assert!(AdvancedAi::victory_finish_value(&g, 0, economy) < economy);
}

#[cfg(any())]
fn the_trace_records_one_point_a_turn_and_round_trips() {
    let mut g = world();
    g.turn = 100;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    for _ in 0..3 {
        ai.record_portfolio_trace(&g, 0, &plan(GrandStrategy::Expansion));
    }
    assert_eq!(ai.portfolio.trace.len(), 1);
    assert_eq!(ai.portfolio.primary, Some(VictoryTarget::Science));
    let json = serde_json::to_string(&ai.victory_portfolio_report()).unwrap();
    let restored: PortfolioReport = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, ai.victory_portfolio_report());
}

#[cfg(any())]
fn the_trace_splits_production_by_the_lane() {
    let mut g = world();
    g.turn = 150;
    let cid = g.player_city_ids(0)[0];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
        building: crate::name!("library"),
    }];
    ai.record_portfolio_trace(&g, 0, &plan(GrandStrategy::Science));
    let allocation = ai.portfolio.trace[0]
        .production_allocation
        .as_ref()
        .unwrap();
    assert!(allocation.primary > 0.0);
    assert_eq!(allocation.other, 0.0);
    g.turn += g.standard_duration(25);
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    ai.record_portfolio_trace(&g, 0, &plan(GrandStrategy::Science));
    let allocation = ai
        .portfolio
        .trace
        .last()
        .unwrap()
        .production_allocation
        .as_ref()
        .unwrap();
    assert!(allocation.settlers_and_builders > 0.0);
    assert_eq!(allocation.settlers_and_builders, allocation.other);
    assert_eq!(allocation.primary, 0.0);
}
