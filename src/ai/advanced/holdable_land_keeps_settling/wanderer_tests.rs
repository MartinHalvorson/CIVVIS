use super::*;

fn stalled() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(1, 42, 28, 936_221, 250, 0, false);
    let mut ai = AdvancedAi::new();
    ai.enable_no_city_limit();
    ai.enable_settler_brake_counts_the_wanderer_2();
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    let positions: Vec<_> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(positions.iter().copied());
    for index in 0..4 {
        let pos = positions
            .iter()
            .copied()
            .find(|p| {
                ai.base.valid_settle_site(&g, 0, *p)
                    && g.terrain_allows_founding(g.map.get(*p).unwrap())
            })
            .unwrap();
        let city = g.found_city_for(0, pos, None);
        let c = g.cities.get_mut(&city).unwrap();
        c.pop = 5;
        c.queue.clear();
        g.spawn_unit("warrior", 0, pos);
        if index < 2 {
            g.spawn_unit("settler", 0, pos);
        }
    }
    g.turn = 40;
    ai.note_settlers_out(&g, 0);
    g.turn += 15;
    let plan = ai.assess(&g, 0);
    (g, ai, plan)
}

#[cfg(any())]
fn a_third_settler_waits_only_after_expansion_has_stalled() {
    let (mut g, mut ai, plan) = stalled();
    assert!(ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 1, 4));
    ai.claim_holdable_land_settler(&mut g, 0, &plan);
    let queued = |g: &Game| {
        g.cities
            .values()
            .any(|c| matches!(c.queue.first(), Some(Item::Unit { unit }) if *unit == "settler"))
    };
    assert!(!queued(&g));
    g.turn -= 1;
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
    g.turn += 1;
    ai.disable_settler_brake_counts_the_wanderer_2();
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
    ai.claim_holdable_land_settler(&mut g, 0, &plan);
    assert!(queued(&g), "the wider plan would otherwise start a third");
}

#[cfg(any())]
fn invested_production_can_still_finish() {
    let (mut g, ai, _) = stalled();
    let cid = g.player_city_ids(0)[0];
    let unit = AdvancedAi::early_settler_item();
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![unit.clone()];
    city.production = 92.0;
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.production = 0.0;
    city.production_progress
        .insert(Game::item_progress_key(&unit), 92.0);
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
}

#[cfg(any())]
fn a_settler_outside_the_first_ring_keeps_expansion_open_even_in_fog() {
    let (mut g, ai, _) = stalled();
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&p| {
            g.terrain_allows_founding(g.map.get(p).unwrap())
                && g.cities.values().map(|c| g.wdist(p, c.pos)).min() == Some(2)
        })
        .unwrap();
    let walker = g.spawn_unit("settler", 0, pos);
    g.players[0].explored.clear();
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 3, 4));
    g.remove_unit(walker);
    assert!(ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
}

#[cfg(any())]
fn a_walker_reaching_land_or_a_new_city_reopens_the_queue() {
    let (mut g, mut ai, _) = stalled();
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| {
            ai.base.valid_settle_site(&g, 0, *p)
                && g.terrain_allows_founding(g.map.get(*p).unwrap())
        })
        .unwrap();
    let uid = g.spawn_unit("settler", 0, pos);
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 3, 4));
    g.remove_unit(uid);
    assert!(ai.holdable_land_waits_for_walkers(&g, 0, 2, 4));
    g.found_city_for(0, pos, None);
    ai.note_settlers_out(&g, 0);
    assert!(!ai.holdable_land_waits_for_walkers(&g, 0, 2, 5));
}
