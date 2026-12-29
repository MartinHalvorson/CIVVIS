//! The fixture can see both sides. The player chooses from fresh
//! observations. Resolve the actual attacks to check the result.
use super::*;
use crate::game::{ActionGate, GameOptions};
use crate::setup::{BaseRuleset, TurnStructure};

const HOME: Pos = (4, 10);
const TARGET: Pos = (13, 10);
const NEAR: Pos = (12, 10);
const BACK: Pos = (11, 10);

fn board() -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        handicap_exempt: (0..3).collect(),
        ..GameOptions::new(3, 36, 20, 42452, 250, 0)
    });
    g.duel_trades = Some(DuelTrades::CplFfa);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for t in g.map.tiles.values_mut() {
        *t = crate::world::Tile::new(t.pos);
        t.terrain = crate::name!("grassland");
    }
    g.place_city(0, HOME, None);
    let target = g.place_city(1, TARGET, None);
    g.place_city(1, (19, 10), None);
    g.place_city(2, (25, 10), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.at_war.insert((0, 1));
    g.turn = 45;
    g.current = 0;
    (g, target)
}

fn breach() -> (Game, u32, u32) {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    let soldier = g.spawn_test_unit("warrior", 0, NEAR);
    (g, cid, soldier)
}

#[test]
fn a_visible_breach_is_taken_before_more_shots_and_the_turn_stays_open() {
    let (mut g, cid, soldier) = breach();
    g.spawn_test_unit("archer", 0, BACK);
    let start = g.log.len();
    let result = assault(&mut g, 0, 8);
    assert_eq!(
        result,
        AssaultReport {
            attempted: 1,
            applied: 1,
            melee: 1,
            ..Default::default()
        }
    );
    assert_eq!(g.cities[&cid].owner, 0);
    assert_eq!(g.log.len(), start + 1);
    assert_eq!(
        g.log.last(),
        Some(&(
            0,
            Action::Attack {
                unit: soldier,
                target: TARGET
            }
        ))
    );
    assert_eq!(g.current, 0);
}

#[test]
fn ranged_fire_before_melee_converts_a_capture_in_two_inputs() {
    let (mut g, cid) = board();
    let sword = g.spawn_test_unit("warrior", 0, NEAR);
    let bow = g.spawn_test_unit("crossbowman", 0, BACK);
    let hit = Action::Attack {
        unit: sword,
        target: TARGET,
    };
    let shot = Action::Ranged {
        unit: bow,
        target: TARGET,
    };
    // Pick a health band in which neither soldier can do it alone.
    // Different civilization bonuses can change the exact threshold.
    let mut found = false;
    for hp in (20..=160).step_by(5) {
        g.cities.get_mut(&cid).unwrap().hp = hp;
        let mut direct = g.clone();
        direct.apply(0, &hit).unwrap();
        if direct.cities[&cid].owner == 0 {
            continue;
        }
        let mut both = g.clone();
        both.apply(0, &shot).unwrap();
        both.apply(0, &hit).unwrap();
        if both.cities[&cid].owner == 0 {
            found = true;
            break;
        }
    }
    assert!(found);
    let mut short = g.clone();
    assert_eq!(assault(&mut short, 0, 1).ranged, 1);
    assert_eq!(short.cities[&cid].owner, 1);
    let start = g.log.len();
    let outcome = assault(&mut g, 0, 2);
    assert_eq!((outcome.applied, outcome.ranged, outcome.melee), (2, 1, 1));
    assert_eq!(
        g.log.since(start).cloned().collect::<Vec<_>>(),
        vec![(0, shot), (0, hit)]
    );
    assert_eq!(g.cities[&cid].owner, 0);
}

#[test]
fn a_rider_approaches_one_seen_tile_then_rechecks_the_capture() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    let horse = g.spawn_test_unit("horseman", 0, BACK);
    g.spawn_test_unit("archer", 0, (11, 11));
    let before = g.player_decision_view(0);
    let mut first = g.clone();
    assert_eq!(assault(&mut first, 0, 1).approaches, 1);
    let at = first.units[&horse].pos;
    assert_eq!(before.wdist(at, BACK), 1);
    assert_eq!(before.wdist(at, TARGET), 1);
    assert!(before.player_visibility(0).contains(&at));
    assert!(before.legal_actions(0).contains(&Action::Move {
        unit: horse,
        to: at
    }));
    let result = assault(&mut g, 0, 8);
    assert_eq!((result.approaches, result.melee, result.refused), (1, 1, 0));
    assert_eq!(g.cities[&cid].owner, 0);
}

#[test]
fn solo_troops_do_not_start_an_assault_on_a_healthy_city() {
    for (kind, pos) in [("warrior", NEAR), ("archer", BACK), ("horseman", BACK)] {
        let (mut g, _) = board();
        g.spawn_test_unit(kind, 0, pos);
        assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    }
}

#[test]
fn the_last_hit_point_is_not_spent_on_an_unwinnable_exchange() {
    let (mut g, _) = board();
    let melee = g.spawn_test_unit("warrior", 0, NEAR);
    g.units.get_mut(&melee).unwrap().hp = 1;
    g.spawn_test_unit("tank", 1, TARGET);
    g.spawn_test_unit("archer", 0, BACK);
    assert!(g.legal_actions(0).contains(&Action::Attack {
        unit: melee,
        target: TARGET
    }));
    let r = assault(&mut g, 0, 8);
    assert_eq!((r.ranged, r.melee), (1, 0));
    assert_eq!(g.units[&melee].hp, 1);
}

#[test]
fn eight_applied_orders_leave_the_remaining_shooters_for_the_ordinary_seat() {
    let (mut g, _) = board();
    g.spawn_test_unit("tank", 1, TARGET);
    g.spawn_test_unit("warrior", 0, NEAR);
    for at in g.wdisk(TARGET, 2) {
        if g.wdist(at, TARGET) == 2 {
            g.spawn_test_unit("archer", 0, at);
        }
    }
    let before = g.log.len();
    let r = assault(&mut g, 0, usize::MAX);
    assert_eq!((r.attempted, r.applied, r.ranged, r.refused), (8, 8, 8, 0));
    assert_eq!(g.log.len(), before + 8);
    assert!(g
        .legal_actions(0)
        .iter()
        .any(|a| matches!(a, Action::Ranged { target: TARGET, .. })));
}

#[test]
fn civilian_escorts_and_linked_units_do_not_leave_for_a_free_capture() {
    for kind in ["settler", "builder"] {
        let (mut g, _, _) = breach();
        g.spawn_test_unit(kind, 0, NEAR);
        assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    }
    let (mut g, _, soldier) = breach();
    let medic = g.spawn_test_unit("medic", 0, NEAR);
    g.units.get_mut(&soldier).unwrap().linked_to = Some(medic);
    g.units.get_mut(&medic).unwrap().linked_to = Some(soldier);
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
}

#[test]
fn another_own_city_under_attack_keeps_its_adjacent_soldier() {
    let (mut g, _) = board();
    let town = (10, 10);
    g.place_city(0, town, None);
    let id = g.spawn_test_unit("horseman", 0, BACK);
    g.spawn_test_unit("archer", 0, (11, 11));
    assert!(field_army(&g.player_decision_view(0), 0).contains(&id));
    g.spawn_test_unit("swordsman", 1, (9, 10));
    assert!(!field_army(&g.player_decision_view(0), 0).contains(&id));
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
}

#[test]
fn neither_a_garrison_nor_a_naval_or_air_unit_is_recruited() {
    let (mut g, cid) = board();
    g.place_city(0, BACK, None);
    g.spawn_test_unit("crossbowman", 0, BACK);
    g.spawn_test_unit("bomber", 0, HOME);
    g.map.tiles.get_mut(&NEAR).unwrap().terrain = crate::name!("coast");
    let galley = g.spawn_test_unit("galley", 0, NEAR);
    g.cities.get_mut(&cid).unwrap().hp = 0;
    assert!(g.legal_actions(0).contains(&Action::Attack {
        unit: galley,
        target: TARGET
    }));
    assert!(field_army(&g.player_decision_view(0), 0).is_empty());
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
}

#[test]
fn orders_require_a_current_major_war_and_the_private_profile() {
    let (g, _, _) = breach();
    for profile in [None, Some(DuelTrades::Ppl), Some(DuelTrades::RoyalRumble)] {
        let mut other = g.clone();
        other.duel_trades = profile;
        assert_eq!(assault(&mut other, 0, 8), AssaultReport::default());
    }
    let mut g = g;
    let mark = g.log.len();
    assert_eq!(assault(&mut g, 0, 0), AssaultReport::default());
    assert_eq!(assault(&mut g, 1, 8), AssaultReport::default());
    assert_eq!(assault(&mut g, usize::MAX, 8), AssaultReport::default());
    let home = g.city_at(HOME).unwrap();
    g.cities.get_mut(&home).unwrap().captured_from = Some(1);
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    g.cities.get_mut(&home).unwrap().captured_from = None;
    g.at_war.clear();
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    g.at_war.insert((0, 2));
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    assert_eq!(g.log.len(), mark);
}

#[derive(Debug, Clone)]
struct Refused;
impl ActionGate for Refused {
    fn refuses(&mut self, _: &mut Game, _: usize, _: &Action) -> Option<&'static str> {
        Some("position changed")
    }
    fn clone_box(&self) -> Box<dyn ActionGate> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

#[test]
fn a_refusal_spends_one_input_and_stops_the_attack() {
    let (mut g, cid, _) = breach();
    g.spawn_test_unit("warrior", 0, (13, 9));
    let before = g.log.len();
    g.host_gate = Some(Box::new(Refused));
    assert_eq!(
        assault(&mut g, 0, 8),
        AssaultReport {
            attempted: 1,
            refused: 1,
            ..Default::default()
        }
    );
    assert_eq!(g.cities[&cid].owner, 1);
    assert_eq!(g.log.len(), before);
}

#[test]
fn never_seen_terrain_hidden_reinforcements_and_the_die_do_not_guide_an_approach() {
    let (mut g, _) = board();
    g.spawn_test_unit("horseman", 0, BACK);
    g.spawn_test_unit("archer", 0, (11, 11));
    let mut altered = g.clone();
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| {
            g.wdist(*p, TARGET) > 6
                && !g.players[0].explored.contains(p)
                && !g.player_visibility(0).contains(p)
        })
        .unwrap();
    altered.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("plains");
    let hidden = altered.spawn_test_unit("tank", 1, far);
    altered.rng = crate::rng::Rng::new(47);
    let seen = altered.player_decision_view(0);
    assert!(!seen.units.contains_key(&hidden));
    assert_eq!(
        g.player_decision_view(0).map.tiles[&far].terrain,
        seen.map.tiles[&far].terrain
    );
    let opening = |mut game: Game| {
        assert_eq!(assault(&mut game, 0, 1).applied, 1);
        game.log.last().cloned()
    };
    assert_eq!(opening(g), opening(altered));
}

#[test]
fn defense_and_assault_share_the_same_short_allowance() {
    let (mut g, cid, _) = breach();
    let home = g.city_at(HOME).unwrap();
    g.cities.get_mut(&home).unwrap().hp = 0;
    g.spawn_test_unit("crossbowman", 0, HOME);
    let raider = g.spawn_test_unit("warrior", 1, (5, 10));
    g.units.get_mut(&raider).unwrap().hp = 8;
    let before = g.log.len();
    let defended = crate::ai::ffa_tactics::defend(&mut g, 0, 2);
    assert_eq!(defended.applied, 1);
    assert!(!g.units.contains_key(&raider));
    let attack = assault(&mut g, 0, 2 - defended.attempted);
    assert_eq!(attack.applied, 1);
    assert_eq!(g.log.len(), before + 2);
    assert_eq!(g.cities[&cid].owner, 0);
}

#[test]
fn an_observed_city_in_memory_is_not_an_order_to_advance() {
    let (mut g, cid) = board();
    g.set_fog_memory(true);
    g.cities.get_mut(&cid).unwrap().original_owner = 0;
    let remembered = g.remember_city(&g.cities[&cid]);
    g.players[0].remembered_cities.insert(cid, remembered);
    g.players[0].explored.insert(TARGET);
    g.spawn_test_unit("warrior", 0, (10, 10));
    g.spawn_test_unit("warrior", 0, (10, 11));
    let observed = g.player_decision_view(0);
    assert!(observed.cities.contains_key(&cid));
    assert!(!observed.player_visibility(0).contains(&TARGET));
    assert_eq!(recover(&mut g, 0, cid, 8), AssaultReport::default());
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
}

#[test]
fn a_returning_force_can_recover_a_town_an_enemy_actually_took() {
    let (mut g, _) = board();
    let town = (7, 10);
    let id = g.place_city(0, town, None);
    g.cities.get_mut(&id).unwrap().hp = 0;
    let taker = g.spawn_test_unit("warrior", 1, (8, 10));
    g.current = 1;
    g.apply(
        1,
        &Action::Attack {
            unit: taker,
            target: town,
        },
    )
    .unwrap();
    g.apply(1, &Action::KeepCity { city: id }).unwrap();
    assert_eq!(g.cities[&id].owner, 1);
    assert_eq!(g.cities[&id].original_owner, 0);
    g.apply(1, &Action::EndTurn).unwrap();
    for _ in 0..g.players.len() {
        if g.current == 0 {
            break;
        }
        g.apply(g.current, &Action::EndTurn).unwrap();
    }
    assert_eq!(g.current, 0);
    assert_eq!(g.cities[&id].owner, 1);
    g.spawn_test_unit("knight", 0, (6, 10));
    g.spawn_test_unit("crossbowman", 0, (5, 10));
    let mut direct = g.clone();
    let rescue = recover(&mut direct, 0, id, 4);
    assert_eq!(direct.cities[&id].owner, 0);
    assert_eq!(rescue.pillages, 0);
    let result = assault(&mut g, 0, 4);
    assert_eq!(rescue, result);
    assert_eq!((result.melee, result.refused), (1, 0));
    assert_eq!(g.cities[&id].owner, 0);
}

fn mine() -> (Game, u32, u32) {
    let (mut g, cid) = board();
    let tile = g.map.tiles.get_mut(&NEAR).unwrap();
    tile.improvement = Some(crate::name!("mine"));
    tile.owner_city = Some(cid);
    let soldier = g.spawn_test_unit("warrior", 0, NEAR);
    g.spawn_test_unit("warrior", 0, BACK);
    assert!(g
        .legal_actions(0)
        .contains(&Action::Pillage { unit: soldier }));
    (g, cid, soldier)
}

#[test]
fn a_supported_raid_earns_gold_but_never_delays_a_capture() {
    let (mut g, cid, soldier) = mine();
    let mut breach = g.clone();
    let gold = g.players[0].gold;
    assert_eq!(assault(&mut g, 0, 1).pillages, 1);
    assert_eq!(g.log.last(), Some(&(0, Action::Pillage { unit: soldier })));
    assert!(g.players[0].gold > gold);
    assert!(g.map.tiles[&NEAR].pillaged);

    breach.cities.get_mut(&cid).unwrap().hp = 0;
    let report = assault(&mut breach, 0, 1);
    assert_eq!((report.melee, report.pillages), (1, 0));
    assert_eq!(breach.cities[&cid].owner, 0);
    assert!(!breach.map.tiles[&NEAR].pillaged);
}

#[test]
fn troops_do_not_pillage_a_town_being_recovered() {
    for founded in [true, false] {
        let (mut g, cid, soldier) = mine();
        let town = g.cities.get_mut(&cid).unwrap();
        if founded {
            town.original_owner = 0;
        } else {
            town.occupied_from = Some(0);
        }
        assert!(g
            .legal_actions(0)
            .contains(&Action::Pillage { unit: soldier }));
        assert_eq!(assault(&mut g, 0, 8).pillages, 0);
        assert!(!g.map.tiles[&NEAR].pillaged);
    }
}

#[test]
fn a_distant_expedition_needs_a_town_to_recover() {
    let (mut g, _) = board();
    let far = (19, 10);
    let cid = g.city_at(far).unwrap();
    g.cities.get_mut(&cid).unwrap().hp = 0;
    let taker = g.spawn_test_unit("warrior", 0, (18, 10));
    assert!(g.legal_actions(0).contains(&Action::Attack {
        unit: taker,
        target: far
    }));
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    g.cities.get_mut(&cid).unwrap().original_owner = 0;
    assert_eq!(assault(&mut g, 0, 8).melee, 1);
    assert_eq!(g.cities[&cid].owner, 0);
}

#[test]
fn nearby_hostile_population_only_matters_if_the_town_is_known() {
    let (mut g, cid, _) = breach();
    let far = (19, 10);
    let rival = g.city_at(far).unwrap();
    g.cities.get_mut(&rival).unwrap().pop = 20;
    let view = g.player_decision_view(0);
    assert!(!view.cities.contains_key(&rival));
    assert!(on_frontier(&view, 0, cid));
    g.spawn_test_unit("scout", 0, (18, 10));
    let seen = g.player_decision_view(0);
    assert!(seen.cities.contains_key(&rival));
    assert!(!on_frontier(&seen, 0, cid));
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
}

#[test]
fn recovery_will_not_switch_to_a_second_visible_lost_town() {
    let (mut g, main, _) = breach();
    // Two different towns are open. The ordinary assault prefers the capital.
    g.cities.get_mut(&main).unwrap().original_owner = 0;
    let far = (19, 10);
    let lost = g.city_at(far).unwrap();
    let c = g.cities.get_mut(&lost).unwrap();
    c.hp = 0;
    c.occupied_from = Some(0);
    let guard = g.spawn_test_unit("warrior", 0, (18, 10));

    let mut general = g.clone();
    assert_eq!(assault(&mut general, 0, 8).melee, 1);
    assert_eq!(general.cities[&main].owner, 0);
    assert_eq!(general.cities[&lost].owner, 1);

    let before = g.log.len();
    let result = recover(&mut g, 0, lost, usize::MAX);
    assert_eq!((result.attempted, result.melee), (1, 1));
    assert_eq!(g.log.len(), before + 1);
    assert_eq!(
        g.log.last(),
        Some(&(
            0,
            Action::Attack {
                unit: guard,
                target: far
            }
        ))
    );
    assert_eq!(g.cities[&main].owner, 1);
    assert_eq!(g.cities[&lost].owner, 0);
    assert_eq!(g.current, 0);
}

#[test]
fn a_stale_or_wrong_recovery_request_has_no_fallback() {
    let (mut g, enemy, _) = breach();
    let own = g.city_at(HOME).unwrap();
    let before = g.log.len();
    for invalid in [enemy, own, u32::MAX] {
        assert_eq!(recover(&mut g, 0, invalid, 8), AssaultReport::default());
    }
    assert_eq!(g.log.len(), before);
    assert_eq!(assault(&mut g, 0, 8).melee, 1);
}

#[test]
fn recovery_needs_a_local_taker_and_keeps_the_escort() {
    let (mut g, enemy) = board();
    g.cities.get_mut(&enemy).unwrap().original_owner = 0;
    g.spawn_test_unit("crossbowman", 0, BACK);
    let empty = AssaultReport::default();
    assert_eq!(recover(&mut g, 0, enemy, 8), empty);
    g.spawn_test_unit("knight", 0, NEAR);
    g.spawn_test_unit("settler", 0, NEAR);
    assert_eq!(recover(&mut g, 0, enemy, 8), empty);
    g.cities.get_mut(&enemy).unwrap().hp = 0;
    assert_eq!(recover(&mut g, 0, enemy, 8), empty);
}

#[test]
fn recovery_respects_the_same_guardrails_before_issuing_an_order() {
    let (mut g, cid, _) = breach();
    g.cities.get_mut(&cid).unwrap().original_owner = 0;
    let before = g.log.len();
    let empty = AssaultReport::default();
    assert_eq!(recover(&mut g, 0, cid, 0), empty);
    assert_eq!(recover(&mut g, 1, cid, 8), empty);
    assert_eq!(recover(&mut g, usize::MAX, cid, 8), empty);
    g.duel_trades = None;
    assert_eq!(recover(&mut g, 0, cid, 8), empty);
    g.duel_trades = Some(DuelTrades::CplFfa);
    g.at_war.clear();
    assert_eq!(recover(&mut g, 0, cid, 8), empty);
    assert_eq!(g.log.len(), before);
    g.at_war.insert((0, 1));
    assert_eq!(recover(&mut g, 0, cid, 1).melee, 1);
}

#[test]
fn recovery_does_not_divert_to_a_profitable_nearby_raid() {
    let (mut g, cid, soldier) = mine();
    let neighbor = g.city_at((19, 10)).unwrap();
    g.map.tiles.get_mut(&NEAR).unwrap().owner_city = Some(neighbor);
    g.cities.get_mut(&cid).unwrap().original_owner = 0;
    // The nearby enemy mine pays gold but belongs to a different town.
    g.spawn_test_unit("scout", 0, (18, 10));
    let v = g.player_decision_view(0);
    assert!(raid_value(&v, 0, cid, soldier).is_some());
    let result = recover(&mut g, 0, cid, 8);
    assert_eq!(result.pillages, 0);
    assert!(!g.map.tiles[&NEAR].pillaged);
}

fn column() -> (Game, u32, u32) {
    let (mut g, city) = board();
    let rider = g.spawn_test_unit("knight", 0, NEAR);
    g.spawn_test_unit("horseman", 0, BACK);
    assert_eq!(assault(&mut g.clone(), 0, 1).melee, 1);
    (g, city, rider)
}

#[test]
fn aircraft_deter_an_uncovered_assault_but_a_ground_escort_protects_the_rider() {
    let (mut g, _, _) = column();
    let aircraft = g.spawn_test_unit("biplane", 1, TARGET);
    let mut enemy = g.clone();
    enemy.current = 1;
    let hit = Action::AirStrike {
        unit: aircraft,
        target: NEAR,
    };
    assert!(enemy.legal_actions(1).contains(&hit));
    enemy.apply(1, &hit).unwrap();
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());

    g.spawn_test_unit("anti_air_gun", 0, BACK);
    assert_eq!(assault(&mut g, 0, 1).melee, 1);
}

#[test]
fn a_fighter_must_be_on_patrol_near_the_column_to_cover_it() {
    let (mut g, _, _) = column();
    let base = (9, 10);
    g.place_city(0, base, None);
    let fighter = g.spawn_test_unit("fighter", 0, base);
    g.spawn_test_unit("biplane", 1, TARGET);
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());
    g.apply(
        0,
        &Action::AirPatrol {
            unit: fighter,
            to: BACK,
        },
    )
    .unwrap();
    assert_eq!(assault(&mut g, 0, 1).melee, 1);
}

#[test]
fn a_hidden_or_out_of_range_plane_does_not_redirect_the_attack() {
    for (kind, visible) in [("jet_bomber", false), ("biplane", true)] {
        let (mut g, _, _) = column();
        let far = (19, 10);
        let plane = g.spawn_test_unit(kind, 1, far);
        if visible {
            g.spawn_test_unit("scout", 0, (18, 10));
        }
        let v = g.player_decision_view(0);
        assert_eq!(v.units.contains_key(&plane), visible);
        assert_eq!(g.wdist(NEAR, far) > g.unit_attack_range(plane), visible);
        assert_eq!(assault(&mut g, 0, 1).melee, 1);
    }
}

#[test]
fn an_unanswered_frigate_deters_the_column_until_a_legal_shot_covers_it() {
    let (mut g, _, _) = column();
    let near_ship = (12, 11);
    let escort = (13, 11);
    for pos in [near_ship, escort] {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    let ship = g.spawn_test_unit("frigate", 1, near_ship);
    let mut enemy = g.clone();
    enemy.current = 1;
    let hit = Action::Ranged {
        unit: ship,
        target: NEAR,
    };
    assert!(enemy.legal_actions(1).contains(&hit));
    enemy.apply(1, &hit).unwrap();
    assert_eq!(assault(&mut g, 0, 8), AssaultReport::default());

    let support = g.spawn_test_unit("frigate", 0, escort);
    let cover = Action::Ranged {
        unit: support,
        target: near_ship,
    };
    assert!(g.legal_actions(0).contains(&cover));
    let mut exhausted = g.clone();
    exhausted.units.get_mut(&support).unwrap().attacks_left = 0;
    assert!(!exhausted.legal_actions(0).contains(&cover));
    assert_eq!(assault(&mut exhausted, 0, 8), AssaultReport::default());
    assert_eq!(assault(&mut g, 0, 1).melee, 1);
}

#[test]
fn naval_fire_needs_a_clear_line_of_sight() {
    let (mut g, _, rider) = column();
    let at = (12, 12);
    let blocker = (12, 11);
    g.map.tiles.get_mut(&at).unwrap().terrain = crate::name!("coast");
    let ship = g.spawn_test_unit("frigate", 1, at);
    g.spawn_test_unit("scout", 0, (13, 11));
    let open = g.player_decision_view(0);
    assert!(open.units.contains_key(&ship));
    assert!(unopposed(&open, &[ship], &[], rider, NEAR));
    g.map.tiles.get_mut(&blocker).unwrap().terrain = crate::name!("mountain");
    let screened = g.player_decision_view(0);
    assert!(screened.units.contains_key(&ship));
    assert!(!screened.unit_has_line_of_sight(ship, NEAR));
    assert!(!unopposed(&screened, &[ship], &[], rider, NEAR));
    assert_eq!(assault(&mut g, 0, 1).melee, 1);
}

#[test]
fn a_returning_army_can_take_back_a_breached_town_under_fire() {
    let (mut g, cid, _) = breach();
    g.cities.get_mut(&cid).unwrap().original_owner = 0;
    g.spawn_test_unit("biplane", 1, TARGET);
    assert_eq!(recover(&mut g, 0, cid, 1).melee, 1);
    assert_eq!(g.cities[&cid].owner, 0);
}
