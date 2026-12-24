use super::*;

/// Two majors that have met. Each has what Open Borders needs.
fn neighbours() -> Game {
    let mut game = Game::new_full(2, 40, 24, 774_261, 250, 0, false);
    game.record_contact(0, 1);
    for pid in 0..2 {
        game.players[pid]
            .civics
            .insert(crate::name!("early_empire"));
    }
    game.board_written();
    game
}

fn ally(kind: &str) -> Action {
    Action::ProposeDeal {
        player: 1,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        open_borders: true,
        friendship: true,
        peace: false,
        alliance: Some(kind.to_string()),
    }
}

#[cfg(any())]
fn a_seat_can_ask_for_the_alliances_the_board_allows() {
    let mut game = neighbours();
    let asks = |game: &Game, kind: &str| {
        let on_view = game.player_decision_view(0).apply(0, &ally(kind)).is_ok();
        assert_eq!(on_view, game.clone().apply(0, &ally(kind)).is_ok());
        on_view
    };
    assert!(!asks(&game, "economic"), "neither has Civil Service");
    game.players[0].civics.insert(crate::name!("civil_service"));
    game.board_written();
    assert!(!asks(&game, "economic"), "the rival has not");
    game.players[1].civics.insert(crate::name!("civil_service"));
    game.board_written();
    assert!(asks(&game, "economic"));
    assert!(!asks(&game, "research"));
    for pid in 0..2 {
        game.players[pid]
            .techs
            .insert(crate::name!("scientific_theory"));
    }
    game.board_written();
    assert!(asks(&game, "research"));

    let view = game.player_decision_view(0);
    assert!(view.players[1].civics.is_empty() && view.players[1].techs.is_empty());
}

#[cfg(any())]
fn a_kind_the_rival_has_elsewhere_is_not_offered() {
    let mut game = Game::new_full(3, 40, 24, 774_261, 250, 0, false);
    game.record_contact(0, 1);
    for pid in 0..3 {
        for civic in ["early_empire", "civil_service"] {
            game.players[pid].civics.insert(Name::new(civic));
        }
    }
    let held = AllianceState {
        kind: "economic".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 20,
    };
    game.players[1].alliances.insert(2, held);
    game.board_written();
    let view = game.player_decision_view(0);
    assert!(view.alliance_kind_taken(0, 1, "economic"));
    assert!(!view.alliance_kind_taken(0, 1, "military"));
    assert!(view.players[1].alliances.is_empty(), "not with whom");
    assert!(!view.can_ally(0, 2), "never met");
}

#[cfg(any())]
fn a_seat_without_its_own_half_is_told_nothing() {
    let mut game = neighbours();
    game.players[1].civics.insert(crate::name!("civil_service"));
    game.board_written();
    let view = game.player_decision_view(0);
    let shown = view.terms_with(0, 1).unwrap();
    assert!(shown.borders && !shown.alliance && !shown.research);
    game.players[0].civics.clear();
    game.board_written();
    assert!(game.player_decision_view(0).treaty_terms.is_none());
}
