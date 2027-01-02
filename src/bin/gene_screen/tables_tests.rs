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

#[test]
fn graded_finish_and_by_target_price_lane_specialists_and_tolerate_legacy_rows() {
    let mut header = test_header(&["lab_specialist", "broad_edge"]);
    header.players = SCREEN_PLAYERS;
    let lanes = [
        "science",
        "culture",
        "religion",
        "diplomatic",
        "domination",
        "score",
    ];
    let mut rng = Rng::new(42);
    let mut rows = Vec::new();
    for game in 0..1_200usize {
        let seed = 900_000 + game as u64;
        let mut raw_strength = [0.0f64; 6];
        let mut bits_of = [[false; 2]; 6];
        for seat in 0..6 {
            let g0 = rng.chance(0.5);
            let g1 = rng.chance(0.5);
            bits_of[seat] = [g0, g1];
            let lane = lanes[(game + seat) % lanes.len()];
            // `lab_specialist` adds large victory proximity only on `science`;
            // `broad_edge` adds a moderate lift on every lane.
            let lift =
                if g0 && lane == "science" { 0.45 } else { 0.0 } + if g1 { 0.16 } else { 0.0 };
            raw_strength[seat] = (rng.next_u64() as f64 / u64::MAX as f64) * 0.55 + lift;
        }
        let mut order: Vec<usize> = (0..6).collect();
        order.sort_by(|&a, &b| raw_strength[b].total_cmp(&raw_strength[a]));
        let winner = order[0];
        let mut place = [0usize; 6];
        for (rank_zero, &seat) in order.iter().enumerate() {
            place[seat] = rank_zero;
        }
        for seat in 0..6 {
            let genome: String = bits_of[seat]
                .iter()
                .map(|&on| if on { '1' } else { '0' })
                .collect();
            let mut row = test_row(game, seat, &genome, seat == winner);
            row.seed = seed;
            row.winner = Some(winner);
            row.rank = place[seat] + 1;
            row.finish = Some((5 - place[seat]) as f64 / 5.0);
            row.score_share = 1.0 / 6.0;
            row.victory = lanes[(game + winner) % lanes.len()].into();
            row.civ = "rome".into();
            row.player_target = lanes[(game + seat) % lanes.len()].into();
            row.turn = 140;
            row.secs = 4.0;
            rows.push(row);
        }
    }

    let analysis = ScreenAnalysis::new(&header, &rows);
    let path = std::env::temp_dir().join(format!(
        "civvis_gene_screen_finish_target_{}.json",
        std::process::id()
    ));
    let path_str = path.to_string_lossy().into_owned();
    write_json_summary(&path_str, &header, &rows, &analysis);
    let text = std::fs::read_to_string(&path).expect("summary json written");
    let _ = std::fs::remove_file(&path);
    let json: serde_json::Value = serde_json::from_str(&text).expect("valid summary json");

    let overall_finish = json["overall_finish"].as_f64().expect("overall_finish");
    assert!((overall_finish - 0.5).abs() < 1e-9, "{overall_finish}");
    assert!(json["deal_explains"]["finish"].as_f64().is_some());
    assert!(json["resolution"]["finish_pp"].as_f64().is_some());

    let genes = json["genes"].as_array().expect("genes array");
    let lab = &genes[0];
    let broad = &genes[1];
    assert_eq!(lab["tag"], "lab_specialist");
    assert!(lab["finish_delta_pp"].as_f64().unwrap() > 2.0);
    assert!(lab["finish_se_pp"].as_f64().unwrap() > 0.0);
    assert!(lab["finish_z"].as_f64().unwrap() > 3.0);
    assert!(lab["finish_resolves_pp"].as_f64().unwrap() > 0.0);
    assert!(lab["adjusted_finish_pp"].as_f64().unwrap() > 2.0);
    assert!(lab["adjusted_finish_se_pp"].as_f64().unwrap() > 0.0);
    assert!(broad["finish_delta_pp"].as_f64().unwrap() > 4.0);
    assert!(broad["adjusted_finish_pp"].as_f64().unwrap() > 4.0);

    // Per-target breakdown isolates the specialist from 5:1 cross-lane dilution.
    let targets = json["by_target"].as_object().expect("by_target object");
    assert_eq!(targets.len(), 6);
    let sci_genes = targets["science"]["genes"]
        .as_array()
        .expect("science genes");
    let cul_genes = targets["culture"]["genes"]
        .as_array()
        .expect("culture genes");
    let sci_lab_finish = sci_genes[0]["finish_delta_pp"].as_f64().unwrap();
    let cul_lab_finish = cul_genes[0]["finish_delta_pp"].as_f64().unwrap();
    let pooled_lab_finish = lab["finish_delta_pp"].as_f64().unwrap();
    assert!(
        sci_lab_finish > 3.0 * pooled_lab_finish,
        "science lane finish {sci_lab_finish} should exceed pooled {pooled_lab_finish}"
    );
    assert!(
        cul_lab_finish.abs() < 4.0,
        "culture lane finish {cul_lab_finish} should stay near zero"
    );
    assert!(sci_genes[0]["adjusted_finish_pp"].as_f64().unwrap() > 15.0);

    // Legacy rows without `finish` or `player_target` yield nulls cleanly.
    let mut legacy_rows = rows.clone();
    for row in &mut legacy_rows {
        row.finish = None;
        row.player_target.clear();
    }
    let legacy_est = estimate(&header, &legacy_rows);
    assert!(legacy_est.overall_finish.is_none());
    assert!(legacy_est.deal_finish.is_none());
    assert!(legacy_est
        .genes
        .iter()
        .all(|g| g.finish.is_none() && g.adjusted_finish.is_none()));
    assert!(by_target(&header, &legacy_rows).is_null());

    // Mixed legacy + modern rows fit `finish` on the modern subset without dropping wins.
    let mut half_rows = rows;
    for row in half_rows.iter_mut().filter(|r| r.game < 600) {
        row.finish = None;
    }
    let half_est = estimate(&header, &half_rows);
    assert_eq!(half_est.seats, 7_200);
    assert!(half_est.overall_finish.is_some());
    assert!(half_est.genes[0].finish.is_some());
    assert!(half_est.genes[0].adjusted_finish.is_some());
}

#[test]
fn cpl_stressors_guard_the_ledger_header_and_validate_cli_combinations() {
    let genes = gene_table();
    let args =
        |words: &[&str]| -> Vec<String> { words.iter().map(|word| (*word).to_string()).collect() };

    // Default header omits `cpl_stressors` completely and stays `standard`.
    let default_args = args(&["--games", "10"]);
    let run = options::Run::from_args(&default_args);
    let draw = gene_draw::GeneDraw::from_args(&default_args, &genes);
    let plain_profile = Profile::from_args(&default_args, &genes);
    assert!(!plain_profile.cpl_stressors.active());
    let plain_tables = Tables::new(plain_profile, None).expect("default tables");
    let plain_header = Header::of_batch(
        options::target_mix(&default_args),
        &run,
        &plain_tables,
        &genes,
        &draw,
    );
    assert_eq!(shape_of(&plain_header), "standard");
    let serialized = serde_json::to_value(&plain_header).expect("header serializes");
    assert!(
        serialized.get("cpl_stressors").is_none(),
        "default header must omit cpl_stressors"
    );

    // Without `--table-mix`, any CPL stressor is refused by `Tables::new`.
    let stressed_args = args(&[
        "--cpl-unstack",
        "--cpl-refuse",
        "both",
        "--cpl-order-limit",
        "4",
        "--cpl-raiders",
        "2",
        "--cpl-ffa",
        "1",
    ]);
    let stressed_profile = Profile::from_args(&stressed_args, &genes);
    assert!(stressed_profile.cpl_stressors.active());
    assert_eq!(
        stressed_profile.cpl_stressors.id(),
        "unstack,refuse=both,order-limit=4,raiders=2,ffa=1"
    );
    let err = Tables::new(stressed_profile.clone(), None)
        .err()
        .expect("stressor without table-mix must fail");
    assert!(err.contains("--table-mix"), "{err}");

    // With `--table-mix`, `Header::of_batch` stamps `cpl_stressors`, reduces
    // `target_seats` by the adversarial CPL chairs, and marks `shape_of` as `legacy`.
    let cpl_tables =
        Tables::new(stressed_profile, Some(mix("cpl:70,standard:30"))).expect("mixed tables");
    // 10 games from default seed: 7 CPL * (10 - 3) + 3 standard * 6 = 49 + 18 = 67 measured seats.
    assert_eq!(cpl_tables.measured_seats(run.start_seed, 10), 67);
    let stressed_header = Header::of_batch(
        options::target_mix(&default_args),
        &run,
        &cpl_tables,
        &genes,
        &draw,
    );
    assert_eq!(
        stressed_header.cpl_stressors,
        "unstack,refuse=both,order-limit=4,raiders=2,ffa=1"
    );
    assert_eq!(shape_of(&stressed_header), "legacy");
}

#[test]
fn cpl_stressors_execute_unstacking_refusals_order_caps_and_adversarial_chairs() {
    let genes = gene_table();
    let args: Vec<String> = [
        "--table-mix",
        "cpl:100",
        "--cpl-unstack",
        "--cpl-refuse",
        "both",
        "--cpl-order-limit",
        "3",
        "--cpl-raiders",
        "2",
        "--cpl-ffa",
        "1",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let profile = Profile::from_args(&args, &genes);
    let tables = Tables::new(profile, options::table_mix(&args)).expect("cpl:100 tables");
    let cpl_profile = tables.at(20_261_260_711_930);
    assert!(cpl_profile.cpl);
    assert_eq!(cpl_profile.measured_seats(), 7);

    let default_genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
    let genomes: Vec<Vec<bool>> = vec![default_genome; CPL_MAJORS];

    // Cut the match at turn 3 and check that `host_gate` installs `Refusal::Both`
    // while `step_observed_cycle_with_limit` caps per-turn orders.
    let mut gate_checked = false;
    GAME_SETUP.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(|g: &mut Game| {
            g.max_turns = 3;
        }));
    });
    GAME_OBSERVER.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(|g: &Game| {
            let installed = g
                .host_gate
                .as_ref()
                .and_then(|gate| {
                    gate.as_any()
                        .downcast_ref::<civvis::ffa::refusals::Refusal>()
                })
                .copied();
            assert_eq!(
                installed,
                Some(civvis::ffa::refusals::Refusal::Both),
                "host_gate installed for --cpl-refuse both"
            );
        }));
    });
    let rows = one_game::play_game(cpl_profile, &genes, 0, 20_261_260_711_930, &genomes);
    GAME_SETUP.with(|slot| *slot.borrow_mut() = None);
    GAME_OBSERVER.with(|slot| {
        gate_checked = slot.borrow().is_some();
        *slot.borrow_mut() = None;
    });
    assert!(gate_checked);
    assert_eq!(rows.len(), CPL_MAJORS);

    let measured: Vec<&Row> = rows.iter().filter(|r| r.kind == "game").collect();
    let rivals: Vec<&Row> = rows.iter().filter(|r| r.kind == "rival").collect();
    assert_eq!(measured.len(), 7);
    assert_eq!(rivals.len(), 3);
    assert_eq!(
        rivals.iter().filter(|r| r.rival_mix == "ffa-raid").count(),
        2
    );
    assert_eq!(rivals.iter().filter(|r| r.rival_mix == "ffa").count(), 1);
    assert!(rivals.iter().all(|r| r.genome.is_empty()));
    assert!(measured.iter().all(|r| r.genome.len() == genes.len()));
    assert!(measured
        .iter()
        .all(|r| r.table == CPL && r.finish.is_some()));
}
