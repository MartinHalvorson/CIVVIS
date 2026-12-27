use super::*;

fn favor_market_board(turn: u32) -> Game {
    let mut g = Game::new_full(2, 24, 16, 441_901, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    g.victory_conditions.diplomatic = true;
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (16, 8), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.turn = turn;
    g.current = 0;
    g.players[0].gold = 200.0;
    g.players[0].gold_per_turn = 25.0;
    g.players[0].diplomatic_favor = 100.0;
    g.players[1].gold = 500.0;
    g.players[1].gold_per_turn = 40.0;
    g.players[1].dvp = 14;
    for pid in 0..2 {
        for cid in g.player_city_ids(pid) {
            for pos in g.cities[&cid].owned_tiles.clone() {
                let tile = g.map.tiles.get_mut(&pos).unwrap();
                tile.resource = None;
                tile.improvement = None;
            }
        }
    }
    g
}

fn enable_all_congress_racers(ai: &mut AdvancedAi) {
    ai.enable_science_seat_races_the_congress();
    ai.enable_culture_and_religion_race_the_congress();
    ai.enable_domination_and_adaptive_race_the_congress();
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_do_not_protect_favor() {
    let g = favor_market_board(6);

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    enable_all_congress_racers(&mut off);
    assert!(!off.racer_keeps_diplomatic_favor(&g, 0));
    assert!(!off.keeps_racer_favor_on_bridge(&g, 0));

    let legacy = AdvancedAi::legacy();
    assert!(!legacy.racer_keeps_diplomatic_favor(&g, 0));

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    enable_all_congress_racers(&mut frozen);
    frozen.enable_congress_racers_keep_their_favor();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.racer_keeps_diplomatic_favor(&g, 0));
}

#[test]
fn non_diplomatic_racers_keep_favor_across_bilateral_surplus_and_culture_trades() {
    for (target, strategy) in [
        (Some(VictoryTarget::Science), GrandStrategy::Science),
        (Some(VictoryTarget::Culture), GrandStrategy::Culture),
        (Some(VictoryTarget::Religion), GrandStrategy::Religion),
        (Some(VictoryTarget::Domination), GrandStrategy::Conquest),
        (Some(VictoryTarget::Score), GrandStrategy::Expansion),
        (None, GrandStrategy::Expansion),
    ] {
        for turn in [2, 6] {
            let base = favor_market_board(turn);
            assert!(
                base.quick_deals(0).iter().any(|d| d.direction == "sell"
                    && d.category == "favor"
                    && d.my_value >= 2.0
                    && d.partner_value >= 2.0),
                "fixture must offer a profitable Favor sale on turn {turn}"
            );

            let mut off_ai = match target {
                Some(lane) => AdvancedAi::targeting(lane),
                None => AdvancedAi::new(),
            };
            enable_all_congress_racers(&mut off_ai);
            let mut off_g = base.clone();
            off_ai.strategic_bilateral_trade(&mut off_g, 0, None, strategy);
            assert!(
                off_g.players[0].diplomatic_favor < 100.0,
                "control ({target:?}, turn {turn}) must still sell Favor when gene is off"
            );

            let mut on_ai = match target {
                Some(lane) => AdvancedAi::targeting(lane),
                None => AdvancedAi::new(),
            };
            enable_all_congress_racers(&mut on_ai);
            on_ai.enable_congress_racers_keep_their_favor();
            let mut on_g = base;
            on_ai.strategic_bilateral_trade(&mut on_g, 0, None, strategy);
            assert_eq!(
                on_g.players[0].diplomatic_favor, 100.0,
                "Congress racer ({target:?}, turn {turn}) must keep its Diplomatic Favor"
            );
        }
    }
}

#[test]
fn releases_favor_when_diplomatic_victory_off_or_treasury_draining_without_threat() {
    let mut g = favor_market_board(6);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    enable_all_congress_racers(&mut ai);
    ai.enable_congress_racers_keep_their_favor();
    assert!(ai.racer_keeps_diplomatic_favor(&g, 0));

    // Diplomatic victory disabled: Favor may be sold for Gold.
    g.victory_conditions.diplomatic = false;
    assert!(!ai.racer_keeps_diplomatic_favor(&g, 0));
    g.victory_conditions.diplomatic = true;

    // Draining treasury with rival below 12 DVP: allow Favor sale to avoid disbanding.
    g.players[1].dvp = 6;
    g.players[0].gold = 20.0;
    g.players[0].gold_per_turn = -5.0;
    assert!(!ai.racer_keeps_diplomatic_favor(&g, 0));

    // Draining treasury while rival is at 12+ DVP match-point range: still keep Favor.
    g.players[1].dvp = 12;
    assert!(ai.racer_keeps_diplomatic_favor(&g, 0));
}
