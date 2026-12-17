use super::super::test_support::opt_in_off_in_both_controllers;

#[test]
fn rear_cities_grow_through_the_war_hold_is_opt_in() {
    opt_in_off_in_both_controllers("rear-cities-grow-through-the-war-hold", |ai| {
        ai.rear_cities_grow_through_the_war_hold
    });
}
