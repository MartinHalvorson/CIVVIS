use super::*;
use civvis::mirror::TilesChunk;
use serde_json::json;

fn board() -> (TilesChunk, StateSnapshot) {
    let chunk = serde_json::from_value(json!({
        "turn":41,"width":74,"height":46,"plots":[
            {"x":12,"y":8,"vis":true,"o":0,"oc":5,"yl":[2,2,0,0,0,0]},
            {"x":15,"y":8,"vis":true,"o":0,"oc":5,"yl":[2,2,0,0,0,0]}
        ]
    }))
    .unwrap();
    let mut state: StateSnapshot = serde_json::from_value(json!({
        "turn":41,"cities":[
            {"id":9,"x":10,"y":8,"pop":1,"damage":0,"wall_damage":0,"loyalty":100,
             "food_surplus":2,"worked":[
                {"x":10,"y":8,"yields":{"food":2,"production":1}},
                {"x":11,"y":8,"yields":{"food":2,"production":1}}
            ]},
            {"id":5,"x":14,"y":8,"pop":2,"damage":0,"wall_damage":0,"loyalty":100,
             "food_surplus":4,"growth_turns":6,"worked":[
                {"x":13,"y":8,"yields":{"food":3,"production":3}},
                {"x":14,"y":9,"yields":{"food":3,"production":2}}
            ]}
        ]
    }))
    .unwrap();
    state.seat.local_player = 0;
    state.seat.plot_swap = true;
    state.seat.tile_delta = true;
    (chunk, state)
}

fn ask(chunk: &TilesChunk, state: &StateSnapshot) -> Option<Order> {
    choose(
        &Snapshot::from_chunks(std::slice::from_ref(chunk)),
        state,
        &[],
    )
}

#[test]
fn only_the_recipients_offered_plots_compete_for_the_swap() {
    let (mut chunk, mut state) = board();
    // The better job at (12, 8) is idle but the game has not offered it.
    let mut alternative = chunk.plots[0].clone();
    alternative.x = 11;
    alternative.y = 9;
    chunk.plots.push(alternative);
    for tile in &mut chunk.plots[..2] {
        tile.yl.as_mut().unwrap()[1] = 3.0;
    }
    // Snapshots from before the menu export still get the old chooser.
    assert_eq!(ask(&chunk, &state).unwrap().pos, Some((12, 8)));
    state.cities[0].swap_plots = Some(Vec::new());
    state.cities[1].swap_plots = Some(vec![(12, 8)]);
    assert!(ask(&chunk, &state).is_none());
    let received: StateCity =
        serde_json::from_value(json!({"id":9,"x":10,"y":8,"pop":1,"swap_plots":[[11,9]]})).unwrap();
    state.cities[0].swap_plots = received.swap_plots;
    assert_eq!(ask(&chunk, &state).unwrap().pos, Some((11, 9)));
    state.cities[0].swap_plots = Some(vec![(11, 9), (12, 8)]);
    assert_eq!(ask(&chunk, &state).unwrap().pos, Some((12, 8)));
    // A menu entry still needs an idle job and a spare in the donor.
    state.cities[0].swap_plots = Some(vec![(12, 8)]);
    chunk.plots.remove(1);
    assert!(ask(&chunk, &state).is_none());
}

#[test]
fn a_plot_beyond_the_edge_is_near_only_where_the_map_joins() {
    let (mut chunk, mut state) = board();
    // The smaller city in the last column, everything else past the seam.
    let moved = |x: i32| (x - 11).rem_euclid(74);
    for tile in &mut chunk.plots {
        tile.x = moved(tile.x);
    }
    for city in &mut state.cities {
        city.x = moved(city.x);
        for plot in city.worked.iter_mut().flatten() {
            plot.x = moved(plot.x);
        }
    }
    assert_eq!((state.cities[0].x, state.cities[1].x), (73, 3));
    assert_eq!(ask(&chunk, &state).unwrap().pos, Some((1, 8)));
    state.seat.walled = true;
    assert!(ask(&chunk, &state).is_none());
}

#[test]
fn only_idle_surplus_crosses_to_the_smaller_city() {
    let (chunk, state) = board();
    let order = ask(&chunk, &state).unwrap();
    assert_eq!(order.kind, "swap_plot");
    assert_eq!(order.subject, Some(9));
    assert_eq!(order.verb.as_deref(), Some("FROM=5"));
    assert_eq!(order.pos, Some((12, 8)));
    for n in 0..13 {
        let mut c = chunk.clone();
        let mut s = state.clone();
        match n {
            0 => s.seat.plot_swap = false,
            1 => s.frame = 1,
            2 => s.cities[1].worked = None,
            3 => s.cities[1].growth_turns = 3.0,
            4 => s.cities[1].worked.as_mut().unwrap()[0].x = 12,
            5 => {
                c.plots.pop();
            }
            6 => c.plots[0].vis = false,
            7 => c.plots[0].o = 1,
            8 => c.plots[0].d = Some("DISTRICT_CAMPUS".into()),
            9 => c.turn -= 1,
            10 => {
                s.cities[0].worked.as_mut().unwrap()[1]
                    .yields
                    .as_mut()
                    .unwrap()
                    .gold = 1.0
            }
            11 => c.plots[1].yl.as_mut().unwrap()[1] = 1.0,
            _ => s.cities[0].worked.as_mut().unwrap()[1].yields = None,
        }
        assert!(ask(&c, &s).is_none(), "guard {n}");
    }
}

#[test]
fn the_center_is_not_a_job_and_an_existing_free_tile_already_serves() {
    let (mut chunk, mut state) = board();
    let other = state.cities[0].worked.as_mut().unwrap()[1]
        .yields
        .as_mut()
        .unwrap();
    other.production = 3.0;
    assert!(ask(&chunk, &state).is_none());
    state.cities[0].worked.as_mut().unwrap()[1]
        .yields
        .as_mut()
        .unwrap()
        .production = 1.0;
    let mut spare = chunk.plots[0].clone();
    spare.oc = Some(9);
    spare.x = 9;
    chunk.plots.push(spare);
    assert!(ask(&chunk, &state).is_none());
}

#[test]
fn only_count_extra_food_with_housing_and_leave_water_with_its_harbor() {
    let (mut chunk, mut state) = board();
    for p in &mut chunk.plots {
        p.yl = Some(vec![3.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
    }
    state.cities[0].housing = Some(1.0);
    assert!(ask(&chunk, &state).is_none());
    state.cities[0].housing = Some(3.0);
    assert!(ask(&chunk, &state).is_some());
    chunk.plots[0].w = true;
    assert!(ask(&chunk, &state).is_none());
}

#[test]
fn the_donor_cannot_work_its_fourth_ring_or_lose_a_reserved_plot() {
    let (mut chunk, mut state) = board();
    state.cities[1].x = 16;
    chunk.plots.pop();
    assert!(ask(&chunk, &state).is_some());
    let orders = [Order {
        kind: "produce_next",
        subject: Some(9),
        verb: Some("DISTRICT_CAMPUS".into()),
        pos: Some((12, 8)),
    }];
    assert!(choose(&Snapshot::from_chunks(&[chunk]), &state, &orders).is_none());
}

#[test]
fn a_later_purchase_city_proves_the_swap_not_an_unchanged_empire_owner() {
    let (mut chunk, state) = board();
    let order = IssuedOrder {
        kind: "swap_plot".into(),
        subject: Some(9),
        verb: Some("FROM=5".into()),
        pos: Some((12, 8)),
    };
    let mut after = state.clone();
    after.turn += 1;
    let check = |c| verify(&order, &state, &after, &Snapshot::from_chunks(&[c]));
    assert_eq!(check(chunk.clone()), Verdict::Unverifiable);
    chunk.turn += 1;
    assert!(matches!(check(chunk.clone()), Verdict::Failed(_)));
    chunk.plots[0].oc = Some(9);
    assert_eq!(check(chunk.clone()), Verdict::Verified);
    chunk.plots[0].o = 1;
    assert!(matches!(check(chunk), Verdict::Failed(_)));
}
