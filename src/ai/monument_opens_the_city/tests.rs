//! `monument-first`: the capital's Monument follows the opening's first build.
use super::*;
use crate::game::{HostMenuEntry, Item};

/// A founded capital of two citizens on open grassland, one Warrior home,
/// the live book (Scout, Settler, Builder, Monument), 50 Production banked
/// on the Monument so it finishes inside the cap whatever the tiles yield,
/// and the gene as `on` says.
fn opening(on: bool) -> (Game, BasicAi, u32) {
    opening_with(on, false)
}

/// [`opening`], with a barbarian player on the board when asked.
fn opening_with(on: bool, barbarians: bool) -> (Game, BasicAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_780, 250, 0, barbarians);
    // Rome's Trajan's Column founds every city with a Monument.
    g.players[0].civ = "Gran Colombia".to_string();
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = g.player_city_ids(0)[0];
    let home = g.cities[&capital].pos;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.spawn_test_unit("warrior", 0, home);
    g.players[0].explored.clear();
    g.players[0].explored.insert(home);
    let city = g.cities.get_mut(&capital).unwrap();
    city.pop = 2;
    city.production_progress
        .insert(Game::item_progress_key(&monument()), 50.0);
    let mut ai = BasicAi::new();
    ai.recon_replacement = false;
    (ai.w.open0, ai.w.open1, ai.w.open2, ai.w.open3) = (0.0, 3.0, 2.0, 5.0);
    ai.monument_first = on;
    (g, ai, capital)
}

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: crate::name::Name::new(name),
    }
}

/// The capital finishes the head of its queue: a unit stands at home, a
/// building stands in the city, and the queue is empty.
fn complete(g: &mut Game, capital: u32) {
    let city = g.cities.get_mut(&capital).unwrap();
    let head = city
        .queue
        .first()
        .cloned()
        .expect("the capital is building");
    city.queue.clear();
    let home = city.pos;
    match head {
        Item::Unit { unit } => {
            g.spawn_test_unit(unit.as_str(), 0, home);
        }
        Item::Building { building } => {
            g.cities.get_mut(&capital).unwrap().buildings.push(building);
        }
        other => panic!("the opening builds units and buildings, not {other:?}"),
    }
}

/// The defect: after the book's Scout a capital of two citizens goes straight
/// to the book's Settler, and the Monument's own slot is never reached. With
/// the gene the Monument is the second build, it spends no book slot, and the
/// Settler follows it.
#[cfg(any())]
fn the_monument_follows_the_scout_and_the_book_plays_on() {
    for on in [false, true] {
        let (mut g, mut ai, capital) = opening(on);
        ai.cities(&mut g, 0);
        assert_eq!(g.cities[&capital].queue[0], unit("scout"), "on={on}");
        assert_eq!(ai.book_pos, 1);
        complete(&mut g, capital);
        ai.cities(&mut g, 0);
        if !on {
            assert_eq!(g.cities[&capital].queue[0], unit("settler"));
            assert_eq!(ai.book_pos, 2);
            continue;
        }
        assert_eq!(g.cities[&capital].queue[0], monument());
        assert_eq!(ai.book_pos, 1, "the Monument spends no book slot");
        complete(&mut g, capital);
        ai.cities(&mut g, 0);
        assert_eq!(g.cities[&capital].queue[0], unit("settler"));
        assert_eq!(ai.book_pos, 2);
    }
}

/// The Scout is still the capital's first build: before the book's first
/// slot is played the Monument is not asked for.
#[cfg(any())]
fn the_monument_is_never_the_first_build() {
    let (mut g, mut ai, capital) = opening(true);
    assert_eq!(ai.book_pos, 0);
    assert!(!ai.play_monument_after_the_first_build(&mut g, 0, capital));
    assert!(g.cities[&capital].queue.is_empty());
}

/// A Monument an emergency took the queue from is asked for again at the
/// next empty queue, with its progress.
#[cfg(any())]
fn a_displaced_monument_is_asked_for_again() {
    let (mut g, mut ai, capital) = opening(true);
    ai.book_pos = 1;
    assert!(ai.play_monument_after_the_first_build(&mut g, 0, capital));
    g.cities.get_mut(&capital).unwrap().queue = vec![unit("warrior")];
    assert!(!ai.play_monument_after_the_first_build(&mut g, 0, capital));
    complete(&mut g, capital);
    assert!(ai.play_monument_after_the_first_build(&mut g, 0, capital));
    assert_eq!(g.cities[&capital].queue[0], monument());
}

#[cfg(any())]
fn the_opening_monument_is_bounded() {
    for case in 0..8 {
        // Case 5 needs a barbarian player on the board.
        let (mut g, mut ai, capital) = opening_with(true, case == 5);
        ai.book_pos = 1;
        let home = g.cities[&capital].pos;
        let near = g
            .nbrs(home)
            .into_iter()
            .find(|pos| g.map.tiles.contains_key(pos))
            .unwrap();
        match case {
            0 => ai.monument_first = false,
            1 => ai.skip_opening_book(),
            2 => ai.rush_military_floor = 3,
            3 => g
                .cities
                .get_mut(&capital)
                .unwrap()
                .queue
                .push(unit("warrior")),
            4 => g
                .cities
                .get_mut(&capital)
                .unwrap()
                .buildings
                .push(crate::name!("monument")),
            5 => {
                // A barbarian in sight beside the capital, at peace with
                // every major.
                let barbarians = g.barb_pid.expect("fixture: a barbarian player");
                g.spawn_test_unit("warrior", barbarians, near);
                g.players[0].turn_visible.insert(near);
            }
            6 => {
                // At war with a major, nobody in sight.
                g.at_war.insert((0, 1));
            }
            7 => ai.minor = true,
            _ => unreachable!(),
        }
        let before = g.cities[&capital].queue.clone();
        assert!(
            !ai.play_monument_after_the_first_build(&mut g, 0, capital),
            "case {case}"
        );
        assert_eq!(g.cities[&capital].queue, before, "case {case}");
    }
}

/// The host's own quote decides the cap: a Monument it prices at six turns
/// is started, one at thirty is not (the cap is twenty at Standard).
#[cfg(any())]
fn a_monument_past_the_cap_waits() {
    for (turns, starts) in [(6.0, true), (30.0, false)] {
        let (mut g, mut ai, capital) = opening(true);
        ai.book_pos = 1;
        std::sync::Arc::make_mut(&mut g.host_buildable).insert(
            capital,
            [(
                Game::production_block_key(&monument()),
                HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(turns),
                },
            )]
            .into_iter()
            .collect(),
        );
        assert_eq!(
            ai.play_monument_after_the_first_build(&mut g, 0, capital),
            starts,
            "a {turns}-turn Monument"
        );
    }
}
