use super::*;
use crate::ai::advanced::{test_support::opt_in_off_in_both_controllers, GrandStrategy};
use crate::game::{Action, AllianceState};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn board() -> (Game, u32, u32, u32) {
    let mut g = Game::new(3, 24, 16, 914_3565, 250, 0);
    g.game_speed = GameSpeed::Standard;
    for pid in 0..3 {
        let pos = g.units[&g.player_unit_ids(pid)[0]].pos;
        g.found_city_for(pid, pos, None);
    }
    let origin = g.player_city_ids(0)[0];
    let first = g.player_city_ids(1)[0];
    let second = g.player_city_ids(2)[0];
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.turn = 120;
    g.current = 0;
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 5.0;
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let pos = g.cities[&origin]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&origin].pos)
        .unwrap();
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    g.cities
        .get_mut(&origin)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pos);
    let item = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    g.apply(0, &Action::Produce { city: origin, item }).unwrap();
    let production = g.city_yields(origin).production;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        origin,
        Yields {
            production: 30.0 - production,
            ..Yields::default()
        },
    );
    (g, origin, first, second)
}

fn treatment() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_trade_production_to_launch();
    ai
}

fn premium(g: &Game, origin: u32, production: f64) -> f64 {
    treatment().trade_production_to_launch_premium(
        g,
        0,
        Some(origin),
        Yields {
            production,
            ..Yields::default()
        },
    )
}

#[test]
fn launch_trade_is_an_independent_reversible_opt_in() {
    opt_in_off_in_both_controllers("trade-production-to-launch", |ai| {
        ai.trade_production_to_launch
    });
}

#[test]
fn active_launch_changes_the_real_destination_choice() {
    let (mut g, origin, production_dest, gold_dest) = board();
    Arc::make_mut(&mut g.observed_route_options).extend([
        (
            (origin, production_dest),
            Yields {
                production: 4.0,
                ..Yields::default()
            },
        ),
        (
            (origin, gold_dest),
            Yields {
                gold: 12.0,
                ..Yields::default()
            },
        ),
    ]);
    assert!(g.can_establish_trade_route(0, origin, production_dest));
    assert!(g.can_establish_trade_route(0, origin, gold_dest));
    assert_eq!(
        AdvancedAi::legacy()
            .best_trade_route_destination(&g, 0, origin, GrandStrategy::Science)
            .unwrap()
            .1,
        gold_dest
    );
    assert_eq!(
        AdvancedAi::new()
            .best_trade_route_destination(&g, 0, origin, GrandStrategy::Science)
            .unwrap()
            .1,
        production_dest
    );
    assert_eq!(
        treatment()
            .best_trade_route_destination(&g, 0, origin, GrandStrategy::Science)
            .unwrap()
            .1,
        production_dest
    );
    // The same city and route lose the premium as soon as the launch queue ends.
    g.cities.get_mut(&origin).unwrap().queue.clear();
    assert_eq!(
        treatment()
            .best_trade_route_destination(&g, 0, origin, GrandStrategy::Science)
            .unwrap()
            .1,
        gold_dest
    );
}

#[test]
fn timing_uses_invested_work_and_whole_completion_turns() {
    let (mut g, origin, _, _) = board();
    let cost = g.item_cost_for_city(0, origin, &g.cities[&origin].queue[0]);
    assert_eq!(g.city_yields(origin).production, 30.0);
    assert_eq!(
        g.item_prod_mult(0, origin, g.cities[&origin].queue.first()),
        1.0
    );
    g.cities.get_mut(&origin).unwrap().production = cost - 300.0;
    assert_eq!(premium(&g, origin, 4.0), 4.0); // 10 turns -> 9 turns.
    g.cities.get_mut(&origin).unwrap().production = cost - 29.0;
    assert_eq!(premium(&g, origin, 4.0), 0.0); // Both finish next turn.
    g.cities.get_mut(&origin).unwrap().production = cost - 64.0;
    assert_eq!(premium(&g, origin, 4.0), 4.0); // 3 turns -> 2 turns.
    g.game_speed = GameSpeed::Online;
    let cost = g.item_cost_for_city(0, origin, &g.cities[&origin].queue[0]);
    g.cities.get_mut(&origin).unwrap().production = cost - 64.0;
    assert_eq!(premium(&g, origin, 4.0), 4.0 / g.game_speed.scale(1.0));
}

#[test]
fn chosen_production_route_launches_earlier_through_normal_turns() {
    let (mut g, origin, production_dest, gold_dest) = board();
    // Half paid: 450 Production is left, 15 turns of this city's 30.
    let cost = g.item_cost_for_city(0, origin, &g.cities[&origin].queue[0]);
    g.cities.get_mut(&origin).unwrap().production = cost / 2.0;
    let routes = [
        (
            (origin, production_dest),
            Yields {
                production: 4.0,
                ..Yields::default()
            },
        ),
        (
            (origin, gold_dest),
            Yields {
                gold: 12.0,
                ..Yields::default()
            },
        ),
    ];
    Arc::make_mut(&mut g.observed_route_options).extend(routes);
    Arc::make_mut(&mut g.observed_route_yields).extend(routes);
    let uid = g.spawn_unit("trader", 0, g.cities[&origin].pos);
    let launch_turn = |mut game: Game, ai: AdvancedAi, destination: u32| {
        assert!(ai.advanced_trader_step(&mut game, 0, uid, GrandStrategy::Science));
        assert_eq!(game.routes.last().unwrap().dest, destination);
        for _ in 0..150 {
            game.apply(game.current, &Action::EndTurn).unwrap();
            if game.players[0]
                .science_projects
                .contains("launch_earth_satellite")
            {
                return game.turn;
            }
            assert!(!game.is_finished());
        }
        panic!("the queued launch must complete within the scenario budget");
    };
    let baseline = launch_turn(g.clone(), AdvancedAi::legacy(), gold_dest);
    let improved = launch_turn(g, treatment(), production_dest);
    assert!(
        improved < baseline,
        "launch turn: treatment {improved}, baseline {baseline}"
    );
}

#[test]
fn launch_premium_requires_a_legal_useful_solvent_origin() {
    let (g, origin, foreign, _) = board();
    assert!(premium(&g, origin, 4.0) > 0.0);
    assert_eq!(premium(&g, origin, 0.0), 0.0);
    assert_eq!(premium(&g, foreign, 4.0), 0.0);
    assert_eq!(
        treatment().trade_production_to_launch_premium(
            &g,
            0,
            None,
            Yields {
                production: 4.0,
                ..Yields::default()
            }
        ),
        0.0
    );
    let mut masked = g.clone();
    masked.victory_conditions.science = false;
    assert_eq!(premium(&masked, origin, 4.0), 0.0);
    let mut late = g.clone();
    late.turn = late.max_turns - 2;
    assert_eq!(premium(&late, origin, 4.0), 0.0);
    let mut insolvent = g.clone();
    insolvent.players[0].gold = 0.0;
    insolvent.players[0].gold_per_turn = -1.0;
    assert_eq!(premium(&insolvent, origin, 4.0), 0.0);
    let mut attacked = g.clone();
    attacked.cities.get_mut(&origin).unwrap().last_attacked = g.turn;
    assert_eq!(premium(&attacked, origin, 4.0), 0.0);
    let mut broken = g.clone();
    let pos = *broken.cities[&origin]
        .districts
        .get(crate::name!("spaceport"))
        .unwrap();
    broken.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert_eq!(premium(&broken, origin, 4.0), 0.0);
}

#[test]
fn existing_routes_reduce_the_marginal_launch_bonus() {
    let (mut g, origin, dest, _) = board();
    let before = premium(&g, origin, 4.0);
    let uid = g.spawn_unit("trader", 0, g.cities[&origin].pos);
    g.apply(
        0,
        &Action::TradeRoute {
            unit: uid,
            city: dest,
        },
    )
    .unwrap();
    Arc::make_mut(&mut g.observed_route_yields).insert(
        (origin, dest),
        Yields {
            production: 30.0,
            ..Yields::default()
        },
    );
    assert!(g.city_yields(origin).production >= 60.0);
    assert!(premium(&g, origin, 4.0) < before);
}

#[test]
fn host_project_duration_overrides_the_native_timing_estimate() {
    let (mut g, origin, _, _) = board();
    assert!(premium(&g, origin, 4.0) > 0.0);
    for turns in [1.0, 40.0] {
        Arc::make_mut(&mut g.host_buildable).insert(
            origin,
            [(
                "project:launch_earth_satellite".to_string(),
                crate::game::HostMenuEntry {
                    cost: None,
                    turns: Some(turns),
                },
            )]
            .into_iter()
            .collect(),
        );
        // The host says either next turn (no acceleration possible), or so
        // late that this route still cannot deliver it within the horizon.
        assert_eq!(premium(&g, origin, 4.0), 0.0);
    }
}

#[test]
fn host_alliance_yields_are_counted_once_and_native_yields_still_get_the_bonus() {
    let (mut g, origin, dest, _) = board();
    // Clear the queued launch so this test isolates alliance route yields.
    g.cities.get_mut(&origin).unwrap().queue.clear();
    // Two civilizations whose own traits leave a route alone.
    g.players[0].civ = "Rome".into();
    g.players[1].civ = "Greece".into();
    let ai = AdvancedAi::new();
    for (kind, extra) in [
        (
            "research",
            Yields {
                science: 2.0,
                ..Yields::default()
            },
        ),
        (
            "cultural",
            Yields {
                culture: 2.0,
                ..Yields::default()
            },
        ),
        (
            "economic",
            Yields {
                gold: 4.0,
                ..Yields::default()
            },
        ),
        (
            "religious",
            Yields {
                faith: 2.0,
                ..Yields::default()
            },
        ),
    ] {
        g.players[0].alliances.insert(
            1,
            AllianceState {
                kind: kind.into(),
                points: 1.0,
                level: 1,
                ends: g.turn + 30,
            },
        );
        let score = |g: &Game| {
            ai.trade_route_destination_value_from(
                g,
                0,
                Some(origin),
                &g.cities[&dest],
                GrandStrategy::Science,
            )
        };
        Arc::make_mut(&mut g.observed_route_options).clear();
        let native = score(&g);
        let mut observed = g.trade_route_yields(0, dest);
        observed.science += extra.science;
        observed.culture += extra.culture;
        observed.gold += extra.gold;
        observed.faith += extra.faith;
        Arc::make_mut(&mut g.observed_route_options).insert((origin, dest), observed);
        assert!(
            (score(&g) - native).abs() < 1e-9,
            "{kind}: host and native equivalent yields must rank equally"
        );
        assert!((native - ai.yield_value(observed, GrandStrategy::Science) - 45.0).abs() < 1e-9);
    }
}

#[test]
fn spaceport_district_construction_earns_launch_premium_above_alliance_bonus() {
    let (mut g, origin, _, _) = board();
    // Clear the completed Spaceport and queue constructing one instead.
    let spaceport_pos = g
        .cities
        .get_mut(&origin)
        .unwrap()
        .districts
        .remove(crate::name!("spaceport"))
        .unwrap()[0];
    {
        let tile = g.map.tiles.get_mut(&spaceport_pos).unwrap();
        tile.district = None;
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.cities.get_mut(&origin).unwrap().queue.clear();
    let build_pad = Item::District {
        district: crate::name!("spaceport"),
        pos: spaceport_pos,
    };
    g.game_speed = GameSpeed::Online;
    g.apply(
        0,
        &Action::Produce {
            city: origin,
            item: build_pad.clone(),
        },
    )
    .unwrap();
    // 1800 * 0.5 = 900 cost at Online; 30 Prod/t = 30 turns; +10 Prod/t = 23 turns (7 turns saved).
    // At Online speed, 7 / 0.5 * 4.0 = 56.0 (> +45.0 alliance bonus, capped at 64.0).
    let bonus = premium(&g, origin, 10.0);
    assert!(
        bonus > 45.0 && bonus <= 64.0,
        "Spaceport construction should earn launch premium above +45 alliance bonus, got {bonus}"
    );
}

#[test]
fn science_faith_patronage_prefers_space_person_over_cheap_admiral_and_uses_idle_faith() {
    let (mut g, origin, _, _) = board();
    let campus = g.cities[&origin]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&origin].pos && g.map.tiles[pos].district.is_none())
        .unwrap();
    g.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&origin)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    g.victory_conditions.religious = false;
    g.players[0].religion = Some("Science Faith".into());
    g.players[0].gold = 0.0;
    // Offer Carl Sagan (scientist, expensive) alongside a cheap Admiral.
    let sci_cost = g.gp_cost(0, "scientist");
    let adm_cost = g.gp_cost(0, "admiral");
    g.players[0].gpp.insert("scientist".into(), sci_cost * 0.2);
    g.players[0].gpp.insert("admiral".into(), adm_cost * 0.8);
    g.players[0].live_great_person_offers = Some(
        ["scientist", "admiral"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    );
    g.players[0]
        .live_great_person_offer_individuals
        .insert("scientist".into(), "carl_sagan".into());
    let sci_price = g
        .great_person_patronage_price(0, "scientist", "faith")
        .unwrap();
    // Bank just enough above reserve to afford Carl Sagan (~95% of spendable Faith).
    g.players[0].faith = (sci_price + 120.0).max(700.0);

    let mut ai = AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    ai.enable_idle_faith_patronage();
    ai.advanced_great_people(&mut g, 0, GrandStrategy::Expansion);
    assert_eq!(
        g.players[0].gp_claimed.get("scientist").copied().unwrap_or(0),
        1,
        "Science seat must spend idle Faith on Carl Sagan over a cheap Admiral even during Expansion"
    );
    assert_eq!(
        g.players[0].gp_claimed.get("admiral").copied().unwrap_or(0),
        0
    );
}

#[test]
fn idle_trader_transfers_to_spaceport_and_key_wonder_cities_while_legacy_stays_put() {
    let (mut g, launch_city, dest_a, dest_b) = board();
    // Found a second owned city far enough away to be a legal city site.
    let second_pos = g
        .map
        .tiles
        .iter()
        .find_map(|(&pos, tile)| {
            (matches!(
                tile.terrain.as_str(),
                "grassland" | "plains" | "desert" | "tundra" | "snow"
            ) && g.cities.values().all(|c| g.wdist(c.pos, pos) >= 4)
                && g.wdist(g.cities[&launch_city].pos, pos) <= 8)
                .then_some(pos)
        })
        .expect("need a second legal city site");
    let home = g.found_city_for(0, second_pos, None);
    let uid = g.spawn_unit("trader", 0, g.cities[&home].pos);
    Arc::make_mut(&mut g.observed_route_options).extend([
        (
            (home, dest_a),
            Yields {
                gold: 8.0,
                ..Yields::default()
            },
        ),
        (
            (launch_city, dest_b),
            Yields {
                production: 6.0,
                gold: 4.0,
                ..Yields::default()
            },
        ),
    ]);

    // Frozen legacy AI does not transfer the Trader.
    assert_eq!(
        AdvancedAi::legacy().trader_transfers_to_spaceport_or_wonder(
            &g,
            0,
            uid,
            home,
            GrandStrategy::Science
        ),
        None
    );

    // Modern AI transfers the Trader to the active Spaceport launch city.
    assert_eq!(
        AdvancedAi::new().trader_transfers_to_spaceport_or_wonder(
            &g,
            0,
            uid,
            home,
            GrandStrategy::Science
        ),
        Some(launch_city)
    );

    // Switching the target city to a key Wonder (Forbidden City) also calls the Trader.
    g.cities.get_mut(&launch_city).unwrap().queue.clear();
    g.players[0].techs.insert(crate::name!("printing"));
    let wonder_pos = g
        .nbrs(g.cities[&launch_city].pos)
        .into_iter()
        .find(|pos| {
            g.map.tiles[pos].owner_city == Some(launch_city)
                && g.map.tiles[pos].district.is_none()
                && matches!(
                    g.map.tiles[pos].terrain.as_str(),
                    "grassland" | "plains" | "desert" | "tundra" | "snow"
                )
        })
        .unwrap();
    g.map.tiles.get_mut(&wonder_pos).unwrap().terrain = crate::name!("plains");
    g.map.tiles.get_mut(&wonder_pos).unwrap().hills = false;
    g.map.tiles.get_mut(&wonder_pos).unwrap().feature = None;
    g.map.tiles.get_mut(&wonder_pos).unwrap().resource = None;
    let wonder_item = Item::Wonder {
        wonder: crate::name!("forbidden_city"),
        pos: wonder_pos,
    };
    assert!(
        g.can_produce(0, launch_city, &wonder_item),
        "Forbidden City should be legal on flat land adjacent to City Center"
    );
    g.cities
        .get_mut(&launch_city)
        .unwrap()
        .queue
        .push(wonder_item);
    assert!(AdvancedAi::new()
        .city_building_key_wonder(&g, 0, launch_city)
        .is_some());
    assert_eq!(
        AdvancedAi::new().trader_transfers_to_spaceport_or_wonder(
            &g,
            0,
            uid,
            home,
            GrandStrategy::Expansion
        ),
        Some(launch_city)
    );
    // Attacked target city never pulls a Trader.
    g.cities.get_mut(&launch_city).unwrap().last_attacked = g.turn;
    assert_eq!(
        AdvancedAi::new().trader_transfers_to_spaceport_or_wonder(
            &g,
            0,
            uid,
            home,
            GrandStrategy::Expansion
        ),
        None
    );
}

#[test]
fn planning_science_and_adaptive_drivers_patronize_scientists_and_space_specialists() {
    let (mut g, origin, _, _) = board();
    let campus = g.cities[&origin]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&origin].pos && g.map.tiles[pos].district.is_none())
        .unwrap();
    g.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&origin)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    g.world_era = 5;
    g.players[0].gold = 0.0;
    g.players[0].gpp.insert("scientist".into(), 0.0);
    let sci_price = g
        .great_person_patronage_price(0, "scientist", "faith")
        .unwrap();
    g.players[0].faith = (sci_price + 200.0).max(1_800.0);

    // Planning Science seat spends Faith on Great Scientists in the Space Race
    // even with `idle-faith-patronage` disabled (`--deployment-genome`).
    let ai = AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    assert!(!ai.idle_faith_patronage);
    let mut g_sci = g.clone();
    ai.advanced_great_people(&mut g_sci, 0, GrandStrategy::Expansion);
    assert_eq!(
        g_sci.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        1,
        "planning Science seat should patronize Scientist with Faith in Industrial+/Rocketry"
    );

    // Adaptive `civvis` seat actively driving Science also patronizes even
    // when it founded a religion and sits on >= 1,500 overflow Faith.
    let mut g_adapt = g.clone();
    g_adapt.players[0].religion = Some("Test Faith".into());
    g_adapt.players[0].faith = (sci_price + 700.0).max(2_200.0);
    let mut adaptive = AdvancedAi::new();
    adaptive.enable_science_victory_drive();
    adaptive.maintain_science_drive(&g_adapt, 0);
    assert!(adaptive.science_drive_active());
    adaptive.advanced_great_people(&mut g_adapt, 0, GrandStrategy::Expansion);
    assert_eq!(
        g_adapt.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        1,
        "adaptive Science driver should spend overflow Faith on Great Scientists"
    );

    // Legacy controller without `idle-faith-patronage` stays unchanged.
    let legacy = AdvancedAi::legacy();
    let mut g_legacy = g.clone();
    legacy.advanced_great_people(&mut g_legacy, 0, GrandStrategy::Expansion);
    assert_eq!(
        g_legacy.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        0,
        "legacy controller without idle-faith-patronage stays quiet"
    );
}

#[test]
fn planning_science_patronizes_medieval_scientist_and_deep_surplus_creator_above_reserve() {
    let (mut g, origin, _, _) = board();
    let campus = g.cities[&origin]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&origin].pos && g.map.tiles[pos].district.is_none())
        .unwrap();
    g.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&origin)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    g.players[0].gold = 0.0;
    g.players[0].gpp.insert("scientist".into(), 0.0);

    // Medieval Era (world_era = 2) planning Science seat spends idle Faith
    // on a Great Scientist instead of waiting until Industrial Era.
    let mut g_med = g.clone();
    g_med.world_era = 2;
    let sci_price = g_med
        .great_person_patronage_price(0, "scientist", "faith")
        .unwrap();
    g_med.players[0].faith = (sci_price + 200.0).max(700.0);
    let ai = AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    ai.advanced_great_people(&mut g_med, 0, GrandStrategy::Science);
    assert_eq!(
        g_med.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        1,
        "Medieval planning Science seat patronizes Scientist with Faith"
    );

    // Deep-surplus Faith (>= 2,500) with open writing slots and only a Writer
    // offered converts overflow Faith into Culture while keeping >= 1,000 Faith.
    let mut g_writer = g;
    g_writer.world_era = 5;
    let ts = g_writer.cities[&origin]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != g_writer.cities[&origin].pos && g_writer.map.tiles[pos].district.is_none()
        })
        .unwrap();
    g_writer.map.tiles.get_mut(&ts).unwrap().district = Some(crate::name!("theater_square"));
    g_writer
        .cities
        .get_mut(&origin)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), ts);
    g_writer
        .cities
        .get_mut(&origin)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    g_writer.players[0].live_great_person_offers =
        Some(["writer".to_string()].into_iter().collect());
    let writer_price = g_writer
        .great_person_patronage_price(0, "writer", "faith")
        .unwrap();

    // Below 2,500 Faith, hold Faith for Space Race Scientists/Engineers.
    let mut g_hold = g_writer.clone();
    g_hold.players[0].faith = (writer_price + 1_100.0).min(2_400.0);
    ai.advanced_great_people(&mut g_hold, 0, GrandStrategy::Science);
    assert_eq!(
        g_hold.players[0]
            .gp_claimed
            .get("writer")
            .copied()
            .unwrap_or(0),
        0,
        "below 2,500 Faith, Science seat holds Faith for Scientists/Engineers"
    );

    // Above 2,500 Faith and >= price + 1,000 reserve, patronize the houseable Writer.
    g_writer.players[0].faith = (writer_price + 1_200.0).max(2_800.0);
    ai.advanced_great_people(&mut g_writer, 0, GrandStrategy::Science);
    assert_eq!(
        g_writer.players[0]
            .gp_claimed
            .get("writer")
            .copied()
            .unwrap_or(0),
        1,
        "deep-surplus Science seat patronizes houseable Great Writer above 1,000 Faith reserve"
    );
    assert!(
        g_writer.players[0].faith >= 1_000.0,
        "at least 1,000 Faith reserve remains for Space Race Scientists/Engineers"
    );
}

#[test]
fn continuous_space_launch_and_repeatable_laser_avoid_ceil_quantization_while_legacy_keeps_ceil() {
    let (mut g, origin, _, _) = board();
    g.game_speed = GameSpeed::Online;

    // 1. Sub-turn `.ceil()` quantization on a non-Laser launch project:
    // 150 remaining at 30 Prod/t = 5.0 turns; +3 Prod/t = 4.545 turns (both
    // ceil to 5). Frozen legacy returns 0.0; planning AI awards continuous
    // fractional turn value (> 0.0).
    let sat_cost = g.item_cost_for_city(0, origin, &g.cities[&origin].queue[0]);
    g.cities.get_mut(&origin).unwrap().production = sat_cost - 150.0;
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_trade_production_to_launch();
    let route = Yields {
        production: 3.0,
        ..Yields::default()
    };
    assert_eq!(
        legacy.trade_production_to_launch_premium(&g, 0, Some(origin), route),
        0.0,
        "frozen legacy retains whole-turn ceil quantization"
    );
    let frac = AdvancedAi::new().trade_production_to_launch_premium(&g, 0, Some(origin), route);
    assert!(
        frac > 3.0 && frac < 5.0,
        "planning AI awards continuous fractional turn premium, got {frac}"
    );

    // 2. Repeatable Lagrange Laser Station values the sustained ~25-turn chain
    // and remains strictly monotonic as base city Production rises.
    g.players[0].techs.insert(crate::name!("offworld_mission"));
    for done in [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
        "exoplanet_expedition",
    ] {
        g.players[0].science_projects.insert(done.into());
    }
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 60.0);
    let laser = Item::Project {
        project: crate::name!("lagrange_laser_station"),
    };
    g.cities.get_mut(&origin).unwrap().queue.clear();
    g.cities.get_mut(&origin).unwrap().production = 0.0;
    g.apply(
        0,
        &Action::Produce {
            city: origin,
            item: laser,
        },
    )
    .unwrap();
    let boost = Yields {
        production: 8.0,
        ..Yields::default()
    };
    let laser_30 = AdvancedAi::new().trade_production_to_launch_premium(&g, 0, Some(origin), boost);
    assert!(
        laser_30 > 45.0 && laser_30 <= 64.0,
        "Online Laser pad +8 Prod should earn strong sustained chain premium above +45 alliance bonus, got {laser_30}"
    );
    // Raising base city Production to 80 reduces marginal bonus monotonically.
    let base_prod = g.city_yields(origin).production
        - g.observed_city_yield_adjustments
            .get(&origin)
            .map_or(0.0, |y| y.production);
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        origin,
        Yields {
            production: 80.0 - base_prod,
            ..Yields::default()
        },
    );
    let laser_80 = AdvancedAi::new().trade_production_to_launch_premium(&g, 0, Some(origin), boost);
    assert!(
        laser_80 > 15.0 && laser_80 < laser_30,
        "marginal Laser premium should decrease monotonically as base Prod grows (30: {laser_30}, 80: {laser_80})"
    );
}

#[test]
fn large_nobarb_auto_arms_idle_faith_patronage_and_lower_overflow_thresholds() {
    let make_board = |barb: bool| {
        let mut g = Game::new_full(6, 74, 46, 914_410, 250, 0, barb);
        g.game_speed = GameSpeed::Standard;
        for pid in 0..6 {
            let pos = g.units[&g.player_unit_ids(pid)[0]].pos;
            g.found_city_for(pid, pos, None);
        }
        let origin = g.player_city_ids(0)[0];
        let campus = g.cities[&origin]
            .owned_tiles
            .iter()
            .copied()
            .find(|pos| *pos != g.cities[&origin].pos && g.map.tiles[pos].district.is_none())
            .unwrap();
        g.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
        g.cities
            .get_mut(&origin)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), campus);
        g.turn = 100;
        g.world_era = 4;
        g.players[0].gold = 0.0;
        g.players[0].gpp.insert("scientist".into(), 0.0);
        g.players[0].live_great_person_offers =
            Some(["scientist".to_string()].into_iter().collect());
        g.board_written();
        g
    };

    // Adaptive (non-Science) seat on large No-Barbarians board auto-arms
    // `idle-faith-patronage` and spends moderate Faith on a Great Scientist.
    let mut g = make_board(false);
    let sci_price = g
        .great_person_patronage_price(0, "scientist", "faith")
        .unwrap();
    g.players[0].faith = (sci_price + 200.0).max(700.0);
    let ai = AdvancedAi::new();
    assert!(!ai.idle_faith_patronage);
    ai.advanced_great_people(&mut g, 0, GrandStrategy::Expansion);
    assert_eq!(
        g.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        1,
        "large No-Barbarians adaptive seat auto-arms idle-faith-patronage"
    );

    // Culture seat with >= 3,000 Faith on large No-Barbarians board converts
    // overflow into a Scientist while keeping >= 1,500 Faith for bands/parks.
    let mut g_cul = make_board(false);
    g_cul.players[0].faith = (sci_price + 1_700.0).max(3_200.0);
    let cul_ai = AdvancedAi::targeting(crate::ai::VictoryTarget::Culture);
    cul_ai.advanced_great_people(&mut g_cul, 0, GrandStrategy::Culture);
    assert_eq!(
        g_cul.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        1,
        "large No-Barbarians Culture seat spends >= 3,000 Faith overflow on a Scientist"
    );
    assert!(
        g_cul.players[0].faith >= 1_500.0,
        "Culture overflow preserves >= 1,500 Faith for Naturalists and Rock Bands"
    );

    // Barbarian-active boards and frozen rivals keep idle-faith-patronage opt-in.
    let mut g_barb = make_board(true);
    g_barb.players[0].faith = (sci_price + 200.0).max(700.0);
    ai.advanced_great_people(&mut g_barb, 0, GrandStrategy::Expansion);
    assert_eq!(
        g_barb.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        0,
        "Barbarian board keeps idle-faith-patronage opt-in"
    );

    let mut g_frozen = make_board(false);
    g_frozen.players[0].faith = (sci_price + 200.0).max(700.0);
    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    frozen.advanced_great_people(&mut g_frozen, 0, GrandStrategy::Expansion);
    assert_eq!(
        g_frozen.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        0,
        "frozen rival keeps idle-faith-patronage opt-in"
    );
}
