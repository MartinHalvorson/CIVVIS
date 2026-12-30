use std::collections::BTreeMap;

use super::super::objective_board::{ForceNeed, Requisition};
use super::super::{GrandStrategy, VictoryTarget};
use super::*;
use crate::game::{Game, WarLosses, WarRecord};
use crate::name;
use crate::Pos;

/// A flat board, the shape `objective_board::tests` uses: every starting
/// unit cleared, everyone met, turn 60, nobody at war.
pub(super) fn flat_board(seed: u64, capitals: &[Pos]) -> Game {
    let mut game = Game::new_full(capitals.len(), 36, 22, seed, 1_000, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        game.found_city_for(pid, *pos, None);
    }
    for pid in 0..capitals.len() {
        for other in 0..capitals.len() {
            if pid != other {
                game.players[pid].met.insert(other);
            }
        }
        game.players[pid]
            .explored
            .extend(game.map.tiles.keys().copied());
    }
    game.at_war.clear();
    game.turn = 60;
    game.current = 0;
    game
}

pub(super) fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a.min(b), a.max(b)));
}

fn spawn(g: &mut Game, kind: &str, pid: usize, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit(kind, pid, pos);
    let moves = g.unit_max_moves(uid);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    uid
}

fn conquest(g: &Game, target: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: target.map(|cid| g.cities[&cid].owner),
        target_city: target,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    }
}

pub(super) fn on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_objective_board();
    ai.enable_war_policy_via_board();
    ai
}

fn city_of(g: &Game, pid: usize, pos: Pos) -> u32 {
    g.city_at(pos)
        .filter(|cid| g.cities[cid].owner == pid)
        .expect("a city of ours")
}

/// A war record between 0 and `other` with `ours` units of ours lost.
fn record_losses(g: &mut Game, other: usize, ours: u32, theirs: u32) {
    let key = (0usize, other);
    let mut losses = BTreeMap::new();
    losses.insert(
        0,
        WarLosses {
            units: ours,
            ..Default::default()
        },
    );
    losses.insert(
        other,
        WarLosses {
            units: theirs,
            ..Default::default()
        },
    );
    match g.wars.get_mut(&key) {
        Some(record) => record.losses = losses,
        None => {
            g.wars.insert(
                key,
                WarRecord {
                    conflict: 1,
                    declarer: other,
                    target: 0,
                    casus_belli: None,
                    joint_war_until: None,
                    aggressor: other,
                    defender: 0,
                    started: 50,
                    ended: None,
                    losses,
                    participants: Vec::new(),
                    peace_terms: Vec::new(),
                    highlights: Vec::new(),
                    theater: Vec::new(),
                },
            );
        }
    }
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.war_policy_via_board, "an opt-in ships off");
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "war-policy-via-board"
        && gene.field == "war_policy_via_board"));
    let mut on = AdvancedAi::new();
    on.enable_war_policy_via_board();
    assert!(on.war_policy_via_board);
    on.disable_war_policy_via_board();
    assert!(!on.war_policy_via_board);
    super::super::test_support::opt_in_off_in_both_controllers("war-policy-via-board", |ai| {
        ai.war_policy_via_board
    });
    // Off: every rival is feasible, the declaration and the peace term
    // read nothing.
    let g = flat_board(31, &[at(6, 8), at(20, 8), at(30, 14)]);
    assert!(ai.war_policy_target_feasible(&g, 0, 1));
    assert!(ai
        .war_policy_declaration(&g, 0, 1, &conquest(&g, None))
        .is_none());
    assert!(ai.war_policy_peace(&g, 0, 1).is_none());
}

/// A rival whose nearest city's Siege requirement is over the whole
/// roster is not a target; one the roster can take is.
#[test]
fn an_infeasible_rival_is_not_a_target() {
    let mut g = flat_board(32, &[at(6, 8), at(20, 8), at(30, 14)]);
    let fortress = city_of(&g, 1, at(20, 8));
    // Six warriors hold the fortress; the third player's capital stands
    // empty; our roster is two warriors.
    for pos in [
        at(21, 8),
        at(19, 8),
        at(20, 7),
        at(20, 9),
        at(21, 7),
        at(19, 9),
    ] {
        spawn(&mut g, "warrior", 1, pos);
    }
    for pos in [at(7, 8), at(5, 8)] {
        spawn(&mut g, "warrior", 0, pos);
    }
    // A Scout in sight of the fortress: a siege bill reads what is seen.
    spawn(&mut g, "scout", 0, at(18, 8));
    let ai = on();
    assert!(
        !ai.war_policy_siege_feasible(&g, 0, fortress),
        "six warriors and a city are over two warriors"
    );
    assert!(!ai.war_policy_target_feasible(&g, 0, 1), "not a target");
    let open = city_of(&g, 2, at(30, 14));
    assert!(
        ai.war_policy_siege_feasible(&g, 0, open) || !ai.war_policy_target_feasible(&g, 0, 2),
        "the helper and the gate agree on the open capital"
    );
    // Eight swordsmen of ours and the fortress is within reach.
    for col in 0..8 {
        spawn(&mut g, "swordsman", 0, at(4 + col, 12));
    }
    assert!(ai.war_policy_target_feasible(&g, 0, 1));
    // Off, everyone is a target.
    let off = AdvancedAi::new();
    let mut poor = flat_board(33, &[at(6, 8), at(20, 8), at(30, 14)]);
    for pos in [
        at(21, 8),
        at(19, 8),
        at(20, 7),
        at(20, 9),
        at(21, 7),
        at(19, 9),
    ] {
        spawn(&mut poor, "warrior", 1, pos);
    }
    assert!(off.war_policy_target_feasible(&poor, 0, 1));
}

/// A declaration waits until the strength staged on the objective's
/// ring meets its Siege requirement, and opens then.
#[test]
fn a_declaration_waits_until_staged_strength_meets_the_need() {
    let mut g = flat_board(34, &[at(6, 8), at(20, 8)]);
    let target = city_of(&g, 1, at(20, 8));
    let plan = conquest(&g, Some(target));
    let ai = on();
    assert!(
        matches!(ai.war_policy_declaration(&g, 0, 1, &plan), Some(Err(_))),
        "nothing staged: the declaration waits"
    );
    // One warrior on the ring: still short.
    spawn(&mut g, "warrior", 0, at(15, 8));
    let verdict = ai.war_policy_declaration(&g, 0, 1, &plan);
    let Some(Err(reason)) = verdict else {
        panic!("one warrior is not a siege: {verdict:?}");
    };
    assert!(reason.contains("Siege row"), "{reason}");
    // Bodies on the 3–5 ring until the bill is met.
    let ring: Vec<Pos> = g
        .wdisk(g.cities[&target].pos, 5)
        .into_iter()
        .filter(|pos| (3..=5).contains(&g.wdist(*pos, g.cities[&target].pos)))
        .filter(|pos| g.unit_ids_at(*pos).is_empty())
        .collect();
    let mut opened = false;
    for pos in ring {
        spawn(&mut g, "swordsman", 0, pos);
        if ai.war_policy_declaration(&g, 0, 1, &plan) == Some(Ok(())) {
            opened = true;
            break;
        }
    }
    assert!(opened, "the ring filled and the declaration never opened");
    // A second major war holds it.
    let mut two_fronts = flat_board(35, &[at(6, 8), at(20, 8), at(30, 14)]);
    war(&mut two_fronts, 0, 2);
    let plan = conquest(&two_fronts, Some(city_of(&two_fronts, 1, at(20, 8))));
    let Some(Err(reason)) = ai.war_policy_declaration(&two_fronts, 0, 1, &plan) else {
        panic!("a second front must hold the declaration");
    };
    assert!(reason.contains("another major war"), "{reason}");
}

/// `overwhelming-power-declares`: at four times the target's power a
/// Domination seat's declaration does not wait on the staged ring; with
/// the gene off, or short of four times, it does.
#[test]
fn an_overwhelming_army_declares_without_a_staged_ring() {
    use super::super::one_war::OVERWHELMING_POWER_RATIO;
    let mut g = flat_board(37, &[at(6, 8), at(20, 8)]);
    let target = city_of(&g, 1, at(20, 8));
    let plan = conquest(&g, Some(target));
    // Eight swordsmen 6-10 tiles out, none on the objective's 3-5 ring;
    // one warrior of theirs.
    for pos in (11..15).flat_map(|col| [at(col, 8), at(col, 10)]) {
        spawn(&mut g, "swordsman", 0, pos);
    }
    spawn(&mut g, "warrior", 1, at(22, 8));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_objective_board();
    ai.enable_war_policy_via_board();
    assert!(
        g.military_power(0) >= OVERWHELMING_POWER_RATIO * g.military_power(1).max(1.0),
        "{} against {}",
        g.military_power(0),
        g.military_power(1)
    );
    assert!(
        matches!(ai.war_policy_declaration(&g, 0, 1, &plan), Some(Err(_))),
        "the gene off, the declaration waits on the ring"
    );
    ai.enable_overwhelming_power_declares();
    let objective = g.cities[&target].pos;
    assert!(ai.overwhelming_power_declares(&g, 0, 1, objective));
    assert_eq!(ai.war_policy_declaration(&g, 0, 1, &plan), Some(Ok(())));
    // The same army with its median unit past ten tiles is not waived:
    // power without proximity converted 0 of 9 live declarations.
    let mut far = flat_board(37, &[at(6, 8), at(20, 8)]);
    for col in 2..10 {
        spawn(&mut far, "swordsman", 0, at(col, 14));
    }
    spawn(&mut far, "warrior", 1, at(22, 8));
    let far_target = city_of(&far, 1, at(20, 8));
    let far_plan = conquest(&far, Some(far_target));
    let far_objective = far.cities[&far_target].pos;
    assert!(far.military_power(0) >= OVERWHELMING_POWER_RATIO * far.military_power(1).max(1.0));
    assert!(!ai.overwhelming_power_declares(&far, 0, 1, far_objective));
    assert!(matches!(
        ai.war_policy_declaration(&far, 0, 1, &far_plan),
        Some(Err(_))
    ));
    // Short of four times, the ring rule is back.
    for col in 0..6 {
        spawn(&mut g, "swordsman", 1, at(24 + col, 4));
    }
    assert!(!ai.overwhelming_power_declares(&g, 0, 1, objective));
    assert!(matches!(
        ai.war_policy_declaration(&g, 0, 1, &plan),
        Some(Err(_))
    ));
}

/// A Domination seat countering a rival's clock at twice its power does
/// not wait on a home Defend row; short of twice, it does.
#[test]
fn a_defend_row_does_not_hold_the_war_on_a_counter_target_at_our_mercy() {
    let verdict = |our_swordsmen: usize| {
        let mut g = flat_board(36, &[at(6, 8), at(20, 8), at(30, 14)]);
        let target = city_of(&g, 1, at(20, 8));
        // Player 1 leads the culture race: a Domination counter target.
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats);
        for pid in 0..3 {
            stats.insert(
                pid,
                crate::game::ObservedPublicEmpireStats {
                    domestic_tourists: Some(100),
                    foreign_tourists: Some(if pid == 1 { 70 } else { 0 }),
                    ..Default::default()
                },
            );
        }
        spawn(&mut g, "swordsman", 1, at(21, 9));
        for col in 0..our_swordsmen {
            spawn(&mut g, "swordsman", 0, at(4 + col as i32, 12));
        }
        let mut ai = on();
        ai.retarget(crate::ai::advanced::VictoryTarget::Domination);
        ai.deny_leaders = true;
        assert!(
            ai.domination_counter_target(&g, 0, 1),
            "fixture: a counter target"
        );
        ai.post_requisition(Requisition {
            kind: ObjectiveKind::Defend,
            count: 3,
            by_turn: None,
            city: g.player_city_ids(0).first().copied(),
            unmet: ForceNeed::default(),
            have: ForceNeed::default(),
            sea_only: false,
            label: "home".to_string(),
        });
        let mercy = g.military_power(0) >= 2.0 * g.military_power(1);
        let plan = conquest(&g, Some(target));
        (mercy, ai.war_policy_declaration(&g, 0, 1, &plan))
    };
    let (mercy, held) = verdict(1);
    assert!(!mercy, "fixture: short of twice");
    assert!(
        matches!(&held, Some(Err(reason)) if reason.contains("Defend row")),
        "{held:?}"
    );
    let (mercy, open) = verdict(6);
    assert!(mercy, "fixture: twice their power");
    assert!(
        !matches!(&open, Some(Err(reason)) if reason.contains("Defend row")),
        "{open:?}"
    );
}

/// Our capital at war and under pressure from three warriors, the
/// Defend row served by three of ours beside it, their capital held by
/// six: no siege is feasible, the tide is even — peace is not offered.
fn defended_front(seed: u64) -> (Game, AdvancedAi) {
    let mut g = flat_board(seed, &[at(6, 8), at(24, 8)]);
    war(&mut g, 0, 1);
    for pos in [at(8, 8), at(7, 9), at(7, 7)] {
        spawn(&mut g, "warrior", 1, pos);
    }
    for pos in [at(5, 8), at(5, 9), at(4, 8)] {
        spawn(&mut g, "warrior", 0, pos);
    }
    for pos in [
        at(25, 8),
        at(23, 8),
        at(24, 7),
        at(24, 9),
        at(25, 7),
        at(23, 9),
    ] {
        spawn(&mut g, "warrior", 1, pos);
    }
    // A Scout in sight of their capital: a siege bill reads what is seen.
    spawn(&mut g, "scout", 0, at(22, 8));
    let mut ai = on();
    let plan = conquest(&g, None);
    ai.rebuild_force_groups(&g, 0, &plan);
    ai.war_policy_observe(&g, 0);
    (g, ai)
}

#[test]
fn peace_is_not_offered_while_the_defend_row_is_served_and_the_tide_is_even() {
    let (g, ai) = defended_front(36);
    let home = city_of(&g, 0, at(6, 8));
    assert!(
        ai.requisitions()
            .iter()
            .all(|requisition| requisition.kind != ObjectiveKind::Defend),
        "the Defend row is served: {:?}",
        ai.requisitions()
    );
    assert!(ai
        .objective_board()
        .rows
        .iter()
        .any(|row| row.key == ObjectiveKey::Defend(home)));
    let (feasible, _, _) = ai.war_policy_siege_against(&g, 0, 1);
    assert!(!feasible, "six warriors and a city are over three warriors");
    assert_eq!(ai.war_policy.tides[&1].window_net(), 0);
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_none(),
        "fought, not begged"
    );
}

#[test]
fn peace_is_offered_when_the_tide_is_negative_and_no_siege_is_feasible() {
    let (mut g, mut ai) = defended_front(37);
    // Three of ours lost for none of theirs since the last observation.
    record_losses(&mut g, 1, 3, 0);
    g.turn += 1;
    ai.war_policy_observe(&g, 0);
    assert_eq!(ai.war_policy.tides[&1].window_net(), -3);
    let reason = ai
        .war_policy_peace(&g, 0, 1)
        .expect("no siege is feasible and the tide has turned");
    assert!(reason.contains("tide has run against us"), "{reason}");
    // Two of theirs fall: the window turns and the term stands down.
    record_losses(&mut g, 1, 3, 5);
    g.turn += 1;
    ai.war_policy_observe(&g, 0);
    assert!(ai.war_policy.tides[&1].window_net() > 0);
    assert!(ai.war_policy_peace(&g, 0, 1).is_none());
}

#[test]
fn a_damaged_city_under_active_domination_siege_gets_time_to_finish() {
    let (mut g, mut ai) = defended_front(3_801);
    record_losses(&mut g, 1, 3, 0);
    g.turn += 1;
    ai.war_policy_observe(&g, 0);
    ai.retarget(VictoryTarget::Domination);
    assert!(ai.war_policy_peace(&g, 0, 1).is_some());

    let target = city_of(&g, 1, at(24, 8));
    let soldier = g.player_unit_ids(0)[0];
    let original = g.units[&soldier].pos;
    g.units.get_mut(&soldier).unwrap().pos = at(21, 8);
    g.cities.get_mut(&target).unwrap().hp = 160;
    ai.sieges.insert(
        target,
        super::super::siege_train::Siege {
            stage: SiegeStage::Reduce,
            taker: None,
            entered: g.turn,
            assessed: g.turn,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_none(),
        "the live siege continues"
    );

    g.cities.get_mut(&target).unwrap().hp = 200;
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_none(),
        "a recent reduction keeps its short grace even after repairs"
    );
    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        ..conquest(&g, Some(target))
    };
    ai.advanced_diplomacy(&mut g, 0, &recovery);
    assert!(
        !ai.peace_offers.contains(&1),
        "recovery must not abandon a recent capital reduction"
    );
    // The fixture's Scout watches from beside the city; it goes home too,
    // and the seat keeps what it last saw there, as every turn records it.
    ai.belief.observe(&g, 0);
    let scout = *g.player_unit_ids(0).last().unwrap();
    g.units.get_mut(&soldier).unwrap().pos = original;
    g.units.get_mut(&scout).unwrap().pos = at(4, 9);
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_some(),
        "the army must remain nearby"
    );
    g.units.get_mut(&soldier).unwrap().pos = at(21, 8);
    g.units.get_mut(&scout).unwrap().pos = at(22, 8);
    g.turn += g.standard_duration(12) + 1;
    ai.sieges.get_mut(&target).unwrap().assessed = g.turn;
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_some(),
        "the grace period ends"
    );

    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities.get_mut(&target).unwrap().wall_hp = 99;
    assert!(ai.war_policy_peace(&g, 0, 1).is_some());
    g.cities.get_mut(&target).unwrap().wall_hp = 70;
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_none(),
        "a real breach must not be abandoned on the short stage clock"
    );
    g.turn = ai.sieges[&target].entered + g.standard_duration(80) + 1;
    ai.sieges.get_mut(&target).unwrap().assessed = g.turn;
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_some(),
        "even a breached siege has a finite commitment"
    );

    ai.sieges.get_mut(&target).unwrap().entered = g.turn;
    ai.retarget(VictoryTarget::Science);
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_some(),
        "other lanes get no grace"
    );
}

/// `board-ignores-the-faith-war`: our own faith war on a third major
/// holds the board's declaration with the gene off and not with it on.
#[test]
fn our_faith_war_does_not_hold_the_board_declaration() {
    let mut g = flat_board(35, &[at(6, 8), at(20, 8), at(30, 14)]);
    war(&mut g, 0, 2);
    let plan = conquest(&g, Some(city_of(&g, 1, at(20, 8))));
    let mut ai = on();
    ai.enable_faith_strike_wipes_the_spreaders();
    ai.faith_war_before_the_flip_war = Some(super::super::faith_war_before_the_flip::FaithWar {
        rival: 2,
        opened: 55,
        spreader_seen: 59,
    });
    let Some(Err(reason)) = ai.war_policy_declaration(&g, 0, 1, &plan) else {
        panic!("off: the faith war still holds the declaration");
    };
    assert!(reason.contains("another major war"), "off: {reason}");
    ai.enable_board_ignores_the_faith_war();
    let verdict = ai.war_policy_declaration(&g, 0, 1, &plan);
    assert!(
        !matches!(&verdict, Some(Err(reason)) if reason.contains("another major war")),
        "on: {verdict:?}"
    );
    // A war that is not our faith war still holds it.
    ai.faith_war_before_the_flip_war = None;
    let Some(Err(reason)) = ai.war_policy_declaration(&g, 0, 1, &plan) else {
        panic!("a real second front must hold the declaration");
    };
    assert!(reason.contains("another major war"), "{reason}");
}

#[test]
fn heavily_outgunned_non_domination_seat_offers_board_peace_before_losses_with_frozen_parity() {
    let (mut g, mut ai) = defended_front(3_809);
    // Add 4 enemy knights so our power falls below 0.33x (>3:1 outgunned)
    // while tide is still 0 (no losses yet).
    for pos in [at(21, 7), at(21, 9), at(19, 7), at(19, 9)] {
        spawn(&mut g, "knight", 1, pos);
    }
    ai.retarget(VictoryTarget::Science);
    let reason = ai
        .war_policy_peace(&g, 0, 1)
        .expect("heavily outgunned planning Science seat offers peace before taking losses");
    assert!(reason.contains("heavily outgunned"), "{reason}");

    // Domination seats still fight on the board terms.
    ai.retarget(VictoryTarget::Domination);
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_none(),
        "Domination seat stays on the board tide/defend terms"
    );

    // Frozen rival preserves legacy behavior even on Science.
    ai.retarget(VictoryTarget::Science);
    ai.set_rival_rules_frozen();
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_none(),
        "frozen rival preserves legacy war-policy peace terms"
    );
}

#[test]
fn peaceful_lane_exits_moderately_outgunned_unfeasible_board_war() {
    let (g, mut ai) = defended_front(3_810);
    // 3 warriors vs 6 warriors (~0.50x power, below 0.62x peaceful threshold).
    ai.retarget(VictoryTarget::Science);
    assert!(
        ai.war_policy_peace(&g, 0, 1).is_some(),
        "planning Science seat offers peace at ~0.50x power when no siege is feasible"
    );
}

#[test]
fn large_nobarb_peaceful_and_adaptive_seats_exit_distant_feasible_phony_war_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 3_811, 250, 0, false);
    g.barb_pid = None;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let home = g.found_city_for(0, (10, 10), None);
    let _far = g.found_city_for(1, (40, 10), None);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    war(&mut g, 0, 1);
    // Give seat 0 a large home garrison (so a distant un-walled city reads
    // `feasible == true`), with no enemy units anywhere near home and no
    // active siege on rival 1.
    for pos in [(10, 11), (11, 10), (9, 10), (10, 9), (11, 11), (9, 11)] {
        spawn(&mut g, "knight", 0, pos);
    }
    let mut adaptive = on();
    adaptive.victory_target = None;
    adaptive.victory_planning = true;
    assert!(
        adaptive.war_policy_siege_against(&g, 0, 1).0,
        "fixture: distant un-walled city is nominally feasible"
    );
    assert!(
        adaptive.war_policy_peace(&g, 0, 1).is_some(),
        "large No-Barbarians Adaptive seat exits distant phony war with no front or siege"
    );

    // Culture and Religion seats also exit threatened-city danger truce early
    // on large No-Barbarians boards while frozen and Barbarian-on seats keep
    // legacy parity.
    let mut culture = on();
    culture.retarget(VictoryTarget::Culture);
    assert!(culture.war_policy_peace(&g, 0, 1).is_some());

    // Domination seats still prosecute feasible wars.
    let mut dom = on();
    dom.retarget(VictoryTarget::Domination);
    assert!(dom.war_policy_peace(&g, 0, 1).is_none());

    // Frozen rivals and Barbarian-on boards preserve exact legacy behavior.
    let mut frozen = adaptive.clone();
    frozen.set_rival_rules_frozen();
    assert!(frozen.war_policy_peace(&g, 0, 1).is_none());

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(5);
    assert!(adaptive.war_policy_peace(&with_barbs, 0, 1).is_none());

    // A Domination seat in Recovery (not targeting rival 1) also exits a
    // distant phony war on large No-Barbarians boards while frozen and
    // Barbarian-on seats keep legacy parity.
    let mut dom_rec = dom.clone();
    dom_rec.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: Some(home),
        desired_cities: 6,
        assessed_turn: g.turn,
    });
    assert!(
        dom_rec.war_policy_peace(&g, 0, 1).is_some(),
        "Domination seat in Recovery exits distant un-sieged phony war on large No-Barbarians board"
    );
    let mut dom_rec_frozen = dom_rec.clone();
    dom_rec_frozen.set_rival_rules_frozen();
    assert!(dom_rec_frozen.war_policy_peace(&g, 0, 1).is_none());
    assert!(dom_rec.war_policy_peace(&with_barbs, 0, 1).is_none());
}

#[test]
fn large_nobarb_peaceful_lane_exits_unfeasible_war_with_local_contact_and_routs_for_tribute_with_parity(
) {
    let mut g = Game::new_full(6, 74, 46, 7_823, 250, 0, false);
    g.barb_pid = None;
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let _home = g.found_city_for(0, (10, 10), None);
    let enemy_city = g.found_city_for(1, (30, 10), None);
    g.cities
        .get_mut(&enemy_city)
        .unwrap()
        .buildings
        .push(crate::name!("renaissance_walls"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    war(&mut g, 0, 1);
    // Seat 0 holds one Warrior while rival 1 holds two Swordsmen within 10 tiles
    // of home (so `home_war_contact_within` is true and no siege is feasible,
    // with rival power ~2x ours — below the legacy 2.5x tribute bar).
    spawn(&mut g, "warrior", 0, (10, 10));
    spawn(&mut g, "swordsman", 1, (15, 10));
    spawn(&mut g, "swordsman", 1, (16, 10));
    let observed = std::sync::Arc::make_mut(&mut g.observed_military_power);
    observed.insert(0, 100.0);
    observed.insert(1, 200.0);

    let mut sci = on();
    sci.retarget(VictoryTarget::Science);
    assert!(
        !sci.war_policy_siege_against(&g, 0, 1).0,
        "fixture: siege against walled enemy city is unfeasible"
    );
    assert!(
        sci.war_policy_peace(&g, 0, 1).is_some(),
        "large No-Barbarians Science seat exits unfeasible war even with enemy soldiers within 10 tiles"
    );
    assert!(
        sci.is_routed_for_outmatched_peace(&g, 0, 1, 100.0),
        "large No-Barbarians peaceful seat offers tribute peace when outgunned at 0.5x"
    );

    // Domination seat, frozen rival, and Barbarian-active board preserve legacy
    // 2.5x tribute gate.
    let mut dom = on();
    dom.retarget(VictoryTarget::Domination);
    assert!(!dom.is_routed_for_outmatched_peace(&g, 0, 1, 100.0));

    let mut frozen = sci.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.is_routed_for_outmatched_peace(&g, 0, 1, 100.0));

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(5);
    assert!(!sci.is_routed_for_outmatched_peace(&with_barbs, 0, 1, 100.0));
}
