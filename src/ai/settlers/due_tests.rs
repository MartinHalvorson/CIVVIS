use super::*;

/// A capital of ours at peace on flat grass, population 4, turn 20, with one
/// Warrior at home and a governor that wants six cities.
fn capital_due_a_settler(asks: bool) -> (Game, BasicAi, u32) {
    let mut g = Game::new_full(2, 30, 20, 91_780, 250, 0, true);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    for player in 0..2 {
        let settler = g
            .player_unit_ids(player)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each player opens with a settler");
        g.current = player;
        g.apply(player, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.current = 0;
    g.turn = 20;
    let cid = g.player_city_ids(0)[0];
    let home = g.cities[&cid].pos;
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.queue.clear();
    g.spawn_test_unit("warrior", 0, home);
    let mut ai = BasicAi::new();
    ai.settler_due_asks_the_city = asks;
    ai.w.city_target = 6.0;
    ai.w.settler_min_pop = 2.0;
    ai.w.settler_stop_turn = 200.0;
    ai.w.mil_per_city = 1.0;
    (g, ai, cid)
}

fn settler() -> Item {
    Item::Unit {
        unit: crate::name!("settler"),
    }
}

fn pick(ai: &BasicAi, g: &Game, cid: u32) -> Option<Item> {
    ai.pick_item(g, 0, cid, 1, 0, 1, 1, 0, 1, 1, 0)
}

#[cfg(any())]
fn a_city_that_can_train_the_settler_still_gets_it() {
    for asks in [false, true] {
        let (g, ai, cid) = capital_due_a_settler(asks);
        assert!(ai.settler_due(&g, 0, cid, 1, 0));
        assert_eq!(pick(&ai, &g, cid), Some(settler()));
    }
}

#[cfg(any())]
fn under_isolationism_the_city_builds_something_it_can() {
    let (mut g, ai, cid) = capital_due_a_settler(true);
    g.players[0].age = "dark".to_string();
    g.players[0].policies.insert(crate::name!("isolationism"));
    assert!(!g.can_produce(0, cid, &settler()));
    assert!(!ai.settler_due(&g, 0, cid, 1, 0), "no step waits for it");
    let item = pick(&ai, &g, cid).expect("the city builds something else");
    assert!(g.can_produce(0, cid, &item), "{item:?} can be built");

    // What the anchor still does: it names the Settler the board refuses.
    let (_, anchor, _) = capital_due_a_settler(false);
    assert!(anchor.settler_due(&g, 0, cid, 1, 0));
    assert_eq!(pick(&anchor, &g, cid), Some(settler()));
}

#[cfg(any())]
fn a_host_menu_without_a_settler_is_an_answer_too() {
    let (mut g, ai, cid) = capital_due_a_settler(true);
    // Everything the city can build, as the host lists it, but no Settler.
    let menu = g
        .producible_items(0, cid)
        .into_iter()
        .filter(|item| *item != settler())
        .map(|item| {
            let entry = crate::game::HostMenuEntry {
                cost: Some(30.0),
                turns: Some(5.0),
            };
            (Game::production_block_key(&item), entry)
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    assert!(!menu.is_empty());
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(cid, menu);
    assert!(!ai.settler_due(&g, 0, cid, 1, 0));
    let item = pick(&ai, &g, cid).expect("the city builds something else");
    assert!(g.can_produce(0, cid, &item), "{item:?} is on the menu");
}

#[cfg(any())]
fn a_whole_production_pass_leaves_no_city_idle_under_isolationism() {
    for (asks, idle) in [(true, false), (false, true)] {
        let (mut g, mut ai, cid) = capital_due_a_settler(asks);
        g.players[0].age = "dark".to_string();
        g.players[0].policies.insert(crate::name!("isolationism"));
        // Past the opening book, which has its own answer.
        ai.book_pos = 4;
        ai.cities(&mut g, 0);
        assert_eq!(g.cities[&cid].queue.is_empty(), idle, "asks: {asks}");
    }
}

#[cfg(any())]
fn only_the_frozen_anchor_does_not_ask() {
    assert!(BasicAi::new().settler_due_asks_the_city);
    assert!(AdvancedAi::new().settler_due_asks_the_city());
    assert!(!AdvancedAi::legacy().settler_due_asks_the_city());
}
