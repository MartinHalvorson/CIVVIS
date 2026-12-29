use super::*;

pub(crate) fn fixture() -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(4, 24, 18, 40_025, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.hills = false;
    }
    g.players[0].civ = "Gaul".into();
    g.players[1].civ = "Gran Colombia".into();
    g.at_war.insert(pair(0, 1));
    let center = crate::hex::offset_to_axial(10, 10);
    let city = g.found_city_for(0, center, None);
    g.cities.get_mut(&city).unwrap().pop = 7;
    for tech in ["mining", "bronze_working", "iron_working", "masonry"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let enc = crate::hex::offset_to_axial(7, 10);
    let opp = crate::hex::offset_to_axial(13, 10);
    for (kind, pos) in [("encampment", enc), ("oppidum", opp)] {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city);
        g.cities.get_mut(&city).unwrap().owned_tiles.push(pos);
        assert!(
            g.complete_item(
                0,
                city,
                &Item::District {
                    district: Name::new(kind),
                    pos
                }
            ),
            "fixture must be able to complete {kind}"
        );
    }
    assert!(g.complete_item(
        0,
        city,
        &Item::Building {
            building: crate::name!("walls")
        }
    ));
    g.current = 0;
    (g, city, enc, opp)
}

#[cfg(any())]
fn construction_initializes_both_forts_without_changing_economic_family() {
    let (g, city, enc, opp) = fixture();
    assert_eq!(g.defending_districts(&g.cities[&city]).count(), 2);
    assert_eq!(g.defending_district_state(city, enc).unwrap().wall_hp, 100);
    assert_eq!(g.defending_district_state(city, opp).unwrap().wall_hp, 100);
    assert_eq!(
        g.district_family(crate::name!("oppidum")),
        crate::name!("industrial_zone")
    );
    assert_eq!(
        g.city_district_family_position(&g.cities[&city], crate::name!("industrial_zone")),
        Some(opp)
    );
}

#[cfg(any())]
fn urban_defenses_start_full_when_a_city_is_founded_after_steel() {
    for (era, expected) in [(0, 0), (6, 400)] {
        let mut g = Game::new_with(GameOptions {
            start_era: era,
            ..GameOptions::new(2, 24, 18, 40_026, 500, 0)
        });
        let pos = g.units[&g.player_unit_ids(0)[0]].pos;
        let cid = g.found_city_for(0, pos, None);
        g.turn = 5;
        let city = &g.cities[&cid];
        assert_eq!(g.city_max_wall_hp(city), expected);
        assert_eq!(city.wall_hp, expected);
        assert!(city
            .buildings
            .iter()
            .all(|building| g.rules.buildings[building].outer_defense == 0));
        assert!(!g.can_produce(
            0,
            cid,
            &Item::Project {
                project: crate::name!("repair_outer_defenses"),
            },
        ));
    }
}

#[cfg(any())]
fn researching_steel_adds_urban_defenses_without_repairing_damage() {
    let (mut g, city, enc, opp) = fixture();
    let unwalled = g.found_city_for(0, crate::hex::offset_to_axial(3, 4), None);
    let rival = g.found_city_for(1, crate::hex::offset_to_axial(20, 4), None);
    let observed = g.found_city_for(0, crate::hex::offset_to_axial(3, 14), None);
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(observed, 400);
    g.cities.get_mut(&observed).unwrap().wall_hp = 320;

    g.cities.get_mut(&city).unwrap().wall_hp = 66;
    for (pos, hp) in [(enc, 87), (opp, 10)] {
        let mut state = g.defending_district_state(city, pos).unwrap();
        state.wall_hp = hp;
        g.set_defending_district_state(city, state);
    }
    g.players[0].research = Some("steel".into());
    g.players[0].research_progress = g.tech_cost("steel");
    g.begin_turn(0);

    assert!(g.players[0].techs.contains(&crate::name!("steel")));
    assert_eq!(g.city_max_wall_hp(&g.cities[&city]), 400);
    assert_eq!(g.cities[&city].wall_hp, 366);
    assert_eq!(g.cities[&unwalled].wall_hp, 400);
    assert_eq!(g.cities[&rival].wall_hp, 0);
    assert_eq!(g.cities[&observed].wall_hp, 320);
    assert_eq!(g.defending_district_state(city, enc).unwrap().wall_hp, 387);
    assert_eq!(g.defending_district_state(city, opp).unwrap().wall_hp, 310);

    // A repeat completion cannot act as a way to repair damage.
    g.apply_tree_completion(0, true, "steel", false);
    assert_eq!(g.cities[&city].wall_hp, 366);
    assert_eq!(g.defending_district_state(city, enc).unwrap().wall_hp, 387);
}

#[cfg(any())]
fn damage_to_one_fort_preserves_the_other_fort_and_city_center() {
    let (mut g, city, enc, opp) = fixture();
    let before = g.defending_district_state(city, enc).unwrap();
    let center_hp = (g.cities[&city].hp, g.cities[&city].wall_hp);
    g.defending_district_take_damage(city, opp, (40, 40), 1.0, false);
    let after = g.defending_district_state(city, opp).unwrap();
    assert_eq!((after.hp, after.wall_hp), (99, 60));
    assert_eq!(g.defending_district_state(city, enc), Some(before));
    assert_eq!((g.cities[&city].hp, g.cities[&city].wall_hp), center_hp);
}

#[cfg(any())]
fn ranged_combat_hits_the_oppidum_pool_and_keeps_its_garrison_protected() {
    let (mut g, city, enc, opp) = fixture();
    let gun = g.spawn_test_unit("bombard", 1, (opp.0 + 1, opp.1));
    let guard = g.spawn_test_unit("warrior", 0, opp);
    let before = g.defending_district_state(city, enc).unwrap();
    g.current = 1;
    g.apply(
        1,
        &Action::Ranged {
            unit: gun,
            target: opp,
        },
    )
    .unwrap();
    assert!(g.defending_district_state(city, opp).unwrap().wall_hp < 100);
    assert_eq!(g.units[&guard].hp, 100);
    assert_eq!(g.defending_district_state(city, enc), Some(before));
}

#[cfg(any())]
fn melee_enters_and_pillages_a_depleted_oppidum_without_capturing_the_city() {
    let (mut g, city, enc, opp) = fixture();
    let attacker = g.spawn_test_unit("warrior", 1, (opp.0 + 1, opp.1));
    let mut state = g.defending_district_state(city, opp).unwrap();
    state.hp = 0;
    state.wall_hp = 0;
    g.set_defending_district_state(city, state);
    g.current = 1;
    assert_eq!(g.defending_district_at(opp), Some(city));
    g.apply(
        1,
        &Action::Attack {
            unit: attacker,
            target: opp,
        },
    )
    .unwrap();
    assert_eq!(g.units[&attacker].pos, opp);
    assert!(g.defending_district_state(city, opp).unwrap().pillaged);
    assert!(g.map.tiles[&opp].pillaged);
    assert_eq!(g.defending_district_at(opp), None);
    assert_eq!(g.cities[&city].owner, 0);
    assert_eq!(g.defending_district_state(city, enc).unwrap().hp, 100);
}

#[cfg(any())]
fn turn_boundary_resets_each_fort_and_heals_only_its_own_pool() {
    let (mut g, city, enc, opp) = fixture();
    g.cities.get_mut(&city).unwrap().encampment_struck = true;
    let mut state = g.defending_district_state(city, opp).unwrap();
    state.struck = true;
    state.extra_strikes_used = 1;
    state.hp = 65;
    g.set_defending_district_state(city, state);
    g.begin_turn(0);
    let after = g.defending_district_state(city, opp).unwrap();
    assert_eq!(
        (after.struck, after.extra_strikes_used, after.hp),
        (false, 0, 85)
    );
    assert!(!g.defending_district_state(city, enc).unwrap().struck);
}

#[cfg(any())]
fn serialization_roundtrip_keeps_depleted_pools_and_spent_shots() {
    let (mut g, city, _, opp) = fixture();
    let mut state = g.defending_district_state(city, opp).unwrap();
    state.hp = 0;
    state.wall_hp = 0;
    state.struck = true;
    g.set_defending_district_state(city, state);
    let restored: Game = serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
    assert_eq!(restored.defending_district_state(city, opp), Some(state));
}

#[cfg(any())]
fn legacy_save_without_other_fort_state_gets_one_independent_healthy_pool() {
    let (g, city, _, opp) = fixture();
    let mut value = serde_json::to_value(&g).unwrap();
    value["cities"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|saved| saved["id"].as_u64() == Some(u64::from(city)))
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("defending_districts");
    let restored: Game = serde_json::from_value(value).unwrap();
    assert_eq!(
        restored.defending_district_state(city, opp).unwrap().hp,
        100
    );
    assert_eq!(restored.cities[&city].defending_districts.len(), 1);
}

#[cfg(any())]
fn public_memory_keeps_fort_health_without_revealing_shot_history() {
    let (mut g, city, _, opp) = fixture();
    let mut state = g.defending_district_state(city, opp).unwrap();
    state.hp = 42;
    state.wall_hp = 19;
    state.struck = true;
    state.last_attacked = 99;
    g.set_defending_district_state(city, state);
    let memory = g.remember_city(&g.cities[&city]);
    let seen = memory.defending_districts[0];
    assert_eq!((seen.hp, seen.wall_hp), (42, 19));
    assert_eq!(
        (seen.struck, seen.extra_strikes_used, seen.last_attacked),
        (false, 0, 0)
    );
}

#[cfg(any())]
fn seeing_a_center_does_not_reveal_an_unseen_oppidum() {
    let (g, city, enc, _) = fixture();
    let visible = BTreeSet::from([g.cities[&city].pos, enc]);
    let memory = g.remember_city_for_viewer(&g.cities[&city], 1, &visible);
    assert!(memory.defending_districts.is_empty());
}

#[cfg(any())]
fn seeing_a_center_does_not_refresh_hidden_fort_health() {
    let (mut g, city, _, opp) = fixture();
    let mut state = g.defending_district_state(city, opp).unwrap();
    state.hp = 77;
    g.set_defending_district_state(city, state);
    let seen = BTreeSet::from([g.cities[&city].pos, opp]);
    let memory = g.remember_city_for_viewer(&g.cities[&city], 1, &seen);
    g.players[1].remembered_cities.insert(city, memory);
    state.hp = 21;
    g.set_defending_district_state(city, state);
    let center_only = BTreeSet::from([g.cities[&city].pos]);
    let memory = g.remember_city_for_viewer(&g.cities[&city], 1, &center_only);
    assert_eq!(memory.defending_districts[0].hp, 77);
}

#[cfg(any())]
fn repairing_a_pillaged_oppidum_restores_only_that_fort() {
    let (mut g, city, enc, opp) = fixture();
    let before = g.defending_district_state(city, enc).unwrap();
    let mut state = g.defending_district_state(city, opp).unwrap();
    state.hp = 0;
    state.wall_hp = 0;
    state.pillaged = true;
    g.set_defending_district_state(city, state);
    g.map.tiles.get_mut(&opp).unwrap().pillaged = true;
    let repair = Item::Repair {
        repair: crate::name!("district"),
        pos: opp,
    };
    assert!(g.can_produce(0, city, &repair));
    assert!(g.complete_item(0, city, &repair));
    assert_eq!(g.defending_district_state(city, opp).unwrap().hp, 100);
    assert!(g.defending_district_can_strike(
        &g.cities[&city],
        &g.defending_district_state(city, opp).unwrap()
    ));
    assert_eq!(g.defending_district_state(city, enc), Some(before));
}

#[cfg(any())]
fn capturing_a_city_removes_fort_state_when_the_roster_converts_to_an_industrial_zone() {
    let (mut g, city, _, opp) = fixture();
    g.players[1].techs.insert(crate::name!("apprenticeship"));
    g.capture_city(city, 1);
    assert_eq!(
        g.district_family(g.map.tiles[&opp].district.unwrap()),
        crate::name!("industrial_zone")
    );
    assert!(!g.cities[&city]
        .defending_districts
        .iter()
        .any(|state| state.pos == opp));
    assert_eq!(g.defending_district_at(opp), None);
}

#[cfg(any())]
fn the_source_of_a_district_strike_is_in_its_wire_action() {
    let action = Action::DistrictStrike {
        city: 4,
        source: (1, -2),
        target: (3, -1),
    };
    let wire = serde_json::to_value(&action).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({"type":"district_strike","city":4,"source":[1,-2],"target":[3,-1]})
    );
    let roundtrip: Action = serde_json::from_value(wire).unwrap();
    assert_eq!(
        serde_json::to_value(roundtrip).unwrap(),
        serde_json::to_value(action).unwrap()
    );
}

#[cfg(any())]
fn district_strike_rejects_another_citys_source_and_a_pillaged_source() {
    let (mut g, city, _, opp) = fixture();
    let target = (opp.0 + 1, opp.1);
    g.spawn_test_unit("warrior", 1, target);
    let other = g.found_city_for(0, crate::hex::offset_to_axial(3, 3), None);
    assert!(g
        .apply(
            0,
            &Action::DistrictStrike {
                city: other,
                source: opp,
                target
            }
        )
        .is_err());
    g.map.tiles.get_mut(&opp).unwrap().pillaged = true;
    assert!(g
        .apply(
            0,
            &Action::DistrictStrike {
                city,
                source: opp,
                target
            }
        )
        .is_err());
}

/// ★ An Oppidum seen before its city was known reaches the memory the next
/// time it is in sight. A city remembered for the first time is drawn from
/// that pass's sight alone; the turn's wider sight still held the Oppidum's
/// tile from the earlier pass, so the next pass that saw it again found no
/// new district in sight and skipped the cities.
#[cfg(any())]
fn an_oppidum_seen_before_its_city_was_known_reaches_the_memory() {
    let (mut g, city, _, opp) = fixture();
    // They have met: a first meeting would show seat 1 the city.
    g.record_contact(1, g.cities[&city].owner);
    let center = g.cities[&city].pos;
    g.track_fog_memory = true;
    let place = |g: &mut Game, at: Pos| {
        g.visibility_suppressed = true;
        let unit = g.spawn_unit("warrior", 1, at);
        g.visibility_suppressed = false;
        unit
    };
    let lift = |g: &mut Game, unit: u32| {
        g.visibility_suppressed = true;
        g.remove_unit(unit);
        g.visibility_suppressed = false;
    };
    let sees = |g: &Game, pos: Pos| g.sees(&g.player_vision_frame(1), pos);
    // Seat 1 sees the Oppidum from two tiles east of it, not the centre.
    let east = crate::hex::offset_to_axial(15, 10);
    let watcher = place(&mut g, east);
    g.refresh_player_visibility(1);
    assert!(sees(&g, opp) && !sees(&g, center));
    assert!(!g.players[1].remembered_cities.contains_key(&city));
    // A scout west of the city sees the centre, not the Oppidum: the city is
    // remembered without it.
    lift(&mut g, watcher);
    let scout = place(&mut g, crate::hex::offset_to_axial(8, 10));
    g.refresh_player_visibility(1);
    assert!(sees(&g, center) && !sees(&g, opp));
    assert!(g.players[1].remembered_cities[&city]
        .defending_districts
        .is_empty());
    // The watcher is back: the Oppidum is in sight again.
    lift(&mut g, scout);
    place(&mut g, east);
    g.refresh_player_visibility(1);
    assert!(sees(&g, opp) && !sees(&g, center));
    assert_eq!(
        g.players[1].remembered_cities[&city]
            .defending_districts
            .iter()
            .map(|d| d.pos)
            .collect::<Vec<_>>(),
        vec![opp],
        "the Oppidum in sight is remembered"
    );
}

#[cfg(any())]
fn a_point_of_production_mends_ten_points_of_wall() {
    let (mut g, city, _, _) = fixture();
    let repair = Item::Project {
        project: crate::name!("repair_outer_defenses"),
    };
    g.turn = 20;
    let made = g.city_yields(city).production * g.item_prod_mult(0, city, Some(&repair));
    let mended = (made * 10.0).floor() as i32;
    assert!(
        (10..100).contains(&mended),
        "one turn is not enough: {made}"
    );
    {
        let city = g.cities.get_mut(&city).unwrap();
        city.wall_hp = 0;
        city.production = 0.0;
        city.queue = vec![repair.clone()];
    }
    assert_eq!(g.item_cost_for_city(0, city, &repair), 10.0);
    g.process_city(0, city);
    assert_eq!(g.cities[&city].wall_hp, mended);
    assert_eq!(g.cities[&city].queue.first(), Some(&repair));
    assert_eq!(
        g.item_cost_for_city(0, city, &repair),
        f64::from(100 - mended) / 10.0
    );
    for _ in 0..10 {
        g.process_city(0, city);
    }
    assert_eq!(g.cities[&city].wall_hp, 100);
    assert_ne!(g.cities[&city].queue.first(), Some(&repair));
}

/// Whole points a turn, and nothing kept of a part of one.
#[cfg(any())]
fn a_repair_keeps_no_part_of_a_point() {
    let (mut g, city, _, _) = fixture();
    let repair = mend_walls();
    g.turn = 20;
    let made = g.city_yields(city).production * g.item_prod_mult(0, city, Some(&repair));
    let begin = |g: &mut Game, left_over: f64, standing: i32| {
        let city = g.cities.get_mut(&city).unwrap();
        city.wall_hp = standing;
        (city.production, city.leftover_production) = (left_over, left_over);
        city.queue = vec![mend_walls()];
    };
    // Half a point over whole ones.
    let part = 1.05 - (made * 10.0).fract() / 10.0;
    begin(&mut g, part, 0);
    g.process_city(0, city);
    let mended = g.cities[&city].wall_hp;
    assert_eq!(mended, ((made + part) * 10.0).floor() as i32);
    assert_eq!(g.cities[&city].production, 0.0);

    // The last turn is charged the menu's price: a tenth of the wall, and on
    // Online half of that.
    for (speed, price) in [
        (crate::setup::GameSpeed::Standard, 1.0),
        (crate::setup::GameSpeed::Online, 0.0),
    ] {
        g.game_speed = speed;
        begin(&mut g, 0.0, 85);
        let plain = g.city_yields(city).production;
        g.process_city(0, city);
        assert_eq!(g.cities[&city].wall_hp, 100);
        assert_eq!(
            g.cities[&city].leftover_production,
            plain - price,
            "{speed:?}"
        );
    }
}

fn mend_walls() -> Item {
    Item::Project {
        project: crate::name!("repair_outer_defenses"),
    }
}

fn break_wall(g: &mut Game, city: u32, pos: Pos, standing: i32) {
    let mut fort = g.defending_district_state(city, pos).unwrap();
    fort.wall_hp = standing;
    g.set_defending_district_state(city, fort);
}

#[cfg(any())]
fn one_repair_mends_every_wall_of_the_city_side_by_side() {
    let (mut g, city, enc, opp) = fixture();
    g.turn = 20;
    assert!(!g.can_produce(0, city, &mend_walls()));
    g.cities.get_mut(&city).unwrap().wall_hp = 95;
    break_wall(&mut g, city, enc, 40);
    break_wall(&mut g, city, opp, 80);
    // The larger gap is the price, not the sum of them.
    assert_eq!(g.item_cost_for_city(0, city, &mend_walls()), 6.0);
    {
        let city = g.cities.get_mut(&city).unwrap();
        city.queue = vec![mend_walls()];
        city.production = 6.0;
    }
    g.process_city(0, city);
    assert_eq!(g.cities[&city].wall_hp, 100);
    assert_eq!(g.defending_district_state(city, enc).unwrap().wall_hp, 100);
    assert_eq!(g.defending_district_state(city, opp).unwrap().wall_hp, 100);
    assert_ne!(g.cities[&city].queue.first(), Some(&mend_walls()));
}

#[cfg(any())]
fn a_broken_fort_wall_is_on_offer_by_itself() {
    let (mut g, city, enc, _) = fixture();
    g.turn = 20;
    break_wall(&mut g, city, enc, 52);
    assert!(g.can_produce(0, city, &mend_walls()));
    assert!(g.producible_items(0, city).contains(&mend_walls()));
    let quiet = g.defending_district_state(city, enc).unwrap();
    for (hit, pillaged, offered) in [(18, false, false), (17, false, true), (0, true, false)] {
        let mut fort = quiet;
        fort.last_attacked = hit;
        fort.pillaged = pillaged;
        g.set_defending_district_state(city, fort);
        assert_eq!(
            g.can_produce(0, city, &mend_walls()),
            offered,
            "hit on turn {hit}, pillaged {pillaged}"
        );
    }
    // Nor while the City Center lies in ruins.
    g.set_defending_district_state(city, quiet);
    assert!(g.can_produce(0, city, &mend_walls()));
    g.cities.get_mut(&city).unwrap().center_pillaged = true;
    g.query_memo.producible.borrow_mut().clear();
    assert!(!g.can_produce(0, city, &mend_walls()));
    assert!(!g.producible_items(0, city).contains(&mend_walls()));
}
