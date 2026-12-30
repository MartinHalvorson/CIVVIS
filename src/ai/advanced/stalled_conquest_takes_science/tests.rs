use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

/// Six majors with founded capitals, our seat on the Domination target, the
/// clock at the hand-over turn, one rung above level terms.
fn stalled() -> (Game, AdvancedAi) {
    stalled_among(6)
}

fn stalled_among(players: usize) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(players, 60, 40, 936_511, 650, 0, false);
    g.difficulty = "king".to_string();
    for pid in 0..g.players.len() {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    g.turn = g
        .standard_duration(STALLED_CONQUEST_STANDARD)
        .max(g.max_turns.min(g.game_speed.turn_limit()) / 2);
    (g, AdvancedAi::targeting(VictoryTarget::Domination))
}

#[test]
fn deity_waits_for_specialization_while_king_with_early_spec_hands_over_at_clock() {
    let (mut g, mut ai) = stalled();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    ai.enable_stalled_conquest_takes_science();
    ai.enable_domination_specializes_earlier();
    g.at_war.insert((0, 1));
    g.turn = g.standard_duration(STALLED_CONQUEST_STANDARD);
    assert_eq!(g.turn, 119);
    g.difficulty = "deity".to_string();
    assert!(!ai.phase_specialization_active(&g));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Domination),
        "Deity does not retire Domination at t119 before specialization starts at t125"
    );
    g.turn = g.max_turns.min(g.game_speed.turn_limit()) / 2;
    assert_eq!(g.turn, 125);
    assert!(ai.phase_specialization_active(&g));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));

    let (mut king, mut king_ai) = stalled();
    king.game_speed = crate::setup::GameSpeed::Online;
    king.max_turns = king.game_speed.turn_limit();
    king.difficulty = "king".to_string();
    king.at_war.insert((0, 1));
    king.turn = king.standard_duration(STALLED_CONQUEST_STANDARD);
    king_ai.enable_stalled_conquest_takes_science();
    king_ai.enable_domination_specializes_earlier();
    assert!(king_ai.phase_specialization_active(&king));
    king_ai.hand_over_a_stalled_conquest(&king, 0);
    assert_eq!(
        king_ai.victory_target,
        Some(VictoryTarget::Science),
        "King with domination-specializes-earlier still hands over at the t119 clock"
    );
}

#[test]
fn stalled_conquest_takes_science_is_opt_in() {
    opt_in_off_in_both_controllers("stalled-conquest-takes-science", |ai| {
        ai.stalled_conquest_takes_science
    });
}

fn quiet_duel() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 48, 28, 109_120_501, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit }).unwrap();
    g.turn = g.game_speed.turn_limit() / 4;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_stalled_conquest_takes_science();
    (g, ai)
}

#[test]
fn an_unmet_opponent_never_supplies_the_military_comparison() {
    let (mut g, mut ai) = quiet_duel();
    let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
    off.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(off.victory_target, Some(VictoryTarget::Domination));
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 550.0), (1, 10.0)]);
    g.players[0].met.remove(&1);
    assert!(ai.stalled_duel_can_score(&g, 0));
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 1800.0);
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
}

#[test]
fn peace_without_a_lead_can_switch_but_a_campaign_keeps_its_target() {
    let (mut g, mut ai) = quiet_duel();
    g.record_contact(0, 1);
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 350.0), (1, 100.0)]);
    assert!(!ai.stalled_duel_can_score(&g, 0));
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 350.0);
    assert!(ai.stalled_duel_can_score(&g, 0));
    g.at_war.insert((0, 1));
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.at_war.remove(&(0, 1));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
    ai.retarget_against(VictoryTarget::Domination, 1);
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
}

#[test]
fn a_foothold_even_in_a_noncapital_keeps_the_conquest_plan() {
    let (mut g, ai) = quiet_duel();
    let home = g.player_city_ids(0)[0];
    g.cities.get_mut(&home).unwrap().is_capital = false;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.cities.get_mut(&home).unwrap().is_capital = true;
    let pos = g.cities[&home].pos;
    let other = g
        .map
        .tiles
        .iter()
        .filter(|(at, tile)| {
            g.wdist(pos, **at) >= 6
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .map(|(p, _)| *p)
        .min()
        .unwrap();
    let city = g.place_city(0, other, None);
    assert!(ai.stalled_duel_can_score(&g, 0));
    g.cities.get_mut(&city).unwrap().original_owner = 1;
    assert!(!AdvancedAi::holds_a_rival_capital(&g, 0));
    assert!(!ai.stalled_duel_can_score(&g, 0));
}

#[test]
fn only_a_normal_length_two_lane_duel_has_this_decision() {
    let (mut g, ai) = quiet_duel();
    g.turn -= 1;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.turn = g.game_speed.turn_limit() / 3;
    assert!(ai.stalled_duel_can_score(&g, 0));
    g.turn += 1;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.turn -= 1;
    g.max_turns = 100;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.max_turns = 250;
    g.victory_conditions.score = false;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.victory_conditions.score = true;
    g.victory_conditions.science = true;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.victory_conditions.science = false;
    g.players[0].team = Some(4);
    g.players[1].team = Some(4);
    assert!(!ai.stalled_duel_can_score(&g, 0));
}

/// No rival capital at the hand-over turn: under the gene the seat retargets
/// to Science; off, it keeps Domination.
#[test]
fn a_capital_less_conquest_plays_science() {
    let (g, mut ai) = stalled();
    assert!(!AdvancedAi::holds_a_rival_capital(&g, 0));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination), "off");
    ai.enable_stalled_conquest_takes_science();
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// Before the turn, holding a rival capital, or on another target, the lane
/// is kept.
/// A rival's original capital, captured: the city keeps `is_capital` and its
/// `original_owner`, as `Game::transfer_city` leaves it.
fn take_a_capital(g: &mut Game) {
    let ours = g.player_city_ids(0)[0];
    let home = g.cities[&ours].pos;
    let site = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (6..=10).contains(&g.wdist(**pos, home))
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: a free land tile");
    let rival_capital = g.place_city(1, site, None);
    {
        let city = g.cities.get_mut(&rival_capital).unwrap();
        city.is_capital = true;
        city.original_owner = 1;
        city.owner = 0;
    }
}

#[test]
fn an_early_turn_a_held_capital_or_another_lane_keeps_the_target() {
    let (mut g, mut ai) = stalled();
    ai.enable_stalled_conquest_takes_science();
    g.at_war.insert((0, 1));
    g.turn -= 1;
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination), "early");

    let (mut g, mut ai) = stalled();
    ai.enable_stalled_conquest_takes_science();
    take_a_capital(&mut g);
    assert!(AdvancedAi::holds_a_rival_capital(&g, 0));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Domination),
        "holds a capital"
    );

    let (g, _) = stalled();
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_stalled_conquest_takes_science();
    culture.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(culture.victory_target, Some(VictoryTarget::Culture));
}

/// The same table on level terms at Online speed, at `turn`.
fn level(turn: u32) -> (Game, AdvancedAi) {
    level_among(6, turn)
}

fn level_among(players: usize, turn: u32) -> (Game, AdvancedAi) {
    let (mut g, mut ai) = stalled_among(players);
    g.difficulty = "prince".to_string();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    g.turn = turn;
    ai.enable_stalled_conquest_takes_science();
    (g, ai)
}

fn lane(g: &Game, ai: &AdvancedAi) -> VictoryTarget {
    let mut ai = ai.clone();
    ai.hand_over_a_stalled_conquest(g, 0);
    ai.victory_target.unwrap()
}

#[test]
fn an_idle_conquest_is_left_from_turn_75() {
    let (mut g, ai) = level(74);
    assert_eq!(lane(&g, &ai), VictoryTarget::Domination, "too early");
    g.turn = 75;
    assert_eq!(lane(&g, &ai), VictoryTarget::Diplomacy);
    let off = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(lane(&g, &off), VictoryTarget::Domination, "gene off");

    for rung in ["king", "immortal", "deity"] {
        let mut above = g.clone();
        above.difficulty = rung.to_string();
        assert_eq!(lane(&above, &ai), VictoryTarget::Science, "{rung}");
        above.turn = 74;
        assert_eq!(lane(&above, &ai), VictoryTarget::Domination, "{rung}");
    }
    let mut live = g.clone();
    live.host_observed = std::sync::Arc::new([(0, 0)].into());
    assert_eq!(lane(&live, &ai), VictoryTarget::Domination, "a live board");
    live.difficulty = "deity".to_string();
    assert_eq!(lane(&live, &ai), VictoryTarget::Domination, "live at Deity");
    let mut filmed = ai.clone();
    filmed.set_keeps_its_assignment();
    assert_eq!(lane(&g, &filmed), VictoryTarget::Domination, "as filmed");
    let mut later = g.clone();
    later.turn = 125;
    assert_eq!(lane(&later, &filmed), VictoryTarget::Science, "as filmed");
    assert_eq!(lane(&later, &ai), VictoryTarget::Diplomacy);
    let mut closed = g.clone();
    closed.victory_conditions.culture = false;
    closed.victory_conditions.diplomatic = false;
    assert_eq!(lane(&closed, &ai), VictoryTarget::Science);

    let mut campaign = ai.clone();
    campaign.retarget_against(VictoryTarget::Domination, 1);
    assert_eq!(lane(&g, &campaign), VictoryTarget::Domination, "a campaign");
}

/// A conquest given up with three to six players goes to Diplomacy where that is
/// won first, and to Culture or Science elsewhere.
#[test]
fn with_three_to_six_players_it_is_left_for_the_congress() {
    for players in [4, 5, 6] {
        let (g, ai) = level_among(players, 75);
        assert_eq!(lane(&g, &ai), VictoryTarget::Diplomacy, "{players} players");
    }
    let (eight, ai) = level_among(8, 75);
    assert_eq!(lane(&eight, &ai), VictoryTarget::Culture, "eight players");
    let (mut ten, ai) = level_among(10, 75);
    assert_eq!(lane(&ten, &ai), VictoryTarget::Science, "ten players");
    ten.victory_conditions.science = false;
    assert_eq!(lane(&ten, &ai), VictoryTarget::Culture, "Science is closed");
    let (mut g, ai) = level_among(3, 75);
    assert_eq!(lane(&g, &ai), VictoryTarget::Diplomacy);
    g.turn = 74;
    assert_eq!(lane(&g, &ai), VictoryTarget::Domination, "too early");
    g.turn = 125;
    assert_eq!(lane(&g, &ai), VictoryTarget::Diplomacy, "the usual clock");
    let mut filmed = ai.clone();
    filmed.set_keeps_its_assignment();
    assert_eq!(lane(&g, &filmed), VictoryTarget::Science, "as filmed");
    g.difficulty = "king".to_string();
    assert_eq!(lane(&g, &ai), VictoryTarget::Science, "against a bonus");
    for closed in ["religious", "diplomatic"] {
        let (mut g, ai) = level_among(3, 75);
        match closed {
            "religious" => g.victory_conditions.religious = false,
            _ => g.victory_conditions.diplomatic = false,
        }
        assert_eq!(lane(&g, &ai), VictoryTarget::Culture, "{closed} is closed");
    }
}

/// A duel at `rung` and Online speed, every victory open, at turn 75.
fn idle_duel(rung: &str) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 44, 26, 936_511, 250, 0, false);
    for pid in 0..g.players.len() {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler");
        if let Some(unit) = settler {
            let _ = g.apply(pid, &Action::FoundCity { unit });
        }
    }
    g.difficulty = rung.to_string();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    g.turn = 75;
    for victory in ["science", "culture", "religious", "diplomatic"] {
        assert!(g.victory_conditions.is_enabled(victory), "{victory}");
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_stalled_conquest_takes_science();
    (g, ai)
}

/// With Religion closed the seat leaves for Culture at any difficulty. With it
/// open the usual clock holds against a bonus.
#[test]
fn an_idle_duel_with_religion_closed_is_left_for_culture() {
    for rung in ["prince", "king", "immortal", "deity"] {
        let (mut g, ai) = idle_duel(rung);
        g.victory_conditions.religious = false;
        assert_eq!(lane(&g, &ai), VictoryTarget::Culture, "{rung}");
        let mut early = g.clone();
        early.turn = 74;
        assert_eq!(lane(&early, &ai), VictoryTarget::Domination, "{rung}");
        g.victory_conditions.diplomatic = false;
        assert_eq!(lane(&g, &ai), VictoryTarget::Culture, "{rung}");
        g.victory_conditions.culture = false;
        assert_eq!(lane(&g, &ai), VictoryTarget::Domination, "{rung}");
    }
    let (g, ai) = idle_duel("immortal");
    assert_eq!(lane(&g, &ai), VictoryTarget::Domination, "Religion is open");
}

/// On level terms with Religion open it leaves for Diplomacy. With Diplomacy
/// closed the usual clock and Science hold.
#[test]
fn an_idle_duel_on_level_terms_is_left_for_diplomacy() {
    let (open, ai) = idle_duel("prince");
    assert_eq!(lane(&open, &ai), VictoryTarget::Diplomacy);
    let mut early = open.clone();
    early.turn = 74;
    assert_eq!(lane(&early, &ai), VictoryTarget::Domination, "too early");
    let mut war = open.clone();
    war.at_war.insert((0, 1));
    assert_eq!(lane(&war, &ai), VictoryTarget::Domination, "at war");
    war.turn = 125;
    assert_eq!(lane(&war, &ai), VictoryTarget::Diplomacy);
    let mut live = open.clone();
    live.host_observed = std::sync::Arc::new([(0, 0)].into());
    assert_eq!(lane(&live, &ai), VictoryTarget::Domination, "a live board");
    let mut filmed = ai.clone();
    filmed.set_keeps_its_assignment();
    assert_eq!(lane(&open, &filmed), VictoryTarget::Domination, "as filmed");

    let mut closed = open.clone();
    closed.victory_conditions.diplomatic = false;
    assert_eq!(lane(&closed, &ai), VictoryTarget::Domination);
    closed.turn = 125;
    assert_eq!(lane(&closed, &ai), VictoryTarget::Science);
}

#[test]
fn a_conquest_under_way_waits_for_the_usual_clock() {
    let (g, ai) = level(75);
    let mut war = g.clone();
    war.at_war.insert((0, 1));
    assert_eq!(lane(&war, &ai), VictoryTarget::Domination, "at war");
    war.turn = 125;
    assert_eq!(lane(&war, &ai), VictoryTarget::Diplomacy);

    // A city a rival founded is a foothold, capital or not.
    let mut foothold = g.clone();
    let ours = foothold.player_city_ids(0)[0];
    foothold.cities.get_mut(&ours).unwrap().original_owner = 1;
    foothold.cities.get_mut(&ours).unwrap().is_capital = false;
    assert_eq!(
        lane(&foothold, &ai),
        VictoryTarget::Domination,
        "a foothold"
    );
}

#[test]
fn active_capital_siege_holds_handover_for_short_grace_while_mere_war_does_not() {
    let (mut g, mut ai) = stalled();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    g.difficulty = "deity".to_string();
    g.turn = 125; // Deity specialization opens at t125; grace runs t125..t135.
    ai.enable_stalled_conquest_takes_science();
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    let ours = g.player_city_ids(0)[0];
    let home = g.cities[&ours].pos;
    let cap_pos = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (6..=12).contains(&g.wdist(**pos, home))
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && g.nbrs(**pos)
                    .into_iter()
                    .filter(|n| {
                        g.map
                            .get(*n)
                            .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
                    })
                    .count()
                    >= 2
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: a land tile for rival 1's capital");
    let rival_cap = g.place_city(1, cap_pos, None);
    {
        let city = g.cities.get_mut(&rival_cap).unwrap();
        city.is_capital = true;
        city.original_owner = 1;
    }

    // Mere war with no besiegers at the capital does NOT hold handover.
    let mut mere_war = ai.clone();
    assert_eq!(mere_war.active_capital_siege(&g, 0), None);
    mere_war.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        mere_war.victory_target,
        Some(VictoryTarget::Science),
        "being at war without an active capital siege still pivots at t125"
    );

    // Find two passable land tiles adjacent to the rival capital for besiegers.
    let ring: Vec<Pos> = g
        .nbrs(cap_pos)
        .into_iter()
        .filter(|pos| {
            g.map
                .get(*pos)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .collect();
    assert!(ring.len() >= 2, "fixture: rival capital has land neighbors");

    // Case 1: Damaged walls + siege gun & melee unit in range holds through grace.
    let mut wall_siege_game = g.clone();
    {
        let city = wall_siege_game.cities.get_mut(&rival_cap).unwrap();
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 50; // damaged below 100 max walls
    }
    wall_siege_game.spawn_test_unit("bombard", 0, ring[0]);
    wall_siege_game.spawn_test_unit("musketman", 0, ring[1]);
    let mut wall_ai = ai.clone();
    assert_eq!(
        wall_ai.active_capital_siege(&wall_siege_game, 0),
        Some(rival_cap)
    );
    wall_ai.hand_over_a_stalled_conquest(&wall_siege_game, 0);
    assert_eq!(
        wall_ai.victory_target,
        Some(VictoryTarget::Domination),
        "damaged capital walls with siege + melee in range holds Domination at t125"
    );

    // Grace expires strictly at handover_turn + standard_duration(15) = 135 on Online Deity.
    wall_siege_game.turn = 134;
    wall_ai.hand_over_a_stalled_conquest(&wall_siege_game, 0);
    assert_eq!(wall_ai.victory_target, Some(VictoryTarget::Domination));
    wall_siege_game.turn = 135;
    wall_ai.hand_over_a_stalled_conquest(&wall_siege_game, 0);
    assert_eq!(
        wall_ai.victory_target,
        Some(VictoryTarget::Science),
        "active-siege grace is bounded and expires at t135"
    );

    // Case 2: Imminent capture (capital HP damaged with a melee taker within 2 tiles).
    let mut cap_hp_game = g.clone();
    cap_hp_game.cities.get_mut(&rival_cap).unwrap().hp = 90;
    cap_hp_game.spawn_test_unit("knight", 0, ring[0]);
    let mut cap_hp_ai = ai.clone();
    assert_eq!(
        cap_hp_ai.active_capital_siege(&cap_hp_game, 0),
        Some(rival_cap)
    );
    cap_hp_ai.hand_over_a_stalled_conquest(&cap_hp_game, 0);
    assert_eq!(
        cap_hp_ai.victory_target,
        Some(VictoryTarget::Domination),
        "damaged capital HP with melee taker within 2 tiles holds Domination"
    );

    // Case 3: Active Reduce/Take siege train on a non-capital city does NOT hold handover.
    let non_cap_pos = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            g.wdist(**pos, cap_pos) >= 6
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: room for a second rival city");
    let mut non_cap_game = g.clone();
    let other_city = non_cap_game.place_city(1, non_cap_pos, None);
    non_cap_game.cities.get_mut(&other_city).unwrap().hp = 50;
    let non_cap_adj = non_cap_game
        .nbrs(non_cap_pos)
        .into_iter()
        .find(|pos| {
            non_cap_game.map.get(*pos).is_some_and(|t| {
                non_cap_game.rules.is_passable(t) && !non_cap_game.rules.is_water(t)
            })
        })
        .expect("fixture: neighbor beside non-capital");
    non_cap_game.spawn_test_unit("knight", 0, non_cap_adj);
    let mut non_cap_ai = ai.clone();
    assert_eq!(non_cap_ai.active_capital_siege(&non_cap_game, 0), None);
    non_cap_ai.hand_over_a_stalled_conquest(&non_cap_game, 0);
    assert_eq!(
        non_cap_ai.victory_target,
        Some(VictoryTarget::Science),
        "besieging a non-capital city does not delay handover"
    );
}

#[test]
fn live_denouncement_on_weaker_reachable_rival_holds_handover_within_bounded_grace() {
    let (mut g, mut ai) = stalled();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    g.difficulty = "immortal".to_string();
    g.turn = 125;
    ai.enable_stalled_conquest_takes_science();
    ai.set_keeps_its_assignment();

    let cap0 = g.cities[&g.player_city_ids(0)[0]].pos;
    let rival_pos = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (6..=10).contains(&g.wdist(**pos, cap0))
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: reachable rival tile");
    g.place_city(1, rival_pos, None);
    g.record_contact(0, 1);
    g.players[0].denounced_since.insert(1, 122);
    g.players[0].denounced_until.insert(1, 152);
    for _ in 0..4 {
        g.spawn_test_unit("musketman", 0, cap0);
    }

    assert_eq!(ai.active_war_denouncement(&g, 0), Some(1));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Domination),
        "active Formal War denouncement on a weaker reachable rival holds Domination inside grace"
    );

    // Grace expires strictly after the 6-turn denouncement window (and at grace_until).
    g.turn = 129;
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Science),
        "stale denouncement past the Formal War window releases handover cleanly"
    );

    // Frozen parity: non-planning controller never activates the denouncement grace.
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
    frozen.victory_planning = false;
    frozen.enable_stalled_conquest_takes_science();
    frozen.set_keeps_its_assignment();
    g.turn = 125;
    assert_eq!(frozen.active_war_denouncement(&g, 0), None);
}

#[test]
fn mature_six_city_domination_core_exits_expansion_with_military_edge() {
    let mut g = Game::new_full(4, 48, 28, 91_009, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.difficulty = "immortal".to_string();
    for pid in 0..4 {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    g.turn = 90;
    for rival in 1..4 {
        g.record_contact(0, rival);
    }
    let cap = g.cities[&g.player_city_ids(0)[0]].pos;
    let mut placed = 1usize;
    for radius in 4..20 {
        for pos in g.wdisk(cap, radius) {
            if placed >= 6 {
                break;
            }
            if g.map.get(pos).is_some_and(|t| {
                t.owner_city.is_none() && g.rules.is_passable(t) && !g.rules.is_water(t)
            }) && g.cities.values().all(|c| g.wdist(c.pos, pos) >= 4)
            {
                g.found_city_for(0, pos, None);
                placed += 1;
            }
        }
    }
    assert_eq!(g.player_city_ids(0).len(), 6);
    for _ in 0..6 {
        g.spawn_test_unit("musketman", 0, cap);
    }

    let mut lane = AdvancedAi::targeting(VictoryTarget::Domination);
    lane.enable_rapid_city_expansion_2();
    lane.enable_expansion_scales_with_difficulty();
    let plan = lane.assess(&g, 0);
    assert!(plan.desired_cities > 6);
    assert_eq!(
        plan.strategy,
        GrandStrategy::Conquest,
        "a 6-city Domination core with a military edge exits Expansion before turn 125"
    );
}

/// Beside other CIVVIS rivals in Civilization VI one capital taken does not
/// hold the seat on conquest once turn 100 finds three more to take.
#[test]
fn a_conqueror_far_from_the_last_capital_plays_science() {
    let told = |ai: &mut AdvancedAi, seats: usize| {
        ai.enable_stalled_conquest_takes_science();
        ai.set_keeps_its_assignment();
        let seat = crate::ai::advanced::TableSeat {
            victory: Some(VictoryTarget::Domination),
            names_it_late: false,
            no_prophet: false,
        };
        ai.table_seats = vec![seat; seats];
    };
    let lane_at = |turn: u32, players: usize, seats: usize, capitals: usize| {
        let (mut g, mut ai) = stalled_among(players);
        g.game_speed = crate::setup::GameSpeed::Online;
        g.max_turns = g.game_speed.turn_limit();
        g.at_war.insert((0, 1));
        told(&mut ai, seats);
        if capitals > 0 {
            take_a_capital(&mut g);
        }
        g.turn = turn;
        ai.hand_over_a_stalled_conquest(&g, 0);
        ai.victory_target
    };
    assert_eq!(lane_at(100, 6, 5, 1), Some(VictoryTarget::Science));
    let stays = Some(VictoryTarget::Domination);
    assert_eq!(lane_at(99, 6, 5, 1), stays, "too early");
    assert_eq!(lane_at(100, 6, 5, 0), stays, "nothing taken yet");
    assert_eq!(lane_at(100, 3, 2, 1), stays, "one capital left to take");
    assert_eq!(lane_at(100, 6, 0, 1), stays, "alone among Firaxis rivals");
}

/// At a table of three a rival of the mod leaves an idle conquest at turn 75 as
/// the site's seats do, but never for Diplomacy. Larger tables wait.
#[test]
fn at_a_table_of_three_a_rival_of_the_mod_leaves_an_idle_conquest_early() {
    let lane_at = |rung: &str, players: usize, turn: u32, seats: usize| {
        let (mut g, mut ai) = level_among(players, turn);
        g.difficulty = rung.to_string();
        ai.set_keeps_its_assignment();
        let seat = crate::ai::advanced::TableSeat {
            victory: Some(VictoryTarget::Domination),
            names_it_late: false,
            no_prophet: false,
        };
        ai.table_seats = vec![seat; seats];
        lane(&g, &ai)
    };
    let stays = VictoryTarget::Domination;
    assert_eq!(lane_at("prince", 3, 75, 2), VictoryTarget::Culture);
    assert_eq!(lane_at("deity", 3, 75, 2), VictoryTarget::Science);
    assert_eq!(lane_at("deity", 3, 74, 2), stays, "too early");
    assert_eq!(lane_at("deity", 3, 75, 1), stays, "no other of ours");
    for players in [2, 4, 6] {
        let waits = lane_at("deity", players, 75, players - 1);
        assert_eq!(waits, stays, "{players} players");
    }
}

/// The same seat on a bonus of its own: Emperor's (2) and up lands Science
/// first, so an idle conquest does not wait for the live clock.
#[test]
fn alone_among_strangers_a_big_bonus_leaves_an_idle_conquest_early() {
    let lane_at = |rung: &str, players: usize, turn: u32, bonus: Option<usize>| {
        let (mut g, mut ai) = level_among(players, turn);
        g.difficulty = rung.to_string();
        g.seat_cheat_levels = bonus.map(|level| (0, level)).into_iter().collect();
        g.victory_conditions.diplomatic = false;
        ai.set_keeps_its_assignment();
        lane(&g, &ai)
    };
    let stays = VictoryTarget::Domination;
    for bonus in [2, 4] {
        assert_eq!(lane_at("deity", 6, 75, Some(bonus)), VictoryTarget::Science);
        assert_eq!(lane_at("deity", 6, 74, Some(bonus)), stays, "too early");
    }
    assert_eq!(
        lane_at("deity", 6, 75, Some(1)),
        stays,
        "King's is too little"
    );
    assert_eq!(lane_at("deity", 6, 75, None), stays, "no bonus");
    assert_eq!(lane_at("prince", 6, 75, Some(4)), stays, "level terms");
    assert_eq!(lane_at("deity", 3, 75, Some(4)), stays, "not measured");
}

#[test]
fn large_handicapped_nobarb_zero_capture_conquest_pivots_to_science_at_turn_75() {
    let mut g = Game::new_full(8, 84, 54, 936_991, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.difficulty = "emperor".to_string();
    for pid in 0..8 {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    for rival in 1..8 {
        g.record_contact(0, rival);
    }
    g.turn = 75;

    // Live / assigned-lanes-stay Domination seat at peace with 0 captures pivots at t75.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_stalled_conquest_takes_science();
    ai.set_keeps_its_assignment();
    let mut peace_ai = ai.clone();
    peace_ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        peace_ai.victory_target,
        Some(VictoryTarget::Science),
        "idle zero-capture Domination seat on 8+ handicapped No-Barbarians board pivots to Science at t75"
    );

    // At war and heavily outgunned (<65% strongest met rival) with 0 captures also pivots.
    let mut war_g = g.clone();
    war_g.at_war.insert((0, 1));
    std::sync::Arc::make_mut(&mut war_g.observed_military_power).extend([(0, 200.0), (1, 800.0)]);
    let mut outgunned_ai = ai.clone();
    outgunned_ai.hand_over_a_stalled_conquest(&war_g, 0);
    assert_eq!(
        outgunned_ai.victory_target,
        Some(VictoryTarget::Science),
        "outgunned zero-capture Domination seat at war pivots to Science at t75"
    );

    // Competitive war (>=65% strongest met rival) keeps Domination.
    let mut strong_g = war_g.clone();
    std::sync::Arc::make_mut(&mut strong_g.observed_military_power)
        .extend([(0, 700.0), (1, 800.0)]);
    let mut strong_ai = ai.clone();
    strong_ai.hand_over_a_stalled_conquest(&strong_g, 0);
    assert_eq!(
        strong_ai.victory_target,
        Some(VictoryTarget::Domination),
        "competitive Domination war keeps its lane at t75"
    );

    // Holding any captured rival city keeps Domination.
    let mut captured_g = g.clone();
    let home = captured_g.player_city_ids(0)[0];
    let pos = captured_g.cities[&home].pos;
    let site = captured_g
        .map
        .tiles
        .iter()
        .find(|(p, t)| {
            (6..=10).contains(&captured_g.wdist(**p, pos))
                && t.owner_city.is_none()
                && !captured_g.rules.is_water(t)
                && captured_g.rules.is_passable(t)
        })
        .map(|(p, _)| *p)
        .unwrap();
    let cap = captured_g.place_city(1, site, None);
    captured_g.cities.get_mut(&cap).unwrap().owner = 0;
    let mut cap_ai = ai.clone();
    cap_ai.hand_over_a_stalled_conquest(&captured_g, 0);
    assert_eq!(
        cap_ai.victory_target,
        Some(VictoryTarget::Domination),
        "Domination seat holding a captured rival city keeps its lane"
    );

    // Level terms, Barbarian-active, and frozen boards stay unchanged (keep Domination at t75).
    let mut level_g = g.clone();
    level_g.difficulty = "prince".to_string();
    let mut level_ai = ai.clone();
    level_ai.hand_over_a_stalled_conquest(&level_g, 0);
    assert_eq!(level_ai.victory_target, Some(VictoryTarget::Domination));

    let mut barbs_g = g.clone();
    barbs_g.barb_pid = Some(8);
    let mut barbs_ai = ai.clone();
    barbs_ai.hand_over_a_stalled_conquest(&barbs_g, 0);
    assert_eq!(barbs_ai.victory_target, Some(VictoryTarget::Domination));

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(frozen.victory_target, Some(VictoryTarget::Domination));
}
