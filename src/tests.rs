use crate::game::{Action, Game, GameOptions};
use crate::hex;
use crate::name::Name;
use crate::rules::Rules;
use std::cell::OnceCell;
use std::collections::BTreeSet;

thread_local! {
    static PRINCE_HUMAN_ZERO: OnceCell<Game> = const { OnceCell::new() };
    static DEITY_HUMAN_ZERO: OnceCell<Game> = const { OnceCell::new() };
    static PRINCE_AI_ONLY: OnceCell<Game> = const { OnceCell::new() };
}

fn options(difficulty: &str, speed: &str, human_seats: &[usize]) -> GameOptions {
    GameOptions {
        difficulty: difficulty.to_string(),
        speed: speed.to_string(),
        human_seats: human_seats.iter().copied().collect::<BTreeSet<_>>(),
        barbarians: false,
        ..GameOptions::new(2, 20, 14, 7, 40, 0)
    }
}

fn prince_human_zero_game() -> Game {
    PRINCE_HUMAN_ZERO.with(|cell| {
        cell.get_or_init(|| Game::new_with(options("prince", "standard", &[0])))
            .clone()
    })
}

fn deity_human_zero_game() -> Game {
    DEITY_HUMAN_ZERO.with(|cell| {
        cell.get_or_init(|| Game::new_with(options("deity", "standard", &[0])))
            .clone()
    })
}

/// Move a unit by id via save-edit (occ indexes rebuild on load).
fn prince_ai_only_game() -> Game {
    PRINCE_AI_ONLY.with(|cell| {
        cell.get_or_init(|| Game::new_with(options("prince", "standard", &[])))
            .clone()
    })
}

fn teleport(g: &Game, uid: u32, to: crate::Pos) -> Game {
    let mut v = serde_json::to_value(g).unwrap();
    for u in v["units"].as_array_mut().unwrap() {
        if u["id"] == serde_json::json!(uid) {
            u["pos"] = serde_json::json!([to.0, to.1]);
        }
    }
    serde_json::from_value(v).unwrap()
}

/// Add a fresh unit of `kind` at `pos` for player 0 via save-edit.
fn conjure(g: &Game, kind: &str, pos: crate::Pos) -> (Game, u32) {
    let mut v = serde_json::to_value(g).unwrap();
    let id = v["next_id"].as_u64().unwrap() as u32;
    v["next_id"] = serde_json::json!(id + 1);
    v["units"].as_array_mut().unwrap().push(serde_json::json!({
        "id": id, "type": kind, "owner": 0, "pos": [pos.0, pos.1],
        "hp": 100, "moves_left": 2.0, "charges": 0,
    }));
    (serde_json::from_value(v).unwrap(), id)
}

/// And the rung reaches the field. A Deity city-state stands behind
/// completed Ancient Walls that an attacker has to shoot through; an
/// Emperor one stands behind nothing.
#[test]
fn a_high_difficulty_city_state_opens_behind_walls_that_fight() {
    let walls = crate::name!("walls");
    let game = |difficulty: &str| {
        Game::new_with(GameOptions {
            difficulty: difficulty.to_string(),
            barbarians: false,
            ..GameOptions::new(2, 40, 26, 4_171, 200, 3)
        })
    };
    for (difficulty, walled) in [("emperor", false), ("immortal", true), ("deity", true)] {
        let g = game(difficulty);
        let minors: Vec<usize> = (0..g.players.len())
            .filter(|pid| g.players[*pid].is_minor && !g.players[*pid].is_free_city)
            .collect();
        assert!(!minors.is_empty(), "{difficulty} seated no city-state");
        for pid in minors {
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                assert_eq!(
                    city.buildings.contains(&walls),
                    walled,
                    "{difficulty}: the building itself"
                );
                // Not merely recorded. The wall pool is filled from the
                // building's own `outer_defense`, so there is a wall to
                // shoot at rather than a note saying there is one.
                let pool = if walled { 100 } else { 0 };
                assert_eq!(g.city_max_wall_hp(city), pool, "{difficulty}: wall pool");
                assert_eq!(city.wall_hp, pool, "{difficulty}: standing wall");
                // And it fights: Civ 6 gives a city +3 Combat Strength per
                // standing wall tier, which is exactly what taking the
                // walls back out of this city costs it.
                let mut razed = g.clone();
                let breached = razed.cities.get_mut(&cid).unwrap();
                breached.buildings.retain(|building| *building != walls);
                breached.wall_hp = 0;
                assert_eq!(
                    g.city_strength(cid) - razed.city_strength(cid),
                    if walled { 3.0 } else { 0.0 },
                    "{difficulty}: defence"
                );
            }
        }
    }
    // Majors are untouched at every rung, so a Deity capital is founded
    // as bare as a Prince's.
    for difficulty in ["prince", "deity"] {
        let mut g = game(difficulty);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        let cid = g.found_city_for(0, pos, None);
        assert!(
            !g.cities[&cid].buildings.contains(&walls),
            "{difficulty}: a major capital"
        );
    }
}

/// A difficulty bonus reaches the yields a city actually reports, and the
/// strength an opponent actually has to fight through.
#[test]
fn handicaps_reach_city_yields_and_unit_strength() {
    let mut deity = deity_human_zero_game();
    let mut prince = prince_human_zero_game();
    for game in [&mut deity, &mut prince] {
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| game.units[uid].kind == "settler")
                .unwrap();
            let pos = game.units[&settler].pos;
            game.found_city_for(pid, pos, None);
        }
    }
    let ai_city = |g: &Game| {
        let cid = g.player_city_ids(1)[0];
        g.city_yields(cid)
    };
    let (boosted, one_step) = (ai_city(&deity), ai_city(&prince));
    prince.human_seats.insert(1);
    let stock = ai_city(&prince);
    assert!((one_step.production - stock.production * 1.2).abs() < 1e-6);
    assert!((boosted.production - stock.production * 2.0).abs() < 1e-6);
    assert!((boosted.science - stock.science * 1.4).abs() < 1e-6);
    assert_eq!(boosted.food, stock.food, "growth stays honest");
    let warrior = |g: &Game, pid: usize| {
        let uid = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "warrior")
            .unwrap();
        g.unit_strength(&g.units[&uid], false)
    };
    assert_eq!(warrior(&deity, 1) - warrior(&prince, 1), 4.0);
    assert_eq!(warrior(&deity, 0), warrior(&prince, 0));
}

/// A civilization's event stream records what happened to it, is visible
/// only to it, and reaches the observation an agent or the GUI reads.
#[test]
fn the_event_stream_records_what_happened_to_each_civilization() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(2, 20, 14, 11, 60, 0)
    });
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let pos = g.units[&settler].pos;
    g.found_city_for(0, pos, Some("Testopolis".to_string()));
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

    let mine = g.events_for(0);
    assert!(mine
        .iter()
        .any(|e| e.category == "Cities" && e.text.contains("Testopolis") && e.pos == Some(pos)));
    let (aggressor, defender) = (g.players[0].civ.clone(), g.players[1].civ.clone());
    let declaration = format!("{aggressor} declared war on {defender}");
    assert!(mine
        .iter()
        .any(|e| e.category == "War" && e.text == declaration));
    // The other side hears about the war, and about nothing else of ours.
    let theirs = g.events_for(1);
    assert!(theirs
        .iter()
        .any(|e| e.category == "War" && e.text == declaration));
    assert!(g.chronicle.events.iter().all(|event| {
        !event
            .text
            .split(|character: char| !character.is_alphabetic())
            .any(|word| word.eq_ignore_ascii_case("you") || word.eq_ignore_ascii_case("your"))
    }));
    assert!(!theirs.iter().any(|e| e.text.contains("Testopolis")));

    let observed = crate::obs::observation(&g, 0);
    let events = observed["events"].as_array().unwrap();
    assert!(events
        .iter()
        .any(|e| e["text"].as_str().unwrap().contains("Testopolis")));
    // Events are part of the game state, so they survive a save.
    let restored: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(restored.events_for(0).len(), mine.len());
}

/// Civ 6's limit on changing governments: a form never run before is
/// adopted freely, a return to one already run costs two turns of
/// Anarchy — no government, no policy slots, and no Science, Culture,
/// Gold or Faith until the new one takes power.
#[test]
fn returning_to_a_former_government_costs_anarchy() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 9, 60, 0)
    });
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));

    // First adoptions are free: the government takes power at once.
    for government in ["chiefdom", "autocracy"] {
        g.open_government(0);
        g.apply(
            0,
            &Action::Government {
                government: Name::new(government),
            },
        )
        .unwrap();
        assert_eq!(g.players[0].government.as_deref(), Some(government));
        assert!(!g.in_anarchy(0));
    }
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: crate::name!("urban_planning"),
        },
    )
    .unwrap();
    assert!(g.has_policy(0, "urban_planning"));

    // Going back to Chiefdom is a return, so the empire falls apart for
    // two turns first.
    g.open_government(0);
    g.apply(
        0,
        &Action::Government {
            government: crate::name!("chiefdom"),
        },
    )
    .unwrap();
    assert!(g.in_anarchy(0));
    assert_eq!(
        g.players[0].anarchy_turns,
        crate::game::GOVERNMENT_BASE_ANARCHY_TURNS
    );
    assert!(g.players[0].government.is_none());
    let slots = g.gov_slots(0);
    assert_eq!(
        slots.military + slots.economic + slots.diplomatic + slots.wildcard,
        0
    );
    // The card is still in hand but out of its slot, so it does nothing.
    assert!(!g.has_policy(0, "urban_planning"));
    assert_eq!(g.policy_effect(0, "production_flat"), 0.0);
    // No second change until the Anarchy is served.
    assert!(g
        .apply(
            0,
            &Action::Government {
                government: crate::name!("autocracy"),
            },
        )
        .is_err());
    assert!(!g
        .legal_actions(0)
        .iter()
        .any(|action| matches!(action, Action::Government { .. })));

    // A turn of Anarchy earns the empire nothing.
    let (gold, science) = (g.players[0].gold, g.players[0].research_progress);
    let culture = g.players[0].civic_progress;
    let faith = g.players[0].faith;
    let world_turn = g.players.iter().filter(|player| player.alive).count() + 1;
    for _ in 0..world_turn {
        let current = g.current;
        let _ = g.apply(current, &Action::EndTurn);
    }
    assert!(g.in_anarchy(0));
    assert!(g.players[0].gold <= gold, "gold accrued during Anarchy");
    assert_eq!(g.players[0].research_progress, science);
    assert_eq!(g.players[0].civic_progress, culture);
    assert_eq!(g.players[0].faith, faith);

    // The waiting government takes power on the second turn.
    for _ in 0..world_turn {
        let current = g.current;
        let _ = g.apply(current, &Action::EndTurn);
    }
    assert!(!g.in_anarchy(0));
    assert_eq!(g.players[0].government.as_deref(), Some("chiefdom"));
    assert!(g.has_policy(0, "urban_planning"));
    assert!(g
        .events_for(0)
        .iter()
        .any(|event| event.text.contains("Anarchy")));
}

/// A comparative agenda weighs a rival against the rest of the world:
/// Trajan thinks well of a sprawling empire and poorly of a small one.
#[test]
fn a_comparative_agenda_scores_rivals_against_the_world() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(3, 26, 18, 21, 60, 0)
    });
    assert_eq!(g.players[0].civ, "Rome");
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    // Give seat 1 a second city; seat 2 keeps one. Trajan should now
    // prefer the larger realm to the smaller.
    let spare = g.map.tiles.keys().copied().find(|pos| {
        g.map.tiles[pos].owner_city.is_none()
            && !g.rules.is_water(&g.map.tiles[pos])
            && g.cities.values().all(|c| g.wdist(*pos, c.pos) > 4)
    });
    g.found_city_for(1, spare.expect("an empty tile"), None);
    let big = g.agenda_opinion(0, 1);
    let small = g.agenda_opinion(0, 2);
    assert!(big > small, "Trajan preferred {small} to {big}");
    assert!(big > 0.0 && small < 0.0);
    assert!((-30.0..=30.0).contains(&big));
    // A leader has no opinion of themselves, of minors, or of barbarians.
    assert_eq!(g.agenda_opinion(0, 0), 0.0);
}

/// A relational agenda ignores the rest of the world: Tomyris judges a
/// rival by their conduct towards her and their reputation elsewhere.
#[test]
fn a_relational_agenda_scores_conduct_not_size() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(8, 44, 26, 31, 60, 0)
    });
    let tomyris = g
        .players
        .iter()
        .position(|player| player.civ == "Scythia")
        .expect("Scythia is one of the eight");
    // Seat 0 opens the game, and declaring war is only legal on your own
    // turn, so the aggressor has to be the seat holding it.
    let treacherous = g.current;
    assert_ne!(treacherous, tomyris);
    let honest = (0..8)
        .find(|pid| *pid != tomyris && *pid != treacherous)
        .unwrap();
    assert_eq!(g.agenda_opinion(tomyris, honest), 0.0, "no reason to judge");
    // Declaring war piles grievances on the aggressor, which is exactly
    // the reputation her agenda punishes.
    g.record_contact(treacherous, honest);
    g.apply(treacherous, &Action::DeclareWar { player: honest })
        .unwrap();
    assert!(
        g.agenda_opinion(tomyris, treacherous) < -10.0,
        "Tomyris shrugged at a surprise war"
    );
    assert_eq!(g.agenda_opinion(tomyris, honest), 0.0);
}

/// Stances reach the players through the event stream, once each, when
/// they change — and reach the observation an agent reads.
#[test]
fn agenda_stances_are_announced_when_they_change() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(8, 44, 26, 32, 60, 0)
    });
    let tomyris = g
        .players
        .iter()
        .position(|player| player.civ == "Scythia")
        .unwrap();
    let (a, b) = (
        (0..8).find(|pid| *pid != tomyris).unwrap(),
        (0..8).filter(|pid| *pid != tomyris).nth(1).unwrap(),
    );
    // An agenda is public knowledge once you have met its leader, so the
    // three seats this test reads across have to have met.
    g.record_contact(a, b);
    g.record_contact(a, tomyris);
    g.record_contact(b, tomyris);
    g.apply(a, &Action::DeclareWar { player: b }).unwrap();
    // Run a full world turn so the upkeep pass sees the new stance.
    let world_turn = g.players.iter().filter(|player| player.alive).count() + 1;
    for _ in 0..world_turn {
        let current = g.current;
        let _ = g.apply(current, &Action::EndTurn);
    }
    let disapproval: Vec<&str> = g
        .events_for(a)
        .iter()
        .filter(|event| event.category == "Diplomacy")
        .map(|event| event.text.as_str())
        .collect();
    assert!(
        disapproval
            .iter()
            .any(|text| { text.contains(&format!("Scythia disapproves of {}", g.players[a].civ)) }),
        "no disapproval reached the aggressor: {disapproval:?}"
    );
    // Repeating the pass says nothing new.
    let before = g.events_for(a).len();
    for _ in 0..world_turn {
        let current = g.current;
        let _ = g.apply(current, &Action::EndTurn);
    }
    let repeats = g
        .events_for(a)
        .iter()
        .filter(|event| {
            event
                .text
                .contains(&format!("Scythia disapproves of {}", g.players[a].civ))
        })
        .count();
    assert_eq!(repeats, 1, "a settled stance was announced twice");
    assert!(g.events_for(a).len() >= before);

    let observed = crate::obs::observation(&g, a);
    let seats = observed["players"].as_array().unwrap();
    let scythia = seats
        .iter()
        .find(|seat| seat["civ"] == "Scythia")
        .expect("Scythia is visible in the ribbon");
    assert_eq!(scythia["agenda"]["name"], "Backstab Averse");
    assert!(scythia["opinion_of_me"].as_f64().unwrap() < 0.0);
}

/// A leader nobody has met yet says nothing, and one whose disapproval ends
/// has not "cooled": the line says which opinion is over.
#[test]
fn an_agenda_speaks_to_those_it_has_met_and_says_which_opinion_ended() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(4, 44, 26, 32, 60, 0)
    });
    let views = |g: &Game| -> Vec<String> {
        (0..4)
            .flat_map(|pid| g.events_for(pid))
            .filter(|event| event.text.contains("approves of"))
            .map(|event| event.text.clone())
            .collect()
    };
    let world_turn = |g: &mut Game| {
        for pid in 0..4 {
            g.players[pid].met.clear();
        }
        for _ in 0..5 {
            let current = g.current;
            let _ = g.apply(current, &Action::EndTurn);
        }
    };
    world_turn(&mut g);
    assert_eq!(views(&g), Vec::<String>::new(), "nobody has met anybody");

    for (observer, subject) in [(0, 1), (0, 2), (1, 2), (0, 3), (1, 3), (2, 3)] {
        g.record_contact(observer, subject);
    }
    // Every leader disapproved of every other, and most have no reason to.
    for observer in 0..4 {
        for subject in (0..4).filter(|subject| *subject != observer) {
            g.players[observer].agenda_view.insert(subject, -1);
        }
    }
    for _ in 0..5 {
        let current = g.current;
        let _ = g.apply(current, &Action::EndTurn);
    }
    let said = views(&g);
    assert!(
        said.iter()
            .any(|text| text.contains(" no longer disapproves of ")),
        "{said:?}"
    );
    assert!(!said
        .iter()
        .any(|text| text.contains(" no longer approves of ")));
}

#[test]
fn zone_of_control_stops_movement() {
    let mut g = Game::new_full(2, 24, 16, 7, 60, 0, false);
    let me = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    let foe = g
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    // Park the enemy warrior two tiles from ours. Normalize the two test
    // tiles so this combat fixture is independent of map-generator tuning.
    let mypos = g.units[&me].pos;
    let spot = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            g.wdist(*pos, mypos) == 2
                && g.units_at(*pos).is_empty()
                && g.city_at(*pos).is_none()
                && g.nbrs(*pos).iter().any(|n| {
                    g.wdist(*n, mypos) == 1
                        && g.map.get(*n).is_some()
                        && g.units_at(*n).is_empty()
                        && g.city_at(*n).is_none()
                })
        })
        .expect("open tile at distance 2");
    let mid = *g
        .nbrs(spot)
        .iter()
        .find(|n| g.wdist(**n, mypos) == 1 && g.map.get(**n).is_some())
        .unwrap();
    g.map.clear_rivers();
    for pos in [spot, mid] {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let mut g = teleport(&g, foe, spot);
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    assert!(g.in_enemy_zoc(0, mid));
    g.apply(0, &Action::Move { unit: me, to: mid }).unwrap();
    assert!(g.units[&me].zoc_stopped);
    let out = hex::neighbors(mid)
        .into_iter()
        .find(|n| *n != mypos && g.map.get(*n).is_some());
    if let Some(o) = out {
        assert!(g.apply(0, &Action::Move { unit: me, to: o }).is_err());
    }
}

#[test]
fn wall_hp_pool() {
    let mut g = Game::new_full(2, 24, 16, 9, 60, 0, false);
    let s = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: s }).unwrap();
    let cid = g.player_city_ids(0)[0];
    // no walls: no strike, no wall pool
    assert_eq!(g.city_max_wall_hp(&g.cities[&cid]), 0);
    assert!(!g.city_can_strike(&g.cities[&cid]));
    let base_cs = g.city_strength(cid);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    assert_eq!(g.city_max_wall_hp(&g.cities[&cid]), 100);
    assert!(g.city_can_strike(&g.cities[&cid]));
    assert_eq!(g.city_strength(cid), base_cs + 3.0);
    // city ranged strength floors at 3 and tracks best ranged unit
    assert!(g.city_ranged_strength(cid) >= 3.0);
    // healthy walls absorb a melee attack: city keeps nearly all HP
    let cpos = g.cities[&cid].pos;
    let foe = g
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    let adj = hex::neighbors(cpos)
        .into_iter()
        .find(|n| {
            g.map
                .get(*n)
                .map(|t| {
                    !g.rules.is_water(t) && g.rules.is_passable(t) && g.units_at(*n).is_empty()
                })
                .unwrap_or(false)
        })
        .expect("open tile next to city");
    // clear the garrison so the melee attack targets the city itself
    let mine = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    let far = g
        .map
        .tiles
        .values()
        .find(|t| {
            hex::distance(t.pos, cpos) > 6
                && !g.rules.is_water(t)
                && g.rules.is_passable(t)
                && g.units_at(t.pos).is_empty()
        })
        .map(|t| t.pos)
        .unwrap();
    let g = teleport(&g, mine, far);
    let mut g = teleport(&g, foe, adj);
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g.apply(0, &Action::EndTurn).unwrap();
    let city_hp = g.cities[&cid].hp;
    g.apply(
        1,
        &Action::Attack {
            unit: foe,
            target: cpos,
        },
    )
    .unwrap();
    assert!(g.cities[&cid].wall_hp < 100); // walls took the hit
    assert!(g.cities[&cid].hp >= city_hp - 1); // city behind walls: 1 dmg
}

#[test]
fn policy_cards() {
    let mut g = Game::new_full(2, 24, 16, 9, 60, 0, false);
    let s = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: s }).unwrap();
    let cid = g.player_city_ids(0)[0];
    // chiefdom: 1 military + 1 economic slot
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.apply(
        0,
        &Action::Government {
            government: crate::name!("chiefdom"),
        },
    )
    .unwrap();
    let base_prod = g.city_yields(cid).production;
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: crate::name!("urban_planning"),
        },
    )
    .unwrap();
    // Urban Planning adds exactly 1 Production while the capital is Content.
    assert!((g.city_yields(cid).production - base_prod - 1.0).abs() < 1e-9);
    // second economic card cannot fit (no wildcard slots in chiefdom)
    assert!(g
        .apply(
            0,
            &Action::SlotPolicy {
                policy: crate::name!("god_king")
            }
        )
        .is_err());
    // military slot still free
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: crate::name!("discipline"),
        },
    )
    .unwrap();
    // oligarchy has a wildcard slot: economic overflow fits there
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    g.open_government(0);
    g.apply(
        0,
        &Action::Government {
            government: crate::name!("oligarchy"),
        },
    )
    .unwrap();
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: crate::name!("god_king"),
        },
    )
    .unwrap();
    assert_eq!(g.players[0].policies.len(), 3);
    // Going back to a government already lived under costs Anarchy, and
    // the layout is trimmed when the old government retakes power.
    g.open_government(0);
    g.apply(
        0,
        &Action::Government {
            government: crate::name!("chiefdom"),
        },
    )
    .unwrap();
    assert!(g.in_anarchy(0));
    assert!(g.players[0].government.is_none());
    let world_turn = g.players.iter().filter(|player| player.alive).count() + 1;
    for _ in 0..(2 * world_turn) {
        let current = g.current;
        let _ = g.apply(current, &Action::EndTurn);
    }
    assert!(!g.in_anarchy(0));
    assert_eq!(g.players[0].government.as_deref(), Some("chiefdom"));
    assert!(g.players[0].policies.len() <= 2);
    // feudalism obsoletes agoge via feudal_contract
    g.players[0].civics.insert(crate::name!("craftsmanship"));
    assert!(g.available_policies(0).iter().any(|c| c == "agoge"));
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert!(!g.available_policies(0).iter().any(|c| c == "agoge"));
    assert!(g
        .available_policies(0)
        .iter()
        .any(|c| c == "feudal_contract"));
}

#[test]
fn trade_routes_and_envoys() {
    let mut g = Game::new_full(2, 26, 16, 3, 200, 2, false);
    assert_eq!(g.game_speed, crate::setup::GameSpeed::Standard);
    assert_eq!(g.trade_route_duration(4, 0), 24);
    assert_eq!(g.trade_route_duration(5, 1), 30);
    assert_eq!(g.trade_route_duration(10, 0), 40);
    assert_eq!(g.trade_route_duration(11, 1), 22);
    assert_eq!(g.trade_route_duration(8, 2), 32);
    assert_eq!(g.trade_route_duration(21, 6), 42);
    assert_eq!(g.trade_route_duration(26, 8), 52);

    let s = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: s }).unwrap();
    let cap = g.player_city_ids(0)[0];
    let cpos = g.cities[&cap].pos;
    // second own city 4+ tiles out for a domestic route
    let spot = g
        .map
        .tiles
        .values()
        .find(|t| {
            let d = g.wdist(t.pos, cpos);
            (4..=8).contains(&d)
                && !g.rules.is_water(t)
                && g.rules.is_passable(t)
                && g.units_at(t.pos).is_empty()
                && g.cities.values().all(|c| g.wdist(t.pos, c.pos) >= 4)
        })
        .map(|t| t.pos)
        .expect("settle spot");
    let (g2, s2) = conjure(&g, "settler", spot);
    let mut g = g2;
    g.apply(0, &Action::FoundCity { unit: s2 }).unwrap();
    let second = *g.player_city_ids(0).iter().find(|c| **c != cap).unwrap();
    // trader + foreign trade civic → capacity 1
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    assert_eq!(g.trade_capacity(0), 1);
    let (mut g, trader) = conjure(&g, "trader", cpos);
    let before = g.city_yields(cap);
    g.apply(
        0,
        &Action::TradeRoute {
            unit: trader,
            city: second,
        },
    )
    .unwrap();
    let one_way = g.wdist(g.cities[&cap].pos, g.cities[&second].pos) as u32;
    assert_eq!(
        g.routes[0].ends - g.turn,
        g.trade_route_duration(one_way, g.world_era)
    );
    assert_eq!(g.active_routes(0), 1);
    assert!(!g.units.contains_key(&trader)); // trader is on the road
    let after = g.city_yields(cap);
    // domestic city-center route: +1 food +1 production at the origin
    let route = g.route_yields(second, true);
    assert!((route.food - 1.0).abs() < 1e-9);
    assert!((route.production - 1.0).abs() < 1e-9);
    assert!(
        after.total() > before.total(),
        "the citizen governor may reassign tiles, but the route must increase total output"
    );
    // capacity is enforced
    let (mut g3, t2) = conjure(&g, "trader", cpos);
    assert!(g3
        .apply(
            0,
            &Action::TradeRoute {
                unit: t2,
                city: second
            }
        )
        .is_err());
    // A new slot permits a second origin to reach the same destination.
    // The first origin cannot use it to repeat the active route.
    let third_spot = g3
        .map
        .tiles
        .values()
        .find(|tile| {
            !g3.rules.is_water(tile)
                && g3.rules.is_passable(tile)
                && g3.units_at(tile.pos).is_empty()
                && g3
                    .cities
                    .values()
                    .all(|city| g3.wdist(tile.pos, city.pos) >= 4)
                && g3.wdist(tile.pos, g3.cities[&second].pos) <= 15
        })
        .map(|tile| tile.pos)
        .expect("third settle spot");
    let (g4, third_settler) = conjure(&g3, "settler", third_spot);
    let mut g4 = g4;
    g4.apply(
        0,
        &Action::FoundCity {
            unit: third_settler,
        },
    )
    .unwrap();
    let third = *g4
        .player_city_ids(0)
        .iter()
        .find(|city| **city != cap && **city != second)
        .unwrap();
    let before_government = g4.trade_capacity(0);
    g4.players[0].government = Some("merchant_republic".to_string());
    // Gathering Storm GovernmentModifiers lists only MERCHANT_REPUBLIC_DISTRICTS
    // and MERCHANT_REPUBLIC_GOLD_MODIFIER for this government.
    assert_eq!(g4.trade_capacity(0), before_government);
    g4.players[0]
        .counters
        .insert("great_person_trade_capacity".to_string(), 1);
    assert_eq!(g4.trade_capacity(0), before_government + 1);
    assert!(g4.trade_capacity(0) > g4.active_routes(0));
    assert!(g4
        .apply(
            0,
            &Action::TradeRoute {
                unit: t2,
                city: second,
            },
        )
        .is_err());
    let third_pos = g4.cities[&third].pos;
    let (mut g4, third_trader) = conjure(&g4, "trader", third_pos);
    g4.apply(
        0,
        &Action::TradeRoute {
            unit: third_trader,
            city: second,
        },
    )
    .unwrap();
    assert_eq!(g4.active_routes(0), 2);
    assert!(!g4.units.contains_key(&third_trader));
    // a road was laid toward the destination
    assert!(g.map.tiles.values().any(|t| t.road > 0));
    // Final-patch envoys: +1 of a non-trade type yield in the Capital at
    // 1 envoy (trade city-states grant +2 Gold instead).
    let minor = g
        .players
        .iter()
        .find(|p| p.is_city_state())
        .expect("city-state")
        .id;
    match g.players[minor].civ.as_str() {
        "Kabul" | "Carthage" | "Valletta" => {
            g.cities.get_mut(&cap).unwrap().queue = vec![crate::game::Item::Unit {
                unit: crate::name!("warrior"),
            }];
        }
        "Auckland" => {
            g.cities.get_mut(&cap).unwrap().queue = vec![crate::game::Item::Building {
                building: crate::name!("granary"),
            }];
        }
        _ => {}
    }
    g.record_contact(0, minor);
    // The yield assertion below is for the first Envoy sent in this
    // fixture, independent of the first-discovery Envoy granted on meet.
    g.players[0].envoys.clear();
    g.players[0].envoys_free = 1;
    let before = g.city_yields(cap);
    g.apply(0, &Action::SendEnvoy { player: minor }).unwrap();
    assert_eq!(g.envoys_at(0, minor), 1);
    let after = g.city_yields(cap);
    // The capital is Content, so non-food envoy yields are unscaled.
    let expected = if g.players[minor].civ == "Zanzibar" {
        2.0
    } else {
        1.0
    };
    let delta = after.total() - before.total();
    assert!(
        (delta - expected).abs() < 1e-6,
        "{} first Envoy: expected {expected}, got {delta}",
        g.players[minor].civ
    );
    // suzerain needs 3+ envoys and a strict lead
    assert_eq!(g.suzerain_of(minor), None);
    g.players[0].envoys[0].1 = 3;
    assert_eq!(g.suzerain_of(minor), Some(0));
    g.players[1].envoys = vec![(minor, 3)];
    assert_eq!(g.suzerain_of(minor), None, "a tie has no Suzerain");
    g.players[0].envoys[0].1 = 4;
    assert_eq!(g.suzerain_of(minor), Some(0));
    // A war written straight into the ledger skips the introduction that
    // declaring one would have made.
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    assert!(
        g.is_at_war(minor, 1),
        "a city-state follows its Suzerain into war"
    );
    g.current = 1;
    let peace = g.legal_actions(1);
    assert!(peace.contains(&Action::offer_peace(0)));
    assert!(!peace.contains(&Action::MakePeace { player: minor }));
    g.current = 0;
    g.at_war.remove(&(0, 1));
    assert!(
        !g.is_at_war(minor, 1),
        "a city-state follows its Suzerain back to peace"
    );
    // routes expire and hand the trader back
    g.routes[0].ends = g.turn + 1;
    g.apply(0, &Action::EndTurn).unwrap();
    while g.current != 0 {
        let cur = g.current;
        g.apply(cur, &Action::EndTurn).unwrap();
    }
    assert_eq!(g.active_routes(0), 0);
    assert!(g.units.values().any(|u| u.owner == 0 && u.kind == "trader"));
}

#[test]
fn eras_and_culture_victory() {
    let mut g = Game::new_full(2, 20, 14, 5, 300, 0, false);
    assert_eq!(g.world_era, 0);
    // push the leader past the classical threshold with a big era score
    for t in [
        "pottery",
        "mining",
        "sailing",
        "astrology",
        "irrigation",
        "archery",
        "writing",
        "masonry",
        "bronze_working",
        "animal_husbandry",
        "horseback_riding",
        "currency",
    ] {
        g.players[0].techs.insert(Name::new(t));
    }
    // The world era advances when at least half the living majors have
    // reached the next era, not when the single leader gets there.
    g.players[1].techs = g.players[0].techs.clone();
    g.players[0].era_score = g.players[0].golden_age_threshold;
    g.players[1].era_score = 0;
    let round = |g: &mut Game| {
        g.apply(0, &Action::EndTurn).unwrap();
        while g.current != 0 {
            let cur = g.current;
            g.apply(cur, &Action::EndTurn).unwrap();
        }
    };
    // An era is held open for its shipped 40-turn minimum (Eras_XP1
    // GameEraMinimumTurns), counted from turn 1 and announced ten turns ahead.
    g.turn = 30;
    round(&mut g);
    assert_eq!(g.world_era, 0);
    g.turn = 40;
    round(&mut g);
    assert_eq!(g.world_era, 1);
    assert_eq!(g.players[0].age, "golden");
    assert_eq!(g.players[1].age, "dark");
    assert_eq!(g.players[0].era_score, 0);
    // culture victory: overwhelming accumulated tourism wins at wrap
    g.record_contact(0, 1);
    g.players[0].tourism_lifetime = 100000.0;
    g.players[0].tourism_pressure.insert(1, 100000.0);
    // A rival can send abroad only the tourists its Culture has made.
    g.players[1].culture_lifetime = 1000.0;
    round(&mut g);
    assert_eq!(g.winner, Some(0));
    assert_eq!(g.victory_type.as_deref(), Some("culture"));
}

#[test]
fn natural_wonders_and_support_units() {
    let g = Game::new_full(2, 26, 16, 3, 60, 0, false);
    // Wonders generate, including Crater Lake's workable/passable tile.
    let nw: Vec<_> = g
        .map
        .tiles
        .values()
        .filter(|t| {
            t.feature
                .as_deref()
                .map(|f| g.rules.features[f].natural_wonder)
                .unwrap_or(false)
        })
        .collect();
    assert!(!nw.is_empty(), "no natural wonders generated");
    // Crater Lake is the passable one-tile natural wonder; mountainous
    // wonders such as Uluru remain impassable.
    if let Some(t) = g
        .map
        .tiles
        .values()
        .find(|t| t.feature.as_deref() == Some("crater_lake"))
    {
        assert!(g.rules.is_passable(t));
        assert_eq!(g.rules.tile_yields(t).faith, 5.0);
    }
    if let Some(t) = g
        .map
        .tiles
        .values()
        .find(|t| t.feature.as_deref() == Some("uluru"))
    {
        assert!(!g.rules.is_passable(t));
    }
    // battering ram lets melee hit ancient walls at full strength
    let mut g = Game::new_full(2, 24, 16, 9, 60, 0, false);
    let s = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: s }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let cpos = g.cities[&cid].pos;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    let mine = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    let far = g
        .map
        .tiles
        .values()
        .find(|t| {
            g.wdist(t.pos, cpos) > 6
                && !g.rules.is_water(t)
                && g.rules.is_passable(t)
                && g.units_at(t.pos).is_empty()
        })
        .map(|t| t.pos)
        .unwrap();
    let g2 = teleport(&g, mine, far);
    let adj = crate::hex::neighbors(cpos)
        .into_iter()
        .find(|n| {
            g2.map
                .get(*n)
                .map(|t| {
                    !g2.rules.is_water(t) && g2.rules.is_passable(t) && g2.units_at(*n).is_empty()
                })
                .unwrap_or(false)
        })
        .unwrap();
    let foe = g2
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g2.units[id].kind == "warrior")
        .unwrap();
    let g3 = teleport(&g2, foe, adj);
    let (mut g4, _ram) = {
        // conjure an enemy battering ram sharing the attacker's tile
        let mut v = serde_json::to_value(&g3).unwrap();
        let id = v["next_id"].as_u64().unwrap() as u32;
        v["next_id"] = serde_json::json!(id + 1);
        v["units"].as_array_mut().unwrap().push(serde_json::json!({
            "id": id, "type": "battering_ram", "owner": 1,
            "pos": [adj.0, adj.1], "hp": 100, "moves_left": 2.0, "charges": 0,
        }));
        (serde_json::from_value::<Game>(v).unwrap(), id)
    };
    g4.record_contact(0, 1);
    g4.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    g4.apply(0, &Action::EndTurn).unwrap();
    g4.apply(
        1,
        &Action::Attack {
            unit: foe,
            target: cpos,
        },
    )
    .unwrap();
    // full-strength wall damage (>= 8) instead of the 15% trickle (<= 6)
    assert!(
        100 - g4.cities[&cid].wall_hp >= 8,
        "ram should breach: wall_hp {}",
        g4.cities[&cid].wall_hp
    );
}

#[test]
fn domination_victory() {
    let mut g = Game::new_full(2, 20, 14, 6, 300, 0, false);
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    // eliminate player 1 in open combat: seize their last settler
    let settler = g
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let spos = g.units[&settler].pos;
    // park their escort far away so the capture is uncontested
    let foe_w = g
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g.units[id].kind == "warrior")
        .unwrap();
    let far = g
        .map
        .tiles
        .values()
        .find(|t| {
            g.wdist(t.pos, spos) > 8
                && !g.rules.is_water(t)
                && g.rules.is_passable(t)
                && g.units_at(t.pos).is_empty()
        })
        .map(|t| t.pos)
        .unwrap();
    let g2 = teleport(&g, foe_w, far);
    let mine = g2
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g2.units[id].kind == "warrior")
        .unwrap();
    let adj = crate::hex::neighbors(spos)
        .into_iter()
        .find(|n| {
            g2.map
                .get(*n)
                .map(|t| {
                    !g2.rules.is_water(t) && g2.rules.is_passable(t) && g2.units_at(*n).is_empty()
                })
                .unwrap_or(false)
        })
        .unwrap();
    let mut g3 = teleport(&g2, mine, adj);
    g3.apply(
        0,
        &Action::Move {
            unit: mine,
            to: spos,
        },
    )
    .unwrap();
    assert!(!g3.players[1].alive);
    assert_eq!(g3.winner, Some(0));
    assert_eq!(g3.victory_type.as_deref(), Some("domination"));
}

/// The ladder is a contiguous run from Settler to Deity, Prince is the
/// level that hands out nothing, and the handicaps only ever grow.
#[test]
fn the_difficulty_ladder_is_ordered_and_neutral_at_prince() {
    let rules = Rules::embedded();
    let mut levels: Vec<_> = rules.difficulties.values().collect();
    levels.sort_by_key(|spec| spec.order);
    assert_eq!(levels.len(), 8);
    assert!(levels.iter().enumerate().all(|(i, spec)| spec.order == i));
    let prince = &rules.difficulties["prince"];
    assert_eq!(prince.order, 3);
    assert_eq!(prince.ai_combat_strength, 0.0);
    assert_eq!(prince.human_combat_strength, 0.0);
    // Civ VI pays its Prince AI one step of yields and combat XP.
    assert_eq!(prince.ai_xp_pct, 10.0);
    assert_eq!(prince.ai_yield_pct.science, 8.0);
    assert_eq!(prince.ai_yield_pct.production, 20.0);
    assert!(prince.ai_bonus_units.is_empty());
    for pair in levels.windows(2) {
        let (lower, higher) = (pair[0], pair[1]);
        assert!(higher.ai_yield_pct.science >= lower.ai_yield_pct.science);
        assert!(higher.ai_xp_pct >= lower.ai_xp_pct);
        assert!(higher.human_combat_strength <= lower.human_combat_strength);
    }
}

/// The barbarian seat plays by its own rung — Emperor by default, the
/// sixth named rung and the last standard `BarbarianAttackForces` band —
/// whatever rung the majors play at. A save that predates the field plays
/// the same, and the seat's rung still governs everything else.
#[test]
fn barbarians_play_at_their_own_difficulty() {
    let prince = prince_human_zero_game();
    assert_eq!(prince.barbarian_difficulty, "emperor");
    assert_eq!(prince.barbarian_spec().order, 5);
    assert_eq!(prince.barbarian_spec().barb_force_scale, 1.0);
    assert_eq!(prince.barbarian_spec().barb_spawn_scale, 1.0);
    assert_eq!(
        prince.difficulty_spec().order,
        3,
        "the majors' rung is untouched"
    );
    assert_eq!(prince.handicap_combat_strength(1), 0.0);

    // The rung can be set to any ladder key, and to nothing else.
    let mut standard = prince.clone();
    standard.set_barbarian_difficulty("king").unwrap();
    assert_eq!(standard.barbarian_spec().barb_force_scale, 1.0);
    assert_eq!(standard.barbarian_spec().barb_spawn_scale, 1.0);
    assert!(standard.set_barbarian_difficulty("olympian").is_err());

    // A save without the field plays Emperor barbarians too.
    let mut value = serde_json::to_value(&prince).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("barbarian_difficulty");
    let old: Game = serde_json::from_value(value).unwrap();
    assert_eq!(old.barbarian_difficulty, "emperor");
}

/// A Prince table where nobody is outside the bargain is the project's
/// base-rules table and pays no seat; a person or an exempt seat makes it the
/// game's own Prince, whose AI is paid one step. King pays every AI either way.
#[test]
fn a_prince_table_of_ai_seats_alone_plays_base_rules() {
    let field = prince_ai_only_game();
    assert_eq!(field.rung_yield_pct(), Default::default());
    assert_eq!(field.handicap_xp_pct(1), 0.0);
    let prince = prince_human_zero_game();
    assert_eq!(prince.handicap_xp_pct(0), 0.0);
    assert_eq!(prince.handicap_xp_pct(1), 10.0);
    assert_eq!(field.handicap_yield_pct(1), Default::default());
    let mut exempt = options("prince", "standard", &[]);
    exempt.handicap_exempt = BTreeSet::from([0]);
    let exempt = Game::new_with(exempt);
    assert_eq!(exempt.handicap_yield_pct(0), Default::default());
    assert_eq!(exempt.handicap_yield_pct(1).science, 8.0);
    assert_eq!(exempt.handicap_xp_pct(0), 0.0);
    assert_eq!(exempt.handicap_xp_pct(1), 10.0);
    let king = Game::new_with(options("king", "standard", &[]));
    assert_eq!(king.handicap_yield_pct(1).production, 40.0);
}

/// Every leader carries the agenda and preference traits the shipped
/// leader data assigns them.
#[test]
fn every_leader_has_their_historical_agenda() {
    let rules = Rules::embedded();
    let expected = [
        ("Rome", "optimus_princeps", "expansionist"),
        ("Egypt", "queen_of_the_nile", "mediterranean"),
        ("Greece", "delian_league", "pursue_diplomatic_victory"),
        ("China", "wonder_obsessed", "cultural_major_civ"),
        ("Sumeria", "ally_of_enkidu", "science_major_civ"),
        ("Aztec", "tlatoani", "aggressive_military"),
        ("Nubia", "city_planner", "science_major_civ"),
        ("Scythia", "backstab_averse", "killer_of_cyrus"),
    ];
    for (civ, agenda, leader_trait) in expected {
        let spec = &rules.civs[civ];
        assert_eq!(spec.agenda.as_deref(), Some(agenda), "{civ}");
        assert!(spec.traits.iter().any(|t| t == leader_trait), "{civ}");
        assert!(rules.agendas.contains_key(agenda), "{agenda}");
    }
}

#[test]
fn river_cost_and_min_one_move() {
    let mut g = Game::new_full(2, 24, 16, 3, 60, 0, false);
    g.map.clear_rivers();
    let (flat, river) = g
        .map
        .tiles
        .values()
        .find_map(|t| {
            if g.rules.is_water(t) || !g.rules.is_passable(t) {
                return None;
            }
            g.nbrs(t.pos)
                .into_iter()
                .find(|n| {
                    g.map
                        .get(*n)
                        .is_some_and(|nt| !g.rules.is_water(nt) && g.rules.is_passable(nt))
                })
                .map(|n| (t.pos, n))
        })
        .expect("map has adjacent passable land tiles");
    assert!(g.map.set_river_edge(flat, river, true));
    g.map.tiles.get_mut(&river).unwrap().feature = Some(crate::name!("forest"));

    // The +2 surcharge belongs to this exact shared boundary and applies
    // in either direction, not to every move involving a 'river tile'.
    let into_base = g.rules.move_cost(&g.map.tiles[&river]);
    assert_eq!(g.step_cost(flat, river), into_base + 2.0);
    let out_base = g.rules.move_cost(&g.map.tiles[&flat]);
    assert_eq!(g.step_cost(river, flat), out_base + 2.0);
    let side = g
        .nbrs(river)
        .into_iter()
        .find(|n| {
            *n != flat
                && g.map
                    .get(*n)
                    .is_some_and(|t| !g.rules.is_water(t) && g.rules.is_passable(t))
        })
        .expect("river tile has another land neighbor");
    assert_eq!(
        g.step_cost(river, side),
        g.rules.move_cost(&g.map.tiles[&side])
    );

    // a unit with full MP may always take one step, even a 4-MP river+hill
    let mut g2 = teleport(&g, g.player_unit_ids(0)[0], flat);
    let uid = g2.player_unit_ids(0)[0];
    if g2.can_move(uid, river) {
        g2.apply(
            0,
            &Action::Move {
                unit: uid,
                to: river,
            },
        )
        .unwrap();
        assert_eq!(g2.units[&uid].moves_left, 0.0);
    }
}
