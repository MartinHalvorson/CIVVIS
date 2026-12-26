use super::*;
use crate::hex::offset_to_axial as at;
use crate::name;

fn front() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(4, 40, 24, 735_003, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    g.current = 0;
    g.turn = 175;
    for p in 0..4 {
        g.players[p].team = Some(usize::from(p != 0));
        if p != 0 {
            g.record_contact(0, p);
            g.at_war.insert((0, p));
        }
    }
    g.found_city_for(0, at(4, 10), None);
    let first = g.found_city_for(1, at(10, 10), None);
    let town = g.found_city_for(1, at(10, 16), None);
    g.cities.get_mut(&first).unwrap().owner = 0;
    let next = g.found_city_for(2, at(20, 10), None);
    g.found_city_for(3, at(32, 18), None);
    g.spawn_test_unit("infantry", 2, at(21, 10));
    g.spawn_test_unit("infantry", 3, at(33, 18));
    let taker = g.spawn_test_unit("tank", 0, at(12, 10));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    // The third capital has not yet been explored.
    g.players[0].explored.remove(&at(32, 18));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_domination_capital_focus();
    ai.belief.observe(&g, 0);
    (g, ai, town, next, taker)
}

#[test]
fn the_army_leaves_the_beaten_rival_for_the_next_capital() {
    let (g, mut ai, town, next, _) = front();
    ai.disable_domination_capital_focus();
    let old = ai.assess(&g, 0);
    assert_eq!(old.strategy, GrandStrategy::Conquest);
    assert_eq!((old.target_player, old.target_city), (Some(1), Some(town)));
    ai.enable_domination_capital_focus();
    let new = ai.assess(&g, 0);
    assert_eq!((new.target_player, new.target_city), (Some(2), Some(next)));
    ai.forced_target_player = Some(1);
    assert_eq!(ai.assess(&g, 0).target_city, Some(town));
}

#[test]
fn a_nearly_taken_town_an_unseen_destination_or_no_taker_keeps_the_old_front() {
    let (g, ai, town, next, taker) = front();
    let target = |g: &Game| ai.next_capital_after_capture(g, 0, &ai.field(g, 0), 1, Some(town));
    assert_eq!(target(&g), Some((2, next)));
    for reason in [
        "town", "unseen", "wounded", "walls", "peace", "lost", "no route",
    ] {
        let mut g = g.clone();
        match reason {
            "town" => g.cities.get_mut(&town).unwrap().hp = 30,
            "unseen" => {
                g.players[0].explored.remove(&g.cities[&next].pos);
            }
            "wounded" => g.units.get_mut(&taker).unwrap().hp = 35,
            "walls" => g.cities.get_mut(&next).unwrap().wall_hp = 300,
            "peace" => {
                g.at_war.remove(&(0, 2));
            }
            "lost" => {
                let id = g.city_at(at(10, 10)).unwrap();
                g.cities.get_mut(&id).unwrap().owner = 1;
            }
            "no route" => {
                let pos = g.cities[&next].pos;
                for p in g.nbrs(pos) {
                    g.map.tiles.get_mut(&p).unwrap().terrain = name!("mountain");
                }
            }
            _ => unreachable!(),
        }
        assert_eq!(target(&g), None, "{reason}");
    }
}

#[test]
fn a_reserved_escort_cannot_also_be_the_only_capturer() {
    let (g, mut ai, town, _, taker) = front();
    ai.settler_guards.insert(100, taker);
    assert!(ai
        .next_capital_after_capture(&g, 0, &ai.field(&g, 0), 1, Some(town))
        .is_none());
}

#[test]
fn a_walled_objective_needs_an_answer_to_the_walls() {
    let (mut g, ai, town, next, _) = front();
    let target = |g: &Game| ai.next_capital_after_capture(g, 0, &ai.field(g, 0), 1, Some(town));
    g.cities.get_mut(&next).unwrap().wall_hp = 300;
    let gun = g.spawn_test_unit("artillery", 0, at(14, 10));
    assert_eq!(target(&g), Some((2, next)));
    g.remove_unit(gun);
    g.spawn_test_unit("bomber", 0, at(10, 10));
    assert_eq!(target(&g), None);
    let second = g.spawn_test_unit("bomber", 0, at(4, 10));
    assert!(g.unit_attack_range(second) < g.wdist(at(4, 10), g.cities[&next].pos));
    // The city at (10,10) already hosts the first Bomber.
    assert_eq!(target(&g), None);
    let base = at(14, 14);
    g.found_city_for(0, base, None);
    assert!(g
        .legal_doctrine_actions(0, second)
        .contains(&Action::AirRebase {
            unit: second,
            to: base
        }));
    assert_eq!(target(&g), Some((2, next)));
    let fighter = g.spawn_test_unit("fighter", 0, base);
    assert_eq!(target(&g), None);
    g.remove_unit(fighter);
    g.remove_unit(second);
    g.spawn_test_unit("bomber", 0, base);
    assert_eq!(target(&g), Some((2, next)));
}

#[test]
fn a_second_known_capital_beats_waiting_for_guns_at_the_first() {
    let (mut g, ai, town, next, _) = front();
    g.cities.get_mut(&next).unwrap().wall_hp = 300;
    let other = g.city_at(at(32, 18)).unwrap();
    g.players[0].explored.insert(g.cities[&other].pos);
    assert_eq!(
        ai.next_capital_after_capture(&g, 0, &ai.field(&g, 0), 1, Some(town)),
        Some((3, other))
    );
}

#[test]
fn a_strike_at_range_counts_only_with_new_damage_and_a_ground_route() {
    use crate::ai::advanced::commitments::CAPTURE_GO_TURNS;
    use crate::game::Action;
    let (mut g, mut ai, _, next, taker) = front();
    let target = g.cities[&next].pos;
    let aircraft = g.spawn_test_unit("bomber", 0, at(10, 10));
    // Supply sight without a military unit in the attendance ring.
    g.spawn_test_unit("builder", 0, at(19, 10));
    ai.enable_capture_go_or_stand_down();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(2),
        target_city: Some(next),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    });
    for _ in 0..CAPTURE_GO_TURNS {
        ai.reconcile_commitments(&mut g, 0);
        g.turn += 1;
    }
    assert!(!ai.capture_stood_down_holds(&g, next));
    let hit = Action::AirStrike {
        unit: aircraft,
        target,
    };
    assert!(g.legal_doctrine_actions(0, aircraft).contains(&hit));
    // Run each counterfactual from the final boundary before the stand-down.
    for case in [
        "support",
        "idle",
        "no route",
        "already hit",
        "healing",
        "off",
    ] {
        let mut g = g.clone();
        let mut ai = ai.clone();
        if case == "off" {
            ai.disable_capture_go_or_stand_down();
        }
        let mut watch = ai.watch_capture(&g);
        assert_eq!(watch.is_none(), case == "off");
        if case == "no route" {
            g.remove_unit(taker);
        }
        if case == "idle" {
            g.cities.get_mut(&next).unwrap().hp = 50;
        } else {
            g.apply(0, &hit).unwrap();
            assert!(g.cities[&next].hp < CITY_MAX_HP);
        }
        if case == "already hit" {
            watch = ai.watch_capture(&g);
        }
        if case == "healing" {
            g.cities.get_mut(&next).unwrap().hp = CITY_MAX_HP;
        }
        ai.reconcile_after_orders(&mut g, 0, watch);
        assert_eq!(
            ai.capture_stood_down_holds(&g, next),
            !matches!(case, "support" | "off"),
            "{case}"
        );
    }
}
