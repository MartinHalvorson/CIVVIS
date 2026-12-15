//! `reserve-marches-to-the-short-defence`: see
//! `objective_board/reserve_marches_to_the_short_defence.rs`.

use super::reserve_marches_to_the_short_defence::RESERVE_MARCH_REACH;
use super::tests::{at, flat_board, on};
use super::*;

struct Fixture {
    g: Game,
    rows: Vec<Objective>,
    forces: Vec<TaskForce>,
    assignment: BTreeMap<u32, usize>,
    facts: BTreeMap<u32, UnitFacts>,
    pool: Vec<u32>,
    guard: u32,
    near: u32,
    mid: u32,
    far: u32,
    scout: u32,
    besieger: u32,
}

/// Our city at (6, 8) with one warrior on it and a Defend row asking
/// `need` warriors' strength. The Reserve holds warriors 8, 10 and 14 tiles
/// off and a scout 7 off; a Siege force holds a warrior 9 off.
fn fixture(need: f64) -> Fixture {
    let mut g = flat_board(612_505, &[at(6, 8), at(30, 8)], false);
    let city = g.city_at(at(6, 8)).unwrap();
    let guard = g.spawn_test_unit("warrior", 0, at(6, 8));
    let near = g.spawn_test_unit("warrior", 0, at(14, 8));
    let mid = g.spawn_test_unit("warrior", 0, at(16, 8));
    let far = g.spawn_test_unit("warrior", 0, at(20, 8));
    let scout = g.spawn_test_unit("scout", 0, at(13, 8));
    let besieger = g.spawn_test_unit("warrior", 0, at(15, 8));
    let facts: BTreeMap<u32, UnitFacts> = g
        .units
        .values()
        .filter(|unit| unit.owner == 0)
        .map(|unit| (unit.id, UnitFacts::of(&g, unit.id)))
        .collect();
    let warrior = facts[&guard].strength;
    let defend = Objective {
        kind: ObjectiveKind::Defend,
        key: ObjectiveKey::Defend(city),
        at: at(6, 8),
        value: 500.0,
        requirement: ForceNeed {
            strength: need * warrior,
            ..ForceNeed::default()
        },
        deadline: Some(2),
        state: RowState::Open,
        depends_on: None,
        land: true,
        sea: false,
        label: "Home".to_string(),
        urgent: false,
    };
    let force = |id, key, units: Vec<u32>| TaskForce {
        id,
        objective_key: key,
        domain: ForceDomain::Land,
        units,
        rally: at(6, 8),
        doctrine_state: ForcePosture::Hold,
        aimed_at: at(6, 8),
        formed: g.turn,
    };
    let forces = vec![
        force(1, ObjectiveKey::Defend(city), vec![guard]),
        force(2, ObjectiveKey::Siege(9_999), vec![besieger]),
        force(3, ObjectiveKey::Reserve, vec![near, mid, far, scout]),
    ];
    let mut assignment = BTreeMap::new();
    for (index, force) in forces.iter().enumerate() {
        for uid in &force.units {
            assignment.insert(*uid, index);
        }
    }
    let mut pool: Vec<u32> = facts.keys().copied().collect();
    pool.sort_unstable();
    Fixture {
        g,
        rows: vec![defend],
        forces,
        assignment,
        facts,
        pool,
        guard,
        near,
        mid,
        far,
        scout,
        besieger,
    }
}

fn march(ai: &AdvancedAi, f: &mut Fixture) -> Vec<(String, usize)> {
    let mut next_id = 10;
    ai.reserve_marches_to_the_short_defence(
        &f.g,
        &f.rows,
        &f.pool,
        &f.facts,
        &mut f.forces,
        &mut f.assignment,
        &mut next_id,
    )
}

#[cfg(any())]
fn the_fixture_reads_as_intended() {
    let f = fixture(10.0);
    let home = at(6, 8);
    let d = |uid: u32| f.g.wdist(f.facts[&uid].pos, home);
    assert!(d(f.near) > THREAT_RELIEF_RADIUS && d(f.near) < d(f.mid));
    assert!(d(f.mid) <= RESERVE_MARCH_REACH);
    assert!(d(f.far) > RESERVE_MARCH_REACH);
    assert!(d(f.besieger) <= RESERVE_MARCH_REACH);
    assert!(f.facts[&f.scout].recon);
}

#[cfg(any())]
fn off_the_reserve_keeps_holding() {
    let mut f = fixture(10.0);
    let before = f.forces.clone();
    assert!(march(&on(), &mut f).is_empty());
    assert_eq!(f.forces, before);
}

#[cfg(any())]
fn a_short_defence_takes_the_reserve_within_reach_nearest_first() {
    let mut f = fixture(10.0);
    let mut ai = on();
    ai.enable_reserve_marches_to_the_short_defence();
    assert_eq!(march(&ai, &mut f), vec![("Home".to_string(), 2)]);
    assert_eq!(f.forces[0].units, vec![f.guard, f.near, f.mid]);
    // Beyond reach, a scout, and another row's soldier all stay.
    assert_eq!(f.forces[1].units, vec![f.besieger]);
    assert_eq!(f.forces[2].units, vec![f.far, f.scout]);
    assert_eq!(f.assignment[&f.near], 0);
    assert_eq!(f.assignment[&f.mid], 0);
}

#[cfg(any())]
fn the_march_stops_once_the_need_is_met() {
    // The guard plus one more meets a need of 1.5 warriors.
    let mut f = fixture(1.5);
    let mut ai = on();
    ai.enable_reserve_marches_to_the_short_defence();
    assert_eq!(march(&ai, &mut f), vec![("Home".to_string(), 1)]);
    assert_eq!(f.forces[0].units, vec![f.guard, f.near]);
    // A met row takes nobody.
    let mut met = fixture(1.0);
    assert!(march(&ai, &mut met).is_empty());
}

#[cfg(any())]
fn a_short_row_with_no_force_raises_one() {
    let mut f = fixture(10.0);
    f.forces.remove(0);
    f.assignment = BTreeMap::new();
    for (index, force) in f.forces.iter().enumerate() {
        for uid in &force.units {
            f.assignment.insert(*uid, index);
        }
    }
    let mut ai = on();
    ai.enable_reserve_marches_to_the_short_defence();
    // The guard, now in no force, joins first from the city itself.
    assert_eq!(march(&ai, &mut f), vec![("Home".to_string(), 3)]);
    let raised = f
        .forces
        .iter()
        .find(|force| force.objective_key == f.rows[0].key)
        .expect("a Defend force");
    assert_eq!(raised.id, 10);
    assert_eq!(raised.units, vec![f.guard, f.near, f.mid]);
}
