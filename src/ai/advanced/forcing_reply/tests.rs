use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

fn board(globe: bool) -> Game {
    let mut g = Game::new_full(2, 24, 18, 73_730_001, 120, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    if globe {
        g.map = crate::world::WorldMap::globe(5);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.district = None;
        tile.owner_city = None;
    }
    g.at_war.insert((0, 1));
    g.current = 0;
    g.speculative_clone()
}

#[test]
fn every_discarded_step_has_no_followup_on_the_moved_board() {
    for globe in [false, true] {
        let mut g = board(globe);
        let target = if globe {
            *g.map.tiles.keys().next().unwrap()
        } else {
            (7, 8)
        };
        g.spawn_test_unit("warrior", 1, target);
        let ring = |n| {
            g.wdisk(target, n)
                .into_iter()
                .filter(|&pos| g.wdist(pos, target) == n)
                .collect::<Vec<_>>()
        };
        let (two, three, four) = (ring(2), ring(3), ring(4));
        let melee = g.spawn_test_unit("warrior", 0, two[0]);
        let archer = g.spawn_test_unit("archer", 0, three[three.len() / 2]);
        let wide = g.spawn_test_unit("archer", 0, four[0]);
        let spent = g.spawn_test_unit("archer", 0, three[1]);
        g.units.get_mut(&spent).unwrap().attacks_left = 0;
        for id in [melee, archer, wide, spent] {
            g.units.get_mut(&id).unwrap().moves_left = 100.0;
        }
        let none = BTreeSet::new();
        let kept = AdvancedAi::forcing_approaches(&g, 0, target, &none).collect::<Vec<_>>();
        let mut useful = Vec::new();
        let mut skipped = 0;
        for unit in g.units.values().filter(|u| u.owner == 0) {
            let id = unit.id;
            for to in g.nbrs(unit.pos) {
                if !g.can_move(id, to) {
                    continue;
                }
                let mut moved = g.clone();
                moved.apply(0, &Action::Move { unit: id, to }).unwrap();
                let followups = AdvancedAi::forcing_attacks_to(&moved, 0, target, Some(id));
                if !followups.is_empty() {
                    useful.push((id, to));
                }
                if !kept.contains(&(id, to)) {
                    assert!(followups.is_empty(), "{id} at {to:?} can reply");
                    skipped += 1;
                }
            }
        }
        assert!(skipped > 0);
        assert!(useful.iter().any(|&(id, _)| id == melee));
        assert!(useful.iter().any(|&(id, _)| id == archer));
        assert_eq!(kept, useful);
        let direct = BTreeSet::from([archer]);
        assert!(AdvancedAi::forcing_approaches(&g, 0, target, &direct).all(|(id, _)| id == melee));
    }
}

#[test]
fn a_move_can_bring_siege_support_into_range() {
    let mut g = board(false);
    let (start, to, target) = ((6, 8), (7, 8), (10, 8));
    let id = g.spawn_test_unit("catapult", 0, start);
    g.spawn_test_unit("observation_balloon", 0, (8, 8));
    g.spawn_test_unit("warrior", 1, target);
    g.units.get_mut(&id).unwrap().moves_left = 100.0;
    assert_eq!(g.unit_attack_range(id), 2);
    assert_eq!(g.wdist(to, target), 3);
    assert!(
        AdvancedAi::forcing_approaches(&g, 0, target, &BTreeSet::new())
            .any(|step| step == (id, to))
    );
    g.apply(0, &Action::Move { unit: id, to }).unwrap();
    assert_eq!(g.unit_attack_range(id), 3);
    assert!(!AdvancedAi::forcing_attacks_to(&g, 0, target, Some(id)).is_empty());
}

// Exhaust the same candidates using a separate board per action, including
// every followup. Sort and extend even on the last ply as the old search did.
fn expanded(position: &Game, victim: u32, depth: usize) -> f64 {
    let Some(target) = position.units.get(&victim).filter(|_| depth > 0) else {
        return 0.0;
    };
    let attacker = |action: &Action| match action {
        Action::Attack { unit, .. }
        | Action::Ranged { unit, .. }
        | Action::AirStrike { unit, .. } => Some(*unit),
        _ => None,
    };
    let mut branches = Vec::new();
    let mut ids = BTreeSet::new();
    for attack in AdvancedAi::forcing_attacks_to(position, 0, target.pos, None) {
        let unit = attacker(&attack);
        ids.extend(unit);
        let mut branch = position.clone();
        if branch.apply(0, &attack).is_ok() {
            branches.push((attack, None, branch, unit));
        }
    }
    for (id, to) in AdvancedAi::forcing_approaches(position, 0, target.pos, &ids) {
        let movement = Action::Move { unit: id, to };
        let mut moved = position.clone();
        if moved.apply(0, &movement).is_err() {
            continue;
        }
        for followup in AdvancedAi::forcing_attacks_to(&moved, 0, target.pos, None) {
            if attacker(&followup) != Some(id) {
                continue;
            }
            let mut branch = moved.speculative_clone();
            if branch.apply(0, &followup).is_ok() {
                branches.push((movement.clone(), Some(followup), branch, Some(id)));
            }
        }
    }
    let mut scored = Vec::new();
    for (action, followup, branch, id) in branches {
        let loss = |uid: u32, bonus: i32| {
            let remaining = branch.units.get(&uid).map_or(-bonus, |unit| unit.hp);
            f64::from((position.units[&uid].hp - remaining).max(0))
        };
        let value = (loss(victim, 35) - 0.35 * id.map_or(0.0, |id| loss(id, 20))).max(0.0);
        let label = AdvancedAi::forcing_reply_label(&action, &followup);
        scored.push((value, label, branch));
    }
    scored.sort_by(|a, b| b.0.chip_cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(AdvancedAi::FORCING_REPLY_WIDTH)
        .map(|(value, _, next)| value + expanded(&next, victim, depth - 1))
        .fold(0.0_f64, f64::max)
}

#[test]
fn the_streamed_max_matches_full_ordering_with_ties_approaches_and_kills() {
    let pool = Arc::new(WorkPool::new(2));
    for globe in [false, true] {
        let mut g = board(globe);
        let center = if globe {
            *g.map.tiles.keys().next().unwrap()
        } else {
            (7, 8)
        };
        let victim = g.spawn_test_unit("warrior", 1, center);
        let ring = |n| {
            g.wdisk(center, n)
                .into_iter()
                .filter(|&p| g.wdist(p, center) == n)
                .collect::<Vec<_>>()
        };
        let (one, two, three) = (ring(1), ring(2), ring(3));
        let hybrid = g.spawn_test_unit("immortal", 0, one[0]);
        assert_eq!(
            AdvancedAi::forcing_attacks_to(&g, 0, center, Some(hybrid)).len(),
            2
        );
        assert!(AdvancedAi::forcing_attacks_to(&g, 1, center, Some(hybrid)).is_empty());
        assert!(AdvancedAi::forcing_attacks_to(&g, 0, center, Some(u32::MAX)).is_empty());
        for p in two.iter().take(4) {
            g.spawn_test_unit("archer", 0, *p);
        }
        g.spawn_test_unit("warrior", 0, *two.last().unwrap());
        g.spawn_test_unit("archer", 0, three[three.len() / 2]);
        for unit in g.units.values_mut() {
            unit.moves_left = 100.0;
        }
        assert!(
            AdvancedAi::forcing_attacks_to(&g, 0, center, None).len()
                > AdvancedAi::FORCING_REPLY_WIDTH
        );
        for hp in [100, 5] {
            g.units.get_mut(&victim).unwrap().hp = hp;
            for depth in [0, 1, 2] {
                let expected = expanded(&g, victim, depth);
                for workers in [None, Some(&pool)] {
                    let actual = AdvancedAi::forcing_reply_line(workers, &g, 0, victim, depth);
                    assert_eq!(actual.to_bits(), expected.to_bits(), "{globe} {hp} {depth}");
                }
                assert_eq!(g.units[&victim].hp, hp);
            }
        }
    }
}
