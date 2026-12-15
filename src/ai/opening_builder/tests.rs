use super::*;

/// A one-city opening: the capital founded on open grassland, its queue
/// empty, a Warrior at home and nothing else on the board.
fn opening() -> (Game, BasicAi, u32) {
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
    let mut ai = BasicAi::new();
    ai.opening_builder_after_the_first_settler = true;
    (g, ai, capital)
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

#[cfg(any())]
fn the_capital_trains_a_builder_once_its_first_settler_walks() {
    let (mut g, mut ai, capital) = opening();
    // No Settler out yet: the opening is not this gene's to take.
    assert!(!ai.play_opening_builder(&mut g, 0, capital, 1, 0, 0));
    assert!(g.cities[&capital].queue.is_empty());

    assert!(ai.play_opening_builder(&mut g, 0, capital, 1, 1, 0));
    assert_eq!(g.cities[&capital].queue, vec![builder()]);
    assert!(ai.opening_builder_paid);

    // Once a game: after the receipt the step never fires again.
    g.cities.get_mut(&capital).unwrap().queue.clear();
    assert!(!ai.play_opening_builder(&mut g, 0, capital, 2, 0, 0));
}

#[cfg(any())]
fn an_empire_that_already_holds_a_builder_is_left_alone() {
    let (mut g, mut ai, capital) = opening();
    assert!(!ai.play_opening_builder(&mut g, 0, capital, 2, 1, 1));
    assert!(g.cities[&capital].queue.is_empty());
}

#[cfg(any())]
fn the_step_is_off_without_the_gene() {
    let (mut g, mut ai, capital) = opening();
    ai.opening_builder_after_the_first_settler = false;
    assert!(!ai.play_opening_builder(&mut g, 0, capital, 2, 1, 0));
}

#[cfg(any())]
fn a_major_war_keeps_the_queue_for_the_ordinary_picker() {
    let (mut g, mut ai, capital) = opening();
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    assert!(!ai.play_opening_builder(&mut g, 0, capital, 2, 1, 0));
    assert!(g.cities[&capital].queue.is_empty());
}

#[cfg(any())]
fn the_controller_queues_the_builder_ahead_of_the_next_settler() {
    let (mut g, mut ai, capital) = opening();
    g.cities.get_mut(&capital).unwrap().pop = 2;
    ai.capital_settler_after_completion = true;
    let home = g.cities[&capital].pos;
    g.spawn_test_unit("settler", 0, home);
    ai.cities(&mut g, 0);
    assert_eq!(g.cities[&capital].queue[0], builder());
}

/// The capital's queue headed by a Builder with all but `short` of its
/// Production in, and the opening book's Settler held for the population
/// floor the capital has reached.
fn held_settler_behind_a_builder(short: f64) -> (Game, BasicAi, u32) {
    let (mut g, mut ai, capital) = opening();
    g.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder(),
        },
    )
    .unwrap();
    let cost = g.item_cost_for_city(0, capital, &builder());
    let city = g.cities.get_mut(&capital).unwrap();
    city.pop = 2;
    city.production = cost - short;
    ai.book_settler_pending = true;
    (g, ai, capital)
}

/// Owner's hot seat game `p5-pericles-20261204T0221Z` p2, turn 9: a Builder
/// 23 of 25 done is not displaced by the held Settler; the hold plays the
/// turn after. With the flag off, and with the Builder more than a turn
/// from done, the Settler takes the queue as before.
#[cfg(any())]
fn a_builder_done_this_turn_keeps_the_queue_from_the_held_settler() {
    let (g, mut stock, capital) = held_settler_behind_a_builder(1.0);
    assert!(
        g.city_yields(capital).production >= 1.0,
        "fixture: the capital pays the last point this turn"
    );
    let mut off = g.clone();
    let started = stock.play_pending_book_settler(&mut off, 0);
    assert!(!stock.book_settler_pending(), "off: the hold is spent");
    assert_eq!(
        started,
        off.cities[&capital].queue != vec![builder()],
        "off: a started Settler displaced the Builder"
    );

    let (mut on, mut ai, capital) = held_settler_behind_a_builder(1.0);
    ai.builder_finishes_before_the_settler = true;
    assert!(!ai.play_pending_book_settler(&mut on, 0));
    assert!(ai.book_settler_pending(), "on: the hold waits a turn");
    assert_eq!(on.cities[&capital].queue, vec![builder()]);

    // More than a turn from done: the hold is not this rule's to keep.
    let (mut far, mut ai, capital) = held_settler_behind_a_builder(1.0);
    ai.builder_finishes_before_the_settler = true;
    let rate = far.city_yields(capital).production;
    far.cities.get_mut(&capital).unwrap().production -= rate + 1.0;
    ai.play_pending_book_settler(&mut far, 0);
    assert!(
        !ai.book_settler_pending(),
        "far from done: the hold is spent"
    );
}

/// The same game, turns 14 and 17: a Builder banked within a turn of done
/// takes the capital's empty queue; one banked further off, a queue already
/// in use and the flag off leave the queue alone.
#[cfg(any())]
fn a_builder_banked_a_turn_from_done_takes_the_empty_queue() {
    let (mut g, mut ai, capital) = opening();
    let cost = g.item_cost_for_city(0, capital, &builder());
    let key = Game::item_progress_key(&builder());
    g.cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .insert(key.clone(), cost - 1.0);

    assert!(!ai.resume_nearly_done_builder(&mut g.clone(), 0, capital));

    ai.builder_finishes_before_the_settler = true;
    let mut on = g.clone();
    assert!(ai.resume_nearly_done_builder(&mut on, 0, capital));
    assert_eq!(on.cities[&capital].queue, vec![builder()]);
    assert!(on.cities[&capital].production >= cost - 1.0);
    // The queue is in use now: nothing more to resume.
    assert!(!ai.resume_nearly_done_builder(&mut on, 0, capital));
    // One try: a board that shows it banked again the turn after (the host
    // did not take it) is left to the Settler, until the bank is seen empty.
    let mut refused = g.clone();
    assert!(
        ai.resume_nearly_done_builder(&mut refused.clone(), 0, capital),
        "the same turn's next frame decides the same"
    );
    refused.turn += 1;
    assert!(!ai.resume_nearly_done_builder(&mut refused.clone(), 0, capital));
    let mut cleared = refused.clone();
    cleared
        .cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .remove(&key);
    assert!(!ai.resume_nearly_done_builder(&mut cleared, 0, capital));
    assert!(
        ai.resume_nearly_done_builder(&mut refused, 0, capital),
        "banked afresh after the bank was seen empty"
    );
    ai.banked_builder_resumed = None;

    // A live host's board keeps the paused Builder's work in its own bank
    // (`host_saved_work`), and the city's bank is not read there.
    let mut hosted = g.clone();
    let home = hosted.cities[&capital].pos;
    std::sync::Arc::make_mut(&mut hosted.host_observed).insert(home);
    assert!(
        !ai.resume_nearly_done_builder(&mut hosted.clone(), 0, capital),
        "live host: the city's bank is not the host's"
    );
    std::sync::Arc::make_mut(&mut hosted.host_saved_work)
        .entry(capital)
        .or_default()
        .insert(key.clone(), cost - 1.0);
    assert!(ai.resume_nearly_done_builder(&mut hosted, 0, capital));
    assert_eq!(hosted.cities[&capital].queue, vec![builder()]);

    let mut far = g.clone();
    let rate = far.city_yields(capital).production;
    far.cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .insert(key, cost - rate - 2.0);
    assert!(!ai.resume_nearly_done_builder(&mut far, 0, capital));
    assert!(far.cities[&capital].queue.is_empty());
}
