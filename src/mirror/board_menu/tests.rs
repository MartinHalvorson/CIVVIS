use super::super::*;
use super::{board_menu, board_shop, MenuEntry};

/// Rome on open grassland with a fissure to its east, a Market, two Trade Routes
/// to fill and the menu `rows`. One Trader stands in the city; with `on_its_way`
/// its route is running.
fn menu(rows: serde_json::Value, on_its_way: bool) -> Vec<MenuEntry> {
    let (state, mirror) = board(serde_json::json!({"buildable": rows}), on_its_way);
    board_menu(&state, &mirror)
}

/// That Rome with the lists `told`, and the board made of it.
fn board(told: serde_json::Value, on_its_way: bool) -> (StateSnapshot, LiveMirror) {
    let plots = (0..8)
        .flat_map(|x| (0..8).map(move |y| (x, y)))
        .map(|(x, y)| {
            let mut plot = serde_json::json!({"x": x, "y": y, "t": "TERRAIN_GRASS", "o": 0});
            if (x, y) == (4, 3) {
                plot["f"] = "FEATURE_GEOTHERMAL_FISSURE".into();
            } else if (x, y) == (3, 5) {
                plot["d"] = "DISTRICT_COMMERCIAL_HUB".into();
            }
            serde_json::from_value::<Plot>(plot).expect("a plot parses")
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 30,
        width: 8,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let routes = if on_its_way {
        serde_json::json!([{"trader": 5, "origin": 7, "destination": 8, "destination_player": 0}])
    } else {
        serde_json::json!([])
    };
    let city = |id: i64, name: &str, x: i64, buildings: &[&str], told: serde_json::Value| {
        let hub = serde_json::json!([
            {"type": "DISTRICT_COMMERCIAL_HUB", "x": 3, "y": 5, "complete": true},
        ]);
        let districts = if id == 7 { hub } else { serde_json::json!([]) };
        let mut city = serde_json::json!({
            "id": id, "name": name, "x": x, "y": 3, "pop": 4, "loyalty": 100.0,
            "housing": 9, "amenities": 3, "amenities_needed": 2,
            "yields": {"food": 4.0, "production": 5.0, "gold": 6.0,
                       "science": 2.0, "culture": 2.0, "faith": 1.0},
            "buildings": buildings, "districts": districts,
        });
        let lists = told.as_object().expect("lists by name").clone();
        city.as_object_mut().expect("a city").extend(lists);
        city
    };
    let state = state_from_json(
        &serde_json::json!({
            "kind": "state", "turn": 30, "gold": 300, "faith": 0,
            "science": 9.0, "culture": 9.0, "faith_per_turn": 1.0, "rivals": [],
            "units": [{"id": 5, "type": "UNIT_TRADER", "x": 3, "y": 3, "moves": 1}],
            "techs": ["TECH_POTTERY", "TECH_WRITING"],
            "civics": ["CIVIC_CODE_OF_LAWS", "CIVIC_FOREIGN_TRADE"],
            "trade_routes": routes,
            "cities": [
                city(7, "Rome", 3, &["BUILDING_MARKET"], told),
                city(8, "Ostia", 7, &[], serde_json::json!({"buildable": []})),
            ],
        })
        .to_string(),
    )
    .expect("the frame parses");
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    (state, mirror)
}

fn sides(menu: &[MenuEntry], key: &str) -> Option<(bool, bool)> {
    let entry = menu
        .iter()
        .find(|entry| entry.key == key && entry.at.is_none())?;
    assert_eq!(entry.city, "Rome");
    Some((entry.live, entry.ours))
}

/// The live board takes the game's menu for its own. Here ours is worked out
/// without it, or the two would always agree.
#[cfg(any())]
fn our_menu_is_worked_out_without_the_games() {
    let rows = serde_json::json!([
        {"t": "UNIT_WARRIOR", "c": 40, "n": 9},
        {"t": "UNIT_GIANT_DEATH_ROBOT", "c": 900, "n": 99},
    ]);
    let menu = menu(rows, false);
    assert_eq!(sides(&menu, "unit:warrior"), Some((true, true)));
    assert_eq!(sides(&menu, "building:monument"), Some((false, true)));
    assert_eq!(
        sides(&menu, "unit:giant_death_robot"),
        Some((true, false)),
        "{menu:#?}"
    );
}

/// The game keeps a Trader on the map while its route runs. Counting both would
/// fill two routes with one Trader.
#[cfg(any())]
fn a_trader_on_its_way_fills_one_route() {
    for on_its_way in [false, true] {
        let rows = serde_json::json!([{"t": "UNIT_WARRIOR", "c": 40, "n": 9}]);
        let menu = menu(rows, on_its_way);
        assert_eq!(
            sides(&menu, "unit:trader"),
            Some((false, true)),
            "{menu:#?}"
        );
    }
}

/// A plot is named by the game's own x and y.
#[cfg(any())]
fn the_plots_of_a_district_are_compared_one_by_one() {
    let rows = serde_json::json!([
        {"t": "DISTRICT_CAMPUS", "c": 54, "n": 2, "s": [{"x": 2, "y": 3}, {"x": 4, "y": 3}]},
    ]);
    let menu = menu(rows, false);
    let site = |x: i32, y: i32| {
        menu.iter()
            .find(|entry| entry.key == "site:campus" && entry.at == Some((x, y)))
            .map(|entry| (entry.live, entry.ours))
    };
    assert_eq!(site(2, 3), Some((true, true)), "{menu:#?}");
    assert_eq!(site(4, 3), Some((true, false)), "a fissure takes none");
    assert_eq!(site(3, 3), None, "nobody offers the City Center");
}

/// The game lists what its owner can pay for: a dear thing that we alone would
/// sell says nothing, and one that the game sells is asked of our rules
/// whatever our price is. Rome has 300 Gold.
#[cfg(any())]
fn what_a_city_can_buy_is_compared_without_the_price() {
    let told = serde_json::json!({
        "buildable": [{"t": "UNIT_SETTLER", "c": 100, "n": 9}],
        "purchasable": [
            {"t": "UNIT_WARRIOR", "g": 160},
            {"t": "BUILDING_LIBRARY", "g": 180},
            {"t": "BUILDING_GRANARY", "g": 130, "f": 65},
        ],
        "plot_purchases": [{"x": 5, "y": 3, "g": 900}],
    });
    let (state, mirror) = board(told, false);
    let shop = board_shop(&state, &mirror);
    let gold = |item: &str| sides(&shop, &format!("buy:gold:{item}"));
    assert_eq!(gold("unit:warrior"), Some((true, true)), "{shop:#?}");
    assert_eq!(gold("building:granary"), Some((true, true)));
    assert_eq!(gold("building:monument"), Some((false, true)));
    // No Campus, so no Library here; nobody sells for Faith without a reason.
    assert_eq!(gold("building:library"), Some((true, false)));
    let faith = sides(&shop, "buy:faith:building:granary");
    assert_eq!(faith, Some((true, false)));
    // 400 Gold by the cost the game gave, whatever our count of Settlers is,
    // and a Builder has no such cost.
    assert_eq!(gold("unit:settler"), None);
    assert_eq!(gold("unit:builder"), None);
    // The game prices plots beyond the bank as well.
    let plot = shop.iter().find(|entry| entry.at == Some((5, 3)));
    assert!(plot.is_some_and(|entry| entry.live), "{shop:#?}");
}
