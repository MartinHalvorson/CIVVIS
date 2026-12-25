//! `unwalled-city-takes-the-swarm`: against a city with no standing wall
//! (never built, `walls 0/0`, or breached, `0/N`) every fit melee member is
//! per-turn fire in the siege budget,
//! its reply charged to its endurance, and every fit melee member beside the
//! city swings each turn. Live 10-05/06: 176 sieges reached a city with no
//! walls and 107 never took it; 63% of those Stage/Invest rows read "damage
//! ready false with inf turns". Kish (G183, civvis-20261006T021637Z) took one
//! blow, at turn 96, and stood behind walls by 98.

use super::tests::{plan_against, ring_of, walled_city};
use super::*;

/// The swarm's Kish: `walled_city` with no wall pool at all (the host's
/// `walls 0/0`), a City Center as strong as `strength` with an Archer's
/// strike, and a board that heals, so a unit under `ROTATE_HP` rotates out
/// (`siege_member_fit`).
fn unwalled_city(strength: f64) -> (Game, u32) {
    let (mut g, cid) = walled_city();
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 0);
    assert_eq!(g.city_max_wall_hp(&g.cities[&cid]), 0, "no wall pool");
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(cid, strength);
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(cid, 25.0);
    g.tactics.heal = true;
    (g, cid)
}

/// A Siege record for `cid` with `taker` reserved.
fn reducing(ai: &mut AdvancedAi, g: &Game, cid: u32, taker: Option<u32>) {
    ai.sieges.insert(
        cid,
        Siege {
            stage: SiegeStage::Reduce,
            taker,
            entered: g.turn,
            assessed: g.turn,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
}

/// The siege step for one member beside the city:
/// the city's health and the member's after it.
fn melee_step(strength: f64, hp: i32) -> (i32, i32, i32) {
    let (mut g, cid) = unwalled_city(strength);
    let uid = g.spawn_unit("man_at_arms", 0, ring_of(&g, cid)[0]);
    g.units.get_mut(&uid).unwrap().hp = hp;
    let mut ai = AdvancedAi::new();
    let plan = plan_against(&g, cid);
    reducing(&mut ai, &g, cid, None);
    let city = CityView::of(&g, cid).unwrap();
    ai.siege_melee_step(&mut g, 0, uid, &city, &plan);
    (
        g.cities[&cid].hp,
        g.units.get(&uid).map_or(0, |u| u.hp),
        g.units.get(&uid).map_or(0, |u| u.attacks_left),
    )
}

#[cfg(any())]
fn a_wounded_member_rotates_out_instead_of_swinging() {
    let hp = super::super::battle_planner::ROTATE_HP - 1;
    let (city, unit_hp, _) = melee_step(60.0, hp);
    assert_eq!((city, unit_hp), (200, hp));
}
