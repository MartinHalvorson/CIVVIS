//! Unit tests for `runaway-rival-denial`: rolling 10-turn Tourism-gap slope
//! detection, diplomatic/Open-Borders/luxury embargo and spare-swap ranking,
//! emergency domestic-tourist bar Gold defense, Spaceport Spy prepositioning,
//! and off-by-default / frozen-rival-chair no-op determinism.

use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{DealItems, DuelTrades, Spy, TradeTerms};
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

fn flat_board(players: usize, seed: u64) -> Game {
    let mut g = Game::new_full(players, 32, 20, seed, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.units.clear();
    g
}

fn configure_foreign_tourists(g: &mut Game, visitor_owner: usize, count: usize) {
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(visitor_owner)
        .or_default()
        .foreign_tourists = Some(count);
    g.board_written();
}

fn configure_domestic_tourists(g: &mut Game, seat: usize, domestic: usize) {
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(seat)
        .or_default()
        .domestic_tourists = Some(domestic);
    g.board_written();
}

#[test]
fn rolling_slope_clock_catches_midgame_spike_and_resets_cleanly() {
    let mut history = VecDeque::new();
    // Fewer than 4 elapsed turns yields no slope projection.
    assert_eq!(culture_eta(100, 30, &mut history), None);
    assert_eq!(culture_eta(103, 24, &mut history), None);
    // At 4 elapsed turns, shrinking from 30 -> 22 (-8 over 4 turns = 2/turn) projects 11 turns.
    assert_eq!(culture_eta(104, 22, &mut history), Some(11));
    // Replan on the same turn updates the back sample idempotently.
    assert_eq!(culture_eta(104, 22, &mut history), Some(11));
    assert_eq!(history.len(), 3);
    // Window evicts samples older than 10 turns.
    assert_eq!(culture_eta(113, 18, &mut history), Some(30));
    assert!(history.front().is_some_and(|(t, _)| *t >= 103));

    // Midgame T100-T105 Culture spike (`foreign_tourists >= 3`, `culture >= 35%`, `eta <= 22`).
    let mut g = flat_board(3, 91_001);
    let _c0 = g.found_city_for(0, (4, 6), None);
    let _c1 = g.found_city_for(1, (14, 6), None);
    let _c2 = g.found_city_for(2, (24, 6), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    // Domestic bar for player 1 is 19 (`culture_target = 20`).
    configure_domestic_tourists(&mut g, 0, 19);
    configure_domestic_tourists(&mut g, 2, 10);

    let mut ai = AdvancedAi::new();
    ai.enable_runaway_rival_denial();

    // Turn 100: player 1 has 4 foreign tourists (20% share, gap = 16) -> not closing yet.
    g.turn = 100;
    configure_foreign_tourists(&mut g, 1, 4);
    let t100 = ai.runaway_rival_table(&g, 0);
    assert!(!t100[&1].closing_tourism);

    // Turn 105: player 1 jumps to 8 foreign tourists (40% share >= 35%, gap = 12,
    // dropped 4 over 5 turns => eta = ceil(12 * 5 / 4) = 15 <= 22) -> flagged closing_tourism!
    g.turn = 105;
    configure_foreign_tourists(&mut g, 1, 8);
    let t105 = ai.runaway_rival_table(&g, 0);
    assert!(
        t105[&1].closing_tourism,
        "40% share with 15-turn slope ETA must flag closing_tourism early"
    );
    assert_eq!(t105[&1].visitor_turns, Some(15));

    // Space Race: 1 project alone without fast flight is not closing_space;
    // 2 projects (or 1 project + flight ETA <= 25) flags closing_space.
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert!(!ai.runaway_rival_table(&g, 0)[&2].closing_space);
    g.players[2]
        .science_projects
        .insert("launch_moon_landing".to_string());
    assert!(ai.runaway_rival_table(&g, 0)[&2].closing_space);

    // Reusing the same planner on a new game (turn regression to turn 20 or turn 1)
    // clears stale slope history so an unchanged 40% share without a new slope is NOT closing.
    g.turn = 20;
    let reset_regressed = ai.runaway_rival_table(&g, 0);
    assert!(
        !reset_regressed[&1].closing_tourism,
        "turn regression must clear prior game's slope history"
    );
    assert_eq!(reset_regressed[&1].visitor_turns, None);

    g.turn = 1;
    let reset_turn_one = ai.runaway_rival_table(&g, 0);
    assert!(!reset_turn_one[&1].closing_tourism);
    assert_eq!(reset_turn_one[&1].visitor_turns, None);
}

#[test]
fn embargo_blocks_closing_pacts_open_borders_and_luxuries_and_ranks_spare_swaps() {
    let mut g = flat_board(4, 91_002);
    let c0 = g.found_city_for(0, (4, 6), None);
    let c1 = g.found_city_for(1, (12, 6), None);
    let c2 = g.found_city_for(2, (20, 6), None);
    let c3 = g.found_city_for(3, (28, 6), None);
    for rival in 1..4 {
        g.record_contact(0, rival);
    }
    for seat in 0..4 {
        g.players[seat].civics.insert(crate::name!("early_empire"));
        g.players[seat].civics.insert(crate::name!("civil_service"));
    }
    g.turn = 12; // aligns with pid 0 trade (turn % 6 == 0), friendship (turn % 3 == 0), alliance (turn % 12 == 0)

    // Rival 1 is `closing_tourism` (80% share >= 75%, 8 of 10 tourists needed).
    configure_domestic_tourists(&mut g, 0, 9);
    configure_foreign_tourists(&mut g, 1, 8);
    // Rival 2 and Rival 3 are non-closing; give Rival 3 a much higher public score than Rival 2.
    for extra in 0..4 {
        g.found_city_for(3, (4 + extra * 5, 14), None);
    }
    assert!(
        g.score(3) > g.score(2),
        "fixture: rival 3 outscores rival 2"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    let incoming_ob = DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 50.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: false,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 1,
    };
    let incoming_trade_ob = DiplomaticDeal {
        open_borders: false,
        give_gold: 0.0,
        trade: Some(Box::new(TradeTerms {
            offer: DealItems {
                gold: 60.0,
                ..DealItems::default()
            },
            request: DealItems {
                open_borders: true,
                ..DealItems::default()
            },
            ..TradeTerms::default()
        })),
        ..incoming_ob.clone()
    };
    let incoming_friend = DiplomaticDeal {
        open_borders: false,
        give_gold: 0.0,
        friendship: true,
        ..incoming_ob.clone()
    };
    let incoming_alliance = DiplomaticDeal {
        open_borders: false,
        give_gold: 0.0,
        friendship: true,
        alliance: Some("research".to_string()),
        ..incoming_ob.clone()
    };

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut armed = stock.clone();
    armed.enable_runaway_rival_denial();
    let mut frozen = armed.clone();
    frozen.set_rival_rules_frozen();

    // Off-by-default and frozen rival chair accept generous incoming deals; armed rejects all four.
    assert!(stock.incoming_deal_value(&g, 0, &incoming_ob, &plan) > 0.0);
    assert!(stock.incoming_deal_value(&g, 0, &incoming_trade_ob, &plan) > 0.0);
    assert!(stock.incoming_deal_value(&g, 0, &incoming_friend, &plan) > 0.0);
    assert!(stock.incoming_deal_value(&g, 0, &incoming_alliance, &plan) > 0.0);
    assert!(frozen.incoming_deal_value(&g, 0, &incoming_ob, &plan) > 0.0);

    assert_eq!(
        armed.incoming_deal_value(&g, 0, &incoming_ob, &plan),
        -1_000.0
    );
    assert_eq!(
        armed.incoming_deal_value(&g, 0, &incoming_trade_ob, &plan),
        -1_000.0
    );
    assert_eq!(
        armed.incoming_deal_value(&g, 0, &incoming_friend, &plan),
        -1_000.0
    );
    assert_eq!(
        armed.incoming_deal_value(&g, 0, &incoming_alliance, &plan),
        -1_000.0
    );

    // Outgoing Friendship and Alliance embargo against both closing_tourism (1) and closing_space (2).
    let mut g_pacts = g.clone();
    g_pacts.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    g_pacts.players[2]
        .science_projects
        .insert("launch_moon_landing".to_string());
    // Make rivals 1 and 2 militarily strongest and tech-rich so stock picks them first.
    for _ in 0..4 {
        g_pacts.spawn_test_unit("knight", 1, g_pacts.cities[&c1].pos);
        g_pacts.spawn_test_unit("knight", 2, g_pacts.cities[&c2].pos);
    }
    g_pacts.spawn_test_unit("warrior", 3, g_pacts.cities[&c3].pos);
    g_pacts.spawn_test_unit("warrior", 0, g_pacts.cities[&c0].pos);
    for p in 0..4 {
        g_pacts.players[0].friends_until.remove(&p);
    }

    let mut stock_friend = AdvancedAi::targeting(VictoryTarget::Science);
    stock_friend.enable_befriend_the_strongest();
    stock_friend.disable_friendship_only_with_the_stronger();
    let mut armed_friend = stock_friend.clone();
    armed_friend.enable_runaway_rival_denial();

    let mut g_stock_f = g_pacts.clone();
    stock_friend.propose_protective_friendship(&mut g_stock_f, 0);
    assert!(
        g_stock_f
            .pending_deals
            .iter()
            .any(|d| d.from == 0 && matches!(d.to, 1 | 2) && d.friendship),
        "stock befriends a closing rival when strongest"
    );

    let mut g_armed_f = g_pacts.clone();
    armed_friend.propose_protective_friendship(&mut g_armed_f, 0);
    assert_eq!(
        g_armed_f.pending_deals.last().map(|d| d.to),
        Some(3),
        "armed seat blocks outgoing friendship to closing_tourism and closing_space rivals"
    );

    // Outgoing Alliance embargo: make 1, 2, 3 declared friends and give 1 & 2 extra techs.
    for rival in 1..4 {
        g_pacts.players[0].friends_until.insert(rival, 50);
        g_pacts.players[rival].friends_until.insert(0, 50);
    }
    g_pacts.players[1].techs.insert(crate::name!("writing"));
    g_pacts.players[2].techs.insert(crate::name!("writing"));
    let mut g_armed_ally = g_pacts.clone();
    let mut armed_ally = armed.clone();
    armed_ally.propose_strategic_alliance(&mut g_armed_ally, 0, &plan, None);
    assert_eq!(
        g_armed_ally.pending_deals.last().map(|d| d.to),
        Some(3),
        "armed seat blocks outgoing alliance to closing rivals and allies with non-closing rival 3"
    );

    // Outgoing Open-Borders & luxury sale/swap embargo + spare luxury swap partner preference.
    let table = armed.runaway_rival_table(&g_pacts, 0);
    let sell_ob_to_closing = QuickDeal {
        partner: 2,
        category: "agreement".into(),
        item: "open_borders".into(),
        direction: "sell".into(),
        offer: DealItems {
            open_borders: true,
            ..DealItems::default()
        },
        request: DealItems {
            gold: 40.0,
            ..DealItems::default()
        },
        my_value: 20.0,
        partner_value: 20.0,
    };
    let sell_lux_to_closing = QuickDeal {
        partner: 2,
        category: "luxury".into(),
        item: "silk".into(),
        direction: "sell".into(),
        offer: DealItems {
            resources: BTreeMap::from([("silk".to_string(), 1)]),
            ..DealItems::default()
        },
        request: DealItems {
            gold: 90.0,
            ..DealItems::default()
        },
        my_value: 45.0,
        partner_value: 45.0,
    };
    assert!(!armed.runaway_rival_deal_allowed(
        &g_pacts,
        GrandStrategy::Science,
        &sell_ob_to_closing,
        &table
    ));
    assert!(!armed.runaway_rival_deal_allowed(
        &g_pacts,
        GrandStrategy::Science,
        &sell_lux_to_closing,
        &table
    ));
    assert!(stock.runaway_rival_deal_allowed(
        &g_pacts,
        GrandStrategy::Science,
        &sell_ob_to_closing,
        &table
    ));

    // Spare luxury swap on a CPL FFA board: seat 0 holds 2 silk; rivals 1 (closing_tourism),
    // 2 (non-closing, lower score), and 3 (non-closing, higher score) hold 2 copies of
    // distinct luxuries. Armed seat blocks rival 1 and picks lower-score rival 2 over rival 3.
    let mut g_swap = g;
    g_swap.duel_trades = Some(DuelTrades::CplFfa);
    let grant_two_luxuries = |game: &mut Game, cid: u32, res: &str, improvement: &str| {
        let base = game.cities[&cid].pos;
        let spots: Vec<_> = game.nbrs(base).into_iter().take(2).collect();
        assert_eq!(spots.len(), 2);
        for pos in spots {
            if !game.cities[&cid].owned_tiles.contains(&pos) {
                game.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
            }
            if let Some(tile) = game.map.tiles.get_mut(&pos) {
                tile.owner_city = Some(cid);
                tile.resource = Some(Name::new(res));
                tile.improvement = Some(Name::new(improvement));
            }
        }
    };
    for seat in 0..4 {
        g_swap.players[seat]
            .techs
            .insert(crate::name!("irrigation"));
    }
    grant_two_luxuries(&mut g_swap, c0, "silk", "plantation");
    grant_two_luxuries(&mut g_swap, c1, "wine", "plantation");
    grant_two_luxuries(&mut g_swap, c2, "spices", "plantation");
    grant_two_luxuries(&mut g_swap, c3, "incense", "plantation");
    g_swap.board_written();

    let mut g_swap_stock = g_swap.clone();
    let log_start_stock = g_swap_stock.log.len();
    stock.strategic_bilateral_trade(&mut g_swap_stock, 0, None, GrandStrategy::Science);
    let stock_partner = g_swap_stock
        .log
        .since(log_start_stock)
        .find_map(|(seat, act)| match (seat, act) {
            (&0, Action::Trade { player, .. }) => Some(*player),
            _ => None,
        });
    assert_eq!(
        stock_partner,
        Some(3),
        "stock tie-break hands the spare luxury swap to highest-index high-score rival 3"
    );

    let mut g_swap_armed = g_swap;
    let log_start_armed = g_swap_armed.log.len();
    armed.strategic_bilateral_trade(&mut g_swap_armed, 0, None, GrandStrategy::Science);
    let armed_partner = g_swap_armed
        .log
        .since(log_start_armed)
        .find_map(|(seat, act)| match (seat, act) {
            (&0, Action::Trade { player, .. }) => Some(*player),
            _ => None,
        });
    assert_eq!(
        armed_partner,
        Some(2),
        "armed seat blocks closing rival 1 and prefers lower-score non-closing rival 2 over rival 3"
    );
}

#[test]
fn emergency_gold_defense_buys_highest_culture_per_gold_in_safe_city_respecting_reserves() {
    let mut g = flat_board(2, 91_003);
    g.players[0].civ = "America".to_string();
    g.players[1].civ = "France".to_string();
    let safe_city = g.found_city_for(0, (6, 8), None);
    let unsafe_city = g.found_city_for(0, (12, 8), None);
    let _rival_city = g.found_city_for(1, (22, 8), None);
    g.record_contact(0, 1);
    g.turn = 110;

    // Ensure neither city starts with a free Monument; give both Theater Squares so
    // Amphitheater and Monument both compete on Culture-per-Gold (Monument wins).
    for cid in [safe_city, unsafe_city] {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .retain(|b| b == "palace");
        crate::game::install_test_district(&mut g, cid, "theater_square");
    }
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    g.cities.get_mut(&unsafe_city).unwrap().loyalty = 55.0;
    // Safe city has healthy loyalty and HP and lacks a Monument.
    g.cities.get_mut(&safe_city).unwrap().loyalty = 100.0;
    g.cities.get_mut(&safe_city).unwrap().hp = 200;
    g.board_written();

    // Rival 1 is closing on Culture (9 of 11 tourists = 81.8% >= 75%), domestic_bar = 10,
    // and seat 0 holds 10 domestic tourists (`domestic_bar <= reach`).
    configure_domestic_tourists(&mut g, 0, 10);
    configure_foreign_tourists(&mut g, 1, 9);

    let monument_cost = g
        .building_purchase_cost(0, safe_city, "monument", "gold")
        .expect("monument purchasable in safe city");
    g.players[0].gold = (monument_cost + 75.0).max(140.0);
    g.players[0].gold_per_turn = 12.0;
    // Ensure treasury is below stock Science reserve (`250 + 50 * 2 = 350`) so stock does nothing.
    assert!(g.players[0].gold < 350.0);

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut g_stock = g.clone();
    assert!(!stock.advanced_gold_spending(&mut g_stock, 0, &plan));
    assert!(
        !g_stock.cities[&safe_city]
            .buildings
            .contains(&crate::name!("monument")),
        "off-by-default leaves treasury banked below stock reserve"
    );

    let mut armed = stock.clone();
    armed.enable_runaway_rival_denial();
    let mut frozen = armed.clone();
    frozen.set_rival_rules_frozen();

    let mut g_frozen = g.clone();
    assert!(!frozen.advanced_gold_spending(&mut g_frozen, 0, &plan));

    let mut g_armed = g.clone();
    assert!(armed.advanced_gold_spending(&mut g_armed, 0, &plan));
    assert!(
        g_armed.cities[&safe_city]
            .buildings
            .contains(&crate::name!("monument")),
        "armed seat buys Monument in safe city to defend domestic tourist bar"
    );
    assert!(
        !g_armed.cities[&unsafe_city]
            .buildings
            .contains(&crate::name!("amphitheater")),
        "unsafe low-loyalty city is skipped"
    );
    assert!(
        g_armed.players[0].gold >= 65.0,
        "at least 65 Gold emergency reserve remains in treasury"
    );

    // When a city is threatened and treasury cannot clear the emergency defender reserve + cost,
    // emergency Culture purchase stands down to preserve the threatened-city defender fund.
    let mut g_threatened = g;
    g_threatened.players[0]
        .techs
        .insert(crate::name!("archery"));
    let defender_floor = armed
        .emergency_defender_price(&g_threatened, 0)
        .expect("archer defender price");
    g_threatened.players[0].gold = (defender_floor + monument_cost - 10.0).max(135.0);
    let threatened_plan = StrategicPlan {
        threatened_city: Some(safe_city),
        ..plan
    };
    assert!(
        !armed.runaway_rival_culture_defense_purchase(&mut g_threatened, 0, &threatened_plan),
        "threatened-city defender reserve blocks culture purchase that would dip into defender Gold"
    );
}

#[test]
fn spaceport_spy_prepositions_at_first_project_refuses_futile_flight_and_holds_active_post() {
    let mut g = flat_board(3, 91_004);
    let home = g.found_city_for(0, (4, 6), None);
    let pad_one = g.found_city_for(1, (14, 6), None);
    let pad_two = g.found_city_for(2, (24, 6), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.turn = 150;

    crate::game::install_test_district(&mut g, pad_one, "spaceport");
    crate::game::install_test_district(&mut g, pad_two, "spaceport");
    for (&cid, city) in &g.cities {
        if cid != home {
            g.players[0].explored.insert(city.pos);
            for (_, pos) in &city.districts {
                g.players[0].explored.insert(*pos);
            }
        }
    }

    // Spawn one idle Rookie Spy (`level = 0`) at home for seat 0.
    g.spies.insert(
        1,
        Spy {
            id: 1,
            owner: 0,
            city: Some(home),
            level: 0,
            promotions: BTreeSet::new(),
            mission: None,
            ready_turn: g.turn,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );

    // Rival 1 has 1 project (`score = 100`), Rival 2 has 2 projects (`score = 200`).
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    g.players[2]
        .science_projects
        .insert("launch_moon_landing".to_string());
    g.board_written();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture, // non-Science plan where stock Spy scorer prefers Theater Squares over Spaceports!
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    // Add a big Theater Square city to Rival 1 so stock Culture Spy scorer prefers it over Rival 2's Spaceport.
    let theater_bait = g.found_city_for(1, (14, 13), None);
    g.cities.get_mut(&theater_bait).unwrap().pop = 15;
    crate::game::install_test_district(&mut g, theater_bait, "theater_square");
    g.players[0].explored.insert(g.cities[&theater_bait].pos);
    for (_, pos) in &g.cities[&theater_bait].districts {
        g.players[0].explored.insert(*pos);
    }
    g.board_written();

    // A. Off-by-default Culture seat (with other optional pad-posting genes off so the
    // test isolates `runaway-rival-denial` alone) sends Spy to high-pop Theater Square bait;
    // armed seat prepositions Spy at Rival 2's higher-priority Spaceport (`200 > 100`).
    let mut stock = AdvancedAi::targeting(VictoryTarget::Culture);
    stock.disable_seen_pad_starts_the_denial();
    stock.disable_science_threat_denial();
    stock.disable_racer_keeps_the_spies();
    stock.disable_science_denial_every_pad();
    let mut g_stock = g.clone();
    stock.advanced_spies(&mut g_stock, 0, &plan);
    assert_eq!(g_stock.spies[&1].city, Some(theater_bait));

    let mut armed = stock.clone();
    armed.enable_runaway_rival_denial();
    let mut frozen = armed.clone();
    frozen.set_rival_rules_frozen();

    let mut g_frozen = g.clone();
    frozen.advanced_spies(&mut g_frozen, 0, &plan);
    assert_eq!(g_frozen.spies[&1].city, Some(theater_bait));

    let mut g_armed = g.clone();
    armed.clone().advanced_spies(&mut g_armed, 0, &plan);
    assert_eq!(
        g_armed.spies[&1].city,
        Some(pad_two),
        "idle Spy dispatches to highest-priority active Spaceport (2 projects > 1 project)"
    );

    // B. Refuse futile reassignment when Rival 2's Exoplanet ship arrives in 3 turns
    // (shorter than travel + disrupt_rocketry), diverting the Spy to Rival 1's viable pad (`science_projects = 1`).
    let mut g_futile = g.clone();
    g_futile.players[2]
        .science_projects
        .insert("launch_mars_colony".to_string());
    g_futile.players[2]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let target_dist = g_futile.science_victory_points_needed(2);
    g_futile.players[2].exoplanet_distance = (target_dist - 3.0).max(0.0);
    g_futile.board_written();
    assert!(
        g_futile.victory_races(2, 0).exoplanet_speed > 0.0,
        "fixture: rival 2 expedition in flight"
    );

    let mut armed_futile = armed.clone();
    armed_futile.advanced_spies(&mut g_futile, 0, &plan);
    assert_eq!(
        g_futile.spies[&1].city,
        Some(pad_one),
        "Spy refuses futile reassignment to Rival 2 (3 flight turns left) and prepositions at Rival 1's Spaceport"
    );

    // C. Keep an already-posted Spy on Rival 1's active Spaceport instead of shuttling
    // horizontally to Rival 2 (`2 projects`), even when `spies-mass-on-the-leading-racer`
    // and `racer-keeps-the-spies` are armed.
    let mut g_posted = g;
    g_posted.spies.get_mut(&1).unwrap().city = Some(pad_one);
    g_posted.spies.get_mut(&1).unwrap().ready_turn = g_posted.turn;
    g_posted.board_written();

    let mut armed_hold = armed;
    armed_hold.enable_racer_keeps_the_spies();
    armed_hold.enable_spies_mass_on_the_leading_racer();
    armed_hold.advanced_spies(&mut g_posted, 0, &plan);
    assert_eq!(
        g_posted.spies[&1].city,
        Some(pad_one),
        "already-posted Spy stays on Rival 1's active Spaceport instead of shuttling horizontally"
    );
}
