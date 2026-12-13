use super::*;

/// The live genome's host-only tags are kept, in registry order; every other
/// tag, and one the registry does not know, is not.
#[test]
fn host_only_named_keeps_only_the_host_only_genes() {
    let all = civvis::ai::host_only_tags();
    assert!(all.len() > 3, "the registry has host-only rows");
    let named = host_only_named(["no-city-limit", all[3], "not-a-gene", all[0]]);
    assert_eq!(named, vec![all[0], all[3]]);
}

fn played(ai: &AdvancedAi) -> [bool; 4] {
    [
        ai.era_paced_expansion,
        ai.land_grab,
        ai.no_elective_war,
        ai.fog_land_capacity,
    ]
}

const STRATEGY: [&str; 4] = [
    "era-paced-expansion",
    "land-grab",
    "no-elective-war",
    "fog-land-capacity",
];

/// A screen seat plays none of them; a fidelity seat plays every one it does
/// not withhold. Without `--host-only-p` it withholds none.
#[test]
fn a_measured_seat_plays_the_host_only_genes_the_live_seat_ships() {
    let genes = gene_table();
    let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    let mut ai = seat_with_genome(&genes, &genome);
    assert_eq!(played(&ai), [false; 4], "the screen genome carries none");
    let host = HostOnlyGenes {
        tags: host_only_named(STRATEGY),
        keep: None,
    };
    assert_eq!(host.tags.len(), 4, "all four are host-only rows");
    assert!(host_only_for_seat(&host, 7, 0, &mut ai).is_empty());
    assert_eq!(played(&ai), [true; 4]);
}

/// Under `--host-only-p` a withheld gene stays off, every kept one is on, and
/// the same seat of the same game draws the same withholds.
#[test]
fn a_withheld_host_only_gene_stays_off_and_the_draw_repeats() {
    let genes = gene_table();
    let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    let host = HostOnlyGenes {
        tags: host_only_named(STRATEGY),
        keep: Some(0.5),
    };
    let mut withheld_any = false;
    let mut kept_any = false;
    for index in 0..12 {
        let mut ai = seat_with_genome(&genes, &genome);
        let withheld = host_only_for_seat(&host, 2026121395000, index, &mut ai);
        let mut again = seat_with_genome(&genes, &genome);
        assert_eq!(
            host_only_for_seat(&host, 2026121395000, index, &mut again),
            withheld
        );
        for (tag, on) in STRATEGY.iter().zip(played(&ai)) {
            assert_eq!(on, !withheld.iter().any(|off| off == tag), "{tag}");
            withheld_any |= !on;
            kept_any |= on;
        }
    }
    assert!(withheld_any && kept_any, "twelve seats draw both ways");
}
