use super::{
    automatic_successor_seed, chronicle_world_events, control_request_line, final_countdown_ms,
    held_frame, index_with_app_instance, new_game_params, nine_tenths_of,
    publishes_player_turn_frames, query_value, request_path, save_path, seat_delay_ms,
    simultaneous_jobs_for, spectator_frame, spectator_step_completes_frame,
    staged_next_game_params, strategy_roster, tile_mark, valid_between_game_countdown_ms,
    viewer_path, ChronicleSnapshot, ChronicleState, FrameDelivery, Params, RequestSender, Session,
    Shared, SpectatorFrame, BETWEEN_GAME_COUNTDOWN_OPTIONS_MS, DEFAULT_BETWEEN_GAME_COUNTDOWN_MS,
    EMBEDDED_APP_FRONTDOOR_JS, EMBEDDED_APP_JS, EMBEDDED_APP_MOMENTS_JS, EMBEDDED_APP_SETUP_JS,
    EMBEDDED_CIV6_UNIT_FLAGS, EMBEDDED_CIV6_UNIT_FLAG_PLATES, EMBEDDED_CIV6_YIELD_ICONS,
    EMBEDDED_HIDDEN_MAP_MONSTERS, EMBEDDED_INDEX, EMBEDDED_INDEX_HTML,
    MAX_EXACT_JAVASCRIPT_INTEGER, SAVE_DIR, STATE_LONG_POLL, VIEWER_ACTIVE,
};
use crate::game::{Action, Game, LeaderPool, PlayOnMode, VictoryConditions, CIV6_LEADER_POOL};
use crate::server::{
    default_setup_json, generated_ai_name, simulation_settings, stock_opening_params,
};
use crate::setup::{
    battlefield_map_scripts, battlefield_sizes, future_era_from_id, scenario_map_scripts,
    start_era_from_id, world_map_scripts, BaseRuleset, FutureEra, GameSpeed, MapPoles, MapScript,
    MapSize, MapTopology, TacticsEra, TacticsRules, TurnStructure, MAP_POLES,
};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[test]
fn served_index_tags_the_app_script_with_its_server_instance() {
    let page = r#"<html><script src="/assets/app.js"></script><script src="/assets/app_setup.js"></script></html>"#;
    let served =
        String::from_utf8(index_with_app_instance(page, 4242)).expect("the HTML fixture is UTF-8");

    assert!(served.contains(r#"<script src="/assets/app.js?instance=4242"></script>"#));
    assert!(!served.contains(r#"<script src="/assets/app.js"></script>"#));
    assert!(served.contains(r#"<script src="/assets/app_setup.js?instance=4242"></script>"#));
    assert!(!served.contains(r#"<script src="/assets/app_setup.js"></script>"#));
}

#[test]
fn front_door_starts_games_through_the_setup_path_and_only_on_the_published_site() {
    // One way to build a game: the menu writes the sidebar's selects and calls
    // the same start, so it cannot drift from what Game setup would have done.
    assert!(EMBEDDED_APP_FRONTDOOR_JS.starts_with("\"use strict\";"));
    assert!(EMBEDDED_APP_FRONTDOOR_JS.contains("startNewSimulation()"));
    assert!(!EMBEDDED_APP_FRONTDOOR_JS.contains("\"/new\""));
    // The desktop app and the exhibition tabs never see it: the shim says so.
    assert!(EMBEDDED_APP_FRONTDOOR_JS.contains("window.CIVVIS_PUBLISHED_BUILD"));
    let shim = include_str!("../../beta/shim.js");
    assert!(shim.contains("window.CIVVIS_PUBLISHED_BUILD = !LOCAL_DESKTOP_HOST"));
    // civvis.ai lands on the AI game: at load, only `?menu` opens this screen.
    let wanted = EMBEDDED_APP_FRONTDOOR_JS
        .split_once("function frontDoorWanted() {")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    assert_eq!(
        wanted.trim(),
        r#"return frontDoorHost() && new URLSearchParams(location.search).has("menu");"#
    );
    // It loads last, because it reads what the other scripts declare, and the
    // address it is served from is the one the page asks for.
    let setup = EMBEDDED_INDEX_HTML.find("/assets/app_setup.js").unwrap();
    let door = EMBEDDED_INDEX_HTML
        .find("/assets/app_frontdoor.js")
        .unwrap();
    assert!(setup < door);
    let served = String::from_utf8(index_with_app_instance(EMBEDDED_INDEX_HTML, 7)).unwrap();
    assert!(served.contains(r#"<script src="/assets/app_frontdoor.js?instance=7"></script>"#));
    // Every id the script binds at load exists in the page: a missing one is a
    // TypeError that would take the whole script with it.
    for id in [
        "frontdoor",
        "fd-menu",
        "fd-create",
        "fd-play",
        "fd-watch",
        "fd-back",
        "fd-begin",
        "fd-continue",
        "fd-continue-sub",
        "fd-advanced",
        "fd-leaders",
        "fd-difficulty",
        "fd-difficulty-note",
        "fd-map",
        "fd-size",
        "fd-speed",
        "fd-search",
        "fd-dossier",
    ] {
        assert!(
            EMBEDDED_INDEX_HTML.contains(&format!("id=\"{id}\"")),
            "the front door binds #{id}, which the page does not have"
        );
    }
}

#[test]
fn browser_saves_are_listed_from_the_game_inside_the_envelope() {
    // `/save` answers `{format, game, ...}`. Reading `.turn` off the envelope
    // listed every saved game as turn 0, with no civilization, in the one
    // place a returning player looks for what they were playing.
    let shim = include_str!("../../beta/shim.js");
    assert!(shim.contains("const game = held.game ?? held;"));
    assert!(!shim.contains("turn: held.turn"));
}

/// Civilization VI draws the path a selected unit would take, and numbers the
/// turns along it, before the order is given. `/route` answered with the next
/// step alone, so the page could send a unit across a continent and could not
/// say how it would go or how long it would take.
#[test]
fn a_route_preview_is_the_whole_walk_with_its_turns() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let session = Session::new(params);
    let (uid, start) = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "warrior")
        .map(|unit| (unit.id, unit.pos))
        .expect("seat 0 opens with a warrior");
    // The furthest tile nearby that the router will walk to.
    let (target, distance) = (-6..=6)
        .flat_map(|dq| (-6..=6).map(move |dr| (start.0 + dq, start.1 + dr)))
        .filter_map(|pos| {
            session
                .game
                .route_distance(uid, pos, 0)
                .map(|distance| (pos, distance))
        })
        .max_by_key(|(pos, distance)| (*distance, *pos))
        .expect("somewhere to walk");
    assert!(distance >= 3, "a walk of more than one turn: {distance}");

    let walk = session
        .game
        .route_preview(uid, target)
        .expect("the walk behind the step");
    assert_eq!(walk.len(), distance);
    assert_eq!(walk.last().map(|(pos, _)| *pos), Some(target));
    // The first step is this turn's, the turns only ever count up, and a
    // Warrior's two movement points cannot cover three tiles in one.
    assert_eq!(walk[0].1, 0);
    assert!(walk.windows(2).all(|pair| pair[0].1 <= pair[1].1));
    assert!(walk[walk.len() - 1].1 >= 1);

    // A plain step answers as it always has; a preview adds the walk.
    let ask = json!({"unit": uid, "to": [target.0, target.1]});
    let plain = crate::routes::route_step(&session, &ask);
    assert_eq!(plain["step"], json!([walk[0].0 .0, walk[0].0 .1]));
    assert!(plain.get("path").is_none());
    let mut ask = ask;
    ask["preview"] = json!(true);
    let preview = crate::routes::route_step(&session, &ask);
    assert_eq!(preview["step"], plain["step"]);
    let path = preview["path"].as_array().expect("the previewed walk");
    assert_eq!(path.len(), walk.len());
    assert_eq!(
        path[path.len() - 1],
        json!([target.0, target.1, walk[walk.len() - 1].1])
    );
}

#[test]
fn the_page_draws_the_route_ahead_of_a_selected_unit() {
    // Hovering asks the engine for the walk, once per tile, and only for a
    // tile the player has seen: a route across unexplored ground would give
    // the map away.
    let ask = EMBEDDED_APP_JS
        .split_once("async function showRouteAt(pos) {")
        .expect("the route request")
        .1
        .split_once("\n}\n")
        .expect("end of the route request")
        .0;
    assert!(ask.contains("!tile || tile.unknown || strikeAt(pos)) { hideRoute(); return; }"));
    assert!(ask.contains("if (routeAsked === ask) return;"));
    assert!(
        ask.contains("body: JSON.stringify({unit: sel.id, to: [pos[0], pos[1]], preview: true})")
    );
    // The drawing belongs to one unit on one tile, and both maps draw it.
    assert!(EMBEDDED_APP_JS.contains("key(sel.pos) === routePreview.from ? routePreview : null;"));
    assert!(EMBEDDED_APP_JS.contains("  drawRoutePreviewPlanet(cellByKey, onSheet);\n"));
    assert!(EMBEDDED_APP_JS.contains("  drawRoutePreviewFlat();\n"));
    assert!(EMBEDDED_APP_JS
        .contains("cx.fillText(String(point.turn + 1), point.x, point.y + r * .03);"));
    assert!(EMBEDDED_APP_JS.contains("hideTileTip(true); hideForecast(); hideRoute(); });"));
}

#[test]
fn both_map_renderers_draw_the_one_city_plate() {
    // The default world is a globe. The plate lived in the flat renderer alone,
    // so the worlds most games are played on showed a bare name.
    assert_eq!(
        EMBEDDED_APP_JS
            .matches("function drawCityNameplate(")
            .count(),
        1
    );
    assert!(EMBEDDED_APP_JS.contains("drawCityNameplate(c, x, y, S);"));
    assert!(EMBEDDED_APP_JS.contains(
        "drawCityNameplate(city, cell.center.x, cell.center.y, planetCellInradius(cell));"
    ));
}

#[test]
fn a_players_own_city_plates_count_the_turns() {
    // Civilization VI's banner says how many turns until the city grows and
    // until its build finishes. The one plate both renderers draw now does,
    // on the played seat's cities only: a watched world keeps public plates.
    let plate = EMBEDDED_APP_JS
        .split_once("function drawCityNameplate(c, x, y, S) {")
        .expect("the city plate")
        .1
        .split_once("\nfunction settlementSpread(")
        .expect("end of the city plate")
        .0;
    assert!(plate.contains("const counted = !SPEC && c.owner === 0 && Boolean(c.yields);"));
    assert!(plate.contains("Math.ceil((c.growth_need - c.food) / surplus)"));
    assert!(plate.contains("turnsFor(c.queue_cost, c.yields.production || 0, c.production || 0)"));
    assert_eq!(plate.matches("bannerTurns(").count(), 2);
}

/// The engine offers two orders the ruleset has no row for: mending what was
/// pillaged (`Item::Repair`) and a corporation's product (`Item::Product`).
/// The page looked each up in the ruleset, found nothing, and threw, so a
/// city could not be opened for as long as one was on offer: after any
/// pillage, the one city that most needed an order could not be given one.
#[test]
fn a_repair_or_a_product_is_an_order_the_page_can_show() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let mut session = Session::new(params);
    let settler = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .map(|unit| unit.pos)
        .expect("seat 0 opens with a settler");
    session.game.found_city_for(0, settler, None);
    let (city, pos) = session
        .game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .map(|city| (city.id, city.pos))
        .expect("the city just founded");

    // The engine quotes what the ruleset cannot: a quarter of what is mended,
    // and a product's flat price, each at this game's speed.
    let repair = Action::Produce {
        city,
        item: crate::game::Item::Repair {
            repair: crate::name::Name::new("monument"),
            pos,
        },
    };
    let quoted = super::offered_cost(&session.game, &repair).expect("a repair is quoted");
    assert!(quoted > 0.0);
    let monument = session
        .game
        .rules
        .buildings
        .get("monument")
        .expect("the ruleset's monument")
        .cost;
    assert!(quoted < monument);
    let product = Action::Produce {
        city,
        item: crate::game::Item::Product {
            product: crate::name::Name::new("silk"),
        },
    };
    assert!(super::offered_cost(&session.game, &product).is_some_and(|cost| cost > 0.0));
    // An order the ruleset lists is left to the page, as before.
    let warrior = Action::Produce {
        city,
        item: crate::game::Item::Unit {
            unit: crate::name::Name::new("warrior"),
        },
    };
    assert!(super::offered_cost(&session.game, &warrior).is_none());

    // The page names, files, prices and describes both without the ruleset.
    for taught in [
        "if (item.repair) return \"Repairs\";",
        "if (item.product) return \"Projects\";",
        ": item.repair ? `repair:${item.repair}:${item.pos}`",
        "if (it.repair) return `repair ${repairedThing(it)}`;",
        "if (it.product) return `${it.product} product`;",
        "const standard = it.repair ? (mended ? mended.cost * .25 : NaN)",
        "if (!Number.isFinite(cost)) return Infinity;",
        "if (item.repair) return \"Pillaged. It pays nothing until it is mended.\";",
        "const order = [\"Repairs\", \"Districts\", \"Buildings\", \"Wonders\", \"Units\", \"Projects\"];",
    ] {
        assert!(EMBEDDED_APP_JS.contains(taught), "{taught}");
    }
    // No reader of an Item reaches into the ruleset for a name it may not hold.
    assert!(!EMBEDDED_APP_JS.contains("else standard = RULES.districts[it.district].cost;"));
}

#[test]
fn a_unit_is_offered_only_the_orders_it_can_carry_out() {
    // A Builder was offered Alert, Heal and Explore, and a unit at full
    // health was offered Heal. Civilization VI's unit panel shows a unit its
    // own orders, so a new player is not handed buttons that mean nothing.
    assert!(EMBEDDED_APP_JS.contains("const soldier = unitHasHealth(u);"));
    assert!(EMBEDDED_APP_JS.contains("if (soldier && standing !== \"alert\")"));
    assert!(EMBEDDED_APP_JS.contains("if (soldier && u.hp < 100 && standing !== \"heal\")"));
    assert!(EMBEDDED_APP_JS.contains("if (soldier && standing !== \"explore\")"));
    // A journey is described, not located by coordinates.
    assert!(!EMBEDDED_APP_JS.contains("`Travelling to ${travel.to.join(\",\")}`"));
}

/// 2P Pangaea New Game and 6P Continents New Game stand side by side over
/// Start new game in a played game, the AI Debugger and Edge of Tomorrow
/// (operator 2026-11-27: "in civvis debugger, above start new game with
/// seclected settings, add a 2P pangaea New Game, 6P Continents New Game on
/// teh right. theses function the same as the new game except set the player
/// count and map as well to the claimed settings. same for civvis: edge of
/// tomorrow"). Each sets World size and Map on Game Setup and starts the game
/// as Start new game does.
///
/// The two mirror worlds lead the row now (operator 2026-12-02: "2 pangaea
/// duel (planet). All land. interesting lanes", "a 4P equally spaced planet
/// map. all reflective sides. everyone plays the same map"), and the 2P world
/// is the mirrored one. A mirror world is a globe, so its button names the
/// shape as well and `startPresetGame` sets it.
///
/// The Tetrahedron came with the same request, after the planets ("4p
/// tetrahedron (this can be after planets in the ordering)"). Its world is
/// its own solid, which its button names.
#[test]
fn a_played_game_offers_the_set_worlds_over_start_new_game() {
    let row = EMBEDDED_INDEX
        .find("<div class=\"preset-games\" id=\"preset-games\"")
        .expect("the row of set worlds");
    let start = EMBEDDED_INDEX
        .find("<button id=\"restart-sim\"")
        .expect("Start new game");
    assert!(row < start, "the set worlds stand over Start new game");
    let markup = &EMBEDDED_INDEX[row..start];
    let two = markup
        .find("data-preset-players=\"2\" data-preset-map=\"duel_pangaea\" data-preset-shape=\"planet\"")
        .expect("2P Pangaea Duel");
    let four = markup
        .find("data-preset-players=\"4\" data-preset-map=\"mirror_planet\" data-preset-shape=\"planet\"")
        .expect("4P Mirror Planet");
    let six = markup
        .find("data-preset-players=\"6\" data-preset-map=\"continents\"")
        .expect("6P Continents");
    let solid = markup
        .find("data-preset-players=\"4\" data-preset-map=\"tetrahedron\" data-preset-shape=\"tetrahedron\"")
        .expect("4P Tetrahedron");
    assert!(
        two < four && four < six,
        "the mirror worlds first, the duel at the top; 6P Continents after them"
    );
    assert!(six < solid, "the Tetrahedron after the planets");
    assert!(markup.contains(
        "><span class=\"lbl\">4P Tetrahedron</span> <span class=\"sub\">New Game</span></button>"
    ));
    assert!(markup.contains(
        "><span class=\"lbl\">2P Pangaea Duel</span> <span class=\"sub\">New Game</span></button>"
    ));
    assert!(markup.contains(
        "><span class=\"lbl\">4P Mirror Planet</span> <span class=\"sub\">New Game</span></button>"
    ));
    assert!(markup.contains(
        "><span class=\"lbl\">6P Continents</span> <span class=\"sub\">New Game</span></button>"
    ));
    // Every map a button names is one the engine draws and the menu offers,
    // and a button names the globe exactly when its world is a mirror world.
    let mut named = 0;
    for button in markup.split("<button ").skip(1) {
        let Some(map) = button
            .split("data-preset-map=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
        else {
            continue;
        };
        named += 1;
        let script = crate::setup::MapScript::from_id(map)
            .unwrap_or_else(|| panic!("a set world names a map the engine does not draw: {map}"));
        // The menu's option for it, marked or not: the stock world's own map
        // is the one the menu opens on.
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{map}\">"))
                || EMBEDDED_INDEX.contains(&format!("<option value=\"{map}\" selected>")),
            "a set world names a map the menu does not offer: {map}"
        );
        assert_eq!(
            button.contains("data-preset-shape=\"planet\""),
            script.is_mirror_world(),
            "a mirror world's button names its globe, and only a mirror world's: {map}"
        );
        // Whatever shape a world is always built on, its button says.
        let shape = button
            .split("data-preset-shape=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next());
        assert_eq!(
            shape,
            script.fixed_topology().map(|shape| shape.id()),
            "{map}"
        );
        if let Some(shape) = shape {
            assert!(
                EMBEDDED_INDEX.contains(&format!("<option value=\"{shape}\"")),
                "a set world names a shape the menu does not offer: {shape}"
            );
        }
    }
    assert_eq!(named, 4, "four set worlds");
    // One to a row: half the panel cut the mirror worlds' names short.
    assert!(EMBEDDED_INDEX.contains(
        "body.debugger-view .preset-games, html.tomorrow .preset-games { grid-template-columns: minmax(0, 1fr); gap: 6px; }"
    ));
    // Only a played game has a Start new game to stand over.
    assert!(EMBEDDED_INDEX.contains(".preset-games { display: none; }"));
    assert!(EMBEDDED_INDEX.contains(
        "body.debugger-view .preset-games, html.tomorrow .preset-games { display: grid;"
    ));
    for piece in [
        "function startPresetGame(players, map, shape) {",
        "for (const [id, value] of [[\"np\", String(players)], [\"mapshape\", shape], [\"maptype\", map]]) {",
        "select.dispatchEvent(new Event(\"change\", {bubbles: true}));",
        // A shape only a set world is built on does not outlive it.
        "if (!shape && [\"tetrahedron\", \"mobius\"].includes(document.getElementById(\"mapshape\")?.value)) shape = \"planet\";",
        "button.onclick = () => startPresetGame(Number(button.dataset.presetPlayers), button.dataset.presetMap, button.dataset.presetShape);",
        "...document.querySelectorAll(\"#preset-games button\"),",
    ] {
        assert!(
            EMBEDDED_APP_SETUP_JS.contains(piece),
            "missing set-world piece: {piece}"
        );
    }
    let body = &EMBEDDED_APP_SETUP_JS[EMBEDDED_APP_SETUP_JS
        .find("function startPresetGame(players, map, shape) {")
        .unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.trim_end().ends_with("startNewSimulation();"));
}

/// The Map menu is read in four parts: the worlds Civilization VI ships, the
/// ones added here, the ones every seat shares a board on, and the ones that
/// are a shape of their own (operator, 2026-12-03: "original (ones in the
/// original civ 6 game), expanded (stuff like tennis ball), Comp (balanced
/// maps ...), geometric"). Every world is under exactly one heading, the
/// page's own markup and `/rules` agree on which, and a mirror world, where
/// "every player [is] playing the exact same map", is always under Comp.
#[test]
fn the_map_menu_lists_every_world_under_one_of_four_headings() {
    use crate::setup::{MapMenuGroup, MAP_MENU_GROUPS};
    let menu = EMBEDDED_INDEX
        .split("<select id=\"maptype\"")
        .nth(1)
        .and_then(|rest| rest.split("</select>").next())
        .expect("the lobby has a Map menu");
    let headings: Vec<&str> = menu
        .split("<optgroup label=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(headings, ["Original", "Expanded", "Comp", "Geometric"]);
    assert_eq!(
        MAP_MENU_GROUPS.map(|group| group.name),
        ["Original", "Expanded", "Comp", "Geometric"]
    );
    let mut listed = 0;
    for group in MAP_MENU_GROUPS {
        let part = menu
            .split(&format!(
                "<optgroup label=\"{}\" data-group=\"{}\">",
                group.name, group.id
            ))
            .nth(1)
            .and_then(|rest| rest.split("</optgroup>").next())
            .unwrap_or_else(|| panic!("no {} heading", group.name));
        assert_eq!(group.group.id(), group.id);
        for spec in world_map_scripts() {
            let here = part.contains(&format!("<option value=\"{}\"", spec.id));
            assert_eq!(
                here,
                spec.script.menu_group() == group.group,
                "{} under {}",
                spec.id,
                group.name
            );
            listed += usize::from(here);
        }
    }
    assert_eq!(listed, world_map_scripts().len());
    let published = serde_json::to_value(world_map_scripts()).unwrap();
    for (spec, sent) in world_map_scripts()
        .iter()
        .zip(published.as_array().unwrap())
    {
        assert_eq!(sent["id"], spec.id);
        assert_eq!(sent["name"], spec.name);
        assert_eq!(sent["description"], spec.description);
        assert_eq!(sent["group"], spec.script.menu_group().id());
        if spec.script.is_mirror_world() {
            assert_eq!(spec.script.menu_group(), MapMenuGroup::Comp, "{}", spec.id);
        }
    }
    for (script, group) in [
        (MapScript::Continents, MapMenuGroup::Original),
        (MapScript::TrueStartEarth, MapMenuGroup::Original),
        (MapScript::TeninsBall, MapMenuGroup::Expanded),
        (MapScript::DuelPangaea, MapMenuGroup::Comp),
        (MapScript::MirrorPlanet, MapMenuGroup::Comp),
        (MapScript::MirrorTennisBall, MapMenuGroup::Comp),
        (MapScript::MirrorContinents, MapMenuGroup::Comp),
        (MapScript::Tetrahedron, MapMenuGroup::Geometric),
    ] {
        assert_eq!(script.menu_group(), group, "{script:?}");
    }
    // `/rules` refills the menu the same way, and the front door's copy of
    // it keeps the headings.
    assert!(EMBEDDED_INDEX.contains("groupedMapOptions(RULES.map_scripts.map(script =>"));
    assert!(EMBEDDED_INDEX.contains("), RULES.map_groups);"));
    assert!(EMBEDDED_APP_SETUP_JS.contains("function groupedMapOptions(entries, groups) {"));
    assert!(EMBEDDED_APP_FRONTDOOR_JS.contains("select.innerHTML = fdMirrorMarkup(source);"));
}

#[test]
fn setup_asset_is_embedded_and_keeps_the_global_script_contract() {
    assert!(EMBEDDED_APP_SETUP_JS.starts_with("\"use strict\";"));
    for symbol in [
        "function syncSetupMode()",
        "async function startNewSimulation(",
        "async function startCiv6Game()",
        "document.getElementById(\"newgame-options\").addEventListener",
    ] {
        assert!(
            EMBEDDED_APP_SETUP_JS.contains(symbol),
            "missing setup symbol: {symbol}"
        );
    }
    assert!(!EMBEDDED_APP_JS.contains("function syncSetupMode()"));
    assert!(!EMBEDDED_APP_JS.contains("async function startNewSimulation("));
    assert!(EMBEDDED_INDEX.contains("/assets/app_setup.js"));
}

#[test]
fn boot_waits_for_every_script_of_the_page_before_it_calls_into_them() {
    // boot() is called from the foot of app.js, before the scripts that load
    // after it, and past its first await it calls into them. On the site
    // each script is a file of its own and the engine can answer first: on
    // 2026-11-24 it did, boot threw "syncTeams is not defined", and the
    // publish check, which lets no page throw, failed a promotion to the
    // front page on it. Holding app_setup.js back four seconds in a browser
    // throws the same; with the wait below it does not.
    let boot = EMBEDDED_APP_JS
        .split_once("\nasync function boot() {")
        .expect("browser boot function")
        .1
        .split_once("\n}\n")
        .expect("end of browser boot function")
        .0;
    let at = |needle: &str| {
        boot.find(needle)
            .unwrap_or_else(|| panic!("boot no longer has `{needle}`"))
    };
    let wait = at("await pageScriptsRan;");
    // The reads are asked for before the wait, so it costs the world nothing.
    assert!(at("const openingRead = fetchJSON(") < wait);
    assert!(at("RULES = await fetchJSON(\"/rules\");") < wait);
    // The call that threw comes after it, and is app_setup.js's.
    assert!(wait < at("syncTeams();"));
    assert!(EMBEDDED_APP_SETUP_JS.contains("\nfunction syncTeams() {"));
    assert!(!EMBEDDED_APP_JS.contains("function syncTeams("));
    // What is waited for: the page's scripts are parser-run, so the document
    // leaves "loading" right after the last of them. Not DOMContentLoaded,
    // which also waits for deferred and module scripts, and civvis.ai's edge
    // injects one (Cloudflare's analytics beacon) that held the first world
    // back up to 2.9 s on 2026-11-26. A boot begun later (a retry, a
    // reconnect) waits for nothing.
    // It is declared in the page's first script, ahead of app.js, where a
    // name can never be read before its declaration has run (and app.js is
    // three lines short of the size test_web_assets.py holds it under).
    assert!(include_str!("../../web/assets/app_palette.js").contains(concat!(
        "const pageScriptsRan = document.readyState === \"loading\"\n",
        "  ? new Promise(resolve => document.addEventListener(\"readystatechange\", resolve, {once: true}))\n",
        "  : Promise.resolve();\n",
    )));
    assert!(!EMBEDDED_APP_JS.contains("const pageScriptsRan"));
    let loads = |name: &str| {
        EMBEDDED_INDEX_HTML
            .find(&format!("<script src=\"/assets/{name}\"></script>"))
            .unwrap_or_else(|| panic!("the page no longer loads {name}"))
    };
    // Which holds only while every script of the page is a plain parser-run
    // one: a deferred or module script runs after the document leaves
    // "loading", and boot would call into it before it had run.
    for tag in EMBEDDED_INDEX_HTML.match_indices("<script").map(|(at, _)| {
        &EMBEDDED_INDEX_HTML[at..at + EMBEDDED_INDEX_HTML[at..].find('>').expect("script tag")]
    }) {
        assert!(
            !tag.contains("defer") && !tag.contains("async") && !tag.contains("module"),
            "{tag}"
        );
    }
    assert!(loads("app_palette.js") < loads("app.js"));
    assert!(loads("app.js") < loads("app_setup.js"));
    // And nothing of a later script is called before it.
    let before = &boot[..wait];
    for script in [
        EMBEDDED_APP_SETUP_JS,
        EMBEDDED_APP_MOMENTS_JS,
        EMBEDDED_APP_FRONTDOOR_JS,
        include_str!("../../web/assets/app_debugger.js"),
    ] {
        for line in script.lines() {
            let Some(rest) = line
                .strip_prefix("async function ")
                .or_else(|| line.strip_prefix("function "))
            else {
                continue;
            };
            let Some((name, _)) = rest.split_once('(') else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let call = format!("{name}(");
            for (start, _) in before.match_indices(&call) {
                let part_of_another_name = before[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'));
                assert!(
                    part_of_another_name,
                    "boot calls {name}, of a script that loads after app.js, before every script has run"
                );
            }
        }
    }
}

#[test]
fn machine_metric_values_are_bounded_and_only_expose_percentages() {
    assert_eq!(super::bounded_percent(f64::NAN), None);
    assert_eq!(super::bounded_percent(-5.0), Some(0.0));
    assert_eq!(super::bounded_percent(140.0), Some(100.0));
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            super::cpu_percent_from_ticks((100, 70), (200, 120)),
            Some(50.0)
        );
        assert_eq!(super::cpu_percent_from_ticks((100, 70), (100, 70)), None);
        assert_eq!(
            super::memory_percent_from_meminfo(
                "MemTotal:       1000 kB\nMemAvailable:    250 kB\n",
            ),
            Some(75.0)
        );
    }
    #[cfg(target_os = "macos")]
    {
        let cpu = super::macos_top_cpu_percent("CPU usage: 12.00% user, 3.00% sys, 85.00% idle\n")
            .expect("CPU usage line should parse");
        assert!((cpu - 15.0).abs() < f64::EPSILON);
        assert_eq!(
            super::macos_memory_percent(
                "Mach Virtual Memory Statistics: (page size of 4096 bytes)\n\
                     Pages free: 25.\nPages inactive: 25.\nPages speculative: 0.\n",
                409_600,
            ),
            Some(50.0)
        );
    }
    assert_eq!(
        super::machine_metrics_value(super::MachineMetrics {
            cpu_percent: Some(12.31),
            memory_percent: None,
        }),
        json!({"cpu_percent": 12.3, "memory_percent": Value::Null})
    );
    assert_eq!(
        super::machine_metrics_value(super::MachineMetrics::default()),
        json!({"cpu_percent": Value::Null, "memory_percent": Value::Null})
    );
}

#[test]
fn browser_offers_host_load_caps_and_display_guidance() {
    assert!(EMBEDDED_INDEX.contains("<span>Display Settings</span>"));
    for kind in ["cpu", "memory"] {
        assert!(EMBEDDED_INDEX.contains(&format!("id=\"{kind}-load-row\"")));
        assert!(EMBEDDED_INDEX.contains(&format!("id=\"{kind}-load-cap\"")));
    }
    for kind in ["cpu", "memory"] {
        let options = EMBEDDED_INDEX
            .split_once(&format!("id=\"{kind}-load-cap\""))
            .expect("load cap select")
            .1
            .split_once("</select>")
            .expect("load cap select closes")
            .0;
        assert_eq!(options.matches("<option").count(), 9);
        for percent in (10..=90).step_by(10) {
            assert!(
                options.contains(&format!("<option value=\"{percent}\"")),
                "{kind} cap should offer {percent}%"
            );
        }
    }
    for contract in [
        "DISPLAY_RESOURCE_CAPS_STORAGE_KEY",
        "fetchJSON(\"/machine-metrics\", {cache: \"no-store\"}, 3000)",
        "Prefer the Fast preset",
        "Machine telemetry is unavailable here.",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "missing display load contract: {contract}"
        );
    }
}

/// The one movement-history control: the engine's walked-route ledger,
/// held on the map for a chosen number of turns and traced tile by tile.
/// Turn tails replaced the wall-clock wake linger (#1308) outright — a
/// turn is the unit fast watching actually measures in — so this also
/// pins the linger's absence. Pin the whole chain: the control under
/// Watch pace, the persisted preference, the turn-aged painter behind
/// the empire-lens gate, and the ledger route that lets a spectator
/// tween walk the exact tiles instead of teleporting a multi-hex step.
#[test]
fn browser_traces_each_units_walked_route_for_n_turns() {
    for gone in ["unittrails", "UNIT_TRAIL_LINGER", "drawLingeringUnitTrails"] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the retired wake linger left {gone} behind"
        );
    }
    for contract in [
        "id=\"unittail\" aria-label=\"Unit tail turns\"",
        "<option value=\"0\">0 (no tail)</option>",
        "<option value=\"1\" selected>1</option>",
        "<option value=\"5\">5</option>",
        "const UNIT_TAIL_TURNS_STORAGE_KEY = \"civvis-unit-tail-turns\";",
        "const UNIT_TAIL_TURNS_MAX = 5;",
        "function setUnitTailTurns(value) {",
        "tail.onchange = () => setUnitTailTurns(tail.value);",
        "if (mapLens !== \"empire\") drawUnitMovementTails(unitAlpha);",
        "function drawUnitMovementTails(unitAlpha) {",
        "function drawPlanetUnitMovementTails(cellByKey, onSheet, unitAlpha) {",
        "if (!empireLens) drawPlanetUnitMovementTails(cellByKey, onSheet, unitAlpha);",
        "state.unit_move_trails",
        "function ledgerRouteBetween(st, unitId, from, to) {",
        "|| ledgerRouteBetween(next, nu.id, pu.pos, nu.pos);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "unit movement tail contract is missing: {contract}"
        );
    }
}

/// Units identify their owner through the command token itself. Painting the
/// owner's jersey over the occupied hex duplicates that signal, muddies the
/// terrain, and makes an unowned tile look partially claimed. Keep unit state
/// out of the ground-painting pass while retaining the separate territory wash.
#[test]
fn browser_does_not_shade_tiles_based_on_unit_presence() {
    let ground = EMBEDDED_INDEX
        .split_once("function drawScene() {")
        .expect("flat strategic renderer")
        .1
        .split_once("// --- territory borders:")
        .expect("end of flat-map ground layers")
        .0;
    assert!(ground.contains("// --- territory wash:"));
    assert!(
        !ground.contains("state.units"),
        "flat-map ground paint must not derive a tile tint from its unit"
    );
}

/// A route is drawn in its owner's jersey — the primary down the middle,
/// the secondary as the hairline that outlines it — and not in the dark
/// casing that used to carry both layers. With several empires walking at
/// once, whose route a line is outranks every other thing the line can
/// say, so both painters and the in-flight wake take the pair together.
#[test]
fn browser_paints_every_movement_trail_in_its_owners_jersey() {
    for contract in [
        "function strokeUnitTrail(points, color, trim, alpha) {",
        "function strokeUnitTailRoute(points, color, trim, alpha) {",
        "function strokePlanetTailRoute(points, color, trim, alpha) {",
        "strokeUnitTrail(trailPoints, pcol(u.owner), pcol2(u.owner),",
        "strokeUnitTailRoute(points, pcol(trail.owner), pcol2(trail.owner),",
        "const color = pcol(trail.owner), trim = pcol2(trail.owner);",
        "if (run.length > 1) strokePlanetTailRoute(run, color, trim, alpha);",
        // Both layers ride the same head-to-tail ramp, so a fading route
        // stays two jersey colours instead of collapsing to its outline.
        "function trailRamp(points, hex, from, to) {",
        "const edge = trailRamp(points, trim, \"66\", \"e6\");",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "movement trail jersey contract is missing: {contract}"
        );
    }
}

#[test]
fn browser_gives_every_shipped_improvement_a_named_tile_marker() {
    let markers = EMBEDDED_INDEX
        .split_once("const IMPROVEMENT_MARKERS = Object.freeze({")
        .expect("the improvement marker registry")
        .1
        .split_once("\n});")
        .expect("the end of the improvement marker registry")
        .0;
    for improvement in crate::rules::Rules::embedded().improvements.keys() {
        assert!(
            markers.contains(&format!("\n  {}:", improvement.as_str())),
            "{improvement} has no deliberate browser tile marker"
        );
    }

    let renderer = EMBEDDED_INDEX
        .split_once("function drawImprovement(t, x, y) {")
        .expect("the improvement renderer")
        .1
        .split_once("\n// Every city drew")
        .expect("the end of the improvement renderer")
        .0;
    assert!(renderer.contains("const marker = IMPROVEMENT_MARKERS[imp] || \"unknown\";"));
    let marker_branch = renderer
        .find("} else if (marker !== \"unknown\") {")
        .expect("the named-marker branch");
    let anonymous_fallback = renderer
        .find("// Everything rarer still reads as a built installation")
        .expect("the anonymous fallback");
    assert!(
        marker_branch < anonymous_fallback,
        "known improvements must reach their marker before the generic fallback"
    );
    assert!(renderer.contains("paintImprovementMarker(marker, t, x, y, dir);"));
}

/// The pace a viewer picks is what a turn costs, so the seats' waits have
/// to add back up to it — at any player count, with minors on their
/// quarter beat. A per-seat pace made big games crawl at the same label.
#[test]
fn seat_waits_add_up_to_the_chosen_turn_pace() {
    for (majors, minors) in [(2, 0), (4, 4), (8, 12), (6, 3)] {
        for pace in [100, 200, 500, 1_000, 2_000, 5_000, 10_000] {
            let round = majors as u64 * seat_delay_ms(pace, majors, minors, false)
                + minors as u64 * seat_delay_ms(pace, majors, minors, true);
            // Each seat rounds to whole milliseconds; nothing beyond that.
            let allowed = (majors + minors) as u64 / 2 + pace / 100 + 1;
            let drift = round.abs_diff(pace);
            assert!(
                drift <= allowed,
                "{majors}+{minors} seats at {pace}ms spent {round}ms on a turn"
            );
        }
    }
    // Minors take a quarter of a major's slice, and unlimited never waits.
    assert_eq!(
        seat_delay_ms(1_000, 4, 4, false) / 4,
        seat_delay_ms(1_000, 4, 4, true)
    );
    assert_eq!(seat_delay_ms(0, 8, 12, false), 0);
}

#[test]
fn player_turn_frames_begin_at_blitz() {
    assert!(
        !publishes_player_turn_frames(0),
        "Lightning stays round-by-round"
    );
    assert!(!publishes_player_turn_frames(499));
    // 10 and 5 turns/s, the two caps the page offers above 2 turns/s.
    for pace in [100, 200] {
        assert!(
            !publishes_player_turn_frames(pace),
            "{pace}ms is faster than Blitz"
        );
    }
    for pace in [500, 1_000, 2_000, 5_000, 10_000, 60_000] {
        assert!(
            publishes_player_turn_frames(pace),
            "{pace}ms is Blitz or slower"
        );
    }
}

#[test]
fn lightning_fleet_leaves_a_tenth_of_the_cores_free() {
    assert_eq!(nine_tenths_of(1), 1);
    assert_eq!(nine_tenths_of(2), 1);
    assert_eq!(nine_tenths_of(4), 3);
    assert_eq!(nine_tenths_of(10), 9);
    assert_eq!(nine_tenths_of(16), 14);
    assert_eq!(nine_tenths_of(128), 115);
    for pace in [100, 200, 500, 1_000, 2_000, 5_000, 10_000, 60_000] {
        assert_eq!(
            simultaneous_jobs_for(pace),
            1,
            "{pace}ms spends wall clock on the budget, not on compute"
        );
    }
    assert!(simultaneous_jobs_for(0) >= 1);
}

/// The spectator's own step path, not only the driver underneath it: a
/// simultaneous world stepped with a Lightning-sized fleet must play
/// byte-for-byte the game the serial cycle plays, or a viewer changing
/// pace would change history.
#[test]
fn lightning_fleet_steps_the_same_simultaneous_game() {
    let mut params = current();
    params.spectate = true;
    params.num_players = 3;
    params.num_city_states = 2;
    params.width = 30;
    params.height = 20;
    params.seed = 20_260_807;
    params.turn_structure = TurnStructure::Simultaneous;
    let mut serial = Session::new(params.clone());
    let mut fleet = Session::new(params);
    fleet.simultaneous_jobs = 4;
    for _ in 0..3 {
        serial.step_quietly();
        fleet.step_quietly();
    }
    assert!(
        serial.game.turn > 1,
        "the serial reference must have advanced"
    );
    assert_eq!(
        serde_json::to_value(&serial.game).expect("a serializable world"),
        serde_json::to_value(&fleet.game).expect("a serializable world"),
        "the fleet must play the serial game exactly"
    );
}

/// The simulation already seats Civ-style: majors first, then
/// city-states, then its barbarian seat. At Blitz every one of those
/// `Session::step` boundaries must become a distinct frame, while
/// Lightning waits for the wrap. Capturing unit positions around the same
/// boundary proves a movement is present in the acting player's frame,
/// not deferred into the next civilization's paint.
#[test]
fn blitz_frames_follow_major_city_state_barbarian_turn_order() {
    let mut params = current();
    params.spectate = true;
    params.num_players = 3;
    params.num_city_states = 2;
    params.width = 30;
    params.height = 20;
    params.seed = 20_260_802;
    let mut session = Session::new(params);

    let expected: Vec<usize> = session
        .game
        .players
        .iter()
        .filter(|player| player.alive)
        .map(|player| player.id)
        .collect();
    let kinds: Vec<&str> = expected
        .iter()
        .map(|pid| {
            let player = &session.game.players[*pid];
            if !player.is_minor && !player.is_barbarian {
                "major"
            } else if player.is_minor && !player.is_barbarian {
                "city-state"
            } else {
                "barbarian"
            }
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "major",
            "major",
            "major",
            "city-state",
            "city-state",
            "barbarian"
        ],
        "the live roster itself must follow Civilization's phase order"
    );

    let opening_turn = session.game.turn;
    let mut seen = Vec::new();
    let mut sequence = 0;
    let mut frames = Vec::new();
    let mut movement_seen = false;
    while session.game.turn == opening_turn && !session.game.is_finished() {
        let acting = session.game.current;
        let positions = session
            .game
            .units
            .iter()
            .map(|(id, unit)| (*id, (unit.owner, unit.pos)))
            .collect::<std::collections::BTreeMap<_, _>>();
        let turn_before = session.game.turn;
        let finished_before = session.game.is_finished();
        let (stepped, _) = session.step();
        assert_eq!(stepped, acting);
        seen.push(stepped);

        assert!(spectator_step_completes_frame(
            500,
            turn_before,
            finished_before,
            &session.game,
        ));
        sequence += 1;
        frames.push(spectator_frame(&session.game, sequence));

        for (id, unit) in &session.game.units {
            if positions
                .get(id)
                .is_some_and(|(_, before)| *before != unit.pos)
            {
                assert_eq!(
                    unit.owner, acting,
                    "seat {acting}'s frame included another player's unit movement"
                );
                movement_seen = true;
            }
        }

        let lightning_boundary =
            spectator_step_completes_frame(0, turn_before, finished_before, &session.game);
        assert_eq!(
            lightning_boundary,
            session.game.turn != turn_before || session.game.is_finished(),
            "Lightning should publish only the round/result boundary"
        );
    }

    assert_eq!(seen, expected);
    assert!(
        frames
            .windows(2)
            .all(|pair| pair[1].sequence == pair[0].sequence + 1),
        "each completed seat must receive its own frame identity"
    );
    assert!(
        movement_seen,
        "the opening round exercised no unit movement"
    );
}

/// The setting is intentionally narrow: these are the exact choices on
/// the page, and no arbitrary browser request can turn a result into an
/// unbounded hold.
#[test]
fn between_game_countdown_is_limited_to_the_four_lobby_choices() {
    assert_eq!(BETWEEN_GAME_COUNTDOWN_OPTIONS_MS, [0, 3_000, 5_000, 10_000]);
    for value in BETWEEN_GAME_COUNTDOWN_OPTIONS_MS {
        assert_eq!(valid_between_game_countdown_ms(value), Some(value));
    }
    for value in [1, 2_999, 3_001, 7_000, 10_001] {
        assert_eq!(valid_between_game_countdown_ms(value), None);
    }

    let shared = shared_for(Session::new(current()));
    assert_eq!(
        final_countdown_ms(&shared),
        DEFAULT_BETWEEN_GAME_COUNTDOWN_MS
    );
    for value in BETWEEN_GAME_COUNTDOWN_OPTIONS_MS {
        shared
            .between_game_countdown_ms
            .store(value, Ordering::Relaxed);
        assert_eq!(final_countdown_ms(&shared), value);
    }

    assert!(EMBEDDED_INDEX.contains("id=\"between-game-countdown\""));
    assert!(EMBEDDED_INDEX.contains("<option value=\"0\">None</option>"));
    assert!(EMBEDDED_INDEX.contains("<option value=\"3000\">3s</option>"));
    // 5s carries the markup default to match the client's soft default
    // for ordinary Civ worlds; a battlefield swaps the soft choice to 3s.
    assert!(EMBEDDED_INDEX.contains("<option value=\"5000\" selected>5s</option>"));
    assert!(EMBEDDED_INDEX.contains("<option value=\"10000\">10s</option>"));
    assert!(EMBEDDED_INDEX.contains("const BETWEEN_GAME_COUNTDOWN_KEY"));
    assert!(EMBEDDED_INDEX.contains("betweenGameCountdownMs()"));
}

#[test]
fn generated_ai_names_are_unique_and_follow_their_strategy() {
    let science: Vec<String> = (0..12)
        .map(|pid| generated_ai_name(42, pid, Some("science")))
        .collect();
    let unique: std::collections::BTreeSet<&str> =
        science.iter().map(|name| name.as_str()).collect();
    assert_eq!(unique.len(), science.len());
    assert!(science
        .iter()
        .all(|name| ["Quantum", "Stellar", "Orbital", "Theory"]
            .iter()
            .any(|prefix| name.starts_with(prefix))));
    assert_ne!(
        generated_ai_name(42, 0, Some("science")),
        generated_ai_name(42, 0, Some("conquest"))
    );
    assert!(generated_ai_name(42, 0, None).starts_with("Resolute"));
}

#[test]
fn a_mid_turn_victory_is_a_distinct_spectator_frame() {
    let playing = SpectatorFrame {
        seed: 41,
        turn: 7,
        finished: false,
        sequence: 0,
    };
    let won = SpectatorFrame {
        seed: 41,
        turn: 7,
        finished: true,
        sequence: 0,
    };
    assert_ne!(playing, won);
    assert_eq!(held_frame("41:7"), Some(playing));
    assert_eq!(held_frame("41:7:0"), Some(playing));
    assert_eq!(held_frame("41:7:1"), Some(won));
    assert_eq!(
        held_frame("41:7:0:23"),
        Some(SpectatorFrame {
            sequence: 23,
            ..playing
        })
    );
    assert_eq!(held_frame("41:7:maybe"), None);
}

#[test]
fn a_draw_is_a_finished_spectator_frame_without_a_winner() {
    let mut game = Session::new(current()).game;
    game.turn = 51;
    game.victory_type = Some(crate::game::DRAW_RESULT.to_string());
    assert!(game.winner.is_none());
    let frame = spectator_frame(&game, 9);
    assert!(frame.finished);
    assert!(spectator_step_completes_frame(0, game.turn, false, &game));
}

#[test]
fn a_mid_turn_victory_wakes_the_waiting_state_request_immediately() {
    let mut session = Session::new(current());
    session.game.turn = 7;
    session.game.winner = None;
    let seed = session.game.seed;
    let shared = Arc::new(Shared {
        panes: Default::default(),
        current_seed: AtomicU64::new(seed),
        supervisor_request: Mutex::new(None),
        live_params: Mutex::new(session.params.clone()),
        next_game_params: Mutex::new(session.take_resumed_next_game_params()),
        match_series: Mutex::new(None),
        session: Mutex::new(session),
        pace_ms: AtomicU64::new(0),
        between_game_countdown_ms: AtomicU64::new(DEFAULT_BETWEEN_GAME_COUNTDOWN_MS),
        finale_rearm: AtomicBool::new(false),
        finale_hold: AtomicU64::new(0),
        paused: AtomicBool::new(false),
        restart_in: AtomicU64::new(u64::MAX),
        turn_us: AtomicU64::new(0),
        turn_compute_us: AtomicU64::new(0),
        frame_sequence: AtomicU64::new(0),
        world_epoch: AtomicU64::new(0),
        frame_delivery: Mutex::new(FrameDelivery::default()),
        frame_painted: Condvar::new(),
        simulation_frame_gate: Mutex::new(()),
        latest: Mutex::new(None),
        turn_ready: Condvar::new(),
    });
    let playing = SpectatorFrame {
        seed,
        turn: 7,
        finished: false,
        sequence: 0,
    };
    let won = SpectatorFrame {
        finished: true,
        ..playing
    };
    let (sent, received) = mpsc::channel();
    let waiter = shared.clone();
    let started = Instant::now();
    std::thread::spawn(move || {
        waiter.wait_for_next_turn(Some(playing));
        sent.send(started.elapsed()).unwrap();
    });

    std::thread::sleep(Duration::from_millis(40));
    shared.session.lock().unwrap().game.winner = Some(0);
    shared.note_turn_ready(won);

    let elapsed = received
        .recv_timeout(Duration::from_millis(300))
        .expect("the terminal frame should wake the long poll");
    assert!(
        elapsed < Duration::from_millis(250),
        "terminal state waited for the {:?} long-poll cap: {elapsed:?}",
        STATE_LONG_POLL
    );
}

#[test]
fn every_turn_waits_for_its_frame_only_while_a_viewer_is_active() {
    let now = Instant::now();
    let turn_7 = SpectatorFrame {
        seed: 41,
        turn: 7,
        finished: false,
        sequence: 7,
    };
    let turn_8 = SpectatorFrame {
        seed: 41,
        turn: 8,
        finished: false,
        sequence: 8,
    };
    let next_world = SpectatorFrame {
        seed: 42,
        turn: 7,
        finished: false,
        sequence: 0,
    };
    let final_turn_7 = SpectatorFrame {
        finished: true,
        ..turn_7
    };
    let mut delivery = FrameDelivery::default();

    assert_eq!(delivery.wait_remaining(turn_7, now), None);

    delivery.viewer_request("one", None, now);
    assert_eq!(delivery.wait_remaining(turn_7, now), Some(VIEWER_ACTIVE));

    delivery.frame_delivered("one", turn_7, now + Duration::from_millis(20));
    assert!(
        delivery.wait_remaining(turn_7, now).is_some(),
        "delivery to a socket is not a painted frame"
    );
    delivery.viewer_request("one", Some(turn_7), now + Duration::from_millis(40));
    assert_eq!(delivery.wait_remaining(turn_7, now), None);
    assert!(delivery.wait_remaining(turn_8, now).is_some());
    assert!(delivery.wait_remaining(next_world, now).is_some());
    assert!(delivery.wait_remaining(final_turn_7, now).is_some());

    assert_eq!(
        delivery.wait_remaining(turn_8, now + Duration::from_millis(40) + VIEWER_ACTIVE),
        None
    );
    assert_eq!(
        delivery.wait_remaining(turn_8, now + VIEWER_ACTIVE + Duration::from_millis(41)),
        None
    );
}

/// The live mirror publishes each Civilization VI turn by `POST /load`, and
/// the page parked on the turn it holds must wake for it then, not when its
/// one-second long-poll cap runs out: the Firaxis game waits on that page.
#[test]
fn an_uploaded_board_wakes_the_page_waiting_for_the_next_turn() {
    let port = exhibition(20_261_031);
    http_post(port, "/pace", "{\"paused\":true}").expect("pause the exhibition");
    let read = |target: &str| -> Value {
        serde_json::from_str(&http_get(port, target).expect("a state")).expect("state is JSON")
    };
    let save = http_get(port, "/save").expect("a save of the opening");
    http_post(port, "/step", "{\"count\":8}").expect("step the game on");
    let held = read("/state?painted=&viewer=mirror");
    let waiting = next_painted_state("mirror", &held);
    let page = std::thread::spawn(move || {
        let asked = Instant::now();
        let body = http_get(port, &waiting).expect("the next board");
        (asked.elapsed(), body)
    });
    std::thread::sleep(Duration::from_millis(150));
    let loaded: Value =
        serde_json::from_str(&http_post(port, "/load", &save).expect("load the board"))
            .expect("load answers JSON");
    assert!(loaded["error"].is_null(), "{}", loaded["error"]);
    let (waited, body) = page.join().expect("the page thread");
    let next: Value = serde_json::from_str(&body).expect("state is JSON");
    assert_ne!(
        next["turn"], held["turn"],
        "the page was handed the loaded board"
    );
    assert!(
        waited < Duration::from_millis(700),
        "the page waited {waited:?} for a board loaded 150 ms after it asked"
    );
}

/// A live mirror publishes every board at sequence 0, so the audit's painted
/// frame must be the furthest TURN any page drew: the live game waits on it,
/// and a second tab that stopped painting must not hold it back.
#[test]
fn a_mirror_reports_the_furthest_painted_turn_of_any_page() {
    let now = Instant::now();
    let mirror = |turn| SpectatorFrame {
        seed: 1,
        turn,
        finished: false,
        sequence: 0,
    };
    let mut delivery = FrameDelivery::default();
    assert_eq!(delivery.furthest_painted(), None);
    // "zz" sorts last: it used to win every tie whatever it had drawn.
    for (viewer, turn) in [("aa", 41), ("zz", 37)] {
        delivery.viewer_request(viewer, None, now);
        delivery.frame_delivered(viewer, mirror(turn), now);
        delivery.viewer_request(viewer, Some(mirror(turn)), now);
    }
    assert_eq!(
        delivery.furthest_painted().map(|frame| frame.turn),
        Some(41)
    );
}

/// Two tabs on one exhibition are two promises, not one. The gate used to
/// keep a single delivery cursor, so either page satisfying it released the
/// turn and they took alternate ones — each seeing half the game while the
/// audit, reading that same cursor, called it perfect.
#[test]
fn every_viewer_is_owed_the_turn_not_whichever_asks_first() {
    let now = Instant::now();
    let turn_7 = SpectatorFrame {
        seed: 41,
        turn: 7,
        finished: false,
        sequence: 7,
    };
    let mut delivery = FrameDelivery::default();

    delivery.viewer_request("one", None, now);
    delivery.viewer_request("two", None, now);

    delivery.frame_delivered("one", turn_7, now);
    assert!(
        delivery.wait_remaining(turn_7, now).is_some(),
        "neither delivered snapshot has been painted yet"
    );
    delivery.frame_delivered("two", turn_7, now);
    assert!(
        delivery.wait_remaining(turn_7, now).is_some(),
        "both sockets have the turn, but neither screen has acknowledged it"
    );
    delivery.viewer_request("one", Some(turn_7), now);
    assert!(
        delivery.wait_remaining(turn_7, now).is_some(),
        "the second tab has not painted this turn yet"
    );
    delivery.viewer_request("two", Some(turn_7), now);
    assert_eq!(delivery.wait_remaining(turn_7, now), None);

    // And a tab that closes stops holding turns open once it goes stale,
    // rather than costing the exhibition a wait for a page nobody has.
    let later = now + VIEWER_ACTIVE + Duration::from_millis(1);
    let turn_8 = SpectatorFrame {
        seed: 41,
        turn: 8,
        finished: false,
        sequence: 8,
    };
    delivery.viewer_request("one", None, later);
    delivery.frame_delivered("one", turn_8, later);
    delivery.viewer_request("one", Some(turn_8), later);
    assert_eq!(delivery.wait_remaining(turn_8, later), None);
    assert_eq!(delivery.seats.len(), 1, "the departed tab was retired");
}

#[test]
fn only_the_exact_delivered_snapshot_can_acknowledge_a_complete_frame() {
    let now = Instant::now();
    let turn_7 = SpectatorFrame {
        seed: 41,
        turn: 7,
        finished: false,
        sequence: 7,
    };
    let turn_8 = SpectatorFrame {
        seed: 41,
        turn: 8,
        finished: false,
        sequence: 8,
    };
    let other_world = SpectatorFrame {
        seed: 42,
        turn: 7,
        finished: false,
        sequence: 0,
    };
    let mut delivery = FrameDelivery::default();

    delivery.viewer_request("one", None, now);
    delivery.frame_delivered("one", turn_7, now);

    delivery.viewer_request("one", Some(turn_8), now);
    delivery.viewer_request("one", Some(other_world), now);
    assert_eq!(delivery.seats["one"].painted, None);
    assert!(delivery.wait_remaining(turn_7, now).is_some());

    delivery.viewer_request("one", Some(turn_7), now);
    assert_eq!(delivery.seats["one"].painted, Some(turn_7));
    assert_eq!(delivery.wait_remaining(turn_7, now), None);
}

/// A batch of `n` turns answers with one state, so `n - 1` of them were
/// played where no page could draw them.
///
/// This is arithmetic on the response, not an inference about a viewer:
/// whatever the browser does with the state it gets, the turns that never
/// became a state cannot be drawn by anybody. One turn per request is the
/// only shape that costs nothing.
#[test]
fn a_batch_of_turns_answers_with_one_state_and_owes_the_rest() {
    let mut delivery = FrameDelivery::default();

    // The shape the browser is supposed to use.
    for _ in 0..5 {
        delivery.turns_simulated_without_a_frame(1);
    }
    assert_eq!(
        delivery.missed, 0,
        "one turn per response is one frame each"
    );
    assert_eq!(delivery.autoplayed, 5);

    // The shape that lost them: ten turns, one state.
    delivery.turns_simulated_without_a_frame(10);
    assert_eq!(delivery.missed, 9, "nine of the ten turns had no state");
    assert_eq!(delivery.autoplayed, 15);

    // A request that ran out of game played nothing and owes nothing.
    delivery.turns_simulated_without_a_frame(0);
    assert_eq!(delivery.missed, 9);
    assert_eq!(delivery.autoplayed, 15);
}

/// `/status` is the spectator supervisor's poll document, and the fields
/// it publishes are a cross-language contract.
/// `tools/spectator_supervisor.py` resolves its progress marker, nudge
/// check, play-on detection, seat takeover and successor identity entirely
/// from this response, and `StatusDocumentContractTests` pins the Python
/// half of that against a fixture. A fixture cannot notice a field going
/// missing on this side, so this is the half that does: drop one of these
/// and the supervisor silently stops recognising a paused game, a world
/// asked for one more turn, or a successor process.
#[test]
fn status_carries_every_field_the_supervisor_polls() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_807;
    std::thread::spawn(move || super::serve_with_game(port, false, params, None, false));

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    let status: Value =
        serde_json::from_str(&http_get(port, "/status").expect("status")).expect("status is JSON");
    for field in [
        "seed",
        "turn",
        "current",
        "winner",
        "finished",
        "victory_type",
        "spectate",
        "spectator_paused",
        "server_instance",
        "decided",
    ] {
        assert!(
            status.get(field).is_some(),
            "/status dropped `{field}`, which the supervisor's poll loop reads: {status}"
        );
    }
    assert_eq!(status["seed"], json!(20_260_807));
    assert_eq!(status["server_instance"], json!(std::process::id()));
    assert_eq!(status["spectator_paused"], json!(false));
    assert_eq!(status["decided"], Value::Null);
    assert_eq!(status["protocol"], json!(crate::protocol::PROTOCOL_NAME));
    assert_eq!(
        status["protocol_version"],
        json!(crate::protocol::PROTOCOL_VERSION)
    );
    let refused: Value = serde_json::from_str(
        &http_post(
            port,
            "/action",
            &json!({"protocol_version": crate::protocol::PROTOCOL_VERSION + 1}).to_string(),
        )
        .expect("future protocol request response"),
    )
    .expect("future protocol request is JSON");
    assert!(
        refused["error"]
            .as_str()
            .is_some_and(|error| error.contains("protocol_version")),
        "{refused}"
    );
    let save: Value =
        serde_json::from_str(&http_get(port, "/save").expect("versioned save response"))
            .expect("save is JSON");
    assert_eq!(save["format"], json!("civvis.save"));
    assert_eq!(
        save["save_format_version"],
        json!(crate::protocol::SAVE_FORMAT_VERSION)
    );
    assert_eq!(save["game"]["seed"], json!(20_260_807));
}

/// `/status` has to be able to see auto-play, which it could not.
///
/// `frames_missed` is built out of the gaps between a viewer's
/// `/state?painted=` acknowledgements. A single-player page advances over
/// `POST /autoplay` and sends none, and the exhibition stepper does not
/// touch a game somebody is playing — so auto-play could drop nine turns
/// in ten and every number on the audit still read clean. That is why this
/// went unnoticed for as long as it did, so the audit is what gets the
/// test: one turn per request must cost nothing, a batch must be charged
/// for what it swallowed, and a retried request must not be charged twice.
#[test]
fn the_audit_can_see_the_turns_auto_play_never_shows() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.num_players = 3;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_726;
    assert!(!params.spectate, "auto-play is the human-game path");
    std::thread::spawn(move || super::serve_with_game(port, false, params, None, false));

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(
            Instant::now() < deadline,
            "single-player server never came up"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let audit = |port| -> Value {
        serde_json::from_str(&http_get(port, "/status").expect("status")).expect("status JSON")
    };
    let ask = |turns: u32, id: &str| {
        json!({
            "turns": turns,
            "strategy": "basic",
            "request_id": id,
            "seed": 20_260_726,
            "server_instance": std::process::id(),
        })
        .to_string()
    };

    assert_eq!(
        audit(port)["autoplay_turns"],
        json!(0),
        "nothing has been auto-played yet, and that is a different claim from a clean run"
    );

    // The shape the browser uses: one turn, one state, one frame.
    for n in 1..=5 {
        let body = ask(1, &format!("viewer-1-autoplay-{n}"));
        let played: Value =
            serde_json::from_str(&http_post(port, "/autoplay", &body).expect("a response"))
                .expect("response is JSON");
        assert_eq!(
            played["autoplayed"],
            json!(1),
            "request {n} played one turn"
        );
    }
    let clean = audit(port);
    assert_eq!(clean["autoplay_turns"], json!(5));
    assert_eq!(
        clean["frames_missed"],
        json!(0),
        "five turns arrived as five states and none of them was owed a frame"
    );

    // The shape that lost them. Nine of these ten turns are simulated into
    // a state that is thrown away before it is ever serialised.
    let batch = ask(10, "viewer-1-autoplay-batch");
    let swallowed: Value =
        serde_json::from_str(&http_post(port, "/autoplay", &batch).expect("batch response"))
            .expect("batch response is JSON");
    assert_eq!(swallowed["autoplayed"], json!(10));
    let charged = audit(port);
    assert_eq!(charged["autoplay_turns"], json!(15));
    assert_eq!(
        charged["frames_missed"],
        json!(9),
        "a ten-turn batch answers with one state, so nine turns had none"
    );

    // A dropped response is replayed from `last_autoplay_request` without
    // simulating anything, so the retry arm must not be charged.
    let retry: Value =
        serde_json::from_str(&http_post(port, "/autoplay", &batch).expect("retry response"))
            .expect("retry response is JSON");
    assert_eq!(
        retry["turn"], swallowed["turn"],
        "the retry replayed the batch"
    );
    let after_retry = audit(port);
    assert_eq!(
        after_retry["autoplay_turns"],
        json!(15),
        "the retry played no turns, so it owes none"
    );
    assert_eq!(after_retry["frames_missed"], json!(9));
}

/// Each viewer's misses are its own. One page catching every turn does not
/// cover for another that is dropping them.
#[test]
fn misses_are_counted_against_the_viewer_that_missed_them() {
    let world = |turn| {
        Some(SpectatorFrame {
            seed: 41,
            turn,
            finished: false,
            sequence: turn as u64,
        })
    };
    let mut now = Instant::now();
    let beat = Duration::from_millis(50);
    let mut delivery = FrameDelivery::default();

    for turn in 7..=10 {
        now += beat;
        let steady = world(turn);
        let skipping = world(7 + (turn - 7) * 3);
        delivery.frame_delivered("steady", steady.unwrap(), now);
        delivery.viewer_request("steady", steady, now);
        delivery.frame_delivered("skipping", skipping.unwrap(), now);
        delivery.viewer_request("skipping", skipping, now);
    }
    let seat = |id: &str| delivery.seats[id].missed;
    assert_eq!(seat("steady"), 0);
    assert_eq!(seat("skipping"), 6); // three turns lost, three times over
}

/// A frame written to a socket is not yet a frame anybody saw. The page
/// reports the turn it painted, so turns that went by undrawn are counted
/// rather than assumed not to exist.
#[test]
fn painting_reports_count_the_turns_no_viewer_ever_drew() {
    let world = |turn| {
        Some(SpectatorFrame {
            seed: 41,
            turn,
            finished: false,
            sequence: turn as u64,
        })
    };
    let mut now = Instant::now();
    let mut poll = |delivery: &mut FrameDelivery, painted, after: Duration| {
        now += after;
        if let Some(frame) = painted {
            delivery.frame_delivered("tab", frame, now);
        }
        delivery.viewer_request("tab", painted, now);
    };
    let mut delivery = FrameDelivery::default();
    let beat = Duration::from_millis(300);
    let missed = |delivery: &FrameDelivery| delivery.missed;

    poll(&mut delivery, world(7), beat);
    assert_eq!(missed(&delivery), 0); // nothing to compare the first against

    poll(&mut delivery, world(8), beat);
    assert_eq!(missed(&delivery), 0);

    poll(&mut delivery, world(12), beat);
    assert_eq!(missed(&delivery), 3); // 9, 10 and 11 were simulated unseen

    // A viewer that left is owed nothing while it is gone. The exhibition
    // is meant to run flat out unattended, and a tab that closes, reloads
    // onto a swapped binary, or sits through a game boundary comes back to
    // a later turn through no fault of the gate.
    poll(&mut delivery, world(400), VIEWER_ACTIVE + beat);
    assert_eq!(missed(&delivery), 3);
    poll(&mut delivery, world(401), beat);
    assert_eq!(missed(&delivery), 3);

    // A different world starts the count over too: seeds are unordered and
    // the turns before it belonged to another game. Nor is a repeated turn
    // a miss — the page redraws the same turn whenever it polls twice
    // inside one.
    poll(
        &mut delivery,
        Some(SpectatorFrame {
            seed: 42,
            turn: 40,
            finished: false,
            sequence: 40,
        }),
        beat,
    );
    poll(
        &mut delivery,
        Some(SpectatorFrame {
            seed: 42,
            turn: 40,
            finished: false,
            sequence: 40,
        }),
        beat,
    );
    poll(
        &mut delivery,
        Some(SpectatorFrame {
            seed: 42,
            turn: 41,
            finished: false,
            sequence: 41,
        }),
        beat,
    );
    assert_eq!(missed(&delivery), 3);
}

#[test]
fn audit_counts_a_missing_player_frame_inside_one_turn() {
    let now = Instant::now();
    let first = SpectatorFrame {
        seed: 41,
        turn: 12,
        finished: false,
        sequence: 40,
    };
    let third = SpectatorFrame {
        sequence: 42,
        ..first
    };
    let mut delivery = FrameDelivery::default();
    delivery.frame_delivered("tab", first, now);
    delivery.viewer_request("tab", Some(first), now);
    delivery.frame_delivered("tab", third, now + Duration::from_millis(50));
    delivery.viewer_request("tab", Some(third), now + Duration::from_millis(50));
    assert_eq!(delivery.missed, 1, "sequence 41 was never painted");
}

/// Only a page that paints holds the simulation to a turn. The keeper's
/// refresh check reads `/state` as well, and a reader that draws nothing
/// must not drag the exhibition down to its own polling cadence.
#[test]
fn only_a_request_that_reports_painting_is_a_viewer() {
    assert_eq!(query_value("/state", "painted"), None);
    assert_eq!(query_value("/state?instance=9232", "painted"), None);
    // A page that has painted nothing yet is still a viewer.
    assert_eq!(query_value("/state?painted=", "painted"), Some(""));
    assert_eq!(
        query_value("/state?painted=17&world=41", "painted"),
        Some("17")
    );
    assert_eq!(
        query_value("/state?painted=17&world=41", "world"),
        Some("41")
    );
    assert_eq!(query_value("/state?painted=17", "world"), None);
    // A key is a whole key, not a prefix of the next one along.
    assert_eq!(query_value("/state?painted_at=17", "painted"), None);
}

fn http(port: u16, request: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .ok()?;
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
}

fn http_get(port: u16, target: &str) -> Option<String> {
    http(
        port,
        &format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"),
    )
}

fn http_post(port: u16, target: &str, body: &str) -> Option<String> {
    http(
        port,
        &format!(
            "POST {target} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    )
}

fn next_painted_state(viewer: &str, state: &Value) -> String {
    let seed = state["seed"].as_u64().expect("a world");
    let turn = state["turn"].as_u64().expect("a turn");
    let finished = u8::from(state["finished"].as_bool().unwrap_or(false));
    let frame = state["frame_sequence"].as_u64().expect("a frame sequence");
    format!(
        "/state?painted={turn}&world={seed}&finished={finished}&frame={frame}\
             &viewer={viewer}&have={seed}:{turn}:{finished}:{frame}"
    )
}

/// The promise itself, end to end, against a real server over a real
/// socket. A page that paints slower than the turn budget is the case that
/// used to lose turns silently — five of twenty-eight on the default pace
/// when the paint took 1.2s — so the viewer here is deliberately slower
/// than the pace it asks for. Every turn the server simulated has to have
/// arrived in some response, and the server has to agree that it did.
#[test]
fn a_viewer_slower_than_the_pace_still_sees_every_turn() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 3;
    params.num_city_states = 1;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_725;
    std::thread::spawn(move || serve_at_two_turns_a_second(port, params));

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "spectator server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    http_post(port, "/pace", "{\"ms\":40}").expect("set the turn pace");

    // The browser's loop at its worst: one request in flight at a time,
    // and a paint that costs twice what the whole turn was budgeted. Only
    // that ratio is the scenario; the absolute numbers are as small as
    // stays clearly above scheduler jitter, because this loop is pure
    // wall-clock and once ran 24 x 250ms — the slowest test in the suite.
    let mut seen: Vec<u32> = Vec::new();
    let mut painted: Option<Value> = None;
    for _ in 0..24 {
        let target = match painted.as_ref() {
            None => "/state?painted=&viewer=slow-paint".to_string(),
            Some(state) => next_painted_state("slow-paint", state),
        };
        let body = http_get(port, &target).expect("a state to draw");
        let state: Value = serde_json::from_str(&body).expect("state is JSON");
        let turn = state["turn"].as_u64().expect("a turn") as u32;
        std::thread::sleep(Duration::from_millis(80)); // the paint
        seen.push(turn);
        painted = Some(state);
    }
    if let Some(state) = painted.as_ref() {
        http_get(port, &next_painted_state("slow-paint", state));
    }
    http_post(port, "/pace", "{\"paused\":true}"); // stop stepping this game

    let (first, last) = (seen[0], *seen.last().unwrap());
    assert!(
        last >= first + 4,
        "the exhibition never moved, so nothing was tested: {seen:?}"
    );
    let missed: Vec<u32> = (first..=last).filter(|turn| !seen.contains(turn)).collect();
    assert!(
        missed.is_empty(),
        "turns simulated but never sent to the viewer: {missed:?} out of {seen:?}"
    );

    let status: Value =
        serde_json::from_str(&http_get(port, "/status").expect("status")).expect("status is JSON");
    assert_eq!(status["frames_missed"], json!(0));
    assert_eq!(status["frames_painted"], json!(last));
}

/// A restart puts a new page in front of a new world, and that page's
/// opening `/state?painted=` is the whole of how it gets there. It must
/// not be made to wait on somebody else's paint.
///
/// The stepper used to hold the frame gate across `wait_for_turn_frame`,
/// and seating a viewer needs that same gate — so an arriving page was
/// locked out for exactly as long as whoever was already watching took to
/// draw. Measured on a recorded 74x46 six-player profile, that was 4.5s of
/// veil on every restart against 0.05s once the wait moved outside the gate.
/// Worse, the restarting page gave up at its own timeout and retried,
/// seating itself as a viewer owed a frame it then never painted, and the
/// successor stopped stepping altogether: 0 turns in 25 seconds.
#[test]
fn an_arriving_page_is_not_held_up_by_another_viewers_paint() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 3;
    params.num_city_states = 1;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_727;
    std::thread::spawn(move || serve_at_two_turns_a_second(port, params));

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "spectator server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }

    // Somebody is already watching, and drawing slowly. The stepper owes
    // this viewer every turn and will wait for it; the question is only
    // whether it waits with the door held shut behind it.
    // The paint below and the arrival bound in the loop are a matched
    // pair: a lock-out makes an arrival wait for the whole paint, so the
    // bound must sit well under the paint (2.4x here, as it always was)
    // while staying far above an uncontended read. Scaled from 1500/600ms
    // — which made this the suite's slowest test at 19s of wall clock —
    // to 600/250ms, which detects the same regression.
    let watcher = std::thread::spawn(move || {
        let mut painted: Option<Value> = None;
        for _ in 0..6 {
            let target = match painted.as_ref() {
                None => "/state?painted=&viewer=watcher".to_string(),
                Some(state) => next_painted_state("watcher", state),
            };
            let Some(body) = http_get(port, &target) else {
                return;
            };
            let state: Value = serde_json::from_str(&body).expect("state is JSON");
            std::thread::sleep(Duration::from_millis(600)); // the paint
            painted = Some(state);
        }
    });
    std::thread::sleep(Duration::from_millis(300)); // let it take its seat

    // Each arrival is a distinct page, exactly as a reload or a restart is.
    // Asked repeatedly, because a lock-out is a race and one lucky read
    // proves nothing.
    for attempt in 1..=5 {
        let started = Instant::now();
        let body = http_get(port, &format!("/state?painted=&viewer=arriving-{attempt}"))
            .unwrap_or_else(|| panic!("arrival {attempt}: the opening state never arrived"));
        let elapsed = started.elapsed();
        let state: Value = serde_json::from_str(&body)
            .unwrap_or_else(|e| panic!("arrival {attempt}: opening state is not JSON: {e}"));
        assert!(
            state["turn"].is_number(),
            "arrival {attempt}: the opening state carries no turn"
        );
        assert!(
            elapsed < Duration::from_millis(250),
            "arrival {attempt} waited {elapsed:?} for its first frame while another \
                 viewer was painting, and a restart shows a veil for every bit of that"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    http_post(port, "/pace", "{\"paused\":true}"); // stop stepping this game
    let _ = watcher.join();
}

/// The operator's requirement is a simulation gate, not merely an audit after
/// the fact. Once a turn has reached the socket, the game must remain on
/// that turn until the viewer reports that the complete frame rendered.
#[test]
fn simulation_cannot_advance_from_delivery_without_a_paint_acknowledgement() {
    let port = exhibition(20_260_729);
    http_post(port, "/pace", "{\"paused\":true}").expect("pause before attaching");
    std::thread::sleep(Duration::from_millis(300));

    let first: Value = serde_json::from_str(
        &http_get(port, "/state?painted=&viewer=paint-gate").expect("a state to draw"),
    )
    .expect("state is JSON");
    let seed = first["seed"].as_u64().expect("a world");
    let turn = first["turn"].as_u64().expect("a turn") as u32;
    let frame = first["frame_sequence"].as_u64().expect("a frame sequence");
    http_post(port, "/pace", "{\"ms\":0,\"paused\":false}").expect("set unlimited pace");

    // The response has been delivered, but the test viewer deliberately
    // has not claimed to paint it. Unlimited pace must still stay put.
    std::thread::sleep(Duration::from_millis(300));
    let waiting: Value =
        serde_json::from_str(&http_get(port, "/status").expect("status")).expect("status JSON");
    assert_eq!(
        waiting["turn"],
        json!(turn),
        "the simulation advanced on socket delivery instead of complete paint"
    );

    // The next browser poll is the acknowledgement. It also asks for the
    // next turn, which must now be exactly one turn later because that new
    // turn is itself gated until another complete-frame acknowledgement.
    let next: Value = serde_json::from_str(
        &http_get(
            port,
            &format!(
                "/state?painted={turn}&world={seed}&finished=0&frame={frame}\
                     &viewer=paint-gate&have={seed}:{turn}:0:{frame}"
            ),
        )
        .expect("the next state"),
    )
    .expect("state is JSON");
    assert_eq!(next["turn"], json!(turn + 1));
    http_post(port, "/pace", "{\"paused\":true}");
}

/// Pressing Restart must not leave the stepper waiting on the world it
/// replaced.
///
/// The stepper holds every finished frame until each attached page has
/// painted it. `/new` needs only the session lock, so at Lightning it lands
/// inside that wait as often as not, and the page then paints the *new*
/// world — which is not the frame the stepper asked about. Asking again
/// every second kept that page attached, so the wait never ended and the
/// restarted world sat on turn 1 for as long as the tab stayed open.
/// Measured against a native server and the real page before this: 0 turns
/// in 40 seconds, on a new seed and on a replay of the same seed alike.
///
/// Both are played here, because only a new seed could be told apart from
/// the old world by its frame; a replay needs the world itself counted.
#[test]
fn a_restart_does_not_leave_the_stepper_waiting_on_the_replaced_world() {
    for (first_seed, replay) in [(20_261_111_u64, false), (20_261_113, true)] {
        let port = exhibition(first_seed);
        let viewer = "restarting-page";
        http_post(port, "/pace", "{\"paused\":true}").expect("pause before attaching");
        std::thread::sleep(Duration::from_millis(300));
        let first: Value = serde_json::from_str(
            &http_get(port, &format!("/state?painted=&viewer={viewer}")).expect("a first state"),
        )
        .expect("state is JSON");
        http_post(port, "/pace", "{\"ms\":0,\"paused\":false}").expect("set unlimited pace");

        // Acknowledge the first frame and take the one after it — then never
        // say that one was painted. The stepper is now holding it for this
        // page, which is where a restart pressed at Lightning finds it.
        let held: Value = serde_json::from_str(
            &http_get(port, &next_painted_state(viewer, &first)).expect("the next state"),
        )
        .expect("state is JSON");
        assert_eq!(
            held["turn"].as_u64(),
            first["turn"].as_u64().map(|turn| turn + 1),
            "the stepper should be one frame ahead of what this page has painted"
        );

        let seed = if replay { first_seed } else { first_seed + 1 };
        let fresh: Value = serde_json::from_str(
            &http_post(
                port,
                "/new",
                &json!({"seed": seed, "force": true, "paused": false}).to_string(),
            )
            .expect("the restart is answered"),
        )
        .expect("the new world is JSON");
        assert_eq!(fresh["error"], Value::Null);
        assert_eq!(fresh["seed"], json!(seed));
        assert_eq!(fresh["turn"], json!(1));

        // What the page does next. It has painted the reply to `/new`, its
        // tile base is still the old world's, and the first answer is the
        // new world whole.
        let opening: Value = serde_json::from_str(
            &http_get(
                port,
                &format!(
                    "/state?painted=1&world={seed}&finished=0&frame={}&viewer={viewer}\
                         &have={}:{}:0:{}",
                    fresh["frame_sequence"], held["seed"], held["turn"], held["frame_sequence"],
                ),
            )
            .expect("the new world's opening state"),
        )
        .expect("state is JSON");
        assert_eq!(opening["seed"], json!(seed));
        assert_eq!(opening["turn"], json!(1));

        // Then it acknowledges that frame and asks for the one after it. A
        // stepper still parked on the old world answers with turn 1 again
        // when the long poll gives up; a free one has played turn 2.
        let next: Value = serde_json::from_str(
            &http_get(port, &next_painted_state(viewer, &opening)).expect("the turn after it"),
        )
        .expect("state is JSON");
        assert_eq!(next["seed"], json!(seed));
        assert_eq!(
            next["turn"],
            json!(2),
            "the restarted world never left its opening turn (replay of the same seed: {replay})"
        );
        http_post(port, "/pace", "{\"paused\":true}");
    }
}

/// The socket path, not only the helper that decides its policy: at Blitz
/// each response is the state immediately after the seat named by the
/// preceding response's `current` field acted. The sequence advances by
/// one, player ids advance in the roster's Civ-style order, and any unit
/// that changed position belongs to that acting seat.
#[test]
fn blitz_server_posts_each_players_completed_turn() {
    let port = exhibition(20_260_802);
    http_post(port, "/pace", "{\"paused\":true}").expect("pause before attaching");
    std::thread::sleep(Duration::from_millis(200));
    let mut state: Value = serde_json::from_str(
        &http_get(port, "/state?painted=&viewer=player-turns").expect("opening frame"),
    )
    .expect("state is JSON");
    let living: Vec<usize> = state["players"]
        .as_array()
        .expect("players")
        .iter()
        .filter(|player| player["alive"].as_bool().unwrap_or(false))
        .map(|player| player["id"].as_u64().expect("player id") as usize)
        .collect();
    assert!(
        living.len() >= 5,
        "the exhibition roster is too small: {living:?}"
    );
    http_post(port, "/pace", "{\"ms\":500,\"paused\":false}").expect("run at Blitz");

    let mut movement_seen = false;
    for _ in 0..living.len() * 2 {
        let acting = state["current"].as_u64().expect("acting player") as usize;
        let sequence = state["frame_sequence"].as_u64().expect("frame sequence");
        let positions = state["units"]
            .as_array()
            .expect("units")
            .iter()
            .filter_map(|unit| {
                Some((
                    unit["id"].as_u64()?,
                    (unit["owner"].as_u64()? as usize, unit["pos"].clone()),
                ))
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        let next: Value = serde_json::from_str(
            &http_get(port, &next_painted_state("player-turns", &state))
                .expect("the next player-turn frame"),
        )
        .expect("state is JSON");
        assert_eq!(
            next["frame_sequence"],
            json!(sequence + 1),
            "one Blitz seat must produce exactly one new frame"
        );
        let at = living
            .iter()
            .position(|pid| *pid == acting)
            .expect("living seat");
        let expected_next = living[(at + 1) % living.len()];
        assert_eq!(
            next["current"],
            json!(expected_next),
            "the frame after player {acting} skipped or reordered a seat"
        );
        for unit in next["units"].as_array().expect("units") {
            let Some(id) = unit["id"].as_u64() else {
                continue;
            };
            if positions
                .get(&id)
                .is_some_and(|(_, before)| *before != unit["pos"])
            {
                assert_eq!(
                    unit["owner"],
                    json!(acting),
                    "player {acting}'s frame moved another player's unit"
                );
                movement_seen = true;
            }
        }
        state = next;
    }
    http_post(port, "/pace", "{\"paused\":true}");
    assert!(movement_seen, "two complete rounds showed no unit movement");
    let status: Value =
        serde_json::from_str(&http_get(port, "/status").expect("status")).expect("status is JSON");
    assert_eq!(status["frames_missed"], json!(0));
}

/// A spectator server held to half a second a turn from its first step.
/// The tests that measure frames, viewers and result holds were written
/// against that pace when it was the default; a server now opens at Max
/// (`DEFAULT_PACE_MS`), and these name the pace they measure instead of
/// inheriting it.
fn serve_at_two_turns_a_second(port: u16, params: Params) {
    super::serve_opening_at_pace(port, false, params, super::Opening::Generated, false, 500);
}

/// A new server opens at Max (operator 2026-11-15): no wait between turns
/// until a viewer picks a slower Max Speed. The browser build's module
/// opens on the same constant.
#[test]
fn a_new_server_opens_at_max_speed() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_115;
    // Paused, so the world under test is not played flat out meanwhile.
    std::thread::spawn(move || super::serve_with_game(port, false, params, None, true));
    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "spectator server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    let state: Value =
        serde_json::from_str(&http_get(port, "/state").expect("state")).expect("state is JSON");
    assert_eq!(state["pace"], json!(0), "a new server opens at Max");
    let router = include_str!("../wasm.rs");
    assert!(router.contains("static PACE: Cell<u64> = const { Cell::new(DEFAULT_PACE_MS) };"));
}

/// Start a spectator on its own port and wait for it to answer.
fn exhibition(seed: u64) -> u16 {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 3;
    params.num_city_states = 1;
    params.width = 24;
    params.height = 16;
    params.seed = seed;
    std::thread::spawn(move || serve_at_two_turns_a_second(port, params));
    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "spectator server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    port
}

/// The adjacency calculator rides the server so planning tools can ask a
/// live game where districts belong. One city on request, every city by
/// default, and every site carries the ledger that explains its figure.
#[test]
fn adjacency_calculator_is_served_per_city() {
    let port = exhibition(20_260_801);
    let deadline = Instant::now() + Duration::from_secs(60);
    let city = loop {
        assert!(Instant::now() < deadline, "no capital was ever founded");
        let state: Value = serde_json::from_str(&http_get(port, "/state").expect("state")).unwrap();
        if let Some(city) = state["cities"].as_array().and_then(|cities| cities.first()) {
            break city["id"].as_u64().unwrap();
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    http_post(port, "/pace", "{\"paused\":true}").expect("pause the exhibition");

    let body = http_get(port, &format!("/adjacency?city={city}")).expect("adjacency");
    let parsed: Value = serde_json::from_str(&body).expect("adjacency is JSON");
    let cities = parsed["cities"].as_array().expect("cities array");
    assert_eq!(cities.len(), 1, "?city narrows the document to one city");
    assert_eq!(cities[0]["id"].as_u64(), Some(city));
    let forecasts = cities[0]["forecasts"].as_array().expect("forecasts");
    assert!(!forecasts.is_empty(), "a capital has districts to plan");
    for forecast in forecasts {
        assert!(forecast["district"].is_string());
        assert!(forecast["family"].is_string());
        for site in forecast["sites"].as_array().expect("sites") {
            assert!(site["pos"].is_array());
            assert!(site["yields"].is_object());
            let mut ledger = 0.0;
            for source in site["sources"].as_array().expect("ledger") {
                for yield_key in ["food", "production", "gold", "science", "culture", "faith"] {
                    ledger += source["yields"][yield_key].as_f64().unwrap_or(0.0);
                }
            }
            let mut total = 0.0;
            for yield_key in ["food", "production", "gold", "science", "culture", "faith"] {
                total += site["yields"][yield_key].as_f64().unwrap_or(0.0);
            }
            assert!(
                (ledger - total).abs() < 1e-9,
                "served ledger must add up to the served yields"
            );
        }
    }

    let all: Value =
        serde_json::from_str(&http_get(port, "/adjacency").expect("all cities")).unwrap();
    assert!(
        !all["cities"].as_array().expect("cities").is_empty(),
        "the default document covers the world's cities"
    );
}

#[test]
fn runtime_identity_is_a_small_successor_probe() {
    let port = exhibition(20_260_726);
    http_post(port, "/pace", "{\"paused\":true}").expect("pause the exhibition");
    let runtime_body = http_get(port, "/runtime").expect("runtime identity");
    let state_body = http_get(port, "/state").expect("full state");
    let runtime: Value = serde_json::from_str(&runtime_body).expect("runtime is JSON");
    let state: Value = serde_json::from_str(&state_body).expect("state is JSON");

    assert_eq!(runtime["server_instance"], state["server_instance"]);
    assert_eq!(runtime["seed"], state["seed"]);
    assert_eq!(runtime["commit"], state["server_commit"]);
    assert_eq!(runtime["commit_time"], state["server_commit_time"]);
    assert_eq!(runtime["built_at"], state["server_built_at"]);
    assert_eq!(runtime["artifact_bytes"], state["server_artifact_bytes"]);
    assert_eq!(runtime["artifact_kind"], state["server_artifact_kind"]);
    assert!(runtime["artifact_bytes"].as_u64().unwrap_or(0) > 0);
    // The supervisor's whole view of a pending restart. It rides here
    // rather than only on `/state` because a long AI turn is exactly when
    // a restart is asked for and exactly when `/state` cannot be built.
    assert!(runtime["supervisor_request"].is_null());
    assert_eq!(runtime["supervisor_request"], state["supervisor_request"]);
    assert!(runtime["next_game_settings"].is_null());
    assert!(
        runtime_body.len() < 320,
        "successor identity should stay tiny, got {} bytes",
        runtime_body.len()
    );
    assert!(
        runtime_body.len() * 10 < state_body.len(),
        "the identity probe should not resemble a full observation"
    );
}

#[test]
fn viewer_marks_the_selected_revision_and_its_compact_ages_under_the_minimap() {
    assert!(EMBEDDED_INDEX.contains("id=\"buildmark\""));
    assert!(EMBEDDED_INDEX.contains("function updateBuildMarker(st = state)"));
    assert!(EMBEDDED_INDEX.contains("st?.server_commit_time"));
    assert!(EMBEDDED_INDEX.contains("st?.server_built_at"));
    assert!(EMBEDDED_INDEX.contains("st?.server_artifact_bytes"));
    assert!(EMBEDDED_INDEX.contains("st?.server_artifact_kind"));
    assert!(EMBEDDED_INDEX.contains("function formatBuildSize(bytes)"));
    assert!(EMBEDDED_INDEX.contains("(bytes / 1e6).toFixed(1)} MB"));
    // The size reads "Build 4.7 MB" and says on hover what was measured: on
    // civvis.ai, the game's compressed download.
    assert!(EMBEDDED_INDEX.contains("size.textContent = ` · Build ${artifactSize}`;"));
    assert!(EMBEDDED_INDEX.contains("size.title = BUILD_SIZE_MEANING[artifactKind]"));
    assert!(EMBEDDED_INDEX.contains("download: \"Compressed download size of the whole game\","));
    assert!(EMBEDDED_INDEX.contains("native: \"Size of the running game server\","));
    assert!(EMBEDDED_INDEX.contains("commit.slice(0, 7)"));
    assert!(EMBEDDED_INDEX.contains("id=\"buildmark-commit\""));
    assert!(
        EMBEDDED_INDEX.contains("https://civvis.ai/github/commit/${encodeURIComponent(commit)}")
    );
    assert!(EMBEDDED_INDEX.contains("View commit ${shortCommit} on GitHub"));
    // The age is one unit at one decimal ("1.5h", "2.3d"), never a
    // two-unit chain — the marker has to stay one short line.
    assert!(EMBEDDED_INDEX.contains("if (totalMinutes < 60) return `${Math.floor(totalMinutes)}m`"));
    assert!(
        EMBEDDED_INDEX.contains("${Number.isInteger(tenths) ? tenths : tenths.toFixed(1)}${unit}")
    );
    assert!(EMBEDDED_INDEX.contains("Commit is ${formatBuildAge(commitDate)} old"));
    assert!(EMBEDDED_INDEX.contains("Build is ${formatBuildAge(buildDate)} old"));
    assert!(EMBEDDED_INDEX.contains(
        "#buildmark {\n    /* The build tag holds the lower-right corner of the screen, under the\n       World minimap"
    ));
    assert!(EMBEDDED_INDEX.contains("position: fixed; z-index: 16;\n    right:"));
    // Lower right of the screen, under the minimap (operator, 2026-12-03:
    // "build tag stuff to lower right of screen, below minimap now"). The tag
    // publishes its height, and the minimap's default place and the
    // tracker's foot both stand on it. It no longer reads the minimap's
    // frame to sit beside it.
    let sync = EMBEDDED_INDEX
        .split_once("function syncBuildMarkerPosition() {")
        .expect("the build tag placement")
        .1
        .split_once("\nfunction ")
        .expect("the end of the build tag placement")
        .0;
    assert!(sync.contains("area.style.setProperty(\"--buildmark-clearance\", clearance);"));
    assert!(sync.contains("!document.body.classList.contains(\"civ6-frame\")"));
    assert!(!sync.contains(".minimap-frame"));
    assert!(EMBEDDED_INDEX
        .contains("bottom: calc(var(--panel-edge) + var(--buildmark-clearance, 0px));"));
    assert!(EMBEDDED_INDEX.contains(
        "bottom: calc(var(--minimap-height) + var(--panel-gap) + var(--panel-edge) + var(--buildmark-clearance, 0px));"
    ));
}

/// The site is five pages, Home, Charts, Tournaments, CIVVIS and AI
/// Debugger (the operator's names in this list: "home, musings (rename
/// research), tournaments, civvis, AI Debugger (rename plz), Civ 6 at the
/// top level" on 2026-11-21, then on 2026-11-22 "Change musings to
/// "Charts"" and "make sure Tournaments changes to Auto-Tourneys"; Charts
/// joined between Home and Tournaments as Research, and both pages keep
/// their addresses), and every one of them lists all five in that order,
/// with the page on screen ringed in white and a link to the game they are built on
/// under them (operator, 2026-11-19). The viewer is the last two: a watched
/// simulation lights CIVVIS and a played game lights AI Debugger. The list
/// is a tree that keeps its branches folded (2026-11-21: "a somewhat
/// collapsable model for the info"): a page's own pages are listed under it
/// only while it is the page on screen. Performance, the one branch, is
/// Charts' since 2026-11-22 ("Move performance from under civvis to charts
/// ... This keeps AI Debugger as a clean tool. CIVVIS as a clean tool"), so
/// the viewer lists the top-level names and nothing under them: six until
/// 2026-11-23, and seven since Doctor Strange's Civ 6 joined between CIVVIS
/// and AI Debugger (operator: "add below civvis and above ai debugger "Doctor
/// Strange's Civ 6"", then "lets actually place the ai debugger above this",
/// then "lest move dr strange civ 6 above ai debugger"), the played game
/// shown as a tree of two timelines, and eight since Edge of Tomorrow joined
/// between AI Debugger and Civ 6 on 2026-11-25 (operator: "above civ 6 and
/// below ai debugger add: Edge of Tomorrow. This should be civ 6 with a jump
/// back (like the concept from the movie)"), the played game with a jump
/// back. Later
/// that day Charts became a folder of pages, named with its slash ("change
/// just "Charts" to "Charts/" with the intentional slash"), holding Win
/// Analytics, the page it opens, and CIVVIS Performance ("in charts, we
/// should have at least win analytics, CIVVIS Performance").
/// Pinned as one literal because the list is the contract: eight links in
/// this order, inside a list that only the hosts serving a /home, a
/// /charts and a /tournaments reveal. The addresses follow the names in
/// the list since 2026-11-23 (operator: "clean up the URL please.
/// standardized. please remove research from the url"): Charts/ opens Win
/// Analytics at /charts/win-analytics, where it was /research, and
/// Auto-Tourneys was at /auto-tourneys, where it was /tournaments, until it took
/// its first name and address back on 2026-11-24 (operator: "change
/// auto-outnrye to Tournaments. Auto-tourney suggests some self imrpvoing
/// tourney thing"): Tournaments, at /tournaments. On 2026-11-25 it was named
/// Experiments (operator: "rename tournaments to experiments"), at
/// /experiments, and on 2026-11-26 it took its name and /tournaments back
/// (operator: "change experiments back to tournaments"); the link has kept
/// its id (`tourlink`) throughout, which the rules that size and colour it
/// are written for. Chaos Monkey stood
/// between Experiments and CIVVIS, at /chaos-monkey, from that day until
/// 2026-11-26 (operator: "remove chaos monkey for now"). Edge of Tomorrow
/// is named Civ: Edge of Tomorrow since 2026-11-26 (operator: "change edge
/// of tomorrow to - Civ: edge of tomorrow"), and stands just above AI
/// Debugger since later that day (operator: "lets move civvis: edge of
/// tomorrow above civvis ai debugger in the ordering"). The simulator's own pages are
/// at addresses of their own since 2026-11-26 (operator: "maybe change the
/// url for this to be of the form: civvis.ai/edge-of-tomorrow. the others
/// can be civvis.ai/debugger and civvis.ai/doctor-strange"), where they
/// were the viewer's address with `?mode=strange`, `?mode=play` and
/// `?mode=tomorrow`.
/// CIVVIS: Moneyball (2026-11-27, operator: "add CIVVIS: Moneyball. This is
/// a minigame where a user only looks at the stats and tries to play the best
/// game") stood right below Charts/ from 2026-11-28 ("please place
/// moneyball right below charts"), until later that day the three games
/// (Edge of Tomorrow, Doctor Strange's and Moneyball) went into a folder
/// that ends the list (operator: "move our minigames into a new folder:
/// minigames/ that can sit below civ 6 in the list. the order in the
/// minigames should be edge ..., doc...., moneyball..."): Thought exercises/ drops
/// them down in that order and opens the first of them itself, and each
/// keeps the address it had. The same day AI Debugger, named CIVVIS AI
/// Debugger since 2026-11-26, took its shorter name back (operator: "change
/// civvis ai debugger to AI Debugger"). Since 2026-12-22 the list reads
/// Home, CIVVIS, AI Debugger, Battle CIVVIS AI in Civ 6, Civ 6, Charts/,
/// Thought exercises/ (operator: "lets reorder to: home, civvis, ai
/// debugger, battle civvis..., civ 6, charts/, thought exercises/").
#[test]
fn viewer_masthead_lists_the_sites_with_this_page_ringed() {
    assert!(EMBEDDED_INDEX.contains(concat!(
        "<nav class=\"head-links\" id=\"headlinks\" aria-label=\"CIVVIS sites\" hidden>\n",
        "        <a class=\"home-link\" id=\"homelink\" href=\"/home\" target=\"_top\">Home</a>\n",
        // The order asked on 2026-12-22 (operator: "lets reorder to: home,
        // civvis, ai debugger, battle civvis..., civ 6, charts/, thought
        // exercises/").
        "        <a class=\"home-link\" id=\"watchlink\" href=\"./\" target=\"_top\">CIVVIS</a>\n",
        "        <a class=\"home-link\" id=\"playlink\" href=\"debugger\" target=\"_top\">AI Debugger</a>\n",
        "        <a class=\"home-link\" id=\"civ6betalink\" ",
        "href=\"/battle-civvis-ai-in-civ-6\" ",
        "target=\"_top\" title=\"Play a Hot Seat game in your own copy of Civilization VI ",
        "against CIVVIS AI agents: the setup steps for Mac and Windows.\" ",
        "aria-label=\"Battle CIVVIS AI in Civ 6\">Battle CIVVIS AI\n",
        "<span class=\"sword\">⚔️</span> in Civ 6 <span class=\"sword\">⚔️</span></a>\n",
        "        <a class=\"home-link\" id=\"civ6link\" ",
        "href=\"https://store.steampowered.com/app/289070/Sid_Meiers_Civilization_VI/\" ",
        "target=\"_blank\" rel=\"noopener\" title=\"Buy Civilization VI on Steam\">Civ 6</a>\n",
        // Tournaments is a page of Charts/ since 2026-12-20 (operator: "lets
        // move tournaments under charts/"), so it is not in this list, and
        // Charts/ opens General, its first page now.
        "        <a class=\"home-link\" id=\"chartslink\" href=\"/charts/general\" target=\"_top\">Charts/</a>\n",
        "        <div class=\"home-folder\" id=\"gamesfolder\">\n",
        "          <a class=\"home-link\" id=\"gameslink\" href=\"edge-of-tomorrow\" target=\"_top\" ",
        "title=\"Games to play on the simulator: with a jump back, on parallel timelines, or by the numbers alone.\">Thought exercises/</a>\n",
        "          <div class=\"home-menu\">\n",
        "            <a class=\"home-link\" id=\"tomorrowlink\" href=\"edge-of-tomorrow\" target=\"_top\">CIVVIS: Edge of Tomorrow</a>\n",
        "            <a class=\"home-link\" id=\"strangelink\" href=\"doctor-strange\" target=\"_top\">Doctor Strange's CIVVIS</a>\n",
        "            <a class=\"home-link\" id=\"moneyballlink\" href=\"moneyball\" target=\"_top\">CIVVIS: Moneyball</a>\n",
        "          </div>\n",
        "        </div>\n",
        "      </nav>",
    )));
    // CIVVIS: Three Fronts and CIVVIS: At World's End came off the list on
    // 2026-12-13 (operator: "remove three fronts and at worlds end from the
    // thought exercises"). The page still opens both at their addresses
    // (`the_simulators_pages_route_to_the_embedded_page`); it links neither.
    for gone in [
        "frontslink",
        "worldsendlink",
        "href=\"three-fronts\"",
        "href=\"at-worlds-end\"",
    ] {
        assert!(!EMBEDDED_INDEX.contains(gone), "the list still has {gone}");
    }
    // The games' list is shut until the folder is pointed at, tabbed to or,
    // on a touch screen, tapped (the script after the list), and the
    // masthead is lifted over the sections under it, which otherwise lie
    // over it, for as long as the list is down.
    assert!(EMBEDDED_INDEX.contains(concat!(
        "  .home-folder:hover > .home-menu,\n",
        "  .home-folder:focus-within > .home-menu,\n",
        "  .home-folder.is-open > .home-menu { display: grid; }\n",
        "  .side-head:has(.home-folder:hover, .home-folder:focus-within, .home-folder.is-open) { z-index: 6; }\n",
    )));
    assert!(EMBEDDED_INDEX.contains("  #side > .side-scroll { position: relative; z-index: 4; }\n"));
    assert!(EMBEDDED_INDEX.contains(concat!(
        "      <script data-home-folder>\n",
        "      // Thought exercises/ on a touch screen, where nothing points at it: the first\n",
    )));
    assert!(EMBEDDED_INDEX.contains("const folder = document.getElementById(\"gamesfolder\");"));
    // A game on screen rings its folder as well as itself.
    assert!(EMBEDDED_INDEX.contains(concat!(
        "  html.seat-known:is(.strange, .tomorrow, .moneyball) body:not(.watching-sim) #gameslink ",
        "{ border-color: #fff; box-shadow: inset 0 0 0 1px #fff; }\n",
    )));
    assert!(!EMBEDDED_INDEX.contains("CIVVIS AI Debugger"));
    // Wizard Chess stood last in the list, at /wizard-chess, from 2026-11-23
    // and was set aside on 2026-11-24 (operator: "lets set aside wizard
    // chess right now. please remove from civvis.ai"). The list ends at
    // Thought exercises/ and its three games, and nothing of Wizard Chess's link or
    // its name is left in the viewer.
    for gone in [
        "chesslink",
        "wizard-chess",
        "Wizard Chess",
        "chaoslink",
        "/chaos-monkey",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the viewer still says {gone}"
        );
    }
    // The Debugger link is only as good as the shim's reading of it, and
    // the CIVVIS link needs no word at all: a lane's bare address is the
    // spectated simulation.
    assert!(include_str!("../../beta/shim.js")
        .contains("if (mode === \"play\") payload.spectate = false;"));
    // Doctor Strange's Civ 6 (operator, 2026-11-23: "add below civvis and
    // above ai debugger "Doctor Strange's Civ 6"", then "lets actually place
    // the ai debugger above this") is the same played game, shown as a tree
    // of two timelines: the shim seats the visitor for it as it does for
    // the Debugger, and the debugger's script is what reads the word and
    // marks the page (`strange` on the root, which is what lights its link).
    assert!(include_str!("../../beta/shim.js")
        .contains("else if (mode === \"strange\") payload.spectate = false;"));
    assert!(include_str!("../../web/assets/app_debugger.js")
        .contains("return DEBUG_PANE === null && window.CIVVIS_PAGE_MODE === \"strange\";"));
    // Which page it is, the address says: the head script reads the
    // simulator's page off it, or an old link's `?mode=`, and the shim, which
    // runs before it, reads the same table.
    let table = "const SIMULATOR_PAGES = {debugger: \"play\", \"doctor-strange\": \"strange\", \"doctor-strange-debugger\": \"strange\", \"edge-of-tomorrow\": \"tomorrow\", moneyball: \"moneyball\", \"three-fronts\": \"fronts\", \"at-worlds-end\": \"worldsend\"};";
    assert!(EMBEDDED_INDEX.contains(table));
    assert!(include_str!("../../beta/shim.js").contains(table));
    assert!(include_str!("../../beta/_worker.js").contains(table));
    assert!(EMBEDDED_INDEX.contains(concat!(
        "    window.CIVVIS_PAGE_MODE = (Object.hasOwn(SIMULATOR_PAGES, page) ? SIMULATOR_PAGES[page] : null) ||\n",
        "      new URLSearchParams(location.search).get(\"mode\");\n",
    )));
    assert!(include_str!("../../web/assets/app_debugger.js")
        .contains("document.documentElement.classList.add(\"strange\");"));
    // Edge of Tomorrow (operator, 2026-11-25: "above civ 6 and below ai
    // debugger add: Edge of Tomorrow. This should be civ 6 with a jump back
    // (like the concept from the movie)") is the played game once more: the
    // shim seats the visitor for it, and the same script reads the word,
    // marks the page (`tomorrow` on the root, which is what lights its
    // link) and puts the seat on the Civilization VI screen. The jump back
    // is the engine's own walk to a kept turn, or to the save point the
    // wake point was moved to.
    assert!(include_str!("../../beta/shim.js")
        .contains("else if (mode === \"tomorrow\") payload.spectate = false;"));
    // CIVVIS: Moneyball's seat is the visitor's too, played by the picks.
    assert!(include_str!("../../beta/shim.js")
        .contains("else if (mode === \"moneyball\") payload.spectate = false;"));
    // CIVVIS: Three Fronts is watched: every civilization plays itself.
    assert!(include_str!("../../beta/shim.js")
        .contains("else if (mode === \"fronts\") payload.spectate = true;"));
    // CIVVIS: At World's End is played from the first seat (operator,
    // 2026-12-03: "add a minigame - CIVVIS: At World's End that plays a 4P
    // game on a Mobius strip"), and marks the page the way the others do.
    assert!(include_str!("../../beta/shim.js")
        .contains("else if (mode === \"worldsend\") payload.spectate = false;"));
    assert!(include_str!("../../web/assets/app_debugger.js")
        .contains("if (WORLDSEND) document.documentElement.classList.add(\"worldsend\");"));
    // Each opens on a world of its own (operator, 2026-11-25: "lets use 4p
    // pangaea maps for doctor strange's civ 6. 2p Duel maps for edge of
    // tomorrow"), and a link's own players, map or shape still wins.
    assert!(include_str!("../../beta/shim.js").contains(concat!(
        "    const MODE_WORLDS = {\n",
        "      play: {map_topology: \"flat\"},\n",
        "      strange: {num_players: 4, map_script: \"pangaea\", map_topology: \"flat\"},\n",
        "      tomorrow: {num_players: 2, map_script: \"continents\", map_topology: \"flat\"},\n",
        "      // CIVVIS: Moneyball plays every column's future on a copy of the\n",
        "      // world before each pick, so it has Doctor Strange's small world, four\n",
        "      // civilizations on a Pangaea, whose turns are the quickest to play.\n",
        "      moneyball: {num_players: 4, map_script: \"pangaea\", map_topology: \"flat\"},\n",
        "      // CIVVIS: Three Fronts is four civilizations on a globe, every one in\n",
        "      // reach of every other. Its world is for war: Domination and Score are\n",
        "      // the only victories, and every seat is SiegeTheDay. Played on the\n",
        "      // stock settings, test games of four went three hundred turns without\n",
        "      // one war between the four, and SiegeTheDay with every victory open\n",
        "      // fought none either (2026-12-02).\n",
        "      fronts: {num_players: 4, map_script: \"pangaea\", map_topology: \"planet\", rival_strategy: \"siege\",\n",
        "        victory_conditions: {science: false, culture: false, religious: false, diplomatic: false, domination: true, score: true}},\n",
        "      // CIVVIS: At World's End is four civilizations on the Möbius Strip\n",
        "      // world: islands on a sheet whose east side is its west side upside down\n",
        "      // (operator, 2026-12-03: \"plays a 4P game on a Mobius strip. small\n",
        "      // continents / islands type map where players sail around\").\n",
        "      worldsend: {num_players: 4, map_script: \"mobius_strip\", map_topology: \"mobius\"},\n",
        "    };\n",
        "    for (const [setting, value] of Object.entries(MODE_WORLDS[mode] || {})) {\n",
        "      if (!(setting in payload)) payload[setting] = value;\n",
        "    }\n",
    )));
    // The worlds those settings make: a Pangaea of four is a Tiny world, and
    // two seats are a Duel's, both laid flat. The AI Debugger (operator,
    // 2026-11-26: "lets use flat map on debugger") is the stock world laid
    // flat: its seats and its map, on a flat world's dimensions.
    let stock = stock_opening_params(11);
    let debugged = new_game_params(&stock, &json!({"map_topology": "flat", "spectate": false}));
    assert_eq!(debugged.num_players, stock.num_players);
    assert_eq!(debugged.map_script, stock.map_script);
    assert_eq!(debugged.map_topology, MapTopology::Flat);
    assert_eq!(stock.map_topology, MapTopology::Planet);
    let strange = new_game_params(
        &stock,
        &json!({"num_players": 4, "map_script": "pangaea", "map_topology": "flat", "spectate": false}),
    );
    assert_eq!(strange.num_players, 4);
    assert_eq!(strange.map_script, MapScript::Pangaea);
    assert_eq!(strange.map_topology, MapTopology::Flat);
    assert_eq!(
        MapSize::from_dimensions(strange.width, strange.height).map(|size| size.id),
        Some("tiny")
    );
    let tomorrow = new_game_params(
        &stock,
        &json!({"num_players": 2, "map_script": "continents", "map_topology": "flat", "spectate": false}),
    );
    assert_eq!(tomorrow.num_players, 2);
    assert_eq!(tomorrow.map_script, MapScript::Continents);
    assert_eq!(tomorrow.map_topology, MapTopology::Flat);
    assert_eq!((tomorrow.width, tomorrow.height), (44, 26));
    assert_eq!(
        MapSize::from_dimensions(tomorrow.width, tomorrow.height).map(|size| size.id),
        Some("duel")
    );
    let debugger = include_str!("../../web/assets/app_debugger.js");
    assert!(debugger
        .contains("return DEBUG_PANE === null && window.CIVVIS_PAGE_MODE === \"tomorrow\";"));
    assert!(debugger.contains(concat!(
        "if (TOMORROW) {\n",
        "  document.documentElement.classList.add(\"tomorrow\");\n",
        "  SOLO_UI = true;\n",
        "}\n",
    )));
    assert!(debugger.contains(
        "next = await debugOp(t.wake.save !== null ? {op: \"goto_save\", id: t.wake.save} : {op: \"jump\", turn: t.wake.turn});"
    ));
    assert!(debugger.contains("  html.tomorrow #debugbar { display: none !important; }\n"));
    // The page on screen keeps its colour and is ringed in white; it was
    // gold until 2026-11-24, when gold became CIVVIS's own (operator: "lets
    // give civvis a gold background on the button, rather than black").
    // It was white for a day from 2026-11-25 and is gold again since
    // 2026-11-26 ("return civvis to a gold highlight").
    // `watching-sim` is the engine's own answer to which of the two this
    // is, and until the first observation says so (`seat-known`) neither is
    // ringed. Every top-level link is there from the start, so no rule
    // hides one any more.
    assert!(EMBEDDED_INDEX.contains(concat!(
        "  html:not(.fronts) body.watching-sim #watchlink,\n",
        "  html.seat-known:not(.strange):not(.tomorrow):not(.moneyball):not(.worldsend) body:not(.watching-sim) #playlink,\n",
        "  html.seat-known.strange body:not(.watching-sim) #strangelink,\n",
        "  html.seat-known.tomorrow body:not(.watching-sim) #tomorrowlink,\n",
        "  html.seat-known.moneyball body:not(.watching-sim) #moneyballlink {\n",
        "    border-color: #fff; box-shadow: inset 0 0 0 1px #fff;\n",
        "  }",
    )));
    assert!(EMBEDDED_INDEX.contains(
        "  #watchlink { color: #17130c; border-color: #efd184; background: linear-gradient(145deg, #dec176, #aa7d30); }\n"
    ));
    assert!(!EMBEDDED_INDEX.contains("body.watching-sim #watchlink { box-shadow"));
    for hides in [
        "#playlink { display: none; }",
        "#strangelink { display: none; }",
        "#tomorrowlink { display: none; }",
        "#watchlink { display: none; }",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(hides),
            "the masthead still hides a site's link with {hides}"
        );
    }
    assert!(EMBEDDED_APP_JS.contains("document.body.classList.toggle(\"watching-sim\", SPEC);"));
    assert!(EMBEDDED_APP_JS.contains("document.documentElement.classList.add(\"seat-known\");"));
    // CIVVIS has no branch now, so nothing of the machinery that showed
    // one under it from the first paint is left: no Performance link, no
    // rule that unfolds it, and no head script reading the address for it.
    // The pages of Charts/ are listed in the list Charts/ drops down on
    // the site's pages (operator, 2026-11-24: "charts/ can drop down folder
    // style and the user can pick the right chart").
    for gone in [
        "perflink",
        "sub-link",
        "under-watch",
        "opens-watching",
        ">Performance</a>",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the masthead still carries CIVVIS's old branch: {gone}"
        );
    }
    let performance = include_str!("../../beta/performance.html");
    // Charts/'s pages in the operator's order (2026-11-24: "move ai
    // interpretablity to the top of the charts/ then civ analytics, win
    // analytics. elo rankings.. civvis performanc"; AI Insights stood over
    // them from later that day, "we want a new ai insights", until it left
    // the list on 2026-12-04, "move ai inishgt chart into unreviewed gen ai
    // charts. scra the title and notes"), and Charts/ opens the first of
    // them.
    // Since 2026-12-20 the order is the operator's again ("lets move
    // tournaments under charts/. please reorder: general, elo rankings,
    // tournaments, win analytics, civ analytics, civvis ai interpretability,
    // civvis performance, project chronology, less refined gen ai charts"):
    // Tournaments, a name of the list's own until then, is the third page
    // under Charts/, at charts/tournaments as the list has it (/tournaments
    // forwards there), and Charts/ opens General.
    assert!(performance.contains(concat!(
        "      <div class=\"site-folder\">\n",
        "        <a class=\"site-link\" href=\"../general/\" ",
        "title=\"What the games show: charts read off the CIVVIS AI agents&#8217; games.\">Charts/</a>\n",
        "        <div class=\"site-menu\">\n",
        "          <a class=\"site-link sub-link\" href=\"../general/\" ",
        "title=\"How many games are played, over time: CIVVIS self-play, Firaxis Single Player Benchmarking, ",
        "Firaxis Hotseat Testing and Dev Playtesting.\">General</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../elo-rankings/\" ",
        "title=\"The Civ AI Agents and Civilization VI&#8217;s own AI on one Elo scale, ",
        "now and over time.\">ELO Rankings</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../tournaments/\" ",
        "title=\"Series of verification games against Civilization VI&#8217;s own AI: ",
        "running, scheduled and finished.\">Tournaments</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../win-analytics/\" ",
        "title=\"Who wins, how and when: the games against Civilization VI&#8217;s own AI ",
        "beside the CIVVIS self-play games.\">Win Analytics</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../civ-analytics/\" ",
        "title=\"How CIVVIS does as each civ, and the early build orders that win against ",
        "Deity.\">Civ Analytics</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../civ-ai-interpretability/\" ",
        "title=\"How a CIVVIS AI agent decides: one turn step by step, its plan through a game, ",
        "and what each rule is worth in wins.\">Civ AI Interpretability</a>\n",
        "          <a class=\"site-link sub-link\" href=\"./\" aria-current=\"page\">CIVVIS Performance</a>\n",
        // The project's milestones along a timeline (2026-11-28: "add a
        // project chronology to charts/ at the end for now").
        "          <a class=\"site-link sub-link\" href=\"../project-chronology/\" ",
        "title=\"The project&#8217;s milestones along a timeline: AI capability, ",
        "simulator performance, new features.\">Project Chronology</a>\n",
        // And, last again, the charts an agent added on its own (2026-11-26:
        // "please add another chart to the end of charts/ called random ai
        // charts").
        "          <a class=\"site-link sub-link\" href=\"../unreviewed-gen-ai-charts/\" ",
        "title=\"Charts the AI agents added on their own, kept here until they are asked for ",
        "or talked over.\">Unreviewed Gen AI Charts</a>\n",
        "        </div>\n",
    )));
    assert!(include_str!("../../beta/research.html").contains(concat!(
        "          <a class=\"site-link sub-link\" href=\"./\" aria-current=\"page\">Win Analytics</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../civ-analytics/\" ",
    )));
    for page in [
        include_str!("../../beta/elo.html"),
        include_str!("../../beta/civs.html"),
    ] {
        assert!(page.contains(concat!(
            "\">Civ Analytics</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../civ-ai-interpretability/\" ",
        )));
    }
    assert!(performance
        .contains("<script type=\"application/json\" id=\"performance-data\">null</script>"));
    assert!(performance.contains("/blob/main/docs/SIMULATOR_PERFORMANCE.md\""));
    assert!(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/SIMULATOR_PERFORMANCE.md"
    ))
    .is_file());
    let publish = include_str!("../../beta/publish.sh");
    // Each page is put at the address it states itself (its canonical
    // link), so a lane pinned to a revision from before the addresses moved
    // keeps the layout its links were written for.
    assert!(performance.contains(
        "<link rel=\"canonical\" href=\"https://civvis.ai/charts/civvis-performance/\">"
    ));
    assert!(publish.contains("performance_at=\"$(address \"$performance_page\" performance)\""));
    assert!(publish.contains("cp \"$performance_page\" \"$out/$performance_at/index.html\""));
    // AI Interpretability was added at the bottom of Charts/ (operator
    // 2026-11-22: "Add a new chart to the bottom of Charts/ called AI
    // Interpretablity"), moved to its top on 2026-11-24 and named Civ AI
    // Interpretability later that day (operator: "please change AI
    // interpretability to "Civ AI Interpretability""), its address with
    // it; AI Insights was put over it the same day and left the list on
    // 2026-12-04: each page of Charts/ lists them all in the list Charts/
    // drops down, with itself ringed, and Charts/ opens Civ AI
    // Interpretability, the first again. From 2026-12-10 the page stood
    // under ELO Rankings and Charts/ opened Civ Analytics; since 2026-12-20
    // it stands under Civ Analytics and Charts/ opens General.
    let interpretability = include_str!("../../beta/interpretability.html");
    let listed = concat!(
        "Deity.\">Civ Analytics</a>\n",
        "          <a class=\"site-link sub-link\" href=\"../civ-ai-interpretability/\" ",
        "title=\"How a CIVVIS AI agent decides: one turn step by step, its plan through a game, ",
        "and what each rule is worth in wins.\">Civ AI Interpretability</a>\n",
    );
    assert!(performance.contains(listed));
    assert!(include_str!("../../beta/research.html").contains(listed));
    assert!(interpretability.contains(concat!(
        "        <a class=\"site-link\" href=\"../general/\" ",
        "title=\"What the games show: charts read off the CIVVIS AI agents&#8217; games.\">Charts/</a>\n",
        "        <div class=\"site-menu\">\n",
        "          <a class=\"site-link sub-link\" href=\"../general/\" ",
    )));
    // AI Insights is gone from the tree since 2026-12-04, its one chart on
    // Unreviewed Gen AI Charts without its title and notes, with the slot
    // `beta/insights_page.py` fills. A lane pinned to a revision from
    // before still has the page, and the publish still places it there.
    assert!(
        !std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/beta/insights.html")).exists()
    );
    let unreviewed = include_str!("../../beta/random.html");
    assert!(
        unreviewed.contains("<script type=\"application/json\" id=\"insights-data\">null</script>")
    );
    assert!(
        unreviewed.contains("<p class=\"rnd-from\" id=\"rnd-insights-from\">From AI Insights</p>")
    );
    // The chart came without its title and notes, which only its comments name.
    for gone in [
        "class=\"ins-title\"",
        "class=\"ins-kicker\"",
        "class=\"ins-note\"",
    ] {
        assert!(!unreviewed.contains(gone), "{gone}");
    }
    assert!(publish.contains("cp \"$insights_page\" \"$out/$insights_at/index.html\""));
    assert!(interpretability
        .contains("<script type=\"application/json\" id=\"interpretability-data\">null</script>"));
    assert!(interpretability.contains(
        "<link rel=\"canonical\" href=\"https://civvis.ai/charts/civ-ai-interpretability/\">"
    ));
    assert!(
        publish.contains("cp \"$interpretability_page\" \"$out/$interpretability_at/index.html\"")
    );
    // The old label named the destination twice over.
    assert!(!EMBEDDED_INDEX.contains("Open sim debugger"));
    // A list that draws itself as a grid outranks the user agent's
    // `[hidden]`, so it has to restate what hidden means or the links
    // appear on desktop builds that honour neither destination.
    assert!(EMBEDDED_INDEX.contains(
        ".head-links {\n    display: grid; grid-template-columns: repeat(10, minmax(0, 1fr));"
    ));
    assert!(EMBEDDED_INDEX.contains(".head-links[hidden] { display: none; }"));
    assert!(EMBEDDED_INDEX
        .contains("#side[data-type-size=\"compact\"] .head-links {\n    grid-column: 1 / -1;"));
    // The viewer's links to the other pages leave the lane-relative rewrite
    // to `beta/publish.sh`, which turns a root link to any page the lane
    // carries (`/home`, `/charts/win-analytics`, `/tournaments`) into the
    // lane's own page and refuses to publish a root link it does not know.
    assert!(include_str!("../../beta/publish.sh").contains(concat!(
        "for address in dict.fromkeys([*carried, *former]):\n",
        "    needle, replacement = f'href=\"/{address}\"', f'href=\"{address}/\"'\n",
    )));
    // Two by two, a link is half its row, except on the second row: there
    // EXPERIMENTS takes six tenths and CIVVIS four, the room AUTO-TOURNEYS (its
    // name from 2026-11-22 to 2026-11-24) needed. Measured in Chrome in
    // the system face, AUTO-TOURNEYS is 91.3px in this type and half a row
    // holds 84px at its narrowest (a 195px band), six tenths 103.8px;
    // CIVVIS is 36px in the 64.2px left to it.
    // From 2026-11-28 Tournaments stood before Charts/ and CIVVIS just
    // above AI Debugger (operator: "move tournaments above charts in the
    // ordering", "move civvis above the civvis ai debugger in the
    // ordering"): HOME took four tenths beside TOURNAMENTS' six, and
    // CHARTS/ and CIVVIS whole rows. Since 2026-12-20 Tournaments is a
    // page of Charts/ and not in this list ("lets move tournaments under
    // charts/"). Since 2026-12-22 HOME and CIVVIS share the first row, half
    // each, and CIV 6 and CHARTS/ the fourth, after AI DEBUGGER and Battle
    // CIVVIS AI (operator: "lets reorder to: home, civvis, ai debugger,
    // battle civvis..., civ 6, charts/, thought exercises/").
    assert!(EMBEDDED_INDEX.contains("  .head-links > .home-link { grid-column: span 5; }\n"));
    for gone in [
        "tourlink",
        ">Tournaments</a>",
        ".head-links > #homelink",
        ".head-links > #chartslink",
        ".head-links > #watchlink",
        ".head-links > #civ6link",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the masthead's list still carries {gone}"
        );
    }
    // AI Debugger keeps the row of its own it had beside
    // Doctor Strange's CIVVIS, the one name longer than half a row, and the
    // folder the three games went into on 2026-11-28, Thought exercises/, has a row
    // of its own after them.
    assert!(EMBEDDED_INDEX.contains(
        "  .head-links > #playlink, .head-links > .home-folder { grid-column: 1 / -1; }\n"
    ));
    for gone in [
        ".head-links > :last-child:nth-child(odd)",
        ".head-links > #playlink { grid-column: span 6; }",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the masthead's list still carries {gone}"
        );
    }
    // With room beside the lockup the list is a column on its left
    // (operator, 2026-11-21: the list goes "to the left side" of the
    // civvis.ai title, as it is on Home): the first track of the lockup's
    // grid, one link to a line. Right of it the rest of the lockup stands
    // one over the other and centred, the globe on top and large, then the
    // wordmark, then the tagline (operator, 2026-11-26: "maybe put the
    // globe on top and bigger, then civvis.ai, the a civ.... but centered
    // better"), with rows over and under the three that take what the
    // column's height leaves. The list is still the last thing in the
    // lockup's markup, so each is given its track by name. It applies only
    // while the list is showing, so a desktop build's lockup keeps the whole
    // band. The column is 100px, which with its type holds every name on
    // one line or two (below).
    assert!(EMBEDDED_INDEX.contains(concat!(
        "  @container (min-width: 233px) {\n",
        "    #side .brand:has(> .head-links:not([hidden])) {\n",
        "      --site-rail: 100px; --site-mark: clamp(56px, 29cqw, 96px);\n",
        "      display: grid; grid-template-columns: var(--site-rail) minmax(0, 1fr);\n",
        "      grid-template-rows: 1fr auto auto 1fr auto;\n",
        "      align-items: center; gap: 6px 7px;\n",
    )));
    assert!(EMBEDDED_INDEX.contains(concat!(
        "    #side .brand:has(> .head-links:not([hidden])) .head-links {\n",
        "      grid-column: 1; grid-row: 1 / span 4; grid-template-columns: minmax(0, 1fr);\n",
    )));
    assert!(EMBEDDED_INDEX.contains(concat!(
        "    #side .brand:has(> .head-links:not([hidden])) .brand-mark {\n",
        "      grid-column: 2; grid-row: 2; flex: none;",
    )));
    assert!(EMBEDDED_INDEX.contains(concat!(
        "    #side .brand:has(> .head-links:not([hidden])) h1 {\n",
        "      grid-column: 2; grid-row: 3; justify-self: center; text-align: center;\n",
    )));
    // The globe and the wordmark no longer stand side by side there.
    assert!(
        !EMBEDDED_INDEX.contains("grid-template-columns: var(--site-rail) auto minmax(0, 1fr);")
    );
    // The column is not on the right any more.
    assert!(!EMBEDDED_INDEX.contains("auto minmax(0, 1fr) var(--site-rail)"));
    // Every name in the column stands on one line or two (operator,
    // 2026-11-26: "make the vertical rows of buttons (home... civ 6) a bit
    // wider. wide enough that all button text fits on 2 lines"). At 92px,
    // the size it took for STRAT DEBUGGER, DOCTOR STRANGE'S CIVVIS took
    // three lines; from 94px it takes two, and the column is 100px so a
    // slightly wider face keeps it there: 8.5px type at .02em and 7px
    // gutters. Neither width at which the lockup changes shape has moved.
    // The type is 9.5px since 2026-12-04 (operator: "the other buttons
    // can be slightly larger than they are now"); the one-line names
    // still take one line, AI DEBUGGER and its bug the widest at 88px.
    // Each link is one track in the column wherever it stands two by two.
    assert!(EMBEDDED_INDEX.contains(concat!(
        "    #side .brand:has(> .head-links:not([hidden])) .home-link {\n",
        "      grid-column: auto; padding: 1.5px 2px 2.5px; font-size: 9.5px; letter-spacing: .02em;\n",
        "    }\n  }\n",
    )));
    assert!(!EMBEDDED_INDEX.contains("--site-rail: 88px"));
    assert!(!EMBEDDED_INDEX.contains("--site-rail: 92px"));
    // The links still do not hold their text to one line by rule: in a
    // typeface wider than the ones measured a name of two words takes two
    // lines, each link centring its name so the one beside it in a row
    // matches, where `nowrap` would cut it off at the box's edge (as it cut
    // STRATEGY DEBUGGER at "STRATEGY DEBU" on the published page).
    assert!(EMBEDDED_INDEX.contains(concat!(
        "  .home-link {\n",
        "    display: grid; align-content: center; min-width: 0; padding: 2.7px 5px 3.7px; overflow: hidden;\n",
    )));
    let home_link = EMBEDDED_INDEX
        .split_once("  .home-link {\n")
        .and_then(|(_, rest)| rest.split_once("  }\n"))
        .map(|(rule, _)| rule)
        .expect("the masthead's link rule");
    assert!(
        !home_link.contains("nowrap"),
        "a site's name is held to one line by rule again, which cuts a name too wide for its box"
    );
    // A little wider and the tagline fits beside the column as well, under
    // the wordmark, and the column then runs the whole height of the
    // lockup.
    assert!(EMBEDDED_INDEX.contains(concat!(
        "  @container (min-width: 246px) {\n",
        "    #side .brand:has(> .head-links:not([hidden])) { grid-template-rows: 1fr auto auto auto 1fr; }\n",
        "    #side .brand:has(> .head-links:not([hidden])) .tagline { grid-column: 2; grid-row: 4; }\n",
        "    #side .brand:has(> .head-links:not([hidden])) .head-links { grid-row: 1 / -1; }\n",
        "  }",
    )));
    // The wordmark is sized from the lane the column leaves it, and the
    // tagline's two lines are fitted as one so they stay one size in it.
    // A size smaller since 2026-11-26 (operator: "civvis.ai title and globe a
    // bit smaller").
    assert!(EMBEDDED_INDEX.contains("calc((100cqw - var(--site-rail) - 7px) / 5.6)"));
    assert!(EMBEDDED_APP_JS.contains(
        "{selector:\"#side[data-type-size=compact] .tagline span\", min:10, max:12, together:true},"
    ));
    // The whole row is revealed together, and only on the hosts that
    // serve a /home to return to.
    assert!(
        EMBEDDED_INDEX.contains("/(^|\\.)civvis\\.ai$|\\.pages\\.dev$/.test(location.hostname)")
    );
    assert!(EMBEDDED_INDEX.contains("const links = document.getElementById(\"headlinks\");"));
    assert!(EMBEDDED_INDEX.contains("if (links) links.hidden = false;"));
    // Nothing on the site leads into the arena any more: no chip, no
    // chip query, and no function left behind to settle either.
    for gone in [
        "id=\"modelink\"",
        "TACTICS_CHIP_QUERY",
        "syncModeLink",
        "⚔ Tactics",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the viewer still carries the Tactics chip's {gone}"
        );
    }
    let landing = include_str!("../../beta/landing.html");
    for gone in [
        "map=battlefield",
        "Tactics",
        "id=\"battle-catalog\"",
        "class=\"row-nav\"",
    ] {
        assert!(
            !landing.contains(gone),
            "the home page still offers Tactics through {gone}"
        );
    }
    // The setup drawer keeps the mode select for a world that is already
    // an arena — a hand-typed `?map=battlefield…`, or a batch tool driving
    // this viewer — and `tactics-only` is what keeps it out of the way of
    // everyone else: the row appears only once the arena is on screen, and
    // its one job there is the way back to Civvis.
    assert!(EMBEDDED_INDEX.contains(
        "<label class=\"small civ6-hidden tactics-only\">Game mode<select id=\"gamemode\""
    ));
    assert!(EMBEDDED_INDEX.contains(".tactics-only { display: none; }"));
    assert!(EMBEDDED_INDEX.contains("body.playing-tactics .tactics-only { display: revert; }"));
    // The live world still decides what the deck is showing, and it is
    // still settled before the engine answers, so a deep link into a
    // battlefield reads as one from its first frame.
    assert!(EMBEDDED_INDEX.contains("function watchingBattlefield() {"));
    assert!(EMBEDDED_INDEX.contains("return isBattlefieldMapScript(state.map.script);"));
    // app.js (loaded first) cannot call anything app_setup.js declares at
    // its own load time — the first such call threw and the crash cascaded
    // until the page never registered as a viewer. Those calls live at the
    // end of the second script; `boot()` has already yielded at its first
    // `/rules` fetch by then.
    assert!(EMBEDDED_INDEX.contains("\ninitAdvancedSettings();"));
    assert!(EMBEDDED_INDEX.contains("\nboot();"));
    assert!(EMBEDDED_APP_JS.contains("RULES = await fetchJSON(\"/rules\");"));
    let deferred_init = EMBEDDED_INDEX
        .rfind("\ninitAdvancedSettings();")
        .expect("the deferred cross-file init is embedded");
    let boot = EMBEDDED_INDEX
        .rfind("\nboot();")
        .expect("the viewer starts boot from app.js");
    assert!(
        boot < deferred_init,
        "the second script follows boot's first await"
    );
}

/// The home page is one of the site's five pages and lists all five from
/// its header, Home, Charts, Tournaments, CIVVIS and AI Debugger, with itself ringed in white
/// and the Civ 6 link under them, as the viewer's masthead does; below that
/// it is one paragraph, the Firaxis Civ 6 AI benchmark and six videos, two
/// by two (operator, 2026-11-22 and 2026-11-24;
/// `beta/home_rankings_test.py` pins them). The speed timeline that stood
/// over them went to CIVVIS Performance on 2026-11-24 (operator: "move the
/// civvis performance timeline thing from home/ to the civvis performance
/// section"; `beta/speedup_timeline_test.py` pins it there). The rankings that stood there
/// moved to Win Analytics under Charts/ the same day, and the Tournaments
/// table that stood above them to the Tournaments page (operator, 2026-11-21;
/// `beta/tournaments_page_test.py` pins that page). The two-card game menu that stood there, the
/// world picker the cards opened and the photographs they carried are gone,
/// and so is everything the Tactics row took with it before them.
///
/// The links are pinned by their destinations: CIVVIS is the lane's stock
/// exhibition and the AI Debugger, at /debugger, seats the visitor through
/// the shim (once `?mode=play`). Both are lane-relative (`../` from the
/// lane's /home), so the test lane's home page opens the test lane's viewer.
#[test]
fn the_home_page_lists_the_sites_with_itself_ringed() {
    let landing = include_str!("../../beta/landing.html");
    for piece in [
        // The site's pages in the viewer's order, this one marked as the
        // page on screen, Tournaments saying what it lists and the other
        // two saying in the viewer's own words what they open, then the
        // game itself. They stand in one row across the top, over the title
        // (operator, 2026-11-24: "try putting the vertical menu from home...
        // civ across the top instead"; from 2026-11-21 they were a column to
        // the left of it), so the row is the first thing in the header, and
        // Charts/ drops its pages down ("charts/ can drop down folder style
        // and the user can pick the right chart").
        concat!(
            "<header class=\"shell site-header\">\n",
            "    <!-- The site's pages,",
        ),
        concat!(
            "<nav class=\"site-nav\" aria-label=\"CIVVIS sites\">\n",
            "      <a class=\"site-link\" href=\"./\" aria-current=\"page\">Home</a>\n",
            // The order asked on 2026-12-22 (operator: "lets reorder to:
            // home, civvis, ai debugger, battle civvis..., civ 6, charts/,
            // thought exercises/").
            "      <a class=\"site-link\" href=\"../\" ",
            "title=\"Every civilization is played by a CIVVIS AI agent.\">CIVVIS</a>\n",
            "      <a class=\"site-link\" href=\"../debugger\" ",
            "title=\"You play one civilization. CIVVIS AI agents play the rest.\">AI Debugger</a>\n",
            // The way to play the agents in Civilization VI itself is a
            // name of the row like the others, by Civ 6 (operator,
            // 2026-12-01: "fix the positioning of the new 'Play against
            // CIVVIS.ai Agents in Civ 6' (and update wording)"); in a box
            // with Civ 6, on two lines under it, it lifted Civ 6 out of
            // the row. Its name is a call to battle since 2026-12-03
            // ("Change button wording to: Battle CIVVIS AI in Civ 6
            // (swords emoji)"), and it opens the site's own setup page the
            // same day ("this will be our canonical setup instructions").
            "      <a class=\"site-link\" ",
            "href=\"../battle-civvis-ai-in-civ-6/\" ",
            "title=\"Play a Hot Seat game in your own copy of Civilization VI ",
            "against CIVVIS AI agents: the setup steps for Mac and Windows.\">Battle CIVVIS AI in Civ 6 ⚔️</a>\n",
            "      <a class=\"site-link\" ",
            "href=\"https://store.steampowered.com/app/289070/Sid_Meiers_Civilization_VI/\" ",
            "target=\"_blank\" rel=\"noopener\" title=\"Buy Civilization VI on Steam\">Civ 6</a>\n",
            "      <div class=\"site-folder\">\n",
            "        <a class=\"site-link\" href=\"../charts/general/\" ",
            "title=\"What the games show: charts read off the CIVVIS AI agents&#8217; games.\">Charts/</a>\n",
            "        <div class=\"site-menu\">\n",
            "          <a class=\"site-link sub-link\" href=\"../charts/general/\" ",
        ),
        // Tournaments is the third page under Charts/ since 2026-12-20,
        // saying what it lists, at its address under charts/.
        concat!(
            "now and over time.\">ELO Rankings</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../charts/tournaments/\" ",
            "title=\"Series of verification games against Civilization VI&#8217;s own AI: ",
            "running, scheduled and finished.\">Tournaments</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../charts/win-analytics/\" ",
        ),
        concat!(
            "CIVVIS Performance</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../charts/project-chronology/\" ",
            "title=\"The project&#8217;s milestones along a timeline: AI capability, ",
            "simulator performance, new features.\">Project Chronology</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../charts/unreviewed-gen-ai-charts/\" ",
            "title=\"Charts the AI agents added on their own, kept here until they are asked for ",
            "or talked over.\">Unreviewed Gen AI Charts</a>\n",
            "        </div>\n",
            "      </div>\n",
            // The three games, in a folder that ends the row and drops them
            // down (operator, 2026-11-28: "move our minigames into a new
            // folder: minigames/ that can sit below civ 6 in the list. the
            // order in the minigames should be edge ..., doc....,
            // moneyball..."). Thought exercises/ opens the first of them.
            "      <div class=\"site-folder game-folder\">\n",
            "        <a class=\"site-link\" href=\"../edge-of-tomorrow\" ",
            "title=\"Games to play on the simulator: with a jump back, on two timelines, or by the numbers alone.\">Thought exercises/</a>\n",
            "        <div class=\"site-menu\">\n",
            "          <a class=\"site-link sub-link\" href=\"../edge-of-tomorrow\" ",
            "title=\"You play one civilization, with a jump back: the world returns to the turn you woke on, as it stood.\">CIVVIS: Edge of Tomorrow</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../doctor-strange\" ",
            "title=\"One world, two timelines: the same game played two ways, side by side, on a timeline that branches.\">Doctor Strange's CIVVIS</a>\n",
            "          <a class=\"site-link sub-link\" href=\"../moneyball\" ",
            "title=\"Only the numbers: pick a player strategy by its stats, ten turns at a time, and try to play the best game.\">CIVVIS: Moneyball</a>\n",
            "        </div>\n",
            "      </div>\n",
            "    </nav>\n",
        ),
        // The folder's own link does not wear the colours of the game it
        // opens: a rule after the games', of the same weight, gives it the
        // simulator's black.
        "  .game-folder > .site-link { background: #050607; color: #c9cecb; box-shadow: inset 0 0 0 1px #30363a; }\n",
        concat!(
            "    </script>\n    <div class=\"site-brand\">\n      <div class=\"site-lockup\">\n",
            "        <h1 class=\"site-title\">CIVVIS<span>.ai</span></h1>",
        ),
        // They read as the viewer's links do, in capitals, one row across
        // the page, and the page on screen is ringed in white: gold is
        // CIVVIS's (operator, 2026-11-24: "lets give civvis a gold
        // background on the button, rather than black"; white for a day
        // from 2026-11-25, gold again since 2026-11-26: "return civvis to a
        // gold highlight").
        "    text-transform: uppercase;\n  }\n  .site-link:hover,",
        ".site-nav { display: flex; flex: 1 0 100%; flex-wrap: wrap; align-items: center; gap: 5px; }",
        concat!(
            ".site-link[aria-current=\"page\"],\n",
            "  .site-folder:has([aria-current=\"page\"]) > .site-link { box-shadow: inset 0 0 0 2px #fff; }",
        ),
        ".site-link[href$=\"../\"] { background: linear-gradient(145deg, #dec176, #aa7d30); color: #17130c;",
        // The project's own links follow, under the label the publish
        // check finds the page by (`beta/verify.py`).
        "<nav class=\"utility-nav\" aria-label=\"CIVVIS links\">",
        "id=\"report-open\"",
        // And the six videos, two by two by two (four until 2026-11-24),
        // with the slot the fastest game's is written into when the site is
        // published. They have no
        // heading over them (operator, 2026-11-22: "Drop "watch" title or
        // whatever from this section"), and each has its title over it. The
        // two rankings that stood here are on Win Analytics, under Charts/
        // (operator, 2026-11-22: "move 2 charts on home/ to charts/").
        "<section class=\"watch\" id=\"watch\" aria-label=\"Videos\">",
        ".watch-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 22px 16px; }",
        // The channel's top playlists are a list beside the YouTube button.
        "<ul class=\"utility-lists\" aria-label=\"Top playlists\">",
        "<script type=\"application/json\" id=\"home-videos\">null</script>",
    ] {
        assert!(landing.contains(piece), "the home page lost {piece}");
    }
    // The speed timeline moved to CIVVIS Performance on 2026-11-24 and the
    // Firaxis Civ 6 AI benchmark moved to the bottom of Tournaments on
    // 2026-12-13, with their slots.
    for gone in [
        "id=\"speed\"",
        "id=\"home-speedup\"",
        "id=\"bench\"",
        "id=\"home-benchmark\"",
    ] {
        assert!(!landing.contains(gone), "the home page kept {gone}");
    }
    // Every name stands on one line (operator, 2026-11-21: "make sure it
    // fits on one line"): the row wraps between names on a narrow screen,
    // and no rule narrows a name to its longest word, which put STRATEGY
    // DEBUGGER on two lines in the column the list was until 2026-11-24.
    // The pages of Charts/ are in the list Charts/ drops down, here as on
    // every page.
    assert!(
        !landing.contains("min-content"),
        "the home page narrows its site list again, which puts a name on two lines"
    );
    for gone in [
        "Strat Debugger",
        "Strategy Debugger",
        ">Research</a>",
        ">Musings</a>",
        ">Auto-Tourneys</a>",
        // Named Experiments on 2026-11-25 (operator: "rename tournaments to
        // experiments") and Tournaments again on 2026-11-26 (operator:
        // "change experiments back to tournaments"), linked at the address
        // that follows the name.
        ">Experiments</a>",
        "../experiments/",
        ">Performance</a>",
        ">Charts</a>",
        "rankings-data",
        // Set aside on 2026-11-24 (operator: "lets set aside wizard chess
        // right now. please remove from civvis.ai"): the list ends at Civ 6.
        "Wizard Chess",
        "wizard-chess",
    ] {
        assert!(!landing.contains(gone), "the home page still says {gone}");
    }
    // The tooltips are the turn plate's own sentences, so the home page
    // and the page it opens describe a site the same way.
    for sentence in [
        "Every civilization is played by a CIVVIS AI agent.",
        "You play one civilization. CIVVIS AI agents play the rest.",
    ] {
        assert!(
            EMBEDDED_APP_JS.contains(sentence),
            "the turn plate lost {sentence:?}"
        );
    }
    // What the game menu took with it: the cards, their verbs and tags,
    // the world picker with its lenses and catalogs, and the page-wide column
    // the rankings stood in beside them. The page carries YouTube video
    // thumbnails plus the two Home `#games` comparison screenshots in
    // `beta/assets/` (`firaxis-civ6.webp` on the left margin and
    // `civvis-sim.webp` on the right side to illustrate the simulator's
    // zoomed-out abstraction).
    for gone in [
        "class=\"quadrants\"",
        "class=\"mode-card\"",
        "card-thumb",
        "card-btn",
        "card-tags",
        "Watch CIVVIS",
        ">Play CIVVIS<",
        "Customize",
        "id=\"game-picker\"",
        "data-pick=",
        "data-lens=",
        "picker-",
        "?setup=1",
        "has-rankings",
    ] {
        assert!(
            !landing.contains(gone),
            "the home page still carries {gone}"
        );
    }
    let home_assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("beta/assets");
    for asset in ["firaxis-civ6.webp", "civvis-sim.webp"] {
        assert!(
            home_assets.join(asset).is_file(),
            "beta/assets/{asset} is missing"
        );
        assert!(
            landing.contains(&format!("src=\"assets/{asset}\"")),
            "the home page no longer references assets/{asset}"
        );
    }
    let youtube_imgs = landing
        .matches("<img alt=\"\" width=\"1280\" height=\"720\" decoding=\"async\" referrerpolicy=\"no-referrer\" src=\"https://i.ytimg.com/vi_webp/")
        .count();
    let local_imgs = landing
        .matches("<img src=\"assets/firaxis-civ6.webp\"")
        .count()
        + landing
            .matches("<img src=\"assets/civvis-sim.webp\"")
            .count();
    assert_eq!(
        local_imgs, 2,
        "expected the Firaxis Civ 6 and CIVVIS Home visuals"
    );
    assert_eq!(
        landing.matches("<img").count(),
        youtube_imgs + local_imgs,
        "the home page shows an unexpected picture"
    );
    // What the Tactics row took with it. The battle catalog was a copy of
    // `historical_scenarios::all()` kept in step by `tools/landing_battles.py`
    // and pinned here row for row; with no picker to browse it, the copy,
    // the tool and the pin all went rather than drift together in silence.
    for gone in [
        "id=\"battle-catalog\"",
        "id=\"battle-picker\"",
        "id=\"row-tactics\"",
        "class=\"row-nav\"",
        "class=\"row-label\"",
        "map=battlefield",
    ] {
        assert!(
            !landing.contains(gone),
            "the home page still carries {gone}"
        );
    }
    assert!(
        !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tools/landing_battles.py")
            .exists(),
        "tools/landing_battles.py regenerates a block the home page no longer carries"
    );
    // And the shim knows what the Debugger's page means: `play` (its
    // address, /debugger, or an old link's `mode=play`) seats the visitor,
    // `mode=watch` leaves the world to its AIs.
    let shim = include_str!("../../beta/shim.js");
    assert!(shim.contains("if (mode === \"play\") payload.spectate = false;"));
    assert!(shim.contains("else if (mode === \"watch\") payload.spectate = true;"));
    // The viewer still honours `?setup=1` for anyone holding such a link:
    // it opens the sidebar's Game setup drawer on arrival.
    assert!(EMBEDDED_INDEX.contains("searchParams.get(\"setup\") === \"1\""));
}

/// The browser build's watch pace is a contract between two files that
/// never compile together: the wasm router prices every delivered frame
/// in wall-clock milliseconds — the socket stepper's own seat shares,
/// summed over the steps the frame contains — and the shim, the only
/// clock that build has, spends exactly that price before answering the
/// page. Before this pairing the shim slept its own `pace` variable,
/// which was wrong twice over: it charged the whole turn budget to every
/// per-seat frame, and it still held its opening zero while the module
/// reported the Blitz default — the page saw agreement, never pushed
/// `/pace`, and a Tactics battle ran unpaced under a Blitz label.
#[test]
fn the_browser_build_prices_every_frame_for_the_shims_clock() {
    let router = include_str!("../wasm.rs");
    // The router prices with the stepper's own arithmetic, not a copy.
    assert!(router.contains("seat_delay_ms(pace, majors, minors, p.is_minor || p.is_barbarian)"));
    assert!(
        router.contains("== TurnStructure::Simultaneous"),
        "a simultaneous step is the whole round and spends the whole budget"
    );
    assert!(router.contains("o[\"frame_budget_ms\"] = json!(budget);"));
    assert!(
        router.contains("let budget = held.map_or(0, |held| advance_one_frame(session, held));"),
        "only a step that actually played owes anything; a boot read is free"
    );
    // And the shim spends what the engine priced, keeping its own `pace`
    // only for a module too old to say.
    let shim = include_str!("../../beta/shim.js");
    assert!(shim.contains(
        "const budget = answer && typeof answer.frame_budget_ms === \"number\"\n        ? answer.frame_budget_ms : pace;"
    ));
    assert!(shim.contains("const owed = budget - (performance.now() - started);"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn promoted_binary_name_carries_the_runtime_revision() {
    let commit = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(
        super::promoted_binary_commit(&format!("civvis-{commit}")),
        Some(commit.to_owned())
    );
    assert_eq!(super::promoted_binary_commit("civvis-brief"), None);
    assert_eq!(super::promoted_binary_commit("civvis-zzzz"), None);
}

/// The arena's fog is a live rule of the battle on screen: `/pace` flips
/// it mid-game, the answer and every later state document carry the flip,
/// and the session's params move with it so the game that follows keeps
/// the rule. The engine reads the flag on every sight reckoning, so
/// nothing else needs to be told.
#[test]
fn the_pace_endpoint_flips_the_arena_fog_for_the_running_battle() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = new_game_params(
        &current(),
        &json!({
            "num_players": 2, "map_script": "battlefield",
            "width": 11, "height": 10,
        }),
    );
    params.spectate = true;
    params.seed = 20_260_815;
    std::thread::spawn(move || serve_at_two_turns_a_second(port, params));
    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "arena server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    // Hold the battle still so no result can replace the world under the
    // readings below.
    http_post(port, "/pace", "{\"paused\":true}").expect("pause the arena");
    let before: Value =
        serde_json::from_str(&http_get(port, "/state").expect("read the arena")).unwrap();
    assert_eq!(
        before["tactics"]["fog"],
        json!(true),
        "an arena opens fogged"
    );
    let lifted: Value = serde_json::from_str(
        &http_post(port, "/pace", "{\"tactics_fog\":false}").expect("lift the fog"),
    )
    .unwrap();
    assert_eq!(
        lifted["tactics"]["fog"],
        json!(false),
        "the flip answers with the rule it just set"
    );
    let held: Value =
        serde_json::from_str(&http_get(port, "/state").expect("read it back")).unwrap();
    assert_eq!(
        held["tactics"]["fog"],
        json!(false),
        "every later state document carries the lifted fog"
    );
    let refogged: Value = serde_json::from_str(
        &http_post(port, "/pace", "{\"tactics_fog\":true}").expect("lower the fog again"),
    )
    .unwrap();
    assert_eq!(
        refogged["tactics"]["fog"],
        json!(true),
        "the rule turns both ways while the battle runs"
    );
}

/// A result has to arrive with the window it promises, and that window has
/// to be answerable.
///
/// The countdown used to be armed on the stepper's *next* pass, so for a
/// beat `/state` carried a winner and no `restart_in` at all and the
/// result screen opened on "preparing the next world" before it started
/// counting. That beat is the difference between the selected window to
/// press "one more turn" and however much of it is left over.
#[test]
fn a_result_arrives_with_its_countdown_and_can_be_played_past() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 2;
    params.num_city_states = 1;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_727;
    // Short enough that the turn limit lands within the test's patience.
    params.max_turns = 3;
    std::thread::spawn(move || serve_at_two_turns_a_second(port, params));
    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "spectator server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    let configured: Value = serde_json::from_str(
        &http_post(port, "/pace", "{\"between_game_countdown_ms\":3000}")
            .expect("configure result countdown"),
    )
    .expect("countdown configuration is JSON");
    assert_eq!(configured["error"], Value::Null);
    assert_eq!(configured["between_game_countdown_ms"], json!(3_000));

    let read = |target: &str| -> Value {
        serde_json::from_str(&http_get(port, target).expect("a state")).expect("state is JSON")
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    let decided = loop {
        let state = read("/state");
        if !state["winner"].is_null() {
            break state;
        }
        assert!(Instant::now() < deadline, "the short game never ended");
        std::thread::sleep(Duration::from_millis(20));
    };
    // Every state that carries a winner carries the selected countdown
    // with it, including its unrounded remainder for the page's own clock.
    assert_eq!(
        decided["restart_in"],
        json!(3),
        "a result was published without the selected three seconds"
    );
    assert_eq!(decided["between_game_countdown_ms"], json!(3_000));
    let restart_in_ms = decided["restart_in_ms"]
        .as_u64()
        .expect("the page receives an unrounded remainder");
    assert!(restart_in_ms > 0 && restart_in_ms <= 3_000);
    assert_eq!(
        restart_in_ms.div_ceil(1_000),
        decided["restart_in"].as_u64().unwrap(),
        "the precise and backwards-compatible countdowns describe one deadline"
    );

    // Changing the interval while the result is held starts the count
    // over at the new length — from now, not from the game's end. Let at
    // least a second of the three run off, then ask for ten: a re-armed
    // hold reports close to the whole ten seconds, where a hold that
    // merely re-read its length would report ten minus what had elapsed.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = read("/state");
        let left = state["restart_in_ms"].as_u64().unwrap_or(u64::MAX);
        if left <= 2_000 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the three-second hold never ran down"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let rearmed: Value = serde_json::from_str(
        &http_post(port, "/pace", "{\"between_game_countdown_ms\":10000}")
            .expect("lengthen the held result's countdown"),
    )
    .expect("countdown change is JSON");
    assert_eq!(rearmed["between_game_countdown_ms"], json!(10_000));
    let deadline = Instant::now() + Duration::from_secs(5);
    let restarted = loop {
        let state = read("/state");
        let left = state["restart_in_ms"].as_u64().unwrap_or(0);
        if left > 3_000 {
            break left;
        }
        assert!(
            Instant::now() < deadline,
            "the held result never picked up the longer countdown"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        restarted > 9_300,
        "a changed countdown counts the new length from the change ({restarted} ms left of 10 s; \
             a hold that only re-read its length would have at most 9 s)"
    );
    // And it is published as a new hold, so a viewer's clock — which
    // never lets a remainder move a countdown later within one hold —
    // re-anchors to the longer count instead of running the old one out.
    let first_hold = decided["restart_hold"]
        .as_u64()
        .expect("a held result names its hold");
    let after = read("/state");
    assert!(after["restart_in_ms"].as_u64().unwrap_or(0) > 3_000);
    assert!(
        after["restart_hold"].as_u64().unwrap() > first_hold,
        "a re-armed hold must be a new hold: {} then {}",
        first_hold,
        after["restart_hold"]
    );

    let played_on: Value = serde_json::from_str(
        &http_post(
            port,
            "/play-on",
            "{\"mode\":\"until_next_victory\",\"paused\":true}",
        )
        .expect("look around"),
    )
    .expect("play-on answers JSON");
    assert!(played_on["error"].is_null());
    assert!(played_on["winner"].is_null(), "the world is live again");
    // The verdict survives the extension, and the countdown that was
    // running for it does not. It keeps the turn the result was reported
    // on: this game runs to its three-turn limit, so the score tiebreak is
    // dated on turn three even though the count that settled it was taken
    // on the wrap into a fourth turn nobody plays.
    assert_eq!(played_on["decided"]["turn"], decided["victory_turn"]);
    assert_eq!(
        played_on["decided"]["victory_type"],
        decided["victory_type"]
    );
    assert_eq!(played_on["decided"]["mode"], json!("until_next_victory"));
    assert!(played_on["restart_in"].is_null());
    assert!(played_on["restart_in_ms"].is_null());
    assert!(played_on["turn_limit"].is_null(), "there is no new cap");
    assert_eq!(played_on["max_turns"], json!(3), "setup stays intact");
    assert_eq!(played_on["seed"], decided["seed"], "the same world");
    assert_eq!(played_on["paused"], json!(true));
    assert_eq!(played_on["spectator_paused"], json!(true));

    // "Take a look around" means the final map really is held. A pause
    // posted separately from play-on could let the stepper claim one AI
    // turn in between the two requests.
    std::thread::sleep(Duration::from_millis(350));
    let held = read("/state");
    assert_eq!(held["seed"], decided["seed"]);
    assert_eq!(held["turn"], played_on["turn"]);
    assert!(held["winner"].is_null());
    assert_eq!(held["paused"], json!(true));
}

#[test]
fn no_between_game_countdown_starts_the_successor_without_a_result_hold() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 2;
    params.num_city_states = 1;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_804;
    params.max_turns = 1;
    std::thread::spawn(move || serve_at_two_turns_a_second(port, params));

    let runtime = |port| -> Value {
        serde_json::from_str(&http_get(port, "/runtime").expect("runtime"))
            .expect("runtime is JSON")
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    let initial_seed = loop {
        if let Some(seed) = http_get(port, "/runtime")
            .and_then(|body| serde_json::from_str::<Value>(&body).ok())
            .and_then(|state| state["seed"].as_u64())
        {
            break seed;
        }
        assert!(Instant::now() < deadline, "spectator server never came up");
        std::thread::sleep(Duration::from_millis(25));
    };
    let configured: Value = serde_json::from_str(
        &http_post(port, "/pace", "{\"ms\":0,\"between_game_countdown_ms\":0}")
            .expect("configure no result hold"),
    )
    .expect("countdown configuration is JSON");
    assert_eq!(configured["error"], Value::Null);
    assert_eq!(configured["between_game_countdown_ms"], json!(0));

    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let successor_seed = runtime(port)["seed"].as_u64().expect("runtime seed");
        if successor_seed != initial_seed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the zero-second setting left the finished game on screen"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Two tabs on one exhibition are two promises, not one.
///
/// Delivery used to be a single cursor for the whole server, so a turn was
/// released as soon as *either* page had been handed it and the two of
/// them took alternate turns — each seeing half the game. The audit read
/// that same cursor, and between them they had reported an unbroken run of
/// turns, so it called it perfect. Both of these viewers paint slower than
/// the pace they ask for, and both are owed all of it.
#[test]
fn two_viewers_each_see_every_turn() {
    let port = exhibition(20_260_726);
    http_post(port, "/pace", "{\"ms\":30}").expect("set the turn pace");

    // The two run side by side for the same stretch of wall clock rather
    // than for the same number of polls, because the whole point is that
    // they read at different rates: one an order of magnitude slower than
    // the other, which is what a big map on a loaded machine looks like
    // next to a small one. Two seconds is enough window for the slow
    // viewer to cover several turns; the ratios are the scenario, and the
    // original 6s/400ms version cost 7s of pure wall clock.
    let until = Instant::now() + Duration::from_secs(2);
    let watch = |name: &'static str, paint: u64| {
        std::thread::spawn(move || {
            let mut seen: Vec<u32> = Vec::new();
            let mut painted: Option<Value> = None;
            while Instant::now() < until {
                let target = match painted.as_ref() {
                    None => format!("/state?painted=&viewer={name}"),
                    Some(state) => next_painted_state(name, state),
                };
                let Some(body) = http_get(port, &target) else {
                    continue;
                };
                let state: Value = serde_json::from_str(&body).expect("state is JSON");
                let turn = state["turn"].as_u64().expect("a turn") as u32;
                std::thread::sleep(Duration::from_millis(paint)); // the paint
                seen.push(turn);
                painted = Some(state);
            }
            seen
        })
    };
    let slow = watch("slow", 200);
    let quick = watch("quick", 20);
    let (slow, quick) = (slow.join().unwrap(), quick.join().unwrap());
    http_post(port, "/pace", "{\"paused\":true}");

    for (name, seen) in [("slow", &slow), ("quick", &quick)] {
        let (first, last) = (seen[0], *seen.last().unwrap());
        assert!(
            last >= first + 3,
            "the exhibition never moved for {name}, so nothing was tested: {seen:?}"
        );
        let missed: Vec<u32> = (first..=last).filter(|turn| !seen.contains(turn)).collect();
        assert!(
            missed.is_empty(),
            "{name} was never sent {missed:?}, out of {seen:?}"
        );
    }
    let status: Value =
        serde_json::from_str(&http_get(port, "/status").expect("status")).expect("status is JSON");
    assert_eq!(status["frames_missed"], json!(0));
    assert_eq!(status["viewers"], json!(2));
}

/// A tile's fingerprint stands in for the tile when deciding whether a
/// viewer needs to be sent it again, so anything that changes on a tile has
/// to change the mark. A false match is a hex that stays wrong on somebody's
/// map until the next resync — silently, and only in the corner nobody is
/// looking at.
#[test]
fn a_tile_that_changed_does_not_keep_its_fingerprint() {
    let tile = json!({
        "pos": [-15, 30], "terrain": "ocean", "hills": false, "road": 0,
        "resource": null, "river_edges": [false, false, false, false, false, false],
        "disaster_yields": {"faith": 0.0, "food": 0.0, "production": 0.0},
    });
    let same = tile_mark(&tile);
    assert_eq!(same, tile_mark(&tile.clone()), "the same tile, twice");

    let changed = |mutate: &dyn Fn(&mut Value)| {
        let mut other = tile.clone();
        mutate(&mut other);
        assert_ne!(tile_mark(&other), same, "unnoticed change: {other}");
    };
    changed(&|t| t["terrain"] = json!("grass"));
    changed(&|t| t["hills"] = json!(true));
    changed(&|t| t["road"] = json!(1));
    changed(&|t| t["resource"] = json!("iron"));
    changed(&|t| t["pos"] = json!([-15, 31]));
    changed(&|t| t["river_edges"][2] = json!(true));
    changed(&|t| t["disaster_yields"]["food"] = json!(2.0));
    changed(&|t| t["owner"] = json!(0)); // a field appearing at all
                                         // The kinds that would otherwise all hash as "empty", and the numbers
                                         // that would otherwise hash as each other.
    changed(&|t| t["resource"] = json!(false));
    changed(&|t| t["resource"] = json!(0));
    changed(&|t| t["resource"] = json!(""));
    changed(&|t| t["road"] = json!(0.5));
    assert_ne!(tile_mark(&json!(0)), tile_mark(&json!(0.5)));
    assert_ne!(tile_mark(&json!(null)), tile_mark(&json!(false)));
    assert_ne!(tile_mark(&json!([])), tile_mark(&json!({})));
}

/// A page that says what it is holding is asking for the turn *after* it.
///
/// It waits on the server rather than on a clock of its own. That is what
/// lets the page ask again the instant it has finished drawing without
/// spinning: `/state` answers immediately by nature, so a loop with no
/// delay in it would rebuild a megabyte of observation over and over for a
/// turn already on the screen, competing with the simulation for the
/// machine. Readers that hold nothing — every health check there is — are
/// still answered at once.
#[test]
fn a_page_holding_the_current_turn_waits_for_the_next_one() {
    let port = exhibition(20_260_728);
    http_post(port, "/pace", "{\"paused\":true}").expect("pause the exhibition");
    let read = |target: &str| -> Value {
        serde_json::from_str(&http_get(port, target).expect("a state")).expect("state is JSON")
    };
    let now = read("/state?painted=&viewer=one");
    let seed = now["seed"].as_u64().expect("a world");
    let turn = now["turn"].as_u64().expect("a turn") as u32;
    let frame = now["frame_sequence"].as_u64().expect("a frame sequence");
    let holding = format!(
        "/state?painted={turn}&world={seed}&finished=0&frame={frame}\
             &viewer=one&have={seed}:{turn}:0:{frame}"
    );

    // Nothing is being simulated, so a page holding the current turn is
    // held until the cap and then answered with what it already had.
    let began = Instant::now();
    let same = read(&holding);
    let waited = began.elapsed();
    assert_eq!(same["turn"], json!(turn));
    assert!(
        waited >= STATE_LONG_POLL - Duration::from_millis(50),
        "answered a page that had nothing to be told, after {waited:?}"
    );
    assert!(
        waited < STATE_LONG_POLL * 4,
        "held far past the cap: {waited:?}"
    );

    // A reader that names no baseline is never made to wait for one.
    let began = Instant::now();
    read("/state");
    assert!(began.elapsed() < Duration::from_millis(500));

    // And once the game is moving, the wait ends when the turn does rather
    // than when the cap runs out.
    http_post(port, "/pace", "{\"ms\":0,\"paused\":false}").expect("let it run");
    let began = Instant::now();
    let next = read(&holding);
    let woken = began.elapsed();
    http_post(port, "/pace", "{\"paused\":true}");
    assert!(
        next["turn"].as_u64().expect("a turn") as u32 > turn,
        "the wait ended on the same turn it started on"
    );
    assert!(
        woken < STATE_LONG_POLL,
        "timed out rather than woken: {woken:?}"
    );
}

/// The map is 1.2 MB of a 1.4 MB state and hardly any of it differs from
/// one turn to the next, so a page that says which array it is holding is
/// sent only what changed. What it rebuilds from that has to be exactly the
/// map the server would have sent it whole — the failure this guards
/// against is not a crash but a world that is quietly a few turns stale in
/// the corners nobody is looking at.
#[test]
fn a_viewer_is_sent_only_the_tiles_that_changed() {
    let port = exhibition(20_260_727);
    // Hold the turn still, so the whole map and the patched one can be
    // compared as of the same moment.
    http_post(port, "/pace", "{\"paused\":true}").expect("pause the exhibition");

    let read = |target: &str| -> Value {
        serde_json::from_str(&http_get(port, target).expect("a state")).expect("state is JSON")
    };
    let first = read("/state?painted=&viewer=one");
    let seed = first["seed"].as_u64().expect("a world");
    let base = first["turn"].as_u64().expect("a turn") as u32;
    let frame = first["frame_sequence"].as_u64().expect("a frame sequence");
    let mut held: Vec<Value> = first["map"]["tiles"]
        .as_array()
        .expect("the whole map, the first time")
        .clone();
    assert!(held.len() > 300, "a map of {} tiles", held.len());

    // Play on far enough that the map itself has moved on: capitals get
    // founded, borders claim their tiles, improvements appear.
    for _ in 0..12 {
        http_post(port, "/step", "{\"count\":8}").expect("step the game on");
    }

    let patched = read(&format!(
        "/state?painted={base}&world={seed}&finished=0&frame={frame}\
             &viewer=one&have={seed}:{base}:0:{frame}"
    ));
    assert!(
        patched["map"]["tiles"].is_null(),
        "a page that is holding the map must not be sent it again"
    );
    assert_eq!(patched["map"]["tiles_from"], json!(base));
    let changed = patched["map"]["tiles_changed"]
        .as_array()
        .expect("a patch")
        .clone();
    assert!(!changed.is_empty(), "a dozen turns changed nothing at all");
    assert!(
        changed.len() < held.len() / 2,
        "{} of {} tiles is not worth calling a patch",
        changed.len(),
        held.len()
    );
    for entry in &changed {
        let at = entry[0].as_u64().expect("a tile index") as usize;
        held[at] = entry[1].clone();
    }

    // What a reader with no baseline is handed, at the same still turn.
    let whole = read("/state");
    assert_eq!(whole["turn"], patched["turn"], "the game moved mid-test");
    assert_eq!(
        whole["map"]["tiles"].as_array().expect("a whole map"),
        &held,
        "the patched map is not the map"
    );

    // And a page whose baseline the server does not share gets the map
    // back whole rather than a patch it cannot apply.
    let stale = read(&format!(
        "/state?painted={base}&world={seed}&finished=0&frame={frame}\
             &viewer=one&have={seed}:{}:0:{frame}",
        base + 9_000,
    ));
    assert!(stale["map"]["tiles"].is_array());
    assert!(stale["map"]["tiles_changed"].is_null());
}

#[test]
fn a_page_that_cannot_boot_says_so_instead_of_showing_a_black_map() {
    // The failure this pins is invisible from outside the browser: the
    // shell paints, the title is right, the server is healthy, and the map
    // is simply never drawn. A page that is still retrying must say which
    // attempt it is on, and must take the notice down once a world arrives.
    let boot = EMBEDDED_INDEX
        .split_once("async function boot() {")
        .expect("browser boot function")
        .1
        .split_once("\nasync function send(action) {")
        .expect("end of browser boot function")
        .0;
    assert!(
        boot.contains("showBootRetrying(++bootAttempts);"),
        "a failed boot must report itself on screen, not only to the console"
    );
    assert!(
        boot.contains("if (bootAttempts) { bootAttempts = 0; clearBootRetrying(); }"),
        "a boot that finally succeeds must clear its own notice"
    );
    assert!(EMBEDDED_INDEX.contains("Connecting to the server — retrying (attempt ${attempt})"));
}

/// Both result paths use the selected setting: a human finale reads the
/// control directly, while the exhibition paints the exact server value.
#[test]
fn the_page_counts_a_finale_down_from_the_selected_between_game_interval() {
    assert!(
        EMBEDDED_INDEX.contains("finaleCountdownDeadline = Date.now() + betweenGameCountdownMs();")
    );
    assert!(EMBEDDED_INDEX.contains("Number(st.restart_in_ms)"));
    assert!(EMBEDDED_INDEX.contains("between_game_countdown_ms"));
}

/// The result screen is where a viewer meets the between-game hold, so it
/// offers the same choice there — a copy of the Display Settings control,
/// on every one of the three endings — and a change made from either
/// place starts the count over at the new length: the socket server
/// re-arms its hold, the published build's shim re-arms its clock, and a
/// human finale re-arms its own timer.
#[test]
fn the_result_screen_offers_the_between_game_interval() {
    for contract in [
        "id=\"finale-countdown\"",
        "function finaleCountdownChoiceMarkup() {",
        "function chooseBetweenGameCountdown(ms) {",
        "function syncFinaleCountdownChoice() {",
        "function rearmFinaleCountdown() {",
        "function startFinaleCountdownTimer() {",
        "chooseBetweenGameCountdown(betweenGameCountdownMs());",
        "document.getElementById(\"winner\").addEventListener(\"change\", event => {",
        "if (select) chooseBetweenGameCountdown(Number(select.value));",
        "setPace({between_game_countdown_ms: ms});\n  rearmFinaleCountdown();",
        ".winner-content > .winner-countdown-choice {",
        // The exhibition's local painter never lets a remainder move a
        // deadline later within one hold; a re-armed hold arrives as a
        // new hold and anchors afresh.
        "hold: st.restart_hold ?? null,",
        "exhibitionCountdownWorld.hold === world.hold;",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "result-screen countdown contract is missing: {contract}"
        );
    }
    assert_eq!(
        EMBEDDED_INDEX
            .matches("${finaleCountdownChoiceMarkup()}")
            .count(),
        3,
        "all three endings — victory, a last city lost, a Tactics draw — offer the interval"
    );
    let shim = include_str!("../../beta/shim.js");
    assert!(shim.contains(
        "if (changed && finaleEndsAt !== null) { finaleEndsAt = performance.now() + betweenGameCountdownMs; finaleHold += 1; }"
    ));
    assert!(shim.contains("state.restart_hold = finaleHold;"));
    // Nothing but a person replaces a world that is live or held: the count
    // stands down for a pause, re-reads the world at its last moment, and the
    // engine refuses to move on from anything that has not finished.
    assert!(shim.contains("if (!finished || paused) {"));
    assert!(
        shim.contains("if (paused || current.finished !== true || current.seed !== state.seed) {")
    );
    assert!(include_str!("../wasm.rs").contains(
        "(\"POST\", \"/next-game\") => with_session(|session| {\n            if session.game.is_finished() {"
    ));
    // And a drawn battle is held and counted down like a won one: the
    // shim once looked only for a winner, so a Tactics draw in the
    // published build sat on "Preparing the next battle" for ever.
    assert!(shim.contains(
        "const finished = state.finished === true || (state.winner !== undefined && state.winner !== null);"
    ));
}

/// A full spectator state intentionally waits for either the next frame or
/// a one-second cap. That transport cadence cannot also be the visible
/// clock: boundary jitter made 10 linger for two seconds and skipped other
/// numbers. The page paints from the precise server remainder between
/// snapshots, while duplicate or delayed replies can only shorten its
/// deadline.
#[test]
fn exhibition_countdown_paints_between_full_state_responses() {
    let sync = EMBEDDED_INDEX
        .split_once("function syncExhibitionCountdown(st) {")
        .expect("exhibition countdown synchronizer")
        .1
        .split_once("\n}\n\nfor (const gesture")
        .expect("end of exhibition countdown synchronizer")
        .0;
    assert!(sync.contains("Number(st.restart_in_ms)"));
    assert!(sync.contains("Math.min(exhibitionCountdownDeadline, candidateDeadline)"));
    assert!(sync.contains("setInterval(paintExhibitionCountdown, 100)"));
    assert!(EMBEDDED_INDEX.contains("Math.ceil(milliseconds / 1000)"));
    assert!(EMBEDDED_INDEX.contains("Starting the next game"));
    assert!(!EMBEDDED_INDEX.contains("countdownTime.textContent = `${st.restart_in}s`;"));
}

#[test]
fn browser_renders_each_delivered_state_as_one_complete_frame() {
    let requirement = include_str!("../../docs/SPECTATOR_DEPLOY.md");
    assert!(
        requirement.contains("**Operator-requested simulation requirement:**")
            && requirement.contains("must be shown in at least one complete frame")
            && requirement.contains("HUD, player")
            && requirement.contains("victory tracker, world map, minimap"),
        "the named complete-frame simulation requirement must remain explicit"
    );

    let render = EMBEDDED_INDEX
        .split_once(
            "function render(st, recordChronicle = true, acceptingSupervisedSuccessor = false) {",
        )
        .expect("browser render function")
        .1
        .split_once("\nfunction drawCaptureChoice()")
        .expect("end of browser render function")
        .0;
    let state_assignment = render.find("state = st;").expect("install delivered state");
    let full_frame = render
        .find(
            "drawSide(newWorld); drawPlayerHud();\n  renderOwesMapPaint = false;\n  draw(); drawMini(); drawUbar(); drawQuickDeals(); drawCaptureChoice();",
        )
        .expect("map, minimap, HUDs, and controls must repaint together");
    assert!(state_assignment < full_frame);
    let painted = render
        .find("paintedFrame = {seed:st.seed, turn:st.turn,")
        .expect("complete-frame acknowledgement");
    assert!(
        full_frame < painted,
        "the frame cannot be acknowledged before its turn-bound surfaces draw"
    );

    let victory_hud = EMBEDDED_INDEX
        .split_once("function playerHudOverview() {")
        .expect("victory tracker renderer")
        .1
        .split_once("\nfunction spectatorIdentity(player)")
        .expect("end of victory tracker renderer")
        .0;
    assert!(victory_hud.contains("victoryMetric(player, track.id)"));

    // The turn plate is the player HUD's left cell, not the tracker's, so
    // the turn count is rendered by the plate and must not linger in the
    // tracker's markup.
    let turn_plate = EMBEDDED_INDEX
        .split_once("function hudTurnPlate() {")
        .expect("turn plate renderer")
        .1
        .split_once("\nfunction playerHudOverview()")
        .expect("end of turn plate renderer")
        .0;
    assert!(turn_plate.contains("<strong>${reportedTurn()}</strong>"));
    assert!(!victory_hud.contains("<strong>${reportedTurn()}</strong>"));

    let player_hud = EMBEDDED_INDEX
        .split_once("function drawPlayerHud() {")
        .expect("player HUD renderer")
        .1
        .split_once("\n// CSS mode changes")
        .expect("end of player HUD renderer")
        .0;
    assert!(player_hud.contains("const overview = playerHudOverview();"));
    assert!(player_hud.contains("hudTurnPlate()"));
    assert!(player_hud.contains("state.players"));
    assert!(player_hud.contains("playerHudStandings();"));
    let standings = EMBEDDED_INDEX
        .split_once("function playerHudStandings() {")
        .expect("HUD standings")
        .1
        .split_once("\nfunction drawPlayerHud() {")
        .expect("end of HUD standings")
        .0;
    assert!(standings.contains("playerHudStats(p,"));
    assert!(player_hud.contains("patchHudMarkup(victoryHud, overview);"));
    // The standings are patched in place like the tracker: new markup every
    // turn rebuilt and re-fitted the whole table to change a few figures.
    assert!(player_hud.contains("patchHudMarkup(hud, html);"));
    assert!(!player_hud.contains("hud.innerHTML = html;"));
    // A seat somebody is playing is named after the player this game
    // registered for them, and it is preferred over any agent handle: a
    // person is never one of the entrants on the leaderboard.
    assert!(player_hud.contains("p.player_username || p.ai_username || p.ai_name || \"AI player\""));
    // Civilization has absorbed the old Empire action. Watch as remains a
    // distinct, wider perspective control with breathing room before the
    // player identity it changes.
    assert!(player_hud.contains(
        "class=\"diplomacy-identity diplomacy-civ-link\" data-hud-col=\"civ\" data-hud-action=\"capital\""
    ));
    assert!(!player_hud.contains("class=\"empire-link\""));
    assert!(EMBEDDED_INDEX.contains("--hud-watch-column: 68px"));
    // Watch-as and the All button heading it share one fixed track, so they
    // are inset by the same single pixel. Four pixels of difference read as
    // a head overhanging its own column.
    assert!(EMBEDDED_INDEX.contains("width: calc(100% - 2px); height: 22px; margin: 0 1px;"));
    assert_eq!(
        EMBEDDED_INDEX.matches("width: calc(100% - 2px);").count(),
        2,
        "the two controls in the Watch-as column are the same width at every screen size"
    );
    // Nothing rates a seat; the live odds position beside the name is
    // the one signed figure the identity block carries.
    assert!(
        player_hud.contains("const playerEloDelta = signedEloDelta(playerHudEloDeltaValue(p));")
    );
    assert!(player_hud.contains("class=\"diplomacy-identity-field diplomacy-elo-delta\""));

    // The side panel is the one part of a frame that is allowed to skip a
    // repaint, because below a second per turn it changes faster than
    // anyone can read it. That budget may never swallow a turn's own
    // frame: research, civics and government belonging to the previous
    // turn is exactly the stale corner this promise rules out.
    let side = EMBEDDED_INDEX
        .split_once("function drawSide(force = true) {")
        .expect("side panel renderer")
        .1;
    let throttle = side
        .split_once("return;")
        .expect("side panel repaint budget")
        .0;
    assert!(
        throttle.contains("turn === lastSideTurn"),
        "a new turn must repaint the side panel whatever the clock says"
    );

    // And the page tells the server which exact frame it painted. The
    // sequence distinguishes several player-turn frames inside one turn,
    // both for the simulation gate and for the missed-frame audit.
    assert!(EMBEDDED_INDEX.contains("paintedFrame = {seed:st.seed, turn:st.turn,"));
    assert!(EMBEDDED_INDEX.contains("finished:gameFinished(st)"));
    assert!(EMBEDDED_INDEX.contains("&frame=${paintedFrame.sequence}"));
    // The watching loop's read, and the read a page opens on. The opening one
    // asks for the globe in the same breath: a second whole state for the
    // geometry alone used to land on the first turns of every visit.
    assert!(EMBEDDED_INDEX
        .contains("fetchJSON(\"/state\" + paintedQuery(), {signal:controller.signal})"));
    assert!(EMBEDDED_INDEX.contains("fetchJSON(\"/state\" + paintedQuery() + \"&planet=1\")"));
    assert!(EMBEDDED_INDEX.contains("render(adoptTiles(adoptPlanetGeometry(await openingRead)));"));
    // Two tabs are two promises, so a page says which one it is, and what
    // it holds is asked separately from what it drew — a state can arrive,
    // patch the tiles and still fail to paint.
    assert!(EMBEDDED_INDEX.contains("&viewer=${VIEWER_ID}"));
    assert!(EMBEDDED_INDEX
        .contains("&have=${tileStore.seed}:${tileStore.turn}:${tileStore.finished ? 1 : 0}:${tileStore.sequence}"));

    // And it draws one turn per animation frame, on the display's clock
    // rather than a timer of its own. Two turns painted inside one refresh
    // are composited into one, so a turn drawn faster than the screen can
    // show it is still a turn nobody saw — and a fixed delay between polls
    // is a ceiling on the whole exhibition, because the simulation is held
    // to whatever rate this loop reads.
    let frame_loop = EMBEDDED_INDEX
        .split_once("(function specFrame() {")
        .expect("the spectator's frame loop")
        .1
        .split_once("\n})();")
        .expect("the end of the frame loop")
        .0;
    assert!(frame_loop.contains("requestAnimationFrame(specFrame)"));
    assert!(
        !frame_loop.contains("setTimeout"),
        "the frame loop keeps no clock of its own"
    );
    assert!(
        frame_loop.contains("render(st);"),
        "every state taken off the queue is drawn"
    );
    let render_done = frame_loop.find("render(st);").unwrap();
    let acknowledge = frame_loop
        .find("specFetch(); // acknowledge this complete frame")
        .expect("the next request acknowledges the completed render");
    assert!(
        render_done < acknowledge,
        "delivery must not be acknowledged before map, HUD, victory tracker, and controls render"
    );
    // Nothing may be dropped: the gate released that turn on the strength
    // of this page drawing it, so a state already in hand has to be
    // painted before another one is asked for.
    let fetching = EMBEDDED_INDEX
        .split_once("function specFetch() {")
        .expect("the spectator's fetch")
        .1;
    assert!(fetching
        .contains("if (!SPEC || specFetching || specPending || worldTransitionPending()) return;"));
    assert!(fetching.contains("generation === specFetchGeneration"));
}

#[test]
fn browser_takes_over_a_same_code_successor_without_reloading_itself() {
    // Every world is a new server process, so "the process changed" is not
    // a reason to replace the document — "the code changed" is. Replacing
    // it costs a full application boot, and that boot is what a viewer
    // sees as the exhibition dropping into a loading screen mid-match.
    assert!(EMBEDDED_INDEX.contains("function servesThisDocumentsCode(commit)"));
    assert!(EMBEDDED_INDEX.contains("commit !== \"unknown\" && commit === documentCommit"));
    assert!(EMBEDDED_INDEX.contains("function adoptSupervisedSuccessor(instance, seed)"));
    // Keeping the document is only half of it. Everything outside the
    // browser identifies the followed server by this tab's own URL, and
    // civvis-refresh.sh navigates a tab whose `instance=` disagrees — from
    // AppleScript, where no handoff can be staged. So an adoption says
    // where it went, without loading anything to say it.
    assert!(EMBEDDED_INDEX.contains("history.replaceState(history.state, \"\", here.toString());"));
    // The document's build is the one behind its *first* frame. Comparing
    // against the previous server instead would let a run of same-code
    // successors walk this page onto code it is not running.
    assert!(EMBEDDED_INDEX
        .contains("if (documentCommit === null && typeof st.server_commit === \"string\" &&"));

    // What an adoption forgets is exactly what belonged to the world being
    // left. A tile delta is keyed to its map, so `have=` must never name a
    // world the new server has never heard of.
    let adopt = EMBEDDED_INDEX
        .split_once("function adoptSupervisedSuccessor(instance, seed) {")
        .expect("the in-place adoption")
        .1
        .split_once("\n}")
        .expect("the end of the adoption")
        .0;
    for forgotten in [
        "tileStore = null;",
        "paintedFrame = null;",
        "lastSeed2 = null;",
        "specPending = null;",
        "specFetchGeneration++;",
        // The world being left most of all: `render` returns the moment it
        // decides to adopt, before it commits the state it was handed, so
        // a `state` kept here is a world that never advances and whose
        // seed re-triggers the same decision on every frame — a page
        // frozen on a dead map with its loop running flat out.
        "state = null;",
        "resetAnim();",
    ] {
        assert!(
            adopt.contains(forgotten),
            "adopting a successor must forget {forgotten}"
        );
    }

    // Both ways a supervised world can change under this page take the
    // in-place route: a replacement *process* (every game boundary) and a
    // new *seed* on the one already being watched (the in-process
    // successor, and the arm a page coming back from the dark lands on).
    assert_eq!(
        EMBEDDED_INDEX
            .matches("adoptSupervisedSuccessor(st.server_instance, st.seed);")
            .count(),
        2,
        "a changed process and a changed world are both adopted, not reloaded"
    );
    // And it is not a reload, however the page got here. It reads the URL
    // to rewrite it; nothing here navigates.
    for navigation in ["location.replace", "location.href =", "location.assign"] {
        assert!(
            !adopt.contains(navigation),
            "an adopted successor keeps this document, so it must not {navigation}"
        );
    }

    // The watch loop runs on requestAnimationFrame, which Chrome suspends
    // in a hidden, occluded or background tab. A page frozen there stops
    // noticing that the world it holds has ended, so something has to keep
    // its idea of the live server true on a clock rAF cannot stop.
    // Measured before this existed: 23s and 18s on a dead process across
    // two consecutive boundaries, ended only by an AppleScript navigation.
    assert!(EMBEDDED_INDEX.contains("async function followLiveServer()"));
    assert!(EMBEDDED_INDEX.contains("setInterval(followLiveServer, FOLLOW_POLL_MS);"));
    assert!(EMBEDDED_INDEX.contains("if (!document.hidden) followLiveServer();"));
    let follow = EMBEDDED_INDEX
        .split_once("async function followLiveServer() {")
        .expect("the follower")
        .1
        .split_once("\n}")
        .expect("the end of the follower")
        .0;
    // It asks the lock-free endpoint. A page that cannot paint must never
    // take the simulation mutex to find out what it is missing.
    assert!(follow.contains("fetchJSON(\"/runtime\""));
    assert!(
        !follow.contains("\"/state"),
        "a page that cannot paint must not poll /state"
    );
    // And it stays off the network entirely while the frame loop is alive,
    // because that loop finds a successor sooner and knows more about it.
    assert!(follow.contains("Date.now() - lastSpecFrameAt < FOLLOW_IDLE_MS"));
}

#[test]
fn browser_keeps_ai_strategy_and_its_decision_factors_together() {
    // One civilization picker anchors the current plan, research, civics,
    // and the factors behind its decisions. A second, unrelated civ filter
    // would let a reader inspect a plan for one empire beside another's
    // evidence, so it is deliberately absent.
    assert!(EMBEDDED_INDEX.contains("<span id=\"strategytitle\">AI strategy</span>"));
    assert!(EMBEDDED_INDEX.contains("id=\"strategysec\""));
    assert!(EMBEDDED_INDEX.contains("id=\"strategyplayer\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"reasonsec\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"reasonplayer\""));
    assert!(EMBEDDED_INDEX.contains("id=\"reasonlevel\""));
    assert!(EMBEDDED_INDEX.contains("id=\"reasontopic\""));
    assert!(EMBEDDED_INDEX.contains("id=\"reasonmore\""));
    assert!(EMBEDDED_INDEX.contains("const player = strategyViewSeat();"));
    assert!(EMBEDDED_INDEX.contains("function showMoreReasoning()"));
    assert!(EMBEDDED_INDEX.contains("const REASON_KEEP = 6000;"));
    // The engine reassesses grand strategy more often than it changes it.
    // Preserve that activity, but call out only an actual doctrine
    // transition and name the prior doctrine for readers following why a
    // new decision was made.
    assert!(EMBEDDED_INDEX.contains("function strategyShiftOrigins(player)"));
    assert!(EMBEDDED_INDEX.contains("const match = /^Grand strategy:\\s*(.+)$/.exec("));
    assert!(EMBEDDED_INDEX.contains("strategyShiftFrom"));
    assert!(EMBEDDED_INDEX.contains("Shift from ${reasonEscape(thought.strategyShiftFrom)}"));
    assert!(EMBEDDED_INDEX.contains("saved[\"ai-reasoning\"]"));
    assert!(EMBEDDED_INDEX.contains("<option value=\"all\">All topics</option>"));
    // Depth is a floor, not an equality — a decision read without the plan
    // it serves explains nothing — and the three rungs are the ones the
    // engine records at.
    assert!(
        EMBEDDED_INDEX.contains("const REASON_LEVEL_RANK = {strategy: 0, decision: 1, detail: 2};")
    );
    for level in ["strategy", "decision", "detail"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{level}\"")),
            "the depth filter is missing {level}"
        );
    }
    // Every topic the engine can record is offered, under the same name.
    for topic in crate::reasoning::Topic::ALL {
        assert!(
            EMBEDDED_INDEX.contains(&format!("[\"{}\", \"{}\"]", topic.as_str(), topic.label())),
            "the topic filter is missing {}",
            topic.as_str()
        );
    }
    // The log arrives as a delta on the turn's own fetch, not as part of
    // the multi-megabyte world observation.
    assert!(EMBEDDED_INDEX.contains("const thinking = `&think=${reasoningLog.cursor}`;"));
    assert!(EMBEDDED_INDEX.contains("function absorbReasoning(st)"));
    // A change of observed seat discards what the page holds, the same way
    // a change of world does. `reasoning_json` stops sending a rival's
    // thoughts the moment Watch as is entered, but the page had absorbed
    // them while it was above the world — so without this the redaction is
    // defeated by having watched first.
    assert!(EMBEDDED_INDEX.contains("const viewer = st.view_player ?? null;"));
    assert!(EMBEDDED_INDEX.contains("if (newWorld || reasoningLog.viewer !== viewer) {"));
    // A factor trail that no longer reaches the first decision says so.
    assert!(EMBEDDED_INDEX.contains("Earlier decision factors have been discarded"));
    // The single dossier has the spare height formerly allocated to a
    // separate reasoning card. Its trail scrolls inside the dossier while
    // the world chronicles keep their measured floors.
    assert!(
        EMBEDDED_INDEX.contains("#strategysec[open] { flex: 3 0 auto; min-height: min-content; }")
    );
    assert!(EMBEDDED_INDEX.contains("#eventsec[open] { flex: 2 0 0; min-height: 302px; }"));
    assert!(EMBEDDED_INDEX.contains("#warsec[open] { flex: 2 0 0; min-height: 266px; }"));
    assert!(EMBEDDED_INDEX.contains(".reason-list { flex: 1 1 auto; min-height: 132px;"));
    // The compact filter language is shared with the two world chronicles;
    // only depth and topic remain because civilization is selected once.
    assert!(EMBEDDED_INDEX.contains(".log-filters { flex: 0 0 auto;"));
    assert!(EMBEDDED_INDEX.contains(".strategy-reason-filters { flex: 0 0 auto;"));
    assert!(!EMBEDDED_INDEX.contains(".reason-filter"));
    assert!(EMBEDDED_INDEX.contains("Logged by ${civ.civ}'s agent as it decides"));
}

/// Watching a battlefield, the deck reads tactically.
///
/// The dossier is retitled AI Tactics and lays out one battle plan per
/// side still standing; the war and event logs retire — the only war is
/// the one on screen, and an arena writes no other history worth a
/// section — and the study tracks go with them, a side's research reading
/// inline in its block instead.
#[test]
fn browser_reads_a_battlefield_deck_as_ai_tactics() {
    // The stylesheet retires the sections off one class on <body> …
    assert!(
        EMBEDDED_INDEX.contains("body.watching-tactics #warsec, body.watching-tactics #eventsec,")
    );
    assert!(EMBEDDED_INDEX
        .contains("body.watching-tactics #researchtrack, body.watching-tactics #civicstrack,"));
    assert!(EMBEDDED_INDEX.contains("body.watching-tactics #geneprogramtrack { display: none; }"));
    // … and the class is the watched world's, never the setup drawer's:
    // `playing-tactics` describes what the drawer is configuring, which
    // may be the other game entirely.
    assert!(EMBEDDED_INDEX.contains("const tacticsWorld = isBattlefieldMapScript(st.map?.script);"));
    assert!(EMBEDDED_INDEX
        .contains("document.body.classList.toggle(\"watching-tactics\", tacticsWorld);"));
    // A battlefield is decided by the fighting, so the empire's screens
    // and notices stay off it: no Empire tabs, Diplomacy or Quick Deals
    // in the launch bar, no government section, neither tree, and none
    // of the standing notices about Great People, faith, policies,
    // governors or envoys. What a seat is *asked* is the engine's rule
    // (`Action::off_the_battlefield`); this is the client not
    // second-guessing it.
    assert!(EMBEDDED_INDEX.contains(
        "body.watching-tactics #launchtabs, body.watching-tactics #diplomacybtn,\n  \
             body.watching-tactics #tradebtn, body.watching-tactics #hooksbar #hooktabs { display: none; }"
    ));
    assert!(EMBEDDED_INDEX.contains("if (!RULES || !state || watchingBattlefield()) return;"));
    assert!(EMBEDDED_INDEX.contains("const empire = !watchingBattlefield();"));
    assert!(
        EMBEDDED_INDEX.contains("for (const act of empire ? legal(\"recruit_great_person\") : [])")
    );
    assert!(EMBEDDED_INDEX.contains("if (empire && me.envoys_free > 0)"));
    assert!(EMBEDDED_INDEX.contains(
        "The arena climbs it on its own — the cheapest technology open to it, \
             identically for both sides — so nobody is ever asked to choose research."
    ));
    // Retiring the open card hands its room to the dossier rather than
    // leaving the whole deck folded shut.
    assert!(
        EMBEDDED_INDEX.contains("openSidebarSection(document.getElementById(\"strategysec\"));")
    );
    // The titles follow the world from one renderer, so the two modes
    // cannot drift apart.
    assert!(EMBEDDED_INDEX.contains("<span id=\"strategyplanheading\">Grand strategy</span>"));
    assert!(
        EMBEDDED_INDEX.contains("const wantTitle = tactics ? \"AI Tactics\" : \"AI strategy\";")
    );
    assert!(EMBEDDED_INDEX
        .contains("const wantHeading = tactics ? \"Battle plans\" : liveSeat ? \"Live seat\" : \"Grand strategy\";"));
    // A battle is understood by comparing the sides' plans, not by
    // flipping a picker between them: every side still standing gets a
    // block, while the picker keeps scoping the decision factors below.
    assert!(EMBEDDED_INDEX.contains("function tacticsSideHtml(p, picked)"));
    assert!(
        EMBEDDED_INDEX.contains("tacticsSideHtml(players[id], order.length > 1 && id === seat)")
    );
    // Ground truth beside intent: the block reports the army actually on
    // the board, so a seat that publishes no plan — a human's, a
    // baseline's, a fogged rival's — still reports the fight it is in.
    assert!(EMBEDDED_INDEX.contains("u.owner === p.id && militaryUnit(u)"));
}

/// The war log and the game event log are narrowed the same way.
///
/// Both panels are chronicles of a whole world, and by the industrial era
/// a spectator is reading thirty conflicts and sixty notices looking for
/// one empire's story. The civ filter is the question actually being
/// asked; each log carries exactly one more, the one its own shape needs.
#[test]
fn browser_lets_an_observer_narrow_the_two_chronicles() {
    for control in ["warplayer", "warstatus", "eventplayer", "eventkind"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("id=\"{control}\"")),
            "the log filters are missing {control}"
        );
    }
    // The two world chronicles name a seat with one vocabulary and correct
    // a selection that has left the list the same way, so a filter can
    // never strand a reader on an empty panel with no way back out of it.
    assert!(
        EMBEDDED_INDEX.contains("function syncCivFilterOptions(select, seats, allLabel, chosen)")
    );
    assert!(EMBEDDED_INDEX.contains(
        "const kept = chosen !== \"all\" && !seats.includes(Number(chosen)) ? \"all\" : chosen;"
    ));
    assert!(EMBEDDED_INDEX.contains("function syncWarOptions(wars)"));
    assert!(EMBEDDED_INDEX.contains("function syncEventOptions()"));
    // A war is filtered on the belligerents the panel itself would name,
    // city-states dragged in by a Suzerain included — not on the two
    // civilizations in the declaration.
    assert!(EMBEDDED_INDEX.contains("function warBelligerents(war)"));
    assert!(EMBEDDED_INDEX
        .contains("for (const party of (war.parties || [])) seats.add(party.player);"));
    // The war log's own filtering happens in the hook the panel already
    // reads through, so the chronicle's order is still never rewritten.
    let war_filter = EMBEDDED_INDEX
        .split("function warsForLog(wars)")
        .nth(1)
        .expect("the war log's filter")
        .split("function warLogSeats(wars)")
        .next()
        .unwrap();
    for status in ["ongoing", "ended"] {
        assert!(
            war_filter.contains(&format!("warFilters.status === \"{status}\"")),
            "the war status filter is missing {status}"
        );
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{status}\">")),
            "the war status filter offers no {status} option"
        );
    }
    assert!(!war_filter.contains("sort("));
    // Every category the engine can stamp on an event is gathered by one
    // of the kinds the filter offers. A category no kind claims would be
    // an entry the combined log shows and no narrower question can reach.
    let kinds = EMBEDDED_INDEX
        .split("const EVENT_KINDS = [")
        .nth(1)
        .expect("the event log's kinds")
        .split("];")
        .next()
        .unwrap();
    for category in crate::game::EVENT_CATEGORIES {
        assert!(
            kinds.contains(&format!("\"{category}\"")),
            "no event-log kind gathers the {category} category"
        );
        assert!(
            EMBEDDED_INDEX.contains(&format!("{category}: \"")),
            "the {category} category reaches the log with no icon of its own"
        );
    }
    // An entry is filtered on the civilizations it is *about*, recorded as
    // the log is written. Matching on the text would make "Rome" in
    // "Rome captured Antium from Egypt" hide the entry from Egypt.
    assert!(EMBEDDED_INDEX.contains("function eventSubjects(event)"));
    assert!(EMBEDDED_INDEX.contains("!eventSubjects(event).includes(Number(eventFilters.player))"));
    assert!(EMBEDDED_INDEX.contains("\"War\", [event.player, event.former]"));
    assert!(EMBEDDED_INDEX.contains("\"War\", [event.aggressor, event.defender]"));
    // An engine entry is attributed by the id the engine sends, not by
    // whichever seat the frame happened to be observed from: the
    // spectator's feed rotates through the seats between frames, so the
    // combined log's entries come from all of them.
    assert!(EMBEDDED_INDEX.contains("event.category, [event.player ?? eventViewPlayer(next)]"));
    // A dossier or chronicle choice is answered on the frame it is made
    // on, and survives the tab being closed.
    assert!(EMBEDDED_INDEX
        .contains("function applyLogFilter(filters, storageKey, field, value, listId, redraw)"));
    for key in [
        "civvis-ai-strategy-filters-v1",
        "civvis-war-filters-v1",
        "civvis-event-filters-v1",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(key),
            "no stored preference for {key}"
        );
    }
    // A narrowed panel says so rather than reading as a quiet world: "At
    // peace" under a filter would be a claim about the world made by a
    // panel that is only showing part of it.
    assert!(EMBEDDED_INDEX.contains("No conflict matches that filter."));
    assert!(EMBEDDED_INDEX.contains("Nothing in this log matches that filter."));
    assert!(EMBEDDED_INDEX.contains("`${wars.length} of ${rawWars.length}`"));
    assert!(EMBEDDED_INDEX.contains("`${events.length} of ${held.length}`"));
}

/// Every topic the reasoning log offers is one a game actually reaches.
///
/// Ignored because it plays two hundred turns of a six-player world, which
/// is minutes in a debug build. Run it with `cargo test --release --
/// --ignored reasoning_reaches_every_topic` after adding a topic: a filter
/// entry nothing ever writes to is a control that looks broken.
///
/// Measured 2026-07-27 at turn 204 of seed 20260727: a median of 27
/// thoughts a turn and a worst turn of 70, which is the few kilobytes per
/// turn the delta on `/state` was designed around.
#[test]
#[ignore]
fn reasoning_reaches_every_topic() {
    let mut params = watched_table();
    params.num_players = 6;
    params.width = 44;
    params.height = 26;
    params.num_city_states = 6;
    let mut session = Session::new(params);
    let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
    let mut per_turn: Vec<usize> = Vec::new();
    let (mut cursor, mut turn, mut this_turn) = (0u64, session.game.turn, 0usize);
    for _ in 0..5_000 {
        session.step();
        let delta = session.reasoning_json(cursor);
        cursor = delta["cursor"].as_u64().unwrap();
        for thought in delta["thoughts"].as_array().unwrap() {
            *seen
                .entry(thought["topic"].as_str().unwrap().to_string())
                .or_default() += 1;
            this_turn += 1;
        }
        if session.game.turn != turn {
            per_turn.push(std::mem::take(&mut this_turn));
            turn = session.game.turn;
        }
        if session.game.is_finished() {
            break;
        }
    }
    per_turn.sort_unstable();
    let missing: Vec<&str> = crate::reasoning::Topic::ALL
        .iter()
        .map(|topic| topic.as_str())
        .filter(|topic| !seen.contains_key(*topic))
        .collect();
    assert!(
        missing.is_empty(),
        "reached turn {} and these topics never recorded anything: {missing:?} \
             (counts {seen:?})",
        session.game.turn
    );
    let median = per_turn[per_turn.len() / 2];
    assert!(
        median < 200,
        "a turn's reasoning delta has grown to {median} thoughts, which no longer \
             belongs on the per-turn `/state` fetch"
    );
}

/// A spectated table, which is the only kind that records its reasoning.
fn watched_table() -> Params {
    let mut params = current();
    params.spectate = true;
    params.num_players = 3;
    params.seed = 20_260_727;
    params
}

#[test]
fn a_watched_table_records_why_it_did_what_it_did() {
    let mut session = Session::new(watched_table());
    for _ in 0..24 {
        session.step();
    }
    let delta = session.reasoning_json(0);
    let thoughts = delta["thoughts"].as_array().expect("a reasoning delta");
    assert!(
        !thoughts.is_empty(),
        "twenty-four turns of a watched table produced no reasoning at all"
    );
    // Every thought says who thought it, when, and at what depth, because
    // those three are exactly what the observer's filters run on.
    for thought in thoughts {
        assert!(thought["turn"].is_u64());
        assert!(thought["player"].is_u64());
        assert!(!thought["headline"].as_str().unwrap_or("").is_empty());
        assert!(matches!(
            thought["level"].as_str(),
            Some("strategy" | "decision" | "detail")
        ));
        assert!(crate::reasoning::Topic::ALL
            .iter()
            .any(|topic| topic.as_str() == thought["topic"].as_str().unwrap_or("")));
    }
    // More than one civilization is thinking, and the record is one
    // ordered account rather than one log per seat.
    let seats: std::collections::BTreeSet<u64> = thoughts
        .iter()
        .filter_map(|thought| thought["player"].as_u64())
        .collect();
    assert!(seats.len() > 1, "only one seat was recorded: {seats:?}");
    let ids: Vec<u64> = thoughts
        .iter()
        .filter_map(|thought| thought["id"].as_u64())
        .collect();
    assert!(
        ids.windows(2).all(|pair| pair[0] < pair[1]),
        "ids are not ordered"
    );
    // The plan itself has to be in there — it is what every other line is
    // an instance of.
    assert!(
        thoughts.iter().any(|thought| {
            thought["level"] == json!("strategy")
                && thought["headline"]
                    .as_str()
                    .is_some_and(|line| line.starts_with("Grand strategy: "))
        }),
        "no civilization reported its grand strategy"
    );
}

#[test]
fn a_reasoning_cursor_is_answered_with_only_the_new_thoughts() {
    let mut session = Session::new(watched_table());
    for _ in 0..12 {
        session.step();
    }
    let first = session.reasoning_json(0);
    let cursor = first["cursor"].as_u64().expect("a cursor");
    assert!(cursor > 0);
    assert_eq!(first["reset"], json!(false));
    // Nothing has happened since, so nothing comes back. This is the
    // property that keeps the delta off the per-turn `/state` budget.
    let idle = session.reasoning_json(cursor);
    assert!(idle["thoughts"].as_array().unwrap().is_empty());
    for _ in 0..6 {
        session.step();
    }
    let next = session.reasoning_json(cursor);
    let fresh = next["thoughts"].as_array().unwrap();
    assert!(!fresh.is_empty());
    assert!(
        fresh
            .iter()
            .all(|thought| thought["id"].as_u64().unwrap() > cursor),
        "a cursor was answered with thoughts it already held"
    );
    // A cursor from a world this log is not — a tab that outlived the
    // previous game — is told to discard what it holds.
    let stale = session.reasoning_json(u64::MAX);
    assert_eq!(stale["reset"], json!(true));
    assert!(!stale["thoughts"].as_array().unwrap().is_empty());
}

#[test]
fn watching_as_one_civilization_shows_only_that_civilizations_reasoning() {
    let mut session = Session::new(watched_table());
    for _ in 0..18 {
        session.step();
    }
    let everyone = session.reasoning_json(0);
    let seats: std::collections::BTreeSet<u64> = everyone["thoughts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|thought| thought["player"].as_u64())
        .collect();
    assert!(seats.len() > 1);
    // Sitting behind one civilization's fog means seeing what it can see,
    // and nobody can read a rival's mind. The redaction is on the wire.
    session.set_view_player(Some(1)).expect("a major seat");
    let seated = session.reasoning_json(0);
    let thoughts = seated["thoughts"].as_array().unwrap();
    assert!(!thoughts.is_empty());
    assert!(
        thoughts.iter().all(|thought| thought["player"] == json!(1)),
        "another civilization's reasoning reached a fogged view"
    );
}

#[test]
fn an_unwatched_game_records_nothing() {
    // A headless game has nobody reading the log, and the cost of building
    // one is the cost of every `format!` in the agent. Off is the default
    // and this is what pins it.
    let mut session = Session::new(current());
    for _ in 0..8 {
        session.step();
    }
    let delta = session.reasoning_json(0);
    assert!(delta["thoughts"].as_array().unwrap().is_empty());
    assert_eq!(delta["cursor"], json!(0));
}

#[test]
fn the_state_document_carries_reasoning_only_when_a_page_asks_for_it() {
    // `/state` is close to a megabyte on a standard map and a watching
    // page fetches one per turn. The reasoning rides along only for a
    // client that named a cursor.
    let mut session = Session::new(watched_table());
    for _ in 0..6 {
        session.step();
    }
    assert!(session.state().get("ai_reasoning").is_none());
    let mut with_reasoning = session.state();
    with_reasoning["ai_reasoning"] = session.reasoning_json(0);
    assert!(with_reasoning["ai_reasoning"]["thoughts"]
        .as_array()
        .is_some_and(|thoughts| !thoughts.is_empty()));
}

#[test]
fn a_watched_simultaneous_game_steps_a_whole_turn() {
    // The spectator server plays the simultaneous regime as one whole
    // planned turn per step, and the state document names the regime and
    // carries its census so the viewer can read both.
    let mut params = watched_table();
    params.turn_structure = TurnStructure::Simultaneous;
    let mut session = Session::new(params);
    let turn_before = session.game.turn;
    session.step();
    assert_eq!(
        session.game.turn,
        turn_before + 1,
        "one step of a simultaneous game is one whole game turn"
    );
    let state = session.state();
    assert_eq!(state["turn_structure"], json!("simultaneous"));
    assert!(state["simultaneous"]["planned"].as_u64().unwrap() > 0);
}

#[test]
fn a_sequential_state_names_its_turn_structure_and_no_census() {
    let session = Session::new(watched_table());
    let state = session.state();
    assert_eq!(state["turn_structure"], json!("sequential"));
    assert!(state.get("simultaneous").is_none());
}

/// The product is hard-committed to sequential turns, so the regime is
/// not a request's to choose: a `turn_structure` field is ignored for
/// watched and played tables alike. Only the base params carry it — a
/// research server launched into the simultaneous regime keeps it
/// across restarts, and a human seat still downgrades to sequential.
#[test]
fn a_request_cannot_select_the_turn_structure() {
    let mut spectated = current();
    spectated.spectate = true;
    let asked = new_game_params(&spectated, &json!({"turn_structure": "simultaneous"}));
    assert_eq!(asked.turn_structure, TurnStructure::Sequential);
    let played = new_game_params(&current(), &json!({"turn_structure": "simultaneous"}));
    assert_eq!(played.turn_structure, TurnStructure::Sequential);

    // A research build's simultaneous world survives a restart request
    // that never mentions the regime, and a seated human still gets the
    // sequential game `play` would have handed them.
    let mut research = current();
    research.spectate = true;
    research.turn_structure = TurnStructure::Simultaneous;
    let restarted = new_game_params(&research, &json!({"players": 5}));
    assert_eq!(restarted.turn_structure, TurnStructure::Simultaneous);
    let seated = new_game_params(&research, &json!({"spectate": false}));
    assert_eq!(seated.turn_structure, TurnStructure::Sequential);
}

/// A battlefield request is an arena, whatever else it asks for: the
/// shape comes back flat — a globe has no opposite corners — the
/// city-states come back zero, and the explicit arena dimensions survive
/// the size ladder that `num_players` stamps. Leaving Tactics restores
/// the size profile's own city-states through the next `num_players`.
#[test]
fn a_battlefield_request_is_flat_bounded_and_without_city_states() {
    let tactics = new_game_params(
        &current(),
        &json!({
            "num_players": 2, "map_script": "battlefield",
            "map_topology": "planet", "width": 11, "height": 10,
        }),
    );
    assert_eq!(tactics.map_script, MapScript::Battlefield);
    assert_eq!(tactics.map_topology, MapTopology::Flat);
    assert_eq!((tactics.width, tactics.height), (11, 10));
    assert_eq!(tactics.num_city_states, 0);
    assert_eq!(tactics.num_players, 2);

    let back = new_game_params(
        &tactics,
        &json!({
            "num_players": 2, "map_script": "pangaea",
        }),
    );
    assert_eq!(back.map_script, MapScript::Pangaea);
    assert_eq!(
        back.num_city_states,
        MapSize::for_players(2).default_city_states,
        "leaving Tactics must restore the size profile's city-states"
    );
}

/// Naming a globe script and no dimensions gets the smallest of its
/// ladder, on either element.
///
/// A browser always sends width and height, so this is the path a direct
/// client and a scripted sweep take. It resolves through the first row in
/// `BATTLEFIELD_SIZES` carrying that script, which is why the table is
/// ordered smallest-first and why this is pinned: reordering the rows
/// would silently move every such caller onto a different world, and a
/// diameter-8 sweep would quietly become a diameter-20 one.
#[test]
fn a_globe_draws_and_drains_everything_the_map_animates() {
    // `animateDiff` fills the queues on every world and only the flat renderer
    // read them. On a globe, the default world, units teleported, blows landed
    // with no number, and the full queues kept the page repainting for ever.
    let planet = EMBEDDED_APP_JS
        .split_once("function drawPlanetMap() {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("drawPlanetMap is a top-level function")
        .0;
    for pass in [
        "drawPlanetClaims(cellByKey, onSheet, now);",
        "planetUnitWalk(unit, cellByKey, onSheet, now)",
        "planetStrikeLunge(unit, cellByKey, onSheet, now)",
        "drawPlanetCombatEffects(cellByKey, onSheet, now);",
        "retirePlanetEffects(now);",
    ] {
        assert!(planet.contains(pass), "the globe lost {pass}");
    }
    // Screen points mean nothing on a turning world: each effect keeps its tile.
    assert!(EMBEDDED_APP_JS.contains("mapPoints, steps, positions,"));
    assert_eq!(EMBEDDED_APP_JS.matches("t0: now, pos: nu.pos").count(), 1);
    assert_eq!(EMBEDDED_APP_JS.matches("pos: nc.pos, rise: 20").count(), 1);
}

/// A mirror world is a globe whatever shape the request names. The shape a
/// lobby is shown is the one the world is built with, and the size is the
/// globe's own rectangle, which is what `mapgen` then builds from. The
/// climate setting is left as it was sent: Mirror Planet scatters its
/// climates itself, and writing that into the lobby would carry it into the
/// next game on some other map, which nobody asked for.
#[test]
fn a_mirror_world_request_is_answered_with_the_globe_it_will_be() {
    for (script, players) in [
        ("duel_pangaea", 2),
        ("mirror_planet", 4),
        ("mirror_tennis_ball", 4),
        ("mirror_continents", 4),
    ] {
        let asked = new_game_params(
            &current(),
            &json!({"num_players": players, "map_script": script,
                    "map_topology": "flat", "map_poles": "poles"}),
        );
        assert!(asked.map_script.is_mirror_world(), "{script}");
        assert_eq!(asked.map_topology, MapTopology::Planet, "{script}");
        assert_eq!(asked.map_poles, MapPoles::Poles, "{script}");
        let frequency = crate::mapgen::globe_frequency(asked.width, asked.height);
        assert_eq!(
            (asked.width, asked.height),
            (
                crate::sphere::Sphere::width_for(frequency),
                crate::sphere::Sphere::height_for(frequency)
            ),
            "{script}"
        );
    }
}

/// The Möbius Strip world is a strip whatever shape the request names, sized
/// as one: the flat map a little wider and shorter, with an odd number of
/// rows. The shape is
/// one any other world type can be asked for on, and a flat world asked for
/// next is the size's own rectangle again.
#[test]
fn a_mobius_strip_request_is_answered_with_the_strip_it_will_be() {
    let size = MapSize::for_players(4);
    let strip = new_game_params(
        &current(),
        &json!({"num_players": 4, "map_script": "mobius_strip",
                "map_topology": "planet", "map_poles": "poles"}),
    );
    assert_eq!(strip.map_script, MapScript::MobiusStrip);
    assert_eq!(strip.map_topology, MapTopology::Mobius);
    assert_eq!((strip.width, strip.height), size.strip_dimensions());
    assert_eq!(strip.height % 2, 1);
    // The climate setting is left as it was sent, as for a mirror world.
    assert_eq!(strip.map_poles, MapPoles::Poles);

    let continents = new_game_params(
        &strip,
        &json!({"num_players": 4, "map_script": "continents", "map_topology": "mobius"}),
    );
    assert_eq!(continents.map_topology, MapTopology::Mobius);
    assert_eq!(
        (continents.width, continents.height),
        size.strip_dimensions()
    );

    let flat = new_game_params(
        &strip,
        &json!({"num_players": 4, "map_script": "continents", "map_topology": "flat"}),
    );
    assert_eq!(flat.map_topology, MapTopology::Flat);
    assert_eq!((flat.width, flat.height), (size.width, size.height));
}

#[test]
fn a_tactics_globe_request_without_dimensions_gets_the_smallest_of_its_ladder() {
    let planet = new_game_params(
        &current(),
        &json!({"num_players": 2, "map_script": "tactics_planet"}),
    );
    assert_eq!(planet.map_script, MapScript::TacticsPlanet);
    assert_eq!(planet.map_topology, MapTopology::Planet);
    assert_eq!((planet.width, planet.height), (40, 18));
    assert_eq!(planet.num_city_states, 0);

    let ocean = new_game_params(
        &current(),
        &json!({"num_players": 2, "map_script": "tactics_ocean"}),
    );
    assert_eq!(ocean.map_script, MapScript::TacticsOcean);
    assert_eq!(ocean.map_topology, MapTopology::Planet);
    assert_eq!((ocean.width, ocean.height), (40, 18));
    assert_eq!(ocean.num_city_states, 0);

    // And a diameter the lobby did ask for is honoured rather than
    // snapped back to the smallest.
    let big = new_game_params(
        &current(),
        &json!({
            "num_players": 2, "map_script": "tactics_ocean",
            "map_topology": "planet", "width": 100, "height": 42,
        }),
    );
    assert_eq!((big.width, big.height), (100, 42));
}

/// A scenario request is the battle it names, whatever else it asks for.
/// Its chart's size overrules an explicit width and height — an arena's
/// does not, which is the case above — and its own economy overrules the
/// arena card, so the settings the lobby publishes are the ones that will
/// actually be played. Leaving the scenario hands every control back.
#[test]
fn a_scenario_request_carries_its_own_chart_and_economy() {
    // Every historical scenario begins from the same off-by-default
    // setup. A player can still opt in explicitly, but merely choosing a
    // scenario never enables a game-ending concession rule.
    let stock = stock_opening_params(0);
    for scenario in scenario_map_scripts() {
        let params = new_game_params(
            &stock,
            &json!({"num_players": 2, "map_script": scenario.id}),
        );
        assert_eq!(
            params.mercy_rule, None,
            "{} unexpectedly enables the Mercy Rule by default",
            scenario.id
        );
    }
    let opted_in = new_game_params(
        &stock,
        &json!({"num_players": 2, "map_script": "trafalgar", "mercy_rule": 0.95}),
    );
    assert_eq!(opted_in.mercy_rule, Some(0.95));

    let trafalgar = new_game_params(
        &current(),
        &json!({
            "num_players": 2, "map_script": "trafalgar",
            "map_topology": "planet", "width": 11, "height": 10,
            "tactics_cities": 1, "tactics_production": 90, "tactics_gold": 90,
            "tactics_turns_per_tech": 3, "tactics_unique_units": true,
            "tactics_fog": true, "tactics_flag": true,
            "tactics_turn_limit": 150, "tactics_best_of": 3,
        }),
    );
    assert_eq!(trafalgar.map_script, MapScript::Trafalgar);
    assert_eq!(trafalgar.map_topology, MapTopology::Flat);
    assert_eq!((trafalgar.width, trafalgar.height), (30, 24));
    assert_eq!(trafalgar.num_city_states, 0);
    assert_eq!(trafalgar.tactics.cities, 0);
    assert_eq!(trafalgar.tactics.production, 0);
    assert_eq!(trafalgar.tactics.gold, 0);
    assert_eq!(trafalgar.tactics.turns_per_tech, 0);
    assert!(!trafalgar.tactics.unique_units);
    assert!(!trafalgar.tactics.fog);
    assert!(!trafalgar.tactics.flag);
    // How long you want to play for is still yours, and the clock the
    // battle runs on follows the one you chose.
    assert_eq!(trafalgar.tactics.turn_limit, 150);
    assert_eq!(trafalgar.tactics.best_of, 3);
    assert_eq!(trafalgar.max_turns, 150);

    // An arena asked for the same economy keeps every bit of it, so the
    // override above is the scenario's and not the mode's.
    let arena = new_game_params(
        &current(),
        &json!({
            "num_players": 2, "map_script": "battlefield", "arena": "20x20",
            "width": 20, "height": 20,
            "tactics_cities": 1, "tactics_production": 90, "tactics_gold": 90,
            "tactics_turns_per_tech": 3, "tactics_unique_units": true,
        }),
    );
    assert_eq!((arena.width, arena.height), (20, 20));
    assert_eq!(arena.tactics.cities, 1);
    assert_eq!(arena.tactics.production, 90);
    assert_eq!(arena.tactics.gold, 90);
    assert_eq!(arena.tactics.turns_per_tech, 3);
    assert!(arena.tactics.unique_units);

    // A later catalogue entry carries its own era and chart even when a
    // direct client sends only the map id. Its recommended 48-turn clock
    // lands on the nearest published Tactics choice, 50.
    let mosul = new_game_params(
        &current(),
        &json!({
            "num_players": 2, "map_script": "mosul",
        }),
    );
    assert_eq!(mosul.map_script, MapScript::Mosul);
    assert_eq!(mosul.start_era, 7);
    assert_eq!((mosul.width, mosul.height), (26, 20));
    assert_eq!(mosul.tactics.turn_limit, 50);
    assert_eq!(mosul.max_turns, 50);
    assert_eq!(mosul.tactics.cities, 0);
}

/// The lobby is told which Tactics maps are scenarios, because it has to
/// know which of the arena's controls it may still offer. Published as
/// its own list rather than as a flag on every script row.
#[test]
fn the_setup_payload_names_the_scenario_maps() {
    let js = format!("{EMBEDDED_APP_JS}{EMBEDDED_APP_SETUP_JS}");
    let scenarios = scenario_map_scripts();
    assert_eq!(
        scenarios.len(),
        crate::historical_scenarios::SCENARIOS.len()
    );
    assert_eq!(scenarios[0].id, "trafalgar");
    assert!(battlefield_map_scripts()
        .iter()
        .any(|spec| spec.id == "trafalgar"));
    assert!(world_map_scripts()
        .iter()
        .all(|spec| spec.id != "trafalgar"));
    // The browser reads the list by this key and greys the settings a
    // scenario fixes; the ids it compares against are the script ids.
    let payload = serde_json::to_value(&scenarios).expect("scenario scripts serialize");
    assert_eq!(payload[0]["id"], "trafalgar");
    let payload_rows = payload.as_array().expect("scenario payload is an array");
    assert!(payload_rows.iter().any(|row| row["id"] == json!("kadesh")));
    assert!(payload_rows.iter().any(|row| row["id"] == json!("mosul")));
    // The battle is the first Tactics question after who is playing: a
    // Scenario select that opens on Custom and lists every catalogued
    // battle by era, filled from the same /rules answer. A named battle
    // brings its own map, so the world-type and map controls leave the
    // form while one is chosen, and its briefing sits under the select.
    for control in [
        "RULES.scenario_scripts",
        "function isScenarioMapScript(",
        "syncScenarioSettings()",
        "RULES.historical_scenarios",
        "function syncScenarioMenu()",
        "function tacticsScenarioId()",
        "function tacticsMapScript()",
        "function adoptTacticsWorld(script, width, height)",
        "document.body.classList.toggle(\"tactics-preset\", !!scenario);",
    ] {
        assert!(
            js.contains(control),
            "the browser lost its scenario handling: {control}"
        );
    }
    for markup in [
        "id=\"tactics-scenario\"",
        "<option value=\"\" selected>Custom</option>",
        "id=\"tactics-scenario-brief\"",
        "class=\"small tactics-only tactics-custom-only\">World type",
        "class=\"small tactics-custom-only\">Map",
        "body.playing-tactics.tactics-preset .tactics-custom-only { display: none; }",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(markup),
            "the setup form lost {markup}"
        );
    }
    assert!(
        !EMBEDDED_INDEX.contains("data-scenario-view="),
        "the scenario browser was retired for the Scenario select"
    );
    // A battle remembered for its weather says so in its briefing — and
    // only such a battle: the arena runs no random disasters otherwise
    // (`Game::script_disaster_allowed`), so a brief that said "calm"
    // everywhere would be noise and one that said nothing here would hide
    // the one storm that is history.
    assert!(js.contains("const SCENARIO_WEATHER_LABELS = {"));
    assert!(js.contains("Historical weather: ${escapeAttr(weather)}"));
}

/// Nothing the setup panel runs during page load may read a module
/// constant that has not been initialised yet.
///
/// `syncSetupMode()` is called from a top-level statement in the setup
/// asset. A `function` declaration hoists, so it can call anything; a
/// top-level `const` or `let` further down that same classic script does
/// **not** — it sits in its temporal dead zone until execution reaches it,
/// and reading one throws a `ReferenceError`. The renderer script has
/// already finished by then, so its bindings are initialized; setup's own
/// late bindings are the ones this scan protects. Thrown from a top-level
/// statement, that error leaves the page with dead setup controls. #1447
/// shipped exactly that.
///
/// So this walks what load actually reaches and checks it against what is
/// not initialised yet. It is a coarse text scan rather than a parse, and
/// it is one-directional: it can miss a path, but what it reports is real.
#[test]
fn nothing_the_setup_panel_runs_at_load_reads_an_uninitialised_constant() {
    let js = format!("{EMBEDDED_APP_JS}{EMBEDDED_APP_SETUP_JS}");
    let call = "\nsyncSetupMode();\n";
    let load_at = js.find(call).expect("the load-time syncSetupMode() call") + 1;

    // Top-level `const`/`let` names declared below that point — column
    // zero, so a declaration inside any function body is skipped.
    let mut unborn: Vec<&str> = Vec::new();
    for line in js[load_at..].lines() {
        let Some(rest) = line
            .strip_prefix("const ")
            .or_else(|| line.strip_prefix("let "))
        else {
            continue;
        };
        // `let a = 1, b = 2;` declares both, and either can be read early.
        for binding in rest.split(',') {
            let name = binding
                .trim()
                .split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
                .next()
                .unwrap_or_default();
            if !name.is_empty() && name.chars().next().is_some_and(|ch| !ch.is_numeric()) {
                unborn.push(name);
            }
        }
    }
    // The setup call sits near the start of the setup asset, so its own
    // later bindings are still unborn. A named canary from that tail
    // catches a scan that has quietly stopped finding anything, which
    // would otherwise make this test pass by seeing nothing. Bindings in
    // app.js are intentionally before the call and therefore initialized.
    assert!(
        unborn.contains(&"newSimulationBusy"),
        "the scan no longer finds late top-level constants ({} found)",
        unborn.len()
    );

    // A function's body: from its declaration to the next line that closes
    // it at column zero. Every function in this file is written that way.
    let body = |name: &str| -> Option<&str> {
        let at = js.find(&format!("\nfunction {name}("))? + 1;
        let end = js[at..]
            .find("\n}\n")
            .map_or(js.len(), |offset| at + offset);
        Some(&js[at..end])
    };
    let mentions = |haystack: &str, word: &str| {
        haystack.match_indices(word).any(|(at, _)| {
            let before = haystack[..at].chars().next_back();
            let after = haystack[at + word.len()..].chars().next();
            let boundary = |ch: Option<char>| {
                ch.is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
            };
            boundary(before) && boundary(after)
        })
    };

    // Everything load reaches, transitively, by call.
    let mut reached: std::collections::BTreeSet<String> = Default::default();
    let mut pending = vec!["syncSetupMode".to_string()];
    while let Some(name) = pending.pop() {
        if !reached.insert(name.clone()) {
            continue;
        }
        let Some(source) = body(&name) else { continue };
        for (at, _) in source.match_indices('(') {
            let called: String = source[..at]
                .chars()
                .rev()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '$')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            if !called.is_empty() && js.contains(&format!("\nfunction {called}(")) {
                pending.push(called);
            }
        }
    }
    assert!(
        reached.contains("syncScenarioSettings"),
        "the walk no longer reaches the function that broke; it proves nothing"
    );

    for name in &reached {
        let Some(source) = body(name) else { continue };
        for constant in &unborn {
            assert!(
                !mentions(source, constant),
                "`{name}` runs during page load and reads `{constant}`, which is \
                     declared below the load-time `syncSetupMode()` call and is still \
                     in its temporal dead zone there — this blanks the whole page"
            );
        }
    }
}

/// The match settings reach the server from the lobby the same way the
/// economy grants do, and are normalized rather than trusted.
#[test]
fn a_match_request_is_an_odd_series_and_a_roster_choice() {
    let ask = |body: Value| new_game_params(&current(), &body);

    let match_of_seven = ask(json!({
        "num_players": 2, "map_script": "battlefield",
        "tactics_best_of": 7, "tactics_unique_units": true,
        "tactics_turn_limit": 150,
    }));
    assert_eq!(match_of_seven.tactics.best_of, 7);
    assert!(match_of_seven.tactics.unique_units);
    assert_eq!(match_of_seven.tactics.turn_limit, 150);
    assert_eq!(match_of_seven.max_turns, 150);

    // An even request is rounded up to the odd series above it, and an
    // absurd one is capped.
    assert_eq!(
        ask(json!({"map_script": "battlefield", "tactics_best_of": 4}))
            .tactics
            .best_of,
        5
    );
    assert_eq!(
        ask(json!({"map_script": "battlefield", "tactics_best_of": 10_000}))
            .tactics
            .best_of,
        TacticsRules::MAX_BEST_OF
    );
    assert_eq!(
        ask(json!({"map_script": "battlefield", "tactics_best_of": 0}))
            .tactics
            .best_of,
        1
    );
    assert_eq!(
        ask(json!({"map_script": "battlefield", "tactics_turn_limit": 149}))
            .tactics
            .turn_limit,
        150,
        "a hand-written deadline uses the closest published option"
    );
    assert_eq!(
        ask(json!({
            "map_script": "battlefield",
            "tactics_turn_limit": 200,
            "max_turns": 73,
        }))
        .max_turns,
        73,
        "the explicit general override remains authoritative"
    );

    // The flag objective travels the same request, and the sanitiser
    // takes the city out of the battle before the world is built.
    let race = ask(json!({
        "num_players": 2, "map_script": "battlefield",
        "tactics_flag": true, "tactics_cities": 1,
    }));
    assert!(race.tactics.flag);
    assert_eq!(
        race.tactics.cities, 0,
        "a flag battle always plays city-less"
    );

    // Silence keeps the stock setup: one battle on the 250-turn clock,
    // two standing armies with nothing to reinforce them, and the
    // identical roster on both sides, which is what the mode claims to be.
    let stock = ask(json!({"num_players": 2, "map_script": "battlefield"}));
    assert_eq!(stock.tactics.best_of, 1);
    assert_eq!(stock.tactics.turn_limit, 250);
    assert_eq!(stock.max_turns, 250);
    assert_eq!(
        stock.tactics.production, 0,
        "the stock arena builds nothing"
    );
    assert_eq!(stock.tactics.gold, 0, "the stock arena upgrades nothing");
    assert!(!stock.tactics.unique_units);
    assert!(
        !stock.tactics.flag,
        "cities decide a battle unless the flag is asked for"
    );
    assert_eq!(stock.tactics, TacticsRules::default());
}

/// The era control travels the same request, under the same contract the
/// start era established: a rung nobody has built — or a Customize pool
/// that names none — is refused rather than substituted, so the previous
/// setting stands and the client can see it did.
#[test]
fn the_arena_era_request_is_resolved_or_refused() {
    let ask = |body: Value| new_game_params(&current(), &body);

    // Silence keeps the arena's original rule.
    let stock = ask(json!({"num_players": 2, "map_script": "battlefield"}));
    assert_eq!(stock.tactics.era, TacticsEra::Start);

    // The lobby's stock choice: a fresh roll every battle.
    let rolled = ask(json!({"map_script": "battlefield", "tactics_era": "random"}));
    assert_eq!(rolled.tactics.era, TacticsEra::Random);

    // A rung's id fixes it, by the ladder's own index.
    let medieval = ask(json!({"map_script": "battlefield", "tactics_era": "medieval"}));
    assert_eq!(medieval.tactics.era, TacticsEra::Fixed(2));

    // A rung nobody has built is refused, exactly as `start_era` is.
    let stone = ask(json!({"map_script": "battlefield", "tactics_era": "stone_age"}));
    assert_eq!(stone.tactics.era, TacticsEra::Start);
    let moon = ask(json!({"map_script": "battlefield", "tactics_era": "moon"}));
    assert_eq!(moon.tactics.era, TacticsEra::Start);

    // Customize reads its pool from `tactics_eras`, as a mask over the
    // ladder; ids that are not built rungs simply are not in it.
    let pool = ask(json!({
        "map_script": "battlefield", "tactics_era": "custom",
        "tactics_eras": ["ancient", "information", "stone_age"],
    }));
    assert_eq!(pool.tactics.era, TacticsEra::Pool(1 | 1 << 7));
    assert_eq!(pool.tactics.era.pool_eras(), vec![0, 7]);

    // A pool that names nothing buildable is a refusal, not an army.
    let empty = ask(json!({
        "map_script": "battlefield", "tactics_era": "custom", "tactics_eras": [],
    }));
    assert_eq!(empty.tactics.era, TacticsEra::Start);
    let unbuilt = ask(json!({
        "map_script": "battlefield", "tactics_era": "custom",
        "tactics_eras": ["stone_age"],
    }));
    assert_eq!(unbuilt.tactics.era, TacticsEra::Start);

    // A refused id also never disturbs a choice already made: the ask
    // rides on params that already carry Random.
    let mut carrying = current();
    carrying.tactics.era = TacticsEra::Random;
    let refused = new_game_params(
        &carrying,
        &json!({"map_script": "battlefield", "tactics_era": "moon"}),
    );
    assert_eq!(refused.tactics.era, TacticsEra::Random);
}

/// The lobby's two map menus are cut from the one authoritative roster:
/// the Civ mode offers every world and no arena, the Tactics mode offers
/// the battlefield, and a battlefield size is exactly the fighting ground
/// its name advertises — the arena is bounded by its own topology rather
/// than by a column of sea.
#[test]
fn the_map_menus_split_worlds_from_battlefields() {
    assert!(world_map_scripts()
        .iter()
        .all(|spec| !spec.script.is_battlefield()));
    assert_eq!(
        world_map_scripts().len() + battlefield_map_scripts().len(),
        crate::setup::CIV6_MAP_SCRIPTS.len()
            + crate::historical_scenarios::generic_scenarios().count()
    );
    assert!(battlefield_map_scripts()
        .iter()
        .all(|spec| spec.script.is_battlefield()));
    assert_eq!(battlefield_map_scripts()[0].id, "battlefield");
    let sizes = serde_json::to_value(battlefield_sizes()).expect("battlefield sizes serialize");
    assert_eq!(sizes[0]["id"], json!("10x10"));
    assert_eq!(sizes[0]["width"], json!(10));
    assert_eq!(sizes[0]["height"], json!(10));
    assert_eq!(sizes[3]["id"], json!("planet"));
    assert_eq!(sizes[3]["script"], json!("tactics_planet"));
    assert_eq!(sizes[3]["topology"], json!("planet"));
    assert_eq!(sizes[3]["width"], json!(40));
    assert_eq!(sizes[3]["height"], json!(18));
    assert_eq!(
        scenario_map_scripts().len(),
        crate::historical_scenarios::SCENARIOS.len()
    );
    assert_eq!(
        battlefield_sizes().len(),
        crate::setup::BATTLEFIELD_SIZES.len()
            + crate::historical_scenarios::generic_scenarios().count()
    );
    // The lobby builds its size menu by filtering this list on the chosen
    // script, so both globe families have to arrive carrying one — an
    // entry without a `script` is offered under every map. Each also has
    // to carry `topology`, because that is the only thing telling the
    // client the row is a globe rather than a rectangle of that width.
    for family in ["tactics_planet", "tactics_ocean"] {
        let rows: Vec<&serde_json::Value> = sizes
            .as_array()
            .expect("the size table is a list")
            .iter()
            .filter(|size| size["script"] == json!(family))
            .collect();
        assert_eq!(
            rows.len(),
            crate::setup::TACTICS_GLOBE_DIAMETERS.len(),
            "{family}"
        );
        for row in rows {
            assert_eq!(row["topology"], json!("planet"), "{family}");
            assert!(row["id"].is_string() && row["name"].is_string(), "{family}");
        }
    }
    // The lobby swaps its size and map rosters from these lists and
    // sends the arena's dimensions explicitly.
    assert!(EMBEDDED_INDEX.contains("RULES.battlefield_sizes"));
    assert!(EMBEDDED_INDEX.contains("RULES.battlefield_scripts"));
    assert!(EMBEDDED_INDEX.contains(
        "...(battlefield ? {width: battlefield.width, height: battlefield.height} : {})"
    ));
    // Tactics is a body state beside the other two, and the controls a
    // battlefield cannot honour are hidden under it.
    assert!(
        EMBEDDED_INDEX.contains("document.body.classList.toggle(\"playing-tactics\", tactics);")
    );
    assert!(EMBEDDED_INDEX.contains("body.playing-tactics .tactics-hidden { display: none; }"));
    // An arena is fought over: entering Tactics leaves Domination as its
    // one victory lane. Its deadline is a draw, not Score. Leaving it
    // restores the Civ game's own choices.
    assert!(EMBEDDED_INDEX.contains("function syncBattlefieldVictories(tactics)"));
    assert!(EMBEDDED_INDEX.contains("box.checked = id === \"domination\";"));
}

/// Chaos Monkey's dial at the table (operator 2026-11-25: "Here we can run
/// civvis sims with a very high frequency of natural disasters"): `POST
/// /chaos` turns it on the watched world, the state says what it stands at,
/// and the world dealt after this one keeps it. A played game is the Sim
/// debugger's, which keeps turns ahead of the one on screen, so the dial is
/// not its to turn and its state carries no such figure.
#[test]
fn chaos_turns_the_dial_on_a_watched_world_and_the_next_world_keeps_it() {
    let mut watched = Session::new(Params {
        spectate: true,
        ..current()
    });
    assert_eq!(watched.state()["disaster_frequency"], 1.0);
    let out = crate::routes::chaos(&mut watched, &json!({"frequency": 30}));
    assert!(out.get("error").is_none(), "{}", out["error"]);
    assert_eq!(out["disaster_frequency"], 30.0);
    assert_eq!(watched.game.disaster_frequency(), 30.0);
    // Past the limit is the limit, and the state says what was made of it.
    let out = crate::routes::chaos(&mut watched, &json!({"frequency": 1.0e9}));
    assert_eq!(
        out["disaster_frequency"],
        crate::game::MAX_DISASTER_FREQUENCY
    );
    // A request that names no frequency changes nothing and says so.
    let out = crate::routes::chaos(&mut watched, &json!({"frequency": 30}));
    assert_eq!(out["disaster_frequency"], 30.0);
    let out = crate::routes::chaos(&mut watched, &json!({}));
    assert_eq!(out["error"], "chaos needs a frequency");
    assert_eq!(watched.game.disaster_frequency(), 30.0);
    // The next world is dealt from the session's setup, which holds it.
    let next = new_game_params(&watched.params, &json!({}));
    assert_eq!(Session::new(next).game.disaster_frequency(), 30.0);
    // And a new-game request may ask for another.
    let asked = new_game_params(&watched.params, &json!({"disaster_frequency": 100}));
    assert_eq!(Session::new(asked).game.disaster_frequency(), 100.0);

    let mut played = Session::new(current());
    let out = crate::routes::chaos(&mut played, &json!({"frequency": 30}));
    assert_eq!(
        out["error"],
        "Chaos Monkey turns the dial on a watched CIVVIS world"
    );
    assert_eq!(played.game.disaster_frequency(), 1.0);
    assert!(played.state().get("disaster_frequency").is_none());
    // The engine answers it through the one route, native and published
    // alike. The turn box's row that asked it is off the site since
    // 2026-11-26 (operator: "remove chaos monkey for now").
    assert!(!EMBEDDED_APP_SETUP_JS.contains("data-hud-chaos"));
    assert!(
        include_str!("../wasm.rs").contains("(\"POST\", \"/chaos\") => with_session(|session| {")
    );
}

fn current() -> Params {
    Params {
        map_topology: MapTopology::Flat,
        map_poles: MapPoles::Poles,
        mercy_rule: None,
        required_victory_types: 1,
        tactics: TacticsRules::default(),
        base_ruleset: BaseRuleset::Civ6,
        start_era: 0,
        future_era: FutureEra::Classic,
        turn_structure: TurnStructure::Sequential,
        num_players: 2,
        width: 20,
        height: 14,
        seed: 1,
        map_script: MapScript::Pangaea,
        game_speed: GameSpeed::Standard,
        max_turns: 500,
        victory_conditions: VictoryConditions::default(),
        num_city_states: 1,
        spectate: false,
        difficulty: crate::game::default_difficulty(),
        speed: crate::game::default_speed(),
        teams: Vec::new(),
        cheat_levels: Vec::new(),
        leader_pool: LeaderPool::Civ6,
        civs: Vec::new(),
        supervised: false,
        disaster_frequency: crate::game::DEFAULT_DISASTER_FREQUENCY,
    }
}

#[test]
fn spectator_turn_cap_draws_when_score_is_disabled() {
    let mut params = current();
    params.spectate = true;
    params.max_turns = 3;
    params.victory_conditions = VictoryConditions {
        science: true,
        culture: false,
        religious: false,
        diplomatic: false,
        domination: true,
        score: false,
    };
    let mut session = Session::new(params);
    session.game.turn = 4;
    let pid = session.game.current;

    assert_eq!(session.step_quietly(), pid);
    assert!(session.game.is_draw());
    assert_eq!(session.game.victory_type.as_deref(), Some("draw"));
    assert_eq!(session.game.reported_turn(), 3);
    assert!(!session.game.finish_at_turn_limit());
}

/// A Civ 6 lobby asks two things this protocol could not carry: how hard
/// the rivals play, and who the player is. Both are validated against the
/// live ruleset — `Game::new_with` asserts on an unknown difficulty, and
/// a request is not a trusted caller.
#[test]
fn new_game_takes_a_difficulty_and_a_leader_and_refuses_nonsense() {
    let current = current();
    let next = new_game_params(&current, &json!({"difficulty": "deity"}));
    assert_eq!(next.difficulty, "deity");

    let ignored = new_game_params(&current, &json!({"difficulty": "impossible"}));
    assert_eq!(ignored.difficulty, current.difficulty);

    let seated = new_game_params(&current, &json!({"civs": ["Egypt", "Nowhere", "Greece"]}));
    assert_eq!(seated.civs, vec!["Egypt".to_string(), "Greece".to_string()]);

    // The chosen civilization reaches the seat, and nobody else is given
    // the same one.
    let mut params = current;
    params.num_players = 4;
    params.civs = vec!["Egypt".to_string()];
    let session = Session::new(params);
    assert_eq!(session.game.players[0].civ, "Egypt");
    let majors: Vec<&str> = session
        .game
        .players
        .iter()
        .filter(|player| !player.is_minor && !player.is_barbarian)
        .map(|player| player.civ.as_str())
        .collect();
    assert_eq!(majors.len(), 4);
    let unique: std::collections::BTreeSet<&str> = majors.iter().copied().collect();
    assert_eq!(unique.len(), 4, "two majors were seated as {majors:?}");
}

/// ⭐ A new game can deal any seat its own place on the scale of cheating
/// (operator, 2026-12-08: "we should be able to add this capability to any of
/// the ais"): `cheat_levels` in the request, in the command line's spelling,
/// as a bare number or as a list. One level is every seat no person holds;
/// nonsense deals nobody one; and the levels reach the game's seats, its
/// state and a restored table alike.
#[test]
fn new_game_deals_any_seat_a_cheat_level_and_refuses_nonsense() {
    let mut current = current();
    current.num_players = 4;
    let ask = |body: Value| new_game_params(&current, &body).cheat_levels;
    // A played table: seat 0 is the person's, and one level skips it.
    assert_eq!(
        ask(json!({"cheat_levels": 5})),
        [None, Some(5), Some(5), Some(5)]
    );
    assert_eq!(
        ask(json!({"cheat_levels": "6"})),
        [None, Some(6), Some(6), Some(6)]
    );
    assert_eq!(
        ask(json!({"cheat_levels": 5, "spectate": true})),
        [Some(5); 4]
    );
    // Seat by seat, `-` or null for the game's own rung.
    assert_eq!(
        ask(json!({"cheat_levels": "0,5,-,6"})),
        [Some(0), Some(5), None, Some(6)]
    );
    assert_eq!(
        ask(json!({"cheat_levels": [4, null, 6, "-"]})),
        [Some(4), None, Some(6), None]
    );
    // Off the scale, the wrong count, or not a level at all: nobody is dealt one.
    for nonsense in [
        json!(7),
        json!("5,5"),
        json!("deity"),
        json!([5]),
        json!(true),
        json!(-1),
    ] {
        assert!(
            ask(json!({"cheat_levels": nonsense.clone()})).is_empty(),
            "{nonsense}"
        );
    }
    // Absent keeps the table's own; a new seat count starts from none.
    let dealt = new_game_params(&current, &json!({"cheat_levels": "0,5,-,6"}));
    assert_eq!(
        new_game_params(&dealt, &json!({})).cheat_levels,
        dealt.cheat_levels
    );
    assert!(new_game_params(&dealt, &json!({"num_players": 6}))
        .cheat_levels
        .is_empty());

    let mut params = dealt;
    params.difficulty = "prince".to_string();
    let session = Session::new(params);
    let game = &session.game;
    assert_eq!(
        game.seat_cheat_levels,
        std::collections::BTreeMap::from([(0, 0), (1, 5), (3, 6)])
    );
    assert_eq!(game.handicap_yield_pct(1).production, 100.0);
    assert_eq!(game.handicap_combat_strength(3), 6.0);
    assert_eq!(
        game.handicap_combat_strength(2),
        0.0,
        "an undealt seat plays Prince"
    );
    assert_eq!(
        session.state()["seat_cheat_levels"],
        json!({"0": 0, "1": 5, "3": 6})
    );
}

/// A save name becomes a path, so it is checked rather than trusted.
/// Everything a browser might send that is not a plain name is refused
/// before it can reach the filesystem.
#[test]
fn a_save_name_cannot_escape_the_save_directory() {
    for good in ["autosave-t12", "my_game", "Rome_1", "a"] {
        let path = save_path(good).expect("{good} is a plain name");
        assert_eq!(path.parent().unwrap(), std::path::Path::new(SAVE_DIR));
        assert_eq!(
            path.file_name().unwrap().to_str().unwrap(),
            format!("{good}.save.json")
        );
    }
    for bad in [
        "",
        "   ",
        "..",
        "../secrets",
        "a/b",
        "a\\b",
        "/etc/passwd",
        "game.save.json",
        "spaced name",
        "n\u{0000}ull",
        &"x".repeat(65),
    ] {
        assert!(
            save_path(bad).is_none(),
            "{bad:?} should not be a save name"
        );
    }
}

/// A save written and read back is the same game, and the session that
/// comes out of it can still be played. `Session::from_game` rebuilds the
/// agents; the serialized game keeps the authoritative RNG.
#[test]
fn a_saved_game_reloads_onto_the_same_turn() {
    let mut params = current();
    params.leader_pool = LeaderPool::ExpandedHistorical;
    let mut session = Session::new(params);
    for _ in 0..3 {
        session.act(&json!({"type": "end_turn"}));
    }
    let turn = session.game.turn;
    assert!(turn > 1, "the game should have advanced");

    let round_tripped: Game =
        serde_json::from_value(serde_json::to_value(&session.game).unwrap()).unwrap();
    assert_eq!(round_tripped.turn, turn);
    assert_eq!(round_tripped.seed, session.game.seed);
    assert_eq!(round_tripped.leader_pool, LeaderPool::ExpandedHistorical);

    let mut restored = Session::from_game(session.params.clone(), round_tripped);
    assert_eq!(restored.game.turn, turn);
    assert_eq!(restored.params.leader_pool, LeaderPool::ExpandedHistorical);
    assert!(restored.act(&json!({"type": "end_turn"})).is_none());
    assert!(restored.game.turn > turn, "a loaded game plays on");
}

#[test]
fn new_game_player_count_applies_the_whole_civ6_size_profile() {
    let expected = [
        (2, 44, 26, 3),
        (4, 60, 38, 6),
        (6, 74, 46, 9),
        (8, 84, 54, 12),
        (10, 96, 60, 15),
        (12, 106, 66, 18),
    ];
    let mut params = current();
    for (players, width, height, city_states) in expected {
        params = new_game_params(&params, &json!({"num_players": players}));
        assert_eq!(params.num_players, players);
        assert_eq!(
            (params.width, params.height, params.num_city_states),
            (width, height, city_states)
        );
    }
}

#[test]
fn explicit_advanced_overrides_win_over_the_profile() {
    let p = new_game_params(
        &current(),
        &json!({
            "num_players": 6,
            "width": 80,
            "height": 50,
            "num_city_states": 2
        }),
    );
    assert_eq!((p.width, p.height, p.num_city_states), (80, 50, 2));
}

#[test]
fn map_and_speed_choices_update_the_complete_setup() {
    let p = new_game_params(
        &current(),
        &json!({"map_script": "inland_sea", "game_speed": "online"}),
    );
    assert_eq!(p.map_script, MapScript::InlandSea);
    assert_eq!(p.game_speed, GameSpeed::Online);
    assert_eq!(p.max_turns, 250);

    let custom = new_game_params(
        &current(),
        &json!({"game_speed": "marathon", "max_turns": 99}),
    );
    assert_eq!(custom.game_speed, GameSpeed::Marathon);
    assert_eq!(custom.max_turns, 99);

    // The browser's custom cap is shared by single player and the
    // exhibition. Invalid values must not wrap the engine's u32 field or
    // turn a playable match into a zero-turn result.
    for invalid in [0, u64::from(u32::MAX) + 1] {
        let ignored = new_game_params(
            &current(),
            &json!({"game_speed": "quick", "max_turns": invalid}),
        );
        assert_eq!(ignored.max_turns, GameSpeed::Quick.turn_limit());
    }
}

/// The shared lobby fields are not spectator-only metadata. They shape a
/// human world in exactly the same way as an AI exhibition, and the
/// normalized state is what the native supervisor and wasm router both
/// hand back to the browser after staging.
#[test]
fn shared_world_setup_round_trips_city_states_turn_cap_and_seed() {
    let request = json!({
        "num_players": 6,
        "num_city_states": 2,
        "game_speed": "epic",
        "max_turns": 1_234,
        "seed": 8_765_432,
        "spectate": false,
    });
    let params = new_game_params(&current(), &request);
    assert_eq!(params.num_city_states, 2);
    assert_eq!(params.max_turns, 1_234);
    assert_eq!(params.seed, 8_765_432);
    assert!(!params.spectate);

    let settings = simulation_settings(&params);
    assert_eq!(settings["city_states"], json!(2));
    assert_eq!(settings["turns"], json!(1_234));
    assert_eq!(settings["seed"], json!(8_765_432));

    // Staging retains world settings but leaves the active world's mode
    // alone; an automatic successor may never silently turn into a game
    // nobody is controlling.
    let staged = staged_next_game_params(&current(), &request);
    assert!(staged.spectate == current().spectate);
    assert_eq!(simulation_settings(&staged), settings);
}

#[test]
fn planetary_future_era_world_is_supported() {
    let params = new_game_params(
        &current(),
        &json!({
            "map_topology": "planet",
            "map_script": "true_start_earth",
            "start_era": "future",
        }),
    );
    assert_eq!(params.map_topology, MapTopology::Planet);
    assert_eq!(params.map_script, MapScript::TrueStartEarth);
    assert_eq!(params.start_era, start_era_from_id("future").unwrap());

    let session = Session::new(params);
    assert_eq!(session.game.map_script, MapScript::TrueStartEarth);
    assert_eq!(session.game.start_era, start_era_from_id("future").unwrap());
    assert_eq!(session.game.world_era, start_era_from_id("future").unwrap());
}

/// The first question the lobby asks. One ruleset is modeled, so the
/// setting has exactly one legal answer, and an id from some other game
/// leaves it on Civilization VI rather than being taken at face value.
#[test]
fn the_base_ruleset_setting_accepts_only_the_game_this_models() {
    let stock = current();
    assert_eq!(stock.base_ruleset, BaseRuleset::Civ6);
    assert_eq!(
        new_game_params(&stock, &json!({"base_ruleset": "civ5"})).base_ruleset,
        BaseRuleset::Civ6
    );
    let asked = new_game_params(&stock, &json!({"base_ruleset": "civ6"}));
    assert_eq!(asked.base_ruleset, BaseRuleset::Civ6);
    assert_eq!(simulation_settings(&asked)["base_ruleset"], "civ6");
    assert_eq!(Session::new(asked).game.base_ruleset, BaseRuleset::Civ6);
}

/// A rung that is declared but not built is refused, not substituted: a
/// lobby that asks for the Stone Age and is quietly handed the Ancient era
/// has been lied to about what it is about to play. An unbuilt rung and an
/// unknown one are answered the same way, because in both cases the honest
/// reply is that the setting did not move.
#[test]
fn a_start_era_nobody_has_built_is_refused_rather_than_substituted() {
    let stock = current();
    assert_eq!(stock.start_era, 0);
    assert_eq!(simulation_settings(&stock)["start_era"], "ancient");
    // The eon the ladder used to hang off is gone from the wire entirely.
    assert!(simulation_settings(&stock).get("eon").is_none());

    let medieval = new_game_params(&stock, &json!({"start_era": "medieval"}));
    assert_eq!(medieval.start_era, start_era_from_id("medieval").unwrap());
    assert_eq!(simulation_settings(&medieval)["start_era"], "medieval");

    let future = new_game_params(&medieval, &json!({"start_era": "future"}));
    assert_eq!(future.start_era, start_era_from_id("future").unwrap());
    assert_eq!(simulation_settings(&future)["start_era"], "future");

    // The Stone Age is on the ladder but has no tree behind it; the rest
    // are not rungs at all. Every one of them leaves the setting alone.
    for refused in ["stone_age", "dinosaur", "holocene", ""] {
        let asked = new_game_params(&medieval, &json!({"start_era": refused}));
        assert_eq!(
            asked.start_era, medieval.start_era,
            "{refused:?} moved the start era"
        );
        assert_eq!(simulation_settings(&asked)["start_era"], "medieval");
    }
}

/// The other end of the game is asked for the same way, is refused the
/// same way, and — unlike the start era — changes the rules rather than
/// the world, so the ruleset the session ends up holding is the test.
#[test]
fn the_lobby_can_ask_for_the_modified_future_era() {
    let stock = current();
    assert_eq!(stock.future_era, FutureEra::Classic);
    assert_eq!(simulation_settings(&stock)["future_era"], "classic");

    let modified = new_game_params(&stock, &json!({"future_era": "modified"}));
    assert_eq!(modified.future_era, future_era_from_id("modified").unwrap());
    assert_eq!(simulation_settings(&modified)["future_era"], "modified");

    for refused in ["modern", "gathering_storm", ""] {
        let asked = new_game_params(&modified, &json!({"future_era": refused}));
        assert_eq!(
            asked.future_era, modified.future_era,
            "{refused:?} moved the Future Era"
        );
        assert_eq!(simulation_settings(&asked)["future_era"], "modified");
    }

    // And the setting reaches the rules: the Moon has ore on it and there
    // is something to throw the ore with.
    let session = Session::new(modified);
    assert_eq!(session.game.future_era, FutureEra::Modified);
    assert!(session.game.rules.projects.contains_key("mass_driver"));
    assert!(!session.game.moon_deposits.is_empty());

    let classic = Session::new(new_game_params(&stock, &json!({})));
    assert!(!classic.game.rules.projects.contains_key("mass_driver"));
    assert!(classic.game.moon_deposits.is_empty());
}

/// The setting has to reach the world, survive being read back off it, and
/// be what the lobby is offered again next time.
#[test]
fn a_started_game_opens_in_the_era_the_lobby_asked_for() {
    let asked = new_game_params(&current(), &json!({"start_era": "medieval"}));
    let era = start_era_from_id("medieval").unwrap();
    let session = Session::new(asked);
    assert_eq!(session.game.start_era, era);
    assert_eq!(session.game.world_era, era);
    // Everyone on the board opens with the earlier eras researched.
    assert!(session
        .game
        .players
        .iter()
        .filter(|player| !player.is_barbarian)
        .all(|player| !player.techs.is_empty()));

    // A world restored from that game offers its own setup back, not the
    // default one — this is the lobby's only source of truth for what is
    // on screen.
    let params = current();
    let restored = Session::from_game(params, session.game.clone());
    assert_eq!(restored.params.start_era, era);
    assert_eq!(restored.params.base_ruleset, BaseRuleset::Civ6);
}

/// A named scenario belongs in the public setup only after it owns the
/// country roster, geographic state, and launch path it promises. The
/// ordinary Earth and Future-era controls remain usable independently.
#[test]
fn browser_does_not_offer_the_incomplete_earth_today_preset() {
    for piece in [
        "id=\"scenario\"",
        "<option value=\"earth_today\">Earth Today</option>",
        "const GAME_SCENARIOS = Object.freeze({",
        "function applySelectedScenario()",
        "function syncScenarioFromSettings()",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(piece),
            "the incomplete Earth Today preset is still public through {piece}"
        );
    }
    assert!(EMBEDDED_INDEX.contains(
        ": [\"np\", \"mapshape\", \"maptype\", \"tactics-scenario\", \"tactics-scenario-brief\", \"tacticsworldtype\"];"
    ));
}

#[test]
fn leader_pool_defaults_to_civ6_and_normalizes_legacy_expanded_to_historical() {
    let stock = current();
    assert_eq!(stock.leader_pool, LeaderPool::Civ6);

    let ignored = new_game_params(&stock, &json!({"leader_pool": "unknown"}));
    assert_eq!(ignored.leader_pool, LeaderPool::Civ6);

    let historical = new_game_params(&stock, &json!({"leader_pool": "historical"}));
    assert_eq!(historical.leader_pool, LeaderPool::ExpandedHistorical);
    let session = Session::new(historical);
    assert_eq!(session.game.leader_pool, LeaderPool::ExpandedHistorical);
    assert_eq!(session.state()["leader_pool"], "historical");

    let legacy = new_game_params(&stock, &json!({"leader_pool": "expanded"}));
    assert_eq!(legacy.leader_pool, LeaderPool::ExpandedHistorical);
    let unavailable_today = new_game_params(&stock, &json!({"leader_pool": "today"}));
    assert_eq!(unavailable_today.leader_pool, LeaderPool::Civ6);

    let stock_session = Session::new(stock);
    assert!(stock_session
        .game
        .players
        .iter()
        .filter(|player| !player.is_minor && !player.is_barbarian)
        .all(|player| CIV6_LEADER_POOL.contains(&player.civ.as_str())));
}

#[test]
fn leader_choices_must_belong_to_the_selected_available_tier() {
    let historical = new_game_params(
        &current(),
        &json!({
            "leader_pool": "historical",
            "civs": ["Denmark", "Rome", "Romania"],
        }),
    );
    assert_eq!(historical.civs, vec!["Denmark"]);

    let civ6 = new_game_params(
        &current(),
        &json!({
            "leader_pool": "civ6",
            "civs": ["Denmark", "Rome"],
        }),
    );
    assert_eq!(civ6.civs, vec!["Rome"]);
}

#[test]
fn new_game_applies_each_victory_condition_setting() {
    let disabled = json!({
        "science": false,
        "culture": false,
        "religious": false,
        "diplomatic": false,
        "domination": false,
        "score": false
    });
    let params = new_game_params(&current(), &json!({"victory_conditions": disabled.clone()}));
    assert_eq!(
        params.victory_conditions,
        VictoryConditions {
            science: false,
            culture: false,
            religious: false,
            diplomatic: false,
            domination: false,
            score: false,
        }
    );

    // Spectator state exposes every major; an interactive observer still
    // withholds an unmet rival's annotations under the normal fog rule.
    let mut visible_params = params.clone();
    visible_params.spectate = true;
    let session = Session::new(visible_params);
    assert_eq!(session.game.victory_conditions, params.victory_conditions);
    let state = session.state();
    assert_eq!(state["victory_conditions"], disabled);
    for player in state["players"]
        .as_array()
        .expect("state has players")
        .iter()
        .filter(|player| player["is_minor"] != json!(true) && player["is_barbarian"] != json!(true))
    {
        assert_eq!(player["odds_start"], json!(0.0));
        assert_eq!(player["odds_now"], json!(0.0));
    }
}

#[test]
fn omitted_victory_settings_preserve_the_current_selection() {
    let mut current = current();
    current.victory_conditions.culture = false;
    current.victory_conditions.score = false;
    let next = new_game_params(&current, &json!({"seed": 2}));
    assert!(!next.victory_conditions.culture);
    assert!(!next.victory_conditions.score);
    assert!(next.victory_conditions.science);
}

/// The client is one top-level script, so a single lookup of an element
/// that no longer exists does not fail locally — it throws, and every
/// statement after it, including `boot()`, never runs. The page then loads
/// as an empty map with dead buttons. That is exactly what happened when a
/// button was removed from the markup and its `onclick` binding was left
/// behind, and it takes the spectator down with the human game.
///
/// A lookup that is immediately used (`.onclick`, `.value`, `[0]`) must
/// therefore name an id the page actually declares. Lookups stored first
/// and guarded with `if (element)` are deliberately optional and exempt.
#[test]
fn browser_never_binds_an_element_that_does_not_exist() {
    let declared: std::collections::HashSet<&str> = EMBEDDED_INDEX
        .match_indices("id=\"")
        .filter_map(|(at, marker)| {
            let rest = &EMBEDDED_INDEX[at + marker.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect();
    let lookup = "getElementById(\"";
    for (at, marker) in EMBEDDED_INDEX.match_indices(lookup) {
        let rest = &EMBEDDED_INDEX[at + marker.len()..];
        let Some(end) = rest.find('"') else { continue };
        let id = &rest[..end];
        // `")` closes the call; what follows decides whether the result is
        // used on the spot or bound to a name that can be checked first.
        let used_now = rest[end..]
            .strip_prefix("\")")
            .map(|after| after.starts_with('.') || after.starts_with('['))
            .unwrap_or(false);
        assert!(
            !used_now || declared.contains(id),
            "the browser binds #{id} directly, but no element declares that id — \
                 the whole client script dies at that line"
        );
    }
}

/// The saved-HUD-layout replay (`applySavedHudLayouts()`) runs at script
/// load, and with a layout in localStorage it reaches
/// `syncPlanetGpuCanvas`. A `let PLANET_GPU` that executes later in the
/// file is a temporal-dead-zone ReferenceError that kills the whole client
/// at load — chrome painted, map black, no `/state` poll — for exactly the
/// profiles that ever moved a HUD panel, while a fresh profile boots
/// cleanly. That shipped in #1463 and wedged the operator's mirror tab on
/// its veil for four days (2026-08-14). The binding must execute before
/// the replay; `node --check` cannot see this class, only ordering can.
#[test]
fn the_planet_gpu_binding_precedes_the_saved_hud_layout_replay() {
    let declaration = EMBEDDED_APP_JS
        .find("\nlet PLANET_GPU")
        .expect("the PLANET_GPU binding");
    let replay = EMBEDDED_APP_JS
        .find("\napplySavedHudLayouts();")
        .expect("the top-level saved-layout replay call");
    assert!(
        declaration < replay,
        "`let PLANET_GPU` executes after the top-level `applySavedHudLayouts()` \
             call — a saved HUD layout crashes the whole client in the temporal \
             dead zone"
    );
}

/// Map search is deliberately a client-side read of the observation the
/// browser already owns. Like Civ VI's own panel it covers every revealed
/// tile while listing units only in exact sight, understands the named
/// things the game indexes on a plot, and paints the same result on both
/// supported map projections.
/// A rival's buildings are searchable as in Civ VI, on the search's own
/// request. Served by one router only, the feature would work in development
/// and be dead on civvis.ai; carried on `/state`, every frame would pay for it.
#[test]
fn rival_buildings_reach_the_search_on_its_own_request() {
    let js = EMBEDDED_APP_JS;
    assert!(js.contains(r#"fetchJSON("/map-search-buildings")"#));
    assert!(
        js.contains("if (query || exclude) requestMapSearchSites();"),
        "the read belongs to a search that wants terms and to nothing else"
    );
    let search = js
        .split_once("\nfunction computeMapSearchMatches(")
        .expect("search body")
        .1
        .split_once("\n}\n")
        .expect("end of search body")
        .0;
    assert!(
        search.contains("for (const site of mapSearchSitesFor(st))")
            && search.contains("add(site.pos, site.owner, \"Building\""),
        "a site goes through `add`, so it stays clipped to the revealed map"
    );
    for router in [include_str!("../server.rs"), include_str!("../wasm.rs")] {
        assert!(router.contains(r#"("GET", "/map-search-buildings")"#));
    }
    assert!(include_str!("../../beta/shim.js").contains("\"/map-search-buildings\""));
}

#[test]
fn browser_search_lights_every_matching_visible_tile() {
    let sidebar = EMBEDDED_INDEX
        .split_once("<div class=\"side-scroll\">")
        .expect("command deck scroller")
        .1
        .split_once("\n  </div>\n  <button id=\"side-resize-handle\"")
        .expect("end of command deck scroller")
        .0;
    let lenses_at = sidebar
        .find("id=\"map-lenses\"")
        .expect("map lens menu in the deck");
    let search_at = sidebar
        .find("id=\"map-search\"")
        .expect("map search control in the deck");
    let shortcuts_at = sidebar
        .find("<span>Keyboard shortcuts</span>")
        .expect("keyboard shortcuts");
    assert!(
        lenses_at < shortcuts_at && shortcuts_at < search_at,
        "map search should follow the lenses and keyboard shortcuts in the deck menu"
    );
    assert!(sidebar.contains("id=\"map-search-input\" type=\"search\""));
    assert!(sidebar.contains("id=\"map-search-civ\""));
    assert!(sidebar.contains("aria-live=\"polite\""));
    assert!(sidebar.contains("<details class=\"map-search-filters\">"));
    // When the menu fits, the inline search sits against its bottom edge.
    // It is not a pill floating over the map or a separate dock.
    assert!(EMBEDDED_INDEX
        .contains("#map-search {\n    position: relative; flex: 0 0 auto; margin-top: auto;"));
    assert_eq!(EMBEDDED_INDEX.matches("id=\"map-search\"").count(), 1);
    assert!(
        !EMBEDDED_INDEX.contains("#map-search {\n    position: absolute;"),
        "the map search must not float over the map"
    );

    let matcher = EMBEDDED_INDEX
        .split_once(
            "function computeMapSearchMatches(st, query, civFilter = mapSearchCivId, exclude = mapSearchExclude) {",
        )
        .expect("map search matcher")
        .1
        .split_once("\nfunction mapSearchMatches() {")
        .expect("end of map search matcher")
        .0;
    assert!(matcher.contains("new Set(st.map.tiles.map(tile => key(tile.pos)))"));
    assert!(matcher.contains("new Set((st.visible || []).map(key))"));
    assert!(
        matcher.contains("if (!visible.has(key(unit.pos))) continue;"),
        "a unit is found only while it is in exact sight, as in Civ VI"
    );
    assert!(
        !matcher.contains("turn_visible"),
        "revealed tiles and exact sight are the only two scopes Civ VI's search uses"
    );
    // Every plot fact `GetPlotSearchTerms` indexes that the observation
    // carries. A field missing here is a term the game finds and this cannot.
    for field in [
        "tile.terrain",
        "tile.feature",
        "tile.resource",
        "tile.improvement",
        "tile.district",
        "tile.planned_district",
        "tile.wonder",
        "tile.hills",
        "tile.river",
        "tile.road",
        "tile.appeal",
        "tile.continent",
        "tile.pillaged",
        "tile.fallout_until",
        "tile.coastal_lowland",
        "tile.flooded",
        "tile.submerged",
        "tile.drought",
        "tile.storm",
        "st.cities",
        "st.units",
        "st.camps",
        "city.buildings",
        "city.citizens?.specialists",
        "item.wonder",
        "unit.formation",
    ] {
        assert!(matcher.contains(field), "map search ignores {field}");
    }
    for term in [
        "\"Owned\"",
        "\"Unclaimed\"",
        "\"Water\"",
        "\"Impassable\"",
        "\"Natural Wonder\"",
        "\"Under Construction\"",
        "\"Contamination\"",
        "\"Specialist\"",
        "\"City Center\"",
        "\"Melee\"",
        "\"Ranged\"",
        "\"Siege\"",
        "\"Land Combat\"",
        "\"Naval Combat\"",
        "\"Air Combat\"",
        "\"Corps\"",
        "\"Army\"",
        "\"Fleet\"",
        "\"Armada\"",
        "forest:\"Woods\"",
        "jungle:\"Rainforest\"",
        "goody_hut:\"Tribal Village\"",
        "barbarian_camp:\"Barbarian Outpost\"",
    ] {
        assert!(matcher.contains(term), "map search cannot find {term}");
    }
    assert!(matcher.contains("RULES?.districts?.[district]?.replaces"));
    assert!(matcher.contains("if (selectedCiv && String(owner) !== selectedCiv) return;"));
    assert!(
        matcher.contains("if (!needle || mapSearchTextMatches(values, needle)) matches.add(at);")
    );
    assert!(
        matcher.contains(
            "if (excludedWords.some(word => mapSearchWordFound(haystack, word))) continue;"
        ),
        "the exclude box is Civ VI's search filter: none of its terms may match"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            "if (needle.split(\" \").every(word => mapSearchWordFound(haystack, word))) return true;"
        ),
        "every word typed must match, in any order, as in Civ VI"
    );
    assert!(sidebar.contains("id=\"map-search-exclude\" type=\"search\""));
    assert!(sidebar.contains("id=\"map-search-suggestions\" role=\"listbox\""));
    assert!(EMBEDDED_INDEX.contains("function mapSearchSuggestions(typed, st = state) {"));
    assert!(EMBEDDED_INDEX.contains("function mapSearchKnownCivilizations(st)"));
    assert!(EMBEDDED_INDEX
        .contains("player && !player.is_barbarian && player.civ && owners.has(String(player.id))"));
    assert!(EMBEDDED_INDEX.contains(
        "for (const unit of st.units || []) if (visible.has(key(unit.pos))) noteOwner(unit.owner);"
    ));
    let civilization_sync = EMBEDDED_INDEX
        .split_once("function syncMapSearchCivilizations(st = state) {")
        .expect("civilization-filter synchronizer")
        .1
        .split_once("\nfunction computeMapSearchMatches(")
        .expect("end of civilization-filter synchronizer")
        .0;
    assert!(civilization_sync
        .contains("const optionsChanged = !mapSearchCivilizationOptions(select, entries);"));
    assert!(civilization_sync
        .contains("if (optionsChanged && document.activeElement === select) return false;"));
    assert!(civilization_sync
        .contains("if (optionsChanged) {\n    select.replaceChildren(...entries.map"));
    assert_eq!(
        civilization_sync.matches("select.replaceChildren").count(),
        1,
        "the native civilization picker must stay intact when the visible roster is unchanged"
    );
    assert!(EMBEDDED_INDEX.contains(
        "mapSearchCiv.addEventListener(\"blur\", () => {\n  // Apply a roster change held back while the native picker was expanded.\n  if (!syncMapSearchCivilizations()) return;"
    ));
    assert!(EMBEDDED_INDEX.contains("syncMapSearchCivilizations(st);"));
    assert!(EMBEDDED_INDEX.contains("drawFlatMapSearchHighlights(tiles);"));
    assert!(EMBEDDED_INDEX.contains("drawPlanetMapSearchHighlights(cells);"));
    let render = EMBEDDED_INDEX.split_once("function render(st,").unwrap().1;
    let (before_search, _) = render
        .split_once("syncMapSearchCivilizations(st);\n  syncMapSearchStatus();")
        .expect("the map search filter and status must follow the incoming map");
    assert!(before_search.contains("TMAP = nextTileIndex("));
    assert!(EMBEDDED_INDEX
        .contains("const selected = mapSearchCivId && select?.selectedOptions?.[0]?.textContent;"));
    let lens_setter = EMBEDDED_INDEX
        .split_once("function setMapLens(next) {")
        .expect("lens setter")
        .1
        .split_once("\nfunction modeline() {")
        .expect("end of lens setter")
        .0;
    assert!(
        !lens_setter.contains("mapSearch"),
        "a lens must not clear an active map search"
    );
}

/// The omniscient spectator has no seat: `state.player` merely follows
/// the acting major, so a district lens keyed to it flashed a different
/// empire's information every simulated turn — and reset itself whenever
/// the acting civilization replaced the selected family with a unique.
/// Above the world the lens must instead hold still and show everything.
#[test]
fn browser_district_lens_holds_still_above_the_world() {
    // One switch, read everywhere the lens would otherwise follow the
    // acting player.
    assert!(EMBEDDED_INDEX.contains("function districtLensOmniscient() {"));
    assert!(EMBEDDED_INDEX
        .contains("return !!state?.spectate && !Number.isInteger(state?.view_player);"));
    // The lens list offers the stable base families and signs itself with
    // a constant name, so nothing rebuilds — or resets the active lens —
    // as turns rotate.
    assert!(EMBEDDED_INDEX.contains(".filter(district => !RULES.districts[district]?.unique_to)"));
    assert!(EMBEDDED_INDEX.contains("? \"omniscient\" : state?.players?.[viewer]?.civ || \"\";"));
    // Every empire's ground answers at once: existing districts match by
    // family and price themselves by their own rules, and candidate plots
    // are forecast for each empire with the district its civilization
    // actually builds.
    assert!(EMBEDDED_INDEX.contains("function districtLensCivVariant(family, civ) {"));
    assert!(
        EMBEDDED_INDEX.contains("if (!districtLensIsFamily(tile.district, district)) continue;")
    );
    assert!(EMBEDDED_INDEX
        .contains("? districtLensCivVariant(district, state.players?.[city.owner]?.civ)"));
    // The one observed seat's private reads — its laboratory and its
    // policy cards — are skipped above the world instead of flickering
    // through whichever empire happens to be acting.
    assert!(EMBEDDED_INDEX
        .contains("return districtLensOmniscient() ? null : new Set(state?.me?.techs || []);"));
    assert!(EMBEDDED_INDEX
        .contains("if (districtLensOmniscient() || owner !== districtLensViewer()) return 0;"));
    // Districts without adjacency rules — the Aerodrome family and
    // friends, exactly as in Civilization VI — say so in the modeline
    // rather than reading as a broken lens.
    assert!(EMBEDDED_INDEX.contains("function districtLensFamilyHasAdjacency(district) {"));
    assert!(EMBEDDED_INDEX.contains("no adjacency bonuses in Civ VI — showing legal sites"));
}

/// Every lobby setting is answered before a game starts: each select
/// offers only real values, and a victory condition is the two states a
/// checkbox knows. Nothing in the panel stands in for a decision that has
/// not been made, and nothing rolls one on somebody's behalf.
#[test]
fn every_game_setting_is_answered_before_a_game_starts() {
    for setting in [
        "baseruleset",
        "humanplayers",
        "gamemode",
        "startera",
        "futureera",
        "leaderpool",
        "leaderselection",
        "leader",
        "difficulty",
        "mapshape",
        "maptype",
        "mappoles",
        "np",
        "teams",
        "gamespeed",
    ] {
        let select = format!("id=\"{setting}\"");
        let at = EMBEDDED_INDEX
            .find(&select)
            .unwrap_or_else(|| panic!("browser setup is missing the {setting} select"));
        let tail = &EMBEDDED_INDEX[at..];
        let end = tail.find("</select>").expect("unterminated select");
        assert!(
            !tail[..end].contains("?????"),
            "the {setting} setting still offers a non-answer"
        );
    }
    let input = "mapseed";
    assert!(
        EMBEDDED_INDEX.contains(&format!("id=\"{input}\" type=\"number\"")),
        "browser setup is missing the {input} numeric input"
    );
    assert!(
        !EMBEDDED_INDEX.contains("id=\"citystates\""),
        "city-state count should come from the selected map size"
    );
    for victory in [
        "science",
        "culture",
        "religious",
        "diplomatic",
        "domination",
        "score",
    ] {
        assert!(EMBEDDED_INDEX.contains(&format!("id=\"victory-{victory}\" checked>")));
    }
    // The lobby reads its own controls once, with no resolving pass and no
    // remembered marks between the panel and the payload.
    assert!(EMBEDDED_INDEX.contains("const payload = selectedSimulationSettings();"));
    assert!(EMBEDDED_INDEX.contains("const settings = selectedSimulationSettings();"));
    assert!(EMBEDDED_INDEX.contains("seed: settings.seed ?? Math.floor(Math.random() * 1e9)"));
    assert!(EMBEDDED_INDEX.contains("const changed = human || (activeSimulationSettingsKey"));
    assert!(EMBEDDED_INDEX.contains("spectate: humanPlayers === \"ai_sim\","));
    assert!(
        !EMBEDDED_INDEX.contains("num_city_states: cityStates"),
        "the lobby should not send a custom city-state count"
    );
    assert!(
        !EMBEDDED_INDEX.contains("max_turns: turnLimit"),
        "the turn cap should come from the selected game speed"
    );
    // None of the machinery that used to stand in for an unmade decision
    // survives anywhere in the client.
    for gone in [
        "?????",
        "RANDOM_SETTING",
        "randomSettings",
        "feelingLucky",
        "luckybtn",
        "randomnote",
        "civvis-random-settings-v1",
        "victory-random",
        "indeterminate",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the client still carries the settings-left-to-chance machinery: {gone}"
        );
    }
}

/// Teams are chosen in the lobby and are permanent once the world exists,
/// so the division the browser asked for has to be readable back out of
/// `/state`: a page that reloads over a team game offers to restart *that*
/// game rather than a free-for-all with the same map.
#[test]
fn a_team_division_reaches_the_world_and_comes_back_in_the_state() {
    let stock = current();
    let small = json!({"num_players": 4, "width": 20, "height": 14, "num_city_states": 1});
    let mut request = small.clone();
    request["teams"] = json!([0, 0, 1, 1]);
    let params = new_game_params(&stock, &request);
    assert_eq!(params.teams, vec![Some(0), Some(0), Some(1), Some(1)]);
    let session = Session::new(params);
    assert_eq!(session.state()["teams"], json!([0, 0, 1, 1]));
    // A free-for-all is every seat playing for itself, said out loud, so
    // the lobby can tell it from a world that never mentioned teams.
    let alone = Session::new(new_game_params(&stock, &small));
    assert_eq!(alone.state()["teams"], json!([null, null, null, null]));
    // The staged world carries the same division, or the exhibition's next
    // game would quietly drop it between staging and starting.
    let staged = shared_for(Session::new(current()));
    staged.stage_next_game_settings(&request);
    assert_eq!(
        decorated_state(&staged)["next_game_settings"]["teams"],
        json!([0, 0, 1, 1])
    );
}

/// Planet is drawn from geometry the client cannot derive, so the
/// protocol has to carry it — but only when asked, because the ordinary
/// observation is polled every turn and is already large.
#[test]
fn a_globe_hands_the_browser_its_shape_only_when_asked() {
    let size = crate::setup::MapSize::for_players(2);
    let (width, height) = size.dimensions(MapTopology::Planet);
    let game = Game::new_with(crate::game::GameOptions {
        map_topology: MapTopology::Planet,
        ..crate::game::GameOptions::new(2, width, height, 6_031, 30, 2)
    });
    let plain = crate::obs::observation_spectator(&game, 0);
    assert!(
        plain["map"]["planet"].is_null(),
        "the poll never carries geometry"
    );
    assert_eq!(plain["map"]["shape"], "planet");

    let geometry = crate::obs::planet_geometry(&game).expect("a globe has geometry");
    assert_eq!(geometry["frequency"], size.globe_frequency);
    let cells = geometry["cells"].as_array().unwrap();
    assert_eq!(cells.len(), game.map.tiles.len());
    let corners = geometry["corners"].as_array().unwrap();
    assert_eq!(corners.len() % 3, 0);
    // Each corner is shared by the three tiles meeting there, and is sent
    // once: a frequency-n globe has 20n² of them.
    let frequency = size.globe_frequency as usize;
    assert_eq!(corners.len() / 3, 20 * frequency * frequency);
    let mut pentagons = 0;
    for cell in cells {
        let entry = cell.as_array().unwrap();
        let pos = (
            entry[0].as_i64().unwrap() as i32,
            entry[1].as_i64().unwrap() as i32,
        );
        assert!(game.map.tiles.contains_key(&pos));
        match entry.len() - 2 {
            5 => pentagons += 1,
            6 => {}
            other => panic!("{pos:?} was sent {other} corners"),
        }
        for index in &entry[2..] {
            assert!((index.as_i64().unwrap() as usize) < corners.len() / 3);
        }
    }
    assert_eq!(pentagons, 12, "a globe closes with twelve pentagons");

    // A flat map has no geometry to send.
    let flat = Game::new(2, 44, 26, 6_031, 30, 2);
    assert!(crate::obs::planet_geometry(&flat).is_none());
}

/// Picking the globe re-expresses the chosen size in the rectangle a globe
/// is stored in, so the lobby and the world it builds agree.
#[test]
fn choosing_the_globe_resizes_the_world_it_builds() {
    let current = current();
    let planet = new_game_params(&current, &json!({"map_topology": "planet"}));
    let size = crate::setup::MapSize::from_dimensions(current.width, current.height)
        .unwrap_or_else(|| crate::setup::MapSize::for_players(current.num_players));
    assert_eq!(planet.map_topology, MapTopology::Planet);
    assert_eq!(
        (planet.width, planet.height),
        (
            crate::sphere::Sphere::width_for(crate::mapgen::globe_frequency(
                current.width,
                current.height
            )),
            crate::sphere::Sphere::height_for(crate::mapgen::globe_frequency(
                current.width,
                current.height
            ))
        )
    );
    // A stock size keeps its own globe.
    let stock = new_game_params(
        &Params {
            width: size.width,
            height: size.height,
            ..current.clone()
        },
        &json!({"map_topology": "planet"}),
    );
    assert_eq!(
        (stock.width, stock.height),
        (size.globe_width(), size.globe_height())
    );
    assert_eq!(
        crate::setup::MapSize::from_dimensions(stock.width, stock.height).map(|found| found.id),
        Some(size.id),
        "the globe still reports the size it was chosen at"
    );
    // Changing what fills the world does not change its shape: a globe
    // asked for Continents is a globe of continents, and keeps its
    // rectangle.
    let still_round = new_game_params(&stock, &json!({"map_script": "continents"}));
    assert_eq!(still_round.map_topology, MapTopology::Planet);
    assert_eq!(
        (still_round.width, still_round.height),
        (size.globe_width(), size.globe_height())
    );
    // Asking for the flat shape is what flattens it, and back comes the
    // size's own rectangle.
    let flat = new_game_params(&stock, &json!({"map_topology": "flat"}));
    assert_eq!((flat.width, flat.height), (size.width, size.height));
    // Fixed geography changes the coastline source, not the selected
    // shape: Earth can be sampled onto a flat atlas too.
    let earth = new_game_params(
        &flat,
        &json!({"map_script": "true_start_earth", "map_topology": "flat"}),
    );
    assert_eq!(earth.map_topology, MapTopology::Flat);
    assert_eq!((earth.width, earth.height), (size.width, size.height));
}

#[test]
fn globe_tilt_rotates_the_camera_without_squashing_its_limb() {
    // A flat chart is allowed to use a ground-plane projection.  Once the
    // world is known to be round, pitch must instead be part of the 3D view
    // basis, so the orthographic ocean, rim, tiles, and hit cells retain a
    // circular silhouette at every tilt.
    assert!(EMBEDDED_INDEX.contains("function planetCameraBase()"));
    assert!(EMBEDDED_INDEX.contains("function planetTiltBasis(basis, tilt = cam.tilt)"));
    assert!(EMBEDDED_INDEX.contains("planetSpin(basis, basis.right, angle)"));
    assert!(EMBEDDED_INDEX.contains("function planetUntiltBasis(basis, tilt = cam.tilt)"));
    assert!(
        EMBEDDED_INDEX.contains("...planetBasisCamera(planetTiltBasis(planetViewBasis(camera)))")
    );
    assert!(EMBEDDED_INDEX.contains("const view = planetBasisCamera(planetUntiltBasis(basis));"));
    assert!(EMBEDDED_INDEX.contains("function planetGroundProjection()"));
    assert!(EMBEDDED_INDEX.contains("return knowsGlobe() ? 1 : cameraTiltProjection();"));
    assert!(EMBEDDED_INDEX.contains("const projection = planetGroundProjection();"));
}

/// The CITY figure in the standings is a count, and clicking it answers
/// "which ones?" with rows rather than with a change of view: that
/// empire's cities open directly under its seat, one per row on the
/// table's own tracks, ordered by whatever fact the table itself is
/// sorted on. Only one empire's list is open at a time.
#[test]
fn browser_standings_city_count_opens_that_empires_cities_under_its_row() {
    // One open list, held as the seat it belongs to; a second count
    // clicked replaces it, and clicking the lit count closes it.
    assert!(EMBEDDED_INDEX.contains("let hudOpenCityList = null;"));
    assert!(EMBEDDED_INDEX.contains("function togglePlayerHudCityList(id)"));
    assert!(
        EMBEDDED_INDEX.contains("hudOpenCityList = hudOpenCityList === id ? null : id;"),
        "one empire's city list is open at a time, and its own count closes it"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            "if (hudOpenCityList !== null && !majors.some(p => p.id === hudOpenCityList))\n    hudOpenCityList = null;"
        ),
        "a list stays open only for a seat still in the table"
    );
    // The count is the control: it carries the cities action instead of
    // the watch action every other value cell answers with, says whether
    // its list is open, and stays lit while it is.
    assert!(EMBEDDED_INDEX.contains("if (kind === \"cities\") {"));
    assert!(EMBEDDED_INDEX.contains(
        "class=\"ribbon-stat cities hud-city-toggle${isLeader ? \" category-leader\" : \"\"}\" data-hud-col=\"cities\" `"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "`data-hud-action=\"cities\" data-hud-civ=\"${p.id}\" aria-expanded=\"${open}\" `"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "else if (target.dataset.hudAction === \"cities\") togglePlayerHudCityList(id);"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "#playerhud .hud-city-toggle[aria-expanded=\"true\"] { background: #ffffff10; }"
    ));
    // The rows are rows of the same table — the same card class on the
    // same shared tracks — directly after the seat's own card, and the
    // seat's card says its list is open.
    assert!(EMBEDDED_INDEX
        .contains("function playerHudCityRows(player, cities, hidden, visibleColumns)"));
    assert!(EMBEDDED_INDEX.contains(
        "(citiesOpen ? playerHudCityRows(p, openCities, hiddenCities, visibleColumns) : \"\");"
    ));
    assert!(EMBEDDED_INDEX.contains("${citiesOpen ? \" cities-open\" : \"\"}"));
    assert!(EMBEDDED_INDEX
        .contains("class=\"diplomacy-card hud-city-row${capital ? \" capital\" : \"\"}\""));
    // The name runs on across every silent identity cell after it rather
    // than being crushed into one narrow track beside a row of blanks.
    assert!(EMBEDDED_INDEX.contains(
        "while (index + span < visibleColumns.length && silent(visibleColumns[index + span])) span++;"
    ));
    assert!(EMBEDDED_INDEX.contains("style=\"grid-column:span ${span}\""));
    assert!(EMBEDDED_INDEX.contains("#playerhud .diplomacy-card.hud-city-row {"));
    // The list follows the table's sort wherever a city has the fact, and
    // an unavailable reading sorts below every observed one exactly as it
    // does for a seat. Under a head no city has a reading for, the empire's
    // own order carries the list: capital, then the largest.
    assert!(EMBEDDED_INDEX.contains("function playerHudCitySortValue(city, key)"));
    assert!(EMBEDDED_INDEX.contains("function sortedPlayerHudCities(cities)"));
    assert!(EMBEDDED_INDEX.contains(
        "sortedPlayerHudCities((state.cities || []).filter(city => city.owner === openCityPlayer.id))"
    ));
    assert!(EMBEDDED_INDEX.contains("const leftValue = playerHudCitySortValue(left, key);"));
    assert!(EMBEDDED_INDEX
        .contains("if (key === \"population\") return playerHudCityFigure(city.pop);"));
    assert!(EMBEDDED_INDEX.contains(
        "if (PLAYER_HUD_CITY_YIELD_KEYS.has(key)) return playerHudCityFigure(city.yields?.[key]);"
    ));
    assert!(
        EMBEDDED_INDEX.contains(
            "return Number(Boolean(right.is_capital)) - Number(Boolean(left.is_capital)) ||"
        ),
        "the capital leads the fallback order"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("if (leftValue !== rightValue) return leftValue === null ? 1 : -1;")
            .count(),
        2,
        "seats and cities keep the same rule for an unavailable reading"
    );
    // A city's name goes to the map as the civilization's goes to its
    // capital, and the count that the frame cannot account for under fog
    // is said in words rather than left as a shorter list.
    assert!(EMBEDDED_INDEX.contains("function focusHudCity(cityId)"));
    assert!(EMBEDDED_INDEX.contains("if (target.dataset.hudAction === \"city\") {"));
    assert!(EMBEDDED_INDEX.contains("data-hud-action=\"city\" data-hud-city=\"${city.id}\""));
    assert!(EMBEDDED_INDEX.contains("more under fog"));
    // The seats always fit the masthead as they did; the open list may grow
    // it only to its share of the map, and scrolls past that.
    assert!(EMBEDDED_INDEX.contains("const PLAYER_HUD_CITY_LIST_MAP_SHARE = .6;"));
    assert!(EMBEDDED_INDEX.contains("const rows = Math.max(1, majors.length + cityRowsShown);"));
    assert!(EMBEDDED_INDEX.contains("Math.min(playerHudContentHeight(rows),"));
}

#[test]
fn the_gene_program_route_reports_the_ledger_and_vouches_for_armed_tags() {
    use crate::ai::gene_ledger;
    // A ledger-held tag is the one thing an arm may legally force on; the
    // handler must echo it and drop a name the ledger could not seat, so an
    // armed chip in the panel always means what `civvis_orders --with` would
    // accept. The forceable set is read from the generated ledger rather than
    // pinned, so the test survives every regeneration.
    let forceable = gene_ledger::forceable_treatments();
    let mut armed: Vec<String> = vec!["not-a-gene".into()];
    if let Some(tag) = forceable.first() {
        armed.push((*tag).to_string());
    }
    let answer = crate::routes::gene_program(&armed);
    assert_eq!(
        answer["policy"].as_str(),
        Some(gene_ledger::deployment_policy())
    );
    let echoed: Vec<&str> = answer["armed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag.as_str().unwrap())
        .collect();
    assert!(!echoed.contains(&"not-a-gene"));
    if let Some(tag) = forceable.first() {
        assert!(echoed.contains(tag));
    }
    let genes = answer["genes"].as_array().unwrap();
    assert!(!genes.is_empty());
    // The panel's figures are the committed ranking's: every ranked gene
    // carries a whole row, and the sample behind them is stated.
    assert!(answer["ranking"]["seats"].as_u64().unwrap() > 0);
    assert!(answer["ranking"]["newest_end"].is_string());
    let ranked: Vec<&Value> = genes.iter().filter(|gene| gene["rank"].is_u64()).collect();
    assert!(!ranked.is_empty());
    for gene in ranked {
        assert!(gene["diff_points"].is_number(), "{gene}");
        let helps = gene["p_helps"].as_f64().unwrap();
        assert!((0.0..=100.0).contains(&helps), "{gene}");
    }
    for gene in genes {
        let tag = gene["tag"].as_str().unwrap();
        assert!(crate::ai::gene(tag).is_some(), "unknown tag {tag}");
        // The verdict block travels whole or not at all: a priced gene
        // carries the ledger's word, an unpriced one answers null.
        assert_eq!(
            gene["verdict"].is_string(),
            crate::ai::ledger_verdict(tag).is_some()
        );
    }
    // The ranking's description column reaches the panel: every priced gene
    // is a row of the committed ranking table, so a priced program row with
    // no prose means the embedded-table parse has drifted from the format
    // `tools/genes.py write` emits.
    let priced: Vec<&Value> = genes
        .iter()
        .filter(|gene| gene["verdict"].is_string())
        .collect();
    assert!(!priced.is_empty());
    for gene in &priced {
        let description = gene["description"].as_str().unwrap_or_default();
        assert!(
            description.len() > 15,
            "no ranking description for priced gene {}",
            gene["tag"]
        );
        assert!(
            !description.contains('`') && !description.contains('|'),
            "ranking cells bled into the description of {}",
            gene["tag"]
        );
    }
    // Every deployed treatment reads as on, and an armed tag is on nowhere
    // else: armed means the ledger itself still holds it out of deployment.
    let on_tags: Vec<&str> = genes
        .iter()
        .filter(|gene| gene["on"].as_bool() == Some(true))
        .map(|gene| gene["tag"].as_str().unwrap())
        .collect();
    for tag in gene_ledger::deployment_treatments() {
        assert!(
            on_tags.contains(&tag),
            "deployed {tag} missing from the program"
        );
    }
    for tag in &echoed {
        let row = genes
            .iter()
            .find(|gene| gene["tag"].as_str() == Some(tag))
            .unwrap();
        assert_eq!(row["armed"].as_bool(), Some(true));
        assert_eq!(row["on"].as_bool(), Some(false));
    }
}

#[test]
fn browser_orders_controls_interface_setup_and_logs() {
    // Readability is a shared interface contract, not a collection of
    // one-off enlargements. Panels inherit one system stack and a named
    // scale with a 9px floor; map labels use the same platform-native
    // stack instead of depending on an unbundled webfont.
    assert!(EMBEDDED_INDEX.contains("--font-ui: system-ui"));
    assert!(EMBEDDED_INDEX.contains("--type-micro: 9px;"));
    assert!(EMBEDDED_INDEX.contains("--type-body: 14px;"));
    assert!(EMBEDDED_INDEX.contains("font: var(--type-body)/1.5 var(--font-ui);"));
    assert!(EMBEDDED_INDEX.contains("text-size-adjust: 100%"));
    assert!(EMBEDDED_INDEX
        .contains("${9 * pixel}px system-ui, -apple-system, BlinkMacSystemFont, sans-serif"));
    for illegible in [
        "font-size: 5.5px",
        "font-size: 6px",
        "font-size: 7px",
        "font-size: 8px",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(illegible),
            "browser CSS should not restore the illegible {illegible} declaration"
        );
    }
    for players in [2, 4, 6, 8, 10, 12] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{players}\"")),
            "browser setup is missing the {players}-player map size"
        );
    }
    assert!(EMBEDDED_INDEX.contains("RULES.map_sizes.map(size =>"));
    assert!(EMBEDDED_INDEX.contains("RULES.map_scripts.map(script =>"));
    assert!(EMBEDDED_INDEX.contains("RULES.game_speeds.map(speed =>"));
    assert!(EMBEDDED_INDEX.contains("id=\"humanplayers\""));
    assert!(EMBEDDED_INDEX.contains(">Human players<"));
    // The Human players choice is no longer offered in the panel (operator,
    // 2026-12-03: "Remove the human players selectoin"). The select stays,
    // hidden, as the page's record of who plays the next game — it opens on
    // the AI-only simulation, and the front door and civvis.ai/debugger set
    // the Sim debugger from code — so its label is hidden twice over: by the
    // attribute, and by a rule no later display declaration can undo.
    assert!(EMBEDDED_INDEX.contains(
        "<label class=\"small human-players-setting\" hidden>Human players<select id=\"humanplayers\""
    ));
    assert!(EMBEDDED_INDEX.contains(".human-players-setting { display: none !important; }"));
    assert!(
        EMBEDDED_INDEX.contains("<option value=\"ai_sim\" selected>AI-only simulation</option>")
    );
    assert!(EMBEDDED_INDEX.contains("id=\"gamemode\""));
    assert!(EMBEDDED_INDEX.contains(">Game mode<"));
    // The Tactics game mode is offered beside Civvis, from the markup: the
    // choice between whole games is not data the server rosters. The full
    // game wears the project's own name; only its wire value stays `civ`,
    // because staged settings and saved lobbies already carry it.
    assert!(EMBEDDED_INDEX.contains("<option value=\"civ\" selected>CIVVIS</option>"));
    assert!(EMBEDDED_INDEX.contains("<option value=\"tactics\">Tactics</option>"));
    // Who plays leads the primary path. The advanced ruleset and the
    // start-era ladder still come from the server, so a new ruleset — or a
    // rung somebody finally builds — never means editing the markup.
    assert!(EMBEDDED_INDEX.contains("id=\"baseruleset\""));
    assert!(EMBEDDED_INDEX.contains(">Base game ruleset<"));
    assert!(EMBEDDED_INDEX.contains("RULES.base_rulesets.map(ruleset =>"));
    assert!(EMBEDDED_INDEX.contains("id=\"startera\""));
    assert!(EMBEDDED_INDEX.contains(">Start era<"));
    assert!(EMBEDDED_INDEX.contains("RULES.start_eras.map(era =>"));
    assert!(EMBEDDED_INDEX.contains("base_ruleset: baseRuleset, start_era: startEra,"));
    // The hidden select keeps its place at the head of the pass, so the
    // controls the Sim debugger shows under it still read in order.
    assert!(
        EMBEDDED_INDEX.find(">Human players<") < EMBEDDED_INDEX.find(">Base game ruleset<"),
        "who plays must lead the primary setup path"
    );
    // Which game is being set up decides what every control under it
    // means — the size roster, the map roster, the victory conditions and
    // the arena card all follow it — so it is asked before who is playing
    // it rather than from behind a disclosure most of the way down.
    assert!(
        EMBEDDED_INDEX.find(">Game mode<") < EMBEDDED_INDEX.find(">Human players<"),
        "the game mode must lead the whole setup panel"
    );
    assert!(
        !EMBEDDED_INDEX.contains("data-advanced-order=\"5\""),
        "the game mode must not be back in the advanced drawer"
    );
    // The eon that used to sit above the era is gone from the lobby, and
    // the ladder it hung off with it.
    assert!(!EMBEDDED_INDEX.contains("id=\"starteon\""));
    assert!(!EMBEDDED_INDEX.contains(">Start eon<"));
    assert!(!EMBEDDED_INDEX.contains("start_eon"));
    assert!(EMBEDDED_INDEX.contains("id=\"leaderpool\""));
    assert!(EMBEDDED_INDEX.contains(">Civ 6 Leaders</option>"));
    assert!(EMBEDDED_INDEX.contains(">Expanded Historical Figures</option>"));
    assert!(EMBEDDED_INDEX.contains(">Today's Leaders — roster pending</option>"));
    assert!(
        EMBEDDED_INDEX.find(">Civ 6 Leaders</option>")
            < EMBEDDED_INDEX.find(">Expanded Historical Figures</option>")
            && EMBEDDED_INDEX.find(">Expanded Historical Figures</option>")
                < EMBEDDED_INDEX.find(">Today's Leaders — roster pending</option>"),
        "leader tiers must remain Civ 6, historical, then today"
    );
    assert!(EMBEDDED_INDEX.contains("leader_pool: leaderPool"));
    assert!(EMBEDDED_INDEX.contains("function syncLeaderPool()"));
    assert!(EMBEDDED_INDEX.contains("RULES.leader_pools"));
    assert!(EMBEDDED_INDEX.contains("True Start:"));
    assert!(EMBEDDED_INDEX.contains("id=\"maptype\""));
    // The globe has its own renderer, and it is the only one: both globe
    // scripts are drawn by it, so neither needs a projection of its own.
    assert!(EMBEDDED_INDEX.contains("function drawPlanetMap()"));
    // A world faces the way it was found until north is discovered, so
    // nothing in the viewer may go back to a bare north-up reset: the
    // camera paths, the compass and the minimap all read one bearing.
    assert!(EMBEDDED_INDEX.contains("function restingRot()"));
    assert!(EMBEDDED_INDEX.contains("function worldFacing(seed)"));
    assert!(EMBEDDED_INDEX.contains("function adoptWorldFacing(st)"));
    assert!(EMBEDDED_INDEX.contains("found_north !== false"));
    // A world's shape and its bearing are earned by going round it: until
    // then the chart is unrolled about one fixed place instead of about the
    // camera, so panning east does not hand back the coasts you started
    // from, and the thumbnail frames the ground that is known rather than
    // the whole rectangle.
    assert!(EMBEDDED_INDEX.contains("function wentAround(st = state)"));
    assert!(EMBEDDED_INDEX.contains("went_around !== false"));
    assert!(EMBEDDED_INDEX.contains("function chartAnchorX()"));
    assert!(EMBEDDED_INDEX.contains("function chartCovers(worldX)"));
    assert!(EMBEDDED_INDEX.contains("function miniBounds()"));
    assert!(EMBEDDED_INDEX.contains("function axisRot()"));
    assert!(!EMBEDDED_INDEX.contains("Math.round((cam.x - x) / WW()) * WW()"));
    // The same rule one step out: a world is drawn as its own people draw
    // it. Until they have proved it round the viewer must keep the chart
    // projection, keep the zoom short of anything that would show them an
    // object, and keep the sky empty — and the world chart in the corner
    // has to obey the same limit, or it hands back what the map withheld.
    assert!(EMBEDDED_INDEX.contains("knows_globe !== false"));
    assert!(EMBEDDED_INDEX.contains("sees_exoplanet !== false"));
    assert!(EMBEDDED_INDEX.contains("function visibleSkyBodies(st = state)"));
    assert!(EMBEDDED_INDEX.contains("function planetMainUsesChart()"));
    assert!(EMBEDDED_INDEX.contains("return !knowsGlobe() || mapProjectionsSwapped();"));
    assert!(EMBEDDED_INDEX.contains("chart:planetMainUsesChart()"));
    assert!(EMBEDDED_INDEX.contains("function planetChartFloor(centerX, centerY)"));
    assert!(EMBEDDED_INDEX.contains("function planetScaleClamp(scale)"));
    assert!(EMBEDDED_INDEX.contains("function planetMiniScale(width, height)"));
    assert!(EMBEDDED_INDEX.contains("id=\"compass\""));
    assert!(EMBEDDED_INDEX.contains("id=\"compass-needle\""));
    assert!(EMBEDDED_INDEX.contains("resetMapFacing()"));
    // The globe's yaw is a bearing, not a second way to spin it eastward.
    assert!(EMBEDDED_INDEX.contains("roll:cam.rot"));
    // A globe is turned, not slid. Longitude and latitude cannot express a
    // drag — near a pole the parallels are a few pixels long, so spending a
    // sideways drag on longitude spins the world about the point under the
    // pointer, and the pole is a wall latitude stops at. So the camera's own
    // basis is rotated bodily and read back into cam.x/cam.y/cam.rot, which
    // makes a pixel of drag the same arc anywhere on the globe and carries
    // the view straight over a pole and down the far side. Every way of
    // moving the map shares that one turn: pointer, touch and the arrows.
    assert!(EMBEDDED_INDEX.contains("function planetViewBasis(camera)"));
    assert!(EMBEDDED_INDEX.contains("function planetBasisCamera(basis)"));
    assert!(EMBEDDED_INDEX.contains("function planetTurnAxis(basis, dx, dy)"));
    assert!(EMBEDDED_INDEX.contains("function applyPlanetBasis(basis)"));
    assert!(EMBEDDED_INDEX.contains("function planetGroundDrag(dx, dy)"));
    assert!(EMBEDDED_INDEX.contains("applyPlanetBasis(planetTurn(dragState.basis, turnX, turnY))"));
    assert!(
        EMBEDDED_INDEX.contains("applyPlanetBasis(planetTurn(touchGesture.basis, turnX, turnY))")
    );
    assert!(EMBEDDED_INDEX.contains("spin:planetGlide(released.vpx, released.vpy)"));
    // Zooming shares that turn too, and it aims at a world rather than at a
    // pixel. Out in the system a body is a few pixels across — the Moon is
    // four on the whole-system shot — so an anchor held to the raw point of
    // space under the pointer demanded an aim nobody can manage and walked
    // off into empty sky when it was missed: measured at twelve pixels wide
    // of the Moon, sixteen wheel steps finished three thousand pixels away
    // with nothing at all on the stage. So every world claims a halo, the
    // strongest claim takes the pointer, and a pointer on nothing is
    // therefore taken by the roughly nearest world. What the pointer's aim
    // is *for* changes with how big that world is drawn: travel while it is
    // a marble, and once it is the place underfoot the world turns until the
    // ground that was under the pointer is back under it, which is the same
    // lean a flat map has always had and which the globe recovered three per
    // cent of before this. The ceiling comes from the world being flown to,
    // not from whichever marble happens to be nearest the frame's middle.
    assert!(EMBEDDED_INDEX
        .contains("function skyPointerWorld(sx, sy, radius = planetEarthRadius(), pan = SKY_PAN)"));
    assert!(EMBEDDED_INDEX.contains("function skyWorldGrab(drawn)"));
    assert!(EMBEDDED_INDEX
        .contains("function skyZoomAim(sx, sy, radius = planetEarthRadius(), pan = SKY_PAN)"));
    assert!(
        EMBEDDED_INDEX.contains("function skySurfacePoint(body, sx, sy, radius, pan = SKY_PAN)")
    );
    assert!(EMBEDDED_INDEX.contains("function skyLean(lean, ease)"));
    assert!(EMBEDDED_INDEX.contains(
        "applyPlanetBasis(planetSpin(basis, axis.map(value => value / length), -owed * ease));",
    ));
    assert!(EMBEDDED_INDEX.contains("if (!body || !lean.point || body.id !== \"earth\") return 0;"));
    assert!(EMBEDDED_INDEX
        .contains("function planetMaxScale(pan = SKY_PAN, body = skyNearestWorld(pan))"));
    assert!(EMBEDDED_INDEX.contains("const ceiling = planetMaxScale(basePan, subject);"));
    assert!(EMBEDDED_INDEX.contains("const aim = skyAnchor"));
    assert!(EMBEDDED_INDEX.contains("cameraZoom = {kind:\"planet\", scale, pan, lean};"));
    assert!(EMBEDDED_INDEX
        .contains("const leanLeft = cameraZoom.lean ? skyLean(cameraZoom.lean, ease) : 0;"));
    // The old raw-point anchor, and the early return that left a chart with
    // no lean at all, must both be gone: a chart has no system to travel
    // through, but it leans towards the pointer exactly as a flat map does.
    assert!(!EMBEDDED_INDEX.contains("const pointerX = skyAnchor?.x ??"));
    assert!(!EMBEDDED_INDEX.contains("const scale = planetScaleClampAt(base * f, {x:0, y:0});"));
    // A notch of zoom is a fraction of the ladder in front of it, not a
    // fixed ratio: with a fixed ratio the far stop is a hundred and sixty
    // wheel notches from the ground and the far half of the sky can be
    // built and never reached. Every zoom that arrives as a step of intent goes
    // through the gearing; a pinch is absolute and is geared at its own
    // site, against the spread the fingers started from.
    assert!(EMBEDDED_INDEX.contains("function skyZoomPace(scale = cam.scale, pan = SKY_PAN)"));
    assert!(EMBEDDED_INDEX.contains("function skyZoomStep(f)"));
    assert!(EMBEDDED_INDEX
        .contains("const pace = skyZoomLadder() / (SKY_ZOOM_SWEEPS * FLAT_ZOOM_LADDER);"));
    assert!(EMBEDDED_INDEX
        .contains("zoomAt(skyZoomStep(factor), ev.clientX - r.left, ev.clientY - r.top);"));
    assert!(EMBEDDED_INDEX.contains("zoomAt(skyZoomStep(1.35))"));
    assert!(EMBEDDED_INDEX.contains("zoomAt(skyZoomStep(1 / 1.35))"));
    assert!(EMBEDDED_INDEX
        .contains("const want = touchGesture.scale * Math.pow(spread, touchGesture.pace || 1);"));
    // And the divisor under it has to sit below every scale that can really
    // be standing there. At `1e-4` it sat above most of the sky, so past
    // Jupiter a pinch opening the fingers slammed the camera to the far
    // stop, the wrong way, in one move — everything out there was
    // unreachable by touch.
    assert!(EMBEDDED_INDEX
        .contains("zoomAt(want / Math.max(1e-30, base), mx, my, touchGesture.skyAnchor);"));
    assert!(!EMBEDDED_INDEX.contains("want / Math.max(1e-4, base)"));
    // A flat board never sees any of it, and a people who have not proved
    // their world round have no ladder to gear: `skyZoomStep` hands the
    // factor straight back, and the pace floors at one.
    assert!(EMBEDDED_INDEX.contains("  if (!planetMap()) return f;"));
    // The arrival, and the two halves of it that have to hold together. A
    // world's drawn size is a property of the zoom alone, so the camera has
    // to be *at* the body as well — otherwise a tile's zoom over the
    // Atlantic reads as an arrival at the Moon, which is nominally four
    // stages wide there. How slow an arrival is nobody chooses: the gearing
    // is handed back until one notch is the notch the flat board has.
    assert!(EMBEDDED_INDEX.contains("function skyArrival(body, radius, pan)"));
    assert!(
        EMBEDDED_INDEX.contains("  return size * Math.max(0, 1 - away / (span * .6 + drawn));",)
    );
    assert!(EMBEDDED_INDEX
        .contains("return pace / (1 + (pace - 1) * Math.max(0, Math.min(1, arrival)));"));
    // Home is one of the arrivals, so standing on the board the gearing is
    // fully off and a zoom over the map is the zoom it has always been.
    // Every notch this lengthens is a notch out in the dark.
    assert!(
        EMBEDDED_INDEX.contains("const SKY_ARRIVALS = [\"earth\", \"moon\", \"mars\", \"exo\"];")
    );
    // And the destination's own star with them, because out there the stop
    // belongs to the star: LHS 1140 is twelve times its own planet and sits
    // at the same catalogue point, so `planetMaxScale` answers with the
    // star's ceiling and the zoom ends while the planet is still a bead.
    // Keyed to the planet alone the arrival never got past 0.46.
    assert!(EMBEDDED_INDEX.contains("const star = skyTarget(st)?.star;"));
    assert!(EMBEDDED_INDEX.contains("<option value=\"planet\" selected>Planet</option>"));
    let map_menu = EMBEDDED_INDEX
        .split("id=\"maptype\"")
        .nth(1)
        .and_then(|tail| tail.split("</select>").next())
        .expect("browser map selector");
    for option in [
        "<option value=\"earth\">Earth</option>",
        "<option value=\"true_start_earth\">True Start Earth</option>",
        "<option value=\"fjords\">Fjords</option>",
    ] {
        assert!(map_menu.contains(option), "missing {option}");
    }
    let option_at = |value: &str| map_menu.find(value).expect("map option");
    assert!(
        option_at("value=\"earth\"")
            < option_at("value=\"true_start_earth\"")
            && option_at("value=\"true_start_earth\"") < option_at("value=\"continents\"")
            && option_at("value=\"small_continents\"") < option_at("value=\"fjords\""),
        "Earth, True Start Earth, Continents, Small Continents, and Fjords must keep their requested order"
    );
    // The world's shape and its poles are settings of their own, and the
    // renderer picks its projection from the shape the world reports
    // rather than from the world type it was filled with.
    assert!(EMBEDDED_INDEX.contains("id=\"mapshape\""));
    assert!(EMBEDDED_INDEX.contains("id=\"mappoles\""));
    assert!(EMBEDDED_INDEX.contains("return state.map.shape === \"planet\""));
    assert!(EMBEDDED_INDEX.contains("<option value=\"land_only\">Land Only</option>"));
    assert!(EMBEDDED_INDEX.contains("<option value=\"water_world\">Water World</option>"));
    assert!(EMBEDDED_INDEX.contains("RULES.map_topologies"));
    assert!(EMBEDDED_INDEX.contains("const chosen = select.value;"));
    assert!(EMBEDDED_INDEX
        .contains("const stock = id === \"mapshape\" ? stockSetup.shape : stockSetup.poles;"));
    assert!(EMBEDDED_INDEX.contains(
        "if ([...select.options].some(option => option.value === chosen)) select.value = chosen;"
    ));
    assert!(EMBEDDED_INDEX.contains("st.map.shape || \"planet\""));
    assert!(EMBEDDED_INDEX.contains("shape.disabled = false"));
    assert!(!EMBEDDED_INDEX.contains("if (earth) shape.value = \"planet\""));
    assert!(EMBEDDED_INDEX.contains("id=\"gamespeed\""));
    for victory in [
        "science",
        "culture",
        "religious",
        "diplomatic",
        "domination",
        "score",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("id=\"victory-{victory}\"")),
            "browser setup is missing the {victory} victory checkbox"
        );
    }
    assert!(EMBEDDED_INDEX.contains("victory_conditions: victoryConditions"));
    // The modes in the order they are offered: the AI-only simulation this
    // engine exists for, then the human seat, marked as work in progress and
    // the only mode that offers a leader and a difficulty. Multiplayer is not
    // listed at all for now.
    assert!(
        EMBEDDED_INDEX.contains("<option value=\"ai_sim\" selected>AI-only simulation</option>")
    );
    assert!(EMBEDDED_INDEX.contains("<option value=\"single\">AI Debugger - WIP</option>"));
    assert!(!EMBEDDED_INDEX.contains("Single player · later"));
    assert!(!EMBEDDED_INDEX.contains("Multiplayer · later"));
    let ai_sim_mode = EMBEDDED_INDEX
        .find("AI-only simulation")
        .expect("ai sim mode");
    let single_mode = EMBEDDED_INDEX
        .find("<option value=\"single\">AI Debugger - WIP</option>")
        .expect("single player mode");
    assert!(ai_sim_mode < single_mode);
    // A world already on screen sets the mode select, so the panel beside a
    // human game never offers to replace it with a simulation by default.
    assert!(EMBEDDED_INDEX.contains("select.value = SPEC ? \"ai_sim\" : \"single\""));
    assert!(EMBEDDED_INDEX.contains(
        "id=\"restart-sim\" title=\"Start a new game with the same settings, on a fresh map\"><span class=\"lbl\">Restart sim</span><span class=\"sub\">same settings</span>"
    ));
    assert!(!EMBEDDED_INDEX.contains("id=\"fresh-sim\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"default-settings\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"specstep\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"specdirector\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"speccinema\""));
    assert!(
        EMBEDDED_INDEX.contains("async function startNewSimulation(restartSource = \"manual\")")
    );
    assert!(
        EMBEDDED_INDEX.contains("const payload = {...newSimulationPayload(), paused: wasPaused}")
    );
    assert!(EMBEDDED_INDEX.contains("setPace({paused: wasPaused})"));
    assert!(EMBEDDED_INDEX.contains(
        "sessionStorage.setItem(\"civvis-restart-paused-v1\", handoff.paused ? \"1\" : \"0\")"
    ));
    assert!(EMBEDDED_INDEX.contains("<html>"));
    assert!(!EMBEDDED_INDEX.contains("<html class=\"world-loading\">"));
    assert!(EMBEDDED_INDEX.contains("<body aria-busy=\"false\">"));
    assert!(!EMBEDDED_INDEX.contains("Joining the world"));
    assert!(EMBEDDED_INDEX.contains("id=\"world-transition\""));
    assert!(EMBEDDED_INDEX.contains(
        "document.documentElement.classList.add(\"world-loading\", \"world-restarting\")"
    ));
    assert!(EMBEDDED_INDEX.contains("sessionStorage.setItem(\"civvis-world-transition-v1\""));
    // Losing the socket is what a process handoff *is*, so the veil does
    // not call the ordinary case a reconnection.
    assert!(EMBEDDED_INDEX.contains("const HANDOFF_QUIET_MS = 2500;"));
    assert!(EMBEDDED_INDEX
        .contains("setWorldTransitionStage(Date.now() - watchStartedAt < HANDOFF_QUIET_MS"));
    assert!(EMBEDDED_INDEX.contains("await settingsStageChain.catch(() => {})"));
    // A result timer belongs to one exact world. Background-tab timer
    // throttling can let it wake after the supervisor has already put a
    // successor on the same port, so both the firing edge and the server
    // request carry that original process/seed identity.
    assert!(EMBEDDED_INDEX.contains("let finaleCountdownWorld = null;"));
    assert!(EMBEDDED_INDEX.contains("if (finaleCountdownTimer === null) return;"));
    assert!(
        EMBEDDED_INDEX.contains("state.server_instance !== finaleCountdownWorld.serverInstance")
    );
    assert!(EMBEDDED_INDEX.contains("state.seed !== finaleCountdownWorld.seed"));
    assert!(EMBEDDED_INDEX.contains("startNewSimulation(\"finale_countdown\")"));
    assert!(EMBEDDED_INDEX.contains("const finishedInstance = handoff.finishedInstance;"));
    assert!(EMBEDDED_INDEX.contains("const finishedSeed = handoff.finishedSeed;"));
    assert!(EMBEDDED_INDEX.contains("replace_world: {"));
    assert!(EMBEDDED_INDEX.contains("restart_source: restartSource"));
    assert!(EMBEDDED_INDEX.contains("server_instance: finishedInstance, seed: finishedSeed"));
    assert!(EMBEDDED_INDEX.contains("specFetching || specPending || worldTransitionPending()"));
    assert!(EMBEDDED_INDEX.contains("specFetchAbort?.abort()"));
    assert!(EMBEDDED_INDEX.contains("worldTransitionHandoff.supervised"));
    assert!(
        EMBEDDED_INDEX.contains("String(st?.seed) === String(worldTransitionHandoff.targetSeed)")
    );
    assert!(EMBEDDED_INDEX.contains("finishWorldTransition(st);"));
    assert!(EMBEDDED_INDEX.contains("clearWorldTransition();"));
    assert!(EMBEDDED_INDEX.contains("fetchJSON(\"/next-game-settings\""));
    assert!(EMBEDDED_INDEX.contains("with selected settings"));
    assert!(EMBEDDED_INDEX.contains("fetchJSON(\"/supervisor-new\""));
    assert!(EMBEDDED_INDEX.contains(
        "function supervisedSuccessorChanged(successor, finishedInstance, finishedSeed)"
    ));
    assert!(EMBEDDED_INDEX.contains("waitForSupervisedSuccessor(finishedInstance, finishedSeed)"));
    assert!(EMBEDDED_INDEX.contains("waitForSupervisedSuccessor(st.server_instance, st.seed)"));
    assert!(EMBEDDED_INDEX.contains("fetchJSON(\"/runtime\", {cache: \"no-store\"}, 500)"));
    assert!(EMBEDDED_INDEX.contains("render(adoptTiles(first), true, true);"));
    assert!(EMBEDDED_INDEX.contains("st.seed !== state.seed"));
    assert!(!EMBEDDED_INDEX.contains("id=\"head-newgame\""));
    // The mode still decides whether anyone is watching or playing.
    assert!(EMBEDDED_INDEX.contains("spectate: humanPlayers === \"ai_sim\""));
    assert!(!EMBEDDED_INDEX.contains("id=\"specchk\""));
    assert!(!EMBEDDED_INDEX.contains("RULES.map_sizes.filter"));

    // The lobby's reading order is also its visible vertical path: which
    // game and who plays it, then size, geography, map, era, clock, and
    // finally victories. The rules, roster, teams, climate, wraparound
    // and seed stay in the advanced drawer; the era mods live in the mods
    // drawer.
    let order = [
        "gamemode",
        "humanplayers",
        "np",
        "mapshape",
        "maptype",
        "startera",
        "gamespeed",
    ]
    .map(|setting| {
        EMBEDDED_INDEX
            .find(&format!("id=\"{setting}\""))
            .unwrap_or_else(|| panic!("browser setup is missing the {setting} select"))
    });
    assert!(
        order.windows(2).all(|pair| pair[0] < pair[1]),
        "lobby order must read mode/players, size/shape, map/era, speed"
    );
    assert!(
        EMBEDDED_INDEX.find("id=\"gamespeed\"").unwrap()
            < EMBEDDED_INDEX.find("id=\"victory-options\"").unwrap()
    );
    assert!(
        EMBEDDED_INDEX.find("id=\"game-mod-settings\"").unwrap()
            < EMBEDDED_INDEX.find("id=\"futureera\"").unwrap()
    );
    // The advanced drawer starts with the ruleset, team split and leader
    // roster. The custom table sits under its selection mode, followed by
    // climate, the flat chart's wraparound and the seed. Human-only
    // leader/difficulty fields remain there too, so they do not interrupt
    // the primary simulation path.
    for advanced in [
        "class=\"small game-advanced-setting\" data-advanced-order=\"10\">Base game ruleset",
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"20\">Teams",
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"30\">Leader pool",
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"40\">Leader selection",
        "class=\"custom-leader-selection game-advanced-setting civ6-hidden\" data-advanced-order=\"45\"",
        "class=\"small game-advanced-setting civ6-hidden tactics-hidden\" data-advanced-order=\"50\">Thermal distribution",
        "class=\"overlay-options game-advanced-setting civ6-hidden tactics-hidden\" id=\"flat-map-wrap-settings\"",
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"60\">Map seed",
    ] {
        assert!(EMBEDDED_INDEX.contains(advanced), "missing advanced setting: {advanced}");
    }
    // The game mode is a lobby control now, not a drawer one — and
    // `tactics-only`, because the site offers the full game alone: the row
    // appears only once an arena is already on screen, as the way back.
    assert!(EMBEDDED_INDEX.contains("class=\"small civ6-hidden tactics-only\">Game mode"));
    for normal in [
        "class=\"small civ6-hidden tactics-hidden\">World shape",
        "class=\"small civ6-hidden tactics-hidden\">Start era",
        "class=\"small era-future-setting\">Future era",
        "class=\"victory-options civ6-hidden\" id=\"victory-options\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(normal),
            "missing normal setting: {normal}"
        );
    }
    // The endgame rules live *inside* the victory card, not beside it.
    // Both only mean something against the boxes ticked there, and the
    // short setup pass re-parents `#victory-options` alone (the
    // `basic.push` pinned below): a sibling block stays where the markup
    // put it and is stranded above the settings it qualifies. Walk the
    // div nesting, since document order alone does not say "within".
    let card = EMBEDDED_INDEX.find("id=\"victory-options\"").unwrap();
    let endgame_at = EMBEDDED_INDEX.find("id=\"victory-endgame\"").unwrap();
    let mut cursor = card;
    let mut depth = 1usize;
    let card_end = loop {
        let open = EMBEDDED_INDEX[cursor..].find("<div").map(|at| cursor + at);
        let close = EMBEDDED_INDEX[cursor..]
            .find("</div>")
            .map(|at| cursor + at)
            .expect("the victory-conditions card never closes");
        if open.is_some_and(|open| open < close) {
            depth += 1;
            cursor = open.unwrap() + "<div".len();
            continue;
        }
        depth -= 1;
        if depth == 0 {
            break close;
        }
        cursor = close + "</div>".len();
    };
    assert!(
        card < endgame_at && endgame_at < card_end,
        "the Mercy Rule and Require-N selects belong inside the victory-conditions card"
    );
    // The Mercy Rule starts at None — the engine-side default in
    // `stock_opening_params` and this markup must tell the same story —
    // and the Require-N cap tracks the enabled victory conditions live in
    // the client.
    for endgame in [
        "class=\"victory-endgame civ6-hidden\" id=\"victory-endgame\"",
        "<option value=\"\" selected>None</option>",
        "id=\"requiredvictories\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(endgame),
            "missing endgame setting: {endgame}"
        );
    }
    assert!(EMBEDDED_INDEX.contains("function syncRequiredVictoriesCap"));
    assert!(EMBEDDED_INDEX.contains("required_victory_types: requiredVictories,"));
    // The short setup pass is asked in the order its questions depend on
    // one another, and the two games ask their world questions in
    // different orders: Civ sizes, shapes and fills the world; Tactics
    // names the battle, then — for a custom one — the world type, the
    // map that type offers, and last the size, which depends on both.
    assert!(EMBEDDED_INDEX.contains("function setupControlOrder(tactics) {"));
    assert!(EMBEDDED_INDEX.contains(
        "? [\"tactics-scenario\", \"tactics-scenario-brief\", \"tacticsworldtype\", \"maptype\", \"np\", \"mapshape\"]"
    ));
    assert!(EMBEDDED_INDEX.contains(
        ": [\"np\", \"mapshape\", \"maptype\", \"tactics-scenario\", \"tactics-scenario-brief\", \"tacticsworldtype\"];"
    ));
    // Every card the short setup pass shows has to be named here. One
    // that is not stays where the markup put it while the named ones move
    // ahead of the advanced drawer, which strands it above the whole form
    // — the way the endgame rules were stranded until they were nested.
    assert!(EMBEDDED_INDEX.contains(
        "return [\"gamemode\", \"humanplayers\", \"civ6-status\", \"leader\", \"difficulty\", \"rivalstrategy\", ...world, \"startera\", \"gamespeed\",\n    \"victory-options\", \"tactics-options\", \"saves-group\"];"
    ));
    // Recomposed on every change of mode, from the same one function.
    assert!(EMBEDDED_INDEX.contains("placeSetupControls(tactics);"));
    // The arena card: it appears only in Tactics and carries everything
    // the mode is set up with — whether the field is fogged, its deadline,
    // the four economy grants, how many battles the match is, and whether
    // the two civilizations field their own units. The engine reads them
    // only on a battlefield, so they travel from every lobby
    // unconditionally. It is named for the mode rather than for the
    // grants, because the grants are no longer all of it.
    assert!(EMBEDDED_INDEX.contains(">Tactics settings</h2>"));
    assert!(EMBEDDED_INDEX.contains(".tactics-only { display: none; }"));
    assert!(EMBEDDED_INDEX.contains("body.playing-tactics .tactics-only { display: revert; }"));
    assert!(
        EMBEDDED_INDEX.contains("class=\"tactics-options tactics-only\" id=\"tactics-options\"")
    );
    for arena in [
        ("tacticsturnlimit", "tactics_turn_limit"),
        ("tacticscities", "tactics_cities"),
        ("tacticsproduction", "tactics_production"),
        ("tacticsgold", "tactics_gold"),
        ("tacticsturnspertech", "tactics_turns_per_tech"),
        ("tacticsbestof", "tactics_best_of"),
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("id=\"{}\"", arena.0)),
            "the arena card is missing the {} control",
            arena.0
        );
        assert!(
            EMBEDDED_INDEX.contains(&format!(
                "{}: Number(readSetting(\"{}\"))",
                arena.1, arena.0
            )),
            "the {} control must reach the server as {}",
            arena.0,
            arena.1
        );
    }
    // Unique units, the fog and the flag are the arena settings that are
    // a yes/no rather than a figure, so they travel as booleans rather
    // than through `Number`.
    assert!(EMBEDDED_INDEX.contains("id=\"tacticsuniqueunits\""));
    assert!(EMBEDDED_INDEX
        .contains("tactics_unique_units: readSetting(\"tacticsuniqueunits\") === \"1\","));
    assert!(EMBEDDED_INDEX.contains("id=\"tacticsfog\""));
    assert!(EMBEDDED_INDEX.contains("tactics_fog: readSetting(\"tacticsfog\") === \"1\","));
    assert!(EMBEDDED_INDEX.contains("id=\"tacticsflag\""));
    assert!(EMBEDDED_INDEX.contains("tactics_flag: readSetting(\"tacticsflag\") === \"1\","));
    // The era control travels as a string rather than a figure — `random`
    // (the stock choice), a rung's id, or `custom` — and Customize's own
    // configuration, the era pool, rides beside it as a list of ids. The
    // pool's checklist runs the whole built ladder, and its two unbuilt
    // rungs are shown as what is coming rather than hidden.
    assert!(EMBEDDED_INDEX.contains("id=\"tacticsera\""));
    assert!(EMBEDDED_INDEX.contains("tactics_era: readSetting(\"tacticsera\") || \"random\","));
    assert!(EMBEDDED_INDEX.contains("tactics_eras: tacticsEraPool(),"));
    assert!(EMBEDDED_INDEX.contains("id=\"tactics-era-pool\""));
    for era in [
        "ancient",
        "classical",
        "medieval",
        "renaissance",
        "industrial",
        "modern",
        "atomic",
        "information",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("id=\"erapool-{era}\"")),
            "the era pool is missing its {era} rung"
        );
    }
    assert!(EMBEDDED_INDEX.contains(
        "<option value=\"future_modified\" disabled>Modified Future Era · later</option>"
    ));
    assert!(EMBEDDED_INDEX.contains("<option value=\"moon\" disabled>Moon · later</option>"));
    // The post-match countdown is the between-game hold offered where a
    // Tactics match is set up. Option for option the Display Settings
    // control — the same contract the result screen's copy keeps — or
    // the three could disagree about what is on offer.
    let offered = |id: &str| -> Vec<String> {
        let start = EMBEDDED_INDEX
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("{id} is not in the page"));
        EMBEDDED_INDEX[start
            ..start
                + EMBEDDED_INDEX[start..]
                    .find("</select>")
                    .expect("an unclosed select")]
            .match_indices("<option value=\"")
            .map(|(at, tag)| {
                let value = &EMBEDDED_INDEX[start + at + tag.len()..];
                value[..value.find('"').expect("an unclosed option value")].to_string()
            })
            .collect()
    };
    assert_eq!(
        offered("tacticspostmatch"),
        offered("between-game-countdown"),
        "the Tactics post-match control must offer exactly the between-game choices"
    );
    // The viewer knows where the flag stands and what taking it is
    // called; a lobby that can ask for the objective must also show it.
    // The viewer knows where the flags stand and what taking one is
    // called. Both renderers carry a painter, because a flag battle can
    // be fought on the bounded field or on the small globe, and each
    // paints AFTER its fog pass — a flag is never hidden.
    assert!(EMBEDDED_INDEX.contains("state?.arena_flags"));
    assert!(EMBEDDED_INDEX.contains("function drawFlatArenaFlags("));
    assert!(EMBEDDED_INDEX.contains("function drawPlanetArenaFlags("));
    for (painter, fog) in [
        (
            "drawFlatArenaFlags();",
            "drawFlatVisibilityPerimeter(tiles, visible);",
        ),
        (
            "drawPlanetArenaFlags(cells, now, onSheet);",
            "drawPlanetVisibilityPerimeter(cells, visible);",
        ),
    ] {
        let call = EMBEDDED_INDEX
            .rfind(painter)
            .unwrap_or_else(|| panic!("{painter} is never called"));
        let veil = EMBEDDED_INDEX
            .rfind(fog)
            .unwrap_or_else(|| panic!("{fog} is never called"));
        assert!(
            call > veil,
            "{painter} must paint after {fog}, or the fog covers the objective"
        );
    }
    assert!(EMBEDDED_INDEX.contains("if (type === \"flag\") return \"Captured the Flag\";"));
    // Unfogged is the default: an arena has always shown both commanders
    // the whole field, and the option is the deliberate departure.
    assert!(EMBEDDED_INDEX.contains("<option value=\"0\" selected>Off · the whole field</option>"));
    for limit in TacticsRules::TURN_LIMITS {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{limit}\"")),
            "the turn-limit ladder is missing {limit}"
        );
    }
    assert!(EMBEDDED_INDEX.contains("<option value=\"250\" selected>250 turns</option>"));
    // Two standing armies and no reinforcements is the stock arena: the
    // lobby's Production and Gold menus open on zero, and both stay
    // menus — the grants are the player's to raise.
    assert!(EMBEDDED_INDEX.contains(
        "<select id=\"tacticsproduction\" style=\"margin-top:4px\">\n            <option value=\"0\" selected>"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "<select id=\"tacticsgold\" style=\"margin-top:4px\">\n            <option value=\"0\" selected>"
    ));
    for grant in ["tacticsproduction", "tacticsgold"] {
        let menu_at = EMBEDDED_INDEX.find(&format!("id=\"{grant}\"")).unwrap();
        let menu = &EMBEDDED_INDEX[menu_at..menu_at + 700];
        assert!(
            menu.contains("<option value=\"30\">") && menu.contains("<option value=\"120\">"),
            "{grant} must still offer reinforcements above zero"
        );
    }
    // Every offered match length is odd, so wins cannot split evenly.
    for length in ["1", "3", "5", "7", "11"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{length}\"")),
            "the match-length ladder is missing {length}"
        );
        assert_eq!(
            length.parse::<u32>().expect("a match length is a number") % 2,
            1,
            "an even match length can be split with nothing left to play"
        );
    }
    // Display Settings is a short reading path: observer controls first,
    // then the overlay menus — the panels a viewer reaches for most — then
    // map options, and finally performance.
    let display_sections = [
        "<div class=\"observer-settings\" id=\"observer-settings\">",
        "<details class=\"display-settings-group\" id=\"map-overlays-settings\"",
        "<details class=\"display-settings-group\" id=\"map-options-settings\"",
        "<details class=\"display-settings-group\" id=\"performance-options-settings\"",
    ];
    assert!(
        display_sections.windows(2).all(|pair| {
            EMBEDDED_INDEX.find(pair[0]).unwrap() < EMBEDDED_INDEX.find(pair[1]).unwrap()
        }),
        "Display Settings sections should read observer, overlays, map, performance"
    );
    // Performance options read outward from the controls the viewer can
    // change: the one-word quality-versus-speed preset, the resolution it
    // picks, the map that resolution has to cover, how fast this browser
    // draws it, and last the simulation behind it — turn cost, a whole
    // run's projected length, the run on screen, and the runs this page
    // has already watched end to end.
    let performance_markers = [
        "id=\"performancepreset\"",
        "id=\"renderresolution\"",
        "id=\"performance-canvas-value\"",
        "id=\"performance-workload-value\"",
        "id=\"performance-render-value\"",
        "id=\"performance-slow-value\"",
        "id=\"performance-simulation-value\"",
        "id=\"performance-fullsim-value\"",
        "id=\"performance-thissim-value\"",
        "id=\"performance-lastsim-value\"",
        "id=\"performance-simcount-value\"",
        "id=\"performance-recommendation\"",
    ];
    for performance_marker in performance_markers {
        assert!(
            EMBEDDED_INDEX.contains(performance_marker),
            "performance display is missing: {performance_marker}"
        );
    }
    assert!(
        performance_markers.windows(2).all(|pair| {
            EMBEDDED_INDEX.find(pair[0]).unwrap() < EMBEDDED_INDEX.find(pair[1]).unwrap()
        }),
        "performance options should read preset, resolution, canvas, workload, render, \
             slow frames, then the simulation rows"
    );
    // The preset is one word for the quality-versus-speed trade; the
    // resolution names the broadcast tiers as picture heights, and the
    // display's native grid is always the ceiling — never a multiplier
    // table the viewer has to translate. A hand-picked resolution that
    // matches no preset reads back as Custom instead of impersonating one.
    for preset in ["quality", "balanced", "fast", "custom"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{preset}\"")),
            "performance preset should offer {preset}"
        );
    }
    for tier in ["native", "4320", "2160", "1440", "1080", "720", "480"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{tier}\"")),
            "render resolution should offer {tier}"
        );
    }
    for resolution_contract in [
        "const RENDER_RESOLUTION_LINES = {",
        "const PERFORMANCE_PRESET_RESOLUTION = {",
        "const RENDER_RESOLUTION_LEGACY = { balanced: \"1440\", performance: \"720\" };",
        "return Math.min(displayDpr, lines / Math.max(1, viewHeight));",
        "function performancePresetFor(resolution) {",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(resolution_contract),
            "render resolution contract is missing: {resolution_contract}"
        );
    }
    // The simulation rows are the reason the panel can answer "how long does
    // a whole game take" at all, and every build must be able to fill them:
    // the published browser build reports no turn cost of its own, so the
    // viewer measures the turn interval it was served instead. That
    // substitute is only honest while the game plays itself — between a
    // human's turns the same interval is how long that person thought — so
    // both the fallback and the ledger are gated on spectating.
    for simulation_contract in [
        "function simulationTurnMs() {",
        "if (viewerPerformance.simulation.wall !== null) return viewerPerformance.simulation.wall;",
        "return viewerPerformance.spectator ? simulationLedger.observedTurnMs : null;",
        "const SIMULATION_FALLBACK_TURN_LIMIT = 250;",
        "function trackSimulationRun(st, now) {",
        "if (st?.spectate !== true) return;",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(simulation_contract),
            "simulation statistics contract is missing: {simulation_contract}"
        );
    }
    // Resource names are the default detailed-map treatment, but the
    // existing compact symbol stays an explicit, persisted choice and the
    // only treatment at survey scale.
    for resource_display in [
        "id=\"resourcedisplay\" aria-label=\"Resource display\"",
        "<option value=\"symbol_word\" selected>Symbol &amp; word</option>",
        "<option value=\"symbol\">Symbol</option>",
        ".resource-display-setting { grid-template-columns: minmax(0, 1fr); gap: 4px; }",
        ".resource-display-setting > select { width: 100%; }",
        ".display-settings-group-body > .speed-row { margin-top: 2px; }",
        "const RESOURCE_DISPLAY_STORAGE_KEY = \"civvis-resource-display\";",
        "let RESOURCE_DISPLAY = localStorage.getItem(RESOURCE_DISPLAY_STORAGE_KEY) === \"symbol\"",
        "function setResourceDisplay(mode) {",
        "resourceDisplay.onchange = () => setResourceDisplay(resourceDisplay.value);",
        "function drawResourceWordBadge(t, x, y, rim = resourceBadgeRim(t)) {",
        "drawResourcePictogram(t.resource, rx, iconY - .1, RES_WORD_ICON_SIZE);",
        "cx.strokeText(label, rx, textY, RES_WORD_MAX_WIDTH);",
        "if (!resourceIsImproved(t)) return \"#fffdf3\";",
        "? jerseyLanes(owner)[1] : rim;",
        "function drawResourcePillageStrike(x, y, halfWidth, ink) {",
        "if (RESOURCE_DISPLAY === \"symbol_word\" && cam.scale >= RES_WORD_LABEL_SCALE) {",
        "drawResourceSymbolBadge(t, x, y, rim);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(resource_display),
            "resource display contract is missing: {resource_display}"
        );
    }
    assert!(EMBEDDED_INDEX.contains(
        "let SHOW_ROCKET_ANIMATIONS = localStorage.getItem(\"civvis-show-rocket-animations\") !== \"0\";"
    ));
    // The map's painter order is part of its interaction contract: roads
    // are ground infrastructure, resource marks sit below command tokens,
    // and the optional yield overlay is the reader's top-most map layer.
    // Keep both projections in lockstep so switching to the globe does not
    // invert the information hierarchy.
    let flat_map = EMBEDDED_INDEX.find("function drawScene() {").unwrap();
    let flat = &EMBEDDED_INDEX[flat_map..];
    let flat_roads = flat.find("drawFlatStrategicRoads(tiles);").unwrap();
    let flat_borders = flat.find("// --- territory borders:").unwrap();
    let flat_resources = flat
        .find("if (resourceMarkerVisible(t)) drawResourceBadge(t, x, y);")
        .unwrap();
    let flat_units = flat.find("// --- units").unwrap();
    let flat_yields = flat
        .find("drawFlatTileYieldOverlay(tiles, workedSet, visSet);")
        .unwrap();
    assert!(
        flat_roads < flat_borders
            && flat_borders < flat_resources
            && flat_resources < flat_units
            && flat_units < flat_yields,
        "flat-map painter order must be roads, borders/resources, units, then yields"
    );
    let globe_map = EMBEDDED_INDEX.find("function drawPlanetMap() {").unwrap();
    let globe = &EMBEDDED_INDEX[globe_map..];
    let globe_roads = globe
        .find("drawPlanetStrategicRoads(cells, turnVisible, spectator);")
        .unwrap();
    let globe_borders = globe
        .find("if (radius >= SKY_MARKERS) drawPlanetFrontiers(cells);")
        .unwrap();
    let globe_terrain = globe
        .find("drawPlanetStrategicTerrain(cells, turnVisible, spectator);")
        .unwrap();
    let globe_units = globe.find("const visibleUnits").unwrap();
    let globe_yields = globe
        .find("drawPlanetTileYieldOverlay(cells, turnVisible, spectator);")
        .unwrap();
    assert!(
        globe_roads < globe_borders
            && globe_borders < globe_terrain
            && globe_terrain < globe_units
            && globe_units < globe_yields,
        "globe painter order must match the flat map's road/resource/unit/yield hierarchy"
    );
    assert!(EMBEDDED_INDEX.contains("const LUMBER_MILL_ICON_SCALE = 1.3;"));
    for satellite_animation in [
        "function drawSkySatellites(crew, camera, radius, centerX, centerY, alpha, now) {\n  if (!SHOW_ROCKET_ANIMATIONS) return;",
        "function drawFlatSatellites(now) {\n  if (!SHOW_ROCKET_ANIMATIONS) return;",
        "return (SHOW_ROCKET_ANIMATIONS && crews.satellite.length > 0) || crews.expedition.length > 0;",
        "return SHOW_ROCKET_ANIMATIONS && (activeSkyLaunches().length > 0 ||",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(satellite_animation),
            "rocket animation setting must also govern satellites: {satellite_animation}"
        );
    }
    // Teams are a division of the table, so they sit beside the setting
    // that says who is at it. A world opens free-for-all, and the splits a
    // size can seat are named in the option rather than left to be found
    // by trying one.
    assert!(EMBEDDED_INDEX.contains("Teams<select id=\"teams\""));
    assert!(EMBEDDED_INDEX.contains("<option value=\"ffa\" selected>Free-for-all</option>"));
    assert!(EMBEDDED_INDEX
        .contains("function teamRules() { return [\"2\", \"3\", \"4\", \"pairs\"]; }"));
    assert!(EMBEDDED_INDEX.contains("option.disabled = !split;"));
    // The world size decides which splits exist, so it re-fits them before
    // the panel's own delegated listener stages what is now selected. In
    // Tactics the same pick is first remembered for the map it was made
    // on, so moving between maps and back returns to it.
    assert!(EMBEDDED_INDEX.contains(
        "  if (tacticsMode()) tacticsSizeChoices[tacticsMapScript()] = readSetting(\"np\");\n  syncTeams();\n  syncCustomLeaderSelection();\n});"
    ));
    // The server is handed the seat-by-seat assignment, never the rule
    // that produced it; a world on screen is read back the other way.
    assert!(EMBEDDED_INDEX.contains("teamAssignment(np, readSetting(\"teams\"))"));
    assert!(EMBEDDED_INDEX.contains("leader_selection: leaderSelection"));
    assert!(EMBEDDED_INDEX.contains("id=\"custom-leader-selection\""));
    assert!(EMBEDDED_INDEX.contains("data-custom-team"));
    assert!(EMBEDDED_INDEX.contains("data-custom-civ"));
    assert!(EMBEDDED_INDEX.contains("id=\"game-mod-settings\""));
    assert!(EMBEDDED_INDEX.contains("id=\"game-mod-summary\""));
    assert!(EMBEDDED_INDEX.contains("teamRuleFromArray(st.teams)"));
    assert!(EMBEDDED_INDEX.contains("teamRuleFromArray(settings.teams)"));
    // Heat is a setting about climate, not about whether two ice caps
    // exist, so it is named for what it decides.
    assert!(EMBEDDED_INDEX.contains("Thermal distribution<select id=\"mappoles\""));
    assert!(!EMBEDDED_INDEX.contains("Poles<select id=\"mappoles\""));
    // And it offers two worlds, not three: heat either follows latitude or
    // it doesn't. The world with no cold end at all is retired, so it is
    // gone from the markup as well as from `MAP_POLES` — the select is
    // rebuilt from that list on load, and the two have to say the same
    // thing or the lobby offers a world the engine will not build.
    let thermal_setting = EMBEDDED_INDEX.find("id=\"mappoles\"").unwrap();
    let thermal_options = {
        let tail = &EMBEDDED_INDEX[thermal_setting..];
        &tail[..tail.find("</select>").expect("unterminated thermal select")]
    };
    assert_eq!(
        thermal_options.matches("<option").count(),
        2,
        "thermal distribution offers exactly two worlds"
    );
    assert!(!thermal_options.contains("no_poles"));
    assert_eq!(MAP_POLES.len(), 2);
    for spec in MAP_POLES {
        assert!(
            thermal_options.contains(&format!("value=\"{}\"", spec.id)),
            "the lobby is missing {}",
            spec.id
        );
        // The label as well as the id, so a world cannot be offered under
        // the wrong name. Which of the two carries `selected` is the stock
        // world's business and belongs to
        // `the_lobby_markup_agrees_with_the_stock_opening_setup`; matching
        // a whole option element here instead would fail this test every
        // time that default moved, which is exactly what it did.
        assert!(
            thermal_options.contains(&format!(">{}</option>", spec.name)),
            "the lobby does not name {} as {:?}",
            spec.id,
            spec.name
        );
    }

    let title = EMBEDDED_INDEX
        .find("<div class=\"side-head\">")
        .expect("sidebar title");
    let sidebar = EMBEDDED_INDEX
        .find("<div class=\"side-scroll\">")
        .expect("scrolling sidebar");
    let game_settings = EMBEDDED_INDEX
        .find("<details class=\"sidebar-section\" id=\"setupsec\"")
        .expect("game settings panel");
    let simulation_controls = EMBEDDED_INDEX
        .find("<div class=\"side-actions\" aria-label=\"Simulation controls\">")
        .expect("simulation controls");
    let interface_settings = EMBEDDED_INDEX
        .find("<details class=\"sidebar-section\" data-section=\"display-settings\"")
        .expect("display settings panel");
    let event_log = EMBEDDED_INDEX
        .find("<span>Game event log</span>")
        .expect("game event log");
    let war_log = EMBEDDED_INDEX
        .find("<span>War log</span>")
        .expect("war log");
    let strategy = EMBEDDED_INDEX
        .find("<span id=\"strategytitle\">AI strategy</span>")
        .expect("AI strategy section");
    let government = EMBEDDED_INDEX
        .find("data-section=\"government\"")
        .expect("government section");
    let keyboard_shortcuts = EMBEDDED_INDEX
        .find("<span>Keyboard shortcuts</span>")
        .expect("keyboard shortcuts");
    let map_lenses = EMBEDDED_INDEX
        .find("<details class=\"sidebar-section\" id=\"maplensessec\"")
        .expect("map lens menu page");
    let visible_tile_search = EMBEDDED_INDEX
        .find("<div id=\"map-search\"")
        .expect("visible tile search");
    // The controls come first, then the game setup. Display Settings stands
    // just above Map lenses (operator, 2026-12-03: "move display settings
    // down above map lenses"), the two map-facing sections together.
    assert!(title < sidebar && sidebar < simulation_controls);
    assert!(simulation_controls < game_settings);
    assert!(game_settings < strategy);
    // The column runs deepest-cause first — a civilization's active plan
    // and its decision factors, then wars, then the world's record of what
    // happened — so reading the column downward keeps each answer beside
    // the reasons that formed it.
    assert!(
        strategy < war_log
            && war_log < event_log
            && event_log < government
            && government < interface_settings
            && interface_settings < map_lenses
            && map_lenses < keyboard_shortcuts
            && keyboard_shortcuts < visible_tile_search,
        "left panel should show controls, game setup, the AI strategy dossier, world logs, \
             government, display settings, map lenses, keyboard shortcuts and then map search"
    );
    assert!(EMBEDDED_INDEX.contains("<span>Display Settings</span>"));
    assert!(!EMBEDDED_INDEX.contains("<span>Interface Settings</span>"));
    assert!(EMBEDDED_INDEX.contains(
        "order: -1; width: clamp(220px, 18vw, 332px); min-width: clamp(220px, 18vw, 332px);"
    ));
    // The standings' corner ✕ folds them in place (data-hud-fold) rather
    // than dismissing the whole masthead; the turn box stays, and the
    // Display Settings switch still removes the widget entirely.
    for overlay in ["victory", "minimap", "controls", "lenses"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("data-overlay-close=\"{overlay}\"")),
            "map overlay {overlay} should have a close control"
        );
    }
    // The chevrons are built by hudFoldButton, so the section names show
    // up in source as its arguments; the standings ✕ and the two restore
    // strips carry the attribute literally.
    for fold in [
        "data-hud-fold=\"standings\"",
        "data-hud-fold=\"turnplate\"",
        "hudFoldButton(\"simstats\", \"CIVVIS Arena Stats\")",
        "hudFoldButton(\"victory\", \"victory tracker\")",
        "hudFoldButton(\"turnplate\", \"turn box\", \"turn-plate-fold\")",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(fold),
            "HUD fold control is missing: {fold}"
        );
    }
    assert!(
        EMBEDDED_INDEX.contains(
            r#"body.sidebar-hidden .overlay-close[data-overlay-close="controls"] { display: none; }"#
        ),
        "map controls should not offer dismissal while their restore switch is hidden"
    );
    // Arena Stats starts over from its own panel — the control says
    // "Reset" — and records winners by civilization, strategy, and
    // victory type. A world seen running clears the stored repeat guard,
    // so a restarted arena that ends the same way on the same seed still
    // counts as the new game it is. The guard's one job remains the page
    // reopened over a finished world, which never renders a live frame.
    assert!(
        EMBEDDED_INDEX.contains("data-sim-stats-clear "),
        "the simulation stats panel offers its reset control"
    );
    assert!(
        EMBEDDED_INDEX.contains(">Reset</button>"),
        "the record's own control says Reset"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            "if (simulationStats.last) { delete simulationStats.last; saveSimulationStats(); }"
        ),
        "a live frame frees the repeat guard for the next result"
    );
    for arena_stats_contract in [
        // The panel is titled for the product. The day the record began is
        // stamped with the first game it counts and is the summary's tooltip;
        // the line itself gives only the games (operator, 2026-12-06: "drop
        // Dec 6 starts from the arena stats. lets just reclaim the space").
        "<span>CIVVIS Arena&nbsp;Stats</span>",
        "if (!bucket.games) bucket.since = Date.now();",
        "? `<span>${games} game${games === 1 ? \"\" : \"s\"}, avg ${Math.round(bucket.turns / games)} turns</span>`",
        "${start ? ` title=\"This record began ${start.full}\"` : \"\"}",
        // Reset floats beside the summary's first line, and the games, one
        // part, never break inside.
        ".sim-stats-summary-row .sim-stats-clear { float: right; margin-left: 6px; }",
        ".sim-stats-summary > span { white-space: nowrap; }",
        // And the title stands on two lines there, fitted by its real run.
        "@container sim-stats-bar (max-width: 157px) {",
        "{selector:\"#sim-stats-title > span\", min:8.5, max:12, parentWidth:true, exact:true},",
        // The tracker stands on top, under the panel's close control, and
        // the stats take the bottom third.
        "#victoryhud > .victory-region .hud-region-bar { margin-right: 27px; }",
        "grid-template-rows: minmax(0, 2fr) var(--sim-stats-height, minmax(0, 1fr));",
        "#victoryhud > .sim-stats-region .hud-region-bar > .hud-section-heading { width: auto; }",
        "victories: {label: \"Victory types\", title: \"Wins by victory type\"},",
        "bucket.victories ??= {};",
        "function bumpSimulationVictory(table, victory) {",
        "bumpSimulationVictory(bucket.victories, victoryVerdict(st.victory_type, st.victory_label));",
        "viewButton(\"victories\") + viewButton(\"strategies\") + viewButton(\"civs\")",
        // Best record first: win rate, then the most wins at that rate.
        ".sort(compareSimulationRecords)",
        "return b.w * aGames - a.w * bGames\n    || b.w - a.w\n",
        // A running simulation must not send the ledger back to its top, nor
        // take the tracker's scroll box out from under the wheel.
        "patchHudMarkup(victoryHud, overview);",
        "const HUD_PATCH_KEEPS = new Set([\"hidden\", \"style\", \"data-fit-clipped\"]);",
        "#victoryhud .hud-rail { overflow-x: hidden; overflow-y: auto; overflow-anchor: none; }",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(arena_stats_contract),
            "Arena Stats contract is missing: {arena_stats_contract}"
        );
    }
    assert!(
        !EMBEDDED_INDEX.contains("${start.short} start,"),
        "the day the Arena Stats record began is its tooltip, not part of its line"
    );
    let arena_stats_summary = EMBEDDED_INDEX
        .find("`<div class=\"sim-stats-summary-row\">` +")
        .expect("Arena Stats summary row");
    let arena_stats_views = EMBEDDED_INDEX
        .find("<div class=\"sim-stats-controls\" role=\"group\" aria-label=\"CIVVIS Arena Stats record view\">")
        .expect("Arena Stats view controls");
    assert!(
        arena_stats_summary < arena_stats_views,
        "Arena Stats should put its summary and Reset control above the view controls"
    );
    // The empire columns exist where there is an empire: on a battlefield
    // they leave the standings and the Display Settings roster the same
    // way the nuclear stockpile does before the bomb.
    assert!(
        EMBEDDED_INDEX.contains("function worldStandingsInPlay()"),
        "the arena-free columns declare their existence test"
    );
    assert!(
        EMBEDDED_INDEX.contains("[\"suzerain\", \"Suzerainty\", worldStandingsInPlay]"),
        "the empire columns carry the arena existence test"
    );
    // The arena's fog is a live rule offered on the turn box, pushed over
    // the same live-settings endpoint as the watch pace.
    assert!(
        EMBEDDED_INDEX.contains("<select data-hud-fog "),
        "the turn box offers the in-game fog rule"
    );
    assert!(
        EMBEDDED_INDEX.contains("setPace({tactics_fog: on});"),
        "the fog flip rides the live-settings endpoint"
    );
    // Every editable settings group uses one compact full-width column;
    // labels and controls may share a row, but separate choices never do.
    for single_column_settings_grid in [
        "#newgame-options { display: grid; grid-template-columns: minmax(0, 1fr);",
        ".victory-option-grid { display: grid; grid-template-columns: minmax(0, 1fr);",
        ".victory-endgame {\n    display: grid; grid-template-columns: minmax(0, 1fr);",
        ".tactics-options {\n    grid-template-columns: minmax(0, 1fr);",
        ".era-mods-body {\n    display: grid; grid-template-columns: minmax(0, 1fr);",
        ".display-settings-group-body {\n    display: grid; grid-template-columns: minmax(0, 1fr);",
        ".advanced-settings-body {\n    display: grid; grid-template-columns: minmax(0, 1fr);",
        ".mod-option-grid { display: grid; grid-template-columns: minmax(0, 1fr);",
        ".overlay-option-grid { display: grid; grid-template-columns: minmax(0, 1fr);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(single_column_settings_grid),
            "settings layout should stay single-column: {single_column_settings_grid}"
        );
    }
    // Each overlay owns a menu with its visibility switch in the header,
    // and the order the menus are written in follows the map: the rail
    // read top to bottom — standings, victory tracker, world minimap —
    // and then the map controls and lenses docked together in the
    // opposite corner.
    let switches = EMBEDDED_INDEX
        .split_once(
            "<div class=\"overlay-options overlay-menus\" role=\"group\" aria-labelledby=\"overlay-options-title\">",
        )
        .expect("map overlay switches")
        .1
        .split_once("id=\"reset-overlay-layout\"")
        .expect("end of map overlay switches")
        .0;
    let corners: Vec<&str> = switches
        .match_indices("data-overlay=\"")
        .map(|(at, marker)| {
            let rest = &switches[at + marker.len()..];
            &rest[..rest.find('"').expect("overlay name is quoted")]
        })
        .collect();
    assert_eq!(
        corners,
        ["players", "victory", "minimap", "controls", "lenses"],
        "the switches read down the rail, then the map dock in the far corner"
    );
    assert!(EMBEDDED_INDEX.contains("id=\"map-lens-exit\""));
    assert!(EMBEDDED_INDEX.contains("body.overlay-lenses-hidden #maplensessec"));
    // Lenses are an ordinary deck page, closed by default. The same
    // toolbar and its dismiss control still live inside that page.
    let lens_section = &EMBEDDED_INDEX[map_lenses..keyboard_shortcuts];
    let lens_opening = lens_section
        .split_once('>')
        .expect("map lens section opening tag")
        .0;
    let lenses = lens_section
        .find("<div id=\"map-lenses\"")
        .expect("map lens menu");
    let strip = lens_section
        .find("<div id=\"map-lens-strip\"")
        .expect("lens grid");
    let close = lens_section
        .find("data-overlay-close=\"lenses\"")
        .expect("lens dismiss control");
    assert!(
        lenses < strip && close < strip,
        "the collapsible menu header holds its dismiss control and the lens grid follows it"
    );
    assert!(lens_section.contains("<span>Map lenses</span>"));
    assert!(lens_section.contains("data-section=\"map-lenses\" name=\"deck-section\""));
    assert!(
        !lens_opening.contains(" open"),
        "a fresh profile should start with the map lens section collapsed"
    );
    assert!(EMBEDDED_INDEX.contains(
        "#map-lens-strip {\n    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));"
    ));
    assert!(EMBEDDED_INDEX
        .contains("document.getElementById(\"map-lens-exit\").onclick = () => setMapLens(null);"));
    assert!(EMBEDDED_INDEX.contains("close.closest(\"#maplensessec\")"));
    // One instrument, one name. The switch, the title bar it is dragged by
    // and the label that follows it across the map all say "World minimap",
    // so nothing in the interface reads as a second, separate world map —
    // the world map is the thing filling the screen behind all of them.
    for name in [
        "<span>World minimap</span>",
        "class=\"overlay-menu-title\">World minimap<small>",
        "minimap:\"World minimap\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(name),
            "the corner map should be named the same everywhere: {name}"
        );
    }
    assert!(
        !EMBEDDED_INDEX.contains("World map"),
        "\"World map\" names the map itself, not the corner instrument showing it"
    );
    // Any row in the standings can be locked so it stays in view while the
    // rest of the table scrolls past it. The choice belongs to the viewer,
    // and it names a *seat* — the civilization plus which of that
    // civilization's seats it is — because an exhibition table routinely
    // seats two Romes, and a name alone locked and unlocked both at once.
    // The name is still the durable half, so a lock carries into the next
    // game after every id has been reassigned.
    assert!(EMBEDDED_INDEX.contains("civvis-hud-locked-seats-v1"));
    assert!(EMBEDDED_INDEX.contains("function toggleSeatLock(id)"));
    assert!(EMBEDDED_INDEX.contains("function seatKeysById(majors)"));
    assert!(EMBEDDED_INDEX.contains("function lockedSeats()"));
    assert!(EMBEDDED_INDEX.contains("function syncPlayerLockPins()"));
    assert!(EMBEDDED_INDEX.contains("data-hud-action=\"lock\""));
    assert!(
        EMBEDDED_INDEX.contains("if (target.dataset.hudAction === \"lock\") toggleSeatLock(id);")
    );
    // A locked row wears a padlock in the leading lock column; an unlocked
    // one stays a quiet dot so twelve controls never compete with the
    // numbers beside them.
    assert!(
        EMBEDDED_INDEX.contains("${locked ? \"🔒\" : \"○\"}"),
        "the lock cell says locked with a padlock, not a filled dot"
    );
    // Nothing but the viewer's own clicking may write the lock set. A
    // default synthesized from whichever civilization was being watched
    // moved the mark from row to row on its own, and the first real click
    // then persisted it as a lock the viewer had never made.
    assert!(
        !EMBEDDED_INDEX.contains("function viewerCivName()"),
        "a lock is the viewer's stored choice, never derived from the watched civilization"
    );
    assert!(EMBEDDED_INDEX.contains("function seedOwnSeatLock(seats)"));
    // A live verification game's own seat is always locked (operator
    // 2026-10-31: "make sure during verification games the active player
    // stays locked on the player hud"). It comes from the mirror's fixed
    // seat at draw time, is never written to the viewer's stored set, cannot
    // be clicked off, and is the first row held when fewer fit.
    assert!(EMBEDDED_INDEX.contains("function liveSeatLockKey(seats)"));
    assert!(EMBEDDED_INDEX.contains("if (key === liveSeatLockKey(seats)) return;"));
    assert!(EMBEDDED_INDEX.contains("JSON.stringify([...chosenSeatLocks()])"));
    assert!(EMBEDDED_INDEX.contains("const next = new Set(chosenSeatLocks());"));
    assert!(EMBEDDED_INDEX.contains("const held = new Set([...live, ...locked].slice(0, holds));"));
    // A locked row holds at whichever edge it was about to leave, so it
    // needs both offsets, staggered by one row per row held above it.
    assert!(EMBEDDED_INDEX.contains("top: calc(var(--pin-head, 0) * var(--hud-row-pitch));"));
    assert!(EMBEDDED_INDEX.contains("bottom: calc(var(--pin-tail, 0) * var(--hud-row-pitch));"));
    // The standings grow a row a civilization up to six (operator
    // 2026-12-13: "show up to 6 players visibly by default in 6p games. with
    // 7 or more players, lets size the player hud to just show the active
    // top 6"; four rows before that, from 2026-12-06), with a two-seat
    // floor that keeps the turn counter visible before a world arrives. The
    // default height ends under the last row it shows, with no room kept
    // past it, but a dragged height answers to nothing except the map area
    // itself: the old two-fifths ratio and roster-content ceilings are
    // deliberately absent from the players widget.
    assert!(EMBEDDED_INDEX.contains("const PLAYER_HUD_DEFAULT_ROWS = 6;"));
    assert!(EMBEDDED_INDEX.contains(
        "return playerHudContentHeight(Math.min(seats, PLAYER_HUD_DEFAULT_ROWS, Math.max(0, room)));"
    ));
    // What the masthead spends besides its rows is read off the drawn table,
    // so the last row ends at the masthead's edge at every type size, and the
    // horizontal scrollbar, while there is one, gets its room.
    assert!(EMBEDDED_INDEX.contains("let playerHudChrome = PLAYER_HUD_CHROME_HEIGHT;"));
    assert!(EMBEDDED_INDEX.contains("function measurePlayerHudChrome(hud) {"));
    assert!(EMBEDDED_INDEX.contains("const chrome = measurePlayerHudChrome(hud);"));
    assert!(
        EMBEDDED_INDEX.contains("if (plateNeed !== turnPlateNeed || chrome !== playerHudChrome) {")
    );
    assert!(EMBEDDED_INDEX
        .contains("height: min(var(--player-hud-height, 106px), var(--player-hud-max-height));"));
    assert!(EMBEDDED_INDEX.contains("--player-hud-max-height: calc(100% - 8px);"));
    assert!(EMBEDDED_INDEX
        .contains("const maxPlayerHeight = Math.round(Math.max(104, height - edge * 2));"));
    assert!(EMBEDDED_INDEX.contains("const PLAYER_HUD_MIN_ROWS = 2;"));
    assert!(EMBEDDED_INDEX
        .contains("const PLAYER_HUD_ROW_PITCH = PLAYER_HUD_ROW_HEIGHT + PLAYER_HUD_ROW_GAP;"));
    assert!(EMBEDDED_INDEX.contains("function playerHudRowPitch()"));
    // A watched world's floor keeps one more row for the live stopwatch
    // (85284faba).
    assert!(EMBEDDED_INDEX
        .contains("const floor = PLAYER_HUD_MIN_HEIGHT + (SPEC ? playerHudRowPitch() : 0);"));
    assert!(EMBEDDED_INDEX
        .contains("return Math.max(floor, playerHudChrome + rows * playerHudRowPitch());"));
    assert!(EMBEDDED_INDEX.contains(
        "minHeight:PLAYER_HUD_MIN_HEIGHT,\n            avoidsSidebar:true, fullWidth:true}"
    ));
    // The masthead spans the window whatever width a drag or a saved layout
    // carried (operator 2026-10-15: "full width of the window. not ~1\" from
    // the edge"); only its top and bottom edges are handles.
    assert!(EMBEDDED_INDEX.contains("if (config.fullWidth) width = maxWidth;"));
    assert!(EMBEDDED_INDEX.contains("hudResizeHandles(\"player standings\", [\"n\", \"s\"])"));
    assert!(
        !EMBEDDED_INDEX.contains("maxHeightRatio"),
        "the masthead height cap is retired"
    );
    assert!(
        !EMBEDDED_INDEX.contains("--player-hud-content-height"),
        "the roster ceiling is retired"
    );
    assert!(EMBEDDED_INDEX.contains("Math.min(playerHudContentHeight(rows),"));
    assert!(EMBEDDED_INDEX
        .contains("if (state && hudLayoutGesture?.name !== \"players\") drawPlayerHud();"));
    assert!(EMBEDDED_INDEX.contains(
        "const playerScroll = hud.querySelector(\".diplomacy-ribbon\")?.scrollTop || 0;"
    ));
    assert!(EMBEDDED_INDEX.contains("playerRibbon.scrollTop = playerScroll;"));
    // Live spectator frames must not return the table to its first column
    // while somebody is reading farther across it.
    assert!(EMBEDDED_INDEX.contains(
        "const playerScrollLeft = hud.querySelector(\".player-standings\")?.scrollLeft || 0;"
    ));
    assert!(EMBEDDED_INDEX.contains("playerStandings.scrollLeft = playerScrollLeft;"));
    // The horizontal bar is large enough to acquire with a mouse, while a
    // vertical wheel and the focused arrow keys can move the same scroller
    // without touching that bar. A shortened roster retains its vertical
    // wheel because the conversion yields to a vertically overflowing row
    // ribbon unless Shift explicitly requests horizontal movement.
    assert!(EMBEDDED_INDEX
        .contains("#playerhud > .player-standings::-webkit-scrollbar { height: 9px; }"));
    assert!(EMBEDDED_INDEX.contains("hudRibbon.addEventListener(\"wheel\", event => {"));
    assert!(EMBEDDED_INDEX
        .contains("!event.shiftKey && ribbon && ribbon.scrollHeight > ribbon.clientHeight"));
    assert!(EMBEDDED_INDEX.contains("standings.scrollLeft += event.deltaY * scale;"));
    assert!(EMBEDDED_INDEX.contains(
        "standings.scrollLeft += direction * (event.shiftKey ? standings.clientWidth * .8 : 48);"
    ));
    // The wide-screen default has three exact seams: the player HUD fills
    // from its live clear-left edge through the map's right edge (operator
    // 2026-10-14: "top player hud should usually expand to the width of the
    // screen available"), the tracker owns its share of screen width from
    // under that masthead down to the minimap's top — climbing back to the
    // corner when the masthead is hidden or folded to its turn box — and
    // the lower-right world minimap measures its frame diagonal against the
    // screen diagonal. Custom drag layouts still override these values
    // inline, but an uncustomized viewer always returns here.
    assert!(EMBEDDED_INDEX.contains("--victory-hud-width: clamp(156px, 15vw, 280px);"));
    let masthead = EMBEDDED_INDEX
        .split_once("  #playerhud {\n")
        .and_then(|(_, rest)| rest.split_once("\n  }"))
        .map(|(rule, _)| rule)
        .expect("the masthead's own rule");
    assert!(masthead.contains("right: var(--panel-edge); width: auto;"));
    assert!(!masthead.contains("--victory-hud-width"));
    assert!(EMBEDDED_INDEX.contains(
        "right: var(--panel-edge);\n    top: calc(var(--player-hud-top, var(--panel-edge)) + min(var(--player-hud-height, 106px), var(--player-hud-max-height)) + var(--panel-gap));"
    ));
    assert!(EMBEDDED_INDEX.contains(
        ":where(body.overlay-players-hidden) #victoryhud, #victoryhud:where(:has(~ #playerhud.standings-collapsed)) {\n    top: var(--panel-edge);"
    ));
    // "Under the masthead" is its actual bottom in every layout. A masthead
    // the viewer moved publishes its top beside its height, and all four
    // tracker placements (wide rail, narrow band, compact band, and the
    // dedicated display's right-hand rail) read it; a reset hands both back
    // to the stylesheet together.
    assert_eq!(
        EMBEDDED_INDEX
            .matches("top: calc(var(--player-hud-top, var(--panel-edge)) + min(var(--player-hud-height, 106px), var(--player-hud-max-height)) + var(--panel-gap));")
            .count(),
        4
    );
    assert!(!EMBEDDED_INDEX.contains(
        "top: calc(var(--panel-edge) + min(var(--player-hud-height, 106px), var(--player-hud-max-height)) + var(--panel-gap));"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "area.style.setProperty(\"--player-hud-top\", `${next.y}px`);\n    area.style.setProperty(\"--player-hud-height\", `${next.height}px`);"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "area.style.removeProperty(\"--player-hud-top\");\n    area.style.removeProperty(\"--player-hud-height\");"
    ));
    // A tracker the viewer saved in the corner the masthead now spans steps
    // down under the standings on a wide map too, giving up height if the gap
    // is shorter than it; only the minimap's lower stack is compact-only.
    assert!(!EMBEDDED_INDEX.contains("settleCompactHudWidgets"));
    for piece in [
        "function settleHudWidgets() {",
        "if (responsivePanelGeometry.compact &&\n      minimap?.element?.classList.contains(\"layout-widget-custom\")) {",
        "minimumY = Math.max(minimumY, player.y + player.height + gap);",
        "if (room < Math.min(victory.minHeight, metrics.height)) return;",
        "const height = Math.min(metrics.height, room);",
        "applyHudWidgetMetrics(\"victory\", {...metrics, y, height});",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "a saved tracker no longer settles under the masthead: {piece}"
        );
    }
    assert!(EMBEDDED_INDEX
        .contains("width: var(--world-minimap-width); height: var(--minimap-height);"));
    // The tracker ends at the minimap's top, which stands on the build tag.
    assert!(EMBEDDED_INDEX.contains(
        "bottom: calc(var(--minimap-height) + var(--panel-gap) + var(--panel-edge) + var(--buildmark-clearance, 0px));"
    ));
    assert!(EMBEDDED_INDEX.contains("width: var(--victory-hud-width); height: auto;"));
    assert!(EMBEDDED_INDEX.contains("const WORLD_MINIMAP_DIAGONAL_SHARE = .17;"));
    assert!(EMBEDDED_INDEX.contains("const WORLD_MINIMAP_REFERENCE = {"));
    assert!(EMBEDDED_INDEX.contains("flat: {width:336, height:168},"));
    assert!(EMBEDDED_INDEX.contains("planet: {width:240, height:240},"));
    assert!(EMBEDDED_INDEX
        .contains("const referenceDiagonal = Math.hypot(reference.width, reference.height);"));
    assert!(EMBEDDED_INDEX.contains(
        "const diagonalWidth = WORLD_MINIMAP_DIAGONAL_SHARE * Math.hypot(viewportWidth, viewportHeight)"
    ));
    assert!(EMBEDDED_INDEX.contains("const viewport = window.visualViewport;"));
    assert!(EMBEDDED_INDEX.contains(
        "HUD_WIDGETS?.minimap?.element?.classList.toggle(\"minimap-world-planet\", shape === \"planet\");"
    ));
    assert!(EMBEDDED_INDEX.contains("shape === \"planet\" ? wideMinimapWidth"));
    assert!(!EMBEDDED_INDEX
        .contains(".minimap-frame.minimap-world-planet { width: 164px; height: 150px; }"));
    assert!(EMBEDDED_INDEX.contains("position: absolute; z-index: 2; right: 8px; bottom: 9px;"));
    // On a globe the minimap frame is square, so a dragged edge has to
    // carry the other axis with it. The square is settled *while* the
    // gesture still knows which edges it is not dragging — those edges are
    // held, and the room they leave bounds the side. Settling it after the
    // position, as the frame's first square did, silently slid the whole
    // panel out of its lower-right corner instead of resizing it.
    assert!(EMBEDDED_INDEX.contains("function squareHudResize(config, box, start, edge, limits)"));
    for held in [
        "const holdRight = edge.includes(\"w\") ||",
        "const holdBottom = edge.includes(\"n\") ||",
        "const roomX = holdRight ? box.right - minX : maxRight - box.left;",
        "x:holdRight ? box.right - side : box.left,",
        "y:holdBottom ? box.bottom - side : box.top,",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(held),
            "a square resize holds the edges the gesture is not dragging: {held}"
        );
    }
    // Both the live clamp and a restored layout resolve the side through
    // the one helper, before either measures where the frame sits.
    assert_eq!(
        EMBEDDED_INDEX
            .matches(
                "width = height = squareHudWidgetSide(config, width, height, maxWidth, maxHeight);"
            )
            .count(),
        2,
        "clampHudWidget and metricsFromSaved share one square resolver"
    );
    assert!(EMBEDDED_INDEX.contains("function hudWidgetIsSquare(config) {"));
    assert!(!EMBEDDED_INDEX.contains("--player-hud-width"));
    // Every path shows the leaders its room allows, and the watched
    // civilization when that row is lower in this particular victory race and
    // is budgeted for — except on the dedicated display beside Civilization
    // VI, which lists exactly two. tools/test_web_assets.py runs the fit.
    assert!(EMBEDDED_INDEX.contains("const focusId = SPEC ? state.view_player : state.player;"));
    assert!(EMBEDDED_INDEX.contains("const shown = rows => rows + (focusRank >= rows ? 1 : 0);"));
    assert!(EMBEDDED_INDEX.contains(
        "const hidden = index >= rows &&\n        (DEDICATED_DISPLAY || entry.dataset.victoryFocus !== \"true\");"
    ));
    assert!(EMBEDDED_INDEX.contains("data-victory-focus=\"${isFocus}\""));
    assert!(EMBEDDED_INDEX.contains("grid-auto-rows: var(--hud-row-height);"));
    // A masthead row is one flat track per visible column in the viewer's
    // own order — the row lock included, riding in the model on its fixed
    // track. Heading and rows read the same list, so the tracks and the
    // cells cannot disagree.
    assert_eq!(
        EMBEDDED_INDEX
            .matches("grid-template-columns: var(--hud-tracks);")
            .count(),
        2,
        "the heading and every row stand on the same flat track list"
    );
    assert!(EMBEDDED_INDEX.contains(
        "{key:\"lock\", label:\"Row lock\", block:\"identity\", min:\"--hud-lock-column\", width:0, fixed:true},"
    ), "the row lock leads the model on its own fixed track");
    // The values claim their width first and the identity cells flex, so a
    // narrow masthead ellipsizes a name rather than running two figures
    // together. Every data column is a share rather than a pixel count.
    // The shipped stylesheet carries one flat default list; once booted,
    // syncPlayerHudColumns() rewrites it from the viewer's own column
    // model — order, visibility, shares and content-fitted floors alike —
    // together with the table's own floor, below which the standings
    // scroll sideways inside their panel instead of crushing their cells.
    assert!(
        EMBEDDED_INDEX.contains(
            "minmax(var(--hud-closest-min), 2.035fr)\n      \
             minmax(var(--hud-ident-min), 1.3fr)\n      \
             repeat(13, minmax(var(--hud-stat-min), 1fr));"
        ),
        "the shipped default tracks end with Age and the thirteen value columns"
    );
    assert!(EMBEDDED_INDEX.contains("hud.style.setProperty(\"--hud-tracks\", tracks);"));
    assert!(EMBEDDED_INDEX.contains("hud.style.setProperty(\"--hud-table-min\", tableMin);"));
    assert!(EMBEDDED_INDEX.contains("min-width: var(--hud-table-min, 0px);"));
    assert!(EMBEDDED_INDEX.contains("function visiblePlayerHudColumns()"));
    // NUK stands from turn one, at nought, like every other standings figure.
    // What can still be absent is a column this world does not have: the
    // empire columns on a battlefield. A column that does not exist is out of
    // the table *and* off the Display Settings roster — it is not a column
    // the viewer chose to hide, so a checkbox for it would promise something
    // it cannot do — and it can never be the last column standing between the
    // viewer and an empty table.
    assert!(
        !EMBEDDED_INDEX.contains("nuclearStandingsInPlay"),
        "no research gates the NUK column"
    );
    assert!(
        EMBEDDED_INDEX.contains("return Boolean(column) && (!column.exists || column.exists());"),
        "every other column exists from turn one and declares no test at all"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            ".filter(column => playerHudColumnExists(column) &&\n      \
             (PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.has(column.key) || !playerHudHiddenColumns.has(column.key)));"
        ),
        "the table shows the columns that exist and that the viewer keeps, and the war column always"
    );
    assert!(
        EMBEDDED_INDEX.contains("if (!playerHudColumnExists(column)) return \"\";"),
        "the Display Settings roster offers no checkbox for a column that cannot appear"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("PLAYER_HUD_COLUMNS.filter(playerHudColumnExists)")
            .count(),
        3,
        "both all-hidden guards and the roster signature count existing columns only"
    );
    // A column can arrive between two frames, and the tracks its cells
    // stand on are written from the same model — so the repaint that adds
    // the head has to rewrite them, or the new cell lands in an implicit
    // track outside the list.
    assert!(
        EMBEDDED_INDEX
            .contains("  syncPlayerHudColumns();\n  const rosterChanged = syncHudColumnRoster();"),
        "a repaint restates the tracks and the roster the arriving column changed"
    );
    assert!(
        EMBEDDED_INDEX
            .contains("const HUD_COLUMN_LAYOUT_STORAGE_KEY = \"civvis-hud-column-layout-v1\";"),
        "order, visibility and content-fitted floors persist beside the shares"
    );
    // A fresh viewer starts without the live Elo delta — it is a second
    // reading of the rating beside it, waiting in the Display Settings
    // roster — or the AI's plan, which gives way to the closest victory
    // beside it; and both the all-hidden recovery and a layout reset return
    // to that same shipped default, not to every column visible. The cities'
    // loyalty, housing, food and both happiness readings are off too
    // (operator 2026-11-29: "drop food, p10 hap, hap, loy, house from
    // defaults"), and a layout saved before that takes it once.
    assert!(
        EMBEDDED_INDEX.contains(
            "const PLAYER_HUD_DEFAULT_HIDDEN_COLUMNS = [\"elo_delta\", \"plan\", \"loyalty\", \"housing\", \"food\", \"p10_happiness\", \"happiness\"];"
        ),
        "the Elo delta, Plan and city wellbeing columns are off until a viewer asks for them"
    );
    assert!(EMBEDDED_INDEX.contains(
        "if (!saved.wellbeing_off) for (const key of [\"loyalty\", \"housing\", \"food\", \"p10_happiness\", \"happiness\"]) playerHudHiddenColumns.add(key);"
    ));
    assert!(EMBEDDED_INDEX.contains("age_after_closest: true, wellbeing_off: true,"));
    // Closest victory stands right after Plan, and a layout saved before it
    // existed takes the new default with it instead of keeping Plan.
    let plan = EMBEDDED_INDEX
        .find("{key:\"plan\", label:\"Plan\"")
        .unwrap();
    let closest = EMBEDDED_INDEX
        .find("{key:\"closest_victory\", label:\"Closest victory\"")
        .unwrap();
    assert_eq!(
        EMBEDDED_INDEX[plan + 1..].find("{key:\"").unwrap() + plan + 1,
        closest,
        "Closest victory belongs immediately after Plan"
    );
    // Age stands right after Closest victory, and a layout that still has Age
    // in its old place before Plan moves with it unless it was saved since.
    let age = EMBEDDED_INDEX.find("{key:\"age\", label:\"Age\"").unwrap();
    assert_eq!(
        EMBEDDED_INDEX[closest + 1..].find("{key:\"").unwrap() + closest + 1,
        age,
        "Age belongs immediately after Closest victory"
    );
    assert!(EMBEDDED_INDEX
        .contains("if (!saved.age_after_closest && merged[ageAt + 1] === \"plan\" &&"));
    assert!(EMBEDDED_INDEX.contains("age_after_closest: true,"));
    assert!(
        EMBEDDED_INDEX.contains("predatesClosestVictory = !known.includes(\"closest_victory\");")
    );
    assert!(EMBEDDED_INDEX
        .contains("if (predatesClosestVictory) playerHudHiddenColumns.add(\"plan\");"));
    assert!(EMBEDDED_INDEX.contains(
        "if (key === \"closest_victory\") return playerClosestVictory(player)?.turns ?? null;"
    ));
    assert!(
        EMBEDDED_INDEX.contains(
            "`<span class=\"closest-victory-road\">${escapeAttr(closest.victory)}</span>` +"
        ) && EMBEDDED_INDEX
            .contains("`<span class=\"closest-victory-turns\">-${closestVictoryTurnsLabel(closest.turns)}</span>`"),
        "the cell reads victory-turns, e.g. science-39 or science-250+"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("playerHudHiddenColumns = new Set(PLAYER_HUD_DEFAULT_HIDDEN_COLUMNS);")
            .count(),
        3,
        "boot, the all-hidden guard and the layout reset all start from the shipped default"
    );
    // The floors stay in the stylesheet so the width breakpoints can lower
    // them; the shares belong to the viewer. A breakpoint that rewrote a
    // share would undo a dragged column on the next window resize, so no
    // media rule may set either track list or either enclosing track.
    assert!(EMBEDDED_INDEX.contains("--hud-ident-min: 30px; --hud-ident-num-min: 60px;"));
    assert!(
        EMBEDDED_INDEX.contains("--hud-odds-min: 36px; --hud-odds-trend-min: 22px;"),
        "the three odds columns stand on floors of their own, wide enough \
             for a leader's tile to clear its figure"
    );
    // A leader's tile is the size of its cell, Elo to Now as in the value
    // columns, and the figure keeps an inset inside it (operator,
    // 2026-12-06: "the boxes are too small").
    assert!(EMBEDDED_INDEX.contains(
        "#playerhud .diplomacy-identity:is([data-hud-col=\"elo\"], [data-hud-col=\"elo_delta\"],"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "justify-content: flex-end; text-align: right; font-variant-numeric: tabular-nums;\n    padding-inline: 5px;"
    ));
    assert!(EMBEDDED_INDEX
        .contains("margin: 0; padding: 0 3px; border: 0; border-radius: 0; box-shadow: none;"));
    // A clipped name still reads; a clipped "science-4418" reads as -44.
    assert_eq!(
        EMBEDDED_INDEX.matches("--hud-closest-min:").count(),
        1,
        "the Closest victory floor is declared once and holds at every width"
    );
    assert!(EMBEDDED_INDEX.contains("--hud-closest-min: 48px;"));
    assert_eq!(
        EMBEDDED_INDEX.matches("--hud-ident-num-min:").count(),
        1,
        "the Elo floor is declared once and holds at every width: a full \
             score needs the same room on a laptop as on a wall"
    );
    assert!(EMBEDDED_INDEX.contains("const HUD_ELO_MIN_FLOOR = 60;"));
    assert!(EMBEDDED_INDEX.contains("function syncPlayerHudEloFloor()"));
    assert!(
        EMBEDDED_INDEX.contains("hud.style.setProperty(\"--hud-ident-num-min\", floor);"),
        "a rating longer than the signed five-digit floor raises its shared track"
    );
    // Start, trend and Now are three columns of their own, each with a
    // labelled, sortable heading of its own.
    assert!(EMBEDDED_INDEX
        .contains("win_start:[\"START\", \"Win odds at the start of the game\", \"numeric\"],"));
    assert!(
        EMBEDDED_INDEX.contains("win_delta:[\"Δ\", \"Change in win odds\", \"odds-trend-head\"],")
    );
    assert!(EMBEDDED_INDEX.contains("win:[\"NOW\", \"Current win odds\", \"numeric\"],"));
    assert!(EMBEDDED_INDEX.contains(
        "elo_delta:[\"Δ\", \"Live Elo position against the living field\", \"numeric\"],"
    ));
    assert_eq!(
        EMBEDDED_INDEX.matches("--hud-tracks:").count(),
        1,
        "the flat track list is declared once and then only written from the column model"
    );
    // A gutter between adjacent figures, and no per-value hairline. The
    // heading and every row keep the same gutters, or the heads skew off
    // their own figures.
    assert_eq!(
        EMBEDDED_INDEX
            .matches("column-gap: var(--hud-stat-gap, 3px);")
            .count(),
        2,
        "the heading and the rows divide their columns with the same gutters"
    );
    // All three render-time lists must stay in one reading order: the
    // column model lays out and drags the cells, the heading names them,
    // and playerHudStats supplies their figures. Total population and the
    // per-city averages (loyalty after City, housing after Pop, food
    // surplus, then happiness; operator 2026-11-26) come from the player
    // payload rather than a separate request.
    fn assert_hud_stat_order(source: &str, section: &str) {
        let expected = [
            "cities",
            "loyalty",
            "population",
            "housing",
            "food",
            "p10_happiness",
            "happiness",
            "production",
            "science",
            "culture",
            "tourism",
            "faith",
            "gold",
            "units",
            "military",
            "nukes",
            "suzerain",
            "wonders",
            "score",
        ];
        let mut cursor = 0;
        for key in expected {
            let needle = format!("\"{key}\"");
            let offset = source[cursor..]
                .find(&needle)
                .unwrap_or_else(|| panic!("{section} is missing the {key} statistic"));
            cursor += offset + needle.len();
        }
    }
    let stat_columns = EMBEDDED_INDEX
        .split_once("const PLAYER_HUD_COLUMNS = [")
        .expect("player HUD column model")
        .1
        .split_once("];\n")
        .expect("end of player HUD column model")
        .0;
    assert_hud_stat_order(stat_columns, "player HUD column model");
    let stat_figures = EMBEDDED_INDEX
        .split_once("function playerHudStats(player, rank) {")
        .expect("player HUD stat figures")
        .1
        .split_once("// Rebuilding the ribbon")
        .expect("end of player HUD stat figures")
        .0;
    assert_hud_stat_order(stat_figures, "player HUD stat figures");
    let stat_headers = EMBEDDED_INDEX
        .split_once("const PLAYER_HUD_HEAD_LABELS = {")
        .expect("player HUD head labels")
        .1
        .split_once("};")
        .expect("end of player HUD head labels")
        .0;
    {
        // The labels map keys are bare identifiers, so the order check
        // walks `key:[` anchors rather than quoted keys.
        let expected = [
            "cities",
            "loyalty",
            "population",
            "housing",
            "food",
            "p10_happiness",
            "happiness",
            "production",
            "science",
            "culture",
            "tourism",
            "faith",
            "gold",
            "units",
            "military",
            "nukes",
            "suzerain",
            "wonders",
            "score",
        ];
        let mut cursor = 0;
        for key in expected {
            let needle = format!("{key}:[");
            let offset = stat_headers[cursor..]
                .find(&needle)
                .unwrap_or_else(|| panic!("player HUD head labels are missing {key}"));
            cursor += offset + needle.len();
        }
    }
    // Player, ELO, ELO delta, the Start/Now pair, AGE and PLAN used to be
    // drawn inside one button spanning six tracks, divided with `subgrid`.
    // Each identity fact is its own cell on the flat tracks now, emitted
    // straight from the visible column list, so any of them can be hidden
    // or stand anywhere in the row — and each still opens the dossier,
    // exactly as the one wide button did.
    assert!(
        EMBEDDED_INDEX.contains("visibleColumns.map(playerHudColumnHead).join(\"\")"),
        "the heading emits one cell per visible column"
    );
    assert!(
        EMBEDDED_INDEX.contains("visibleColumns.map(rowCell).join(\"\")"),
        "every row emits one cell per visible column"
    );
    assert!(
        !EMBEDDED_INDEX.contains("grid-template-columns: subgrid"),
        "no cell spans several tracks any more, so nothing needs subgrid"
    );
    assert!(
        EMBEDDED_INDEX.contains("class=\"diplomacy-identity\" data-hud-col=\"player\""),
        "each identity fact is its own dossier-opening cell"
    );
    assert!(
        !EMBEDDED_INDEX.contains("minmax(0, .55fr) minmax(0, .55fr)"),
        "a second copy of the identity ratios is exactly what the flat list replaced"
    );
    // The rows carry a 1px border that says at war or defeated, and
    // both boxes are border-box — so the heading carries a transparent one
    // or it divides two more pixels than a row does and every head sits off
    // its own figures by up to a pixel, in opposite directions at the two
    // ends of the table.
    assert!(EMBEDDED_INDEX.contains(
        "align-items: stretch; column-gap: var(--hud-stat-gap, 3px); padding: 0 var(--hud-close-gutter) 0 3px;\n    \
             border: 1px solid transparent;"
    ), "the heading has the row's border box, or the columns skew across the table");
    // For the same reason the heading gives up its inline padding wherever
    // a row does. A breakpoint that moves one without the other reopens
    // the skew it was moved to close.
    assert!(
        EMBEDDED_INDEX.contains(
            "#playerhud .diplomacy-card, #playerhud .ribbon-stat-heading { padding-inline: 2px var(--hud-close-gutter); }"
        ),
        "the heading is a row of the same table and gives up the same pixels"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("padding: 1px var(--hud-close-gutter) 1px 3px;")
            .count(),
        1,
        "the row's inline padding is written once, and the heading matches it"
    );
    // `clip`, not `ellipsis`: the fitter compares integral scrollWidth with
    // integral clientWidth while the browser applies text-overflow on any
    // sub-pixel overflow, so ellipsis spends a character on a head that
    // renders whole. Measured at 1600px: ELO in its 60px column.
    assert!(EMBEDDED_INDEX
        .contains("min-width: 0; overflow: hidden; text-overflow: clip; white-space: nowrap;"));

    // One bar per seam between two adjacent data columns, dragged to move
    // width from the column on its left into the column on its right.
    assert!(EMBEDDED_INDEX.contains("const HUD_COLUMN_STORAGE_KEY = \"civvis-hud-columns-v1\";"));
    // Every fact in the player HUD can order its rows. Rank is the first
    // dedicated standings column and is derived from the score standing.
    // Watch-as and the row lock ride in the model on fixed tracks — so
    // they can be hidden or moved like any column — but they are actions,
    // not facts, and deliberately take no sort target.
    assert!(
        EMBEDDED_INDEX.contains(
            "...PLAYER_HUD_COLUMNS.filter(column => !column.fixed).map(column => column.key),"
        ),
        "every fact is sortable; the fixed Watch-as action is not a fact"
    );
    assert!(EMBEDDED_INDEX.contains(
        "{key:\"rank\", label:\"Score rank\", block:\"identity\", min:\"--hud-rank-min\", width:.7},"
    ), "rank should be a measured, draggable identity column");
    assert!(EMBEDDED_INDEX.contains(
        "{key:\"watch\", label:\"Watch as\", block:\"identity\", min:\"--hud-watch-column\", width:0, fixed:true},"
    ), "Watch-as rides in the model as a reorderable column on a fixed track");
    assert!(EMBEDDED_INDEX.contains("const HUD_SORT_STORAGE_KEY = \"civvis-player-hud-sort-v1\";"));
    assert!(EMBEDDED_INDEX.contains("function playerHudSortValue(player, key, stats, rankById)"));
    assert!(
        EMBEDDED_INDEX.contains("if (key === \"rank\") return rankById.get(player.id) ?? null;")
    );
    assert!(EMBEDDED_INDEX.contains(
        "return key === \"rank\" || key === \"closest_victory\" ||\n    PLAYER_HUD_TEXT_SORT_COLUMNS.has(key) ? \"asc\" : \"desc\";"
    ), "rank should initially put #1 first, and the closest victory the soonest");
    assert!(EMBEDDED_INDEX
        .contains("function sortedPlayerHudPlayers(players, statsByPlayer, rankById)"));
    assert!(EMBEDDED_INDEX.contains("function togglePlayerHudSort(key)"));
    assert!(EMBEDDED_INDEX.contains("if (leftValue === null || rightValue === null) {"));
    assert!(
        EMBEDDED_INDEX
            .contains("if (leftValue !== rightValue) return leftValue === null ? 1 : -1;"),
        "unavailable values stay below observed values in either sort direction"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            "if (rawValue === null || rawValue === undefined || rawValue === \"\") return null;"
        ),
        "a missing statistic is distinct from a numeric zero when sorting"
    );
    assert!(
        EMBEDDED_INDEX.contains("if (key === \"win_start\") return oddsValue(player.odds_start);")
    );
    assert!(EMBEDDED_INDEX.contains("if (key === \"win_delta\") {"));
    assert!(
        EMBEDDED_INDEX.contains("return playerHudEloDeltaValue(player);"),
        "Elo delta sorting should use its numeric model value"
    );
    assert!(
        EMBEDDED_INDEX.contains("return oddsValue(player.odds_now);"),
        "the NOW Win heading should order by its current estimate"
    );
    assert!(EMBEDDED_INDEX.contains("if (delta > .02) return {symbol:\"↗\", direction:\"up\"};"));
    assert!(EMBEDDED_INDEX.contains("if (delta < -.02) return {symbol:\"↘\", direction:\"down\"};"));
    for key in [
        "rank",
        "civ",
        "leader",
        "player",
        "elo",
        "elo_delta",
        "win_start",
        "win_delta",
        "win",
        "age",
        "plan",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("{key}:[")),
            "the {key} heading should carry a sortable label"
        );
    }
    // The player and the rating it sat down with stand together, after
    // Watch as and before the odds they explain (operator, 2026-11-13: "add
    // player and elo to the player hud. after the watch as col and before
    // start win odds").
    let column_at = |key: &str| {
        EMBEDDED_INDEX
            .find(&format!("{{key:\"{key}\", label:"))
            .unwrap_or_else(|| panic!("no {key} column in the model"))
    };
    assert!(
        column_at("watch") < column_at("player")
            && column_at("player") < column_at("elo")
            && column_at("elo") < column_at("win_start"),
        "Watch as, Player, Player Elo, then the odds"
    );
    assert!(EMBEDDED_INDEX.contains(
        "{key:\"elo\", label:\"Player Elo\", block:\"identity\", min:\"--hud-elo-min\", width:.6,\n   exists:ratedTableInPlay},"
    ));
    assert!(EMBEDDED_INDEX.contains("elo:[\"ELO\", \"Player's Elo rating\", \"numeric\"],"));
    assert!(EMBEDDED_INDEX.contains("if (key === \"elo\") return playerHudEloValue(player);"));
    // Neither the handle nor its rating may end in an ellipsis: each column
    // is held to its widest content, measured when the table changes rather
    // than on every repaint.
    assert!(EMBEDDED_INDEX.contains("--hud-player-min: var(--hud-ident-min); --hud-elo-min: 30px;"));
    assert!(EMBEDDED_INDEX.contains(
        "{key:\"player\", label:\"Player\", block:\"identity\", min:\"--hud-player-min\", width:1.85},"
    ));
    assert!(EMBEDDED_INDEX.contains("let moved = syncRatedPlayerFloors(hud);"));
    assert!(EMBEDDED_INDEX.contains(
        "if (key === ratedPlayerFloorKey || (!names.length && !ratings.length)) return false;"
    ));
    // A layout saved before the column existed takes it right after Player,
    // and gets Player itself back once: it names the competing agent now.
    assert!(EMBEDDED_INDEX.contains("predatesPlayerElo = !known.includes(\"elo\");"));
    assert!(EMBEDDED_INDEX
        .contains("if (predatesPlayerElo) playerHudHiddenColumns.delete(\"player\");"));
    // At a table of rated agents the player, its rating and the odds that
    // rating gave it are the last columns to give way.
    assert!(EMBEDDED_INDEX.contains(
        "const PLAYER_HUD_RATED_TABLE_HOLDS = [\"win_delta\", \"win_start\", \"elo\", \"player\"];"
    ));
    assert!(EMBEDDED_INDEX.contains("for (const key of playerHudShedOrder()) {"));
    // The mirror of a Civilization VI game names its seats without rating
    // them ("8 Deity AI Firaxis"), and those names are what the operator reads
    // the column for, so a named table holds Player as a rated one does. The
    // first cut shed the column at a 1728 px window the moment the mirror
    // stopped borrowing the site agents' ratings (real page, 2026-11-13).
    assert!(EMBEDDED_INDEX.contains(
        "function namedTableInPlay() {\n  return Boolean(state?.players?.some(player => player.ai_username));\n}"
    ));
    assert!(EMBEDDED_INDEX.contains("if (!namedTableInPlay()) return PLAYER_HUD_SHED_ORDER;"));
    assert!(EMBEDDED_INDEX
        .contains("function syncRatedPlayerFloors(hud) {\n  if (!namedTableInPlay()) {"));
    // Arena Stats keeps a record per player strategy: a Civ AI Agent by its
    // handle or a person, never the house fleet's per-game generated name.
    assert!(EMBEDDED_INDEX.contains("strategies: {label: \"Strategies\", table: \"agents\","));
    assert!(EMBEDDED_INDEX.contains("return p.player_username || p.ai_username || null;"));
    assert!(EMBEDDED_INDEX
        .contains("if (strategy) bumpSimulationRecord(bucket.agents, strategy, column);"));
    assert!(EMBEDDED_INDEX.contains(
        "const table = bucket?.[SIM_STATS_VIEWS[simStatsView].table || simStatsView] || {};"
    ));
    assert!(
        EMBEDDED_INDEX
            .contains("return playerHudSortHead(column.key, label, title, classes, attrs);"),
        "every generated column heading should be sortable"
    );
    assert!(
        !EMBEDDED_INDEX.contains("playerHudSortHead(\"watch\""),
        "Watch-as stays an action instead of a sort target"
    );
    assert!(EMBEDDED_INDEX.contains("class=\"hud-sort-head\" data-hud-sort=\"${key}\""));
    assert!(
        EMBEDDED_INDEX.contains("rank:[\"RANK\", \"Score rank\"],"),
        "the rank figures need their own named sort header"
    );
    assert!(
        EMBEDDED_INDEX
            .contains("minmax(var(--hud-rank-min), .7fr) minmax(var(--hud-ident-min), 2.035fr)"),
        "the rank heading should occupy its own first identity track"
    );
    assert!(
        EMBEDDED_INDEX.contains("class=\"diplomacy-rank\" data-hud-col=\"rank\""),
        "the rank figure and its heading name the same column"
    );
    assert!(EMBEDDED_INDEX.contains("const sort = ev.target.closest?.(\"[data-hud-sort]\");"));
    assert!(EMBEDDED_INDEX.contains("#playerhud .hud-sort-cell[data-hud-sort-active=\"true\"]"));
    assert!(EMBEDDED_INDEX.contains("const scoreRankedMajors = state.players"));
    assert!(EMBEDDED_INDEX.contains(
        "const majors = sortedPlayerHudPlayers(scoreRankedMajors, statsByPlayer, rankById);"
    ));
    assert!(EMBEDDED_INDEX.contains("function playerHudColumnSeams()"));
    assert!(EMBEDDED_INDEX.contains("function aimPlayerHudSeam(seam, targetWidth)"));
    assert!(EMBEDDED_INDEX.contains("class=\"hud-col-grip\" type=\"button\" data-hud-column-seam="));
    assert!(EMBEDDED_INDEX.contains("role=\"separator\" aria-orientation=\"vertical\""));
    // The bar takes the pointer; the layer over the heads does not, or the
    // heads lose their tooltips and the All button loses its click.
    assert!(EMBEDDED_INDEX.contains(
        ".hud-col-grips { position: absolute; inset: 0; z-index: 2; pointer-events: none; }"
    ));
    assert!(
        EMBEDDED_INDEX.contains("cursor: col-resize; pointer-events: auto; touch-action: none;")
    );
    // A repaint mid-gesture would take the bar out from under the pointer
    // along with its pointer capture, and the open watch-pace menu is
    // anchored to its select the same way.
    assert!(EMBEDDED_INDEX.contains(
        "if (html === hudHtml || hudLayoutGesture?.name === \"players\" || playerHudColumnGesture\n      || playerHudReorderGesture || hudPaceHeldOpen()) {"
    ));
    assert!(EMBEDDED_INDEX.contains("function hudPaceHeldOpen()"));
    // The moment focus leaves a held select — watch pace or the arena's
    // in-game fog — the held snapshots paint.
    assert!(EMBEDDED_INDEX.contains(
        "if (ev.target.closest?.(\"[data-hud-pace], [data-hud-fog]\") && state) drawPlayerHud();"
    ));
    // The bars are placed from the rendered heading, so they cannot drift
    // from the columns they name.
    assert!(EMBEDDED_INDEX.contains("function syncPlayerHudColumnGrips()"));
    // ...measured first and written after, or every grip forces a layout of
    // the whole masthead.
    let grips = EMBEDDED_INDEX
        .split("function syncPlayerHudColumnGrips() {")
        .nth(1)
        .and_then(|tail| tail.split("function playerHudColumnFloor").next())
        .expect("grips");
    let measured = grips
        .find("placed.push({grip, x:Math.round(left.right - origin),")
        .expect("measure");
    let written = grips.find("grip.style.left = `${x}px`;").expect("write");
    assert!(measured < written);
    // The fitter has to measure the cell: the figure is centered content in
    // its own grid, so its clientWidth and scrollWidth are always equal and
    // it can never report the overflow that would shrink it.
    assert!(EMBEDDED_INDEX
        .contains("{selector:\"#playerhud .ribbon-stat b\", min:10, max:15, parentWidth:true},"));
    // No coloured bloom behind eighty figures at once.
    assert!(!EMBEDDED_INDEX.contains("text-shadow: 0 1px 2px #000, 0 0 8px currentColor;"));
    assert!(EMBEDDED_INDEX.contains(
        "class=\"diplomacy-identity diplomacy-civ-link\" data-hud-col=\"civ\" data-hud-action=\"capital\""
    ));
    assert!(!EMBEDDED_INDEX.contains("class=\"empire-link\""));
    assert!(!EMBEDDED_INDEX.contains(">Empire</button>"));
    assert!(!EMBEDDED_INDEX.contains("class=\"capital-link\""));
    assert!(!EMBEDDED_INDEX.contains("data-hud-action=\"empire\""));
    assert!(EMBEDDED_INDEX.contains("function focusCapital(pid)"));
    assert!(EMBEDDED_INDEX.contains("--hud-row-height: 26px;"));
    assert!(EMBEDDED_INDEX.contains("function dismissOverlay(name, source)"));
    assert!(EMBEDDED_INDEX.contains("addEventListener(\"pointerdown\", event =>"));
    assert!(EMBEDDED_INDEX.contains("overlay-return-flash .24s ease-in-out 3"));
    assert!(EMBEDDED_INDEX.contains("restore it in Display Settings"));
    assert_eq!(
        EMBEDDED_INDEX.matches("class=\"sidebar-section\"").count(),
        9,
        "the lenses and shortcut legend are normal left-panel pages"
    );
    assert!(EMBEDDED_INDEX.contains("function initSidebarSections()"));
    assert!(EMBEDDED_INDEX.contains("civvis-sidebar-sections-v1"));
    // The sections are one accordion: at most one open at a time, none is
    // fine. The markup asks the browser for it with a shared <details
    // name>; the script holds the same rule where that attribute is not
    // understood and settles the layout before a scripted open scrolls.
    assert_eq!(
        EMBEDDED_INDEX.matches(" name=\"deck-section\">").count(),
        9,
        "every scrolling left-panel section belongs to the deck's one accordion group"
    );
    for tag in [
        "<details class=\"sidebar-section\" data-section=\"display-settings\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"setupsec\" data-section=\"game-settings\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"politicssec\" data-section=\"world-politics-v4\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"strategysec\" data-section=\"active-strategy\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"warsec\" data-section=\"war-log\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"eventsec\" data-section=\"event-log\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"govsec\" data-section=\"government\" style=\"display:none\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"maplensessec\" data-section=\"map-lenses\" name=\"deck-section\">",
        "<details class=\"sidebar-section\" id=\"shortcutsec\" data-section=\"keyboard-shortcuts\" name=\"deck-section\">",
    ] {
        assert!(EMBEDDED_INDEX.contains(tag), "missing accordion section {tag}");
    }
    assert!(EMBEDDED_INDEX.contains("const SIDEBAR_SECTIONS = \"#side details.sidebar-section\";"));
    assert!(EMBEDDED_INDEX.contains("function closeOtherSidebarSections(section)"));
    assert!(EMBEDDED_INDEX.contains("function openSidebarSection(section)"));
    assert!(EMBEDDED_INDEX.contains("if (open && opened) open = false;"));
    assert!(EMBEDDED_INDEX.contains(
        "if (section.open && section.classList.contains(\"sidebar-section\")) {\n        closeOtherSidebarSections(section);"
    ));
    assert!(EMBEDDED_INDEX
        .contains("if (section.tagName === \"DETAILS\") openSidebarSection(section);"));
    assert!(!EMBEDDED_INDEX.contains("if (section.tagName === \"DETAILS\") section.open = true;"));
    // Collapsing the command deck collapses the deck alone. Every map
    // overlay is switched from the deck's Display Settings instead, so the
    // two controls stay independent and the deck's width can be handed to
    // the map without losing the instruments on it.
    for (overlay, element) in [
        ("players", "#playerhud"),
        ("victory", "#victoryhud"),
        ("minimap", ".minimap-frame"),
        ("controls", "#zoomctl"),
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("body.overlay-{overlay}-hidden {element}")),
            "Display Settings should hide the {element} map overlay"
        );
    }
    for element in [
        "#playerhud",
        "#victoryhud",
        ".minimap-frame",
        "#zoomctl",
        "#ubar",
        "#modeline",
        "#tip",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(&format!("body.sidebar-hidden {element}")),
            "collapsing the deck should leave the {element} map overlay alone"
        );
    }
    assert!(EMBEDDED_INDEX.contains("function civilizationEventText(text, next)"));
    assert!(!EMBEDDED_INDEX.contains("Simulator settings"));
    assert!(EMBEDDED_INDEX.contains("Quick Deals"));
    assert!(EMBEDDED_INDEX.contains("function drawQuickDeals()"));
    assert!(EMBEDDED_INDEX.contains("type:\"trade\""));
    assert!(EMBEDDED_INDEX.contains("function spectatorIdentity(player)"));
    assert!(EMBEDDED_INDEX.contains("function warLossLedger(war)"));
    let loss_categories = [
        "[\"civilian\", \"Civilian\"]",
        "[\"light_cavalry\", \"Light cavalry\"]",
        "[\"heavy_cavalry\", \"Heavy cavalry\"]",
        "[\"melee\", \"Melee\"]",
        "[\"anti_cavalry\", \"Anti-cavalry\"]",
        "[\"ranged\", \"Ranged\"]",
        "[\"siege\", \"Siege\"]",
        "[\"support\", \"Support\"]",
    ];
    for pair in loss_categories.windows(2) {
        assert!(
            EMBEDDED_INDEX.find(pair[0]).unwrap() < EMBEDDED_INDEX.find(pair[1]).unwrap(),
            "war-loss categories should preserve the requested order"
        );
    }
    assert!(EMBEDDED_INDEX.contains("WAR_LOSS_CIVILIAN_ORDER"));
    assert!(EMBEDDED_INDEX.contains("return a.unique ? -1 : 1"));
    assert!(EMBEDDED_INDEX.contains("${loss.total} x ${titleCase(info.kind)}"));
    assert!(EMBEDDED_INDEX.contains("onclick=\"spectatePlayer(${id})\""));
    assert!(EMBEDDED_INDEX.contains("state.players[state.player] || actor"));
    assert!(EMBEDDED_INDEX.contains("Global lifetime carbon emissions"));
    assert!(EMBEDDED_INDEX.contains("Alliance · Level"));
    assert!(EMBEDDED_INDEX.contains("p.ai_strategy"));
    // The ribbon is the consolidated view; one civilization at a time can
    // be opened into the dossier from its name.
    assert!(EMBEDDED_INDEX.contains("function civDossier(p, rank, relation)"));
    assert!(EMBEDDED_INDEX.contains("function toggleCivDossier(id)"));
    assert!(EMBEDDED_INDEX.contains("p.ai_plan"));
    assert!(EMBEDDED_INDEX.contains(".civ-dossier {"));
    assert!(EMBEDDED_INDEX.contains("changed its grand strategy from"));
    // The gene program track: the strategy panel names the heuristic genes
    // steering the seats, fetched once from `/gene-program` beside the rules.
    assert!(EMBEDDED_INDEX.contains("function drawGeneProgram()"));
    assert!(EMBEDDED_INDEX.contains("fetchJSON(\"/gene-program\")"));
    assert!(EMBEDDED_INDEX.contains("id=\"geneprogramtrack\""));
    assert!(EMBEDDED_INDEX.contains(".gene-chip {"));
    // On a battlefield the track retires with the other study tracks.
    assert!(EMBEDDED_INDEX.contains("body.watching-tactics #geneprogramtrack"));
    // The AI strategy dossier speaks for one civilization at a time, and which
    // civilizations it may speak for is the observation's answer, not the
    // panel's: `view_player` names a seat in a played game and in Watch as,
    // and is null only for the view entitled to read every plan.
    assert!(EMBEDDED_INDEX.contains("function strategySeats()"));
    assert!(EMBEDDED_INDEX.contains(
        "if (viewer !== null && viewer !== undefined) \
             return players[viewer] ? [viewer] : [];"
    ));
    assert!(
        EMBEDDED_INDEX.contains("pick.style.display = seats.length > 1 ? \"block\" : \"none\";")
    );
    // The observed seat's study rides in `me`; a rival's rides in
    // `players[]`, and only the omniscient view is sent it.
    assert!(EMBEDDED_INDEX
        .contains("const source = state.view_player === p.id ? (state.me || {}) : p;"));
    // The log never reorders: an overflowing log retires its least
    // valuable entry instead of holding important ones frozen at the top.
    assert!(!EMBEDDED_INDEX.contains("e.important && now - e.at < 6000"));
    assert!(EMBEDDED_INDEX.contains("const CAP = 60, FRESH = 12"));
    assert!(EMBEDDED_INDEX.contains("SERVER_EVENT_VALUES"));
    // The presentation rate follows the display rather than assuming a
    // 60 Hz panel or capping spectator motion at 30 FPS. Canvas repaint
    // still answers to measured cost, while the marker-light globe can
    // submit its terrain mesh on every supported refresh.
    assert!(EMBEDDED_INDEX.contains("const MAX_PRESENTATION_HZ = 240;"));
    assert!(EMBEDDED_INDEX.contains("function animationRefreshInterval(now = performance.now())"));
    assert!(!EMBEDDED_INDEX.contains("const floor = active ? (SPEC ? 32 : 16) : 0"));
    assert!(EMBEDDED_INDEX.contains("const MAX_ANIMATION_PAINT_SHARE = .5"));
    assert!(EMBEDDED_INDEX.contains("const MAX_SPINNING_PAINT_SHARE = .75"));
    assert!(EMBEDDED_INDEX.contains("const spinning = spinRunning();"));
    assert!(EMBEDDED_INDEX.contains("animationPaintInterval(now, spinning)"));
    assert!(EMBEDDED_INDEX.contains("animationPaintInterval(now, spinning, true)"));
    assert!(EMBEDDED_INDEX.contains("Math.max(refresh, drawCost / share)"));
    assert!(EMBEDDED_INDEX.contains("function drawPlanetGpuSurface("));
    assert!(EMBEDDED_INDEX.contains("powerPreference: \"high-performance\""));
    assert!(EMBEDDED_INDEX.contains("precision mediump float;"));
    assert!(EMBEDDED_INDEX.contains("radiusUniform:gl.getUniformLocation(program, \"uRadius\")"));
    assert!(EMBEDDED_INDEX.contains("gpu.surfaceRadius = radius;"));
    assert!(EMBEDDED_INDEX.contains("function clearPlanetGpuSurface("));
    assert!(EMBEDDED_INDEX.contains("function drawPlanetGpuAnimationFrame()"));
    // The command map is the only presentation surface. There is no style
    // selector, persisted mode, cinematic module, or painted atlas path.
    assert!(EMBEDDED_INDEX.contains("const MAP_PROJECTION = 0.92"));
    for removed in [
        "id=\"viewsel\"",
        "const VIEW_MODES",
        "civvis-view-v3",
        "Painted 2D",
        "Cinematic 3D",
        "/cinematic3d.js",
        "globalThis.Cinematic3D",
        "TERRAIN_ATLAS",
        "NATURAL_WONDER_ATLAS",
        "WORLD_WONDER_ATLAS",
        "const MODE =",
        "MODE.painted",
        "cinemaActive",
        "drawCinematic",
        "function stageAttack(",
        "const SHOT_KIND = {",
        "anim.shots",
        "anim.motes",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(removed),
            "obsolete presentation code remains: {removed}"
        );
    }
    // Only what the camera can reach is drawn.
    assert!(EMBEDDED_INDEX.contains("const onscreen = []"));
    // Strategic combat stays diagrammatic: damage labels and compact hit
    // sparks, without a second cinematic effects renderer.
    assert!(EMBEDDED_INDEX.contains("anim.floats.push({ x, y: y - 16, txt: \"-\" + dmg"));
    assert!(EMBEDDED_INDEX.contains("anim.sparks.push({ x, y, t0: now, pos: nu.pos });"));
    assert!(EMBEDDED_INDEX.contains(".diplomacy-card.at-war"));
    assert!(EMBEDDED_INDEX.contains("function cameraYBounds"));
    assert!(EMBEDDED_INDEX.contains("cam.y = clampCameraY(cam.y)"));
    assert!(EMBEDDED_INDEX.contains("const focusBounds = mapFocusBounds();"));
    assert!(EMBEDDED_INDEX.contains("return { min:centered, max:centered };"));
    // Flat charts expose both wrapping axes as persistent choices. They
    // describe the world being set up rather than the panel a viewer
    // watches from, so they sit in Game setup's advanced drawer and not in
    // Display Settings' map options. East-west starts on, north-south
    // starts off, and both the projected tile positions and canonical
    // hit-test positions consume the choice.
    assert!(EMBEDDED_INDEX.contains("id=\"wrapxchk\" checked"));
    assert!(EMBEDDED_INDEX.contains("id=\"wrapychk\""));
    // Inside `#newgame-options` and ahead of the drawer the reorder pass
    // moves it into — which is also what places it after Display Settings'
    // map options rather than inside them.
    let wraparound = EMBEDDED_INDEX
        .find("id=\"flat-map-wrap-settings\"")
        .unwrap();
    assert!(
        EMBEDDED_INDEX.find("id=\"newgame-options\"").unwrap() < wraparound
            && wraparound
                < EMBEDDED_INDEX
                    .find("id=\"game-advanced-settings\"")
                    .unwrap(),
        "the wraparound choices belong to the game setup panel, not Display Settings"
    );
    // Display Settings now stands below Game setup, so "not in Display
    // Settings" is asked of the section itself rather than of its order.
    let display_settings = EMBEDDED_INDEX
        .split_once("<details class=\"sidebar-section\" data-section=\"display-settings\"")
        .expect("the Display Settings section")
        .1
        .split_once("\n    </details>\n")
        .expect("the end of the Display Settings section")
        .0;
    assert!(display_settings.contains("id=\"map-options-settings\""));
    assert!(
        !display_settings.contains("id=\"flat-map-wrap-settings\""),
        "the wraparound choices must not be back in Display Settings"
    );
    // A viewer preference inside `#newgame-options` must not stage an
    // otherwise identical simulation through the panel's delegated change
    // listener — the same rule the saved mod pack follows.
    assert!(EMBEDDED_INDEX.contains("const keepInTheViewer = event => event.stopPropagation();"));
    assert!(
        EMBEDDED_INDEX.contains("setFlatMapWrap(\"x\", wrapXBox.checked); keepInTheViewer(event);")
    );
    assert!(
        EMBEDDED_INDEX.contains("setFlatMapWrap(\"y\", wrapYBox.checked); keepInTheViewer(event);")
    );
    assert!(EMBEDDED_INDEX.contains(
        "let FLAT_MAP_WRAP_X = localStorage.getItem(\"civvis-flat-map-wrap-x\") !== \"0\";"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "let FLAT_MAP_WRAP_Y = localStorage.getItem(\"civvis-flat-map-wrap-y\") === \"1\";"
    ));
    assert!(EMBEDDED_INDEX.contains("function mapWrapsY()"));
    assert!(EMBEDDED_INDEX.contains("function wrapY(y, about = null)"));
    assert!(EMBEDDED_INDEX.contains("const wy = wrapY(S * 1.5 * r) - cam.y;"));
    assert!(EMBEDDED_INDEX.contains("return canonicalOffsetPos(p, mapWrapsX(), mapWrapsY());"));
    assert!(EMBEDDED_INDEX.contains("setFlatMapWrap(\"x\", wrapXBox.checked)"));
    assert!(EMBEDDED_INDEX.contains("setFlatMapWrap(\"y\", wrapYBox.checked)"));

    // Default camera moves compose at the exact center of the rectangle
    // requested by the operator: the command deck's right edge to the
    // victory rail's left edge, and the player HUD's bottom edge to the
    // screen bottom. At the responsive breakpoint the victory rail becomes
    // a top band, so its live box extends the top edge instead of collapsing
    // the horizontal stage against its 8px left gutter. A missing widget
    // naturally leaves its screen edge in place, and the minimap is
    // deliberately absent from this calculation.
    //
    // The measurement takes the box it is asked about, because the map
    // area's automatic fit asks it of the whole container while the camera
    // asks it of the viewport that fit produced. One rule, two questions —
    // see `the_map_area_is_a_rectangle_the_viewer_can_set`.
    assert!(EMBEDDED_INDEX.contains("function mapOverlayVisible(name)"));
    assert!(EMBEDDED_INDEX.contains("document.body.classList.contains(\"sidebar-hidden\")"));
    assert!(EMBEDDED_INDEX.contains("function mapWidgetBox(name, origin)"));
    assert!(EMBEDDED_INDEX.contains("function mapFocusBounds()"));
    assert!(EMBEDDED_INDEX.contains("function mapFocusPoint()"));
    assert!(EMBEDDED_INDEX
        .contains("left = Math.max(0, Math.min(width, sideRect.right - origin.left));"));
    assert!(EMBEDDED_INDEX
        .contains("if (players) top = Math.max(0, Math.min(height, players.bottom));"));
    assert!(EMBEDDED_INDEX
        .contains("const spansWidth = victory.left <= 16 && victory.right >= width - 16;"));
    assert!(EMBEDDED_INDEX.contains(
        "if (spansWidth) top = Math.max(top, Math.max(0, Math.min(height, victory.bottom)));"
    ));
    assert!(EMBEDDED_INDEX.contains("else right = Math.max(0, Math.min(width, victory.left));"));
    assert!(EMBEDDED_INDEX.contains("if (right <= left) { left = 0; right = width; }"));
    assert!(EMBEDDED_INDEX.contains("if (bottom <= top) { top = 0; bottom = height; }"));
    assert!(!EMBEDDED_INDEX
        .contains("if (minimap) left = Math.max(left, (minimap.left + minimap.right) / 2);"));
    assert!(EMBEDDED_INDEX.contains(
        "return {x:(bounds.left + bounds.right) / 2, y:(bounds.top + bounds.bottom) / 2};"
    ));
    assert!(EMBEDDED_INDEX.contains("function reframeIfMapFocusBoundsChanged("));
    assert!(EMBEDDED_INDEX.contains("reframeIfMapFocusBoundsChanged(priorBounds, priorFocus);"));
    assert!(EMBEDDED_INDEX.contains("function cameraCenterForWorld("));
    assert!(EMBEDDED_INDEX.contains("const actualScale = Math.max(.01, scale);"));
    assert!(EMBEDDED_INDEX.contains("function currentMapFocusWorld()"));
    assert!(EMBEDDED_INDEX.contains("function reframeCurrentMapFocus(world)"));
    assert!(EMBEDDED_INDEX.contains("const {x:desiredX, y:desiredY} = mapFocusPoint();"));
    // The domination column counts captured capitals, and says so. "HQs"
    // was a word from no part of this game. Its meter is the cities a
    // civilization holds out of every city on the map, and says that too.
    assert!(EMBEDDED_INDEX.contains("<span>Cities</span><span>Capitals</span>"));
    assert!(EMBEDDED_INDEX.contains("100 * (+metric.cities || 0) / metric.city_total"));
    assert!(!EMBEDDED_INDEX.contains("HQs"));
    assert!(EMBEDDED_INDEX.contains("<span>Watch as</span>"));
    assert_eq!(
        EMBEDDED_INDEX
            .matches("Spectator - Full Map Visibility")
            .count(),
        2,
        "the initial and refreshed viewpoint menus should use the same spectator label"
    );
    assert!(EMBEDDED_INDEX
        .contains("Player ${p.id + 1} - ${p.civ} (${p.leader || \"Unknown leader\"})"));
    assert!(EMBEDDED_INDEX.contains("id=\"viewplayer\""));
    assert!(EMBEDDED_INDEX.contains("fetchJSON(\"/view\""));
    // The ribbon repaints under the cursor, so its buttons declare their
    // action as data and one delegated listener dispatches it.
    assert!(EMBEDDED_INDEX
        .contains("class=\"watch-as-link\" data-hud-col=\"watch\" data-hud-action=\"watch\""));
    assert!(EMBEDDED_INDEX.contains(">Watch as</button>"));
    // The label is centred against a border rather than ellipsized, so the
    // fitter is asked for a few pixels back: fitted to the last pixel, its
    // own rounding tolerance let the "s" of "Watch as" sit on the frame.
    assert!(
        EMBEDDED_INDEX.contains("{selector:\"#playerhud .watch-as-link\", min:9, max:12, slack:6}")
    );
    assert!(EMBEDDED_INDEX.contains("class=\"spectator-view-link\" data-hud-action=\"spectator\""));
    // The way back out of a Watch-as view carries the turn box's own word for
    // that view, "POV: Global" (operator 2026-11-15: "change all (above watch
    // as) to Global").
    assert!(EMBEDDED_INDEX.contains("Global view: see everyone with full map visibility"));
    assert!(EMBEDDED_INDEX.contains(">Global</button>"));
    assert!(!EMBEDDED_INDEX.contains(">All</button>"));
    assert!(EMBEDDED_INDEX.contains("data-hud-action=\"watch\" data-hud-civ=\"${p.id}\""));
    assert!(EMBEDDED_INDEX.contains("data-hud-action=\"dossier\" data-hud-civ=\"${p.id}\""));
    assert!(EMBEDDED_INDEX.contains("spectatePlayer(null);"));
    assert!(EMBEDDED_INDEX.contains("else spectatePlayer(id);"));
    assert!(EMBEDDED_INDEX.contains("async function spectatePlayer(player)"));
    // Watching one civilization is a persistent empire portrait, not a
    // one-time jump to its capital. Borders/cities define the durable
    // frame; strategic, grouped, promoted, and war-front units may widen
    // it, while a lone recon unit cannot continually zoom the map out.
    assert!(EMBEDDED_INDEX.contains("function watchedEmpireSubjects(player)"));
    assert!(EMBEDDED_INDEX.contains(
        "function observedViewGoal(anchors, oneEmpire = Number.isInteger(state?.view_player),"
    ));
    assert!(EMBEDDED_INDEX.contains("watchedEmpireAutoFrame"));
    // The same portrait on a round world. Framing the whole globe is the
    // right shot only when the whole of it is being watched: a seat has
    // seen the ground it walked and nothing else, so a globe-wide opening
    // frame left a new single-player game staring at blank ocean with its
    // own settler nowhere on the stage.
    let observed_view = EMBEDDED_INDEX
        .split("function setObservedPlayersView(smooth = false)")
        .nth(1)
        .unwrap()
        .split("function mainLandmassAnchor()")
        .next()
        .unwrap();
    assert!(observed_view
        .contains("if (planetMap() && !watched && !landmass.length) { fitPlanetView(); return; }"));
    assert!(observed_view.contains("if (planetMap()) skyReturnHome();"));
    assert!(EMBEDDED_INDEX.contains("function observedCameraPoints(anchors)"));
    assert!(EMBEDDED_INDEX.contains("function observedPlanetViewGoal(anchors, maximum,"));
    assert!(EMBEDDED_INDEX
        .contains("if (planetMap()) return observedPlanetViewGoal(anchors, maximum, centerOnLand, focusIndex);"));
    // A far-flung scout must not zoom the empire shot out past the world
    // itself and off into the system.
    assert!(EMBEDDED_INDEX
        .contains("planetScaleClamp(Math.max(wholeWorld, Math.min(maximum, fitX, fitY)))"));
    assert!(EMBEDDED_INDEX.contains("const EMPIRE_RECON_UNITS"));
    assert!(EMBEDDED_INDEX.contains("const atWarFront"));
    assert!(EMBEDDED_INDEX.contains("Number(unit.formation) > 0"));
    assert!(EMBEDDED_INDEX.contains("Number(unit.level) >= 3"));
    assert!(EMBEDDED_INDEX.contains("player log"));
    assert!(EMBEDDED_INDEX.contains("Spectator · combined summary"));
    assert!(EMBEDDED_INDEX.contains("let eventLogs = new Map()"));
    assert!(EMBEDDED_INDEX.contains("function chronicleWorldEvents(next)"));
    // The war log reads the engine's ledger straight out of the
    // observation, so the panel and its source must ship together.
    assert!(EMBEDDED_INDEX.contains("function drawWarLog()"));
    assert!(EMBEDDED_INDEX.contains("function warsForLog(wars)"));
    assert!(EMBEDDED_INDEX.contains("id=\"warsec\""));
    assert!(EMBEDDED_INDEX.contains("function warTheaterSubjects(war)"));
    assert!(EMBEDDED_INDEX.contains("function focusWarOnMap(warKey)"));
    assert!(EMBEDDED_INDEX.contains("for (const site of war.theater || []) add(site?.pos);"));
    assert!(EMBEDDED_INDEX.contains("data-war-key=\"${escapeAttr(warLogKey(war))}\""));
    assert!(EMBEDDED_INDEX.contains(">${mapAction}</button></div>"));
    // Watching is a held reading position as well as a camera move: the
    // control is a toggle, it names the state it is in, and it reports that
    // state to assistive technology.
    assert!(EMBEDDED_INDEX.contains(
        "const mapAction = watched ? \"Watching\" : (over ? \"View aftermath\" : \"Watch\");"
    ));
    assert!(EMBEDDED_INDEX.contains("aria-pressed=\"${watched ? \"true\" : \"false\"}\""));
    assert!(EMBEDDED_INDEX.contains("${watched ? \" watched\" : \"\"}"));
    assert!(EMBEDDED_INDEX.contains("${watched ? \" watching\" : \"\"}"));
    assert!(EMBEDDED_INDEX.contains("function watchWar(warKey)"));
    assert!(EMBEDDED_INDEX.contains("function releaseWatchedWar()"));
    // The whole point of the hold: the watched card keeps the offset it had
    // inside the list's viewport while the rest of the chronicle re-sorts
    // around it, and the scroll pays for the difference.
    assert!(EMBEDDED_INDEX.contains("function measureWatchedWar(el)"));
    assert!(EMBEDDED_INDEX.contains("function holdWatchedWar(el)"));
    assert!(EMBEDDED_INDEX.contains("function warCardFor(el, warKey)"));
    let war_hold = EMBEDDED_INDEX
        .split("function holdWatchedWar(el)")
        .nth(1)
        .unwrap()
        .split("function watchWar(warKey)")
        .next()
        .unwrap();
    assert!(war_hold.contains(
        "const within = card.getBoundingClientRect().top - el.getBoundingClientRect().top + el.scrollTop;"
    ));
    assert!(war_hold
        .contains("const target = Math.max(0, Math.min(reach, within - watchedWar.offset));"));
    assert!(war_hold.contains("el.scrollTop = target;"));
    // Re-measured before every rebuild, so a viewer who scrolls the log
    // moves the lock rather than fighting it, and the sort order itself is
    // never rewritten to keep the card still.
    let war_draw = EMBEDDED_INDEX
        .split("function drawWarLog()")
        .nth(1)
        .unwrap()
        .split("function drawSide(")
        .next()
        .unwrap();
    assert!(war_draw.contains("measureWatchedWar(el);"));
    assert!(war_draw.contains("holdWatchedWar(el);"));
    assert!(
        war_draw.contains("if (watchedWar && watchedWar.seed !== state.seed) watchedWar = null;")
    );
    assert!(
        war_draw.contains("if (watchedWar && !warCardFor(el, watchedWar.key)) watchedWar = null;")
    );
    assert!(
        !war_draw.contains("wars.sort("),
        "the war log must stay the engine's chronicle; a hold moves the scroll, not the order"
    );
    assert!(
        EMBEDDED_INDEX.contains("if (watchedWar && watchedWar.key === key) releaseWatchedWar();")
    );
    assert!(EMBEDDED_INDEX.contains(".war-card.watched { border-color: #d8ad5e;"));
    assert!(
        EMBEDDED_INDEX.find(".war-card.ended .war-period").unwrap()
            < EMBEDDED_INDEX
                .find(".war-card.watched .war-period")
                .unwrap(),
        "the watched rules share `.ended`'s specificity and must follow it to win"
    );
    let war_focus = EMBEDDED_INDEX
        .split("function focusWarOnMap(warKey)")
        .nth(1)
        .unwrap()
        .split("function drawWarLog()")
        .next()
        .unwrap();
    assert!(war_focus.contains("takeCameraControl();"));
    assert!(war_focus.contains("flyCameraTo(subjects[subjects.length - 1].pos"));
    assert!(war_focus.contains("const goal = observedViewGoal(subjects, true);"));
    assert!(EMBEDDED_INDEX.contains("function warBelligerentRows("));
    assert!(EMBEDDED_INDEX.contains("function warPartyIsCityState("));
    assert!(EMBEDDED_INDEX.contains("war-row-label\">Belligerents"));
    assert!(EMBEDDED_INDEX.contains("[\"Start mil\", \"Peak mil\", \"Saw action\"]"));
    assert!(EMBEDDED_INDEX.contains("[\"Saw action\", \"Peak mil\", \"Start mil\"]"));
    assert!(EMBEDDED_INDEX.contains("overflow-wrap: break-word"));
    assert!(EMBEDDED_INDEX.contains("height: 4px"));
    assert!(EMBEDDED_INDEX.contains("width: var(--war-effort, 0%)"));
    // Both bars grow outward from the seam between the columns: each is
    // pushed against it, squared off on that end and rounded on the other,
    // and the seam itself is drawn as an axis under a full-height rule.
    assert!(EMBEDDED_INDEX.contains(
        ".war-side.aggressor .war-belligerent-bar { margin-left: auto; border-radius: 2px 0 0 2px; }"
    ));
    assert!(EMBEDDED_INDEX.contains(
        ".war-side.defender .war-belligerent-bar { margin-right: auto; border-radius: 0 2px 2px 0; }"
    ));
    assert!(EMBEDDED_INDEX.contains(
        ".war-columns::before { content: \"\"; position: absolute; top: 0; bottom: 0; left: 50%;"
    ));
    // Painted over the bars, so two sides of one row cannot fuse into a
    // single two-tone bar with no visible origin between them.
    assert!(EMBEDDED_INDEX.contains("box-shadow: 0 0 0 1px #0c110f"));
    assert!(EMBEDDED_INDEX.contains("min-width: 3px; height: 4px"));
    // The busiest army in a war tops out well short of its column's rim.
    assert!(EMBEDDED_INDEX.contains("const WAR_EFFORT_MAX_PERCENT = 80;"));
    assert!(EMBEDDED_INDEX.contains("const effort = WAR_EFFORT_MAX_PERCENT * share;"));
    assert!(EMBEDDED_INDEX.contains("measured out from the centre"));
    assert!(!EMBEDDED_INDEX.contains("strength_total"));
    assert!(!EMBEDDED_INDEX.contains("Military strength at entry"));
    assert!(EMBEDDED_INDEX.contains("war-row-label\">Chronology"));
    assert!(EMBEDDED_INDEX.contains("war-row-label\">Losses"));
    assert!(EMBEDDED_INDEX.contains("Peace deal terms"));
    let belligerents = EMBEDDED_INDEX.find("war-row-label\">Belligerents").unwrap();
    let losses = EMBEDDED_INDEX.find("war-row-label\">Losses").unwrap();
    let chronology = EMBEDDED_INDEX.find("war-row-label\">Chronology").unwrap();
    assert!(belligerents < losses && losses < chronology);
    // A belligerent gets one section carrying its whole involvement, so the
    // note is built from that belligerent's intervals rather than from one
    // row per interval, and a second entry reads as a re-entry.
    assert!(EMBEDDED_INDEX.contains("entered ${turn}${interval.entered}"));
    assert!(EMBEDDED_INDEX.contains("re-entered ${turn}${interval.entered}"));
    assert!(
        EMBEDDED_INDEX.contains("peaced out ${notes.length ? \"\" : \"Turn \"}${interval.exited}")
    );
    assert!(EMBEDDED_INDEX.contains("function warMergeParties(parties)"));
    assert!(EMBEDDED_INDEX.contains("function warPartyIntervals(party)"));
    // The bar rules the line under the name it measures, so the name comes
    // first in the row and the bar follows it.
    let belligerent_row = EMBEDDED_INDEX
        .split("function warBelligerentRows(")
        .nth(1)
        .unwrap()
        .split("function nuclearStrikeFor(")
        .next()
        .unwrap();
    let party_name = belligerent_row.find("class=\"war-party-name\"").unwrap();
    let bar = belligerent_row
        .find("class=\"war-belligerent-bar\"")
        .unwrap();
    let note = belligerent_row.find("class=\"war-party-note\"").unwrap();
    assert!(
        party_name < bar && bar < note,
        "the effort bar belongs below the belligerent's name, above its notes"
    );
    // The declarer is named in one word so the label shares the name's
    // line: a two-line name box drops this side's effort bar below its
    // opposite number's, and the bars are what the two columns compare.
    // Asserted against the emitted markup rather than the whole function,
    // so the comment above the template is still free to name the form it
    // replaced -- a bare `contains` over the body matches the prose too.
    assert!(belligerent_row.contains("class=\"war-party-role\">(aggressor)</span>"));
    assert!(!belligerent_row.contains("class=\"war-party-role\">(initial"));
    assert!(
        EMBEDDED_INDEX.contains(".war-party-role {")
            && EMBEDDED_INDEX
                .split(".war-party-role {")
                .nth(1)
                .unwrap()
                .split('}')
                .next()
                .unwrap()
                .contains("white-space: nowrap")
    );
    assert!(belligerent_row.contains("party.player === war.aggressor"));
    // Cities are listed under the belligerent that lost them, said plainly,
    // and ranked capital first then by the population that changed hands.
    assert!(EMBEDDED_INDEX.contains("function warCityLosses(party, war)"));
    assert!(EMBEDDED_INDEX.contains("loss.razed ? \"razed\" : \"conquered\""));
    assert!(EMBEDDED_INDEX.contains("Number(b.capital) - Number(a.capital) || b.pop - a.pop"));
    // The class the ledger is ordered by is reachable on the row, never a
    // banner across it.
    assert!(!EMBEDDED_INDEX.contains("war-loss-category"));
    // Each side's casualties are one column packed from the top, never a
    // shared row per unit kind: a side is a coalition, so a row that put
    // one alliance's Warriors opposite another's invited a head-to-head
    // reading of two civilizations that may never have met in the field.
    assert!(EMBEDDED_INDEX.contains("function warLossSideColumn(side, war)"));
    assert!(!EMBEDDED_INDEX.contains("war-loss-unit-row"));
    assert!(!EMBEDDED_INDEX.contains("war-loss-unit-cell empty"));
    // And a belligerent that lost neither a unit nor a city is left out of
    // the ledger entirely. Belligerents above it is where "who fought" is
    // answered; here the column is spent on what was actually lost.
    assert!(EMBEDDED_INDEX.contains("function warPartyLostAnything(party, war)"));
    assert!(EMBEDDED_INDEX.contains(
        "warParties(war, declarerSide).filter(party => warPartyLostAnything(party, war))"
    ));
    assert!(EMBEDDED_INDEX.contains("No losses"));
    assert!(EMBEDDED_INDEX.contains("No recorded losses"));
    assert!(EMBEDDED_INDEX.contains("sort((a, b) => a.turn - b.turn)"));
    assert!(EMBEDDED_INDEX.contains("built the world's first"));
    assert!(EMBEDDED_INDEX.contains("changed government from"));
    assert!(!EMBEDDED_INDEX.contains("completed its turn"));
    assert!(
        !EMBEDDED_INDEX.contains("civilization${summaries.length === 1 ? \"\" : \"s\"} completed")
    );
    assert!(EMBEDDED_INDEX.contains("id=\"strategysec\""));
    // AI strategy is no longer withheld from the omniscient spectator.
    // It was, for as long as the panel could only ever speak for `state.me`
    // and above the world there is no single "me"; it now names the
    // civilization it is speaking for, so the one view that can read every
    // plan is the last one that should hide it.
    assert!(
        EMBEDDED_INDEX
            .contains("document.getElementById(\"strategysec\").style.display = \"block\";"),
        "the active strategy panel is shown in every view"
    );
    assert!(!EMBEDDED_INDEX
        .contains("document.getElementById(\"strategysec\").style.display = fullMapSpectator"));
    assert!(EMBEDDED_INDEX
        .contains("if (!fullMapSpectator && !watchingBattlefield() && (SPEC || govs.length"));
    assert!(EMBEDDED_INDEX.contains(".sort((a, b) => b.score - a.score || a.id - b.id)"));
    assert!(EMBEDDED_INDEX.contains(
        "class=\"diplomacy-rank\" data-hud-col=\"rank\" title=\"Score rank ${rank}\">#${rank}"
    ));
    // The sidebar sits left of the map. Match the declaration rather than
    // its formatting, so restyling the block cannot fail the rule.
    let side_rule = EMBEDDED_INDEX
        .split_once("#side {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .unwrap_or_default();
    assert!(side_rule.contains("order: -1"));
    assert!(EMBEDDED_INDEX.contains("<strong>${reportedTurn()}</strong>"));
    assert!(!EMBEDDED_INDEX.contains("${state.turn}/${maxTurns}"));
}

/// The deck opens like a game menu (operator 2026-12-02: "transform the
/// left panel into being more like opening a menu. all the other
/// categories should disappear. we can have a back button to the left of
/// the title, which brings back to the opening screen"). With every section
/// closed the labels are the list; opening one leaves it alone in the deck,
/// and an arrow before its title closes it again.
#[test]
fn an_open_deck_section_stands_alone_with_a_way_back() {
    // The rest of the menu steps out while a section is open. AI strategy
    // and Government are shown with an inline `display: block`, so only an
    // `!important` rule takes them out.
    assert!(EMBEDDED_INDEX.contains(
        "#side:not(.deck-open-unshown) .side-scroll:has(> .sidebar-section[open]) > \
             .sidebar-section:not([open]) { display: none !important; }"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "#side:not(.deck-open-unshown) .side-scroll:has(> .sidebar-section[open]) > \
             #map-search { display: none; }"
    ));
    // The back arrow leads the open label and replaces its chevron. It is a
    // button of its own, so a click on it does not reach the <summary>; it
    // closes the section itself.
    assert!(EMBEDDED_INDEX.contains(".section-back { display: none; }"));
    assert!(EMBEDDED_INDEX.contains(".sidebar-section[open] > .section-label > .section-back {"));
    assert!(EMBEDDED_INDEX
        .contains(".sidebar-section[open] > .section-label .section-chevron { display: none; }"));
    assert!(EMBEDDED_APP_JS.contains("function addSidebarSectionBack(section) {"));
    assert!(EMBEDDED_APP_JS.contains("back.setAttribute(\"aria-label\", \"Back to the menu\");"));
    assert!(EMBEDDED_APP_JS.contains(
        "    event.preventDefault();\n    event.stopPropagation();\n    section.open = false;"
    ));
    assert!(EMBEDDED_APP_JS.contains("label.prepend(back);"));
    assert!(EMBEDDED_APP_JS.contains(
        "if (section.classList.contains(\"sidebar-section\")) addSidebarSectionBack(section);"
    ));
    // Going in or back out starts the deck's new page at its top.
    assert!(EMBEDDED_APP_JS.contains(
        "if (section.open || !document.querySelector(`${SIDEBAR_SECTIONS}[open]`)) scroller.scrollTop = 0;"
    ));
    // When the game stops showing the open section — Government for a
    // full-map spectator — the menu comes back instead of an empty deck,
    // and the reader's choice stays open for when the section returns.
    assert!(EMBEDDED_APP_JS.contains(
        "side.classList.toggle(\"deck-open-unshown\", !!openSection && !openSection.getClientRects().length);"
    ));
}

/// The deck's six labels are its menu, and a menu is only a menu while it
/// is on screen. Opening a long section — Game setup is nine hundred
/// pixels of form — used to carry every label below it out of the deck, so
/// reaching the war log meant scrolling back through a form nobody was
/// reading. The labels stick instead: the ones above the open section pile
/// under the command card, the ones below it pile on the deck's lower
/// edge, and the open section scrolls through the window between them.
///
/// The one box that must not stick is the open section itself. Pinned, a
/// section taller than the window would hold its own tail below the fold
/// with no way to scroll to it; its label sticks inside it instead.
#[test]
fn the_deck_menu_holds_its_place_while_a_section_scrolls() {
    assert!(EMBEDDED_INDEX.contains(
        "#side.deck-stops .sidebar-section:not([open]) {\n    position: sticky; z-index: 2; \
             top: var(--stop-top); bottom: var(--stop-bottom);"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "#side.deck-stops .sidebar-section[open] > .section-label {\n    \
             position: sticky; z-index: 2; top: var(--stop-top);\n  }"
    ));
    assert!(
        !EMBEDDED_INDEX.contains("#side.deck-stops .sidebar-section {"),
        "a section that sticks while it is open puts its own tail out of reach"
    );
    // A scripted open — a notification sending a reader to Government —
    // scrolls to its section, and `scrollIntoView` does not know a stack
    // is holding the scroller's edges. The stops are the insets to keep
    // clear, and the section already carries them.
    assert!(EMBEDDED_INDEX.contains(
        "#side.deck-stops .sidebar-section[open] {\n    scroll-margin-top: var(--stop-top); \
             scroll-margin-bottom: var(--stop-bottom);\n  }"
    ));
    // The seams are painted, or the section scrolling through the gap
    // between two stuck labels reads as a rendering fault. One gap, named
    // once: the script publishes it and the stylesheet spreads by it.
    assert!(EMBEDDED_INDEX.contains(
        "background: var(--deck-band); box-shadow: 0 0 0 var(--stop-gap) var(--deck-band);"
    ));
    assert_eq!(
        EMBEDDED_INDEX.matches("--deck-band: #").count(),
        2,
        "the deck's ground is a palette value, stated once per palette"
    );
    assert!(EMBEDDED_APP_JS
        .contains("side.style.setProperty(\"--stop-gap\", `${SECTION_STOP_GAP}px`);"));
    // Every term in the stack moves — the command card is one height for a
    // spectator and another for a player holding the seat, Government and
    // the two logs join and leave with the game being shown, and the
    // labels are sized by the deck's type setting — so the stops are
    // measured in the page rather than written down here.
    assert!(EMBEDDED_APP_JS.contains("function syncSectionStops()"));
    assert!(EMBEDDED_APP_JS.contains(".filter(section => section.getClientRects().length)"));
    assert!(EMBEDDED_APP_JS.contains(
        "const top = (card ? card.getBoundingClientRect().height : 0) + SECTION_STOP_GAP;"
    ));
    assert!(EMBEDDED_APP_JS
        .contains("section.style.setProperty(\"--stop-top\", `${Math.round(above)}px`);"));
    assert!(EMBEDDED_APP_JS
        .contains("section.style.setProperty(\"--stop-bottom\", `${Math.round(below)}px`);"));
    // A deck too short to hold the stack and still leave a window worth
    // reading scrolls its menu the way it always did: a menu covering the
    // section it points at would be the worse of the two.
    assert!(EMBEDDED_APP_JS.contains("const SECTION_STOP_MIN_WINDOW = 140;"));
    assert!(EMBEDDED_APP_JS.contains("const room = scroller.clientHeight - top - stack;"));
    assert!(EMBEDDED_APP_JS
        .contains("side.classList.toggle(\"deck-stops\", room >= SECTION_STOP_MIN_WINDOW);"));
    // The stops are a measurement, so a resized deck, a swapped command
    // card and a section joining or leaving the menu all retake them. The
    // retake waits for the next frame so writing a stop inside the
    // observer's own callback cannot feed itself.
    assert!(EMBEDDED_APP_JS.contains("const observer = new ResizeObserver(scheduleSectionStops);"));
    assert!(EMBEDDED_APP_JS.contains("observer.observe(scroller);"));
    assert!(EMBEDDED_APP_JS.contains(
        "for (const label of document.querySelectorAll(`${SIDEBAR_SECTIONS} > .section-label`)) {"
    ));
    assert!(
        EMBEDDED_APP_JS.contains("requestAnimationFrame(() => {\n    sectionStopsPending = false;")
    );
    assert!(EMBEDDED_APP_JS.contains("watchSectionStops();"));
    // Nothing shows above the command card. The scroller reserved twelve
    // pixels over it, and a sticky box cannot rise above its own content
    // box, so the section scrolled through the slit that left — under the
    // card's rounded corners, and unmistakable once the labels below it
    // stopped moving. The card carries those pixels as its own margin.
    assert!(EMBEDDED_INDEX.contains(
        "flex: 1; min-height: 0; padding: 0 11px max(10px, env(safe-area-inset-bottom));\n    overflow-y: auto;"
    ));
    assert!(EMBEDDED_INDEX.contains("flex: 0 0 auto; margin: 12px 0 10px; padding: 7px;"));
}

/// The first world a civvis.ai visitor ever waits on is the stock one: six
/// majors on a Small Continents planet, sized by the shipped table, with a
/// hot equator and cold poles, spectated, at Online speed, one seat at a
/// time (operator, 2026-12-06: "change civvis.ai default to 6p continents
/// planet map"). The browser build's
/// `wasm::opening_params` is this function with the page's seed, so the
/// contract is tested here, where the suite actually runs.
#[test]
fn the_stock_opening_world_is_six_civilizations_on_a_continents_planet() {
    let params = stock_opening_params(7);
    let size = MapSize::for_players(params.num_players);

    assert_eq!(params.num_players, 6);
    assert_eq!(size.id, "small");
    assert_eq!(params.map_script, MapScript::Continents);
    assert_eq!(params.map_topology, MapTopology::Planet);
    assert_eq!(params.map_poles, MapPoles::Poles);
    assert!(params.map_poles.has_poles());
    assert_eq!(
        (params.width, params.height),
        size.dimensions(MapTopology::Planet)
    );
    assert_eq!(params.num_city_states, size.default_city_states);
    assert_eq!(params.game_speed, GameSpeed::Online);
    assert!(params.spectate);
    assert_eq!(params.turn_structure, TurnStructure::Sequential);
    assert_eq!(params.mercy_rule, None);
    assert_eq!(params.seed, 7);
}

/// civvis.ai opens at Max Speed without a desktop build moving: the choice
/// is the viewer's, gated to the hosts that serve the published site, and it
/// never reaches `localStorage`, so a pace somebody picked by hand still wins.
/// The markup's own Max is what a desktop page shows before its server
/// reports in, and since 2026-11-15 a server opens at Max too.
#[test]
fn the_published_site_opens_at_max_speed_as_a_soft_choice() {
    assert!(EMBEDDED_INDEX.contains(
        "window.CIVVIS_PUBLISHED_SITE = /(^|\\.)civvis\\.ai$|\\.pages\\.dev$/.test(location.hostname);"
    ));
    assert!(EMBEDDED_INDEX.contains("const PUBLISHED_SITE_PACE_MS = 0;"));
    assert!(
        EMBEDDED_INDEX.contains(": window.CIVVIS_PUBLISHED_SITE ? PUBLISHED_SITE_PACE_MS : null;")
    );
    assert!(EMBEDDED_INDEX.contains("<option value=\"0\" selected>Max</option>"));
    assert_eq!(
        EMBEDDED_INDEX
            .matches("localStorage.setItem(PACE_KEY")
            .count(),
        1,
        "only a hand-picked pace is remembered"
    );
}

/// The control is Max Speed (operator 2026-11-15): a cap, Max first and
/// unpaced, then 10, 5, 2 and 1 turns a second. Below one turn a second a
/// rate is a fraction nobody reads at a glance, so those caps are named the
/// other way up, in seconds a turn: 2, 5 and 10 (operator 2026-12-22: "lets
/// add a 10turns/s speed. and lets convert turns/s < 1 to s/turn. so 2, 5,
/// 10"). Each value is the whole-turn budget in milliseconds the server
/// already takes, so a pace remembered under the old names keeps its meaning.
#[test]
fn max_speed_offers_turns_per_second_caps() {
    assert!(EMBEDDED_INDEX.contains("<div class=\"speed-row\"><span>Max Speed</span>"));
    let ladder = concat!(
        "<option value=\"0\" selected>Max</option>\n",
        "              <option value=\"100\">10 turns/s</option>\n",
        "              <option value=\"200\">5 turns/s</option>\n",
        "              <option value=\"500\">2 turns/s</option>\n",
        "              <option value=\"1000\">1 turn/s</option>\n",
        "              <option value=\"2000\">2 s/turn</option>\n",
        "              <option value=\"5000\">5 s/turn</option>\n",
        "              <option value=\"10000\">10 s/turn</option>\n",
        "            </select>",
    );
    assert!(
        EMBEDDED_INDEX.contains(ladder),
        "the Max Speed ladder moved"
    );
    assert!(EMBEDDED_INDEX.contains("<span>Max Speed:</span>${watchPaceValue}"));
    assert!(!EMBEDDED_INDEX.contains(">Lightning</option>"));
    assert!(!EMBEDDED_INDEX.contains(">Blitz</option>"));
}

/// The product is hard-committed to sequential turns: the stock world
/// rolls sequential, and taking a seat in it stays sequential.
#[test]
fn taking_a_seat_in_the_stock_world_still_plays_sequentially() {
    let stock = stock_opening_params(0);
    assert_eq!(stock.turn_structure, TurnStructure::Sequential);

    let seated = new_game_params(&stock, &json!({"spectate": false}));
    assert!(!seated.spectate);
    assert_eq!(seated.turn_structure, TurnStructure::Sequential);
}

/// `/rules` publishes the stock opening setup in the same vocabulary the
/// staged `next_game_settings` uses, minus the seed — a description of
/// the stock world, not a particular roll of it, and nothing the lobby
/// would prefill its seed input from.
#[test]
fn the_published_default_setup_is_the_stock_opening_world() {
    let setup = default_setup_json();
    let expected = simulation_settings(&stock_opening_params(0));

    assert!(setup.get("seed").is_none(), "{setup}");
    for (key, value) in expected.as_object().unwrap() {
        if key == "seed" {
            continue;
        }
        assert_eq!(setup.get(key), Some(value), "default_setup.{key}");
    }
    // The lobby stamps its controls from the published setup rather than
    // repeating the stock world's values in its own code.
    assert!(EMBEDDED_INDEX.contains("const stockSetup = RULES.default_setup || {};"));
    assert!(EMBEDDED_INDEX.contains("const stockPlayers = String(stockSetup.players);"));
    assert!(
        EMBEDDED_INDEX.contains("else if (offered(stockSetup.map)) maps.value = stockSetup.map;")
    );
    assert!(EMBEDDED_INDEX
        .contains("if ([...speeds.options].some(option => option.value === stockSetup.speed))"));
    assert_eq!(setup["mercy_rule"], Value::Null);
    assert!(EMBEDDED_INDEX.contains(
        "setMercySelect(document.getElementById(\"mercyrule\"), stockSetup.mercy_rule);"
    ));
}

/// The markup's own `selected` attributes must describe the same world
/// the engine publishes, or the panel would flash one default before
/// `/rules` stamps the other. Each lobby select's marked option — or its
/// first option, for a select that marks none — is read out of the page
/// and compared against the stock opening setup.
#[test]
fn the_lobby_markup_agrees_with_the_stock_opening_setup() {
    let marked_default = |select_id: &str| {
        let at = EMBEDDED_INDEX
            .find(&format!("id=\"{select_id}\""))
            .unwrap_or_else(|| panic!("browser setup is missing the {select_id} select"));
        let tail = &EMBEDDED_INDEX[at..];
        let body = &tail[..tail.find("</select>").expect("unterminated select")];
        // The value attribute closest before the `selected` mark — or,
        // for a select that marks nothing, before the first option's own
        // closing bracket, because an unmarked select opens on its first
        // option.
        let anchor = body.find(" selected").unwrap_or_else(|| {
            let first = body.find("<option").expect("empty select");
            first + body[first..].find('>').expect("unterminated option")
        });
        let start = body[..anchor]
            .rfind("value=\"")
            .expect("option without a value")
            + 7;
        body[start..start + body[start..].find('"').expect("unterminated value")].to_string()
    };

    let setup = default_setup_json();
    let text = |key: &str| setup[key].as_str().unwrap().to_string();
    for (select_id, stock) in [
        ("np", setup["players"].to_string()),
        ("maptype", text("map")),
        ("mapshape", text("shape")),
        ("mappoles", text("poles")),
        ("gamespeed", text("speed")),
        ("startera", text("start_era")),
        ("futureera", text("future_era")),
        ("baseruleset", text("base_ruleset")),
        ("leaderpool", text("leader_pool")),
    ] {
        assert_eq!(
            marked_default(select_id),
            stock,
            "the {select_id} select's markup default drifted from the stock opening setup"
        );
    }
    assert_eq!(setup["mercy_rule"], Value::Null);
    assert_eq!(marked_default("mercyrule"), "");
}

#[test]
fn browser_keeps_the_resizable_command_deck_anchored_and_the_player_hud_clear() {
    // The deck's normal desktop declaration remains the first flex track,
    // while the added seam changes only its width/flex basis. This prevents
    // a resize gesture from becoming a draggable panel.
    assert!(EMBEDDED_INDEX.contains(
        "order: -1; width: clamp(220px, 18vw, 332px); min-width: clamp(220px, 18vw, 332px);"
    ));
    assert!(EMBEDDED_INDEX.contains("flex: 0 0 clamp(220px, 18vw, 332px);"));
    assert!(EMBEDDED_INDEX.contains("id=\"side-resize-handle\" type=\"button\" role=\"separator\""));
    assert!(EMBEDDED_INDEX.contains("Resize the command deck from its right edge"));
    assert!(
        EMBEDDED_INDEX.contains("const SIDEBAR_WIDTH_STORAGE_KEY = \"civvis-sidebar-width-v1\";")
    );
    assert!(EMBEDDED_INDEX.contains("function setSidebarWidth(width, persist = false)"));
    assert!(EMBEDDED_INDEX.contains("sidebarDeck.classList.add(\"sidebar-width-custom\")"));
    assert!(EMBEDDED_INDEX.contains("function resetSidebarWidth()"));

    // On desktop the flex sibling leaves no overlap; in the compact fixed
    // arrangement the same live rectangle supplies the HUD's safe left
    // anchor. A narrowed map also receives the same full-width HUD topology
    // as a naturally narrow viewport.
    assert!(EMBEDDED_INDEX.contains("function playerHudSidebarInset()"));
    assert!(EMBEDDED_INDEX.contains("area.style.setProperty(\"--player-hud-left\", `${inset}px`);"));
    assert!(EMBEDDED_INDEX.contains("left: max(var(--panel-edge), var(--player-hud-left, 0px));"));
    assert!(EMBEDDED_INDEX.contains(
        "area.classList.toggle(\"player-hud-compact\", width <= PLAYER_HUD_COMPACT_WIDTH);"
    ));
    assert!(EMBEDDED_INDEX.contains("#maparea.player-hud-compact #playerhud"));
    assert!(EMBEDDED_INDEX.contains("avoidsSidebar:true}"));
    assert!(EMBEDDED_INDEX.contains("function hudWidgetMinX(config, margin = hudWidgetMargin())"));
}

/// The turn plate's width is the viewer's, through the same seam
/// affordance as the command deck's edge: drag it, nudge it with arrow
/// keys, double-click it back to the responsive default. A wide masthead
/// uses the two-column plate without requiring that gesture, and follows
/// the overlay's live width as the window, victory rail, or overlay edges
/// move. A saved preference stays authoritative and survives a temporary
/// narrow clamp. The seam re-renders with the masthead every frame, so the
/// press must be caught on the permanent #playerhud element.
#[test]
fn browser_lets_the_turn_plate_widen_into_two_columns() {
    for contract in [
        "const TURN_PLATE_WIDTH_STORAGE_KEY = \"civvis-turn-plate-width-v1\";",
        "const TURN_PLATE_MIN_WIDTH = 148;",
        "const TURN_PLATE_SPLIT_WIDTH = 252;",
        "const TURN_PLATE_AUTO_WIDE_HUD_WIDTH = 1500;",
        "const TURN_PLATE_AUTO_WIDE_MAX_WIDTH = 304;",
        "function automaticTurnPlateWidth() {",
        "function syncTurnPlateWidth() {",
        "const desired = turnPlateWidth ?? automaticTurnPlateWidth();",
        "const turnPlateSizeObserver = typeof ResizeObserver === \"function\"",
        "turnPlateSizeObserver?.observe(hud);",
        "function applyTurnPlateWidth(width, persist = true) {",
        "function turnPlateMaxWidth() {",
        "data-turn-plate-seam role=\"separator\"",
        "beginTurnPlateSeamGesture(event);",
        "syncTurnPlateWidth();",
        "grid-template-columns: var(--turn-plate-width, 164px) minmax(0, 1fr);",
        "var(--turn-plate-width, clamp(148px, 33%, 164px))",
        "var(--turn-plate-width, 168px)",
        // Every masthead band reads the seam's property. Five bands once
        // pinned a bare pixel width, and on any laptop-width masthead
        // (1580px and under, or a compact map) the seam dragged a
        // variable nothing read.
        "grid-template-columns: var(--turn-plate-width, 144px) minmax(0, 1fr);",
        "grid-template-columns: var(--turn-plate-width, 140px) minmax(0, 1fr);",
        ".turn-plate-seam {",
        "#playerhud.turn-plate-wide .victory-turn {",
        "#playerhud.turn-plate-wide .turn-settings {",
        "grid-template-columns: repeat(2, minmax(max-content, 1fr)); column-gap: 14px;",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "turn plate width contract is missing: {contract}"
        );
    }
    // No band may pin the plate track without the seam's property, or the
    // seam goes dead in that band. Every first track is a var(...) read.
    for bare in [
        "grid-template-columns: 140px minmax",
        "grid-template-columns: 144px minmax",
        "grid-template-columns: 164px minmax",
        "grid-template-columns: 168px minmax",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(bare),
            "a masthead band pins the plate track without --turn-plate-width: {bare}"
        );
    }
}

/// The turn plate's setup line is the map, a live Civilization VI game's
/// level and the speed, with no labels: "4P Pangaea · Lv 6 · Online"
/// (operator 2026-10-14: "combine the top 2 rows … all one line"). The level
/// is counted on the ruleset's own ladder so "Lv 6" is the verification
/// lane's Emperor; any other world reads "4P Tennis Ball · Standard". The
/// page learns it is beside a live game from the pause poll, which can land
/// between frames, so the masthead redraws when that answer changes.
#[test]
fn browser_names_a_live_games_level_on_the_turn_plate() {
    for piece in [
        "function difficultyLevel(id) {",
        "return {level: spec.order + 1, of: Object.keys(ladder).length, name: spec.name || titleCase(id)};",
        "const liveLevel = livePause.available ? difficultyLevel(state.difficulty) : null;",
        "const setupLine = [mapRowValue, liveLevel && `Lv ${liveLevel.level}`, speedName]\n    .filter(Boolean).join(\" · \");",
        "`<div class=\"turn-setting turn-setup-line\" title=\"${escapeAttr(setupTitle)}\"><b>${escapeAttr(setupLine)}</b></div>` +",
        "#playerhud.turn-plate-wide .turn-setup-line { grid-column: 1 / -1; grid-row: 2; }",
        "if (livePause.available !== wasAvailable && state) drawPlayerHud();",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the plate's setup line is missing {piece}"
        );
    }
    // The two rows it replaced are gone, labels and all.
    for gone in [
        "<span>Map:</span>",
        "<span>Level/Speed:</span>",
        "<span>Game speed:</span>",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the plate still carries a separate {gone} row"
        );
    }
    let rules = crate::rules::Rules::embedded();
    assert_eq!(rules.difficulties.len(), 8);
    assert_eq!(rules.difficulties["emperor"].order + 1, 6);
    assert_eq!(rules.difficulties["immortal"].order + 1, 7);
}

/// The turn box says how the game is being played and whose eyes the map is
/// drawn through (operator 2026-11-15: add a "Mode:" and a "POV:"). Mode is
/// CIVVIS Self-play when every seat is an agent's, CIVVIS Sim Debugger when
/// a person holds one, Firaxis Civ VI Testing beside a mirrored live game
/// (operator, same day: "Change Civ VI to CIVVIS Self-play, Firaxis Civ VI
/// Testing, and CIVVIS Single Player"; then 2026-11-18: "Change single
/// player to 'sim debugger'"). POV is Global for the omniscient
/// spectator and for a debugger game with Reveal on, and Single Player for
/// a played seat or a Watch-as view, whose tooltip names the civilization.
///
/// The two rows open the settings list. Live time and Max Speed stand above
/// the age and the turn counter: they spent an afternoon under the counter
/// and the operator moved them "back above age and turn counter like
/// before". The setup line ("6P Continents · Lv 8 · Online") stands directly
/// under Max Speed (operator 2026-11-24: "these are game settings and so
/// should be more highly visible"), fitted on its own so it keeps its size.
///
/// A short roster's table can end above the box's turn count, so the
/// masthead's automatic height takes the box's measured content down to that
/// count as a floor. The list under it is covered until the box is pulled
/// taller (operator 2026-12-06: four rows "and no more space"); a dragged
/// height is still the viewer's own.
///
/// A tourney's Mode is two lines (operator 2026-11-26: "change mode to (2
/// lines): Tourney 8 /n 17% win rate (46 games, 24% done)"): the lane's label
/// "<name>: <record>" is split at its first ": ", the name on the Mode row and
/// the record on a row of its own under it, fitted on its own across the block
/// and kept out of the block's track, so a long record never draws the other
/// rows smaller or pushes their values off a 140px box.
#[test]
fn browser_turn_plate_names_the_mode_and_the_point_of_view() {
    for piece in [
        "const plateMode = livePause.available && livePause.mode",
        "const [modeName, modeRecord] = (livePause.mode || \"\").split(/: (.+)/);",
        "? [modeName, \"A live Firaxis Civilization VI game in a tournament series:",
        "how far through the series it is.\", modeRecord]",
        "const frameRow = (label, [value, title, record]) =>",
        "(record ? `<div class=\"turn-mode-record\" title=\"${escapeAttr(title)}\"><b>${escapeAttr(record)}</b></div>` : ``);",
        "{selector:\"#playerhud .turn-mode-record\", min:6, max:12, slack:2, parentWidth:true},",
        "contain: inline-size; overflow-x: clip; margin-top: -2px; text-align: left; white-space: nowrap;",
        "#playerhud.turn-plate-wide .turn-mode-record { grid-column: 1 / -1; }",
        "#playerhud.turn-plate-wide .turn-settings { grid-auto-flow: row dense; }",
        "livePause.mode = typeof status.mode === \"string\" && status.mode ? status.mode : null;",
        "? [\"Firaxis Civ VI Testing\", \"A live Firaxis Civilization VI game under test, mirrored here turn by turn.\"]",
        ": SPEC ? [\"CIVVIS Self-play\", \"Every civilization is played by a CIVVIS AI agent. Nobody holds a seat.\"]",
        ": [\"CIVVIS Sim Debugger\", \"You play one civilization. CIVVIS AI agents play the rest.\"];",
        "const platePov = (!SPEC && !state.debug?.reveal) || playerView",
        "? [\"Single Player\", `The world as ${identity.civ || \"one civilization\"} sees it, behind its own fog.`]",
        ": [\"Global\", \"The whole world at once, with no civilization's fog.\"];",
        "frameRow(\"Mode:\", plateMode) + frameRow(\"POV:\", platePov) +\n    fogRow +",
        "`mode ${plateMode[0]}${plateMode[2] ? `, ${plateMode[2]}` : \"\"}; point of view ${platePov[0]}`;",
        // The long Mode name is whole on the narrowest plate at 8px.
        "{selector:\"#playerhud .turn-settings\", min:8, max:12, slack:4},",
        // Max Speed and the setup line are each fitted on their own, and the
        // rule under the setup line closes their section.
        "{selector:\"#playerhud .turn-pace-line\", min:8.5, max:12, slack:4},",
        "{selector:\"#playerhud .turn-setup-line\", min:8, max:12, slack:4},",
        ".has-live-time .turn-setup-line { padding-bottom: 4px; border-bottom: 1px solid #d7b66a24; }",
        "function measureTurnPlateNeed(hud) {",
        "const count = plate?.querySelector(\".turn-count\");",
        "const plateNeed = measureTurnPlateNeed(hud);",
        "if (!HUD_LAYOUT.players) pickPlayerHudHeight();",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the turn box's Mode and POV rows are missing {piece}"
        );
    }
    // Live time, Max Speed, the setup line, age, turn counter, then the list
    // from Mode down.
    let (_, plate) = EMBEDDED_INDEX
        .split_once("function hudTurnPlate() {")
        .expect("the turn plate");
    let (_, markup) = plate
        .split_once("hudFoldButton(\"turnplate\", \"turn box\", \"turn-plate-fold\") +")
        .expect("the plate's markup");
    let order = [
        "<div class=\"turn-live\"",
        "<span>Max Speed:</span>",
        "turn-setup-line",
        "<span class=\"turn-era\">",
        "<span class=\"turn-label\">Turn</span>",
        "frameRow(\"Mode:\", plateMode)",
        "frameRow(\"POV:\", platePov)",
        "rosterRow(\"Civs:\"",
        "rosterRow(\"City states:\"",
    ]
    .map(|part| {
        markup
            .find(part)
            .unwrap_or_else(|| panic!("the plate lost {part}"))
    });
    assert!(
        order.windows(2).all(|pair| pair[0] < pair[1]),
        "the turn box is out of the operator's order: {order:?}"
    );
}

/// Player-row color is reserved for a current war. Friendships and
/// alliances remain available in the row's text and dossier, but must not
/// paint green state frames that compete with the red danger signal. The
/// omniscient spectator uses the public conflict ledger so both sides —
/// including active allied parties — stay red regardless of whose turn it
/// is, while a played or Watch-as view remains relative to that seat — and
/// that seat's own row is red while anyone is at war with it.
#[test]
fn browser_player_rows_use_relationship_color_only_for_active_wars() {
    assert!(!EMBEDDED_INDEX.contains(".diplomacy-card.allied"));
    assert!(!EMBEDDED_INDEX.contains(".diplomacy-card.friend"));
    assert!(!EMBEDDED_INDEX.contains("const relationClass ="));
    assert!(EMBEDDED_INDEX.contains("function activeWarPlayerIds()"));
    assert!(EMBEDDED_INDEX.contains("if (war.ended !== null && war.ended !== undefined) continue;"));
    assert!(EMBEDDED_INDEX.contains(
        "if (party.exited === null || party.exited === undefined) players.add(party.player);"
    ));
    assert!(EMBEDDED_INDEX
        .contains("const activeWarPlayers = SPEC && !Number.isInteger(state.view_player)"));
    assert!(!EMBEDDED_INDEX.contains(
        "const atWar = activeWarPlayers ? activeWarPlayers.has(p.id) : p.at_war_with_me;"
    ));
    // `at_war_with_me` is measured from the viewing seat and is never true of
    // that seat itself, so its own row reads its wars off everyone else's
    // (barbarians excepted: they are at war with everybody). The live Civ VI
    // mirror watches as our seat, and its row stayed unmarked through a war.
    assert!(EMBEDDED_INDEX
        .contains("const viewSeat = Number.isInteger(state.player) ? state.player : null;"));
    assert!(EMBEDDED_INDEX.contains(
        "other.id !== viewSeat && other.alive && !other.is_barbarian && other.at_war_with_me);"
    ));
    assert!(EMBEDDED_INDEX.contains(": p.id === viewSeat ? viewSeatAtWar : p.at_war_with_me;"));
    assert!(EMBEDDED_INDEX.contains(
        "const stateClass = `${atWar ? \"at-war\" : \"\"} ${p.alive ? \"\" : \"dead\"}`;"
    ));
    assert!(EMBEDDED_INDEX.contains(".diplomacy-card.expanded:not(.at-war)"));
    assert!(EMBEDDED_INDEX.contains(".diplomacy-card:hover:not(.at-war)"));
    // A war is not drawn round the row: the row's Watch-as button turns
    // bright red instead, whatever colours the row itself wears.
    assert!(EMBEDDED_INDEX.contains("#playerhud .diplomacy-card.at-war .watch-as-link {"));
    assert!(!EMBEDDED_INDEX.contains("#playerhud .diplomacy-card.jersey-row.at-war"));
    // That button is the standings' only mark of a war, so its column is
    // always on screen (operator, 2026-12-03: "we should always hvae the war
    // col visible so we know if theres a war"): never hidden, never shed for
    // room, and a layout saved with it hidden gets it back. Its Display
    // Settings box stays checked and cannot be unchecked; it still reorders.
    assert!(
        EMBEDDED_INDEX.contains("const PLAYER_HUD_ALWAYS_SHOWN_COLUMNS = new Set([\"watch\"]);")
    );
    assert!(EMBEDDED_INDEX.contains(
        "for (const key of PLAYER_HUD_ALWAYS_SHOWN_COLUMNS) playerHudHiddenColumns.delete(key);"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "(PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.has(column.key) || !playerHudHiddenColumns.has(column.key)));"
    ));
    assert!(EMBEDDED_INDEX.contains("if (PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.has(key)) continue;"));
    assert!(EMBEDDED_INDEX.contains("if (!visible && PLAYER_HUD_ALWAYS_SHOWN_COLUMNS.has(key)) {"));
    assert!(EMBEDDED_INDEX
        .contains("${locked ? \" disabled\" : \"\"}> ${column.label}</label></div>`;"));
    assert!(!EMBEDDED_INDEX
        .split_once("const PLAYER_HUD_SHED_ORDER = [")
        .expect("the shed order")
        .1
        .split_once("];")
        .expect("the end of the shed order")
        .0
        .contains("\"watch\""));
}

/// A defeated civilization all but disappears from the masthead — its row
/// keeps only a faded, greyed-out line — but the one action left on that
/// row still has somewhere to go. A capital survives capture with both
/// `is_capital` and the `original_owner` that founded it (the same pair
/// Domination Victory counts), so the ground an empire began on outlives
/// the empire and the link follows it under whoever took it. Before this
/// the lookup asked only who *owns* a capital, so every eliminated row
/// rendered its link disabled and the map forgot them entirely.
#[test]
fn browser_points_a_defeated_civilizations_empire_link_at_the_capital_it_founded() {
    assert!(EMBEDDED_INDEX.contains("function capitalIndex()"));
    assert!(EMBEDDED_INDEX
        .contains("if (city.owner === city.original_owner) seat.set(city.owner, city);"));
    assert!(EMBEDDED_INDEX.contains(
        "if (!founded.has(city.original_owner)) founded.set(city.original_owner, city);"
    ));
    // Falling order of what is still true: own seat, then a captured
    // capital, then the founding capital in somebody else's hands.
    assert!(EMBEDDED_INDEX.contains(
        "return index.seat.get(pid) || index.held.get(pid) || index.founded.get(pid) || null;"
    ));
    // The row and the click resolve through the same index, so a link that
    // renders enabled can never be a click that does nothing.
    assert!(EMBEDDED_INDEX.contains("const capital = empireCapitalFrom(capitals, p.id);"));
    assert!(EMBEDDED_INDEX.contains("const capital = empireCapital(pid);"));
    assert!(!EMBEDDED_INDEX
        .contains("state.cities.find(city => city.owner === pid && city.is_capital)"));
    // Only a founding capital nobody has ever seen leaves the link dead,
    // which is the one case where there is genuinely nowhere to fly.
    assert!(EMBEDDED_INDEX.contains("${capital ? \"\" : \" disabled\"}"));
    // The jump is not a surprise: the tooltip names the city and says whose
    // hands it is in now.
    assert!(EMBEDDED_INDEX.contains("View ${p.civ}'s first capital, ${capital.name}"));
    assert!(EMBEDDED_INDEX.contains("now held by ${capitalHolder.civ}"));
    // The row itself stays faded. Keeping the link is the whole change;
    // bringing the row back is not.
    assert!(
        EMBEDDED_INDEX.contains(".diplomacy-card.dead { opacity: .42; filter: grayscale(.75); }")
    );
    assert!(EMBEDDED_INDEX.contains("${p.alive ? \"\" : \"dead\"}"));
}

/// The operator intentionally keeps a small, closed action map. These
/// assertions make every added shortcut an explicit product decision.
#[test]
fn browser_key_bindings_match_the_requested_set() {
    for (action, key) in [
        // Civilization VI's own defaults, read out of that game's
        // `InputSettings.json`. The names on the left are Civ 6's action
        // names, so a row that drifts is a row that stopped matching the
        // game this client exists to be playable by.
        ("EndTurn", "1"),
        // Enter is the same action on the key that game's players press.
        ("EndTurnEnter", "Enter"),
        ("FoundCity", "b"),
        ("Fortify", "f"),
        ("FortifyUntilHeal", "h"),
        ("SkipTurn", " "),
        ("Sleep", "z"),
        ("Alert", "v"),
        ("AutoExplore", "e"),
        ("NextUnit", "."),
        ("PrevUnit", ","),
        ("NextCity", "]"),
        ("PrevCity", "["),
        ("ToggleTechTree", "t"),
        ("ToggleCivicsTree", "c"),
        ("ToggleReligion", "l"),
        ("ToggleGreatPeople", "o"),
        ("OpenQDPopup", "d"),
        ("ToggleGovernment", "F7"),
        ("ToggleGovernors", "F10"),
        ("ToggleCityStates", "F2"),
        ("ToggleEspionage", "F3"),
        ("ToggleTradeRoutes", "F4"),
        ("ToggleReports", "F8"),
        ("ToggleRankings", "F1"),
        ("OpenCivilopedia", "F9"),
        ("ToggleYield", "y"),
        ("ToggleGrid", "g"),
        ("ToggleResources", "q"),
        ("ToggleFSMap", "End"),
        ("LensContinent", "2"),
        ("LensAppeal", "3"),
        ("LensSettler", "4"),
        ("LensGovernment", "5"),
        ("LensPolitical", "6"),
        ("LensTourism", "7"),
        ("LensLoyalty", "8"),
        ("LensEmpire", "9"),
        ("LensPower", "0"),
        // This client's own, where Civ 6 has nothing to copy.
        ("NextAction", "n"),
        ("PreviousCity", "ArrowLeft"),
        ("NextCityArrow", "ArrowRight"),
    ] {
        let row = format!("{{id: \"{action}\", key: \"{key}\"");
        assert!(
            EMBEDDED_INDEX.contains(&row),
            "required {action} is missing from the {key} shortcut"
        );
    }
    // The two chords that game puts Shift on, and nothing else may.
    assert!(EMBEDDED_INDEX.contains("{id: \"EndTurnAnyway\", key: \"1\", shift: true"));
    assert!(EMBEDDED_INDEX.contains(
        "{id: \"EndTurnAnywayEnter\", key: \"Enter\", shift: true, run: () => advanceTurn(true)},"
    ));
    assert!(EMBEDDED_INDEX
        .contains("{id: \"EndTurnEnter\", key: \"Enter\", run: () => advanceTurn(false)},"));
    assert!(EMBEDDED_INDEX.contains("{id: \"AddMapTack\", key: \"a\", shift: true"));
    // `A` is Attack in Civ 6 and this client attacks by pointing, so it
    // carries no order of its own — it was Alert here until this table
    // was reconciled with the game's, and must not quietly become one
    // again.
    assert!(!EMBEDDED_INDEX.contains("{id: \"Alert\", key: \"a\""));
    // Tab is how somebody navigating by keyboard reaches every control on
    // the page. The board does not take it.
    assert!(!EMBEDDED_INDEX.contains("key: \"Tab\""));
    // Neither do the four the browser owns.
    for taken in ["\"F5\"", "\"F6\"", "\"F11\"", "\"F12\""] {
        assert!(
            !EMBEDDED_INDEX.contains(&format!("key: {taken}")),
            "the browser owns {taken}"
        );
    }
    let shortcuts = EMBEDDED_INDEX
        .split_once("const CIVVIS_SHORTCUTS = [")
        .and_then(|(_, tail)| {
            tail.split_once("];\n// One lookup per key")
                .map(|(rows, _)| rows)
        })
        .expect("the closed shortcut table");
    assert_eq!(shortcuts.matches("{id: \"").count(), 46);
    assert!(!EMBEDDED_INDEX.contains("const CIV6_BINDINGS = ["));
    assert!(!EMBEDDED_INDEX.contains("let altTap"));
    // Everything that needs a seat is withheld from a spectator, and
    // everything that only describes the picture is not.
    for (action, spectator) in [
        ("EndTurn", false),
        ("Fortify", false),
        ("SkipTurn", false),
        ("ToggleTechTree", false),
        ("ToggleGovernment", false),
        ("ToggleYield", true),
        ("LensSettler", true),
        ("ToggleFSMap", true),
        ("ToggleRankings", true),
        ("OpenCivilopedia", true),
    ] {
        let row = shortcuts
            .split_once(&format!("{{id: \"{action}\","))
            .expect("the row")
            .1
            .split_once("},")
            .expect("the row's end")
            .0;
        assert_eq!(
            row.contains("spectator: true"),
            spectator,
            "{action} is on the wrong side of the seat"
        );
    }
    // The legend in the deck is the same map, one row per binding.
    let legend = EMBEDDED_INDEX
        .split_once("<span>Keyboard shortcuts</span>")
        .and_then(|(_, tail)| tail.split_once("</details>").map(|(panel, _)| panel))
        .expect("the keyboard shortcut legend");
    assert_eq!(legend.matches("<kbd>").count(), 48);
    assert_eq!(EMBEDDED_INDEX.matches("<kbd>").count(), 48);
    assert!(legend.contains("<span><kbd>Shift</kbd><kbd>A</kbd>Add a map tack</span>"));
    assert!(legend.contains("<span><kbd>Enter</kbd><kbd>1</kbd>End turn · next blocker</span>"));
    assert!(legend.contains("<span><kbd>Shift</kbd><kbd>Enter</kbd>End turn anyway</span>"));
    assert!(EMBEDDED_INDEX.contains(
        "return myCities().slice().sort((left, right) => Number(left.id) - Number(right.id));"
    ));
    assert!(EMBEDDED_INDEX.contains("? cities.find(city => city.is_capital) || cities[0]"));
    assert!(EMBEDDED_INDEX.contains(": cities[cities.length - 1];"));

    // Movement: a left click only selects, a left drag pans, a secondary
    // press/release moves units, and the middle button centres. This is the
    // event split in Civ 6's shipped WorldInput.lua.
    assert!(!EMBEDDED_INDEX.contains("updateEdgePan"));
    assert!(!EMBEDDED_INDEX.contains("edgepanchk"));
    assert!(!EMBEDDED_INDEX.contains("civvis-edge-pan"));
    assert!(EMBEDDED_INDEX.contains("const MAC_POINTER_PLATFORM = /mac/i.test("));
    assert!(EMBEDDED_INDEX.contains("function isSecondaryMapButton(ev)"));
    assert!(EMBEDDED_INDEX.contains("function issueSelectedUnitOrder(pos)"));
    assert!(EMBEDDED_INDEX.contains("issueSelectedUnitOrder(pos);"));
    assert!(EMBEDDED_INDEX.contains("for (const p of (sel.reachable || [])) hl[key(p)] = 1;"));
    let ordinary_click = EMBEDDED_INDEX
        .split_once("cv.addEventListener(\"click\", ev => {")
        .expect("the map must have an ordinary click handler")
        .1
        .split_once("\nfunction issueSelectedUnitOrder(pos)")
        .expect("the selection handler must end before the movement handler")
        .0;
    assert!(!ordinary_click.contains("move_to"));
    assert!(!ordinary_click.contains("orderTravel("));
    assert!(ordinary_click.contains("const here = state.units.filter"));
    assert!(!EMBEDDED_INDEX.contains("sel = here.find(u => u.moves_left > 0) || here[0]"));
    assert!(EMBEDDED_INDEX.contains("else if (ev.button === 1) {"));
    // macOS Control-click is a platform secondary click; Command belongs to
    // the browser, and never becomes a map binding.
    assert!(EMBEDDED_INDEX.contains("(MAC_POINTER_PLATFORM && ev.button === 0 && ev.ctrlKey)"));
    // Command, Control and Option belong to the browser and never become
    // map bindings. Shift does, for the two chords Civ 6 puts it on and
    // for ending the turn anyway on Enter, so it is matched from its own
    // table rather than refused outright.
    assert!(EMBEDDED_INDEX.contains("if (ev.metaKey || ev.ctrlKey || ev.altKey) return undefined;"));
    assert!(EMBEDDED_INDEX.contains("const table = ev.shiftKey ? SHIFT_KEY_ACTIONS : KEY_ACTIONS;"));
    assert_eq!(EMBEDDED_INDEX.matches("shift: true").count(), 3);
    // Space and Enter belong to whichever control has focus, so a person
    // navigating by keyboard never skips a unit by pressing a button.
    assert!(EMBEDDED_INDEX.contains(
        "if ((ev.key === \" \" || ev.key === \"Enter\") && (tag === \"BUTTON\" || tag === \"A\" ||"
    ));
}

#[test]
fn strategic_units_use_a_complete_civ6_icon_atlas() {
    assert!(EMBEDDED_CIV6_UNIT_FLAGS.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(EMBEDDED_CIV6_UNIT_FLAGS.len() > 50_000);
    assert!(EMBEDDED_INDEX.contains("CIV6_UNIT_ICON_ATLAS.src = \"/assets/civ6-unit-flags.png\""));

    let ids = EMBEDDED_INDEX
        .split("const CIV6_UNIT_ICON_TYPES = [")
        .nth(1)
        .and_then(|tail| tail.split("];\nconst CIV6_UNIT_ICON_INDEX").next())
        .expect("ordered Civilization VI unit icon IDs");
    let rules = crate::rules::Rules::embedded();
    assert_eq!(ids.matches('"').count() / 2, rules.units.len());
    for unit in rules.units.keys() {
        assert!(
            ids.contains(&format!("\"{unit}\"")),
            "unit {unit} has no Civilization VI icon cell"
        );
    }
    // Naming every unit is not enough: `nihang` was named here, and its
    // cell held a duplicate of `warrior_monk`'s picture because the cutter
    // never learned about it. What follows is the rest of that contract --
    // the sheet is the ruleset's roster, in the ruleset's order, and every
    // cell of it has ink.
    let manifest = civ6_unit_glyph_manifest();
    let cut: Vec<&str> = manifest["units"]
        .as_array()
        .expect("the glyph manifest's unit rows")
        .iter()
        .map(|row| row["type"].as_str().expect("a unit id"))
        .collect();
    let roster: Vec<&str> = rules.units.keys().map(|name| name.as_str()).collect();
    assert_eq!(
        cut, roster,
        "the cut sheet is the ruleset's units in the ruleset's order"
    );
    let named: Vec<&str> = ids.split('"').skip(1).step_by(2).collect();
    assert_eq!(
        named, roster,
        "the renderer's roster is the same list in the same order, so a \
             cell index is a unit's place in it"
    );
    for (seat, row) in manifest["units"].as_array().unwrap().iter().enumerate() {
        let unit = row["type"].as_str().unwrap();
        assert_eq!(
            row["index"].as_u64(),
            Some(seat as u64),
            "{unit} does not sit in its own cell"
        );
        assert!(
            row["ink"].as_u64().unwrap_or(0) > 0,
            "{unit} was cut from a blank cell"
        );
        let cell = manifest["cell_size"].as_u64().unwrap();
        let box_ = row["box"].as_array().expect("a measured silhouette");
        let (x, y) = (box_[0].as_u64().unwrap(), box_[1].as_u64().unwrap());
        let (w, h) = (box_[2].as_u64().unwrap(), box_[3].as_u64().unwrap());
        assert!(
            w > 0 && h > 0 && x + w <= cell && y + h <= cell,
            "{unit}'s silhouette does not fit its own cell"
        );
    }

    let renderer = EMBEDDED_INDEX
        .split("function drawUnitPictogram")
        .nth(1)
        .expect("strategic unit pictogram renderer");
    assert!(renderer.contains("const official = civ6UnitIconSprite(type, color)"));
    assert!(renderer.contains("cx.drawImage(official"));
    assert!(!EMBEDDED_INDEX.contains("embarked ? \"galley\""));

    // The cells carry a per-icon margin -- 38 to 64 px of silhouette in the
    // same 64 px cell -- so drawing whole cells at one box size drew the
    // roster at 1.7x apart. Every icon is measured and then drawn from its
    // own silhouette rectangle, which is what makes one requested size mean
    // one size.
    assert!(EMBEDDED_INDEX.contains("function measureCiv6UnitIconBoxes() {"));
    assert!(EMBEDDED_INDEX.contains("function civ6UnitIconBox(type) {"));
    assert!(renderer.contains("const box = civ6UnitIconBox(type)"));
    assert!(renderer.contains("const k = size / Math.max(box.w, box.h)"));
    assert!(renderer.contains("cx.drawImage(official, box.x, box.y, box.w, box.h,"));
    assert!(renderer.contains("x - w / 2, y - h / 2, w, h);"));

    // And one size means one size everywhere: no surface may reintroduce
    // its own multiplier, and none may make the icon grow with the camera
    // the way the retired COMMAND_UNIT_ICON_K did. Every surface asks the
    // one seat routine, which is also what keeps a counter that is not a
    // circle from being a second, separately chosen size.
    assert!(!EMBEDDED_INDEX.contains("COMMAND_UNIT_ICON_K"));
    assert!(EMBEDDED_INDEX.contains("const COMMAND_UNIT_ICON_SHARE = .66;"));
    assert_eq!(
        EMBEDDED_INDEX.matches("COMMAND_UNIT_ICON_SHARE").count(),
        4,
        "the one share is declared once and spent only by the seat \
             routine -- once for the cut flag and once for each retired \
             fallback shape"
    );
    assert_eq!(
        EMBEDDED_INDEX.matches("strategicUnitGlyphSeat(").count(),
        5,
        "the flat map, the globe, the casualty and the production medallion \
             all seat their unit glyph through the one routine"
    );
    assert!(
        EMBEDDED_INDEX.contains("drawUnitPictogram(u.type, seat.x, seat.y, seat.size, tokenInk)")
    );
    assert!(EMBEDDED_INDEX
        .contains("drawUnitPictogram(unit.type, seat.x, seat.y, seat.size, tokenInk)"));
    assert!(
        EMBEDDED_INDEX.contains("drawUnitPictogram(d.type, seat.x, seat.y, seat.size, tokenInk)")
    );
    assert!(EMBEDDED_INDEX
        .contains("drawUnitPictogram(it.unit, seat.x, seat.y, seat.size, \"#f0ead8\")"));

    // Religious units are ordinary units of the map: each has its own
    // Civilization VI cell and rides the same token as everything else.
    for religious in [
        "missionary",
        "apostle",
        "guru",
        "inquisitor",
        "warrior_monk",
    ] {
        assert!(
            rules.units.contains_key(religious),
            "{religious} must be a real unit of the ruleset"
        );
        assert!(
            ids.contains(&format!("\"{religious}\"")),
            "{religious} has no Civilization VI icon cell"
        );
    }
}

/// A repository file, read at test time rather than embedded in the binary.
fn repository_file(path: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// What `tools/civ6_unit_glyphs.py` recorded about the sheet it cut.
fn civ6_unit_glyph_manifest() -> serde_json::Value {
    serde_json::from_str(&repository_file("web/assets/civ6-unit-flags.json"))
        .expect("the unit glyph manifest is JSON")
}

/// FNV-1a, the change detector `rules.rs` already uses for the ruleset.
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The unit glyphs are cut off the installed game, not scraped from an
/// archive of it.
///
/// They were the last CIVVIS art that was not. `tools/civ6_unit_flags.swift`
/// downloaded 89 Civilopedia cards from the Civilization Wiki and recovered
/// the white symbols by subtracting a per-pixel percentile of the set --
/// which worked, and which meant the spectator's unit markers depended on a
/// third party's copy of a file sitting on the same disk. The cards are
/// gone; `tools/civ6_unit_glyphs.py` reads
/// `Base/Platforms/Windows/BLPs/UI/Icons.blp` and its DLC siblings.
///
/// The point of this test is the *chain*: which Civilization VI unit a
/// CIVVIS unit is, which icon that unit's flag asks for, and which cell of
/// which atlas that icon is. A roster written down beside the renderer
/// instead is what put a Warrior Monk's picture on every Nihang.
#[test]
fn the_unit_glyphs_are_cut_from_the_installed_game() {
    let cutter = repository_file("tools/civ6_unit_glyphs.py");
    assert!(
        cutter.contains("import civ6_env as env"),
        "the install is resolved by the one module allowed to look for it"
    );
    assert!(
        cutter.contains("import civ6_unit_flag_plates as blp"),
        "one parser reads the package format, not two"
    );
    assert!(cutter.contains("assets.rglob(\"Icons.blp\")"));
    assert!(cutter.contains("ICON_ATLAS_UNITS"));
    // The scrape is retired, not merely unused: a fallback nothing runs is
    // a fallback nobody notices has rotted.
    assert!(
        !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tools/civ6_unit_flags.swift")
            .exists(),
        "the Civilization Wiki scraper is gone"
    );
    assert!(!EMBEDDED_INDEX.contains("civ6_unit_flags.swift"));

    // The manifest describes the sheet committed beside it and no other.
    let manifest = civ6_unit_glyph_manifest();
    assert_eq!(
        manifest["png_bytes"].as_u64(),
        Some(EMBEDDED_CIV6_UNIT_FLAGS.len() as u64)
    );
    assert_eq!(
        manifest["png_fnv1a64"].as_str(),
        Some(format!("{:#018x}", fnv1a64(EMBEDDED_CIV6_UNIT_FLAGS)).as_str()),
        "the manifest was written for a different atlas than the one here"
    );
    let cell = manifest["cell_size"].as_u64().unwrap();
    let columns = manifest["columns"].as_u64().unwrap();
    let width = u32::from_be_bytes(EMBEDDED_CIV6_UNIT_FLAGS[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(EMBEDDED_CIV6_UNIT_FLAGS[20..24].try_into().unwrap());
    assert_eq!(u64::from(width), columns * cell);
    assert_eq!(u64::from(height), manifest["rows"].as_u64().unwrap() * cell);
    assert!(EMBEDDED_INDEX.contains(&format!(
        "const CIV6_UNIT_ICON_CELL = {cell}, CIV6_UNIT_ICON_COLUMNS = {columns};"
    )));

    // Every Civilization VI name the cut resolved is a name Civilization VI
    // actually ships. `tools/civ6_type_names.py` harvests that list off the
    // install for the live order channel, which learned the hard way that a
    // name the game does not have is discarded in silence.
    let shipped: std::collections::BTreeSet<String> =
        serde_json::from_str(&repository_file("data/civ6_type_names.json"))
            .expect("the harvested Civilization VI type names");
    let rules = crate::rules::Rules::embedded();
    let mut borrowed = 0;
    for row in manifest["units"].as_array().unwrap() {
        let unit = row["type"].as_str().unwrap();
        let kind = row["civ6_type"].as_str().expect("a Civilization VI type");
        assert!(
            shipped.contains(kind),
            "{unit} is cut as {kind}, which Civilization VI does not ship"
        );
        assert!(row["icon"].as_str().unwrap().starts_with("ICON_UNIT_"));
        assert!(row["package"].as_str().unwrap().ends_with("Icons.blp"));
        // A unit with no symbol icon of its own borrows one, and only from
        // the unit the ruleset says it replaces -- never from a default.
        if let Some(stand_in) = row["via"].as_str() {
            borrowed += 1;
            assert_eq!(
                rules.units[unit].replaces.as_deref(),
                Some(stand_in),
                "{unit} borrows {stand_in}'s glyph without replacing it"
            );
        }
    }
    assert_eq!(
        borrowed, 2,
        "Civilization VI defines a symbol icon for every unit of this \
             ruleset but the Oromo Cavalry, which stands on the Courser's, \
             and the Hul'che, which stands on the Archer's"
    );
}

/// The command counter is Civilization VI's own unit flag, not a shape of
/// this viewer's. Both retired shapes -- the circle and the rounded
/// triangle, point *down* -- were invented here; the base game authors
/// eight silhouettes, points its civilian triangle *up*, stands a
/// fortified soldier on a shield and an embarked one on a boat cut. This
/// is the same contract the yield signs already keep: the sheet is cut off
/// the installed game, and every question the counter answers is measured
/// from that one sheet rather than restated beside it.
#[test]
fn a_unit_counter_is_the_base_games_own_flag() {
    assert!(EMBEDDED_CIV6_UNIT_FLAG_PLATES.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(EMBEDDED_CIV6_UNIT_FLAG_PLATES.len() > 5_000);
    // Cut, not imitated, and the cutter says where from.
    let cutter = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/civ6_unit_flag_plates.py"),
    )
    .expect("the flag-plate cutter");
    assert!(cutter.contains("Base/Platforms/Windows/BLPs/UI/InWorld.blp"));
    assert!(
        cutter.contains("import civ6_env as env"),
        "the install is resolved by the one module allowed to look for it"
    );
    assert!(EMBEDDED_INDEX
        .contains("CIV6_FLAG_PLATE_ATLAS.src = \"/assets/civ6-unit-flag-plates.png\""));
    assert!(EMBEDDED_INDEX.contains(
        "const CIV6_FLAG_PLATE_STYLES = [\"base\", \"civilian\", \"naval\", \"support\",\n                                \"trade\", \"religion\", \"fortify\", \"embark\"];"
    ));

    // The sheet really carries those eight styles, in that order, as
    // square cells -- the one fact a re-cut could break silently.
    let cell = usize::from(u32::from_be_bytes(
        EMBEDDED_CIV6_UNIT_FLAG_PLATES[20..24].try_into().unwrap(),
    ) as u16);
    let width =
        u32::from_be_bytes(EMBEDDED_CIV6_UNIT_FLAG_PLATES[16..20].try_into().unwrap()) as usize;
    assert!(cell > 0, "the plate sheet has a height");
    assert_eq!(
        width,
        cell * 8,
        "eight square style cells in one row, {cell}px each"
    );

    // The silhouette is measured off the sheet, once, and everything the
    // counter has to answer comes from that measurement. A hand-kept table
    // of shapes beside it is exactly what this replaces.
    assert!(EMBEDDED_INDEX.contains("function measureCiv6FlagPlates() {"));
    assert!(EMBEDDED_INDEX.contains("CIV6_FLAG_PLATE_ATLAS.onload = () => {"));
    let token = EMBEDDED_INDEX
        .split("function strategicUnitTokenPath(x, y, r, style = null) {")
        .nth(1)
        .and_then(|tail| tail.split("// Paint one whole counter").next())
        .expect("strategic unit counter outline");
    assert!(token.contains("const shape = civ6FlagPlateShape(style);"));
    assert!(token.contains("for (let at = 0; at < shape.outline.length; at++) {"));

    // The tint keeps the flag's authored shading instead of flattening it
    // to the owner's colour, and puts the silhouette's alpha back after.
    let plate = EMBEDDED_INDEX
        .split("function civ6UnitFlagPlate(style, color) {")
        .nth(1)
        .and_then(|tail| tail.split("// The counter's outline").next())
        .expect("flag plate tint");
    assert!(plate.contains("g.globalCompositeOperation = \"multiply\";"));
    assert!(plate.contains("g.globalCompositeOperation = \"destination-in\";"));

    // One counter routine paints the flat map, the globe and the casualty,
    // so no surface can quietly keep drawing a circle.
    assert!(EMBEDDED_INDEX
        .contains("function drawStrategicUnitCounter(x, y, r, style, fill, ink, outline) {"));
    assert_eq!(
        EMBEDDED_INDEX.matches("drawStrategicUnitCounter(").count(),
        4,
        "the flat map, the globe and the casualty all paint the one counter"
    );
    // And the selection ring is still the counter's own outline, not a
    // circle drawn over a flag.
    assert!(EMBEDDED_INDEX.contains("strategicUnitTokenPath(x, y, Math.max(0, rr - 1.2), style);"));
    assert_eq!(
        EMBEDDED_INDEX.matches("strategicUnitTokenPath(").count(),
        4,
        "the counter routine's fill and outline, the selection ring, and \
             the one declaration"
    );

    // Which flag a unit stands on is the ruleset's own answer, so a mod's
    // unit takes the right silhouette without a second roster kept here.
    let style = EMBEDDED_INDEX
        .split("function civ6UnitFlagStyle(unit) {")
        .nth(1)
        .and_then(|tail| tail.split("function measureCiv6FlagPlates").next())
        .expect("unit flag style");
    assert!(style.contains("if (unit.embarked) return \"embark\";"));
    assert!(style.contains("if (unit.fortified) return \"fortify\";"));
    assert!(style.contains("if (spec.class === \"religious\") return \"religion\";"));
    assert!(style.contains("if (spec.class === \"support\") return \"support\";"));
    assert!(style.contains("if (spec.domain === \"sea\") return \"naval\";"));
    assert!(style.contains(
        "if (spec.class === \"civilian\" || spec.class === \"espionage\") return \"civilian\";"
    ));
    assert!(style.contains("return CIVILIAN_UNITS.has(unit.type) ? \"civilian\" : \"base\";"));
    // Those class names have to be the ones the ruleset actually ships, or
    // every unit would silently fall through to the military flag.
    let rules = crate::rules::Rules::embedded();
    for (unit, class) in [
        ("missionary", "religious"),
        ("battering_ram", "support"),
        ("settler", "civilian"),
    ] {
        assert_eq!(
            rules.units.get(unit).map(|spec| spec.class.as_str()),
            Some(class),
            "{unit} must still be class {class} for the flag it stands on"
        );
    }
    assert_eq!(
        rules
            .units
            .get("galley")
            .and_then(|spec| spec.domain.clone()),
        Some("sea".into()),
        "a Galley must still be a sea unit for the naval flag"
    );
    assert!(
        rules.units.contains_key("trader"),
        "the Trade flag is named for a real unit"
    );

    // The retired shapes stay as the pre-load fallback, and only as that.
    assert!(EMBEDDED_INDEX.contains("const CIVILIAN_TOKEN_CORNER = .30;"));
    assert!(token.contains("if (style !== \"civilian\") { cx.arc(x, y, r, 0, 7); return; }"));
    assert!(!EMBEDDED_INDEX.contains("cx.roundRect(x - r, y - h / 2, r * 2, h, h / 2)"));
    assert!(!EMBEDDED_INDEX.contains("CIVILIAN_UNITS.has(u.type);"));

    // A health bar is only ever as wide as the counter is where it sits,
    // so a plundered Trader's bar tightens into the flag's point instead
    // of hanging out over the tile -- now read off the real silhouette.
    assert!(EMBEDDED_INDEX.contains("function strategicUnitCounterHalfWidth(r, dy, style) {"));
    assert!(EMBEDDED_INDEX
        .contains("const room = strategicUnitCounterHalfWidth(r, by + bh + frame - y, style);"));
    assert!(
        EMBEDDED_INDEX.contains("const bw = Math.min(r * 1.28, Math.max(0, room - frame) * 2);")
    );
}

#[test]
fn unit_health_bars_only_label_damage() {
    let renderer = EMBEDDED_INDEX
        .split("function drawStrategicUnitHealth")
        .nth(1)
        .and_then(|tail| tail.split("// Civ 6 hangs a small flag").next())
        .expect("strategic unit health renderer");
    assert!(EMBEDDED_INDEX
        .contains("const CAPTURE_ONLY_CIVILIAN_UNITS = new Set([\"settler\", \"builder\"]);"));
    assert!(EMBEDDED_INDEX.contains("function unitHasHealth(unit) {"));
    assert!(renderer.contains("if (!Number.isFinite(hp)) return;"));
    assert!(renderer.contains("Math.round(hp)"));
    assert!(renderer.contains("health >= 100"));
    assert!(renderer.contains("cx.strokeText(String(health), x, by + bh / 2)"));
    assert!(renderer.contains("cx.fillText(String(health), x, by + bh / 2)"));
    // The selected-unit plaque asks the same question the map does: a unit
    // with health gets a bar and a number, and one that is taken rather
    // than killed says so instead of reading as a unit on full health.
    assert!(EMBEDDED_INDEX.contains("const health = unitHasHealth(u)"));
    assert!(EMBEDDED_INDEX.contains("<span class=\"ubar-health\""));
    assert!(EMBEDDED_INDEX.contains("⚑<b>capturable</b>"));
    assert!(EMBEDDED_INDEX.contains(
        "const unitStatus = unitHasHealth(unit) ? `${fmtYield(unit.hp)} HP` : \"capturable\";"
    ));
    assert_eq!(
        EMBEDDED_INDEX.matches("drawStrategicUnitHealth(").count(),
        3,
        "the shared damage-only health renderer should serve the flat map and globe"
    );
}

#[test]
fn a_game_has_a_start_a_pause_and_its_payoffs() {
    // The moments script ships to every host, and every id the front door binds
    // at load exists: one missing id is a TypeError that loses the whole script.
    assert!(EMBEDDED_APP_MOMENTS_JS.starts_with("\"use strict\";"));
    let served = String::from_utf8(index_with_app_instance(EMBEDDED_INDEX_HTML, 7)).unwrap();
    assert!(served.contains(r#"<script src="/assets/app_moments.js?instance=7"></script>"#));
    // Arena Stats is a script of its own, ahead of the renderer that calls
    // it, and a replaced server hands it out under its own instance like the
    // rest.
    assert!(super::EMBEDDED_APP_ARENA_JS.starts_with("\"use strict\";"));
    let arena = served
        .find(r#"<script src="/assets/app_arena.js?instance=7"></script>"#)
        .expect("the Arena Stats script is served under the instance");
    let renderer = served
        .find(r#"<script src="/assets/app.js?instance=7"></script>"#)
        .expect("the renderer is served under the instance");
    assert!(arena < renderer, "app_arena.js loads before app.js");
    // So are the rockets and the laser stations the renderer launches.
    assert!(super::EMBEDDED_APP_LAUNCHES_JS.starts_with("\"use strict\";"));
    let launches = served
        .find(r#"<script src="/assets/app_launches.js?instance=7"></script>"#)
        .expect("the launches script is served under the instance");
    assert!(launches < renderer, "app_launches.js loads before app.js");
    // And the turn plate's stopwatch, which the renderer starts, stops and
    // paints with its own frames.
    assert!(super::EMBEDDED_APP_CLOCK_JS.starts_with("\"use strict\";"));
    let clock = served
        .find(r#"<script src="/assets/app_clock.js?instance=7"></script>"#)
        .expect("the stopwatch script is served under the instance");
    assert!(clock < renderer, "app_clock.js loads before app.js");
    // And the standings' figures, headings and hover explanations, which the
    // renderer's standings call when they draw.
    assert!(super::EMBEDDED_APP_STANDINGS_JS.starts_with("\"use strict\";"));
    let standings = served
        .find(r#"<script src="/assets/app_standings.js?instance=7"></script>"#)
        .expect("the standings script is served under the instance");
    assert!(standings < renderer, "app_standings.js loads before app.js");
    let camera = served
        .find(r#"<script src="/assets/app_camera.js?instance=7"></script>"#)
        .expect("the camera script is served under the instance");
    assert!(
        camera < renderer,
        "the camera is available on the first frame"
    );
    // A world with flat faces is drawn by the renderer asking this script.
    assert!(super::EMBEDDED_APP_SOLID_JS.starts_with("\"use strict\";"));
    let solid = served
        .find(r#"<script src="/assets/app_solid.js?instance=7"></script>"#)
        .expect("the solid script is served under the instance");
    assert!(solid < renderer, "app_solid.js loads before app.js");
    // And a Möbius strip by asking this one.
    assert!(super::EMBEDDED_APP_MOBIUS_JS.starts_with("\"use strict\";"));
    let mobius = served
        .find(r#"<script src="/assets/app_mobius.js?instance=7"></script>"#)
        .expect("the strip script is served under the instance");
    assert!(mobius < renderer, "app_mobius.js loads before app.js");
    // The debugger/modes bundle is lazy-loaded so the watched front door skips
    // downloading and parsing it, while the native server still stamps its URL.
    assert!(served.contains(r#"data-lazy-script="/assets/app_debugger.js?instance=7""#));
    assert!(!served.contains(r#"<script src="/assets/app_debugger.js"#));
    for id in [
        "moments",
        "fd-pause",
        "fd-resume",
        "fd-save",
        "fd-save-note",
        "fd-settings",
        "fd-sound",
        "fd-sound-label",
        "fd-exit",
        "fd-intro",
        "fd-intro-crest",
        "fd-intro-kicker",
        "fd-intro-leader",
        "fd-intro-ability",
        "fd-intro-goal",
        "fd-intro-go",
    ] {
        assert!(
            EMBEDDED_INDEX_HTML.contains(&format!("id=\"{id}\"")),
            "the page is missing #{id}"
        );
    }
    // Sound is synthesised: the bundle carries no audio, and a muted player
    // never builds a context.
    assert!(EMBEDDED_APP_MOMENTS_JS.contains("if (!soundEnabled) return null;"));
    // An agent holding the seat plays dozens of turns a minute.
    assert!(EMBEDDED_APP_MOMENTS_JS.contains("if (SPEC || autoplaying || debuggerView()) return;"));
    assert!(EMBEDDED_APP_JS.contains("announceMoments(fresh);"));
    // A new game from the menu is a new map: the form refills its seed from the
    // running world, so without this every game was the same one.
    let frontdoor = EMBEDDED_APP_FRONTDOOR_JS
        .split_once("async function fdBegin() {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("fdBegin is a top-level function")
        .0;
    assert!(frontdoor.contains("fdSet(\"mapseed\", \"\");"));
    assert!(frontdoor.contains("await startNewSimulation();"));
    // Escape reaches the game menu last, after everything it used to unwind.
    assert!(EMBEDDED_APP_JS.contains(
        "if (!SPEC && !sel && !selCity && !mapLens && !tackMode && openPauseMenu()) return;"
    ));
}

#[test]
fn a_played_game_reaches_its_lenses_from_the_map() {
    // The lens dock lives in the command deck, which a played game keeps closed.
    assert!(EMBEDDED_INDEX.contains("id=\"lenspicker-toggle\""));
    assert!(EMBEDDED_INDEX.contains("id=\"lens-picker\""));
    assert!(EMBEDDED_INDEX.contains("body.civ6-frame #lenspicker-toggle { display: block; }"));
    // The picker offers what the dock offers, so a lens added there is here too.
    assert!(EMBEDDED_APP_JS.contains("#map-lens-strip [data-map-lens]"));
    // A Settler offers its lens once, and leaves a lens the player chose alone.
    let settler = EMBEDDED_APP_JS
        .split_once("function syncSettlerLens() {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("syncSettlerLens is a top-level function")
        .0;
    assert!(settler.contains("if (unit === settlerLensUnit) return;"));
    assert!(settler.contains("settlerLensOpened = unit !== null && !mapLens;"));
    assert!(EMBEDDED_APP_JS.contains("function drawUbar() {\n  syncSettlerLens();"));
}

#[test]
fn hovering_a_target_forecasts_the_blow_through_every_build() {
    // A route missing from one router is a feature that works everywhere except
    // that build, and the shim only forwards the paths it lists.
    assert!(include_str!("../wasm.rs").contains("(\"POST\", \"/forecast\")"));
    assert!(include_str!("../server.rs").contains("(\"POST\", \"/forecast\")"));
    assert!(include_str!("../../beta/shim.js").contains("\"/forecast\""));
    // Only a strike the seat could order is asked about.
    let client = EMBEDDED_APP_JS
        .split_once("async function showForecastAt(pos) {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("showForecastAt is a top-level function")
        .0;
    assert!(client.contains("const strike = strikeAt(pos);"));
    assert!(client.contains("if (!strike) { hideForecast(); return; }"));
    assert!(EMBEDDED_INDEX.contains("id=\"combat-forecast\""));
}

#[test]
fn a_choice_of_tiles_is_made_on_the_map() {
    // Where a district goes decides what it is worth, and the screen offered
    // coordinates. Both renderers outline the sites, because the default world
    // is a globe and a flat-only pass would reach nobody.
    assert!(!EMBEDDED_APP_JS.contains("`@ ${action.item.pos.join(\",\")}`"));
    assert!(EMBEDDED_APP_JS.contains("`pickSiteFromCity(event,${city.id},${itemId})`"));
    assert!(EMBEDDED_APP_JS.contains("drawSitePicksPlanet(cellByKey, onSheet);"));
    assert!(EMBEDDED_APP_JS.contains("  drawSitePicksFlat();\n"));
    // A click belongs to the picker before anything else reads it, and a turn
    // that opens underneath it ends it rather than leaving stale actions armed.
    assert!(EMBEDDED_APP_JS.contains("if (sitePick) { chooseSite(pos); return; }"));
    assert!(EMBEDDED_APP_JS.contains("loopTurn = state.turn;\n  if (sitePick) endSitePick();"));
    assert!(EMBEDDED_INDEX.contains("id=\"site-pick\""));
}

#[test]
fn a_player_can_find_out_how_to_move() {
    // Right-click was the only way to move, and nothing said so. The unit panel
    // carries the verb, a mouse is told, and a touch screen, which has no right
    // button, orders with the tap.
    assert!(EMBEDDED_APP_JS.contains("onclick='setInterfaceMode(\"move_to\")'>➜ Move</button>"));
    assert!(EMBEDDED_APP_JS.contains("if (mapPointerType === \"touch\") {"));
    assert!(EMBEDDED_APP_JS.contains("\"Right-click to move here\""));
    assert!(EMBEDDED_INDEX.contains("id=\"map-hint\""));
    // A click on your own unit or city stays a selection.
    assert!(
        EMBEDDED_APP_JS.contains("if (sel && !here.length && !ours && unitCanBeOrderedTo(k)) {")
    );
}

#[test]
fn a_phone_keeps_the_map() {
    // A tap arrives as a mouse move too, so a tooltip would open on every tap
    // and sit on the panels the next tap is aimed at.
    assert!(EMBEDDED_APP_JS.contains(
        "function queueTileTip(clientX, clientY) {\n  // A tap arrives as a mouse move too"
    ));
    assert!(EMBEDDED_APP_JS.contains("if (mapPointerType === \"touch\") return;"));
    // The option list goes because the big button still does the next thing.
    assert!(
        EMBEDDED_INDEX.contains("body.civ6-frame #actionoptions, body.civ6-frame .action-eyebrow")
    );
    assert!(EMBEDDED_INDEX.contains("white-space: nowrap; overflow: auto hidden;"));
}

#[test]
fn a_banner_stays_under_an_open_screen() {
    // The full screens start at z-index 14, and the map's panels end at 9.
    assert!(EMBEDDED_INDEX.contains("position: fixed; top: 112px; left: 50%; z-index: 12;"));
}

#[test]
fn city_icons_are_shared_by_flat_globe_and_minimaps() {
    let icon = EMBEDDED_INDEX
        .split("function drawCityIcon")
        .nth(1)
        .and_then(|tail| tail.split("function drawSettlement").next())
        .expect("shared city icon renderer");
    assert!(icon.contains("const base = y + r * .45, wallTop = y + r * .06;"));
    assert!(icon.contains("context.moveTo(x - r * .72, base);"));
    assert!(icon.contains("capital && r >= 2.6"));
    for call in [
        "drawCityIcon(cx, cell.center.x, cell.center.y, r, bannerColor,",
        "drawCityIcon(cx, x, y + cityIconRadius * .16, cityIconRadius,",
        "drawCityIcon(mx2, x, y, cityRadius, cityBannerColor(city.owner),",
        "drawCityIcon(mx2, x, y, citySize * (cityState ? .55 : .62),",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(call),
            "missing city icon path: {call}"
        );
    }
}

#[test]
fn empire_city_names_use_the_light_jersey_lane() {
    assert!(EMBEDDED_INDEX.contains(
        "function cityNameInk(owner, fallback) {\n  return mapLens === \"empire\" ? jerseyLanes(owner)[1] : fallback;\n}"
    ));
    assert!(
        EMBEDDED_INDEX.contains("cityNameInk(city.owner, cityState ? \"#d8ddd9\" : \"#fff4d4\")")
    );
    assert!(EMBEDDED_INDEX.contains("cityNameInk(c.owner, minorPlate ? \"#d8ddd9\" : \"#fff3cf\")"));
}

#[test]
fn undiscovered_ground_is_an_illustrated_fog_safe_chart() {
    assert!(EMBEDDED_HIDDEN_MAP_MONSTERS.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(EMBEDDED_HIDDEN_MAP_MONSTERS.len() > 500_000);
    assert!(EMBEDDED_HIDDEN_MAP_MONSTERS.len() < 2_000_000);
    assert_eq!(
        u32::from_be_bytes(EMBEDDED_HIDDEN_MAP_MONSTERS[16..20].try_into().unwrap()),
        1536
    );
    assert_eq!(
        u32::from_be_bytes(EMBEDDED_HIDDEN_MAP_MONSTERS[20..24].try_into().unwrap()),
        1280
    );
    assert!(EMBEDDED_INDEX
        .contains("HIDDEN_MAP_MONSTER_ATLAS.src = \"/assets/hidden-map-monsters.png\""));
    // It loads when a chart first asks for it, not with the page.
    let ready = EMBEDDED_INDEX
        .split("function hiddenMapMonstersReady() {")
        .nth(1)
        .and_then(|tail| tail.split("return HIDDEN_MAP_MONSTER_ATLAS_READY;").next())
        .expect("the atlas's loader");
    assert!(ready.contains("HIDDEN_MAP_MONSTER_ATLAS.src = "));
    assert_eq!(
        EMBEDDED_INDEX
            .matches("HIDDEN_MAP_MONSTER_ATLAS.src = ")
            .count(),
        1,
        "and nothing else starts the download"
    );
    assert!(
        !EMBEDDED_INDEX.contains("new Image();\nlet FEATURE_ATLAS_READY")
            && !EMBEDDED_INDEX.contains("ENVIRONMENT_FEATURE_ATLAS"),
        "the two atlases nothing draws stay off the page's first download"
    );
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_MONSTER_CELL = 256"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_MONSTER_VARIANTS = 30"));

    let parchment = EMBEDDED_INDEX
        .split("function drawHiddenMapParchment")
        .nth(1)
        .and_then(|tail| tail.split("function drawHiddenMapMonsters").next())
        .expect("continuous hidden-map parchment renderer");
    assert!(parchment.contains("for (const cell of layer.cells) appendHexPath"));
    assert!(parchment.contains("cx.fillStyle = PARCH; cx.fill()"));
    assert!(
        !parchment.contains("PARCH_GRID"),
        "the hidden sheet must not expose a hex grid"
    );
    assert!(
        parchment.contains("hexXYRaw(col - at / 2, at)"),
        "the flat sheet's fibres are laid on the world's rows and columns"
    );

    let monsters = EMBEDDED_INDEX
        .split("function drawHiddenMapMonsters")
        .nth(1)
        .and_then(|tail| tail.split("function drawHiddenMapFrontier").next())
        .expect("hidden-map monster placement");
    assert!(monsters.contains("hiddenMapIsDeep"));
    assert!(monsters.contains("hiddenMapMonsterSeat"));
    assert!(!monsters.contains("strideColumns"));
    assert!(
        !monsters.contains("cam.scale"),
        "zoom must not thin stable tale seats"
    );
    assert!(!monsters.contains("const lod"));
    assert!(monsters.contains("cell.x +"));
    assert!(monsters.contains("cell.y +"));
    assert!(monsters.contains("HIDDEN_MAP_TALE_SIZE_MIN"));
    assert!(monsters.contains("HIDDEN_MAP_TALE_SIZE_RANGE"));
    assert!(monsters.contains("HIDDEN_MAP_MONSTER_VARIANTS"));
    assert!(monsters.contains(".21"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_SCALE = 1.7"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_SPACING_SCALE = .8"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_SIZE_MIN = 10.6 * HIDDEN_MAP_TALE_SCALE"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_SIZE_RANGE = 2.1 * HIDDEN_MAP_TALE_SCALE"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_REACH = S * 9 * HIDDEN_MAP_TALE_SCALE"));

    let seating_radius = EMBEDDED_INDEX
        .split("function hiddenMapMonsterSeatRadius(q, r, seedA, seedB)")
        .nth(1)
        .and_then(|tail| {
            tail.split("function hiddenMapMonsterSeat(q, r, seedA, seedB)")
                .next()
        })
        .expect("scaled hidden-map monster seating radius");
    assert!(seating_radius.contains("HIDDEN_MAP_TALE_SPACING_SCALE *"));

    let seating = EMBEDDED_INDEX
        .split("function hiddenMapMonsterSeat(q, r, seedA, seedB)")
        .nth(1)
        .and_then(|tail| tail.split("function drawHiddenMapMonster").next())
        .expect("minimum-distance hidden-map monster seating");
    assert!(seating.contains("HIDDEN_MAP_TALE_CANDIDATE_RATE"));
    assert!(seating.contains("hiddenMapMonsterSeatRadius"));
    assert!(seating.contains("Math.ceil(HIDDEN_MAP_TALE_SPACING_SCALE *"));
    assert!(seating.contains("HIDDEN_MAP_TALE_MIN_SEPARATION"));
    assert!(seating.contains("HIDDEN_MAP_TALE_SEPARATION_RANGE"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_MIN_SEPARATION = 17"));
    assert!(EMBEDDED_INDEX.contains("HIDDEN_MAP_TALE_SEPARATION_RANGE = 10"));
    assert!(seating.contains("hiddenMapMonsterPriority"));
    assert!(seating.contains("other < priority"));
    let viewport = EMBEDDED_INDEX
        .split("function hiddenMapViewport")
        .nth(1)
        .and_then(|tail| tail.split("function hiddenMapSeedWords").next())
        .expect("hidden-map viewport and stable large-tale margin");
    assert!(viewport.contains("monsterCells"));
    assert!(viewport.contains("HIDDEN_MAP_TALE_REACH"));
    // What is drawn on a chart's unknown paper is carried by the camera that
    // carries the ground. Seated by screen position, a drawing stood still
    // while the known land slid across it.
    let planet_tales = EMBEDDED_INDEX
        .split("function drawPlanetChartMarginalia")
        .nth(1)
        .and_then(|tail| tail.split("function planetChartFibres").next())
        .expect("pre-globe chart marginalia");
    assert!(
        planet_tales.contains("planetProject(seat.cell.center, camera, scale, centerX, centerY)"),
        "a chart drawing is seated on the world"
    );
    assert!(
        planet_tales.contains("const size = seat.size * scale"),
        "a chart drawing zooms with the ground"
    );
    let planet_grain = EMBEDDED_INDEX
        .split("function drawPlanetChartFibres")
        .nth(1)
        .and_then(|tail| {
            tail.split("// The globe's half of the map's animation")
                .next()
        })
        .expect("pre-globe chart paper grain");
    assert!(
        planet_grain.contains("planetProject(point, camera, scale, centerX, centerY)"),
        "the chart's paper grain is seated on the world"
    );
    assert!(
        !planet_grain.contains("MAPH"),
        "the chart's paper grain must not be measured off the window"
    );
    assert!(EMBEDDED_INDEX.contains(
        "drawPlanetChartFibres(camera, scale, centerX, centerY);\n      \
         drawPlanetChartMarginalia(camera, scale, centerX, centerY);"
    ));
    assert!(EMBEDDED_INDEX
        .contains("drawHiddenMapParchment(hiddenMap);\n  drawHiddenMapMonsters(hiddenMap);"));
    assert!(EMBEDDED_INDEX.contains("drawHiddenMapFrontier(tiles);"));
    assert!(EMBEDDED_INDEX.contains("if (camera.chart && !spectator)"));
}

/// Fog of war must not report where the stored map stops. A civilization
/// that has seen eighteen tiles knows eighteen tiles, and the shape of the
/// rectangle they are stored in is not one of the things it knows.
#[test]
fn the_map_edge_is_veiled_until_a_world_has_been_measured() {
    // The veil is the observed civilization's, not the viewer's: a
    // spectator is not exploring anything, and `wentAround` already
    // answers true for one, so the exhibition keeps the whole rectangle.
    assert!(EMBEDDED_INDEX.contains("function mapEdgeVeiled()"));
    assert!(EMBEDDED_INDEX.contains("return !!state && !planetMap() && !wentAround();"));
    // Three to fifteen tiles, per world and per side, so the give is never
    // the same twice and the two sides of one map never agree.
    assert!(EMBEDDED_INDEX.contains("const MAP_VEIL_MIN = 3, MAP_VEIL_MAX = 15;"));
    assert!(EMBEDDED_INDEX.contains("function mapEdgeVeil()"));
    assert!(EMBEDDED_INDEX
        .contains("MAP_VEIL = {left:reach(0), right:reach(1), top:reach(2), bottom:reach(3)};"));

    // The parchment runs past the stored rectangle rather than stopping on
    // it, and it is drawn out to the frame on every side rather than out to
    // the veil, so no zoom and no bearing can find the end of the sheet.
    let hidden = EMBEDDED_INDEX
        .split("function hiddenMapCellAt")
        .nth(1)
        .and_then(|tail| tail.split("function hiddenMapSeedWords").next())
        .expect("hidden-map cell test and viewport");
    assert!(
        hidden.contains("col < 0 || col >= state.map.width) return mapEdgeVeiled();"),
        "ground past the stored rectangle must read as unsurveyed, not as nothing"
    );
    assert!(hidden.contains("const veiled = !open && mapEdgeVeiled();"));
    assert!(
        hidden.contains("const span = open || veiled ? framedHexBounds(12)"),
        "a veiled sheet and its large marginalia are spanned by the frame, not by the map's rectangle"
    );
    assert!(hidden.contains("const [x, y] = open || veiled ? hexXYRaw(q, row) : hexXY(q, row);"));
    // Only one copy of a wrapping world is drawn, so the background either
    // side of it is somewhere nobody has been rather than somewhere that
    // does not exist — which is what closes the same leak at full zoom-out.
    assert!(EMBEDDED_INDEX.contains("function veilDrawsGroundAt(q, r)"));
    assert!(hidden.contains("const test = veiled ? (q, r) => !veilDrawsGroundAt(q, r)"));
    // A canvas compound path costs quadratic time in its own size, so a
    // sheet that covers a whole frame has to be drawn as its rectangle.
    assert!(hidden.contains("return {open, solid:veiled, cells, monsterCells, test};"));
    assert!(
        EMBEDDED_INDEX.contains("if (layer.solid) cx.rect(minX, minY, maxX - minX, maxY - minY);")
    );

    // A camera that stops dead on the last row says the same thing the
    // parchment no longer does, so the veil owns that axis while it lasts.
    assert!(EMBEDDED_INDEX.contains("function mapVeilPanBounds()"));
    let bounds = EMBEDDED_INDEX
        .split("function cameraYBounds")
        .nth(1)
        .and_then(|tail| tail.split("function clampCameraY").next())
        .expect("vertical camera bounds");
    assert!(
        bounds.contains("const veil = mapVeilPanBounds();\n  if (veil?.y) return veil.y;"),
        "the veil must be consulted before the map's own rows frame the camera"
    );
    assert!(EMBEDDED_INDEX.contains("function clampCameraX(x)"));

    // Soft, and bouncy: a drag past the bound is resisted rather than
    // refused, a coast into it stretches and is handed to a spring, and
    // both come home to the bound instead of sailing back over the world.
    assert!(
        EMBEDDED_INDEX.contains("function cameraRubberBand(value, bounds, give = CAMERA_GIVE())")
    );
    assert!(EMBEDDED_INDEX.contains("function holdCameraInBounds(x, y)"));
    assert!(EMBEDDED_INDEX.contains("function handOffCameraBounce()"));
    assert!(EMBEDDED_INDEX.contains("function settleCameraBounce(dt)"));
    assert!(EMBEDDED_INDEX.contains("if (settleCameraBounce(dt)) active = true;"));
    assert!(
        EMBEDDED_INDEX.contains("[cam.x, cam.y] = holdCameraInBounds("),
        "the drag paths must go through the rubber band"
    );

    // And the thumbnail, which is the loudest statement of extent there is.
    let mini = EMBEDDED_INDEX
        .split("function miniBounds()")
        .nth(1)
        .and_then(|tail| tail.split("function miniLayout").next())
        .expect("minimap bounds");
    assert!(mini.contains("if ((!chartIsOpen() && !mapEdgeVeiled()) || !tiles?.length) {"));
}

#[test]
fn browser_draws_one_perimeter_around_each_natural_wonder_footprint() {
    let continuation = EMBEDDED_INDEX
        .split("function naturalWonderContinues")
        .nth(1)
        .and_then(|tail| tail.split("function drawNaturalWonderPerimeters").next())
        .expect("natural wonder adjacency rule");
    assert!(continuation.contains("neighbor.feature === tile.feature"));

    let flat = EMBEDDED_INDEX
        .split("function drawNaturalWonderPerimeters")
        .nth(1)
        .and_then(|tail| tail.split("function drawTileYields").next())
        .expect("flat natural wonder perimeter renderer");
    assert!(flat.contains("if (naturalWonderContinues(tile, neighbor)) continue;"));
    assert!(flat.contains("EDGE_CORNERS[side]"));

    let planet = EMBEDDED_INDEX
        .split("function drawPlanetNaturalWonderPerimeters")
        .nth(1)
        .and_then(|tail| tail.split("function planetFeatureGlyph").next())
        .expect("planet natural wonder perimeter renderer");
    assert!(planet.contains("TMAP.get(cell.nbrs[side])"));
    assert!(planet.contains("if (naturalWonderContinues(tile, neighbor)) continue;"));

    let mini = EMBEDDED_INDEX
        .split("function drawMiniNaturalWonderPerimeters")
        .nth(1)
        .and_then(|tail| tail.split("function drawMini()").next())
        .expect("flat minimap natural wonder perimeter renderer");
    assert!(mini.contains("if (naturalWonderContinues(tile, neighbor)) continue;"));

    let planet_mini = EMBEDDED_INDEX
        .split("function drawPlanetMiniNaturalWonderPerimeters")
        .nth(1)
        .and_then(|tail| tail.split("function drawPlanetMini()").next())
        .expect("planet minimap natural wonder perimeter renderer");
    assert!(planet_mini.contains("TMAP.get(cell.nbrs[side])"));
    assert!(planet_mini.contains("if (naturalWonderContinues(tile, neighbor)) continue;"));

    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawNaturalWonderPerimeters(tiles);")
            .count(),
        1,
        "the flat map must paint the landmark perimeter exactly once"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawPlanetNaturalWonderPerimeters(cells);")
            .count(),
        1,
        "the planet map must paint the landmark perimeter exactly once"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawMiniNaturalWonderPerimeters(tiles, layout);")
            .count(),
        1,
        "the flat minimap must paint the landmark perimeter exactly once"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawPlanetMiniNaturalWonderPerimeters(index.entries, projection);")
            .count(),
        1,
        "the planet minimap must paint the landmark perimeter exactly once"
    );
}

/// The built-wonder art is code-native vector, so it has no resolution of
/// its own and costs no asset bytes; the only fixed thing is the sprite the
/// outline pass rasterises into. Two properties have to hold together, and
/// each breaks the other if changed alone: the raster must match the scale
/// the sprite is drawn at, and the art must still fit the box.
#[test]
fn a_world_wonder_is_rasterised_at_the_scale_it_is_shown_and_still_fits_its_box() {
    let sprite = EMBEDDED_INDEX
        .split("function worldWonderOutlinedSprite")
        .nth(1)
        .and_then(|tail| tail.split("function drawWorldWonder").next())
        .expect("world wonder sprite builder");
    // Keyed by the supersample, so a sprite built for one zoom is never
    // reused at another, and the raster grows with it.
    assert!(sprite.contains("const cacheKey = `${wonder}:${k}:${supersample}`;"));
    assert!(sprite.contains("Math.max(1, Math.round(WORLD_WONDER_SPRITE_SIZE * supersample))"));
    assert!(sprite.contains("artContext.setTransform(supersample, 0, 0, supersample, 0, 0);"));
    // The rings are composited in device pixels, so the outline has to
    // widen with the raster or it thins out as the sprite sharpens.
    assert!(sprite.contains("const offset = distance * supersample;"));

    let draw = EMBEDDED_INDEX
        .split("function drawWorldWonder(")
        .nth(1)
        .and_then(|tail| tail.split("function drawWonder(").next())
        .expect("world wonder draw");
    assert!(draw.contains("worldWonderSupersample(contextDeviceScale(mainContext))"));
    // ⚠ Stating the destination size IS the repair. The two-argument
    // `drawImage` draws at the bitmap's natural size in user space, and the
    // map's user space is scaled by `DPR * cam.scale`, so the sprite was
    // magnified past its own resolution on every Retina panel.
    assert!(draw.contains(
        "mainContext.drawImage(sprite, x - WORLD_WONDER_SPRITE_CENTER,\n\
             \x20                        y - WORLD_WONDER_SPRITE_CENTER,\n\
             \x20                        WORLD_WONDER_SPRITE_SIZE, WORLD_WONDER_SPRITE_SIZE);"
    ));
    // Rasterising bigger costs canvas memory, so the cache is bounded by
    // total pixels rather than growing per wonder per zoom step.
    assert!(EMBEDDED_INDEX.contains("worldWonderSpritePixels > WORLD_WONDER_SPRITE_PIXEL_BUDGET"));
    assert!(EMBEDDED_INDEX.contains("WORLD_WONDER_SPRITE_CACHE.delete(oldest);"));

    // Enlarging the icons spends the margin between the painted art and the
    // edge of that box, and art running over the edge is cropped in
    // silence. Recompute the margin from the shipped constants and the
    // widest reach any painter actually uses, so the next size increase
    // fails here instead of clipping a wonder in the field.
    let literal = |name: &str| -> f64 {
        EMBEDDED_INDEX
            .split(&format!("\nconst {name} = "))
            .nth(1)
            .and_then(|tail| tail.split(';').next())
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or_else(|| panic!("{name} is missing or no longer a plain literal"))
    };
    // `k` is built from the hex size, so this has to read the same one.
    assert!(EMBEDDED_INDEX.contains("const S = 36, SQ3 = Math.sqrt(3);"));
    let size_scale = literal("WORLD_WONDER_SIZE_SCALE");
    let half_box = literal("WORLD_WONDER_SPRITE_SIZE") / 2.0;
    let gold = (literal("WORLD_WONDER_OUTLINE_RADIUS") * size_scale).max(0.8);
    let edge = gold + (literal("WORLD_WONDER_KEYLINE_RADIUS") * size_scale).max(0.5);

    let painters = EMBEDDED_INDEX
        .split("const BUILT_WONDER_PAINTER = {")
        .nth(1)
        .and_then(|tail| tail.split("\n};").next())
        .expect("built wonder painter table");
    let mut reach: f64 = 0.0;
    for (at, _) in painters.match_indices(" * k") {
        let digits: String = painters[..at]
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(value) = digits.chars().rev().collect::<String>().parse::<f64>() {
            reach = reach.max(value);
        }
    }
    assert!(
        reach > 0.0,
        "no painter reach found; the scan needs updating"
    );

    // Map scale is the largest any caller asks for; the badges are smaller.
    let k = (36.0 / 31.0) * 0.72 * size_scale;
    // The painters are anchored six k below the sprite's centre.
    let extent = (6.0 + reach) * k + edge;
    assert!(
        extent < half_box,
        "world wonder art reaches {extent:.1} of the {half_box:.0} it has: raise \
             WORLD_WONDER_SPRITE_SIZE before enlarging the icons again"
    );
}

/// A landmark silhouette identifies the class of the thing on a tile, but
/// viewers need its written name to distinguish the actual world wonder.
/// The label deliberately follows the resource-word convention: it only
/// appears at reading zoom and has terrain-independent outlined ink. It
/// also stays on the wonder's own tile: it sits just under the art, in the
/// band where the hex is still nearly full width, and its lane is the width
/// the hex actually has at the bottom of the type — a measured long name
/// takes smaller type, then a second line, before it is width-bound.
#[test]
fn browser_labels_completed_world_wonders_with_length_aware_type() {
    let label = EMBEDDED_INDEX
        .split("function drawWorldWonderWordLabel")
        .nth(1)
        .and_then(|tail| tail.split("function drawWorldWonderMarker").next())
        .expect("world wonder word label");
    for contract in [
        "const WORLD_WONDER_LABEL_SCALE = RES_WORD_LABEL_SCALE;",
        "const WORLD_WONDER_LABEL_FONT_SIZE = 8.8;",
        "const WORLD_WONDER_LABEL_MIN_FONT_SIZE = 6.4;",
        "const WORLD_WONDER_LABEL_BASELINE = S * YS * .44;",
        "const WORLD_WONDER_LABEL_LINE_PITCH = 6.8;",
        "const WORLD_WONDER_LABEL_MARGIN = 1.6;",
        "function hexWidthAt(dy) {\n  return 2 * SQ3 * Math.max(0, S - Math.max(S / 2, Math.abs(dy) / YS));\n}",
        "function worldWonderLabelLane(lineMiddle, fontSize) {\n  return Math.max(1, hexWidthAt(lineMiddle + fontSize * .5) - 2 * WORLD_WONDER_LABEL_MARGIN);\n}",
        "function worldWonderLabelBreak(label, measure) {",
        "function worldWonderLabelFit(lines, measure) {",
        "size = Math.max(WORLD_WONDER_LABEL_MIN_FONT_SIZE, size);",
        "if (cam.scale < WORLD_WONDER_LABEL_SCALE) return;",
        "const label = titleCase(wonder);",
        "let fit = worldWonderLabelFit([label], measure);",
        "if (twoLines && (twoLines.size > fit.size || twoLines.ease > fit.ease)) fit = twoLines;",
        "const lane = worldWonderLabelLane(middle, fit.size) * scale;",
        "cx.strokeText(line, x, lineY, lane);",
        "cx.fillText(line, x, lineY, lane);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "world wonder word-label contract is missing: {contract}"
        );
    }
    // The lane must be the tile's own width at the type, not a fixed lane
    // wider than the tile: the old two-hex reading lane ran into both
    // neighbours' lower corners and was clipped off on the globe.
    assert!(
        !EMBEDDED_INDEX.contains("WORLD_WONDER_LABEL_MAX_WIDTH"),
        "the wonder name lane is the hex width at the type, not a fixed lane"
    );
    // Under the art and inside the full-width band: the label's centre
    // must lie between the plinth (six k under the centre, plus outline)
    // and the point where a pointy-top hex begins to taper (S * YS / 2).
    let baseline = 36.0 * 0.92 * 0.44;
    assert!(
        baseline > 12.0 && baseline < 36.0 * 0.92 / 2.0 + 2.0,
        "the wonder name sits just under the art, in the tile's wide band; got {baseline:.1}"
    );
    assert!(
        label.contains("cx.strokeStyle = \"rgba(4,8,7,.96)\";"),
        "the wonder name needs the same terrain-independent keyline as a resource label"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            "function drawWorldWonderMarker(wonder, x, y, scale = 1) {\n  drawWorldWonderIcon(wonder, x, y, scale);\n  drawWorldWonderWordLabel(wonder, x, y, scale);\n}"
        ),
        "the icon and its name must stay one normal-map marker"
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("if (t.wonder) drawWorldWonderMarker(t.wonder,")
            .count(),
        2,
        "both the flat and globe strategic maps must label completed world wonders"
    );
}

/// A district, wonder or city built on hills splits the tile with the
/// ground it stands on: the symbol takes the upper three quarters and the
/// hill is seated in the quarter below, where it stays visible under the
/// token instead of behind it. The seated hill is 30% larger than its
/// earlier form and lifted slightly to meet the raised built ground. The
/// split is arithmetic between constants that live apart, so it is
/// recomputed here rather than eyeballed — a hill that drifts up disappears
/// under the token again, and one that drifts down runs out through the
/// hex's closing lower edges.
#[test]
fn a_hill_under_a_built_tile_is_lifted_and_enlarged_in_the_lower_quarter() {
    let literal = |name: &str| -> f64 {
        EMBEDDED_INDEX
            .split(&format!("\nconst {name} = "))
            .nth(1)
            .and_then(|tail| tail.split(';').next())
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or_else(|| panic!("{name} is missing or no longer a plain literal"))
    };
    // The split is expressed against the hex, so it has to be read from the
    // same geometry the renderer uses.
    assert!(EMBEDDED_INDEX.contains("const S = 36, SQ3 = Math.sqrt(3);"));
    assert!(EMBEDDED_INDEX.contains("const DEFAULT_YS = MAP_PROJECTION;"));
    assert!(EMBEDDED_INDEX.contains("const YS = DEFAULT_YS;"));
    assert!(EMBEDDED_INDEX.contains("const HILL_SEATED_SYMBOL_LIFT = S * YS / 4;"));
    assert!(EMBEDDED_INDEX.contains("const HILL_SEATED_BASE_DROP = S * YS * 0.24;"));
    assert!(EMBEDDED_INDEX.contains("const DISTRICT_TOKEN_HALF = S * 0.48;"));
    let hex = 36.0;
    let half = hex * literal("MAP_PROJECTION"); // the tile's half-height
    let lift = half / 4.0;
    let drop = half * 0.24;
    let scale = literal("HILL_SEATED_SCALE");
    let previous_scale = 0.66;
    assert!(
        (scale - previous_scale * 1.30).abs() < 1e-9,
        "seated hill scale {scale:.3} is not 30% larger than {previous_scale:.2}"
    );

    // `drawStrategicHillIcon`'s own numbers: two stroked mounds sitting on
    // the line through the hex's lower outside corners.
    let (hill_width, hill_height) = (1.2, 2.6 * 1.4 * 2.0);
    let unseated_base = half / 2.0;
    let base = unseated_base + drop;
    let top = base - hill_height * scale;

    // The smaller, older hill dropped farther and left a visible blank
    // strip below its district. The larger mark should crest higher while
    // remaining in the tile's lower quarter.
    let previous_top = unseated_base + half * 0.28 - hill_height * previous_scale;
    assert!(
        top < previous_top,
        "seated hill top {top:.2} did not rise above its old {previous_top:.2}"
    );

    let lower_quarter = half / 2.0;
    assert!(
        top >= lower_quarter && base <= half,
        "seated hill spans {top:.2}..{base:.2}, outside the lower quarter \
             {lower_quarter:.2}..{half:.2}"
    );

    // The hex has begun closing toward its bottom vertex by the seated
    // base, so the mound has to have shrunk enough to still fit between the
    // lower edges — the flat map clips to the hex and would cut it square.
    let stroke = 2.4 * scale / 2.0;
    let reach =
        ((7.0 + 6.5) * hill_width * scale + stroke).max((6.0 + 6.5) * hill_width * scale + stroke);
    let hex_half_width_at_base = hex
        * (std::f64::consts::PI / 6.0).cos()
        * (1.0 - (base - unseated_base) / (half - unseated_base));
    assert!(
        reach < hex_half_width_at_base,
        "seated hill reaches {reach:.2} where the hex allows \
             {hex_half_width_at_base:.2}"
    );

    // And the symbol above it has to actually clear it, or the seating
    // bought nothing. The district token is the lowest-reaching of the
    // three; the wonder painters are measured by their own test.
    let token_bottom = hex * 0.48 - lift;
    assert!(
        token_bottom < top,
        "lifted district token reaches {token_bottom:.2}, over a hill \
             topping out at {top:.2}"
    );

    // The wiring: the terrain layer is told which tiles are built on, the
    // seating is a transform about the hill's own base, and the district no
    // longer crests a hill of its own above its rim.
    assert!(EMBEDDED_INDEX.contains("function hillSeatsLow(t, tileKey, cityTiles)"));
    assert!(EMBEDDED_INDEX.contains("&& (t.district || t.wonder || cityTiles?.has(tileKey))"));
    assert!(
        EMBEDDED_INDEX.contains("const cityTiles = new Set(state.cities.map(c => key(c.pos)));")
    );
    assert!(EMBEDDED_INDEX.contains("cx.translate(x, hillBaseY + HILL_SEATED_BASE_DROP);"));
    assert!(EMBEDDED_INDEX.contains("cx.scale(HILL_SEATED_SCALE, HILL_SEATED_SCALE);"));
    assert!(
        !EMBEDDED_INDEX.contains("cx.ellipse(x - 8, y - hy + 3, 8, 7.5, 0, Math.PI, 0);"),
        "the district still crests its own hill above the token's rim"
    );
}

/// Every district color is a literal from Civilization VI's own palette,
/// rather than an approximation or a family fallback. This is intentionally
/// exhaustive: the browser and the rules roster must grow together, and a
/// missing unique district must be visible here instead of turning cream.
/// Harbors alone receive the requested thin GoldMetal keyline because their
/// blue-green fill sits directly on water.
#[test]
fn browser_pins_every_district_to_its_civ_vi_color_and_keys_harbors_in_gold() {
    let expected = [
        ("acropolis", "#af59f5"),
        ("aerodrome", "#901d15"),
        ("aqueduct", "#65872f"),
        ("bath", "#65872f"),
        ("campus", "#44b3ea"),
        ("canal", "#629125"),
        ("city_center", "#8d9ebe"),
        ("commercial_hub", "#cec255"),
        ("copacabana", "#debf56"),
        ("cothon", "#5fa49c"),
        ("dam", "#659725"),
        ("diplomatic_quarter", "#a44dc0"),
        ("encampment", "#bc1616"),
        ("entertainment_complex", "#dcbc4f"),
        ("government_plaza", "#b05ccb"),
        ("hansa", "#d38f3d"),
        ("harbor", "#5fa49c"),
        ("hippodrome", "#dcbb4e"),
        ("holy_site", "#b6c1e3"),
        ("ikanda", "#bc1616"),
        ("industrial_zone", "#d38f3d"),
        ("lavra", "#b6c1e3"),
        ("mbanza", "#689e2b"),
        ("neighborhood", "#689e2b"),
        ("observatory", "#44b3ea"),
        ("oppidum", "#cf8b35"),
        ("preserve", "#90ba37"),
        ("royal_navy_dockyard", "#5fa49c"),
        ("seowon", "#44b3ea"),
        ("spaceport", "#019dda"),
        ("street_carnival", "#dcbc4f"),
        ("suguba", "#cec255"),
        ("thanh", "#bc1616"),
        ("theater_square", "#af59f5"),
        ("water_park", "#debf56"),
    ];
    let rules: serde_json::Value =
        serde_json::from_str(include_str!("../../data/districts.json")).unwrap();
    let districts = rules.as_object().unwrap();
    assert_eq!(
        districts.len(),
        expected.len(),
        "the browser palette no longer covers the rules roster"
    );

    let palette = EMBEDDED_INDEX
        .split_once("const DISTRICT_COLOR = Object.freeze({")
        .unwrap()
        .1
        .split_once("});")
        .unwrap()
        .0;
    assert_eq!(
        palette.matches(":\"#").count(),
        expected.len(),
        "the district palette has a missing or unreviewed extra entry"
    );
    for (district, color) in expected {
        assert!(
            districts.contains_key(district),
            "{district} is not a rules district"
        );
        assert!(
            palette.contains(&format!("{district}:\"{color}\"")),
            "{district} is not pinned to Civ VI color {color}"
        );
    }
    assert!(!EMBEDDED_INDEX.contains("const FAMILY_COLOR"));
    assert!(EMBEDDED_INDEX
        .contains("industrial_zone:\"industry\", hansa:\"industry\", oppidum:\"industry\""));

    assert!(EMBEDDED_INDEX.contains("const HARBOR_DISTRICT_OUTLINE = \"#cbad73\";"));
    assert!(EMBEDDED_INDEX
        .contains("DISTRICT_FAMILY[district] === \"harbor\" ? HARBOR_DISTRICT_OUTLINE : fallback"));
    assert!(EMBEDDED_INDEX.contains(
        "cx.strokeStyle = districtOutlineColor(t.district, \"rgba(13,18,24,.78)\");\n  cx.lineWidth = 1.6;"
    ));
    assert!(EMBEDDED_INDEX
        .contains("cx.strokeStyle = districtOutlineColor(district); cx.lineWidth = 2 * scale;"));
}

/// A finished, undamaged building stands the middle 70% of its district
/// token, with 15% clear above and below. It used to be a stub on the
/// lower half — under a third of the token — which read as a progress meter
/// printed on a counter rather than as a building standing on the ground.
///
/// The span is arithmetic across three constants, so it is recomputed here
/// rather than eyeballed: a bar that grows past the token's rim collides
/// with the outline, and one that drifts off centre stops being "the
/// middle" of anything.
#[test]
fn a_finished_district_building_stands_the_middle_seventy_percent_of_its_token() {
    // Read from the same geometry the renderer uses, and pinned as the
    // expressions rather than as numbers so the relationship between them
    // cannot be quietly replaced by three independent literals.
    assert!(EMBEDDED_INDEX.contains("const S = 36, SQ3 = Math.sqrt(3);"));
    assert!(EMBEDDED_INDEX.contains("const DISTRICT_TOKEN_HALF = S * 0.48;"));
    assert!(EMBEDDED_INDEX.contains("const DISTRICT_BAR_SPAN = 0.70;"));
    assert!(EMBEDDED_INDEX
        .contains("const DISTRICT_BAR_HEIGHT = DISTRICT_TOKEN_HALF * 2 * DISTRICT_BAR_SPAN;"));
    assert!(EMBEDDED_INDEX.contains("const DISTRICT_BAR_BASELINE = DISTRICT_BAR_HEIGHT / 2;"));
    assert!(EMBEDDED_INDEX.contains("const DISTRICT_BAR_SEAT_SPACING = 8.4;"));
    assert!(EMBEDDED_INDEX.contains(
        "const DISTRICT_BAR_SEATS = [-DISTRICT_BAR_SEAT_SPACING, 0, DISTRICT_BAR_SEAT_SPACING];"
    ));
    assert!(EMBEDDED_INDEX.contains("const DISTRICT_BAR_WIDTH = 4.6;"));

    let half: f64 = 36.0 * 0.48; // the token's half-height, 17.28
    let span: f64 = 0.70;
    let height = half * 2.0 * span;
    let baseline = height / 2.0;
    let (top, bottom) = (baseline - height, baseline);

    // The middle 70%: 15% of the token clear at each end, and the same
    // clearance at both, which is what makes it the middle.
    let clear_above = top + half;
    let clear_below = half - bottom;
    assert!(
        (clear_above - clear_below).abs() < 1e-9,
        "the bar is off centre: {clear_above:.2} clear above, {clear_below:.2} below"
    );
    assert!(
        (height / (half * 2.0) - span).abs() < 1e-9,
        "a finished bar stands {:.1}% of the token, not {:.0}%",
        100.0 * height / (half * 2.0),
        100.0 * span
    );
    assert!(
        (clear_above / (half * 2.0) - 0.15).abs() < 1e-9,
        "the top margin is {:.1}% rather than 15%",
        100.0 * clear_above / (half * 2.0)
    );
    // It has to have actually grown. The stub it replaces was 11 tall.
    assert!(
        height > 11.0 * 2.0,
        "the bar is {height:.2}, barely taller than the old stub"
    );

    // And it has to stay inside the counter it stands on, clear of both the
    // 1.6px outline and the corner rounding, which begins at `half * .16`
    // in from each corner.
    let seat_spacing = 8.4;
    let reach = seat_spacing + 4.6 / 2.0;
    let radius = half * 0.16;
    assert!(
        bottom < half - 1.6 && -top < half - 1.6,
        "the bar crosses the token's outline"
    );
    assert!(
        reach < half - radius && bottom < half - radius,
        "the bar's corner at ({reach:.2}, {bottom:.2}) is inside the token's rounding"
    );

    // A pillaged building falls to a third. That was 3.67px — a difference
    // nobody could see — and the whole point of the fall is that it reads
    // as damage, so the taller bar has to make the stub legible too.
    assert!(
        height / 3.0 > 8.0,
        "a pillaged stub is only {:.2} tall",
        height / 3.0
    );

    // The two glyph families that can hold a building — the Dam and the
    // Preserve — draw straight through the band the bars now occupy, in the
    // same ink. At a third of the token the bars passed under a glyph; at
    // 70% a centre bar splits the Preserve's fir in two. So a
    // glyph keeps the middle lane and the bars fill the outer seats first.
    //
    // The Preserve's fir, drawn about `gy = y - 7`: crown at gy - 9.6,
    // trunk foot at gy + 8.9.
    let (glyph_top, glyph_bottom) = (-7.0 - 9.6, -7.0 + 8.9);
    assert!(
        glyph_bottom > top && glyph_top < bottom,
        "the glyph ({glyph_top:.2}..{glyph_bottom:.2}) no longer meets the bars \
             ({top:.2}..{bottom:.2}); the seat order below is dead weight"
    );
    assert!(
        EMBEDDED_INDEX.contains(
            "const DISTRICT_BAR_SEATS_BESIDE_GLYPH = [\n  -DISTRICT_BAR_SEAT_SPACING, DISTRICT_BAR_SEAT_SPACING, 0\n];"
        ),
        "the bars no longer step aside for a glyph"
    );
    assert!(EMBEDDED_INDEX.contains("function districtDrawsGlyph(district)"));
    assert!(EMBEDDED_INDEX
        .contains("function drawDistrictBars(x, y, buildings, ink, besideGlyph = false)"));
    assert!(
        EMBEDDED_INDEX
            .contains("drawDistrictBars(x, y, buildings, ink, districtDrawsGlyph(t.district));"),
        "the bars are not told whether a glyph holds the middle"
    );
    // The centre seat comes last in that order, so it is only reached by a
    // third building — which no glyph family has. Every glyph district's
    // buildings therefore stand clear of it.
    let beside = [-seat_spacing, seat_spacing, 0.0];
    assert_eq!(
        beside[2], 0.0,
        "the glyph's own lane must be the last seat filled"
    );
    for seats in [1usize, 2] {
        assert!(
            beside[..seats]
                .iter()
                .all(|seat: &f64| seat.abs() > 4.6 / 2.0),
            "a building would stand in the glyph's lane at {seats} buildings"
        );
    }
}

/// A selected unit's movement is drawn as the engine's own affordances:
/// the perimeter of everywhere it can end this turn, and a per-edge arrow
/// wherever `reach_steps` says the remaining movement crosses. The client
/// must read the engine's per-edge answer rather than re-derive it — only
/// the engine knows step costs, rivers, and ZOC — and both boundary
/// renderers must be built from positions, not surveyed tiles, so the
/// line keeps reading where the range runs into fog.
#[test]
fn browser_draws_the_selected_units_reach_perimeter_and_edge_arrows() {
    // The engine's directional step list is what both renderers consume.
    assert!(EMBEDDED_INDEX.contains("function selReachEdges()"));
    assert!(EMBEDDED_INDEX.contains("(sel && sel.reach_steps) || []"));
    assert!(EMBEDDED_INDEX.contains("region.add(key(sel.pos));"));

    let flat = EMBEDDED_INDEX
        .split("function drawFlatReachPerimeter")
        .nth(1)
        .and_then(|tail| tail.split("function drawFlatMapSearchHighlights").next())
        .expect("flat reach perimeter and arrow renderers");
    assert!(flat.contains("EDGE_CORNERS[side]"));
    assert!(
        flat.contains("const tile = TMAP.get(regionKey);"),
        "the perimeter tolerates region tiles beyond the surveyed map"
    );
    assert!(flat.contains("drawEdgeArrow(x + dx / 2, y + dy / 2, dx, dy,"));

    let planet = EMBEDDED_INDEX
        .split("function drawPlanetReachOverlay")
        .nth(1)
        .and_then(|tail| tail.split("function planetFeatureGlyph").next())
        .expect("planet reach overlay renderer");
    assert!(planet.contains("cell.nbrs[side]"));
    assert!(
        planet.contains("planetCellGeometry({pos}, camera, scale, centerX, centerY)"),
        "the globe projects region cells the frame does not carry"
    );
    assert!(planet.contains("entry.cell.nbrs.indexOf(key(edge.to))"));

    // One bold boundary, from one painter, so the two maps cannot drift apart.
    assert!(EMBEDDED_INDEX.contains("function paintReachBoundary(segments, addFaces, weight)"));
    assert!(flat.contains("paintReachBoundary(segments, () => {"));
    assert!(planet.contains("paintReachBoundary(segments, () => {"));
    assert_eq!(
        EMBEDDED_INDEX
            .matches("paintReachBoundary(segments, () => {")
            .count(),
        2
    );

    // Each map paints the movement overlay exactly once, after fog and
    // the sight perimeter, so the boundary stays visible over parchment.
    assert_eq!(
        EMBEDDED_INDEX.matches("drawFlatReachPerimeter();").count(),
        1
    );
    assert_eq!(EMBEDDED_INDEX.matches("drawFlatReachArrows();").count(), 1);
    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawPlanetReachOverlay(cells, camera, scale, centerX, centerY);")
            .count(),
        1
    );
    let after_sight = EMBEDDED_INDEX
        .split("drawFlatVisibilityPerimeter(tiles, visible);")
        .nth(1)
        .expect("the flat sight perimeter is painted");
    assert!(
        after_sight.contains("drawFlatReachPerimeter();"),
        "movement range must paint after the sight perimeter and fog"
    );
    // The arrow glyph itself is shared by both projections and knows the
    // two directional forms: a head across the edge, one back, or both.
    assert!(EMBEDDED_INDEX.contains("function drawEdgeArrow(mx, my, dx, dy, out, back, k)"));
}

#[test]
fn browser_minimap_highlights_the_camera_footprint_for_both_map_shapes() {
    assert!(EMBEDDED_INDEX.contains("function paintMiniViewportFootprint(points, clip = null)"));
    assert!(EMBEDDED_INDEX.contains("mx2.fillStyle = \"rgba(255, 223, 133, .18)\""));

    let flat = EMBEDDED_INDEX
        .split("function drawFlatMiniViewportFootprint")
        .nth(1)
        .and_then(|tail| tail.split("function miniHexPath").next())
        .expect("flat minimap viewport footprint");
    assert!(flat.contains("screenToWorld(sx, sy)"));
    assert!(flat.contains("miniViewportScreenCorners().map"));
    assert!(EMBEDDED_INDEX.contains("drawFlatMiniViewportFootprint(layout);"));

    let planet = EMBEDDED_INDEX
        .split("function drawPlanetMiniViewportFootprint")
        .nth(1)
        .and_then(|tail| tail.split("function planetMiniScale").next())
        .expect("planet minimap viewport footprint");
    assert!(planet.contains("const mainRadius = mainCamera.radius * cam.scale;"));
    assert!(planet.contains("const basis = planetViewBasis(mainCamera);"));
    // The screen boundary is walked densely, not just at the corners: a
    // straight screen edge is a curve on the azimuthal chart.
    assert!(planet.contains("miniViewportBoundaryScreenPoints().map"));
    assert!(
        planet.contains("planetMiniScreenPoint(point.map(value => value / length), projection)")
    );
    // A ray past the globe's limb is clamped to the limb rather than
    // dropped, so a zoomed-out footprint keeps its corners.
    assert!(planet.contains("if (distance >= 1 - 1e-6) {"));
    assert!(EMBEDDED_INDEX.contains("drawPlanetMiniViewportFootprint(projection);"));
}

#[test]
fn world_politics_sits_under_game_setup_and_starts_closed() {
    let setup = EMBEDDED_INDEX.find("id=\"setupsec\"").expect("Game setup");
    let politics = EMBEDDED_INDEX
        .find("id=\"politicssec\"")
        .expect("World politics");
    let strategy = EMBEDDED_INDEX
        .find("id=\"strategysec\"")
        .expect("AI strategy");
    assert!(setup < politics && politics < strategy);
    assert!(EMBEDDED_INDEX.contains("<span>World politics</span>"));
    // No section of the deck opens by itself, World politics included.
    assert_eq!(
        EMBEDDED_INDEX
            .matches(" open name=\"deck-section\">")
            .count(),
        0
    );
    assert!(EMBEDDED_INDEX.contains("id=\"politicssec\" data-section=\"world-politics-v4\" name="));
    // A saved value beats the markup, and every load saves what it showed, so
    // a default change needs a new key. Browsers saved the first and third keys
    // open and the second shut while each was the default: none may come back.
    assert!(!EMBEDDED_INDEX.contains("data-section=\"world-politics\""));
    assert!(!EMBEDDED_INDEX.contains("data-section=\"world-politics-v2\""));
    assert!(!EMBEDDED_INDEX.contains("data-section=\"world-politics-v3\""));
    // A section the reader left open still outranks the default.
    assert!(EMBEDDED_INDEX.contains(
        "let open = section.open && !(keptOpen && section.classList.contains(\"sidebar-section\"));"
    ));
    // A battlefield has no politics, and the section hands over its room.
    assert!(EMBEDDED_INDEX.contains("body.watching-tactics #politicssec,"));
    assert!(EMBEDDED_INDEX.contains("document.getElementById(\"politicssec\")?.open ||"));

    let panel = EMBEDDED_INDEX
        .split("function drawWorldPolitics() {")
        .nth(1)
        .and_then(|tail| tail.split("function drawWarLog").next())
        .expect("World politics panel");
    // The heading's count is visible with the section shut; rows wait.
    let label = panel.find("scope.textContent =").expect("label");
    let guard = panel
        .find("if (inClosedSidebarSection(list)) return;")
        .expect("closed-section guard");
    let built = panel.find("patchHudMarkup(list,").expect("table");
    assert!(label < guard && guard < built);
    assert!(
        EMBEDDED_INDEX.contains("else if (section.id === \"politicssec\") drawWorldPolitics();")
    );
}

#[test]
fn world_politics_is_one_alphabetical_matrix_with_fixed_labels() {
    let panel = EMBEDDED_INDEX
        .split("function drawWorldPolitics() {")
        .nth(1)
        .and_then(|tail| tail.split("function drawWarLog").next())
        .expect("World politics panel");
    // Rows and columns share one order, by name, so nobody's place moves.
    assert!(panel.contains("a.civ.localeCompare(b.civ) || a.id - b.id"));
    assert!(panel.contains("worldPoliticsMatrix(civs, bonds, wars, attitudes)"));
    // A turn arriving mid-scroll must not throw the reader back to the start.
    assert!(panel.contains("patchHudMarkup(list,"));

    // A pair's tie is written in both of its cells.
    let matrix = EMBEDDED_INDEX
        .split("function worldPoliticsMatrix(civs, bonds, wars, attitudes) {")
        .nth(1)
        .and_then(|tail| tail.split("function markPoliticsColumn").next())
        .expect("matrix");
    assert!(matrix.contains("ties.set(`${pair.first}:${pair.second}`, tie);"));
    assert!(matrix.contains("ties.set(`${pair.second}:${pair.first}`, tie);"));
    assert!(matrix.contains(
        "if (column.id === row.id) return `<td class=\"self\" style=\"${jersey(row.id)}\"></td>`;"
    ));
    // Anything less than a pact is one leader's view, read from the row.
    assert!(matrix.contains("WORLD_POLITICS_ATTITUDES[stances[seat.get(column.id)]]"));
    assert!(matrix.contains("${row.civ} toward ${column.civ}"));
    assert!(matrix.contains("have not met"));
    for state in ["friendly", "neutral", "unfriendly", "denounced", "unmet"] {
        assert!(EMBEDDED_INDEX.contains(&format!(".politics-mark.{state} {{")));
        assert!(EMBEDDED_INDEX.contains(&format!("[\"{state}\", \"")));
    }
    // The key is outside the name column, which holds names and nothing else,
    // and sits below the table it explains.
    let key = EMBEDDED_INDEX
        .find("<div id=\"politicskey\" class=\"politics-key\" hidden></div>")
        .expect("key");
    assert!(
        key > EMBEDDED_INDEX
            .find("<div id=\"worldpolitics\"")
            .expect("table")
    );
    // Rows and columns are both named, each name on its civilization's plate
    // in both jersey colours: down the side, and upright along the top. A
    // column is that civilization's colour in full, the same as the plate,
    // and meets its row on the diagonal, which adds the trim.
    assert!(
        matrix.contains("<thead><tr><th></th>${names}</tr></thead>") && !matrix.contains("<tfoot>")
    );
    assert!(matrix.contains("const jersey = id => `--civ:${pcol(id)};--civ-trim:${pcol2(id)}`;"));
    assert!(matrix.contains("--civ-ink:${hudJerseyInk(id)}"));
    assert!(matrix.contains("<th scope=\"row\">${plate(row.id)}</th>"));
    assert!(matrix.contains("civs.map(civ => `<th scope=\"col\">${plate(civ.id)}</th>`)"));
    assert!(EMBEDDED_INDEX.contains(
        ".politics-matrix thead th > .politics-name {\n    writing-mode: vertical-rl; rotate: 180deg;"
    ));
    assert!(EMBEDDED_INDEX
        .contains(".politics-matrix thead th {\n    position: sticky; top: 0; z-index: 2;"));
    assert!(
        EMBEDDED_INDEX.contains(".politics-matrix thead th:first-child { left: 0; z-index: 3; }")
    );
    // The board is checkered: every other cell, never the diagonal, is veiled
    // toward white on a dark column and toward black on a light one.
    assert!(matrix.contains(
        "const check = (r + c) % 2 ? ` class=\"politics-check\" style=\"--civ:${pcol(column.id)}\"` : \"\";"
    ));
    assert!(EMBEDDED_INDEX
        .contains("background: oklch(from var(--civ) clamp(0, (.6 - l) * 100, 1) 0 0 / .24);"));
    assert!(matrix.contains("civs.map(civ => `<col style=\"--civ:${pcol(civ.id)}\">`)"));
    assert!(EMBEDDED_INDEX.contains(".politics-matrix col + col {"));
    assert!(EMBEDDED_INDEX.contains(".politics-matrix col + col { background: var(--civ); }"));
    // No column is dimmed or mixed into the ground any more.
    assert!(!EMBEDDED_INDEX.contains("calc(.26 + l * .2)"));
    assert!(!EMBEDDED_INDEX.contains("var(--civ) 40%, var(--politics-ground)"));
    assert!(EMBEDDED_INDEX.contains(
        ".politics-matrix tbody td.self { background: var(--civ); box-shadow: inset 3px 0 var(--civ-trim); }"
    ));
    // Every face in the table sits on a dark disc of its own, so it and its
    // cut-out features read on any civilization's colour at full strength.
    assert!(EMBEDDED_INDEX.contains(
        ".politics-matrix .politics-mark::after {\n    content: \"\"; position: absolute; inset: -1.5px; z-index: -2; border-radius: 50%;\n    background: var(--politics-disc);"
    ));
    assert!(EMBEDDED_INDEX.contains("--politics-disc: #0b1513;"));
    // Pointing at a column lights it, its name on top and the name of the
    // civilization it is down the side.
    assert!(EMBEDDED_INDEX.contains("table.tBodies[0].rows[column - 1]?.cells[0]"));
    assert!(EMBEDDED_INDEX
        .contains("table.tHead?.rows[0].cells[column]?.classList.add(\"politics-crossed\");"));
    // The slanted column names along the bottom are gone, with their corner.
    for gone in [
        "politics-corner",
        "politics-slid",
        "--politics-run",
        "--politics-foot",
        "table.tFoot",
    ] {
        assert!(!EMBEDDED_INDEX.contains(gone), "{gone}");
    }
    assert!(!EMBEDDED_INDEX.contains("politics-legend"));

    // The names stay put while the table scrolls under them. The names along
    // the top and six rows always fit, and the labels below stop covering the
    // table while it is open.
    assert!(EMBEDDED_INDEX
        .contains(".politics-matrix tbody th {\n    position: sticky; left: 0; z-index: 1;"));
    assert!(EMBEDDED_INDEX.contains(
        "#side.deck-stops .politics-list { max-height: max(calc(20px + var(--politics-head) + 6 * var(--politics-cell)), calc(var(--deck-window) + var(--stop-bottom) - 112px)); }"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "#side.deck-stops #politicssec[open] ~ .sidebar-section:not([open]) { position: static; box-shadow: none; }"
    ));
    assert!(EMBEDDED_INDEX.contains("section.scrollIntoView({ block: \"nearest\" });"));
    assert!(EMBEDDED_INDEX
        .contains("side.style.setProperty(\"--deck-window\", `${Math.round(room)}px`);"));

    // The list it replaced, with its filter and folding groups, is gone.
    assert!(!EMBEDDED_INDEX.contains("id=\"politicsplayer\""));
    assert!(!EMBEDDED_INDEX.contains("worldPoliticsOrdered"));
    assert!(!EMBEDDED_INDEX.contains("politics-group"));

    // Friends and alliances wear Civ VI's own green and blue.
    assert!(EMBEDDED_INDEX.contains("--politics-friend: #79e077;"));
    assert!(EMBEDDED_INDEX.contains("--politics-alliance: #74a3f3;"));
}

#[test]
fn closed_sidebar_sections_build_their_rows_only_when_opened() {
    let reasoning = EMBEDDED_INDEX
        .split("function drawReasoning() {")
        .nth(1)
        .and_then(|tail| tail.split("function applyLogFilter").next())
        .expect("reasoning panel");
    // The log keeps accumulating with the panel closed: only the rows wait.
    let absorbed = reasoning.find("absorbReasoning(state);").expect("absorb");
    let guard = reasoning
        .find("if (inClosedSidebarSection(el)) return;")
        .expect("closed-section guard");
    let built = reasoning
        .find("writeListRows(el, thoughts.map")
        .expect("rows");
    assert!(absorbed < guard && guard < built);

    let events = EMBEDDED_INDEX
        .split("function drawEvents() {")
        .nth(1)
        .and_then(|tail| tail.split("function drawWarLog").next())
        .expect("event log");
    // The section's own label stays current; it is visible with the section shut.
    let label = events.find("scope.textContent =").expect("label");
    let guard = events
        .find("if (inClosedSidebarSection(el)) return;")
        .expect("closed-section guard");
    let built = events.find("writeListRows(el, events.map").expect("rows");
    assert!(label < guard && guard < built);

    // Opening a section answers now, not on the next turn.
    assert!(EMBEDDED_INDEX.contains("drawOpenedSidebarSection(section);"));
    assert!(EMBEDDED_INDEX.contains("if (section.id === \"strategysec\") drawReasoning();"));
    assert!(EMBEDDED_INDEX.contains("else if (section.id === \"eventsec\") drawEvents();"));
}

#[test]
fn the_minimap_follows_a_moving_camera_on_its_own_budget_and_still_settles() {
    assert!(EMBEDDED_INDEX.contains("const MINI_TURNING_PAINT_MS = 100;"));
    assert!(EMBEDDED_INDEX.contains("const MAX_MINI_PAINT_SHARE = .05;"));
    let tick = EMBEDDED_INDEX
        .split("function animTick(now) {")
        .nth(1)
        .and_then(|tail| tail.split("requestAnimationFrame(animTick);\n").nth(1))
        .expect("animation tick");
    // Camera motion goes through the budget on both the GPU and Canvas paths;
    // a detonation animates on the chart and keeps its full rate.
    assert_eq!(
        tick.matches("paintMiniWithCamera(now, userCameraMoving);")
            .count(),
        2
    );
    assert!(tick.contains("if (anim.blasts.length > 0) { drawMini();"));
    // A skipped paint is owed: when the camera stops the chart catches up.
    assert!(tick.contains("if (!cameraMoving && miniBehindCamera) {"));
    // Every turn still gets its complete chart, outside this budget.
    assert!(EMBEDDED_INDEX.contains("drawSide(newWorld); drawPlayerHud();\n  renderOwesMapPaint = false;\n  draw(); drawMini();"));
}

#[test]
fn a_turn_paints_the_map_once_and_a_frame_keeps_what_it_has_worked_out() {
    // The turn's own paint restarts the animation clock, or animTick repaints
    // the identical world in the same frame.
    let render = EMBEDDED_INDEX
        .split("function render(st, recordChronicle = true")
        .nth(1)
        .and_then(|tail| tail.split("function drawCaptureChoice").next())
        .expect("render");
    let painted = render
        .find("  renderOwesMapPaint = false;\n  draw(); drawMini();")
        .expect("the turn's paint");
    let clock = render
        .find("lastIdleDraw = performance.now();")
        .expect("the animation clock restarts");
    assert!(painted < clock);
    // Cell records are rebuilt per frame; the layers share one measurement.
    assert!(EMBEDDED_INDEX.contains("if (cell.inradius !== undefined) return cell.inradius;"));
    assert!(EMBEDDED_INDEX.contains("return cell.inradius = Number.isFinite(inradius)"));
    let project = EMBEDDED_INDEX
        .split("function planetProject(point, camera, scale, centerX, centerY) {")
        .nth(1)
        .and_then(|tail| tail.split("function ").next())
        .expect("planetProject");
    assert!(project.contains("planetProjectTrig(camera)"));
    assert!(
        !project.contains("Math.cos("),
        "angles belong to the camera, not the point"
    );
}

#[test]
fn browser_planet_minimap_uses_a_square_cropped_azimuthal_equidistant_chart() {
    // The chart is azimuthal equidistant about the point facing the
    // viewer, cropped to the minimap's square, and the square's half-side
    // is derived from the share of the sphere the crop must hold.
    assert!(EMBEDDED_INDEX.contains("const AZIMUTHAL_MINI_WORLD_SHARE = AZIMUTHAL_WORLD_SHARE;"));
    assert!(EMBEDDED_INDEX.contains("const AZIMUTHAL_MINI_SQUARE_HALF = (() => {"));
    assert!(EMBEDDED_INDEX
        .contains("if (share < AZIMUTHAL_MINI_WORLD_SHARE) low = mid; else high = mid;"));
    assert!(EMBEDDED_INDEX.contains("function azimuthalMiniLocalSphereAt(x0, y0)"));
    assert!(EMBEDDED_INDEX.contains("function azimuthalMiniSphereAt(x, y, projection)"));
    assert!(EMBEDDED_INDEX.contains("function azimuthalMiniScreenPoint(point, projection)"));
    // The elliptic Peirce machinery left with the projection it served.
    assert!(!EMBEDDED_INDEX.contains("peirce"));
    assert!(!EMBEDDED_INDEX.contains("Peirce"));
    // Ground the crop cuts off mid-projection must not spill past the
    // frame: the overlays clip to the same square the raster fills and
    // the frame is stroked around.
    assert!(EMBEDDED_INDEX.contains("function azimuthalMiniSquarePath(projection)"));
    assert!(EMBEDDED_INDEX.contains("else azimuthalMiniSquarePath(projection);"));
    assert!(EMBEDDED_INDEX.contains("planetMiniClipPath(projection); mx2.clip();"));
    // Minimap clicks invert the same chart the raster paints.
    assert!(EMBEDDED_INDEX.contains("const projection = planetMiniProjection(r.width, r.height);"));
    assert!(EMBEDDED_INDEX.contains("const point = planetMiniSphereAt(x, y, projection);"));
    assert!(EMBEDDED_INDEX
        .contains("const target = point && planetMiniCellAt(point, planetMiniCellIndex());"));
    assert!(EMBEDDED_INDEX.contains("avoidsSidebar:true, square:true"));
}

#[test]
fn browser_swap_maps_exchanges_planet_projections_and_keeps_minimap_travel() {
    // The control lives on the minimap beside its travel affordance and is
    // a real pressed-state button styled by that affordance's own class.
    // Their opposing anchors and shared bottom keep them level.
    assert!(EMBEDDED_INDEX.contains("id=\"swapmaps\" class=\"minimap-hint minimap-swap\""));
    assert!(EMBEDDED_INDEX.contains(">Swap maps</button>"));
    assert!(EMBEDDED_INDEX.contains("<span class=\"minimap-hint\">Click to travel</span>"));
    assert!(
        EMBEDDED_INDEX.contains("left: 8px; right: auto; pointer-events: auto; cursor: pointer;")
    );
    assert!(EMBEDDED_INDEX.contains("font-size: clamp(6px, 5cqi, 9px);"));
    assert!(!EMBEDDED_INDEX.contains(".minimap-frame.minimap-can-swap .minimap-hint"));

    // The main azimuthal chart's interactive floor is solved from its live
    // rectangular viewport, so maximum zoom-out holds about 80% of the
    // sphere just as the square minimap does.
    assert!(EMBEDDED_INDEX.contains("const AZIMUTHAL_WORLD_SHARE = 0.8;"));
    assert!(EMBEDDED_INDEX.contains("function azimuthalRectWorldShare("));
    assert!(EMBEDDED_INDEX
        .contains("if (share > AZIMUTHAL_WORLD_SHARE) low = radius; else high = radius;"));
    assert!(EMBEDDED_INDEX.contains("const AZIMUTHAL_MINI_WORLD_SHARE = AZIMUTHAL_WORLD_SHARE;"));

    // Unknown worlds and flat topologies cannot expose a globe through the
    // swap. Once available, one stored toggle selects both complementary
    // projections: full-detail azimuthal main map, orthographic minimap.
    let swap = EMBEDDED_INDEX
        .split("function mapProjectionsCanSwap()")
        .nth(1)
        .and_then(|tail| tail.split("// A globe's rectangle").next())
        .expect("map projection swap state");
    assert!(swap.contains("return planetMap() && knowsGlobe();"));
    assert!(swap.contains("return !knowsGlobe() || mapProjectionsSwapped();"));
    assert!(swap.contains("return mapProjectionsSwapped();"));
    assert!(swap.contains("localStorage.setItem(MAP_PROJECTION_SWAP_STORAGE_KEY"));
    assert!(EMBEDDED_INDEX.contains("chart:planetMainUsesChart()"));
    assert!(EMBEDDED_INDEX.contains("? orthographicMiniProjection(width, height, camera)"));
    assert!(EMBEDDED_INDEX.contains(": azimuthalMiniProjection(width, height, camera);"));

    // The globe thumbnail has matching forward and inverse orthographic
    // maps. Click-to-travel reads through the active projection selector,
    // so the control continues to land on the cell actually clicked after
    // either direction of the swap.
    assert!(EMBEDDED_INDEX.contains("function orthographicMiniSphereAt(x, y, projection)"));
    assert!(EMBEDDED_INDEX
        .contains("function orthographicMiniScreenPoint(point, projection, clampToLimb = false)"));
    assert!(EMBEDDED_INDEX.contains("const projection = planetMiniProjection(r.width, r.height);"));
    assert!(EMBEDDED_INDEX.contains("const point = planetMiniSphereAt(x, y, projection);"));
    assert!(EMBEDDED_INDEX.contains("setMapProjectionsSwapped(!mapProjectionsSwapped())"));
}

/// The azimuthal chart on the main map is a sheet, not a ball in space:
/// nothing of the sky is drawn over or around it — no stars, no bodies,
/// no orbits, satellites, launches or expedition lanes — and nothing of
/// the sky can be steered from it. The sky navigator comes down with the
/// swap, its stops and ladder are inert, a click on where a world would
/// hang flies nowhere, and a satellite in orbit does not keep the painter
/// awake over a chart it is never drawn on. Every one of those was a way
/// of carrying the camera off the sheet into black or of drawing a line
/// across the map that belonged to the globe.
#[test]
fn browser_keeps_the_sky_off_the_azimuthal_main_map() {
    for contract in [
        // The one gate everything reads: the chart is the main map.
        "function planetMainUsesChart()",
        // The sky layer, whole: bodies, orbits, satellites, launches.
        "function drawPlanetSky(camera, radius, centerX, centerY) {\n  if (camera.chart) return;",
        // The stars behind it, likewise.
        "if (depth > 0 && !camera.chart) drawSkyStars(depth, radius);",
        // The way about the sky: not shown, and inert if reached anyway.
        "if (!planetMap() || !knowsGlobe() || planetMainUsesChart() ||\n      !mapOverlayVisible(\"controls\")) return false;",
        "function skyTravel(pan, scale) {\n  // No sky to travel on a chart: see `skyNavShowing`.\n  if (!planetMap() || planetMainUsesChart()) return;",
        "function skyLadderTo(along) {\n  if (!planetMap() || planetMainUsesChart()) return;",
        "if (!planetMap() || !knowsGlobe() || planetMainUsesChart()) return null;",
        // And no animation clock for a sky nobody sees.
        "if (!state || !planetReady() || planetMainUsesChart()) return false;",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(contract),
            "the azimuthal main map let the sky back in: {contract}"
        );
    }
}

/// The azimuthal chart cannot lay out the antipode: it spreads that one
/// point round the whole rim, so a cell reaching it has corners at
/// bearings a quarter or half a turn apart, and the straight chords drawn
/// between them cut across the middle of the sheet — an empire's wash
/// flooding the frame, its frontier ribbon slashed corner to corner, at
/// the zoom-out limit where the rim sits in the corners of the stage. The
/// chart leaves every cell within a few cell-widths of the antipode off
/// the sheet instead, and does so in the one place every painter, hit
/// test and overlay gets its cell geometry from.
#[test]
fn a_hundred_civ_world_keeps_the_map_and_paints_only_the_tiles_that_carry_ink() {
    // Operator, 2026-11-09: the player HUD should cap "such that it isn't
    // taking over the whole screen", and a 100-civ map should stay performant.
    assert!(EMBEDDED_INDEX.contains("const PLAYER_HUD_DEFAULT_MAP_SHARE = .42;"));
    assert!(EMBEDDED_INDEX.contains("function playerHudSeatHeight(seats, mapHeight) {"));
    assert!(EMBEDDED_INDEX.contains(
        "playerHudSeatHeight(majors.length, height) + cityRowsShown * playerHudRowPitch()))}px`"
    ));
    // The turn box's floor under a short table answers to the same share.
    assert!(EMBEDDED_INDEX
        .contains("Math.min(turnPlateNeed, Math.floor(height * PLAYER_HUD_DEFAULT_MAP_SHARE))"));
    // A table past every stock world builds only the seats near what shows.
    assert!(EMBEDDED_INDEX.contains("const PLAYER_HUD_WINDOW_MIN_SEATS = 30;"));
    assert!(EMBEDDED_INDEX.contains(
        "if (hudWindow && !hudWindow.built(seatIndex)) return hudWindow.gap(seatIndex);"
    ));
    assert!(EMBEDDED_INDEX.contains("liveRibbon.replaceChildren("));
    // Past 25,000 tiles the omniscient view stops at the tiles Canvas inks,
    // and hit testing, on demand, still sees every cell.
    assert!(EMBEDDED_INDEX.contains("const PLANET_INK_ONLY_MIN_TILES = 25000;"));
    assert!(EMBEDDED_INDEX.contains("function planetHitCells() {"));
    assert!(EMBEDDED_INDEX.contains("const cells = frame.inkOnly"));
    assert!(EMBEDDED_INDEX.contains("if (center.z <= behind) return null;"));
}

#[test]
fn browser_azimuthal_chart_leaves_the_antipode_neighbourhood_off_the_sheet() {
    // The margin is a bound in cell-widths, measured off the globe once.
    assert!(EMBEDDED_INDEX.contains("const PLANET_CHART_ANTIPODE_CELLS = 5;"));
    assert!(EMBEDDED_INDEX.contains(
        "return {frequency:raw.frequency, corners, cells, reach:planetCellReach(cells, corners)};"
    ));
    assert!(EMBEDDED_INDEX.contains("function planetCellReach(cells, corners) {"));
    assert!(EMBEDDED_INDEX.contains(
        "function planetChartAntipodeFloor() {\n  return -Math.cos(Math.min(Math.PI / 2, PLANET_CHART_ANTIPODE_CELLS * (PLANET?.reach || 0)));\n}"
    ));
    // Applied at the source of every projected cell, on the chart only:
    // the globe has a limb to fold at and no antipode in view.
    let geometry = EMBEDDED_INDEX
        .split("function planetCellGeometry(tile, camera, scale, centerX, centerY, behind = -Infinity) {")
        .nth(1)
        .and_then(|tail| tail.split("function planetChartHorizon").next())
        .expect("planet cell geometry");
    assert!(geometry.contains(
        "const center = planetProject(cell.center, camera, scale, centerX, centerY);\n  if (camera.chart && center.z < planetChartAntipodeFloor()) return null;"
    ));
    assert!(geometry.contains("return {cell, points, center};"));
    // Every consumer of cell geometry goes through it, so no painter can
    // project an antipode cell on its own.
    assert_eq!(
        EMBEDDED_INDEX.matches("planetCellGeometry(").count(),
        4,
        "cell geometry has one definition and three callers"
    );
}

#[test]
fn browser_planet_minimap_paints_forward_cell_polygons_not_a_per_pixel_raster() {
    // The drag path redraws the minimap on every pointermove, so the
    // planet chart must stay a few dozen batched polygon fills. The
    // per-pixel inverse raster it replaces ran the cell search ~30k times
    // per redraw (~100ms a frame) and made dragging a planet map an
    // eight-frame slideshow; the inverse is reserved for clicks.
    let planet_mini = EMBEDDED_INDEX
        .split("function drawPlanetMini()")
        .nth(1)
        .and_then(|tail| tail.split("function chartUnrolledU").next())
        .expect("planet minimap renderer");
    assert!(planet_mini.contains("const batches = new Map();"));
    assert!(planet_mini.contains("if (!planetMiniCellShows(entry, projection, screen)) continue;"));
    assert!(planet_mini.contains("mx2.fill(); mx2.stroke();"));
    // A canvas fill is superlinear in its path's subpaths, so the ground
    // must stay chunked — one path per colour costs ~10x, one path for
    // everything ~40x.
    assert!(EMBEDDED_INDEX.contains("const AZIMUTHAL_MINI_FILL_CHUNK = 48;"));
    assert!(planet_mini.contains("start += AZIMUTHAL_MINI_FILL_CHUNK"));
    assert!(
        !planet_mini.contains("planetMiniCellAt("),
        "the redraw path must not run the per-pixel cell search"
    );
    assert!(
        !EMBEDDED_INDEX.contains("createImageData"),
        "no per-pixel software raster may return to the viewer"
    );
    // Cells smeared past the crop's corners are culled before batching.
    assert!(planet_mini.contains("Math.SQRT2 * AZIMUTHAL_MINI_SQUARE_HALF + .15"));
    assert!(planet_mini
        .contains("dot3(entry.cell.center, projection.basis.out) < towardFloor) continue;"));
}

#[test]
fn browser_tile_yields_are_compact_electric_and_centered_at_sixty_three_percent() {
    assert!(EMBEDDED_INDEX.contains(
        "const YPIP = { food:\"#69e64f\", production:\"#ff8b3d\", gold:\"#ffda3b\",\n               science:\"#36cfff\", culture:\"#ca74ff\", faith:\"#f6e5a8\" };"
    ));
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_YIELD_CENTER_FRACTION = .63;"));
    assert!(EMBEDDED_INDEX.contains(
        "[\"food\", \"production\", \"gold\"],\n  [\"science\", \"culture\", \"faith\"],"
    ));
    let parts = EMBEDDED_INDEX
        .split("function yieldPipParts")
        .nth(1)
        .and_then(|tail| tail.split("function tileYieldMarkers").next())
        .expect("tile-yield pip expansion");
    assert!(parts.contains("pips.push({kind, portion:1});"));
    assert!(parts.contains("pips.push({kind, portion:remainder});"));
    assert!(parts.contains("Math.round(raw * 10) / 10"));

    let formations = EMBEDDED_INDEX
        .split("function yieldPipOffsets")
        .nth(1)
        .and_then(|tail| tail.split("function yieldPipCluster").next())
        .expect("tile-yield pip formations");
    assert!(formations.contains("if (count === 2) return [[0, -step / 2], [0, step / 2]];"));
    assert!(formations.contains("if (count === 3)"));
    assert!(formations.contains("Math.sqrt(3)"));
    assert!(formations.contains("if (count === 4) return ["));
    assert!(formations.contains("const gap = .92 * r / 4.4;"));
    assert!(formations.contains("const step = r * 2 + gap;"));

    let cluster = EMBEDDED_INDEX
        .split("function yieldPipCluster")
        .nth(1)
        .and_then(|tail| tail.split("function yieldPipRow").next())
        .expect("tile-yield pip cluster");
    assert!(cluster.contains("const summary = pips.length >= 5;"));
    assert!(cluster.contains("const iconR = summary ? r * 1.7 : r;"));
    assert!(cluster.contains("const label = summary ? fmtYield(Number(amount)) : \"\";"));
    assert!(cluster.contains("const edge = sign => sign.r * (1 + YIELD_PLATE_PAD);"));

    let renderer = EMBEDDED_INDEX
        .split("function drawTileYields")
        .nth(1)
        .and_then(|tail| tail.split("function tri(").next())
        .expect("tile-yield renderer");
    assert!(renderer.contains("const rows = yieldPipLayout(full, r);"));
    // The plate is painted once per cluster, under that cluster's signs.
    assert!(renderer.contains("drawYieldPlate(cluster.signs, clusterX, cy);"));
    assert!(renderer.contains("const visualRows = rows.slice().reverse();"));
    assert!(renderer.contains(
        "drawYieldPip(sign.kind, clusterX + sign.x, cy + sign.y,\n          sign.r, sign.portion, sign.label);"
    ));
    assert!(renderer.contains("const totalHeight = visualRows.reduce"));
    assert!(renderer.contains("const centerY = strategicYieldCenterY(y);"));
    assert!(renderer.contains("const widestRow = Math.max(...visualRows.map(row => row.width));"));
    assert!(renderer.contains("let top = centerY - totalHeight / 2;"));
    assert!(renderer
        .contains("if (worked) drawWorkedYieldRing(x, centerY, widestRow, totalHeight, r);"));
    assert!(EMBEDDED_INDEX.contains("function drawYieldPipGlyph(kind, x, y, r)"));
    let placement = EMBEDDED_INDEX
        .split("function strategicYieldCenterY")
        .nth(1)
        .and_then(|tail| tail.split("// The tiny signs borrow").next())
        .expect("strategic tile-yield vertical placement");
    assert!(placement.contains("const tileTop = y - S * YS;"));
    assert!(placement.contains("const tileHeight = S * YS * 2;"));
    assert!(placement.contains("return tileTop + tileHeight * STRATEGIC_YIELD_CENTER_FRACTION;"));
    let pip = EMBEDDED_INDEX
        .split("function drawYieldPip(kind, x, y, r, portion, label = \"\")")
        .nth(1)
        .and_then(|tail| tail.split("function drawTileYields").next())
        .expect("numbered tile-yield pip renderer");
    assert!(pip.contains("cx.strokeText(label, x, y + r * .04);"));
    assert!(pip.contains("cx.fillText(label, x, y + r * .04);"));
    assert!(pip.contains("label.length === 1 ? 1.25"));
    // A sign on the plate carries no rim, no shadow and no keyline of its
    // own — every one of those was a per-sign repeat of what the cluster's
    // plate now says once.
    assert!(!pip.contains("cx.shadowColor"));
    assert!(!pip.contains("cx.arc(x, y, r + "));
    assert!(!EMBEDDED_INDEX.contains("YIELD_PIP_RIM"));
    assert!(!EMBEDDED_INDEX.contains("function yieldPipLines"));
    assert!(!EMBEDDED_INDEX.contains("function yieldPipRuns"));
    assert!(EMBEDDED_INDEX.contains("class=\"tip-yield-group\""));
    assert!(EMBEDDED_INDEX.contains("--tip-yield-portion:${Math.round(portion * 100)}%"));
}

/// The signs on the plate are Civilization VI's own, cut from the very
/// texture the plate geometry was measured against. Each is one finished
/// circular icon, so nothing paints a disc under one -- the disc and the
/// pictograph are what the viewer drew while it had no sheet to draw.
#[test]
fn browser_tile_yield_signs_are_the_base_games_own_icons() {
    assert!(EMBEDDED_CIV6_YIELD_ICONS.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(EMBEDDED_CIV6_YIELD_ICONS.len() > 8_000);
    assert!(EMBEDDED_INDEX.contains("CIV6_YIELD_ICON_ATLAS.src = \"/assets/civ6-yield-icons.png\""));
    assert!(EMBEDDED_INDEX.contains(
        "const CIV6_YIELD_ICON_KINDS = [\"food\", \"production\", \"gold\",\n                               \"science\", \"culture\", \"faith\"];"
    ));
    assert!(EMBEDDED_INDEX.contains("const CIV6_YIELD_ICON_CELL = 80;"));

    let sign = EMBEDDED_INDEX
        .split("function drawYieldSign(kind, x, y, r, fraction) {")
        .nth(1)
        .and_then(|tail| tail.split("function drawYieldPip").next())
        .expect("tile-yield sign renderer");
    assert!(sign.contains("if (civ6YieldIconReady(kind)) {"));
    assert!(EMBEDDED_INDEX
        .contains("return CIV6_YIELD_ICON_ATLAS_READY && CIV6_YIELD_ICON_INDEX.has(kind);"));
    assert!(sign.contains("if (fraction >= 1) { drawCiv6YieldIcon(kind, x, y, r); return; }"));
    // A fractional sign is that same icon twice: a dimmed ghost of all of
    // it, then the earned part over the top. Never a second kind of mark.
    assert!(sign.contains("cx.globalAlpha *= .26;"));
    assert!(sign.contains("cx.rect(x - r, y + r - r * 2 * fraction, r * 2, r * 2 * fraction);"));
    // And the drawn disc is still there underneath the branch, for the
    // first frame and for a sheet the browser could not fetch.
    assert!(sign.contains("cx.fillStyle = YPIP[kind] || \"#cccccc\";"));
    assert!(sign.contains("drawYieldPipGlyph(kind, x, y, r);"));

    // The tooltip counts with the same six signs off the same sheet, so a
    // hover is never a second, private vocabulary for the same yield.
    assert!(EMBEDDED_INDEX.contains("--tip-yield-cell:${cell};"));
    assert!(EMBEDDED_INDEX.contains(
        "url(\"/assets/civ6-yield-icons.png\") calc(var(--tip-yield-cell) * 20%) 0 / 600% 100% no-repeat,"
    ));
}

#[test]
fn browser_tile_yield_clusters_stand_on_one_shaded_plate_and_worked_tiles_get_one_ring() {
    // Measured off the base game's own map overlay atlas rather than
    // guessed: rgb(8,12,16) at 92%, a 43px sign cell around a 38px icon.
    assert!(EMBEDDED_INDEX.contains("const YIELD_PLATE_FILL = \"rgba(8,12,16,.92)\";"));
    assert!(EMBEDDED_INDEX.contains("const YIELD_PLATE_PAD = .13;"));
    assert!(EMBEDDED_INDEX.contains("const YIELD_PLATE_SOLO_CORNER = .84;"));
    let hull = EMBEDDED_INDEX
        .split("function yieldPlateHull")
        .nth(1)
        .and_then(|tail| tail.split("function traceYieldPlate").next())
        .expect("tile-yield plate hull");
    // The hull is what makes a capsule, a rounded triangle and a rounded
    // square fall out of one routine instead of three special cases.
    assert!(hull.contains("if (points.length < 3) return points;"));
    assert!(hull.contains("(a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)"));
    let trace = EMBEDDED_INDEX
        .split("function traceYieldPlate")
        .nth(1)
        .and_then(|tail| tail.split("function drawYieldPlate").next())
        .expect("tile-yield plate outline");
    assert!(
        trace.contains("cx.roundRect(x - r, y - r, r * 2, r * 2, r * YIELD_PLATE_SOLO_CORNER);")
    );
    assert!(
        trace.contains("if (sign.label) { cx.moveTo(x + r, y); cx.arc(x, y, r, 0, 7); return; }")
    );
    assert!(trace.contains("Math.atan2(-(next.x - point.x), next.y - point.y)"));
    assert!(trace.contains("outward[(index + hull.length - 1) % hull.length], outward[index]"));
    let plate = EMBEDDED_INDEX
        .split("function drawYieldPlate")
        .nth(1)
        .and_then(|tail| tail.split("function drawYieldPip").next())
        .expect("tile-yield plate renderer");
    assert!(plate.contains("traceYieldPlate(signs, dx, dy);"));
    assert!(plate.contains("cx.fillStyle = YIELD_PLATE_FILL;"));
    assert!(plate.contains("cx.shadowColor = YIELD_PLATE_SHADOW;"));
    // City assignment is one tile-level fact, not a repeat on every yield
    // cluster. Its high-contrast ring stays visible over bright terrain.
    assert!(!plate.contains("YIELD_PLATE_WORKED_EDGE"));
    assert!(EMBEDDED_INDEX.contains("const WORKED_YIELD_RING = \"rgba(255,255,255,.98)\";"));
    assert!(EMBEDDED_INDEX.contains("const WORKED_YIELD_RING_OUTLINE = \"rgba(5,8,7,.94)\";"));
    let ring = EMBEDDED_INDEX
        .split("function drawWorkedYieldRing")
        .nth(1)
        .and_then(|tail| tail.split("function drawYieldSign").next())
        .expect("worked tile-yield ring renderer");
    assert!(
        ring.contains("const radius = Math.hypot(width / 2, height / 2) + Math.max(1.2, r * .28);")
    );
    assert!(ring.contains("cx.strokeStyle = WORKED_YIELD_RING_OUTLINE;"));
    assert!(ring.contains("cx.lineWidth = whiteWidth + outlineWidth * 2;"));
    assert!(ring.contains("cx.strokeStyle = WORKED_YIELD_RING;"));
}

#[test]
fn sea_ice_is_one_linked_sheet_of_ground_on_the_board_and_the_globe() {
    // The sheet reaches the shared edge where the tile across it is ice (or
    // is off the chart) and draws back, with the odd floe, everywhere else.
    let geometry = EMBEDDED_INDEX
        .split("function iceSheetGeometry(corners, centre, linked, share, q, r, detail) {")
        .nth(1)
        .and_then(|tail| tail.split("\nfunction ").next())
        .expect("sea ice sheet geometry");
    assert!(geometry.contains("if (linked[before] && linked[side]) turn.push(corners[side]);"));
    assert!(geometry.contains("if (linked[side]) continue;"));
    assert!(geometry.contains(".10 + .22 * share[side]"));
    assert!(geometry.contains("floes.push(floe);"));
    assert!(!geometry.contains("performance.now"));

    let flat = EMBEDDED_INDEX
        .split("function drawFlatIceSheets(tiles) {")
        .nth(1)
        .and_then(|tail| tail.split("\nfunction ").next())
        .expect("flat sea ice pass");
    assert!(flat.contains("const d = DIRS[(6 - side) % 6];"));
    assert!(flat.contains("linked.push(!neighbor || neighbor.feature === \"ice\");"));

    // Ground, not a mark: it is laid with Volcanic Soil, under the outlines,
    // the grid and every border, and the icon it replaces is gone.
    let ground_overlay = EMBEDDED_INDEX
        .split("// Volcanic Soil is part of the ground")
        .nth(1)
        .and_then(|tail| tail.split("// --- hex grid (G)").next())
        .expect("strategic ground-overlay pass");
    assert!(ground_overlay.contains("drawFlatIceSheets(tiles);"));
    assert!(!EMBEDDED_INDEX.contains("drawStrategicIceIcon"));
    let marks = EMBEDDED_INDEX
        .split("const STRATEGIC_FEATURE_MARKS = new Set([")
        .nth(1)
        .and_then(|tail| tail.split("]);").next())
        .expect("strategic feature marks");
    assert!(!marks.contains("\"ice\""));

    // The globe lays the same sheets in both of its ground passes, and the
    // GPU globe keeps no empty sprite for a tile whose only feature is ice.
    let planet = EMBEDDED_INDEX
        .split("function drawPlanetIceSheets(cells, visible, spectator) {")
        .nth(1)
        .and_then(|tail| tail.split("\nfunction ").next())
        .expect("globe sea ice pass");
    assert!(planet.contains("TMAP.get(cell.nbrs[side])"));
    assert!(planet.contains("cell.ids[side]"));
    assert!(planet.contains("paintIceSheets(sheets);"));
    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawPlanetIceSheets(cells, visible, spectator);")
            .count(),
        1
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("drawPlanetIceSheets(entries, visible, spectator);")
            .count(),
        1
    );
    assert_eq!(
        EMBEDDED_INDEX
            .matches("planetGpuMapMarkFeature(tile) ||")
            .count(),
        2
    );
}

#[test]
fn strategic_volcanic_soil_splats_from_the_volcano_facing_edge() {
    let splat = EMBEDDED_INDEX
        .split("function drawStrategicVolcanicSoil")
        .nth(1)
        .and_then(|tail| tail.split("const STRATEGIC_MOUNTAIN_ICON_SCALE").next())
        .expect("strategic Volcanic Soil renderer");
    assert!(splat.contains("nbrTile(t.pos, DIRS[side])"));
    // The source edge is any volcanic feature, not the generic cone alone:
    // Vesuvius, Kilimanjaro and Eyjafjallajokull erupt too, and soil they
    // left used to fall through to the coordinate-seeded fallback and aim
    // in an arbitrary direction.
    assert!(splat.contains("isVolcano(neighbor?.feature)"));
    assert!(!splat.contains("neighbor?.feature === \"volcano\""));
    assert!(splat.contains("cx.rotate(Math.atan2(sourceY, sourceX))"));
    assert!(splat.contains("hexPath(x, y, S); cx.clip();"));
    assert!(splat.contains("const soilFan = cx.createLinearGradient(0, 0, S + 2, 0)"));
    assert!(splat.contains("cx.moveTo(S + 2, -S)"));
    assert!(splat.contains("cx.bezierCurveTo(4, -7, 1, -3, -1, 0)"));
    assert!(splat.contains("cx.bezierCurveTo(21, 14, 29, 18, S + 2, S)"));
    assert!(!splat.contains("performance.now"));
    assert!(!splat.contains("requestAnimationFrame"));

    let ground_overlay = EMBEDDED_INDEX
        .split("// Volcanic Soil is part of the ground")
        .nth(1)
        .and_then(|tail| tail.split("// --- hex grid (G)").next())
        .expect("strategic Volcanic Soil ground-overlay pass");
    assert!(ground_overlay.contains("if (t.feature !== \"volcanic_soil\") continue;"));
    assert!(ground_overlay.contains("drawStrategicVolcanicSoil(t, x, y0 - elev(t))"));
    assert!(ground_overlay.contains("hexPath(x, y0 - elev(t))"));

    let decorations = EMBEDDED_INDEX
        .split("// --- decorations")
        .nth(1)
        .expect("strategic decoration pass");
    assert!(!decorations.contains("drawStrategicVolcanicSoil(t, x, y)"));

    // The globe paints the same fallout and has to find the same source.
    let planet = EMBEDDED_INDEX
        .split("function drawPlanetStrategicVolcanicSoil")
        .nth(1)
        .and_then(|tail| tail.split("\nfunction ").next())
        .expect("globe Volcanic Soil renderer");
    assert!(planet.contains("isVolcano(neighbor?.feature)"));
    assert!(!planet.contains("neighbor?.feature === \"volcano\""));

    // A volcano is the shipped `Features_XP2.Volcano` flag, which rides
    // four features. The roster is the pre-/rules fallback, exactly as the
    // Natural Wonder art table is.
    let helper = EMBEDDED_INDEX
        .split("function isVolcano(feature)")
        .nth(1)
        .and_then(|tail| tail.split('}').next())
        .expect("isVolcano helper");
    assert!(helper.contains("VOLCANO_FEATURES.has(feature)"));
    assert!(helper.contains("RULES.features[feature].volcano"));
    for volcano in [
        "\"volcano\"",
        "\"vesuvius\"",
        "\"kilimanjaro\"",
        "\"eyjafjallajokull\"",
    ] {
        assert!(
            EMBEDDED_INDEX
                .split("const VOLCANO_FEATURES = new Set([")
                .nth(1)
                .and_then(|tail| tail.split("]);").next())
                .expect("volcano roster")
                .contains(volcano),
            "the client's volcano roster is missing {volcano}"
        );
    }
}

#[test]
fn strategic_mountains_and_volcanoes_use_minimal_vector_glyphs() {
    let icon = EMBEDDED_INDEX
        .split("function drawStrategicMountainIcon")
        .nth(1)
        .and_then(|tail| tail.split("function drawFeatureEffects").next())
        .expect("minimal strategic mountain icon renderer");
    assert!(icon.contains("drawMinimalVolcanoCaldera(x, y, STRATEGIC_MOUNTAIN_ICON_SCALE * size,\n                              false, null, true)"));
    assert!(icon.contains("drawMinimalMountainGlyph(x, y, STRATEGIC_MOUNTAIN_ICON_SCALE * size)"));
    assert!(!icon.contains("Atlas"));
    let mountain = EMBEDDED_INDEX
        .split("function drawMinimalMountainGlyph")
        .nth(1)
        .and_then(|tail| tail.split("function drawMinimalVolcanoCaldera").next())
        .expect("minimal mountain silhouette renderer");
    assert!(mountain.contains("const silhouette = () =>"));
    assert!(mountain.contains("cx.fillStyle = \"#8c9991\""));
    assert!(mountain.contains("cx.strokeStyle = \"#263a36\""));
    // The mountain owns nearly the whole usable face: its feet are derived
    // from the lower corners and its peak from the upper point, with room
    // for the outline instead of relying on the flat-map clip.
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_MOUNTAIN_TILE_EDGE_INSET = 1.75;"));
    assert!(EMBEDDED_INDEX.contains("S * SQ3 / 2 - STRATEGIC_MOUNTAIN_TILE_EDGE_INSET"));
    assert!(EMBEDDED_INDEX.contains("S * YS / 2 - STRATEGIC_MOUNTAIN_TILE_EDGE_INSET"));
    assert!(EMBEDDED_INDEX.contains("-S * YS + STRATEGIC_MOUNTAIN_TILE_EDGE_INSET"));
    assert!(EMBEDDED_INDEX
        .contains("STRATEGIC_MOUNTAIN_FOOT_TARGET_X /\n  (STRATEGIC_MOUNTAIN_ICON_SCALE *"));
    assert!(EMBEDDED_INDEX
        .contains("(STRATEGIC_MOUNTAIN_FOOT_TARGET_Y - STRATEGIC_MOUNTAIN_PEAK_TARGET_Y) /"));
    assert!(mountain.contains("cx.scale(k * STRATEGIC_MOUNTAIN_ICON_WIDTH_SCALE,"));
    assert!(mountain.contains("k * STRATEGIC_MOUNTAIN_ICON_HEIGHT_SCALE);"));
    assert!(mountain.contains("cx.translate(0, STRATEGIC_MOUNTAIN_GLYPH_Y_OFFSET);"));
    assert!(mountain.contains("STRATEGIC_MOUNTAIN_SHADOW_Y * iconSize"));

    // The volcano uses the matching lower-left/lower-right vertices (the
    // 8 and 4 o'clock corners) and stops its glowing summit at 90% of the
    // tile's upper half-height. Its shadow stays in raw tile coordinates
    // so the taller cone does not rely on clipping to appear contained.
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_VOLCANO_FOOT_TARGET_X = S * SQ3 / 2;"));
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_VOLCANO_FOOT_TARGET_Y = S * YS / 2;"));
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_VOLCANO_TOP_TARGET_Y = -S * YS * .90;"));
    let volcano = EMBEDDED_INDEX
        .split("function drawMinimalVolcanoCaldera")
        .nth(1)
        .and_then(|tail| tail.split("function drawStrategicMountainIcon").next())
        .expect("minimal volcano caldera renderer");
    assert!(volcano.contains("const silhouette = () =>"));
    assert!(volcano.contains("cx.scale(k * STRATEGIC_VOLCANO_ICON_WIDTH_SCALE,"));
    assert!(volcano.contains("k * STRATEGIC_VOLCANO_ICON_HEIGHT_SCALE);"));
    assert!(volcano.contains("cx.translate(0, STRATEGIC_VOLCANO_GLYPH_Y_OFFSET);"));
    assert!(volcano.contains("STRATEGIC_VOLCANO_SHADOW_Y * iconSize"));
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_VOLCANO_GLYPH_TOP_Y = -73 / 9;"));
    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_VOLCANO_CALDERA_Y ="));
    assert!(volcano.contains("const craterY = strategic ? STRATEGIC_VOLCANO_CALDERA_Y : -6.2;"));
    assert!(volcano.contains("strategic ? \"#ff8a32\" : \"#ed6b35\""));
    assert!(volcano.contains("cx.strokeStyle = \"#e75e31\";"));
    assert!(!volcano.contains("cx.ellipse(0, 1, 9.5, 5.2"));
    assert!(volcano.contains("if (!ice)"));

    let wonder = EMBEDDED_INDEX
        .split("  volcano(x, y, k, art) {")
        .nth(1)
        .and_then(|tail| tail.split("  ruins(x, y, k, art) {").next())
        .expect("minimal Natural Wonder volcano renderer");
    assert!(wonder.contains("drawMinimalVolcanoCaldera(x, y, k, art.ice, art.tint)"));
    assert!(!wonder.contains("drawStrategicVolcanoAtlas"));

    let effects = EMBEDDED_INDEX
        .split("function drawFeatureEffects")
        .nth(1)
        .and_then(|tail| tail.split("function drawStrategicMarsh").next())
        .expect("volcano feature effects renderer");
    assert!(effects.contains("const erupting = t.volcano_state === 2;"));
    assert!(effects.contains("cx.beginPath(); cx.arc(x, y, 11, 0, Math.PI * 2); cx.stroke();"));
    assert!(effects.contains("cx.arc(x, y - 8, 1.35, 0, Math.PI * 2)"));
}

#[test]
fn mountain_and_volcano_tiles_use_minimal_vector_art() {
    assert!(EMBEDDED_INDEX.contains("const MOUNTAIN_TILE_COLOR = \"#49453e\";"));
    assert!(EMBEDDED_INDEX.contains("const VOLCANO_TILE_COLOR = \"#292421\";"));
    assert!(EMBEDDED_INDEX.contains("tile.feature === \"volcano\""));
    assert!(EMBEDDED_INDEX.contains("tileGroundColor(cell.tile, \"#4b5960\")"));
    assert!(EMBEDDED_INDEX.contains("const base = tileGroundColor(t);"));
    assert!(EMBEDDED_INDEX.contains("tileGroundColor(tile, \"#44545a\")"));
    assert!(EMBEDDED_INDEX.contains("const terrainColor = tileGroundColor(t);"));

    assert!(EMBEDDED_INDEX.contains("const STRATEGIC_MOUNTAIN_ICON_SCALE = 1.04;"));
    assert!(EMBEDDED_INDEX.contains("function drawMinimalMountainGlyph"));
    assert!(EMBEDDED_INDEX.contains("function drawMinimalVolcanoCaldera"));
    assert!(!EMBEDDED_INDEX.contains("MOUNTAIN_ATLAS"));
    assert!(!EMBEDDED_INDEX.contains("drawStrategicAtlasCell"));
    assert!(!EMBEDDED_INDEX.contains("drawStrategicMountainFallback"));
    assert!(EMBEDDED_INDEX.contains("drawStrategicMountainIcon(x, y, true);"));
    assert!(EMBEDDED_INDEX.contains("drawStrategicMountainIcon(x, y, false);"));
    assert!(EMBEDDED_INDEX.contains("drawStrategicMountainIcon(0, 0, true, .78);"));
    assert!(EMBEDDED_INDEX.contains("drawStrategicMountainIcon(0, 0, false, .78);"));
}

#[test]
fn instance_tagged_spectator_url_routes_to_the_embedded_page() {
    assert_eq!(request_path("/"), "/");
    assert_eq!(request_path("/?instance=9232"), "/");
    assert_eq!(request_path("/?instance=9232&game=17"), "/");
    assert_eq!(request_path("/state?instance=9232"), "/state");
}

#[test]
fn native_channel_routes_to_the_embedded_page() {
    assert!(viewer_path("/rust"));
    assert!(viewer_path("/rust/"));
    assert!(viewer_path(request_path("/rust?instance=9232&game=17")));
    assert!(!viewer_path("/wasm"));
}

/// The simulator's own pages are the viewer at addresses of their own
/// (operator, 2026-11-26: "maybe change the url for this to be of the form:
/// civvis.ai/edge-of-tomorrow. the others can be civvis.ai/debugger and
/// civvis.ai/doctor-strange"), on a desktop build as on the site.
#[test]
fn the_simulators_pages_route_to_the_embedded_page() {
    for page in [
        "/debugger",
        "/doctor-strange",
        "/doctor-strange-debugger",
        "/edge-of-tomorrow",
        "/moneyball",
        "/three-fronts",
        "/at-worlds-end",
    ] {
        assert!(viewer_path(page), "{page} is not the viewer");
    }
    assert!(viewer_path(request_path("/edge-of-tomorrow?instance=9232")));
    assert!(!viewer_path("/doctor-strange-2"));
}

/// Doctor Strange's climb flips to a log scale (operator, 2026-12-08: "add
/// an option to flip doc strange civvis graph to a log scale on y axis").
#[test]
fn doctor_stranges_climb_flips_to_a_log_scale_up_the_side() {
    // One button in the climb's corner, pressed or not, and the page's one
    // answer to it.
    assert_eq!(
        EMBEDDED_INDEX
            .matches("<button class=\"strange-scale\" data-strange=\"scale\" aria-pressed=\"${strange.log}\"")
            .count(),
        1
    );
    assert!(EMBEDDED_INDEX.contains("else if (action === \"scale\") strangeScaleFlip();"));
    // The log scale is of one more than the number, so none of something
    // has a place on it, and what stands on it reads back as the number.
    let scale = EMBEDDED_INDEX
        .split("function strangeClimbScale(log) {")
        .nth(1)
        .and_then(|tail| tail.split("\nfunction ").next())
        .expect("the climb's scale");
    assert!(scale.contains("if (!log) return {log: false, to: value => value, from: at => at,"));
    assert!(
        scale.contains("const to = value => Math.sign(value) * Math.log10(1 + Math.abs(value));")
    );
    assert!(scale.contains("from: at => Math.sign(at) * (10 ** Math.abs(at) - 1),"));
    // Every point of the climb is put up the side through the scale, and
    // the range it eases in is the scale's own, begun again when it flips.
    assert!(EMBEDDED_INDEX.contains("const scale = strangeClimbScale(strange.log);"));
    assert!(EMBEDDED_INDEX.contains(
        "const py = value => plot.bottom - (scale.to(value) - range.bottom) / Math.max(1e-9, range.top - range.bottom) * (plot.bottom - plot.top);"
    ));
    assert!(EMBEDDED_INDEX
        .contains("strange.climbRange.key === key && strange.climbRange.log === scale.log"));
    let flip = EMBEDDED_INDEX
        .split("function strangeScaleFlip(log = !strange.log) {")
        .nth(1)
        .and_then(|tail| tail.split("\nfunction ").next())
        .expect("the scale's flip");
    assert!(flip.contains("strange.climbRange = null;"));
    // The page remembers which scale it was left on.
    assert!(flip.contains("localStorage.setItem(STRANGE_LOG_KEY, strange.log ? \"1\" : \"0\");"));
    assert!(EMBEDDED_INDEX.contains("log: strangeLogKept(), scaleAt: null,"));
}

#[test]
fn next_spectator_game_preserves_settings_and_watched_player() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    session.set_view_player(Some(1)).unwrap();
    let previous_settings = (
        session.params.num_players,
        session.params.width,
        session.params.height,
        session.params.num_city_states,
        session.params.map_script,
        session.params.game_speed,
        session.params.leader_pool,
        session.params.spectate,
    );

    session
        .start_new_game(&json!({"seed": 2, "force": true}))
        .unwrap();

    assert_eq!(session.params.seed, 2);
    assert_eq!(
        (
            session.params.num_players,
            session.params.width,
            session.params.height,
            session.params.num_city_states,
            session.params.map_script,
            session.params.game_speed,
            session.params.leader_pool,
            session.params.spectate,
        ),
        previous_settings
    );
    assert_eq!(session.state()["view_player"].as_u64(), Some(1));
}

#[test]
fn selected_settings_wait_for_the_next_automatic_game() {
    let mut params = current();
    params.spectate = true;
    let session = Session::new(params);
    let original_seed = session.game.seed;
    let original_script = session.game.map_script;
    let original_speed = session.game.game_speed;
    let shared = shared_for(session);

    shared.stage_next_game_settings(&json!({
        "num_players": 6,
        "map_script": "continents",
        "game_speed": "quick",
        "leader_pool": "historical",
        "victory_conditions": {"culture": false, "score": false},
    }));

    {
        let live = shared.session.lock().unwrap();
        assert_eq!(live.game.seed, original_seed);
        assert_eq!(live.game.map_script, original_script);
        assert_eq!(live.game.game_speed, original_speed);
    }
    assert_eq!(
        decorated_state(&shared)["next_game_settings"],
        json!({
            "seed": 1,
            "players": 6,
            "width": 74,
            "height": 46,
            "city_states": 9,
            "turns": 330,
            "base_ruleset": "civ6",
            "start_era": "ancient",
            "future_era": "classic",
            "turn_structure": "sequential",
            "map": "continents",
            "shape": "flat",
            "poles": "poles",
            "speed": "quick",
            "leader_pool": "historical",
            "teams": [],
            "victories": ["science", "religious", "diplomatic", "domination"],
            "mercy_rule": null,
            "required_victory_types": 1,
        })
    );

    let queued = shared.take_next_game_params();
    assert!(shared
        .session
        .lock()
        .unwrap()
        .start_automatic_next_game(queued));

    let session = shared.session.lock().unwrap();
    assert_ne!(session.game.seed, original_seed);
    assert_eq!(session.params.num_players, 6);
    assert_eq!(session.params.map_script, MapScript::Continents);
    assert_eq!(session.params.game_speed, GameSpeed::Quick);
    assert_eq!(session.params.leader_pool, LeaderPool::ExpandedHistorical);
    assert!(!session.game.victory_conditions.culture);
    assert!(!session.game.victory_conditions.score);
    drop(session);
    // The queue is spent: the world after this one is this one's settings.
    assert!(decorated_state(&shared)["next_game_settings"].is_null());
}

#[test]
fn supervised_result_requires_a_process_successor() {
    let mut params = current();
    params.spectate = true;
    params.supervised = true;
    let mut session = Session::new(params);
    session.game.winner = Some(0);
    let finished_seed = session.game.seed;

    assert!(!session.may_start_automatic_successor());
    assert!(!session.start_automatic_next_game(None));
    assert_eq!(session.game.seed, finished_seed);
    assert!(session.game.is_finished());
}

#[test]
fn automatic_successor_seed_round_trips_exactly_through_javascript() {
    // This is the predecessor from the live failure. Its old full-width
    // successor was 7_959_629_191_918_103_844, which JavaScript rounded
    // before returning it in the painted-frame acknowledgement.
    let predecessor: u64 = 1_785_694_281;
    let old_full_width = predecessor
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    assert!(old_full_width > MAX_EXACT_JAVASCRIPT_INTEGER);

    let successor = automatic_successor_seed(predecessor);
    assert_eq!(successor, old_full_width & MAX_EXACT_JAVASCRIPT_INTEGER);
    assert!(successor <= MAX_EXACT_JAVASCRIPT_INTEGER);
    assert_eq!(successor as f64 as u64, successor);
}

/// The setup panel writes on every `change`, and `startNewSimulation`
/// waits for that write before it asks for the restart — so a settings
/// control that queued behind an AI turn put the restart behind it too.
#[test]
fn settings_are_staged_while_the_simulation_lock_is_held() {
    let mut params = current();
    params.spectate = true;
    let shared = shared_for(Session::new(params));

    let turn_in_flight = shared.session.lock().unwrap();
    let started = Instant::now();
    shared.stage_next_game_settings(&json!({"num_players": 6, "map_script": "continents"}));
    let staged = started.elapsed();

    assert_eq!(shared.staged_next_game_settings()["players"], json!(6));
    assert_eq!(
        shared.staged_next_game_settings()["map"],
        json!("continents")
    );
    assert!(
        staged < Duration::from_millis(50),
        "choosing a setting waited {staged:?} on the turn in flight"
    );
    drop(turn_in_flight);
}

/// A `Shared` around one session. The new-game request deliberately lives
/// beside the simulation rather than inside it, so a test of it needs the
/// same wrapper the server runs behind.
fn shared_for(mut session: Session) -> Arc<Shared> {
    let seed = session.game.seed;
    Arc::new(Shared {
        panes: Default::default(),
        current_seed: AtomicU64::new(seed),
        supervisor_request: Mutex::new(None),
        live_params: Mutex::new(session.params.clone()),
        next_game_params: Mutex::new(session.take_resumed_next_game_params()),
        match_series: Mutex::new(None),
        session: Mutex::new(session),
        pace_ms: AtomicU64::new(0),
        between_game_countdown_ms: AtomicU64::new(DEFAULT_BETWEEN_GAME_COUNTDOWN_MS),
        finale_rearm: AtomicBool::new(false),
        finale_hold: AtomicU64::new(0),
        paused: AtomicBool::new(false),
        restart_in: AtomicU64::new(u64::MAX),
        turn_us: AtomicU64::new(0),
        turn_compute_us: AtomicU64::new(0),
        frame_sequence: AtomicU64::new(0),
        world_epoch: AtomicU64::new(0),
        frame_delivery: Mutex::new(FrameDelivery::default()),
        frame_painted: Condvar::new(),
        simulation_frame_gate: Mutex::new(()),
        latest: Mutex::new(None),
        turn_ready: Condvar::new(),
    })
}

/// What a reader of `/state` actually sees: the session's observation with
/// everything `decorate` attaches from beside it.
fn decorated_state(shared: &Shared) -> Value {
    let mut state = shared.session.lock().unwrap().state();
    super::decorate(&mut state, shared);
    state
}

/// Malformed input reaching an `unwrap` deep in a handler used to panic
/// the worker thread while it held `session.lock()`, which poisoned the
/// mutex: every request behind it hit `.lock().unwrap()` in its turn and
/// panicked too, so one bad request took the whole exhibition offline.
/// `lock_or_recover` is meant to keep the next request served through
/// exactly that. Poison the lock the same way a real panic would — by
/// unwinding through a live guard — then confirm a real request over a
/// real socket still gets a real answer.
#[test]
fn a_poisoned_session_lock_still_serves_the_next_request() {
    let mut params = current();
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_827;
    let shared = shared_for(Session::new(params));

    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
    let port = listener.local_addr().unwrap().port();
    let accept_shared = shared.clone();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let shared = accept_shared.clone();
            std::thread::spawn(move || super::handle(&mut s, &shared));
        }
    });

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "test server never came up");
        std::thread::sleep(Duration::from_millis(20));
    }

    let poisoning = shared.clone();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = poisoning.session.lock().unwrap();
        panic!("test-induced panic while holding the session lock");
    }));
    assert!(
        panicked.is_err(),
        "the deliberate panic should have reached catch_unwind"
    );
    assert!(
        shared.session.is_poisoned(),
        "the panic above should have poisoned the session mutex"
    );

    let status: Value = serde_json::from_str(
        &http_get(port, "/status").expect("a response after the lock was poisoned"),
    )
    .expect("status is JSON");
    assert_eq!(status["seed"], json!(20_260_827));
}

#[test]
fn supervised_new_game_request_normalizes_settings_without_replacing_the_live_game() {
    let mut params = current();
    params.spectate = true;
    params.supervised = true;
    let session = Session::new(params);
    let original_seed = session.game.seed;
    let shared = shared_for(session);

    shared
        .request_supervised_new_game(&json!({
            "mode": "fresh_code",
            "paused": false,
            "replace_world": {
                "server_instance": std::process::id(),
                "seed": original_seed,
            },
            "num_players": 4,
            "map_script": "continents",
            "game_speed": "quick",
            "leader_pool": "historical",
            "victory_conditions": {"culture": false, "score": false},
        }))
        .unwrap();

    let state = decorated_state(&shared);
    assert_eq!(shared.session.lock().unwrap().game.seed, original_seed);
    // The outgoing world stops stepping, and reads as held rather than
    // stalled, without the request ever having touched the session.
    assert!(shared.paused.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(state["spectator_paused"], json!(true));
    // The same request is on the lock-free probe the supervisor polls.
    assert_eq!(
        shared
            .pending_new_game_request()
            .expect("a pending request")["mode"],
        "fresh_code"
    );
    assert_eq!(state["supervisor_request"]["mode"], "fresh_code");
    assert_eq!(state["supervisor_request"]["paused"], false);
    assert_eq!(state["supervisor_request"]["source"], "unknown");
    assert_eq!(
        state["supervisor_request"]["server_instance"].as_u64(),
        Some(std::process::id() as u64)
    );
    assert_eq!(
        state["supervisor_request"]["settings"],
        json!({
            "seed": 1,
            "players": 4,
            "width": 60,
            "height": 38,
            "city_states": 6,
            "turns": 330,
            "base_ruleset": "civ6",
            "start_era": "ancient",
            "future_era": "classic",
            "turn_structure": "sequential",
            "map": "continents",
            "shape": "flat",
            "poles": "poles",
            "speed": "quick",
            "leader_pool": "historical",
            "teams": [],
            "victories": ["science", "religious", "diplomatic", "domination"],
            "mercy_rule": null,
            "required_victory_types": 1,
        })
    );
}

/// The control that leaves a world must not queue behind that world.
///
/// Pressing Restart took the simulation lock, so it waited out whatever AI
/// turn was in flight. On the live exhibition that is not a small wait: a
/// late turn on a 74x46 six-player world held it long enough that `/state`
/// did not answer in 120 seconds and `/status` did not answer in 30, so
/// the page gave up at its own fifteen, cleared the veil and flashed an
/// error — and the supervisor, which read the request out of that same
/// `/state`, never saw one. Holding the lock here is what a turn does.
#[test]
fn a_restart_is_accepted_while_the_simulation_lock_is_held() {
    let mut params = current();
    params.spectate = true;
    params.supervised = true;
    let shared = shared_for(Session::new(params));
    let seed = shared
        .current_seed
        .load(std::sync::atomic::Ordering::Relaxed);

    let turn_in_flight = shared.session.lock().unwrap();
    let started = Instant::now();
    shared
        .request_supervised_new_game(&json!({
            "mode": "restart",
            "paused": false,
            "replace_world": {
                "server_instance": std::process::id(),
                "seed": seed,
            },
        }))
        .expect("a restart is accepted mid-turn");
    let accepted = started.elapsed();

    // And the supervisor can read it without the lock either.
    let pending = shared
        .pending_new_game_request()
        .expect("the supervisor's probe carries the request");
    assert_eq!(pending["mode"], "restart");
    assert!(
        accepted < Duration::from_millis(50),
        "the restart waited {accepted:?} on a turn it exists to abandon"
    );
    drop(turn_in_flight);
}

/// A browser can keep a result callback queued while the supervisor swaps
/// the listening socket to a successor. The callback is allowed to retire
/// only the process and seed it was created for, never the active world it
/// happens to reach later on the same port.
#[test]
fn a_stale_supervised_restart_cannot_replace_the_successor_world() {
    let mut params = current();
    params.spectate = true;
    params.supervised = true;
    let shared = shared_for(Session::new(params));
    let seed = shared
        .current_seed
        .load(std::sync::atomic::Ordering::Relaxed);
    let instance = std::process::id() as u64;

    for request in [
        json!({"mode": "restart", "paused": false}),
        json!({
            "mode": "restart",
            "paused": false,
            "replace_world": {"server_instance": instance, "seed": seed + 1},
        }),
        json!({
            "mode": "restart",
            "paused": false,
            "replace_world": {"server_instance": instance + 1, "seed": seed},
        }),
    ] {
        assert!(shared.request_supervised_new_game(&request).is_err());
    }

    assert!(shared.pending_new_game_request().is_none());
    assert!(!shared.paused.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(
        shared
            .current_seed
            .load(std::sync::atomic::Ordering::Relaxed),
        seed
    );
}

/// World identity prevents an old result page from replacing a successor,
/// but it cannot prove that a callback created for the *current* world had
/// any reason to end it. The browser labels its unattended finale timer so
/// the server can require an actual terminal session for that one source.
#[test]
fn an_automatic_finale_cannot_restart_an_active_supervised_game() {
    let mut params = current();
    params.spectate = true;
    params.supervised = true;
    let shared = shared_for(Session::new(params));
    let seed = shared
        .current_seed
        .load(std::sync::atomic::Ordering::Relaxed);
    let request = json!({
        "mode": "restart",
        "restart_source": "finale_countdown",
        "paused": false,
        "replace_world": {
            "server_instance": std::process::id(),
            "seed": seed,
        },
    });

    assert_eq!(
        shared
            .request_supervised_new_game(&request)
            .expect_err("an active exhibition is not a finale"),
        "automatic restart requires a finished game"
    );
    assert!(shared.pending_new_game_request().is_none());
    assert!(!shared.paused.load(std::sync::atomic::Ordering::Relaxed));

    shared.session.lock().unwrap().game.winner = Some(0);
    shared
        .request_supervised_new_game(&request)
        .expect("the same timer is valid once its exact game is finished");
    let pending = shared
        .pending_new_game_request()
        .expect("the finished game's restart is queued");
    assert_eq!(pending["source"], "finale_countdown");
    assert!(shared.paused.load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn unsupervised_server_rejects_supervisor_new_game_requests() {
    let shared = shared_for(Session::new(current()));
    assert!(shared
        .request_supervised_new_game(&json!({"mode": "fresh_code"}))
        .is_err());
    assert!(shared.pending_new_game_request().is_none());
    assert!(decorated_state(&shared)["supervisor_request"].is_null());
}

/// The supervisor replaces the AI exhibition process by process, so this
/// server may not swap one simulation for another in place. Sitting down
/// to play is the exception the rule exists around: a single-player game
/// is not part of that cycle, so choosing it in the setup panel and
/// starting it takes this process over at once, and the way back to the
/// exhibition is the supervised request it has always been.
#[test]
fn a_supervised_exhibition_hands_its_process_to_a_single_player_game() {
    let mut params = current();
    params.spectate = true;
    params.supervised = true;
    let mut session = Session::new(params);
    let watched = session.game.seed;

    assert!(session
        .start_new_game(&json!({"seed": 7, "spectate": true, "force": true}))
        .is_err());
    assert_eq!(session.game.seed, watched);

    session
        .start_new_game(&json!({"seed": 8, "spectate": false, "force": true}))
        .unwrap();
    assert_eq!(session.game.seed, 8);
    let state = session.state();
    assert_eq!(state["spectate"], json!(false));
    assert_eq!(state["supervised"], json!(true));
    assert!(!state["legal_actions"].as_array().unwrap().is_empty());

    let shared = shared_for(session);
    assert!(shared
        .request_supervised_new_game(&json!({
            "mode": "restart",
            "paused": false,
            "replace_world": {
                "server_instance": std::process::id(),
                "seed": 8,
            },
        }))
        .is_ok());
}

/// "One more turn" on a game somebody is playing. The victory that ended
/// it can be declared on any seat's turn, so the round is usually parked
/// on an agent when the result appears; coming back live there would hand
/// the person a board that refuses every action they take.
#[test]
fn playing_on_returns_the_round_to_the_person_at_the_keyboard() {
    let mut params = current();
    params.max_turns = 40;
    let mut session = Session::new(params);
    session.game.turn = 12;
    session.game.current = 1;
    session.game.winner = Some(1);
    session.game.victory_type = Some("science".to_string());

    assert!(session.play_on(PlayOnMode::UntilNextVictory));
    assert_eq!(session.game.current, 0);
    assert!(session.game.winner.is_none());
    assert_eq!(session.game.max_turns, 40);
    assert_eq!(session.game.turn_limit(), None);
    let state = session.state();
    assert!(state["winner"].is_null());
    assert_eq!(state["decided"]["victory_type"], json!("science"));
    assert_eq!(state["decided"]["turn"], json!(12));
    assert_eq!(state["decided"]["mode"], json!("until_next_victory"));
    assert!(state["turn_limit"].is_null());
    // A live game has nothing to play on past, and says so rather than
    // quietly granting turns nobody won.
    assert!(!session.play_on(PlayOnMode::Indefinite));
}

#[test]
fn next_game_drops_a_watched_player_that_is_not_in_the_new_world() {
    let mut params = current();
    params.num_players = 4;
    params.width = 30;
    params.height = 20;
    params.spectate = true;
    let mut session = Session::new(params);
    session.set_view_player(Some(3)).unwrap();

    session
        .start_new_game(&json!({"num_players": 2, "seed": 2, "force": true}))
        .unwrap();

    assert!(session.state()["view_player"].is_null());
}

#[test]
fn state_identifies_the_running_server_instance() {
    let state = Session::new(current()).state();
    assert_eq!(
        state["server_instance"].as_u64(),
        Some(std::process::id() as u64)
    );
    assert!(state["quick_deals"].is_array());
    assert!(state["active_trade_deals"].is_array());
    assert!(state["me"]["resources"].is_array());
}

/// The game a first visit to the site opens on is one the fitted victory
/// clocks were recorded at, so its Closest victory column reads them. A
/// change to the opening world that takes it off the recorded tables puts
/// the column back on the forecaster, and should be seen here first.
#[test]
fn a_first_visits_game_reads_the_fitted_victory_clocks() {
    let session = Session::new(stock_opening_params(20_261_223));
    assert!(crate::ai::AdvancedAi::victory_clocks_are_fitted(
        &session.game
    ));
}

/// The standings' Closest victory column reads `victory_eta`: every road to a
/// win the victory planner can put a clock on, as `[victory, turns]` pairs,
/// soonest first. The spectator is owed every major's; a seated player is
/// owed only their own, since a rival's is priced off what fog hides.
#[test]
fn closest_victory_reaches_every_major_for_the_spectator_and_only_your_seat_in_play() {
    const ROADS: [&str; 6] = [
        "science",
        "culture",
        "religious",
        "diplomatic",
        "domination",
        "score",
    ];
    let well_formed = |eta: &Value| {
        let pairs = eta.as_array().expect("victory_eta is a list");
        let turns: Vec<i64> = pairs
            .iter()
            .map(|pair| {
                assert!(ROADS.contains(&pair[0].as_str().unwrap()), "{pair}");
                let turns = pair[1].as_i64().unwrap();
                assert!(turns >= 0, "{pair}");
                turns
            })
            .collect();
        assert!(
            turns.windows(2).all(|w| w[0] <= w[1]),
            "soonest first: {eta}"
        );
    };

    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    while session.game.turn < 30 && !session.game.is_finished() {
        session.step();
    }
    let majors = session
        .game
        .players
        .iter()
        .filter(|seat| !seat.is_minor && !seat.is_barbarian && seat.alive)
        .count();
    // On a map this small no road has a clock on it thirty turns in: at
    // today's science the race is more than the planner's ten thousand turns
    // away. A seat holding the whole tree has only the launches left to
    // build, which the planner can always price.
    let tree: Vec<_> = session
        .game
        .rules
        .techs
        .iter()
        .map(|(tech, _)| *tech)
        .collect();
    for tech in tree {
        session.game.players[0].techs.insert(tech);
    }
    let state = session.state();
    let mut annotated = 0;
    for player in state["players"].as_array().unwrap() {
        let minor = player["is_minor"] == json!(true) || player["is_barbarian"] == json!(true);
        if minor || player["alive"] == json!(false) {
            assert!(player["victory_eta"].is_null(), "{}", player["civ"]);
            continue;
        }
        annotated += 1;
        let id = player["id"].as_u64().unwrap() as usize;
        well_formed(&player["victory_eta"]);
        // The head is the soonest published clock.
        let soonest = crate::ai::AdvancedAi::victory_clocks(&session.game, id)
            .into_iter()
            .filter_map(|forecast| forecast.finish_turn)
            .map(|finish| (finish - f64::from(session.game.turn)).max(0.0).round() as i64)
            .min();
        assert_eq!(
            player["victory_eta"][0][1].as_i64(),
            soonest,
            "{}",
            player["civ"]
        );
    }
    assert_eq!(
        annotated, majors,
        "every living major is annotated above the world"
    );
    assert!(
        state["players"][0]["victory_eta"]
            .as_array()
            .unwrap()
            .iter()
            .any(|pair| pair[0] == "science"),
        "the seat holding the whole tree has a clock on the space race"
    );

    let state = Session::new(current()).state();
    for player in state["players"].as_array().unwrap() {
        if player["id"] == json!(0) {
            well_formed(&player["victory_eta"]);
        } else {
            assert!(
                player["victory_eta"].is_null(),
                "a rival's road stays under your fog"
            );
        }
    }
}

/// Turns to victory for a civilization that has won are 0, on the road it
/// won by, whatever the clocks would still say about its board. Everybody
/// else keeps an estimate, and a world played on past its result is a race
/// again.
#[test]
fn the_winners_closest_victory_is_the_one_it_won_at_zero_turns() {
    // A game played to its real end: the turn limit's Score victory.
    let mut params = current();
    params.spectate = true;
    params.max_turns = 12;
    let mut session = Session::new(params);
    while !session.game.is_finished() {
        session.step();
    }
    let winner = session.game.winner.expect("the turn limit names a winner");
    let state = session.state();
    assert_eq!(state["victory_type"], json!("score"));
    assert_eq!(
        state["players"][winner]["victory_eta"],
        json!([["score", 0]])
    );

    // Every kind of ending, on a board its clocks put far from any of them.
    for won in [
        "science",
        "culture",
        "religious",
        "diplomatic",
        "domination",
        "score",
        crate::game::MERCY_VICTORY,
        crate::game::LAST_CIV_VICTORY,
    ] {
        let mut params = current();
        params.spectate = true;
        let mut session = Session::new(params);
        session.game.winner = Some(1);
        session.game.victory_type = Some(won.to_string());
        let state = session.state();
        assert_eq!(state["players"][1]["victory_eta"], json!([[won, 0]]));
        assert_ne!(
            state["players"][0]["victory_eta"],
            json!([[won, 0]]),
            "the loser has not won"
        );

        assert!(session.play_on(PlayOnMode::UntilNextVictory));
        assert_ne!(
            session.state()["players"][1]["victory_eta"],
            json!([[won, 0]]),
            "playing on puts the estimate back"
        );
    }

    // A team wins together, and a seated player is told of a rival's win.
    let mut params = current();
    params.num_players = 4;
    params.width = 30;
    params.height = 20;
    params.teams = vec![Some(0), Some(1), Some(0), Some(1)];
    let mut session = Session::new(params);
    session.game.winner = Some(1);
    session.game.victory_type = Some("culture".to_string());
    let state = session.state();
    for player in state["players"].as_array().unwrap() {
        match player["id"].as_u64().unwrap() {
            1 | 3 => assert_eq!(player["victory_eta"], json!([["culture", 0]])),
            0 => assert_ne!(player["victory_eta"], json!([["culture", 0]])),
            _ => assert!(player["victory_eta"].is_null(), "{}", player["civ"]),
        }
    }
}

#[test]
fn spectator_state_reports_the_pause_liveness_signal() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    let state = session.state();
    assert_eq!(state["spectator_paused"].as_bool(), Some(false));
    assert!(state["view_player"].is_null());
    assert_eq!(
        state["visible"].as_array().unwrap().len(),
        state["map"]["tiles"].as_array().unwrap().len()
    );
    assert!(state["units"]
        .as_array()
        .unwrap()
        .iter()
        .all(|unit| unit.get("reachable").is_none()));
    assert!(state["players"][0]["ai_strategy"].is_null());
    assert!(state["players"][0]["ai_plan"].is_null());
    assert!(state["players"][0]["ai_name"]
        .as_str()
        .is_some_and(|name| name != "AI player"));
    session.step();
    let stepped = session.state();
    // Which plan seat 0 opens with follows the published Elo order (the
    // watched table seats the top four agents), so read it back rather than
    // pin it: the handle and the expanded plan must both follow it.
    let strategy = stepped["players"][0]["ai_strategy"]
        .as_str()
        .expect("a stepped seat reports its grand strategy");
    assert_eq!(
        stepped["players"][0]["ai_name"],
        generated_ai_name(session.game.seed, 0, Some(strategy))
    );
    // The expanded HUD card reads the whole plan, not just its label.
    let plan = &stepped["players"][0]["ai_plan"];
    assert_eq!(plan["strategy"], strategy);
    assert!(plan["desired_cities"].as_u64().is_some());
    assert!(plan["assessed_turn"].as_u64().is_some());
    assert!(plan["forces"].is_array());
}

/// The AI strategy dossier reads one civilization's plan beside what it
/// is actually spending its science and culture on. The observation only
/// ever carries the *observed* seat's study, in `me`, and above the world
/// there is no observed seat — so the omniscient view names every major's.
///
/// Only that view. Watching as one civilization means seeing what it can
/// see, and a rival's laboratory is not on that list; the panel's picker
/// collapses to the one seat precisely because the wire gives it one.
#[test]
fn only_the_omniscient_view_reads_a_rivals_laboratory() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    // A world at turn 0 has chosen nothing yet.
    for _ in 0..8 {
        session.step();
    }
    let omniscient = session.state();
    let majors = || {
        omniscient["players"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["is_minor"] == json!(false) && p["is_barbarian"] == json!(false))
    };
    assert!(majors().count() > 1, "a table needs rivals to withhold");
    assert!(
        majors().any(|p| p["research"].is_string()),
        "somebody has picked a technology by turn 8"
    );
    for player in majors() {
        for field in [
            "research",
            "research_progress",
            "research_boosted",
            "civic",
            "civic_progress",
            "civic_boosted",
        ] {
            assert!(
                player.get(field).is_some(),
                "the omniscient view owes {} its {field}",
                player["civ"]
            );
        }
        assert!(player["research_boosted"].is_boolean());
        assert!(player["civic_boosted"].is_boolean());
        assert!(player["research_progress"].is_number());
    }
    // A city-state has no research panel to fill and is not annotated.
    for player in omniscient["players"].as_array().unwrap() {
        if player["is_minor"] == json!(true) || player["is_barbarian"] == json!(true) {
            assert!(player.get("research").is_none());
        }
    }

    session.set_view_player(Some(1)).unwrap();
    let watched = session.state();
    for player in watched["players"].as_array().unwrap() {
        assert!(
            player.get("research").is_none() && player.get("civic").is_none(),
            "watching as one civilization must not read {}'s laboratory",
            player["civ"]
        );
    }
    // The watched seat still reads its own out of `me`, as it always has.
    assert!(watched["me"].get("research").is_some());
    assert!(watched["me"]["boosted_techs"].is_array());
}

#[test]
fn spectator_can_view_any_major_through_that_players_fog() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    let omniscient = session.state();

    session.set_view_player(Some(1)).unwrap();
    let player_view = session.state();
    assert_eq!(player_view["player"].as_u64(), Some(1));
    assert_eq!(player_view["view_player"].as_u64(), Some(1));
    assert!(
        player_view["visible"].as_array().unwrap().len()
            < omniscient["visible"].as_array().unwrap().len()
    );
    assert!(
        player_view["map"]["tiles"].as_array().unwrap().len()
            < omniscient["map"]["tiles"].as_array().unwrap().len()
    );
    assert!(player_view["units"]
        .as_array()
        .unwrap()
        .iter()
        .all(|unit| unit.get("reachable").is_none()));

    session.set_view_player(None).unwrap();
    assert!(session.state()["view_player"].is_null());
}

#[test]
fn selecting_any_ranked_player_promotes_the_live_match_to_spectator_mode() {
    for pid in 0..current().num_players {
        let mut session = Session::new(current());
        assert!(!session.params.spectate);
        let omniscient_tile_count = session.game.map.tiles.len();

        session.set_view_player(Some(pid)).unwrap();
        let player_view = session.state();

        assert!(session.params.spectate);
        assert_eq!(player_view["spectate"].as_bool(), Some(true));
        assert_eq!(player_view["player"].as_u64(), Some(pid as u64));
        assert_eq!(player_view["view_player"].as_u64(), Some(pid as u64));
        assert!(player_view["map"]["tiles"].as_array().unwrap().len() < omniscient_tile_count);
    }
}

#[test]
fn selecting_all_players_promotes_the_live_match_to_omniscient_spectator_mode() {
    let mut session = Session::new(current());
    assert!(!session.params.spectate);

    session.set_view_player(None).unwrap();
    let spectator_view = session.state();

    assert!(session.params.spectate);
    assert_eq!(spectator_view["spectate"].as_bool(), Some(true));
    assert!(spectator_view["view_player"].is_null());
    assert_eq!(
        spectator_view["visible"].as_array().unwrap().len(),
        session.game.map.tiles.len()
    );
}

#[test]
fn spectator_view_rejects_non_major_and_unknown_players() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    let minor = session
        .game
        .players
        .iter()
        .find(|player| player.is_minor || player.is_barbarian)
        .unwrap()
        .id;

    assert!(session.set_view_player(Some(minor)).is_err());
    assert!(session.set_view_player(Some(usize::MAX)).is_err());
    assert!(session.state()["view_player"].is_null());
}

#[test]
fn result_countdown_cannot_replace_an_active_successor() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    let original_seed = session.game.seed;
    let guarded = json!({
        "seed": 2,
        "spectate": true,
        "replace_finished": {
            "seed": original_seed,
            "server_instance": std::process::id()
        }
    });

    assert!(session.start_new_game(&guarded).is_err());
    assert_eq!(session.game.seed, original_seed);
    assert!(session
        .start_new_game(&json!({"seed": 4, "spectate": true}))
        .is_err());
    assert_eq!(session.game.seed, original_seed);

    assert!(session
        .start_new_game(&json!({"seed": 5, "spectate": true, "force": true}))
        .is_ok());
    assert_eq!(session.game.seed, 5);

    session.game.winner = Some(0);
    let guarded = json!({
        "seed": 2,
        "spectate": true,
        "replace_finished": {
            "seed": 5,
            "server_instance": std::process::id()
        }
    });
    session.params.supervised = true;
    assert!(session.start_new_game(&guarded).is_err());
    assert_eq!(session.game.seed, 5);
    assert!(session
        .start_new_game(&json!({"seed": 6, "spectate": true, "force": true}))
        .is_err());
    assert_eq!(session.game.seed, 5);
    session.params.supervised = false;
    assert!(session.start_new_game(&guarded).is_ok());
    assert_eq!(session.game.seed, 2);

    session.game.winner = Some(0);
    let stale = json!({
        "seed": 3,
        "spectate": true,
        "replace_finished": {
            "seed": 2,
            "server_instance": u64::from(std::process::id()) + 1
        }
    });
    assert!(session.start_new_game(&stale).is_err());
    assert_eq!(session.game.seed, 2);
}

#[test]
fn spectator_state_uses_a_major_viewpoint_during_barbarian_turns() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    let barbarian = session
        .game
        .players
        .iter()
        .find(|player| player.is_barbarian)
        .unwrap()
        .id;
    session.game.current = barbarian;

    let state = session.state();
    let viewer = state["player"].as_u64().unwrap() as usize;
    assert!(!session.game.players[viewer].is_minor);
    assert!(!session.game.players[viewer].is_barbarian);
    assert!(session.game.players[viewer].alive);
}

#[test]
fn spectator_chronicle_reports_world_milestones_once() {
    let mut params = current();
    params.spectate = true;
    let mut session = Session::new(params);
    let game = &mut session.game;
    let first_pos = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .map(|unit| game.units[&unit].pos)
        .unwrap();
    let second_pos = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .map(|unit| game.units[&unit].pos)
        .unwrap();
    let first_city = game.found_city_for(0, first_pos, Some("Alpha".to_string()));
    let captured_city = game.found_city_for(1, second_pos, Some("Beta".to_string()));
    let before = ChronicleSnapshot::capture(game);
    let mut chronicle = ChronicleState::from_game(game);

    let district_pos = game.cities[&first_city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != first_pos)
        .unwrap();
    game.cities
        .get_mut(&first_city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), district_pos);
    game.cities
        .get_mut(&first_city)
        .unwrap()
        .wonders
        .insert(crate::name!("pyramids"), district_pos);
    game.cities
        .get_mut(&first_city)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    game.cities.get_mut(&first_city).unwrap().pop = 4;
    game.players[0].religion = Some("Test Faith".to_string());
    game.players[0].government = Some("classical_republic".to_string());
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    game.players[0].civics.insert(crate::name!("drama_poetry"));
    let city_state = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .map(|player| player.id)
        .unwrap();
    game.players[0].envoys.push((city_state, 3));
    {
        let city = game.cities.get_mut(&captured_city).unwrap();
        city.owner = 0;
        city.occupied_from = Some(1);
    }

    let after = ChronicleSnapshot::capture(game);
    let events = chronicle_world_events(
        &before,
        &after,
        0,
        &[Action::KeepCity {
            city: captured_city,
        }],
        &mut chronicle,
    );
    let event_types: Vec<_> = events
        .iter()
        .filter_map(|event| event["type"].as_str())
        .collect();
    for expected in [
        "wonder_built",
        "religion_founded",
        "district_first",
        "building_first",
        "population_milestone",
        "city_captured",
        "suzerain_changed",
        "government_changed",
    ] {
        assert!(
            event_types.contains(&expected),
            "missing {expected}: {events:?}"
        );
    }
    assert_eq!(
        events
            .iter()
            .filter(|event| event["type"] == "era_first")
            .count(),
        2,
        "technology and civics should each announce their Classical leader"
    );

    let later = ChronicleSnapshot::capture(game);
    let repeat = chronicle_world_events(&after, &later, 0, &[], &mut chronicle);
    assert!(
        repeat.is_empty(),
        "unchanged milestones repeated: {repeat:?}"
    );
}

#[test]
fn spectator_chronicle_tracks_war_declarations_losses_and_peace() {
    let mut game = Session::new(current()).game;
    let defeated = game
        .units
        .values()
        .find(|unit| unit.owner == 1 && game.rules.units[unit.kind].class == "military")
        .map(|unit| unit.id)
        .expect("player two starts with a military unit");
    let before = ChronicleSnapshot::capture(&game);
    let mut chronicle = ChronicleState::from_game(&game);

    game.at_war.insert((0, 1));
    game.remove_unit(defeated);
    let after_battle = ChronicleSnapshot::capture(&game);
    let events = chronicle_world_events(
        &before,
        &after_battle,
        0,
        &[Action::DeclareWar { player: 1 }],
        &mut chronicle,
    );
    assert!(events.iter().any(|event| event["type"] == "war_started"));
    let progress = events
        .iter()
        .find(|event| event["type"] == "war_progress")
        .expect("a destroyed military unit advances the war chronicle");
    assert_eq!(progress["defender_units_lost"], 1);
    assert_eq!(progress["aggressor_units_lost"], 0);

    game.at_war.remove(&(0, 1));
    let after_peace = ChronicleSnapshot::capture(&game);
    let peace = chronicle_world_events(
        &after_battle,
        &after_peace,
        0,
        &[Action::MakePeace { player: 1 }],
        &mut chronicle,
    );
    let ended = peace
        .iter()
        .find(|event| event["type"] == "war_ended")
        .expect("peace concludes the running war chronicle");
    assert_eq!(ended["defender_units_lost"], 1);
}

#[test]
fn loading_a_human_save_from_the_exhibition_returns_control_to_the_player() {
    let human = Session::new(current());
    let saved = crate::protocol::save_value(&human.game).unwrap();
    let mut exhibition = current();
    exhibition.spectate = true;
    exhibition.seed = 42;

    // The named native save and the uploaded/WASM route restore the same
    // control mode, regardless of which world is currently on screen.
    let named = Session::from_saved_game(exhibition.clone(), human.game.clone());
    assert!(!named.params.spectate);
    let mut uploaded = Session::new(exhibition);
    crate::routes::load_uploaded(&mut uploaded, &json!({"game": saved})).unwrap();
    assert_eq!(uploaded.state()["spectate"], false);
    assert_eq!(uploaded.game.seed, human.game.seed);
    assert_eq!(uploaded.game.turn, human.game.turn);
    assert_eq!(uploaded.game.current, human.game.current);
    assert!(uploaded.game.human_seats.contains(&0));
    assert!(!uploaded.state()["legal_actions"]
        .as_array()
        .unwrap()
        .is_empty());
    let outcome = crate::routes::action(&mut uploaded, &json!({"action": {"type": "end_turn"}}));
    assert!(outcome.out["error"].is_null(), "{}", outcome.out);
    assert_eq!(uploaded.game.turn, human.game.turn + 1);
    assert_eq!(uploaded.game.current, 0);
}

#[test]
fn loading_an_exhibition_save_does_not_invent_a_human_seat() {
    let mut exhibition = current();
    exhibition.spectate = true;
    let game = Session::new(exhibition).game;
    let restored = Session::from_saved_game(current(), game);
    assert!(restored.params.spectate);
    assert!(restored.game.human_seats.is_empty());
}

#[test]
fn restored_session_preserves_progress_and_derives_its_world_settings() {
    let mut game = Session::new(current()).game;
    game.turn = 37;
    game.current = 1;
    let mut wrong = current();
    wrong.num_players = 12;
    wrong.width = 106;
    wrong.height = 66;
    wrong.num_city_states = 18;

    let restored = Session::from_game(wrong, game);
    assert_eq!((restored.game.turn, restored.game.current), (37, 1));
    assert_eq!(restored.params.num_players, 2);
    assert_eq!((restored.params.width, restored.params.height), (20, 14));
    assert_eq!(restored.params.num_city_states, 1);
}

/// The single-player turn loop is a promise to the player, not an
/// implementation detail: the End Turn button says what the game is
/// waiting on, `Enter` walks those blockers in a fixed order and only
/// ends the turn once none are left, and a unit under a standing order
/// stops being counted. `docs/SINGLE_PLAYER.md` states the contract.
/// A Civ 6 lobby asks who you are and how hard the rivals play, and it
/// can open a game you saved. The browser could do none of those: single
/// player was disabled in the mode select, and `/new`'s `difficulty` and
/// `civs` and the save endpoints had no control anywhere.
#[test]
fn browser_sets_up_and_reopens_a_single_player_game() {
    for piece in [
        "id=\"leader\"",
        "id=\"difficulty\"",
        "id=\"mapseed\"",
        "id=\"saves-group\"",
        "function syncSetupMode()",
        "async function refreshSaves()",
        "async function loadSave(name)",
        "async function writeSave()",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the setup screen is missing {piece}"
        );
    }
    // The leader picker follows the live roster API, while difficulty is
    // still supplied by the active ruleset; neither is a hardcoded list.
    assert!(EMBEDDED_INDEX.contains("RULES.leader_pools"));
    assert!(
        EMBEDDED_INDEX.contains("RULES.difficulties && typeof RULES.difficulties === \"object\"")
    );
    // A spectated world has nobody to hand a leader or a handicap to, and
    // neither has a Civilization VI run — its seat's civilization is dealt
    // by that game. Its *difficulty* still travels, because that is the one
    // setting the mode exists for.
    assert!(EMBEDDED_INDEX.contains(
        "...(humanPlayers === \"ai_sim\"\n            ? (leaderSelection === \"custom\" ? {civs: customCivs} : {})"
    ));
    assert!(EMBEDDED_INDEX.contains(": {civs: civ6 || !leader ? [] : [leader], difficulty})"));
    // The seed is a common world setting, while the leader and difficulty
    // above remain the single-player additions. City-states follow the
    // selected map-size profile, and the turn cap follows the selected
    // game speed; neither needs a separate control.
    //
    // The seed is also the one setting the panel does not adopt from the
    // world on screen. Copying it into the field made "Restart sim · same
    // settings" send it straight back, so the restart replayed the identical
    // map with the identical civilizations instead of starting a new game.
    // The field is blanked for every new world, the staged queue's seed
    // (always present, the live world's own by default) is not read back
    // into it, and the world's seed is named under the field with one
    // control that asks for it on purpose.
    assert!(EMBEDDED_INDEX.contains("showWorldSeed(st.seed);"));
    assert!(!EMBEDDED_INDEX.contains("setOptionalWorldNumber"));
    let show_seed = EMBEDDED_INDEX
        .split_once("function showWorldSeed(seed) {")
        .and_then(|(_, tail)| tail.split_once("\n}\n"))
        .expect("the panel names the world's seed")
        .0;
    assert!(show_seed.contains("if (input) input.value = \"\";"));
    assert!(show_seed.contains("if (line) line.hidden = !known;"));
    let queued = EMBEDDED_INDEX
        .split_once("function applyQueuedSimulationSettings(settings) {")
        .and_then(|(_, tail)| tail.split_once("\n}\n"))
        .expect("the panel reads the staged queue back")
        .0;
    assert!(!queued.contains("mapseed"));
    assert!(EMBEDDED_INDEX.contains(
        "<small class=\"setup-number-hint\" id=\"mapseed-current\" hidden>This world is seed <b id=\"mapseed-current-value\"></b>"
    ));
    assert!(
        EMBEDDED_INDEX.contains("#newgame-options .setup-number-hint[hidden] { display: none; }")
    );
    assert!(EMBEDDED_INDEX
        .contains("document.getElementById(\"mapseed-replay\").onclick = replayShownWorldSeed;"));
    let replay = EMBEDDED_INDEX
        .split_once("function replayShownWorldSeed() {")
        .and_then(|(_, tail)| tail.split_once("\n}\n"))
        .expect("the panel can ask for this world again")
        .0;
    assert!(replay.contains("input.value = String(shownWorldSeed);"));
    assert!(replay.contains("stageSelectedSimulationSettings();"));
    // With the field blank, the start control rolls the seed itself.
    assert!(EMBEDDED_INDEX.contains("seed: settings.seed ?? Math.floor(Math.random() * 1e9)"));
    assert!(EMBEDDED_INDEX.contains("? \"Start a new game with the selected settings\""));
    assert!(
        EMBEDDED_INDEX.contains(": \"Start a new game with the same settings, on a fresh map\");")
    );
    // A build without the save endpoints hides the group rather than
    // offering one that cannot work.
    assert!(EMBEDDED_INDEX.contains("catch (error) { group.style.display = \"none\";"));
}

/// Choosing single player and pressing the one start control on screen
/// must open that game — on the supervised exhibition too, where every
/// simulation is a fresh process but a human game takes this one over.
/// The control itself persists when the world changes; only its presentation
/// transforms. The setup panel also offers the same action beside its choices.
#[test]
fn browser_transforms_restart_control_for_single_player() {
    assert!(EMBEDDED_INDEX
        .contains("const supervised = !!(state && state.supervised) && payload.spectate;"));
    // Only a world that is definitely spectated leaves this a restart.
    assert!(EMBEDDED_INDEX.contains("const human = settings.spectate !== true;"));
    // Choosing single player renames that control after the game it opens,
    // rather than leaving "Restart sim" over a single-player subtitle.
    assert!(EMBEDDED_INDEX.contains("<span class=\"lbl\">Restart sim</span>"));
    assert!(EMBEDDED_INDEX.contains("button.classList.toggle(\"human-start\", human);"));
    assert!(EMBEDDED_INDEX.contains("? \"Start new game\""));
    assert!(EMBEDDED_INDEX
        .contains(".spec-controls #restart-sim.human-start::before { content: \"▶\";"));
    // It shares the row with Pause/Resume rather than displacing it: keep
    // watching or leave for your own game is one decision, so the two read
    // as a pair. The row goes uneven instead — Pause keeps just enough for
    // its own label and the start takes the rest — and the start stays the
    // only gold button on it, since two would leave neither reading as the
    // one to press.
    assert!(EMBEDDED_INDEX.contains(
        ".spec-controls:has(#restart-sim.human-start) { grid-template-columns: 96px minmax(0, 1fr); }"
    ));
    assert!(EMBEDDED_INDEX
        .contains(".spec-controls:has(#restart-sim.human-start) #specpause.primary {"));
    assert!(
        EMBEDDED_INDEX.contains("document.getElementById(\"specbar\").style.display = \"block\";")
    );
    // Adopting the running mode still re-reads the panel and relabels the
    // control, so the world that just arrived is described by the control
    // that will replace it.
    assert!(EMBEDDED_INDEX.contains("syncSetupMode();\n  updateRestartSimulationButton();"));
    assert!(EMBEDDED_INDEX.contains("body:not(.watching-sim) .spec-controls:has(#restart-sim) {"));
    assert_eq!(EMBEDDED_INDEX.matches("id=\"restart-sim\"").count(), 1);
    assert!(!EMBEDDED_INDEX.contains("id=\"startgame\""));
    assert!(EMBEDDED_INDEX.contains("document.body.classList.toggle(\"watching-sim\", SPEC);"));
    // Leader and difficulty still do follow the selection. The leader row
    // carries a second class because a third mode hides it for a different
    // reason — see `browser_keeps_the_civilization_vi_mode_available_for_verification`.
    assert!(EMBEDDED_INDEX.contains("body.spectating .human-setting { display: none; }"));
    assert!(EMBEDDED_INDEX.contains("class=\"small human-setting civ6-hidden\""));
    assert!(EMBEDDED_INDEX.contains("class=\"small human-setting\""));
    // Settings staged for the next simulation describe a spectated world,
    // so they may only adopt that mode while one is on screen.
    assert!(EMBEDDED_INDEX
        .contains("if (SPEC) document.getElementById(\"humanplayers\").value = \"ai_sim\";"));
}

/// The verification-only mode plays the other game, so the panel it is
/// chosen in has to stop describing one of ours.
///
/// Every assertion here is a setting that would otherwise stay on screen
/// and be silently dropped. `CivvisControlSetup.lua` writes ruleset, map,
/// size, difficulty and speed into Civilization VI and nothing else, so a
/// leader, a team, a start era or a victory condition offered in this mode
/// is a promise about the run that the run does not keep — and the run
/// takes hours to disprove it.
#[test]
fn browser_keeps_the_civilization_vi_mode_available_for_verification() {
    // This route remains selectable by verification, but it is not a
    // public choice in the left-panel game-mode list.
    assert!(EMBEDDED_INDEX.contains(
        "<option value=\"civ6\" hidden>Play Firaxis Civ 6 with computer control</option>"
    ));
    // A third body state, not a variation on either of the other two.
    assert!(EMBEDDED_INDEX.contains("document.body.classList.toggle(\"playing-civ6\", civ6);"));
    assert!(EMBEDDED_INDEX.contains("body.playing-civ6 .civ6-hidden { display: none; }"));
    // Exactly the rows that are not carried, and no others. Difficulty is
    // deliberately absent: it is the setting the mode exists for.
    for row in [
        "class=\"small civ6-hidden tactics-only\">Game mode",
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"20\"", // teams
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"30\"", // leader pool
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"40\"", // leader selection
        "class=\"custom-leader-selection game-advanced-setting civ6-hidden\"", // custom table
        "class=\"small human-setting civ6-hidden\"",
        "class=\"small civ6-hidden tactics-hidden\">World shape",
        "class=\"small game-advanced-setting civ6-hidden tactics-hidden\" data-advanced-order=\"50\"", // thermal
        "class=\"overlay-options game-advanced-setting civ6-hidden tactics-hidden\"", // wraparound
        "class=\"small game-advanced-setting civ6-hidden\" data-advanced-order=\"60\"", // map seed
        "class=\"small civ6-hidden tactics-hidden\">Start era",
        "class=\"victory-options civ6-hidden\"",
        "class=\"advanced-settings civ6-hidden\" id=\"game-mod-settings\"",
    ] {
        assert!(EMBEDDED_INDEX.contains(row), "{row} is not hidden in the Civ 6 mode");
    }
    assert!(!EMBEDDED_INDEX.contains("class=\"small human-setting civ6-hidden\">Difficulty"));
    // The map control becomes the other game's roster rather than a
    // filtered copy of ours; neither list contains the other.
    assert!(EMBEDDED_INDEX.contains("function syncMapRoster(civ6, tactics)"));
    assert!(EMBEDDED_INDEX.contains("const carried = maps.find(map => map.civvis === chosen);"));
    // The one start control is named after the game it starts.
    assert!(EMBEDDED_INDEX.contains("? \"Play Firaxis Civ 6\""));
    assert!(EMBEDDED_INDEX
        .contains("if (readSetting(\"humanplayers\") === \"civ6\") { startCiv6Game(); return; }"));
    assert!(EMBEDDED_INDEX.contains("await fetchJSON(\"/civ6/start\", {method: \"POST\","));
    // A refusal is shown rather than hidden. A run that silently never
    // starts is how a dead Steam client cost eleven ladder attempts.
    assert!(EMBEDDED_INDEX.contains("civ6Status = await fetchJSON(\"/civ6\");"));
    assert!(EMBEDDED_INDEX.contains("`Cannot start: ${status.blocked}`"));
    assert!(EMBEDDED_INDEX.contains("button.disabled = blocked || !!setupError;"));
}

/// The verification-only mode is available on every computer and refused
/// on the ones that cannot run it, so both of its endpoints always answer
/// — and the refusal is a sentence a person can act on rather than a
/// missing response.
#[test]
fn the_civ6_endpoints_answer_on_any_host() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.spectate = true;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_731;
    std::thread::spawn(move || super::serve_with_game(port, false, params, None, true));
    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(Instant::now() < deadline, "the server never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    let json_at = |target: &str| -> Value {
        serde_json::from_str(&http_get(port, target).expect(target)).expect(target)
    };

    let host = json_at("/civ6");
    assert!(host["ready"].is_boolean(), "{host}");
    assert_eq!(host["ready"].as_bool(), Some(host["blocked"].is_null()));
    if let Some(blocked) = host["blocked"].as_str() {
        assert!(
            !blocked.is_empty() && !blocked.contains('\n'),
            "{blocked:?}"
        );
    }
    // The other game's vocabulary rides on the ruleset, because it never
    // changes while a server runs — unlike the host report above, which is
    // a question about this machine's installation.
    let rules = json_at("/rules");
    let civ6 = &rules["civ6"];
    assert_eq!(
        civ6["maps"].as_array().map(Vec::len),
        Some(crate::civ6::MAPS.len())
    );
    assert_eq!(civ6["difficulties"].as_array().map(Vec::len), Some(8));
    assert_eq!(civ6["default_map"].as_str(), Some(crate::civ6::DEFAULT_MAP));
    // Every map names a script this build would pass to the other game.
    for map in civ6["maps"].as_array().unwrap() {
        assert!(
            map["id"].as_str().is_some_and(|id| id.ends_with(".lua")),
            "{map}"
        );
    }
    // A start is refused, with a reason, rather than 404ing or hanging —
    // which is the only claim this test can make about starting one,
    // because the other one takes over the computer for hours.
    let refused: Value = serde_json::from_str(
        &http_post(
            port,
            "/civ6/start",
            &json!({"difficulty": "not-a-rung"}).to_string(),
        )
        .expect("a refusal"),
    )
    .expect("refusal JSON");
    assert_eq!(
        refused["error"].as_str(),
        Some("no Civilization VI difficulty is called \"not-a-rung\"")
    );
    assert!(refused["started"].is_null());
    // The live game's Pause is offered only by the mirror `tools/follow.py`
    // starts with `--live-pause`; this server was not, so it says so. (No
    // POST here: a broken guard would write this host's real pause request
    // and hold whatever verification game is running.)
    let live_pause = json_at("/live-pause");
    assert_eq!(live_pause["available"], false, "{live_pause}");
    assert!(live_pause["requested"].is_boolean(), "{live_pause}");
    assert!(live_pause["held"].is_boolean(), "{live_pause}");
    // Its New game reads the same live run — this host's real one, if any, so
    // only the shape is asserted. Again no POST: a broken guard would retire
    // the real game.
    assert!(
        live_pause["new_game"]["requested"].is_boolean(),
        "{live_pause}"
    );
    assert!(
        live_pause["new_game"]["retired"].is_boolean(),
        "{live_pause}"
    );
    // The page asks before it shows the controls, the controls name what
    // pressing them will do, and New game is armed by one press and sent by
    // a second.
    for piece in [
        "id=\"livepause\" hidden",
        "await fetchJSON(\"/live-pause\", {}, 3000)",
        "button.textContent = asked ? \"▶ Resume game\" : \"⏸ Pause game\";",
        "document.getElementById(\"livepause-button\").onclick = toggleLivePause;",
        "<button id=\"livenewgame-button\" type=\"button\">↻ New game</button>",
        "postLiveControl(\"/live-new-game\", {confirm: true}, 20000)",
        "document.getElementById(\"livenewgame-button\").onclick = pressLiveNewGame;",
        "body.live-pause-available #specbar { display: none !important; }",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the live pause is missing {piece}"
        );
    }
}

/// No `:has()` is anchored on the body or on the map area. Chrome cannot
/// tell what a replaced run of children (`textContent`, `innerHTML`) might
/// have matched, so it re-checks every `:has()` anchor above the change, and
/// the page's shared `:has()` invalidation set reaches every descendant of
/// an anchor. Anchored on the body, any HUD number changing restyled the
/// whole page at the next layout read: on /test, six forced recalcs of ~900
/// elements, 2-3 ms each, in every rendered turn, and 65% of the forced
/// style and layout time while spectating. The two rules that did it ask the
/// same question of the element itself through its later siblings, which
/// only holds while those siblings follow it in `#maparea` — pinned here.
#[test]
fn no_has_selector_is_anchored_on_the_body_or_the_map_area() {
    for anchor in ["body:has(", "html:has(", ":root:has(", "#maparea:has("] {
        assert!(
            !EMBEDDED_INDEX.contains(anchor),
            "a `{anchor}` rule restyles the whole subtree at every text change inside it"
        );
    }
    for piece in [
        "#livepause:has(~ #empire.open, ~ #diplomacy.open, ~ #cityscreen.open, ~ #pedia.open, ~ #tree.open, ~ #trade.open) {\n    z-index: 14;",
        ":where(body.overlay-players-hidden) #victoryhud, #victoryhud:where(:has(~ #playerhud.standings-collapsed)) {",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the sibling form of the rule is missing {piece}"
        );
    }
    let area = EMBEDDED_INDEX
        .split_once("<div id=\"maparea\">")
        .expect("the map area")
        .1;
    let at = |tag: &str| {
        area.find(tag)
            .unwrap_or_else(|| panic!("{tag} is not in the map area"))
    };
    let livepause = at("<div id=\"livepause\"");
    for dialog in [
        "<div id=\"pedia\"",
        "<div id=\"tree\"",
        "<section id=\"empire\"",
        "<section id=\"diplomacy\"",
        "<section id=\"cityscreen\"",
        "<section id=\"trade\"",
    ] {
        assert!(
            livepause < at(dialog),
            "{dialog} must follow the live controls for `#livepause:has(~ ...)` to see it"
        );
    }
    assert!(
        at("<aside id=\"victoryhud\"") < at("<aside id=\"playerhud\""),
        "the masthead must follow the tracker for `#victoryhud:has(~ #playerhud...)` to see it"
    );
}

/// The live mirror's research box and its Pause / New game buttons stand
/// in the map's lower-right corner, and the camera used to compose the
/// followed front at the middle of the whole canvas — under the box. The
/// operator (2026-10-14): "civvis should center the map on the open
/// screen. the new tech/civics/policy list should close down the open
/// screen area automatically". The box now trims the camera's focus (and
/// the automatic frame's stage) by whichever edge leaves the most open
/// ground, follows it as it shows, grows, moves or hides, and leaves the
/// fitted canvas alone: the world still runs beneath it like the dock.
#[test]
fn the_camera_centres_in_the_ground_the_live_controls_leave_open() {
    for piece in [
        "function liveControlsBox(origin)",
        "function openBesideBox(bounds, box)",
        "{...bounds, right:Math.min(bounds.right, box.left)},",
        "{...bounds, bottom:Math.min(bounds.bottom, box.top)},",
        "return openBesideBox(uncoveredMapBox(origin, Math.max(1, MAPW), Math.max(1, MAPH)),\n                       liveControlsBox(origin));",
        "({left, right, top, bottom} = openBesideBox({left, right, top, bottom}, liveControlsBox()));",
        "origin ??= cv.getBoundingClientRect();",
        "function followLiveControls()",
        "if (element) new ResizeObserver(() => followLiveControls()).observe(element);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the live controls' open ground is missing {piece}"
        );
    }
    let place = EMBEDDED_INDEX
        .split_once("function placeLivePause()")
        .expect("the live controls' placement")
        .1
        .split_once("\nfunction ")
        .expect("the end of the live controls' placement")
        .0;
    assert!(
        place.contains("  followLiveControls();\n}"),
        "a moved box must carry the camera's focus with it"
    );
    let uncovered = EMBEDDED_INDEX
        .split_once("function uncoveredMapBox(origin, width, height)")
        .expect("the uncovered-map measurement")
        .1
        .split_once("\nfunction ")
        .expect("the end of the uncovered-map measurement")
        .0;
    assert!(
        !uncovered.contains("livepause") && !uncovered.contains("liveControlsBox"),
        "the fitted map must keep running beneath the floating live controls"
    );
}

/// The live controls never stand on the standings. On the 830x586 mirror
/// the victory tracker runs the map's width under the masthead, and with
/// the research box gripped to 2.5x nothing in the window could hold it:
/// the most free height left was the strip above the victory band — the
/// masthead itself, which was not among the obstacles. It is now, and a
/// grip scale no spot can hold a few lines of is shown at the largest scale
/// that fits, keeping the viewer's own choice for a roomier window.
#[test]
fn the_live_controls_keep_off_the_masthead_at_any_grip_scale() {
    for piece in [
        "\"#maparea .minimap-frame, #victoryhud, #playerhud, #zoomctl-main, #skynav\")]",
        "const LIVE_TRACKER_MIN_HEIGHT = 60;",
        "while (!placeLiveControls(box) && scale > LIVE_TRACKER_SCALE_MIN) {",
        "fits = Number.isFinite(room) && room - rest >= (tracking ? LIVE_TRACKER_MIN_HEIGHT : 0);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the live controls' placement is missing {piece}"
        );
    }
    // The shrink is for this window only: the stored grip choice stays put.
    let place = EMBEDDED_INDEX
        .split_once("function placeLivePause() {")
        .expect("the live controls' placement")
        .1
        .split_once("\nfunction ")
        .expect("the end of the live controls' placement")
        .0;
    assert!(
        !place.contains("liveTrackerScale =") && !place.contains("localStorage"),
        "fitting the window must not overwrite the viewer's grip scale"
    );
}

/// The live research box opens with our governors, each under the number
/// of promotions it holds, and gives the deck's net effect before the cards
/// it adds up (operator 2026-10-14: "list the governors at the top of this
/// new box, and list the promotions each has (can just list the number over
/// the governor). lets list net policy effect above all the indivudla
/// policies").
#[test]
fn the_live_research_box_leads_with_governors_and_the_net_policy_effect() {
    let tracker = EMBEDDED_INDEX
        .split_once("function liveTrackerHtml(me)")
        .expect("the live research box")
        .1
        .split_once("\nfunction ")
        .expect("the end of the live research box")
        .0;
    for piece in [
        "Object.entries(me.governor_roster || {})",
        "const promotions = posting.promotions || [];",
        "`<b class=\"lt-gov-n\">${promotions.length}</b>` +",
        "`<span class=\"lt-gov-name\">${escapeAttr(name)}</span></span>`;",
        "(governors.length ? governors.join(\"\") : none(\"none yet\"))",
    ] {
        assert!(
            tracker.contains(piece),
            "the research box is missing {piece}"
        );
    }
    let body = tracker
        .split_once("return governorRow +")
        .expect("the governors lead the box")
        .1;
    let net = body.find("    net +").expect("the net policy effect");
    let cards = body
        .find("`<div class=\"lt-cards\">${cards.join(\"\")}</div>`")
        .expect("the policy cards");
    assert!(
        body.find("study(\"techs\"").expect("the research") < net && net < cards,
        "the net policy effect must stand above the cards it adds up"
    );
    for rule in [
        "#livetracker .lt-govs {",
        "#livetracker .lt-gov { display: inline-flex; flex-direction: column;",
        "#livetracker .lt-gov-n {",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(rule),
            "the governors' style is missing {rule}"
        );
    }
}

/// Diplomacy needs a complete player-facing action surface. The screen
/// must retain both war/peace (including city-states) and every major-to-
/// major relationship action, or a mechanic the engine and AI can use is
/// still unavailable to a human player.
#[test]
fn browser_lets_the_player_conduct_diplomacy() {
    for piece in [
        "id=\"diplomacy\"",
        "function drawDiplomacy()",
        "function openDiplomacy()",
        "function sendFromDiplomacy(action)",
        "id=\"diplomacybtn\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the diplomacy screen is missing {piece}"
        );
    }
    for action in [
        "declare_war",
        "declare_war_with_casus_belli",
        "make_peace",
        "denounce",
        "propose_deal",
        "send_delegation",
        "send_embassy",
        "propose_defensive_pact",
        "propose_joint_war",
        "request_promise",
        "demand_gold",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("byPlayer(\"{action}\")")),
            "the diplomacy screen does not offer {action}"
        );
    }
    // Incoming proposals are answered from the same screen.
    assert!(EMBEDDED_INDEX.contains("a.type === \"accept_deal\" || a.type === \"reject_deal\""));
    // City-states are listed, so peace with one is reachable.
    assert!(EMBEDDED_INDEX.contains("Number(first.is_minor) - Number(second.is_minor)"));
    // Barbarians are permanently at war and must not be counted as a power.
    assert!(
        EMBEDDED_INDEX.contains("player.at_war_with_me && player.alive && !player.is_barbarian")
    );
    // Actions are posted back exactly as the engine handed them over.
    assert!(EMBEDDED_INDEX
        .contains("onclick='sendFromDiplomacy(${JSON.stringify(action)})'>${label}</button>"));
}

/// A treasury that can buy a Warrior and nothing else is not a treasury.
/// `buy_building` and `buy_district` were legal for seat 0 and had no
/// control anywhere, and a district's tile — which is most of what a
/// district is worth — could only be picked out of a flat dropdown. The
/// city screen is where all of that lives.
#[test]
fn browser_has_a_city_screen_that_can_spend() {
    for piece in [
        "id=\"cityscreen\"",
        "function drawCityScreen()",
        "function openCityScreen(id)",
        "function sendFromCity(action)",
        "function itemNote(item)",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the city screen is missing {piece}"
        );
    }
    // Both purchases the client never offered, and production itself.
    for action in [
        "\"buy\"",
        "\"buy_building\"",
        "\"buy_district\"",
        "\"buy_plot\"",
        "\"produce\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("a.type === {action}")),
            "the city screen does not offer {action}"
        );
    }
    // A district with more than one candidate tile names the tiles.
    assert!(EMBEDDED_INDEX.contains("entry.sites.length > 1"));
    // Actions are posted back exactly as the engine handed them over.
    assert!(EMBEDDED_INDEX.contains("onclick: `sendFromCity(${JSON.stringify(action)})`,"));
    // An idle city is a turn blocker; it must open the screen that
    // answers it rather than merely scrolling a sidebar.
    assert!(EMBEDDED_INDEX.contains("openCityScreen(city.id);"));
}

/// Secondary-clicking a distant tile is Civ 6's "go there", and it cannot
/// be built on `move_to`: `path_to` seeds its search with the unit's
/// remaining movement, so anything further is `"unreachable"`. `/route`
/// exposes the long-range router the AI already uses, one step at a time,
/// and the client still sends a normal Move for that step — so the engine
/// stays the authority on whether the move is legal now.
#[test]
fn route_offers_one_step_of_a_journey_the_current_turn_cannot_finish() {
    let session = Session::new(current());
    let unit = *session
        .game
        .units
        .iter()
        .find(|(_, held)| held.owner == 0)
        .expect("seat 0 starts with a unit")
        .0;
    let start = session.game.units[&unit].pos;

    // A destination beyond this turn's movement: `path_to` refuses it,
    // which is exactly the case the client could not express before.
    let far = session
        .game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| session.game.path_to(unit, *pos).is_none())
        .max_by_key(|pos| session.game.wdist(start, *pos))
        .expect("a map has somewhere out of reach");
    assert!(session.game.path_to(unit, far).is_none());

    if let Some(step) = session.game.route_step(unit, far, 0) {
        assert_ne!(step, start, "a route step must leave where it started");
        assert_eq!(
            session.game.wdist(start, step),
            1,
            "a route step is one tile, validated by the caller's Move"
        );
    }
    // An island start can legitimately have no land route; the client treats that
    // the same way — the order ends rather than retrying.

    // A refused step must not end the journey: a unit with one movement
    // point cannot enter a two-cost forest, and next turn it can. The
    // first draft dropped the order on the first refusal and stranded
    // units one tile short of where they were sent.
    assert!(EMBEDDED_INDEX.contains("const TRAVEL_PATIENCE = 3;"));
    assert!(EMBEDDED_INDEX.contains("break; // too little movement for that step"));

    // The browser has the order and re-issues it each turn.
    for piece in [
        "async function resumeTravel(unitId)",
        "async function resumeAllTravel()",
        "async function orderTravel(unitId, to)",
        "fetchJSON(\"/route\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the browser cannot travel: missing {piece}"
        );
    }
}

/// A finished game has no next turn. Leaving End Turn live meant `Enter`
/// posted an `end_turn` the engine refused, and the player got a red
/// error toast for pressing the only lit control on the screen. The
/// finale offers the one thing still useful instead: another game.
#[test]
fn browser_stops_asking_for_turns_after_any_terminal_result() {
    // A win and a draw both end the engine. Elimination and Auto-play are
    // the two other reasons the seat cannot act.
    assert!(EMBEDDED_INDEX.contains("const over = gameFinished(state);"));
    assert!(EMBEDDED_INDEX
        .contains("button.disabled = over || eliminated || autoplaying || turnAdvancePending;"));
    assert!(EMBEDDED_INDEX.contains("The game is over<span class=\"endturn-hint\">"));
    // The keys agree with the button.
    assert!(EMBEDDED_INDEX.contains("if (gameFinished(state)) return;"));
    // And a human finale offers a way on; a spectated one keeps its
    // countdown, because the supervisor owns that handoff.
    assert!(
        EMBEDDED_INDEX.contains("class=\"primary winner-again\" onclick=\"startNewSimulation()\"")
    );
    assert!(EMBEDDED_INDEX.contains("id=\"respawn\" role=\"timer\""));
    // A simulation victory has three plain answers in one row, One more
    // turn, Pause here and New Game, while a person at the keyboard
    // retains the fuller three-way continuation. A draw has no
    // victor/result to play on past and offers the next battle.
    assert!(EMBEDDED_INDEX.contains("const winnerActions = SPEC"));
    assert!(EMBEDDED_INDEX.contains("winner-actions-sim"));
    assert!(EMBEDDED_INDEX.contains("id=\"play-on-one-more-turn\""));
    // One more turn is the whole label: it still plays the world out to
    // its last civilization, and the title says so for anyone who asks.
    assert!(EMBEDDED_INDEX.contains(
        "onclick=\"playOnPastVictory('last_civ_standing', false)\"\n            title=\"Keep this world playing until only one civilization remains.\">One more turn</button>"
    ));
    assert!(!EMBEDDED_INDEX.contains("winner-again-note"));
    assert!(!EMBEDDED_INDEX.contains("(play until only one Civ remains)"));
    // A result that already left one civilization has nothing to play on to.
    assert!(EMBEDDED_INDEX.contains("const oneMoreTurn = st.last_civ_standing === null"));
    // Pause here is the simulation's own pause, which already holds a
    // result and its countdown, and it sits between the other two.
    assert!(EMBEDDED_INDEX.contains(
        "id=\"finale-pause\" onclick=\"toggleSpecPause()\"\n            title=\"Keep this result on screen. The next game waits until you resume.\">Pause here</button>"
    ));
    let one_more_turn = EMBEDDED_INDEX.find("id=\"play-on-one-more-turn\"").unwrap();
    let pause_here = EMBEDDED_INDEX.find("id=\"finale-pause\"").unwrap();
    let new_game = EMBEDDED_INDEX.find("id=\"finale-new-game\"").unwrap();
    assert!(one_more_turn < pause_here && pause_here < new_game);
    // The button reads Resume while the hold is on, from the one place
    // every pause control is labelled.
    assert!(EMBEDDED_INDEX
        .contains("if (held) held.textContent = specPaused ? \"Resume\" : \"Pause here\";"));
    // The row takes as many answers as are on offer, two or three.
    assert!(EMBEDDED_INDEX.contains(
        "grid-template-columns: none; grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr);"
    ));
    // The mirror beside a live Civilization VI game has its own pause.
    assert!(EMBEDDED_INDEX.contains("body.live-pause-available #finale-pause,"));
    // A hold on a result is not a wish for the next world to open
    // stopped: New Game from a paused result starts a game that plays.
    assert!(EMBEDDED_INDEX.contains("const wasPaused = specPaused && !gameFinished(state);"));
    assert!(EMBEDDED_INDEX.contains("id=\"finale-new-game\""));
    assert!(EMBEDDED_INDEX.contains(">New Game</button>"));
    assert!(EMBEDDED_INDEX.contains("id=\"play-on-look-around\""));
    assert!(EMBEDDED_INDEX.contains("id=\"play-on-next-victory\""));
    assert!(EMBEDDED_INDEX.contains("id=\"play-on-indefinite\""));
    assert!(EMBEDDED_INDEX.contains("Take a look around"));
    assert!(EMBEDDED_INDEX.contains("<span class=\"winner-kicker\">Battle drawn</span>"));
    assert!(EMBEDDED_INDEX.contains("<span class=\"winner-verdict\">Turn limit reached</span>"));
    // The two rules that resume play are named for what the person wants
    // rather than for the rule they select. "Continue" alone did not say
    // what it continues *to* — the two play-on buttons differ only in
    // which later result stops them, and a bare verb left that on the
    // tooltip where nobody reads it.
    assert!(EMBEDDED_INDEX.contains(">Continue to the next Victory type</button>"));
    assert!(EMBEDDED_INDEX.contains(">To infinity and beyond</button>"));
    assert!(EMBEDDED_INDEX.contains(
        "title=\"Keep playing this world without a turn limit. The exact result shown \
             here will not repeat; the next distinct victory ends the game.\">\
             Continue to the next Victory type<"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "title=\"Keep playing this world without a turn limit and ignore every later \
             victory.\">To infinity and beyond<"
    ));
    assert!(EMBEDDED_INDEX.contains("playOnPastVictory('until_next_victory', true)"));
    assert!(EMBEDDED_INDEX.contains("playOnPastVictory('until_next_victory', false)"));
    assert!(EMBEDDED_INDEX.contains("playOnPastVictory('indefinite', false)"));
    assert!(EMBEDDED_INDEX.contains("async function playOnPastVictory(mode, paused)"));
    assert!(EMBEDDED_INDEX.contains("body: JSON.stringify({mode, paused})"));
    assert!(EMBEDDED_INDEX.contains("cancelSupervisedSuccessorWatch();"));
}

/// A spectated finale is counted down by the supervisor. A finished human
/// game has nobody driving it, so its own result screen counts down to the
/// next game — and every way of saying "I am still here" has to stop it,
/// or the offer to keep the world is only an offer for the selected hold.
#[test]
fn a_human_finale_counts_itself_down_to_the_next_game() {
    assert!(
        EMBEDDED_INDEX.contains("finaleCountdownDeadline = Date.now() + betweenGameCountdownMs();")
    );
    assert!(EMBEDDED_INDEX.contains("id=\"finale-restart\""));
    assert!(EMBEDDED_INDEX.contains("button.textContent = `${FINALE_RESTART_LABEL} (${left})`;"));
    // The supervisor owns the exhibition's handoff, so a spectated finale
    // never arms this one on top of the countdown it already publishes.
    assert!(EMBEDDED_INDEX.contains("if (SPEC || finaleCountdownResult === signature) return;"));
    // The public site is somebody reading how their game ended, not an
    // unattended display, so nothing replaces their result under them.
    assert!(EMBEDDED_INDEX.contains(
        "function armFinaleCountdown(signature) {\n  if (finaleHoldsForTheReader()) return;"
    ));
    assert!(EMBEDDED_INDEX.contains("return !SPEC && !!window.CIVVIS_PUBLISHED_BUILD;"));
    // All three human endings count down: a victory, a last city lost,
    // and a Tactics draw.
    assert_eq!(
        EMBEDDED_INDEX
            .matches("armFinaleCountdown(signature);")
            .count(),
        3
    );
    // Any input stops it, the three ways to keep the world stop it, and a
    // result screen that goes away takes it with it.
    assert!(
        EMBEDDED_INDEX.contains("for (const gesture of [\"pointerdown\", \"keydown\", \"wheel\"])")
    );
    assert!(
        EMBEDDED_INDEX.contains("cancelFinaleCountdown(),\n    {capture: true, passive: true});")
    );
    assert!(
        EMBEDDED_INDEX.contains("cancelSupervisedSuccessorWatch();\n  cancelFinaleCountdown();")
    );
    assert!(EMBEDDED_INDEX.contains("clearFinaleCountdown();"));
    // Reaching zero starts the same flow as the button, but identifies the
    // unattended caller so the server can require a genuinely finished
    // session before it accepts a supervised handoff.
    assert!(
        EMBEDDED_INDEX.contains("cancelFinaleCountdown();\n  // Name the only non-human caller.")
    );
    assert!(EMBEDDED_INDEX.contains("startNewSimulation(\"finale_countdown\");"));
}

/// A person chooses who they play against. The choice is one of the
/// registered Civ AI Agents, it survives into the next game at the same
/// table, and a name nobody registered is refused rather than swapped for
/// the house fleet.
#[test]
fn a_new_game_seats_the_rivals_a_person_asked_for() {
    let mut session = Session::new(current());
    assert_eq!(session.rival_strategy_name(), None);
    session
        .start_new_game(&json!({
            "seed": 11, "spectate": false, "force": true, "rival_strategy": "SiegeTheDay",
        }))
        .expect("a registered agent can be seated");
    assert_eq!(session.rival_strategy_name(), Some("siege"));
    assert_eq!(session.seated_strategy_name(0), Some("player"));
    assert_eq!(session.seated_strategy_name(1), Some("siege"));
    let rules = crate::routes::rules(&session, false);
    assert_eq!(rules["rival_strategy"], json!("siege"));
    let ladder = rules["civ6_ladder"].as_array().expect("a ladder");
    assert_eq!(ladder.len(), 8);
    assert_eq!(ladder[3]["id"], json!("prince"));
    assert_eq!(ladder[7]["name"], json!("Deity"));
    // It plays: the rivals take their turns as the agent that was seated.
    session.autoplay(2);
    // And the lobby can ask for it: the control exists, sits under the
    // difficulty it complements, and its value travels with a played game.
    assert!(EMBEDDED_INDEX.contains("<select id=\"rivalstrategy\""));
    assert!(EMBEDDED_INDEX.contains("\"difficulty\", \"rivalstrategy\","));
    assert!(EMBEDDED_INDEX.contains("{rival_strategy: rivalStrategy}"));
    assert!(EMBEDDED_INDEX.contains("fillRivalStrategies(rules, roster);"));

    assert!(session.start_automatic_next_game(None));
    assert_eq!(session.rival_strategy_name(), Some("siege"));

    assert_eq!(
        session.start_new_game(&json!({
            "seed": 12, "spectate": false, "force": true, "rival_strategy": "nobody",
        })),
        Err("no strategy named nobody".to_string())
    );
    assert_eq!(session.rival_strategy_name(), Some("siege"));
    session
        .start_new_game(&json!({"seed": 13, "spectate": false, "force": true}))
        .expect("the house fleet needs no name");
    assert_eq!(session.rival_strategy_name(), None);

    // The browser build plays the session this leaves. Building another from
    // its setup made every new world twice and unseated the rivals.
    let router = include_str!("../wasm.rs");
    let arm = router
        .split("(\"POST\", \"/new\") | (\"POST\", \"/supervisor-new\") =>")
        .nth(1)
        .expect("the browser build serves /new");
    let arm = &arm[..arm.find("decorate_browser").expect("the answer")];
    assert!(arm.contains("crate::routes::new_game(session, &parsed)"));
    assert!(!arm.contains("browser_session") && !arm.contains("Session::new"));
    assert!(!router.contains("reseat_browser_session"));
    assert!(arm.contains("Session::first_game_asked_for(&opening_params(), &parsed)"));
}

/// A page that has made no world yet is asked for one: it makes that world,
/// as a session opened on the stock setup and then asked would have, and not
/// the stock world first. What that session would have refused is left for it
/// to refuse.
#[test]
fn the_first_game_asked_for_is_the_game_a_new_session_would_start() {
    let opening = Params {
        spectate: true,
        ..current()
    };
    let asks = [
        json!({"seed": 31, "spectate": false, "force": true}),
        json!({"seed": 32, "spectate": false, "force": true, "rival_strategy": "siege"}),
        json!({"seed": 33, "spectate": true, "force": true, "num_players": 3}),
    ];
    for ask in asks {
        let first = Session::first_game_asked_for(&opening, &ask)
            .expect("a forced new game is not refused")
            .expect("the game is made");
        let mut opened = Session::new(opening.clone());
        opened
            .start_new_game(&ask)
            .expect("the same game, asked the long way");
        assert_eq!(
            crate::protocol::save_value(&first.game).expect("a save"),
            crate::protocol::save_value(&opened.game).expect("a save"),
            "{ask}"
        );
        assert_eq!(first.params.spectate, opened.params.spectate, "{ask}");
        assert_eq!(first.view_player, opened.view_player, "{ask}");
        assert_eq!(
            first.human_players.keys().collect::<Vec<_>>(),
            opened.human_players.keys().collect::<Vec<_>>(),
            "{ask}"
        );
        assert_eq!(
            first.rival_strategy_name(),
            opened.rival_strategy_name(),
            "{ask}"
        );
    }
    // An unknown rival is the error `start_new_game` gives, and no session.
    let unknown = json!({"seed": 34, "spectate": false, "force": true, "rival_strategy": "nobody"});
    assert_eq!(
        Session::first_game_asked_for(&opening, &unknown).map(|made| made.map(|_| ())),
        Some(Err("no strategy named nobody".to_string()))
    );
    // Refusals stay the opened session's to give.
    for ask in [
        json!({"seed": 35, "spectate": false}),
        json!({"seed": 36, "force": true, "replace_finished": {"seed": 1, "server_instance": 1}}),
    ] {
        assert!(
            Session::first_game_asked_for(&opening, &ask).is_none(),
            "{ask}"
        );
        assert!(
            Session::new(opening.clone()).start_new_game(&ask).is_err(),
            "{ask}"
        );
    }
    let supervised = Params {
        supervised: true,
        ..opening.clone()
    };
    let watch = json!({"seed": 37, "force": true});
    assert!(Session::first_game_asked_for(&supervised, &watch).is_none());
    assert!(Session::new(supervised).start_new_game(&watch).is_err());
}

/// Auto-play used to be one button that ran whichever agent the fleet
/// happened to build for the seat, for one turn or ten. Both of those are
/// decisions a person should make: *which* of our strategies plays, and
/// for how long.
#[test]
fn a_player_can_hand_their_seat_to_a_named_strategy() {
    let mut session = Session::new(current());
    // The roster is the one every build ships, so the choice exists in a
    // game that is rating nothing.
    let roster = strategy_roster(&session);
    let names: Vec<&str> = roster
        .as_array()
        .expect("a roster")
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    assert!(names.contains(&"jack"), "the flagship agent is offerable");
    assert!(
        !names.contains(&"strategic"),
        "the score-only search is not a live auto-play offer"
    );
    assert!(
        names.len() >= 4,
        "a roster with nothing in it is not a choice: {names:?}"
    );
    // Ratings are shown as ratings, and an entrant that has never played a
    // rated game is marked rather than shown as an authoritative 1500.
    for entry in roster.as_array().expect("a roster") {
        assert!(entry["username"]
            .as_str()
            .is_some_and(|name| !name.is_empty()));
        assert!(entry["provisional"].is_boolean());
    }

    // Nobody is offered a person's seat: the roster on offer is agents.
    assert!(
        !names.contains(&"player"),
        "a seat cannot be handed to somebody who is not at a keyboard: {names:?}"
    );

    // The seat starts as the person's own. Nothing is seated until
    // somebody asks, and then it stays seated.
    assert_eq!(session.seated_strategy_name(0), Some("player"));
    assert_eq!(
        session.seat_strategy_at(0, "strategic"),
        Err("no strategy named strategic".to_string()),
        "a direct request must not bypass the live-eligibility boundary"
    );
    // An id remembered from before the registry still finds its agent.
    session
        .seat_strategy_at(0, "basic")
        .expect("a built-in agent is always available");
    assert_eq!(session.seated_strategy_name(0), Some("wheels"));
    assert_eq!(
        session.seat_strategy_at(0, "no-such-strategy"),
        Err("no strategy named no-such-strategy".to_string()),
        "a player who picked a strategy must not silently get another one"
    );
    assert_eq!(session.seated_strategy_name(0), Some("wheels"));

    // And it plays: turns pass, and the seat is still the player's after.
    let before = session.game.turn;
    assert_eq!(session.autoplay(3), 3);
    assert_eq!(session.game.turn, before + 3);
}

/// A table nobody is playing is a contest between our strongest Civ AI
/// Agents (operator, 2026-11-13: "lets have our top 4 (or however many)
/// player strategies compete. each gets a civ"). Every major is dealt a
/// different one off the top of the published ranking, says which in the
/// observation, and sits down at its rating.
#[test]
fn a_watched_table_seats_the_top_rated_agents_one_to_a_civ() {
    let mut params = current();
    params.spectate = true;
    params.num_players = 4;
    let session = Session::new(params.clone());

    let state = session.state();
    let majors: Vec<&Value> = state["players"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["is_minor"] != json!(true) && p["is_barbarian"] != json!(true))
        .collect();
    assert_eq!(majors.len(), 4);
    let top: std::collections::BTreeSet<&str> = crate::strategies::ranked()
        .iter()
        .take(4)
        .map(|row| row.id)
        .collect();
    let mut seated = std::collections::BTreeSet::new();
    let mut rated_odds: Vec<(i64, f64)> = Vec::new();
    let mut shares = 0.0;
    let mut now_shares = 0.0;
    for player in &majors {
        let seat = player["id"].as_u64().unwrap() as usize;
        let agent = player["ai_agent"]
            .as_str()
            .expect("every watched major names its agent");
        let row = crate::strategies::find(agent).expect("a roster agent");
        assert_eq!(session.seated_strategy_name(seat), Some(row.id));
        assert_eq!(player["ai_username"], json!(row.handle));
        assert_eq!(player["ai_strat_label"], json!(row.tilt));
        let published = crate::strategies::published()
            .ratings
            .get(row.id)
            .expect("the top of the ranking is rated");
        let elo = published.elo.round() as i64;
        assert_eq!(player["ai_elo"], json!(elo));
        // The seat sits down at that rating: its prior with the difficulty
        // bargain taken back out is the number the standings print.
        let prior = player["odds_prior_elo"].as_i64().expect("a prior")
            - player["odds_handicap_elo"].as_i64().expect("a handicap");
        assert!(
            (prior - elo).abs() <= 1,
            "{agent}: prior {prior}, rated {elo}"
        );
        let start = player["odds_start"]
            .as_f64()
            .expect("every major has start odds");
        rated_odds.push((elo, start));
        shares += start;
        now_shares += player["odds_now"].as_f64().expect("and now odds");
        assert!(player["ai_name"].as_str().is_some_and(|n| !n.is_empty()));
        assert!(
            seated.insert(row.id),
            "{agent} holds two civilizations at a four-seat table"
        );
    }
    assert_eq!(seated, top, "the table is the top of the ranking");
    assert!(
        (shares - 1.0).abs() < 0.02,
        "one table, one winner: start odds summed to {shares}"
    );
    assert!(
        (now_shares - 1.0).abs() < 0.02,
        "and so does the live answer: now odds summed to {now_shares}"
    );
    // A higher rating is a better chance before a tile is drawn.
    rated_odds.sort_by_key(|(elo, _)| *elo);
    assert!(
        rated_odds.windows(2).all(|pair| pair[0].1 <= pair[1].1),
        "start odds follow the ratings: {rated_odds:?}"
    );
    let (lowest, highest) = (rated_odds[0], rated_odds[rated_odds.len() - 1]);
    assert!(
        lowest.0 == highest.0 || lowest.1 < highest.1,
        "{rated_odds:?}"
    );

    // The deal belongs to the world: the same table resumed puts every
    // agent back in the seat it was playing.
    let resumed = Session::from_game(params.clone(), session.game.clone());
    for seat in 0..session.game.players.len() {
        assert_eq!(
            resumed.seated_strategy_name(seat),
            session.seated_strategy_name(seat)
        );
    }
    // And it is dealt, not fixed: across worlds every agent draws seat 0.
    let mut first_seat = std::collections::BTreeSet::new();
    for seed in 1..40 {
        let mut other = params.clone();
        other.seed = seed;
        first_seat.insert(
            Session::new(other)
                .seated_strategy_name(0)
                .unwrap()
                .to_string(),
        );
    }
    assert_eq!(
        first_seat.len(),
        4,
        "seat 0 went to the same agents: {first_seat:?}"
    );

    // A person who asks to watch one agent at every seat still gets that.
    let mut chosen = Session::new(params);
    chosen
        .start_new_game(&json!({
            "seed": 21, "spectate": true, "force": true, "rival_strategy": "siege",
        }))
        .expect("a registered agent can be seated");
    for player in chosen.state()["players"].as_array().unwrap() {
        if player["is_minor"] != json!(true) && player["is_barbarian"] != json!(true) {
            assert_eq!(player["ai_username"], json!("SiegeTheDay"));
        }
    }
}

/// Across the table from a person sits the house fleet, as it always has.
/// Nobody there is rated, so no seat claims a rating and every seat sits
/// down at the same provisional prior: a measured 1200 beside a person's
/// provisional 1500 would be two scales in one table.
#[test]
fn a_played_table_keeps_the_house_fleet_and_the_flat_prior() {
    let mut params = current();
    params.num_players = 4;
    let mut session = Session::new(params.clone());
    assert_eq!(session.seated_strategy_name(0), Some("player"));
    for seat in 1..4 {
        assert_eq!(session.seated_strategy_name(seat), Some("advanced"));
    }
    for player in session.state()["players"].as_array().unwrap() {
        assert!(player["ai_elo"].is_null(), "nothing rates the house fleet");
        assert!(
            player["ai_username"].is_null(),
            "the house fleet keeps its per-seat names"
        );
    }
    assert!(session.rated_table().is_none());
    // Rivals a person asked for are rated, and the person still is not, so
    // the table keeps the one prior for everybody.
    session.seat_rivals("siege").expect("a registered agent");
    assert_eq!(session.seated_strategy_name(1), Some("siege"));
    assert_eq!(session.seated_strategy_name(0), Some("player"));
    assert!(session.rated_table().is_none());

    // A battlefield nobody is playing keeps the house fleet too: the
    // ratings were measured on whole games.
    let arena = new_game_params(
        &params,
        &json!({
            "num_players": 2, "map_script": "battlefield", "width": 11, "height": 10,
            "spectate": true,
        }),
    );
    assert!(arena.spectate && arena.map_script.is_battlefield());
    let arena = Session::new(arena);
    for (seat, player) in arena.game.players.iter().enumerate() {
        if !player.is_minor && !player.is_barbarian {
            assert_eq!(arena.seated_strategy_name(seat), Some("advanced"));
        }
    }
}

/// A seated player is told their own odds, and an unmet rival's are withheld
/// along with everything else about them.
///
/// This is the fog rule the whole annotation lives under, and the seat it
/// matters most for is the viewer's own: somebody playing the game wants to
/// know what they were given and where they stand, and `has_met` answers
/// true for yourself, so their row is annotated from turn one.
#[test]
fn a_seated_player_sees_their_own_odds_and_not_an_unmet_rivals() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 4;
    let session = Session::new(params);
    let state = session.state();
    let me = state["player"]
        .as_u64()
        .expect("an interactive game has a seat");
    let mut unmet = 0;
    for player in state["players"].as_array().expect("a player list") {
        let is_major = player["is_minor"] != json!(true) && player["is_barbarian"] != json!(true);
        if !is_major {
            continue;
        }
        if player["id"] == json!(me) {
            assert!(
                player["odds_start"].as_f64().is_some_and(|odds| odds > 0.0),
                "your own seat carries its start odds: {player}"
            );
            assert!(player["odds_now"].as_f64().is_some());
            continue;
        }
        if player["met"] == json!(false) {
            unmet += 1;
            assert!(
                player["odds_start"].is_null() && player["odds_now"].is_null(),
                "an unmet rival is not annotated at all: {player}"
            );
        }
    }
    assert!(
        unmet > 0,
        "a fresh interactive game has civilizations still to meet"
    );
}

/// An interactive game gives the rivals you have met their odds too — and
/// never their plan.
#[test]
fn an_interactive_game_annotates_the_rivals_you_have_met() {
    let mut params = current();
    params.num_players = 3;
    let session = Session::new(params);
    let state = session.state();
    assert_eq!(state["spectate"], json!(false));
    let players = state["players"].as_array().unwrap();
    let mut met = 0;
    for player in players {
        let unmet = player["met"] == json!(false);
        let minor = player["is_minor"] == json!(true) || player["is_barbarian"] == json!(true);
        if unmet || minor {
            assert!(
                player["odds_start"].is_null(),
                "an unmet or minor seat is not annotated"
            );
            continue;
        }
        met += 1;
        assert!(
            player["odds_start"].as_f64().is_some(),
            "a met major has odds"
        );
        // Their standing is public; what they intend to do with it is not.
        assert!(player["ai_plan"].is_null());
        assert!(player["ai_strategy"].is_null());
    }
    assert!(met > 0, "the player's own seat is met at the very least");
}

/// Nothing rates a game. The person is still not one of the agents: they
/// get a handle for this game, and it goes no further than this game.
#[test]
fn a_single_player_game_still_names_the_person() {
    let session = Session::new(current());
    assert_eq!(session.seated_strategy_name(0), Some("player"));
    let state = session.state();
    assert_eq!(state["players"][0]["player_username"], json!("Player"));
    assert_eq!(state["players"][0]["player_rated"], json!(false));
    assert!(
        state["players"][0]["player_elo"].is_null(),
        "nothing rates the person"
    );

    // A spectated world has nobody at a keyboard and registers nobody.
    let mut params = current();
    params.spectate = true;
    let spectated = Session::new(params);
    assert!(spectated.human_players.is_empty());
    assert!(spectated.state()["players"][0]["player_username"].is_null());
}

/// "All" is a turn count like any other, bounded by the turns this game
/// has left rather than by a fixed 500 — a marathon game is 1500 turns
/// long, and a request for the rest of it must not stop two thirds of the
/// way through.
#[test]
fn autoplay_of_everything_is_bounded_by_the_turns_that_remain() {
    let mut params = current();
    params.max_turns = 12;
    let mut session = Session::new(params);
    let played = session.autoplay(u32::MAX);
    assert!(played <= 13, "played {played} turns of a 12-turn game");
    assert!(played >= 12, "only played {played} turns of a 12-turn game");
}

/// A single-player page has to be able to read its own first state.
///
/// The opening `/state?painted=` of every page takes
/// `simulation_frame_gate` — that is how a page attaching mid-turn is
/// ordered against the stepper. The stepper does not step a game somebody
/// is playing, but it used to take that gate *first* and only then notice,
/// sleeping 300ms with the gate held and retaking it the moment it let go.
/// The window left for the page was too narrow to win, so a browser opening
/// a single-player game was starved out of its first snapshot: boot aborts
/// at fifteen seconds, retries, and is starved again. The map never
/// appears, and auto-play has nothing to draw a frame from.
#[test]
fn a_single_player_page_gets_its_first_state_at_once() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.num_players = 3;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_726;
    assert!(!params.spectate, "this test is about the human-game path");
    std::thread::spawn(move || super::serve_with_game(port, false, params, None, false));

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(
            Instant::now() < deadline,
            "single-player server never came up"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // Exactly what boot asks for: a viewer that has painted nothing yet.
    // Asked repeatedly, because starvation is a race and one lucky read
    // proves nothing.
    for attempt in 1..=5 {
        let started = Instant::now();
        let body = http_get(port, "/state?painted=&viewer=boot-probe")
            .unwrap_or_else(|| panic!("read {attempt}: the opening state never arrived"));
        let elapsed = started.elapsed();
        let state: Value = serde_json::from_str(&body)
            .unwrap_or_else(|e| panic!("read {attempt}: opening state is not JSON: {e}"));
        assert!(
            state["turn"].is_number(),
            "read {attempt}: the opening state carries no turn"
        );
        assert!(
            elapsed < Duration::from_secs(5),
            "read {attempt}: the opening state took {elapsed:?}, and a page gives up at 15s"
        );
    }
}

/// A browser can lose the response after the agent has already played the
/// turns. Retrying that POST must acknowledge the completed batch rather
/// than silently playing it twice.
#[test]
fn an_autoplay_batch_is_idempotent_across_a_dropped_response() {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("a free port")
        .local_addr()
        .unwrap()
        .port();
    let mut params = current();
    params.num_players = 3;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_260_726;
    std::thread::spawn(move || super::serve_with_game(port, false, params, None, false));

    let deadline = Instant::now() + Duration::from_secs(60);
    while http_get(port, "/status").is_none() {
        assert!(
            Instant::now() < deadline,
            "single-player server never came up"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let stale = json!({
        "turns": 3,
        "strategy": "basic",
        "request_id": "viewer-1-stale",
        "seed": 20_260_726,
        "server_instance": u64::from(std::process::id()) + 1,
    })
    .to_string();
    let refused: Value =
        serde_json::from_str(&http_post(port, "/autoplay", &stale).expect("stale response"))
            .expect("stale response is JSON");
    assert_eq!(
        refused["error"],
        json!("the game changed before auto-play began")
    );

    let body = json!({
        "turns": 3,
        "strategy": "basic",
        "request_id": "viewer-1-autoplay-1",
        "seed": 20_260_726,
        "server_instance": std::process::id(),
    })
    .to_string();
    let first: Value =
        serde_json::from_str(&http_post(port, "/autoplay", &body).expect("first response"))
            .expect("first response is JSON");
    let retry: Value =
        serde_json::from_str(&http_post(port, "/autoplay", &body).expect("retry response"))
            .expect("retry response is JSON");

    assert_eq!(first["autoplayed"], json!(3));
    assert_eq!(retry["autoplayed"], json!(3));
    assert_eq!(
        retry["turn"], first["turn"],
        "the retry played the completed batch a second time"
    );
}

/// The control that drives the two decisions above. The turn counts are
/// the ones offered, and the loop that runs them has to be interruptible:
/// a full game is over a minute of engine work, and a person watching it
/// wants to be able to stop.
#[test]
fn browser_offers_a_strategy_and_a_turn_count_to_auto_play() {
    for piece in [
        "id=\"autoplaystrategy\"",
        "id=\"autoplayturns\"",
        "id=\"autoplaybtn\"",
        "function fillStrategies(rules)",
        "function autoplayRequest()",
        "async function autoplay(turns)",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the auto-play control is missing {piece}"
        );
    }
    for turns in [
        "1", "2", "3", "4", "5", "10", "20", "30", "40", "50", "100", "150", "200", "250",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{turns}\"")),
            "the auto-play turn counts are missing {turns}"
        );
    }
    assert!(EMBEDDED_INDEX.contains("<option value=\"all\">All</option>"));
    // Ten turns is what it is set to before anyone picks (operator, 2026-11-20:
    // "default for auto play can be 10 turns").
    assert!(EMBEDDED_INDEX.contains("<option value=\"10\" selected>10</option>"));
    // The picker is filled from the server's roster, never a hardcoded list.
    assert!(EMBEDDED_INDEX
        .contains("const roster = Array.isArray(rules.strategies) ? rules.strategies : []"));
    assert!(EMBEDDED_INDEX.contains("fillStrategies(RULES)"));
    // The choice rides on every request, so a run continued turn by turn
    // cannot change agent halfway through.
    assert!(EMBEDDED_INDEX.contains("async function autoplayBatch(turns, strategy)"));
    assert!(EMBEDDED_INDEX.contains("request_id: requestId"));
    assert!(EMBEDDED_INDEX.contains("AUTOPLAY_BATCH_TIMEOUT_MS = 120000"));
    // Pressing it again stops, rather than queueing a second run.
    assert!(EMBEDDED_INDEX.contains("if (autoplaying) { autoplayStop = true; return; }"));
    assert!(EMBEDDED_INDEX.contains("while (inFlight)"));
}

/// Every turn auto-play simulates has to reach the screen as a frame.
///
/// This is the operator's standing requirement, and auto-play was the one loop
/// that broke it. It asked the engine for a *batch* of turns and got back
/// only the state after the last one, so a batch of ten played ten turns
/// and drew one — nine turns simulated, delivered to nobody, gone. The
/// batch doubled while responses were quick, which is why it looked like
/// turns were skipped "sometimes": the run began at one turn per request
/// and grew away from it within a second.
///
/// Two properties fix it and both are load-bearing. The request is for one
/// turn, so every turn has a state of its own. And the paint happens inside
/// an animation frame, because two states rendered inside one display
/// refresh are composited into a single frame — a turn can otherwise be
/// simulated, delivered, drawn, and still never appear on a screen.
#[test]
fn auto_play_draws_a_frame_for_every_turn_it_plays() {
    // One turn per request, both the first and every one after it.
    assert!(EMBEDDED_INDEX.contains("inFlight = autoplayBatch(1, strategy);"));
    assert!(EMBEDDED_INDEX.contains(
        "inFlight = played > 0 && left > 0 && !autoplayStop ? autoplayBatch(1, strategy) : null;"
    ));
    // One presented frame per turn.
    assert!(EMBEDDED_INDEX.contains(
        "return new Promise(drawn => requestAnimationFrame(() => { render(st); drawn(); }));"
    ));
    assert!(EMBEDDED_INDEX.contains("await autoplayFrame(next);"));
    // The adaptive batch is what dropped the turns. It must not come back,
    // in any of the three shapes it had.
    for gone in [
        "batch = elapsed < 250",
        "const ask = Math.min(batch, left)",
        "await autoplayBatch(ask, strategy)",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "auto-play is batching turns again, so turns go unseen: {gone}"
        );
    }
}

/// Which named Great Person a kind is offering is a world fact — it
/// depends on who every civilization has retired — so the client cannot
/// derive it and used to say "a Great Merchant" where Civ 6 says "Marco
/// Polo, 60 Faith". And enough points is not enough on its own: a Great
/// Scientist wants a Campus, a Great Writer wants an open Great Work
/// slot. A card with the points and no Recruit button reads as broken
/// unless it says which.
#[test]
fn browser_names_the_great_person_the_points_are_buying() {
    let mut session = Session::new(current());
    for _ in 0..2 {
        session.act(&json!({"type": "end_turn"}));
    }
    let state = session.state();
    let offers = &state["me"]["great_person_offers"];
    assert!(offers.is_object(), "the observation must carry the offers");
    for (kind, offer) in offers.as_object().unwrap() {
        assert!(offer["name"].is_string(), "{kind} offer has no name");
        assert!(offer["points"].is_number(), "{kind} offer has no threshold");
        assert!(
            offer["blocked"].is_string() || offer["blocked"].is_null(),
            "{kind} blocker must be a reason or nothing"
        );
    }
    // And the screen shows all three.
    assert!(EMBEDDED_INDEX.contains("const offered = me.great_person_offers || {};"));
    assert!(EMBEDDED_INDEX.contains("offer ? offer.name : `Great ${titleCase(kind)}`"));
    assert!(EMBEDDED_INDEX.contains("offer && offer.blocked"));
}

/// Past three or four cities, clicking each one on the map to find out
/// whether it is building anything stops being navigation and becomes a
/// chore — which is why Civ 6 has a report for it. The Cities screen is
/// that report: one row per city, the ones waiting on an order first,
/// because that is the only reason to open it in a hurry.
#[test]
fn browser_lists_the_whole_empire() {
    assert!(EMBEDDED_INDEX.contains("function empireCities()"));
    assert!(EMBEDDED_INDEX.contains("{id: \"cities\", icon: \"⌂\", name: \"Cities\"},"));
    assert!(EMBEDDED_INDEX.contains("cities: empireCities,"));
    // It opens on Cities: a wide empire wants the list before the panels.
    assert!(EMBEDDED_INDEX.contains("let empireTab = \"cities\";"));
    // Idle cities sort first and badge the tab, so the screen says how
    // much is waiting without being opened.
    assert!(EMBEDDED_INDEX.contains("Number(idle(second)) - Number(idle(first))"));
    assert!(EMBEDDED_INDEX.contains("case \"cities\":"));
    // Each row goes somewhere: the city screen, or the city itself.
    assert!(EMBEDDED_INDEX.contains("closeEmpire();openCityScreen("));
    assert!(EMBEDDED_INDEX.contains("closeEmpire();centerOn("));
}

/// Losing your last city ends the game for the person at the keyboard
/// even though the world plays on, and the engine answers their
/// `end_turn` with "not your turn". Before this, an eliminated player
/// kept a live End Turn button on a map they could not touch, and Enter
/// earned them a red error toast. Same shape as the winner case, found
/// by losing an Emperor game rather than winning one.
#[test]
fn browser_tells_the_player_when_they_have_been_eliminated() {
    assert!(EMBEDDED_INDEX
        .contains("const eliminated = state.players[0] && state.players[0].alive === false;"));
    assert!(EMBEDDED_INDEX
        .contains("button.disabled = over || eliminated || autoplaying || turnAdvancePending;"));
    assert!(EMBEDDED_INDEX.contains("You have been defeated<span class=\"endturn-hint\">"));
    // The keys agree with the button.
    assert!(EMBEDDED_INDEX
        .contains("if (state.players[0] && state.players[0].alive === false) return;"));
    // A defeat draws the finale card, and the victory path must not wipe
    // a card it did not draw.
    assert!(EMBEDDED_INDEX.contains("st.players[0].alive === false;"));
    assert!(EMBEDDED_INDEX.contains("} else if (!fallen && !drawn) {"));
    // A spectated world has nobody to eliminate.
    assert!(EMBEDDED_INDEX.contains("const fallen = !SPEC && !gameFinished(st)"));
}

#[test]
fn browser_runs_a_civ_six_turn_loop() {
    for piece in [
        "function turnBlockers()",
        "function standingNotices()",
        "function drawTurnLoop()",
        "function advanceTurn(force = false)",
        "function openTurnIfNew()",
        "function advanceToNextUnit(force = false)",
        "function unitNeedsOrders(unit)",
        "id=\"notify\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the browser turn loop is missing {piece}"
        );
    }
    // Blockers are announced in priority order, highest first.
    let order = [
        "kind: \"capture\"",
        "kind: \"deal\"",
        "kind: \"congress\"",
        "kind: \"dedication\"",
        "kind: \"government\"",
        "kind: \"policy\"",
        "kind: \"research\"",
        "kind: \"civic\"",
        "kind: `produce:${city.id}`",
        "kind: \"units\"",
    ];
    let mut previous = 0;
    for blocker in order {
        let at = EMBEDDED_INDEX
            .find(blocker)
            .unwrap_or_else(|| panic!("turn blocker {blocker} is missing"));
        assert!(
            at > previous,
            "turn blockers must be enumerated in priority order; {blocker} is out of place"
        );
        previous = at;
    }
    // Shift overrides the blockers; without that a disagreement with the
    // priority order becomes a trap the player cannot leave.
    assert!(EMBEDDED_INDEX.contains("advanceTurn(ev.shiftKey)"));
    assert!(EMBEDDED_INDEX.contains("if (next && !force) { next.act(); drawTurnLoop(); return; }"));
    // Standing orders are the client's own; they must never masquerade as
    // engine state, and a skip must expire with the turn that set it.
    assert!(EMBEDDED_INDEX.contains(
        "if (held.order === \"skip\") return held.turn === state.turn ? \"skip\" : null;"
    ));
    assert!(EMBEDDED_INDEX.contains("function wakeSleepers()"));
}

/// A world wearing Civilization VI's own arrangement, so that a person who
/// has played that game can read this one without being told where
/// anything is. The geometry below is read off the installed game's
/// interface definitions (`Base/Assets/UI`), not remembered:
/// `TopPanel.xml` for the yield strip, `LaunchBar.xml` for the two ringed
/// tree hooks that lead the bar, `WorldTracker.xml` for the research and
/// civic panels under it, `MinimapPanel.xml` (`Anchor="L,B"`) for the
/// chart, and `ActionPanel.xml` / `NotificationPanel.xml` (`Anchor="R,B"`)
/// for the corner the turn control owns and the rail that climbs out of
/// it. One class carries all of it — `body.civ6-frame` — and the two ways
/// in keep a class each: `playing-solo` for a seat somebody is holding,
/// `watching-world` for a simulation being watched.
#[test]
fn a_study_plan_starts_its_next_step_as_each_turn_opens() {
    // The engine studies one thing at a time, so a plan is the page's to carry
    // out: it has to start the next step without being asked.
    let open_turn = EMBEDDED_APP_JS
        .split_once("function openTurnIfNew() {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("openTurnIfNew is a top-level function")
        .0;
    assert!(open_turn.contains("setTimeout(followStudyPlan);"));
    // A plan never outlives its world, and an agent holding the seat is not
    // overruled by a plan the player made before handing it over.
    assert!(EMBEDDED_APP_JS.contains("if (held && held.seed === seed) studyPlans = held;"));
    assert!(EMBEDDED_APP_JS
        .contains("if (!state?.me || SPEC || autoplaying || gameFinished(state)) return;"));
    // Every node in the tree is a click, because any node can be planned to.
    assert!(EMBEDDED_APP_JS.contains("(n === current ? \"\" : ` onclick='pickTree"));
}

/// A game under the debugger opens on the Debugger view (operator
/// 2026-11-19: the single player UI "really gunks up the screen" and "should
/// kinda really be replaced with the player hud, governors+policy box, and
/// victory tracker ... We can call this Debugger. we can save the existing
/// layout as like a single player mode"). The bar's Single player switch
/// puts the Civilization VI arrangement on and takes it off, and the choice
/// is kept for the next visit. A held seat with no debugger behind it has no
/// switch, so it keeps the arrangement.
#[test]
fn the_debugger_opens_on_the_debugger_view_and_single_player_is_a_switch() {
    for piece in [
        // One flag, off unless this browser chose Single player.
        "let SOLO_UI = (() => { try { return localStorage.getItem(\"civvis-debugger-view-v1\") === \"single\"; } catch (_) { return false; } })();",
        "function civ6Frame() { return playingSolo() && (SOLO_UI || !state.debug); }",
        "function debuggerView() { return playingSolo() && !civ6Frame(); }",
        "document.body.classList.toggle(\"debugger-view\", debuggerView());",
        // The switch is in the bar, pressed while the arrangement is on.
        "<button data-dbg=\"solo-ui\" aria-pressed=\"false\"",
        "<span class=\"dbg-word\">Single player</span></button>",
        "else if (action === \"solo-ui\") setSoloUi(!SOLO_UI);",
        "try { localStorage.setItem(\"civvis-debugger-view-v1\", SOLO_UI ? \"single\" : \"debugger\"); } catch (_) {}",
        "solo: SOLO_UI,",
        "soloUi.setAttribute(\"aria-pressed\", deck.solo ? \"true\" : \"false\");",
        // The seat's governors and policies stand on the map, without the
        // two buttons that belong to a live Civilization VI game; Edge of
        // Tomorrow asks for them too.
        "function liveTrackerShown() { return livePause.available || debuggerView() || (!!window.civvisSeatTracker && playingSolo()); }",
        "const me = liveTrackerShown() && state && state.me;",
        "box.hidden = !liveTrackerShown();",
        "body.debugger-view .livepause-buttons, body.debugger-view #livepause-note { display: none; }",
        // The view is for reading: nothing is selected, a press on the map
        // reads as it does for a watcher, and the seat's rail and launch
        // bar stay off.
        "if (SPEC || debuggerView()) sel = null;",
        // Nor in Edge of Tomorrow, whose seat is moved only by Auto-play.
        "const waiting = debuggerView() || window.civvisSeatHandsOff ? [] : unitsNeedingOrders();",
        "if (!state || SPEC || debuggerView()) { rail.classList.remove(\"on\"); return; }",
        // The keys that play the seat wait for Single player too: a stray
        // Enter must not end a turn that was only being read. Nor in Edge of
        // Tomorrow, where the person only picks a strategy, runs it and
        // jumps back (operator 2026-11-29).
        "if ((SPEC || debuggerView() || window.civvisSeatLookOnly) && !binding.spectator) return;",
        "!((livePause.available || debuggerView()) && state.me);",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the Debugger view is missing {piece}"
        );
    }
}

#[test]
fn browser_seats_a_person_in_the_civ_six_arrangement() {
    for piece in [
        "id=\"civtop\"",
        "id=\"worldtracker\"",
        "id=\"rankingsbtn\"",
        "function playingSolo() { return !!state && !SPEC; }",
        "function drawSoloHud()",
        "function drawCivTop()",
        "function drawWorldTracker()",
        "function launchTreeHook(kind)",
        "document.body.classList.toggle(\"playing-solo\", solo);",
        "document.body.classList.toggle(\"civ6-frame\", civ6Frame());",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the single-player arrangement is missing {piece}"
        );
    }
    // The arrangement is settled before the panels that live in it are
    // drawn; otherwise the first frame of a played game paints the
    // spectator's masthead and then throws it away.
    let solo = EMBEDDED_INDEX
        .find("  drawSoloHud();")
        .expect("the arrangement must be part of the render pass");
    let frame = EMBEDDED_INDEX
        .find("drawSide(newWorld); drawPlayerHud();\n  renderOwesMapPaint = false;\n  draw(); drawMini(); drawUbar();")
        .expect("the complete frame");
    assert!(solo < frame);

    // TopPanel.lua's `RefreshYields` runs Science, Culture, Faith, Gold,
    // Tourism, in that order, and only Faith and Gold carry a balance
    // beside their rate (`YieldButton_DoubleLabel`).
    let strip = EMBEDDED_INDEX
        .split_once("  const yields = !empire ? \"\" :\n")
        .expect("the yield strip")
        .1
        .split_once("  const meters = !empire")
        .expect("end of the yield strip")
        .0;
    let mut previous = 0;
    for yield_key in [
        "key:\"science\"",
        "key:\"culture\"",
        "key:\"faith\"",
        "key:\"gold\"",
        "key:\"tourism\"",
    ] {
        let at = strip
            .find(yield_key)
            .unwrap_or_else(|| panic!("the top panel is missing {yield_key}"));
        assert!(
            at > previous,
            "the top panel must read in Civ 6's order; {yield_key} is out of place"
        );
        previous = at;
    }
    assert!(strip.contains("key:\"faith\", icon:\"☼\", stock:"));
    assert!(strip.contains("key:\"gold\", icon:\"⛁\", stock:"));
    assert!(!strip.contains("key:\"science\", icon:\"⌬\", stock:"));

    // LaunchBar.xml opens with the tech tree and the civics tree, each
    // ringed by the meter of what it is studying, and then runs
    // Government, Religion, Great People, Great Works, Climate, Governors,
    // History. The reports and the foreign-affairs rooms are that game's
    // partial-screen hooks, upper right, read right to left: Reports, Era
    // progress, Trade routes, City-States, Espionage.
    assert!(EMBEDDED_INDEX.contains(
        "launchTreeHook(\"science\") + launchTreeHook(\"culture\") +\n    LAUNCH_BAR_ORDER"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "const LAUNCH_BAR_ORDER = [\"government\", \"religion\", \"people\", \"works\","
    ));
    assert!(EMBEDDED_INDEX.contains("\"climate\", \"governors\", \"history\"];"));
    assert!(EMBEDDED_INDEX.contains("style=\"--ring:${pct}%\""));
    for piece in [
        "id=\"hooksbar\"",
        "id=\"hooktabs\"",
        "const HOOK_BAR = [",
        "{tab: \"spies\"},\n  {tab: \"states\"},\n  {tab: \"trade\"",
        "{tab: \"era\", sense:",
        "{tab: \"cities\", icon: \"▤\", name: \"Reports\",",
        "body.civ6-frame #hooksbar {",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the partial-screen hooks are missing {piece}"
        );
    }
    // The hooks and the launch bar stand under the standings masthead,
    // not beside it: both are placed off one band the masthead sets.
    assert!(EMBEDDED_INDEX.contains("top: var(--solo-bar-top); right: auto; bottom: auto;"));
    assert!(EMBEDDED_INDEX.contains("right: var(--panel-edge); top: var(--solo-bar-top);"));
    assert!(EMBEDDED_INDEX.contains(
        "body.civ6-frame.rankings-open:not(.overlay-players-hidden) #maparea {\n    --solo-masthead:"
    ));
    // The four screens Civ 6 hangs on that bar and this client had no
    // screen for.
    for piece in [
        "{id: \"works\", icon: \"▣\", name: \"Great Works\"}",
        "{id: \"climate\", icon: \"☂\", name: \"Climate\"}",
        "{id: \"history\", icon: \"◷\", name: \"History\"}",
        "{id: \"era\", icon: \"✦\", name: \"Era Progress\"}",
        "function empireGreatWorks()",
        "function empireClimate()",
        "function empireHistory()",
        "function empireEra()",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the launch bar's screen is missing {piece}"
        );
    }

    // The corners. End Turn owns the lower right (ActionPanel.xml) with
    // what the turn is waiting on and the choices that would settle it
    // over it; the selected unit stands inboard of that corner, the
    // notification rail climbs out of it, and the chart takes the lower
    // left the standings masthead used to make unusable. The button is
    // the deck's old node, now written in the corner — not re-parented,
    // and not a second copy.
    let corner = EMBEDDED_INDEX
        .find("<div id=\"actionpanel\" aria-label=\"Turn actions\">")
        .expect("the action corner");
    let end_turn = EMBEDDED_INDEX
        .find("<button class=\"primary\" id=\"endturn\">End turn</button>")
        .expect("End Turn");
    assert!(
        corner < end_turn && end_turn - corner < 400,
        "End Turn stands in the corner"
    );
    assert_eq!(EMBEDDED_INDEX.matches("id=\"endturn\"").count(), 1);
    assert!(!EMBEDDED_INDEX.contains("panel.appendChild(footer);"));
    for piece in [
        "id=\"actionhead\"",
        "id=\"actionoptions\"",
        "function paintActionCorner()",
        "function actionOptionsFor(next)",
        "const ACTION_OPTION_CAP = 12;",
        "body.civ6-frame #actionpanel {",
        "html:not(.seat-known) #actionpanel { display: none !important; }",
        "publishSoloHeight(panel, \"--solo-action-height\");",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the action corner is missing {piece}"
        );
    }
    // Every option is one of the engine's legal actions posted the way the
    // tree, the city screen and the deck already post it — never an
    // action the corner composed itself.
    let options = EMBEDDED_INDEX
        .split_once("function actionOptionsFor(next) {")
        .expect("the options")
        .1
        .split_once("\nfunction paintActionCorner()")
        .expect("the end of the options")
        .0;
    for post in [
        "pickTree(${JSON.stringify(tree)},${JSON.stringify(n)})",
        "send(${JSON.stringify(entry.sites[0])})",
        "selectUnitById(${unit.id})",
        "send(${JSON.stringify(action)})",
    ] {
        assert!(
            options.contains(post),
            "the corner must post {post} unchanged"
        );
    }
    assert!(
        !options.contains("{type:"),
        "the corner composes no action of its own"
    );
    assert!(EMBEDDED_INDEX.contains(
        "top: var(--solo-below-bars); right: var(--panel-edge); bottom: var(--solo-corner-clearance);"
    ));
    assert!(EMBEDDED_INDEX.contains("flex-direction: column-reverse;"));
    assert!(EMBEDDED_INDEX.contains("body.civ6-frame .minimap-frame {"));
    assert!(EMBEDDED_INDEX.contains("left: var(--panel-edge); right: auto;"));
    // Single player opens with the command deck showing, because auto-play
    // lives there; a phone keeps the map, and a player's own choice survives.
    // Applying the default does not persist a choice.
    assert!(EMBEDDED_INDEX.contains(
        "togglePanel(chosen ? chosen === \"closed\" : window.CIVVIS_PHONE || window.matchMedia(\"(max-width: 720px)\").matches, false);"
    ));
    // The debugger opens straight onto the game: no card stands in front of
    // it (operator, 2026-11-21: "remove the warning on the AI debugger").
    assert!(!EMBEDDED_INDEX.contains("solo-notice") && !EMBEDDED_INDEX.contains("soloNotice"));
    assert!(EMBEDDED_INDEX.contains("return anyScreenOpen();"));

    // Rankings remain available on demand. Initialization must not save the
    // default as though the player had explicitly chosen it.
    assert!(EMBEDDED_INDEX.contains(
        "body.civ6-frame:not(.rankings-open) #playerhud,\n  \
             body.civ6-frame:not(.rankings-open) #victoryhud { display: none; }"
    ));
    assert!(EMBEDDED_INDEX.contains("function toggleRankingsReport(open, persist = true)"));
    assert!(EMBEDDED_INDEX.contains("toggleRankingsReport(chosen === \"1\", false);"));
    assert!(EMBEDDED_INDEX.contains("const SOLO_RANKINGS_KEY = \"civvis-solo-rankings-v2\";"));
    assert!(!EMBEDDED_INDEX.contains("civvis-map-overlays-v1\", rankings"));

    // The button says what is blocking it in that game's own words —
    // `LOC_ACTION_PANEL_*` from `Base/Assets/Text/en_US/InGameText.xml`.
    for (blocker, phrase) in [
        ("research", "Choose research"),
        ("civic", "Choose civic"),
        ("produce", "Choose production"),
        ("units", "Unit needs orders"),
        ("capture", "Keep city?"),
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("button: \"{phrase}\"")),
            "the {blocker} blocker must read as Civ 6's own button does: {phrase}"
        );
    }
    assert!(EMBEDDED_INDEX.contains(": \"Next turn\";"));

    // The custom properties the arrangement composes are declared where
    // `--panel-edge` is, or every `calc()` naming both is invalid at
    // computed-value time and the panel silently falls back to `auto`.
    let vars = EMBEDDED_INDEX
        .find("  body.civ6-frame #maparea {")
        .expect("the arrangement's own custom properties");
    let edge = EMBEDDED_INDEX
        .find("--panel-edge: clamp(")
        .expect("the shared edge gutter");
    assert!(
        EMBEDDED_INDEX[vars..].contains("--solo-corner-clearance: calc(var(--panel-edge)"),
        "the corner clearance must be composed on #maparea"
    );
    assert!(edge < vars);

    // A battlefield has no empire behind it, so the strip keeps the turn
    // and the era and drops the rest, and neither the world tracker nor
    // the two tree hooks are painted at all.
    assert!(EMBEDDED_INDEX.contains("const empire = watched !== null && worldStandingsInPlay();"));
    assert!(EMBEDDED_INDEX.contains("const yields = !empire ? \"\" :"));
    assert!(EMBEDDED_INDEX.contains("const meters = !empire ? \"\" :"));
    assert!(EMBEDDED_INDEX
        .contains("if (arrangementSeat() === null || !RULES || !worldStandingsInPlay()) {"));

    // Civ 6 prints the eureka on every tree node, and the inspiration on
    // the civic panel. Showing the bolt only once the boost has landed
    // says it at the one moment it is worthless.
    assert!(EMBEDDED_INDEX.contains("function boostRequirement(spec) {"));
    assert!(EMBEDDED_INDEX.contains("const BOOST_PHRASES = {"));
    assert!(EMBEDDED_INDEX.contains("const BOOST_FAMILIES = ["));
    // A studied node folds to one line before this (bf02c4ee1).
    assert!(EMBEDDED_INDEX.contains("const wants = boosted.has(n) ? \"\" : boostRequirement(s);"));
    assert!(EMBEDDED_INDEX.contains("const wants = isBoosted ? \"\" : boostRequirement(spec);"));
    // Every boost the ruleset ships gets a sentence; the generic fallback
    // exists for a trigger added tomorrow, not for the ones shipped now.
    {
        let rules = crate::rules::Rules::embedded();
        let phrases = EMBEDDED_INDEX
            .split_once("const BOOST_PHRASES = {")
            .expect("the bare triggers")
            .1
            .split_once("\n};")
            .expect("the bare trigger table's end")
            .0;
        let families = EMBEDDED_INDEX
            .split_once("const BOOST_FAMILIES = [")
            .expect("the prefixed triggers")
            .1
            .split_once("\n];")
            .expect("the prefixed trigger table's end")
            .0;
        let mut unlabelled: Vec<String> = Vec::new();
        for (name, boost) in rules
            .techs
            .iter()
            .filter_map(|(name, spec)| spec.boost.as_ref().map(|b| (name, b)))
            .chain(
                rules
                    .civics
                    .iter()
                    .filter_map(|(name, spec)| spec.boost.as_ref().map(|b| (name, b))),
            )
        {
            let trigger = &boost.trigger;
            let bare = phrases.contains(&format!("\n  {trigger}:"));
            let prefixed = trigger.split_once(':').is_some_and(|(head, _)| {
                families.contains(&format!("[\"{head}:\"")) || head == "unit_and_improve"
            });
            if !bare && !prefixed {
                unlabelled.push(format!("{name} ({trigger})"));
            }
        }
        assert!(
            unlabelled.is_empty(),
            "these boosts would print their raw trigger: {}",
            unlabelled.join(", ")
        );
    }

    // Civilization VI opens a city on what it can build. The plot market
    // is a fold at the foot of that column, never ahead of it.
    let build = EMBEDDED_INDEX
        .split_once("  let build = \"\";")
        .expect("the city build column")
        .1
        .split_once("column.innerHTML = build;")
        .expect("end of the city build column")
        .0;
    let producing = build
        .find("city-group-head\">Producing")
        .expect("the producing group");
    let categories = build
        .find("const order = [\"Repairs\", \"Districts\", \"Buildings\", \"Wonders\", \"Units\", \"Projects\"];")
        .or_else(|| build.find("for (const category of order) {"))
        .expect("the production categories");
    let plots = build
        .find("city-group-head\">Buy plots")
        .expect("the plot market");
    assert!(
        producing < categories,
        "a city opens on what it is producing"
    );
    assert!(
        categories < plots,
        "the plot market comes after the production list"
    );
    assert!(build.contains("<details class=\"city-group city-plots\""));
}

/// Civilization VI opens a city on the map, not on a screen over it.
///
/// `CityPanel.xml` and `ProductionPanel.xml` are docked panels: the city
/// stands where the selected unit's panel does, the production list runs down
/// the right edge above End Turn, and the world between them stays in view
/// and in play. The page used to cover the map with a dialog, which hid the
/// one thing a district or a purchased tile is chosen by.
#[test]
fn a_city_opens_on_the_map_rather_than_over_it() {
    // The section is a layer the two panels stand on, and takes no clicks.
    assert!(EMBEDDED_INDEX.contains("<section id=\"cityscreen\" role=\"region\""));
    let layer = EMBEDDED_INDEX
        .split_once("  #cityscreen {\n")
        .expect("the city layer")
        .1
        .split_once("}")
        .expect("end of the city layer")
        .0;
    assert!(layer.contains("inset: 0;"));
    assert!(layer.contains("pointer-events: none;"));
    assert!(EMBEDDED_INDEX
        .contains("  .city-panel, .city-build {\n    position: absolute; pointer-events: auto;"));
    // End Turn stays in its corner; only its duplicate list steps aside.
    assert!(EMBEDDED_INDEX.contains("body.city-open #actionoptions { display: none; }"));
    assert!(EMBEDDED_INDEX.contains("bottom: var(--solo-corner-clearance, var(--panel-edge));"));

    // The map's keys work under an open city: it is not one of the screens
    // that hold the keyboard, and Escape still puts it down.
    let screens = EMBEDDED_APP_JS
        .split_once("function anyScreenOpen() {")
        .expect("the screens that hold the keyboard")
        .1
        .split_once("\n}")
        .expect("end of anyScreenOpen")
        .0;
    assert!(!screens.contains("cityScreenOpen()"));
    assert!(EMBEDDED_APP_JS.contains("if (cityScreenOpen()) { closeCityScreen(); return true; }"));

    // One corner, one selection: a unit selected, or open country pressed,
    // puts the city down, and stepping between cities carries the panels.
    assert!(EMBEDDED_APP_JS.contains("if (sel && cityScreenOpen()) closeCityScreen();"));
    assert!(EMBEDDED_APP_JS.contains("sel = null; selCity = null;\n    // A press on open country puts the city down, as it does in Civ 6.\n    closeCityScreen();"));
    assert!(EMBEDDED_APP_JS.contains("if (cityScreenOpen()) openCityScreen(next.id);"));
    // An order closes the panels; a purchase leaves them up.
    assert!(EMBEDDED_APP_JS.contains("if (action.type === \"produce\") closeCityScreen();"));

    // Orders and purchases are pages of one list, each row one button.
    assert!(EMBEDDED_APP_JS.contains("const CITY_BUILD_TABS = [[\"production\", "));
    assert!(EMBEDDED_APP_JS.contains(
        "`<button class=\"build-item${current ? \" current\" : \"\"}\" type=\"button\" `"
    ));
    // No name in either list carries a tile's coordinates.
    assert!(!EMBEDDED_APP_JS
        .contains("<span class=\"build-name\">${name} @ ${action.pos.join(\",\")}</span>"));
    assert_eq!(
        EMBEDDED_APP_JS
            .matches("titleCase(itemName(entry.item))")
            .count(),
        0
    );

    // Land is bought on the land: priced on both maps, and the mode stays up
    // for the next tile.
    assert!(EMBEDDED_APP_JS.contains("function beginPlotPick(cityId) {"));
    assert!(EMBEDDED_APP_JS.contains("onclick=\"beginPlotPick(${city.id})\">"));
    assert!(EMBEDDED_APP_JS.contains(
        "priceSitePick(site, cell.center.x, cell.center.y - planetCellInradius(cell) * .52,"
    ));
    assert!(EMBEDDED_APP_JS
        .contains("priceSitePick(site, x, y - (tile ? elev(tile) : 0) - S * .45, S * .43);"));
    assert!(EMBEDDED_APP_JS
        .contains("if (sitePick && sitePick.plots && !beginPlotPick(cityId)) cancelSitePick();"));
}

/// Civilization VI shows a city's yields while that city is selected, whether
/// or not the yield icons are on for the whole map.
#[test]
fn a_selected_city_shows_what_its_land_yields() {
    // Its own land while its panels are up, and the priced plots as well
    // while land is being bought; never over a watched world.
    let tiles = EMBEDDED_APP_JS
        .split_once("function cityYieldTiles() {")
        .expect("the city's yield tiles")
        .1
        .split_once("\n}\n")
        .expect("end of the city's yield tiles")
        .0;
    assert!(tiles.contains("if (!state || !cityYieldsShowing()) return null;"));
    assert!(tiles.contains("const tiles = new Set((city.owned_tiles || []).map(key));"));
    assert!(
        tiles.contains("if (buying) for (const site of sitePick.sites.keys()) tiles.add(site);")
    );
    assert!(EMBEDDED_APP_JS
        .contains("return !SPEC && Boolean((sitePick && (sitePick.plots || sitePick.citizens)) || cityScreenOpen());"));
    // Both maps read it, and the yield icons being on still shows everything.
    assert_eq!(
        EMBEDDED_APP_JS
            .matches("const cityTiles = SHOW_YIELDS ? null : cityYieldTiles();\n  if (!SHOW_YIELDS && !cityTiles) return;")
            .count(),
        2
    );
    // Over the GPU globe the Canvas above only walks every cell when some
    // overlay asks it to. Without this the city's own tiles were never
    // offered to the overlay, and nothing drew.
    assert!(
        EMBEDDED_APP_JS.contains("SHOW_YIELDS || cityYieldsShowing() || state.arena_flags?.length")
    );
    // A globe cell found by key carries no `inradius` of its own; the price
    // was sized by one and drew at whatever size the last painter left.
    assert!(!EMBEDDED_APP_JS.contains("cell.inradius * .58"));
}

/// A watched simulation wears the laboratory, not Civilization VI's
/// arrangement.
///
/// #2382 gave the spectator the same frame a played seat wears and put the
/// standings masthead and the arena rail behind ☗ with it. Over a
/// simulation those two *are* the instrument — the thing an operator opened
/// the page to read — so hiding them by default hid the experiment. The
/// frame is a played seat's again, and this is the test that says so: not
/// that the watcher's pieces are placed correctly, but that the watcher has
/// none of them.
#[test]
fn a_watched_simulation_keeps_the_laboratory() {
    // The frame answers to one predicate, and that predicate starts with the
    // seat: nobody watching can reach it.
    assert!(EMBEDDED_INDEX
        .contains("function civ6Frame() { return playingSolo() && (SOLO_UI || !state.debug); }"));
    assert!(EMBEDDED_INDEX.contains("document.body.classList.toggle(\"civ6-frame\", civ6Frame());"));

    // Every piece #2382 added for the watcher is gone, markup, style and
    // pass alike. A spectator-only element that nothing paints is worse
    // than no element: it reads as a feature to whoever finds it next.
    for gone in [
        "diploribbon",
        "watching-world",
        "RIBBON_FIGURES",
        "arrangeWatchHud",
        "civvis-watch-rankings-v1",
        "civvis-watch-deck-v1",
        "deckChoiceKey",
        "watchingWorld",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "a watched world keeps the laboratory, so {gone} has nothing left to do"
        );
    }

    // The transport and the auto-play controls stay in the deck they are
    // written in — Start new game first, then who plays the seat and for
    // how long — and neither node is re-parented. End Turn is the one
    // control that left: it stands in the action corner on the map.
    assert!(!EMBEDDED_INDEX.contains("panel.appendChild(bar);"));
    assert!(EMBEDDED_INDEX.contains("<div id=\"specbar\" style=\"display:none\">"));
    let deck = EMBEDDED_INDEX
        .split_once("<div class=\"side-actions\" aria-label=\"Simulation controls\">")
        .expect("the deck's action area")
        .1;
    let footer = deck
        .find("id=\"humanfooter\"")
        .expect("the auto-play controls in the deck");
    let transport = deck
        .find("id=\"specbar\"")
        .expect("the transport in the deck");
    let close = deck.find("</div>\n  </div>").unwrap_or(deck.len());
    assert!(
        transport < footer && footer < close,
        "Start new game leads the deck and the auto-play controls follow it"
    );
    assert!(
        !deck[..close].contains("id=\"endturn\""),
        "End Turn is the corner's, not the deck's"
    );
    // The auto-play button says how long the loan is, and follows the
    // picker beside it.
    assert!(EMBEDDED_INDEX.contains("▶▶ Auto-play 10 turns</button>"));
    assert!(EMBEDDED_INDEX.contains("function syncAutoplayLabel()"));
    assert!(EMBEDDED_INDEX.contains("`▶▶ Auto-play ${turns} turn${turns === 1 ? \"\" : \"s\"}`"));
    assert!(EMBEDDED_INDEX.contains(
        "document.getElementById(\"autoplayturns\").onchange = () => syncAutoplayLabel();"
    ));

    // The report's own class still exists — ☗ folds the masthead and the
    // rail away for a look at the map — but only a played seat ever wears
    // the frame those rules hang off, so a watched world simply shows them.
    assert!(EMBEDDED_INDEX.contains(
        "body.civ6-frame:not(.rankings-open) #playerhud,\n  \
             body.civ6-frame:not(.rankings-open) #victoryhud { display: none; }"
    ));
    let rankings = EMBEDDED_INDEX
        .split_once("function toggleRankingsReport(open, persist = true) {")
        .expect("the rankings report")
        .1
        .split_once("\n}")
        .expect("the end of the rankings report")
        .0;
    assert!(
        !rankings.contains("civvis-map-overlays-v1") && !rankings.contains("OVERLAY_"),
        "the rankings report must never write the shared overlay preferences"
    );
    assert!(rankings.contains("if (persist && playingSolo()) {"));

    // A compact map area stacks the report into one band with rules
    // carrying two ids (`#maparea.player-hud-compact #playerhud`), which
    // outrank the arrangement's own one-id selectors however far down
    // they are written. The report is placed again at that weight, or it
    // opens over the yield strip.
    for piece in [
        "body.civ6-frame.rankings-open #maparea.player-hud-compact #playerhud {",
        "body.civ6-frame.rankings-open #maparea.player-hud-compact #victoryhud {",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the compact report must be placed at the compact HUD's own weight: {piece}"
        );
    }
}

#[test]
fn browser_next_action_prefers_nearby_unvisited_units_before_revisiting() {
    let start = EMBEDDED_INDEX
        .find("const nextActionVisited = new Set();")
        .expect("next action should retain a visited-unit pass");
    let end = EMBEDDED_INDEX[start..]
        .find("// Civ 6's explicit previous/next-unit controls")
        .map(|offset| start + offset)
        .expect("the ordinary unit cycle should remain separate from next action");
    let action_pass = &EMBEDDED_INDEX[start..end];

    // Mark the current unit before looking for candidates, so the action
    // moves onward instead of selecting the unit already under review.
    let mark_current = action_pass
        .find("if (origin) nextActionVisited.add(origin.id);")
        .expect("next action should mark the current unit visited");
    let fresh_candidates = action_pass
        .find("let candidates = waiting.filter(unit => !nextActionVisited.has(unit.id));")
        .expect("next action should prefer unvisited units");
    assert!(
        mark_current < fresh_candidates,
        "the current unit must be visited before the fresh candidate set is made"
    );
    let revisit = action_pass
        .find("if (!candidates.length) {")
        .expect("next action should reopen visited units after a full pass");
    assert!(
        fresh_candidates < revisit,
        "visited units may be reconsidered only after every fresh candidate"
    );
    assert!(action_pass.contains("nextActionVisited.clear();"));
    assert!(action_pass
        .contains("candidates = waiting.filter(unit => !origin || unit.id !== origin.id);"));
    // `whexDist` keeps the nearest-unit promise true across wrapped map
    // seams instead of measuring the long way around the world.
    assert!(
        action_pass.contains("whexDist(origin.pos, first.pos) - whexDist(origin.pos, second.pos)")
    );
    assert!(action_pass.contains("nextActionVisited.add(sel.id);"));
    assert!(EMBEDDED_INDEX.contains(
        "function nextAction() {\n  if (!state || SPEC) return;\n  advanceToNextActionUnit(true);"
    ));
    // Two different passes, two different keys. `.` and `,` are Civ 6's
    // NextUnit and PrevUnit — a reversible walk of the roster — and `N` is
    // the nearby-action pass this client has and that game does not. `1`
    // is EndTurn there, so it can no longer be either of them.
    assert!(EMBEDDED_INDEX.contains("if (step > 0) { advanceToNextUnit(true); return; }"));
    assert!(EMBEDDED_INDEX.contains("{id: \"NextAction\", key: \"n\", run: () => nextAction()},"));
    assert!(EMBEDDED_INDEX.contains("{id: \"NextUnit\", key: \".\", run: () => cycleUnit(1)},"));
    assert!(EMBEDDED_INDEX.contains("{id: \"PrevUnit\", key: \",\", run: () => cycleUnit(-1)},"));
    assert!(
        EMBEDDED_INDEX.contains("{id: \"EndTurn\", key: \"1\", run: () => advanceTurn(false)},")
    );
    assert!(!EMBEDDED_INDEX.contains("id: \"NextUnitTab\""));
}

/// Resting over a tile reports it, the way Civ 6's plot tooltip does — and
/// it keeps doing so after the map has been panned or the simulation advances.
///
/// `dragMoved` outlives its gesture: the click that follows clears it, and
/// a drag released off the canvas never produces one. A hover guard that
/// reads it therefore goes permanently quiet after the first pan, which is
/// exactly how the tooltip died. The guard has to ask whether a gesture is
/// in flight *now*.
#[test]
fn resting_over_a_tile_delays_details_survives_a_pan_and_tracks_new_turns() {
    assert!(
        EMBEDDED_INDEX.contains("dragState || mapTouches.size || rdrag) {"),
        "the hover guard must test a live gesture, never the stale dragMoved flag"
    );
    assert!(
        EMBEDDED_INDEX.contains("const TILE_TIP_DELAY_MS = 350;")
            && EMBEDDED_INDEX.contains("(!reveal && !tileTipVisible)")
            && EMBEDDED_INDEX.contains("}, TILE_TIP_DELAY_MS);"),
        "tile details must wait for the pointer to rest, even across snapshot renders"
    );
    assert!(
        EMBEDDED_INDEX.contains("drawCaptureChoice();\n  refreshTileTip();"),
        "each delivered simulation snapshot must refresh an open tile tooltip"
    );
    for piece in [
        "function tileMoveCost(t)",
        "function tileDefense(t)",
        "function appealBand(appeal)",
        "function tileYieldMarkers(yields)",
        "function tileDetailYieldWords(yields, sign = false)",
        "const TILE_TIP_YIELD_ORDER = [\"food\", \"production\", \"gold\", \"science\", \"culture\", \"faith\"];",
        "class=\"tip-yield-group\"",
        "class=\"tip-yield-marker\"",
        "--tip-yield-fill:${YPIP[kind]};--tip-yield-cell:${cell};",
        "--tip-yield-portion:${Math.round(portion * 100)}%",
        "function tileBuiltTipLines(t, city)",
        "function districtTipLines(t)",
        "Base district yields:",
        "adjacencyLines(t.adjacency, \"Adjacency yields\", t.district)",
        "Total district yields:",
        "function tileResourceTipLine(t)",
        "★ ${cityName} ★",
        " · <span class=\"tip-yields\">${yieldMarkers}</span>",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the tile tooltip is missing {piece}"
        );
    }
    let tip_start = EMBEDDED_INDEX
        .find("function tileTipLines(t, pos, tileKey) {")
        .expect("the map detail formatter is declared");
    let tip_end = EMBEDDED_INDEX[tip_start..]
        .find("\n// tooltip")
        .map(|offset| tip_start + offset)
        .expect("the map detail formatter ends before tooltip lifecycle code");
    let details = &EMBEDDED_INDEX[tip_start..tip_end];

    // These are intentionally a stable reading order: unit, the thing built
    // on the tile and its yield ledger, owning empire/city, the ground and
    // its total yields, movement, defense, then appeal.
    let ordered = [
        "lines.push(`<span class=\"tip-unit\">${civPossessive(civ)} ${titleCase(unit.type)} - ",
        "lines.push(...tileBuiltTipLines(t, city));",
        "const owner = tileOwnershipTipLine(t);",
        "lines.push(tileTerrainTipLine(t));",
        "const resource = tileResourceTipLine(t);",
        "lines.push(...tileBaseYieldLines(t));",
        "const yields = tileTotalYields(t);",
        "lines.push(`Movement: ${movement}`);",
        "lines.push(`Defense: ${defenseText}`);",
        "lines.push(\"Appeal: \" + (t.appeal > 0 ? \"+\" : \"\") + t.appeal +",
    ];
    let mut previous = 0;
    for piece in ordered {
        let at = details
            .find(piece)
            .unwrap_or_else(|| panic!("the map-detail order is missing {piece}"));
        assert!(
            at >= previous,
            "{piece} must follow the preceding map-detail row"
        );
        previous = at;
    }
    assert!(details.contains("${civPossessive(civ)} ${titleCase(unit.type)} - "));
    assert!(details.contains(
        "const unitStatus = unitHasHealth(unit) ? `${fmtYield(unit.hp)} HP` : \"capturable\";"
    ));
    assert!(details.contains("unitStatus + \"</span>\""));
    assert!(details.contains("? (tileImpassable(t) ? \"Impassable\" : \"Unknown\")"));
    assert!(details.contains("const defenseText = (defense > 0 ? \"+\" : \"\") + defense;"));
    assert!(!details.contains(" MP"));
    assert!(!details.contains("Capital: "));
    assert!(!details.contains("<b>"));
    assert!(
        !details.contains("districtLensLabel("),
        "supplemental lens details use words rather than the old emoji-yield helper"
    );
    let terrain_start = EMBEDDED_INDEX
        .find("function tileTerrainTipLine(t) {")
        .expect("the terrain detail formatter is declared");
    let terrain_end = EMBEDDED_INDEX[terrain_start..]
        .find("\nfunction tileResourceTipLine")
        .map(|offset| terrain_start + offset)
        .expect("the terrain detail formatter ends before resources");
    let terrain = &EMBEDDED_INDEX[terrain_start..terrain_end];
    let feature = terrain
        .find("if (t.feature)")
        .expect("features are included first");
    let ground = terrain
        .find("geography.push(titleCase(t.terrain)")
        .expect("terrain is included");
    let continent = terrain
        .find("if (t.continent")
        .expect("continents are included last");
    assert!(
        feature < ground && ground < continent,
        "feature, terrain, continent order"
    );
    let development_start = terrain_end;
    let development_end = EMBEDDED_INDEX[development_start..]
        .find("\nfunction tileTipLines")
        .map(|offset| development_start + offset)
        .expect("the resource formatter ends before details");
    let development = &EMBEDDED_INDEX[development_start..development_end];
    assert!(
        development.contains("function tileResourceTipLine(t)")
            && development.contains("Resource: "),
        "resources are named after the terrain"
    );
    for emoji in [
        "●", "🥾", "🛡", "🌸", "👁", "♜", "✦", "⌂", "⬡", "🏗", "🛤", "🏛", "⚑", "⚡",
    ] {
        assert!(
            !details.contains(emoji),
            "map details should use text and map yield markers, not {emoji}"
        );
    }
}

/// The map's own overlays must be siblings, not each other's children.
///
/// `<section>` does not self-close on a nested `<section>`, so one missing
/// `</section>` silently reparents everything after it. That is how the
/// tooltip, Diplomacy, the city screen, Quick Deals and the capture choice
/// all ended up inside `#empire`, which is `display: none` until the
/// Government screen is open — every one of them invisible, with no error
/// anywhere. Nothing in the CSS or the script can find this; only the
/// markup can.
#[test]
fn the_map_overlays_are_siblings_and_not_nested_dialogs() {
    let start = EMBEDDED_INDEX
        .find("<div id=\"maparea\">")
        .expect("the map area is declared");
    let end = EMBEDDED_INDEX
        .find("<div id=\"side\">")
        .expect("the side panel follows it");
    // Pure markup: the inline script is far below this window.
    let markup = &EMBEDDED_INDEX[start..end];
    let mut depth = 0i32;
    let mut at = 0usize;
    while let Some(next) = markup[at..].find("<section") {
        let open = at + next;
        let close = markup[at..open].matches("</section>").count() as i32;
        depth -= close;
        assert!(depth >= 0, "a stray </section> closes past the map area");
        depth += 1;
        at = open + "<section".len();
    }
    depth -= markup[at..].matches("</section>").count() as i32;
    assert_eq!(
        depth, 0,
        "every map overlay must close its own <section>; an unclosed one \
             hides the tooltip and every dialog after it inside #empire"
    );
}

/// The primary map controls read left to right in the order a viewer
/// reaches for them: collapse the command deck, set the map area, face
/// north, zoom in, zoom out, let the world turn, and dismiss. When
/// relevant, the sky route is a second row beneath that primary row.
/// The spin sits past the zoom rather than beside the compass: the
/// controls before it are things a viewer does to the picture and reaches
/// for repeatedly, and this one is a standing choice about the world that
/// is usually set once.
/// Dismissal is last in that primary row because it is the only one that
/// removes the bar, and it hides itself while the deck is collapsed —
/// Display Settings is the only way back and it lives inside the deck.
#[test]
fn the_map_controls_run_from_collapse_to_dismiss() {
    let dock = EMBEDDED_INDEX
        .split_once("<div id=\"map-controls-dock\">")
        .expect("the map control dock")
        .1
        .split_once("<div id=\"map-area-editor\"")
        .expect("the end of the map control dock")
        .0;
    let mut previous = 0usize;
    let mut last = "the start of the dock";
    for control in [
        "id=\"paneltoggle\"",
        "id=\"mapareaset\"",
        "id=\"compass\"",
        "id=\"zin\"",
        "id=\"zout\"",
        "id=\"spin\"",
        "data-overlay-close=\"controls\"",
        "id=\"skynav\"",
    ] {
        let at = dock
            .find(control)
            .unwrap_or_else(|| panic!("the map controls are missing {control}"));
        assert!(
            at > previous,
            "the map controls run in reading order: {control} must follow {last}"
        );
        previous = at;
        last = control;
    }
    assert!(
        EMBEDDED_INDEX.contains(
            r#"body.sidebar-hidden .overlay-close[data-overlay-close="controls"] { display: none; }"#
        ),
        "the dismiss control must go while the deck that restores it is collapsed"
    );
}

/// Pointing at somebody else's unit is answered by the engine, never by
/// the viewer: step costs, rivers, cliffs, borders, zone of control, sight
/// promotions and elevation are all rules, and a client that re-derived
/// any of them would draw a range the board does not honour. So the
/// browser asks `/intel` and paints the answer.
///
/// Which means the route has to exist in *both* routers. `wasm.rs` is the
/// whole server on the published build and is `cfg`-gated away from every
/// native compile, so an endpoint added here and forgotten there works
/// perfectly in development and is dead on the site people watch. This
/// reads the browser router's source rather than calling it, for the same
/// reason its own module says its tests live here.
#[test]
fn reading_a_unit_is_asked_of_the_engine_by_both_routers() {
    let js = EMBEDDED_APP_JS;
    assert!(js.contains(r#"fetchJSON("/intel", {method:"POST","#));
    // The two questions, one press each, and the second only where it is
    // not already an order.
    assert!(js.contains(r#"readUnitIntel(pos, "move")"#));
    assert!(js
        .contains(r#"if (!sel) { if (pos) readUnitIntel(pos, "sight", false); draw(); return; }"#));
    // Both readings are drawn on the flat board and on the globe.
    assert!(js.contains("function drawFlatUnitIntel()"));
    assert!(js.contains("function drawPlanetUnitIntel(cells)"));
    assert!(js.contains("drawFlatUnitIntel();"));
    assert!(js.contains("drawPlanetUnitIntel(cells);"));
    // A live world moves the subject; the reading follows it or goes away.
    assert!(js.contains("function syncUnitIntel()"));
    assert!(js.contains("syncUnitIntel();"));

    for router in [include_str!("../server.rs"), include_str!("../wasm.rs")] {
        assert!(
            router.contains(r#"("POST", "/intel")"#),
            "every router that serves this viewer must serve /intel; the \
                 browser build is the one civvis.ai actually runs"
        );
    }

    // And the page has to hand the question to that router at all. On the
    // published build there is no socket: `beta/shim.js` intercepts
    // `fetch` and passes exactly the paths it recognises to the engine in
    // the worker, so a path missing from that list is quietly sent to the
    // network and comes back a 404. Checked for every route the browser
    // build answers rather than only the new one — the drift this catches
    // is silent by construction, and it costs nothing to catch it all.
    let shim = include_str!("../../beta/shim.js");
    let listed = shim
        .split_once("const ENGINE_ROUTES = new Set([")
        .expect("the shim's engine route list")
        .1
        .split_once("]);")
        .expect("the end of the route list")
        .0;
    let mut checked = 0usize;
    for opening in ["(\"GET\", \"", "(\"POST\", \""] {
        for tail in include_str!("../wasm.rs").split(opening).skip(1) {
            let Some((path, _)) = tail.split_once("\")") else {
                continue;
            };
            if !path.starts_with('/') || path.contains(' ') {
                continue;
            }
            checked += 1;
            assert!(
                listed.contains(&format!("\"{path}\"")),
                "the browser build answers {path} but its fetch shim never \
                     hands it over, so the published page 404s on it"
            );
        }
    }
    assert!(checked > 10, "the route scan found almost nothing to check");
}

/// The viewer is one source shared by the native socket and the published
/// WASM page. A literal engine request added to that source must therefore
/// be present in all three layers: both Rust routers and the browser shim
/// that decides which fetches enter the WASM worker. Before this contract,
/// native-only `/civ6` requests fell through to civvis.ai and looked like a
/// generic network failure on the published page.
#[test]
fn every_viewer_engine_request_is_served_by_both_runtimes_and_the_shim() {
    fn viewer_paths(js: &str) -> std::collections::BTreeSet<String> {
        let marker = "fetchJSON(";
        let mut paths = std::collections::BTreeSet::new();
        let mut scan = 0usize;
        while let Some(relative) = js[scan..].find(marker) {
            let at = scan + relative;
            let args_start = at + marker.len();
            let args = &js[args_start..];
            let leading = args.len() - args.trim_start().len();
            let literal_start = args_start + leading;
            let trimmed = &js[literal_start..];
            let Some(&quote) = trimmed.as_bytes().first() else {
                break;
            };
            if !matches!(quote, b'"' | b'\'' | b'`') {
                scan = literal_start + 1;
                continue;
            }
            let body = &trimmed[1..];
            let Some(end) = body.find(quote as char) else {
                break;
            };
            let literal = &body[..end];
            let path = literal.split(['?', '#', '$']).next().unwrap_or(literal);
            if path.starts_with('/') {
                paths.insert(path.to_string());
            }
            scan = literal_start + end + 2;
        }
        paths
    }

    fn router_has(source: &str, path: &str) -> bool {
        ["GET", "POST"]
            .into_iter()
            .any(|method| source.contains(&format!("(\"{method}\", \"{path}\")")))
    }

    let viewer_source = format!("{EMBEDDED_APP_JS}{EMBEDDED_APP_SETUP_JS}");
    let paths = viewer_paths(&viewer_source);
    assert!(
        paths.len() >= 20,
        "the viewer route scan found too little to protect: {paths:?}"
    );
    let native = include_str!("../server.rs");
    let browser = include_str!("../wasm.rs");
    let shim = include_str!("../../beta/shim.js")
        .split_once("const ENGINE_ROUTES = new Set([")
        .expect("the browser shim's engine route list")
        .1
        .split_once("]);\n")
        .expect("the end of the browser shim's engine route list")
        .0;
    // These paths are deliberately page-local because the browser owns
    // the capability the native server gets from disk. Keep the list
    // explicit: adding another local route must be a conscious parity
    // decision, not a way for an engine endpoint to disappear unnoticed.
    let browser_local = ["/saves"];
    for path in paths {
        assert!(
            router_has(native, &path),
            "the shared viewer requests {path}, but the native router does not serve it"
        );
        assert!(
            router_has(browser, &path) || browser_local.contains(&path.as_str()),
            "the shared viewer requests {path}, but neither the WASM router nor its explicit local route list serves it"
        );
        assert!(
            shim.contains(&format!("\"{path}\"")),
            "the shared viewer requests {path}, but the browser shim sends it to the network"
        );
    }
}

/// The reasoning journal reaches both builds. `ai_reasoning` is attached in
/// each lane's own `/state` arm, outside `decorate`, so the parity test
/// below cannot see it drift — and it did drift: the strategy panel's
/// decision factors were permanently empty on civvis.ai for as long as the
/// feature existed, in exactly the silent #1301 shape, because only the
/// socket lane ever parsed `&think=`.
#[test]
fn the_reasoning_feed_reaches_the_browser_build() {
    let native = include_str!("../server.rs");
    let browser = include_str!("../wasm.rs");
    for source in [native, browser] {
        assert!(
            source.contains("query_value(") && source.contains("\"think\""),
            "a /state lane no longer parses the reasoning cursor"
        );
    }
    assert!(native.contains("observed[\"ai_reasoning\"] = session.reasoning_json(cursor);"));
    assert!(browser.contains(
        "o[\"ai_reasoning\"] = session.reasoning_json(cursor.parse::<u64>().unwrap_or(0));"
    ));
}

/// Every field `decorate` attaches to `/state` is either mirrored by the
/// browser build's `decorate_browser` or on the deliberate list below
/// with the reason it is not. The failure this exists for is silent by
/// construction and invisible where features are developed: a local
/// `civvis play` fills a new field, the viewer row built on it works in
/// every test its author runs, and the same row sits on its placeholder
/// on civvis.ai for the life of the tab — host telemetry shipped two
/// permanent "Unavailable" rows exactly this way (#1301).
#[test]
fn every_decorated_state_field_reaches_the_browser_build_or_says_why_not() {
    fn body_of<'a>(source: &'a str, signature: &str) -> &'a str {
        let start = source.find(signature).expect(signature);
        let rest = &source[start..];
        let end = rest[1..].find("\nfn ").map(|i| i + 1).unwrap_or(rest.len());
        &rest[..end]
    }
    fn emitted_keys(body: &str) -> std::collections::BTreeSet<String> {
        body.split("o[\"")
            .skip(1)
            .filter_map(|tail| tail.split_once('"'))
            .map(|(key, _)| key.to_string())
            .collect()
    }

    let native = emitted_keys(body_of(include_str!("../server.rs"), "fn decorate("));
    let browser = emitted_keys(body_of(include_str!("../wasm.rs"), "fn decorate_browser("));
    assert!(
        native.len() >= 10 && browser.len() >= 5,
        "the scan found too little to mean anything: {native:?} / {browser:?}"
    );

    // Native-only, each with the mechanism that stands in for it on the
    // published build. "No consumer" is only acceptable while it is true —
    // building a viewer row on such a field moves it out of this list.
    let native_only: std::collections::BTreeMap<&str, &str> = [
        (
            "restart_in",
            "beta/shim.js synthesizes the finale countdown",
        ),
        (
            "restart_in_ms",
            "beta/shim.js synthesizes the finale countdown",
        ),
        (
            "restart_hold",
            "beta/shim.js re-arms and counts its own holds",
        ),
        (
            "turn_ms",
            "the page times its own turn interval (#1301 pattern)",
        ),
        ("turn_compute_ms", "page-side observation stands in (#1301)"),
        (
            "tactics_match",
            "native match series; no viewer consumer today",
        ),
        (
            "spectator_paused",
            "the session carries it on both lanes; \
             decorate only forces it during a supervisor swap",
        ),
    ]
    .into_iter()
    .collect();

    for key in native.difference(&browser) {
        assert!(
            native_only.contains_key(key.as_str()),
            "`decorate` attaches {key:?} and `decorate_browser` does not — \
                 mirror it in src/wasm.rs, give the viewer a page-side stand-in, \
                 or add it to this test's native-only list with the reason. \
                 Without one of those the field is permanently empty on civvis.ai \
                 while working everywhere the feature was developed."
        );
    }
    for (key, reason) in &native_only {
        assert!(
            native.contains(*key),
            "the native-only list says {key:?} ({reason}) but `decorate` no \
                 longer attaches it; delete the stale row"
        );
        assert!(
            !browser.contains(*key),
            "{key:?} is mirrored in the browser now; its native-only row \
                 ({reason}) is stale and hides future drift"
        );
    }
    // The browser may attach extras of its own, but only ones the native
    // lane also serves somewhere — a browser-only field would fail on the
    // native lane in exactly the mirrored way.
    for key in browser.difference(&native) {
        assert!(
            include_str!("../server.rs").contains(&format!("o[\"{key}\"]"))
                || include_str!("../server.rs").contains(&format!("\"{key}\":")),
            "`decorate_browser` attaches {key:?} and the native lane never \
                 serves it; the local `civvis play` viewer would be the one \
                 with the permanently empty row"
        );
    }
}

/// A world nobody is steering can turn on its own — once asked. It holds
/// still when the page opens (operator-directed, 2026-08-15; it opened
/// turning from #1453 until then), and the button starts it and is
/// remembered. Three things about the turn itself are the whole of it and
/// none of them may drift:
///
/// It goes about the world's poles rather than about anything the camera
/// is doing, so a globe turns the way a planet does from wherever it is
/// being watched, and a flat chart — whose columns run round that same
/// axis — gets the identical turn as a pan along it. Both send the ground
/// west to east, which is left to right under a north-up camera, so both
/// carry the camera the other way: the globe by a negative angle about the
/// pole, the chart by subtracting from `cam.x`.
///
/// A full turn takes thirty-six seconds — a viewing rate rather than an
/// astronomical one, slow enough that a reader following a war keeps their
/// place while the ground moves — and the little globe on the button keeps
/// that same period, so the control is a reading of the map rather than a
/// label on it. The two are read off each other below rather than pinned
/// twice, so retuning the world retunes the button or fails here.
///
/// A hand on the world stops it, and it stays stopped when the hand lets
/// go. All three ways of taking hold — the pointer drag, the two-finger
/// pinch and the one-finger pan — stop it as they take the camera. But a
/// hand is not a choice: it saves nothing, so the hold lasts for this world
/// only and the next world, or the next visit, opens as the button last left
/// it. Under the first storage key every drag wrote "off" for good, and a
/// visitor who had looked around once never saw the world turn again
/// (operator, 2026-11-11: "it should default on"); the key was renamed so
/// those stored drags are not read as choices.
#[test]
fn the_world_turns_about_its_own_poles_until_a_hand_stops_it() {
    let js = EMBEDDED_APP_JS;
    // Default off: only an explicit "1" from a previous visit — the
    // button, remembered — turns it, and the control opens saying so.
    assert!(
        js.contains(r#"let WORLD_SPIN = localStorage.getItem(WORLD_SPIN_STORAGE_KEY) === "1";"#)
    );
    assert!(EMBEDDED_INDEX.contains(
        r#"<button id="spin" type="button" aria-pressed="false" title="Let the world turn" aria-label="Let the world turn" data-phone-label="Spin">"#
    ));
    // The poles, not the camera's up and not the screen's sideways.
    assert!(js.contains("const WORLD_POLE = [0, 0, 1];"));
    assert!(js.contains(
        "applyPlanetBasis(planetSpin(basis, WORLD_POLE, \
             -2 * Math.PI * dt / worldSpinPeriodMs));"
    ));
    assert!(js.contains("cam.x -= WW() * dt / worldSpinPeriodMs;"));
    // Nothing else may be holding the camera while it turns.
    for guard in [
        "!dragState && !touchGesture && !cameraFlight && !cameraZoom",
        "!cameraFollowManual",
    ] {
        assert!(
            js.split_once("function spinRunning()")
                .expect("the spin's own running test")
                .1
                .split_once('}')
                .expect("the end of spinRunning")
                .0
                .contains(guard),
            "a turning world must yield to whatever else is aiming the camera: {guard}"
        );
    }
    // Watch as frames one empire and keeps it framed, so the world holds
    // still for it rather than carrying that empire off the stage.
    assert!(
        js.split_once("function spinAvailable()")
            .expect("the spin's availability test")
            .1
            .split_once('}')
            .expect("the end of spinAvailable")
            .0
            .contains("if (Number.isInteger(state?.view_player)) return false;"),
        "a turning world would carry the watched empire off the stage"
    );
    assert_eq!(
        js.matches("takeCameraControl(); stopWorldSpin();").count(),
        3,
        "the pointer drag, the pinch and the one-finger pan each stop the \
             turn as they take the camera"
    );
    // A hand holds the world and saves nothing; only `setWorldSpin`, which
    // the button and the bar call, writes the preference.
    let hand = js
        .split_once("function stopWorldSpin() {")
        .expect("the hand's stop")
        .1
        .split_once("\n}\n")
        .expect("the end of stopWorldSpin")
        .0;
    assert!(hand.contains("WORLD_SPIN = false;"));
    assert!(
        !hand.contains("localStorage") && !hand.contains("setWorldSpin("),
        "a drag of the map must not be saved as the viewer's choice"
    );
    assert_eq!(
        js.matches("localStorage.setItem(WORLD_SPIN_STORAGE_KEY")
            .count(),
        1,
        "the preference has one writer"
    );
    assert!(js.contains(r#"const WORLD_SPIN_STORAGE_KEY = "civvis-world-spin-2";"#));
    // The next world opens as the button last left it.
    assert!(js.contains("if (newWorld) restoreWorldSpin();"));
    assert!(js.contains(r#"const saved = localStorage.getItem(WORLD_SPIN_STORAGE_KEY) === "1";"#));
    // The button is the instrument: a globe whose meridian keeps the
    // world's own period, lit only while there is a world turning — and
    // it opens unlit, because the world opens still.
    assert!(EMBEDDED_INDEX.contains(r#"<button id="spin" type="button" aria-pressed="false""#));
    let period_ms: u64 = js
        .split_once("const WORLD_SPIN_PERIOD_MS = ")
        .expect("the spin's period")
        .1
        .split_once(';')
        .expect("the end of the period")
        .0
        .parse()
        .expect("a plain number of milliseconds");
    assert_eq!(period_ms, 36_000, "one full turn every thirty-six seconds");
    let meridian = EMBEDDED_INDEX
        .split_once("animation: spinMeridian var(--world-spin-period, ")
        .expect("the button's own turn")
        .1
        .split_once("s)")
        .expect("the end of the meridian's period")
        .0;
    assert_eq!(
        meridian.parse::<u64>().expect("whole seconds"),
        period_ms / 1000,
        "the globe on the button keeps the world's period, or it is a label \
             that lies about what the map is doing"
    );
    assert!(js.contains(
        "spinButton.style.setProperty(\"--world-spin-period\", `${worldSpinPeriodMs}ms`);"
    ));
    assert!(EMBEDDED_INDEX.contains(r#"#zoomctl #spin[aria-pressed="true"]:not(:disabled) {"#));
}

/// Hovering the spin button opens a volume bar for the turn: the rabbit's one
/// full turn a second at the top, the turtle low down, and the very bottom a
/// halt. Off is the one state behind both the button and the bottom of the bar.
#[test]
fn the_spin_button_opens_a_speed_bar_from_halt_to_one_turn_a_second() {
    let js = EMBEDDED_APP_JS;
    let page = EMBEDDED_INDEX.as_str();
    let bar = page
        .split_once(r#"<div id="spin-speed" role="group""#)
        .expect("the speed bar sits with the spin button")
        .1
        .split_once("</div>")
        .expect("the end of the speed bar")
        .0;
    assert!(bar.contains(r#"type="range" min="0" max="20" step="1""#));
    let at = |mark: &str| bar.find(mark).unwrap_or_else(|| panic!("{mark}"));
    assert!(at("&#x1F407;") < at("&#x1F422;"), "rabbit above the turtle");
    assert!(at("&#x1F422;") < at("&#x25A0;"), "halt below the turtle");
    assert!(page.contains("#spin-wrap:hover #spin-speed,"));
    assert!(js.contains("const WORLD_SPIN_FASTEST_PERIOD_MS = 1000;"));
    assert!(js.contains("const WORLD_SPIN_DEFAULT_SPEED = 8, WORLD_SPIN_TOP_SPEED = 20;"));
    assert!(js.contains("setWorldSpin(speed > 0);"));
    assert!(js.contains("spinSpeedBar.value = String(WORLD_SPIN ? worldSpinSpeed : 0);"));
}

/// The spin button means every world, not only the one units stand on: a
/// body with its ground on the canvas turns at the Earth's pace, in the
/// direction a drag to the right sends the ground.
#[test]
fn the_spin_turns_every_world_showing_its_ground() {
    let js = EMBEDDED_APP_JS;
    let body_of = |name: &str| {
        js.split_once(name)
            .unwrap_or_else(|| panic!("{name}"))
            .1
            .split_once("\n}\n")
            .unwrap_or_else(|| panic!("the end of {name}"))
            .0
    };
    assert!(body_of("function advanceWorldSpin(dt)").contains("advanceSkyWorldSpin(dt);"));
    let sky = body_of("function advanceSkyWorldSpin(dt)");
    assert!(sky.contains("if (skyOnCanvas(place) && skyGroundFade(place) > 0)"));
    assert!(sky.contains("skyView(body.id).longitude -= 2 * Math.PI * dt / worldSpinPeriodMs;"));
    // A world can now turn under an arrival, so the flight settles once
    // whether it aims at the landing site or at the limb.
    let end = body_of("function skyLaunchEnd(");
    assert!(end.contains("const seat = launch.aimsAtLimb ? null : skyLandingSeats("));
    assert!(end.contains("if (launch.seatSeen)"));
    assert!(end.contains("launch.aimsAtLimb = true;"));
}

/// A launch crossing the stage has no depth. Reading one anyway made NaN,
/// `|| 1` hid it, and the hull was stretched by its speed in pixels: a
/// needle about six times a rocket's length going past the Moon.
#[test]
fn a_rocket_on_a_route_with_no_depth_keeps_its_own_length() {
    let js = EMBEDDED_APP_JS;
    assert!(js.contains("const depth = limb && Number.isFinite(climb) ? climb * limb.r : 0;"));
    assert!(!js.contains("const depth = limb ? (ahead.z - behind.z) * limb.r : 0;"));
}

/// Parked at another world with home out of the picture, a launch going
/// somewhere else goes by along the top of the frame, left to right, in
/// about two seconds. One landing on the world in view still comes in and
/// brakes, so that question has to be asked first.
#[test]
fn a_launch_passing_another_world_crosses_the_top_of_the_frame() {
    let js = EMBEDDED_APP_JS;
    let plan = js
        .split_once("function skyPlanMission(")
        .expect("the mission planner")
        .1
        .split_once("\n}\n")
        .expect("the end of the mission planner")
        .0;
    let arrive = plan
        .find("return {kind:\"arrive\"}")
        .expect("a landing in view");
    let passing = plan
        .find("if (!skyHomeInPicture(radius, centerX, centerY, stage)) return {kind:\"crossing\"};")
        .expect("a launch going by");
    let ascent = plan.find("skyBestAscent(").expect("a climb from the pad");
    assert!(arrive < passing && passing < ascent);

    let flyby = js
        .split_once("function skyLaunchFlyby(")
        .expect("the flyby route")
        .1
        .split_once("\n}\n")
        .expect("the end of the flyby route")
        .0;
    // At its own launch's rate: twice as fast in a world watched at Max.
    assert!(flyby.contains("launch.duration = skyLaunchMs(launch, SKY_FLYBY_MS);"));
    assert!(flyby.contains("launch.endsAt = launch.t0 + launch.duration;"));
    assert!(flyby.contains("return {start:{x:left, y}, end:{x:right, y},"));
    assert!(js.contains("const SKY_FLYBY_MS = 2200;"));
    assert!(js.contains("const SKY_FLYBY_TOP = SKY_LABEL_TOP + 18,"));
    assert!(js.contains("const fade = film.flyby || film.lands ? 1 : trailFade;"));
}

/// A rocket goes by only what is short of where it is going. Watching the
/// Moon you do not see an Earth satellite go past, and watching Mars you do
/// not see a Moon rocket.
#[test]
fn a_launch_goes_by_only_what_is_short_of_its_destination() {
    let js = EMBEDDED_APP_JS;
    let flight = js
        .split_once("function skyGlobeFlight(")
        .expect("the flight")
        .1
        .split_once("function drawSkyLaunches(")
        .expect("the end of the flight")
        .0;
    let refused = flight
        .find("if (!skyLaunchPassesHere(place, centerX, centerY, stage)) return null;")
        .expect("the rule");
    let flyby = flight
        .find("route.crossing = skyLaunchFlyby(launch, stage, margin);")
        .expect("the flyby");
    assert!(refused < flyby);
    // The name of a far-off satellite must not wait at the edge of a picture
    // that has no Earth in it either.
    assert!(flight.contains("if (!place && radius <= 10 && skyHomeInPicture("));

    let rule = js
        .split_once("function skyLaunchPassesHere(")
        .expect("the rule's body")
        .1
        .split_once("\n}\n")
        .expect("the end of the rule")
        .0;
    // A satellite names no body, and a destination is not short of itself.
    assert!(rule.contains("return !!place &&"));
    assert!(rule.contains("Math.hypot(place.x - centerX, place.y - centerY) - place.r;"));
}

/// A landing comes down, raises dust and plants a flag, and the marker left
/// on the world afterwards is the last frame of that same drawing.
#[test]
fn a_landing_plants_a_ship_and_a_flag_that_stay() {
    let js = EMBEDDED_APP_JS;
    let body_of = |name: &str| {
        js.split_once(name)
            .unwrap_or_else(|| panic!("{name}"))
            .1
            .split_once("\n}\n")
            .unwrap_or_else(|| panic!("the end of {name}"))
            .0
    };
    let landings = body_of("function drawSkyLandings(");
    assert!(landings.contains("if (skyLanderFits(place, gap)) {"));
    assert!(landings.contains("skyLandingUnderway(player.id, place.id, now)"));
    let lander = body_of("function drawSkyLander(");
    assert!(lander.contains("const progress = landing ? landing.progress : 1;"));
    assert!(lander.contains("drawLaunchSmoke("));
    assert!(lander.contains("drawSkyLanderFlag("));

    // All three worlds: the exoplanet counts whoever actually got there, and
    // that landing is queued when its distance runs out.
    assert!(js.contains("moon:\"moon\", mars:\"mars\", exo:\"arrival\""));
    assert!(
        js.contains("body.id === \"exo\" ? crews.expedition.filter(skyExpeditionArrived) : [];")
    );
    assert!(body_of("function queueSkyLaunches(").contains("mission:\"arrival\""));

    // The flight hands over to the landing rather than fading out above it.
    let flight = body_of("function skyGlobeFlight(");
    assert!(flight.contains("{...film, lands:true, hover:approach.hover}"));
    let painter = body_of("function drawLaunchFlight(");
    assert!(painter.contains("launch.touchdown = {size, hover:film.hover};"));
}

/// A landing that is watched settles where it lands. Half of any world is
/// round the back, and a site there sent its rocket to the limb to fade out
/// with no ship and no flag left in view. The site is chosen once, as the
/// landing is planned, on ground that will be facing the viewer from then
/// until its flag has stood a while, and that ground is the site from
/// then on.
#[test]
fn a_watched_landing_settles_where_it_can_be_seen() {
    let js = EMBEDDED_APP_JS;
    let body_of = |name: &str| {
        js.split_once(name)
            .unwrap_or_else(|| panic!("{name}"))
            .1
            .split_once("\n}\n")
            .unwrap_or_else(|| panic!("the end of {name}"))
            .0
    };
    // One place per civilization and world: the settled one when there is
    // one, and every seat on the ground is read from it.
    let site = body_of("function skyLandingSite(");
    assert!(site.contains("SKY_SETTLED_SITES.get(`${bodyId}:${playerId}`)"));
    assert!(site.contains("if (settled) return settled;"));
    assert!(body_of("function skyLandingSeats(")
        .contains("planetProject(skyLandingSite(place.id, player.id),"));

    let settle = body_of("function skySettleLandingSite(");
    // Once per landing, and only where there is ground to choose.
    assert!(settle.contains("if (launch.sited) return;"));
    assert!(settle.contains("if (skyGroundFade(place) < .5 || !skyOnCanvas(place)) return;"));
    // In sight from now until the flag has stood a while, on a world that
    // turns whenever the spin is switched on, and clear of the frame and of
    // every panel.
    // The landing takes as long as this launch is played at.
    assert!(settle.contains("const down = arrivesIn + skyLaunchMs(launch, SKY_TOUCHDOWN_MS);"));
    assert!(settle.contains("const lenses = [0, arrivesIn, down, down + SKY_SITE_STAYS_MS]"));
    assert!(settle.contains(
        "const period = WORLD_SPIN && SPEC && spinAvailable() ? worldSpinPeriodMs : Infinity;"
    ));
    assert!(settle.contains("longitude:camera.longitude - 2 * Math.PI * wait / period}"));
    assert!(settle.contains("const boxes = skyWidgetBoxes();"));
    assert!(settle.contains("if (!open(point)) return 0;"));
    // A site that can already be seen is left where it is.
    assert!(settle
        .contains("if (sight(skyLandingSite(place.id, player.id)) >= SKY_SITE_FACING) return;"));
    assert!(settle.contains("SKY_SETTLED_SITES.set(`${place.id}:${player.id}`, site);"));

    // A flight settles it before it aims, and the expedition, which has no
    // flight coming in, as its landing begins.
    let end = body_of("function skyLaunchEnd(");
    let settled = end
        .find("skySettleLandingSite(launch, player, place, launchCrew, performance.now());")
        .expect("a flight settles its site");
    let aimed = end
        .find("const seat = launch.aimsAtLimb ? null : skyLandingSeats(")
        .expect("a flight aims at its seat");
    assert!(settled < aimed);
    let landings = body_of("function drawSkyLandings(");
    let settled = landings
        .find("if (landing) skySettleLandingSite(landing.launch, player, place, crew, now);")
        .expect("an arrival settles its site");
    let seated = landings
        .find("const seats = skyLandingSeats(place, crew);")
        .expect("the landings are seated");
    assert!(settled < seated);

    // A flag belongs to its world, not to the motion in the air: a new
    // world clears the sites, and a change of observed seat does not.
    assert!(js.contains("if (newWorld) SKY_SETTLED_SITES.clear();"));
    assert!(!body_of("function resetAnim()").contains("SKY_SETTLED_SITES"));
}

/// The map controls stand over the map's lower-left corner, outside the
/// command deck, whether the deck is open or collapsed (operator,
/// 2026-12-05: "please move the map controls back outside trhe left
/// poanel"). From 2026-12-03 to 2026-12-05 they rode at the open deck's
/// foot ("lets move the map controls inside the left panel"); the slot, the
/// page's move of the live nodes and the checks of where the dock stood are
/// gone with it, and the dock holds its strip of the map's bottom edge
/// again. The build tag keeps the screen's lower-right corner.
#[test]
fn the_map_controls_stand_over_the_map_outside_the_deck() {
    for gone in [
        "side-map-controls",
        "placeMapControlsDock",
        "mapControlsOverMap",
        "buildMarkClearance",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the page still moves the map controls into the deck: {gone}"
        );
    }
    let map_area = EMBEDDED_INDEX
        .split_once("<div id=\"maparea\">")
        .expect("the map area")
        .1
        .split_once("<div id=\"map-area-editor\"")
        .expect("the map-area editor")
        .0;
    assert!(map_area.contains("<div id=\"map-controls-dock\">"));
    assert!(EMBEDDED_INDEX.contains("  const controlClearance = edge + controlHeight + gap;\n"));
    assert!(EMBEDDED_INDEX.contains("  const clearance = edge + height + gap;\n"));
    let toggle = EMBEDDED_INDEX
        .split_once("function togglePanel(force, persist = true) {")
        .expect("the deck toggle")
        .1
        .split_once("\n}")
        .expect("the end of the deck toggle")
        .0;
    assert!(toggle.contains("document.body.classList.toggle(\"sidebar-hidden\", hide);"));
}

/// Gearing the wheel made fourteen orders of magnitude *reachable*; it did
/// not make them navigable. Sixty-five notches is a distance nobody
/// scrolls, and every one of them has to be aimed over empty space. So the
/// sky carries its own way about: the places the gearing already calls
/// arrivals, the shots that hold a whole scale, and the zoom laid out end
/// to end as a ladder — one complete route inside the map controls, up
/// only while there is a sky to cross.
#[test]
fn the_sky_carries_its_own_way_about() {
    // It is part of the map controls: the same dock and dismissal, in a
    // second row below the primary controls. The complete labelled route
    // stays together rather than splitting compact world glyphs by the
    // compass from the solar-system route above the map.
    let dock = EMBEDDED_INDEX
        .split_once("<div id=\"map-controls-dock\">")
        .expect("the map control dock")
        .1;
    let bar = dock.find("id=\"skynav\"").expect("the sky navigator");
    let zoom = dock
        .find("<div id=\"zoomctl\">")
        .expect("the zoom controls");
    let minus = dock.find("id=\"zout\"").expect("the zoom-out control");
    let exit = dock
        .find("data-overlay-close=\"controls\"")
        .expect("the map-control dismissal");
    assert!(
        zoom < bar,
        "the sky navigator belongs inside the map-control strip"
    );
    assert!(
        minus < exit && exit < bar,
        "the primary row dismisses before the second-row sky route"
    );
    assert!(EMBEDDED_INDEX.contains("#skynav[hidden] { display: none; }"));
    assert!(EMBEDDED_INDEX.contains("#zoomctl-main"));
    assert!(EMBEDDED_INDEX.contains("flex-direction: column;"));
    assert!(EMBEDDED_INDEX.contains("position: static; z-index: auto; align-self: flex-start;"));
    assert!(EMBEDDED_INDEX.contains("syncSkyNavDockGeometry();"));
    for part in [
        "id=\"skynav-worlds\"",
        "id=\"skynav-scales\"",
        "id=\"skyladder\"",
        "id=\"skyspan\"",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(part),
            "the sky navigator is missing {part}"
        );
    }
    assert!(
        !EMBEDDED_INDEX.contains("id=\"skyworlds\""),
        "the compact icon-only skyworlds strip is gone"
    );
    // Only home takes the bar down, and only while home fills the frame:
    // home is the one world with a board on it. Every other world is
    // somewhere to get back off, and two readings of that rule cost a pass
    // each. Keyed to home's *nominal* size the bar vanished the moment a
    // jump arrived anywhere but home — on Mars the Earth is drawn two
    // stages wide and is also a hundred million kilometres away and not on
    // the screen at all — and keyed to whatever the camera focused on it
    // vanished at the destination, because the star there is twelve times
    // its own planet, sits at the same catalogue point, and is not even
    // painted at that zoom.
    assert!(EMBEDDED_INDEX.contains("if (!focus || focus.body.id !== \"earth\") return true;"));
    assert!(EMBEDDED_INDEX.contains("return 2 * focus.drawn < stage * (SKY_NAV_UP ? 1.05 : .96);"));
    assert!(!EMBEDDED_INDEX.contains("const across = 2 * skyDrawnRadius(SKY_EARTH);"));
    // And it is synced before the branch, so it comes down when the world
    // under it is a flat board as surely as it goes up above a globe.
    let sync = EMBEDDED_INDEX
        .find("  syncSkyNav();")
        .expect("the sky navigator is synced from the renderer");
    let branch = EMBEDDED_INDEX
        .find("if (drawPlanetMap()) return;")
        .expect("the planet branch");
    assert!(
        sync < branch,
        "the sky navigator syncs before the renderer branches"
    );

    // The places are the arrivals and nothing else — one list, so the bar
    // can never name somewhere the gearing does not treat as a landing —
    // and only what this civilization may look at.
    assert!(EMBEDDED_INDEX.contains("  for (const id of SKY_ARRIVALS) {"));
    assert!(
        EMBEDDED_INDEX.contains("const known = new Set(skyKnownWorlds().map(body => body.id));")
    );
    assert!(EMBEDDED_INDEX
        .contains("const SKY_STOP_MARKS = {earth:\"◉\", moon:\"☾\", mars:\"♂\", exo:\"✧\"};"));
    // A named shot is the same arithmetic as the stop the zoom already
    // stops at, taken out of `skySystemFrame` rather than written twice.
    assert!(EMBEDDED_INDEX.contains("return skyFrameFor(skyOutermostFrame());"));
    assert!(EMBEDDED_INDEX.contains("function skyFrameFor(box)"));
    assert!(EMBEDDED_INDEX.contains("function skyStopScale(stop)"));
    assert!(EMBEDDED_INDEX.contains("  if (knowsNeighbourhood())"));
    // The sky stops at twenty light-years, and the stop is written as the
    // **width of the stage** rather than as a reach — which is the number
    // the bar prints under it. Every other shot out here is a radius inside
    // the padded frame, and a stop written that way printed `45.7 ly`
    // beneath itself: a view arguing with its own caption. `skyFrameFor`
    // and `skyReachForStageWidth` are the two directions of one conversion,
    // so the stop and the readout cannot drift apart.
    assert!(EMBEDDED_INDEX.contains("const SKY_STOP_LY = 20;"));
    assert!(EMBEDDED_INDEX.contains("function skyStopReach()"));
    assert!(EMBEDDED_INDEX.contains("function skyReachForStageWidth(width)"));
    assert!(EMBEDDED_INDEX.contains("function skyFramedBox()"));
    assert!(EMBEDDED_INDEX.contains(
        "  return width * Math.min(inside.width, inside.height) / (2 * skyStageSpan());"
    ));
    // And the drawn shell is half of it, so the ring spans the stage rather
    // than hanging off the edge of it.
    assert!(EMBEDDED_INDEX.contains("const SKY_BUBBLE_LY = SKY_STOP_LY / 2;"));
    // The top rung's stop is the voyage rather than a scale: the Sun at one
    // end and the route out towards the destination. It decides where the
    // camera leans, never how far it pulls back — a stop that quietly opens
    // whenever the expedition is aimed a long way off is not a stop — and
    // the lean is capped against the *stage*, which is not the same length
    // as the reach.
    assert!(EMBEDDED_INDEX.contains("  if (seesDestination()) return skyVoyageFrame();"));
    assert!(EMBEDDED_INDEX.contains("function skyVoyageFrame()"));
    assert!(EMBEDDED_INDEX.contains("  const room = SKY_STOP_LY * LIGHT_YEAR * .4;"));
    // Centred a *third* of the way along the trip rather than half. This is
    // the view the race is watched from: the expedition leaves the Sun and
    // crawls outward over the rest of the game, so what is being tracked
    // spends almost all of its life at the near end of the route, and the
    // far end is a world that is not going anywhere. On the midpoint half
    // the stage went to the empty side of a dot.
    assert!(EMBEDDED_INDEX.contains("const SKY_VOYAGE_ALONG = 1 / 3;"));
    assert!(EMBEDDED_INDEX
        .contains("  const dx = (ex - sx) * SKY_VOYAGE_ALONG, dy = (ey - sy) * SKY_VOYAGE_ALONG;"));
    assert!(EMBEDDED_INDEX
        .contains("  const lean = Math.min(1, room / Math.max(1e-9, Math.hypot(dx, dy)));"));
    assert!(EMBEDDED_INDEX.contains("  return {x:sx + dx * lean, y:sy + dy * lean, reach};"));
    // Two shots, named as the places they are: the solar system, and the
    // voyage. The third was the galaxy and it is gone with the picture it
    // framed — every constant, every trace and the caption that read off
    // them, so nothing is left drawing a hundred thousand light-years that
    // no zoom can now reach.
    assert!(EMBEDDED_INDEX.contains("label:\"Solar System\", mark:\"☉\""));
    assert!(EMBEDDED_INDEX.contains("stops.push({id:\"voyage\", label:\"Voyage\""));
    // The complete old route lives in the control row in the order a
    // journey reads: the local arrivals Earth, Moon, and Mars; the solar
    // system and Voyage shots; then the destination called Exoplanet. The
    // destination is still a world flight, even though it follows the
    // scale shots in the row.
    assert!(EMBEDDED_INDEX.contains("const local = worlds.filter(stop => stop.id !== \"exo\");"));
    assert!(EMBEDDED_INDEX
        .contains("const onward = [...scales, ...worlds.filter(stop => stop.id === \"exo\")];"));
    assert!(EMBEDDED_INDEX.contains(
        "skyNavWorldRow.replaceChildren(...local.map(stop => skyNavButton(\"world\", stop)));"
    ));
    assert!(EMBEDDED_INDEX.contains("skyNavScaleRow.replaceChildren(...onward.map(stop =>"));
    assert!(EMBEDDED_INDEX.contains("skyNavButton(stop.body ? \"world\" : \"scale\", stop)"));
    assert!(EMBEDDED_INDEX.contains("document.querySelectorAll(\"#skynav [data-sky-stop]\")"));
    assert!(EMBEDDED_INDEX.contains("button.setAttribute(\"aria-label\", stop.label);"));
    // A button press flies three times faster between the worlds near home
    // and six times faster to the exoplanet and back. Either end being out
    // there decides it, so the way home is as quick as the way out.
    assert!(EMBEDDED_INDEX.contains("const SKY_TRAVEL_HOP_SPEED = 3;"));
    assert!(EMBEDDED_INDEX.contains("const SKY_TRAVEL_EXO_SPEED = 6;"));
    assert!(EMBEDDED_INDEX.contains("return Math.max(1260, Math.min(5100, S * 720)) / speed;"));
    assert!(EMBEDDED_INDEX
        .contains("duration:skyTravelDuration(path.S, skyTravelSpeed(SKY_PAN, to))}};"));
    assert!(EMBEDDED_INDEX.contains("return outThere(from) || outThere(to) ? SKY_TRAVEL_EXO_SPEED"));
    assert!(!EMBEDDED_INDEX.contains("SKY_TRAVEL_PACE"));
    for gone in [
        "GALAXY_DISC_LY",
        "GALAXY_SUN_RADIUS_LY",
        "GALAXY_ARMS",
        "GALAXY_SPUR",
        "function drawSkyGalaxy",
        "function galaxySpeckle",
        "function drawSkyHere",
        "The Milky Way",
        "The Orion Spur",
        "label:\"Galaxy\"",
    ] {
        assert!(
            !EMBEDDED_INDEX.contains(gone),
            "the galaxy view is dropped, but {gone} is still in the client"
        );
    }
    // These controls stay practical and stable: each button is named only
    // for its destination, with no changing survey name or hover copy.
    assert!(EMBEDDED_INDEX
        .contains("const SKY_STOP_LABELS = {earth:\"Earth\", moon:\"Moon\", mars:\"Mars\", exo:\"Exoplanet\"};"));
    assert!(EMBEDDED_INDEX.contains(
        "                label:SKY_STOP_LABELS[id] || body.name.replace(/^The /, \"\")});"
    ));
    assert!(EMBEDDED_INDEX.contains("button.title = stop.label;"));
    assert!(!EMBEDDED_INDEX.contains("Fly to ${body.name}"));
    // The labels are fixed, so they are all the rebuild key needs.
    assert!(EMBEDDED_INDEX.contains(".map(stop => `${stop.id}/${stop.label}`).join(\",\");"));
    assert!(!EMBEDDED_INDEX.contains("function skySceneCaption"));
    assert!(EMBEDDED_INDEX.contains("function mapControlsBox(viewRect)"));
    // Short of the ceiling on purpose: a jump that lands exactly on the
    // stop leaves the zoom-in button dead in the hand on arrival.
    assert!(EMBEDDED_INDEX.contains("const SKY_STOP_FILL = .8;"));

    // A jump is a path with a shape, not an ease toward a target. Easing a
    // zoom and a pan together across fourteen orders of magnitude spends
    // the whole middle of the trip over empty space with nothing on the
    // stage; Van Wijk and Nuij's path pulls back until both ends are in
    // view, crosses, and comes back down.
    assert!(EMBEDDED_INDEX.contains("function skyTravelPath(from, w0, to, w1)"));
    assert!(EMBEDDED_INDEX.contains("const SKY_TRAVEL_RHO = 1.42;"));
    assert!(
        EMBEDDED_INDEX.contains("cameraZoom = {kind:\"planet\", scale:want, pan:to, lean:null,")
    );
    // `ln(-b + sqrt(b*b + 1))` has to be written as `-asinh(b)`: out here
    // `b` reaches 1e15, `sqrt(b*b + 1)` is exactly `b` in float64, the
    // subtraction cancels to zero and the whole flight comes out NaN.
    assert!(EMBEDDED_INDEX.contains("const r0 = -Math.asinh(b0), r1 = -Math.asinh(b1);"));
    assert!(!EMBEDDED_INDEX.contains("Math.log(-b0 + Math.sqrt"));

    // The ladder is the gearing's own ruler with a grip on it, so it is
    // not geared again — and it does not go through `zoomAt`, which stops
    // a zoom in at the ceiling of the world nearest the *camera*. That is
    // right for one notch and catastrophic for a whole ladder in one move:
    // at the far stop the nearest world is some red dwarf, its ceiling is
    // a hundredth, and dragging the handle to the ground put the camera
    // there and left it. The ladder's own top is the world it leads to.
    assert!(EMBEDDED_INDEX.contains("function skyLadderSubject()"));
    assert!(EMBEDDED_INDEX.contains("function skyLadderPan(scale, subject)"));
    assert!(EMBEDDED_INDEX.contains(
        "                        Math.min(planetMaxScale(SKY_PAN, subject), skyLadderScale(along)));"
    ));
    assert!(!EMBEDDED_INDEX.contains("zoomAt(want / base);"));
    assert!(EMBEDDED_INDEX.contains("Math.log(Math.max(floor, scale) / floor) / ladder"));
    // The road leads somewhere even when the camera is not standing on a
    // stop, and that somewhere is the nearest one — never unconditionally
    // home. `skyNavHere` wants an arrival above .55, which one notch of the
    // ladder falls below, so a subject that fell back to the Earth handed
    // the road home the instant anybody touched the zoom after arriving at
    // the destination: measured on `origin/main`, the exoplanet was in
    // frame at 1 of 11 rungs and ended 115 billion pixels off centre with
    // the caption reading "The Earth and the Moon". It is the same answer
    // as before wherever home really is the nearest place.
    assert!(!EMBEDDED_INDEX.contains("  return stop ? stop.body : SKY_EARTH;"));
    assert!(EMBEDDED_INDEX
        .contains("    if (!best || away < best.away) best = {away, body:candidate.body};"));
    // And the camera may not stand more than a third of a stage from that
    // subject. Keying the pan to the subject's *drawn size* alone left it
    // centred on the far stop for every rung below 2% of the stage, which
    // out here is most of the road: the ladder zoomed into empty sky
    // between here and the destination and never showed the destination.
    assert!(
        EMBEDDED_INDEX.contains("  if (away > 0) ease = Math.max(ease, 1 - span * .35 / away);")
    );
    // And a star is not something anybody turns. `skyFocusBody` takes the
    // largest disc over the stage, and at the destination the star is
    // eleven times its own planet at the *same catalogue point* — so every
    // drag made on the exoplanet grabbed the star instead and turned a
    // ball with no ground on it. Measured on `origin/main`: the grab is
    // `luyten`, 5,959 pixels wide, and the planet's longitude never moves.
    // A star has no `frequency`, so `skyGroundFade` never gives it one.
    assert!(EMBEDDED_INDEX.contains("    if (body.kind === \"star\") continue;"));

    // The zoom buttons repeat while held. On the flat board that is a
    // convenience; out here it is the difference between a control and an
    // ornament.
    assert!(EMBEDDED_INDEX.contains("function bindHeldZoom(id, step)"));
    assert!(EMBEDDED_INDEX.contains(
        "bindHeldZoom(\"zin\", () => { takeCameraControl(true); zoomAt(skyZoomStep(1.35)); });"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "bindHeldZoom(\"zout\", () => { takeCameraControl(true); zoomAt(skyZoomStep(1 / 1.35)); });"
    ));

    // The eased planet zoom's divisor has to sit below every scale that can
    // really be standing there, and `1e-6` did not: the sky past about a
    // hundred AU is a smaller number than that, so out there the ratio
    // stopped tracking the camera and became a constant. Measured on
    // unmodified `main`, seventy wheel notches out from a tile came to rest
    // at 2.2e-155 against a far stop of 3.7e-15 — a hundred and forty
    // orders of magnitude past the end of the sky, still zooming, and it
    // never stops. It is the pinch's `1e-4` again, one guard along.
    assert!(EMBEDDED_INDEX.contains(
        "cam.scale *= Math.exp(Math.log(cameraZoom.scale / Math.max(1e-30, cam.scale)) * ease);"
    ));
    assert!(EMBEDDED_INDEX.contains(
        "const scaleLeft = Math.abs(Math.log(cameraZoom.scale / Math.max(1e-30, cam.scale)));"
    ));
    assert!(!EMBEDDED_INDEX.contains("Math.max(1e-6, cam.scale)"));

    // The practical ruler sits beside the map controls whenever that space
    // fits, and otherwise rises above them without covering a button.
    assert!(EMBEDDED_INDEX.contains("  const nav = skyNavBox(viewRect);"));
    assert!(EMBEDDED_INDEX.contains("const controls = mapControlsBox(viewRect);"));
    assert!(EMBEDDED_INDEX
        .contains("const right = mapScaleRightEdge(viewRect, controls, frame.right - 12);"));
    assert!(
        EMBEDDED_INDEX.contains("const beside = controls && controls.right + 14 + width <= right;")
    );
}

/// The Moon and Mars are tiled to the Earth's scale and seeded with
/// resources each game. A deposit count is a multiple of what the Earth
/// carries on the same amount of land, so the page's tile count has to be the
/// globe's own formula, not a number that merely started out equal, and its
/// figures for the Earth are a census of the generator, strategics included.
#[test]
fn the_moon_and_mars_are_tiled_to_the_earth_and_seeded_each_game() {
    for (world, deposits) in [
        ("moon", "deposits:{stone:1, aluminum:1.7, uranium:.6"),
        (
            "mars",
            "deposits:{stone:1, aluminum:.6, uranium:.25, copper:5, salt:.2, mercury:.2",
        ),
    ] {
        let spec = EMBEDDED_INDEX
            .split_once(&format!("id:\"{world}\""))
            .unwrap_or_else(|| panic!("{world} is absent from the sky catalogue"))
            .1
            .split_once("}},")
            .unwrap_or_else(|| panic!("{world} carries no deposits"))
            .0;
        assert!(
            spec.contains("earthTiles:true"),
            "{world} is not tiled to the Earth"
        );
        assert!(spec.ends_with(deposits), "{world} is seeded differently");
    }

    // One tile is the same piece of ground on all three worlds, and nothing
    // reads a seeded world's catalogue frequency past `skyFrequency`.
    assert!(EMBEDDED_INDEX
        .contains("return earth ? Math.max(2, Math.round(earth * body.size)) : body.frequency;"));
    assert!(EMBEDDED_INDEX.contains("const cells = skyGlobeMesh(frequency);"));
    assert!(!EMBEDDED_INDEX.contains("skyGlobeMesh(body.frequency)"));
    assert!(!EMBEDDED_INDEX.contains("place.frequency"));

    // The size arithmetic: the Earth's tiles times the body's share of its
    // surface, never less than one of anything the catalogue lists.
    assert!(EMBEDDED_INDEX.contains(
        "const ground = earth ? (10 * earth * earth + 2) * body.size * body.size : tiles;"
    ));
    assert_eq!(crate::sphere::Sphere::tiles_for(18), 10 * 18 * 18 + 2);
    assert!(EMBEDDED_INDEX.contains("counts.push([resource, Math.max(1, whole + extra)]);"));
    assert!(EMBEDDED_INDEX.contains(
        "stone:22.33, copper:8.99, salt:2.42, mercury:2.21, aluminum:6.46, uranium:4.41,"
    ));

    // A new game or a new Earth size rebuilds the world rather than reusing
    // the last game's.
    assert!(EMBEDDED_INDEX.contains("const stamp = `${frequency}:${worldSeed}`;"));
    assert!(EMBEDDED_INDEX.contains("if (kept && kept.stamp === stamp) return kept.globe;"));
}

/// Every non-Sun body in the catalogue that has a frequency is a tiled
/// visual surface. Their resource marks use already-known Civ resource IDs,
/// but remain separate from the game rules until an off-world economy is
/// deliberately designed.
#[test]
fn every_tiled_sky_surface_is_zoomable_without_navigation_buttons() {
    let worlds = [
        "mercury", "venus", "moon", "mars", "ceres", "jupiter", "io", "europa", "ganymede",
        "callisto", "saturn", "titan", "uranus", "neptune", "pluto",
    ];
    for world in worlds {
        let spec = EMBEDDED_INDEX
            .split_once(&format!("id:\"{world}\""))
            .unwrap_or_else(|| panic!("{world} is absent from the sky catalogue"))
            .1
            .split_once("},")
            .unwrap_or_else(|| panic!("{world} sky catalogue entry is not closed"))
            .0;
        assert!(
            spec.contains("frequency:"),
            "{world} must have a tiled surface"
        );
    }
    let surface_list = EMBEDDED_INDEX
        .split_once("const SKY_SURFACE_WORLDS = [")
        .expect("the tiled surface world list")
        .1
        .split_once("];\nconst SKY_ZOOMABLE_WORLDS")
        .expect("the tiled surface list terminator")
        .0;
    for world in worlds {
        assert!(
            surface_list.contains(&format!("\"{world}\"")),
            "{world} is not zoomable"
        );
    }
    assert!(EMBEDDED_INDEX
        .contains("const SKY_ZOOMABLE_WORLDS = [...SKY_ARRIVALS, ...SKY_SURFACE_WORLDS];"));
    assert!(EMBEDDED_INDEX.contains("const ids = [...SKY_ZOOMABLE_WORLDS];"));
    assert!(EMBEDDED_INDEX.contains("function skyResourceCells(body, cells)"));
    assert!(EMBEDDED_INDEX.contains("function drawSkyResourceBadge(resource, x, y, size, alpha)"));
    assert!(EMBEDDED_INDEX.contains("drawResourcePictogram(resource, x, y, size * 1.35);"));

    // A world stop is a navigation button. These bodies are deliberately
    // excluded from that list even though their zoom approach is paced.
    let world_stops = EMBEDDED_INDEX
        .split_once("function skyWorldStops()")
        .expect("the sky navigation stop builder")
        .1
        .split_once("function skyScaleStops()")
        .expect("the sky scale stop builder")
        .0;
    assert!(world_stops.contains("for (const id of SKY_ARRIVALS)"));
    assert!(!world_stops.contains("SKY_ZOOMABLE_WORLDS"));
}

#[test]
fn solar_rings_are_planet_only_and_the_sun_uses_a_cached_photosphere() {
    let orbit_list = EMBEDDED_INDEX
        .split_once("const SKY_OFFICIAL_PLANETS = new Set([")
        .expect("the official planet orbit list")
        .1
        .split_once("]);\n")
        .expect("the official planet orbit list terminator")
        .0;
    for planet in [
        "mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune",
    ] {
        assert!(
            orbit_list.contains(&format!("\"{planet}\"")),
            "{planet} needs a solar ring"
        );
    }
    for dwarf in ["ceres", "pluto"] {
        assert!(
            !orbit_list.contains(&format!("\"{dwarf}\"")),
            "{dwarf} is a dwarf planet"
        );
    }
    assert!(EMBEDDED_INDEX.contains("body.parent || SKY_OFFICIAL_PLANETS.has(body.id)"));
    assert!(EMBEDDED_INDEX.contains("let SKY_SUN_TEXTURE = null;"));
    assert!(EMBEDDED_INDEX.contains("function skySunTexture()"));
    assert!(EMBEDDED_INDEX.contains("function drawSkySunBall(place, alpha)"));
    assert!(EMBEDDED_INDEX.contains("if (place.light) return drawSkySunBall(place, alpha);"));
}

/// The world is drawn into a rectangle of the map area rather than into
/// all of it, so a viewer moves the map out from under the panels instead
/// of dragging the world around underneath them. The canvas, the
/// vignettes and the editor's own edges take their box from one set of
/// custom properties, every renderer measures in `MAPW`/`MAPH` rather
/// than in the container, and the automatic fit is the same uncovered
/// rectangle the camera already composes into — one measurement, not two
/// that can disagree.
#[test]
fn the_map_area_is_a_rectangle_the_viewer_can_set() {
    for piece in [
        "--map-area-left: 0px;",
        "--map-area-width: 100%;",
        "function uncoveredMapBox(origin, width, height)",
        "function syncMapViewport()",
        "function refitMapAreaToChrome()",
        "function moveMapAreaEdgeTo(edge, clientX, clientY)",
        "civvis-map-area-v1",
        "id=\"map-area-editor\"",
        "id=\"map-area-apply\"",
        "id=\"map-area-cancel\"",
        "id=\"map-area-reset\"",
        "body.map-area-inset #map",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the map area is missing {piece}"
        );
    }
    for edge in ["top", "bottom", "left", "right"] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("data-map-edge=\"{edge}\"")),
            "the map area must be set by dragging its {edge} edge"
        );
        assert!(
            EMBEDDED_INDEX.contains(&format!("data-shade=\"{edge}\"")),
            "the ground outside the map area's {edge} edge must be dimmed"
        );
    }
    // The zoom dock floats over the world like every other lower
    // instrument, so the uncovered rectangle must not carve a strip out
    // for it. A fitted map on a world with a sky stops just above the
    // Earth/Moon/Mars row instead, and that belongs to the fit alone: a
    // hand-set area is returned before it, and the strip outlasts the bar
    // so a zoom that takes the bar down does not resize the map under it.
    let wanted = EMBEDDED_INDEX
        .split_once("function wantedMapAreaInsets()")
        .expect("the wanted map-area insets")
        .1
        .split_once("\nfunction ")
        .expect("the end of the wanted map-area insets")
        .0;
    let hand_set = wanted
        .find("if (!MAP_AREA.auto) {")
        .expect("the hand-set area branch");
    let fitted = wanted
        .find("bottom:Math.max(height - box.bottom, skyBarClearance())")
        .expect("a fitted map stops above the sky bar");
    assert!(hand_set < fitted, "a hand-set area must ignore the sky bar");
    let clearance = EMBEDDED_INDEX
        .split_once("function skyBarClearance()")
        .expect("the sky bar clearance")
        .1
        .split_once("\nfunction ")
        .expect("the end of the sky bar clearance")
        .0;
    for piece in [
        "if (responsivePanelGeometry.compact || !skyNavAvailable()) return 0;",
        "if (measured) skyBarHeight = measured;",
        "skyBarHeight + hudWidgetGap();",
    ] {
        assert!(
            clearance.contains(piece),
            "the sky bar clearance is missing {piece}"
        );
    }
    let uncovered = EMBEDDED_INDEX
        .split_once("function uncoveredMapBox(origin, width, height)")
        .expect("the uncovered-map measurement")
        .1
        .split_once("\nfunction ")
        .expect("the end of the uncovered-map measurement")
        .0;
    assert!(
        !uncovered.contains("map-controls-dock"),
        "the map fit must ignore the floating map-controls dock"
    );
    // The canvas is placed by those properties rather than stretched to
    // its container. `width: 100%` on #map is exactly what this replaces.
    let map_rule = EMBEDDED_INDEX
        .split_once("  #map {")
        .expect("the map canvas rule")
        .1
        .split_once('}')
        .expect("the end of the map canvas rule")
        .0;
    for property in [
        "left: var(--map-area-left)",
        "top: var(--map-area-top)",
        "width: var(--map-area-width)",
        "height: var(--map-area-height)",
    ] {
        assert!(
            map_rule.contains(property),
            "the map canvas must take its {property} from the map area"
        );
    }
    assert!(
        !map_rule.contains("width: 100%"),
        "a canvas stretched to its container cannot be moved off the panels"
    );
    // Renderers and camera measure the viewport, never the container.
    assert!(EMBEDDED_INDEX.contains("const vx = (sx - MAPW / 2) / cam.scale;"));
    assert!(EMBEDDED_INDEX.contains("cv.width !== backingWidth"));
    // The fit is on out of the box, in the stored default and in the
    // switch that reports it, and moving an edge by hand turns it off.
    assert!(EMBEDDED_INDEX.contains("const MAP_AREA_DEFAULT = {auto:true,"));
    assert!(EMBEDDED_INDEX.contains(r#"<input type="checkbox" id="map-area-auto" checked>"#));
    assert!(EMBEDDED_INDEX.contains("if (!MAP_AREA.auto || mapAreaRefitDepth) return false;"));
    // Every place a panel or an overlay moves refits a fitted area.
    assert_eq!(
        EMBEDDED_INDEX.matches("refitMapAreaToChrome();").count(),
        10,
        "a fitted map area follows the standings, the overlay switches, \
             both HUD layout paths, a HUD section fold, the two the Civ 6 \
             arrangement adds — taking that arrangement up or putting it \
             down, and opening or closing the rankings report behind it — \
             the build tag lifting the minimap it stands under, and a live \
             game opening its standings and victory tracker \
             (`showLiveStandings`): ten call sites; an eleventh means a new \
             one belongs in this count, a ninth means one was dropped"
    );
}

/// Every empire decision the engine offers seat 0 has a screen behind the
/// launch bar, and each screen speaks only the JSON protocol: it labels
/// the legal actions it was given and posts them back unchanged. The
/// action kinds below are the ledger — a screen that stops covering one
/// of them is a decision the player silently loses.
#[test]
fn browser_covers_every_empire_decision() {
    for piece in [
        "id=\"launchbar\"",
        "id=\"empire\"",
        "function drawLaunchBar()",
        "function openEmpire(tab)",
        "function empireBadge(tab)",
        "function empireGovernment()",
        "function empireReligion()",
        "function empireGreatPeople()",
        "function empireGovernors()",
        "function empireCityStates()",
        "function empireTrade()",
        "function empireSpies()",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(piece),
            "the empire panel is missing {piece}"
        );
    }
    for action in [
        "government",
        "slot_policy",
        "unslot_policy",
        "choose_pantheon",
        "found_religion",
        "evangelize_belief",
        "recruit_great_person",
        "patronize_great_person",
        "appoint_governor",
        "assign_governor",
        "reassign_governor",
        "promote_governor",
        "send_envoy",
        "levy_military",
        "trade_route",
        "found_corporation",
        "assign_spy",
        "spy_mission",
        "promote_spy",
    ] {
        assert!(
            EMBEDDED_INDEX.contains(&format!("legalFor(\"{action}\")")),
            "no empire screen offers the {action} action to the player"
        );
    }
    // Actions are posted back exactly as the engine handed them over. A
    // screen that rebuilt one by hand would be inventing protocol.
    assert!(EMBEDDED_INDEX
        .contains("onclick='sendFromEmpire(${JSON.stringify(action)})'>${label}</button>"));
}

/// civvis.ai's majors play the deployment genome on the authoritative board
/// plus the site's experiment list, by construction rather than by comment.
/// The comment on `ai_fleet` said "the deployment genome" for weeks while the
/// code seated the stock agent; this pins the seat to
/// `enable_site_deployment` by its whole decision stream, so neither half
/// can move without the other. `ai/advanced/site_deployment` pins that
/// constructor to `enable_native_deployment` plus the list.
#[test]
fn the_strategy_panel_names_the_agent_the_site_seats() {
    // The panel's Agent row names the Civ AI Agent in the seat and tells a
    // viewer it is a rule-based CIVVIS agent with no model playing. Both
    // halves are facts about this tree, so they are held here rather than
    // left as copy: every watched major is a roster row, and a roster row
    // can only be built on one of the rule-based chassis.
    let mut params = current();
    params.spectate = true;
    let session = Session::new(params);
    for (seat, player) in session.game.players.iter().enumerate() {
        if !player.is_minor && !player.is_barbarian {
            let name = session.seated_strategy_name(seat).expect("a seated agent");
            let row = crate::strategies::find(name).expect("a roster row");
            assert!(matches!(
                row.chassis,
                crate::strategies::Chassis::Deployment
                    | crate::strategies::Chassis::Stock
                    | crate::strategies::Chassis::Legacy
                    | crate::strategies::Chassis::Basic
            ));
        }
    }
    let embedded = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    assert!(
        !embedded.join(crate::elo::VALUENET_FILE).exists(),
        "a shipped value net makes the panel's \"no neural network\" untrue"
    );
    assert!(EMBEDDED_INDEX.contains("It uses no language model and no neural network"));
    assert!(EMBEDDED_INDEX.contains("row(\"Agent\", siteAgentName(p), SITE_AGENT_STORY)"));
    assert!(EMBEDDED_INDEX.contains(": \"CIVVIS Advanced AI\";"));
}

#[test]
fn every_site_major_plays_the_site_deployment() {
    use crate::ai::{run_game, AdvancedAi, Ai, BasicAi};
    let game = Game::new_with(crate::game::GameOptions::new(3, 32, 20, 90_912, 25, 1));
    let mut site = Session::ai_fleet(&game);
    for (player, ai) in game.players.iter().zip(&site) {
        if !player.is_minor && !player.is_barbarian {
            assert!(
                !ai.uses_player_observation(),
                "a site major plans on the authoritative board"
            );
        }
    }
    let mut reference: Vec<Box<dyn Ai + Send>> = game
        .players
        .iter()
        .map(|player| -> Box<dyn Ai + Send> {
            if player.is_minor || player.is_barbarian {
                Box::new(BasicAi::new())
            } else {
                let mut ai = AdvancedAi::new();
                ai.enable_site_deployment();
                Box::new(ai)
            }
        })
        .collect();
    let (mut seated, mut expected) = (game.clone(), game);
    run_game(&mut seated, &mut site);
    run_game(&mut expected, &mut reference);
    assert_eq!(
        serde_json::to_string(&seated.log).unwrap(),
        serde_json::to_string(&expected.log).unwrap(),
        "every site major must play AdvancedAi::new() + enable_site_deployment()"
    );
}

/// `/policy-effects` answers for the empire the page describes and prices
/// each slotted card by the engine's counterfactual: Urban Planning in a
/// one-city empire is +1 Production, and the deck of one is worth that card.
#[test]
fn the_policy_ledger_prices_the_seats_slotted_cards() {
    let mut params = current();
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let mut session = Session::new(params);
    let settler = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .map(|unit| unit.pos)
        .expect("seat 0 opens with a settler");
    session.game.found_city_for(0, settler, None);
    session.game.players[0].government = Some("chiefdom".to_string());
    session.game.players[0].policies.clear();
    session.game.players[0]
        .policies
        .insert(crate::name::Name::new("urban_planning"));

    let answer = crate::routes::policy_effects(&session);
    assert_eq!(answer["player"], json!(0));
    assert_eq!(answer["anarchy"], json!(false));
    let cards = answer["cards"].as_array().expect("cards");
    assert_eq!(cards.len(), 1, "{answer}");
    assert_eq!(cards[0]["policy"], json!("urban_planning"));
    assert_eq!(cards[0]["worth"], json!({"production": 1.0}), "{answer}");
    assert_eq!(answer["net"], cards[0]["worth"]);
}

/// A purchase used to be offered with no price on it: the page listed what
/// the treasury could buy and could not say what any of it cost. Every
/// offered unit and building purchase now carries the price `apply` would
/// charge, and the action posted back with it reads as the same action.
#[test]
fn an_offered_purchase_carries_its_price() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let mut session = Session::new(params);
    let settler = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .map(|unit| unit.pos)
        .expect("seat 0 opens with a settler");
    session.game.found_city_for(0, settler, None);
    session.game.players[0].gold = 5_000.0;

    let state = session.state();
    let offered = state["legal_actions"].as_array().expect("legal actions");
    let legal = session.game.legal_actions(0);
    assert_eq!(offered.len(), legal.len());
    let mut priced = 0;
    for (row, action) in offered.iter().zip(&legal) {
        // The price rides beside the action without changing what it is.
        let read: Action = serde_json::from_value(row.clone()).expect("an offered action");
        assert_eq!(&read, action, "{row}");
        if matches!(action, Action::Buy { .. } | Action::BuyBuilding { .. }) {
            let cost = row["cost"].as_f64().expect("a purchase names its price");
            assert_eq!(Some(cost), session.game.purchase_quote(0, action), "{row}");
            assert!(cost > 0.0, "{row}");
            priced += 1;
        } else if !matches!(action, Action::BuyDistrict { .. } | Action::BuyPlot { .. }) {
            assert!(row.get("cost").is_none(), "{row}");
        }
    }
    assert!(
        priced > 0,
        "a city with a full treasury is offered something to buy"
    );
}

#[test]
fn a_purchase_row_prints_the_price_it_was_quoted() {
    // The Buy pages of the production panel said "Buy" and nothing else. Each
    // row now prints the engine's quote, cheapest first, and a server that
    // predates the quote still gets a row that says what it is for.
    assert!(EMBEDDED_APP_JS.contains("const price = offers[0].cost;"));
    assert!(EMBEDDED_APP_JS.contains("cost: price === undefined ? `<b>Buy</b>`"));
    assert!(EMBEDDED_APP_JS
        .contains(": `<b>${Math.round(price)}</b><small>${titleCase(cityBuildTab)}</small>`,"));
    assert!(EMBEDDED_APP_JS
        .contains("group.sort((a, b) => ranked(a) === ranked(b) ? 0 : ranked(a) - ranked(b));"));
    assert!(EMBEDDED_APP_JS.contains(
        "`${purchasing ? \"Purchase\" : current ? \"Change production\" : \"Choose production\"}</div>` +"
    ));
}

#[test]
fn a_building_is_listed_under_the_district_it_stands_in() {
    // Civilization VI's production list puts the Library under Campus. Ours
    // was one run of buildings in price order, so a player who knew where to
    // look found nothing where they looked.
    assert!(EMBEDDED_APP_JS
        .contains("? RULES.buildings?.[entry.item.building]?.district || \"city_center\" : \"\";"));
    assert!(EMBEDDED_APP_JS.contains(
        "const rank = entry => home(entry) === \"city_center\" ? -1 : cheapest.get(home(entry));"
    ));
    assert!(EMBEDDED_APP_JS
        .contains("? `<div class=\"build-sub\">${escapeAttr(titleCase(district))}</div>` : \"\";"));
    assert_eq!(
        EMBEDDED_APP_JS
            .matches("return lead + cityBuildRow({")
            .count(),
        2
    );
    assert!(EMBEDDED_INDEX.contains("  .build-sub {\n"));
}

/// Civilization VI's city panel lets a player favour or disfavour a yield and
/// the city's governor reassigns its citizens. Citizen assignment was "the one
/// city-level decision no player, human or AI, can currently express"; agents
/// got `city_directives`, and the person in the seat got nothing.
#[test]
fn a_played_seat_sets_its_citys_yield_focus() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let mut session = Session::new(params);
    let settler = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .map(|unit| unit.pos)
        .expect("seat 0 opens with a settler");
    session.game.found_city_for(0, settler, None);
    let city = session
        .game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .map(|city| city.id)
        .expect("the city just founded");
    let citizens = |state: &Value| {
        state["cities"]
            .as_array()
            .expect("cities")
            .iter()
            .find(|seen| seen["id"] == json!(city))
            .expect("the seat's own city")["citizens"]
            .clone()
    };

    // Nothing asked is no opinion, and the page is told so.
    let before = citizens(&session.state());
    assert_eq!(before["emphasis"]["food"].as_f64(), Some(0.0));

    let ask = |session: &mut Session, name: &str, stance: i64| {
        crate::routes::city_focus(
            session,
            &json!({"city": city, "yield": name, "stance": stance}),
        )
    };
    // Favoured: the governor's appetite for it rises, and the answer is the
    // state the write produced.
    let favoured = ask(&mut session, "food", 1);
    assert!(favoured["error"].is_null(), "{}", favoured["error"]);
    assert!(session.game.players[0].citizen_focus[&city].food > 0.0);
    // An agent that takes the seat rebuilds every directive. The seat's own
    // focus is not one of them, so auto-play does not erase it.
    session.game.players[0].city_directives.clear();
    session.game.board_written();
    assert!(citizens(&session.state())["emphasis"]["food"].as_f64() > Some(0.0));
    let after = citizens(&favoured);
    assert!(after["emphasis"]["food"].as_f64() > Some(0.0));
    assert!(after["weights"]["food"].as_f64() > before["weights"]["food"].as_f64());
    // One yield at a time: the others keep whatever they had.
    assert_eq!(after["emphasis"]["production"].as_f64(), Some(0.0));

    // Disfavoured, then no opinion again.
    let disfavoured = ask(&mut session, "food", -1);
    assert!(citizens(&disfavoured)["emphasis"]["food"].as_f64() < Some(0.0));
    let cleared = ask(&mut session, "food", 0);
    assert_eq!(citizens(&cleared)["emphasis"]["food"].as_f64(), Some(0.0));
    assert_eq!(
        citizens(&cleared)["weights"]["food"].as_f64(),
        before["weights"]["food"].as_f64()
    );

    // Not a city of the seat's, and not a yield.
    let stranger = crate::routes::city_focus(
        &mut session,
        &json!({"city": 4_000_000, "yield": "food", "stance": 1}),
    );
    assert!(stranger["error"].is_string());
    assert!(ask(&mut session, "happiness", 1)["error"].is_string());

    // Both front ends answer it, and the browser build routes it to the engine.
    assert!(include_str!("../wasm.rs").contains("(\"POST\", \"/city-focus\")"));
    assert!(include_str!("../server.rs").contains("(\"POST\", \"/city-focus\")"));
    assert!(include_str!("../../beta/shim.js").contains("\"/city-focus\""));
}

/// Civilization VI lets a city be told what to build after what it is
/// building. The engine holds one item per city, so the rest of the list is a
/// standing order the page keeps and re-issues, the way a travel order is.
#[test]
fn a_city_keeps_a_queue_the_page_reissues() {
    // A row is an order, or with the queue on or Shift held, an order for
    // later; a district chosen for the queue keeps the tile it was given.
    assert!(EMBEDDED_APP_JS.contains(
        "if (cityQueueMode || (event && event.shiftKey)) queueCityItem(action.city, action);"
    ));
    assert!(EMBEDDED_APP_JS.contains("if (sitePick && queueing) sitePick.queue = true;"));
    assert!(EMBEDDED_APP_JS.contains(": `orderFromCity(event,${JSON.stringify(entry.sites[0])})`,"));
    // An idle city starts on it at once; anything else waits its turn.
    assert!(EMBEDDED_APP_JS.contains("if (!(city.queue && city.queue.length)) await send(action);"));
    // The turn opens: saved lists come back on the first one, and every idle
    // city takes the next thing the engine still offers.
    assert!(EMBEDDED_APP_JS.contains(
        "  if (first) restoreCityQueues();\n  resumeAllTravel();\n  resumeCityQueues();\n"
    ));
    let resume = EMBEDDED_APP_JS
        .split_once("async function resumeCityQueues() {")
        .expect("the queue's turn")
        .1
        .split_once("\n}\n")
        .expect("end of the queue's turn")
        .0;
    assert!(resume.contains("if (city.queue && city.queue.length) continue;"));
    assert!(resume.contains("action.type === \"produce\""));
    assert!(resume.contains("if (!order) continue;"));
    // A new world never inherits another's list.
    assert!(EMBEDDED_APP_JS.contains("unitOrders.clear(); cityQueues.clear();"));
    assert!(EMBEDDED_APP_JS.contains("held.seed !== state.seed"));

    // The yields on the city panel are their own focus, when the server says
    // what the focus is.
    assert!(EMBEDDED_APP_JS.contains("const emphasis = city.citizens && city.citizens.emphasis;"));
    assert!(EMBEDDED_APP_JS.contains("onclick='cycleCityFocus(${city.id},\"${kind}\")'>"));
    assert!(EMBEDDED_APP_JS.contains("body: JSON.stringify({city: cityId, yield: kind, stance})"));
    // A lean is called a focus only at the size a player's press makes it:
    // an agent that held the seat leaves small tilts of its own behind.
    assert!(EMBEDDED_APP_JS
        .contains("return lean >= 1 ? \"favoured\" : lean <= -.5 ? \"disfavoured\" : \"\";"));
    // Every press says what it did, including when nobody could be moved.
    assert!(EMBEDDED_APP_JS.contains(
        "if (!moved) return `${said}: no citizen has a better tile to work. It will tell as the city grows.`;"
    ));
    assert!(EMBEDDED_APP_JS
        .contains("cityFocusNote.city === city.id && cityFocusNote.turn === state.turn"));
    // A favoured yield outranks every appetite the governor reaches by itself.
    let routes = include_str!("../routes.rs");
    assert!(routes.contains("const FOCUS_FAVOURED: f64 = 4.0;"));
    assert!(routes.contains("const FOCUS_DISFAVOURED: f64 = -1.0;"));
}

/// Civilization VI's Manage Citizens: a player presses a tile and a citizen
/// works it until told otherwise. Placing a citizen was the last thing a
/// person could do in a city there and not here.
#[test]
fn a_played_seat_places_a_citizen_by_hand() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let mut session = Session::new(params);
    let settler = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .map(|unit| unit.pos)
        .expect("seat 0 opens with a settler");
    session.game.found_city_for(0, settler, None);
    let (city, center) = session
        .game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .map(|city| (city.id, city.pos))
        .expect("the city just founded");
    session.game.cities.get_mut(&city).unwrap().pop = 2;
    session.game.board_written();
    let citizens = |state: &Value| {
        state["cities"]
            .as_array()
            .expect("cities")
            .iter()
            .find(|seen| seen["id"] == json!(city))
            .expect("the seat's own city")["citizens"]
            .clone()
    };
    let before = citizens(&session.state());
    assert_eq!(before["locked"], json!([]));
    let worked = before["worked_tiles"]
        .as_array()
        .expect("worked tiles")
        .clone();
    assert_eq!(worked.len(), 2);

    // Three tiles the city owns and the governor left unworked.
    let spare: Vec<(i32, i32)> = session.game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != center && !worked.contains(&json!([pos.0, pos.1])))
        .filter(|pos| {
            session
                .game
                .map
                .get(*pos)
                .is_some_and(|tile| tile.district.is_none() && tile.wonder.is_none())
        })
        .take(3)
        .collect();
    assert_eq!(spare.len(), 3, "a new city owns more land than it works");
    let ask = |session: &mut Session, pos: (i32, i32), lock: bool| {
        crate::routes::city_citizen(
            session,
            &json!({"city": city, "pos": [pos.0, pos.1], "lock": lock}),
        )
    };

    // Placed: the citizen works that tile, and the page is told it was placed.
    let placed = ask(&mut session, spare[0], true);
    assert!(placed["error"].is_null(), "{}", placed["error"]);
    let after = citizens(&placed);
    assert_eq!(after["locked"], json!([[spare[0].0, spare[0].1]]));
    let now_worked = after["worked_tiles"].as_array().expect("worked tiles");
    assert!(now_worked.contains(&json!([spare[0].0, spare[0].1])));
    assert_eq!(
        now_worked.len(),
        2,
        "placing moves a citizen, it does not add one"
    );

    // Two citizens, so a second may be placed and a third may not.
    assert!(ask(&mut session, spare[1], true)["error"].is_null());
    assert!(ask(&mut session, spare[2], true)["error"].is_string());
    // Nor on the city's own tile, nor on land that is not the city's.
    assert!(ask(&mut session, center, true)["error"].is_string());
    assert!(ask(&mut session, (4_000, 4_000), true)["error"].is_string());

    // Released, the governor has the citizens back, to the tile.
    ask(&mut session, spare[0], false);
    let released = ask(&mut session, spare[1], false);
    assert_eq!(citizens(&released)["locked"], json!([]));
    assert_eq!(citizens(&released)["worked_tiles"], before["worked_tiles"]);
    assert!(session.game.players[0].citizen_locks.is_empty());

    // Both front ends answer it, and the browser build routes it to the engine.
    assert!(include_str!("../wasm.rs").contains("(\"POST\", \"/city-citizen\")"));
    assert!(include_str!("../server.rs").contains("(\"POST\", \"/city-citizen\")"));
    assert!(include_str!("../../beta/shim.js").contains("\"/city-citizen\""));

    // The page: a mode on the map that stays up, marks who works what, and
    // only appears for a server that says which citizens are placed.
    assert!(EMBEDDED_APP_JS
        .contains("if (sitePick.citizens) { toggleCitizenLock(sitePick.cityId, pos); return; }"));
    assert!(EMBEDDED_APP_JS.contains("(city.citizens && Array.isArray(city.citizens.locked)"));
    assert!(EMBEDDED_APP_JS
        .contains(": {city: cityId, pos: [pos[0], pos[1]], lock: !held.has(key(pos))};"));
    assert_eq!(
        EMBEDDED_APP_JS
            .matches("    markCitizenPick(site, ")
            .count(),
        2
    );
}

/// Civilization VI lets a player seat a specialist in a district. The route
/// that places a citizen on a tile seats one in a district's slots too, by a
/// count, and the page shows each district as seated of slots.
#[test]
fn a_played_seat_seats_a_specialist_by_hand() {
    let mut params = current();
    params.spectate = false;
    params.num_players = 2;
    params.num_city_states = 0;
    params.width = 24;
    params.height = 16;
    params.seed = 20_261_014;
    let mut session = Session::new(params);
    let settler = session
        .game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .map(|unit| unit.pos)
        .expect("seat 0 opens with a settler");
    session.game.found_city_for(0, settler, None);
    let (city, center) = session
        .game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .map(|city| (city.id, city.pos))
        .expect("the city just founded");
    // A campus with a library on land the city owns, and two citizens.
    let site = session.game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != center)
        .expect("land beside the city");
    session.game.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    {
        let held = session.game.cities.get_mut(&city).unwrap();
        held.pop = 2;
        held.districts.insert(crate::name!("campus"), site);
        held.buildings.push(crate::name!("library"));
    }
    session.game.board_written();
    let citizens = |state: &Value| {
        state["cities"]
            .as_array()
            .expect("cities")
            .iter()
            .find(|seen| seen["id"] == json!(city))
            .expect("the seat's own city")["citizens"]
            .clone()
    };
    let before = citizens(&session.state());
    let slots = before["specialist_slots"]
        .as_array()
        .expect("slots")
        .clone();
    assert_eq!(slots.len(), 1, "{before}");
    assert_eq!(slots[0]["family"], json!("campus"));
    assert_eq!(slots[0]["pos"], json!([site.0, site.1]));
    assert_eq!(slots[0]["placed"], json!(0));
    let offered = slots[0]["slots"].as_u64().expect("a slot count");
    assert!(offered >= 1);
    assert_eq!(before["specialists"], json!([]));

    let ask = |session: &mut Session, family: &str, count: u64| {
        crate::routes::city_citizen(
            session,
            &json!({"city": city, "specialist": family, "count": count}),
        )
    };
    // Seated: one citizen leaves the land for the campus and is held there.
    let seated = ask(&mut session, "campus", 1);
    assert!(seated["error"].is_null(), "{}", seated["error"]);
    let after = citizens(&seated);
    assert_eq!(after["specialists"], json!(["campus"]));
    assert_eq!(after["specialist_slots"][0]["placed"], json!(1));
    assert_eq!(after["worked_tiles"].as_array().map(Vec::len), Some(1));

    // More than the district has, a district the city lacks, and more
    // citizens than the city has are each refused.
    assert!(ask(&mut session, "campus", offered + 1)["error"].is_string());
    assert!(ask(&mut session, "holy_site", 1)["error"].is_string());
    let land = session.game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != center && *pos != site)
        .take(2)
        .collect::<Vec<_>>();
    let place = |session: &mut Session, pos: (i32, i32)| {
        crate::routes::city_citizen(session, &json!({"city": city, "pos": [pos.0, pos.1]}))
    };
    assert!(place(&mut session, land[0])["error"].is_null());
    assert!(place(&mut session, land[1])["error"].is_string());

    // Released, the governor has the citizen back.
    let released = ask(&mut session, "campus", 0);
    assert_eq!(
        citizens(&released)["specialist_slots"][0]["placed"],
        json!(0)
    );
    assert!(session.game.players[0].specialist_locks.is_empty());

    // The page seats by the district's own count and shows seated of slots.
    assert!(EMBEDDED_APP_JS.contains(
        "? {city: cityId, specialist: site.specialist, count: site.held >= site.slots ? 0 : site.held + 1}"
    ));
    assert!(
        EMBEDDED_APP_JS.contains("cx.fillText(`${slot.seated}/${slot.slots}`, x, y + size * .03);")
    );
}

/// Two live games were ended by "New game from the CIVVIS page" (2026-10-15
/// 02:19:20Z, 02:35:32Z) with nothing in `server.log` to say who asked. A POST
/// to a live control now leaves one line naming the sender; nothing else does.
#[test]
fn a_post_to_a_live_control_names_its_sender() {
    let mut sender = RequestSender::default();
    for header in [
        "User-Agent: Mozilla/5.0 (Macintosh) Chrome/131\r\n",
        "Referer: http://127.0.0.1:8610/\r\n",
        "Origin: http://127.0.0.1:8610\r\n",
        "Content-Length: 16\r\n",
    ] {
        sender.read_header(header, &header.to_ascii_lowercase());
    }
    sender.peer = Some("127.0.0.1:53211".to_string());
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_792_030_760);
    let line = control_request_line(
        "POST",
        "/live-new-game",
        &sender,
        &serde_json::json!({"confirm": true}),
        at,
    )
    .expect("a POST to New game is recorded");
    assert_eq!(
        line,
        "[live control] 2026-10-15T02:19:20Z POST /live-new-game from 127.0.0.1:53211 \
         user-agent=\"Mozilla/5.0 (Macintosh) Chrome/131\" referer=\"http://127.0.0.1:8610/\" \
         origin=\"http://127.0.0.1:8610\" body={\"confirm\":true}"
    );
    for path in ["/live-pause", "/pace"] {
        assert!(
            control_request_line("POST", path, &sender, &serde_json::Value::Null, at).is_some()
        );
    }
    // A read of the same route, or a POST elsewhere, is not a control.
    assert!(
        control_request_line("GET", "/live-pause", &sender, &serde_json::Value::Null, at).is_none()
    );
    assert!(
        control_request_line("POST", "/civ6/start", &sender, &serde_json::Value::Null, at)
            .is_none()
    );
    // A sender without headers reads as dashes, not as an empty field.
    let bare = control_request_line(
        "POST",
        "/pace",
        &RequestSender::default(),
        &serde_json::Value::Null,
        at,
    )
    .unwrap();
    assert!(
        bare.contains("from - user-agent=\"-\" referer=\"-\" origin=\"-\" body=null"),
        "{bare}"
    );
}

#[test]
fn clicking_your_city_opens_it_and_a_garrison_does_not_get_in_the_way() {
    // The city screen is the heart of a 4X and nothing on the map led to it:
    // the click only updated the sidebar, which is hidden during play.
    let click = EMBEDDED_APP_JS
        .split_once("const ours = city && city.owner === 0 ? city : null;")
        .and_then(|(_, rest)| rest.split_once("readUnitIntel(pos, \"move\");"))
        .expect("the map click keeps its city branch")
        .0;
    assert_eq!(click.matches("openCityScreen(ours.id);").count(), 2);
    // Units first, then the city, and a tile with no city still wraps round.
    assert!(click.contains("held === here.length - 1"));
    assert!(click.contains("sel = here[(held + 1) % here.length];"));
    // The plate is drawn above the tile, so a click on it has to be caught
    // before the click is read as a tile, and only one frame's boxes count.
    let plate = EMBEDDED_APP_JS
        .find("const plate = cityPlateAt(sx, sy);")
        .expect("the map click looks for a plate");
    let tile = EMBEDDED_APP_JS
        .find("const pos = pixelToHex(sx, sy);\n  if (!pos || !state) return;\n  const k = key(pos);\n  if (sitePick)")
        .expect("the map click reads its tile");
    assert!(plate < tile);
    assert!(EMBEDDED_APP_JS.contains("function drawPlanetMap() {\n  cityPlateBoxes = [];"));
}

#[test]
fn css_font_shorthands_name_a_family() {
    // `font: 800 12px/1 inherit` is invalid CSS, so the whole declaration is
    // dropped: the label under the research turn count kept the 15px serif at
    // line-height 1 and overprinted the number.
    let invalid = super::EMBEDDED_INDEX_HTML
        .split("font:")
        .skip(1)
        .map(|rest| rest.split(';').next().unwrap_or("").trim())
        .filter(|value| *value != "inherit" && value.ends_with(" inherit"))
        .count();
    assert_eq!(invalid, 0);
}

#[test]
fn a_rival_in_diplomacy_wears_the_crest_it_had_on_create_game() {
    // One crest for a civilization wherever it appears, and a city-state has
    // none: the crests are the fifty leaders of Create Game.
    assert!(EMBEDDED_APP_JS
        .contains("${player.is_minor ? \"\" : fdCrest(player.civ, \"fd-crest-small\")}"));
    assert!(EMBEDDED_INDEX.contains(".fd-crest-small {"));
}

/// Civilization VI keeps the leaders a player has met along the top of the
/// map (`DiplomacyRibbon.xml`). The played frame had hooks to the diplomacy
/// screen and nobody's face on the map: who was out there, and how they
/// stood, was a screen away.
#[test]
fn the_leaders_a_player_has_met_ride_the_top_of_the_map() {
    assert!(EMBEDDED_INDEX
        .contains("<div id=\"leaderribbon\" aria-label=\"Leaders you have met\" hidden></div>"));
    // It belongs to the played frame: a watched world never shows it. The
    // watcher's own ribbon of #2382 stays gone, name and all
    // (`a_watched_simulation_keeps_the_laboratory`).
    assert!(EMBEDDED_INDEX
        .contains("  #leaderribbon { display: none; }\n  body.civ6-frame #leaderribbon {"));
    let ribbon = EMBEDDED_APP_JS
        .split_once("function leaderRibbonMarkup() {")
        .expect("the ribbon")
        .1
        .split_once("\n}\n")
        .expect("end of the ribbon")
        .0;
    assert!(ribbon.contains("if (state && playingSolo()) {"));
    // Only leaders who are alive and met, and never a ribbon of one.
    assert!(ribbon.contains("(player.id === 0 || player.met)"));
    assert!(ribbon.contains("if (leaders.length > 1)"));
    // Each wears the colours their borders do, and opens diplomacy on them.
    assert!(ribbon.contains("--civ:${pcol(player.id)};--civ-trim:${pcol2(player.id)}"));
    assert!(ribbon.contains("onclick=\"openDiplomacyWith(${player.id})\""));
    assert!(EMBEDDED_APP_JS.contains("if (html === leaderRibbonHtml) return;"));
    // It is drawn with every frame, so it may fail only as a ribbon: a leader
    // it cannot describe costs the ribbon and never the frame. An alliance is
    // a record, not a name, and printing it as one stopped the page drawing
    // the turn an alliance was signed.
    assert!(EMBEDDED_APP_JS.contains("try { html = leaderRibbonMarkup(); }"));
    // A leader is a drawn bust in the civilization's colours with its
    // monogram as the name tag. The drawing is the page's own.
    assert!(ribbon
        .contains("`<svg class=\"ribbon-bust\" viewBox=\"0 0 36 36\" aria-hidden=\"true\">` +"));
    assert!(EMBEDDED_INDEX.contains("fill: var(--civ-trim); clip-path: circle(50%);"));
    assert!(EMBEDDED_APP_JS
        .contains("const kind = held && typeof held === \"object\" ? held.kind : held;"));
    assert_eq!(EMBEDDED_APP_JS.matches("allianceWord(player)").count(), 3);
    assert!(!EMBEDDED_APP_JS.contains("titleCase(player.alliance"));
    assert!(EMBEDDED_APP_JS.contains("`data-seat=\"${player.id}\">` +"));
    assert_eq!(
        EMBEDDED_APP_JS.matches("  drawLeaderRibbon();\n").count(),
        2
    );
}

#[test]
fn continue_goes_back_to_the_game_on_the_table() {
    // From a game, the main menu's Continue used to load a save, which at best
    // lost a turn's moves and at worst was a different game.
    let refresh = EMBEDDED_APP_FRONTDOOR_JS
        .split_once("async function fdRefreshContinue() {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("fdRefreshContinue is a top-level function")
        .0;
    let on_the_table = refresh.find("if (state && !SPEC) {").unwrap();
    let saves = refresh.find("\"/saves\"").unwrap();
    assert!(on_the_table < saves);
    assert!(refresh.contains("delete button.dataset.save;"));
    // The engine's identifiers stay out of what a player reads. They live in
    // the note, whose file the ruleset fingerprint covers, so the screen strips
    // them rather than the data.
    assert!(include_str!("../../data/civs.json").contains("(TRAIT_FREE_TRADING_POSTS"));
    assert!(
        EMBEDDED_APP_FRONTDOOR_JS.contains(".replace(/\\s*\\((?=[^)]*_)[A-Z0-9_ +]+\\)/g, \"\")")
    );
}

#[test]
fn a_boost_is_announced_once_and_not_on_a_loaded_game() {
    let boosts = EMBEDDED_APP_MOMENTS_JS
        .split_once("function boostMoments() {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .expect("boostMoments is a top-level function")
        .0;
    // The first look at a world takes attendance, or every load would replay
    // every boost the save holds.
    assert!(boosts.contains("if (!before) return [];"));
    assert!(boosts.contains("filter(id => !before.has(id))"));
    assert!(EMBEDDED_APP_MOMENTS_JS.contains("...boostMoments()]"));
}

#[test]
fn no_two_page_scripts_declare_the_same_function() {
    // The page's scripts share one global scope, and a later `function` silently
    // replaces an earlier one. The sound module's `tone` replaced the renderer's
    // colour helper of the same name: tiles painted the wrong colour, and once
    // audio was running the draw threw part-way through every frame. Nothing
    // failed, because audio stays suspended until a real click.
    let scripts = [
        ("app_palette.js", super::EMBEDDED_APP_PALETTE_JS),
        ("app_arena.js", super::EMBEDDED_APP_ARENA_JS),
        ("app_launches.js", super::EMBEDDED_APP_LAUNCHES_JS),
        ("app_clock.js", super::EMBEDDED_APP_CLOCK_JS),
        ("app_standings.js", super::EMBEDDED_APP_STANDINGS_JS),
        ("app_camera.js", super::EMBEDDED_APP_CAMERA_JS),
        ("app_solid.js", super::EMBEDDED_APP_SOLID_JS),
        ("app_mobius.js", super::EMBEDDED_APP_MOBIUS_JS),
        ("app.js", EMBEDDED_APP_JS),
        ("app_setup.js", EMBEDDED_APP_SETUP_JS),
        ("app_moments.js", EMBEDDED_APP_MOMENTS_JS),
        ("app_frontdoor.js", EMBEDDED_APP_FRONTDOOR_JS),
        ("app_debugger.js", super::EMBEDDED_APP_DEBUGGER_JS),
    ];
    let mut seen = std::collections::HashMap::new();
    let mut declared = 0;
    for (file, source) in scripts {
        for line in source.lines() {
            let Some(rest) = line
                .strip_prefix("function ")
                .or_else(|| line.strip_prefix("async function "))
            else {
                continue;
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                .collect();
            declared += 1;
            if let Some(first) = seen.insert(name.clone(), file) {
                panic!("{name} is declared in both {first} and {file}");
            }
        }
    }
    assert!(declared > 1000, "the scan found only {declared} functions");
}

/// Operator 2026-11-23: "we should have a fog honest ai play setting in the
/// turn box set to true or false. and it should pretty much always be set to
/// true." Every world a session is dealt opens with its Civ AIs planning on
/// what their civilizations can see. The engine's route turns that over for
/// the world on screen, and a copy of the world (each half of a split is one)
/// keeps what it was set to. The turn box offered it as a row until
/// 2026-11-26 (operator: "remove fog honest ai from turn box (this should
/// alawys be true)"): the page has no way to turn it off since, so every
/// world on the site plays fog-honest.
#[test]
fn a_table_plays_fog_honest_until_the_route_says_otherwise() {
    let mut session = Session::new(current());
    let majors = session
        .game
        .players
        .iter()
        .filter(|player| !player.is_minor && !player.is_barbarian)
        .count();
    assert!(session.fog_honest(), "a new world opens fog-honest");
    assert_eq!(
        session.fog_honest_seats(),
        majors,
        "every major's Civ AI plans on what its civilization can see, and no scripted seat claims to"
    );
    let state = session.state();
    assert_eq!(state["fog_honest"], json!(true));
    assert_eq!(state["fog_honest_seats"], json!(majors));

    // A Civ AI seated by name is seated under the table's setting.
    session.seat_rivals("siege").unwrap();
    session.seat_strategy_at(0, "holy").unwrap();
    assert_eq!(session.fog_honest_seats(), majors);

    // The route turns it off (the tools that compare the two use it)...
    let off = crate::routes::fog_honest(&mut session, &json!({"on": false}));
    assert_eq!(off["fog_honest"], json!(false));
    assert_eq!(off["fog_honest_seats"], json!(0));
    // ...anything but a yes or a no changes nothing...
    let _ = crate::routes::fog_honest(&mut session, &json!({"on": "yes"}));
    assert!(!session.fog_honest());
    // ...and a copy of the world keeps the setting it was made with.
    let half = session.fork();
    assert!(!half.fog_honest());
    assert_eq!(half.fog_honest_seats(), 0);
    session.set_fog_honest(true);
    assert_eq!(session.fork().fog_honest_seats(), majors);

    // Going back along the timeline rebuilds the session from the world
    // kept with the turn: the table's setting is kept with it, and the
    // agents put back with the turn take it.
    let mut walked = Session::new(current());
    walked.debug(&json!({"op": "play", "turns": 3}));
    walked.set_fog_honest(false);
    let back = walked.debug(&json!({"op": "jump", "turn": 2}));
    assert_eq!(back["error"], Value::Null);
    assert!(
        !walked.fog_honest(),
        "a jump back turned Fog-honest AI on again"
    );
    assert_eq!(walked.fog_honest_seats(), 0);
    walked.set_fog_honest(true);
    walked.debug(&json!({"op": "jump", "turn": 1}));
    assert_eq!(walked.fog_honest_seats(), majors);

    // A watched table's state says so too: the turn box is drawn from it.
    let mut watched = Session::new(watched_table());
    assert_eq!(watched.state()["fog_honest"], json!(true));
    watched.set_fog_honest(false);
    assert_eq!(watched.state()["fog_honest"], json!(false));

    // ...and the page offers no way to: no row, and no call of the route.
    assert!(!EMBEDDED_INDEX.contains("data-hud-fog-honest"));
    assert!(!EMBEDDED_INDEX.contains("fetchJSON(\"/fog-honest\""));
}

/// The setting is read back from the game, not only from the agents: a
/// fog-honest table plays a game of its own, and plays it on.
#[test]
fn a_fog_honest_table_plays_its_own_game() {
    let play = |honest: bool| {
        let mut session = Session::new(watched_table());
        session.set_fog_honest(honest);
        assert_eq!(session.fog_honest_seats() > 0, honest);
        for _ in 0..16 * session.game.players.len() {
            session.step_quietly();
        }
        (
            session.game.turn,
            serde_json::to_string(&session.game.log).unwrap(),
        )
    };
    let (turn, honest) = play(true);
    let (_, board) = play(false);
    assert!(turn > 12, "a fog-honest table stopped on turn {turn}");
    assert_ne!(
        honest, board,
        "planning on a fog-redacted view played the same game as planning on the board"
    );
}
