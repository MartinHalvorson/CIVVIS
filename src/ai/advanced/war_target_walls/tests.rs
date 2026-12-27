//! `war-target-prices-the-walls`: see the module notes.

use super::*;
use crate::ai::advanced::{ForceDomain, ForceGroup, GrandStrategy, StrategicPlan};
use crate::hex::offset_to_axial;
use std::sync::Arc;

/// Us at peace with two met rivals on open grassland, both capitals eight
/// tiles out: player 1's behind Urban Defenses (400 walls, strength 100),
/// player 2's behind Ancient Walls (100, strength 60). We field one Bombard
/// and a scout beside each capital.
fn two_capitals() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(3, 44, 26, 113_150, 650, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let ours = g.found_city_for(0, offset_to_axial(10, 12), None);
    let walled = g.found_city_for(1, offset_to_axial(18, 12), None);
    let open = g.found_city_for(2, offset_to_axial(10, 20), None);
    assert!(g.cities[&walled].is_capital && g.cities[&open].is_capital);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.cities.get_mut(&walled).unwrap().wall_hp = 400;
    g.cities.get_mut(&open).unwrap().wall_hp = 100;
    let strength = Arc::make_mut(&mut g.observed_city_strength);
    strength.insert(walled, 100.0);
    strength.insert(open, 60.0);
    let home = g.cities[&ours].pos;
    g.spawn_test_unit("bombard", 0, home);
    for cid in [walled, open] {
        let beside = g
            .nbrs(g.cities[&cid].pos)
            .into_iter()
            .min()
            .expect("a neighbour");
        g.spawn_test_unit("scout", 0, beside);
    }
    g.turn = 120;
    g.current = 0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_war_target_prices_the_walls();
    (g, ai, walled, open)
}

#[cfg(any())]
fn a_breachable_near_capital_beats_a_near_walled_one() {
    let (g, ai, walled, open) = two_capitals();
    let land = AdvancedAi::land_steps_from_our_cities(&g, 0);
    let guns = AdvancedAi::fielded_siege_guns(&g, 0);
    let behind = ai
        .capital_capture_estimate(&g, 0, walled, &land, guns)
        .unwrap();
    let ahead = ai
        .capital_capture_estimate(&g, 0, open, &land, guns)
        .unwrap();
    assert!(
        behind.hit >= WALL_PRICE_MIN_HIT && behind.breach > 60.0,
        "a Bombard against 400 walls at 100: {behind:?}"
    );
    assert!(ahead.turns() < 10.0, "100 walls at 60: {ahead:?}");
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), Some(2));
    assert_eq!(
        ai.wall_priced_war_target(&g, 0, Some(2)),
        None,
        "the default already names it"
    );
}

#[cfg(any())]
fn a_slow_breach_never_wins_even_against_an_unknown_default() {
    let (mut g, ai, _, open) = two_capitals();
    assert_eq!(ai.wall_priced_war_target(&g, 0, None), Some(2));
    g.cities.get_mut(&open).unwrap().wall_hp = 400;
    Arc::make_mut(&mut g.observed_city_strength).insert(open, 100.0);
    assert_eq!(
        ai.wall_priced_war_target(&g, 0, None),
        None,
        "Urban Defenses at a Bombard's blow ask more than {WALL_PRICE_BREACH_MAX} turns"
    );
}

#[cfg(any())]
fn a_victory_counter_keeps_precedence_over_the_walls() {
    let (mut g, mut ai, _, _) = two_capitals();
    // Player 1, behind 400 walls, converts the world: the religious counter.
    g.players[1].religion = Some("islam".to_string());
    for city in g.cities.values_mut() {
        city.pressure.clear();
        city.pressure.insert("islam".to_string(), 10_000.0);
    }
    ai.deny_leaders = true;
    ai.deny_while_targeted = true;
    assert_eq!(
        ai.actionable_victory_denial(&g, 0).map(|(rival, _)| rival),
        Some(1),
        "fixture: the counter names the walled rival"
    );
    assert_eq!(
        ai.wall_priced_war_target(&g, 0, Some(1)),
        Some(2),
        "the walls alone would name the open capital"
    );
    assert_eq!(ai.assess(&g, 0).target_player, Some(1));
}

#[cfg(any())]
fn a_mustered_train_or_an_invested_siege_keeps_its_war() {
    let (mut g, mut ai, walled, _) = two_capitals();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(walled),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    });
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), Some(2));
    let near = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| g.wdist(*pos, g.cities[&walled].pos) == MUSTER_BREACH_FAR)
        .unwrap();
    let soldier = g.spawn_test_unit("warrior", 0, near);
    assert_eq!(
        ai.wall_priced_war_target(&g, 0, Some(1)),
        Some(2),
        "a body of ours near the objective is no train"
    );
    ai.force_groups.push(ForceGroup {
        id: soldier,
        domain: ForceDomain::Land,
        units: vec![soldier],
        anchor: near,
        objective: g.cities[&walled].pos,
        focus_target: None,
        posture: crate::ai::advanced::ForcePosture::Advance,
        readiness: 1.0,
        local_strength_ratio: 2.0,
    });
    assert_eq!(
        ai.wall_priced_war_target(&g, 0, Some(1)),
        None,
        "a train aimed at the plan's objective, a member within the muster radius"
    );
    ai.force_groups.clear();
    ai.sieges.insert(
        walled,
        super::super::siege_train::Siege {
            stage: SiegeStage::Invest,
            taker: None,
            entered: g.turn,
            assessed: g.turn,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    assert_eq!(
        ai.wall_priced_war_target(&g, 0, Some(1)),
        None,
        "an invested siege"
    );
}

/// The first reassessment after our denouncement can coincide with the
/// first legal Formal War. The elective frontier now names player 1. The
/// army, aimed at player 2, survives a fresh board without its force groups.
fn deployed_at_second_capital() -> (Game, AdvancedAi, u32, Vec<u32>) {
    let (mut g, mut ai, first, city) = two_capitals();
    let pos = g.cities[&city].pos;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
    let since = g.turn - g.standard_duration(5);
    g.players[0].denounced_since.insert(2, since);
    g.players[0].denounced_until.insert(2, g.turn + 20);
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(2),
        target_city: Some(city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: since,
    });
    let troops = ["infantry", "infantry", "bombard", "bombard"]
        .into_iter()
        .zip([(10, 17), (9, 17), (11, 17), (10, 16)])
        .map(|(kind, (x, y))| g.spawn_test_unit(kind, 0, offset_to_axial(x, y)))
        .collect();
    assert!(ai.force_groups.is_empty());
    assert!(g.formal_war_open(0, 2));
    assert!(ai.campaign_staged_for_war(&g, 0, 2, pos, true));
    assert!(ai.declaration_breaker_at_hand(&g, 0, city));
    // The new default can be taken at least as quickly by the wall clock.
    g.cities.get_mut(&first).unwrap().wall_hp = 0;
    (g, ai, city, troops)
}

#[cfg(any())]
fn a_changed_frontier_does_not_erase_the_muster_as_formal_war_opens() {
    let (mut g, mut ai, city, _) = deployed_at_second_capital();
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), Some(2));
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(2)), None);
    ai.disable_war_target_prices_the_walls();
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    ai.enable_war_target_prices_the_walls();
    g.peace_treaties.insert((0, 2), g.turn + 1);
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    g.peace_treaties.clear();
    g.players[0].friends_until.insert(2, g.turn + 1);
    g.players[2].friends_until.insert(0, g.turn + 1);
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    g.players[0].friends_until.clear();
    g.players[2].friends_until.clear();
    // A city under a third flag cannot prove a muster against its old owner.
    g.cities.get_mut(&city).unwrap().owner = 1;
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
}

#[cfg(any())]
fn the_denouncement_cannot_pin_an_army_or_replace_its_breakers() {
    let (mut g, mut ai, city, troops) = deployed_at_second_capital();
    let since = g.players[0].denounced_since[&2];
    g.players[0].denounced_since.insert(2, g.turn);
    assert!(!g.formal_war_open(0, 2));
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    g.players[0].denounced_since.insert(2, since);
    ai.plan.as_mut().unwrap().assessed_turn = g.turn;
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    ai.plan.as_mut().unwrap().assessed_turn = since;
    for &gun in &troops[2..] {
        g.remove_unit(gun);
    }
    assert!(!ai.declaration_breaker_at_hand(&g, 0, city));
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    g.cities.get_mut(&city).unwrap().wall_hp = 0;
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), Some(2));
    for &soldier in &troops[..2] {
        g.remove_unit(soldier);
    }
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
}

#[cfg(any())]
fn off_the_gene_changes_nothing() {
    let (g, mut ai, _, _) = two_capitals();
    ai.disable_war_target_prices_the_walls();
    assert_eq!(ai.wall_priced_war_target(&g, 0, Some(1)), None);
    let off = ai.assess(&g, 0).target_player;
    ai.enable_war_target_prices_the_walls();
    let on = ai.assess(&g, 0).target_player;
    assert!(
        off == on || on == Some(2),
        "the gene moves the plan only to the breachable capital: {off:?} -> {on:?}"
    );
}

/// The gene is a native opt-in, off in both controllers.
#[cfg(any())]
fn war_target_prices_the_walls_is_a_native_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "war-target-prices-the-walls",
        |ai| ai.war_target_prices_the_walls,
    );
}
