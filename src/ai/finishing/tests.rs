//! Tests for protecting a capital defender without turning off safe finishes.

use super::*;
use crate::doctrine::{build, position};
use crate::game::Game;
use crate::hex::offset_to_axial;
use std::collections::BTreeMap;
use std::sync::Arc;

fn damaged_capital() -> (Game, u32, u32, u32, u32) {
    let mut g = build(position("the_reserve").unwrap(), 3).unwrap();
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    assert!(g.is_at_war(0, 1));
    let home = g.found_city_for(0, offset_to_axial(5, 7), None);
    g.cities.get_mut(&home).unwrap().wall_hp = 6;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(home, 100);
    let knight = g.spawn_unit("knight", 0, offset_to_axial(6, 7));
    let bait = g.spawn_unit("man_at_arms", 1, offset_to_axial(10, 7));
    g.units.get_mut(&bait).unwrap().hp = 2;
    let reply = g.spawn_unit("modern_armor", 1, offset_to_axial(11, 7));
    (g, home, knight, bait, reply)
}

fn volunteer(g: &Game, knight: u32, bait: u32) -> FinishingCandidate {
    let candidate = live_finishing_candidates(
        g,
        0,
        bait,
        &BTreeMap::from([(knight, 10)]),
        &BTreeSet::new(),
    )
    .into_iter()
    .next()
    .expect("the approaching Knight can finish the wounded unit");
    assert!(candidate.kills && !candidate.ranged);
    candidate
}

#[cfg(any())]
fn doomed_charge_cannot_spend_the_capital_guard() {
    let (mut g, _, knight, bait, _) = damaged_capital();
    let candidate = volunteer(&g, knight, bait);
    assert!(leaves_damaged_capital(&g, 0, bait, &candidate));
    let ai = crate::ai::AdvancedAi::new();
    assert!(ai.live_finishing_actions_survive(&g, 0, &candidate.simulation));
    let result = finish_live_war_units(&mut g, 0, &BTreeMap::from([(knight, 10)]));
    assert_eq!(result.survival_rejections, 1);
    assert!(result.actions.is_empty());
    assert!(g.units.contains_key(&bait));
    assert_eq!(g.units[&knight].pos, offset_to_axial(6, 7));
}

#[cfg(any())]
fn the_same_long_charge_still_works_when_reply_cannot_kill_it() {
    let (mut g, _, knight, bait, reply) = damaged_capital();
    g.remove_unit(reply);
    let candidate = volunteer(&g, knight, bait);
    assert!(leaves_damaged_capital(&g, 0, bait, &candidate));
    let result = finish_live_war_units(&mut g, 0, &BTreeMap::from([(knight, 10)]));
    assert_eq!(result.targets, 1);
    assert!(!g.units.contains_key(&bait));
}

#[cfg(any())]
fn undamaged_homes_and_counterattacks_inside_the_defense_keep_the_old_policy() {
    let (mut g, home, knight, bait, _) = damaged_capital();
    let candidate = volunteer(&g, knight, bait);
    g.cities.get_mut(&home).unwrap().wall_hp = 100;
    assert!(!leaves_damaged_capital(&g, 0, bait, &candidate));
    g.cities.get_mut(&home).unwrap().wall_hp = 6;
    g.relocate(bait, offset_to_axial(8, 7));
    let nearby = volunteer(&g, knight, bait);
    assert!(!leaves_damaged_capital(&g, 0, bait, &nearby));
    g.cities.get_mut(&home).unwrap().wall_hp = 100;
    let result = finish_live_war_units(&mut g, 0, &BTreeMap::from([(knight, 10)]));
    assert_eq!(result.targets, 1);
}

#[cfg(any())]
fn melee_garrison_stays_in_threatened_city_centre_during_finishing() {
    let mut g = build(position("the_reserve").unwrap(), 3).unwrap();
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    let city_pos = offset_to_axial(5, 7);
    g.found_city_for(0, city_pos, None);
    let garrison = g.spawn_unit("swordsman", 0, city_pos);
    let bait = g.spawn_unit("warrior", 1, offset_to_axial(6, 7));
    g.units.get_mut(&bait).unwrap().hp = 5;
    // A second hostile stands within 3 tiles of the city.
    let threat = g.spawn_unit("knight", 1, offset_to_axial(7, 7));

    let result = finish_live_war_units(&mut g, 0, &BTreeMap::from([(garrison, 10)]));
    assert!(
        result.actions.is_empty(),
        "melee garrison must not vacate a threatened city centre on a turn-start finish"
    );
    assert_eq!(g.units[&garrison].pos, city_pos);
    assert!(g.units.contains_key(&bait));

    // Once the other hostile is gone, clearing the lone raider is allowed.
    g.remove_unit(threat);
    let result = finish_live_war_units(&mut g, 0, &BTreeMap::from([(garrison, 10)]));
    assert_eq!(result.targets, 1);
    assert!(!g.units.contains_key(&bait));
}

#[cfg(any())]
fn survival_rejection_falls_back_to_safe_ranged_finisher() {
    let (mut g, _, knight, bait, _) = damaged_capital();
    // Add a safe archer two tiles behind the bait (cannot be reached by the
    // modern armor reply at (11,7) or stands out of range behind a mountain wall).
    let archer_pos = offset_to_axial(8, 7);
    let archer = g.spawn_unit("archer", 0, archer_pos);
    // Wall off the approach to the archer so only the knight's advance onto
    // (10,7) is lethal while the archer's ranged shot from (8,7) is safe.
    for pos in g.nbrs(archer_pos) {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    let mut ai = crate::ai::AdvancedAi::new();
    ai.enable_doomed_blow_veto();
    let result = finish_live_war_units_excluding(
        &mut g,
        0,
        &BTreeMap::from([(knight, 10), (archer, 20)]),
        &BTreeSet::new(),
        &ai,
    );
    assert_eq!(
        result.targets, 1,
        "safe archer should still finish the bait when the knight's advance is vetoed"
    );
    assert!(!g.units.contains_key(&bait));
    assert_eq!(g.units[&knight].pos, offset_to_axial(6, 7));
}

#[cfg(any())]
fn wounded_siege_engine_at_walls_is_finished_ahead_of_low_hp_scout() {
    let mut g = build(position("the_reserve").unwrap(), 3).unwrap();
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    let home = g.found_city_for(0, offset_to_axial(5, 7), None);
    g.cities.get_mut(&home).unwrap().wall_hp = 100;
    let archer = g.spawn_unit("crossbowman", 0, offset_to_axial(5, 7));
    let scout = g.spawn_unit("scout", 1, offset_to_axial(6, 7));
    g.units.get_mut(&scout).unwrap().hp = 5;
    let catapult = g.spawn_unit("catapult", 1, offset_to_axial(7, 7));
    g.units.get_mut(&catapult).unwrap().hp = 15;

    let result = finish_live_war_units(&mut g, 0, &BTreeMap::from([(archer, 10)]));
    assert_eq!(result.targets, 1);
    assert!(
        !g.units.contains_key(&catapult),
        "single shooter should finish the wounded siege engine at the walls before the 5-HP scout"
    );
    assert!(g.units.contains_key(&scout));
}
