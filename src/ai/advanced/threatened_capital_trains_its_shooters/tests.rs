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

#[test]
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

#[test]
fn the_gene_off_leaves_the_queue_alone() {
    let (mut game, capital) = board();
    game.at_war.insert((0, 1));
    let at = ground(&game, capital, 2);
    game.spawn_unit("warrior", 1, at);
    let ai = AdvancedAi::new();
    assert_eq!(ai.claim_threatened_capital_shooters(&mut game, 0), None);
    assert_eq!(head(&game, capital), Some(monument()));
}

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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
