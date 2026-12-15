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
        rush: false,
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

#[cfg(any())]
fn culture_seat_allies_is_opt_in() {
    opt_in_off_in_both_controllers("culture-seat-allies", |ai| ai.culture_seat_allies);
}

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
fn a_culture_seat_does_not_wait_for_scientific_theory() {
    // `research-alliance-first` holds the slot for a Research Alliance until
    // our tree has Scientific Theory; a Culture seat under the gene asks for
    // its stock kind meanwhile.
    let run = |mut ai: AdvancedAi| {
        let mut g = board();
        let barred = 1;
        science(&mut g, barred, 90.0);
        domestic(&mut g, barred, 400);
        ai.enable_research_alliance_first();
        let plan = culture_plan(g.turn);
        ai.propose_strategic_alliance(&mut g, 0, &plan, None);
        proposed(&g, 0)
    };
    assert_eq!(run(stock()), None, "research-alliance-first waits");
    let asked = run(allies()).expect("the gene asks");
    assert_eq!(asked.1.as_deref(), Some("cultural"));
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

#[cfg(any())]
fn science_seat_allies_is_opt_in() {
    opt_in_off_in_both_controllers("science-seat-allies", |ai| ai.science_seat_allies);
}

#[cfg(any())]
fn only_a_science_seat_is_armed_by_the_science_gene() {
    assert!(!science_stock().seat_allies_armed());
    assert!(science_allies().seat_allies_armed());
    let mut culture = stock();
    culture.enable_science_seat_allies();
    assert!(
        !culture.seat_allies_armed(),
        "the science gene does not open a Culture seat"
    );
    let mut science = science_stock();
    science.enable_culture_seat_allies();
    assert!(
        !science.seat_allies_armed(),
        "nor the culture gene a Science seat"
    );
}

#[cfg(any())]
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
        for pid in 0..4 {
            g.players[pid]
                .techs
                .insert(crate::name!("scientific_theory"));
        }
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

#[cfg(any())]
fn a_science_seat_keeps_waiting_for_a_research_alliance() {
    let mut g = board();
    science(&mut g, 1, 90.0);
    let mut ai = science_allies();
    ai.enable_research_alliance_first();
    let plan = science_plan(g.turn);
    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    assert_eq!(
        proposed(&g, 0),
        None,
        "no stock kind while our tree lacks Scientific Theory"
    );
}

/// `science-seat-allies-2`: before Diplomatic Service, with no Research
/// Alliance yet legal, the Science seat asks a safe rival for a Military
/// Alliance; once Diplomatic Service is ours it waits again like version one.
#[cfg(any())]
fn a_science_seat_asks_a_military_alliance_before_diplomatic_service() {
    let mut g = board();
    science(&mut g, 1, 90.0);
    let mut ai = science_stock();
    ai.enable_science_seat_allies_2();
    ai.enable_research_alliance_first();
    assert!(
        ai.seat_allies_armed(),
        "version two arms the Science seat as one does"
    );
    let plan = science_plan(g.turn);
    let mut early = g.clone();
    ai.propose_strategic_alliance(&mut early, 0, &plan, None);
    let asked = proposed(&early, 0);
    assert!(
        asked.is_some(),
        "a partner is asked before Diplomatic Service"
    );
    let (partner, kind) = asked.unwrap();
    assert_ne!(partner, 1, "never the strongest science rival");
    assert_eq!(kind.as_deref(), Some("military"));

    let mut later = g.clone();
    later.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    let mut v2 = science_stock();
    v2.enable_science_seat_allies_2();
    v2.enable_research_alliance_first();
    v2.propose_strategic_alliance(&mut later, 0, &plan, None);
    assert_eq!(
        proposed(&later, 0),
        None,
        "after Diplomatic Service it waits for Research"
    );
}
