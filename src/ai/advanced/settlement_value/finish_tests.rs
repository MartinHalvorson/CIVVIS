//! The finished list has the same score, tie order and arrival time as the entire branch.
use super::*;

fn parent(jobs: &[usize], elapsed: f64) -> SettlementForecastState {
    let mut selected = [0; SETTLEMENT_FORECAST_POPULATION];
    selected[..jobs.len()].copy_from_slice(jobs);
    SettlementForecastState {
        selected,
        selected_len: jobs.len(),
        total: Yields::default(),
        elapsed,
        accumulated: 0.0,
    }
}

#[test]
fn compare_finished_jobs_including_a_last_tile_in_both_orders() {
    let arrivals: &[(&[usize], Option<usize>, f64, f64)] = &[
        (&[], None, 0.0, -0.0),
        (&[1, 4], None, 2.0, 0.0),
        (&[9, 1, 2], Some(3), 4.0, 5.0),
        (&[1, 4], Some(2), 6.0, 5.0),
        (&[1, 4, 2], Some(3), 7.0, 5.0),
        (&[1, 4, 2], Some(3), 8.0, 6.0),
        (&[1, 4, 2], Some(0), 9.0, 6.0),
        (&[1, 4, 2], Some(0), 10.0, 6.0),
        (&[1, 4, 2], Some(300), 11.0, 6.0),
    ];
    for reverse in [false, true] {
        let mut best = None;
        let mut branches = Vec::new();
        for offset in 0..arrivals.len() {
            let index = if reverse {
                arrivals.len() - 1 - offset
            } else {
                offset
            };
            let (jobs, tile, elapsed, points) = arrivals[index];
            let state = parent(jobs, elapsed);
            FinishedGrowth::consider(&mut best, &state, tile, points);
            let worked: Vec<_> = jobs.iter().copied().chain(tile).collect();
            let four = (worked.len() == 4).then_some(elapsed);
            branches.push((worked, four, points));
            let (expected, when, score) = branches
                .iter()
                .max_by(|a, b| a.2.total_cmp(&b.2).then_with(|| b.0.cmp(&a.0)))
                .unwrap();
            let actual = best.as_ref().unwrap();
            assert_eq!(&actual.selected[..actual.selected_len], expected.as_slice());
            assert_eq!(actual.accumulated.to_bits(), score.to_bits());
            assert_eq!(actual.reached_four_at, *when);
        }
    }
}
