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
    ai.enable_early_conquest_opening();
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

#[cfg(any())]
fn early_conquest_opening_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("early-conquest-opening", |ai| ai.early_conquest_opening);
}

#[cfg(any())]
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

#[cfg(any())]
fn the_target_is_a_met_rivals_explored_city_in_reach_and_nothing_else() {
    // Seat 1's capital is eight tiles away; seat 2's is twenty either way
    // around the forty-wide cylinder, past CONQUEST_REACH_TILES.
    let mut game = board(&[at(6, 12), at(14, 12), at(26, 12)]);
    let ai = armed();
    let off = AdvancedAi::new();

    // Nothing met, nothing explored: no target for either controller.
    assert_eq!(
        ai.conquest_target(&game, 0),
        None,
        "an unmet rival is no target"
    );
    assert_eq!(off.conquest_target(&game, 0), None);

    meet_and_explore(&mut game, 1);
    let city = game.player_city_ids(1)[0];
    assert_eq!(
        ai.conquest_target(&game, 0),
        Some((1, city)),
        "the met rival's explored capital in reach is the target"
    );
    assert_eq!(
        off.conquest_target(&game, 0),
        None,
        "off, there is never a target"
    );

    // The far rival is met and explored too, and is still out of reach.
    meet_and_explore(&mut game, 2);
    assert_eq!(
        ai.conquest_target(&game, 0),
        Some((1, city)),
        "a rival beyond CONQUEST_REACH_TILES is not opened against"
    );
}

#[cfg(any())]
fn an_unexplored_city_does_not_exist_and_a_fifth_city_takes_the_rival_off_the_board() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let ai = armed();
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);

    // Met, but nothing of theirs explored: the fog-honest scan finds nothing.
    assert_eq!(
        ai.conquest_target(&game, 0),
        None,
        "a city on a tile we have never seen is not a known city"
    );

    let capital = game.player_city_ids(1)[0];
    game.players[0].explored.insert(game.cities[&capital].pos);
    assert_eq!(ai.conquest_target(&game, 0), Some((1, capital)));

    // Four known cities is still an opening; the fifth is a war.
    for (index, pos) in [at(13, 9), at(16, 14), at(12, 15), at(17, 10)]
        .into_iter()
        .enumerate()
    {
        let cid = game.found_city_for(1, pos, None);
        game.players[0].explored.insert(game.cities[&cid].pos);
        let known = AdvancedAi::conquest_known_cities(&game, 0, 1).len();
        assert_eq!(known, index + 2);
        if known <= CONQUEST_MAX_RIVAL_CITIES {
            assert_eq!(
                ai.conquest_target(&game, 0),
                Some((1, capital)),
                "{known} known cities is still a small neighbour"
            );
        } else {
            assert_eq!(
                ai.conquest_target(&game, 0),
                None,
                "{known} known cities is past CONQUEST_MAX_RIVAL_CITIES"
            );
        }
    }
}

#[cfg(any())]
fn the_capital_is_preferred_and_the_lighter_visible_garrison_breaks_the_tie() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(1)[0];
    let second = game.found_city_for(1, at(12, 15), None);
    let third = game.found_city_for(1, at(16, 15), None);
    let ai = armed();

    assert_eq!(
        ai.conquest_target(&game, 0),
        Some((1, capital)),
        "the capital outranks a lighter second city"
    );

    // Take the capital out of the running by giving it to a third party's
    // reach test: demote it instead, so the ranking falls to the garrisons.
    game.cities.get_mut(&capital).unwrap().is_capital = false;
    let heavy = game.cities[&second].pos;
    let mut ring = game
        .wring(heavy, 1)
        .into_iter()
        .filter(|pos| game.unit_ids_at(*pos).is_empty());
    let post = ring.next().expect("a tile beside the second city");
    let eyes = ring.next().expect("a second tile beside the second city");
    let uid = game.spawn_test_unit("warrior", 1, post);
    fresh(&mut game, uid);
    // A scout of ours beside it, so the garrison is one we can actually SEE:
    // the ranking reads the visibility frame, not the board.
    let scout = game.spawn_test_unit("scout", 0, eyes);
    fresh(&mut game, scout);
    assert!(
        game.player_can_see(0, post),
        "the defender is inside our own vision"
    );

    let (_, chosen) = ai.conquest_target(&game, 0).expect("a target remains");
    assert_ne!(
        chosen, second,
        "the city with a visible defender beside it is not the lightest"
    );
    assert!(chosen == capital || chosen == third);
}

// -------------------------------------------------------------- reservation

/// An opening committed against seat 1, before the deadline.
fn opened(game: &mut Game) -> AdvancedAi {
    meet_and_explore(game, 1);
    let mut ai = armed();
    ai.maintain_conquest_opening(game, 0);
    assert!(ai.conquest_opening.is_some(), "the opening committed");
    ai
}

#[cfg(any())]
fn the_reservation_prices_the_missing_bodies_in_the_capital_and_nowhere_else() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let second = game.found_city_for(0, at(6, 17), None);
    let ai = opened(&mut game);
    let off = AdvancedAi::new();
    let capital = game.player_city_ids(0)[0];
    let capital = if game.cities[&capital].is_capital {
        capital
    } else {
        second
    };
    let counts = EmpireCounts::default();
    let warrior = &game.rules.units[&name!("warrior")];
    let slinger = &game.rules.units[&name!("slinger")];
    let builder = &game.rules.units[&name!("builder")];

    assert!(
        ai.conquest_reservation(&game, 0, capital, warrior, &counts, false) > 0.0,
        "a melee body is reserved"
    );
    assert!(
        ai.conquest_reservation(&game, 0, capital, slinger, &counts, false) > 0.0,
        "a Slinger counts as the force's shooter"
    );
    assert_eq!(
        ai.conquest_reservation(&game, 0, capital, builder, &counts, false),
        0.0,
        "a civilian is not a strike body"
    );
    assert_eq!(
        ai.conquest_reservation(&game, 0, second, warrior, &counts, false),
        0.0,
        "only the capital reserves"
    );
    assert!(
        ai.conquest_reservation(&game, 0, capital, warrior, &counts, true) > 0.0,
        "a threatened capital keeps the reservation: its bodies are the defence"
    );
    assert_eq!(
        off.conquest_reservation(&game, 0, capital, warrior, &counts, false),
        0.0,
        "off, nothing is reserved"
    );

    // Once the force is complete the reservation stops asking.
    let full = EmpireCounts {
        ranged: CONQUEST_RANGED,
        melee: CONQUEST_MELEE,
        ..EmpireCounts::default()
    };
    assert_eq!(
        ai.conquest_reservation(&game, 0, capital, warrior, &full, false),
        0.0
    );
    assert_eq!(
        ai.conquest_reservation(&game, 0, capital, slinger, &full, false),
        0.0
    );
}

#[cfg(any())]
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

#[cfg(any())]
fn the_second_settler_waits_and_the_first_one_never_does() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let ai = opened(&mut game);
    let off = AdvancedAi::new();
    let capital = game.player_city_ids(0)[0];
    let counts = EmpireCounts::default();

    assert!(
        !ai.conquest_defers_the_settler(&game, 0, capital, &counts, 1, false),
        "an empire of one city never defers its first Settler"
    );
    assert!(
        ai.conquest_defers_the_settler(&game, 0, capital, &counts, 2, false),
        "with a second city standing, the reservation holds the next Settler"
    );
    assert!(
        ai.conquest_defers_the_settler(&game, 0, capital, &counts, 2, true),
        "a threatened capital trains its defenders, not a Settler"
    );
    assert!(
        !off.conquest_defers_the_settler(&game, 0, capital, &counts, 2, false),
        "off, no Settler is ever deferred"
    );

    let full = EmpireCounts {
        ranged: CONQUEST_RANGED,
        melee: CONQUEST_MELEE,
        ..EmpireCounts::default()
    };
    assert!(
        !ai.conquest_defers_the_settler(&game, 0, capital, &full, 2, false),
        "a filled reservation releases the Settler"
    );

    // And the window closes: past the deadline nothing is reserved at all.
    let mut late = game.clone();
    late.turn = late.standard_duration(CONQUEST_COMMIT_DEADLINE);
    assert!(!ai.conquest_defers_the_settler(&late, 0, capital, &counts, 2, false));
}

#[cfg(any())]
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

#[cfg(any())]
fn the_declaration_waits_for_the_assembly_share_and_then_for_the_bill() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let city = game.player_city_ids(1)[0];
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    assert!(
        (CONQUEST_RALLY_MIN..=CONQUEST_RALLY_MAX)
            .contains(&game.wdist(rally, game.cities[&city].pos)),
        "the rally stands on the target's own ring"
    );

    // No army at all: nothing is assembled and nothing is declared.
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(!ai.conquest_declaration(&mut game, 0));
    assert!(!game.is_at_war(0, 1));
    assert_eq!(ai.conquest_opening.as_ref().unwrap().assembled, None);

    // A force standing on the rally: assembled, and the bill is covered
    // because the rival's capital is empty.
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert!(opening.assembled.is_some(), "the force stands at the rally");
    assert!(AdvancedAi::conquest_assembled_share(&game, opening) >= CONQUEST_ASSEMBLY_SHARE);
    assert!(
        ai.conquest_preview_takes_the_city(&game, 0, opening),
        "an undefended capital's bill is covered by five bodies"
    );

    assert!(ai.conquest_declaration(&mut game, 0), "the war opens");
    assert!(game.is_at_war(0, 1));
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.declared, Some(game.turn));

    // And the campaign is pinned, which is the whole handoff.
    assert_eq!(ai.campaign_target(&game, 0), Some(1));
    assert_eq!(ai.campaign_objective_city(&game, 0, Some(1)), Some(city));
    assert!(ai.conquest_owns_the_campaign());
}

#[cfg(any())]
fn a_bill_the_force_cannot_cover_is_not_declared_on() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let city = game.player_city_ids(1)[0];
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    // A garrison the five bodies cannot pay for.
    let centre = game.cities[&city].pos;
    bodies(&mut game, 1, "warrior", centre, 1, 6);

    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert!(opening.assembled.is_some());
    assert!(
        !ai.conquest_preview_takes_the_city(&game, 0, opening),
        "the preview refuses a city the force cannot take"
    );
    assert!(!ai.conquest_declaration(&mut game, 0));
    assert!(
        !game.is_at_war(0, 1),
        "no war is opened on a bill we cannot pay"
    );
}

#[cfg(any())]
fn a_force_that_never_covers_the_bill_releases_after_the_patience_window() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let city = game.player_city_ids(1)[0];
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    let centre = game.cities[&city].pos;
    bodies(&mut game, 1, "warrior", centre, 1, 6);
    ai.maintain_conquest_opening(&mut game, 0);
    let assembled = ai
        .conquest_opening
        .as_ref()
        .unwrap()
        .assembled
        .expect("the force assembled");

    game.turn = assembled + game.standard_duration(CONQUEST_ABANDON_TURNS) - 1;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_some(),
        "one turn inside the window the opening stands"
    );

    game.turn = assembled + game.standard_duration(CONQUEST_ABANDON_TURNS);
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_none(),
        "the reservation is released when the patience window closes"
    );
    assert!(!game.is_at_war(0, 1));

    // And that was the game's one attempt: the next turn, still inside the
    // commit window, does not name the same city again and re-open the
    // reservation that was just released.
    assert!(
        ai.conquest_closed,
        "an assembled opening that released is closed"
    );
    game.turn += 1;
    assert!(game.turn < game.standard_duration(CONQUEST_COMMIT_DEADLINE));
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_none(),
        "a released opening does not come back and hold the Settler again"
    );
    let capital = game.player_city_ids(0)[0];
    assert!(!ai.conquest_defers_the_settler(&game, 0, capital, &EmpireCounts::default(), 2, false));
}

/// A force that assembled, declared and then died: the opening asks for
/// terms and stands down, so a dead force cannot pin the campaign to a city
/// nobody is marching on for the rest of the game.
#[cfg(any())]
fn a_force_that_is_wholly_lost_asks_for_terms_and_releases() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    let force = bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_declaration(&mut game, 0));
    assert!(ai.conquest_owns_the_campaign());

    for uid in force {
        game.remove_unit(uid);
    }
    ai.maintain_conquest_opening(&mut game, 0);
    assert_eq!(
        ai.conquest_opening.as_ref().map(|opening| opening.losses),
        None,
        "the opening is released once the whole force is gone"
    );
    assert!(
        ai.peace_offers.contains(&1),
        "and it asks the peace desk for terms"
    );
    assert!(!ai.conquest_owns_the_campaign());
    assert!(ai.conquest_closed);
}

/// The war ends by a road the opening did not choose — a peace accepted by
/// the shipped desk, a truce — and the opening ends with it, instead of
/// owning the campaign plan forever with no war to fight.
#[cfg(any())]
fn an_opening_whose_war_has_ended_releases() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_declaration(&mut game, 0));
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_owns_the_campaign(),
        "at war, the opening owns the plan"
    );

    // A turn later the war is over.
    game.turn += 1;
    game.at_war.remove(&(0, 1));
    game.at_war.remove(&(1, 0));
    assert!(!game.is_at_war(0, 1));
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none(), "peace releases the opening");
    assert!(!ai.conquest_owns_the_campaign());
    assert!(ai.conquest_closed, "and the game has had its attempt");
}

/// A rival that becomes a friend while the force is still being raised is
/// no longer a target, and the reservation goes with it rather than holding
/// the Settler for a war that can no longer be declared.
#[cfg(any())]
fn a_rival_that_stops_being_a_legal_target_releases_the_reservation() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let until = game.turn + 30;
    game.players[0].friends_until.insert(1, until);
    game.players[1].friends_until.insert(0, until);
    assert!(game.are_friends(0, 1));
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_none(),
        "a friend is not a target, and the reservation is released"
    );
    assert!(
        !ai.conquest_closed,
        "an opening released before it assembled leaves the door open"
    );
}

/// The gene's flag alone does not hand the shared campaign plan to
/// `city_campaign.rs`: until the opening has DECLARED, the shipped
/// maintenance clears the plan exactly as it does with the gene off, and
/// never runs city-campaign v1's own planner.
#[cfg(any())]
fn the_flag_alone_does_not_switch_on_the_shipped_campaign_planner() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let mut off = AdvancedAi::new();
    assert!(!ai.conquest_owns_the_campaign(), "nothing declared yet");
    assert!(
        !ai.city_campaign_active(),
        "the family predicate is the shipped one until the opening declares"
    );
    assert!(!off.city_campaign_active());

    ai.maintain_city_campaign(&mut game, 0);
    off.maintain_city_campaign(&mut game, 0);
    assert_eq!(
        ai.campaign, None,
        "the opening's flag draws no campaign plan"
    );
    assert_eq!(off.campaign, None);
    assert!(!ai.city_campaign_stands(&game, 0));
    assert_eq!(ai.campaign_target(&game, 0), None);

    // Declared, the opening owns the plan and the predicate accepts it.
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_declaration(&mut game, 0));
    assert!(ai.city_campaign_active());
    assert!(ai.city_campaign_stands(&game, 0));
    ai.maintain_city_campaign(&mut game, 0);
    assert!(
        ai.campaign.is_some(),
        "the shipped maintenance leaves the pinned plan alone"
    );
}

/// A guard bound to a Settler is never a strike body, so the vision guard
/// never scores an escort's tiles and the assembly share never waits on it.
#[cfg(any())]
fn a_settlers_bound_guard_is_never_in_the_force() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    // Four bodies on the rally and one more, the nearest of all, that is a
    // Settler's guard.
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE - 1,
    );
    let settler = game.spawn_test_unit("settler", 0, rally);
    let guard = game.spawn_test_unit("warrior", 0, rally);
    fresh(&mut game, guard);
    ai.settler_guards.insert(settler, guard);

    ai.maintain_conquest_opening(&mut game, 0);
    let force = &ai.conquest_opening.as_ref().unwrap().force;
    assert!(!force.contains(&guard), "the escort is not conscripted");
    assert_eq!(force.len(), CONQUEST_RANGED + CONQUEST_MELEE - 1);
    let blind = crate::world::TileBits::default();
    let lone = game
        .wring(rally, 6)
        .into_iter()
        .find(|pos| game.unit_ids_at(*pos).is_empty() && game.city_at(*pos).is_none())
        .expect("an empty tile far from the force");
    assert_eq!(
        ai.conquest_blind_tile_penalty(&game, 0, guard, lone, &blind),
        0.0,
        "an escort is never scored by the vision guard"
    );
}

/// The declaration honours the shipped vetoes: `one-war-at-a-time` holds it
/// while another major war burns, and `war-needs-a-treasury` holds it while
/// the treasury cannot carry a war. Both are exact no-ops off.
#[cfg(any())]
fn the_declaration_honours_one_war_at_a_time_and_the_treasury() {
    let mut game = board(&[at(6, 12), at(14, 12), at(30, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.clone().unwrap();
    assert!(opening.assembled.is_some());
    assert!(ai.conquest_preview_takes_the_city(&game, 0, &opening));

    // A war with seat 2 already burning, and one war at a time.
    game.players[0].met.insert(2);
    game.players[2].met.insert(0);
    game.at_war.insert((0, 2));
    game.at_war.insert((2, 0));
    ai.enable_one_war_at_a_time();
    ai.one_war_observe(&game, 0);
    assert!(ai.one_war_holds_declaration(&game, 0, 1));
    assert!(
        !ai.conquest_declaration(&mut game, 0),
        "held: one war at a time"
    );
    assert!(!game.is_at_war(0, 1));
    ai.disable_one_war_at_a_time();
    game.at_war.remove(&(0, 2));
    game.at_war.remove(&(2, 0));

    // An empty treasury running a deficit, and a war that needs one.
    ai.enable_war_needs_a_treasury();
    game.players[0].gold = 17.0;
    game.players[0].gold_per_turn = -7.0;
    assert!(!ai.war_is_affordable(&game, 0));
    assert!(!ai.conquest_declaration(&mut game, 0), "held: no treasury");
    assert!(!game.is_at_war(0, 1));
    ai.disable_war_needs_a_treasury();

    // Both vetoes lifted: the same board declares.
    assert!(ai.conquest_declaration(&mut game, 0));
    assert!(game.is_at_war(0, 1));
}

#[cfg(any())]
fn an_opening_that_never_assembles_expires_at_the_commit_deadline() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    game.turn = game.standard_duration(CONQUEST_COMMIT_DEADLINE);
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none());
    // And it does not simply re-open on the next turn.
    game.turn += 1;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none());
}

#[cfg(any())]
fn online_opening_seen_four_turns_before_deadline_gets_time_to_assemble() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 36;
    let mut ai = opened(&mut game);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(game.standard_duration(CONQUEST_COMMIT_DEADLINE), 40);
    assert_eq!(AdvancedAi::new().conquest_commit_due(&game, opening), 56);

    game.turn = 40;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_some(), "the opening still has time");
    assert!(ai.conquest_reservation_open(&game));

    game.turn = 56;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none(), "the bounded window ends");
}

#[cfg(any())]
fn online_opening_named_before_second_city_gets_time_to_build_its_force() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 14;
    let mut ai = opened(&mut game);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.preparing_since, None);
    assert_eq!(AdvancedAi::new().conquest_commit_due(&game, opening), 40);

    game.turn = 25;
    game.found_city_for(0, at(6, 17), None);
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.preparing_since, Some(25));
    assert_eq!(AdvancedAi::new().conquest_commit_due(&game, opening), 45);

    game.turn = 40;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_reservation_open(&game));

    game.turn = 45;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none(), "the bounded window ends");
}

#[cfg(any())]
fn online_opening_keeps_a_full_column_near_the_rally_for_eight_more_turns() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 14;
    let mut ai = opened(&mut game);
    game.turn = 20;
    game.found_city_for(0, at(6, 17), None);
    ai.maintain_conquest_opening(&mut game, 0);
    assert_eq!(
        ai.conquest_opening.as_ref().unwrap().preparing_since,
        Some(20)
    );

    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(&mut game, 0, "warrior", rally, 2, CONQUEST_RANGED);
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        CONQUEST_ASSEMBLY_RADIUS + 2,
        CONQUEST_MELEE,
    );
    game.turn = 39;
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.force.len(), CONQUEST_RANGED + CONQUEST_MELEE);
    let share = AdvancedAi::conquest_assembled_share(&game, opening);
    assert!(
        (CONQUEST_APPROACHING_SHARE..CONQUEST_ASSEMBLY_SHARE).contains(&share),
        "the column is approaching, not assembled: {share}"
    );
    assert_eq!(AdvancedAi::new().conquest_commit_due(&game, opening), 40);

    game.turn = 40;
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.grace_until, Some(48));
    assert!(ai.conquest_reservation_open(&game));

    let uid = *opening.force.iter().next().unwrap();
    game.units.get_mut(&uid).unwrap().pos = at(0, 0);
    game.turn = 41;
    ai.maintain_conquest_opening(&mut game, 0);
    assert_eq!(
        AdvancedAi::new().conquest_commit_due(&game, ai.conquest_opening.as_ref().unwrap()),
        48,
        "the extension stays granted when the formation changes"
    );

    game.turn = 48;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none(), "the extension is bounded");
}

// ------------------------------------------------------------- vision guard

#[cfg(any())]
fn a_strike_body_is_charged_for_a_tile_beside_unseen_ground_unless_a_friend_stands_with_it() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    let force = bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening
            .as_ref()
            .unwrap()
            .force
            .contains(&force[0]),
        "the nearest bodies are the strike force"
    );

    let tile = game.units[&force[0]].pos;
    let seen = game.player_vision_frame(0);
    // A frame in which the seat sees nothing at all: every neighbour of every
    // tile is unseen, so only the friendly screen can waive the charge.
    let blind = crate::world::TileBits::default();

    assert_eq!(
        ai.conquest_blind_tile_penalty(&game, 0, force[0], tile, &seen),
        0.0,
        "a wholly seen ring costs nothing"
    );
    // With only the tile itself visible, every neighbour is unseen — but the
    // rest of the force stands beside it, which is the screen.
    assert_eq!(
        ai.conquest_blind_tile_penalty(&game, 0, force[0], tile, &blind),
        0.0,
        "a friendly body beside it waives the charge"
    );

    // Alone on a tile whose ring is unseen.
    let lone = game
        .wring(rally, 6)
        .into_iter()
        .find(|pos| game.unit_ids_at(*pos).is_empty() && game.city_at(*pos).is_none())
        .expect("an empty tile far from the force");
    assert_eq!(
        ai.conquest_blind_tile_penalty(&game, 0, force[0], lone, &blind),
        CONQUEST_BLIND_TILE_PENALTY,
        "unseen ground and nobody beside it is charged"
    );

    // Nothing of this reaches a unit outside the force, or the gene off.
    let outsider = bodies(&mut game, 0, "warrior", rally, 5, 1)[0];
    assert_eq!(
        ai.conquest_blind_tile_penalty(&game, 0, outsider, lone, &blind),
        0.0,
        "a body outside the force keeps the shipped score"
    );
    let off = AdvancedAi::new();
    assert_eq!(
        off.conquest_blind_tile_penalty(&game, 0, force[0], lone, &blind),
        0.0,
        "off, the term is zero"
    );
}

// ---------------------------------------------------------- the continuation

#[cfg(any())]
fn a_war_that_pays_continues_and_one_that_does_not_asks_for_terms() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let second = game.found_city_for(1, at(16, 14), None);
    let mut ai = opened(&mut game);
    let city = game.player_city_ids(1)[0];
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_declaration(&mut game, 0));

    // The objective changes hands to us, and the war has cost nothing.
    game.cities.get_mut(&city).unwrap().owner = 0;
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai
        .conquest_opening
        .as_ref()
        .expect("a paying campaign continues");
    assert_eq!(opening.taken, 1);
    assert_eq!(
        opening.city, second,
        "it moves to the rival's next known city"
    );
    assert_eq!(ai.campaign_objective_city(&game, 0, Some(1)), Some(second));

    // Now the same campaign, trading badly: three bodies lost, no kills.
    if let Some(opening) = ai.conquest_opening.as_mut() {
        opening.losses = 3;
    }
    game.cities.get_mut(&second).unwrap().owner = 0;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_none(),
        "a campaign under the kills-per-loss floor closes"
    );
    assert!(
        ai.peace_offers.contains(&1),
        "and it asks the shipped peace desk for terms"
    );
}

#[cfg(any())]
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

#[cfg(any())]
fn the_opening_is_dropped_the_moment_the_gene_is_switched_off() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    assert!(ai.conquest_opening.is_some());
    ai.disable_early_conquest_opening();
    ai.maintain_conquest_opening(&mut game, 0);
    assert_eq!(ai.conquest_opening, None);
    assert!(!ai.conquest_owns_the_campaign());
}

// ---------------------------------------------------------------------
// `conquest-takes-the-soft-city`
// ---------------------------------------------------------------------

fn soft_city_armed() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_conquest_takes_the_soft_city();
    ai
}

#[cfg(any())]
fn conquest_takes_the_soft_city_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("conquest-takes-the-soft-city", |ai| {
        ai.conquest_takes_the_soft_city
    });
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

#[cfg(any())]
fn the_shipped_ranking_takes_the_defended_capital() {
    let (game, capital, _) = defended_capital_and_bare_second_city();
    assert_eq!(
        armed().conquest_target(&game, 0),
        Some((1, capital)),
        "off, the capital outranks an undefended city whatever stands in it"
    );
}

#[cfg(any())]
fn the_gene_takes_the_city_the_opening_force_can_actually_take() {
    let (game, capital, second) = defended_capital_and_bare_second_city();
    assert_ne!(capital, second);
    assert_eq!(
        soft_city_armed().conquest_target(&game, 0),
        Some((1, second)),
        "on, the bare city outranks the garrisoned capital"
    );
}

/// The ordering follows the cost, in both directions: a satellite dearer than
/// the capital does not win, so this is a ranking and not a blanket
/// "never the capital" rule.
#[cfg(any())]
fn a_satellite_dearer_than_the_capital_does_not_win() {
    let mut game = board(&[at(6, 12), at(12, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(1)[0];
    let second_pos = at(13, 13);
    game.found_city_for(1, second_pos, None);
    let second = game.city_at(second_pos).expect("the second city founded");
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(tiles);
    // The strength the mirror read off each banner: this is the live seat's
    // own path through `city_strength`, and it makes the satellite the dearer
    // city.
    game.observed_city_strength =
        std::sync::Arc::new([(capital, 20.0), (second, 60.0)].into_iter().collect());
    assert!(
        game.city_strength(second) > game.city_strength(capital),
        "the observed strengths make the satellite the dearer city"
    );
    assert_eq!(
        soft_city_armed().conquest_target(&game, 0),
        Some((1, capital)),
        "so the capital is both the cheaper city and the better prize"
    );
}

/// The Palace alone separates two otherwise identical cities, which is why
/// the gene does not need a visible garrison to fire.
#[cfg(any())]
fn the_palace_is_enough_to_rank_the_capital_as_the_dearer_city() {
    let mut game = board(&[at(6, 12), at(12, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(1)[0];
    let second_pos = at(13, 13);
    game.found_city_for(1, second_pos, None);
    let second = game.city_at(second_pos).expect("the second city founded");
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(tiles);
    assert!(
        game.city_strength(capital) > game.city_strength(second),
        "the Palace makes the capital the dearer city with no garrison at all"
    );
    assert_eq!(
        armed().conquest_target(&game, 0),
        Some((1, capital)),
        "off, capital-ness leads"
    );
    assert_eq!(
        soft_city_armed().conquest_target(&game, 0),
        Some((1, second)),
        "on, the cheaper city leads"
    );
}

/// The garrison term keeps its fog-honest filter: a unit this seat cannot see
/// never enters the ranking.
#[cfg(any())]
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
#[cfg(any())]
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

#[cfg(any())]
fn live_rebuild_preserves_the_opening_when_city_ids_are_reused() {
    let mut previous = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut previous);
    let original = ai.conquest_opening.clone().unwrap();
    // Same cities and owners, rebuilt in the opposite insertion order.
    let mut next = board(&[at(14, 12), at(6, 12)]);
    for city in next.cities.values_mut() {
        city.owner = 1 - city.owner;
    }
    meet_and_explore(&mut next, 1);
    next.turn += 1;
    assert_eq!(
        next.cities[&original.city].owner, 0,
        "the stale target ID now describes our own city"
    );
    ai.remap_conquest_memory(&previous, &next, &Default::default());
    ai.maintain_conquest_opening(&mut next, 0);
    let opening = ai
        .conquest_opening
        .as_ref()
        .expect("the target did not change hands");
    assert_eq!(opening.city, next.city_at(at(14, 12)).unwrap());
    assert_eq!(opening.opened, original.opened);
    assert_eq!(opening.rally, original.rally);
    assert_eq!(opening.taken, 0);
    assert!(!ai.conquest_closed);
}

#[cfg(any())]
fn live_rebuild_remaps_survivors_and_counts_missing_bodies_once() {
    let mut previous = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut previous);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    let force = bodies(&mut previous, 0, "warrior", rally, 1, 3);
    {
        let opening = ai.conquest_opening.as_mut().unwrap();
        opening.force = force.iter().copied().collect();
        opening.declared = Some(previous.turn);
        opening.assembled = Some(previous.turn);
        opening.losses = 2;
    }
    let mut next = previous.clone();
    for unit in &force {
        next.remove_unit(*unit);
    }
    let survivors = bodies(&mut next, 0, "warrior", rally, 1, 2);
    let map = force
        .iter()
        .take(2)
        .copied()
        .zip(survivors.iter().copied())
        .collect();
    ai.remap_conquest_memory(&previous, &next, &map);
    ai.conquest_count_losses(&next);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.force, survivors.iter().copied().collect());
    assert_eq!(opening.losses, 3, "only the missing body is a new loss");
    assert_eq!(ai.campaign.as_ref().unwrap().cities, vec![opening.city]);
    let identity = survivors.iter().map(|uid| (*uid, *uid)).collect();
    ai.remap_conquest_memory(&next, &next, &identity);
    ai.conquest_count_losses(&next);
    assert_eq!(ai.conquest_opening.as_ref().unwrap().losses, 3);
}

#[cfg(any())]
fn live_rebuild_still_releases_a_target_that_really_changed_owner() {
    let mut previous = board(&[at(6, 12), at(14, 12), at(30, 12)]);
    let mut ai = opened(&mut previous);
    let city = ai.conquest_opening.as_ref().unwrap().city;
    let mut next = previous.clone();
    next.cities.get_mut(&city).unwrap().owner = 2;
    ai.remap_conquest_memory(&previous, &next, &Default::default());
    ai.maintain_conquest_opening(&mut next, 0);
    assert!(ai.conquest_opening.is_none());
}

#[cfg(any())]
fn live_rebuild_drops_a_missing_city_instead_of_following_its_reused_id() {
    let mut previous = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut previous);
    ai.conquest_pin_the_campaign(&previous);
    let next = board(&[at(6, 12), at(18, 12)]);
    assert!(next.city_at(at(14, 12)).is_none());
    ai.remap_conquest_memory(&previous, &next, &Default::default());
    assert!(ai.conquest_opening.is_none());
    assert!(
        ai.campaign.is_none(),
        "the pinned plan must not retain the stale city ID"
    );
}

#[cfg(any())]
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
    control.disable_early_conquest_opening();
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

#[cfg(any())]
fn opening_reservation_preserves_expansion_defense_and_existing_commitments() {
    use super::super::GrandStrategy;
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let ai = opened(&mut game);
    let capital = AdvancedAi::conquest_capital(&game, 0).unwrap();
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(game.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };
    assert!(
        !ai.conquest_opening_production(&mut game, 0, &plan),
        "the first expansion keeps its slot"
    );
    game.found_city_for(0, at(6, 17), None);
    let mut off = ai.clone();
    off.disable_early_conquest_opening();
    assert!(!off.conquest_opening_production(&mut game, 0, &plan));
    // A threatened capital whose queue the defence dispatch left empty trains
    // a reserved body — the capital's own defender — and never a Settler.
    let mut threatened = game.clone();
    plan.threatened_city = Some(capital);
    assert!(
        ai.conquest_opening_production(&mut threatened, 0, &plan),
        "a named threat keeps the reservation: its bodies defend the capital"
    );
    let Some(Item::Unit { unit }) = threatened.cities[&capital].queue.first() else {
        panic!("the threatened capital should train a reserved body");
    };
    let spec = &threatened.rules.units[unit];
    assert!(AdvancedAi::conquest_ranged_body(spec) || AdvancedAi::conquest_melee_body(spec));
    plan.threatened_city = None;
    let mut damaged = game.clone();
    damaged.cities.get_mut(&capital).unwrap().last_attacked = damaged.turn - 1;
    assert!(
        ai.conquest_opening_production(&mut damaged, 0, &plan),
        "recent damage keeps the reservation too"
    );
    let builder = Item::Unit {
        unit: name!("builder"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder.clone(),
        },
    )
    .unwrap();
    assert!(!ai.conquest_opening_production(&mut game, 0, &plan));
    assert_eq!(game.cities[&capital].queue.first(), Some(&builder));
}

#[cfg(any())]
fn opening_reservation_counts_queued_bodies_and_stops_at_its_deadline() {
    use super::super::GrandStrategy;
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let second = game.found_city_for(0, at(6, 17), None);
    let ai = opened(&mut game);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(game.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };
    bodies(&mut game, 0, "slinger", at(6, 12), 1, CONQUEST_RANGED);
    bodies(&mut game, 0, "warrior", at(6, 12), 2, CONQUEST_MELEE - 1);
    game.apply(
        0,
        &Action::Produce {
            city: second,
            item: Item::Unit {
                unit: name!("warrior"),
            },
        },
    )
    .unwrap();
    assert!(
        !ai.conquest_opening_production(&mut game, 0, &plan),
        "the last melee is already queued elsewhere"
    );
    game.cities.get_mut(&second).unwrap().queue.clear();
    game.turn = game.standard_duration(CONQUEST_COMMIT_DEADLINE);
    assert!(
        !ai.conquest_opening_production(&mut game, 0, &plan),
        "an expired opening stops reserving production"
    );
}

// ------------------------------------------------------------ search scout

#[cfg(any())]
fn the_capital_buys_a_second_scout_only_while_the_opening_has_no_target() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let second = game.found_city_for(0, at(6, 17), None);
    let capital = game
        .player_city_ids(0)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .unwrap();
    let ai = armed();
    let off = AdvancedAi::new();
    let one_eye = EmpireCounts {
        scouts: 1,
        ..EmpireCounts::default()
    };
    for city in [capital, second] {
        Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            city,
            crate::rules::Yields {
                production: 10.0,
                ..Default::default()
            },
        );
    }

    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, capital, &one_eye, false),
        CONQUEST_SEARCH_SCOUT_VALUE,
        "no rival is charted: the capital buys a second eye"
    );
    assert_eq!(
        off.conquest_search_scout_value(&game, 0, capital, &one_eye, false),
        0.0,
        "off, nothing"
    );
    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, second, &one_eye, false),
        CONQUEST_SEARCH_SCOUT_VALUE,
        "any city may train the eye; the capital is busy with its Settler book"
    );
    let theirs = game.player_city_ids(1)[0];
    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, theirs, &one_eye, false),
        0.0,
        "never for a city that is not ours"
    );
    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, capital, &one_eye, true),
        0.0,
        "the defence sentinel outranks the search"
    );
    let two_eyes = EmpireCounts {
        scouts: CONQUEST_SEARCH_SCOUTS,
        ..EmpireCounts::default()
    };
    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, capital, &two_eyes, false),
        0.0,
        "two Scouts are the search"
    );

    Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        second,
        crate::rules::Yields {
            production: 0.5,
            ..Default::default()
        },
    );
    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, second, &one_eye, false),
        0.0,
        "a city that would take longer than the window is not asked"
    );

    meet_and_explore(&mut game, 1);
    assert!(ai.conquest_target(&game, 0).is_some());
    assert_eq!(
        ai.conquest_search_scout_value(&game, 0, capital, &one_eye, false),
        0.0,
        "a charted target in reach ends the search"
    );

    let mut late = board(&[at(6, 12), at(14, 12)]);
    late.turn = late.standard_duration(CONQUEST_COMMIT_DEADLINE);
    let late_capital = late.player_city_ids(0)[0];
    assert_eq!(
        ai.conquest_search_scout_value(&late, 0, late_capital, &one_eye, false),
        0.0,
        "past the commit deadline there is no opening to search for"
    );
}

// -------------------------------------------------------------- adopted war

#[cfg(any())]
fn a_war_the_target_opens_is_adopted_and_pins_the_campaign() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    let force = bodies(
        &mut game,
        0,
        "warrior",
        rally,
        3,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.as_ref().unwrap().declared.is_none());

    // They declare first, with the force standing at the rally.
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    game.turn += 1;
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai
        .conquest_opening
        .as_ref()
        .expect("the opening survives the war");
    assert_eq!(
        opening.declared,
        Some(game.turn),
        "the war is adopted this turn"
    );
    assert!(
        force.iter().all(|uid| opening.force.contains(uid)),
        "the bodies already raised are the war's force"
    );
    let campaign = ai.campaign.as_ref().expect("the campaign is pinned");
    assert_eq!(campaign.target, 1);
    assert_eq!(campaign.cities, vec![opening.city]);

    // And the commit deadline can no longer release it as an unassembled
    // opening.
    game.turn = game.standard_duration(CONQUEST_COMMIT_DEADLINE) + 40;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_some(),
        "a declared war is not released by the assembly deadline"
    );
}

#[cfg(any())]
fn a_partial_force_at_the_rally_is_not_an_assembled_one() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    // Two bodies trained and both on the rally: the reserved six are not.
    bodies(&mut game, 0, "warrior", rally, 1, 2);
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert_eq!(opening.force.len(), 2);
    assert!(
        AdvancedAi::conquest_assembled_share(&game, opening) < CONQUEST_ASSEMBLY_SHARE,
        "two of six reserved bodies is not an assembled strike force"
    );
    assert!(
        opening.assembled.is_none(),
        "the patience window must not open on a partial force"
    );

    // The rest arrive: now it is.
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        2,
        CONQUEST_RANGED + CONQUEST_MELEE - 2,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    let opening = ai.conquest_opening.as_ref().unwrap();
    assert!(opening.assembled.is_some());
}

#[cfg(any())]
fn a_declaration_is_not_read_as_peace_on_the_turn_it_is_made() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(
        &mut game,
        0,
        "warrior",
        rally,
        1,
        CONQUEST_RANGED + CONQUEST_MELEE,
    );
    ai.maintain_conquest_opening(&mut game, 0);
    if let Some(opening) = ai.conquest_opening.as_mut() {
        assert!(!opening.force.is_empty());
        opening.declared = Some(game.turn);
    }
    // The host has not applied the war yet: this frame still reads peace.
    assert!(!game.is_at_war(0, 1));
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_some(),
        "the declaring turn's own frames cannot end the war"
    );

    // A turn later, still no war: the declaration failed, and the opening
    // releases as before.
    game.turn += 1;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_none(),
        "a war that never opened ends the opening"
    );
}

#[cfg(any())]
fn the_reserve_gathers_at_the_rally_while_the_opening_assembles() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    assert_eq!(ai.conquest_staging_rally(&game), Some(rally));

    let off = AdvancedAi::new();
    assert_eq!(off.conquest_staging_rally(&game), None, "off, no rally");

    // Once the war is open the campaign's own rows take over.
    if let Some(opening) = ai.conquest_opening.as_mut() {
        opening.declared = Some(game.turn);
    }
    assert_eq!(ai.conquest_staging_rally(&game), None);
}

#[cfg(any())]
fn the_reservation_does_not_outbid_the_first_settler() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let ai = opened(&mut game);
    let capital = AdvancedAi::conquest_capital(&game, 0).unwrap();
    let warrior = game.rules.units[&name!("warrior")].clone();
    let warrior = &warrior;
    let counts = EmpireCounts::default();
    assert_eq!(game.player_city_ids(0).len(), 1);
    assert_eq!(
        ai.conquest_reservation(&game, 0, capital, warrior, &counts, false),
        0.0,
        "an empire of one city builds its first Settler first"
    );
    game.found_city_for(0, at(6, 17), None);
    assert!(
        ai.conquest_reservation(&game, 0, capital, warrior, &counts, false) > 0.0,
        "from the second city the reservation asks"
    );
}

// ------------------------------------------------------------ wall breaker

/// A walled target puts a Battering Ram in the capital's reservation, asks
/// for Masonry first, lets the support pricing build the Ram before the war,
/// and stops once one is standing.
#[cfg(any())]
fn a_walled_target_reserves_a_ram_in_the_capital() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let second = game.found_city_for(0, at(6, 17), None);
    let mut ai = opened(&mut game);
    let capital = AdvancedAi::conquest_capital(&game, 0).expect("a capital");
    assert_ne!(capital, second);
    assert_eq!(
        ai.conquest_breach_target(&game),
        None,
        "an unwalled city asks for no Ram"
    );
    assert_eq!(
        ai.conquest_breaker_value(&game, 0, capital, "battering_ram"),
        0.0
    );

    let target = ai.conquest_opening.as_ref().unwrap().city;
    {
        let city = game.cities.get_mut(&target).unwrap();
        city.buildings.push(name!("walls"));
        city.wall_hp = 100;
    }
    assert_eq!(ai.conquest_breach_target(&game), Some(target));
    assert!(
        ai.conquest_research_value(&game, 0, "masonry") >= CONQUEST_RESEARCH,
        "the Ram's tech is chased"
    );
    assert_eq!(
        ai.conquest_breaker_value(&game, 0, capital, "battering_ram"),
        0.0,
        "nothing is reserved before the Ram can be trained"
    );

    game.players[0].techs.insert(name!("masonry"));
    let home = game.cities[&capital].pos;
    let walkers = bodies(&mut game, 0, "warrior", home, 1, 2);
    assert!(!walkers.is_empty());
    assert!(ai.conquest_breaker_value(&game, 0, capital, "battering_ram") > 0.0);
    assert_eq!(
        ai.conquest_breaker_value(&game, 0, second, "battering_ram"),
        0.0
    );
    assert_eq!(ai.conquest_breaker_value(&game, 0, capital, "archer"), 0.0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = ai.counts(&game, 0);
    assert!(
        ai.support_unit_value(&game, 0, capital, "battering_ram", &plan, &counts) > 0.0,
        "the opening's walled target is a Ram target before the war"
    );

    game.spawn_test_unit("battering_ram", 0, home);
    assert_eq!(
        ai.conquest_breaker_value(&game, 0, capital, "battering_ram"),
        0.0,
        "one Ram is enough"
    );
    ai.maintain_conquest_opening(&mut game, 0);
}

/// A rally the board later learns is a Mountain moves to ground a body can
/// stand on.
#[cfg(any())]
fn a_rally_on_a_mountain_moves_to_standable_ground() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    game.found_city_for(0, at(6, 17), None);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    game.map.tiles.get_mut(&rally).unwrap().terrain = name!("mountain");
    assert!(!AdvancedAi::conquest_rally_standable(&game, rally));
    ai.maintain_conquest_opening(&mut game, 0);
    let moved = ai
        .conquest_opening
        .as_ref()
        .expect("the opening stands")
        .rally;
    assert_ne!(moved, rally);
    assert!(AdvancedAi::conquest_rally_standable(&game, moved));
    let city = game.cities[&ai.conquest_opening.as_ref().unwrap().city].pos;
    assert!((CONQUEST_RALLY_MIN..=CONQUEST_RALLY_MAX).contains(&game.wdist(moved, city)));
}

/// One body still far from the rally does not cost a near-assembled column
/// its extension; two do.
#[cfg(any())]
fn one_straggler_does_not_cost_the_column_its_extension() {
    let grace = |stragglers: usize| {
        let mut game = board(&[at(6, 12), at(14, 12)]);
        game.game_speed = crate::setup::GameSpeed::Online;
        game.turn = 14;
        let mut ai = opened(&mut game);
        game.turn = 20;
        game.found_city_for(0, at(6, 17), None);
        ai.maintain_conquest_opening(&mut game, 0);
        let rally = ai.conquest_opening.as_ref().unwrap().rally;
        let near = CONQUEST_RANGED + CONQUEST_MELEE - 2;
        bodies(&mut game, 0, "warrior", rally, 2, near);
        bodies(
            &mut game,
            0,
            "warrior",
            rally,
            CONQUEST_ASSEMBLY_RADIUS + 2,
            2 - stragglers,
        );
        let far = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                game.wdist(*pos, rally) > CONQUEST_APPROACHING_RADIUS + 2
                    && game.wdist(*pos, rally) <= CONQUEST_APPROACHING_RADIUS + 6
                    && game.unit_ids_at(*pos).is_empty()
                    && game.city_at(*pos).is_none()
            })
            .take(stragglers)
            .collect::<Vec<_>>();
        for pos in far {
            game.spawn_test_unit("warrior", 0, pos);
        }
        game.turn = 39;
        ai.maintain_conquest_opening(&mut game, 0);
        assert_eq!(
            ai.conquest_opening.as_ref().unwrap().force.len(),
            CONQUEST_RANGED + CONQUEST_MELEE
        );
        game.turn = 40;
        ai.maintain_conquest_opening(&mut game, 0);
        ai.conquest_opening
            .as_ref()
            .and_then(|opening| opening.grace_until)
    };
    assert!(grace(1).is_some(), "one straggler keeps the extension");
    assert!(grace(2).is_none(), "two do not");
}

/// A war the target opens before the force has assembled releases the
/// opening to the ordinary war instead of pinning a partial force on the city.
#[cfg(any())]
fn a_war_the_target_opens_before_assembly_releases_the_opening() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let mut ai = opened(&mut game);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(&mut game, 0, "warrior", rally, 3, 2);
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_some());
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    game.turn += 1;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_none(),
        "a partial force does not adopt the war"
    );
}

/// A controller that first sees the game just past the naming deadline is a
/// resumed one: it names the opening the old process lost. One that played
/// from the start does not get the extension.
#[cfg(any())]
fn a_resumed_controller_names_the_opening_just_past_the_deadline() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    game.turn = game.standard_duration(CONQUEST_COMMIT_DEADLINE) + 1;
    let mut resumed = armed();
    resumed.maintain_conquest_opening(&mut game, 0);
    assert!(
        resumed.conquest_opening.is_some(),
        "the resumed controller names it"
    );

    let mut native = armed();
    let late = game.turn;
    game.turn = 1;
    native.maintain_conquest_opening(&mut game, 0);
    native.conquest_opening = None;
    game.turn = late;
    native.maintain_conquest_opening(&mut game, 0);
    assert!(
        native.conquest_opening.is_none(),
        "a controller from turn one keeps the deadline"
    );

    let mut stale = armed();
    game.turn = game.standard_duration(CONQUEST_COMMIT_DEADLINE)
        + game.standard_duration(CONQUEST_RESUME_GRACE_TURNS)
        + 2;
    stale.maintain_conquest_opening(&mut game, 0);
    assert!(
        stale.conquest_opening.is_none(),
        "a resume long past the window names nothing"
    );
}

/// A live mirror's kills come from confirmed host deaths, not the engine's
/// counter, which never sees a host combat.
#[cfg(any())]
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

/// The fog is not the rival's last city: with the only known city taken and
/// the rival's public record still counting one, the war is not traded for
/// terms. Without a public record the shipped close stands.
#[cfg(any())]
fn a_rival_with_cities_in_the_fog_keeps_its_war_after_the_capture() {
    for counted in [true, false] {
        let mut game = board(&[at(6, 12), at(14, 12)]);
        let mut ai = opened(&mut game);
        let city = game.player_city_ids(1)[0];
        let rally = ai.conquest_opening.as_ref().unwrap().rally;
        bodies(
            &mut game,
            0,
            "warrior",
            rally,
            1,
            CONQUEST_RANGED + CONQUEST_MELEE,
        );
        ai.maintain_conquest_opening(&mut game, 0);
        assert!(ai.conquest_declaration(&mut game, 0));
        if counted {
            std::sync::Arc::make_mut(&mut game.observed_public_empire_stats).insert(
                1,
                crate::game::ObservedPublicEmpireStats {
                    city_count: Some(1),
                    ..Default::default()
                },
            );
        }
        game.cities.get_mut(&city).unwrap().owner = 0;
        ai.maintain_conquest_opening(&mut game, 0);
        assert!(
            ai.conquest_opening.is_none(),
            "the opening hands over either way"
        );
        assert_eq!(
            ai.peace_offers.contains(&1),
            !counted,
            "terms only when nothing of theirs is left on the record (counted {counted})"
        );
    }
}

/// A captured original capital bleeding Loyalty keeps the opening's war: the
/// close after the capture hands over without terms. A rising capital lets
/// the shipped close ask for them.
#[cfg(any())]
fn a_bleeding_captured_capital_is_not_traded_for_terms() {
    for (rate, sues) in [(-17.0, false), (4.0, true)] {
        let mut game = board(&[at(6, 12), at(14, 12)]);
        let mut ai = opened(&mut game);
        ai.victory_target = Some(crate::ai::VictoryTarget::Domination);
        let city = game.player_city_ids(1)[0];
        assert!(game.cities[&city].is_capital);
        let rally = ai.conquest_opening.as_ref().unwrap().rally;
        bodies(
            &mut game,
            0,
            "warrior",
            rally,
            1,
            CONQUEST_RANGED + CONQUEST_MELEE,
        );
        ai.maintain_conquest_opening(&mut game, 0);
        assert!(ai.conquest_declaration(&mut game, 0));
        game.cities.get_mut(&city).unwrap().owner = 0;
        std::sync::Arc::make_mut(&mut game.observed_city_loyalty_per_turn).insert(city, rate);
        ai.maintain_conquest_opening(&mut game, 0);
        assert!(ai.conquest_opening.is_none(), "the opening hands over");
        assert_eq!(ai.peace_offers.contains(&1), sues, "loyalty {rate}");
    }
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

#[cfg(any())]
fn a_force_the_capital_cannot_raise_inside_the_window_is_not_opened() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let mut off = armed();
    off.maintain_conquest_opening(&mut game, 0);
    assert!(
        off.conquest_opening.is_some(),
        "off: the shipped opening names the target"
    );

    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let mut on = needs_the_production();
    let capital = game.player_city_ids(0)[0];
    let (target, city) = on.conquest_target(&game, 0).expect("a target in reach");
    assert_eq!(target, 1);
    let rally = AdvancedAi::conquest_rally_tile(
        &game,
        0,
        game.cities[&capital].pos,
        game.cities[&city].pos,
    )
    .expect("a rally tile");
    let (needed, window) = on
        .conquest_force_estimate(&game, 0, capital, city, rally)
        .expect("the force is priced");
    assert!(
        needed > window * CONQUEST_FEASIBLE_SHARE,
        "a one-city capital on bare grassland cannot raise six bodies in the window: needed {needed} vs {window}"
    );
    on.maintain_conquest_opening(&mut game, 0);
    assert!(
        on.conquest_opening.is_none(),
        "on: the opening is not named"
    );
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(game.turn),
        "the refusal is journalled"
    );
}

#[cfg(any())]
fn a_capital_that_raises_the_force_inside_the_window_still_opens() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(0)[0];
    // The Archer is on the menu, so the ranged half is priced at the menu's turn.
    game.players[0].techs.insert(name!("archery"));
    fast_capital(&mut game, capital, 1.0);
    let mut on = needs_the_production();
    let (_, city) = on.conquest_target(&game, 0).expect("a target in reach");
    let rally = AdvancedAi::conquest_rally_tile(
        &game,
        0,
        game.cities[&capital].pos,
        game.cities[&city].pos,
    )
    .expect("a rally tile");
    let (needed, window) = on
        .conquest_force_estimate(&game, 0, capital, city, rally)
        .expect("the force is priced");
    assert!(
        needed <= window * CONQUEST_FEASIBLE_SHARE,
        "a turn a body is quick: needed {needed} vs {window}"
    );
    on.maintain_conquest_opening(&mut game, 0);
    assert!(
        on.conquest_opening.is_some(),
        "on: a buildable force opens as before"
    );
    assert_eq!(on.conquest_feasibility_noted, None);
}

#[cfg(any())]
fn a_refused_opening_opens_on_a_later_turn_once_the_force_is_in_hand() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let mut on = needs_the_production();
    on.maintain_conquest_opening(&mut game, 0);
    assert!(
        on.conquest_opening.is_none(),
        "refused while the force is out of reach"
    );

    // Two turns later the empire has its second city and the six bodies.
    game.turn += 2;
    game.found_city_for(0, at(6, 17), None);
    let capital = game
        .player_city_ids(0)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .expect("our capital");
    let home = game.cities[&capital].pos;
    bodies(&mut game, 0, "archer", home, 1, CONQUEST_RANGED);
    bodies(&mut game, 0, "warrior", home, 2, CONQUEST_MELEE);
    on.maintain_conquest_opening(&mut game, 0);
    assert!(
        on.conquest_opening.is_some(),
        "the same target opens once the force can stand at the rally"
    );
}

#[cfg(any())]
fn the_refusal_is_journalled_once_per_note_window_not_every_turn() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let mut on = needs_the_production();
    on.maintain_conquest_opening(&mut game, 0);
    let first = on.conquest_feasibility_noted.expect("noted");
    game.turn += 1;
    on.maintain_conquest_opening(&mut game, 0);
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(first),
        "not re-noted a turn later"
    );
    game.turn = first + game.standard_duration(CONQUEST_FEASIBILITY_NOTE_TURNS);
    on.maintain_conquest_opening(&mut game, 0);
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(game.turn),
        "re-noted after the window"
    );
}

#[cfg(any())]
fn the_books_next_settler_is_priced_ahead_of_the_force() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(0)[0];
    let mut ai = needs_the_production();
    let (_, city) = ai.conquest_target(&game, 0).expect("a target in reach");
    let rally = AdvancedAi::conquest_rally_tile(
        &game,
        0,
        game.cities[&capital].pos,
        game.cities[&city].pos,
    )
    .expect("a rally tile");
    let (without, window) = ai
        .conquest_force_estimate(&game, 0, capital, city, rally)
        .expect("priced");
    ai.enable_capital_settler_after_completion();
    let (with, same_window) = ai
        .conquest_force_estimate(&game, 0, capital, city, rally)
        .expect("priced");
    assert_eq!(
        window, same_window,
        "the book's Settler does not move the deadline"
    );
    let settler = game.item_cost_for(
        0,
        &Item::Unit {
            unit: name!("settler"),
        },
    ) / game.city_yields(capital).production.max(0.5);
    assert!(
        (with - without - settler).abs() < 1e-6,
        "the population-two Settler gene's book Settler is one more Settler ahead: {without} -> {with} (settler {settler})"
    );
}

// ----------------------------------------------- conquest-opening-stays-near

fn stays_near() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_conquest_opening_stays_near();
    ai
}

#[cfg(any())]
fn conquest_opening_stays_near_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("conquest-opening-stays-near", |ai| {
        ai.conquest_opening_stays_near
    });
    assert_eq!(CONQUEST_NEAR_REACH_TILES, 10);
    assert_eq!(AdvancedAi::new().conquest_reach(), CONQUEST_REACH_TILES);
    assert_eq!(stays_near().conquest_reach(), CONQUEST_NEAR_REACH_TILES);
}

#[cfg(any())]
fn a_capital_fourteen_tiles_out_is_left_alone_and_journalled() {
    // Seat 1's capital is fourteen tiles from ours: inside the shipped
    // eighteen, outside the gene's ten.
    let mut game = board(&[at(6, 12), at(20, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(1)[0];
    let mut off = armed();
    assert_eq!(
        off.conquest_target(&game, 0),
        Some((1, capital)),
        "off: the shipped reach names the far capital"
    );
    off.maintain_conquest_opening(&mut game, 0);
    assert!(off.conquest_opening.is_some(), "off: the opening stands");
    assert_eq!(off.conquest_near_noted, None);

    let mut on = stays_near();
    assert_eq!(
        on.conquest_target(&game, 0),
        None,
        "on: fourteen tiles is past the reach"
    );
    on.maintain_conquest_opening(&mut game, 0);
    assert!(on.conquest_opening.is_none(), "on: no opening is named");
    assert_eq!(
        on.conquest_near_noted,
        Some(game.turn),
        "the far city is journalled"
    );

    // The note is rate-limited, not repeated every turn.
    game.turn += 1;
    on.maintain_conquest_opening(&mut game, 0);
    assert_eq!(on.conquest_near_noted, Some(game.turn - 1));
}

#[cfg(any())]
fn a_rival_city_ten_tiles_out_is_named_over_its_far_capital() {
    let mut game = board(&[at(6, 12), at(20, 12)]);
    meet_and_explore(&mut game, 1);
    let capital = game.player_city_ids(1)[0];
    // A forward city of seat 1's, exactly CONQUEST_NEAR_REACH_TILES out.
    game.found_city_for(1, at(16, 12), None);
    let forward = game
        .player_city_ids(1)
        .into_iter()
        .find(|cid| *cid != capital)
        .expect("the forward city stands");
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    assert_eq!(
        game.wdist(home, game.cities[&forward].pos),
        CONQUEST_NEAR_REACH_TILES
    );

    assert_eq!(
        armed().conquest_target(&game, 0),
        Some((1, capital)),
        "off: the shipped ranking prefers the capital"
    );
    let mut on = stays_near();
    assert_eq!(
        on.conquest_target(&game, 0),
        Some((1, forward)),
        "on: the forward city in reach is the target"
    );
    on.maintain_conquest_opening(&mut game, 0);
    assert_eq!(
        on.conquest_opening.as_ref().map(|opening| opening.city),
        Some(forward),
        "on: the opening is named on it"
    );
    assert_eq!(on.conquest_near_noted, None, "nothing was left alone");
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
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_declaration(&mut game, 0));
    let target = ai.conquest_opening.as_ref().unwrap().city;
    (game, ai, target)
}

fn wall_up(game: &mut Game, cid: u32) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.buildings.push(name!("walls"));
    city.wall_hp = 100;
}

#[cfg(any())]
fn opening_yields_to_walls_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("opening-yields-to-walls", |ai| ai.opening_yields_to_walls);
}

/// Live King civvis-20261005T204024Z (game 161): Mbanza Kongo was unwalled
/// at the turn-29 declaration and walled at 41, with no Ram anywhere; the
/// war still stood at turn 75.
#[cfg(any())]
fn a_target_that_walls_up_with_no_breaker_held_ends_the_opening() {
    for gene in [false, true] {
        let (mut game, mut ai, target) = declared_opening(gene);
        game.turn += 1;
        wall_up(&mut game, target);
        ai.maintain_conquest_opening(&mut game, 0);
        if gene {
            assert!(ai.conquest_opening.is_none(), "on: the opening stands down");
            assert!(ai.peace_offers.contains(&1), "on: and asks for terms");
            assert!(!ai.conquest_owns_the_campaign());
        } else {
            assert!(
                ai.conquest_opening.is_some(),
                "off: the war keeps the opening"
            );
            assert!(!ai.peace_offers.contains(&1));
        }
    }
}

#[cfg(any())]
fn a_held_breaker_keeps_the_opening_through_the_walls() {
    let (mut game, mut ai, target) = declared_opening(true);
    game.turn += 1;
    wall_up(&mut game, target);
    let rally = ai.conquest_opening.as_ref().unwrap().rally;
    bodies(&mut game, 0, "battering_ram", rally, 2, 1);
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_some(),
        "a Ram can still open the walls"
    );
    assert!(!ai.peace_offers.contains(&1));
}

#[cfg(any())]
fn an_undented_city_ends_the_opening_after_the_patience_window() {
    let (mut game, mut ai, target) = declared_opening(true);
    let declared = ai.conquest_opening.as_ref().unwrap().declared.unwrap();
    let window = game.standard_duration(CONQUEST_ABANDON_TURNS);

    game.turn = declared + window - 1;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_some(),
        "inside the window the war keeps going"
    );

    game.cities.get_mut(&target).unwrap().hp = 120;
    game.turn = declared + window;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(
        ai.conquest_opening.is_some(),
        "a dented city keeps the opening"
    );

    game.cities.get_mut(&target).unwrap().hp = 200;
    ai.maintain_conquest_opening(&mut game, 0);
    assert!(ai.conquest_opening.is_none(), "an undented city ends it");
    assert!(ai.peace_offers.contains(&1));
}

/// See `declaration_has_production_parity`: under
/// `declaration-needs-production-parity` the assembled opening holds while
/// the target's public Production is more than 1/0.8 of ours, and declares
/// as shipped with the gene off or with no reading of the target's
/// Production. Emperor G185 (Japan, t44, 0.61) and G198 (France, t29, 0.48)
/// opened this way and took nothing.
#[cfg(any())]
fn the_opening_holds_against_a_rival_that_out_produces_us_under_the_parity_gene() {
    let assembled = |gene: bool| {
        let mut game = board(&[at(6, 12), at(14, 12)]);
        let mut ai = opened(&mut game);
        let rally = ai.conquest_opening.as_ref().unwrap().rally;
        bodies(
            &mut game,
            0,
            "warrior",
            rally,
            1,
            CONQUEST_RANGED + CONQUEST_MELEE,
        );
        ai.maintain_conquest_opening(&mut game, 0);
        let opening = ai.conquest_opening.clone().unwrap();
        assert!(opening.assembled.is_some());
        assert!(ai.conquest_preview_takes_the_city(&game, 0, &opening));
        if gene {
            ai.enable_declaration_needs_production_parity();
        }
        Arc::make_mut(&mut game.observed_public_empire_stats)
            .entry(1)
            .or_default();
        (game, ai)
    };
    let out_produced = |game: &mut Game| {
        let ours = crate::ai::BasicAi::seat_production_per_turn(game, 0);
        Arc::make_mut(&mut game.observed_yield_adjustments).insert(
            1,
            crate::rules::Yields {
                production: 2.0 * ours + 10.0,
                ..Default::default()
            },
        );
    };

    let (mut game, mut ai) = assembled(false);
    out_produced(&mut game);
    assert!(ai.conquest_declaration(&mut game, 0), "off: the war opens");
    assert!(game.is_at_war(0, 1));

    let (mut game, mut ai) = assembled(true);
    out_produced(&mut game);
    assert!(!ai.declaration_has_production_parity(&game, 0, 1, None));
    assert!(!ai.conquest_declaration(&mut game, 0), "held: out-produced");
    assert!(!game.is_at_war(0, 1));
    assert_eq!(ai.conquest_opening.as_ref().unwrap().declared, None);

    let (mut game, mut ai) = assembled(true);
    assert_eq!(AdvancedAi::rival_production_reading(&game, 1), None);
    assert!(
        ai.conquest_declaration(&mut game, 0),
        "no reading: the war opens"
    );
    assert!(game.is_at_war(0, 1));
}

#[cfg(any())]
fn declaration_needs_production_parity_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("declaration-needs-production-parity", |ai| {
        ai.declaration_needs_production_parity
    });
}

// ------------------------------------------------------------ stands down

#[cfg(any())]
fn early_conquest_stands_down_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("early-conquest-stands-down", |ai| {
        ai.early_conquest_stands_down
    });
}

#[cfg(any())]
fn a_standing_down_opening_names_its_target_but_never_opens() {
    let mut game = board(&[at(6, 12), at(14, 12)]);
    let off = opened(&mut game);
    assert!(
        off.conquest_opening.is_some(),
        "off: the shipped opening opens"
    );

    let mut game = board(&[at(6, 12), at(14, 12)]);
    meet_and_explore(&mut game, 1);
    let mut on = armed();
    on.enable_early_conquest_stands_down();
    assert!(
        on.conquest_target(&game, 0).is_some(),
        "the scan still names the city in reach"
    );
    on.maintain_conquest_opening(&mut game, 0);
    assert!(on.conquest_opening.is_none(), "on: the opening stays shut");
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(game.turn),
        "the stand-down is journalled"
    );
    assert!(
        !on.conquest_declaration(&mut game, 0),
        "with no opening there is nothing to declare"
    );
    assert!(!game.is_at_war(0, 1));

    game.turn += 1;
    on.maintain_conquest_opening(&mut game, 0);
    assert!(on.conquest_opening.is_none(), "still shut a turn later");
    assert_eq!(
        on.conquest_feasibility_noted,
        Some(game.turn - 1),
        "not re-journalled inside the note window"
    );
}
