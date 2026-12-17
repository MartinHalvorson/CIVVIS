//! `AdvancedAi`'s tests, moved out of the controller they exercise.
//!
//! ⚠⚠ THESE LINES ARE A VERBATIM MOVE AND THE INDENTATION IS DELIBERATE. They
//! were the body of `mod tests` inside `src/ai/advanced.rs`, and they are here
//! byte for byte, still indented by the four spaces that block gave them.
//!
//! Dedenting 22,644 lines would have been prettier and is not worth the risk:
//! 542 of them use raw strings and 82 carry an odd number of quotes, so a
//! blanket dedent can change the CONTENTS of a multi-line string literal, and
//! the round-trip check that would catch a mangled indent cannot catch that —
//! re-indenting restores exactly what dedenting broke. A move that is provably
//! the same bytes is worth more than a move that reads better.
//!
//! `super` still resolves to `advanced`, so nothing about writing a test here
//! changes. A new test belongs in this file, not back in the controller.

/// The registry, the bundle and the evaluator's arm list are one list.
///
/// ⚠⚠⚠ THIS IS THE BINDING THAT WAS MISSING FOR FIFTEEN TREATMENTS.
/// `enable_live_bridge` is 380 lines, and 311 of them are the measured
/// evidence for why each treatment is in the bundle — that evidence
/// belongs beside the call it justifies, so the calls stay written out
/// rather than becoming a loop over the table. Two lists then have to
/// agree, and the last time this repository kept two lists in step by
/// hand it lost fifteen of them.
///
/// So it is checked instead. The bundle's own source is the input: a
/// treatment added to `enable_live_bridge` without a registry row fails
/// here, naming itself.
/// `AdvancedAi::default()` is the blank `configured` fills in, with every gene
/// off. It meant `new()` until 2026-11-06, and either way it compiles, so an old
/// habit here would quietly build an agent that plays nothing like the live
/// one. The scan walks the tree, so a new file joins it by existing, and the
/// floor fails if the walk ever stops seeing the crate.
#[test]
fn nothing_plays_the_blank_default() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a readable source directory") {
            let path = entry.expect("a readable directory entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                out.push(path);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in ["src", "tests", "experiments"] {
        let dir = root.join(dir);
        if dir.is_dir() {
            walk(&dir, &mut files);
        }
    }
    assert!(files.len() > 500, "the walk saw only {} files", files.len());
    // Split so this test does not find itself; comments may name it, to say
    // what it means.
    let blank = concat!("AdvancedAi", "::default()");
    let calls_it = |source: String| {
        source
            .lines()
            .any(|line| line.contains(blank) && !line.trim_start().starts_with("//"))
    };
    let offenders: Vec<_> = files
        .iter()
        .filter(|path| std::fs::read_to_string(path).is_ok_and(calls_it))
        .collect();
    assert!(
        offenders.is_empty(),
        "use `AdvancedAi::new()` for a playing agent: {offenders:?}"
    );
}

/// ★★★★ THE REGISTRY'S PRODUCTION ROWS ARE REAL: a `Kind::Production` gene
/// names a behaviour `promoted_policy_envoy` really turns on, so withholding
/// it withholds something; a `Kind::OptIn` gene names one production ships
/// OFF, so enabling it enables something. The one registry replaced the two
/// tables these guards used to read (`PRODUCTION_TREATMENTS`,
/// `PRODUCTION_OPT_INS`) and the question is the same.
#[test]
fn production_and_opt_in_rows_are_real() {
    let source = concat!(
        include_str!("../advanced.rs"),
        include_str!("treatment_flags.rs")
    );
    let start = source
        .find("fn promoted_policy_envoy(")
        .expect("promoted_policy_envoy must exist to be checked");
    let body = &source[start..];
    let end = body
        .find("\n    }\n")
        .expect("promoted_policy_envoy must be a complete function");
    let bundle = &body[..end];

    for gene in GENES.iter() {
        let field = gene.field;
        // Either form the constructor uses: the toggle, or the field directly.
        let enabled = bundle.contains(&format!("enable_{field}();"))
            || bundle.contains(&format!("{field} = true;"));
        if gene.production() {
            assert!(
                enabled,
                "`{}` is a production gene but promoted_policy_envoy never turns `{field}` \
                 on, so withholding it withholds nothing",
                gene.tag
            );
        }
        if gene.opt_in() {
            assert!(
                !enabled,
                "`{}` is an opt-in but promoted_policy_envoy already turns `{field}` on; a \
                 shipped behaviour is `Kind::Production`",
                gene.tag
            );
        }
    }
    let mut ai = AdvancedAi::new();
    assert!(!ai.founder_temple, "an opt-in must ship off");
    for gene in GENES.iter().filter(|gene| gene.opt_in()) {
        (gene.enable)(&mut ai);
    }
    assert!(
        ai.founder_temple,
        "opting in must actually flip the opt-in's flag on"
    );
}

/// ⭐ THE ONE REGISTRY IS WELL-FORMED. Every tag and every field appears once;
/// a tag is the published spelling (`war-economy`) and a field the flag's
/// (`war_economy`); the kinds partition the way the old lists did (repairs
/// are the live genes a native board can play); and every gene's two toggles
/// are two different functions that can be called on a live controller.
#[test]
fn the_gene_registry_is_well_formed() {
    let mut tags: Vec<&str> = GENES.iter().map(|gene| gene.tag).collect();
    tags.sort_unstable();
    let distinct = tags.len();
    tags.dedup();
    assert_eq!(distinct, tags.len(), "two registry rows share a tag");
    let mut fields: Vec<&str> = GENES.iter().map(|gene| gene.field).collect();
    fields.sort_unstable();
    let distinct = fields.len();
    fields.dedup();
    assert_eq!(distinct, fields.len(), "two registry rows share a field");
    for gene in GENES.iter() {
        assert!(
            gene.tag
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{} is not a published tag spelling",
            gene.tag
        );
        assert!(
            gene.field
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{} is not a flag spelling",
            gene.field
        );
        assert!(
            gene.enable as usize != gene.disable as usize,
            "{}'s enable and disable are the same function",
            gene.tag
        );
        assert_eq!(
            gene.repair(),
            gene.live() && !gene.host_only(),
            "{}",
            gene.tag
        );
        assert_eq!(
            gene.screenable(),
            gene.universe_on() || gene.opt_in(),
            "{}",
            gene.tag
        );
    }
    let live = GENES.iter().filter(|gene| gene.live()).count();
    let host_only = GENES.iter().filter(|gene| gene.host_only()).count();
    let repairs = GENES.iter().filter(|gene| gene.repair()).count();
    assert_eq!(repairs, live - host_only);
    assert!(
        live > 50 && repairs > 30 && host_only > 10,
        "{live}/{host_only}/{repairs}"
    );
    // Every toggle runs on a live controller without panicking.
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge_universe();
    for gene in GENES.iter() {
        (gene.disable)(&mut ai);
        (gene.enable)(&mut ai);
    }
}

/// The bundles are loops over the registry — `enable_live_bridge_universe`
/// turns on every `live()` gene and `enable_engine_repairs_universe` every
/// `repair()` — so the only way the two can disagree with the rows is for a
/// row's toggle to set the wrong flag. That is caught per flag where the flag
/// is public; this pins the structure: the war and economy halves partition
/// the repairs, and a host-only gene is never a repair.
#[test]
fn the_bundles_are_the_registry() {
    let war = super::genes::repair_tags_on(Axis::War);
    let economy = super::genes::repair_tags_on(Axis::Economy);
    let repairs = super::genes::repair_tags();
    assert_eq!(war.len() + economy.len(), repairs.len());
    assert!(war.iter().all(|tag| !economy.contains(tag)));
    for tag in super::genes::host_only_tags() {
        assert!(!repairs.contains(&tag), "{tag} is host-only and a repair");
        assert!(
            super::genes::live_tags().contains(&tag),
            "{tag} is host-only but not live"
        );
    }
}

use super::opportunistic_war::{
    PILLAGE_PRIZE_BASE, RAID_PEACE_EARLIEST, RAID_POWER_MARGIN, RAID_POWER_RATIO,
    RAID_REPEAT_COOLDOWN, RAID_SETTLER_HOME_RADIUS, RAID_WAR_MIN_VALUE, SETTLER_PRIZE,
};
use super::*;
use crate::ai::run_game;
use crate::game::{GameOptions, GovernorState};

// Tests that call methods of exactly one domain module (`advanced/<domain>.rs`)
// are filed under `tests/<domain>_tests.rs`.
mod assessment_tests;
mod battle_planner_tests;
mod battlefront_tests;
mod civilian_safety_tests;
mod diplomacy_tests;
mod disabled_targets;
mod district_planning_tests;
mod early_archers_tests;
mod objective_board_tests;
mod opportunistic_war_tests;
mod production_values_tests;
mod research_tests;
mod settling_tests;
mod tactics_tests;
mod units_tests;
mod war_plans_tests;

#[test]
fn live_siege_response_replaces_a_queued_siege_with_a_local_defender() {
    // In live run civvis-20260815T120417Z, Aquileia was already building a
    // Trebuchet when its walls began falling. The old release classified
    // every military queue as defensive, then the emergency picker chose
    // another Trebuchet after it finally preempted a civilian build. A
    // siege piece cannot hold the city while it is being constructed.
    let (mut game, city, _) = empire_with_a_capital(71_115);
    game.players[0]
        .techs
        .extend([crate::name!("masonry"), crate::name!("engineering")]);
    let city_state = game.cities.get_mut(&city).expect("capital exists");
    city_state.buildings.push(crate::name!("walls"));
    city_state.wall_hp = 100;
    city_state.hp = 170;

    let siege = Item::Unit {
        unit: crate::name!("catapult"),
    };
    assert!(game.can_produce(0, city, &siege));
    game.apply(
        0,
        &Action::Produce {
            city,
            item: siege.clone(),
        },
    )
    .expect("queue the offensive siege piece");
    assert!(
        !AdvancedAi::active_queue_is_defensive(&game, &siege),
        "a siege queue cannot count as the city's local defense"
    );

    // The legacy/default path cannot reach the under-fire selector.
    let mut untouched = game.clone();
    AdvancedAi::new().redirect_unsafe_city_queue_for_defense(&mut untouched, 0, None);
    assert_eq!(untouched.cities[&city].queue.first(), Some(&siege));

    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    live.redirect_unsafe_city_queue_for_defense(&mut game, 0, None);
    let Item::Unit { unit } = game.cities[&city]
        .queue
        .first()
        .cloned()
        .expect("the city keeps a defensive unit queued")
    else {
        panic!("the emergency queue must be a unit");
    };
    let spec = &game.rules.units[&unit];
    assert!(
        !spec.siege && spec.is_melee_capable(),
        "the live emergency must replace siege with a unit that can defend locally; queued {unit}"
    );
}

#[test]
fn major_war_threat_preempts_an_undamaged_settler_queue() {
    // In the live Science run, Antium was the named threatened city as Brazil
    // opened a major war, but its full-health queue was still a Settler. The
    // damage-gated siege picker returned no item until two turns later, after
    // which Antium fell. A named wartime threat must use the legal wall answer
    // before the first hit instead of waiting for damage evidence.
    let (mut game, city, _) = empire_with_a_capital(71_145);
    game.players[0].techs.insert(crate::name!("masonry"));
    game.cities.get_mut(&city).expect("capital exists").pop = 2;
    assert!(
        game.is_at_war(0, 1),
        "fixture must contain an active major war"
    );
    assert_eq!(game.cities[&city].hp, 200);
    assert_eq!(game.cities[&city].wall_hp, 0);

    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert!(game.can_produce(0, city, &settler));
    game.apply(
        0,
        &Action::Produce {
            city,
            item: settler.clone(),
        },
    )
    .expect("queue the unsafe expansion commitment");

    let mut untouched = game.clone();
    AdvancedAi::new().redirect_unsafe_city_queue_for_defense(&mut untouched, 0, Some(city));
    assert_eq!(
        untouched.cities[&city].queue.first(),
        Some(&settler),
        "the frozen controller must retain its historical queue"
    );

    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    live.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(city));
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&Item::Building {
            building: crate::name!("walls")
        }),
        "a named city under major war must start its legal wall defense before damage"
    );
}

#[test]
fn threatened_defender_keeps_its_claim_after_a_peace_replan() {
    let (mut game, city, _) = empire_with_a_capital(71_145);
    game.players[0].techs.insert(crate::name!("masonry"));
    game.cities.get_mut(&city).unwrap().pop = 2;
    let defender = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    game.apply(
        0,
        &Action::Produce {
            city,
            item: defender.clone(),
        },
    )
    .unwrap();
    assert!(game.is_at_war(0, 1));

    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    // A later frame starts with the previously ordered defender already
    // queued. The threat must renew its claim without restarting that unit.
    let claim = live.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(city));
    assert_eq!(game.cities[&city].queue.first(), Some(&defender));
    // Diplomacy changes the planning clone before ordinary production runs.
    game.at_war.clear();
    game.apply(
        0,
        &Action::Produce {
            city,
            item: settler,
        },
    )
    .unwrap();
    assert!(live
        .redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(city))
        .is_none());
    live.reapply_confirmed_defense_queue(&mut game, 0, claim.as_ref());
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&defender),
        "an already-running defender needs the same final authority as a newly selected one"
    );
}

#[test]
fn routine_defender_does_not_claim_an_unthreatened_queue() {
    let (mut game, city, _) = empire_with_a_capital(71_145);
    let defender = Item::Unit {
        unit: crate::name!("warrior"),
    };
    game.apply(
        0,
        &Action::Produce {
            city,
            item: defender,
        },
    )
    .unwrap();
    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    game.at_war.clear();
    assert!(live
        .redirect_unsafe_city_queue_for_defense(&mut game, 0, None)
        .is_none());
    game.at_war.insert((0, 1));
    assert!(AdvancedAi::new()
        .redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(city))
        .is_none());
}

#[test]
fn armed_siege_preempts_an_imminent_major_war_queue_with_a_defender() {
    // A named city can be full-health and still be one legal attack away from
    // falling. The live arm already carries `siege-preempts-the-queue`; that
    // gate must reach the existing major-war handoff before damage is exported.
    let (mut game, city, _) = empire_with_a_capital(71_146);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 90;
    game.at_war.insert((0, 1));
    game.players[0].techs.insert(crate::name!("masonry"));
    game.cities.get_mut(&city).expect("capital exists").pop = 2;

    let city_pos = game.cities[&city].pos;
    let attack_tile =
        game.nbrs(city_pos)
            .into_iter()
            .find(|position| {
                *position != city_pos
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("the city needs an accessible attack tile");
    let horseman = game.spawn_test_unit("horseman", 1, attack_tile);
    assert!(game.player_can_see(0, attack_tile));
    assert!(game.attack_reach(horseman).contains(&city_pos));

    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert!(game.can_produce(0, city, &settler));
    game.apply(
        0,
        &Action::Produce {
            city,
            item: settler.clone(),
        },
    )
    .expect("queue the unsafe expansion commitment");

    let mut pipeline = game.clone();
    let mut pipeline_ai = AdvancedAi::new();
    pipeline_ai.enable_siege_preempts_the_queue();
    pipeline_ai.take_turn(&mut pipeline, 0);
    assert!(
        matches!(pipeline.cities[&city].queue.first(), Some(Item::Unit { unit }) if pipeline.rules.units[unit].is_melee_capable()),
        "the full turn pipeline must defend before diplomacy can clear the war: {:?}",
        pipeline.cities[&city].queue.first()
    );

    let mut unobserved = AdvancedAi::new();
    unobserved.enable_siege_preempts_the_queue();
    unobserved.battlefront_observation = false;
    unobserved.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(city));
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&settler),
        "the armed treatment must not bypass the live battlefront gate"
    );

    let mut live = AdvancedAi::new();
    live.enable_siege_preempts_the_queue();
    live.redirect_unsafe_city_queue_for_defense(&mut game, 0, Some(city));
    let Some(Item::Unit { unit }) = game.cities[&city].queue.first().cloned() else {
        panic!("an imminent major-war city must reclaim its queue for a defender");
    };
    assert_ne!(unit, crate::name!("settler"));
    assert!(
        game.rules.units[&unit].is_melee_capable(),
        "the imminent defense must be locally holdable, not {unit}"
    );
}

#[test]
fn imminent_defense_uses_host_wall_completion_time() {
    let (mut game, city, _) = empire_with_a_capital(71_148);
    game.players[0].techs.insert(crate::name!("masonry"));
    let ai = AdvancedAi::new();
    let defender = ai.base.best_military(&game, 0, city, Some(false)).unwrap();
    let defender = Item::Unit {
        unit: Name::new(&defender),
    };
    let wall = Item::Building {
        building: crate::name!("walls"),
    };
    assert!(game.can_produce(0, city, &wall));
    for (wall_turns, defender_turns, expect_wall) in [
        (Some(2.0), Some(2.0), true),
        (Some(1.0), Some(2.0), true),
        (Some(3.0), Some(2.0), false),
        (None, Some(2.0), false),
        (Some(2.0), None, false),
        (Some(-1.0), Some(2.0), false),
        (Some(f64::NAN), Some(2.0), false),
    ] {
        std::sync::Arc::make_mut(&mut game.host_buildable).insert(
            city,
            [
                (
                    Game::production_block_key(&wall),
                    crate::game::HostMenuEntry {
                        cost: None,
                        turns: wall_turns,
                    },
                ),
                (
                    Game::production_block_key(&defender),
                    crate::game::HostMenuEntry {
                        cost: None,
                        turns: defender_turns,
                    },
                ),
            ]
            .into(),
        );
        let chosen = ai.preemptive_major_war_defense_item(&game, 0, city, Some(city), true, true);
        assert_eq!(
            chosen.as_ref(),
            Some(if expect_wall { &wall } else { &defender }),
            "wall {wall_turns:?}, defender {defender_turns:?}"
        );
    }
}

#[test]
fn armed_siege_buys_an_immediate_defender_before_a_wall_can_finish() {
    // A production handoff cannot save a city when the battlefront can already
    // attack its City Center. The armed live treatment must spend an actually
    // legal Gold purchase, place it in the city immediately, and leave the
    // unsafe civilian queue available for the later production handoff.
    let (mut game, city, _) = empire_with_a_capital(71_147);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 90;
    game.at_war.insert((0, 1));
    game.players[0].techs.insert(crate::name!("masonry"));
    game.players[0].gold = 1_000.0;
    game.cities.get_mut(&city).expect("capital exists").pop = 2;

    let city_pos = game.cities[&city].pos;
    let attack_tile =
        game.nbrs(city_pos)
            .into_iter()
            .find(|position| {
                *position != city_pos
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("the city needs an accessible attack tile");
    let horseman = game.spawn_test_unit("horseman", 1, attack_tile);
    assert!(game.player_can_see(0, attack_tile));
    assert!(game.attack_reach(horseman).contains(&city_pos));

    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert!(game.can_produce(0, city, &settler));
    game.apply(
        0,
        &Action::Produce {
            city,
            item: settler.clone(),
        },
    )
    .expect("queue the unsafe expansion commitment");

    let before = game.players[0].gold;
    let mut live = AdvancedAi::new();
    live.enable_siege_preempts_the_queue();
    assert!(live.imminent_major_war_defense_purchase(&mut game, 0, Some(city)));
    assert!(
        game.players[0].gold < before,
        "the immediate defense must consume the quoted Gold purchase"
    );
    let purchased = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.pos == city_pos)
        .expect("the purchased defender must be placed in the City Center");
    let spec = &game.rules.units[&purchased.kind];
    assert_eq!(spec.class, "military");
    assert!(!spec.siege);
    assert_ne!(spec.promotion_class, "recon");
    assert!(!matches!(spec.domain.as_deref(), Some("sea" | "air")));
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&settler),
        "a purchase must not silently erase the production commitment"
    );
}

#[test]
fn armed_siege_moves_a_nearby_defender_onto_an_empty_threatened_city() {
    // A force ring does not contribute the City Center's garrison strength.
    // When the city has no local body, the nearest healthy land unit must move
    // onto it before the coordinated force planner holds that ring in place.
    let (mut game, city, _) = empire_with_a_capital(71_148);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 90;
    game.at_war.insert((0, 1));
    let city_pos = game.cities[&city].pos;
    let open = |position: Pos| {
        game.map.get(position).is_some_and(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(position).is_none()
                && game.unit_ids_at(position).is_empty()
        })
    };
    let enemy_at = game
        .nbrs(city_pos)
        .into_iter()
        .find(|position| open(*position))
        .expect("the fixture needs an accessible hostile doorstep");
    let defender_at = game
        .wdisk(city_pos, 1)
        .into_iter()
        .find(|position| *position != enemy_at && open(*position))
        .expect("the fixture needs a nearby defender");
    game.spawn_test_unit("warrior", 1, enemy_at);
    let defender = game.spawn_test_unit("warrior", 0, defender_at);
    assert!(game.player_can_see(0, enemy_at));

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut live = AdvancedAi::new();
    live.enable_siege_preempts_the_queue();
    live.battlefront_observation = true;
    live.capture_battlefront_frame(&game, 0);
    assert!(
        live.advanced_military_step(&mut game, 0, defender, &plan),
        "the available defender should spend its turn reaching the threatened city"
    );
    assert_eq!(
        game.units[&defender].pos, city_pos,
        "the City Center must receive the defender rather than leave it on the ring"
    );
    assert_eq!(
        game.unit_ids_at(city_pos)
            .iter()
            .filter(|unit| game.units[unit].owner == 0)
            .count(),
        1
    );
}

#[test]
fn live_siege_response_starts_a_local_defender_after_a_queue_release() {
    // Fresh-board planning seeds whatever Firaxis is building, then the
    // bridge intentionally clears a queue it did not order. At t125 of
    // the Ravenna siege, that left a bleeding walled city empty immediately
    // before AdvancedAi's production pass. The old handoff considered only
    // a committed queue, so it could not reserve the city for its local
    // defender before ordinary production filled it.
    let (mut game, city, _) = empire_with_a_capital(71_116);
    game.players[0]
        .techs
        .extend([crate::name!("masonry"), crate::name!("engineering")]);
    let city_state = game.cities.get_mut(&city).expect("capital exists");
    city_state.buildings.push(crate::name!("walls"));
    city_state.wall_hp = 100;
    city_state.hp = 170;
    assert!(
        city_state.queue.is_empty(),
        "the bridge's released host queue is the regression precondition"
    );

    // The frozen/default controller must leave the released queue alone.
    let mut untouched = game.clone();
    AdvancedAi::new().redirect_unsafe_city_queue_for_defense(&mut untouched, 0, None);
    assert!(untouched.cities[&city].queue.is_empty());

    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    live.redirect_unsafe_city_queue_for_defense(&mut game, 0, None);
    let defender = game.cities[&city]
        .queue
        .first()
        .cloned()
        .expect("the released under-fire city starts a local defender");
    let Item::Unit { unit } = &defender else {
        panic!("the emergency queue must be a unit");
    };
    let spec = &game.rules.units[unit];
    assert!(
        !spec.siege && spec.is_melee_capable(),
        "the live emergency must start a unit that can defend locally; queued {unit}"
    );

    // The regular strategic governor runs later on the same turn. Its
    // default preemption margin must preserve the defender that the
    // handoff just started rather than treating the released queue as a
    // fresh opportunity for ordinary production.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    live.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(game.cities[&city].queue.first(), Some(&defender));
}

#[test]
fn live_siege_response_repairs_damaged_walls_before_recruiting() {
    // The captured Puteoli sequence selected a local Helicopter after its
    // first repair completed. That turn was still inside Firaxis's attack
    // cooldown, so another repair was illegal; this regression covers the
    // adjacent legal state and makes sure a wounded wall is not displaced by
    // a slower defender once the cooldown has expired.
    let (mut game, city, _) = empire_with_a_capital(71_154);
    game.players[0]
        .techs
        .extend([crate::name!("masonry"), crate::name!("engineering")]);
    game.turn = 30;
    let city_state = game.cities.get_mut(&city).expect("capital exists");
    city_state.buildings.push(crate::name!("walls"));
    city_state.wall_hp = 40;
    city_state.hp = 170;
    city_state.last_attacked = 27;

    let repair = Item::Project {
        project: crate::name!("repair_outer_defenses"),
    };
    assert!(
        game.can_produce(0, city, &repair),
        "the test must be outside the host's repair cooldown"
    );
    let siege = Item::Unit {
        unit: crate::name!("catapult"),
    };
    assert!(game.can_produce(0, city, &siege));
    game.apply(
        0,
        &Action::Produce {
            city,
            item: siege.clone(),
        },
    )
    .expect("queue an unsafe siege piece");

    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    assert!(
        matches!(
            live.base.besieged_city_item(&game, 0, city),
            Some(Item::Unit { .. })
        ),
        "the old emergency answer is a defender, so this proves repair priority"
    );
    live.redirect_unsafe_city_queue_for_defense(&mut game, 0, None);
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&repair),
        "a legal wall repair must reclaim the unsafe queue before a new unit"
    );
}

/// `first-granary-reserve`: a capital grown to its housing starts its
/// Granary ahead of the argmax. The toggles are twins and the gene ships off.
#[test]
fn a_housing_bound_city_reserves_its_granary() {
    let (mut game, city, _) = empire_with_a_capital(71_117);
    game.players[0].techs.extend([crate::name!("pottery")]);
    let housing = game.city_housing(&game.cities[&city]);
    game.cities.get_mut(&city).expect("capital").pop = housing.floor().max(1.0) as i32;
    assert!(
        game.cities[&city].queue.is_empty(),
        "fixture: an idle queue"
    );
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    assert!(
        game.can_produce(0, city, &granary),
        "fixture: the Granary is legal"
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    assert!(!ai.first_granary_reserve, "the gene ships off");
    assert!(!AdvancedAi::legacy().first_granary_reserve);
    ai.enable_first_granary_reserve();
    assert!(ai.first_granary_reserve);
    ai.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&granary),
        "the housing-bound capital starts its Granary"
    );
    ai.disable_first_granary_reserve();
    assert!(!ai.first_granary_reserve);
}

#[test]
fn threatened_recovery_does_not_start_a_live_settler() {
    // In run civvis-20260815T064852Z, Recovery had already lost Cumae and
    // was far behind Kongo at t113, but an empty Ostia still began a
    // Settler. The strategic production route prices new empty queues
    // directly, so it needs this local survival hold rather than a change
    // to the Settler's general expansion value.
    let (mut game, city, _) = empire_with_a_capital(71_115);
    game.cities.get_mut(&city).unwrap().pop = 2;
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert!(game.can_produce(0, city, &settler));
    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };

    let legacy = AdvancedAi::legacy();
    let mut live = AdvancedAi::new();
    assert!(!legacy.plan_city_target);
    assert!(live.plan_city_target);
    assert!(
        legacy.production_value(
            &game,
            0,
            city,
            &settler,
            &recovery,
            &legacy.counts(&game, 0)
        ) > 0.0,
        "the frozen anchor retains the existing Settler valuation"
    );
    assert!(
        live.production_value(&game, 0, city, &settler, &recovery, &live.counts(&game, 0))
            < -1_000.0,
        "a named bastion under a live major-war Recovery plan must hold production"
    );

    let no_threat = StrategicPlan {
        threatened_city: None,
        ..recovery.clone()
    };
    assert!(
        live.production_value(&game, 0, city, &settler, &no_threat, &live.counts(&game, 0)) > 0.0,
        "Recovery without a local threat keeps its normal expansion option"
    );
    let mut unrestricted = game.clone();
    live.advanced_production(&mut unrestricted, 0, &no_threat, false);
    assert!(matches!(
        unrestricted.cities[&city].queue.first(),
        Some(Item::Unit { unit }) if unit == "settler"
    ));
    let peaceful = StrategicPlan {
        strategy: GrandStrategy::Science,
        ..recovery.clone()
    };
    assert!(
        live.production_value(&game, 0, city, &settler, &peaceful, &live.counts(&game, 0)) > 0.0,
        "a non-Recovery lane keeps the normal expansion option"
    );

    // Exercise the empty-queue strategic production path that formerly
    // selected the high-valued Settler during Recovery.
    live.advanced_production(&mut game, 0, &recovery, false);
    assert!(!game.cities[&city].queue.is_empty());
    assert!(
        !matches!(game.cities[&city].queue.first(), Some(Item::Unit { unit }) if unit == "settler"),
        "the Recovery turn must not start a fresh Settler while the bastion is threatened"
    );
}

#[test]
fn wide_map_capacity_prices_uncontested_land_and_stock_stays_capped() {
    // The league profile's own board: 74x46, where passable land clears
    // both ceilings — which is exactly the quantity under test.
    let mut game = Game::new_full(2, 74, 46, 11, 1_000, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
        game.remove_unit(settler);
    }
    let land = game
        .map
        .tiles
        .values()
        .filter(|t| game.rules.is_passable(t) && !game.rules.is_water(t))
        .count();
    assert!(land > 45 * 10, "fixture must offer ceiling-clearing land");

    let mut stock = AdvancedAi::new();
    stock.plan_city_target = true;
    stock.city_target_floor = 6;
    let mut wide = AdvancedAi::new();
    wide.plan_city_target = true;
    wide.city_target_floor = 6;
    wide.enable_wide_map_capacity();

    let mut late = game;
    late.turn = 2_000; // past every cadence step: the ceiling decides.
    late.current = 0;
    let stock_plan = stock.assess(&late, 0);
    let wide_plan = wide.assess(&late, 0);
    assert_eq!(
        stock_plan.desired_cities, 9,
        "the stock ceiling is the measured Settler saturation point"
    );
    assert_eq!(
        wide_plan.desired_cities, 12,
        "uncontested land must lift the treated ceiling past the rivals' ten and eleven"
    );

    // The live bridge carries the treatment, and the ablation arm removes it.
    let mut bridged = AdvancedAi::new();
    bridged.enable_live_bridge();
    assert!(bridged.wide_map_capacity);
    bridged.disable_wide_map_capacity();
    assert!(!bridged.wide_map_capacity);
}

/// ★★★★ The wide ceiling was still priced off the revealed corner of the
/// map. Run civvis-20260816T093036Z: 375 of 3,404 plots revealed by t96,
/// 865 by t200; the ceiling read 7/8/9/10 at t61/t123/t182/t242 while the
/// cadence alone wanted 8/9/10/11 at t90/t135/t180/t225. See
/// `fog_land_capacity`. Here the same 74×46 board is fogged down to the
/// capital's neighbourhood: the plain wide treatment prices what it sees,
/// the fogged treatment reads the land share across the whole board, and
/// on the unfogged board the two agree exactly.
#[test]
fn the_live_city_ceiling_reads_the_map_through_the_fog() {
    let mut game = Game::new_full(2, 74, 46, 11, 1_000, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
        game.remove_unit(settler);
    }
    game.turn = 2_000; // past every cadence step: the ceiling decides.
    game.current = 0;

    let mut wide = AdvancedAi::new();
    wide.plan_city_target = true;
    wide.city_target_floor = 6;
    wide.enable_wide_map_capacity();
    let mut fogged = wide.clone();
    fogged.enable_fog_land_capacity();

    // Unfogged: no unknown terrain, so the estimate IS the count.
    let counted = game
        .map
        .tiles
        .values()
        .filter(|t| game.rules.is_passable(t) && !game.rules.is_water(t))
        .count();
    assert_eq!(AdvancedAi::fog_land_estimate(&game, counted), counted);
    assert_eq!(wide.assess(&game, 0).desired_cities, 12);
    assert_eq!(
        fogged.assess(&game, 0).desired_cities,
        12,
        "a fully known board prices exactly as before"
    );

    // Fog everything beyond six rings of the capital, the way the live
    // mirror carries only revealed terrain (plus a thin frontier).
    std::sync::Arc::make_mut(&mut game.rules).enable_unknown_terrain();
    let capital = game.cities.values().find(|c| c.owner == 0).unwrap().pos;
    let mut fogged_board = game.clone();
    let far: Vec<Pos> = fogged_board
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| fogged_board.map.distance(*pos, capital) > 6)
        .collect();
    for pos in far {
        let tile = fogged_board.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("unknown");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.assumed_traversable = false;
    }
    let visible_land = fogged_board
        .map
        .tiles
        .values()
        .filter(|t| fogged_board.rules.is_passable(t) && !fogged_board.rules.is_water(t))
        .count();
    assert!(
            visible_land < 45 * 6,
            "fixture precondition: the revealed corner alone prices well under the floor              ({visible_land} land plots seen)"
        );
    let seen = wide.assess(&fogged_board, 0).desired_cities;
    assert_eq!(
        seen, PRODUCTION_CITY_TARGET_FLOOR,
        "the plain wide ceiling is pinned to the floor by what the seat has seen"
    );
    let estimate = AdvancedAi::fog_land_estimate(&fogged_board, visible_land);
    assert!(
        estimate > visible_land,
        "the fog is read as land in the known share, not as a three-city map"
    );
    assert_eq!(
        fogged.assess(&fogged_board, 0).desired_cities,
        12,
        "the fogged treatment prices the whole 74×46 board, not its revealed corner"
    );

    // Defaults: off for the stock and frozen controllers, on for the live seat.
    assert!(!AdvancedAi::new().fog_land_capacity);
    assert!(!AdvancedAi::legacy().fog_land_capacity);
    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(live.fog_land_capacity);
    live.disable_fog_land_capacity();
    assert!(!live.fog_land_capacity);
}

/// ★★★★ Once the fog was priced (#1754) the cadence bound the count: 25–30
/// turns at "N of N wanted" on every rung across batch 4. The shared
/// production horizon now deliberately sits above those early rungs, so keep
/// testing the cadence in isolation as well as the live ten-city floor.
#[test]
fn the_live_city_target_climbs_one_rung_per_era_of_the_settler_game() {
    let mut game = Game::new_full(2, 74, 46, 11, 250, 0, false);
    game.game_speed = crate::setup::GameSpeed::Online;
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
        game.remove_unit(settler);
    }
    game.current = 0;
    assert_eq!(
        game.standard_duration(90),
        60,
        "ninety standard turns are sixty at Online"
    );
    assert_eq!(
        game.standard_duration(60),
        40,
        "sixty standard turns are forty at Online"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(
        live.era_paced_expansion,
        "the live seat carries the treatment"
    );
    // The land grab (2026-08-18) sits over the rung clock on the deployed
    // seat; hold it out here so the rungs themselves stay pinned. See
    // `the_land_grab_wants_the_land_not_a_rung` for the seat as deployed.
    live.disable_land_grab();
    // Tournament defaults may enable a separate difficulty-based horizon;
    // withhold it here so this regression continues to isolate the rung clock.
    live.disable_expansion_scales_with_difficulty();
    let mut paced = live.clone();
    paced.shared_city_target = false;
    let mut stock_pace = paced.clone();
    stock_pace.disable_era_paced_expansion();

    for (turn, stock_want, live_want) in [(50, 6, 7), (100, 7, 8), (120, 8, 9), (170, 8, 10)] {
        game.turn = turn;
        assert_eq!(
            live.assess(&game, 0).desired_cities,
            SHARED_CITY_TARGET_FLOOR,
            "the shared production floor holds at t{turn}"
        );
        assert_eq!(
            stock_pace.assess(&game, 0).desired_cities,
            stock_want,
            "stock cadence at t{turn}"
        );
        assert_eq!(
            paced.assess(&game, 0).desired_cities,
            live_want,
            "era-paced cadence beneath the verification policy at t{turn}"
        );
    }
    // The land-aware ceiling still caps the underlying cadence, while the
    // actual verifier reaches its ordinary twelve-city ceiling.
    game.turn = 2_000;
    assert_eq!(live.assess(&game, 0).desired_cities, 12);
    assert_eq!(paced.assess(&game, 0).desired_cities, 12);
    assert_eq!(stock_pace.assess(&game, 0).desired_cities, 12);

    assert!(!AdvancedAi::new().era_paced_expansion);
    assert!(!AdvancedAi::legacy().era_paced_expansion);
}

/// ★★★★ The land-grab treatment wants the fog-estimated capacity itself —
/// `2 + land / LAND_GRAB_TILES_PER_CITY`, clamped to the floor and ceiling —
/// from turn one. The live verifier bounds that raw objective to its 10–15
/// city contract; the isolated treatment below keeps pinning the original
/// land-grab arithmetic.
#[test]
fn the_land_grab_wants_the_land_not_a_rung() {
    let mut game = Game::new_full(2, 74, 46, 11, 250, 0, false);
    game.game_speed = crate::setup::GameSpeed::Online;
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
        game.remove_unit(settler);
    }
    game.current = 0;
    let land = game
        .map
        .tiles
        .values()
        .filter(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .count();
    let capacity = (2 + AdvancedAi::fog_land_estimate(&game, land) / LAND_GRAB_TILES_PER_CITY)
        .clamp(LAND_GRAB_CITY_FLOOR, LAND_GRAB_CITY_CEILING);
    assert!(
        capacity > PRODUCTION_CITY_TARGET_FLOOR + 1,
        "the league board holds more than the wide opening's floor: {capacity}"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    // These independently selected expansion treatments take precedence over
    // `land_grab`'s target. Withhold them so this fixture measures the land
    // grab against its era-paced control alone.
    live.disable_rapid_city_expansion_2();
    live.disable_city_target_meets_the_map();
    assert!(
        live.land_grab && live.base.land_grab,
        "the live seat carries the treatment in both settler routes"
    );
    let mut raw_land_grab = live.clone();
    raw_land_grab.shared_city_target = false;
    let mut rungs = AdvancedAi::new();
    rungs.enable_live_bridge();
    rungs.disable_rapid_city_expansion_2();
    rungs.disable_city_target_meets_the_map();
    rungs.disable_land_grab();
    rungs.shared_city_target = false;
    assert!(!rungs.land_grab && !rungs.base.land_grab);

    for turn in [1, 50, 100, 120, 170, 240] {
        game.turn = turn;
        assert_eq!(
            raw_land_grab.assess(&game, 0).desired_cities,
            capacity,
            "the land grab arithmetic wants the land at t{turn}"
        );
        assert_eq!(
            live.assess(&game, 0).desired_cities,
            capacity.clamp(SHARED_CITY_TARGET_FLOOR, SHARED_CITY_TARGET_CEILING,),
            "the live verifier bounds the land grab at t{turn}"
        );
        assert!(
            rungs.assess(&game, 0).desired_cities < capacity,
            "the rung clock wants less at t{turn}"
        );
    }
    // A one-city, population-one empire is still asked for the floor: the
    // land grab never reads below `LAND_GRAB_CITY_FLOOR`.
    game.turn = 1;
    game.cities.values_mut().for_each(|city| city.pop = 1);
    assert!(raw_land_grab.assess(&game, 0).desired_cities >= LAND_GRAB_CITY_FLOOR);

    assert!(!AdvancedAi::new().land_grab);
    assert!(!AdvancedAi::new().base.land_grab);
    assert!(!AdvancedAi::legacy().land_grab);
    assert!(!AdvancedAi::legacy().base.land_grab);
}

/// The land grab's window: a Settler must still repay before the turn
/// limit, whatever the lane. Under an assigned lane the stock window shuts
/// at `standard_duration(175)` — t116 Online — and run T104654Z then read
/// "7 cities of 8..11 wanted" for 130 turns without a settler.
#[test]
fn the_land_grab_settles_past_the_assigned_lanes_cutoff() {
    let (mut game, capital, _) = empire_with_a_capital(71_117);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.max_turns = 250;
    let mut targeted = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    game.turn = game.standard_duration(175);
    assert!(
        !targeted.settler_expansion_window_open(&game, 0, capital),
        "stock: the assigned lane's window is shut at t{}",
        game.turn
    );
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        science.settler_expansion_window_open(&game, 0, capital),
        "Science keeps a productive Settler window open past the old lane cutoff"
    );
    targeted.enable_land_grab();
    assert!(
        targeted.settler_expansion_window_open(&game, 0, capital),
        "the land grab keeps settling at t{}",
        game.turn
    );
    game.turn = 200;
    assert!(targeted.settler_expansion_window_open(&game, 0, capital));
    // But not once a settler cannot repay before the end.
    game.turn = game.max_turns - 2;
    assert!(!targeted.settler_expansion_window_open(&game, 0, capital));
}

/// The culled version one turned an exhausted safe-site search into a
/// Conquest plan. Version two never manufactures a war merely because the
/// settlement frontier is full.
#[test]
fn rapid_city_expansion_2_does_not_switch_to_conquest_after_easy_sites_are_full() {
    let (mut game, _capital, _) = empire_with_a_capital(11_192);
    game.at_war.clear();
    let rival_settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("the rival starts with a settler");
    let rival_position = game.units[&rival_settler].pos;
    game.found_city_for(1, rival_position, None);
    game.remove_unit(rival_settler);
    game.record_contact(0, 1);
    found_test_city(&mut game, 0);
    found_test_city(&mut game, 0);
    let occupied: BTreeSet<Pos> = game.cities.values().map(|city| city.pos).collect();
    for position in game.map.tiles.keys().copied() {
        if !occupied.contains(&position) {
            std::sync::Arc::make_mut(
                &mut std::sync::Arc::make_mut(&mut game.host).blocked_city_sites,
            )
            .insert(position);
        }
    }

    let mut ai = AdvancedAi::new();
    ai.enable_rapid_city_expansion_2();
    let selective = ai.assess(&game, 0);
    assert_ne!(
        selective.strategy,
        GrandStrategy::Conquest,
        "v2 does not manufacture a war merely because the settlement frontier is full"
    );
}

#[test]
fn wide_live_opening_does_not_mistake_fog_for_a_three_city_map() {
    let (mut game, capital, _) = empire_with_a_capital(71_116);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("ocean");
        tile.feature = None;
    }
    game.map
        .tiles
        .get_mut(&game.cities[&capital].pos)
        .unwrap()
        .terrain = crate::name!("grassland");

    let stock = AdvancedAi::new();
    assert_eq!(stock.assess(&game, 0).desired_cities, 3);

    let mut live = AdvancedAi::new();
    live.enable_wide_map_capacity();
    assert_eq!(
        live.assess(&game, 0).desired_cities,
        PRODUCTION_CITY_TARGET_FLOOR,
        "the live mirror's unrevealed terrain must not cap the opening at three cities"
    );
}

fn timed_war_fixture(seed: u64) -> (Game, u32, u32) {
    let seed = crate::rng::fixture_seed(&format!("TIMEDWAR{seed}"), seed);
    let mut game = Game::new_full(2, 28, 18, seed, 1_000, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each fixture major starts with a settler");
        let position = game.units[&settler].pos;
        capitals.push(game.found_city_for(pid, position, None));
        game.remove_unit(settler);
    }
    let capital_position = game.cities[&capitals[0]].pos;
    let second = found_nearby_test_city(&mut game, 0, capital_position);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    // Most tests exercise the generic upgrade line; unique replacement
    // behavior has its own explicit Rome fixture below.
    game.players[0].civ = "America".to_string();
    game.turn = 60;
    game.current = 0;
    (game, second, capitals[1])
}

fn timed_plan(
    game: &Game,
    objective: u32,
    tech: Name,
    assault: Name,
    predecessor: Option<Name>,
    breach: Option<Name>,
    phase: WarPhase,
) -> WarPlan {
    WarPlan {
        target_player: 1,
        objective_city: objective,
        breakthrough_tech: tech,
        assault_unit: assault,
        predecessor,
        breach_unit: breach,
        estimated_research_turns: 1,
        estimated_production_turns: 1,
        estimated_upgrade_gold: 0.0,
        estimated_march_turns: 1,
        phase,
        appointed_turn: game.turn.saturating_sub(10),
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: game.turn,
        recovery_assessments: 0,
    }
}

#[test]
fn production_units_keep_their_assigned_capture_city_across_turns() {
    let (mut game, _, objective) = timed_war_fixture(940_000);
    game.at_war.insert((0, 1));
    let target = game.cities[&objective].pos;
    let origin = game
        .wdisk(target, 4)
        .into_iter()
        .find(|position| g_is_open_land(&game, *position) && game.unit_ids_at(*position).is_empty())
        .expect("fixture needs an open land approach to the objective city");
    let unit = game.spawn_test_unit("warrior", 0, origin);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(objective),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    // Opt into the memory under test: `unit_objective_memory` left the
    // production defaults on 2026-08-14 (the war-half removal).
    ai.enable_unit_objective_memory();
    assert!(ai.base.unit_objective_memory);
    assert!(!AdvancedAi::legacy().base.unit_objective_memory);

    let _ = ai.advanced_military_step(&mut game, 0, unit, &plan);
    let first = ai
        .unit_memory(unit)
        .expect("production military unit receives the campaign assignment");
    assert!(matches!(
        first.objective,
        Some(crate::ai::UnitObjective::CaptureCity {
            city,
            target: remembered_target,
            started_turn,
            last_confirmed_turn,
        }) if city == objective
            && remembered_target == target
            && started_turn == game.turn
            && last_confirmed_turn == game.turn
    ));

    game.turn += 1;
    let _ = ai.advanced_military_step(&mut game, 0, unit, &plan);
    assert!(matches!(
        ai.unit_memory(unit).and_then(|memory| memory.objective),
        Some(crate::ai::UnitObjective::CaptureCity {
            started_turn,
            last_confirmed_turn,
            ..
        }) if started_turn + 1 == last_confirmed_turn
    ));
}

fn clear_military(game: &mut Game, pid: usize) {
    for unit in game.player_unit_ids(pid) {
        if game.rules.units[game.units[&unit].kind].class == "military" {
            game.remove_unit(unit);
        }
    }
}

fn g_is_open_land(game: &Game, position: Pos) -> bool {
    game.map.get(position).is_some_and(|tile| {
        game.rules.is_passable(tile)
            && !game.rules.is_water(tile)
            && game.city_at(position).is_none()
    })
}

#[test]
fn charged_special_improvers_stay_on_the_serial_improvement_path_until_spent() {
    let mut game = Game::new_full(2, 30, 18, 940_000, 120, 0, false);
    let position = game.units[&game.player_unit_ids(0)[0]].pos;
    let ai = AdvancedAi::new();

    for kind in ["toa", "legion", "nau"] {
        let unit = game.spawn_test_unit(kind, 0, position);
        assert!(
                !ai.unit_uses_general_planner(&game, unit),
                "a charged {kind} must reach serial improvement planning before the parallel combat planner"
            );
        game.units.get_mut(&unit).unwrap().charges = 0;
        assert!(
            ai.unit_uses_general_planner(&game, unit),
            "a spent {kind} should return to its ordinary military planner"
        );
    }
}

#[test]
fn charged_toa_attacks_an_adjacent_enemy_before_building_a_pa() {
    let (mut game, city, _) = empire_with_a_capital(940_001);
    let position = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .expect("the capital owns a usable improvement tile");
    {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let enemy_position = game
        .nbrs(position)
        .into_iter()
        .find(|neighbor| {
            game.map.get(*neighbor).is_some_and(|tile| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && game.city_at(*neighbor).is_none()
                    && game.unit_ids_at(*neighbor).is_empty()
            })
        })
        .expect("the Pa site has an adjacent open land tile");
    game.players[0].civ = "Maori".to_string();
    let toa = game.spawn_test_unit("toa", 0, position);
    let enemy = game.spawn_test_unit("warrior", 1, enemy_position);
    game.units.get_mut(&enemy).unwrap().hp = 1;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();

    assert!(game
        .valid_improvements(0, position)
        .contains(&crate::name!("maori_pa")));
    assert!(ai.advanced_military_step(&mut game, 0, toa, &plan));
    assert!(
        !game.units.contains_key(&enemy),
        "an adjacent kill must outrank spending the Toa's improvement charge"
    );
    assert!(game.map.tiles[&position].improvement.is_none());
}

#[test]
fn timed_war_chooser_appoints_the_earliest_excellent_unlock() {
    let (game, _, _) = timed_war_fixture(940_002);
    let ai = AdvancedAi::new();
    let plan = ai
        .choose_war_plan(&game, 0)
        .expect("the long-horizon fixture has a routeable excellent power spike");
    assert_eq!(plan.breakthrough_tech, crate::name!("military_tactics"));
    assert_eq!(plan.assault_unit, crate::name!("pikeman"));
    assert!(
        game.rules.units[plan.assault_unit].strength
            < game.rules.units["giant_death_robot"].strength,
        "the chooser minimizes the qualifying research path instead of naming the end-tree maximum"
    );
}

#[test]
fn timed_war_reserves_the_exact_bill_then_upgrades_before_movement() {
    let (mut game, home, objective) = timed_war_fixture(940_007);
    clear_military(&mut game, 0);
    let position = game.cities[&home].pos;
    for _ in 0..TIMED_WAR_BODIES {
        game.spawn_test_unit("warrior", 0, position);
    }
    let mut ai = AdvancedAi::new();
    ai.timed_war = true;
    ai.war_plan = Some(timed_plan(
        &game,
        objective,
        crate::name!("iron_working"),
        crate::name!("swordsman"),
        Some(crate::name!("warrior")),
        None,
        WarPhase::Research,
    ));
    let bill = ai.war_upgrade_bill(&game, 0, ai.war_plan.as_ref().unwrap());
    assert!(bill > 0.0);
    game.players[0].gold = 100.0 + 25.0 * game.player_city_ids(0).len() as f64 + bill;
    assert_eq!(ai.war_treasury_floor(&game, 0), game.players[0].gold);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 80.0);
    game.players[0].techs.insert(crate::name!("iron_working"));
    ai.execute_war_upgrades(&mut game, 0);
    assert_eq!(
        game.player_unit_ids(0)
            .into_iter()
            .filter(|unit| game.units[unit].kind == "swordsman")
            .count(),
        TIMED_WAR_BODIES
    );
    assert_eq!(ai.war_status.ready_bodies, TIMED_WAR_BODIES);
    assert!(
        game.player_unit_ids(0)
            .into_iter()
            .filter(|unit| game.units[unit].kind == "swordsman")
            .all(|unit| game.units[&unit].pos == position),
        "the dedicated modernization pass runs before the movement phase"
    );
}

#[test]
fn timed_war_breach_requirement_tracks_real_walls() {
    let (mut game, _, objective) = timed_war_fixture(940_008);
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.war_breach_requirement(&game, 0, &game.cities[&objective]),
        Some(None)
    );
    game.cities.get_mut(&objective).unwrap().wall_hp = 100;
    game.players[0].techs.insert(crate::name!("engineering"));
    let position = game.cities[&game.player_city_ids(0)[0]].pos;
    game.spawn_test_unit("catapult", 0, position);
    assert_eq!(
        ai.war_breach_requirement(&game, 0, &game.cities[&objective]),
        Some(Some(crate::name!("catapult")))
    );
}

#[test]
fn timed_war_invalidation_clears_every_floor_and_reserve() {
    let (mut game, _, objective) = timed_war_fixture(940_011);
    let mut ai = AdvancedAi::new();
    ai.timed_war = true;
    ai.peace_until = u32::MAX;
    ai.war_plan = Some(timed_plan(
        &game,
        objective,
        crate::name!("military_tactics"),
        crate::name!("pikeman"),
        None,
        None,
        WarPhase::Research,
    ));
    game.cities.get_mut(&objective).unwrap().owner = 0;
    ai.maintain_war_plan(&game, 0);
    assert!(ai.war_plan.is_none());
    assert_eq!(ai.war_status, WarPackageStatus::default());
    assert_eq!(ai.war_treasury_floor(&game, 0), 0.0);
    assert_eq!(ai.war_census.aborts["objective changed owner"], 1);
}

/// ★★★★ Several viable caravels existed in run
/// civvis-20260816T223457Z, but only the lowest-id one was assigned to
/// explore; the others stood down or circled while six city-states stayed
/// uncontacted. See `BasicAi::naval_recon` and `naval_explorer`. A lone
/// unlinked ship on an unexplored sea explores; a spare eligible hull joins
/// it; a charted sea has none; the withheld arm names none.
#[test]
fn up_to_two_eligible_ships_on_an_unexplored_sea_are_the_empires_explorers() {
    // At war: the wartime unit path is the one the live seat spends most
    // of its turns in, and it is where a ship never explored before.
    let mut game = Game::new_full(2, 20, 14, 71_004, 30, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.at_war.insert((0, 1));
    game.current = 0;
    game.players[0].techs.insert(crate::name!("sailing"));
    // A water tile the galley can actually sail out of (coast, not an
    // ocean it cannot enter yet): probe candidates on the board.
    let mut waters: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_water(tile) && game.rules.is_passable(tile))
        .map(|(position, _)| *position)
        .collect();
    waters.sort_unstable();
    let mut placed = None;
    for water in waters {
        let galley = game.spawn_test_unit("galley", 0, water);
        if game
            .nbrs(water)
            .into_iter()
            .any(|n| game.can_move(galley, n))
        {
            placed = Some((water, galley));
            break;
        }
        game.remove_unit(galley);
    }
    let (water, galley) = placed.expect("some water tile lets a galley sail");
    // Only the ship's own neighbourhood is known; the rest of the sea is dark.
    let near: Vec<Pos> = game.wdisk(water, 2);
    game.players[0].explored.clear();
    game.players[0].explored.extend(near);

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    // The Firaxis order adapter also commits explorers to separated fog
    // goals, so exercise the two-hull branch under its shipped settings.
    live.enable_explore_commit();
    assert!(live.naval_recon(), "the live seat carries the treatment");
    assert_eq!(
        live.naval_explorer(&game, 0),
        vec![galley],
        "the lone ship explores"
    );

    // A second hull joins the first. Both are already built, unlinked, and
    // can chart; this does not ask production for another one.
    let second = game.spawn_test_unit("galley", 0, water);
    let mut expected = vec![galley, second];
    expected.sort_unstable();
    assert_eq!(live.naval_explorer(&game, 0), expected);

    // The roster is capped by id, not by the order a later scan happens to
    // encounter its hulls in.  A third viable Galley must not trigger another
    // waterway walk or displace either of the two established explorers.
    let third = game.spawn_test_unit("galley", 0, water);
    assert!(third > second, "test setup must create increasing unit ids");
    assert_eq!(
        live.naval_explorer(&game, 0),
        expected,
        "the two lowest-id viable ships remain the bounded sea-scout roster"
    );

    // The withheld arm at war leaves the same ship where it is: the war
    // path never explored before this treatment.
    {
        let mut idle = game.clone();
        let idle_galley = idle.units.keys().copied().min().unwrap();
        let start = idle.units[&idle_galley].pos;
        let mut withheld = AdvancedAi::new();
        withheld.enable_live_bridge_universe();
        withheld.disable_naval_recon();
        let plan = withheld.assess(&idle, 0);
        let _ =
            withheld.advanced_military_step_with_decline(&mut idle, 0, idle_galley, &plan, false);
        assert_eq!(
            idle.units[&idle_galley].pos, start,
            "without the treatment the war path does not send the ship exploring"
        );
    }

    let plan = live.assess(&game, 0);
    let before = game.units[&galley].pos;
    let explored_before = game.players[0].explored.len();
    assert!(
        live.advanced_military_step_with_decline(&mut game, 0, galley, &plan, false),
        "the explorer acts"
    );
    let after = game.units[&galley].pos;
    assert!(
        after != before || game.players[0].explored.len() > explored_before,
        "it moved toward the dark water ({before:?} -> {after:?})"
    );
    let plan = live.assess(&game, 0);
    let second_before = game.units[&second].pos;
    let explored_before = game.players[0].explored.len();
    assert!(
        live.advanced_military_step_with_decline(&mut game, 0, second, &plan, false),
        "the second explorer acts"
    );
    assert!(
        game.units[&second].pos != second_before
            || game.players[0].explored.len() > explored_before,
        "the second hull also moves toward dark water"
    );

    // A charted sea has no explorer; the withheld arm names none.
    let mut charted = game.clone();
    let all: Vec<Pos> = charted.map.tiles.keys().copied().collect();
    charted.players[0].explored.extend(all);
    assert!(live.naval_explorer(&charted, 0).is_empty());
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge_universe();
    withheld.disable_naval_recon();
    assert!(withheld.naval_explorer(&game, 0).is_empty());
    // Production carries the fleet since the 2026-08-17 promotion; the
    // frozen anchor still sails nothing.
    assert!(AdvancedAi::new().naval_recon());
    assert!(!AdvancedAi::legacy().naval_recon());
}

/// ★★★★★ THE ARM WAS DEAD ON THE SEAT IT WAS BUILT FOR. Every test above
/// runs on a native board, where the whole sea exists and `explored` is the
/// part of it the seat has looked at. The Civilization VI mirror writes only
/// the plots the host revealed, `explored` IS that set, and the rest of the
/// world is `unknown` terrain — not water — so "a water tile outside
/// `explored`" was false on every live turn of every live game: 25 runs on
/// 2026-08-18, zero sea-scout reservations, and run `civvis-20260818T225716Z`
/// at t169 with Cartography and Square Rigging in hand, a coastal Ostia since
/// t44, 559 of 3404 plots seen, two of five rivals met, and NO SHIP EVER
/// BUILT. On a mirrored board the arm now reads the sea's frontier — the fog
/// the mirror grows past charted water — reserves the hull, and sails it.
#[test]
fn on_a_mirrored_board_the_sea_scout_arm_reads_the_fog_past_charted_water() {
    use crate::mirror::{apply_explored, grow_frontier, rebuild_game, Snapshot, TilesChunk};
    let center = crate::hex::offset_to_axial(12, 10);
    let mut plots = Vec::new();
    for y in 0..24 {
        for x in 0..24 {
            let here = crate::hex::offset_to_axial(x, y);
            let d = crate::hex::distance(here, center);
            let terrain = match d {
                0..=1 => "TERRAIN_GRASS",
                2..=4 => "TERRAIN_COAST",
                _ => continue,
            };
            plots.push(serde_json::json!({"x": x, "y": y, "t": terrain}));
        }
    }
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn": 44, "width": 24, "height": 24, "chunk": 1, "plots": plots,
    }))
    .expect("the fixture chunk parses like a mod export");
    let snapshot = Snapshot::from_chunks(&[chunk]);
    let mut game = rebuild_game(&snapshot, 4, 7);
    // The rebuilt board keeps the generated seats' opening units; the mirror
    // proper replaces them with the host's roster. Clear them so the only
    // hostile in sight is the one this fixture places, which is none.
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    apply_explored(&mut game, &snapshot);
    game.players[0].techs.insert(crate::name!("sailing"));
    // The city stands on the island's rim, its centre touching the coast.
    let rim = game
        .nbrs(center)
        .into_iter()
        .min()
        .expect("the island has a rim");
    let city = game.place_city(0, rim, None);
    assert!(crate::ai::BasicAi::empire_is_coastal(&game, 0));
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    // The Firaxis order adapter commits explorers to fog goals; run under
    // its shipped settings so the held goal can be read back.
    live.enable_explore_commit();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };

    // The board as every live game saw it: no frontier at the water's edge.
    // Nothing reads as unseen water, so nothing is missing and nothing sails.
    assert!(
        !live.base.naval_recon_is_the_missing_arm(&game, 0),
        "with no sea frontier the world reads as charted — the live seat's dead gate"
    );
    let shore = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .max_by_key(|pos| (crate::hex::distance(*pos, center), *pos))
        .expect("the island has charted coast");
    let galley = game.spawn_test_unit("galley", 0, shore);
    assert!(live.naval_explorer(&game, 0).is_empty());
    game.remove_unit(galley);

    // The mirror grows the sea's prior past the charted water.
    grow_frontier(&mut game, &snapshot, 6);
    assert!(crate::ai::BasicAi::unseen_water_remains(&game, 0));
    assert!(
        live.base.naval_recon_is_the_missing_arm(&game, 0),
        "fog past the coast and no hull afloat: the sea scout is the missing arm"
    );

    // V3 aligns the advanced reservation path with the Basic picker: when a
    // land eye is also missing, the broader continental frontier takes the
    // one idle queue before the sea scout. Keep this on a clone so the v1
    // mirror regression below still proves that its ordinary reservation is
    // available.
    let mut land_gap = game.clone();
    land_gap.players[0].explored.remove(&center);
    let mut land_first = AdvancedAi::new();
    land_first.enable_live_bridge_universe();
    land_first.enable_naval_recon_3();
    assert!(
        land_first.base.recon_is_the_missing_arm(&land_gap, 0),
        "the fixture gives v3 an uncharted land frontier as well as the sea fog"
    );
    land_first.reserve_idle_naval_recon(&mut land_gap, 0, &plan);
    assert!(
        land_gap.cities[&city].queue.is_empty(),
        "v3 leaves the idle coastal queue for the simultaneous land eye"
    );
    land_first.reserve_idle_land_recon(&mut land_gap, 0, &plan);
    assert!(
        matches!(
            land_gap.cities[&city].queue.first(),
            Some(Item::Unit { unit }) if unit == "scout"
        ),
        "the land scout can claim the queue that v3 declined"
    );

    live.reserve_idle_naval_recon(&mut game, 0, &plan);
    assert!(
        matches!(
            game.cities[&city].queue.first(),
            Some(Item::Unit { unit }) if game.rules.units[unit].domain.as_deref() == Some("sea")
        ),
        "the idle coastal city lays the hull down: {:?}",
        game.cities[&city].queue
    );

    // And a hull on the shore is the empire's explorer, sailing for the fog.
    let galley = game.spawn_test_unit("galley", 0, shore);
    assert_eq!(live.naval_explorer(&game, 0), vec![galley]);
    assert!(
        !live.base.naval_recon_is_the_missing_arm(&game, 0),
        "one eye afloat completes the peacetime arm"
    );
    // At peace — no major at war, no raider at home — which is the path that
    // never sailed a ship before: `BasicAi::military_step`'s enemy list holds
    // the barbarian seat on every turn, so it took the hull to
    // `peacetime_step` at war, where a non-Recon unit never explores.
    let journal = crate::reasoning::Journal::recording();
    live.attach_journal(journal.handle());
    let plan = live.assess(&game, 0);
    let before = game.units[&galley].pos;
    let explored_before = game.players[0].explored.len();
    assert!(
        live.advanced_military_step_with_decline(&mut game, 0, galley, &plan, false),
        "the explorer acts"
    );
    let after = game.units[&galley].pos;
    assert!(
        after != before || game.players[0].explored.len() > explored_before,
        "it sailed toward the fog at peace ({before:?} -> {after:?})"
    );
    let goal = live
        .base
        .explore_goal
        .borrow()
        .get(&galley)
        .map(|(goal, _)| *goal);
    let said: Vec<String> = journal
        .since(0)
        .thoughts
        .iter()
        .map(|t| format!("{} | {}", t.headline, t.detail))
        .collect();
    let goal = goal.unwrap_or_else(|| {
        panic!("the committed explorer holds a goal; {before:?} -> {after:?}, journal {said:#?}")
    });
    let tile = &game.map.tiles[&goal];
    assert!(
        game.rules.is_unknown(tile) && tile.assumed_navigable,
        "and the goal is the sea's frontier, not charted water: {goal:?}"
    );
}

#[test]
fn a_wartime_naval_recon_arm_reserves_one_idle_coastal_city() {
    let mut game = Game::new_full(2, 30, 18, 71_003, 100, 0, false);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the first major starts with a Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("the fixture founds a capital");
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let city = game.player_city_ids(0)[0];
    let city_pos = game.cities[&city].pos;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let mut waterway = Vec::new();
    let mut current = city_pos;
    for distance in 1..=super::super::NAVAL_RECON_MIN_WATERWAY_TILES {
        current = game
            .nbrs(current)
            .into_iter()
            .find(|pos| {
                game.map.tiles.contains_key(pos) && game.wdist(city_pos, *pos) == distance as i32
            })
            .expect("an interior city has a straight coastal launch route");
        game.map.tiles.get_mut(&current).unwrap().terrain = crate::name!("coast");
        waterway.push(current);
    }
    game.players[0].explored.remove(waterway.last().unwrap());
    game.players[0].techs.insert(crate::name!("sailing"));
    game.at_war.insert((0, 1));
    game.spawn_test_unit("galley", 1, *waterway.last().unwrap());
    game.spawn_test_unit("galley", 0, waterway[0]);

    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(live.base.naval_recon_is_the_missing_arm(&game, 0));

    // The spare eye must not leapfrog the shared recovery rule. One
    // existing Galley covers the emergency-garrison exception on this
    // one-city war, so a bankrupt empire repairs its balance first.
    let mut bankrupt = game.clone();
    bankrupt.players[0].gold = 0.0;
    bankrupt.players[0].gold_per_turn = -1.0;
    assert!(live.live_war_economy_requires_recovery(&bankrupt, 0, &live.counts(&bankrupt, 0)));
    live.reserve_idle_naval_recon(&mut bankrupt, 0, &plan);
    assert!(
        bankrupt.cities[&city].queue.is_empty(),
        "a naval scout cannot bypass the live war-economy recovery path"
    );

    // Production reserves the hull too since the 2026-08-17 promotion;
    // only the frozen anchor keeps the historical empty queue.
    let mut frozen_game = game.clone();
    let frozen = AdvancedAi::legacy();
    frozen.reserve_idle_naval_recon(&mut frozen_game, 0, &plan);
    assert!(
        frozen_game.cities[&city].queue.is_empty(),
        "the frozen controller does not reserve a naval scout"
    );

    live.reserve_idle_naval_recon(&mut game, 0, &plan);
    assert!(matches!(
        game.cities[&city].queue.first(),
        Some(Item::Unit { unit }) if unit == "galley"
    ));
    live.reserve_idle_naval_recon(&mut game, 0, &plan);
    assert_eq!(
        game.cities[&city]
            .queue
            .iter()
            .filter(|item| matches!(item, Item::Unit { unit } if unit == "galley"))
            .count(),
        1,
        "the queued hull completes the bounded second-eye reservation"
    );
}

#[test]
fn a_lake_bound_ship_yields_the_naval_explorer_job_to_an_open_water_hull() {
    let mut game = Game::new_full(2, 20, 14, 71_002, 30, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.players[0].techs.insert(crate::name!("sailing"));
    game.players[0].explored.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let city_positions: Vec<Pos> = game.cities.values().map(|city| city.pos).collect();
    let interiors: Vec<Pos> = game
        .map
        .tiles
        .values()
        .filter(|tile| {
            game.wdisk(tile.pos, 4).len() == 61
                && city_positions
                    .iter()
                    .all(|city| game.wdist(*city, tile.pos) >= 5)
        })
        .map(|tile| tile.pos)
        .collect();
    let lake_centre = interiors[0];
    let open_origin = interiors
        .iter()
        .copied()
        .find(|pos| game.wdist(lake_centre, *pos) >= 8)
        .expect("a separate interior patch for open water");

    let lake_neighbors = game.nbrs(lake_centre);
    let lake_first = lake_neighbors[0];
    let lake_second = lake_neighbors
        .into_iter()
        .find(|pos| *pos != lake_first && game.wdist(lake_first, *pos) == 1)
        .expect("the lake has two adjacent shore tiles");
    for pos in [lake_first, lake_second] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }

    let mut open_water = Vec::new();
    let mut current = open_origin;
    for distance in 1..=super::super::NAVAL_RECON_MIN_WATERWAY_TILES {
        current = game
            .nbrs(current)
            .into_iter()
            .find(|pos| game.wdist(open_origin, *pos) == distance as i32)
            .expect("the open route stays inside the map");
        game.map.tiles.get_mut(&current).unwrap().terrain = crate::name!("coast");
        open_water.push(current);
    }

    // Spawn the stranded hull first: it has the smaller id, which is the
    // exact ordering that used to starve the later, useful scout.
    let trapped = game.spawn_test_unit("galley", 0, lake_first);
    let free = game.spawn_test_unit("galley", 0, open_water[0]);
    assert!(
        !BasicAi::naval_recon_ship_can_chart(&game, 0, trapped)
            && BasicAi::naval_recon_ship_can_chart(&game, 0, free),
        "the fixture separates a two-hex lake from an open coastal route"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert_eq!(
        live.naval_explorer(&game, 0),
        vec![free],
        "a trapped lower-id Galley cannot take the explorer job from the open-water hull"
    );
}

/// The frozen controllers must keep buying exactly as they always have.
#[test]
fn the_default_controller_keeps_the_faith_army_ungated() {
    let mut game = Game::new(2, 20, 14, 91_502, 80, 0);
    let unit = game
        .rules
        .units
        .iter()
        .find(|(_, spec)| spec.class == "military" && spec.maintenance > 0.0)
        .map(|(name, _)| name.to_string())
        .expect("the ruleset has a military unit that costs upkeep");
    game.players[0].gold = 5.0;
    game.players[0].gold_per_turn = -3.0;

    for frozen in [AdvancedAi::new(), AdvancedAi::legacy()] {
        assert!(!frozen.solvent_faith_army);
        assert!(
            frozen.faith_military_is_affordable(&game, 0, &unit),
            "a tournament controller must not change what it buys"
        );
    }
    let mut live = AdvancedAi::new();
    live.enable_solvent_faith_army();
    assert!(
        !live.faith_military_is_affordable(&game, 0, &unit),
        "precondition: the same board DOES refuse once the gate is enabled"
    );
}

/// ⚠ **What the production constructor turns on, and what each part cost
/// to establish.** The assertions below pin the bundle; this ledger records
/// which parts of it have an individual outcome number, because the pin
/// alone cannot tell a measured component from an assumed one.
///
/// | flag | individual evidence |
/// |---|---|
/// | `bounded_recovery` | **NULL over 600 maps** on two disjoint seeds; removed from production 2026-08-17. The live bridge and explicit evaluator treatments retain the flag. |
/// | `city_target_floor = 6` | **REMOVED 2026-08-10.** Withholding it passed the promotion matrix — deployment-online 55.9%, Elo +41 (CI +7..+76), p=0.0000; compact-standard flat. Its solo axis had already measured null (49.6%, Elo −3, p=0.9007) before it shipped inside this composite. |
/// | `envoy_priority`, `adjacency_site_planning`, `settler_commit`, `research_economy`, `plan_city_target`, `amenity_districts`, `siege_muster`, `unit_objective_memory` | no individual outcome number located in `docs/EVAL.md`. |
///
/// A composite may legitimately pass a gate while a component is null on
/// its own, and the 2026-08-01 promotion was such a composite. The two
/// confirmed nulls above are now out of the production constructor; what
/// remains is that **most of the retained bundle has never been priced
/// apart**, and `disable_bounded_recovery`'s own doc already named that as
/// the failure mode: *"Every flag in
/// `enable_live_bridge` needs one of these or it ships unmeasured — which
/// is how five repairs reached deployment without a single outcome
/// number."*
///
/// ⚠ Adding a flag here without a withhold arm repeats it. And note the
/// trap that cost an evaluation on 2026-08-10: because this constructor
/// sets these, an arm built as `AdvancedAi::new()` **plus** one of them is a
/// byte-identical no-op. Withhold, do not add.
/// Every *retained* default this session made withholdable must be OFF on
/// the frozen anchor, and ON in production. Measured-null defaults are
/// asserted separately below so a retired arm cannot silently return.
///
/// The re-pins for those withholds were justified by comments reasoning
/// about call paths. A comment claiming a flag cannot reach the anchor is
/// worth exactly what the comment claiming native games leave
/// `bounded_recovery` disabled was worth — that one was false, and finding
/// out cost an evaluation. `the_repair_bundle_cannot_reach_the_frozen_anchor`
/// in `main.rs` makes the same argument by assertion for the engine-repair
/// bundle; this is its counterpart for the five defaults.
///
/// Both halves matter. OFF on `legacy()` is what makes a withhold arm
/// unable to move a rating anchor. ON in the relevant production
/// constructor is what makes a withhold the *only* way to price a retained
/// flag — an arm built as `new()` plus one of these is a byte-identical
/// no-op, which is how three arms in `elo.rs` came to measure nothing.
#[test]
fn the_withholdable_defaults_are_off_on_the_anchor_and_on_in_production() {
    let frozen = AdvancedAi::legacy();
    let production = AdvancedAi::new();
    for (flag, on_anchor, in_production) in [
        (
            "settlement_safety",
            frozen.settlement_safety,
            production.settlement_safety,
        ),
        (
            "battlefront_observation",
            frozen.battlefront_observation,
            production.battlefront_observation,
        ),
        (
            "amenity_districts",
            frozen.base.amenity_districts,
            production.base.amenity_districts,
        ),
        (
            "hut_collection",
            frozen.base.hut_collection,
            production.base.hut_collection,
        ),
        (
            "explore_commit",
            frozen.base.explore_commit,
            production.base.explore_commit,
        ),
        (
            "village_seeking",
            frozen.base.village_seeking,
            production.base.village_seeking,
        ),
        (
            "recon_replacement",
            frozen.base.recon_replacement,
            production.base.recon_replacement,
        ),
        (
            "naval_recon",
            frozen.base.naval_recon,
            production.base.naval_recon,
        ),
        (
            "come_ashore",
            frozen.base.come_ashore,
            production.base.come_ashore,
        ),
    ] {
        assert!(
                !on_anchor,
                "{flag} is on for advanced_v1: a withhold arm for it can move                  the frozen rating anchor, and the source-contract re-pin that                  called itself free is not"
            );
        assert!(
                in_production,
                "{flag} is off in production, so `advanced_without_{flag}` is a                  byte-identical no-op and measures nothing"
            );
    }
    // The four war flags left production on 2026-08-14 (the war-half
    // withhold passed the corrected-gate matrix: +38, CI +10..+66, seed
    // stream 18000000; see `promoted_policy_envoy`). Off in BOTH
    // constructors now: their withhold arms are declared aliases of
    // `advanced`, and the re-addition treatment is `advanced_war_half`.
    // One flag is left; the destructure keeps the table shape, so re-adding a
    // row is a `for ... in [a, b]` again rather than a rewrite.
    let (flag, on_anchor, in_production) = (
        "unit_objective_memory",
        frozen.base.unit_objective_memory,
        production.base.unit_objective_memory,
    );
    assert!(
        !on_anchor,
        "{flag} is on for advanced_v1: the war-half removal re-pinned                  the source contract as behaviour-free for the anchor, and                  this is the assertion that keeps that claim honest"
    );
    assert!(
        !in_production,
        "{flag} is on in production: the war-half removal shipped on a                  corrected-gate PASS, so turning it back on needs its own                  matrix run through `advanced_war_half`, not a default"
    );
}

#[test]
fn advanced_settlers_wait_out_a_visible_hostile_capture_envelope() {
    let mut game = Game::new(2, 20, 14, 91_481, 80, 0);
    let (hostile_pos, civilian_step) = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .find_map(|(pos, _)| {
            game.nbrs(*pos)
                .into_iter()
                .find(|next| {
                    game.map.get(*next).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                })
                .map(|next| (*pos, next))
        })
        .expect("map has adjacent land");
    game.spawn_test_unit("settler", 0, civilian_step);
    game.spawn_test_unit("warrior", 1, hostile_pos);
    game.at_war.insert((0, 1));
    let ai = AdvancedAi::new();
    let visible = ai.battlefront_visibility(&game, 0);

    assert!(
        ai.settlement_tile_risk(&game, 0, None, civilian_step, &visible) > SETTLER_STEP_RISK_LIMIT
    );
    game.at_war.clear();
    assert_eq!(
        ai.settlement_tile_risk(&game, 0, None, civilian_step, &visible),
        0.0
    );
}

/// A hostile warship beside the shore threatens a settler standing on the
/// coast — and only there: the same ship is nothing to a settler inland,
/// and a coastal tile with no ship in reach reads as quiet.
#[test]
fn a_warship_off_the_coast_threatens_a_settler_on_the_shore_and_nowhere_inland() {
    let mut game = Game::new(2, 20, 14, 91_481, 80, 0);
    // A land tile with a water neighbour (the shore) and a land tile with
    // no water within two hexes (inland).
    let is_land = |game: &Game, p: Pos| {
        game.map
            .get(p)
            .is_some_and(|t| game.rules.is_passable(t) && !game.rules.is_water(t))
    };
    let is_water = |game: &Game, p: Pos| game.map.get(p).is_some_and(|t| game.rules.is_water(t));
    let mut lands: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| is_land(&game, *p))
        .collect();
    lands.sort_unstable();
    let (shore, sea) = lands
        .iter()
        .copied()
        .find_map(|p| {
            game.nbrs(p)
                .into_iter()
                .find(|n| is_water(&game, *n))
                .map(|n| (p, n))
        })
        .expect("map has a shore");
    let inland = lands
        .iter()
        .copied()
        .find(|p| game.wdisk(*p, 2).into_iter().all(|q| !is_water(&game, q)))
        .expect("map has inland ground");
    let galley = game.spawn_test_unit("galley", 1, sea);
    // Our own settler on the shore, so the ship is in plain sight.
    game.spawn_test_unit("settler", 0, shore);
    game.at_war.insert((0, 1));
    let ai = AdvancedAi::new();
    let visible = ai.battlefront_visibility(&game, 0);
    assert!(game.sees(&visible, sea), "fixture: the ship is in sight");

    assert!(
        ai.settlement_tile_risk(&game, 0, None, shore, &visible) > SETTLER_STEP_RISK_LIMIT,
        "a galley beside the shore can take a civilian standing on it — the step is refused"
    );
    assert_eq!(
        ai.settlement_tile_risk(&game, 0, None, inland, &visible),
        0.0,
        "the same ship is no threat to a settler with no water in reach"
    );
    game.remove_unit(galley);
    assert_eq!(
        ai.settlement_tile_risk(&game, 0, None, shore, &visible),
        0.0,
        "a shore with no ship in reach is quiet"
    );
}

#[test]
fn battlefront_frame_keeps_later_reveals_out_of_turn_start_planning() {
    let mut game = Game::new_full(2, 30, 18, 411_009, 120, 0, false);
    let mut ai = AdvancedAi::new();
    let start = game.player_vision_now(0);
    let hidden = game
        .map
        .tiles
        .values()
        .filter(|tile| {
            !game.sees(&start, tile.pos)
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(tile.pos).is_none()
                && game.unit_ids_at(tile.pos).is_empty()
        })
        .map(|tile| tile.pos)
        .next()
        .expect("test map needs a hidden passable tile");
    let enemy = game.spawn_test_unit("warrior", 1, hidden);
    ai.capture_battlefront_frame(&game, 0);
    assert!(!ai.battlefront_unit_visible(&game, 0, enemy));

    let scout_positions =
        game.wdisk(hidden, 2)
            .into_iter()
            .filter(|position| {
                *position != hidden
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .collect::<Vec<_>>();
    let scout = scout_positions
        .into_iter()
        .find_map(|position| {
            let scout = game.spawn_test_unit("scout", 0, position);
            if game.sees(&game.player_vision_now(0), hidden) {
                Some(scout)
            } else {
                game.remove_unit(scout);
                None
            }
        })
        .expect("a nearby scout must be able to reveal the hidden tile");
    assert!(game.sees(&game.player_vision_now(0), hidden));
    assert!(game.unit_visible_to(enemy, 0));
    assert!(game.units.contains_key(&scout));
    assert!(
        !game.sees(&ai.battlefront_visibility(&game, 0), hidden)
            && !ai.battlefront_unit_visible(&game, 0, enemy),
        "a unit that an earlier move reveals is not part of the turn-start frame"
    );

    ai.battlefront_frame = None;
    assert!(game.sees(&ai.battlefront_visibility(&game, 0), hidden));
    assert!(ai.battlefront_unit_visible(&game, 0, enemy));
}

/// The screen-flagged gene repairs of 2026-08-19: each gate that was measured
/// causing losses now needs its firing condition, and stands down without it.
mod flagged_gene_repairs {
    use super::*;

    /// `housing-research`: one capped city out of many no longer owns the
    /// research slot; a majority-capped empire whose relief is already
    /// producible leaves it to production; only a tech-bound, empire-binding
    /// cap forces the goal.
    ///
    /// One fresh board per assertion: `producible_items` is memoized per
    /// city, and a test that hand-inserts a tech between two calls would
    /// read the first call's cached list.
    #[test]
    fn housing_research_needs_an_empire_binding_tech_bound_cap() {
        let board = |capped: usize, pottery: bool| {
            let mut g = Game::new_full(2, 24, 16, 61, 80, 0, false);
            if pottery {
                let granary_tech = g.rules.buildings[&crate::name!("granary")]
                    .tech
                    .expect("granary has a tech");
                g.players[0].techs.insert(granary_tech);
            }
            let cities = [
                found_test_city(&mut g, 0),
                found_test_city(&mut g, 0),
                found_test_city(&mut g, 0),
            ];
            for cid in cities.into_iter().take(capped) {
                let housing = g.city_housing(&g.cities[&cid]);
                g.cities.get_mut(&cid).unwrap().pop = housing.ceil() as i32 + 1;
            }
            g
        };
        let mut ai = AdvancedAi::new();
        ai.enable_housing_research();
        assert_eq!(
            ai.unreachable_housing_tech(&board(0, false), 0),
            None,
            "nobody capped: no goal"
        );
        assert_eq!(
            ai.unreachable_housing_tech(&board(1, false), 0),
            None,
            "one capped city of three must not own the research slot"
        );
        assert!(
            ai.unreachable_housing_tech(&board(2, false), 0).is_some(),
            "a majority-capped, tech-bound empire researches toward housing"
        );
        assert_eq!(
            ai.unreachable_housing_tech(&board(2, true), 0),
            None,
            "a granary the capped cities can already order is production's job"
        );
    }
}

fn found_test_city(game: &mut Game, pid: usize) -> u32 {
    let position = game
        .map
        .tiles
        .values()
        .filter(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.district.is_none()
                && tile.wonder.is_none()
                && tile.owner_city.is_none()
                && game.city_at(tile.pos).is_none()
                && game.unit_ids_at(tile.pos).is_empty()
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, tile.pos) >= 4)
        })
        .map(|tile| tile.pos)
        .next()
        .expect("test map needs another legal city site");
    let settler = game.spawn_test_unit("settler", pid, position);
    game.current = pid;
    game.apply(pid, &Action::FoundCity { unit: settler })
        .unwrap();
    game.city_at(position).unwrap()
}

// One test district helper in the repository. The body that stood here was
// byte-identical to `game::install_test_district`, and two copies of a fixture
// builder drift in exactly the way that makes a suite disagree with itself.
use crate::game::install_test_district as install_ai_test_district;

fn install_test_holy_site(game: &mut Game, city: u32) {
    install_ai_test_district(game, city, "holy_site");
    game.cities.get_mut(&city).unwrap().buildings =
        vec![crate::name!("shrine"), crate::name!("temple")];
}

/// A ready-to-fire late-game board with a hard conventional target and a
/// separate rival Spaceport.  The second city sits inside the ordinary ICBM
/// range but outside either city's blast disk, so the doctrine has to choose
/// rather than receiving an accidental two-city strike.
fn nuclear_war_fixture() -> (Game, u32, u32, u32, Pos) {
    let mut game = Game::new_full(2, 36, 22, 91_803, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a Settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    // Leave nothing in either future blast ring except the infrastructure
    // deliberately installed below.
    for pid in 0..2 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    let launch_city = game.player_city_ids(0)[0];
    let fortress_city = game.player_city_ids(1)[0];
    let launch = game.cities[&launch_city].pos;
    let fortress = game.cities[&fortress_city].pos;
    // A late-game counter-program needs a city that can actually finish the
    // Manhattan/Ivy chain before the clock.  This permanent production bonus
    // keeps the fixture focused on target selection rather than the horizon
    // refusal that is correct for a one-production outpost.
    game.map.tiles.get_mut(&launch).unwrap().disaster_production = 100.0;
    let radius = game.rules.wmds["thermonuclear_device"].blast_radius;
    let spaceport_site = game
        .map
        .tiles
        .values()
        .filter(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
                && tile.district.is_none()
                && tile.wonder.is_none()
                && game.city_at(tile.pos).is_none()
                && game.wdist(launch, tile.pos) > radius
                && game.wdist(launch, tile.pos)
                    <= game.rules.wmds["nuclear_device"].icbm_strike_range
                && game.wdist(fortress, tile.pos) > 2 * radius + 1
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, tile.pos) >= 4)
        })
        .map(|tile| tile.pos)
        .next()
        .expect("map has a separate ICBM-range city site");
    let spaceport_city = game.found_city_for(1, spaceport_site, Some("Launch Complex".to_string()));
    let spaceport = game
        .map
        .tiles
        .values()
        .find(|position| {
            game.wdist(position.pos, spaceport_site)
                == game.rules.wmds["thermonuclear_device"].blast_radius
                && position.owner_city.is_none()
                && position.district.is_none()
                && position.wonder.is_none()
                && position.improvement.is_none()
        })
        .map(|tile| tile.pos)
        .expect("new city has a Spaceport tile inside thermonuclear but outside nuclear range");
    let tile = game.map.tiles.get_mut(&spaceport).unwrap();
    tile.owner_city = Some(spaceport_city);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    let city = game.cities.get_mut(&spaceport_city).unwrap();
    city.owned_tiles.push(spaceport);
    city.districts.insert(crate::name!("spaceport"), spaceport);
    install_ai_test_district(&mut game, launch_city, "industrial_zone");
    game.players[1]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    game.cities.get_mut(&spaceport_city).unwrap().queue = vec![Item::Project {
        project: crate::name!("lagrange_laser_station"),
    }];
    game.players[0].explored.insert(fortress);
    game.players[0].explored.insert(spaceport_site);
    game.world_era = 4;
    game.install_test_silo(launch_city);
    (game, launch_city, fortress_city, spaceport_city, spaceport)
}

/// Every lane asks a governor for beakers, because the lane the empire is
/// in is not evidence that research stopped mattering.
#[test]
fn every_lane_tilts_a_citizen_toward_research() {
    for strategy in [
        GrandStrategy::Expansion,
        GrandStrategy::Religion,
        GrandStrategy::Conquest,
        GrandStrategy::Recovery,
        GrandStrategy::Culture,
        GrandStrategy::Diplomacy,
    ] {
        assert_eq!(
            AdvancedAi::lane_emphasis(strategy, 0.0).science,
            0.0,
            "{strategy:?} carried no research tilt before the treatment"
        );
        assert!(
            AdvancedAi::lane_emphasis(strategy, RESEARCH_CITIZEN_TILT).science > 0.0,
            "{strategy:?} must now ask its citizens for research too"
        );
    }
    assert_eq!(
        AdvancedAi::lane_emphasis(GrandStrategy::Science, RESEARCH_CITIZEN_TILT).science,
        0.50,
        "the Science lane keeps its own larger appetite"
    );
}

/// The policy deck carried the same lane-keyed defect as the yield weights:
/// the Religion list contains no science card, and the deployment genome is
/// `adv-religious`. The live religion-heavy run finished with Rationalism,
/// Natural Philosophy and Military Research all *available and unslotted*.
#[test]
fn a_religion_empire_can_reach_the_campus_policy_multipliers() {
    let build = |research_economy: bool| {
        let mut game = Game::new(2, 32, 24, 5_415, 250, 0);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.apply(0, &Action::FoundCity { unit: settler })
            .expect("found city");
        let city = game.player_city_ids(0)[0];
        install_ai_test_district(&mut game, city, "campus");
        game.cities.get_mut(&city).unwrap().buildings =
            vec![crate::name!("library"), crate::name!("university")];
        game.players[0].government = Some("theocracy".to_string());
        game.players[0].civics.extend([
            crate::name!("recorded_history"),
            crate::name!("medieval_faires"),
            crate::name!("the_enlightenment"),
            crate::name!("opera_ballet"),
            crate::name!("theology"),
        ]);
        game.players[0].policies.clear();
        let mut ai = AdvancedAi::new();
        ai.research_economy = research_economy;
        ai.refresh_research_weight(&game);
        ai.strategic_policies(&mut game, 0, GrandStrategy::Religion);
        game.players[0].policies.clone()
    };

    let treated = build(true);
    let control = build(false);
    assert!(
        !control.contains(&crate::name!("rationalism")),
        "the untreated Religion deck has no science card at all: {control:?}"
    );
    assert!(
        treated.contains(&crate::name!("rationalism")),
        "a Religion empire holding a Campus must be able to multiply it: {treated:?}"
    );
}

/// The multipliers are Campus cards. A seat with no Campus must not spend a
/// slot on one, or the treatment buys a religion empire nothing and costs
/// it a card it was using.
#[test]
fn the_campus_policy_multipliers_need_a_campus() {
    let mut game = Game::new(2, 32, 24, 5_416, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    game.players[0].government = Some("theocracy".to_string());
    game.players[0].civics.extend([
        crate::name!("recorded_history"),
        crate::name!("medieval_faires"),
        crate::name!("the_enlightenment"),
        crate::name!("theology"),
    ]);
    game.players[0].policies.clear();
    let mut ai = AdvancedAi::new();
    ai.refresh_research_weight(&game);
    ai.strategic_policies(&mut game, 0, GrandStrategy::Religion);
    assert!(
        !game.players[0]
            .policies
            .contains(&crate::name!("rationalism")),
        "Rationalism multiplies Campus buildings this empire does not have"
    );
}

/// ★★★★ Seven Campuses, three Libraries, one University at t150 of run
/// civvis-20260816T223457Z: the Great Merchant race outranked the Campus
/// buildings in every city (`commercial_hub_investment = 124` vs
/// `university = 44` in Rome; `48` vs `library = 26` in Arpinum). See
/// `buildings_before_projects`: while the city can produce a Library,
/// University, Research Lab or Workshop it lacks, its repeatable project
/// is capped below them; once nothing is owed the project is priced as
/// before; the frozen and stock controllers never cap.
#[test]
fn a_district_project_waits_behind_the_science_buildings_the_city_can_build() {
    let mut game = Game::new(2, 32, 24, 5_414, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    // The measured shape: a Commercial Hub WITH its Market (so the
    // project's own family owes nothing) beside a Campus WITHOUT its
    // Library.
    install_ai_test_district(&mut game, city, "campus");
    install_ai_test_district(&mut game, city, "commercial_hub");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("market"));
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].techs.insert(crate::name!("currency"));
    game.turn = 60;
    // A race worth running: the empire is close to a Great Merchant.
    game.players[0].gpp.insert("merchant".to_string(), 30.0);

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let project = Item::Project {
        project: crate::name!("commercial_hub_investment"),
    };
    assert!(game.can_produce(0, city, &library), "the Library is owed");
    assert!(game.can_produce(0, city, &project), "the race is open");

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(
        live.buildings_before_projects,
        "the screen universe carries the treatment"
    );
    live.refresh_research_weight(&game);
    let mut lax = AdvancedAi::new();
    lax.enable_live_bridge_universe();
    lax.disable_buildings_before_projects();
    lax.refresh_research_weight(&game);
    let counts = live.counts(&game, 0);

    let capped = live.district_project_value(&game, 0, city, "commercial_hub_investment", &plan);
    let free = lax.district_project_value(&game, 0, city, "commercial_hub_investment", &plan);
    assert!(
        capped <= PROJECT_BEHIND_BUILDINGS_CAP,
        "capped while the Library is owed: {capped}"
    );
    assert!(
        free > capped,
        "the withheld arm prices the race in full: {free}"
    );
    let library_value = live.production_value(&game, 0, city, &library, &plan, &counts);
    let project_value = live.production_value(&game, 0, city, &project, &plan, &counts);
    assert!(
        library_value > project_value,
        "the Library outranks the race while it is owed: {library_value} vs {project_value}"
    );
    assert!(project_value > 0.0, "the project stays a positive fallback");

    // During the first half, even a directly targeted Science controller keeps
    // the opening economy moving instead of forcing the victory funnel.
    let science_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut targeted = AdvancedAi::targeting(VictoryTarget::Science);
    targeted.refresh_research_weight(&game);
    let early_targeted_value =
        targeted.district_project_value(&game, 0, city, "commercial_hub_investment", &science_plan);
    assert!(
        early_targeted_value > PROJECT_BEHIND_BUILDINGS_CAP,
        "the early Science target must leave ordinary development available: \
         {early_targeted_value}"
    );

    // Once the shared halfway boundary opens specialization, a Science lane
    // must keep its mature queue off the unrelated Commercial Hub project.
    game.turn = game.max_turns / 2;
    targeted.refresh_research_weight(&game);
    let targeted_value =
        targeted.district_project_value(&game, 0, city, "commercial_hub_investment", &science_plan);
    assert!(
        targeted_value <= -9_999.0,
        "the late Science target must refuse Commercial Hub Investment: {targeted_value}"
    );

    // A defensive posture is not victory specialization: it keeps the
    // project's existing valuation rather than inheriting the late Science
    // queue veto merely because the long-term target is Science.
    let recovery_plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let recovery_value = targeted.district_project_value(
        &game,
        0,
        city,
        "commercial_hub_investment",
        &recovery_plan,
    );
    assert!(
        recovery_value > -9_999.0,
        "a Recovery plan must retain its existing project choices: {recovery_value}"
    );

    // The frozen controller is deliberately outside the new current-planner
    // contract, even when a test gives it an explicit Science target.
    let mut legacy_targeted = AdvancedAi::legacy();
    legacy_targeted.victory_target = Some(VictoryTarget::Science);
    legacy_targeted.refresh_research_weight(&game);
    let legacy_value = legacy_targeted.district_project_value(
        &game,
        0,
        city,
        "commercial_hub_investment",
        &science_plan,
    );
    assert!(
        legacy_value > -9_999.0,
        "the frozen controller must retain its pre-veto project valuation: {legacy_value}"
    );

    // Library built, University not yet reachable: nothing owed, the race
    // is priced as before.
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    assert!(!game.can_produce(0, city, &library));
    let university = Item::Building {
        building: crate::name!("university"),
    };
    assert!(!game.can_produce(0, city, &university), "no Education yet");
    let uncapped = live.district_project_value(&game, 0, city, "commercial_hub_investment", &plan);
    let control = lax.district_project_value(&game, 0, city, "commercial_hub_investment", &plan);
    assert_eq!(
        uncapped, control,
        "with nothing owed the treatment is a no-op"
    );

    assert!(!AdvancedAi::new().buildings_before_projects);
    assert!(!AdvancedAi::legacy().buildings_before_projects);
}

/// The named Science target must reach the Advanced production reserve even
/// when the live genome has not enabled that separately screenable opt-in.
/// BasicAi's science partition is too late to prevent an unrelated district
/// from winning the queue, so this exercises the actual turn handoff.
#[test]
fn a_targeted_science_turn_reserves_the_first_campus_building() {
    let mut game = Game::new_full(1, 24, 16, 5_416, 250, 1, false);
    game.victory_conditions = crate::game::VictoryConditions::parse("science,score").unwrap();
    let city_state = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .expect("city-state seat")
        .id;
    game.record_contact(0, city_state);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    install_ai_test_district(&mut game, city, "campus");
    game.players[0].techs.insert(crate::name!("writing"));
    game.turn = game.max_turns / 2;
    game.cities.get_mut(&city).unwrap().queue.clear();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.book_pos = 4;
    ai.base.recon_replacement = false;
    ai.take_turn(&mut game, 0);

    assert!(
        ai.first_research_building_reserve,
        "an explicit Science target must activate the research-building reserve"
    );
    assert!(
        matches!(
            game.cities[&city].queue.first(),
            Some(Item::Building { building }) if *building == crate::name!("library")
        ),
        "Science queue: {:?}",
        game.cities[&city].queue
    );
}

/// Nobel Peace scores Favor generated while its host clock is live.  A
/// non-Diplomacy plan therefore needs to take a fitting wildcard from its
/// ordinary deck for a direct Favor card now, then give the seat back once the
/// host withdraws the contest.  The Dark Age Broadcast Center bargain remains
/// out: its Science/Culture downside is not free score.
#[test]
fn live_nobel_peace_preempts_a_wildcard_for_direct_favor_then_releases_it() {
    let board = || {
        let mut game = Game::new(2, 32, 24, 5_420, 250, 0);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.apply(0, &Action::FoundCity { unit: settler })
            .expect("found city");
        game.turn = 180;
        game.world_era = 7;
        game.players[0].age = "dark".to_string();
        game.players[0].government = Some("autocracy".to_string());
        game.players[0].civics.extend([
            crate::name!("political_philosophy"),
            crate::name!("exodus_imperative"),
            crate::name!("smart_power_doctrine"),
        ]);
        game.apply(
            0,
            &Action::SlotPolicy {
                policy: crate::name!("future_victory_science"),
            },
        )
        .expect("the ordinary Science wildcard fits");
        assert!(
            game.available_policies(0)
                .contains(&crate::name!("future_victory_diplomatic")),
            "the fixture needs the real +4 Favor-per-turn policy"
        );
        assert!(
            game.available_policies(0)
                .contains(&crate::name!("disinformation_campaign")),
            "the fixture also exposes the Dark Age Broadcast Center bargain"
        );
        game
    };
    let policies = |game: &mut Game| {
        let mut ai = AdvancedAi::new();
        ai.refresh_research_weight(game);
        ai.strategic_policies(game, 0, GrandStrategy::Science);
    };

    let mut ordinary = board();
    policies(&mut ordinary);
    assert!(ordinary.players[0]
        .policies
        .contains(&crate::name!("future_victory_science")));
    assert!(!ordinary.players[0]
        .policies
        .contains(&crate::name!("future_victory_diplomatic")));

    let mut wrong_nobel = board();
    wrong_nobel.replace_host_competitions(vec![crate::game::HostCompetition {
        kind: "EMERGENCY_NOBEL_PRIZE_LITERATURE".to_string(),
        ends: wrong_nobel.turn + 30,
        ours: 0.0,
        leader: 50.0,
    }]);
    policies(&mut wrong_nobel);
    assert!(wrong_nobel.players[0]
        .policies
        .contains(&crate::name!("future_victory_science")));
    assert!(!wrong_nobel.players[0]
        .policies
        .contains(&crate::name!("future_victory_diplomatic")));

    let mut peace = board();
    peace.replace_host_competitions(vec![crate::game::HostCompetition {
        kind: "EMERGENCY_NOBEL_PRIZE_PEACE".to_string(),
        ends: peace.turn + 30,
        ours: 0.0,
        leader: 50.0,
    }]);
    policies(&mut peace);
    assert!(peace.players[0]
        .policies
        .contains(&crate::name!("future_victory_diplomatic")));
    assert!(
        !peace.players[0]
            .policies
            .contains(&crate::name!("future_victory_science")),
        "the timed +4 Favor stream must replace the ordinary wildcard while Peace is live"
    );
    assert!(
        !peace.players[0]
            .policies
            .contains(&crate::name!("disinformation_campaign")),
        "the -10% Science/-10% Culture Dark Age bargain is not free Nobel Peace score"
    );

    peace.replace_host_competitions(Vec::new());
    policies(&mut peace);
    assert!(peace.players[0]
        .policies
        .contains(&crate::name!("future_victory_science")));
    assert!(!peace.players[0]
        .policies
        .contains(&crate::name!("future_victory_diplomatic")));

    let mut expiring = board();
    expiring.replace_host_competitions(vec![crate::game::HostCompetition {
        kind: "EMERGENCY_NOBEL_PRIZE_PEACE".to_string(),
        ends: expiring.turn + 1,
        ours: 0.0,
        leader: 50.0,
    }]);
    policies(&mut expiring);
    assert!(expiring.players[0]
        .policies
        .contains(&crate::name!("future_victory_science")));
    assert!(!expiring.players[0]
        .policies
        .contains(&crate::name!("future_victory_diplomatic")));
}

#[test]
fn saturated_wartime_economy_values_core_infrastructure_and_caps_units() {
    let ai = AdvancedAi::new();
    let legacy = AdvancedAi::legacy();
    let one_science = Yields {
        science: 1.0,
        ..Yields::default()
    };
    let one_culture = Yields {
        culture: 1.0,
        ..Yields::default()
    };
    assert!(
        ai.yield_value(one_science, GrandStrategy::Conquest)
            >= ai.yield_value(one_science, GrandStrategy::Expansion)
    );
    assert!(
        ai.yield_value(one_culture, GrandStrategy::Conquest)
            >= ai.yield_value(one_culture, GrandStrategy::Expansion),
        "an active war must not make civic progress less useful than expansion"
    );
    assert_eq!(
        legacy.yield_value(one_science, GrandStrategy::Conquest),
        1.7,
        "the advanced_v1 evaluation anchor keeps its historical science weight"
    );
    assert_eq!(
        legacy.yield_value(one_culture, GrandStrategy::Conquest),
        0.8,
        "the advanced_v1 evaluation anchor keeps its historical culture weight"
    );

    let mut game = Game::new(2, 24, 16, 73_101, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    clear_barbarian_fixture(&mut game);
    install_ai_test_district(&mut game, city, "campus");
    install_ai_test_district(&mut game, city, "theater_square");
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].civics.insert(crate::name!("drama_poetry"));
    for _ in 0..4 {
        game.spawn_test_unit("warrior", 0, game.cities[&city].pos);
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: game.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = ai.counts(&game, 0);
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let amphitheater = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let campus_project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    let theater_project = Item::Project {
        project: crate::name!("theater_square_festival"),
    };
    assert!(game.can_produce(0, city, &library));
    assert!(game.can_produce(0, city, &amphitheater));
    assert!(
        ai.production_value(&game, 0, city, &warrior, &plan, &counts) < -1_000.0,
        "five land units for one safe city are beyond the conquest ceiling"
    );
    assert!(
        legacy.production_value(&game, 0, city, &warrior, &plan, &counts) > -1_000.0,
        "the new unit ceiling stays outside the advanced_v1 evaluation anchor"
    );
    let library_value = ai.production_value(&game, 0, city, &library, &plan, &counts);
    let amphitheater_value = ai.production_value(&game, 0, city, &amphitheater, &plan, &counts);
    assert!(
        library_value > ai.production_value(&game, 0, city, &campus_project, &plan, &counts),
        "the missing first Campus building must beat a quiet repeatable project"
    );
    assert!(
        amphitheater_value > ai.production_value(&game, 0, city, &theater_project, &plan, &counts),
        "the missing first Theater building must beat a quiet repeatable project"
    );

    game.players[0].government = Some("theocracy".to_string());
    game.players[0].civics.extend([
        crate::name!("recorded_history"),
        crate::name!("medieval_faires"),
        crate::name!("the_enlightenment"),
        crate::name!("opera_ballet"),
    ]);
    game.players[0].policies.clear();
    ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(
        game.players[0]
            .policies
            .contains(&crate::name!("rationalism")),
        "a saturated army should use an economic slot to multiply Campus buildings"
    );
    assert!(
        game.players[0]
            .policies
            .contains(&crate::name!("grand_opera")),
        "a saturated army should use the other economic slot for Theater buildings"
    );
}

fn found_nearby_test_city(game: &mut Game, owner: usize, anchor: Pos) -> u32 {
    let position = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| {
            tile.owner_city.is_none() && game.rules.is_passable(tile) && !game.rules.is_water(tile)
        })
        .map(|(position, _)| *position)
        .find(|position| {
            (4..=10).contains(&game.wdist(anchor, *position))
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, *position) >= 4)
                    // Units staged here must be able to walk out: skip sites
                    // ringed by water and mountains.
                    && game
                        .nbrs(*position)
                        .iter()
                        .filter(|neighbour| {
                            game.map.get(**neighbour).is_some_and(|tile| {
                                game.rules.is_passable(tile) && !game.rules.is_water(tile)
                            })
                        })
                        .count()
                        >= 3
        })
        .expect("test map has a nearby city site");
    game.found_city_for(owner, position, None)
}

/// A small Pangaea on which the shipped rush has exactly one legal victim
/// and a starting land melee unit can route to its staging ring.
fn connected_rush_fixture() -> Game {
    for seed in 560_000..560_064 {
        let mut game = Game::new_full(2, 24, 16, seed, 200, 0, false);
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .expect("each major starts with a settler");
            let position = game.units[&settler].pos;
            game.found_city_for(pid, position, None);
            game.remove_unit(settler);
        }
        game.current = 0;
        game.record_contact(0, 1);
        let mut rush = AdvancedAi::new();
        rush.early_rush = true;
        let Some((target, capital)) = rush.early_rush_victim(&game, 0) else {
            continue;
        };
        if target != 1 {
            continue;
        }
        let objective = game.cities[&capital].pos;
        let connected = game.player_unit_ids(0).into_iter().any(|unit| {
            let spec = &game.rules.units[game.units[&unit].kind];
            spec.class == "military"
                && spec.is_melee_capable()
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && game.wdist(game.units[&unit].pos, objective) > RUSH_STAGING_RANGE
                && game
                    .route_step(unit, objective, RUSH_STAGING_RANGE)
                    .is_some()
        });
        if connected {
            return game;
        }
    }
    panic!("the fixed seed window needs one route-connected rush fixture")
}

/// Turn the ring immediately outside the selector's staging range into
/// water. A pre-embarkation land unit then has no route to any tile within
/// the range, while the capital's geometric distance remains unchanged.
fn split_capital_from_land_route(game: &mut Game, capital: Pos) {
    let barrier: BTreeSet<Pos> = game
        .wdisk(capital, RUSH_STAGING_RANGE + 1)
        .into_iter()
        .filter(|position| game.wdist(*position, capital) == RUSH_STAGING_RANGE + 1)
        .collect();
    for tile in game.map.tiles.values_mut() {
        if barrier.contains(&tile.pos) {
            tile.terrain = crate::name!("ocean");
            tile.feature = None;
        }
    }
}

/// One city, at war with a rival far too strong to fight, and no enemy
/// anywhere near home — `assess`'s first arm, with only its power-gap half
/// true.
fn outgunned_at_war_fixture() -> (Game, AdvancedAi) {
    let mut game = Game::new_full(2, 24, 16, 5_150, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("a starting settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let rival_settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("a rival settler");
    // Not `Action::FoundCity`: it is player 0's turn and the engine refuses.
    game.found_city_for(1, game.units[&rival_settler].pos, None);
    // Make the rival overwhelming, at home, so `threatened_city` stays
    // None and only the power gap can fire the arm.
    let rival_home = game.cities[&game.player_city_ids(1)[0]].pos;
    for position in game.wdisk(rival_home, 3) {
        if game.unit_ids_at(position).is_empty() && !game.rules.is_water(&game.map.tiles[&position])
        {
            game.spawn_test_unit("swordsman", 1, position);
        }
    }
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    (game, AdvancedAi::new())
}

fn recovery_hostile_side_fixture() -> Game {
    let seed = crate::rng::fixture_seed("RECOVERYSIDE", 5_152);
    let mut game = Game::new(4, 80, 40, seed, 250, 0);
    game.turn = 80;
    game.found_city_for(0, (10, 20), None);
    game.found_city_for(1, (18, 20), None);
    game.found_city_for(2, (25, 20), None);
    game.found_city_for(3, (64, 20), None);
    game.players[2].is_minor = true;
    game.record_contact(0, 3);
    std::sync::Arc::make_mut(&mut game.observed_military_power).extend([
        (0, 100.0),
        (1, 70.0),
        (2, 70.0),
        (3, 500.0),
    ]);
    for rival in [1, 2] {
        game.at_war.insert((0, rival));
        game.at_war.insert((rival, 0));
    }
    game
}

#[test]
fn recovery_v2_does_not_sum_weak_fronts_into_extra_recovery() {
    let mut game = recovery_hostile_side_fixture();
    assert!(
        AdvancedAi::new().threatened_city(&game, 0).is_none(),
        "the power comparison must be the only Recovery trigger"
    );

    let stock = AdvancedAi::new();
    assert_eq!(
        stock.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "the historical rule reads the peaceful 500-power third party"
    );

    let mut v1 = AdvancedAi::new();
    v1.enable_recovery_reads_the_war();
    assert_ne!(
        v1.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "version one reads only the 70-power major"
    );

    let mut v2 = AdvancedAi::new();
    v2.enable_recovery_reads_the_war_2();
    assert_ne!(
        v2.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "two individually weaker armies must not be summed into extra Recovery"
    );

    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 140.0);
    assert_eq!(
        v1.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "version one still answers a real gap against the major opponent"
    );
    assert_eq!(
        v2.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "version two preserves v1's strongest-current-major trigger"
    );
}

#[test]
fn recovery_v2_keeps_v1s_posture_and_raises_its_research_floor() {
    let (game, _) = outgunned_at_war_fixture();
    let mut v1 = AdvancedAi::new();
    v1.enable_recovery_reads_the_war();
    assert_eq!(
        v1.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "the fixture must enter v1's current-opponent Recovery posture"
    );

    let mut v2 = AdvancedAi::new();
    v2.enable_recovery_reads_the_war_2();
    assert_eq!(
        v2.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "v2 must preserve v1's trigger rather than suppressing Recovery"
    );

    let beaker = Yields {
        science: 1.0,
        ..Yields::default()
    };
    assert!(
        v2.yield_value(beaker, GrandStrategy::Recovery)
            > v1.yield_value(beaker, GrandStrategy::Recovery),
        "v2 must value the research that unlocks defensive upgrades more than v1"
    );
}

#[test]
fn a_defensive_posture_that_cannot_win_is_not_held_for_ever() {
    let (mut game, ai) = outgunned_at_war_fixture();
    let opening = ai.assess(&game, 0);
    assert_eq!(
        opening.strategy,
        GrandStrategy::Recovery,
        "the fixture must exercise the defensive-war arm"
    );
    assert!(
        opening.threatened_city.is_none(),
        "only the power-gap half of the trigger may be true here"
    );

    // Held it for longer than a battlefield posture is worth. Untreated,
    // the arm re-fires for ever: its own condition is one Recovery cannot
    // resolve, which is how a live run spent 160 turns here.
    game.turn = 100;
    let mut untreated = AdvancedAi::new();
    // Production enables the bound by default; disable it explicitly for
    // this counterfactual control.
    untreated.bounded_recovery = false;
    untreated.plan = Some(opening.clone());
    untreated.major_war_since = Some(0);
    assert_eq!(untreated.assess(&game, 0).strategy, GrandStrategy::Recovery);

    let mut bounded = AdvancedAi::new();
    bounded.bounded_recovery = true;
    bounded.plan = Some(opening.clone());
    bounded.major_war_since = Some(0);
    assert_ne!(
        bounded.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "a posture the empire has held past the limit must release"
    );

    // ⚠ And it must NOT release early: a battlefield posture is allowed to
    // do its job first.
    let mut fresh = AdvancedAi::new();
    fresh.bounded_recovery = true;
    fresh.plan = Some(opening);
    fresh.major_war_since = Some(game.turn.saturating_sub(1));
    assert_eq!(
        fresh.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "the bound must not fire on a war that started last turn"
    );
}

#[test]
fn an_impossible_victory_denial_keeps_a_stale_major_war_defensive() {
    let (mut game, _) = outgunned_at_war_fixture();
    game.turn = 100;
    game.players[1].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
        "exoplanet_expedition".to_string(),
    ]);
    game.players[1].exoplanet_distance = 42.0;

    let mut ai = AdvancedAi::new();
    ai.major_war_since = Some(0);
    assert_eq!(
        ai.victory_denial(&game, 0),
        Some((1, GrandStrategy::Conquest)),
        "the fixture needs a terminal Science counter"
    );
    assert!(
        game.military_power(0) * 2.0 < game.military_power(1),
        "the fixture needs an impossible counterattack"
    );
    let mut anchor = AdvancedAi::legacy();
    anchor.bounded_recovery = true;
    anchor.major_war_since = Some(0);
    assert_eq!(
        anchor.assess(&game, 0).strategy,
        GrandStrategy::Conquest,
        "advanced_v1 keeps the historical stale-denial path"
    );
    assert_eq!(
        ai.assess(&game, 0).strategy,
        GrandStrategy::Recovery,
        "a stale defense must not send its last army into an impossible denial"
    );
}

#[test]
fn observed_online_exoplanet_clock_outranks_a_slower_diplomatic_race() {
    let mut game = Game::new_full(2, 24, 16, 91_528, 650, 0, false);
    game.turn = 215;
    game.players[1].dvp = 16;
    game.players[1].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
        "exoplanet_expedition".to_string(),
    ]);
    let observed = std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default();
    observed.science_victory_points = Some(14.0);
    observed.science_victory_points_needed = Some(25.0);
    observed.science_victory_points_per_turn = Some(6.0);
    assert_eq!(game.players[1].exoplanet_distance, 0.0);
    assert_eq!(game.victory_races(1, 0).exoplanet_distance, 14.0);

    let ai = AdvancedAi::new();
    assert_eq!(ai.rival_pressure(&game, 1), (GrandStrategy::Science, 90));
    assert!(ai.denial_is_urgent(&game, 1));

    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .science_victory_points = Some(20.0);
    assert_eq!(ai.rival_pressure(&game, 1), (GrandStrategy::Science, 95));

    // A non-mirrored game still reads the simulator's native 50-point trip.
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats).remove(&1);
    game.players[1].exoplanet_distance = 14.0;
    assert_eq!(ai.rival_pressure(&game, 1), (GrandStrategy::Science, 84));
}

#[test]
fn a_released_recovery_posture_does_not_rearm_next_turn() {
    let (mut game, _) = outgunned_at_war_fixture();
    game.turn = 100;

    let mut bounded = AdvancedAi::new();
    bounded.bounded_recovery = true;
    bounded.major_war_since = Some(0);
    let released = bounded.assess(&game, 0);
    assert_ne!(released.strategy, GrandStrategy::Recovery);

    // ⚠ The regression this pins. Keyed on the PLAN's age, leaving Recovery
    // reset the clock and the very next assessment fell straight back into
    // it — a 1-in-25 duty cycle rather than a release. Keyed on the war's
    // age it stays out, because the war did not get younger.
    bounded.plan = Some(released);
    for turn in [101u32, 102, 110, 140] {
        game.turn = turn;
        assert_ne!(
            bounded.assess(&game, 0).strategy,
            GrandStrategy::Recovery,
            "the bound re-armed on turn {turn}"
        );
    }
}

#[test]
fn connected_rush_matches_the_unconditional_plan_on_pangaea() {
    let game = connected_rush_fixture();
    let mut unconditional = AdvancedAi::new();
    unconditional.early_rush = true;
    let expected = unconditional.assess(&game, 0);
    assert!(expected.rush, "the fixture must exercise the treatment");

    let mut connected = AdvancedAi::new();
    connected.early_rush = true;
    connected.route_connected_rush = true;
    assert!(connected.freeze_rush_route_targets(&game, 0));
    assert_eq!(connected.assess(&game, 0), expected);
}

#[test]
fn disconnected_rush_stays_on_the_ordinary_plan() {
    let mut game = connected_rush_fixture();
    let capital = game.cities[&game.player_city_ids(1)[0]].pos;
    split_capital_from_land_route(&mut game, capital);

    let mut connected = AdvancedAi::new();
    connected.early_rush = true;
    connected.route_connected_rush = true;
    assert!(connected.freeze_rush_route_targets(&game, 0));
    assert_eq!(connected.rush_route_targets, Some(BTreeSet::new()));

    let ordinary = AdvancedAi::new().assess(&game, 0);
    let selected = connected.assess(&game, 0);
    assert!(!selected.rush);
    assert_eq!(selected, ordinary);
}

#[test]
fn a_committed_connected_rush_finishes_after_the_route_changes() {
    let mut game = connected_rush_fixture();
    let mut connected = AdvancedAi::new();
    connected.early_rush = true;
    connected.route_connected_rush = true;
    assert!(connected.freeze_rush_route_targets(&game, 0));

    let capital = game.cities[&game.player_city_ids(1)[0]].pos;
    split_capital_from_land_route(&mut game, capital);
    game.at_war.insert((0, 1));
    game.turn = RUSH_WINDOW_CLOSES + 1;

    assert_eq!(
        connected
            .early_rush_victim(&game, 0)
            .map(|(target, _)| target),
        Some(1)
    );
    assert!(connected.assess(&game, 0).rush);
}

#[test]
fn a_besieged_empire_spends_its_device_to_break_the_siege() {
    let mut game = Game::new_full(2, 24, 16, 91_802, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    let target_city = game.player_city_ids(1)[0];
    let target = game.cities[&target_city].pos;
    game.at_war.insert((0, 1));
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    game.players[0].explored.insert(target);
    game.install_test_silo(game.player_city_ids(0)[0]);
    game.cities.get_mut(&target_city).unwrap().wall_hp = 300;
    // The empire is losing this war: Recovery posture, not Conquest. The
    // doctrine used to stand down here, which meant the 72% of late-game
    // war turns spent in Recovery could never spend a device.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.advanced_wmd_strikes(&mut game, 0, &plan);
    assert_eq!(
        game.players[0].counters["project_effect:thermonuclear_devices"], 0,
        "a besieged empire spends its device on the belligerent's hard city"
    );
    assert!(game.map.tiles[&target].fallout_until > game.turn);
}

#[test]
fn nuclear_doctrine_hits_a_rival_spaceport_before_a_harder_city() {
    let (mut game, _, fortress_city, spaceport_city, spaceport) = nuclear_war_fixture();
    let fortress = game.cities[&fortress_city].pos;
    let launch = game.cities[&game.player_city_ids(0)[0]].pos;
    game.at_war.insert((0, 1));
    game.cities.get_mut(&fortress_city).unwrap().wall_hp = 800;
    game.players[0]
        .counters
        .insert("project_effect:thermonuclear_devices".to_string(), 1);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(spaceport_city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);

    assert!(
        game.wdist(launch, game.cities[&spaceport_city].pos)
            <= game.rules.wmds["thermonuclear_device"].icbm_strike_range,
        "fixture must offer the Spaceport to the WMD action generator"
    );
    ai.advanced_wmd_strikes(&mut game, 0, &plan);

    assert_eq!(
        game.players[0].counters["project_effect:thermonuclear_devices"], 0,
        "the arsenal spends a device on the opponent's victory infrastructure"
    );
    assert!(
        game.map.tiles[&spaceport].pillaged,
        "the blast disables the rival Spaceport and its active launch program"
    );
    assert!(
        game.map.tiles[&game.cities[&spaceport_city].pos].fallout_until > game.turn,
        "the Spaceport city is the strike target"
    );
    assert!(
        game.map.tiles[&fortress].fallout_until <= game.turn,
        "a harder conventional city loses to the victory-critical target"
    );
}

/// `nuclear-goal-needs-a-launcher`: the base picker's project fallbacks leave
/// the nuclear projects alone too. Live Immortal civvis-20261026T162405Z put
/// three cities on the Manhattan Project through `pick_item` at turn 200.
#[test]
fn the_base_picker_bars_the_nuclear_projects_under_the_gene() {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!ai.base.nuclear_project_barred("manhattan_project"), "off");
    ai.enable_nuclear_goal_needs_a_launcher();
    for project in [
        "manhattan_project",
        "operation_ivy",
        "build_nuclear_device",
        "build_thermonuclear_device",
    ] {
        assert!(ai.base.nuclear_project_barred(project), "{project}");
    }
    assert!(!ai.base.nuclear_project_barred("launch_moon_landing"));
    ai.disable_nuclear_goal_needs_a_launcher();
    assert!(!ai.base.nuclear_project_barred("manhattan_project"));
}

fn island_colony_game() -> (Game, Pos, Pos) {
    let mut g = Game::new_full(1, 18, 10, 92, 120, 0, false);
    let founding_settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let source = g.units[&founding_settler].pos;
    let target = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| g.wdisk(*pos, 2).len() == 19)
        .max_by_key(|pos| (g.wdist(source, *pos), *pos))
        .unwrap();
    assert!(g.wdist(source, target) > 8);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.owner_city = None;
    }
    g.map.tiles.get_mut(&source).unwrap().terrain = crate::name!("plains");
    g.map.tiles.get_mut(&target).unwrap().terrain = crate::name!("plains");
    for position in g.nbrs(target) {
        let Some(tile) = g.map.tiles.get_mut(&position) else {
            continue;
        };
        tile.terrain = crate::name!("grassland");
        tile.resource = Some(crate::name!("citrus"));
    }
    g.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .unwrap();
    (g, source, target)
}

#[test]
fn product_search_concentrates_culture_multipliers_without_cycling() {
    let mut game = Game::new_full(1, 20, 14, 92_101, 120, 0, false);
    game.game_modes.insert("monopolies".to_owned());
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let origin = game.player_city_ids(0)[0];
    let target_position = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
                && game.map.tiles[position].owner_city.is_none()
                && game.wdist(game.cities[&origin].pos, *position) >= 4
        })
        .max_by_key(|position| game.wdist(game.cities[&origin].pos, *position))
        .unwrap();
    let second_settler = game.spawn_test_unit("settler", 0, target_position);
    game.apply(
        0,
        &Action::FoundCity {
            unit: second_settler,
        },
    )
    .unwrap();
    let target = game.city_at(target_position).unwrap();
    install_ai_test_district(&mut game, origin, "commercial_hub");
    install_ai_test_district(&mut game, target, "commercial_hub");
    install_ai_test_district(&mut game, target, "theater_square");
    game.cities
        .get_mut(&origin)
        .unwrap()
        .buildings
        .push(crate::name!("stock_exchange"));
    game.cities
        .get_mut(&origin)
        .unwrap()
        .products
        .push("silk".to_string());
    game.cities.get_mut(&target).unwrap().buildings.extend([
        crate::name!("stock_exchange"),
        crate::name!("monument"),
        crate::name!("amphitheater"),
        crate::name!("broadcast_center"),
    ]);

    // Keep both cities in the same amenity band, so the comparison
    // exercises the culture multipliers rather than the happiness gap.
    game.cities.get_mut(&origin).unwrap().pop = 6;
    game.cities.get_mut(&target).unwrap().pop = 2;
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.advanced_products(&mut game, 0, GrandStrategy::Culture);
    assert!(game.cities[&origin].products.is_empty());
    assert_eq!(game.cities[&target].products, vec!["silk"]);

    ai.advanced_products(&mut game, 0, GrandStrategy::Culture);
    assert!(game.cities[&origin].products.is_empty());
    assert_eq!(game.cities[&target].products, vec!["silk"]);
}

#[test]
fn every_victory_condition_can_be_forced_for_every_major() {
    let g = Game::new(4, 24, 16, 70, 80, 0);
    for target in VictoryTarget::ALL {
        let mut ais = AdvancedAi::fleet_targeting(&g, target);
        assert_eq!(ais.len(), g.players.len());
        for pid in g
            .players
            .iter()
            .filter(|player| !player.is_minor && !player.is_barbarian)
            .map(|player| player.id)
        {
            let ai = &mut ais[pid];
            assert_eq!(ai.victory_target(), Some(target));
            ai.base.minor = false;
            ai.base.barb = false;
            let plan = ai.assess(&g, pid);
            let expected = if target == VictoryTarget::Religion {
                GrandStrategy::Religion
            } else {
                GrandStrategy::Expansion
            };
            assert_eq!(plan.strategy, expected, "player {pid} targeting {target:?}");
        }
    }

    // The public parser accepts both victory nouns and result labels.
    assert_eq!("religious".parse(), Ok(VictoryTarget::Religion));
    assert_eq!("diplomatic".parse(), Ok(VictoryTarget::Diplomacy));
    assert_eq!("conquest".parse(), Ok(VictoryTarget::Domination));
}

#[test]
fn strategic_planning_excludes_unmet_zero_power_majors() {
    let mut game = Game::new_full(3, 36, 22, 784, 300, 0, false);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let expansion_sites: Vec<_> = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.wdist(**position, home) >= 3
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(**position).is_none()
        })
        .map(|(position, _)| *position)
        .take(2)
        .collect();
    assert_eq!(
        expansion_sites.len(),
        2,
        "fixture needs two vacant city sites"
    );
    for site in expansion_sites {
        game.place_city(0, site, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.spawn_test_unit("warrior", 0, home);
    game.spawn_test_unit("warrior", 0, anchor_at(&game, home, 1));
    game.turn = 80;
    for player in 0..game.players.len() {
        game.players[player].met.clear();
    }
    game.record_contact(0, 1);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 300.0);

    let ai = AdvancedAi::new();
    assert!(
        !ai.campaign_target_legal(&game, 0, 2),
        "an unmet placeholder is not a legal campaign target"
    );
    assert!(
        AdvancedAi::legacy().campaign_target_legal(&game, 0, 2),
        "the fog repair is gated by battlefront observation so advanced_v1 keeps its frozen path"
    );
    let plan = ai.assess(&game, 0);
    assert_ne!(plan.strategy, GrandStrategy::Conquest);
    assert_ne!(plan.target_player, Some(2));
}

#[test]
fn initial_plan_coordinates_expansion() {
    let g = Game::new(2, 24, 16, 71, 80, 0);
    let ai = AdvancedAi::new();
    let plan = ai.assess(&g, 0);
    assert_eq!(plan.strategy, GrandStrategy::Expansion);
    assert!(plan.desired_cities >= 3);
    assert!(
        plan.target_player.is_none(),
        "an opening plan must not select an unseen civilization"
    );
}

#[test]
fn governor_titles_promote_the_primary_before_widening_the_roster() {
    let mut game = Game::new_full(1, 24, 16, 7_111, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    // Three civics that each award a Governor title: one pays for the
    // appointment, two for promotions.
    game.players[0].civics.extend([
        crate::name!("state_workforce"),
        crate::name!("early_empire"),
        crate::name!("guilds"),
    ]);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::new();
    ai.strategic_governors(&mut game, 0, &plan);

    assert_eq!(game.players[0].governor_roster.len(), 1);
    let pingala = &game.players[0].governor_roster["pingala"];
    // Which two tier-one promotions it picks is a weighting detail; the
    // rule under test is that both titles went to the primary governor.
    assert_eq!(pingala.promotions.len(), 2);
    assert_eq!(game.governor_titles_available(0), 0);

    found_test_city(&mut game, 0);
    game.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 1);
    ai.strategic_governors(&mut game, 0, &plan);
    assert_eq!(game.players[0].governor_roster.len(), 2);
    assert!(game.players[0].governor_roster.contains_key("magnus"));
    assert_eq!(
        game.players[0].governor_roster["pingala"].promotions.len(),
        2
    );
}

#[test]
fn live_governor_adapter_posts_an_idle_appointee_without_a_new_title() {
    let mut game = Game::new_full(1, 24, 16, 7_114, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.players[0].governor_roster.insert(
        "moksha".to_string(),
        GovernorState {
            city: None,
            assigned_turn: game.turn,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    assert_eq!(game.governor_titles_available(0), 0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };

    let mut control = game.clone();
    AdvancedAi::new().strategic_governors(&mut control, 0, &plan);
    assert_eq!(control.players[0].governor_roster["moksha"].city, None);

    let mut ai = AdvancedAi::new();
    ai.live_governor_assignment_adapter = true;
    ai.strategic_governors(&mut game, 0, &plan);

    assert_eq!(game.players[0].governor_roster["moksha"].city, Some(city));
    assert!(game.log.iter().any(|(player, action)| {
        *player == 0
            && matches!(
                action,
                Action::ReassignGovernor { governor, city: target }
                    if governor == "moksha" && *target == city
            )
    }));
}

/// A neutralized Governor is not reposted until it recovers: every refused
/// request is a strike toward the bridge's ten-turn refusal cooldown.
#[test]
fn live_governor_adapter_waits_for_a_neutralized_governor() {
    let mut game = Game::new_full(1, 24, 16, 7_111, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.players[0].governor_roster.insert(
        "moksha".to_string(),
        GovernorState {
            city: None,
            assigned_turn: game.turn,
            disabled_until: game.turn + 2,
            promotions: BTreeSet::new(),
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    ai.live_governor_assignment_adapter = true;
    ai.strategic_governors(&mut game, 0, &plan);
    assert_eq!(game.players[0].governor_roster["moksha"].city, None);

    game.players[0]
        .governor_roster
        .get_mut("moksha")
        .unwrap()
        .disabled_until = game.turn;
    ai.strategic_governors(&mut game, 0, &plan);
    assert_eq!(game.players[0].governor_roster["moksha"].city, Some(city));
}

#[test]
fn governor_path_stays_focused_when_strategy_changes_between_titles() {
    let mut game = Game::new_full(1, 24, 16, 7_112, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    let assessed_turn = game.turn;
    let plan = |strategy| StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn,
        rush: false,
    };
    let ai = AdvancedAi::new();
    ai.strategic_governors(&mut game, 0, &plan(GrandStrategy::Expansion));
    assert!(game.players[0].governor_roster.contains_key("magnus"));

    game.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 1);
    ai.strategic_governors(&mut game, 0, &plan(GrandStrategy::Science));
    game.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 2);
    ai.strategic_governors(&mut game, 0, &plan(GrandStrategy::Conquest));

    assert_eq!(game.players[0].governor_roster.len(), 1);
    assert_eq!(
        game.players[0].governor_roster["magnus"].promotions.len(),
        2
    );

    found_test_city(&mut game, 0);
    game.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 3);
    ai.strategic_governors(&mut game, 0, &plan(GrandStrategy::Science));
    assert!(game.players[0].governor_roster.contains_key("pingala"));
}

#[test]
fn first_governor_matches_the_empire_strategy() {
    for (index, (strategy, expected)) in [
        (GrandStrategy::Expansion, "magnus"),
        (GrandStrategy::Science, "pingala"),
        (GrandStrategy::Culture, "pingala"),
        (GrandStrategy::Religion, "moksha"),
        (GrandStrategy::Diplomacy, "amani"),
        (GrandStrategy::Conquest, "victor"),
        (GrandStrategy::Recovery, "victor"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut game = Game::new_full(1, 18, 10, 7_120 + index as u64, 120, 0, false);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        game.players[0]
            .civics
            .insert(crate::name!("state_workforce"));
        let plan = StrategicPlan {
            strategy,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: game.turn,
            rush: false,
        };
        AdvancedAi::new().strategic_governors(&mut game, 0, &plan);
        assert!(
            game.players[0].governor_roster.contains_key(expected),
            "{strategy:?} appointed {:?}",
            game.players[0].governor_roster.keys().collect::<Vec<_>>()
        );
    }
}

/// ⚠ **Six, not nine, since 2026-08-10.** `desired_cities` is
/// `floor + turn / cadence`, so removing the production floor of six lowers
/// what the ramp reaches inside the window as well as where it starts. That
/// consequence is **inside the measurement**, not a side effect of it: the
/// arm that passed the promotion matrix at +41 Elo on deployment-online
/// (125/65, p=0.0000) is exactly this agent, reaching six here rather than
/// nine. The nine-city reach was part of what cost the thirty Elo.
///
/// What the test still pins is the shape that matters — that the window is
/// open at turn 270, that the plan is Expansion, and that a settler is not
/// vetoed — so a regression that stops the ramp climbing at all still
/// fails here.
#[test]
fn expansion_window_still_climbs_and_wants_a_settler_before_endgame() {
    // A longer turn cap no longer postpones Standard's development boundary
    // past t250. Exercise the expansion ramp inside that boundary.
    let mut game = Game::new_full(1, 30, 18, 7_113, 600, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 6;
    game.turn = 240;

    let ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    assert_eq!(plan.desired_cities, 5);
    assert!(
        plan.desired_cities > 3,
        "the ramp must still climb above the base floor inside the window"
    );
    assert_eq!(plan.strategy, GrandStrategy::Expansion);
    let item = Item::Unit {
        unit: crate::name!("settler"),
    };
    let counts = ai.counts(&game, 0);
    assert!(ai.production_value(&game, 0, city, &item, &plan, &counts) > -9_000.0);

    game.turn = 300;
    assert!(!AdvancedAi::expansion_window_open(&game));
    assert!(ai.production_value(&game, 0, city, &item, &plan, &counts) < -9_000.0);
}

#[test]
fn campaign_masks_allied_rivals_and_their_suzerained_city_states() {
    let mut game = Game::new_full(2, 30, 18, 7_112, 300, 1, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 200;
    let minor = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .unwrap()
        .id;
    game.players[1].envoys = vec![(minor, 3)];
    assert_eq!(game.suzerain_of(minor), Some(1));

    let alliance = crate::game::AllianceState {
        kind: "military".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 30,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);

    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!ai.campaign_target_legal(&game, 0, 1));
    assert!(!ai.campaign_target_legal(&game, 0, minor));
    assert_eq!(ai.assess(&game, 0).target_player, None);

    let mut stale_ai = AdvancedAi::targeting(VictoryTarget::Domination);
    stale_ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: game.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    });
    assert!(
        stale_ai.plan_stale(&game, 0),
        "a new alliance must interrupt a cached hostile plan immediately"
    );

    // A loaded legacy position can contain contradictory relationship
    // state or omit the contact record. An actual war remains a forcing
    // objective until peace.
    game.players[0].met.remove(&1);
    game.players[1].met.remove(&0);
    game.at_war.insert((0, 1));
    assert!(ai.campaign_target_legal(&game, 0, 1));
    assert!(
        ai.assess(&game, 0)
            .target_player
            .is_some_and(|target| target == 1 || target == minor),
        "the suzerain or the city-state that joined its war must remain actionable"
    );
}

#[test]
fn domination_prices_a_fresh_wall_as_a_real_first_capture_delay() {
    let mut game = Game::new_full(2, 30, 18, 7_112, 300, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let enemy = game.player_city_ids(1)[0];
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    let mut ordinary = AdvancedAi::new();
    domination.battlefront_observation = false;
    ordinary.battlefront_observation = false;
    let score = |ai: &AdvancedAi, game: &Game| {
        ai.campaign_city_value(game, 0, &game.cities[&enemy], GrandStrategy::Conquest)
    };
    let open_domination = score(&domination, &game);
    let open_ordinary = score(&ordinary, &game);
    game.cities.get_mut(&enemy).unwrap().wall_hp = 100;
    let wall_domination = score(&domination, &game);
    let wall_ordinary = score(&ordinary, &game);
    assert!(
        wall_domination - open_domination > 60.0,
        "the first wall must cost more than five tiles of marching toward an open foothold"
    );
    assert!(
        wall_ordinary - open_ordinary < 60.0,
        "ordinary Conquest keeps its established city ranking"
    );
}

#[test]
fn campaign_city_ordering_prefers_a_breach_then_the_domination_capital() {
    let mut game = Game::new_full(2, 30, 18, 7_111, 300, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let own_capital = game.player_city_ids(0)[0];
    let enemy_capital = game.player_city_ids(1)[0];
    let enemy_position = game.cities[&enemy_capital].pos;
    let capital_distance = game.wdist(game.cities[&own_capital].pos, enemy_position);
    let outpost_position = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
                && game.wdist(enemy_position, **position) >= 9
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, **position) >= 4)
        })
        .min_by_key(|(position, _)| {
            (
                (game.wdist(game.cities[&own_capital].pos, **position) - capital_distance).abs(),
                **position,
            )
        })
        .map(|(position, _)| *position)
        .expect("test map has a comparable second-city site");
    game.current = 1;
    let settler = game.spawn_test_unit("settler", 1, outpost_position);
    game.apply(1, &Action::FoundCity { unit: settler }).unwrap();
    let enemy_outpost = game
        .player_city_ids(1)
        .into_iter()
        .find(|city| *city != enemy_capital)
        .unwrap();
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }

    let fortify = |game: &mut Game, city: u32| {
        let position = {
            let target = game.cities.get_mut(&city).unwrap();
            target.hp = 200;
            target.wall_hp = 400;
            target.buildings.extend([
                crate::name!("walls"),
                crate::name!("medieval_walls"),
                crate::name!("renaissance_walls"),
            ]);
            target.pos
        };
        for _ in 0..3 {
            game.spawn_test_unit("giant_death_robot", 1, position);
        }
    };
    let breach = |game: &mut Game, city: u32| {
        let target = game.cities.get_mut(&city).unwrap();
        target.hp = 25;
        target.wall_hp = 0;
        target.buildings.retain(|building| {
            !matches!(
                building.as_str(),
                "walls" | "medieval_walls" | "renaissance_walls"
            )
        });
    };
    let _capital_observer = game.spawn_test_unit("scout", 0, game.cities[&enemy_capital].pos);
    let _outpost_observer = game.spawn_test_unit("scout", 0, game.cities[&enemy_outpost].pos);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);

    fortify(&mut game, enemy_capital);
    breach(&mut game, enemy_outpost);
    ai.belief.observe(&game, 0);
    let exposed_outpost = ai.campaign_city_value(
        &game,
        0,
        &game.cities[&enemy_outpost],
        GrandStrategy::Conquest,
    );
    let fortified_capital = ai.campaign_city_value(
        &game,
        0,
        &game.cities[&enemy_capital],
        GrandStrategy::Conquest,
    );
    assert!(
            exposed_outpost < fortified_capital,
            "an exposed breach ({exposed_outpost}) should be searched before a fully defended capital ({fortified_capital})"
        );

    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    breach(&mut game, enemy_capital);
    fortify(&mut game, enemy_outpost);
    let _capital_refresh = game.spawn_test_unit("scout", 0, game.cities[&enemy_capital].pos);
    let _outpost_refresh = game.spawn_test_unit("scout", 0, game.cities[&enemy_outpost].pos);
    ai.belief.observe(&game, 0);
    assert!(
            ai.campaign_city_value(
                &game,
                0,
                &game.cities[&enemy_capital],
                GrandStrategy::Conquest,
            ) < ai.campaign_city_value(
                &game,
                0,
                &game.cities[&enemy_outpost],
                GrandStrategy::Conquest,
            ),
            "once both geometry and defenses favor it, Domination must order the original capital first"
        );
}

#[test]
fn conquest_army_stages_before_diplomacy_opens_the_war() {
    let mut game = Game::new_full(2, 30, 18, 7_114, 300, 0, false);
    // A war has to be declarable, which means the two have met.
    game.record_contact(0, 1);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 60;
    let target_city = game.player_city_ids(1)[0];
    let objective = game.cities[&target_city].pos;

    // The declaration rule also requires a two-city operating base. Put
    // the second city close enough that this test isolates army staging.
    let second_site = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
                && game.wdist(**position, objective) <= 18
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, **position) >= 4)
        })
        .map(|(position, _)| *position)
        .next()
        .expect("test map has a legal second-city site");
    let settler = game.spawn_test_unit("settler", 0, second_site);
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();

    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let remote = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            game.wdist(*position, objective) >= 10
                && game.city_at(*position).is_none()
                && game.map.tiles[position]
                    .owner_city
                    .and_then(|city| game.cities.get(&city))
                    .is_none_or(|city| city.owner != 1)
        })
        .expect("test map has a remote muster position");
    let mut army: Vec<u32> = (0..3)
        .map(|_| game.spawn_test_unit("crossbowman", 0, remote))
        .collect();
    army.push(game.spawn_test_unit("swordsman", 0, remote));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target_city),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);

    assert!(!ai.campaign_staged_for_war(&game, 0, 1, objective, true));
    let before = game.wdist(game.units[&army[0]].pos, objective);
    assert_eq!(
        ai.campaign_staging_step(&mut game, 0, army[0], &plan),
        Some(true)
    );
    assert!(game.wdist(game.units[&army[0]].pos, objective) < before);

    ai.advanced_diplomacy(&mut game, 0, &plan);
    assert!(
        !game.players[0]
            .denounced_until
            .get(&1)
            .is_some_and(|until| *until > game.turn),
        "remote global power must not begin the diplomatic war countdown"
    );

    let staging: Vec<Pos> = game
        .wdisk(objective, 7)
        .into_iter()
        .filter(|position| {
            (3..=5).contains(&game.wdist(*position, objective)) && game.city_at(*position).is_none()
        })
        .take(army.len())
        .collect();
    assert_eq!(staging.len(), army.len());
    for (unit, position) in army.iter().zip(staging) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        game.units.get_mut(unit).unwrap().pos = position;
    }
    assert!(ai.campaign_staged_for_war(&game, 0, 1, objective, true));

    let taker_ring = game.units[&army[3]].pos;
    let near_taker = game
        .wdisk(objective, 7)
        .into_iter()
        .find(|position| game.wdist(*position, objective) == 7 && game.city_at(*position).is_none())
        .expect("test map has a tile for the following taker");
    let tile = game.map.tiles.get_mut(&near_taker).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.hills = false;
    tile.owner_city = None;
    game.units.get_mut(&army[3]).unwrap().pos = near_taker;
    assert!(
        ai.campaign_staged_for_war(&game, 0, 1, objective, true),
        "an unwalled city can be opened with three staged shooters and a strong taker close behind"
    );
    assert!(
        !ai.campaign_staged_for_war(&game, 0, 1, objective, false),
        "the shortened taker march belongs only to committed Domination"
    );
    game.cities.get_mut(&target_city).unwrap().wall_hp = 100;
    assert!(
        !ai.campaign_staged_for_war(&game, 0, 1, objective, true),
        "standing walls still require a melee unit on the staging ring"
    );
    game.cities.get_mut(&target_city).unwrap().wall_hp = 0;
    game.units.get_mut(&army[3]).unwrap().pos = taker_ring;

    ai.advanced_diplomacy(&mut game, 0, &plan);
    assert!(
        game.players[0]
            .denounced_until
            .get(&1)
            .is_some_and(|until| *until > game.turn),
        "the staged capture force should begin the formal-war countdown"
    );

    // A terminal threat must use the already-staged force even when the
    // rival's total military is too large for an elective war. Keep the
    // reinforcements away from the objective so this isolates the global
    // readiness gate from the local staging test above.
    game.players[0].denounced_until.remove(&1);
    game.players[1].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
        "exoplanet_expedition".to_string(),
    ]);
    let rival_muster = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            game.wdist(*position, objective) >= 10 && game.city_at(*position).is_none()
        })
        .expect("test map has a remote rival muster position");
    for _ in 0..12 {
        game.spawn_test_unit("swordsman", 1, rival_muster);
    }
    assert!(
        game.military_power(0) <= game.military_power(1) * 1.32 + 12.0,
        "the usual elective-war margin must reject this outnumbered army"
    );

    ai.advanced_diplomacy(&mut game, 0, &plan);
    assert!(
        game.is_at_war(0, 1),
        "a staged counterforce must immediately deny a terminal science threat"
    );
}

#[test]
fn recovery_requires_material_local_danger_and_ends_when_it_clears() {
    let mut game = Game::new_full(2, 30, 18, 7_218, 300, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 90;
    game.at_war.insert((0, 1));
    let home = game.player_city_ids(0)[0];
    let home_pos = game.cities[&home].pos;
    let intruder_pos = game
        .wdisk(home_pos, 6)
        .into_iter()
        .find(|position| game.wdist(*position, home_pos) == 3 && game.city_at(*position).is_none())
        .unwrap();
    let observer_pos = game
        .nbrs(intruder_pos)
        .into_iter()
        .find(|position| {
            *position != home_pos
                && game.city_at(*position).is_none()
                && game.unit_ids_at(*position).is_empty()
        })
        .unwrap();
    let far_pos = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.wdist(*position, home_pos) >= 9 && game.city_at(*position).is_none())
        .unwrap();
    for position in [intruder_pos, observer_pos, far_pos] {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.spawn_test_unit("scout", 0, observer_pos);
    assert!(
        game.player_can_see(0, intruder_pos),
        "the staged attackers must be visible to the defender"
    );
    for _ in 0..4 {
        game.spawn_test_unit("modern_armor", 0, far_pos);
    }
    let mut intruders = vec![game.spawn_test_unit("warrior", 1, intruder_pos)];
    let mut ai = AdvancedAi::new();

    assert_eq!(
        ai.threatened_city(&game, 0),
        None,
        "one losing contact in the outer radius must not recall a dominant army"
    );
    assert_eq!(ai.assess(&game, 0).strategy, GrandStrategy::Conquest);

    for _ in 0..4 {
        intruders.push(game.spawn_test_unit("modern_armor", 1, intruder_pos));
    }
    assert_eq!(ai.threatened_city(&game, 0), Some(home));
    let recovery = ai.assess(&game, 0);
    assert_eq!(recovery.strategy, GrandStrategy::Recovery);
    assert_eq!(recovery.threatened_city, Some(home));

    ai.plan = Some(recovery);
    for unit in intruders {
        game.remove_unit(unit);
    }
    assert!(
        ai.plan_stale(&game, 0),
        "clearing the emergency must resume the campaign immediately"
    );
    assert_eq!(ai.assess(&game, 0).strategy, GrandStrategy::Conquest);
}

#[test]
fn imminent_city_attack_triggers_before_the_aggregate_ratio_is_critical() {
    let mut game = Game::new_full(2, 30, 18, 7_219, 300, 0, false);
    let city = found_test_city(&mut game, 0);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 90;
    game.at_war.insert((0, 1));
    let city_pos = game.cities[&city].pos;
    let attack_tile = game
        .nbrs(city_pos)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        })
        .expect("test city needs an accessible attack tile");
    let horseman = game.spawn_test_unit("horseman", 1, attack_tile);
    game.spawn_test_unit("archer", 0, city_pos);
    game.spawn_test_unit("warrior", 0, city_pos);

    let pressure = AdvancedAi::city_pressure(&game, 0, city);
    assert!(
        (0.45..0.90).contains(&pressure),
        "fixture must be dangerous but below the old emergency ratio: {pressure:.3}"
    );
    assert!(
        game.attack_reach(horseman).contains(&city_pos),
        "the hostile must be able to attack the City Center next turn"
    );
    assert_eq!(
        AdvancedAi::new().threatened_city(&game, 0),
        Some(city),
        "an imminent legal city attack must not wait for a second hostile; pressure={pressure:.3}, defense={:.3}, attack={:.3}",
        game.city_strength(city),
        crate::game::effective_strength(game.unit_strength(&game.units[&horseman], false), game.units[&horseman].hp),
    );

    game.remove_unit(horseman);
    let warrior = game.spawn_test_unit("warrior", 1, attack_tile);
    assert!(
        game.attack_reach(warrior).contains(&city_pos),
        "the weak hostile must still be able to attack the City Center"
    );
    let visible = game.player_vision_frame(0);
    assert!(
        !AdvancedAi::imminent_city_attack(&game, 0, city, &visible),
        "a legal but underpowered attack must not raise the imminent alarm"
    );
}

#[test]
fn a_freshly_hit_city_outranks_an_undamaged_city_under_the_same_army() {
    let (mut game, recent, enemy_city) = timed_war_fixture(7_220);
    let quiet = game
        .player_city_ids(0)
        .into_iter()
        .find(|city| *city != recent)
        .expect("the fixture has a second home city");
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.turn = 90;
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));

    let recent_pos = game.cities[&recent].pos;
    let quiet_pos = game.cities[&quiet].pos;
    assert_ne!(recent_pos, quiet_pos);
    let attack_pos =
        game.map
            .tiles
            .keys()
            .copied()
            .find(|position| {
                game.city_at(*position).is_none()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.wdist(recent_pos, *position) <= 6
                    && game.wdist(quiet_pos, *position) <= 6
            })
            .expect("the two home cities share a visible pressure radius");
    let observer_pos =
        game.nbrs(attack_pos)
            .into_iter()
            .find(|position| {
                game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("the staged army has an adjacent observation tile");
    game.spawn_test_unit("scout", 0, observer_pos);
    assert!(game.player_can_see(0, attack_pos));

    for _ in 0..4 {
        game.spawn_test_unit("modern_armor", 1, attack_pos);
    }
    // Use the host-observed city strengths to reproduce the live shape: the
    // recently hit city can have more local support while an undamaged
    // neighbour has the worse raw hostile/friendly ratio.
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut game.host).observed_city_strength)
        .insert(recent, 200.0);
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut game.host).observed_city_strength)
        .insert(quiet, 190.0);
    game.cities.get_mut(&recent).unwrap().hp = 180;
    game.cities.get_mut(&recent).unwrap().last_attacked = game.turn;

    let recent_pressure = AdvancedAi::city_pressure(&game, 0, recent);
    let quiet_pressure = AdvancedAi::city_pressure(&game, 0, quiet);
    assert!(
        recent_pressure < quiet_pressure,
        "the raw radius ratio must reproduce the live overlap: recent {recent_pressure:.3}, quiet {quiet_pressure:.3}"
    );
    assert!(recent_pressure >= 0.90 && quiet_pressure >= 0.90);
    assert!(
        quiet_pressure - recent_pressure < FRESH_CITY_DAMAGE_PRIORITY,
        "the recency credit must only cover a modest overlap: recent {recent_pressure:.3}, quiet {quiet_pressure:.3}"
    );
    assert!(game.cities.contains_key(&enemy_city));
    assert_eq!(
        AdvancedAi::new().threatened_city(&game, 0),
        Some(recent),
        "a fresh city hit must outrank a slightly worse ratio at an undamaged neighbour"
    );

    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut game.host).observed_city_strength)
        .insert(quiet, 20.0);
    let overwhelming_quiet_pressure = AdvancedAi::city_pressure(&game, 0, quiet);
    assert!(
        overwhelming_quiet_pressure - recent_pressure >= FRESH_CITY_DAMAGE_PRIORITY,
        "the quiet city must be materially more dangerous in the guard case: recent {recent_pressure:.3}, quiet {overwhelming_quiet_pressure:.3}"
    );
    assert_eq!(
        AdvancedAi::new().threatened_city(&game, 0),
        Some(quiet),
        "recency must not override an overwhelmingly more dangerous city"
    );

    // A bridge restart or a skipped export can lose the last-hit timestamp,
    // while the host still reports the city's breached health bars. The
    // critically damaged city must remain the emergency target when the
    // neighbouring ratio is only modestly worse.
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut game.host).observed_city_strength)
        .insert(quiet, 190.0);
    game.cities.get_mut(&recent).unwrap().hp = 120;
    game.cities.get_mut(&recent).unwrap().last_attacked = 0;
    let damaged_pressure = AdvancedAi::city_pressure(&game, 0, recent);
    let quiet_pressure = AdvancedAi::city_pressure(&game, 0, quiet);
    assert!(
        quiet_pressure > damaged_pressure,
        "the raw ratio should still mildly prefer the healthy neighbour: damaged {damaged_pressure:.3}, quiet {quiet_pressure:.3}"
    );
    assert!(
        quiet_pressure - damaged_pressure
            < CRITICAL_CITY_DAMAGE_PRIORITY * f64::from(200 - 120) / 200.0,
        "the damage credit should cover only a modest ratio gap: damaged {damaged_pressure:.3}, quiet {quiet_pressure:.3}"
    );
    assert_eq!(
        AdvancedAi::new().threatened_city(&game, 0),
        Some(recent),
        "a breached city remains the emergency target even without recency metadata"
    );
}

/// A seat playing under an assigned victory target has always stood its
/// whole denial apparatus down. Five of the twelve runs the live seat was
/// LEADING on 2026-08-16/17 ended at t229-245 on a rival's victory the
/// counter never engaged — that seat plays `--victory science`. With
/// `deny_while_targeted`, match point overrides the lane's focus, and
/// ordinary pressure still does not.
#[test]
fn match_point_overrides_an_assigned_lane_when_enabled() {
    let mut game = Game::new_full(4, 30, 18, 7_215, 300, 0, false);
    for pid in 0..4 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.players[1].religion = Some("Rival Faith".to_string());
    for owner in [1, 2, 3] {
        let city = game.player_city_ids(owner)[0];
        game.cities
            .get_mut(&city)
            .unwrap()
            .pressure
            .insert("Rival Faith".to_string(), 1_000.0);
    }

    let mut targeted = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(targeted.urgent_victory_threat(&game, 1));
    assert_eq!(
        targeted.victory_denial(&game, 0),
        None,
        "an assigned lane keeps its focus while the flag is off"
    );
    targeted.enable_deny_while_targeted();
    assert_eq!(
        targeted.victory_denial(&game, 0),
        Some((1, GrandStrategy::Conquest)),
        "match point overrides the lane's focus"
    );

    // Ordinary pressure must not: below the match-point bar the assigned
    // lane's focus stands, flag or no flag.
    let city = game.player_city_ids(3)[0];
    game.cities.get_mut(&city).unwrap().pressure.clear();
    assert!(!targeted.urgent_victory_threat(&game, 1));
    assert_eq!(
        targeted.victory_denial(&game, 0),
        None,
        "sub-match-point pressure never distracts an assigned lane"
    );
}

/// An assigned lane reports 100% progress by design, but that must not erase
/// an observed rival's diplomatic match clock. This is the live Civ VI shape:
/// DVP comes directly from the public World Rankings screen, not a modeled
/// projection.
#[test]
fn urgent_diplomatic_stock_pressure_interrupts_a_completed_targeted_race() {
    let mut game = Game::new_full(3, 30, 18, 7_220, 300, 0, false);
    game.victory_conditions = crate::game::VictoryConditions::default();
    game.players[1].dvp = 16;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_deny_while_targeted();
    assert_eq!(
        ai.rival_pressure(&game, 1),
        (GrandStrategy::Diplomacy, 80),
        "sixteen DVP is an 80% public diplomatic clock"
    );
    assert!(
        !ai.denial_is_urgent(&game, 1),
        "the stock lead-time flag remains the explicit opt-in"
    );
    assert_eq!(
        ai.victory_denial(&game, 0),
        None,
        "ordinary pressure must not distract a completed assigned race"
    );

    ai.enable_stock_denial_lead_time();
    assert!(
        ai.denial_is_urgent(&game, 1),
        "the live bridge must recognize the DVP clock before the general 90 bar"
    );
    assert_eq!(
        ai.victory_denial(&game, 0),
        Some((1, GrandStrategy::Diplomacy)),
        "an urgent DVP leader must not be discarded by the assigned-lane margin"
    );
}

fn settlement_forecast_fixture(seed: u64) -> (Game, Pos, Vec<Pos>, Vec<Pos>) {
    let mut game = Game::new_full(1, 24, 16, seed, 120, 0, false);
    let center =
        game.map
            .tiles
            .keys()
            .copied()
            .find(|position| {
                game.wdisk(*position, 2).len() == 19
                    && game.map.get(*position).is_some_and(|tile| {
                        !game.rules.is_water(tile) && game.rules.is_passable(tile)
                    })
            })
            .expect("forecast fixture has an interior land tile");
    for position in game.wdisk(center, 2) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("desert");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.river_edges = [false; 6];
    }
    let mut first = game.nbrs(center).to_vec();
    first.sort_unstable();
    let mut second = game
        .wdisk(center, 2)
        .into_iter()
        .filter(|position| game.wdist(center, *position) == 2)
        .collect::<Vec<_>>();
    second.sort_unstable();
    (game, center, first, second)
}

fn shape_forecast_tile(
    game: &mut Game,
    position: Pos,
    terrain: &str,
    hills: bool,
    resource: Option<&str>,
) {
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.terrain = Name::new(terrain);
    tile.hills = hills;
    tile.resource = resource.map(Name::new);
}

#[test]
fn victory_specialization_starts_at_the_game_halfway_point() {
    let mut game = Game::new(2, 24, 16, 76_004, 300, 0);
    assert!(!AdvancedAi::victory_specialization_active(&game));
    game.turn = 149;
    assert!(
        !AdvancedAi::victory_specialization_active(&game),
        "turn 149 of a 300-turn game is still development"
    );
    game.turn = 150;
    assert!(
        AdvancedAi::victory_specialization_active(&game),
        "the victory lane takes over at halfway"
    );

    game.max_turns = 0;
    game.world_era = 3;
    assert!(!AdvancedAi::victory_specialization_active(&game));
    game.world_era = 4;
    assert!(AdvancedAi::victory_specialization_active(&game));
}

#[test]
fn culture_buildup_keeps_the_city_target_while_starting_the_culture_plan() {
    let mut game = Game::new_full(2, 44, 28, 76_008, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let all: Vec<_> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(all);
    game.game_speed = crate::setup::GameSpeed::Online;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.city_target_floor = 4;
    game.turn = 83;
    assert_eq!(ai.assess(&game, 0).strategy, GrandStrategy::Expansion);
    game.turn = 84;
    let plan = ai.assess(&game, 0);
    assert_eq!(plan.strategy, GrandStrategy::Culture);
    assert!(
        plan.desired_cities >= 4,
        "buildup must keep asking for a larger empire"
    );
}

#[test]
fn extending_an_online_verification_game_does_not_delay_specialization() {
    let mut game = Game::new(2, 24, 16, 76_005, 650, 0);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 124;
    assert!(!AdvancedAi::victory_specialization_active(&game));
    game.turn = 125;
    assert!(AdvancedAi::victory_specialization_active(&game));
    game.max_turns = 100;
    game.turn = 50;
    assert!(AdvancedAi::victory_specialization_active(&game));
}

#[test]
fn production_deadline_uses_the_items_policy_acceleration() {
    let mut game = Game::new(2, 24, 16, 76_006, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = game.player_city_ids(0)[0];
    let ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    let counts = ai.counts(&game, 0);
    let item = Item::Unit {
        unit: crate::name!("warrior"),
    };
    // Hold the board and raw military value fixed. Only Agoge's acceleration
    // changes: an unfinished build misses the cap without it, fits with it.
    let production = game.city_yields(cid).production.max(1.0);
    let cost = game.item_cost_for_city(0, cid, &item);
    game.cities.get_mut(&cid).unwrap().production = cost - production * 8.0;
    game.turn = 244;
    assert_eq!(
        ai.production_value(&game, 0, cid, &item, &plan, &counts),
        -1_500.0
    );
    game.players[0].policies.insert(crate::name!("agoge"));
    assert!(game.item_prod_mult(0, cid, Some(&item)) >= 1.5);
    assert_ne!(
        ai.production_value(&game, 0, cid, &item, &plan, &counts),
        -1_500.0
    );
}

#[test]
fn religious_openings_fill_available_prophet_slots_with_stable_contenders() {
    let mut game = Game::new_full(4, 34, 20, 76_101, 300, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..4 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
        capitals.push(game.player_city_ids(pid)[0]);
    }
    for (pid, capital) in capitals.into_iter().enumerate() {
        let anchor = game.cities[&capital].pos;
        found_nearby_test_city(&mut game, pid, anchor);
    }
    game.current = 0;
    game.turn = 60;

    let ai = AdvancedAi::new();
    let contenders: Vec<_> = (0..4)
        .filter(|pid| ai.religious_opening_viable(&game, *pid))
        .collect();
    assert_eq!(contenders.len(), game.max_religions().min(4));

    let founder = contenders[0];
    game.players[founder].religion = Some("Rival Faith".to_string());
    let counters = (0..4)
        .filter(|pid| ai.religious_opening_viable(&game, *pid))
        .count();
    assert_eq!(counters, (game.max_religions() - 1).min(3));
}

#[test]
fn strategic_plan_denies_an_imminent_victory_instead_of_farming_a_weak_rival() {
    let establish_capitals = |game: &mut Game| {
        for pid in 0..3 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.current = pid;
            game.apply(pid, &Action::FoundCity { unit: settler })
                .unwrap();
        }
        game.current = 0;
        game.turn = 190;
        for rival in 1..game.players.len() {
            game.record_contact(0, rival);
        }
    };

    let mut science = Game::new_full(3, 36, 22, 761, 300, 0, false);
    establish_capitals(&mut science);
    science.players[2].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
        "exoplanet_expedition".to_string(),
    ]);
    science.players[2].exoplanet_distance = 42.0;
    let ai = AdvancedAi::new();
    let pressure = ai.rival_victory_pressure(&science, 2);
    assert_eq!(pressure.strategy, GrandStrategy::Science);
    assert!(pressure.progress >= 95);
    let plan = ai.assess(&science, 0);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(plan.target_player, Some(2));

    let mut culture = Game::new_full(3, 36, 22, 762, 300, 0, false);
    establish_capitals(&mut culture);
    culture.record_contact(1, 0);
    culture.record_contact(1, 2);
    culture.players[1].tourism_lifetime = 300_000.0;
    culture.players[0].culture_lifetime = 100.0;
    culture.players[2].culture_lifetime = 100.0;
    let pressure = ai.rival_victory_pressure(&culture, 1);
    assert_eq!(pressure.strategy, GrandStrategy::Culture);
    assert_eq!(pressure.progress, 100);
    let plan = ai.assess(&culture, 0);
    assert_eq!(plan.strategy, GrandStrategy::Culture);
    assert_eq!(plan.target_player, Some(1));
}

#[test]
fn science_denial_starts_when_the_final_expedition_launches() {
    let mut game = Game::new_full(3, 36, 22, 76_120, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 190;
    for rival in 1..game.players.len() {
        game.record_contact(0, rival);
    }
    game.players[2]
        .science_projects
        .insert("exoplanet_expedition".to_string());

    let ai = AdvancedAi::new();
    let pressure = ai.rival_victory_pressure(&game, 2);
    assert_eq!(pressure.strategy, GrandStrategy::Science);
    assert_eq!(pressure.progress, 78);
    assert_eq!(
        ai.victory_denial(&game, 0),
        Some((2, GrandStrategy::Conquest)),
        "the final launch must leave the defender time to begin its counter-campaign"
    );
    let plan = ai.assess(&game, 0);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(plan.target_player, Some(2));

    // The three response shapes on one position, so the arms cannot
    // silently converge: ship declares, `counter_in_lane` races the same
    // rival, `counter_stand_down` lets this threat pass. All three read
    // the identical pressure, so what separates them is the answer and
    // never the perception.
    let mut in_lane = AdvancedAi::new();
    in_lane.counter_in_lane = true;
    assert_eq!(
        in_lane.victory_denial(&game, 0),
        Some((2, GrandStrategy::Science))
    );

    let mut stand_down = AdvancedAi::new();
    stand_down.counter_stand_down = true;
    assert_eq!(stand_down.victory_denial(&game, 0), None);
    assert_eq!(stand_down.rival_victory_pressure(&game, 2).progress, 78);
}

/// ★★★★ In the last quarter the shipped score term reads whoever leads on
/// score as "close to winning", and the stock counter is a war: run
/// civvis-20260816T110555Z declared on a rival with twice its score at
/// t211 and lost a city. See `counter_in_lane`. On the live seat the same
/// alarm asks for the Expansion lane; the stock controller still declares.
#[test]
fn the_live_seat_races_the_score_leader_instead_of_declaring_on_it() {
    let mut game = Game::new_full(3, 36, 22, 76_121, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 240; // the last quarter of 300
    for rival in 1..game.players.len() {
        game.record_contact(0, rival);
    }
    // Rival 2 leads the tally by a wide margin: sixty techs at two points each.
    let techs: Vec<Name> = game.rules.techs.keys().take(60).copied().collect();
    for tech in techs {
        game.players[2].techs.insert(tech);
    }
    assert!(
        game.score(2) > 2 * game.score(0),
        "fixture precondition: rival 2 leads on score ({} vs {})",
        game.score(2),
        game.score(0)
    );

    let stock = AdvancedAi::new();
    let pressure = stock.rival_victory_pressure(&game, 2);
    assert_eq!(
        pressure.strategy,
        GrandStrategy::Expansion,
        "the score clock names the leader"
    );
    assert!(
        pressure.progress >= 78,
        "and calls it close to winning ({})",
        pressure.progress
    );
    assert_eq!(
        stock.victory_denial(&game, 0),
        Some((2, GrandStrategy::Conquest)),
        "the stock controller answers the score leader with a war"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(live.counter_in_lane, "the live seat carries the treatment");
    assert_eq!(
        live.victory_denial(&game, 0),
        Some((2, GrandStrategy::Expansion)),
        "the live seat races the leader in its lane and declares on nobody"
    );
    let plan = live.assess(&game, 0);
    assert_ne!(
        (plan.strategy, plan.target_player),
        (GrandStrategy::Conquest, Some(2)),
        "no denial war on the live seat: {:?}",
        (plan.strategy, plan.target_player)
    );

    // Withheld: the same seat declares as the stock controller does.
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge();
    withheld.disable_counter_in_lane();
    assert_eq!(
        withheld.victory_denial(&game, 0),
        Some((2, GrandStrategy::Conquest))
    );
    assert!(!AdvancedAi::new().counter_in_lane);
    assert!(!AdvancedAi::legacy().counter_in_lane);
}

#[test]
fn religious_match_point_interrupts_before_the_winning_conversion() {
    let mut game = Game::new_full(4, 42, 24, 7_621, 300, 0, false);
    for pid in 0..4 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 150;
    for rival in 1..game.players.len() {
        game.record_contact(0, rival);
    }
    game.players[3].religion = Some("Runaway Faith".to_string());
    for owner in 1..4 {
        let city = game.player_city_ids(owner)[0];
        game.cities
            .get_mut(&city)
            .unwrap()
            .pressure
            .insert("Runaway Faith".to_string(), 1_000.0);
    }

    let ai = AdvancedAi::new();
    let pressure = ai.rival_victory_pressure(&game, 3);
    assert_eq!(pressure.strategy, GrandStrategy::Religion);
    assert_eq!(pressure.progress, 75);
    assert_eq!(
        ai.victory_denial(&game, 0),
        Some((3, GrandStrategy::Conquest)),
        "a non-founder must attack before the fourth conversion ends the game"
    );
    let plan = ai.assess(&game, 0);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(plan.target_player, Some(3));

    game.players[0].religion = Some("Home Faith".to_string());
    let home = game.player_city_ids(0)[0];
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 1_000.0);
    assert_eq!(
        ai.victory_denial(&game, 0),
        Some((3, GrandStrategy::Religion)),
        "a founder should defend its cities with its own religion"
    );
}

/// The military answer to a religious offensive: step onto an adjacent
/// enemy Missionary inside our own territory and condemn it.
#[test]
fn military_units_step_onto_and_condemn_enemy_missionaries() {
    let mut game = Game::new_full(2, 30, 18, 7_631, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.at_war.insert((0, 1));
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    // Both staged tiles must be free: the capital's own starting units
    // stand in this ring, and a friendly unit already there blocks the
    // step onto the intruder.
    let soldier_tile = game
        .nbrs(home)
        .into_iter()
        .find(|p| {
            game.unit_ids_at(*p).is_empty()
                && game
                    .map
                    .get(*p)
                    .is_some_and(|t| game.rules.is_passable(t) && !game.rules.is_water(t))
        })
        .unwrap();
    // Condemning is a defense of our own territory, so the intruder has
    // to stand on a tile the capital actually owns - one that borders
    // both the soldier and the city centre.
    let intruder_tile = game
        .nbrs(soldier_tile)
        .into_iter()
        .find(|p| {
            *p != home
                && game.nbrs(home).contains(p)
                && game.unit_ids_at(*p).is_empty()
                && game
                    .map
                    .get(*p)
                    .is_some_and(|t| game.rules.is_passable(t) && !game.rules.is_water(t))
        })
        .unwrap();
    for position in [soldier_tile, intruder_tile] {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.improvement = None;
        tile.hills = false;
    }
    game.map.set_river_edge(soldier_tile, intruder_tile, false);
    let soldier = game.spawn_test_unit("warrior", 0, soldier_tile);
    let missionary = game.spawn_test_unit("missionary", 1, intruder_tile);
    game.units.get_mut(&missionary).unwrap().religion = Some("Rival Faith".to_string());

    let mut ai = AdvancedAi::new();
    assert!(ai.condemn_step(&mut game, 0, soldier), "should engage");
    assert!(
        !game.units.contains_key(&missionary),
        "the adjacent missionary should be condemned, not ignored"
    );
}

#[test]
fn non_founder_buys_adopted_faith_missionaries_to_defend_home() {
    let mut game = Game::new_full(3, 42, 24, 7_624, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let converted_capital = game.player_city_ids(0)[0];
    let adopted_city = found_test_city(&mut game, 0);
    install_test_holy_site(&mut game, adopted_city);
    game.current = 0;
    game.turn = 150;
    // Player 0 founded no religion; a living rival's faith holds their
    // capital while a founderless neighbor faith holds the second city.
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].faith = 600.0;
    game.players[1].religion = Some("Runaway Faith".to_string());
    game.cities
        .get_mut(&converted_capital)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 1_000.0);
    game.cities
        .get_mut(&adopted_city)
        .unwrap()
        .pressure
        .insert("Neighbor Faith".to_string(), 1_000.0);

    let mut ai = AdvancedAi::new();
    let threat = ai
        .home_conversion_threat(&game, 0)
        .expect("a rival majority in the capital is a home threat");
    assert_eq!(threat, "Runaway Faith");
    ai.religious_defense(&mut game, 0, &threat);

    let missionary = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "missionary")
        .expect("defense should buy a missionary of the adopted faith");
    let missionary = missionary.id;
    assert_eq!(
        game.units[&missionary].religion.as_deref(),
        Some("Neighbor Faith")
    );
    assert_eq!(game.units[&missionary].pos, game.cities[&adopted_city].pos);

    // The player founded no religion, so the unit controller must follow the
    // purchased unit's adopted faith rather than returning early. Place it in
    // the converted capital to prove it spends a charge reconverting the home
    // city instead of becoming an inert Faith sink.
    let converted_pos = game.cities[&converted_capital].pos;
    let before = game.cities[&converted_capital]
        .pressure
        .get("Neighbor Faith")
        .copied()
        .unwrap_or(0.0);
    game.units.get_mut(&missionary).unwrap().pos = converted_pos;
    game.units.get_mut(&missionary).unwrap().moves_left = 4.0;
    assert!(AdvancedAi::new().advanced_missionary_step(&mut game, 0, missionary, false));
    assert!(
        game.cities[&converted_capital]
            .pressure
            .get("Neighbor Faith")
            .copied()
            .unwrap_or(0.0)
            > before,
        "the adopted defender must spread into the threatened capital"
    );
    assert_eq!(game.units[&missionary].charges, 2);
}

#[test]
fn non_founder_buys_defense_before_an_approaching_rival_missionary_spreads() {
    let mut game = Game::new_full(3, 42, 24, 7_625, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let capital = game.player_city_ids(0)[0];
    let adopted_city = found_test_city(&mut game, 0);
    install_test_holy_site(&mut game, adopted_city);
    game.current = 0;
    game.turn = 150;
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].faith = 600.0;
    game.players[1].religion = Some("Runaway Faith".to_string());
    for city in [capital, adopted_city] {
        game.cities
            .get_mut(&city)
            .unwrap()
            .pressure
            .insert("Neighbor Faith".to_string(), 1_000.0);
    }

    let capital_pos = game.cities[&capital].pos;
    let approach =
        game.wdisk(capital_pos, 4)
            .into_iter()
            .find(|position| {
                game.wdist(*position, capital_pos) == 4
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.unit_ids_at(*position).is_empty()
            })
            .expect("the capital has a clear one-turn religious approach tile");
    let rival = game.spawn_test_unit("missionary", 1, approach);
    game.units.get_mut(&rival).unwrap().religion = Some("Runaway Faith".to_string());

    let mut ai = AdvancedAi::new();
    assert_eq!(
        ai.home_conversion_threat(&game, 0).as_deref(),
        Some("Runaway Faith"),
        "the approaching rival must trigger defense before it adds pressure"
    );
    ai.religious_defense(&mut game, 0, "Runaway Faith");

    let defender = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "missionary")
        .expect("the still-adopted Holy Site must buy the early defender");
    assert_eq!(defender.religion.as_deref(), Some("Neighbor Faith"));
    assert_eq!(defender.pos, game.cities[&adopted_city].pos);
    assert!(game.players[0].faith < 600.0);
}

#[test]
fn apostle_launches_inquisition_before_evangelizing_when_core_is_lost() {
    let mut game = Game::new_full(2, 30, 18, 7_623, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let holy_city = game.player_city_ids(0)[0];
    let converted_city = found_test_city(&mut game, 0);
    game.current = 0;
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[0].holy_city = Some(holy_city);
    game.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into()];
    game.cities
        .get_mut(&holy_city)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 1_000.0);
    game.cities
        .get_mut(&converted_city)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);
    let apostle = game.spawn_test_unit("apostle", 0, game.cities[&holy_city].pos);
    game.units.get_mut(&apostle).unwrap().religion = Some("Home Faith".to_string());

    assert!(AdvancedAi::new().advanced_religious_step(&mut game, 0, apostle, false));
    assert!(!game.units.contains_key(&apostle));
    assert_eq!(
        game.players[0]
            .counters
            .get("inquisition")
            .copied()
            .unwrap_or(0),
        1
    );
    assert_eq!(game.players[0].religion_beliefs.len(), 2);
}

#[test]
fn religious_strategy_reconverts_its_core_before_chasing_foreign_cities() {
    let mut game = Game::new_full(2, 30, 18, 763, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.players[0].religion = Some("Our Faith".to_string());
    let home = game.player_city_ids(0)[0];
    let foreign = game.player_city_ids(1)[0];
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);
    game.cities
        .get_mut(&foreign)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);
    let missionary = game.spawn_test_unit("missionary", 0, game.cities[&home].pos);
    game.units.get_mut(&missionary).unwrap().religion = Some("Our Faith".to_string());

    assert!(AdvancedAi::new().advanced_missionary_step(&mut game, 0, missionary, true));
    assert!(
        game.cities[&home]
            .pressure
            .get("Our Faith")
            .copied()
            .unwrap_or(0.0)
            > 0.0
    );
    assert_eq!(game.units[&missionary].pos, game.cities[&home].pos);
}

#[test]
fn nonreligious_strategy_reinforces_its_founded_faith_before_conversion() {
    let mut game = Game::new_full(2, 30, 18, 7_634, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.players[0].religion = Some("Our Faith".to_string());
    let home = game.player_city_ids(0)[0];
    game.cities.get_mut(&home).unwrap().pressure.extend([
        ("Our Faith".to_string(), 1_000.0),
        ("Rival Faith".to_string(), 600.0),
    ]);
    assert_eq!(game.city_religion(&game.cities[&home]), Some("Our Faith"));
    let missionary = game.spawn_test_unit("missionary", 0, game.cities[&home].pos);
    game.units.get_mut(&missionary).unwrap().religion = Some("Our Faith".to_string());
    let before = game.cities[&home].pressure["Our Faith"];

    assert!(AdvancedAi::targeting(VictoryTarget::Science)
        .advanced_missionary_step(&mut game, 0, missionary, false));
    assert!(game.cities[&home].pressure["Our Faith"] > before);
    assert_eq!(game.units[&missionary].charges, 2);
    game.units.get_mut(&missionary).unwrap().moves_left = 4.0;
    assert!(
        !AdvancedAi::targeting(VictoryTarget::Science)
            .advanced_missionary_step(&mut game, 0, missionary, false),
        "a defensive unit must hold once its home is safe instead of starting a foreign crusade"
    );
}

#[test]
fn missionary_routes_to_spread_range_around_a_mountain_detour() {
    let mut game = Game::new_full(2, 30, 18, 7_633, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.players[0].religion = Some("Our Faith".to_string());
    let target_city = game.player_city_ids(1)[0];
    let target = game.cities[&target_city].pos;
    game.cities
        .get_mut(&target_city)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);
    // Saturate the missionary's own capital so the rival city is the only
    // thing left to convert. This case is about *routing*, and without it
    // the answer depends on where the generated map happened to put home:
    // a capital that lands near the missionary outscores a foreign city
    // three hexes away and the unit walks west, which is a correct choice
    // about a different question.
    let home_city = game.player_city_ids(0)[0];
    game.cities
        .get_mut(&home_city)
        .unwrap()
        .pressure
        .insert("Our Faith".to_string(), 100_000.0);

    let start = (target.0 - 3, target.1);
    let direct = (target.0 - 2, target.1);
    let detour = (target.0 - 2, target.1 - 1);
    let onward = (target.0 - 1, target.1 - 1);
    for position in [start, direct, detour, onward] {
        assert!(game.map.tiles.contains_key(&position));
    }
    // Flatten the approach so the detour is the only obstacle. Reading the
    // generated terrain instead left the case at the mercy of whatever the
    // seed happened to put beside the target - a river edge or a cliff in
    // the corridor blocks the first step for reasons the case is not about.
    for position in game.wdisk(target, 4) {
        if position == target {
            continue;
        }
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.cliff_edges = [false; 6];
        tile.river_edges = [false; 6];
    }
    game.map.tiles.get_mut(&direct).unwrap().terrain = crate::name!("mountain");

    let missionary = game.spawn_test_unit("missionary", 0, start);
    game.units.get_mut(&missionary).unwrap().religion = Some("Our Faith".to_string());
    let ai = AdvancedAi::new();
    assert!(ai.advanced_missionary_step(&mut game, 0, missionary, true));
    assert_eq!(
        game.wdist(game.units[&missionary].pos, target),
        3,
        "the first legal route step must accept a sideways mountain detour"
    );

    for _ in 0..8 {
        if !game.units.contains_key(&missionary) || game.units[&missionary].charges < 3 {
            break;
        }
        game.units.get_mut(&missionary).unwrap().moves_left = 4.0;
        assert!(ai.advanced_missionary_step(&mut game, 0, missionary, true));
    }
    assert!(
        !game.units.contains_key(&missionary) || game.units[&missionary].charges < 3,
        "a reachable foreign city must receive a spread instead of trapping the unit"
    );
}

#[test]
fn apostles_complete_one_worship_and_one_enhancer_belief_for_the_plan() {
    let mut game = Game::new(2, 24, 16, 7_632, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.players[0].religion = Some("Planned Faith".to_string());
    // Native mirrors retain the pantheon as well as the two founding beliefs.
    game.players[0].pantheon = Some("divine_spark".to_string());
    game.players[0].religion_beliefs =
        vec!["divine_spark".into(), "work_ethic".into(), "tithe".into()];
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    let first = game.spawn_test_unit("apostle", 0, game.cities[&city].pos);
    game.units.get_mut(&first).unwrap().religion = Some("Planned Faith".to_string());
    assert!(ai.advanced_religious_step(&mut game, 0, first, false));
    assert!(game.players[0].religion_beliefs.contains(&"wat".into()));

    let second = game.spawn_test_unit("apostle", 0, game.cities[&city].pos);
    game.units.get_mut(&second).unwrap().religion = Some("Planned Faith".to_string());
    assert!(ai.advanced_religious_step(&mut game, 0, second, false));
    assert_eq!(game.religion_belief_count(0), 4);
    assert_eq!(game.players[0].religion_beliefs.len(), 5);
    assert_eq!(
        game.players[0]
            .religion_beliefs
            .iter()
            .filter(|belief| game.rules.beliefs.enhancer.contains_key(belief))
            .count(),
        1
    );
    assert_eq!(
        game.players[0]
            .religion_beliefs
            .iter()
            .filter(|belief| game.rules.beliefs.worship.contains_key(belief))
            .count(),
        1
    );
}

#[test]
fn science_target_reserves_a_spaceport_then_queues_the_project_chain() {
    let mut g = Game::new(2, 24, 16, 71, 200, 0);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    let site = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != g.cities[&city].pos)
        .unwrap();
    {
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.players[0].techs.insert(crate::name!("rocketry"));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut g, 0);
    let spaceport = match g.cities[&city].queue.first() {
        Some(Item::District { district, pos }) if district == "spaceport" => *pos,
        queued => panic!("expected a queued spaceport, got {queued:?}"),
    };

    g.cities.get_mut(&city).unwrap().queue.clear();
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), spaceport);
    ai.science_production(&mut g, 0);
    assert!(matches!(
        g.cities[&city].queue.first(),
        Some(Item::Project { project }) if project == "launch_earth_satellite"
    ));
}

/// The live Emperor science seat queued nine Spaceports from t149 through
/// t169, despite the drive's one-pad opening. The dedicated pass already
/// knew the 1→2→3 pacing; the generic production sweep did not honor it and
/// every mature city could take the ordinary 250-point fallback. Queued pads
/// — including one behind another item — must reserve the same small budget
/// as standing ones, then Moon and Mars unlock the next two sites.
#[test]
fn science_spaceport_queues_follow_the_project_milestones() {
    let mut game = Game::new(2, 32, 24, 71_003, 320, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found capital");
    let mut cities = game.player_city_ids(0);
    while cities.len() < 4 {
        found_test_city(&mut game, 0);
        cities = game.player_city_ids(0);
    }
    // New test cities inherit whatever terrain the map generator placed.
    // Normalize their owned plots so every city has a legal Spaceport site;
    // the test is about the empire-wide reservation, not terrain placement.
    for city in &cities {
        let center = game.cities[city].pos;
        let owned = game.cities[city].owned_tiles.clone();
        for position in owned {
            if position == center {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
            tile.improvement = None;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
        }
    }
    game.players[0].techs.insert(crate::name!("rocketry"));
    game.max_turns = 100_000;
    game.turn = game.max_turns / 2;
    for city in &cities {
        game.cities.get_mut(city).expect("test city").pop = 12;
    }
    let yields = std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments);
    for (rank, city) in cities.iter().enumerate() {
        yields.insert(
            *city,
            Yields {
                production: 40.0 + rank as f64 * 20.0,
                ..Yields::default()
            },
        );
    }

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let adaptive = AdvancedAi::new();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let spaceport_item = |board: &Game, city: u32| {
        board
            .producible_items(0, city)
            .into_iter()
            .find(|item| {
                matches!(item, Item::District { district, .. }
                    if board.district_family(*district) == "spaceport")
            })
            .expect("each mature fixture city can build a Spaceport")
    };

    // The dedicated pass chooses exactly one opening pad, and a second call
    // cannot open another before the first has finished.
    ai.science_production(&mut game, 0);
    let opening = cities
        .iter()
        .copied()
        .find(|city| {
            matches!(game.cities[city].queue.first(),
                Some(Item::District { district, .. })
                    if game.district_family(*district) == "spaceport")
        })
        .expect("the science pass reserves its first launch site");
    ai.science_production(&mut game, 0);
    assert_eq!(
        cities
            .iter()
            .filter(|city| {
                game.cities[city].queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if game.district_family(*district) == "spaceport")
                })
            })
            .count(),
        1,
        "one queued opening pad holds the empire-wide budget"
    );

    // The first pad is occupied by Earth Satellite for several turns. The
    // v2 drive should use that known queue commitment to build the next pad
    // in parallel rather than waiting for the project to complete.
    let mut staged = game.clone();
    staged.cities.get_mut(&opening).unwrap().queue.clear();
    install_ai_test_district(&mut staged, opening, "spaceport");
    staged.cities.get_mut(&opening).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    let mut drive = AdvancedAi::targeting(VictoryTarget::Science);
    drive.enable_science_victory_drive_2();
    drive.maintain_science_drive(&staged, 0);
    assert!(
        drive.science_drive_active(),
        "the assigned v2 lane is active"
    );
    assert_eq!(
        drive.science_spaceport_target(&staged, 0),
        2,
        "an active Earth Satellite queue unlocks the second pad"
    );
    drive.science_production(&mut staged, 0);
    assert_eq!(
        AdvancedAi::science_spaceport_commitments(&staged, 0),
        2,
        "the second pad starts while Earth Satellite is still queued"
    );
    assert!(
        cities
            .iter()
            .copied()
            .filter(|city| *city != opening)
            .any(|city| {
                staged.cities[&city].queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if staged.district_family(*district) == "spaceport")
                })
            }),
        "a different city receives the parallel Spaceport"
    );

    let counts = ai.counts(&game, 0);
    for city in cities.iter().copied().filter(|city| *city != opening) {
        let item = spaceport_item(&game, city);
        assert!(
            ai.production_value(&game, 0, city, &item, &plan, &counts) <= -10_000.0,
            "the generic scorer must not start a second opening pad in city {city}"
        );
    }

    // Finish the opening pad, then the normal science target opens exactly
    // one more at the Moon milestone.
    game.cities.get_mut(&opening).unwrap().queue.clear();
    install_ai_test_district(&mut game, opening, "spaceport");
    game.players[0].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
    ]);
    assert_eq!(
        adaptive.science_spaceport_target(&game, 0),
        2,
        "the adaptive Science lane follows the same Moon milestone"
    );
    let counts = ai.counts(&game, 0);
    let phase_two: Vec<(u32, Item, f64)> = cities
        .iter()
        .copied()
        .filter(|city| *city != opening)
        .map(|city| {
            let item = spaceport_item(&game, city);
            let value = ai.production_value(&game, 0, city, &item, &plan, &counts);
            (city, item, value)
        })
        .collect();
    let admitted: Vec<&(u32, Item, f64)> = phase_two
        .iter()
        .filter(|(_, _, value)| *value > -10_000.0)
        .collect();
    assert_eq!(
        admitted.len(),
        1,
        "Moon permits exactly one second launch site: {phase_two:?}"
    );
    let adaptive_counts = adaptive.counts(&game, 0);
    let adaptive_phase_two: Vec<f64> = cities
        .iter()
        .copied()
        .filter(|city| *city != opening)
        .map(|city| {
            let item = spaceport_item(&game, city);
            adaptive.production_value(&game, 0, city, &item, &plan, &adaptive_counts)
        })
        .collect();
    assert_eq!(
        adaptive_phase_two
            .iter()
            .filter(|value| **value > -10_000.0)
            .count(),
        1,
        "the adaptive lane must reserve only one second launch site: {adaptive_phase_two:?}"
    );
    let second = admitted[0].0;
    let second_item = admitted[0].1.clone();

    // The second pad can sit behind another queue item and still reserves its
    // slot; queue depth must not reopen the generic fallback in every city.
    game.cities.get_mut(&second).unwrap().queue = vec![
        Item::Unit {
            unit: crate::name!("builder"),
        },
        second_item,
    ];
    let counts = ai.counts(&game, 0);
    for city in cities
        .iter()
        .copied()
        .filter(|city| *city != opening && *city != second)
    {
        let item = spaceport_item(&game, city);
        assert!(
            ai.production_value(&game, 0, city, &item, &plan, &counts) <= -10_000.0,
            "the queued second pad must hold its slot for city {city}"
        );
    }

    game.players[0]
        .science_projects
        .insert("launch_mars_colony".to_string());
    assert_eq!(
        adaptive.science_spaceport_target(&game, 0),
        3,
        "the adaptive Science lane follows the Mars milestone"
    );
    let counts = ai.counts(&game, 0);
    let phase_three = cities
        .iter()
        .copied()
        .filter(|city| *city != opening && *city != second)
        .filter(|city| {
            let item = spaceport_item(&game, *city);
            ai.production_value(&game, 0, *city, &item, &plan, &counts) > -10_000.0
        })
        .count();
    assert_eq!(
        phase_three, 1,
        "Mars unlocks one final laser-flight Spaceport, not every remaining city"
    );
    let adaptive_counts = adaptive.counts(&game, 0);
    let adaptive_phase_three = cities
        .iter()
        .copied()
        .filter(|city| *city != opening && *city != second)
        .filter(|city| {
            let item = spaceport_item(&game, *city);
            adaptive.production_value(&game, 0, *city, &item, &plan, &adaptive_counts) > -10_000.0
        })
        .count();
    assert_eq!(
        adaptive_phase_three, 1,
        "the adaptive lane must reserve one final launch site"
    );
}

/// A placed Spaceport leaves the production queue but still occupies the
/// district plot. The live mirror stores that state as a tile foundation, so
/// it must consume the same cap as a queued or completed pad. This is the
/// t193/t207 shape from civvis-20260901T230916Z: a lower-production city with
/// an unfinished foundation must keep a higher-production city from opening a
/// fresh fourth commitment.
#[test]
fn science_spaceport_cap_counts_placed_foundations_as_commitments() {
    let mut game = Game::new_full(1, 40, 24, 71_004, 320, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found capital");
    let mut cities = game.player_city_ids(0);
    while cities.len() < 4 {
        found_test_city(&mut game, 0);
        cities = game.player_city_ids(0);
    }
    game.max_turns = 0;
    game.players[0].techs.insert(crate::name!("rocketry"));
    game.players[0]
        .science_projects
        .insert("launch_mars_colony".to_string());

    // Normalize the fixture so the only variable is the Spaceport state.
    for city in &cities {
        let center = game.cities[city].pos;
        for position in game.cities[city].owned_tiles.clone() {
            if position == center {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
            tile.improvement = None;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
        }
    }
    for (rank, city) in cities.iter().copied().enumerate() {
        std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            city,
            Yields {
                production: rank as f64 * 100.0,
                ..Yields::default()
            },
        );
    }

    install_ai_test_district(&mut game, cities[0], "spaceport");
    install_ai_test_district(&mut game, cities[1], "spaceport");

    let foundation_city = cities[2];
    let foundation_item = game
        .producible_items(0, foundation_city)
        .into_iter()
        .find(|item| {
            matches!(item, Item::District { district, .. }
                if game.district_family(*district) == "spaceport")
        })
        .expect("the third city can place a Spaceport");
    let foundation_pos = match foundation_item {
        Item::District { pos, .. } => pos,
        item => panic!("expected a Spaceport item, got {item:?}"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: foundation_city,
            item: foundation_item,
        },
    )
    .expect("place a Spaceport foundation");
    // Civ VI removes a placed district from the queue once its plot is chosen.
    game.cities.get_mut(&foundation_city).unwrap().queue.clear();
    assert!(game.map.tiles[&foundation_pos]
        .district_foundation
        .as_ref()
        .is_some_and(|foundation| game.district_family(foundation.district) == "spaceport"));

    let free_city = cities[3];
    let free_item = game
        .producible_items(0, free_city)
        .into_iter()
        .find(|item| {
            matches!(item, Item::District { district, .. }
                if game.district_family(*district) == "spaceport")
        })
        .expect("the fourth city can place a Spaceport");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(AdvancedAi::science_spaceport_commitments(&game, 0), 3);
    assert_eq!(
        ai.science_spaceport_retained_cities(&game, 0),
        std::iter::once(foundation_city).collect(),
        "an existing foundation fills the final launch-site slot before a fresh city"
    );
    assert_eq!(
        ai.production_value(&game, 0, free_city, &free_item, &plan, &ai.counts(&game, 0)),
        -10_000.0,
        "the cap must veto a fresh Spaceport once foundations fill it"
    );
}

#[test]
fn science_target_parallelizes_lasers_across_cities_without_local_spaceport_spam() {
    let mut game = Game::new_full(1, 34, 20, 71_002, 320, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let mut cities = game.player_city_ids(0);
    while cities.len() < 3 {
        let center = game
            .map
            .tiles
            .iter()
            .find(|(position, tile)| {
                tile.owner_city.is_none()
                    && game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && cities
                        .iter()
                        .all(|city| game.wdist(**position, game.cities[city].pos) >= 7)
            })
            .map(|(position, _)| *position)
            .unwrap();
        game.found_city_for(0, center, None);
        cities = game.player_city_ids(0);
    }
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    game.players[0].civics = game.rules.civics.keys().cloned().collect();
    game.players[0].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
        "launch_mars_colony".to_string(),
        "exoplanet_expedition".to_string(),
    ]);
    for city in &cities {
        game.cities.get_mut(city).unwrap().pop = 12;
        for position in game.cities[city].owned_tiles.clone() {
            if position == game.cities[city].pos {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
        }
    }
    for city in cities.iter().take(2) {
        let position = game.cities[city]
            .owned_tiles
            .iter()
            .copied()
            .find(|position| *position != game.cities[city].pos)
            .unwrap();
        game.map.tiles.get_mut(&position).unwrap().district = Some(crate::name!("spaceport"));
        game.cities
            .get_mut(city)
            .unwrap()
            .districts
            .insert(crate::name!("spaceport"), position);
    }
    game.cities.get_mut(&cities[0]).unwrap().queue = vec![Item::Project {
        project: crate::name!("lagrange_laser_station"),
    }];

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut game, 0);
    assert_eq!(
        cities
            .iter()
            .filter(|city| matches!(
                game.cities[city].queue.first(),
                Some(Item::Project { project }) if project == "lagrange_laser_station"
            ))
            .count(),
        2
    );

    ai.science_production(&mut game, 0);
    assert!(matches!(
        game.cities[&cities[2]].queue.first(),
        Some(Item::District { district, .. }) if district == "spaceport"
    ));

    let duplicate = Item::District {
        district: crate::name!("spaceport"),
        pos: game.district_sites(cities[0], crate::name!("spaceport"))[0],
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    assert!(
        ai.production_value(&game, 0, cities[0], &duplicate, &plan, &ai.counts(&game, 0))
            <= -10_000.0
    );
}

#[test]
fn science_spaceport_cap_reclaims_slower_queues_and_vetoes_a_fourth_site() {
    let mut game = Game::new_full(1, 40, 24, 71_003, 320, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let mut cities = game.player_city_ids(0);
    while cities.len() < 4 {
        found_test_city(&mut game, 0);
        cities = game.player_city_ids(0);
    }
    game.max_turns = 0;
    game.players[0].techs.insert(crate::name!("rocketry"));
    game.players[0]
        .science_projects
        .insert("launch_mars_colony".to_string());
    for (rank, city) in cities.iter().copied().enumerate() {
        let center = game.cities[&city].pos;
        let extra_owned = game
            .map
            .around(center)
            .into_iter()
            .find(|position| {
                game.map.get(*position).is_some_and(|tile| {
                    (tile.owner_city.is_none() || tile.owner_city == Some(city))
                        && game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                        && tile.district.is_none()
                        && tile.wonder.is_none()
                })
            })
            .expect("each fixture city has a free district tile");
        {
            let tile = game.map.tiles.get_mut(&extra_owned).unwrap();
            tile.owner_city = Some(city);
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
        }
        if !game.cities[&city].owned_tiles.contains(&extra_owned) {
            game.cities
                .get_mut(&city)
                .unwrap()
                .owned_tiles
                .push(extra_owned);
        }
        game.cities.get_mut(&city).unwrap().pop = 10;
        std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            city,
            crate::rules::Yields {
                production: rank as f64 * 100.0,
                ..crate::rules::Yields::default()
            },
        );
    }

    let mut queued = BTreeMap::new();
    for city in cities.iter().copied() {
        let items = game.producible_items(0, city);
        let pad = items
            .iter()
            .find(|item| matches!(item, Item::District { district, .. } if district == "spaceport"))
            .cloned()
            .unwrap_or_else(|| panic!("city {city} cannot start a Spaceport; legal: {items:?}"));
        game.apply(
            0,
            &Action::Produce {
                city,
                item: pad.clone(),
            },
        )
        .expect("queue fixture Spaceport");
        queued.insert(city, pad);
    }

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: cities.len(),
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.science_spaceport_retained_cities(&game, 0),
        cities.iter().copied().skip(1).collect(),
        "the pre-rebalance selection must retain the three strongest producers"
    );
    ai.rebalance_science_spaceport_queues(&mut game, 0, &plan);

    let retained: BTreeSet<u32> = cities
        .iter()
        .copied()
        .filter(|city| {
            matches!(
                game.cities[city].queue.first(),
                Some(Item::District { district, .. }) if district == "spaceport"
            )
        })
        .collect();
    assert_eq!(
        retained.len(),
        3,
        "only three launch sites stay in progress; queues: {:?}; low legal: {:?}",
        cities
            .iter()
            .map(|city| (*city, game.cities[city].queue.clone()))
            .collect::<Vec<_>>(),
        game.producible_items(0, cities[0])
    );
    assert_eq!(
        retained,
        cities.iter().copied().skip(1).collect(),
        "the cap retains the three highest-production cities"
    );
    let slowest = cities[0];
    assert!(
        ai.production_value(
            &game,
            0,
            slowest,
            &queued[&slowest],
            &plan,
            &ai.counts(&game, 0),
        ) <= -10_000.0,
        "the generic scorer must not restart the fourth Spaceport"
    );
}

#[test]
fn district_search_values_unique_families_and_real_housing_need() {
    let mut game = Game::new_full(1, 20, 14, 71_001, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
    }

    for (unique, family) in [
        ("seowon", "campus"),
        ("lavra", "holy_site"),
        ("hansa", "industrial_zone"),
        ("bath", "aqueduct"),
        ("mbanza", "neighborhood"),
    ] {
        assert_eq!(game.district_family(Name::new(unique)), Name::new(family));
    }

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let counts = ai.counts(&game, 0);
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let seowon = Item::District {
        district: crate::name!("seowon"),
        pos: site,
    };
    let science_value = ai.production_value(&game, 0, city, &seowon, &plan, &counts);
    plan.strategy = GrandStrategy::Expansion;
    let expansion_value = ai.production_value(&game, 0, city, &seowon, &plan, &counts);
    assert!(
        science_value > expansion_value,
        "a Seowon must inherit the Campus science strategy bonus"
    );

    // The rules engine, not a second AI-only district cap, decides
    // eligibility. A high-population city with an undeveloped specialty
    // core should still recognize the urgent housing value of a
    // Neighborhood.
    for district in ["campus", "holy_site", "commercial_hub"] {
        game.cities
            .get_mut(&city)
            .unwrap()
            .districts
            .insert(Name::new(district), site);
    }
    game.cities.get_mut(&city).unwrap().pop = 12;
    let crowded = Item::District {
        district: crate::name!("neighborhood"),
        pos: site,
    };
    let crowded_value = ai.production_value(&game, 0, city, &crowded, &plan, &counts);
    game.cities.get_mut(&city).unwrap().pop = 2;
    let roomy_value = ai.production_value(&game, 0, city, &crowded, &plan, &counts);
    assert!(crowded_value > -1_000.0);
    assert!(
        crowded_value > roomy_value,
        "appeal housing must be worth more when growth is constrained"
    );
}

/// Once the Campus chain has no currently buildable rung, a late explicit
/// Science target must not fall through to a generic Culture, Gold, or Faith
/// district. In the first half those ordinary districts remain legal because
/// the empire is still expanding and defending before it specializes.
#[test]
fn a_targeted_science_specializes_after_allowing_early_harbors() {
    let mut game = Game::new_full(1, 24, 16, 5_417, 250, 1, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    let site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .expect("owned district site");
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = ai.counts(&game, 0);

    game.turn = game.max_turns / 2 - 1;
    for district in ["theater_square", "commercial_hub", "preserve"] {
        let item = Item::District {
            district: Name::new(district),
            pos: site,
        };
        assert!(
            ai.production_value(&game, 0, city, &item, &plan, &counts) > -9_000.0,
            "the first half must leave {district} available for development"
        );
    }
    let holy_site = Item::District {
        district: Name::new("holy_site"),
        pos: site,
    };
    assert!(
        ai.production_value(&game, 0, city, &holy_site, &plan, &counts) < -9_000.0,
        "Holy Sites remain outside the Science lane"
    );

    // Multiple Harbors are legal in the early expansion phase. The first gets
    // the support nudge, while a second one remains subject to ordinary value
    // rather than a global one-Harbor veto.
    let harbor = Item::District {
        district: Name::new("harbor"),
        pos: site,
    };
    let harbor_value = ai.production_value(&game, 0, city, &harbor, &plan, &counts);
    assert!(
        harbor_value > 0.0,
        "Science should value its first Harbor as support infrastructure"
    );
    game.cities.get_mut(&city).unwrap().queue.push(harbor);
    let second_harbor = Item::District {
        district: Name::new("harbor"),
        pos: site,
    };
    assert!(
        ai.production_value(&game, 0, city, &second_harbor, &plan, &counts) > -9_000.0,
        "early Science may build a useful second Harbor"
    );

    game.turn = game.max_turns / 2;
    for district in ["theater_square", "commercial_hub", "preserve"] {
        let item = Item::District {
            district: Name::new(district),
            pos: site,
        };
        assert!(
            ai.production_value(&game, 0, city, &item, &plan, &counts) < -9_000.0,
            "late Science must refuse {district}"
        );
    }
    assert!(
        ai.production_value(&game, 0, city, &holy_site, &plan, &counts) < -9_000.0,
        "Holy Sites remain refused after specialization"
    );
    assert!(
        ai.production_value(&game, 0, city, &second_harbor, &plan, &counts) < -9_000.0,
        "late Science must stop Harbor collection"
    );
}

#[test]
fn the_settling_gates_and_the_cascade_disagree_about_the_city_target() {
    // The defect this repairs is an internal disagreement, so the test states
    // both sides of it. `delegated_cities` widens the cascade's target to
    // max(city_target, desired_cities); the settling gates in advanced.rs read
    // the bare plan number. On the shipped genome that is 4 against 3 for the
    // whole opening.
    let shipped = AdvancedAi::new();
    assert!(
        shipped.plan_city_target,
        "the redirect this repairs is live in production"
    );
    let gene = shipped.base.w.city_target as usize;
    assert!(
        gene >= 4,
        "shipped genome settles toward at least four cities"
    );

    let opening = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        // What `assess` yields before the era cadence widens it.
        desired_cities: 3,
        assessed_turn: 10,
        rush: false,
    };
    assert_eq!(
        shipped.settlement_target(&opening),
        3,
        "today both settling gates stop one city short of the cascade"
    );

    let mut repaired = AdvancedAi::new();
    repaired.enable_settlement_gap_target();
    assert_eq!(
        repaired.settlement_target(&opening),
        gene,
        "the repair honours the target the cascade is already settling toward"
    );

    // It must WIDEN only. Once the plan has grown past the gene, the plan
    // wins — otherwise this would narrow late expansion, which is the failure
    // mode `city_target_floor` was removed for.
    let late = StrategicPlan {
        desired_cities: 9,
        assessed_turn: 140,
        ..opening
    };
    assert_eq!(repaired.settlement_target(&late), 9);
    assert_eq!(shipped.settlement_target(&late), 9);
}

#[test]
fn a_spawned_builder_carries_the_charges_production_priced() {
    // `Game::builder_charges` is the number the survey prices; spawning
    // must hand out exactly the same count or the valuation is priced
    // against a unit that does not exist.
    let mut game = Game::new_full(1, 20, 14, 71_006, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let uid = game.spawn_unit("builder", 0, pos);
    assert_eq!(game.units[&uid].charges, game.builder_charges(0));
    assert!(game.builder_charges(0) >= 1);
}

/// `civvis-20260821T204930Z` lost a Builder stacked with its Warrior on t18:
/// the Barbarian killed the Warrior, then captured the Builder in the same
/// hostile phase.  The next Builder stepped out on t22 and was captured before
/// it completed a job.  A guard is useful, but it is not a reason to send a
/// civilian into a tile a visible raider can enter next turn.
#[test]
fn builder_barbarian_safety_rejects_and_escapes_a_barbarian_capture_envelope() {
    let setup = || {
        let (mut game, city, home) = empire_with_a_capital(71_013);
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            if game.units[&uid].owner != 0 {
                game.remove_unit(uid);
            }
        }
        game.barb_camps.clear();
        game.barb_naval_camps.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = Some(crate::name!("farm"));
            tile.pillaged = false;
        }
        game.players[0].techs.extend([
            crate::name!("mining"),
            crate::name!("bronze_working"),
            crate::name!("irrigation"),
        ]);
        let target = game
            .nbrs(home)
            .into_iter()
            .find(|position| {
                game.cities[&city].owned_tiles.contains(position)
                    && game.rules.is_passable(&game.map.tiles[position])
                    && !game.rules.is_water(&game.map.tiles[position])
            })
            .expect("the capital owns a passable neighbouring tile");
        game.map.tiles.get_mut(&target).unwrap().improvement = None;
        game.players[0]
            .explored
            .extend(game.map.tiles.keys().copied());
        // `empire_with_a_capital` is deliberately a compact two-major board.
        // Recast the cleared opponent as the Barbarian seat, just as the
        // capture-risk fixtures above do, so the raider follows the real
        // barbarian branch rather than a generic rival branch.
        let barb = 1;
        game.players[barb].is_barbarian = true;
        game.barb_pid = Some(barb);
        let raider_at = game
            .wdisk(target, 1)
            .into_iter()
            .find(|position| {
                game.wdist(*position, target) == 1
                    && game.wdist(*position, home) > 1
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.rules.is_passable(&game.map.tiles[position])
                    && !game.rules.is_water(&game.map.tiles[position])
            })
            .expect("an open raider tile one step from the Builder job");
        let raider = game.spawn_test_unit("warrior", barb, raider_at);
        assert!(
            game.valid_improvements(0, target)
                .iter()
                .any(|improvement| improvement == "farm"),
            "the exposed tile must be a real Builder job"
        );
        (game, home, target, raider)
    };

    // The untreated controller pursues the only job, even though the target
    // is inside a Barbarian Warrior's immediate capture reach.
    let (mut stock_game, home, target, raider) = setup();
    let builder = stock_game.spawn_test_unit("builder", 0, home);
    let mut stock = AdvancedAi::new();
    stock.base.legacy_movement = true; // Historical untreated capture control.
    assert!(stock.advanced_builder_step(&mut stock_game, 0, builder, GrandStrategy::Expansion));
    assert_eq!(stock.builder_targets.get(&builder), Some(&target));
    assert_ne!(
        stock_game.units[&builder].pos, home,
        "the untreated Builder starts toward the exposed job"
    );
    stock_game.current = 1;
    assert!(stock_game.can_move(raider, target));
    stock_game
        .apply(
            1,
            &Action::Move {
                unit: raider,
                to: target,
            },
        )
        .expect("the Barbarian can take the exposed Builder in its hostile phase");
    assert_eq!(
        stock_game.units[&builder].owner, 1,
        "the untreated route turns the live-shaped threat into a captured Builder"
    );

    // With the gene, the same job remains assigned but its unsafe first step
    // is refused.  Keeping the assignment lets the Builder resume immediately
    // when the raider moves or a responder clears it, instead of permanently
    // replacing a productive job with a worse distant one. This is deliberately
    // the raw civilian risk: a friendly unit beside the target would not make a
    // Builder safe if that unit can die first.
    let (mut cautious_game, home, target, raider) = setup();
    let builder = cautious_game.spawn_test_unit("builder", 0, home);
    let mut cautious = AdvancedAi::new();
    cautious.enable_builder_barbarian_safety();
    let visible = cautious.battlefront_visibility(&cautious_game, 0);
    assert!(
        cautious.builder_barbarian_capture_risk(&cautious_game, 0, builder, target, &visible)
            > BUILDER_BARBARIAN_CAPTURE_RISK_LIMIT,
        "the fixture must put the only job inside direct capture reach"
    );
    assert!(
        !cautious.advanced_builder_step(&mut cautious_game, 0, builder, GrandStrategy::Expansion),
        "the safety gene refuses an exposed target instead of donating the Builder"
    );
    assert_eq!(cautious_game.units[&builder].pos, home);
    assert!(
        cautious.builder_targets.get(&builder) == Some(&target),
        "the safe hold must retain the productive job for a later clear turn"
    );
    cautious_game.current = 1;
    assert!(cautious_game.can_move(raider, target));
    cautious_game
        .apply(
            1,
            &Action::Move {
                unit: raider,
                to: target,
            },
        )
        .expect("the same Barbarian can enter the exposed job after the safe hold");
    assert_eq!(
        cautious_game.units[&builder].owner, 0,
        "the gene's positive outcome is one preserved Builder rather than one capture"
    );
    assert_eq!(
        cautious_game.units[&builder].charges, 3,
        "the preserved Builder keeps all of its improvement capacity"
    );

    // An ordinary major-war threat is not this gene's premise. The first
    // broader cut suppressed Builder work around every hostile army and its
    // matched screen trended negative; the live failure was a Barbarian
    // capture. Recasting the same raider as a major must leave the Builder's
    // productive route alone.
    let (mut major_game, home, target, _raider) = setup();
    major_game.players[1].is_barbarian = false;
    major_game.barb_pid = None;
    let builder = major_game.spawn_test_unit("builder", 0, home);
    let mut untreated_major_game = major_game.clone();
    let mut untreated_major = AdvancedAi::new();
    assert!(untreated_major.advanced_builder_step(
        &mut untreated_major_game,
        0,
        builder,
        GrandStrategy::Expansion
    ));
    let mut barbarian_only = AdvancedAi::new();
    barbarian_only.enable_builder_barbarian_safety();
    let visible = barbarian_only.battlefront_visibility(&major_game, 0);
    assert_eq!(
        barbarian_only.builder_barbarian_capture_risk(&major_game, 0, builder, target, &visible),
        0.0,
        "a major-war unit must not trigger the Barbarian-only safety gene"
    );
    assert!(barbarian_only.advanced_builder_step(
        &mut major_game,
        0,
        builder,
        GrandStrategy::Expansion
    ));
    assert_eq!(
        major_game.units[&builder].pos,
        untreated_major_game.units[&builder].pos
    );
    assert_eq!(
        major_game.units[&builder].moves_left,
        untreated_major_game.units[&builder].moves_left
    );
    assert_eq!(
        barbarian_only.builder_targets.get(&builder),
        untreated_major.builder_targets.get(&builder)
    );
    assert_eq!(barbarian_only.builder_avoid, untreated_major.builder_avoid);

    // A military unit already standing on a *future* Builder tile does not
    // erase a direct Barbarian capture threat: it can walk away before the
    // Builder reaches it. The live t18 guard died first and the Builder was
    // taken in that same hostile phase, so the gene does not grant an unbound
    // nearby-escort credit.
    let (mut guarded_game, home, target, _raider) = setup();
    let builder = guarded_game.spawn_test_unit("builder", 0, home);
    guarded_game.spawn_test_unit("warrior", 0, target);
    let mut guarded = AdvancedAi::new();
    guarded.enable_builder_barbarian_safety();
    let visible = guarded.battlefront_visibility(&guarded_game, 0);
    assert!(
        guarded.builder_barbarian_capture_risk(&guarded_game, 0, builder, target, &visible)
            > BUILDER_BARBARIAN_CAPTURE_RISK_LIMIT,
        "a merely adjacent guard is not a reason to donate a Builder to the raider"
    );

    // An already exposed Builder retreats to the city before it improves the
    // tile.  The stock path would spend its charge on the same doomed tile.
    let (mut retreat_game, home, target, _raider) = setup();
    let builder = retreat_game.spawn_test_unit("builder", 0, target);
    let mut retreating = AdvancedAi::new();
    retreating.enable_builder_barbarian_safety();
    assert!(retreating.advanced_builder_step(
        &mut retreat_game,
        0,
        builder,
        GrandStrategy::Expansion
    ));
    assert_eq!(retreat_game.units[&builder].pos, home);
    assert_eq!(
        retreat_game.units[&builder].charges, 3,
        "the retreat takes precedence over spending a charge in capture reach"
    );

    let (mut unsafe_game, _home, target, _raider) = setup();
    let builder = unsafe_game.spawn_test_unit("builder", 0, target);
    let mut unsafe_ai = AdvancedAi::new();
    assert!(unsafe_ai.advanced_builder_step(
        &mut unsafe_game,
        0,
        builder,
        GrandStrategy::Expansion
    ));
    assert_eq!(unsafe_game.units[&builder].charges, 2);

    assert!(GENES.iter().any(|gene| gene.opt_in()
        && gene.field == "builder_barbarian_safety"
        && gene.tag == "builder-barbarian-safety"));
    cautious.disable_builder_barbarian_safety();
    assert!(!cautious.builder_barbarian_safety);
}

#[test]
fn the_civs_own_unique_unit_earns_its_window() {
    let mut game = Game::new_full(1, 20, 14, 71_012, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.players[0].civ = "Sumeria".to_string();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let war_cart = Item::Unit {
        unit: crate::name!("war_cart"),
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let frozen = AdvancedAi::new();
    let counts = frozen.counts(&game, 0);
    let base = frozen.production_value(&game, 0, city, &war_cart, &plan, &counts);

    let mut credited = AdvancedAi::new();
    credited.enable_unit_cost_efficiency();
    let windowed = credited.production_value(&game, 0, city, &war_cart, &plan, &counts);
    assert!(
        windowed > base,
        "Sumeria's own War Cart must earn the unique window ({windowed:.1} vs {base:.1})"
    );

    // A rival civilization gets no credit for someone else's unique.
    game.players[0].civ = "Rome".to_string();
    let foreign = credited.production_value(&game, 0, city, &war_cart, &plan, &counts);
    assert!(
        foreign < windowed,
        "the window is the owner's alone ({foreign:.1} vs {windowed:.1})"
    );
}

#[test]
fn envoy_priority_reaches_adaptive_production_and_obeys_safety_gates() {
    let seed = crate::rng::fixture_seed("ENVOYPRIORITY", 71_009);
    let mut game = Game::new_full(2, 20, 14, seed, 500, 1, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.players[0].government = Some("chiefdom".to_string());
    game.players[0].techs.insert(crate::name!("mathematics"));
    game.turn = 30;
    let minor = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian && !player.is_free_city)
        .map(|player| player.id)
        .expect("fixture needs a city-state");
    let rival = game
        .players
        .iter()
        .find(|player| {
            player.id != 0
                && player.alive
                && !player.is_minor
                && !player.is_barbarian
                && !player.is_free_city
        })
        .map(|player| player.id)
        .expect("fixture needs another major");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    // The cleaned production default retains the direct priority route;
    // infrastructure valuation is a separate, evaluator-only arm. This
    // test pins the priority safety gates rather than that valuation.
    let treatment = AdvancedAi::new();

    let mut unmet = game.clone();
    assert!(!treatment.prioritize_envoy_infrastructure(&mut unmet, 0, &plan));
    assert!(unmet.cities[&city].queue.is_empty());

    let mut recovery = game.clone();
    recovery.record_contact(0, minor);
    let mut recovery_plan = plan.clone();
    recovery_plan.strategy = GrandStrategy::Recovery;
    assert!(!treatment.prioritize_envoy_infrastructure(&mut recovery, 0, &recovery_plan));
    assert!(recovery.cities[&city].queue.is_empty());

    let mut threatened = game.clone();
    threatened.record_contact(0, minor);
    let mut threatened_plan = plan.clone();
    threatened_plan.threatened_city = Some(city);
    assert!(!treatment.prioritize_envoy_infrastructure(&mut threatened, 0, &threatened_plan));

    let mut rushing = game.clone();
    rushing.record_contact(0, minor);
    let mut rush_plan = plan.clone();
    rush_plan.rush = true;
    assert!(!treatment.prioritize_envoy_infrastructure(&mut rushing, 0, &rush_plan));

    let mut major_war = game.clone();
    major_war.record_contact(0, minor);
    major_war.record_contact(0, rival);
    major_war
        .apply(0, &Action::DeclareWar { player: rival })
        .unwrap();
    assert!(!treatment.prioritize_envoy_infrastructure(&mut major_war, 0, &plan));

    let mut occupied = game.clone();
    occupied.record_contact(0, minor);
    let occupied_item = occupied
            .producible_items(0, city)
            .into_iter()
            .find(|item| {
                !matches!(item, Item::District { district, .. } if district == "diplomatic_quarter")
            })
            .expect("fixture needs an ordinary legal build");
    occupied
        .apply(
            0,
            &Action::Produce {
                city,
                item: occupied_item.clone(),
            },
        )
        .unwrap();
    assert!(!treatment.prioritize_envoy_infrastructure(&mut occupied, 0, &plan));
    assert_eq!(occupied.cities[&city].queue.first(), Some(&occupied_item));

    let mut quarter = game.clone();
    quarter.record_contact(0, minor);
    assert!(treatment.prioritize_envoy_infrastructure(&mut quarter, 0, &plan));
    assert!(matches!(
        quarter.cities[&city].queue.first(),
        Some(Item::District { district, .. }) if district == "diplomatic_quarter"
    ));

    // A named Science lane must establish its first Campus/Library chain
    // before the ancillary Envoy reservation can consume an empty queue. The
    // ordinary adaptive controller above remains unchanged: this gate belongs
    // only to an explicit Science target.
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    let mut science_before_foundation = game.clone();
    science_before_foundation.record_contact(0, minor);
    assert!(!science.prioritize_envoy_infrastructure(&mut science_before_foundation, 0, &plan));
    assert!(science_before_foundation.cities[&city].queue.is_empty());

    let mut science_bare_campus = game.clone();
    science_bare_campus.record_contact(0, minor);
    science_bare_campus.cities.get_mut(&city).unwrap().pop = 4;
    install_ai_test_district(&mut science_bare_campus, city, "campus");
    assert!(!science.prioritize_envoy_infrastructure(&mut science_bare_campus, 0, &plan));
    assert!(science_bare_campus.cities[&city].queue.is_empty());

    let mut science_after_foundation = game.clone();
    science_after_foundation.record_contact(0, minor);
    // The fixture's freshly founded city is still at the one-specialty
    // district cap. Give it a second slot so the post-foundation assertion
    // can exercise the envoy choice rather than a population refusal.
    science_after_foundation.cities.get_mut(&city).unwrap().pop = 4;
    install_ai_test_district(&mut science_after_foundation, city, "campus");
    science_after_foundation
        .cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    assert!(science.prioritize_envoy_infrastructure(&mut science_after_foundation, 0, &plan));
    assert!(matches!(
        science_after_foundation.cities[&city].queue.first(),
        Some(Item::District { district, .. }) if district == "diplomatic_quarter"
    ));

    // Pin the routing boundary as well as the helper. Once the opening
    // book is complete, an ordinary adaptive turn must reach this prepass
    // before `BasicAi::cities` fills the empty queue.
    let mut adaptive_turn = game.clone();
    adaptive_turn.record_contact(0, minor);
    let mut integrated = treatment.clone();
    integrated.base.book_pos = 4;
    integrated.plan = Some(plan.clone());
    integrated.last_city_count = 1;
    integrated.take_turn(&mut adaptive_turn, 0);
    assert!(matches!(
        adaptive_turn.cities[&city].queue.first(),
        Some(Item::District { district, .. }) if district == "diplomatic_quarter"
    ));

    let mut consulate = game.clone();
    consulate.record_contact(0, minor);
    install_ai_test_district(&mut consulate, city, "diplomatic_quarter");
    assert!(treatment.prioritize_envoy_infrastructure(&mut consulate, 0, &plan));
    assert!(matches!(
        consulate.cities[&city].queue.first(),
        Some(Item::Building { building }) if building == "consulate"
    ));

    let mut chancery = game.clone();
    chancery.record_contact(0, minor);
    install_ai_test_district(&mut chancery, city, "diplomatic_quarter");
    chancery
        .cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("consulate"));
    chancery.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    assert!(treatment.prioritize_envoy_infrastructure(&mut chancery, 0, &plan));
    assert!(matches!(
        chancery.cities[&city].queue.first(),
        Some(Item::Building { building }) if building == "chancery"
    ));

    let mut expired = game.clone();
    expired.record_contact(0, minor);
    expired.turn = expired.max_turns;
    assert!(!treatment.prioritize_envoy_infrastructure(&mut expired, 0, &plan));
    assert!(expired.cities[&city].queue.is_empty());
}

#[test]
fn military_production_keeps_land_sea_and_air_force_gaps_separate() {
    let mut game = Game::new_full(1, 20, 14, 71_003, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for unit in game.player_unit_ids(0) {
        if game.rules.units[game.units[&unit].kind].class == "military" {
            game.remove_unit(unit);
        }
    }
    let water = game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| game.rules.is_water(tile))
        .map(|(position, _)| *position)
        .unwrap();
    game.spawn_test_unit("galley", 0, water);
    let city = game.player_city_ids(0)[0];
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let counts = ai.counts(&game, 0);
    assert_eq!(counts.naval, 1);
    assert_eq!(counts.military - counts.naval - counts.aircraft, 0);

    let defender = Item::Unit {
        unit: crate::name!("warrior"),
    };
    assert!(
        ai.production_value(&game, 0, city, &defender, &plan, &counts) > 0.0,
        "a Galley cannot satisfy the empire's missing land-defense quota"
    );
}

#[test]
fn severe_amenity_crisis_reclaims_one_research_grant_for_the_repair_chain() {
    // Live run `civvis-20260815T051714Z` kept every city on Campus Research
    // Grants while five host cities sat in the -3 through -5 bands. The
    // regular amenity lane is sound; the failure is that it never receives
    // an empty queue from the explicit Science producer.
    let (mut game, city, home) = empire_with_a_capital(71_110);
    game.at_war.clear();
    let other = found_nearby_test_city(&mut game, 0, home);
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));
    game.players[0].techs.insert(crate::name!("writing"));
    for cid in [city, other] {
        let deficit_pop = (6..30)
            .find(|pop| {
                game.cities.get_mut(&cid).unwrap().pop = *pop;
                game.city_amenity_surplus(&game.cities[&cid]) <= -3
            })
            .expect("fixture reaches the severe Amenity band");
        game.cities.get_mut(&cid).unwrap().pop = deficit_pop;
        install_ai_test_district(&mut game, cid, "campus");
        let grant = Item::Project {
            project: crate::name!("campus_research_grants"),
        };
        assert!(game.can_produce(0, cid, &grant));
        game.apply(
            0,
            &Action::Produce {
                city: cid,
                item: grant,
            },
        )
        .expect("queue Campus Research Grants");
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };

    // Ordinary and frozen controllers leave the historic project loop
    // alone; this is a separately ablatable live repair.
    let ordinary = AdvancedAi::new();
    assert!(!ordinary.amenity_project_preemption);
    ordinary.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert!(
        [city, other].into_iter().all(|cid| matches!(
            game.cities[&cid].queue.first(),
            Some(Item::Project { project }) if *project == crate::name!("campus_research_grants")
        )),
        "the live-only gate leaves normal project ordering unchanged"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(live.amenity_project_preemption);
    live.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    let repair_city = [city, other]
            .into_iter()
            .find(|cid| matches!(
                game.cities[cid].queue.first(),
                Some(Item::District { district, .. }) if game.rules.districts[district].amenity > 0.0
            ))
            .expect("one severe city pauses its grant for an amenity district");
    let project_city = if repair_city == city { other } else { city };
    assert!(matches!(
        game.cities[&project_city].queue.first(),
        Some(Item::Project { project }) if *project == crate::name!("campus_research_grants")
    ));

    // One in-flight repair reserves the whole intervention. The next city
    // keeps its research grant instead of turning the emergency into a
    // blanket district order.
    live.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert!(matches!(
        game.cities[&project_city].queue.first(),
        Some(Item::Project { project }) if *project == crate::name!("campus_research_grants")
    ));

    // Once the district exists, the next reservation continues its direct
    // amenity building before starting a second district elsewhere.
    game.cities.get_mut(&repair_city).unwrap().queue.clear();
    install_ai_test_district(&mut game, repair_city, "entertainment_complex");
    let legal_repair_items = game.producible_items(0, repair_city);
    live.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, false);
    assert!(matches!(
            game.cities[&repair_city].queue.first(),
            Some(Item::Building { building }) if game.rules.buildings[building].amenity > 0.0
        ),
            "the next repair stage must be a direct Amenity building; legal: {legal_repair_items:?}, queued: {:?}",
            game.cities[&repair_city].queue.first()
        );
    live.disable_amenity_project_preemption();
    assert!(!live.amenity_project_preemption);
}

#[test]
fn widespread_amenity_repair_survives_strategic_queue_review() {
    // The live Culture seat reserved an Entertainment Complex for a broad
    // deficit, then the same turn's strategic review replaced it with a
    // Builder. Keep the repair that the pre-production handoff owns.
    let (mut game, capital, home) = empire_with_a_capital(71_117);
    clear_barbarian_fixture(&mut game);
    game.at_war.clear();
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));

    let mut cities = vec![capital];
    for _ in 0..3 {
        cities.push(found_nearby_test_city(&mut game, 0, home));
    }
    for &cid in &cities {
        game.cities.get_mut(&cid).unwrap().pop = 6;
        install_ai_test_district(&mut game, cid, "campus");
        let modeled = game.city_amenity_surplus(&game.cities[&cid]);
        std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
            .insert(cid, -1 - modeled);
        assert_eq!(game.city_amenity_surplus(&game.cities[&cid]), -1);
    }

    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    live.victory_target = Some(VictoryTarget::Culture);
    assert!(live.amenity_project_preemption);
    live.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    let repair_city = cities
        .iter()
        .copied()
        .find(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::District { district, .. })
                    if game.district_family(*district) == "entertainment_complex"
            )
        })
        .expect("the widespread crisis reserves one Entertainment Complex");
    let reserved = game.cities[&repair_city]
        .queue
        .first()
        .cloned()
        .expect("the repair queue is present before review");

    live.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(
        game.cities[&repair_city].queue.first(),
        Some(&reserved),
        "ordinary strategic production must not replace the amenity repair"
    );
}

/// The Entertainment Complex carries no amenity of its own; the Arena it
/// hosts does. Priced by the district spec alone it scored like an empty
/// plot: no Entertainment Complex in four of the last five live runs and
/// 57–83% of city-turns Displeased. See `amenity_district_path`.
#[test]
fn an_amenity_district_is_worth_the_arena_it_hosts() {
    let (mut game, capital, _home) = empire_with_a_capital(71_113);
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));
    // A Displeased city, host-calibrated the way the live mirror does it.
    let modeled = game.city_amenity_surplus(&game.cities[&capital]);
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
        .insert(capital, -1 - modeled);
    let site = game
        .district_sites(capital, crate::name!("entertainment_complex"))
        .into_iter()
        .next()
        .expect("the capital has a plot for an Entertainment Complex");
    let complex = Item::District {
        district: crate::name!("entertainment_complex"),
        pos: site,
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = EmpireCounts::default();

    assert_eq!(
        AdvancedAi::hosted_amenity_path(&game, 0, &crate::name!("entertainment_complex")),
        game.rules.buildings["arena"].amenity * HOSTED_AMENITY_DISCOUNT,
        "the Arena is the first-tier amenity building the district hosts"
    );
    assert_eq!(
        AdvancedAi::hosted_amenity_path(&game, 0, &crate::name!("campus")),
        0.0,
        "a Campus hosts no amenity building"
    );
    game.players[0]
        .civics
        .remove(&crate::name!("games_recreation"));
    assert_eq!(
        AdvancedAi::hosted_amenity_path(&game, 0, &crate::name!("entertainment_complex")),
        0.0,
        "and a building the player cannot yet build is not counted"
    );
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));

    let ordinary = AdvancedAi::new();
    assert!(!ordinary.amenity_district_path);
    let frozen = AdvancedAi::legacy();
    assert!(!frozen.amenity_district_path);
    let stock = ordinary.production_value(&game, 0, capital, &complex, &plan, &counts);
    assert_eq!(
        frozen.production_value(&game, 0, capital, &complex, &plan, &counts),
        stock,
        "the frozen anchor prices the district exactly as the ordinary controller"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(live.amenity_district_path);
    let priced = live.production_value(&game, 0, capital, &complex, &plan, &counts);
    let lift_displeased = priced - stock;
    assert!(
        lift_displeased > 0.0,
        "the live seat adds the hosted Arena at the district's amenity weight: \
             {priced} against {stock}"
    );
    // The lift is the hosted amenity at the district arm's own weight,
    // `55 + 35 × need`, behind the same build-time normaliser as the rest
    // of the value: a city short by two (still Displeased, so the same
    // production and the same normaliser) lifts by exactly 125/90 of one
    // short by one. A Content city produces more, so its normaliser
    // differs; there the lift is only bounded — present, and smaller.
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
        .insert(capital, -2 - modeled);
    let stock_two = ordinary.production_value(&game, 0, capital, &complex, &plan, &counts);
    let priced_two = live.production_value(&game, 0, capital, &complex, &plan, &counts);
    assert!(
        ((priced_two - stock_two) / lift_displeased - 125.0 / 90.0).abs() < 1e-6,
        "short by two: lift {} against {lift_displeased}, expected ratio 125/90",
        priced_two - stock_two
    );
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments).insert(capital, -modeled);
    let stock_content = ordinary.production_value(&game, 0, capital, &complex, &plan, &counts);
    let priced_content = live.production_value(&game, 0, capital, &complex, &plan, &counts);
    let lift_content = priced_content - stock_content;
    assert!(
        lift_content > 0.0 && lift_content < lift_displeased,
        "a Content city still values the hosted Arena, less: {lift_content} against \
             {lift_displeased}"
    );
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
        .insert(capital, -1 - modeled);

    live.disable_amenity_district_path();
    assert_eq!(
        live.production_value(&game, 0, capital, &complex, &plan, &counts),
        stock,
        "the control arm prices it like stock again"
    );
}

/// ★★★★ `research_debt` pays a Campus building 240 for the Campus standing
/// over it, and `BUILDINGS_BEFORE_PROJECTS` makes a Great Person race wait
/// behind a Library — and neither knows the Theater Square exists. Over 25
/// live games and 204 cities: Library 72% against Amphitheater 21%,
/// University 53% against Museum 7%, Research Lab 23% against Broadcast
/// Center 1%; a 250-turn A/B replay of civvis-20260816T233226Z ordered an
/// Amphitheater zero times in either arm. See `culture_building_debt`.
#[test]
fn a_theater_square_owes_its_buildings_the_way_a_campus_does() {
    let (mut game, capital, _home) = empire_with_a_capital(71_113);
    game.players[0].civics.insert(crate::name!("drama_poetry"));
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].techs.insert(crate::name!("currency"));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = EmpireCounts::default();
    let amphitheater = Item::Building {
        building: crate::name!("amphitheater"),
    };

    // ⚠ `_universe()`, not `enable_live_bridge()`: the tag became a screenable
    // native repair on 2026-08-21 (PR #2245), so the ledger now withholds it
    // from every bundle until a screen prices it. The mechanism is what this
    // test pins, so it seats the gene explicitly — the same repair the eleven
    // genes the first ledger withheld took.
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(
        live.culture_building_debt,
        "the universe carries the treatment"
    );
    live.refresh_research_weight(&game);
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge_universe();
    withheld.disable_culture_building_debt();
    withheld.refresh_research_weight(&game);

    // No Theater Square: nothing is owed, and the two arms agree.
    assert_eq!(
        live.production_value(&game, 0, capital, &amphitheater, &plan, &counts),
        withheld.production_value(&game, 0, capital, &amphitheater, &plan, &counts),
        "a city with no Theater Square owes it no buildings"
    );

    // With the district standing the cheap half is owed, exactly as a
    // Library is owed to a Campus.
    install_ai_test_district(&mut game, capital, "theater_square");
    let owed = live.production_value(&game, 0, capital, &amphitheater, &plan, &counts);
    let unowed = withheld.production_value(&game, 0, capital, &amphitheater, &plan, &counts);
    assert!(
        owed > unowed,
        "the Theater Square owes its Amphitheater: {owed} vs {unowed}"
    );

    // And a repeatable Great Person race waits behind it, the way #1811
    // makes it wait behind a Library. The city holds a Commercial Hub WITH
    // its Market, so the project's own family owes nothing and only the
    // culture chain is under test.
    install_ai_test_district(&mut game, capital, "commercial_hub");
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("market"));
    game.turn = 60;
    game.players[0].gpp.insert("merchant".to_string(), 30.0);
    assert!(
        game.can_produce(0, capital, &amphitheater),
        "the Amphitheater is owed and buildable"
    );
    for science in ["library", "university", "research_lab", "workshop"] {
        let owed_science = Item::Building {
            building: Name::new(science),
        };
        if game.can_produce(0, capital, &owed_science) {
            game.cities
                .get_mut(&capital)
                .unwrap()
                .buildings
                .push(Name::new(science));
        }
    }
    let capped = live.district_project_value(&game, 0, capital, "commercial_hub_investment", &plan);
    let free =
        withheld.district_project_value(&game, 0, capital, "commercial_hub_investment", &plan);
    assert!(
        capped <= PROJECT_BEHIND_BUILDINGS_CAP,
        "capped while the Amphitheater is owed: {capped}"
    );
    assert!(
        free > capped,
        "the withheld arm prices the race in full: {free} vs {capped}"
    );

    // #1811 is left exactly as it was measured: its own list still names
    // only the science chain.
    assert_eq!(
        BUILDINGS_BEFORE_PROJECTS,
        ["library", "university", "research_lab", "workshop"]
    );
    // The constants are known at compile time, so clippy folds the
    // comparison to a literal; the ordering is still the thing under
    // test, so assert on values it cannot fold.
    assert!(
        std::hint::black_box(CULTURE_BUILDING_DEBT) < std::hint::black_box(RESEARCH_BUILDING_DEBT)
    );
    assert!(!AdvancedAi::new().culture_building_debt);
    assert!(!AdvancedAi::legacy().culture_building_debt);
}

/// The old non-Culture veto used a Great Work slot as a proxy for the Culture
/// district. That refuses National History Museum in the Government Plaza and
/// lets slotless Marae through, neither of which is the actual policy boundary.
/// `advanced_great_work_veto_by_district` is the isolated, Science-targeted
/// evaluator treatment; production remains slot-keyed until it is priced.
#[test]
fn a_district_keyed_great_work_veto_exempts_the_government_plaza() {
    let (game, capital, _home) = empire_with_a_capital(71_114);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = EmpireCounts::default();
    let amphitheater = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let marae = Item::Building {
        building: crate::name!("marae"),
    };
    let national_history_museum = Item::Building {
        building: crate::name!("national_history_museum"),
    };

    let mut slot_keyed = AdvancedAi::targeting(VictoryTarget::Science);
    let mut district_keyed = AdvancedAi::targeting(VictoryTarget::Science);
    district_keyed.great_work_veto_by_district = true;
    slot_keyed.refresh_research_weight(&game);
    district_keyed.refresh_research_weight(&game);

    assert_eq!(
        slot_keyed.victory_target(),
        Some(VictoryTarget::Science),
        "the control is the deployment launcher’s Science-targeted seat"
    );
    assert!(
        game.rules.buildings[&crate::name!("marae")]
            .great_work_slots
            .is_empty(),
        "Marae is the Theater Square boundary case without a Great Work slot"
    );
    assert!(
        !game.rules.buildings[&crate::name!("national_history_museum")]
            .great_work_slots
            .is_empty(),
        "National History Museum is the Government Plaza boundary case with slots"
    );

    let value =
        |ai: &AdvancedAi, item: &Item| ai.production_value(&game, 0, capital, item, &plan, &counts);

    assert_eq!(value(&slot_keyed, &amphitheater), -10_000.0);
    assert_eq!(value(&district_keyed, &amphitheater), -10_000.0);
    assert!(
        value(&slot_keyed, &marae) > -10_000.0,
        "the historical slot key lets a slotless Theater Square building through"
    );
    assert_eq!(value(&district_keyed, &marae), -10_000.0);
    assert_eq!(value(&slot_keyed, &national_history_museum), -10_000.0);
    assert!(
        value(&district_keyed, &national_history_museum) > -10_000.0,
        "the district key lets an unrelated Government Plaza building be valued"
    );
    assert!(!AdvancedAi::new().great_work_veto_by_district);
    assert!(!AdvancedAi::legacy().great_work_veto_by_district);
}

#[test]
fn a_regional_amenity_building_counts_the_cities_it_reaches() {
    // `found_nearby_test_city` sites a city 4–10 tiles out; keep seeding
    // until at least one lands inside the Zoo's six-tile reach.
    let range = 6;
    let (mut game, capital, cities) = (71_114..71_140)
        .find_map(|seed| {
            let (mut game, capital, home) = empire_with_a_capital(seed);
            let mut cities = vec![capital];
            for _ in 0..3 {
                cities.push(found_nearby_test_city(&mut game, 0, home));
            }
            cities[1..]
                .iter()
                .any(|city| game.wdist(game.cities[&capital].pos, game.cities[city].pos) <= range)
                .then_some((game, capital, cities))
        })
        .expect("some seed sites a city within the Zoo's reach");
    for civic in ["games_recreation", "natural_history"] {
        game.players[0].civics.insert(Name::new(civic));
    }
    install_ai_test_district(&mut game, capital, "entertainment_complex");
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    for city in &cities {
        let modeled = game.city_amenity_surplus(&game.cities[city]);
        std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
            .insert(*city, -1 - modeled);
    }
    let zoo = Item::Building {
        building: crate::name!("zoo"),
    };
    assert!(
        game.can_produce(0, capital, &zoo),
        "the fixture must offer the Zoo"
    );
    let spec = game.rules.buildings["zoo"].clone();
    assert_eq!(
        spec.regional_range, range,
        "the Zoo is a six-tile regional building"
    );
    let reached = cities[1..]
        .iter()
        .filter(|city| game.wdist(game.cities[&capital].pos, game.cities[city].pos) <= range)
        .count();
    assert!(
        reached >= 1,
        "the fixture sites a city inside the Zoo's range"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = EmpireCounts::default();
    let ordinary = AdvancedAi::new();
    let stock = ordinary.production_value(&game, 0, capital, &zoo, &plan, &counts);
    // ⚠ `_universe()`: `amenity_district_path` is a ledger-withheld gene, so
    // the deployed bundle prices the Zoo exactly as stock does and the arms
    // are equal. The reach term is the mechanism this test pins, so it seats
    // it.
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    let priced = live.production_value(&game, 0, capital, &zoo, &plan, &counts);
    assert!(
        priced > stock,
        "each Displeased city in range adds its own weight: {priced} against {stock} \
             for {reached} cities"
    );
    assert_eq!(
        AdvancedAi::regional_amenity_reach(
            &game,
            0,
            &game.cities[&capital],
            &crate::name!("zoo"),
            &spec
        ),
        reached as f64 * (30.0 + 1.0 * 22.0) * REGIONAL_AMENITY_REACH_DISCOUNT,
        "the reach is one local weight per Displeased city in range, discounted"
    );
    let unreached = AdvancedAi::new();
    assert!(!unreached.amenity_district_path);
    assert_eq!(
        unreached.production_value(&game, 0, capital, &zoo, &plan, &counts),
        stock
    );

    // A second Zoo whose reach is already covered adds nothing regional.
    let other = cities[1..]
        .iter()
        .copied()
        .find(|city| game.wdist(game.cities[&capital].pos, game.cities[city].pos) <= range)
        .expect("the second Zoo is placed in the first Zoo's range");
    // The first half prices every reached city. Keep only the pair that
    // establishes the non-stacking case below, so another city incidentally
    // in `other`'s range cannot look like a second Zoo benefit.
    for city in cities
        .iter()
        .copied()
        .filter(|city| *city != capital && *city != other)
    {
        game.mirror_remove_city(city);
    }
    install_ai_test_district(&mut game, other, "entertainment_complex");
    game.cities
        .get_mut(&other)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("zoo"));
    assert_eq!(
        AdvancedAi::regional_amenity_reach(
            &game,
            0,
            &game.cities[&other],
            &crate::name!("zoo"),
            &spec
        ),
        0.0,
        "cities the standing Zoo already reaches earn a second one nothing"
    );
}

#[test]
fn widespread_live_amenity_pressure_reserves_one_idle_arena_during_conquest() {
    // At t250 of `civvis-20260815T164852Z`, all eight Roman cities were
    // short by eleven Amenities total. Four core cities already had an
    // Entertainment Complex but no Arena, and an empty Rome started a
    // Builder under the active Conquest plan. Reproduce the important
    // constraints: host-calibrated deficits, an active war, and an
    // existing Builder that must not be displaced.
    let (mut game, capital, home) = empire_with_a_capital(71_112);
    let mut cities = vec![capital];
    for _ in 0..3 {
        cities.push(found_nearby_test_city(&mut game, 0, home));
    }
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));
    for city in &cities {
        install_ai_test_district(&mut game, *city, "entertainment_complex");
        let modeled = game.city_amenity_surplus(&game.cities[city]);
        std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
            .insert(*city, -1 - modeled);
        let arena = Item::Building {
            building: crate::name!("arena"),
        };
        assert!(game.can_produce(0, *city, &arena));
    }
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder.clone(),
        },
    )
    .expect("queue the active Builder that the Amenity repair must preserve");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };

    let ordinary = AdvancedAi::new();
    ordinary.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(game.cities[&capital].queue.first(), Some(&builder));
    assert!(
        cities[1..]
            .iter()
            .all(|city| game.cities[city].queue.is_empty()),
        "the frozen/live-disabled controller must not create an Amenity reservation"
    );

    // A deep local deficit stays with ordinary production and policies;
    // this direct handoff is reserved for the broad pressure recorded in
    // the live run, not a way to override a war queue for one city.
    let mut local = game.clone();
    for city in &cities {
        std::sync::Arc::make_mut(&mut local.observed_city_amenity_adjustments).remove(city);
    }
    let local_city = cities[1];
    let modeled = local.city_amenity_surplus(&local.cities[&local_city]);
    std::sync::Arc::make_mut(&mut local.observed_city_amenity_adjustments)
        .insert(local_city, -4 - modeled);
    let mut local_live = AdvancedAi::new();
    local_live.enable_live_bridge_universe();
    local_live.reserve_idle_entertainment_path_for_widespread_crisis(&mut local, 0, &plan);
    assert_eq!(local.cities[&capital].queue.first(), Some(&builder));
    assert!(
        cities[1..]
            .iter()
            .all(|city| local.cities[city].queue.is_empty()),
        "one deeply unhappy city must not trigger the widespread queue reservation"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    live.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(game.cities[&capital].queue.first(), Some(&builder));
    let reserved = cities[1..]
        .iter()
        .filter(|city| {
            matches!(
                game.cities[city].queue.first(),
                Some(Item::Building { building }) if *building == crate::name!("arena")
            )
        })
        .count();
    assert_eq!(reserved, 1, "one idle city starts the direct repair chain");
    assert_eq!(
        cities[1..]
            .iter()
            .filter(|city| !game.cities[city].queue.is_empty())
            .count(),
        1,
        "the widespread crisis reserves one queue, not every eligible city"
    );

    // The in-flight Arena owns the reservation until it completes.
    live.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(
        cities[1..]
            .iter()
            .filter(|city| !game.cities[city].queue.is_empty())
            .count(),
        1
    );

    // The city can regain one amenity before the next strategic review while
    // the other cities remain broadly short. The Arena is still the crisis
    // repair and must survive that transient recovery.
    let arena_city = cities[1..]
        .iter()
        .copied()
        .find(|city| {
            matches!(
                game.cities[city].queue.first(),
                Some(Item::Building { building }) if *building == crate::name!("arena")
            )
        })
        .expect("the direct crisis reservation is an Arena");
    let reserved_arena = game.cities[&arena_city]
        .queue
        .first()
        .cloned()
        .expect("the Arena remains queued before review");
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments).remove(&arena_city);
    let modeled = game.city_amenity_surplus(&game.cities[&arena_city]);
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
        .insert(arena_city, -modeled);
    assert_eq!(
        game.city_amenity_surplus(&game.cities[&arena_city]),
        0,
        "the reserved city's host-observed amenity count recovered"
    );
    assert!(AdvancedAi::widespread_amenity_pressure(&game, 0));
    live.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(
        game.cities[&arena_city].queue.first(),
        Some(&reserved_arena),
        "a broad crisis keeps its Arena through a transient local recovery"
    );

    // The same empire-wide crisis must stay committed during Recovery. The
    // t136 live handoff entered both the strategic Recovery plan and the
    // treasury recovery predicate, then replaced Ephesus's new Entertainment
    // Complex with a Builder even though every city remained under pressure.
    game.at_war.clear();
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = -1.0;
    let mut recovery_live = AdvancedAi::targeting(VictoryTarget::Culture);
    recovery_live.enable_live_bridge_universe();
    recovery_live.enable_war_economy();
    let recovery_plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        ..plan
    };
    assert!(recovery_live.live_war_economy_requires_recovery(
        &game,
        0,
        &recovery_live.counts(&game, 0)
    ));
    recovery_live.advanced_production(&mut game, 0, &recovery_plan, false);
    assert_eq!(
        game.cities[&arena_city].queue.first(),
        Some(&reserved_arena),
        "a broad crisis keeps its Arena during Recovery and treasury recovery"
    );
}

#[test]
fn widespread_live_amenity_pressure_starts_one_idle_entertainment_complex() {
    // The live Rome at t171 had eight cities at -1/-2, no Entertainment
    // Complex, and every strategic queue preferred a Bath, project, or
    // ordinary development. The direct-building reservation could not
    // fire because there was no district to host an Arena. Reproduce that
    // broad-but-not-severe shape while preserving a non-idle queue.
    let (mut game, capital, home) = empire_with_a_capital(71_115);
    let mut cities = vec![capital];
    for _ in 0..3 {
        cities.push(found_nearby_test_city(&mut game, 0, home));
    }
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));
    for city in &cities {
        game.cities.get_mut(city).unwrap().pop = 7;
        install_ai_test_district(&mut game, *city, "campus");
        let modeled = game.city_amenity_surplus(&game.cities[city]);
        std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
            .insert(*city, -1 - modeled);
    }
    assert!(cities.iter().all(|city| {
        !game.cities[city]
            .districts
            .keys()
            .any(|district| game.district_family(*district) == "entertainment_complex")
    }));
    assert!(cities[1..].iter().any(|city| {
        game.producible_items(0, *city).iter().any(|item| {
            matches!(item, Item::District { district, .. }
                    if game.district_family(*district) == "entertainment_complex")
        })
    }));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: capital,
            item: builder.clone(),
        },
    )
    .expect("queue the active Builder that the Amenity path must preserve");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };

    let ordinary = AdvancedAi::new();
    ordinary.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(game.cities[&capital].queue.first(), Some(&builder));
    assert!(
        cities[1..]
            .iter()
            .all(|city| game.cities[city].queue.is_empty()),
        "the frozen/live-disabled controller must not reserve a district"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    live.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(game.cities[&capital].queue.first(), Some(&builder));
    let reserved = cities[1..]
        .iter()
        .filter(|city| {
            matches!(
                game.cities[city].queue.first(),
                Some(Item::District { district, .. })
                    if game.district_family(*district) == "entertainment_complex"
            )
        })
        .count();
    assert_eq!(reserved, 1, "one idle city opens the Entertainment path");
    assert_eq!(
        cities[1..]
            .iter()
            .filter(|city| !game.cities[city].queue.is_empty())
            .count(),
        1,
        "the broad deficit reserves one queue, not every eligible city"
    );

    // The in-flight district owns the reservation until it completes.
    live.reserve_idle_entertainment_path_for_widespread_crisis(&mut game, 0, &plan);
    assert_eq!(
        cities[1..]
            .iter()
            .filter(|city| !game.cities[city].queue.is_empty())
            .count(),
        1
    );
}

#[test]
fn broad_wartime_amenity_pressure_reclaims_one_repeatable_project_before_slots_close() {
    // In `civvis-20260815T230003Z` at t88, three of four cities were at
    // -1 while Arretium's one-turn Theater project occupied a legal second
    // specialty slot. The generic Conquest governor filled the other slots
    // with Commercial Hubs, after which no direct Amenity district could
    // be started. The broad arm can reserve an idle slot or interrupt that
    // one repeatable project, but never a unit or an active district.
    let (mut game, capital, home) = empire_with_a_capital(71_113);
    let mut cities = vec![capital];
    for _ in 0..3 {
        cities.push(found_nearby_test_city(&mut game, 0, home));
    }
    game.players[0]
        .civics
        .insert(crate::name!("games_recreation"));
    game.players[0].techs.insert(crate::name!("writing"));
    for city in &cities {
        game.cities.get_mut(city).unwrap().pop = 7;
        install_ai_test_district(&mut game, *city, "campus");
    }
    let grant = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    assert!(game.can_produce(0, capital, &grant));
    game.apply(
        0,
        &Action::Produce {
            city: capital,
            item: grant.clone(),
        },
    )
    .expect("queue the repeatable project that may yield one safe slot");
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    assert!(game.can_produce(0, cities[1], &builder));
    game.apply(
        0,
        &Action::Produce {
            city: cities[1],
            item: builder.clone(),
        },
    )
    .expect("a wartime unit/build queue remains out of bounds");
    for (city, target) in cities.iter().zip([-1, -1, -1, 0]) {
        let modeled = game.city_amenity_surplus(&game.cities[city]);
        std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
            .insert(*city, target - modeled);
    }
    let fixture_shortfalls: Vec<i64> = cities
        .iter()
        .map(|city| (-game.city_amenity_surplus(&game.cities[city])).max(0))
        .collect();
    assert_eq!(fixture_shortfalls, vec![1, 1, 1, 0]);
    assert!(game.players[1].alive && game.is_at_war(0, 1));
    let legal = game.producible_items(0, capital);
    assert!(
        legal.iter().any(|item| matches!(
            item,
            Item::District { district, .. }
                if game.district_family(*district) == "entertainment_complex"
        )),
        "the fixture needs a usable Entertainment Complex slot: {legal:?}"
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };

    // A two-city shortfall is still ordinary wartime production, not an
    // excuse to interrupt the project.
    let mut below_threshold = game.clone();
    *std::sync::Arc::make_mut(&mut below_threshold.observed_city_amenity_adjustments)
        .get_mut(&cities[2])
        .expect("the third city has the calibrated -1 adjustment") += 1;
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    live.redirect_repeatable_projects_for_amenity_crisis(&mut below_threshold, 0, &plan, true);
    assert_eq!(
        below_threshold.cities[&capital].queue.first(),
        Some(&grant),
        "a merely local wartime shortage preserves the project"
    );

    let ordinary = AdvancedAi::new();
    ordinary.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, true);
    assert_eq!(
        game.cities[&capital].queue.first(),
        Some(&grant),
        "the frozen/live-disabled controller keeps the historic queue"
    );

    live.redirect_repeatable_projects_for_amenity_crisis(&mut game, 0, &plan, true);
    let queues: Vec<_> = cities
        .iter()
        .map(|city| (*city, game.cities[city].queue.first()))
        .collect();
    assert!(matches!(
            game.cities[&capital].queue.first(),
            Some(Item::District { district, .. })
                if game.district_family(*district) == "entertainment_complex"
        ), "the broad handoff turns exactly one repeatable project into the missing Entertainment Complex: {queues:?}");
    assert_eq!(
        game.cities[&cities[1]].queue.first(),
        Some(&builder),
        "the wartime exception must never replace an active unit queue"
    );
    assert!(
        cities[2..]
            .iter()
            .all(|city| game.cities[city].queue.is_empty()),
        "one repair owns the intervention instead of turning every city into an amenity build"
    );
}

#[test]
fn widespread_observed_amenity_deficits_slot_liberalism_over_aesthetics() {
    // At turn 175 of `civvis-20260815T120417Z`, Rome, Mediolanum, and
    // Arretium each had multiple specialty districts, a host-confirmed
    // Amenity deficit, and a yield penalty, while Aesthetics occupied an
    // economic/wildcard lane. Liberalism pays immediately in all three;
    // the existing project repair cannot help until its build completes.
    let build = |live: bool, deficits: bool, pillaged: bool| {
        let mut game = Game::new(2, 32, 24, 71_111, 250, 0);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.apply(0, &Action::FoundCity { unit: settler })
            .expect("found city");
        let capital = game.player_city_ids(0)[0];
        let other = found_test_city(&mut game, 0);
        game.players[0].government = Some("theocracy".to_string());
        game.players[0].civics.extend([
            crate::name!("the_enlightenment"),
            crate::name!("medieval_faires"),
            crate::name!("opera_ballet"),
            crate::name!("scorched_earth"),
        ]);
        for city in [capital, other] {
            let campus = install_ai_test_district(&mut game, city, "campus");
            install_ai_test_district(&mut game, city, "theater_square");
            if pillaged && city == other {
                game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
            }
            if deficits {
                // This is the additive correction the live mirror writes:
                // hold each city at -4 regardless of its modeled luxuries.
                let modeled = game.city_amenity_surplus(&game.cities[&city]);
                std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
                    .insert(city, -4 - modeled);
            }
        }
        for _ in 0..4 {
            game.spawn_test_unit("warrior", 0, game.cities[&capital].pos);
        }
        for policy in ["aesthetics", "grand_opera", "expropriation"] {
            game.apply(
                0,
                &Action::SlotPolicy {
                    policy: Name::new(policy),
                },
            )
            .unwrap_or_else(|error| panic!("slot {policy}: {error}"));
        }

        let mut ai = AdvancedAi::new();
        // Keep Expropriation in the live Conquest portfolio; the policy
        // relief must make room without sacrificing active expansion.
        ai.enable_wide_map_capacity();
        if live {
            ai.enable_amenity_project_preemption();
        }
        ai.refresh_research_weight(&game);
        ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
        game.players[0].policies.clone()
    };

    let ordinary = build(false, true, false);
    let healthy = build(true, false, false);
    let one_eligible_city = build(true, true, true);
    let relieved = build(true, true, false);
    for control in [&ordinary, &healthy, &one_eligible_city] {
        assert!(
            control.contains(&crate::name!("aesthetics")),
            "the live gate and two eligible deficit cities are required: {control:?}"
        );
        assert!(
            !control.contains(&crate::name!("liberalism")),
            "without two eligible deficits the existing culture card stays: {control:?}"
        );
    }
    assert!(
        relieved.contains(&crate::name!("liberalism")),
        "two developed deficit cities should get the immediate Amenity repair: {relieved:?}"
    );
    assert!(
        !relieved.contains(&crate::name!("aesthetics")),
        "Liberalism needs a same-slot donor rather than another inert wish: {relieved:?}"
    );
    assert!(
        relieved.contains(&crate::name!("grand_opera"))
            && relieved.contains(&crate::name!("expropriation")),
        "Amenity relief must preserve theater-building culture and active expansion: {relieved:?}"
    );
}

#[test]
fn support_search_builds_air_defense_only_for_a_real_hostile_air_threat() {
    let mut game = Game::new_full(2, 24, 16, 71_011, 160, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.players[0]
        .techs
        .insert(crate::name!("advanced_ballistics"));
    game.at_war.insert((0, 1));
    let city = game.player_city_ids(0)[0];
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: game.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.book_pos = 4;
    let item = Item::Unit {
        unit: crate::name!("anti_air_gun"),
    };
    let counts = ai.counts(&game, 0);
    assert_eq!(counts.air_defense, 0);
    assert!(ai.production_value(&game, 0, city, &item, &plan, &counts) < -9_000.0);

    let hostile_base = game.cities[&game.player_city_ids(1)[0]].pos;
    game.spawn_test_unit("bomber", 1, hostile_base);
    let counts = ai.counts(&game, 0);
    assert!(ai.production_value(&game, 0, city, &item, &plan, &counts) > 0.0);
    ai.advanced_support_production(&mut game, 0, &plan);
    assert!(matches!(
        game.cities[&city].queue.first(),
        Some(Item::Unit { unit }) if unit == "anti_air_gun"
    ));

    game.cities.get_mut(&city).unwrap().queue.clear();
    let city_pos = game.cities[&city].pos;
    game.spawn_test_unit("anti_air_gun", 0, city_pos);
    let counts = ai.counts(&game, 0);
    assert_eq!(counts.air_defense, 1);
    assert!(ai.production_value(&game, 0, city, &item, &plan, &counts) < -9_000.0);
}

/// Build a game with player 0's capital founded, every other unit of its
/// cleared away, and a declared war so force orders are built at all.
fn empire_with_a_capital(seed: u64) -> (Game, u32, Pos) {
    // `CIVVIS_FIXTURE_SEED_EMPIRE<seed>` re-picks one caller's world without
    // touching the hundred others that share this fixture.
    let seed = crate::rng::fixture_seed(&format!("EMPIRE{seed}"), seed);
    let mut game = Game::new_full(2, 74, 46, seed, 200, 0, false);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let home = game.cities[&city].pos;
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    game.at_war.insert((0, 1));
    (game, city, home)
}

#[test]
fn targeted_science_keeps_the_production_builder_floor_while_work_remains() {
    let (mut game, capital, _) = empire_with_a_capital(79_122);
    clear_barbarian_fixture(&mut game);
    game.at_war.clear();
    for _ in 0..3 {
        found_test_city(&mut game, 0);
    }
    let hill = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&capital].pos)
        .expect("the capital owns an improvement tile");
    {
        let tile = game.map.tiles.get_mut(&hill).expect("capital hill");
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = true;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    game.players[0].techs.insert(crate::name!("mining"));
    assert_eq!(game.player_city_ids(0).len(), 4, "fixture: four cities");
    assert!(
        game.valid_improvements(0, hill)
            .contains(&crate::name!("mine")),
        "fixture: Mining makes the owned hill a valid mine"
    );
    assert!(
        BasicAi::has_builder_work(&game, 0),
        "the owned hill is a mine the empire can still build"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    assert!(game.can_produce(0, capital, &builder));
    let targeted = AdvancedAi::targeting(VictoryTarget::Science);
    let mut without_floor = AdvancedAi::targeting(VictoryTarget::Science);
    without_floor.production_builder_floor = false;
    let counts = targeted.counts(&game, 0);
    assert_eq!(counts.builders, 0, "fixture: no Builder is already active");

    let with_floor = targeted.production_value(&game, 0, capital, &builder, &plan, &counts);
    let without_floor = without_floor.production_value(&game, 0, capital, &builder, &plan, &counts);
    assert!(
        with_floor > without_floor,
        "a targeted Science game must carry its 0.75-per-city Builder floor into strategic production"
    );
}

/// A tile at exactly `distance` from `home`, chosen deterministically so
/// the assertion is about the radius and not about map iteration order.
fn anchor_at(game: &Game, home: Pos, distance: i32) -> Pos {
    let mut candidates: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| game.wdist(*position, home) == distance)
        .collect();
    candidates.sort_unstable();
    *candidates
        .first()
        .unwrap_or_else(|| panic!("no tile sits exactly {distance} hexes from the capital"))
}

#[test]
fn ships_do_not_satisfy_a_domination_land_army_target() {
    let (mut game, _capital, home) = empire_with_a_capital(71_108);
    let muster = game
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            game.wdist(**pos, home) >= 15
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .unwrap();
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    for step in 0..2 {
        game.spawn_test_unit("warrior", 0, anchor_at(&game, home, 1 + step));
    }
    for _ in 0..4 {
        game.spawn_test_unit("warrior", 1, muster);
    }
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_peacetime_deterrence();
    let ground_target = domination.enemy_weighted_army_target(&game, 0, 12);
    assert!(ground_target > 12);
    let land_power = game.land_military_power(0);

    let water: Vec<_> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .take(5)
        .collect();
    assert_eq!(water.len(), 5);
    for pos in water {
        game.spawn_test_unit("galley", 0, pos);
    }
    assert!(game.military_power(0) > game.military_power(1));
    assert_eq!(game.land_military_power(0), land_power);
    assert_eq!(
        domination.enemy_weighted_army_target(&game, 0, 12),
        ground_target
    );

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_peacetime_deterrence();
    assert_eq!(science.enemy_weighted_army_target(&game, 0, 12), 12);
}

#[test]
fn advanced_tactical_picker_skips_embarked_ranged_attacks() {
    let mut game = Game::new_full(2, 24, 16, 71_021, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("seat starts with a Settler");
    let capital = game.units[&settler].pos;
    game.found_city_for(0, capital, None);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.at_war.insert((0, 1));
    let origin = capital;
    let target = game
        .wdisk(origin, 2)
        .into_iter()
        .find(|position| game.wdist(origin, *position) == 2 && game.city_at(*position).is_none())
        .expect("capital needs an unoccupied range-two target");
    for position in game.wdisk(origin, 2) {
        if let Some(tile) = game.map.tiles.get_mut(&position) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
        }
    }
    game.map.tiles.get_mut(&origin).unwrap().terrain = crate::name!("ocean");

    let archer = game.spawn_test_unit("archer", 0, origin);
    let defender = game.spawn_test_unit("warrior", 1, target);
    game.units.get_mut(&defender).unwrap().hp = 1;
    let frames = (game.player_vision_frame(0), game.visibility_viewers(0));
    assert!(game.is_embarked(&game.units[&archer]));
    assert!(
        game.combat_target_visible_at(0, target, &frames.0, &frames.1),
        "the fixture must expose the hostile target"
    );
    assert!(game.unit_has_line_of_sight(archer, target));

    let refused_before = AdvancedAi::illegal_attack_census()
        .into_iter()
        .find_map(|(reason, count)| (reason == "cannot attack while embarked").then_some(count))
        .unwrap_or(0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    let _ = ai.advanced_military_step(&mut game, 0, archer, &plan);
    let refused_after = AdvancedAi::illegal_attack_census()
        .into_iter()
        .find_map(|(reason, count)| (reason == "cannot attack while embarked").then_some(count))
        .unwrap_or(0);
    assert_eq!(
        refused_after, refused_before,
        "an embarked ranged unit must not enter the tactical attack scorer"
    );
}

#[test]
fn advanced_tactical_picker_skips_ranged_units_without_attacks() {
    let mut game = Game::new_full(2, 24, 16, 71_022, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("seat starts with a Settler");
    let capital = game.units[&settler].pos;
    game.found_city_for(0, capital, None);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    game.at_war.insert((0, 1));
    let target = game
        .wdisk(capital, 2)
        .into_iter()
        .find(|position| game.wdist(capital, *position) == 2 && game.city_at(*position).is_none())
        .expect("capital needs an unoccupied range-two target");
    for position in game.wdisk(capital, 2) {
        if let Some(tile) = game.map.tiles.get_mut(&position) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
        }
    }

    let archer = game.spawn_test_unit("archer", 0, capital);
    let defender = game.spawn_test_unit("warrior", 1, target);
    game.units.get_mut(&archer).unwrap().attacks_left = 0;
    game.units.get_mut(&defender).unwrap().hp = 1;
    let frames = (game.player_vision_frame(0), game.visibility_viewers(0));
    assert!(
        game.combat_target_visible_at(0, target, &frames.0, &frames.1),
        "the fixture must expose the hostile target"
    );
    assert!(game.unit_has_line_of_sight(archer, target));
    assert!(
        !game.ranged_order_is_legal(0, archer, target, &frames.0, &frames.1),
        "the engine must reject a ranged unit with no attacks left"
    );

    let refused_before = AdvancedAi::illegal_attack_census()
        .into_iter()
        .find_map(|(reason, count)| (reason == "no moves left").then_some(count))
        .unwrap_or(0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    let _ = ai.advanced_military_step(&mut game, 0, archer, &plan);
    let refused_after = AdvancedAi::illegal_attack_census()
        .into_iter()
        .find_map(|(reason, count)| (reason == "no moves left").then_some(count))
        .unwrap_or(0);
    assert_eq!(
        refused_after, refused_before,
        "a spent ranged unit must not enter the tactical attack scorer"
    );
}

#[test]
fn army_takes_a_free_settler_after_reaching_its_planned_city_count() {
    let mut game = Game::new_full(2, 20, 14, 71_020, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let origin = game.cities[&game.player_city_ids(0)[0]].pos;
    let target =
        game.nbrs(origin)
            .into_iter()
            .find(|position| {
                game.city_at(*position).is_none()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .unwrap();
    game.at_war.insert((0, 1));
    let warrior = game.spawn_test_unit("warrior", 0, origin);
    let settler = game.spawn_test_unit("settler", 1, target);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: game.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    assert!(ai.base.has_practical_settle_site(&game, 0));

    assert!(ai.advanced_military_step(&mut game, 0, warrior, &plan));
    assert_eq!(game.units[&settler].owner, 0);
    assert!(matches!(
        game.log.last(),
        Some((0, Action::Move { unit, to })) if *unit == warrior && *to == target
    ));
}

/// The live failure, on the deployed controller's own path. Run
/// `civvis-20260826T194422Z`: a barbarian-held settler beside a Heavy Chariot
/// with full movement, another settler of ours alive — `decline_settlers`
/// true — and the chariot fortified. With the gene the chariot takes it; the
/// production constructor, which carries no repair, still fortifies.
#[test]
fn the_gene_takes_a_barbarian_held_settler_despite_a_duplicate_settler() {
    let mut game = Game::new_full(2, 20, 14, 71_021, 120, 0, true);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let barb = game.barb_pid.unwrap();
    let origin = game.cities[&game.player_city_ids(0)[0]].pos;
    let target =
        game.nbrs(origin)
            .into_iter()
            .find(|position| {
                game.city_at(*position).is_none()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .unwrap();
    // The duplicate: our own settler, alive elsewhere.
    let far = game.cities[&game.player_city_ids(1)[0]].pos;
    game.spawn_test_unit("settler", 0, far);
    let warrior = game.spawn_test_unit("warrior", 0, origin);
    let captured = game.spawn_test_unit("settler", barb, target);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };

    let mut ai = AdvancedAi::new();
    assert!(
        !ai.base.barbarian_settler_capture,
        "production carries no repair"
    );
    let mut without = game.clone();
    let _ = ai.advanced_military_step(&mut without, 0, warrior, &plan);
    assert_eq!(
        without.units[&captured].owner, barb,
        "without the gene the duplicate-settler guard holds"
    );

    ai.enable_barbarian_settler_capture();
    assert!(ai.advanced_military_step(&mut game, 0, warrior, &plan));
    assert_eq!(
        game.units[&captured].owner, 0,
        "the gene takes the settler back"
    );
}

/// A Barbarian Builder is valuable, but not more valuable than the garrison
/// of a city the current plan has marked under threat. The live
/// `civvis-20260831T162344Z` run sent Warrior 57 two tiles out from Antium for
/// this rescue and lost it to the surrounding Barbarian stack on the next
/// turn. The rescue gene still works when the same unit is not holding the
/// threatened city.
#[test]
fn threatened_city_does_not_peel_a_defender_for_civilian_rescue() {
    let setup = || {
        let seed = crate::rng::fixture_seed("DEFENDERPEEL", 71_024);
        let mut game = Game::new_full(2, 24, 16, seed, 120, 0, true);
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None);
        }
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        game.current = 0;
        let barb = game.barb_pid.unwrap();
        let city = game.player_city_ids(0)[0];
        let origin = game.cities[&city].pos;
        let target = game
            .wdisk(origin, 2)
            .into_iter()
            .find(|position| {
                game.wdist(origin, *position) == 2
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("the fixture needs an open tile two steps from the city");
        (game, barb, city, origin, target)
    };

    let (mut unthreatened, barb, _city, origin, target) = setup();
    let chaser = unthreatened.spawn_test_unit("warrior", 0, origin);
    unthreatened.spawn_test_unit("warrior", 0, origin);
    unthreatened.spawn_test_unit("builder", barb, target);
    let open_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: unthreatened.turn,
        rush: false,
    };
    let mut pursuing = AdvancedAi::new();
    pursuing.enable_barbarian_settler_capture();
    assert!(pursuing.advanced_military_step(&mut unthreatened, 0, chaser, &open_plan));
    assert_ne!(
        unthreatened.units[&chaser].pos, origin,
        "without a city threat the rescue gene still takes its first step"
    );

    let (mut threatened, barb, city, origin, target) = setup();
    let chaser = threatened.spawn_test_unit("warrior", 0, origin);
    threatened.spawn_test_unit("warrior", 0, origin);
    let captured = threatened.spawn_test_unit("builder", barb, target);
    let threatened_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 1,
        assessed_turn: threatened.turn,
        rush: false,
    };
    let mut holding = AdvancedAi::new();
    holding.enable_barbarian_settler_capture();
    let _ = holding.advanced_military_step(&mut threatened, 0, chaser, &threatened_plan);
    assert_eq!(
        threatened.units[&chaser].pos, origin,
        "a defender within the threatened-city radius must not leave for a distant civilian"
    );
    assert_eq!(
        threatened.units[&captured].owner, barb,
        "the blocked detour must leave the Builder available for a later safe rescue"
    );
}

#[test]
fn conquest_waits_to_recapture_an_unholdable_original_capital() {
    let mut game = Game::new_full(3, 30, 18, 71_020, 120, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }

    let target_city = game.player_city_ids(1)[0];
    let target = game.cities[&target_city].pos;
    let pressure_site =
        game.wdisk(target, 6)
            .into_iter()
            .find(|position| {
                (4..=6).contains(&game.wdist(*position, target))
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.city_at(*position).is_none()
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, *position) >= 4)
            })
            .expect("test map has a nearby pressure city site");
    let pressure_city = game.found_city_for(1, pressure_site, Some("Pressure".to_string()));
    let remote_site = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            (game.wdist(*position, target) > 9
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(*position).is_none()
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, *position) >= 4))
            .then_some(*position)
        })
        .expect("test map has a remote surviving city site");
    let remote_city = game.found_city_for(1, remote_site, Some("Reserve".to_string()));
    for city in game.cities.values_mut() {
        city.pop = 1;
    }
    game.cities.get_mut(&pressure_city).unwrap().pop = 40;
    game.cities.get_mut(&remote_city).unwrap().pop = 1;
    {
        let city = game.cities.get_mut(&target_city).unwrap();
        city.hp = 0;
        city.wall_hp = 0;
        city.loyalty = 100.0;
    }
    let staging = game
        .nbrs(target)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(*position).is_empty()
        })
        .expect("the capital has an open melee approach");
    let attacker = game.spawn_test_unit("giant_death_robot", 0, staging);
    game.at_war.insert((0, 1));
    game.current = 0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target_city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let capture = Action::Attack {
        unit: attacker,
        target,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let _target_observer = game.spawn_test_unit("scout", 0, game.cities[&target_city].pos);
    let _pressure_observer = game.spawn_test_unit("scout", 0, game.cities[&pressure_city].pos);
    ai.belief.observe(&game, 0);

    assert!(AdvancedAi::should_defer_city_capture(&game, 0, target_city));
    assert!(
        ai.campaign_city_value(
            &game,
            0,
            &game.cities[&target_city],
            GrandStrategy::Conquest
        ) > ai.campaign_city_value(
            &game,
            0,
            &game.cities[&pressure_city],
            GrandStrategy::Conquest,
        ),
        "the surrounding pressure city should become the campaign objective first"
    );
    assert_eq!(
        ai.tactical_attack_value(&game, 0, attacker, &capture, &plan),
        f64::NEG_INFINITY
    );
    let mut blocked = game.clone();
    let _ = ai.advanced_military_step(&mut blocked, 0, attacker, &plan);
    assert_eq!(
        blocked.cities[&target_city].owner, 1,
        "the army must not restart a forced capital recapture loop"
    );

    let mut supported = game;
    supported.cities.get_mut(&pressure_city).unwrap().owner = 0;
    assert_eq!(supported.player_city_ids(1).len(), 2);
    assert!(!AdvancedAi::should_defer_city_capture(
        &supported,
        0,
        target_city
    ));
    assert!(ai
        .tactical_attack_value(&supported, 0, attacker, &capture, &plan)
        .is_finite());
    assert!(ai.advanced_military_step(&mut supported, 0, attacker, &plan));
    assert_eq!(supported.cities[&target_city].owner, 0);
}

#[test]
fn culture_production_trains_one_archaeologist_for_available_artifact_slots() {
    let mut game = Game::new(2, 24, 16, 7_100, 1_500, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    clear_barbarian_fixture(&mut game);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    let site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("plains");
    tile.feature = None;
    tile.resource = Some(crate::name!("antiquity_site"));
    tile.improvement = None;
    tile.district = None;
    tile.wonder = None;
    let archaeologist_item = Item::Unit {
        unit: crate::name!("archaeologist"),
    };
    assert!(game.can_produce(0, city, &archaeologist_item));

    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.advanced_production(&mut game, 0, &plan, false);
    assert!(
        matches!(
            game.cities[&city].queue.first(),
            Some(Item::Unit { unit }) if unit == "archaeologist"
        ),
        "queued {:?}",
        game.cities[&city].queue.first()
    );

    game.cities.get_mut(&city).unwrap().queue.clear();
    game.spawn_test_unit("archaeologist", 0, game.cities[&city].pos);
    ai.advanced_production(&mut game, 0, &plan, false);
    assert!(!matches!(
        game.cities[&city].queue.first(),
        Some(Item::Unit { unit }) if unit == "archaeologist"
    ));
}

#[test]
fn district_project_search_extends_only_concrete_great_person_races() {
    let mut game = Game::new(2, 24, 16, 7_103, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let campus = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    game.players[0].techs.insert(crate::name!("writing"));

    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    let library = Item::Building {
        building: crate::name!("library"),
    };
    assert!(game.can_produce(0, city, &project));
    assert!(game.can_produce(0, city, &library));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let counts = ai.counts(&game, 0);
    let undeveloped = ai.production_value(&game, 0, city, &project, &plan, &counts);
    let first_building = ai.production_value(&game, 0, city, &library, &plan, &counts);
    assert!(
        first_building > undeveloped,
        "the first Campus building must precede a quiet project: {first_building} <= {undeveloped}"
    );

    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    let far = ai.production_value(&game, 0, city, &project, &plan, &counts);
    game.retired_great_people.insert("aryabhata".to_string());
    assert_eq!(
        game.current_great_person("scientist").map(|(id, _)| id),
        Some("euclid")
    );
    let award = game.project_completion_gpp_awards(0, city, "campus_research_grants")["scientist"];
    let cost = game.gp_cost(0, "scientist");
    game.players[0]
        .gpp
        .insert("scientist".to_string(), cost - award);
    game.players[1]
        .gpp
        .insert("scientist".to_string(), cost - award * 0.5);
    let forcing = ai.production_value(&game, 0, city, &project, &plan, &counts);
    assert!(
            forcing > far + 100.0,
            "a project that claims and overtakes in the live race must receive an extension: {forcing} <= {far}"
        );

    // A host-named Scientist overrides CIVVIS's local roster. Mary Leakey is
    // valuable to an artifact game, not this Science plan; Carl Sagan is a
    // direct late Space Race payoff. The project must distinguish the actual
    // offer instead of treating both as the generic Science class.
    game.players[0]
        .live_great_person_offer_individuals
        .insert("scientist".to_string(), "mary_leakey".to_string());
    let artifact_scientist = ai.production_value(&game, 0, city, &project, &plan, &counts);
    game.players[0]
        .live_great_person_offer_individuals
        .insert("scientist".to_string(), "carl_sagan".to_string());
    let space_race_scientist = ai.production_value(&game, 0, city, &project, &plan, &counts);
    assert!(
        space_race_scientist > artifact_scientist + 200.0,
        "the current named offer, not its class, must decide whether a Science project wins a GPP race: {space_race_scientist} <= {artifact_scientist}"
    );
    game.players[0].live_great_person_offer_individuals.clear();

    // The live class alone is not enough: a Campus project can be racing
    // for Hildegard of Bingen while Firaxis requires a Holy Site. The
    // mirror's named-offer blocker must remove the race tempo rather than
    // letting a generic Scientist valuation monopolize production.
    game.players[0]
            .live_great_person_offer_blockers
            .insert(
                "scientist".to_string(),
                "the live GREAT_PERSON_INDIVIDUAL_HILDEGARD_OF_BINGEN offer requires an active DISTRICT_HOLY_SITE".to_string(),
            );
    let blocked_offer = ai.production_value(&game, 0, city, &project, &plan, &counts);
    assert!(
            blocked_offer < far,
            "an unusable live offer keeps ordinary yields only, not the GPP race: {blocked_offer} >= {far}"
        );
    game.players[0].live_great_person_offer_blockers.clear();

    game.active_congress_effects
        .push(crate::game::CongressEffect {
            resolution: "patronage".to_string(),
            outcome: "B".to_string(),
            target: "scientist".to_string(),
            expires: game.turn + 30,
        });
    let disabled = ai.production_value(&game, 0, city, &project, &plan, &counts);
    assert!(
        disabled < far,
        "a Congress-disabled class must not retain Great Person race value: {disabled} >= {far}"
    );
}

#[test]
fn opening_gpp_projects_wait_except_for_prophets_and_exceptional_scientists() {
    let mut game = Game::new(2, 24, 16, 7_105, 200, 0);
    game.game_speed = crate::setup::GameSpeed::Online;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    install_ai_test_district(&mut game, city, "campus");
    install_ai_test_district(&mut game, city, "holy_site");
    game.cities.get_mut(&city).unwrap().buildings =
        vec![crate::name!("library"), crate::name!("shrine")];
    game.players[0]
        .techs
        .extend([crate::name!("writing"), crate::name!("astrology")]);
    game.turn = 51;
    assert!(
        game.turn < game.standard_duration(EARLY_PROJECT_RESTRAINT_STANDARD_TURNS),
        "the fixture must cover the turn-51 Online opening"
    );

    let science_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let religion_plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        ..science_plan.clone()
    };
    let ordinary = AdvancedAi::new();
    let mut restrained = AdvancedAi::new();
    restrained.enable_early_project_restraint();

    let ordinary_science =
        ordinary.district_project_value(&game, 0, city, "campus_research_grants", &science_plan);
    let restrained_science =
        restrained.district_project_value(&game, 0, city, "campus_research_grants", &science_plan);
    assert!(ordinary_science > EARLY_GPP_PROJECT_FALLBACK_CAP);
    assert_eq!(restrained_science, EARLY_GPP_PROJECT_FALLBACK_CAP);

    let prophet =
        restrained.district_project_value(&game, 0, city, "holy_site_prayers", &religion_plan);
    assert!(
        prophet > EARLY_GPP_PROJECT_FALLBACK_CAP,
        "an open Prophet race must remain worth its production: {prophet}"
    );

    let award = game.project_completion_gpp_awards(0, city, "campus_research_grants")["scientist"];
    assert_eq!(
        game.current_great_person("scientist").map(|(id, _)| id),
        Some("aryabhata"),
        "the fixture's current early Scientist must be the three-boost prize"
    );
    let cost = game.gp_cost(0, "scientist");
    assert!(
        cost > award,
        "one project must be a clutch, not a finished race"
    );
    game.players[0]
        .gpp
        .insert("scientist".to_string(), cost - award);
    let exceptional_clutch =
        restrained.district_project_value(&game, 0, city, "campus_research_grants", &science_plan);
    assert!(
        exceptional_clutch > EARLY_GPP_PROJECT_FALLBACK_CAP,
        "a one-project claim on an exceptional Scientist must escape the opening cap"
    );

    game.retired_great_people.insert("aryabhata".to_string());
    assert_eq!(
        game.current_great_person("scientist").map(|(id, _)| id),
        Some("euclid"),
        "the comparison Scientist supplies only two boosts"
    );
    let euclid_cost = game.gp_cost(0, "scientist");
    assert!(euclid_cost > award);
    game.players[0]
        .gpp
        .insert("scientist".to_string(), euclid_cost - award);
    let ordinary_clutch =
        restrained.district_project_value(&game, 0, city, "campus_research_grants", &science_plan);
    assert_eq!(ordinary_clutch, EARLY_GPP_PROJECT_FALLBACK_CAP);

    game.players[0].gpp.insert("scientist".to_string(), 0.0);
    game.turn = game.standard_duration(EARLY_PROJECT_RESTRAINT_STANDARD_TURNS);
    let after_opening =
        restrained.district_project_value(&game, 0, city, "campus_research_grants", &science_plan);
    let stock_after_opening =
        ordinary.district_project_value(&game, 0, city, "campus_research_grants", &science_plan);
    assert_eq!(after_opening, stock_after_opening);
}

#[test]
fn bread_and_circuses_value_tracks_real_loyalty_need() {
    let mut game = Game::new(1, 20, 14, 7_105, 160, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let district = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&district).unwrap().district =
        Some(crate::name!("entertainment_complex"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("entertainment_complex"), district);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::new();
    let safe = ai.district_project_value(&game, 0, city, "bread_and_circuses", &plan);
    game.cities.get_mut(&city).unwrap().loyalty = 50.0;
    let pressured = ai.district_project_value(&game, 0, city, "bread_and_circuses", &plan);
    assert!(
        pressured > safe + 700.0,
        "loyalty recovery must transform Bread and Circuses from quiet to forcing"
    );
}

#[test]
fn great_person_patronage_buys_close_strategy_races_without_spending_the_reserve() {
    let mut game = Game::new(2, 24, 16, 7_102, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let campus = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    let cost = game.gp_cost(0, "scientist");
    game.players[0]
        .gpp
        .insert("scientist".to_string(), cost - 5.0);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    game.players[0].gold = 250.0;
    ai.advanced_great_people(&mut game, 0, GrandStrategy::Science);
    assert_eq!(
        game.players[0]
            .gp_claimed
            .get("scientist")
            .copied()
            .unwrap_or(0),
        0
    );

    game.players[0].gold = 500.0;
    ai.advanced_great_people(&mut game, 0, GrandStrategy::Science);
    assert_eq!(game.players[0].gp_claimed["scientist"], 1);
    assert_eq!(game.players[0].gold, 225.0);
}

#[test]
fn faith_spending_buys_the_victory_aligned_worship_building() {
    let mut game = Game::new(2, 24, 16, 7_103, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let holy_site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&holy_site).unwrap().district = Some(crate::name!("holy_site"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("holy_site"), holy_site);
    game.cities.get_mut(&city).unwrap().buildings =
        vec![crate::name!("shrine"), crate::name!("temple")];
    game.players[0].religion = Some("Scholastic Faith".to_string());
    game.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into(), "wat".into()];
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("Scholastic Faith".to_string(), 1_000.0);
    game.players[0].faith = 1_000.0;

    AdvancedAi::targeting(VictoryTarget::Science).faith_building_spending(
        &mut game,
        0,
        GrandStrategy::Science,
    );
    assert!(game.cities[&city].buildings.contains(&crate::name!("wat")));
    assert!(game.players[0].faith < 1_000.0);
}

/// `founder_temple`: a founder outside the Religion lane claims an idle Holy
/// Site city for the Shrine, and under pressure preempts the queue.
#[test]
fn a_founder_outside_the_religion_lane_gets_its_shrine_and_temple_only_with_the_gene() {
    let mut game = Game::new_full(2, 30, 18, 7_117, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    install_ai_test_district(&mut game, home, "holy_site");
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].holy_city = Some(home);
    game.cities.get_mut(&home).unwrap().queue.clear();

    let mut control = game.clone();
    AdvancedAi::new().founder_temple(&mut control, 0);
    assert!(
        control.cities[&home].queue.is_empty(),
        "off: the idle city is left alone"
    );

    let mut treated = game.clone();
    let mut on = AdvancedAi::new();
    on.enable_founder_temple();
    on.founder_temple(&mut treated, 0);
    assert!(
        matches!(treated.cities[&home].queue.first(), Some(Item::Building { building }) if building == "shrine"),
        "on: the idle Holy Site city starts its Shrine, got {:?}",
        treated.cities[&home].queue
    );
    // A city with a Temple anywhere: inert.
    let mut done = game.clone();
    done.cities.get_mut(&home).unwrap().buildings =
        vec![crate::name!("shrine"), crate::name!("temple")];
    on.founder_temple(&mut done, 0);
    assert!(
        done.cities[&home].queue.is_empty(),
        "a Temple anywhere ends the gene's work"
    );
}

#[test]
fn surplus_faith_keeps_a_founded_secondary_campaign_in_motion() {
    let mut game = Game::new_full(2, 30, 18, 7_115, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    let target = game.player_city_ids(1)[0];
    install_ai_test_district(&mut game, home, "holy_site");
    game.cities.get_mut(&home).unwrap().buildings =
        vec![crate::name!("shrine"), crate::name!("temple")];
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Our Faith".to_string());
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Our Faith".to_string(), 1_000.0);
    game.cities
        .get_mut(&target)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 1_000.0);

    let mut ai = AdvancedAi::new();
    let reserve = game.game_speed.scale(1_200.0);
    game.players[0].faith = reserve;
    assert!(!ai.religious_offensive_posture(&game, 0, GrandStrategy::Science));

    // Two Apostles cost 400 + 430 = 830 Faith at Standard speed under
    // `COST_PROGRESSION_PREVIOUS_COPIES` (`Param1 = 15`), so 2,030 leaves
    // the 1,200 reserve intact after fielding both.
    game.players[0].faith = game.game_speed.scale(2_030.0);
    assert!(ai.religious_offensive_posture(&game, 0, GrandStrategy::Science));
    for _ in 0..3 {
        ai.religious_spending_with_reserve(&mut game, 0, true, reserve);
    }
    assert_eq!(
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "apostle")
            .count(),
        2
    );
    assert!(game.players[0].faith + f64::EPSILON >= reserve);

    // Saturate home, so the only thing left to convert is abroad.
    // A Missionary standing on its own capital can always spread there for
    // free, and whether that beats a march depends on how much pressure
    // the generated start happens to leave in the city.
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Our Faith".to_string(), 100_000.0);

    let missionary = game.spawn_test_unit("missionary", 0, game.cities[&home].pos);
    game.units.get_mut(&missionary).unwrap().religion = Some("Our Faith".to_string());
    game.players[0].faith = 0.0;
    let home_pos = game.cities[&home].pos;
    let offensive = ai.religious_offensive_posture(&game, 0, GrandStrategy::Science);
    assert!(
        offensive,
        "a charged field unit should sustain the campaign"
    );
    assert!(ai.advanced_missionary_step(&mut game, 0, missionary, offensive));
    // Leaving home is the claim: the unit is off the city tile and still
    // carries all three charges, so it marched instead of converting the
    // capital it was standing in. Straight-line distance is the wrong
    // measure of that — a hex route around a lake or a border can open
    // with a lateral step and still be the route — and which of those the
    // unit faces is decided by wherever the map put the two capitals.
    assert_ne!(
        game.units[&missionary].pos, home_pos,
        "the secondary Missionary should leave home"
    );
    assert_eq!(
        game.units[&missionary].charges, 3,
        "it should march, not spend a charge on its own capital"
    );
}

/// A Valletta suzerain's Faith buys city-centre buildings, and never the walls.
///
/// This asserted the opposite: that the spender bought `walls` for 80 Faith. The
/// shipped ruleset gives no wall tier a `PurchaseYield`, so Civilization VI
/// sells them for no currency at all, and the live seat had 99 such purchases
/// refused across the two runs where it held Valletta. The half of this test
/// that was always about the spender -- that it never reaches for Gold -- is
/// unchanged.
#[test]
fn faith_spending_never_buys_walls_and_ignores_gold_actions() {
    let mut game = Game::new_full(1, 30, 18, 7_107, 160, 1, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let valletta = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .unwrap()
        .id;
    game.players[valletta].civ = "Valletta".to_string();
    game.players[0].envoys = vec![(valletta, 3)];
    game.players[0].techs.insert(crate::name!("masonry"));
    game.players[0].faith = 200.0;
    game.players[0].gold = 10_000.0;

    AdvancedAi::targeting(VictoryTarget::Domination).faith_building_spending(
        &mut game,
        0,
        GrandStrategy::Conquest,
    );

    assert!(
        !game.cities[&city]
            .buildings
            .contains(&crate::name!("walls")),
        "the Faith spender must not buy a city defence the host will not sell"
    );
    assert_eq!(
        game.players[0].faith, 200.0,
        "no Faith spent on a refused item"
    );
    assert_eq!(
        game.players[0].gold, 10_000.0,
        "and the Gold reserve is untouched"
    );
}

#[test]
fn strategic_gold_purchase_buys_science_tempo_but_preserves_the_reserve() {
    let mut game = Game::new_full(1, 20, 14, 7_106, 160, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let campus = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("monument"), crate::name!("granary")]);
    game.players[0].techs.insert(crate::name!("writing"));
    game.spawn_test_unit("builder", 0, game.cities[&city].pos);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    game.players[0].gold = 500.0;
    assert!(!ai.advanced_gold_spending(&mut game, 0, &plan));
    assert!(!game.cities[&city]
        .buildings
        .contains(&crate::name!("library")));

    game.players[0].gold = 1_000.0;
    assert!(ai.advanced_gold_spending(&mut game, 0, &plan));
    assert!(game.cities[&city]
        .buildings
        .contains(&crate::name!("library")));
    assert!(game.players[0].gold >= 300.0);
}

#[test]
fn live_gold_purchase_falls_back_to_a_defender_when_walls_are_not_buyable() {
    // Civ VI lets this bleeding city queue Ancient Walls, but its live Gold
    // menu contains military units and not Walls.  The previous emergency
    // path selected the queue answer, found no matching BuyBuilding action,
    // and spent nothing while the city fell.  An immediate local defender is
    // the only purchasable rescue in that position.
    let (mut game, city, home) = empire_with_a_capital(71_120);
    let city_pos = game.cities[&city].pos;
    game.players[0].techs.insert(crate::name!("masonry"));
    game.cities.get_mut(&city).expect("capital exists").hp = 29;
    let attackers: Vec<Pos> = game
        .wdisk(home, 2)
        .into_iter()
        .filter(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(*position).is_empty()
        })
        .take(2)
        .collect();
    assert_eq!(attackers.len(), 2, "fixture needs two visible besiegers");
    for position in attackers {
        game.spawn_test_unit("warrior", 1, position);
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    game.players[0].gold = 1_000.0;

    let preferred = live
        .base
        .besieged_city_item(&game, 0, city)
        .expect("the bleeding unwalled city should queue Walls");
    assert_eq!(
        preferred,
        Item::Building {
            building: crate::name!("walls")
        }
    );
    assert!(
        !live.legal_purchase_actions(&game, 0).iter().any(|action| {
            matches!(action,
                Action::BuyBuilding { city: action_city, building, currency }
                    if *action_city == city && building == &crate::name!("walls")
                        && currency == "gold")
        }),
        "Ancient Walls are buildable here but not an immediate Gold purchase"
    );

    let before_units = game.player_unit_ids(0).len();
    assert!(
        live.emergency_city_defense_purchase(&mut game, 0, &plan),
        "an unbuyable wall must fall through to a purchasable local defender"
    );
    let bought = game.player_unit_ids(0);
    assert_eq!(bought.len(), before_units + 1);
    let defender = &game.units[&bought[bought.len() - 1]];
    let spec = &game.rules.units[defender.kind];
    assert_eq!(
        defender.pos, city_pos,
        "the rescuer must appear in the city"
    );
    assert!(
        spec.class == "military" && spec.is_melee_capable() && !spec.siege,
        "the fallback must be a local land defender"
    );
}

#[test]
fn live_gold_purchase_spends_through_the_reserve_to_save_a_besieged_city() {
    // At t136 of the live Rome siege, the capital had 29 of 200 city HP
    // left, a Pike and Shot nine turns from completion, and enough Gold
    // for a defender. The generic purchase scorer instead bought a
    // Builder. Make the normal Science reserve larger than the defender's
    // entire cost: only the live emergency may spend this treasury.
    let (mut game, city, home) = empire_with_a_capital(71_121);
    let city_pos = game.cities[&city].pos;
    let state = game.cities.get_mut(&city).expect("capital exists");
    state.buildings.push(crate::name!("walls"));
    state.wall_hp = 100;
    state.hp = 29;
    let attackers: Vec<Pos> = game
        .wdisk(home, 2)
        .into_iter()
        .filter(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(*position).is_empty()
        })
        .take(2)
        .collect();
    assert_eq!(attackers.len(), 2, "fixture needs two visible besiegers");
    for position in attackers {
        game.spawn_test_unit("warrior", 1, position);
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut live = AdvancedAi::new();
    live.enable_garrison_under_fire();
    game.players[0].gold = 1_000.0;
    let defence = live
        .base
        .besieged_city_item(&game, 0, city)
        .expect("the bleeding walled city needs a local defender");
    let Item::Unit { unit: wanted } = defence else {
        panic!("walls already stand, so the live doctrine must ask for a defender");
    };
    let action = live
        .legal_purchase_actions(&game, 0)
        .into_iter()
        .find(|action| match action {
            Action::Buy {
                city: action_city,
                unit,
                formation,
                currency,
            } => *action_city == city && unit == &wanted && *formation == 0 && currency == "gold",
            _ => false,
        })
        .expect("the local defender has a Gold purchase action");
    let mut quote = game.clone();
    let before_quote = quote.players[0].gold;
    quote.apply(0, &action).expect("the defender quote applies");
    let cost = before_quote - quote.players[0].gold;
    assert!(
        cost > 0.0 && cost < 300.0,
        "fixture must sit below reserve: {cost}"
    );
    game.players[0].gold = cost;

    let stock = AdvancedAi::new();
    let mut stock_game = game.clone();
    assert!(
        !stock.emergency_city_defense_purchase(&mut stock_game, 0, &plan),
        "the frozen/default controller must leave the live emergency gate off"
    );
    assert_eq!(stock_game.players[0].gold, cost);

    assert!(live.advanced_gold_spending(&mut game, 0, &plan));
    let purchased = game.player_unit_ids(0);
    assert_eq!(
        purchased.len(),
        1,
        "the emergency spends one action, not a Builder"
    );
    let unit = &game.units[&purchased[0]];
    let spec = &game.rules.units[unit.kind];
    assert_eq!(unit.kind, wanted);
    assert_eq!(
        unit.pos, city_pos,
        "the defender appears in the city it saves"
    );
    assert!(
        spec.class == "military" && spec.is_melee_capable() && !spec.siege,
        "the emergency must buy a local land defender, not civilian infrastructure"
    );
    assert_eq!(
        game.players[0].gold, 0.0,
        "saving the city outranks the reserve"
    );
}

/// ⚠ THE POINT OF THIS TEST IS THAT THE ARM IS NOT A NO-OP.
///
/// `limitanei` was slotted 0 times in 83 recorded live runs, and the reason
/// is that `strategic_policies` chooses from hardcoded per-strategy lists
/// that do not name it. An arm that adds it to those lists is worth
/// measuring only if the card actually reaches a slot — otherwise the A/B
/// compares control against control and reports a null for the wrong
/// reason.
///
/// So this asserts both directions: on with the flag, absent without it.
/// DIAGNOSTIC, not a guard: how often is a city actually GARRISONED, and
/// how often is its loyalty low enough for +2 to matter? `garrison_loyalty`
/// pays only inside a city holding a military unit, so a slotted card in an
/// ungarrisoned empire is worth exactly zero — a second way for the arm to
/// be a no-op that the slotting test does not cover.
#[test]
#[ignore]
fn diagnostic_how_often_is_a_city_garrisoned_and_under_loyalty_pressure() {
    let mut garrisoned = 0usize;
    let mut total = 0usize;
    let mut under_pressure = 0usize;
    let mut garrisoned_and_pressured = 0usize;
    for seed in 0..8u64 {
        let mut g = Game::new(4, 24, 16, 4000 + seed, 250, 0);
        let mut ais = AdvancedAi::fleet(&g);
        let mut last = g.turn;
        while g.turn < 200 && g.winner.is_none() {
            let pid = g.current;
            ais[pid].take_turn(&mut g, pid);
            if g.winner.is_none() && g.current == pid {
                let _ = g.apply(pid, &crate::game::Action::EndTurn);
            }
            if g.turn == last {
                continue;
            }
            last = g.turn;
            for cid in g.cities.keys().copied().collect::<Vec<_>>() {
                let city = &g.cities[&cid];
                let owner = city.owner;
                if g.players[owner].is_minor || g.players[owner].is_free_city {
                    continue;
                }
                let pos = city.pos;
                let held = g.unit_ids_at(pos).iter().any(|uid| {
                    g.units[uid].owner == owner
                        && g.rules.units[g.units[uid].kind].class == "military"
                });
                let low = g.cities[&cid].loyalty < 80.0;
                total += 1;
                if held {
                    garrisoned += 1;
                }
                if low {
                    under_pressure += 1;
                }
                if held && low {
                    garrisoned_and_pressured += 1;
                }
            }
        }
    }
    let pct = |n: usize| 100.0 * n as f64 / total.max(1) as f64;
    println!(
            "city-turns {total}  garrisoned {garrisoned} ({:.1}%)  loyalty<80 {under_pressure} ({:.1}%)  BOTH {garrisoned_and_pressured} ({:.1}%)",
            pct(garrisoned),
            pct(under_pressure),
            pct(garrisoned_and_pressured)
        );
}

#[test]
fn the_garrison_loyalty_arm_actually_slots_limitanei() {
    let build = |flag: bool| {
        let mut g = Game::new(2, 24, 16, 91, 200, 0);
        g.players[0].government = Some("chiefdom".to_string());
        g.players[0].civics.insert(crate::name!("early_empire"));
        let mut ai = AdvancedAi::new();
        ai.garrison_loyalty_policy = flag;
        ai.strategic_policies(&mut g, 0, GrandStrategy::Expansion);
        g.players[0].policies.contains(&crate::name!("limitanei"))
    };

    assert!(
        build(true),
        "the arm exists to price `limitanei`; if the flag does not put the card \
             in a slot the A/B measures control against control"
    );
    assert!(
        !build(false),
        "control must keep today's behaviour — `limitanei` is slotted 0 times \
             in 83 live runs and the arm must be the only thing that changes that"
    );
}

#[test]
fn live_loyalty_alarm_prioritizes_praetorium_for_a_falling_governed_city() {
    // Arretium in civvis-20260831T093436Z was governed by Victor at t168,
    // stood at 80.75 Loyalty, and was losing 4.73438 per turn. That is an
    // imminent policy problem even though the old level-only alarm still
    // considered the city healthy.
    let (mut game, source, _) = island_colony_game();
    let city = game.city_at(source).expect("the fixture capital exists");
    game.turn = 10;
    game.players[0].government = Some("classical_republic".to_string());
    game.players[0].civics.extend([
        crate::name!("political_philosophy"),
        crate::name!("recorded_history"),
    ]);
    game.players[0].governors = vec![city];
    game.players[0].governor_roster.insert(
        "victor".to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    game.cities.get_mut(&city).unwrap().loyalty = 80.75;
    std::sync::Arc::make_mut(
        &mut std::sync::Arc::make_mut(&mut game.host).observed_city_loyalty_per_turn,
    )
    .insert(city, -4.73438);

    let frozen = AdvancedAi::new();
    assert!(!frozen.loyalty_policy_needed(&game, 0));
    frozen.strategic_policies(&mut game, 0, GrandStrategy::Science);
    assert!(!game.players[0]
        .policies
        .contains(&crate::name!("praetorium")));

    let mut live_game = game.clone();
    let mut live = AdvancedAi::new();
    live.base.loyalty_rate_alarm = true;
    assert!(live.loyalty_policy_needed(&live_game, 0));
    live.strategic_policies(&mut live_game, 0, GrandStrategy::Science);
    assert!(live_game.players[0]
        .policies
        .contains(&crate::name!("praetorium")));
}

#[test]
fn live_wartime_bankruptcy_slots_the_available_maintenance_discount() {
    let build = |live_war_economy: bool, treasury: f64, successor_unlocked: bool| {
        let mut game = Game::new(2, 24, 16, 79_098, 200, 0);
        game.players[0].government = Some("chiefdom".to_string());
        game.players[0]
            .civics
            .insert(crate::name!("state_workforce"));
        if successor_unlocked {
            game.players[0].civics.insert(crate::name!("mobilization"));
        }
        game.players[0]
            .policies
            .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
        game.players[0].gold = treasury;
        game.players[0].gold_per_turn = -6.0;
        game.at_war.insert((0, 1));
        game.at_war.insert((1, 0));

        let mut ai = AdvancedAi::new();
        if live_war_economy {
            ai.enable_war_economy();
        }
        ai.strategic_policies(&mut game, 0, GrandStrategy::Recovery);
        game.players[0].policies.clone()
    };

    // The frozen/ordinary controller and an empire with a full recovery
    // runway retain their existing military portfolio.
    assert!(!build(false, 0.0, false).contains(&crate::name!("conscription")));
    assert!(!build(true, 100.0, false).contains(&crate::name!("conscription")));

    let conscription = build(true, 0.0, false);
    assert!(conscription.contains(&crate::name!("conscription")));
    assert!(
        !conscription.contains(&crate::name!("discipline")),
        "the maintenance discount must take the one military slot"
    );

    // When the successor is unlocked it retires Conscription. The same
    // intervention therefore takes the stronger two-Gold relief rather
    // than silently doing nothing in the later eras.
    let levee = build(true, 0.0, true);
    assert!(levee.contains(&crate::name!("levee_en_masse")));
    assert!(!levee.contains(&crate::name!("conscription")));
}

#[test]
fn live_staged_conquest_preserves_maintenance_runway_before_declaration() {
    let build = |live_war_economy: bool, target_player: Option<usize>| {
        let mut game = Game::new(2, 24, 16, 79_101, 200, 0);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.apply(0, &Action::FoundCity { unit: settler })
            .expect("found city");
        game.players[0].government = Some("chiefdom".to_string());
        game.players[0].civics.extend([
            crate::name!("state_workforce"),
            crate::name!("mobilization"),
            crate::name!("scorched_earth"),
        ]);
        game.players[0]
            .policies
            .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
        // The live counter-leader board reached 85 Gold at -59/turn before
        // it declared. This is below the one-city 125-Gold recovery
        // runway, but not yet a zero treasury.
        game.players[0].gold = 85.0;
        game.players[0].gold_per_turn = -59.0;
        assert!(
            !game.is_at_war(0, 1),
            "the regression must exercise staging, not the existing wartime path"
        );

        let mut ai = AdvancedAi::new();
        if live_war_economy {
            ai.enable_war_economy();
        }
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player,
            target_city: None,
            threatened_city: None,
            desired_cities: 1,
            assessed_turn: game.turn,
            rush: false,
        });
        ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
        game.players[0].policies.clone()
    };

    let frozen = build(false, Some(1));
    let untargeted = build(true, None);
    let staged = build(true, Some(1));
    for (label, policies) in [("frozen", &frozen), ("untargeted", &untargeted)] {
        assert!(
            policies.contains(&crate::name!("total_war")),
            "{label} controller must retain the earlier Conquest military card: {policies:?}"
        );
        assert!(
            !policies.contains(&crate::name!("levee_en_masse")),
            "{label} controller must not preemptively take the maintenance card: {policies:?}"
        );
    }
    assert!(
            staged.contains(&crate::name!("levee_en_masse")),
            "a named counter-leader campaign must preserve its recovery runway before it declares: {staged:?}"
        );
    assert!(
        !staged.contains(&crate::name!("total_war")),
        "the maintenance intervention must actually take the contested military slot: {staged:?}"
    );
}

#[test]
fn science_bankruptcy_banks_a_spy_queue_and_preserves_victory_and_defence() {
    let (mut g, city, home) = empire_with_a_capital(79_103);
    g.at_war.clear();
    found_nearby_test_city(&mut g, 0, home);
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -18.0;
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    g.cities.get_mut(&city).unwrap().queue = vec![spy];
    g.cities.get_mut(&city).unwrap().production = 12.0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_war_economy();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
        rush: false,
    };
    ai.advanced_production(&mut g, 0, &plan, false);
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("trader")
        })
    );
    assert_eq!(
        g.cities[&city].production_progress.get("unit:spy"),
        Some(&12.0)
    );
    g.at_war.insert((0, 1));
    let counts = ai.counts(&g, 0);
    assert!(!ai.live_war_economy_requires_recovery(&g, 0, &counts));
    assert_eq!(
        ai.production_value(
            &g,
            0,
            city,
            &Item::Unit {
                unit: crate::name!("spy")
            },
            &plan,
            &counts
        ),
        -10_000.0
    );
    for item in [
        Item::Unit {
            unit: crate::name!("archer"),
        },
        Item::Building {
            building: crate::name!("market"),
        },
        Item::Project {
            project: crate::name!("launch_earth_satellite"),
        },
    ] {
        assert!(
            !ai.science_recovery_preempts(&g, &item),
            "preserve {item:?}"
        );
    }
}

/// See `colonization_earns_its_slot_2`: a queued Builder no longer holds the
/// one early economic slot for Ilkum when Urban Planning out-produces it.
#[test]
fn colonization_earns_its_slot_2_weighs_the_builder_cards_too() {
    let setup = |version: u8| {
        let (mut game, city, _) = empire_with_a_capital(79_141);
        game.cities.get_mut(&city).unwrap().pop = 3;
        game.players[0].government = Some("chiefdom".to_string());
        game.players[0].civics.extend([
            crate::name!("code_of_laws"),
            crate::name!("early_empire"),
            crate::name!("craftsmanship"),
        ]);
        game.players[0]
            .policies
            .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
        game.apply(
            0,
            &Action::Produce {
                city,
                item: Item::Unit {
                    unit: crate::name!("builder"),
                },
            },
        )
        .expect("the capital can build a Builder");
        // A second city, not building a Builder: Urban Planning's +1 in
        // each of two cities outweighs Ilkum's +30% on one capital.
        let center = game.cities[&city].pos;
        let site = game
            .map
            .tiles
            .iter()
            .find(|(pos, tile)| {
                game.wdist(center, **pos) == 4
                    && !game.rules.terrains[&tile.terrain].water
                    && tile.terrain != "mountain"
                    && tile.owner_city.is_none()
            })
            .map(|(pos, _)| *pos)
            .expect("the fixture has room for a second city");
        game.found_city_for(0, site, None);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_wide_map_capacity();
        if version == 1 {
            ai.enable_colonization_earns_its_slot();
        } else {
            ai.enable_colonization_earns_its_slot_2();
        }
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 1,
            assessed_turn: game.turn,
            rush: false,
        });
        ai.strategic_policies(&mut game, 0, GrandStrategy::Science);
        game
    };
    let first = setup(1);
    assert!(
        first.players[0].policies.contains(&crate::name!("ilkum")),
        "version 1 commits the slot to Ilkum for the queued Builder"
    );
    let second = setup(2);
    assert!(
        second.players[0]
            .policies
            .contains(&crate::name!("urban_planning")),
        "version 2 keeps Urban Planning over Ilkum on one Builder in two cities"
    );
    assert!(!second.players[0].policies.contains(&crate::name!("ilkum")));
}

/// See `colonization_earns_its_slot`: with no Settler in production, the
/// one early economic slot stays with Urban Planning even while the city
/// plan is short; a queued Settler still takes it for Colonization.
#[test]
fn colonization_earns_its_slot_only_while_a_settler_is_building() {
    let setup = |settler: bool| {
        let (mut game, city, _) = empire_with_a_capital(79_099);
        game.cities.get_mut(&city).unwrap().pop = 3;
        game.players[0].government = Some("chiefdom".to_string());
        game.players[0]
            .civics
            .extend([crate::name!("code_of_laws"), crate::name!("early_empire")]);
        game.players[0]
            .policies
            .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
        let unit = if settler { "settler" } else { "warrior" };
        game.apply(
            0,
            &Action::Produce {
                city,
                item: Item::Unit {
                    unit: Name::new(unit),
                },
            },
        )
        .expect("the capital can build the unit");
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_wide_map_capacity();
        ai.enable_colonization_earns_its_slot();
        ai.plan = Some(StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: PRODUCTION_CITY_TARGET_FLOOR,
            assessed_turn: game.turn,
            rush: false,
        });
        ai.strategic_policies(&mut game, 0, GrandStrategy::Science);
        game
    };
    let idle = setup(false);
    assert!(
        idle.players[0]
            .policies
            .contains(&crate::name!("urban_planning")),
        "no Settler in production leaves the slot to Urban Planning"
    );
    assert!(!idle.players[0]
        .policies
        .contains(&crate::name!("colonization")));
    let building = setup(true);
    assert!(
        building.players[0]
            .policies
            .contains(&crate::name!("colonization")),
        "a Settler in production still takes the slot"
    );
}

#[test]
fn live_policy_timing_slots_colonization_while_the_city_plan_is_short() {
    let (mut game, city, _) = empire_with_a_capital(79_099);
    game.cities.get_mut(&city).unwrap().pop = 3;
    game.players[0].government = Some("chiefdom".to_string());
    game.players[0]
        .civics
        .extend([crate::name!("code_of_laws"), crate::name!("early_empire")]);
    game.players[0]
        .policies
        .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
    game.apply(
        0,
        &Action::Produce {
            city,
            item: Item::Unit {
                unit: crate::name!("settler"),
            },
        },
    )
    .expect("the capital can build the timed Settler");
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_wide_map_capacity();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: PRODUCTION_CITY_TARGET_FLOOR,
        assessed_turn: game.turn,
        rush: false,
    });

    ai.strategic_policies(&mut game, 0, GrandStrategy::Science);

    assert!(game.players[0]
        .policies
        .contains(&crate::name!("colonization")));
    assert!(
        !game.players[0]
            .policies
            .contains(&crate::name!("urban_planning")),
        "the Settler multiplier owns the one early economic slot while expansion is active"
    );
}

#[test]
fn explicit_targets_replace_early_cards_with_victory_policies() {
    let mut culture = Game::new(2, 24, 16, 78, 200, 0);
    culture.players[0].government = Some("chiefdom".to_string());
    culture.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    culture.players[0]
        .policies
        .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
    AdvancedAi::targeting(VictoryTarget::Culture).strategic_policies(
        &mut culture,
        0,
        GrandStrategy::Expansion,
    );
    assert!(culture.players[0]
        .policies
        .contains(&crate::name!("heritage_tourism")));
    assert!(culture.players[0]
        .policies
        .contains(&crate::name!("discipline")));
    assert!(!culture.players[0]
        .policies
        .contains(&crate::name!("urban_planning")));

    let mut science = Game::new(2, 24, 16, 79, 200, 0);
    science.players[0].government = Some("chiefdom".to_string());
    science.players[0].civics.insert(crate::name!("space_race"));
    science.players[0]
        .policies
        .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
    AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
        &mut science,
        0,
        GrandStrategy::Expansion,
    );
    assert!(science.players[0]
        .policies
        .contains(&crate::name!("integrated_space_cell")));
    assert!(science.players[0]
        .policies
        .contains(&crate::name!("urban_planning")));
    assert!(!science.players[0]
        .policies
        .contains(&crate::name!("discipline")));

    let mut reactive = culture.clone();
    reactive.players[0].policies.clear();
    reactive.players[0]
        .policies
        .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
    AdvancedAi::new().strategic_policies(&mut reactive, 0, GrandStrategy::Culture);
    assert!(reactive.players[0]
        .policies
        .contains(&crate::name!("heritage_tourism")));
}

#[test]
fn future_policy_reassessment_replaces_ancient_fillers() {
    let mut game = Game::new(2, 24, 16, 79_100, 250, 0);
    // Give the future Science portfolio a reason to want Rationalism.
    let cid = game.found_city_for(0, (6, 8), None);
    install_ai_test_district(&mut game, cid, "campus");
    let city = game.cities.get_mut(&cid).unwrap();
    city.pop = 15;
    city.buildings.push(crate::name!("library"));
    game.board_written();
    assert!(game.city_qualifies_for_rationalism(&game.cities[&cid]));
    let civics: Vec<Name> = game.rules.civics.keys().cloned().collect();
    game.players[0].civics.extend(civics);
    game.players[0].government = Some("synthetic_technocracy".to_string());
    let ancient = [
        "discipline",
        "agoge",
        "bastions",
        "retainers",
        "urban_planning",
        "god_king",
        "ilkum",
        "colonization",
        "insulae",
        "charismatic_leader",
    ];
    game.players[0]
        .policies
        .extend(ancient.iter().map(|card| Name::new(card)));

    AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
        &mut game,
        0,
        GrandStrategy::Science,
    );

    assert!(game.players[0]
        .policies
        .contains(&crate::name!("integrated_space_cell")));
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("future_victory_science")));
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("five_year_plan")));
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("rationalism")));
    assert!(ancient
        .iter()
        .all(|card| !game.players[0].policies.contains(&Name::new(card))));
}

#[test]
fn policy_reassessment_only_executes_swaps_that_can_fit() {
    let install = |game: &mut Game, government: &str, policies: &[&str]| {
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        game.players[0].government = Some(government.to_string());
        game.players[0].policies = policies.iter().map(|card| Name::new(card)).collect();
    };

    // Fascism plus Big Ben seats six Military cards by spending both
    // wildcard slots, two Economic cards, and one Diplomatic card. The
    // remaining Conquest card is Diplomatic, so removing Rationalism
    // cannot make Gunboat Diplomacy fit: the free Economic slot does not
    // relieve either Military overflow slot. Probing that impossible swap
    // used to emit an Unslot/Slot pair which restored the exact same state.
    let mut blocked = Game::new(2, 24, 16, 79_102, 250, 0);
    install(
        &mut blocked,
        "fascism",
        &[
            "lightning_warfare",
            "total_war",
            "propaganda",
            "levee_en_masse",
            "force_modernization",
            "logistics",
            "five_year_plan",
            "rationalism",
            "cryptography",
        ],
    );
    let city = blocked.player_city_ids(0)[0];
    let position = blocked.cities[&city].pos;
    blocked
        .cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("big_ben"), position);
    blocked.players[0]
        .civics
        .extend([crate::name!("ideology"), crate::name!("the_enlightenment")]);
    let policies_before = blocked.players[0].policies.clone();
    let log_before = blocked.log.len();

    AdvancedAi::new().strategic_policies(&mut blocked, 0, GrandStrategy::Conquest);

    assert_eq!(blocked.players[0].policies, policies_before);
    assert_eq!(
        blocked
            .log
            .since(log_before)
            .filter(|(_, action)| matches!(
                action,
                Action::SlotPolicy { .. } | Action::UnslotPolicy { .. }
            ))
            .count(),
        0,
        "an impossible replacement must not be executed and undone"
    );

    // A different typed card can still be the right replacement. Here an
    // extra Economic card occupies Autocracy's wildcard slot. Removing it
    // frees that wildcard for Logistics, so the exact set-fit check must
    // allow the cross-type Rationalism -> Logistics swap.
    let mut valid = Game::new(2, 24, 16, 79_103, 250, 0);
    install(
        &mut valid,
        "autocracy",
        &[
            "lightning_warfare",
            "five_year_plan",
            "rationalism",
            "cryptography",
        ],
    );
    valid.players[0].civics.extend([
        crate::name!("ideology"),
        crate::name!("mercantilism"),
        crate::name!("the_enlightenment"),
    ]);
    let log_before = valid.log.len();

    AdvancedAi::new().strategic_policies(&mut valid, 0, GrandStrategy::Conquest);

    assert!(valid.players[0]
        .policies
        .contains(&crate::name!("logistics")));
    assert!(!valid.players[0]
        .policies
        .contains(&crate::name!("rationalism")));
    assert_eq!(
        valid
            .log
            .since(log_before)
            .filter(|(_, action)| matches!(
                action,
                Action::SlotPolicy { .. } | Action::UnslotPolicy { .. }
            ))
            .count(),
        2,
        "one valid replacement is one Unslot followed by one Slot"
    );
}

#[test]
fn dark_age_policies_follow_strategy_without_retired_cards() {
    let mut game = Game::new(2, 24, 16, 79_101, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    install_ai_test_district(&mut game, city, "holy_site");
    game.world_era = 2;
    game.players[0].age = "dark".to_string();
    game.players[0].government = Some("classical_republic".to_string());

    AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
        &mut game,
        0,
        GrandStrategy::Science,
    );
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("monasticism")));

    game.players[0].policies.clear();
    game.players[0]
        .policies
        .insert(crate::name!("isolationism"));
    game.spawn_test_unit("settler", 0, game.cities[&city].pos);
    AdvancedAi::new().strategic_policies(&mut game, 0, GrandStrategy::Expansion);
    assert!(!game.players[0]
        .policies
        .contains(&crate::name!("isolationism")));

    game.players[0].policies.clear();
    game.at_war.insert((0, 1));
    AdvancedAi::new().strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(
        !game.rules.policies.contains_key("twilight_valor"),
        "Gathering Storm retires Twilight Valor"
    );
    assert!(!game.players[0]
        .policies
        .contains(&crate::name!("twilight_valor")));

    game.world_era = 8;
    AdvancedAi::new().strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(!game.players[0]
        .policies
        .contains(&crate::name!("twilight_valor")));
}

#[test]
fn culture_trade_routes_connect_unpressured_rivals_before_duplicating_links() {
    let mut game = Game::new_full(3, 18, 10, 79_001, 200, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let origin = game.player_city_ids(0)[0];
    let connected = game.player_city_ids(1)[0];
    let unconnected = game.player_city_ids(2)[0];
    game.routes.push(crate::game::TradeRoute {
        origin,
        dest: connected,
        owner: 0,
        ends: 30,
    });

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let connected_value = ai.trade_route_destination_value(
        &game,
        0,
        &game.cities[&connected],
        GrandStrategy::Expansion,
    );
    let unconnected_value = ai.trade_route_destination_value(
        &game,
        0,
        &game.cities[&unconnected],
        GrandStrategy::Expansion,
    );
    assert!(unconnected_value > connected_value);

    let science_ai = AdvancedAi::targeting(VictoryTarget::Science);
    let science_connected = science_ai.trade_route_destination_value(
        &game,
        0,
        &game.cities[&connected],
        GrandStrategy::Expansion,
    );
    let science_unconnected = science_ai.trade_route_destination_value(
        &game,
        0,
        &game.cities[&unconnected],
        GrandStrategy::Expansion,
    );
    assert!(
        unconnected_value - science_unconnected > connected_value - science_connected,
        "only the Culture objective should add the missing-rival pressure bonus"
    );
}

#[test]
fn advanced_trade_routes_value_named_great_person_destination_gold() {
    let mut game = Game::new_full(2, 20, 12, 79_004, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let destination = game.player_city_ids(1)[0];
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let value = |game: &Game| {
        ai.trade_route_destination_value(
            game,
            0,
            &game.cities[&destination],
            GrandStrategy::Expansion,
        )
    };
    let baseline = value(&game);

    game.cities
        .get_mut(&destination)
        .unwrap()
        .great_person_foreign_route_gold = 2.0;
    let city_bonus = value(&game);
    assert!(city_bonus > baseline);

    let resource_tile = game.cities[&destination]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&destination].pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&resource_tile).unwrap();
    tile.resource = Some(crate::name!("iron"));
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = false;
    game.players[0].counters.insert(
        "great_person:strategic_destination_trade_gold".to_string(),
        2,
    );
    assert!(value(&game) > city_bonus);
}

#[test]
fn advanced_traders_share_a_market_but_never_duplicate_a_city_pair() {
    let mut game = Game::new_full(1, 30, 18, 79_003, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let first = game.player_city_ids(0)[0];
    let first_pos = game.cities[&first].pos;
    let second = found_nearby_test_city(&mut game, 0, first_pos);
    let third = found_nearby_test_city(&mut game, 0, first_pos);
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.players[0]
        .counters
        .insert("great_person_trade_capacity".to_string(), 2);
    game.routes.push(crate::game::TradeRoute {
        origin: second,
        dest: first,
        owner: 0,
        ends: game.turn + 30,
    });
    // Lisbon and Porto both served Funchal at t111 of
    // civvis-t11-20261211T062319Z. Keep both choices in the menu for
    // the second decision so the stale offer has to be checked again.
    let offers = std::sync::Arc::make_mut(&mut game.observed_route_options);
    for (dest, amount) in [(first, 4.0), (second, 1.0)] {
        offers.insert(
            (third, dest),
            Yields {
                production: amount,
                ..Default::default()
            },
        );
    }
    let first_trader = game.spawn_test_unit("trader", 0, game.cities[&third].pos);
    assert!(AdvancedAi::new().advanced_trader_step(
        &mut game,
        0,
        first_trader,
        GrandStrategy::Expansion
    ));
    assert!(!game.units.contains_key(&first_trader));
    assert!(game
        .routes
        .iter()
        .any(|route| route.origin == third && route.dest == first));
    let trader = game.spawn_test_unit("trader", 0, game.cities[&third].pos);

    assert!(AdvancedAi::new().advanced_trader_step(&mut game, 0, trader, GrandStrategy::Expansion,));
    assert!(!game.units.contains_key(&trader));
    assert!(game
        .routes
        .iter()
        .any(|route| route.origin == third && route.dest == second));
}

#[test]
fn advanced_trader_relocates_to_a_city_with_a_legal_route() {
    let mut game = Game::new_full(1, 30, 18, 79_003, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let destination = game.player_city_ids(0)[0];
    let destination_pos = game.cities[&destination].pos;
    let current_city = found_nearby_test_city(&mut game, 0, destination_pos);
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.players[0]
        .counters
        .insert("great_person_trade_capacity".to_string(), 1);
    game.routes.push(crate::game::TradeRoute {
        origin: current_city,
        dest: destination,
        owner: 0,
        ends: game.turn + 30,
    });
    let start = game.cities[&current_city].pos;
    let target = game.cities[&destination].pos;
    let trader = game.spawn_test_unit("trader", 0, start);
    let before = game.wdist(start, target);

    assert!(AdvancedAi::new().advanced_trader_step(&mut game, 0, trader, GrandStrategy::Expansion,));
    assert!(game.units.contains_key(&trader));
    assert_ne!(game.units[&trader].pos, start);
    for _ in 0..20 {
        if game.units[&trader].pos == target {
            break;
        }
        game.units.get_mut(&trader).unwrap().moves_left = 4.0;
        assert!(AdvancedAi::new().advanced_trader_step(
            &mut game,
            0,
            trader,
            GrandStrategy::Expansion,
        ));
    }
    assert_eq!(game.units[&trader].pos, target);
    assert!(game.wdist(game.units[&trader].pos, target) < before);
}

fn remote_barbarian_trade_board() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 74, 46, 79_005, 200, 0, true);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("a starting Settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let safe = game.player_city_ids(0)[0];
    let safe_pos = game.cities[&safe].pos;
    let remote_pos = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| {
            tile.owner_city.is_none() && game.rules.is_passable(tile) && !game.rules.is_water(tile)
        })
        .map(|(position, _)| *position)
        .find(|position| {
            (10..=13).contains(&game.wdist(safe_pos, *position))
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, *position) >= 4)
        })
        .expect("room for a remote second city inside trade range");
    let remote = game.found_city_for(0, remote_pos, None);
    game.players[0].civics.insert(crate::name!("foreign_trade"));

    let barb = game.barb_pid.expect("a barbarian-seated test game");
    for unit in game.player_unit_ids(barb) {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    let camp =
        game.nbrs(remote_pos)
            .into_iter()
            .find(|position| {
                game.wdist(safe_pos, *position) > crate::ai::BARBARIAN_TRADE_RISK_RADIUS
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a camp tile beside only the remote city");
    game.barb_camps.insert(camp, game.turn + 1_000);
    game.map.tiles.get_mut(&camp).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    (game, safe, remote)
}

/// An isolated coastal hex two tiles from an inland city: a land Archer can
/// fire into it, but a melee ship cannot cross the intervening land to hit the
/// city or the shooter. That is the exact "farm it, do not mobilise for it"
/// shape the treatment owns.
fn harmless_naval_raider_board() -> (Game, u32, Pos, u32) {
    let mut game = Game::new_full(2, 30, 18, 79_006, 200, 0, true);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("a starting Settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let center = game.cities[&city].pos;
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let barb = game.barb_pid.expect("a barbarian seat");
    for unit in game.player_unit_ids(barb) {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();

    for position in game.wdisk(center, 3) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let sea = game
        .wdisk(center, 2)
        .into_iter()
        .find(|position| game.wdist(center, *position) == 2)
        .expect("a second-ring firing target");
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let raider = game.spawn_test_unit("galley", barb, sea);
    (game, city, sea, raider)
}

#[test]
fn naval_threat_triage_ignores_an_incapable_ship_but_keeps_the_xp_shot() {
    let (mut game, city, sea, raider) = harmless_naval_raider_board();
    let control = AdvancedAi::new();
    assert_eq!(BasicAi::barbarian_threat_pressure(&game, 0, city), 1);
    assert!(BasicAi::barbarian_local_alarm(&game, 0, city));
    assert_eq!(control.base.barbarian_defense_gap(&game, 0, city), 1);

    let mut treated = AdvancedAi::new();
    treated.enable_naval_threat_triage();
    assert_eq!(
        treated
            .base
            .barbarian_threat_pressure_for_controller(&game, 0, city),
        0,
        "a ship with no damaging next-turn target does not preempt production"
    );
    assert!(!treated
        .base
        .barbarian_local_alarm_for_controller(&game, 0, city));
    assert_eq!(treated.base.barbarian_defense_gap(&game, 0, city), 0);
    assert!(!treated.base.barbarian_presence_at_home_for_controller(
        &game,
        0,
        crate::ai::HOME_CAMP_RADIUS,
    ));
    let center = game.cities[&city].pos;
    let barracks = game
        .wdisk(center, 3)
        .into_iter()
        .find(|position| game.wdist(center, *position) == 3)
        .expect("a land barracks outside the city");
    let foot = game.spawn_test_unit("warrior", 0, barracks);
    let barb = game.barb_pid.unwrap();
    assert!(
        control
            .base
            .garrison_assignments(&game, 0, &[barb])
            .iter()
            .any(|(unit, _)| *unit == foot),
        "the untreated alarm recruits a land unit to garrison against the offshore hull"
    );
    assert!(
        treated
            .base
            .garrison_assignments(&game, 0, &[barb])
            .is_empty(),
        "triage creates no land recall for a ship that cannot hurt the city"
    );
    game.remove_unit(foot);

    let archer = game.spawn_test_unit("archer", 0, game.cities[&city].pos);
    assert!(treated.base.has_harmless_naval_xp_shot(&game, 0, archer));
    assert_eq!(
        treated
            .base
            .harmless_naval_xp_bonus(&game, 0, archer, sea, true),
        10.0
    );
    let before_hp = game.units[&raider].hp;
    let before_xp = game.units[&archer].xp;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    assert!(treated.advanced_military_step(&mut game, 0, archer, &plan));
    assert!(
        game.units
            .get(&raider)
            .is_none_or(|unit| unit.hp < before_hp),
        "the harmless hull remains a real combat target"
    );
    assert!(
        game.units[&archer].xp > before_xp,
        "the ranged unit earns experience from the safe shot"
    );

    assert!(!AdvancedAi::new().base.naval_threat_triage);
    assert!(!AdvancedAi::legacy().base.naval_threat_triage);
    let gene = crate::ai::gene("naval-threat-triage").expect("registered gene");
    assert!(gene.opt_in() && gene.screenable() && !gene.live());
}

#[test]
fn explicit_targets_choose_synergistic_secret_societies() {
    for (index, (target, expected)) in [
        (VictoryTarget::Science, "hermetic_order"),
        (VictoryTarget::Culture, "voidsingers"),
        (VictoryTarget::Religion, "voidsingers"),
        (VictoryTarget::Diplomacy, "owls_of_minerva"),
        (VictoryTarget::Domination, "owls_of_minerva"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut game = Game::new(2, 24, 16, 110 + index as u64, 80, 0);
        // Secret Societies is a New Frontier mode a lobby has to switch on.
        game.game_modes.insert("secret_societies".to_string());
        game.players[0].civics.insert(crate::name!("code_of_laws"));
        let ai = AdvancedAi::targeting(target);
        ai.advanced_secret_society(&mut game, 0, target.strategy());
        assert_eq!(game.players[0].secret_society.as_deref(), Some(expected));
    }
}

#[test]
fn culture_strategy_treats_tourism_as_a_builder_yield() {
    let mut g = Game::new(2, 24, 16, 73, 80, 0);
    let pos = *g.map.tiles.keys().next().unwrap();
    for neighbor in g.nbrs(pos) {
        let tile = g.map.tiles.get_mut(&neighbor).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.district = None;
        tile.wonder = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    assert!(g.tile_appeal(pos) >= 4);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);

    let resort = ai.improvement_value(&g, 0, pos, "seaside_resort", GrandStrategy::Culture);
    let farm = ai.improvement_value(&g, 0, pos, "farm", GrandStrategy::Culture);

    assert!(resort > farm + 100.0, "resort={resort}, farm={farm}");
}

#[test]
fn command_phase_spends_promotions_and_links_support() {
    let mut g = Game::new_full(2, 24, 16, 79, 80, 0, false);
    let veteran = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| !g.available_promotions(*uid).is_empty())
        .or_else(|| {
            let uid = g
                .player_unit_ids(0)
                .into_iter()
                .find(|uid| !g.rules.units[g.units[uid].kind].promotion_class.is_empty())?;
            g.units.get_mut(&uid).unwrap().xp = 15;
            Some(uid)
        })
        .expect("major starts with a promotable military class");
    g.units.get_mut(&veteran).unwrap().xp = 15;
    g.units.get_mut(&veteran).unwrap().hp = 45;
    AdvancedAi::new().advanced_promotions(&mut g, 0, GrandStrategy::Conquest);
    assert_eq!(g.units[&veteran].promotions.len(), 1);
    assert_eq!(g.units[&veteran].hp, 95);
    assert_eq!(g.units[&veteran].moves_left, 0.0);

    let pos = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            g.rules.is_passable(tile) && !g.rules.is_water(tile) && g.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .unwrap();
    let escort = g.spawn_test_unit("warrior", 0, pos);
    let support = g.spawn_test_unit("battering_ram", 0, pos);
    AdvancedAi::new().advanced_formations(&mut g, 0);
    assert_eq!(g.units[&escort].linked_to, Some(support));
    assert_eq!(g.units[&support].linked_to, Some(escort));
}

/// Shared fixture for the stacked-escort tests: one founded city on a
/// plains disk, a settler with a committed target 4-8 tiles out, and a
/// clean unit slate. Returns (game, source, target).
fn stacked_escort_fixture() -> (Game, Pos, Pos) {
    // Two majors at war: since the cycle-three repair, the escort machinery
    // engages only under a visible threat, so each test spawns the raider
    // its scenario needs.
    let seed = crate::rng::fixture_seed("STACKEDESCORT", 8_121);
    let mut game = Game::new_full(2, 24, 16, seed, 120, 0, false);
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    for unit in game.player_unit_ids(1) {
        game.remove_unit(unit);
    }
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let source = game.units[&founding_settler].pos;
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .unwrap();
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    for position in game.wdisk(source, SETTLER_ESCORT_SEARCH_RADIUS) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        game.players[0].explored.insert(position);
    }
    let target =
        game.map
            .tiles
            .keys()
            .copied()
            .find(|position| {
                game.wdist(source, *position) >= SETTLER_ESCORT_DISTANCE
                    && game.wdist(source, *position) <= SETTLER_ESCORT_SEARCH_RADIUS
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("fixture has a reachable expansion target");
    (game, source, target)
}

fn stacked_escort_plan(game: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    }
}

/// An embarked land escort cannot protect a Settler from a naval unit hidden
/// in the fog. The live water floor holds the committed expedition before its
/// next water-to-water step until a naval guard is bound; native behavior is
/// unchanged when the HostOnly capture lessons are off.
#[test]
fn a_live_embarked_settler_holds_without_a_naval_guard() {
    let (mut game, source, target) = island_colony_game();
    game.players[0]
        .techs
        .extend([crate::name!("sailing"), crate::name!("shipbuilding")]);
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let probe = game.spawn_test_unit("settler", 0, source);
    let first_water = game
        .route_step(probe, target, 0)
        .expect("the overseas route has a first water tile");
    assert!(game.rules.is_water(&game.map.tiles[&first_water]));
    game.remove_unit(probe);

    let settler = game.spawn_test_unit("settler", 0, first_water);
    let land_guard = game.spawn_test_unit("warrior", 0, first_water);
    let next_water = game
        .route_step(settler, target, 0)
        .expect("the overseas route has a second water tile");
    assert!(game.rules.is_water(&game.map.tiles[&next_water]));
    let mut live = AdvancedAi::new();
    live.enable_live_formationless_settler_shadow();
    live.enable_live_settler_capture_lessons();
    live.settler_targets.insert(settler, target);
    live.settler_escort_journeys.insert(
        settler,
        SettlerEscortJourney {
            home: source,
            target,
        },
    );
    live.settler_guards.insert(settler, land_guard);

    assert!(
        !live.settler_step_out_of_reach(&mut game, 0, settler, target),
        "the live bridge must hold the water leg without naval cover"
    );
    assert_eq!(game.units[&settler].pos, first_water);
    assert_eq!(game.units[&land_guard].pos, first_water);

    let mut native_game = game.clone();
    let mut native = AdvancedAi::new();
    native.settler_targets.insert(settler, target);
    native.settler_escort_journeys.insert(
        settler,
        SettlerEscortJourney {
            home: source,
            target,
        },
    );
    assert!(
        native.settler_step_out_of_reach(&mut native_game, 0, settler, target),
        "the HostOnly floor must not alter native water movement"
    );
    assert_ne!(native_game.units[&settler].pos, first_water);
}

/// See `naval_escort_patience`: an embarked Settler holds for its naval
/// escort two turns, then crosses alone on a quiet sea, and keeps holding
/// while a hostile ship is in reach.
#[test]
fn an_embarked_settler_crosses_alone_after_waiting_on_a_quiet_sea() {
    let (mut game, source, target) = island_colony_game();
    game.players[0]
        .techs
        .extend([crate::name!("sailing"), crate::name!("shipbuilding")]);
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let probe = game.spawn_test_unit("settler", 0, source);
    let first_water = game
        .route_step(probe, target, 0)
        .expect("the overseas route has a first water tile");
    game.remove_unit(probe);
    let settler = game.spawn_test_unit("settler", 0, first_water);
    let land_guard = game.spawn_test_unit("warrior", 0, first_water);
    let journey = |ai: &mut AdvancedAi| {
        ai.enable_live_formationless_settler_shadow();
        ai.enable_live_settler_capture_lessons();
        ai.settler_targets.insert(settler, target);
        ai.settler_escort_journeys.insert(
            settler,
            SettlerEscortJourney {
                home: source,
                target,
            },
        );
        ai.settler_guards.insert(settler, land_guard);
    };
    let mut live = AdvancedAi::new();
    journey(&mut live);
    live.enable_naval_escort_patience();
    let mut threatened = game.clone();
    let mut wary = AdvancedAi::new();
    journey(&mut wary);
    wary.enable_naval_escort_patience();
    let barbarian = threatened
        .players
        .iter()
        .position(|p| p.is_barbarian)
        .expect("a barbarian seat");
    let raider_tile = threatened
        .wdisk(first_water, 3)
        .into_iter()
        .find(|pos| {
            *pos != first_water
                && threatened
                    .map
                    .get(*pos)
                    .is_some_and(|tile| threatened.rules.is_water(tile))
                && threatened.unit_ids_at(*pos).is_empty()
        })
        .expect("open water near the crossing");
    threatened.spawn_test_unit("galley", barbarian, raider_tile);
    assert!(AdvancedAi::hostile_ship_near(
        &threatened,
        0,
        first_water,
        6
    ));
    assert!(!AdvancedAi::hostile_ship_near(&game, 0, first_water, 6));

    for turn in 0..2 {
        assert!(
            !live.settler_step_out_of_reach(&mut game, 0, settler, target),
            "held on turn {turn} of its patience"
        );
        assert_eq!(game.units[&settler].pos, first_water);
        game.turn += 1;
    }
    for _ in 0..3 {
        assert!(!wary.settler_step_out_of_reach(&mut threatened, 0, settler, target));
        threatened.turn += 1;
    }
    assert_eq!(
        threatened.units[&settler].pos, first_water,
        "a hostile ship in reach keeps the hold"
    );
    assert!(
        live.settler_step_out_of_reach(&mut game, 0, settler, target),
        "the third turn crosses alone on a quiet sea"
    );
    assert_ne!(game.units[&settler].pos, first_water);
}

/// Once a naval unit occupies the water layer and can mirror the next step,
/// the live floor permits the embarked expedition to advance.
#[test]
fn a_live_embarked_settler_advances_with_a_naval_guard() {
    let (mut game, source, target) = island_colony_game();
    game.players[0]
        .techs
        .extend([crate::name!("sailing"), crate::name!("shipbuilding")]);
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let probe = game.spawn_test_unit("settler", 0, source);
    let first_water = game
        .route_step(probe, target, 0)
        .expect("the overseas route has a first water tile");
    game.remove_unit(probe);
    let settler = game.spawn_test_unit("settler", 0, first_water);
    let land_guard = game.spawn_test_unit("warrior", 0, first_water);
    let next_water = game
        .route_step(settler, target, 0)
        .expect("the overseas route has a second water tile");
    assert!(game.rules.is_water(&game.map.tiles[&next_water]));
    let sea_guard = game.spawn_test_unit("galley", 0, first_water);
    let mut live = AdvancedAi::new();
    live.enable_live_formationless_settler_shadow();
    live.enable_live_settler_capture_lessons();
    live.settler_targets.insert(settler, target);
    live.settler_escort_journeys.insert(
        settler,
        SettlerEscortJourney {
            home: source,
            target,
        },
    );
    live.settler_guards.insert(settler, land_guard);
    live.settler_sea_guards.insert(settler, sea_guard);
    let before = game.units[&settler].pos;

    assert!(live.settler_step_out_of_reach(&mut game, 0, settler, target));
    assert_ne!(game.units[&settler].pos, before);
    assert_eq!(
        game.units[&settler].pos, game.units[&sea_guard].pos,
        "the naval layer mirrors the water movement"
    );
}

/// A Crossbowman attacks with its 40 Ranged strength, not its 30 Combat
/// strength.  The latter is just below the 1.5x break threshold for a full
/// Warrior, so the guard-survival test must use the actual ranged attack or
/// the Settler will be priced as protected before the hostile turn.
#[test]
fn a_ranged_hostile_breaks_a_stacked_guard_with_ranged_strength() {
    let (mut game, source, _target) = stacked_escort_fixture();
    let guard = game.spawn_test_unit("warrior", 0, source);
    let raider_at =
        game.wdisk(source, 2)
            .into_iter()
            .find(|position| {
                game.wdist(source, *position) == 2
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a visible Crossbowman post in attack reach of the stack");
    let raider = game.spawn_test_unit("crossbowman", 1, raider_at);
    game.players[0].explored.insert(raider_at);

    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    ai.enable_settler_guard_holds();
    let visible = ai.battlefront_visibility(&game, 0);
    assert!(game.unit_visible_to(raider, 0) && game.sees(&visible, raider_at));
    assert!(
        ai.guard_outmatched_at(&game, 0, &game.units[&guard], source, &visible),
        "the guard must be rejected because the Crossbowman fires at 40 Ranged strength"
    );
}

/// The emergency civilian pass must apply the same survival test before it
/// summons a guard.  Otherwise it preferentially calls a nearer Trebuchet,
/// then records the Settler as stacked even though the visible Line Infantry
/// will break that guard on the hostile turn.
#[test]
fn a_default_live_emergency_guard_rejects_an_outmatched_guard() {
    let (mut game, source, _target) = stacked_escort_fixture();
    let field = game
        .nbrs(source)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        })
        .expect("a passable field beside the city");
    let unsafe_post =
        game.nbrs(field)
            .into_iter()
            .find(|position| {
                *position != source
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a nearer Trebuchet post");
    let replacement_post =
        game.wdisk(field, 2)
            .into_iter()
            .find(|position| {
                game.wdist(field, *position) == 2
                    && *position != unsafe_post
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a two-step Knight post");
    let raider_at =
        game.wdisk(field, 2)
            .into_iter()
            .find(|position| {
                game.wdist(field, *position) == 2
                    && *position != replacement_post
                    && *position != unsafe_post
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a Line Infantry post in reach of the field");
    let settler = game.spawn_test_unit("settler", 0, field);
    let unsafe_guard = game.spawn_test_unit("trebuchet", 0, unsafe_post);
    let replacement = game.spawn_test_unit("knight", 0, replacement_post);
    let raider = game.spawn_test_unit("line_infantry", 1, raider_at);
    game.players[0].explored.insert(raider_at);
    for unit in [unsafe_guard, replacement] {
        let moves = game.unit_max_moves(unit);
        let unit = game.units.get_mut(&unit).unwrap();
        unit.moves_left = moves;
        unit.acted = false;
        unit.fortified = false;
    }
    assert!(
        game.reachable(unsafe_guard).contains(&field),
        "the nearer Trebuchet can reach the Settler this turn"
    );
    assert!(
        game.reachable(replacement).contains(&field),
        "the Knight can reach the Settler this turn"
    );

    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    ai.enable_settler_guard_holds();
    let visible = ai.battlefront_visibility(&game, 0);
    assert!(game.unit_visible_to(raider, 0) && game.sees(&visible, raider_at));
    let unsafe_outmatched =
        ai.guard_outmatched_at(&game, 0, &game.units[&unsafe_guard], field, &visible);
    let replacement_outmatched =
        ai.guard_outmatched_at(&game, 0, &game.units[&replacement], field, &visible);
    assert!(unsafe_outmatched);
    assert!(!replacement_outmatched);

    assert!(
        ai.summon_guard_to(&mut game, 0, settler, field),
        "the viable guard reaches the Settler"
    );
    assert_eq!(ai.settler_guards.get(&settler), Some(&replacement));
    assert_eq!(game.units[&replacement].pos, field);
}

/// ★★★★★ Both settlers of civvis-20260819T025840Z were taken one tile outside
/// Rome, each from a tile a warrior had just been standing on: the step was
/// priced with any own military unit on the destination as protection (×0.15),
/// the unbound warrior then took its own turn — wounded, hostiles adjacent — and
/// healed away, and the civilian stood alone in a horse archer's reach. See
/// `settler_guard_holds`: only the settler's bound guard counts as on-tile
/// protection, and only while it could hold; an unbound unit, or a guard the
/// first reachable hostile would break, is no discount at all.
#[test]
fn a_civilian_is_priced_protected_only_by_a_guard_that_can_hold() {
    let mut game = Game::new_full(2, 24, 16, 8_119, 120, 0, false);
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let source = game.units[&founding_settler].pos;
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .unwrap();
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    for position in game.wdisk(source, SETTLER_ESCORT_SEARCH_RADIUS) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        game.players[0].explored.insert(position);
    }
    // The step under test: from the city onto an adjacent tile where an own
    // warrior stands, with a hostile two tiles from that tile.
    let step = game
        .nbrs(source)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        })
        .expect("a passable neighbour of the city");
    let raider_tile =
        game.map
            .tiles
            .keys()
            .copied()
            .find(|position| {
                game.wdist(step, *position) == 2
                    && game.wdist(source, *position) >= 2
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a tile two steps from the destination");
    let settler = game.spawn_test_unit("settler", 0, source);
    let bystander = game.spawn_test_unit("warrior", 0, step);
    // A peer-strength hostile: a warrior does not break a warrior.
    let raider = game.spawn_test_unit("warrior", 1, raider_tile);
    game.at_war.insert((0, 1));
    game.players[0].explored.insert(raider_tile);
    let visible = {
        let ai = AdvancedAi::new();
        ai.battlefront_visibility(&game, 0)
    };
    assert!(game.sees(&visible, raider_tile), "the raider is in sight");

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(live.settler_guard_holds);
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge_universe();
    withheld.disable_settler_guard_holds();
    // The live capture-lessons bridge now owns the same survival predicate
    // when the screenable guard gene is withheld.  Turn the bridge arm off as
    // well so this fixture remains the true pre-repair comparison.
    withheld.disable_live_settler_capture_lessons();

    // An UNBOUND warrior on the destination: the old pricing discounts the
    // capture risk to nothing; the repaired one prices the raider in full.
    let old = withheld.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    let new = live.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    assert!(
        old <= SETTLER_STEP_RISK_LIMIT,
        "precondition: the withheld pricing let the step through ({old})"
    );
    assert!(
        new > SETTLER_STEP_RISK_LIMIT,
        "an unbound unit on the tile is no protection: {new} must exceed the step limit"
    );

    // BOUND, healthy, and not outmatched: protection again — the guard
    // mirrors the step from the settler's own tile.
    game.units.get_mut(&bystander).unwrap().pos = source;
    live.settler_guards.insert(settler, bystander);
    let bound = live.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    assert!(
        bound <= SETTLER_STEP_RISK_LIMIT,
        "a bound guard that can hold still protects the step: {bound}"
    );

    // BOUND but outmatched: a knight in reach breaks a warrior — the exact
    // shape of the Saka horsemen against Rome's warriors — so no discount.
    game.remove_unit(raider);
    let _knight = game.spawn_test_unit("knight", 1, raider_tile);
    let broken = live.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    assert!(
        broken > SETTLER_STEP_RISK_LIMIT,
        "a guard the first hostile in reach would break is no protection: {broken}"
    );

    // Frozen and stock controllers never carry it.
    assert!(!AdvancedAi::new().settler_guard_holds);
    assert!(!AdvancedAi::legacy().settler_guard_holds);
}

/// The other half of `settler_guard_holds`: the bound guard's own turn ran
/// `healing_step` before its escort duty, so a wounded guard sharing its
/// settler's tile healed away and left the civilian in the open. Under the
/// flag it holds there first.
#[test]
fn a_wounded_bound_guard_on_its_settlers_tile_holds_instead_of_healing_away() {
    let mut game = Game::new_full(2, 24, 16, 8_120, 120, 0, false);
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let source = game.units[&founding_settler].pos;
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .unwrap();
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    for position in game.wdisk(source, SETTLER_ESCORT_SEARCH_RADIUS) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        game.players[0].explored.insert(position);
    }
    // The pair stands one tile outside the city; a hostile warrior is adjacent.
    let field = game
        .nbrs(source)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        })
        .expect("a passable neighbour of the city");
    let hostile_tile =
        game.nbrs(field)
            .into_iter()
            .find(|position| {
                *position != source
                    && game.wdist(source, *position) >= 2
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("a tile beside the pair, away from the city");
    let settler = game.spawn_test_unit("settler", 0, field);
    let guard = game.spawn_test_unit("warrior", 0, field);
    game.units.get_mut(&guard).unwrap().hp = 45;
    let _hostile = game.spawn_test_unit("warrior", 1, hostile_tile);
    game.at_war.insert((0, 1));
    game.players[0].explored.insert(hostile_tile);
    let plan = stacked_escort_plan(&game);

    let run = |ai: &mut AdvancedAi, game: &mut Game| {
        ai.settler_guards.insert(settler, guard);
        for unit in [settler, guard] {
            if let Some(unit) = game.units.get_mut(&unit) {
                unit.moves_left = 2.0;
                unit.acted = false;
                unit.fortified = false;
            }
        }
        ai.advanced_military_step_with_decline(game, 0, guard, &plan, false);
        game.units[&guard].pos
    };
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge_universe();
    withheld.disable_settler_guard_holds();
    withheld.disable_live_settler_capture_lessons();
    let mut game_without = game.clone();
    let left_to = run(&mut withheld, &mut game_without);
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    let held_at = run(&mut live, &mut game);
    assert_eq!(
        held_at, field,
        "the bound guard on its settler's tile holds there under the flag"
    );
    // The point of the test is the ORDER: withheld, the guard is free to heal
    // away (and does, in this fixture, or at least is not pinned by the
    // escort). Either way the flag's answer is the tile.
    assert!(
        left_to != field || withheld.settler_guards.get(&settler) == Some(&guard),
        "fixture note: withheld arm moved to {left_to:?}"
    );
}

/// A kill the planning board predicts is not a kill the host made. With
/// `turn_start_hostiles` recorded before a hostile is removed from the
/// board, a settler still prices the tile it stood on as capture ground;
/// once the record is stale (another turn) or the discipline is off, the
/// board is believed.
#[test]
fn a_settler_keeps_pricing_a_hostile_the_board_killed_this_turn() {
    let mut game = Game::new_full(2, 30, 20, 8_121, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.remove_unit(settler);
        game.found_city_for(pid, pos, None);
    }
    for unit in game
        .player_unit_ids(0)
        .into_iter()
        .chain(game.player_unit_ids(1))
    {
        game.remove_unit(unit);
    }
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for position in positions {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        game.players[0].explored.insert(position);
    }
    game.current = 0;
    game.turn = 40;
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let mut ring: Vec<Pos> = game
        .wdisk(home, 4)
        .into_iter()
        .filter(|p| game.wdist(*p, home) == 4)
        .collect();
    ring.sort_unstable();
    let source = ring[0];
    let mut two_out: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| game.wdist(*p, source) == 2 && game.wdist(*p, home) == 6)
        .collect();
    two_out.sort_unstable();
    let raider_pos = two_out[0];
    let settler = game.spawn_test_unit("settler", 0, source);
    let raider = game.spawn_test_unit("warrior", 1, raider_pos);
    let step = game
        .nbrs(source)
        .into_iter()
        .filter(|p| game.wdist(*p, raider_pos) == 1)
        .min()
        .expect("a tile beside both");

    let mut ai = AdvancedAi::new();
    ai.enable_live_formationless_settler_shadow();
    ai.observe_turn_start_hostiles(&game, 0);
    let visible = ai.battlefront_visibility(&game, 0);
    let alive = ai.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    assert!(
        alive > SETTLER_STEP_RISK_LIMIT,
        "a raider beside the tile: {alive:.1}"
    );
    // The board kills the raider before the settler moves.
    game.remove_unit(raider);
    let remembered = ai.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    assert!(
        remembered > SETTLER_STEP_RISK_LIMIT,
        "the record keeps the price up after the board's kill: {remembered:.1}"
    );
    // Next turn the record is stale and the empty tile is quiet.
    game.turn += 1;
    let quiet = ai.settlement_tile_risk(&game, 0, Some(settler), step, &visible);
    assert_eq!(quiet, 0.0, "a stale record is not consulted");
    // And with the discipline off nothing is recorded at all.
    let mut lax = AdvancedAi::new();
    game.turn -= 1;
    let raider = game.spawn_test_unit("warrior", 1, raider_pos);
    lax.observe_turn_start_hostiles(&game, 0);
    game.remove_unit(raider);
    assert_eq!(
        lax.settlement_tile_risk(&game, 0, Some(settler), step, &visible),
        0.0
    );
}

/// The target can remain a fine city site while a visible raider makes only
/// its first route step unsafe. Waiting for the three-stall retirement loses
/// turns and lets another settler choose the same corridor. The opt-in sends
/// the first settler to the best safe alternate, holds the corridor out of all
/// settlers' picks briefly, and then lets the original target back in once the
/// threat is gone. Run it against both a barbarian and a wartime major: this
/// is a route-safety policy, not a barbarian-only special case.
/// The route-detour board: a Settler at `home` with a cached, otherwise valid
/// `target` whose first route `step` a visible `threat` (barbarian or the
/// rival at war) makes unsafe, and a genuinely strong alternate on another
/// branch. Shared by the threat-detour tests.
struct ThreatDetourBoard {
    game: Game,
    settler: u32,
    home: Pos,
    target: Pos,
    step: Pos,
    threat_position: Pos,
    threat: u32,
}

fn threat_detour_board(barbarian: bool, live: bool) -> ThreatDetourBoard {
    let (mut game, home) = camp_bounty_board(92_042);
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    // The route fixture intentionally makes all nearby sites dry. Keep
    // that geometry eligible under the opening settlement policy so this
    // remains a route-detour test rather than a water-site test.
    game.players[0].techs.insert(crate::name!("pottery"));
    game.players[0].gold = 1_000.0;
    // Make the nearby alternative sites comparable open ground. The
    // chosen target is cached deliberately: this test isolates a route
    // blocker that appears AFTER an otherwise valid target was selected.
    for position in game.wdisk(home, 10) {
        if game.city_at(position).is_none() {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
        }
    }
    let settler = game.spawn_test_unit("settler", 0, home);
    let open = |g: &Game, position: Pos| {
        g.map.get(position).is_some_and(|tile| {
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && tile
                    .owner_city
                    .is_none_or(|city| g.cities[&city].owner == 0)
        }) && g.city_at(position).is_none()
            && g.unit_ids_at(position).is_empty()
    };
    // Start from the controller's real first choice. The test then places
    // the blocker after that decision, which is the live failure shape:
    // an attractive target becomes route-dangerous rather than never
    // qualifying as a settlement site at all.
    let mut picker = AdvancedAi::new();
    if live {
        picker.enable_live_bridge();
        picker.remember_early_settler_home(&game, 0, settler);
    }
    let target = picker
        .best_settler_target(&game, 0, settler, 8, None)
        .map(|(position, _)| position)
        .expect("the open board has a normal settlement target");
    let step = game
        .route_step(settler, target, 0)
        .expect("the normal target has a first route step");
    // Give a different branch a genuinely strong city site. It is the
    // intended runner-up after the manually cached first choice becomes
    // dangerous, and its first step must not share that branch.
    let alternate = game
        .wdisk(home, 5)
        .into_iter()
        .filter(|position| {
            game.wdist(home, *position) == 4
                && game.wdist(*position, target) > 4
                && open(&game, *position)
        })
        .find(|position| game.route_step(settler, *position, 0) != Some(step))
        .expect("the city has an alternate settlement branch");
    for position in game.wdisk(alternate, 2) {
        if game.city_at(position).is_none() {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = true;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
        }
    }
    let owner = if barbarian {
        game.barb_pid.expect("the fixture has a barbarian seat")
    } else {
        1
    };
    // Not every raider position leaves a safe way around it. Select the
    // real shape the gene promises to solve: the preferred route is in a
    // capture envelope and the ranking has a different first-step-safe
    // site after the preferred one is deferred.
    let mut threat_position = None;
    for candidate in game.nbrs(step) {
        if candidate == target
            || !open(&game, candidate)
            || game.wdist(candidate, home) > 2
            || game.wdist(candidate, target) <= 1
        {
            continue;
        }
        let temporary = game.spawn_test_unit("warrior", owner, candidate);
        let mut probe = AdvancedAi::new();
        probe.enable_settler_threat_detour();
        let visible = probe.battlefront_visibility(&game, 0);
        let safe_runner_up = if game.sees(&visible, candidate)
            && probe.settler_target_has_visible_route_threat(&game, 0, settler, target)
        {
            probe.settler_threat_deferrals.insert(
                target,
                game.turn + game.standard_duration(SETTLER_THREAT_DETOUR_TURNS),
            );
            probe
                .best_settler_target(&game, 0, settler, 8, None)
                .map(|(position, _)| position)
                .is_some_and(|fallback| {
                    !probe.settler_target_has_visible_route_threat(&game, 0, settler, fallback)
                })
        } else {
            false
        };
        game.remove_unit(temporary);
        if safe_runner_up {
            threat_position = Some(candidate);
            break;
        }
    }
    let threat_position =
        threat_position.expect("the first step has a visible threat post with a safe runner-up");
    let threat = game.spawn_test_unit("warrior", owner, threat_position);
    ThreatDetourBoard {
        game,
        settler,
        home,
        target,
        step,
        threat_position,
        threat,
    }
}

/// `one_shot_recovery` lives on `BasicAi`, which is where `healing_step`
/// reads it, so the registry row has to reach through the controller's base.
/// The behaviour itself is tested in `src/ai.rs`; this is the wiring.
#[test]
fn one_shot_recovery_is_an_off_by_default_native_gene() {
    assert!(!AdvancedAi::new().base.one_shot_recovery);
    assert!(!AdvancedAi::legacy().base.one_shot_recovery);
    let enable = GENES
        .iter()
        .find(|gene| gene.tag == "one-shot-recovery")
        .expect("the gene is published for gene_screen and evaluator arms")
        .enable;
    let mut ai = AdvancedAi::new();
    enable(&mut ai);
    assert!(ai.base.one_shot_recovery);
    ai.disable_one_shot_recovery();
    assert!(!ai.base.one_shot_recovery);
}

#[test]
fn command_phase_forms_corps_without_hollowing_out_the_army() {
    let mut g = Game::new_full(2, 24, 16, 80, 80, 0, false);
    g.players[0].civics.insert(crate::name!("nationalism"));
    let pos = g
        .map
        .tiles
        .iter()
        .find(|(_, tile)| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .unwrap();
    for _ in 0..6 {
        g.spawn_test_unit("warrior", 0, pos);
    }
    let before = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.rules.units[g.units[uid].kind].class == "military")
        .count();
    AdvancedAi::new().advanced_formations(&mut g, 0);
    let military: Vec<u32> = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.rules.units[g.units[uid].kind].class == "military")
        .collect();
    assert!(military.len() < before);
    assert!(military.len() >= 5);
    assert!(military.iter().any(|uid| g.units[uid].formation == 1));
}

/// A staged battle only tests the code under test if the organic map is
/// not also fighting one nearby: units and cities the generator placed
/// give the planner closer targets and quietly rewrite the expected order.
/// Arenas are therefore ranked by how far they sit from everything the
/// generator put down, so the quietest corner of any map wins.
fn organic_clearance(g: &Game, pos: Pos) -> i32 {
    g.units
        .values()
        .map(|unit| g.wdist(unit.pos, pos))
        .chain(g.cities.values().map(|city| g.wdist(city.pos, pos)))
        .min()
        .unwrap_or(i32::MAX)
}

fn quietest_first(g: &Game, mut candidates: Vec<Pos>) -> Vec<Pos> {
    candidates.sort_by_key(|pos| (std::cmp::Reverse(organic_clearance(g, *pos)), *pos));
    candidates
}

#[test]
fn an_active_major_war_stays_ahead_of_its_suzerained_city_state() {
    let mut game = Game::new_full(2, 24, 16, 97, 80, 1, false);
    game.current = 1;
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(1, &Action::FoundCity { unit: settler }).unwrap();
    game.current = 0;
    let minor = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .map(|player| player.id)
        .unwrap();
    game.at_war.insert((0, 1));
    game.at_war.insert((0, minor));
    game.record_contact(0, 1);
    game.record_contact(0, minor);

    let ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);

    assert_eq!(plan.target_player, Some(1));
    assert_eq!(plan.target_city, game.player_city_ids(1).first().copied());
}

#[test]
fn friendly_volley_reprices_a_two_unit_kill_after_the_finisher() {
    let mut base = Game::new_full(2, 24, 16, 81_700, 80, 0, false);
    for unit in base.units.keys().copied().collect::<Vec<_>>() {
        base.remove_unit(unit);
    }
    for tile in base.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    base.current = 0;
    base.at_war.insert((0, 1));
    let target = base
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| base.nbrs(*position).len() == 6)
        .expect("fixture needs an interior tile");
    let firing_lines: Vec<Pos> = base
        .wdisk(target, 2)
        .into_iter()
        .filter(|position| base.wdist(*position, target) == 2)
        .take(2)
        .collect();
    assert_eq!(
        firing_lines.len(),
        2,
        "interior tile needs two firing lines"
    );
    let opener = base.spawn_test_unit("archer", 0, firing_lines[0]);
    let finisher = base.spawn_test_unit("archer", 0, firing_lines[1]);
    let defender = base.spawn_test_unit("warrior", 1, target);
    let opening = Action::Ranged {
        unit: opener,
        target,
    };
    let finish = Action::Ranged {
        unit: finisher,
        target,
    };

    // Discover an exact seeded-damage window rather than hard-coding a
    // combat-roll amount: the first shot must leave the defender alive
    // and the next friendly shot must remove it.
    let game = (2..=100)
        .find_map(|hp| {
            let mut candidate = base.clone();
            candidate.units.get_mut(&defender).unwrap().hp = hp;
            let mut after_first = candidate.clone();
            (after_first.apply(0, &opening).is_ok() && after_first.units.contains_key(&defender))
                .then_some(after_first)
                .and_then(|mut after_first| {
                    (after_first.apply(0, &finish).is_ok()
                        && !after_first.units.contains_key(&defender))
                    .then_some(candidate)
                })
        })
        .expect("two archers must admit a nonlethal-then-lethal damage window");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let group = ForceGroup {
        id: opener,
        domain: ForceDomain::Land,
        units: vec![opener, finisher],
        anchor: game.units[&opener].pos,
        objective: target,
        focus_target: Some(target),
        posture: ForcePosture::Engage,
        readiness: 1.0,
        local_strength_ratio: 1.0,
    };
    // Opt into the friendly-volley extension under test.
    let mut ai = AdvancedAi::new();
    ai.coordinated_finish = true;
    let first_reply = ai.forcing_reply_penalty(&game, 0, opener, &opening);
    let (bonus, paired_reply) = ai
        .friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
        .expect("the engaged force has an immediate friendly finisher");
    assert_eq!(
        bonus,
        ai.base.w.kill_bonus * TACTICAL_VOLLEY_KILL_BONUS_SCALE
    );
    assert!(
            first_reply > paired_reply,
            "the defender cannot reply after its friendly-volley kill: first={first_reply}, paired={paired_reply}"
        );
    assert!(
        AdvancedAi::legacy()
            .friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
            .is_none(),
        "the frozen control keeps the production-only tactical extension off"
    );

    // Give the first shot a reply price high enough that it would decline
    // in isolation, while the real two-unit line remains worthwhile.  The
    // live unit step must then use the extension rather than merely expose
    // it as a helper.
    let attack_value = ai.tactical_attack_value(&game, 0, opener, &opening, &plan);
    let threshold = ai.base.attack_threshold(&game, opener, target);
    let static_score = attack_value - threshold
        + ai.base.w.focus_fire * 10.0
        + if game
            .unit_ids_at(target)
            .iter()
            .any(|unit| game.units[unit].hp <= 35)
        {
            16.0
        } else {
            0.0
        };
    let trade_caution = (1..=128)
        .map(|value| value as f64)
        .find(|trade| {
            static_score - *trade * first_reply <= 0.0
                && static_score + bonus - *trade * paired_reply > 0.0
        })
        .expect("the friendly kill must be distinguishable from its interrupted reply");
    let mut live = AdvancedAi::new();
    live.coordinated_finish = true;
    live.base.w.trade_caution = trade_caution;
    live.force_groups = vec![group.clone()];
    let mut played = game.clone();
    assert!(live.advanced_military_step(&mut played, 0, opener, &plan));
    assert!(
        played.units.contains_key(&defender),
        "the opening shot is deliberately nonlethal"
    );
    assert!(matches!(
        played.log.last(),
        Some((0, Action::Ranged { unit, target: hit })) if *unit == opener && *hit == target
    ));

    let mut parallel = ai.clone();
    parallel.work_pool = Some(Arc::new(WorkPool::new(4)));
    assert_eq!(
        Some((bonus, paired_reply)),
        parallel.friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
    );
}

#[test]
fn friendly_volley_chains_two_finishers_onto_a_three_blow_kill() {
    let mut base = Game::new_full(2, 24, 16, 81_700, 80, 0, false);
    for unit in base.units.keys().copied().collect::<Vec<_>>() {
        base.remove_unit(unit);
    }
    for tile in base.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    base.current = 0;
    base.at_war.insert((0, 1));
    let target = base
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| base.nbrs(*position).len() == 6)
        .expect("fixture needs an interior tile");
    let firing_lines: Vec<Pos> = base
        .wdisk(target, 2)
        .into_iter()
        .filter(|position| base.wdist(*position, target) == 2)
        .take(3)
        .collect();
    assert_eq!(
        firing_lines.len(),
        3,
        "interior tile needs three firing lines"
    );
    let opener = base.spawn_test_unit("archer", 0, firing_lines[0]);
    let second = base.spawn_test_unit("archer", 0, firing_lines[1]);
    let third = base.spawn_test_unit("archer", 0, firing_lines[2]);
    let defender = base.spawn_test_unit("warrior", 1, target);
    let opening = Action::Ranged {
        unit: opener,
        target,
    };

    // Discover an exact seeded-damage window rather than hard-coding a
    // combat-roll amount: after the opening shot no lone teammate may
    // remove the defender, while either ordering of the remaining two
    // shots must — so the single-finisher search comes up empty and only
    // the chain can see the kill.
    let survives = |position: &Game, shots: &[u32]| -> Option<bool> {
        let mut speculative = position.clone();
        for shooter in shots {
            let action = Action::Ranged {
                unit: *shooter,
                target,
            };
            if speculative.apply(0, &action).is_err() {
                return None;
            }
        }
        Some(speculative.units.contains_key(&defender))
    };
    let game = (2..=100)
        .find_map(|hp| {
            let mut candidate = base.clone();
            candidate.units.get_mut(&defender).unwrap().hp = hp;
            let alive_after = |shots: &[u32]| survives(&candidate, shots);
            (alive_after(&[opener, second])?
                && alive_after(&[opener, third])?
                && !alive_after(&[opener, second, third])?
                && !alive_after(&[opener, third, second])?)
            .then_some(candidate)
        })
        .expect("three archers must admit a three-blow damage window");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let group = ForceGroup {
        id: opener,
        domain: ForceDomain::Land,
        units: vec![opener, second, third],
        anchor: game.units[&opener].pos,
        objective: target,
        focus_target: Some(target),
        posture: ForcePosture::Engage,
        readiness: 1.0,
        local_strength_ratio: 1.0,
    };
    // `coordinated_finish` must open the volley layer on its own — the
    // war-half bundle that used to carry it stays closed.
    let mut ai = AdvancedAi::new();
    ai.coordinated_finish = true;
    let (bonus, reply) = ai
        .friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
        .expect("two teammates together finish what neither can alone");
    assert_eq!(
        bonus,
        ai.base.w.kill_bonus * TACTICAL_VOLLEY_KILL_BONUS_SCALE
    );
    assert!(reply.is_finite());
    let mut withheld = AdvancedAi::new();
    withheld.coordinated_finish = true;
    withheld.volley_chain = false;
    assert!(
        withheld
            .friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
            .is_none(),
        "with the chain withheld no lone finisher exists at this window"
    );
    assert!(
        AdvancedAi::new()
            .friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
            .is_none(),
        "stock production keeps the volley layer dormant until it is priced"
    );
    assert!(
        AdvancedAi::legacy()
            .friendly_volley_extension(&game, 0, opener, &opening, &group, &plan)
            .is_none(),
        "the frozen control keeps the production-only tactical extension off"
    );
}

#[test]
fn forcing_reply_search_avoids_a_poisoned_capture() {
    let mut g = Game::new_full(2, 24, 16, 8_117, 80, 0, false);
    g.at_war.insert((0, 1));
    g.current = 0;
    let (anchor, risky, safe, reply_squares) = g
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && g.unit_ids_at(**position).is_empty()
                && g.city_at(**position).is_none()
                && g.cities
                    .values()
                    .all(|city| g.wdist(**position, city.pos) > 5)
                && g.units
                    .values()
                    .filter(|unit| unit.owner != 0)
                    .all(|unit| g.wdist(**position, unit.pos) > 5)
        })
        .find_map(|(anchor, _)| {
            let targets: Vec<Pos> =
                g.nbrs(*anchor)
                    .into_iter()
                    .filter(|position| {
                        g.map.get(*position).is_some_and(|tile| {
                            g.rules.is_passable(tile) && !g.rules.is_water(tile)
                        }) && g.unit_ids_at(*position).is_empty()
                            && g.city_at(*position).is_none()
                    })
                    .collect();
            for risky in &targets {
                for safe in &targets {
                    if risky == safe || g.wdist(*risky, *safe) < 2 {
                        continue;
                    }
                    let replies: Vec<Pos> = g
                        .wdisk(*risky, 2)
                        .into_iter()
                        .filter(|reply| {
                            g.wdist(*risky, *reply) == 2
                                    // A ranged unit may move one tile before
                                    // firing. Keep the safe capture outside
                                    // both its current and move-then-fire reach
                                    // so this fixture is independent of the
                                    // generated terrain's movement costs.
                                    && g.wdist(*safe, *reply) > 3
                                    && *reply != *anchor
                                    && g.map.get(*reply).is_some_and(|tile| {
                                        g.rules.is_passable(tile) && !g.rules.is_water(tile)
                                    })
                                    && g.unit_ids_at(*reply).is_empty()
                                    && g.city_at(*reply).is_none()
                        })
                        .collect();
                    if replies.len() >= 2 {
                        return Some((*anchor, *risky, *safe, replies));
                    }
                }
            }
            None
        })
        .expect("test map has an isolated poisoned-capture geometry");

    for position in g.wdisk(risky, 2) {
        let tile = g.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    // The reply search extends one approach step, so an archer three or
    // four tiles from the safe square could still move and shoot it.
    // Moat the approach ring — water stops land approaches without
    // blocking the archers' sight lines — so the safe capture stays
    // unpunishable by construction, not by map luck.
    for position in g.wdisk(safe, 2) {
        if position == safe
            || position == anchor
            || position == risky
            || !g.unit_ids_at(position).is_empty()
            || g.city_at(position).is_some()
        {
            continue;
        }
        let tile = g.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    let attacker = g.spawn_test_unit("swordsman", 0, anchor);
    let risky_defender = g.spawn_test_unit("warrior", 1, risky);
    let safe_defender = g.spawn_test_unit("warrior", 1, safe);
    g.units.get_mut(&risky_defender).unwrap().hp = 1;
    g.units.get_mut(&safe_defender).unwrap().hp = 1;
    g.spawn_test_unit("archer", 1, reply_squares[0]);

    let risky_action = Action::Attack {
        unit: attacker,
        target: risky,
    };
    let safe_action = Action::Attack {
        unit: attacker,
        target: safe,
    };
    let mut ai = AdvancedAi::legacy();
    let single_reply = ai.forcing_reply_penalty(&g, 0, attacker, &risky_action);
    g.spawn_test_unit("archer", 1, reply_squares[1]);
    let risky_reply = ai.forcing_reply_penalty(&g, 0, attacker, &risky_action);
    let safe_reply = ai.forcing_reply_penalty(&g, 0, attacker, &safe_action);
    assert!(
            risky_reply > single_reply + 5.0,
            "the reply extension must price coordinated focus fire: single={single_reply}, risky={risky_reply}, safe={safe_reply}"
        );
    assert!(
            risky_reply > safe_reply + 5.0,
            "the ranged recapture must make the exposed kill materially worse: single={single_reply}, risky={risky_reply}, safe={safe_reply}"
        );
    let mut parallel_ai = ai.clone();
    parallel_ai.work_pool = Some(Arc::new(WorkPool::new(4)));
    assert_eq!(
        risky_reply,
        parallel_ai.forcing_reply_penalty(&g, 0, attacker, &risky_action)
    );
    assert_eq!(
        safe_reply,
        parallel_ai.forcing_reply_penalty(&g, 0, attacker, &safe_action)
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
        rush: false,
    };
    let mut parallel_game = g.clone();
    assert!(ai.advanced_military_step(&mut g, 0, attacker, &plan));
    assert!(parallel_ai.advanced_military_step(&mut parallel_game, 0, attacker, &plan));
    assert_eq!(
        serde_json::to_value(&g).unwrap(),
        serde_json::to_value(&parallel_game).unwrap()
    );
    assert!(!g.units.contains_key(&safe_defender));
    assert!(g.units.contains_key(&risky_defender));
    assert_eq!(g.units[&attacker].pos, safe);
}

#[test]
fn forcing_reply_search_prices_a_move_then_attack_counter() {
    let mut game = Game::new_full(2, 24, 16, 8_118, 80, 0, false);
    game.at_war.insert((0, 1));
    game.current = 0;
    let (anchor, prize, counter) = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.unit_ids_at(**position).is_empty()
                && game.city_at(**position).is_none()
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(**position, city.pos) > 5)
                && game
                    .units
                    .values()
                    .all(|unit| game.wdist(**position, unit.pos) > 5)
        })
        .find_map(|(anchor, _)| {
            game.nbrs(*anchor).into_iter().find_map(|prize| {
                let prize_tile = game.map.get(prize)?;
                if !game.rules.is_passable(prize_tile)
                    || game.rules.is_water(prize_tile)
                    || !game.unit_ids_at(prize).is_empty()
                    || game.city_at(prize).is_some()
                {
                    return None;
                }
                game.wdisk(prize, 3).into_iter().find_map(|counter| {
                    let tile = game.map.get(counter)?;
                    (game.wdist(prize, counter) == 3
                        && game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                        && game.unit_ids_at(counter).is_empty()
                        && game.city_at(counter).is_none()
                        && game.nbrs(counter).into_iter().any(|step| {
                            game.wdist(step, prize) == 2
                                && game.map.get(step).is_some_and(|tile| {
                                    game.rules.is_passable(tile) && !game.rules.is_water(tile)
                                })
                                && game.unit_ids_at(step).is_empty()
                                && game.city_at(step).is_none()
                        }))
                    .then_some((*anchor, prize, counter))
                })
            })
        })
        .expect("test map has a one-step ranged-counter geometry");

    for position in game.wdisk(prize, 3) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let attacker = game.spawn_test_unit("swordsman", 0, anchor);
    let defender = game.spawn_test_unit("warrior", 1, prize);
    game.units.get_mut(&defender).unwrap().hp = 1;
    let capture = Action::Attack {
        unit: attacker,
        target: prize,
    };
    let ai = AdvancedAi::new();
    let quiet = ai.forcing_reply_penalty(&game, 0, attacker, &capture);
    game.spawn_test_unit("archer", 1, counter);
    let mobile_counter = ai.forcing_reply_penalty(&game, 0, attacker, &capture);
    assert!(
            mobile_counter > quiet + 5.0,
            "a ranged unit one step outside range must still count as a forcing reply: {mobile_counter} <= {quiet}"
        );
}

#[test]
fn forcing_reply_prefilter_keeps_one_step_attackers_and_skips_remote_wars() {
    let mut game = Game::new_full(3, 24, 16, 81_181, 80, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let target = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|target| {
            game.wdisk(*target, 3)
                .iter()
                .any(|pos| game.wdist(*target, *pos) == 3)
                && game
                    .wdisk(*target, 6)
                    .iter()
                    .any(|pos| game.wdist(*target, *pos) == 6)
                && game
                    .cities
                    .values()
                    .filter(|city| city.owner == 2)
                    .all(|city| game.wdist(*target, city.pos) > 2)
        })
        .expect("fixture needs one-step and remote reply rings");
    let one_step = game
        .wdisk(target, 3)
        .into_iter()
        .find(|pos| game.wdist(target, *pos) == 3)
        .expect("fixture has a one-step ranged-counter position");
    let remote = game
        .wdisk(target, 6)
        .into_iter()
        .find(|pos| game.wdist(target, *pos) == 6)
        .expect("fixture has a remote position");
    let exposed = game.spawn_test_unit("warrior", 0, target);
    game.spawn_test_unit("archer", 1, one_step);
    game.spawn_test_unit("archer", 2, remote);

    assert!(
        AdvancedAi::enemy_can_force_a_reply_against_any(&game, 1, &[exposed]),
        "a ranged unit one step outside direct range remains a forcing branch"
    );
    assert!(
        !AdvancedAi::enemy_can_force_a_reply_against_any(&game, 2, &[exposed]),
        "a warring army outside the search geometry needs no whole-game clone"
    );
}

#[test]
fn explicit_victory_command_phase_fires_city_center_strikes() {
    let mut game = Game::new_full(2, 20, 14, 8_119, 80, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let center = game.cities[&city].pos;
    for position in game.wdisk(center, 2) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let target = game
        .nbrs(center)
        .into_iter()
        .find(|position| {
            game.unit_ids_at(*position).is_empty()
                && game.city_at(*position).is_none()
                && game.encampment_at(*position).is_none()
        })
        .unwrap();
    game.at_war.insert((0, 1));
    game.cities.get_mut(&city).unwrap().wall_hp = 100;
    let enemy = game.spawn_test_unit("warrior", 1, target);
    let before = game.units[&enemy].hp;

    AdvancedAi::targeting(VictoryTarget::Domination).advanced_city_strikes(&mut game, 0);

    assert!(game.cities[&city].struck);
    assert!(
        game.units
            .get(&enemy)
            .is_none_or(|defender| defender.hp < before),
        "the explicit victory command phase must spend an available wall strike"
    );
}

#[test]
fn encampment_strikes_choose_the_exact_kill_over_static_unit_strength() {
    let mut game = Game::new_full(2, 20, 14, 8_120, 80, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let center = game.cities[&city].pos;
    let encampment = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center)
        .unwrap();
    for position in game.wdisk(encampment, 2) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    game.map.tiles.get_mut(&encampment).unwrap().district = Some(crate::name!("encampment"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("encampment"), encampment);
    {
        let city = game.cities.get_mut(&city).unwrap();
        city.encampment_hp = 100;
        city.encampment_wall_hp = 100;
    }
    game.at_war.insert((0, 1));
    let targets: Vec<Pos> = game
        .nbrs(encampment)
        .into_iter()
        .filter(|position| {
            *position != encampment
                && game.city_at(*position).is_none()
                && game.encampment_at(*position).is_none()
                && game.unit_ids_at(*position).is_empty()
        })
        .take(2)
        .collect();
    assert_eq!(targets.len(), 2);
    let armor = game.spawn_test_unit("modern_armor", 1, targets[0]);
    let weak = game.spawn_test_unit("warrior", 1, targets[1]);
    game.units.get_mut(&weak).unwrap().hp = 1;
    let armor_static = game.unit_strength(&game.units[&armor], true);
    let weak_static = game.unit_strength(&game.units[&weak], true) + 99.0 * 0.6;
    assert!(
        armor_static > weak_static,
        "the legacy heuristic chose the armor"
    );

    AdvancedAi::targeting(VictoryTarget::Domination).advanced_encampment_strikes(&mut game, 0);

    assert!(game.cities[&city].encampment_struck);
    assert!(game.units.contains_key(&armor));
    assert!(!game.units.contains_key(&weak));
}

#[test]
fn parallel_worker_counts_replay_the_same_game_exactly() {
    let mut serial = Game::new(2, 20, 14, 73, 80, 1);
    let mut parallel = serial.clone();
    let mut serial_ais = AdvancedAi::fleet_parallel(&serial, 1);
    let mut parallel_ais = AdvancedAi::fleet_parallel(&parallel, 4);

    run_game(&mut serial, &mut serial_ais);
    run_game(&mut parallel, &mut parallel_ais);

    assert_eq!(serial.log, parallel.log);
    assert_eq!(
        serde_json::to_value(&serial).unwrap(),
        serde_json::to_value(&parallel).unwrap()
    );
}

#[test]
fn parallel_settlement_batches_replay_the_same_game_exactly() {
    let mut serial = Game::new_full(4, 44, 28, 73_004, 80, 0, false);
    let mut parallel = serial.clone();
    let mut serial_ais = AdvancedAi::fleet_parallel(&serial, 1);
    let mut parallel_ais = AdvancedAi::fleet_parallel(&parallel, 4);

    run_game(&mut serial, &mut serial_ais);
    run_game(&mut parallel, &mut parallel_ais);

    assert_eq!(serial.log, parallel.log);
    assert_eq!(
        serde_json::to_value(&serial).unwrap(),
        serde_json::to_value(&parallel).unwrap()
    );
}

#[test]
#[ignore = "quality census; run explicitly with --nocapture"]
fn parallel_planner_quality_census() {
    let mut candidate_wins = 0usize;
    let mut control_wins = 0usize;
    let mut candidate_score_share = 0.0;
    let pairs = 8usize;
    for pair in 0..pairs {
        for swap in 0..2 {
            let mut game = Game::new_full(4, 24, 16, 93_000 + pair as u64, 180, 0, false);
            let candidate = |pid: usize| (pid + swap).is_multiple_of(2);
            let mut ais = AdvancedAi::fleet_parallel(&game, 4);
            for (pid, ai) in ais.iter_mut().enumerate() {
                if !candidate(pid) {
                    *ai = AdvancedAi::new();
                }
            }
            run_game(&mut game, &mut ais);
            match game.winner {
                Some(winner) if candidate(winner) => candidate_wins += 1,
                Some(_) => control_wins += 1,
                None => {}
            }
            let scores = (0..4)
                .map(|pid| game.score(pid).max(0) as f64)
                .collect::<Vec<_>>();
            let total = scores.iter().sum::<f64>().max(1.0);
            candidate_score_share += (0..4)
                .filter(|pid| candidate(*pid))
                .map(|pid| scores[pid])
                .sum::<f64>()
                / total;
        }
    }
    let games = 2 * pairs;
    let share = candidate_score_share / games as f64;
    println!(
            "parallel planner: {candidate_wins} wins; serial control: {control_wins}; terminal score share {share:.3}"
        );
    assert!(
        share >= 0.45,
        "parallel planning lost a material share of terminal position: {share:.3}"
    );
}

#[test]
fn colliding_unit_intents_revalidate_and_finish_from_live_state() {
    let mut game = Game::new(2, 20, 14, 73, 20, 0);
    let existing = game.units.keys().copied().collect::<Vec<_>>();
    for unit in existing {
        game.remove_unit(unit);
    }
    let (target, origins) = game
        .map
        .tiles
        .keys()
        .copied()
        .find_map(|target| {
            if game
                .map
                .get(target)
                .is_none_or(|tile| !game.rules.is_passable(tile) || game.rules.is_water(tile))
            {
                return None;
            }
            let origins = game
                .nbrs(target)
                .into_iter()
                .filter(|position| {
                    game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                })
                .take(2)
                .collect::<Vec<_>>();
            (origins.len() == 2).then_some((target, origins))
        })
        .expect("test map has two approaches to one land tile");
    let first = game.spawn_test_unit("warrior", 0, origins[0]);
    let second = game.spawn_test_unit("warrior", 0, origins[1]);
    game.current = 0;

    let mut ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    let intents = [first, second]
        .into_iter()
        .map(|unit| UnitIntent {
            actions: vec![Action::Move { unit, to: target }],
            took_a_turn: true,
            base_state: ai.base.unit_plan_state(unit),
            step: last_orders::OrderStep::Other,
        })
        .collect();
    ai.apply_unit_intents(
        &mut game,
        0,
        &[first, second],
        intents,
        &plan,
        UnitTurnFlags {
            religious_offensive: false,
            decline_settlers: true,
        },
    );

    assert_eq!(game.units[&first].pos, target);
    assert_ne!(game.units[&second].pos, target);
    assert_eq!(game.unit_ids_at(target), vec![first]);
}

#[test]
fn disposition_search_liberates_for_diplomacy_but_keeps_a_developed_conquest_prize() {
    let captured_city_state = |seed| {
        let mut game = Game::new_full(3, 26, 16, seed, 80, 1, false);
        let minor = game
            .players
            .iter()
            .find(|player| player.is_minor && !player.is_barbarian)
            .unwrap()
            .id;
        let city = game.player_city_ids(minor)[0];
        let captured = game.cities.get_mut(&city).unwrap();
        captured.owner = 0;
        captured.captured_from = Some(1);
        captured.loyalty = 50.0;
        (game, minor, city)
    };

    let (mut diplomatic, minor, city) = captured_city_state(106);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.resolve_city_dispositions(&mut diplomatic, 0, GrandStrategy::Diplomacy);
    assert_eq!(diplomatic.cities[&city].owner, minor);
    assert_eq!(diplomatic.players[0].diplomatic_favor, 100.0);

    let (mut conquest, _, city) = captured_city_state(107);
    conquest.cities.get_mut(&city).unwrap().pop = 10;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.resolve_city_dispositions(&mut conquest, 0, GrandStrategy::Conquest);
    assert_eq!(conquest.cities[&city].owner, 0);
    assert_eq!(conquest.cities[&city].captured_from, None);
}

/// A developed conquest under heavy pressure is razed too: it revolts in
/// the same three or four turns as a small one and returns to the enemy
/// developed (live Antium, kept at turn 158 and lost at 161).
/// A captured six-population Antium under heavy Loyalty pressure, six tiles
/// from our nearest city. Returns the board and the captured city.
fn heavy_pressure_capture() -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 107_002, 120, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let home = game.player_city_ids(0)[0];
    let rival_capital = game.player_city_ids(1)[0];
    let rival_pos = game.cities[&rival_capital].pos;
    let outpost_pos = game
        .wdisk(rival_pos, 4)
        .into_iter()
        .find(|position| {
            game.wdist(*position, rival_pos) == 4
                && game.wdist(*position, game.cities[&home].pos) > 9
                && game.city_at(*position).is_none()
                && game.map.tiles[position].owner_city.is_none()
        })
        .expect("test map has an isolated rival outpost site");
    {
        let tile = game.map.tiles.get_mut(&outpost_pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.cities.get_mut(&rival_capital).unwrap().pop = 40;
    game.cities.get_mut(&home).unwrap().pop = 3;
    let outpost = game.found_city_for(1, outpost_pos, Some("Antium".to_string()));
    {
        let captured = game.cities.get_mut(&outpost).unwrap();
        captured.owner = 0;
        captured.pop = 6;
        captured.loyalty = 50.0;
        captured.captured_from = Some(1);
        captured.occupied_from = Some(1);
    }
    game.current = 0;
    // A core city six tiles away: the isolated-outpost rule does not apply.
    let near_home_pos = game
        .wdisk(outpost_pos, 6)
        .into_iter()
        .find(|position| {
            game.wdist(*position, outpost_pos) == 6
                && game.city_at(*position).is_none()
                && game.map.tiles[position].owner_city.is_none()
                && game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
        })
        .expect("test map has a core site six tiles from the captured outpost");
    game.cities.get_mut(&home).unwrap().pos = near_home_pos;
    let delta = AdvancedAi::population_loyalty_delta(&game, 0, outpost);
    assert!(
        delta <= HEAVY_LOYALTY_PRESSURE && 50.0 / -delta <= 4.0,
        "fixture: heavy pressure, a revolt within four turns ({delta})"
    );
    let city = &game.cities[&outpost];
    let development = city.pop.max(1) as f64 * 6.0
        + city.districts.len() as f64 * 12.0
        + city.wonders.len() as f64 * 35.0;
    assert!(
        development >= 35.0,
        "fixture: a developed city ({development})"
    );
    (game, outpost)
}

#[test]
fn conquest_razes_a_developed_city_that_revolts_under_heavy_pressure() {
    let (mut game, outpost) = heavy_pressure_capture();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.resolve_city_dispositions(&mut game, 0, GrandStrategy::Conquest);
    assert!(
        !game.cities.contains_key(&outpost),
        "razed rather than handed back"
    );
}

#[test]
fn occupation_reserves_a_reachable_garrison_during_war() {
    let mut game = Game::new_full(3, 26, 16, 108, 80, 1, false);
    let city = game
        .players
        .iter()
        .find(|player| player.is_minor && !player.is_barbarian)
        .and_then(|minor| game.player_city_ids(minor.id).first().copied())
        .unwrap();
    {
        let occupied = game.cities.get_mut(&city).unwrap();
        occupied.owner = 0;
        occupied.captured_from = None;
        occupied.occupied_from = Some(1);
        occupied.loyalty = 35.0;
    }
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let city_pos = game.cities[&city].pos;
    for unit in game.units_at(city_pos) {
        game.remove_unit(unit);
    }
    let start = game
        .nbrs(city_pos)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(*position).is_empty()
        })
        .unwrap();
    let warrior = game.spawn_test_unit("warrior", 0, start);
    game.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: game.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();

    assert_eq!(
        ai.occupation_garrison_target(&game, 0, warrior),
        Some(city_pos)
    );
    assert!(ai.advanced_military_step(&mut game, 0, warrior, &plan));
    assert_eq!(game.units[&warrior].pos, city_pos);
}

/// `occupation_garrison_target` ranks the candidates and routes only until one
/// answers. Pin it to the direct reading it replaced -- route every unit, then
/// take the nearest, weakest, lowest id -- over several occupied cities that
/// compete for the same units.
#[test]
fn occupation_garrison_matches_routing_every_candidate() {
    let mut game = Game::new_full(3, 26, 16, 108, 80, 1, false);
    let anchor = game
        .cities
        .values()
        .find(|city| city.owner != 0)
        .map(|city| city.pos)
        .unwrap();
    while game.cities.values().filter(|city| city.owner != 0).count() < 3 {
        let site = game
            .wdisk(anchor, 8)
            .into_iter()
            .find(|pos| {
                game.map.get(*pos).is_some_and(|tile| {
                    tile.owner_city.is_none()
                        && game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                }) && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, *pos) >= 4)
            })
            .expect("fixture has room near the city-state");
        game.found_city_for(1, site, None);
    }
    let cities: Vec<u32> = game
        .cities
        .values()
        .filter(|city| city.owner != 0)
        .map(|city| city.id)
        .collect();
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    for (index, city) in cities.iter().enumerate() {
        let occupied = game.cities.get_mut(city).unwrap();
        occupied.owner = 0;
        occupied.captured_from = None;
        occupied.occupied_from = Some(1);
        occupied.loyalty = 30.0 + 10.0 * index as f64;
        let city_pos = occupied.pos;
        for unit in game.units_at(city_pos) {
            game.remove_unit(unit);
        }
        let posts: Vec<Pos> = game
            .wdisk(city_pos, 3)
            .into_iter()
            .filter(|position| {
                *position != city_pos
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.unit_ids_at(*position).is_empty()
            })
            .step_by(4)
            .take(3)
            .collect();
        for (post, kind) in posts.into_iter().zip(["warrior", "spearman", "warrior"]) {
            game.spawn_test_unit(kind, 0, post);
        }
    }
    game.at_war.insert((0, 1));
    let ai = AdvancedAi::new();
    let routed_every_candidate = |g: &Game, uid: u32| -> Option<Pos> {
        let mut demand: Vec<_> = g
            .cities
            .values()
            .filter(|city| city.owner == 0 && city.occupied_from.is_some())
            .filter(|city| {
                !g.unit_ids_at(city.pos).iter().any(|unit| {
                    g.units[unit].owner == 0
                        && g.rules.units[g.units[unit].kind].class == "military"
                })
            })
            .collect();
        demand.sort_by(|left, right| {
            ai.conversion_garrison_priority(g, left)
                .total_cmp(&ai.conversion_garrison_priority(g, right))
                .then_with(|| left.id.cmp(&right.id))
        });
        let mut available: BTreeSet<u32> = g
            .player_unit_ids(0)
            .into_iter()
            .filter(|unit| g.rules.units[g.units[unit].kind].class == "military")
            .collect();
        for city in demand {
            let selected = available
                .iter()
                .filter(|unit| {
                    g.units[unit].pos == city.pos || g.route_step(**unit, city.pos, 0).is_some()
                })
                .min_by_key(|unit| {
                    (
                        g.wdist(g.units[unit].pos, city.pos),
                        g.unit_strength(&g.units[unit], true) as i32,
                        **unit,
                    )
                })
                .copied();
            if let Some(selected) = selected {
                available.remove(&selected);
                if selected == uid {
                    return Some(city.pos);
                }
            }
        }
        None
    };
    let units = game.player_unit_ids(0);
    assert!(units.len() >= 4);
    let mut assigned = 0;
    for uid in units {
        let target = ai.occupation_garrison_target(&game, 0, uid);
        assert_eq!(target, routed_every_candidate(&game, uid), "unit {uid}");
        assigned += usize::from(target.is_some());
    }
    assert!(assigned >= 2, "only {assigned} garrisons assigned");
}

/// Fires-check for `city_strategy`. The control must stamp nothing at all,
/// and the treatment must stamp exactly one directive per owned city
/// carrying the lane in force. A treatment that changes no state cannot
/// change a decision, so this is the screen that has to pass before any
/// eval is worth its compute.
#[test]
fn city_strategy_stamps_one_directive_per_city_and_the_control_stamps_none() {
    let mut game = Game::new_full(2, 24, 16, 411_001, 120, 1, false);
    found_test_city(&mut game, 0);
    found_test_city(&mut game, 0);
    let cities = game.player_city_ids(0);
    assert!(cities.len() >= 2, "need a multi-city seat to type roles");

    let mut control = AdvancedAi::new();
    control.take_turn(&mut game.clone(), 0);
    assert!(
        game.players[0].city_directives.is_empty(),
        "the shipped agent must not express a directive"
    );

    let mut treated = AdvancedAi::new();
    treated.city_strategy = true;
    treated.take_turn(&mut game, 0);

    let stamped = &game.players[0].city_directives;
    assert_eq!(
        stamped.len(),
        game.player_city_ids(0).len(),
        "every owned city gets exactly one directive"
    );
    for cid in game.player_city_ids(0) {
        assert!(stamped.contains_key(&cid), "city {cid} was left unstamped");
    }
}

/// The whole point of the channel: the same city works different tiles
/// under different empire objectives. If a Science lane and a Culture lane
/// produce identical governor weights the directive is decorative.
#[test]
fn the_lane_reaches_the_tile_the_citizen_works() {
    let science = AdvancedAi::lane_emphasis(GrandStrategy::Science, 0.0);
    let culture = AdvancedAi::lane_emphasis(GrandStrategy::Culture, 0.0);
    let conquest = AdvancedAi::lane_emphasis(GrandStrategy::Conquest, 0.0);
    assert!(science.science > culture.science);
    assert!(culture.culture > science.culture);
    assert!(conquest.production > science.production);

    let mut game = Game::new_full(2, 24, 16, 411_002, 120, 1, false);
    let city = found_test_city(&mut game, 0);
    let shipped = game.citizen_strategy(city);

    game.players[0].city_directives.insert(
        city,
        CityDirective {
            emphasis: science,
            role: CityRole::Balanced,
            pressure: 0.0,
            halt_growth: false,
        },
    );
    let under_science = game.citizen_strategy(city);
    assert!(
        under_science.weights.science > shipped.weights.science,
        "a science empire must want science tiles more than the default does"
    );
    // Additive, not a takeover: everything the local evidence said is
    // still there underneath.
    assert_eq!(under_science.weights.food, shipped.weights.food);
    assert_eq!(under_science.weights.culture, shipped.weights.culture);

    game.players[0].city_directives.insert(
        city,
        CityDirective {
            emphasis: culture,
            role: CityRole::Balanced,
            pressure: 0.0,
            halt_growth: false,
        },
    );
    let under_culture = game.citizen_strategy(city);
    assert!(under_culture.weights.culture > under_science.weights.culture);
    assert!(under_culture.weights.science < under_science.weights.science);
}

/// Military awareness is per city, not per empire. A Bastion wants hammers
/// and refuses to grow into a siege; local pressure raises the hammer
/// appetite on its own axis, so a city being approached reacts before the
/// empire-wide alarm names it.
#[test]
fn a_pressed_city_wants_hammers_and_a_bastion_stops_growing() {
    let mut game = Game::new_full(2, 24, 16, 411_003, 120, 1, false);
    let city = found_test_city(&mut game, 0);
    let calm = game.citizen_strategy(city);

    game.players[0].city_directives.insert(
        city,
        CityDirective {
            emphasis: Yields::default(),
            role: CityRole::Balanced,
            pressure: 0.6,
            halt_growth: false,
        },
    );
    let approached = game.citizen_strategy(city);
    assert!(
        approached.weights.production > calm.weights.production,
        "a city with a hostile force in reach must want production"
    );
    assert_eq!(
        approached.food_target, calm.food_target,
        "pressure alone raises hammers; it does not halt growth"
    );

    game.players[0].city_directives.insert(
        city,
        CityDirective {
            emphasis: Yields::default(),
            role: CityRole::Bastion,
            pressure: 0.6,
            halt_growth: false,
        },
    );
    let besieged = game.citizen_strategy(city);
    assert!(besieged.weights.production > approached.weights.production);
    // ⚠ A Bastion wants hammers and KEEPS GROWING. The opposite -- cutting
    // its food weight and refusing a growth surplus -- reads as obviously
    // correct and is the single mechanism the per-rung bisect convicted:
    // isolated over 120 paired maps it scores 43.8%, Elo -44 at p=0.0107,
    // and costs a fifth of the empire's cities. A besieged city that stops
    // growing does not become safer, only permanently smaller.
    assert_eq!(
        besieged.food_target, calm.food_target,
        "a bastion must not trade away its own growth"
    );
    assert_eq!(besieged.weights.food, calm.weights.food);

    game.players[0].city_directives.insert(
        city,
        CityDirective {
            emphasis: Yields::default(),
            role: CityRole::Bastion,
            pressure: 0.6,
            halt_growth: true,
        },
    );
    let halted = game.citizen_strategy(city);
    assert!(halted.weights.food < calm.weights.food);
    assert_eq!(
        halted.food_target,
        2.0 * game.cities[&city].pop as f64,
        "the frozen control still expresses the measured-worse stance"
    );
    // Nutrition is never traded away, even under the losing stance.
    assert!(halted.food_target >= 2.0 * game.cities[&city].pop as f64);
}

#[test]
fn city_pressure_ignores_a_hidden_hostile_inside_its_radius() {
    let mut game = Game::new_full(2, 30, 18, 411_005, 120, 0, false);
    for unit in game.player_unit_ids(1) {
        game.remove_unit(unit);
    }
    let city = found_test_city(&mut game, 0);
    let city_pos = game.cities[&city].pos;
    game.at_war.insert((0, 1));

    let visible = game.player_visibility(0);
    let candidates =
        game.wdisk(city_pos, 6)
            .into_iter()
            .filter(|position| {
                *position != city_pos
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .collect::<Vec<_>>();
    let hidden = candidates
        .iter()
        .copied()
        .find(|position| !visible.contains(position))
        .expect("test city has a hidden passable tile within pressure radius");
    let seen = candidates
        .iter()
        .copied()
        .find(|position| visible.contains(position))
        .expect("test city has a visible passable tile within pressure radius");

    let hidden_warrior = game.spawn_test_unit("warrior", 1, hidden);
    assert_eq!(
        AdvancedAi::city_pressure(&game, 0, city),
        0.0,
        "an unseen hostile must not contribute city pressure"
    );
    game.remove_unit(hidden_warrior);

    game.spawn_test_unit("warrior", 1, seen);
    assert!(
        AdvancedAi::city_pressure(&game, 0, city) > 0.0,
        "the same force must count once it is visible"
    );
}

#[test]
fn campaign_city_score_uses_the_last_seen_city_combat_state() {
    let mut game = Game::new_full(2, 30, 18, 411_007, 120, 0, false);
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("second player has a settler");
    game.current = 1;
    game.apply(1, &Action::FoundCity { unit: settler })
        .expect("foreign city can be founded");
    let city = game.player_city_ids(1)[0];
    let city_pos = game.cities[&city].pos;
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }

    let observer = game.spawn_test_unit("scout", 0, city_pos);
    let mut ai = AdvancedAi::new();
    ai.belief.observe(&game, 0);
    assert!(
        ai.remembered_city(city).is_some(),
        "the City Center was seen"
    );
    game.remove_unit(observer);
    assert!(
        !game.player_visibility(0).contains(&city_pos),
        "the City Center returns to fog before its live state changes"
    );

    let before = ai.campaign_city_value(&game, 0, &game.cities[&city], GrandStrategy::Conquest);
    {
        let target = game.cities.get_mut(&city).unwrap();
        target.hp = 1;
        target.wall_hp = 0;
    }
    game.spawn_test_unit("giant_death_robot", 1, city_pos);
    let after = ai.campaign_city_value(&game, 0, &game.cities[&city], GrandStrategy::Conquest);

    assert_eq!(
        before, after,
        "a hidden heal, breach, or garrison cannot rewrite the remembered campaign score"
    );
}

/// ★★★★ A camp that stands for 130 turns (civvis-20260816T200454Z): the
/// home guard's recall budget is half the army with the garrison charged
/// against it — a three-unit peacetime army with one unit in the capital
/// has a cap of zero — and the camp ranks below every raider inside the
/// six-tile ring, which with a camp raising raiders is always. See
/// `BasicAi::camp_party`. In peacetime the whole field army answers: with
/// one unit garrisoned and two in the field, both field units get an
/// objective, and with a raider five tiles out and the camp at the edge of
/// the raider radius, the camp — ranked as a raider three tiles out — is
/// answered first and the raider by the next unit; a raider at the gates
/// still comes first; a scout is never sent; the withheld arm keeps its cap
/// of zero.
///
/// ⚠ The camp sat at seven tiles until 2026-08-21, which only reached the
/// guard because `enable_live_bridge_universe` also set the nine-tile
/// `camp-reach`. That gene left the code with the ranking's bottom ten (it
/// was already withheld at deployment, so this is the radius the shipped
/// seat has been playing all along); the camp moved inside the raider
/// radius so this test measures the party and not the reach. ⚠ Inside that
/// radius a held camp is TWO threat rows — the camp and the raider standing
/// on it — each sized to the same defender, so the party doubles. That
/// double-count is `barbarian_response_objective`'s, not the party's; naming it
/// here rather than tuning a number nobody could explain later.
#[test]
fn in_peacetime_the_whole_field_army_answers_and_the_camp_outranks_the_countryside() {
    let mut game = Game::new_full(2, 30, 20, 90_078, 60, 0, true);
    for player in 0..2 {
        let settler = game
            .player_unit_ids(player)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each player opens with a settler");
        game.current = player;
        game.apply(player, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for player in 0..2 {
        for uid in game.player_unit_ids(player) {
            game.remove_unit(uid);
        }
    }
    let barb = game.barb_pid.expect("a barbarian-seated game has barb_pid");
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        if game.units[&uid].owner == barb {
            game.remove_unit(uid);
        }
    }
    game.barb_camps.clear();
    game.current = 0;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let open = |g: &Game, pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            && g.city_at(pos).is_none()
            && g.unit_ids_at(pos).is_empty()
    };
    let ring_at = |g: &Game, distance: i32| -> Vec<Pos> {
        let mut ring: Vec<Pos> = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| g.wdist(*pos, home) == distance && open(g, *pos))
            .collect();
        ring.sort_unstable();
        ring
    };
    let camp = ring_at(&game, 6)[0];
    game.barb_camps.insert(camp, game.turn);
    game.map.tiles.get_mut(&camp).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    // A spearman holds the camp: the party is sized to it, so one warrior
    // is not enough.
    let _defender = game.spawn_test_unit("spearman", barb, camp);
    // Four warriors — one in the capital, three a tile out — and a scout.
    let mut field: Vec<u32> = vec![game.spawn_test_unit("warrior", 0, home)];
    let field_ring: Vec<Pos> = ring_at(&game, 1);
    field.extend(
        field_ring
            .iter()
            .take(3)
            .map(|pos| game.spawn_test_unit("warrior", 0, *pos)),
    );
    let scout = game.spawn_test_unit("scout", 0, ring_at(&game, 2)[0]);
    let objectives = |ai: &AdvancedAi, g: &Game| -> Vec<Option<Pos>> {
        field
            .iter()
            .map(|uid| ai.base.barbarian_response_objective(g, 0, *uid, &[barb]))
            .collect()
    };

    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    assert!(live.camp_party(), "the live seat carries the party");
    let sent = objectives(&live, &game);
    assert_eq!(
        sent.iter().filter(|o| **o == Some(camp)).count(),
        4,
        "a spearman-held camp inside the raider radius draws two parties of two — \
         one for the camp, one for the raider standing on it, each sized to the \
         same spearman (25 × 1.25 = 31 > one warrior's 20): {sent:?}"
    );
    assert_eq!(
        live.base
            .barbarian_response_objective(&game, 0, scout, &[barb]),
        None,
        "a scout is not sent to clear a camp"
    );

    // The withheld arm sizes a camp party at zero — exactly one unit —
    // and would send nobody at all had the capital's warrior been counted
    // as garrison (the measured game: floor(3 × 0.5) − 1 = 0).
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge_universe();
    withheld.disable_camp_party();
    let held = objectives(&withheld, &game);
    assert!(
        held.iter().filter(|o| **o == Some(camp)).count() <= 1,
        "the withheld arm sends at most one unit to a camp: {held:?}"
    );

    // A raider five tiles out ranks below the camp; one at the gates above.
    let far_pos = ring_at(&game, 5)
        .into_iter()
        .find(|pos| game.wdist(*pos, camp) >= 3)
        .expect("open ground five out, away from the camp");
    let far = game.spawn_test_unit("warrior", barb, far_pos);
    let sent = objectives(&live, &game);
    assert!(
        sent.contains(&Some(camp)) && sent.contains(&Some(far_pos)),
        "the camp is answered before a raider in the countryside, and the raider by \
             the next unit: {sent:?}"
    );
    game.remove_unit(far);
    let gate_pos = ring_at(&game, 2)
        .into_iter()
        .find(|pos| game.unit_ids_at(*pos).is_empty())
        .expect("open ground at the gates");
    let _gate = game.spawn_test_unit("warrior", barb, gate_pos);
    let sent = objectives(&live, &game);
    assert!(
        sent.contains(&Some(gate_pos)),
        "a raider at the gates is answered first: {sent:?}"
    );

    assert!(!AdvancedAi::new().camp_party());
    assert!(!AdvancedAi::legacy().camp_party());
}

/// Remove construction-time barbarians from a non-barbarian fixture. Production
/// tests that are about culture, science, or wartime ceilings should not have
/// their queue changed by a random camp that happens to spawn near the city;
/// barbarian-specific tests install their own camps and units explicitly.
fn clear_barbarian_fixture(game: &mut Game) {
    if let Some(barb) = game.barb_pid {
        for uid in game
            .units
            .values()
            .filter(|unit| unit.owner == barb)
            .map(|unit| unit.id)
            .collect::<Vec<_>>()
        {
            game.remove_unit(uid);
        }
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    game.barb_camp_guards.clear();
    game.barb_scout_homes.clear();
    game.barb_scout_targets.clear();
    game.barb_camp_targets.clear();
    game.barb_alerted_until.clear();
}

/// Board for the camp-errand pins: two founded capitals, no stray units,
/// no camps, `current = 0`. Returns the game, player 0's capital, and a
/// placer for open ground at an exact distance from it.
/// ★★★★★ WE DO NOT LOSE THE FIGHTS; WE DO NOT TAKE ENOUGH OF THEM.
///
/// MEASURED over every live run since the melee bridge was repaired (#2223),
/// from `combat` events: our melee attacks **kill 119 of 225 (53 %) and lose
/// the attacker 6 times (2.7 %)**; our ranged attacks kill 34 of 65 and have
/// **never** lost the attacker. Our swings are good. The barbarians simply
/// take **867 attacks against our 290**, which is why the early window trades
/// at 0.71 in their favour.
///
/// `attack_threshold` prices a raider the way it prices Persia. It is not the
/// same fight: no war weariness, no retaliation invited, no peace to lose, the
/// camp respawns whatever we do, and killing the unit is the only exit from
/// the zone-of-control lock that strands our Settlers. `barbarian_bargain` is
/// that difference as one number.
#[test]
fn a_raider_is_cheaper_to_attack_than_a_major_and_only_for_a_soldier() {
    let (mut game, home) = camp_bounty_board(90_080);
    let barb = game.barb_pid.unwrap();
    let ring = open_ground_at(&game, home, 4);
    let beside = *crate::hex::neighbors(ring)
        .iter()
        .find(|pos| {
            game.map
                .get(**pos)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.unit_ids_at(**pos).is_empty()
                && game.city_at(**pos).is_none()
        })
        .expect("open ground beside the ring tile");
    let soldier = game.spawn_test_unit("warrior", 0, ring);
    let raider = game.spawn_test_unit("warrior", barb, beside);

    let mut plain = AdvancedAi::new();
    plain.base.barbarian_bargain = false;
    let mut priced = AdvancedAi::new();
    priced.base.barbarian_bargain = true;
    let full = plain.base.attack_threshold(&game, soldier, beside);
    let cheap = priced.base.attack_threshold(&game, soldier, beside);
    assert_eq!(
        full - cheap,
        crate::ai::BARBARIAN_BARGAIN_DISCOUNT,
        "attacking a raider must cost exactly the discount less"
    );

    // A rival's unit on the same tile is priced at full: this is about who the
    // enemy is, not about the tile.
    game.remove_unit(raider);
    let rival = game.spawn_test_unit("warrior", 1, beside);
    assert_eq!(
        priced.base.attack_threshold(&game, soldier, beside),
        plain.base.attack_threshold(&game, soldier, beside),
        "a major's unit is the same price with the gene on"
    );

    // ⚠ And it must not turn a Scout into a casualty. The Recon doctrine adds
    // +14; an 8-point discount must leave that term firmly positive.
    // The Recon doctrine term is +14, and the discount must never cancel it or
    // a Scout would be talked into a fight it cannot win.
    game.remove_unit(rival);
    let mut scout_priced = AdvancedAi::new();
    scout_priced.base.barbarian_bargain = true;
    let scout = game.spawn_test_unit("scout", 0, ring);
    let raider_again = game.spawn_test_unit("warrior", barb, beside);
    assert!(
        scout_priced.base.attack_threshold(&game, scout, beside) > 0.0,
        "a Scout must still be priced out of attacking a raider"
    );
    let _ = raider_again;
}

/// ★★★★★ WE ANSWER SLINGERS AND ARCHERS WITH SPEARMEN.
///
/// `barbarian_defense_item` asks for a melee-capable land defender whatever the
/// ring is made of. MEASURED across every live run since the melee bridge was
/// repaired: the barbarians take **45 % of their 867 attacks ranged** while we
/// take **22 % of our 290** that way — and ranged is the safe half of the
/// board. Our 65 ranged attacks killed 34 and lost the attacker **zero** times;
/// our 225 melee attacks killed 119 and lost 6. A Spearman walking at an Archer
/// eats the shot going in and the counter on arrival.
#[test]
fn a_ring_of_shooters_is_answered_by_a_shooter_and_a_melee_ring_is_not() {
    let ranged_answer = |shooters: usize, brawlers: usize, gene: bool| -> Option<String> {
        let (mut game, home) = camp_bounty_board(90_080);
        let barb = game.barb_pid.unwrap();
        let cid = game.player_city_ids(0)[0];
        let mut ring: Vec<Pos> = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                game.wdist(*pos, home) == 2
                    && game.map.get(*pos).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
                    && game.unit_ids_at(*pos).is_empty()
                    && game.city_at(*pos).is_none()
            })
            .collect();
        ring.sort_unstable();
        for (placed, kind) in std::iter::repeat_n("archer", shooters)
            .chain(std::iter::repeat_n("warrior", brawlers))
            .enumerate()
        {
            let pos = ring[placed];
            game.spawn_test_unit(kind, barb, pos);
        }
        let mut ai = AdvancedAi::new();
        ai.base.barbarian_ranged_answer = gene;
        match ai.base.barbarian_defense_item(&game, 0, cid) {
            Some(Item::Unit { unit }) => Some(unit.to_string()),
            _ => None,
        }
    };
    let (probe, _) = camp_bounty_board(90_080);
    let shoots = |name: &str| {
        probe
            .rules
            .units
            .iter()
            .find(|(key, _)| key.as_str() == name)
            .map(|(_, spec)| spec.has_ranged_attack())
            .unwrap_or(false)
    };
    let shooter_ring = ranged_answer(2, 0, true).expect("a ring of archers asks for a defender");
    assert!(
        shoots(&shooter_ring),
        "a ring of shooters must be answered by a shooter, got {shooter_ring}"
    );
    let same_ring_without = ranged_answer(2, 0, false).expect("still asks for a defender");
    assert!(
        !shoots(&same_ring_without),
        "without the gene the historical melee answer stands, got {same_ring_without}"
    );
    // A melee ring keeps the melee answer with the gene ON: this changes WHICH
    // defender, never how many, and only when the ring is genuinely shooters.
    let brawler_ring = ranged_answer(0, 2, true).expect("a melee ring asks for a defender");
    assert!(
        !shoots(&brawler_ring),
        "a melee ring must keep its melee answer, got {brawler_ring}"
    );
}

fn camp_bounty_board(seed: u64) -> (Game, Pos) {
    let seed = crate::rng::fixture_seed(&format!("CAMPBOUNTY{seed}"), seed);
    let mut game = Game::new_full(2, 30, 20, seed, 120, 0, true);
    for player in 0..2 {
        let settler = game
            .player_unit_ids(player)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each player opens with a settler");
        game.current = player;
        game.apply(player, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for player in 0..2 {
        for uid in game.player_unit_ids(player) {
            game.remove_unit(uid);
        }
    }
    let barb = game.barb_pid.expect("a barbarian-seated game has barb_pid");
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        if game.units[&uid].owner == barb {
            game.remove_unit(uid);
        }
    }
    game.barb_camps.clear();
    game.current = 0;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    (game, home)
}

fn open_ground_at(game: &Game, home: Pos, distance: i32) -> Pos {
    let open = |pos: Pos| {
        game.map
            .get(pos)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            && game.city_at(pos).is_none()
            && game.unit_ids_at(pos).is_empty()
    };
    let mut ring: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.wdist(*pos, home) == distance && open(*pos))
        .collect();
    ring.sort_unstable();
    ring.into_iter()
        .next()
        .expect("open ground at the distance")
}

/// The errand's own gates, pinned at the function: a major war stands it
/// down, a scout is never a bounty hunter, an outmatched hunter declines,
/// and the claim ledger caps the party at two camps with one hunter each.
#[test]
fn the_camp_errand_stands_down_for_war_recon_and_bad_trades() {
    let (mut game, home) = camp_bounty_board(90_080);
    let barb = game.barb_pid.unwrap();
    let near = open_ground_at(&game, home, 4);
    game.barb_camps.insert(near, game.turn + 1_000);
    game.map.tiles.get_mut(&near).unwrap().improvement = Some(crate::name!("barbarian_camp"));

    let mut ai = AdvancedAi::new();
    ai.enable_camp_bounty();
    let hunter = game.spawn_test_unit("swordsman", 0, home);
    assert_eq!(
        ai.base.camp_bounty_target(&game, 0, hunter),
        Some(near),
        "an empty camp four tiles out is the errand"
    );

    // A scout is never a bounty hunter, even though an empty camp prices
    // above the recon attack threshold.
    let scout = game.spawn_test_unit("scout", 0, home);
    assert_eq!(ai.base.camp_bounty_target(&game, 0, scout), None);

    // An outmatched hunter declines the guarded camp.
    game.spawn_test_unit("musketman", barb, near);
    let mut fresh = AdvancedAi::new();
    fresh.enable_camp_bounty();
    assert_eq!(
        fresh.base.camp_bounty_target(&game, 0, hunter),
        None,
        "a swordsman does not trade into a fortress-era guard"
    );

    // A major war stands the whole errand down.
    let guard = game.unit_ids_at(near)[0];
    game.remove_unit(guard);
    let mut wartime = AdvancedAi::new();
    wartime.enable_camp_bounty();
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    assert_eq!(wartime.base.camp_bounty_target(&game, 0, hunter), None);
    game.at_war.remove(&(0, 1));
    game.at_war.remove(&(1, 0));

    // Two camps, three hunters: each camp gets one hunter, the third unit
    // keeps its ordinary job.
    let far = open_ground_at(&game, home, 5);
    game.barb_camps.insert(far, game.turn + 1_000);
    game.map.tiles.get_mut(&far).unwrap().improvement = Some(crate::name!("barbarian_camp"));
    let second = game.spawn_test_unit("swordsman", 0, home);
    let third = game.spawn_test_unit("swordsman", 0, home);
    let mut party = AdvancedAi::new();
    party.enable_camp_bounty();
    let first_claim = party.base.camp_bounty_target(&game, 0, hunter);
    let second_claim = party.base.camp_bounty_target(&game, 0, second);
    assert_eq!(first_claim, Some(near));
    assert_eq!(second_claim, Some(far));
    assert_eq!(
        party.base.camp_bounty_target(&game, 0, third),
        None,
        "two claims is the whole party"
    );

    assert!(!AdvancedAi::new().base.camp_bounty);
    assert!(!AdvancedAi::legacy().base.camp_bounty);
}

/// The adjacent camp clear ships default-ON, but this gate keeps the controller
/// treatment outside `AdvancedAi::legacy()` — the frozen anchor whose
/// fingerprint `advanced_v1_plays_the_same_game_it_always_did` pins — exactly
/// like `naval_recon`. A shared world rule may still own a protocol bump; this
/// withhold arm prices the current-controller treatment instead.
#[test]
fn the_adjacent_camp_clear_cannot_reach_the_frozen_anchor() {
    assert!(
        !AdvancedAi::legacy().adjacent_camp_clear(),
        "this controller treatment must stay outside the frozen anchor; an \
         anchor move needs a protocol decision owned by the world rule"
    );
    assert!(AdvancedAi::new().adjacent_camp_clear());
}

/// The dedicated barbarian response before the campaign march, mirroring the
/// Basic step's precedence.
#[test]
fn a_barbarian_raider_at_home_is_answered_without_a_major_war() {
    let seed = crate::rng::fixture_seed("RAIDERATHOME", 90_078);
    let mut game = Game::new_full(2, 30, 20, seed, 60, 0, true);
    for player in 0..2 {
        let settler = game
            .player_unit_ids(player)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each player opens with a settler");
        game.current = player;
        game.apply(player, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for player in 0..2 {
        for uid in game.player_unit_ids(player) {
            game.remove_unit(uid);
        }
    }
    let barb = game.barb_pid.expect("a barbarian-seated game has barb_pid");
    // Clear construction-time barbarians so the scenario holds exactly the
    // raider under test.
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        if game.units[&uid].owner == barb {
            game.remove_unit(uid);
        }
    }
    game.current = 0;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let open = |g: &Game, pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            && g.city_at(pos).is_none()
            && g.unit_ids_at(pos).is_empty()
    };
    // Inside the home ring, outside the garrison alarm: the field
    // response, not the city garrison, is what must answer.
    let raider_at = game
        .wdisk(home, crate::ai::HOME_THREAT_RADIUS - 1)
        .into_iter()
        .filter(|pos| {
            open(&game, *pos) && game.wdist(*pos, home) > crate::ai::GARRISON_ALERT_RADIUS
        })
        .min()
        .expect("the home ring has open land");
    game.spawn_test_unit("warrior", barb, raider_at);
    // Three tiles out: the first step toward the raider is unambiguously
    // safe (still outside a warrior's move-and-attack reach), so a mover
    // that received the objective has no cautious reason to hold.
    let soldier_at = game
        .wdisk(raider_at, 3)
        .into_iter()
        .filter(|pos| open(&game, *pos) && game.wdist(*pos, raider_at) == 3)
        .min()
        .expect("open land three tiles from the raider");
    let soldier = game.spawn_test_unit("warrior", 0, soldier_at);

    assert!(
        BasicAi::barbarian_presence_at_home_with_camp_radius(
            &game,
            0,
            crate::ai::HOME_THREAT_RADIUS
        ),
        "precondition: the raider stands within the home threat radius"
    );
    assert!(
        !game
            .players
            .iter()
            .any(|p| p.id != 0 && !p.is_barbarian && game.is_at_war(0, p.id)),
        "precondition: no major war is running, which is exactly when the \
             old enemy list went empty"
    );

    // The step is exercised directly, the way the relief-column test does:
    // this is a test of the enemy list and the objective ordering, not of
    // battlefront vision, and a spawned raider starts fogged.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    ai.battlefront_observation = false;
    assert_eq!(
        ai.base
            .barbarian_response_objective(&game, 0, soldier, &[barb]),
        Some(raider_at),
        "the dedicated barbarian response must claim this unit without a major war"
    );
    let acted = ai.advanced_military_step(&mut game, 0, soldier, &plan);
    assert!(
        acted,
        "the soldier must act on the raider rather than fall through to \
             the peacetime path"
    );

    let closed = game
        .units
        .get(&soldier)
        .is_some_and(|unit| game.wdist(unit.pos, raider_at) < 3);
    let answered = game
        .units
        .values()
        .find(|unit| unit.owner == barb)
        .map(|raider| raider.hp < 100)
        .unwrap_or(true);
    assert!(
        closed || answered,
        "a raider pillaging at home must draw the soldier in or take a hit; \
             the soldier stood at {:?} with the raider untouched at {raider_at:?}",
        game.units.get(&soldier).map(|unit| unit.pos)
    );
}

/// A kill that is already legal this turn is not a campaign order.  In
/// particular, a barbarian need not be inside the bounded response list:
/// leaving a one-health raider alive beside an available Warrior is never the
/// staging discipline this controller is trying to preserve.
#[test]
fn immediate_kill_priority_finishes_barbarians_and_wartime_units() {
    let mut game = Game::new_full(2, 30, 20, 90_079, 60, 0, true);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each major starts with a Settler");
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("fixture capitals must be founded");
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    let barb = game.barb_pid.expect("a barbarian-seated game has barb_pid");
    game.current = 0;
    game.at_war.insert((0, 1));

    let mut open: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(**pos).is_none()
                && game.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .collect();
    open.sort_unstable();
    let (civ_target, civ_attacker_at) = open
        .iter()
        .copied()
        .find_map(|target| {
            game.nbrs(target)
                .into_iter()
                .find(|attacker| open.contains(attacker))
                .map(|attacker| (target, attacker))
        })
        .expect("fixture needs an adjacent open civ duel");
    let (barb_target, barb_attacker_at) = open
        .iter()
        .copied()
        .filter(|target| {
            game.wdist(*target, civ_target) > 4 && game.wdist(*target, civ_attacker_at) > 4
        })
        .find_map(|target| {
            game.nbrs(target)
                .into_iter()
                .find(|attacker| {
                    open.contains(attacker)
                        && game.wdist(*attacker, civ_target) > 4
                        && game.wdist(*attacker, civ_attacker_at) > 4
                })
                .map(|attacker| (target, attacker))
        })
        .expect("fixture needs a separate adjacent barbarian duel");
    let enemy_reserve_at = open
        .iter()
        .copied()
        .find(|position| {
            [civ_target, civ_attacker_at, barb_target, barb_attacker_at]
                .iter()
                .all(|other| game.wdist(*position, *other) > 6)
        })
        .expect("fixture needs a distant enemy survivor");

    let civ_attacker = game.spawn_test_unit("warrior", 0, civ_attacker_at);
    let barb_attacker = game.spawn_test_unit("warrior", 0, barb_attacker_at);
    let wartime_target = game.spawn_test_unit("warrior", 1, civ_target);
    let barbarian_target = game.spawn_test_unit("warrior", barb, barb_target);
    game.spawn_test_unit("warrior", 1, enemy_reserve_at);
    game.units.get_mut(&wartime_target).unwrap().hp = 1;
    game.units.get_mut(&barbarian_target).unwrap().hp = 1;
    assert!(
        game.is_at_war(0, 1),
        "the civilization target is a war enemy"
    );
    assert!(
        game.is_at_war(0, barb),
        "barbarians are hostile without a declaration"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    let legal = game.legal_actions_within(0, ActionFamilies::UNITS);
    let finished = ai.prioritize_immediate_kills(&mut game, 0, &plan);
    assert_eq!(
        finished, 2,
        "each available positive exchange must finish its removable target; \
         legal={legal:?}, log={:?}",
        game.log
    );
    assert!(!game.units.contains_key(&wartime_target));
    assert!(!game.units.contains_key(&barbarian_target));
    let finishers = [civ_attacker, barb_attacker];
    assert!(
        game.log
            .iter()
            .filter(|(_, action)| {
                matches!(action, Action::Attack { unit, target }
                if finishers.contains(unit) && [civ_target, barb_target].contains(target))
            })
            .count()
            >= 2,
        "the kills must be combat strikes, not a movement side effect: {:?}",
        game.log
    );
}

/// The full unit-turn pipeline must take the same finish before its normal
/// barbarian campaign filter runs.  A distant raider is deliberately not a
/// barbarian-response objective, but an adjacent one-hit kill is still immediate
/// combat rather than a request to start chasing camps across the map.
#[test]
fn advanced_turn_finishes_a_distant_barbarian_before_campaign_filtering() {
    let mut game = Game::new_full(2, 30, 20, 90_080, 60, 0, true);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each major starts with a Settler");
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("fixture capitals must be founded");
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    game.current = 0;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let barb = game.barb_pid.expect("a barbarian-seated game has barb_pid");
    let target =
        game.map
            .tiles
            .iter()
            .filter(|(position, tile)| {
                game.wdist(**position, home) > crate::ai::HOME_THREAT_RADIUS + 1
                    && game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && game.city_at(**position).is_none()
                    && game.unit_ids_at(**position).is_empty()
            })
            .map(|(position, _)| *position)
            .find(|target| {
                game.nbrs(*target).into_iter().any(|attacker| {
                    game.map.get(attacker).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    }) && game.city_at(attacker).is_none()
                })
            })
            .expect("fixture needs a distant open barbarian duel");
    let attacker_at = game
        .nbrs(target)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.city_at(*position).is_none()
        })
        .expect("target needs a passable melee tile");
    let attacker = game.spawn_test_unit("warrior", 0, attacker_at);
    let raider = game.spawn_test_unit("warrior", barb, target);
    game.units.get_mut(&raider).unwrap().hp = 1;
    assert!(
        !BasicAi::barbarian_presence_at_home_with_camp_radius(
            &game,
            0,
            crate::ai::HOME_THREAT_RADIUS
        ),
        "the raider must stay outside the normal bounded barbarian target list"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    ai.advanced_units(&mut game, 0, &plan);

    assert!(!game.units.contains_key(&raider));
    assert!(
        game.log.iter().any(|(_, action)| {
            matches!(action, Action::Attack { unit, target: struck }
                if *unit == attacker && *struck == target)
        }),
        "the full Advanced turn must issue the distant finishing strike: {:?}",
        game.log
    );
}

/// ★★★★★ A HOME RAIDER MUST NOT FREEZE THE REST OF A PRE-WAR ARMY.
///
/// The live bridge intentionally puts the barbarian seat in `enemies`
/// while a raider threatens a city. That made the controller leave the
/// `enemies.is_empty()` branch, which contains `campaign_staging_step`.
/// Consequently, the bounded barbarian-response assignment did not merely claim
/// its responder: it paused every unclaimed assault unit until the raider
/// disappeared. On live run `civvis-20260815T190904Z`, Rome held off its
/// Netherlands declaration from turns 95 through 104 despite 337--462
/// power against 69--76, while home raiders remained in range.
#[test]
fn a_distant_campaign_unit_stays_staged_while_barbarians_are_at_home() {
    let mut game = Game::new_full(2, 30, 20, 90_078, 120, 0, true);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }

    let mut land: Vec<Pos> = game.map.tiles.keys().copied().collect();
    land.sort();
    let mut sites = None;
    'find_sites: for home in &land {
        for objective in &land {
            if game.wdist(*home, *objective) >= 16
                && game.wdisk(*home, crate::ai::HOME_THREAT_RADIUS).len() >= 24
                && game.wdisk(*objective, 4).len() >= 18
            {
                sites = Some((*home, *objective));
                break 'find_sites;
            }
        }
    }
    let (home, objective_site) = sites.expect("the map has separated interior city sites");
    for (player, site) in [(0, home), (1, objective_site)] {
        game.current = player;
        let settler = game.spawn_test_unit("settler", player, site);
        game.apply(player, &Action::FoundCity { unit: settler })
            .expect("each chosen site can found a city");
    }
    game.current = 0;
    game.record_contact(0, 1);
    let target_city = game.player_city_ids(1)[0];
    let objective = game.cities[&target_city].pos;
    let barb = game.barb_pid.expect("a barbarian-seated game has barb_pid");
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        if game.units[&uid].owner == barb {
            game.remove_unit(uid);
        }
    }
    let open = |g: &Game, pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            && g.city_at(pos).is_none()
            && g.unit_ids_at(pos).is_empty()
    };
    let raider_at = game
        .wdisk(home, crate::ai::HOME_THREAT_RADIUS - 1)
        .into_iter()
        .filter(|pos| open(&game, *pos))
        .max_by_key(|pos| (game.wdist(*pos, objective), *pos))
        .expect("the home ring has an open land tile");
    game.spawn_test_unit("warrior", barb, raider_at);
    let staging_at = game
        .wdisk(objective, 4)
        .into_iter()
        .filter(|pos| {
            open(&game, *pos)
                && game.wdist(*pos, objective) == 4
                && game.wdist(*pos, raider_at) > 10
                && game.nbrs(*pos).into_iter().any(|next| {
                    game.wdist(next, objective) == 3
                        && game.map.get(next).is_some_and(|tile| {
                            tile.owner_city
                                .and_then(|city| game.cities.get(&city))
                                .is_none_or(|city| city.owner != 1)
                        })
                })
        })
        .max_by_key(|pos| (game.wdist(*pos, raider_at), *pos))
        .expect("a legal staging tile remains outside the home-recall range");
    let assault = game.spawn_test_unit("swordsman", 0, staging_at);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target_city),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    ai.battlefront_observation = false;

    assert!(
        BasicAi::barbarian_presence_at_home_with_camp_radius(
            &game,
            0,
            crate::ai::HOME_THREAT_RADIUS
        ),
        "precondition: the barbarian is inside Rome's home-threat ring"
    );
    assert!(
        ai.campaign_staging_position(&game, 0, 1, assault, objective, staging_at),
        "precondition: the assault unit already occupies a lawful 3--5 staging tile"
    );
    assert_eq!(
        ai.base
            .barbarian_response_objective(&game, 0, assault, &[barb]),
        None,
        "the assault unit is beyond the bounded recall range and stays unclaimed"
    );

    // This is the old fall-through: it treats the foreign city as a
    // tactical destination even though the only actual enemy is the
    // barbarian, and walks a correctly staged unit one tile closer.
    let mut historic = game.clone();
    let historic_ai = ai.clone();
    assert!(
        historic_ai
            .base
            .tactical_step(&mut historic, 0, assault, objective, &[barb], 1),
        "precondition: the old tactical fallback would abandon the staging ring"
    );
    assert_ne!(
        historic.units[&assault].pos, staging_at,
        "the historical fallback must move the staged unit before this regression is meaningful"
    );

    let _ = ai.advanced_military_step(&mut game, 0, assault, &plan);
    assert_eq!(
            game.units[&assault].pos, staging_at,
            "after bounded defenders get first claim, the unclaimed assault unit must hold its campaign staging tile"
        );
    assert!(
            game.units[&assault].fortified,
            "the campaign staging order must claim and hold the assault unit while the home raider is active"
        );
    assert!(
        !game.is_at_war(0, 1),
        "the pre-war staging treatment must not open the major war itself"
    );
}

/// A passable, empty land tile exactly `distance` from `home`, at least
/// `clear` hexes from every `(tile, clear)` in `away`, with at least `room`
/// such tiles beside it; lowest coordinates first so the pick is
/// deterministic.
fn clear_land_at(game: &Game, home: Pos, distance: i32, away: &[(Pos, i32)], room: usize) -> Pos {
    let open = |pos: Pos| {
        game.map.get(pos).is_some_and(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(pos).is_none()
                && game.unit_ids_at(pos).is_empty()
        })
    };
    let mut candidates: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.wdist(*pos, home) == distance && open(*pos))
        .filter(|pos| {
            away.iter()
                .all(|(other, clear)| game.wdist(*pos, *other) >= *clear)
        })
        .filter(|pos| {
            game.nbrs(*pos)
                .into_iter()
                .filter(|beside| open(*beside))
                .count()
                >= room
        })
        .collect();
    candidates.sort_unstable();
    *candidates
        .first()
        .unwrap_or_else(|| panic!("no clear land tile {distance} hexes from {home:?}"))
}

/// An empty land neighbour of `of`, lowest coordinates first.
fn clear_land_beside(game: &Game, of: Pos, not: &[Pos]) -> Pos {
    let mut candidates: Vec<Pos> = game
        .nbrs(of)
        .into_iter()
        .filter(|pos| {
            game.map.get(*pos).is_some_and(|tile| {
                game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && game.city_at(*pos).is_none()
                    && game.unit_ids_at(*pos).is_empty()
            }) && !not.contains(pos)
        })
        .collect();
    candidates.sort_unstable();
    *candidates
        .first()
        .unwrap_or_else(|| panic!("no clear land tile beside {of:?}"))
}

/// ★★★★★ A FOGGED OBJECTIVE IS NOT A DOMINATED ONE.
///
/// `local_strength_ratio` returns `3.0` — its maximum, "we dominate here" —
/// whenever `hostile <= 0.0`, and that condition cannot tell ground we can
/// see and is empty apart from ground we simply cannot see.
/// `blind_objective_strength` repaired the `g.city_at(objective)` term, but
/// an objective that is not a city has nothing left but the *visible*
/// enemy units within six tiles.
///
/// ⚠⚠⚠ Measured on live run `civvis-20260803T200117Z` (finished, t251), by
/// splitting every force-group decision on whether a known enemy city stood
/// on its objective: of **982** decisions, **523 (53.3%)** read the `3.00`
/// sentinel, and **355 of those — 68% — had no city on the objective**, so
/// no repair could reach them. The army read maximum local superiority on
/// more than a third of every decision it made, in a game it lost 343 to
/// 1214 while never once declaring war.
#[test]
fn a_fogged_objective_is_not_a_dominated_one() {
    let mut game = Game::new_full(2, 30, 18, 411_009, 120, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.apply(0, &Action::DeclareWar { player: 1 })
        .expect("the seats can go to war");

    // Any two land tiles far enough apart that our own force cannot see the
    // objective. The objective is deliberately NOT a city: that is the
    // population the existing repair cannot reach.
    let mut land: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    land.sort();
    let objective = land[0];
    let staging = *land
        .iter()
        .find(|pos| game.wdist(**pos, objective) == 5)
        .expect("a land tile five hexes from the objective");

    let ours = game.spawn_test_unit("warrior", 0, staging);
    game.spawn_test_unit("warrior", 1, objective);

    // See it once, then lose sight of it. The enemy never moves and never
    // changes: the only thing that changes is whether we are looking.
    let observer = game.spawn_test_unit("scout", 0, objective);
    let mut ai = AdvancedAi::new();
    ai.belief.observe(&game, 0);
    game.remove_unit(observer);
    assert!(
        !game.player_visibility(0).contains(&objective),
        "the objective must be back in fog, or this measures nothing"
    );

    let units = [ours];
    let enemies = [1usize];

    ai.disable_blind_objective_units();
    let blind = ai.local_strength_ratio(&game, 0, &units, &enemies, objective);
    ai.enable_blind_objective_units();
    let believing = ai.local_strength_ratio(&game, 0, &units, &enemies, objective);

    assert_eq!(
        blind, 3.0,
        "without the repair a fogged objective reads as the maximum — this is \
             the defect, and it fired on 53.3% of force decisions in a live game"
    );
    assert!(
        believing < 3.0,
        "an enemy this controller has SEEN standing on the objective must still \
             count against it once it goes back into fog; got {believing}"
    );
}

#[test]
fn belief_pressure_remembers_a_hidden_contact_without_reading_current_state() {
    let mut game = Game::new_full(2, 30, 18, 411_006, 120, 0, false);
    for unit in game.player_unit_ids(1) {
        game.remove_unit(unit);
    }
    let city = found_test_city(&mut game, 0);
    let city_pos = game.cities[&city].pos;
    game.at_war.insert((0, 1));

    let hidden =
        game.wdisk(city_pos, THREAT_RELIEF_RADIUS)
            .into_iter()
            .find(|position| {
                *position != city_pos
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && !game.player_visibility(0).contains(position)
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("test city has a hidden passable pressure tile");
    let enemy = game.spawn_test_unit("warrior", 1, hidden);
    let scout_candidates =
        game.wdisk(hidden, 2)
            .into_iter()
            .filter(|position| {
                *position != hidden
                    && game.city_at(*position).is_none()
                    && game.unit_ids_at(*position).is_empty()
                    && game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .collect::<Vec<_>>();
    let scout = scout_candidates
        .into_iter()
        .find_map(|position| {
            let scout = game.spawn_test_unit("scout", 0, position);
            let sees_enemy =
                game.player_visibility(0).contains(&hidden) && game.unit_visible_to(enemy, 0);
            if sees_enemy {
                Some(scout)
            } else {
                game.remove_unit(scout);
                None
            }
        })
        .expect("an adjacent scout can observe the hidden pressure tile");

    let mut ai = AdvancedAi::new();
    ai.belief_pressure = true;
    ai.belief.observe(&game, 0);
    assert!(ai.belief.units.contains_key(&enemy));
    let observed = AdvancedAi::city_pressure(&game, 0, city);
    assert!(observed > 0.0, "the scout makes the contact visible");
    assert_eq!(
        ai.belief_city_pressure(&game, 0, city),
        observed,
        "a refreshed visible sighting must not be counted twice"
    );

    game.remove_unit(scout);
    assert!(
        !game.player_visibility(0).contains(&hidden),
        "the contact returns to fog once the scout leaves"
    );
    ai.belief.observe(&game, 0);
    assert_eq!(AdvancedAi::city_pressure(&game, 0, city), 0.0);
    let remembered = ai.belief_city_pressure(&game, 0, city);
    assert!(remembered > 0.0, "a last-seen hostile affects recovery");

    // Deleting the real hidden unit cannot change the memory term: the
    // controller is allowed to know what it saw, not what happened later.
    game.remove_unit(enemy);
    ai.belief.observe(&game, 0);
    assert_eq!(ai.belief_city_pressure(&game, 0, city), remembered);

    game.turn += BELIEF_PRESSURE_HORIZON;
    ai.belief.observe(&game, 0);
    assert_eq!(
        ai.belief_city_pressure(&game, 0, city),
        0.0,
        "a four-turn-old contact cannot sustain a recovery alarm"
    );
}

/// Factual coverage check for the evaluator arm, not an outcome claim.
/// It asks how often a current major's own observation history adds local
/// pressure, and how often that addition changes the recovery selector.
/// Run with `cargo test --profile ci belief_pressure_census -- --ignored
/// --nocapture` before spending a fresh outcome prefix.
#[test]
#[ignore = "factual mechanism census; run explicitly with --nocapture"]
fn belief_pressure_census() {
    let mut city_turns = 0u64;
    let mut memory_city_turns = 0u64;
    let mut memory_only_city_turns = 0u64;
    let mut recovery_changes = 0u64;

    for map in 0..12u64 {
        let mut game = Game::new_full(4, 44, 28, 871_000 + map, 200, 0, false);
        game.set_fog_memory(false);
        let mut fleet = AdvancedAi::fleet(&game);
        for ai in &mut fleet {
            ai.belief_pressure = true;
        }

        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            if !game.players[pid].is_minor && !game.players[pid].is_barbarian {
                // `take_turn` refreshes the live controller at exactly this
                // point. Clone it to audit that imminent calculation
                // without mutating the player who will actually act.
                let mut probe = fleet[pid].clone();
                probe.belief.observe(&game, pid);
                let stock = AdvancedAi::new().threatened_city(&game, pid);
                let remembered = probe.threatened_city(&game, pid);
                recovery_changes += u64::from(stock != remembered);
                for city in game.player_city_ids(pid) {
                    city_turns += 1;
                    let observed = AdvancedAi::city_pressure(&game, pid, city);
                    let pressure = probe.belief_city_pressure(&game, pid, city);
                    if pressure > observed {
                        memory_city_turns += 1;
                    }
                    if observed == 0.0 && pressure > 0.0 {
                        memory_only_city_turns += 1;
                    }
                }
            }
            fleet[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
        }
    }

    println!(
            "belief-pressure census: {memory_city_turns}/{city_turns} city-turns with memory, \
             {memory_only_city_turns}/{city_turns} memory-only, {recovery_changes} recovery changes"
        );
    assert!(
        memory_city_turns > 0,
        "the evaluator arm never receives a hidden remembered contact"
    );
}

/// Census, not an assertion: how often each rung of the role ladder fires
/// over real games, and what share of Bastion stamps are driven by
/// barbarians alone.
///
/// The roles half of `city_strategy` lost 120 maps at Elo -55 while the
/// emphasis half was a clean null, and the empire it produced was smaller
/// in every column (cities 2.14 against 2.77). Two candidate mechanisms
/// survive that: Bastion halting growth on barbarian contact, or
/// Forge/Specialist pulling citizens off food in empires too small for
/// `ROLE_MARGIN` to type meaningfully. Guessing between them once already
/// cost a wrong hypothesis, so this counts instead.
///
/// Run with `cargo test --release role_ladder_census -- --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn role_ladder_census() {
    let mut totals = BTreeMap::<&str, u64>::new();
    let mut lanes = BTreeMap::<&str, u64>::new();
    let mut barbarian_only_bastions = 0u64;
    let mut pressured = 0u64;
    let mut pressure_sum = 0.0f64;
    let mut extra_hammers = 0.0f64;
    // Per-turn means hide minority behaviour, and the settler window is a
    // minority of the game. Band it.
    let mut band_turns = [0u64; 4];
    let mut band_bastions = [0u64; 4];
    let mut city_turns = 0u64;
    let mut halted_pop = 0u64;

    for map in 0..8u64 {
        let mut game = Game::new_full(4, 24, 16, 420_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len())
            .map(|_| {
                let mut ai = AdvancedAi::new();
                ai.city_strategy = true;
                ai.city_strategy_emphasis = false;
                ai
            })
            .collect();
        game.set_fog_memory(false);
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
            if pid != 0 {
                continue;
            }
            if let Some(plan) = ais[0].plan.as_ref() {
                *lanes.entry(plan.strategy.as_str()).or_default() += 1;
            }
            let directives = game.players[0].city_directives.clone();
            for (cid, directive) in &directives {
                let Some(city) = game.cities.get(cid) else {
                    continue;
                };
                city_turns += 1;
                *totals.entry(directive.role.as_str()).or_default() += 1;
                let band = match game.turn {
                    0..=39 => 0,
                    40..=79 => 1,
                    80..=139 => 2,
                    _ => 3,
                };
                band_turns[band] += 1;
                if directive.role == CityRole::Bastion {
                    band_bastions[band] += 1;
                }
                if directive.pressure > 0.0 {
                    pressured += 1;
                    pressure_sum += directive.pressure;
                    extra_hammers += directive.pressure.min(2.0) * 0.80;
                }
                if directive.role != CityRole::Bastion {
                    continue;
                }
                halted_pop += city.pop.max(0) as u64;
                // Recompute the same ratio with barbarians removed. If it
                // falls under the threshold, the only thing that stamped
                // this city a Bastion was a barbarian.
                let major: f64 = game
                    .units
                    .values()
                    .filter(|unit| {
                        unit.owner != 0
                            && !game.players[unit.owner].is_barbarian
                            && game.is_at_war(0, unit.owner)
                    })
                    .filter(|unit| game.wdist(city.pos, unit.pos) <= 6)
                    .filter(|unit| game.rules.units[unit.kind].class == "military")
                    .map(|unit| {
                        crate::game::effective_strength(game.unit_strength(unit, false), unit.hp)
                    })
                    .sum();
                let friendly = game.city_strength(*cid)
                    + game
                        .units
                        .values()
                        .filter(|unit| unit.owner == 0)
                        .filter(|unit| game.wdist(city.pos, unit.pos) <= 6)
                        .filter(|unit| game.rules.units[unit.kind].class == "military")
                        .map(|unit| {
                            crate::game::effective_strength(game.unit_strength(unit, true), unit.hp)
                        })
                        .sum::<f64>();
                if major / friendly.max(1.0) < BASTION_PRESSURE
                    && ais[0].plan.as_ref().and_then(|p| p.threatened_city) != Some(*cid)
                {
                    barbarian_only_bastions += 1;
                }
            }
        }
    }

    let plan_turns: u64 = lanes.values().sum();
    println!("\n=== grand strategy in force, {plan_turns} seat-turns ===");
    for (lane, count) in &lanes {
        println!(
            "  {lane:<12} {count:>6}  ({:>5.1}%)",
            *count as f64 / plan_turns.max(1) as f64 * 100.0
        );
    }
    println!("\n=== role ladder census: {city_turns} city-turns over 8 maps ===");
    for (role, count) in &totals {
        println!(
            "  {role:<12} {count:>6}  ({:>5.1}%)",
            *count as f64 / city_turns.max(1) as f64 * 100.0
        );
    }
    println!(
            "  pressure > 0 on {pressured} of {city_turns} city-turns ({:.1}%), mean {:.2} when it fires",
            pressured as f64 / city_turns.max(1) as f64 * 100.0,
            pressure_sum / pressured.max(1) as f64
        );
    println!(
            "  mean production weight added by pressure across ALL city-turns: +{:.3} (shipped weight is 1.55)",
            extra_hammers / city_turns.max(1) as f64
        );
    for (band, label) in ["t1-39", "t40-79", "t80-139", "t140+"].iter().enumerate() {
        println!(
            "  {label:<8} bastion on {:>4} of {:>5} city-turns ({:>5.1}%)",
            band_bastions[band],
            band_turns[band],
            band_bastions[band] as f64 / band_turns[band].max(1) as f64 * 100.0
        );
    }
    let bastions = totals.get("bastion").copied().unwrap_or(0);
    println!(
        "  of {bastions} bastion stamps, {barbarian_only_bastions} were BARBARIAN-ONLY ({:.1}%)",
        barbarian_only_bastions as f64 / bastions.max(1) as f64 * 100.0
    );
    println!(
            "  population under a growth halt: {halted_pop} citizen-turns ({:.1}% of all city-turns were halted)\n",
            bastions as f64 / city_turns.max(1) as f64 * 100.0
        );
}

#[test]
fn city_pressure_matrix_matches_serial_unit_order_exactly() {
    let mut game = Game::new_full(2, 30, 18, 91_210, 80, 0, false);
    let first = found_test_city(&mut game, 0);
    let second = found_test_city(&mut game, 0);
    let enemy = found_test_city(&mut game, 1);
    game.at_war.insert((0, 1));
    let positions = [
        game.cities[&first].pos,
        game.cities[&second].pos,
        game.cities[&enemy].pos,
    ];
    for index in 0..64 {
        game.spawn_test_unit(
            "warrior",
            usize::from(index % 3 == 2),
            positions[index % positions.len()],
        );
    }
    let cities = [first, second];
    let expected = cities
        .iter()
        .map(|city| AdvancedAi::city_pressure(&game, 0, *city))
        .collect::<Vec<_>>();
    let mut one = AdvancedAi::new();
    one.work_pool = Some(Arc::new(WorkPool::new(1)));
    let mut four = AdvancedAi::new();
    four.work_pool = Some(Arc::new(WorkPool::new(4)));

    assert_eq!(one.city_pressures(&game, 0, &cities), expected);
    assert_eq!(four.city_pressures(&game, 0, &cities), expected);
}

/// Census, not an assertion: how often a city faces a locally competitive
/// hostile force that `production_value`'s `threatened` flag cannot see.
///
/// `threatened` is true only when the city is *the* empire's single worst
/// (`plan.threatened_city` returns one `Option<u32>`) or when it was hit in
/// the last four turns. `threatened_city` additionally gates on
/// `danger >= 0.90`, or `>= 0.45` with a breach or a recent hit against a
/// damaged city. So a second city under siege, or any city with an army
/// standing next to it that has not struck yet, prioritises no defenses at
/// all -- which is exactly what `early_rush`'s doc comment describes as the
/// timing rule that lane plays against.
///
/// Run with `cargo test --release blind_defense_census -- --ignored --nocapture`.
/// Why do we actually lose cities? Autopsy every loss instead of guessing.
///
/// `come_ashore` cut embarked share 15.3% -> 6.3% over 30 paired maps and
/// moved cities lost only 36 -> 33, with two paired Elo A/Bs at -44 and -29
/// (both INCONCLUSIVE). So the water is real but is not what costs us
/// cities. This records the state of each city on the turn BEFORE it was
/// lost, so the binding constraint is measured rather than assumed.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn city_loss_autopsy() {
    let mut lost = 0u64;
    let mut besieged = 0u64; // hp below full: something was shooting it
    let mut full_hp = 0u64; // lost at full hp => not a siege at all
    let mut garrisoned = 0u64; // a combat unit stood on the tile
    let mut help_within_3 = 0u64; // our military within 3 tiles
    let mut help_within_6 = 0u64;
    let mut no_help_at_all = 0u64;
    let mut enemy_adjacent = 0u64;
    let mut our_army_total = 0u64;
    let mut razed = 0u64;
    let mut taken_by_enemy = 0u64;
    let mut taken_by_minor = 0u64;
    let mut flipped_peacefully = 0u64;
    let mut revolted = 0u64;
    let mut enemy_dist_hist = [0u64; 8];
    let mut beyond_alert = 0u64;
    let mut could_strike = 0u64;
    for map in 0..30u64 {
        let mut game = Game::new_full(4, 32, 20, 770_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len())
            .map(|_| {
                let mut ai = AdvancedAi::new();
                ai.enable_live_bridge();
                ai
            })
            .collect();
        game.set_fog_memory(false);
        let mut owned: std::collections::HashSet<u32> =
            game.player_city_ids(0).into_iter().collect();
        // Snapshot of what each city looked like last time we saw it:
        // (pop, food, starving, production, gold, science, districts).
        type CitySnapshot = (i32, i32, bool, i32, i32, i32, usize);
        let mut snap: std::collections::HashMap<u32, CitySnapshot> =
            std::collections::HashMap::new();
        let mut dist_snap: std::collections::HashMap<u32, (i32, i32)> =
            std::collections::HashMap::new();
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
            if pid != 0 {
                continue;
            }
            let now: std::collections::HashSet<u32> = game.player_city_ids(0).into_iter().collect();
            for gone in owned.difference(&now) {
                // Ground truth the live export cannot give: who holds it now.
                // ⚠ A revolt transfers the city to the FREE CITIES player,
                // which we count as at war — so `is_at_war` alone reads a
                // revolt as a conquest. Check `is_free_city` FIRST.
                match game.cities.get(gone).map(|c| c.owner) {
                    None => razed += 1,
                    Some(other) if game.players.get(other).is_some_and(|p| p.is_free_city) => {
                        revolted += 1
                    }
                    Some(other) if game.is_at_war(0, other) => taken_by_enemy += 1,
                    Some(other) if game.players.get(other).is_some_and(|p| p.is_minor) => {
                        taken_by_minor += 1
                    }
                    Some(_) => flipped_peacefully += 1,
                }
                let Some(&(hp, maxhp, garrison, near3, near6, adj, army)) = snap.get(gone) else {
                    continue;
                };
                lost += 1;
                our_army_total += army as u64;
                if let Some(&(ed, reach)) = dist_snap.get(gone) {
                    enemy_dist_hist[(ed.min(7)) as usize] += 1;
                    if ed > crate::ai::GARRISON_ALERT_RADIUS {
                        beyond_alert += 1;
                    }
                    if reach > 0 {
                        could_strike += 1;
                    }
                }
                if hp < maxhp {
                    besieged += 1;
                } else {
                    full_hp += 1;
                }
                if garrison {
                    garrisoned += 1;
                }
                if near3 > 0 {
                    help_within_3 += 1;
                }
                if near6 > 0 {
                    help_within_6 += 1;
                }
                if near6 == 0 {
                    no_help_at_all += 1;
                }
                if adj > 0 {
                    enemy_adjacent += 1;
                }
            }
            owned = now;
            let army = game
                .player_unit_ids(0)
                .into_iter()
                .filter(|u| game.rules.units[game.units[u].kind].class == "military")
                .count();
            for cid in game.player_city_ids(0) {
                let city = &game.cities[&cid];
                let pos = city.pos;
                let hp = city.hp;
                // Cities cap at 200 hp; `Game` clamps to that in its own scoring.
                let maxhp = 200;
                let garrison = game.unit_ids_at(pos).iter().any(|u| {
                    let unit = &game.units[u];
                    unit.owner == 0 && game.rules.units[unit.kind].class == "military"
                });
                let mut near3 = 0;
                let mut near6 = 0;
                let mut adj = 0;
                let mut enemy_dist = 99i32;
                let mut reach = 0i32;
                for unit in game.units.values() {
                    if game.rules.units[unit.kind].class != "military" {
                        continue;
                    }
                    let d = game.wdist(unit.pos, pos);
                    if unit.owner == 0 {
                        if d <= 3 {
                            near3 += 1;
                        }
                        if d <= 6 {
                            near6 += 1;
                        }
                    } else if game.is_at_war(0, unit.owner) {
                        if d <= 1 {
                            adj += 1;
                        }
                        if d < enemy_dist {
                            enemy_dist = d;
                        }
                        // How far this unit could come and still strike.
                        let mv = game.rules.units[unit.kind].moves.max(1.0) as i32;
                        let rng = game.unit_attack_range(unit.id).max(1);
                        if d <= mv + rng {
                            reach += 1;
                        }
                    }
                }
                snap.insert(cid, (hp, maxhp, garrison, near3, near6, adj, army));
                dist_snap.insert(cid, (enemy_dist, reach));
            }
        }
    }
    let garrison_calls = crate::ai::GARRISON_STEP_CALLS.load(std::sync::atomic::Ordering::Relaxed);
    println!("garrison_step reached {garrison_calls} times across the whole census");
    let pct = |n: u64| 100.0 * n as f64 / lost.max(1) as f64;
    println!(
        "cities lost: {lost}  (mean army alive at the moment of loss: {:.1})",
        our_army_total as f64 / lost.max(1) as f64
    );
    println!(
        "  besieged (hp < max) ....... {besieged:>3}  {:>5.1}%",
        pct(besieged)
    );
    println!(
        "  lost at FULL hp ........... {full_hp:>3}  {:>5.1}%  <- not a siege",
        pct(full_hp)
    );
    println!(
        "  an enemy stood ADJACENT ... {enemy_adjacent:>3}  {:>5.1}%",
        pct(enemy_adjacent)
    );
    println!(
        "  had a GARRISON ............ {garrisoned:>3}  {:>5.1}%",
        pct(garrisoned)
    );
    println!(
        "  our military within 3 ..... {help_within_3:>3}  {:>5.1}%",
        pct(help_within_3)
    );
    println!(
        "  our military within 6 ..... {help_within_6:>3}  {:>5.1}%",
        pct(help_within_6)
    );
    println!(
        "  NO military within 6 ...... {no_help_at_all:>3}  {:>5.1}%",
        pct(no_help_at_all)
    );
    println!("NEAREST ENEMY on the last turn we held it:");
    for (d, n) in enemy_dist_hist.iter().enumerate() {
        if *n > 0 {
            let label = if d >= 7 {
                "7+".to_string()
            } else {
                d.to_string()
            };
            println!(
                "    distance {label:<3} .................. {n:>3}  {:>5.1}%",
                pct(*n)
            );
        }
    }
    println!(
        "  BEYOND GARRISON_ALERT_RADIUS ({}) .. {beyond_alert:>3}  {:>5.1}%",
        crate::ai::GARRISON_ALERT_RADIUS,
        pct(beyond_alert)
    );
    println!(
        "  an enemy could MOVE+STRIKE it that turn {could_strike:>3}  {:>5.1}%",
        pct(could_strike)
    );
    println!("WHO HOLDS IT NOW (ground truth the live export cannot give):");
    println!(
        "  REVOLTED to Free Cities (loyalty 0) ... {revolted:>3}  {:>5.1}%",
        pct(revolted)
    );
    println!(
        "  taken by an enemy we are at war with .. {taken_by_enemy:>3}  {:>5.1}%",
        pct(taken_by_enemy)
    );
    println!(
        "  taken by a city-state/minor ........... {taken_by_minor:>3}  {:>5.1}%",
        pct(taken_by_minor)
    );
    println!(
        "  owner changed with NO war (revolt) .... {flipped_peacefully:>3}  {:>5.1}%",
        pct(flipped_peacefully)
    );
    println!(
        "  razed / gone .......................... {razed:>3}  {:>5.1}%",
        pct(razed)
    );
}

/// Does `come_ashore` actually reduce time spent embarked, and does it do
/// so without making units pace the shoreline?
///
/// The paired A/B came back −44 and −29 Elo (both INCONCLUSIVE) on the
/// first version of the fix, while the engine's own refusal ledger says
/// "cannot attack while embarked" is the single largest cause of a thrown
/// away attack. Those two facts only reconcile if the repair costs
/// something the Elo can see. Oscillation is the obvious candidate: pull a
/// unit ashore, let the objective pull it back to sea next turn, and the
/// army burns its movement on the beach.
///
/// `transitions` counts land→water and water→land crossings per unit-life.
/// A fix that works lowers `embarked_share` AND does not raise
/// `transitions`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn come_ashore_census() {
    for &flag in &[false, true] {
        let mut unit_turns = 0u64;
        let mut embarked = 0u64;
        let mut transitions = 0u64;
        let mut attacks_refused_embarked = 0u64;
        let mut cities_lost = 0u64;
        let mut city_damage_turns = 0u64;
        for map in 0..30u64 {
            let mut game = Game::new_full(4, 32, 20, 770_000 + map, 200, 1, false);
            let mut ais: Vec<AdvancedAi> = (0..game.players.len())
                .map(|_| {
                    let mut ai = AdvancedAi::new();
                    ai.enable_live_bridge();
                    if !flag {
                        ai.disable_come_ashore();
                    }
                    ai
                })
                .collect();
            game.set_fog_memory(false);
            let mut was_wet: std::collections::HashMap<u32, bool> =
                std::collections::HashMap::new();
            let mut owned: std::collections::HashSet<u32> =
                game.player_city_ids(0).into_iter().collect();
            let mut prev_hp: std::collections::HashMap<u32, i32> = std::collections::HashMap::new();
            while game.winner.is_none() && game.turn <= game.max_turns {
                let pid = game.current;
                ais[pid].take_turn(&mut game, pid);
                if game.winner.is_none() && game.current == pid {
                    let _ = game.apply(pid, &Action::EndTurn);
                }
                if pid != 0 {
                    continue;
                }
                let now: std::collections::HashSet<u32> =
                    game.player_city_ids(0).into_iter().collect();
                cities_lost += owned.difference(&now).count() as u64;
                owned = now;
                for cid in game.player_city_ids(0) {
                    let hp = game.cities[&cid].hp;
                    if prev_hp.insert(cid, hp).is_some_and(|was| hp < was) {
                        city_damage_turns += 1;
                    }
                }
                for uid in game.player_unit_ids(0) {
                    let unit = &game.units[&uid];
                    if game.rules.units[unit.kind].class != "military"
                        || game.rules.units[unit.kind].domain.as_deref() == Some("sea")
                    {
                        continue;
                    }
                    let wet = game.is_embarked(unit);
                    unit_turns += 1;
                    if wet {
                        embarked += 1;
                        if game.unit_attack_range(uid) >= 1 {
                            attacks_refused_embarked += 1;
                        }
                    }
                    if was_wet.insert(uid, wet).is_some_and(|prev| prev != wet) {
                        transitions += 1;
                    }
                }
            }
        }
        let share = 100.0 * embarked as f64 / unit_turns.max(1) as f64;
        let churn = 1000.0 * transitions as f64 / unit_turns.max(1) as f64;
        println!(
            "come_ashore={flag:<5} unit_turns={unit_turns:<6} embarked={share:>5.1}%  \
                 transitions/1000 unit-turns={churn:>6.1}  \
                 embarked-with-attack={attacks_refused_embarked}  \
                 CITIES_LOST={cities_lost}  city-damage-turns={city_damage_turns}"
        );
    }
}

#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn blind_defense_census() {
    let mut city_turns = 0u64;
    let mut pressed = 0u64;
    let mut pressed_and_blind = 0u64;
    let mut blind_by_band = [0u64; 4];
    let mut band_pressed = [0u64; 4];

    for map in 0..8u64 {
        let mut game = Game::new_full(4, 24, 16, 430_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        game.set_fog_memory(false);
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
            if pid != 0 {
                continue;
            }
            let Some(plan) = ais[0].plan.clone() else {
                continue;
            };
            let band = match game.turn {
                0..=39 => 0,
                40..=79 => 1,
                80..=139 => 2,
                _ => 3,
            };
            for cid in game.player_city_ids(0) {
                city_turns += 1;
                let pressure = AdvancedAi::city_pressure(&game, 0, cid);
                if pressure < BASTION_PRESSURE {
                    continue;
                }
                pressed += 1;
                band_pressed[band] += 1;
                let city = &game.cities[&cid];
                let threatened = plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0
                        && game.turn.saturating_sub(city.last_attacked) <= 4);
                if !threatened {
                    pressed_and_blind += 1;
                    blind_by_band[band] += 1;
                }
            }
        }
    }

    println!("\n=== blind-defense census: {city_turns} city-turns over 8 maps ===");
    println!(
        "  locally competitive hostile force present on {pressed} city-turns ({:.1}%)",
        pressed as f64 / city_turns.max(1) as f64 * 100.0
    );
    println!(
        "  of those, {pressed_and_blind} were INVISIBLE to `threatened` ({:.1}%)",
        pressed_and_blind as f64 / pressed.max(1) as f64 * 100.0
    );
    for (band, label) in ["t1-39", "t40-79", "t80-139", "t140+"].iter().enumerate() {
        println!(
            "  {label:<8} {:>4} pressed, {:>4} blind ({:>5.1}%)",
            band_pressed[band],
            blind_by_band[band],
            blind_by_band[band] as f64 / band_pressed[band].max(1) as f64 * 100.0
        );
    }
    println!();
}

/// Census, not an assertion: what a city actually decides, turn by turn.
///
/// Five arms of scripted "give the city a strategy" treatment have now
/// measured null across three seeds, so this stops proposing tilts to the
/// city's decisions and asks a different question: are any of them plainly
/// *broken*? That is the question that paid last time -- the growth halt
/// was a real -38 Elo defect and no amount of reasoning about weights
/// found it, a census did.
///
/// Run with `cargo test --release city_decision_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn city_decision_census() {
    let mut city_turns = 0u64;
    let mut idle = 0u64;
    let mut head_changes = 0u64;
    let mut stranded = 0.0f64;
    let mut kinds = BTreeMap::<&str, u64>::new();
    let mut walls_built = 0u64;
    let mut cities_seen = BTreeSet::<(u64, u32)>::new();
    let mut walled = BTreeSet::<(u64, u32)>::new();
    let mut first_wall_turn = Vec::<u32>::new();
    let mut food_now = 0.0f64;
    let mut food_ceiling = 0.0f64;
    let mut prod_now = 0.0f64;
    let mut prod_ceiling = 0.0f64;
    let mut prev_head = BTreeMap::<u32, String>::new();

    for map in 0..8u64 {
        let mut game = Game::new_full(4, 24, 16, 440_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        game.set_fog_memory(false);
        prev_head.clear();
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
            if pid != 0 {
                continue;
            }
            for cid in game.player_city_ids(0) {
                city_turns += 1;
                cities_seen.insert((map, cid));
                let city = &game.cities[&cid];
                match city.queue.first() {
                    None => idle += 1,
                    Some(item) => {
                        let key = match item {
                            Item::Unit { .. } | Item::Formation { .. } => "unit",
                            Item::Building { .. } => "building",
                            Item::District { .. } => "district",
                            Item::Wonder { .. } => "wonder",
                            Item::Project { .. } => "project",
                            Item::Product { .. } => "product",
                            Item::Repair { .. } => "repair",
                        };
                        *kinds.entry(key).or_default() += 1;
                        let head = format!("{item:?}");
                        if prev_head.get(&cid).is_some_and(|old| *old != head) {
                            head_changes += 1;
                        }
                        prev_head.insert(cid, head);
                    }
                }
                // Production banked against builds the city walked away
                // from. `item_remaining_cost_for_city` is what the AI
                // prices a resumed build with, so progress that is not on
                // the queue head is capital sitting idle.
                stranded += city.production_progress.values().sum::<f64>();
                if city.buildings.iter().any(|b| b.contains("walls")) && walled.insert((map, cid)) {
                    walls_built += 1;
                    first_wall_turn.push(game.turn);
                }
                // How much of the city's own ceiling do the shipped
                // weights actually claim? `city_yields_weighted` is the
                // public substitution instrument `docs/OPENINGS.md` uses to
                // bound the capital's food ceiling; asking it per city-turn
                // turns that one-off into a standing measurement.
                let now = game.city_yields(cid);
                let all_food = Yields {
                    food: 10.0,
                    ..Yields::default()
                };
                let all_prod = Yields {
                    production: 10.0,
                    ..Yields::default()
                };
                food_now += now.food;
                food_ceiling += game.city_yields_weighted(cid, all_food).food;
                prod_now += now.production;
                prod_ceiling += game.city_yields_weighted(cid, all_prod).production;
            }
        }
    }

    let pct = |n: u64| n as f64 / city_turns.max(1) as f64 * 100.0;
    println!("\n=== city decision census: {city_turns} city-turns over 8 maps ===");
    println!("  idle queue          {idle:>6}  ({:>5.1}%)", pct(idle));
    println!(
        "  queue head changed  {head_changes:>6}  ({:>5.1}% of city-turns)",
        pct(head_changes)
    );
    println!(
        "  mean production stranded off the queue head: {:.1} per city-turn",
        stranded / city_turns.max(1) as f64
    );
    println!(
        "  food claimed {:.1}% of the city's own food ceiling ({:.1} of {:.1} per city-turn)",
        food_now / food_ceiling.max(1e-9) * 100.0,
        food_now / city_turns.max(1) as f64,
        food_ceiling / city_turns.max(1) as f64
    );
    println!(
        "  production claimed {:.1}% of its ceiling ({:.1} of {:.1} per city-turn)",
        prod_now / prod_ceiling.max(1e-9) * 100.0,
        prod_now / city_turns.max(1) as f64,
        prod_ceiling / city_turns.max(1) as f64
    );
    println!("  what the queue head is:");
    for (kind, count) in &kinds {
        println!("    {kind:<10} {count:>6}  ({:>5.1}%)", pct(*count));
    }
    println!(
        "  cities that ever built walls: {walls_built} of {} ({:.1}%)",
        cities_seen.len(),
        walls_built as f64 / cities_seen.len().max(1) as f64 * 100.0
    );
    first_wall_turn.sort_unstable();
    if !first_wall_turn.is_empty() {
        println!(
            "  median turn walls appeared: {}",
            first_wall_turn[first_wall_turn.len() / 2]
        );
    }
    println!();
}

/// Census, not an assertion: how good are the sites a settler actually
/// picks, against the best site it could have picked nearby?
///
/// This is the last unmeasured city decision. #532 bounded what a city
/// works (89.3% of its food ceiling, 99.5% of its production ceiling),
/// #534 bounded what it owns (perfect border growth, p=0.7283) and #542
/// bounded where its districts go (p=0.6989). All three are downstream of
/// *where the city stands*, and nothing had measured that.
///
/// It is measured rather than granted deliberately. An oracle that
/// teleports settlers cannot work here: `AdvancedAi` founds only when a
/// settler's cached `settler_targets` entry equals its current position,
/// so a relocated settler walks back to its old target and never founds.
/// The grant would fire forever, suppress the seat's expansion entirely,
/// and report a catastrophic loss that measured the harness rather than
/// the subsystem. The ratio below asks the same question and cannot lie
/// in that direction.
///
/// The comparison set is every legal site within eight tiles of the one
/// chosen — roughly a settler's remaining walk — judged by the agent's own
/// `settle_value`, with the just-founded city excluded from the minimum
/// separation rule so the chosen tile competes on equal terms.
///
/// ## ⚠ RETRACTION: the gap this census originally reported was its own bug
///
/// The first two versions of this census (#548, #550) scored the chosen
/// site **after** the city was founded, and reported that the agent sites
/// cities at 62-70% of the best available -- billed as the one unsaturated
/// city decision. That was an artifact.
///
/// `settle_value` skips any tile another city owns
/// (`if t.owner_city.is_some() && p != pos { continue; }`), and a city
/// claims its centre and all six ring-one tiles the instant it is founded.
/// Ring one carries full weight in that sum; ring two is discounted to
/// 0.45. So founding a city destroys **54.8%** of its own site's measured
/// value -- `settle_value_before_and_after_founding` measures exactly that
/// -- while rival candidates four or more tiles away keep theirs intact.
/// The census was comparing a site stripped of its best tiles against
/// rivals that still had theirs.
///
/// Scored the turn **before** founding, which is the last moment the site
/// is still what the settler was choosing between, the answer inverts:
///
/// ```text
/// against RAW settle_value            3 tiles 99.7%   8 tiles 99.7%
/// against the AGENT'S OWN objective   99.9%
/// against its OWN settle_sites here   98.8%
/// the chosen site WAS the best available on 15 of 17 foundings (88.2%)
/// worst case 95.2%; capitals 99.0%
/// ```
///
/// **Settle siting is saturated like every other city decision.** The agent
/// takes essentially all the value on offer and picks the literal best site
/// seven times in eight.
///
/// Two things corroborate it rather than resting on this one repair.
/// `settle_search_reach_census` shows the site search discards no reachable
/// ground: over 158 settler-turns the generator offered only five
/// candidates above what the search returned and **none of the five was
/// reachable**. And a per-turn re-score of stale targets was built and
/// measured **inert** in #550 -- which is what a saturated decision looks
/// like from the inside.
///
/// The distance-discount baseline stays because it is still the right one:
/// `settle_sites` ranks by `settle_value - 0.9 * distance`, so raw
/// `settle_value` is not the objective the agent pursues.
///
/// Run with `cargo test --release settle_siting_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn settle_siting_census() {
    let ai = AdvancedAi::new();
    let mut ratios: Vec<f64> = Vec::new();
    let mut near_ratios: Vec<f64> = Vec::new();
    let mut step_away: Vec<i32> = Vec::new();
    let mut discounted_ratios: Vec<f64> = Vec::new();
    let mut offered_ratios: Vec<f64> = Vec::new();
    let mut chosen_was_best = 0u64;
    let mut founded = 0u64;
    let mut capital_ratio: Vec<f64> = Vec::new();

    for map in 0..8u64 {
        let mut game = Game::new_full(4, 24, 16, 470_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        game.set_fog_memory(false);
        let mut known: BTreeSet<u32> = game.player_city_ids(0).into_iter().collect();
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            // ⚠ Score every tile a settler stands on BEFORE the turn runs.
            // `settle_value` skips tiles another city owns, and a city
            // claims its centre and all six ring-one tiles the instant it
            // is founded -- ring one being the full-weight ring, against
            // 0.45 for ring two. Measured after the fact, founding a city
            // destroys 54.8% of its own site's score
            // (`settle_value_before_and_after_founding`), while rival
            // candidates four or more tiles away keep theirs intact. The
            // first version of this census did exactly that and reported a
            // siting gap that was mostly its own artifact.
            let mut pre: BTreeMap<Pos, f64> = BTreeMap::new();
            if pid == 0 {
                for uid in game.player_unit_ids(0) {
                    if game.units[&uid].kind == "settler" {
                        let pos = game.units[&uid].pos;
                        pre.insert(pos, ai.settle_value(&game, 0, pos));
                    }
                }
            }
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &crate::game::Action::EndTurn);
            }
            if pid != 0 {
                continue;
            }
            for cid in game.player_city_ids(0) {
                if !known.insert(cid) {
                    continue;
                }
                // A city this seat gained by conquest was never sited by
                // its settler, so it says nothing about this decision.
                let city = &game.cities[&cid];
                if city.captured_from.is_some() {
                    continue;
                }
                let chosen_pos = city.pos;
                let Some(chosen) = pre.get(&chosen_pos).copied() else {
                    continue;
                };
                // Only ground this seat had actually EXPLORED counts. A
                // settler cannot choose a site nobody has seen, and
                // scoring it against one would measure the fog rather than
                // the decision.
                let best_at = |radius: i32| {
                    game.wdisk(chosen_pos, radius)
                        .into_iter()
                        .filter(|pos| {
                            let Some(tile) = game.map.get(*pos) else {
                                return false;
                            };
                            if !game.players[0].explored.contains(pos) {
                                return false;
                            }
                            if game.rules.is_water(tile)
                                || !game.rules.is_passable(tile)
                                || game.tile_is_natural_wonder(tile)
                            {
                                return false;
                            }
                            // Every other city still enforces its
                            // separation; the one just founded must not
                            // veto its own site.
                            game.cities
                                .values()
                                .filter(|other| other.id != cid)
                                .all(|other| game.wdist(other.pos, *pos) >= 4)
                        })
                        .map(|pos| ai.settle_value(&game, 0, pos))
                        .fold(chosen, f64::max)
                };
                // How far away is the better site? `settle_value` does
                // not price the walk, so a gap three tiles off is worth
                // much less than the same gap one tile off, and the
                // distance is what makes the number readable.
                let mut best_near_pos = chosen_pos;
                let mut best_near_val = chosen;
                for pos in game.wdisk(chosen_pos, 3) {
                    let Some(tile) = game.map.get(pos) else {
                        continue;
                    };
                    if !game.players[0].explored.contains(&pos)
                        || game.rules.is_water(tile)
                        || !game.rules.is_passable(tile)
                        || game.tile_is_natural_wonder(tile)
                        || !game
                            .cities
                            .values()
                            .filter(|other| other.id != cid)
                            .all(|other| game.wdist(other.pos, pos) >= 4)
                    {
                        continue;
                    }
                    let value = ai.settle_value(&game, 0, pos);
                    if value > best_near_val {
                        best_near_val = value;
                        best_near_pos = pos;
                    }
                }
                if best_near_pos != chosen_pos {
                    step_away.push(game.wdist(chosen_pos, best_near_pos));
                }
                let near = best_at(3);
                let best = best_at(8);
                // ⚠ The comparison above is against RAW `settle_value`,
                // which is not the objective this agent actually pursues.
                // `settle_sites` ranks candidates by
                // `settle_value - 0.9 * distance`, so the agent trades
                // site quality for proximity on purpose. Scoring it
                // against a function that does not charge for the walk
                // measures a preference it never held.
                let discounted = game
                    .wdisk(chosen_pos, 8)
                    .into_iter()
                    .filter(|pos| {
                        let Some(tile) = game.map.get(*pos) else {
                            return false;
                        };
                        game.players[0].explored.contains(pos)
                            && !game.rules.is_water(tile)
                            && game.rules.is_passable(tile)
                            && !game.tile_is_natural_wonder(tile)
                            && game
                                .cities
                                .values()
                                .filter(|other| other.id != cid)
                                .all(|other| game.wdist(other.pos, *pos) >= 4)
                    })
                    .map(|pos| {
                        ai.settle_value(&game, 0, pos)
                            - game.wdist(chosen_pos, pos) as f64 * SETTLE_DISTANCE_PENALTY
                    })
                    .fold(chosen, f64::max);
                discounted_ratios.push(chosen / discounted.max(1e-9));
                // And now the decisive one: what does the agent's OWN
                // candidate generator offer from this very tile? Anything
                // the two comparisons above can see that this cannot is
                // excluded by `settle_sites`' filters -- the value >= 12.0
                // floor, foreign-owned ground, the four-tile separation --
                // rather than missed by the choice.
                let offered = ai
                    .settle_sites(&game, 0, chosen_pos, 8)
                    .into_iter()
                    .map(|(_, value)| value)
                    .fold(chosen, f64::max);
                offered_ratios.push(chosen / offered.max(1e-9));
                founded += 1;
                if best <= chosen + 1e-9 {
                    chosen_was_best += 1;
                }
                near_ratios.push(chosen / near.max(1e-9));
                let ratio = chosen / best.max(1e-9);
                ratios.push(ratio);
                if known.len() == 1 {
                    capital_ratio.push(ratio);
                }
            }
        }
    }

    ratios.sort_by(f64::total_cmp);
    let mean = ratios.iter().sum::<f64>() / ratios.len().max(1) as f64;
    println!("\n=== settle siting census: {founded} cities founded over 8 maps ===");
    let near_mean = near_ratios.iter().sum::<f64>() / near_ratios.len().max(1) as f64;
    let disc_mean = discounted_ratios.iter().sum::<f64>() / discounted_ratios.len().max(1) as f64;
    println!(
        "  against RAW settle_value  -- within 3 tiles: {:.1}%   within 8 tiles: {:.1}%",
        near_mean * 100.0,
        mean * 100.0
    );
    let off_mean = offered_ratios.iter().sum::<f64>() / offered_ratios.len().max(1) as f64;
    println!(
            "  against the AGENT'S OWN objective (settle_value - {SETTLE_DISTANCE_PENALTY}/tile): {:.1}%",
            disc_mean * 100.0
        );
    println!(
        "  against what its OWN `settle_sites` generator offers here: {:.1}%",
        off_mean * 100.0
    );
    if !ratios.is_empty() {
        println!(
            "  percentiles  p10 {:.1}%   median {:.1}%   p90 {:.1}%   worst {:.1}%",
            ratios[ratios.len() / 10] * 100.0,
            ratios[ratios.len() / 2] * 100.0,
            ratios[ratios.len() * 9 / 10] * 100.0,
            ratios[0] * 100.0
        );
    }
    println!(
            "  the chosen site WAS the best available on {chosen_was_best} of {founded} foundings ({:.1}%)",
            chosen_was_best as f64 / founded.max(1) as f64 * 100.0
        );
    step_away.sort_unstable();
    if !step_away.is_empty() {
        println!(
                "  when a better site existed within 3 tiles it was a median {} tile(s) away ({} cases)",
                step_away[step_away.len() / 2],
                step_away.len()
            );
    }
    if !capital_ratio.is_empty() {
        let cap = capital_ratio.iter().sum::<f64>() / capital_ratio.len() as f64;
        println!(
            "  capitals alone: {:.1}% ({} sampled)",
            cap * 100.0,
            capital_ratio.len()
        );
    }
    println!();
}

/// Census, not an assertion: does the settler's site search discard ground
/// it could actually reach?
///
/// `settle_siting_census` establishes that the agent founds at ~65% of what
/// its own `settle_sites` generator offers from the very tile it chose, and
/// that re-scoring a stale target changes nothing. The only machinery
/// between the generator and the choice is
/// `BasicAi::first_reachable_settle_site`, which walks the value-sorted
/// candidate list **in chunks of 40** and skips an entire chunk when
/// `route_step_to_any` reaches none of it. Because the list is sorted by
/// value descending, one failed probe on the first chunk discards the forty
/// best sites at once.
///
/// Two readings, and they call for opposite conclusions:
///
/// - the skipped sites are genuinely unreachable, so the siting census
///   overstates its gap and the axis closes like the other three; or
/// - the chunked scan is throwing away reachable ground, which is a defect.
///
/// This asks each better-than-chosen candidate the route question
/// **individually**, which is the same question the chunk asks collectively,
/// and reports how the two answers differ.
///
/// Run with `cargo test --release settle_search_reach_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn settle_search_reach_census() {
    let mut settler_turns = 0u64;
    let mut search_returned_nothing = 0u64;
    let mut better_offered = 0u64;
    let mut better_individually_reachable = 0u64;
    let mut turns_with_a_reachable_better_site = 0u64;
    let mut best_gap: Vec<f64> = Vec::new();

    for map in 0..8u64 {
        let mut game = Game::new_full(4, 24, 16, 470_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        game.set_fog_memory(false);
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            if pid == 0 {
                let probe = ais[0].clone();
                for uid in game.player_unit_ids(0) {
                    if game.units[&uid].kind != "settler" {
                        continue;
                    }
                    let from = game.units[&uid].pos;
                    let candidates = probe.settle_sites(&game, 0, from, 8);
                    if candidates.is_empty() {
                        continue;
                    }
                    settler_turns += 1;
                    let returned = BasicAi::first_reachable_settle_site(&game, uid, &candidates);
                    let floor = match returned {
                        Some((_, value)) => value,
                        None => {
                            search_returned_nothing += 1;
                            f64::NEG_INFINITY
                        }
                    };
                    let mut found_one = false;
                    for (pos, value) in &candidates {
                        if *value <= floor {
                            continue;
                        }
                        better_offered += 1;
                        // The same question the chunk asked collectively.
                        if *pos == from || game.route_step(uid, *pos, 0).is_some() {
                            better_individually_reachable += 1;
                            if !found_one {
                                found_one = true;
                                best_gap.push(value - floor.max(0.0));
                            }
                        }
                    }
                    if found_one {
                        turns_with_a_reachable_better_site += 1;
                    }
                }
            }
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &crate::game::Action::EndTurn);
            }
        }
    }

    best_gap.sort_by(f64::total_cmp);
    println!("\n=== settle search reach census: {settler_turns} settler-turns over 8 maps ===");
    println!("  the search returned NOTHING on {search_returned_nothing} of them");
    println!("  candidates the generator offered above what the search returned: {better_offered}");
    println!(
            "  of those, INDIVIDUALLY reachable by the same route query: {better_individually_reachable} ({:.1}%)",
            better_individually_reachable as f64 / better_offered.max(1) as f64 * 100.0
        );
    println!(
            "  settler-turns where a strictly better REACHABLE site was skipped: {turns_with_a_reachable_better_site} ({:.1}%)",
            turns_with_a_reachable_better_site as f64 / settler_turns.max(1) as f64 * 100.0
        );
    if !best_gap.is_empty() {
        println!(
            "  when skipped, the value left behind was median {:.1} (p90 {:.1}, max {:.1})",
            best_gap[best_gap.len() / 2],
            best_gap[best_gap.len() * 9 / 10],
            best_gap[best_gap.len() - 1]
        );
    }
    println!();
}

/// Census, not an assertion: is `settle_siting_census` measuring the site
/// or measuring the city that was just built on it?
///
/// `settle_value` skips any tile another city owns:
/// `if t.owner_city.is_some() && p != pos { continue; }`. A city claims its
/// centre and all six ring-one tiles the moment it is founded, and ring one
/// carries the full weight in that sum while ring two is discounted to
/// 0.45. So scoring the chosen site *after* founding strips it of its
/// highest-weighted contributions, while rival candidates four or more
/// tiles away keep theirs intact.
///
/// If that is what `settle_siting_census` measured, its gap is an artifact
/// of the measurement rather than a fact about the decision, and the whole
/// "settle siting is the one unsaturated city axis" claim falls.
///
/// Run with `cargo test --release settle_value_before_and_after_founding -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn settle_value_before_and_after_founding() {
    let scorer = AdvancedAi::new();
    let mut before_after: Vec<(f64, f64)> = Vec::new();

    for map in 0..8u64 {
        let mut game = Game::new_full(4, 24, 16, 470_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        game.set_fog_memory(false);
        let mut known: BTreeSet<u32> = game.player_city_ids(0).into_iter().collect();
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            // Score every tile a settler is standing on BEFORE the turn
            // runs, which is the last moment the site is still unowned.
            let mut pre: BTreeMap<Pos, f64> = BTreeMap::new();
            if pid == 0 {
                for uid in game.player_unit_ids(0) {
                    if game.units[&uid].kind == "settler" {
                        let pos = game.units[&uid].pos;
                        pre.insert(pos, scorer.settle_value(&game, 0, pos));
                    }
                }
            }
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &crate::game::Action::EndTurn);
            }
            if pid != 0 {
                continue;
            }
            for cid in game.player_city_ids(0) {
                if !known.insert(cid) {
                    continue;
                }
                let city = &game.cities[&cid];
                if city.captured_from.is_some() {
                    continue;
                }
                if let Some(before) = pre.get(&city.pos) {
                    let after = scorer.settle_value(&game, 0, city.pos);
                    before_after.push((*before, after));
                }
            }
        }
    }

    let n = before_after.len().max(1) as f64;
    let before: f64 = before_after.iter().map(|(b, _)| b).sum::<f64>() / n;
    let after: f64 = before_after.iter().map(|(_, a)| a).sum::<f64>() / n;
    println!(
        "\n=== settle_value before and after founding: {} sites ===",
        before_after.len()
    );
    println!("  mean settle_value the turn BEFORE the city existed: {before:.1}");
    println!("  mean settle_value once the city owns its ring one:  {after:.1}");
    println!(
        "  founding the city destroys {:.1}% of its own site's measured value",
        (1.0 - after / before.max(1e-9)) * 100.0
    );
    println!();
}

/// Census, not an assertion: which conjunct actually blocks the settler?
///
/// #554 measured that handing a seat a free Settler while it is short of
/// its own city target more than doubles its win rate — 23.0% to 52.3% over
/// 300 games at p=0.0000, the only subsystem grant this harness has ever
/// returned HEADROOM for. Seats target six cities and finish with 2.1–2.8.
/// **The agent cannot afford the empire it has already decided it wants.**
///
/// That says the cost binds. It does not say *which* cost. The settler
/// branch of `production_value` is a five-way conjunction, and any one of
/// them turns the item's value into −10,000:
///
/// ```text
/// city_count + counts.settlers < plan.desired_cities   // target not met
///   && counts.settlers < in_flight_allowed             // serialization
///   && city.pop >= 2                                   // size gate
///   && expansion_open                                  // time window
///   && site.is_some()                                  // somewhere to go
/// ```
///
/// This counts, over every city-turn where the empire is short of its
/// target, which conjuncts were false. A conjunct that never fails cannot
/// be the constraint; one that fails almost always is where the settler
/// economy actually stalls. Shares sum past 100% because several can fail
/// at once, so the last block reports the turns where exactly one did —
/// those are the ones a single fix would unblock.
///
/// Run with `cargo test --release expansion_funnel_blocker_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn expansion_funnel_blocker_census() {
    // ⚠ `ai_eval` defaults to 24x16 at 4 players, which is 96 tiles per
    // player; the recorded large comparison runs 74x46 at 6, which is 567.
    // "No settle site in reach" is exactly the kind of
    // reading that could be pure map scarcity at the small size, so both
    // are measured and reported side by side.
    for (label, players, width, height) in [
        ("eval 4p 24x16", 4usize, 24i32, 16i32),
        ("large 6p 74x46", 6, 74, 46),
    ] {
        expansion_funnel_at(label, players, width, height);
    }
}

fn expansion_funnel_at(label: &str, players: usize, width: i32, height: i32) {
    let mut short_city_turns = 0u64;
    let mut fail_serial = 0u64;
    let mut fail_pop = 0u64;
    let mut fail_window = 0u64;
    let mut fail_site = 0u64;
    let mut all_clear = 0u64;
    let mut sole_serial = 0u64;
    let mut sole_pop = 0u64;
    let mut sole_window = 0u64;
    let mut sole_site = 0u64;
    let mut settler_turns_when_clear: Vec<f64> = Vec::new();

    for map in 0..8u64 {
        let mut game = Game::new_full(players, width, height, 480_000 + map, 200, 1, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
        game.set_fog_memory(false);
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            if pid == 0 {
                if let Some(plan) = ais[0].plan.clone() {
                    let cities = game.player_city_ids(0);
                    let settlers = game
                        .player_unit_ids(0)
                        .into_iter()
                        .filter(|uid| game.units[uid].kind == "settler")
                        .count();
                    if cities.len() + settlers < plan.desired_cities {
                        let window = AdvancedAi::expansion_window_open(&game);
                        for cid in cities {
                            short_city_turns += 1;
                            let city = &game.cities[&cid];
                            let pos = city.pos;
                            let pop = city.pop;
                            let site = ais[0].best_settle_site(&game, 0, pos, 11).is_some();
                            // `in_flight_allowed` is 1 for the shipped
                            // agent, so serialization fails exactly when a
                            // settler already exists.
                            let serial_ok = settlers < 1;
                            let bad = [!serial_ok, pop < 2, !window, !site];
                            if bad[0] {
                                fail_serial += 1;
                            }
                            if bad[1] {
                                fail_pop += 1;
                            }
                            if bad[2] {
                                fail_window += 1;
                            }
                            if bad[3] {
                                fail_site += 1;
                            }
                            match bad.iter().filter(|b| **b).count() {
                                0 => {
                                    all_clear += 1;
                                    // Everything permits a settler. How
                                    // long would one take to pay for?
                                    let production = game.city_yields(cid).production.max(1.0);
                                    let cost = game.item_remaining_cost_for_city(
                                        0,
                                        cid,
                                        &Item::Unit {
                                            unit: "settler".into(),
                                        },
                                    );
                                    settler_turns_when_clear.push(cost / production);
                                }
                                1 => {
                                    if bad[0] {
                                        sole_serial += 1;
                                    } else if bad[1] {
                                        sole_pop += 1;
                                    } else if bad[2] {
                                        sole_window += 1;
                                    } else {
                                        sole_site += 1;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &crate::game::Action::EndTurn);
            }
        }
    }

    let pct = |n: u64| n as f64 / short_city_turns.max(1) as f64 * 100.0;
    println!(
        "\n=== expansion funnel [{label}]: {short_city_turns} city-turns while SHORT of target ==="
    );
    println!(
        "  a settler already walking (serialization)  {fail_serial:>6}  ({:>5.1}%)",
        pct(fail_serial)
    );
    println!(
        "  city below pop 2                           {fail_pop:>6}  ({:>5.1}%)",
        pct(fail_pop)
    );
    println!(
        "  expansion window shut                      {fail_window:>6}  ({:>5.1}%)",
        pct(fail_window)
    );
    println!(
        "  no settle site in reach                    {fail_site:>6}  ({:>5.1}%)",
        pct(fail_site)
    );
    println!(
        "  NOTHING blocking — the settler was allowed {all_clear:>6}  ({:>5.1}%)",
        pct(all_clear)
    );
    println!("  turns where EXACTLY ONE conjunct failed (a single fix would unblock these):");
    println!("    serialization {sole_serial}   pop<2 {sole_pop}   window {sole_window}   no site {sole_site}");
    if !settler_turns_when_clear.is_empty() {
        let mut t = settler_turns_when_clear.clone();
        t.sort_by(f64::total_cmp);
        println!(
                "  when allowed, a settler costs a median {:.1} turns of this city's production (p90 {:.1})",
                t[t.len() / 2],
                t[t.len() * 9 / 10]
            );
    }
    println!();
}

/// Census, not an assertion: where does an empire's production actually go,
/// and how much of it would the missing cities have cost?
///
/// This is the last open question on the expansion axis, and the axis is
/// worth closing properly because #554 measured real headroom there — a
/// free Settler while short of the city target more than doubles the win
/// rate (23.0% → 52.3%, p=0.0000), the only subsystem grant this harness
/// has ever returned HEADROOM for.
///
/// Every *decision* mechanism proposed for it has since measured null:
///
/// - the expansion window (#562): +0.12 cities, wins unmeasurable
/// - production preemption (`docs/EVAL.md` 2026-07-28): cities at end
///   **2.21 vs 2.21**, settlers started 2.46 vs 2.42
/// - the settler's own valuation: when a city is free it already picks the
///   settler, and the genuine free-city loss is only **2.6%**
/// - capital growth (`docs/OPENINGS.md` §12): every city after the first
///   arrives **later**, monotonically in the dose
///
/// That leaves one explanation standing, and it is not a decision at all:
/// **the empire cannot afford the settlers.** This measures it directly.
/// If the settler share of production is already large and the shortfall
/// would cost more than the empire ever produces, the axis is closed to
/// decision changes and the oracle's headroom is only reachable by having a
/// bigger economy — which #532 measured at 99.5% of its own ceiling.
///
/// Run with `cargo test --release production_allocation_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn production_allocation_census() {
    for (label, players, width, height) in [
        ("eval 4p 24x16", 4usize, 24i32, 16i32),
        ("large 6p 74x46", 6, 74, 46),
    ] {
        let mut spent = BTreeMap::<&str, f64>::new();
        let mut total = 0.0f64;
        let mut end_cities = 0.0f64;
        let mut target = 0.0f64;
        let mut shortfall_cost = 0.0f64;
        let maps = 6u64;

        for map in 0..maps {
            let mut game = Game::new_full(players, width, height, 480_000 + map, 200, 1, false);
            let mut ais: Vec<AdvancedAi> =
                (0..game.players.len()).map(|_| deployed_agent()).collect();
            game.set_fog_memory(false);
            let mut prev: BTreeMap<u32, f64> = BTreeMap::new();
            while game.winner.is_none() && game.turn <= game.max_turns {
                let pid = game.current;
                ais[pid].take_turn(&mut game, pid);
                if game.winner.is_none() && game.current == pid {
                    let _ = game.apply(pid, &crate::game::Action::EndTurn);
                }
                if pid != 0 {
                    continue;
                }
                // Production is banked per item key, so the turn-over-turn
                // rise in a city's yield is what it actually spent, and the
                // queue head says on what.
                for cid in game.player_city_ids(0) {
                    let city = &game.cities[&cid];
                    let yield_now = game.city_yields(cid).production.max(0.0);
                    let key = match city.queue.first() {
                        Some(Item::Unit { unit }) if unit.as_str() == "settler" => "settler",
                        Some(Item::Unit { unit }) => {
                            if game.rules.units[unit.as_str()].class == "military" {
                                "military unit"
                            } else {
                                "civilian unit"
                            }
                        }
                        Some(Item::Formation { .. }) => "military unit",
                        Some(Item::Building { .. }) => "building",
                        Some(Item::District { .. }) => "district",
                        Some(Item::Wonder { .. }) => "wonder",
                        Some(Item::Project { .. }) => "project",
                        Some(Item::Product { .. }) => "product",
                        Some(Item::Repair { .. }) => "repair",
                        None => "idle",
                    };
                    *spent.entry(key).or_default() += yield_now;
                    total += yield_now;
                    prev.insert(cid, yield_now);
                }
            }
            let held = game.player_city_ids(0).len() as f64;
            end_cities += held;
            let want = ais[0]
                .plan
                .as_ref()
                .map(|p| p.desired_cities as f64)
                .unwrap_or(0.0);
            target += want;
            // Civ VI escalates settler cost 80/110/140/...; price the
            // cities the empire never built at that schedule.
            let missing = (want - held).max(0.0) as usize;
            let built = held.max(1.0) as usize;
            for n in 0..missing {
                shortfall_cost += 80.0 + 30.0 * (built + n) as f64;
            }
        }

        println!(
            "\n=== production allocation [{label}]: {total:.0} production over {maps} maps ==="
        );
        let mut rows: Vec<(&&str, &f64)> = spent.iter().collect();
        rows.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap());
        for (kind, amount) in rows {
            println!(
                "  {kind:<14} {amount:>10.0}  ({:>5.1}%)",
                amount / total.max(1.0) * 100.0
            );
        }
        println!(
            "  cities held {:.2} against a target of {:.2}",
            end_cities / maps as f64,
            target / maps as f64
        );
        println!(
                "  the missing cities would have cost {:.0} production — {:.1}% of everything the empire made",
                shortfall_cost / maps as f64,
                shortfall_cost / total.max(1.0) * 100.0
            );
    }
    println!();
}

/// Fires-check for `city_target_floor`, at both map scales.
///
/// ⚠ The criterion is the **outcome** — cities at end — not a mechanism
/// bucket. `docs/EVAL.md` records the last expansion fires-check choosing
/// "the every-city-mid-build bucket must collapse", which the treatment
/// could never have moved, so it was unfalsifiable in the helpful
/// direction. If cities at end do not rise, nothing else here matters.
///
/// Run with `cargo test --release city_target_floor_fires -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn city_target_floor_fires() {
    for (label, players, width, height) in [
        ("eval 4p 24x16", 4usize, 24i32, 16i32),
        ("large 6p 74x46", 6, 74, 46),
    ] {
        for floor in [3usize, 6] {
            let mut cities = 0.0f64;
            let mut target = 0.0f64;
            let mut score = 0.0f64;
            let maps = 6u64;
            for map in 0..maps {
                let mut game = Game::new_full(players, width, height, 480_000 + map, 200, 1, false);
                let mut ais: Vec<AdvancedAi> = (0..game.players.len())
                    .map(|_| {
                        let mut ai = AdvancedAi::new();
                        ai.city_target_floor = floor;
                        ai
                    })
                    .collect();
                game.set_fog_memory(false);
                while game.winner.is_none() && game.turn <= game.max_turns {
                    let pid = game.current;
                    ais[pid].take_turn(&mut game, pid);
                    if game.winner.is_none() && game.current == pid {
                        let _ = game.apply(pid, &crate::game::Action::EndTurn);
                    }
                }
                cities += game.player_city_ids(0).len() as f64;
                score += game.score(0) as f64;
                target += ais[0]
                    .plan
                    .as_ref()
                    .map(|p| p.desired_cities as f64)
                    .unwrap_or(0.0);
            }
            println!(
                "  [{label}] floor={floor}  cities {:.2} / target {:.2}   score {:.0}",
                cities / maps as f64,
                target / maps as f64,
                score / maps as f64
            );
        }
    }
    println!();
}

/// Fires-check for `plan_city_target`, at both map scales.
///
/// The criterion is the **outcome** — cities at end — for the same reason
/// `city_target_floor_fires` gives: a mechanism bucket the treatment
/// cannot move is not falsifiable in the helpful direction. It prints the
/// plan's own target beside the cities held, because the whole claim is
/// that those two numbers currently disagree.
///
/// Run with
/// `cargo test --profile ci plan_city_target_fires -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn plan_city_target_fires() {
    for (label, players, width, height) in [
        ("eval 4p 24x16", 4usize, 24i32, 16i32),
        ("deployment 6p 74x46", 6, 74, 46),
    ] {
        for flag in [false, true] {
            let (mut cities, mut target, mut score) = (0.0f64, 0.0f64, 0.0f64);
            let maps = 6u64;
            for map in 0..maps {
                let mut game = Game::new_full(players, width, height, 482_000 + map, 200, 1, false);
                let mut ais: Vec<AdvancedAi> = (0..game.players.len())
                    .map(|_| {
                        let mut ai = AdvancedAi::new();
                        ai.plan_city_target = flag;
                        ai
                    })
                    .collect();
                game.set_fog_memory(false);
                while game.winner.is_none() && game.turn <= game.max_turns {
                    let pid = game.current;
                    ais[pid].take_turn(&mut game, pid);
                    if game.winner.is_none() && game.current == pid {
                        let _ = game.apply(pid, &crate::game::Action::EndTurn);
                    }
                }
                cities += game.player_city_ids(0).len() as f64;
                score += game.score(0) as f64;
                target += ais[0]
                    .plan
                    .as_ref()
                    .map(|p| p.desired_cities as f64)
                    .unwrap_or(0.0);
            }
            println!(
                "  [{label}] plan_city_target={flag}  cities {:.2} / plan target {:.2}   \
                     score {:.0}   gene {:.3}",
                cities / maps as f64,
                target / maps as f64,
                score / maps as f64,
                Weights::default().city_target
            );
        }
    }
    println!();
}

/// Census, not an assertion: how much of its treasury does an empire never
/// spend?
///
/// The `ablate` harness's calibration grant hands a seat 200 Gold and 100
/// Faith a turn and wins **89 of 100** — by a wide margin the largest
/// effect any grant has produced, against `ground`, `siting`, `taker`,
/// `modernity` and `attrition` all null and `expansion` at 52.3%. That
/// grant is not a subsystem and proves nothing on its own; it is the
/// instrument's proof that it can detect an advantage.
///
/// But it does raise a question nothing in `docs/` has asked: the treasury
/// is evidently worth an enormous amount, so **does this agent use the one
/// it already has?** A balance sitting idle is capital earning nothing, and
/// unlike expansion it costs no production to deploy.
///
/// Reported as *turns of income held*, because an absolute balance is not
/// interpretable on its own — 300 Gold is prudent at 5 gold per turn and
/// dead weight at 40.
///
/// Run with `cargo test --release idle_treasury_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn idle_treasury_census() {
    for (label, players, width, height) in [
        ("eval 4p 24x16", 4usize, 24i32, 16i32),
        ("large 6p 74x46", 6, 74, 46),
    ] {
        let mut gold_samples: Vec<f64> = Vec::new();
        let mut faith_samples: Vec<f64> = Vec::new();
        let mut gpt_samples: Vec<f64> = Vec::new();
        let mut gold_turns_held: Vec<f64> = Vec::new();
        let mut peak_gold = 0.0f64;
        let maps = 6u64;

        for map in 0..maps {
            let mut game = Game::new_full(players, width, height, 480_000 + map, 200, 1, false);
            let mut ais: Vec<AdvancedAi> =
                (0..game.players.len()).map(|_| deployed_agent()).collect();
            game.set_fog_memory(false);
            while game.winner.is_none() && game.turn <= game.max_turns {
                let pid = game.current;
                ais[pid].take_turn(&mut game, pid);
                if game.winner.is_none() && game.current == pid {
                    let _ = game.apply(pid, &crate::game::Action::EndTurn);
                }
                if pid != 0 {
                    continue;
                }
                let gold = game.players[0].gold;
                let faith = game.players[0].faith;
                // Income, not balance: what the empire earns each turn is
                // the yardstick a balance has to be read against.
                let gpt = game
                    .player_city_ids(0)
                    .into_iter()
                    .map(|cid| game.city_yields(cid).gold)
                    .sum::<f64>()
                    .max(0.1);
                gold_samples.push(gold);
                faith_samples.push(faith);
                gpt_samples.push(gpt);
                gold_turns_held.push(gold / gpt);
                peak_gold = peak_gold.max(gold);
            }
        }

        let mean = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let median = |v: &Vec<f64>| {
            let mut c = v.clone();
            c.sort_by(f64::total_cmp);
            c[c.len() / 2]
        };
        println!(
            "\n=== idle treasury [{label}]: {} seat-turns ===",
            gold_samples.len()
        );
        println!(
            "  Gold held      mean {:.0}   median {:.0}   peak {:.0}",
            mean(&gold_samples),
            median(&gold_samples),
            peak_gold
        );
        println!("  Gold income    mean {:.1}/turn", mean(&gpt_samples));
        println!(
            "  ★ Gold held as TURNS OF INCOME   mean {:.1}   median {:.1}",
            mean(&gold_turns_held),
            median(&gold_turns_held)
        );
        println!(
            "  Faith held     mean {:.0}   median {:.0}",
            mean(&faith_samples),
            median(&faith_samples)
        );
        // The mean sits far above the median, so the distribution has a
        // tail and the tail is where any real waste lives. A seat holding
        // thirty turns of income is not keeping a prudent reserve.
        for cut in [10.0f64, 30.0, 60.0] {
            let share = gold_turns_held.iter().filter(|t| **t > cut).count() as f64
                / gold_turns_held.len().max(1) as f64
                * 100.0;
            println!("    seat-turns holding more than {cut:>4.0} turns of income: {share:>5.1}%");
        }
    }
    println!();
}

/// The agent a census must measure: the one that ships.
///
/// `AdvancedAi::new()` is the exact production controller: it forces the
/// non-gene policy deck to `Live` and keeps the reachable envoy-priority
/// reservation. The measured-null infrastructure valuation and bounded
/// recovery arms are explicit evaluator/live-bridge treatments, not stock
/// behavior. A census must not substitute a champion merely because a
/// historical champion happened to share the live deck.
fn deployed_agent() -> AdvancedAi {
    AdvancedAi::new()
}

/// Census, not an assertion: is the envoy gap a resource shortfall or an
/// allocation failure?
///
/// #602 measured `Grant::Suzerain` — suzerain of every met city-state — at
/// **56.7% against a 22.7% control**, p=0.0000 over 400 maps and 168
/// discordant cells, 150 directions for to 18 against. That is the largest
/// subsystem headroom this harness has found, larger than `expansion`.
///
/// A large ceiling is not a reachable one. Expansion has an equally real
/// ceiling and **seven consecutive treatments failed to reach it**, because
/// the oracle there removed the settler's *cost* and no decision can remove
/// a cost. So the question that decides whether this axis is worth a
/// treatment at all is which kind of gap it is:
///
/// - **`envoys_free` accumulates** → the seat earns envoys and does not
///   place them. An allocation failure, and `advanced_envoys` can fix it.
/// - **`envoys_free` sits near zero** → the seat spends everything it earns
///   and is simply outbid. A resource gap, and this goes the way expansion
///   went.
///
/// The deficit distribution decides how much it would take: being outbid by
/// one envoy at many city-states is a very different problem from being
/// outbid by ten at a few.
///
/// Census, not an assertion: the agent ends games sitting on a faith hoard.
///
/// `ai_eval`'s seat table reports mean end-of-game **faith 3174** against
/// **gold 769** — `self.faith += g.players[pid].faith` is the unspent
/// balance, not a cumulative total. Gold hoarding has had a detector since
/// the audit gained `treasury_looks_hoarded`; faith has never been measured
/// at all.
///
/// ⚠ A large balance is not by itself a defect, and the envoy lane already
/// taught this axis its lesson: **measure availability beside use**. Faith
/// without a religion or a Holy Site may have nothing worth buying, in
/// which case the hoard is structural and no decision rule reaches it.
///
/// The discriminator needs no legality API. Track whether the balance ever
/// *falls*: income is strictly positive, so a monotonically rising balance
/// means nothing is ever bought, while a sawtooth means purchases happen
/// and income simply outpaces them. Those two readings call for opposite
/// work, and the second is not a bug.
///
/// Run with `cargo test --release faith_spending_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn faith_spending_census() {
    // ⚠ The profile is the eval's, not a convenient one. `ai_eval` reports
    // the deployment row at **250 turns Online**; read at 200 turns and the
    // default speed the same agent looks like a different one, because the
    // balance grows with how far the game actually gets. A census meant to
    // explain a number in the seat table has to be run where that number
    // was produced.
    // ⚠ The victory list is part of the profile and it is the whole
    // question here. With Religious Victory switched off,
    // `victory_strategy_enabled` refuses the Religion grand strategy
    // outright, so the seat never adopts the plan that buys missionaries
    // and apostles -- the agent's main faith sink. The gate profile
    // (#658, fixed at `science,culture,domination`) therefore measures an
    // empire that earns faith and has far less to do with it, while the
    // exhibition runs all six victories.
    for (shape, players, width, height, city_states, turns, speed, victories) in [
        (
            "deployment 250t online / ALL victories",
            6usize,
            74i32,
            46i32,
            9usize,
            250u32,
            "online",
            "science,culture,religious,diplomatic,domination,score",
        ),
        (
            "deployment 250t online / GATE victories",
            6,
            74,
            46,
            9,
            250,
            "online",
            "science,culture,domination",
        ),
    ] {
        let label = shape;
        let maps = 6u64;
        let mut end_balance: Vec<f64> = Vec::new();
        let mut peak_balance: Vec<f64> = Vec::new();
        let mut earned: Vec<f64> = Vec::new();
        let mut spent: Vec<f64> = Vec::new();
        let mut purchases: Vec<f64> = Vec::new();
        let mut with_religion = 0u32;
        let mut with_holy_site = 0u32;
        let mut games = 0u32;

        for map in 0..maps {
            let mut options = crate::game::GameOptions::new(
                players,
                width,
                height,
                480_000 + map,
                turns,
                city_states,
            );
            options.speed = speed.to_string();
            let mut game = Game::new_with(options);
            game.victory_conditions = crate::game::VictoryConditions::parse(victories).unwrap();
            let mut ais: Vec<AdvancedAi> =
                (0..game.players.len()).map(|_| deployed_agent()).collect();
            game.set_fog_memory(false);
            let mut last = game.players[0].faith;
            let (mut up, mut down, mut buys, mut peak) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            while game.winner.is_none() && game.turn <= game.max_turns {
                let pid = game.current;
                ais[pid].take_turn(&mut game, pid);
                if game.winner.is_none() && game.current == pid {
                    let _ = game.apply(pid, &crate::game::Action::EndTurn);
                }
                if pid != 0 {
                    continue;
                }
                let now = game.players[0].faith;
                // A fall in the balance is a purchase; a rise is income.
                // Both are needed, because "never spends" and "spends but
                // out-earns it" produce the same end balance.
                if now > last {
                    up += now - last;
                } else if now < last {
                    down += last - now;
                    buys += 1.0;
                }
                peak = peak.max(now);
                last = now;
            }
            games += 1;
            end_balance.push(game.players[0].faith);
            peak_balance.push(peak);
            earned.push(up);
            spent.push(down);
            purchases.push(buys);
            if game.players[0].religion.is_some() {
                with_religion += 1;
            }
            if game.player_city_ids(0).iter().any(|cid| {
                game.city_has_district_family(&game.cities[cid], crate::name!("holy_site"))
            }) {
                with_holy_site += 1;
            }
        }

        let mean = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
        println!("\n=== faith spending [{label}]: {games} games ===");
        println!(
            "  faith earned {:.0}, spent {:.0}  ({:.0}% of income spent)",
            mean(&earned),
            mean(&spent),
            100.0 * mean(&spent) / mean(&earned).max(1e-9),
        );
        println!(
            "  ★ balance at the end {:.0}, peak {:.0}",
            mean(&end_balance),
            mean(&peak_balance),
        );
        println!(
            "  ★ turns the balance FELL (a purchase) {:.1} per game",
            mean(&purchases),
        );
        println!(
            "  -- availability -- founded a religion {}/{}, holds a Holy Site {}/{}",
            with_religion, games, with_holy_site, games,
        );
    }
    println!();
}

/// Run with `cargo test --release envoy_allocation_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn envoy_allocation_census() {
    // Both arms on the same maps, so the distribution can be read as a
    // fires-check: does pricing the suzerainty actually change where the
    // envoys go, before anyone spends eval pairs asking whether it wins?
    for (arm, priced) in [("stock", false), ("suzerainty priced", true)] {
        for (shape, players, width, height, city_states) in [
            ("eval 4p 24x16", 4usize, 24i32, 16i32, 4usize),
            // 9 city-states, not 12: this is the shape the exhibition plays,
            // and a census read on the wrong board is no safer than an effect
            // measured on one.
            ("deployment 6p 74x46", 6, 74, 46, 9),
        ] {
            let label = format!("{shape} / {arm}");
            let mut free_samples: Vec<f64> = Vec::new();
            let mut placed_samples: Vec<f64> = Vec::new();
            let mut met_samples: Vec<f64> = Vec::new();
            let mut held_samples: Vec<f64> = Vec::new();
            let mut deficits: Vec<i64> = Vec::new();
            // #608 concluded from an always-empty pool that allocation was
            // already perfect. #637 showed that does not follow: a policy that
            // spreads one envoy each and one that concentrates three are
            // indistinguishable when the hand is never larger than one. So
            // measure the BOARD the placements built, not the pool they came
            // from.
            //
            // `below` counts envoys parked in a city-state where this seat
            // holds one or two -- under the floor of three, so they buy the
            // level-1 type bonus and no suzerainty. `free_within` counts
            // city-states nobody is suzerain of that this seat could take with
            // the envoys it has parked elsewhere.
            let mut bucket = [0u64; 4];
            let mut below_threshold: Vec<f64> = Vec::new();
            let mut unclaimed: Vec<f64> = Vec::new();
            let mut unclaimed_reachable: Vec<f64> = Vec::new();
            let maps = 6u64;

            for map in 0..maps {
                let mut game = Game::new_full(
                    players,
                    width,
                    height,
                    480_000 + map,
                    200,
                    city_states,
                    false,
                );
                let mut ais: Vec<AdvancedAi> =
                    (0..game.players.len()).map(|_| deployed_agent()).collect();
                // Seat 0 only, so the measured distribution is this seat's own
                // placement policy and not a board where every rival also
                // concentrated and raised the bar it has to clear.
                ais[0].price_the_suzerainty = priced;
                game.set_fog_memory(false);
                while game.winner.is_none() && game.turn <= game.max_turns {
                    let pid = game.current;
                    ais[pid].take_turn(&mut game, pid);
                    if game.winner.is_none() && game.current == pid {
                        let _ = game.apply(pid, &crate::game::Action::EndTurn);
                    }
                    if pid != 0 {
                        continue;
                    }
                    let minors: Vec<usize> = game
                        .players
                        .iter()
                        .filter(|m| m.is_minor && m.alive && !m.is_barbarian)
                        .map(|m| m.id)
                        .filter(|m| game.has_met(0, *m))
                        .collect();
                    if minors.is_empty() {
                        continue;
                    }
                    free_samples.push(game.players[0].envoys_free as f64);
                    placed_samples
                        .push(game.players[0].envoys.iter().map(|(_, n)| *n).sum::<i64>() as f64);
                    met_samples.push(minors.len() as f64);
                    let held = minors
                        .iter()
                        .filter(|m| game.suzerain_of(**m) == Some(0))
                        .count();
                    held_samples.push(held as f64);

                    let mut stranded = 0.0;
                    let mut open = 0.0;
                    let mut open_cheap = 0.0;
                    for minor in &minors {
                        let mine = game.envoys_at(0, *minor);
                        bucket[(mine.clamp(0, 3)) as usize] += 1;
                        if (1..=2).contains(&mine) && game.suzerain_of(*minor) != Some(0) {
                            stranded += mine as f64;
                        }
                        if game.suzerain_of(*minor).is_none() {
                            open += 1.0;
                            let best_rival = game
                                .players
                                .iter()
                                .filter(|o| !o.is_minor && o.alive && o.id != 0)
                                .map(|o| game.envoys_at(o.id, *minor))
                                .max()
                                .unwrap_or(0);
                            // Nobody holds it, so the only bar is the floor of
                            // three and a strict lead over the best rival.
                            if (best_rival + 1).max(3) - mine <= 2 {
                                open_cheap += 1.0;
                            }
                        }
                    }
                    below_threshold.push(stranded);
                    unclaimed.push(open);
                    unclaimed_reachable.push(open_cheap);
                    // For each city-state it does NOT hold, how many more
                    // envoys would it have taken? That is the size of the
                    // reallocation the oracle performed for free.
                    for minor in &minors {
                        if game.suzerain_of(*minor) == Some(0) {
                            continue;
                        }
                        let best_rival = game
                            .players
                            .iter()
                            .filter(|o| !o.is_minor && o.alive && o.id != 0)
                            .map(|o| game.envoys_at(o.id, *minor))
                            .max()
                            .unwrap_or(0);
                        let want = (best_rival + 1).max(3);
                        deficits.push((want - game.envoys_at(0, *minor)).max(0));
                    }
                }
            }

            let mean = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
            deficits.sort_unstable();
            let total_deficit: i64 = deficits.iter().sum();
            println!(
                "\n=== envoy allocation [{label}]: {} seat-turns ===",
                free_samples.len()
            );
            println!(
                "  ★ envoys UNSPENT in the pool   mean {:.2}   (a pool near zero means resource-bound)",
                mean(&free_samples)
            );
            println!(
                "  envoys placed on the board     mean {:.1}",
                mean(&placed_samples)
            );
            println!(
                "  city-states met {:.1}, suzerain of {:.1}  ({:.0}% held)",
                mean(&met_samples),
                mean(&held_samples),
                mean(&held_samples) / mean(&met_samples).max(1e-9) * 100.0
            );
            let seats = free_samples.len().max(1) as f64;
            let placed_total: f64 = bucket
                .iter()
                .enumerate()
                .skip(1)
                .map(|(n, c)| {
                    // bucket[3] is "three or more", so it undercounts the tail; it
                    // is used only for the shape of the distribution.
                    (n as f64) * (*c as f64)
                })
                .sum();
            let seen: u64 = bucket.iter().sum();
            println!(
                "  envoys per met city-state: 0 -> {:.0}%, 1 -> {:.0}%, 2 -> {:.0}%, 3+ -> {:.0}%",
                100.0 * bucket[0] as f64 / seen.max(1) as f64,
                100.0 * bucket[1] as f64 / seen.max(1) as f64,
                100.0 * bucket[2] as f64 / seen.max(1) as f64,
                100.0 * bucket[3] as f64 / seen.max(1) as f64,
            );
            println!(
                "  ★ envoys parked BELOW the floor of 3   mean {:.2} per seat-turn \
                 ({:.0}% of everything placed)",
                mean(&below_threshold),
                100.0 * mean(&below_threshold) / (placed_total / seats).max(1e-9),
            );
            println!(
                "  ★ city-states with NO suzerain at all  mean {:.2}, of which \
                 within 2 envoys for us: {:.2}",
                mean(&unclaimed),
                mean(&unclaimed_reachable),
            );
            if !deficits.is_empty() {
                println!(
                    "  when NOT suzerain, envoys short: median {}  p90 {}  max {}",
                    deficits[deficits.len() / 2],
                    deficits[deficits.len() * 9 / 10],
                    deficits[deficits.len() - 1]
                );
                println!(
                    "  ★ total shortfall {:.1} envoys per seat-turn against a pool of {:.2}",
                    total_deficit as f64 / free_samples.len().max(1) as f64,
                    mean(&free_samples)
                );
            }
        }
    }
    println!();
}

/// Census, not an assertion: does the agent ever build an envoy income?
///
/// #602 measured perfect suzerainty at **56.7% against a 22.7% control**
/// (p=0.0000, 400 maps) — the largest ceiling this harness has found. #608
/// showed the gap is not allocation: the envoy pool reads **0.00 unspent at
/// every sample** and the agent is suzerain of **3%** of the city-states it
/// meets. It spends everything it earns, and earns almost nothing.
///
/// So the live question is acquisition, and unlike the settler's production
/// cost that expansion foundered on, **every input here is a decision**.
/// `city_state_influence` accrues `influence` per turn and converts it to
/// envoys whenever it crosses the government's `influence_threshold`:
///
/// - **government** — `influence_per_turn` *and* `envoys_per_threshold`,
///   which runs 1 for chiefdom/autocracy/oligarchy/classical_republic,
///   2 for monarchy/merchant_republic/theocracy, 3 for
///   communism/democracy/fascism, 4 for the modern three
/// - **policy cards** — `charismatic_leader` (+2/turn),
///   `gunboat_diplomacy` (+4/turn)
/// - **buildings** — `consulate` (+2), `chancery` (+3)
///
/// If the agent holds an early government, slots neither card and builds
/// neither building, the shortfall is a straightforward consequence and
/// each of those three is a treatment. If it already does all three, the
/// ceiling is out of reach the way expansion's was.
///
/// Run with `cargo test --release envoy_income_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn envoy_income_census() {
    const CARDS: [&str; 2] = ["charismatic_leader", "gunboat_diplomacy"];
    const BUILDINGS: [&str; 2] = ["consulate", "chancery"];

    for (label, players, width, height, city_states) in [
        ("eval 4p 24x16", 4usize, 24i32, 16i32, 4usize),
        ("large 6p 74x46", 6, 74, 46, 12),
    ] {
        let mut govs = BTreeMap::<String, u64>::new();
        let mut envoys_per_threshold: Vec<f64> = Vec::new();
        let mut influence_rate: Vec<f64> = Vec::new();
        let mut card_turns = BTreeMap::<&str, u64>::new();
        let mut building_ever = BTreeMap::<&str, u64>::new();
        let mut turns = 0u64;
        let mut civic_turns = BTreeMap::<&str, u64>::new();
        let mut diplo_slot_turns = 0u64;
        let mut diplo_quarter_games = 0u64;
        let maps = 6u64;

        for map in 0..maps {
            let mut game = Game::new_full(
                players,
                width,
                height,
                480_000 + map,
                200,
                city_states,
                false,
            );
            let mut ais: Vec<AdvancedAi> =
                (0..game.players.len()).map(|_| deployed_agent()).collect();
            game.set_fog_memory(false);
            let mut built_here = BTreeSet::<&str>::new();
            while game.winner.is_none() && game.turn <= game.max_turns {
                let pid = game.current;
                ais[pid].take_turn(&mut game, pid);
                if game.winner.is_none() && game.current == pid {
                    let _ = game.apply(pid, &crate::game::Action::EndTurn);
                }
                if pid != 0 {
                    continue;
                }
                turns += 1;
                let seat = &game.players[0];
                let gov = seat.government.clone().unwrap_or_else(|| "none".into());
                *govs.entry(gov.to_string()).or_default() += 1;
                if let Some(spec) = seat
                    .government
                    .as_ref()
                    .and_then(|g| game.rules.governments.get(g.as_str()))
                {
                    envoys_per_threshold.push(spec.envoys_per_threshold as f64);
                    influence_rate.push(spec.influence_per_turn);
                } else {
                    envoys_per_threshold.push(0.0);
                    influence_rate.push(0.0);
                }
                for card in CARDS {
                    if seat.policies.iter().any(|p| p.as_str() == card) {
                        *card_turns.entry(card).or_default() += 1;
                    }
                }
                for civic in ["political_philosophy", "ideology"] {
                    if seat.civics.iter().any(|c| c.as_str() == civic) {
                        *civic_turns.entry(civic).or_default() += 1;
                    }
                }
                if game.gov_slots(0).diplomatic > 0 {
                    diplo_slot_turns += 1;
                }
                if game.cities.values().any(|c| {
                    c.owner == 0
                        && c.districts
                            .keys()
                            .any(|d| d.as_str() == "diplomatic_quarter")
                }) && built_here.insert("diplomatic_quarter")
                {
                    diplo_quarter_games += 1;
                }
                for b in BUILDINGS {
                    if game
                        .cities
                        .values()
                        .any(|c| c.owner == 0 && c.buildings.iter().any(|x| x.as_str() == b))
                        && built_here.insert(b)
                    {
                        *building_ever.entry(b).or_default() += 1;
                    }
                }
            }
        }

        let mean = |v: &Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
        println!("\n=== envoy income [{label}]: {turns} seat-turns over {maps} maps ===");
        println!(
            "  ★ envoys_per_threshold held   mean {:.2}   (1 = earliest tier, 4 = modern)",
            mean(&envoys_per_threshold)
        );
        println!(
            "  government influence/turn     mean {:.2}",
            mean(&influence_rate)
        );
        let mut rows: Vec<(&String, &u64)> = govs.iter().collect();
        rows.sort_by(|a, b| b.1.cmp(a.1));
        println!("  governments held (top 4):");
        for (name, count) in rows.into_iter().take(4) {
            println!(
                "    {name:<24} {:>5.1}% of turns",
                *count as f64 / turns.max(1) as f64 * 100.0
            );
        }
        println!("  ★ influence policy cards slotted:");
        for card in CARDS {
            let n = card_turns.get(card).copied().unwrap_or(0);
            println!(
                "    {card:<22} {:>5.1}% of turns",
                n as f64 / turns.max(1) as f64 * 100.0
            );
        }
        // ⚠ "never chosen" and "never available" are different findings.
        // Both cards need a *diplomatic policy slot* plus a civic, and both
        // buildings need a `diplomatic_quarter` district. Without these
        // three numbers the ones above measure the ruleset, not the agent.
        println!("  availability — was it ever even possible?");
        println!(
            "    political_philosophy held  {:>5.1}% of turns",
            civic_turns
                .get("political_philosophy")
                .copied()
                .unwrap_or(0) as f64
                / turns.max(1) as f64
                * 100.0
        );
        println!(
            "    ideology held              {:>5.1}% of turns",
            civic_turns.get("ideology").copied().unwrap_or(0) as f64 / turns.max(1) as f64 * 100.0
        );
        println!(
            "    a diplomatic slot open     {:>5.1}% of turns",
            diplo_slot_turns as f64 / turns.max(1) as f64 * 100.0
        );
        println!("    diplomatic_quarter built   in {diplo_quarter_games} of {maps} games");
        println!("  ★ influence buildings ever built:");
        for b in BUILDINGS {
            let n = building_ever.get(b).copied().unwrap_or(0);
            println!("    {b:<22} in {n} of {maps} games");
        }
    }
    println!();
}

/// A fixture that can legally build a named wonder: three cities so the
/// lane guards are satisfied, the buildings and adjacent district the
/// wonder requires, and one owned tile shaped to its terrain sheet.
pub(super) fn strategic_wonder_fixture(seed: u64, wonder: &str) -> (Game, u32) {
    let seed = crate::rng::fixture_seed(&format!("STRATEGICWONDER{seed}"), seed);
    let mut game = Game::new_with(crate::game::GameOptions {
        barbarians: false,
        ..crate::game::GameOptions::new(2, 40, 28, seed, 250, 6)
    });
    for settler in game.player_unit_ids(0) {
        if game.units[&settler].kind == "settler" {
            let _ = game.apply(0, &Action::FoundCity { unit: settler });
        }
    }
    let city = game.player_city_ids(0)[0];
    // Three cities: the lane never opens for a two-city empire.
    let center = game.cities[&city].pos;
    for step in [5, 8] {
        let sites: Vec<Pos> = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| game.wdist(center, *pos) == step)
            .collect();
        for site in sites {
            let settler = game.spawn_unit("settler", 0, site);
            if game.can_found_city(settler)
                && game.apply(0, &Action::FoundCity { unit: settler }).is_ok()
            {
                break;
            }
            game.remove_unit(settler);
        }
    }

    let spec = game.rules.wonders[wonder].clone();
    if let Some(tech) = spec.tech {
        let mut open = vec![tech];
        while let Some(node) = open.pop() {
            if game.players[0].techs.insert(node) {
                open.extend(game.rules.techs[&node].requires.iter().copied());
            }
        }
    }
    if let Some(civic) = spec.civic {
        let mut open = vec![civic];
        while let Some(node) = open.pop() {
            if game.players[0].civics.insert(node) {
                open.extend(game.rules.civics[&node].requires.iter().copied());
            }
        }
    }
    if spec.founded_religion {
        game.players[0].religion = Some("buddhism".to_string());
    }

    // Three buildings, the required ones among them.
    let mut buildings = vec![crate::name!("monument"), crate::name!("granary")];
    buildings.extend(spec.requires_buildings.iter().copied());
    buildings.extend(spec.requires_any_buildings.iter().take(1).copied());
    game.cities.get_mut(&city).unwrap().buildings = buildings;

    // The district the wonder must sit beside, and a tile beside it that
    // matches the wonder's terrain sheet.
    let district = spec
        .adjacent_district
        .as_ref()
        .map(|family| install_ai_test_district(&mut game, city, family.as_str()));
    let owned: Vec<Pos> = game.cities[&city].owned_tiles.to_vec();
    for pos in owned {
        if pos == center || game.wdist(pos, center) > 3 {
            continue;
        }
        if district.is_some_and(|seat| game.wdist(pos, seat) != 1) {
            continue;
        }
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        if tile.district.is_some() || tile.wonder.is_some() {
            continue;
        }
        tile.flooded = false;
        tile.improvement = None;
        tile.resource = None;
        tile.feature = spec.feature.first().cloned();
        if let Some(terrain) = spec.terrain.first() {
            tile.terrain = *terrain;
        } else if spec.feature.is_empty() {
            tile.terrain = crate::name!("grassland");
        }
        tile.hills = spec.hills.unwrap_or(false);
        break;
    }
    game.turn = 90;
    (game, city)
}

pub(super) fn wonder_plan(strategy: GrandStrategy, turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: turn,
        rush: false,
    }
}

/// ★★★★★ THE DEFECT, STATED AS A NUMBER: seven of the twenty points a
/// diplomatic victory needs are wonders, and the Diplomacy-targeted agent
/// refused all three of them at the `-10_000` sentinel — not because it
/// judged them badly, but because the wonder arm never priced
/// `spec.effects` and only opened its lane for Culture and Score.
#[test]
fn a_diplomacy_agent_may_build_the_wonders_that_carry_a_third_of_its_victory() {
    let (game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let site = game
        .wonder_sites(city, "mahabodhi_temple")
        .into_iter()
        .next()
        .expect("a legal Mahabodhi site");
    let item = Item::Wonder {
        wonder: crate::name!("mahabodhi_temple"),
        pos: site,
    };
    assert!(game.can_produce(0, city, &item));

    let treated = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    let mut control = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    control.disable_strategic_wonders();
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);

    let refused = control.production_value(&game, 0, city, &item, &plan, &control.counts(&game, 0));
    assert!(
        refused <= -9_999.0,
        "the defect: a Diplomacy agent refuses a wonder worth two of its \
         twenty victory points outright ({refused})"
    );
    let priced = treated.production_value(&game, 0, city, &item, &plan, &treated.counts(&game, 0));
    assert!(
        priced > 0.0,
        "the repair: the same wonder is a legal, positively-valued build \
         ({priced})"
    );
}

/// And the lane stays shut for a wonder this victory does not need. The
/// arm opens a lane for the wonders that finish the game the agent is
/// playing for, which is not the same thing as opening it for wonders.
#[test]
fn a_wonder_the_chosen_victory_does_not_need_is_still_refused() {
    let (game, city) = strategic_wonder_fixture(6_404, "great_library");
    let site = game
        .wonder_sites(city, "great_library")
        .into_iter()
        .next()
        .expect("a legal Great Library site");
    let item = Item::Wonder {
        wonder: crate::name!("great_library"),
        pos: site,
    };
    assert!(game.can_produce(0, city, &item));

    let scientist = AdvancedAi::targeting(VictoryTarget::Science);
    let diplomat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    let beakers = scientist.production_value(
        &game,
        0,
        city,
        &item,
        &wonder_plan(GrandStrategy::Science, game.turn),
        &scientist.counts(&game, 0),
    );
    let no_votes = diplomat.production_value(
        &game,
        0,
        city,
        &item,
        &wonder_plan(GrandStrategy::Diplomacy, game.turn),
        &diplomat.counts(&game, 0),
    );
    assert!(
        beakers > 0.0,
        "the unresearched half of the tech tree, boosted, is a Science \
         wonder ({beakers})"
    );
    assert!(
        no_votes <= -9_999.0,
        "and buys a Diplomacy agent no votes, so its lane stays shut \
         ({no_votes})"
    );
}

/// ⚠ The Conquest lane is priced at nothing on purpose, and this pins it.
/// Wonders that put units on the map looked like a Domination arm and
/// measured as a cost — `victory_eval` completed the lane 1/8 with them
/// and 3/8 without. See `strategic_wonder_value`.
#[test]
fn the_conquest_lane_buys_no_wonders_and_that_is_deliberate() {
    let (game, city) = strategic_wonder_fixture(6_404, "statue_of_zeus");
    let spec = game.rules.wonders["statue_of_zeus"].clone();
    let general = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(
        general.strategic_wonder_value(&game, 0, city, &spec, GrandStrategy::Conquest),
        0.0,
        "seven free units is not a reason to stop building units"
    );
}

/// ★★★★ The live seat built one Scout on turn 2 and owned zero recon units
/// from t150 to the end of run civvis-20260818T212725Z, while the loyalty
/// forecast refused its four idle Settlers' candidate sites 115 times with
/// one reason: unexplored ground. `recon_replacement` was ON the whole time —
/// its rebuild logic lives in `BasicAi::pick_item`, which the strategic
/// governor never routes through. `reserve_idle_land_recon` is that
/// treatment's reach into the governor: one idle, non-threatened queue gets
/// the fastest recon unit while `recon_is_the_missing_arm` says the empire
/// is blind, and `--without recon-replacement` still withholds the whole arm.
#[test]
fn the_missing_land_eye_claims_one_idle_queue() {
    let (mut game, capital, home) = empire_with_a_capital(71_127);
    let second = found_nearby_test_city(&mut game, 0, home);
    // No recon anywhere, and dark passable land past the city lights: the
    // arm is missing in exactly the measured shape.
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let known: Vec<Pos> = game.wdisk(home, 3);
    game.players[0].explored.clear();
    game.players[0].explored.extend(known);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };
    let is_recon = |game: &Game, cid: u32| {
        matches!(game.cities[&cid].queue.first(),
        Some(Item::Unit { unit })
            if game.rules.units.get(unit.as_str()).is_some_and(|spec| {
                spec.class == "military" && spec.promotion_class == "recon"
            }))
    };

    // The withheld arm reserves nothing.
    {
        let mut withheld_board = game.clone();
        let mut withheld = AdvancedAi::new();
        withheld.enable_live_bridge_universe();
        withheld.disable_recon_replacement();
        withheld.reserve_idle_land_recon(&mut withheld_board, 0, &plan);
        assert!(
            !is_recon(&withheld_board, capital) && !is_recon(&withheld_board, second),
            "--without recon-replacement must also withhold the governor's reach"
        );
    }

    // The live seat claims exactly one idle queue for the missing eye.
    let mut live = AdvancedAi::new();
    live.enable_live_bridge_universe();
    live.reserve_idle_land_recon(&mut game, 0, &plan);
    let reserved = [capital, second]
        .iter()
        .filter(|cid| is_recon(&game, **cid))
        .count();
    assert_eq!(reserved, 1, "one idle queue holds the recon unit");

    // The arm's own target governs: with two cities it retains a spare eye
    // (`RECON_ARM_MAX`), so a second call fills the second queue — and a
    // third claims nothing, because queued recon counts toward the arm.
    let mut again = game.clone();
    live.reserve_idle_land_recon(&mut again, 0, &plan);
    live.reserve_idle_land_recon(&mut again, 0, &plan);
    let after = [capital, second]
        .iter()
        .filter(|cid| is_recon(&again, **cid))
        .count();
    assert_eq!(after, 2, "the arm fills to its own target and stops");

    // A fully charted world needs no land eye at all.
    let mut charted = game.clone();
    for cid in [capital, second] {
        charted.cities.get_mut(&cid).unwrap().queue.clear();
    }
    let all: Vec<Pos> = charted.map.tiles.keys().copied().collect();
    charted.players[0].explored.extend(all);
    live.reserve_idle_land_recon(&mut charted, 0, &plan);
    assert!(
        !is_recon(&charted, capital) && !is_recon(&charted, second),
        "a charted world reserves nothing"
    );
}

/// Three mutually adjacent land tiles with nothing on them, and a unit with
/// movement to spare, so a whole loop fits inside one turn.
fn hex_triangle(game: &crate::game::Game) -> Option<[(i32, i32); 3]> {
    let open = |pos: (i32, i32)| {
        game.map
            .get(pos)
            .is_some_and(|tile| !game.rules.is_water(tile))
            && game.unit_ids_at(pos).is_empty()
    };
    for (a, _) in game.map.tiles.iter() {
        if !open(*a) {
            continue;
        }
        for b in game.nbrs(*a) {
            if !open(b) {
                continue;
            }
            for c in game.nbrs(*a) {
                if c != b && open(c) && game.wdist(b, c) == 1 {
                    return Some([*a, b, c]);
                }
            }
        }
    }
    None
}

/// ★★★★ THE FAITH THAT BUYS THE PANTHEON IS ONE CARD, AND THE PLAN KEPT
/// THROWING IT AWAY. See `AdvancedAi::expansion_pantheon`: God-King is the
/// live capital's only early Faith, the portfolio replaced it at the first
/// civic after Code of Laws, and the pantheon landed at median t22 and as late
/// as t108 with 6–9 Faith banked against a price of 12.5. With the flag on the
/// card is wanted first while the pantheon is unfounded and unaffordable, and
/// released the turn it is founded; ordinary and frozen controllers keep the
/// bred deck.
#[test]
fn the_expansion_pantheon_keeps_god_king_until_the_pantheon_is_founded() {
    let slotted = |treated: bool, pantheon: Option<&str>, faith: f64| {
        let mut game = Game::new(2, 32, 24, 5_417, 250, 0);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("starting settler");
        game.apply(0, &Action::FoundCity { unit: settler })
            .expect("found city");
        // The live seat at its first civic swap: Chiefdom's lone economic
        // slot, with God-King, Urban Planning, Ilkum and Colonization all on
        // offer.
        game.players[0].government = Some("chiefdom".to_string());
        game.players[0].civics.extend([
            crate::name!("code_of_laws"),
            crate::name!("craftsmanship"),
            crate::name!("foreign_trade"),
            crate::name!("early_empire"),
        ]);
        game.players[0].policies.clear();
        game.players[0].pantheon = pantheon.map(str::to_string);
        game.players[0].faith = faith;
        let mut ai = AdvancedAi::new();
        if treated {
            ai.enable_expansion_pantheon();
        }
        ai.refresh_research_weight(&game);
        ai.strategic_policies(&mut game, 0, GrandStrategy::Expansion);
        game.players[0].policies.clone()
    };
    let god_king = crate::name!("god_king");

    // Off: the bred deck never wants the Faith card.
    assert!(
        !slotted(false, None, 0.0).contains(&god_king),
        "the ordinary controller keeps its deck"
    );
    // On, no pantheon, no Faith: God-King holds the slot.
    assert!(
        slotted(true, None, 0.0).contains(&god_king),
        "the pantheon is God-King's alone until it is founded"
    );
    // On, the price already banked: the slot goes back to the plan.
    assert!(
        !slotted(true, None, 200.0).contains(&god_king),
        "Faith enough for the pantheon frees the slot"
    );
    // On, pantheon founded: released the same turn.
    assert!(
        !slotted(true, Some("religious_settlements"), 0.0).contains(&god_king),
        "a founded pantheon releases the card"
    );

    // Frozen and ordinary controllers never carry the flag.
    assert!(!AdvancedAi::new().expansion_pantheon);
    assert!(!AdvancedAi::legacy().expansion_pantheon);
    assert!(!AdvancedAi::new().base.expansion_pantheon);
}

/// Every Great Person class stays recruitable to the Information era.
///
/// ★★★★★ A CLASS THAT RUNS OUT STOPS BEING AN ECONOMY AND BECOMES FAITH.
/// `Game::unused_great_person_faith` faithfully models Civilization VI's
/// `GetFaithFromUnusedGreatPeoplePoints`: once a class has nobody left to
/// recruit, every point per turn it earns is paid out as Faith instead. That
/// is correct, and it made a content gap invisible. The shipped roster held 29
/// individuals against Gathering Storm's 213, and **every class was empty from
/// the Atomic era on** — so from the midgame the Campus, Theatre Square and
/// Harbour output an empire had spent the whole game building stopped
/// producing Great People at all.
///
/// Measured over eight 6-player 200-turn games, 48 empire-games, paired
/// against the same seeds: **26.6% of all non-prophet Great Person points were
/// converted to Faith, and seven of the eight non-prophet classes ran dry** —
/// writer by median turn 106, artist 139, scientist 159, admiral 160. With the
/// roster filled out to 65 the same measurement reports 5.4%, three classes
/// running dry and none before turn 172, and **229 Great People recruited
/// against 125**.
///
/// ⚠ Prophet is excluded on purpose, and is the one class this must not
/// demand. Civilization VI stops offering Prophets once the map's religions
/// are claimed, and `great_person_class_earnable` already models that; its
/// points becoming Faith is the rule, not a gap.
#[test]
fn every_great_person_class_is_recruitable_to_the_information_era() {
    const INFORMATION: usize = 7;
    let rules = crate::rules::Rules::shipped();
    let mut eras: std::collections::BTreeMap<&str, std::collections::BTreeSet<usize>> =
        std::collections::BTreeMap::new();
    for spec in rules.great_people.values() {
        eras.entry(spec.kind.as_str()).or_default().insert(spec.era);
    }
    assert!(
        eras.len() >= 8,
        "the roster should span every class: {eras:?}"
    );
    for (kind, present) in &eras {
        if *kind == "prophet" {
            continue;
        }
        let first = *present.iter().next().expect("a class with no era");
        let missing: Vec<usize> = (first..=INFORMATION)
            .filter(|era| !present.contains(era))
            .collect();
        assert!(
            missing.is_empty(),
            "{kind} first appears in era {first} and then has no individual for \
             era(s) {missing:?}; every point that class earns after the gap is \
             paid out as Faith instead"
        );
    }
}

use super::great_person_housing::{GreatPersonRemedy, StuckGreatPerson};

/// A two-seat world with contact made, player 0 holding a capital with a
/// Theater Square and the civic that makes an Amphitheater buildable.
fn great_person_housing_fixture(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(2, 28, 18, seed, 300, 0, false);
    game.record_contact(0, 1);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
        game.players[pid]
            .civics
            .insert(crate::name!("drama_poetry"));
        game.players[pid].techs.insert(crate::name!("writing"));
        game.players[pid].gold = 1_000.0;
    }
    game.turn = 60;
    game.current = 0;
    let capital = game.player_city_ids(0)[0];
    install_ai_test_district(&mut game, capital, "theater_square");
    (game, capital)
}

fn writing_works(game: &Game, pid: usize) -> i64 {
    game.players[pid]
        .counters
        .get("great_work:writing")
        .copied()
        .unwrap_or(0)
}

fn great_person_housing_plan(game: &Game, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    }
}

/// ★★★★ A GREAT PERSON THE EMPIRE HAS EARNED AND CANNOT USE IS A RACE LOST
/// FOR NOTHING. A Science seat's Theater Square has earned a full Writer and
/// owns no Writing slot but the Palace's one: the claim is blocked, the
/// shipped agent leaves the queue empty (its production chooser vetoes the
/// Amphitheater at −10,000 off the Culture lane), and the points sit. With
/// `great_person_housing` the square's city starts the Amphitheater.
#[test]
fn a_writer_at_the_price_with_no_slot_starts_an_amphitheater_whatever_the_lane() {
    let (mut game, capital) = great_person_housing_fixture(71_301);
    let cost = game.gp_cost(0, "writer");
    game.players[0].gpp.insert("writer".to_string(), cost);
    assert!(
        !game.can_activate_current_great_person(0, "writer"),
        "two Writing slots are needed and only the Palace's universal slot exists"
    );
    let plan = great_person_housing_plan(&game, GrandStrategy::Science);
    let amphitheater = Item::Building {
        building: crate::name!("amphitheater"),
    };
    assert!(game.can_produce(0, capital, &amphitheater));

    let mut stock = AdvancedAi::new();
    stock.disable_great_person_housing();
    assert_eq!(
        stock.stuck_great_people(&game, 0),
        vec![StuckGreatPerson {
            kind: "writer".to_string(),
            remedy: GreatPersonRemedy::Slots("writing", 2),
            due: true,
            turns_to_due: 0.0,
        }],
        "the Writer is the one stuck class"
    );
    let mut untouched = game.clone();
    assert!(!stock.great_person_housing(&mut untouched, 0, &plan));
    assert!(
        untouched.cities[&capital].queue.is_empty(),
        "off: nothing is reserved"
    );

    let mut ai = AdvancedAi::new();
    ai.enable_great_person_housing();
    let mut housed = game.clone();
    assert!(ai.great_person_housing(&mut housed, 0, &plan));
    assert_eq!(
        housed.cities[&capital].queue.first(),
        Some(&amphitheater),
        "on: the square's city starts the slot building"
    );
    // One reservation per class: the next turn sees the Amphitheater queued
    // and does not touch another city or re-issue the order.
    assert!(!ai.great_person_housing(&mut housed, 0, &plan));
}

/// The building starts ahead of the person — within the lead — and not for
/// points that are still forty turns out.
#[test]
fn the_slot_building_starts_within_the_lead_and_not_before() {
    let (game, capital) = great_person_housing_fixture(71_302);
    let rate = game.great_person_points_per_turn(0)["writer"];
    assert!(rate > 0.0, "a Theater Square earns Writer points");
    let cost = game.gp_cost(0, "writer");
    let plan = great_person_housing_plan(&game, GrandStrategy::Expansion);
    let mut ai = AdvancedAi::new();
    ai.enable_great_person_housing();

    let mut soon = game.clone();
    soon.players[0]
        .gpp
        .insert("writer".to_string(), cost - rate * 10.0);
    let stuck = ai.stuck_great_people(&soon, 0);
    assert_eq!(stuck.len(), 1);
    assert!(!stuck[0].due);
    assert!((stuck[0].turns_to_due - 10.0).abs() < 1e-6);
    assert!(ai.great_person_housing(&mut soon, 0, &plan));
    assert!(matches!(
        soon.cities[&capital].queue.first(),
        Some(Item::Building { building }) if *building == crate::name!("amphitheater")
    ));

    let mut far = game.clone();
    far.players[0]
        .gpp
        .insert("writer".to_string(), cost - rate * 40.0);
    assert!(ai.stuck_great_people(&far, 0).is_empty());
    assert!(!ai.great_person_housing(&mut far, 0, &plan));
    assert!(far.cities[&capital].queue.is_empty());
}

/// ★★★★ SELL TO MAKE ROOM. Both Writing slots of the only Amphitheater are
/// full, the Writer is due, and nothing with a Writing slot can be started
/// anywhere: the gene sells one duplicate work to a rival with an open slot,
/// which frees the slot the Palace's universal one completes, and recruits
/// the Writer the same turn — two new works for one sold, plus the Gold.
/// Off, the works stay, the Writer stays on the market, and the points sit.
/// The plan's target is never sold a work.
#[test]
fn a_due_writer_no_city_can_house_sells_a_duplicate_and_recruits() {
    let (mut game, capital) = great_person_housing_fixture(71_304);
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    game.players[0]
        .counters
        .insert("great_work:writing".to_string(), 2);
    let rival = game.player_city_ids(1)[0];
    install_ai_test_district(&mut game, rival, "theater_square");
    game.cities
        .get_mut(&rival)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let cost = game.gp_cost(0, "writer");
    game.players[0].gpp.insert("writer".to_string(), cost);
    assert!(!game.can_house_great_works(0, "writing", 2));
    assert!(!game.can_activate_current_great_person(0, "writer"));
    assert!(
        game.quick_deals(0)
            .iter()
            .any(|deal| deal.category == "great_work"
                && deal.direction == "sell"
                && deal.item == "writing"),
        "the market quotes the duplicate"
    );
    let plan = great_person_housing_plan(&game, GrandStrategy::Science);
    let claimed = |game: &Game| {
        game.players[0]
            .gp_claimed
            .get("writer")
            .copied()
            .unwrap_or(0)
    };

    let mut kept = game.clone();
    let mut stock = AdvancedAi::new();
    stock.disable_great_person_housing();
    assert!(!stock.great_person_housing(&mut kept, 0, &plan));
    assert_eq!(writing_works(&kept, 0), 2);
    assert_eq!(claimed(&kept), 0);

    let mut ai = AdvancedAi::new();
    ai.enable_great_person_housing();
    let mut sold = game.clone();
    assert!(ai.great_person_housing(&mut sold, 0, &plan));
    assert_eq!(claimed(&sold), 1, "the Writer is recruited the same turn");
    assert_eq!(writing_works(&sold, 0), 3, "one work sold, two written");
    assert_eq!(writing_works(&sold, 1), 1);
    assert!(sold.players[0].gold > 1_000.0, "the sale is paid");
    assert!(
        sold.cities[&capital].queue.is_empty(),
        "no building was reserved"
    );

    let mut targeted = game.clone();
    let mut hostile = great_person_housing_plan(&targeted, GrandStrategy::Conquest);
    hostile.target_player = Some(1);
    assert!(!ai.great_person_housing(&mut targeted, 0, &hostile));
    assert_eq!(writing_works(&targeted, 0), 2);
    assert_eq!(
        claimed(&targeted),
        0,
        "the campaign target is never sold a work"
    );
}

/// ★★★★ THE LAST RUNG. Every slot full, nothing with a slot buildable, and
/// the only other civilization at war (no market): a due Writer opens a
/// Theater Square in the city that has none. With a buyer the sale comes
/// first and no district is started.
#[test]
fn a_due_writer_with_no_buyer_opens_a_new_theater_square() {
    let (mut game, capital) = great_person_housing_fixture(71_308);
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    game.players[0]
        .counters
        .insert("great_work:writing".to_string(), 2);
    let home = game.cities[&capital].pos;
    let second = found_nearby_test_city(&mut game, 0, home);
    game.cities.get_mut(&second).unwrap().pop = 4;
    let cost = game.gp_cost(0, "writer");
    game.players[0].gpp.insert("writer".to_string(), cost);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    assert!(game.quick_deals(0).is_empty(), "a war closes the market");
    let plan = great_person_housing_plan(&game, GrandStrategy::Science);
    let mut ai = AdvancedAi::new();
    ai.enable_great_person_housing();
    assert!(ai.great_person_housing(&mut game, 0, &plan));
    assert!(
        matches!(
            game.cities[&second].queue.first(),
            Some(Item::District { district, .. }) if game.district_family(*district) == "theater_square"
        ),
        "the city without a square starts one"
    );
    assert_eq!(writing_works(&game, 0), 2, "nothing to sell");
    assert!(
        !ai.great_person_housing(&mut game, 0, &plan),
        "one square at a time"
    );
}

/// A slot building outranks a sale: with the Amphitheater full but a second
/// city able to build one, the gene reserves that city and sells nothing.
#[test]
fn a_buildable_slot_outranks_a_sale() {
    let (mut game, capital) = great_person_housing_fixture(71_305);
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    game.players[0]
        .counters
        .insert("great_work:writing".to_string(), 2);
    let home = game.cities[&capital].pos;
    let second = found_nearby_test_city(&mut game, 0, home);
    install_ai_test_district(&mut game, second, "theater_square");
    let rival = game.player_city_ids(1)[0];
    install_ai_test_district(&mut game, rival, "theater_square");
    game.cities
        .get_mut(&rival)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let cost = game.gp_cost(0, "writer");
    game.players[0].gpp.insert("writer".to_string(), cost);
    let plan = great_person_housing_plan(&game, GrandStrategy::Science);
    let mut ai = AdvancedAi::new();
    ai.enable_great_person_housing();
    assert!(ai.great_person_housing(&mut game, 0, &plan));
    assert!(matches!(
        game.cities[&second].queue.first(),
        Some(Item::Building { building }) if *building == crate::name!("amphitheater")
    ));
    assert_eq!(writing_works(&game, 0), 2, "nothing sold");
}

/// ★★★★ FIVE OF THIRTY-SIX SEATS ENDED THE PROBE GAMES WITH ENGINEER POINTS
/// AT FOURTEEN TIMES THE PRICE. Every second Engineer (Imhotep, Eiffel,
/// Tesla, Roebling, von Braun) spends charges on a wonder under construction
/// — 2 × 175 production doubled for an ancient wonder, up to 1,400 — and is
/// refused until one is queued; off the Culture lane the chooser never
/// queues one, so the points pile up for the rest of the game (198 blocked
/// seat-turns in six games, the most of any class). With the gene a due
/// wonder Engineer starts the cheapest available wonder, which the charges
/// then all but complete. An Engineer still ten turns out starts nothing.
#[test]
fn a_due_wonder_engineer_starts_the_cheapest_wonder_for_its_charges() {
    let (mut game, capital) = great_person_housing_fixture(71_307);
    game.players[0].techs.insert(crate::name!("irrigation"));
    game.cities.get_mut(&capital).unwrap().pop = 7;
    // A river edge on a flat owned tile: the Hanging Gardens become legal.
    let center = game.cities[&capital].pos;
    let bank = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != center
                && game.map.tiles[position].district.is_none()
                && game.map.tiles[position].improvement.is_none()
                && game.rules.is_passable(&game.map.tiles[position])
                && game.map.tiles[position].feature.is_none()
                && game.map.tiles[position].terrain != crate::name!("coast")
                && game.map.tiles[position].terrain != crate::name!("ocean")
        })
        .expect("a flat owned tile");
    game.map.tiles.get_mut(&bank).unwrap().river_edges[0] = true;
    let (_, imhotep) = game.current_great_person("engineer").unwrap();
    assert!(
        imhotep.effects.contains_key("wonder_production"),
        "the first Engineer offered is the wonder builder"
    );
    let cheapest = BasicAi::cheapest_available_wonder(&game, 0, capital)
        .expect("the capital can start some ancient wonder");
    let cost = game.gp_cost(0, "engineer");
    let plan = great_person_housing_plan(&game, GrandStrategy::Science);
    let mut ai = AdvancedAi::new();
    ai.enable_great_person_housing();

    let mut due = game.clone();
    due.players[0].gpp.insert("engineer".to_string(), cost);
    assert!(!due.can_activate_current_great_person(0, "engineer"));
    assert_eq!(
        ai.stuck_great_people(&due, 0),
        vec![StuckGreatPerson {
            kind: "engineer".to_string(),
            remedy: GreatPersonRemedy::Wonder,
            due: true,
            turns_to_due: 0.0,
        }]
    );
    assert!(ai.great_person_housing(&mut due, 0, &plan));
    assert_eq!(due.cities[&capital].queue.first(), Some(&cheapest));
    assert!(
        due.can_activate_current_great_person(0, "engineer"),
        "the queued wonder lifts the block; the turn's end claims the Engineer"
    );

    let mut soon = game.clone();
    soon.players[0]
        .gpp
        .insert("engineer".to_string(), cost - 1.0);
    // A Theater Square earns no Engineer points: the class is not on its way.
    assert!(ai.stuck_great_people(&soon, 0).is_empty());
    install_ai_test_district(&mut soon, capital, "industrial_zone");
    let rate = soon.great_person_points_per_turn(0)["engineer"];
    assert!(rate > 0.0);
    soon.players[0]
        .gpp
        .insert("engineer".to_string(), cost - rate * 10.0);
    let stuck = ai.stuck_great_people(&soon, 0);
    assert_eq!(stuck.len(), 1, "ten turns out is inside the lead");
    assert!(!stuck[0].due);
    assert!(!ai.great_person_housing(&mut soon, 0, &plan));
    assert!(
        soon.cities[&capital].queue.is_empty(),
        "a wonder is not started on speculation"
    );
}

/// An Admiral who leads a formation waits on a military sea unit (75 blocked
/// seat-turns in the probe), not on a Harbor: the remedy is read from the
/// person's effects, and a coastal city builds the ship.
#[test]
fn a_due_formation_admiral_is_answered_with_a_ship_not_a_harbor() {
    let effects: std::collections::BTreeMap<String, f64> =
        [("naval_unit_formation".to_string(), 1.0)]
            .into_iter()
            .collect();
    assert_eq!(
        AdvancedAi::great_person_remedy("admiral", &effects),
        Some(GreatPersonRemedy::SeaUnit)
    );
    let trade: std::collections::BTreeMap<String, f64> =
        [("free_lighthouse".to_string(), 1.0)].into_iter().collect();
    assert_eq!(
        AdvancedAi::great_person_remedy("admiral", &trade),
        Some(GreatPersonRemedy::District("harbor"))
    );
    let promotion: std::collections::BTreeMap<String, f64> =
        [("land_unit_promotion_level".to_string(), 1.0)]
            .into_iter()
            .collect();
    assert_eq!(
        AdvancedAi::great_person_remedy("general", &promotion),
        Some(GreatPersonRemedy::LandUnit)
    );
    let imhotep: std::collections::BTreeMap<String, f64> =
        [("wonder_production".to_string(), 175.0)]
            .into_iter()
            .collect();
    assert_eq!(
        AdvancedAi::great_person_remedy("engineer", &imhotep),
        Some(GreatPersonRemedy::Wonder)
    );
    let leonardo: std::collections::BTreeMap<String, f64> =
        [("modern_tech_boosts".to_string(), 1.0)]
            .into_iter()
            .collect();
    assert_eq!(
        AdvancedAi::great_person_remedy("engineer", &leonardo),
        Some(GreatPersonRemedy::District("industrial_zone"))
    );
}

/// Census, not an assertion: how long does a Settler walk before it founds?
///
/// `settle_siting_census` shows the chosen site is almost always the best
/// one on offer under the agent's own objective, `settle_value - 0.9/tile`.
/// That objective prices the WALK in tiles, not in turns, and a city founded
/// ten turns later is ten turns of yields the empire never sees. Nothing
/// measured the walk itself: turns from the Settler standing in its home
/// city to the city standing, how far it went, how often it changed its
/// mind, and what the extra walk bought against the nearest site it could
/// have taken. This does.
///
/// The seats play the deployment genome (`enable_engine_repairs`, which
/// ends in the gene ledger), on the gene screen's 6-player 60×38 Online
/// profile, so the turns reported are the turns the screen plays.
/// `CIVVIS_CENSUS_OPT_INS=tag,tag` switches the named `PRODUCTION_OPT_INS`
/// genes on for every major seat, so a settling gene can be read against
/// the same maps; `CIVVIS_CENSUS_MAPS` sets the map count (default 8).
///
/// First reading (2026-08-21, deployment genome): 249 foundings and 60
/// Settlers lost over 8 maps; mean 7.3 turns from build to founding,
/// median 5, p90 16, max 93; 18% walked more than ten turns; Settlers
/// walked 1.57× their straight-line distance and one in five changed
/// target at least once. That is what `settle_sooner` exists to move.
///
/// Run with `cargo test --release settler_walk_census -- --ignored --nocapture`.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn settler_walk_census() {
    struct Walk {
        owner: usize,
        born: u32,
        origin: Pos,
        last: Pos,
        tiles: i32,
        targets: BTreeSet<Pos>,
        /// Raw `settle_value` of the best LEGAL site (four tiles from every
        /// city) within six tiles of the origin, read the turn the Settler
        /// appeared — the near site it could have taken instead.
        near_value: f64,
        near_site: Option<Pos>,
    }
    let opt_ins: Vec<String> = std::env::var("CIVVIS_CENSUS_OPT_INS")
        .ok()
        .map(|text| {
            text.split(',')
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let maps = std::env::var("CIVVIS_CENSUS_MAPS")
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(8);
    let mut walks: BTreeMap<(u64, u32), Walk> = BTreeMap::new();
    // (turns, straight-line tiles, tiles walked, targets, chosen value,
    //  near value, born turn)
    let mut founded: Vec<(u32, i32, i32, usize, f64, f64, u32)> = Vec::new();
    let mut lost: Vec<(u32, i32)> = Vec::new();
    for map in 0..maps {
        let seed = 97_000_000 + map;
        let mut game = Game::new_with(GameOptions {
            speed: "online".to_string(),
            randomize_civs: true,
            ..GameOptions::new(6, 60, 38, seed, 250, 6)
        });
        game.set_fog_memory(false);
        game.set_war_ledger(false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len())
            .map(|pid| {
                let mut ai = AdvancedAi::new();
                if !game.players[pid].is_minor && !game.players[pid].is_barbarian {
                    ai.enable_engine_repairs();
                    for tag in &opt_ins {
                        let enable = GENES
                            .iter()
                            .find(|gene| gene.tag == *tag && gene.opt_in())
                            .unwrap_or_else(|| panic!("{tag} is not an opt-in gene"))
                            .enable;
                        enable(&mut ai);
                    }
                }
                ai
            })
            .collect();
        let mut known_cities: BTreeSet<u32> = game.cities.keys().copied().collect();
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            let major = !game.players[pid].is_minor && !game.players[pid].is_barbarian;
            let mut pre: BTreeMap<u32, f64> = BTreeMap::new();
            if major {
                for uid in game.player_unit_ids(pid) {
                    let unit = &game.units[&uid];
                    if unit.kind != "settler" {
                        continue;
                    }
                    pre.insert(uid, ais[pid].settle_value(&game, pid, unit.pos));
                    if walks.contains_key(&(seed, uid)) {
                        continue;
                    }
                    let origin = unit.pos;
                    let mut near_value = f64::NEG_INFINITY;
                    let mut near_site = None;
                    for pos in game.wdisk(origin, 6) {
                        let Some(tile) = game.map.get(pos) else {
                            continue;
                        };
                        if game.rules.is_water(tile)
                            || !game.rules.is_passable(tile)
                            || game.tile_is_natural_wonder(tile)
                            || game
                                .cities
                                .values()
                                .any(|city| game.wdist(city.pos, pos) < 4)
                            || tile
                                .owner_city
                                .is_some_and(|cid| game.cities[&cid].owner != pid)
                        {
                            continue;
                        }
                        let value = ais[pid].settle_value(&game, pid, pos);
                        if value > near_value {
                            near_value = value;
                            near_site = Some(pos);
                        }
                    }
                    walks.insert(
                        (seed, uid),
                        Walk {
                            owner: pid,
                            born: game.turn,
                            origin,
                            last: origin,
                            tiles: 0,
                            targets: BTreeSet::new(),
                            near_value,
                            near_site,
                        },
                    );
                }
            }
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
            if !major {
                continue;
            }
            let new_cities: Vec<(u32, Pos)> = game
                .cities
                .iter()
                .filter(|(cid, city)| {
                    city.owner == pid && city.captured_from.is_none() && !known_cities.contains(cid)
                })
                .map(|(cid, city)| (*cid, city.pos))
                .collect();
            for (cid, _) in &new_cities {
                known_cities.insert(*cid);
            }
            let tracked: Vec<(u64, u32)> =
                walks.keys().filter(|(s, _)| *s == seed).copied().collect();
            for key in tracked {
                let uid = key.1;
                let Some(walk) = walks.get_mut(&key) else {
                    continue;
                };
                if walk.owner != pid {
                    continue;
                }
                match game.units.get(&uid) {
                    Some(unit) if unit.owner == pid => {
                        walk.tiles += game.wdist(walk.last, unit.pos);
                        walk.last = unit.pos;
                        if let Some(target) = ais[pid].settler_targets.get(&uid) {
                            walk.targets.insert(*target);
                        }
                    }
                    _ => {
                        let walk = walks.remove(&key).expect("just read");
                        let turns = game.turn.saturating_sub(walk.born);
                        let city = new_cities
                            .iter()
                            .find(|(_, pos)| game.wdist(*pos, walk.last) <= 1)
                            .map(|(_, pos)| *pos);
                        match city {
                            Some(pos) => {
                                let chosen = pre.get(&uid).copied().unwrap_or(f64::NAN);
                                founded.push((
                                    turns,
                                    game.wdist(walk.origin, pos),
                                    walk.tiles,
                                    walk.targets.len(),
                                    chosen,
                                    if walk.near_site.is_some() {
                                        walk.near_value
                                    } else {
                                        f64::NAN
                                    },
                                    walk.born,
                                ));
                            }
                            None => lost.push((turns, walk.tiles)),
                        }
                    }
                }
            }
        }
        // Settlers still walking when the game ended never founded.
        let stranded: Vec<(u64, u32)> = walks.keys().filter(|(s, _)| *s == seed).copied().collect();
        for key in stranded {
            let walk = walks.remove(&key).expect("just read");
            lost.push((game.turn.saturating_sub(walk.born), walk.tiles));
        }
    }

    let percentile = |sorted: &[u32], p: f64| -> u32 {
        if sorted.is_empty() {
            return 0;
        }
        sorted[((sorted.len() - 1) as f64 * p).round() as usize]
    };
    let mut turns: Vec<u32> = founded.iter().map(|row| row.0).collect();
    turns.sort_unstable();
    let mean =
        |values: &[u32]| values.iter().map(|&v| v as f64).sum::<f64>() / values.len().max(1) as f64;
    println!(
        "\n=== settler walk census: {} settlers founded, {} lost, over {maps} maps (6p 60x38 online, deployment genome{}) ===",
        founded.len(),
        lost.len(),
        if opt_ins.is_empty() { String::new() } else { format!(" + {}", opt_ins.join(",")) }
    );
    println!(
        "  turns from build to founding: mean {:.1}   p10 {}   median {}   p90 {}   max {}",
        mean(&turns),
        percentile(&turns, 0.1),
        percentile(&turns, 0.5),
        percentile(&turns, 0.9),
        turns.last().copied().unwrap_or(0)
    );
    for bound in [3u32, 6, 10, 15, 20] {
        let over = turns.iter().filter(|&&t| t > bound).count();
        println!(
            "    walked more than {bound:>2} turns: {over:>4} ({:.1}%)",
            over as f64 / turns.len().max(1) as f64 * 100.0
        );
    }
    let straight: Vec<u32> = founded.iter().map(|row| row.1.max(0) as u32).collect();
    let walked: Vec<u32> = founded.iter().map(|row| row.2.max(0) as u32).collect();
    let mut straight_sorted = straight.clone();
    straight_sorted.sort_unstable();
    println!(
        "  tiles from the home city, straight line: mean {:.1}   median {}   p90 {}",
        mean(&straight),
        percentile(&straight_sorted, 0.5),
        percentile(&straight_sorted, 0.9)
    );
    println!(
        "  tiles actually walked: mean {:.1}   (walked/straight {:.2})",
        mean(&walked),
        mean(&walked) / mean(&straight).max(1e-9)
    );
    let retargeted = founded.iter().filter(|row| row.3 > 1).count();
    let many = founded.iter().filter(|row| row.3 > 2).count();
    println!(
        "  settlers that changed target at least once: {retargeted} ({:.1}%); twice or more: {many} ({:.1}%)",
        retargeted as f64 / founded.len().max(1) as f64 * 100.0,
        many as f64 / founded.len().max(1) as f64 * 100.0
    );
    // What did the walk buy? For every expansion Settler (the opening
    // Settlers found where they stand or a step away), compare the chosen
    // site's raw value with the best legal site within six tiles of where
    // it was built, read on the day it was built.
    let mut bought: Vec<(u32, f64, f64)> = founded
        .iter()
        .filter(|row| row.6 > 1 && row.4.is_finite() && row.5.is_finite())
        .map(|row| (row.0, row.4 - row.5, row.4))
        .collect();
    bought.sort_by_key(|a| a.0);
    if !bought.is_empty() {
        let mean_value = bought.iter().map(|row| row.2).sum::<f64>() / bought.len() as f64;
        println!(
            "  expansion foundings with a legal site within six tiles of home at birth: {} (mean chosen raw value {mean_value:.1})",
            bought.len()
        );
        for (lo, hi) in [(0u32, 3u32), (4, 6), (7, 10), (11, 15), (16, 1000)] {
            let rows: Vec<f64> = bought
                .iter()
                .filter(|(t, _, _)| *t >= lo && *t <= hi)
                .map(|(_, delta, _)| *delta)
                .collect();
            if rows.is_empty() {
                continue;
            }
            let m = rows.iter().sum::<f64>() / rows.len() as f64;
            let worse = rows.iter().filter(|d| **d < 0.0).count();
            println!(
                "    walks of {lo:>2}-{hi:<4} turns: {:>4} foundings, chosen minus best-legal-within-6-of-home = {m:+.1} raw value ({worse} founded a WORSE site than one within six tiles of home)",
                rows.len()
            );
        }
    }
    let mut by_era = [(0u32, 0.0f64); 4];
    for row in &founded {
        let slot = match row.6 {
            0..=49 => 0,
            50..=99 => 1,
            100..=149 => 2,
            _ => 3,
        };
        by_era[slot].0 += 1;
        by_era[slot].1 += row.0 as f64;
    }
    for (slot, label) in ["t0-49", "t50-99", "t100-149", "t150+"].iter().enumerate() {
        if by_era[slot].0 > 0 {
            println!(
                "    settlers built {label:>8}: {:>4}, mean walk {:.1} turns",
                by_era[slot].0,
                by_era[slot].1 / by_era[slot].0 as f64
            );
        }
    }
    if !lost.is_empty() {
        let mut lost_turns: Vec<u32> = lost.iter().map(|row| row.0).collect();
        lost_turns.sort_unstable();
        println!(
            "  lost without founding: {} — they had walked a median {} turns (p90 {})",
            lost.len(),
            percentile(&lost_turns, 0.5),
            percentile(&lost_turns, 0.9)
        );
    }
    println!();
}

// ---------------------------------------------------------------- opportunistic war

/// Two majors at peace with their capitals founded, a second city for us,
/// every unit removed, and the ground between flattened so that reach is
/// `wdist`. Returns the game, our capital's position and theirs.
fn raid_fixture() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 28, 18, 8_131, 250, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each fixture major starts with a settler");
        let position = game.units[&settler].pos;
        capitals.push(game.found_city_for(pid, position, None));
        game.remove_unit(settler);
    }
    for pid in 0..2 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    let ours = game.cities[&capitals[0]].pos;
    let theirs = game.cities[&capitals[1]].pos;
    found_nearby_test_city(&mut game, 0, ours);
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        if game.rules.is_water(tile) {
            continue;
        }
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        game.players[0].explored.insert(position);
    }
    game.record_contact(0, 1);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.turn = 30;
    game.current = 0;
    (game, ours, theirs)
}

/// An open land tile at exactly `distance` from `anchor`, and no further than
/// `home_limit` from `home`.
fn raid_tile_at(game: &Game, anchor: Pos, distance: i32, home: Pos, home_limit: i32) -> Pos {
    game.map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            g_is_open_land(game, *position)
                && game.unit_ids_at(*position).is_empty()
                && game.wdist(anchor, *position) == distance
                && game.wdist(home, *position) <= home_limit
        })
        .min()
        .expect("fixture has an open tile at that distance")
}

/// Our warrior three tiles out from the capital, their Settler two tiles
/// beyond it — inside the warrior's two-turn reach and its sight.
fn raid_settler_board() -> (Game, u32, u32) {
    let (mut game, ours, _) = raid_fixture();
    let warrior_at = raid_tile_at(&game, ours, 3, ours, 3);
    let warrior = game.spawn_test_unit("warrior", 0, warrior_at);
    let settler_at = raid_tile_at(&game, warrior_at, 2, ours, RAID_SETTLER_HOME_RADIUS);
    let settler = game.spawn_test_unit("settler", 1, settler_at);
    assert!(
        game.player_can_see(0, settler_at),
        "the fixture Settler must stand in the warrior's sight"
    );
    (game, warrior, settler)
}

/// A Settler under an enemy soldier is an attack problem, not a capture, and
/// is not priced as a prize.
#[test]
fn a_guarded_settler_is_no_raid_prize() {
    let (mut game, _, settler) = raid_settler_board();
    let settler_at = game.units[&settler].pos;
    let guard = game.spawn_test_unit("warrior", 1, settler_at);
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    assert!(ai.raid_opportunity(&game, 0).is_none());
    // An escort standing beside the Settler is a guard too.
    let beside = game
        .nbrs(settler_at)
        .into_iter()
        .find(|position| g_is_open_land(&game, *position) && game.unit_ids_at(*position).is_empty())
        .unwrap();
    game.relocate(guard, beside);
    assert!(ai.raid_opportunity(&game, 0).is_none());
    game.remove_unit(guard);
    assert!(ai.raid_opportunity(&game, 0).is_some());
}

/// While the raid is the only major war, the grand strategy keeps its
/// economic plan: no "already at war" Conquest, and no power-gap Recovery.
#[test]
fn a_raid_is_not_a_reason_to_plan_a_conquest() {
    let (mut game, _, _) = raid_settler_board();
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.take_turn(&mut game, 0);
    assert!(game.is_at_war(0, 1));
    assert!(ai.raid_only_war(&game, 0));
    game.turn += 1;
    let plan = ai.assess(&game, 0);
    assert_ne!(
        plan.strategy,
        GrandStrategy::Conquest,
        "a raid-only war does not pin the plan on Conquest"
    );
    assert_ne!(plan.strategy, GrandStrategy::Recovery);
    // The same war without the gene's bookkeeping reads "already at war".
    let mut stock = AdvancedAi::new();
    stock.disable_opportunistic_war();
    stock.disable_raid_pillage_prizes();
    let stock_plan = stock.assess(&game, 0);
    assert_eq!(stock_plan.strategy, GrandStrategy::Conquest);
}

/// Once the engine's minimum war length has passed and nothing is left in
/// reach, the raid proposes peace; before that it does not.
#[test]
fn a_raid_sues_for_peace_once_it_has_paid() {
    let (mut game, _, _) = raid_settler_board();
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.take_turn(&mut game, 0);
    let raid = ai.raid_war.clone().expect("raid opened");
    let plan = ai.assess(&game, 0);
    let peace_offered = |game: &Game| {
        game.pending_deals
            .iter()
            .any(|deal| deal.peace && deal.from == 0 && deal.to == 1)
    };
    // `take_turn` hands the turn on; the diplomacy pass acts as seat 0.
    game.current = 0;
    game.turn = raid.declared + game.standard_duration(RAID_PEACE_EARLIEST) - 1;
    ai.peace_offers.clear();
    assert!(!ai.opportunistic_war_diplomacy(&mut game, 0, &plan));
    assert!(
        !peace_offered(&game),
        "no peace before the war can legally end"
    );
    game.turn = raid.declared + game.standard_duration(RAID_PEACE_EARLIEST);
    ai.peace_offers.clear();
    assert!(!ai.opportunistic_war_diplomacy(&mut game, 0, &plan));
    assert!(
        peace_offered(&game),
        "the prize is taken and nothing is left in reach"
    );
    assert!(ai.peace_offers.contains(&1));
    // The rival accepting the offer closes the raid's bookkeeping and
    // stands the empire down from fresh wars for a while.
    game.at_war.clear();
    ai.opportunistic_war_diplomacy(&mut game, 0, &plan);
    assert!(ai.raid_war.is_none());
    assert_eq!(
        ai.peace_until,
        game.turn + game.standard_duration(RAID_REPEAT_COOLDOWN)
    );
    assert!(ai.raid_opportunity(&game, 0).is_none());
}

/// Unpillaged improvements beside our soldiers are a prize too — enough of
/// them in a later era clear the bar with no civilian in sight — and a
/// soldier standing on one pillages it once the war is open.
#[test]
fn a_cluster_of_improvements_in_reach_is_a_pillage_raid() {
    let (mut game, ours, theirs) = raid_fixture();
    let their_city = game.player_city_ids(1)[0];
    let ring: Vec<Pos> = game.cities[&their_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != theirs && g_is_open_land(&game, *position))
        .collect();
    assert!(
        ring.len() >= 6,
        "the fixture capital owns at least six open tiles"
    );
    for position in ring.iter().take(6) {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.improvement = Some(crate::name!("mine"));
        tile.pillaged = false;
    }
    let post = raid_tile_at(&game, theirs, 2, theirs, 2);
    let warrior = game.spawn_test_unit("warrior", 0, post);
    let _ = ours;
    let mut ai = AdvancedAi::new();
    ai.disable_raid_pillage_prizes();
    ai.enable_opportunistic_war();
    game.world_era = 2;
    assert!(
        ai.raid_opportunity(&game, 0).is_none(),
        "without `raid-pillage-prizes` tiles are not prizes"
    );
    ai.enable_raid_pillage_prizes();
    game.world_era = 0;
    assert!(
        ai.raid_opportunity(&game, 0).is_none(),
        "six ancient mines at {} each do not clear {}",
        PILLAGE_PRIZE_BASE,
        RAID_WAR_MIN_VALUE
    );
    game.world_era = 2;
    let opportunity = ai
        .raid_opportunity(&game, 0)
        .expect("six medieval mines in reach are a raid");
    assert!(opportunity
        .prizes
        .iter()
        .all(|prize| matches!(prize, opportunistic_war::RaidPrize::Pillage { .. })));
    assert_eq!(opportunity.prizes.len(), 6);
    let plan = ai.assess(&game, 0);
    assert!(ai.opportunistic_war_diplomacy(&mut game, 0, &plan));
    assert!(game.is_at_war(0, 1));
    // Walk the warrior onto a mine and let the raid step pillage it.
    let mine = *ring
        .iter()
        .take(6)
        .find(|position| game.unit_ids_at(**position).is_empty())
        .unwrap();
    game.relocate(warrior, mine);
    game.units.get_mut(&warrior).unwrap().moves_left = 2.0;
    assert!(game.pillageable_at(0, mine));
    let acted = ai
        .raid_prize_step(&mut game, 0, warrior, &plan, false)
        .expect("a soldier on a raid prize acts");
    assert!(acted);
    assert!(game.map.get(mine).unwrap().pillaged);
    assert_eq!(game.players[0].counters.get("pillages"), Some(&1));
}

/// The only soldier in one of our cities reaches a Settler, not a tile of
/// pillage: the answer to a raid is a counter-raid, and an empty city is its
/// prize.
#[test]
fn a_lone_garrison_counts_for_a_settler_but_not_for_pillage() {
    let (mut game, ours, theirs) = raid_fixture();
    let their_city = game.player_city_ids(1)[0];
    let ring: Vec<Pos> = game.cities[&their_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != theirs && g_is_open_land(&game, *position))
        .collect();
    for position in ring.iter().take(6) {
        game.map.tiles.get_mut(position).unwrap().improvement = Some(crate::name!("mine"));
    }
    game.world_era = 2;
    let post = raid_tile_at(&game, theirs, 2, theirs, 2);
    let warrior = game.spawn_test_unit("warrior", 0, post);
    let settler_at = raid_tile_at(&game, post, 2, ours, RAID_SETTLER_HOME_RADIUS);
    game.spawn_test_unit("settler", 1, settler_at);
    let mut ai = AdvancedAi::new();
    ai.enable_opportunistic_war();
    ai.enable_raid_pillage_prizes();
    let striker = |lone_garrison: bool| opportunistic_war::RaidStriker {
        uid: warrior,
        pos: post,
        reach: 4,
        lone_garrison,
    };
    let roaming = ai.raid_prizes_against(&game, 0, 1, &[striker(false)]);
    assert_eq!(
        roaming
            .iter()
            .filter(|prize| matches!(prize, opportunistic_war::RaidPrize::Pillage { .. }))
            .count(),
        6
    );
    assert_eq!(
        roaming
            .iter()
            .filter(|prize| matches!(prize, opportunistic_war::RaidPrize::Settler { .. }))
            .count(),
        1
    );
    let garrisoned = ai.raid_prizes_against(&game, 0, 1, &[striker(true)]);
    assert!(
        garrisoned
            .iter()
            .all(|prize| matches!(prize, opportunistic_war::RaidPrize::Settler { .. })),
        "a lone garrison reaches the Settler and none of the tiles: {garrisoned:?}"
    );
    assert_eq!(garrisoned.len(), 1);
    // And the flag is read off the board: alone in one of our cities.
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    game.relocate(warrior, home);
    assert!(AdvancedAi::lone_garrison(&game, 0, warrior));
    game.spawn_test_unit("warrior", 0, home);
    assert!(!AdvancedAi::lone_garrison(&game, 0, warrior));
}

// ---------------------------------------------------------------------------
// The air surge. See `advanced/air_surge.rs`.
// ---------------------------------------------------------------------------

/// Every ancestor of Advanced Flight except the two that make the beeline a
/// beeline. Read from the ruleset rather than listed, so a tech-tree edit
/// moves the fixture with it instead of silently leaving it three techs out
/// of a chain that is now four long.
fn air_surge_prerequisites(game: &Game) -> Vec<Name> {
    game.rules
        .tech_ancestors
        .get(air_surge::AIR_SURGE_GOAL_TECH)
        .expect("the ruleset must reach Advanced Flight")
        .iter()
        .filter(|tech| tech.as_str() != "flight" && tech.as_str() != "radio")
        .map(|tech| Name::new(tech))
        .collect()
}

/// A two-city empire exactly three technologies short of the Bomber: the
/// chain still to walk is `flight -> radio -> advanced_flight`.
///
/// The returned objective is a rival city founded 4-10 tiles from our capital,
/// so the wing's reach is a property of the fixture rather than of the seed's
/// map: `timed_war_fixture` puts the two capitals wherever the generator does,
/// which on some seeds is past a Bomber's range 10 and appoints no surge at
/// all.
fn air_surge_fixture(seed: u64) -> (Game, u32, u32) {
    let seed = crate::rng::fixture_seed(&format!("AIRSURGE{seed}"), seed);
    let (mut game, second, _) = timed_war_fixture(seed);
    for tech in air_surge_prerequisites(&game) {
        game.players[0].techs.insert(tech);
    }
    let capital = game.cities[&game.player_city_ids(0)[0]].pos;
    let objective = found_nearby_test_city(&mut game, 1, capital);
    // Grow the empire out of the founding turn. `air_surge_affordable` divides
    // the chain by the science the cities actually make, and two pop-1 cities
    // make 2.95 a turn — which prices `flight -> radio -> advanced_flight` at
    // 1,390 turns and refuses every appointment. An empire holding twenty-two
    // of Advanced Flight's twenty-four ancestors is not a pair of new
    // foundings, and the fixture should not pretend it is.
    for cid in game.player_city_ids(0) {
        game.cities.get_mut(&cid).expect("own city").pop = 12;
    }
    (game, second, objective)
}

fn air_surge_ai() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_air_surge_2();
    ai
}

/// Grant the breakthrough and two improved Aluminum sources. Gathering Storm
/// produces two Aluminum per improved source, so this is the live-run shape
/// the user reported: +4 a turn, enough to sustain a four-Bomber ceiling.
fn air_surge_arm(game: &mut Game) {
    game.players[0]
        .techs
        .insert(Name::new(air_surge::AIR_SURGE_GOAL_TECH));
    game.players[0].techs.insert(crate::name!("flight"));
    game.players[0].techs.insert(crate::name!("radio"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 400.0);
    let mut sources = Vec::new();
    for city in game.player_city_ids(0) {
        let city = &game.cities[&city];
        for position in &city.owned_tiles {
            if *position != city.pos {
                sources.push(*position);
                if sources.len() == 2 {
                    break;
                }
            }
        }
        if sources.len() == 2 {
            break;
        }
    }
    assert_eq!(
        sources.len(),
        2,
        "fixture needs two owned improvement tiles"
    );
    for position in sources {
        let tile = game.map.tiles.get_mut(&position).expect("owned tile");
        tile.resource = Some(crate::name!("aluminum"));
        tile.improvement = Some(crate::name!("mine"));
        tile.pillaged = false;
    }
    assert_eq!(game.strategic_resource_rate(0, "aluminum"), 4.0);
}

#[test]
fn gran_colombia_air_surge_uses_the_llanero_on_a_native_menu() {
    let (mut game, _, _) = air_surge_fixture(941_118);
    game.players[0].civ = "Gran Colombia".to_string();
    game.players[0].techs.insert(crate::name!("ballistics"));
    game.players[0]
        .techs
        .insert(crate::name!("military_science"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("horses"), 25.0);
    let city = game.player_city_ids(0)[0];
    std::sync::Arc::make_mut(&mut game.host_buildable).insert(
        city,
        std::collections::BTreeMap::from([(
            "unit:llanero".to_string(),
            crate::game::HostMenuEntry {
                cost: Some(330.0),
                turns: Some(5.0),
            },
        )]),
    );
    assert_eq!(
        game.player_unit_replacement(0, crate::name!("cavalry")),
        "llanero"
    );
    assert!(game.can_produce(
        0,
        city,
        &Item::Unit {
            unit: crate::name!("llanero")
        }
    ));
    assert_eq!(
        AdvancedAi::air_surge_body(&game, 0),
        Some((crate::name!("llanero"), true)),
        "the native menu offers Llaneros, not the stronger but unavailable Cuirassier"
    );
}

/// `--fresh-board` recreates city ids every frame. The objective coordinate
/// is the stable identity, so an unrelated current-board id cannot make a
/// still-Macedonian city look as though it changed owner.
#[test]
fn a_fresh_board_rebinds_the_air_surge_objective_by_coordinate() {
    let (mut game, stale_city, _) = air_surge_fixture(941_115);
    air_surge_arm(&mut game);
    let mut ai = air_surge_ai();
    ai.maintain_air_surge(&game, 0);
    let plan = ai.air_surge_plan.as_mut().expect("an appointed surge");
    let objective = plan.objective_city;
    let objective_pos = plan.objective_pos;
    assert_ne!(stale_city, objective, "the stale id must name another city");
    plan.objective_city = stale_city;
    assert_eq!(plan.objective_pos, objective_pos);

    // This is the exact condition after a fresh mirror rebuild: the retained
    // id now names a different city, while the City Center coordinate remains
    // Pella's durable identity.
    game.turn += 1;
    ai.maintain_air_surge(&game, 0);
    let rebound = ai
        .air_surge_plan
        .expect("the target still belongs to the rival");
    assert_eq!(rebound.objective_city, objective);
    assert_eq!(rebound.objective_pos, objective_pos);
    assert_eq!(
        ai.air_surge_census.aborts.get("objective changed owner"),
        None,
        "a reconstruction id change is not a capture or a stand-down"
    );
}

/// A census, not an assertion: play a full game with the gene on, sample the
/// distance to the Bomber every turn, and report what the surge actually did.
///
/// ★★★★ THIS INSTRUMENT IS WHY [`air_surge::AIR_SURGE_TECH_HORIZON`] IS NOT
/// THREE AND WHY [`AdvancedAi::air_surge_affordable`] EXISTS. At the 300-turn
/// deployment shape the seat's closest approach to Advanced Flight was six to
/// fifteen technologies, reached between turns 147 and 285, with 79 to 278
/// turns of research still to pay for. Run it before believing either that the
/// lane helps or that it hurts: a screen cannot tell "the gene lost" from "the
/// gene never fired", and this can.
///
/// `--turns` is the axis worth varying. 300 says whether the shipped shape can
/// reach the air at all; 600 says whether the machinery works when it can.
#[test]
#[ignore = "census, not an assertion; run explicitly with --nocapture"]
fn air_surge_census_at_deployment_scale() {
    let turns: u32 = std::env::var("CIVVIS_AIR_SURGE_TURNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(300);
    for seed in 941_200..941_204u64 {
        let mut game = Game::new(6, 74, 46, seed, turns, 9);
        let mut me = air_surge_ai();
        let mut others = AdvancedAi::fleet(&game);
        let mut closest = usize::MAX;
        let mut closest_turn = 0;
        let mut first_affordable = None;
        let (mut peak_bombers, mut peak_fields, mut peak_metal) = (0usize, 0usize, 0i32);
        while game.winner.is_none() && game.turn <= game.max_turns {
            let pid = game.current;
            if pid == 0 {
                let missing = AdvancedAi::air_surge_missing_techs(&game, 0);
                if missing < closest {
                    closest = missing;
                    closest_turn = game.turn;
                }
                if first_affordable.is_none() && me.air_surge_affordable(&game, 0) {
                    let (research, production) = me.air_surge_launch_estimate(&game, 0);
                    first_affordable = Some((game.turn, missing, research, production));
                }
                me.take_turn(&mut game, pid);
                peak_bombers = peak_bombers.max(
                    game.player_unit_ids(0)
                        .into_iter()
                        .filter(|uid| game.units[uid].kind == "bomber")
                        .count(),
                );
                peak_fields = peak_fields.max(
                    game.player_city_ids(0)
                        .into_iter()
                        .filter(|cid| {
                            game.city_has_district_family(
                                &game.cities[cid],
                                crate::name!("aerodrome"),
                            )
                        })
                        .count(),
                );
                peak_metal = peak_metal.max(game.connected_resource_count(0, "aluminum"));
            } else {
                others[pid].take_turn(&mut game, pid);
            }
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
        }
        let bombers = game
            .player_unit_ids(0)
            .into_iter()
            .filter(|uid| game.units[uid].kind == "bomber")
            .count();
        println!(
            "seed {seed} ({turns}t): appointments {} breakthroughs {} declarations {} \
             captures {} aborts {:?}",
            me.air_surge_census.appointments,
            me.air_surge_census.breakthroughs,
            me.air_surge_census.declarations,
            me.air_surge_census.objectives_captured,
            me.air_surge_census.aborts,
        );
        println!(
            "  closest {closest} at turn {closest_turn} | first affordable \
             {first_affordable:?} | peak: fields {peak_fields} aluminium {peak_metal} \
             bombers {peak_bombers} | techs {} bombers {bombers} cities {} score {}",
            game.players[0].techs.len(),
            game.player_city_ids(0).len(),
            game.score(0),
        );
    }
}

/// Two fronts is a war the empire is losing, and a three-technology beeline is
/// not the answer to it.
#[test]
fn a_second_front_closes_the_surge_window() {
    let (mut game, _, _) = air_surge_fixture(941_112);
    let ai = air_surge_ai();
    assert!(
        ai.air_surge_open(&game, 0),
        "peace appoints the elective attack"
    );

    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    assert!(ai.air_surge_open(&game, 0), "one front is the counter");

    // A three-major board with two of them fighting us.
    let mut crowded = Game::new_full(3, 32, 20, 941_113, 1_000, 0, false);
    for pid in 0..3 {
        let settler = crowded
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| crowded.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = crowded.units[&settler].pos;
        crowded.found_city_for(pid, position, None);
        crowded.remove_unit(settler);
    }
    let capital = crowded.cities[&crowded.player_city_ids(0)[0]].pos;
    found_nearby_test_city(&mut crowded, 0, capital);
    for tech in air_surge_prerequisites(&crowded) {
        crowded.players[0].techs.insert(tech);
    }
    crowded.turn = 60;
    crowded.current = 0;
    for other in 1..3 {
        crowded.players[0].met.insert(other);
        crowded.players[other].met.insert(0);
        crowded.at_war.insert((0, other));
        crowded.at_war.insert((other, 0));
    }
    assert!(
        !ai.air_surge_open(&crowded, 0),
        "two fronts shut the window"
    );
}

/// `guru_heals_the_corps_2`: `guru_cap` is `offensive && apostles > 0`, so
/// the founder defending its own cities can never buy the only unit that
/// heals a religious corps. The gene answers yes only when there is a damaged
/// unit to heal, even without home conversion pressure, and the defensive
/// purchase orders name the Guru so the cap can bite.
#[test]
fn a_damaged_corps_buys_a_guru_only_with_the_v2_gene() {
    let mut game = Game::new_full(2, 30, 18, 7_116, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    install_test_holy_site(&mut game, home);
    game.players[0].techs.insert(crate::name!("astrology"));
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].holy_city = Some(home);
    let pressure = &mut game.cities.get_mut(&home).unwrap().pressure;
    pressure.insert("Our Faith".to_string(), 1_000.0);
    game.players[0].faith = game.game_speed.scale(4_000.0);
    // A damaged spreader already in the field is the thing a Guru is for.
    let wounded = game.spawn_test_unit("missionary", 0, game.cities[&home].pos);
    game.units.get_mut(&wounded).unwrap().hp = 45;
    game.units.get_mut(&wounded).unwrap().religion = Some("Our Faith".to_string());

    let gurus = |game: &Game| {
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "guru")
            .count()
    };

    let mut control = game.clone();
    let mut off = AdvancedAi::new();
    for _ in 0..6 {
        off.religious_spending_with_reserve(&mut control, 0, false, 80.0);
    }
    assert_eq!(
        gurus(&control),
        0,
        "the shipped orders never name a Guru off the offensive"
    );

    let mut treated = game.clone();
    let mut on = AdvancedAi::new();
    on.enable_guru_heals_the_corps_2();
    for _ in 0..6 {
        on.religious_spending_with_reserve(&mut treated, 0, false, 80.0);
    }
    assert_eq!(gurus(&treated), 1, "the defence buys its one heal");

    // Nothing damaged: the gene has no reason to spend, and does not.
    let mut healthy = game.clone();
    healthy.units.get_mut(&wounded).unwrap().hp = 100;
    let mut spare = AdvancedAi::new();
    spare.enable_guru_heals_the_corps_2();
    for _ in 0..6 {
        spare.religious_spending_with_reserve(&mut healthy, 0, false, 80.0);
    }
    assert_eq!(
        gurus(&healthy),
        0,
        "a corps at full health is not a reason to buy a Guru"
    );
}

/// `religious_units_heal_first`: a religious unit heals only on a turn it takes
/// no action at all — `end_turn` heals when `!acted` and every move sets
/// `acted` — while `do_spread` scales the pressure a charge adds by `hp/100`.
/// The gene holds a wounded spreader that is standing in its own Holy Site's
/// heal ring, and stands aside for a city that cannot wait.
#[test]
fn a_wounded_spreader_holds_to_heal_only_with_the_gene() {
    let mut game = Game::new_full(2, 30, 18, 7_116, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    let holy_site = install_ai_test_district(&mut game, home, "holy_site");
    game.cities.get_mut(&home).unwrap().buildings =
        vec![crate::name!("shrine"), crate::name!("temple")];
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].holy_city = Some(home);
    game.players[1].religion = Some("Rival Faith".to_string());
    // Our faith holds this city comfortably, so nothing here cannot wait.
    let pressure = &mut game.cities.get_mut(&home).unwrap().pressure;
    pressure.insert("Our Faith".to_string(), 1_000.0);

    let wounded = game.spawn_test_unit("missionary", 0, holy_site);
    game.units.get_mut(&wounded).unwrap().hp = 45;
    game.units.get_mut(&wounded).unwrap().religion = Some("Our Faith".to_string());
    assert!(
        game.unit_heal_rate(wounded) > 0,
        "the fixture must actually stand in a heal ring, or the gene is inert"
    );

    let off = AdvancedAi::new();
    assert!(
        !off.religious_unit_holds_to_heal(&game, 0, wounded),
        "the gene off never holds"
    );
    let mut on = AdvancedAi::new();
    on.enable_religious_units_heal_first();
    assert!(
        on.religious_unit_holds_to_heal(&game, 0, wounded),
        "a wounded spreader in its own ring waits for the wound to close"
    );
    // And the hold is what the step actually does with it. Give the empire a
    // second city that IS slipping, several tiles away: without the gene the
    // wounded unit sets off for it at 45 hit points, which is the march this
    // gene is there to postpone.
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .values()
        .filter(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(tile.pos).is_none()
                && game.wdist(tile.pos, holy_site) > 4
        })
        .map(|tile| tile.pos)
        .collect();
    sites.sort_by_key(|position| (game.wdist(*position, holy_site), *position));
    game.current = 0;
    let distant = sites
        .into_iter()
        .find(|position| {
            let settler = game.spawn_test_unit("settler", 0, *position);
            let founded = game.can_found_city(settler)
                && game.apply(0, &Action::FoundCity { unit: settler }).is_ok();
            if !founded {
                game.remove_unit(settler);
            }
            founded
        })
        .expect("fixture needs a second settlement site");
    let slipping = game.city_at(distant).expect("the second city stands");
    let pressure = &mut game.cities.get_mut(&slipping).unwrap().pressure;
    pressure.insert("Rival Faith".to_string(), 900.0);
    assert!(
        AdvancedAi::city_needs_religious_support(&game, 0, &game.cities[&slipping], "Our Faith"),
        "the distant city must actually be slipping, or nothing marches"
    );

    let mut spent = game.clone();
    assert!(
        off.advanced_missionary_step(&mut spent, 0, wounded, false),
        "without the gene the wounded unit marches on the distant city"
    );
    let mut held = game.clone();
    assert!(
        on.religious_unit_holds_to_heal(&held, 0, wounded),
        "a city four tiles away is not one this turn's Spread could reach"
    );
    assert!(
        !on.advanced_missionary_step(&mut held, 0, wounded, false),
        "holding is reported as no action, which is how the unit heals"
    );
    assert_eq!(
        held.units[&wounded].pos, holy_site,
        "…and it is still standing in the ring that heals it"
    );
    assert_eq!(
        held.units[&wounded].charges, game.units[&wounded].charges,
        "…having spent no charge"
    );

    // A healthy unit is never held.
    let mut whole = game.clone();
    whole.units.get_mut(&wounded).unwrap().hp = 100;
    assert!(!on.religious_unit_holds_to_heal(&whole, 0, wounded));

    // Nor is a wounded one whose own city is losing its majority: the
    // defensive conversion is the whole point of holding a corps.
    let mut urgent = game.clone();
    let pressure = &mut urgent.cities.get_mut(&home).unwrap().pressure;
    pressure.insert("Rival Faith".to_string(), 900.0);
    assert!(
        !on.religious_unit_holds_to_heal(&urgent, 0, wounded),
        "a city under pressure cannot wait three turns"
    );

    // Nor is one standing where the engine would not heal it anyway.
    let mut stranded = game.clone();
    let far = stranded
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| stranded.wdist(*position, holy_site) > 3)
        .expect("the test map is bigger than the heal ring");
    stranded.units.get_mut(&wounded).unwrap().pos = far;
    stranded.relocate(wounded, far);
    assert_eq!(stranded.unit_heal_rate(wounded), 0);
    assert!(
        !on.religious_unit_holds_to_heal(&stranded, 0, wounded),
        "the hold never strands a unit somewhere it would not recover"
    );
}

// ---------------------------------------------------------------------------
// The air surge, version two: the science–domination loop. See
// `advanced/air_surge.rs`, gene `air-surge-2`.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// District planning. See `advanced/district_planning.rs`.
// ---------------------------------------------------------------------------

use super::district_planning::DistrictPlanCache;

/// A founded capital for a civilization with no unique district, on a disk
/// of bare plains out to radius six, so every plot differs only by what a
/// test raised beside it.
fn planning_capital() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
    game.players[0].civ = "America".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    for pos in game.wdisk(center, 6) {
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
            tile.river_edges = [false; 6];
        }
    }
    game.apply(0, &crate::game::Action::FoundCity { unit: settler })
        .unwrap();
    let city = game.player_city_ids(0)[0];
    (game, city, center)
}

fn district_planning_lane(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: turn,
        rush: false,
    }
}

/// Give a deterministic planning fixture the whole ring-three district board.
/// Real games acquire this land over time; a layout test needs all of the
/// relevant legal sites visible at once, without making a Gold purchase the
/// variable it is trying to measure.
fn planning_claim_disk(game: &mut Game, city: u32, radius: i32) {
    let center = game.cities[&city].pos;
    let positions = game.wdisk(center, radius);
    for pos in &positions {
        game.map.tiles.get_mut(pos).unwrap().owner_city = Some(city);
    }
    let owned = &mut game.cities.get_mut(&city).unwrap().owned_tiles;
    for pos in positions {
        if !owned.contains(&pos) {
            owned.push(pos);
        }
    }
}

/// A bare Science city with a deliberately legal Aqueduct and Dam sharing a
/// single Industrial Zone tile. A separate mountain nest keeps the Campus
/// choice unambiguous, while the cluster is the only source of meaningful
/// productive district adjacency on the board.
fn industrial_cluster_capital() -> (Game, u32, Pos, Pos, Pos) {
    let (mut game, city, center) = planning_capital();
    planning_claim_disk(&mut game, city, 3);
    game.cities.get_mut(&city).unwrap().pop = 10;
    game.players[0].techs.extend([
        crate::name!("writing"),
        crate::name!("apprenticeship"),
        crate::name!("engineering"),
        crate::name!("buttress"),
        crate::name!("currency"),
    ]);

    let aqueduct = game.nbrs(center)[0];
    let industrial = game
        .nbrs(aqueduct)
        .into_iter()
        .find(|pos| *pos != center && game.wdist(*pos, center) == 2)
        .expect("an Aqueduct neighbour in the second ring");
    let dam = game
        .nbrs(industrial)
        .into_iter()
        .find(|pos| {
            *pos != center
                && *pos != aqueduct
                && game.wdist(*pos, center) >= 2
                && game.wdist(*pos, center) <= 3
        })
        .expect("a Dam neighbour sharing the Industrial Zone tile");
    let aqueduct_source = game
        .nbrs(aqueduct)
        .into_iter()
        .find(|pos| *pos != center && *pos != industrial)
        .expect("a non-city Aqueduct river edge");
    assert!(game.map.set_river_edge(aqueduct, aqueduct_source, true));
    let dam_neighbors = game.nbrs(dam);
    assert!(game.map.set_river_edge(dam, dam_neighbors[0], true));
    assert!(game.map.set_river_edge(dam, dam_neighbors[1], true));
    game.map.tiles.get_mut(&dam).unwrap().feature = Some(crate::name!("floodplains"));

    let campus_nest = game
        .wdisk(center, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, center) == 2
                && game.wdist(*pos, aqueduct) > 1
                && game.wdist(*pos, industrial) > 1
                && game.wdist(*pos, dam) > 1
        })
        .expect("a separate Campus nest");
    assert_eq!(
        raise_mountains_beside(&mut game, campus_nest, 3, |_, pos| {
            pos != center && pos != aqueduct && pos != industrial && pos != dam
        }),
        3,
        "the Campus needs an independent three-mountain nest"
    );
    assert!(
        game.district_sites(city, crate::name!("aqueduct"))
            .contains(&aqueduct),
        "the fixture Aqueduct is actually legal"
    );
    assert!(
        game.district_sites(city, crate::name!("dam"))
            .contains(&dam),
        "the fixture Dam is actually legal"
    );
    (game, city, industrial, aqueduct, dam)
}

/// Raise mountains on `count` neighbours of `around`, skipping the city
/// center and any tile a predicate refuses.
fn raise_mountains_beside(
    game: &mut Game,
    around: Pos,
    count: usize,
    keep: impl Fn(&Game, Pos) -> bool,
) -> usize {
    let neighbors = game.nbrs(around);
    let mut raised = 0;
    for pos in neighbors {
        if raised == count || !keep(game, pos) {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = Name::new("mountain");
            raised += 1;
        }
    }
    raised
}

/// Three mountains ring one owned plot: the Campus's best ground on a board
/// where every other plot is equal. The plan gives the nest to the Campus —
/// the Science lane's heaviest family — and every other family is assigned
/// other ground rather than squatting on it.
#[test]
fn the_plan_reserves_the_nest_for_the_campus() {
    let (mut game, city, center) = planning_capital();
    let nest = game.nbrs(center)[0];
    let raised = raise_mountains_beside(&mut game, nest, 3, |_, pos| pos != center);
    assert_eq!(raised, 3, "the fixture found three neighbours to raise");
    let ai = AdvancedAi::new();
    let plan = district_planning_lane(game.turn);
    let rows = ai.city_district_plan(&game, 0, &plan, city);
    let campus = rows
        .iter()
        .find(|row| row.family.as_str() == "campus")
        .expect("the Science lane plans a campus");
    assert_eq!(campus.pos, nest, "the campus takes the mountain nest");
    assert!(campus.purchase.is_none(), "ring-one ground is owned");
    assert!(
        rows.iter()
            .all(|row| row.family.as_str() == "campus" || row.pos != nest),
        "the nest is reserved: no other family sits on it"
    );
    assert_eq!(
        campus.order, 0,
        "the Science plan claims its Campus before the Industrial cluster or another core"
    );
}

/// The plan evaluates the cluster as a build sequence rather than treating
/// every district's current yield as isolated. Campus takes its dedicated
/// nest first; then the Aqueduct and Dam reserve their shared Industrial Zone
/// neighbour, which receives their projected production adjacency.
#[test]
fn the_plan_stages_aqueduct_and_dam_before_the_industrial_zone_they_power() {
    let (mut game, city, industrial, aqueduct, dam) = industrial_cluster_capital();
    assert_eq!(game.wdist(aqueduct, industrial), 1);
    assert_eq!(game.wdist(dam, industrial), 1);
    // A standing Zone is the cleanest proof that support districts are not
    // generic filler: its one actual tile is the only productive destination
    // an Aqueduct or Dam may justify here.
    game.map.tiles.get_mut(&industrial).unwrap().district = Some(crate::name!("industrial_zone"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), industrial);
    let mut after_aqueduct = game.speculative_clone();
    after_aqueduct
        .map
        .tiles
        .get_mut(&aqueduct)
        .unwrap()
        .district_foundation = Some(crate::world::DistrictFoundation {
        district: crate::name!("aqueduct"),
        cost: 0.0,
    });
    assert!(
        after_aqueduct
            .district_sites(city, crate::name!("dam"))
            .contains(&dam),
        "the Dam remains legal after its Aqueduct support is reserved"
    );
    let assume = crate::game::adjacency::PlanAssumption {
        city_center: None,
        foundations: true,
    };
    let before_dam = after_aqueduct
        .district_adjacency_assuming(
            crate::name!("industrial_zone"),
            industrial,
            Some(&assume),
            None,
        )
        .production;
    let mut after_both = after_aqueduct.speculative_clone();
    after_both
        .map
        .tiles
        .get_mut(&dam)
        .unwrap()
        .district_foundation = Some(crate::world::DistrictFoundation {
        district: crate::name!("dam"),
        cost: 0.0,
    });
    assert!(
        after_both
            .district_adjacency_assuming(
                crate::name!("industrial_zone"),
                industrial,
                Some(&assume),
                None
            )
            .production
            > before_dam + f64::EPSILON,
        "the fixture Dam really improves the shared Industrial site"
    );
    let ai = AdvancedAi::new();
    let plan = district_planning_lane(game.turn);
    let rows = ai.city_district_plan(&game, 0, &plan, city);
    let campus = rows
        .iter()
        .find(|row| row.family.as_str() == "campus")
        .expect("the Science city plans a Campus");
    let planned_aqueduct = rows
        .iter()
        .find(|row| row.family.as_str() == "aqueduct")
        .expect("the linked Aqueduct is part of the plan");
    let planned_dam = rows
        .iter()
        .find(|row| row.family.as_str() == "dam")
        .expect("the linked Dam is part of the plan");

    assert_eq!(
        campus.order, 0,
        "Campus remains the Science plan's first claim"
    );
    assert_eq!(planned_aqueduct.pos, aqueduct);
    assert_eq!(planned_dam.pos, dam);
    assert!(planned_aqueduct.support && planned_dam.support);
    assert!(campus.order < planned_aqueduct.order && campus.order < planned_dam.order);
    assert_eq!(game.wdist(planned_aqueduct.pos, industrial), 1);
    assert_eq!(game.wdist(planned_dam.pos, industrial), 1);

    let assume = crate::game::adjacency::PlanAssumption {
        city_center: None,
        foundations: true,
    };
    let without_support = game
        .district_adjacency_assuming(
            crate::name!("industrial_zone"),
            industrial,
            Some(&assume),
            None,
        )
        .production;
    let mut staged = game.speculative_clone();
    for row in [planned_aqueduct, planned_dam] {
        staged
            .map
            .tiles
            .get_mut(&row.pos)
            .unwrap()
            .district_foundation = Some(crate::world::DistrictFoundation {
            district: row.district,
            cost: 0.0,
        });
    }
    let with_support = staged
        .district_adjacency_assuming(
            crate::name!("industrial_zone"),
            industrial,
            Some(&assume),
            None,
        )
        .production;
    assert!(
        with_support > without_support + f64::EPSILON,
        "the staged supports must create real Industrial production: {without_support} -> {with_support}"
    );
}

/// The cluster layer reads the civilization's actual Industrial variant. A
/// German Hansa therefore pulls in a Commercial Hub even on Recovery, whose
/// normal standing-city wishlist asks only for production and a Campus.
#[test]
fn hansa_planning_adds_the_commercial_hub_that_its_adjacency_uses() {
    let (mut game, city, _) = planning_capital();
    planning_claim_disk(&mut game, city, 3);
    game.players[0].civ = "Germany".to_string();
    game.cities.get_mut(&city).unwrap().pop = 10;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let rows = AdvancedAi::new().city_district_plan(&game, 0, &plan, city);
    let hansa = rows
        .iter()
        .find(|row| row.family.as_str() == "industrial_zone")
        .expect("Recovery plans its production district");
    assert_eq!(hansa.district.as_str(), "hansa");
    let hub = rows
        .iter()
        .find(|row| row.family.as_str() == "commercial_hub")
        .expect("the Hansa's +2 Commercial Hub adjacency is a planned pair");
    assert!(
        hub.support,
        "the Hub is an Industrial partner, not generic Gold"
    );
    assert!(
        hub.order < hansa.order && game.wdist(hub.pos, hansa.pos) == 1,
        "the Commercial Hub is staged beside and before its Hansa"
    );
}

/// Version 3 funds only the plan's current head for an idle city. It removes
/// version 1's extra 200-Gold headroom, but leaves the full normal reserve in
/// place.
#[test]
fn version_three_buys_only_an_idle_high_quality_head_above_full_reserve() {
    let (mut game, city, center) = planning_capital();
    let target = game
        .wdisk(center, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, center) == 2
                && game.map.tiles[pos].owner_city.is_none()
                && game
                    .nbrs(*pos)
                    .into_iter()
                    .filter(|n| game.wdist(*n, center) == 3)
                    .count()
                    == 3
        })
        .expect("a ring-two corner plot");
    assert_eq!(
        raise_mountains_beside(&mut game, target, 3, |g, pos| g.wdist(pos, center) == 3),
        3
    );
    game.players[0].explored.insert(target);
    let cost = game
        .plot_purchase_cost(0, city, target)
        .expect("the engine quotes the high-adjacency site");
    let plan = district_planning_lane(game.turn);
    let mut ai = AdvancedAi::new();
    ai.enable_district_planning_3();
    let counts = ai.counts(&game, 0);
    let mut cache = DistrictPlanCache::default();
    assert!(
        ai.district_plan_plot_score(&game, 0, &plan, &counts, city, target, cost, &mut cache)
            .is_some(),
        "the plan's first, high-quality site is eligible when the city is idle"
    );

    game.cities
        .get_mut(&city)
        .expect("the planning city exists")
        .queue
        .push(Item::Unit {
            unit: Name::new("warrior"),
        });
    let mut cache = DistrictPlanCache::default();
    assert_eq!(
        ai.district_plan_plot_score(&game, 0, &plan, &counts, city, target, cost, &mut cache),
        None,
        "a city committed to another build does not pre-buy a district plot"
    );
    game.cities
        .get_mut(&city)
        .expect("the planning city exists")
        .queue
        .clear();

    // One-city Science reserve is 300; v3 can spend the Gold above it, but
    // cannot erode it.
    game.players[0].gold = 300.0 + cost;
    assert!(ai.advanced_gold_spending(&mut game, 0, &plan));
    assert_eq!(game.map.tiles[&target].owner_city, Some(city));
    assert!(
        game.players[0].gold >= 300.0 - f64::EPSILON,
        "v3 preserved the full reserve: {}",
        game.players[0].gold
    );
}

/// Version 3 keeps version 1's quality bar while changing only the funding
/// timing.
#[test]
fn version_three_refuses_the_two_mountain_site() {
    let (mut game, city, center) = planning_capital();
    let target = game
        .wdisk(center, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, center) == 2
                && game.map.tiles[pos].owner_city.is_none()
                && game
                    .nbrs(*pos)
                    .into_iter()
                    .filter(|n| game.wdist(*n, center) == 3)
                    .count()
                    == 3
        })
        .expect("a ring-two corner plot");
    assert_eq!(
        raise_mountains_beside(&mut game, target, 2, |g, pos| g.wdist(pos, center) == 3),
        2
    );
    game.players[0].explored.insert(target);
    let cost = game
        .plot_purchase_cost(0, city, target)
        .expect("the engine quotes ring-two ground");
    let plan = district_planning_lane(game.turn);
    let mut ai = AdvancedAi::new();
    ai.enable_district_planning_3();
    let counts = ai.counts(&game, 0);
    let mut cache = DistrictPlanCache::default();
    assert_eq!(
        ai.district_plan_plot_score(&game, 0, &plan, &counts, city, target, cost, &mut cache),
        None,
        "version 3 keeps the adjacency-3 quality bar"
    );
}

/// ★ THE CONSTANT IS PINNED TO THE ENGINE. `WONDER_TALLY_SCORE_POINTS` is the
/// gene's whole premise, so it is asserted against what `Game::score` actually
/// pays for a finished wonder rather than against the literal in
/// `score_parts`. A rules change that re-scores a wonder fails here instead of
/// silently mispricing the production arm.
#[test]
fn the_tally_pays_what_the_wonder_gene_prices() {
    let mut game = Game::new(2, 32, 24, 7_741, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    let before = game.score(0);
    let position = game.cities[&city].pos;
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("great_bath"), position);
    let after = game.score(0);
    assert_eq!(
        (after - before) as f64,
        WONDER_TALLY_SCORE_POINTS,
        "the arm prices {WONDER_TALLY_SCORE_POINTS} points a wonder and the tally pays {}",
        after - before
    );
    // And it is the densest line of the tally: a building pays one.
    let before = game.score(0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("monument"));
    assert!(
        ((game.score(0) - before) as f64) < WONDER_TALLY_SCORE_POINTS,
        "a wonder must out-score a building"
    );
}

/// Build a developed three-city empire whose capital carries three buildings —
/// the state every wonder gate in the arm asks for — on a seat that is neither
/// Egypt nor China, with no victory target.
fn wonder_lane_capital(seed: u64) -> (Game, u32) {
    // No barbarians: `threatened` in `production_value` folds in
    // `barbarian_local_alarm`, and a raider beside the capital refuses every
    // wonder for reasons that have nothing to do with the gate under test.
    let mut game = Game::new_full(2, 40, 30, seed, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    game.players[0].civ = "Rome".to_string();
    for building in ["monument", "granary", "walls"] {
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
    }
    // Two more cities, so `city_count >= 3` without touching the capital.
    found_test_city(&mut game, 0);
    found_test_city(&mut game, 0);
    game.current = 0;
    assert_eq!(game.player_city_ids(0).len(), 3, "a three-city empire");
    // A capital that can actually finish a wonder inside the arm's own
    // completion budget (`turns > remaining_turns * 0.65` refuses otherwise),
    // so the test is about the lane gate and not about the clock.
    game.cities.get_mut(&city).unwrap().pop = 10;
    game.turn = 40;
    assert!(
        game.item_remaining_cost_for_city(
            0,
            city,
            &Item::Wonder {
                wonder: crate::name!("great_bath"),
                pos: game.cities[&city].pos,
            },
        ) / game.city_yields(city).production.max(1.0)
            <= 0.65 * game.max_turns.saturating_sub(game.turn) as f64,
        "the fixture capital must be able to finish a 180-production wonder"
    );
    (game, city)
}

/// The gene adds a gate; it never removes one, never stacks with a gate that
/// already paid for the same wonder, and never changes a game it is off in.
#[test]
fn wonder_score_tally_never_stacks_and_never_moves_a_gate_it_does_not_own() {
    let (game, city) = wonder_lane_capital(7_743);
    let position = game.cities[&city].pos;
    let cheap = Item::Wonder {
        wonder: crate::name!("great_bath"),
        pos: position,
    };
    let mut treated = AdvancedAi::new();
    treated.enable_wonder_score_tally();
    let shipped = AdvancedAi::new();

    // A Culture plan already opens the lane, so the tally must add nothing.
    let culture = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };
    let counts = shipped.counts(&game, 0);
    let already_open = shipped.production_value(&game, 0, city, &cheap, &culture, &counts);
    assert!(
        already_open > 0.0,
        "⭐ THE GATE ON MAIN IS THE PLAN, NOT THE CIVILIZATION. The same Roman \
         seat refused every wonder under an Expansion plan and is offered one \
         under a Culture plan, with no gene and no Egypt: `lane_opens`' \
         civilization clause is not what decides, because `assess` moves any \
         empire into the Culture lane on its own progress ({already_open})"
    );
    assert_eq!(
        treated.production_value(&game, 0, city, &cheap, &culture, &counts),
        already_open,
        "a lane that was already open must be priced identically"
    );
    // ⭐ AND THE EXTRACTION IS FAITHFUL. `wonder_ordinary_value` was lifted out
    // of the arm so the density bar and the score are one number; this pins
    // that the arm still returns exactly what it returned before — the five
    // ordinary terms plus the Culture lane's 320, scaled by the wonder
    // category gene and normalised by `(7 + turns)` — rather than trusting a
    // reading of the diff.
    let spec = &game.rules.wonders[&crate::name!("great_bath")];
    let production = game.city_yields(city).production.max(1.0);
    let turns = game.item_remaining_cost_for_city(0, city, &cheap) / production;
    let expected = (shipped.wonder_ordinary_value(spec, culture.strategy) + 320.0)
        * shipped.base.w.p_wonder
        / (7.0 + turns.max(1.0));
    assert!(
        (already_open - expected).abs() < 1e-9,
        "the arm's wonder price is its ordinary value plus the lane bonus: \
         got {already_open}, expected {expected}"
    );

    // Recovery is refused whatever the merit, exactly as the other two gates
    // refuse it: an empire under siege does not buy score.
    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: game.turn,
        rush: false,
    };
    assert!(
        treated.production_value(&game, 0, city, &cheap, &recovery, &counts) <= -9_999.0,
        "Recovery closes the tally lane"
    );

    // And an undeveloped empire is refused: two of the three cities away, the
    // development guard the live race earned holds.
    let mut small = game.clone();
    let extra: Vec<u32> = small.player_city_ids(0).into_iter().skip(1).collect();
    for other in extra {
        small.cities.remove(&other);
    }
    let expansion = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: small.turn,
        rush: false,
    };
    let counts = treated.counts(&small, 0);
    assert!(
        treated.production_value(&small, 0, city, &cheap, &expansion, &counts) <= -9_999.0,
        "a one-city empire may not race for a wonder"
    );
}

// ═══ The Missionary in the field (advanced/missionary_field.rs) ═══

/// A board with a founder, a rival faith holding its own capital, and a
/// Missionary of ours on its last charge standing beside that capital with
/// one pass already made on it.
fn last_charge_board(seed: u64) -> (Game, u32, Pos) {
    let (mut game, _home) = camp_bounty_board(seed);
    let home = game.player_city_ids(0)[0];
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].holy_city = Some(home);
    game.players[1].religion = Some("Rival Faith".to_string());
    // Our faith holds the capital comfortably, so the charge is not owed to
    // the defence unless a test says so.
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Our Faith".to_string(), 1_000.0);
    let rival = game.player_city_ids(1)[0];
    let rival_pos = game.cities[&rival].pos;
    let pressure = &mut game.cities.get_mut(&rival).unwrap().pressure;
    pressure.insert("Rival Faith".to_string(), 1_000.0);
    pressure.insert("Our Faith".to_string(), 200.0);
    let beside = open_ground_at(&game, rival_pos, 1);
    let missionary = game.spawn_test_unit("missionary", 0, beside);
    let unit = game.units.get_mut(&missionary).unwrap();
    unit.religion = Some("Our Faith".to_string());
    unit.charges = 1;
    game.current = 0;
    assert!(
        !game.is_at_war(0, 1) && game.city_religion(&game.cities[&rival]) != Some("Our Faith"),
        "fixture: the rival capital is a spread target"
    );
    (game, missionary, beside)
}

#[test]
fn a_last_charge_missionary_explores_only_with_the_gene() {
    use super::missionary_field::{MISSIONARY_EXPLORE_RADIUS, MISSIONARY_EXPLORE_TURNS};
    let (game, missionary, beside) = last_charge_board(4_401);
    let fog = game
        .wdisk(beside, MISSIONARY_EXPLORE_RADIUS)
        .into_iter()
        .filter(|position| !game.players[0].explored.contains(position))
        .count();
    assert!(
        fog > 0,
        "fixture: there must be fog within reach, or the gene is inert"
    );

    // Off: the shipped step spends the last charge on the city beside it,
    // and `do_spread` removes the unit.
    let mut spent = game.clone();
    assert!(AdvancedAi::new().advanced_missionary_step(&mut spent, 0, missionary, true));
    assert!(
        !spent.units.contains_key(&missionary),
        "the gene off spends the last charge where it stands"
    );

    // On: the unit keeps the charge and walks toward the fog.
    let mut on = AdvancedAi::new();
    on.enable_missionary_last_charge_explores();
    let mut explored = game.clone();
    assert!(on.advanced_missionary_step(&mut explored, 0, missionary, true));
    assert!(
        explored.units.contains_key(&missionary),
        "the gene on keeps the last charge"
    );
    assert_ne!(explored.units[&missionary].pos, beside, "and walks");
    assert_eq!(explored.units[&missionary].charges, 1);
    let (goal, turns) = on
        .missionary_explore_memory(missionary)
        .expect("the gene remembers the unit");
    let goal = goal.expect("a fog goal");
    assert!(!game.players[0].explored.contains(&goal), "the goal is fog");
    assert_eq!(turns, 1, "one exploring turn spent");

    // The turns spent: the charge is owed to a city, and the ordinary step
    // takes over.
    on.set_missionary_explore_turns(missionary, MISSIONARY_EXPLORE_TURNS);
    let mut done = game.clone();
    assert!(on.advanced_missionary_step(&mut done, 0, missionary, true));
    assert!(
        !done.units.contains_key(&missionary),
        "with the exploring turns spent the last charge is spent too"
    );

    // A city of ours slipping: the charge is owed to the defence and the
    // gene stands aside.
    let mut slipping = game.clone();
    let home = slipping.player_city_ids(0)[0];
    slipping
        .cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Rival Faith".to_string(), 900.0);
    assert!(AdvancedAi::city_needs_religious_support(
        &slipping,
        0,
        &slipping.cities[&home],
        "Our Faith"
    ));
    let mut defends = AdvancedAi::new();
    defends.enable_missionary_last_charge_explores();
    defends.advanced_missionary_step(&mut slipping, 0, missionary, true);
    assert!(
        defends.missionary_explore_memory(missionary).is_none(),
        "a slipping city of ours outranks the fog"
    );

    // An untouched city beside the unit is the find exploring is for.
    let mut untouched = game.clone();
    let rival = untouched.player_city_ids(1)[0];
    untouched
        .cities
        .get_mut(&rival)
        .unwrap()
        .pressure
        .remove("Our Faith");
    let mut finds = AdvancedAi::new();
    finds.enable_missionary_last_charge_explores();
    assert!(finds.advanced_missionary_step(&mut untouched, 0, missionary, true));
    assert!(
        !untouched.units.contains_key(&missionary),
        "a city our faith has never touched takes the charge"
    );
}

#[test]
fn a_religious_unit_steps_out_of_a_raiders_reach_only_with_the_gene() {
    let (mut game, home) = camp_bounty_board(4_402);
    let capital = game.player_city_ids(0)[0];
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].holy_city = Some(capital);
    game.players[1].religion = Some("Rival Faith".to_string());
    let barb = game.barb_pid.expect("a barbarian seat");
    let raider_pos = open_ground_at(&game, home, 5);
    let raider = game.spawn_test_unit("warrior", barb, raider_pos);
    let stand = game
        .nbrs(raider_pos)
        .into_iter()
        .filter(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.city_at(*position).is_none()
                && game.unit_ids_at(*position).is_empty()
        })
        .max_by_key(|position| (game.wdist(*position, home), *position))
        .expect("open ground beside the raider");
    let missionary = game.spawn_test_unit("missionary", 0, stand);
    game.units.get_mut(&missionary).unwrap().religion = Some("Our Faith".to_string());
    game.current = 0;
    assert!(
        game.threat_reach(raider).contains(&stand),
        "fixture: the stand is inside the raider's reach"
    );
    assert!(
        game.unit_visible_to(raider, 0),
        "fixture: the raider is in sight, or the fog-honest gene is inert"
    );

    let off = AdvancedAi::new();
    assert_eq!(
        off.religious_unit_evades_raiders(&mut game.clone(), 0, missionary),
        None,
        "the gene off never flees"
    );

    let mut on = AdvancedAi::new();
    on.enable_missionary_evades_raiders();
    let mut fled = game.clone();
    assert_eq!(
        on.religious_unit_evades_raiders(&mut fled, 0, missionary),
        Some(true),
        "the gene on steps out"
    );
    assert_ne!(fled.units[&missionary].pos, stand);

    // The whole turn, through the step the controller runs: it ends out of
    // the raider's reach, with every charge still in hand.
    let mut turn = game.clone();
    for _ in 0..8 {
        if turn.units[&missionary].moves_left <= 0.0
            || !on.advanced_missionary_step(&mut turn, 0, missionary, true)
        {
            break;
        }
    }
    let rest = turn.units[&missionary].pos;
    assert!(
        !turn.threat_reach(raider).contains(&rest),
        "the turn ends outside the raider's reach"
    );
    assert_eq!(turn.units[&missionary].charges, 3);

    // The march never steps back in: from safety, a route whose next tile
    // the raider reaches is refused for a safe step or a hold.
    let reach = turn.threat_reach(raider);
    let mut marched = turn.clone();
    marched.units.get_mut(&missionary).unwrap().moves_left = 4.0;
    for _ in 0..8 {
        if marched.units[&missionary].moves_left <= 0.0
            || !on.advanced_missionary_step(&mut marched, 0, missionary, true)
        {
            break;
        }
    }
    assert!(
        !reach.contains(&marched.units[&missionary].pos),
        "the march never re-enters the reach"
    );

    // Off: the shipped step walks the unit wherever its city is, raider or
    // not — it never consults the reach at all.
    let mut blind = game.clone();
    for _ in 0..8 {
        if blind.units[&missionary].moves_left <= 0.0
            || !off.advanced_missionary_step(&mut blind, 0, missionary, true)
        {
            break;
        }
    }
    assert!(blind.units.contains_key(&missionary));
}

// ═══ Defence against a rival religion, to the extent we care (advanced/religious_defence.rs) ═══

/// Three capitals: ours (player 0, no religion), the rival founder's (player
/// 1, "Runaway Faith") and a third civilization's (player 2). Player 2's
/// capital is the ground the rival's victory needs besides ours.
fn veto_board(seed: u64) -> (Game, u32, u32) {
    let mut game = Game::new_full(3, 42, 24, seed, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 150;
    game.victory_conditions.religious = true;
    game.players[1].religion = Some("Runaway Faith".to_string());
    let ours = game.player_city_ids(0)[0];
    let theirs = game.player_city_ids(2)[0];
    (game, ours, theirs)
}

#[test]
fn the_religious_veto_stakes_read_the_victory_arithmetic() {
    use super::religious_defence::RELIGIOUS_VETO_STAKE_FLOOR;
    let (mut game, ours, theirs) = veto_board(7_626);
    let off = AdvancedAi::new();
    let mut on = AdvancedAi::new();
    on.enable_religious_veto_defence();

    // Nobody holds anything: no stakes at all.
    assert_eq!(on.religious_veto_stakes(&game, 0), None);

    // The rival holds the third civilization and none of ours: half of the
    // two opponents it needs — exactly the floor.
    game.cities
        .get_mut(&theirs)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 800.0);
    let stakes = on
        .religious_veto_stakes(&game, 0)
        .expect("a rival holding another civilization is a stake");
    assert_eq!(stakes.religion, "Runaway Faith");
    assert_eq!((stakes.founder, stakes.dominated, stakes.others), (1, 1, 1));
    assert_eq!((stakes.our_cities, stakes.our_converted), (1, 0));
    assert!((stakes.stake - 0.5).abs() < 1e-9, "stake {}", stakes.stake);
    assert!(stakes.stake >= RELIGIOUS_VETO_STAKE_FLOOR);
    assert!(on.religious_veto_engaged(&game, 0).is_some());
    assert_eq!(
        AdvancedAi::religious_veto_extra_spreaders(on.religious_veto_engaged(&game, 0).as_ref()),
        0,
        "the floor names and targets; it does not spend"
    );
    assert_eq!(
        off.religious_veto_stakes(&game, 0),
        None,
        "the gene off reads nothing"
    );

    // And our own capital too: the victory is whole.
    game.cities
        .get_mut(&ours)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 800.0);
    let stakes = on.religious_veto_stakes(&game, 0).unwrap();
    assert_eq!(stakes.our_converted, 1);
    assert!((stakes.stake - 1.0).abs() < 1e-9, "stake {}", stakes.stake);
    assert_eq!(AdvancedAi::religious_veto_extra_spreaders(Some(&stakes)), 2);
    assert_eq!(
        AdvancedAi::religious_veto_extra_inquisitors(Some(&stakes)),
        1
    );

    // Only our capital, nobody else: below the floor, so nothing engages.
    game.cities
        .get_mut(&theirs)
        .unwrap()
        .pressure
        .remove("Runaway Faith");
    let stakes = on.religious_veto_stakes(&game, 0).unwrap();
    assert!((stakes.stake - 0.5).abs() < 1e-9);
    game.cities
        .get_mut(&ours)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 100.0);
    game.cities.get_mut(&ours).unwrap().atheist_pressure = 900.0;
    let stakes = on.religious_veto_stakes(&game, 0);
    assert!(
        stakes.is_none(),
        "a faith that holds nobody and none of ours is no stake: {stakes:?}"
    );
}

#[test]
fn a_non_founder_defends_by_the_stakes_only_with_the_gene() {
    let (mut game, ours, theirs) = veto_board(7_627);
    // The rival faith at 80% of our capital's strongest pressure, short of
    // a majority: the shipped early warning.
    let capital = game.cities.get_mut(&ours).unwrap();
    capital.pressure.insert("Runaway Faith".to_string(), 400.0);
    capital.atheist_pressure = 600.0;
    assert_ne!(
        game.city_religion(&game.cities[&ours]),
        Some("Runaway Faith"),
        "fixture: the capital has not flipped"
    );
    let off = AdvancedAi::new();
    let shipped = off.home_conversion_threat(&game, 0);
    assert_eq!(
        shipped.as_deref(),
        Some("Runaway Faith"),
        "fixture: the shipped warning fires"
    );

    // The shipped warning is never withheld, gene or no gene.
    let mut on = AdvancedAi::new();
    on.enable_religious_veto_defence();
    assert_eq!(
        off.religious_veto_threat(&game, 0, shipped.clone()),
        shipped,
        "the gene off passes the shipped answer through"
    );
    assert_eq!(
        on.religious_veto_threat(&game, 0, shipped.clone()),
        shipped,
        "the shipped defence is the cheap kind and is never withheld"
    );
    assert_eq!(
        on.religious_veto_threat(&game, 0, None),
        None,
        "a faith that holds nobody and the warning silent: nothing to name"
    );

    // The third civilization falls: the stake is at the floor, and the
    // stakes faith is named even while the shipped warning is silent —
    // but nothing is spent yet.
    game.cities
        .get_mut(&theirs)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 800.0);
    assert_eq!(
        on.religious_veto_threat(&game, 0, None).as_deref(),
        Some("Runaway Faith"),
        "an engaged stake names the faith even before the shipped warning"
    );
    let stakes = on.religious_veto_engaged(&game, 0).unwrap();
    assert_eq!(AdvancedAi::religious_veto_extra_spreaders(Some(&stakes)), 0);
    assert!(!AdvancedAi::religious_veto_spends(Some(&stakes)));

    // Our capital flips too: match point and past it, the corps grows.
    game.cities
        .get_mut(&ours)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 2_000.0);
    let stakes = on.religious_veto_engaged(&game, 0).unwrap();
    assert!((stakes.stake - 1.0).abs() < 1e-9);
    assert!(AdvancedAi::religious_veto_spends(Some(&stakes)));
    assert_eq!(AdvancedAi::religious_veto_extra_spreaders(Some(&stakes)), 2);
    game.cities
        .get_mut(&ours)
        .unwrap()
        .pressure
        .remove("Runaway Faith");
    game.cities
        .get_mut(&ours)
        .unwrap()
        .pressure
        .insert("Runaway Faith".to_string(), 400.0);
    let stakes = on.religious_veto_engaged(&game, 0).unwrap();

    // The spreader's target list: a city the threat faith holds outranks
    // one it merely presses on, and both outrank an untouched city.
    let held = game.cities[&theirs].clone();
    let mut held_ours = held.clone();
    held_ours.owner = 0;
    let pressed = game.cities[&ours].clone();
    let mut untouched = pressed.clone();
    untouched.pressure.clear();
    let bonus_held = AdvancedAi::religious_veto_target_bonus(0, &held_ours, Some(&stakes), true);
    let bonus_pressed = AdvancedAi::religious_veto_target_bonus(0, &pressed, Some(&stakes), false);
    let bonus_untouched =
        AdvancedAi::religious_veto_target_bonus(0, &untouched, Some(&stakes), false);
    assert!(bonus_held > bonus_pressed && bonus_pressed > bonus_untouched);
    assert_eq!(bonus_untouched, 0);
    assert_eq!(
        AdvancedAi::religious_veto_target_bonus(0, &held_ours, None, true),
        0,
        "no stakes, no bonus"
    );
}

#[test]
fn the_inquisitor_walks_to_the_heresy_only_with_the_gene() {
    let mut game = Game::new_full(2, 30, 18, 7_116, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let home = game.player_city_ids(0)[0];
    install_test_holy_site(&mut game, home);
    let slipping = found_test_city(&mut game, 0);
    game.players[0].religion = Some("Our Faith".to_string());
    game.players[0].holy_city = Some(home);
    game.players[0]
        .counters
        .insert("inquisition".to_string(), 1);
    game.players[1].religion = Some("Rival Faith".to_string());
    game.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert("Our Faith".to_string(), 1_000.0);
    let pressure = &mut game.cities.get_mut(&slipping).unwrap().pressure;
    pressure.insert("Our Faith".to_string(), 300.0);
    pressure.insert("Rival Faith".to_string(), 600.0);
    let home_pos = game.cities[&home].pos;
    let slipping_pos = game.cities[&slipping].pos;
    let inquisitor = game.spawn_test_unit("inquisitor", 0, home_pos);
    game.units.get_mut(&inquisitor).unwrap().religion = Some("Our Faith".to_string());
    let charges = game.units[&inquisitor].charges;
    assert!(charges > 0, "fixture: the Inquisitor has charges");

    // Off: the charge is spent where the unit stands, in the one city that
    // has no heresy.
    let mut spent = game.clone();
    let off = AdvancedAi::new();
    assert!(off.advanced_religious_step(&mut spent, 0, inquisitor, false));
    assert_eq!(spent.units[&inquisitor].charges, charges - 1);
    assert_eq!(spent.units[&inquisitor].pos, home_pos);

    // On: the unit keeps its charge and walks toward the slipping city.
    let mut on = AdvancedAi::new();
    on.enable_religious_veto_defence();
    let mut walked = game.clone();
    assert!(on.advanced_religious_step(&mut walked, 0, inquisitor, false));
    assert_eq!(walked.units[&inquisitor].charges, charges);
    let after = walked.units[&inquisitor].pos;
    assert!(
        walked.wdist(after, slipping_pos) < walked.wdist(home_pos, slipping_pos),
        "the Inquisitor closes on the heresy"
    );

    // Standing in the slipping city, the charge is spent there.
    let mut arrived = game.clone();
    arrived.relocate(inquisitor, slipping_pos);
    arrived.units.get_mut(&inquisitor).unwrap().moves_left = 4.0;
    assert!(on.advanced_religious_step(&mut arrived, 0, inquisitor, false));
    assert_eq!(arrived.units[&inquisitor].charges, charges - 1);
    assert!(
        arrived.cities[&slipping].pressure["Rival Faith"] < 600.0,
        "the heresy is quartered"
    );
}

// ═══ Trade deals: three leaks, one gene each (BasicAi::deals_*, no_free_passage) ═══

/// Two met capitals with a surplus luxury each, Gold and Favor to trade
/// with, and Early Empire on both sides: the engine's own trade fixture.
fn deal_board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 7_711, 120, 0, false);
    game.record_contact(0, 1);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.players[pid].gold = 500.0;
        game.players[pid].diplomatic_favor = 100.0;
        game.players[pid]
            .civics
            .insert(crate::name!("early_empire"));
        for city in game.player_city_ids(pid) {
            for position in game.cities[&city].owned_tiles.clone() {
                let tile = game.map.tiles.get_mut(&position).unwrap();
                tile.resource = None;
                tile.improvement = None;
                tile.pillaged = false;
            }
        }
    }
    for (pid, resource) in [(0, "silk"), (1, "wine")] {
        let positions: Vec<Pos> = game
            .player_city_ids(pid)
            .into_iter()
            .flat_map(|city| game.cities[&city].owned_tiles.clone())
            .filter(|position| game.city_at(*position).is_none())
            .take(2)
            .collect();
        assert_eq!(positions.len(), 2);
        for position in positions {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.resource = Some(crate::name::Name::new(resource));
            tile.improvement = Some(crate::name!("plantation"));
        }
    }
    game.current = 0;
    game
}

// ═══ One war at a time (advanced/one_war.rs) ═══

/// Three majors, cities founded, two armoured bodies each; player 0 at war
/// with both neighbours and a Conquest plan on player 1.
fn one_war_board() -> (Game, StrategicPlan) {
    let mut game = Game::new_full(3, 24, 16, 7_923, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..3 {
        let home = game.cities[&game.player_city_ids(pid)[0]].pos;
        for _ in 0..2 {
            game.spawn_test_unit("modern_armor", pid, home);
        }
    }
    for enemy in [1, 2] {
        game.record_contact(0, enemy);
        game.at_war.insert((0, enemy));
    }
    game.turn = 60;
    game.current = 0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(game.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    (game, plan)
}

fn one_war_peace_deal(game: &Game, from: usize, joint_war_target: Option<usize>) -> DiplomaticDeal {
    DiplomaticDeal {
        id: 1,
        from,
        to: 0,
        give_gold: 0.0,
        request_gold: 0.0,
        open_borders: false,
        friendship: false,
        peace: joint_war_target.is_none(),
        alliance: None,
        defensive_pact: false,
        joint_war_target,
        promise: None,
        demand: false,
        expires: game.turn + 10,
    }
}

#[test]
fn one_war_holds_a_declaration_while_another_war_burns() {
    let (mut game, _) = one_war_board();
    game.at_war.remove(&(0, 2));
    let mut ai = AdvancedAi::new();
    assert!(
        !ai.one_war_holds_declaration(&game, 0, 2),
        "the gene off holds nothing"
    );
    ai.enable_one_war_at_a_time();
    ai.one_war_observe(&game, 0);
    assert!(
        ai.one_war_holds_declaration(&game, 0, 2),
        "a war on 1 holds the declaration on 2"
    );
    assert!(
        !ai.one_war_holds_declaration(&game, 0, 1),
        "the war already being fought is never held"
    );
    game.at_war.remove(&(0, 1));
    ai.one_war_observe(&game, 0);
    assert!(ai.one_war.is_none(), "no war, no front");
    assert!(
        !ai.one_war_holds_declaration(&game, 0, 2),
        "at peace nothing is held"
    );
}

#[test]
fn one_war_releases_an_eliminated_front_for_the_next_capital() {
    let (mut game, old_plan) = one_war_board();
    game.at_war.remove(&(0, 2));
    let last_city = game.player_city_ids(1)[0];
    game.cities.remove(&last_city);
    assert!(game.players[1].alive && game.is_at_war(0, 1));
    assert!(game.player_city_ids(1).is_empty());

    let mut ai = AdvancedAi::new();
    ai.victory_target = Some(VictoryTarget::Domination);
    ai.enable_one_war_at_a_time();
    ai.plan = Some(old_plan);
    ai.one_war_observe(&game, 0);
    assert_eq!(ai.one_war_front(), None);
    assert!(ai.one_war_enemies(&game, 0).is_empty());
    assert!(!ai.one_war_holds_declaration(&game, 0, 2));
    assert_eq!(
        ai.assess(&game, 0).target_player,
        Some(2),
        "the remaining rival is the campaign front despite the stale war"
    );
}

#[test]
fn one_war_sues_once_the_tide_has_run_against_us_for_long_enough() {
    let (mut game, _) = one_war_board();
    game.at_war.remove(&(0, 2));
    let mut ai = AdvancedAi::new();
    ai.enable_one_war_at_a_time();
    ai.one_war_observe(&game, 0);
    assert_eq!(
        ai.one_war_peace(&game, 0, 1),
        None,
        "an even exchange is no reason"
    );

    let key = (0usize, 1usize);
    let mut record = crate::game::WarRecord {
        conflict: 1,
        declarer: 0,
        target: 1,
        casus_belli: None,
        joint_war_until: None,
        aggressor: 0,
        defender: 1,
        started: 20,
        ended: None,
        losses: BTreeMap::new(),
        participants: Vec::new(),
        peace_terms: Vec::new(),
        highlights: Vec::new(),
        theater: Vec::new(),
    };
    record.losses.insert(
        0,
        crate::game::WarLosses {
            units: 1,
            ..Default::default()
        },
    );
    game.wars.insert(key, record);
    game.turn += 1;
    ai.one_war_observe(&game, 0);
    let front = ai.one_war.as_ref().unwrap();
    assert_eq!(front.window_net(), -1);
    assert_eq!(front.tide_against_since, Some(game.turn));
    assert_eq!(
        ai.one_war_peace(&game, 0, 1),
        None,
        "one bad turn is not the tide turning"
    );

    // Patience runs out with nothing in reach: our soldiers are at home,
    // far from any city of theirs.
    game.turn += game.standard_duration(super::one_war::ONE_WAR_TIDE_PATIENCE);
    ai.one_war_observe(&game, 0);
    assert!(!ai.one_war_prizes_in_reach(&game, 0));
    assert_eq!(
        ai.one_war_peace(&game, 0, 1),
        Some(super::one_war::OneWarPeace::TideTurned)
    );

    // Two of theirs fall: the window turns, and the clock stops.
    game.wars.get_mut(&key).unwrap().losses.insert(
        1,
        crate::game::WarLosses {
            units: 2,
            ..Default::default()
        },
    );
    game.turn += 1;
    ai.one_war_observe(&game, 0);
    let front = ai.one_war.as_ref().unwrap();
    assert!(front.window_net() > 0);
    assert_eq!(front.tide_against_since, None);
    assert_eq!(ai.one_war_peace(&game, 0, 1), None);
}

// ═══ No gifts: the engine allows one (Civilization VI's rule) and the AI never makes one ═══

// ═══ The Diplomacy lane the planner never picks (`diplomatic_lane_forecast`) ═══

// ═══ Surprise-war mobilization: violent opening, structural off-ramp ═══

fn install_surprise_war(game: &mut Game, attacker: usize, defender: usize, started: u32) {
    game.turn = started;
    game.current = defender;
    game.at_war.insert((attacker, defender));
    game.at_war.insert((defender, attacker));
    game.wars.insert(
        (attacker.min(defender), attacker.max(defender)),
        crate::game::WarRecord {
            conflict: 1,
            declarer: attacker,
            target: defender,
            casus_belli: Some("surprise_war".to_string()),
            joint_war_until: None,
            aggressor: attacker,
            defender,
            started,
            ended: None,
            losses: BTreeMap::new(),
            participants: Vec::new(),
            peace_terms: Vec::new(),
            highlights: Vec::new(),
            theater: Vec::new(),
        },
    );
}

fn surprise_mobilization_board(own_cities: usize) -> Game {
    let mut game = Game::new_full(2, 40, 24, 94_311, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each player begins with a Settler");
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("found the fixture capital");
    }
    for _ in 1..own_cities {
        found_test_city(&mut game, 0);
    }
    // Keep the declarer's Warrior as a real frontier reference; clear our
    // starting force so the response has an unambiguous land-force gap.
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    install_surprise_war(&mut game, 1, 0, 40);
    game
}

#[test]
fn surprise_mobilization_buys_exactly_one_immediate_land_defender() {
    let mut game = surprise_mobilization_board(1);
    game.players[0].gold = 1_000.0;
    let before_gold = game.players[0].gold;
    let mut off = game.clone();
    assert!(!AdvancedAi::new().surprise_defense_purchase(&mut off, 0));
    assert_eq!(off.players[0].gold, before_gold);

    let mut ai = AdvancedAi::new();
    ai.enable_surprise_war_mobilization();
    assert!(ai.surprise_defense_purchase(&mut game, 0));
    let land_defenders = game
        .player_unit_ids(0)
        .into_iter()
        .filter(|unit| {
            let spec = &game.rules.units[game.units[unit].kind];
            spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
        })
        .count();
    assert_eq!(
        land_defenders, 1,
        "the bounded purchase pass adds one body, not a spending loop"
    );
    assert!(game.players[0].gold < before_gold);
    let defender = game
        .player_unit_ids(0)
        .into_iter()
        .next()
        .expect("the purchased defender exists");
    let spec = &game.rules.units[game.units[&defender].kind];
    assert_eq!(spec.class, "military");
    assert!(!matches!(spec.domain.as_deref(), Some("sea" | "air")));
}

#[test]
fn surprise_mobilization_slots_the_available_land_production_card() {
    let build = |enabled: bool| {
        let mut game = surprise_mobilization_board(1);
        game.players[0].government = Some("chiefdom".to_string());
        game.players[0].civics.insert(crate::name!("craftsmanship"));
        game.players[0]
            .policies
            .extend([crate::name!("discipline"), crate::name!("urban_planning")]);
        let mut ai = AdvancedAi::new();
        if enabled {
            ai.enable_surprise_war_mobilization();
        }
        ai.strategic_policies(&mut game, 0, GrandStrategy::Science);
        game.players[0].policies.clone()
    };

    assert!(!build(false).contains(&crate::name!("agoge")));
    let mobilized = build(true);
    assert!(mobilized.contains(&crate::name!("agoge")));
    assert!(
        !mobilized.contains(&crate::name!("discipline")),
        "the production card takes the early military slot during the shock"
    );
}

// ═══ Massing on our frontier at peace (`frontier_massing_alarm`) ═══

// ═══ The conversion staircase (`conversion_majority_alarm`) ═══

// ═══ The Culture lane's other curve (`culture_lane_forecast`) ═══

fn g_foreign(game: &Game, pid: usize) -> i64 {
    game.foreign_tourists(pid)
}

// ═══ The Science threat nobody sees coming (`science_chain_alarm`) ═══

// ═══ A rival's Congress machine (`rival_suzerainty_alarm`) ═══

/// The asymmetry itself: the same empire, the same city-states, read once as
/// ourselves and once as a rival.
#[test]
fn the_same_position_reads_differently_as_ours_and_as_theirs() {
    // Six majors so the board has room, and city-states to be suzerain of.
    let mut game = Game::new(3, 46, 30, 9_301, 250, 6);
    let minors: Vec<usize> = game
        .players
        .iter()
        .filter(|player| player.alive && player.is_minor && !player.is_barbarian)
        .map(|player| player.id)
        .collect();
    assert!(
        minors.len() >= 5,
        "fixture needs city-states: {}",
        minors.len()
    );
    // Player 1 is suzerain of five of them. `suzerain_of` wants three envoys
    // and strictly more than anybody else.
    for minor in minors.iter().take(5) {
        game.players[1].envoys.push((*minor, 4));
    }
    assert_eq!(
        minors
            .iter()
            .filter(|minor| game.suzerain_of(**minor) == Some(1))
            .count(),
        5,
        "fixture: player 1 holds five suzerainties"
    );
    assert_eq!(game.players[1].dvp, 0, "fixture: no points banked");

    let shipped = AdvancedAi::new();
    let mut ai = AdvancedAi::new();
    ai.enable_rival_suzerainty_alarm();

    // Read as OUR OWN lane, five city-states are worth thirty points.
    assert_eq!(
        shipped.lane_progress_table(&game, 1)[3],
        30,
        "the own-lane reading already counts them"
    );
    // Read as a RIVAL's threat, they are worth nothing at all.
    assert_eq!(
        shipped.rival_pressure(&game, 1).1,
        0,
        "and the shipped threat reading counts none of them"
    );
    assert_eq!(
        ai.rival_pressure(&game, 1).1,
        30,
        "the gene makes the two readings agree"
    );
}

// ═══ The score race read as a margin (`early_score_alarm`) ═══

/// The record of a flag that was registered, probed, and taken back out again,
/// so nobody re-derives it. See `early_score_alarm`.
#[test]
fn early_score_alarm_is_deliberately_still_unregistered() {
    assert!(
        !GENES.iter().any(|gene| gene.field == "early_score_alarm"),
        "early_score_alarm stays out of the table: two disjoint twelve-game \
         blocks read -12.6 pp (z -1.54) and -7.4 pp (z -0.76) on wins"
    );
    assert!(
        !AdvancedAi::new().early_score_alarm,
        "and it stays off, so the shipped clock is what runs"
    );
}

/// The blind spot: an empire half again the size of the field, at the middle
/// of the game, presents no score threat at all on the shipped clock.
#[test]
fn a_runaway_leader_reads_no_score_threat_until_the_last_quarter() {
    let mut game = Game::new(3, 40, 26, 9_501, 250, 0);
    game.turn = 120; // well short of the last quarter, which starts at 187
    for pid in 0..3 {
        game.found_city_for(pid, (10 + 8 * pid as i32, 12), None);
    }
    // Player 1 is fifty percent ahead of the field on the score tally.
    game.players[1].civics.extend(
        game.rules
            .civics
            .keys()
            .take(30)
            .map(|civic| Name::new(civic.as_str())),
    );
    let leader = game.score(1);
    let field = (0..3)
        .filter(|pid| *pid != 1)
        .map(|pid| game.score(pid))
        .max()
        .unwrap_or(0);
    assert!(
        leader as f64 >= 1.5 * field.max(1) as f64,
        "fixture: {leader} against {field}"
    );

    let shipped = AdvancedAi::new();
    let mut ai = AdvancedAi::new();
    ai.early_score_alarm = true; // unregistered: set the field directly

    assert_eq!(
        shipped.rival_pressure(&game, 1).1,
        0,
        "the shipped clock has not struck, so a runaway reads nothing"
    );
    let (lane, progress) = ai.rival_pressure(&game, 1);
    assert_eq!(lane, GrandStrategy::Expansion, "the gene names the race");
    assert!(
        progress >= 78,
        "and reads a fifty-percent lead at the top of the scale ({progress})"
    );
}

// ═══ The conqueror nobody scores (`domination_city_count`) ═══

// ═══ A war we did not declare (`unchosen_war_keeps_the_lane`) ═══

/// `WarRecord::declarer` is the whole of the ownership test, and it reads the
/// engine's own record rather than a second opinion about who started it.
#[test]
fn a_war_is_ours_when_the_engine_says_we_declared_it() {
    let ai = AdvancedAi::new();
    let mut peace = Game::new(3, 30, 20, 7_701, 250, 3);
    assert!(
        !ai.every_major_war_was_declared_on_us(&peace, 0),
        "no war at all is not a war declared on us"
    );

    let mut theirs = peace.clone();
    install_surprise_war(&mut theirs, 1, 0, 40);
    assert!(ai.every_major_war_was_declared_on_us(&theirs, 0));
    assert!(
        !ai.every_major_war_was_declared_on_us(&theirs, 1),
        "player 1 chose its own war"
    );

    // A second front we opened ourselves makes the picture ours again.
    let mut mixed = theirs.clone();
    install_surprise_war(&mut mixed, 0, 2, 44);
    assert!(!ai.every_major_war_was_declared_on_us(&mixed, 0));

    // An unrecorded front fails closed: no evidence, no stand-down.
    install_surprise_war(&mut peace, 1, 0, 40);
    peace.wars.clear();
    assert!(!ai.every_major_war_was_declared_on_us(&peace, 0));
}

/// The gene reaches the plan. On a board where a city-owning rival opened the
/// war, our own lane is live and nothing of ours is threatened, the ordinary
/// planner pins Conquest and the gene hands the plan to the lane.
#[test]
fn an_unchosen_war_stops_pinning_the_grand_strategy() {
    let mut game = Game::new(4, 46, 30, 7_703, 250, 6);
    for pid in [0, 1] {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each side starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    game.turn = 90;
    game.current = 0;
    // A live Diplomacy lane: ten of the twenty points reads 50, above
    // `LIVE_LANE_FLOOR`.
    game.players[0].dvp = 10;
    install_surprise_war(&mut game, 1, 0, 60);
    game.current = 0;

    let mut ai = AdvancedAi::new();
    ai.enable_unchosen_war_keeps_the_lane();
    let shipped = AdvancedAi::new();

    assert!(ai.every_major_war_was_declared_on_us(&game, 0));
    let lane = ai.victory_focus(&game, 0).progress;
    assert!(lane >= 46, "fixture: the lane is live ({lane})");

    assert_eq!(
        shipped.assess(&game, 0).strategy,
        GrandStrategy::Conquest,
        "a war with a city-owning rival pins Conquest"
    );
    let kept = ai.assess(&game, 0);
    assert_ne!(
        kept.strategy,
        GrandStrategy::Conquest,
        "an unchosen war with a live lane must not pin Conquest"
    );
    assert_ne!(
        kept.strategy,
        GrandStrategy::Expansion,
        "and it must hand the plan to the LANE, not to settling"
    );

    // The same board with the declaration the other way round still pins.
    let mut ours = game.clone();
    ours.wars.clear();
    install_surprise_war(&mut ours, 0, 1, 60);
    ours.current = 0;
    assert_eq!(
        ai.assess(&ours, 0).strategy,
        GrandStrategy::Conquest,
        "we declared it, so the war keeps the plan"
    );
}

// ═══ The neighbour the elective war never names (`elective_war_in_reach`) ═══

/// The reach test is the campaign planner's own constant, asked of the same
/// distance, so the branch that declares and the planner that has to
/// prosecute cannot disagree about who counts as a neighbour.
#[test]
fn the_elective_war_reach_is_the_campaign_planners_own() {
    use crate::ai::advanced::city_campaign::CAMPAIGN_REACH;
    let ai = {
        let mut ai = AdvancedAi::new();
        ai.enable_elective_war_in_reach();
        ai
    };
    let mut game = Game::new(3, 80, 40, 9_901, 250, 0);
    game.found_city_for(0, (10, 20), None);
    // A neighbour just inside the reach, and a distant empire well outside it.
    game.found_city_for(1, (10 + CAMPAIGN_REACH, 20), None);
    game.found_city_for(2, (10 + CAMPAIGN_REACH * 3, 20), None);

    assert!(
        ai.rival_is_in_campaign_reach(&game, 0, 1),
        "a city exactly at the reach is in reach"
    );
    assert!(
        !ai.rival_is_in_campaign_reach(&game, 0, 2),
        "one three times as far is not"
    );
    // An empire with no cities at all is nobody's neighbour.
    assert!(!ai.rival_is_in_campaign_reach(&game, 0, 2));
}

/// The defect: a feeble empire on the far side of the map sets the bar the
/// elective war measures itself against, and the gene takes it out of the
/// comparison.
#[test]
fn the_weakest_empire_on_the_board_is_not_a_neighbour() {
    use crate::ai::advanced::city_campaign::CAMPAIGN_REACH;
    let mut game = Game::new(3, 80, 40, 9_902, 250, 0);
    game.found_city_for(0, (10, 20), None);
    game.found_city_for(1, (10 + CAMPAIGN_REACH - 1, 20), None);
    game.found_city_for(2, (10 + CAMPAIGN_REACH * 3, 20), None);

    let mut ai = AdvancedAi::new();
    ai.enable_elective_war_in_reach();

    // The branch takes `weakest_rival` as the minimum power over the rivals
    // that survive this filter. Shipped, both rivals survive it; with the
    // gene, only the neighbour does — so the distant empire can no longer be
    // the empire an elective war prices itself against.
    let surviving = |ai: &AdvancedAi| {
        (1..3)
            .filter(|rival| {
                !ai.elective_war_in_reach || ai.rival_is_in_campaign_reach(&game, 0, *rival)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        surviving(&AdvancedAi::new()),
        vec![1, 2],
        "shipped, the whole board sets the bar"
    );
    assert_eq!(
        surviving(&ai),
        vec![1],
        "with the gene, only the neighbour does"
    );

    // And an empire alone on the map has nobody in reach, so the branch it
    // gates cannot fire at all.
    let mut lonely = Game::new(3, 80, 40, 9_903, 250, 0);
    lonely.found_city_for(0, (10, 20), None);
    lonely.found_city_for(1, (10 + CAMPAIGN_REACH * 3, 20), None);
    assert!(!ai.rival_is_in_campaign_reach(&lonely, 0, 1));
}

// ═══ The settler window shuts on a clock (`expansion_pays_back`) ═══

// ═══ A war we choose (`elective_war_yields_to_a_lane`) ═══

/// ⚠ THIS IS THE CONDITIONAL VERSION, NOT `no_elective_war` UNDER ANOTHER
/// NAME. An empire with no lane worth protecting still goes — which is
/// exactly the empire for which taking a neighbour's city IS the plan.
#[test]
fn an_empire_with_no_live_lane_still_takes_its_elective_war() {
    let mut game = Game::new(3, 46, 30, 6_501, 250, 3);
    game.turn = 90;
    game.current = 0;

    let mut ai = AdvancedAi::new();
    ai.enable_elective_war_yields_to_a_lane();

    // Nothing banked in any lane: `victory_focus` reads below the floor and
    // the gate does not fire.
    let lane = ai.victory_focus(&game, 0).progress;
    assert!(lane < 46, "fixture: no live lane ({lane})");
    assert!(
        !ai.elective_war_yields(&game, 0),
        "an empire with no lane to protect does not yield its war"
    );

    // Ten of the twenty Diplomatic Victory Points reads 50, above the floor.
    let mut racing = game.clone();
    racing.players[0].dvp = 10;
    assert!(racing.players[0].dvp * 5 >= 46);
    assert!(
        ai.elective_war_yields(&racing, 0),
        "an empire already racing does"
    );
}

/// The gate is the same `LIVE_LANE_FLOOR` test the unchosen-war gene uses:
/// the difference between the two genes is which branch asks, not what is
/// asked. And the gene off asks nothing at all.
#[test]
fn both_war_genes_ask_the_same_question_of_the_lane() {
    let mut game = Game::new(3, 46, 30, 6_502, 250, 3);
    game.turn = 90;
    game.players[0].dvp = 10;

    let shipped = AdvancedAi::new();
    assert!(
        !shipped.elective_war_yields(&game, 0),
        "with the gene off the branch is untouched"
    );

    let mut elective = AdvancedAi::new();
    elective.enable_elective_war_yields_to_a_lane();
    let mut unchosen = AdvancedAi::new();
    unchosen.enable_unchosen_war_keeps_the_lane();

    // The lane reading is the same object for both, so the two gates agree
    // about the lane and differ only in what else they require — the
    // unchosen-war gate also wants the war to have been declared on us.
    assert!(elective.elective_war_yields(&game, 0));
    assert!(
        !unchosen.unchosen_war_holds_the_lane(&game, 0),
        "no war has been declared on us, so that gate stays shut"
    );
    let mut theirs = game.clone();
    install_surprise_war(&mut theirs, 1, 0, 60);
    assert!(unchosen.unchosen_war_holds_the_lane(&theirs, 0));
    assert!(
        elective.elective_war_yields(&theirs, 0),
        "and the elective gate reads the lane the same way either way"
    );
}

// ═══ A site that cannot be held (`defensible_sites`) ═══

// ---------------------------------------------------------------------------
// Civilians out of a barbarian's reach. See `advanced/civilian_safety.rs`.
// ---------------------------------------------------------------------------

/// A flat grassland board with one capital, every other seat's units gone,
/// and the cleared opponent recast as the Barbarian seat, as the capture
/// fixtures above do. Every tile is explored; visibility is the capital's
/// and its units' own.
fn barbarian_field(seed: u64) -> (Game, u32, Pos) {
    let (mut game, city, home) = empire_with_a_capital(seed);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        if game.units[&uid].owner != 0 {
            game.remove_unit(uid);
        }
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = false;
        tile.river_edges = [false; 6];
    }
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    let barb = 1;
    game.players[barb].is_barbarian = true;
    game.barb_pid = Some(barb);
    (game, city, home)
}

fn open_land(game: &Game, pos: Pos) -> bool {
    game.city_at(pos).is_none()
        && game.unit_ids_at(pos).is_empty()
        && game
            .map
            .get(pos)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
}

/// The second Settler's home is the capital that existed when it appeared,
/// not whichever city happens to be nearest after another Settler founds.
/// The live bridge keeps its deliberate targets inside the six-tile opening
/// corridor and carries that anchor through its rebuilt unit ids.
#[test]
fn a_live_early_settler_keeps_a_capital_home_corridor() {
    let (mut game, _city, home) = barbarian_field(71_308);
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) == 8 && open_land(&game, *pos))
        .expect("open ground eight tiles from the capital");
    let settler = game.spawn_test_unit("settler", 0, home);
    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    live.remember_early_settler_home(&game, 0, settler);

    assert_eq!(live.early_settler_home(settler), Some(home));
    assert!(!live.early_settler_site_allowed(&game, 0, settler, far));
    let near = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) == EARLY_SETTLER_HOME_RADIUS && open_land(&game, *pos))
        .expect("open ground on the edge of the opening corridor");
    assert!(live.early_settler_site_allowed(&game, 0, settler, near));
    let selected = live
        .best_settler_target(&game, 0, settler, 20, None)
        .expect("the capital has an in-corridor site");
    assert!(
        game.wdist(home, selected.0) <= EARLY_SETTLER_HOME_RADIUS,
        "the picker never chooses a remote opening site: {:?}",
        selected.0
    );

    let remapped = settler + 1_000;
    live.remap_unit_memory(&BTreeMap::from([(settler, remapped)]));
    assert_eq!(live.early_settler_home(remapped), Some(home));
}

/// Reconstruct the current-game failure after the escort is gone: an early
/// Settler outside its capital corridor must return home, even when its old
/// target points farther away. The capture-aware route remains in charge of
/// the return step, so a visible raider cannot turn the correction into a
/// second exposed march.
#[test]
fn a_live_early_settler_returns_home_after_it_is_pushed_too_far() {
    let (mut game, _city, home) = barbarian_field(71_309);
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) == 8 && open_land(&game, *pos))
        .expect("open ground eight tiles from the capital");
    let settler = game.spawn_test_unit("settler", 0, home);
    let remote_target = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.wdist(*pos, home) >= 10 && open_land(&game, *pos))
        .expect("a remote stale target");

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    live.remember_early_settler_home(&game, 0, settler);
    game.relocate(settler, far);
    live.settler_targets.insert(settler, remote_target);

    let before = game.units[&settler].pos;
    assert!(live.advanced_settler_step(&mut game, 0, settler));
    let after = game.units[&settler].pos;
    assert!(
        game.wdist(after, home) < game.wdist(before, home),
        "the early Settler moves home: {before:?} -> {after:?}"
    );
    assert!(
        !live.settler_targets.contains_key(&settler),
        "the remote target is cleared while the Settler returns"
    );
}

/// A healthy Slinger is still no protection when a visible Barbarian
/// Warrior can overwhelm it.  The live planner used to bind that co-located
/// body in `flee_under_lessons` without the survival check, hold the Settler
/// in place, and let the hostile phase kill the escort before capturing the
/// civilian.  The escape must reject the outmatched binding and leave the
/// Settler on ground no visible hostile can take next turn.
#[test]
fn an_outmatched_stacked_guard_does_not_cancel_the_settlers_barbarian_escape() {
    let (mut game, _city, home) = barbarian_field(71_307);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let raider_at = game
        .nbrs(start)
        .into_iter()
        .find(|pos| open_land(&game, *pos))
        .expect("an open adjacent raider post");
    let settler = game.spawn_test_unit("settler", 0, start);
    let guard = game.spawn_test_unit("slinger", 0, start);
    let raider = game.spawn_test_unit("warrior", 1, raider_at);
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    ai.settler_guards.insert(settler, guard);
    let visible = ai.battlefront_visibility(&game, 0);
    assert!(
        ai.guard_outmatched_at(&game, 0, &game.units[&guard], start, &visible),
        "the Warrior overwhelms a Slinger on the civilian's tile"
    );
    assert!(game.unit_visible_to(raider, 0));
    let reach = ai.barbarian_reach(&game, 0, start, 10);
    assert!(
        reach.covers(&game, start),
        "the Settler is in capture reach"
    );
    assert!(!ai.civilian_safe_at(&game, 0, settler, start, &reach));
    assert_eq!(
        ai.civilian_flee_step(&mut game, 0, settler),
        Some(true),
        "an outmatched co-located guard must not cancel the emergency escape"
    );
    let after = game.units[&settler].pos;
    assert_ne!(after, start, "the Settler leaves the doomed stack");
    assert!(
        !reach.covers(&game, after),
        "the escape leaves the Warrior's capture reach: {after:?}"
    );
}

/// `builders-work-through-raiders`: the live capture lessons hold a Builder
/// whose only job sits inside a raider's reach; with the gene the Builder
/// walks to its job, while the Settler-facing reach safety is untouched and
/// the native `civilian-out-of-reach` opt-in still holds the Builder.
#[test]
fn builders_work_through_raiders_frees_the_builder_and_keeps_the_settler_lessons() {
    let setup = || {
        let (mut game, city, home) = barbarian_field(71_025);
        let target = game
            .nbrs(home)
            .into_iter()
            .find(|pos| game.cities[&city].owned_tiles.contains(pos) && open_land(&game, *pos))
            .expect("the capital owns an open neighbouring tile");
        game.map.tiles.get_mut(&target).unwrap().improvement = None;
        game.players[0].techs.extend([
            crate::name!("mining"),
            crate::name!("bronze_working"),
            crate::name!("irrigation"),
        ]);
        let raider_at = game
            .wdisk(target, 1)
            .into_iter()
            .find(|pos| {
                game.wdist(*pos, target) == 1
                    && game.wdist(*pos, home) > 1
                    && open_land(&game, *pos)
            })
            .expect("an open raider tile one step from the job");
        game.spawn_test_unit("warrior", 1, raider_at);
        (game, home, target)
    };

    let (mut held_game, home, target) = setup();
    let builder = held_game.spawn_test_unit("builder", 0, home);
    let mut held = AdvancedAi::new();
    held.enable_live_settler_capture_lessons();
    assert!(held.builder_reach_safety_on());
    let reach = held.barbarian_reach(&held_game, 0, home, 10);
    assert!(
        reach.covers(&held_game, target),
        "the only job is inside the reach"
    );
    let _ = held.advanced_builder_step(&mut held_game, 0, builder, GrandStrategy::Expansion);
    assert_eq!(
        held_game.units[&builder].pos, home,
        "under the lessons the builder stays in the city"
    );

    let (mut free_game, home, _target) = setup();
    let builder = free_game.spawn_test_unit("builder", 0, home);
    let mut free = AdvancedAi::new();
    free.enable_live_settler_capture_lessons();
    free.enable_builders_work_through_raiders();
    assert!(!free.builder_reach_safety_on());
    assert!(
        free.civilian_reach_safety_on(),
        "the settlers keep the capture lessons' reach holds"
    );
    assert!(free.advanced_builder_step(&mut free_game, 0, builder, GrandStrategy::Expansion));
    assert_ne!(
        free_game.units[&builder].pos, home,
        "with the gene the builder walks out to its job"
    );
}

/// `power_the_laboratory_2`: a building's powered half is credited only in a
/// city whose supply covers its demand with the building's own added; a dark
/// city or one the building would leave short pays nothing, and a building
/// with no powered half is always zero.
#[test]
fn power_the_laboratory_2_credits_the_powered_half_only_where_it_is_on() {
    let (mut game, _) = camp_bounty_board(93_602);
    let cid = game.player_city_ids(0)[0];
    let (lab_name, lab) = game
        .rules
        .buildings
        .iter()
        .filter(|(_, spec)| spec.effects.get("powered_science").copied().unwrap_or(0.0) > 0.0)
        .max_by(|a, b| {
            a.1.effects["powered_science"]
                .partial_cmp(&b.1.effects["powered_science"])
                .unwrap()
        })
        .map(|(name, spec)| (*name, spec.clone()))
        .expect("a building pays powered science");
    let plain = game
        .rules
        .buildings
        .values()
        .find(|spec| !spec.effects.keys().any(|key| key.starts_with("powered_")))
        .cloned()
        .expect("a building with no powered half");
    let city = game.cities[&cid].clone();
    assert_eq!(
        AdvancedAi::powered_yields_if_powered(&game, &city, &plain).total(),
        0.0
    );
    // Dark: the city holds no supply, so the Lab's own demand is unmet.
    game.players[0].city_power.insert(cid, 0.0);
    assert_eq!(
        AdvancedAi::powered_yields_if_powered(&game, &city, &lab).total(),
        0.0
    );
    // Powered with room for the Lab's demand: its half is credited.
    let demand = game.city_power_demand(&city);
    game.players[0]
        .city_power
        .insert(cid, demand + lab.power + 1.0);
    let credited = AdvancedAi::powered_yields_if_powered(&game, &city, &lab);
    assert_eq!(
        credited.science, lab.effects["powered_science"],
        "{lab_name}"
    );
    // Powered, but the Lab would tip the city short: nothing.
    if lab.power > 0.0 {
        game.players[0]
            .city_power
            .insert(cid, demand + lab.power * 0.5);
        assert_eq!(
            AdvancedAi::powered_yields_if_powered(&game, &city, &lab).total(),
            0.0
        );
    }
}

// ---------------------------------------------------------------------------
// Camp tile buyout. See `advanced/camp_buyout.rs`.
// ---------------------------------------------------------------------------

use super::camp_buyout::{CAMP_RING_SHARE, CAMP_STANDING_COST};

/// A capital with a Barbarian Outpost standing on bare ground inside its own
/// second ring, and the Gold to buy the hex. The plot is deliberately
/// worthless as ground — the only reason to want it is what stands on it.
fn capital_beside_an_outpost() -> (Game, u32, Pos, f64) {
    let (mut game, city, center) = planning_capital();
    let target = game
        .wdisk(center, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, center) == 2
                && game.map.tiles[pos].owner_city.is_none()
                && game
                    .nbrs(*pos)
                    .into_iter()
                    .any(|n| game.map.tiles[&n].owner_city == Some(city))
        })
        .expect("a ring-two plot touching the capital's own ground");
    {
        let tile = game.map.tiles.get_mut(&target).unwrap();
        tile.terrain = Name::new("snow");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = Some(crate::name!("barbarian_camp"));
    }
    game.barb_camps.insert(target, game.turn + 1_000);
    game.players[0].explored.insert(target);
    game.players[0].gold = 1_500.0;
    let cost = game
        .plot_purchase_cost(0, city, target)
        .expect("the engine quotes the outpost's hex like any other neutral plot");
    (game, city, target, cost)
}

/// The empire's starting escort, removed: the fixtures below decide for
/// themselves which soldiers exist.
fn disband_the_field_army(game: &mut Game, pid: usize) {
    for unit in game.player_unit_ids(pid) {
        if game.rules.units[game.units[&unit].kind].class == "military" {
            game.remove_unit(unit);
        }
    }
}

/// What the gene prices is the outpost, not the hex: the same ground with
/// the camp dispersed is worth nothing of its own to this pass.
#[test]
fn the_outposts_hex_is_priced_by_the_outpost() {
    let (mut game, city, target, _) = capital_beside_an_outpost();
    assert!(
        game.player_can_see(0, target),
        "the fixture's outpost is a real sighting, not a memory"
    );
    let ai = AdvancedAi::new();
    let clearance = ai
        .camp_buyout_clearance(&game, 0, city, target)
        .expect("a ring-two outpost on reachable ground is priced");
    assert_eq!(
        clearance,
        CAMP_STANDING_COST * CAMP_RING_SHARE[1],
        "a quiet ring-two outpost is worth its standing cost and no party"
    );

    // Disperse it and the same hex is bare snow again.
    game.barb_camps.remove(&target);
    game.map.tiles.get_mut(&target).unwrap().improvement = None;
    assert_eq!(
        ai.camp_buyout_clearance(&game, 0, city, target),
        None,
        "with the outpost gone the gene has no reason of its own to buy"
    );
}

// ── contested-land-first ──────────────────────────────────────────────────

/// Our capital at (10, 10) and a neighbour's at (22, 10), twelve tiles
/// east; the neighbour is met when `met` says so. Two Warriors of ours,
/// one of theirs, and nothing else on the board.
fn a_neighbour_twelve_tiles_east(met: bool) -> Game {
    let mut game = Game::new_full(3, 40, 20, 7_802, 250, 0, false);
    game.current = 0;
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.found_city_for(0, (10, 10), None);
    game.found_city_for(1, (22, 10), None);
    if met {
        game.record_contact(0, 1);
    }
    game.spawn_unit("warrior", 0, (10, 11));
    game.spawn_unit("warrior", 0, (11, 10));
    game.spawn_unit("warrior", 1, (22, 11));
    assert_eq!(game.wdist((10, 10), (22, 10)), 12, "fixture: the gap");
    game
}

/// The frontier holds: a city within eight of a met neighbour's prices its
/// first Walls higher and, with nothing hostile in sight, still wants a
/// garrison — the capital twelve tiles out does neither.
#[test]
fn a_frontier_city_is_walled_and_garrisoned_under_contested_land_first() {
    use super::contested_land::CONTESTED_LAND_FRONTIER_WALLS;
    let mut game = a_neighbour_twelve_tiles_east(true);
    game.found_city_for(0, (16, 10), None);
    let shipped = AdvancedAi::new();
    let mut ai = AdvancedAi::new();
    ai.enable_contested_land_first();

    assert_eq!(
        shipped.contested_land_walls_value(&game, 0, (16, 10), "walls"),
        0.0
    );
    assert_eq!(
        ai.contested_land_walls_value(&game, 0, (16, 10), "walls"),
        CONTESTED_LAND_FRONTIER_WALLS
    );
    assert_eq!(
        ai.contested_land_walls_value(&game, 0, (16, 10), "medieval_walls"),
        0.0,
        "the first Walls only"
    );
    assert_eq!(
        ai.contested_land_walls_value(&game, 0, (10, 10), "walls"),
        0.0,
        "the capital, twelve tiles out, is no frontier"
    );

    assert!(
        shipped.base.garrison_assignments(&game, 0, &[]).is_empty(),
        "the shipped garrison answers live pressure only"
    );
    let assigned = ai.base.garrison_assignments(&game, 0, &[]);
    assert_eq!(
        assigned.iter().map(|(_, city)| *city).collect::<Vec<_>>(),
        vec![(16, 10)],
        "one Warrior walks to the frontier city; the other stays free"
    );
    assert!(
        ai.base
            .garrison_assignments(&game, 0, &[])
            .iter()
            .all(|(_, city)| *city != (10, 10)),
        "the capital wants none"
    );
}

// ---- gold_and_cards: which currency pays for an item ---------------------

/// ★★★★ SETTLERS WITH NOWHERE TO GO. The city target is a land census; the
/// map is not obliged to seat it. Live King seat `civvis-20260826T112920Z`
/// wanted sixteen cities, founded twelve and burned 168 idle settler-turns.
/// See `AdvancedAi::city_target_meets_the_map`.
#[test]
fn the_city_target_is_capped_by_the_sites_the_map_can_seat() {
    let (game, _capital, home) = empire_with_a_capital(71_507);
    let ai = AdvancedAi::new();

    let room = ai.map_settlement_room(&game, 0, &[home], 16);
    assert!(
        room <= 16,
        "the walk stops once it has counted what was asked for"
    );

    // Every counted site stands at least the exclusion distance from the
    // others, so two plots three tiles apart are one seat, not two.
    let plenty = ai.map_settlement_room(&game, 0, &[home], 4);
    assert!(
        plenty <= 4,
        "the cap is honoured for a smaller ask as well: {plenty}"
    );
    assert!(
        room >= plenty,
        "asking for more never seats fewer: {room} against {plenty}"
    );

    // No origins is no room, and no want is no work.
    assert_eq!(ai.map_settlement_room(&game, 0, &[], 16), 0);
    assert_eq!(ai.map_settlement_room(&game, 0, &[home], 0), 0);
}

/// The host's projection for a (origin, destination) pair — exported while a
/// route slot is open — is what the trader chooser prices for that pair; the
/// model's own route yields stand everywhere else, and the premiums on top
/// are the board's own either way.
#[test]
fn a_host_priced_route_option_is_what_the_trader_chooser_prices() {
    let mut game = Game::new_full(2, 18, 10, 79_002, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let origin = game.player_city_ids(0)[0];
    let destination = game.player_city_ids(1)[0];
    let ai = AdvancedAi::new();
    let strategy = GrandStrategy::Conquest;
    let model = ai.trade_route_destination_value_from(
        &game,
        0,
        Some(origin),
        &game.cities[&destination],
        strategy,
    );
    assert_eq!(
        model,
        ai.trade_route_destination_value(&game, 0, &game.cities[&destination], strategy),
        "without a host projection the origin changes nothing"
    );
    let host = crate::rules::Yields {
        gold: 12.0,
        science: 6.0,
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut game.observed_route_options).insert((origin, destination), host);
    let priced = ai.trade_route_destination_value_from(
        &game,
        0,
        Some(origin),
        &game.cities[&destination],
        strategy,
    );
    let expected = model - ai.yield_value(game.trade_route_yields(0, destination), strategy)
        + ai.yield_value(host, strategy);
    assert!(
        (priced - expected).abs() < 1e-9,
        "the host's yields replace the model's for the pair: {priced} vs {expected}"
    );
    assert_eq!(
        ai.trade_route_destination_value_from(
            &game,
            0,
            Some(origin + 1_000),
            &game.cities[&destination],
            strategy,
        ),
        model,
        "another origin is not priced by this pair's projection"
    );
}

mod forcing_reply_lazy_key_tests {
    use super::*;

    /// Reimplements the old, eager form of the forcing-reply tie-break:
    /// format every candidate's Debug label up front, then sort on
    /// score descending and label ascending.
    fn eager_order(candidates: &[(f64, Action, Option<Action>)]) -> Vec<String> {
        let mut eager: Vec<(f64, String)> = candidates
            .iter()
            .map(|(score, reply, followup)| {
                (*score, AdvancedAi::forcing_reply_label(reply, followup))
            })
            .collect();
        eager.sort_by(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
        });
        eager.into_iter().map(|(_, label)| label).collect()
    }

    /// The new, lazy form actually used by forcing_reply_line: sort directly
    /// on raw candidates, formatting a label only for a score tie.
    fn lazy_order(candidates: &[(f64, Action, Option<Action>)]) -> Vec<String> {
        let mut lazy = candidates.to_vec();
        lazy.sort_by(|left, right| {
            right.0.total_cmp(&left.0).then_with(|| {
                AdvancedAi::forcing_reply_label(&left.1, &left.2)
                    .cmp(&AdvancedAi::forcing_reply_label(&right.1, &right.2))
            })
        });
        lazy.into_iter()
            .map(|(_, reply, followup)| AdvancedAi::forcing_reply_label(&reply, &followup))
            .collect()
    }

    #[test]
    fn lazy_tie_break_matches_eager_key_ordering() {
        let candidates: Vec<(f64, Action, Option<Action>)> = vec![
            (
                8.0,
                Action::Ranged {
                    unit: 9,
                    target: (1, 1),
                },
                None,
            ),
            (
                5.0,
                Action::Attack {
                    unit: 5,
                    target: (2, 3),
                },
                None,
            ),
            (
                5.0,
                Action::Attack {
                    unit: 1,
                    target: (0, 0),
                },
                None,
            ),
            (
                5.0,
                Action::Move {
                    unit: 2,
                    to: (4, 4),
                },
                Some(Action::Attack {
                    unit: 2,
                    target: (5, 5),
                }),
            ),
            (
                1.0,
                Action::Attack {
                    unit: 3,
                    target: (9, 9),
                },
                None,
            ),
        ];

        let lazy = lazy_order(&candidates);
        let eager = eager_order(&candidates);
        assert_eq!(
            lazy, eager,
            "lazily-formatted tie-break keys must sort identically to eagerly-formatted ones"
        );
        assert_eq!(
            lazy,
            vec![
                "Ranged { unit: 9, target: (1, 1) }".to_string(),
                "Attack { unit: 1, target: (0, 0) }".to_string(),
                "Attack { unit: 5, target: (2, 3) }".to_string(),
                "Move { unit: 2, to: (4, 4) } -> Attack { unit: 2, target: (5, 5) }".to_string(),
                "Attack { unit: 3, target: (9, 9) }".to_string(),
            ]
        );
    }
}

// ═══ What twenty-four live captures taught (2026-08-28) ═══
//
// Two host-only treatments, `live-barbarian-scouts-capture` and
// `live-settler-capture-lessons`; see `advanced/civilian_safety.rs`. Each
// fixture below is one of the day's mechanisms, on `barbarian_field`'s flat
// board.

/// Run civvis-20260828T122324Z: a barbarian scout two tiles from an unguarded
/// settler took it, and three more after it. Native boards' recon cannot
/// capture and stays out of the reach; the live seat's counts.
#[test]
fn a_barbarian_scout_is_a_capture_threat_on_the_live_seat() {
    let (mut game, _city, home) = barbarian_field(71_301);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let scout_at = game
        .wdisk(start, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 2 && game.wdist(*pos, home) == 2 && open_land(&game, *pos)
        })
        .expect("a post two tiles from the settler, in the capital's sight");
    let _settler = game.spawn_test_unit("settler", 0, start);
    let scout = game.spawn_test_unit("scout", 1, scout_at);

    let native = AdvancedAi::new();
    assert!(
        !native.live_barbarian_scouts_capture,
        "off for every native board"
    );
    assert!(
        native.barbarian_reach(&game, 0, start, 10).is_empty(),
        "a native barbarian scout is not a raider"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(
        live.live_barbarian_scouts_capture && live.live_settler_capture_lessons,
        "the live universe carries both treatments"
    );
    let reach = live.barbarian_reach(&game, 0, start, 10);
    assert!(
        reach.covers(&game, start),
        "on the live seat the scout's three moves cover the settler's tile"
    );
    // The host safety floor is deliberately geometric because a path query
    // can refuse a civilian-occupied destination.  Keep the native live
    // answer conservative on that same floor even when the exact movement
    // flood is narrower around a blocker or zone of control.
    let exact = game.threat_reach(scout);
    let geometric = game.wdisk(scout_at, 2).into_iter().find(|pos| {
        game.map
            .get(*pos)
            .is_some_and(|tile| !game.rules.is_water(tile))
            && !exact.contains(pos)
    });
    let pos = geometric
        .expect("the fixture must leave a geometric scout tile outside the exact movement flood");
    assert!(
        live.barbarian_reach(&game, 0, pos, 10).covers(&game, pos),
        "the live scout floor covers a geometric land tile the exact flood omitted"
    );
    let mut withheld = AdvancedAi::new();
    withheld.enable_live_bridge();
    withheld.disable_live_barbarian_scouts_capture();
    assert!(
        withheld.barbarian_reach(&game, 0, start, 10).is_empty(),
        "the withholding twin restores the exemption"
    );
}

/// The live host falls back to a barbarian combat unit's static `BaseMoves`
/// radius when a civilian destination cannot be answered by its path query.
/// Keep the native live reach at least that conservative, or a settler can
/// enter a tile the host will refuse as an escape and be captured in place.
#[test]
fn a_live_barbarian_combat_reach_matches_the_host_geometric_floor() {
    let (mut game, _city, home) = barbarian_field(71_307);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let raider_at = game
        .wdisk(start, 4)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 4 && game.wdist(*pos, home) <= 2 && open_land(&game, *pos)
        })
        .expect("open ground four tiles from the settler");
    let _settler = game.spawn_test_unit("settler", 0, start);
    let raider = game.spawn_test_unit("saka_horse_archer", 1, raider_at);

    let exact = game.threat_reach(raider);
    let geometric = game
        .wdisk(raider_at, 4)
        .into_iter()
        .find(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| !game.rules.is_water(tile))
                && !exact.contains(pos)
        })
        .expect("the fixture must leave a geometric four-hex tile outside the exact flood");

    let native = AdvancedAi::new();
    assert!(
        !native
            .barbarian_reach(&game, 0, geometric, 10)
            .covers(&game, geometric),
        "native/evaluator reach remains terrain-constrained"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(
        live.barbarian_reach(&game, 0, geometric, 10)
            .covers(&game, geometric),
        "the live reach includes the host's static four-hex land floor"
    );
}

/// Run civvis-20260829T022749Z, t78: boxed between a skirmisher and a warrior
/// with the sea behind it, the settler "held inside a barbarian's reach"
/// beside the skirmisher — two tiles from a full-health archer it could have
/// stood with. Under the lessons a tile one of our units holds beats every
/// bare tile, and the unit becomes the settler's guard.
#[test]
fn a_settler_with_no_safe_tile_flees_onto_a_friendly_stack_under_the_lessons() {
    let (mut game, _city, home) = barbarian_field(71_302);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let raider_at = game
        .wdisk(start, 1)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 1 && game.wdist(*pos, home) == 2 && open_land(&game, *pos)
        })
        .expect("a raider beside the settler, in the capital's sight");
    let cover_at = game
        .wdisk(start, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 2
                && game.wdist(*pos, raider_at) == 3
                && game.wdist(*pos, home) <= 3
                && open_land(&game, *pos)
        })
        .expect("ground two tiles from the settler on the far side of the raider");
    let settler = game.spawn_test_unit("settler", 0, start);
    let _horseman = game.spawn_test_unit("horseman", 1, raider_at);
    let guard = game.spawn_test_unit("man_at_arms", 0, cover_at);
    // The guard has already moved this turn: it cannot be summoned onto
    // the settler's tile, so the settler must go to it.
    game.units.get_mut(&guard).expect("spawned").moves_left = 0.0;

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    let reach = live.barbarian_reach(&game, 0, start, 10);
    assert!(
        reach.covers(&game, start),
        "the settler stands inside the horseman's reach"
    );
    assert!(
        reach.covers(&game, cover_at),
        "the fixture leaves no safe tile: four moves on flat ground cover everything \
         the settler can reach"
    );
    assert_eq!(
        live.civilian_flee_step(&mut game, 0, settler),
        Some(true),
        "the flee decides the settler's turn"
    );
    assert_eq!(
        game.units[&settler].pos, cover_at,
        "it stands with the guard rather than on the least exposed bare tile"
    );
    assert_eq!(
        live.settler_guards.get(&settler),
        Some(&guard),
        "and binds the guard, so its own turn keeps it there"
    );
}

/// Run civvis-20260829T000643Z fed six settlers to the two plots beside one
/// nest over ninety turns, each retiring the site for itself alone. Under the
/// lessons a settler that leaves the board without a city near where it stood
/// retires every site within three tiles for every settler; a settler that
/// founded is not a loss; the scar expires; and it survives the live bridge's
/// unit-id remap because it is ground memory, not unit memory.
#[test]
fn a_lost_settler_retires_the_ground_around_it_for_every_settler() {
    let (mut game, _city, home) = barbarian_field(71_303);
    let far = game
        .wdisk(home, 6)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 6 && open_land(&game, *pos))
        .expect("open ground six tiles from home");
    let taken = game.spawn_test_unit("settler", 0, far);
    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    // What `advanced_settler_step_inner` records each time it steps the unit.
    live.settler_last_seen.insert(taken, far);

    // The rebuilt board no longer carries the settler: nothing maps to it.
    game.remove_unit(taken);
    live.remap_unit_memory(&BTreeMap::new());
    assert_eq!(
        live.settler_vanished,
        vec![far],
        "its last position waits for the turn"
    );
    assert!(live.settler_last_seen.is_empty());

    let taken_turn = game.turn;
    live.resolve_vanished_settlers(&game, 0);
    let fresh = game.spawn_test_unit("settler", 0, home);
    assert!(
        live.settler_site_is_dead(fresh, far),
        "the ground that took it is dead"
    );
    let inside = game
        .wdisk(far, 3)
        .into_iter()
        .find(|pos| game.wdist(*pos, far) == 3)
        .expect("a tile three out");
    let beyond = game
        .wdisk(far, 4)
        .into_iter()
        .find(|pos| game.wdist(*pos, far) == 4)
        .expect("a tile four out");
    assert!(
        live.settler_site_is_dead(fresh, inside),
        "and three tiles around it"
    );
    assert!(!live.settler_site_is_dead(fresh, beyond), "but not four");
    assert!(live.settler_vanished.is_empty(), "resolved once");

    // The scar outlives a remap and expires with the avoid window.
    live.remap_unit_memory(&BTreeMap::from([(fresh, fresh + 1000)]));
    assert!(live.settler_site_is_dead(fresh + 1000, far));
    game.turn = taken_turn + game.standard_duration(SETTLER_DEAD_SITE_AVOID_TURNS) + 1;
    live.resolve_vanished_settlers(&game, 0);
    assert!(
        !live.settler_site_is_dead(fresh + 1000, far),
        "thirty standard turns later it is ground again"
    );

    // A settler that founded where it stood is not a loss.
    let founder = game.spawn_test_unit("settler", 0, far);
    live.settler_last_seen.insert(founder, far);
    game.apply(0, &Action::FoundCity { unit: founder })
        .expect("the site is legal");
    live.resolve_vanished_settlers(&game, 0);
    assert!(
        !live.settler_capture_scars.contains_key(&far),
        "a founding leaves a city where the settler stood, not a scar"
    );

    // Off, nothing is recorded and nothing is retired.
    let mut native = AdvancedAi::new();
    native.settler_last_seen.insert(taken, far);
    native.resolve_vanished_settlers(&game, 0);
    assert!(native.settler_capture_scars.is_empty());
}

/// Run civvis-20260829T022749Z bound a 15-strength archer over a warrior and
/// lost it, then the settler, to a skirmisher. Every candidate reaches the
/// settler this turn; under the lessons the strongest is the guard.
#[test]
fn the_strongest_guard_that_can_reach_the_settler_is_summoned_under_the_lessons() {
    let (mut game, _city, home) = barbarian_field(71_304);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let near = game
        .wdisk(start, 1)
        .into_iter()
        .find(|pos| game.wdist(*pos, start) == 1 && open_land(&game, *pos))
        .expect("a tile beside the settler");
    let farther = game
        .wdisk(start, 2)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 2 && game.wdist(*pos, near) == 3 && open_land(&game, *pos)
        })
        .expect("a tile two from the settler");
    let settler = game.spawn_test_unit("settler", 0, start);
    let archer = game.spawn_test_unit("archer", 0, near);
    let warrior = game.spawn_test_unit("warrior", 0, farther);
    assert!(
        game.unit_strength(&game.units[&warrior], false)
            > game.unit_strength(&game.units[&archer], false),
        "the fixture's warrior is the stronger body"
    );

    let pristine = game.clone();
    let mut native = AdvancedAi::new();
    assert!(native.summon_guard_to(&mut game, 0, settler, start));
    assert_eq!(
        native.settler_guards.get(&settler),
        Some(&archer),
        "native: the nearest"
    );

    let mut fresh = pristine;
    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(live.summon_guard_to(&mut fresh, 0, settler, start));
    assert_eq!(
        live.settler_guards.get(&settler),
        Some(&warrior),
        "live: the strongest"
    );
}

/// Run civvis-20260829T022749Z, t103: "The settler's guard stands down — no
/// visible hostile within 8 tiles" on the tile where a settler had been taken
/// at t78; the next settler was taken at t104. Under the lessons the ground
/// that took a settler is not quiet because nothing is visible on it today.
#[test]
fn a_guard_is_not_released_on_ground_that_took_a_settler() {
    let (mut game, _city, home) = barbarian_field(71_305);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let settler = game.spawn_test_unit("settler", 0, start);
    let warrior = game.spawn_test_unit("warrior", 0, start);
    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    live.settler_guards.insert(settler, warrior);
    let reach = live.barbarian_reach(&game, 0, start, 10);
    assert!(
        reach.is_empty(),
        "nothing is visible: the old rule would release"
    );

    let until = game.turn + 100;
    for tile in game.wdisk(start, 3) {
        live.settler_capture_scars.insert(tile, until);
    }
    live.release_guard_if_quiet(&game, 0, settler, &reach);
    assert_eq!(
        live.settler_guards.get(&settler),
        Some(&warrior),
        "the guard stays on the ground that took a settler"
    );

    live.settler_capture_scars.clear();
    live.release_guard_if_quiet(&game, 0, settler, &reach);
    assert!(
        !live.settler_guards.contains_key(&settler),
        "quiet, unscarred ground releases it as before"
    );
}

/// Run civvis-20260829T022749Z, t103–t104: the next settler marched alone
/// toward the site that had cost the last one and was taken two tiles short.
/// Under the lessons the ground within three tiles of a capture is entered
/// only with a guard stacked; alone, the settler waits for one.
#[test]
fn a_settler_does_not_cross_scarred_ground_alone() {
    let (mut game, _city, home) = barbarian_field(71_306);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let target = game
        .wdisk(start, 3)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 3 && game.wdist(*pos, home) >= 4 && open_land(&game, *pos)
        })
        .expect("a site three tiles from the settler, away from home");
    let settler = game.spawn_test_unit("settler", 0, start);

    let mut native = AdvancedAi::new();
    let mut rehearsal = game.clone();
    assert!(
        native.settler_step_out_of_reach(&mut rehearsal, 0, settler, target),
        "off, the quiet march proceeds"
    );
    assert!(rehearsal.units[&settler].pos != start);

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    let until = game.turn + 100;
    for tile in game.wdisk(target, 3) {
        live.settler_capture_scars.insert(tile, until);
    }
    assert!(
        !live.settler_step_out_of_reach(&mut game, 0, settler, target),
        "alone, it will not step onto scarred ground"
    );
    assert_eq!(game.units[&settler].pos, start, "it waits where it stands");

    // A guard that can reach it this turn is summoned. The summon turn is
    // spent standing together — run civvis-20260829T040648Z t43: the pair
    // that marched the turn the guard arrived lost the guard's follow on the
    // host, and the settler was taken.
    let beside = game
        .wdisk(start, 1)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 1 && game.wdist(*pos, target) >= 3 && open_land(&game, *pos)
        })
        .expect("a tile beside the settler, away from the site");
    let warrior = game.spawn_test_unit("warrior", 0, beside);
    assert!(
        !live.settler_step_out_of_reach(&mut game, 0, settler, target),
        "the summon turn is spent standing with the guard"
    );
    assert_eq!(game.units[&settler].pos, start, "the settler holds");
    assert_eq!(game.units[&warrior].pos, start, "the guard arrived");

    // Next turn the pair walks in together.
    game.turn += 1;
    game.units.get_mut(&settler).unwrap().moves_left = 2.0;
    game.units.get_mut(&warrior).unwrap().moves_left = 2.0;
    assert!(
        live.settler_step_out_of_reach(&mut game, 0, settler, target),
        "with a guard it marches"
    );
    let now = game.units[&settler].pos;
    assert!(now != start, "the settler stepped");
    assert_eq!(
        live.settler_guards.get(&settler),
        Some(&warrior),
        "bound on the way in"
    );
    assert_eq!(
        game.units[&warrior].pos, now,
        "and the guard stands with it"
    );
}

/// Run civvis-20260829T040648Z, t43: the brain called an archer onto the
/// settler's tile and marched the settler on in the same turn, trusting the
/// guard to follow; the host gave the guard no second move, the settler ended
/// the turn alone in reach and was taken. Under the lessons the turn a guard
/// is called is spent standing with it — the same summon that fires when the
/// route ahead is a raider's reach or the ground a capture scarred — and the
/// memory of the summons follows the unit through the live bridge's id remap.
#[test]
fn a_settler_waits_the_turn_its_guard_is_called() {
    let (mut game, _city, home) = barbarian_field(71_306);
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let target = game
        .wdisk(start, 3)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 3 && game.wdist(*pos, home) >= 4 && open_land(&game, *pos)
        })
        .expect("a site three tiles from the settler, away from home");
    let beside = game
        .wdisk(start, 1)
        .into_iter()
        .find(|pos| {
            game.wdist(*pos, start) == 1 && game.wdist(*pos, target) >= 3 && open_land(&game, *pos)
        })
        .expect("a tile beside the settler, away from the site");
    let settler = game.spawn_test_unit("settler", 0, start);
    let warrior = game.spawn_test_unit("warrior", 0, beside);

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    let until = game.turn + 100;
    for tile in game.wdisk(target, 3) {
        live.settler_capture_scars.insert(tile, until);
    }
    assert!(
        !live.settler_step_out_of_reach(&mut game, 0, settler, target),
        "the turn the guard is called is spent standing with it"
    );
    assert_eq!(game.units[&settler].pos, start);
    assert_eq!(game.units[&warrior].pos, start, "the guard arrived");
    assert_eq!(
        live.settler_guards.get(&settler),
        Some(&warrior),
        "and is bound"
    );
    assert_eq!(live.summoned_guard_turn.get(&settler), Some(&game.turn));

    // A remap carries the memory with the unit; a fresh board drops it.
    live.remap_unit_memory(&BTreeMap::from([
        (settler, settler + 1000),
        (warrior, warrior + 1000),
    ]));
    assert_eq!(
        live.summoned_guard_turn.get(&(settler + 1000)),
        Some(&game.turn)
    );
    live.forget_unit_memory();
    assert!(live.summoned_guard_turn.is_empty());
}

/// `first-district-first`: a young capital's first specialty district
/// scores higher under the gene than off, and with an idle queue the gene
/// starts it. Off, the pricing is byte-identical to the legacy scorer.
#[test]
fn the_first_district_outranks_the_filler_under_the_gene() {
    let (mut game, city, _) = empire_with_a_capital(71_119);
    game.players[0].techs.extend([
        crate::name!("writing"),
        crate::name!("pottery"),
        crate::name!("mining"),
    ]);
    game.cities.get_mut(&city).expect("capital").pop = 3;
    assert!(
        game.cities[&city].districts.is_empty(),
        "fixture: the capital holds no district yet"
    );
    let owned: Vec<Pos> = game.cities[&city].owned_tiles.to_vec();
    let campus = owned
        .into_iter()
        .map(|pos| Item::District {
            district: crate::name!("campus"),
            pos,
        })
        .find(|item| game.can_produce(0, city, item))
        .expect("fixture: a legal Campus plot");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    assert!(!ai.first_district_first, "the gene ships off");
    assert!(!AdvancedAi::legacy().first_district_first);
    let counts = ai.counts(&game, 0);
    let off = ai.production_value(&game, 0, city, &campus, &plan, &counts);
    ai.enable_first_district_first();
    assert!(ai.first_district_first);
    let on = ai.production_value(&game, 0, city, &campus, &plan, &counts);
    assert!(
        on > off && on > 0.0,
        "the first Campus prices higher under the gene: off {off:.1}, on {on:.1}"
    );
    assert!(
        game.cities[&city].queue.is_empty(),
        "fixture: an idle queue"
    );
    ai.advanced_production(&mut game, 0, &plan, false);
    let started = game.cities[&city].queue.first().cloned();
    assert!(
        matches!(
            &started,
            Some(Item::District { district, .. }) if game.rules.districts[district].specialty
        ),
        "the idle capital starts a specialty district under the gene, not {started:?}"
    );
    ai.disable_first_district_first();
    assert!(!ai.first_district_first);
}

/// `walls-after-districts`: a frontier city under a barbarian alarm whose
/// garrison already closes the defender gap is answered with Walls by the
/// pre-emption; under the gene the wall waits until the city holds a
/// district, and the scorer picks instead. The unit answer is untouched.
#[test]
fn walls_wait_for_the_first_district_under_the_gene() {
    let (mut game, _safe, remote) = remote_barbarian_trade_board();
    game.players[0].techs.extend([crate::name!("masonry")]);
    let home = game.cities[&remote].pos;
    for _ in 0..4 {
        game.spawn_unit("warrior", 0, home);
    }
    let mut ai = AdvancedAi::new();
    assert!(!ai.walls_after_districts, "the gene ships off");
    assert!(!AdvancedAi::legacy().walls_after_districts);
    assert!(
        ai.base
            .barbarian_local_alarm_for_controller(&game, 0, remote),
        "fixture: the remote city is under a barbarian alarm"
    );
    assert_eq!(
        ai.base.barbarian_defense_gap(&game, 0, remote),
        0,
        "fixture: the garrison closes the defender gap"
    );
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    assert_eq!(
        ai.base.barbarian_defense_item(&game, 0, remote),
        Some(walls.clone()),
        "fixture: the pre-emption answers the alarm with Walls"
    );
    assert!(
        game.cities[&remote].districts.is_empty(),
        "fixture: no district yet"
    );
    game.cities.get_mut(&remote).expect("remote").queue.clear();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut control = game.clone();
    ai.advanced_production(&mut control, 0, &plan, false);
    assert_eq!(
        control.cities[&remote].queue.first(),
        Some(&walls),
        "off, the alarm starts Walls ahead of the scorer"
    );
    ai.enable_walls_after_districts();
    assert!(ai.walls_after_districts);
    ai.advanced_production(&mut game, 0, &plan, false);
    let started = game.cities[&remote].queue.first().cloned();
    assert!(
        started.is_some() && started.as_ref() != Some(&walls),
        "under the gene the wall waits and the scorer picks: {started:?}"
    );
    ai.disable_walls_after_districts();
    assert!(!ai.walls_after_districts);
}

// ---------------------------------------------------------------------------
// Settler safety: what the live King seat's twenty-eight captures say.
//
// Eleven live King runs, 2026-08-29, twenty-eight real settler losses — one in
// three of every settler built. Classified: TEN walked into a hostile with
// none visible within three tiles on the previous turn's state, EIGHT were
// captured while parked waiting for a guard, six moved inside a visible
// hostile's reach unescorted, two were zone-of-control pinned, and TWO were
// taken by Free Cities units (player 62). Median settler age at loss: ten
// turns. Two opt-in genes answer the first, last and second groups.
// ---------------------------------------------------------------------------

/// The live mirror rebuilds its foreign roster from visible-only `hostiles[]`.
/// A barbarian revealed in one frame must therefore remain a capture threat
/// even when the next frame contains no hostile unit at all; otherwise the
/// Settler planner walks into the fogged unit's old reach.
#[test]
fn live_capture_lessons_remember_a_hostile_after_the_visible_export_drops_it() {
    let (mut game, _city, home) = barbarian_field(71_702);
    game.turn = 20;
    let start = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && open_land(&game, *pos))
        .expect("open ground two tiles from home");
    let seen_at = game
        .nbrs(start)
        .into_iter()
        .find(|pos| open_land(&game, *pos))
        .expect("open ground beside the Settler");
    let settler = game.spawn_test_unit("settler", 0, start);
    let raider = game.spawn_test_unit("warrior", 1, seen_at);
    let civ6_raider_id = 71_702_001;
    std::sync::Arc::make_mut(&mut game.host_unit_facts).insert(
        raider,
        crate::game::HostUnitFacts {
            civ6_id: Some(civ6_raider_id),
            ..Default::default()
        },
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    assert!(live.live_settler_capture_lessons);
    live.observe_turn_start_hostiles(&game, 0);
    assert!(
        live.hostile_last_seen.contains_key(&civ6_raider_id),
        "the live observation must use the stable Civ 6 id"
    );

    // This is the next fresh-board export: the hostile is in fog and is not
    // planted in `Game` at all. The remembered record still covers the
    // Settler's tile, while the exact current-frame path sees nothing.
    game.remove_unit(raider);
    game.turn += 1;
    let reach = live.barbarian_reach(&game, 0, start, civilian_safety::REACH_SCAN_RADIUS);
    assert!(reach.covers(&game, start));
    assert_eq!(game.player_unit_ids(0), vec![settler]);
}

/// `science-expansion-phase` remains an evaluable native hypothesis: it can
/// widen the Science land grab while a new city can still mature. The shared
/// production profiles deliberately keep that experiment inside the operator's
/// 10–15-city horizon, then the named Science contract returns to twelve.
#[test]
fn the_science_lane_widens_natively_but_live_verification_stays_bounded() {
    let mut game = Game::new_full(2, 74, 46, 11, 250, 0, false);
    game.game_speed = crate::setup::GameSpeed::Online;
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
        game.remove_unit(settler);
    }
    game.current = 0;
    let land = game
        .map
        .tiles
        .values()
        .filter(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .count();
    let sites = 2 + AdvancedAi::fog_land_estimate(&game, land) / LAND_GRAB_TILES_PER_CITY;
    let widened = sites.clamp(LAND_GRAB_CITY_FLOOR, SCIENCE_EXPANSION_CITY_CEILING);
    let shared = sites.clamp(LAND_GRAB_CITY_FLOOR, LAND_GRAB_CITY_CEILING);
    assert!(
        widened > shared,
        "the board must be roomy enough to tell the ceilings apart: {widened} vs {shared}"
    );
    let until = game.standard_duration(SCIENCE_EXPANSION_UNTIL_TURN);

    let mut native = AdvancedAi::new();
    native.enable_land_grab();
    native.enable_science_expansion_phase();
    native.victory_target = Some(VictoryTarget::Science);
    game.turn = until - 1;
    assert_eq!(
        native.assess(&game, 0).desired_cities,
        widened,
        "the native science phase can still price its wider hypothesis"
    );
    let native_contract = shared.clamp(1, SCIENCE_CITY_TARGET_CAP);
    game.turn = until;
    assert_eq!(
        native.assess(&game, 0).desired_cities,
        native_contract,
        "past the window the Science contract resumes"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_bridge();
    live.enable_science_expansion_phase();
    // `rapid-city-expansion-2` is an independent deployment treatment whose
    // target precedes `land_grab`; withhold it to isolate this phase.
    live.disable_rapid_city_expansion_2();
    // The horizon is tested here; the map-cap test owns the practical-site
    // safety behavior separately.
    live.disable_city_target_meets_the_map();
    live.victory_target = Some(VictoryTarget::Science);
    game.turn = until - 1;
    assert_eq!(
        live.assess(&game, 0).desired_cities,
        widened.clamp(SHARED_CITY_TARGET_FLOOR, SHARED_CITY_TARGET_CEILING,),
        "a live Science phase stays inside the shared horizon"
    );
    game.turn = until;
    let live_contract = shared.clamp(1, SHARED_SCIENCE_CITY_TARGET);
    assert_eq!(
        live.assess(&game, 0).desired_cities,
        live_contract,
        "the late live Science contract still targets twelve cities"
    );

    game.turn = until - 1;
    live.victory_target = Some(VictoryTarget::Diplomacy);
    assert_eq!(
        live.assess(&game, 0).desired_cities,
        shared.clamp(SHARED_CITY_TARGET_FLOOR, SHARED_CITY_TARGET_CEILING,),
        "every live lane stays inside the same horizon"
    );

    let mut off = AdvancedAi::new();
    off.enable_land_grab();
    off.victory_target = Some(VictoryTarget::Science);
    assert_eq!(
        off.assess(&game, 0).desired_cities,
        shared,
        "withheld, the first half still follows the expansion horizon"
    );
}

/// A rival religion used to narrow the live horizon to eight cities, and an
/// explicit Science lane then narrowed it again to six. The live verifier and
/// active native tournament must share a city goal independent of that
/// victory-specific caution: all lanes need enough cities to exercise their
/// production, district, and growth systems.
#[test]
fn verification_and_standard_tournament_share_the_ten_to_fifteen_city_contract() {
    let mut game = Game::new_full(2, 74, 46, 11_733, 250, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("each major starts with a settler");
        let position = game.units[&settler].pos;
        game.found_city_for(pid, position, None);
        game.remove_unit(settler);
    }
    game.current = 0;
    game.turn = 200;
    game.victory_conditions.religious = true;
    game.players[1].religion = Some("Rival Faith".to_string());

    #[derive(Clone, Copy)]
    enum Profile {
        LiveVerification,
        StandardTournament,
        NativeDeployment,
    }
    let profiles = [
        ("live verification", Profile::LiveVerification),
        // `gene_screen::seat_with_genome` starts here before it flips the
        // individual genes in a drawn tournament genome.
        ("standard tournament", Profile::StandardTournament),
        ("native deployment", Profile::NativeDeployment),
    ];
    for lane in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
        VictoryTarget::Domination,
        VictoryTarget::Score,
    ] {
        for (profile, configuration) in profiles {
            let mut ai = AdvancedAi::targeting(lane);
            match configuration {
                Profile::LiveVerification => ai.enable_live_bridge(),
                Profile::StandardTournament => ai.enable_engine_repairs_universe(),
                Profile::NativeDeployment => ai.enable_engine_repairs(),
            }
            assert!(
                ai.shared_city_target,
                "{profile} must carry the fixed shared city horizon"
            );
            // This test pins the policy horizon. The separate map-room test
            // keeps proving that a truly exhausted map can still stop Settler
            // production.
            ai.disable_city_target_meets_the_map();
            let desired = ai.assess(&game, 0).desired_cities;
            assert!(
                (SHARED_CITY_TARGET_FLOOR..=SHARED_CITY_TARGET_CEILING).contains(&desired),
                "{profile} {lane:?} planned {desired} cities instead of the shared band"
            );
        }
    }
    assert!(!AdvancedAi::new().shared_city_target);
    assert!(!AdvancedAi::legacy().shared_city_target);
}

/// Off, every touched path is byte-identical: nothing is recorded and nothing
/// is barred. The registry hygiene suite exercises enable/disable; this pins
/// the inertness the HostOnly contract promises the simulator.
#[test]
fn the_move_refusal_break_gene_off_records_and_bars_nothing() {
    let mut g = Game::new_full(2, 24, 16, 7_925, 250, 1, false);
    g.current = 0;
    let ai = AdvancedAi::new();
    let uid = g.player_unit_ids(0)[0];
    let from = g.units[&uid].pos;
    let step = g
        .wdisk(from, 1)
        .into_iter()
        .find(|pos| *pos != from)
        .expect("a neighboring tile");
    ai.base.record_move_refusal_watch(&g, uid, from, step);
    assert!(
        ai.base.move_refusal_watch.borrow().is_empty(),
        "with the gene off the watch must stay empty"
    );
    g.turn += 1;
    assert!(!ai.base.move_refusal_blocked(&g, uid));
}

/// A city site that is itself the refused tile has no alternate approach.
/// It is deferred until the host refusal expires.
#[test]
fn a_frozen_settlers_destination_is_retired_through_dead_sites() {
    let mut g = Game::new_full(2, 24, 16, 7_925, 250, 1, false);
    g.current = 0;
    let mut ai = AdvancedAi::new();
    ai.enable_live_move_refusal_break();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("a starting settler");
    let here = g.units[&settler].pos;
    let step = g
        .wdisk(here, 1)
        .into_iter()
        .find(|pos| *pos != here)
        .expect("a neighboring tile");
    let target = step; // The unavailable tile is itself the city site.
    ai.settler_targets.insert(settler, target);
    ai.base
        .move_refusal_blocks
        .insert(settler, (step, g.turn + 10));

    ai.retire_frozen_settler_targets(&g);

    assert!(
        !ai.settler_targets.contains_key(&settler),
        "the frozen destination must be dropped"
    );
    assert!(
        ai.settler_dead_sites
            .get(&settler)
            .is_some_and(|sites| sites.contains_key(&target)),
        "the destination goes through the dead-site machinery, not into the void"
    );
}

// ── `commitment-owner-acts` ─────────────────────────────────────────────

/// The nearest land tile exactly `distance` hexes from `home`, by position
/// order, that a unit at `from` has a route step toward.
fn owner_acts_site(game: &Game, from_unit: u32, home: Pos, distance: i32) -> Pos {
    let mut candidates: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, home) == distance
                && !game.rules.is_water(tile)
                && game.rules.is_passable(tile)
                && game.units_at(**pos).is_empty()
                && game.route_step(from_unit, **pos, 0).is_some()
        })
        .map(|(pos, _)| *pos)
        .collect();
    candidates.sort_unstable();
    *candidates
        .first()
        .unwrap_or_else(|| panic!("no routable land tile sits {distance} hexes from the capital"))
}

/// A settler and a Builder the unit pass left standing — movement in hand,
/// no order, a target each — walk their route step with the gene on, and
/// stand exactly where they were with it off.
#[test]
fn a_forgotten_owner_walks_its_route_step_and_off_it_stands_still() {
    use super::commitments::{Kind, Owner};

    let (game, _capital, home) = empire_with_a_capital(71_201);
    let fixture = || {
        let mut game = game.clone();
        let start = anchor_at(&game, home, 1);
        let settler = game.spawn_test_unit("settler", 0, start);
        let builder = game.spawn_test_unit("builder", 0, start);
        let far = owner_acts_site(&game, settler, home, 6);
        let near = owner_acts_site(&game, builder, home, 3);
        (game, settler, builder, far, near, start)
    };

    let (mut game, settler, builder, far, near, start) = fixture();
    let mut ai = AdvancedAi::new();
    ai.enable_commitment_owner_acts();
    ai.settler_targets.insert(settler, far);
    ai.builder_targets.insert(builder, near);
    // Register both decisions, then read one forgotten turn so the journal
    // line carries a streak.
    ai.reconcile_commitments(&mut game, 0);
    game.turn += 1;
    ai.reconcile_commitments(&mut game, 0);
    assert_eq!(
        ai.commitments()
            .open_for(Kind::Settle, Owner::Unit(settler))
            .map(|c| c.forgotten_streak),
        Some(1)
    );
    let settler_before = game.wdist(game.units[&settler].pos, far);
    let builder_before = game.wdist(game.units[&builder].pos, near);
    assert!(!game.units[&settler].acted && game.units[&settler].moves_left > 0.0);
    ai.commitment_owners_act(&mut game, 0);
    assert!(game.units[&settler].acted, "the settler was ordered");
    assert!(
        game.wdist(game.units[&settler].pos, far) < settler_before,
        "the settler stepped toward its site"
    );
    assert!(game.units[&builder].acted, "the Builder was ordered");
    assert!(
        game.units[&builder].pos != start
            && game.wdist(game.units[&builder].pos, near) <= builder_before,
        "the Builder stepped along its route: {:?} -> {:?} for {near:?}",
        start,
        game.units[&builder].pos
    );
    assert_eq!(
        ai.settler_targets.get(&settler),
        Some(&far),
        "the decision stands"
    );
    assert_eq!(ai.builder_targets.get(&builder), Some(&near));
    assert_eq!(
        game.players[0].counters.get("commit:settle:owner_stepped"),
        Some(&1)
    );
    assert_eq!(
        game.players[0].counters.get("commit:improve:owner_stepped"),
        Some(&1)
    );
    // The ledger's reading at the boundary: acted, so not forgotten.
    ai.reconcile_commitments(&mut game, 0);
    assert_eq!(
        ai.commitments()
            .open_for(Kind::Settle, Owner::Unit(settler))
            .map(|c| c.forgotten_streak),
        Some(0)
    );

    let (mut game, settler, builder, far, near, _start) = fixture();
    let mut off = AdvancedAi::new();
    off.settler_targets.insert(settler, far);
    off.builder_targets.insert(builder, near);
    let settler_at = game.units[&settler].pos;
    off.commitment_owners_act(&mut game, 0);
    assert_eq!(game.units[&settler].pos, settler_at, "off: nothing moves");
    assert!(!game.units[&settler].acted && !game.units[&builder].acted);
    assert!(game.players[0]
        .counters
        .keys()
        .all(|key| !key.contains("owner_")));
    assert_eq!(off.settler_targets.get(&settler), Some(&far));
}

/// A flat plains board with one of our cities two tiles from an exposed
/// `front` tile and the Barbarian seat alive and at war with us. Every unit
/// the generator placed is removed so the only units are the test's own.
fn barbarian_front_board(seed: u64) -> Option<(Game, Pos, Pos, usize)> {
    let mut g = Game::new_full(2, 20, 14, seed, 80, 0, true);
    let barbarian = g.barb_pid?;
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    g.at_war.insert((0, barbarian));
    g.at_war.insert((barbarian, 0));
    g.current = 0;
    let front = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| g.wdisk(*position, 3).len() == 37)?;
    let refuge = g
        .wdisk(front, 2)
        .into_iter()
        .find(|position| g.wdist(*position, front) == 2)?;
    g.found_city_for(0, refuge, Some("Refuge".to_string()));
    Some((g, front, refuge, barbarian))
}

/// A tile two steps from `front` on the far side from `refuge`, for the
/// raider to stand on: it can reach `front` next turn and not the city.
fn far_side_of(g: &Game, front: Pos, refuge: Pos) -> Option<Pos> {
    g.wdisk(front, 2)
        .into_iter()
        .filter(|position| g.wdist(*position, front) == 2 && g.wdist(*position, refuge) >= 3)
        .max_by_key(|position| g.wdist(*position, refuge))
}

#[test]
fn settler_site_gate_verdict_needs_a_free_seat_worth_the_floor() {
    use super::settler_site_gate::{
        SettlerSiteGateHold as Hold, SETTLER_SITE_GATE_EARLY_FLOOR as EARLY,
        SETTLER_SITE_GATE_FLOOR as FLOOR, SETTLER_SITE_GATE_SMALL_EMPIRE as SMALL,
    };
    let g = Game::new_full(2, 16, 12, 7, 50, 1, false);
    let (a, near_a, b) = ((2, 2), (3, 2), (10, 2));
    let verdict = |sites: &[(Pos, f64)], claimed: &[Pos], settlers: usize| {
        AdvancedAi::settler_site_gate_verdict(&g, sites, claimed, settlers, FLOOR)
    };
    assert_eq!(verdict(&[], &[], 0), Err(Hold::NoSite));
    // The best free seat goes to the Settler this city would start.
    assert_eq!(verdict(&[(a, 90.0), (b, 60.0)], &[], 0), Ok((a, 90.0)));
    // A claimed seat is taken, and so is every plot within settlement
    // spacing of it: two candidate plots one tile apart are one seat.
    assert_eq!(
        verdict(&[(a, 90.0), (near_a, 85.0), (b, 60.0)], &[a], 1),
        Ok((b, 60.0))
    );
    // A Settler alive without a target queues ahead of a new one.
    assert_eq!(verdict(&[(a, 90.0), (b, 60.0)], &[], 1), Ok((b, 60.0)));
    assert_eq!(
        verdict(&[(a, 90.0), (b, 60.0)], &[a], 2),
        Err(Hold::AllClaimed {
            seats: 1,
            unseated: 1
        })
    );
    // Run 182050Z's wandering targets were worth 13.8–24.1; its founded
    // sites 96–140. The floor sits between them, and a seat under it is
    // not a seat worth a Settler.
    assert_eq!(
        verdict(&[(a, 18.9)], &[], 0),
        Err(Hold::BelowFloor {
            worth: 18.9,
            floor: FLOOR
        })
    );
    assert_eq!(verdict(&[(a, FLOOR)], &[], 0), Ok((a, FLOOR)));
    assert!(Hold::BelowFloor {
        worth: 18.9,
        floor: FLOOR
    }
    .describe()
    .contains("18.9"));
    // A small empire takes the seat run 201841Z's Rome was held off at t16:
    // worth 29.9 clears the early floor and not the late one.
    assert_eq!(AdvancedAi::settler_site_gate_floor(SMALL - 1), EARLY);
    assert_eq!(AdvancedAi::settler_site_gate_floor(SMALL), FLOOR);
    assert_eq!(
        AdvancedAi::settler_site_gate_verdict(&g, &[(a, 29.9)], &[], 0, EARLY),
        Ok((a, 29.9))
    );
}

#[test]
fn settler_site_gate_is_off_by_default_and_reads_the_live_board() {
    use super::settler_site_gate::SettlerSiteGateHold as Hold;
    let mut ai = AdvancedAi::new();
    assert!(!ai.settler_site_gate, "an OptIn gene ships off");
    ai.enable_settler_site_gate();
    assert!(ai.settler_site_gate);
    ai.disable_settler_site_gate();
    assert!(!ai.settler_site_gate);

    let mut game = Game::new_full(4, 24, 16, 470_001, 200, 1, false);
    let mut ais: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::new()).collect();
    while game.player_city_ids(0).is_empty() && game.turn < 40 && game.winner.is_none() {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &crate::game::Action::EndTurn);
        }
    }
    let cid = game.player_city_ids(0)[0];
    let capital = game.cities[&cid].pos;
    ai.enable_settler_site_gate();
    // With no Settler alive the gate is the pure verdict over the capital's
    // acceptable sites — the walker's own refusals applied, nothing claimed.
    let sites: Vec<(Pos, f64)> = ai
        .settle_sites(&game, 0, capital, 11)
        .into_iter()
        .filter(|(site, _)| {
            ai.exhaustion_site_unpriceable(&game, 0, *site).is_none()
                && !AdvancedAi::inside_rival_sphere(&game, 0, *site)
        })
        .collect();
    assert_eq!(
        ai.settler_site_gate(&game, 0, capital, 0),
        AdvancedAi::settler_site_gate_verdict(
            &game,
            &sites,
            &[],
            0,
            AdvancedAi::settler_site_gate_floor(game.player_city_ids(0).len())
        )
    );
    // More Settlers alive than the map has seats: the city holds.
    assert!(matches!(
        ai.settler_site_gate(&game, 0, capital, 99),
        Err(Hold::AllClaimed { .. }) | Err(Hold::NoSite)
    ));
}

/// Production is the common prerequisite of every named victory lane. The
/// deployment ledger can keep the adaptive industrial-chain gene off while a
/// live named lane still pays the Workshop/Factory/power chain before a
/// repeatable project. This is intentionally a Culture fixture: Science's
/// existing research-project contract would otherwise hide the industrial
/// gate we need to prove.
#[test]
fn named_victory_targets_make_industrial_production_foundational() {
    let mut game = Game::new(2, 32, 24, 5_416, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let city = game.player_city_ids(0)[0];
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    game.players[0].techs.insert(crate::name!("currency"));
    game.players[0].gpp.insert("merchant".to_string(), 30.0);
    game.cities.get_mut(&city).unwrap().pop = 6;
    game.turn = 120;

    install_ai_test_district(&mut game, city, "industrial_zone");
    install_ai_test_district(&mut game, city, "commercial_hub");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("workshop"), crate::name!("market")]);

    let factory = Item::Building {
        building: crate::name!("factory"),
    };
    let project = Item::Project {
        project: crate::name!("commercial_hub_investment"),
    };
    assert!(game.can_produce(0, city, &factory), "the Factory is owed");
    assert!(
        game.can_produce(0, city, &project),
        "the repeatable project is legal"
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
        rush: false,
    };

    let mut named = AdvancedAi::targeting(VictoryTarget::Culture);
    named.enable_live_bridge();
    named.refresh_research_weight(&game);
    let mut adaptive = named.clone();
    adaptive.victory_target = None;
    // The deployed ledger may independently select the industrial-chain
    // treatment. This control isolates the named-lane contract from that
    // screenable choice.
    adaptive.disable_industrial_chain_debt();
    assert!(
        named.industrial_production_foundation(&game),
        "an active named lane must carry the production contract"
    );
    assert!(
        !adaptive.industrial_production_foundation(&game),
        "the explicitly withheld adaptive controller remains unchanged"
    );
    for target in VictoryTarget::ALL {
        let mut lane = AdvancedAi::targeting(target);
        lane.enable_live_bridge();
        assert!(
            lane.industrial_production_foundation(&game),
            "{} must value the production foundation",
            target.as_str()
        );
    }

    let counts = named.counts(&game, 0);
    let factory_uplift = named.production_value(&game, 0, city, &factory, &plan, &counts)
        - adaptive.production_value(&game, 0, city, &factory, &plan, &counts);
    assert!(
        factory_uplift > 0.0,
        "the named Culture lane must owe its Factory: {factory_uplift}"
    );

    let named_project =
        named.district_project_value(&game, 0, city, "commercial_hub_investment", &plan);
    let adaptive_project =
        adaptive.district_project_value(&game, 0, city, "commercial_hub_investment", &plan);
    assert!(
        named_project <= PROJECT_BEHIND_BUILDINGS_CAP,
        "the Factory must precede the repeatable project: {named_project}"
    );
    assert!(
        adaptive_project > named_project,
        "only the named lane holds the project for the Factory: {adaptive_project}"
    );
}

// ── settler-walk-deadline ────────────────────────────────────────────────
//
// See `advanced/settler_walk_deadline.rs`: an opening Settler out of a city
// past the deadline founds the best legal site within reach.

use super::settler_walk_deadline::overdue::{
    OVERDUE_SETTLER_HOLD_STANDARD, OVERDUE_SETTLER_RADIUS,
};
use super::settler_walk_deadline::{
    SETTLER_WALK_DEADLINE_RADIUS, SETTLER_WALK_DEADLINE_STEP_MARGIN,
    SETTLER_WALK_DEADLINE_VALUE_SHARE,
};

/// A board with two settled capitals and a lone Settler on open ground far
/// enough from both that the tiles around it are legal city sites.
fn walk_deadline_board(seed: u64) -> (Game, u32) {
    let seed = crate::rng::fixture_seed(&format!("WALKDEADLINE{seed}"), seed);
    let (mut game, home) = camp_bounty_board(seed);
    let far = open_ground_at(&game, home, 7);
    let settler = game.spawn_test_unit("settler", 0, far);
    (game, settler)
}

/// A walk clock that began on turn one and has run `out` turns.
fn walk_out(ai: &mut AdvancedAi, game: &Game, settler: u32, out: u32) {
    ai.settler_walk_clock.insert(settler, (1, game.turn, out));
}

#[test]
fn the_walk_clock_counts_turns_out_of_a_city_and_follows_the_unit() {
    let (mut game, home) = camp_bounty_board(93_200);
    let settler = game.spawn_test_unit("settler", 0, home);
    let mut ai = AdvancedAi::new();
    ai.enable_settler_walk_deadline();
    // On the city tile: the clock starts but a turn at home is not a turn out.
    assert_eq!(ai.note_settler_walk(&game, 0, settler), (game.turn, 0));
    game.turn += 1;
    assert_eq!(ai.note_settler_walk(&game, 0, settler), (game.turn - 1, 0));
    // Out on open ground: one turn out per turn, noted once however often
    // the step runs in a turn.
    let began = game.turn - 1;
    game.units.get_mut(&settler).unwrap().pos = open_ground_at(&game, home, 5);
    game.turn += 1;
    assert_eq!(ai.note_settler_walk(&game, 0, settler), (began, 1));
    assert_eq!(ai.note_settler_walk(&game, 0, settler), (began, 1));
    game.turn += 1;
    assert_eq!(ai.note_settler_walk(&game, 0, settler), (began, 2));
    assert_eq!(ai.settler_turns_out(settler), 2);
    // Settler memory: it follows a live-bridge id remap and dies with the unit.
    let mut map = BTreeMap::new();
    map.insert(settler, settler + 1000);
    ai.remap_unit_memory(&map);
    assert_eq!(ai.settler_turns_out(settler + 1000), 2);
    assert_eq!(ai.settler_turns_out(settler), 0);
    ai.forget_unit_memory();
    assert!(ai.settler_walk_clock.is_empty());
}

// ── settler-walk-clock-runs-all-game ─────────────────────────────────────
//
// See `advanced/settler_walk_deadline.rs`: every stepped turn out of a city
// counts on the walk clock, and the deadline holds walks begun after the
// band turn.

/// Reset a test Settler's movement so the next step can act.
fn rested(game: &mut Game, settler: u32) {
    if let Some(unit) = game.units.get_mut(&settler) {
        unit.moves_left = 2.0;
        unit.acted = false;
    }
}

#[test]
fn the_walk_deadline_holds_a_late_walk_only_with_the_clock_gene() {
    let (mut game, settler) = walk_deadline_board(93_207);
    let band = AdvancedAi::expansion_band_turn(&game);
    let deadline = AdvancedAi::settler_walk_deadline_turns(&game);
    game.turn = band + deadline + 2;
    let mut ai = AdvancedAi::new();
    ai.enable_settler_walk_deadline();
    // A walk that began one turn after the band turn, out past its deadline.
    ai.settler_walk_clock
        .insert(settler, (band + 1, game.turn, deadline + 1));
    assert!(
        ai.settler_walk_deadline_site(&game, 0, settler).is_some(),
        "a legal site lies within the deadline's reach"
    );
    rested(&mut game, settler);
    assert_eq!(
        ai.settler_walk_deadline_step(&mut game, 0, settler),
        None,
        "the shipped deadline leaves a walk begun after the band turn alone"
    );
    ai.enable_settler_walk_clock_runs_all_game();
    let cities = game.cities.len();
    rested(&mut game, settler);
    assert_eq!(
        ai.settler_walk_deadline_step(&mut game, 0, settler),
        Some(true),
        "with the gene the late walk founds or steps toward the deadline's site"
    );
    assert!(
        game.cities.len() > cities || game.units.contains_key(&settler),
        "the Settler founded or is still walking to the site"
    );
}

/// The Settler is out on open ground and an enemy major's soldier stands
/// beside it, so `settler-shelters-from-the-war` takes the turn (it heads
/// for the capital) before the walk-deadline check runs.
fn shelter_walk_turns(seed: u64, clock_gene: bool) -> (u32, Vec<String>) {
    let (mut game, settler) = walk_deadline_board(seed);
    game.at_war.insert((0, 1));
    let mut ai = AdvancedAi::new();
    ai.enable_settler_walk_deadline();
    ai.enable_settler_shelters_from_the_war_2();
    if clock_gene {
        ai.enable_settler_walk_clock_runs_all_game();
    }
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    let soldier = game.spawn_test_unit("warrior", 1, game.units[&settler].pos);
    for _ in 0..3 {
        let here = game.units[&settler].pos;
        assert!(game.city_at(here).is_none(), "the Settler is out of a city");
        // Keep the soldier beside the Settler, where it is always seen.
        let beside = game
            .wdisk(here, 1)
            .into_iter()
            .find(|p| {
                *p != here
                    && game
                        .map
                        .get(*p)
                        .is_some_and(|t| !game.rules.is_water(t) && game.rules.is_passable(t))
                    && game.unit_ids_at(*p).is_empty()
            })
            .expect("open ground beside the Settler");
        game.units.get_mut(&soldier).unwrap().pos = beside;
        rested(&mut game, settler);
        ai.advanced_settler_step(&mut game, 0, settler);
        game.turn += 1;
    }
    let lines = journal
        .since(0)
        .thoughts
        .iter()
        .map(|thought| thought.headline.clone())
        .collect();
    (ai.settler_turns_out(settler), lines)
}

#[test]
fn turns_spent_walking_to_shelter_count_on_the_walk_clock_only_with_the_gene() {
    let (off, off_lines) = shelter_walk_turns(93_208, false);
    assert!(
        off_lines
            .iter()
            .any(|line| line.contains("heads for shelter")),
        "the shelter branch took the turns; journal:\n{}",
        off_lines.join("\n")
    );
    assert_eq!(
        off, 0,
        "off, the branch returns before the clock and no turn out is counted"
    );
    let (on, on_lines) = shelter_walk_turns(93_208, true);
    assert!(
        on_lines
            .iter()
            .any(|line| line.contains("heads for shelter")),
        "the same branch took the turns with the gene"
    );
    assert_eq!(
        on, 2,
        "on, every stepped turn after the first counts as a turn out"
    );
}

// ── overdue-settler-founds-what-it-reaches ───────────────────────────────
//
// See `advanced/settler_walk_deadline.rs`: half again past its deadline a
// Settler holds one legal site within four tiles, with no value floor, and
// founds there.

#[test]
fn an_overdue_settler_holds_a_site_within_reach_only_with_the_gene() {
    let (mut game, settler) = walk_deadline_board(93_301);
    let overdue = AdvancedAi::overdue_settler_turns(&game);
    assert!(overdue > AdvancedAi::settler_walk_deadline_turns(&game));
    game.turn = overdue + 5;
    let mut ai = AdvancedAi::new();
    walk_out(&mut ai, &game, settler, overdue);
    rested(&mut game, settler);
    assert_eq!(
        ai.overdue_settler_step(&mut game, 0, settler),
        None,
        "off, the overdue step leaves the walk to the deadline and the search"
    );
    assert!(ai.overdue_settler_sites.is_empty());
    ai.enable_overdue_settler_founds_what_it_reaches();
    // One turn short of the overdue clock: nothing happens yet.
    walk_out(&mut ai, &game, settler, overdue - 1);
    rested(&mut game, settler);
    assert_eq!(ai.overdue_settler_step(&mut game, 0, settler), None);
    walk_out(&mut ai, &game, settler, overdue);
    let start = game.units[&settler].pos;
    let (site, _) = ai
        .overdue_settler_site(&game, 0, settler)
        .expect("a legal site lies within four tiles of open ground");
    assert!(game.wdist(start, site) <= OVERDUE_SETTLER_RADIUS);
    let cities = game.cities.len();
    rested(&mut game, settler);
    assert_eq!(
        ai.overdue_settler_step(&mut game, 0, settler),
        Some(true),
        "on, the overdue Settler founds or walks toward its held site"
    );
    if game.cities.len() == cities {
        assert_eq!(
            ai.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos),
            Some(site),
            "the site is held"
        );
        assert_eq!(ai.settler_targets.get(&settler), Some(&site));
        assert!(game.wdist(game.units[&settler].pos, site) < game.wdist(start, site));
        // The next turn keeps the same site rather than picking again.
        game.turn += 1;
        rested(&mut game, settler);
        ai.overdue_settler_step(&mut game, 0, settler);
        assert!(
            game.cities.len() > cities
                || ai.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos) == Some(site),
            "the held site survives the next turn until the city stands"
        );
    }
}

#[test]
fn the_held_turns_clock_makes_a_sheltered_walk_overdue_only_with_the_gene() {
    let (mut game, settler) = walk_deadline_board(93_305);
    let overdue = AdvancedAi::overdue_settler_turns(&game);
    // The walk began on turn one; the game is past the overdue clock, but the
    // Settler spent most of it in a city or afloat: three turns out on land.
    game.turn = overdue + 5;
    assert_eq!(
        AdvancedAi::new().overdue_settler_clock(&game, 1, 3),
        3,
        "off, the clock reads the turns out"
    );
    let mut old = AdvancedAi::new();
    old.enable_overdue_settler_founds_what_it_reaches();
    walk_out(&mut old, &game, settler, 3);
    rested(&mut game, settler);
    assert_eq!(
        old.overdue_settler_step(&mut game, 0, settler),
        None,
        "on the turns-out clock a sheltered walk is never overdue"
    );
    assert!(old.overdue_settler_sites.is_empty());
    let mut ai = AdvancedAi::new();
    ai.enable_overdue_clock_counts_the_held_turns();
    assert_eq!(ai.overdue_settler_clock(&game, 1, 3), overdue + 4);
    assert_eq!(
        ai.overdue_settler_clock(&game, game.turn, 3),
        3,
        "never less than the turns out"
    );
    // A walk that began inside the clock is left alone.
    ai.settler_walk_clock
        .insert(settler, (game.turn + 1 - overdue, game.turn, 3));
    rested(&mut game, settler);
    assert_eq!(ai.overdue_settler_step(&mut game, 0, settler), None);
    walk_out(&mut ai, &game, settler, 3);
    let start = game.units[&settler].pos;
    let (site, _) = ai
        .overdue_settler_site(&game, 0, settler)
        .expect("a legal site lies within four tiles of open ground");
    let cities = game.cities.len();
    rested(&mut game, settler);
    assert_eq!(
        ai.overdue_settler_step(&mut game, 0, settler),
        Some(true),
        "on, every turn since the walk began counts and the overdue step runs"
    );
    assert!(
        game.cities.len() > cities
            || (ai.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos) == Some(site)
                && game.wdist(game.units[&settler].pos, site) < game.wdist(start, site)),
        "the Settler founds or walks to the held site"
    );
}

#[test]
fn an_overdue_settler_steps_onto_an_adjacent_site_in_reach_and_founds() {
    let (mut game, settler) = walk_deadline_board(93_303);
    let overdue = AdvancedAi::overdue_settler_turns(&game);
    game.turn = overdue + 5;
    let mut ai = AdvancedAi::new();
    ai.enable_overdue_settler_founds_what_it_reaches();
    let (site, _) = ai
        .overdue_settler_site(&game, 0, settler)
        .expect("a legal site within reach");
    // Stand the Settler beside the site on ground it can leave with
    // movement to spare.
    let beside = game
        .wdisk(site, 1)
        .into_iter()
        .filter(|pos| *pos != site)
        .find(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.city_at(*pos).is_none()
                && game.unit_ids_at(*pos).is_empty()
                && {
                    let mut probe = game.clone();
                    probe.units.get_mut(&settler).unwrap().pos = *pos;
                    probe.units.get_mut(&settler).unwrap().moves_left = 2.0;
                    probe.can_move(settler, site) && probe.step_cost_for(settler, *pos, site) < 2.0
                }
        })
        .expect("open ground beside the site");
    game.units.get_mut(&settler).unwrap().pos = beside;
    assert!(
        !ai.settler_legal_among(&game, 0, settler, vec![site])
            .is_empty(),
        "the site is still legal from beside it"
    );
    // A barbarian two tiles off the site puts it in a raider's reach.
    let barb = game.barb_pid.expect("barbarian seat");
    let raider_at = game
        .wdisk(site, 2)
        .into_iter()
        .filter(|pos| game.wdist(*pos, site) == 2 && game.wdist(*pos, beside) >= 2)
        .find(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.city_at(*pos).is_none()
                && game.unit_ids_at(*pos).is_empty()
        })
        .expect("open ground two tiles off the site");
    game.spawn_test_unit("warrior", barb, raider_at);
    walk_out(&mut ai, &game, settler, overdue);
    ai.overdue_settler_sites.insert(settler, (site, game.turn));
    rested(&mut game, settler);
    assert_eq!(ai.overdue_settler_step(&mut game, 0, settler), Some(true));
    assert!(
        game.city_at(site)
            .is_some_and(|cid| game.cities[&cid].owner == 0),
        "the Settler stepped onto its adjacent site and founded it at once"
    );
    assert!(!game.units.contains_key(&settler));
    assert!(ai.overdue_settler_sites.is_empty());
}

#[test]
fn an_overdue_hold_is_released_at_its_limit_and_the_site_set_aside() {
    let (mut game, settler) = walk_deadline_board(93_303);
    let overdue = AdvancedAi::overdue_settler_turns(&game);
    game.turn = overdue + 40;
    let mut ai = AdvancedAi::new();
    ai.enable_overdue_settler_founds_what_it_reaches();
    let (site, _) = ai
        .overdue_settler_site(&game, 0, settler)
        .expect("a legal site within reach");
    let limit = game.standard_duration(OVERDUE_SETTLER_HOLD_STANDARD).max(1);
    ai.overdue_settler_sites
        .insert(settler, (site, game.turn - limit));
    walk_out(&mut ai, &game, settler, overdue);
    rested(&mut game, settler);
    ai.overdue_settler_step(&mut game, 0, settler);
    assert!(
        ai.settler_dead_sites
            .get(&settler)
            .is_some_and(|sites| sites.contains_key(&site)),
        "a site held to its limit is set aside for this Settler"
    );
    assert_ne!(
        ai.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos),
        Some(site),
        "another site is picked"
    );
}

#[test]
fn science_production_recovers_in_peace_without_war_economy() {
    let (mut game, city, home) = empire_with_a_capital(79_101);
    found_nearby_test_city(&mut game, 0, home);
    game.at_war.clear();
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.players[0].gold = 0.0;
    game.players[0].gold_per_turn = -18.0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.disable_war_economy();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: game.turn,
        rush: false,
    };
    let recovery = ai
        .base
        .economic_recovery_item(&game, 0, city, ai.counts(&game, 0).traders)
        .expect("two cities with Foreign Trade can add a recovery Trader");
    assert!(matches!(&recovery, Item::Unit { unit } if unit == "trader"));
    assert!(ai.live_war_economy_requires_recovery(&game, 0, &ai.counts(&game, 0)));
    ai.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(game.cities[&city].queue.first(), Some(&recovery));

    // Positive cash flow and a sufficient reserve both leave science free
    // to use the normal scorer, even with the war gene disabled.
    game.players[0].gold_per_turn = 1.0;
    assert!(!ai.live_war_economy_requires_recovery(&game, 0, &ai.counts(&game, 0)));
    game.players[0].gold_per_turn = -18.0;
    game.players[0].gold = 150.0;
    assert!(!ai.live_war_economy_requires_recovery(&game, 0, &ai.counts(&game, 0)));
}

fn envoy_dividend_board(city_count: usize) -> (Game, Vec<usize>) {
    let mut g = Game::new_full(2, 48, 30, 7_713, 250, 3, false);
    for _ in 0..city_count {
        let pos = *g
            .map
            .tiles
            .iter()
            .find(|(pos, tile)| {
                matches!(tile.terrain.as_str(), "plains" | "grassland")
                    && g.cities.values().all(|city| g.wdist(city.pos, **pos) > 3)
            })
            .unwrap()
            .0;
        let city = g.found_city_for(0, pos, None);
        install_ai_test_district(&mut g, city, "campus");
        g.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .extend(["library", "university"].into_iter().map(Name::new));
    }
    let states: Vec<_> = g
        .players
        .iter()
        .filter(|p| p.is_minor && !p.is_barbarian)
        .map(|p| p.id)
        .collect();
    for (minor, name) in states.iter().zip(["Hattusa", "Geneva", "Zanzibar"]) {
        g.players[*minor].civ = name.to_string();
        g.record_contact(0, *minor);
    }
    g.players[0].envoys.clear();
    g.players[0].envoys_free = 3;
    (g, states)
}

#[test]
fn envoy_dividends_price_ten_city_buildings_and_pillage() {
    let (mut g, states) = envoy_dividend_board(10);
    let options = g.envoy_investment_options(0, states[0]);
    assert_eq!(
        options
            .iter()
            .map(|(cost, count, y)| (*cost, *count, y.science))
            .collect::<Vec<_>>(),
        vec![(1, 1, 11.0), (3, 3, 31.0)]
    );
    let city = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(Name::new("university"));
    assert_eq!(g.envoy_investment_options(0, states[0])[1].2.science, 29.0);
}

#[test]
fn envoy_dividends_policy_packages_match_actual_placements() {
    for cards in [
        vec![],
        vec!["diplomatic_league"],
        vec!["containment"],
        vec!["diplomatic_league", "containment"],
    ] {
        let (mut g, states) = envoy_dividend_board(1);
        let minor = states[0];
        g.players[0].policies = cards.into_iter().map(Name::new).collect();
        g.players[0].government = Some("democracy".to_string());
        g.players[1].government = Some("communism".to_string());
        g.players[1].envoys = vec![(minor, 3)];
        g.players[0].envoys_free = 6;
        let options = g.envoy_investment_options(0, minor);
        for (cost, projected, _) in options {
            let mut actual = g.clone();
            for _ in 0..cost {
                actual
                    .apply(0, &Action::SendEnvoy { player: minor })
                    .unwrap();
            }
            assert_eq!(actual.envoys_at(0, minor), projected);
            assert_eq!(actual.players[0].envoys_free, 6 - cost);
        }
    }
}

/// Live Rome turn 33: a wounded finisher walks onto its victim's tile,
/// then a second visible cavalry unit removes it. A direct kill is not safety.
#[test]
fn immediate_kill_priority_rejects_a_poisoned_finish() {
    let (mut g, front, refuge, barbarian) =
        barbarian_front_board(91_633).expect("flat barbarian fixture");
    let target = g
        .nbrs(front)
        .into_iter()
        .find(|p| g.city_at(*p).is_none() && g.wdist(*p, refuge) > 1)
        .expect("open adjacent target");
    let counter_at = g
        .nbrs(target)
        .into_iter()
        .find(|p| *p != front && g.city_at(*p).is_none())
        .expect("adjacent counterattack");
    let ours = g.spawn_test_unit("warrior", 0, front);
    let victim = g.spawn_test_unit("scout", barbarian, target);
    let counter = g.spawn_test_unit("horseman", barbarian, counter_at);
    g.units.get_mut(&ours).unwrap().hp = 46;
    g.units.get_mut(&victim).unwrap().hp = 1;
    // Host exports exhausted enemies; they refresh before the reply.
    g.units.get_mut(&counter).unwrap().moves_left = 0.0;
    g.units.get_mut(&counter).unwrap().attacks_left = 0;
    let action = Action::Attack { unit: ours, target };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(barbarian),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    let mut after = g.speculative_clone();
    after.apply(0, &action).expect("legal finishing strike");
    assert!(!after.units.contains_key(&victim));
    assert!(
        after.units.contains_key(&ours),
        "survives the direct exchange"
    );
    assert_eq!(after.units[&ours].pos, target);
    assert!(
        !ai.finisher_survives_reach(&after, 0, ours),
        "remaining cavalry can kill the finisher"
    );
    assert!(ai.immediate_kill_value(&g, 0, &action, &plan).is_none());
    let mut tactical = g.speculative_clone();
    ai.advanced_military_step(&mut tactical, 0, ours, &plan);
    assert!(
        tactical.units.contains_key(&victim),
        "the ordinary military path must not reopen the rejected finish"
    );
    assert_eq!(ai.prioritize_immediate_kills(&mut g, 0, &plan), 0);
    assert!(g.units.contains_key(&victim));

    // Removing the second hostile makes the same blow a safe finish. The
    // killed victim must not remain in a cached attack envelope.
    g.remove_unit(counter);
    assert!(ai.immediate_kill_value(&g, 0, &action, &plan).is_some());
    assert_eq!(ai.prioritize_immediate_kills(&mut g, 0, &plan), 1);
    assert!(!g.units.contains_key(&victim));
}

fn remembered_shore_gun_fixture() -> (Game, AdvancedAi, u32, Pos) {
    let (mut g, front, refuge, barbarian) =
        barbarian_front_board(91_623).expect("barbarian fixture");
    let gun_at = far_side_of(&g, front, refuge).expect("shore opposite refuge");
    for tile in g.map.tiles.values_mut() {
        if tile.pos != refuge && tile.pos != gun_at {
            tile.terrain = crate::name!("coast");
        }
    }
    let ours = g.spawn_test_unit("galley", 0, front);
    g.units.get_mut(&ours).unwrap().hp = 31;
    let gun = g.spawn_test_unit("field_cannon", barbarian, gun_at);
    g.turn = 134;
    let mut ai = AdvancedAi::new();
    ai.enable_hostile_memory_3();
    ai.observe_turn_start_hostiles(&g, 0);
    assert!(
        ai.hostile_last_seen.contains_key(&(gun as i64)),
        "the gun must actually have been seen"
    );
    g.remove_unit(gun);
    g.turn = 136;
    (g, ai, ours, gun_at)
}

#[test]
fn a_never_seen_shore_gun_is_not_added_to_either_hostile_observation() {
    let (mut g, mut ai, ours, _) = remembered_shore_gun_fixture();
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            g.wdist(*pos, g.units[&ours].pos) > 7
                && g.cities.values().all(|city| g.wdist(*pos, city.pos) > 5)
        })
        .unwrap();
    let hidden = g.spawn_test_unit("field_cannon", g.barb_pid.unwrap(), far);
    assert!(!g.sees(&g.player_vision_frame(0), far));
    ai.live_formationless_settler_shadow = true;
    ai.observe_turn_start_hostiles(&g, 0);
    assert!(!ai.hostile_last_seen.contains_key(&(hidden as i64)));
    assert!(ai
        .turn_start_hostiles
        .iter()
        .all(|record| record.id != hidden));
}

#[test]
fn forgetting_unit_identity_discards_battle_recovery() {
    let mut ai = AdvancedAi::new();
    ai.battle_planner_recovering.insert(7);
    ai.forget_unit_memory();
    assert!(ai.battle_planner_recovering.is_empty());
}

#[test]
fn production_review_finishes_a_started_wonder_despite_a_better_score() {
    let (mut game, city) = strategic_wonder_fixture(6_404, "great_library");
    let pos = game.wonder_sites(city, "great_library")[0];
    let item = Item::Wonder {
        wonder: crate::name!("great_library"),
        pos,
    };
    game.apply(
        0,
        &Action::Produce {
            city,
            item: item.clone(),
        },
    )
    .unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    // A changed preference makes alternatives attractive without making the
    // existing wonder useless or impossible to complete.
    ai.base.w.p_wonder = 0.01;
    ai.preempt_margin = 1.000001;
    game.cities.get_mut(&city).unwrap().production = game.item_cost_for_city(0, city, &item) / 2.0;
    let counts = ai.counts_without_city_queue(&game, 0, city);
    let value = ai.production_value(&game, 0, city, &item, &plan, &counts);
    assert!(value > -1_000.0, "wonder must remain useful: {value}");
    let best_alternative = game
        .producible_items(0, city)
        .iter()
        .filter(|candidate| **candidate != item)
        .map(|candidate| ai.production_value(&game, 0, city, candidate, &plan, &counts))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        best_alternative > value * ai.preempt_margin,
        "fixture must offer a tempting switch: {best_alternative} vs {value}"
    );
    let other = game
        .player_city_ids(0)
        .into_iter()
        .find(|id| *id != city)
        .unwrap();
    let mut duplicate = game.clone();
    duplicate.cities.get_mut(&other).unwrap().queue = vec![item.clone()];
    assert!(
        ai.production_value(&duplicate, 0, city, &item, &plan, &counts) <= -9_999.0,
        "another city's duplicate wonder must still be rejected"
    );
    let mut threatened_plan = plan.clone();
    threatened_plan.threatened_city = Some(city);
    assert!(
        ai.production_value(&game, 0, city, &item, &threatened_plan, &counts) <= -9_999.0,
        "a threatened city must remain free to interrupt its wonder"
    );
    for _ in 0..3 {
        ai.advanced_production(&mut game, 0, &plan, false);
        assert_eq!(game.cities[&city].queue.first(), Some(&item));
        game.turn += 1;
    }
}

#[test]
fn production_review_finishes_invested_units_but_reviews_unstarted_units() {
    let (mut game, city) = strategic_wonder_fixture(6_404, "great_library");
    for pos in [(4, 5), (5, 4), (6, 4), (4, 4)] {
        game.spawn_test_unit("warrior", 0, pos);
    }
    let item = Item::Unit {
        unit: crate::name!("warrior"),
    };
    game.apply(
        0,
        &Action::Produce {
            city,
            item: item.clone(),
        },
    )
    .unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let mut unstarted = game.clone();
    ai.advanced_production(&mut unstarted, 0, &plan, false);
    assert_ne!(unstarted.cities[&city].queue.first(), Some(&item));
    game.cities.get_mut(&city).unwrap().production = 1.0;
    ai.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(game.cities[&city].queue.first(), Some(&item));
    game.cities.get_mut(&city).unwrap().production = 0.0;
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert("unit:warrior".into(), 1.0);
    ai.advanced_production(&mut game, 0, &plan, false);
    assert_eq!(game.cities[&city].queue.first(), Some(&item));
}

#[test]
fn city_bombardment_does_not_credit_damage_to_its_unharmed_garrison() {
    let mut game = Game::new_full(2, 24, 16, 71_009, 120, 0, false);
    let origin = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .map(|id| game.units[&id].pos)
        .unwrap();
    let city = game.found_city_for(1, origin, None);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    let staging = game
        .nbrs(origin)
        .into_iter()
        .find(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.city_at(*pos).is_none()
        })
        .unwrap();
    let attacker = game.spawn_test_unit("giant_death_robot", 0, staging);
    game.at_war.insert((0, 1));
    game.current = 0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(city),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
        rush: false,
    };
    let action = Action::Ranged {
        unit: attacker,
        target: origin,
    };
    // A depleted city still accepts ranged orders, but only melee can take it.
    game.cities.get_mut(&city).unwrap().hp = 0;
    game.cities.get_mut(&city).unwrap().wall_hp = 0;
    for kind in ["warrior", "catapult"] {
        let mut occupied = game.clone();
        let garrison = occupied.spawn_test_unit(kind, 1, origin);
        let (result, applied) =
            AdvancedAi::tactical_attack_result_in(&mut occupied, 0, attacker, &action, &plan);
        assert!(matches!(applied, AppliedAttack::Applied));
        assert_eq!(occupied.units[&garrison].hp, 100);
        assert_eq!(occupied.cities[&city].owner, 1);
        assert!(!result.eliminates_enemy_unit);
        assert_eq!(
            result.value,
            f64::NEG_INFINITY,
            "an unharmed {kind} is not bombardment progress"
        );
    }
    game.cities.get_mut(&city).unwrap().hp = 200;
    let mut progressing = game.clone();
    let garrison = progressing.spawn_test_unit("catapult", 1, origin);
    let result =
        AdvancedAi::tactical_attack_result_in(&mut progressing, 0, attacker, &action, &plan).0;
    assert!(progressing.cities[&city].hp < 200);
    assert_eq!(progressing.units[&garrison].hp, 100);
    assert_eq!(
        result.value,
        (200 - progressing.cities[&city].hp) as f64 + 35.0
    );

    // Ordinary ranged attacks stop at one HP; siege can remove that last HP.
    // Do not confuse that useful final siege shot with another empty volley.
    for (kind, remaining_hp) in [("archer", 1), ("catapult", 0)] {
        let mut last_hit = game.clone();
        last_hit.cities.get_mut(&city).unwrap().hp = 1;
        last_hit.remove_unit(attacker);
        let shooter = last_hit.spawn_test_unit(kind, 0, staging);
        let (result, applied) = AdvancedAi::tactical_attack_result_in(
            &mut last_hit,
            0,
            shooter,
            &Action::Ranged {
                unit: shooter,
                target: origin,
            },
            &plan,
        );
        assert!(matches!(applied, AppliedAttack::Applied));
        assert_eq!(last_hit.cities[&city].hp, remaining_hp);
        assert_eq!(result.value.is_finite(), remaining_hp == 0);
    }

    // Finishing with melee is still valuable, even though no HP remain.
    let mut captured = game.clone();
    captured.cities.get_mut(&city).unwrap().hp = 0;
    let result = AdvancedAi::tactical_attack_result_in(
        &mut captured,
        0,
        attacker,
        &Action::Attack {
            unit: attacker,
            target: origin,
        },
        &plan,
    )
    .0;
    assert_eq!(captured.cities[&city].owner, 0);
    assert!(result.value > 0.0);

    // Encampments have the same split: no further bombardment, but a useful
    // melee pillage even at zero HP.
    let mut encampment = game.clone();
    let district = crate::game::install_test_district(&mut encampment, city, "encampment");
    let approach = encampment
        .nbrs(district)
        .into_iter()
        .find(|pos| {
            encampment.map.get(*pos).is_some_and(|tile| {
                encampment.rules.is_passable(tile) && !encampment.rules.is_water(tile)
            }) && encampment.city_at(*pos).is_none()
                && encampment.unit_ids_at(*pos).is_empty()
        })
        .unwrap();
    encampment.relocate(attacker, approach);
    encampment.cities.get_mut(&city).unwrap().encampment_hp = 0;
    encampment.cities.get_mut(&city).unwrap().encampment_wall_hp = 0;
    let mut bombarded = encampment.clone();
    let (result, applied) = AdvancedAi::tactical_attack_result_in(
        &mut bombarded,
        0,
        attacker,
        &Action::Ranged {
            unit: attacker,
            target: district,
        },
        &plan,
    );
    assert!(matches!(applied, AppliedAttack::Applied));
    assert_eq!(result.value, f64::NEG_INFINITY);
    let result = AdvancedAi::tactical_attack_result_in(
        &mut encampment,
        0,
        attacker,
        &Action::Attack {
            unit: attacker,
            target: district,
        },
        &plan,
    )
    .0;
    assert!(encampment.cities[&city].encampment_pillaged);
    assert!(result.value > 0.0);

    // The actual picker must not let its target/focus bonuses revive the shot.
    let mut depleted = game.clone();
    depleted.cities.get_mut(&city).unwrap().hp = 0;
    depleted.remove_unit(attacker);
    let shooter = depleted.spawn_test_unit("catapult", 0, staging);
    depleted.spawn_test_unit("warrior", 1, origin);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.advanced_military_step(&mut depleted, 0, shooter, &plan);
    assert!(!depleted.log.iter().any(|(_, action)| {
        matches!(action, Action::Ranged { unit, target } if *unit == shooter && *target == origin)
    }), "the picker must save the shot rather than bombard a depleted city");
}

#[test]
fn assigned_culture_can_fund_more_than_two_bands_when_the_tour_is_usable() {
    let (mut game, capital) = great_person_housing_fixture(774_4068);
    game.players[0].civics.insert(crate::name!("cold_war"));
    game.players[0].faith = 5_000.0;
    let rival = game.player_city_ids(1)[0];
    let venue = install_ai_test_district(&mut game, rival, "theater_square");
    game.cities
        .get_mut(&rival)
        .unwrap()
        .buildings
        .push(crate::name!("broadcast_center"));
    let band = game.spawn_test_unit("rock_band", 0, venue);
    game.units
        .get_mut(&band)
        .unwrap()
        .promotions
        .insert(crate::name!("roadies"));
    let other = game.spawn_test_unit("rock_band", 0, game.cities[&rival].pos);
    game.units
        .get_mut(&other)
        .unwrap()
        .promotions
        .insert(crate::name!("roadies"));
    // Leave the purchasing city's civilian slot free.
    for unit in game.player_unit_ids(0) {
        if unit != band && unit != other {
            game.remove_unit(unit);
        }
    }
    let count = |g: &Game| {
        g.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "rock_band")
            .count()
    };
    assert_eq!(count(&game), 2);
    assert!(game.rock_concert_ai_value(0, band, venue).is_some());
    assert_eq!(game.route_distance(band, venue, 0), Some(0));
    let price = game
        .unit_purchase_cost(0, capital, "rock_band", "faith")
        .unwrap();
    let mut adaptive = game.clone();
    AdvancedAi::new().culture_spending(&mut adaptive, 0);
    assert_eq!(
        count(&adaptive),
        2,
        "an adaptive seat keeps its existing reserve"
    );
    let mut unavailable = game.clone();
    for uid in [band, other] {
        std::sync::Arc::make_mut(&mut unavailable.host_unit_facts).insert(
            uid,
            crate::game::HostUnitFacts {
                concert_plots: Some(Default::default()),
                ..Default::default()
            },
        );
    }
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.culture_spending(&mut unavailable, 0);
    assert_eq!(
        count(&unavailable),
        2,
        "host-denied venues must not grow an idle roster"
    );
    let mut poor = game.clone();
    poor.players[0].faith = price - 1.0;
    culture.culture_spending(&mut poor, 0);
    assert_eq!(
        count(&poor),
        2,
        "the normal affordability gate still applies"
    );
    culture.culture_spending(&mut game, 0);
    assert_eq!(
        count(&game),
        3,
        "a usable Culture tour may spend beyond the old two-band ceiling"
    );
    assert_eq!(game.players[0].faith, 5_000.0 - price);
}

#[test]
fn assigned_culture_keeps_faith_spending_during_a_counter_campaign() {
    let (mut game, _) = great_person_housing_fixture(774_4069);
    game.players[1].culture_lifetime = 100_000.0;
    game.players[0].tourism_lifetime = 0.0;
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.lane_culture_spending = false;
    let campaign = great_person_housing_plan(&game, GrandStrategy::Conquest);
    assert!(
        culture.culture_lane_spends(&game, 0, &campaign),
        "a temporary counter-campaign does not release an assigned Culture race"
    );
    let recovery = great_person_housing_plan(&game, GrandStrategy::Recovery);
    assert!(!culture.culture_lane_spends(&game, 0, &recovery));
}

/// `domination-ignores-city-states`: an assigned Domination seat's campaign
/// ranking leaves city-states out; off, and for any other lane, they stay
/// candidates exactly as before.
#[test]
fn domination_ignores_city_states_is_a_domination_only_opt_in() {
    let game = Game::new_full(2, 24, 16, 91_011, 250, 2, false);
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(
        !domination.domination_ignores_city_states,
        "the gene ships off"
    );
    assert!(!AdvancedAi::new().domination_ignores_city_states);
    assert!(
        domination.conquest_campaign_considers_city_states(&game),
        "off, a city-state stays a campaign candidate"
    );
    domination.enable_domination_ignores_city_states();
    assert!(
        !domination.conquest_campaign_considers_city_states(&game),
        "on, the Domination seat's ranking names no city-state"
    );
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_domination_ignores_city_states();
    assert!(
        science.conquest_campaign_considers_city_states(&game),
        "only the Domination lane drops them"
    );
    domination.disable_domination_ignores_city_states();
    assert!(domination.conquest_campaign_considers_city_states(&game));
    assert!(super::GENES
        .iter()
        .any(|gene| gene.tag == "domination-ignores-city-states" && gene.opt_in()));
}

/// `domination-specializes-earlier`: an assigned Domination lane leaves its
/// development half at 40% of the clock; off, and for any other lane, the
/// shared halfway clock stands.
#[test]
fn domination_specializes_earlier_moves_only_the_domination_clock() {
    let mut game = Game::new_full(2, 24, 16, 91_013, 250, 0, false);
    game.turn = 110;
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(
        !domination.domination_specializes_earlier,
        "the gene ships off"
    );
    let off = domination.phase_specialization_active(&game);
    domination.enable_domination_specializes_earlier();
    assert!(
        domination.phase_specialization_active(&game),
        "on, turn 110 of 250 is past 40%"
    );
    assert!(!off, "off, turn 110 of 250 is still the development half");
    game.turn = 90;
    assert!(
        !domination.phase_specialization_active(&game),
        "turn 90 is before 40%"
    );
    game.turn = 110;
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_domination_specializes_earlier();
    assert_eq!(
        science.phase_specialization_active(&game),
        AdvancedAi::targeting(VictoryTarget::Science).phase_specialization_active(&game),
        "only the Domination lane's clock moves"
    );
    let mut emperor = Game::new_full(2, 24, 16, 91_013, 250, 0, false);
    emperor.difficulty = "emperor".to_string();
    emperor.turn = 110;
    assert!(
        !domination.phase_specialization_active(&emperor),
        "above King the shared halfway clock stands"
    );
    assert!(super::GENES
        .iter()
        .any(|gene| gene.tag == "domination-specializes-earlier" && gene.opt_in()));
}

/// A Domination seat at war lends the delegated governor the strategic army
/// target. The governor's own floor is one body per city, which an empire of
/// four cities holding five soldiers reads as met — the live King seat held
/// 9-11 units for 7 cities through a two-front war on that reading.
#[test]
fn a_domination_war_lends_the_delegated_governor_its_army_target() {
    let (mut game, capital, _) = empire_with_a_capital(79_131);
    clear_barbarian_fixture(&mut game);
    for _ in 0..3 {
        found_test_city(&mut game, 0);
    }
    let cities = game.player_city_ids(0);
    assert_eq!(cities.len(), 4, "fixture: four cities");
    let home = game.cities[&capital].pos;
    for _ in 0..5 {
        game.spawn_test_unit("warrior", 0, home);
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let military_queued = |game: &Game| {
        game.player_city_ids(0).iter().any(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if game.rules.units[unit].class == "military"
            )
        })
    };
    let clear = |game: &mut Game| {
        for cid in game.player_city_ids(0) {
            game.cities.get_mut(&cid).unwrap().queue.clear();
        }
    };
    let configure = |ai: &mut AdvancedAi| {
        ai.base.book_pos = 4;
        ai.base.w.mil_per_city = 1.0;
        ai.disable_recon_replacement();
        ai.disable_naval_recon();
    };

    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    configure(&mut domination);
    assert_eq!(
        domination.domination_war_military_per_city(&game, 0, &plan),
        Some(2.0),
        "two bodies per city at parity"
    );
    clear(&mut game);
    domination.delegated_cities(&mut game, 0, &plan);
    assert!(
        military_queued(&game),
        "five soldiers for four cities is short of eight"
    );
    assert_eq!(
        domination.base.w.mil_per_city, 1.0,
        "the loan ends with the call"
    );
    assert_eq!(domination.base.lent_military_floor_base, None);

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    configure(&mut science);
    assert_eq!(
        science.domination_war_military_per_city(&game, 0, &plan),
        None
    );

    // At peace and off campaign the governor keeps its own floor.
    game.at_war.clear();
    let peace = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        ..plan.clone()
    };
    assert_eq!(
        domination.domination_war_military_per_city(&game, 0, &peace),
        None
    );
}

/// See `BasicAi::housing_bound_city_builds_its_granary`: through the
/// delegated governor a housing-bound capital starts its Granary under the
/// gene, and the plan's threatened city keeps the stock queue. The plan's
/// threatened city is lent for the call only.
#[test]
fn the_delegated_governor_builds_the_granary_but_not_in_the_threatened_city() {
    let (mut game, capital, _) = empire_with_a_capital(79_171);
    clear_barbarian_fixture(&mut game);
    game.at_war.clear();
    game.difficulty = "emperor".to_string();
    game.players[0].techs.insert(crate::name!("pottery"));
    game.players[0].gold = 500.0;
    game.players[0].gold_per_turn = 5.0;
    let housing = game.city_housing(&game.cities[&capital]);
    game.cities.get_mut(&capital).unwrap().pop = housing.floor() as i32;
    let granary = Some(Item::Building {
        building: crate::name!("granary"),
    });
    let run = |gene: bool, threatened: Option<u32>| {
        let mut game = game.clone();
        game.cities.get_mut(&capital).unwrap().queue.clear();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.base.book_pos = 4;
        if gene {
            ai.enable_housing_bound_city_builds_its_granary();
        }
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: threatened,
            desired_cities: 4,
            assessed_turn: game.turn,
            rush: false,
        };
        ai.delegated_cities(&mut game, 0, &plan);
        assert_eq!(
            ai.base.plan_threatened_city, None,
            "the lend ends with the call"
        );
        game.cities[&capital].queue.first().cloned()
    };
    let stock = run(false, None);
    assert_ne!(
        stock, granary,
        "the stock governor builds something else: {stock:?}"
    );
    assert_eq!(run(true, None), granary);
    assert_eq!(
        run(true, Some(capital)),
        run(false, Some(capital)),
        "threatened: stock"
    );
}

/// See `declaration-needs-production-parity`: while no city of ours is
/// threatened a Domination war lends the delegated governor one unit a city
/// under the gene, not two; the plan's threatened city, a Recovery plan and a
/// city hit within four turns keep the full target.
#[test]
fn an_unthreatened_war_lends_one_unit_a_city_under_the_parity_gene() {
    let (mut game, capital, _) = empire_with_a_capital(79_173);
    clear_barbarian_fixture(&mut game);
    for _ in 0..3 {
        found_test_city(&mut game, 0);
    }
    let home = game.cities[&capital].pos;
    for _ in 0..5 {
        game.spawn_test_unit("warrior", 0, home);
    }
    assert!(game.is_at_war(0, 1), "fixture: at war");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.book_pos = 4;
    ai.base.w.mil_per_city = 1.0;
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &plan),
        Some(2.0),
        "off: two a city"
    );
    ai.enable_declaration_needs_production_parity();
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &plan),
        Some(1.0),
        "unthreatened: one a city"
    );
    let threatened = StrategicPlan {
        threatened_city: Some(capital),
        ..plan.clone()
    };
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &threatened),
        Some(2.0),
        "the plan's threatened city"
    );
    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        ..plan.clone()
    };
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &recovery),
        Some(2.0),
        "Recovery"
    );
    game.turn = 50;
    game.cities.get_mut(&capital).unwrap().last_attacked = 48;
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &plan),
        Some(2.0),
        "a city hit two turns ago"
    );
    game.turn = 60;
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &plan),
        Some(1.0),
        "twelve turns ago"
    );
    game.at_war.clear();
    let peace = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        ..plan.clone()
    };
    assert_eq!(
        ai.domination_war_military_per_city(&game, 0, &peace),
        None,
        "peace keeps the governor's own floor"
    );
}

#[test]
fn housing_bound_city_builds_its_granary_is_a_native_opt_in_off_in_both_controllers() {
    super::test_support::opt_in_off_in_both_controllers(
        "housing-bound-city-builds-its-granary",
        |ai| {
            assert_eq!(
                ai.housing_bound_city_builds_its_granary,
                ai.base.housing_bound_city_builds_its_granary,
                "the controller and its delegated governor agree"
            );
            ai.housing_bound_city_builds_its_granary
        },
    );
}

/// A living major whose cities we have never seen is a holdout at zero for
/// `conversion-majority-alarm-2`, not skipped: skipped, the founder's
/// progress read 100 off our own converted cities alone (Indonesia, live
/// game 63, declared on at 0.74 times its power).
#[test]
fn an_unseen_major_is_an_unconverted_holdout() {
    let mut game = Game::new(3, 40, 26, 8_402, 250, 0);
    let faith = "Test Faith".to_string();
    // Player 1 founded the faith; player 0 is ours, fully converted.
    game.players[1].religion = Some(faith.clone());
    for x in [10, 14] {
        let city = game.found_city_for(0, (x, 10), None);
        game.cities
            .get_mut(&city)
            .unwrap()
            .pressure
            .insert(faith.clone(), 500.0);
    }
    game.found_city_for(1, (20, 10), None);
    // Player 2 is alive but owns no city on our board.
    for city in game.player_city_ids(2) {
        game.cities.remove(&city);
    }
    assert!(game.players[2].alive);
    assert!(game.player_city_ids(2).is_empty());
    let mut ai = AdvancedAi::new();
    ai.enable_conversion_majority_alarm_2();
    assert_eq!(ai.conversion_majority_pressure(&game, 1), 0);
}

#[test]
fn dialogue_never_declares_war_is_a_native_opt_in_off_in_both_controllers() {
    super::test_support::opt_in_off_in_both_controllers("dialogue-never-declares-war", |ai| {
        ai.dialogue_never_declares_war_enabled()
    });
}

// ── stalled-settler-takes-a-safe-site ────────────────────────────────────
//
// See `advanced/stalled_settler_site.rs`: a Settler past its walk allowance
// takes the best legal site within four tiles whose ground and first step
// are out of every visible hostile's reach.

use super::stalled_settler_site::{
    STALLED_SETTLER_RADIUS, STALLED_SETTLER_TILE_PRICE, STALLED_SETTLER_WALK_STANDARD,
};

fn stalled_allowance(game: &Game) -> u32 {
    game.standard_duration(STALLED_SETTLER_WALK_STANDARD).max(1)
}

/// A site in a visible hostile's reach — what the ordinary target kept
/// cycling to in game 355 — is never the stalled Settler's pick.
#[test]
fn a_stalled_settler_never_picks_a_site_in_a_hostiles_reach() {
    let (mut game, settler) = walk_deadline_board(93_403);
    let mut ai = AdvancedAi::new();
    ai.enable_stalled_settler_takes_a_safe_site();
    game.turn += 1;
    walk_out(&mut ai, &game, settler, stalled_allowance(&game) + 1);
    let (first, _) = ai
        .stalled_settler_site(&game, 0, settler)
        .expect("open ground has a legal site within four");
    // Raiders beside the first pick: it is now inside their reach.
    let barb = 1;
    game.players[barb].is_barbarian = true;
    game.barb_pid = Some(barb);
    let mut placed = 0;
    for pos in game.wdisk(first, 1) {
        if pos == first || placed >= 2 {
            continue;
        }
        let open = game
            .map
            .get(pos)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            && game.city_at(pos).is_none()
            && game.unit_ids_at(pos).is_empty();
        if open {
            game.spawn_test_unit("warrior", barb, pos);
            placed += 1;
        }
    }
    assert!(placed > 0, "room for a raider beside the site");
    let visible = ai.battlefront_visibility(&game, 0);
    let threatened =
        ai.settlement_tile_risk(&game, 0, Some(settler), first, &visible) > SETTLER_STEP_RISK_LIMIT;
    let again = ai.stalled_settler_site(&game, 0, settler);
    if threatened {
        assert_ne!(
            again.map(|(pos, _)| pos),
            Some(first),
            "a site in the raiders' reach is skipped"
        );
    }
    if let Some((pos, _)) = again {
        assert!(
            ai.settlement_tile_risk(&game, 0, Some(settler), pos, &visible)
                <= SETTLER_STEP_RISK_LIMIT,
            "every pick is under the step-risk limit"
        );
    }
}

/// `counter-out-of-reach-takes-the-weak`: a denial counter on a rival
/// stronger than us yields the campaign target when another major stands at
/// a third of our power or less; not when we out-power the counter rival,
/// and not without such a neighbour.
#[test]
fn an_out_of_reach_counter_yields_to_a_weak_neighbour_only_under_the_gene() {
    let mut g = Game::new_full(3, 40, 30, 403_134_147, 300, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
    }
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 700.0);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 880.0);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(2, 130.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.battlefront_observation = false;
    assert!(!ai.counter_out_of_reach(&g, 0, 1), "off");
    ai.enable_counter_out_of_reach_takes_the_weak();
    assert!(
        ai.counter_out_of_reach(&g, 0, 1),
        "weaker than the counter rival, a weak neighbour by"
    );
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 900.0);
    assert!(
        !ai.counter_out_of_reach(&g, 0, 1),
        "we out-power the counter rival"
    );
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 700.0);
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(2, 400.0);
    assert!(
        !ai.counter_out_of_reach(&g, 0, 1),
        "no neighbour at a third of our power"
    );
}

/// `falling-city-outranks-the-heal`: a recovering melee unit fit to fight
/// (50 hp or more) near a hostile city with no walls at 50 health or less
/// stays in the fight under the gene; not when the city still stands, nor
/// when the unit is under the rotation line, nor from far away.
#[test]
fn a_falling_city_calls_a_recovering_taker_only_under_the_gene() {
    let mut g = Game::new_full(2, 40, 30, 428_182_825, 300, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let settler = g
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let city = g.found_city_for(1, g.units[&settler].pos, None);
    let at = g.cities[&city].pos;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let near = g
        .wring(at, 3)
        .into_iter()
        .find(|pos| g.units_at(*pos).is_empty())
        .unwrap();
    let far = g
        .wring(at, 10)
        .into_iter()
        .find(|pos| g.units_at(*pos).is_empty())
        .unwrap();
    let taker = g.spawn_test_unit("warrior", 0, near);
    let distant = g.spawn_test_unit("warrior", 0, far);
    g.units.get_mut(&taker).unwrap().hp = 63;
    g.units.get_mut(&distant).unwrap().hp = 63;
    {
        let c = g.cities.get_mut(&city).unwrap();
        c.wall_hp = 0;
        c.hp = 1;
    }
    let mut ai = AdvancedAi::new();
    assert!(!ai.falling_city_calls(&g, 0, taker), "off");
    ai.enable_falling_city_outranks_the_heal();
    assert!(
        ai.falling_city_calls(&g, 0, taker),
        "a falling city three tiles out"
    );
    assert!(!ai.falling_city_calls(&g, 0, distant), "ten tiles out");
    g.units.get_mut(&taker).unwrap().hp = 40;
    assert!(
        !ai.falling_city_calls(&g, 0, taker),
        "under the rotation line"
    );
    g.units.get_mut(&taker).unwrap().hp = 63;
    g.cities.get_mut(&city).unwrap().hp = 150;
    assert!(
        !ai.falling_city_calls(&g, 0, taker),
        "the city still stands"
    );
}

// Policy controls for the native Bogotá 117f0 queue interruption.
// These exercise the public queue selector and its production claim.
fn native_campus_finish_fixture(building: &str) -> (Game, u32, AdvancedAi, Item, Item) {
    let (mut g, cid, _) = empire_with_a_capital(117_117);
    clear_barbarian_fixture(&mut g);
    g.players[0].techs.extend([
        crate::name!("writing"),
        crate::name!("masonry"),
        crate::name!("archery"),
        crate::name!("education"),
    ]);
    crate::game::install_test_district(&mut g, cid, "campus");
    let c = g.cities.get_mut(&cid).unwrap();
    c.buildings.push(crate::name!("walls"));
    c.wall_hp = 100;
    c.hp = CITY_MAX_HP;
    if building == "university" {
        c.buildings.push(crate::name!("library"));
    }
    let committed = Item::Building {
        building: Name::new(building),
    };
    assert!(
        g.can_produce(0, cid, &committed),
        "fixture Campus building is legal"
    );
    g.apply(
        0,
        &Action::Produce {
            city: cid,
            item: committed.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&cid).unwrap().production = 33.0;
    let mut ai = AdvancedAi::new();
    ai.enable_garrison_under_fire();
    ai.victory_planning = true;
    ai.victory_target = Some(VictoryTarget::Domination);
    let defence = ai
        .preemptive_major_war_defense_item(&g, 0, cid, Some(cid), true, false)
        .unwrap();
    assert!(
        matches!(&defence, Item::Unit { .. }),
        "fixture starts with completed walls"
    );
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(
        cid,
        [
            (
                Game::production_block_key(&committed),
                crate::game::HostMenuEntry {
                    cost: Some(45.0),
                    turns: Some(1.0),
                },
            ),
            (
                Game::production_block_key(&defence),
                crate::game::HostMenuEntry {
                    cost: Some(125.0),
                    turns: Some(6.0),
                },
            ),
        ]
        .into(),
    );
    assert!(
        !AdvancedAi::imminent_city_attack(&g, 0, cid, &g.player_vision_now(0)),
        "fixture has no immediate attacker"
    );
    (g, cid, ai, committed, defence)
}

#[test]
fn native_campus_finish_immediate_attacker_keeps_emergency_defense() {
    let (mut g, cid, ai, committed, _) = native_campus_finish_fixture("library");
    let center = g.cities[&cid].pos;
    let post = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| g.wdist(center, *p) == 1)
        .unwrap();
    let t = g.map.tiles.get_mut(&post).unwrap();
    t.terrain = crate::name!("plains");
    t.feature = None;
    t.hills = false;
    let attacker = g.spawn_test_unit("line_infantry", 1, post);
    // Native enemy movement readbacks can be zero after their last turn;
    // the established fresh-turn threat envelope must still see this attack.
    g.units.get_mut(&attacker).unwrap().moves_left = 0.0;
    assert!(AdvancedAi::imminent_city_attack(
        &g,
        0,
        cid,
        &g.player_vision_now(0)
    ));
    ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
    assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
}

#[test]
fn native_campus_finish_invalid_host_quotes_keep_emergency_defense() {
    for timing in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        for invalid_defender in [false, true] {
            let (mut g, cid, ai, committed, defence) = native_campus_finish_fixture("library");
            let invalid = if invalid_defender {
                &defence
            } else {
                &committed
            };
            std::sync::Arc::make_mut(&mut g.host_buildable)
                .get_mut(&cid)
                .unwrap()
                .get_mut(&Game::production_block_key(invalid))
                .unwrap()
                .turns = Some(timing);
            ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, Some(cid));
            assert_ne!(g.cities[&cid].queue.first(), Some(&committed));
        }
    }
}

mod recovery_before_amenities;

// `districts-price-the-improvement`. See `advanced/district_planning.rs`.

/// A planning capital with Writing and Currency and a Farm in its first ring.
/// The AI snapshots the bulldozable ground first (as `take_turn_inner` does),
/// then `district` is placed on the Farm with nothing invested.
fn district_on_a_farm(ai: &mut AdvancedAi, district: &str) -> (Game, u32, Pos) {
    let (mut game, city, center) = planning_capital();
    planning_claim_disk(&mut game, city, 3);
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].techs.insert(crate::name!("currency"));
    let farm = game.nbrs(center)[0];
    game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("farm"));
    ai.snapshot_bulldoze_sites(&game, 0);
    let item = Item::District {
        district: Name::new(district),
        pos: farm,
    };
    assert!(
        game.can_produce(0, city, &item),
        "the Farm is a legal Campus site"
    );
    game.apply(0, &crate::game::Action::Produce { city, item })
        .unwrap();
    assert_eq!(
        game.map.tiles[&farm].improvement, None,
        "placement bulldozes the Farm"
    );
    game.cities.get_mut(&city).unwrap().production = 0.0;
    (game, city, farm)
}

fn queued_district_site(game: &Game, city: u32) -> Option<Pos> {
    match game.cities[&city].queue.first() {
        Some(Item::District { pos, .. }) => Some(*pos),
        _ => None,
    }
}

#[test]
fn a_fresh_hub_on_a_farm_moves_to_clean_ground_under_the_gene() {
    // Off: no snapshot, nothing moves, the Farm stays bulldozed.
    let mut ai = AdvancedAi::new();
    let (mut game, city, farm) = district_on_a_farm(&mut ai, "commercial_hub");
    ai.resite_bulldozing_districts(&mut game, 0);
    assert_eq!(
        queued_district_site(&game, city),
        Some(farm),
        "off, nothing moves"
    );

    // On: the Campus moves to clean ground and the Farm comes back.
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let (mut game, city, farm) = district_on_a_farm(&mut ai, "commercial_hub");
    ai.resite_bulldozing_districts(&mut game, 0);
    let moved = queued_district_site(&game, city).expect("still a Commercial Hub");
    assert_ne!(moved, farm, "the Hub leaves the Farm");
    let tile = &game.map.tiles[&moved];
    assert!(
        tile.improvement.is_none() && tile.resource.is_none(),
        "onto clean ground"
    );
    let farm_tile = &game.map.tiles[&farm];
    assert_eq!(
        farm_tile.improvement,
        Some(crate::name!("farm")),
        "the Farm stands"
    );
    assert!(
        farm_tile.district_foundation.is_none(),
        "no stray foundation"
    );
}

#[test]
fn an_invested_hub_or_one_without_clean_ground_stays_put() {
    // Production already sunk into the site: the gene does not move it.
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let (mut game, city, farm) = district_on_a_farm(&mut ai, "commercial_hub");
    game.cities.get_mut(&city).unwrap().production = 12.0;
    ai.resite_bulldozing_districts(&mut game, 0);
    assert_eq!(queued_district_site(&game, city), Some(farm));

    // With no clean ground left — every other owned plot is improved — the
    // placement stands as it was.
    let (mut game, city, farm) = district_on_a_farm(&mut ai, "commercial_hub");
    let center = game.cities[&city].pos;
    let owned = game.cities[&city].owned_tiles.clone();
    for pos in owned {
        if pos != farm && pos != center {
            game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
        }
    }
    ai.resite_bulldozing_districts(&mut game, 0);
    assert_eq!(
        queued_district_site(&game, city),
        Some(farm),
        "no clean ground, no move"
    );
    assert!(
        game.map.tiles[&farm].district_foundation.is_some(),
        "the placement stands"
    );
}

#[test]
fn a_campus_or_industrial_zone_keeps_its_farm_site_under_the_gene() {
    // Their adjacency compounds with every building: the gene leaves them be.
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let (mut game, city, farm) = district_on_a_farm(&mut ai, "campus");
    ai.resite_bulldozing_districts(&mut game, 0);
    assert_eq!(
        queued_district_site(&game, city),
        Some(farm),
        "the Campus stays"
    );
}

fn native_worked_mill(district: Name) -> (Game, u32, Pos, Pos) {
    use std::sync::Arc;
    let (mut game, city, center) = planning_capital();
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].techs.insert(crate::name!("apprenticeship"));
    let mill = game.nbrs(center)[0];
    let spare = game.nbrs(center)[3];
    let tile = game.map.tiles.get_mut(&mill).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.hills = true;
    tile.feature = Some(crate::name!("forest"));
    tile.improvement = Some(crate::name!("lumber_mill"));
    game.map.tiles.get_mut(&spare).unwrap().coastal_lowland = 0;
    Arc::make_mut(&mut game.host_observed).extend([mill, spare]);
    Arc::make_mut(&mut game.observed_city_worked_tiles).insert(city, vec![mill]);
    Arc::make_mut(&mut game.host_district_plots)
        .entry(city)
        .or_default()
        .insert(district, [mill, spare].into_iter().collect());
    assert_eq!(
        game.district_yields(district, mill),
        game.district_yields(district, spare)
    );
    (game, city, mill, spare)
}

#[test]
fn a_native_worked_mill_tie_keeps_the_improvement_and_leaves_the_board_alone() {
    for district in [crate::name!("campus"), crate::name!("industrial_zone")] {
        let mut ai = AdvancedAi::new();
        let (game, city, mill, spare) = native_worked_mill(district);
        let choice =
            |ai: &AdvancedAi| ai.native_worked_improvement_site(&game, 0, city, district, mill);
        assert_eq!(choice(&ai), None);
        ai.enable_districts_price_the_improvement();
        assert_eq!(choice(&ai), Some(spare));
        assert!(game.cities[&city].queue.is_empty());
        assert_eq!(
            game.map.tiles[&mill].improvement,
            Some(crate::name!("lumber_mill"))
        );
        assert!(game.map.tiles[&spare].district_foundation.is_none());
    }
}

#[test]
fn a_native_worked_mill_needs_an_observed_dry_idle_offer_from_this_city() {
    use std::sync::Arc;
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let campus = crate::name!("campus");
    let (mut game, city, mill, spare) = native_worked_mill(campus);
    let choice = |g: &Game| ai.native_worked_improvement_site(g, 0, city, campus, mill);
    assert_eq!(choice(&game), Some(spare));
    game.map.tiles.get_mut(&spare).unwrap().coastal_lowland = 1;
    assert_eq!(choice(&game), None);
    game.map.tiles.get_mut(&spare).unwrap().coastal_lowland = 0;
    Arc::make_mut(&mut game.observed_city_worked_tiles).insert(city, vec![mill, spare]);
    assert_eq!(choice(&game), None);
    Arc::make_mut(&mut game.observed_city_worked_tiles).remove(&city);
    assert_eq!(choice(&game), None);
    Arc::make_mut(&mut game.observed_city_worked_tiles).insert(city, vec![mill]);
    Arc::make_mut(&mut game.host_observed).remove(&spare);
    assert_eq!(choice(&game), None);
    Arc::make_mut(&mut game.host_observed).insert(spare);
    Arc::make_mut(&mut game.host_district_plots).remove(&city);
    assert_eq!(choice(&game), None);
}

#[test]
fn a_native_worked_mill_never_costs_science_invested_work_or_planned_production() {
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let campus = crate::name!("campus");
    let (mut game, city, mill, _) = native_worked_mill(campus);
    let item = Item::District {
        district: campus,
        pos: mill,
    };
    let progress = Game::item_progress_key(&item);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(progress, 0.5);
    assert_eq!(
        ai.native_worked_improvement_site(&game, 0, city, campus, mill),
        None
    );
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .clear();
    let center = game.cities[&city].pos;
    assert_eq!(
        raise_mountains_beside(&mut game, mill, 3, |_, p| p != center),
        3
    );
    assert_eq!(
        ai.native_worked_improvement_site(&game, 0, city, campus, mill),
        None
    );

    let zone = crate::name!("industrial_zone");
    let (mut game, city, mill, spare) = native_worked_mill(zone);
    let aqueduct = game.nbrs(game.cities[&city].pos)[1];
    game.map
        .tiles
        .get_mut(&aqueduct)
        .unwrap()
        .district_foundation = Some(crate::world::DistrictFoundation {
        district: crate::name!("aqueduct"),
        cost: 36.0,
    });
    assert_eq!(
        game.district_yields(zone, mill),
        game.district_yields(zone, spare)
    );
    assert_eq!(
        ai.native_worked_improvement_site(&game, 0, city, zone, mill),
        None
    );
}

#[test]
fn a_native_worked_mill_tie_preserves_a_neighboring_campus_bonus() {
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let zone = crate::name!("industrial_zone");
    let (mut game, city, mill, spare) = native_worked_mill(zone);
    let campus = game.nbrs(game.cities[&city].pos)[1];
    game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
    // An existing Campus beside the center earns +1 from a second district.
    // Both Zone sites still pay the same Production.
    let center = game.cities[&city].pos;
    let other = game.nbrs(center)[4];
    game.map.tiles.get_mut(&other).unwrap().district = Some(crate::name!("commercial_hub"));
    assert_eq!(
        game.district_yields(zone, mill),
        game.district_yields(zone, spare)
    );
    assert_eq!(
        ai.native_worked_improvement_site(&game, 0, city, zone, mill),
        None
    );
}

// `districts-price-the-improvement`: the interim Great Nusantara guard. See
// `advanced/district_planning.rs` (`keeps_the_coast_credit`).

#[test]
fn an_indonesian_holy_site_never_trades_its_coast_pairs_in_a_resite() {
    let place = |civ: &str| {
        let mut ai = AdvancedAi::new();
        ai.enable_districts_price_the_improvement();
        let (mut game, city, center) = planning_capital();
        game.players[0].civ = civ.to_string();
        planning_claim_disk(&mut game, city, 3);
        game.players[0].techs.insert(crate::name!("astrology"));
        let farm = game.nbrs(center)[0];
        // Two Coast tiles on opposite sides of the Farm: one Nusantara pair
        // here, and no other plot touches both.
        let sides: Vec<Pos> = game
            .nbrs(farm)
            .into_iter()
            .filter(|p| *p != center)
            .collect();
        let (a, b) = (sides[0], sides[2]);
        for p in [a, b] {
            let tile = game.map.tiles.get_mut(&p).unwrap();
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        game.map.tiles.get_mut(&farm).unwrap().improvement = Some(crate::name!("farm"));
        ai.snapshot_bulldoze_sites(&game, 0);
        let item = Item::District {
            district: crate::name!("holy_site"),
            pos: farm,
        };
        assert!(game.can_produce(0, city, &item), "the Farm is a legal site");
        game.apply(0, &crate::game::Action::Produce { city, item })
            .unwrap();
        game.cities.get_mut(&city).unwrap().production = 0.0;
        ai.resite_bulldozing_districts(&mut game, 0);
        let site = queued_district_site(&game, city).expect("still a Holy Site");
        (game, farm, site)
    };
    let (game, farm, site) = place("Indonesia");
    assert!(
        AdvancedAi::coast_pairs(&game, farm) >= 1,
        "the fixture's Farm holds a pair"
    );
    assert!(
        AdvancedAi::coast_pairs(&game, site) >= AdvancedAi::coast_pairs(&game, farm),
        "Indonesia never leaves its Coast pair behind: {farm:?} -> {site:?}"
    );
    // Any other civilization takes the clean plot as before.
    let (_, farm, site) = place("America");
    assert_ne!(
        site, farm,
        "off Indonesia the Holy Site moves to clean ground"
    );
}

/// Hotseat `rhai5-match-20261217T100113Z`: HolyRoller aimed its campaign at
/// Germany, another CIVVIS seat of the table, from turn 55 and declared on
/// turn 106. A seat the board marks as a fellow seat is no campaign target at
/// peace; a war already running stays actionable, and a board with no mark
/// (every single-player game) reads as before.
#[test]
fn a_fellow_seat_is_never_a_campaign_target() {
    let mut game = Game::new_full(3, 30, 18, 7_112, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.turn = 200;
    for other in 1..3 {
        game.record_contact(0, other);
    }
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(ai.campaign_target_legal(&game, 0, 1));
    assert!(ai.campaign_target_legal(&game, 0, 2));

    std::sync::Arc::make_mut(&mut game.observed_fellow_seats).insert(1);
    assert!(!ai.campaign_target_legal(&game, 0, 1));
    assert!(
        ai.campaign_target_legal(&game, 0, 2),
        "an AI rival still is"
    );
    assert_ne!(ai.assess(&game, 0).target_player, Some(1));

    // The fellow seat's own campaign never aims back at us.
    game.current = 1;
    assert!(!ai.campaign_target_legal(&game, 1, 0));
    assert_ne!(ai.assess(&game, 1).target_player, Some(0));
    game.current = 0;

    game.at_war.insert((0, 1));
    assert!(
        ai.campaign_target_legal(&game, 0, 1),
        "a war already running stays actionable, so the seat fights back"
    );
    game.at_war.clear();

    std::sync::Arc::make_mut(&mut game.observed_fellow_seats).clear();
    assert!(ai.campaign_target_legal(&game, 0, 1));
}

/// From Strike onward the surge owns the grand strategy, exactly as an
/// appointed timed war does — and deliberately not before, because three
/// technologies of Conquest posture would pay for the wing with the economy
/// that has to build it.
#[test]
fn the_surge_takes_the_strategy_only_once_it_is_ready_to_launch() {
    let (mut game, _, _) = air_surge_fixture(941_109);
    air_surge_arm(&mut game);
    let mut ai = air_surge_ai();
    ai.maintain_air_surge(&game, 0);
    let surge = ai.air_surge_plan.clone().expect("an appointed surge");

    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    ai.apply_air_surge_to_strategy(&game, 0, &mut plan);
    assert_eq!(
        plan.strategy,
        GrandStrategy::Science,
        "the buildout leaves the economy its own plan"
    );

    ai.air_surge_plan.as_mut().expect("live surge").phase = air_surge::AirSurgePhase::Strike;
    ai.apply_air_surge_to_strategy(&game, 0, &mut plan);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(plan.target_player, Some(surge.target_player));
    assert_eq!(plan.target_city, Some(surge.objective_city));

    // A home emergency still outranks the appointment.
    let mut recovering = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        ..plan.clone()
    };
    recovering.target_player = None;
    ai.apply_air_surge_to_strategy(&game, 0, &mut recovering);
    assert_eq!(recovering.strategy, GrandStrategy::Recovery);
    assert_eq!(recovering.target_player, None);
}

/// The metal is revealed one technology before the Bomber, so the appointment
/// cannot price it up front. It waits a bounded number of turns and then gives
/// the wing up rather than holding the empire's research and queues forever.
#[test]
fn the_surge_stands_down_when_no_aluminium_arrives() {
    let (mut game, _, _) = air_surge_fixture(941_107);
    game.players[0]
        .techs
        .insert(Name::new(air_surge::AIR_SURGE_GOAL_TECH));
    game.players[0].techs.insert(crate::name!("flight"));
    game.players[0].techs.insert(crate::name!("radio"));
    let mut ai = air_surge_ai();
    ai.maintain_air_surge(&game, 0);
    assert!(
        ai.air_surge_active(),
        "the surge appoints without the metal"
    );

    // Inside the grace period it holds: a Builder is still walking to the
    // deposit `radio` revealed.
    let breakthrough = game.turn;
    ai.air_surge_plan.as_mut().expect("live surge").tech_turn = Some(breakthrough);
    game.turn = breakthrough + game.standard_duration(air_surge::AIR_SURGE_ALUMINUM_GRACE) - 1;
    ai.maintain_air_surge(&game, 0);
    assert!(ai.air_surge_active());

    game.turn = breakthrough + game.standard_duration(air_surge::AIR_SURGE_ALUMINUM_GRACE);
    ai.maintain_air_surge(&game, 0);
    assert!(
        !ai.air_surge_active(),
        "a wing with no metal is not a surge"
    );
    assert_eq!(
        ai.air_surge_census.aborts.get("no Aluminum for the wing"),
        Some(&1)
    );

    // ⚠ And it stays down. The lifecycle ends by appointing whenever none is
    // live, so without the cooldown this stand-down is undone by the call that
    // recorded it and re-recorded every turn afterwards.
    ai.maintain_air_surge(&game, 0);
    assert!(!ai.air_surge_active());
    assert_eq!(
        ai.air_surge_census.aborts.get("no Aluminum for the wing"),
        Some(&1),
        "one situation is one stand-down"
    );
    game.turn += game.standard_duration(air_surge::AIR_SURGE_ABORT_COOLDOWN);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 400.0);
    ai.maintain_air_surge(&game, 0);
    assert!(
        ai.air_surge_active(),
        "the cooldown expires and the metal has arrived"
    );
}

/// ★★★★ The gate that matters. The seat reaches its closest approach to
/// Advanced Flight at turn 258 of 300 with 79 turns of research still to pay
/// (`air_surge_census_at_deployment_scale`, seed 941200). A gate on the
/// technology count alone would appoint that: a beeline that spends the last
/// forty turns researching a unit it can never build.
#[test]
fn a_chain_that_cannot_finish_in_time_is_never_appointed() {
    let (mut game, _, _) = air_surge_fixture(941_114);
    let ai = air_surge_ai();
    assert!(ai.air_surge_affordable(&game, 0));
    assert!(ai.air_surge_open(&game, 0));

    let (research, production) = ai.air_surge_launch_estimate(&game, 0);
    assert!(research > 0 && production > 0, "both halves are priced");

    // Move the end of the game inside the estimate and the appointment goes
    // away, while every other condition is untouched.
    game.max_turns = game.turn + research + production;
    assert!(!ai.air_surge_affordable(&game, 0));
    assert!(!ai.air_surge_open(&game, 0));
    assert!(
        AdvancedAi::air_surge_missing_techs(&game, 0) <= air_surge::AIR_SURGE_TECH_HORIZON,
        "the technology gate still says yes; only the clock says no"
    );

    // A richer empire researches and builds the same chain sooner, so the same
    // clock admits it.
    game.max_turns = game.turn + research + production + game.standard_duration(60);
    assert!(ai.air_surge_affordable(&game, 0));
}
