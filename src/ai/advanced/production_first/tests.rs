use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::install_test_district;

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_production_first();
    ai
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

/// Six cities at turn 90 Online, most productive first, with Industrialization
/// and an Industrial Zone and Workshop in the first two.
fn industrial_empire(seed: u64) -> (Game, Vec<u32>) {
    let (mut game, ranked) = producer_empire("PRODUCTIONFIRST", seed, 1);
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    for cid in &ranked[..2] {
        install_test_district(&mut game, *cid, "industrial_zone");
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
    }
    (game, ranked)
}

fn zone(game: &Game, cid: u32) -> Pos {
    *game.cities[&cid]
        .districts
        .get(crate::name!("industrial_zone"))
        .expect("fixture: an Industrial Zone")
}

/// The Factory's own return, and how many of our cities its zone reaches.
fn factory(game: &Game, cid: u32) -> (Option<returns::Return>, usize) {
    let works = Works::read(game, 0, returns::LEARNING);
    let zone = zone(game, cid);
    let reach = game
        .player_city_ids(0)
        .into_iter()
        .filter(|near| game.wdist(zone, game.cities[near].pos) <= 6)
        .count();
    (
        returns::item_return(game, 0, cid, &building("factory"), &works),
        reach,
    )
}

#[test]
fn off_nothing_is_claimed_or_leaned() {
    let (mut game, ranked) = industrial_empire(1);
    let ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    ai.production_first_citizens(&mut game, 0);
    ai.claim_production_first_builder(&mut game, 0, &plan);
    ai.claim_production_first_queues(&mut game, 0, &plan);
    assert!(game.players[0].city_directives.is_empty());
    assert!(ranked.iter().all(|cid| head(&game, *cid).is_none()));
    assert_eq!(ai.production_first_tech_goal(&game, 0), None);
}

/// Factory Production does not stack: the first is credited with every city
/// it reaches, a second only with those the first leaves out.
#[test]
fn a_factory_is_credited_with_each_city_it_newly_supplies() {
    let (mut game, ranked) = industrial_empire(2);
    let (first, reach) = factory(&game, ranked[0]);
    let sent = game.rules.buildings[&crate::name!("factory")]
        .yields
        .production;
    assert!(reach >= 1, "fixture: a Factory reaches its own city");
    assert_eq!(first.unwrap().gain, sent * reach as f64);

    game.cities
        .get_mut(&ranked[0])
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    let zones = [zone(&game, ranked[0]), zone(&game, ranked[1])];
    let fresh = ranked
        .iter()
        .map(|cid| game.cities[cid].pos)
        .filter(|pos| game.wdist(zones[1], *pos) <= 6 && game.wdist(zones[0], *pos) > 6)
        .count();
    let second = factory(&game, ranked[1]).0.map_or(0.0, |back| back.gain);
    assert_eq!(second, sent * fresh as f64);
}

/// Payback counts half the building time, then the cost over the gain.
#[test]
fn a_cheaper_build_and_a_stronger_city_pay_back_sooner() {
    let build = returns::Return {
        gain: 4.0,
        cost: 100.0,
    };
    assert_eq!(build.payback(10.0), 30.0);
    assert!(build.payback(20.0) < build.payback(10.0));
    let cheap = returns::Return {
        cost: 50.0,
        ..build
    };
    assert!(cheap.payback(10.0) < build.payback(10.0));
}

/// The choice is the shortest payback on the city's own list.
#[test]
fn the_choice_pays_back_soonest() {
    let (game, ranked) = industrial_empire(3);
    let works = Works::read(&game, 0, returns::LEARNING);
    let mut chose = 0;
    for cid in ranked {
        let made = game.city_yields(cid).production;
        let payback = |item: &Item| {
            returns::item_return(&game, 0, cid, item, &works).map(|build| build.payback(made))
        };
        let soonest = game
            .producible_items(0, cid)
            .iter()
            .filter_map(payback)
            .fold(f64::INFINITY, f64::min);
        let choice = AdvancedAi::production_first_choice(&game, 0, cid, returns::LEARNING);
        let limit = game.game_speed.scale(QUEUE_PAYBACK);
        assert_eq!(choice.is_some(), soonest <= limit);
        if let Some(item) = choice {
            assert_eq!(payback(&item), Some(soonest));
            chose += 1;
        }
    }
    assert!(chose > 0, "fixture: something pays back in some city");
}

/// Every idle, safe city takes its choice; one already building, one under
/// attack and the threatened one are left alone.
#[test]
fn only_idle_and_safe_cities_are_claimed() {
    let (mut game, ranked) = industrial_empire(8);
    let ai = armed();
    // Four cities with one district slot open, so each has a choice.
    let open = &ranked[2..];
    assert!(open.iter().all(|cid| AdvancedAi::production_first_choice(
        &game,
        0,
        *cid,
        returns::LEARNING
    )
    .is_some()));
    let mut plan = ai.assess(&game, 0);
    let busy = Item::Unit {
        unit: crate::name!("warrior"),
    };
    game.cities.get_mut(&open[1]).unwrap().queue = vec![busy.clone()];
    game.cities.get_mut(&open[2]).unwrap().last_attacked = game.turn - 1;
    plan.threatened_city = Some(open[3]);
    ai.claim_production_first_queues(&mut game, 0, &plan);
    assert!(head(&game, open[0]).is_some());
    assert_eq!(head(&game, open[1]), Some(busy));
    assert_eq!(head(&game, open[2]), None);
    assert_eq!(head(&game, open[3]), None);
}

/// Science counts for little while cities are few and for most once the seat
/// has turned to it. After the opening a seat on any other lane, like one
/// without the gene, hands its queues back.
#[test]
fn learning_counts_for_more_as_the_game_goes_on() {
    let (mut game, _) = industrial_empire(8);
    let mut ai = armed();
    let mut at = |ai: &AdvancedAi, turn: u32| {
        game.turn = turn;
        ai.production_first_learning(&game, 0)
    };
    assert_eq!(at(&ai, 49), Some(EARLY_LEARNING));
    assert_eq!(at(&ai, 50), Some(returns::LEARNING));
    assert_eq!(at(&ai, 119), Some(returns::LEARNING));
    ai.retarget(VictoryTarget::Culture);
    assert_eq!(at(&ai, 119), Some(returns::LEARNING));
    assert_eq!(at(&ai, 120), None);
    ai.retarget(VictoryTarget::Science);
    assert_eq!(at(&ai, 120), Some(LATE_LEARNING));
    assert_eq!(at(&ai, 249), Some(LATE_LEARNING));
    let plain = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(at(&plain, 30), None);
    assert_eq!(at(&plain, 200), None);
}

/// A Library pays back sooner the more learning counts, and a Workshop's
/// return does not move.
#[test]
fn only_what_teaches_moves_with_learning() {
    let (mut game, ranked) = industrial_empire(9);
    let cid = ranked[2];
    install_test_district(&mut game, cid, "campus");
    install_test_district(&mut game, cid, "industrial_zone");
    let gain = |name: &str, learning: f64| {
        let works = Works::read(&game, 0, learning);
        returns::item_return(&game, 0, cid, &building(name), &works)
            .expect("fixture: a building that returns something")
            .gain
    };
    assert!(gain("library", EARLY_LEARNING) < gain("library", returns::LEARNING));
    assert!(gain("library", returns::LEARNING) < gain("library", LATE_LEARNING));
    assert_eq!(
        gain("workshop", EARLY_LEARNING),
        gain("workshop", LATE_LEARNING)
    );
}

/// The Builder is trained for bare worked tiles, once, and not when the
/// charges in training already cover them.
#[test]
fn a_builder_is_trained_for_the_bare_tiles_citizens_work() {
    let (mut game, ranked) = producer_empire("PRODUCTIONFIRST", 5, 1);
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(
        returns::builder_jobs(&game, 0).len() > 3,
        "fixture: citizens work bare tiles"
    );
    ai.claim_production_first_builder(&mut game, 0, &plan);
    let builders = |game: &Game| {
        ranked
            .iter()
            .filter(
                |cid| matches!(head(game, **cid), Some(Item::Unit { unit }) if unit == "builder"),
            )
            .count()
    };
    assert_eq!(builders(&game), 1, "one a turn");
    for _ in 0..ranked.len() {
        ai.claim_production_first_builder(&mut game, 0, &plan);
    }
    let covered = BasicAi::builder_charge_cover(&game, 0) as usize;
    let jobs = returns::builder_jobs(&game, 0).len();
    assert!(
        covered < jobs + game.builder_charges(0) as usize,
        "no Builder is trained with no tile left for it: {covered} charges, {jobs} tiles"
    );
}

/// The jobs on offer are our own unimproved tiles, each with the improvement
/// that adds most, and none a citizen would never collect from.
#[test]
fn a_job_is_a_bare_tile_somebody_works_or_would() {
    let (game, _) = producer_empire("PRODUCTIONFIRST", 10, 1);
    let jobs = crews::jobs(&game, 0);
    assert!(!jobs.is_empty(), "fixture: something to improve");
    for job in &jobs {
        let tile = &game.map.tiles[&job.at];
        assert!(tile.improvement.is_none() && tile.district.is_none());
        assert!(game
            .valid_builder_improvements(0, job.at)
            .contains(&job.lay));
        assert!(job.gain > 0.0);
    }
    let mut done = game.clone();
    done.map.tiles.get_mut(&jobs[0].at).unwrap().improvement = Some(jobs[0].lay);
    assert!(crews::jobs(&done, 0).iter().all(|job| job.at != jobs[0].at));
}

/// The Builder improves the tile it stands on when that opens the best run,
/// walks to its job otherwise, and leaves a tile another Builder is bound for.
#[test]
fn a_builder_works_its_way_through_the_jobs() {
    let (mut game, _) = producer_empire("PRODUCTIONFIRST", 11, 1);
    let mut ai = armed();
    let best = crews::jobs(&game, 0)
        .into_iter()
        .max_by(|a, b| a.gain.total_cmp(&b.gain))
        .expect("fixture: something to improve");
    let uid = game.spawn_test_unit("builder", 0, best.at);
    game.units.get_mut(&uid).unwrap().moves_left = 2.0;
    assert_eq!(
        ai.production_first_job(&game, 0, uid).map(|job| job.at),
        Some(best.at),
        "nothing pays more a turn than the best job underfoot"
    );
    let mut bound = armed();
    bound.builder_targets.insert(u32::MAX, best.at);
    assert_eq!(
        bound.production_first_job(&game, 0, uid).map(|job| job.at),
        Some(best.at),
        "a Builder that no longer lives holds nothing"
    );
    let other = game.spawn_test_unit("builder", 0, best.at);
    bound.builder_targets.insert(other, best.at);
    assert_ne!(
        bound.production_first_job(&game, 0, uid).map(|job| job.at),
        Some(best.at)
    );

    let mut late = game.clone();
    late.turn = 120;
    assert_eq!(ai.production_first_builder_step(&mut late, 0, uid), None);
    let mut plain = AdvancedAi::new();
    assert_eq!(
        plain.production_first_builder_step(&mut game.clone(), 0, uid),
        None
    );

    assert_eq!(
        ai.production_first_builder_step(&mut game, 0, uid),
        Some(true)
    );
    assert_eq!(game.map.tiles[&best.at].improvement, Some(best.lay));
    game.units.get_mut(&uid).unwrap().moves_left = 2.0;
    let next = ai
        .production_first_job(&game, 0, uid)
        .expect("fixture: more to improve");
    assert_ne!(next.at, best.at);
    let before = game.wdist(best.at, next.at);
    assert_eq!(
        ai.production_first_builder_step(&mut game, 0, uid),
        Some(true)
    );
    assert_eq!(ai.builder_targets.get(&uid), Some(&next.at));
    assert!(game.wdist(game.units[&uid].pos, next.at) < before);
}

/// Once Construction is in, each step of the list is the goal until it is
/// known, and only while the opening lasts.
#[test]
fn research_follows_the_workshops() {
    let (mut game, _) = producer_empire("PRODUCTIONFIRST", 5, 1);
    let ai = armed();
    let construction = crate::name!("construction");
    game.players[0].techs.remove(&construction);
    for tech in RESEARCH {
        game.players[0].techs.remove(&Name::new(tech));
    }
    assert_eq!(ai.production_first_tech_goal(&game, 0), None);
    game.players[0].techs.insert(construction);
    for tech in RESEARCH.map(Name::new) {
        assert_eq!(ai.production_first_tech_goal(&game, 0), Some(tech));
        let mut late = game.clone();
        late.turn = 120;
        assert_eq!(ai.production_first_tech_goal(&late, 0), None);
        game.players[0].techs.insert(tech);
    }
    assert_eq!(ai.production_first_tech_goal(&game, 0), None);
}

/// Every city's citizens lean on Production in the opening, and none after.
#[test]
fn the_citizens_lean_until_the_opening_closes() {
    let (mut game, ranked) = producer_empire("PRODUCTIONFIRST", 6, 1);
    let ai = armed();
    ai.production_first_citizens(&mut game, 0);
    let directives = &game.players[0].city_directives;
    assert_eq!(directives.len(), ranked.len());
    assert!(directives
        .values()
        .all(|city| city.emphasis.production == CITIZENS_LEAN && !city.halt_growth));
    game.turn = 119;
    ai.production_first_citizens(&mut game, 0);
    assert!(!game.players[0].city_directives.is_empty());
    game.turn = 120;
    ai.production_first_citizens(&mut game, 0);
    assert!(game.players[0].city_directives.is_empty());
}

/// The opening closes on Science for a seat that chose its own lane; an
/// assigned lane keeps it, and so does a table without a Science victory.
#[test]
fn the_industry_turns_to_science_unless_a_lane_was_assigned() {
    let (mut game, _) = producer_empire("PRODUCTIONFIRST", 7, 1);
    let mut ai = armed();
    ai.production_first_names_its_victory(&game, 0);
    assert_eq!(ai.victory_target, None, "open");

    game.turn = 120;
    let mut closed = game.clone();
    closed.victory_conditions.science = false;
    ai.production_first_names_its_victory(&closed, 0);
    assert_eq!(ai.victory_target, None);

    ai.production_first_names_its_victory(&game, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    // Named once: a later hand-over is not undone.
    ai.retarget(VictoryTarget::Culture);
    ai.production_first_names_its_victory(&game, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture));

    let mut assigned = AdvancedAi::targeting(VictoryTarget::Religion);
    assigned.enable_production_first();
    assigned.production_first_names_its_victory(&game, 0);
    assert_eq!(assigned.victory_target, Some(VictoryTarget::Religion));

    // The lane a seat opened on is its own and already paid for.
    for lane in [
        VictoryTarget::Religion,
        VictoryTarget::Culture,
        VictoryTarget::Diplomacy,
    ] {
        let mut opened = armed();
        opened.retarget(lane);
        opened.chose_its_lane = true;
        opened.production_first_names_its_victory(&game, 0);
        assert_eq!(opened.victory_target, Some(lane));
        assert!(opened.chose_its_lane, "it may still leave a contested race");
    }
}

/// ProdMaxxer's plan needs no gene, opens on no race where a seat without the
/// plan does, and names the first victory the lobby allows when it closes.
#[test]
fn the_plan_opens_on_no_race_and_names_its_victory_late() {
    let lobby = || {
        let mut game = Game::new_full(4, 40, 26, 11, 250, 0, false);
        game.game_speed = crate::setup::GameSpeed::Online;
        game
    };
    let mut free = AdvancedAi::new();
    free.enable_adaptive_early_victory();
    let mut planned = free.clone();
    planned.play_industry_first();
    assert!(!planned.production_first, "a plan, not the gene");
    free.choose_early_victory(&lobby(), 0);
    planned.choose_early_victory(&lobby(), 0);
    assert!(free.victory_target.is_some(), "fixture: the lobby is raced");
    assert_eq!(planned.victory_target, None);

    let (mut game, ranked) = producer_empire("PRODUCTIONFIRST", 7, 1);
    planned.production_first_citizens(&mut game, 0);
    assert_eq!(game.players[0].city_directives.len(), ranked.len());
    planned.production_first_names_its_victory(&game, 0);
    assert_eq!(planned.victory_target, None, "open");
    game.turn = 120;
    for (closed, victory) in [
        ("none", VictoryTarget::Science),
        ("science", VictoryTarget::Culture),
        ("culture", VictoryTarget::Diplomacy),
        ("diplomatic", VictoryTarget::Score),
    ] {
        match closed {
            "science" => game.victory_conditions.science = false,
            "culture" => game.victory_conditions.culture = false,
            "diplomatic" => game.victory_conditions.diplomatic = false,
            _ => {}
        }
        let mut late = planned.clone();
        late.production_first_names_its_victory(&game, 0);
        assert_eq!(late.victory_target, Some(victory), "without {closed}");
    }
}

/// Among three, four or six civilizations ProdMaxxer names a victory at turn 75 and
/// its opening goes on: Diplomacy with every victory open, Culture among four at
/// Prince. The other tables on level terms wait for turn 120.
#[test]
fn prodmaxxer_plays_for_a_victory_beside_its_industry() {
    let table = |players: usize, rung: &str| {
        let mut game = Game::new_full(players, 60, 40, 420_120, 250, 0, false);
        game.game_speed = crate::setup::GameSpeed::Online;
        game.difficulty = rung.to_string();
        game.turn = 75;
        game
    };
    let named = |game: &Game| {
        let mut ai = AdvancedAi::new();
        ai.play_industry_first();
        ai.production_first_names_its_victory(game, 0);
        ai
    };
    let without = |victory: &str, mut game: Game| {
        let rules = &mut game.victory_conditions;
        match victory {
            "diplomatic" => rules.diplomatic = false,
            "religious" => rules.religious = false,
            _ => rules.culture = false,
        }
        game
    };
    for (mut game, victory) in [
        (table(3, "prince"), VictoryTarget::Diplomacy),
        (table(3, "king"), VictoryTarget::Diplomacy),
        (table(3, "emperor"), VictoryTarget::Diplomacy),
        (table(4, "king"), VictoryTarget::Diplomacy),
        (table(4, "emperor"), VictoryTarget::Diplomacy),
        (table(4, "prince"), VictoryTarget::Culture),
        (table(6, "prince"), VictoryTarget::Diplomacy),
        (
            without("diplomatic", table(4, "prince")),
            VictoryTarget::Culture,
        ),
        (
            without("religious", table(4, "prince")),
            VictoryTarget::Culture,
        ),
    ] {
        let ai = named(&game);
        assert_eq!(ai.victory_target, Some(victory));
        assert!(ai.production_first_open(&game, 0), "the industry goes on");
        assert_eq!(
            ai.production_first_learning(&game, 0),
            Some(returns::LEARNING)
        );
        game.turn = 120;
        assert!(!ai.production_first_open(&game, 0));
        assert_eq!(ai.production_first_learning(&game, 0), Some(LATE_LEARNING));
        assert!(ai.industry_outlives_the_opening(&game, 0), "and on");
        game.turn = 74;
        assert_eq!(named(&game).victory_target, None, "too early");
    }

    let three = |closed: &str| without(closed, table(3, "prince"));
    let mut live = table(4, "prince");
    live.host_observed = std::sync::Arc::new([(0, 0)].into());
    for (mut game, why) in [
        (table(5, "prince"), "five players"),
        (table(8, "prince"), "eight players"),
        (
            without("diplomatic", table(6, "prince")),
            "six players with Diplomacy closed",
        ),
        (three("diplomatic"), "three players with Diplomacy closed"),
        (three("religious"), "three players with Religion closed"),
        (without("culture", table(4, "prince")), "Culture is closed"),
        (live, "a live board"),
    ] {
        assert_eq!(named(&game).victory_target, None, "{why}");
        game.turn = 120;
        let late = named(&game).victory_target;
        assert_eq!(late, Some(VictoryTarget::Science), "{why}");
        for lane in [VictoryTarget::Culture, VictoryTarget::Diplomacy] {
            let mut on_it = AdvancedAi::targeting(lane);
            on_it.play_industry_first();
            assert!(!on_it.industry_outlives_the_opening(&game, 0), "{why}");
        }
    }

    let mut filmed = AdvancedAi::new();
    filmed.play_industry_first();
    filmed.set_keeps_its_assignment();
    filmed.production_first_names_its_victory(&table(4, "prince"), 0);
    assert_eq!(filmed.victory_target, None, "as filmed");

    // The gene without the plan still turns to Science, on turn 120.
    let mut gene = armed();
    gene.production_first_names_its_victory(&table(4, "prince"), 0);
    assert_eq!(gene.victory_target, None);
}

/// Above Prince ProdMaxxer's opening closes on turn 75 where it plays for no other
/// victory beside it, and it turns to Science then.
#[test]
fn above_prince_prodmaxxer_turns_to_science_sooner() {
    let table = |players: usize, rung: &str, turn: u32| {
        let mut game = Game::new_full(players, 60, 40, 420_120, 250, 0, false);
        game.game_speed = crate::setup::GameSpeed::Online;
        game.difficulty = rung.to_string();
        game.turn = turn;
        game
    };
    let named = |game: &Game| {
        let mut ai = AdvancedAi::new();
        ai.play_industry_first();
        ai.production_first_names_its_victory(game, 0);
        ai
    };
    for (players, rung) in [(6, "king"), (6, "deity"), (4, "immortal"), (3, "immortal")] {
        let early = table(players, rung, 74);
        assert!(named(&early).production_first_open(&early, 0));
        assert_eq!(named(&early).victory_target, None, "still the opening");
        let game = table(players, rung, 75);
        let ai = named(&game);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Science), "{rung}");
        assert!(!ai.production_first_open(&game, 0), "{rung}");
        assert_eq!(ai.production_first_learning(&game, 0), Some(LATE_LEARNING));
    }

    let mut live = table(6, "king", 75);
    live.host_observed = std::sync::Arc::new([(0, 0)].into());
    for (mut game, why) in [
        (table(5, "prince", 75), "on level terms"),
        (table(2, "king", 75), "a duel"),
        (live, "a live board"),
    ] {
        assert!(named(&game).production_first_open(&game, 0), "{why}");
        assert_eq!(named(&game).victory_target, None, "{why}");
        game.turn = 120;
        assert_eq!(named(&game).victory_target, Some(VictoryTarget::Science));
    }

    // A live seat turns with them at a large table without Barbarians.
    let filmed = |barbarians: bool, turn: u32| {
        let mut game = Game::new_full(10, 96, 60, 420_120, 250, 0, barbarians);
        game.game_speed = crate::setup::GameSpeed::Online;
        game.difficulty = "emperor".to_string();
        game.turn = turn;
        game.host_observed = std::sync::Arc::new([(0, 0)].into());
        game
    };
    let (early, game, raided) = (filmed(false, 74), filmed(false, 75), filmed(true, 75));
    assert_eq!(named(&early).victory_target, None, "still the opening");
    assert_eq!(named(&game).victory_target, Some(VictoryTarget::Science));
    assert!(!named(&game).production_first_open(&game, 0));
    assert_eq!(named(&raided).victory_target, None, "Barbarians");

    // The gene without the plan keeps the longer opening.
    let mut gene = armed();
    let game = table(6, "king", 75);
    gene.production_first_names_its_victory(&game, 0);
    assert!(gene.production_first_open(&game, 0));
    assert_eq!(gene.victory_target, None);
}

/// At the filmed table of ten the gene names Science on turn 1 and leaves the
/// industry its seventy-five turns. Without it, with Barbarians, on level terms and
/// at a smaller table ProdMaxxer names nothing in its opening.
#[test]
fn prodmaxxer_races_for_science_from_turn_one_at_the_table_of_ten() {
    let filmed = |barbarians: bool, rung: &str, turn: u32| {
        let mut game = Game::new_full(10, 96, 60, 420_122, 250, 0, barbarians);
        game.game_speed = crate::setup::GameSpeed::Online;
        game.difficulty = rung.to_string();
        game.turn = turn;
        game.host_observed = std::sync::Arc::new([(0, 0)].into());
        game
    };
    let named = |game: &Game, gene: bool| {
        let mut ai = AdvancedAi::new();
        ai.play_industry_first();
        if gene {
            ai.enable_industry_races_from_the_start();
        }
        ai.production_first_names_its_victory(game, 0);
        ai
    };
    let first = filmed(false, "emperor", 1);
    assert_eq!(named(&first, false).victory_target, None, "gene off");
    let racer = named(&first, true);
    assert_eq!(racer.victory_target, Some(VictoryTarget::Science));
    for (turn, open) in [(1, true), (74, true), (75, false)] {
        let game = filmed(false, "emperor", turn);
        assert_eq!(racer.production_first_open(&game, 0), open, "turn {turn}");
    }

    let mut small = Game::new_full(6, 60, 40, 420_122, 250, 0, false);
    small.game_speed = crate::setup::GameSpeed::Online;
    small.difficulty = "emperor".to_string();
    for (game, why) in [
        (filmed(true, "emperor", 1), "Barbarians"),
        (filmed(false, "prince", 1), "level terms"),
        (small, "a smaller table"),
    ] {
        assert_eq!(named(&game, true).victory_target, None, "{why}");
    }
}

/// The gene is off in both controllers until a list turns it on.
#[test]
fn industry_races_from_the_start_is_opt_in() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "industry-races-from-the-start",
        |ai| ai.industry_races_from_the_start,
    );
}

/// ProdMaxxer on `turn` of an Online duel at `rung`, once it has named a victory.
fn maxxer_in_a_duel(g: &mut Game, turn: u32) -> AdvancedAi {
    g.turn = turn;
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.play_industry_first();
    ai.choose_early_victory(g, 0);
    ai.production_first_names_its_victory(g, 0);
    ai
}

fn duel(rung: &str, religion: bool) -> Game {
    let mut g = Game::new_full(2, 44, 26, 11, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.difficulty = rung.to_string();
    g.victory_conditions.religious = religion;
    g
}

/// In a duel ProdMaxxer names the victory that decides it on turn 75, and its
/// industry goes on beside it: before turn 120 as the rest of the opening, and
/// after it in the queues and the citizens.
#[test]
fn in_a_duel_the_plan_names_its_victory_at_turn_75_and_keeps_the_industry() {
    for (religion, lane) in [
        (true, VictoryTarget::Diplomacy),
        (false, VictoryTarget::Culture),
    ] {
        let mut g = duel("prince", religion);
        assert_eq!(maxxer_in_a_duel(&mut g, 74).victory_target, None);
        let ai = maxxer_in_a_duel(&mut g, 75);
        assert_eq!(ai.victory_target, Some(lane));
        assert!(
            ai.production_first_open(&g, 0),
            "{lane:?}: still the opening"
        );
        assert_eq!(ai.production_first_learning(&g, 0), Some(returns::LEARNING));
        for turn in [120, 240] {
            g.turn = turn;
            assert!(!ai.production_first_open(&g, 0));
            assert_eq!(ai.production_first_learning(&g, 0), Some(LATE_LEARNING));
            assert!(
                ai.industry_outlives_the_opening(&g, 0),
                "{lane:?}: the lean stays"
            );
        }
    }
}

/// In other duels it still names Science when the opening closes: on a live board,
/// and above Prince with Religion open.
#[test]
fn in_other_duels_the_plan_still_names_science_late() {
    let mut live = duel("prince", true);
    live.host_observed = std::sync::Arc::new([(0, 0)].into());
    for mut g in [live, duel("king", true)] {
        assert_eq!(maxxer_in_a_duel(&mut g, 75).victory_target, None);
        let late = maxxer_in_a_duel(&mut g, 120);
        assert_eq!(late.victory_target, Some(VictoryTarget::Science));
        assert!(!late.industry_outlives_the_opening(&g, 0));
    }
}

/// A seat assigned Diplomacy plays as if the rule were off; one that chose
/// Diplomacy for itself, or was assigned another lane, keeps the opening.
#[test]
fn a_seat_assigned_diplomacy_stands_aside() {
    let (game, _) = producer_empire("PRODUCTIONFIRST", 6, 1);
    let mut assigned = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    assigned.enable_production_first();
    assert!(!assigned.production_first_open(&game, 0));
    assert_eq!(assigned.production_first_learning(&game, 0), None);
    let mut taught = game.clone();
    taught.players[0].techs.insert(crate::name!("construction"));
    assert_eq!(assigned.production_first_tech_goal(&taught, 0), None);
    let mut leaned = game.clone();
    assigned.production_first_citizens(&mut leaned, 0);
    assert!(leaned.players[0].city_directives.is_empty());

    assigned.chose_its_lane = true;
    assert!(assigned.production_first_open(&game, 0));
    let mut religious = AdvancedAi::targeting(VictoryTarget::Religion);
    religious.enable_production_first();
    assert!(religious.production_first_open(&game, 0));
}

/// The search leaves runs out that cannot win. Every run, tried here one by one,
/// must open with the same job, whether gains differ much, little or not at all.
#[test]
fn no_run_left_out_would_have_won() {
    let mut draw = 72_113_u64;
    let mut next = |below: u64| {
        draw = draw.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (draw >> 33) % below
    };
    for case in 0..600 {
        let kinds = [2, 5, 1000][case % 3];
        let jobs = next(13) as i32;
        let open: Vec<(f64, crews::Job)> = (0..jobs)
            .map(|at| {
                let job = crews::Job {
                    at: (at, 0),
                    lay: crate::name!("mine"),
                    gain: (1 + next(kinds)) as f64 * 0.37,
                };
                ((1 + next(6)) as f64, job)
            })
            .collect();
        let mut walks = BTreeMap::new();
        for a in 0..12 {
            for b in 0..a {
                let turns = (1 + next(7)) as f64;
                walks.insert((a, b), turns);
                walks.insert((b, a), turns);
            }
        }
        for more in 0..3 {
            let mut best: Option<(f64, usize)> = None;
            let mut runs: Vec<(Vec<usize>, f64, f64)> = (0..open.len())
                .map(|first| (vec![first], open[first].0, open[first].1.gain))
                .collect();
            while let Some((run, turns, gain)) = runs.pop() {
                let (rate, first) = (gain / turns, run[0]);
                if best.is_none_or(|(most, at)| rate > most || (rate == most && first < at)) {
                    best = Some((rate, first));
                }
                for next in (0..open.len()).filter(|next| run.len() <= more && !run.contains(next))
                {
                    let walk = walks[&(run[run.len() - 1], next)];
                    let longer = run.iter().copied().chain([next]).collect();
                    runs.push((longer, turns + walk + 1.0, gain + open[next].1.gain));
                }
            }
            let walk = |a: Pos, b: Pos| walks[&(a.0 as usize, b.0 as usize)];
            assert_eq!(
                crews::Runs::new(&open, more, walk)
                    .opener()
                    .map(|job| job.at),
                best.map(|(_, first)| open[first].1.at),
                "case {case}, {more} more"
            );
        }
    }
}
