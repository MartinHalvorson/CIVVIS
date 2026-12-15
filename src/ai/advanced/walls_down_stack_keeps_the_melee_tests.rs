//! Tests for `walls-down-stack-keeps-the-melee`; see
//! `advanced/walls_down_stack_keeps_the_melee.rs`.

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A unit with a new turn's movement and attack.
fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
    uid
}

/// Buda t73 on a flat board: our unwalled capital at offset (10,10) with an
/// Archer and a Heavy Chariot just bought on its centre, a rival's city at
/// (28,10), the two at war, a rival Swordsman two tiles off, every tile
/// within fourteen of the capital in sight. Returns the board, the centre,
/// the Archer and the Chariot.
fn buda() -> (Game, Pos, u32, u32) {
    let home = at(10, 10);
    let mut g = Game::new_full(2, 36, 22, 15, 1_000, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.found_city_for(0, home, None);
    g.found_city_for(1, at(28, 10), None);
    for (pid, other) in [(0, 1), (1, 0)] {
        g.players[pid].met.insert(other);
        g.players[pid].explored.extend(g.map.tiles.keys().copied());
    }
    let cid = g.city_at(home).expect("our capital");
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.is_capital = true;
        city.original_owner = 0;
        city.wall_hp = 0;
    }
    g.at_war.clear();
    g.at_war.insert((0, 1));
    g.turn = 73;
    g.current = 0;
    g.host_observed = Arc::new(g.wdisk(home, 14).into_iter().collect());
    let archer = spawn(&mut g, "archer", 0, home);
    let chariot = spawn(&mut g, "heavy_chariot", 0, home);
    spawn(&mut g, "swordsman", 1, at(12, 10));
    (g, home, archer, chariot)
}

fn armed(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_stacked_soldiers_step_apart();
    if gene {
        ai.enable_walls_down_stack_keeps_the_melee();
    }
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

fn gene_lines(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains("walls-down-stack-keeps-the-melee:"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

/// Who holds `home` after the cleanup: the Archer, the Chariot, or both.
fn on_centre(g: &Game, home: Pos, archer: u32, chariot: u32) -> (bool, bool) {
    (g.units[&archer].pos == home, g.units[&chariot].pos == home)
}

#[cfg(any())]
fn walls_down_stack_keeps_the_melee_is_opt_in() {
    opt_in_off_in_both_controllers("walls-down-stack-keeps-the-melee", |ai| {
        ai.walls_down_stack_keeps_the_melee
    });
}

/// Off (the live case): the Archer keeps the centre and the Chariot steps
/// out. On: the Chariot keeps it, the Archer stands beside it, and the
/// journal names the gene.
#[cfg(any())]
fn the_heavy_chariot_keeps_the_unwalled_centre_and_the_archer_steps_out() {
    let (mut g, home, archer, chariot) = buda();
    let mut off = armed(false);
    let mut probe = g.clone();
    assert_eq!(off.step_stacked_soldiers_apart(&mut probe, 0), 1);
    assert_eq!(
        on_centre(&probe, home, archer, chariot),
        (true, false),
        "off"
    );
    assert!(gene_lines(&off).is_empty());

    let mut ai = armed(true);
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(on_centre(&g, home, archer, chariot), (false, true), "on");
    assert_eq!(
        g.wdist(g.units[&archer].pos, home),
        1,
        "the Archer beside it"
    );
    let lines = gene_lines(&ai);
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert!(
        lines[0].contains("melee 28 inside against the archer's 15"),
        "{lines:#?}"
    );
}

/// Standing walls, no enemy in reach, an Archer with no movement left (it
/// cannot step) and a melee soldier too weak to lift the defence all leave
/// the cleanup's own keeper.
#[cfg(any())]
fn walls_no_threat_a_spent_shooter_or_a_weak_melee_read_as_before() {
    let (base, home, archer, chariot) = buda();
    let check = |g: &mut Game, want: (bool, bool), why: &str| {
        let mut ai = armed(true);
        ai.step_stacked_soldiers_apart(g, 0);
        assert_eq!(on_centre(g, home, archer, chariot), want, "{why}");
        assert!(gene_lines(&ai).is_empty(), "{why}");
    };

    let mut walled = base.clone();
    let cid = walled.city_at(home).unwrap();
    walled.cities.get_mut(&cid).unwrap().wall_hp = 100;
    check(&mut walled, (true, false), "walls standing");

    let mut calm = base.clone();
    let foes: Vec<u32> = calm
        .units
        .values()
        .filter(|u| u.owner == 1)
        .map(|u| u.id)
        .collect();
    for uid in foes {
        calm.remove_unit(uid);
    }
    check(&mut calm, (true, false), "no enemy near");

    let mut spent = base.clone();
    spent.units.get_mut(&archer).unwrap().moves_left = 0.0;
    check(&mut spent, (true, false), "the Archer cannot step");

    let mut weak = base.clone();
    weak.remove_unit(chariot);
    let scout = spawn(&mut weak, "scout", 0, home);
    let mut ai = armed(true);
    ai.step_stacked_soldiers_apart(&mut weak, 0);
    assert_eq!(weak.units[&archer].pos, home, "a Scout lends 10");
    assert_ne!(weak.units[&scout].pos, home);
    assert!(gene_lines(&ai).is_empty());
}

/// A stack off any centre is the cleanup's alone.
#[cfg(any())]
fn a_stack_off_the_centre_is_untouched() {
    let (mut g, home, archer, chariot) = buda();
    g.remove_unit(archer);
    g.remove_unit(chariot);
    let field = at(9, 11);
    assert_eq!(g.wdist(field, home), 1);
    let archer = spawn(&mut g, "archer", 0, field);
    spawn(&mut g, "heavy_chariot", 0, field);
    let mut ai = armed(true);
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(
        g.units[&archer].pos, field,
        "the Shooter keeps an open tile"
    );
    assert!(gene_lines(&ai).is_empty());
}
