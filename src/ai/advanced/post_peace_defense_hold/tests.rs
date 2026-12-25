use super::*;

fn post_peace_fixture(cities: usize, rival_swordsmen: usize, own_warriors: usize) -> Game {
    let mut g = Game::new_full(2, 24, 16, 7_991, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let home0 = g.cities[&g.player_city_ids(0)[0]].pos;
    let home1 = g.cities[&g.player_city_ids(1)[0]].pos;
    // Place extra cities for seat 0 at spaced land positions.
    if cities > 1 {
        let candidates: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
                    && g.wdist(**pos, home0) >= 4
                    && g.wdist(**pos, home1) >= 4
            })
            .map(|(pos, _)| *pos)
            .collect();
        let mut placed = vec![home0];
        for pos in candidates {
            if placed.len() >= cities {
                break;
            }
            if placed.iter().all(|p| g.wdist(*p, pos) >= 4) {
                g.found_city_for(0, pos, None);
                placed.push(pos);
            }
        }
    }
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        let center = city.pos;
        if let Some(tile) = g.map.tiles.get_mut(&center) {
            tile.hills = true;
        }
        for n in g.nbrs(center) {
            if let Some(tile) = g.map.tiles.get_mut(&n) {
                if !g.rules.is_water(tile) && g.rules.is_passable(tile) {
                    tile.hills = true;
                }
            }
        }
    }
    g.units.clear();
    for _ in 0..own_warriors {
        g.spawn_test_unit("warrior", 0, home0);
    }
    for _ in 0..rival_swordsmen {
        g.spawn_test_unit("swordsman", 1, home1);
    }
    g.record_contact(0, 1);
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].gold = 60.0;
    g.players[0].gold_per_turn = 8.0;
    g.turn = 50;
    g
}

#[cfg(any())]
fn post_peace_hold_pauses_fourth_settler_prioritizes_walls_and_garrisons_and_releases() {
    let mut g = post_peace_fixture(3, 6, 1);
    assert_eq!(g.player_city_ids(0).len(), 3);
    // Simulate a war against a stronger rival that just ended in peace.
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let mut ai = AdvancedAi::new();
    ai.enable_early_settler_floor();
    ai.enable_holdable_land_keeps_settling();
    ai.observe_post_peace_defense_hold(&g, 0);
    assert!(ai.post_peace_stronger_wars.contains(&1));

    // Peace treaty concluded on turn 50 (holds for 10 turns through turn 60).
    g.at_war.remove(&(0, 1));
    g.at_war.remove(&(1, 0));
    g.peace_treaties.insert((0, 1), 60);
    ai.observe_post_peace_defense_hold(&g, 0);
    assert_eq!(ai.post_peace_hold_until, 60);
    assert!(ai.post_peace_defense_hold_threat(&g, 0).is_some());
    assert!(
        ai.post_peace_holds_extra_settlers(&g, 0),
        "3-city seat lagging stronger neighbor holds extra Settlers during 10-turn post-peace window"
    );
    assert_eq!(
        ai.settler_pipeline_width(&g, 0, 6, 3, 0),
        0,
        "settler pipeline closes at 3+ cities during post-peace defense hold"
    );

    // Queue an unstarted Settler in city 0 and check claim_early_settler_floor
    // refuses to start new Settlers while claim_post_peace_defense_hold
    // prioritizes Walls and garrison defenders.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert!(
        g.player_city_ids(0)
            .into_iter()
            .all(|cid| !matches!(g.cities[&cid].queue.first(), Some(Item::Unit { unit }) if *unit == "settler")),
        "early_settler_floor does not queue a 4th-city Settler during post-peace defense hold"
    );

    ai.claim_post_peace_defense_hold(&mut g, 0);
    let wall_count = g
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Building { building }) if *building == "walls"
            )
        })
        .count();
    let defender_count = g
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if AdvancedAi::deterrence_land_unit(&g, unit)
            )
        })
        .count();
    assert_eq!(
        wall_count, 2,
        "up to two unwalled cities prioritize Ancient Walls during hold"
    );
    assert_eq!(
        defender_count, 1,
        "remaining city trains a garrison defender while military count lags"
    );

    // Releases cleanly once army catches up to safe parity.
    let home0 = g.cities[&g.player_city_ids(0)[0]].pos;
    let mut safe = g.clone();
    for _ in 0..8 {
        safe.spawn_test_unit("swordsman", 0, home0);
    }
    assert!(
        ai.post_peace_defense_hold_threat(&safe, 0).is_none(),
        "hold releases early once army power catches up to neighbors"
    );
    assert!(!ai.post_peace_holds_extra_settlers(&safe, 0));

    // Releases cleanly after the 10-turn window expires.
    g.turn = 60;
    assert!(
        ai.post_peace_defense_hold_threat(&g, 0).is_none(),
        "hold releases cleanly once 10 turns have elapsed"
    );
    assert!(!ai.post_peace_holds_extra_settlers(&g, 0));
    assert!(ai.settler_pipeline_width(&g, 0, 6, 3, 0) >= 1);
}

#[cfg(any())]
fn post_peace_hold_stays_inert_for_small_empires_won_wars_and_legacy() {
    // Below 3 cities, extra Settlers are not paused even inside the hold.
    let mut small = post_peace_fixture(2, 6, 1);
    small.peace_treaties.insert((0, 1), 60);
    let ai = AdvancedAi::new();
    assert!(ai.post_peace_defense_hold_threat(&small, 0).is_some());
    assert!(
        !ai.post_peace_holds_extra_settlers(&small, 0),
        "2-city survivor may still build its 3rd Settler"
    );

    // A war we won from strength does not open the hold.
    let mut won = post_peace_fixture(3, 1, 6);
    won.at_war.insert((0, 1));
    won.at_war.insert((1, 0));
    let mut victor = AdvancedAi::new();
    victor.observe_post_peace_defense_hold(&won, 0);
    won.at_war.remove(&(0, 1));
    won.at_war.remove(&(1, 0));
    won.peace_treaties.insert((0, 1), 60);
    victor.observe_post_peace_defense_hold(&won, 0);
    assert_eq!(victor.post_peace_hold_until, 0);
    assert!(victor.post_peace_defense_hold_threat(&won, 0).is_none());

    // Frozen legacy() stays completely untouched.
    let mut g = post_peace_fixture(3, 6, 1);
    g.peace_treaties.insert((0, 1), 60);
    let mut legacy = AdvancedAi::legacy();
    legacy.observe_post_peace_defense_hold(&g, 0);
    assert!(legacy.post_peace_defense_hold_threat(&g, 0).is_none());
    assert!(!legacy.post_peace_holds_extra_settlers(&g, 0));
}
