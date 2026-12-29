use super::super::*;

/// Three players on open grassland: player 0 holds a city at (5, 4) and a
/// Builder at (5, 5); player 1 is a major at war with us whose Warrior
/// stands at (12, 5); player 2 is the barbarians, whose Warrior stands at
/// (5, 12). A Scout of ours stands beside each, so both are in sight (the
/// reach counts only seen units and their remembered sightings). The seat runs the live lessons with
/// `builders-work-through-raiders`, as the live genome does.
fn fronts() -> (Game, AdvancedAi, u32, Pos, Pos) {
    let mut game = Game::new_full(3, 24, 18, 43_252_000, 150, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    game.current = 0;
    let founder = game.spawn_test_unit("settler", 0, (5, 4));
    game.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.players[2].is_barbarian = true;
    game.barb_pid = Some(2);
    game.record_contact(0, 1);
    for pair in [(0, 1), (1, 0), (0, 2), (2, 0)] {
        game.at_war.insert(pair);
    }
    let major = (12, 5);
    let raider = (5, 12);
    game.spawn_test_unit("warrior", 1, major);
    game.spawn_test_unit("warrior", 2, raider);
    game.spawn_test_unit("scout", 0, (12, 3));
    game.spawn_test_unit("scout", 0, (5, 14));
    let builder = game.spawn_test_unit("builder", 0, (5, 5));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_live_bridge();
    ai.enable_builders_work_through_raiders();
    assert!(
        ai.live_settler_capture_lessons,
        "the live bridge carries the lessons"
    );
    (game, ai, builder, major, raider)
}

#[cfg(any())]
fn builders_dodge_the_war_reach_is_opt_in() {
    let bare = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        !bare.builders_dodge_the_war_reach,
        "the gene stays opt-in off the default genome"
    );
    // Each batch publication can move the gene in or out of the default
    // genome (in at #8048, out at the 2026-12-17 batch), so the live seat is
    // held to the generated genome rather than to one of its states.
    let (_, mut ai, _, _, _) = fronts();
    assert_eq!(
        ai.builders_dodge_the_war_reach,
        crate::ai::advanced::gene_ledger::deployment_default_on("builders-dodge-the-war-reach"),
        "the live seat carries the gene exactly when the default genome does"
    );
    ai.builders_dodge_the_war_reach = false;
    assert!(
        !ai.builder_reach_safety_on(),
        "off, the live Builder answers no reach (builders-work-through-raiders)"
    );
}

/// On, the Builder's reach holds the major at war and leaves the raider out;
/// the Settler's reach still holds both.
#[cfg(any())]
fn the_builder_reach_holds_the_war_and_leaves_the_raiders() {
    let (game, mut ai, _, major, raider) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    assert!(ai.builder_reach_safety_on());
    assert!(ai.builder_reach_is_war_only());
    let builder_reach = |at: Pos| ai.builder_reach(&game, 0, at, 10);
    assert!(
        builder_reach(major).covers(&game, major),
        "the major's warrior is in it"
    );
    assert!(
        !builder_reach(raider).covers(&game, raider),
        "the barbarian raider is not: builders-work-through-raiders stands"
    );
    let settler_reach = |at: Pos| ai.barbarian_reach(&game, 0, at, 10);
    assert!(settler_reach(major).covers(&game, major));
    assert!(
        settler_reach(raider).covers(&game, raider),
        "the Settler keeps every lesson"
    );
}

/// At peace with the major the Builder's reach is empty.
#[cfg(any())]
fn at_peace_the_builder_reach_is_empty() {
    let (mut game, mut ai, _, _, _) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    game.at_war.remove(&(0, 1));
    game.at_war.remove(&(1, 0));
    assert!(ai.builder_reach(&game, 0, (12, 5), 10).is_empty());
}

/// A Builder standing inside the major's reach leaves it before it takes a
/// job, to a tile the major cannot reach next turn. Off, the live seat never
/// runs this flee for a Builder (`builder_reach_safety_on` is false).
#[cfg(any())]
fn a_builder_inside_the_war_reach_leaves_it_first() {
    let (mut game, mut ai, builder, _, _) = fronts();
    let start = (10, 5);
    game.remove_unit(builder);
    let builder = game.spawn_test_unit("builder", 0, start);
    ai.enable_builders_dodge_the_war_reach();
    assert!(
        ai.builder_reach(&game, 0, start, 10).covers(&game, start),
        "fixture: the Builder stands in the major's reach"
    );
    assert_eq!(ai.civilian_flee_step(&mut game, 0, builder), Some(true));
    let after = game.units[&builder].pos;
    assert_ne!(after, start);
    assert!(
        !ai.builder_reach(&game, 0, after, 10).covers(&game, after),
        "it stops out of the major's reach"
    );
}

/// A Builder beside a barbarian raider keeps working:
/// `builders-work-through-raiders` stands under the gene.
#[cfg(any())]
fn a_builder_beside_a_raider_stays() {
    let (mut game, mut ai, builder, _, raider) = fronts();
    let start = (5, 10);
    game.remove_unit(builder);
    let builder = game.spawn_test_unit("builder", 0, start);
    ai.enable_builders_dodge_the_war_reach();
    assert!(
        ai.barbarian_reach(&game, 0, start, 10).covers(&game, start),
        "fixture: the raider could take this Builder"
    );
    let _ = raider;
    assert_eq!(ai.civilian_flee_step(&mut game, 0, builder), None);
    assert_eq!(game.units[&builder].pos, start);
}

/// `sites` join the land of our city nearest to them.
fn give_land(game: &mut Game, sites: &[Pos]) {
    for &site in sites {
        let city = game
            .player_city_ids(0)
            .into_iter()
            .min_by_key(|city| game.wdist(game.cities[city].pos, site))
            .unwrap();
        for other in game.player_city_ids(0) {
            let owned = &mut game.cities.get_mut(&other).unwrap().owned_tiles;
            owned.retain(|tile| *tile != site);
        }
        game.map.tiles.get_mut(&site).unwrap().owner_city = Some(city);
        let owned = &mut game.cities.get_mut(&city).unwrap().owned_tiles;
        owned.push(site);
    }
}

/// A Builder of ours beside a city of ours, with the major's Warrior where
/// [`fronts`] put it, a job the way to which runs through that Warrior's
/// reach, and a job it can walk to in safety. Every other tile of ours is
/// already improved.
fn a_blocked_job_and_a_safe_one() -> (Game, AdvancedAi, u32, Pos, Pos) {
    let (mut game, mut ai, builder, major, _) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    game.remove_unit(builder);
    for tech in ["mining", "bronze_working"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let reach = ai.builder_reach(&game, 0, major, 10);
    let open = |game: &Game, at: Pos| {
        game.map.get(at).is_some()
            && game.city_at(at).is_none()
            && game.unit_ids_at(at).is_empty()
            && !reach.covers(game, at)
    };
    let (start, blocked, site) = game
        .wdisk(major, 4)
        .into_iter()
        .filter(|start| open(&game, *start))
        .find_map(|start| {
            let mut trial = game.clone();
            let unit = trial.spawn_test_unit("builder", 0, start);
            let mut jobs = game.wdisk(start, 5);
            jobs.sort_by_key(|job| (game.wdist(start, *job), *job));
            let blocked = jobs
                .into_iter()
                .filter(|job| *job != start && open(&game, *job))
                .find(|job| {
                    // No tile nearer to it is safe either.
                    let far = game.wdist(start, *job);
                    let mut nearer = game.nbrs(start).into_iter();
                    trial
                        .route_step(unit, *job, 0)
                        .is_some_and(|next| reach.covers(&game, next))
                        && nearer.all(|at| game.wdist(at, *job) >= far || reach.covers(&game, at))
                })?;
            // The city both jobs belong to stands clear of the reach.
            let site = game.wdisk(start, 2).into_iter().find(|site| {
                open(&game, *site)
                    && game.wdist(start, *site) == 2
                    && game.wdist(blocked, *site) <= 3
                    && *site != blocked
            })?;
            Some((start, blocked, site))
        })
        .expect("fixture: a job on the far side of the Warrior's reach");
    let safe = game
        .nbrs(start)
        .into_iter()
        .filter(|job| open(&game, *job) && *job != site && game.wdist(site, *job) <= 3)
        .max_by_key(|job| game.wdist(major, *job))
        .expect("fixture: a safe job next door");
    let founder = game.spawn_test_unit("settler", 0, site);
    game.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    let builder = game.spawn_test_unit("builder", 0, start);
    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    for city in game.player_city_ids(0) {
        for tile in game.cities[&city].owned_tiles.clone() {
            game.map.tiles.get_mut(&tile).unwrap().improvement = Some(crate::name!("farm"));
        }
    }
    give_land(&mut game, &[blocked, safe]);
    for job in [blocked, safe] {
        let tile = game.map.tiles.get_mut(&job).unwrap();
        tile.improvement = None;
        tile.resource = Some(crate::name!("iron"));
        tile.hills = true;
    }
    let next = game.route_step(builder, blocked, 0).unwrap();
    assert!(
        reach.covers(&game, next),
        "fixture: the way to the job runs through the Warrior's reach"
    );
    (game, ai, builder, blocked, safe)
}

#[cfg(any())]
fn a_planned_kill_does_not_clear_the_builders_job_before_the_host_confirms_it() {
    use crate::mirror::{HostUnitDeath, StateSnapshot};

    // A city shot and an Archer were expected to finish a Swordsman.
    // Civ VI left it on three HP. The enemy took the adjacent Builder.
    let (mut game, mut ai, builder, major, _) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    let job = (12, 4);
    for post in [(11, 4), (13, 4), (12, 6)] {
        game.spawn_test_unit("scout", 0, post);
    }
    let seen = game.player_vision_frame(0);
    assert!(game.wdisk(job, 2).into_iter().all(|p| game.sees(&seen, p)));
    let soldier = game
        .unit_ids_at(major)
        .iter()
        .copied()
        .find(|unit| game.units[unit].owner == 1)
        .unwrap();
    game.turn = 56;
    ai.observe_turn_start_hostiles(&game, 0);
    let available = |ai: &AdvancedAi, g: &Game| {
        ai.builder_job_out_of_reach(g, 0, builder, job, &ai.builder_reach(g, 0, job, 10))
    };
    assert!(!available(&ai, &game));
    game.remove_unit(soldier);
    assert!(
        available(&ai, &game),
        "in a simulated game the kill is final"
    );

    let mut state = StateSnapshot {
        turn: game.turn,
        ..StateSnapshot::default()
    };
    state.seat.players = 2;
    ai.observe_confirmed_host_deaths(&game, &state);
    assert!(
        !available(&ai, &game),
        "the host has yet to confirm the kill"
    );
    state.confirmed_unit_deaths.push(HostUnitDeath {
        player: 1,
        unit: i64::from(soldier),
        turn: game.turn,
        opponent: None,
    });
    ai.observe_confirmed_host_deaths(&game, &state);
    assert!(
        available(&ai, &game),
        "the host confirmed the right soldier"
    );
}

/// A land soldier we lost sight of stands on no tile we see. It counts against
/// a job only when unseen ground lies inside its movement of that job.
#[cfg(any())]
fn a_soldier_out_of_sight_counts_only_where_it_could_come_from() {
    let (mut game, mut ai, _, major, _) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    let soldier = game
        .unit_ids_at(major)
        .iter()
        .copied()
        .find(|unit| game.units[unit].owner == 1)
        .unwrap();
    game.remove_unit(soldier);
    game.turn = 20;
    ai.hostile_last_seen.insert(
        999_999,
        RememberedHostile {
            pos: major,
            when: game.turn - 1,
            owner: 1,
            kind: crate::name!("warrior"),
        },
    );
    assert!(
        ai.builder_reach(&game, 0, major, 10).covers(&game, major),
        "ground two tiles off is out of sight, and the soldier may stand there"
    );

    for post in [(11, 5), (13, 5), (12, 6)] {
        game.spawn_test_unit("scout", 0, post);
    }
    let seen = game.player_vision_frame(0);
    assert!(
        game.wdisk(major, 2)
            .into_iter()
            .all(|at| game.sees(&seen, at)),
        "fixture: we see all the ground a Warrior could come from"
    );
    assert!(
        !ai.builder_reach(&game, 0, major, 10).covers(&game, major),
        "an empty field we see hides nobody"
    );
    assert!(
        ai.barbarian_reach(&game, 0, major, 10).covers(&game, major),
        "the Settler keeps every lesson"
    );
    ai.hostile_last_seen.get_mut(&999_999).unwrap().kind = crate::name!("scout");
    assert!(
        ai.builder_reach(&game, 0, major, 10).covers(&game, major),
        "a scout may hide on ground we see"
    );
}

/// The way to its job runs through a hostile's reach: the Builder takes the
/// other job today, and with no other it keeps the first and waits.
#[cfg(any())]
fn a_builder_kept_from_its_job_takes_one_it_can_reach() {
    let (mut game, mut ai, builder, blocked, safe) = a_blocked_job_and_a_safe_one();
    let start = game.units[&builder].pos;
    let mut alone = game.clone();
    alone.map.tiles.get_mut(&safe).unwrap().improvement = Some(crate::name!("mine"));
    let mut waiting = ai.clone();

    ai.builder_targets.insert(builder, blocked);
    assert!(ai.advanced_builder_step(&mut game, 0, builder, GrandStrategy::Science));
    assert_eq!(game.units[&builder].pos, safe);
    assert_eq!(ai.builder_targets.get(&builder), Some(&safe));

    waiting.builder_targets.insert(builder, blocked);
    assert!(!waiting.advanced_builder_step(&mut alone, 0, builder, GrandStrategy::Science));
    assert_eq!(alone.units[&builder].pos, start);
    assert_eq!(waiting.builder_targets.get(&builder), Some(&blocked));
}

/// `production-first` picks the opening's jobs itself and does the same.
#[cfg(any())]
fn the_openings_builder_takes_the_next_run_when_its_step_is_refused() {
    let (mut game, mut ai, builder, blocked, safe) = a_blocked_job_and_a_safe_one();
    ai.enable_production_first();
    let start = game.units[&builder].pos;
    // One charge, and the blocked job pays much more: a Farm against a Mine on
    // the first Iron.
    game.units.get_mut(&builder).unwrap().charges = 1;
    let tile = game.map.tiles.get_mut(&safe).unwrap();
    tile.resource = None;
    tile.hills = false;
    let mut quiet = game.clone();
    for unit in quiet.unit_ids_at((12, 5)).to_vec() {
        quiet.remove_unit(unit);
    }
    let mut unworried = ai.clone();
    assert_eq!(
        unworried.production_first_builder_step(&mut quiet, 0, builder),
        Some(true)
    );
    assert_eq!(
        unworried.builder_targets.get(&builder),
        Some(&blocked),
        "fixture: with the Warrior gone the opening wants the blocked job"
    );
    let mut alone = game.clone();
    alone.map.tiles.get_mut(&safe).unwrap().improvement = Some(crate::name!("farm"));
    let mut waiting = ai.clone();

    assert_eq!(
        ai.production_first_builder_step(&mut game, 0, builder),
        Some(true)
    );
    assert_eq!(game.units[&builder].pos, safe);

    assert_eq!(
        waiting.production_first_builder_step(&mut alone, 0, builder),
        Some(false)
    );
    assert_eq!(alone.units[&builder].pos, start);
    assert_eq!(waiting.builder_targets.get(&builder), Some(&blocked));
}

/// Work here is not left for a better job a soldier could stand on next turn:
/// the sweep would refuse that job a turn later and send the Builder back.
#[cfg(any())]
fn a_builder_does_not_leave_work_for_a_job_inside_the_war_reach() {
    let (mut game, mut ai, builder, _, safe) = a_blocked_job_and_a_safe_one();
    let start = game.units[&builder].pos;
    let reach = ai.builder_reach(&game, 0, start, 10);
    let better = game
        .wdisk(start, 3)
        .into_iter()
        .find(|at| {
            let near = game.player_city_ids(0).into_iter();
            reach.covers(&game, *at)
                && game.unit_ids_at(*at).is_empty()
                && near
                    .map(|city| game.wdist(game.cities[&city].pos, *at))
                    .any(|far| far <= 3)
        })
        .expect("fixture: a tile the Warrior could take");
    give_land(&mut game, &[start, better]);
    game.map.tiles.get_mut(&safe).unwrap().improvement = Some(crate::name!("mine"));
    game.map.tiles.get_mut(&start).unwrap().improvement = None;
    let tile = game.map.tiles.get_mut(&better).unwrap();
    tile.improvement = None;
    tile.resource = Some(crate::name!("iron"));
    tile.hills = true;
    assert_eq!(
        ai.more_useful_builder_job(&mut game, 0, builder, GrandStrategy::Science),
        None
    );
    assert_eq!(game.units[&builder].pos, start);
    ai.builders_dodge_the_war_reach = false;
    assert_eq!(
        ai.more_useful_builder_job(&mut game, 0, builder, GrandStrategy::Science),
        Some(true),
        "fixture: with no soldier to mind the better job wins"
    );
}

/// The pass that moves an owner the unit pass left standing reads the same
/// reach: a Builder works through raiders there too, and a Settler does not.
#[cfg(any())]
fn a_builder_left_standing_walks_on_past_a_raider() {
    let (mut game, mut ai, builder, _, _) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    ai.enable_commitment_owner_acts();
    game.remove_unit(builder);
    let (start, job) = ((5, 10), (5, 8));
    let builder = game.spawn_test_unit("builder", 0, start);
    let settler = game.spawn_test_unit("settler", 0, start);
    for unit in [builder, settler] {
        game.units.get_mut(&unit).unwrap().moves_left = 2.0;
    }
    assert!(ai.barbarian_reach(&game, 0, start, 10).covers(&game, start));
    ai.builder_targets.insert(builder, job);
    ai.settler_targets.insert(settler, job);
    ai.commitment_owners_act(&mut game, 0);
    assert_eq!(game.wdist(game.units[&builder].pos, job), 1);
    assert_eq!(ai.builder_targets.get(&builder), Some(&job));
    assert_eq!(game.units[&settler].pos, start);
    assert!(!ai.settler_targets.contains_key(&settler));
}
