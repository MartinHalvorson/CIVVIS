use super::super::diplo_seat_statue_harbor_2::tests::coastal_empire;
use super::*;
use crate::ai::advanced::tests::wonder_plan;

/// Turn 60 on Online: a coastal empire that could build the Statue's Harbor
/// today, with neither the Harbor nor a tier-two government civic.
fn board() -> Game {
    let (mut game, _) = coastal_empire();
    game.turn = game.standard_duration(STATUE_ROAD_SOONER_STANDARD);
    assert_eq!(game.turn, 60, "90 standard turns are 60 on Online");
    game
}

fn seat(target: VictoryTarget, first: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_diplo_seat_wonder_claim();
    ai.enable_diplo_seat_statue_harbor_2();
    ai.enable_science_seat_builds_the_statue();
    ai.enable_culture_and_religion_build_the_statue();
    if first {
        ai.enable_statue_civic_comes_first();
    }
    ai
}

const SERVED: [VictoryTarget; 3] = [
    VictoryTarget::Science,
    VictoryTarget::Culture,
    VictoryTarget::Diplomacy,
];

#[test]
fn both_genes_are_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("statue-civic-comes-first", |ai| {
        ai.statue_civic_comes_first
    });
    super::super::test_support::opt_in_off_in_both_controllers("statue-harbor-from-sixty", |ai| {
        ai.statue_harbor_from_sixty
    });
}

/// The goal stands from turn 60 with no Harbor and no tier-two civic, where
/// the older goal names nothing.
#[test]
fn the_civic_waits_for_neither_the_harbor_nor_the_second_government() {
    let game = board();
    let mut early = game.clone();
    early.turn -= 1;
    for target in SERVED {
        let on = seat(target, true);
        assert_eq!(on.diplo_statue_civic_goal(&game, 0), None, "{target:?}");
        assert_eq!(
            on.statue_civic_comes_first_goal(&game, 0),
            Some("civil_engineering"),
            "{target:?}"
        );
        assert_eq!(
            on.statue_civic_comes_first_goal(&early, 0),
            None,
            "{target:?}: a turn early"
        );
        assert_eq!(
            seat(target, false).statue_civic_comes_first_goal(&game, 0),
            None,
            "{target:?}: off"
        );
    }
    assert_eq!(
        seat(VictoryTarget::Religion, true).statue_civic_comes_first_goal(&game, 0),
        None,
        "a Religious seat keeps its own order"
    );
}

/// No goal once the civic is in, with the victory off, or where no city can
/// hold the Harbor.
#[test]
fn the_civic_goal_ends_when_it_buys_nothing() {
    let game = board();
    let on = seat(VictoryTarget::Science, true);
    let mut done = game.clone();
    done.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert_eq!(on.statue_civic_comes_first_goal(&done, 0), None);
    let mut closed = game.clone();
    closed.victory_conditions.diplomatic = false;
    assert_eq!(on.statue_civic_comes_first_goal(&closed, 0), None);
    let mut inland = game.clone();
    inland.players[0]
        .techs
        .remove(&crate::name!("celestial_navigation"));
    assert_eq!(on.statue_civic_comes_first_goal(&inland, 0), None);
}

/// At sixteen points a Diplomatic seat's civic slot goes to the match point's
/// Global Warming Mitigation; with the gene it goes to Civil Engineering.
#[test]
fn the_statues_civic_goes_ahead_of_the_match_point() {
    let mut game = board();
    game.players[0].dvp = 16;
    let ancestors: Vec<Name> = game.rules.civic_ancestors["civil_engineering"]
        .iter()
        .map(|civic| Name::new(civic))
        .collect();
    game.players[0].civics.extend(ancestors);
    game.players[0].civic = None;
    assert!(game
        .available_civics(0)
        .contains(&crate::name!("civil_engineering")));
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    let mut ai = seat(VictoryTarget::Diplomacy, true);
    ai.enable_diplo_match_point_beelines_the_points();
    assert_eq!(
        ai.diplo_match_point_civic(&game, 0),
        Some("global_warming_mitigation")
    );
    ai.advanced_research(&mut game, 0, &plan);
    assert_eq!(game.players[0].civic.as_deref(), Some("civil_engineering"));
}

/// `statue-harbor-from-sixty`: a Science seat reaches for the Statue from
/// turn 60, not a turn before, and without the gene not yet.
#[test]
fn the_harbor_claim_opens_at_turn_sixty() {
    let game = board();
    let mut early = game.clone();
    early.turn -= 1;
    let mut ai = seat(VictoryTarget::Science, false);
    assert!(!ai.every_lane_reaches_for_the_statue(&game), "off");
    ai.enable_statue_harbor_from_sixty();
    assert!(ai.every_lane_reaches_for_the_statue(&game));
    assert!(ai.statue_harbor_seat(&game));
    assert!(!ai.every_lane_reaches_for_the_statue(&early));
}
