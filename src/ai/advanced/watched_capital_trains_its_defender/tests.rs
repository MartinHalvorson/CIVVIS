use super::*;

/// Two majors who have met: our founded capital (population 3) building a
/// Builder, the rival's city 9-12 tiles off at three times our power, every
/// unit removed and everything within nine tiles of the capital in sight.
fn watched() -> Option<(Game, u32)> {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for pid in [0, 1] {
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
    game.place_city(1, *sites.first()?, None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.cities.get_mut(&capital).unwrap().pop = 3;
    game.turn = 20;
    game.players[0].gold = 10.0;
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    for pos in game.wdisk(home, 3) {
        if pos == home {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
    }
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&capital).unwrap().queue.clear();
    game.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder,
        },
    )
    .ok()?;
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 300.0);
    Some((game, capital))
}

fn power(game: &mut Game, pid: usize, value: f64) {
    Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

/// An empty land tile exactly `gap` tiles from the capital.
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
    ai.enable_watched_capital_trains_its_defender();
    ai
}

fn head(game: &Game, capital: u32) -> Option<Item> {
    game.cities[&capital].queue.first().cloned()
}

fn is_land_soldier(game: &Game, item: &Option<Item>) -> bool {
    matches!(item, Some(Item::Unit { unit }) if game.rules.units.get(unit).is_some_and(|spec|
        spec.class == "military"
            && spec.domain.as_deref().is_none_or(|domain| domain == "land")
            && spec.promotion_class != "recon"))
}

fn line_infantry() -> Item {
    Item::Unit {
        unit: crate::name!("line_infantry"),
    }
}

fn native_truce() -> (Game, u32, u32, AdvancedAi) {
    let (mut game, capital) = watched().unwrap();
    game.difficulty = "deity".into();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.map_script = crate::setup::MapScript::Pangaea;
    game.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    game.turn = 140;
    game.players[0].gold_per_turn = 45.0;
    game.players[0].techs.extend([
        crate::name!("military_science"),
        crate::name!("metal_casting"),
    ]);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 6.0);
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    power(&mut game, 0, 553.0);
    power(&mut game, 1, 1409.0);
    let city = game.cities.get_mut(&capital).unwrap();
    city.wall_hp = 300;
    city.buildings.push(crate::name!("walls"));
    city.production = 0.0;
    city.queue = vec![Item::Building {
        building: crate::name!("amphitheater"),
    }];
    let enemy_tile = ground(&game, capital, 5);
    let digger = game.spawn_test_unit("digger", 1, enemy_tile);
    for (unit, distance) in [("line_infantry", 1), ("musketman", 1), ("bombard", 2)] {
        let at = ground(&game, capital, distance);
        game.spawn_test_unit(unit, 0, at);
    }
    let quotes = Arc::make_mut(&mut game.host_buildable)
        .entry(capital)
        .or_default();
    for (item, price, turns) in [
        (line_infantry(), 160.0, 2.0),
        (
            Item::Unit {
                unit: crate::name!("pike_and_shot"),
            },
            120.0,
            1.0,
        ),
    ] {
        quotes.insert(
            Game::production_block_key(&item),
            crate::game::HostMenuEntry {
                cost: Some(price),
                turns: Some(turns),
            },
        );
    }
    game.replace_host_unit_resource_prices(BTreeMap::from([(
        capital,
        BTreeMap::from([("unit:line_infantry".into(), 2.0)]),
    )]));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_capital_walls_before_the_surprise();
    ai.remember_capital_watch_sightings(&game, 0);
    (game, capital, digger, ai)
}

#[cfg(any())]
fn native_tomyris_rearms_a_walled_capital_during_the_truce() {
    let (mut g, capital, _, ai) = native_truce();
    assert!(!g.is_at_war(0, 1));
    assert!(!ai.watched_capital_trains_its_defender);
    assert!(g.can_produce(0, capital, &line_infantry()));
    ai.claim_watched_capital_defender(&mut g, 0);
    assert_eq!(head(&g, capital), Some(line_infantry()));
}

#[cfg(any())]
fn native_truce_claim_leaves_paid_work_and_requires_a_live_modern_threat_and_quote() {
    let (fixture, capital, digger, base_ai) = native_truce();
    for control in [
        "paid museum",
        "already defending",
        "second modern guard",
        "not visible",
        "friendly",
        "war",
        "not deity",
        "weak rival",
        "missing quote",
        "slow quote",
        "materials absent",
    ] {
        let mut g = fixture.clone();
        let mut ai = base_ai.clone();
        let key = Game::production_block_key(&line_infantry());
        match control {
            "paid museum" => {
                let city = g.cities.get_mut(&capital).unwrap();
                city.queue = vec![Item::Building {
                    building: crate::name!("archaeological_museum"),
                }];
                city.production = 40.0;
            }
            "already defending" => {
                g.cities.get_mut(&capital).unwrap().queue = vec![Item::Building {
                    building: crate::name!("medieval_walls"),
                }];
            }
            "second modern guard" => {
                let at = ground(&g, capital, 1);
                g.spawn_test_unit("line_infantry", 0, at);
            }
            "not visible" => g.remove_unit(digger),
            "friendly" => {
                g.players[1]
                    .observed_diplomatic_state
                    .insert(0, "FRIENDLY".into());
            }
            "war" => {
                g.at_war.insert((0, 1));
            }
            "not deity" => {
                g.difficulty = "immortal".into();
                ai.set_rival_rules_frozen();
            }
            "weak rival" => power(&mut g, 1, 1000.0),
            "missing quote" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&capital)
                    .unwrap()
                    .remove(&key);
            }
            "slow quote" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&capital)
                    .unwrap()
                    .get_mut(&key)
                    .unwrap()
                    .turns = Some(4.0);
            }
            "materials absent" => {
                g.players[0].strategic_resources.clear();
            }
            _ => unreachable!(),
        }
        let before = head(&g, capital);
        ai.claim_watched_capital_defender(&mut g, 0);
        assert_eq!(head(&g, capital), before, "{control}");
    }
}

fn anti_tank_crew() -> Item {
    Item::Unit {
        unit: crate::name!("at_crew"),
    }
}

fn native_armored_truce() -> (Game, u32, u32, AdvancedAi) {
    let (mut g, capital, digger, ai) = native_truce();
    g.remove_unit(digger);
    let home = g.cities[&capital].pos;
    for pos in g.wdisk(home, 7) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
    }
    for tech in g.rules.tech_ancestors["chemistry"].clone() {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(crate::name!("chemistry"));
    power(&mut g, 0, 1140.0);
    power(&mut g, 1, 1930.0);
    Arc::make_mut(&mut g.observed_city_strength).insert(capital, 77.0);
    let near = ground(&g, capital, 5);
    let tank = g.spawn_test_unit("tank", 1, near);
    g.units.get_mut(&tank).unwrap().formation = 2;
    assert!(g.unit_strength(&g.units[&tank], false) >= 100.0);
    let farther = ground(&g, capital, 6);
    let armor = g.spawn_test_unit("modern_armor", 1, farther);
    g.cities.get_mut(&capital).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("builder"),
    }];
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&capital)
        .unwrap()
        .insert(
            Game::production_block_key(&anti_tank_crew()),
            crate::game::HostMenuEntry {
                cost: Some(200.0),
                turns: Some(3.0),
            },
        );
    (g, capital, armor, ai)
}

#[cfg(any())]
fn native_amanitore_trains_a_quoted_counter_before_armor_reaches_its_wall() {
    let (mut g, cid, _, ai) = native_armored_truce();
    assert!(!g.is_at_war(0, 1));
    assert!(ai.capital_watched_major_power(&g, 0).is_none());
    assert!(g.can_produce(0, cid, &anti_tank_crew()));
    ai.claim_watched_capital_defender(&mut g, 0);
    assert_eq!(head(&g, cid), Some(anti_tank_crew()));
}

#[cfg(any())]
fn native_armored_truce_keeps_paid_work_and_does_not_respond_to_an_isolated_tank() {
    let (fixture, cid, armor, ai) = native_armored_truce();
    for control in [
        "one tank",
        "water barrier",
        "paid builder",
        "counter already there",
        "slow quote",
        "friendly",
    ] {
        let mut g = fixture.clone();
        match control {
            "one tank" => g.remove_unit(armor),
            "water barrier" => {
                for pos in g.nbrs(g.cities[&cid].pos) {
                    if let Some(tile) = g.map.tiles.get_mut(&pos) {
                        tile.terrain = crate::name!("coast");
                    }
                }
            }
            "paid builder" => g.cities.get_mut(&cid).unwrap().production = 24.0,
            "counter already there" => {
                let at = ground(&g, cid, 1);
                g.spawn_test_unit("at_crew", 0, at);
            }
            "slow quote" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&cid)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&anti_tank_crew()))
                    .unwrap()
                    .turns = Some(4.0);
            }
            "friendly" => {
                g.players[1]
                    .observed_diplomatic_state
                    .insert(0, "FRIENDLY".into());
            }
            _ => unreachable!(),
        }
        let before = head(&g, cid);
        ai.claim_watched_capital_defender(&mut g, 0);
        assert_eq!(head(&g, cid), before, "{control}");
    }
}

/// A 3x neighbour's Warrior seven tiles from the unwalled, ungarrisoned
/// capital and 10 Gold in the bank (no defender to buy): off, the Builder
/// keeps the queue; on, the capital trains a land defender and journals it.
#[cfg(any())]
fn the_watched_capital_trains_its_defender_over_the_builder() {
    let Some((mut game, capital)) = watched() else {
        panic!("fixture: two majors and a capital building a Builder");
    };
    let at = ground(&game, capital, 7);
    game.spawn_unit("warrior", 1, at);
    let builder = head(&game, capital);
    assert!(
        builder
            == Some(Item::Unit {
                unit: crate::name!("builder")
            }),
        "fixture: the Builder heads the queue"
    );

    let mut off = game.clone();
    let mut stock = AdvancedAi::new();
    stock.remember_capital_watch_sightings(&off, 0);
    stock.claim_watched_capital_defender(&mut off, 0);
    assert_eq!(
        head(&off, capital),
        builder,
        "off: the Builder keeps the queue"
    );

    let mut ai = armed();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.remember_capital_watch_sightings(&game, 0);
    ai.claim_watched_capital_defender(&mut game, 0);
    assert!(
        is_land_soldier(&game, &head(&game, capital)),
        "on: a land defender heads the queue, got {:?}",
        head(&game, capital)
    );
    assert!(
        ai.base
            .journal
            .since(0)
            .thoughts
            .iter()
            .any(|thought| thought
                .detail
                .contains("watched-capital-trains-its-defender:")),
        "the claim is journalled"
    );
}

/// The claim lapses with no sighting, with two of ours at the capital, under
/// the 2.5x bar, and with the Walls standing.
#[cfg(any())]
fn the_claim_lapses_with_a_garrison_walls_a_low_ratio_or_no_sighting() {
    let Some((game, capital)) = watched() else {
        panic!("fixture: two majors and a capital building a Builder");
    };
    let builder = head(&game, capital);

    let mut quiet = game.clone();
    let mut ai = armed();
    ai.remember_capital_watch_sightings(&quiet, 0);
    ai.claim_watched_capital_defender(&mut quiet, 0);
    assert_eq!(head(&quiet, capital), builder, "no sighting: no claim");

    let mut seen = game.clone();
    let at = ground(&seen, capital, 7);
    seen.spawn_unit("warrior", 1, at);
    let mut ai = armed();
    ai.remember_capital_watch_sightings(&seen, 0);

    let mut kept = seen.clone();
    let home = kept.cities[&capital].pos;
    kept.spawn_unit("warrior", 0, home);
    let beside = ground(&kept, capital, 1);
    kept.spawn_unit("warrior", 0, beside);
    ai.claim_watched_capital_defender(&mut kept, 0);
    assert_eq!(head(&kept, capital), builder, "full garrison: no claim");

    let mut low = seen.clone();
    power(&mut low, 1, 240.0);
    ai.claim_watched_capital_defender(&mut low, 0);
    assert_eq!(head(&low, capital), builder, "2.4x: no claim");

    let mut walled = seen.clone();
    walled
        .cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    ai.claim_watched_capital_defender(&mut walled, 0);
    assert_eq!(head(&walled, capital), builder, "walls standing: no claim");

    let mut short = seen.clone();
    ai.claim_watched_capital_defender(&mut short, 0);
    assert!(
        is_land_soldier(&short, &head(&short, capital)),
        "fixture: the same board without them claims"
    );
}

fn maya_statue_screen() -> (Game, u32, Item, Item, u32) {
    let (mut g, capital) = watched().unwrap();
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions = crate::game::VictoryConditions::parse("science,diplomatic").unwrap();
    g.turn = 137;
    g.players[0].dvp = 9;
    g.players[0].techs.insert(crate::name!("metal_casting"));
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "DIPLO_STATE_FRIENDLY".into());
    power(&mut g, 0, 371.0);
    power(&mut g, 1, 597.0);
    Arc::make_mut(&mut g.observed_city_strength).insert(capital, 59.0);
    let here = g.cities[&capital].pos;
    for pos in g.wdisk(here, 5) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    let tank_at = ground(&g, capital, 3);
    let gun_at = ground(&g, capital, 4);
    g.place_city(1, gun_at, None);
    g.spawn_test_unit("tank", 1, tank_at);
    let gun = g.spawn_test_unit("artillery", 1, gun_at);
    let statue = Item::Wonder {
        wonder: crate::name!("statue_of_liberty"),
        pos: g.nbrs(here).into_iter().next().unwrap(),
    };
    let pike = Item::Unit {
        unit: crate::name!("pike_and_shot"),
    };
    let city = g.cities.get_mut(&capital).unwrap();
    city.hp = 200;
    city.wall_hp = 100;
    city.buildings.push(crate::name!("walls"));
    city.queue = vec![statue.clone()];
    city.production = 57.0;
    let menu = Arc::make_mut(&mut g.host_buildable)
        .entry(capital)
        .or_default();
    for (item, cost, turns) in [(&statue, 620.0, 10.0), (&pike, 125.0, 3.0)] {
        menu.insert(
            Game::production_block_key(item),
            crate::game::HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
    }
    (g, capital, statue, pike, gun)
}

#[cfg(any())]
fn native_maya_screens_a_long_statue_quote_without_losing_paid_production() {
    let (mut g, capital, statue, pike, _) = maya_statue_screen();
    assert!(g.can_produce(0, capital, &pike));
    assert!(!g.are_friends(0, 1));
    assert!(armed().screen_native_statue_before_war(&mut g, 0));
    assert_eq!(head(&g, capital), Some(pike));
    assert_eq!(g.item_invested_production(capital, &statue), 57.0);
}

#[cfg(any())]
fn native_maya_screen_does_not_delay_a_safe_statue_or_a_match_point() {
    let (base, capital, statue, pike, gun) = maya_statue_screen();
    for control in [
        "no siege",
        "friendship",
        "match point",
        "short wonder",
        "no quote",
        "ready guard",
        "water approach",
    ] {
        let mut g = base.clone();
        match control {
            "no siege" => g.remove_unit(gun),
            "friendship" => {
                g.players[0].friends_until.insert(1, 145);
            }
            "match point" => g.players[0].dvp = 16,
            "short wonder" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&capital)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&statue))
                    .unwrap()
                    .turns = Some(4.0);
            }
            "no quote" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&capital)
                    .unwrap()
                    .remove(&Game::production_block_key(&pike));
            }
            "ready guard" => {
                let at = ground(&g, capital, 2);
                g.spawn_test_unit("pike_and_shot", 0, at);
            }
            "water approach" => {
                for at in g.nbrs(g.cities[&capital].pos) {
                    g.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("coast");
                }
            }
            _ => unreachable!(),
        }
        assert!(
            !armed().screen_native_statue_before_war(&mut g, 0),
            "{control}"
        );
        assert_eq!(head(&g, capital), Some(statue.clone()), "{control}");
    }
}

/// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
/// dealt a victory this lobby lacks holds no live target. The capital still
/// decides the game.
#[cfg(any())]
fn the_truce_rearms_the_capital_whatever_the_seat_aims_at() {
    let (game, capital, _, mut ai) = native_truce();
    for target in [
        Some(VictoryTarget::Score),
        Some(VictoryTarget::Science),
        None,
    ] {
        ai.victory_target = target;
        let mut g = game.clone();
        ai.claim_watched_capital_defender(&mut g, 0);
        assert_eq!(head(&g, capital), Some(line_infantry()), "{target:?}");
    }
}

#[cfg(any())]
fn planning_rules_truce_rearm_and_statue_screen_work_on_any_map_difficulty_and_rival() {
    let (mut g, cid, _, ai) = native_armored_truce();
    g.difficulty = "emperor".into();
    g.game_speed = crate::setup::GameSpeed::Standard;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions = crate::game::VictoryConditions::default();
    let rival = g.players.len();
    let mut extra = g.players[1].clone();
    extra.id = rival;
    g.players.push(extra);
    g.players[0].met.insert(rival);
    power(&mut g, rival, 1930.0);
    for uid in g.player_unit_ids(1) {
        g.units.get_mut(&uid).unwrap().owner = rival;
    }
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g.clone();
    frozen.claim_watched_capital_defender(&mut frozen_g, 0);
    assert_ne!(head(&frozen_g, cid), Some(anti_tank_crew()));

    ai.claim_watched_capital_defender(&mut g, 0);
    assert_eq!(head(&g, cid), Some(anti_tank_crew()));

    let (mut statue_g, capital, _, pike, _) = maya_statue_screen();
    statue_g.difficulty = "emperor".into();
    statue_g.game_speed = crate::setup::GameSpeed::Standard;
    statue_g.map_script = crate::setup::MapScript::Pangaea;
    let mut frozen_statue = armed();
    frozen_statue.set_rival_rules_frozen();
    assert!(!frozen_statue.screen_native_statue_before_war(&mut statue_g.clone(), 0));
    assert!(armed().screen_native_statue_before_war(&mut statue_g, 0));
    assert_eq!(head(&statue_g, capital), Some(pike));
}
