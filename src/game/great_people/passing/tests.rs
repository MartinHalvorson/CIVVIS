use super::*;
use crate::game::Action;

const KIND: &str = "general";

/// Three civilizations with a capital each, player 0 to move. `people` sit at the board.
fn table(people: &[usize]) -> Game {
    let mut game = Game::new_full(3, 40, 26, 11_406, 300, 0, false);
    for pid in 0..3 {
        let mut units = game.player_unit_ids(pid).into_iter();
        let settler = units
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    game.human_seats.extend(people.iter().copied());
    game
}

fn bank(game: &mut Game, pid: usize, points: f64) {
    game.players[pid].gpp.insert(KIND.to_string(), points);
}

fn on_offer(game: &Game) -> String {
    game.current_great_person(KIND).unwrap().0.to_string()
}

fn pass() -> Action {
    Action::PassGreatPerson { kind: KIND.into() }
}

fn recruit() -> Action {
    Action::RecruitGreatPerson { kind: KIND.into() }
}

/// `REJECT_GREAT_PERSON`: a fifth of the price, which falls by as much, and whoever then
/// has enough points recruits.
#[cfg(any())]
fn a_pass_costs_a_fifth_and_makes_the_person_cheaper_for_the_others() {
    let mut game = table(&[0]);
    let person = on_offer(&game);
    let price = game.gp_cost(0, KIND);
    let fifth = (price / 5.0).floor();
    assert!(fifth >= 1.0);
    bank(&mut game, 0, price - 1.0);
    assert!(
        !game.legal_actions(0).contains(&pass()),
        "not theirs to pass"
    );
    bank(&mut game, 0, price + 3.0);
    bank(&mut game, 1, price - fifth);
    bank(&mut game, 2, price - fifth - 1.0);
    assert!(game.legal_actions(0).contains(&pass()));

    game.apply(0, &pass()).unwrap();
    assert_eq!(game.players[0].gpp[KIND], price + 3.0 - fifth);
    assert!(game.players[1].great_people.contains(&person));
    assert!(game.players[1].gpp[KIND] < 1.0, "the lower price is paid");
    assert_eq!(game.players[2].gpp[KIND], price - fifth - 1.0);
    assert_ne!(on_offer(&game), person);
}

/// Whoever passed can neither recruit nor buy them, and waits for the next one.
#[cfg(any())]
fn nobody_gets_back_a_person_they_passed_on() {
    let mut game = table(&[0]);
    let person = on_offer(&game);
    let price = game.gp_cost(0, KIND);
    bank(&mut game, 0, price * 3.0);
    game.players[0].gold = 100_000.0;
    game.apply(0, &pass()).unwrap();
    assert_eq!(on_offer(&game), person, "nobody else has the points");
    assert_eq!(game.gp_cost(1, KIND), price - (price / 5.0).floor());
    let general = |action: &Action| match action {
        Action::RecruitGreatPerson { kind }
        | Action::PassGreatPerson { kind }
        | Action::PatronizeGreatPerson { kind, .. } => kind == KIND,
        _ => false,
    };
    assert!(!game.legal_actions(0).iter().any(general));
    assert!(game.apply(0, &recruit()).is_err());
    assert!(game.apply(0, &pass()).is_err());
    game.settle_unanswered_great_people(0);
    assert!(game.players[0].great_people.is_empty());
}

/// The most points come first, and the others wait for the answer.
#[cfg(any())]
fn the_next_in_line_is_asked_before_anybody_else() {
    let mut game = table(&[0, 1]);
    let person = on_offer(&game);
    let price = game.gp_cost(0, KIND);
    bank(&mut game, 0, price);
    bank(&mut game, 1, price - 1.0);
    bank(&mut game, 2, price - 2.0);
    game.apply(0, &pass()).unwrap();
    assert!(game.players[1].great_people.is_empty(), "a person is asked");
    assert!(game.can_activate_current_great_person(1, KIND));
    game.recruit_the_great_people_due(2);
    assert!(game.players[2].great_people.is_empty());

    game.do_pass_great_person(1, KIND).unwrap();
    assert!(game.players[2].great_people.contains(&person));
}

#[cfg(any())]
fn a_person_everybody_passes_on_leaves() {
    let mut game = table(&[0, 1, 2]);
    let person = on_offer(&game);
    let price = game.gp_cost(0, KIND);
    for pid in 0..3 {
        bank(&mut game, pid, price);
    }
    for pid in 0..3 {
        assert_eq!(on_offer(&game), person);
        game.do_pass_great_person(pid, KIND).unwrap();
    }
    assert_ne!(on_offer(&game), person);
    assert!(game
        .players
        .iter()
        .all(|player| player.great_people.is_empty()));
}

/// The computer recruits as its turn begins. A person is asked, and who ends the turn
/// without an answer has recruited.
#[cfg(any())]
fn a_person_is_asked_and_silence_recruits() {
    for person_plays in [false, true] {
        let mut game = table(if person_plays { &[0] } else { &[] });
        let general = on_offer(&game);
        let price = game.gp_cost(0, KIND);
        bank(&mut game, 0, price);
        game.process_great_people(0);
        let recruited = game.players[0].great_people.contains(&general);
        assert_eq!(recruited, !person_plays);
        assert_eq!(game.legal_actions(0).contains(&recruit()), person_plays);
        game.apply(0, &Action::EndTurn).unwrap();
        assert!(game.players[0].great_people.contains(&general));
    }
}
