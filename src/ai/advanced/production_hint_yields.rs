//! Production forecasts can revisit the same city after a queue changes.
//! Have the game re-derive every reused result during the comparison.
use super::*;

#[test]
fn each_forecast_reuses_only_its_own_current_yields() {
    let mut game = Game::new_full(2, 42, 24, 48551, 250, 0, true);
    for x in [6, 12, 18, 24] {
        game.found_city_for(0, (x, 10), None);
    }
    game.found_city_for(1, (31, 10), None);
    let mut seat = AdvancedAi::new();
    seat.plan_observed_turn(&mut game, 0);
    let plan = seat.plan.as_ref().unwrap();
    let mut hits = 0;
    for id in game.player_city_ids(0) {
        let mut board = game.clone_for_live_orders();
        board.current = 0;
        board.cities.get_mut(&id).unwrap().queue.clear();
        let mut fresh = board.clone();
        seat.clone().advanced_production(&mut fresh, 0, plan);
        board.audit_rival_yields(true);
        seat.clone().forecast_production(&mut board, 0, plan);
        for (key, city) in &board.cities {
            assert_eq!(city.queue, fresh.cities[key].queue);
        }
        let (citizens, luxuries) = board.kept_plans_reused();
        hits += citizens + luxuries + board.rival_yields_reused().0;
        let before = board.rival_yields_reused();
        board.city_yields(id);
        board.city_yields(id);
        assert_eq!(board.rival_yields_reused(), before);
    }
    assert!(hits > 0, "the production sweep never reused a result");
}
