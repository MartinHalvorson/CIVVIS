use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::Ai;
use crate::reasoning::Journal;

const HEADLINE: &str = "The opening book closes at the second city";

/// One major: its capital founded and every unit removed, a second city of
/// ours five to eight tiles away when asked, turn 30, and the capital
/// training a Warrior so the book has no idle queue to play into.
fn empire(second: bool) -> (Game, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_431, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    if second {
        let home = game.cities[&capital].pos;
        let mut sites: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                (5..=8).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort();
        let site = *sites.first().expect("fixture: a second site");
        game.place_city(0, site, None);
        assert_eq!(game.player_city_ids(0).len(), 2, "fixture: two cities");
    }
    game.turn = 30;
    game.cities.get_mut(&capital).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("warrior"),
    }];
    (game, capital)
}

/// A seat whose book has played one slot (the opening Scout), as the duel's
/// had from turn 2 to turn 27, journaling into `journal`.
fn seat(on: bool, journal: &Journal) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.attach_journal(journal.handle());
    ai.base.book_pos = 1;
    if on {
        ai.enable_second_city_closes_the_book();
    }
    ai
}

fn closings(journal: &Journal) -> usize {
    journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.headline == HEADLINE)
        .count()
}

#[cfg(any())]
fn the_gene_is_registered_opt_in_and_ships_off() {
    opt_in_off_in_both_controllers("second-city-closes-the-book", |ai| {
        ai.second_city_closes_the_book
    });
}

/// Two cities and the book at its second slot: on, the book is played and
/// the journal says so once; off, or with one city, the book keeps its place.
#[cfg(any())]
fn the_book_closes_once_the_second_city_stands() {
    let (two, _) = empire(true);
    let (one, _) = empire(false);

    let journal = Journal::recording();
    let mut on = seat(true, &journal);
    on.base.book_settler_pending = true;
    on.close_the_book_at_the_second_city(&two, 0);
    assert!(on.base.opening_book_played(), "two cities close the book");
    assert!(
        !on.base.book_settler_pending,
        "the held Settler goes with it"
    );
    assert_eq!(closings(&journal), 1);
    on.close_the_book_at_the_second_city(&two, 0);
    assert_eq!(closings(&journal), 1, "a closed book is not closed again");

    let journal = Journal::recording();
    let mut off = seat(false, &journal);
    off.close_the_book_at_the_second_city(&two, 0);
    assert_eq!(off.base.book_pos, 1, "off: the book keeps its place");
    assert_eq!(closings(&journal), 0);

    let journal = Journal::recording();
    let mut alone = seat(true, &journal);
    alone.close_the_book_at_the_second_city(&one, 0);
    assert_eq!(alone.base.book_pos, 1, "one city: the book keeps its place");
    assert_eq!(closings(&journal), 0);
}

/// The production pass reads it: a turn played with two cities leaves the
/// book closed with the gene and open without it; with one city it stays open.
#[cfg(any())]
fn the_turn_closes_the_book_at_the_second_city() {
    let play = |on: bool, second: bool| {
        let (mut game, _) = empire(second);
        let journal = Journal::recording();
        let mut ai = seat(on, &journal);
        ai.take_turn(&mut game, 0);
        (ai.base.opening_book_played(), closings(&journal))
    };
    assert_eq!(play(true, true), (true, 1), "on, two cities: closed");
    assert_eq!(play(false, true), (false, 0), "off: the book stays open");
    assert_eq!(
        play(true, false),
        (false, 0),
        "one city: the book stays open"
    );
}
