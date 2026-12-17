//! `medina-quarter-houses-the-districts`: unit tests.

#[test]
fn medina_spares_the_lane_multipliers_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "medina-spares-the-lane-multipliers",
        |ai| ai.medina_spares_the_lane_multipliers,
    );
}
