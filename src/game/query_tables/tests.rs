//! A guard opens its own tables, shuts the ones it opened, and leaves the rest
//! alone.

use super::*;

/// How many answers a table holds; `None` when it is shut.
fn held<K: Hash + Eq, V>(table: &Table<K, V>) -> Option<usize> {
    table.entries().map(|entries| entries.len())
}

fn board() -> Game {
    Game::new_full(2, 24, 16, 91_730, 160, 1, false)
}

#[test]
fn a_table_keeps_only_while_it_is_open() {
    let table = Table::default();
    assert_eq!(table.remembered(1, || "worked out"), "worked out");
    table.keep(2, "put by");
    assert_eq!((table.get(&1), table.get(&2)), (None, None));
    assert!(table.open(), "it was shut");
    assert!(!table.open(), "it is open already");
    assert_eq!(table.remembered(1, || "first"), "first");
    assert_eq!(table.remembered(1, || "second"), "first");
    table.keep_all([(2, "put by")]);
    assert_eq!(table.peek(&2).as_deref(), Some(&"put by"));
    table.shut();
    assert_eq!((table.get(&1), table.get(&2)), (None, None));
}

#[test]
fn a_table_that_grew_large_gives_its_memory_back() {
    let table = Table::default();
    let capacity_after = |answers: usize| {
        table.open();
        table.keep_all((0..answers).map(|at| (at, at)));
        table.shut();
        table.kept.borrow().capacity()
    };
    assert!(capacity_after(20) >= 20);
    // The plots of a large empire: the next query finds the room ready.
    assert!(capacity_after(1_500) >= 1_500);
    assert!(capacity_after(20) >= 1_500);
    assert!(table.kept.borrow().is_empty());
    assert_eq!(capacity_after(2_000), 0);
}

#[test]
fn each_guard_opens_its_own_tables() {
    let game = board();
    let tables = &game.memo;
    let open = || {
        [
            tables.yields.is_open(),
            tables.movement.is_open(),
            tables.suzerain.is_open(),
            tables.tile_yields.is_open(),
        ]
    };
    assert_eq!(open(), [false; 4]);
    {
        let _full = game.query_memo();
        assert_eq!(open(), [true; 4]);
    }
    {
        let _city = game.city_yields_query_memo();
        assert_eq!(open(), [true, false, true, false]);
    }
    {
        let _movement = game.movement_query_memo();
        assert_eq!(open(), [false, true, true, false]);
    }
    assert_eq!(open(), [false; 4]);
}

/// A full scope inside a route search used to throw the search's tables away,
/// and to leave it without any.
#[test]
fn a_guard_leaves_what_an_outer_one_opened() {
    let game = board();
    let tables = &game.memo;
    let unit = *game.units.keys().next().unwrap();
    let outer = game.movement_query_memo();
    game.traversal_class(unit);
    assert_eq!(held(&tables.traversal), Some(1));
    {
        let inner = game.query_memo();
        assert!(inner.is_outermost(), "it opened the cities' tables");
        assert!(!game.query_memo().is_outermost());
        assert_eq!(held(&tables.traversal), Some(1));
        assert_eq!(held(&tables.yields), Some(0));
    }
    assert_eq!(held(&tables.traversal), Some(1));
    assert_eq!(held(&tables.yields), None);
    drop(outer);
    assert_eq!(held(&tables.traversal), None);
}

#[test]
fn guards_that_end_out_of_order_leave_nothing_open() {
    let game = board();
    let tables = &game.memo;
    let first = game.movement_query_memo();
    let second = game.city_yields_query_memo();
    drop(first);
    assert_eq!(held(&tables.movement), None);
    assert_eq!(held(&tables.suzerain), Some(0), "the second still uses it");
    drop(second);
    assert_eq!(held(&tables.suzerain), None);
    assert_eq!(tables.scopes.get(), 0);
}
