//! Production forecasts can revisit the same city after a queue changes.
//! Have the game re-derive every reused result during the comparison.
use super::*;

fn planning_seat() -> (Game, AdvancedAi) {
    let mut game = Game::new_full(2, 42, 24, 48551, 250, 0, true);
    for x in [6, 12, 18, 24] {
        game.found_city_for(0, (x, 10), None);
    }
    game.found_city_for(1, (31, 10), None);
    let mut seat = AdvancedAi::new();
    seat.plan_observed_turn(&mut game, 0);
    (game, seat)
}

#[test]
fn each_forecast_reuses_only_its_own_current_yields() {
    let (game, seat) = planning_seat();
    let plan = seat.plan.as_ref().unwrap();
    let mut hits = 0;
    for id in game.player_city_ids(0) {
        let mut board = game.clone_for_live_orders();
        board.current = 0;
        board.cities.get_mut(&id).unwrap().queue.clear();
        let mut fresh = board.clone();
        seat.clone().advanced_production(&mut fresh, 0, plan);
        board.audit_rival_yields(true);
        seat.clone().forecast_production(&mut board, 0, plan, None);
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

#[test]
fn a_single_hint_prices_the_same_queues_through_the_requested_city() {
    let (mut game, seat) = planning_seat();
    game.current = 0;
    let plan = seat.plan.as_ref().unwrap();
    let ids = game.player_city_ids(0);
    for id in &ids {
        game.cities.get_mut(id).unwrap().queue.clear();
    }
    let mut full = game.clone_for_live_orders();
    seat.clone().advanced_production(&mut full, 0, plan);
    let mut skipped = 0;
    for (i, &target) in ids.iter().enumerate() {
        let mut hint = game.clone_for_live_orders();
        seat.clone()
            .forecast_production(&mut hint, 0, plan, Some(target));
        for id in &ids[..=i] {
            assert_eq!(hint.cities[id].queue, full.cities[id].queue);
        }
        let settled = matches!(
            full.cities[&target].queue.first(),
            Some(Item::Unit { .. } | Item::Formation { .. } | Item::Building { .. })
        );
        for id in &ids[i + 1..] {
            if settled {
                assert!(hint.cities[id].queue.is_empty());
                skipped += usize::from(!full.cities[id].queue.is_empty());
            } else {
                assert_eq!(hint.cities[id].queue, full.cities[id].queue);
            }
        }
    }
    assert!(skipped > 0, "every hint still prices the entire empire");
}

#[test]
fn a_district_or_project_keeps_the_rest_of_the_forecast() {
    let (mut game, seat) = planning_seat();
    game.current = 0;
    let plan = seat.plan.as_ref().unwrap();
    let ids = game.player_city_ids(0);
    let first = ids[0];
    let last = *ids.last().unwrap();
    game.cities.get_mut(&last).unwrap().queue.clear();
    // Keep the commitment under test instead of letting the governor replace it.
    let mut governor = AdvancedAi::legacy();
    governor.preempt_margin = 1.0;
    for item in [
        Item::District {
            district: crate::name!("campus"),
            pos: (7, 10),
        },
        Item::Project {
            project: crate::name!("campus_research_grants"),
        },
    ] {
        let mut hint = game.clone_for_live_orders();
        hint.cities.get_mut(&first).unwrap().queue = vec![item.clone()];
        governor
            .clone()
            .forecast_production(&mut hint, 0, plan, Some(first));
        assert_eq!(hint.cities[&first].queue.first(), Some(&item));
        assert!(!hint.cities[&last].queue.is_empty());
    }
}

/// The culture floor weighs us against every rival, once a hint. Hints that share what they
/// find of the rivals name what each names by itself.
#[test]
fn hints_that_share_their_rivals_yields_name_the_same_builds() {
    let (mut game, mut seat) = planning_seat();
    seat.enable_culture_floor();
    game.found_city_for(1, (30, 14), None);
    let shared = std::sync::Arc::default();
    let mut named = 0;
    for id in game.player_city_ids(0) {
        let alone = std::sync::Arc::default();
        let hint = seat.preview_live_production_after_end_turn(&game, 0, id, &shared);
        assert_eq!(
            hint,
            seat.preview_live_production_after_end_turn(&game, 0, id, &alone)
        );
        named += usize::from(hint.is_some());
    }
    assert!(named > 1, "one hint has nobody to share with");
}

#[test]
fn a_forecast_finds_its_rivals_yields_for_the_next_one() {
    let (mut game, mut seat) = planning_seat();
    seat.enable_culture_floor();
    game.found_city_for(1, (30, 14), None);
    // With no Monument there is a building with Culture to price.
    for id in game.player_city_ids(0) {
        let city = game.cities.get_mut(&id).unwrap();
        city.buildings.retain(|building| *building != "monument");
    }
    let plan = seat.plan.as_ref().unwrap();
    let forecast = |id: u32, rivals: &std::sync::Arc<crate::game::ForecastYields>| {
        let mut board = game.clone_for_live_orders();
        board.current = 0;
        board.share_rival_yields(rivals);
        board.cities.get_mut(&id).unwrap().queue.clear();
        seat.clone()
            .forecast_production(&mut board, 0, plan, Some(id));
        let queues = board
            .cities
            .iter()
            .map(|(id, city)| (*id, city.queue.clone()));
        queues.collect::<Vec<_>>()
    };
    let shared = std::sync::Arc::default();
    for id in game.player_city_ids(0) {
        assert_eq!(forecast(id, &shared), forecast(id, &Default::default()));
    }
    for city in game.player_city_ids(1) {
        assert_eq!(shared.get(city), Some(game.city_yields(city)));
    }
}
