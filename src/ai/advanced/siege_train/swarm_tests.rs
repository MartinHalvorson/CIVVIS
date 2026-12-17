//! `unwalled-city-takes-the-swarm`: against a city with no standing wall
//! (never built, `walls 0/0`, or breached, `0/N`) every fit melee member is
//! per-turn fire in the siege budget,
//! its reply charged to its endurance, and every fit melee member beside the
//! city swings each turn. Live 10-05/06: 176 sieges reached a city with no
//! walls and 107 never took it; 63% of those Stage/Invest rows read "damage
//! ready false with inf turns". Kish (G183, civvis-20261006T021637Z) took one
//! blow, at turn 96, and stood behind walls by 98.

use super::tests::{at_distance, plan_against, ring_of, walled_city};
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

/// The deployed budget (`siege-budget-counts-what-fires`), with or without
/// the gene.
fn budgeting(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_siege_budget_counts_what_fires();
    ai.enable_siege_positive_damage_budget();
    if gene {}
    ai
}

/// Three Men-at-Arms three tiles out: in the budget's radius, off the ring,
/// so the ring stays open and the city heals.
fn melee_train(g: &mut Game, cid: u32, hp: i32) -> Vec<u32> {
    let force: Vec<u32> = at_distance(g, cid, 3)
        .into_iter()
        .take(3)
        .map(|pos| g.spawn_unit("man_at_arms", 0, pos))
        .collect();
    assert_eq!(force.len(), 3);
    for uid in &force {
        g.units.get_mut(uid).unwrap().hp = hp;
    }
    let (sealed, ring) = ring_state(g, cid);
    assert!(sealed < ring, "fixture: the ring is open ({sealed}/{ring})");
    force
}

/// A city whose walls (a 200 pool) the train has breached to 0, at `hp`.
fn breached_city(strength: f64, hp: i32) -> (Game, u32) {
    let (mut g, cid) = unwalled_city(strength);
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 200);
    g.cities.get_mut(&cid).unwrap().hp = hp;
    let city = CityView::of(&g, cid).unwrap();
    assert_eq!((city.wall_hp, city.wall_max), (0, 200), "walls 0/200");
    (g, cid)
}

#[test]
fn a_walled_city_budgets_the_same_with_the_gene() {
    // Standing walls, whole or nearly down, keep the shipped budget.
    for wall in [100, 10] {
        let (mut g, cid) = walled_city();
        g.tactics.heal = true;
        g.cities.get_mut(&cid).unwrap().wall_hp = wall;
        assert!(g.city_max_wall_hp(&g.cities[&cid]) > 0);
        let mut force = melee_train(&mut g, cid, 100);
        force.push(g.spawn_unit("catapult", 0, at_distance(&g, cid, 2)[0]));
        let off = budgeting(false).conversion_siege_budget(&g, 0, cid, &force);
        let on = budgeting(true).conversion_siege_budget(&g, 0, cid, &force);
        assert!(off.is_some(), "walls {wall}: the city is budgeted");
        assert_eq!(
            off.map(|(turns, endurance)| (turns.to_bits(), endurance.to_bits())),
            on.map(|(turns, endurance)| (turns.to_bits(), endurance.to_bits())),
            "walls {wall}: a standing wall keeps the shipped budget"
        );
    }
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

/// The siege step for one member beside the city, with or without the gene:
/// the city's health and the member's after it.
fn melee_step(gene: bool, strength: f64, hp: i32) -> (i32, i32, i32) {
    let (mut g, cid) = unwalled_city(strength);
    let uid = g.spawn_unit("man_at_arms", 0, ring_of(&g, cid)[0]);
    g.units.get_mut(&uid).unwrap().hp = hp;
    let mut ai = AdvancedAi::new();
    if gene {}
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

#[test]
fn a_wounded_member_rotates_out_instead_of_swinging() {
    let hp = super::super::battle_planner::ROTATE_HP - 1;
    let (city, unit_hp, _) = melee_step(true, 60.0, hp);
    assert_eq!((city, unit_hp), (200, hp));
}

/// The doctrine's turn for every unit of `pid`, looped while it acts.
fn play(ai: &mut AdvancedAi, g: &mut Game, pid: usize, plan: &StrategicPlan) {
    ai.rebuild_force_groups(g, pid, plan);
    let mut ids = g.player_unit_ids(pid);
    ids.sort_unstable();
    for uid in ids {
        for _ in 0..8 {
            if !g.units.contains_key(&uid) || g.units[&uid].moves_left <= 0.0 {
                break;
            }
            if ai.force_groups_dirty {
                ai.rebuild_force_groups(g, pid, plan);
                ai.force_groups_dirty = false;
            }
            match ai.siege_doctrine_step(g, pid, uid, plan) {
                Some(true) => {}
                _ => break,
            }
        }
    }
}

/// Flat open grassland for six tiles round the city, so a member's reach
/// reads its moves alone.
fn open_ground(g: &mut Game, cid: u32) {
    let city = g.cities[&cid].pos;
    for pos in g.wdisk(city, 6) {
        if pos == city {
            continue;
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
}
