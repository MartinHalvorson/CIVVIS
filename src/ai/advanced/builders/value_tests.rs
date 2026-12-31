use super::*;
use std::sync::Arc;

#[test]
fn only_a_priced_appeal_effect_reads_the_site() {
    let mut game = Game::new_full(2, 24, 16, 27_132, 40, 0, false);
    let site = (8, 8);
    let ai = AdvancedAi::new();
    for reported in [-3, 7] {
        Arc::make_mut(&mut game.observed_appeal).insert(site, reported);
        for (job, strategy, uses_appeal) in [
            ("farm", GrandStrategy::Culture, false),
            ("mine", GrandStrategy::Science, false),
            ("ski_resort", GrandStrategy::Science, false),
            ("ski_resort", GrandStrategy::Culture, true),
            ("seaside_resort", GrandStrategy::Science, true),
            ("seaside_resort", GrandStrategy::Culture, true),
        ] {
            let lazy = OnceCell::new();
            let eager = OnceCell::from(f64::from(reported.max(0)));
            let price =
                |cell| ai.improvement_value_with_appeal(&game, 0, site, job, strategy, cell);
            assert_eq!(price(&lazy).to_bits(), price(&eager).to_bits());
            assert_eq!(lazy.get().is_some(), uses_appeal, "{job}");
            if uses_appeal {
                assert_eq!(lazy.get(), eager.get());
            }
        }
    }
}

#[test]
fn a_plot_no_citizen_can_work_is_worth_only_what_pays_unworked() {
    // Civilization VI: borders reach ring 5, citizens work out to ring 3.
    // A Farm in the fourth ring is a wasted charge; a Plantation there
    // still opens its luxury.
    let mut game = Game::new_full(1, 30, 20, 61_404, 40, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let center = game.cities[&city].pos;
    let mut ring = |d: i32| {
        let p = game
            .map
            .disk(center, d)
            .into_iter()
            .find(|&p| game.wdist(center, p) == d && game.map.tiles[&p].owner_city.is_none())
            .unwrap();
        let tile = game.map.tiles.get_mut(&p).unwrap();
        tile.owner_city = Some(city);
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        game.cities.get_mut(&city).unwrap().owned_tiles.push(p);
        p
    };
    let near = ring(3);
    let far = ring(4);
    game.board_written();
    let ai = AdvancedAi::new();
    let farm = |g: &Game, p| {
        ai.improvement_value_with_appeal(g, 0, p, "farm", GrandStrategy::Science, &OnceCell::new())
    };
    assert!(farm(&game, near) > 0.0);
    assert_eq!(farm(&game, far), 0.0);
    // The luxury still counts beyond the worked rings.
    game.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("citrus"));
    game.board_written();
    let plantation = ai.improvement_value_with_appeal(
        &game,
        0,
        far,
        "plantation",
        GrandStrategy::Science,
        &OnceCell::new(),
    );
    assert!(plantation >= 14.0, "{plantation}");
}

/// A Terrace Farm prints 1 Food, less than a Mine's Production is worth. The
/// Builder has to see the Mountains to choose it.
#[test]
fn mountains_make_the_incas_terrace_farm_the_best_job() {
    let mut g = Game::new_full(1, 40, 24, 86_951, 200, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let plots: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in plots {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = "Inca".to_string();
    g.players[0].techs.insert(crate::name!("mining"));
    let home = (8, 12);
    g.found_city_for(0, home, None);
    let site = g.nbrs(home)[0];
    g.map.tiles.get_mut(&site).unwrap().hills = true;
    let ai = AdvancedAi::new();
    let best = |g: &Game| {
        ai.worthwhile_improvements(g, 0, site, GrandStrategy::Science)
            .first()
            .copied()
    };
    assert_eq!(best(&g), Some(crate::name!("mine")));
    let slopes: Vec<Pos> = g.nbrs(site).into_iter().filter(|&p| p != home).collect();
    for pos in &slopes[..2] {
        g.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("mountain");
    }
    assert_eq!(best(&g), Some(crate::name!("terrace_farm")));
    // The frozen anchor keeps the printed price.
    let anchor = AdvancedAi::legacy().worthwhile_improvements(&g, 0, site, GrandStrategy::Science);
    assert_eq!(anchor.first(), Some(&crate::name!("mine")));
}

#[test]
fn qins_builder_steps_onto_the_early_wonder_and_pays_for_it() {
    for (civ, wonder, live, leader, helps) in [
        ("China", "pyramids", false, None, true),
        ("China", "alhambra", false, None, false),
        ("Rome", "pyramids", false, None, false),
        ("China", "pyramids", true, Some("LEADER_QIN"), true),
        ("China", "pyramids", true, Some("LEADER_QIN_ALT"), false),
        ("China", "pyramids", true, None, false),
        ("China", "alhambra", true, Some("LEADER_QIN"), false),
    ] {
        let mut game = Game::new_full(1, 30, 20, 61_404, 40, 0, false);
        for unit in game.player_unit_ids(0) {
            game.remove_unit(unit);
        }
        let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
        for pos in everywhere {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        game.players[0].civ = civ.to_string();
        let city = game.found_city_for(0, (14, 10), None);
        let site = game.nbrs((14, 10))[0];
        let item = Item::Wonder {
            wonder: Name::new(wonder),
            pos: site,
        };
        let share = game.item_cost_for_city(0, city, &item) * 0.15;
        game.cities.get_mut(&city).unwrap().queue = vec![item];
        let builder = game.spawn_unit("builder", 0, (14, 10));
        if live {
            game.host_observed = std::sync::Arc::new([(14, 10), site].into());
            if let Some(leader) = leader {
                std::sync::Arc::make_mut(&mut game.observed_leader_types)
                    .insert(0, leader.to_owned());
            }
        }
        let job = BasicAi::charge_job(&game, 0, builder);
        assert_eq!(
            job,
            helps.then_some((city, site)),
            "{civ} {wonder} {live} {leader:?}"
        );
        if helps {
            let before = game.cities[&city].production;
            let mut ai = AdvancedAi::new();
            assert!(ai.advanced_builder_step_unfiltered(
                &mut game,
                0,
                builder,
                GrandStrategy::Culture
            ));
            assert_eq!(game.units[&builder].pos, site);
            game.units.get_mut(&builder).unwrap().moves_left = 2.0;
            assert!(ai.advanced_builder_step_unfiltered(
                &mut game,
                0,
                builder,
                GrandStrategy::Culture
            ));
            assert!((game.cities[&city].production - before - share).abs() < 1e-9);
        }
    }
}

#[test]
fn culture_seat_values_resorts_in_recovery_and_frozen_rivals_stay_unchanged() {
    let mut game = Game::new_full(2, 24, 16, 27_132, 40, 0, false);
    let site = (8, 8);
    Arc::make_mut(&mut game.observed_appeal).insert(site, 5);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;

    for job in ["seaside_resort", "ski_resort"] {
        let live = ai.improvement_value_with_appeal(
            &game,
            0,
            site,
            job,
            GrandStrategy::Recovery,
            &OnceCell::new(),
        );
        let legacy = frozen.improvement_value_with_appeal(
            &game,
            0,
            site,
            job,
            GrandStrategy::Recovery,
            &OnceCell::new(),
        );
        assert!(
            live - legacy >= 170.0,
            "{job} should retain tourism value during Recovery on Culture seats: live={live}, legacy={legacy}"
        );
    }
}

#[test]
fn culture_builder_clears_coastal_farm_and_builds_seaside_resort() {
    let mut game = Game::new_full(1, 30, 20, 61_404, 250, 0, false);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.improvement = None;
    }
    let home = (14, 10);
    let city = game.found_city_for(0, home, None);
    let site = (15, 10);
    let coast = (16, 10);
    assert!(game.cities[&city].owned_tiles.contains(&site));
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    for &pos in &game.cities[&city].owned_tiles {
        if pos != home && pos != coast {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.improvement = Some(crate::name!("farm"));
            tile.improvement_owner = Some(0);
        }
    }
    Arc::make_mut(&mut game.observed_appeal).insert(site, 5);
    game.players[0].techs.insert(crate::name!("radio"));
    game.turn = 180;
    game.board_written();

    let builder = game.spawn_unit("builder", 0, home);
    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    game.units.get_mut(&builder).unwrap().charges = 3;

    // Frozen rivals never tear down the Farm.
    let mut frozen_board = game.clone();
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.rival_rules_frozen = true;
    assert!(!frozen.advanced_builder_step_unfiltered(
        &mut frozen_board,
        0,
        builder,
        GrandStrategy::Culture,
    ));
    assert_eq!(
        frozen_board.map.tiles[&site].improvement,
        Some(crate::name!("farm"))
    );

    // Live Culture seat walks onto the coastal Farm, removes it (0 charges),
    // and places a Seaside Resort on the following turn.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(ai.advanced_builder_step_unfiltered(&mut game, 0, builder, GrandStrategy::Culture,));
    assert_eq!(game.units[&builder].pos, site);
    assert!(ai.advanced_builder_step_unfiltered(&mut game, 0, builder, GrandStrategy::Culture,));
    assert_eq!(game.map.tiles[&site].improvement, None);
    assert_eq!(
        game.units[&builder].charges, 3,
        "clearing the Farm costs zero Builder charges"
    );

    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    game.units.get_mut(&builder).unwrap().acted = false;
    assert!(ai.advanced_builder_step_unfiltered(&mut game, 0, builder, GrandStrategy::Culture,));
    assert_eq!(
        game.map.tiles[&site].improvement,
        Some(crate::name!("seaside_resort"))
    );
}

#[test]
fn resorts_keep_their_tourism_value_when_gold_is_the_source() {
    use crate::setup::BaseRuleset;

    let mut game = Game::new_full(2, 24, 16, 27_132, 40, 0, false);
    let site = (8, 8);
    Arc::make_mut(&mut game.observed_appeal).insert(site, 5);
    let ai = AdvancedAi::new();
    let score = |g: &Game| {
        ai.improvement_value_with_appeal(
            g,
            0,
            site,
            "seaside_resort",
            GrandStrategy::Culture,
            &OnceCell::new(),
        )
    };
    let base = score(&game);
    for ruleset in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        game.base_ruleset = ruleset;
        game.rules = crate::rules::Rules::base(ruleset);
        assert_eq!(score(&game), base);
    }
}

#[test]
fn planning_builder_prices_city_park_amenity_housing_and_adjacent_appeal() {
    use crate::setup::BaseRuleset;

    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: BaseRuleset::Bbg,
        barbarians: false,
        ..crate::game::GameOptions::new(2, 24, 16, 27_141, 250, 0)
    });
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let home = (10, 8);
    let cid = g.found_city_for(0, home, None);
    let site = g.nbrs(home)[0];
    for &p in &g.cities[&cid].owned_tiles.clone() {
        let tile = g.map.tiles.get_mut(&p).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.cities.get_mut(&cid).unwrap().pop = 8;
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;

    let live_sci = ai.improvement_value(&g, 0, site, "city_park", GrandStrategy::Science);
    let frozen_sci = frozen.improvement_value(&g, 0, site, "city_park", GrandStrategy::Science);
    assert!(
        live_sci > frozen_sci + 15.0,
        "BBG City Park (+1 Amenity, +2 Housing) should earn extra planning value over frozen yields-only pricing: live={live_sci}, frozen={frozen_sci}"
    );

    let culture_ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut frozen_cul = culture_ai.clone();
    frozen_cul.rival_rules_frozen = true;
    let live_cul = culture_ai.improvement_value(&g, 0, site, "city_park", GrandStrategy::Culture);
    let frozen_cul = frozen_cul.improvement_value(&g, 0, site, "city_park", GrandStrategy::Culture);
    assert!(
        live_cul > frozen_cul + 25.0,
        "BBG City Park on Culture also prices +2 adjacent Appeal on owned land neighbors: live={live_cul}, frozen={frozen_cul}"
    );
}

/// Whether a tile holds a job is asked without the city's income where that cannot change the
/// answer. It is the answer the list of jobs gives, on every tile of a grown empire, and it
/// keeps for the turn what pricing them in full up to the first one worth doing keeps.
#[test]
fn a_tile_is_worth_a_job_when_the_list_of_jobs_names_one() {
    let mut game = Game::new(2, 32, 20, 88_214, 70, 0);
    let seats = 0..game.players.len();
    let mut ais: Vec<AdvancedAi> = seats.map(|_| AdvancedAi::new()).collect();
    for ai in &mut ais {
        ai.enable_builders_improve_the_worked_for_production();
    }
    crate::ai::run_game(&mut game, &mut ais);
    // With all of its research and nothing built yet, an empire has jobs to give.
    for pid in 0..2 {
        game.players[pid].techs = game.rules.techs.keys().copied().collect();
        for cid in game.player_city_ids(pid) {
            for pos in game.cities[&cid].owned_tiles.clone() {
                if (pos.0 + pos.1) % 3 != 0 {
                    game.map.tiles.get_mut(&pos).unwrap().improvement = None;
                }
            }
        }
    }
    let (mut jobs, mut none) = (0, 0);
    for (pid, ai) in ais.iter().enumerate() {
        for cid in game.player_city_ids(pid) {
            for &pos in &game.cities[&cid].owned_tiles {
                for strategy in [GrandStrategy::Science, GrandStrategy::Expansion] {
                    let (priced, asked) = (ai.clone(), ai.clone());
                    let mut city = BuilderCityCtx::new(cid, game.cities[&cid].pop);
                    let named = priced
                        .for_each_worthwhile_improvement_with_ctx(
                            &game,
                            pid,
                            pos,
                            strategy,
                            false,
                            &mut BuilderTreeYieldsCache::default(),
                            Some(&mut city),
                            false,
                            |_, _, _, _| ControlFlow::Break(()),
                        )
                        .is_break();
                    let answer = asked.is_worth_a_job(&game, pid, pos, strategy);
                    assert_eq!(answer, named, "{pos:?}");
                    assert_eq!(
                        *asked.builder_worked_frame.borrow(),
                        *priced.builder_worked_frame.borrow(),
                        "{pos:?}"
                    );
                    let list = ai.clone();
                    let list = list.worthwhile_improvements(&game, pid, pos, strategy);
                    assert_eq!(answer, !list.is_empty(), "{pos:?}");
                    jobs += usize::from(named);
                    none += usize::from(!named);
                }
            }
        }
    }
    assert!(jobs > 5 && none > 5, "{jobs} with a job, {none} without");
}
