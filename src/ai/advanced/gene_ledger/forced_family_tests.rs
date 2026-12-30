//! Check the reported versions against the flags a real force bundle leaves set.

use super::*;

#[test]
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

#[test]
fn mutually_exclusive_and_directional_siblings_clear_runtime_flags_as_reported() {
    use crate::strategies::{genes_on, planner_named};
    type SiblingPair = (&'static str, &'static str, fn(&AdvancedAi) -> (bool, bool));

    // Symmetric mutually exclusive families must clear every sibling in both
    // orders so restoring an earlier version over a deployed successor plays
    // the version `genes_on` and `active_treatment_versions` report.
    let symmetric_pairs: &[SiblingPair] = &[
        (
            "settler-shelters-from-the-war-2",
            "settler-shelters-from-the-war-3",
            |ai| {
                (
                    ai.settler_shelters_from_the_war_2,
                    ai.settler_shelters_from_the_war_3,
                )
            },
        ),
        ("connect-the-luxury", "connect-the-luxury-2", |ai| {
            (ai.connect_the_luxury, ai.connect_the_luxury_2)
        }),
        ("government-ladder-2", "government-ladder-3", |ai| {
            (ai.government_ladder_2, ai.government_ladder_3)
        }),
    ];
    for &(v_a, v_b, read_pair) in symmetric_pairs {
        let spec_ab = format!("jack+{v_a}+{v_b}");
        let (ai_ab, _) = planner_named(&spec_ab).expect("valid ab spec");
        let (_, on_ab) = genes_on(&spec_ab).expect("genes_on ab");
        assert_eq!(read_pair(&ai_ab), (false, true), "{spec_ab}");
        assert!(!on_ab.contains(&v_a) && on_ab.contains(&v_b), "{spec_ab}");

        let spec_ba = format!("jack+{v_b}+{v_a}");
        let (ai_ba, _) = planner_named(&spec_ba).expect("valid ba spec");
        let (_, on_ba) = genes_on(&spec_ba).expect("genes_on ba");
        assert_eq!(read_pair(&ai_ba), (true, false), "{spec_ba}");
        assert!(on_ba.contains(&v_a) && !on_ba.contains(&v_b), "{spec_ba}");
    }

    // Directional `cleared_treatments` entries must clear their predecessors
    // on the runtime `AdvancedAi` struct whenever enabled.
    let directional: &[SiblingPair] = &[
        (
            "bankruptcy-exits-the-drain",
            "bankruptcy-exits-the-drain-2",
            |ai| {
                (
                    ai.bankruptcy_exits_the_drain,
                    ai.bankruptcy_exits_the_drain_2,
                )
            },
        ),
        ("battle-planner-2", "battle-planner-3", |ai| {
            (ai.battle_planner_2, ai.battle_planner_3)
        }),
        (
            "campus-adjacency-threshold",
            "campus-adjacency-threshold-2",
            |ai| {
                (
                    ai.campus_adjacency_threshold,
                    ai.campus_adjacency_threshold_2,
                )
            },
        ),
        ("naval-recon-2", "naval-recon-3", |ai| {
            (ai.base.naval_recon_2, ai.base.naval_recon_3)
        }),
        ("science-victory-drive", "science-victory-drive-2", |ai| {
            (ai.science_victory_drive, ai.science_victory_drive_2)
        }),
    ];
    for &(older, newer, read_pair) in directional {
        let spec = format!("stock+{older}+{newer}");
        let (ai, _) = planner_named(&spec).expect("valid directional spec");
        let (_, on) = genes_on(&spec).expect("genes_on directional");
        assert_eq!(read_pair(&ai), (false, true), "{spec}");
        assert!(!on.contains(&older) && on.contains(&newer), "{spec}");
    }
}
