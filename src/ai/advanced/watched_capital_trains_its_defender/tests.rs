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

#[test]
fn native_tomyris_rearms_a_walled_capital_during_the_truce() {
    let (mut g, capital, _, ai) = native_truce();
    assert!(!g.is_at_war(0, 1));
    assert!(!ai.watched_capital_trains_its_defender);
    assert!(g.can_produce(0, capital, &line_infantry()));
    ai.claim_watched_capital_defender(&mut g, 0);
    assert_eq!(head(&g, capital), Some(line_infantry()));
}

#[test]
fn native_truce_claim_leaves_paid_work_and_requires_a_live_modern_threat_and_quote() {
    let (fixture, capital, digger, ai) = native_truce();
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
            "not deity" => g.difficulty = "immortal".into(),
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

/// A 3x neighbour's Warrior seven tiles from the unwalled, ungarrisoned
/// capital and 10 Gold in the bank (no defender to buy): off, the Builder
/// keeps the queue; on, the capital trains a land defender and journals it.
#[test]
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
#[test]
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
