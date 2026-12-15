use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Two majors at war on a 250-turn clock, one founded city each, our seat on
/// the Domination target with a Conquest plan on the rival's city. That city
/// stands behind Renaissance Walls (300) at a strength of `defense`; we know
/// Engineering (the Catapult) and Masonry and field no unit, so at 70 the
/// walls read hopeless (`hopeless-army-yields-the-queue`'s fixture).
fn walled_duel(defense: f64) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 40, 26, 79_301, 250, 0, false);
    g.current = 0;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let target = g.player_city_ids(1)[0];
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.players[0]
        .techs
        .extend(["archery", "masonry", "engineering"].map(Name::new));
    {
        let city = g.cities.get_mut(&target).unwrap();
        city.buildings
            .extend(["walls", "medieval_walls", "renaissance_walls"].map(Name::new));
        city.wall_hp = 300;
    }
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(target, defense);
    g.max_turns = 250;
    g.turn = 130;
    g.at_war.insert((0, 1));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan)
}

fn armed(mut ai: AdvancedAi) -> AdvancedAi {
    ai.enable_hopeless_duel_plays_for_score();
    ai
}

/// Plays turns `from..=to`, each with the plan made the turn before (`None`
/// on a turn whose plan has no target), and returns the first turn the seat
/// left Domination.
fn play(
    g: &mut Game,
    ai: &mut AdvancedAi,
    plan: &StrategicPlan,
    turns: impl IntoIterator<Item = u32>,
    without_target: &[u32],
) -> Option<u32> {
    for turn in turns {
        g.turn = turn;
        ai.plan = (!without_target.contains(&turn)).then(|| plan.clone());
        ai.play_a_hopeless_duel_for_score(g, 0);
        if ai.victory_target != Some(VictoryTarget::Domination) {
            return Some(turn);
        }
    }
    None
}

#[cfg(any())]
fn hopeless_duel_plays_for_score_is_opt_in() {
    opt_in_off_in_both_controllers("hopeless-duel-plays-for-score", |ai| {
        ai.hopeless_duel_plays_for_score
    });
}

#[cfg(any())]
fn the_fixture_is_a_hopeless_two_major_duel() {
    let (g, ai, plan) = walled_duel(70.0);
    assert!(two_major_world(&g, 0));
    assert!(AdvancedAi::holds_our_capital(&g, 0));
    assert!(g.victory_conditions.score);
    let mut ai = ai;
    ai.plan = Some(plan.clone());
    assert_eq!(ai.hopeless_duel_target(&g, 0), plan.target_city);
}

/// Ten turns of hopeless walls past mid-game: on, the seat plays Score from
/// the tenth turn of the run and watches the city; off, it keeps Domination.
#[cfg(any())]
fn a_sustained_hopeless_siege_plays_for_score() {
    let (mut g, mut ai, plan) = walled_duel(70.0);
    assert_eq!(play(&mut g, &mut ai, &plan, 130..=160, &[]), None, "off");

    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    assert_eq!(play(&mut g, &mut ai, &plan, 130..=160, &[]), Some(140));
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
    assert_eq!(ai.hopeless_duel_watch, plan.target_city);
    assert!(
        ai.plan.is_none(),
        "the next turn plans the Score lane afresh"
    );
    // Playing Score with the walls still shut changes nothing.
    play(&mut g, &mut ai, &plan, 161..=170, &[]);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
}

/// A run that started early still waits for half the game; a gap of more than
/// three turns starts the run over; a skipped turn or two does not.
#[cfg(any())]
fn the_run_waits_for_mid_game_and_spans_its_gaps() {
    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    assert_eq!(play(&mut g, &mut ai, &plan, 100..=130, &[]), Some(125));

    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    // Read at 130, nothing at 131-134, read again from 135.
    let fired = play(&mut g, &mut ai, &plan, 130..=160, &[131, 132, 133, 134]);
    assert_eq!(fired, Some(145), "the four-turn gap restarted the run");

    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    let fired = play(&mut g, &mut ai, &plan, 130..=160, &[133, 134]);
    assert_eq!(fired, Some(140), "two skipped turns keep the run");
}

/// Walls our Catapults open, a world without Score Victory, a lost capital,
/// a peace with no Conquest plan, or another target: the lane is kept.
#[cfg(any())]
fn a_takeable_city_or_another_world_keeps_the_conquest() {
    let (mut g, ai, plan) = walled_duel(50.0);
    let mut ai = armed(ai);
    assert_eq!(
        play(&mut g, &mut ai, &plan, 130..=160, &[]),
        None,
        "breachable"
    );

    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    g.victory_conditions.score = false;
    assert_eq!(
        play(&mut g, &mut ai, &plan, 130..=160, &[]),
        None,
        "no Score"
    );

    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    let home = g.player_city_ids(0)[0];
    g.cities.get_mut(&home).unwrap().is_capital = false;
    assert_eq!(
        play(&mut g, &mut ai, &plan, 130..=160, &[]),
        None,
        "no capital"
    );

    let (mut g, ai, mut plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    g.at_war.clear();
    plan.strategy = GrandStrategy::Expansion;
    assert_eq!(play(&mut g, &mut ai, &plan, 130..=160, &[]), None, "peace");

    let (mut g, _, plan) = walled_duel(70.0);
    let mut ai = armed(AdvancedAi::targeting(VictoryTarget::Science));
    for turn in 130..=160 {
        g.turn = turn;
        ai.plan = Some(plan.clone());
        ai.play_a_hopeless_duel_for_score(&g, 0);
    }
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// Playing Score, the seat returns to Domination when the watched walls can
/// be taken (a Trebuchet with Military Engineering) or our capital is lost.
#[cfg(any())]
fn the_walls_opening_or_the_capital_falling_returns_the_conquest() {
    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    assert_eq!(play(&mut g, &mut ai, &plan, 130..=160, &[]), Some(140));
    g.turn = 141;
    g.players[0]
        .techs
        .insert(crate::name!("military_engineering"));
    ai.play_a_hopeless_duel_for_score(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
    assert_eq!(ai.hopeless_duel_watch, None);
    assert_eq!(ai.hopeless_duel_reads, None);

    let (mut g, ai, plan) = walled_duel(70.0);
    let mut ai = armed(ai);
    assert_eq!(play(&mut g, &mut ai, &plan, 130..=160, &[]), Some(140));
    g.turn = 141;
    let home = g.player_city_ids(0)[0];
    g.cities.get_mut(&home).unwrap().is_capital = false;
    ai.play_a_hopeless_duel_for_score(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
}
