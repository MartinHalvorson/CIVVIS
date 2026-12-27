use super::*;
use crate::game::GameOptions;

// Seats 0 and 2 are at the negotiating table. Seat 1 is taking 3's capital.
fn front() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        teams: vec![Some(0), Some(0), Some(1), Some(1)],
        ..GameOptions::new(4, 32, 22, 88_002, 180, 0)
    });
    for pid in 0..4 {
        let site = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&site].pos, None);
        for id in g.player_unit_ids(pid) {
            g.remove_unit(id);
        }
        for other in 0..pid {
            g.record_contact(pid, other);
        }
    }
    g.current = 0;
    g.apply(0, &Action::DeclareWar { player: 2 }).unwrap();
    g.turn += 20;
    let target = g.player_city_ids(3)[0];
    let pos = g.cities[&target].pos;
    let approach = g
        .nbrs(pos)
        .into_iter()
        .find(|p| {
            g.map
                .get(*p)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .unwrap();
    let uid = g.spawn_test_unit("swordsman", 1, approach);
    let c = g.cities.get_mut(&target).unwrap();
    c.hp = 37;
    c.last_attacked = g.turn - 1;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_adaptive_early_victory();
    ai.religion_sues_peace = true;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_city: None,
        target_player: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, plan, target, uid)
}

#[cfg(any())]
fn an_ally_at_the_breach_blocks_peace_with_either_opponent() {
    let (mut g, mut ai, plan, _, uid) = front();
    let mut view = g.player_decision_view(0);
    assert!(ai.only_opposing_team(&view, 0, 2));
    assert_eq!(view.cities[&view.player_city_ids(3)[0]].last_attacked, 0);
    assert!(view.units.contains_key(&uid));
    assert!(ai.team_siege_keeps_the_war(&view, 0, 2));
    assert!(ai.team_siege_keeps_the_war(&view, 0, 3));
    ai.clone().advanced_diplomacy(&mut view, 0, &plan);
    assert!(!view.pending_deals.iter().any(|d| d.peace && d.from == 0));
    g.remove_unit(uid);
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(g.pending_deals.iter().any(|d| d.peace && d.from == 0));
}

#[cfg(any())]
fn the_other_pair_cannot_buy_peace_until_the_attack_stalls() {
    let (mut g, mut ai, plan, target, _) = front();
    g.players[2].gold = 1000.0;
    g.current = 2;
    g.apply(
        2,
        &Action::ProposeDeal {
            player: 0,
            give_gold: 500.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: false,
            peace: true,
            alliance: None,
        },
    )
    .unwrap();
    g.current = 0;
    let mut stalled = g.clone();
    ai.clone().advanced_diplomacy(&mut g, 0, &plan);
    assert!(g.is_at_war(1, 3));
    assert!(!g.pending_deals.iter().any(|d| d.peace && d.to == 0));
    stalled.cities.get_mut(&target).unwrap().hp = CITY_MAX_HP;
    ai.advanced_diplomacy(&mut stalled, 0, &plan);
    assert!(!stalled.is_at_war(1, 3));
}

#[cfg(any())]
fn weak_raiders_or_a_home_emergency_release_the_treaty() {
    let (mut g, ai, _, target, uid) = front();
    let holds = |g: &Game| ai.team_siege_keeps_the_war(g, 0, 2);
    assert!(holds(&g));
    g.units.get_mut(&uid).unwrap().hp = 24;
    assert!(!holds(&g));
    g.units.get_mut(&uid).unwrap().hp = 100;
    g.cities.get_mut(&target).unwrap().hp = CITY_MAX_HP;
    assert!(!holds(&g));
    g.cities.get_mut(&target).unwrap().hp = 25;
    let home = g.player_city_ids(1)[0];
    let c = g.cities.get_mut(&home).unwrap();
    c.hp = 72;
    c.last_attacked = g.turn - 1;
    assert!(!holds(&g));
}
