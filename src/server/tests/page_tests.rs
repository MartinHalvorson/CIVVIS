//! What the page itself promises, one topic a test: its text, its panels, the
//! order they are read in and the names the script and the stylesheet share.

use super::*;
use crate::setup::{StartPosition, WorldAge, MAP_POLES};

#[cfg(any())]
fn text_is_readable() {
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
}

#[cfg(any())]
fn the_setup_panel_offers_what_the_server_rosters() {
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
}

#[cfg(any())]
fn a_world_is_drawn_only_as_far_as_its_people_know_it() {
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
}

#[cfg(any())]
fn a_globe_is_turned_and_zoomed_toward_a_world() {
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
}

#[cfg(any())]
fn maps_shapes_and_victories_are_offered_in_order() {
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
    // One shape is withheld from one map: homelands are not cut into zones.
    assert!(!EMBEDDED_INDEX.contains("shape.disabled = true"));
    assert!(EMBEDDED_INDEX.contains("portals.disabled = type.value === \"true_start_earth\";"));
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
}

#[cfg(any())]
fn the_game_modes_are_offered_in_order() {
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
    assert!(EMBEDDED_INDEX.contains("<html lang=\"en\">"));
    assert!(!EMBEDDED_INDEX.contains("<html class=\"world-loading\">"));
    assert!(EMBEDDED_INDEX.contains("<body aria-busy=\"false\">"));
    assert!(!EMBEDDED_INDEX.contains("Joining the world"));
    assert!(EMBEDDED_INDEX.contains("id=\"world-transition\""));
    assert!(EMBEDDED_INDEX.contains(
        "document.documentElement.classList.add(\"world-loading\", \"world-restarting\")"
    ));
    assert!(EMBEDDED_INDEX.contains("sessionStorage.setItem(\"civvis-world-transition-v1\""));
}

#[cfg(any())]
fn a_new_world_takes_over_behind_a_veil() {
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
}

#[cfg(any())]
fn the_lobby_asks_in_the_order_its_questions_depend_on() {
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
        "class=\"small game-advanced-setting civ6-hidden tactics-hidden\" data-advanced-order=\"51\">World age",
        "class=\"small game-advanced-setting civ6-hidden tactics-hidden\" data-advanced-order=\"52\">Start position",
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
}

#[cfg(any())]
fn the_arena_card_sets_up_a_tactics_match() {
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
}

#[cfg(any())]
fn display_settings_run_from_controls_to_performance() {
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
}

#[cfg(any())]
fn both_projections_paint_their_layers_in_one_order() {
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
}

#[cfg(any())]
fn teams_and_climate_are_settings_of_the_world() {
    // Teams are a division of the table, so they sit beside the setting
    // that says who is at it. A world opens free-for-all, and the splits a
    // size can seat are named in the option rather than left to be found
    // by trying one.
    assert!(EMBEDDED_INDEX.contains("Teams<select id=\"teams\""));
    assert!(EMBEDDED_INDEX.contains("<option value=\"ffa\" selected>Free-for-all</option>"));
    assert!(EMBEDDED_INDEX
        .contains("function teamRules() { return [\"2\", \"3\", \"4\", \"pairs\", \"cpl4v4\"]; }"));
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
    // The box and the ruleset select are one setting, stock unless asked for,
    // and the league button selects the practice version with Expanded.
    assert!(EMBEDDED_INDEX.contains("<input type=\"checkbox\" id=\"bbgmod\"><span>"));
    assert!(EMBEDDED_INDEX.contains("event.target.checked ? \"bbg\" : \"civ6\""));
    assert!(EMBEDDED_INDEX.contains("  baseruleset: \"cpl_practice\",\n"));
    // A new world's costs are drawn from its own rules.
    assert!(EMBEDDED_INDEX.contains("if (next.base_ruleset !== state?.base_ruleset) await adoptWorldRules(next);\n    render(next);"));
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
}

/// Civ VI's Start Position and World Age by its own names, each on its
/// single-player default.
#[cfg(any())]
fn the_lobby_offers_every_start_position_and_world_age() {
    let offered = |select: &str| {
        let menu = EMBEDDED_INDEX.split_once(&format!("<select id=\"{select}\""));
        let options = menu.unwrap().1.split_once("</select>").unwrap().0;
        let options = options.split("<option value=\"").skip(1);
        let (mut ids, mut chosen) = (Vec::new(), Vec::new());
        for option in options {
            let id = option.split('"').next().unwrap();
            ids.push(id);
            if option.contains(" selected>") {
                chosen.push(id);
            }
        }
        assert_eq!(chosen, ["standard"], "{select}");
        ids
    };
    let positions = StartPosition::ALL.map(StartPosition::id);
    assert_eq!(offered("startposition"), positions);
    assert_eq!(offered("worldage"), WorldAge::ALL.map(WorldAge::id));
    for wired in [
        "start_position: startPosition,",
        "value = settings.start_position;",
        "world_age: worldAge,",
        "value = settings.world_age;",
    ] {
        assert!(EMBEDDED_APP_SETUP_JS.contains(wired), "{wired}");
    }
}

/// The league's button asks for the lobby `docs/COMPETITIVE.md` lists, in words
/// the menus have, on maps that are the game's own.
#[cfg(any())]
fn the_league_button_asks_for_the_leagues_own_lobby() {
    assert!(EMBEDDED_INDEX.contains("<span class=\"lbl\">8P League 4v4</span>"));
    let after = |text: &'static str, start: &str, end: &str| {
        let rest = text
            .split_once(start)
            .unwrap_or_else(|| panic!("no {start}"))
            .1;
        rest.split_once(end).unwrap().0
    };
    let lobby = after(EMBEDDED_APP_SETUP_JS, "const LEAGUE_LOBBY = {", "};");
    for (select, value) in [
        ("np", "8"),
        ("gamespeed", "online"),
        ("startera", "ancient"),
        ("teams", "cpl4v4"),
        ("leaderpool", "civ6"),
        ("futureera", "classic"),
        ("mappoles", "poles"),
        ("startposition", "balanced"),
        ("worldage", "new"),
        ("disasters", "0"),
        ("barbarians", "off"),
    ] {
        assert!(
            lobby.contains(&format!("{select}: \"{value}\"")),
            "{select}"
        );
        let menu = after(
            &EMBEDDED_INDEX,
            &format!("<select id=\"{select}\""),
            "</select>",
        );
        assert!(
            menu.contains(&format!("<option value=\"{value}\"")),
            "{select}"
        );
    }
    let maps = after(EMBEDDED_APP_SETUP_JS, "const LEAGUE_MAPS = [", "];");
    let ordered: Vec<_> = maps.split(", ").map(|map| map.trim_matches('"')).collect();
    assert_eq!(ordered, crate::setup::PREMIER_MAPS);
    for map in ordered {
        // The three custom maps are from BBM. The other six also ship with Civ VI.
        if !matches!(map, "rich_highlands" | "rich_riverlands" | "east_west") {
            assert!(
                crate::civ6::MAPS
                    .iter()
                    .any(|spec| spec.civvis == Some(map)),
                "{map}"
            );
        }
        assert!(MapScript::from_id(map).is_some(), "{map}");
        assert!(
            EMBEDDED_INDEX.contains(&format!("<option value=\"{map}\">")),
            "{map}"
        );
    }
}

#[cfg(any())]
fn the_side_column_keeps_its_order() {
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
    // The sidebar sits left of the map. Match the declaration rather than
    // its formatting, so restyling the block cannot fail the rule.
    let side_rule = EMBEDDED_INDEX
        .split_once("#side {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(rule, _)| rule)
        .unwrap_or_default();
    assert!(side_rule.contains("order: -1"));
}

#[cfg(any())]
fn an_overlay_folds_or_is_dismissed_in_place() {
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
    assert!(EMBEDDED_INDEX.contains("function dismissOverlay(name, source)"));
    assert!(EMBEDDED_INDEX.contains("addEventListener(\"pointerdown\", event =>"));
    assert!(EMBEDDED_INDEX.contains("overlay-return-flash .24s ease-in-out 3"));
    assert!(EMBEDDED_INDEX.contains("restore it in Display Settings"));
}

#[cfg(any())]
fn arena_stats_keep_a_record_of_their_own() {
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
    // Arena Stats keeps a record per player strategy: a Civ AI Agent by its
    // handle or a person, never the house fleet's per-game generated name.
    assert!(EMBEDDED_INDEX.contains("strategies: {label: \"Strategies\", table: \"agents\","));
    assert!(EMBEDDED_INDEX.contains("return p.player_username || p.ai_username || null;"));
    assert!(EMBEDDED_INDEX
        .contains("if (strategy) bumpSimulationRecord(bucket.agents, strategy, column);"));
    assert!(EMBEDDED_INDEX.contains(
        "const table = bucket?.[SIM_STATS_VIEWS[simStatsView].table || simStatsView] || {};"
    ));
}

#[cfg(any())]
fn each_overlay_has_one_menu_and_one_name() {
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
}

#[cfg(any())]
fn a_locked_row_stays_in_view() {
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
}

#[cfg(any())]
fn the_masthead_fits_its_rows_and_the_window() {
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
}

#[cfg(any())]
fn the_corner_panels_meet_the_masthead() {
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
    // The domination column counts captured capitals, and says so. "HQs"
    // was a word from no part of this game. Its meter is the cities a
    // civilization holds out of every city on the map, one for each empire not
    // met yet counted in, and says that too.
    assert!(EMBEDDED_INDEX.contains("<span>Cities</span><span>Capitals</span>"));
    assert!(EMBEDDED_INDEX.contains("100 * (+metric.cities || 0) / total"));
    assert!(!EMBEDDED_INDEX.contains("HQs"));
}

#[cfg(any())]
fn a_masthead_row_is_one_track_per_column() {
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
}

#[cfg(any())]
fn a_saved_layout_takes_a_new_column_in_its_place() {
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
}

#[cfg(any())]
fn masthead_columns_keep_their_floors_and_gutters() {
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
    // A table with no room for START has nothing for NOW to be read against.
    assert!(EMBEDDED_INDEX.contains("label = \"WIN %\";"));
    assert!(EMBEDDED_INDEX.contains(
        "elo_delta:[\"Δ\", \"Elo its position is worth against the rivals still in the game\", \"numeric\"],"
    ));
    assert_eq!(
        EMBEDDED_INDEX.matches("--hud-tracks:").count()
            - EMBEDDED_INDEX.matches("--hud-tracks: inherit;").count(),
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
}

#[cfg(any())]
fn the_masthead_lists_name_the_columns_in_one_order() {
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
}

#[cfg(any())]
fn every_masthead_fact_orders_the_rows() {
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
}

#[cfg(any())]
fn a_rated_table_shows_who_plays_and_their_rating() {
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
        "{key:\"player\", label:\"Level-Player-Version\", block:\"identity\", min:\"--hud-player-min\", width:1.85},"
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
    // them ("Lv 8 (Deity) Firaxis"), and those names are what the operator reads
    // the column for, so a named table holds Player as a rated one does. The
    // first cut shed the column at a 1728 px window the moment the mirror
    // stopped borrowing the site agents' ratings (real page, 2026-11-13).
    assert!(EMBEDDED_INDEX.contains(
        "function namedTableInPlay() {\n  return Boolean(state?.players?.some(player => player.ai_username || player.ai_controller));\n}"
    ));
    assert!(EMBEDDED_INDEX.contains("if (!namedTableInPlay()) return PLAYER_HUD_SHED_ORDER;"));
    assert!(EMBEDDED_INDEX
        .contains("function syncRatedPlayerFloors(hud) {\n  if (!namedTableInPlay()) {"));
}

#[cfg(any())]
fn a_column_seam_is_dragged_by_its_grip() {
    // One bar per seam between two adjacent data columns, dragged to move
    // width from the column on its left into the column on its right.
    assert!(EMBEDDED_INDEX.contains("const HUD_COLUMN_STORAGE_KEY = \"civvis-hud-columns-v1\";"));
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
}

#[cfg(any())]
fn a_masthead_cell_fits_its_figure_and_leads_to_the_capital() {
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
}

#[cfg(any())]
fn the_side_sections_are_one_accordion() {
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
}

#[cfg(any())]
fn collapsing_the_deck_leaves_the_map_its_instruments() {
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
}

#[cfg(any())]
fn the_logs_say_who_acted_and_what_was_lost() {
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
    // The log never reorders: an overflowing log retires its least
    // valuable entry instead of holding important ones frozen at the top.
    assert!(!EMBEDDED_INDEX.contains("e.important && now - e.at < 6000"));
    assert!(EMBEDDED_INDEX.contains("const CAP = 60, FRESH = 12"));
    assert!(EMBEDDED_INDEX.contains("SERVER_EVENT_VALUES"));
    assert!(EMBEDDED_INDEX.contains("let eventLogs = new Map()"));
    assert!(EMBEDDED_INDEX.contains("function chronicleWorldEvents(next)"));
    assert!(EMBEDDED_INDEX.contains("sort((a, b) => a.turn - b.turn)"));
    assert!(EMBEDDED_INDEX.contains("built the world's first"));
    assert!(EMBEDDED_INDEX.contains("changed government from"));
    assert!(!EMBEDDED_INDEX.contains("completed its turn"));
    assert!(
        !EMBEDDED_INDEX.contains("civilization${summaries.length === 1 ? \"\" : \"s\"} completed")
    );
}

#[cfg(any())]
fn one_civilization_opens_into_its_dossier() {
    // The ribbon is the consolidated view; one civilization at a time can
    // be opened into the dossier from its name.
    assert!(EMBEDDED_INDEX.contains("function civDossier(p, rank, relation)"));
    assert!(EMBEDDED_INDEX.contains("function toggleCivDossier(id)"));
    assert!(EMBEDDED_INDEX.contains("p.ai_plan"));
    assert!(EMBEDDED_INDEX.contains(".civ-dossier {"));
    // It opens on what the civilization and its leader can do (#5303).
    assert!(
        EMBEDDED_INDEX.contains("<div class=\"civ-dossier\">` + civAbilityLine(p.civ, p.leader) +")
    );
    assert!(EMBEDDED_INDEX.contains("changed its plan from"));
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
}

#[cfg(any())]
fn the_map_moves_at_the_pace_of_the_display() {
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
}

#[cfg(any())]
fn a_flat_chart_wraps_as_its_world_was_set_up() {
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
}

#[cfg(any())]
fn the_camera_centers_between_the_panels() {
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
}

#[cfg(any())]
fn watch_as_has_one_way_in_and_one_way_out() {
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
}

#[cfg(any())]
fn watching_a_civilization_frames_its_empire() {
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
    // Titles that end in "…" are fitted to the fraction of a pixel.
    for title in [
        "#side .section-title > span:last-child",
        ".minimap-frame .minimap-label > span",
    ] {
        let rule = EMBEDDED_INDEX
            .split_once(&format!("{{selector:\"{title}\""))
            .unwrap()
            .1;
        assert!(
            rule.split_once('}').unwrap().0.contains("exact:true"),
            "{title}"
        );
    }
    // The heading itself has no room for that: it showed "S…" to a spectator
    // and "Ott…" to a player at every width.
    assert!(EMBEDDED_INDEX.contains("${held.length}` : \"\";"));
}

#[cfg(any())]
fn the_war_log_gives_each_side_its_losses() {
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
    assert!(EMBEDDED_INDEX.contains("of the most anyone sent into this war"));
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
        EMBEDDED_INDEX.contains("made peace ${notes.length ? \"\" : \"Turn \"}${interval.exited}")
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
}

#[cfg(any())]
fn the_strategy_panel_is_shown_in_every_view() {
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
        "class=\"diplomacy-rank\" data-hud-col=\"rank\" title=\"Score rank ${rank}${known}\">#${rank}"
    ));
}

#[cfg(any())]
fn the_turn_box_shows_the_turn_the_server_reported() {
    assert!(EMBEDDED_INDEX.contains("<strong>${reportedTurn()}</strong>"));
    assert!(!EMBEDDED_INDEX.contains("${state.turn}/${maxTurns}"));
}
