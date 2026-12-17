use super::super::objective_board::{ObjectiveKey, TaskForce};
use super::*;
use crate::game::Action;
use std::sync::Arc;

/// One founded capital `surplus` Amenities from Content, a Warrior three
/// tiles out, no other unit, Retainers slotted.
fn short_capital(surplus: i64) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_783, 250, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let cid = g.player_city_ids(0)[0];
    let home = g.cities[&cid].pos;
    let base = g.city_amenity_surplus(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, surplus - base);
    let post = g
        .map
        .tiles
        .values()
        .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|tile| tile.pos)
        .filter(|pos| g.wdist(*pos, home) == 3)
        .min()
        .expect("fixture: land three tiles from the capital");
    let warrior = g.spawn_test_unit("warrior", 0, post);
    g.players[0].policies.insert(crate::name!("retainers"));
    assert!(g.policy_effect(0, "garrison_amenity") > 0.0);
    (g, cid, warrior)
}

/// The Retainers walk under it, and this gene when `gene`.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_retainers_garrison_the_short_cities();
    if gene {}
    ai
}

/// Put `uid` alone in force 7 of `domain`, keyed `key`, and return the
/// group the unit mover reads.
fn enlist(
    ai: &mut AdvancedAi,
    g: &Game,
    uid: u32,
    key: ObjectiveKey,
    domain: ForceDomain,
) -> ForceGroup {
    let pos = g.units[&uid].pos;
    ai.objective_board_state.forces.push(TaskForce {
        id: 7,
        objective_key: key,
        domain,
        units: vec![uid],
        rally: pos,
        doctrine_state: ForcePosture::Hold,
        aimed_at: pos,
        formed: g.turn,
    });
    ForceGroup {
        id: 7,
        domain,
        units: vec![uid],
        anchor: pos,
        objective: pos,
        focus_target: None,
        posture: ForcePosture::Hold,
        readiness: 0.0,
        local_strength_ratio: 3.0,
    }
}
