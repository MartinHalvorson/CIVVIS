//! The rebuilt land eye: it keeps the queue it was given, and an empire with
//! none takes one from a working queue.
use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    }
}

fn scout() -> Item {
    Item::Unit {
        unit: name!("scout"),
    }
}

/// Three majors at peace on open grassland at turn 80: our three cities in
/// the west, each working on a Monument, and two rivals far to the east. We
/// have seen the ground around our own cities and nothing else. No unit
/// stands anywhere (023847Z, turns 25-109).
fn board() -> (Game, Vec<u32>) {
    let mut g = Game::new_full(3, 48, 28, 121_220_261, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.players[0].explored.clear();
    let ours: Vec<u32> = [(4, 6), (4, 13), (8, 10)]
        .into_iter()
        .map(|(col, row)| g.found_city_for(0, at(col, row), None))
        .collect();
    g.found_city_for(1, at(34, 8), None);
    g.found_city_for(2, at(34, 20), None);
    for cid in &ours {
        let pos = g.cities[cid].pos;
        for tile in g.wdisk(pos, 3) {
            g.players[0].explored.insert(tile);
        }
        let city = g.cities.get_mut(cid).unwrap();
        city.pop = 5;
        city.queue = vec![Item::Building {
            building: name!("monument"),
        }];
        // Every city is a few turns from a Scout, as a turn-80 city is. Bare
        // grassland gives a city without the Palace one Production, which
        // puts a Scout past `LAND_EYE_MAX_STANDARD`.
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            *cid,
            crate::rules::Yields {
                production: 10.0,
                ..Default::default()
            },
        );
    }
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.at_war.clear();
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 20.0;
    g.current = 0;
    g.turn = 80;
    (g, ours)
}

fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.skip_opening_book();
    ai.enable_recon_replacement();
    ai
}

fn scout_heads(g: &Game, cities: &[u32]) -> usize {
    cities
        .iter()
        .filter(|cid| {
            g.cities[cid]
                .queue
                .first()
                .is_some_and(|head| AdvancedAi::land_eye_item(g, head))
        })
        .count()
}

#[cfg(any())]
fn an_eyeless_empire_takes_one_scout_from_a_working_queue() {
    let (mut g, ours) = board();
    assert!(AdvancedAi::land_fog_within_a_walk(&g, 0, LAND_EYE_MIN_FOG) >= LAND_EYE_MIN_FOG);

    let plan = plan(&g);
    let mut off = seat();
    off.disable_recon_replacement();
    off.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(
        scout_heads(&g, &ours),
        0,
        "repair off: every queue is untouched"
    );

    let mut ai = seat();
    ai.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 1, "one city takes the Scout");
    assert_eq!(g.players[0].counters["land_eye_claims"], 1);

    // The queued Scout is the eye being rebuilt: no second claim.
    ai.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 1);
    assert_eq!(g.players[0].counters["land_eye_claims"], 1);
}

#[cfg(any())]
fn a_standing_scout_the_opening_and_a_charted_walk_need_no_claim() {
    let (mut g, ours) = board();
    let plan = plan(&g);
    g.spawn_test_unit("scout", 0, at(10, 10));
    seat().claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 0, "a Scout stands");

    // Inside the opening the claim waits.
    let (mut g, ours) = board();
    g.turn = g.standard_duration(crate::ai::scout_first::OPENING_SCOUT_LOSS_TURNS) - 1;
    seat().claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 0, "the opening is not this rule's");

    // Everything a walk reaches is seen but five tiles: not a frontier.
    let (mut g, ours) = board();
    for tile in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        g.players[0].explored.insert(tile);
    }
    let pocket = g.wdisk(at(20, 14), 1);
    for tile in pocket.iter().take(LAND_EYE_MIN_FOG - 1) {
        g.players[0].explored.remove(tile);
    }
    assert_eq!(
        AdvancedAi::land_fog_within_a_walk(&g, 0, LAND_EYE_MIN_FOG),
        LAND_EYE_MIN_FOG - 1
    );
    seat().claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(
        scout_heads(&g, &ours),
        0,
        "five unseen tiles are no frontier"
    );
    // A sixth is.
    g.players[0].explored.remove(&pocket[LAND_EYE_MIN_FOG - 1]);
    seat().claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 1);
}

#[cfg(any())]
fn fog_behind_a_shut_border_or_across_water_is_no_frontier() {
    let (mut g, _) = board();
    for tile in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        g.players[0].explored.insert(tile);
    }
    // A pocket of fog inside the first rival's borders, which are shut to us
    // (borders stand open until their owner has Early Empire).
    g.players[1].borders_enforced = Some(true);
    let rival_city = g
        .cities
        .values()
        .find(|city| city.owner == 1)
        .map(|city| (city.id, city.pos))
        .unwrap();
    let ring = g.wdisk(rival_city.1, 3);
    for tile in &ring {
        g.map.tiles.get_mut(tile).unwrap().owner_city = Some(rival_city.0);
    }
    for tile in g.wdisk(rival_city.1, 1) {
        g.players[0].explored.remove(&tile);
    }
    assert_eq!(
        AdvancedAi::land_fog_within_a_walk(&g, 0, LAND_EYE_MIN_FOG),
        0
    );
    // An island of fog: the strait around it is charted water.
    for tile in &ring {
        g.map.tiles.get_mut(tile).unwrap().owner_city = None;
    }
    for tile in g.wdisk(rival_city.1, 2) {
        if g.wdist(tile, rival_city.1) == 2 {
            g.map.tiles.get_mut(&tile).unwrap().terrain = name!("coast");
        }
    }
    assert_eq!(
        AdvancedAi::land_fog_within_a_walk(&g, 0, LAND_EYE_MIN_FOG),
        0
    );
}

#[cfg(any())]
fn the_claim_spares_soldiers_and_settlers_and_waits_out_its_gap() {
    let (mut g, ours) = board();
    let plan = plan(&g);
    for (cid, unit) in ours.iter().zip(["warrior", "settler", "warrior"]) {
        g.cities.get_mut(cid).unwrap().queue = vec![Item::Unit {
            unit: Name::new(unit),
        }];
    }
    let mut ai = seat();
    ai.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(
        scout_heads(&g, &ours),
        0,
        "no soldier or Settler is displaced"
    );

    let monument = Item::Building {
        building: name!("monument"),
    };
    g.cities.get_mut(&ours[1]).unwrap().queue = vec![monument.clone()];
    ai.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&ours[1]].queue.first(),
        Some(&scout()),
        "the one routine queue takes it"
    );

    // That Scout is lost at once. The next comes a gap later, not sooner.
    let gap = g.standard_duration(LAND_EYE_CLAIM_GAP_STANDARD);
    for cid in &ours {
        g.cities.get_mut(cid).unwrap().queue = vec![monument.clone()];
    }
    g.turn += gap - 1;
    ai.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 0, "inside the gap");
    g.turn += 1;
    ai.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 1, "a gap later");
    assert_eq!(g.players[0].counters["land_eye_claims"], 2);
}

/// A Religion seat's Holy Site chain is its own, claimed earlier in the same
/// turn. The eye leaves a founder's Shrine; a Science seat on the same board
/// has no such claim.
#[cfg(any())]
fn a_religion_seats_faith_building_keeps_its_queue() {
    let (mut g, ours) = board();
    let plan = plan(&g);
    let shrine = Item::Building {
        building: name!("shrine"),
    };
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].techs.insert(name!("astrology"));
    for cid in &ours {
        crate::game::install_test_district(&mut g, *cid, "holy_site");
        let city = g.cities.get_mut(cid).unwrap();
        city.pressure.insert("Buddhism".into(), 500.0);
        city.queue = vec![shrine.clone()];
    }
    let mut founder = AdvancedAi::targeting(VictoryTarget::Religion);
    founder.skip_opening_book();
    founder.enable_recon_replacement();
    founder.enable_religion_seat_builds_holy_sites();
    assert!(
        founder.religion_seat_faith_building_reserved(&g, 0, ours[0], &plan, &shrine),
        "fixture: the founder's claim keeps this Shrine"
    );
    founder.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(
        scout_heads(&g, &ours),
        0,
        "every queue holds the founder's Shrine"
    );
    // The chain is spared whichever faith gene placed it.
    founder.religion_seat_builds_holy_sites = false;
    founder.claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 0);

    seat().claim_queue_for_the_missing_land_eye(&mut g, 0, &plan);
    assert_eq!(scout_heads(&g, &ours), 1, "no claim keeps a Science seat's");
}

/// The capital holds a Scout at its head while one Scout stands: the second
/// eye of a three-city empire, which the governor prices at -2,000.
fn second_eye() -> (Game, StrategicPlan, u32) {
    let (mut g, ours) = board();
    g.spawn_test_unit("scout", 0, at(10, 10));
    let capital = ours[0];
    for city in g.cities.values_mut() {
        city.buildings.push(name!("granary"));
    }
    g.players[0]
        .techs
        .extend([name!("pottery"), name!("writing")]);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        capital,
        crate::rules::Yields {
            production: 10.0,
            ..Default::default()
        },
    );
    g.cities.get_mut(&capital).unwrap().queue.clear();
    g.apply(
        0,
        &Action::Produce {
            city: capital,
            item: scout(),
        },
    )
    .unwrap();
    for unit in g.units.values_mut() {
        unit.moves_left = 0.0;
    }
    let plan = plan(&g);
    (g, plan, capital)
}

#[cfg(any())]
fn the_hold_is_the_missing_eye_in_a_safe_city_and_nothing_else() {
    let (g, plan, capital) = second_eye();
    let ai = seat();
    assert!(ai.missing_land_eye_holds(&g, 0, capital, &plan, &scout()));
    assert!(!ai.missing_land_eye_holds(
        &g,
        0,
        capital,
        &plan,
        &Item::Building {
            building: name!("monument")
        }
    ));
    let mut off = seat();
    off.disable_recon_replacement();
    assert!(!off.missing_land_eye_holds(&g, 0, capital, &plan, &scout()));

    // Defence comes first.
    let mut threatened = plan.clone();
    threatened.threatened_city = Some(capital);
    assert!(!ai.missing_land_eye_holds(&g, 0, capital, &threatened, &scout()));
    let mut attacked = g.clone();
    attacked.cities.get_mut(&capital).unwrap().last_attacked = attacked.turn - 2;
    assert!(!ai.missing_land_eye_holds(&attacked, 0, capital, &plan, &scout()));

    // A whole arm releases it: the second Scout arrived another way.
    let mut whole = g.clone();
    whole.spawn_test_unit("scout", 0, at(11, 10));
    assert!(!ai.missing_land_eye_holds(&whole, 0, capital, &plan, &scout()));

    // An eye too far off is the governor's to keep or drop (055216Z, turn
    // 72: a 37.5-turn Skirmisher).
    let mut slow = g.clone();
    let production = slow.city_yields(capital).production;
    std::sync::Arc::make_mut(&mut slow.observed_city_yield_adjustments)
        .get_mut(&capital)
        .unwrap()
        .production += 0.5 - production;
    assert!(
        AdvancedAi::land_eye_launch_turns(&slow, 0, capital, &scout())
            > f64::from(slow.standard_duration(LAND_EYE_MAX_STANDARD))
    );
    assert!(!ai.missing_land_eye_holds(&slow, 0, capital, &plan, &scout()));
}

#[cfg(any())]
fn only_as_many_queues_hold_as_eyes_are_missing() {
    let (mut g, plan, capital) = second_eye();
    let ai = seat();
    // A second city queues a Scout too: one eye is missing, so one holds,
    // the lower city id.
    let other = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != capital)
        .unwrap();
    g.cities.get_mut(&other).unwrap().queue = vec![scout()];
    let holds = [capital, other].map(|cid| ai.missing_land_eye_holds(&g, 0, cid, &plan, &scout()));
    assert_eq!(
        holds,
        [capital < other, other < capital],
        "the lower city holds the one missing eye"
    );
}

/// 002226Z: 38 claims, 37 displaced. The claimed Scout has no production
/// in it and reads -2,000 beside a Monument or a Campus.
#[cfg(any())]
fn the_claimed_scout_survives_the_governor() {
    let (base, plan, capital) = second_eye();
    assert_eq!(base.item_invested_production(capital, &scout()), 0.0);
    for on in [false, true] {
        let mut g = base.clone();
        let mut ai = seat();
        if !on {
            ai.disable_recon_replacement();
        }
        ai.advanced_production(&mut g, 0, &plan);
        assert_eq!(
            g.cities[&capital].queue.first() == Some(&scout()),
            on,
            "the repair keeps the Scout the governor would overwrite"
        );
    }
}

#[cfg(any())]
fn recovery_and_urgent_queues_stop_land_recon_while_frozen_keeps_parity() {
    let (base, ours) = board();
    let capital = ours[0];
    let mut recovery = plan(&base);
    recovery.strategy = GrandStrategy::Recovery;

    // Under plays_planning_rules(), Recovery stops idle land recon,
    // working-queue claims, and missing_land_eye_holds (Game 4 p2 t217-221).
    let mut idle_recovery = base.clone();
    for cid in &ours {
        idle_recovery.cities.get_mut(cid).unwrap().queue.clear();
    }
    let live = seat();
    live.reserve_idle_land_recon(&mut idle_recovery, 0, &recovery);
    assert_eq!(
        scout_heads(&idle_recovery, &ours),
        0,
        "planning seat does not start idle land recon during Recovery"
    );

    let mut frozen_idle = base.clone();
    for cid in &ours {
        frozen_idle.cities.get_mut(cid).unwrap().queue.clear();
    }
    let mut frozen = seat();
    frozen.set_rival_rules_frozen();
    frozen.reserve_idle_land_recon(&mut frozen_idle, 0, &recovery);
    assert_eq!(
        scout_heads(&frozen_idle, &ours),
        1,
        "frozen rival keeps legacy Recovery parity on reserve_idle_land_recon"
    );

    let mut claim_recovery = base.clone();
    let mut live_claim = seat();
    live_claim.claim_queue_for_the_missing_land_eye(&mut claim_recovery, 0, &recovery);
    assert_eq!(
        scout_heads(&claim_recovery, &ours),
        0,
        "planning seat does not claim a working queue for land recon during Recovery"
    );

    let (hold_game, mut hold_plan, hold_cap) = second_eye();
    hold_plan.strategy = GrandStrategy::Recovery;
    assert!(
        !live.missing_land_eye_holds(&hold_game, 0, hold_cap, &hold_plan, &scout()),
        "planning seat releases a land eye head during Recovery"
    );
    assert!(
        frozen.missing_land_eye_holds(&hold_game, 0, hold_cap, &hold_plan, &scout()),
        "frozen rival keeps legacy hold parity during Recovery"
    );

    // Near-done heads are spared by claim_queue_for_the_missing_land_eye.
    let mut urgent = base.clone();
    urgent.players[0].civ = "Gran Colombia".to_string();
    urgent.players[0].techs.insert(name!("pottery"));
    let granary = Item::Building {
        building: name!("granary"),
    };
    let granary_cost = urgent.item_cost_for_city(0, capital, &granary);
    for cid in &ours {
        let city = urgent.cities.get_mut(cid).unwrap();
        city.buildings.clear();
        city.queue = vec![granary.clone()];
        city.production_progress.insert(
            Game::item_progress_key(&granary),
            (granary_cost - 1.0).max(0.0),
        );
    }
    urgent.board_written();
    let mut near_done_ai = seat();
    near_done_ai.enable_near_done_work_finishes();
    let urgent_plan = plan(&urgent);
    for cid in &ours {
        assert!(
            near_done_ai.near_done_head_holds(&urgent, 0, *cid, &urgent_plan, &granary),
            "fixture: city {cid} holds near-done Granary"
        );
    }
    near_done_ai.claim_queue_for_the_missing_land_eye(&mut urgent, 0, &urgent_plan);
    assert_eq!(
        scout_heads(&urgent, &ours),
        0,
        "near-done heads are not displaced for a land scout"
    );

    // Clear queues except pillaged Campus on capital so idle land recon skips capital.
    let mut repair = base.clone();
    repair.players[0].techs.insert(name!("writing"));
    for cid in &ours {
        repair.cities.get_mut(cid).unwrap().queue.clear();
    }
    let cap_pos = repair.cities[&capital].pos;
    let site = repair
        .nbrs(cap_pos)
        .into_iter()
        .find(|p| {
            repair
                .map
                .get(*p)
                .is_some_and(|t| t.owner_city == Some(capital))
        })
        .expect("capital owns a ring-1 tile");
    repair
        .cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(name!("campus"), site);
    let tile = repair.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(name!("campus"));
    tile.pillaged = true;
    repair.board_written();
    let mut repair_ai = seat();
    repair_ai.enable_pillaged_districts_repair_first();
    let repair_plan = plan(&repair);
    repair_ai.reserve_idle_land_recon(&mut repair, 0, &repair_plan);
    assert!(
        repair.cities[&capital].queue.is_empty(),
        "idle land recon skips a city with a ready pillaged repair"
    );
}
