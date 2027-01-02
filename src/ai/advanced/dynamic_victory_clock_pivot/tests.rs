//! Unit tests for `dynamic-victory-clock-pivot`.

use super::*;
use crate::game::GameOptions;
use crate::reasoning::Journal;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn online_board(num_players: usize) -> Game {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        speed: GameSpeed::Online.id().to_string(),
        ..GameOptions::new(num_players, 44, 28, 713_035, 250, 0)
    });
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.units.clear();
    for pid in 0..num_players {
        let col = 4 + (pid as i32 % 4) * 9;
        let row = 5 + (pid as i32 / 4) * 9;
        let _ = g.found_city_for(pid, (col, row), None);
    }
    for rival in 1..num_players {
        g.record_contact(0, rival);
    }
    g.board_written();
    g
}

fn armed_science_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_dynamic_victory_clock_pivot();
    ai
}

fn configure_crowded_science_board(g: &mut Game) {
    let cid = g.player_city_ids(0)[0];
    let city_pos = g.cities[&cid].pos;
    let tiles = Arc::make_mut(&mut g.observed_tile_yield_adjustments);
    let entry = tiles.entry(city_pos).or_default();
    entry.production = 140.0;
    entry.science = 28.0;
    entry.culture = 36.0;

    let num_players = g.players.len();
    g.players[0].culture_lifetime = 1_200.0;
    for rival in 1..num_players {
        g.players[rival].culture_lifetime = 1_000.0;
    }

    let own_techs = g.players[0].techs.len();
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.entry(0).or_default().techs = Some(own_techs);
    for rival in 1..num_players {
        stats.entry(rival).or_default().techs = Some(own_techs + 2);
    }

    let reports = Arc::make_mut(&mut g.observed_yield_adjustments);
    // Two met rivals out-science seat 0 (> 1.15x science and >= techs);
    // at most one rival qualifies as a cultural specialist.
    reports.entry(1).or_default().science = 70.0;
    reports.entry(2).or_default().science = 68.0;
    reports.entry(3).or_default().culture = 34.0;
    for rival in 4..num_players {
        reports.entry(rival).or_default().gold = 10.0;
    }
    g.board_written();
}

fn set_exoplanet_flight(g: &mut Game, pid: usize, remaining_turns: u32) {
    g.players[pid]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(pid)
        .or_default();
    stats.science_victory_points_needed = Some(50.0);
    stats.science_victory_points_per_turn = Some(1.0);
    stats.science_victory_points = Some((50.0 - f64::from(remaining_turns)).max(0.0));
}

fn set_public_tourists(g: &mut Game, pid: usize, foreign: usize, required: i64) {
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(pid)
        .or_default();
    stats.foreign_tourists = Some(foreign);
    stats.culture_tourists_required = Some(required);
}

#[test]
fn off_by_default_and_scope_guards_remain_exact_no_ops() {
    let mut g = online_board(6);
    configure_crowded_science_board(&mut g);

    // 1. Off by default.
    let mut stock = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!stock.dynamic_victory_clock_pivot);
    assert!(!stock.dynamic_victory_clock_pivot_eligible(&g, 0));
    for turn in [55, 60] {
        g.turn = turn;
        stock.review_dynamic_victory_clock_pivot(&g, 0);
    }
    assert_eq!(stock.victory_target, Some(VictoryTarget::Science));
    assert!(stock.dynamic_victory_clock.trends.is_empty());

    // 2. keeps_its_assignment (`--assigned-lanes-stay`).
    let mut assigned = armed_science_seat();
    assigned.set_keeps_its_assignment();
    assert!(!assigned.dynamic_victory_clock_pivot_eligible(&g, 0));
    for turn in [55, 60] {
        g.turn = turn;
        assigned.review_dynamic_victory_clock_pivot(&g, 0);
    }
    assert_eq!(assigned.victory_target, Some(VictoryTarget::Science));

    // 3. mirrored_board (live sequential host seat).
    let mut mirrored = g.clone();
    Arc::make_mut(&mut mirrored.host_observed).insert((0, 0));
    let mut live_ai = armed_science_seat();
    assert!(!live_ai.dynamic_victory_clock_pivot_eligible(&mirrored, 0));
    for turn in [55, 60] {
        mirrored.turn = turn;
        live_ai.review_dynamic_victory_clock_pivot(&mirrored, 0);
    }
    assert_eq!(live_ai.victory_target, Some(VictoryTarget::Science));

    // 4. Fewer than 4 living major players (3-major board and 4-major with 1 dead).
    let mut small = online_board(3);
    small.turn = 55;
    let small_ai = armed_science_seat();
    assert!(!small_ai.dynamic_victory_clock_pivot_eligible(&small, 0));

    let mut four_with_casualty = online_board(4);
    four_with_casualty.players[3].alive = false;
    assert!(!small_ai.dynamic_victory_clock_pivot_eligible(&four_with_casualty, 0));

    // 5. Dedicated strategy flags and frozen rival / forced target guards.
    let mut hammer = armed_science_seat();
    hammer.play_industry_first();
    assert!(!hammer.dynamic_victory_clock_pivot_eligible(&g, 0));

    let mut siege = armed_science_seat();
    siege.conquer_to_the_end();
    assert!(!siege.dynamic_victory_clock_pivot_eligible(&g, 0));

    let mut points = armed_science_seat();
    points.play_for_points();
    assert!(!points.dynamic_victory_clock_pivot_eligible(&g, 0));

    let mut frozen = armed_science_seat();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.dynamic_victory_clock_pivot_eligible(&g, 0));

    let mut forced = armed_science_seat();
    forced.retarget_against(VictoryTarget::Domination, 1);
    assert!(!forced.dynamic_victory_clock_pivot_eligible(&g, 0));
}

#[test]
fn crowded_science_mid_game_invest_pivots_to_culture_after_two_reviews() {
    let mut g = online_board(6);
    configure_crowded_science_board(&mut g);

    // Exercise an adaptive Science opener (`chose_its_lane = true`) as well as
    // two-reading 5-turn confirmation hysteresis at T55 -> T60 Online.
    let mut ai = armed_science_seat();
    ai.chose_its_lane = true;
    ai.attach_journal(Journal::recording());

    g.turn = 55;
    ai.journal().begin_turn(55, 0);
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Science),
        "first review at T55 records pending proposal without retargeting"
    );
    assert_eq!(
        ai.dynamic_victory_clock.pending,
        Some((VictoryTarget::Culture, 55))
    );

    // Off-cadence turn does not double-confirm early.
    g.turn = 57;
    ai.journal().begin_turn(57, 0);
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));

    g.turn = 60;
    ai.journal().begin_turn(60, 0);
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "second consecutive 5-turn review at T60 confirms Culture pivot"
    );
    assert!(!ai.chose_its_lane);
    assert!(ai.dynamic_victory_clock.pending.is_none());
    let thoughts = ai.journal().since(0).thoughts;
    assert!(
        thoughts
            .iter()
            .any(|t| t.detail.contains("dynamic-victory-clock-pivot")),
        "expected pivot journal entry, got: {thoughts:?}"
    );
}

#[test]
fn late_game_shrinking_tourist_gap_switches_ahead_of_rival_deadline() {
    let mut g = online_board(6);
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 3_000.0);
    // Seat 0 has flight_turns = 28, Rival 1 has flight_turns = 18 (non-urgent deadline > 15).
    set_exoplanet_flight(&mut g, 0, 28);
    set_exoplanet_flight(&mut g, 1, 18);

    let mut ai = armed_science_seat();

    // T115: gap = 60 - 43 = 17.
    g.turn = 115;
    set_public_tourists(&mut g, 0, 43, 60);
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));

    // T120: gap = 60 - 48 = 12 (elapsed = 5, prior - gap = 5 => visitor_turns = 12).
    // 12 < rival deadline 18, and Science 28 > 12 + 6, so Culture is proposed (non-urgent).
    g.turn = 120;
    set_public_tourists(&mut g, 0, 48, 60);
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    assert_eq!(
        ai.dynamic_victory_clock.pending,
        Some((VictoryTarget::Culture, 120))
    );

    // T125: gap = 60 - 51 = 9 (from T115: elapsed = 10, diff = 8 => ceil(90/8) = 12).
    // Second consecutive review confirms Culture.
    g.turn = 125;
    set_public_tourists(&mut g, 0, 51, 60);
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture));

    // Urgent immediate confirmation when rival deadline <= 15 and current Science >= deadline:
    let mut urgent_game = online_board(6);
    Arc::make_mut(&mut urgent_game.observed_tourism_per_turn).insert(0, 3_000.0);
    set_exoplanet_flight(&mut urgent_game, 0, 28);
    set_exoplanet_flight(&mut urgent_game, 1, 14);
    let mut urgent_ai = armed_science_seat();

    urgent_game.turn = 115;
    set_public_tourists(&mut urgent_game, 0, 43, 60);
    let _ = urgent_ai.dynamic_victory_clock.read_table(&urgent_game, 0);

    urgent_game.turn = 120;
    set_public_tourists(&mut urgent_game, 0, 48, 60);
    urgent_ai.review_dynamic_victory_clock_pivot(&urgent_game, 0);
    assert_eq!(
        urgent_ai.victory_target,
        Some(VictoryTarget::Culture),
        "deadline <= 15 triggers last_chance immediate pivot without 5-turn wait"
    );
}

#[test]
fn stays_put_when_current_science_is_within_six_turns_or_leads_without_last_chance() {
    let mut g = online_board(6);
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 3_000.0);
    // Culture visitor_turns will be 12; set Science flight_turns = 17 (within 12 + 6 = 18),
    // and rival deadline = 24 (no last_chance).
    set_exoplanet_flight(&mut g, 0, 17);
    set_exoplanet_flight(&mut g, 1, 24);

    let mut ai = armed_science_seat();
    for (turn, visitors) in [(115, 43), (120, 48), (125, 51)] {
        g.turn = turn;
        set_public_tourists(&mut g, 0, visitors, 60);
        ai.review_dynamic_victory_clock_pivot(&g, 0);
        assert_eq!(
            ai.victory_target,
            Some(VictoryTarget::Science),
            "Science within 6 turns of Culture must stay put without last_chance"
        );
        assert!(ai.dynamic_victory_clock.pending.is_none());
    }

    // Also stays put when current Science leads outright (flight_turns = 10 vs Culture 12).
    set_exoplanet_flight(&mut g, 0, 10);
    for (turn, visitors) in [(130, 52), (135, 54)] {
        g.turn = turn;
        set_public_tourists(&mut g, 0, visitors, 60);
        ai.review_dynamic_victory_clock_pivot(&g, 0);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    }
}

#[test]
fn defend_tourism_bar_with_gold_buys_best_culture_per_cost_and_respects_reserves() {
    let mut g = online_board(4);
    g.turn = 110;
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 25.0;
    // Own domestic tourists = 15 (1,500 lifetime culture), empire culture ~ 20/turn => reach >= 17.
    g.players[0].culture_lifetime = 1_500.0;

    let cid = g.player_city_ids(0)[0];
    let city_pos = g.cities[&cid].pos;
    Arc::make_mut(&mut g.observed_tile_yield_adjustments)
        .entry(city_pos)
        .or_default()
        .culture = 20.0;
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    g.players[0].civics.insert(crate::name!("humanism"));

    // Place a Theater Square in seat 0's city so both Monument (1 / 120g) and
    // Amphitheater (2 / 300g) are legal Gold purchases.
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .retain(|b| b == "palace");
    crate::game::install_test_district(&mut g, cid, "theater_square");
    g.board_written();

    // Rival 1 is closing on Tourism (`foreign_tourists >= 3`, `culture >= 75%`),
    // first with `domestic_bar` far out of reach (required = 40 => domestic_bar = 39 > reach).
    set_public_tourists(&mut g, 1, 32, 40);
    let mut ai = armed_science_seat();
    assert!(
        !ai.defend_tourism_bar_with_gold(&mut g, 0),
        "must refuse when rival domestic_bar is beyond 10-turn Culture reach"
    );

    // Put domestic_bar within reach (required = 17 => domestic_bar = 16 <= reach).
    set_public_tourists(&mut g, 1, 14, 17);

    // Refuses while at war with a major.
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    assert!(!ai.defend_tourism_bar_with_gold(&mut g, 0));
    g.at_war.clear();

    // Refuses when remaining Gold would dip below the Online 65g mobilization reserve
    // (Monument costs 120g Online, so 170g leaves 50g < 65g).
    g.players[0].gold = 170.0;
    assert!(!ai.defend_tourism_bar_with_gold(&mut g, 0));

    // With 500g at peace, Monument (1 / 120g = 0.00833) beats Amphitheater (2 / 300g = 0.00667).
    g.players[0].gold = 500.0;
    assert!(ai.defend_tourism_bar_with_gold(&mut g, 0));
    assert!(g.cities[&cid].buildings.contains(&crate::name!("monument")));
    assert!(!g.cities[&cid]
        .buildings
        .contains(&crate::name!("amphitheater")));

    // Next turn, Monument is owned; if Amphitheater + Art Museum compete or if
    // purchase_upkeep_floor holds Slinger -> Archer upgrade Gold above what remains,
    // verify purchase_upkeep_floor blocks starving upgrades first.
    g.players[0].techs.insert(crate::name!("archery"));
    let _slinger = g.spawn_unit("slinger", 0, city_pos);
    ai.enable_obsolete_army_holds_its_upgrade_gold();
    let held_floor = ai.purchase_upkeep_floor_reading(&g, 0);
    assert!(
        held_floor > 65.0,
        "expected upgrade floor > 65g, got {held_floor}"
    );
    // Amphitheater costs 300g Online; set Gold to 300 + 70 so mobilization (65g)
    // alone would allow it, while `purchase_upkeep_floor` blocks it.
    let amphi_cost = g
        .building_purchase_cost(0, cid, "amphitheater", "gold")
        .unwrap();
    g.players[0].gold = amphi_cost + (held_floor - 1.0);
    assert!(
        !ai.defend_tourism_bar_with_gold(&mut g, 0),
        "must never dip below purchase_upkeep_floor"
    );

    // With ample Gold above `purchase_upkeep_floor`, buys Amphitheater.
    g.players[0].gold = amphi_cost + held_floor + 50.0;
    assert!(ai.defend_tourism_bar_with_gold(&mut g, 0));
    assert!(g.cities[&cid]
        .buildings
        .contains(&crate::name!("amphitheater")));
}

#[test]
fn state_resets_cleanly_across_new_games_on_turn_one_or_turn_regression() {
    let mut g = online_board(6);
    configure_crowded_science_board(&mut g);
    let mut ai = armed_science_seat();

    g.turn = 55;
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    ai.dynamic_victory_clock.faith_opening = true;
    assert_eq!(
        ai.dynamic_victory_clock.pending,
        Some((VictoryTarget::Culture, 55))
    );
    assert_eq!(ai.dynamic_victory_clock.reviewed_turn, Some(55));
    assert!(!ai.dynamic_victory_clock.trends.is_empty());

    // Reuse the same AdvancedAi on a brand-new game at turn 1 (`turn <= 1`).
    let mut new_game = online_board(6);
    new_game.turn = 1;
    ai.review_dynamic_victory_clock_pivot(&new_game, 0);
    assert_eq!(ai.dynamic_victory_clock.last_seen_turn, 1);
    assert!(ai.dynamic_victory_clock.pending.is_none());
    assert!(ai.dynamic_victory_clock.reviewed_turn.is_none());
    assert!(!ai.dynamic_victory_clock.faith_opening);
    assert!(ai
        .dynamic_victory_clock
        .trends
        .values()
        .all(|hist| hist.iter().all(|&(t, _)| t == 1)));

    // Populate state again at T75, then reuse on a game at T30 (`turn < last_seen_turn`).
    g.turn = 75;
    ai.review_dynamic_victory_clock_pivot(&g, 0);
    assert_eq!(ai.dynamic_victory_clock.last_seen_turn, 75);
    assert!(ai.dynamic_victory_clock.pending.is_some());

    let mut mid_game = online_board(6);
    mid_game.turn = 30;
    ai.review_dynamic_victory_clock_pivot(&mid_game, 0);
    assert_eq!(ai.dynamic_victory_clock.last_seen_turn, 30);
    assert!(ai.dynamic_victory_clock.pending.is_none());
    assert!(!ai.dynamic_victory_clock.faith_opening);
    assert!(ai
        .dynamic_victory_clock
        .trends
        .values()
        .all(|hist| hist.iter().all(|&(t, _)| t == 30)));
}
