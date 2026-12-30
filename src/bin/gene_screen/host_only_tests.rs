use super::*;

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

/// Every seat plays the host-only genes already: the universe a screen seat
/// is built on is the live bridge's. These four are host-only rows.
#[test]
fn a_screen_seat_already_plays_the_host_only_genes() {
    let genes = gene_table();
    let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    let ai = seat_with_genome(&genes, &genome);
    assert_eq!(played(&ai), [true; 4]);
    let host_only = civvis::ai::host_only_tags();
    assert!(STRATEGY.iter().all(|tag| host_only.contains(tag)));
}

/// Under `--host-only-p` a withheld gene is off, every kept one stays on,
/// and the same seat of the same game draws the same withholds.
#[test]
fn a_withheld_host_only_gene_is_off_and_the_draw_repeats() {
    let genes = gene_table();
    let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    let mut withheld_any = false;
    let mut kept_any = false;
    for index in 0..12 {
        let mut ai = seat_with_genome(&genes, &genome);
        let withheld = withhold_host_only(0.5, 2026121394000, index, &mut ai);
        let mut again = seat_with_genome(&genes, &genome);
        assert_eq!(
            withhold_host_only(0.5, 2026121394000, index, &mut again),
            withheld
        );
        assert!(withheld
            .iter()
            .all(|tag| civvis::ai::gene(tag).is_some_and(|gene| gene.host_only())));
        for (tag, on) in STRATEGY.iter().zip(played(&ai)) {
            assert_eq!(on, !withheld.iter().any(|off| off == tag), "{tag}");
            withheld_any |= !on;
            kept_any |= on;
        }
    }
    assert!(withheld_any && kept_any, "twelve seats draw both ways");
}

/// `--seat-genes` turns on what it names and leaves the rest of the seat alone.
#[test]
fn seat_genes_are_added_to_the_genome() {
    let genes = gene_table();
    let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    let mut ai = seat_with_genome(&genes, &genome);
    let before = (played(&ai), ai.idle_faith_patronage, ai.lane_great_people);
    assert!(!before.1 && !before.2, "neither is a default");
    give_genes(&["idle-faith-patronage".to_string()], &mut ai);
    let after = (played(&ai), ai.idle_faith_patronage, ai.lane_great_people);
    assert_eq!(after, (before.0, true, false));
}

/// A filmed table seats one of each strategy: five seats play five lanes in
/// every game, in no fixed order, and a sixth starts the list again.
#[test]
fn one_of_each_lane_deals_every_lane_once() {
    let mix = civvis::ai::player::parse_targets("civvis,religion,culture,science,domination")
        .expect("the filmed line-up");
    let mut orders = BTreeSet::new();
    for seed in 5_600_000..5_600_040 {
        let dealt: Vec<&str> = (0..6)
            .map(|rank| lane_in_turn(seed, rank, &mix).as_str())
            .collect();
        let once: BTreeSet<&str> = dealt[..5].iter().copied().collect();
        assert_eq!(once.len(), 5, "{seed}: {dealt:?}");
        assert_eq!(dealt[5], dealt[0]);
        orders.insert(dealt);
    }
    assert!(orders.len() > 20, "{} orders in 40 games", orders.len());
}

/// `--lane-genes` refuses a lane or a tag it does not know, and reads the rest.
#[test]
fn lane_genes_are_read_by_lane() {
    let read = options::read_lane_genes(r#"{"science": ["idle-faith-patronage"], "civvis": []}"#)
        .expect("both lanes are known");
    assert_eq!(read["science"], ["idle-faith-patronage"]);
    assert!(options::read_lane_genes(r#"{"science": ["no-such-gene"]}"#).is_err());
    assert!(options::read_lane_genes(r#"{"no-such-lane": []}"#).is_err());
}

/// `--auto-arms-off`: a seat's key names its own draw of the rules a large game
/// without Barbarians arms by itself. All of them go at 1000, and a seat
/// without the flag plays every one.
#[test]
fn a_seat_leaves_its_own_draw_of_the_auto_armed_rules_off() {
    let mut keys = BTreeSet::new();
    for seed in 5_600_000..5_600_020 {
        for index in 0..10 {
            assert_eq!(auto_arm_key(seed, index), auto_arm_key(seed, index));
            keys.insert(auto_arm_key(seed, index));
        }
    }
    assert_eq!(keys.len(), 200, "no two seats of a batch share a draw");
}
