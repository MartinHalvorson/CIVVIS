//! Focused tests for `early-conquest-opening`.
//!
//! Every behavioural test asserts the OFF behaviour on the same board first,
//! so each one is also a proof that the gene changes nothing while it ships
//! off.

use super::super::test_support::opt_in_off_in_both_controllers;

// ----------------------------------------------------------------- registry

// ------------------------------------------------------------------- target

// -------------------------------------------------------------- reservation

// -------------------------------------------------------------- declaration

// ------------------------------------------------------------- vision guard

// ---------------------------------------------------------- the continuation

// ---------------------------------------------------------------------
// `conquest-takes-the-soft-city`
// ---------------------------------------------------------------------

// ------------------------------------------------------------ search scout

// -------------------------------------------------------------- adopted war

// ------------------------------------------------------------ wall breaker

// ------------------------------------- conquest-opening-needs-the-production

// ----------------------------------------------- conquest-opening-stays-near

// ------------------------------------------------- opening-yields-to-walls

#[test]
fn opening_yields_to_walls_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("opening-yields-to-walls", |ai| ai.opening_yields_to_walls);
}

#[test]
fn declaration_needs_production_parity_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("declaration-needs-production-parity", |ai| {
        ai.declaration_needs_production_parity
    });
}

// ------------------------------------------------------------ stands down

#[test]
fn early_conquest_stands_down_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("early-conquest-stands-down", |ai| {
        ai.early_conquest_stands_down
    });
}
