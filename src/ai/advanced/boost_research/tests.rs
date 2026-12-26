use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::{AdvancedAi, GrandStrategy};
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::game::{Action, Game};
use crate::name;

#[test]
fn boost_first_research_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("boost-first-research", |ai| ai.boost_first_research);
}

#[test]
fn boost_wait_research_2_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("boost-wait-research-2", |ai| ai.boost_wait_research_2);
}

/// One founded capital and nothing else on the board.
fn capital_board(seed: u64) -> Game {
    let mut game = Game::new_full(1, 20, 14, seed, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    game
}

/// Off, the whole term is the flat credit the two value functions paid
/// before the genes existed — 28 for a boost in hand, nothing otherwise.
#[test]
fn every_gene_off_is_the_old_flat_credit_exactly() {
    let mut game = capital_board(53_001);
    let ai = AdvancedAi::new();
    assert_eq!(ai.boost_research_value(&game, 0, "masonry", true), 0.0);
    assert_eq!(
        ai.boost_research_value(&game, 0, "craftsmanship", false),
        0.0
    );
    game.players[0].boosted_techs.insert(name!("masonry"));
    game.players[0]
        .boosted_civics
        .insert(name!("craftsmanship"));
    assert_eq!(
        ai.boost_research_value(&game, 0, "masonry", true),
        BOOST_IN_HAND_FLAT_VALUE
    );
    assert_eq!(
        ai.boost_research_value(&game, 0, "craftsmanship", false),
        BOOST_IN_HAND_FLAT_VALUE
    );
}

/// Put the capital on a chosen research rate.
fn set_science(game: &mut Game, science: f64) {
    let cid = game.player_city_ids(0)[0];
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            science,
            ..Default::default()
        },
    );
}

/// `boost-first-research` multiplies the finished score by exactly what
/// the discount buys under the function's own `sqrt(cost)` divisor, and
/// leaves an unboosted node alone.
#[test]
fn a_boost_in_hand_scales_the_score_by_what_the_discount_buys() {
    let mut game = capital_board(53_002);
    game.players[0].boosted_techs.insert(name!("masonry"));
    game.players[0]
        .boosted_civics
        .insert(name!("craftsmanship"));
    let plain = AdvancedAi::new();
    let mut ai = AdvancedAi::new();
    ai.enable_boost_first_research();
    let strategy = GrandStrategy::Expansion;
    let expected = 1.0 / (1.0f64 - 0.4).sqrt();
    for (node, techs) in [("masonry", true), ("craftsmanship", false)] {
        let off = if techs {
            plain.tech_value(&game, 0, node, strategy)
        } else {
            plain.civic_value(&game, 0, node, strategy)
        };
        let on = if techs {
            ai.tech_value(&game, 0, node, strategy)
        } else {
            ai.civic_value(&game, 0, node, strategy)
        };
        assert!(off > 0.0);
        assert!(
            (on / off - expected).abs() < 1e-9,
            "{node} scaled by {} where the 40% discount buys {expected}",
            on / off
        );
    }
    // A node whose boost is not in hand is untouched, whatever its cost.
    for node in ["pottery", "mining", "irrigation"] {
        assert_eq!(
            ai.tech_value(&game, 0, node, strategy),
            plain.tech_value(&game, 0, node, strategy),
            "{node} has no boost in hand and must not move"
        );
    }
}

/// The multiplier is a ratio, not a lump: a boosted node that unlocks
/// nothing still loses to an unboosted node that unlocks something. This
/// is the property the additive first cut did not have, and the reason its
/// probe resolved a score-share loss.
#[test]
fn a_boosted_node_that_unlocks_nothing_does_not_outrank_a_useful_one() {
    let mut game = capital_board(53_011);
    set_science(&mut game, 3.0);
    let strategy = GrandStrategy::Expansion;
    let plain = AdvancedAi::new();
    let mut ai = AdvancedAi::new();
    ai.enable_boost_first_research();
    // The two ends of the opening tree by plain merit.
    let available = game.available_techs(0);
    let best = *available
        .iter()
        .max_by(|a, b| {
            plain
                .tech_value(&game, 0, a, strategy)
                .chip_cmp(&plain.tech_value(&game, 0, b, strategy))
        })
        .expect("the opening tree offers something");
    let worst = *available
        .iter()
        .filter(|tech| **tech != best)
        .min_by(|a, b| {
            plain
                .tech_value(&game, 0, a, strategy)
                .chip_cmp(&plain.tech_value(&game, 0, b, strategy))
        })
        .expect("and something else");
    let gap =
        plain.tech_value(&game, 0, &best, strategy) / plain.tech_value(&game, 0, &worst, strategy);
    assert!(
        gap > BOOST_SCALE_CAP,
        "the opening tree spreads wider than the cap ({gap} > {BOOST_SCALE_CAP}), \
             so this test can tell a ratio from a lump"
    );
    game.players[0].boosted_techs.insert(Name::new(&worst));
    assert!(
        ai.tech_value(&game, 0, &best, strategy) > ai.tech_value(&game, 0, &worst, strategy),
        "boosting {worst} must not lift it over {best}"
    );
}

/// The cap: no inspiration is allowed to make a node worth several of its
/// neighbours, which is the additive mistake in another costume.
#[test]
fn the_scale_is_capped() {
    let mut game = capital_board(53_003);
    let mut ai = AdvancedAi::new();
    ai.enable_boost_first_research();
    for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
        game.players[0].boosted_techs.insert(tech);
    }
    for civic in game.rules.civics.keys().copied().collect::<Vec<_>>() {
        game.players[0].boosted_civics.insert(civic);
    }
    for tech in game.rules.techs.keys() {
        let scale = ai.boost_in_hand_scale(&game, 0, tech.as_str(), true);
        assert!(
            (1.0..=BOOST_SCALE_CAP).contains(&scale),
            "{tech} scales by {scale}"
        );
    }
    for civic in game.rules.civics.keys() {
        let scale = ai.boost_in_hand_scale(&game, 0, civic.as_str(), false);
        assert!(
            (1.0..=BOOST_SCALE_CAP).contains(&scale),
            "{civic} scales by {scale}"
        );
    }
}

/// The wait keeps only the high-confidence edge: a short node and the
/// final outstanding trigger step, with a small penalty that breaks a
/// close choice instead of vetoing useful research.
#[test]
fn boost_wait_research_2_is_a_short_final_step_tiebreak() {
    let mut game = capital_board(53_014);
    let mut v2 = AdvancedAi::new();
    v2.enable_boost_wait_research_2();
    let cost = game.tech_cost("engineering");
    set_science(&mut game, cost);

    assert_eq!(
        v2.boost_research_value(&game, 0, "engineering", true),
        0.0,
        "a merely buildable Wall does not delay Engineering"
    );
    let capital = game.player_city_ids(0)[0];
    game.cities.get_mut(&capital).unwrap().queue = vec![Item::Building {
        building: name!("walls"),
    }];
    game.turn += 1;
    let v2_penalty = v2.boost_research_value(&game, 0, "engineering", true);
    assert!(v2_penalty < 0.0, "the queued final Wall can justify a wait");
    assert!(
        v2_penalty.abs() <= BOOST_TURNS_CAP * BOOST_TURN_VALUE * BOOST_WAIT_V2_FACTOR,
        "a tie-break, never a veto: {v2_penalty}"
    );

    set_science(&mut game, cost / (BOOST_WAIT_V2_HORIZON_TURNS * 2.0));
    assert_eq!(
        v2.boost_research_value(&game, 0, "engineering", true),
        0.0,
        "a node outside v2's short window keeps its place"
    );
}

/// A boost already in hand is never waited for — there is nothing left to
/// earn, and the node should be taken now.
#[test]
fn a_boost_in_hand_is_never_waited_for() {
    let mut game = capital_board(53_005);
    game.players[0].techs.insert(name!("mining"));
    game.players[0].boosted_techs.insert(name!("masonry"));
    let mut waiting = AdvancedAi::new();
    waiting.enable_boost_wait_research_2();
    let capital = game.player_city_ids(0)[0];
    let rich = crate::rules::Yields {
        science: game.tech_cost("masonry"),
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(capital, rich);
    assert_eq!(
        waiting.boost_research_value(&game, 0, "masonry", true),
        BOOST_IN_HAND_FLAT_VALUE
    );
}

/// The whole point, on the real argmax: among nodes the plain function
/// ranks within the multiplier of each other, the boosted one wins.
#[test]
fn the_research_pick_prefers_a_boost_it_already_holds() {
    let mut game = capital_board(53_009);
    // Diplomacy, not Expansion: the property needs a runner-up inside the
    // gene's discount yet beyond the flat boost credit, and the opening
    // values barely move with the map. Once the lookahead stopped counting
    // other civilizations' unique units, Expansion's Mining/Animal
    // Husbandry gap (39.0/33.8) fell under the flat credit on every seed
    // from 53,000 to 53,200; Diplomacy's (ratio 1.25) holds on all of them.
    let strategy = GrandStrategy::Diplomacy;
    let plain = AdvancedAi::new();
    let mut ai = AdvancedAi::new();
    ai.enable_boost_first_research();
    let argmax = |ai: &AdvancedAi, game: &Game| {
        game.available_techs(0)
            .into_iter()
            .max_by(|a, b| {
                ai.tech_value(game, 0, a, strategy)
                    .partial_cmp(&ai.tech_value(game, 0, b, strategy))
                    .unwrap()
                    .then_with(|| b.cmp(a))
            })
            .expect("the opening tree offers something")
    };
    let before = argmax(&plain, &game);
    // The runner-up, boosted, takes the slot: it is inside the ratio.
    let runner_up = game
        .available_techs(0)
        .into_iter()
        .filter(|tech| *tech != before)
        .max_by(|a, b| {
            plain
                .tech_value(&game, 0, a, strategy)
                .partial_cmp(&plain.tech_value(&game, 0, b, strategy))
                .unwrap()
                .then_with(|| b.cmp(a))
        })
        .expect("and a runner-up");
    let ratio = plain.tech_value(&game, 0, &before, strategy)
        / plain.tech_value(&game, 0, &runner_up, strategy);
    assert!(
        ratio < 1.0 / (1.0f64 - 0.4).sqrt(),
        "the runner-up is within the discount ({ratio}), so boosting it should win"
    );
    game.players[0].boosted_techs.insert(runner_up);
    assert_eq!(
        argmax(&ai, &game),
        runner_up,
        "the boost in hand takes the slot from {before}"
    );
    assert_eq!(
        argmax(&plain, &game),
        before,
        "and the gene off leaves the old pick alone"
    );
}
