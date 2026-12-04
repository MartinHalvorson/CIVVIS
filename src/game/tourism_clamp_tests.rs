use super::*;

fn two_majors() -> Game {
    Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("TOURISMCLAMP", 4_389),
        120,
        0,
        false,
    )
}

/// A per-turn Tourism total a hair below zero, as a mirrored board produced
/// one (-7.035e-5), used to panic in `f64::clamp` inside `begin_turn`, which
/// is on the live decider's planning path. It now counts as no Tourism.
#[test]
fn a_rounding_negative_tourism_total_is_no_tourism() {
    let mut game = two_majors();
    game.record_contact(0, 1);
    let before = game.players[0].tourism_lifetime;
    game.add_passive_tourism(0, -7.035e-5, 0.0, 0.0, 0.0);
    game.add_passive_tourism(0, -7.035e-5, 0.5, -1.0e-6, 0.25);
    assert_eq!(game.players[0].tourism_lifetime, before);
    assert_eq!(game.players[0].tourism_pressure[&1], 0.0);
    assert!(game.players[0]
        .tourism_pressure
        .values()
        .all(|pressure| *pressure >= 0.0));
}

/// The guard changes nothing for an ordinary total.
#[test]
fn a_positive_tourism_total_still_counts() {
    let mut game = two_majors();
    game.record_contact(0, 1);
    let before = game.players[0].tourism_lifetime;
    game.add_passive_tourism(0, 4.0, 1.0, 0.0, 0.0);
    assert!(game.players[0].tourism_lifetime > before);
    assert_eq!(game.tourism_pressure_against(0, 1), 4.0);
}

/// The legacy pressure reconstruction tolerates a lifetime total that
/// rounded below zero.
#[test]
fn legacy_pressure_tolerates_a_negative_lifetime() {
    let mut game = two_majors();
    game.record_contact(0, 1);
    game.players[0].tourism_lifetime = -1.0e-6;
    game.players[0].religious_tourism_lifetime = 0.0;
    let pressure = game.legacy_tourism_pressure(0, 1);
    assert!(pressure.is_finite());
    assert_eq!(pressure, 0.0);
}

#[test]
fn passive_tourism_cannot_send_visitors_or_win_before_contact() {
    let mut game = two_majors();
    game.players[0].met.clear();
    game.players[1].met.clear();
    game.players[1].culture_lifetime = 100.0;

    game.add_passive_tourism(0, 400.0, 200.0, 0.0, 0.0);
    assert_eq!(game.players[0].tourism_lifetime, 400.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 0.0);
    assert_eq!(game.foreign_tourists(0), 0);
    assert_eq!(game.domestic_tourists(1), 1);
    game.check_culture_victory();
    assert_eq!(game.winner, None);

    // A pre-fix save might also contain the illegitimate per-rival balance.
    game.players[0].tourism_pressure.insert(1, 400.0);
    let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(game.foreign_tourists(0), 0);
    game.record_contact(1, 0);
    assert_eq!(game.tourism_pressure_against(0, 1), 0.0);

    game.add_passive_tourism(0, 400.0, 200.0, 0.0, 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    assert_eq!(game.foreign_tourists(0), 1);
    assert_eq!(game.domestic_tourists(1), 0);
    game.check_culture_victory();
    assert_eq!(game.winner, Some(0));
}

#[test]
fn explicit_tourism_grants_can_reach_an_unmet_major_without_passive_tourism() {
    let mut game = two_majors();
    game.players[0].met.clear();
    game.players[1].met.clear();
    game.add_passive_tourism(0, 800.0, 0.0, 0.0, 0.0);
    game.add_targeted_tourism(0, 1, 400.0);
    game.add_passive_tourism(0, 800.0, 0.0, 0.0, 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    assert_eq!(game.foreign_tourists(0), 1);

    // Also cover a save predating the per-rival pressure ledger altogether.
    game.players[0].tourism_pressure.clear();
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    game.record_contact(0, 1);
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    game.add_passive_tourism(0, 400.0, 0.0, 0.0, 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 800.0);
}
