use super::*;

pub(super) fn game_with_spy_cities(seed: u64) -> (Game, u32, u32, Pos) {
    let mut game = Game::new_full(2, 24, 16, seed, 250, 0, false);
    // Nobody spies on, or ransoms an operative back from, an empire they
    // have never met.
    game.record_contact(0, 1);
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        cities.push(game.found_city_for(pid, game.units[&settler].pos, None));
    }
    let target = cities[1];
    let district = game.cities[&target]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&target].pos)
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&district).unwrap();
        tile.district = Some(crate::name!("commercial_hub"));
        tile.feature = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    game.cities
        .get_mut(&target)
        .unwrap()
        .districts
        .insert(crate::name!("commercial_hub"), district);
    game.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("market"));
    game.players[0].explored.insert(game.cities[&target].pos);
    (game, cities[0], target, district)
}

/// A Spy in a city that turns free keeps every mission, and unrest there makes the city
/// lean to the Spy's owner.
#[test]
fn a_spy_in_a_city_turned_free_wins_it_over() {
    let (mut game, _, target, _) = game_with_spy_cities(88_131);
    let (spy, center) = (900, game.cities[&target].pos);
    game.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(target),
            ready_turn: game.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let offered = |game: &Game| -> BTreeSet<String> {
        game.spy_operation_actions(&game.spies[&spy], &game.cities[&target])
            .into_iter()
            .filter_map(|action| match action {
                Action::SpyMission { mission, .. } => Some(mission),
                _ => None,
            })
            .collect()
    };
    let before = offered(&game);
    assert!(before.contains("foment_unrest") && before.contains("siphon_funds"));

    let free = game.ensure_free_city_player();
    game.cities.get_mut(&target).unwrap().owner = free;
    assert_eq!(offered(&game), before);

    let loyalty = game.cities[&target].loyalty;
    let mission = SpyMission {
        kind: "foment_unrest".to_string(),
        city: target,
        target: center,
        started: game.turn,
        ends: game.turn,
    };
    game.apply_spy_mission_effect(spy, &mission, true);
    let city = &game.cities[&target];
    assert_eq!(city.loyalty, loyalty - 20.0);
    assert_eq!(city.free_city_pressure[&0], 100.0);
}

#[test]
fn spies_train_to_capacity_assign_run_sources_and_survive_saves() {
    let (mut game, home, target, district) = game_with_spy_cities(774_260);
    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    let item = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert!(game.can_produce(0, home, &item));
    assert!(game.complete_item(0, home, &item));
    let spy = *game.spies.keys().next().unwrap();
    assert!(!game.units.values().any(|unit| unit.kind == "spy"));
    assert!(!game.can_produce(0, home, &item), "capacity one is full");

    let assignment = Action::AssignSpy { spy, city: target };
    let legal = game.legal_spy_actions(0, spy);
    assert!(
        legal.contains(&assignment),
        "home={home} target={target} target_owner={} alive={} alliance={:?} spy_city={:?}; legal={legal:?}",
        game.cities[&target].owner,
        game.players[game.cities[&target].owner].alive,
        game.alliance_with(0, game.cities[&target].owner),
        game.spies[&spy].city
    );
    game.apply(0, &assignment).unwrap();
    game.turn = game.spies[&spy].ready_turn;
    assert!(game
        .legal_spy_actions(0, spy)
        .contains(&Action::SpyMission {
            spy,
            mission: "siphon_funds".to_string(),
            target: district,
        }));
    game.apply(
        0,
        &Action::SpyMission {
            spy,
            mission: "gain_sources".to_string(),
            target: game.cities[&target].pos,
        },
    )
    .unwrap();
    let ends = game.spies[&spy].mission.as_ref().unwrap().ends;
    assert_eq!(ends, game.turn + 8);

    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.spies[&spy].mission, game.spies[&spy].mission);
    restored.turn = ends;
    restored.process_spies(0);
    assert_eq!(restored.spies[&spy].sources_city, Some(target));
    assert_eq!(restored.spies[&spy].sources_until, ends + 24);
}

#[test]
fn counterspies_reduce_operation_odds_and_successful_siphons_transfer_gold() {
    let (mut game, home, target, district) = game_with_spy_cities(774_261);
    let attacker = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        attacker,
        Spy {
            id: attacker,
            owner: 0,
            level: 1,
            promotions: ["con_artist".to_string()].into_iter().collect(),
            city: Some(target),
            ready_turn: game.turn,
            mission: None,
            sources_city: Some(target),
            sources_until: game.turn + 24,
            captured_by: None,
        },
    );
    let defender = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        defender,
        Spy {
            id: defender,
            owner: 1,
            level: 2,
            promotions: ["seduction".to_string()].into_iter().collect(),
            city: Some(target),
            ready_turn: game.turn,
            mission: Some(SpyMission {
                kind: "counterspy".to_string(),
                city: target,
                target: district,
                started: game.turn,
                ends: game.turn + 16,
            }),
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let mission = SpyMission {
        kind: "siphon_funds".to_string(),
        city: target,
        target: district,
        started: game.turn,
        ends: game.turn + 8,
    };
    let defended = game.spy_success_chance(attacker, &mission);
    let mut undefended = game.clone();
    undefended.spies.remove(&defender);
    assert!(undefended.spy_success_chance(attacker, &mission) > defended);

    game.spies.remove(&defender);
    game.players[1].gold = 200.0;
    let attacker_gold = game.players[0].gold;
    game.apply_spy_mission_effect(attacker, &mission, true);
    assert!(game.players[0].gold > attacker_gold);
    assert_eq!(game.players[1].gold, 200.0);
    assert!(game.cities[&target].siphoned.owed > 0);
    assert_eq!(game.spies[&attacker].city, Some(target));
    assert_eq!(game.cities[&home].owner, 0);
}

fn install_spy_district(game: &mut Game, city: u32, district: &str) -> Pos {
    let center = game.cities[&city].pos;
    let position = game
        .wdisk(center, 2)
        .into_iter()
        .find(|position| {
            *position != center
                && game.map.get(*position).is_some()
                && game.map.tiles[position].district.is_none()
        })
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.owner_city = Some(city);
        tile.district = Some(Name::new(district));
        tile.feature = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let city = game.cities.get_mut(&city).unwrap();
    if !city.owned_tiles.contains(&position) {
        city.owned_tiles.push(position);
    }
    city.districts.insert(Name::new(district), position);
    position
}

/// Units.xml:769 has no PrereqCivic on UNIT_SPY. The Agency's
/// GOV_GRANT_SPY and GOV_ADD_SPY_UNIT (Expansion1_Buildings.xml:187-188)
/// give it its own slot. In civvis-t12-20261222T081858Z at turn 88 the
/// host offered a replacement in eight cities before Diplomatic Service.
#[test]
fn the_agency_can_replace_a_lost_spy_before_diplomatic_service() {
    let (mut game, home, _, _) = game_with_spy_cities(774_272);
    install_spy_district(&mut game, home, "government_plaza");
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert_eq!(game.spy_capacity(0), 0);
    assert!(!game.can_produce(0, home, &spy));

    let agency = Item::Building {
        building: crate::name!("intelligence_agency"),
    };
    assert!(game.complete_item(0, home, &agency));
    assert_eq!(game.spy_capacity(0), 1);
    assert_eq!(game.spy_agents(0), 1);
    assert!(!game.can_produce(0, home, &spy));

    let agent = *game.spies.keys().next().unwrap();
    game.spies.remove(&agent);
    assert!(!game.players[0]
        .civics
        .contains(&crate::name!("diplomatic_service")));
    assert!(game.can_produce(0, home, &spy));
    assert!(game.producible_items(0, home).contains(&spy));
    assert!(game.complete_item(0, home, &spy));
    assert_eq!(game.spy_agents(0), 1);
    assert!(!game.can_produce(0, home, &spy));
}

#[test]
fn the_agency_grants_one_spy_in_its_city_and_counts_toward_the_next_quote() {
    let (mut game, home, _, _) = game_with_spy_cities(774_272);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    install_spy_district(&mut game, home, "government_plaza");
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    let agency = Item::Building {
        building: crate::name!("intelligence_agency"),
    };
    // Khmer in civvis-t11-20261212T012206Z trained its first Spy, then
    // finished the Agency on turn 117. The next quote was 187 on turn 121.
    assert_eq!(game.item_cost_for_city(0, home, &spy), 112.0);
    assert!(game.complete_item(0, home, &spy));
    assert_eq!(game.item_cost_for(0, &spy), 150.0);
    let before = game.spy_capacity(0);
    let new_id = game.next_id;
    assert!(game.complete_item(0, home, &agency));
    assert_eq!(game.spy_capacity(0), before + 1);
    assert_eq!(game.spy_agents(0), 2);
    assert_eq!(game.spies[&new_id].city, Some(home));
    assert_eq!(game.spies[&new_id].ready_turn, game.turn);
    assert_eq!(game.spies[&new_id].level, 0);
    assert_eq!(game.item_cost_for_city(0, home, &spy), 187.0);
    assert!(!game.can_produce(0, home, &spy));
    assert!(game.complete_item(0, home, &agency));
    assert_eq!(
        game.spy_agents(0),
        2,
        "a stale queued Agency gives no second grant"
    );
    game.spies.remove(&new_id);
    let mut loaded: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(loaded.can_produce(0, home, &spy));
    assert_eq!(
        loaded.item_cost_for(0, &spy),
        187.0,
        "a loss only frees a slot"
    );
    assert!(loaded.complete_item(0, home, &spy));
    assert_eq!(loaded.item_cost_for(0, &spy), 225.0);
    assert_eq!(loaded.item_cost_for(1, &spy), 112.0);
}

#[test]
fn the_spy_curve_keeps_survivors_from_old_saves_and_defers_to_the_host() {
    let (mut game, home, _, _) = game_with_spy_cities(774_273);
    game.game_speed = crate::setup::GameSpeed::Standard;
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert_eq!(game.item_cost_for(0, &spy), 225.0);
    assert!(game.complete_item(0, home, &spy));
    game.players[0].counters.remove("trained:spy");
    assert_eq!(game.item_cost_for(0, &spy), 300.0);
    assert!(game.complete_item(0, home, &spy));
    assert_eq!(game.item_cost_for(0, &spy), 375.0);
    game.game_speed = crate::setup::GameSpeed::Online;
    for quote in [187.0, 225.0, 262.0, 300.0, 337.0, 375.0, 412.0, 450.0] {
        assert_eq!(game.item_cost_for(0, &spy), quote);
        assert!(game.complete_item(0, home, &spy));
    }
    let entry = HostMenuEntry {
        cost: Some(337.0),
        turns: Some(4.0),
    };
    game.replace_host_menus(
        [(home, [(Game::production_block_key(&spy), entry)].into())].into(),
        Default::default(),
        Default::default(),
    );
    assert_eq!(game.item_cost_for_city(0, home, &spy), 337.0);
}

#[test]
fn spy_production_purchase_maintenance_and_promotion_rules_execute() {
    let (mut game, home, _, _) = game_with_spy_cities(774_262);
    assert_eq!(Game::SPY_PROMOTIONS.len(), 17);
    assert_eq!(
        Game::SPY_PROMOTIONS
            .into_iter()
            .collect::<BTreeSet<_>>()
            .len(),
        17
    );
    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    let item = Item::Unit {
        unit: crate::name!("spy"),
    };
    let base_multiplier = game.item_prod_mult(0, home, Some(&item));
    game.players[0]
        .policies
        .insert(crate::name!("machiavellianism"));
    assert_eq!(
        game.item_prod_mult(0, home, Some(&item)),
        base_multiplier + 0.5
    );
    assert!(game.do_buy(0, home, "spy", "gold").is_err());
    let upkeep_before = game.unit_gold_maintenance(0);
    assert!(game.complete_item(0, home, &item));
    let spy_id = *game.spies.keys().next().unwrap();
    assert_eq!(game.unit_gold_maintenance(0), upkeep_before + 4.0);

    game.spies.get_mut(&spy_id).unwrap().level = 1;
    let first_offer = game.available_spy_promotions(spy_id);
    assert_eq!(first_offer.len(), 3);
    assert!(game.do_promote_spy(0, spy_id, &first_offer[0]).is_ok());
    game.spies.get_mut(&spy_id).unwrap().level = 2;
    game.players[0]
        .policies
        .insert(crate::name!("future_counter_science"));
    assert_eq!(game.available_spy_promotions(spy_id).len(), 16);
}

#[test]
fn every_targeted_spy_operation_has_an_executable_effect() {
    let (mut game, _, target, commercial) = game_with_spy_cities(774_263);
    game.turn = 20;
    game.world_era = 6;
    let campus = install_spy_district(&mut game, target, "campus");
    let theater = install_spy_district(&mut game, target, "theater_square");
    let industrial = install_spy_district(&mut game, target, "industrial_zone");
    let neighborhood = install_spy_district(&mut game, target, "neighborhood");
    let spaceport = install_spy_district(&mut game, target, "spaceport");
    let dam = install_spy_district(&mut game, target, "dam");
    let floodplain = game
        .wdisk(game.cities[&target].pos, 2)
        .into_iter()
        .find(|position| {
            game.map.get(*position).is_some()
                && !matches!(*position, p if p == game.cities[&target].pos)
                && !game.cities[&target]
                    .districts
                    .iter()
                    .any(|(_, p)| *p == *position)
        })
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&floodplain).unwrap();
        tile.owner_city = Some(target);
        tile.feature = Some(crate::name!("floodplains"));
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = false;
    }
    game.map.set_floodplains(vec![vec![dam, floodplain]]);
    game.cities
        .get_mut(&target)
        .unwrap()
        .owned_tiles
        .push(floodplain);
    game.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .extend([crate::name!("amphitheater"), crate::name!("workshop")]);
    game.players[1]
        .counters
        .insert("great_work:writing".to_string(), 1);
    game.players[1].techs.insert(crate::name!("writing"));
    game.players[1].gold = 500.0;
    game.players[1].governors.push(target);
    game.players[1].governor_roster.insert(
        "pingala".to_string(),
        GovernorState {
            city: Some(target),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    let barbarian = game.players.len();
    let mut barb = Player::new(barbarian, "Barbarians", true);
    barb.is_barbarian = true;
    game.players.push(barb);
    game.barb_pid = Some(barbarian);
    let spy_id = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        spy_id,
        Spy {
            id: spy_id,
            owner: 0,
            level: 1,
            promotions: BTreeSet::new(),
            city: Some(target),
            ready_turn: game.turn,
            mission: None,
            sources_city: Some(target),
            sources_until: game.turn + 24,
            captured_by: None,
        },
    );
    let legal: BTreeSet<String> = game
        .spy_operation_actions(&game.spies[&spy_id], &game.cities[&target])
        .into_iter()
        .filter_map(|action| match action {
            Action::SpyMission { mission, .. } => Some(mission),
            _ => None,
        })
        .collect();
    for mission in [
        "listening_post",
        "siphon_funds",
        "steal_tech_boost",
        "great_work_heist",
        "sabotage_production",
        "recruit_partisans",
        "foment_unrest",
        "neutralize_governor",
        "disrupt_rocketry",
        "breach_dam",
    ] {
        assert!(legal.contains(mission), "missing mission {mission}");
    }
    let mission_turn = game.turn;
    let target_center = game.cities[&target].pos;
    let mission = move |kind: &str, target_position: Pos| SpyMission {
        kind: kind.to_string(),
        city: target,
        target: target_position,
        started: mission_turn,
        ends: mission_turn + 8,
    };

    let attacker_gold = game.players[0].gold;
    // One more than the city earns, for each turn the mission took.
    let hauled = 8.0 * (game.city_yields(target).gold.floor() + 1.0);
    game.apply_spy_mission_effect(spy_id, &mission("siphon_funds", commercial), true);
    assert_eq!(game.players[0].gold, attacker_gold + hauled);
    game.apply_spy_mission_effect(spy_id, &mission("steal_tech_boost", campus), true);
    assert!(game.players[0]
        .boosted_techs
        .contains(&crate::name!("writing")));
    game.apply_spy_mission_effect(spy_id, &mission("great_work_heist", theater), true);
    assert_eq!(game.players[0].counters["great_work:writing"], 1);
    game.apply_spy_mission_effect(spy_id, &mission("sabotage_production", industrial), true);
    assert!(game.cities[&target]
        .pillaged_buildings
        .contains(&Name::new("workshop")));
    let partisans_before = game
        .units
        .values()
        .filter(|unit| unit.owner == barbarian)
        .count();
    game.players[1].techs.insert(crate::name!("bronze_working"));
    game.apply_spy_mission_effect(spy_id, &mission("recruit_partisans", neighborhood), true);
    assert!(
        game.units
            .values()
            .filter(|unit| unit.owner == barbarian)
            .count()
            > partisans_before
    );
    game.apply_spy_mission_effect(spy_id, &mission("foment_unrest", target_center), true);
    // Shipped -15 base, -5 per Spy level, off a full-Loyalty city. This Spy has
    // gained a level and is of the second.
    assert_eq!(game.cities[&target].loyalty, 75.0);
    game.apply_spy_mission_effect(spy_id, &mission("neutralize_governor", target_center), true);
    // Shipped ESPIONAGE_NEUTRALIZE_GOVERNOR_BASE_TURNS 6, and the Spy's level.
    let pingala = &game.players[1].governor_roster["pingala"];
    assert_eq!(pingala.disabled_until, game.turn + 8);
    assert_eq!(pingala.city, None, "he has to be sent back");
    game.cities.get_mut(&target).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    game.cities.get_mut(&target).unwrap().production = 100.0;
    game.apply_spy_mission_effect(spy_id, &mission("disrupt_rocketry", spaceport), true);
    assert!(game.map.tiles[&spaceport].pillaged);
    assert_eq!(
        game.cities[&target].production, 100.0,
        "the mission pillages; the project keeps its Production"
    );
    game.apply_spy_mission_effect(spy_id, &mission("breach_dam", dam), true);
    assert!(game.map.tiles[&dam].pillaged);
    let valley = &game.map.tiles[&floodplain];
    assert!(valley.pillaged && valley.improvement == Some(crate::name!("farm")));
}

#[test]
fn listening_posts_and_city_state_scandals_change_diplomatic_information() {
    let mut game = Game::new_full(2, 24, 16, 774_264, 250, 1, false);
    let cities: Vec<u32> = (0..2)
        .map(|pid| {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None)
        })
        .collect();
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    let spy_id = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        spy_id,
        Spy {
            id: spy_id,
            owner: 0,
            level: 2,
            promotions: BTreeSet::new(),
            city: Some(cities[1]),
            ready_turn: game.turn,
            mission: Some(SpyMission {
                kind: "listening_post".to_string(),
                city: cities[1],
                target: game.cities[&cities[1]].pos,
                started: game.turn,
                ends: game.turn + 8,
            }),
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    assert_eq!(game.diplomatic_visibility(0, 1), 2.0);
    // A second post adds nothing: with a Trade Route and two posts in one
    // rival's cities, all 18 logged readings stood at 2.
    let mut second = game.spies[&spy_id].clone();
    second.id = game.next_id;
    second.level = 1;
    game.next_id += 1;
    let second_id = second.id;
    game.spies.insert(second_id, second);
    assert_eq!(game.diplomatic_visibility(0, 1), 2.0);
    game.spies.remove(&second_id);

    // Civ VI refused all 11 scandals where the Spy's own civilization alone had Envoys, and
    // none of 10 where another had some.
    game.players[0].envoys.push((minor, 3));
    let city_state = game.player_city_ids(minor)[0];
    let offered = |game: &Game| {
        let menu = game.spy_operation_actions(&game.spies[&spy_id], &game.cities[&city_state]);
        menu.iter().any(|action| {
            matches!(action, Action::SpyMission { mission, .. } if mission == "fabricate_scandal")
        })
    };
    assert!(!offered(&game));
    game.players[1].envoys.push((minor, 7));
    assert!(offered(&game));
    let scandal = SpyMission {
        kind: "fabricate_scandal".to_string(),
        city: city_state,
        target: game.cities[&city_state].pos,
        started: game.turn,
        ends: game.turn + 16,
    };
    game.spies.get_mut(&spy_id).unwrap().city = Some(city_state);
    game.spies.get_mut(&spy_id).unwrap().mission = None;
    game.apply_spy_mission_effect(spy_id, &scandal, true);
    // Shipped ESPIONAGE_FABRICATE_SCANDAL_BASE_ENVOYS_REMOVED 2 plus
    // _LEVEL_ENVOYS_REMOVED 1 per Spy level, a fresh one being of the first,
    // taken off the rival holding the most Envoys there.
    let removed = 3 + game.spies[&spy_id].level.max(0);
    assert_eq!(game.envoys_at(1, minor), 7 - removed);
    assert_eq!(game.envoys_at(0, minor), 3);
}

#[test]
fn a_civilization_cannot_imprison_its_own_spy() {
    let (mut game, _home, target, _) = game_with_spy_cities(774_266);
    // The operative's own civilization takes the target city while its
    // operations are still running inside it.
    game.cities.get_mut(&target).unwrap().owner = 0;

    // Detection, escape and capture are all dice rolls, so one resolution
    // proves nothing; walk the generator far enough to cover every branch
    // the old code could take.
    for _ in 0..64 {
        let spy_id = game.next_id;
        game.next_id += 1;
        game.spies.insert(
            spy_id,
            Spy {
                id: spy_id,
                owner: 0,
                level: 1,
                promotions: Default::default(),
                city: Some(target),
                ready_turn: 0,
                mission: Some(SpyMission {
                    kind: "fabricate_scandal".to_string(),
                    city: target,
                    target: game.cities[&target].pos,
                    started: game.turn,
                    ends: game.turn,
                }),
                sources_city: None,
                sources_until: 0,
                captured_by: None,
            },
        );
        game.resolve_spy_mission(spy_id);

        let spy = game
            .spies
            .get(&spy_id)
            .expect("an operative is not lost to its own police");
        assert_eq!(
            spy.captured_by, None,
            "there is no counterparty to ransom a spy back from yourself"
        );
        assert!(
            spy.mission.is_none(),
            "the operation has nothing left to rob"
        );
        assert!(
            spy.ready_turn < u32::MAX,
            "the operative comes home usable rather than pinning its slot shut"
        );
    }
}

#[test]
fn captured_spies_remain_imprisoned_until_a_release_trade() {
    let (mut game, home, target, _) = game_with_spy_cities(774_265);
    let spy_id = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        spy_id,
        Spy {
            id: spy_id,
            owner: 0,
            level: 2,
            promotions: ["technologist".to_string(), "ace_driver".to_string()]
                .into_iter()
                .collect(),
            city: Some(target),
            ready_turn: u32::MAX,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: Some(1),
        },
    );

    game.turn = 120;
    game.process_spies(0);
    assert_eq!(game.spies[&spy_id].captured_by, Some(1));
    assert!(game.legal_spy_actions(0, spy_id).is_empty());

    game.players[0].gold = 500.0;
    game.players[0].gold_per_turn = 10.0;
    assert!(game.quick_deals(0).iter().any(|deal| {
        deal.partner == 1
            && deal.category == "recover_spy"
            && deal.request.captured_spies == vec![spy_id]
    }));
    let request = DealItems {
        captured_spies: vec![spy_id],
        ..DealItems::default()
    };
    let (worth, cost) = (
        game.receive_items_value(0, 1, &request),
        game.give_items_cost(1, 0, &request),
    );
    let offer = DealItems {
        gold: ((worth + cost) / 2.0).round(),
        ..DealItems::default()
    };
    game.do_trade(0, 1, &offer, &request).unwrap();
    let released = &game.spies[&spy_id];
    assert_eq!(released.captured_by, None);
    assert_eq!(released.city, Some(home));
    assert_eq!(released.ready_turn, game.turn);
    assert!(game
        .legal_spy_actions(0, spy_id)
        .iter()
        .any(|action| { matches!(action, Action::AssignSpy { spy, .. } if *spy == spy_id) }));
}

#[test]
fn espionage_pact_uses_its_stock_era_window_and_operation_effects() {
    let (mut game, _, target, commercial) = game_with_spy_cities(774_266);
    game.world_era = 3;
    assert!(!game
        .regular_congress_candidates()
        .iter()
        .any(|resolution| resolution.id == "espionage_pact"));
    game.world_era = 4;
    let pact = game
        .regular_congress_candidates()
        .into_iter()
        .find(|resolution| resolution.id == "espionage_pact")
        .unwrap();
    assert!(pact.choices.contains(&"A:siphon_funds".to_string()));
    assert!(pact.choices.contains(&"B:siphon_funds".to_string()));
    game.world_era = 7;
    assert!(!game
        .regular_congress_candidates()
        .iter()
        .any(|resolution| resolution.id == "espionage_pact"));

    let spy_id = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        spy_id,
        Spy {
            id: spy_id,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(target),
            ready_turn: game.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let mission = SpyMission {
        kind: "siphon_funds".to_string(),
        city: target,
        target: commercial,
        started: game.turn,
        ends: game.turn + 8,
    };
    let baseline = game.spy_effective_level(spy_id, &mission);
    game.active_congress_effects.push(CongressEffect {
        resolution: "espionage_pact".to_string(),
        outcome: "A".to_string(),
        target: "siphon_funds".to_string(),
        expires: game.turn + 30,
    });
    assert_eq!(game.spy_effective_level(spy_id, &mission), baseline + 2);

    game.active_congress_effects.clear();
    game.active_congress_effects.push(CongressEffect {
        resolution: "espionage_pact".to_string(),
        outcome: "B".to_string(),
        target: "siphon_funds".to_string(),
        expires: game.turn + 30,
    });
    let operations = game.spy_operation_actions(&game.spies[&spy_id], &game.cities[&target]);
    assert!(!operations.iter().any(
        |action| matches!(action, Action::SpyMission { mission, .. } if mission == "siphon_funds")
    ));
    assert!(operations.iter().any(
        |action| matches!(action, Action::SpyMission { mission, .. } if mission == "foment_unrest")
    ));
}

/// A Spy holding one promotion, ready in `city`, with no mission running.
///
/// `level` matches the number of promotions held, so `spy_needs_promotion` is
/// false and `legal_spy_actions` offers missions rather than promotion cards.
pub(super) fn spy_with(game: &mut Game, owner: usize, city: u32, promotion: &str) -> u32 {
    let id = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        id,
        Spy {
            id,
            owner,
            level: !promotion.is_empty() as i64,
            promotions: if promotion.is_empty() {
                BTreeSet::new()
            } else {
                [promotion.to_string()].into_iter().collect()
            },
            city: Some(city),
            ready_turn: game.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    id
}

/// Of 170 Spies of ours whose city changed hands in the logs, 158 stood in our capital in
/// the next row, their mission dropped, and many were sent out again the same turn.
#[test]
fn spies_leave_a_city_that_changes_hands_or_is_razed() {
    let (mut base, home, capital, _) = game_with_spy_cities(88_131);
    let mut sites: Vec<Pos> = base.map.tiles.keys().copied().collect();
    sites.sort_unstable();
    let site = sites.into_iter().find(|site| {
        let free = |city: &City| base.wdist(city.pos, *site) > 3;
        base.cities.values().all(free) && !base.rules.is_water(&base.map.tiles[site])
    });
    let target = base.found_city_for(1, site.unwrap(), None);
    let busy = spy_with(&mut base, 0, target, "");
    let guard = spy_with(&mut base, 1, target, "");
    let coming = spy_with(&mut base, 0, target, "");
    let elsewhere = spy_with(&mut base, 0, capital, "");
    let held = spy_with(&mut base, 0, target, "");
    base.spies.get_mut(&coming).unwrap().ready_turn = base.turn + 3;
    base.spies.get_mut(&held).unwrap().captured_by = Some(1);
    base.spies.get_mut(&busy).unwrap().mission = Some(SpyMission {
        kind: "siphon_funds".to_string(),
        city: target,
        target: base.cities[&target].pos,
        started: base.turn,
        ends: base.turn + 4,
    });

    let mut kept = base.clone();
    kept.capture_city(target, 0);
    kept.do_keep_city(0, target).unwrap();
    let mut razed = base.clone();
    razed.capture_city(target, 0);
    razed.do_raze_city(0, target).unwrap();
    let mut freed = base.clone();
    freed.revolt_to_free_cities(target, 0);
    for game in [&kept, &razed, &freed] {
        assert_eq!(game.spies[&busy].city, Some(home));
        assert_eq!(game.spies[&busy].mission, None);
        assert_eq!(game.spies[&busy].ready_turn, game.turn);
        assert_eq!(game.spies[&guard].city, Some(capital));
        assert_eq!(game.spies[&elsewhere].city, Some(capital));
        assert_eq!(game.spies[&held].captured_by, Some(1));
        // One still travelling turns back at its owner's next turn.
        assert_eq!(game.spies[&coming].city, Some(home));
        assert_eq!(game.spies[&coming].ready_turn, game.turn + 1);
    }
}

/// "Your agent has exited the city to honor the terms of your new alliance with its owner."
/// One still on its way arrives all the same.
#[test]
fn new_allies_call_their_spies_home() {
    let (mut game, home, target, _) = game_with_spy_cities(88_131);
    let abroad = spy_with(&mut game, 0, target, "");
    let guard = spy_with(&mut game, 1, target, "");
    let visitor = spy_with(&mut game, 1, home, "");
    let coming = spy_with(&mut game, 0, target, "");
    let arrives = game.turn + 3;
    game.spies.get_mut(&coming).unwrap().ready_turn = arrives;
    game.allied_spies_leave(0, 1);
    assert_eq!(game.spies[&coming].city, Some(target));
    assert_eq!(game.spies[&coming].ready_turn, arrives);
    assert_eq!(game.spies[&abroad].city, Some(home));
    assert_eq!(game.spies[&guard].city, Some(target));
    assert_eq!(game.spies[&visitor].city, Some(target));
}

#[test]
fn operation_turns_follow_game_speed_and_counterspies_keep_their_full_posting() {
    use crate::setup::GameSpeed::*;
    let (mut game, home, target, _) = game_with_spy_cities(774_281);
    let spy = spy_with(&mut game, 0, target, "");
    let guard = spy_with(&mut game, 0, home, "linguist");
    for (speed, short, long) in [
        (Online, 4, 8),
        (Standard, 8, 16),
        (Epic, 12, 24),
        (Marathon, 24, 48),
    ] {
        game.game_speed = speed;
        let agent = &game.spies[&spy];
        for kind in [
            "gain_sources",
            "listening_post",
            "disrupt_rocketry",
            "great_work_heist",
        ] {
            assert_eq!(
                game.spy_mission_duration(agent, kind),
                Some(short),
                "{kind}"
            );
        }
        assert_eq!(
            game.spy_mission_duration(agent, "fabricate_scandal"),
            Some(long)
        );
        assert_eq!(
            game.spy_mission_duration(&game.spies[&guard], "counterspy"),
            Some(long)
        );
        assert_eq!(game.spy_mission_duration(agent, "unknown"), None);
    }

    game.game_speed = Online;
    game.players[0]
        .dedications
        .insert("bodyguard_of_lies".into());
    game.players[0].age = "heroic".into();
    game.players[0]
        .policies
        .insert(crate::name!("machiavellianism"));
    game.apply(
        0,
        &Action::SpyMission {
            spy: guard,
            mission: "counterspy".into(),
            target: game.cities[&home].pos,
        },
    )
    .unwrap();
    assert_eq!(
        game.spies[&guard].mission.as_ref().unwrap().ends,
        game.turn + 8
    );
}

#[test]
fn counterspy_dispatch_ignores_a_discounted_linguist_menu_quote() {
    let (mut game, home, _, _) = game_with_spy_cities(774_283);
    game.game_speed = crate::setup::GameSpeed::Online;
    let guard = spy_with(&mut game, 0, home, "linguist");
    let target = game.cities[&home].pos;
    let offer = HostSpyTarget {
        observed_turn: Some(game.turn),
        turns: Some(6),
        pos: target,
        success: None,
        fail: None,
    };
    Arc::make_mut(&mut game.host_unit_facts).insert(
        guard,
        HostUnitFacts {
            spy_missions: Some(["counterspy".to_string()].into()),
            spy_targets: Some([("counterspy".to_string(), offer)].into()),
            ..Default::default()
        },
    );
    assert_eq!(
        game.spy_mission_duration(&game.spies[&guard], "counterspy"),
        Some(8)
    );
    game.apply(
        0,
        &Action::SpyMission {
            spy: guard,
            mission: "counterspy".into(),
            target,
        },
    )
    .unwrap();
    assert_eq!(
        game.spies[&guard].mission.as_ref().unwrap().ends,
        game.turn + 8
    );
}

#[test]
fn offensive_reductions_stack_at_dispatch_but_the_sources_last_twelve_online_turns() {
    let (mut game, _, target, _) = game_with_spy_cities(774_282);
    game.game_speed = crate::setup::GameSpeed::Online;
    let spy = spy_with(&mut game, 0, target, "linguist");
    let quote = |game: &Game, kind| game.spy_mission_duration(&game.spies[&spy], kind);
    game.players[0]
        .dedications
        .insert("bodyguard_of_lies".into());
    game.players[0].age = "normal".into();
    assert_eq!(quote(&game, "listening_post"), Some(3));
    game.players[0]
        .policies
        .insert(crate::name!("machiavellianism"));
    assert_eq!(quote(&game, "disrupt_rocketry"), Some(2));
    for age in ["golden", "heroic"] {
        game.players[0].age = age.into();
        assert_eq!(quote(&game, "disrupt_rocketry"), Some(1));
    }
    let action = Action::SpyMission {
        spy,
        mission: "gain_sources".into(),
        target: game.cities[&target].pos,
    };
    let ends = game.turn + quote(&game, "gain_sources").unwrap();
    assert_eq!(ends, game.turn + 1);
    game.apply(0, &action).unwrap();
    game.players[0].policies.clear();
    game.players[0].age = "normal".into();
    assert_eq!(game.spies[&spy].mission.as_ref().unwrap().ends, ends);
    game.turn = ends;
    game.process_spies(0);
    assert_eq!(game.spies[&spy].sources_until, ends + 12);
    game.turn = ends + 11;
    assert!(!game.legal_spy_actions(0, spy).contains(&action));
    game.turn += 1;
    game.process_spies(0);
    assert!(game.legal_spy_actions(0, spy).contains(&action));
}

#[test]
fn cultural_dominance_uses_both_public_counters_and_the_actual_target() {
    let (mut game, _, target, _) = game_with_spy_cities(774_283);
    game.game_speed = crate::setup::GameSpeed::Online;
    let spy = spy_with(&mut game, 0, target, "");
    let quote = |game: &Game| game.spy_mission_duration(&game.spies[&spy], "steal_tech_boost");
    Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(0)
        .or_default()
        .foreign_tourists = Some(12);
    assert_eq!(quote(&game), Some(4));
    for (domestic, duration) in [(12, 4), (11, 2)] {
        Arc::make_mut(&mut game.observed_public_empire_stats)
            .entry(1)
            .or_default()
            .domestic_tourists = Some(domestic);
        assert_eq!(quote(&game), Some(duration));
    }
    game.players[0]
        .policies
        .insert(crate::name!("machiavellianism"));
    assert_eq!(quote(&game), Some(1));
    game.players[0]
        .dedications
        .insert("bodyguard_of_lies".into());
    game.players[0].age = "golden".into();
    assert_eq!(quote(&game), Some(1));
    game.players[1].is_minor = true;
    assert_eq!(
        game.spy_mission_duration(&game.spies[&spy], "fabricate_scandal"),
        Some(4)
    );
}

/// A Counterspy costs an intruder what Civ VI's `UnitOperations` charges:
/// `EnemyProbChange` 3, and `EnemyLevelProbChange` 1 for each level it has gained.
/// Fabricate Scandal has neither in its row.
#[test]
fn a_counterspy_costs_three_levels_and_one_for_each_it_gained() {
    let (mut game, _home, target, district) = game_with_spy_cities(774_272);
    let plain = spy_with(&mut game, 0, target, "");
    let mission = SpyMission {
        kind: "siphon_funds".to_string(),
        city: target,
        target: district,
        started: game.turn,
        ends: game.turn + 8,
    };
    let open = game.spy_effective_level(plain, &mission);
    let guard = counterspy_with(&mut game, 1, target, district, "");
    assert_eq!(game.spies[&guard].level, 0, "a fresh Counterspy");
    assert_eq!(game.spy_effective_level(plain, &mission), open - 3);
    game.spies.get_mut(&guard).unwrap().level = 2;
    assert_eq!(game.spy_effective_level(plain, &mission), open - 5);

    let of = |kind: &str| SpyMission {
        kind: kind.to_string(),
        ..mission.clone()
    };
    let scandal = of("fabricate_scandal");
    assert_eq!(game.spy_effective_level(plain, &scandal), open);
    // Seduction names six missions, and this is none of them.
    let promote = |game: &mut Game, name: &str| {
        let guard = game.spies.get_mut(&guard).unwrap();
        guard.promotions.insert(name.to_string());
    };
    promote(&mut game, "seduction");
    assert_eq!(game.spy_effective_level(plain, &mission), open - 7);
    let unrest = of("foment_unrest");
    assert_eq!(game.spy_effective_level(plain, &unrest), open - 5);
    // Surveillance is worth a level more at the post and beside it.
    promote(&mut game, "surveillance");
    assert_eq!(game.spy_effective_level(plain, &mission), open - 8);
    assert_eq!(game.spy_effective_level(plain, &scandal), open);
    let post = game.cities[&target].owned_tiles.iter().copied();
    let far = post
        .into_iter()
        .find(|tile| game.wdist(*tile, district) >= 2)
        .unwrap();
    let guard = game.spies.get_mut(&guard).unwrap();
    guard.mission.as_mut().unwrap().target = far;
    assert_eq!(game.spy_effective_level(plain, &mission), open - 7);
}

/// The police wait at one finished exit, and the City Center is the only one here until
/// the city has others. A Commercial Hub counts twice, for the Suguba too, and a plain
/// Harbor three times.
#[test]
fn the_police_wait_at_the_center_less_often_where_there_are_other_ways_out() {
    let (mut game, _home, target, _) = game_with_spy_cities(774_293);
    let city = game.cities.get_mut(&target).unwrap();
    for exit in ["aerodrome", "harbor", "commercial_hub"] {
        city.districts.remove(Name::new(exit));
    }
    let site = city.owned_tiles[0];
    let waits = |game: &mut Game| {
        (0..4_000)
            .filter(|_| game.police_watch(target) == Some(crate::name!("city_center")))
            .count()
    };
    assert_eq!(waits(&mut game), 4_000);
    for (exit, share) in [("commercial_hub", 5), ("harbor", 14), ("aerodrome", 18)] {
        let city = game.cities.get_mut(&target).unwrap();
        city.districts.insert(Name::new(exit), site);
        let seen = waits(&mut game);
        let expected = 4_000 / share;
        assert!(seen.abs_diff(expected) < 120, "{exit}: {seen} of 4,000");
    }
    // A Dockyard answers to its own row and to the Harbor's, not to the Cothon's.
    let city = game.cities.get_mut(&target).unwrap();
    city.districts.remove(crate::name!("harbor"));
    city.districts
        .insert(crate::name!("royal_navy_dockyard"), site);
    let seen = waits(&mut game);
    assert!(seen.abs_diff(4_000 / 15) < 80, "Dockyard: {seen} of 4,000");
}

/// A city-state kills a Spy that anybody else would have captured.
#[test]
fn a_city_state_takes_no_prisoners() {
    let (mut game, _home, target, district) = game_with_spy_cities(774_294);
    let mut held = [0, 0];
    for minor in [false, true] {
        game.players[1].is_minor = minor;
        for _ in 0..200 {
            let spy = spy_with(&mut game, 0, target, "");
            game.spies.get_mut(&spy).unwrap().mission = Some(SpyMission {
                kind: "fabricate_scandal".to_string(),
                city: target,
                target: district,
                started: game.turn,
                ends: game.turn,
            });
            game.resolve_spy_mission(spy);
            let caught = game.spies.get(&spy);
            held[usize::from(minor)] +=
                u32::from(caught.is_some_and(|spy| spy.captured_by.is_some()));
            game.spies.remove(&spy);
        }
    }
    assert!(held[0] > 0, "a major civilization holds some");
    assert_eq!(held[1], 0);
}

fn counterspy_with(game: &mut Game, owner: usize, city: u32, target: Pos, promotion: &str) -> u32 {
    let id = spy_with(game, owner, city, promotion);
    game.spies.get_mut(&id).unwrap().mission = Some(SpyMission {
        kind: "counterspy".to_string(),
        city,
        target,
        started: game.turn,
        ends: game.turn + 16,
    });
    id
}

/// The espionage promotion roster is the shipped one, and it is data.
///
/// ⚠ `Game::SPY_PROMOTIONS` used to be the roster as well as the live bridge's
/// spelling table, so a promotion added to `data/promotions.json` was never
/// offered to anybody — the shape that has already made added content
/// unreachable twice in this repository. The offer now reads the ruleset; this
/// pins the constant to it so the bridge cannot drift the other way.
#[test]
fn espionage_promotions_are_the_shipped_roster() {
    let game = Game::new_full(2, 24, 16, 774_270, 250, 0, false);
    let roster: Vec<&str> = game.spy_promotion_roster().collect();
    assert_eq!(
        roster,
        Game::SPY_PROMOTIONS.to_vec(),
        "the ruleset's espionage class and the live-bridge constant disagree"
    );
    // Every one of them is reachable: a fresh Spy with enough levels and the
    // free-choice modifier is offered the whole class, not a hardcoded subset.
    let (mut game, home, _, _) = game_with_spy_cities(774_271);
    let spy = spy_with(&mut game, 0, home, "");
    game.spies.get_mut(&spy).unwrap().level = 1;
    game.players[0]
        .policies
        .insert(crate::name!("gothic_horror"));
    let offered: BTreeSet<String> = game
        .available_spy_promotions(spy)
        .into_iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(offered.len(), 3, "a levelled Spy is offered three cards");
    assert!(offered.iter().all(|name| roster.contains(&name.as_str())));
}

/// Every espionage promotion changes something. A promotion that is only a
/// name spends one of a Spy's three picks and does nothing, which is worse for
/// the agent than not shipping it at all.
#[test]
fn every_espionage_promotion_changes_an_outcome() {
    let (mut game, home, target, district) = game_with_spy_cities(774_272);
    let mut fired: BTreeSet<&str> = BTreeSet::new();

    // The ten operation promotions each add exactly the two levels Civ VI's
    // ADJUST_SPY_OPERATION_CHANCE gives them, and only to their own operation.
    let operations = [
        ("con_artist", "siphon_funds"),
        ("technologist", "steal_tech_boost"),
        ("cat_burglar", "great_work_heist"),
        ("demolitions", "sabotage_production"),
        ("guerrilla_leader", "recruit_partisans"),
        ("covert_action", "foment_unrest"),
        ("license_to_kill", "neutralize_governor"),
        ("rocket_scientist", "disrupt_rocketry"),
        ("satchel_charges", "breach_dam"),
        ("smear_campaign", "fabricate_scandal"),
    ];
    let plain = spy_with(&mut game, 0, target, "");
    for (promotion, operation) in operations {
        let spy = spy_with(&mut game, 0, target, promotion);
        game.spies.get_mut(&spy).unwrap().level = game.spies[&plain].level;
        let mission = SpyMission {
            kind: operation.to_string(),
            city: target,
            target: district,
            started: game.turn,
            ends: game.turn + 8,
        };
        assert_eq!(
            game.spy_effective_level(spy, &mission),
            game.spy_effective_level(plain, &mission) + 2,
            "{promotion} does not sharpen {operation}"
        );
        let other = SpyMission {
            kind: "listening_post".to_string(),
            ..mission.clone()
        };
        assert_eq!(
            game.spy_effective_level(spy, &other),
            game.spy_effective_level(plain, &other),
            "{promotion} leaks into an operation it does not name"
        );
        fired.insert(promotion);
    }

    // Ace Driver: four levels' worth of escape odds after detection.
    let ace = spy_with(&mut game, 0, target, "ace_driver");
    game.spies.get_mut(&ace).unwrap().level = game.spies[&plain].level;
    assert!(
        game.spy_escape_chance(&game.spies[&ace]) > game.spy_escape_chance(&game.spies[&plain]),
        "ace_driver does not improve the escape"
    );
    fired.insert("ace_driver");

    // Disguise: no time to settle in.
    let far = spy_with(&mut game, 0, home, "");
    let hidden = spy_with(&mut game, 0, home, "disguise");
    for spy in [far, hidden] {
        game.apply(0, &Action::AssignSpy { spy, city: target })
            .unwrap();
    }
    assert!(
        game.spies[&hidden].ready_turn <= game.spies[&far].ready_turn,
        "disguise does not shorten the journey"
    );
    fired.insert("disguise");

    // Linguist: a quarter off the clock of the operation it runs.
    let slow = spy_with(&mut game, 0, target, "");
    let quick = spy_with(&mut game, 0, target, "linguist");
    // One operation of a kind runs per city at a time, so these go in turn.
    let clock = |game: &mut Game, spy: u32| {
        game.apply(
            0,
            &Action::SpyMission {
                spy,
                mission: "siphon_funds".to_string(),
                target: district,
            },
        )
        .unwrap();
        let mission = game.spies[&spy].mission.clone().unwrap();
        game.spies.get_mut(&spy).unwrap().mission = None;
        mission.ends - mission.started
    };
    assert!(
        clock(&mut game, quick) < clock(&mut game, slow),
        "linguist does not shorten the operation"
    );
    fired.insert("linguist");

    // Quartermaster and Polygraph: one Counterspy moves every other agent.
    let mission = SpyMission {
        kind: "siphon_funds".to_string(),
        city: target,
        target: district,
        started: game.turn,
        ends: game.turn + 8,
    };
    // Each is measured as the delta a Counterspy already on station causes by
    // gaining the promotion, so nothing else about that agent moves with it.
    let home_center = game.cities[&home].pos;
    let quartermaster = counterspy_with(&mut game, 0, home, home_center, "");
    let unboosted = game.spy_effective_level(plain, &mission);
    game.spies
        .get_mut(&quartermaster)
        .unwrap()
        .promotions
        .insert("quartermaster".to_string());
    assert_eq!(
        game.spy_effective_level(plain, &mission),
        unboosted + 1,
        "quartermaster does not lift the other agents"
    );
    game.spies.remove(&quartermaster);
    fired.insert("quartermaster");

    let target_center = game.cities[&target].pos;
    let polygraph = counterspy_with(&mut game, 1, target, target_center, "");
    let unwatched = game.spy_effective_level(plain, &mission);
    game.spies
        .get_mut(&polygraph)
        .unwrap()
        .promotions
        .insert("polygraph".to_string());
    assert_eq!(
        game.spy_effective_level(plain, &mission),
        unwatched - 1,
        "polygraph does not blunt the intruder"
    );
    game.spies.remove(&polygraph);
    fired.insert("polygraph");

    // Seduction: two more levels off an intruder it is actually defending.
    let guard = counterspy_with(&mut game, 1, target, district, "");
    let guarded = game.spy_effective_level(plain, &mission);
    game.spies
        .get_mut(&guard)
        .unwrap()
        .promotions
        .insert("seduction".to_string());
    assert_eq!(
        game.spy_effective_level(plain, &mission),
        guarded - 2,
        "seduction does not strengthen the defence"
    );
    game.spies.remove(&guard);
    fired.insert("seduction");

    // Surveillance: a Counterspy posted anywhere in the city defends all of it.
    // Without it a Counterspy covers only its own tile and the ring around it,
    // so the post has to be two tiles away for the promotion to be the change.
    let elsewhere = game.cities[&target]
        .owned_tiles
        .iter()
        .copied()
        .find(|tile| game.wdist(*tile, district) >= 2)
        .expect("the target city owns a tile away from the district");
    let narrow = counterspy_with(&mut game, 1, target, elsewhere, "");
    assert!(
        game.defending_counterspy(1, target, district).is_none(),
        "the narrow Counterspy already covers the district"
    );
    let undefended = game.spy_effective_level(plain, &mission);
    game.spies
        .get_mut(&narrow)
        .unwrap()
        .promotions
        .insert("surveillance".to_string());
    assert!(
        game.spy_effective_level(plain, &mission) < undefended,
        "surveillance does not widen the watch"
    );
    fired.insert("surveillance");

    assert_eq!(
        fired,
        Game::SPY_PROMOTIONS.into_iter().collect::<BTreeSet<_>>(),
        "an espionage promotion ships without a proven effect"
    );
}

/// With exactly one free spy slot, the city that queued a Spy may keep it —
/// `Produce` replaces a city's whole queue, so the queued Spy is the claim
/// being asked about — while another city of ours may not start a second.
/// Counting the asking city's own queue made the queued Spy illegal, and the
/// AI replaced and re-queued it every turn without ever finishing it.
#[test]
fn a_city_may_keep_the_spy_it_queued_in_the_last_free_slot() {
    let (mut game, home, _, _) = game_with_spy_cities(774_262);
    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    assert_eq!(
        game.spy_capacity(0) - game.spy_agents(0) as i64,
        1,
        "the fixture leaves exactly one free slot"
    );
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert!(game.can_produce(0, home, &spy));
    game.do_produce(0, home, &spy)
        .expect("the empire has a free slot");
    assert!(
        game.can_produce(0, home, &spy),
        "a Spy queued in the last free slot stays legal for its own city"
    );

    let home_pos = game.cities[&home].pos;
    let second_site = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, **position) >= 4)
                && game.wdist(home_pos, **position) <= 8
        })
        .map(|(position, _)| *position)
        .min_by_key(|position| (game.wdist(home_pos, *position), *position))
        .expect("a second site near the capital");
    let second = game.found_city_for(0, second_site, None);
    assert!(
        !game.can_produce(0, second, &spy),
        "the only free slot is already claimed by the first city's queue"
    );
}

/// 1,246 live Online trips: 3 turns to a city with no way in but its City
/// Center, 2 with a Commercial Hub or a Harbor, 1 with an Aerodrome. Disguise takes the
/// settling off, and so does Bodyguard of Lies in a Golden Age: to a city with no way in,
/// 8 of 52 logged trips took the longer time under it, and 494 of 1,130 without.
#[test]
fn a_spy_travels_by_the_destinations_best_way_in() {
    let (mut game, home, target, hub) = game_with_spy_cities(774_290);
    game.game_speed = crate::setup::GameSpeed::Online;
    let turns = |game: &mut Game, promotion: &str, from: u32, to: u32| {
        let spy = spy_with(game, 0, from, promotion);
        game.apply(0, &Action::AssignSpy { spy, city: to }).unwrap();
        let turns = game.spies[&spy].ready_turn - game.turn;
        game.spies.remove(&spy);
        turns
    };
    assert_eq!(turns(&mut game, "", home, target), 2);
    game.map.tiles.get_mut(&hub).unwrap().pillaged = true;
    assert_eq!(turns(&mut game, "", home, target), 3);
    assert_eq!(turns(&mut game, "disguise", home, target), 2);
    let mut slow = game.clone();
    for (speed, plain, settled) in [
        (crate::setup::GameSpeed::Quick, 4, 2),
        (crate::setup::GameSpeed::Standard, 7, 4),
        (crate::setup::GameSpeed::Marathon, 21, 12),
    ] {
        slow.game_speed = speed;
        assert_eq!(turns(&mut slow, "", home, target), plain, "{speed:?}");
        assert_eq!(turns(&mut slow, "disguise", home, target), settled);
    }
    let mut lies = game.clone();
    let dedications = &mut lies.players[0].dedications;
    dedications.insert("bodyguard_of_lies".into());
    assert_eq!(turns(&mut lies, "", home, target), 3, "no Golden Age");
    lies.players[0].age = "golden".into();
    assert_eq!(turns(&mut lies, "", home, target), 2);
    assert_eq!(turns(&mut lies, "disguise", home, target), 2);
    install_spy_district(&mut game, target, "aerodrome");
    assert_eq!(turns(&mut game, "", home, target), 1);
    // The way back to one's own city needs no settling in.
    assert_eq!(turns(&mut game, "", target, home), 2);
}

#[test]
fn siphoned_gold_is_one_more_than_the_citys_income_over_the_missions_turns() {
    let (mut game, _, target, district) = game_with_spy_cities(774_291);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.players[1].gold = 10_000.0;
    let income = game.city_yields(target).gold.floor();
    assert!(income > 0.0);
    let spy = spy_with(&mut game, 0, target, "");
    for turns in [4, 3] {
        let before = game.players[0].gold;
        let mission = SpyMission {
            kind: "siphon_funds".to_string(),
            city: target,
            target: district,
            started: game.turn,
            ends: game.turn + turns,
        };
        game.apply_spy_mission_effect(spy, &mission, true);
        assert_eq!(
            game.players[0].gold - before,
            (income + 1.0) * f64::from(turns)
        );
    }
}

/// Every way a mission can end, with what it leaves behind. Here the owner has
/// refused to promise that it would stop.
#[test]
fn only_a_spy_lost_in_peacetime_brings_grievances() {
    for war in [false, true] {
        let (mut game, home, target, district) = game_with_spy_cities(774_292);
        if war {
            game.at_war.insert((0, 1));
        }
        let (mut kept, mut home_again, mut captured, mut killed) = (0, 0, 0, 0);
        for _ in 0..400 {
            let spy = spy_with(&mut game, 0, target, "");
            game.players[1].grievances.clear();
            let refusal = DiplomaticIncident {
                occurred: 0,
                requestable_at: 0,
                refused_until: game.turn + 30,
            };
            game.players[1]
                .diplomatic_incidents
                .insert(0, [("no_spying".to_string(), refusal)].into());
            game.spies.get_mut(&spy).unwrap().mission = Some(SpyMission {
                kind: "sabotage_production".to_string(),
                city: target,
                target: district,
                started: game.turn,
                ends: game.turn,
            });
            game.resolve_spy_mission(spy);
            let lost = match game.spies.get(&spy) {
                None => {
                    killed += 1;
                    true
                }
                Some(agent) if agent.captured_by == Some(1) => {
                    captured += 1;
                    true
                }
                Some(agent) if agent.city == Some(home) => {
                    // On foot, or from the city's Commercial Hub.
                    let away = agent.ready_turn - game.turn;
                    assert!(away == 4 || away == 3, "{away} turns");
                    home_again += 1;
                    false
                }
                Some(agent) => {
                    assert_eq!(agent.city, Some(target));
                    kept += 1;
                    false
                }
            };
            let held = game.players[1].grievances.get(&0).copied().unwrap_or(0.0);
            assert_eq!(held, if lost && !war { 25.0 } else { 0.0 });
            game.spies.remove(&spy);
        }
        assert!(kept > 0 && home_again > 0 && captured > 0 && killed > 0);
    }
}

/// "Steal {1_GreatWorkName} from this city": the work is one the city houses,
/// not the last of its kind its owner made.
#[test]
fn a_heist_takes_a_work_the_city_houses() {
    let mut game = Game::new_full(2, 40, 24, 86_943, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let land: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in land {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.improvement = None;
    }
    game.place_city(0, (4, 12), None);
    let cities = [(14, 12), (20, 12)].map(|pos| game.place_city(1, pos, None));
    for city in game.cities.keys().copied().collect::<Vec<_>>() {
        let (q, r) = game.cities[&city].pos;
        let square = (q + 1, r);
        game.map.tiles.get_mut(&square).unwrap().district = Some(crate::name!("theater_square"));
        let city = game.cities.get_mut(&city).unwrap();
        city.districts
            .insert(crate::name!("theater_square"), square);
        city.buildings.push(crate::name!("amphitheater"));
    }
    for (era, writer) in [
        (1, "homer"),
        (1, "ovid"),
        (3, "shakespeare"),
        (3, "cervantes"),
    ] {
        game.grant_great_work(1, "writing", era, writer);
    }
    let housed = game.housed_great_work_pieces(1);
    for city in cities {
        let first = housed[&city]
            .iter()
            .find(|piece| piece.kind == "writing")
            .unwrap()
            .clone();
        let mut robbed = game.clone();
        robbed.steal_great_work(0, 1, city);
        assert_eq!(
            robbed.players[0].great_work_pieces.last().unwrap().creator,
            first.creator
        );
        assert_eq!(robbed.players[1].great_work_pieces.len(), 3);
        assert_eq!(robbed.players[1].counters["great_work:writing"], 3);
    }
}

#[test]
fn a_mission_on_offer_is_quoted_with_its_turns_and_its_odds() {
    let (mut game, _, target, district) = game_with_spy_cities(774_261);
    let spy = 1;
    game.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: Some(target),
            ready_turn: 0,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let (turns, odds) = game.spy_offer_terms(spy, "siphon_funds", district).unwrap();
    assert_eq!(turns, 8);
    let fresh = odds.unwrap();
    assert!(fresh > 0.0 && fresh < 1.0, "{fresh}");
    // A better Spy is likelier to succeed.
    game.spies.get_mut(&spy).unwrap().level = 3;
    let (_, odds) = game.spy_offer_terms(spy, "siphon_funds", district).unwrap();
    assert!(odds.unwrap() > fresh);
    // Gaining sources rolls nothing, so it is quoted no odds.
    let center = game.cities[&target].pos;
    assert_eq!(
        game.spy_offer_terms(spy, "gain_sources", center).unwrap().1,
        None
    );
    assert!(game
        .spy_offer_terms(spy, "no_such_mission", center)
        .is_none());
}

/// A seat's own board shows a rival city without its districts. The game lists
/// what a Spy may do there to its player all the same.
#[test]
fn a_seat_sees_its_spys_whole_menu_in_a_city_it_cannot_look_into() {
    let (mut game, home, target, _) = game_with_spy_cities(774_261);
    let agent = |id| Spy {
        id,
        owner: 0,
        level: 0,
        promotions: Default::default(),
        city: Some(target),
        ready_turn: 0,
        mission: None,
        sources_city: None,
        sources_until: 0,
        captured_by: None,
    };
    game.spies.insert(1, agent(1));
    let mut second = agent(2);
    second.city = Some(home);
    game.spies.insert(2, second);
    let view = game.player_decision_view(0);
    let hub = crate::name!("commercial_hub");
    assert!(!view.cities[&target].districts.contains_key(hub), "hidden");
    let offered = view.legal_spy_actions(0, 1);
    assert_eq!(offered, game.legal_spy_actions(0, 1));
    let siphon = offered
        .iter()
        .find(|action| matches!(action, Action::SpyMission { mission, .. } if mission == "siphon_funds"))
        .expect("the game offers it");
    assert!(
        !view.spy_menus.contains_key(&2),
        "at home it reads the board"
    );
    // Once it has begun, no other Spy is offered it there.
    let mut view = view;
    let begun = view.spies.get_mut(&2).unwrap();
    begun.city = Some(target);
    begun.mission = Some(SpyMission {
        kind: "siphon_funds".to_string(),
        city: target,
        target: view.cities[&target].pos,
        started: 1,
        ends: 9,
    });
    assert!(!view.legal_spy_actions(0, 1).contains(siphon));
}
