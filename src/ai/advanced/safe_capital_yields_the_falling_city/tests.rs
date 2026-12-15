//! `safe-capital-yields-the-falling-city`: a city about to fall ranks its
//! defense ahead of a safe capital's.

use super::super::objective_board::{ForceNeed, ObjectiveKind, RowState};
use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// Two majors at war on open grassland: our capital, Tuban and Makassar, the
/// rival's capital far off, nobody's units on the board.
fn board() -> (Game, u32, u32, u32) {
    let capitals = [at(6, 8), at(30, 8)];
    let mut g = Game::new_full(capitals.len(), 36, 22, 161_154, 1_000, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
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
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.clear();
    g.at_war.insert((0, 1));
    g.turn = 93;
    g.current = 0;
    let capital = g.city_at(at(6, 8)).unwrap();
    let tuban = g.found_city_for(0, at(12, 14), Some("Tuban".into()));
    let makassar = g.found_city_for(0, at(4, 18), Some("Makassar".into()));
    assert!(g.cities[&capital].is_capital && !g.cities[&tuban].is_capital);
    (g, capital, tuban, makassar)
}

/// A rival soldier beside our city `cid`: a capturer it can walk in with.
fn beside(g: &mut Game, cid: u32, kind: &str) -> u32 {
    let at = g.cities[&cid].pos;
    let tile = g
        .nbrs(at)
        .into_iter()
        .find(|tile| g.unit_ids_at(*tile).is_empty() && g.city_at(*tile).is_none())
        .unwrap();
    g.spawn_test_unit(kind, 1, tile)
}

fn row(kind: ObjectiveKind, key: ObjectiveKey, label: &str, deadline: u32) -> Objective {
    Objective {
        kind,
        key,
        at: (0, 0),
        value: 400.0,
        requirement: ForceNeed::default(),
        deadline: Some(deadline),
        state: RowState::Open,
        depends_on: None,
        land: true,
        sea: false,
        label: label.into(),
        urgent: false,
    }
}

/// The board as `capital-keeps-its-defender` leaves it: the capital's Defend
/// first and urgent, an Escort, Tuban's Defend, the capital's Relieve and
/// Makassar's Defend.
fn rows(capital: u32, tuban: u32, makassar: u32) -> Vec<Objective> {
    let mut defend = row(
        ObjectiveKind::Defend,
        ObjectiveKey::Defend(capital),
        "Majapahit",
        27,
    );
    defend.urgent = true;
    let mut relieve = row(
        ObjectiveKind::Relieve,
        ObjectiveKey::Relieve(capital),
        "Majapahit",
        27,
    );
    relieve.depends_on = Some(ObjectiveKey::Defend(capital));
    vec![
        defend,
        row(
            ObjectiveKind::Escort,
            ObjectiveKey::Escort(77),
            "settler",
            3,
        ),
        row(
            ObjectiveKind::Defend,
            ObjectiveKey::Defend(tuban),
            "Tuban",
            2,
        ),
        relieve,
        row(
            ObjectiveKind::Defend,
            ObjectiveKey::Defend(makassar),
            "Makassar",
            24,
        ),
    ]
}

fn keys(rows: &[Objective]) -> Vec<ObjectiveKey> {
    rows.iter().map(|row| row.key).collect()
}

fn gene_on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_safe_capital_yields_the_falling_city();
    ai
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(
        !ai.safe_capital_yields_the_falling_city,
        "an opt-in ships off"
    );
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "safe_capital_yields_the_falling_city"));
    super::super::test_support::opt_in_off_in_both_controllers(
        "safe-capital-yields-the-falling-city",
        |ai| ai.safe_capital_yields_the_falling_city,
    );
}

#[cfg(any())]
fn a_city_a_capturer_stands_beside_ranks_ahead_of_a_safe_capital() {
    let (mut g, capital, tuban, makassar) = board();
    beside(&mut g, tuban, "swordsman");
    let mut ai = gene_on();
    assert!(ai.city_capture_soon(&g, 0, tuban));
    assert!(!ai.city_capture_soon(&g, 0, capital));
    assert!(!ai.city_capture_soon(&g, 0, makassar));
    let mut board = rows(capital, tuban, makassar);
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut board);
    assert_eq!(
        keys(&board),
        vec![
            ObjectiveKey::Defend(tuban),
            ObjectiveKey::Defend(capital),
            ObjectiveKey::Escort(77),
            ObjectiveKey::Relieve(capital),
            ObjectiveKey::Defend(makassar),
        ],
        "Tuban leads; the capital comes next and keeps its Relieve behind it; Makassar, \
         with no capturer near, keeps its place"
    );
    assert!(board[0].urgent && board[1].urgent);
}

#[cfg(any())]
fn every_falling_city_moves_ahead_in_its_own_order() {
    let (mut g, capital, tuban, makassar) = board();
    beside(&mut g, tuban, "swordsman");
    beside(&mut g, makassar, "warrior");
    let mut ai = gene_on();
    let mut board = rows(capital, tuban, makassar);
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut board);
    assert_eq!(
        keys(&board)[..3],
        [
            ObjectiveKey::Defend(tuban),
            ObjectiveKey::Defend(makassar),
            ObjectiveKey::Defend(capital),
        ]
    );
    assert!(
        board[1].urgent,
        "a moved row is urgent so it may pull from the capital's force"
    );
}

#[cfg(any())]
fn a_capital_that_can_fall_keeps_the_lead() {
    let (mut g, capital, tuban, makassar) = board();
    beside(&mut g, tuban, "swordsman");
    beside(&mut g, capital, "swordsman");
    let mut ai = gene_on();
    assert!(ai.city_capture_soon(&g, 0, capital));
    let mut board = rows(capital, tuban, makassar);
    let before = board.clone();
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut board);
    assert_eq!(board, before);
}

#[cfg(any())]
fn a_shooter_alone_takes_no_city_so_nothing_moves() {
    let (mut g, capital, tuban, makassar) = board();
    beside(&mut g, tuban, "archer");
    let mut ai = gene_on();
    assert!(
        !ai.city_capture_soon(&g, 0, tuban),
        "no melee capturer, no capture"
    );
    let mut board = rows(capital, tuban, makassar);
    let before = board.clone();
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut board);
    assert_eq!(board, before);
}

#[cfg(any())]
fn a_falling_city_already_ahead_and_a_board_without_the_capital_are_left_alone() {
    let (mut g, capital, tuban, makassar) = board();
    beside(&mut g, tuban, "swordsman");
    let mut ai = gene_on();
    let mut ahead = rows(capital, tuban, makassar);
    let tuban_row = ahead.remove(2);
    ahead.insert(0, tuban_row);
    let before = ahead.clone();
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut ahead);
    assert_eq!(ahead, before);

    let mut no_capital: Vec<Objective> = rows(capital, tuban, makassar)
        .into_iter()
        .filter(|row| row.key != ObjectiveKey::Defend(capital))
        .collect();
    let before = no_capital.clone();
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut no_capital);
    assert_eq!(no_capital, before);
}

#[cfg(any())]
fn with_the_gene_off_the_board_is_untouched() {
    let (mut g, capital, tuban, makassar) = board();
    beside(&mut g, tuban, "swordsman");
    let mut ai = AdvancedAi::new();
    let mut board = rows(capital, tuban, makassar);
    let before = board.clone();
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut board);
    assert_eq!(board, before);
}

#[cfg(any())]
fn a_rival_soldier_at_peace_threatens_nothing() {
    let (mut g, capital, tuban, makassar) = board();
    g.at_war.clear();
    beside(&mut g, tuban, "swordsman");
    let mut ai = gene_on();
    let mut board = rows(capital, tuban, makassar);
    let before = board.clone();
    ai.safe_capital_yields_the_falling_city(&g, 0, &mut board);
    assert_eq!(board, before);
}
