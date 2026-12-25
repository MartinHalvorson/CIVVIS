//! Temporary forensic X-ray for `deity-no-diplo-religion` (`--target-mix science`).
//! Delete before committing!

use civvis::ai::{run_game_observed, AdvancedAi, VictoryTarget, GENES};
use civvis::game::{Game, GameOptions, RivalYieldCurve, VictoryConditions};
use civvis::host_tactics::{HostTactics, HostTacticsSeat, FIRAXIS_RATES};
use civvis::name::Name;
use civvis::rival_war_pace::{Pace, PacedSeat};
use civvis::setup::MapScript;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

const KEY_CIVICS: &[&str] = &[
    "political_philosophy",
    "drama_poetry",
    "feudalism",
    "civil_service",
    "divine_right",
    "exploration",
    "humanism",
    "diplomatic_service",
    "the_enlightenment",
    "opera_ballet",
    "natural_history",
    "nationalism",
    "urbanization",
    "ideology",
    "class_struggle",
    "cold_war",
    "space_race",
];

#[derive(Default, Clone)]
struct GameXray {
    seed: u64,
    seat: usize,
    my_civ: String,
    victory: String,
    winner: Option<usize>,
    winner_civ: String,
    win: bool,
    alive: bool,
    end_turn: u32,
    // Turn-by-turn trackers for turns >= 80
    turns_80_plus: u32,
    ob_to_culture_leader_turns: u32,
    ally_with_culture_leader_turns: u32,
    our_route_to_culture_leader_turns: u32,
    leader_route_to_us_turns: u32,
    war_with_culture_leader_turns: u32,
    same_gov_as_leader_turns: u32,
    diff_t3_gov_turns: u32,
    // Music censorship & Rock bands
    rival_rock_band_unit_turns: u32,
    rival_targeted_tourism_total_end: f64,
    rival_targeted_tourism_on_us_end: f64,
    winner_targeted_tourism_total_end: f64,
    winner_targeted_tourism_on_us_end: f64,
    winner_passive_pressure_total_end: f64,
    winner_passive_pressure_on_us_end: f64,
    winner_visiting_from_us_end: i64,
    winner_visiting_total_end: i64,
    my_domestic_end: i64,
    max_other_domestic_end: i64,
    winner_great_works_end: usize,
    my_great_works_end: usize,
    my_music_censorship_turns: u32,
    my_counter_culture_turns: u32,
    // Envoys & Cultural CS
    cultural_cs_on_map: usize,
    cultural_cs_met_125: usize,
    cultural_cs_met_150: usize,
    cultural_cs_envoys_125: i64,
    cultural_cs_envoys_150: i64,
    cultural_cs_tiers_150: [usize; 3], // 1+, 3+, 6+
    cultural_cs_suz_150: usize,
    free_envoys_125: i64,
    free_envoys_150: i64,
    total_envoys_placed_150: i64,
    sci_cs_envoys_150: i64,
    // Culture infra & yields
    cult_100: f64,
    cult_125: f64,
    cult_150: f64,
    cult_175: f64,
    sci_150: f64,
    sci_175: f64,
    theaters_125: usize,
    theaters_150: usize,
    amphs_150: usize,
    museums_150: usize,
    broadcasts_175: usize,
    monuments_125: usize,
    cities_125: usize,
    cities_150: usize,
    // Spies
    my_spies_150: usize,
    spy_heist_turns: u32,
    spy_on_culture_leader_turns: u32,
    spy_missions_seen: BTreeMap<String, u32>,
    // Civics & inspirations
    civic_turn: BTreeMap<String, u32>,
    civic_was_inspired: BTreeMap<String, bool>,
    civic_boost_after_adopt: BTreeMap<String, u32>,
    gov_125: String,
    gov_150: String,
    gov_end: String,
    winner_gov_end: String,
    winner_tourism_150: f64,
    winner_tourism_end: f64,
    live_tourism_factor_150: f64,
    winner_culture_end: f64,
    my_culture_end: f64,
}

fn load_tags(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path).expect("read genome");
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .flat_map(|l| l.split(',').map(str::trim))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn make_seat_from_tags(tags: &[String]) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs_universe();
    let set: BTreeSet<&str> = tags.iter().map(String::as_str).collect();
    for g in GENES {
        if !g.screenable() {
            continue;
        }
        if set.contains(g.tag) {
            (g.enable)(&mut ai);
        } else {
            (g.disable)(&mut ai);
        }
    }
    ai.retarget(VictoryTarget::Science);
    ai
}

fn make_rival(seed: u64, offset: usize) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs_universe();
    ai.apply_gene_ledger();
    ai.retarget(VictoryTarget::Science);
    ai.set_rival_leaves_the_statue();
    ai.set_rival_votes_host_world_leader(seed);
    ai.set_rival_races_for_the_prophet(seed, offset);
    ai.set_rival_knows_the_drawn_tree();
    ai.set_rival_leaves_fertility_rites();
    ai.set_rival_scouts();
    ai.set_rival_city_pace(if offset == 0 { 2 } else { 0 });
    ai
}

fn run_one(game_idx: usize, seed: u64, measured_tags: &[String]) -> GameXray {
    let players = 6usize;
    // Match gene_screen: rival_index = game % players, 5 rival chairs -> measured seat is (game + 5) % 6
    let measured_seat = (game_idx + 5) % players;
    let chairs: BTreeSet<usize> = (0..players).filter(|&p| p != measured_seat).collect();

    let mut options = GameOptions::new(players, 74, 46, seed, 250, 9);
    options.speed = "online".to_string();
    options.map_script = MapScript::Continents;
    options.randomize_civs = true;
    options.difficulty = "deity".to_string();
    options.barbarian_difficulty = "deity".to_string();
    options.handicap_exempt = BTreeSet::from([measured_seat]);
    options.ai_yield_rung = Some("emperor".to_string()); // deity - 2
    options.ai_space_project_cost_pct = Some(700);
    options.ai_yield_curve = Some(RivalYieldCurve::default());
    options.ai_space_tech_floor = Some(57);
    options.ai_leaves_the_statue = true;
    options.victory_conditions = VictoryConditions {
        domination: true,
        science: true,
        culture: true,
        religious: false,
        diplomatic: false,
        score: true,
    };
    let mut world = Game::new_with(options);
    world.native_competitions = true;
    world.congress_host_joiners = BTreeSet::from([measured_seat]);

    let mut seats: Vec<PacedSeat> = (0..world.players.len())
        .map(|pid| {
            let mut ai = if pid == measured_seat {
                make_seat_from_tags(measured_tags)
            } else if chairs.contains(&pid) {
                let offset = (pid + players - (game_idx % players)) % players;
                make_rival(seed, offset)
            } else {
                AdvancedAi::new()
            };
            if pid < players {
                ai.enable_tournament_ballots();
            }
            let pace = chairs.contains(&pid).then(|| Pace {
                pct: 100,
                walls_pct: None,
                seed,
                targets: vec![measured_seat],
                opening: true,
                own_wars: false,
                live_army: false,
                moods: false,
                peace_rate: None,
            });
            PacedSeat::new(ai, pace)
        })
        .collect();

    let host = HostTactics {
        seed,
        victims: vec![measured_seat],
        gate: true,
        rates: FIRAXIS_RATES,
    };
    let mut wrapped: Vec<HostTacticsSeat<PacedSeat>> = seats
        .drain(..)
        .enumerate()
        .map(|(pid, seat)| HostTacticsSeat::new(seat, chairs.contains(&pid).then(|| host.clone())))
        .collect();

    let mut xr = GameXray {
        seed,
        seat: measured_seat,
        my_civ: world.players[measured_seat].civ.clone(),
        ..Default::default()
    };
    xr.cultural_cs_on_map = world
        .players
        .iter()
        .filter(|p| p.is_city_state() && world.cs_type(&p.civ) == "cultural")
        .count();

    let mut last_civics: BTreeSet<Name> = BTreeSet::new();
    let mut last_boosted: BTreeSet<Name> = BTreeSet::new();

    run_game_observed(&mut world, &mut wrapped, |g: &Game| {
        let me = &g.players[measured_seat];
        if !me.alive {
            return;
        }
        // Track civic completion & whether it was inspired before/on adoption
        let has_bldg = |g: &Game, cid: u32, fam: &str| {
            g.cities[&cid].buildings.iter().any(|b| {
                b.as_str() == fam
                    || g.rules
                        .buildings
                        .get(b)
                        .is_some_and(|s| s.replaces.as_deref() == Some(fam))
            })
        };
        for &c in KEY_CIVICS {
            let cn = Name::new(c);
            if me.civics.contains(&cn) && !last_civics.contains(&cn) {
                xr.civic_turn.insert(c.to_string(), g.turn);
                let inspired = me.boosted_civics.contains(&cn) || last_boosted.contains(&cn);
                xr.civic_was_inspired.insert(c.to_string(), inspired);
            }
        }
        last_civics = me.civics.clone();
        last_boosted = me.boosted_civics.clone();

        // Find current rival culture leader (highest foreign_tourists, tie-break tourism_per_turn)
        let culture_leader = (0..players)
            .filter(|&p| p != measured_seat && g.players[p].alive)
            .max_by(|&a, &b| {
                g.foreign_tourists(a)
                    .cmp(&g.foreign_tourists(b))
                    .then_with(|| {
                        g.tourism_per_turn(a)
                            .total_cmp(&g.tourism_per_turn(b))
                    })
            });

        if g.turn >= 80 {
            xr.turns_80_plus += 1;
            if me.policies.contains(&Name::new("music_censorship")) {
                xr.my_music_censorship_turns += 1;
            }
            if me.policies.contains(&Name::new("future_counter_culture")) {
                xr.my_counter_culture_turns += 1;
            }
            let rival_bands = g
                .units
                .values()
                .filter(|u| u.owner != measured_seat && u.kind == "rock_band")
                .count();
            if rival_bands > 0 {
                xr.rival_rock_band_unit_turns += rival_bands as u32;
            }
            if let Some(leader) = culture_leader {
                if g.has_open_borders(leader, measured_seat) {
                    xr.ob_to_culture_leader_turns += 1;
                }
                if g.are_allied(leader, measured_seat) {
                    xr.ally_with_culture_leader_turns += 1;
                }
                if g.is_at_war(leader, measured_seat) {
                    xr.war_with_culture_leader_turns += 1;
                }
                let our_route = g.routes.iter().any(|r| {
                    r.owner == measured_seat
                        && r.ends > g.turn
                        && g.cities.get(&r.dest).is_some_and(|c| c.owner == leader)
                });
                if our_route {
                    xr.our_route_to_culture_leader_turns += 1;
                }
                let their_route = g.routes.iter().any(|r| {
                    r.owner == leader
                        && r.ends > g.turn
                        && g.cities
                            .get(&r.dest)
                            .is_some_and(|c| c.owner == measured_seat)
                });
                if their_route {
                    xr.leader_route_to_us_turns += 1;
                }
                if me.government == g.players[leader].government && me.government.is_some() {
                    xr.same_gov_as_leader_turns += 1;
                }
                let is_t3 = |gov: Option<&str>| {
                    matches!(
                        gov,
                        Some(
                            "communism"
                                | "democracy"
                                | "fascism"
                                | "corporate_libertarianism"
                                | "digital_democracy"
                                | "synthetic_technocracy"
                        )
                    )
                };
                if me.government != g.players[leader].government
                    && is_t3(me.government.as_deref())
                    && is_t3(g.players[leader].government.as_deref())
                {
                    xr.diff_t3_gov_turns += 1;
                }
                for spy in g.spies.values().filter(|s| s.owner == measured_seat && s.captured_by.is_none()) {
                    if let Some(cid) = spy.city {
                        if g.cities.get(&cid).is_some_and(|c| c.owner == leader) {
                            xr.spy_on_culture_leader_turns += 1;
                        }
                    }
                    if let Some(m) = &spy.mission {
                        *xr.spy_missions_seen.entry(m.kind.to_string()).or_default() += 1;
                        if m.kind == "great_work_heist" {
                            xr.spy_heist_turns += 1;
                        }
                    }
                }
            }
        }

        let empire_yields = || {
            let mut y = g.player_yield_extras(measured_seat);
            for cid in g.player_city_ids(measured_seat) {
                y.add(g.city_yields(cid));
            }
            y
        };
        if g.turn == 100 {
            xr.cult_100 = empire_yields().culture;
        }
        if g.turn == 125 {
            xr.cult_125 = empire_yields().culture;
            xr.gov_125 = me.government.clone().unwrap_or_default();
            let cids = g.player_city_ids(measured_seat);
            xr.cities_125 = cids.len();
            xr.monuments_125 = cids
                .iter()
                .filter(|cid| has_bldg(g, **cid, "monument"))
                .count();
            xr.theaters_125 = cids
                .iter()
                .filter(|cid| g.city_has_district_family(&g.cities[cid], Name::new("theater_square")))
                .count();
            xr.free_envoys_125 = me.envoys_free;
            for p in &g.players {
                if p.alive && p.is_city_state() && g.has_met(measured_seat, p.id) {
                    if g.cs_type(&p.civ) == "cultural" {
                        xr.cultural_cs_met_125 += 1;
                        xr.cultural_cs_envoys_125 += g.envoys_at(measured_seat, p.id);
                    }
                }
            }
        }
        if g.turn == 150 {
            let y = empire_yields();
            xr.cult_150 = y.culture;
            xr.sci_150 = y.science;
            xr.gov_150 = me.government.clone().unwrap_or_default();
            let cids = g.player_city_ids(measured_seat);
            xr.cities_150 = cids.len();
            xr.theaters_150 = cids
                .iter()
                .filter(|cid| g.city_has_district_family(&g.cities[cid], Name::new("theater_square")))
                .count();
            xr.amphs_150 = cids
                .iter()
                .filter(|cid| has_bldg(g, **cid, "amphitheater"))
                .count();
            xr.museums_150 = cids
                .iter()
                .filter(|cid| has_bldg(g, **cid, "art_museum") || has_bldg(g, **cid, "archaeological_museum"))
                .count();
            xr.free_envoys_150 = me.envoys_free;
            xr.my_spies_150 = g.spies.values().filter(|s| s.owner == measured_seat).count();
            if let Some(curve) = g.ai_yield_curve {
                xr.live_tourism_factor_150 = curve.tourism;
            }
            for p in &g.players {
                if p.alive && p.is_city_state() && g.has_met(measured_seat, p.id) {
                    let e = g.envoys_at(measured_seat, p.id);
                    xr.total_envoys_placed_150 += e;
                    let kind = g.cs_type(&p.civ);
                    if kind == "scientific" {
                        xr.sci_cs_envoys_150 += e;
                    }
                    if kind == "cultural" {
                        xr.cultural_cs_met_150 += 1;
                        xr.cultural_cs_envoys_150 += e;
                        if e >= 1 {
                            xr.cultural_cs_tiers_150[0] += 1;
                        }
                        if e >= 3 {
                            xr.cultural_cs_tiers_150[1] += 1;
                        }
                        if e >= 6 {
                            xr.cultural_cs_tiers_150[2] += 1;
                        }
                        if g.suzerain_of(p.id) == Some(measured_seat) {
                            xr.cultural_cs_suz_150 += 1;
                        }
                    }
                }
            }
            if let Some(leader) = culture_leader {
                xr.winner_tourism_150 = g.tourism_per_turn(leader);
            }
        }
        if g.turn == 175 {
            let y = empire_yields();
            xr.cult_175 = y.culture;
            xr.sci_175 = y.science;
            let cids = g.player_city_ids(measured_seat);
            xr.broadcasts_175 = cids
                .iter()
                .filter(|cid| has_bldg(g, **cid, "broadcast_center"))
                .count();
        }
    });

    xr.end_turn = world.turn;
    xr.winner = world.winner;
    xr.victory = world.victory_type.clone().unwrap_or_else(|| "none".to_string());
    xr.win = world.winner == Some(measured_seat);
    xr.alive = world.players[measured_seat].alive;
    xr.my_domestic_end = world.domestic_tourists(measured_seat);
    xr.gov_end = world.players[measured_seat].government.clone().unwrap_or_default();
    xr.my_great_works_end = world.players[measured_seat].great_work_pieces.len();
    xr.my_culture_end = world.player_yield_extras(measured_seat).culture
        + world
            .player_city_ids(measured_seat)
            .iter()
            .map(|cid| world.city_yields(*cid).culture)
            .sum::<f64>();
    for p in 0..players {
        if p == measured_seat {
            continue;
        }
        xr.rival_targeted_tourism_total_end +=
            world.players[p].targeted_tourism.values().copied().sum::<f64>();
        xr.rival_targeted_tourism_on_us_end += world.players[p]
            .targeted_tourism
            .get(&measured_seat)
            .copied()
            .unwrap_or(0.0);
    }
    if let Some(w) = world.winner {
        xr.winner_civ = world.players[w].civ.clone();
        xr.winner_gov_end = world.players[w].government.clone().unwrap_or_default();
        xr.winner_tourism_end = world.tourism_per_turn(w);
        xr.winner_great_works_end = world.players[w].great_work_pieces.len();
        xr.winner_visiting_total_end = world.foreign_tourists(w);
        xr.winner_culture_end = world.player_yield_extras(w).culture
            + world
                .player_city_ids(w)
                .iter()
                .map(|cid| world.city_yields(*cid).culture)
                .sum::<f64>();
        xr.max_other_domestic_end = (0..players)
            .filter(|&p| p != w && p != measured_seat && world.players[p].alive)
            .map(|p| world.domestic_tourists(p))
            .max()
            .unwrap_or(0);
        let divisor = (players as f64) * 200.0;
        let press_us = world.tourism_pressure_against(w, measured_seat);
        xr.winner_visiting_from_us_end = (press_us / divisor).floor() as i64;
        xr.winner_targeted_tourism_total_end =
            world.players[w].targeted_tourism.values().copied().sum::<f64>();
        xr.winner_targeted_tourism_on_us_end = world.players[w]
            .targeted_tourism
            .get(&measured_seat)
            .copied()
            .unwrap_or(0.0);
        xr.winner_passive_pressure_total_end =
            world.players[w].tourism_pressure.values().copied().sum::<f64>();
        xr.winner_passive_pressure_on_us_end = press_us;
    }
    xr
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let genome_path = args.get(1).expect("usage: culture_xray <genome_file> [games] [start_seed]");
    let games: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(32);
    let start_seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(92_001_000);
    let jobs: usize = 4;

    let tags = Arc::new(load_tags(genome_path));
    let results = Arc::new(Mutex::new(Vec::<GameXray>::new()));
    let next = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    let mut handles = Vec::new();
    for _ in 0..jobs {
        let tags = Arc::clone(&tags);
        let results = Arc::clone(&results);
        let next = Arc::clone(&next);
        handles.push(std::thread::spawn(move || loop {
            let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if idx >= games {
                break;
            }
            let xr = run_one(idx, start_seed + idx as u64, &tags);
            results.lock().unwrap().push(xr);
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let mut rows = results.lock().unwrap().clone();
    rows.sort_by_key(|r| r.seed);

    let print_group = |label: &str, grp: &[&GameXray]| {
        if grp.is_empty() {
            return;
        }
        let n = grp.len() as f64;
        let mean = |f: fn(&GameXray) -> f64| grp.iter().map(|r| f(r)).sum::<f64>() / n;
        let mut ends: Vec<u32> = grp.iter().map(|r| r.end_turn).collect();
        ends.sort_unstable();
        let med_end = ends[ends.len() / 2];
        println!("\n==================== {label} (n={}, med_end=t{med_end}) ====================", grp.len());
        println!(
            "  Culture/t: t100={:.1} t125={:.1} t150={:.1} t175={:.1} end={:.1} | Sci: t150={:.1} t175={:.1}",
            mean(|r| r.cult_100), mean(|r| r.cult_125), mean(|r| r.cult_150), mean(|r| r.cult_175),
            mean(|r| r.my_culture_end), mean(|r| r.sci_150), mean(|r| r.sci_175)
        );
        println!(
            "  End tourists: myDom={:.1} maxOtherDom={:.1} | winVisTotal={:.1} winVisFromUs={:.1} ({:.1}% of winVis)",
            mean(|r| r.my_domestic_end as f64),
            mean(|r| r.max_other_domestic_end as f64),
            mean(|r| r.winner_visiting_total_end as f64),
            mean(|r| r.winner_visiting_from_us_end as f64),
            100.0 * mean(|r| r.winner_visiting_from_us_end as f64) / mean(|r| r.winner_visiting_total_end as f64).max(1.0)
        );
        println!(
            "  Tourism burst vs passive (winner end): passivePress={:.0} (onUs={:.0}) | rockBandTargeted={:.0} (onUs={:.0}) | rivalBandUnitTurns={:.1} | liveTouFactor150={:.2}x",
            mean(|r| r.winner_passive_pressure_total_end),
            mean(|r| r.winner_passive_pressure_on_us_end),
            mean(|r| r.winner_targeted_tourism_total_end),
            mean(|r| r.winner_targeted_tourism_on_us_end),
            mean(|r| r.rival_rock_band_unit_turns as f64),
            mean(|r| r.live_tourism_factor_150),
        );
        println!(
            "  Tourism hygiene (turns >=80, avg {:.1}t): OB_to_leader={:.1}t ({:.1}%) | Ally={:.1}t | OurRoute={:.1}t | LeaderRouteToUs={:.1}t | War={:.1}t | SameGov={:.1}t | DiffT3Gov={:.1}t",
            mean(|r| r.turns_80_plus as f64),
            mean(|r| r.ob_to_culture_leader_turns as f64),
            100.0 * mean(|r| r.ob_to_culture_leader_turns as f64) / mean(|r| r.turns_80_plus as f64).max(1.0),
            mean(|r| r.ally_with_culture_leader_turns as f64),
            mean(|r| r.our_route_to_culture_leader_turns as f64),
            mean(|r| r.leader_route_to_us_turns as f64),
            mean(|r| r.war_with_culture_leader_turns as f64),
            mean(|r| r.same_gov_as_leader_turns as f64),
            mean(|r| r.diff_t3_gov_turns as f64),
        );
        println!(
            "  Policies (t80+): music_censorship={:.1}t | future_counter_culture={:.1}t",
            mean(|r| r.my_music_censorship_turns as f64),
            mean(|r| r.my_counter_culture_turns as f64),
        );
        println!(
            "  Infra: cities125={:.1} mon125={:.1} th125={:.1} | cities150={:.1} th150={:.1} amph150={:.1} mus150={:.1} bc175={:.1}",
            mean(|r| r.cities_125 as f64), mean(|r| r.monuments_125 as f64), mean(|r| r.theaters_125 as f64),
            mean(|r| r.cities_150 as f64), mean(|r| r.theaters_150 as f64), mean(|r| r.amphs_150 as f64),
            mean(|r| r.museums_150 as f64), mean(|r| r.broadcasts_175 as f64),
        );
        println!(
            "  Cultural CS: onMap={:.2} met125={:.2} env125={:.2} free125={:.2} | met150={:.2} env150={:.2} (t1={:.2} t3={:.2} t6={:.2} suz={:.2}) free150={:.2} sciCSenv150={:.2} totPlaced150={:.2}",
            mean(|r| r.cultural_cs_on_map as f64),
            mean(|r| r.cultural_cs_met_125 as f64), mean(|r| r.cultural_cs_envoys_125 as f64), mean(|r| r.free_envoys_125 as f64),
            mean(|r| r.cultural_cs_met_150 as f64), mean(|r| r.cultural_cs_envoys_150 as f64),
            mean(|r| r.cultural_cs_tiers_150[0] as f64), mean(|r| r.cultural_cs_tiers_150[1] as f64),
            mean(|r| r.cultural_cs_tiers_150[2] as f64), mean(|r| r.cultural_cs_suz_150 as f64),
            mean(|r| r.free_envoys_150 as f64), mean(|r| r.sci_cs_envoys_150 as f64), mean(|r| r.total_envoys_placed_150 as f64),
        );
        let mut missions: BTreeMap<String, u32> = BTreeMap::new();
        for r in grp {
            for (k, v) in &r.spy_missions_seen {
                *missions.entry(k.clone()).or_default() += v;
            }
        }
        println!(
            "  Spies & Great Works: mySpies150={:.2} onCultLeader={:.1}t heistTurns={:.1}t | winGW={:.1} myGW={:.1} | missions={:?}",
            mean(|r| r.my_spies_150 as f64),
            mean(|r| r.spy_on_culture_leader_turns as f64),
            mean(|r| r.spy_heist_turns as f64),
            mean(|r| r.winner_great_works_end as f64),
            mean(|r| r.my_great_works_end as f64),
            missions,
        );
        println!("  Key Civics timing & Inspirations:");
        for &c in KEY_CIVICS {
            let adopted: Vec<u32> = grp.iter().filter_map(|r| r.civic_turn.get(c).copied()).collect();
            let insp = grp.iter().filter(|r| r.civic_was_inspired.get(c).copied().unwrap_or(false)).count();
            let late_trig: Vec<i64> = grp
                .iter()
                .filter_map(|r| {
                    let a = r.civic_turn.get(c)?;
                    let b = r.civic_boost_after_adopt.get(c)?;
                    Some(*b as i64 - *a as i64)
                })
                .collect();
            if !adopted.is_empty() {
                let mut sorted = adopted.clone();
                sorted.sort_unstable();
                let med = sorted[sorted.len() / 2];
                println!(
                    "    {:22}: adopted={:2}/{:2} med=t{:3} | inspired={:2}/{:2} ({:4.0}%) | missed_trigger_later={:2} (diffs={:?})",
                    c, adopted.len(), grp.len(), med, insp, adopted.len(),
                    100.0 * insp as f64 / adopted.len() as f64,
                    late_trig.len(),
                    &late_trig[..late_trig.len().min(6)]
                );
            }
        }
    };

    let all: Vec<&GameXray> = rows.iter().collect();
    let cult_loss: Vec<&GameXray> = rows.iter().filter(|r| !r.win && r.alive && r.victory == "culture").collect();
    let sci_loss: Vec<&GameXray> = rows.iter().filter(|r| !r.win && r.alive && r.victory == "science").collect();
    let wins: Vec<&GameXray> = rows.iter().filter(|r| r.win).collect();
    let elims: Vec<&GameXray> = rows.iter().filter(|r| !r.alive).collect();

    println!(
        "OUTCOMES (n={}): wins={} culture_loss={} science_loss={} elim={}",
        rows.len(), wins.len(), cult_loss.len(), sci_loss.len(), elims.len()
    );
    print_group("ALL GAMES", &all);
    print_group("RIVAL CULTURE LOSSES", &cult_loss);
    print_group("RIVAL SCIENCE LOSSES", &sci_loss);

    println!("\n=== Individual Rival Culture Losses ===");
    for r in &cult_loss {
        println!(
            "seed={} ({}) LOST culture t{} to {} | myDom={} maxOtherDom={} winVis={} (fromUs={}) | winTou150={:.0} end={:.0} winTarg={:.0} (onUs={:.0}) | OB={}t Ally={}t OurRt={}t TheirRt={}t War={}t | myGov={} winGov={} | ideo={:?} cls={:?} sr={:?} | mc={}t | culCS={}/{}/{:?}",
            r.seed, r.my_civ, r.end_turn, r.winner_civ,
            r.my_domestic_end, r.max_other_domestic_end, r.winner_visiting_total_end, r.winner_visiting_from_us_end,
            r.winner_tourism_150, r.winner_tourism_end, r.winner_targeted_tourism_total_end, r.winner_targeted_tourism_on_us_end,
            r.ob_to_culture_leader_turns, r.ally_with_culture_leader_turns,
            r.our_route_to_culture_leader_turns, r.leader_route_to_us_turns, r.war_with_culture_leader_turns,
            r.gov_end, r.winner_gov_end,
            r.civic_turn.get("ideology"), r.civic_turn.get("class_struggle"), r.civic_turn.get("space_race"),
            r.my_music_censorship_turns,
            r.cultural_cs_envoys_150, r.cultural_cs_met_150, r.cultural_cs_tiers_150,
        );
    }
}
