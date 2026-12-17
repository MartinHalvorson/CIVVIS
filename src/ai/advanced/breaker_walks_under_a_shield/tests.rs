//! Focused tests for `breaker-walks-under-a-shield`.
//!
//! The seat is the live Domination seat's opening (`early-conquest-opening`,
//! `first-capital-before-the-walls`, `first-capital-strikes-the-open-window`,
//! `opening-yields-to-walls`) on Online speed at turn 45, its first capital
//! 18 tiles east behind Ancient Walls. Every test reads the board with this
//! gene off as well, which is today's behaviour.

use super::super::test_support::opt_in_off_in_both_controllers;

// ----------------------------------------------------------------- registry

#[test]
fn breaker_walks_under_a_shield_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("breaker-walks-under-a-shield", |ai| {
        ai.breaker_walks_under_a_shield
    });
}

// ------------------------------------------------------------------- off

// ------------------------------------------------------------- 1. the march

// ------------------------------------------------------ 3. the assault order

// --------------------------------------------------- 4. the breaker is lost

// ------------------------------------- the first live city-state war's shape
