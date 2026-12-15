use super::*;

/// Two majors who have met: our founded capital (population 4) building a
/// Monument, the rival's city 9-12 tiles off, every unit removed, everything
/// within nine tiles in sight, Archery and Masonry known. Returns the game
/// and our capital.
fn board() -> (Game, u32) {
    board_with_majors(2)
}

fn board_with_majors(majors: usize) -> (Game, u32) {
    let mut game = Game::new_full(majors, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital");
    for pid in 0..majors {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (9..=12).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, sites[0], None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.turn = 40;
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    game.players[0].techs.extend([
        crate::name!("animal_husbandry"),
        crate::name!("archery"),
        crate::name!("mining"),
        crate::name!("masonry"),
    ]);
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 4;
    city.queue = vec![monument()];
    city.production = 0.0;
    (game, capital)
}

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn archer() -> Item {
    Item::Unit {
        unit: crate::name!("archer"),
    }
}

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

/// A land tile exactly `gap` tiles from the capital not yet holding a unit.
fn ground(game: &Game, capital: u32, gap: i32) -> Pos {
    let home = game.cities[&capital].pos;
    let mut tiles: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, home) == gap
                && !game.rules.is_water(tile)
                && !game.units.values().any(|unit| unit.pos == **pos)
        })
        .map(|(pos, _)| *pos)
        .collect();
    tiles.sort();
    tiles[0]
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_threatened_capital_trains_its_shooters();
    ai
}

fn head(game: &Game, capital: u32) -> Option<Item> {
    game.cities[&capital].queue.first().cloned()
}

#[cfg(any())]
fn an_enemy_soldier_at_the_door_puts_a_shooter_at_the_head() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    let ai = armed();
    assert_eq!(
        ai.claim_threatened_capital_shooters(&mut game, 0),
        Some(archer())
    );
    assert_eq!(head(&game, capital), Some(archer()));
}

#[cfg(any())]
fn the_gene_off_leaves_the_queue_alone() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    let ai = AdvancedAi::new();
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
    assert_eq!(head(&game, capital), Some(monument()));
}

#[cfg(any())]
fn a_soldier_at_peace_or_a_barbarian_does_not_arm_it() {
    let (mut game, capital) = board();
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    let ai = armed();
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
    assert_eq!(head(&game, capital), Some(monument()));

    let (mut game, capital) = board();
    let barbarian = game
        .players
        .iter()
        .find(|player| player.is_barbarian)
        .map(|player| player.id);
    if let Some(barbarian) = barbarian {
        let at = ground(&game, capital, 1);
        game.spawn_unit("warrior", barbarian, at);
        assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
        assert_eq!(head(&game, capital), Some(monument()));
    }
}

#[cfg(any())]
fn a_soldier_four_tiles_out_waits_but_an_engine_there_arms_it() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 4);
    game.spawn_unit("warrior", 1, at);
    let ai = armed();
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);

    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 4);
    game.spawn_unit("catapult", 1, at);
    assert_eq!(
        ai.claim_threatened_capital_shooters(&mut game, 0),
        Some(archer())
    );
}

#[cfg(any())]
fn three_shooters_at_home_turn_the_head_to_the_walls() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    for gap in [0, 1, 2] {
        let at = if gap == 0 {
            game.cities[&capital].pos
        } else {
            ground(&game, capital, gap)
        };
        game.spawn_test_unit("archer", 0, at);
    }
    assert_eq!(AdvancedAi::capital_shooters_near(&game, 0, capital), 3);
    let ai = armed();
    assert_eq!(
        ai.claim_threatened_capital_shooters(&mut game, 0),
        Some(walls())
    );
    assert_eq!(head(&game, capital), Some(walls()));
}

#[cfg(any())]
fn a_head_that_finishes_this_turn_or_already_answers_is_kept() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    let cost = game.item_cost_for_city(0, capital, &monument());
    game.cities.get_mut(&capital).unwrap().production = cost - 0.5;
    let ai = armed();
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
    assert_eq!(head(&game, capital), Some(monument()));

    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    game.cities.get_mut(&capital).unwrap().queue = vec![walls()];
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
    assert_eq!(head(&game, capital), Some(walls()));
}

#[cfg(any())]
fn the_claim_holds_three_turns_after_the_party_steps_back() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    let warrior = game.spawn_unit("warrior", 1, at);
    let mut ai = armed();
    ai.remember_threatened_capital(&game, 0);
    assert_eq!(ai.threatened_capital_seen, Some(40));
    let away = ground(&game, capital, 6);
    game.units.get_mut(&warrior).unwrap().pos = away;
    game.turn = 40 + THREAT_HOLD_TURNS;
    ai.remember_threatened_capital(&game, 0);
    assert_eq!(
        ai.claim_threatened_capital_shooters(&mut game, 0),
        Some(archer())
    );

    game.cities.get_mut(&capital).unwrap().queue = vec![monument()];
    game.turn = 41 + THREAT_HOLD_TURNS;
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
    assert_eq!(head(&game, capital), Some(monument()));
}

fn native_three_seat_siege() -> (Game, u32, Item) {
    let (mut g, cid) = board_with_majors(3);
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Pangaea;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    for kind in ["warrior", "heavy_chariot"] {
        let tile = ground(&g, cid, 2);
        g.spawn_test_unit(kind, 1, tile);
    }
    let tile = ground(&g, cid, 1);
    g.spawn_test_unit("archer", 0, tile);
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![settler.clone()];
    for (item, turns) in [
        (&settler, 5.0),
        (&archer(), 2.0),
        (&monument(), 3.0),
        (&walls(), 3.0),
    ] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(item),
                crate::game::HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(turns),
                },
            );
    }
    (g, cid, settler)
}

#[cfg(any())]
fn native_invasion_banks_the_slow_settler_for_one_short_shooter() {
    let (mut g, cid, settler) = native_three_seat_siege();
    g.cities.get_mut(&cid).unwrap().production = 20.0;
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(ai.native_short_reserve_shooter(&g, 0, cid), Some(archer()));
    assert_eq!(
        ai.claim_threatened_capital_shooters(&mut g, 0),
        Some(archer())
    );
    assert_eq!(head(&g, cid), Some(archer()));
    assert!(g.item_invested_production(cid, &settler) > 0.0);
}

#[cfg(any())]
fn native_short_reserve_keeps_near_finished_work_and_fortifications() {
    let (mut g, cid, settler) = native_three_seat_siege();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let items = Arc::make_mut(&mut g.host_buildable).get_mut(&cid).unwrap();
    items
        .get_mut(&Game::production_block_key(&settler))
        .unwrap()
        .turns = Some(1.0);
    assert_eq!(ai.claim_threatened_capital_shooters(&mut g, 0), None);
    g.cities.get_mut(&cid).unwrap().queue = vec![walls()];
    assert_eq!(ai.claim_threatened_capital_shooters(&mut g, 0), None);
    assert_eq!(head(&g, cid), Some(walls()));
}

#[cfg(any())]
fn native_reserve_does_not_chase_a_lone_soldier_or_add_a_third_ready_shooter() {
    let (mut g, cid, _) = native_three_seat_siege();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let tile = ground(&g, cid, 1);
    let next = g.spawn_test_unit("archer", 0, tile);
    assert_eq!(ai.claim_threatened_capital_shooters(&mut g, 0), None);
    g.remove_unit(next);
    let enemy = g.player_unit_ids(1)[0];
    g.remove_unit(enemy);
    assert_eq!(ai.claim_threatened_capital_shooters(&mut g, 0), None);
}

fn native_continents_breach() -> (Game, u32, [u32; 2]) {
    let (mut g, cid) = board_with_majors(6);
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.turn = 54;
    g.at_war.insert((0, 1));
    let pos = ground(&g, cid, 1);
    let taker = g.spawn_test_unit("man_at_arms", 1, pos);
    let pos = ground(&g, cid, 2);
    let support = g.spawn_test_unit("archer", 1, pos);
    let pos = ground(&g, cid, 1);
    let wounded = g.spawn_test_unit("archer", 0, pos);
    g.units.get_mut(&wounded).unwrap().hp = 45;
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    g.cities.get_mut(&cid).unwrap().production = 14.0;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 100);
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 90.0), (1, 360.0)]);
    for (item, turns) in [(monument(), 2.0), (archer(), 3.0), (walls(), 4.0)] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(30.0),
                    turns: Some(turns),
                },
            );
    }
    (g, cid, [taker, support])
}

#[cfg(any())]
fn native_continents_stock_policy_banks_one_routine_capital_head_only() {
    let (mut g, cid, _) = native_continents_breach();
    let site = ground(&g, cid, 5);
    let second = g.place_city(0, site, None);
    g.cities.get_mut(&second).unwrap().queue.push(monument());
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let observed = ai.observed_native_continents_shooter(&g, 0);
    assert_eq!(observed, Some((cid, archer())));
    assert!(ai.claim_native_continents_shooter(&mut g, 0, observed));
    assert_eq!(head(&g, cid), Some(archer()));
    assert_eq!(g.item_invested_production(cid, &monument()), 14.0);
    assert_eq!(head(&g, second), Some(monument()));
}

#[cfg(any())]
fn native_continents_short_build_needs_a_real_same_major_capture_group() {
    let (g, cid, [taker, support]) = native_continents_breach();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    for case in ["hidden", "peace", "retired", "separate", "far", "weak"] {
        let mut test = g.clone();
        match case {
            "hidden" => {
                Arc::make_mut(&mut test.host_observed).remove(&g.units[&support].pos);
            }
            "peace" => {
                test.at_war.clear();
            }
            "retired" => {
                test.units.get_mut(&taker).unwrap().hp = 59;
            }
            "separate" => {
                let pos = test.units[&support].pos;
                test.remove_unit(support);
                test.spawn_test_unit("archer", 2, pos);
                test.at_war.insert((0, 2));
                Arc::make_mut(&mut test.observed_military_power).insert(2, 350.0);
            }
            "far" => {
                let pos = ground(&test, cid, 2);
                test.remove_unit(taker);
                test.spawn_test_unit("man_at_arms", 1, pos);
            }
            "weak" => {
                Arc::make_mut(&mut test.observed_military_power).insert(1, 120.0);
            }
            _ => unreachable!(),
        }
        assert_eq!(
            ai.observed_native_continents_shooter(&test, 0),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn native_continents_uses_the_observed_queue_and_preserves_later_defense() {
    let (mut g, cid, _) = native_continents_breach();
    let ai = AdvancedAi::new();
    let key = Game::production_block_key(&monument());
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&key)
        .unwrap()
        .turns = Some(1.0);
    let observed = ai.observed_native_continents_shooter(&g, 0);
    assert!(observed.is_none());
    g.cities.get_mut(&cid).unwrap().queue.clear();
    assert!(!ai.claim_native_continents_shooter(&mut g, 0, observed));
    let observed = ai.observed_native_continents_shooter(&g, 0);
    assert!(observed.is_some());
    g.cities.get_mut(&cid).unwrap().queue.push(walls());
    assert!(!ai.claim_native_continents_shooter(&mut g, 0, observed));
    assert_eq!(head(&g, cid), Some(walls()));
}

#[cfg(any())]
fn native_continents_no_quote_no_wall_or_two_healthy_shooters_leave_the_queue() {
    let (g, cid, _) = native_continents_breach();
    let ai = AdvancedAi::new();
    for case in [
        "slow",
        "unquoted",
        "breached",
        "other map",
        "healthy",
        "unobserved",
    ] {
        let mut test = g.clone();
        let menu = Arc::make_mut(&mut test.host_buildable)
            .get_mut(&cid)
            .unwrap();
        let key = Game::production_block_key(&archer());
        match case {
            "slow" => menu.get_mut(&key).unwrap().turns = Some(4.0),
            "unquoted" => menu.get_mut(&key).unwrap().turns = None,
            "breached" => test.cities.get_mut(&cid).unwrap().wall_hp = 70,
            "other map" => test.map_script = crate::setup::MapScript::Pangaea,
            "healthy" => {
                for _ in 0..2 {
                    let pos = ground(&test, cid, 2);
                    test.spawn_test_unit("archer", 0, pos);
                }
            }
            "unobserved" => test.host_observed = Arc::new(Default::default()),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.observed_native_continents_shooter(&test, 0),
            None,
            "{case}"
        );
    }
}

fn native_continents_idle_capital_under_a_later_siege() -> (Game, AdvancedAi, u32, Item) {
    let (mut g, cid, [_taker, support]) = native_continents_breach();
    g.turn = 109;
    g.cities.get_mut(&cid).unwrap().queue.clear();
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    let pos = g.units[&support].pos;
    g.remove_unit(support);
    g.spawn_test_unit("line_infantry", 1, pos);
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 612.0), (1, 1010.0)]);
    let crossbow = Item::Unit {
        unit: crate::name!("crossbowman"),
    };
    g.players[0].techs.insert(crate::name!("machinery"));
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .insert(
            Game::production_block_key(&crossbow),
            crate::game::HostMenuEntry {
                cost: Some(90.0),
                turns: Some(2.0),
            },
        );
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Culture),
        cid,
        crossbow,
    )
}

#[cfg(any())]
fn later_native_capital_claims_a_fast_shooter_ahead_of_new_economic_work() {
    for planned in ["campus", "trader"] {
        let (mut g, ai, cid, crossbow) = native_continents_idle_capital_under_a_later_siege();
        let observed = ai.observed_native_continents_shooter(&g, 0);
        assert_eq!(observed, Some((cid, crossbow.clone())));
        let pos = ground(&g, cid, 2);
        let economy = if planned == "campus" {
            Item::District {
                district: crate::name!("campus"),
                pos,
            }
        } else {
            Item::Unit {
                unit: crate::name!("trader"),
            }
        };
        g.cities.get_mut(&cid).unwrap().queue.push(economy);
        assert!(ai.claim_native_continents_shooter(&mut g, 0, observed));
        assert_eq!(head(&g, cid), Some(crossbow));
    }
}

#[cfg(any())]
fn later_native_capital_needs_an_idle_host_two_takers_and_a_short_quote() {
    let (g, ai, cid, crossbow) = native_continents_idle_capital_under_a_later_siege();
    for keep in [
        "already started",
        "too slow",
        "one taker",
        "weak",
        "breached",
    ] {
        let mut other = g.clone();
        match keep {
            "already started" => {
                other.cities.get_mut(&cid).unwrap().queue.push(Item::Unit {
                    unit: crate::name!("trader"),
                });
            }
            "too slow" => {
                Arc::make_mut(&mut other.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&crossbow))
                    .unwrap()
                    .turns = Some(3.0);
            }
            "one taker" => {
                let id = other
                    .player_unit_ids(1)
                    .into_iter()
                    .find(|id| other.units[id].kind.as_str() == "line_infantry")
                    .unwrap();
                other.units.get_mut(&id).unwrap().hp = 59;
            }
            "weak" => {
                Arc::make_mut(&mut other.observed_military_power).insert(1, 900.0);
            }
            "breached" => other.cities.get_mut(&cid).unwrap().wall_hp = 70,
            _ => unreachable!(),
        }
        assert!(
            ai.observed_native_continents_shooter(&other, 0).is_none(),
            "{keep}"
        );
    }
    let mut other = g;
    let observed = ai.observed_native_continents_shooter(&other, 0);
    assert!(observed.is_some());
    other.cities.get_mut(&cid).unwrap().queue.push(walls());
    assert!(!ai.claim_native_continents_shooter(&mut other, 0, observed));
}
