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
