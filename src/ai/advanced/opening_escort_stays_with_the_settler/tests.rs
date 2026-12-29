//! `opening-escort-stays-with-the-settler`: the boards copy the shape of
//! hotseat check game `crash-p4-fa` seat p1 (Greece): a seat with no city,
//! its Settler and one Warrior, everything beyond three plots of the start
//! in fog, no enemy in sight. Off, the Warrior is the empire's explorer and
//! walks into the fog (the live seat's one-step `move`s west, turns 1-2); on,
//! it stays on or beside the Settler, and after the founding holds the city
//! while it is the seat's only soldier.

use super::*;
use crate::game::Game;
use crate::Pos;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// The start: the Settler's plot.
fn start() -> Pos {
    at(15, 12)
}

/// A flat grassland world on turn 1: seat 0 holds no city and no unit, and
/// has seen only the plots within three of the start.
fn world() -> Game {
    let mut g = Game::new_full(2, 30, 24, 61_128, 250, 0, true);
    g.current = 0;
    g.turn = 1;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
    }
    g.players[0].explored = g.wdisk(start(), 3).into_iter().collect();
    g
}

fn spawn(g: &mut Game, kind: &str, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, 0, pos);
    let full = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = full;
    unit.moved = false;
    unit.acted = false;
    uid
}

fn seat(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    // Both arms are set, not just the on one: a published genome that turns
    // the gene on by default would otherwise run the "off" seat with it on
    // (#6679's 2,026-game batch did exactly that, and two tests went red).
    if on {
        ai.enable_opening_escort_stays_with_the_settler();
    } else {
        ai.disable_opening_escort_stays_with_the_settler();
    }
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

/// The Warrior's whole turn, as the unit pass asks for it. Returns where it
/// ended.
fn warrior_turn(ai: &mut AdvancedAi, g: &mut Game, warrior: u32) -> Pos {
    let plan = ai.assess(g, 0);
    ai.advance_unit_serial(g, 0, warrior, &plan, false, false);
    g.units[&warrior].pos
}

fn gene_lines(ai: &AdvancedAi) -> usize {
    ai.base
        .journal
        .since(u64::MAX)
        .thoughts
        .iter()
        .filter(|thought| {
            thought
                .detail
                .contains("opening-escort-stays-with-the-settler:")
        })
        .count()
}

#[test]
fn the_gene_is_registered_opt_in_and_ships_off() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "opening-escort-stays-with-the-settler",
        |ai| ai.opening_escort_stays_with_the_settler,
    );
}

/// Turn 1: the Warrior beside the Settler. Off it walks off into the fog;
/// on it steps onto the Settler's plot (a Settler and a soldier share one).
#[test]
fn the_first_warrior_explores_off_and_joins_the_settler_on() {
    let mut g = world();
    let settler = spawn(&mut g, "settler", start());
    let warrior = spawn(&mut g, "warrior", at(14, 12));

    let mut off_game = g.clone();
    let mut off = seat(false);
    let to = warrior_turn(&mut off, &mut off_game, warrior);
    assert!(
        off_game.wdist(to, off_game.units[&settler].pos) >= 2,
        "off: the Warrior explores away from the Settler, to {to:?}"
    );
    assert_eq!(gene_lines(&off), 0);

    let mut on = seat(true);
    let to = warrior_turn(&mut on, &mut g, warrior);
    assert_eq!(
        to, g.units[&settler].pos,
        "on: the Warrior joins the Settler"
    );
    assert!(
        !g.units[&warrior].fortified,
        "it walked this turn, so it sends no fortify that cannot take"
    );
    assert!(gene_lines(&on) > 0);
}

/// A Warrior that already shares the Settler's plot and has not moved holds
/// there and fortifies.
#[test]
fn a_warrior_on_the_settlers_plot_holds_and_fortifies() {
    let mut g = world();
    let settler = spawn(&mut g, "settler", start());
    let warrior = spawn(&mut g, "warrior", start());
    let mut on = seat(true);
    let to = warrior_turn(&mut on, &mut g, warrior);
    assert_eq!(to, g.units[&settler].pos);
    assert!(
        g.units[&warrior].fortified,
        "it had not moved, so it fortifies"
    );
    assert!(gene_lines(&on) > 0);
}

/// Turn 2 of the live game: the Warrior three plots off. On, it walks back
/// to the Settler with its two moves; off, it does not come back.
#[test]
fn a_warrior_three_plots_off_walks_back_to_the_settler() {
    let mut g = world();
    let settler = spawn(&mut g, "settler", start());
    let warrior = spawn(&mut g, "warrior", at(12, 12));
    assert_eq!(g.wdist(g.units[&warrior].pos, start()), 3);

    let mut off_game = g.clone();
    let to = warrior_turn(&mut seat(false), &mut off_game, warrior);
    assert!(
        off_game.wdist(to, start()) >= 2,
        "off: it stays off the Settler, at {to:?}"
    );

    let mut on = seat(true);
    let to = warrior_turn(&mut on, &mut g, warrior);
    assert!(
        g.wdist(to, g.units[&settler].pos) <= 1,
        "on: it walks back beside the Settler, at {to:?}"
    );
    assert!(
        !g.units[&warrior].fortified,
        "it walked this turn, so it does not send a fortify that cannot take"
    );
}

/// Only the soldier nearest the Settler escorts; a second soldier plays on as
/// before, the same in both arms.
#[test]
fn only_the_soldier_nearest_the_settler_escorts() {
    let mut g = world();
    spawn(&mut g, "settler", start());
    let near = spawn(&mut g, "warrior", at(14, 12));
    let far = spawn(&mut g, "warrior", at(12, 14));
    let mut off_game = g.clone();
    let off_to = warrior_turn(&mut seat(false), &mut off_game, far);
    let mut on = seat(true);
    let on_to = warrior_turn(&mut on, &mut g, far);
    assert_eq!(on_to, off_to, "the farther soldier is untouched");
    assert_eq!(gene_lines(&on), 0);
    let to = warrior_turn(&mut on, &mut g, near);
    assert!(g.wdist(to, start()) <= 1, "the nearer one escorts: {to:?}");
}

/// After the founding: the seat's only soldier, three plots out, walks back
/// to hold the city; with a second unit that fights or scouts, both arms
/// play the same.
#[test]
fn a_lone_soldier_holds_the_only_city_until_a_second_unit_exists() {
    let mut g = world();
    g.found_city_for(0, start(), None);
    let warrior = spawn(&mut g, "warrior", at(12, 12));

    let mut off_game = g.clone();
    let off_to = warrior_turn(&mut seat(false), &mut off_game, warrior);
    assert!(
        off_game.wdist(off_to, start()) >= 2,
        "off: the lone Warrior explores, at {off_to:?}"
    );
    let mut on_game = g.clone();
    let on_to = warrior_turn(&mut seat(true), &mut on_game, warrior);
    assert!(
        on_game.wdist(on_to, start()) <= 1,
        "on: it walks back to the city, at {on_to:?}"
    );

    // A Scout now exists: the Warrior is no longer alone.
    spawn(&mut g, "scout", at(18, 12));
    let mut off_game = g.clone();
    let off_to = warrior_turn(&mut seat(false), &mut off_game, warrior);
    let mut on = seat(true);
    let on_to = warrior_turn(&mut on, &mut g, warrior);
    assert_eq!(on_to, off_to, "with a second unit, nothing changes");
    assert_eq!(gene_lines(&on), 0);
}

#[test]
fn probe_which_rule_keeps_it_home() {
    let (off, on): (&[&str], &[&str]) = (&["luxury-buy-asks", "racer-spies-search-for-the-pad", "statue-city-starts-the-routes", "science-denounce-names-the-leader", "air-fire-counts-on-the-city", "city-campaign-2", "nearly-built-keeps-its-queue", "religion-seat-second-city-first", "adaptive-and-diplomat-monuments", "diplo-wonder-takes-the-chops", "stacked-soldiers-step-apart", "boost-first-research", "trade-growth-to-district", "immortal-skips-the-prophet-race", "band-bank-bars-people-under-fire"], &["guns-stay-out-of-reach-3", "come-ashore", "staged-siege-keeps-its-breakers", "luxury-asks-twice-a-week", "falling-city-calls-the-takers", "launcher-war-serves-every-lane", "culture-core-ends-expansion", "domination-specializes-earlier", "settler-pump-leans-on-production", "research-parks-at-boost-line", "safe-capital-yields-the-falling-city", "declaration-needs-a-capture", "campaign-weighs-the-tourism-leader", "besieged-capital-holds-the-chest", "tribute-warms-the-neighbour"]);
    let ends = |change: &dyn Fn(&mut AdvancedAi)| {
        let mut g = world();
        spawn(&mut g, "settler", start());
        let warrior = spawn(&mut g, "warrior", at(14, 12));
        let mut ai = seat(false);
        change(&mut ai);
        let first = warrior_turn(&mut ai, &mut g, warrior);
        let mut g = world();
        g.found_city_for(0, start(), None);
        let warrior = spawn(&mut g, "warrior", at(12, 12));
        let mut ai = seat(false);
        change(&mut ai);
        let second = warrior_turn(&mut ai, &mut g, warrior);
        (first, second)
    };
    println!("PROBE start {:?} as it is {:?}", start(), ends(&|_| ()));
    let set = |ai: &mut AdvancedAi, tag: &str, to: bool| {
        let row = crate::ai::gene(tag).unwrap();
        if to { (row.enable)(ai) } else { (row.disable)(ai) }
    };
    println!("PROBE all {:?}", ends(&|ai| { off.iter().for_each(|t| set(ai, t, false)); on.iter().for_each(|t| set(ai, t, true)); }));
    for tag in off { println!("PROBE without {tag} {:?}", ends(&|ai| set(ai, tag, false))); }
    for tag in on { println!("PROBE with {tag} {:?}", ends(&|ai| set(ai, tag, true))); }
}
