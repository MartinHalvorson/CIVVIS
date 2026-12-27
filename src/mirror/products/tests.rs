use super::*;
use crate::game::{Game, Item};
use crate::mirror::{
    civvis_production_item, host_production_key, LiveMirror, Snapshot, StateCity, StateSnapshot,
    TilesChunk,
};

const SILK: &str = "PROJECT_CREATE_CORPORATION_PRODUCT_SILK";

#[cfg(any())]
fn the_project_and_the_menu_name_the_same_luxury() {
    let rules = Rules::shared();
    let item = civvis_production_item(&rules, Some(SILK), &[], None).unwrap();
    assert!(matches!(item, Item::Product { product } if product == "silk"));
    assert_eq!(
        host_production_key(&rules, SILK, None).as_deref(),
        Some("product:silk")
    );
    for name in ["IRON", "WHEAT", "SILK_1", "UNKNOWN"] {
        let name = format!("PROJECT_CREATE_CORPORATION_PRODUCT_{name}");
        assert!(civvis_production_item(&rules, Some(&name), &[], None).is_none());
    }
}

fn silk(copy: i32) -> StateGreatWork {
    StateGreatWork {
        kind: format!("GREATWORK_PRODUCT_SILK_{copy}"),
        object: "GREATWORKOBJECT_PRODUCT".into(),
        building: "BUILDING_STOCK_EXCHANGE".into(),
        ..Default::default()
    }
}

#[cfg(any())]
fn the_numbered_work_must_actually_be_a_product() {
    let rules = Rules::shared();
    for copy in 1..=5 {
        assert_eq!(
            product_resource(&rules, &silk(copy)).as_deref(),
            Some("silk")
        );
    }
    for copy in [0, 6] {
        assert_eq!(product_resource(&rules, &silk(copy)), None);
    }
    let mut wrong = silk(2);
    wrong.object = "GREATWORKOBJECT_WRITING".into();
    assert_eq!(product_resource(&rules, &wrong), None);
}

#[cfg(any())]
fn city_inventories_replace_the_previous_layout_once_per_complete_board() {
    let tiles = Snapshot::from_chunks(&[TilesChunk {
        turn: 120,
        width: 16,
        height: 16,
        chunk: 1,
        plots: [2, 9]
            .into_iter()
            .map(|x| {
                serde_json::from_value(serde_json::json!({
                    "x":x, "y":4, "o":0, "t":"TERRAIN_GRASS"
                }))
                .unwrap()
            })
            .collect(),
    }]);
    let mut state = StateSnapshot {
        turn: 120,
        cities: [2, 9]
            .into_iter()
            .map(|x| StateCity {
                id: i64::from(x),
                x,
                y: 4,
                capital: x == 2,
                pop: 7,
                great_works: Some(vec![]),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    state.seat.modes.push("GAMEMODE_MONOPOLIES".into());
    state.cities[0].great_works = Some(vec![silk(1), silk(2), silk(1)]);
    let mut mirror = LiveMirror::new(&tiles, &state, 3, 1, 250, 0);
    let (a, b) = (mirror.cid_of[&2], mirror.cid_of[&9]);
    let counts = |game: &Game| {
        assert!(game.players[0].great_work_pieces.is_empty());
        (
            game.cities[&a].products.len(),
            game.cities[&b].products.len(),
        )
    };
    assert_eq!(counts(&mirror.game), (2, 0));
    state.frame += 1;
    state.cities[0].great_works = Some(vec![silk(1)]);
    state.cities[1].great_works = None;
    mirror.sync(&tiles, &state, 0);
    assert_eq!(counts(&mirror.game), (2, 0));
    state.frame += 1;
    state.cities[1].great_works = Some(vec![silk(2)]);
    mirror.sync(&tiles, &state, 0);
    assert_eq!(counts(&mirror.game), (1, 1));
    state.frame += 1;
    mirror.sync(&tiles, &state, 0);
    assert_eq!(counts(&mirror.game), (1, 1));
}
