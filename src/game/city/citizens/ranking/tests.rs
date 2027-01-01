use super::super::{
    cmp_citizen_job, emit_selected_citizen_jobs, CitizenJob, CitizenSlot, JobTier, Name, Selected,
    Yields, JOB_ACTIVE_FARM,
};
use super::select_top_k_mask;

fn job(slot: CitizenSlot, tier: JobTier, value: f64) -> CitizenJob {
    CitizenJob {
        slot,
        fallback_tier: tier,
        value,
        flags: 0,
        yields: Yields::default(),
    }
}

#[test]
fn each_cutoff_matches_full_ranking_without_reordering_jobs() {
    let mut jobs = Vec::new();
    for i in 0..64 {
        let pos = ((i * 11 % 67) - 32, i % 3);
        let score = [0.0, -0.0, 2.5, -1.0, 2.5, 0.0, f64::INFINITY][i as usize % 7];
        let (slot, tier) = match i % 6 {
            0 => (CitizenSlot::Tile(pos), JobTier::Barren),
            1 => (CitizenSlot::Tile(pos), JobTier::Food),
            2 | 4 => {
                let name = if i % 3 == 1 { "campus" } else { "theater" };
                (
                    CitizenSlot::Specialist(Name::new(name), i as u16),
                    JobTier::Specialist,
                )
            }
            _ => (CitizenSlot::Tile(pos), JobTier::Usable),
        };
        jobs.push(job(slot, tier, score));
    }
    for n in 0..=64 {
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| cmp_citizen_job(&jobs[a], &jobs[b]));
        let mut expected = 0;
        for k in 0..=n {
            if k > 0 {
                expected |= 1u64 << order[k - 1];
            }
            assert_eq!(
                select_top_k_mask(&jobs[..n], k, false),
                expected,
                "{k} citizens and {n} jobs"
            );
        }
    }
}

#[test]
fn position_order_breaks_ties_when_the_tiles_are_already_sorted() {
    let jobs: Vec<_> = (-32..32)
        .map(|q| {
            let value = if q % 2 == 0 { -0.0 } else { 0.0 };
            job(CitizenSlot::Tile((q, 0)), JobTier::Usable, value)
        })
        .collect();
    for k in 0..64 {
        assert_eq!(select_top_k_mask(&jobs, k, true), (1u64 << k) - 1);
    }
    // Without that ordering, the job key puts nonnegative coordinates first.
    assert_eq!(select_top_k_mask(&jobs, 1, false), 1u64 << 32);
}

#[test]
fn an_unordered_score_keeps_the_comparison_used_for_that_list() {
    let mut jobs = [
        job(CitizenSlot::Tile((0, 0)), JobTier::Usable, 1.0),
        job(CitizenSlot::Tile((1, 0)), JobTier::Usable, f64::NAN),
        job(CitizenSlot::Tile((2, 0)), JobTier::Usable, 2.0),
    ];
    assert_eq!(select_top_k_mask(&jobs, 1, false), 4);
    assert_eq!(select_top_k_mask(&jobs, 1, true), 2);
    jobs[0].fallback_tier = JobTier::Food;
    assert_eq!(select_top_k_mask(&jobs, 1, true), 1);

    // Choosing four out of five drops the worst job. Narrowing the
    // choice to the two usable tiles first would keep the NaN instead.
    let mixed = [
        jobs[1],
        jobs[2],
        jobs[0],
        job(CitizenSlot::Tile((3, 0)), JobTier::Food, 0.0),
        job(CitizenSlot::Tile((4, 0)), JobTier::Food, 0.0),
    ];
    assert_eq!(select_top_k_mask(&mixed, 4, false), 0b11110);
}

#[test]
fn every_selection_pays_tiles_then_specialists_in_the_same_order() {
    let specialist = |name: &str| CitizenSlot::Specialist(Name::new(name), 0);
    let mut jobs = [
        job(specialist("theater"), JobTier::Specialist, 0.0),
        job(CitizenSlot::Tile((2, 0)), JobTier::Usable, 0.0),
        job(specialist("campus"), JobTier::Specialist, 0.0),
        job(CitizenSlot::Tile((-1, 0)), JobTier::Food, 0.0),
        job(CitizenSlot::Tile((0, 0)), JobTier::Barren, 0.0),
    ];
    for (item, food) in jobs.iter_mut().zip([1.0, -1e20, 2.0, 1e20, 100.0]) {
        item.yields.food = food;
        item.set_selected(food != 100.0);
    }
    jobs[1].flags |= JOB_ACTIVE_FARM;
    for selected in [Selected::First(4), Selected::Mask(15), Selected::Marked] {
        for plan in [false, true] {
            let mut yields = Yields::default();
            let (n, assigned) = emit_selected_citizen_jobs(&jobs, selected, plan, 0.5, &mut yields);
            assert_eq!(n, 4);
            assert_eq!(yields.food.to_bits(), 3.5f64.to_bits());
            assert_eq!(
                assigned,
                plan.then(|| (
                    vec![(-1, 0), (2, 0)],
                    vec!["campus".into(), "theater".into()]
                ))
            );
        }
    }
}
