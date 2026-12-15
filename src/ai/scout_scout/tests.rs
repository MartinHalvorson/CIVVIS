//! `scout-scout-opening`.
use super::*;
use crate::ai::advanced::AdvancedAi;

/// A founded capital on open grassland, one Warrior home, the live book
/// (Scout, Settler, Builder, Slinger) and the gene as `on` says.
fn opening(on: bool) -> (Game, BasicAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_780, 250, 0, false);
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
    let mut ai = BasicAi::new();
    ai.recon_replacement = false;
    (ai.w.open0, ai.w.open1, ai.w.open2, ai.w.open3) = (0.0, 3.0, 2.0, 4.0);
    ai.scout_scout_opening = on;
    (g, ai, capital)
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: crate::name::Name::new(name),
    }
}

/// The capital finishes the head of its queue: the queue empties and the
/// unit stands at home.
fn complete(g: &mut Game, capital: u32) {
    let city = g.cities.get_mut(&capital).unwrap();
    let Some(Item::Unit { unit }) = city.queue.first().cloned() else {
        panic!("the capital is training a unit");
    };
    city.queue.clear();
    let home = city.pos;
    g.spawn_test_unit(unit.as_str(), 0, home);
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.scout_scout_opening);
    let gene = crate::ai::advanced::GENES
        .iter()
        .find(|gene| gene.tag == "scout-scout-opening")
        .expect("the gene is registered");
    (gene.enable)(&mut ai);
    assert!(ai.scout_scout_opening);
    (gene.disable)(&mut ai);
    assert!(!ai.scout_scout_opening);
}

/// The defect: after the book's Scout the capital moves on to the book's
/// Settler. With the gene the second Scout comes first, and the book's
/// Settler follows it without losing its slot.
#[cfg(any())]
fn the_second_scout_follows_the_first_and_the_book_plays_on() {
    for on in [false, true] {
        let (mut g, mut ai, capital) = opening(on);
        g.cities.get_mut(&capital).unwrap().pop = 2;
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
        assert_eq!(g.cities[&capital].queue[0], unit("scout"));
        assert_eq!(ai.book_pos, 1, "the second Scout spends no book slot");
        assert!(ai.second_scout_ordered);
        complete(&mut g, capital);
        ai.cities(&mut g, 0);
        assert_eq!(g.cities[&capital].queue[0], unit("settler"));
        assert_eq!(ai.book_pos, 2);
    }
}

#[cfg(any())]
fn the_second_scout_is_bounded_and_does_not_duplicate_or_preempt() {
    for case in 0..9 {
        let (mut g, mut ai, capital) = opening(true);
        let home = g.cities[&capital].pos;
        g.spawn_test_unit("scout", 0, home);
        match case {
            0 => ai.scout_scout_opening = false,
            1 => {
                let scout = g
                    .player_unit_ids(0)
                    .into_iter()
                    .find(|uid| g.units[uid].kind == "scout")
                    .unwrap();
                g.remove_unit(scout);
            }
            2 => {
                g.spawn_test_unit("scout", 0, home);
            }
            3 => g
                .cities
                .get_mut(&capital)
                .unwrap()
                .queue
                .push(unit("warrior")),
            4 => g.turn = g.standard_duration(SECOND_SCOUT_BY_TURNS),
            5 => ai.second_scout_ordered = true,
            6 => g.cities.get_mut(&capital).unwrap().is_capital = false,
            7 => ai.minor = true,
            8 => {
                let site = g
                    .map
                    .tiles
                    .keys()
                    .copied()
                    .find(|pos| g.wdist(home, *pos) == 6)
                    .unwrap();
                let settler = g.spawn_test_unit("settler", 0, site);
                g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
                assert_eq!(g.player_city_ids(0).len(), 2);
            }
            _ => unreachable!(),
        }
        let before = g.cities[&capital].queue.clone();
        assert!(
            !ai.play_scout_scout_opening(&mut g, 0, capital),
            "case {case}"
        );
        assert_eq!(g.cities[&capital].queue, before, "case {case}");
    }
}

#[cfg(any())]
fn the_second_scout_is_ordered_once_a_game() {
    let (mut g, mut ai, capital) = opening(true);
    let home = g.cities[&capital].pos;
    g.spawn_test_unit("scout", 0, home);
    assert!(ai.play_scout_scout_opening(&mut g, 0, capital));
    assert_eq!(g.cities[&capital].queue, vec![unit("scout")]);
    // The second Scout is lost before it stands: no third order.
    g.cities.get_mut(&capital).unwrap().queue.clear();
    assert!(!ai.play_scout_scout_opening(&mut g, 0, capital));
}
