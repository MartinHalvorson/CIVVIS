use super::tourism::CityTourism;
use super::*;

/// A city paying `total`, `religious` of it from Relics and the Holy City.
fn city(total: f64, religious: f64) -> [CityTourism; 1] {
    [CityTourism {
        secular: total - religious,
        religious,
        modern_pct: 0.0,
    }]
}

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
#[cfg(any())]
fn a_rounding_negative_tourism_total_is_no_tourism() {
    let mut game = two_majors();
    game.record_contact(0, 1);
    let before = game.players[0].tourism_lifetime;
    game.add_passive_tourism(0, &city(-7.035e-5, 0.0), 0.0);
    game.add_passive_tourism(0, &city(-7.035e-5, 0.5), 0.0);
    assert_eq!(game.players[0].tourism_lifetime, before);
    assert_eq!(game.players[0].tourism_pressure[&1], 0.0);
    assert!(game.players[0]
        .tourism_pressure
        .values()
        .all(|pressure| *pressure >= 0.0));
}

/// The guard changes nothing for an ordinary total.
#[cfg(any())]
fn a_positive_tourism_total_still_counts() {
    let mut game = two_majors();
    game.record_contact(0, 1);
    let before = game.players[0].tourism_lifetime;
    game.add_passive_tourism(0, &city(4.0, 1.0), 0.0);
    assert!(game.players[0].tourism_lifetime > before);
    assert_eq!(game.tourism_pressure_against(0, 1), 4.0);
}

/// The legacy pressure reconstruction tolerates a lifetime total that
/// rounded below zero.
#[cfg(any())]
fn legacy_pressure_tolerates_a_negative_lifetime() {
    let mut game = two_majors();
    game.record_contact(0, 1);
    game.players[0].tourism_lifetime = -1.0e-6;
    game.players[0].religious_tourism_lifetime = 0.0;
    let pressure = game.legacy_tourism_pressure(0, 1);
    assert!(pressure.is_finite());
    assert_eq!(pressure, 0.0);
}

#[cfg(any())]
fn passive_tourism_cannot_send_visitors_or_win_before_contact() {
    let mut game = two_majors();
    game.players[0].met.clear();
    game.players[1].met.clear();
    game.players[1].culture_lifetime = 100.0;

    game.add_passive_tourism(0, &city(400.0, 200.0), 0.0);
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

    game.add_passive_tourism(0, &city(400.0, 200.0), 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    assert_eq!(game.foreign_tourists(0), 1);
    assert_eq!(game.domestic_tourists(1), 0);
    game.check_culture_victory();
    assert_eq!(game.winner, Some(0));
}

#[cfg(any())]
fn explicit_tourism_grants_can_reach_an_unmet_major_without_passive_tourism() {
    let mut game = two_majors();
    // A rival can send abroad only the tourists its Culture has made.
    game.players[1].culture_lifetime = 1_000.0;
    game.players[0].government = Some("chiefdom".to_string());
    game.players[0].met.clear();
    game.players[1].met.clear();
    game.add_passive_tourism(0, &city(800.0, 0.0), 0.0);
    game.add_targeted_tourism(0, 1, 400.0);
    game.add_passive_tourism(0, &city(800.0, 0.0), 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    assert_eq!(game.foreign_tourists(0), 1);

    // A real grant keeps its original adjusted balance after a government change.
    game.players[1].government = Some("democracy".to_string());
    assert_eq!(game.tourism_pressure_against(0, 1), 400.0);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.tourism_pressure_against(0, 1), 400.0);
    restored.record_contact(0, 1);
    assert!(restored.players[0].pre_contact_tourism_pressure.is_empty());
    assert_eq!(restored.tourism_pressure_against(0, 1), 400.0);

    // An old save had no separate ledger, so keep the reconstructable grant
    // but don't revive the passive pressure previously banked against this seat.
    game.players[0].pre_contact_tourism_pressure.clear();
    game.players[0].tourism_pressure.insert(1, 2_000.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 320.0);
    game.record_contact(0, 1);
    assert_eq!(game.tourism_pressure_against(0, 1), 320.0);
    game.add_passive_tourism(0, &city(400.0, 0.0), 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 640.0);
}

#[cfg(any())]
fn observed_pairwise_visitors_stay_authoritative_in_a_native_mirror() {
    let mut game = two_majors();
    game.players[0].met.clear();
    game.players[1].met.clear();
    game.players[1].culture_lifetime = 500.0;
    game.add_passive_tourism(0, &city(800.0, 0.0), 0.0);
    assert_eq!(game.tourism_pressure_against(0, 1), 0.0);
    assert_eq!(game.foreign_tourists(0), 0);
    std::sync::Arc::make_mut(&mut game.observed_visiting_tourists).insert((0, 1), 2);
    assert_eq!(game.foreign_tourists(0), 2);
    assert_eq!(game.domestic_tourists(1), 3);
}
