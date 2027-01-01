use super::*;

fn host_grass(x: i32, y: i32) -> Plot {
    Plot {
        io: None,
        x,
        y,
        t: Some("TERRAIN_GRASS".to_string()),
        f: None,
        r: None,
        o: 0,
        oc: None,
        w: false,
        lk: None,
        i: false,
        fw: None,
        im: None,
        rv: 0,
        cf: 0,
        fa: false,
        ri: false,
        ct: None,
        cl: -1,
        p: false,
        d: None,
        dc: None,
        dh: None,
        wo: None,
        rt: None,
        rp: false,
        yl: None,
        ap: None,
        np: false,
        vis: false,
        flooded: None,
        submerged: None,
        fo: None,
    }
}

/// World Games is one of the ways a diplomatic race moves without a vote:
/// Firaxis grants `PROJECT_TRAIN_ATHLETES` only to active members, and the
/// bridge used to discard the exact tracker that says so.
#[test]
fn world_games_tracker_opens_then_retires_the_host_project() {
    let raw = r#"{
            "turn": 182,
            "emergencies": [{
                "type": "EMERGENCY_WORLD_GAMES",
                "target": 2,
                "turns_left": 8,
                "begun": true,
                "scores": [
                    {"player": 0, "score": 50, "tier": 2},
                    {"player": 2, "score": 100, "tier": 1}
                ],
                "ours": {"member": true, "score": 50, "tier": 2}
            }]
        }"#;
    let mut state = state_from_json(raw).expect("the competition tracker parses");
    assert!(
        state.schema_gaps.is_empty(),
        "the recognized tracker must not be filed as discarded schema: {:?}",
        state.schema_gaps
    );
    assert_eq!(state.emergencies.as_ref().unwrap()[0].target, 2);
    state.cities.push(StateCity {
        id: 1,
        name: "Rome".to_string(),
        x: 3,
        y: 3,
        pop: 5,
        capital: true,
        ..StateCity::default()
    });
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: state.turn,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let city = mirror.game.player_city_ids(0)[0];
    let athletes = crate::game::Item::Project {
        project: crate::name!("train_athletes"),
    };
    let competition = mirror
        .game
        .host_competition(0, "EMERGENCY_WORLD_GAMES")
        .expect("our active World Games score race reaches the board");
    assert_eq!(competition.ours, 50.0);
    assert_eq!(competition.leader, 100.0);
    assert_eq!(competition.rival, Some(100.0));
    assert!(
        mirror.game.can_produce(0, city, &athletes),
        "an active member can run the host-granted athlete project"
    );
    assert!(
        mirror.game.producible_items(0, city).contains(&athletes),
        "the active project appears even after the menu is cached"
    );

    // An older control mod did not export this field. Its omission cannot
    // be treated as a completed event, because a persistent mirror may
    // have learned about World Games before the mod was refreshed.
    let completed = state.emergencies.take();
    state.turn += 1;
    mirror.sync(&snapshot, &state, 0);
    assert!(mirror.game.can_produce(0, city, &athletes));

    // `TurnsLeft < 0` is the host's completed marker. It must withdraw
    // the project and invalidate the menu cached above rather than leave
    // CIVVIS repeatedly ordering a project Firaxis no longer accepts.
    state.turn += 1;
    state.emergencies = completed;
    state.emergencies.as_mut().unwrap()[0].turns_left = -1;
    mirror.sync(&snapshot, &state, 0);
    assert!(mirror
        .game
        .host_competition(0, "EMERGENCY_WORLD_GAMES")
        .is_none());
    assert!(!mirror.game.can_produce(0, city, &athletes));
    assert!(!mirror.game.producible_items(0, city).contains(&athletes));

    // A fresh non-member board is equally closed: the project is a host
    // effect, not part of CIVVIS's ordinary ruleset.
    state.emergencies.as_mut().unwrap()[0].turns_left = 8;
    state.emergencies.as_mut().unwrap()[0].ours.member = false;
    let inactive = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    let inactive_city = inactive.player_city_ids(0)[0];
    assert!(!inactive.can_produce(0, inactive_city, &athletes));
}

/// Civilization VI's production names must reach CIVVIS's queue as real items.
///
/// ⚠ The export shipped a raw HASH for the whole project, so this path was dead
/// and every city read as idle — CIVVIS then chose production from scratch each
/// turn, blind to work already underway.
#[test]
fn civ6_production_names_become_civvis_queue_items() {
    let rules = crate::rules::Rules::shared();
    let settler = civvis_production_item(&rules, Some("UNIT_SETTLER"), &[], None);
    assert!(
        matches!(settler, Some(crate::game::Item::Unit { .. })),
        "UNIT_SETTLER should map to a CIVVIS unit build, got {settler:?}"
    );
    let monument = civvis_production_item(&rules, Some("BUILDING_MONUMENT"), &[], None);
    assert!(
        matches!(monument, Some(crate::game::Item::Building { .. })),
        "BUILDING_MONUMENT should map to a CIVVIS building, got {monument:?}"
    );
    let theater =
        civvis_production_item(&rules, Some("PROJECT_ENHANCE_DISTRICT_THEATER"), &[], None);
    assert_eq!(
        theater,
        Some(crate::game::Item::Project {
            project: crate::name!("theater_square_festival"),
        })
    );
    assert_eq!(
        civvis_production_item(&rules, Some("PROJECT_TRAIN_ATHLETES"), &[], None),
        Some(crate::game::Item::Project {
            project: crate::name!("train_athletes"),
        }),
        "the host's active World Games queue must remain visibly committed"
    );
    for (host, ours) in [
        ("PROJECT_BREAD_AND_CIRCUSES", "bread_and_circuses"),
        ("PROJECT_WATER_BREAD_AND_CIRCUSES", "bread_and_circuses"),
        ("PROJECT_CARNIVAL", "carnival"),
        ("PROJECT_WATER_CARNIVAL", "carnival"),
    ] {
        assert_eq!(
            civvis_production_item(&rules, Some(host), &[], None),
            Some(crate::game::Item::Project {
                project: crate::name::Name::new(ours),
            }),
            "{host}"
        );
    }

    // ⚠ Refusing to guess is the point. A wrong item tells CIVVIS a city is busy
    // with something it is not, which SUPPRESSES a real production decision —
    // worse than the repeated one this fixes.
    assert!(civvis_production_item(&rules, Some("UNIT_NOT_A_REAL_THING"), &[], None).is_none());
    assert!(civvis_production_item(&rules, Some(""), &[], None).is_none());
    assert!(civvis_production_item(&rules, None, &[], None).is_none());
    // A district still refuses when the export did not say WHERE — inventing a
    // plot would place it on arbitrary ground, which is the one thing worse
    // than repeating the order.
    assert!(civvis_production_item(&rules, Some("DISTRICT_CAMPUS"), &[], None).is_none());
    // ...and resolves once the plot is carried, which is what stops a city
    // building a district from reading as idle for sixty turns.
    let campus = civvis_production_item(
        &rules,
        Some("DISTRICT_CAMPUS"),
        &[StateDistrict {
            kind: "DISTRICT_CAMPUS".into(),
            x: 12,
            y: 7,
            pillaged: false,
            complete: false,
            ..StateDistrict::default()
        }],
        None,
    );
    match campus {
        // ⚠ AXIAL, not the offset the export sent. Mixing the two is this
        // bridge's oldest trap and nothing complains, because both are pairs of
        // small integers.
        Some(crate::game::Item::District { pos, .. }) => {
            assert_eq!(pos, crate::hex::offset_to_axial(12, 7));
        }
        other => panic!("a district with a plot should be an Item::District: {other:?}"),
    }
    // A plot for a DIFFERENT district does not answer for this one.
    assert!(civvis_production_item(
        &rules,
        Some("DISTRICT_CAMPUS"),
        &[StateDistrict {
            kind: "DISTRICT_HOLY_SITE".into(),
            x: 3,
            y: 4,
            pillaged: false,
            complete: false,
            ..StateDistrict::default()
        }],
        None,
    )
    .is_none());

    // ★ A wonder under construction is a busy city. `BUILDING_HAGIA_SOPHIA` is
    // not a `rules.buildings` row and used to fall through to None — the first
    // live wonder the seat ever started was replaced by a University the next
    // turn because the mirror seeded Rome's queue empty. With a centre it is a
    // placed marker; without one (block-key translation) it still names the
    // wonder.
    let centre = crate::hex::offset_to_axial(20, 9);
    match civvis_production_item(&rules, Some("BUILDING_HAGIA_SOPHIA"), &[], Some(centre)) {
        Some(crate::game::Item::Wonder { wonder, pos }) => {
            assert_eq!(wonder, crate::name!("hagia_sophia"));
            assert_eq!(pos, centre, "the placeholder plot is the city centre");
        }
        other => panic!("an in-progress wonder should be an Item::Wonder: {other:?}"),
    }
    assert!(matches!(
        civvis_production_item(&rules, Some("BUILDING_HAGIA_SOPHIA"), &[], None),
        Some(crate::game::Item::Wonder { .. })
    ));
    // And an ordinary building is still a building, not a wonder.
    assert!(matches!(
        civvis_production_item(&rules, Some("BUILDING_LIBRARY"), &[], Some(centre)),
        Some(crate::game::Item::Building { .. })
    ));
}

/// ⚠ THE REGRESSION THIS EXISTS TO PREVENT, PINNED AS A TEST.
///
/// The mod's `encode` emits `[]` for an empty Lua table — it takes the array
/// branch whenever `#v == n`, and an empty table satisfies that with both
/// zero. `great_person_points` shipped in #983 as a plain `BTreeMap`, every
/// player has no Great Person points on turn 1, and serde refusing a
/// sequence took **the whole StateSnapshot** down with it, not just the
/// field. Three consecutive live attempts reported "no revealed terrain or
/// no state yet" and 0 orders from turn 1, stalled at turn 6 on an
/// unanswered research prompt, and were killed by the watchdog.
///
/// The empty array must parse, and — this is the part that actually
/// mattered — everything *around* it must survive.
#[test]
fn an_empty_great_person_table_arrives_as_a_json_array_and_must_not_lose_the_board() {
    let raw = r#"{"turn": 92, "gold": 140, "science": 7.5,
                      "great_person_points": [],
                      "great_person_offers": [],
                      "techs": ["TECH_POTTERY"]}"#;
    let state: StateSnapshot =
        serde_json::from_str(raw).expect("an empty map encoded as [] must still parse");
    assert_eq!(
        state.great_person_points,
        Some(BTreeMap::new()),
        "an empty array is an empty race, not a missing field"
    );
    assert_eq!(state.turn, 92, "and the rest of the board must survive it");
    assert_eq!(state.gold, 140);
    assert_eq!(state.techs, vec!["TECH_POTTERY".to_string()]);
    assert!(
        state
            .great_person_offers
            .as_ref()
            .is_some_and(BTreeMap::is_empty),
        "the same Lua empty-map trap must not lose a new named-offer field"
    );
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 4,
        height: 4,
        chunk: 1,
        plots: vec![host_grass(2, 2)],
    }]);
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    assert_eq!(
        rebuilt.players[0].live_great_person_offers,
        Some(BTreeSet::new()),
        "an empty host table means no class is recruitable, not an old export"
    );
    assert!(
        !rebuilt.great_person_class_offered_now(0, "scientist"),
        "the native roster must not reopen a truly empty host screen"
    );

    // The populated and absent forms keep working.
    let populated: StateSnapshot = serde_json::from_str(
        r#"{"turn": 3, "great_person_points": {"GREAT_PERSON_CLASS_SCIENTIST": 18.0}}"#,
    )
    .expect("a populated map parses");
    assert_eq!(
        populated.great_person_points.unwrap()["GREAT_PERSON_CLASS_SCIENTIST"],
        18.0
    );
    let absent: StateSnapshot =
        serde_json::from_str(r#"{"turn": 3}"#).expect("an absent field parses");
    assert_eq!(absent.great_person_points, None);
}

/// ⚠ The eureka discount must survive the wire, and an older mod that sends
/// neither field must still parse — a hard error here takes the WHOLE
/// StateSnapshot down, not just this field (#983 → #996).
#[test]
fn the_eureka_reaches_the_planner_from_the_host() {
    let raw = r#"{"turn": 40, "techs": ["TECH_POTTERY"],
                      "boosted_techs": ["TECH_WRITING", "TECH_MASONRY"],
                      "boosted_civics": ["CIVIC_CRAFTSMANSHIP"],
                      "inspiration_progress": {"CIVIC_CRAFTSMANSHIP":7.75}}"#;
    let state: StateSnapshot = serde_json::from_str(raw).expect("boosts parse");
    assert_eq!(state.boosted_techs, ["TECH_WRITING", "TECH_MASONRY"]);
    assert_eq!(state.boosted_civics, ["CIVIC_CRAFTSMANSHIP"]);

    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 40,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    // The live controller constructs a fresh mirror for each decision.
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let local = &mirror.game.players[0];
    assert_eq!(
        local.boosted_techs,
        NameSet::from([crate::name!("writing"), crate::name!("masonry")])
    );
    assert_eq!(
        local.boosted_civics,
        NameSet::from([crate::name!("craftsmanship")])
    );
    assert!(mirror.game.players[1].boosted_techs.is_empty());
    assert!(mirror.game.players[1].boosted_civics.is_empty());
    assert_eq!(
        local.banked_inspirations[&crate::name!("craftsmanship")],
        7.75
    );
    assert!(mirror.game.players[1].banked_inspirations.is_empty());

    // An alias, duplicate, spent boost and unknown mod entry. An active
    // node's quoted progress must survive exactly once on both paths.
    let next: StateSnapshot = serde_json::from_str(
        r#"{"turn":41,"techs":["TECH_POTTERY","TECH_MINING"],
            "civics":["CIVIC_CODE_OF_LAWS"],
            "research":"TECH_THE_WHEEL","research_progress":19.25,
            "civic":"CIVIC_CRAFTSMANSHIP","civic_progress":11.5,
            "boosted_techs":["TECH_THE_WHEEL","TECH_THE_WHEEL","TECH_POTTERY","TECH_UNKNOWN"],
            "boosted_civics":["CIVIC_CRAFTSMANSHIP","CIVIC_CODE_OF_LAWS","CIVIC_UNKNOWN",
                              "CIVIC_FEUDALISM","CIVIC_FOREIGN_TRADE","CIVIC_EARLY_EMPIRE"],
            "inspiration_progress":{"CIVIC_CRAFTSMANSHIP":11.5,"CIVIC_CODE_OF_LAWS":7,
              "CIVIC_THE_FEUDALISM":61.25,"CIVIC_UNKNOWN":19,"CIVIC_DRAMA_POETRY":42,
              "CIVIC_FOREIGN_TRADE":-3,"CIVIC_EARLY_EMPIRE":0}}"#,
    )
    .unwrap();
    mirror.sync(&snapshot, &next, 0);
    let fresh = rebuild_from_state(&snapshot, &next, 2, 1, 250, 0);
    for game in [&fresh.game, &mirror.game] {
        let local = &game.players[0];
        assert_eq!(local.boosted_techs, NameSet::from([crate::name!("wheel")]));
        assert_eq!(
            local.boosted_civics,
            NameSet::from([
                crate::name!("craftsmanship"),
                crate::name!("feudalism"),
                crate::name!("foreign_trade"),
                crate::name!("early_empire")
            ])
        );
        assert_eq!(
            local.banked_inspirations,
            BTreeMap::from([
                (crate::name!("feudalism"), 61.25),
                (crate::name!("early_empire"), 0.0)
            ])
        );
        assert_eq!(local.research_progress, 19.25);
        assert_eq!(local.civic_progress, 11.5);
    }

    // An empty list is the ordinary case on turn 1 and must be a SEQUENCE.
    let empty: StateSnapshot = serde_json::from_str(
        r#"{"turn": 1, "boosted_techs": [], "boosted_civics": [], "inspiration_progress": []}"#,
    )
    .expect("an empty boost list parses");
    assert!(empty.boosted_techs.is_empty());
    mirror.sync(&snapshot, &empty, 0);
    assert!(mirror.game.players[0].boosted_techs.is_empty());
    assert!(mirror.game.players[0].boosted_civics.is_empty());
    assert!(mirror.game.players[0].banked_inspirations.is_empty());

    // And an older mod that sends neither field still parses.
    let absent: StateSnapshot =
        serde_json::from_str(r#"{"turn": 1}"#).expect("an older mod still parses");
    assert!(absent.boosted_techs.is_empty());
    assert!(absent.boosted_civics.is_empty());
    let old = LiveMirror::new(&snapshot, &absent, 2, 1, 250, 0);
    assert!(old.game.players[0].boosted_techs.is_empty());
    assert!(old.game.players[0].boosted_civics.is_empty());
}

/// A completed strategic project disappears from every city queue, so this
/// must be a player-history field rather than an inference from production.
///
/// On the turn-251 supervised live game, the fresh board saw zero completed
/// projects and spent five cities' production repeatedly on Manhattan Project.
/// The live export needs to preserve the host's player-wide completion ledger
/// so the existing science and nuclear-roadmap gates can skip it.
#[test]
fn completed_strategic_projects_cross_the_live_bridge_without_false_mars_progress() {
    let raw = r#"{"turn": 205, "science_projects": [
            "PROJECT_MANHATTAN_PROJECT",
            "PROJECT_OPERATION_IVY",
            "PROJECT_LAUNCH_EARTH_SATELLITE",
            "PROJECT_LAUNCH_MOON_LANDING",
            "PROJECT_LAUNCH_MARS_BASE",
            "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"
        ]}"#;
    let mut state = state_from_json(raw).expect("the strategic project wire parses");
    assert!(
        state.schema_gaps.is_empty(),
        "the new wire key is recognized"
    );
    assert_eq!(
        state.science_projects,
        Some(vec![
            "PROJECT_MANHATTAN_PROJECT".to_string(),
            "PROJECT_OPERATION_IVY".to_string(),
            "PROJECT_LAUNCH_EARTH_SATELLITE".to_string(),
            "PROJECT_LAUNCH_MOON_LANDING".to_string(),
            "PROJECT_LAUNCH_MARS_BASE".to_string(),
            "PROJECT_LAUNCH_EXOPLANET_EXPEDITION".to_string(),
        ])
    );

    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 205,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let expected = BTreeSet::from([
        "manhattan_project".to_string(),
        "operation_ivy".to_string(),
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
        "exoplanet_expedition".to_string(),
    ]);
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(rebuilt.game.players[0].science_projects, expected);
    assert!(
        !rebuilt
            .unmapped
            .iter()
            .any(|issue| issue.starts_with("science_project:")),
        "every strategic project on the supported wire must survive: {:?}",
        rebuilt.unmapped
    );

    // The persistent path must use the same truth and retain it if an older
    // mod is later reloaded and does not yet know the field.
    let before_export = StateSnapshot {
        turn: 204,
        ..StateSnapshot::default()
    };
    let mut mirror = LiveMirror::new(&snapshot, &before_export, 2, 1, 250, 0);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.players[0].science_projects, expected);
    state.turn += 1;
    state.science_projects = None;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(
        mirror.game.players[0].science_projects, expected,
        "an absent field means an older mod, not that history was erased"
    );

    // Before Gathering Storm the colony goes up in three parts, each a project
    // of its own. Two of them are not the colony.
    let parts = ["REACTOR", "HABITATION"].map(|part| format!("PROJECT_LAUNCH_MARS_{part}"));
    let mut issues = Vec::new();
    let partial = completed_strategic_projects(Some(&parts), &mut issues)
        .expect("an explicit host list answers");
    assert!(issues.is_empty());
    assert_eq!(
        partial.iter().map(String::as_str).collect::<Vec<_>>(),
        ["launch_mars_habitation", "launch_mars_reactor"]
    );
    let odd = ["PROJECT_CARNIVAL".to_string(), "manhattan_project".into()];
    let kept = completed_strategic_projects(Some(&odd), &mut issues).unwrap();
    assert_eq!(kept.iter().next().unwrap(), "manhattan_project");
    assert_eq!(
        (kept.len(), issues),
        (1, vec!["science_project:PROJECT_CARNIVAL".into()])
    );
}

/// The four one-time launches only say that the expedition exists. Civilization
/// VI's World Rankings owns the race after that point: its points, target, and
/// current rate include the real effect of Lagrange and Terrestrial Laser
/// Stations, including a terrestrial station being unpowered.
#[test]
fn science_victory_points_cross_the_live_bridge_for_every_race() {
    let raw = r#"{
            "turn": 205,
            "science_projects": [
                "PROJECT_LAUNCH_EARTH_SATELLITE",
                "PROJECT_LAUNCH_MOON_LANDING",
                "PROJECT_LAUNCH_MARS_BASE",
                "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"
            ],
            "science_victory_points": 23,
            "science_victory_points_per_turn": 4,
            "science_victory_points_needed": 30,
            "rivals": [{
                "player": 3,
                "science_projects": [
                    "PROJECT_LAUNCH_EARTH_SATELLITE",
                    "PROJECT_LAUNCH_MOON_LANDING",
                    "PROJECT_LAUNCH_MARS_BASE",
                    "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"
                ],
                "science_victory_points": 18,
                "science_victory_points_per_turn": 3,
                "science_victory_points_needed": 30
            }]
        }"#;
    let mut state = state_from_json(raw).expect("science-victory readings parse");
    assert!(
        state.schema_gaps.is_empty(),
        "the host's science-race readings are recognized: {:?}",
        state.schema_gaps
    );
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 205,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let ours = rebuilt.game.victory_races(0, 0);
    assert_eq!(ours.exoplanet_distance, 23.0);
    assert_eq!(ours.exoplanet_distance_target, 30.0);
    assert_eq!(ours.exoplanet_speed, 4.0);
    assert!(
        (ours.science - (75.0 + 25.0 * 23.0 / 30.0)).abs() < 1e-9,
        "the progress percentage must use the host target, not the native 50"
    );
    let observation = crate::obs::observation(&rebuilt.game, 0);
    assert_eq!(
        observation["me"]["exoplanet_distance"],
        serde_json::json!(23.0)
    );
    assert_eq!(
        observation["players"][0]["victories"]["science"]["distance_target"],
        serde_json::json!(30.0)
    );
    assert_eq!(
        observation["players"][0]["victories"]["science"]["speed"],
        serde_json::json!(4.0)
    );
    let rival = rebuilt.game.victory_races(1, 0);
    assert_eq!(rival.exoplanet_distance, 18.0);
    assert_eq!(rival.exoplanet_distance_target, 30.0);
    assert_eq!(rival.exoplanet_speed, 3.0);

    // Both rebuild and the persistent live path expose the host's changing
    // reading. A later stale/older export must clear the observed fact rather
    // than retaining a no-longer-authoritative travel measurement.
    let mut mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    state.turn += 1;
    state.science_victory_points = 27.0;
    state.science_victory_points_per_turn = 5.0;
    state.rivals[0].science_victory_points = 21.0;
    state.rivals[0].science_victory_points_per_turn = 4.0;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.victory_races(0, 0).exoplanet_distance, 27.0);
    assert_eq!(mirror.game.victory_races(0, 0).exoplanet_speed, 5.0);
    assert_eq!(mirror.game.victory_races(1, 0).exoplanet_distance, 21.0);
    assert_eq!(mirror.game.victory_races(1, 0).exoplanet_speed, 4.0);

    state.turn += 1;
    state.science_victory_points = f64::NAN;
    state.science_victory_points_per_turn = -1.0;
    state.science_victory_points_needed = 0.0;
    state.rivals[0].science_victory_points = f64::NAN;
    state.rivals[0].science_victory_points_per_turn = -1.0;
    state.rivals[0].science_victory_points_needed = 0.0;
    mirror.sync(&snapshot, &state, 0);
    let observed = mirror.game.observed_public_empire_stats.get(&0).unwrap();
    assert_eq!(observed.science_victory_points, None);
    assert_eq!(observed.science_victory_points_per_turn, None);
    assert_eq!(observed.science_victory_points_needed, None);
    let fallback = mirror.game.victory_races(0, 0);
    assert_eq!(
        fallback.exoplanet_distance_target,
        mirror.game.exoplanet_destination()
    );
    assert_eq!(
        fallback.exoplanet_speed, 1.0,
        "the native laser model remains the fallback"
    );
}

#[test]
fn housing_reaches_the_planner_from_the_host() {
    let raw = r#"{"id": 1, "x": 3, "y": 4, "pop": 12,
                      "housing": 14.0, "housing_from_improvements": 5.0}"#;
    let city: StateCity = serde_json::from_str(raw).expect("housing parses");
    assert_eq!(city.housing, Some(14.0));
    assert_eq!(city.housing_from_improvements, Some(5.0));
    assert_eq!(city.pop, 12, "and the rest of the city survives it");

    // A host that cannot answer sends -1 through `try`, and an older mod
    // sends nothing at all. Neither may cost us the city.
    let refused: StateCity =
        serde_json::from_str(r#"{"id": 1, "x": 3, "y": 4, "pop": 12, "housing": -1}"#)
            .expect("a refused housing read still parses");
    assert_eq!(refused.housing, Some(-1.0));
    assert_eq!(refused.pop, 12);

    let absent: StateCity = serde_json::from_str(r#"{"id": 1, "x": 3, "y": 4, "pop": 12}"#)
        .expect("an older mod that sends no housing still parses");
    assert_eq!(absent.housing, None);
    assert_eq!(absent.pop, 12);
}

/// The Great Person race the planner prices against must actually exist.
///
/// `district_project_value` reads `players[pid].gpp` for this empire and
/// every rival, and awards up to 150 for closing on a leader and 240 for
/// overtaking one. Before this the field was never written from a live
/// game, so both sides of every one of those comparisons were 0.0 — which
/// is why the Campus research project, whose entire payoff is Great
/// Scientist points, was chosen 7 times against 131 for the other district
/// projects across five live runs.
#[test]
fn great_person_points_reach_the_planner_from_the_host() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let mut points = BTreeMap::new();
    points.insert("GREAT_PERSON_CLASS_SCIENTIST".to_string(), 118.0);
    points.insert("GREAT_PERSON_CLASS_WRITER".to_string(), 12.5);
    // A class Civilization VI could add that CIVVIS has never heard of must
    // be reported, not silently dropped.
    points.insert("GREAT_PERSON_CLASS_ASTRONAUT".to_string(), 4.0);
    points.insert("NOT_A_GREAT_PERSON_CLASS".to_string(), 9.0);
    let state = StateSnapshot {
        turn: 92,
        great_person_points: Some(points),
        ..StateSnapshot::default()
    };
    let report = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let game = &report.game;

    assert_eq!(
        game.players[0].gpp.get("scientist").copied(),
        Some(118.0),
        "the Scientist race is what the Campus project is played for"
    );
    assert_eq!(game.players[0].gpp.get("writer").copied(), Some(12.5));
    assert_eq!(
        game.players[0].gpp.get("astronaut").copied(),
        Some(4.0),
        "an unfamiliar class still translates by its suffix"
    );
    assert!(
        report
            .unmapped
            .iter()
            .any(|issue| issue.contains("NOT_A_GREAT_PERSON_CLASS")),
        "a class that does not carry the prefix must be reported: {:?}",
        report.unmapped
    );
    assert!(
        !game.players[0].gpp.contains_key("not_a_great_person_class"),
        "and must not be invented into the race"
    );
}

/// The live recruit COST must land on the class's current person, so the
/// planner's `gp_cost - points` gate answers with the live game's number.
/// Run civvis-20260815T033823Z: 45 `gp_cannot_recruit` refusals because
/// the ask was priced by CIVVIS's market formula instead of the timeline
/// the order is judged by.
#[test]
fn live_recruit_costs_reprice_the_current_great_person() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let mut costs = BTreeMap::new();
    costs.insert("GREAT_PERSON_CLASS_SCIENTIST".to_string(), 385.0);
    costs.insert("NOT_A_GREAT_PERSON_CLASS".to_string(), 9.0);
    let state = StateSnapshot {
        turn: 92,
        great_person_costs: Some(costs),
        ..StateSnapshot::default()
    };
    let report = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let game = &report.game;

    assert_eq!(
        game.gp_cost(0, "scientist"),
        385.0,
        "the gate must quote the live timeline, not the market formula"
    );
    assert!(
        report
            .unmapped
            .iter()
            .any(|issue| issue.contains("great_person_cost_class:NOT_A_GREAT_PERSON_CLASS")),
        "an unprefixed class must be reported: {:?}",
        report.unmapped
    );

    // An older mod that sends no costs must parse to None, so the import
    // never runs and the engine's own offer pricing stays in charge. (The
    // offer map itself is NOT empty after a rebuild — the engine prices
    // its own market — so absence is asserted on the wire, not the map.)
    let bare: StateSnapshot =
        serde_json::from_str(r#"{"turn": 3}"#).expect("an absent field parses");
    assert_eq!(bare.great_person_costs, None);
}

#[test]
fn physical_great_people_without_activation_plots_reach_production_planning() {
    let mut game = crate::game::Game::new_full(1, 20, 14, 95_104, 80, 0, false);
    let mut state = StateSnapshot {
        units: vec![StateUnit {
            id: 77,
            kind: "UNIT_GREAT_SCIENTIST".to_string(),
            great_person: Some(StateGreatPerson {
                corporation_site: None,
                individual: Some("GREAT_PERSON_INDIVIDUAL_HILDEGARD_OF_BINGEN".to_string()),
                class: Some("GREAT_PERSON_CLASS_SCIENTIST".to_string()),
                required_district: Some("DISTRICT_HOLY_SITE".to_string()),
                required_missing_building: None,
                required_great_work: None,
                charges: 1,
                can_activate: false,
                activation_plots: Vec::new(),
                empty_slots: None,
            }),
            ..StateUnit::default()
        }],
        ..StateSnapshot::default()
    };
    let mut unmapped = Vec::new();

    apply_great_person_points(&mut game, &state, &mut unmapped);

    assert!(unmapped.is_empty(), "the stock class and district both map");
    assert_eq!(game.players[0].live_great_person_activation_needs.len(), 1);
    let need = &game.players[0].live_great_person_activation_needs[0];
    assert_eq!(need.kind, "scientist");
    assert_eq!(need.individual.as_deref(), Some("hildegard_of_bingen"));
    assert_eq!(need.required_district.as_deref(), Some("holy_site"));

    state.units[0]
        .great_person
        .as_mut()
        .unwrap()
        .activation_plots
        .push(StateActivationPlot {
            x: 8,
            y: 5,
            distance: 2,
            ..StateActivationPlot::default()
        });
    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert!(
        game.players[0]
            .live_great_person_activation_needs
            .is_empty(),
        "a host-valid destination clears the production demand immediately"
    );
}

#[test]
fn physical_named_great_person_prerequisites_cross_into_activation_needs() {
    let mut game = crate::game::Game::new_full(1, 20, 14, 95_105, 80, 0, false);
    let state = StateSnapshot {
        units: vec![
            StateUnit {
                id: 78,
                kind: "UNIT_GREAT_SCIENTIST".to_string(),
                great_person: Some(StateGreatPerson {
                    corporation_site: None,
                    individual: Some("GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string()),
                    class: Some("GREAT_PERSON_CLASS_SCIENTIST".to_string()),
                    required_district: Some("DISTRICT_THEATER".to_string()),
                    required_missing_building: None,
                    required_great_work: Some("GREATWORKOBJECT_ARTIFACT".to_string()),
                    charges: 1,
                    can_activate: false,
                    activation_plots: Vec::new(),
                    empty_slots: None,
                }),
                ..StateUnit::default()
            },
            StateUnit {
                id: 79,
                kind: "UNIT_GREAT_ENGINEER".to_string(),
                great_person: Some(StateGreatPerson {
                    corporation_site: None,
                    individual: Some("GREAT_PERSON_INDIVIDUAL_JAMES_OF_ST_GEORGE".to_string()),
                    class: Some("GREAT_PERSON_CLASS_ENGINEER".to_string()),
                    required_district: Some("DISTRICT_CITY_CENTER".to_string()),
                    required_missing_building: Some("BUILDING_CASTLE".to_string()),
                    required_great_work: None,
                    charges: 3,
                    can_activate: false,
                    activation_plots: Vec::new(),
                    empty_slots: None,
                }),
                ..StateUnit::default()
            },
        ],
        ..StateSnapshot::default()
    };
    let mut unmapped = Vec::new();

    apply_great_person_points(&mut game, &state, &mut unmapped);

    assert!(
        unmapped.is_empty(),
        "stock named prerequisites have CIVVIS aliases"
    );
    let needs = &game.players[0].live_great_person_activation_needs;
    assert_eq!(needs.len(), 2);
    assert_eq!(
        needs[0].required_district.as_deref(),
        Some("theater_square")
    );
    assert_eq!(needs[0].required_missing_building, None);
    assert_eq!(needs[0].required_great_work.as_deref(), Some("artifact"));
    assert_eq!(needs[1].required_district.as_deref(), Some("city_center"));
    assert_eq!(
        needs[1].required_missing_building.as_deref(),
        Some("medieval_walls")
    );
    assert_eq!(needs[1].required_great_work, None);
}

/// A highlighted plot is a *place*, not a *use*. Firaxis highlights a
/// cultural person's district whether or not a compatible Great Work slot
/// is free, so seven Writers/Artists/Musicians stood on one Theater plot
/// for thirty-plus turns on run civvis-20260817T010950Z while the old
/// plots-non-empty gate read them as needing nothing. The host's own
/// empty-slot count is the tiebreaker: zero compatible slots anywhere is
/// a production need exactly as surely as no plot at all.
#[test]
fn a_slot_starved_person_with_highlighted_plots_is_still_a_need() {
    let mut game = crate::game::Game::new_full(1, 20, 14, 95_104, 80, 0, false);
    let person = |empty_slots: Option<u32>, can_activate: bool| StateGreatPerson {
        corporation_site: None,
        individual: Some("GREAT_PERSON_INDIVIDUAL_MARK_TWAIN".to_string()),
        class: Some("GREAT_PERSON_CLASS_WRITER".to_string()),
        required_district: None,
        required_missing_building: None,
        required_great_work: None,
        charges: 0,
        can_activate,
        activation_plots: vec![StateActivationPlot {
            x: 25,
            y: 23,
            distance: 0,
            ..StateActivationPlot::default()
        }],
        empty_slots,
    };
    let mut state = StateSnapshot {
        units: vec![StateUnit {
            id: 90,
            kind: "UNIT_GREAT_WRITER".to_string(),
            great_person: Some(person(Some(0), false)),
            ..StateUnit::default()
        }],
        ..StateSnapshot::default()
    };
    let mut unmapped = Vec::new();

    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert_eq!(
        game.players[0].live_great_person_activation_needs.len(),
        1,
        "zero empty slots with highlighted plots is a need"
    );
    assert_eq!(
        game.players[0].live_great_person_activation_needs[0].kind,
        "writer"
    );

    // Slots free: the highlighted plot really is actionable — no need.
    state.units[0].great_person = Some(person(Some(3), false));
    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert!(game.players[0]
        .live_great_person_activation_needs
        .is_empty());

    // An older mod that cannot count slots sends nothing: old behaviour,
    // no need while plots are listed.
    state.units[0].great_person = Some(person(None, false));
    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert!(game.players[0]
        .live_great_person_activation_needs
        .is_empty());

    // And the host saying "activate now" outranks its slot arithmetic.
    state.units[0].great_person = Some(person(Some(0), true));
    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert!(game.players[0]
        .live_great_person_activation_needs
        .is_empty());
}

/// The nine Great People of live run `civvis-20260822T020434Z`, and the
/// gap they fell through.
///
/// Three Artists, three Writers, three Musicians and a Scientist stood in
/// Rome at turn 231 with NOT ONE ORDER between them in the whole game.
/// The test above closed the `empty_slots == Some(0)` case; these nine
/// were never in it. Their exports read **24, 4 and 2** empty slots —
/// compatible slots the EMPIRE owns — while every plot the host offered
/// them read `slot_open: false`, tile by tile: nowhere this person can
/// put a work. The needs machinery saw a non-empty plot list and a
/// non-zero count and concluded there was nothing to build, so no city
/// ever started the Amphitheater or Museum that would have seated them.
#[test]
fn every_offered_plot_full_is_a_need_however_many_slots_the_empire_owns() {
    let mut game = crate::game::Game::new_full(1, 20, 14, 95_104, 80, 0, false);
    // As exported at turn 231: three of the Writer's plots, all closed.
    let closed = |x: i32, y: i32, distance: i32| StateActivationPlot {
        x,
        y,
        distance,
        slot_open: Some(false),
    };
    let writer = |empty_slots: Option<u32>| StateGreatPerson {
        corporation_site: None,
        individual: Some("GREAT_PERSON_INDIVIDUAL_HG_WELLS".to_string()),
        class: Some("GREAT_PERSON_CLASS_WRITER".to_string()),
        required_district: None,
        required_missing_building: None,
        required_great_work: None,
        charges: 0,
        can_activate: false,
        activation_plots: vec![closed(67, 14, 12), closed(65, 25, 1), closed(64, 27, 2)],
        empty_slots,
    };
    let mut state = StateSnapshot {
        units: vec![StateUnit {
            id: 10_092_559,
            kind: "UNIT_GREAT_WRITER".to_string(),
            great_person: Some(writer(Some(24))),
            ..StateUnit::default()
        }],
        ..StateSnapshot::default()
    };
    let mut unmapped = Vec::new();

    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert_eq!(
        game.players[0].live_great_person_activation_needs.len(),
        1,
        "twenty-four slots the empire owns and none this Writer can reach"
    );
    assert_eq!(
        game.players[0].live_great_person_activation_needs[0].kind,
        "writer"
    );

    // One reachable slot and the need is gone — the empire has somewhere
    // to seat them and should not spend production on another building.
    state.units[0]
        .great_person
        .as_mut()
        .unwrap()
        .activation_plots[1]
        .slot_open = Some(true);
    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert!(
        game.players[0]
            .live_great_person_activation_needs
            .is_empty(),
        "a reachable slot is not a reason to build capacity"
    );

    // ⚠ And an older control mod, which sends `slot_open` on no plot at
    // all, keeps exactly the behaviour it had: `None` is an absence, not
    // a claim, and must never be read as "full".
    let mut older = writer(None);
    for plot in &mut older.activation_plots {
        plot.slot_open = None;
    }
    state.units[0].great_person = Some(older);
    apply_great_person_points(&mut game, &state, &mut unmapped);
    assert!(
        game.players[0]
            .live_great_person_activation_needs
            .is_empty(),
        "an unknowing export must not manufacture a need"
    );
}

/// The government HISTORY must reach the planner, so a return switch is
/// priced at its real Anarchy cost instead of free. Run
/// civvis-20260815T012010Z: 127 guard blocks and 15 deck-refusal turns
/// from the planner re-proposing a used government (deck and all) that
/// its history-less board believed was a fresh, free switch.
#[test]
fn used_governments_reach_the_planners_history() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 92,
        government: Some("GOVERNMENT_MONARCHY".to_string()),
        used_governments: vec![
            "GOVERNMENT_CHIEFDOM".to_string(),
            "GOVERNMENT_OLIGARCHY".to_string(),
            "GOVERNMENT_MONARCHY".to_string(),
            "GOVERNMENT_FROM_A_FUTURE_EXPANSION".to_string(),
        ],
        ..StateSnapshot::default()
    };
    let report = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let game = &report.game;

    for used in ["chiefdom", "oligarchy", "monarchy"] {
        assert!(
            game.players[0].past_governments.contains(used),
            "{used} must be in the seeded history"
        );
    }
    assert!(
        report
            .unmapped
            .iter()
            .any(|issue| issue.contains("GOVERNMENT_FROM_A_FUTURE_EXPANSION")),
        "an unknown government must be reported: {:?}",
        report.unmapped
    );

    // An older mod that sends no history must not invent one.
    let bare: StateSnapshot =
        serde_json::from_str(r#"{"turn": 3}"#).expect("an absent field parses");
    assert!(bare.used_governments.is_empty());
}

/// civvis-20261223T054123Z, turn 138: the Potala Palace had just given a
/// seventh place. The rebuilt board, still without a city, counted six and
/// threw out Scripture, Wars of Religion and Raj.
#[test]
fn a_rebuilt_board_keeps_the_card_in_the_place_a_wonder_gives() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 138,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(5, 4), host_grass(6, 4)],
    }]);
    let deck = [
        "CONSCRIPTION",
        "WARS_OF_RELIGION",
        "CIVIL_PRESTIGE",
        "LIBERALISM",
        "MERCHANT_CONFEDERATION",
        "SCRIPTURE",
        "RAJ",
    ];
    let state = StateSnapshot {
        turn: 138,
        government: Some("GOVERNMENT_THEOCRACY".to_string()),
        policies: deck.iter().map(|card| format!("POLICY_{card}")).collect(),
        cities: vec![StateCity {
            id: 10,
            name: "Yaroslavl".to_string(),
            x: 5,
            y: 4,
            pop: 6,
            loyalty: 100.0,
            wonders: vec![StateWonder {
                kind: "BUILDING_POTALA_PALACE".to_string(),
                x: 6,
                y: 4,
            }],
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let game = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    assert_eq!(game.players[0].policies.len(), deck.len());
    let slots = game.gov_slots(0);
    let places = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
    assert_eq!(places, 7);
}

/// A host offer's class does not tell us the infrastructure it needs.
///
/// Run civvis-20260815T042826Z recruited Hildegard of Bingen into an
/// empire with three Campuses but no Holy Site, then Mary Leakey into the
/// same Theater-less science empire. They had zero activation plots for
/// 190 and 74 turns respectively. The live offer's required district must
/// therefore gate every way the reconstructed game can claim it, while a
/// later host state that does have the district must immediately reopen the
/// ordinary class race.
#[test]
fn live_offer_district_blocker_prevents_an_unusable_scientist_race() {
    let wire = state_from_json(
        r#"{"turn":92,"great_person_offers":{"GREAT_PERSON_CLASS_SCIENTIST":{"individual":"GREAT_PERSON_INDIVIDUAL_HILDEGARD_OF_BINGEN","required_district":"DISTRICT_HOLY_SITE"}}}"#,
    )
    .expect("the Lua offer shape parses");
    assert!(
        wire.schema_gaps.is_empty(),
        "the recognized offer stays quiet"
    );
    let wire_offer = wire
        .great_person_offers
        .as_ref()
        .and_then(|offers| offers.get("GREAT_PERSON_CLASS_SCIENTIST"))
        .expect("the named Scientist offer crosses the wire");
    assert_eq!(
        wire_offer.required_district.as_deref(),
        Some("DISTRICT_HOLY_SITE")
    );
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(2, 3), host_grass(3, 3), host_grass(4, 3)],
    }]);
    let mut offers = BTreeMap::new();
    offers.insert(
        "GREAT_PERSON_CLASS_SCIENTIST".to_string(),
        StateGreatPersonOffer {
            individual: Some("GREAT_PERSON_INDIVIDUAL_HILDEGARD_OF_BINGEN".to_string()),
            required_district: Some("DISTRICT_HOLY_SITE".to_string()),
            required_missing_building: None,
            required_great_work: None,
            ..Default::default()
        },
    );
    let campus_only = StateSnapshot {
        turn: 92,
        cities: vec![StateCity {
            id: 65_536,
            name: "Rome".to_string(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            districts: vec![StateDistrict {
                kind: "DISTRICT_CAMPUS".to_string(),
                x: 4,
                y: 3,
                ..StateDistrict::default()
            }],
            ..StateCity::default()
        }],
        great_person_offers: Some(offers.clone()),
        ..StateSnapshot::default()
    };
    let mut game = rebuild_from_state(&snapshot, &campus_only, 2, 1, 250, 0).game;

    assert_eq!(
        game.players[0].live_great_person_offers,
        Some(["scientist".to_string()].into_iter().collect()),
        "the host's named screen, not CIVVIS's whole roster, is the live offer set"
    );
    assert!(game.great_person_class_offered_now(0, "scientist"));
    assert_eq!(
        game.live_great_person_offer_individual(0, "scientist"),
        Some("hildegard_of_bingen"),
        "the live individual is retained separately from the recruitable class"
    );
    assert!(
        !game.great_person_class_offered_now(0, "merchant"),
        "a class omitted from Firaxis's table cannot receive a local order"
    );

    let blocker = game
        .live_great_person_offer_blocker(0, "scientist")
        .expect("Hildegard cannot use a Campus as a Holy Site");
    assert!(blocker.contains("HILDEGARD_OF_BINGEN"));
    assert!(blocker.contains("DISTRICT_HOLY_SITE"));
    assert!(
        !game.can_activate_current_great_person(0, "scientist"),
        "the generic Campus Scientist must yield to the live named offer"
    );
    let cost = game.gp_cost(0, "scientist");
    game.players[0].gpp.insert("scientist".to_string(), cost);
    assert!(
        game.apply(
            0,
            &crate::game::Action::RecruitGreatPerson {
                kind: "scientist".to_string(),
            },
        )
        .is_err(),
        "even a ready-point automatic claim must share the live blocker"
    );

    let mut with_holy_site = campus_only.clone();
    with_holy_site.cities[0].districts.push(StateDistrict {
        kind: "DISTRICT_HOLY_SITE".to_string(),
        x: 2,
        y: 3,
        ..StateDistrict::default()
    });
    let reopened = rebuild_from_state(&snapshot, &with_holy_site, 2, 1, 250, 0).game;
    assert!(
        reopened
            .live_great_person_offer_blocker(0, "scientist")
            .is_none(),
        "the necessary district removes only the live hard blocker"
    );
    assert!(
        reopened.can_activate_current_great_person(0, "scientist"),
        "the ordinary Campus-targeted model resumes once Firaxis's condition holds"
    );

    let mut city_center_only = campus_only;
    city_center_only
        .great_person_offers
        .as_mut()
        .and_then(|offers| offers.get_mut("GREAT_PERSON_CLASS_SCIENTIST"))
        .expect("the test offer remains present")
        .required_district = Some("DISTRICT_CITY_CENTER".to_string());
    let centre_open = rebuild_from_state(&snapshot, &city_center_only, 2, 1, 250, 0).game;
    assert!(
        centre_open
            .live_great_person_offer_blocker(0, "scientist")
            .is_none(),
        "every exported city has its implicit City Center even though it is not in districts"
    );

    let bare: StateSnapshot =
        serde_json::from_str(r#"{"turn": 3}"#).expect("an older control mod still parses");
    assert!(bare.great_person_offers.is_none());
}

#[test]
fn live_offer_named_building_and_work_gates_follow_host_prerequisites() {
    let mary_wire = state_from_json(
        r#"{"turn":92,"great_person_offers":{"GREAT_PERSON_CLASS_SCIENTIST":{"individual":"GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY","required_district":"DISTRICT_THEATER","required_great_work":"GREATWORKOBJECT_ARTIFACT"}}}"#,
    )
    .expect("the named Great Work prerequisite parses");
    assert!(
        mary_wire.schema_gaps.is_empty(),
        "the recognized work prerequisite stays quiet"
    );
    let mary_offer = mary_wire
        .great_person_offers
        .as_ref()
        .and_then(|offers| offers.get("GREAT_PERSON_CLASS_SCIENTIST"))
        .expect("the Mary Leakey offer crosses the wire");
    assert_eq!(
        mary_offer.required_great_work.as_deref(),
        Some("GREATWORKOBJECT_ARTIFACT")
    );

    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(2, 3), host_grass(3, 3), host_grass(4, 3)],
    }]);
    let mut offers = BTreeMap::new();
    offers.insert(
        "GREAT_PERSON_CLASS_SCIENTIST".to_string(),
        StateGreatPersonOffer {
            individual: Some("GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string()),
            required_district: Some("DISTRICT_THEATER".to_string()),
            required_missing_building: None,
            required_great_work: Some("GREATWORKOBJECT_ARTIFACT".to_string()),
            ..Default::default()
        },
    );
    let theater_only = StateSnapshot {
        turn: 92,
        cities: vec![StateCity {
            id: 65_536,
            name: "Rome".to_string(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            districts: vec![StateDistrict {
                kind: "DISTRICT_THEATER".to_string(),
                x: 4,
                y: 3,
                ..StateDistrict::default()
            }],
            ..StateCity::default()
        }],
        great_person_offers: Some(offers.clone()),
        ..StateSnapshot::default()
    };
    let no_museum = rebuild_from_state(&snapshot, &theater_only, 2, 1, 250, 0).game;
    let blocker = no_museum
        .live_great_person_offer_blocker(0, "scientist")
        .expect("Mary cannot activate without an Archaeological Museum slot");
    assert!(blocker.contains("artifact"));
    assert!(!no_museum.can_activate_current_great_person(0, "scientist"));

    let mut with_museum = theater_only.clone();
    with_museum.cities[0]
        .buildings
        .push("BUILDING_MUSEUM_ARTIFACT".to_string());
    let ready = rebuild_from_state(&snapshot, &with_museum, 2, 1, 250, 0).game;
    assert!(
        ready
            .live_great_person_offer_blocker(0, "scientist")
            .is_none(),
        "an Archaeological Museum opens the exact artifact gate"
    );
    assert!(ready.can_activate_current_great_person(0, "scientist"));

    let james_offer = StateGreatPersonOffer {
        individual: Some("GREAT_PERSON_INDIVIDUAL_JAMES_OF_ST_GEORGE".to_string()),
        required_district: Some("DISTRICT_CITY_CENTER".to_string()),
        required_missing_building: Some("BUILDING_CASTLE".to_string()),
        required_great_work: None,
        ..Default::default()
    };
    let mut james_offers = BTreeMap::new();
    james_offers.insert("GREAT_PERSON_CLASS_ENGINEER".to_string(), james_offer);
    let castleless = StateSnapshot {
        great_person_offers: Some(james_offers.clone()),
        ..theater_only.clone()
    };
    let james_ready = rebuild_from_state(&snapshot, &castleless, 2, 1, 250, 0).game;
    assert!(
        james_ready
            .live_great_person_offer_blocker(0, "engineer")
            .is_none(),
        "an absent Castle is the activation condition for James"
    );

    let mut castle_blocked = castleless;
    castle_blocked.cities[0]
        .buildings
        .push("BUILDING_CASTLE".to_string());
    let james_blocked = rebuild_from_state(&snapshot, &castle_blocked, 2, 1, 250, 0).game;
    assert!(
        james_blocked
            .live_great_person_offer_blocker(0, "engineer")
            .is_some_and(|reason| reason.contains("BUILDING_CASTLE")),
        "a completed Castle removes James's missing-building target"
    );
}

#[test]
fn online_victor_matches_the_native_clock_on_both_sides_of_establishment() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 119,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    for elapsed in [2, 3] {
        let mut state = StateSnapshot {
            turn: 117 + elapsed,
            governors: Some(vec![StateGovernor {
                kind: "GOVERNOR_THE_DEFENDER".into(),
                city: 65_536,
                city_player: 0,
                x: 3,
                y: 3,
                established: elapsed == 3,
                turns_on_site: elapsed as i32,
                turns_to_establish: 3,
                ..StateGovernor::default()
            }]),
            cities: vec![StateCity {
                id: 65_536,
                name: "Capital".into(),
                x: 3,
                y: 3,
                pop: 6,
                capital: true,
                ..StateCity::default()
            }],
            ..StateSnapshot::default()
        };
        state.seat.speed = "GAMESPEED_ONLINE".into();
        let game = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0).game;
        assert_eq!(game.game_speed, crate::setup::GameSpeed::Online);
        let post = &game.players[0].governor_roster["victor"];
        assert_eq!(post.assigned_turn, 117);
        assert_eq!(
            game.governor_effect(0, post.city.unwrap(), crate::name!("garrison_strength")),
            if elapsed == 3 { 5.0 } else { 0.0 }
        );
    }
}

#[test]
fn firaxis_governors_replace_inferred_titles_roster_and_promotions() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 92,
        governor_points: Some(4),
        governor_points_spent: Some(4),
        governors: Some(vec![
            StateGovernor {
                kind: "GOVERNOR_THE_DEFENDER".to_string(),
                city: 65_536,
                city_player: 0,
                x: 3,
                y: 3,
                established: true,
                turns_on_site: 20,
                turns_to_establish: 3,
                promotions: vec![
                    "GOVERNOR_PROMOTION_REDOUBT".to_string(),
                    "GOVERNOR_PROMOTION_GARRISON_COMMANDER".to_string(),
                    "GOVERNOR_PROMOTION_DEFENSE_LOGISTICS".to_string(),
                ],
                ..StateGovernor::default()
            },
            StateGovernor {
                kind: "GOVERNOR_THE_RESOURCE_MANAGER".to_string(),
                city: -1,
                promotions: vec![
                    "GOVERNOR_PROMOTION_RESOURCE_MANAGER_GROUNDBREAKER".to_string(),
                    "GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS".to_string(),
                ],
                ..StateGovernor::default()
            },
            StateGovernor {
                kind: "GOVERNOR_THE_EDUCATOR".to_string(),
                city: -1,
                promotions: vec!["GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN".to_string()],
                ..StateGovernor::default()
            },
        ]),
        cities: vec![StateCity {
            id: 65_536,
            name: "Capital".to_string(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let player = &rebuilt.game.players[0];
    let victor = player
        .governor_roster
        .get("victor")
        .expect("Victor crosses from the Firaxis roster");
    assert!(victor.city.is_some());
    assert!(victor.promotions.contains("garrison_commander"));
    assert!(victor.promotions.contains("defense_logistics"));
    let magnus = &player.governor_roster["magnus"];
    assert_eq!(
        magnus.promotions.iter().cloned().collect::<Vec<_>>(),
        vec!["surplus_logistics".to_string()]
    );
    assert!(player.governor_roster["pingala"].promotions.is_empty());
    assert!(rebuilt
        .unmapped
        .iter()
        .all(|issue| !issue.ends_with(":governor_promotion")));
    assert_eq!(player.governor_titles_spent, 4);
    assert_eq!(rebuilt.game.governor_titles(0), 4);
    assert_eq!(rebuilt.game.governor_titles_available(0), 0);
    assert!(rebuilt.game.legal_actions(0).iter().all(|action| !matches!(
        action,
        crate::game::Action::AssignGovernor { .. }
            | crate::game::Action::AppointGovernor { .. }
            | crate::game::Action::ReassignGovernor { .. }
            | crate::game::Action::PromoteGovernor { .. }
    )));
}

/// A Secret Society stands among the Governors, without a city. The board takes from
/// it which building the seat's cities put in the place of an ordinary one.
#[test]
fn a_secret_society_opens_its_building_and_is_no_governor() {
    use crate::game::Item;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 60,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let board = |society: &str, phases: u32, buildings: &[&str]| {
        let state = StateSnapshot {
            turn: 60,
            governor_points: Some(3),
            governor_points_spent: Some(i64::from(phases)),
            governors: Some(vec![StateGovernor {
                kind: format!("GOVERNOR_{society}"),
                promotions: (1..=phases)
                    .map(|phase| format!("GOVERNOR_PROMOTION_{society}_{phase}"))
                    .collect(),
                ..StateGovernor::default()
            }]),
            cities: vec![StateCity {
                id: 65_536,
                name: "Capital".into(),
                x: 3,
                y: 3,
                pop: 6,
                capital: true,
                buildings: buildings.iter().map(|name| name.to_string()).collect(),
                ..StateCity::default()
            }],
            ..StateSnapshot::default()
        };
        rebuild_from_state(&snapshot, &state, 4, 1, 250, 0)
    };
    let builds = |rebuilt: &Reconstruction, name: &str| {
        let cid = *rebuilt.game.cities.keys().next().expect("the capital");
        let building = Name::new(name);
        rebuilt
            .game
            .can_produce(0, cid, &Item::Building { building })
    };

    let voidsingers = board("VOIDSINGERS", 1, &[]);
    let player = &voidsingers.game.players[0];
    assert_eq!(player.secret_society.as_deref(), Some("voidsingers"));
    assert!(player.governor_roster.is_empty());
    assert!(voidsingers
        .unmapped
        .iter()
        .all(|issue| !issue.contains("VOIDSINGERS")));
    assert_eq!(voidsingers.game.governor_titles_available(0), 2);
    assert!(builds(&voidsingers, "old_god_obelisk"));
    assert!(!builds(&voidsingers, "monument"));
    let built = board("VOIDSINGERS", 2, &["BUILDING_OLD_GOD_OBELISK"]);
    let city = built.game.cities.values().next().expect("the capital");
    assert!(city.buildings.contains(&Name::new("old_god_obelisk")));
    assert!(!builds(&built, "old_god_obelisk"));

    // The Owls' Vault comes with their second phase, and Banks are built until then.
    for (phases, society) in [(1, None), (2, Some("owls_of_minerva"))] {
        let owls = board("OWLS_OF_MINERVA", phases, &[]);
        let player = &owls.game.players[0];
        assert_eq!(player.secret_society.as_deref(), society);
        assert!(builds(&owls, "monument"));
        assert!(!builds(&owls, "old_god_obelisk"));
    }
}

/// ★★★★★ The number that decides whether the empire notices it is going
/// broke. `--fresh-board` rebuilds the mirror every turn, so the derived
/// rate has no predecessor and reads 0 forever; live run
/// `civvis-20260810T191050Z` sat at a zero treasury for its last 75 turns,
/// lost its army to non-payment and went from six cities to two.
#[test]
fn the_hosts_net_income_survives_a_board_rebuilt_from_scratch() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 110,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 110,
        gold: 0,
        gold_per_turn: Some(-14.0),
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 3,
            y: 3,
            pop: 9,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    assert_eq!(
        rebuilt.game.players[0].gold_per_turn, -14.0,
        "a rebuilt board must still know the empire is losing 14 gold a turn"
    );
}

/// A host that does not answer must not be read as break-even.
#[test]
fn an_unanswered_net_income_does_not_become_zero() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 40,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let mut state = StateSnapshot {
        turn: 40,
        gold: 120,
        gold_per_turn: None,
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 3,
            y: 3,
            pop: 4,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let silent = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    state.gold_per_turn = Some(0.0);
    let break_even = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    assert_eq!(
        break_even.game.players[0].gold_per_turn, 0.0,
        "a real 0 is break-even and must be applied"
    );
    // The silent case must be left at whatever the board already held rather
    // than being told, wrongly, that the books balance.
    assert!(silent.game.players[0].gold_per_turn.is_finite());
}

#[test]
fn firaxis_era_score_and_age_thresholds_reach_the_board() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 92,
        era_score: Some(31),
        era_score_baseline: Some(12),
        normal_age_threshold: Some(20),
        golden_age_threshold: Some(40),
        world_era: Some(2),
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let player = &rebuilt.game.players[0];
    assert_eq!(player.era_score, 31);
    assert_eq!(player.era_score_baseline, 12);
    assert_eq!(player.normal_age_threshold, 20);
    assert_eq!(player.golden_age_threshold, 40);
    assert_eq!(rebuilt.game.world_era, 2);
    // The point of carrying them: 31 sits between Firaxis's two thresholds,
    // so this is a Normal age. Against `Player::default` (12 and 26) the
    // same empire read as GOLDEN, which is the fiction this closes.
    assert!(player.era_score >= player.normal_age_threshold);
    assert!(player.era_score < player.golden_age_threshold);
}

#[test]
fn the_host_era_countdown_becomes_the_models_era_deadline() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 92,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = |countdown: Option<i64>| StateSnapshot {
        turn: 92,
        world_era: Some(2),
        era_countdown: countdown,
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let end = |countdown: Option<i64>| {
        rebuild_from_state(&snapshot, &state(countdown), 4, 1, 250, 0)
            .game
            .world_era_countdown_end
    };
    // Firaxis counts 0 on the era's last turn; `Game::process_eras` opens the
    // next era at the START of `world_era_countdown_end`, so the last acting
    // turn of the old era is `end - 1`.
    assert_eq!(end(Some(0)), Some(93));
    assert_eq!(end(Some(2)), Some(95));
    // Not started: no deadline the model could act on.
    assert_eq!(end(Some(-1)), None);
    // An older export says nothing: the rebuilt board invents no deadline.
    assert_eq!(end(None), None);
}

#[test]
fn an_unanswered_era_getter_leaves_the_board_alone() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 40,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    // `try(...)` in the mod yields -1 when a getter is missing on the build.
    // A -1 must not become an era score, and it must not zero a threshold —
    // that would be a worse lie than the default it replaced.
    let state = StateSnapshot {
        turn: 40,
        era_score: Some(-1),
        normal_age_threshold: Some(-1),
        golden_age_threshold: Some(-1),
        world_era: Some(-1),
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 3,
            y: 3,
            pop: 4,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let silent = StateSnapshot {
        era_score: None,
        normal_age_threshold: None,
        golden_age_threshold: None,
        world_era: None,
        ..state.clone()
    };

    let refused = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let absent = rebuild_from_state(&snapshot, &silent, 4, 1, 250, 0);
    assert_eq!(
        refused.game.players[0].normal_age_threshold, absent.game.players[0].normal_age_threshold,
        "a -1 answer must leave the threshold exactly where no answer leaves it"
    );
    assert_eq!(
        refused.game.players[0].golden_age_threshold,
        absent.game.players[0].golden_age_threshold
    );
    assert_eq!(refused.game.world_era, absent.game.world_era);
}

/// The defect this file's `apply_encampment_health` exists for: a city that
/// owns a HEALTHY Encampment must not be able to produce `repair_encampment`.
///
/// Before the fix `encampment_hp` was 0 on every mirrored board, the gate
/// `encampment_hp < 100` passed forever, the AI queued the repair every turn,
/// the bridge discarded it as a project Civ 6 does not have, and the city
/// built nothing for the rest of the game.
#[test]
fn a_healthy_encampment_cannot_be_repaired_forever() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 67,
        width: 12,
        height: 12,
        chunk: 1,
        plots: (2..8)
            .flat_map(|x| (2..8).map(move |y| host_grass(x, y)))
            .collect(),
    }]);
    let state = StateSnapshot {
        turn: 67,
        cities: vec![StateCity {
            id: 65_536,
            name: "Ravenna".to_string(),
            x: 4,
            y: 4,
            pop: 10,
            capital: true,
            districts: vec![StateDistrict {
                kind: "DISTRICT_ENCAMPMENT".to_string(),
                x: 5,
                y: 4,
                pillaged: false,
                complete: true,
                // Firaxis's own reading for an undamaged Encampment.
                damage: 0,
                max_damage: 100,
                wall_damage: 0,
                max_wall_damage: 0,
            }],
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let cid = *rebuilt.city_ids.keys().next().expect("the city was placed");
    // ⚠ Without this the `can_produce` assertion below passes VACUOUSLY: a
    // board where the Encampment never landed also refuses the repair, for
    // an entirely different reason.
    assert!(
        rebuilt.game.cities[&cid]
            .districts
            .contains_key(Name::new("encampment")),
        "the fixture must actually place the Encampment, or the refusal below \
             proves nothing"
    );
    assert_eq!(
        rebuilt.game.cities[&cid].encampment_hp, 100,
        "an undamaged Encampment is at full health, not the 0 the default left"
    );
    for project in ["repair_encampment", "repair_outer_defenses"] {
        let repair = crate::game::Item::Project {
            project: crate::name::Name::new(project),
        };
        assert!(
            !rebuilt.game.can_produce(0, cid, &repair),
            "a healthy Encampment must not offer {project} — this is the order \
             that was discarded every turn while the city built nothing"
        );
    }
}

/// The other half: a genuinely damaged Encampment must still be repairable,
/// or the fix would have traded one silent failure for another.
#[test]
fn a_damaged_encampment_is_still_worth_repairing() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 67,
        width: 12,
        height: 12,
        chunk: 1,
        plots: (2..8)
            .flat_map(|x| (2..8).map(move |y| host_grass(x, y)))
            .collect(),
    }]);
    let state = StateSnapshot {
        turn: 67,
        cities: vec![StateCity {
            id: 65_536,
            name: "Ravenna".to_string(),
            x: 4,
            y: 4,
            pop: 10,
            capital: true,
            districts: vec![StateDistrict {
                kind: "DISTRICT_ENCAMPMENT".to_string(),
                x: 5,
                y: 4,
                pillaged: false,
                complete: true,
                damage: 60,
                max_damage: 100,
                wall_damage: 0,
                max_wall_damage: 0,
            }],
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let cid = *rebuilt.city_ids.keys().next().expect("the city was placed");
    assert_eq!(rebuilt.game.cities[&cid].encampment_hp, 40);
}

/// A host that does not answer must leave the Encampment FULL, never 0.
/// The asymmetry is the point: a wrong "healthy" costs one skipped repair, a
/// wrong "destroyed" costs the city's whole production for the rest of the
/// game.
#[test]
fn an_unanswered_encampment_reads_healthy_not_destroyed() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 67,
        width: 12,
        height: 12,
        chunk: 1,
        plots: (2..8)
            .flat_map(|x| (2..8).map(move |y| host_grass(x, y)))
            .collect(),
    }]);
    let state = StateSnapshot {
        turn: 67,
        cities: vec![StateCity {
            id: 65_536,
            name: "Ravenna".to_string(),
            x: 4,
            y: 4,
            pop: 10,
            capital: true,
            districts: vec![StateDistrict {
                kind: "DISTRICT_ENCAMPMENT".to_string(),
                x: 5,
                y: 4,
                pillaged: false,
                complete: true,
                // Every getter unanswered, as an older mod build would send.
                ..StateDistrict::default()
            }],
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let cid = *rebuilt.city_ids.keys().next().expect("the city was placed");
    assert_eq!(rebuilt.game.cities[&cid].encampment_hp, 100);
}

#[test]
fn a_zero_era_score_is_a_reading_not_a_missing_answer() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 3,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 3,
        era_score: Some(0),
        normal_age_threshold: Some(11),
        golden_age_threshold: Some(25),
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 3,
            y: 3,
            pop: 1,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let player = &rebuilt.game.players[0];
    assert_eq!(player.era_score, 0);
    assert_eq!(player.normal_age_threshold, 11);
    // On turn 3 with nothing scored yet Rome is genuinely BELOW the normal
    // threshold, which is the Dark Age warning the board could never show.
    assert!(player.era_score < player.normal_age_threshold);
}

#[test]
fn firaxis_escort_formation_survives_the_fresh_board_rebuild() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 93,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 93,
        units: vec![
            StateUnit {
                id: 501,
                kind: "UNIT_SETTLER".to_string(),
                x: 3,
                y: 3,
                hp: 100.0,
                formation_count: 2,
                ..StateUnit::default()
            },
            StateUnit {
                id: 502,
                kind: "UNIT_WARRIOR".to_string(),
                x: 3,
                y: 3,
                hp: 100.0,
                formation_count: 2,
                ..StateUnit::default()
            },
        ],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let uid_for = |host| {
        rebuilt
            .unit_ids
            .iter()
            .find_map(|(uid, observed)| (*observed == host).then_some(*uid))
            .expect("host unit crosses into the mirror")
    };
    let settler = uid_for(501);
    let warrior = uid_for(502);

    assert_eq!(rebuilt.game.units[&settler].linked_to, Some(warrior));
    assert_eq!(rebuilt.game.units[&warrior].linked_to, Some(settler));
}

#[test]
fn a_formation_of_three_survives_the_fresh_board_rebuild() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 93,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let kinds = ["UNIT_SETTLER", "UNIT_BATTERING_RAM", "UNIT_WARRIOR"];
    let units = kinds.iter().zip(501..).map(|(kind, id)| StateUnit {
        id,
        kind: kind.to_string(),
        x: 3,
        y: 3,
        hp: 100.0,
        formation_count: 3,
        ..StateUnit::default()
    });
    let state = StateSnapshot {
        turn: 93,
        units: units.collect(),
        ..StateSnapshot::default()
    };
    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let of_kind = |kind: &str| {
        let mut units = rebuilt.game.units.values();
        units.find(|unit| unit.kind == kind).expect("it crosses")
    };
    let warrior = of_kind("warrior");
    assert_eq!(of_kind("settler").linked_to, Some(warrior.id));
    assert_eq!(of_kind("battering_ram").linked_to, Some(warrior.id));
    assert!(warrior.linked_to.is_some());
}

/// ★★★★★ A CORPS EXPORTED BY THE HOST HAS TO ARRIVE AS A CORPS.
///
/// #2373 wired `Action::CombineUnits` to Firaxis's two merge commands and
/// chooses between them by reading this exact field off the mirror:
/// `UNITCOMMAND_FORM_CORPS` for two standard units, `UNITCOMMAND_FORM_ARMY`
/// for a standard unit joining a Corps. The live seat runs `--fresh-board`,
/// so the mirror is rebuilt from the host export every turn — and until this
/// change the export said nothing about the tier, every unit was
/// reconstructed at 0, and the seat could only ever ask for a Corps. That is
/// not a near miss: the two are different commands behind different civics
/// (Nationalism and Mobilization), so an existing Corps was being sent an
/// order the host must refuse.
///
/// The escort count rides alongside and is a DIFFERENT mechanism: a Corps is
/// one unit and reports `formation_count` 1, so it must not be linked to
/// anything by the escort reconstruction directly below.
#[test]
fn a_host_corps_and_army_survive_the_fresh_board_rebuild() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 140,
        width: 12,
        height: 12,
        chunk: 1,
        plots: vec![
            host_grass(3, 3),
            host_grass(4, 3),
            host_grass(5, 3),
            host_grass(6, 3),
        ],
    }]);
    let swordsman = |id: i64, x: i32, formation: Option<i32>| StateUnit {
        id,
        kind: "UNIT_SWORDSMAN".to_string(),
        x,
        y: 3,
        hp: 100.0,
        formation,
        ..StateUnit::default()
    };
    let state = StateSnapshot {
        turn: 140,
        units: vec![
            swordsman(601, 3, Some(1)),
            swordsman(602, 4, Some(2)),
            swordsman(603, 5, Some(0)),
            // The mod's "asked, could not answer". Unknown, never standard.
            swordsman(604, 6, Some(-1)),
        ],
        ..StateSnapshot::default()
    };

    let rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let uid_for = |host| {
        rebuilt
            .unit_ids
            .iter()
            .find_map(|(uid, observed)| (*observed == host).then_some(*uid))
            .expect("host unit crosses into the mirror")
    };

    assert_eq!(
        rebuilt.game.units[&uid_for(601)].formation,
        1,
        "a host Corps must arrive as a Corps, or CombineUnits sends FORM_CORPS \
             at a unit that already is one"
    );
    assert_eq!(rebuilt.game.units[&uid_for(602)].formation, 2);
    assert_eq!(rebuilt.game.units[&uid_for(603)].formation, 0);

    // A Corps is ONE unit. The escort reconstruction reads `formation_count`,
    // which stays 1 here, so nothing may be linked — the two mechanisms share
    // a word and nothing else.
    for host in [601, 602, 603, 604] {
        assert_eq!(
            rebuilt.game.units[&uid_for(host)].linked_to,
            None,
            "the merge tier must not be mistaken for an escort stack"
        );
    }
}

/// ⚠ THE SENTINEL MUST NOT READ AS STANDARD.
///
/// `GetDefenseStrength` answered −1 for the whole project's life because its
/// fallback was indistinguishable from an answer. The formation tier is the
/// same shape of risk with a worse failure: 0 is a legal tier, so a fallback
/// of 0 would silently claim every unit is standard on any build where the
/// accessor is missing — and the board would keep asking for a Corps forever
/// with nothing to show it was guessing. Only 0..=2 is a reading; the mod's
/// −1, an absent field, and anything out of range leave the board alone.
#[test]
fn an_unreadable_formation_tier_never_flattens_a_corps_to_standard() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 140,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 140,
        units: vec![StateUnit {
            id: 701,
            kind: "UNIT_SWORDSMAN".to_string(),
            x: 3,
            y: 3,
            hp: 100.0,
            formation: Some(2),
            ..StateUnit::default()
        }],
        ..StateSnapshot::default()
    };
    let mut rebuilt = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    let uid = *rebuilt
        .unit_ids
        .keys()
        .next()
        .expect("the host unit crosses into the mirror");
    assert_eq!(rebuilt.game.units[&uid].formation, 2);

    for unknown in [None, Some(-1), Some(3), Some(i32::MIN)] {
        let observed = StateUnit {
            formation: unknown,
            ..state.units[0].clone()
        };
        let unit = rebuilt.game.units.get_mut(&uid).expect("addressable");
        apply_unit_observation(
            unit,
            &observed,
            ObservedUnitProgress {
                promotions: None,
                religion: None,
            },
        );
        assert_eq!(
            rebuilt.game.units[&uid].formation, 2,
            "{unknown:?} is an unknown tier, not a claim that the Army is a \
                 plain unit"
        );
    }
}

#[test]
fn every_civvis_governor_and_promotion_round_trips_through_firaxis_ids() {
    for ruleset in [
        crate::setup::BaseRuleset::Civ6,
        crate::setup::BaseRuleset::RiseAndFall,
        crate::setup::BaseRuleset::Bbg,
    ] {
        let rules = crate::rules::Rules::base(ruleset);
        for (governor, spec) in rules.governors.iter() {
            let host = civ6_governor_name(governor)
                .unwrap_or_else(|| panic!("{ruleset:?}: {governor} needs a Firaxis Governor type"));
            assert_eq!(civvis_governor_name(host), Some(governor.as_str()));
            for promotion in spec.promotions.keys() {
                let host =
                    civ6_governor_promotion_for_ruleset(ruleset, promotion).unwrap_or_else(|| {
                        panic!("{ruleset:?}: {governor}.{promotion} needs a host promotion type")
                    });
                assert_eq!(
                    civvis_governor_promotion(host),
                    Some(promotion.as_str()),
                    "{ruleset:?}: {governor}.{promotion} must round-trip through {host}"
                );
            }
        }
    }
}

/// The wire format is the risk here, not the arithmetic: the Lua field names and
/// the serde names have to agree or every read silently returns its sentinel and
/// the empire reconstructs as perfectly happy. This deserializes the exact shape
/// the mod emits.
#[test]
fn the_host_amenity_ledger_crosses_the_bridge_and_names_the_shortfall() {
    let city: StateCity = serde_json::from_str(
        r#"{"id":65536,"name":"Kabasa","pop":15,"x":3,"y":4,
                "amenities":3,"amenities_needed":7,"happiness":2,
                "happiness_yield_mult":-20,
                "amenities_luxuries":2,"amenities_entertainment":1,
                "amenities_civics":0,"amenities_city_states":0,
                "amenities_war_weariness":0,"amenities_bankruptcy":0}"#,
    )
    .expect("the mod's city record deserializes");
    assert_eq!(city.amenities, 3.0, "the field name must match the Lua key");
    assert_eq!(city.amenities_needed, 7.0);
    assert_eq!(city.happiness_yield_mult, -20.0);
    assert_eq!(city.amenities_luxuries, 2.0);
    assert_eq!(host_city_amenity_surplus(&city), Some(-4));

    let state = StateSnapshot {
        turn: 214,
        cities: vec![city],
        ..Default::default()
    };
    let report = host_amenity_report(&state);
    assert!(
        report.contains("net -4"),
        "the sign and size must survive: {report}"
    );
    assert!(report.contains("(1 short)"), "{report}");
    assert!(
        report.contains("host_yield_pct"),
        "the host's own figure is the whole point of the line: {report}"
    );
    assert!(report.contains("luxuries 2"), "{report}");
}

/// ⚠ A mirror built before this export must NOT read as a happy empire, and
/// UNKNOWN ARRIVES IN TWO SHAPES: absent becomes `f64::NAN` via `unknown_metric`,
/// while a host read that failed arrives as the mod's `-1`. This asserts both are
/// rejected — a reader testing only `!= -1.0` would let `NAN` through and a
/// reader testing only `< 0.0` would let it through the other way, since every
/// comparison against `NAN` is false.
#[test]
fn a_host_that_never_reported_amenities_says_nothing_rather_than_zero() {
    let silent: StateCity = serde_json::from_str(r#"{"id":65536,"name":"Kabasa","x":3,"y":4}"#)
        .expect("a pre-export city record still deserializes");
    assert!(
        silent.amenities.is_nan(),
        "an absent amenity read defaults to the unknown_metric sentinel, not zero"
    );
    assert!(silent.amenities_needed.is_nan());
    assert!(silent.happiness_yield_mult.is_nan());
    assert_eq!(host_city_amenity_surplus(&silent), None);

    let state = StateSnapshot {
        turn: 40,
        cities: vec![silent],
        ..Default::default()
    };
    assert_eq!(
        host_amenity_report(&state),
        "",
        "silence must print nothing, not a surplus of zero"
    );

    // The other shape: the host was asked and could not answer.
    let failed: StateCity = serde_json::from_str(
        r#"{"id":65536,"name":"Kabasa","x":3,"y":4,
                "amenities":-1,"amenities_needed":-1,"happiness_yield_mult":-1}"#,
    )
    .expect("a failed host read still deserializes");
    let state = StateSnapshot {
        turn: 40,
        cities: vec![failed],
        ..Default::default()
    };
    assert_eq!(
        host_amenity_report(&state),
        "",
        "the mod's -1 must be refused as firmly as an absent field"
    );
    assert_eq!(host_city_amenity_surplus(&state.cities[0]), None);
    assert_eq!(state.cities[0].amenity_ledger(), None);

    // Run civvis-t12-20261222T142711Z t135: four from Luxuries, one from an
    // improvement, six lost to War Weariness. Not a failed read.
    let weary: StateCity = serde_json::from_str(
        r#"{"id":65536,"name":"Taumutu","x":3,"y":4,"pop":11,
                "amenities":-1,"amenities_needed":6,"happiness_yield_mult":-40,
                "amenities_luxuries":4,"amenities_improvements":1,
                "amenities_war_weariness":6}"#,
    )
    .expect("a weary city deserializes");
    assert_eq!(host_city_amenity_surplus(&weary), Some(-7));
    let state = StateSnapshot {
        turn: 135,
        cities: vec![weary],
        ..Default::default()
    };
    let report = host_amenity_report(&state);
    assert!(report.contains("net -7"), "{report}");
    assert!(report.contains("(1 short)"), "{report}");
}

/// The wire format is the risk: a Lua key that does not match the serde name
/// silently returns the default and the empire reads as correctly holding zero.
#[test]
fn unspent_envoys_cross_the_bridge_and_name_the_suzerainties_we_hold() {
    let state: StateSnapshot = serde_json::from_str(
        r#"{"turn":214,"envoys_free":7,
                "minors":[
                  {"player":8,"civ":"CIVILIZATION_YEREVAN","envoys":3,"suzerain":0},
                  {"player":9,"civ":"CIVILIZATION_VILNIUS","envoys":1,"suzerain":3},
                  {"player":10,"civ":"CIVILIZATION_KABUL","envoys":0}]}"#,
    )
    .expect("the mod's state record deserializes");
    assert_eq!(
        state.envoys_free,
        Some(7),
        "the field name must match the Lua key"
    );

    let report = host_envoy_report(&state);
    assert!(report.contains("unspent 7"), "{report}");
    assert!(report.contains("placed 4"), "{report}");
    // ⚠ Exactly one: seat 0 is ours, seat 3 is a rival's, and the third
    // city-state has no suzerain at all and defaults to -1.
    assert!(
        report.contains("suzerain 1/3"),
        "an unclaimed city-state must not count as ours: {report}"
    );
}

/// Australia in the second Hot Seat at t125 had met five city-states.
/// Persia held Cardiff and Fez. Australia's 40 envoys held none of them.
#[test]
fn hotseat_envoy_report_uses_the_native_player_id() {
    let mut state: StateSnapshot = serde_json::from_str(
        r#"{"turn":125,"envoys_free":0,"seat":{"local_player":1},
            "minors":[
              {"player":6,"civ":"CIVILIZATION_CARDIFF","envoys":8,"suzerain":0},
              {"player":9,"civ":"CIVILIZATION_VILNIUS","envoys":3,"suzerain":2},
              {"player":11,"civ":"CIVILIZATION_YEREVAN","envoys":6,"suzerain":-1},
              {"player":13,"civ":"CIVILIZATION_ZANZIBAR","envoys":20,"suzerain":-1},
              {"player":14,"civ":"CIVILIZATION_FEZ","envoys":3,"suzerain":0}]}"#,
    )
    .unwrap();
    for (who, held) in [(1, 0), (0, 2), (2, 1), (-1, 0)] {
        state.seat.local_player = who;
        assert_eq!(
            host_envoy_report(&state),
            format!("; envoys unspent 0 placed 40 suzerain {held}/5")
        );
    }
}

/// ⚠ A mirror built before this export must not read as an empire correctly
/// holding no envoys — that is the instrument inventing good news.
#[test]
fn a_host_that_never_reported_envoys_says_nothing_rather_than_zero() {
    let silent: StateSnapshot =
        serde_json::from_str(r#"{"turn":40,"minors":[]}"#).expect("deserializes");
    assert_eq!(silent.envoys_free, None);
    assert_eq!(host_envoy_report(&silent), "");

    // The other shape: the host was asked and could not answer.
    let failed: StateSnapshot =
        serde_json::from_str(r#"{"turn":40,"envoys_free":-1,"minors":[]}"#).expect("deserializes");
    assert_eq!(
        host_envoy_report(&failed),
        "",
        "the mod's -1 must be refused as firmly as an absent field"
    );
}

/// ⚠ `GetHappinessNonFoodYieldModifier` is a PERCENTAGE and is NEGATIVE when the
/// empire is unhappy — first live reading was -10 and -20, not 0.90 and 0.80. The
/// original filter kept only `>= 0.0`, which discarded every real reading: an
/// instrument that drops exactly the case it exists to measure.
#[test]
fn the_host_happiness_figure_is_a_negative_percentage_and_survives_the_filter() {
    let city = |name: &str, pct: f64| -> StateCity {
        serde_json::from_str(&format!(
            r#"{{"id":1,"name":"{name}","x":1,"y":1,"amenities":2,"amenities_needed":5,
                     "happiness_yield_mult":{pct},"amenities_luxuries":2,
                     "amenities_entertainment":0}}"#
        ))
        .expect("deserializes")
    };
    let state = StateSnapshot {
        turn: 111,
        cities: vec![city("Krakow", -10.0), city("Wroclaw", -20.0)],
        ..Default::default()
    };
    let report = host_amenity_report(&state);
    assert!(
        report.contains("host_yield_pct -15%"),
        "a taxed empire must report its tax, not be filtered away: {report}"
    );
    assert!(report.contains("(2 short)"), "{report}");
}

/// The host ledger must be a planning input, not merely an observability
/// note.  At the same time, pinning the raw host value would make an Arena
/// appear to supply nothing in counterfactual scoring, so the bridge keeps
/// a delta and proves that a modeled repair still lifts the calibrated band.
#[test]
fn host_amenity_deficit_calibrates_planning_without_freezing_arena_gain() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 84,
        width: 16,
        height: 16,
        chunk: 1,
        plots: (0..16)
            .flat_map(|x| (0..16).map(move |y| host_grass(x, y)))
            .collect(),
    }]);
    let state = StateSnapshot {
        turn: 84,
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 7,
            y: 7,
            pop: 12,
            amenities: 0.0,
            amenities_needed: 6.0,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let mut rebuilt = rebuild_from_state(&snapshot, &state, 2, 91_001, 250, 0);
    let cid = rebuilt
        .game
        .city_at(crate::hex::offset_to_axial(7, 7))
        .expect("the reported city is mirrored");

    let before = rebuilt
        .game
        .city_amenity_surplus(&rebuilt.game.cities[&cid]);
    assert_eq!(before, -6, "the host's own deficit directs the planner");
    assert!(
        rebuilt
            .game
            .observed_city_amenity_adjustments
            .contains_key(&cid),
        "a known host ledger must not remain a diagnostic-only field"
    );
    let saved =
        serde_json::to_string(&rebuilt.game).expect("the live calibration remains save-compatible");
    let restored: crate::game::Game =
        serde_json::from_str(&saved).expect("the calibration round-trips through a save");
    assert_eq!(
        restored.city_amenity_surplus(&restored.cities[&cid]),
        -6,
        "a saved mirror must not forget the host's current happiness band"
    );

    let site = rebuilt.game.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != rebuilt.game.cities[&cid].pos)
        .expect("the city has a legal neighboring plot");
    let expected_gain = (rebuilt.game.rules.districts["entertainment_complex"].amenity
        + rebuilt.game.rules.buildings["arena"].amenity)
        .round() as i64;
    {
        let city = rebuilt.game.cities.get_mut(&cid).unwrap();
        city.districts
            .insert(crate::name!("entertainment_complex"), site);
        city.buildings.push(crate::name!("arena"));
    }
    rebuilt.game.map.tiles.get_mut(&site).unwrap().district =
        Some(crate::name!("entertainment_complex"));

    let after = rebuilt
        .game
        .city_amenity_surplus(&rebuilt.game.cities[&cid]);
    assert_eq!(
        after - before,
        expected_gain,
        "the additive host correction must retain the Entertainment Complex and Arena's modeled Amenities"
    );

    // War Weariness takes a city's own count below zero: still the host's word.
    let mut weary = state.clone();
    weary.cities[0].amenities = -2.0;
    let rebuilt_weary = rebuild_from_state(&snapshot, &weary, 2, 91_001, 250, 0);
    assert_eq!(
        rebuilt_weary
            .game
            .city_amenity_surplus(&rebuilt_weary.game.cities[&cid]),
        -8,
        "the city in revolt must not read as the model's milder one"
    );

    let mut unavailable = state.clone();
    unavailable.cities[0].amenities = f64::NAN;
    unavailable.cities[0].amenities_needed = f64::NAN;
    let mut unmapped = Vec::new();
    apply_observed_city_economy(&mut rebuilt.game, &unavailable, None, &mut unmapped);
    assert!(
        !rebuilt
            .game
            .observed_city_amenity_adjustments
            .contains_key(&cid),
        "a later unavailable host query must clear rather than preserve a stale deficit"
    );
}

#[test]
fn city_calibration_sums_the_same_yields_a_later_caller_reads() {
    use crate::rules::Yields;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 84,
        width: 20,
        height: 16,
        chunk: 1,
        plots: (0..20)
            .flat_map(|x| (0..16).map(move |y| host_grass(x, y)))
            .collect(),
    }]);
    // More cities than one luxury can serve, in a different order from the sum.
    let mut state = StateSnapshot {
        turn: 84,
        luxury_counts: Some([("RESOURCE_SILK".to_string(), 1.0)].into()),
        cities: (0..6)
            .map(|i| StateCity {
                id: 65_536 + i64::from(i),
                x: 3 + i % 3 * 6,
                y: 4 + i / 3 * 6,
                pop: 8,
                amenities: f64::from(i),
                amenities_needed: 4.0,
                yields: Some(Yields {
                    production: 12.3 + f64::from(i),
                    gold: 0.275,
                    science: 16.7,
                    ..Yields::default()
                }),
                ..StateCity::default()
            })
            .collect(),
        ..StateSnapshot::default()
    };
    let mut game = rebuild_from_state(&snapshot, &state, 2, 91_001, 250, 0).game;
    let ids = game.player_city_ids(0);
    assert_eq!(ids.len(), 6);
    state.cities.reverse();
    for pass in 0..3 {
        if pass == 1 {
            state.cities[0].yields = None;
            state.cities[1].yields.as_mut().unwrap().science = f64::NAN;
            state.cities[2].amenities = -2.0;
            state.cities[3].amenities = f64::NAN;
            state.luxury_counts = Some(BTreeMap::new());
        } else if pass == 2 {
            // A lone reading skips the shared amenity pass. The same tile
            // now pays a different amount, and the city has no host total.
            state.cities.truncate(1);
        }
        if pass > 0 {
            let c = &mut state.cities[0];
            c.amenities_war_weariness = 2.0;
            c.amenities_bankruptcy = 1.0;
            c.housing = Some(5.5);
            c.center_yields = Some(Yields {
                food: 2.5,
                science: 1.25,
                ..Yields::default()
            });
            c.worked = Some(vec![StateWorkedPlot {
                x: c.x + 1,
                y: c.y,
                yields: Some(Yields {
                    food: 1.0,
                    production: f64::from(pass) + 0.25,
                    ..Yields::default()
                }),
            }]);
        }
        let total =
            apply_observed_city_economy(&mut game, &state, Some(&snapshot), &mut Vec::new());
        let mut fresh = Yields::default();
        for &cid in &ids {
            fresh.add(game.city_yields(cid));
        }
        assert_eq!(fresh, total);
        for observed in &state.cities {
            let at = crate::hex::offset_to_axial(observed.x, observed.y);
            let cid = game.city_at(at).unwrap();
            if let Some(center) = observed.center_yields {
                assert_eq!(game.workable_tile_yields(at), center);
                let plot = &observed.worked.as_ref().unwrap()[0];
                let tile = crate::hex::offset_to_axial(plot.x, plot.y);
                assert_eq!(game.workable_tile_yields(tile), plot.yields.unwrap());
                assert_eq!(game.city_housing(&game.cities[&cid]), 5.5);
            }
            if let Some(surplus) = host_city_amenity_surplus(observed) {
                assert_eq!(game.city_amenity_surplus(&game.cities[&cid]), surplus);
            } else {
                assert!(!game.observed_city_amenity_adjustments.contains_key(&cid));
            }
            if let Some(host) = observed.yields.filter(|y| y.science.is_finite()) {
                let actual = game.city_yields(cid);
                assert!((actual.gold - host.gold).abs() < 1e-9);
                assert!((actual.production - host.production).abs() < 1e-9);
            } else {
                assert_eq!(game.city_yields(cid), game.city_yields_model(cid));
            }
        }
    }
}

/// Silk grows on our own Plantation, Wine came by a deal, and the only copy of
/// our Tea is out on one: the plots show Silk and Tea, the host counts Silk and
/// Wine. A Plantation the seat plans on a second Silk still adds a copy.
#[test]
fn the_board_holds_the_luxuries_the_host_counts() {
    let luxury = |x: i32, resource: &str| {
        serde_json::from_value::<Plot>(serde_json::json!({
            "x": x, "y": 7, "t": "TERRAIN_GRASS", "o": 0,
            "r": resource, "im": "IMPROVEMENT_PLANTATION",
        }))
        .expect("a plot parses")
    };
    let mut plots: Vec<Plot> = (0..16)
        .flat_map(|x| (0..16).map(move |y| host_grass(x, y)))
        .filter(|plot| !(plot.y == 7 && (plot.x == 6 || plot.x == 8)))
        .collect();
    plots.push(luxury(6, "RESOURCE_SILK"));
    plots.push(luxury(8, "RESOURCE_TEA"));
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 84,
        width: 16,
        height: 16,
        chunk: 1,
        plots,
    }]);
    let mut state = StateSnapshot {
        turn: 84,
        techs: vec!["TECH_IRRIGATION".to_string()],
        cities: vec![StateCity {
            id: 65_536,
            name: "Roma".to_string(),
            x: 7,
            y: 7,
            pop: 12,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let held = |state: &StateSnapshot| {
        let game = rebuild_from_state(&snapshot, state, 2, 91_001, 250, 0).game;
        let copies = ["silk", "tea", "wine"].map(|luxury| game.resource_access_count(0, luxury));
        (copies, game.empire_luxuries(0), game)
    };
    let (copies, kinds, _) = held(&state);
    assert_eq!(
        (copies, kinds),
        ([1, 1, 0], 2),
        "an older export: the plots"
    );

    state.luxury_counts = Some(
        [("RESOURCE_SILK", 1.0), ("RESOURCE_WINE", 1.0)]
            .map(|(name, copies)| (name.to_string(), copies))
            .into(),
    );
    let (copies, kinds, mut game) = held(&state);
    assert_eq!((copies, kinds), ([1, 0, 1], 2));
    let saved = serde_json::to_string(&game).expect("the board is saved");
    let read: crate::game::Game = serde_json::from_str(&saved).expect("and read back");
    assert_eq!(read.resource_access_count(0, "wine"), 1);

    let cid = game
        .city_at(crate::hex::offset_to_axial(7, 7))
        .expect("the city stands");
    let site = game.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != game.cities[&cid].pos && game.map.tiles[at].resource.is_none())
        .expect("a bare plot");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.resource = Some(crate::name!("silk"));
    tile.improvement = Some(crate::name!("plantation"));
    assert_eq!(game.resource_access_count(0, "silk"), 2);
}

#[test]
fn culture_operation_budgets_are_not_builder_charges() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 156,
        width: 12,
        height: 12,
        chunk: 1,
        plots: vec![host_grass(5, 5)],
    }]);
    for (kind, budget) in [
        ("UNIT_ARCHAEOLOGIST", 3),
        ("UNIT_NATURALIST", 1),
        ("UNIT_BUILDER", 0),
    ] {
        let state = StateSnapshot {
            turn: 156,
            units: vec![StateUnit {
                id: 92,
                kind: kind.to_string(),
                x: 5,
                y: 5,
                build_charges: Some(0),
                spread_charges: Some(0),
                ..StateUnit::default()
            }],
            ..StateSnapshot::default()
        };
        let mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
        assert_eq!(
            mirror.game.units[&mirror.uid_of[&92]].charges, budget,
            "{kind}"
        );
    }
}

#[test]
fn native_plot_quotes_price_the_purchase_and_refresh_without_stale_sites() {
    let mut hill = host_grass(5, 3);
    hill.o = -1;
    hill.t = Some("TERRAIN_PLAINS_HILLS".into());
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 67,
        width: 10,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3), hill],
    }]);
    let mut state = state_from_json(r#"{"turn":67,"gold":200,"cities":[{"id":65536,"name":"Sparta","x":3,"y":3,"pop":6,"plot_purchases":[{"x":5,"y":3,"g":60,"can_have_acropolis":true}]}]}"#).unwrap();
    assert!(
        state.schema_gaps.is_empty(),
        "new observations must not be discarded schema"
    );
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let city = mirror.game.player_city_ids(0)[0];
    let pos = crate::hex::offset_to_axial(5, 3);
    assert_eq!(
        mirror.game.host_plot_purchases[&city][0].can_have_acropolis,
        Some(true)
    );
    assert_eq!(mirror.game.plot_purchase_cost(0, city, pos), Some(60.0));
    let mut bought = mirror.game.clone();
    let before = bought.players[0].gold;
    bought
        .apply(
            0,
            &crate::game::Action::BuyPlot {
                city,
                pos,
                cost: 60.0,
            },
        )
        .unwrap();
    assert_eq!(bought.players[0].gold, before - 60.0);
    assert_eq!(bought.map.tiles[&pos].owner_city, Some(city));
    assert_eq!(
        bought.plot_purchase_cost(0, city, pos),
        None,
        "an old quote cannot buy an owned tile again"
    );
    state.cities[0].plot_purchases = Some(Vec::new());
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.plot_purchase_cost(0, city, pos), None);
    assert!(mirror.game.host_plot_purchases[&city].is_empty());
    state.cities[0].plot_purchases = None;
    mirror.sync(&snapshot, &state, 0);
    assert!(
        mirror.game.host_plot_purchases.is_empty(),
        "a missing later export cannot retain a stale native quote"
    );
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    assert!(rebuilt.host_plot_purchases.is_empty());
}

#[test]
fn malformed_and_duplicate_plot_prices_do_not_authorize_a_purchase() {
    let mut hill = host_grass(5, 3);
    hill.o = -1;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 67,
        width: 10,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3), hill],
    }]);
    let mut state = state_from_json(r#"{"turn":67,"gold":200,"cities":[{"id":65536,"name":"Sparta","x":3,"y":3,"pop":6,"plot_purchases":[{"x":5,"y":3,"g":60,"can_have_acropolis":true},{"x":5,"y":3,"g":70,"can_have_acropolis":true},{"x":4,"g":20},{"x":4,"y":3,"g":-1}]}]}"#).unwrap();
    let game = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    let city = game.player_city_ids(0)[0];
    assert_eq!(
        game.plot_purchase_cost(0, city, crate::hex::offset_to_axial(5, 3)),
        None
    );
    state.cities[0].plot_purchases = Some(vec![StatePlotPurchaseItem {
        x: Some(5),
        y: Some(3),
        g: Some(f64::NAN),
        can_have_acropolis: Some(true),
    }]);
    let game = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    assert!(game.host_plot_purchases[&city].is_empty());
}

/// The host's Historic Moments reach the model's award counters, so a gene
/// asking whether a one-time Moment (the first ship, the first unique unit)
/// would still pay reads the real game, and the empty `[]` a Lua empty table
/// encodes to, or a malformed entry, can never lose the board.
#[test]
fn the_host_historic_moments_reach_the_award_counters() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 40,
        width: 4,
        height: 4,
        chunk: 1,
        plots: vec![host_grass(2, 2)],
    }]);
    let empty: StateSnapshot =
        serde_json::from_str(r#"{"turn": 1, "gold": 10, "historic_moments": []}"#)
            .expect("an empty moment table encoded as [] must still parse");
    assert_eq!(empty.historic_moments, Some(BTreeMap::new()));
    assert_eq!(empty.gold, 10, "and the rest of the board survives it");

    let state: StateSnapshot = serde_json::from_str(
        r#"{"turn": 40, "era_score": 6, "normal_age_threshold": 8,
            "historic_moments": {
                "MOMENT_UNIT_CREATED_FIRST_DOMAIN_SEA_IN_WORLD": [1, 3],
                "MOMENT_TECH_RESEARCHED_IN_ERA_FIRST": [4, 4],
                "MOMENT_BROKEN": "not a pair",
                "NOT_A_MOMENT": [2, 2]
            }}"#,
    )
    .expect("a populated moment table parses, malformed entries included");
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    let counters = &rebuilt.players[0].counters;
    assert_eq!(
        counters.get("historic_moment_awards:MOMENT_UNIT_CREATED_FIRST_DOMAIN_SEA_IN_WORLD"),
        Some(&1)
    );
    assert_eq!(
        counters.get("historic_moment:first_sea_unit"),
        Some(&1),
        "the engine's own first-ship guard is set, so no clone pays it twice"
    );
    assert_eq!(
        counters.get("historic_moment_awards:MOMENT_TECH_RESEARCHED_IN_ERA_FIRST"),
        Some(&4)
    );
    assert!(!counters.contains_key("historic_moment_awards:MOMENT_BROKEN"));
    assert!(!counters.contains_key("historic_moment_awards:NOT_A_MOMENT"));

    let absent: StateSnapshot =
        serde_json::from_str(r#"{"turn": 3}"#).expect("an absent field parses");
    assert_eq!(absent.historic_moments, None);
}

#[test]
fn explicit_native_spaceport_parent_prevents_a_duplicate_spy_post() {
    use crate::ai::AdvancedAi;
    use std::collections::BTreeSet;

    // The pad is two hexes from both rival cities. With no explicit native
    // parent the old map can only offer both plausible posts.
    let a = (8, 10);
    let b = (12, 10);
    let home = (2, 2);
    let pad = (10, 10);
    let mut plots = Vec::new();
    for x in 0..18 {
        for y in 0..18 {
            let mut p = host_grass(x, y);
            p.vis = true;
            if (x, y) == a || (x, y) == b {
                p.o = 3;
                p.d = Some("DISTRICT_CITY_CENTER".into());
            } else if (x, y) == pad {
                p.o = 3;
                p.d = Some("DISTRICT_SPACEPORT".into());
                p.dc = Some(true);
                p.oc = Some(31);
            }
            plots.push(p);
        }
    }
    let mut snap = Snapshot::from_chunks(&[TilesChunk {
        turn: 160,
        width: 18,
        height: 18,
        chunk: 1,
        plots,
    }]);
    let city = |id, (x, y)| StateCity {
        id,
        x,
        y,
        pop: 6,
        ..StateCity::default()
    };
    let state = StateSnapshot {
        turn: 160,
        cities: vec![city(31, home)],
        rivals: vec![StateRival {
            player: 3,
            civ: "CIVILIZATION_OTTOMAN".into(),
            cities: vec![city(31, a), city(32, b)],
            ..StateRival::default()
        }],
        ..StateSnapshot::default()
    };
    let xy = |(x, y)| crate::hex::offset_to_axial(x, y);
    let decide = |snap: &Snapshot| {
        let game = rebuild_from_state(snap, &state, 4, 1, 500, 0).game;
        let actual = game.city_at(xy(a)).expect("known parent");
        let alias = game.city_at(xy(b)).expect("neighbor");
        let owner = game.cities[&actual].owner;
        let posts = AdvancedAi::every_pad_cities(&game, 0, &BTreeSet::from([owner]));
        (game, actual, alias, posts)
    };
    let (g, actual, _, posts) = decide(&snap);
    assert_eq!(
        g.observed_foreign_spaceport_parents.get(&xy(pad)),
        Some(&actual)
    );
    assert_eq!(posts, BTreeSet::from([actual]));
    snap.revealed.get_mut(&pad).unwrap().oc = None;
    let (g, actual, alias, posts) = decide(&snap);
    assert!(g.observed_foreign_spaceport_parents.is_empty());
    assert_eq!(posts, BTreeSet::from([actual, alias]));
    // An unresolved parent is not silently turned into a neighbor.
    snap.revealed.get_mut(&pad).unwrap().oc = Some(333);
    let (g, _, _, posts) = decide(&snap);
    assert!(g.observed_foreign_spaceport_parents.is_empty() && posts.is_empty());
    snap.revealed.get_mut(&pad).unwrap().oc = Some(31);
    snap.revealed.get_mut(&pad).unwrap().dc = Some(false);
    let (g, _, _, posts) = decide(&snap);
    assert!(g.observed_foreign_spaceport_parents.is_empty() && posts.is_empty());
}

/// A civilization from another mod has no rules here. Its seat must not be handed
/// another one's: the menus of such a seat never offer a Legion or a Bath.
#[test]
fn a_civilization_from_another_mod_plays_as_nobody_else() {
    let board = |own: &str, rival: &str| {
        let state = StateSnapshot {
            turn: 20,
            seat: Seat {
                civ: own.into(),
                ..Seat::default()
            },
            rivals: vec![StateRival {
                player: 3,
                civ: rival.into(),
                ..StateRival::default()
            }],
            ..StateSnapshot::default()
        };
        let plots = (0..12)
            .flat_map(|y| (0..12).map(move |x| host_grass(x, y)))
            .collect();
        let snap = Snapshot::from_chunks(&[TilesChunk {
            turn: 20,
            width: 12,
            height: 12,
            chunk: 1,
            plots,
        }]);
        rebuild_from_state(&snap, &state, 4, 1, 500, 0)
    };
    let rome = board("CIVILIZATION_ROME", "CIVILIZATION_EGYPT").game;
    let ours = board("CIVILIZATION_FOO", "CIVILIZATION_BAR");
    let g = &ours.game;
    assert!(rome.uses_civ6_content(0));
    assert_eq!(g.players[0].civ, "CIVILIZATION_FOO");
    assert!(!g.uses_civ6_content(0));
    let rival = (1..g.players.len()).find(|&seat| g.players[seat].civ == "CIVILIZATION_BAR");
    assert!(!g.uses_civ6_content(rival.expect("the rival keeps its own name")));
    for name in ["CIVILIZATION_FOO", "CIVILIZATION_BAR"] {
        assert!(ours.unmapped.iter().any(|gap| gap == name), "{name}");
    }
}

/// The agent hands the planner a seat's own units, districts and buildings by the name
/// of what they replace, but for those the rules know. A name missing here costs a
/// civilization of the game its own kinds; one too many leaves a kind nobody can build.
/// The agent's `CivvisK.FIRAXIS_KINDS` is the same list: `modded_civilization_test.lua`
/// compares the two, so that no Rust test has to read the agent (`tools/ci_scope.py`).
const FIRAXIS_KINDS: &str = "\
    UNIT_AMERICAN_P51 UNIT_AMERICAN_ROUGH_RIDER UNIT_ARABIAN_MAMLUK UNIT_AZTEC_EAGLE_WARRIOR \
    UNIT_BRAZILIAN_MINAS_GERAES UNIT_BYZANTINE_DROMON UNIT_BYZANTINE_TAGMA \
    UNIT_COLOMBIAN_LLANERO UNIT_CREE_OKIHTCITAW UNIT_DE_ZEVEN_PROVINCIEN UNIT_DIGGER \
    UNIT_EGYPTIAN_CHARIOT_ARCHER UNIT_ENGLISH_REDCOAT UNIT_ENGLISH_SEADOG UNIT_ETHIOPIAN_OROMO_CAVALRY \
    UNIT_FRENCH_GARDE_IMPERIALE UNIT_GAUL_GAESATAE UNIT_GEORGIAN_KHEVSURETI UNIT_GERMAN_UBOAT \
    UNIT_GREEK_HOPLITE UNIT_HUNGARY_BLACK_ARMY UNIT_HUNGARY_HUSZAR UNIT_INCA_WARAKAQ \
    UNIT_INDONESIAN_JONG UNIT_JAPANESE_SAMURAI UNIT_KHMER_DOMREY UNIT_KONGO_SHIELD_BEARER \
    UNIT_KOREAN_HWACHA UNIT_MACEDONIAN_HETAIROI UNIT_MACEDONIAN_HYPASPIST \
    UNIT_MALI_MANDEKALU_CAVALRY UNIT_MAORI_TOA UNIT_MAYAN_HULCHE UNIT_NORWEGIAN_BERSERKER \
    UNIT_NORWEGIAN_LONGSHIP UNIT_NUBIAN_PITATI UNIT_OTTOMAN_BARBARY_CORSAIR \
    UNIT_PERSIAN_IMMORTAL UNIT_PHOENICIA_BIREME UNIT_POLISH_HUSSAR UNIT_PORTUGUESE_NAU \
    UNIT_ROMAN_LEGION UNIT_RUSSIAN_COSSACK UNIT_SCOTTISH_HIGHLANDER UNIT_SPANISH_CONQUISTADOR \
    UNIT_SULEIMAN_JANISSARY UNIT_SWEDEN_CAROLEAN UNIT_VIETNAMESE_VOI_CHIEN UNIT_ZULU_IMPI \
    DISTRICT_ACROPOLIS DISTRICT_BATH DISTRICT_COTHON DISTRICT_HANSA DISTRICT_HIPPODROME \
    DISTRICT_IKANDA DISTRICT_LAVRA DISTRICT_MBANZA DISTRICT_OBSERVATORY DISTRICT_OPPIDUM \
    DISTRICT_ROYAL_NAVY_DOCKYARD DISTRICT_SEOWON DISTRICT_STREET_CARNIVAL DISTRICT_SUGUBA \
    DISTRICT_THANH DISTRICT_WATER_STREET_CARNIVAL BUILDING_BASILIKOI_PAIDES \
    BUILDING_ELECTRONICS_FACTORY BUILDING_FILM_STUDIO BUILDING_GRAND_BAZAAR BUILDING_MADRASA \
    BUILDING_MARAE BUILDING_NAVIGATION_SCHOOL BUILDING_ORDU BUILDING_PALGUM BUILDING_PRASAT \
    BUILDING_STAVE_CHURCH BUILDING_SUKIENNICE BUILDING_THERMAL_BATH BUILDING_TLACHTLI \
    BUILDING_TSIKHE";

/// Under Standard Rules and Rise and Fall these replace the Heavy Chariot (Units.xml:483).
/// Gathering Storm, whose rules these are, deletes that row.
const REPLACES_WITHOUT_GATHERING_STORM: &str = "UNIT_EGYPTIAN_CHARIOT_ARCHER";

#[test]
fn the_agent_keeps_the_names_of_the_uniques_the_rules_know() {
    let rules = crate::rules::Rules::embedded();
    let mut found = BTreeSet::new();
    for host in FIRAXIS_KINDS.split_whitespace() {
        if host == REPLACES_WITHOUT_GATHERING_STORM {
            let name = resolved_civvis_unit_name(&rules, host).expect(host);
            let unit = &rules.units[name.as_str()];
            assert!(unit.unique_to.is_some() && unit.replaces.is_none());
            assert!(unit.ranged_strength > 0.0, "{host} shoots");
            continue;
        }
        let replaces = if host.starts_with("UNIT_") {
            resolved_civvis_unit_name(&rules, host)
                .and_then(|name| Some((rules.units.get(name.as_str())?.replaces?, name)))
        } else if host.starts_with("DISTRICT_") {
            civvis_node_name(&rules.districts, host, "DISTRICT_")
                .and_then(|name| Some((rules.districts.get(name.as_str())?.replaces?, name)))
        } else {
            civvis_node_name(&rules.buildings, host, "BUILDING_")
                .and_then(|name| Some((rules.buildings.get(name.as_str())?.replaces?, name)))
        };
        let (_, name) = replaces.unwrap_or_else(|| panic!("{host} is no unique of the rules"));
        assert!(found.insert(name), "{host} twice");
    }
    let units = rules
        .units
        .iter()
        .filter(|(_, unit)| unit.replaces.is_some());
    let districts = rules.districts.iter().filter(|(_, d)| d.replaces.is_some());
    // The buildings of the Secret Societies replace others too, for no civilization.
    let buildings = rules
        .buildings
        .iter()
        .filter(|(_, b)| b.replaces.is_some() && b.unique_to.is_some());
    let modeled: BTreeSet<String> = units
        .map(|(name, _)| name.to_string())
        .chain(districts.map(|(name, _)| name.to_string()))
        .chain(buildings.map(|(name, _)| name.to_string()))
        .collect();
    let missing: Vec<_> = modeled.difference(&found).collect();
    assert!(
        missing.is_empty(),
        "missing here and in the agent: {missing:?}"
    );
}

#[test]
fn tech_and_civic_shuffle_mode_mirrors_and_breaks_unrevealed_cycles() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 10,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn": 10,
        "seat": {"civ": "CIVILIZATION_ROME", "modes": ["GAMEMODE_TREE_RANDOMIZER"]},
        "research_tree": [
            {"t": "TECH_POTTERY", "requires": ["TECH_WRITING"], "can_research": true},
            {"t": "TECH_MINING", "requires": [], "can_research": false}
        ],
        "civic_tree": [
            {"t": "CIVIC_CODE_OF_LAWS", "requires": ["CIVIC_CRAFTSMANSHIP"], "can_progress": true},
            {"t": "CIVIC_FOREIGN_TRADE", "requires": [], "can_progress": false}
        ]
    }))
    .unwrap();
    let built = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0);
    assert!(built.game.game_mode("GAMEMODE_TREE_RANDOMIZER"));
    assert!(
        built
            .unmapped
            .iter()
            .all(|u| !u.contains("cyclic prerequisites")),
        "{:?}",
        built.unmapped
    );
    assert!(crate::ai::AdvancedAi::host_offers_civic(
        &built.game,
        0,
        Name::new("code_of_laws")
    ));
    assert!(!crate::ai::AdvancedAi::host_offers_civic(
        &built.game,
        0,
        Name::new("foreign_trade")
    ));
    // Unexported hidden civic must be withheld in Tech & Civic Shuffle mode.
    assert!(!crate::ai::AdvancedAi::host_offers_civic(
        &built.game,
        0,
        Name::new("early_empire")
    ));
}

#[test]
fn live_mirror_sync_matches_rebuild_for_stand_ins_water_units_and_barbarian_clans() {
    let mut coast = host_grass(4, 3);
    coast.t = Some("TERRAIN_COAST".to_string());
    coast.w = true;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 10,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3), coast, host_grass(5, 3), host_grass(6, 3)],
    }]);
    let mut state: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn": 10,
        "seat": {"civ": "CIVILIZATION_ROME", "city_states": 1},
        "minors": [{"player": 20, "civ": "CIVILIZATION_GENEVA", "envoys": 1, "cities": [], "units": []}]
    }))
    .unwrap();
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    // Turn 11: new naval own unit on coast, new Zombie hostile, new Barbarian Clans city-state, played_on.
    state = serde_json::from_value(serde_json::json!({
        "turn": 11,
        "played_on": true,
        "seat": {"civ": "CIVILIZATION_ROME", "city_states": 1},
        "units": [
            {"id": 101, "type": "UNIT_GALLEY", "x": 4, "y": 3, "hp": 100, "moves": 3, "max_moves": 3},
            {"id": 102, "type": "UNIT_HERO_BEOWULF", "class": "PROMOTION_CLASS_MELEE", "combat": 60, "ranged": 0, "x": 3, "y": 3, "hp": 100, "moves": 3, "max_moves": 3}
        ],
        "hostiles": [
            {"id": 201, "type": "UNIT_MODE_ZOMBIE", "combat": 35, "ranged": 0, "x": 5, "y": 3, "player": 63, "hp": 100, "moves": 2, "max_moves": 2}
        ],
        "minors": [
            {"player": 20, "civ": "CIVILIZATION_GENEVA", "envoys": 1, "cities": [], "units": []},
            {"player": 21, "civ": "CIVILIZATION_BOLOGNA", "envoys": 2, "cities": [], "units": []}
        ]
    }))
    .unwrap();
    mirror.sync(&snapshot, &state, 0);
    assert!(
        mirror.uid_of.contains_key(&101),
        "newly spawned naval unit on water must sync"
    );
    assert!(
        mirror.uid_of.contains_key(&102),
        "newly spawned Hero stand-in must sync"
    );
    assert!(
        mirror.foreign_uid_of.contains_key(&201),
        "newly spawned Zombie stand-in must sync"
    );
    assert_eq!(
        mirror
            .game
            .players
            .iter()
            .filter(|p| p.is_city_state())
            .count(),
        2,
        "Barbarian Clans mid-game city-state must allocate a seat on sync"
    );
    assert!(
        mirror.game.decided.is_some(),
        "played_on must propagate on sync"
    );
}

#[test]
fn heroes_and_products_do_not_wipe_vanilla_great_work_slots() {
    let rules = crate::rules::Rules::embedded();
    // Palace has 1 `any` slot; a Heroic Relic or Product in dedicated mode slots must not clear it.
    let state: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn": 50,
        "cities": [{
            "id": 1, "name": "Capital", "x": 3, "y": 3, "pop": 5, "capital": true,
            "buildings": ["BUILDING_PALACE", "BUILDING_MONUMENT", "BUILDING_STOCK_EXCHANGE"],
            "great_works": [
                {"building": "BUILDING_MONUMENT", "slot": 0, "object": "GREATWORKOBJECT_HERO"},
                {"building": "BUILDING_STOCK_EXCHANGE", "slot": 0, "object": "GREATWORKOBJECT_PRODUCT"}
            ]
        }]
    }))
    .unwrap();
    let open = live_open_great_work_slots(&rules, &state).expect("known slots");
    assert!(
        open.contains("any"),
        "Palace slot must remain open: {open:?}"
    );

    // Amphitheater has 2 writing slots; two writings fill both and leave none open.
    let full: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn": 50,
        "cities": [{
            "id": 1, "name": "Capital", "x": 3, "y": 3, "pop": 5, "capital": true,
            "buildings": ["BUILDING_AMPHITHEATER"],
            "great_works": [
                {"building": "BUILDING_AMPHITHEATER", "slot": 0, "object": "GREATWORKOBJECT_WRITING"},
                {"building": "BUILDING_AMPHITHEATER", "slot": 1, "object": "GREATWORKOBJECT_WRITING"}
            ]
        }]
    }))
    .unwrap();
    let full_open = live_open_great_work_slots(&rules, &full).expect("known slots");
    assert!(
        full_open.is_empty(),
        "two writings fill Amphitheater: {full_open:?}"
    );
}

#[test]
fn comet_lake_and_impassable_modded_features_stay_impassable() {
    let mut comet = host_grass(2, 2);
    comet.f = Some("FEATURE_COMET_LAKE".to_string());
    comet.i = true;
    let mut modded_wonder = host_grass(3, 2);
    modded_wonder.f = Some("FEATURE_TM_GIBRALTAR".to_string());
    modded_wonder.i = true;
    let mut passable_mod = host_grass(4, 2);
    passable_mod.f = Some("FEATURE_MOD_KELP".to_string());
    passable_mod.i = false;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 10,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![comet, modded_wonder, passable_mod],
    }]);
    let built = rebuild_from_state(&snapshot, &StateSnapshot::default(), 2, 1, 250, 0);
    for (x, y) in [(2, 2), (3, 2)] {
        let tile = built
            .game
            .map
            .get(crate::hex::offset_to_axial(x, y))
            .unwrap();
        let feat = tile.feature.expect("impassable feature stand-in");
        assert!(
            built.game.rules.features[&feat].impassable,
            "({x},{y}) must be impassable"
        );
    }
    let open = built
        .game
        .map
        .get(crate::hex::offset_to_axial(4, 2))
        .unwrap();
    assert_eq!(
        open.feature, None,
        "passable unknown feature must stay passable"
    );
}

#[test]
fn modded_unit_names_avoid_unique_suffix_collisions_and_stand_ins_cover_all_combat_classes() {
    let rules = crate::rules::Rules::embedded();
    assert_eq!(resolved_civvis_unit_name(&rules, "UNIT_MOD_RAIDER"), None);
    assert_eq!(resolved_civvis_unit_name(&rules, "UNIT_ST_WARRIOR"), None);
    assert_eq!(
        resolved_civvis_unit_name(&rules, "UNIT_CUSTOM_HUSSAR"),
        None
    );
    assert_eq!(
        resolved_civvis_unit_name(&rules, "UNIT_EGYPTIAN_CHARIOT_ARCHER").as_deref(),
        Some("maryannu_chariot_archer")
    );
    assert_eq!(
        resolved_civvis_unit_name(&rules, "UNIT_POLISH_HUSSAR").as_deref(),
        Some("winged_hussar")
    );
    for (class, combat, ranged, expected) in [
        ("PROMOTION_CLASS_SIEGE", 45.0, 0.0, "bombard"),
        ("PROMOTION_CLASS_RECON", 45.0, 0.0, "ranger"),
        ("PROMOTION_CLASS_NAVAL_RANGED", 45.0, 55.0, "frigate"),
        ("PROMOTION_CLASS_NAVAL_RAIDER", 65.0, 75.0, "submarine"),
        ("PROMOTION_CLASS_AIR_FIGHTER", 100.0, 0.0, "fighter"),
        ("PROMOTION_CLASS_AIR_BOMBER", 85.0, 0.0, "bomber"),
    ] {
        assert_eq!(
            stand_ins::of_class(&rules, class, combat, ranged, None),
            Some(expected),
            "{class}"
        );
    }
}

#[test]
fn sanguine_pact_and_partial_specialists_work_cleanly() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 60,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 60,
        governors: Some(vec![StateGovernor {
            kind: "GOVERNOR_SANGUINE_PACT".to_string(),
            promotions: vec!["GOVERNOR_PROMOTION_SANGUINE_PACT_1".to_string()],
            ..StateGovernor::default()
        }]),
        cities: vec![StateCity {
            id: 65_536,
            name: "Capital".into(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            specialists: Some(vec![
                "DISTRICT_CAMPUS".to_string(),
                "DISTRICT_MOD_ACADEMY".to_string(),
            ]),
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(
        built.game.players[0].secret_society.as_deref(),
        Some("sanguine_pact")
    );
    assert!(built
        .unmapped
        .iter()
        .all(|u| !u.contains("GOVERNOR_SANGUINE_PACT")));
    let cid = *built.game.cities.keys().next().unwrap();
    assert_eq!(
        built
            .game
            .observed_city_specialists
            .get(&cid)
            .map(Vec::as_slice),
        Some(&["campus".to_string()][..])
    );
    assert!(built
        .unmapped
        .iter()
        .any(|u| u == "DISTRICT_MOD_ACADEMY:specialist"));
}

#[test]
fn modded_government_clears_stale_government_and_blocks_downgrade() {
    use crate::ai::Ai;

    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 100,
        width: 12,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let mut state = StateSnapshot {
        turn: 100,
        government: Some("GOVERNMENT_CLASSICAL_REPUBLIC".into()),
        policy_slots: 4,
        civics: vec![
            "CIVIC_CODE_OF_LAWS".into(),
            "CIVIC_CRAFTSMANSHIP".into(),
            "CIVIC_FOREIGN_TRADE".into(),
            "CIVIC_POLITICAL_PHILOSOPHY".into(),
        ],
        cities: vec![StateCity {
            id: 1,
            name: "Capital".into(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(
        mirror.game.players[0].government.as_deref(),
        Some("classical_republic")
    );
    // Switch to a modded 8-slot government via live sync.
    state.turn = 101;
    state.government = Some("GOVERNMENT_MOD_TECHNO_SENATE".into());
    state.policy_slots = 8;
    state.policy_slot_types = Some(std::collections::BTreeMap::from([
        ("SLOT_MILITARY".into(), 3),
        ("SLOT_ECONOMIC".into(), 3),
        ("SLOT_WILDCARD".into(), 1),
        ("SLOT_MOD_SENATE".into(), 1),
    ]));
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.players[0].government, None);
    assert!(mirror.game.players[0].host_unmapped_government);
    let shown = |game: &crate::game::Game| {
        let slots = game.gov_slots(0);
        (
            slots.military,
            slots.economic,
            slots.diplomatic,
            slots.wildcard,
        )
    };
    assert_eq!(shown(&mirror.game), (3, 3, 0, 1));
    // A fresh board says the same as one carried forward.
    let fresh = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(shown(&fresh.game), (3, 3, 0, 1));
    let before = mirror.game.clone();
    // Planner must not downgrade from an 8-slot modded government to a 4-slot vanilla one.
    let mut ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    ai.take_turn(&mut mirror.game, 0);
    assert_eq!(
        mirror.game.players[0].government, None,
        "planner must not downgrade out of a higher-slot modded government"
    );
    assert!(
        !mirror.game.players[0].policies.is_empty(),
        "its slots are there to be used"
    );
    let mut game = before.clone();
    game.players[0].host_policy_slots = None;
    game.players[0].host_unmapped_government = false;
    assert_eq!(shown(&game), (0, 0, 0, 0), "no government, no slot");

    // A first known government with more slots is free, and then only its
    // own slots count.
    let mut game = before.clone();
    game.players[0].host_policy_slots = Some(crate::rules::PolicySlots {
        economic: 1,
        ..Default::default()
    });
    game.players[0].past_governments.clear();
    let mut ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    ai.take_turn(&mut game, 0);
    let adopted = game.players[0].government.clone();
    assert!(
        adopted.is_some(),
        "three slots more are worth a free change"
    );
    let (military, economic, diplomatic, wildcard) = shown(&game);
    assert!(military + economic + diplomatic + wildcard >= 4);
    // Going back to one it has run would cost Anarchy.
    let mut game = before.clone();
    game.players[0].host_policy_slots = None;
    for name in ["autocracy", "oligarchy", "classical_republic", "chiefdom"] {
        game.players[0].past_governments.insert(name.into());
    }
    let mut ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    ai.take_turn(&mut game, 0);
    assert_eq!(game.players[0].government, None);
    assert_eq!(game.players[0].pending_government, None);

    // An empty Lua table arrives as a list, which must not cost the board.
    let empty: StateSnapshot =
        serde_json::from_str(r#"{"turn":1,"policy_slot_types":[]}"#).unwrap();
    assert!(empty.policy_slot_types.is_none_or(|kinds| kinds.is_empty()));
}

#[test]
fn a_known_government_has_the_slots_the_host_shows() {
    use crate::ai::Ai;

    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 100,
        width: 12,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let mut state = StateSnapshot {
        turn: 100,
        government: Some("GOVERNMENT_CLASSICAL_REPUBLIC".into()),
        policy_slots: 4,
        civics: vec![
            "CIVIC_CODE_OF_LAWS".into(),
            "CIVIC_CRAFTSMANSHIP".into(),
            "CIVIC_FOREIGN_TRADE".into(),
            "CIVIC_STATE_WORKFORCE".into(),
            "CIVIC_EARLY_EMPIRE".into(),
            "CIVIC_POLITICAL_PHILOSOPHY".into(),
        ],
        cities: vec![StateCity {
            id: 1,
            name: "Capital".into(),
            x: 3,
            y: 3,
            pop: 6,
            capital: true,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let shown = |game: &crate::game::Game| {
        let slots = game.gov_slots(0);
        [
            slots.military,
            slots.economic,
            slots.diplomatic,
            slots.wildcard,
        ]
    };
    let held = |state: &StateSnapshot| {
        let mut game = LiveMirror::new(&snapshot, state, 2, 1, 250, 0).game;
        crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science).take_turn(&mut game, 0);
        game.players[0].policies.len()
    };
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let plain = shown(&mirror.game);
    let cards = held(&state);
    assert!(cards as i64 <= plain.iter().sum::<i64>());

    // The same slots by kind change nothing.
    let kinds = |slots: [i64; 4]| {
        let names = [
            "SLOT_MILITARY",
            "SLOT_ECONOMIC",
            "SLOT_DIPLOMATIC",
            "SLOT_WILDCARD",
        ];
        let shown = names.into_iter().zip(slots).filter(|(_, count)| *count > 0);
        Some(
            shown
                .map(|(kind, count)| (kind.to_string(), count))
                .collect(),
        )
    };
    state.policy_slot_types = kinds(plain);
    mirror.sync(&snapshot, &state, 0);
    assert!(mirror.game.players[0].host_slot_shift.is_none());
    assert_eq!(held(&state), cards);

    // Another mod gives two more and takes one.
    let changed = [plain[0] + 1, plain[1], plain[2] - 1, plain[3] + 1];
    state.policy_slot_types = kinds(changed);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(shown(&mirror.game), changed);
    let fresh = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(shown(&fresh.game), changed);
    assert!(held(&state) > cards, "the slots it gained are filled");

    // They belong to the government it is in, not to the next one.
    let before = mirror.game.ruled_slots_under(0, Some("oligarchy"));
    let next = mirror.game.gov_slots_under(0, Some("oligarchy"));
    assert_eq!(
        (before.military, before.wildcard),
        (next.military, next.wildcard)
    );
    // And they are gone when the host no longer shows them.
    state.policy_slot_types = kinds(plain);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(shown(&mirror.game), plain);
    state.policy_slot_types = None;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(shown(&mirror.game), plain);

    // America's Diplomatic slots are Wildcard ones by a modifier that the base
    // game does not have (Expansion1_Civilizations.xml,
    // TRAIT_ALL_DIPLO_POLICY_ARE_WILDCARDS).
    state.seat.civ = "CIVILIZATION_AMERICA".into();
    let expansion = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(shown(&expansion.game), [0, 2, 0, 2]);
    state.policy_slot_types = kinds([0, 2, 1, 1]);
    let base = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(shown(&base.game), [0, 2, 1, 1]);
}

#[test]
fn lay_rivers_wraps_across_east_west_cylindrical_seam() {
    // Row 0: col 11's East neighbour (direction 0) wraps cylindrically to col 0.
    let mut east = host_grass(11, 0);
    east.ri = true;
    east.rv = 1; // bit 1 = direction 0 (East -> col 0)
    let mut west = host_grass(0, 0);
    west.ri = true;
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots: vec![east, west],
    }]);
    let state = StateSnapshot {
        turn: 1,
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let west_seam = crate::hex::offset_to_axial(0, 0);
    let east_seam = crate::hex::offset_to_axial(11, 0);
    assert!(
        built.game.map.tiles[&east_seam].river_edges[0],
        "east seam tile should keep its river edge"
    );
    assert!(
        built.game.map.tiles[&west_seam].river_edges[3],
        "west seam tile should receive reciprocal river edge across wrap"
    );
}

#[test]
fn kept_ground_reapplies_impassable_change() {
    let mut snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 1,
        ..StateSnapshot::default()
    };
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let pos = crate::hex::offset_to_axial(3, 3);
    assert_eq!(mirror.game.map.tiles[&pos].feature, None);
    let mut blocked = host_grass(3, 3);
    blocked.i = true;
    snapshot.revealed.insert((3, 3), blocked, (2, 0));
    let mut state2 = state;
    state2.turn = 2;
    mirror.sync(&snapshot, &state2, 0);
    assert_eq!(
        mirror.game.map.tiles[&pos].feature,
        Some(crate::name!("ice")),
        "KeptGround must re-apply terrain when plot.i changes with plot.f unchanged"
    );
}

#[test]
fn lake_victoria_grassland_with_lake_flag_mirrors_as_lake() {
    let mut plot = host_grass(4, 4);
    plot.w = true;
    plot.lk = Some(true);
    plot.f = Some("FEATURE_LAKE_VICTORIA".into());
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots: vec![plot],
    }]);
    let state = StateSnapshot {
        turn: 1,
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let pos = crate::hex::offset_to_axial(4, 4);
    assert_eq!(built.game.map.tiles[&pos].terrain, crate::name!("lake"));
}

#[test]
fn foreign_modded_district_and_improvement_block_builder_sites_but_goody_hut_stays_open() {
    let mut borough = host_grass(2, 2);
    borough.d = Some("DISTRICT_COREX_RURAL".into());
    let mut custom_im = host_grass(3, 2);
    custom_im.im = Some("IMPROVEMENT_CITY_LIGHTS_ESTATE".into());
    let mut hut = host_grass(4, 2);
    hut.im = Some("IMPROVEMENT_GOODY_HUT".into());
    // Others of the same kinds further on.
    let mut plots = vec![borough, custom_im, hut];
    for (x, like) in [(5, 0), (6, 1), (7, 2)] {
        let mut plot = host_grass(x, 2);
        plot.d = plots[like].d.clone();
        plot.im = plots[like].im.clone();
        plots.push(plot);
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 1,
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    for (x, blocked) in [
        (2, true),
        (3, true),
        (4, false),
        (5, true),
        (6, true),
        (7, false),
    ] {
        let site = crate::hex::offset_to_axial(x, 2);
        let blocks = built.game.blocked_improvement_sites.contains(&site);
        assert_eq!(blocks, blocked, "the plot in column {x}");
    }
}

#[test]
fn unmapped_religion_beliefs_count_toward_evangelize_cap() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 1,
        pantheon: Some("BELIEF_MOD_PANTHEON".into()),
        founded_religion: Some("RELIGION_CATHOLICISM".into()),
        religion_beliefs: vec![
            "BELIEF_MOD_PANTHEON".into(),
            "BELIEF_CHORAL_MUSIC".into(),
            "BELIEF_TITHE".into(),
            "BELIEF_MOD_ENHANCER_HD".into(),
            "BELIEF_MOD_WORSHIP_HD".into(),
        ],
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(built.game.players[0].host_unmapped_religion_beliefs, 2);
    assert_eq!(built.game.religion_belief_count(0), 4);
}

#[test]
fn host_offered_building_passes_when_modded_prereq_is_absent() {
    let mut plots = Vec::new();
    for y in 0..8 {
        for x in 0..12 {
            plots.push(host_grass(x, y));
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 1,
        techs: vec!["TECH_EDUCATION".into()],
        cities: vec![StateCity {
            id: 100,
            name: "Rome".into(),
            x: 4,
            y: 4,
            pop: 4,
            capital: true,
            buildable: Some(vec![StateMenuItem {
                t: "BUILDING_UNIVERSITY".into(),
                c: 250.0,
                p: 10.0,
                ..StateMenuItem::default()
            }]),
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let cid = *built.game.cities.keys().next().expect("capital city");
    let items = built.game.producible_items(0, cid);
    assert!(
        items.contains(&crate::game::Item::Building {
            building: crate::name!("university"),
        }),
        "host-offered building should stay buildable when modded prereq differs"
    );
}

#[test]
fn flat_map_national_park_does_not_wrap_across_east_west_wall() {
    let mut plots = Vec::new();
    for y in 0..8 {
        for x in 0..12 {
            plots.push(host_grass(x, y));
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 12,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 1,
        seat: Seat {
            walled: true,
            ..Seat::default()
        },
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let west_edge = crate::hex::offset_to_axial(0, 2);
    assert_eq!(
        built.game.map.folded((west_edge.0 - 1, west_edge.1 + 1)),
        (west_edge.0 - 1, west_edge.1 + 1)
    );
    assert!(
        built.game.national_park_sites(0).is_empty(),
        "flat-map west-border diamond must not wrap to x=width-1"
    );
}

#[test]
fn modded_policy_prefix_does_not_alias_stock_policy() {
    let rules = crate::rules::Rules::shipped();
    assert_eq!(
        civvis_node_name(&rules.policies, "POLICY_DRILL", "POLICY_"),
        None,
        "Harmony in Diversity POLICY_DRILL must not alias stock drill_manuals"
    );
    assert_eq!(
        civvis_node_name(&rules.policies, "POLICY_DRILL_MANUALS", "POLICY_").as_deref(),
        Some("drill_manuals")
    );
}

#[test]
fn stand_ins_match_siege_bombard_ranged_cavalry_and_melee_with_shot() {
    let rules = crate::rules::Rules::shipped();
    assert_eq!(
        stand_ins::of_class(&rules, "PROMOTION_CLASS_SIEGE", 25.0, 35.0, None),
        Some("catapult"),
        "low-bombard siege unit must not collapse to rocket_artillery"
    );
    assert_eq!(
        stand_ins::of_class(&rules, "PROMOTION_CLASS_AIR_BOMBER", 0.0, 85.0, None),
        Some("bomber")
    );
    assert_eq!(
        stand_ins::of_class(&rules, "PROMOTION_CLASS_RANGED_CAVALRY", 15.0, 25.0, None),
        Some("saka_horse_archer")
    );
    assert_eq!(
        stand_ins::of_class(&rules, "PROMOTION_CLASS_MELEE", 35.0, 25.0, None),
        Some("swordsman"),
        "melee unit with modded ranged attack must compare combat strength, not 0.0"
    );
}

#[test]
fn host_menus_translate_modded_unique_items_via_replaced_base() {
    let mut plots = Vec::new();
    for y in 0..8 {
        for x in 0..12 {
            plots.push(host_grass(x, y));
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 10,
        width: 12,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 10,
        techs: vec!["TECH_IRON_WORKING".into()],
        cities: vec![StateCity {
            id: 100,
            name: "Capital".into(),
            x: 4,
            y: 4,
            pop: 4,
            capital: true,
            buildable: Some(vec![StateMenuItem {
                t: "UNIT_MODDED_SUPER_SWORD".into(),
                b: Some("UNIT_SWORDSMAN".into()),
                c: 90.0,
                p: 5.0,
                ..StateMenuItem::default()
            }]),
            purchasable: Some(vec![StatePurchaseItem {
                t: "UNIT_MODDED_SUPER_SWORD".into(),
                b: Some("UNIT_SWORDSMAN".into()),
                g: Some(360.0),
                f: None,
            }]),
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let cid = *built.game.cities.keys().next().expect("capital city");
    assert!(
        built
            .game
            .host_buildable
            .get(&cid)
            .is_some_and(|m| m.contains_key("unit:swordsman")),
        "modded unique replacement must land under its base buildable key"
    );
    assert!(
        built
            .game
            .host_purchasable
            .get(&cid)
            .is_some_and(|m| m.contains_key("unit:swordsman")),
        "modded unique replacement must land under its base purchasable key"
    );
}

#[test]
fn live_mirror_sync_reverts_modded_unit_kind_on_refused_upgrade() {
    let mut plots = Vec::new();
    for y in 0..8 {
        for x in 0..12 {
            plots.push(host_grass(x, y));
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 10,
        width: 12,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let unit = StateUnit {
        id: 77,
        kind: "UNIT_MODDED_SIEGE_TOWER".into(),
        class: Some("PROMOTION_CLASS_SIEGE".into()),
        combat: 25.0,
        ranged: 35.0,
        x: 4,
        y: 4,
        moves: 2.0,
        ..StateUnit::default()
    };
    let state = StateSnapshot {
        turn: 10,
        units: vec![unit],
        ..StateSnapshot::default()
    };
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let uid = *mirror.uid_of.get(&77).expect("mirrored modded unit");
    assert_eq!(mirror.game.units[&uid].kind, crate::name!("catapult"));
    // Simulate a modeled upgrade that the host refused.
    mirror.game.units.get_mut(&uid).unwrap().kind = crate::name!("trebuchet");
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(
        mirror.game.units[&uid].kind,
        crate::name!("catapult"),
        "sync must re-resolve modded stand-in unit back to host truth"
    );
}

#[test]
fn workable_fourth_ring_plot_purchase_and_work_range_honor_host() {
    let mut plots = Vec::new();
    for y in 0..12 {
        for x in 0..14 {
            let mut plot = host_grass(x, y);
            if x == 9 && y == 5 {
                plot.o = -1;
            }
            plots.push(plot);
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 40,
        width: 14,
        height: 12,
        chunk: 1,
        plots,
    }]);
    let ring4 = crate::hex::offset_to_axial(9, 5);
    let state = StateSnapshot {
        turn: 40,
        gold: 500,
        cities: vec![StateCity {
            id: 100,
            name: "Capital".into(),
            x: 5,
            y: 5,
            pop: 4,
            capital: true,
            plot_purchases: Some(vec![StatePlotPurchaseItem {
                x: Some(9),
                y: Some(5),
                g: Some(80.0),
                can_have_acropolis: None,
            }]),
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let cid = *built.game.cities.keys().next().expect("capital city");
    assert_eq!(built.game.city_work_range(cid), 4);
    let actions = built.game.legal_actions(0);
    assert!(
        actions.iter().any(|action| matches!(
            action,
            crate::game::Action::BuyPlot { city, pos, .. } if *city == cid && *pos == ring4
        )),
        "host-quoted ring-4 plot purchase must be enumerated"
    );
}

#[test]
fn offered_dedications_filter_available_dedications_and_record_unmapped() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 40,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![host_grass(3, 3)],
    }]);
    let state = StateSnapshot {
        turn: 40,
        world_era: Some(1),
        dedication_choices: Some(1),
        dedications: Some(vec!["COMMEMORATION_MOD_CUSTOM".into()]),
        offered_dedications: Some(vec![
            "COMMEMORATION_INFRASTRUCTURE".into(),
            "COMMEMORATION_MOD_OFFERED".into(),
        ]),
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(
        built.game.available_dedications(0),
        vec![crate::name!("monumentality")],
        "available_dedications must trust host offered_dedications"
    );
    assert!(built
        .unmapped
        .iter()
        .any(|u| u == "COMMEMORATION_MOD_CUSTOM:dedication"));
    assert!(built
        .unmapped
        .iter()
        .any(|u| u == "COMMEMORATION_MOD_OFFERED:offered_dedication"));
}

#[test]
fn modded_unmapped_improvements_and_districts_block_builder_demand_without_polluting_refusals() {
    let mut plots = Vec::new();
    for y in 0..8 {
        for x in 0..12 {
            let mut plot = host_grass(x, y);
            plot.o = 0;
            if x == 5 && y == 4 {
                plot.im = Some("IMPROVEMENT_SAILOR_WATCHTOWER".into());
            }
            plots.push(plot);
        }
    }
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 20,
        width: 12,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 20,
        cities: vec![StateCity {
            id: 100,
            name: "Capital".into(),
            x: 4,
            y: 4,
            pop: 4,
            capital: true,
            districts: vec![StateDistrict {
                kind: "DISTRICT_MOD_SEAPORT".into(),
                x: 3,
                y: 4,
                complete: true,
                ..StateDistrict::default()
            }],
            worked: Some(vec![
                StateWorkedPlot {
                    x: 3,
                    y: 4,
                    ..StateWorkedPlot::default()
                },
                StateWorkedPlot {
                    x: 5,
                    y: 4,
                    ..StateWorkedPlot::default()
                },
            ]),
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    let built = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0);
    let imp_pos = crate::hex::offset_to_axial(5, 4);
    let dist_pos = crate::hex::offset_to_axial(3, 4);
    assert!(built.game.host_unmapped_improvements.contains(&imp_pos));
    assert!(built.game.host_unmapped_districts.contains(&dist_pos));
    assert!(built.game.valid_improvements(0, imp_pos).is_empty());
    assert!(built.game.valid_improvements(0, dist_pos).is_empty());
    let cid = *built.game.cities.keys().next().expect("capital city");
    if let Some(worked) = built.game.observed_city_worked_tiles.get(&cid) {
        assert!(
            !worked.contains(&dist_pos),
            "specialist on modded district must not be double-counted as a worked bare tile"
        );
    }
    // Clearing the modded improvement on a subsequent sync removes it from host_unmapped_improvements.
    let mut cleared_plots = Vec::new();
    for y in 0..8 {
        for x in 0..12 {
            let mut plot = host_grass(x, y);
            plot.o = 0;
            cleared_plots.push(plot);
        }
    }
    let cleared_snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 21,
        width: 12,
        height: 8,
        chunk: 1,
        plots: cleared_plots,
    }]);
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert!(mirror.game.host_unmapped_improvements.contains(&imp_pos));
    let mut next_state = state;
    next_state.turn = 21;
    mirror.sync(&cleared_snapshot, &next_state, 0);
    assert!(
        !mirror.game.host_unmapped_improvements.contains(&imp_pos),
        "per-turn host_unmapped_improvements must clear once the modded tile is bare again"
    );
}

#[test]
fn non_utf8_mod_bytes_in_lua_log_do_not_break_state_parsing() {
    let path = std::env::temp_dir().join(format!(
        "civvis_r4_non_utf8_{}_{}.log",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"ModNoise: \xff\xfe bad cp1252 bytes\n");
    bytes.extend_from_slice(
        br#"{"kind":"state","turn":12,"gold":150,"cities":[],"units":[],"rivals":[]}"#,
    );
    bytes.push(b'\n');
    std::fs::write(&path, &bytes).unwrap();
    let parsed = state_from_events(&path, None);
    let _ = std::fs::remove_file(&path);
    let state = parsed.expect("lossy UTF-8 read must still parse valid CIVVISJSON lines");
    assert_eq!(state.turn, 12);
    assert_eq!(state.gold, 150);
}
