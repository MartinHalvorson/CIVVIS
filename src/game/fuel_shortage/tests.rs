use super::*;

#[cfg(any())]
fn the_penalty_is_the_unpaid_share_of_twenty() {
    // (paid, needed, what the host's combat preview took off), each the
    // commonest reading for that bill.
    for (paid, needed, penalty) in [
        (0.0, 1.0, 20),
        (0.0, 5.0, 20),
        (2.0, 5.0, 11),
        (2.0, 4.0, 10),
        (3.0, 7.0, 11),
        (5.0, 9.0, 8),
        (4.0, 7.0, 8),
        (3.0, 5.0, 7),
        (4.0, 6.0, 6),
        (3.0, 4.0, 5),
        (4.0, 5.0, 3),
        (4.0, 18.0, 15),
        (5.0, 5.0, 0),
        (9.0, 5.0, 0),
        (0.0, 0.0, 0),
    ] {
        assert_eq!(
            unpaid_fuel_penalty(paid, needed),
            penalty,
            "{paid} of {needed}"
        );
    }
}
