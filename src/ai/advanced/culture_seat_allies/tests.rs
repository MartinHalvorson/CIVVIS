use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::Action;
use std::sync::Arc;

/// Four majors, one city each, every pair met and at peace, Civil Service on
/// every tree. Turn 60 is our cadence turn (`60 % 12 == 0`).
fn board() -> Game {
    let mut g = Game::new_full(4, 34, 24, 79_208, 250, 0, false);
    for pid in 0..4 {
        g.current = pid;
        let unit = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("every major starts with a settler");
        g.apply(pid, &Action::FoundCity { unit }).unwrap();
        g.players[pid].gold = 1_000.0;
        g.players[pid].civics.insert(crate::name!("early_empire"));
        g.players[pid].civics.insert(crate::name!("civil_service"));
    }
    g.current = 0;
    g.turn = 60;
    g.at_war.clear();
    for other in 1..4 {
        g.record_contact(0, other);
    }
    g.record_contact(1, 2);
    g.record_contact(1, 3);
    g.record_contact(2, 3);
    g
}

fn culture_plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: turn,
    }
}

fn stock() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Culture)
}

fn allies() -> AdvancedAi {
    let mut ai = stock();
    ai.enable_culture_seat_allies();
    ai
}

/// `seat`'s Science a turn set to `science` through the host's correction.
fn science(g: &mut Game, seat: usize, science: f64) {
    let derived = AdvancedAi::seat_science_per_turn(g, seat)
        - g.observed_yield_adjustments
            .get(&seat)
            .map_or(0.0, |adjustment| adjustment.science);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(seat)
        .or_default()
        .science = science - derived;
}

fn domestic(g: &mut Game, seat: usize, tourists: u32) {
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(seat)
        .or_default()
        .domestic_tourists = Some(tourists as _);
}

/// The partner this empire's open proposal names, if any.
fn proposed(g: &Game, pid: usize) -> Option<(usize, Option<String>)> {
    g.pending_deals
        .iter()
        .find(|deal| deal.from == pid && deal.expires >= g.turn)
        .map(|deal| (deal.to, deal.alliance.clone()))
}

fn capital(g: &Game, seat: usize) -> Pos {
    let cid = g
        .player_city_ids(seat)
        .into_iter()
        .find(|cid| g.cities[cid].is_capital)
        .expect("every fixture major holds its capital");
    g.cities[&cid].pos
}

#[test]
fn culture_seat_allies_is_opt_in() {
    opt_in_off_in_both_controllers("culture-seat-allies", |ai| ai.culture_seat_allies);
}

#[test]
fn only_a_culture_seat_is_armed() {
    assert!(!stock().culture_seat_allies_armed());
    assert!(allies().culture_seat_allies_armed());
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_culture_seat_allies();
    assert!(!domination.culture_seat_allies_armed());
    assert_eq!(
        domination.culture_seat_ally_nearness(&board(), 0, 1),
        0.0,
        "off the Culture target the ranking is unchanged"
    );
}

#[test]
fn the_science_racer_and_the_bar_holder_are_never_asked() {
    let run = |ai: AdvancedAi| {
        let mut g = board();
        // Seat 1 makes the most Science, seat 2 has landed a project, seat 3
        // holds the most domestic tourists: none is a partner under the gene.
        science(&mut g, 1, 90.0);
        g.players[2]
            .science_projects
            .insert("launch_earth_satellite".to_string());
        domestic(&mut g, 3, 400);
        let mut ai = ai;
        let plan = culture_plan(g.turn);
        ai.propose_strategic_alliance(&mut g, 0, &plan, None);
        proposed(&g, 0)
    };
    assert!(run(stock()).is_some(), "stock: one of the three is asked");
    assert_eq!(run(allies()), None, "under the gene, none of them is");
}

#[test]
fn the_nearest_safe_rival_is_asked() {
    let mut g = board();
    // One rival is both the science leader and the bar holder; of the other
    // two, the nearer capital is asked.
    let ours = capital(&g, 0);
    let mut rivals = [1, 2, 3];
    rivals.sort_by_key(|seat| (g.wdist(ours, capital(&g, *seat)), *seat));
    let (nearest, farthest) = (rivals[0], rivals[2]);
    let barred = rivals[1];
    science(&mut g, barred, 90.0);
    domestic(&mut g, barred, 400);
    let mut ai = allies();
    let plan = culture_plan(g.turn);
    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    assert_eq!(
        proposed(&g, 0).map(|(to, _)| to),
        Some(nearest),
        "the nearest of {nearest} and {farthest} ({} and {} tiles)",
        g.wdist(ours, capital(&g, nearest)),
        g.wdist(ours, capital(&g, farthest))
    );
    assert!(
        ai.culture_seat_ally_nearness(&g, 0, nearest)
            >= ai.culture_seat_ally_nearness(&g, 0, farthest)
    );
}

#[test]
fn a_culture_seat_asks_a_safe_partner_for_research_at_civil_service() {
    // Under `research-alliance-first` the kind is Research with either seat
    // gene; the Culture seat's gene decides who is asked.
    let run = |mut ai: AdvancedAi| {
        let mut g = board();
        let barred = 1;
        science(&mut g, barred, 90.0);
        domestic(&mut g, barred, 400);
        ai.enable_research_alliance_first();
        let plan = culture_plan(g.turn);
        ai.propose_strategic_alliance(&mut g, 0, &plan, None);
        proposed(&g, 0).expect("someone is asked")
    };
    assert_eq!(run(stock()).1.as_deref(), Some("research"));
    let (partner, kind) = run(allies());
    assert_eq!(kind.as_deref(), Some("research"));
    assert_ne!(partner, 1, "the Science leader sets our culture bar too");
}

fn science_stock() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Science)
}

fn science_allies() -> AdvancedAi {
    let mut ai = science_stock();
    ai.enable_science_seat_allies();
    ai
}

fn science_plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        ..culture_plan(turn)
    }
}

#[test]
fn science_seat_allies_is_opt_in() {
    opt_in_off_in_both_controllers("science-seat-allies", |ai| ai.science_seat_allies);
}

#[test]
fn only_a_science_seat_is_armed_by_the_science_gene() {
    assert!(!science_stock().seat_allies_on());
    assert!(science_allies().seat_allies_on());
    let mut culture = stock();
    culture.enable_science_seat_allies();
    assert!(
        !culture.seat_allies_on(),
        "the science gene does not open a Culture seat"
    );
    let mut science = science_stock();
    science.enable_culture_seat_allies();
    assert!(
        !science.seat_allies_on(),
        "nor the culture gene a Science seat"
    );
}

#[test]
fn a_science_seat_never_asks_the_science_racer_but_may_ask_the_bar_holder() {
    let run = |ai: AdvancedAi| {
        let mut g = board();
        // Seat 1 makes the most Science, seat 2 has landed a project, seat 3
        // holds the most domestic tourists.
        science(&mut g, 1, 90.0);
        g.players[2]
            .science_projects
            .insert("launch_earth_satellite".to_string());
        domestic(&mut g, 3, 400);
        let mut ai = ai;
        let plan = science_plan(g.turn);
        ai.propose_strategic_alliance(&mut g, 0, &plan, None);
        proposed(&g, 0).map(|(to, _)| to)
    };
    assert!(run(science_stock()).is_some(), "stock: someone is asked");
    assert_eq!(
        run(science_allies()),
        Some(3),
        "under the gene, the bar holder is the only safe partner left"
    );
}

#[test]
fn a_science_seat_asks_for_a_research_alliance_at_civil_service() {
    let mut g = board();
    science(&mut g, 1, 90.0);
    let mut ai = science_allies();
    ai.enable_research_alliance_first();
    let plan = science_plan(g.turn);
    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    let (partner, kind) = proposed(&g, 0).expect("Civil Service is enough");
    assert_eq!(kind.as_deref(), Some("research"));
    assert_ne!(partner, 1, "never the Science racer");
}

#[test]
fn large_no_barbarians_board_prefers_declared_friend_and_frontier_science_loyalty_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 731_005, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (10, 10), None);
    g.found_city_for(1, (16, 10), None); // Near non-friend (6 tiles)
    g.found_city_for(2, (34, 10), None); // Far Declared Friend (24 tiles)
    for pid in 3..6 {
        g.found_city_for(pid, (10 + ((pid - 3) as i32) * 10, 20), None);
    }
    for pid in 0..6 {
        g.players[pid].gold = 1_000.0;
        g.players[pid].civics.insert(crate::name!("early_empire"));
        g.players[pid].civics.insert(crate::name!("civil_service"));
    }
    g.current = 0;
    g.turn = 60;
    g.at_war.clear();
    for other in 1..6 {
        g.record_contact(0, other);
    }
    // Keep seat 3 as strongest science so seats 1 and 2 are both eligible.
    science(&mut g, 3, 200.0);
    g.players[0].friends_until.insert(2, g.turn + 20);
    g.players[2].friends_until.insert(0, g.turn + 20);

    let mut ai = science_allies();
    let plan = science_plan(g.turn);
    // 1. Declared Friend (seat 2) outranks closer non-friend (seat 1).
    assert!(
        ai.culture_seat_ally_nearness(&g, 0, 1) < 180.0,
        "large No-Barbarians nearness must stay below +180 friendship bonus"
    );
    let mut ask_g = g.clone();
    ai.propose_strategic_alliance(&mut ask_g, 0, &plan, None);
    assert_eq!(
        proposed(&ask_g, 0).map(|(to, _)| to),
        Some(2),
        "Science seat allies its Declared Friend ahead of a closer non-friend"
    );
    // 2. Science settling relaxes strict 40-turn loyalty to Adaptive frontier
    //    rules on large No-Barbarians planning boards, keeping exact parity
    //    when frozen or when Barbarians are active.
    assert!(
        !ai.science_judges_loyalty(&g),
        "large No-Barbarians Science seat matches Adaptive frontier loyalty rules"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(frozen.culture_seat_ally_nearness(&g, 0, 1) > 180.0);
    assert!(frozen.science_judges_loyalty(&g));

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(ai.culture_seat_ally_nearness(&with_barbs, 0, 1) > 180.0);
    assert!(ai.science_judges_loyalty(&with_barbs));
}
