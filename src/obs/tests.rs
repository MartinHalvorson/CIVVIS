use super::*;

#[cfg(any())]
fn reading_only_the_requested_seats_matches_the_whole_spectator_document() {
    let mut game = Game::new_full(3, 22, 16, 81_005, 120, 1, false);
    // Several cities, an unmet rival, a seat with no cities and a city-state.
    for (owner, start) in [(0, 0), (1, 1), (0, 2)] {
        let settler = game
            .player_unit_ids(start)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(owner, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    game.players[0].met.clear();
    game.players[0].bankruptcy_amenity_penalty = 2;
    for pid in [0, 1] {
        let mut rows = SpectatorRows::new(&game, pid);
        let full = observation_spectator(&game, pid);
        let players = full["players"].as_array().unwrap();
        for (seat, player) in players.iter().enumerate().rev() {
            assert_eq!(rows.get(seat), Some(player), "seat {seat} from {pid}");
        }
        assert_eq!(rows.get(0), Some(&players[0]));
        assert_eq!(rows.get(players.len()), None);
    }
}

/// The largest arrays of the document are built once and moved in. Named
/// inside `json!` they are serialized a second time, element by element, which
/// was an eighth of the worker's time on a spectated turn.
#[cfg(any())]
fn the_state_document_moves_its_largest_arrays_in_rather_than_copying_them() {
    let game = Game::new(2, 24, 18, 91_143, 60, 0);
    let observed = observation_spectator(&game, 0);
    assert_eq!(
        observed["map"]["tiles"].as_array().map(Vec::len),
        Some(game.map.tiles.len()),
        "the spectator's document still carries every tile"
    );
    assert_eq!(
        observed["units"].as_array().map(Vec::len),
        Some(game.units.len()),
        "and every unit"
    );
    assert!(observed["cities"].is_array(), "and the city list");

    let source = include_str!("../obs.rs");
    for assignment in [
        "observation[\"map\"][\"tiles\"] = Value::Array(tiles);",
        "observation[\"units\"] = units.answer(\"units\");",
        "observation[\"cities\"] = cities.answer(\"cities\");",
        "observation[\"visible\"] = visible;",
        "observation[\"turn_visible\"] = turn_visible;",
    ] {
        assert!(source.contains(assignment), "missing {assignment}");
    }
}

#[cfg(any())]
fn spectator_and_reveal_show_both_visibility_layers_in_map_order() {
    let game = Game::new_with(crate::game::GameOptions {
        map_topology: crate::setup::MapTopology::Planet,
        ..crate::game::GameOptions::new(4, 35, 16, 7, 250, 6)
    });
    let all = json!(game.map.tiles.keys().collect::<Vec<_>>());
    for view in [
        observation_spectator(&game, 0),
        observation_revealed(&game, 0),
    ] {
        assert_eq!(view["visible"], all);
        assert_eq!(view["turn_visible"], all);
    }
}

#[cfg(any())]
fn only_the_acting_seat_keeps_earlier_sight_clipped_to_the_board() {
    let mut game = Game::new(2, 24, 18, 91_143, 60, 0);
    let pid = game.current;
    let exact = game.player_visibility(pid);
    let earlier = *game
        .map
        .tiles
        .keys()
        .find(|pos| !exact.contains(pos))
        .expect("a tile beyond the opening sight perimeter");
    let mut union = exact.clone();
    union.insert(earlier);
    // Include a duplicate and an off-map coordinate as well.
    game.players[pid].turn_visible = BTreeSet::from([
        earlier,
        *exact.first().expect("an opening unit sees its own hex"),
        (900, 900),
    ]);
    for view in [observation(&game, pid), observation_player_view(&game, pid)] {
        assert_eq!(view["visible"], json!(exact));
        assert_eq!(view["turn_visible"], json!(union));
    }
    game.current = (pid + 1) % 2;
    let waiting = observation_player_view(&game, pid);
    assert_eq!(waiting["visible"], json!(exact));
    assert_eq!(waiting["turn_visible"], waiting["visible"]);
}

/// `Session::state` holds one memo across the whole document, because a frame
/// otherwise derives each city's yields, citizens and amenities again for the
/// city list, the player totals and the victory forecasts: a fifth of a
/// late-game turn. The memo may only ever save work.
#[cfg(any())]
fn a_memo_held_across_the_document_changes_nothing_in_it() {
    let game = Game::new(3, 32, 20, 77_001, 60, 0);
    let plain = observation_spectator(&game, 0);
    let memo = game.query_memo();
    assert_eq!(observation_spectator(&game, 0), plain);
    drop(memo);
    assert_eq!(
        observation_spectator(&game, 0),
        plain,
        "and it leaves no residue"
    );

    let server = include_str!("../server.rs");
    let state = server
        .split("pub fn state(&self) -> Value {")
        .nth(1)
        .expect("Session::state");
    assert!(
        state
            .trim_start()
            .starts_with("// A frame asks the same questions"),
        "the memo opens before anything is derived"
    );
    assert!(state.contains("let _memo = self.game.query_memo();"));
}

/// Pointing at a unit is a question asked through the same fog the
/// observation was built with, and it has to answer with the same
/// discipline: the omniscient spectator is told everything, a seat is told
/// nothing at all about a unit it cannot see, and what a seat *is* told
/// stops at the edge of the ground it has explored. Without the last of
/// those, the perimeter of a Knight's reach draws the coastline of a
/// continent nobody in the game has sailed to.
#[cfg(any())]
fn unit_intel_answers_the_spectator_and_keeps_a_seat_inside_its_own_fog() {
    let game = Game::new(2, 24, 18, 91_143, 60, 0);
    let (vis, explored) = visibility(&game, 0);
    let hidden = game
        .units
        .values()
        .find(|unit| unit.owner == 1 && !vis.contains(&unit.pos))
        .expect("a rival unit out of sight on turn one")
        .id;

    let open = unit_intel(&game, None, hidden);
    assert!(
        open["error"].is_null(),
        "the spectator sees the whole board"
    );
    assert_eq!(open["unit"], hidden);
    assert!(
        !open["vision"].as_array().expect("a vision set").is_empty(),
        "a unit standing anywhere can see at least its own tile"
    );

    assert_eq!(
        unit_intel(&game, Some(0), hidden)["error"],
        "that unit is not in view",
        "a seat may not ask about a unit it has not found"
    );

    // Its own unit is fair game, and every tile handed back is ground this
    // seat has actually been to.
    let mine = game
        .units
        .values()
        .find(|unit| unit.owner == 0)
        .expect("a starting unit")
        .id;
    let own = unit_intel(&game, Some(0), mine);
    assert!(own["error"].is_null());
    for field in ["reachable", "vision"] {
        for tile in own[field].as_array().expect("a tile set") {
            let pos = (
                tile[0].as_i64().expect("a column") as i32,
                tile[1].as_i64().expect("a row") as i32,
            );
            assert!(
                explored.contains(&pos),
                "{field} handed back {pos:?}, which this seat has never seen"
            );
        }
    }
}

/// The browser draws a flat chart by unrolling it about the camera, which
/// is right for a world and wrong for an arena: a Tactics battlefield is
/// walled on all four sides, so a unit at the east wall drawn again past
/// the west wall is a unit off the map. `shape` cannot answer it — an
/// arena is flat like every stock script — so the observation carries the
/// wrap itself, read off the built map so a loaded save answers too.
/// Civ VI's Map Search lists the buildings on every plot the player has
/// revealed. That is all a seat may learn this way: nothing from ground it
/// has not revealed, nothing about an empire it has not met, and nothing in
/// the document sent every frame.
#[cfg(any())]
fn map_search_finds_rival_buildings_only_on_revealed_ground_of_met_empires() {
    let mut game = Game::new(3, 40, 24, 70_127, 60, 0);
    let settler = |game: &Game, pid: usize| {
        game.player_unit_ids(pid)
            .into_iter()
            .find_map(|unit| (game.units[&unit].kind == "settler").then_some(game.units[&unit].pos))
            .expect("every seat starts with a settler")
    };
    let centre = settler(&game, 1);
    let rival = game.found_city_for(1, centre, Some("Rivalton".to_string()));
    let campus = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| *pos != centre && pos.1 == centre.1 && (pos.0 - centre.0).abs() == 1)
        .expect("the city has a neighbouring tile");
    {
        let city = game.cities.get_mut(&rival).unwrap();
        city.buildings = vec![crate::name!("monument"), crate::name!("library")];
        city.districts.insert(crate::name!("campus"), campus);
        city.pillaged_buildings.insert(crate::name!("library"));
    }
    let reveal = |game: &mut Game, tiles: &[Pos]| {
        game.players[0].explored = tiles.iter().copied().collect();
    };
    let site = |game: &Game, pos: Pos| {
        let answer = map_search_buildings(game, Some(0));
        answer["sites"]
            .as_array()
            .unwrap()
            .iter()
            .find(|site| site["pos"] == json!([pos.0, pos.1]))
            .cloned()
    };
    game.players[0].met.insert(1);

    reveal(&mut game, &[centre, campus]);
    let town = site(&game, centre).expect("the revealed centre answers");
    assert_eq!(town["owner"], json!(1));
    assert_eq!(town["buildings"], json!(["monument"]));
    assert_eq!(town["pillaged"], json!([]));
    let district = site(&game, campus).expect("the revealed district answers");
    assert_eq!(
        district["buildings"],
        json!(["library"]),
        "a building is found on its own district, not at the city"
    );
    assert_eq!(district["pillaged"], json!(["library"]));
    assert_eq!(
        district.as_object().map(serde_json::Map::len),
        Some(4),
        "a site is a tile, its owner and what stands there, and nothing else"
    );

    reveal(&mut game, &[centre]);
    assert!(site(&game, centre).is_some());
    assert!(
        site(&game, campus).is_none(),
        "an unrevealed district stays secret though its city is known"
    );

    reveal(&mut game, &[campus]);
    assert!(site(&game, campus).is_some());
    assert!(
        site(&game, centre).is_none(),
        "an unrevealed centre stays secret though its district is known"
    );

    reveal(&mut game, &[]);
    assert_eq!(map_search_buildings(&game, Some(0))["sites"], json!([]));

    reveal(&mut game, &[centre, campus]);
    game.players[0].met.clear();
    assert_eq!(
        map_search_buildings(&game, Some(0))["sites"],
        json!([]),
        "an empire this seat has not met is told about on no surface"
    );

    game.players[1].explored = [centre, campus].into_iter().collect();
    assert_eq!(
        map_search_buildings(&game, Some(1))["sites"],
        json!([]),
        "a seat's own buildings are already in its observation"
    );
    assert_eq!(
        map_search_buildings(&game, None)["sites"],
        json!([]),
        "and so are everyone's for the omniscient spectator"
    );

    game.players[0].met.insert(1);
    let seen_from_outside = live_city_json(
        &game,
        0,
        &game.cities[&rival],
        false,
        &[centre].into_iter().collect(),
    );
    for private in ["buildings", "districts", "pillaged_buildings"] {
        assert!(
            seen_from_outside.get(private).is_none(),
            "the frame sent to a seat must not carry a rival's {private}"
        );
    }

    // `Visibilities_XP2`: Secret opens the Capital, Top Secret every city.
    let details = |game: &Game| {
        let sight = [centre].into_iter().collect();
        let city = live_city_json(game, 0, &game.cities[&rival], false, &sight);
        let told: Vec<bool> = ["buildings", "queue", "yields", "citizens"]
            .into_iter()
            .map(|field| city.get(field).is_some())
            .collect();
        told
    };
    for (level, capital, open) in [
        (2.0, true, false),
        (3.0, true, true),
        (3.0, false, false),
        (4.0, false, true),
    ] {
        let access = &mut game.players[0].observed_visibility;
        access.insert(1, level);
        game.cities.get_mut(&rival).unwrap().palace = Some(capital);
        // How its owner has told the Citizens to work stays with the owner.
        assert_eq!(
            details(&game),
            [open, open, open, false],
            "{level} {capital}"
        );
    }
    game.players[0].met.remove(&1);
    assert_eq!(details(&game), [false; 4], "nobody unmet");
    game.players[0].met.insert(1);
    game.players[0].observed_visibility.clear();

    let seen_by_owner = live_city_json(
        &game,
        1,
        &game.cities[&rival],
        false,
        &[centre].into_iter().collect(),
    );
    assert_eq!(seen_by_owner["pillaged_buildings"], json!(["library"]));
    game.cities
        .get_mut(&rival)
        .unwrap()
        .pillaged_buildings
        .clear();
    let repaired = live_city_json(
        &game,
        1,
        &game.cities[&rival],
        false,
        &[centre].into_iter().collect(),
    );
    assert!(
        repaired.get("pillaged_buildings").is_none(),
        "an empty list costs every city every frame, so it is left out"
    );

    // Access opens a city nobody of ours stands in sight of, as it is today.
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let memory = game.remember_city(&game.cities[&rival]);
    game.players[0].remembered_cities.insert(rival, memory);
    game.cities.get_mut(&rival).unwrap().pop = 7;
    let mut from_afar = |level: f64| {
        game.players[0].observed_visibility.insert(1, level);
        let frame = observation(&game, 0);
        let cities = frame["cities"].as_array().unwrap();
        let city = cities.iter().find(|city| city["id"] == json!(rival));
        let city = city.expect("a remembered city");
        (city["pop"].as_i64(), city.get("yields").is_some())
    };
    assert_eq!(from_afar(3.0), (Some(1), false));
    assert_eq!(from_afar(4.0), (Some(7), true));
}

#[cfg(any())]
fn the_observation_says_whether_east_and_west_are_the_same_edge() {
    let arena = Game::new_with(crate::game::GameOptions {
        map_script: crate::setup::MapScript::Battlefield,
        ..crate::game::GameOptions::new(2, 12, 12, 4_402, 60, 0)
    });
    assert!(arena.is_arena());
    assert_eq!(observation_spectator(&arena, 0)["map"]["shape"], "flat");
    assert_eq!(
        observation_spectator(&arena, 0)["map"]["wrap_x"],
        json!(false),
        "an arena has a wall where a world has a seam"
    );

    // Every other shape does come back on itself: a cylinder through its
    // own east-west seam, a globe through its geometry.
    let world = Game::new_full(2, 20, 14, 4_402, 60, 1, false);
    assert_eq!(
        observation_spectator(&world, 0)["map"]["wrap_x"],
        json!(true)
    );
    let size = crate::setup::MapSize::for_players(2);
    let (width, height) = size.dimensions(crate::setup::MapTopology::Planet);
    let globe = Game::new_with(crate::game::GameOptions {
        map_topology: crate::setup::MapTopology::Planet,
        ..crate::game::GameOptions::new(2, width, height, 4_402, 60, 2)
    });
    assert_eq!(
        observation_spectator(&globe, 0)["map"]["wrap_x"],
        json!(true)
    );
}

#[cfg(any())]
fn tile_hover_identifies_the_owning_city_and_orders_each_gameplay_layer() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let capital_position = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|unit| {
            let unit = &game.units[&unit];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .expect("the player starts with a settler");
    let city_id = game.found_city_for(0, capital_position, None);
    let city = &game.cities[&city_id];
    let tile = &game.map.tiles[&city.pos];
    let tourism = game.tourism_by_tile(0);
    let spectator = revealed_resources(&game, 0, true);
    let seated = revealed_resources(&game, 0, false);
    let live = tile_json(&game, tile, Some(0), &spectator, true, &tourism, None);
    assert_eq!(live["owner_city"], json!(city_id));
    assert_eq!(live["owner_city_name"], json!(city.name));
    assert!(live["tourism"].is_number());

    let remembered = tile_json(&game, tile, Some(0), &seated, false, &tourism, None);
    assert_eq!(remembered["owner_city"], json!(city_id));
    assert!(remembered["tourism"].is_null());
    assert!(
        remembered["owner_city_name"].is_null(),
        "current city names must not leak through a remembered tile"
    );

    game.cities
        .get_mut(&city_id)
        .unwrap()
        .pressure
        .insert("Test Faith".to_string(), 240.0);
    let observed = observation_spectator(&game, 0);
    let observed_city = observed["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|candidate| candidate["id"] == city_id)
        .unwrap();
    assert_eq!(observed_city["religious_pressure"]["Test Faith"], 240.0);
    assert!(observed_city["atheist_pressure"].is_number());
    assert!(observed_city["power_demand"].is_number());
    assert!(observed_city["power_supply"].is_number());
    assert!(observed_city["powered"].is_boolean());
    assert!(observed_city["loyalty"].is_number());
    assert!(observed_city["loyalty_per_turn"].is_number());

    // Mixed contract: markup lives in the document, renderer code in its
    // external script - assert the whole page source.
    let index_owned = format!(
        "{}{}",
        include_str!("../../web/index.html"),
        include_str!("../../web/assets/app.js")
    );
    let index: &str = &index_owned;
    assert!(index.contains("id=\"map-controls-dock\""));
    // The compact two-column menu pairs related readings: land and borders,
    // city planning and empire detail, then culture, tile value, and the
    // two city-pressure lenses.
    let toolbar = index
        .split_once("<div id=\"map-lens-strip\"")
        .expect("map lens toolbar")
        .1
        .split_once("</div>")
        .expect("end of map lens toolbar")
        .0;
    let lenses: Vec<&str> = toolbar
        .match_indices("data-map-lens=\"")
        .map(|(at, marker)| {
            let rest = &toolbar[at + marker.len()..];
            &rest[..rest.find('"').expect("lens name is quoted")]
        })
        .collect();
    assert_eq!(
        lenses,
        [
            "continent",
            "political",
            "settler",
            "empire",
            "religion",
            "government",
            "appeal",
            "tourism",
            "loyalty",
            "power",
        ],
        "every manual Civilization VI lens belongs in the toolbar, in reading order"
    );
    for renderer in [
        "function drawReligiousPressureRing(",
        "function drawLoyaltyLensFlat(",
        "function drawLoyaltyLensPlanet(",
        "function drawPowerLensFlat(",
        "function drawPowerLensPlanet(",
        "function drawFlatLensGroupLabels(",
        "function drawPlanetLensGroupLabels(",
        "function drawThematicLensFlat(",
        "function drawThematicLensPlanet(",
        "function drawEmpireDetailsFlat(",
        "function drawEmpireDetailsPlanet(",
    ] {
        assert!(
            index.contains(renderer),
            "the lens toolbar is missing renderer {renderer}"
        );
    }
    // Civilization VI puts the Settler lens on `4` and the whole set on
    // `2` through `0`; this client's roster is that same set, so the keys
    // are that game's too rather than a shorter list of its own.
    assert!(index.contains(
        "{id: \"LensSettler\", key: \"4\", spectator: true, run: () => setMapLens(\"settler\")},"
    ));
    for (id, key, lens) in [
        ("LensContinent", "2", "continent"),
        ("LensAppeal", "3", "appeal"),
        ("LensGovernment", "5", "government"),
        ("LensPolitical", "6", "political"),
        ("LensTourism", "7", "tourism"),
        ("LensLoyalty", "8", "loyalty"),
        ("LensEmpire", "9", "empire"),
        ("LensPower", "0", "power"),
    ] {
        assert!(
                index.contains(&format!(
                    "{{id: \"{id}\", key: \"{key}\", spectator: true, run: () => setMapLens(\"{lens}\")}},"
                )),
                "the {lens} lens must answer Civ 6's own {key}"
            );
    }
    let start = index
        .find("function tileTipLines(t, pos, tileKey)")
        .expect("the tile hover has one ordered builder");
    let end = index[start..]
        .find("\n// tooltip")
        .map(|offset| start + offset)
        .expect("the tile hover builder ends before its event handler");
    let hover = &index[start..end];
    let ordered = [
        "for (const unit of state.units)",
        "lines.push(...tileBuiltTipLines(t, city));",
        "tileOwnershipTipLine(t)",
        "lines.push(tileTerrainTipLine(t));",
        "const resource = tileResourceTipLine(t);",
        "lines.push(...tileBaseYieldLines(t));",
        "const yields = tileTotalYields(t);",
        "const mp = tileMoveCost(t);",
        "const defense = tileDefense(t);",
        "if (t.appeal !== null && t.appeal !== undefined)",
    ];
    let mut previous = 0;
    for marker in ordered {
        let at = hover
            .find(marker)
            .unwrap_or_else(|| panic!("the tile hover is missing {marker}"));
        assert!(
            at >= previous,
            "tile hover layer {marker} is out of the requested order"
        );
        previous = at;
    }
    assert!(index.contains(".tip-primary, .tip-unit"));
    assert!(index.contains("function civPossessive(civ)"));
    assert!(index.contains("function tileTerrainTipLine(t)"));
    assert!(index.contains("function tileBuiltTipLines(t, city)"));
    assert!(index.contains("function tileBaseYieldLines(t)"));
    assert!(index.contains("function tileTotalYields(t)"));
    assert!(index.contains("function tileYieldMarkers(yields)"));
    assert!(hover.contains("${civPossessive(civ)} ${titleCase(unit.type)} - "));
    assert!(hover.contains("Total tile yields: ${yieldWords || \"unavailable\"}"));
    assert!(hover.contains("Movement: ${movement}"));
    assert!(hover.contains("Defense: ${defenseText}"));
    assert!(hover.contains("Appeal: "));
    assert!(!hover.contains("civAdjective("));
    assert!(!hover.contains("Capital: "));
    assert!(!hover.contains("<b>"));
}

#[cfg(any())]
fn player_cities_name_their_governor_and_spectator_cities_do_not() {
    let mut game = Game::new(2, 18, 12, 70_126, 25, 0);
    let capital_position = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|unit| {
            let unit = &game.units[&unit];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .expect("the player starts with a settler");
    let city_id = game.found_city_for(0, capital_position, Some("Academia".to_string()));
    game.players[0].civics.insert(crate::name!("early_empire"));
    game.apply(
        0,
        &crate::game::Action::AppointGovernor {
            governor: crate::name!("pingala"),
            city: city_id,
        },
    )
    .expect("the earned title appoints Pingala");

    let active_turn =
        game.turn + game.standard_duration(game.rules.governors["pingala"].establish_turns);
    let observed = observation(&game, 0);
    let city = observed["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|city| city["id"] == json!(city_id))
        .unwrap();
    assert_eq!(city["governor_assignment"]["id"], json!("pingala"));
    assert_eq!(city["governor_assignment"]["name"], json!("Pingala"));
    assert_eq!(city["governor_assignment"]["title"], json!("The Educator"));
    assert_eq!(city["governor_assignment"]["status"], json!("establishing"));
    assert_eq!(
        city["governor_assignment"]["turns_remaining"],
        json!(active_turn - game.turn)
    );
    assert_eq!(city["governor_assignment"]["established"], json!(false));

    let watched = observation_player_view(&game, 0);
    let watched_city = watched["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|city| city["id"] == json!(city_id))
        .unwrap();
    assert_eq!(
        watched_city["governor_assignment"]["name"],
        json!("Pingala"),
        "a read-only player perspective retains that player's private posting"
    );

    let spectated = observation_spectator(&game, 0);
    let spectator_city = spectated["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|city| city["id"] == json!(city_id))
        .unwrap();
    assert!(
        spectator_city.get("governor_assignment").is_none(),
        "omniscient spectator city records stay free of player-only Governor labels"
    );

    game.turn = active_turn;
    let established = observation(&game, 0);
    let established_city = established["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|city| city["id"] == json!(city_id))
        .unwrap();
    assert_eq!(
        established_city["governor_assignment"]["status"],
        json!("established")
    );
    assert_eq!(
        established_city["governor_assignment"]["turns_remaining"],
        json!(0)
    );
    assert_eq!(
        established_city["governor_assignment"]["established"],
        json!(true)
    );

    const INDEX: &str = include_str!("../../web/assets/app.js");
    assert!(INDEX.contains("function cityGovernor(city)"));
    assert!(INDEX.contains("if (!state || SPEC || !city) return null;"));
    assert!(INDEX.contains("const posting = `⚑ ${governor.name.toUpperCase()}${waiting}`;"));
    assert!(INDEX
        .contains("`<b>${governor.name} · ${governor.title} · ${governorStatus(governor)}</b>"));
    assert!(INDEX.contains("const mine = posting !== undefined;"));
    assert!(INDEX.contains("posting.city === null ? \"Awaiting a city assignment.<br>\""));
}

/// The player HUD and the victory tracker are drawn from `players`, so an
/// empire nobody has met has to be missing from it rather than merely
/// skipped by the browser. What is left is the seat's identity — the id
/// and civ its cities fly on the map — and nothing anyone could rank it by.
#[cfg(any())]
fn an_unmet_civilization_reaches_the_wire_as_identity_and_nothing_else() {
    let mut game = Game::new(2, 18, 12, 74_115, 25, 0);
    for pid in 0..2 {
        game.players[pid].met.clear();
    }
    let hidden = &observation(&game, 0)["players"][1];
    assert_eq!(hidden["met"], json!(false));
    assert_eq!(hidden["civ"], json!(game.players[1].civ));
    for withheld in [
        "score",
        "victories",
        "yields",
        "totals",
        "military",
        "cities",
        "population",
        "gold",
        "leader",
        "agenda",
        "government",
        "age",
        "wonder_count",
        "nuclear_devices",
        "thermonuclear_devices",
        "opinion_of_me",
    ] {
        assert!(
            hidden[withheld].is_null(),
            "an unmet civilization must not report {withheld}"
        );
    }
    // The viewer is always on its own ledger, and so is the omniscient
    // spectator's whole table.
    assert_eq!(observation(&game, 0)["players"][0]["met"], json!(true));
    let spectated = observation_spectator(&game, 0);
    assert_eq!(spectated["players"][1]["met"], json!(true));
    assert!(spectated["players"][1]["score"].is_number());

    game.record_contact(0, 1);
    let found = &observation(&game, 0)["players"][1];
    assert_eq!(found["met"], json!(true));
    assert!(
        found["score"].is_number(),
        "the dashboard arrives on contact"
    );
    assert!(!found["victories"].is_null());
    assert_eq!(
        observation(&game, 1)["players"][0]["met"],
        json!(true),
        "and the meeting was mutual"
    );
}

/// The standings' NUK column counts finished devices of both classes, so
/// the two stockpile counters have to reach the wire separately and unmixed
/// with the Manhattan Project that unlocked them. Whether the bomb exists
/// at all is the world's own fact beside `world_era`: nobody can hold a
/// device before somebody researches nuclear fission, and no seat learns
/// from it who that somebody was.
#[cfg(any())]
fn the_world_reports_when_nuclear_weapons_have_been_unlocked() {
    let mut game = Game::new_full(3, 22, 16, 74_117, 25, 1, false);
    assert_eq!(
        observation_spectator(&game, 0)["nuclear_weapons_unlocked"],
        json!(false),
        "an ancient world has not invented the bomb"
    );
    assert_eq!(
        observation(&game, 1)["nuclear_weapons_unlocked"],
        json!(false)
    );

    game.players[2]
        .techs
        .insert(crate::name!("nuclear_fission"));
    for observed in [observation_spectator(&game, 0), observation(&game, 1)] {
        assert_eq!(
            observed["nuclear_weapons_unlocked"],
            json!(true),
            "the whole world is in the nuclear age once one civilization is"
        );
        assert!(
            observed["players"][2]["techs"].is_null(),
            "and it still says nothing about whose tech tree it came from"
        );
    }

    // History does not un-happen: losing the empire that invented the bomb
    // does not un-invent it.
    game.players[2].alive = false;
    assert_eq!(
        observation_spectator(&game, 0)["nuclear_weapons_unlocked"],
        json!(true)
    );
}

/// Both classes of device are counted, apart, for every civilization the
/// viewer has met — the same public ledger military strength rides on.
#[cfg(any())]
fn player_standings_report_each_civilizations_nuclear_stockpile() {
    let mut game = Game::new_full(3, 22, 16, 74_117, 25, 1, false);
    game.players[0]
        .science_projects
        .insert("manhattan_project".to_string());
    game.players[0]
        .counters
        .insert("project_effect:nuclear_devices".to_string(), 3);
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 2);

    let observed = observation_spectator(&game, 0);
    let armed = &observed["players"][0];
    assert_eq!(armed["nuclear_devices"], json!(3));
    assert_eq!(armed["thermonuclear_devices"], json!(2));
    assert!(
        armed["science_projects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|project| project == "manhattan_project"),
        "the project that unlocks the column is named on the same ledger"
    );
    // Everybody else is on the same ledger with an explicit nothing, so a
    // disarmed row reads as a zero rather than as an unavailable figure.
    let disarmed = &observed["players"][1];
    assert_eq!(disarmed["nuclear_devices"], json!(0));
    assert_eq!(disarmed["thermonuclear_devices"], json!(0));

    const APP: &str = include_str!("../../web/assets/app.js");
    assert!(
        APP.contains("[\"nukes\", \"Nuclear stockpile\", worldStandingsInPlay],"),
        "the column stands from turn one wherever there is an empire to arm"
    );
    assert!(APP.contains("nukes:[\"NUK\", \"Nuclear devices held\"],"));
}

/// The UNIT column counts a civilization's whole roster, and says apart how
/// many of those units fight. It is a fact of the empire like its strength,
/// so a seat reads a met rival's count whole, wherever those units stand.
#[cfg(any())]
fn player_standings_count_each_civilizations_units() {
    let mut game = Game::new_full(3, 22, 16, 74_117, 25, 1, false);
    let roster = |game: &Game, seat: usize| {
        game.units
            .values()
            .filter(|unit| unit.owner == seat)
            .count()
    };
    let fighting = |game: &Game, seat: usize| {
        game.units
            .values()
            .filter(|unit| unit.owner == seat)
            .filter(|unit| game.rules.units[unit.kind].class == "military")
            .count()
    };
    let (before, fighting_before) = (roster(&game, 1), fighting(&game, 1));
    let home = game
        .units
        .values()
        .find(|unit| unit.owner == 1)
        .expect("the rival starts with a unit")
        .pos;
    game.spawn_unit("warrior", 1, home);
    game.spawn_unit("builder", 1, home);

    let observed = observation_spectator(&game, 0);
    let rival = &observed["players"][1];
    assert_eq!(rival["unit_count"], json!(before + 2));
    assert_eq!(
        rival["military_unit_count"],
        json!(fighting_before + 1),
        "a Builder is a unit and not an army"
    );
    assert_eq!(
        observed["players"][0]["unit_count"],
        json!(roster(&game, 0)),
        "every civilization is counted off its own roster"
    );

    // A seat that has met the rival reads the same whole count through its
    // own fog, however few of those units it can see.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let through_fog = observation(&game, 0);
    assert_eq!(through_fog["players"][1]["unit_count"], json!(before + 2));
    assert_eq!(
        through_fog["players"][1]["military_unit_count"],
        json!(fighting_before + 1)
    );

    const APP: &str = include_str!("../../web/assets/app.js");
    assert!(
        APP.contains("[\"gold\", \"Gold\", worldStandingsInPlay], [\"units\", \"Units\"], [\"military\", \"Military\"],"),
        "the count stands between Gold and Military, on an arena too"
    );
    assert!(APP.contains("units:[\"UNIT\", \"Units fielded\"],"));
}

/// Ages belong to civilizations rather than to the observing seat. Once a
/// civilization is on the public standings ledger, its current age must be
/// present there so every row can render the AGE column independently.
#[cfg(any())]
fn player_standings_report_each_civilizations_age() {
    let mut game = Game::new_full(4, 22, 16, 74_116, 25, 1, false);
    let expected = ["heroic", "golden", "normal", "dark"];
    for (player, age) in game
        .players
        .iter_mut()
        .filter(|player| player.is_major())
        .zip(expected)
    {
        player.age = age.to_string();
    }

    let observed = observation_spectator(&game, 0);
    let ages = observed["players"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|player| {
            !player["is_minor"].as_bool().unwrap_or(false)
                && !player["is_barbarian"].as_bool().unwrap_or(false)
        })
        .map(|player| player["age"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ages, expected);

    const INDEX: &str = include_str!("../../web/assets/app.js");
    let age_column = INDEX.find("{key:\"age\", label:\"Age\"").unwrap();
    let closest_column = INDEX
        .find("{key:\"closest_victory\", label:\"Closest victory\"")
        .unwrap();
    let next_column = INDEX[closest_column + 1..].find("{key:\"").unwrap() + closest_column + 1;
    assert_eq!(
        next_column, age_column,
        "the resizable AGE column belongs immediately after CLOSEST"
    );
    assert!(INDEX.contains("age:[\"AGE\", \"Civilization age\"],"));
    assert!(INDEX.contains("diplomacy-identity-field diplomacy-age"));
}

/// The viewer starts a world facing wherever it was found and only puts
/// north at the top once the civilization it is watching can find north, so
/// the observation has to say. A spectator is above the world rather than in
/// it and always can; a civilization has to research it.
#[cfg(any())]
fn finding_north_is_a_technology_for_a_civilization_and_free_for_a_spectator() {
    let mut game = Game::new(2, 18, 12, 11, 25, 0);
    assert!(
        game.rules.techs.get(NORTH_TECH).is_some(),
        "{NORTH_TECH} must name a technology in the shipped tree",
    );
    game.players[0].techs.remove(&Name::new(NORTH_TECH));

    let own = observation(&game, 0);
    assert_eq!(own["me"]["found_north"], json!(false));
    assert_eq!(own["me"]["north_tech"], json!(NORTH_TECH));
    // Watching one civilization's own view is that civilization's knowledge.
    assert_eq!(
        observation_player_view(&game, 0)["me"]["found_north"],
        json!(false),
    );
    assert_eq!(
        observation_spectator(&game, 0)["me"]["found_north"],
        json!(true),
    );

    game.players[0].techs.insert(Name::new(NORTH_TECH));
    assert_eq!(observation(&game, 0)["me"]["found_north"], json!(true));
    assert_eq!(
        observation_player_view(&game, 0)["me"]["found_north"],
        json!(true),
    );
}

/// The other half of a world's bearing, and all of its extent: a people
/// know their world comes back on itself once their own knowledge has run
/// the whole way round it. A spectator is above the world and is told at
/// once; a civilization has to go.
#[cfg(any())]
fn going_the_whole_way_round_is_earned_by_a_civilization_and_free_for_a_spectator() {
    let mut game = Game::new(2, 18, 12, 11, 25, 0);

    let own = observation(&game, 0);
    assert_eq!(own["me"]["went_around"], json!(false));
    assert_eq!(
        observation_player_view(&game, 0)["me"]["went_around"],
        json!(false),
    );
    assert_eq!(
        observation_spectator(&game, 0)["me"]["went_around"],
        json!(true),
    );

    game.players[0].went_around = true;
    assert_eq!(observation(&game, 0)["me"]["went_around"], json!(true));
    assert_eq!(
        observation_player_view(&game, 0)["me"]["went_around"],
        json!(true),
    );
}

/// Sailing round the world is a proof that it is round. A people who set
/// out west and came home from the east have settled the question on the
/// water, without anyone having to read it in a book first.
#[cfg(any())]
fn a_lap_of_the_world_proves_it_round_without_the_technology() {
    let mut game = Game::new(2, 18, 12, 11, 25, 0);
    for tech in GLOBE_TECHS {
        game.players[0].techs.remove(&Name::new(tech));
    }
    game.players[0].great_people.clear();
    game.players[0].went_around = false;
    assert_eq!(observation(&game, 0)["me"]["knows_globe"], json!(false));

    game.players[0].went_around = true;
    assert_eq!(observation(&game, 0)["me"]["knows_globe"], json!(true));
    // Still only the world they have been round: the far end of the system
    // waits for an instrument above the air either way.
    assert_eq!(observation(&game, 0)["me"]["sees_exoplanet"], json!(false));
}

/// The shape of the world is the same kind of fact as which way is north:
/// the viewer has to be told, because it draws a globe a people who have not
/// worked it out yet are not supposed to be looking at. Either proof opens
/// it, the great person opens it early, and the far end of the system waits
/// for an eye above the air.
#[cfg(any())]
fn a_round_world_is_a_discovery_and_the_far_planet_waits_for_a_satellite() {
    let mut game = Game::new(2, 18, 12, 11, 25, 0);
    for tech in GLOBE_TECHS {
        assert!(
            game.rules.techs.get(tech).is_some(),
            "{tech} must name a technology in the shipped tree",
        );
        game.players[0].techs.remove(&Name::new(tech));
    }
    assert!(
        game.rules.great_people.get(GLOBE_GREAT_PERSON).is_some(),
        "{GLOBE_GREAT_PERSON} must name a great person in the shipped roster",
    );
    game.players[0].great_people.clear();
    game.players[0].science_projects.remove(EXOPLANET_EYE);

    let own = observation(&game, 0);
    assert_eq!(own["me"]["knows_globe"], json!(false));
    assert_eq!(own["me"]["sees_exoplanet"], json!(false));
    assert_eq!(own["me"]["globe_techs"], json!(GLOBE_TECHS));
    assert_eq!(own["me"]["globe_great_person"], json!(GLOBE_GREAT_PERSON));
    assert_eq!(own["me"]["exoplanet_eye"], json!(EXOPLANET_EYE));
    assert_eq!(
        observation_player_view(&game, 0)["me"]["knows_globe"],
        json!(false),
    );
    // A spectator is above the world and has never had to prove anything
    // about it, so the whole system is open from the first turn.
    let watching = observation_spectator(&game, 0);
    assert_eq!(watching["me"]["knows_globe"], json!(true));
    assert_eq!(watching["me"]["sees_exoplanet"], json!(true));

    // Each road on its own is enough.
    for tech in GLOBE_TECHS {
        game.players[0].techs.insert(Name::new(tech));
        assert_eq!(observation(&game, 0)["me"]["knows_globe"], json!(true));
        game.players[0].techs.remove(&Name::new(tech));
    }
    game.players[0]
        .great_people
        .push(GLOBE_GREAT_PERSON.to_string());
    assert_eq!(observation(&game, 0)["me"]["knows_globe"], json!(true));

    // The other star stays out of reach until something has actually been
    // put up there to see it with.
    assert_eq!(observation(&game, 0)["me"]["sees_exoplanet"], json!(false));
    game.players[0]
        .science_projects
        .insert(EXOPLANET_EYE.to_string());
    assert_eq!(observation(&game, 0)["me"]["sees_exoplanet"], json!(true));
}

/// The rung between the round world and the space age.
///
/// The five wandering stars are naked-eye objects — Mercury, Venus, Mars,
/// Jupiter and Saturn have been in every sky anybody ever looked at — so a
/// people who know their world is a ball can place all five. Everything
/// past Saturn arrived with the telescope, and it arrived as one piece:
/// Uranus in 1781, Ceres in 1801, Neptune in 1846 by prediction, and in
/// 1838 the first measured distance to another star. The gate hands over
/// the outer system and a neighbourhood with real distances in it together,
/// because that is when both of them turned up.
#[cfg(any())]
fn the_outer_system_waits_for_the_instrument_that_found_it() {
    let mut game = Game::new(2, 18, 12, 5_517, 25, 0);

    // A people who cannot place their own world round have no system to put
    // an outer planet in, so the discovery on its own is not enough.
    game.players[0]
        .techs
        .insert(Name::new(OUTER_SYSTEM_TECHS[0]));
    assert_eq!(observation(&game, 0)["me"]["knows_globe"], json!(false));
    assert_eq!(
        observation(&game, 0)["me"]["sees_outer_system"],
        json!(false),
    );

    // With the round world proved, the same discovery opens it.
    game.players[0].went_around = true;
    assert_eq!(
        observation(&game, 0)["me"]["sees_outer_system"],
        json!(true),
    );

    // Newton is the recruit who does it without the discovery, for the same
    // reason Hypatia opens the globe: the reflecting telescope every one of
    // those findings was made with a descendant of is his.
    game.players[0]
        .techs
        .remove(&Name::new(OUTER_SYSTEM_TECHS[0]));
    assert_eq!(
        observation(&game, 0)["me"]["sees_outer_system"],
        json!(false),
    );
    game.players[0]
        .great_people
        .push(OUTER_SYSTEM_GREAT_PERSON.to_string());
    assert_eq!(
        observation(&game, 0)["me"]["sees_outer_system"],
        json!(true),
    );

    // A civilization that skipped straight to putting an eye above the air
    // is not sent back down a rung for it. The ladder only ever climbs.
    let mut leaper = Game::new(2, 18, 12, 5_519, 25, 0);
    leaper.players[0].went_around = true;
    leaper.players[0]
        .science_projects
        .insert(EXOPLANET_EYE.to_string());
    let seen = observation(&leaper, 0);
    assert_eq!(seen["me"]["sees_exoplanet"], json!(true));
    assert_eq!(seen["me"]["sees_outer_system"], json!(true));

    // And a spectator was never the party in the dark about any of it.
    let watching = observation_spectator(&game, 1);
    assert_eq!(watching["me"]["sees_outer_system"], json!(true));
    assert_eq!(
        observation_player_view(&game, 1)["me"]["sees_outer_system"],
        json!(false),
    );

    // The client is told which discovery it was, so it does not have to
    // invent the sentence naming it.
    let own = observation(&game, 0);
    assert_eq!(own["me"]["outer_system_techs"], json!(OUTER_SYSTEM_TECHS));
    assert_eq!(
        own["me"]["outer_system_great_person"],
        json!(OUTER_SYSTEM_GREAT_PERSON),
    );
}

/// A launch is a fact about the world, not about the shape the world is
/// drawn in, so the same craft belongs over a flat board as over the globe.
/// A sheet of paper has no limb for it to pass behind, so what a flat map
/// draws is the ground track: the line directly under the craft, laid a
/// little further west on every pass because the world turned underneath
/// while the craft went round. That westward term is the whole difference
/// between an orbit and a wave scrolling across a chart, so it is the part
/// worth pinning.
#[cfg(any())]
fn a_launched_satellite_crosses_a_flat_board_as_a_ground_track() {
    let mut game = Game::new(2, 18, 12, 4_412, 25, 0);
    assert!(
        game.rules.projects.contains_key(EXOPLANET_EYE),
        "{EXOPLANET_EYE} must name a shipped project",
    );
    for player in game.players.iter_mut() {
        player.science_projects.clear();
    }
    game.record_contact(0, 1);
    let projects = |observed: &Value, pid: usize| -> Vec<String> {
        observed["players"][pid]["science_projects"]
            .as_array()
            .expect("a met civilization reports what it has finished")
            .iter()
            .map(|project| project.as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert!(projects(&observation(&game, 1), 0).is_empty());
    game.players[0]
        .science_projects
        .insert(EXOPLANET_EYE.to_string());
    // The neighbour sees whose satellite it is, which is what colours the
    // track. An unmet civilization reports nothing at all and so has no
    // craft drawn for it; that contract has its own test.
    assert_eq!(
        projects(&observation(&game, 1), 0),
        vec![EXOPLANET_EYE.to_string()],
    );

    const INDEX: &str = include_str!("../../web/assets/app.js");
    assert!(INDEX.contains("satellite:\"launch_earth_satellite\","));
    // One orbit per civilization, in the world's own frame, so the globe
    // and the flat board draw the same launch rather than two of them.
    assert!(INDEX.contains("function skyOrbit(player) {"));
    assert!(INDEX.contains("const SKY_SATELLITE_ALTITUDE_SCALE = 1.7;"));
    assert!(INDEX.contains(
        "function skySatelliteOrbit(player, index, radius, elements = skyOrbit(player)) {"
    ));
    assert!(INDEX.contains("const orbit = skyOrbit(player);"));
    // The ground track itself: the orbit's own latitude and longitude, less
    // the turn the world made under it.
    assert!(INDEX.contains("const FLAT_SAT_DRIFT = .1;"));
    assert!(INDEX.contains("const FLAT_SAT_TAIL_SCALE = .3;"));
    assert!(INDEX.contains("const FLAT_SAT_HORIZON_RADIUS = .024;"));
    assert!(INDEX.contains("function flatSatelliteGround(orbit, theta) {"));
    assert!(
        INDEX.contains("- FLAT_SAT_DRIFT * theta;"),
        "a ground track without the world's own turn under it is a sine wave",
    );
    assert!(INDEX.contains("track(-1.35 * FLAT_SAT_TAIL_SCALE, 0, 1, .2, false);"));
    assert!(INDEX.contains("track(-.38 * FLAT_SAT_TAIL_SCALE, 0, 1.4, .45, false);"));
    assert!(INDEX.contains("const horizon = WW() * FLAT_SAT_HORIZON_RADIUS;"));
    // Overhead is only in the picture once the camera is off the ground,
    // and the board keeps painting while a craft is up there — a strategic
    // map is otherwise perfectly still between turns.
    assert!(INDEX.contains("if (!state || planetMap()) return 0;"));
    assert!(INDEX.contains("return Math.max(0, Math.min(1, (.86 - cam.scale) / .34));"));
    assert!(INDEX.contains("flatSkyShown() > .02 && skyCrews().satellite.length > 0"));
    assert!(INDEX.contains("|| planetSkyAnimating() || flatSkyAnimating();"));
    assert!(INDEX.contains("  drawFlatSatellites(now0);\n  drawFlatLaunches(now0);"));
}

#[cfg(any())]
fn space_race_launches_use_mission_specific_rockets_on_both_maps() {
    // Mixed contract: markup lives in the document, renderer code in its
    // external scripts - assert the whole page source. The rockets themselves
    // are in app_launches.js, loaded ahead of the renderer that flies them.
    let index_owned = format!(
        "{}{}{}",
        include_str!("../../web/index.html"),
        include_str!("../../web/assets/app_launches.js"),
        include_str!("../../web/assets/app.js")
    );
    let index: &str = &index_owned;

    // Apollo 11 flew Saturn V, Mars gets the Starship silhouette, and the
    // exoplanet mission gets the same silhouette at exactly twice the
    // scale — doubled uniformly, with a matching double-size plume, so the
    // monumental ship keeps rocket proportions instead of reading as an
    // egg with fins.
    assert!(index.contains(
        "moon:{project:SKY_CHAIN.moon, duration:2800, body:\"moon\", rocket:\"saturn_v\"}"
    ));
    assert!(index.contains(
        "mars:{project:SKY_CHAIN.mars, duration:3600, body:\"mars\", rocket:\"starship\"}"
    ));
    assert!(index.contains(
            "expedition:{project:SKY_CHAIN.expedition, duration:3000, body:\"exo\", rocket:\"starship_xl\"}"
        ));
    assert!(index.contains("function drawMissionRocket(rocket, player, size, now"));
    assert!(index.contains("length:starshipLength * 2"));
    assert!(index.contains("halfWidth:starshipHalfWidth * 2, plume:2,"));
    assert!(index.contains("const flame = size * (shape.plume || 1);"));

    // Spaceflight visuals default to visible, retain a viewer preference,
    // and treat the perpetual satellite orbit like a rocket animation.
    assert!(index.contains(
            "<input type=\"checkbox\" id=\"rocketanimchk\" checked> Show rocket &amp; satellite animations"
        ));
    assert!(index.contains(
            "let SHOW_ROCKET_ANIMATIONS = localStorage.getItem(\"civvis-show-rocket-animations\") !== \"0\";"
        ));
    assert!(index.contains("function setShowRocketAnimations(on)"));
    assert!(index.contains("if (!SHOW_ROCKET_ANIMATIONS) anim.skyLaunches.length = 0;"));
    assert!(index.contains("rockets.onchange = () => setShowRocketAnimations(rockets.checked);"));
    assert!(index.contains(
            "function drawSkySatellites(crew, camera, radius, centerX, centerY, alpha, now) {\n  if (!SHOW_ROCKET_ANIMATIONS) return;"
        ));
    assert!(index.contains("cx.clip(\"evenodd\");"));
    assert!(index
        .contains("function drawFlatSatellites(now) {\n  if (!SHOW_ROCKET_ANIMATIONS) return;"));

    // State-diff detection is shared, then each projection owns a flight
    // path while both call the same rocket-art renderer.
    assert!(index.contains("function queueSkyLaunches(prev, next"));
    assert!(index.contains("if (!SHOW_ROCKET_ANIMATIONS || !prev || !next"));
    assert!(index.contains("function drawSkyLaunches(crews, placements"));
    assert!(index.contains("function flatLaunchRoute(launch, player)"));
    assert!(index.contains("function drawFlatLaunches(now)"));
    assert!(index.contains("drawMissionRocket(flight.rocket, player, size, now, pixel, fade);"));
    assert!(index.contains(
            "drawFlatSatellites(now0);\n  drawFlatLaunches(now0);\n  drawMissileStrikes(now0);\n  drawNuclearBlasts(now0);"
        ));
    assert!(index.contains(
            "return SHOW_ROCKET_ANIMATIONS && (activeSkyLaunches().length > 0 ||\n    (flatSkyShown() > .02"
        ));
}

/// The simulation is allowed to finish many turns while one mission
/// rocket is still on screen. Its route therefore belongs to the frame in
/// which the project completed, while only its progress along that frozen
/// route belongs to the wall clock. In particular, the Exoplanet
/// Expedition starts accumulating light-years on the following turn; using
/// that live distance as the temporary rocket's endpoint pulls the launch
/// off-screen at fast spectator paces even though its timer is still live.
#[cfg(any())]
fn space_race_launches_outlive_fast_turn_boundaries() {
    // Mixed contract: markup lives in the document, renderer code in its
    // external script - assert the whole page source.
    let index_owned = format!(
        "{}{}",
        include_str!("../../web/index.html"),
        include_str!("../../web/assets/app.js")
    );
    let index: &str = &index_owned;

    let queue = index
        .split_once("function queueSkyLaunches(")
        .unwrap()
        .1
        .split_once("function activeSkyLaunches(")
        .unwrap()
        .0;
    assert!(queue.contains("endsAt:now + flight.duration"));
    assert!(queue.contains("originPos:Array.isArray(origin) ? [...origin] : null"));
    assert!(queue.contains("crew:launchCrew"));
    assert!(queue.contains("expeditionProgress:Math.max(0, Math.min(1,"));
    // The rocket leaves from the Spaceport that ran the project. Only an
    // empire with no visible Spaceport falls back to its anchor city.
    assert!(
        queue.contains("const origin = skyLaunchOrigin(prev, next, player.id, flight.project) ||")
    );
    assert!(index.contains("function citySpaceportPos(city)"));
    assert!(index.contains("RULES?.districts?.[district]?.replaces !== \"spaceport\""));
    assert!(index.contains("owned(prev).find(city => (city.queue || [])[0]?.project === project)"));

    let lifetime = index
        .split_once("function activeSkyLaunches(")
        .unwrap()
        .1
        .split_once("function skyLaunchInFlight(")
        .unwrap()
        .0;
    assert!(lifetime.contains("if (now >= endsAt)"));
    assert!(
        !lifetime.contains(".turn"),
        "a wall-clock launch lifetime must not expire at a turn boundary"
    );

    assert!(index.contains("place, radius, centerX, centerY, launch.expeditionProgress"));
    assert!(index.contains(
        "const anchor = launch.originPos ? {pos:launch.originPos} : playerAnchor(player.id);"
    ));
    assert!(index.contains("const player = launch.player ||"));
}

/// Keeping the launch alive across turns is not enough if nobody can see it.
/// From a close-up Earth the true route runs thousands to millions of pixels
/// off the frame, so the rocket left the picture almost at once and the next
/// turn looked as though it had cut the launch off. The film is played over
/// the part of the route in view.
#[cfg(any())]
fn a_launch_film_plays_over_the_part_of_its_route_in_view() {
    let app = include_str!("../../web/assets/app.js");

    let painter = app
        .split_once("function drawSkyLaunches(")
        .unwrap()
        .1
        .split_once("function drawSkyCaption(")
        .unwrap()
        .0;
    assert!(painter.contains("const film = skyGlobeFlight("));
    assert!(painter.contains("const at = pointAt(progress);"));
    assert!(app.contains("const film = skyLaunchFilm(start,"));
    assert!(
        !painter.contains("skyOnStage("),
        "the film is already fitted to the stage; culling it again drops its ending"
    );
    // Neither the ignition nor the arrival may be drawn at a point where the
    // frame merely cut the route.
    assert!(painter.contains("clock < .3 && !film.entering"));
    assert!(painter.contains("clock > .82 && !film.leaving"));

    let film = app
        .split_once("function skyLaunchFilm(")
        .unwrap()
        .1
        .split_once("// The rockets themselves (`skyRocketGeometry`, `drawMissionRocket`)")
        .unwrap()
        .0;
    // A route wholly in the picture keeps its true endpoints however short it
    // is: at Solar System zoom the Moon is three pixels from the Earth.
    assert!(film.contains("(!seen.entering && !seen.leaving)"));
}

/// Every launch says whose it is, and a satellite launch ends as the craft the
/// standing orbit is already drawing. It has nothing to land on, so the two
/// have to meet: same place, same velocity, one fading as the other appears.
#[cfg(any())]
fn launches_name_their_civ_and_a_satellite_hands_over_to_its_orbit() {
    let app = include_str!("../../web/assets/app.js");

    // One label, painted by every map. The old mission-only text is gone.
    assert!(app.contains("return `${civName(launch.playerId)} – ${goal}`.toUpperCase();"));
    assert!(app.contains("drawSkyLaunchLabel(launch, at.x, at.y"));
    assert!(!app.contains("\"EXOPLANET LAUNCH\""));

    assert!(
        app.contains("satellite:{project:SKY_CHAIN.satellite, duration:3200, rocket:\"orbital\"}")
    );

    // The range flown reaches the orbit's own rate exactly at the end, while
    // the height has already levelled off, so the velocity carries over.
    let ascent = app
        .split_once("function skySatelliteClimb(")
        .unwrap()
        .1
        .split_once("function skySatellitePlan(")
        .unwrap()
        .0;
    assert!(ascent.contains("const early = 3 * range - sweep, late = sweep - 2 * range;"));
    assert!(ascent.contains("from + early * p * p + late * p * p * p"));

    // The orbit a launch settles belongs to the world it was flown in.
    assert!(app.contains("...anim.skySettledOrbits.get(player.id),"));
    assert!(app.contains("anim.skySettledOrbits.clear();"));

    // Both maps hold the craft back while its rocket flies, and the rocket
    // fades over the same stretch, so neither is ever missing or doubled.
    assert!(app.contains("deployed:skySatelliteDeployed(player.id, now)"));
    assert!(app.contains("deployed = skySatelliteDeployed(player.id, now);"));
    assert!(app.contains(
        "launch.mission === \"satellite\" ? 1 - skySatelliteDeployed(player.id, now)\n    : launch.mission === \"laser\" ? 1 - skyLaunchHandover(launch, now)\n    : 1 - skySmooth((clock - .9) / .1);"
    ));
}

/// Operator, 2026-11-16: "lets add animation every time a satelite is launched
/// to speed up exoplanet. from the correct place it was launched. assuming
/// tehese satellites would go into orbit". The one launch a civilization makes
/// more than once is its Lagrange Laser Station, and a repeatable project is a
/// count rather than a row of `science_projects`, so the viewer had nothing to
/// see go up. Every station is now counted for whoever may know of it, launched
/// from the Spaceport that built it and kept in an orbit of its own.
#[cfg(any())]
fn every_laser_station_is_counted_and_launched_into_its_own_orbit() {
    let mut game = Game::new(2, 18, 12, 4_412, 25, 0);
    for project in ["lagrange_laser_station", "terrestrial_laser_station"] {
        assert!(
            game.rules.projects.contains_key(project),
            "{project} must name a shipped project",
        );
    }
    let stations =
        |observed: &Value, pid: usize| observed["players"][pid]["laser_stations"].as_i64();
    // An unmet civilization reports nothing at all, its stations included.
    for pid in 0..2 {
        game.players[pid].met.clear();
    }
    assert!(observation(&game, 1)["players"][0]["laser_stations"].is_null());
    game.record_contact(0, 1);
    assert_eq!(stations(&observation(&game, 1), 0), Some(0));
    // The counter is the one the engine bumps when the project completes.
    game.players[0]
        .counters
        .insert("project:lagrange_laser_station".to_string(), 2);
    // A Terrestrial station is built where it stands: nothing leaves the
    // ground, so it is no launch and is not counted as one.
    game.players[0]
        .counters
        .insert("project:terrestrial_laser_station".to_string(), 3);
    assert_eq!(stations(&observation(&game, 1), 0), Some(2));
    assert_eq!(stations(&observation(&game, 0), 0), Some(2));
    assert_eq!(stations(&observation_spectator(&game, 0), 0), Some(2));
    assert_eq!(stations(&observation_spectator(&game, 0), 1), Some(0));

    let app = include_str!("../../web/assets/app.js");
    let launches = include_str!("../../web/assets/app_launches.js");
    // It flies the satellite's rocket and climb, and is the one flight that is
    // not a row of `science_projects`.
    assert!(app.contains(
        "laser:{project:\"lagrange_laser_station\", duration:3200, rocket:\"orbital\", station:true},"
    ));
    assert!(app.contains("if (flight.station || oldProjects.includes(flight.project) ||"));
    assert!(app.contains("queueSkyLaserLaunches(prev, next, player, old, now);"));
    assert!(launches.contains("Math.floor(+player?.laser_stations || 0)"));
    // From the Spaceport that built it: the cities that were running the
    // project and have since dropped it or started their production over.
    assert!(launches.contains("function skyLaserOrigins(prev, next, pid, count) {"));
    assert!(launches.contains("const pads = skyLaserOrigins(prev, next, player.id, fresh);"));
    assert!(launches.contains("(+after.get(city.id).production || 0) < (+city.production || 0);"));
    // Into an orbit of its own, planned and kept under the station's id, so a
    // station's launch never swings its civilization's satellite onto a new
    // orbit.
    assert!(launches
        .contains("return launch.mission === \"laser\" ? skyLaserOrbiter(player.id, launch.station) : player;"));
    assert!(app.contains(
        "skySatellitePlan(launch, orbiter, index, pad, camera, radius, centerX, centerY);"
    ));
    assert!(app.contains(
        "if (route.kind === \"orbit\") return skySatelliteRoute(launch, orbiter, index, view, radius, centerX, centerY);"
    ));
    assert!(app.contains("anim.skySettledOrbits.set(orbiter.id, {inclination, node:best.node,"));
    // And it stays up on both maps, held back while its own rocket flies.
    assert!(app
        .contains("drawSkyLaserStations(crew, view, radius, centerX, centerY, size, shown, now);"));
    assert!(app.contains("drawFlatLaserStations(crew, shown, pixel, lift, halfW, halfH, now);"));
    assert!(app.contains(
        "const route = launch.mission === \"satellite\" || launch.mission === \"laser\""
    ));
    assert!(launches.contains("const deployed = skyLaserDeployed(player.id, station, now);"));
}

/// A launch is a flight through the world rather than a line drawn on the
/// picture: it leaves the real Spaceport, goes east the way the planet turns,
/// and is hidden by the planet for as long as the planet is in the way. A
/// camera that can see none of that flight is shown none of it.
#[cfg(any())]
fn launches_climb_from_their_spaceports_and_come_round_the_planet() {
    let app = include_str!("../../web/assets/app.js");

    // From the pad, and east.
    assert!(
        app.contains("const cell = launch.originPos && PLANET?.cells.get(key(launch.originPos));")
    );
    assert!(app.contains("across > 1e-6 ? [-pad[1] / across, pad[0] / across, 0] : [1, 0, 0]"));
    assert!(app.contains("const arc = skyPitchArc(1.46, 1.02 - order * .13);"));

    // A turning world is planned for, and the route is in its frame.
    assert!(app.contains("camera.longitude - 2 * Math.PI * ms / worldSpinPeriodMs"));

    // A satellite's orbit is swung round to pass over the pad it went up from.
    assert!(app.contains(
        "Math.atan2(pad[1], pad[0]) -\n      Math.atan2(Math.sin(from) * Math.cos(inclination), Math.cos(from));"
    ));

    // The planet hides what is behind it, cutting a rocket at the limb.
    assert!(
        app.contains("point.z < 0 &&\n    Math.hypot(point.x - limb.x, point.y - limb.y) < limb.r")
    );
    assert!(app.contains("if (limb && at.z < 0) {"));

    // A film opens where the rocket comes into sight, and a chart still shows
    // them. A launch nowhere in the picture is not drawn: flown across it from
    // the edge of the frame instead, it was a rocket from no Spaceport at all,
    // and a satellite's craft then appeared somewhere its rocket never went.
    assert!(app.contains("const law = skyThrustLaw(from, from > 0 ? SKY_ROLLING_START : 0);"));
    assert!(app.contains("launch.route = {kind:\"unseen\"};"));
    assert!(app.contains("return shape ? {kind:\"ascent\", shape} : {kind:\"unseen\"};"));
    assert!(app.contains("if (route.kind === \"unseen\") return null;"));
    assert!(!app.contains("function skyLaunchCrossing("));
    assert!(!app.contains("launch.passing"));
    assert!(app.contains("if (camera.chart) drawChartLaunches(camera, radius, centerX, centerY);"));
}

/// What makes a launch look wrong is motion that does not add up: a rocket that
/// hooks back across the planet, stalls in mid-air, jumps, or blinks out. Each
/// of those came from a specific shape of code, and these pin the shape that
/// replaced it. A launch has one curve and one clock, settled once.
#[cfg(any())]
fn a_launch_flies_one_curve_on_one_clock() {
    let app = include_str!("../../web/assets/app.js");

    let painter = app
        .split_once("function drawLaunchFlight(")
        .unwrap()
        .1
        .split_once("// A body nobody could name is just a light.")
        .unwrap()
        .0;
    // One clock, read through one smooth law. The piecewise schedules that made
    // a far-side rocket sprint, stall and resume are gone.
    assert!(painter.contains("const progress = film.law(clock);"));
    assert!(!app.contains("function skyLaunchProgress("));
    assert!(!app.contains("launch.haste"));
    assert!(!app.contains("launch.emerges"));

    // A rocket leaving the picture is still gathering speed when it goes.
    assert!(app.contains(
        "return from + (1 - from) * (rolling * t + (1 - rolling) * Math.pow(t, SKY_THRUST_POWER));"
    ));

    // One arc, which an orthographic camera can only turn into another arc.
    assert!(app.contains("function skyPitchArc(pitchFrom, pitchTo) {"));
    assert!(app.contains("const pitch = pitchFrom + turn * progress;"));
    assert!(app.contains("pad[axis] * (1 + reach * up) + heading[axis] * reach * along),"));
    assert!(
        !app.contains("x:climb.x + (end.x - climb.x) * bent"),
        "blending a world climb toward a point on the screen is what drew the hooks"
    );

    // Planned on the first frame and only read after that.
    let flight = app
        .split_once("function skyGlobeFlight(")
        .unwrap()
        .1
        .split_once("function drawSkyLaunches(")
        .unwrap()
        .0;
    assert!(flight.contains("if (!launch.route) {"));
    assert_eq!(flight.matches("skyPlanMission(").count(), 1);

    // Never stops in the frame: what is left at the end of its film goes out.
    assert!(painter.contains(": 1 - skySmooth((clock - .9) / .1);"));

    // Going by is for a camera parked at another world. With home in the
    // picture nothing crosses it.
    assert!(flight.contains("if (skyHomeInPicture(radius, centerX, centerY, stage)) return null;"));

    // A satellite is a gravity turn that cannot overrun its orbit and brake.
    assert!(app.contains("const steep = Math.log(orbit.ring) /"));
    assert!(app.contains("for (let share = .5; share <= 2 / 3 + 1e-6; share += 1 / 24) {"));

    // A nose pointed at the camera has no steady direction: it turns, it
    // does not flip.
    assert!(painter.contains("launch.nose += Math.max(-most, Math.min(most, turn));"));
}

#[cfg(any())]
fn the_spectator_feed_trades_per_item_research_for_era_firsts() {
    let mut game = Game::new(2, 18, 12, 7, 25, 0);
    game.note(0, "Science", "researched pottery", None);
    game.note(0, "Culture", "adopted code of laws", None);
    game.note(0, "War", "declared war on somebody", None);

    let categories = |observed: &Value| -> Vec<String> {
        observed["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["category"].as_str().unwrap().to_string())
            .collect()
    };

    let spectator = categories(&observation_spectator(&game, 0));
    assert!(!spectator.iter().any(|category| category == "Science"));
    assert!(!spectator.iter().any(|category| category == "Culture"));
    assert!(spectator.iter().any(|category| category == "War"));

    let personal = categories(&observation(&game, 0));
    assert!(personal.iter().any(|category| category == "Science"));
    assert!(personal.iter().any(|category| category == "Culture"));
}

/// Every entry says whose it is.
///
/// The omniscient feed holds every seat's news, so "the civilization being
/// observed" is no answer to whose an entry is. Without this the
/// browser's event log can show an entry it cannot attribute, and its civ
/// filter hides an entry that plainly names the civilization in its text.
#[cfg(any())]
fn an_event_on_the_wire_names_the_civilization_it_belongs_to() {
    let mut game = Game::new(3, 18, 12, 7, 25, 0);
    game.note(1, "War", "declared war on somebody", None);
    for observed in [observation(&game, 1), observation_spectator(&game, 1)] {
        let events = observed["events"].as_array().unwrap();
        let mine = events
            .iter()
            .find(|event| event["category"] == "War")
            .expect("the war note");
        assert_eq!(mine["player"], 1);
    }
}

/// A Eureka pays part of a technology before it is studied. The page counts the
/// turns left from this, and used to count them from the whole price.
#[cfg(any())]
fn a_boost_waiting_on_a_study_is_told_to_its_owner() {
    let mut game = Game::new(2, 18, 12, 7, 25, 0);
    let (sailing, laws) = (Name::new("sailing"), Name::new("craftsmanship"));
    game.players[0].boosted_techs.insert(sailing);
    game.players[0].banked_eurekas.insert(sailing, 20.0);
    game.players[0].banked_inspirations.insert(laws, 7.5);
    let told = |game: &Game| observation(game, 0)["me"]["banked_study"].clone();
    assert_eq!(
        told(&game),
        json!({"techs": {"sailing": 20.0}, "civics": {"craftsmanship": 7.5}})
    );
    // Under study its progress says it, and a known one owes nothing.
    game.players[0].research = Some("sailing".into());
    game.players[0].civics.insert(laws);
    assert_eq!(told(&game), json!({"techs": {}, "civics": {}}));
}

/// Watching the whole world is told of every civilization, whoever is to move
/// when the picture is drawn, and of a war once though both sides note it. The
/// feed used to be the seat to move's alone, which at a turn's end is always
/// the same one.
#[cfg(any())]
fn the_whole_worlds_feed_is_every_civilizations_news() {
    let mut game = Game::new(3, 18, 12, 7, 25, 0);
    let names: Vec<String> = (0..3).map(|seat| game.players[seat].civ.clone()).collect();
    for seat in 0..3 {
        game.note(seat, "Cities", format!("completed wonder {seat}"), None);
    }
    let war = format!("{} declared war on {}", names[0], names[1]);
    game.note(0, "War", war.clone(), None);
    game.note(1, "War", war.clone(), None);

    let told = |observed: &Value| -> Vec<String> {
        observed["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["text"].as_str().unwrap().to_string())
            .collect()
    };
    let everything = vec![
        format!("{} completed wonder 0", names[0]),
        format!("{} completed wonder 1", names[1]),
        format!("{} completed wonder 2", names[2]),
        war.clone(),
    ];
    for to_move in 0..3 {
        assert_eq!(told(&observation_spectator(&game, to_move)), everything);
    }
    assert_eq!(told(&observation(&game, 1)), [everything[1].clone(), war]);
}

/// A city-state's row has the seat's Envoys as they count, and the most any
/// rival has: the number to beat, or how close the next one is. A running
/// Trade Route says what it pays, as its offer did.
#[cfg(any())]
fn a_seat_reads_the_envoys_to_beat_and_what_its_routes_pay() {
    let mut game = Game::new_full(3, 22, 16, 81_005, 120, 1, false);
    let mut founded = Vec::new();
    for pid in [0, 1] {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        founded.push(game.found_city_for(pid, game.units[&settler].pos, None));
        game.remove_unit(settler);
    }
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    // Meeting a city-state first brings an Envoy, so the counts come after.
    for other in [1, minor] {
        game.record_contact(0, other);
    }
    for (pid, envoys) in [(0, 4), (1, 7), (2, 5)] {
        game.players[pid].envoys = vec![(minor, envoys)];
    }
    game.routes.push(crate::game::TradeRoute {
        origin: founded[0],
        dest: founded[1],
        owner: 0,
        ends: game.turn + 30,
    });
    let read = |game: &Game, pid: usize| {
        let seen = observation_spectator(game, pid);
        let row = &seen["players"][minor];
        json!([row["suzerain"], row["my_envoys"], row["rival_envoys"]])
    };
    assert_eq!(read(&game, 0), json!([1, 4, 7]));
    assert_eq!(read(&game, 1), json!([1, 7, 5]));
    let seen = observation(&game, 0);
    assert!(
        seen["players"][1]["rival_envoys"].is_null(),
        "a civilization takes no Envoys"
    );
    let pays = tenths(&game.quoted_route_yields(0, founded[0], founded[1]));
    assert!(pays.gold > 0.0, "a route abroad pays Gold");
    assert_eq!(seen["me"]["routes"][0]["yields"], json!(pays));
    // A city that is gone pays nothing, and stops nothing.
    game.routes[0].dest = u32::MAX;
    assert!(observation(&game, 0)["me"]["routes"][0]["yields"].is_null());
}

/// The browser draws movement tails straight off this field, so the wire
/// shape is pinned here: the spectator reads every walked route whole,
/// while a seated view keeps its own routes and sees everyone else's only
/// where its fog currently lifts — an enemy walk that dips out of sight
/// arrives as the visible stretch alone, and a single glimpsed tile is no
/// route at all.
#[cfg(any())]
fn move_trails_reach_the_spectator_whole_and_a_seat_through_its_fog() {
    let mut game = Game::new(2, 18, 12, 40_223, 25, 0);
    let vis = game.player_visibility(0);
    let home = *vis.iter().next().expect("a starting seat sees something");
    let seen = *game
        .nbrs(home)
        .iter()
        .find(|position| vis.contains(*position))
        .expect("a visible tile has a visible neighbor");
    let mut dark = game
        .map
        .tiles
        .keys()
        .filter(|position| !vis.contains(*position))
        .copied();
    let dark_a = dark.next().expect("fog exists on a fresh map");
    let dark_b = dark.next().expect("fog is wider than one tile");
    game.chronicle.unit_move_trails_mut().push(UnitMoveTrail {
        unit: 701,
        owner: 1,
        turn: game.turn,
        path: vec![dark_a, dark_b, home, seen],
    });
    game.chronicle.unit_move_trails_mut().push(UnitMoveTrail {
        unit: 702,
        owner: 1,
        turn: game.turn,
        path: vec![dark_a, home, dark_b],
    });
    game.chronicle.unit_move_trails_mut().push(UnitMoveTrail {
        unit: 703,
        owner: 0,
        turn: game.turn,
        path: vec![dark_a, dark_b],
    });

    let spectated = observation_spectator(&game, 0);
    let whole = spectated["unit_move_trails"].as_array().unwrap();
    assert_eq!(whole.len(), 3, "the spectator reads every route whole");
    assert_eq!(whole[0]["unit"], 701);
    assert_eq!(whole[0]["owner"], 1);
    assert_eq!(whole[0]["turn"], serde_json::json!(game.turn));
    assert_eq!(
        whole[0]["path"],
        serde_json::json!([
            [dark_a.0, dark_a.1],
            [dark_b.0, dark_b.1],
            [home.0, home.1],
            [seen.0, seen.1]
        ])
    );

    let watched = observation_player_view(&game, 0);
    let fogged = watched["unit_move_trails"].as_array().unwrap();
    assert_eq!(
        fogged.len(),
        2,
        "one clipped enemy stretch, one whole own route; the glimpsed \
             single tile is no route"
    );
    assert_eq!(fogged[0]["unit"], 701);
    assert_eq!(
        fogged[0]["path"],
        serde_json::json!([[home.0, home.1], [seen.0, seen.1]]),
        "an enemy walk survives only where the fog lifts"
    );
    assert_eq!(fogged[1]["unit"], 703);
    assert_eq!(
        fogged[1]["path"],
        serde_json::json!([[dark_a.0, dark_a.1], [dark_b.0, dark_b.1]]),
        "a seat remembers its own walking wherever it went"
    );
}

/// The browser draws its blast, writes its log entry and marks its war card
/// from these three fields and nothing else. A detonation the client cannot
/// see is the same as one that did not happen, so the wire shape is pinned
/// here rather than left to a screenshot.
#[cfg(any())]
fn a_detonation_reaches_the_wire_whole() {
    let mut game = Game::new_full(2, 24, 16, 91_806, 200, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        capitals.push(game.found_city_for(pid, game.units[&settler].pos, None));
        game.remove_unit(settler);
    }
    let target = game.cities[&capitals[1]].pos;
    let city_name = game.cities[&capitals[1]].name.clone();
    game.at_war.insert((0, 1));
    // Whether two randomly placed capitals sit inside 12 tiles or 15 is a
    // property of the seed, so the device is chosen to reach rather than the
    // fixture bent to suit one.
    let spec = game.rules.wmds["thermonuclear_device"].clone();
    let distance = game.wdist(game.cities[&capitals[0]].pos, target);
    assert!(
        distance <= spec.icbm_strike_range,
        "fixture capitals must sit within ICBM range ({distance})"
    );
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    for position in game.wdisk(target, spec.blast_radius) {
        game.players[0].explored.insert(position);
    }
    game.install_test_silo(capitals[0]);
    game.apply(
        0,
        &crate::game::Action::WmdStrike {
            city: capitals[0],
            target,
            thermonuclear: true,
        },
    )
    .expect("the fixture capitals are inside ICBM range");

    let observed = observation_spectator(&game, 0);

    // 1. The strike ledger, which is what the animation reads.
    let strikes = observed["nuclear_strikes"].as_array().unwrap();
    assert_eq!(strikes.len(), 1);
    let strike = &strikes[0];
    assert!(strike["id"].as_u64().is_some(), "a blast needs an identity");
    assert_eq!(strike["attacker"], serde_json::json!(0));
    assert_eq!(strike["turn"], serde_json::json!(game.turn));
    assert_eq!(
        strike["target"],
        serde_json::json!([target.0, target.1]),
        "ground zero cannot be inferred from a halved city"
    );
    assert_eq!(strike["thermonuclear"], serde_json::json!(true));
    assert_eq!(strike["platform"], serde_json::json!("missile_silo"));
    assert_eq!(strike["blast_radius"], serde_json::json!(spec.blast_radius));
    assert_eq!(strike["cities"], serde_json::json!([city_name]));
    assert_eq!(strike["victims"], serde_json::json!([1]));
    assert!(strike["fallout_until"].as_u64().unwrap() > game.turn as u64);

    // 2. The notification, flagged so the log pins it.
    let detonation = observed["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["category"] == "Nuclear")
        .expect("the log hears about it");
    assert_eq!(detonation["important"], serde_json::json!(true));
    assert!(detonation["text"]
        .as_str()
        .unwrap()
        .contains("thermonuclear device"));
    assert_eq!(
        detonation["pos"],
        serde_json::json!([target.0, target.1]),
        "the entry points at the crater"
    );

    // 3. The war moment, so the card can badge the war as nuclear.
    let moment = observed["wars"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|war| war["highlights"].as_array().unwrap())
        .find(|moment| moment["kind"] == "nuclear_strike")
        .expect("the war ledger names the detonation");
    assert_eq!(moment["actor"], serde_json::json!(0));
    assert_eq!(moment["subject"], serde_json::json!(1));
    assert_eq!(moment["city"], serde_json::json!(city_name));

    // The victim's own view carries the same detonation, marked the same way.
    let victim = observation(&game, 1);
    let told = victim["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["category"] == "Nuclear")
        .expect("the civilization it landed on is told");
    assert_eq!(told["important"], serde_json::json!(true));
}

#[cfg(any())]
fn observation_exposes_compact_hud_and_victory_race_metrics() {
    let mut game = Game::new_full(2, 20, 14, 81_004, 120, 1, false);
    let capital_position = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|unit| {
            let unit = &game.units[&unit];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .unwrap();
    game.found_city_for(0, capital_position, None);
    let city_id = game.player_city_ids(0)[0];
    game.cities.get_mut(&city_id).unwrap().pop = 7;
    let observed = observation_spectator(&game, 0);
    assert_eq!(observed["max_turns"], serde_json::json!(120));
    // The setup panel adopts the running game's handicap, so the
    // observation has to carry it.
    assert_eq!(
        observed["difficulty"],
        serde_json::json!(game.difficulty),
        "the observation reports the difficulty the game is played on"
    );

    let player = observed["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|player| player["id"] == serde_json::json!(0))
        .unwrap();
    assert_eq!(
        player["cities"],
        serde_json::json!(game.player_city_ids(0).len()),
    );
    assert_eq!(
        player["population"],
        serde_json::json!(7),
        "the player HUD payload reports the empire's total population"
    );
    assert!(player["suzerain_count"].is_number());
    assert!(player["wonder_count"].is_number());

    let free_cities = observed["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|player| player["is_free_city"] == serde_json::json!(true))
        .unwrap();
    assert_eq!(free_cities["alive"], serde_json::json!(false));

    let source_city = &game.cities[&city_id];
    let city = observed["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|city| city["id"] == serde_json::json!(city_id))
        .unwrap();
    assert_eq!(
        city["amenities"],
        serde_json::json!(game.city_amenities(source_city))
    );
    assert_eq!(
        city["amenities_required"],
        serde_json::json!(Game::city_amenities_required(source_city))
    );
    assert_eq!(
        city["amenity_surplus"],
        serde_json::json!(game.city_amenity_surplus(source_city))
    );
    assert_eq!(
        city["happiness"],
        serde_json::json!(game.city_happiness(source_city))
    );
    assert!(city["loyalty_per_turn"].is_number());
    assert!(city["loyalty_state"].is_string());
    assert_eq!(city["free_city"], serde_json::json!(false));

    let victories = player["victories"].as_object().unwrap();
    for victory in [
        "science",
        "culture",
        "religious",
        "diplomatic",
        "domination",
        "score",
    ] {
        assert!(victories[victory]["progress"].is_number(), "{victory}");
    }
}

#[cfg(any())]
fn observation_marks_every_civilization_that_founded_a_religion() {
    let mut game = Game::new_full(3, 22, 16, 81_005, 120, 0, false);
    for pid in 0..3 {
        let settler_position = game
            .player_unit_ids(pid)
            .into_iter()
            .find_map(|unit| {
                let unit = &game.units[&unit];
                (unit.kind == "settler").then_some(unit.pos)
            })
            .unwrap();
        game.found_city_for(pid, settler_position, None);
    }

    game.players[0].religion = Some("Living Faith".to_string());
    game.players[1].religion = Some("Unseen Faith".to_string());
    let living_city = game.player_city_ids(0)[0];
    let city = game.cities.get_mut(&living_city).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.insert("Living Faith".to_string(), 100.0);

    let observed = observation_spectator(&game, 0);
    let marker = |pid| {
        observed["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|player| player["id"] == json!(pid))
            .unwrap()["founded_religion_exists"]
            .clone()
    };
    assert_eq!(marker(0), json!(true), "a followed founded faith is marked");
    assert_eq!(
        marker(1),
        json!(true),
        "a founder is marked though no city the board can see follows its faith"
    );
    assert_eq!(
        marker(2),
        json!(false),
        "a civilization that never founded is not marked"
    );
}

/// The victory ribbon carries the researched technology and civic counts
/// behind the science and culture races. Domination counts every original
/// capital in the world, a civilization's own included, which is how
/// `check_domination` reads the board.
#[cfg(any())]
fn victory_metrics_carry_researched_trees_and_every_capital() {
    let players = 6;
    let game = Game::new_full(players, 26, 18, 81_005, 120, 1, false);
    let observed = observation_spectator(&game, 0);
    let victories = observed["players"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|player| player["victories"].is_object())
        .map(|player| player["victories"].clone())
        .collect::<Vec<_>>();
    assert_eq!(victories.len(), players);

    for victory in &victories {
        assert_eq!(victory["domination"]["capitals"], serde_json::json!(1));
        assert_eq!(victory["domination"]["target"], serde_json::json!(players));
        assert_eq!(
            victory["science"]["tech_total"],
            serde_json::json!(game.rules.techs.len()),
        );
        assert!(victory["science"]["techs"].is_number());
        assert_eq!(
            victory["culture"]["civic_total"],
            serde_json::json!(game.rules.civics.len()),
        );
        assert!(victory["culture"]["civics"].is_number());
        assert!(victory["culture"]["domestic"].is_number());
        assert!(victory["culture"]["leading_domestic"].is_number());
    }
}

/// The Domination meter is a civilization's cities out of every city on the
/// map. The spectator counts all of them. A seat counts the empires it has
/// met and says how many it has not, and where a host reports an empire's size that figure stands in for
/// the cities the seat's own board cannot see.
#[cfg(any())]
fn domination_metric_counts_cities_against_every_city_on_the_map() {
    let mut game = Game::new_full(3, 22, 16, 81_005, 120, 1, false);
    // Seat 0 holds two cities, seat 1 one and seat 2 none: its settler's
    // ground is where seat 0's second city stands.
    for (founder, ground) in [(0, 0), (1, 1), (0, 2)] {
        let settler_position = game
            .player_unit_ids(ground)
            .into_iter()
            .find_map(|unit| {
                let unit = &game.units[&unit];
                (unit.kind == "settler").then_some(unit.pos)
            })
            .unwrap();
        game.found_city_for(founder, settler_position, None);
    }
    for pid in 0..3 {
        game.players[pid].met.clear();
    }
    let domination =
        |observed: &Value, pid: usize| observed["players"][pid]["victories"]["domination"].clone();
    let religious =
        |observed: &Value, pid: usize| observed["players"][pid]["victories"]["religious"].clone();

    let on_the_map = game.cities.len();
    assert!(on_the_map >= 3);
    let everything = observation_spectator(&game, 0);
    for (pid, held) in [(0, 2), (1, 1), (2, 0)] {
        assert_eq!(domination(&everything, pid)["cities"], json!(held));
        assert_eq!(
            domination(&everything, pid)["city_total"],
            json!(on_the_map)
        );
        assert_eq!(domination(&everything, pid)["unmet"], json!(0));
        assert_eq!(domination(&everything, pid)["target"], json!(3));
        assert_eq!(religious(&everything, pid)["city_total"], json!(on_the_map));
    }

    let alone = observation(&game, 0);
    assert_eq!(domination(&alone, 0)["cities"], json!(2));
    assert_eq!(
        domination(&alone, 0)["city_total"],
        json!(2),
        "an empire the seat has not met is on no ledger"
    );
    // The two other civilizations and the city-state.
    let others = game
        .players
        .iter()
        .filter(|player| player.id != 0 && (player.is_major() || player.is_city_state()));
    let others = others.count();
    assert!(others >= 2);
    assert_eq!(domination(&alone, 0)["unmet"], json!(others));
    assert_eq!(
        religious(&alone, 0)["city_total"],
        Value::Null,
        "a partial city total cannot be paired with the global religion count"
    );

    game.players[0].met.insert(1);
    let met = observation(&game, 0);
    assert_eq!(domination(&met, 1)["cities"], json!(1));
    assert_eq!(domination(&met, 0)["city_total"], json!(3));
    assert_eq!(domination(&met, 0)["unmet"], json!(others - 1));

    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats).insert(
        1,
        crate::game::ObservedPublicEmpireStats {
            city_count: Some(4),
            ..Default::default()
        },
    );
    let reported = observation(&game, 0);
    assert_eq!(domination(&reported, 1)["cities"], json!(4));
    assert_eq!(
        domination(&reported, 0)["city_total"],
        json!(6),
        "the host's count of a rival's cities, not the one the board holds"
    );
    let all_met = game.players.iter().map(|player| player.id).collect();
    game.players[0].met = all_met;
    let reported = observation(&game, 0);
    assert_eq!(
        religious(&reported, 0)["city_total"],
        json!(on_the_map + 3),
        "the world denominator includes the host's additional cities"
    );
    assert_eq!(domination(&reported, 0)["unmet"], json!(0));
}

/// The score race ends on the turn limit rather than at a threshold, so
/// its meter is the clock: the leader is exactly as far along as the game
/// is, and every rival is that same distance cut by their share of the
/// leader's score.
#[cfg(any())]
fn score_meter_is_the_turn_clock_scaled_by_the_share_of_the_leader() {
    let mut game = Game::new_full(4, 26, 18, 81_006, 100, 1, false);
    // Give the meter an explicit leader instead of relying on generated
    // starts to have founded and scored before this observation-only test.
    std::sync::Arc::make_mut(&mut game.observed_score).insert(0, 100);
    game.turn = 25;
    let leading = game
        .players
        .iter()
        .filter(|player| player.is_major())
        .map(|player| game.team_score_rank_key(player.id).0)
        .max()
        .unwrap();
    assert!(leading > 0);

    let observed = observation_spectator(&game, 0);
    let mut saw_leader = false;
    for player in observed["players"].as_array().unwrap() {
        let Some(score) = player["victories"]["score"].as_object() else {
            continue;
        };
        let points = score["points"].as_i64().unwrap();
        let expected = round1(100.0 * 0.25 * points as f64 / leading as f64);
        assert_eq!(score["progress"], serde_json::json!(expected));
        if points == leading {
            saw_leader = true;
            // A quarter of the turns played puts the leader a quarter up.
            assert_eq!(score["progress"], serde_json::json!(25.0));
        }
    }
    assert!(saw_leader);

    // The last playable turn fills the leader's meter: the score victory
    // is awarded once the turn passes the limit.
    game.turn = game.max_turns;
    let observed = observation_spectator(&game, 0);
    let best = observed["players"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|player| player["victories"]["score"]["progress"].as_f64())
        .fold(0.0_f64, f64::max);
    assert_eq!(best, 100.0);
}

/// Nobody in an Ancient world knows what Iron is. The omniscient
/// spectator watches that world rather than a survey of it, so the
/// deposit reaches the wire only once the first civilization has the
/// technology to recognise it — and a seat that has not researched it
/// still sees bare ground.
#[cfg(any())]
fn a_strategic_deposit_reaches_the_spectator_when_the_first_civ_discovers_it() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let deposit = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|unit| {
            let unit = &game.units[&unit];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .expect("the player starts with a settler");
    game.map.tiles.get_mut(&deposit).unwrap().resource = Some(crate::name!("iron"));
    for player in game.players.iter_mut() {
        player.techs.remove(&Name::new("bronze_working"));
    }

    let spectated =
        |game: &Game| observed_tile(&observation_spectator(game, 0), deposit)["resource"].clone();
    assert!(
        spectated(&game).is_null(),
        "no civilization has Bronze Working, so the Iron is on nobody's map"
    );

    let city_state = game
        .players
        .iter()
        .position(|player| player.is_minor)
        .expect("the world has a city-state");
    game.players[city_state]
        .techs
        .insert(crate::name!("bronze_working"));
    assert!(
        spectated(&game).is_null(),
        "a city-state is not one of the civilizations the spectator follows"
    );

    game.players[1].techs.insert(crate::name!("bronze_working"));
    assert_eq!(
        spectated(&game),
        json!("iron"),
        "one civilization's discovery puts the deposit on the world map"
    );

    // The seat itself is unmoved by a rival's research: its own view is
    // still gated on its own technology.
    assert!(
        observed_tile(&observation(&game, 0), deposit)["resource"].is_null(),
        "seat 0 has not researched Bronze Working and must still see bare ground"
    );
    game.players[0].techs.insert(crate::name!("bronze_working"));
    assert_eq!(
        observed_tile(&observation(&game, 0), deposit)["resource"],
        json!("iron")
    );
}

/// A viewer is told the turn the result is dated on, which for the score
/// tiebreak is the turn limit rather than the wrap the count was taken on.
#[cfg(any())]
fn a_finished_game_reports_the_turn_its_result_is_dated_on() {
    let mut game = Game::new_full(2, 20, 14, 19_068, 250, 0, false);
    assert!(
        observation_spectator(&game, 0)["victory_turn"].is_null(),
        "a live world has no result to date"
    );
    game.turn = 251;
    game.winner = Some(0);
    game.victory_type = Some("score".to_string());
    let finished = observation_spectator(&game, 0);
    assert_eq!(
        finished["turn"],
        json!(251),
        "the engine keeps the wrap it took the count on"
    );
    assert_eq!(
        finished["victory_turn"],
        json!(250),
        "a 250-turn game is won on turn 250"
    );
}

#[cfg(any())]
fn a_tactics_draw_is_published_as_finished_without_a_winner() {
    let mut game = Game::new_with(crate::game::GameOptions {
        map_script: crate::setup::MapScript::Battlefield,
        tactics: crate::setup::TacticsRules {
            turn_limit: 50,
            ..crate::setup::TacticsRules::default()
        },
        ..crate::game::GameOptions::new(2, 10, 10, 19_071, 50, 0)
    });
    game.turn = 51;
    game.victory_type = Some(crate::game::DRAW_RESULT.to_string());

    let result = observation_spectator(&game, 0);
    assert_eq!(result["finished"], json!(true));
    assert_eq!(result["draw"], json!(true));
    assert!(result["winner"].is_null());
    assert_eq!(result["winners"], json!([]));
    assert_eq!(result["victory_type"], json!(crate::game::DRAW_RESULT));
    assert_eq!(result["victory_label"], json!(crate::game::DRAW_RESULT));
    assert_eq!(result["victory_turn"], json!(50));
}

/// The page works out how many turns its research has left from the seat's own
/// `yields`, which left out what an arena pays each side: a battle's research
/// never had a turn to finish on.
#[cfg(any())]
fn an_arena_seat_reads_the_same_yields_as_the_standings_show_of_it() {
    let game = Game::new_with(crate::game::GameOptions {
        map_script: crate::setup::MapScript::Battlefield,
        tactics: crate::setup::TacticsRules {
            turns_per_tech: 5,
            ..crate::setup::TacticsRules::default()
        },
        ..crate::game::GameOptions::new(2, 10, 10, 19_071, 50, 0)
    });
    let granted = game.arena_side_yields(0);
    assert!(granted.science > 0.0, "the arena pays for research");

    let view = observation(&game, 0);
    assert_eq!(view["me"]["yields"], view["players"][0]["yields"]);
    assert_eq!(
        view["me"]["yields"]["science"],
        json!(round1(granted.science))
    );
}

/// A fighter on patrol is over the tile it patrols: a rival sees it there, and
/// not by looking at its base.
#[cfg(any())]
fn a_rivals_fighter_is_seen_where_it_patrols() {
    let mut game = Game::new_full(2, 24, 16, 19_072, 100, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let (base, patrolled) = ((4, 8), (16, 8));
    let fighter = game.spawn_unit("biplane", 1, base);
    game.units.get_mut(&fighter).unwrap().air_patrol_pos = Some(patrolled);
    let sees_it_from = |watch: Pos| {
        let mut game = game.clone();
        game.spawn_unit("warrior", 0, watch);
        let view = observation(&game, 0);
        let mut units = view["units"].as_array().unwrap().iter();
        units.any(|unit| unit["id"] == json!(fighter))
    };
    assert!(sees_it_from((17, 8)), "beside the tile it patrols");
    assert!(!sees_it_from((3, 8)), "beside its base");
}

/// The Mercy Rule's notation is composed once, in the engine, so the
/// finish screen, the play-on plate and anything else reading `/state`
/// denote the same win the same way.
#[cfg(any())]
fn a_mercy_ending_publishes_its_notation_beside_the_bare_type() {
    let mut game = Game::new_full(2, 20, 14, 19_069, 250, 0, false);
    assert!(
        observation_spectator(&game, 0)["victory_label"].is_null(),
        "a live world has no verdict to write"
    );
    game.winner = Some(0);
    game.victory_type = Some(crate::game::MERCY_VICTORY.to_string());
    game.mercy_lanes = vec!["science".to_string()];
    let finished = observation_spectator(&game, 0);
    assert_eq!(
        finished["victory_type"],
        json!("mercy"),
        "the engine's own answer is unchanged"
    );
    assert_eq!(finished["victory_label"], json!("Mercy Rule - Science"));

    // A world playing on past that result is live again and has no verdict
    // of its own, but the one it borrowed its turns from keeps the
    // notation rather than reverting to the bare word.
    assert!(game.play_on(crate::game::PlayOnMode::UntilNextVictory));
    let extended = observation_spectator(&game, 0);
    assert!(extended["victory_label"].is_null());
    assert_eq!(
        extended["decided"]["victory_type"],
        json!("mercy"),
        "the type a play-on extension suppresses is still the type"
    );
    assert_eq!(
        extended["decided"]["victory_label"],
        json!("Mercy Rule - Science")
    );
}

#[cfg(any())]
fn horses_and_their_yields_appear_on_the_same_frame_for_each_viewer() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let pos = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|id| {
            let unit = &game.units[&id];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .unwrap();
    let husbandry = crate::name!("animal_husbandry");
    for player in game.players.iter_mut() {
        player.techs.remove(&husbandry);
    }
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("plains");
    tile.hills = false;
    tile.feature = None;
    tile.improvement = None;
    tile.resource = Some(crate::name!("horses"));
    let check = |view: Value, revealed: bool| {
        let tile = observed_tile(&view, pos);
        let expected = if revealed { 2.0 } else { 1.0 };
        assert_eq!(tile["resource"], json!(revealed.then_some("horses")));
        assert_eq!(tile["yields"]["food"], json!(expected));
        assert_eq!(tile["yields"]["production"], json!(expected));
    };
    check(observation_spectator(&game, 0), false);
    check(observation(&game, 0), false);
    game.players[1].techs.insert(husbandry);
    {
        let _memo = game.query_memo();
        check(observation_spectator(&game, 0), true);
        check(observation_player_view(&game, 0), false);
        check(observation_spectator(&game, 0), true);
    }
    // A tile that pays nothing must stay at zero, even with a hidden deposit.
    game.map.tiles.get_mut(&pos).unwrap().flooded = true;
    let view = observation(&game, 0);
    assert_eq!(
        observed_tile(&view, pos)["yields"],
        json!(crate::rules::Yields::default())
    );
    game.map.tiles.get_mut(&pos).unwrap().flooded = false;
    game.players[0].techs.insert(husbandry);
    check(observation(&game, 0), true);
}

#[cfg(any())]
fn horse_pasture_breakdown_follows_owner_research_and_pillage() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let capital = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|id| {
            let unit = &game.units[&id];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .unwrap();
    let city = game.found_city_for(0, capital, None);
    let pos = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|&&p| p != capital)
        .unwrap();
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.hills = false;
    tile.resource = Some(crate::name!("horses"));
    tile.improvement = Some(crate::name!("pasture"));
    game.players[0]
        .techs
        .insert(crate::name!("animal_husbandry"));
    let check = |game: &Game, food: f64, production: f64| {
        let view = observation_spectator(game, 1);
        let tile = observed_tile(&view, pos);
        assert_eq!(tile["improvement_yields"]["food"], json!(food));
        assert_eq!(tile["improvement_yields"]["production"], json!(production));
        assert_eq!(tile["yields"]["food"], json!(3.0 + food));
        assert_eq!(tile["yields"]["production"], json!(1.0 + production));
    };
    check(&game, 0.0, 1.0);
    game.players[0].techs.insert(crate::name!("stirrups"));
    check(&game, 1.0, 1.0);
    game.players[0]
        .techs
        .insert(crate::name!("replaceable_parts"));
    game.players[0].techs.insert(crate::name!("robotics"));
    check(&game, 2.0, 2.0);
    game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    check(&game, 0.0, 0.0);
    game.map.tiles.get_mut(&pos).unwrap().pillaged = false;
    check(&game, 2.0, 2.0);
    let remembered = tile_json(
        &game,
        &game.map.tiles[&pos],
        Some(0),
        &revealed_resources(&game, 0, false),
        false,
        &BTreeMap::new(),
        None,
    );
    assert!(remembered.get("improvement_yields").is_none());
    assert!(remembered["yields"].is_null());
}

/// ★★★★★ THE BOARD PUBLISHES THE ENGINE'S OWN TILE YIELDS.
///
/// The client used to derive them from the shipped catalogue — terrain,
/// Hills, feature, resource, improvement — and that sum has no room for the
/// fertility a flood or an eruption leaves on the ground. Volcanic Soil
/// carries no yields of its own in Civilization VI either, so a tile the
/// game pays 3 Food 3 Production was drawn as the bare Grassland underneath
/// it. Publishing `Game::workable_tile_yields` is what makes the two agree
/// by construction.
#[cfg(any())]
fn a_tiles_published_yields_carry_the_fertility_a_disaster_left() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let ground = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|unit| {
            let unit = &game.units[&unit];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .expect("the player starts with a settler");
    {
        let tile = game.map.tiles.get_mut(&ground).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let bare = observed_tile(&observation_spectator(&game, 0), ground)["yields"].clone();
    assert_eq!(bare["food"], json!(2.0), "grassland pays 2 Food: {bare}");
    assert_eq!(bare["production"], json!(0.0));

    // One eruption's Food and one storm's Production, exactly as
    // `Tile::disaster_food` and `Tile::disaster_production` hold them.
    {
        let tile = game.map.tiles.get_mut(&ground).unwrap();
        tile.feature = Some(crate::name!("volcanic_soil"));
        tile.disaster_food = 1.0;
        tile.disaster_production = 3.0;
    }
    let fertile = observed_tile(&observation_spectator(&game, 0), ground)["yields"].clone();
    assert_eq!(
        (fertile["food"].clone(), fertile["production"].clone()),
        (json!(3.0), json!(3.0)),
        "the board has to draw what the game pays: {fertile}"
    );
    // And the raw fertility is still readable beside the total, so the
    // client can name where the extra came from.
    let published = observed_tile(&observation_spectator(&game, 0), ground).clone();
    assert_eq!(published["disaster_yields"]["food"], json!(1.0));
    assert_eq!(published["disaster_yields"]["production"], json!(3.0));
}

/// The mirror's host-to-model correction is part of what a tile pays, so it
/// is part of what the board draws. On a live game this is the only place
/// an eruption's fertility is written down at all: the host stores it on the
/// plot and the tile catalogue has no row for it.
#[cfg(any())]
fn a_tiles_published_yields_carry_the_hosts_own_correction() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let ground = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|unit| {
            let unit = &game.units[&unit];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .expect("the player starts with a settler");
    {
        let tile = game.map.tiles.get_mut(&ground).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    std::sync::Arc::make_mut(&mut game.observed_tile_yield_adjustments).insert(
        ground,
        crate::rules::Yields {
            food: 1.0,
            production: 3.0,
            ..crate::rules::Yields::default()
        },
    );
    let published = observed_tile(&observation_spectator(&game, 0), ground)["yields"].clone();
    assert_eq!(
        (published["food"].clone(), published["production"].clone()),
        (json!(3.0), json!(3.0)),
        "host 3/3 against a modelled 2/0: {published}"
    );
}

/// The host-import fields are `Arc`-shared so a search branch bumps a
/// refcount instead of deep-copying 44 trees, and sharing must be
/// invisible from outside the board. `Game` serializes through `GameSer`,
/// which still holds the plain collections, so a save and the `/state`
/// endpoint carry exactly the JSON they carried before: the ones the save
/// format names come back verbatim, and the refusal sets it deliberately
/// omits still come back empty and are rebuilt from the run's event log.
#[cfg(any())]
fn arc_shared_host_imports_keep_the_save_format_they_had() {
    let mut game = Game::new_full(2, 20, 14, 19_071, 120, 1, false);
    std::sync::Arc::make_mut(&mut game.observed_score).insert(1, 240);
    std::sync::Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(7, 100);
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).insert((3, 4));

    let encoded = serde_json::to_string(&game).unwrap();
    let raw: Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        raw["observed_score"],
        json!({ "1": 240 }),
        "an Arc serializes as the map it holds, not as a wrapper: {}",
        raw["observed_score"]
    );
    assert_eq!(raw["observed_city_max_wall_hp"], json!({ "7": 100 }));
    assert!(
        raw.get("blocked_city_sites").is_none(),
        "host refusals were never in the save format and must stay out of it"
    );

    let restored: Game = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored.observed_score.get(&1), Some(&240));
    assert_eq!(restored.observed_city_max_wall_hp.get(&7), Some(&100));
    assert!(restored.blocked_city_sites.is_empty());
}

#[cfg(any())]
fn a_world_discovery_names_horses_before_their_owner_can_work_the_bonus() {
    let mut game = Game::new_full(2, 20, 14, 19_067, 120, 1, false);
    let center = game
        .player_unit_ids(0)
        .into_iter()
        .find_map(|id| {
            let unit = &game.units[&id];
            (unit.kind == "settler").then_some(unit.pos)
        })
        .unwrap();
    let cid = game.found_city_for(0, center, None);
    let pos = *game.cities[&cid]
        .owned_tiles
        .iter()
        .find(|&&p| p != center)
        .unwrap();
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    *tile = Tile::new(pos);
    tile.terrain = crate::name!("plains");
    tile.resource = Some(crate::name!("horses"));
    tile.owner_city = Some(cid);
    let husbandry = crate::name!("animal_husbandry");
    game.players[0].techs.remove(&husbandry);
    game.players[1].techs.insert(husbandry);

    let view = observation_spectator(&game, 0);
    let world = observed_tile(&view, pos);
    assert_eq!(world["resource"], "horses");
    assert_eq!(world["resource_inactive"], true);
    assert_eq!(world["yields"]["food"], 1.0);
    assert_eq!(world["yields"]["production"], 1.0);
    let view = observation(&game, 0);
    let local = observed_tile(&view, pos);
    assert!(local["resource"].is_null());
    assert!(local.get("resource_inactive").is_none());

    game.players[0].techs.insert(husbandry);
    let view = observation_spectator(&game, 0);
    let world = observed_tile(&view, pos);
    assert_eq!(world["resource"], "horses");
    assert!(world.get("resource_inactive").is_none());
    assert_eq!(world["yields"]["food"], 2.0);
    assert_eq!(world["yields"]["production"], 2.0);
}

fn observed_tile(observation: &Value, position: Pos) -> &Value {
    observation["map"]["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tile| tile["pos"] == json!([position.0, position.1]))
        .expect("tile is in the observation")
}

/// A detonation is a local event. It once bleached the whole frame as well,
/// which in a game watched for hours is a flash grenade every time one is
/// fired. The fireball, rings and fallout are what show a blast.
#[cfg(any())]
fn a_detonation_glows_on_its_fireball_and_leaves_the_frame_alone() {
    let app = include_str!("../../web/assets/app_launches.js");
    let flash = app
        .split_once("function drawNuclearFlash(now) {")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    assert!(flash.contains("cx.fillRect(sx - r, sy - r, r * 2, r * 2);"));
    assert!(
        !flash.contains("cv.width"),
        "a detonation must not paint across the whole canvas"
    );
}

fn world_politics_game() -> Game {
    let mut game = Game::new(4, 40, 24, 12_345, 60, 0);
    let until = game.turn + 30;
    for (first, second) in [(0, 1), (1, 0), (2, 3), (3, 2)] {
        game.players[first].friends_until.insert(second, until);
    }
    let alliance = crate::game::AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 2,
        ends: game.turn + 20,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);
    game.at_war.insert((0, 2));
    game
}

/// `players[]` says how each civilization stands with the seat being watched,
/// so the question this panel answers needs one list of the whole world.
#[cfg(any())]
fn world_politics_names_each_pair_once_under_its_strongest_bond() {
    let game = world_politics_game();
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(
        politics["bonds"],
        json!([
            {"first": 0, "second": 1, "kind": "alliance", "alliance": "research",
             "level": 2, "until": game.turn + 20},
            {"first": 2, "second": 3, "kind": "friendship", "until": game.turn + 30},
        ]),
        "an alliance replaces the friendship under it, and alliances list first"
    );
    assert_eq!(
        politics["wars"],
        json!([{"first": 0, "second": 2, "since": null}])
    );
    assert_eq!(politics["partial"], false);
}

#[cfg(any())]
fn world_politics_drops_a_pact_the_moment_it_lapses() {
    let mut game = world_politics_game();
    game.turn += 30;
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics["bonds"], json!([]));
}

/// A city-state follows its Suzerain, and barbarians and Free Cities fight
/// everybody: rows for them would bury the pairs this list exists to show.
#[cfg(any())]
fn world_politics_is_about_major_civilizations() {
    let mut game = world_politics_game();
    game.players[3].is_minor = true;
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(
        politics["bonds"].as_array().unwrap().len(),
        1,
        "the friendship with a city-state is not listed: {politics}"
    );
}

/// A seat knows the relations of civilizations it has met, and only those.
#[cfg(any())]
fn world_politics_tells_a_seat_only_about_civilizations_it_has_met() {
    let mut game = world_politics_game();
    let nothing = observation(&game, 0)["world_politics"].clone();
    assert_eq!(nothing["bonds"], json!([]));
    assert_eq!(nothing["wars"], json!([]));

    game.players[0].met.insert(1);
    let one_met = observation(&game, 0)["world_politics"].clone();
    assert_eq!(one_met["bonds"].as_array().unwrap().len(), 1);
    assert_eq!(one_met["bonds"][0]["second"], 1);
    assert_eq!(
        one_met["wars"],
        json!([]),
        "the war with an unmet civilization stays out of this list"
    );
}

/// The host never names a pact between two rivals, so a mirrored game has to
/// say its list is partial. Rival wars it does report, with no start turn.
#[cfg(any())]
fn world_politics_on_a_mirrored_seat_marks_what_the_host_withholds() {
    let mut game = world_politics_game();
    std::sync::Arc::make_mut(&mut game.observed_leader_types).insert(1, "LEADER_X".to_string());
    std::sync::Arc::make_mut(&mut game.observed_rival_wars).insert((1, 3));
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics["partial"], true);
    assert_eq!(
        politics["wars"],
        json!([
            {"first": 0, "second": 2, "since": null},
            {"first": 1, "second": 3, "since": null},
        ])
    );
}

fn introduce_everyone(game: &mut Game) {
    let everyone: Vec<usize> = game.players.iter().map(|player| player.id).collect();
    for &player in &everyone {
        game.players[player].met.extend(everyone.iter().copied());
    }
}

fn politics_attitude(politics: &Value, row: usize, column: usize) -> char {
    politics["attitudes"]["rows"][row]
        .as_str()
        .unwrap()
        .chars()
        .nth(column)
        .unwrap()
}

/// A pact belongs to the pair, but an attitude belongs to one leader, so the
/// two cells of a pair can disagree.
#[cfg(any())]
fn world_politics_says_what_each_leader_makes_of_each_other() {
    let mut game = world_politics_game();
    introduce_everyone(&mut game);
    game.players[2].denounced_until.insert(1, game.turn + 5);
    game.players[3].grievances.insert(1, 60.0);
    game.players[1].grievances.insert(3, -60.0);
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics["attitudes"]["civs"], json!([0, 1, 2, 3]));
    assert_eq!(politics_attitude(&politics, 2, 1), 'D');
    assert_ne!(
        politics_attitude(&politics, 1, 2),
        'D',
        "a denouncement is one leader's"
    );
    assert_eq!(politics_attitude(&politics, 3, 1), 'U');
    assert_eq!(politics_attitude(&politics, 1, 3), 'F');
    for (row, column, why) in [
        (0, 0, "a civilization has no view of itself"),
        (0, 1, "the alliance speaks for this pair"),
        (2, 3, "the friendship speaks for this pair"),
        (0, 2, "the war speaks for this pair"),
    ] {
        assert_eq!(politics_attitude(&politics, row, column), '-', "{why}");
    }
}

/// Two leaders who have never met have no view of each other to show, however
/// the ledger happens to read, and the mark goes the moment they do meet.
#[cfg(any())]
fn world_politics_marks_a_pair_that_has_not_met() {
    let mut game = world_politics_game();
    game.players[3].grievances.insert(1, 60.0);
    let strangers = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics_attitude(&strangers, 3, 1), '?');
    assert_eq!(politics_attitude(&strangers, 1, 3), '?');
    assert_eq!(
        politics_attitude(&strangers, 1, 1),
        '-',
        "nobody meets themselves"
    );

    game.players[3].met.insert(1);
    game.players[1].met.insert(3);
    let introduced = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics_attitude(&introduced, 3, 1), 'U');
    assert_ne!(politics_attitude(&introduced, 1, 3), '?');
}

/// The table is built from remembered measures, and must say exactly what the
/// diplomacy screen says when it asks about one pair.
#[cfg(any())]
fn world_politics_attitudes_agree_with_the_diplomacy_screen() {
    let mut game = Game::new(6, 32, 22, 90_003, 80, 0);
    for pid in 0..6 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.found_city_for(pid, pos, None);
    }
    // One civilization ahead of the rest gives the comparing agendas a verdict.
    let spare = game.map.tiles.keys().copied().find(|pos| {
        game.map.tiles[pos].owner_city.is_none()
            && !game.rules.is_water(&game.map.tiles[pos])
            && game
                .cities
                .values()
                .all(|city| game.wdist(*pos, city.pos) > 4)
    });
    game.found_city_for(1, spare.expect("an empty tile"), None);
    let civs: Vec<usize> = (0..6).collect();
    let table = game.relationship_states_among(&civs);
    for &observer in &civs {
        for &subject in &civs {
            assert_eq!(
                table[observer][subject],
                game.relationship_state(observer, subject),
                "{observer} toward {subject}"
            );
        }
    }
}

/// Civilization VI names one state per rival: the one it holds toward us.
#[cfg(any())]
fn world_politics_on_a_mirrored_seat_shows_only_what_the_host_named() {
    let mut game = world_politics_game();
    std::sync::Arc::make_mut(&mut game.observed_leader_types).insert(3, "LEADER_X".to_string());
    game.players[3]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_string());
    game.players[3].grievances.insert(1, 60.0);
    game.at_war.clear();
    game.players[0].met.insert(3);
    game.players[3].met.insert(0);
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics_attitude(&politics, 3, 0), 'U');
    assert_eq!(politics_attitude(&politics, 0, 3), 'U');
    assert_eq!(
        politics_attitude(&politics, 3, 1),
        '-',
        "the local ledger must not stand in for a rival's real view"
    );
    assert_eq!(
        politics_attitude(&politics, 0, 2),
        '?',
        "our own seat's contacts are the host's to name, and this one has not happened"
    );
    assert_eq!(
        politics_attitude(&politics, 1, 2),
        '-',
        "whether two rivals have met is not something the host reports"
    );
}

#[cfg(any())]
fn world_politics_is_silent_on_a_battlefield() {
    let mut game = world_politics_game();
    game.map_script = crate::setup::MapScript::Battlefield;
    let politics = observation_spectator(&game, 0)["world_politics"].clone();
    assert_eq!(politics["bonds"], json!([]));
    assert_eq!(
        politics["wars"],
        json!([]),
        "everyone fights on a battlefield"
    );
    assert_eq!(politics["attitudes"]["rows"], json!([]));
}

/// What a page is sent of its tiles, and the key it comes under.
fn sent_tiles(frame: &mut FrameTileMarks) -> (&'static str, Value) {
    let tiles = frame.take_text().expect("the tiles came as text");
    let document = json!({"map": {tiles.key(): null}});
    let mut out = Vec::new();
    write_document(&mut out, &document, Some(&tiles), &[]).unwrap();
    let mut document: Value = serde_json::from_slice(&out).expect("the text is JSON");
    (tiles.key(), document["map"][tiles.key()].take())
}

/// A frame that marks its tiles builds, for every tile it sends, the very tile
/// the document carries; it builds every tile for a page that holds none, and
/// only the tiles whose mark moved for a page that holds a frame. The rest of
/// the document is unchanged (the barbarian camps included, which are read off
/// the tiles), and only the first observation a frame makes marks its tiles.
#[cfg(any())]
fn a_marked_frame_builds_exactly_the_tiles_it_sends() {
    let seed = crate::rng::fixture_seed("MARKEDFRAME", 77_002);
    let mut game = Game::new(3, 32, 20, seed, 60, 0);
    let mut positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    positions.sort();
    {
        let tile = game.map.tiles.get_mut(&positions[5]).unwrap();
        tile.improvement = Some(crate::name!("barbarian_camp"));
    }
    {
        let tile = game.map.tiles.get_mut(&positions[9]).unwrap();
        tile.storm = Some(crate::name::Name::new("blizzard"));
        tile.disaster_food = 1.5;
        tile.fallout_until = 7;
    }
    let observers: [fn(&Game, usize) -> Value; 2] =
        [observation_spectator, observation_player_view];
    for observe in observers {
        let plain = observe(&game, 0);
        let tiles = plain["map"]["tiles"].as_array().expect("tiles").clone();

        // Holding nothing: every tile is written, in the same bytes the tree
        // would have written, where the document holds nothing. The other lists
        // are read by `a_page_is_sent_all_but_what_no_page_reads`.
        let (mut document, marked) =
            with_whole_map_as_text(None, Vec::new(), false, || observe(&game, 0));
        let mut marked = marked.expect("the observation marked its tiles");
        assert_eq!(marked.marks.len(), tiles.len());
        let marks = marked.marks.clone();
        assert_eq!(document["map"]["tiles"], json!([]));
        let text = marked.take_text().expect("text");
        assert_eq!(text.key(), "tiles");
        document["map"]["tiles"] = Value::Null;
        let mut expected = plain.clone();
        let parts = marked.take_parts();
        for (key, _) in &parts {
            assert_eq!(document[*key], Value::Null, "{key} is not built twice");
        }
        let parts: Vec<_> = parts
            .into_iter()
            .map(|(key, _)| (key, serde_json::to_vec(&plain[key]).unwrap()))
            .collect();
        let mut out = Vec::new();
        write_document(&mut out, &document, Some(&text), &parts).unwrap();
        assert_eq!(out, serde_json::to_vec(&expected).unwrap());
        // A tile that is missing from a frame shows.
        expected["map"]["tiles"][5] = Value::Null;
        assert_ne!(out, serde_json::to_vec(&expected).unwrap());

        // Holding the same marks but two: only those two are built, and
        // nothing about an unchanged tile moves its mark.
        let mut held = marks.clone();
        held[3] ^= 1;
        held[9] ^= 1;
        let (_, marked) =
            with_whole_map_as_text(Some(held), Vec::new(), false, || observe(&game, 0));
        let mut marked = marked.expect("marked");
        assert_eq!(marked.marks, marks);
        let changed = json!([[3, tiles[3]], [9, tiles[9]]]);
        assert_eq!(sent_tiles(&mut marked), ("tiles_changed", changed));

        // Holding a different number of tiles: every tile is sent.
        let (_, marked) =
            with_whole_map_as_text(Some(vec![0; 3]), Vec::new(), false, || observe(&game, 0));
        let mut marked = marked.expect("marked");
        assert_eq!(sent_tiles(&mut marked), ("tiles", Value::Array(tiles)));
    }

    // A tile that changes marks apart.
    let spectate = |game: &Game, held: Option<Vec<u64>>| {
        with_whole_map_as_text(held, Vec::new(), false, || observation_spectator(game, 0))
    };
    let opening = opening_tile_marks(&game, 0);
    let (_, before) = spectate(&game, None);
    assert_eq!(opening, before.as_ref().unwrap().marks);
    game.map.tiles.get_mut(&positions[12]).unwrap().road = 2;
    let (_, from_file) = spectate(&game, Some(opening));
    let (_, from_engine) = spectate(&game, Some(before.as_ref().unwrap().marks.clone()));
    let patch = |frame: Option<FrameTileMarks>| sent_tiles(&mut frame.unwrap());
    let (key, changed) = patch(from_file);
    assert_eq!(key, "tiles_changed");
    assert!(!changed.as_array().unwrap().is_empty());
    assert_eq!((key, changed), patch(from_engine));
    let (_, after) = spectate(&game, None);
    let (before, after) = (before.unwrap().marks, after.unwrap().marks);
    let moved: Vec<usize> = (0..before.len())
        .filter(|at| before[*at] != after[*at])
        .collect();
    assert!(!moved.is_empty(), "a road moves its tile's mark");

    let ((first, second), marked) = with_whole_map_as_text(None, Vec::new(), false, || {
        (
            observation_spectator(&game, 0),
            observation_spectator(&game, 0),
        )
    });
    assert!(marked.is_some());
    assert_eq!(first["map"]["tiles"], json!([]));
    assert_eq!(second, observation_spectator(&game, 0));
}

#[cfg(any())]
fn only_full_spectator_frames_can_derive_both_sight_lists_from_tiles() {
    let seed = crate::rng::fixture_seed("TILESIGHT", 77_003);
    let game = Game::new(3, 32, 20, seed, 60, 0);
    let plain = observation_spectator(&game, 0);
    let ask = |held: Option<Vec<u64>>, observe: fn(&Game, usize) -> Value| {
        with_whole_map_as_text(held, Vec::new(), true, || observe(&game, 0))
    };
    let (compact, marked) = ask(None, observation_spectator);
    let mut marked = marked.unwrap();
    let held = marked.marks.clone();
    let (_, tiles) = sent_tiles(&mut marked);
    let places = tiles
        .as_array()
        .unwrap()
        .iter()
        .map(|tile| tile["pos"].clone());
    let sight = Value::Array(places.collect());
    assert_eq!(
        (&plain["visible"], &plain["turn_visible"]),
        (&sight, &sight)
    );
    let (patch, _) = ask(Some(held), observation_spectator);
    for frame in [compact, patch] {
        assert!(frame.get("visible").is_none() && frame.get("turn_visible").is_none());
        assert_eq!(frame["map"]["sight_from_tiles"], json!(true));
    }

    let observers: [fn(&Game, usize) -> Value; 3] =
        [observation, observation_player_view, observation_revealed];
    for observe in observers {
        let ordinary = observe(&game, 0);
        let (asked, _) = ask(None, observe);
        assert!(asked["map"].get("sight_from_tiles").is_none());
        for list in ["visible", "turn_visible"] {
            assert!(ordinary[list].is_array());
            assert_eq!(asked[list], ordinary[list], "{list}");
        }
    }
}

/// The result screen draws the whole game from `game_stats`: one turn axis and,
/// per major civilization, a series for each figure that lines up with it. A
/// running game sends none of it, and a planning copy of the world records
/// nothing, so the history costs a played turn one row per civilization.
#[cfg(any())]
fn a_finished_game_sends_every_civilization_s_history_on_one_turn_axis() {
    let mut game = Game::new_full(2, 20, 14, 19_068, 250, 0, false);
    for _ in 0..12 {
        game.apply(game.current, &crate::game::Action::EndTurn)
            .unwrap();
    }
    assert!(
        observation_spectator(&game, 0)["game_stats"].is_null(),
        "a running game's frames do not carry the history"
    );
    let rows = game.chronicle.turn_stats.len();
    assert!(
        rows >= 10,
        "every played turn of every major leaves a row, got {rows}"
    );
    let mut planning = game.clone();
    planning.set_planning_role(crate::game::PlanningRole::Rolling);
    planning
        .apply(planning.current, &crate::game::Action::EndTurn)
        .unwrap();
    planning
        .apply(planning.current, &crate::game::Action::EndTurn)
        .unwrap();
    assert_eq!(
        planning.chronicle.turn_stats.len(),
        rows,
        "a planning copy records nothing"
    );
    game.winner = Some(0);
    game.victory_type = Some("score".to_string());
    let stats = observation_spectator(&game, 0)["game_stats"].clone();
    let turns = stats["turns"].as_array().expect("one turn axis");
    assert!(turns.len() >= 5);
    assert!(
        turns
            .windows(2)
            .all(|pair| pair[0].as_u64() < pair[1].as_u64()),
        "ascending turns"
    );
    let players = stats["players"]
        .as_array()
        .expect("a series per civilization");
    let majors = game.players.iter().filter(|p| p.is_major()).count();
    assert_eq!(players.len(), majors, "{stats}");
    for player in players {
        for key in [
            "science",
            "culture",
            "production",
            "faith",
            "gold",
            "cities",
        ] {
            assert_eq!(
                player[key].as_array().map(Vec::len),
                Some(turns.len()),
                "{key}: {player}"
            );
        }
    }
}

/// Doctor Strange's Civ 6 sets what each world has made so far beside what it
/// makes a turn. A civilization's `totals` are its rows of the result
/// screen's record added up, and the record is part of the world: a copy
/// taken twelve turns earlier, which is what a timeline walked back holds,
/// still says what it had made by then.
#[cfg(any())]
fn every_civilization_reports_what_it_has_made_so_far() {
    type Figure = fn(&crate::game::TurnStats) -> f32;
    let figures: [(&str, Figure); 5] = [
        ("production", |row| row.production),
        ("science", |row| row.science),
        ("culture", |row| row.culture),
        ("gold", |row| row.gold),
        ("faith", |row| row.faith),
    ];
    let mut game = Game::new_full(2, 20, 14, 19_068, 250, 0, false);
    let opening = observation(&game, 0)["players"][0]["totals"].clone();
    for (key, _) in figures {
        assert_eq!(opening[key], json!(0.0), "nothing made yet: {opening}");
    }
    // Ending turns plays no AI, so each civilization's capital is founded
    // here, or nothing would ever be made.
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    let advance = |game: &mut Game| {
        for _ in 0..12 {
            game.apply(game.current, &crate::game::Action::EndTurn)
                .unwrap();
        }
    };
    advance(&mut game);
    let earlier = game.clone();
    advance(&mut game);
    for world in [&earlier, &game] {
        let frame = observation_spectator(world, 0);
        for player in world.players.iter().filter(|p| p.is_major()) {
            let totals = &frame["players"][player.id]["totals"];
            for (key, figure) in figures {
                let made: f64 = world
                    .chronicle
                    .turn_stats
                    .iter()
                    .filter(|row| usize::from(row.player) == player.id)
                    .map(|row| f64::from(figure(row)))
                    .sum();
                let said = totals[key].as_f64().expect("a total for each yield");
                assert!(
                    (said - made).abs() <= 0.051,
                    "turn {} player {} {key}: said {said}, the record adds to {made}",
                    world.turn,
                    player.id
                );
            }
        }
    }
    let then = &observation(&earlier, 0)["players"][0]["totals"];
    let now = &observation(&game, 0)["players"][0]["totals"];
    for key in ["production", "science", "culture"] {
        assert!(
            now[key].as_f64() > then[key].as_f64(),
            "{key} keeps adding up: {then} then, {now} now"
        );
    }
}

/// The standings' per-city averages (operator 2026-11-26: "to the right of
/// city let's track avg loyalty. to the right of pop, lets track avg housing
/// surplus. . to the right of food, lets track avg happiness", then "lets
/// change food to avg food surplus"): each a mean over a civilization's
/// cities. The spectator reads every civilization's. A seat reads its own
/// loyalty, spare housing and amenities, which Civ VI shows only to a city's
/// owner, and a met rival's food surplus, which comes off the public food and
/// population.
#[cfg(any())]
fn player_standings_average_each_civilizations_cities() {
    let mut game = Game::new_full(2, 24, 16, 91_806, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every seat starts with a Settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    let rival_city = game.player_city_ids(1)[0];
    game.cities.get_mut(&rival_city).unwrap().loyalty = 62.0;

    let observed = observation_spectator(&game, 0);
    let rival = &observed["players"][1];
    let city = &game.cities[&rival_city];
    // LOY is the change in loyalty a turn ("loy should be the avg change in
    // loyalty (often like +20 or +5 ot -7)"), not the loyalty itself.
    let rate = game.city_loyalty_per_turn(city);
    assert_ne!(rate, 62.0, "the test must tell the rate from the level");
    assert_eq!(rival["avg_loyalty_per_turn"], json!(round1(rate)));
    assert_eq!(
        rival["avg_loyalty"],
        Value::Null,
        "the level is no longer sent"
    );
    assert_eq!(
        rival["avg_housing_surplus"],
        json!(round1(game.city_housing_headroom(city)))
    );
    assert_eq!(
        rival["avg_amenity_surplus"],
        json!(round1(game.city_amenity_surplus(city) as f64))
    );
    let food = empire_output(&game, 1).food;
    assert_eq!(
        rival["avg_food_surplus"],
        json!(round1(food - 2.0 * f64::from(city.pop))),
        "food surplus is what the cities grow less two Food a citizen"
    );

    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let seat = observation(&game, 0);
    for hidden in [
        "avg_loyalty_per_turn",
        "avg_housing_surplus",
        "avg_amenity_surplus",
    ] {
        assert_eq!(
            seat["players"][1][hidden],
            Value::Null,
            "{hidden} is the rival's own to see"
        );
        assert!(
            seat["players"][0][hidden].is_number(),
            "a seat reads its own {hidden}"
        );
    }
    assert_eq!(
        seat["players"][1]["avg_food_surplus"],
        rival["avg_food_surplus"]
    );
}

/// P10 HAP (operator 2026-11-26: "change min hap to p10 hap", after "to the
/// left of hap, add min hap which is the least happy city. clicking on a civ's
/// min hap should point at that's civs least happy city"): each
/// civilization's tenth percentile of city happiness and the city standing at
/// it, by id, so the standings can point at it. A rival's is its own to see,
/// like the averages beside it.
#[cfg(any())]
fn player_standings_give_each_civilizations_tenth_percentile_happiness() {
    let mut game = Game::new_full(2, 24, 16, 91_806, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every seat starts with a Settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    let capital = game.player_city_ids(1)[0];
    let home = game.cities[&capital].pos;
    let outpost_tile = game
        .wdisk(home, 4)
        .into_iter()
        .find(|&pos| {
            game.wdist(home, pos) == 4
                && game.map.tiles.contains_key(&pos)
                && !game.rules.is_water(&game.map.tiles[&pos])
        })
        .expect("land four tiles from the rival's capital");
    let crowded = game.found_city_for(1, outpost_tile, None);
    // Eight more citizens than the capital ask for four more amenities.
    game.cities.get_mut(&crowded).unwrap().pop = 9;
    let surplus = |game: &Game, city: u32| game.city_amenity_surplus(&game.cities[&city]);
    let (low, high) = (surplus(&game, crowded), surplus(&game, capital));
    assert!(low < high);

    let observed = observation_spectator(&game, 0);
    let rival = &observed["players"][1];
    // Two cities: a tenth of the way from the less happy one to the other,
    // and the less happy one is the city it points at.
    assert_eq!(rival["p10_amenity_city"], json!(crowded));
    assert_eq!(
        rival["p10_amenity_surplus"],
        json!(((low as f64 + 0.1 * (high - low) as f64) * 10.0).round() / 10.0)
    );

    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let seat = observation(&game, 0);
    assert_eq!(seat["players"][1]["p10_amenity_city"], Value::Null);
    assert_eq!(seat["players"][1]["p10_amenity_surplus"], Value::Null);
    assert_eq!(
        seat["players"][0]["p10_amenity_city"],
        json!(game.player_city_ids(0)[0]),
        "a seat is pointed at its own city"
    );
}

/// The tenth percentile is the inclusive one, interpolated, and its city is
/// the nearest one, the unhappier at an even split, ties in the civ's order.
#[cfg(any())]
fn tenth_percentile_interpolates_and_names_the_nearest_city() {
    assert_eq!(tenth_percentile(Vec::new()), None);
    assert_eq!(tenth_percentile(vec![(4, -2)]), Some((4, -2.0)));
    // Three cities: a fifth of the way from -3 to 0.
    assert_eq!(
        tenth_percentile(vec![(2, 0), (1, -3), (3, 2)]),
        Some((1, -2.4))
    );
    // Six cities: halfway from the least happy to the next, the unhappier city.
    assert_eq!(
        tenth_percentile(vec![(1, 5), (2, 1), (3, 3), (4, -1), (5, 4), (6, 2)]),
        Some((4, 0.0))
    );
    // Seven cities: past halfway, so the second least happy city.
    assert_eq!(
        tenth_percentile(vec![
            (1, 5),
            (2, 1),
            (3, 3),
            (4, -1),
            (5, 4),
            (6, 2),
            (7, 6)
        ]),
        Some((2, 0.2))
    );
    // Twelve cities, 0 to 11: one tenth past the second least happy.
    let twelve: Vec<(u32, i64)> = (0..12).rev().map(|n| (100 + n as u32, n)).collect();
    assert_eq!(tenth_percentile(twelve), Some((101, 1.1)));
    // Equal happiness keeps the civ's own order.
    assert_eq!(
        tenth_percentile(vec![(5, -1), (6, -1), (7, 4)]),
        Some((5, -1.0))
    );
}

/// A seat's standing, which the debugger's lean answers carry and CIVVIS:
/// Moneyball compares futures by (operator 2026-11-27: "rows are different
/// stats. cities, mil strength, food, happiness, hous, prod, science yield,
/// culture yield, etc."), carries the standings' other figures too: the same
/// military strength and city averages the player HUD shows the seat, and
/// the techs, civics and tourism it has. With no city there is no average.
#[cfg(any())]
fn a_seats_standing_carries_what_the_standings_show() {
    let mut game = Game::new_full(2, 24, 16, 91_806, 200, 0, false);
    let before = standing(&game, 0);
    assert_eq!(before["cities"], json!(0));
    for key in ["amenities", "housing", "loyalty", "food_surplus"] {
        assert_eq!(before[key], Value::Null, "{key} with no city");
    }
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("every seat starts with a Settler");
    game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);

    let read = standing(&game, 0);
    let shown = &observation(&game, 0)["players"][0];
    assert_eq!(read["military"], json!(game.military_power(0).round()));
    assert_eq!(read["amenities"], shown["avg_amenity_surplus"]);
    assert_eq!(read["housing"], shown["avg_housing_surplus"]);
    assert_eq!(read["loyalty"], shown["avg_loyalty_per_turn"]);
    assert_eq!(read["food_surplus"], shown["avg_food_surplus"]);
    assert_eq!(read["techs"], json!(game.players[0].techs.len()));
    assert_eq!(read["civics"], json!(game.players[0].civics.len()));
    assert_eq!(
        read["tourism"],
        json!(round1(game.players[0].tourism_lifetime))
    );
    // What it carried before is as it was.
    for key in [
        "turn",
        "alive",
        "score",
        "cities",
        "population",
        "gold_per_turn",
        "yields",
    ] {
        assert!(read.get(key).is_some(), "{key} is still there");
    }
}

#[cfg(any())]
fn the_spectator_tile_memo_preserves_documents_and_delta_marks() {
    let game = Game::new_full(2, 24, 16, 62_375, 40, 0, false);
    let plain = observation_spectator(&game, 0);
    let ask = |held: Option<Vec<u64>>| {
        with_whole_map_as_text(held, Vec::new(), false, || observation_spectator(&game, 0))
    };
    let (baseline, tiles) = ask(None);
    let marks = tiles.unwrap().marks;
    assert_eq!(marks.len(), game.map.tiles.len());

    let _scope = game.query_memo();
    let (delta, tiles) = ask(Some(marks.clone()));
    assert_eq!(baseline, delta);
    let mut tiles = tiles.unwrap();
    assert_eq!(marks, tiles.marks);
    let nothing = ("tiles_changed", json!([]));
    assert_eq!(sent_tiles(&mut tiles), nothing, "no tile changed");
    assert_eq!(observation_spectator(&game, 0), plain);
}

/// A seat's list grows on most turns. What is sent then is the tiles found
/// since and the ones that changed, and a page that writes them round the list
/// it holds has the whole list.
#[cfg(any())]
fn a_seat_that_finds_land_is_sent_only_what_is_new_or_changed() {
    let mut game = Game::new_full(2, 24, 16, 62_380, 40, 0, false);
    // What it has in sight is in its list once it is explored. Known already:
    // every fourth of those, so what is found falls between them, before the
    // first and after the last.
    let sight: Vec<Pos> = game.player_visibility(0).into_iter().collect();
    let part = |of: usize| sight.iter().skip(of).step_by(4).copied();
    game.players[0].explored = part(1).collect();
    let whole = |game: &Game| -> Vec<Value> {
        let document = observation_player_view(game, 0);
        document["map"]["tiles"].as_array().unwrap().clone()
    };
    let ask = |game: &Game, held: Option<Vec<u64>>, places: Vec<Pos>| {
        let view = || observation_player_view(game, 0);
        let (_, marked) = with_whole_map_as_text(held, places, false, view);
        marked.expect("marked")
    };
    let mut page = whole(&game);
    let mut first = ask(&game, None, Vec::new());
    assert_eq!(first.take_added(), None, "a page that holds nothing");
    let (mut marks, mut places) = (first.marks.clone(), first.places.clone());
    assert_eq!(places.len(), page.len());

    for (turn, found) in [0, 2, 3].into_iter().enumerate() {
        for place in part(found) {
            game.players[0].explored.insert(place);
        }
        // A tile it knew changes as well.
        game.map.tiles.get_mut(&places[2]).unwrap().road = 1 + turn as u8;
        let now = whole(&game);
        let mut answer = ask(&game, Some(marks.clone()), places.clone());
        let added = answer.take_added().expect("the list grew");
        let (key, built) = sent_tiles(&mut answer);
        assert_eq!(key, "tiles_changed");
        let built = built.as_array().unwrap();
        assert_eq!(added.len(), now.len() - page.len());
        assert!(!added.is_empty() && built.len() > added.len());
        assert!(built.len() < now.len(), "{} of {}", built.len(), now.len());
        // As `adoptTiles` puts it together.
        let mut held = page.into_iter();
        let mut next: Vec<Value> = (0..now.len())
            .map(|at| match added.contains(&at) {
                true => Value::Null,
                false => held.next().unwrap(),
            })
            .collect();
        for entry in built {
            next[entry[0].as_u64().unwrap() as usize] = entry[1].clone();
        }
        assert_eq!(next, now);
        (page, marks, places) = (next, answer.marks.clone(), answer.places.clone());
    }

    // A list that lost a tile, or holds one the page has not got in its order,
    // is sent whole; so is one whose places nobody kept.
    let mut fewer = places.clone();
    let lost = fewer.remove(4);
    assert_eq!(tiles_added(&places, places.len(), &fewer), None);
    assert_eq!(tiles_added(&places, places.len(), &places), None);
    assert_eq!(tiles_added(&fewer, fewer.len(), &places), Some(vec![4]));
    assert_eq!(tiles_added(&[], fewer.len(), &places), None);
    fewer[4] = lost;
    fewer.swap(0, 1);
    assert_eq!(tiles_added(&fewer, fewer.len(), &places), None);
    let mut answer = ask(&game, Some(marks[1..].to_vec()), Vec::new());
    assert_eq!(answer.take_added(), None);
    assert_eq!(sent_tiles(&mut answer), ("tiles", json!(page)));
}

#[cfg(any())]
fn streaming_tile_marks_reclaim_held_marks_and_emit_only_changed_tiles() {
    let mut game = Game::new_full(2, 24, 16, 62_379, 40, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("every seat starts with a Settler");
    let city_pos = game.units[&settler].pos;
    game.found_city_for(0, city_pos, None);
    game.remove_unit(settler);

    let spectate = |game: &Game, held: Option<Vec<u64>>| {
        with_whole_map_as_text(held, Vec::new(), true, || observation_spectator(game, 0))
    };
    let (first, marked) = spectate(&game, None);
    let mut marked = marked.expect("spectator marks");
    assert_eq!(marked.take_held(), None);
    let held = marked.marks.clone();
    assert_eq!(held.len(), game.map.tiles.len());
    assert_eq!(first["map"]["sight_from_tiles"], json!(true));

    // Mutate one tile's road level and verify only that tile is materialised
    // while the previous mark vector is handed back by `take_held`.
    let target_index = game.map.tiles.len() / 2;
    let target_pos = *game.map.tiles.keys().nth(target_index).unwrap();
    game.map.tiles.get_mut(&target_pos).unwrap().road = 2;

    let (_, patched) = spectate(&game, Some(held.clone()));
    let mut patched = patched.expect("patched marks");
    assert_eq!(patched.take_held(), Some(held.clone()));
    assert_ne!(patched.marks[target_index], held[target_index]);
    let full = observation_spectator(&game, 0);
    let changed: Vec<Value> = (0..held.len())
        .filter(|at| patched.marks[*at] != held[*at])
        .map(|at| json!([at, full["map"]["tiles"][at]]))
        .collect();
    assert_eq!(
        sent_tiles(&mut patched),
        ("tiles_changed", Value::Array(changed))
    );

    // Seated frames return their held vector through `take_held` as well.
    let seated = |held: Option<Vec<u64>>| {
        with_whole_map_as_text(held, Vec::new(), false, || observation(&game, 0))
    };
    let (_, seated_first) = seated(None);
    let seated_held = seated_first.expect("seated marks").marks;
    let (_, seated_second) = seated(Some(seated_held.clone()));
    assert_eq!(
        seated_second.expect("seated delta").take_held(),
        Some(seated_held)
    );
}
