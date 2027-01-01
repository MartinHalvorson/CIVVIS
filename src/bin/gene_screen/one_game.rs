//! One game of a batch: the terms it is played on, who sits where, how it is
//! run, and the rows read off it when it ends.

use super::readings::{cities_lost_and_taken, counter, Readings, Seating};
use super::*;
use civvis::ai::{run_game_until, Ai};
use civvis::host_tactics::{
    HostTactics, HostTacticsSeat, TacticsCensus, FIRAXIS_RATES, RHAI_RATES, RHAI_SIEGE_RATES,
};
use civvis::reasoning::Journal;
use std::sync::atomic::Ordering;

pub(super) fn play_game(
    profile: &Profile,
    genes: &[Gene],
    game: usize,
    seed: u64,
    genomes: &[Vec<bool>],
) -> Vec<Row> {
    play_game_with_target(profile, genes, game, seed, genomes, None)
}

pub(super) fn play_game_with_target(
    profile: &Profile,
    genes: &[Gene],
    game: usize,
    seed: u64,
    genomes: &[Vec<bool>],
    change: Option<&replay::Target>,
) -> Vec<Row> {
    let started = Instant::now();
    let cpu_started = thread_cpu_seconds();
    let table = Table::new(profile, genes, game, seed, genomes, change);
    let mut world = table.world();
    let seating = table.seating(&world);
    let mut host_only_off: Vec<Vec<String>> = vec![Vec::new(); seating.majors.len()];
    let mut ais: Vec<AdvancedAi> = (0..world.players.len())
        .map(
            |pid| match seating.majors.iter().position(|&major| major == pid) {
                Some(index) => table.seat(index, &mut host_only_off[index]),
                None => AdvancedAi::new(),
            },
        )
        .collect();
    // A target guides this player's strategy. Every major still takes
    // part in the regular World Congress, including field and rival seats.
    for &pid in &seating.majors {
        ais[pid].enable_tournament_ballots();
    }
    // ⭐ `--no-kept-yields` / `--audit-kept-yields`: see `VIEW_YIELDS`.
    if let Some(&mode) = VIEW_YIELDS.get() {
        for ai in &mut ais {
            ai.set_view_yields(mode);
        }
    }
    // ⭐ `--journal`: one shared log for this game's measured seats and the
    // seat `--live-genome` pins (every seat but a rival chair).
    let journal = profile
        .journal_seeds
        .contains(&seed)
        .then(Journal::recording);
    if let Some(journal) = &journal {
        for pid in &seating.majors {
            if !seating.chairs.contains(pid) {
                ais[*pid].attach_journal(journal.handle());
            }
        }
    }
    let moods = rival_moods::Census::with_opinions(table.rhai_moods.then_some(seed));
    deal_one_wonder_each(&mut world, &table, &seating);
    let mut readings = Readings::new(&world, profile, &seating, moods, journal);
    let mut rivals = table.run(&mut world, &mut ais, &seating, &mut readings);
    for ai in &ais {
        let seat = ai.view_yields();
        VIEW_YIELD_READS[0].fetch_add(seat.reused, Ordering::Relaxed);
        VIEW_YIELD_READS[1].fetch_add(seat.derived, Ordering::Relaxed);
    }
    test_observe(&world);
    readings.write_journal(&format!("{}.journal.{seed}.txt", profile.journal_base));
    let secs = started.elapsed().as_secs_f64();
    let cpu_secs = cpu_started
        .zip(thread_cpu_seconds())
        .map(|(from, to)| to - from);
    let closed = table.closed_victories();
    let finish = civvis::game_elo::finishes(&world);
    let mut rows = Vec::new();
    for (index, &seat) in seating.majors.iter().enumerate() {
        if table.pinned_lane(index).is_some() {
            continue;
        }
        let genome = table.genome_on_the_row(index);
        let mut row = row_for_seat(&world, game, seed, seat, genome, secs);
        row.cpu_secs = cpu_secs;
        row.finish = finish.get(&seat).copied();
        row.victories_off = closed.clone();
        if profile.cpl {
            row.table = tables::CPL.to_string();
            row.table_map = world.map_script.id().to_string();
        }
        row.difficulty = table.difficulty.clone();
        row.host_only_off = std::mem::take(&mut host_only_off[index]);
        readings.write_onto(&mut row, &world, seat);
        write_plans(&mut row, &mut ais[seat], &world, seat);
        write_final_board(&mut row, &world, seat);
        rivals.write_onto(&mut row, seat);
        table.write_role(&mut row, index);
        if profile.rivals && !seating.chairs.contains(&seat) {
            row.chair_tactics = rivals.tactics_report();
        }
        rows.push(row);
    }
    rows
}

/// EXPERIMENT: at a league table each rule goes to one Science or free seat, drawn from
/// the seed. One seat can own a Wonder, so seats that share a rule race each other for
/// it. This version deals the route hub, the last chops and the allied routes, so that a
/// fourth racer plays without a rule; from seed 1,014,000,000 on the route hub alone, and
/// from seed 1,015,000,000 on the zones and Aqueducts laid out for each other alone. From
/// seed 1,017,000,000 on it deals the Republic's card alone, and from seed 1,018,000,000 on
/// that and the zones. From seed 1,019,000,000 on every rule goes to half the seats.
fn deal_one_wonder_each(world: &mut Game, table: &Table<'_>, seating: &Seating) {
    if !table.profile.cpl {
        return;
    }
    let mut racers: Vec<usize> = Vec::new();
    for (index, &pid) in seating.majors.iter().enumerate() {
        let plan = table.target(index);
        if matches!(
            plan,
            SeatPlan::Open | SeatPlan::Lane(VictoryTarget::Science)
        ) {
            racers.push(pid);
        }
    }
    let mut rng = Rng::new(table.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x3C6E_F372_FE94_F82B);
    for last in (1..racers.len()).rev() {
        racers.swap(last, rng.below(last + 1));
    }
    // Rules that no seat can take from another: each Science or free seat has each of them
    // by a coin of its own. From seed 1,020,000,000 on without the Republic's card.
    if table.seed >= 1_019_000_000 {
        let rules = [
            "exp_hub",
            "exp_last_chops",
            "exp_allied",
            "exp_setups",
            "exp_republic",
        ];
        let dealt = if table.seed >= 1_020_000_000 { 4 } else { 5 };
        // From seed 1,021,000,000 on the worth of the league's buildings and Labs alone.
        let alone = ["exp_mills", "exp_labs"];
        // And from seed 1,022,000,000 on four late gifts, to price them.
        let late = [
            "exp_free_culture",
            "exp_free_third",
            "exp_free_sankore",
            "exp_free_forbidden",
        ];
        // From seed 1,023,000,000 on the new prices again, and a Science seat that digs.
        let priced = ["exp_mills", "exp_labs", "exp_digs"];
        // From seed 1,024,000,000 on the two rules that passed 1,000 maps, on the corrected
        // league rules, beside the two prices.
        let passed = ["exp_hub", "exp_setups", "exp_mills", "exp_labs"];
        // From seed 1,025,000,000 on districts placed for their neighbours too.
        let together = ["exp_together", "exp_setups"];
        // From seed 1,026,000,000 on what the league's Wonders pay on routes and land.
        let wonders = ["exp_wonders"];
        // From seed 1,027,000,000 on why free Housing wins, and Food at a district slot.
        let growth = ["exp_housing", "exp_no_rush", "exp_slot_food"];
        // From seed 1,028,000,000 on Liang's City Parks, free.
        let parks = ["exp_free_parks", "exp_parks_soon"];
        // From seed 1,029,000,000 on Liang lays them herself, for three titles.
        let round = ["exp_liang", "exp_liang_first"];
        // From seed 1,029,001,000 on the card for Housing by districts beside it.
        let housed = ["exp_liang", "exp_liang_first", "exp_medina"];
        // From seed 1,032,000,000 on whose points win, and city sites chosen for them.
        let points = [
            "exp_points_campus",
            "exp_points_zone",
            "exp_points_gold",
            "exp_sites",
        ];
        // From seed 1,033,000,000 on points a seat counts and is not paid, and Science
        // counted for more in the payback list, sooner, the Medina Quarter card, and a plan
        // that turns to Science before turn 100.
        let counted = [
            "exp_count_campus",
            "exp_count_campus_more",
            "exp_count_gold",
            "exp_learn_mid",
            "exp_learn_early",
            "exp_medina",
            "exp_commit",
            "exp_commit_sooner",
        ];
        // From seed 1,036,000,000 on, among players with one friend each, what three cities
        // taken from a neighbour are worth: one seat takes them on turn 80, one on 105.
        if table.seed >= 1_036_000_000 {
            for &pid in &seating.majors {
                (world.players[pid].counters).insert("exp_one_friend".to_string(), 1);
            }
            for &pid in &racers {
                (world.players[pid].counters).insert("exp_racer".to_string(), 1);
            }
            // From seed 1,037,000,000 on no cities: an army for each Domination seat.
            if table.seed >= 1_037_000_000 {
                for (index, &pid) in seating.majors.iter().enumerate() {
                    if matches!(
                        table.target(index),
                        SeatPlan::Lane(VictoryTarget::Domination)
                    ) {
                        (world.players[pid].counters).insert("exp_army".to_string(), 1);
                    }
                }
                return;
            }
            let coins = ["exp_conquest_soon", "exp_conquest_late"];
            for (coin, pid) in coins.into_iter().zip(racers) {
                (world.players[pid].counters).insert(coin.to_string(), 1);
            }
            return;
        }
        // From seed 1,034,000,000 on no rule: what Production and Gold go into.
        if table.seed >= 1_034_000_000 {
            for pid in racers {
                world.players[pid]
                    .counters
                    .insert("exp_ledger".to_string(), 1);
            }
            // From seed 1,035,000,000 on each player may have one friend or ally.
            if table.seed >= 1_035_000_000 {
                for &pid in &seating.majors {
                    (world.players[pid].counters).insert("exp_one_friend".to_string(), 1);
                }
            }
            return;
        }
        let (rules, dealt) = if table.seed >= 1_033_000_000 {
            (&counted[..], 8)
        } else if table.seed >= 1_032_000_000 {
            (&points[..], 4)
        } else if table.seed >= 1_029_001_000 {
            (&housed[..], 3)
        } else if table.seed >= 1_029_000_000 {
            (&round[..], 2)
        } else if table.seed >= 1_028_000_000 {
            (&parks[..], 2)
        } else if table.seed >= 1_027_000_000 {
            (&growth[..], 3)
        } else if table.seed >= 1_026_000_000 {
            (&wonders[..], 1)
        } else if table.seed >= 1_025_000_000 {
            (&together[..], 2)
        } else if table.seed >= 1_024_000_000 {
            (&passed[..], 4)
        } else if table.seed >= 1_023_000_000 {
            (&priced[..], 3)
        } else if table.seed >= 1_022_000_000 {
            (&late[..], 4)
        } else if table.seed >= 1_021_000_000 {
            (&alone[..], 2)
        } else {
            (&rules[..], dealt)
        };
        for pid in racers {
            for rule in &rules[..dealt] {
                if rng.below(2) == 0 {
                    world.players[pid].counters.insert(rule.to_string(), 1);
                }
            }
        }
        return;
    }
    let mut rules = vec!["exp_hub", "exp_last_chops", "exp_allied"];
    if table.seed >= 1_018_000_000 {
        rules = vec!["exp_setups", "exp_republic"];
    } else if table.seed >= 1_017_000_000 {
        rules = vec!["exp_republic"];
    } else if table.seed >= 1_015_000_000 {
        rules = vec!["exp_setups"];
    } else if table.seed >= 1_014_000_000 {
        rules = vec!["exp_hub"];
    }
    for (rule, pid) in rules.into_iter().zip(racers) {
        world.players[pid].counters.insert(rule.to_string(), 1);
    }
}

/// What one game is played on and by whom. All of it follows from the profile,
/// the game's index and its seed.
struct Table<'a> {
    profile: &'a Profile,
    genes: &'a [Gene],
    game: usize,
    seed: u64,
    genomes: &'a [Vec<bool>],
    /// A replay's change to one measured seat's target.
    change: Option<&'a replay::Target>,
    /// ⭐ THE MAJORS' RUNG, per game from the seed under a rotation. The
    /// barbarian seat keeps its own tournament rung, independent of the majors.
    difficulty: String,
    /// The lane each major of a contested field is pinned to.
    pinned: Vec<Option<VictoryTarget>>,
    /// The fixed opponent the rival chairs play.
    kind: &'static str,
    /// The chairs fight, make peace and arm as live RHAI does ([`RHAI_LIVE`]).
    rhai_live: bool,
    /// And hold its opinions of the measured seats ([`RHAI_MOODS`]).
    rhai_moods: bool,
    /// And take our cities as often as at the ten-player table ([`RHAI_SIEGES`]).
    rhai_sieges: bool,
}

impl<'a> Table<'a> {
    fn new(
        profile: &'a Profile,
        genes: &'a [Gene],
        game: usize,
        seed: u64,
        genomes: &'a [Vec<bool>],
        change: Option<&'a replay::Target>,
    ) -> Table<'a> {
        let rival_mod = profile.rival_mod.as_deref();
        Table {
            profile,
            genes,
            game,
            seed,
            genomes,
            change,
            difficulty: profile
                .difficulty_rotate
                .as_ref()
                .map_or(profile.difficulty.as_str(), |rotation| rotation.rung(seed))
                .to_string(),
            pinned: pinned_seats(profile.players, game, &profile.field),
            kind: batch_rival_mode_kind(profile.faithful, profile.oldguard, seed),
            rhai_live: rival_mod.is_some_and(fights_as_live_rhai),
            rhai_moods: rival_mod == Some(RHAI_MOODS),
            rhai_sieges: rival_mod == Some(RHAI_SIEGES),
        }
    }

    /// ⭐ THE RIVAL CHAIRS: `rival_chairs` majors play a fixed opponent of a
    /// kind drawn from the seed, in chairs that rotate with the game index.
    /// Major `index` is rival chair `offset`, or none when `None`.
    fn rival_chair(&self, index: usize) -> Option<usize> {
        let profile = self.profile;
        profile
            .rivals
            .then(|| rival_offset(profile.players, self.game, profile.rival_chairs, index))
            .flatten()
    }

    fn pinned_lane(&self, index: usize) -> Option<VictoryTarget> {
        self.pinned.get(index).copied().flatten()
    }

    fn seating(&self, world: &Game) -> Seating {
        let majors: Vec<usize> = (0..world.players.len())
            .filter(|&pid| world.players[pid].is_major())
            .collect();
        let with = |keep: &dyn Fn(usize) -> bool| -> Vec<usize> {
            let seats = majors.iter().enumerate();
            seats
                .filter(|(index, _)| keep(*index))
                .map(|(_, &pid)| pid)
                .collect()
        };
        let chairs = with(&|index| self.rival_chair(index).is_some());
        let measured =
            with(&|index| self.pinned_lane(index).is_none() && self.rival_chair(index).is_none());
        Seating {
            measured,
            chairs: chairs.into_iter().collect(),
            majors,
        }
    }

    /// ⭐ THE MASK IS PER GAME, FROM THE SEED: the lanes it closes of the
    /// batch-level set, score always on.
    fn closed_victories(&self) -> Vec<String> {
        let Some(mask) = &self.profile.victory_mask else {
            return Vec::new();
        };
        mask.closed(self.seed, self.profile.victories)
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    fn world(&self) -> Game {
        let (profile, seed) = (self.profile, self.seed);
        if profile.cpl {
            let mut world = tables::cpl_world(seed);
            world.native_competitions = profile.native_competitions;
            test_setup(&mut world);
            return world;
        }
        let victories = profile
            .victory_mask
            .as_ref()
            .map_or(profile.victories, |mask| {
                mask.apply(seed, profile.victories)
            });
        // ⭐ `--handicap rivals`: the majors are pids `0..players`, and every
        // one that is not a rival chair plays the rung without its handicap.
        // Set through the options, because the bonus start units are placed at
        // setup.
        let handicap_exempt: BTreeSet<usize> = if profile.handicap_rivals {
            (0..profile.players)
                .filter(|&index| self.rival_chair(index).is_none())
                .collect()
        } else {
            BTreeSet::new()
        };
        // ⭐ `--seat-cheat-level`: the measured seats stay exempt, so the
        // calibrated chairs still see them as the human side, and are dealt
        // their own place on the scale of cheating on top.
        let seat_cheat_levels: BTreeMap<usize, usize> = profile
            .seat_cheat_level
            .map(|level| handicap_exempt.iter().map(|&pid| (pid, level)).collect())
            .unwrap_or_default();
        // ⭐ `--rival-rung`: the rival chairs' yield bonus on its own rung,
        // resolved against this game's rung so a rotation keeps the gap on
        // every rung.
        let ai_yield_rung = profile.rival_rung.as_ref().map(|rung| {
            let rules = civvis::rules::Rules::shared();
            rung.resolve(&self.difficulty, &difficulty_ladder(&rules))
        });
        let mut world = Game::new_with(tournament_options(GameOptions {
            speed: profile.speed.id().to_string(),
            map_script: profile.map,
            randomize_civs: profile.randomize_civs,
            civs: seated_civs(profile, self.game, seed),
            victory_conditions: victories,
            difficulty: self.difficulty.clone(),
            handicap_exempt,
            seat_cheat_levels,
            ai_yield_rung,
            ai_space_project_cost_pct: profile.rival_victory_pace,
            ai_late_science_pct: profile.rival_late_science,
            ai_yield_curve: profile.rival_live_yields.then(|| {
                // Every rival mod so far is a form of RHAI v5.
                if profile.rival_mod.is_some() {
                    civvis::game::RivalYieldCurve::of_rhai().with_unlike_rivals(seed)
                } else {
                    Default::default()
                }
            }),
            ai_space_tech_floor: profile.rival_space_floor,
            ai_luxury_sale_pct: profile.rival_luxury_sales,
            ai_leaves_the_statue: rivals_leave_the_statue(profile.faithful, profile.oldguard),
            ai_statue_opens: profile.rival_statue.as_ref().and_then(|s| s.opens(seed)),
            ai_contests_diplomacy: profile.rival_contests_diplomacy,
            ai_theological_attack_pct: profile.rival_apostle_attacks,
            ..GameOptions::new(
                profile.players,
                profile.width,
                profile.height,
                seed,
                profile.turns,
                profile.city_states,
            )
        }));
        // ⚠ Set on the world rather than through `GameOptions`, which has no such
        // field. Every game holds its competitions; a profile may still ask for a
        // field without them, to compare with screens from before 2026-12-24.
        world.native_competitions = profile.native_competitions;
        // ⭐ The live host's World Congress join (`Game::congress_host_joiners`):
        // live, our seat's ballots are moved onto the side the rivals' cast votes
        // carry (`CivvisWcJoinCast`, `DvJoinCast`). See `host_joiners`.
        world.congress_host_joiners =
            host_joiners(profile.players, |index| self.rival_chair(index).is_some());
        // `--no-measured-pacts`: see `MEASURED_PACTS_OFF`.
        if MEASURED_PACTS_OFF.get().is_some() {
            world.seats_without_pacts = (0..profile.players)
                .filter(|&index| self.rival_chair(index).is_none())
                .collect();
        }
        // Test scaffolding: see `test_setup`. Nothing outside tests.
        test_setup(&mut world);
        // ⭐ `--rival-mod`: the chairs carry the mod's AI-only rules as runtime
        // player attachments, which the engine's consumers already sum.
        let by_handicap = profile.rival_mod.as_deref().map_or(&[][..], |name| {
            rival_mod_handicap_bundles(name, &self.difficulty)
        });
        for &bundle in self
            .rival_bundles()
            .unwrap_or(&[])
            .iter()
            .chain(by_handicap)
        {
            for index in (0..profile.players).filter(|&index| self.rival_chair(index).is_some()) {
                world
                    .attach_modifier_to_player(index, bundle)
                    .unwrap_or_else(|why| panic!("--rival-mod: {why}"));
            }
        }
        if self.rhai_live {
            // The measured seats are off the handicap, so the rung's bonus is the
            // chairs' alone.
            let rules = world.edit_rules();
            if let Some(rung) = rules.difficulties.get_mut(self.difficulty.as_str()) {
                rung.ai_combat_strength += RHAI_LIVE_EDGE;
                rung.ai_strength_not_the_rungs += RHAI_LIVE_EDGE;
            }
        }
        if profile.rival_no_era_boosts {
            without_era_boosts(&mut world, &self.difficulty);
        }
        world
    }

    fn rival_bundles(&self) -> Option<&'static [&'static str]> {
        self.profile
            .rival_mod
            .as_deref()
            .and_then(rival_mod_bundles)
    }

    /// The AI of major `index`. A measured seat's withheld host-only genes go
    /// to `host_only_off`.
    fn seat(&self, index: usize, host_only_off: &mut Vec<String>) -> AdvancedAi {
        if let Some(lane) = self.pinned_lane(index) {
            return field_seat(lane, &self.profile.field_genes);
        }
        if let Some(offset) = self.rival_chair(index) {
            return self.rival(index, offset);
        }
        let mut ai = seat_with_genome(self.genes, &self.genomes[index]);
        if let Some(tags) = SEAT_GENES.get() {
            give_genes(tags, &mut ai);
        }
        if let Some(&keep) = HOST_ONLY_KEEP.get() {
            *host_only_off = withhold_host_only(keep, self.seed, index, &mut ai);
        }
        if self.profile.seat_pace {
            ai.set_seat_city_pace();
        }
        let plan = self.target(index);
        if let Some(tags) = LANE_GENES.get().and_then(|lanes| lanes.get(plan.as_str())) {
            give_genes(tags, &mut ai);
        }
        plan.give(&mut ai);
        if let Some(&permille) = AUTO_ARMS_OFF.get() {
            ai.set_auto_arms_off(auto_arm_key(self.seed, index), permille);
        }
        if ASSIGNED_LANES_STAY.get().is_some() {
            ai.set_keeps_its_assignment();
        }
        ai
    }

    /// The fixed opponent in rival chair `offset`.
    fn rival(&self, index: usize, offset: usize) -> AdvancedAi {
        let (profile, genes, seed) = (self.profile, self.genes, self.seed);
        // ⭐ A faithful chair is built from the registry alone:
        // `genomes[index]` — the arm's draw — never reaches it.
        let mut ai = if self.rhai_live && profile.faithful {
            let genome = rhai_live_genome(genes);
            let mut rhai = rival_seat_on(genes, &genome, seed, offset, profile.rival_pace);
            rhai.set_rival_votes_as_rhai_five();
            // Frozen means the rules of every planning seat too, not only the
            // list: see `AdvancedAi::plays_planning_rules`.
            rhai.set_rival_rules_frozen();
            rhai
        } else if profile.faithful {
            faithful_rival_seat(genes, seed, offset, profile.rival_pace)
        } else {
            let lane_seed = rival_lane_seed(seed, offset);
            rival_seat(self.kind, lane_seed, genes, &self.genomes[index])
        };
        if let Some(lanes) = &profile.rival_lanes {
            lanes.assign(&mut ai, seed, offset);
        }
        if oldguard_settles_like_deity(self.kind, &self.difficulty) {
            ai.enable_rapid_city_expansion_2();
        }
        // A mod's purchase discounts only change what a chair buys if it tests
        // its reserve against the quoted price rather than the list price.
        if self.rival_bundles().is_some() {
            ai.enable_gold_unit_buys_read_the_host_quote();
        }
        ai
    }

    fn target(&self, index: usize) -> SeatPlan {
        let mix = &self.profile.target_mix;
        if self.change.is_none() && ONE_OF_EACH_LANE.get().is_some() {
            let measured =
                |seat: usize| self.rival_chair(seat).is_none() && self.pinned_lane(seat).is_none();
            if measured(index) {
                let rank = (0..index).filter(|&seat| measured(seat)).count();
                return lane_in_turn(self.seed, rank, mix);
            }
        }
        replay::target_for(self.seed, index, mix, self.change)
    }

    /// Play the game to its end and say what the rival chairs did in it.
    ///
    /// ⭐ `--rival-war-pace` / `--rival-walls`: the chairs roll the live
    /// declaration hazard ahead of their turns, inside `PacedSeat`.
    /// `--rival-host-tactics` / `--chair-tactics-census`: they play inside
    /// `HostTacticsSeat`, which reads their turns and, with the switch, governs
    /// their soldiers near a measured seat. Without these flags nothing is
    /// wrapped and the game is byte for byte what it was.
    fn run(
        &self,
        world: &mut Game,
        ais: &mut Vec<AdvancedAi>,
        seating: &Seating,
        readings: &mut Readings,
    ) -> RivalRecord {
        let profile = self.profile;
        let stop_at = profile.stop_at;
        let mut record = RivalRecord::new(world.players.len());
        let host =
            (profile.rival_host_tactics || profile.chair_tactics_census).then(|| HostTactics {
                seed: self.seed,
                victims: seating.measured.clone(),
                gate: profile.rival_host_tactics,
                rates: if self.rhai_sieges {
                    RHAI_SIEGE_RATES
                } else if self.rhai_live {
                    RHAI_RATES
                } else {
                    FIRAXIS_RATES
                },
            });
        if profile.cpl {
            tables::run_cpl(world, ais, |game: &Game| readings.note(game));
            return record;
        }
        let seats = std::mem::take(ais);
        *ais = if profile.rival_war_pace.is_some() || profile.rival_walls.is_some() {
            let paced: Vec<rival_war_pace::PacedSeat> = seats
                .into_iter()
                .enumerate()
                .map(|(pid, ai)| {
                    let pace = seating.chairs.contains(&pid).then(|| self.pace(seating));
                    rival_war_pace::PacedSeat::new(ai, pace)
                })
                .collect();
            let paced = run_seats(world, paced, host, seating, readings, &mut record, stop_at);
            for seat in &paced {
                record.absorb(seat);
            }
            paced.into_iter().map(|seat| seat.ai).collect()
        } else if let (Some(planners), None) = (profile.simultaneous, &host) {
            let mut seats = seats;
            civvis::simultaneous::run_simultaneous_observed(
                world,
                &mut seats,
                planners,
                |game: &Game| readings.note(game),
            );
            seats
        } else {
            run_seats(world, seats, host, seating, readings, &mut record, stop_at)
        };
        record
    }

    fn pace(&self, seating: &Seating) -> rival_war_pace::Pace {
        let deity = self.difficulty == "deity";
        rival_war_pace::Pace {
            pct: self.profile.rival_war_pace.unwrap_or(0),
            walls_pct: self.profile.rival_walls,
            seed: self.seed,
            targets: seating.measured.clone(),
            // The Deity opening rush (see `rival_war_pace`).
            opening: deity,
            // An oldguard chair declares for itself after it.
            own_wars: self.profile.oldguard && deity,
            live_army: self.rhai_live,
            moods: self.rhai_moods,
            peace_rate: self.profile.rival_peace_rate,
        }
    }

    /// Only a random rival has a genome in header order.
    fn genome_on_the_row(&self, index: usize) -> String {
        if self.rival_chair(index).is_some() && self.kind != "random" {
            return String::new();
        }
        genome_string(&self.genomes[index])
    }

    /// Say on the row whether the seat was measured, and what it played for.
    fn write_role(&self, row: &mut Row, index: usize) {
        let Some(offset) = self.rival_chair(index) else {
            row.player_target = self.target(index).as_str().to_string();
            if self.profile.rivals {
                row.rival_mix = "measured".to_string();
            }
            return;
        };
        // ⭐ NOT a measured seat: `kind` is what every estimator filters on, so
        // the fixed opponent prices no gene.
        row.kind = "rival".to_string();
        row.rival_mix = self.kind.to_string();
        if let Some(lanes) = &self.profile.rival_lanes {
            row.rival_target = lanes.name(self.seed, offset).to_string();
        } else if self.kind == "firaxis-mix" {
            row.rival_target = firaxis_mix_target(rival_lane_seed(self.seed, offset))
                .as_str()
                .to_string();
        } else if self.kind == FAITHFUL_KIND {
            row.rival_target = faithful_lane_name(self.seed, offset).to_string();
        }
    }
}

/// Play `world` with `seats`, the rival chairs among them inside
/// `HostTacticsSeat` when `host` is given, to its end or to the start of turn
/// `stop_at`.
fn run_seats<A: Ai>(
    world: &mut Game,
    mut seats: Vec<A>,
    host: Option<HostTactics>,
    seating: &Seating,
    readings: &mut Readings,
    record: &mut RivalRecord,
    stop_at: Option<u32>,
) -> Vec<A> {
    let Some(host) = host else {
        run_game_until(world, &mut seats, stop_at, |game: &Game| {
            readings.note(game)
        });
        return seats;
    };
    let mut wrapped: Vec<HostTacticsSeat<A>> = seats
        .into_iter()
        .enumerate()
        .map(|(pid, seat)| {
            let host = seating.chairs.contains(&pid).then(|| host.clone());
            HostTacticsSeat::new(seat, host)
        })
        .collect();
    run_game_until(world, &mut wrapped, stop_at, |game: &Game| {
        readings.note(game)
    });
    let tactics = record.tactics.get_or_insert_default();
    for seat in &wrapped {
        tactics.absorb(&seat.census);
    }
    wrapped.into_iter().map(|seat| seat.inner).collect()
}

/// What the rival chairs did in a game, by the measured seat they did it to.
struct RivalRecord {
    /// How they fought, when their turns were read.
    tactics: Option<TacticsCensus>,
    /// The turns they declared war on each seat.
    war_turns: Vec<Vec<u32>>,
    /// The turns they were at peace with each seat, and friends of it.
    friends: Vec<Vec<[u32; 2]>>,
}

impl RivalRecord {
    fn new(players: usize) -> RivalRecord {
        RivalRecord {
            tactics: None,
            war_turns: vec![Vec::new(); players],
            friends: vec![Vec::new(); players],
        }
    }

    fn absorb(&mut self, seat: &rival_war_pace::PacedSeat) {
        for &(turn, _, target) in &seat.declared {
            self.war_turns[target].push(turn);
        }
        for (&target, bands) in &seat.bond_census {
            let census = &mut self.friends[target];
            census.resize(bands.len(), [0; 2]);
            for (cell, band) in census.iter_mut().zip(bands) {
                cell[0] += band[0];
                cell[1] += band[1];
            }
        }
    }

    fn write_onto(&mut self, row: &mut Row, seat: usize) {
        row.rival_war_turns = std::mem::take(&mut self.war_turns[seat]);
        row.rival_friend_census = std::mem::take(&mut self.friends[seat]);
    }

    fn tactics_report(&self) -> BTreeMap<String, [f64; 2]> {
        self.tactics
            .as_ref()
            .map(TacticsCensus::report)
            .unwrap_or_default()
    }
}

/// What the seat's AI says of its own game.
fn write_plans(row: &mut Row, ai: &mut AdvancedAi, world: &Game, seat: usize) {
    row.victory_portfolio = Some(ai.victory_portfolio_report());
    // The deaths since the seat's last turn are counted first: the game is
    // over, so nothing it decides can follow.
    ai.settle_last_orders(world, seat);
    let census = ai.strategy_census();
    row.last_orders = census.last_orders.map();
    row.claim_crossings = census.claims.map();
    row.unit_turns = Some(census.claims.unit_turns);
    row.unordered_unit_turns = Some(census.claims.unordered_unit_turns);
}

/// What the seat holds when the game is over.
fn write_final_board(row: &mut Row, world: &Game, seat: usize) {
    let sum = |count: &dyn Fn(&civvis::game::City) -> usize| -> Option<usize> {
        let held = world.cities.values().filter(|city| city.owner == seat);
        Some(held.map(count).sum())
    };
    row.districts = sum(&|city| city.districts.len());
    row.specialty_districts = sum(&|city| world.city_specialty_district_count(city));
    row.buildings = sum(&|city| city.buildings.len());
    let (lost, taken) = cities_lost_and_taken(world, seat);
    row.cities_lost = Some(lost);
    row.cities_taken = Some(taken);
    row.loyalty_revolts = Some(counter(world, seat, "loyalty_revolts"));
    row.capital_held = Some(
        world
            .cities
            .values()
            .any(|city| city.is_capital && city.original_owner == seat && city.owner == seat),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Run `play` on a thread with the stack a game needs; a test's own has
    /// less.
    fn with_a_games_stack(play: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(play)
            .expect("a thread")
            .join()
            .expect("the game");
    }

    /// `fair_deal` allows for no land at all when a row comes without it, and
    /// says nothing: two turns of a small game show that each row has its own.
    #[test]
    fn every_row_carries_the_land_its_seat_started_on() {
        let play = || {
            let profile = Profile {
                players: 4,
                width: 44,
                height: 26,
                city_states: 2,
                turns: 2,
                ..Profile::screen()
            };
            let genes = gene_table();
            let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
            let genomes = vec![genome; profile.players];
            let opening: Rc<RefCell<Vec<Vec<f64>>>> = Rc::default();
            let seen = Rc::clone(&opening);
            GAME_SETUP.with(|setup| {
                *setup.borrow_mut() = Some(Box::new(move |game: &mut Game| {
                    *seen.borrow_mut() = starting_land::of(game);
                }));
            });
            let rows = play_game(&profile, &genes, 0, 26_122_400, &genomes);
            GAME_SETUP.with(|setup| *setup.borrow_mut() = None);
            assert_eq!(rows.len(), profile.players);
            for row in &rows {
                assert_eq!(row.starting_land.len(), starting_land::FACTS);
                assert_eq!(row.starting_land, opening.borrow()[row.seat]);
            }
        };
        with_a_games_stack(play);
    }

    /// `--stop-at` ends the watching, not the plans: a game left at turn 10
    /// has the board a longer one had there, and no winner.
    #[test]
    fn a_game_left_early_was_played_as_a_whole_one() {
        with_a_games_stack(|| {
            let genes = gene_table();
            let genome: Vec<bool> = genes.iter().map(|gene| gene.default_on).collect();
            let play = |stop_at| {
                let profile = Profile {
                    players: 4,
                    width: 44,
                    height: 26,
                    city_states: 2,
                    turns: 12,
                    trace: true,
                    stop_at,
                    ..Profile::screen()
                };
                let genomes = vec![genome.clone(); profile.players];
                play_game(&profile, &genes, 0, 26_122_400, &genomes)
            };
            let (whole, left) = (play(None), play(Some(10)));
            assert!(whole.iter().any(|row| row.win), "Score ends the whole one");
            for rows in [&whole, &left] {
                let finish: Vec<f64> = rows.iter().map(|row| row.finish.unwrap()).collect();
                let pairs = finish.iter().sum::<f64>();
                assert!((pairs - 2.0).abs() < 0.01, "half of all pairs: {finish:?}");
                assert!(rows.iter().all(|row| !row.win || row.finish == Some(1.0)));
            }
            for (whole, left) in whole.iter().zip(&left) {
                assert_eq!(left.turn, 10);
                assert!(!left.win && left.victory.is_empty());
                assert_eq!(left.trace.len(), 1);
                assert_eq!(left.trace, whole.trace);
            }
        });
    }

    /// ⭐ FROZEN MEANS THE PLANNING SEATS' RULES TOO. A `rhai-5-live` chair
    /// plays its frozen list and no rule switched on for every
    /// victory-planning seat; the measured seat, and a chair that follows our
    /// defaults by design, play them.
    #[test]
    fn a_rhai_live_chair_takes_no_rule_from_victory_planning() {
        let genes = gene_table();
        let chair_of = |rival_mod: Option<&str>| {
            let profile = Profile {
                rival_mod: rival_mod.map(str::to_string),
                ..Profile::deity_field()
            };
            let table = Table::new(&profile, &genes, 0, 7, &[], None);
            let index = (0..profile.players)
                .find(|&index| table.rival_chair(index).is_some())
                .expect("a rival chair");
            table.seat(index, &mut Vec::new())
        };
        assert!(!chair_of(Some(RHAI_LIVE)).plays_planning_rules());
        assert!(!chair_of(Some(RHAI_MOODS)).plays_planning_rules());
        assert!(!chair_of(Some(RHAI_SIEGES)).plays_planning_rules());
        assert!(chair_of(None).plays_planning_rules());
        assert!(seat_with_genome(&genes, &faithful_genome(&genes)).plays_planning_rules());
    }

    /// `--seat-cheat-level` pays the measured seat what a Deity rival is paid
    /// and leaves it exempt, so the calibrated chairs still meet a human side.
    #[test]
    fn a_seat_cheat_level_pays_the_measured_seat_and_nobody_else() {
        let world = |level| {
            let profile = Profile {
                seat_cheat_level: level,
                ..Profile::deity_field()
            };
            let table = Table::new(&profile, &[], 0, 7, &[], None);
            let world = table.world();
            let seating = table.seating(&world);
            (seating.measured[0], seating.chairs, world)
        };
        let units = |world: &Game, pid: usize| {
            let owned = world.units.values().filter(|unit| unit.owner == pid);
            owned.count()
        };
        let (seat, chairs, plain) = world(None);
        let (same, _, paid) = world(Some(4));
        let chair = *chairs.first().expect("a rival chair");
        assert_eq!(seat, same);
        assert!(plain.is_handicap_exempt(seat) && paid.is_handicap_exempt(seat));
        assert_eq!(plain.handicap_yield_pct(seat).science, 0.0);
        assert_eq!(
            paid.handicap_yield_pct(seat).science,
            paid.handicap_yield_pct(chair).science
        );
        assert!(paid.handicap_yield_pct(seat).science > 0.0);
        assert!(units(&paid, seat) > units(&plain, seat));
        assert_eq!(units(&paid, chair), units(&plain, chair));
    }
}
