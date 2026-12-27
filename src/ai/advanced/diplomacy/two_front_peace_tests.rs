//! Unit tests for consolidating two-front wars by signing peace on weaker
//! secondary fronts when a materially larger or homeland/victory threat is open.

use super::*;

fn three_way_war_board() -> (Game, StrategicPlan) {
    let mut g = Game::new_full(3, 36, 22, 94_501, 250, 0, false);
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
    let home = crate::hex::offset_to_axial(10, 10);
    let weak_pos = crate::hex::offset_to_axial(20, 10);
    let giant_pos = crate::hex::offset_to_axial(30, 10);
    g.found_city_for(0, home, None);
    g.found_city_for(1, weak_pos, None);
    g.found_city_for(2, giant_pos, None);
    for a in 0..3 {
        for b in 0..3 {
            if a != b {
                g.players[a].met.insert(b);
            }
        }
    }
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.at_war.insert((0, 2));
    g.at_war.insert((2, 0));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0]
        .turn_visible
        .extend(g.map.tiles.keys().copied());
    g.turn = 80;

    // Seat 0: solid mid-size army; Seat 1: beaten weak rival; Seat 2: giant invader.
    g.spawn_test_unit("knight", 0, (home.0 + 1, home.1));
    g.spawn_test_unit("knight", 0, (home.0 + 2, home.1));
    g.spawn_test_unit("warrior", 1, weak_pos);
    for offset in 0..5 {
        g.spawn_test_unit("knight", 2, (giant_pos.0 - offset, giant_pos.1));
    }

    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: Some(1),
        target_city: g.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, plan)
}

#[test]
fn offers_peace_on_weaker_secondary_front_when_giant_enemy_declares_war() {
    let (mut g, plan) = three_way_war_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let my_power = g.military_power(0);
    assert_eq!(
        ai.secondary_war_front_threat(&g, 0, 1, &plan, my_power),
        Some(2),
        "weak player 1 should be marked secondary when stronger player 2 is at war"
    );
    assert_eq!(
        ai.secondary_war_front_threat(&g, 0, 2, &plan, my_power),
        None,
        "giant primary threat player 2 must not be treated as secondary to weak player 1"
    );

    ai.ask_for_peace(&mut g, 0, &plan, my_power);
    assert!(
        g.pending_deals
            .iter()
            .any(|d| d.peace && d.from == 0 && d.to == 1),
        "should propose peace to beaten secondary front player 1"
    );
}

#[test]
fn accepts_incoming_white_peace_from_weaker_front_even_while_stronger() {
    let (mut g, plan) = three_way_war_board();
    g.pending_deals.push(DiplomaticDeal {
        id: 777,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: false,
        peace: true,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        expires: g.turn + 2,
    });

    // Frozen rival chair keeps legacy behavior (does not trigger secondary-front consolidation).
    let mut legacy = AdvancedAi::targeting(VictoryTarget::Culture);
    legacy.rival_rules_frozen = true;
    assert_eq!(
        legacy.secondary_war_front_threat(&g, 0, 1, &plan, g.military_power(0)),
        None
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.answer_deals(&mut g, 0, &plan);
    assert!(
        !g.is_at_war(0, 1),
        "should accept beaten secondary rival's white peace to fight primary invader"
    );
    assert!(
        g.is_at_war(0, 2),
        "primary war with giant invader stays active"
    );
}

#[test]
fn finishes_nearly_dead_secondary_city_before_signing_peace() {
    let (mut g, plan) = three_way_war_board();
    let weak_city = g.player_city_ids(1)[0];
    let weak_pos = g.cities[&weak_city].pos;
    g.cities.get_mut(&weak_city).unwrap().hp = 20;
    g.cities.get_mut(&weak_city).unwrap().wall_hp = 0;
    g.spawn_test_unit("knight", 0, (weak_pos.0 - 1, weak_pos.1));

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        ai.secondary_war_front_threat(&g, 0, 1, &plan, g.military_power(0)),
        None,
        "do not sign peace before taking a 20-HP unwalled city with an adjacent melee capturer"
    );
}
