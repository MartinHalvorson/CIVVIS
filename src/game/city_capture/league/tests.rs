//! The one city-state is a lifetime allowance per player, spent on Keep.

use super::*;

fn table() -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        teams: vec![Some(0), Some(0), Some(1), Some(1)],
        turn_structure: TurnStructure::Simultaneous,
        base_ruleset: BaseRuleset::Bbg,
        barbarians: false,
        ..GameOptions::new(4, 44, 28, 734_161, 250, 2)
    });
    for p in 0..4 {
        let settler = g
            .player_unit_ids(p)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(p, g.units[&settler].pos, None);
        g.remove_unit(settler);
        for other in 0..p {
            g.record_contact(p, other);
        }
    }
    let minors: Vec<_> = g
        .players
        .iter()
        .filter(|p| p.is_city_state())
        .map(|p| p.id)
        .collect();
    assert_eq!(minors.len(), 2);
    for &p in &minors {
        g.record_contact(0, p);
    }
    let first = g.player_city_ids(minors[0])[0];
    let second = g.player_city_ids(minors[1])[0];
    g.turn = 80;
    (g, first, second)
}

#[test]
fn only_the_captor_passes_up_another_city_state_after_losing_the_first() {
    let (mut g, first, second) = table();
    let target = g.cities[&second].pos;
    let pos = g
        .nbrs(target)
        .into_iter()
        .find(|p| {
            g.map
                .get(*p)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .unwrap();
    let id = g.spawn_test_unit("swordsman", 0, pos);
    let blocked = |g: &Game| {
        let mut view = g.player_decision_view(0);
        view.set_planning_role(PlanningRole::Seat);
        assert_eq!(view.city_at(target), Some(second));
        view.strike_blocked(id, target)
    };
    assert!(!blocked(&g));
    g.capture_city(first, 0);
    assert!(!g.league_city_state_kept(0));
    assert!(!g.city_can_be_razed_by(0, &g.cities[&first]));
    g.do_keep_city(0, first).unwrap();
    assert!(blocked(&g));
    assert!(!g.strike_blocked(id, target), "game rules stay unchanged");
    assert!(!g.league_city_state_kept(1));
    g.turn += 1;
    g.capture_city(first, 2);
    g.do_keep_city(2, first).unwrap();
    assert!(
        !g.league_city_state_kept(2),
        "a later capture from a major is exempt"
    );
    assert!(blocked(&g));
    assert!(!g.strike_blocked(id, g.cities[&first].pos));
    g.turn_structure = TurnStructure::Sequential;
    assert!(!blocked(&g));
    g.turn_structure = TurnStructure::Simultaneous;
    g.base_ruleset = BaseRuleset::Civ6;
    assert!(!blocked(&g));
    g.base_ruleset = BaseRuleset::Bbg;
    g.players[0].team = None;
    assert!(!blocked(&g));
}

#[test]
fn both_keepers_are_charged_if_two_armies_enter_in_the_same_turn() {
    let (mut g, city, _) = table();
    g.capture_city(city, 2);
    g.do_keep_city(2, city).unwrap();
    g.capture_city(city, 0);
    g.do_keep_city(0, city).unwrap();
    assert!(g.league_city_state_kept(2));
    assert!(g.league_city_state_kept(0));
    assert!(!g.league_city_state_kept(3));
}

#[test]
fn a_peaceful_transfer_and_a_war_for_a_major_city_spend_nothing() {
    let (mut g, city, _) = table();
    g.transfer_city(city, 0, false);
    assert!(!g.league_city_state_kept(0));
    let capital = g.player_city_ids(2)[0];
    g.capture_city(capital, 0);
    g.do_keep_city(0, capital).unwrap();
    assert!(!g.league_city_state_kept(0));
}

#[test]
fn liberation_needs_a_living_founder_and_an_opposing_holder() {
    let (mut g, _, _) = table();
    let pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.city_at(*p).is_none())
        .unwrap();
    let city = g.found_city_for(1, pos, None);
    g.capture_city(city, 2);
    g.do_keep_city(2, city).unwrap();
    let mut alive = g.clone();
    alive.capture_city(city, 0);
    assert!(alive.league_allows_liberation(0, city));
    let capital = g.player_city_ids(1)[0];
    g.capture_city(capital, 2);
    g.do_keep_city(2, capital).unwrap();
    g.capture_city(city, 0);
    assert!(!g.league_allows_liberation(0, city));
    g.turn_structure = TurnStructure::Sequential;
    assert!(g.league_allows_liberation(0, city));
}
