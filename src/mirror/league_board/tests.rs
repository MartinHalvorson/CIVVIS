//! Generated terrain and an optional local host archive. No private game is bundled.
use super::*;
use crate::setup::MapScript;
use serde_json::{json, Value};

fn sample() -> Value {
    let mut tiles = vec![json!(["TERRAIN_GRASS", null, null, 0, 1, 0, 0, 0, -1, null]); 84 * 54];
    tiles[84] = json!([
        "TERRAIN_GRASS_HILLS",
        null,
        "RESOURCE_HORSES",
        1,
        1,
        1,
        0,
        5,
        0,
        null
    ]);
    tiles[85] = json!([
        "TERRAIN_GRASS",
        "FEATURE_FOREST",
        null,
        0,
        1,
        0,
        0,
        5,
        -1,
        null
    ]);
    tiles[86] = json!(["TERRAIN_COAST", null, null, 0, -1, 0, 0, 10, -1, null]);
    tiles[87] = json!([
        "TERRAIN_GRASS",
        null,
        "RESOURCE_P0K_MAPLE",
        1,
        1,
        0,
        0,
        0,
        -1,
        null
    ]);
    tiles[88] = json!([
        "TERRAIN_GRASS",
        null,
        null,
        0,
        1,
        0,
        0,
        0,
        -1,
        "IMPROVEMENT_GOODY_HUT"
    ]);
    tiles[89] = json!([
        "TERRAIN_GRASS",
        "FEATURE_GRAND_MESA",
        null,
        0,
        1,
        0,
        0,
        16,
        -1,
        null
    ]);
    tiles[167] = json!(["TERRAIN_COAST", null, null, 0, -1, 0, 1, 8, -1, null]);
    for index in [2, 3, 87, 170, 171] {
        tiles[index][7] = json!(4);
    }
    let mut minors = BTreeMap::new();
    let mut seats = Vec::new();
    for (i, name) in [
        "BRUSSELS",
        "GENEVA",
        "HATTUSA",
        "HONG_KONG",
        "JAKARTA",
        "JERUSALEM",
        "KABUL",
        "KANDY",
        "KUMASI",
        "LA_VENTA",
        "LISBON",
        "MOHENJO_DARO",
    ]
    .iter()
    .enumerate()
    {
        let key = format!("CIVILIZATION_{name}");
        minors.insert(key.clone(), [8 + 12 * (i % 6), 18 + 18 * (i / 6)]);
        seats.push((i + 8, key));
    }
    json!({
        "format":"cpl-bbm-board-1", "board":"84x54/200", "map":"pangaea", "width":84, "height":54, "wrap_x":true,
        "map_seed":111, "game_seed":111, "teams":PREMIER_TEAMS,
        "leaders":["LEADER_ROBERT_THE_BRUCE","LEADER_ELEANOR_FRANCE","LEADER_CLEOPATRA","LEADER_ELIZABETH",
            "LEADER_SEONDEOK","LEADER_ALEXANDER","LEADER_PACHACUTI","LEADER_NZINGA_MBANDE"],
        "starts":[[5,8],[23,8],[43,8],[65,8],[6,45],[23,45],[43,45],[65,45]],
        "minors":minors, "minor_seats":seats, "wonders":["FEATURE_GRAND_MESA"], "fields":FIELDS,"tiles":tiles,
    })
}

fn options(data: &Value) -> GameOptions {
    GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        map_script: MapScript::from_id(data["map"].as_str().unwrap()).unwrap(),
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_string(),
        map_topology: MapTopology::Flat,
        start_position: StartPosition::Balanced,
        world_age: WorldAge::New,
        barbarians: false,
        disaster_intensity: 0,
        difficulty: "prince".into(),
        seat_cheat_levels: (0..8).map(|i| (i, 0)).collect(),
        excluded_natural_wonders: PREMIER_EXCLUSIONS,
        randomize_civs: true,
        teams: PREMIER_TEAMS.map(Some).to_vec(),
        civs: serde_json::from_value(data["leaders"].clone()).unwrap(),
        ..GameOptions::new(
            8,
            data["width"].as_i64().unwrap() as i32,
            data["height"].as_i64().unwrap() as i32,
            data["map_seed"].as_u64().unwrap(),
            250,
            12,
        )
    }
}

fn import(data: &Value) -> Result<Game, String> {
    Game::from_premier_board(options(data), &serde_json::to_vec(data).unwrap())
}

fn assert_starts(g: &Game, data: &Value) {
    for (slot, team) in PREMIER_TEAMS.iter().enumerate() {
        let pos = &data["starts"][slot];
        let expected = hex::offset_to_axial(
            pos[0].as_i64().unwrap() as i32,
            pos[1].as_i64().unwrap() as i32,
        );
        let settler = g
            .player_unit_ids(slot)
            .into_iter()
            .map(|id| &g.units[&id])
            .find(|u| u.kind == "settler")
            .unwrap();
        assert_eq!(settler.pos, expected);
        assert_eq!(g.players[slot].team, Some(*team));
        let host = data["leaders"][slot].as_str().unwrap();
        let leader = leaders::of_type(host).unwrap();
        assert_eq!(g.players[slot].civ, leader.civ);
        if leaders::who_plays(leader.civ) != Some(leader) {
            assert_eq!(
                g.observed_leader_types.get(&slot).map(String::as_str),
                Some(host)
            );
        }
    }
    for (i, seat) in data["minor_seats"].as_array().unwrap().iter().enumerate() {
        let player = &g.players[8 + i];
        let coords = &data["minors"][seat[1].as_str().unwrap()];
        let expected = hex::offset_to_axial(
            coords[0].as_i64().unwrap() as i32,
            coords[1].as_i64().unwrap() as i32,
        );
        assert!(player.is_city_state());
        let cities = g.player_city_ids(8 + i);
        let settled = data["armies"][8 + i]
            .as_array()
            .is_some_and(|row| row.iter().any(|entry| entry[0] == "CITY"));
        if settled {
            assert_eq!(cities.len(), 1);
            assert_eq!(g.cities[&cities[0]].pos, expected);
        } else {
            assert!(cities.is_empty());
            let settlers: Vec<_> = g
                .player_unit_ids(8 + i)
                .into_iter()
                .filter(|id| g.units[id].kind == "settler")
                .collect();
            assert_eq!(settlers.len(), 1);
            assert_eq!(g.units[&settlers[0]].pos, expected);
        }
    }
}

#[cfg(any())]
fn installs_land_edges_and_actual_slots_before_first_sight() {
    let data = sample();
    let g = import(&data).unwrap();
    assert_starts(&g, &data);
    assert_eq!(g.players[12].civ, "Bandar Brunei");
    let at = |x| hex::offset_to_axial(x, 1);
    assert!(g.map.tiles[&at(0)].hills);
    assert_eq!(g.map.tiles[&at(0)].coastal_lowland, 1);
    assert_eq!(g.map.tiles[&at(0)].resource.unwrap().as_str(), "horses");
    assert!(g.map.has_river_edge(at(0), at(1)));
    assert!(g.map.has_cliff_edge(at(83), at(0)));
    assert_eq!(g.map.tiles[&at(2)].terrain, "lake");
    assert_eq!(g.map.tiles[&at(3)].resource.unwrap().as_str(), "p0k_maple");
    assert_eq!(
        g.map.tiles[&at(4)].improvement.unwrap().as_str(),
        "goody_hut"
    );
    assert_eq!(g.map.tiles[&at(5)].feature.unwrap().as_str(), "grand_mesa");
    assert!(g.player_can_see(0, hex::offset_to_axial(5, 8)));
    assert!(!g.player_can_see(0, hex::offset_to_axial(43, 8)));
    assert!(!g.player_can_see(0, at(3)));
}

#[cfg(any())]
fn replay_preserves_the_host_resources_inside_the_first_two_rings() {
    let mut data = sample();
    for (x, resource) in [(5, "RESOURCE_WINE"), (6, "RESOURCE_NITER")] {
        data["tiles"][8 * 84 + x][2] = json!(resource);
        data["tiles"][8 * 84 + x][3] = json!(1);
    }
    let game = import(&data).unwrap();
    for (x, kind) in [(5, "wine"), (6, "niter")] {
        assert_eq!(
            game.map.tiles[&hex::offset_to_axial(x, 8)]
                .resource
                .as_deref(),
            Some(kind)
        );
    }
}

#[cfg(any())]
fn a_recorded_start_keeps_every_expanded_leader() {
    for row in civvis_rules::premier::expanded::all() {
        let mut data = sample();
        data["leaders"][5] = json!(row.leader.host);
        let g = import(&data).unwrap();
        assert_starts(&g, &data);
        assert_eq!(g.premier_leader(5).unwrap().leader.host, row.leader.host);
    }
}

#[cfg(any())]
fn refuse_drift_or_unsupported_host_data_before_play() {
    let mut data = sample();
    let mut lobby = options(&data);
    lobby.seat_cheat_levels.insert(0, 1);
    assert!(Game::from_premier_board(lobby, &serde_json::to_vec(&data).unwrap()).is_err());
    data["tiles"][6][3] = json!(1);
    data["tiles"][6][2] = json!("RESOURCE_OLD_VERSION");
    assert!(import(&data)
        .err()
        .unwrap()
        .contains("RESOURCE_OLD_VERSION"));
    data["tiles"][6][3] = json!(0);
    data["tiles"][6][2] = Value::Null;
    data["minor_seats"][0][1] = data["minor_seats"][1][1].clone();
    assert!(import(&data).is_err());
    data["minor_seats"][0][1] = json!("CIVILIZATION_BRUSSELS");
    data["starts"][0] = data["starts"][1].clone();
    assert!(import(&data).is_err());
    data["starts"][0] = json!([5, 8]);
    data["leaders"][3] = json!("LEADER_MISSING_IN_THIS_BUILD");
    assert!(import(&data)
        .err()
        .unwrap()
        .contains("unsupported Premier leader"));
    data["tiles"].as_array_mut().unwrap().pop();
    assert!(import(&data)
        .err()
        .unwrap()
        .contains("invalid private BBM grid"));
}

#[cfg(any())]
fn a_dry_coastal_capital_keeps_the_archived_river_edges() {
    let mut data = sample();
    // A coast east of Scotland gives the generator space for a river
    // mouth. The imported board has neither a river nor fresh water here.
    data["tiles"][8 * 84 + 6] = json!(["TERRAIN_COAST", null, null, 0, -1, 0, 0, 8, -1, null]);
    let game = import(&data).unwrap();
    let start = hex::offset_to_axial(5, 8);
    assert_starts(&game, &data);
    assert!(!game.map.tiles[&start].has_river());
    assert_eq!(game.city_site_water(0, start), (false, true));
    assert!(!game.has_full_opening_water(0, start));
}

#[cfg(any())]
fn an_isolated_oasis_waters_itself_and_each_neighbor() {
    let mut data = sample();
    // Offset row 10 is even. Its four diagonal neighbors lie at x and x-1.
    let center = 10 * 84 + 20;
    data["tiles"][center] = json!([
        "TERRAIN_DESERT",
        "FEATURE_OASIS",
        null,
        0,
        1,
        0,
        0,
        4,
        -1,
        null
    ]);
    for n in [
        center - 85,
        center - 84,
        center - 1,
        center + 1,
        center + 83,
        center + 84,
    ] {
        data["tiles"][n][7] = json!(4);
    }
    import(&data).unwrap();
    for at in [center, center + 1] {
        data["tiles"][at][7] = json!(0);
        assert!(import(&data).err().unwrap().contains("fresh water differs"));
        data["tiles"][at][7] = json!(4);
    }
}

#[cfg(any())]
fn refuse_changed_crossings_water_and_resources() {
    let mut data = sample();
    for (i, field, value, expected) in [
        (84, 3, 2, "invalid plot attributes"),
        (85, 7, 4, "river differs"),
        (87, 7, 0, "fresh water differs"),
        (89, 7, 0, "passability differs"),
    ] {
        let previous = data["tiles"][i][field].take();
        data["tiles"][i][field] = json!(value);
        let error = import(&data).err().unwrap();
        assert!(error.contains(expected), "{error}");
        data["tiles"][i][field] = previous;
    }
}

#[cfg(any())]
fn recorded_private_game_if_supplied() {
    let Some(path) = std::env::var_os("CIVVIS_CPL_OPENING") else {
        return;
    };
    let data: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let game = import(&data).unwrap();
    assert_starts(&game, &data);
    let saved = serde_json::to_vec(&game).unwrap();
    let reloaded: Game = serde_json::from_slice(&saved).unwrap();
    assert_starts(&reloaded, &data);
}

fn with_soldiers() -> Value {
    let mut data = sample();
    let mut armies = vec![];
    for coords in data["starts"].as_array().unwrap() {
        let (x, y) = (coords[0].as_i64().unwrap(), &coords[1]);
        armies.push(json!([["UNIT_SETTLER", x, y], ["UNIT_WARRIOR", x + 1, y]]));
    }
    for minor in data["minor_seats"].as_array().unwrap() {
        let xy = &data["minors"][minor[1].as_str().unwrap()];
        let (x, y) = (xy[0].as_i64().unwrap(), &xy[1]);
        armies.push(json!([
            ["CITY", x, y],
            ["UNIT_WARRIOR", x, y],
            ["UNIT_WARRIOR", x + 1, y]
        ]));
    }
    data["armies"] = json!(armies);
    data["format"] = json!("cpl-bbm-board-2");
    data
}

#[cfg(any())]
fn each_recorded_unit_starts_on_its_own_plot_and_survives_reload() {
    let mut data = with_soldiers();
    data["leaders"][0] = json!("LEADER_MONTEZUMA");
    data["armies"][0][1][0] = json!("UNIT_AZTEC_EAGLE_WARRIOR");
    data["armies"][8][0][0] = json!("UNIT_SETTLER");
    let game = import(&data).unwrap();
    for g in [
        &game,
        &serde_json::from_slice::<Game>(&serde_json::to_vec(&game).unwrap()).unwrap(),
    ] {
        for (i, row) in data["armies"].as_array().unwrap().iter().enumerate() {
            let owned = g.player_unit_ids(i);
            assert_eq!(owned.len(), if i == 8 { 3 } else { 2 });
            for entry in row.as_array().unwrap() {
                let at = hex::offset_to_axial(
                    entry[1].as_i64().unwrap() as i32,
                    entry[2].as_i64().unwrap() as i32,
                );
                let kind = match entry[0].as_str().unwrap() {
                    "UNIT_SETTLER" => "settler",
                    "UNIT_WARRIOR" => "warrior",
                    "UNIT_AZTEC_EAGLE_WARRIOR" => "eagle_warrior",
                    _ => {
                        assert_eq!(g.cities[&g.player_city_ids(i)[0]].pos, at);
                        continue;
                    }
                };
                assert!(owned
                    .iter()
                    .map(|id| &g.units[id])
                    .any(|u| u.kind == kind && u.pos == at));
            }
        }
    }
}

#[cfg(any())]
fn recorded_minor_settlers_found_on_their_turn_and_existing_cities_keep_their_identity() {
    let mut data = with_soldiers();
    for i in 8..19 {
        data["armies"][i][0][0] = json!("UNIT_SETTLER");
    }
    let mut g = import(&data).unwrap();
    assert_starts(&g, &data);
    let existing = g.player_city_ids(19);
    assert_eq!(existing.len(), 1);
    for pid in 0..20 {
        assert_eq!((g.turn, g.current), (1, pid));
        for minor in 8..19 {
            assert_eq!(g.player_city_ids(minor).len(), usize::from(minor <= pid));
        }
        g.apply(pid, &crate::game::Action::EndTurn).unwrap();
    }
    assert_eq!(g.player_city_ids(19), existing);
    assert_eq!((g.turn, g.current), (2, 0));
    for pid in 8..20 {
        let id = g.player_city_ids(pid);
        assert_eq!(id.len(), 1);
        let city = &g.cities[&id[0]];
        assert_eq!(city.pop, 1);
        let entry = &data["armies"][pid][0];
        assert_eq!(
            city.pos,
            hex::offset_to_axial(
                entry[1].as_i64().unwrap() as i32,
                entry[2].as_i64().unwrap() as i32
            )
        );
        assert_eq!(g.player_unit_ids(pid).len(), 2);
    }
}

#[cfg(any())]
fn soldiers_cannot_go_missing_change_owner_or_add_a_handicap() {
    let data = with_soldiers();
    for (seat, index, entry) in [
        (0, 0, json!(["UNIT_SETTLER", 6, 8])),
        (0, 1, json!(["UNIT_AZTEC_EAGLE_WARRIOR", 6, 8])),
        (0, 1, json!(["UNIT_INFANTRY", 6, 8])),
        (0, 1, json!(["UNIT_WARRIOR", 2, 1])),
        (0, 1, json!(["UNIT_WARRIOR", 24, 8])),
        (19, 2, json!(["UNIT_WARRIOR", 68, 36])),
        (19, 1, json!(["UNIT_WARRIOR", 84, 36])),
    ] {
        let mut bad = data.clone();
        bad["armies"][seat][index] = entry;
        assert!(import(&bad).is_err(), "{seat}/{index}");
    }
    let mut bad = data.clone();
    bad["armies"][0]
        .as_array_mut()
        .unwrap()
        .push(json!(["UNIT_WARRIOR", 4, 8]));
    assert!(import(&bad).is_err());
    let mut bad = data.clone();
    bad["armies"].as_array_mut().unwrap().pop();
    assert!(import(&bad).is_err());
    let mut bad = data;
    bad["format"] = json!("cpl-bbm-board-1");
    assert!(import(&bad).is_err());
}
