//! A seat's citizen plans on the board and on its private planning view.

use super::*;

fn capital() -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 26, 77, 250, 0, false);
    let start = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "settler")
        .unwrap()
        .pos;
    game.found_city_for(0, start, None);
    game.current = 0;
    game.refresh_player_visibility(0);
    game.keep_rival_yields(true);
    game.keep_own_yields(true);
    let cid = game.player_city_ids(0)[0];
    (game, cid)
}

#[test]
fn the_view_may_take_a_plan_without_emptying_the_board() {
    let (game, cid) = capital();
    let plan = game.city_citizen_plan(cid);
    let _memo = game.query_memo();
    let rates = LentRates::of(&game);
    let mut kept = game.read_own_cities(0, Some(&rates), true).kept.unwrap().0;
    assert_eq!(kept.plans.remove(&cid).unwrap(), plan);
    assert_eq!(game.query_memo.own_yields.borrow().plans[&cid], plan);
    assert!(game.read_own_cities(0, Some(&rates), false).kept.is_none());
}

#[test]
fn a_change_under_the_fog_leaves_the_same_plan_as_a_fresh_view() {
    let (mut game, cid) = capital();
    let center = game.cities[&cid].pos;
    let plot = *game.cities[&cid]
        .owned_tiles
        .iter()
        .find(|&&pos| pos != center)
        .unwrap();
    for resource in [None, Some(crate::name!("uranium")), None] {
        game.map.tiles.get_mut(&plot).unwrap().resource = resource;
        game.refresh_player_visibility(0);
        let view = game.player_decision_view(0);
        let mut fresh = game.clone();
        fresh.keep_own_yields(false);
        fresh.keep_rival_yields(false);
        // Bypass the public rates table as well as the bridge.
        fresh.audit_rival_yields(true);
        let direct = fresh.player_decision_view(0);
        assert_eq!(view.map.tiles[&plot].resource, None);
        assert_eq!(
            view.observed_city_yield_adjustments,
            direct.observed_city_yield_adjustments
        );
        assert_eq!(
            view.observed_city_loyalty_per_turn,
            direct.observed_city_loyalty_per_turn
        );
        assert_eq!(view.city_yields(cid), direct.city_yields(cid));
        assert_eq!(view.city_citizen_plan(cid), direct.city_citizen_plan(cid));
    }
}
