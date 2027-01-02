//! Playing what the command line asked for: the header that says what it was,
//! then the whole batch or one game of it again.

use super::gene_draw::GeneDraw;
use super::options::{refuse, Run, Slice};
use super::*;
use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One run of the screen, with everything decided before its first game.
pub(super) struct Session {
    run: Run,
    tables: Tables,
    genes: Vec<Gene>,
    draw: GeneDraw,
    header: Header,
}

/// Open the file the rows go to. A batch adds to one that holds rows only when
/// told to, and a replay never writes over an earlier one.
pub(super) fn open_output(path: &str, append: bool, replay: bool) -> File {
    let holds_rows = std::fs::metadata(path).is_ok_and(|meta| meta.len() > 0);
    if !replay && !append && holds_rows {
        refuse(format!(
            "{path} already holds rows; pass --append to add to it (with a disjoint --start-seed) or --out for a new file"
        ));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .create_new(replay)
        .append(true)
        .open(path)
        .unwrap_or_else(|error| refuse(format!("cannot open {path}: {error}")))
}

impl Session {
    pub(super) fn new(
        target_mix: String,
        run: Run,
        tables: Tables,
        genes: Vec<Gene>,
        draw: GeneDraw,
    ) -> Session {
        let header = Header::of_batch(target_mix, &run, &tables, &genes, &draw);
        Session {
            run,
            tables,
            genes,
            draw,
            header,
        }
    }

    /// ⚠ PRINTED BEFORE THE BATCH, not after it. An eight-hour screen whose
    /// build could not be identified is eight hours the ledger will refuse, and
    /// the operator can see that in the first line instead of at the end.
    pub(super) fn announce(&self) {
        let header = &self.header;
        println!("{}", build_line(header));
        println!("{}", tables::mix_line(header));
        println!("{}", field_line(header));
        if let Some(planners) = self.tables.standard.simultaneous {
            println!(
                "turn structure: simultaneous across {planners} planner(s) — the fast self-play \
                 probe: every seat plans against the board as it stood at the top of the turn; \
                 a different game, so never a ledger source"
            );
        }
        println!("{}", mask_line(header));
        println!("{}", difficulty_line(header));
        println!("{}", rivals_line(header));
    }

    /// Play one game of the batch again, with the change asked for, and write
    /// it as a diagnostic that no analysis counts.
    pub(super) fn replay(&self, request: replay::Request, mut out: File) {
        let replay::Request { game, edit, target } = request;
        let (run, seed) = (&self.run, self.run.seed(game));
        println!("replaying game {game} of {}, seed {seed}", run.games);
        let profile = self.tables.at(seed);
        let mut genomes = self.draw.genomes(run, profile, game);
        let change = edit.map(|edit| edit.apply(&mut genomes));
        let rows =
            play_game_with_target(profile, &self.genes, game, seed, &genomes, target.as_ref());
        replay::write(
            &mut out,
            &self.header,
            run.games,
            game,
            &rows,
            change,
            target.as_ref(),
        )
        .expect("write replay");
        out.flush().expect("flush replay");
        println!("diagnostic replay written to {}", profile.journal_base);
    }

    /// Play every game, write its rows as it ends, and print the table.
    pub(super) fn play_batch(&self, mut out: File) {
        write_line(&mut out, &self.header);
        self.print_plan();
        let mine = self.run.slice.games(self.run.games);
        let games = mine.len();
        let started = Instant::now();
        let done = AtomicUsize::new(0);
        let out = std::sync::Mutex::new(out);
        let played: Vec<Vec<Row>> = civvis::parallel::map_reporting(
            games,
            self.run.jobs,
            |at| {
                let game = mine[at];
                let _room = room::wait_for_room();
                let profile = self.tables.at(self.run.seed(game));
                play_game(
                    profile,
                    &self.genes,
                    game,
                    self.run.seed(game),
                    &self.draw.genomes(&self.run, profile, game),
                )
            },
            |_at, rows| {
                let mut out = out.lock().expect("row writer");
                for row in rows {
                    write_line(&mut *out, row);
                }
                out.flush().expect("flush rows");
                let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                if !self.run.quiet {
                    print_progress(rows, finished, games, started.elapsed().as_secs_f64());
                }
            },
        );
        let rows: Vec<Row> = played.into_iter().flatten().collect();
        let elapsed = started.elapsed().as_secs_f64();
        println!(
            "\n{games} games ({} seats) in {elapsed:.0}s ({:.2} games/s)",
            rows.len(),
            games as f64 / elapsed.max(1e-9),
        );
        println!(
            "city yields on the planning views ({}): {} answered from what a view kept, {} derived",
            match VIEW_YIELDS.get().copied().unwrap_or_default() {
                ViewYields::Kept => "kept",
                ViewYields::Derived => "--no-kept-yields",
                ViewYields::Audited =>
                    "--audit-kept-yields, every reuse derived again and compared",
            },
            VIEW_YIELD_READS[0].load(Ordering::Relaxed),
            VIEW_YIELD_READS[1].load(Ordering::Relaxed),
        );
        if self.header.stop_at > 0 {
            println!("{}", stopped_line(self.header.stop_at));
            return;
        }
        print_table(
            &self.header,
            &rows,
            &ScreenAnalysis::new(&self.header, &rows),
        );
    }

    fn print_plan(&self) {
        let (run, profile, draw) = (&self.run, &self.tables.standard, &self.draw);
        let mixed = self.tables.mix.is_some();
        println!(
            "gene screen: {games} games ({} measured seats of {} chairs, every drawn seat its own genome, on at p={} / {} default-on) · {} of {} genes screened · {players}p {}x{} {} · {} · {} turns · {} city-states · {} civs · seeds {}..{} · {} jobs · rows → {}",
            self.tables.measured_seats(run.start_seed, run.games),
            if mixed {
                self.tables.measured_seats(run.start_seed, run.games)
            } else {
                run.games * profile.players
            },
            draw.p_on,
            draw.p_default_on,
            draw.screened.iter().filter(|&&screened| screened).count(),
            self.genes.len(),
            profile.width,
            profile.height,
            profile.map.id(),
            profile.speed.id(),
            profile.turns,
            profile.city_states,
            if profile.randomize_civs { "shuffled" } else { "stock-seated" },
            run.start_seed,
            run.start_seed + run.games as u64 - 1,
            run.jobs,
            profile.journal_base,
            games = run.games,
            players = profile.players,
        );
        if run.slice != Slice::WHOLE {
            println!(
                "slice {}/{}: this process plays {} of them",
                run.slice.index,
                run.slice.of,
                run.slice.games(run.games).len()
            );
        }
    }
}

fn write_line(mut out: impl Write, line: &impl Serialize) {
    let line = serde_json::to_string(line).expect("a line serializes");
    writeln!(out, "{line}").expect("write a line");
}

/// One line for the game that just ended, the `finished`-th of `games`.
fn print_progress(rows: &[Row], finished: usize, games: usize, elapsed: f64) {
    let row = &rows[0];
    // The measured seats' civs, so a reader can see what was measured (a
    // shuffled civ or the one asked for).
    let measured = rows
        .iter()
        .map(|row| format!("{} {}", row.seat, row.civ))
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "[{finished:>5}/{games}] game {} seed {} ({} seats; measured {measured}) · {} · t{} · {} · {:.0}s ({:.2} games/s, ~{:.0}s left)",
        row.game,
        row.seed,
        rows.len(),
        if row.victory.is_empty() { "-" } else { &row.victory },
        row.turn,
        match rows.iter().find(|row| row.win) {
            Some(winner) => format!("winner seat {} ({})", winner.seat, winner.civ),
            None => "no winner".to_string(),
        },
        row.secs,
        finished as f64 / elapsed.max(1e-9),
        elapsed / finished as f64 * (games - finished) as f64
    );
}

impl Header {
    /// What a batch is, in the terms its rows are read back with.
    pub(super) fn of_batch(
        target_mix: String,
        run: &Run,
        tables: &Tables,
        genes: &[Gene],
        draw: &GeneDraw,
    ) -> Header {
        let profile = &tables.standard;
        let (seed, games) = (run.start_seed, run.games);
        let mask = profile.victory_mask.as_ref();
        let rotation = profile.difficulty_rotate.as_ref();
        let when = |on: bool, name: &str| if on { name.to_string() } else { String::new() };
        Header {
            target_mix,
            player_contract: civvis::ai::player::CONTRACT.to_string(),
            kind: "header".to_string(),
            genes: draw.tags.clone(),
            screened: draw
                .tags
                .iter()
                .zip(&draw.screened)
                .filter(|(_, &screened)| screened)
                .map(|(tag, _)| tag.clone())
                .collect(),
            players: profile.players,
            width: profile.width,
            height: profile.height,
            turns: profile.turns,
            city_states: profile.city_states,
            speed: profile.speed.id().to_string(),
            map: profile.map.id().to_string(),
            baseline: "best".to_string(),
            start_seed: seed,
            randomize_civs: profile.randomize_civs,
            victories: civvis::game::VictoryConditions::NAMES
                .iter()
                .filter(|name| profile.victories.is_enabled(name))
                .copied()
                .collect::<Vec<_>>()
                .join(","),
            all_seats: true,
            contested_field: profile
                .field
                .iter()
                .map(|target| target.as_str())
                .collect::<Vec<_>>()
                .join(","),
            native_competitions: profile.native_competitions,
            turn_structure: when(profile.simultaneous.is_some(), "simultaneous"),
            contested_field_genes: profile.field_genes.join(","),
            victory_mask: mask.map(VictoryMask::id).unwrap_or_default(),
            table_mix: tables.mix.as_ref().map(TableMix::id).unwrap_or_default(),
            cpl_stressors: profile.cpl_stressors.id(),
            tables: tables.terms(seed, run.target_games),
            victory_mask_games: mask
                .map(|mask| {
                    mask.games_by_mask(tables.standard_seeds(seed, games), profile.victories)
                })
                .unwrap_or_default(),
            difficulty: when(rotation.is_none(), &profile.difficulty),
            difficulty_rotate: rotation.map(DifficultyRotation::id).unwrap_or_default(),
            barbarian_difficulty: barbarian_rung().to_string(),
            difficulty_games: rotation
                .map(|rotation| rotation.games_by_rung(seed, games))
                .unwrap_or_default(),
            rivals: when(
                profile.rivals,
                batch_rival_mode_mix(profile.faithful, profile.oldguard),
            ),
            rival_games: if profile.rivals {
                rival_mode_games(profile.faithful, profile.oldguard, seed, games)
            } else {
                BTreeMap::new()
            },
            handicap: when(profile.handicap_rivals, HANDICAP_RIVALS),
            rival_chairs: if profile.rivals {
                profile.rival_chairs
            } else {
                0
            },
            rival_rung: profile
                .rival_rung
                .as_ref()
                .map(RivalRung::id)
                .unwrap_or_default(),
            rival_pace: profile.rival_pace,
            seat_pace: profile.seat_pace,
            rival_victory_pace: profile.rival_victory_pace.unwrap_or(0),
            rival_late_science: profile.rival_late_science.unwrap_or(0),
            rival_live_yields: profile.rival_live_yields,
            stop_at: profile.stop_at.unwrap_or(0),
            rival_space_floor: profile.rival_space_floor.unwrap_or(0),
            rival_luxury_sales: profile.rival_luxury_sales,
            rival_war_pace: profile.rival_war_pace.unwrap_or(0),
            rival_peace_rate: profile.rival_peace_rate.unwrap_or(0),
            rival_walls: profile.rival_walls.unwrap_or(0),
            rival_host_tactics: profile.rival_host_tactics,
            rival_sieges: profile.rival_sieges,
            rival_mod: profile.rival_mod.clone().unwrap_or_default(),
            rival_lanes: profile
                .rival_lanes
                .as_ref()
                .map(rival_lanes::RivalLanes::id)
                .unwrap_or_default(),
            rival_statue: profile
                .rival_statue
                .as_ref()
                .map(rival_statue::RivalStatue::id)
                .unwrap_or_default(),
            lobby: profile.lobby.id(),
            rival_contests_diplomacy: profile.rival_contests_diplomacy,
            rival_apostle_attacks: profile.rival_apostle_attacks,
            rival_no_era_boosts: profile.rival_no_era_boosts,
            seat_cheat_level: profile.seat_cheat_level,
            exp: profile.exp.clone(),
            seat_civ: profile.seat_civ.clone().unwrap_or_default(),
            deployment_genome: draw.deployment_genome,
            seat_genes: SEAT_GENES.get().cloned().unwrap_or_default(),
            lane_genes: LANE_GENES.get().cloned().unwrap_or_default(),
            one_of_each_lane: ONE_OF_EACH_LANE.get().is_some(),
            auto_arms_off: AUTO_ARMS_OFF.get().copied().unwrap_or(0),
            design: "independent".to_string(),
            prior: draw.probabilities.clone(),
            families: draw
                .families
                .iter()
                .map(|family| family.iter().map(|&i| draw.tags[i].clone()).collect())
                .collect(),
            p_on: draw.p_on,
            p_default_on: draw.p_default_on,
            build: stamp_build(genes),
            batch: Batch {
                target_games: run.target_games,
                // ⚠ MEASURED seats, not chairs. A pinned pursuer plays the game
                // and is never observed, so counting it here would report a
                // screen as complete a third before it was.
                target_seats: tables.measured_seats(seed, run.target_games),
                target_pairs: 0,
                target_comparisons: 0,
                seed_first: seed,
                seed_last: seed + run.target_games as u64 - 1,
            },
        }
    }
}
