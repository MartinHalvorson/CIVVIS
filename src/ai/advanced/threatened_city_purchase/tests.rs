use super::*;

/// Two majors at war: our city at (4, 4), theirs far off, every unit gone,
/// a full treasury, and an enemy Warrior `distance` tiles from our city.
fn threatened(distance: i32) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 93_501, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.current = 0;
    g.turn = 40;
    g.players[0].gold = 500.0;
    for tech in ["bronze_working", "archery", "mining", "pottery"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let at = g
        .wring(g.cities[&home].pos, distance)
        .into_iter()
        .find(|pos| {
            g.map
                .get(*pos)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .expect("a tile for the raider");
    g.spawn_test_unit("warrior", 1, at);
    let mut ai = AdvancedAi::new();
    ai.enable_threatened_city_buys_its_defender_2();
    (g, ai, home)
}

fn soldiers_in(g: &Game, cid: u32) -> usize {
    let at = g.cities[&cid].pos;
    g.units
        .values()
        .filter(|unit| {
            unit.owner == 0 && unit.pos == at && g.rules.units[unit.kind].class == "military"
        })
        .count()
}

#[test]
fn a_threatened_city_buys_its_defender_before_the_blow() {
    let (mut g, mut ai, home) = threatened(2);
    assert!(g
        .player_visibility(0)
        .contains(&g.units.values().find(|u| u.owner == 1).unwrap().pos));
    let gold = g.players[0].gold;
    assert!(ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
    assert_eq!(
        soldiers_in(&g, home),
        1,
        "one defender bought into the city"
    );
    assert!(g.players[0].gold < gold);
    // The cooldown: none again this turn.
    assert!(!ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
}

#[test]
fn a_distant_raider_buys_nothing() {
    let (mut g, mut ai, home) = threatened(THREATENED_PURCHASE_REACH + 3);
    assert!(!ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
    assert_eq!(soldiers_in(&g, home), 0);
}

#[test]
fn an_empty_treasury_buys_nothing() {
    let (mut g, mut ai, home) = threatened(2);
    g.players[0].gold = 10.0;
    assert!(!ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
    assert_eq!(soldiers_in(&g, home), 0);
}

#[test]
fn no_named_threat_buys_nothing() {
    let (mut g, mut ai, home) = threatened(2);
    assert!(!ai.threatened_city_defender_purchase(&mut g, 0, None));
    assert_eq!(soldiers_in(&g, home), 0);
}

/// The fixture's city can train Pikemen (45) but the reserve only reaches a
/// Warrior (20).
fn era_gap() -> (Game, AdvancedAi, u32) {
    let (mut g, ai, home) = threatened(2);
    for tech in [
        "currency",
        "mathematics",
        "military_tactics",
        "writing",
        "archery",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let pike = Item::Unit {
        unit: crate::name!("pikeman"),
    };
    assert!(g.can_produce(0, home, &pike), "the city trains Pikemen");
    let warrior = g
        .unit_purchase_cost(0, home, "warrior", "gold")
        .expect("a Warrior is for sale");
    let pikeman = g
        .unit_purchase_cost(0, home, "pikeman", "gold")
        .expect("a Pikeman is for sale");
    assert!(warrior + 10.0 < pikeman);
    g.players[0].gold = ai.purchase_upkeep_floor(&g, 0, 0.0) + warrior + 5.0;
    (g, ai, home)
}

fn bought_kinds(g: &Game, cid: u32) -> Vec<String> {
    let at = g.cities[&cid].pos;
    g.units
        .values()
        .filter(|unit| {
            unit.owner == 0 && unit.pos == at && g.rules.units[unit.kind].class == "military"
        })
        .map(|unit| unit.kind.to_string())
        .collect()
}

#[test]
fn version_two_keeps_the_gold_short_of_a_defender_of_its_era() {
    let (mut g, mut ai, home) = era_gap();
    ai.enable_threatened_city_buys_its_defender_2();
    let gold = g.players[0].gold;
    assert!(!ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
    assert!(bought_kinds(&g, home).is_empty());
    assert_eq!(g.players[0].gold, gold);
}

#[test]
fn version_two_buys_a_defender_of_its_era_when_the_gold_reaches_one() {
    let (mut g, mut ai, home) = era_gap();
    ai.enable_threatened_city_buys_its_defender_2();
    g.players[0].gold = 5_000.0;
    assert!(ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
    let bought = bought_kinds(&g, home);
    assert_eq!(bought.len(), 1);
    let power = |kind: &str| {
        let spec = &g.rules.units[kind];
        spec.strength.max(spec.ranged_attack_strength())
    };
    assert!(power(&bought[0]) >= super::DEFENDER_ERA_SHARE * power("pikeman"));
}

fn native_frontier_approach() -> (Game, AdvancedAi, u32, [u32; 3]) {
    use std::sync::Arc;

    let (mut g, ai, _) = threatened(2);
    let center = (12, 4);
    let frontier = g.found_city_for(0, center, None);
    g.at_war.clear();
    g.turn = 68;
    g.players[0].gold = 230.0;
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 113.0), (1, 399.0)]);
    g.host_observed = Arc::new(g.wdisk(center, 5).into_iter().collect());
    let mut archer = BTreeMap::new();
    archer.insert(
        "unit:archer".to_owned(),
        crate::game::HostPurchaseEntry {
            gold: Some(120.0),
            faith: None,
        },
    );
    Arc::make_mut(&mut g.host_purchasable).insert(frontier, archer);
    let city = g.cities.get_mut(&frontier).unwrap();
    city.queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    city.production = 83.0;
    let taker = g.spawn_test_unit("warrior", 1, (14, 4));
    let catapult = g.spawn_test_unit("catapult", 1, (15, 4));
    let trebuchet = g.spawn_test_unit("trebuchet", 1, (16, 4));
    g.spawn_test_unit("scout", 0, (15, 3)); // sees the approach, not a garrison
    (g, ai, frontier, [taker, catapult, trebuchet])
}

#[test]
fn visible_native_siege_buys_a_shooter_without_stopping_the_settler() {
    let (mut g, mut ai, frontier, _) = native_frontier_approach();
    let hold = g.cities[&frontier].queue.clone();
    assert_eq!(
        ai.native_prewar_shooter_city(&g, 0, &g.player_vision_frame(0), 230.0),
        Some(frontier)
    );
    assert!(ai.threatened_city_defender_purchase(&mut g, 0, None));
    assert_eq!(bought_kinds(&g, frontier), ["archer"]);
    assert_eq!(g.cities[&frontier].queue, hold);
    assert_eq!(g.cities[&frontier].production, 83.0);
    assert_eq!(g.players[0].gold, 110.0);
    assert!(!g.is_at_war(0, 1));
    assert!(!ai.threatened_city_defender_purchase(&mut g, 0, None));
}

#[test]
fn frontier_purchase_requires_a_real_peacetime_formation_and_an_empty_post() {
    use std::sync::Arc;

    for excluded in [
        "one siege unit",
        "no close capturer",
        "unseen siege",
        "existing shooter",
        "different owner on the second siege",
        "can not afford it",
        "existing war",
        "not native",
    ] {
        let (mut g, mut ai, frontier, [taker, _, treb]) = native_frontier_approach();
        match excluded {
            "one siege unit" => {
                g.remove_unit(treb);
            }
            "no close capturer" => {
                g.remove_unit(taker);
            }
            "unseen siege" => {
                let pos = g.units[&treb].pos;
                Arc::make_mut(&mut g.host_observed).remove(&pos);
            }
            "existing shooter" => {
                g.spawn_test_unit("archer", 0, (13, 4));
            }
            "different owner on the second siege" => {
                g.units.get_mut(&treb).unwrap().owner = 0;
            }
            "can not afford it" => g.players[0].gold = 119.0,
            "existing war" => {
                g.at_war.insert((0, 1));
            }
            "not native" => g.host_observed = Arc::new(BTreeSet::new()),
            _ => unreachable!(),
        }
        let gold = g.players[0].gold;
        assert!(
            !ai.threatened_city_defender_purchase(&mut g, 0, None),
            "{excluded}"
        );
        assert_eq!(g.players[0].gold, gold, "{excluded}");
        assert!(bought_kinds(&g, frontier).is_empty(), "{excluded}");
    }
}

fn unguarded_frontier() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, frontier, [_, _, _]) = native_frontier_approach();
    ai.enable_threatened_city_buys_its_defender_2();
    let home = AdvancedAi::capital_watch_city(&g, 0).unwrap();
    g.at_war.insert((0, 1));
    let adjacent = g.spawn_test_unit("warrior", 1, (13, 4));
    assert_eq!(g.wdist(g.cities[&frontier].pos, g.units[&adjacent].pos), 1);
    (g, ai, frontier, home)
}

#[test]
fn an_empty_frontier_with_an_adjacent_capturer_uses_the_unclaimed_purchase() {
    let (mut g, mut ai, frontier, home) = unguarded_frontier();
    for id in g.player_unit_ids(1) {
        if g.wdist(g.units[&id].pos, g.cities[&home].pos) <= 3 {
            g.remove_unit(id);
        }
    }
    let head = g.cities[&frontier].queue.clone();
    assert!(ai.threatened_city_defender_purchase(&mut g, 0, Some(home)));
    assert_eq!(bought_kinds(&g, frontier), ["archer"]);
    assert_eq!(g.cities[&frontier].queue, head);
    assert_eq!(g.players[0].gold, 110.0);
    assert!(ai.defender_purchase_on_cooldown(&g, frontier));
    assert_eq!(soldiers_in(&g, home), 0);
}

#[test]
fn wartime_fallback_keeps_the_capital_safe_and_needs_a_visible_supported_capturer() {
    use std::sync::Arc;
    for exclusion in [
        "capital",
        "peace",
        "unseen",
        "no ally",
        "garrison",
        "cooldown",
        "unaffordable",
        "simulation",
        "no quote",
    ] {
        let (mut g, mut ai, frontier, home) = unguarded_frontier();
        for id in g.player_unit_ids(1) {
            let pos = g.units[&id].pos;
            if g.wdist(pos, g.cities[&home].pos) <= 3 {
                if exclusion == "capital" {
                    Arc::make_mut(&mut g.host_observed).insert(pos);
                } else {
                    g.remove_unit(id);
                }
            } else if exclusion == "no ally" && pos != (13, 4) {
                g.remove_unit(id);
            }
        }
        match exclusion {
            "peace" => {
                g.at_war.clear();
                assert_eq!(
                    ai.native_unguarded_frontier(&g, 0, &g.player_vision_frame(0)),
                    None
                );
                continue;
            }
            "unseen" => {
                Arc::make_mut(&mut g.host_observed).remove(&(13, 4));
            }
            "garrison" => {
                g.spawn_test_unit("archer", 0, (11, 4));
            }
            "cooldown" => {
                ai.threatened_defender_bought.insert(frontier, g.turn);
            }
            "unaffordable" => g.players[0].gold = 100.0,
            "simulation" => g.host_observed = Arc::new(BTreeSet::new()),
            "no quote" => g.host_purchasable = Default::default(),
            _ => {}
        }
        assert!(
            !ai.threatened_city_defender_purchase(&mut g, 0, None),
            "{exclusion}"
        );
    }
}

fn exposed_opening() -> (Game, AdvancedAi, u32) {
    use std::sync::Arc;
    let (mut g, ai, cid, [_, gun, second]) = native_frontier_approach();
    g.remove_unit(gun);
    g.remove_unit(second);
    g.spawn_test_unit("warrior", 1, (15, 4));
    g.spawn_test_unit("warrior", 1, (16, 4));
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    g.players[0].gold = 102.0;
    let offers = Arc::make_mut(&mut g.host_purchasable)
        .get_mut(&cid)
        .unwrap();
    offers.insert(
        "unit:warrior".into(),
        crate::game::HostPurchaseEntry {
            gold: Some(80.0),
            faith: None,
        },
    );
    let builds = Arc::make_mut(&mut g.host_buildable).entry(cid).or_default();
    for (name, turns) in [("warrior", 15.0), ("archer", 22.0)] {
        let key = Game::production_block_key(&Item::Unit {
            unit: Name::new(name),
        });
        builds.insert(
            key,
            crate::game::HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
    }
    (g, ai, cid)
}

#[test]
fn the_empty_opening_frontier_can_buy_a_real_guard_before_a_slow_queue() {
    let (mut g, mut ai, cid) = exposed_opening();
    g.units.values_mut().find(|u| u.pos == (16, 4)).unwrap().hp = 58;
    let queue = g.cities[&cid].queue.clone();
    assert!(ai.threatened_city_defender_purchase(&mut g, 0, None));
    assert_eq!(bought_kinds(&g, cid), ["warrior"]);
    assert_eq!(g.players[0].gold, 22.0);
    assert_eq!(g.cities[&cid].queue, queue);
    assert!(ai.defender_purchase_on_cooldown(&g, cid));
}

#[test]
fn no_opening_spend_without_a_visible_column_a_free_post_and_slow_quotes() {
    use std::sync::Arc;
    let (g, mut ai, cid) = exposed_opening();
    let mut check = |mut game: Game| {
        let gold = game.players[0].gold;
        assert!(!ai.threatened_city_defender_purchase(&mut game, 0, None));
        assert_eq!(game.players[0].gold, gold);
    };
    let mut fog = g.clone();
    Arc::make_mut(&mut fog.host_observed).remove(&(16, 4));
    check(fog);
    let mut wounded = g.clone();
    wounded
        .units
        .values_mut()
        .find(|u| u.pos == (16, 4))
        .unwrap()
        .hp = 49;
    check(wounded);
    let mut outclassed = g.clone();
    outclassed
        .units
        .values_mut()
        .find(|u| u.pos == (16, 4))
        .unwrap()
        .kind = crate::name!("swordsman");
    check(outclassed);
    let mut treaty = g.clone();
    treaty.peace_treaties.insert((0, 1), g.turn + 1);
    check(treaty);
    let mut near = g.clone();
    near.spawn_test_unit("warrior", 0, (11, 4));
    check(near);
    let mut poor = g.clone();
    poor.players[0].gold = 79.0;
    check(poor);
    let mut walled = g.clone();
    Arc::make_mut(&mut walled.observed_city_max_wall_hp).insert(cid, 100);
    check(walled);
    for turns in [None, Some(3.0), Some(f64::NAN)] {
        let mut quick = g.clone();
        let key = Game::production_block_key(&Item::Unit {
            unit: crate::name!("warrior"),
        });
        Arc::make_mut(&mut quick.host_buildable)
            .get_mut(&cid)
            .unwrap()
            .get_mut(&key)
            .unwrap()
            .turns = turns;
        check(quick);
    }
}
