use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn midgame_deterrence_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("deterrence-holds-through-midgame-window", |ai| {
        ai.deterrence_holds_through_midgame_window
    });
}

fn midgame_threat_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 78_101, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let cid = g.found_city_for(0, (6, 6), None);
    let _rival_cid = g.found_city_for(1, (14, 6), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].techs.insert(name!("archery"));
    g.players[0].techs.insert(name!("machinery"));
    g.players[0].gold_per_turn = 25.0;
    g.cities.get_mut(&cid).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 40.0,
            ..Default::default()
        },
    );
    // Give rival a dominant midgame army within border range.
    for pos in [(14, 7), (13, 6), (13, 7), (15, 6)] {
        g.spawn_test_unit("knight", 1, pos);
    }
    g.turn = g.standard_duration(150);
    (g, cid)
}

#[test]
fn midgame_deterrence_claims_ranged_defender_against_stronger_neighbor_and_frozen_stays_unchanged()
{
    let (mut g, cid) = midgame_threat_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_deterrence_holds_through_midgame_window();

    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    frozen.claim_midgame_deterrence_unit(&mut frozen_g, 0, &plan);
    assert!(frozen_g.cities[&cid].queue.is_empty());

    let plan = ai.assess(&g, 0);
    ai.claim_midgame_deterrence_unit(&mut g, 0, &plan);
    assert!(
        matches!(
            g.cities[&cid].queue.first(),
            Some(Item::Unit { unit }) if unit.as_str() == "crossbowman"
        ),
        "expected crossbowman deterrent, got {:?}",
        g.cities[&cid].queue.first()
    );
}

#[test]
fn midgame_deterrence_spares_campus_and_stands_down_before_t120() {
    let (mut g, cid) = midgame_threat_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_deterrence_holds_through_midgame_window();

    // Before standard turn 120, early deterrence handles it; this rule stays idle.
    let mut early_g = g.clone();
    early_g.turn = early_g.standard_duration(60);
    let plan = ai.assess(&early_g, 0);
    ai.claim_midgame_deterrence_unit(&mut early_g, 0, &plan);
    assert!(early_g.cities[&cid].queue.is_empty());

    // Spares Campus head in midgame.
    g.players[0].techs.insert(name!("writing"));
    let campus = BasicAi::first_campus_item(&g, 0, cid).expect("campus");
    g.cities.get_mut(&cid).unwrap().queue = vec![campus.clone()];
    let plan = ai.assess(&g, 0);
    ai.claim_midgame_deterrence_unit(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&campus));
}
