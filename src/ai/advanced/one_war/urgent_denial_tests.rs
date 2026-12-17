use super::*;
use crate::ai::advanced::StrategicPlan;

fn two_fronts() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(4, 40, 24, 936_034, 500, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for (owner, x) in [6, 14, 23, 32].into_iter().enumerate() {
        g.found_city_for(owner, (x, 12), None);
        if owner != 0 {
            g.record_contact(0, owner);
        }
    }
    for _ in 0..4 {
        g.spawn_test_unit("modern_armor", 0, (8, 12));
    }
    g.spawn_test_unit("warrior", 2, (23, 12));
    g.at_war.insert((0, 1));
    g.at_war.insert((0, 2));
    g.current = 0;
    g.turn = 110;
    let mut ai = AdvancedAi::new();
    ai.retarget(VictoryTarget::Domination);
    ai.deny_leaders = true;
    ai.deny_while_targeted = true;
    ai.battlefront_observation = true;
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: g.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
        rush: false,
    });
    ai.one_war_observe(&g, 0);
    assert_eq!(ai.one_war_front(), Some(1));
    (g, ai)
}

/// Give the front an army near ours in strength, so it is not capital prey
/// (`domination_capital_prey`) and the VictoryThreat peace still applies.
fn arm_the_front(g: &mut Game) {
    for y in [20, 21, 22] {
        g.spawn_test_unit("modern_armor", 1, (16, y));
    }
}

fn convert(g: &mut Game, owners: &[usize]) {
    g.players[2].religion = Some("islam".to_string());
    for city in g.cities.values_mut() {
        city.pressure.clear();
        let religion = if owners.contains(&city.owner) {
            "islam"
        } else {
            "taoism"
        };
        city.pressure.insert(religion.to_string(), 10_000.0);
    }
}

/// The live seat renumbers cities every turn; the front's health reading is
/// keyed by tile, so a renumbered city still reads as itself.
#[test]
fn the_front_reads_city_health_by_tile() {
    let (g, mut ai) = two_fronts();
    ai.one_war_observe(&g, 0);
    let front = ai.one_war.as_ref().expect("a front");
    let city = &g.cities[&g.player_city_ids(front.target)[0]];
    assert_eq!(
        front.city_health.get(&city.pos),
        Some(&(city.hp, city.wall_hp))
    );
}

/// See `counter_war_hopeless`: a rival whose faith holds our majority is a
/// religious clock for the power floor even when another lane leads.
#[test]
fn a_faith_holding_our_majority_is_religious_for_the_power_floor() {
    let (mut g, ai) = two_fronts();
    convert(&mut g, &[0, 2]);
    assert!(g.civ_follows_religion(0, "islam"));
    // Make rival 2 strong enough that we stand under the floor.
    let mut row = 2;
    while g.military_power(0) >= COUNTER_WAR_POWER_FLOOR * g.military_power(2) {
        g.spawn_test_unit("modern_armor", 2, (30, row));
        row += 1;
    }
    assert!(ai.counter_war_hopeless(&g, 0, 2));
    // Without the faith in our cities, a non-religious lead is not hopeless.
    let mut free = g.clone();
    free.players[2].religion = None;
    if ai.rival_pressure(&free, 2).0 != GrandStrategy::Religion {
        assert!(!ai.counter_war_hopeless(&free, 0, 2));
    }
}

/// See `last_capital_war_kept`: under the gene, the war on the one rival that
/// still holds an original capital, every other one ours, is kept while we
/// are its equal; another capital still out, or a stronger rival, frees it.
#[test]
fn the_war_for_the_last_capital_is_kept_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    let capital_of = |g: &Game, owner: usize| {
        g.cities
            .values()
            .find(|city| city.is_capital && city.original_owner == owner)
            .map(|city| city.id)
            .unwrap()
    };
    let first = capital_of(&g, 1);
    g.cities.get_mut(&first).unwrap().owner = 0;
    assert!(!ai.last_capital_war_kept(&g, 0, 2), "off");
    ai.enable_last_capital_war_kept();
    assert!(
        !ai.last_capital_war_kept(&g, 0, 2),
        "a third capital is still out"
    );
    let third = capital_of(&g, 3);
    g.cities.get_mut(&third).unwrap().owner = 0;
    assert!(ai.last_capital_war_kept(&g, 0, 2), "the last capital");
    assert!(!ai.last_capital_war_kept(&g, 0, 1), "not the holder");
    while g.military_power(2) <= g.military_power(0) {
        g.spawn_test_unit("modern_armor", 2, (30, 2));
    }
    assert!(!ai.last_capital_war_kept(&g, 0, 2), "a stronger holder");
}

/// See `recovery_keeps_the_war`: under the gene, a war we outgun 1.5 times
/// over is kept when the Recovery plan's target is no war of ours; a target
/// we are fighting, or a closer war, still takes the peace.
#[test]
fn recovery_keeps_a_winning_war_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    let mut plan = ai.plan.clone().unwrap();
    plan.strategy = GrandStrategy::Recovery;
    plan.target_player = Some(3);
    assert!(!ai.recovery_keeps_the_war(&g, 0, 1, &plan), "off");
    ai.enable_recovery_keeps_a_winning_war();
    assert!(ai.recovery_keeps_the_war(&g, 0, 1, &plan), "kept");
    plan.target_player = Some(2);
    assert!(!ai.recovery_keeps_the_war(&g, 0, 1, &plan), "another war");
    plan.target_player = Some(3);
    while g.military_power(0) >= ONE_WAR_SECOND_FRONT_RATIO * g.military_power(1) {
        g.spawn_test_unit("modern_armor", 1, (16, 20));
    }
    assert!(!ai.recovery_keeps_the_war(&g, 0, 1, &plan), "not winning");
}

/// See `diplomatic_contender_at_peace`: at peace, a rival on 14 points at
/// our mercy and in reach is the campaign's rival under the gene; at war it
/// is the elimination gene's, and under 14 or inside twice its power it is
/// passed by.
#[test]
fn a_contender_at_peace_is_the_campaign_target_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    g.at_war.clear();
    g.players[2].dvp = ELIMINATION_CONTENDER_DVP;
    assert_eq!(ai.diplomatic_contender_at_peace(&g, 0), None, "off");
    ai.enable_contender_at_peace_is_the_target();
    assert_eq!(ai.diplomatic_contender_at_peace(&g, 0), Some(2));
    assert_eq!(ai.assess(&g, 0).target_player, Some(2));
    g.players[2].dvp = ELIMINATION_CONTENDER_DVP - 1;
    assert_eq!(ai.diplomatic_contender_at_peace(&g, 0), None, "under 14");
    g.players[2].dvp = ELIMINATION_CONTENDER_DVP;
    g.at_war.insert((0, 1));
    assert_eq!(
        ai.diplomatic_contender_at_peace(&g, 0),
        None,
        "a war is running"
    );
    g.at_war.clear();
    let mut row = 2;
    while g.military_power(0) >= ELIMINATION_POWER_RATIO * g.military_power(2) {
        g.spawn_test_unit("modern_armor", 2, (30, row));
        row += 1;
    }
    assert_eq!(
        ai.diplomatic_contender_at_peace(&g, 0),
        None,
        "inside twice its power"
    );
}

/// See `capital_prey_beside_the_front`: under the gene, the weakest rival
/// beside the front whose own capital stands open within reach is named; a
/// walled capital or a real army leaves it a near miss, and a war on such a
/// rival is kept (`capital_prey_kept`). Live King civvis-20261005T053701Z
/// (game 103) left the Inca, at 12 military against ~600, at peace.
#[test]
fn a_collapsed_rivals_open_capital_opens_a_front_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    assert_eq!(
        ai.capital_prey_beside_the_front(&g, 0, Some(1)).0,
        None,
        "off"
    );
    assert!(!ai.capital_prey_kept(&g, 0, 2), "off");
    ai.enable_capital_prey_opens_a_front();
    // Player 3, at peace with no army, is weaker than player 2's warrior.
    assert_eq!(ai.capital_prey_beside_the_front(&g, 0, Some(1)).0, Some(3));
    assert!(ai.capital_prey_kept(&g, 0, 2), "the war on a prey is kept");
    assert!(!ai.capital_prey_kept(&g, 0, 3), "no war, nothing to keep");
    let capital = g
        .cities
        .values()
        .find(|city| city.owner == 3 && city.is_capital)
        .map(|city| city.id)
        .unwrap();
    g.cities.get_mut(&capital).unwrap().wall_hp = CAPITAL_PREY_WALLS + 100;
    let (prey, near) = ai.capital_prey_beside_the_front(&g, 0, Some(1));
    assert_eq!(
        prey,
        Some(2),
        "a walled capital at peace waits; the war's prey stays"
    );
    assert!(near.contains(&(3, "walls")));
    g.cities.get_mut(&capital).unwrap().wall_hp = 0;
    for y in [2, 3, 4] {
        g.spawn_test_unit("modern_armor", 3, (32, y));
    }
    let (prey, near) = ai.capital_prey_beside_the_front(&g, 0, Some(1));
    assert_eq!(prey, Some(2));
    assert!(near.contains(&(3, "power")));
}

/// See `declarable_in_reach`: a rival is declarable while a city of theirs is
/// within the declaration range; moved out of it, it is not. Live King
/// civvis-20261005T060002Z (game 104) aimed its campaign at Greece, out of
/// range and at peace, from turn 147 to 182+.
#[test]
fn a_second_front_needs_a_city_within_declaration_range() {
    let (mut g, ai) = two_fronts();
    assert!(ai.declarable_in_reach(&g, 0, 3));
    for city in g.cities.values_mut().filter(|city| city.owner == 3) {
        city.pos = (26, 0);
    }
    assert!(!ai.declarable_in_reach(&g, 0, 3));
}

/// See `denial_keeps_its_rival`: an incumbent that no longer counts holds
/// nothing, and the incumbent that leads stays.
#[test]
fn the_counter_keeps_its_rival_only_while_it_still_counts() {
    let (mut g, mut ai) = two_fronts();
    convert(&mut g, &[0, 1, 2]);
    let counter = Some((2, GrandStrategy::Conquest));
    assert_eq!(ai.actionable_victory_denial(&g, 0), counter);
    ai.enable_denial_keeps_its_rival();
    ai.denial_incumbent = Some(3);
    assert_eq!(
        ai.actionable_victory_denial(&g, 0),
        counter,
        "a stale incumbent"
    );
    ai.denial_incumbent = Some(2);
    assert_eq!(
        ai.actionable_victory_denial(&g, 0),
        counter,
        "the incumbent leads"
    );
    ai.disable_denial_keeps_its_rival();
    assert_eq!(ai.denial_incumbent, None);
}

/// See `peace_asks_city_from_strength`: under the gene, a white offer from
/// three times the rival's power asks for a town; a routed front, or a rival
/// near our strength, gets the white peace.
#[test]
fn a_peace_from_strength_asks_for_a_town_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    assert!(!ai.peace_asks_city_from_strength(&g, 0, 2), "off");
    ai.enable_peace_asks_a_city();
    assert!(
        ai.peace_asks_city_from_strength(&g, 0, 2),
        "a warrior against armor"
    );
    ai.peace_routed.insert(2);
    assert!(!ai.peace_asks_city_from_strength(&g, 0, 2), "routed");
    ai.peace_routed.clear();
    let mut row = 2;
    while g.military_power(0) >= super::super::PEACE_CITY_ASK_RATIO * g.military_power(2) {
        g.spawn_test_unit("modern_armor", 2, (24, row));
        row += 1;
    }
    assert!(
        !ai.peace_asks_city_from_strength(&g, 0, 2),
        "under three times"
    );
}

/// See `capital_prey_beside_the_front`: version two names a prey at peace,
/// with no war burning; version one only beside a front.
#[test]
fn version_two_names_a_capital_prey_at_peace() {
    let (mut g, mut ai) = two_fronts();
    g.at_war.clear();
    ai.enable_capital_prey_opens_a_front();
    assert_eq!(
        ai.capital_prey_beside_the_front(&g, 0, None).0,
        None,
        "version one"
    );
    ai.enable_capital_prey_opens_a_front_2();
    assert_eq!(
        ai.capital_prey_beside_the_front(&g, 0, None).0,
        Some(1),
        "the weakest met rival, its capital eight tiles out"
    );
}

/// See `capital_prey_reaches_far`: a prey at most a tenth of our military
/// reaches past the declaration range to its own original capital; a
/// stronger rival, or another tile, does not.
#[test]
fn a_deeply_collapsed_prey_reaches_past_the_declaration_range() {
    let (mut g, mut ai) = two_fronts();
    let capital = g
        .cities
        .values()
        .find(|city| city.owner == 3 && city.is_capital)
        .map(|city| city.pos)
        .unwrap();
    assert!(!ai.capital_prey_reaches_far(&g, 0, 3, capital), "off");
    ai.enable_capital_prey_opens_a_front_2();
    assert!(ai.capital_prey_reaches_far(&g, 0, 3, capital));
    assert!(
        !ai.capital_prey_reaches_far(&g, 0, 3, (capital.0, capital.1 + 2)),
        "not its capital"
    );
    let mut row = 2;
    while g.military_power(3) <= CAPITAL_PREY_DEEP_POWER * g.military_power(0) {
        g.spawn_test_unit("modern_armor", 3, (32, row));
        row += 1;
    }
    assert!(
        !ai.capital_prey_reaches_far(&g, 0, 3, capital),
        "more than a tenth"
    );
}

/// See `bleeding_capital`: a captured original capital under the runway is
/// bleeding; a healthy one is not.
#[test]
fn a_captured_capital_near_its_flip_is_bleeding() {
    let (mut g, ai) = two_fronts();
    let capital = g
        .cities
        .values()
        .find(|city| city.owner == 1 && city.is_capital)
        .map(|city| city.id)
        .unwrap();
    g.cities.get_mut(&capital).unwrap().owner = 0;
    g.cities.get_mut(&capital).unwrap().loyalty = 4.0;
    assert_eq!(ai.bleeding_capital(&g, 0), Some(capital));
    g.cities.get_mut(&capital).unwrap().loyalty = 50.0;
    assert_eq!(ai.bleeding_capital(&g, 0), None);
}

/// See `liberation_funds_the_congress`: a captured city-state city is
/// liberated for its Favor while a rival reaches the Diplomatic floor; a
/// major's city, or no Diplomatic threat, keeps the ordinary disposition.
#[test]
fn a_captured_city_state_city_funds_the_congress_under_a_diplomatic_threat() {
    let (mut g, mut ai) = two_fronts();
    // Player 3 stands in for a city-state whose city we took.
    let town = g.player_city_ids(3)[0];
    g.players[3].is_minor = true;
    g.cities.get_mut(&town).unwrap().owner = 0;
    let major_town = g.player_city_ids(1)[0];
    g.cities.get_mut(&major_town).unwrap().owner = 0;
    g.players[2].dvp = LIBERATION_DVP_FLOOR;
    assert!(!ai.liberation_funds_the_congress(&g, 0, town), "off");
    ai.enable_liberation_funds_the_congress();
    assert!(ai.liberation_funds_the_congress(&g, 0, town));
    assert!(
        !ai.liberation_funds_the_congress(&g, 0, major_town),
        "a major's city"
    );
    g.players[2].dvp = LIBERATION_DVP_FLOOR - 1;
    assert!(
        !ai.liberation_funds_the_congress(&g, 0, town),
        "no Diplomatic threat"
    );
    // A town of an eliminated major revives it; its capital never goes back.
    g.players[2].dvp = LIBERATION_DVP_FLOOR;
    let dead_town = g.found_city_for(1, (14, 18), None);
    g.cities.get_mut(&dead_town).unwrap().owner = 0;
    g.cities.get_mut(&dead_town).unwrap().is_capital = false;
    g.players[1].alive = false;
    assert!(
        ai.liberation_funds_the_congress(&g, 0, dead_town),
        "revives the eliminated"
    );
    assert!(
        !ai.liberation_funds_the_congress(&g, 0, major_town),
        "never its capital"
    );
}

/// See `engine_culture_clock`: under the gene, the host's own turns to a
/// Culture Victory replace the projected finish and the tourist-ratio
/// pressure; a reported "none" caps the pressure; no reading keeps both.
#[test]
fn the_engine_culture_clock_replaces_the_tourist_ratio_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    let set = |g: &mut Game, turns: Option<f64>| {
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(2)
            .or_default();
        stats.culture_turns_to_victory = turns;
        stats.foreign_tourists = Some(40);
    };
    set(&mut g, Some(3.0));
    assert_eq!(ai.engine_culture_pressure(&g, 2, 40), 40, "off");
    assert_eq!(
        ai.projected_culture_finish(&g, 2),
        None,
        "off: no curve yet"
    );
    ai.enable_culture_reads_the_engine_clock();
    assert_eq!(ai.projected_culture_finish(&g, 2), Some(3.0));
    assert_eq!(ai.engine_culture_pressure(&g, 2, 40), 98);
    set(&mut g, Some(-1.0));
    assert_eq!(ai.projected_culture_finish(&g, 2), None, "no path");
    assert_eq!(ai.engine_culture_pressure(&g, 2, 70), 50);
    set(&mut g, None);
    assert_eq!(ai.engine_culture_pressure(&g, 2, 70), 70, "no reading");
    // Game 120's Cree at turn 70: 15 turns on 3 visitors is no path.
    set(&mut g, Some(15.0));
    assert_eq!(ai.projected_culture_finish(&g, 2), Some(15.0));
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default()
        .foreign_tourists = Some(3);
    assert_eq!(ai.projected_culture_finish(&g, 2), None, "under the floor");
    assert_eq!(ai.engine_culture_pressure(&g, 2, 40), 40);
    ai.record_engine_culture_clock(&g, 0);
    assert!(ai.engine_culture_finish.get(&2).is_none_or(Vec::is_empty));
}

/// See `engine_culture_clock`: the clock is the earliest projected finish of
/// the valid readings in the window, through the -1 readings between them,
/// and "none" once the window holds no valid reading.
#[test]
fn the_engine_culture_clock_takes_the_earliest_recent_finish() {
    let (mut g, mut ai) = two_fronts();
    ai.enable_culture_reads_the_engine_clock();
    let read = |g: &mut Game, ai: &mut AdvancedAi, turn: u32, turns: f64| {
        g.turn = turn;
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(2)
            .or_default();
        stats.culture_turns_to_victory = Some(turns);
        stats.foreign_tourists = Some(40);
        ai.record_engine_culture_clock(g, 0);
    };
    // Game 116's Brazil, turns 160-166.
    read(&mut g, &mut ai, 160, 53.0);
    read(&mut g, &mut ai, 161, 51.0);
    read(&mut g, &mut ai, 162, 13.0);
    read(&mut g, &mut ai, 163, 7.0);
    // Finishes 213, 212, 175, 170: the earliest, 170, is seven turns out.
    assert_eq!(ai.engine_culture_clock(&g, 2), Some(Some(7.0)));
    read(&mut g, &mut ai, 164, -1.0);
    assert_eq!(
        ai.engine_culture_clock(&g, 2),
        Some(Some(6.0)),
        "through -1"
    );
    read(&mut g, &mut ai, 170, -1.0);
    assert_eq!(
        ai.engine_culture_clock(&g, 2),
        Some(None),
        "too long without a reading"
    );
}

/// See `capital_prey_walls`: under the gene a prey with no army may stand
/// behind Medieval walls, never more; one near our power bound keeps the
/// Ancient bar.
#[test]
fn a_collapsed_prey_capital_may_stand_behind_more_wall_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    ai.enable_capital_prey_opens_a_front();
    let capital = g
        .cities
        .values()
        .find(|city| city.owner == 3 && city.is_capital)
        .map(|city| city.id)
        .unwrap();
    g.cities.get_mut(&capital).unwrap().wall_hp = CAPITAL_PREY_WALLS + 100;
    let (_, near) = ai.capital_prey_beside_the_front(&g, 0, Some(1));
    assert!(near.contains(&(3, "walls")), "off");
    ai.enable_capital_prey_scales_the_walls();
    assert_eq!(ai.capital_prey_beside_the_front(&g, 0, Some(1)).0, Some(3));
    g.cities.get_mut(&capital).unwrap().wall_hp = CAPITAL_PREY_MAX_WALLS + 100;
    let (_, near) = ai.capital_prey_beside_the_front(&g, 0, Some(1));
    assert!(near.contains(&(3, "walls")), "past the Medieval bar");
    assert_eq!(ai.capital_prey_walls(0.0, 400.0), CAPITAL_PREY_MAX_WALLS);
    assert_eq!(ai.capital_prey_walls(40.0, 400.0), 150);
    assert_eq!(ai.capital_prey_walls(60.0, 400.0), CAPITAL_PREY_WALLS);
}

/// See `faith_at_match_point`: under the gene, a faith holding half the
/// majors (the founder and our cities) waits for a staged siege; one holding
/// all but one is declared on as before.
#[test]
fn a_faith_counter_waits_for_match_point_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    g.at_war.remove(&(0, 2));
    convert(&mut g, &[0, 2]);
    ai.one_war_observe(&g, 0);
    assert!(ai.faith_counter_due(&g, 0, 2), "off");
    ai.enable_faith_counter_waits_for_match_point();
    assert!(!ai.faith_at_match_point(&g, 2));
    assert!(!ai.faith_counter_due(&g, 0, 2), "two majors of four");
    convert(&mut g, &[0, 1, 2]);
    assert!(ai.faith_at_match_point(&g, 2));
    assert!(ai.faith_counter_due(&g, 0, 2), "three of four");
}

/// See `steady_rival_power`: under the gene, a rival whose army vanished from
/// the reading this turn is read at its strength of the turns before, so its
/// capital is no prey; the gene off reads the turn alone.
#[test]
fn a_one_turn_collapse_opens_no_prey_front_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    ai.enable_capital_prey_opens_a_front();
    let army: Vec<u32> = (2..8)
        .map(|y| g.spawn_test_unit("modern_armor", 3, (32, y)))
        .collect();
    let strong = g.military_power(3);
    ai.enable_prey_reads_a_steady_power();
    ai.record_rival_power(&g, 0);
    for uid in army {
        g.remove_unit(uid);
    }
    g.turn += 1;
    ai.record_rival_power(&g, 0);
    assert!(g.military_power(3) < strong);
    assert_eq!(ai.steady_rival_power(&g, 3), strong);
    // Player 2, at war with a lone warrior, is the prey that remains.
    let (prey, near) = ai.capital_prey_beside_the_front(&g, 0, Some(1));
    assert_ne!(prey, Some(3), "the reading of a turn ago stands");
    assert!(near.contains(&(3, "power")));
    // Past the memory the low reading is the rival's, the weakest prey.
    g.turn += PREY_POWER_MEMORY_TURNS;
    ai.record_rival_power(&g, 0);
    assert_eq!(ai.capital_prey_beside_the_front(&g, 0, Some(1)).0, Some(3));
    ai.disable_prey_reads_a_steady_power();
    assert_eq!(ai.steady_rival_power(&g, 3), g.military_power(3), "off");
}

/// See `recovery_peace_ready`: under the gene the Recovery clause's peace
/// waits for the Recovery plan to stand its patience; a return to Conquest
/// ends the spell.
#[test]
fn recovery_peace_waits_for_a_standing_recovery_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    assert!(ai.recovery_peace_ready(&g), "off");
    ai.enable_recovery_peace_waits();
    assert!(!ai.recovery_peace_ready(&g), "no Recovery yet");
    let mut plan = ai.plan.clone().unwrap();
    plan.strategy = GrandStrategy::Recovery;
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(!ai.recovery_peace_ready(&g), "a fresh spell");
    g.turn += RECOVERY_PEACE_PATIENCE;
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(ai.recovery_peace_ready(&g), "a standing spell");
    plan.strategy = GrandStrategy::Conquest;
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(!ai.recovery_peace_ready(&g), "the spell ended");
}

/// See `favor_spares_surprise`: with a rival on 18 Diplomatic Victory points
/// the urgent war on it opens by denouncement under the gene, a surprise war
/// with it off; no contender, or a faith at match point, keeps the surprise.
#[test]
fn favor_spares_the_surprise_war_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    g.at_war.remove(&(0, 2));
    g.players[2].dvp = 18;
    assert!(
        ai.urgent_victory_threat(&g, 2),
        "fixture: an urgent Diplomatic clock"
    );
    let surprise = |g: &Game, ai: &AdvancedAi| {
        matches!(
            ai.preferred_war_opening(g, 0, 2),
            Some(crate::game::Action::DeclareWar { .. })
        )
    };
    let denounce = |g: &Game, ai: &AdvancedAi| {
        matches!(
            ai.preferred_war_opening(g, 0, 2),
            Some(crate::game::Action::Denounce { .. })
        )
    };
    assert!(!ai.favor_spares_surprise(&g, 0, 2), "off");
    assert!(surprise(&g, &ai), "off: the surprise war");
    ai.enable_favor_spares_the_surprise_war();
    assert!(ai.favor_spares_surprise(&g, 0, 2));
    assert!(denounce(&g, &ai), "the denouncement first");
    // No rival at the bar: the surprise war stands.
    g.players[2].dvp = FAVOR_SURPRISE_DVP - 1;
    assert!(!ai.favor_spares_surprise(&g, 0, 2));
    // A faith at match point is a clock nearly out.
    g.players[3].dvp = FAVOR_SURPRISE_DVP;
    convert(&mut g, &[0, 1, 2]);
    assert!(ai.faith_at_match_point(&g, 2));
    assert!(!ai.favor_spares_surprise(&g, 0, 2));
}

/// Pin player `seat`'s military to `power` through the host reading.
fn set_power(g: &mut Game, seat: usize, power: f64) {
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(seat, power);
}

/// See `faith_counter_has_the_edge`: under the gene the religion counter
/// needs 1.5 times the rival's steady power, so a faith whose army stood
/// at 1.4 times under ours a turn ago is not declared on without a siege,
/// though its army reads twice under ours this turn.
#[test]
fn a_faith_counter_needs_the_edge_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    g.found_city_for(0, (6, 18), None);
    g.at_war.remove(&(0, 2));
    convert(&mut g, &[0, 2]);
    ai.one_war_observe(&g, 0);
    let ours = g.military_power(0);
    ai.enable_prey_reads_a_steady_power();
    set_power(&mut g, 2, ours / 1.4);
    ai.record_rival_power(&g, 0);
    set_power(&mut g, 2, ours / 2.0);
    g.turn += 1;
    ai.record_rival_power(&g, 0);
    assert!(
        ai.faith_counter_due(&g, 0, 2),
        "off: twice its power this turn"
    );
    assert!(ai.faith_counter_has_the_edge(&g, 0, 2), "off");
    ai.enable_faith_counter_needs_the_edge();
    assert!(
        !ai.faith_counter_has_the_edge(&g, 0, 2),
        "1.4 times its steady power"
    );
    assert!(!ai.faith_counter_due(&g, 0, 2));
    set_power(&mut g, 2, ours / 1.6);
    g.turn += PREY_POWER_MEMORY_TURNS;
    ai.record_rival_power(&g, 0);
    assert!(ai.faith_counter_has_the_edge(&g, 0, 2), "1.6 times");
    assert!(ai.faith_counter_due(&g, 0, 2));
    ai.disable_faith_counter_needs_the_edge();
    set_power(&mut g, 2, ours / 1.2);
    g.turn += PREY_POWER_MEMORY_TURNS;
    ai.record_rival_power(&g, 0);
    assert!(ai.faith_counter_has_the_edge(&g, 0, 2), "off again");
}

/// See `urgent_denial_has_the_edge`: under the gene an urgent victory
/// clock waives the staged war's ratio and edge only at 1.5 times the
/// rival's steady power. Live King game 175 declared on Nubia at 1.4 times
/// under the urgent waiver and was routed within seven turns.
#[test]
fn an_urgent_denial_needs_the_edge_under_the_gene() {
    let (mut g, mut ai) = two_fronts();
    g.found_city_for(0, (6, 18), None);
    g.at_war.remove(&(0, 2));
    ai.one_war_observe(&g, 0);
    let ours = g.military_power(0);
    ai.enable_prey_reads_a_steady_power();
    set_power(&mut g, 2, ours / 1.4);
    ai.record_rival_power(&g, 0);
    g.turn += 1;
    ai.record_rival_power(&g, 0);
    assert!(
        ai.urgent_denial_has_the_edge(&g, 0, 2),
        "off: the urgent clock waives the edge"
    );
    ai.enable_urgent_denial_needs_the_edge();
    assert!(
        !ai.urgent_denial_has_the_edge(&g, 0, 2),
        "1.4 times its steady power is held under the gene"
    );
    set_power(&mut g, 2, ours / 1.6);
    g.turn += PREY_POWER_MEMORY_TURNS;
    ai.record_rival_power(&g, 0);
    assert!(
        ai.urgent_denial_has_the_edge(&g, 0, 2),
        "1.6 times declares"
    );
    ai.disable_urgent_denial_needs_the_edge();
    set_power(&mut g, 2, ours / 1.2);
    g.turn += PREY_POWER_MEMORY_TURNS;
    ai.record_rival_power(&g, 0);
    assert!(
        ai.urgent_denial_has_the_edge(&g, 0, 2),
        "off again: 1.2 times declares"
    );
}
