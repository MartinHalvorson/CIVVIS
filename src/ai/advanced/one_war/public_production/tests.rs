use super::*;
use crate::ai::advanced::one_war::DECLARATION_PRODUCTION_PARITY;
use crate::rules::Yields;
use std::sync::Arc;

/// Eight rivals drawn at random from our six-player Deity games: cities,
/// Science, Score, and the Production the game reported.
const REAL: [(usize, f64, i64, f64); 8] = [
    (9, 63.9, 242, 104.7),
    (9, 116.3, 256, 120.0),
    (7, 45.5, 203, 100.4),
    (9, 65.8, 271, 130.2),
    (6, 128.6, 341, 143.6),
    (4, 33.4, 234, 68.8),
    (8, 111.3, 437, 289.1),
    (16, 413.7, 1047, 793.8),
];

#[cfg(any())]
fn the_estimate_is_near_what_real_rivals_made() {
    let mut errors: Vec<f64> = REAL
        .iter()
        .map(|(cities, science, score, real)| {
            (from_figures(100.0, *cities, *science, *score) / real)
                .ln()
                .abs()
        })
        .collect();
    errors.sort_by(f64::total_cmp);
    assert!(errors[4] < 0.30, "the middle one is off by {}", errors[4]);
    assert!(errors[7] < 0.50, "the worst is off by {}", errors[7]);
}

/// A Deity table of `majors` with one city each, where the host has sent the
/// public figures of seat 1 and not its Production.
fn board(majors: usize) -> Game {
    let mut g = Game::new_full(majors, 44, 26, 370_002, 400, 0, false);
    g.difficulty = "deity".to_string();
    for (seat, pos) in [(0, (4, 8)), (1, (14, 8))] {
        g.found_city_for(seat, pos, None);
    }
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(8);
    Arc::make_mut(&mut g.observed_score).insert(1, 437);
    let shown = AdvancedAi::seat_science_per_turn(&g, 1);
    let sent = Yields {
        science: 111.3 - shown,
        ..Yields::default()
    };
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(1, sent);
    g
}

#[cfg(any())]
fn a_rival_among_several_is_read_from_its_public_figures() {
    let g = board(3);
    let bonus = g.handicap_yield_pct(1).production;
    let read = AdvancedAi::rival_production_reading(&g, 1).expect("an estimate");
    assert!((read - from_figures(bonus, 8, 111.3, 437)).abs() < 1e-6);
    // Our one new city makes a fraction of that, so the war waits.
    let mut ai = AdvancedAi::new();
    assert!(ai.declaration_has_production_parity(&g, 0, 1, None));
    ai.enable_declaration_needs_production_parity();
    let ours = crate::ai::BasicAi::seat_production_per_turn(&g, 0);
    assert!(ours < DECLARATION_PRODUCTION_PARITY * read);
    assert!(!ai.declaration_has_production_parity(&g, 0, 1, None));
}

#[cfg(any())]
fn the_reported_production_comes_before_the_estimate() {
    let mut g = board(3);
    let adjustments = Arc::make_mut(&mut g.observed_yield_adjustments);
    adjustments.get_mut(&1).unwrap().production = 40.0;
    assert_eq!(
        AdvancedAi::rival_production_reading(&g, 1),
        Some(crate::ai::BasicAi::seat_production_per_turn(&g, 1))
    );
}

#[cfg(any())]
fn no_estimate_in_a_duel_or_with_a_figure_missing() {
    assert_eq!(estimate(&board(2), 1), None);
    let full = board(3);
    assert!(estimate(&full, 1).is_some());
    let mut g = full.clone();
    Arc::make_mut(&mut g.observed_score).remove(&1);
    assert_eq!(estimate(&g, 1), None);
    let mut g = full.clone();
    Arc::make_mut(&mut g.observed_yield_adjustments).remove(&1);
    assert_eq!(estimate(&g, 1), None);
    let mut g = full;
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .city_count = None;
    assert_eq!(estimate(&g, 1), None);
}
