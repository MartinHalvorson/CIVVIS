use super::*;
use crate::game::GovernorState;
use crate::mirror::{StateCity, StateGovernor};

const CENTER: Pos = (12, 8);

fn position() -> (Game, StateSnapshot, u32) {
    let mut g = Game::new_full(3, 32, 20, 941, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.clear_mirror_cities();
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
    }
    g.turn = 94;
    let id = g.found_city_for(0, CENTER, None);
    g.found_city_for(1, (22, 8), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    let c = g.cities.get_mut(&id).unwrap();
    c.buildings.push(crate::name!("walls"));
    c.wall_hp = 71;
    g.players[0].governor_roster.insert(
        "victor".into(),
        GovernorState {
            city: Some(id),
            assigned_turn: 80,
            disabled_until: 0,
            promotions: ["garrison_commander".to_string()].into(),
        },
    );
    g.players[0].governors.push(id);
    g.players[0].civics.extend([
        crate::name!("state_workforce"),
        crate::name!("early_empire"),
        crate::name!("guilds"),
    ]);
    g.players[0].governor_titles_spent = 2;
    assert_eq!(g.governor_titles_available(0), 1);
    g.host_observed = Arc::new(g.wdisk(CENTER, 5).into_iter().collect());
    g.spawn_test_unit("crossbowman", 1, (14, 8));
    let (x, y) = crate::hex::axial_to_offset(CENTER.0, CENTER.1);
    let mut state = StateSnapshot {
        turn: g.turn,
        governor_points: Some(3),
        governor_points_spent: Some(2),
        governors: Some(vec![StateGovernor {
            kind: "GOVERNOR_THE_DEFENDER".into(),
            city: 65_536,
            city_player: 3,
            x,
            y,
            established: true,
            can_earn_embrasure: Some(true),
            ..StateGovernor::default()
        }]),
        cities: vec![StateCity {
            id: 65_536,
            x,
            y,
            max_damage: 200.0,
            wall_damage: 29.0,
            max_wall_damage: 100.0,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    state.seat.local_player = 3;
    (g, state, id)
}

fn choice(ai: &AdvancedAi, g: &Game) -> String {
    ai.governor_promotion_for_board(g, 0, GrandStrategy::Religion, "victor")
        .unwrap()
}

#[cfg(any())]
fn a_title_at_the_firing_city_buys_a_second_legal_shot() {
    let (mut g, state, id) = position();
    let mut ai = AdvancedAi::new();
    assert_eq!(choice(&ai, &g), "defense_logistics");
    ai.observe_native_embrasure(&state);
    for strategy in [
        GrandStrategy::Expansion,
        GrandStrategy::Conquest,
        GrandStrategy::Diplomacy,
        GrandStrategy::Culture,
        GrandStrategy::Science,
        GrandStrategy::Religion,
        GrandStrategy::Recovery,
    ] {
        assert_eq!(
            ai.governor_promotion_for_board(&g, 0, strategy, "victor")
                .as_deref(),
            Some("embrasure"),
        );
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: Some(id),
        desired_cities: 5,
        assessed_turn: g.turn,
    };
    ai.strategic_governors(&mut g, 0, &plan);
    assert_eq!(g.governor_titles_available(0), 0);
    assert!(g.players[0].governor_roster["victor"]
        .promotions
        .contains("embrasure"));
    for _ in 0..2 {
        g.apply(
            0,
            &Action::CityStrike {
                city: id,
                target: (14, 8),
            },
        )
        .unwrap();
    }
    assert!(!g.city_can_strike(&g.cities[&id]));
}

#[cfg(any())]
fn a_new_board_cancels_an_old_offer() {
    let (g, state, _) = position();
    let mut ai = AdvancedAi::new();
    for case in 0..10 {
        let mut next = state.clone();
        let v = &mut next.governors.as_mut().unwrap()[0];
        match case {
            0 => v.can_earn_embrasure = None,
            1 => v.can_earn_embrasure = Some(false),
            2 => v.city_player = 0,
            3 => v.city += 1,
            4 => v.established = false,
            5 => v.neutralized_turns = 1,
            6 => next.cities[0].x += 1,
            7 => next.cities[0].damage = 1.0,
            8 => next.cities[0].wall_damage = 100.0,
            _ => next.governor_points_spent = Some(1),
        }
        ai.observe_native_embrasure(&state);
        assert_eq!(choice(&ai, &g), "embrasure");
        ai.observe_native_embrasure(&next);
        assert_eq!(choice(&ai, &g), "defense_logistics", "case {case}");
    }
}

#[cfg(any())]
fn keep_logistics_without_a_live_shot_or_with_the_ring_closing() {
    let (g, state, id) = position();
    let mut ai = AdvancedAi::new();
    ai.observe_native_embrasure(&state);
    for case in 0..6 {
        let mut other = g.clone();
        match case {
            0 => other.turn += 1,
            1 => other.host_observed = Arc::default(),
            2 => other.at_war.clear(),
            3 => other.cities.get_mut(&id).unwrap().struck = true,
            4 => other.cities.get_mut(&id).unwrap().wall_hp = 0,
            _ => {
                for p in [(13, 8), (11, 8), (12, 9), (12, 7)] {
                    other.spawn_test_unit("warrior", 1, p);
                }
            }
        }
        assert_eq!(choice(&ai, &other), "defense_logistics", "case {case}");
    }
}
