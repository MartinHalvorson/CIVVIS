use super::*;

const FRONTIER: Pos = (15, 12);

// Seat 1 keeps its distant capital even if seat 2 takes the frontier town.
// Three tanks are staged there, a fourth can strike and Formal War is legal.
fn board(owner: usize) -> Game {
    let mut g = Game::new_full(3, 48, 24, 91_777, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for (seat, x) in [(0, 4), (0, 8), (1, 28), (2, 35)] {
        g.found_city_for(seat, (x, 12), None);
    }
    g.found_city_for(owner, FRONTIER, None);
    for x in [10, 11, 12, 14] {
        g.spawn_test_unit("modern_armor", 0, (x, 12));
    }
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.players[0].explored.insert(FRONTIER);
    g.current = 0;
    g.turn = 54;
    g.apply(0, &Action::Denounce { player: 1 }).unwrap();
    g.turn = 61;
    g
}

fn besieger(g: &Game) -> AdvancedAi {
    let (mut ai, _) = crate::strategies::planner_named("siege").unwrap();
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(g.city_at(FRONTIER).unwrap()),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 60,
    });
    ai
}

#[cfg(any())]
fn a_third_party_capture_interrupts_the_five_turn_plan() {
    let g = board(1);
    let mut ai = besieger(&g);
    assert!(!ai.plan_stale(&g, 0));
    let next = board(2);
    ai.remap_campaign_city_memory(&g, &next);
    assert_eq!(
        ai.plan.as_ref().unwrap().target_city,
        next.city_at(FRONTIER)
    );
    assert!(ai.plan_stale(&next, 0));
    ai.plan.as_mut().unwrap().target_city = None;
    assert!(!ai.plan_stale(&next, 0), "a rival can have no located city");
}

#[cfg(any())]
fn a_staged_army_cannot_open_war_on_the_former_owner() {
    for owner in [1, 2] {
        let mut g = board(owner);
        let mut ai = besieger(&g);
        let plan = ai.plan.clone().unwrap();
        assert!(g.formal_war_open(0, 1));
        assert!(ai.campaign_staged_for_war(&g, 0, 1, FRONTIER, true));
        let power = g.military_power(0);
        ai.open_the_planned_war(&mut g, 0, &plan, power);
        assert_eq!(g.is_at_war(0, 1), owner == 1);
        assert!(!g.is_at_war(0, 2));
    }
}

#[cfg(any())]
fn an_emergency_keeps_its_valid_objective() {
    let mut g = board(1);
    let ai = besieger(&g);
    let city = g.city_at(FRONTIER).unwrap();
    g.active_emergencies.push(crate::game::Emergency {
        id: 1,
        kind: "military".into(),
        target: 1,
        city,
        original_owner: 2,
        members: [0].into(),
        contributions: Default::default(),
        started: g.turn,
        ends: g.turn + 30,
        religion: None,
        turns_held: 0,
    });
    assert_eq!(g.emergency_objective(0).unwrap().city, city);
    assert!(!ai.plan_stale(&g, 0));
    let plan = ai.assess(&g, 0);
    assert_eq!(
        (plan.target_player, plan.target_city),
        (Some(1), Some(city))
    );
}
