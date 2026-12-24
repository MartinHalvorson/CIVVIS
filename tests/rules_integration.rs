//! Cross-crate integration tests verifying `civvis-rules` catalogs, setup
//! options, leader rosters, and historical scenarios against `civvis`'s live
//! `Game`, `mapgen`, `historical_terrain`, and `mirror` implementations.

use std::collections::BTreeSet;

use civvis::game::{
    Action, Game, GameOptions, Item, LeaderPool, CITY_STATE_NAMES, CIV6_LEADER_POOL, CIV_NAMES,
};
use civvis::historical_scenarios::{generic_scenarios, script_from_id};
use civvis::historical_terrain;
use civvis::leader_roster::{all, legacy_true_start, true_start, uses_civ6_mechanics};
use civvis::mapgen;
use civvis::name::Name;
use civvis::rng::Rng;
use civvis::rules::Rules;
use civvis::setup::{
    last_start_era, start_era_from_id, BaseRuleset, GameSpeed, MapPoles, MapScript, MapSize,
    MapTopology, CIV6_MAP_SIZES,
};

/// No Civilization VI civilization or leader pays a flat yield in every city.
///
/// The shipped `TraitModifiers` rows have no `MODIFIER_PLAYER_CITIES_*` effect
/// that adds a fixed yield to each city, and the live host paid none in the
/// second cities of 22 affected civilizations (346 six-player games since
/// 2026-12-11). Thirty of the fifty carried one here, so a simulated Poland or
/// Inca made one more Production a city than the real one.
#[test]
fn no_civ6_civilization_pays_a_flat_yield_in_every_city() {
    let rules = Rules::shipped();
    for civ in CIV6_LEADER_POOL {
        for yields in ["food", "production", "gold", "science", "culture", "faith"] {
            assert!(
                !rules.civs[civ]
                    .effects
                    .contains_key(format!("city_{yields}").as_str()),
                "{civ} pays a flat city_{yields}"
            );
        }
    }
}

#[test]
fn roster_preserves_every_legacy_identity_and_coordinate_in_order() {
    assert!(
        all().len() >= CIV_NAMES.len(),
        "future historical or contemporary records may extend the legacy roster"
    );
    for (index, civ) in CIV_NAMES.iter().enumerate() {
        assert_eq!(all()[index].civ, *civ, "legacy identity moved at {index}");
        assert_eq!(true_start(civ), Some(legacy_true_start(index)));
    }
}

#[test]
fn civ6_is_the_only_mechanical_roster_and_legacy_expanded_maps_to_history() {
    let civ6: Vec<&str> = LeaderPool::Civ6
        .entries()
        .map(|entry| entry.civ.as_str())
        .collect();
    assert_eq!(civ6, CIV6_LEADER_POOL);
    assert!(civ6.iter().all(|civ| uses_civ6_mechanics(civ)));
    assert!(LeaderPool::ExpandedHistorical
        .entries()
        .all(|entry| !uses_civ6_mechanics(&entry.civ)));
    assert_eq!(
        LeaderPool::from_id("expanded"),
        Some(LeaderPool::ExpandedHistorical)
    );
    assert_eq!(
        LeaderPool::from_id("historical"),
        Some(LeaderPool::ExpandedHistorical)
    );
    assert_eq!(
        serde_json::from_str::<LeaderPool>("\"expanded\"").unwrap(),
        LeaderPool::ExpandedHistorical
    );
    assert_eq!(
        serde_json::to_string(&LeaderPool::ExpandedHistorical).unwrap(),
        "\"historical\""
    );
}

#[test]
fn generic_scenarios_have_two_reachable_anchors() {
    let rules = Rules::embedded();
    for scenario in generic_scenarios() {
        let mut rng = Rng::new(42);
        let (map, _) = mapgen::generate_with_script(
            &rules,
            scenario.width,
            scenario.height,
            2,
            0,
            0,
            1,
            script_from_id(scenario.id).unwrap(),
            MapTopology::Flat,
            MapPoles::Poles,
            &mut rng,
        );
        let plan = historical_terrain::by_id(scenario.id).unwrap();
        let afloat = historical_terrain::sides_afloat(&rules, scenario);
        assert_eq!(
            historical_terrain::major_starts(&map, plan, afloat)
                .unwrap()
                .len(),
            2,
            "{}",
            scenario.id
        );
    }
}

#[test]
fn every_generic_scenario_deploys_its_named_force() {
    for scenario in generic_scenarios() {
        let mut options =
            GameOptions::new(2, scenario.width, scenario.height, 2026, scenario.turns, 0);
        options.map_script = script_from_id(scenario.id).unwrap();
        options.start_era = scenario.era_index;
        options.barbarians = false;
        let game = Game::new_with(options);
        for pid in 0..2 {
            assert_eq!(
                game.player_unit_ids(pid).len(),
                scenario.forces[pid].units.len(),
                "{} side {} opening order of battle",
                scenario.id,
                pid
            );
        }
    }
}

/// A world set up to open in a later age of human history, built through
/// the one real constructor rather than described in the lobby.
fn world_opening_in(era: usize) -> Game {
    let size = MapSize::for_players(2);
    Game::new_with(GameOptions {
        barbarians: false,
        start_era: era,
        city_states: size.default_city_states,
        ..GameOptions::new(
            2,
            size.width,
            size.height,
            909,
            250,
            size.default_city_states,
        )
    })
}

/// The start era is the setting that actually changes the game: a world
/// that opens in the Renaissance opens with everything before it known,
/// by everyone on the board, with an army to match — and it says it is in
/// the Renaissance from its first turn, rather than reporting the era it
/// has just finished.
#[test]
fn a_game_that_opens_past_the_first_age_starts_with_the_earlier_eras_behind_it() {
    let ancient = world_opening_in(0);
    assert_eq!(ancient.world_era, 0);
    assert_eq!(ancient.start_era, 0);
    assert!(ancient.players.iter().all(|player| player.techs.is_empty()));

    let era = start_era_from_id("renaissance").unwrap();
    let renaissance = world_opening_in(era);
    assert_eq!(renaissance.start_era, era);
    assert_eq!(renaissance.world_era, era);
    let earlier: BTreeSet<&Name> = renaissance
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| spec.era < era)
        .map(|(name, _)| name)
        .collect();
    assert!(!earlier.is_empty());
    // Majors and city-states alike: a minor still holding Ancient spears
    // in a Renaissance world is free conquest, not a setting.
    for player in renaissance
        .players
        .iter()
        .filter(|player| !player.is_barbarian)
    {
        for tech in &earlier {
            assert!(
                player.techs.contains(&Name::new(tech)),
                "{} lacks {tech}",
                player.civ
            );
        }
        assert!(
            player
                .techs
                .iter()
                .all(|tech| renaissance.rules.techs[tech].era < era),
            "{} was handed a technology of its own era or later",
            player.civ
        );
        assert!(
            player
                .civics
                .iter()
                .all(|civic| renaissance.rules.civics[civic].era < era),
            "{} was handed a civic of its own era or later",
            player.civ
        );
        // Nothing may be left researching what it already knows.
        assert!(player
            .research
            .as_ref()
            .is_none_or(|tech| !player.techs.contains(&Name::new(tech))));
    }
    // The starting army came up its own upgrade chain with the research.
    let kinds: BTreeSet<&str> = renaissance
        .units
        .values()
        .map(|unit| unit.kind.as_str())
        .collect();
    assert!(
        !kinds.contains("warrior"),
        "a Renaissance world still opens on Warriors: {kinds:?}"
    );
    assert!(
        kinds.contains("settler"),
        "the Settler is not an upgradeable unit: {kinds:?}"
    );

    // The final rung is a real opening too: it carries every earlier age
    // forward while leaving the Future tree for the new world to play.
    let future_era = start_era_from_id("future").unwrap();
    let future = world_opening_in(future_era);
    assert_eq!(future.start_era, future_era);
    assert_eq!(future.world_era, future_era);
    assert!(future
        .rules
        .techs
        .values()
        .any(|spec| spec.era == future_era));
    assert!(future
        .rules
        .civics
        .values()
        .any(|spec| spec.era == future_era));
    for player in future.players.iter().filter(|player| !player.is_barbarian) {
        assert!(player
            .techs
            .iter()
            .all(|tech| future.rules.techs[tech].era < future_era));
        assert!(player
            .civics
            .iter()
            .all(|civic| future.rules.civics[civic].era < future_era));
        assert!(future
            .rules
            .techs
            .iter()
            .filter(|(_, spec)| spec.era == future_era)
            .all(|(tech, _)| !player.techs.contains(tech)));
        assert!(future
            .rules
            .civics
            .iter()
            .filter(|(_, spec)| spec.era == future_era)
            .all(|(civic, _)| !player.civics.contains(civic)));
    }

    // The whole setup survives a save, or a reloaded world would quietly
    // fall back to the Ancient era and undo its own floor.
    let restored: Game =
        serde_json::from_str(&serde_json::to_string(&renaissance).unwrap()).unwrap();
    assert_eq!(restored.start_era, era);
    assert_eq!(restored.base_ruleset, BaseRuleset::Civ6);
}

/// A rung past the end of the ladder is clamped rather than fatal, and may
/// not produce a world that claims an era it cannot play.
#[test]
fn a_rung_past_the_end_of_the_ladder_opens_at_the_last_age_that_exists() {
    let last = last_start_era();
    let beyond = world_opening_in(last + 5);
    assert_eq!(beyond.start_era, last);
    assert_eq!(beyond.world_era, last);
}

#[test]
fn every_speed_is_applied_to_live_research_growth_and_production_costs() {
    let size = MapSize::for_players(2);
    let mut game = Game::new_with_setup(
        2,
        size.width,
        size.height,
        701,
        GameSpeed::Online.turn_limit(),
        0,
        MapScript::Pangaea,
        GameSpeed::Online,
        false,
    );
    let settler = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .unwrap()
        .id;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let monument = Item::Building {
        building: civvis::name!("monument"),
    };
    for speed in [
        GameSpeed::Online,
        GameSpeed::Quick,
        GameSpeed::Standard,
        GameSpeed::Epic,
        GameSpeed::Marathon,
    ] {
        game.game_speed = speed;
        let multiplier = speed.cost_percent() as f64 / 100.0;
        assert_eq!(
            game.tech_cost("pottery"),
            (game.rules.techs["pottery"].cost * multiplier).floor()
        );
        assert_eq!(game.growth_cost(1), (15.0 * multiplier).floor());
        // Durations ride the separate SCALING_HALF curve, not `multiplier`.
        assert_eq!(game.standard_duration(30), speed.scale_turns(30));
        assert_eq!(
            game.item_cost_for_city(0, city, &monument),
            game.rules.buildings["monument"].cost * multiplier
        );
    }

    game.map_script = MapScript::SmallContinents;
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.game_speed, GameSpeed::Marathon);
    assert_eq!(restored.map_script, MapScript::SmallContinents);
}

/// The four worlds past Huge are extrapolations, not shipped rows, so what
/// pins them is the ratios they extrapolate from. Every stock size holds
/// about 580 tiles per major civilization on a roughly 1.6:1 rectangle and
/// seats exactly 1.5 city-states per major; a scaled row that quietly drifts
/// off those is a world that no longer plays like a Civilization VI map.
#[test]
fn the_scaled_worlds_keep_the_stock_ratios_and_stay_inside_the_roster() {
    let scaled = [
        ("massive", 15),
        ("enormous", 20),
        ("colossal", 50),
        ("ludicrous", 100),
    ];
    for (id, players) in scaled {
        let size = CIV6_MAP_SIZES.iter().find(|size| size.id == id).unwrap();
        assert_eq!(size.default_players, players, "{id} seats");
        assert_eq!(
            MapSize::for_players(players).id,
            id,
            "{id} is chosen for {players}"
        );
        let tiles = (size.width * size.height) as f64;
        let per_civ = tiles / players as f64;
        assert!(
            (560.0..=600.0).contains(&per_civ),
            "{id} gives each civilization {per_civ:.0} tiles, outside the stock 567-583 band"
        );
        let aspect = size.width as f64 / size.height as f64;
        assert!((1.55..=1.65).contains(&aspect), "{id} is {aspect:.2}:1");
        // Exactly 1.5 per major, rounded down: an odd seat count cannot
        // halve, and Massive's fifteen majors take 22 rather than 22.5.
        assert_eq!(
            size.default_city_states,
            players * 3 / 2,
            "{id} should seat 1.5 city-states per major"
        );
        assert_eq!(size.continents, players / 2, "{id} continents");

        // Nothing may seat more majors than there are civilizations to
        // seat, or more city-states than the ruleset has identities for.
        assert!(
            size.max_players <= CIV_NAMES.len(),
            "{id} seats up to {} majors but the roster holds {}",
            size.max_players,
            CIV_NAMES.len()
        );
        assert!(
            size.max_city_states <= CITY_STATE_NAMES.len(),
            "{id} seats up to {} city-states but the ruleset names {}",
            size.max_city_states,
            CITY_STATE_NAMES.len()
        );
        // Religions and natural wonders both follow `players / 2 + 1`, but
        // a map cannot draw more wonders than the ruleset defines, so that
        // one is the rule capped by the catalogue. Ludicrous is the only
        // size the cap actually binds.
        assert_eq!(size.max_religions, players / 2 + 1, "{id} religions");
        let catalogue = Rules::embedded()
            .features
            .values()
            .filter(|feature| feature.natural_wonder)
            .count();
        assert_eq!(
            size.natural_wonders,
            (players / 2 + 1).min(catalogue),
            "{id} should draw players/2+1 wonders, capped at the {catalogue} the ruleset carries"
        );
    }
}

fn assert_generated_profile(players: usize, seed: u64) {
    let size = MapSize::for_players(players);
    let mut game = Game::new_full(
        players,
        size.width,
        size.height,
        seed,
        50,
        size.default_city_states,
        false,
    );
    assert_eq!((game.map.width, game.map.height), (size.width, size.height));
    assert_eq!(game.map.tiles.len(), (size.width * size.height) as usize);
    assert_eq!(game.players.iter().filter(|p| !p.is_minor).count(), players);
    assert_eq!(
        game.players
            .iter()
            .filter(|p| p.is_minor && !p.is_barbarian)
            .count(),
        size.default_city_states
    );
    let wonders: BTreeSet<&str> = game
        .map
        .tiles
        .values()
        .filter_map(|tile| {
            let feature = tile.feature.as_deref()?;
            game.rules.features[feature]
                .natural_wonder
                .then_some(feature)
        })
        .collect();
    assert_eq!(
        wonders.len(),
        size.natural_wonders,
        "{} generated unexpected natural wonders: {wonders:?}",
        size.name
    );
    let continents: BTreeSet<usize> = game
        .map
        .tiles
        .values()
        .filter_map(|tile| tile.continent)
        .collect();
    assert_eq!(continents.len(), size.continents);
    assert_eq!(game.max_religions(), size.max_religions);

    for pid in 0..size.max_religions {
        game.players[pid].religion = Some(format!("Religion {pid}"));
    }
    if size.max_religions < players {
        let blocked = size.max_religions;
        game.players[blocked].prophet_pending = true;
        assert!(!game
            .legal_actions(blocked)
            .iter()
            .any(|action| matches!(action, Action::FoundReligion { .. })));
    }
}

#[test]
fn every_selectable_world_generates_its_complete_profile() {
    for (players, seed) in [(2, 21), (4, 41), (6, 61), (8, 81), (10, 101), (12, 121)] {
        assert_generated_profile(players, seed);
    }
}
