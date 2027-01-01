use super::super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game};

fn board(seed: u64) -> Game {
    let mut game = Game::new_full(1, 18, 10, seed, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    game
}

fn plan(game: &Game, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    }
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_culture_seat_appoints_pingala_first();
    }
    ai
}

fn roster(game: &Game) -> Vec<String> {
    game.players[0]
        .governor_roster
        .keys()
        .map(|name| name.to_string())
        .collect()
}

#[test]
fn an_expansion_plan_on_a_culture_seat_appoints_pingala_with_the_gene() {
    let mut game = board(9_101);
    let opening = plan(&game, GrandStrategy::Expansion);
    seat(VictoryTarget::Culture, true).strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["pingala"]);
}

#[test]
fn the_same_seat_appoints_magnus_without_the_gene() {
    let mut game = board(9_101);
    let opening = plan(&game, GrandStrategy::Expansion);
    seat(VictoryTarget::Culture, false).strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["magnus"]);
}

#[test]
fn another_victory_target_keeps_magnus() {
    let mut game = board(9_102);
    let opening = plan(&game, GrandStrategy::Expansion);
    seat(VictoryTarget::Science, true).strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["magnus"]);
}

#[test]
fn a_recovery_keeps_its_own_first_appointee() {
    let mut game = board(9_103);
    let recovery = plan(&game, GrandStrategy::Recovery);
    seat(VictoryTarget::Culture, true).strategic_governors(&mut game, 0, &recovery);
    assert_eq!(roster(&game), ["victor"]);
}

#[test]
fn pingala_takes_connoisseur_first_even_under_a_recovery_plan() {
    let game = board(9_104);
    let ai = seat(VictoryTarget::Culture, true);
    assert_eq!(
        ai.pingala_title_strategy(&game, GrandStrategy::Recovery, "pingala"),
        GrandStrategy::Culture
    );
    assert_eq!(
        ai.pingala_title_strategy(&game, GrandStrategy::Recovery, "victor"),
        GrandStrategy::Recovery
    );
    let off = seat(VictoryTarget::Culture, false);
    assert_eq!(
        off.pingala_title_strategy(&game, GrandStrategy::Recovery, "pingala"),
        GrandStrategy::Recovery
    );
}

#[test]
fn the_title_after_the_appointment_is_connoisseur() {
    // Early Empire and State Workforce: two titles, an appointment and the
    // first promotion.
    let mut game = board(9_105);
    game.players[0].civics.insert(crate::name!("early_empire"));
    let opening = plan(&game, GrandStrategy::Expansion);
    seat(VictoryTarget::Culture, true).strategic_governors(&mut game, 0, &opening);
    let pingala = &game.players[0].governor_roster["pingala"];
    assert!(
        pingala.promotions.contains("connoisseur") && !pingala.promotions.contains("researcher"),
        "{:?}",
        pingala.promotions
    );
}

#[test]
fn pingala_stays_home_only_on_a_culture_seat_with_the_gene() {
    let game = board(9_106);
    let mut culture = seat(VictoryTarget::Culture, false);
    assert_eq!(culture.culture_pingala_stays_home(&game), None);
    culture.enable_culture_keeps_pingala_home();
    let (name, within) = culture.culture_pingala_stays_home(&game).unwrap();
    assert_eq!(name, "pingala");
    assert!(within > 0.0);
    let mut science = seat(VictoryTarget::Science, false);
    science.enable_culture_keeps_pingala_home();
    assert_eq!(science.culture_pingala_stays_home(&game), None);
}

fn first_titles_seat(target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_science_seat_appoints_pingala_first();
    ai
}

#[test]
fn science_seat_appoints_pingala_first_is_reversible_and_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "science-seat-appoints-pingala-first",
        |ai| ai.science_seat_appoints_pingala_first,
    );
}

#[test]
fn a_science_seat_opens_on_pingala_and_connoisseur() {
    // Early Empire and State Workforce: an appointment and one promotion.
    let mut game = board(9_107);
    game.players[0].civics.insert(crate::name!("early_empire"));
    let mut off = game.clone();
    let opening = plan(&game, GrandStrategy::Expansion);
    first_titles_seat(VictoryTarget::Science).strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["pingala"]);
    let pingala = &game.players[0].governor_roster["pingala"];
    assert!(pingala.promotions.contains("connoisseur"));
    AdvancedAi::targeting(VictoryTarget::Science).strategic_governors(&mut off, 0, &opening);
    assert_eq!(roster(&off), ["magnus"]);
}

#[test]
fn the_plans_own_governor_is_second_after_the_first_titles() {
    let mut game = Game::new_full(2, 32, 20, 366900, 500, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.found_city_for(0, (6, 8), None);
    game.found_city_for(0, (12, 8), None);
    let opening = plan(&game, GrandStrategy::Expansion);
    let ai = first_titles_seat(VictoryTarget::Science);
    // An appointment and two promotions, then the title of a later turn.
    for granted in [3, 4] {
        game.players[0]
            .counters
            .insert("district_governor_titles".to_string(), granted);
        ai.strategic_governors(&mut game, 0, &opening);
    }
    let titles = &game.players[0].governor_roster;
    assert_eq!(titles["pingala"].promotions.len(), 2);
    assert_eq!(roster(&game), ["magnus", "pingala"]);
}

#[test]
fn the_first_titles_leave_other_seats_and_a_recovery_alone() {
    for target in [VictoryTarget::Culture, VictoryTarget::Religion] {
        let mut game = board(9_109);
        let opening = plan(&game, GrandStrategy::Expansion);
        first_titles_seat(target).strategic_governors(&mut game, 0, &opening);
        assert_eq!(roster(&game), ["magnus"], "{target:?}");
    }
    let mut game = board(9_109);
    let recovery = plan(&game, GrandStrategy::Recovery);
    first_titles_seat(VictoryTarget::Science).strategic_governors(&mut game, 0, &recovery);
    assert_eq!(roster(&game), ["victor"]);
}

/// `pingala-runway-reads-the-rate`: our capital with Pingala seated at 100
/// Loyalty and a new city at `loyalty` changing by `rate` a turn (the host's
/// measured figure), on a Culture seat keeping her home.
fn runway_board(loyalty: f64, rate: f64) -> (Game, AdvancedAi, u32, u32) {
    use crate::game::GovernorState;
    use std::sync::Arc;
    let mut g = Game::new(3, 32, 22, 71, 250, 0);
    g.game_speed = crate::setup::GameSpeed::Online;
    let barbarians: Vec<u32> = g
        .units
        .iter()
        .filter(|(_, unit)| g.players[unit.owner].is_barbarian)
        .map(|(id, _)| *id)
        .collect();
    for id in barbarians {
        g.remove_unit(id);
    }
    g.barb_pid = None;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let capital = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    let frontier = g.found_city_for(0, (10, 10), None);
    g.cities.get_mut(&capital).unwrap().loyalty = 100.0;
    g.cities.get_mut(&frontier).unwrap().loyalty = loyalty;
    g.observed_city_loyalty_per_turn = Arc::new([(capital, 0.0), (frontier, rate)].into());
    g.players[0].governor_roster.insert(
        "pingala".to_string(),
        GovernorState {
            city: Some(capital),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["connoisseur".to_string()].into_iter().collect(),
        },
    );
    g.players[0].governors = vec![capital];
    g.turn = g.standard_duration(16) * 4;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_keeps_pingala_home();
    ai.base.pingala_loyalty_runway = ai.culture_pingala_stays_home(&g).map(|(_, runway)| runway);
    (g, ai, capital, frontier)
}

#[test]
fn pingala_runway_reads_the_rate_is_reversible_and_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "pingala-runway-reads-the-rate",
        |ai| ai.base.pingala_runway_reads_the_rate,
    );
}

#[test]
fn a_bleeding_city_gets_pingala_inside_the_runway_with_the_rate_gene() {
    // Mediolanum t37 on 2026-11-28: 49 Loyalty losing 7 a turn, seven turns
    // from the flip and inside the ~8-turn Online runway.
    let (mut g, mut ai, capital, frontier) = runway_board(49.0, -7.0);
    let within = ai.base.pingala_loyalty_runway.unwrap();
    assert!(49.0 / 7.0 < within && within < 49.0, "runway {within}");
    // Off: the runway is compared with the LEVEL (49), so she stays home
    // until the city is under ~8 Loyalty, a turn from flipping.
    assert!(!ai.base.reassign_governor_for_loyalty(&mut g, 0));
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(capital));
    ai.enable_pingala_runway_reads_the_rate();
    assert!(ai.base.reassign_governor_for_loyalty(&mut g, 0));
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(frontier));
}

#[test]
fn a_holding_or_slow_city_keeps_pingala_home_with_the_rate_gene() {
    // Recovering under the alarm level: the spare holds.
    let (mut g, mut ai, capital, _) = runway_board(49.0, 2.0);
    ai.enable_pingala_runway_reads_the_rate();
    assert!(!ai.base.reassign_governor_for_loyalty(&mut g, 0));
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(capital));
    // Losing 1 a turn from 49 is ~49 turns away: outside the runway.
    let (mut g, mut ai, capital, _) = runway_board(49.0, -1.0);
    ai.enable_pingala_runway_reads_the_rate();
    assert!(!ai.base.reassign_governor_for_loyalty(&mut g, 0));
    assert_eq!(g.players[0].governor_roster["pingala"].city, Some(capital));
}

fn bbg_board(seed: u64) -> Game {
    let mut options = crate::game::GameOptions::new(1, 18, 10, seed, 120, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.barbarians = false;
    let mut game = Game::new_with(options);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    game.players[0].civics.insert(crate::name!("early_empire"));
    game
}

#[test]
fn bbg_culture_seat_opens_moksha_connoisseur_and_keeps_moksha_home() {
    let mut game = bbg_board(9_201);
    let opening = plan(&game, GrandStrategy::Expansion);
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.enable_culture_keeps_pingala_home();
    ai.strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["moksha"]);
    let moksha = &game.players[0].governor_roster["moksha"];
    assert!(
        moksha.promotions.contains("connoisseur") && !moksha.promotions.contains("citadel_of_god"),
        "BBG Culture Moksha should take Connoisseur first: {:?}",
        moksha.promotions
    );
    assert_eq!(
        ai.culture_pingala_stays_home(&game).map(|(gov, _)| gov),
        Some("moksha")
    );
    assert_eq!(
        ai.pingala_title_strategy(&game, GrandStrategy::Recovery, "moksha"),
        GrandStrategy::Culture
    );
}

#[test]
fn bbg_science_seat_still_opens_pingala_researcher() {
    let mut game = bbg_board(9_202);
    let opening = plan(&game, GrandStrategy::Expansion);
    let ai = first_titles_seat(VictoryTarget::Science);
    ai.strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["pingala"]);
    let pingala = &game.players[0].governor_roster["pingala"];
    assert!(
        pingala.promotions.contains("researcher"),
        "BBG Science Pingala should take Researcher first: {:?}",
        pingala.promotions
    );
    assert_eq!(
        ai.culture_pingala_stays_home(&game).map(|(gov, _)| gov),
        Some("pingala")
    );
}

#[test]
fn large_nobarb_science_keeps_seated_pingala_home_without_delaying_magnus() {
    let mut options = crate::game::GameOptions::new(6, 74, 46, 9_209, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.barbarians = false;
    let mut game = Game::new_with(options);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let opening = plan(&game, GrandStrategy::Expansion);
    ai.strategic_governors(&mut game, 0, &opening);
    assert_eq!(roster(&game), ["magnus"]);
    assert_eq!(
        ai.culture_pingala_stays_home(&game).map(|(gov, _)| gov),
        Some("pingala")
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.culture_pingala_stays_home(&game), None);

    let mut barbs_g = game;
    barbs_g.barb_pid = Some(6);
    assert_eq!(ai.culture_pingala_stays_home(&barbs_g), None);
}
