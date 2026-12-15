use super::super::*;

pub(super) fn siege_gap_case() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(2, 40, 26, 79_301, 500, 0, false);
    g.current = 0;
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let home = g.player_city_ids(0)[0];
    let target = g.player_city_ids(1)[0];
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let pos = g.cities[&home].pos;
    for kind in ["warrior", "warrior", "archer", "archer"] {
        g.spawn_unit(kind, 0, pos);
    }
    g.spawn_unit("builder", 0, pos);
    g.players[0]
        .techs
        .extend(["archery", "masonry", "engineering"].map(crate::name::Name::new));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 30.0;
    g.cities.get_mut(&target).unwrap().wall_hp = 200;
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("medieval_walls"));
    g.turn = 125;
    g.at_war.insert((0, 1));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, home, target)
}

fn native_opening_with_a_finishing_near_queue() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let (mut g, mut ai, plan, idle, target) = siege_gap_case();
    g.at_war.clear();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Pangaea;
    g.difficulty = "deity".to_string();
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    let objective = g.cities[&target].pos;
    let near_pos = g
        .wdisk(objective, 4)
        .into_iter()
        .find(|p| g.wdist(*p, objective) == 4 && g.map.get(*p).is_some() && g.city_at(*p).is_none())
        .unwrap();
    g.map.tiles.get_mut(&near_pos).unwrap().terrain = crate::name!("grassland");
    let near = g.place_city(0, near_pos, None);
    g.host_observed = Arc::new(g.wdisk(objective, 6).into_iter().collect());
    g.cities.get_mut(&target).unwrap().wall_hp = 400;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(target, 400);
    // A setup civilization can receive a free Monument on founding. Use a
    // Granary so both real production legality and the mock quotes agree.
    g.players[0].techs.insert(crate::name!("pottery"));
    let paid = Item::Building {
        building: crate::name!("granary"),
    };
    let catapult = Item::Unit {
        unit: crate::name!("catapult"),
    };
    g.cities.get_mut(&near).unwrap().queue = vec![paid.clone()];
    g.cities.get_mut(&near).unwrap().production = 20.0;
    let catapult_key = Game::production_block_key(&catapult);
    let paid_key = Game::production_block_key(&paid);
    let quote = |turns| crate::game::HostMenuEntry {
        cost: None,
        turns: Some(turns),
    };
    g.host_buildable = Arc::new(BTreeMap::from([
        (
            idle,
            BTreeMap::from([
                (catapult_key.clone(), quote(64.0)),
                (paid_key.clone(), quote(17.0)),
            ]),
        ),
        (
            near,
            BTreeMap::from([(catapult_key, quote(4.0)), (paid_key, quote(1.0))]),
        ),
    ]));
    assert!(g.can_produce(0, idle, &paid));
    assert!(!g.cities[&near].buildings.contains(&crate::name!("granary")));
    ai.enable_breaker_before_the_war();
    (g, ai, plan, idle, near)
}

#[cfg(any())]
fn a_native_campaign_waits_for_the_next_turns_faster_siege_queue() {
    let (mut g, ai, plan, idle, near) = native_opening_with_a_finishing_near_queue();
    let paid = g.cities[&near].queue.clone();
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan),
        None
    );
    assert_eq!(g.cities[&idle].queue, paid, "the distant town develops");
    assert_eq!(g.cities[&near].queue, paid);
    assert_eq!(g.cities[&near].production, 20.0);

    g.turn += 1;
    g.cities.get_mut(&near).unwrap().queue.clear();
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan),
        Some((
            near,
            Item::Unit {
                unit: crate::name!("catapult")
            }
        ))
    );
}

#[cfg(any())]
fn a_slow_idle_gun_stays_an_option_without_a_native_finishing_quote_or_during_war() {
    let (g, ai, plan, idle, near) = native_opening_with_a_finishing_near_queue();
    let paid = &g.cities[&near].queue[0];
    let mut unquoted = g.clone();
    Arc::make_mut(&mut unquoted.host_buildable)
        .get_mut(&near)
        .unwrap()
        .get_mut(&Game::production_block_key(paid))
        .unwrap()
        .turns = None;
    let mut late = g.clone();
    Arc::make_mut(&mut late.host_buildable)
        .get_mut(&near)
        .unwrap()
        .get_mut(&Game::production_block_key(paid))
        .unwrap()
        .turns = Some(4.0);
    let mut no_local_investment = g.clone();
    Arc::make_mut(&mut no_local_investment.host_buildable)
        .get_mut(&idle)
        .unwrap()
        .remove(&Game::production_block_key(paid));
    let mut slow_local_investment = g.clone();
    Arc::make_mut(&mut slow_local_investment.host_buildable)
        .get_mut(&idle)
        .unwrap()
        .get_mut(&Game::production_block_key(paid))
        .unwrap()
        .turns = Some(34.0);
    let mut war = g.clone();
    war.at_war.insert((0, 1));
    let threatened = StrategicPlan {
        threatened_city: Some(near),
        ..plan.clone()
    };
    for (mut board, plan) in [
        (unquoted, &plan),
        (late, &plan),
        (no_local_investment, &plan),
        (slow_local_investment, &plan),
        (war, &plan),
        (g, &threatened),
    ] {
        assert_eq!(
            ai.reserve_delegated_domination_siege(&mut board, 0, plan),
            Some((
                idle,
                Item::Unit {
                    unit: crate::name!("catapult")
                }
            ))
        );
    }
}

#[cfg(any())]
fn a_losing_native_duel_releases_a_distant_offensive_siege_queue() {
    let (mut game, ai, mut plan, home, target) = siege_gap_case();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    let home_pos = game.cities[&home].pos;
    std::sync::Arc::make_mut(&mut game.host_observed).insert(home_pos);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 540.0);
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&home).unwrap().queue = vec![builder.clone()];
    let catapult = Item::Unit {
        unit: crate::name!("catapult"),
    };
    let arrival = ai.production_build_turns(&game, 0, home, &catapult)
        + ai.breaker_march_turns(
            game.wdist(home_pos, game.cities[&target].pos),
            game.rules.units[crate::name!("catapult")].moves,
        );
    assert!(arrival > super::SUPPLY_DISPLACE_ARRIVAL && arrival <= 30.0);
    let mut safe = game.clone();
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut safe, 0, &plan),
        Some((home, catapult.clone())),
        "a stronger rival without a home threat does not block the campaign"
    );

    plan.strategy = GrandStrategy::Recovery;
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut game, 0, &plan),
        None
    );
    assert_eq!(game.cities[&home].queue, vec![builder]);

    let mut near = game.clone();
    let assault_pos = near
        .wdisk(home_pos, 4)
        .into_iter()
        .find(|pos| near.wdist(home_pos, *pos) == 4 && near.map.get(*pos).is_some())
        .expect("an adjacent capital approach on the fixture board");
    near.cities.get_mut(&target).unwrap().pos = assault_pos;
    std::sync::Arc::make_mut(&mut near.host_buildable)
        .entry(home)
        .or_default()
        .insert(
            Game::production_block_key(&catapult),
            crate::game::HostMenuEntry {
                turns: Some(8.0),
                ..Default::default()
            },
        );
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut near, 0, &plan),
        Some((home, catapult.clone())),
        "a quoted counter-siege at the ten-turn limit remains available"
    );

    let mut ordinary = game.clone();
    ordinary.victory_conditions = crate::game::VictoryConditions::parse("domination").unwrap();
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut ordinary, 0, &plan),
        Some((home, catapult.clone())),
        "other victory settings keep the existing queue policy"
    );

    let mut holding = game;
    let moderate_rival = 1.33 * holding.military_power(0);
    std::sync::Arc::make_mut(&mut holding.observed_military_power).insert(1, moderate_rival);
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut holding, 0, &plan),
        Some((home, catapult)),
        "Recovery against a moderately stronger rival still permits an offensive reservation"
    );
}

#[cfg(any())]
fn a_full_army_can_add_missing_siege_for_medieval_walls() {
    let (mut g, mut ai, plan, home, _) = siege_gap_case();
    let catapult = Item::Unit {
        unit: crate::name!("catapult"),
    };
    assert!(g.can_produce(0, home, &catapult));
    let counts = ai.counts(&g, 0);
    assert!(ai.production_value(&g, 0, home, &catapult, &plan, &counts) > 0.0);
    for kind in ["warrior", "archer"] {
        assert_eq!(
            ai.production_value(
                &g,
                0,
                home,
                &Item::Unit {
                    unit: crate::name::Name::new(kind)
                },
                &plan,
                &counts
            ),
            -2_000.0
        );
    }
    ai.advanced_production(&mut g, 0, &plan, false);
    assert_eq!(g.cities[&home].queue.first(), Some(&catapult));
}

#[cfg(any())]
fn delegated_domination_reserves_one_real_wall_breaker() {
    let (mut g, mut ai, plan, home, target) = siege_gap_case();
    ai.enable_lane_delegates_production_2();
    assert!(ai.lane_delegates_now(Some(VictoryTarget::Domination), true));
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_some());
    assert_eq!(
        g.cities[&home].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("catapult"),
        })
    );
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "the queued gun closes the reservation"
    );

    g.cities.get_mut(&home).unwrap().queue.clear();
    let gun = g.spawn_unit("catapult", 0, g.cities[&home].pos);
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "a fielded gun also closes it"
    );
    g.remove_unit(gun);
    g.cities.get_mut(&target).unwrap().wall_hp = 0;
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_none());
    g.cities.get_mut(&target).unwrap().wall_hp = 100;
    g.at_war.clear();
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_none());
}

/// Cree knew Masonry when the open-capital war began on turn 113 and raised
/// walls five turns later. Waiting for the first wall before ordering a gun
/// left the only assault body exposed while the gun marched to the front.
#[cfg(any())]
fn delegated_domination_reserves_a_gun_before_a_known_masonry_enemy_raises_walls() {
    let (mut g, ai, plan, home, target) = siege_gap_case();
    g.cities.get_mut(&target).unwrap().wall_hp = 0;
    g.cities.get_mut(&target).unwrap().hp = 194;
    g.players[1].techs.insert(crate::name!("masonry"));
    let gun = Item::Unit {
        unit: crate::name!("catapult"),
    };
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan),
        Some((home, gun.clone()))
    );
    assert_eq!(g.cities[&home].queue.first(), Some(&gun));
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_none());

    g.cities.get_mut(&home).unwrap().queue.clear();
    g.cities.get_mut(&target).unwrap().hp = 100;
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "an open city already near capture needs its melee body"
    );
    g.cities.get_mut(&target).unwrap().hp = 194;
    g.players[1].techs.remove(&crate::name!("masonry"));
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "an opponent unable to build walls does not need a gun"
    );
    g.players[1].techs.insert(crate::name!("masonry"));
    g.at_war.clear();
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "a prospective war does not interrupt production"
    );
}

/// On `civvis-20260929T003923Z` turn 146, every productive city had just
/// started a routine queue, so the delegated reservation picked a new
/// one-production city and forecast 144 turns for a bombard. A fresh trader
/// or building costs no production to defer; an invested or military queue
/// still owns its city.
#[cfg(any())]
fn delegated_siege_uses_a_fast_fresh_queue_before_a_hundred_turn_idle_city() {
    let (mut g, ai, plan, home, target) = siege_gap_case();
    let home_pos = g.cities[&home].pos;
    let target_pos = g.cities[&target].pos;
    let remote_pos = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            g.wdist(**pos, home_pos) >= 6
                && g.wdist(**pos, target_pos) >= 6
                && g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .next()
        .expect("a remote land site");
    let remote = g.found_city_for(0, remote_pos, None);
    let routine = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: routine.clone(),
        },
    )
    .expect("the capital can start a builder");
    assert_eq!(g.item_invested_production(home, &routine), 0.0);
    for (cid, production) in [(home, 25.0), (remote, 1.0)] {
        let before = g.city_yields(cid).production;
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
            .entry(cid)
            .or_default()
            .production += production - before;
    }
    let gun = Item::Unit {
        unit: crate::name!("catapult"),
    };
    assert!(g.can_produce(0, home, &gun) && g.can_produce(0, remote, &gun));
    let fast_arrival = ai.production_build_turns(&g, 0, home, &gun)
        + f64::from(g.wdist(home_pos, target_pos)) / g.rules.units[&crate::name!("catapult")].moves;
    let slow_arrival = ai.production_build_turns(&g, 0, remote, &gun)
        + f64::from(g.wdist(remote_pos, target_pos))
            / g.rules.units[&crate::name!("catapult")].moves;
    assert!(fast_arrival <= 30.0 && slow_arrival >= fast_arrival * 1.5 + 8.0);

    let mut invested = g.clone();
    invested.cities.get_mut(&home).unwrap().production = 10.0;
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut invested, 0, &plan),
        Some((remote, gun.clone())),
        "invested work keeps the capital's queue"
    );
    let mut military = g.clone();
    military.cities.get_mut(&home).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("archer"),
    }];
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut military, 0, &plan),
        Some((remote, gun.clone())),
        "an active military queue is not displaced"
    );
    let mut walls = g.clone();
    walls.cities.get_mut(&home).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut walls, 0, &plan),
        Some((remote, gun.clone())),
        "a city's wall order is not displaced"
    );
    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan),
        Some((home, gun.clone())),
        "the fresh routine queue yields to the timely siege gun"
    );
    assert_eq!(g.cities[&home].queue.first(), Some(&gun));
}

/// The first gun in the live Stavanger war was queued in six-production
/// Guayaquil. New technology kept upgrading its unfinished queue while a
/// productive capital cycled through short routine builds. A second gun that
/// can reach the walls much sooner is useful even though one is queued.
#[cfg(any())]
fn delegated_siege_adds_a_fast_second_gun_when_the_first_is_late() {
    let (mut g, ai, plan, home, target) = siege_gap_case();
    let home_pos = g.cities[&home].pos;
    let target_pos = g.cities[&target].pos;
    let slow_pos = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            g.wdist(**pos, home_pos) >= 6
                && g.wdist(**pos, target_pos) >= 6
                && g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .next()
        .expect("a remote land site");
    let slow = g.found_city_for(0, slow_pos, None);
    for (cid, production) in [(home, 50.0), (slow, 2.0)] {
        let before = g.city_yields(cid).production;
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
            .entry(cid)
            .or_default()
            .production += production - before;
    }
    let gun = Item::Unit {
        unit: crate::name!("catapult"),
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.apply(
        0,
        &Action::Produce {
            city: slow,
            item: gun.clone(),
        },
    )
    .unwrap();
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: builder,
        },
    )
    .unwrap();
    let speed = g.rules.units[&crate::name!("catapult")].moves;
    let fast_arrival = ai.production_build_turns(&g, 0, home, &gun)
        + f64::from(g.wdist(home_pos, target_pos)) / speed;
    let slow_arrival = ai.production_build_turns(&g, 0, slow, &gun)
        + f64::from(g.wdist(slow_pos, target_pos)) / speed;
    assert!(fast_arrival <= 20.0 && slow_arrival >= fast_arrival * 1.5 + 8.0);
    assert_eq!(ai.counts(&g, 0).siege, 1);

    assert_eq!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan),
        Some((home, gun.clone()))
    );
    assert_eq!(g.cities[&slow].queue.first(), Some(&gun));
    assert_eq!(g.cities[&home].queue.first(), Some(&gun));
    assert_eq!(ai.counts(&g, 0).siege, 2);
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_none());
}

#[cfg(any())]
fn delegated_domination_reserves_another_gun_when_the_first_cannot_breach() {
    let (mut g, mut ai, plan, home, target) = siege_gap_case();
    ai.enable_lane_delegates_production_2();
    ai.enable_siege_positive_damage_budget();
    let pos = g.cities[&target].pos;
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("renaissance_walls"));
    g.cities.get_mut(&target).unwrap().wall_hp = 300;
    g.spawn_unit("modern_armor", 1, pos);
    let gun = g.spawn_unit("catapult", 0, (pos.0 - 2, pos.1));
    let taker = g.spawn_unit("swordsman", 0, (pos.0 - 1, pos.1));
    let (finish, endurance) = ai
        .conversion_siege_budget(&g, 0, target, &[gun, taker])
        .expect("the active siege is visible");
    assert!(finish > endurance * 0.8);
    assert_eq!(ai.counts(&g, 0).siege, 1);
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_some());
    assert!(matches!(
        g.cities[&home].queue.first(),
        Some(Item::Unit { unit }) if g.rules.units[unit].siege
    ));
}

#[cfg(any())]
fn delegated_siege_reservation_survives_an_appointed_war_plan() {
    let (mut g, mut ai, plan, home, target) = siege_gap_case();
    ai.enable_lane_delegates_production_2();
    ai.war_plan = Some(WarPlan {
        target_player: 1,
        objective_city: target,
        breakthrough_tech: crate::name!("engineering"),
        assault_unit: crate::name!("catapult"),
        predecessor: None,
        breach_unit: None,
        estimated_research_turns: 0,
        estimated_production_turns: 3,
        estimated_upgrade_gold: 0.0,
        estimated_march_turns: 2,
        phase: WarPhase::Strike,
        appointed_turn: g.turn - 5,
        tech_turn: Some(g.turn - 4),
        declared_turn: Some(g.turn - 3),
        last_reviewed_turn: g.turn,
        recovery_assessments: 0,
    });

    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_some());
    assert_eq!(
        g.cities[&home].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("catapult"),
        })
    );
}

#[cfg(any())]
fn invested_wall_breaker_survives_a_later_city_order_unless_defense_claims_it() {
    let (mut g, ai, plan, home, target) = siege_gap_case();
    let catapult = Item::Unit {
        unit: crate::name!("catapult"),
    };
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    g.cities.get_mut(&target).unwrap().wall_hp = 0;
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: catapult.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&home).unwrap().production = 60.0;
    let claim = ai.invested_wall_breaker_queues(&g, 0, &plan);
    assert_eq!(claim, vec![(home, catapult.clone())]);

    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: warrior.clone(),
        },
    )
    .unwrap();
    let mut defending = g.clone();
    ai.restore_wall_breaker_queues(
        &mut defending,
        0,
        &plan,
        &claim,
        Some(&(home, warrior.clone())),
    );
    assert_eq!(defending.cities[&home].queue.first(), Some(&warrior));

    ai.restore_wall_breaker_queues(&mut g, 0, &plan, &claim, None);
    assert_eq!(g.cities[&home].queue.first(), Some(&catapult));
    assert_eq!(g.cities[&home].production, 60.0);

    g.at_war.clear();
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: warrior.clone(),
        },
    )
    .unwrap();
    ai.restore_wall_breaker_queues(&mut g, 0, &plan, &claim, None);
    assert_eq!(g.cities[&home].queue.first(), Some(&warrior));
}

#[cfg(any())]
fn fresh_delegated_siege_reservation_survives_the_same_pass() {
    let (mut g, ai, plan, home, _) = siege_gap_case();
    let claim = ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .unwrap();
    assert_eq!(claim.0, home);
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: Item::Unit {
                unit: crate::name!("warrior"),
            },
        },
    )
    .unwrap();
    ai.restore_wall_breaker_queues(&mut g, 0, &plan, std::slice::from_ref(&claim), None);
    assert_eq!(g.cities[&home].queue.first(), Some(&claim.1));
}

#[cfg(any())]
fn an_existing_or_queued_siege_unit_closes_the_composition_exception() {
    for queued in [false, true] {
        let (mut g, ai, plan, home, _) = siege_gap_case();
        let item = Item::Unit {
            unit: crate::name!("catapult"),
        };
        if queued {
            g.cities.get_mut(&home).unwrap().queue.push(item.clone());
        } else {
            g.spawn_unit("catapult", 0, g.cities[&home].pos);
        }
        let counts = ai.counts(&g, 0);
        assert_eq!(counts.siege, 1);
        assert_eq!(
            ai.production_value(&g, 0, home, &item, &plan, &counts),
            -2_000.0
        );
    }
}

#[cfg(any())]
fn peaceful_wall_free_and_disabled_domination_plans_keep_the_army_ceiling() {
    for case in 0..3 {
        let (mut g, ai, plan, home, target) = siege_gap_case();
        match case {
            0 => g.at_war.clear(),
            1 => g.cities.get_mut(&target).unwrap().wall_hp = 0,
            _ => g.victory_conditions.domination = false,
        }
        assert_eq!(
            ai.production_value(
                &g,
                0,
                home,
                &Item::Unit {
                    unit: crate::name!("catapult")
                },
                &plan,
                &ai.counts(&g, 0)
            ),
            -2_000.0
        );
    }
}

/// See `HEAVY_WALL_SIEGE_CAP`: three guns that cannot breach Renaissance
/// Walls in time close the ordinary shortfall reservation; the gene keeps
/// reserving against heavy walls, and never past its own cap.
#[cfg(any())]
fn a_train_that_cannot_breach_heavy_walls_keeps_reserving_guns() {
    use super::{HEAVY_WALL_HP, HEAVY_WALL_SIEGE_CAP, SHORTFALL_SIEGE_CAP};
    let case = || {
        let (mut g, mut ai, plan, home, target) = siege_gap_case();
        ai.enable_lane_delegates_production_2();
        ai.enable_siege_positive_damage_budget();
        let pos = g.cities[&target].pos;
        g.cities
            .get_mut(&target)
            .unwrap()
            .buildings
            .push(crate::name!("renaissance_walls"));
        g.cities.get_mut(&target).unwrap().wall_hp = 300;
        g.spawn_unit("modern_armor", 1, pos);
        let mut force = vec![g.spawn_unit("swordsman", 0, (pos.0 - 1, pos.1))];
        for offset in 0..3 {
            force.push(g.spawn_unit("catapult", 0, (pos.0 - 2, pos.1 + offset - 1)));
        }
        (g, ai, plan, home, target, force)
    };
    let (mut g, ai, plan, _, target, force) = case();
    assert!(g.city_max_wall_hp(&g.cities[&target]) >= HEAVY_WALL_HP);
    let (finish, endurance) = ai
        .conversion_siege_budget(&g, 0, target, &force)
        .expect("the active siege is visible");
    assert!(finish > endurance * 0.8, "{finish} against {endurance}");
    assert_eq!(ai.counts(&g, 0).siege, SHORTFALL_SIEGE_CAP);
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "the ordinary cap is spent"
    );

    let (mut g, mut ai, plan, home, _, _) = case();
    ai.enable_siege_train_scales_with_walls();
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_some());
    assert!(matches!(
        g.cities[&home].queue.first(),
        Some(Item::Unit { unit }) if g.rules.units[unit].siege
    ));

    let (mut g, mut ai, plan, _, target, _) = case();
    ai.enable_siege_train_scales_with_walls();
    let pos = g.cities[&target].pos;
    for offset in 0..2 {
        g.spawn_unit("catapult", 0, (pos.0 - 3, pos.1 + offset));
    }
    assert_eq!(ai.counts(&g, 0).siege, HEAVY_WALL_SIEGE_CAP);
    assert!(
        ai.reserve_delegated_domination_siege(&mut g, 0, &plan)
            .is_none(),
        "the heavy-wall cap is spent too"
    );
}

/// See `breaker_war_with`: under `breaker-before-the-war` the first wall
/// breaker is reserved for the planned walled target before the war opens.
#[cfg(any())]
fn the_first_breaker_is_reserved_while_the_army_stages() {
    for gene in [false, true] {
        let (mut g, mut ai, plan, home, _) = siege_gap_case();
        g.at_war.clear();
        ai.enable_lane_delegates_production_2();
        if gene {
            ai.enable_breaker_before_the_war();
        }
        let reserved = ai.reserve_delegated_domination_siege(&mut g, 0, &plan);
        assert_eq!(reserved.is_some(), gene, "gene {gene}");
        if gene {
            assert_eq!(
                g.cities[&home].queue.first(),
                Some(&Item::Unit {
                    unit: crate::name!("catapult"),
                })
            );
        }
    }
    // A rival the plan does not target gets no gun at peace.
    let (mut g, mut ai, mut plan, _, _) = siege_gap_case();
    g.at_war.clear();
    ai.enable_lane_delegates_production_2();
    ai.enable_breaker_before_the_war();
    plan.strategy = GrandStrategy::Expansion;
    assert!(ai
        .reserve_delegated_domination_siege(&mut g, 0, &plan)
        .is_none());
}

/// See `SUPPLY_WALL_HP`: under `breaker-supply-scales` a high-walled target
/// takes a second gun while one already stands, the strongest buildable.
#[cfg(any())]
fn a_high_walled_target_is_supplied_with_guns_in_parallel() {
    for gene in [false, true] {
        let (mut g, mut ai, plan, home, target) = siege_gap_case();
        ai.enable_lane_delegates_production_2();
        if gene {
            ai.enable_breaker_supply_scales();
        }
        g.players[0]
            .techs
            .insert(crate::name::Name::new("military_engineering"));
        assert!(g.city_max_wall_hp(&g.cities[&target]) >= super::SUPPLY_WALL_HP);
        // One gun already in the field.
        g.spawn_unit("catapult", 0, g.cities[&home].pos);
        let reserved = ai.reserve_delegated_domination_siege(&mut g, 0, &plan);
        assert_eq!(reserved.is_some(), gene, "gene {gene}");
        if gene {
            assert_eq!(
                g.cities[&home].queue.first(),
                Some(&Item::Unit {
                    unit: crate::name!("trebuchet"),
                }),
                "the strongest gun the city can build"
            );
        }
    }
}

/// See `SUPPLY_STRENGTH_WINDOW`: under `breaker-supply-scales-2` a
/// high-walled original capital takes a second gun while one already
/// stands; a high-walled town does not.
#[cfg(any())]
fn version_two_supplies_only_a_capital_in_parallel() {
    for capital in [false, true] {
        let (mut g, mut ai, plan, _home, target) = siege_gap_case();
        ai.enable_lane_delegates_production_2();
        ai.enable_breaker_supply_scales_2();
        g.players[0]
            .techs
            .insert(crate::name::Name::new("military_engineering"));
        g.cities.get_mut(&target).unwrap().is_capital = capital;
        assert!(g.city_max_wall_hp(&g.cities[&target]) >= super::SUPPLY_WALL_HP);
        let home = g.player_city_ids(0)[0];
        g.spawn_unit("catapult", 0, g.cities[&home].pos);
        let reserved = ai.reserve_delegated_domination_siege(&mut g, 0, &plan);
        assert_eq!(reserved.is_some(), capital, "capital {capital}");
    }
}

/// `breaker-reads-the-march`: a gun's road is priced at the share of its
/// movement live guns closed on their siege (0.4), so a fast city's longer
/// road no longer reads cheaper than a nearer city's slower build.
#[cfg(any())]
fn the_breaker_road_is_priced_at_the_measured_march() {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(ai.breaker_march_turns(13, 2.0), 6.5, "off: full movement");
    ai.enable_breaker_reads_the_march();
    assert!((ai.breaker_march_turns(13, 2.0) - 16.25).abs() < 1e-9);
    assert!((ai.breaker_march_turns(7, 2.0) - 8.75).abs() < 1e-9);
    // A near city building in 8 turns against a far one building in 4: at
    // full movement the far gun reads sooner (10.5 against 11.5), at the
    // measured march the near one does (16.75 against 20.25).
    let near = 8.0 + ai.breaker_march_turns(7, 2.0);
    let far = 4.0 + ai.breaker_march_turns(13, 2.0);
    assert!(near < far, "{near} against {far}");
    // Movement under one is read as one, as before.
    assert!((ai.breaker_march_turns(4, 0.0) - 10.0).abs() < 1e-9);
}

/// `housing-bound-city-builds-its-granary`: the breaker reservation does not
/// take a housing-bound city's fresh Granary for its gun under the gene; with
/// the gene off it does (live Emperor G204, civvis-20261006T065830Z t110:
/// "Caracas gives its fresh granary queue to the siege gun", twice). A city
/// with room to grow still yields its fresh Granary.
#[cfg(any())]
fn a_housing_bound_citys_fresh_granary_is_not_given_to_the_siege_gun_under_the_gene() {
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    let gun = Item::Unit {
        unit: crate::name!("catapult"),
    };
    // The capital (25 Production) has just queued its Granary; a remote
    // one-Production city is idle; the walled target needs a breaker.
    let case = |housing_bound: bool| {
        let (mut g, _, plan, home, target) = siege_gap_case();
        let home_pos = g.cities[&home].pos;
        let target_pos = g.cities[&target].pos;
        let remote_pos = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                g.wdist(**pos, home_pos) >= 6
                    && g.wdist(**pos, target_pos) >= 6
                    && g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .next()
            .expect("a remote land site");
        let remote = g.found_city_for(0, remote_pos, None);
        g.players[0].techs.insert(crate::name!("pottery"));
        let housing = g.city_housing(&g.cities[&home]);
        g.cities.get_mut(&home).unwrap().pop = if housing_bound {
            housing.floor() as i32
        } else {
            1
        };
        assert_eq!(
            (g.cities[&home].pop as f64) + 1.0 >= housing,
            housing_bound,
            "fixture: housing {housing}"
        );
        g.apply(
            0,
            &Action::Produce {
                city: home,
                item: granary.clone(),
            },
        )
        .expect("the capital can start its Granary");
        assert_eq!(g.item_invested_production(home, &granary), 0.0);
        for (cid, production) in [(home, 25.0), (remote, 1.0)] {
            let before = g.city_yields(cid).production;
            std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
                .entry(cid)
                .or_default()
                .production += production - before;
        }
        (g, plan, home, remote)
    };
    let reserve = |g: &mut Game, plan: &StrategicPlan, gene: bool| {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        if gene {
            ai.enable_housing_bound_city_builds_its_granary();
        }
        ai.reserve_delegated_domination_siege(g, 0, plan)
    };

    let (mut off, plan, home, _) = case(true);
    assert_eq!(
        reserve(&mut off, &plan, false),
        Some((home, gun.clone())),
        "off: the fresh Granary yields to the timely siege gun"
    );
    let (mut on, plan, home, remote) = case(true);
    assert_eq!(
        reserve(&mut on, &plan, true),
        Some((remote, gun.clone())),
        "on: the gun goes to the slow idle city"
    );
    assert_eq!(on.cities[&home].queue.first(), Some(&granary));

    let (mut roomy, plan, home, _) = case(false);
    assert_eq!(
        reserve(&mut roomy, &plan, true),
        Some((home, gun)),
        "room to grow: the fresh Granary is routine again"
    );
}

/// `breaker-spares-the-backlog-builder`: the breaker reservation does not
/// take the Builder `backlog-builder-takes-the-queue` set at the head while
/// the worked backlog still wants it; with the gene off it does (live
/// Immortal civvis-20261104T204728Z t154-182: "Bogota trains a Builder for
/// the worked backlog" then "gives its fresh builder queue to the siege gun"
/// every turn, two Catapults built while 12 worked tiles stood unimproved).
/// Once the backlog is covered the fresh Builder is routine again.
#[cfg(any())]
fn the_backlog_builder_is_not_given_to_the_siege_gun_under_the_gene() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let gun = Item::Unit {
        unit: crate::name!("catapult"),
    };
    // The capital (25 Production) has just queued the backlog's Builder; a
    // remote one-Production city is idle; both work bare hills a Mine would
    // improve; no Builder stands afield; the walled target needs a breaker.
    let case = |covered: bool| {
        let (mut g, _, plan, home, target) = siege_gap_case();
        for uid in g.player_unit_ids(0) {
            if g.units[&uid].kind == "builder" {
                g.remove_unit(uid);
            }
        }
        let home_pos = g.cities[&home].pos;
        let target_pos = g.cities[&target].pos;
        let remote_pos = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                g.wdist(**pos, home_pos) >= 6
                    && g.wdist(**pos, target_pos) >= 6
                    && g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
            })
            .map(|(pos, _)| *pos)
            .next()
            .expect("a remote land site");
        let remote = g.found_city_for(0, remote_pos, None);
        g.players[0].techs.insert(crate::name!("mining"));
        for cid in [home, remote] {
            let center = g.cities[&cid].pos;
            for position in g.cities[&cid].owned_tiles.iter().copied() {
                if position == center || g.map.tiles[&position].district.is_some() {
                    continue;
                }
                let tile = g.map.tiles.get_mut(&position).unwrap();
                tile.terrain = crate::name!("grassland");
                tile.hills = true;
                tile.feature = None;
                tile.resource = None;
                tile.improvement = None;
            }
            g.cities.get_mut(&cid).unwrap().pop = 4;
        }
        if covered {
            // Two Builders afield cover the eight worked hills.
            for _ in 0..2 {
                g.spawn_unit("builder", 0, home_pos);
            }
        }
        g.apply(
            0,
            &Action::Produce {
                city: home,
                item: builder.clone(),
            },
        )
        .expect("the capital can start its Builder");
        assert_eq!(g.item_invested_production(home, &builder), 0.0);
        assert!(
            crate::ai::BasicAi::unimproved_worked_tiles(&g, 0) >= 4,
            "fixture: a worked backlog"
        );
        for (cid, production) in [(home, 25.0), (remote, 1.0)] {
            let before = g.city_yields(cid).production;
            std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
                .entry(cid)
                .or_default()
                .production += production - before;
        }
        (g, plan, home, remote)
    };
    let reserve = |g: &mut Game, plan: &StrategicPlan, gene: bool| {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.enable_builders_cover_the_worked_backlog();
        ai.enable_backlog_builder_takes_the_queue();
        if gene {
            ai.enable_breaker_spares_the_backlog_builder();
        }
        ai.reserve_delegated_domination_siege(g, 0, plan)
    };

    let (mut off, plan, home, _) = case(false);
    assert_eq!(
        reserve(&mut off, &plan, false),
        Some((home, gun.clone())),
        "off: the fresh backlog Builder yields to the timely siege gun"
    );
    let (mut on, plan, home, remote) = case(false);
    assert_eq!(
        reserve(&mut on, &plan, true),
        Some((remote, gun.clone())),
        "on: the gun goes to the slow idle city"
    );
    assert_eq!(on.cities[&home].queue.first(), Some(&builder));

    let (mut covered, plan, home, _) = case(true);
    assert_eq!(
        reserve(&mut covered, &plan, true),
        Some((home, gun)),
        "a covered backlog: the fresh Builder is routine again"
    );
}
