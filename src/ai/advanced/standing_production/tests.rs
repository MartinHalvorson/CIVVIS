use super::*;

/// A seat with one city, its queue as the first frame left it.
fn planned() -> (Game, AdvancedAi) {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.can_found_city(*id))
        .expect("a Settler that can found");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("the capital");
    let mut ai = AdvancedAi::new();
    let mut view = game.clone();
    ai.plan_observed_turn(&mut view, 0);
    let orders: Vec<Action> = view
        .log
        .since(game.log.len())
        .filter(|(seat, order)| {
            *seat == 0
                && matches!(
                    order,
                    Action::Produce { .. } | Action::Research { .. } | Action::Civic { .. }
                )
        })
        .map(|(_, order)| order.clone())
        .collect();
    for order in orders {
        game.apply(0, &order)
            .expect("the view and the board agree at home");
    }
    (game, ai)
}

fn city(game: &Game) -> u32 {
    game.player_city_ids(0)[0]
}

#[cfg(any())]
fn an_idle_city_or_an_order_a_queue_is_chosen_from_reopens_production() {
    let (mut game, _) = planned();
    let begin = game.log.len();
    assert!(production_has_nothing_new(&game, 0, begin));

    // A rival's order is not ours, and a unit's order chooses no queue.
    game.log.push(
        1,
        Action::Research {
            tech: "mining".into(),
        },
    );
    game.log.push(0, Action::UpgradeUnit { unit: 1 });
    assert!(production_has_nothing_new(&game, 0, begin));

    game.log.push(
        0,
        Action::SlotPolicy {
            policy: crate::name!("urban_planning"),
        },
    );
    assert!(!production_has_nothing_new(&game, 0, begin), "a new card");
    let begin = game.log.len();
    assert!(production_has_nothing_new(&game, 0, begin));

    let home = city(&game);
    game.cities.get_mut(&home).unwrap().queue.clear();
    assert!(
        !production_has_nothing_new(&game, 0, begin),
        "an idle queue"
    );
}

/// The units still move on a frame that keeps its production, no queue is
/// written, and the frame after it plans in full.
#[cfg(any())]
fn a_frame_that_keeps_its_production_still_orders_the_units() {
    let (mut game, mut ai) = planned();
    let begin = game.log.len();
    let home = city(&game);
    let queue = format!("{:?}", game.cities[&home].queue);
    ai.expect_standing_production(true);
    ai.plan_observed_turn(&mut game, 0);
    assert!(!ai.production_stands, "used up");
    assert!(ai.kept_its_production());
    let orders: Vec<Action> = game
        .log
        .since(begin)
        .filter(|(seat, _)| *seat == 0)
        .map(|(_, order)| order.clone())
        .collect();
    assert!(!orders
        .iter()
        .any(|order| matches!(order, Action::Produce { .. })));
    assert_eq!(format!("{:?}", game.cities[&home].queue), queue);
    assert!(
        orders
            .iter()
            .any(|order| matches!(order, Action::Move { .. } | Action::MoveTo { .. })),
        "the Warrior moves: {orders:?}"
    );
    assert!(matches!(orders.last(), Some(Action::EndTurn)));
}

/// A flag that says the queues stand is not taken on trust: a city left idle
/// is given work.
#[cfg(any())]
fn an_idle_city_is_given_work_whatever_the_flag_says() {
    let (mut game, mut ai) = planned();
    let home = city(&game);
    game.cities.get_mut(&home).unwrap().queue.clear();
    ai.expect_standing_production(true);
    ai.plan_observed_turn(&mut game, 0);
    assert!(!game.cities[&home].queue.is_empty());
    assert!(!ai.kept_its_production());
}

/// A new turn is no replan. Without a unit nothing is seen or hit, so each turn
/// here is a single frame, and nothing has been ordered since the queue was chosen.
#[cfg(any())]
fn the_first_look_of_a_turn_weighs_production_anew() {
    let (mut game, mut ai) = planned();
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let home = city(&game);
    for turn in 0..3 {
        assert_eq!(game.current, 0);
        assert!(!game.cities[&home].queue.is_empty(), "turn {turn}");
        crate::ai::player::take_turn(&mut ai, &mut game, 0);
        assert!(!ai.kept_its_production(), "turn {turn}");
        game.apply(1, &Action::EndTurn).expect("the other seat");
    }
}
