use super::*;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

#[cfg(any())]
fn culture_releases_first_campus_claims_after_its_tourism_technologies() {
    let (mut game, ranked) = campus_less_empire(95_121, 1);
    all_queue(&mut game, &ranked, &unit("knight"));
    for tech in ["flight", "radio", "computers"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let campus = BasicAi::first_campus_item(&game, 0, ranked[0]).unwrap();
    assert!(game.can_produce(0, ranked[0], &campus));
    for version_two in [false, true] {
        let mut ai = armed();
        ai.victory_target = Some(VictoryTarget::Culture);
        if version_two {
            ai.enable_science_campus_and_library_pass_the_claims();
        }
        let mut other = game.clone();
        let plan = ai.assess(&other, 0);
        assert!(ai
            .free_slot_campus_item(&other, 0, ranked[0], &plan)
            .is_none());
        ai.claim_free_slot_campus(&mut other, 0, &plan);
        assert!(ranked
            .iter()
            .all(|cid| head(&other, *cid) == Some(unit("knight"))));
        other.cities.get_mut(&ranked[0]).unwrap().queue = vec![campus.clone()];
        assert!(!ai.free_slot_campus_holds(&other, 0, ranked[0], &plan, &campus));
        assert!(other.can_produce(0, ranked[0], &campus));
    }
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_science_campus_and_library_pass_the_claims();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

/// Six Emperor cities of four citizens with Writing in hand, production 40
/// down to 10, and no district but the centre: every city has a free slot
/// and can build its first Campus. Ranked quickest first.
fn campus_less_empire(seed: u64, players: usize) -> (Game, Vec<u32>) {
    let mut game = Game::new_full(
        players,
        44,
        26,
        crate::rng::fixture_seed("FREESLOTCAMPUS", seed),
        250,
        0,
        false,
    );
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    while game.player_city_ids(0).len() < 6 {
        let pos = game
            .map
            .tiles
            .values()
            .filter(|tile| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && tile.owner_city.is_none()
                    && tile.district.is_none()
                    && tile.wonder.is_none()
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, tile.pos) >= 5)
                    && game
                        .cities
                        .values()
                        .any(|city| game.wdist(city.pos, tile.pos) <= 8)
            })
            .map(|tile| tile.pos)
            .min()
            .expect("room for six cities");
        game.found_city_for(0, pos, None);
    }
    for player in 0..players {
        for unit in game.player_unit_ids(player) {
            game.remove_unit(unit);
        }
    }
    game.game_speed = GameSpeed::Online;
    game.turn = 50;
    game.difficulty = "emperor".to_string();
    game.players[0].gold = 200.0;
    game.players[0].gold_per_turn = 5.0;
    for tech in ["pottery", "writing", "mining", "bronze_working", "archery"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let cities = game.player_city_ids(0);
    for (rank, cid) in cities.iter().enumerate() {
        game.cities.get_mut(cid).unwrap().pop = 4;
        Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            *cid,
            Yields {
                production: 40.0 - 6.0 * rank as f64,
                ..Default::default()
            },
        );
        Arc::make_mut(&mut game.observed_city_amenity_adjustments).insert(*cid, 3);
    }
    for cid in &cities {
        let housing = game.city_housing(&game.cities[cid]);
        Arc::make_mut(&mut game.observed_city_housing_adjustments).insert(*cid, 8.0 - housing);
    }
    let mut ranked = cities;
    ranked.sort_by(|a, b| {
        game.city_yields(*b)
            .production
            .total_cmp(&game.city_yields(*a).production)
            .then(a.cmp(b))
    });
    for cid in &ranked {
        assert!(
            BasicAi::first_campus_item(&game, 0, *cid).is_some(),
            "fixture: the first Campus is buildable"
        );
    }
    (game, ranked)
}

fn all_queue(game: &mut Game, cities: &[u32], item: &Item) {
    for cid in cities {
        game.cities.get_mut(cid).unwrap().queue = vec![item.clone()];
    }
}

/// A Settler and Walls at the head keep their queue.
#[cfg(any())]
fn a_settler_and_walls_keep_their_queue() {
    for item in [unit("settler"), building("walls")] {
        let (mut game, ranked) = campus_less_empire(95_103, 1);
        all_queue(&mut game, &ranked, &item);
        let ai = armed();
        let plan = ai.assess(&game, 0);
        ai.claim_free_slot_campus(&mut game, 0, &plan);
        assert!(
            ranked
                .iter()
                .all(|cid| head(&game, *cid) == Some(item.clone())),
            "{item:?} is never displaced"
        );
    }
}

/// A city of two citizens keeps its slot: the claim needs three.
#[cfg(any())]
fn a_small_city_keeps_its_slot() {
    let (mut game, ranked) = campus_less_empire(95_106, 1);
    all_queue(&mut game, &ranked, &unit("knight"));
    for cid in &ranked {
        game.cities.get_mut(cid).unwrap().pop = FREE_SLOT_CAMPUS_MIN_POP - 1;
    }
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_free_slot_campus(&mut game, 0, &plan);
    assert!(ranked
        .iter()
        .all(|cid| head(&game, *cid) == Some(unit("knight"))));
}

/// At war with a major the military unit keeps its queue.
#[cfg(any())]
fn at_war_a_unit_keeps_its_queue() {
    let (mut game, ranked) = campus_less_empire(95_106, 2);
    all_queue(&mut game, &ranked, &unit("knight"));
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_free_slot_campus(&mut game, 0, &plan);
    assert!(ranked
        .iter()
        .all(|cid| head(&game, *cid) == Some(unit("knight"))));
}

fn korean_settler_and_short_campus_with_cities(
    count: usize,
) -> (Game, AdvancedAi, u32, StrategicPlan, Item) {
    let mut game = Game::new_full(2, 32, 20, 95_210, 250, 0, false);
    game.units.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = true;
        tile.resource = None;
    }
    game.players[0].civ = "Korea".to_string();
    for tech in ["pottery", "writing", "mining", "masonry", "bronze_working"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    let cities: Vec<_> = [(5, 5), (15, 5), (25, 5)]
        .into_iter()
        .take(count)
        .map(|pos| game.found_city_for(0, pos, None))
        .collect();
    game.game_speed = GameSpeed::Online;
    game.turn = 20;
    for &cid in &cities {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 5;
        city.production = 0.0;
        city.queue = vec![building("walls")];
        let production = game.city_yields(cid).production;
        Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            cid,
            Yields {
                production: 11.0 - production,
                ..Default::default()
            },
        );
    }
    let cid = cities[usize::from(count > 1)];
    game.cities.get_mut(&cid).unwrap().queue = vec![unit("settler")];
    game.cities.get_mut(&cid).unwrap().production = 20.0;
    let home = game.cities[&cities[0]].pos;
    game.spawn_unit("settler", 0, home);
    let campus = BasicAi::first_campus_item(&game, 0, cid).expect("legal first Seowon");
    assert!(matches!(&campus, Item::District { district, .. } if *district == "seowon"));
    for (item, cost, turns) in [
        (campus.clone(), 28.0, 3.0),
        (unit("settler"), 85.0, 6.0),
        // The other-civilization control must also have a legal cheap Campus.
        (
            Item::District {
                district: crate::name!("campus"),
                pos: home,
            },
            56.0,
            3.0,
        ),
    ] {
        Arc::make_mut(&mut game.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: Some(cost),
                    turns: Some(turns),
                },
            );
    }
    let mut ai = AdvancedAi::new();
    ai.enable_science_campus_and_library_pass_the_claims();
    ai.enable_early_settler_floor();
    ai.victory_target = Some(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: game.turn,
    };
    assert!(ai.early_settler_floor_holds(&game, 0, cid, &plan));
    assert!(ai.free_slot_campus_item(&game, 0, cid, &plan).is_some());
    (game, ai, cid, plan, campus)
}

#[cfg(any())]
fn the_first_city_keeps_its_settler_even_with_a_short_native_seowon_quote() {
    let (mut game, ai, cid, plan, _) = korean_settler_and_short_campus_with_cities(1);
    ai.claim_free_slot_campus(&mut game, 0, &plan);
    assert_eq!(head(&game, cid), Some(unit("settler")));
}

#[cfg(any())]
fn free_slot_campus_skips_near_done_head_and_keeps_frozen_parity() {
    let (mut game, ranked) = campus_less_empire(95_130, 1);
    game.players[0].techs.insert(Name::new("ballistics"));
    let cannon = unit("field_cannon");
    all_queue(&mut game, &ranked, &cannon);
    let fastest = ranked[0];
    let second = ranked[1];
    let cost = game.item_cost_for_city(0, fastest, &cannon);
    let prod = game.city_yields(fastest).production.max(1.0);
    // ~1.5 turns remaining: >1 turn so `capped_aqueduct_may_defer` admits it,
    // <=2.0 turns with invested production so `near-done-work-finishes` would
    // immediately restore it and waste the 1/turn free-slot Campus claim.
    game.cities.get_mut(&fastest).unwrap().production = (cost - 1.5 * prod).max(1.0);
    game.board_written();

    let mut ai = armed();
    ai.victory_target = Some(VictoryTarget::Science);
    ai.enable_near_done_work_finishes();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.near_done_head_holds(&game, 0, fastest, &plan, &cannon),
        "fixture: fastest city holds a near-done Field Cannon"
    );

    let mut live_g = game.clone();
    assert!(ai.claim_one_free_slot_campus(&mut live_g, 0, &plan));
    assert_eq!(
        head(&live_g, fastest),
        Some(cannon.clone()),
        "free-slot Campus skips the near-done head instead of ping-ponging with near-done-work-finishes"
    );
    assert!(
        matches!(
            head(&live_g, second),
            Some(Item::District { district, .. }) if live_g.district_family(district) == "campus"
        ),
        "empire's 1/turn free-slot Campus routes cleanly to the second-fastest city"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    assert!(frozen.claim_one_free_slot_campus(&mut frozen_g, 0, &plan));
    assert!(
        matches!(
            head(&frozen_g, fastest),
            Some(Item::District { district, .. }) if frozen_g.district_family(district) == "campus"
        ),
        "frozen rival chair preserves pre-fix selection"
    );
}
