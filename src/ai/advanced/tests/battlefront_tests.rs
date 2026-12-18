//! Tests of `advanced/battlefront.rs`: each calls methods of that module and no
//! other domain module's.
//!
//! Moved verbatim out of `advanced/tests.rs` (2026-11-04); a `super::` path
//! there is `super::super::` here. Shared fixtures stay in `tests.rs` and
//! arrive through `use super::*`.

use super::*;

/// `city_pressure` is the number `threatened_city` already computed and
/// discarded. It must read zero in peace, so a directive stamped every
/// turn of a quiet game costs the governor nothing.
#[test]
fn city_pressure_is_zero_with_no_hostile_force_in_reach() {
    let mut game = Game::new_full(2, 24, 16, 411_004, 120, 1, false);
    found_test_city(&mut game, 0);
    for cid in game.player_city_ids(0) {
        assert_eq!(AdvancedAi::city_pressure(&game, 0, cid), 0.0);
    }
}
