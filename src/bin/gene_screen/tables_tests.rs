use super::*;
use crate::tests::{test_header, test_row};

fn mix(spec: &str) -> TableMix {
    TableMix::parse(spec).unwrap()
}

fn masked() -> Profile {
    Profile {
        victory_mask: Some(
            VictoryMask::parse("cycle:none,diplomatic,diplomatic+religious").unwrap(),
        ),
        ..Profile::screen()
    }
}

#[test]
fn seventy_in_a_hundred_games_are_the_leagues_whatever_the_mask() {
    let tables = Tables::new(masked(), Some(mix("cpl:70,standard:30"))).unwrap();
    let start = 20_261_260_711_921;
    let terms = tables.terms(start, 10_000);
    assert_eq!((terms[CPL].games, terms[STANDARD].games), (7_000, 3_000));
    assert_eq!((terms[CPL].players, terms[STANDARD].players), (10, 6));
    assert_eq!(tables.measured_seats(start, 10_000), 88_000);
    assert_eq!(terms[CPL].maps.len(), 10);
    // The standard games still take the three masks in turn, and every map of
    // the league is dealt as often as the next.
    let standard = &tables.standard;
    let masks = standard
        .victory_mask
        .as_ref()
        .unwrap()
        .games_by_mask(tables.standard_seeds(start, 9_000), standard.victories);
    assert_eq!(masks.values().copied().collect::<Vec<_>>(), [900, 900, 900]);
    // No CPL game closes a victory.
    let cpl = tables.at((start..).find(|&seed| tables.at(seed).cpl).unwrap());
    assert!(cpl.victory_mask.is_none());
}

#[test]
fn a_batch_without_a_mix_is_the_batch_it_was() {
    let tables = Tables::new(masked(), None).unwrap();
    assert!((0..100).all(|seed| !tables.at(seed).cpl));
    assert_eq!(tables.standard.draw_stride, SCREEN_PLAYERS);
    assert_eq!(tables.measured_seats(5, 100), 600);
    assert!(tables.terms(5, 100).is_empty());
}

#[test]
fn a_mix_says_what_it_cannot_be() {
    for spec in [
        "",
        "cpl",
        "cpl:0,standard:1",
        "standard:100",
        "cpl:1,cpl:2",
        "duel:3",
        "cpl:-1",
    ] {
        assert!(TableMix::parse(spec).is_err(), "{spec:?}");
    }
    assert_eq!(mix("cpl:70,standard:30").id(), "cpl:70,standard:30");
    assert_eq!(mix("standard:30, cpl:70").id(), "cpl:70,standard:30");
    assert!((0..50).all(|seed| mix("cpl:100").deals_cpl(seed)));
    // Two games in three beside three masks: the third game would always close
    // the same victories.
    let why = Tables::new(masked(), Some(mix("cpl:2,standard:1")))
        .err()
        .unwrap();
    assert!(why.contains("dealt together"), "{why}");
    let moved = Profile {
        players: 8,
        ..Profile::screen()
    };
    let why = Tables::new(moved, Some(mix("cpl:7,standard:3")))
        .err()
        .unwrap();
    assert!(why.contains("--players"), "{why}");
}

/// A mixed batch in which every CPL seat of the gene wins as often as one
/// without it, and the CPL games cost four times as much.
fn mixed_batch(gene_costs: f64) -> (Header, Vec<Row>) {
    let mut header = test_header(&["a"]);
    header.players = SCREEN_PLAYERS;
    header.table_mix = "cpl:70,standard:30".into();
    let tables = Tables::new(Profile::screen(), Some(mix("cpl:70,standard:30"))).unwrap();
    header.tables = tables.terms(0, 3_000);
    let mut rng = Rng::new(7);
    let mut rows = Vec::new();
    for seed in 0..3_000 {
        let cpl = tables.at(seed).cpl;
        let seats = if cpl { 10 } else { 6 };
        let winner = rng.below(seats);
        let genes: Vec<bool> = (0..seats).map(|_| rng.chance(0.5)).collect();
        let on = genes.iter().filter(|on| **on).count() as f64;
        let secs = if cpl { 22.0 } else { 5.7 } * (gene_costs * on / seats as f64).exp();
        for (seat, on) in genes.into_iter().enumerate() {
            let mut row = test_row(
                seed as usize,
                seat,
                if on { "1" } else { "0" },
                seat == winner,
            );
            row.seed = seed;
            row.winner = Some(winner);
            row.victory = "science".into();
            row.civ = "rome".into();
            row.player_target = "science".into();
            row.turn = 150;
            row.secs = secs;
            row.table = if cpl { CPL.into() } else { String::new() };
            rows.push(row);
        }
    }
    (header, rows)
}

#[test]
fn a_gene_that_does_nothing_reads_nothing_over_two_tables() {
    let (header, rows) = mixed_batch(0.0);
    let estimates = estimate(&header, &rows);
    assert_eq!((estimates.games, estimates.seats), (3_000, 26_400));
    let gene = &estimates.genes[0];
    assert!(gene.win_z().abs() < 3.0, "z {}", gene.win_z());
    assert!((chance(&header, 26_400, 3_000) - 3_000.0 / 26_400.0).abs() < 1e-12);
    let read = by_table(&header, &rows);
    assert_eq!(
        (&read[CPL]["games"], &read[CPL]["seats"]),
        (&2_100.into(), &21_000.into())
    );
    assert_eq!(
        (&read[STANDARD]["games"], &read[STANDARD]["seats"]),
        (&900.into(), &5_400.into())
    );
    assert!((read[CPL]["overall_win"].as_f64().unwrap() - 0.1).abs() < 1e-12);
}

/// The price of a gene is a seat's, not the table's: without the split, the ten
/// seats of the dearer game would read as the gene's own cost.
#[test]
fn a_gene_costs_the_same_at_either_table() {
    let (header, rows) = mixed_batch(0.12);
    let costs = estimate_costs(&header, &rows, CostClock::Wall);
    // Every seat on is 12% of a game, so one of six is 2%.
    let percent = costs["a"].compute_pct();
    assert!((percent - 2.02).abs() < 0.05, "{percent}");
    let (header, rows) = mixed_batch(0.0);
    let percent = estimate_costs(&header, &rows, CostClock::Wall)["a"].compute_pct();
    assert!(percent.abs() < 0.05, "{percent}");
}

/// The mask readings stay the standard table's: a CPL game leaves every victory
/// open and is not one of the mask `none`.
#[test]
fn the_masks_read_the_standard_table_alone() {
    let (header, mut rows) = mixed_batch(0.0);
    for row in rows.iter_mut().filter(|row| row.at_the_standard_table()) {
        if row.seed % 2 == 1 {
            row.victories_off = vec!["diplomatic".into()];
        }
    }
    let masks = genes_by_mask(&header, &rows);
    let games = |mask: &str| masks[mask]["games"].as_u64().unwrap();
    assert_eq!(games("none") + games("diplomatic"), 900);
    assert!(rows_in_mask(rows, "none")
        .iter()
        .all(Row::at_the_standard_table));
}

/// The league's board, as the ledger's readers are told of it, and one that
/// every seat of the screen can plan on.
#[test]
fn a_cpl_game_is_the_leagues() {
    let world = cpl_world(20_261_260_711_930);
    let count =
        |is: fn(&civvis::game::Player) -> bool| world.players.iter().filter(|p| is(p)).count();
    assert_eq!(count(|p| p.is_major()), CPL_MAJORS);
    assert_eq!(count(|p| p.is_city_state()), CPL_CITY_STATES);
    assert_eq!(world.base_ruleset, civvis::setup::BaseRuleset::CplPractice);
    assert_eq!(world.max_turns, GameSpeed::Online.turn_limit());
    assert!(world.barb_pid.is_none());
    assert!(cpl_maps().contains(&world.map_script));
    let genes = gene_table();
    let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    assert!(seat_with_genome(&genes, &genome).uses_player_observation());
}
