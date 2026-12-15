use super::*;
use crate::game::Item;

fn fixture() -> (Snapshot, StateSnapshot) {
    let plots = (0..12)
        .flat_map(|x| {
            (0..12).map(move |y| {
                let mut tile = plot(x, y, "TERRAIN_GRASS");
                tile.o = 0;
                tile.oc = Some(7);
                tile
            })
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 79,
        width: 12,
        height: 12,
        chunk: 1,
        plots,
    }]);
    let state = state_from_json(
        r#"{
        "turn":79,"techs":["TECH_WRITING"],"cities":[{
            "id":7,"name":"Bogotá","x":5,"y":5,"pop":5,
            "producing":"UNIT_SPEARMAN","production_progress":16,
            "districts":[{"type":"DISTRICT_CAMPUS","x":6,"y":5,"complete":false}],
            "buildable":[{"t":"UNIT_SPEARMAN","c":65,"p":3},
                         {"t":"DISTRICT_CAMPUS","c":73,"p":4,"pr":40}]
        }]
    }"#,
    )
    .unwrap();
    (snapshot, state)
}

fn campus() -> Item {
    Item::District {
        district: crate::name!("campus"),
        pos: crate::hex::offset_to_axial(6, 5),
    }
}

fn build(snapshot: &Snapshot, state: &StateSnapshot) -> LiveMirror {
    LiveMirror::new(snapshot, state, 4, 1, 500, 0)
}

#[cfg(any())]
fn paused_native_district_work_survives_fresh_reconstruction() {
    let (snapshot, state) = fixture();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    for _ in 0..2 {
        let mirror = build(&snapshot, &state);
        let cid = mirror.cid_of[&7];
        assert_eq!(mirror.game.cities[&cid].production, 16.0);
        assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
        assert_eq!(mirror.game.item_cost_for_city(0, cid, &campus()), 73.0);
        assert_eq!(
            mirror.game.item_remaining_cost_for_city(0, cid, &campus()),
            33.0
        );
        assert!(mirror.game.producible_items(0, cid).contains(&campus()));
        let elsewhere = Item::District {
            district: crate::name!("campus"),
            pos: (1, 1),
        };
        assert_eq!(mirror.game.item_invested_production(cid, &elsewhere), 0.0);
        assert_eq!(
            mirror.game.item_invested_production(
                cid,
                &Item::Building {
                    building: crate::name!("monument"),
                }
            ),
            0.0
        );
        // The imported balance must be usable by the existing queue switch,
        // not merely visible through an accessor. This is an offline clone,
        // not a native actuation or evidence that the war veto should change.
        let mut model = mirror.game.clone();
        model
            .apply(
                0,
                &crate::game::Action::Produce {
                    city: cid,
                    item: campus(),
                },
            )
            .unwrap();
        assert_eq!(model.cities[&cid].production, 40.0);
        assert_eq!(model.item_invested_production(cid, &campus()), 40.0);
        assert_eq!(model.item_remaining_cost_for_city(0, cid, &campus()), 33.0);
    }
}

#[cfg(any())]
fn shared_finish_step_has_city_identity_on_fresh_and_refresh_paths() {
    let (base_snapshot, mut state) = fixture();
    for host_id in [7, 0] {
        state.cities[0].id = host_id;
        let mut snapshot = base_snapshot.clone();
        for tile in snapshot.revealed.values_mut() {
            tile.oc = Some(host_id);
        }
        let mut mirror = build(&snapshot, &state);
        let cid = mirror.cid_of[&host_id];
        assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
        assert_eq!(mirror.game.item_cost_for_city(0, cid, &campus()), 73.0);
        mirror.sync(&snapshot, &state, 0);
        assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
        assert_eq!(
            mirror.game.item_remaining_cost_for_city(0, cid, &campus()),
            33.0
        );
    }
}

#[cfg(any())]
fn active_head_is_not_counted_twice_and_refresh_can_pause_it() {
    let (snapshot, mut state) = fixture();
    state.cities[0].producing = Some("DISTRICT_CAMPUS".into());
    state.cities[0].production_progress = 40.0;
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    assert_eq!(
        mirror.game.item_remaining_cost_for_city(0, cid, &campus()),
        33.0
    );
    assert!(mirror.game.cities[&cid].production_progress.is_empty());
    state.cities[0].producing = Some("UNIT_SPEARMAN".into());
    state.cities[0].production_progress = 16.0;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    state.cities[0].producing = Some("DISTRICT_CAMPUS".into());
    state.cities[0].production_progress = 50.0;
    state.cities[0].buildable.as_mut().unwrap()[1].pr = Some(50.0);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 50.0);
    assert!(mirror.game.cities[&cid].production_progress.is_empty());
}

#[cfg(any())]
fn active_head_without_menu_progress_does_not_retain_a_paused_credit() {
    let (snapshot, mut state) = fixture();
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    state.cities[0].producing = Some("DISTRICT_CAMPUS".into());
    state.cities[0].production_progress = 50.0;
    state.cities[0].buildable.as_mut().unwrap()[1].pr = None;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 50.0);
    assert!(mirror.game.cities[&cid].production_progress.is_empty());
}

#[cfg(any())]
fn finished_defender_does_not_become_unobserved_overflow_for_a_paused_district() {
    let (snapshot, mut state) = fixture();
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    state.cities[0].producing = None;
    state.cities[0].production_progress = -1.0;
    mirror.sync(&snapshot, &state, 0);
    assert!(mirror.game.cities[&cid].queue.is_empty());
    // Native overflow is unavailable, not observed to be zero. The defender's
    // old assigned 16 is nevertheless not evidence of free production.
    assert_eq!(mirror.game.cities[&cid].production, 0.0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    assert_eq!(
        mirror.game.item_remaining_cost_for_city(0, cid, &campus()),
        33.0
    );
    let mut model = mirror.game.clone();
    model
        .apply(
            0,
            &crate::game::Action::Produce {
                city: cid,
                item: campus(),
            },
        )
        .unwrap();
    assert_eq!(model.cities[&cid].production, 40.0);
    assert_eq!(model.item_remaining_cost_for_city(0, cid, &campus()), 33.0);
}

#[cfg(any())]
fn explicitly_observed_idle_production_is_not_discarded() {
    let (snapshot, mut state) = fixture();
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    state.cities[0].producing = None;
    state.cities[0].production_progress = 5.0;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.cities[&cid].production, 5.0);
    assert_eq!(
        mirror.game.item_remaining_cost_for_city(0, cid, &campus()),
        28.0
    );
    // A subsequent missing reading does not erase a known unassigned balance.
    state.cities[0].production_progress = -1.0;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.cities[&cid].production, 5.0);
}

#[cfg(any())]
fn native_work_uses_native_cost_and_invalid_prices_do_not_replace_it() {
    let (snapshot, mut state) = fixture();
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    assert_eq!(mirror.game.item_cost_for_city(0, cid, &campus()), 73.0);
    for cost in [-1.0, 0.0, f64::NAN, f64::INFINITY] {
        state.cities[0].buildable.as_mut().unwrap()[1].c = cost;
        mirror.sync(&snapshot, &state, 0);
        assert_eq!(mirror.game.item_cost_for_city(0, cid, &campus()), 73.0);
        assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    }
}

#[cfg(any())]
fn menu_zero_wins_over_older_tail_progress_without_duplicating_the_balance() {
    let (snapshot, mut state) = fixture();
    state.cities[0].buildable.as_mut().unwrap()[1].pr = Some(0.0);
    state.cities[0].queue = Some(vec![StateQueueItem {
        t: "DISTRICT_CAMPUS".into(),
        pr: Some(40.0),
        ..StateQueueItem::default()
    }]);
    let mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 0.0);
    assert_eq!(mirror.game.item_cost_for_city(0, cid, &campus()), 73.0);
}

#[cfg(any())]
fn zero_and_completion_erase_saved_work_but_missing_is_unknown() {
    let (snapshot, mut state) = fixture();
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    state.cities[0].buildable.as_mut().unwrap()[1].pr = None;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    assert_eq!(
        build(&snapshot, &state)
            .game
            .item_invested_production(cid, &campus()),
        0.0
    );
    state.cities[0].buildable.as_mut().unwrap()[1].pr = Some(0.0);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 0.0);
    state.cities[0].buildable.as_mut().unwrap()[1].pr = Some(40.0);
    mirror.sync(&snapshot, &state, 0);
    state.cities[0].districts[0].complete = true;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 0.0);
    assert!(mirror.game.cities[&cid]
        .districts
        .contains_key(crate::name!("campus")));
}

#[cfg(any())]
fn legacy_and_invalid_menu_readings_do_not_invent_investment() {
    for progress in [None, Some(-1.0), Some(f64::NAN), Some(f64::INFINITY)] {
        let (snapshot, mut state) = fixture();
        state.cities[0].buildable.as_mut().unwrap()[1].pr = progress;
        let mirror = build(&snapshot, &state);
        assert_eq!(
            mirror
                .game
                .item_invested_production(mirror.cid_of[&7], &campus()),
            0.0
        );
    }
}

#[cfg(any())]
fn queue_tail_can_supply_exact_district_work_without_a_menu_reading() {
    let (snapshot, mut state) = fixture();
    state.cities[0].buildable.as_mut().unwrap()[1].pr = None;
    state.cities[0].queue = Some(vec![StateQueueItem {
        t: "DISTRICT_CAMPUS".into(),
        pr: Some(40.0),
        ..StateQueueItem::default()
    }]);
    let mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    assert_eq!(mirror.game.cities[&cid].queue.last(), Some(&campus()));
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
}

#[cfg(any())]
fn an_offer_is_not_a_foundation_and_duplicate_district_identity_is_unknown() {
    let (snapshot, mut state) = fixture();
    state.cities[0].districts.clear();
    state.cities[0].buildable.as_mut().unwrap()[1].s = Some(vec![StateMenuPlot { x: 6, y: 5 }]);
    state.cities[0].buildable.as_mut().unwrap()[1].n = Some(1);
    let mirror = build(&snapshot, &state);
    assert!(mirror.game.cities[&mirror.cid_of[&7]]
        .production_progress
        .is_empty());
    let (snapshot, mut state) = fixture();
    let mut other = state.cities[0].districts[0].clone();
    other.x = 7;
    state.cities[0].districts.push(other);
    let mirror = build(&snapshot, &state);
    assert!(mirror.game.cities[&mirror.cid_of[&7]]
        .production_progress
        .is_empty());
}

#[cfg(any())]
fn saved_work_requires_the_exact_city_owned_foundation() {
    let (snapshot, state) = fixture();
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    for wrong_city in [None, Some(cid + 1)] {
        mirror
            .game
            .cities
            .get_mut(&cid)
            .unwrap()
            .production_progress
            .clear();
        mirror
            .game
            .map
            .tiles
            .get_mut(&crate::hex::offset_to_axial(6, 5))
            .unwrap()
            .owner_city = wrong_city;
        apply_host_district_progress(&mut mirror.game, &state.cities, &BTreeMap::from([(cid, 7)]));
        assert_eq!(mirror.game.item_invested_production(cid, &campus()), 0.0);
    }
    let tile = mirror
        .game
        .map
        .tiles
        .get_mut(&crate::hex::offset_to_axial(6, 5))
        .unwrap();
    tile.owner_city = Some(cid);
    tile.district_foundation = None;
    apply_host_district_progress(&mut mirror.game, &state.cities, &BTreeMap::from([(cid, 7)]));
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 0.0);
}

/// Civilization VI numbers cities per player: our first city and every other
/// player's first city share one native id. A rival and a city-state holding
/// a city with Bogotá's id must not take Bogotá's banked district work.
#[cfg(any())]
fn a_foreign_city_sharing_our_native_id_keeps_our_paused_work() {
    let (_, mut state) = fixture();
    let plots = (0..12)
        .flat_map(|x| {
            (0..12).map(move |y| {
                let mut tile = plot(x, y, "TERRAIN_GRASS");
                if x >= 9 && y >= 9 {
                    tile.o = 1;
                } else if x <= 2 && y >= 9 {
                    tile.o = 6;
                } else {
                    tile.o = 0;
                }
                tile.oc = Some(7);
                tile
            })
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 79,
        width: 12,
        height: 12,
        chunk: 1,
        plots,
    }]);
    let foreign = state_from_json(
        r#"{
        "turn":79,
        "rivals":[{"player":1,"civ":"CIVILIZATION_PERSIA",
            "cities":[{"id":7,"name":"Pasargadae","x":10,"y":10,"pop":4}]}],
        "minors":[{"player":6,"civ":"CIVILIZATION_BRUSSELS",
            "cities":[{"id":7,"name":"Brussels","x":1,"y":10,"pop":3}]}]
    }"#,
    )
    .unwrap();
    state.rivals = foreign.rivals;
    state.minors = foreign.minors;
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    assert_eq!(mirror.game.cities[&cid].owner, 0);
    // The collision is real on the board: the shared id names a foreign city.
    let shared = mirror.known_city_ids[&7];
    assert_ne!(shared, cid, "fixture must collide");
    assert_ne!(mirror.game.cities[&shared].owner, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
    assert_eq!(
        mirror.game.item_remaining_cost_for_city(0, cid, &campus()),
        33.0
    );
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
}

fn add_settler_quote(state: &mut StateSnapshot, progress: Option<f64>) {
    let menu = state.cities[0].buildable.as_mut().unwrap();
    let mut row = menu[0].clone();
    row.t = "UNIT_SETTLER".to_string();
    row.c = 100.0;
    row.p = 7.0;
    row.pr = progress;
    menu.push(row);
}

#[cfg(any())]
fn a_native_idle_queue_keeps_ulundis_paid_settler() {
    let (snapshot, mut state) = fixture();
    state.cities[0].producing = None;
    state.cities[0].production_progress = -1.0;
    add_settler_quote(&mut state, Some(18.0));
    let mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert!(mirror.game.cities[&cid].queue.is_empty());
    assert_eq!(mirror.game.cities[&cid].production, 0.0);
    assert_eq!(mirror.game.item_invested_production(cid, &settler), 18.0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
}

#[cfg(any())]
fn the_native_settler_balance_is_replaced_not_counted_twice() {
    let (snapshot, mut state) = fixture();
    add_settler_quote(&mut state, Some(18.0));
    let mut mirror = build(&snapshot, &state);
    let cid = mirror.cid_of[&7];
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    let ids = BTreeMap::from([(cid, 7)]);
    let last = state.cities[0]
        .buildable
        .as_mut()
        .unwrap()
        .last_mut()
        .unwrap();
    last.pr = None;
    apply_host_settler_progress(&mut mirror.game, &state.cities, &ids);
    assert_eq!(mirror.game.item_invested_production(cid, &settler), 18.0);
    state.cities[0]
        .buildable
        .as_mut()
        .unwrap()
        .last_mut()
        .unwrap()
        .pr = Some(0.0);
    apply_host_settler_progress(&mut mirror.game, &state.cities, &ids);
    assert_eq!(mirror.game.item_invested_production(cid, &settler), 0.0);

    state.cities[0]
        .buildable
        .as_mut()
        .unwrap()
        .last_mut()
        .unwrap()
        .pr = Some(18.0);
    apply_host_settler_progress(&mut mirror.game, &state.cities, &ids);
    let city = mirror.game.cities.get_mut(&cid).unwrap();
    city.queue = vec![settler.clone()];
    city.production = 19.0;
    apply_host_settler_progress(&mut mirror.game, &state.cities, &ids);
    assert_eq!(mirror.game.item_invested_production(cid, &settler), 19.0);
    assert_eq!(mirror.game.item_invested_production(cid, &campus()), 40.0);
}

#[cfg(any())]
fn duplicate_settler_terms_are_not_a_saved_work_read() {
    let (snapshot, mut state) = fixture();
    add_settler_quote(&mut state, Some(18.0));
    add_settler_quote(&mut state, Some(29.0));
    let mirror = build(&snapshot, &state);
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert_eq!(
        mirror
            .game
            .item_invested_production(mirror.cid_of[&7], &settler),
        0.0
    );
}

#[cfg(any())]
fn paused_unformable_bomber_uses_the_capitals_unique_native_quote() {
    let (snapshot, mut state) = fixture();
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
    let cid = mirror.cid_of[&7];
    let g = &mut mirror.game;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    assert_eq!(modeled_major_player_count(g), 2);
    g.cities.get_mut(&cid).unwrap().is_capital = true;
    let ids = BTreeMap::from([(cid, 7)]);
    let bomber = Item::Unit {
        unit: crate::name!("bomber"),
    };
    let menu = state.cities[0].buildable.as_mut().unwrap();
    let mut quote = menu[0].clone();
    quote.t = "UNIT_BOMBER".to_string();
    quote.c = 280.0;
    quote.p = 4.0;
    quote.pr = Some(58.0);
    menu.push(quote.clone());
    // Duplicate progress, even for the right unit, is not an exact identity.
    menu.push(quote);
    apply_host_capital_bomber_progress(g, &state.cities, &ids);
    assert_eq!(g.item_invested_production(cid, &bomber), 0.0);
    state.cities[0].buildable.as_mut().unwrap().pop();
    apply_host_capital_bomber_progress(g, &state.cities, &ids);
    assert_eq!(g.item_invested_production(cid, &bomber), 58.0);
    assert_eq!(g.cities[&cid].production, 16.0);
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![bomber.clone()];
    city.production = 72.0;
    apply_host_capital_bomber_progress(g, &state.cities, &ids);
    assert_eq!(g.item_invested_production(cid, &bomber), 72.0);
}
