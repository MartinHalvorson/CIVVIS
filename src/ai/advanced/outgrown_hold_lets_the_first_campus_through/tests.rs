use super::super::test_support::opt_in_off_in_both_controllers;

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("outgrown-hold-lets-the-first-campus-through", |ai| {
        ai.outgrown_hold_lets_the_first_campus_through
    });
}
