use super::*;
use crate::ai::VictoryTarget;
use crate::name;

fn fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 91919, 1000, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.found_city_for(0, (6, 12), None);
    g.found_city_for(0, (6, 18), None);
    let target = g.found_city_for(1, (18, 12), None);
    g.record_contact(0, 1);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.at_war.clear();
    g.at_war.insert((0, 1));
    g.turn = 30;
    g.current = 0;
    let uid = g.spawn_test_unit("archer", 0, (6, 12));
    let settler = g.spawn_test_unit("settler", 0, (6, 12));
    let spare = g.spawn_test_unit("warrior", 0, (7, 12));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.live_formationless_settler_shadow = true;
    ai.settler_targets.insert(settler, (12, 18));
    ai.city_target_floor = 6;
    ai.conquest_opening = Some(ConquestOpening {
        target: 1,
        city: target,
        opened: 19,
        preparing_since: Some(19),
        grace_until: None,
        rally: (15, 12),
        force: [uid].into_iter().collect(),
        assembled: Some(28),
        declared: Some(29),
        kills_at_war: 0,
        losses: 0,
        taken: 0,
    });
    ai.conquest_pin_the_campaign(&g);
    (g, ai, settler, uid, spare)
}

#[test]
fn existing_guard_is_not_stripped_from_its_settler() {
    let (mut g, mut ai, settler, shooter, _) = fixture();
    ai.bind_settler_guard(&g, settler, shooter);
    ai.stacked_escort_pace(&mut g, 0, settler);
    assert_eq!(ai.settler_guards.get(&settler), Some(&shooter));
}
