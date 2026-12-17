//! `guns-stay-out-of-reach-2`: the one-blow veto on every land military unit.
use super::*;
use crate::ai::advanced::VictoryTarget;

/// A grassland field, our archer at (16, 10) and trebuchet at (16, 12), a
/// Line Infantry at (20, 10) seen by a warrior of ours behind it, at war.
fn fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 377301, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (6, 10), None);
    g.current = 0;
    g.at_war.insert((0, 1));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let archer = g.spawn_test_unit("archer", 0, (16, 10));
    let gun = g.spawn_test_unit("trebuchet", 0, (16, 12));
    let hostile = g.spawn_test_unit("line_infantry", 1, (20, 10));
    g.spawn_test_unit("warrior", 0, (22, 10));
    assert!(g.unit_visible_to(hostile, 0));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.recorded_tactical_step = true;
    (g, ai, archer, gun, hostile)
}

/// The Line Infantry steps once and strikes: two tiles out is one blow from
/// a healthy Archer's death, three is not.
#[test]
fn an_archer_does_not_step_where_one_blow_destroys_it() {
    let (mut g, mut ai, archer, _, _) = fixture();
    ai.enable_guns_stay_out_of_reach_3();
    ai.mark_gun_lethal_tiles(&g, 0);
    let lethal = &ai.base.unit_lethal_blows[&archer];
    assert!(lethal.contains_key(&(18, 10)), "{lethal:?}");
    assert!(!lethal.contains_key(&(17, 10)), "{lethal:?}");
    assert!(!lethal.contains_key(&(16, 10)), "{lethal:?}");
    assert!(ai.base.path_move(&mut g, 0, archer, (17, 10)));
    assert!(
        !ai.base.path_move(&mut g, 0, archer, (18, 10)),
        "the step into the one-blow reach is refused"
    );
    assert_eq!(g.units[&archer].pos, (17, 10));

    // Version one reads guns only: the Archer walks in.
    let (mut g, mut ai, archer, _, _) = fixture();
    ai.enable_guns_stay_out_of_reach();
    ai.mark_gun_lethal_tiles(&g, 0);
    assert!(ai.base.unit_lethal_blows.is_empty());
    assert!(ai.base.path_move(&mut g, 0, archer, (17, 10)));
    assert!(ai.base.path_move(&mut g, 0, archer, (18, 10)));
}
