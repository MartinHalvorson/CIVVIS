//! Pick jobs by index. The caller sums food in the original order, so
//! partitioning the jobs themselves would change floating-point results.

use super::{CitizenJob, JobTier};
use std::cmp::Ordering;

#[cfg(test)]
mod tests;

fn bits(indices: &[u8]) -> u64 {
    indices.iter().fold(0, |mask, &i| mask | (1 << i))
}

/// Keep a short sorted list of either the best jobs or the ones to drop.
fn first<const K: usize>(indices: &[u8], before: impl Fn(u8, u8) -> bool) -> u64 {
    let mut kept = [0; K];
    for (i, &next) in indices.iter().enumerate() {
        let mut at = i.min(K);
        while at > 0 && before(next, kept[at - 1]) {
            if at < K {
                kept[at] = kept[at - 1];
            }
            at -= 1;
        }
        if at < K {
            kept[at] = next;
        }
    }
    bits(&kept)
}

/// The usual comparison is within one tier. If a score is NaN the
/// original unpartitioned comparison also needs the tier. In a short
/// list neither unordered value wins. The general partition breaks
/// these ties by job key.
fn compare<const MIXED_TIERS: bool>(a: &CitizenJob, b: &CitizenJob, small: bool) -> Ordering {
    if MIXED_TIERS && a.fallback_tier != b.fallback_tier {
        a.fallback_tier.cmp(&b.fallback_tier)
    } else if a.value > b.value {
        Ordering::Less
    } else if a.value < b.value {
        Ordering::Greater
    } else if MIXED_TIERS && small && a.value != b.value {
        Ordering::Equal
    } else {
        a.key().cmp(&b.key())
    }
}

/// Choose exactly k jobs from the set bits of the remaining mask.
fn choose<const MIXED_TIERS: bool>(
    jobs: &[CitizenJob],
    mut remaining: u64,
    k: usize,
    in_order: bool,
) -> u64 {
    let mut indices = [0u8; 64];
    let n = remaining.count_ones() as usize;
    let indices = &mut indices[..n];
    let all = remaining;
    for i in &mut *indices {
        *i = remaining.trailing_zeros() as u8;
        remaining &= remaining - 1;
    }
    if in_order {
        // Both spellings of zero tie and tile order breaks ties.
        let score = |v: f64| if v == 0.0 { 0.0 } else { v };
        indices.select_nth_unstable_by(k - 1, |&i, &j| {
            let a = &jobs[i as usize];
            let b = &jobs[j as usize];
            a.fallback_tier
                .cmp(&b.fallback_tier)
                .then_with(|| score(b.value).total_cmp(&score(a.value)))
                .then(i.cmp(&j))
        });
    } else {
        let better = |i: u8, j: u8| {
            compare::<MIXED_TIERS>(&jobs[i as usize], &jobs[j as usize], true).is_lt()
        };
        let worse = |i, j| better(j, i);
        match (k, n - k) {
            (1, _) => return first::<1>(indices, better),
            (2, _) => return first::<2>(indices, better),
            (3, _) => return first::<3>(indices, better),
            (_, 1) => return all ^ first::<1>(indices, worse),
            (_, 2) => return all ^ first::<2>(indices, worse),
            _ => {}
        }
        indices.select_nth_unstable_by(k - 1, |&i, &j| {
            compare::<MIXED_TIERS>(&jobs[i as usize], &jobs[j as usize], false)
        });
    }
    bits(&indices[..k])
}

/// Every job in an earlier tier outranks any in a later one. Only the tier
/// containing the cutoff needs comparisons by value.
#[inline(never)]
pub(super) fn select_top_k_mask(jobs: &[CitizenJob], mut workers: usize, in_order: bool) -> u64 {
    let n = jobs.len();
    debug_assert!(workers <= n && n <= 64);
    if workers == 0 {
        return 0;
    }
    let all = u64::MAX >> (64 - n);
    if workers == n {
        return all;
    }
    let mut tiers = [0u64; JobTier::Barren as usize + 1];
    for (i, job) in jobs.iter().enumerate() {
        // A partial comparison can depend on which pivots the partition
        // visits. Keep the full input order for unordered scores.
        if job.value.is_nan() {
            return choose::<true>(jobs, all, workers, in_order);
        }
        tiers[job.fallback_tier as usize] |= 1 << i;
    }
    let mut taken = 0;
    for tier in tiers {
        let count = tier.count_ones() as usize;
        if workers < count {
            return taken | choose::<false>(jobs, tier, workers, in_order);
        }
        taken |= tier;
        workers -= count;
        if workers == 0 {
            break;
        }
    }
    taken
}
