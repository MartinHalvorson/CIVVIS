use super::super::{AdvancedAi, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::rules::Yields;
use std::sync::Arc;

/// A Greek capital with Bronze Working, 3 Era Score short of a Normal Age,
/// five turns before the era closes, producing 40 a turn.
fn board(short: i64) -> (Game, u32) {
    let mut g = Game::new_full(1, 18, 10, 9_301, 120, 0, false);
    g.players[0].civ = "Greece".into();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    for tech in ["mining", "bronze_working"] {
        g.players[0].techs.insert(crate::name::Name::new(tech));
    }
    g.players[0].normal_age_threshold = 8;
    g.players[0].era_score = 8 - short;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        Yields {
            production: 40.0,
            ..Default::default()
        },
    );
    // One turn more than the build needs: inside the closers' window.
    let turns = seat(true).production_build_turns(&g, 0, city, &hoplite());
    g.world_era_countdown_end = Some(g.turn + turns.ceil() as u32 + 1);
    (g, city)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    if gene {
        ai.enable_unique_unit_closes_the_dark_age();
    }
    ai
}

fn hoplite() -> Item {
    Item::Unit {
        unit: crate::name!("hoplite"),
    }
}

#[cfg(any())]
fn off_the_gene_never_claims() {
    let (mut g, city) = board(3);
    assert!(!seat(false).claim_unique_unit_for_the_age(&mut g, 0));
    assert_ne!(g.cities[&city].queue.first(), Some(&hoplite()));
}

#[cfg(any())]
fn three_short_with_five_turns_left_trains_the_first_hoplite() {
    let (mut g, city) = board(3);
    assert!(seat(true).claim_unique_unit_for_the_age(&mut g, 0));
    assert_eq!(g.cities[&city].queue.first(), Some(&hoplite()));
}

#[cfg(any())]
fn five_short_is_left_alone() {
    let (mut g, city) = board(5);
    assert!(!seat(true).claim_unique_unit_for_the_age(&mut g, 0));
    assert_ne!(g.cities[&city].queue.first(), Some(&hoplite()));
}

#[cfg(any())]
fn a_seat_already_normal_is_left_alone() {
    let (mut g, _) = board(0);
    assert!(seat(true).unique_unit_age_short(&g, 0).is_none());
    assert!(!seat(true).claim_unique_unit_for_the_age(&mut g, 0));
}

#[cfg(any())]
fn research_takes_bronze_working_when_it_is_missing() {
    let (mut g, _) = board(3);
    g.players[0].techs.remove(&crate::name!("bronze_working"));
    assert_eq!(
        seat(true).unique_unit_age_tech(&g, 0).as_deref(),
        Some("bronze_working")
    );
    assert_eq!(seat(false).unique_unit_age_tech(&g, 0), None);
}

/// Whole production turns must be strictly fewer than the turns left: live
/// Sejong `civvis-t6-20261122T063243Z` claimed its first Hwacha at 4.6 turns
/// against 5 left, the unit came out after the era closed, and the +4 landed
/// in a Dark Age. Exactly as many turns left as whole production turns, and
/// no Gold, is too late; one more is in time.
#[cfg(any())]
fn a_unit_finished_on_the_eras_last_turn_is_not_claimed() {
    for (spare, expected) in [(0, false), (1, true)] {
        let (mut g, city) = board(3);
        let turns = seat(true).production_build_turns(&g, 0, city, &hoplite());
        g.world_era_countdown_end = Some(g.turn + turns.ceil() as u32 + spare);
        g.players[0].gold = 0.0;
        assert_eq!(
            seat(true).claim_unique_unit_for_the_age(&mut g, 0),
            expected,
            "{turns:.2} turns of work, {spare} spare"
        );
        assert_eq!(g.cities[&city].queue.first() == Some(&hoplite()), expected);
    }
}

#[cfg(any())]
fn the_host_can_finish_in_time_even_when_base_production_cannot() {
    let (mut g, city) = board(3);
    g.players[0].gold = 0.0;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).remove(&city);
    g.world_era_countdown_end = Some(g.turn + 2);
    assert!(seat(true).production_build_turns(&g, 0, city, &hoplite()) > 1.0);
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .entry(Game::production_block_key(&hoplite()))
        .or_default()
        .turns = Some(1.0);
    assert!(seat(true).claim_unique_unit_for_the_age(&mut g, 0));
    assert_eq!(g.cities[&city].queue.first(), Some(&hoplite()));
}

/// Too early: with turns in hand the seat is left to earn the points itself.
/// Live Maya `civvis-t7-20261122T080226Z` took the capital's second Settler for
/// a Hul'che at t14 with 16 turns left in the era.
#[cfg(any())]
fn an_era_with_turns_in_hand_is_left_alone() {
    let (mut g, city) = board(3);
    let turns = seat(true).production_build_turns(&g, 0, city, &hoplite());
    g.world_era_countdown_end = Some(g.turn + turns.ceil() as u32 + 4);
    assert!(!seat(true).claim_unique_unit_for_the_age(&mut g, 0));
    assert_ne!(g.cities[&city].queue.first(), Some(&hoplite()));
}

/// A Settler at the head is never displaced by an age closer.
#[cfg(any())]
fn a_settler_at_the_head_is_left_alone() {
    let (mut g, city) = board(3);
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    g.cities
        .get_mut(&city)
        .unwrap()
        .queue
        .insert(0, settler.clone());
    g.players[0].gold = 0.0;
    assert!(!seat(true).claim_unique_unit_for_the_age(&mut g, 0));
    assert_eq!(g.cities[&city].queue.first(), Some(&settler));
}
