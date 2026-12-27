//! A technology or civic under study may be left for another at any time, and
//! what was put into it waits there.

use super::*;

fn board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 727_901, 250, 0, false);
    game.players[0].civ = "Rome".into();
    game
}

fn research(tech: &str) -> Action {
    Action::Research {
        tech: Name::new(tech),
    }
}

fn civic(civic: &str) -> Action {
    Action::Civic {
        civic: Name::new(civic),
    }
}

#[cfg(any())]
fn a_technology_left_half_done_keeps_its_science() {
    let mut game = board();
    let (mining, pottery) = (crate::name!("mining"), crate::name!("pottery"));
    game.apply(0, &research("mining")).unwrap();
    assert!(!game.legal_actions(0).contains(&research("mining")));
    assert!(game.apply(0, &research("mining")).is_err());
    game.players[0].research_progress = 7.0;

    assert!(game.legal_actions(0).contains(&research("pottery")));
    game.apply(0, &research("pottery")).unwrap();
    assert_eq!(game.players[0].research_progress, 0.0);
    let left = game.tech_cost("mining") - 7.0;
    assert_eq!(game.science_left(0, mining), left);

    // A Eureka that lands meanwhile adds to what was worked.
    let credit = game.node_boost_credit(0, mining, true);
    game.grant_eureka(0, mining);
    assert_eq!(game.science_left(0, mining), left - credit);

    game.players[0].research_progress = 3.0;
    game.apply(0, &research("mining")).unwrap();
    assert_eq!(game.players[0].research_progress, 7.0 + credit);
    assert!(!game.players[0].banked_eurekas.contains_key(&mining));
    assert_eq!(game.players[0].banked_eurekas[&pottery], 3.0);
}

#[cfg(any())]
fn a_civic_left_half_done_keeps_its_culture() {
    let mut game = board();
    let craftsmanship = crate::name!("craftsmanship");
    let done = &mut game.players[0].civics;
    done.insert(crate::name!("code_of_laws"));
    game.apply(0, &civic("craftsmanship")).unwrap();
    game.players[0].civic_progress = 6.0;
    assert!(game.legal_actions(0).contains(&civic("foreign_trade")));
    assert!(!game.legal_actions(0).contains(&civic("craftsmanship")));
    game.apply(0, &civic("foreign_trade")).unwrap();
    assert_eq!(game.players[0].civic_progress, 0.0);

    let lifetime = game.players[0].culture_lifetime;
    let credit = game.node_boost_credit(0, craftsmanship, false);
    game.grant_civic_inspiration(0, craftsmanship);
    assert_eq!(game.players[0].culture_lifetime, lifetime + credit);
    game.apply(0, &civic("craftsmanship")).unwrap();
    assert_eq!(game.players[0].civic_progress, 6.0 + credit);
}

#[cfg(any())]
fn a_bank_survives_a_save() {
    let mut game = board();
    game.apply(0, &research("mining")).unwrap();
    game.players[0].research_progress = 5.0;
    game.apply(0, &research("pottery")).unwrap();
    let mut next: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    next.apply(0, &research("mining")).unwrap();
    assert_eq!(next.players[0].research_progress, 5.0);
}
