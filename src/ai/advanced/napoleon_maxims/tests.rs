use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Two majors at war on a cleared board: every unit removed, turn 40, and a
/// patch of flat, open land around `centre` (radius 4) with no feature and
/// no hills.
fn board() -> (Game, Pos) {
    let mut g = Game::new_full(2, 40, 26, 79_311, 250, 0, false);
    g.current = 0;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.turn = 40;
    g.at_war.insert((0, 1));
    let centre =
        g.map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                g.wdisk(*pos, 4).len() == 61
                    && g.wdisk(*pos, 4).into_iter().all(|at| {
                        g.map.get(at).is_some_and(|tile| {
                            g.rules.is_passable(tile) && !g.rules.is_water(tile)
                        }) && g.city_at(at).is_none()
                    })
            })
            .min()
            .expect("a patch of open land");
    for at in g.wdisk(centre, 4) {
        let tile = g.map.tiles.get_mut(&at).unwrap();
        tile.hills = false;
        tile.feature = None;
    }
    (g, centre)
}

fn facts(target: Pos) -> BlowFacts {
    BlowFacts {
        target,
        attack_value: 40.0,
        threshold: 20.0,
        eliminates_enemy_unit: false,
        attacker_survives: true,
        caution: 12.0,
        objective: None,
    }
}

fn with(enable: fn(&mut AdvancedAi)) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    enable(&mut ai);
    ai
}

#[test]
fn every_maxim_is_an_opt_in_gene_off_by_default() {
    opt_in_off_in_both_controllers("napoleon-checks-the-report", |ai| {
        ai.napoleon_checks_the_report
    });
    opt_in_off_in_both_controllers("napoleon-cool-head", |ai| ai.napoleon_cool_head);
    opt_in_off_in_both_controllers("napoleon-determined-courage", |ai| {
        ai.napoleon_determined_courage
    });
    opt_in_off_in_both_controllers("napoleon-flank-premortem", |ai| ai.napoleon_flank_premortem);
    opt_in_off_in_both_controllers("napoleon-keeps-pushing", |ai| ai.napoleon_keeps_pushing);
    opt_in_off_in_both_controllers("napoleon-masses-before-the-walls", |ai| {
        ai.napoleon_masses_before_the_walls
    });
    opt_in_off_in_both_controllers("napoleon-objects-to-the-lost-blow", |ai| {
        ai.napoleon_objects_to_the_lost_blow
    });
    opt_in_off_in_both_controllers("napoleon-one-chief", |ai| ai.napoleon_one_chief);
    opt_in_off_in_both_controllers("napoleon-refuses-prepared-ground", |ai| {
        ai.napoleon_refuses_prepared_ground
    });
    opt_in_off_in_both_controllers("napoleon-war-needs-its-objective", |ai| {
        ai.napoleon_war_needs_its_objective
    });
}

#[test]
fn the_cool_head_waits_for_a_second_reading_and_a_second_clear_one() {
    let mut head = CoolHead::default();
    // One reading of a city nobody has touched is not believed...
    assert_eq!(head.read(10, Some(7), false), None);
    // ...the same turn asked again keeps its answer...
    assert_eq!(head.read(10, Some(7), false), None);
    // ...and the second reading in a row is.
    assert_eq!(head.read(11, Some(7), false), Some(7));
    // One clear turn does not stand it down; the second does.
    assert_eq!(head.read(12, None, false), Some(7));
    assert_eq!(head.read(13, None, false), None);
    // A city that is hit is believed at once.
    assert_eq!(head.read(14, Some(9), true), Some(9));
    // A gap of a turn breaks the run.
    let mut gapped = CoolHead::default();
    assert_eq!(gapped.read(20, Some(3), false), None);
    assert_eq!(gapped.read(22, Some(3), false), None);
    // A clock that runs backwards is a new game.
    assert_eq!(head.read(1, Some(4), false), None);
}

fn city_with_two_distant_swordsmen() -> (Game, Pos, u32) {
    let (mut g, centre) = board();
    g.turn = 10;
    g.found_city_for(0, centre, None);
    let cid = g.player_city_ids(0)[0];
    let ring2: Vec<Pos> = g
        .wdisk(centre, 2)
        .into_iter()
        .filter(|&pos| g.wdist(pos, centre) == 2)
        .take(2)
        .collect();
    g.spawn_unit("swordsman", 1, ring2[0]);
    g.spawn_unit("swordsman", 1, ring2[1]);
    (g, centre, cid)
}

#[test]
fn an_undetected_scout_does_not_confirm_a_distant_threat() {
    let (mut g, centre, cid) = city_with_two_distant_swordsmen();
    let first_reading = |g: &Game| {
        let mut ai = AdvancedAi::new();
        assert_eq!(ai.threatened_city(g, 0), Some(cid));
        ai.napoleon_read_the_threat(g, 0);
        ai.planned_threatened_city(g, 0)
    };
    assert_eq!(first_reading(&g), None);

    let adjacent = g.nbrs(centre).into_iter().next().unwrap();
    let scout = g.spawn_unit("scout", 1, adjacent);
    let camouflage = crate::name!("camouflage");
    g.units
        .get_mut(&scout)
        .unwrap()
        .promotions
        .insert(camouflage);
    assert!(g.sees(&g.player_vision_frame(0), adjacent));
    assert!(!g.unit_visible_to(scout, 0));
    assert_eq!(first_reading(&g), None);

    g.units
        .get_mut(&scout)
        .unwrap()
        .promotions
        .remove(&camouflage);
    assert!(g.unit_visible_to(scout, 0));
    assert_eq!(first_reading(&g), Some(cid));
}

#[test]
fn cool_head_activates_on_planning_seats_and_stays_off_on_legacy_and_frozen_rivals() {
    let planning = AdvancedAi::new();
    let legacy = AdvancedAi::legacy();
    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    let mut explicit_legacy = AdvancedAi::legacy();
    explicit_legacy.enable_napoleon_cool_head();

    assert!(planning.napoleon_cool_head_active());
    assert!(!legacy.napoleon_cool_head_active());
    assert!(!frozen.napoleon_cool_head_active());
    assert!(explicit_legacy.napoleon_cool_head_active());

    let (mut g, _, cid) = city_with_two_distant_swordsmen();
    assert_eq!(
        planning.threatened_city(&g, 0),
        Some(cid),
        "fixture: distance-2 enemy force triggers raw threat without contact or damage"
    );

    let mut legacy_ai = AdvancedAi::legacy();
    legacy_ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(
        legacy_ai.planned_threatened_city(&g, 0),
        Some(cid),
        "legacy controller reads the raw threat immediately"
    );

    let mut frozen_ai = AdvancedAi::new();
    frozen_ai.set_rival_rules_frozen();
    frozen_ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(
        frozen_ai.planned_threatened_city(&g, 0),
        Some(cid),
        "frozen rival chair stays off and reads the raw threat immediately"
    );

    let mut planning_ai = AdvancedAi::new();
    planning_ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(
        planning_ai.planned_threatened_city(&g, 0),
        None,
        "planning seat filters the first unconfirmed reading"
    );
    g.turn = 11;
    planning_ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(
        planning_ai.planned_threatened_city(&g, 0),
        Some(cid),
        "planning seat believes the threat on the second consecutive reading"
    );
}

fn confirmed_threat() -> (Game, AdvancedAi, u32) {
    let (mut g, _, cid) = city_with_two_distant_swordsmen();
    let mut ai = AdvancedAi::new();
    ai.napoleon_read_the_threat(&g, 0);
    g.turn += 1;
    ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(ai.planned_threatened_city(&g, 0), Some(cid));
    (g, ai, cid)
}

#[test]
fn a_city_missing_from_the_next_board_leaves_the_defense_plan() {
    let (mut g, mut ai, cid) = confirmed_threat();
    g.turn += 1;
    g.mirror_remove_city(cid);
    ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(ai.planned_threatened_city(&g, 0), None);
    assert_eq!(ai.napoleon_cool_head_state.held, None);
}

#[test]
fn a_clear_turn_keeps_the_city_only_while_we_own_it() {
    let (mut g, mut ai, cid) = confirmed_threat();
    g.turn += 1;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(ai.threatened_city(&g, 0), None);
    assert_eq!(ai.planned_threatened_city(&g, 0), Some(cid));

    // A later frame can change ownership without advancing the turn.
    g.mirror_set_city_owner(cid, 1);
    assert_eq!(ai.planned_threatened_city(&g, 0), None);
    ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(ai.napoleon_cool_head_state.held, None);
    assert_eq!(ai.napoleon_cool_head_state.clear_run, 0);
}

#[test]
fn with_every_gene_off_a_blow_is_unchanged() {
    let (mut g, centre) = board();
    let ours = g.spawn_unit("warrior", 0, centre);
    let target = g.nbrs(centre).into_iter().next().unwrap();
    g.spawn_unit("warrior", 1, target);
    let ai = AdvancedAi::new();
    let unit = g.units[&ours].clone();
    let mut lost = facts(target);
    lost.attacker_survives = false;
    lost.attack_value = -5.0;
    assert_eq!(
        ai.napoleon_blow(&g, 0, &unit, false, lost),
        BlowVerdict::default()
    );
}

#[test]
fn the_lost_blow_and_the_unbacked_blow_are_refused_and_a_kill_is_not() {
    let (mut g, centre) = board();
    let ours = g.spawn_unit("warrior", 0, centre);
    let target = g.nbrs(centre).into_iter().next().unwrap();
    g.spawn_unit("warrior", 1, target);
    let unit = g.units[&ours].clone();

    let objects = with(AdvancedAi::enable_napoleon_objects_to_the_lost_blow);
    let mut dies = facts(target);
    dies.attacker_survives = false;
    assert!(objects.napoleon_blow(&g, 0, &unit, false, dies).refuse);
    dies.eliminates_enemy_unit = true;
    assert!(!objects.napoleon_blow(&g, 0, &unit, false, dies).refuse);

    let checks = with(AdvancedAi::enable_napoleon_checks_the_report);
    let mut unbacked = facts(target);
    unbacked.attack_value = 15.0;
    assert!(checks.napoleon_blow(&g, 0, &unit, false, unbacked).refuse);
    assert!(
        !checks
            .napoleon_blow(&g, 0, &unit, false, facts(target))
            .refuse
    );
    unbacked.eliminates_enemy_unit = true;
    assert!(!checks.napoleon_blow(&g, 0, &unit, false, unbacked).refuse);
}

#[test]
fn courage_pays_back_the_caution_only_for_a_backed_blow_it_survives() {
    let (mut g, centre) = board();
    let ours = g.spawn_unit("warrior", 0, centre);
    let target = g.nbrs(centre).into_iter().next().unwrap();
    g.spawn_unit("warrior", 1, target);
    let unit = g.units[&ours].clone();
    let ai = with(AdvancedAi::enable_napoleon_determined_courage);
    assert_eq!(
        ai.napoleon_blow(&g, 0, &unit, false, facts(target)).delta,
        12.0
    );
    let mut unbacked = facts(target);
    unbacked.attack_value = 10.0;
    assert_eq!(ai.napoleon_blow(&g, 0, &unit, false, unbacked).delta, 0.0);
    let mut dies = facts(target);
    dies.attacker_survives = false;
    assert_eq!(ai.napoleon_blow(&g, 0, &unit, false, dies).delta, 0.0);
}

#[test]
fn prepared_ground_costs_the_blow_and_pursuit_pays_for_the_wound() {
    let (mut g, centre) = board();
    let ours = g.spawn_unit("archer", 0, centre);
    let target = g.nbrs(centre).into_iter().next().unwrap();
    let enemy = g.spawn_unit("warrior", 1, target);
    let unit = g.units[&ours].clone();

    let ground = with(AdvancedAi::enable_napoleon_refuses_prepared_ground);
    assert_eq!(
        ground
            .napoleon_blow(&g, 0, &unit, true, facts(target))
            .delta,
        0.0
    );
    g.map.tiles.get_mut(&target).unwrap().hills = true;
    let hills = g.tile_defense_bonus(target);
    assert!(hills > 0.0);
    assert_eq!(
        ground
            .napoleon_blow(&g, 0, &unit, true, facts(target))
            .delta,
        -PREPARED_GROUND_WEIGHT * hills
    );
    g.units.get_mut(&enemy).unwrap().fortify_turns = 2;
    assert_eq!(
        ground
            .napoleon_blow(&g, 0, &unit, true, facts(target))
            .delta,
        -PREPARED_GROUND_WEIGHT * (hills + 6.0)
    );
    // A kill is taken wherever the enemy stands.
    let mut kill = facts(target);
    kill.eliminates_enemy_unit = true;
    assert_eq!(ground.napoleon_blow(&g, 0, &unit, true, kill).delta, 0.0);

    let pursuit = with(AdvancedAi::enable_napoleon_keeps_pushing);
    assert_eq!(
        pursuit
            .napoleon_blow(&g, 0, &unit, true, facts(target))
            .delta,
        0.0
    );
    g.units.get_mut(&enemy).unwrap().hp = 40;
    assert!(
        (pursuit
            .napoleon_blow(&g, 0, &unit, true, facts(target))
            .delta
            - 12.0)
            .abs()
            < 1e-9
    );
}

#[test]
fn the_walls_wait_for_the_mass_and_the_objective_gives_the_orders() {
    let (mut g, centre) = board();
    g.found_city_for(1, centre, None);
    let cid = g.city_at(centre).unwrap();
    let ring: Vec<Pos> = g.nbrs(centre).into_iter().collect();
    let ours = g.spawn_unit("warrior", 0, ring[0]);
    let unit = g.units[&ours].clone();

    let mass = with(AdvancedAi::enable_napoleon_masses_before_the_walls);
    assert!(
        mass.napoleon_blow(&g, 0, &unit, false, facts(centre))
            .refuse
    );
    g.spawn_unit("archer", 0, ring[2]);
    assert!(
        mass.napoleon_blow(&g, 0, &unit, false, facts(centre))
            .refuse
    );
    g.spawn_unit("slinger", 0, ring[4]);
    assert!(
        !mass
            .napoleon_blow(&g, 0, &unit, false, facts(centre))
            .refuse
    );
    // The blow that takes the city never waits.
    let mut takes = facts(centre);
    takes.attack_value = f64::INFINITY;
    g.remove_unit(*g.unit_ids_at(ring[4]).first().unwrap());
    assert!(!mass.napoleon_blow(&g, 0, &unit, false, takes).refuse);

    let chief = with(AdvancedAi::enable_napoleon_one_chief);
    let far = g
        .wdisk(centre, 4)
        .into_iter()
        .find(|pos| g.wdist(*pos, centre) == 4 && g.wdist(*pos, unit.pos) == 3)
        .unwrap();
    let mut astray = facts(far);
    astray.objective = Some(g.cities[&cid].pos);
    assert!(chief.napoleon_blow(&g, 0, &unit, false, astray).refuse);
    let mut on_it = facts(centre);
    on_it.objective = Some(centre);
    assert!(!chief.napoleon_blow(&g, 0, &unit, false, on_it).refuse);
    astray.objective = None;
    assert!(!chief.napoleon_blow(&g, 0, &unit, false, astray).refuse);
}

#[test]
fn a_lone_soldier_on_a_fatal_tile_steps_off_it() {
    let (mut g, centre) = board();
    let ours = g.spawn_unit("warrior", 0, centre);
    // Three swordsmen three tiles off on the side away from `away`, and a
    // lookout of ours two tiles off that way, not beside the warrior.
    let away = g.nbrs(centre).into_iter().next().unwrap();
    let hostile: Vec<Pos> = g
        .wdisk(centre, 3)
        .into_iter()
        .filter(|pos| g.wdist(*pos, centre) == 3 && g.wdist(*pos, away) == 4)
        .take(3)
        .collect();
    assert_eq!(hostile.len(), 3);
    for pos in &hostile {
        g.spawn_unit("swordsman", 1, *pos);
    }
    let lookout = g
        .wdisk(centre, 2)
        .into_iter()
        .find(|pos| g.wdist(*pos, centre) == 2 && g.wdist(*pos, hostile[0]) == 1)
        .unwrap();
    g.spawn_unit("scout", 0, lookout);
    let unit = g.units[&ours].clone();
    let hostiles = AdvancedAi::napoleon_hostile_reach(&g, 0, &[1]);
    assert_eq!(hostiles.len(), 3);
    let here = AdvancedAi::napoleon_premortem(&g, 0, &unit, centre, &hostiles);
    assert!(here >= f64::from(unit.hp));
    assert_eq!(
        AdvancedAi::napoleon_premortem(&g, 0, &unit, away, &hostiles),
        0.0
    );

    let mut off = AdvancedAi::new();
    assert_eq!(off.napoleon_flank_step(&mut g.clone(), 0, ours, &[1]), None);

    let mut ai = with(AdvancedAi::enable_napoleon_flank_premortem);
    let mut moved = g.clone();
    assert_eq!(
        ai.napoleon_flank_step(&mut moved, 0, ours, &[1]),
        Some(true)
    );
    let at = moved.units[&ours].pos;
    assert_eq!(g.wdist(at, centre), 1);
    assert!(AdvancedAi::napoleon_premortem(&moved, 0, &moved.units[&ours], at, &hostiles) < here);

    // A friend beside it: it holds.
    let friend = g
        .nbrs(centre)
        .into_iter()
        .find(|pos| *pos != away && g.unit_ids_at(*pos).is_empty())
        .unwrap();
    g.spawn_unit("warrior", 0, friend);
    assert_eq!(ai.napoleon_flank_step(&mut g, 0, ours, &[1]), None);
}

#[test]
fn a_war_without_an_objective_our_army_is_sized_for_is_held() {
    let (mut g, centre) = board();
    g.found_city_for(1, centre, None);
    let ai = with(AdvancedAi::enable_napoleon_war_needs_its_objective);
    g.at_war.remove(&(0, 1));
    // Nobody of ours near the city: no objective.
    assert!(AdvancedAi::napoleon_objective(&g, 0, 1).is_none());
    assert!(ai.napoleon_holds_the_declaration(&g, 0, 1));
    assert!(!AdvancedAi::new().napoleon_holds_the_declaration(&g, 0, 1));
    // Enough soldiers within six tiles.
    let near: Vec<Pos> = g
        .wdisk(centre, 3)
        .into_iter()
        .filter(|pos| g.wdist(*pos, centre) == 3)
        .collect();
    let defence = g.city_strength(g.city_at(centre).unwrap());
    let mut ours = 0.0;
    for pos in near {
        if ours >= OBJECTIVE_RATIO * defence {
            break;
        }
        let uid = g.spawn_unit("swordsman", 0, pos);
        ours += crate::game::effective_strength(g.unit_strength(&g.units[&uid], false), 100);
    }
    assert!(AdvancedAi::napoleon_objective(&g, 0, 1).is_some());
    assert!(!ai.napoleon_holds_the_declaration(&g, 0, 1));
}

#[test]
fn a_blow_that_leaves_the_soldier_to_die_to_the_reply_is_ruinous() {
    let (mut g, centre) = board();
    let ours = g.spawn_unit("swordsman", 0, centre);
    let target = g.nbrs(centre).into_iter().next().unwrap();
    g.spawn_unit("warrior", 1, target);
    let ai = with(AdvancedAi::enable_napoleon_objects_to_the_lost_blow);
    let blow = Action::Attack { unit: ours, target };
    // Alone against one warrior: the blow is not ruinous.
    assert!(!ai.napoleon_ruinous_blow(&g, 0, ours, &blow));
    // Three more swordsmen behind the warrior reach our soldier next turn.
    let behind: Vec<Pos> = g
        .wdisk(centre, 2)
        .into_iter()
        .filter(|pos| g.wdist(*pos, centre) == 2 && g.wdist(*pos, target) == 1)
        .collect();
    for pos in behind.iter().take(3) {
        g.spawn_unit("swordsman", 1, *pos);
    }
    // Wounded: the blow leaves it low enough that the reply kills it.
    g.units.get_mut(&ours).unwrap().hp = 30;
    // A fresh controller: the reply envelopes are cached for the turn, and
    // in play no enemy appears mid-turn.
    let fresh = with(AdvancedAi::enable_napoleon_objects_to_the_lost_blow);
    assert!(fresh.napoleon_ruinous_blow(&g, 0, ours, &blow));
}

#[test]
fn large_nobarb_board_auto_arms_napoleon_report_check_and_pursuit() {
    let make_board = |barb: bool| {
        let mut g = Game::new_full(6, 74, 46, 741_300, 250, 0, barb);
        for pid in 0..6 {
            let pos = g.units[&g.player_unit_ids(pid)[0]].pos;
            g.found_city_for(pid, pos, None);
        }
        g.at_war.insert((0, 1));
        let home = g.cities[&g.player_city_ids(0)[0]].pos;
        // Pick an open-field pair >= 4 tiles from home so `holds_the_walls` is false.
        let (stand, target) = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                g.wdist(*pos, home) >= 4
                    && g.map
                        .get(*pos)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && g.city_at(*pos).is_none()
                    && g.unit_ids_at(*pos).is_empty()
            })
            .find_map(|s| {
                g.nbrs(s)
                    .into_iter()
                    .find(|t| {
                        g.wdist(*t, home) >= 4
                            && g.map.get(*t).is_some_and(|tile| {
                                g.rules.is_passable(tile) && !g.rules.is_water(tile)
                            })
                            && g.city_at(*t).is_none()
                            && g.unit_ids_at(*t).is_empty()
                    })
                    .map(|t| (s, t))
            })
            .expect("open-field pair away from home");
        let ours = g.spawn_test_unit("swordsman", 0, stand);
        let enemy = g.spawn_test_unit("warrior", 1, target);
        g.units.get_mut(&enemy).unwrap().hp = 40;

        // Also place a healthy defender holding the threatened home walls.
        let wall_stand = g
            .nbrs(home)
            .into_iter()
            .find(|pos| {
                g.map
                    .get(*pos)
                    .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && g.unit_ids_at(*pos).is_empty()
            })
            .unwrap();
        let wall_target = g
            .nbrs(wall_stand)
            .into_iter()
            .find(|pos| {
                *pos != home
                    && g.wdist(*pos, home) <= 2
                    && g.map
                        .get(*pos)
                        .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    && g.city_at(*pos).is_none()
                    && g.unit_ids_at(*pos).is_empty()
            })
            .unwrap();
        let wall_defender = g.spawn_test_unit("archer", 0, wall_stand);
        g.spawn_test_unit("warrior", 1, wall_target);
        (g, ours, target, wall_defender, wall_target)
    };

    let ai = AdvancedAi::new();
    assert!(!ai.napoleon_checks_the_report && !ai.napoleon_keeps_pushing);

    let (nobarb, ours, target, wall_defender, wall_target) = make_board(false);
    let weak_facts = BlowFacts {
        target,
        attack_value: -5.0,
        threshold: 0.0,
        eliminates_enemy_unit: false,
        attacker_survives: true,
        caution: 0.0,
        objective: None,
    };
    let good_facts = BlowFacts {
        attack_value: 10.0,
        ..weak_facts
    };
    assert!(
        ai.napoleon_blow(&nobarb, 0, &nobarb.units[&ours], false, weak_facts)
            .refuse,
        "large No-Barbarians board auto-arms napoleon-checks-the-report in the open field"
    );
    assert!(
        ai.napoleon_blow(&nobarb, 0, &nobarb.units[&ours], false, good_facts)
            .delta
            > 0.0,
        "large No-Barbarians board auto-arms napoleon-keeps-pushing on wounded target"
    );
    let wall_weak = BlowFacts {
        target: wall_target,
        ..weak_facts
    };
    assert!(
        ai.holds_the_walls(&nobarb, 0, wall_defender),
        "fixture: healthy defender within 2 tiles of besieged home holds the walls"
    );
    assert!(
        !ai.napoleon_blow(&nobarb, 0, &nobarb.units[&wall_defender], true, wall_weak)
            .refuse,
        "large No-Barbarians auto-arm must not veto shots by defenders holding the walls"
    );
    let explicit = with(AdvancedAi::enable_napoleon_checks_the_report);
    assert!(
        explicit
            .napoleon_blow(&nobarb, 0, &nobarb.units[&wall_defender], true, wall_weak)
            .refuse,
        "explicit napoleon-checks-the-report retains its exact opt-in refusal"
    );

    let (barb_g, b_ours, b_target, _, _) = make_board(true);
    let b_weak = BlowFacts {
        target: b_target,
        ..weak_facts
    };
    let b_good = BlowFacts {
        target: b_target,
        ..good_facts
    };
    assert_eq!(
        ai.napoleon_blow(&barb_g, 0, &barb_g.units[&b_ours], false, b_weak),
        BlowVerdict::default(),
        "Barbarian board keeps Napoleon blow maxims opt-in"
    );
    assert_eq!(
        ai.napoleon_blow(&barb_g, 0, &barb_g.units[&b_ours], false, b_good),
        BlowVerdict::default()
    );

    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.napoleon_blow(&nobarb, 0, &nobarb.units[&ours], false, weak_facts),
        BlowVerdict::default(),
        "frozen rival keeps Napoleon blow maxims opt-in"
    );
}
