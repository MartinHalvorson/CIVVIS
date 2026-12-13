use super::*;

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
