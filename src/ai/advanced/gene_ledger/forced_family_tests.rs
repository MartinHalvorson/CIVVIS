//! Check the reported versions against the flags a real force bundle leaves set.

use super::*;

#[cfg(any())]
fn force_membership_matches_a_scan_on_both_sides_of_the_index_cutoff() {
    let mut tags: Vec<_> = include_str!("../../../../deploy/live-force-on.txt")
        .trim()
        .split(',')
        .collect();
    tags.extend(["unknown", tags[0], tags[0]]);
    for size in [0, 1, 15, 16, 17, tags.len()] {
        let arm = &tags[..size.min(tags.len())];
        let requested = requested_treatment(arm);
        for tag in super::super::GENES
            .iter()
            .map(|gene| gene.tag)
            .chain(["unknown"])
        {
            assert_eq!(requested(tag), arm.contains(&tag), "{tag} in {size} names");
        }
    }
}
