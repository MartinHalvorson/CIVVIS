//! `futile-siege-stands-down`.
use super::*;
use crate::ai::advanced::objective_board::ObjectiveKey;
use crate::ai::advanced::siege_train::Siege;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::name;
use crate::Pos;
use std::collections::BTreeMap;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// Two empires on open grassland, capitals at (6, 8) and (20, 8), at war,
/// every tile explored, turn 140. We field three Swordsmen; they field
/// `theirs` Line Infantry behind their capital.
fn board(theirs: usize) -> (Game, u32) {
    let capitals = [at(6, 8), at(20, 8)];
    let mut g = Game::new_full(2, 36, 22, 4394, 1_000, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        g.found_city_for(pid, *pos, None);
    }
    for pid in 0..2 {
        g.players[pid].met.insert(1 - pid);
        g.players[pid].explored.extend(g.map.tiles.keys().copied());
    }
    g.at_war.clear();
    g.at_war.insert((0, 1));
    g.turn = 140;
    g.current = 0;
    for pos in [at(9, 8), at(9, 9), at(10, 8)] {
        g.spawn_test_unit("swordsman", 0, pos);
    }
    for i in 0..theirs {
        g.spawn_test_unit("line_infantry", 1, at(30, 4 + i as i32));
    }
    let target = g.city_at(at(20, 8)).expect("their capital");
    (g, target)
}

fn conquest(g: &Game, target: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(g.cities[&target].owner),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    }
}

fn ai(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_objective_board();
    if gene {
        ai.enable_futile_siege_stands_down();
    }
    ai
}

/// Assess the board on `turns` consecutive turns from `g.turn` with the
/// siege record in Stage, leaving `g.turn` on the last; `each` runs before
/// a turn's assessment. Whether the Siege row stood on each turn.
fn assess(
    g: &mut Game,
    ai: &mut AdvancedAi,
    target: u32,
    turns: u32,
    mut each: impl FnMut(&mut Game, u32),
) -> Vec<bool> {
    let mut rows = Vec::new();
    for step in 0..turns {
        if step > 0 {
            g.turn += 1;
        }
        each(g, step);
        ai.sieges.insert(
            target,
            Siege {
                stage: SiegeStage::Stage,
                taker: None,
                entered: 140,
                assessed: g.turn,
                posts: BTreeMap::new(),
                short_since: None,
            },
        );
        let plan = conquest(g, target);
        ai.rebuild_force_groups(g, 0, &plan);
        rows.push(
            ai.objective_board()
                .rows
                .iter()
                .any(|row| row.key == ObjectiveKey::Siege(target)),
        );
    }
    rows
}

fn standing(stood: usize, of: usize) -> Vec<bool> {
    (0..of).map(|i| i < stood).collect()
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "futile-siege-stands-down",
        |ai| ai.futile_siege_stands_down,
    );
}

/// Munich, t116 onward: staging, walls untouched, the owner at several
/// times our power. Off, the row stands every turn; on, it leaves on the
/// tenth staging turn and stays down for the window.
#[cfg(any())]
fn a_staging_siege_that_takes_nothing_leaves_the_board() {
    let (mut g, target) = board(8);
    assert!(
        outmatched(&g, 0, 1),
        "their 8 Line Infantry outmatch 3 Swordsmen"
    );
    let mut off = ai(false);
    assert_eq!(
        assess(&mut g, &mut off, target, 14, |_, _| {}),
        vec![true; 14]
    );

    let (mut g, target) = board(8);
    let mut on = ai(true);
    let rows = assess(&mut g, &mut on, target, FUTILE_TURNS + 10, |_, _| {});
    assert_eq!(
        rows,
        standing(FUTILE_TURNS as usize - 1, FUTILE_TURNS as usize + 10)
    );
    let pos = g.cities[&target].pos;
    assert!(on.futile_sieges[&pos].down_until > g.turn);
}

/// Hits that take the city's walls and health down restart the streak, so
/// a siege making progress keeps its row.
#[cfg(any())]
fn progress_on_the_city_keeps_the_row() {
    let (mut g, target) = board(8);
    let mut on = ai(true);
    let rows = assess(&mut g, &mut on, target, FUTILE_TURNS + 4, |g, step| {
        if step % 6 == 5 {
            let city = g.cities.get_mut(&target).unwrap();
            city.hp -= PROGRESS_HP + 10;
        }
    });
    assert_eq!(rows, vec![true; FUTILE_TURNS as usize + 4]);
}

/// Against an owner we match, staging for long is waiting, not futility.
#[cfg(any())]
fn an_owner_we_match_keeps_the_row() {
    let (mut g, target) = board(1);
    assert!(!outmatched(&g, 0, 1));
    let mut on = ai(true);
    assert_eq!(
        assess(&mut g, &mut on, target, FUTILE_TURNS + 4, |_, _| {}),
        vec![true; FUTILE_TURNS as usize + 4]
    );
}

/// Once the owner's army no longer outmatches ours, the stand-down lifts on
/// the next assessment.
#[cfg(any())]
fn the_stand_down_lifts_when_the_owner_no_longer_outmatches_us() {
    let (mut g, target) = board(8);
    let mut on = ai(true);
    let rows = assess(&mut g, &mut on, target, FUTILE_TURNS + 3, |g, step| {
        if step == FUTILE_TURNS + 1 {
            let theirs: Vec<u32> = g
                .units
                .values()
                .filter(|unit| unit.owner == 1)
                .map(|unit| unit.id)
                .collect();
            for uid in theirs {
                g.remove_unit(uid);
            }
        }
    });
    let mut want = standing(FUTILE_TURNS as usize - 1, FUTILE_TURNS as usize + 3);
    want[FUTILE_TURNS as usize + 1] = true;
    want[FUTILE_TURNS as usize + 2] = true;
    assert_eq!(rows, want);
}
