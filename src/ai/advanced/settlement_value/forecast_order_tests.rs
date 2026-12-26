use super::sort_small_by;

#[test]
fn moving_a_forecast_keeps_the_order_of_equal_scores() {
    for len in 0..=24 {
        for step in 0..=len {
            // Keep the original place as a tag. Sorting on the score alone
            // must leave tied tiles in the same order in every beam.
            let mut rows = (0..len)
                .map(|at| ((at * step + len) % 11, at))
                .collect::<Vec<_>>();
            let mut expected = rows.clone();
            expected.sort_by_key(|row| row.0);
            sort_small_by(&mut rows, |a, b| a.0.cmp(&b.0));
            assert_eq!(rows, expected);
        }
    }
}
