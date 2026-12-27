//! Unit tests for handing healthy vetoed defenders to `hold_the_cities` and
//! preferring true ranged shooters over siege guns in City Centers.

use super::*;
use crate::ai::advanced::battle_planner::DangerField;
use std::collections::BTreeSet;

fn besieged_city_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 94_123, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.owner_city = None;
    }
    let home = crate::hex::offset_to_axial(8, 8);
    let enemy = crate::hex::offset_to_axial(18, 8);
    g.found_city_for(0, home, None);
    g.found_city_for(1, enemy, None);
    g.at_war.insert((0, 1));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0]
        .turn_visible
        .extend(g.map.tiles.keys().copied());
    let cid = g.player_city_ids(0)[0];
    let at = g.cities[&cid].pos;
    (g, cid, at)
}

#[test]
fn healthy_vetoed_defender_keeps_moves_for_city_hold_instead_of_fortifying_outside() {
    let (mut g, cid, at) = besieged_city_board();
    // Enemy knight threatens the east approach; healthy defender stands 1 tile
    // west of the empty City Center.
    g.spawn_test_unit("knight", 1, (at.0 + 2, at.1));
    let defender = g.spawn_test_unit("man_at_arms", 0, (at.0 - 1, at.1));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_defend_force_holds_the_city_2();
    ai.enable_doomed_blow_veto_2();
    ai.preview_hold_members(&g, 0);
    assert!(
        ai.defend_hold_members.contains(&defender),
        "defender beside threatened city must be in defend_hold_members"
    );

    let mut field = DangerField::new(&g, 0);
    let strikers = BTreeSet::new();
    let doomed = BTreeSet::from([defender]);
    let _ = ai.rotate_wounded(&mut g, 0, &mut field, &strikers, &doomed);

    assert!(
        g.units[&defender].moves_left > 0.0 && !ai.battle_planner_claims(defender),
        "healthy unexposed defender earmarked for city hold must keep its moves and stay unclaimed"
    );

    // Next pass (`hold_the_cities`) immediately posts it into the empty City Center.
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());
    assert_eq!(g.units[&defender].pos, at);
    assert_eq!(
        ai.defend_hold_plan.posts.get(&defender).map(|p| p.role),
        Some(HoldRole::Centre)
    );
    assert!(ai.defend_hold_plan.holds(cid));
}

#[test]
fn city_center_prefers_true_ranged_shooter_over_siege_gun() {
    let (mut g, _cid, at) = besieged_city_board();
    g.spawn_test_unit("knight", 1, (at.0 + 2, at.1));
    let trebuchet = g.spawn_test_unit("trebuchet", 0, at);
    let crossbow = g.spawn_test_unit("crossbowman", 0, (at.0 - 1, at.1));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_defend_force_holds_the_city_2();
    ai.hold_the_cities(&mut g, 0, &BTreeSet::new());

    assert_eq!(
        g.units[&crossbow].pos, at,
        "adjacent Crossbowman should swap into City Center ahead of a Trebuchet"
    );
    assert_eq!(
        ai.defend_hold_plan.posts.get(&crossbow).map(|p| p.role),
        Some(HoldRole::Centre)
    );
    assert_eq!(
        ai.defend_hold_plan.posts.get(&trebuchet).map(|p| p.role),
        Some(HoldRole::Shooter)
    );

    // On an empty center, a reachable Crossbowman 2 tiles out still beats an
    // adjacent Trebuchet.
    let (mut g2, _cid2, at2) = besieged_city_board();
    g2.spawn_test_unit("knight", 1, (at2.0 + 2, at2.1));
    let _treb2 = g2.spawn_test_unit("trebuchet", 0, (at2.0 - 1, at2.1));
    let xbow2 = g2.spawn_test_unit("crossbowman", 0, (at2.0 - 2, at2.1));

    let mut ai2 = AdvancedAi::targeting(VictoryTarget::Science);
    ai2.enable_defend_force_holds_the_city_2();
    ai2.hold_the_cities(&mut g2, 0, &BTreeSet::new());

    assert_eq!(
        g2.units[&xbow2].pos, at2,
        "reachable Crossbowman should claim empty City Center ahead of closer Trebuchet"
    );
}
