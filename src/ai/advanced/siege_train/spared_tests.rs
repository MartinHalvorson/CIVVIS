//! `unwalled-city-spares-the-train`: a city with no standing wall cannot
//! strike (`Game::city_can_strike`), so the siege's entry reads charge the
//! train's endurance none of its fire unless a walled Encampment shoots in
//! its place. Over the 10-13 Immortal control runs 21 objectives stood
//! unwalled at full health during a muster, a shooter in range on 2, and 30
//! of the 70 muster holds read a finite budget short of an endurance charged
//! a strike at the owner's best ranged strength.

use super::tests::{at_distance, plan_against, walled_city};
use super::*;

/// `walled_city` with no wall pool (the host's `walls 0/0`), a City Center
/// of 30, the owner's best shooter at 40, at war on open grassland.
fn open_city() -> (Game, u32) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        if tile.pos != city {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    g.map_script = crate::setup::MapScript::Pangaea;
    g.turn = 30;
    g.at_war.insert((0, 1));
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 0);
    assert_eq!(g.city_max_wall_hp(&g.cities[&cid]), 0, "no wall pool");
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(cid, 30.0);
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(cid, 40.0);
    // A train mustered out of sight reads the city as last seen.
    if let Some(memory) = g.players[0].remembered_cities.get_mut(&cid) {
        memory.wall_hp = 0;
    }
    (g, cid)
}

/// The deployed budget, with or without the gene.
fn entry_reader(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_siege_budget_counts_what_fires();
    ai.enable_siege_positive_damage_budget();
    if gene {}
    ai
}

/// Two Crossbowmen at range and a Man-at-Arms to take the city.
fn fire_train(g: &mut Game, cid: u32, shooters_at: i32, taker_at: i32) -> Vec<u32> {
    let mut force: Vec<u32> = at_distance(g, cid, shooters_at)
        .into_iter()
        .take(2)
        .map(|pos| g.spawn_unit("crossbowman", 0, pos))
        .collect();
    force.push(g.spawn_unit("man_at_arms", 0, at_distance(g, cid, taker_at)[0]));
    assert_eq!(force.len(), 3);
    force
}

#[test]
fn a_walled_city_reads_the_shipped_entry_budget() {
    let (mut g, cid) = walled_city();
    g.at_war.insert((0, 1));
    assert!(g.cities[&cid].wall_hp > 0, "fixture: walls stand");
    let force = fire_train(&mut g, cid, 2, 3);
    let shipped = entry_reader(false).conversion_siege_entry_budget(&g, 0, cid, &force, 5);
    assert!(shipped.is_some());
    let on = entry_reader(true);
    assert_eq!(
        on.conversion_siege_entry_budget(&g, 0, cid, &force, 5),
        shipped
    );
    assert_eq!(
        on.conversion_siege_ready(&g, 0, cid, &force),
        entry_reader(false).conversion_siege_ready(&g, 0, cid, &force)
    );
}

/// The train mustered seven tiles out, in a force group, the siege in Stage.
fn mustered(gene: bool) -> (Game, u32, AdvancedAi, ForceGroup, StrategicPlan) {
    let (mut g, cid) = open_city();
    let units = fire_train(&mut g, cid, 7, 7);
    let city = g.cities[&cid].pos;
    let group = ForceGroup {
        id: units[0],
        domain: ForceDomain::Land,
        units: units.clone(),
        anchor: g.units[&units[0]].pos,
        objective: city,
        focus_target: None,
        posture: super::super::ForcePosture::Advance,
        readiness: 1.0,
        local_strength_ratio: 2.0,
    };
    let plan = plan_against(&g, cid);
    let mut ai = entry_reader(gene);
    ai.enable_siege_train();
    ai.enable_siege_needs_a_breaker();
    ai.enable_stage_musters_out_of_reach();
    ai.force_groups.push(group.clone());
    ai.sieges.insert(
        cid,
        Siege {
            stage: SiegeStage::Stage,
            taker: None,
            entered: 29,
            assessed: 29,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    (g, cid, ai, group, plan)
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
