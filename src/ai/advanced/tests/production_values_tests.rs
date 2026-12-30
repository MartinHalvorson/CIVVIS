//! Tests of `advanced/production_values.rs`: each calls methods of that module and no
//! other domain module's.
//!
//! Moved verbatim out of `advanced/tests.rs` (2026-11-04); a `super::` path
//! there is `super::super::` here. Shared fixtures stay in `tests.rs` and
//! arrive through `use super::*`.

use super::*;

#[test]
fn support_search_respects_ram_and_tower_wall_eras() {
    let mut game = Game::new_full(2, 24, 16, 71_008, 160, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    let target = game.player_city_ids(1)[0];
    let position = game.cities[&home].pos;
    game.spawn_test_unit("warrior", 0, position);
    game.spawn_test_unit("warrior", 0, position);
    game.spawn_test_unit("warrior", 0, position);
    game.cities.get_mut(&target).unwrap().buildings =
        vec![crate::name!("walls"), crate::name!("medieval_walls")];
    game.cities.get_mut(&target).unwrap().wall_hp = 200;
    game.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let counts = ai.counts(&game, 0);

    assert!(ai.support_unit_value(&game, 0, home, "battering_ram", &plan, &counts) < -9_000.0);
    assert!(ai.support_unit_value(&game, 0, home, "siege_tower", &plan, &counts) > 0.0);
}

#[test]
fn foreign_city_assault_reserves_breach_support_for_a_small_infantry_group() {
    let mut game = Game::new_full(2, 24, 16, 71_012, 160, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    let target = game.player_city_ids(1)[0];
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let position = game.cities[&home].pos;
    game.spawn_test_unit("warrior", 0, position);
    game.spawn_test_unit("warrior", 0, position);
    game.players[0].techs.insert(crate::name!("masonry"));
    game.cities.get_mut(&home).unwrap().queue.clear();
    game.cities.get_mut(&target).unwrap().buildings = vec![crate::name!("walls")];
    game.cities.get_mut(&target).unwrap().wall_hp = 100;
    game.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.book_pos = 4;

    let counts = ai.counts(&game, 0);
    assert!(
        ai.support_unit_value(&game, 0, home, "battering_ram", &plan, &counts) > 0.0,
        "two eligible infantry on a walled city objective need their breach element"
    );
    assert!(ai.reserve_foreign_city_assault_support(&mut game, 0, &plan));
    assert!(matches!(
        game.cities[&home].queue.first(),
        Some(Item::Unit { unit }) if unit == "battering_ram"
    ));

    game.cities.get_mut(&home).unwrap().queue.clear();
    game.spawn_test_unit("battering_ram", 0, position);
    assert!(
        !ai.reserve_foreign_city_assault_support(&mut game, 0, &plan),
        "an existing breach element must not open a duplicate support queue"
    );
    game.at_war.clear();
    assert!(
        !ai.reserve_foreign_city_assault_support(&mut game, 0, &plan),
        "a foreign city is not an assault objective after peace"
    );
}

/// Rule 2 of `strategic_wonder_value`: a rate effect is priced as the flat
/// yield it is equivalent to, so the same wonder is a different build in a
/// different city. The arm as written could not tell them apart — it read
/// only the data sheet, which is identical everywhere.
#[test]
fn a_science_multiplier_is_worth_what_the_city_it_multiplies_makes() {
    let (mut game, city) = strategic_wonder_fixture(6_403, "oxford_university");
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let spec = game.rules.wonders["oxford_university"].clone();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);

    let quiet = ai.strategic_wonder_value(&game, 0, city, &spec, GrandStrategy::Science);
    install_ai_test_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    game.cities.get_mut(&city).unwrap().pop += 6;
    let research = ai.strategic_wonder_value(&game, 0, city, &spec, GrandStrategy::Science);
    assert!(
        research > quiet,
        "Oxford is worth more where there is more science to multiply: \
         {research} vs {quiet}"
    );
    let _ = plan;
}

#[test]
fn native_campus_finish_library_one_turn_before_slow_defender() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&committed),
        "finish the one-turn Library behind undamaged walls"
    );
    assert_eq!(
        g.cities[&cid].production, 33.0,
        "keep its banked progress active"
    );
}

#[test]
fn native_campus_finish_university_one_turn_before_slow_defender() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("university");
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_eq!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_city_damage_keeps_emergency_defense() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    g.cities.get_mut(&cid).unwrap().hp -= 10;
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_wall_damage_keeps_emergency_defense() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    g.cities.get_mut(&cid).unwrap().wall_hp -= 10;
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_two_turn_building_keeps_emergency_defense() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&Game::production_block_key(&committed))
        .unwrap()
        .turns = Some(2.0);
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_unknown_timing_keeps_emergency_defense() {
    for missing_defender in [false, true] {
        let (mut g, cid, ai, committed, defence) = native_campus_finish_fixture("library");
        let unknown = if missing_defender {
            &defence
        } else {
            &committed
        };
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .get_mut(&cid)
            .unwrap()
            .get_mut(&Game::production_block_key(unknown))
            .unwrap()
            .turns = None;
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
        assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
    }
}

#[test]
fn native_campus_finish_fast_defender_keeps_emergency_defense() {
    let (mut g, cid, ai, committed, defence) = native_campus_finish_fixture("library");
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&Game::production_block_key(&defence))
        .unwrap()
        .turns = Some(1.0);
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_other_victory_keeps_emergency_defense() {
    let (mut g, cid, mut ai, committed, _) = native_campus_finish_fixture("library");
    ai.victory_target = Some(VictoryTarget::Science);
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_unwalled_city_keeps_emergency_defense() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .retain(|b| *b != "walls");
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_claim_survives_a_later_civilian_queue_writer() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    let claim = ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_eq!(claim, Some((cid, committed.clone())));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .insert(
            Game::production_block_key(&builder),
            crate::game::HostMenuEntry {
                cost: Some(41.0),
                turns: Some(2.0),
            },
        );
    g.apply(
        0,
        &Action::Produce {
            city: cid,
            item: builder,
        },
    )
    .unwrap();
    ai.reapply_confirmed_defense_queue(&mut g, 0, claim.as_ref());
    assert_eq!(g.cities[&cid].queue.first(), Some(&committed));
    assert_eq!(g.cities[&cid].production, 33.0);
}

#[test]
fn native_campus_finish_yields_priority_to_another_damaged_city() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    let anchor = g.cities[&cid].pos;
    let threatened = found_nearby_test_city(&mut g, 0, anchor);
    g.cities.get_mut(&threatened).unwrap().hp -= 20;
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.apply(
        0,
        &Action::Produce {
            city: threatened,
            item: builder.clone(),
        },
    )
    .unwrap();
    let claim = ai
        .redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid))
        .expect("the damaged city needs a defensive queue");
    assert_eq!(claim.0, threatened);
    assert_ne!(claim.1, builder);
    assert_eq!(g.cities[&cid].queue.first(), Some(&committed));
    assert_eq!(g.cities[&threatened].queue.first(), Some(&claim.1));
}

fn culture_resort_sites_fixture() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(2, 24, 16, 71_079, 250, 0, false);
    let cid = found_test_city(&mut game, 0);
    let positions: Vec<_> = game.map.tiles.keys().copied().take(2).collect();
    let resort = positions[0];
    let farm = positions[1];
    game.map.tiles.get_mut(&resort).unwrap().improvement = Some(crate::name!("seaside_resort"));
    game.map.tiles.get_mut(&resort).unwrap().pillaged = true;
    game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("farm"));
    for pos in [resort, farm] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.flooded = false;
        tile.submerged = false;
    }
    std::sync::Arc::make_mut(&mut game.host_district_plots)
        .entry(cid)
        .or_default()
        .insert(crate::name!("campus"), [resort, farm].into_iter().collect());
    // Supply the separate placement override as well as the current production menu.
    game.host_district_sites = game.host_district_plots.clone();
    game.players[0].techs.extend([
        crate::name!("flight"),
        crate::name!("radio"),
        crate::name!("computers"),
    ]);
    (game, cid, resort, farm)
}

#[test]
fn culture_keeps_repairable_resort_when_native_quotes_a_farm_for_campus() {
    let (mut game, cid, resort, farm) = culture_resort_sites_fixture();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(ai.culture_preserves_resort_site(&game, 0, cid, crate::name!("campus"), resort));
    assert!(!ai.culture_preserves_resort_site(&game, 0, cid, crate::name!("campus"), farm));
    // Ordinary menu quotes must suffice without a prior placement refusal.
    std::sync::Arc::make_mut(&mut game.host_district_sites).clear();
    assert!(BasicAi::culture_resort_site_is_displaced(
        &game,
        cid,
        crate::name!("campus"),
        resort,
        &[resort, farm],
    ));
    // Restore the fixture's independent legality override for the assertion below.
    game.host_district_sites = game.host_district_plots.clone();
    // This is a preference; the original Native legal site is retained.
    assert!(game
        .district_sites(cid, crate::name!("campus"))
        .contains(&resort));
    assert!(!BasicAi::culture_resort_site_is_displaced(
        &game,
        cid,
        crate::name!("theater_square"),
        resort,
        &[resort, farm],
    ));
}

#[test]
fn culture_resort_preference_requires_all_tourism_techs_and_culture_target() {
    let (mut game, cid, resort, _) = culture_resort_sites_fixture();
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Domination,
        VictoryTarget::Religion,
    ] {
        assert!(
            !AdvancedAi::targeting(target).culture_preserves_resort_site(
                &game,
                0,
                cid,
                crate::name!("campus"),
                resort,
            )
        );
    }
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    game.players[0].techs.remove(&crate::name!("computers"));
    assert!(!ai.culture_preserves_resort_site(&game, 0, cid, crate::name!("campus"), resort));
    game.players[0].techs.insert(crate::name!("computers"));
    game.victory_conditions.culture = false;
    assert!(!ai.culture_preserves_resort_site(&game, 0, cid, crate::name!("campus"), resort));
}

#[test]
fn culture_resort_preference_retains_fallback_without_quoted_safe_alternative() {
    let (mut game, cid, resort, farm) = culture_resort_sites_fixture();
    let displaced = |game: &Game| {
        BasicAi::culture_resort_site_is_displaced(
            game,
            cid,
            crate::name!("campus"),
            resort,
            &[resort, farm],
        )
    };
    game.map.tiles.get_mut(&farm).unwrap().submerged = true;
    assert!(!displaced(&game));
    game.map.tiles.get_mut(&farm).unwrap().submerged = false;
    game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("seaside_resort"));
    assert!(!displaced(&game));
    game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("farm"));
    std::sync::Arc::make_mut(&mut game.host_district_plots)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&crate::name!("campus"))
        .unwrap()
        .remove(&farm);
    assert!(!displaced(&game));
    std::sync::Arc::make_mut(&mut game.host_district_plots).clear();
    assert!(!displaced(&game));
}

#[test]
fn emergency_defense_purchase_uses_faith_and_critical_era_relevant_gold_fallback() {
    let mut game = Game::new_full(2, 24, 16, 44_331, 250, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.at_war.insert((0, 1));
    let p0 = game.player_city_ids(0)[0];
    let cpos = game.cities[&p0].pos;
    // Clear starting defenders so the city center is open for an emergency buy.
    for uid in game.player_unit_ids(0) {
        game.units.remove(&uid);
    }
    // Place a hostile land attacker adjacent so the city is genuinely under siege.
    let enemy_pos = game
        .nbrs(cpos)
        .into_iter()
        .find(|p| {
            !game.rules.is_water(&game.map.tiles[p]) && game.map.tiles[p].terrain != "mountain"
        })
        .unwrap();
    game.spawn_unit("swordsman", 1, enemy_pos);
    // Unlock Swordsman (strength 35), Horseman (36), and Knight (50, expensive).
    for tech in [
        "mining",
        "bronze_working",
        "iron_working",
        "archery",
        "horseback_riding",
        "stirrups",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 40.0);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("horses"), 40.0);
    game.cities.get_mut(&p0).unwrap().last_attacked = game.turn;
    game.cities.get_mut(&p0).unwrap().hp = 140; // city_damage = 60 >= 40

    let mut ai = AdvancedAi::new();
    ai.base.garrison_under_fire = true;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: Some(1),
        target_city: None,
        threatened_city: Some(p0),
        desired_cities: 4,
        assessed_turn: game.turn,
    };

    // 1. With Grand Master's Chapel and Faith (and zero Gold), buys an
    //    era-relevant land defender with Faith.
    let mut faith_game = game.clone();
    let plaza_site = faith_game.cities[&p0]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            let tile = &faith_game.map.tiles[pos];
            *pos != cpos
                && tile.district.is_none()
                && tile.wonder.is_none()
                && !faith_game.rules.is_water(tile)
                && tile.terrain != "mountain"
        })
        .unwrap();
    let plaza = crate::name!("government_plaza");
    faith_game.map.tiles.get_mut(&plaza_site).unwrap().district = Some(plaza);
    let city = faith_game.cities.get_mut(&p0).unwrap();
    city.districts.insert(plaza, plaza_site);
    city.buildings.push(crate::name!("grand_masters_chapel"));
    faith_game.players[0].gold = 0.0;
    faith_game.players[0].faith = 600.0;
    assert!(ai.emergency_city_defense_purchase(&mut faith_game, 0, &plan));
    assert!(
        faith_game.players[0].faith < 600.0,
        "Grand Master's Chapel emergency buy should spend Faith"
    );

    // 2. Legacy AI (`victory_planning == false`) leaves the Faith fallback off.
    let mut legacy_game = game.clone();
    legacy_game.map.tiles.get_mut(&plaza_site).unwrap().district = Some(plaza);
    let lcity = legacy_game.cities.get_mut(&p0).unwrap();
    lcity.districts.insert(plaza, plaza_site);
    lcity.buildings.push(crate::name!("grand_masters_chapel"));
    legacy_game.players[0].gold = 0.0;
    legacy_game.players[0].faith = 600.0;
    let mut legacy = AdvancedAi::legacy();
    legacy.base.garrison_under_fire = true;
    assert!(
        !legacy.emergency_city_defense_purchase(&mut legacy_game, 0, &plan),
        "AdvancedAi::legacy() must not enable Faith emergency fallback"
    );

    // 3. Without Faith, when city_damage >= 40 and the top-tier Archer is
    //    unaffordable, buys an era-relevant Warrior fallback (20 >= max(18, 13))
    //    — and refuses below-top-tier Gold fallback when city_damage < 40.
    let mut gold_game = game.clone();
    gold_game.players[0].techs.clear();
    gold_game.players[0].techs.insert(crate::name!("archery"));
    let archer_cost = gold_game
        .unit_purchase_cost(0, p0, "archer", "gold")
        .expect("archer is purchasable with gold");
    let warrior_cost = gold_game
        .unit_purchase_cost(0, p0, "warrior", "gold")
        .expect("warrior is purchasable with gold");
    assert!(warrior_cost + 5.0 < archer_cost);
    gold_game.players[0].gold = warrior_cost + 2.0;
    let mut light_damage = gold_game.clone();
    light_damage.cities.get_mut(&p0).unwrap().hp = 180; // city_damage = 20 < 40
    assert!(
        !ai.emergency_city_defense_purchase(&mut light_damage, 0, &plan),
        "below-top-tier Gold fallback must not fire when city_damage < 40"
    );
    assert!(
        ai.emergency_city_defense_purchase(&mut gold_game, 0, &plan),
        "critical city_damage >= 40 buys era-relevant fallback defender"
    );
}

#[test]
fn multi_front_siege_redirect_rescues_secondary_bleeding_city() {
    let mut game = Game::new_full(2, 28, 18, 44_332, 250, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.at_war.insert((0, 1));
    let c1 = game.player_city_ids(0)[0];
    let c1_pos = game.cities[&c1].pos;
    // Found a second friendly city at least 5 hexes away.
    let c2_pos = game
        .map
        .tiles
        .iter()
        .find(|(&p, t)| {
            !game.rules.is_water(t)
                && t.terrain != "mountain"
                && game.wdist(p, c1_pos) >= 5
                && game.wdist(p, c1_pos) <= 8
                && game.cities.values().all(|c| game.wdist(p, c.pos) >= 4)
        })
        .map(|(&p, _)| p)
        .unwrap();
    let c2 = game.found_city_for(0, c2_pos, None);
    // Put both cities under active siege with >= 20 HP missing.
    for cid in [c1, c2] {
        let pos = game.cities[&cid].pos;
        let enemy_pos = game
            .nbrs(pos)
            .into_iter()
            .find(|p| {
                !game.rules.is_water(&game.map.tiles[p])
                    && game.map.tiles[p].terrain != "mountain"
                    && game.city_at(*p).is_none()
            })
            .unwrap();
        game.spawn_unit("warrior", 1, enemy_pos);
        let city = game.cities.get_mut(&cid).unwrap();
        city.hp = CITY_MAX_HP - 40;
        city.last_attacked = game.turn;
        city.queue = vec![Item::Building {
            building: crate::name!("granary"),
        }];
    }

    let mut ai = AdvancedAi::new();
    ai.base.garrison_under_fire = true;
    let rescued = ai.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(c1));
    assert!(rescued.is_some());
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    assert_ne!(
        game.cities[&c1].queue.first(),
        Some(&granary),
        "primary bleeding city switches to defense"
    );
    assert_ne!(
        game.cities[&c2].queue.first(),
        Some(&granary),
        "secondary bleeding city also switches to defense during multi-front siege"
    );
}

#[test]
fn live_emergency_defense_fallback_skips_siege_engines_and_preserves_sim_parity() {
    let mut game = Game::new_full(2, 24, 16, 44_339, 250, 0, false);
    let cid = found_test_city(&mut game, 0);
    let catapult = Action::Buy {
        city: cid,
        unit: crate::name!("catapult"),
        formation: 0,
        currency: "gold".to_string(),
    };
    let archer = Action::Buy {
        city: cid,
        unit: crate::name!("archer"),
        formation: 0,
        currency: "gold".to_string(),
    };
    let purchases = vec![catapult.clone(), archer.clone()];

    // Simulated boards (`host_observed.is_empty()`) remain bit-identical.
    let sim = AdvancedAi::best_affordable_emergency_land_buy(&game, &purchases, cid, "gold", 20.0);
    assert_eq!(
        sim.map(|(_, item)| item),
        Some(Item::Unit {
            unit: crate::name!("catapult"),
        }),
        "empty host_observed preserves pre-fix simulated behavior"
    );

    // On live boards (`!host_observed.is_empty()`), siege engines (-17 CS vs
    // land units, cannot move and fire) are excluded so emergency Gold/Faith
    // buys a real ranged/melee defender instead.
    let cpos = game.cities[&cid].pos;
    game.host_observed = std::sync::Arc::new(std::collections::BTreeSet::from([cpos]));
    let live = AdvancedAi::best_affordable_emergency_land_buy(&game, &purchases, cid, "gold", 20.0);
    assert_eq!(
        live.map(|(_, item)| item),
        Some(Item::Unit {
            unit: crate::name!("archer"),
        }),
        "live emergency fallback picks Archer over Catapult"
    );
    assert!(
        AdvancedAi::best_affordable_emergency_land_buy(&game, &[catapult], cid, "gold", 20.0)
            .is_none(),
        "live emergency fallback refuses a siege-only offer"
    );

    // Frozen rivals and legacy AI never enter the fallback path (`!plays_planning_rules()`).
    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.plays_planning_rules());
    assert!(!AdvancedAi::legacy().plays_planning_rules());
}

#[test]
fn offensive_siege_support_stands_down_in_recovery_and_peace_with_frozen_parity() {
    let mut game = Game::new_full(2, 24, 16, 71_019, 160, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    let target = game.player_city_ids(1)[0];
    let pos = game.cities[&home].pos;
    game.spawn_test_unit("artillery", 0, pos);
    let warrior = game.spawn_test_unit("warrior", 0, pos);
    game.spawn_test_unit("warrior", 0, pos);
    game.units.get_mut(&warrior).unwrap().hp = 50;
    game.cities.get_mut(&target).unwrap().buildings = vec![crate::name!("walls")];
    game.cities.get_mut(&target).unwrap().wall_hp = 100;
    game.players[0].techs.extend([
        crate::name!("flight"),
        crate::name!("computers"),
        crate::name!("advanced_ballistics"),
        crate::name!("sanitation"),
    ]);

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.set_rival_rules_frozen();

    // At peace in Science, idle siege artillery must not pull Balloons/Drones
    // ahead of peacetime builds; frozen rival preserves pre-fix scoring.
    let counts = ai.counts(&game, 0);
    let peace_science = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    for unit in ["observation_balloon", "drone"] {
        assert!(
            ai.support_unit_value(&game, 0, home, unit, &peace_science, &counts) < -9_000.0,
            "peacetime Science skips {unit}"
        );
        assert!(
            frozen.support_unit_value(&game, 0, home, unit, &peace_science, &counts) > 0.0,
            "frozen rival preserves peacetime {unit} score"
        );
    }

    // At war in Recovery (even with a walled enemy city), offensive siege
    // support stands down so real defenders and Spaceports are not displaced.
    // Anti-air against enemy bombers and field medics remain eligible.
    game.at_war.insert((0, 1));
    game.spawn_test_unit("bomber", 1, game.cities[&target].pos);
    let counts = ai.counts(&game, 0);
    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    for unit in [
        "observation_balloon",
        "drone",
        "battering_ram",
        "siege_tower",
    ] {
        assert!(
            ai.support_unit_value(&game, 0, home, unit, &recovery, &counts) < -9_000.0,
            "Recovery skips offensive siege support {unit}"
        );
        assert!(
            frozen.support_unit_value(&game, 0, home, unit, &recovery, &counts) > 0.0,
            "frozen rival preserves Recovery {unit} score"
        );
    }
    assert!(
        ai.support_unit_value(&game, 0, home, "anti_air_gun", &recovery, &counts) > 0.0,
        "Recovery keeps defensive anti-air"
    );
    assert!(
        ai.support_unit_value(&game, 0, home, "medic", &recovery, &counts) > 0.0,
        "Recovery keeps field healing support"
    );

    // Conquest (and active wartime sieges outside Recovery) keep Balloons/Drones.
    let conquest = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        ..recovery
    };
    assert!(ai.support_unit_value(&game, 0, home, "observation_balloon", &conquest, &counts) > 0.0);
    assert!(
        ai.support_unit_value(
            &game,
            0,
            home,
            "observation_balloon",
            &peace_science,
            &counts
        ) > 0.0,
        "active wartime siege against a walled enemy city outside Recovery still allows balloons"
    );
}

#[test]
fn large_no_barbarians_science_unbans_theater_square_under_culture_urgency_with_parity() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(6, 76, 48, 71_099, 250, 0);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for other in 1..6 {
            g.record_contact(0, other);
        }
        let c1 = g.found_city_for(0, (10, 10), None);
        let c2 = g.found_city_for(0, (18, 10), None);
        // Make sure c1 has a Theater Square and c2 already holds no Campus
        // while Globalization + Synthetic Technocracy are done, so
        // `science_civic_support` is false and the stock Science ban applies.
        install_ai_test_district(&mut g, c1, "theater_square");
        g.turn = 140;
        g.world_era = 5;
        g.players[0].civics.insert(crate::name!("drama_poetry"));
        g.players[0].civics.insert(crate::name!("globalization"));
        g.players[0]
            .civics
            .insert(crate::name!("synthetic_technocracy"));
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats);
        stats.entry(0).or_default().domestic_tourists = Some(100);
        stats.entry(1).or_default().foreign_tourists = Some(60);
        g.cities.get_mut(&c2).unwrap().pop = 7;
        g.board_written();
        (g, c2)
    };

    let (game, city) = make_board(false);
    let pos = game
        .district_sites(city, crate::name!("theater_square"))
        .into_iter()
        .next()
        .expect("legal Theater Square plot");
    let item = Item::District {
        district: crate::name!("theater_square"),
        pos,
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let counts = ai.counts(&game, 0);

    // Large No-Barbarians planning Science seat unbans Theater Square in a
    // non-Spaceport city under active Culture urgency.
    assert!(
        ai.production_value(&game, 0, city, &item, &plan, &counts) > -9_000.0,
        "large No-Barbarians Science should unban Theater Square under Culture urgency"
    );

    // Parity: Barbarian-active boards, frozen rivals, and Spaceport-committed
    // cities keep the -10_000 ban.
    let (with_barbs, barb_city) = make_board(true);
    let barb_pos = with_barbs
        .district_sites(barb_city, crate::name!("theater_square"))
        .into_iter()
        .next()
        .unwrap();
    let barb_item = Item::District {
        district: crate::name!("theater_square"),
        pos: barb_pos,
    };
    assert!(
        ai.production_value(
            &with_barbs,
            0,
            barb_city,
            &barb_item,
            &plan,
            &ai.counts(&with_barbs, 0)
        ) <= -9_000.0
    );
    assert!(frozen.production_value(&game, 0, city, &item, &plan, &counts) <= -9_000.0);

    let mut with_pad = game.clone();
    install_ai_test_district(&mut with_pad, city, "spaceport");
    with_pad.board_written();
    assert!(
        ai.production_value(&with_pad, 0, city, &item, &plan, &ai.counts(&with_pad, 0)) <= -9_000.0,
        "Spaceport cities keep the Science Theater Square ban even under Culture urgency"
    );
}
