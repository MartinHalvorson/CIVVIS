//! Focused tests for `early-conquest-opening`.
//!
//! Every behavioural test asserts the OFF behaviour on the same board first,
//! so each one is also a proof that the gene changes nothing while it ships
//! off.

use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::game::Game;
use crate::name;
use std::sync::Arc;

/// A flat board of `capitals.len()` empires with every starting unit
/// cleared, nobody at war, on standard-speed turn 20 — inside the opening
/// window. Nothing is explored and nobody has met: each test grants exactly
/// the knowledge it is about.
fn board(capitals: &[Pos]) -> Game {
    let mut game = Game::new_full(capitals.len(), 40, 24, 90_909, 1_000, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        assert!(
            game.map.tiles.get(pos).is_some(),
            "capital {pos:?} is on the map"
        );
        game.found_city_for(pid, *pos, None);
    }
    game.at_war.clear();
    game.turn = 20;
    game.current = 0;
    game
}

/// Seat 0 has met `rival` and explored every tile of the board, which is the
/// most generous knowledge state a fog-honest scan can be given.
fn meet_and_explore(game: &mut Game, rival: usize) {
    game.players[0].met.insert(rival);
    game.players[rival].met.insert(0);
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(tiles);
}

fn at(col: i32, row: i32) -> Pos {
    (col, row)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

fn fresh(game: &mut Game, uid: u32) {
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
}

/// `count` of our warriors on the ring `radius` around `around`.
fn bodies(
    game: &mut Game,
    pid: usize,
    kind: &str,
    around: Pos,
    radius: i32,
    count: usize,
) -> Vec<u32> {
    let ring: Vec<Pos> = game
        .wring(around, radius)
        .into_iter()
        .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .collect();
    let mut spawned = Vec::new();
    for pos in ring.into_iter().take(count) {
        let uid = game.spawn_test_unit(kind, pid, pos);
        fresh(game, uid);
        spawned.push(uid);
    }
    assert_eq!(spawned.len(), count, "the ring had room for the force");
    spawned
}

// ----------------------------------------------------------------- registry

#[test]
fn the_named_constants_are_the_ones_the_design_states() {
    assert_eq!(CONQUEST_REACH_TILES, 18);
    assert_eq!(CONQUEST_MAX_RIVAL_CITIES, 4);
    assert_eq!(CONQUEST_COMMIT_DEADLINE, 60);
    assert_eq!(CONQUEST_MIN_PREPARATION_TURNS, 30);
    assert_eq!(CONQUEST_RANGED, 4);
    assert_eq!(CONQUEST_MELEE, 2);
    assert_eq!(CONQUEST_ABANDON_TURNS, 20);
    assert_eq!(CONQUEST_KILLS_PER_LOSS_FLOOR, 1.0);
}

// ------------------------------------------------------------------- target

// -------------------------------------------------------------- reservation

/// An opening committed against seat 1, before the deadline.
fn opened(game: &mut Game) -> AdvancedAi {
    meet_and_explore(game, 1);
    let mut ai = armed();
    ai.maintain_conquest_opening();
    assert!(ai.conquest_opening.is_some(), "the opening committed");
    ai
}

#[test]
fn the_census_scouts_do_not_fill_the_melee_half() {
    let scouted = EmpireCounts {
        melee: 2,
        scouts: 2,
        ..EmpireCounts::default()
    };
    assert_eq!(
        AdvancedAi::conquest_reservation_shortfall(&scouted),
        (CONQUEST_RANGED, CONQUEST_MELEE),
        "two Scouts filed under melee are not two strike bodies"
    );
    let real = EmpireCounts {
        melee: 3,
        scouts: 1,
        ranged: 1,
        ..EmpireCounts::default()
    };
    assert_eq!(
        AdvancedAi::conquest_reservation_shortfall(&real),
        (CONQUEST_RANGED - 1, 0)
    );
}

#[test]
fn the_research_credit_chases_the_shooter_node_only_while_the_reservation_is_open() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let ai = opened(&mut game);
    let off = AdvancedAi::new();

    assert_eq!(
        ai.conquest_research_value(&game, 0, "archery"),
        CONQUEST_RESEARCH,
        "the node that unlocks the shooter is chased"
    );
    assert_eq!(off.conquest_research_value(&game, 0, "archery"), 0.0);
    assert_eq!(
        ai.conquest_research_value(&game, 0, "pottery"),
        0.0,
        "a node that does not lead to the shooter earns nothing"
    );

    game.players[0].techs.insert(name!("archery"));
    assert_eq!(
        ai.conquest_research_value(&game, 0, "archery"),
        0.0,
        "the credit stops once the node is held"
    );
}

// -------------------------------------------------------------- declaration

// ------------------------------------------------------------- vision guard

// ---------------------------------------------------------- the continuation

#[test]
fn the_war_rate_is_counted_from_the_engines_own_kill_counter() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let opening = ConquestOpening {
        target: 1,
        city: 0,
        opened: 10,
        preparing_since: Some(10),
        grace_until: None,
        rally: at(10, 12),
        force: BTreeSet::new(),
        assembled: Some(10),
        declared: Some(12),
        kills_at_war: 4,
        losses: 0,
        taken: 0,
    };
    assert_eq!(
        opening.kills_per_loss(&game, 0),
        CONQUEST_KILLS_PER_LOSS_FLOOR,
        "a war that has cost nothing is not evidence against itself"
    );

    game.players[0].counters.insert("kills".to_string(), 7);
    let two_lost = ConquestOpening {
        losses: 2,
        ..opening.clone()
    };
    assert_eq!(
        two_lost.kills_per_loss(&game, 0),
        1.5,
        "three kills since the declaration over two losses"
    );
    let four_lost = ConquestOpening {
        losses: 4,
        ..opening
    };
    assert!(four_lost.kills_per_loss(&game, 0) < CONQUEST_KILLS_PER_LOSS_FLOOR);
}

// ---------------------------------------------------------------------
// `conquest-takes-the-soft-city`
// ---------------------------------------------------------------------

fn soft_city_armed() -> AdvancedAi {
    let mut ai = armed();
    ai
}

/// A rival capital with a garrison, and a bare second city beside it.
///
/// Both are explored, both in reach, and the rival holds two cities — inside
/// `CONQUEST_MAX_RIVAL_CITIES`.
fn defended_capital_and_bare_second_city() -> (Game, u32, u32) {
    let mut game = board(&[at(6, 12), at(12, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(1)[0];
    let second = at(13, 13);
    game.found_city_for(1, second, None);
    let second = game.city_at(second).expect("the second city was founded");
    // Three Warriors on the capital, nothing on the second city.
    for _ in 0..3 {
        game.spawn_test_unit("warrior", 1, game.cities[&capital].pos);
    }
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(tiles);
    (game, capital, second)
}

/// The garrison term keeps its fog-honest filter: a unit this seat cannot see
/// never enters the ranking.
#[test]
fn an_unseen_unit_is_not_counted_in_the_visible_garrison() {
    let (game, capital, _) = defended_capital_and_bare_second_city();
    let visible = armed().battlefront_visibility(&game, 0);
    assert_eq!(
        AdvancedAi::conquest_visible_garrison(&game, 0, capital, &visible),
        0.0,
        "with nothing of ours on the board, no rival unit is visible"
    );
}

/// Off reads `garrison`; on reads `defence`. Tie-breaks are shared.
#[test]
fn the_two_orderings_differ_only_in_which_question_leads() {
    let dear_capital = TargetRank {
        not_the_capital: 0,
        garrison: 0,
        defence: 90,
        distance: 4,
        city: 1,
    };
    let cheap_satellite = TargetRank {
        not_the_capital: 1,
        garrison: 0,
        defence: 20,
        distance: 4,
        city: 2,
    };
    assert!(dear_capital.key(false) < cheap_satellite.key(false));
    assert!(cheap_satellite.key(true) < dear_capital.key(true));

    // Distance and id still break ties under both orderings.
    let near = TargetRank {
        not_the_capital: 1,
        garrison: 10,
        defence: 10,
        distance: 3,
        city: 9,
    };
    let far = TargetRank {
        not_the_capital: 1,
        garrison: 10,
        defence: 10,
        distance: 8,
        city: 2,
    };
    assert!(near.key(false) < far.key(false));
    assert!(near.key(true) < far.key(true));
}

#[test]
fn a_live_opening_reserves_the_capital_before_the_scripted_settler() {
    use crate::ai::Ai;
    use crate::game::Item;
    let mut game = board(&[at(6, 12), at(14, 12)]);
    game.found_city_for(0, at(6, 17), None);
    let capital = AdvancedAi::conquest_capital(&game, 0).unwrap();
    game.cities.get_mut(&capital).unwrap().pop = 3;
    game.players[0].techs.insert(name!("archery"));
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = 10.0;
    let mut ai = opened(&mut game);
    ai.victory_target = Some(crate::ai::VictoryTarget::Domination);
    ai.base.book_pos = 1;
    ai.enable_rapid_city_expansion_2();
    let mut control = ai.clone();
    let mut untreated = game.clone();
    control.take_turn(&mut untreated, 0);
    assert_eq!(
        untreated.cities[&capital].queue.first(),
        Some(&Item::Unit {
            unit: name!("settler")
        }),
        "the competing opening policy must actually choose a Settler"
    );
    ai.take_turn(&mut game, 0);
    let Some(Item::Unit { unit }) = game.cities[&capital].queue.first() else {
        panic!("the capital should supply its committed strike force");
    };
    let spec = &game.rules.units[unit];
    assert!(
        AdvancedAi::conquest_ranged_body(spec) || AdvancedAi::conquest_melee_body(spec),
        "the conquest reservation must reach the real production dispatcher; got {unit}"
    );
}

// ------------------------------------------------------------ search scout

// -------------------------------------------------------------- adopted war

// ------------------------------------------------------------ wall breaker

/// A live mirror's kills come from confirmed host deaths, not the engine's
/// counter, which never sees a host combat.
#[test]
fn a_live_openings_kill_rate_reads_the_host_deaths() {
    let game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = armed();
    let opening = ConquestOpening {
        target: 1,
        city: game.player_city_ids(1)[0],
        opened: 20,
        preparing_since: None,
        grace_until: None,
        rally: at(10, 12),
        force: Default::default(),
        assembled: Some(30),
        declared: Some(35),
        kills_at_war: 0,
        losses: 2,
        taken: 1,
    };
    assert_eq!(
        game.players[0].counters.get("kills").copied().unwrap_or(0),
        0
    );
    assert_eq!(
        ai.conquest_kills_per_loss(&game, 0, &opening),
        0.0,
        "native: the counter"
    );
    ai.host_war_unit_losses = Some(std::collections::BTreeMap::from([((1, 0), 3), ((0, 1), 2)]));
    assert_eq!(ai.conquest_kills(&game, 0, 1), 3, "their losses to us");
    assert!((ai.conquest_kills_per_loss(&game, 0, &opening) - 1.5).abs() < 1e-9);
}

// ------------------------------------- conquest-opening-needs-the-production

fn needs_the_production() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_conquest_opening_needs_the_production();
    ai
}

/// Every unit the capital can train, in `turns` on the host's own menu.
fn fast_capital(game: &mut Game, capital: u32, turns: f64) {
    let menu: std::collections::BTreeMap<String, crate::game::HostMenuEntry> = game
        .producible_items(0, capital)
        .into_iter()
        .map(|item| {
            (
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: None,
                    turns: Some(turns),
                },
            )
        })
        .collect();
    Arc::make_mut(&mut game.host_buildable).insert(capital, menu);
}

#[test]
fn the_refusal_is_journalled_once_per_note_window_not_every_turn() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let mut on = needs_the_production();
    on.maintain_conquest_opening();
    let first = on.conquest_feasibility_noted.expect("noted");
    game.turn += 1;
    on.maintain_conquest_opening();
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(first),
        "not re-noted a turn later"
    );
    game.turn = first + game.standard_duration(CONQUEST_FEASIBILITY_NOTE_TURNS);
    on.maintain_conquest_opening();
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(game.turn),
        "re-noted after the window"
    );
}

// ----------------------------------------------- conquest-opening-stays-near

fn stays_near() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_conquest_opening_stays_near();
    ai
}

#[test]
fn conquest_opening_stays_near_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("conquest-opening-stays-near", |ai| {
        ai.conquest_opening_stays_near
    });
    assert_eq!(CONQUEST_NEAR_REACH_TILES, 10);
    assert_eq!(AdvancedAi::new().conquest_reach(), CONQUEST_REACH_TILES);
    assert_eq!(stays_near().conquest_reach(), CONQUEST_NEAR_REACH_TILES);
}

// ------------------------------------------------- opening-yields-to-walls

/// A declared opening with its force at the rally, for the yield tests.
fn declared_opening(gene: bool) -> (Game, AdvancedAi, u32) {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    if gene {
        ai.enable_opening_yields_to_walls();
    }
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening();
    assert!(ai.conquest_declaration(&mut game, 0));
    let target = ai.conquest_opening.as_ref().unwrap().city;
    (game, ai, target)
}

fn wall_up(game: &mut Game, cid: u32) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.buildings.push(name!("walls"));
    city.wall_hp = 100;
}

#[test]
fn opening_yields_to_walls_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("opening-yields-to-walls", |ai| ai.opening_yields_to_walls);
}

#[test]
fn declaration_needs_production_parity_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("declaration-needs-production-parity", |ai| {
        ai.declaration_needs_production_parity
    });
}

// ------------------------------------------------------------ stands down

#[test]
fn early_conquest_stands_down_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("early-conquest-stands-down", |ai| {
        ai.early_conquest_stands_down
    });
}
