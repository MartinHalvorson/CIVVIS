use super::super::*;
use crate::game::Action;
use std::sync::Arc;

/// Four cities of ours in a row; Pingala holds the capital with its
/// two-promotion foundation and Magnus holds the second city, unpromoted;
/// one title is unspent. A Science plan.
fn board() -> (Game, AdvancedAi, StrategicPlan, Vec<u32>) {
    let mut g = Game::new_full(2, 40, 20, 366900, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let cities: Vec<u32> = [(6, 8), (12, 8), (18, 8), (24, 8)]
        .into_iter()
        .map(|pos| g.found_city_for(0, pos, None))
        .collect();
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 4);
    g.apply(
        0,
        &Action::AppointGovernor {
            governor: "pingala".into(),
            city: cities[0],
        },
    )
    .unwrap();
    for promotion in ["researcher", "connoisseur"] {
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: "pingala".into(),
                promotion: promotion.into(),
            },
        )
        .unwrap();
    }
    g.apply(
        0,
        &Action::AppointGovernor {
            governor: "magnus".into(),
            city: cities[1],
        },
    )
    .unwrap();
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 5);
    assert_eq!(g.governor_titles_available(0), 1);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, cities)
}

/// The fourth city stands at 60 Loyalty and loses 8 a turn: it flips in
/// under eight turns.
fn bleed(g: &mut Game, city: u32) {
    g.cities.get_mut(&city).unwrap().loyalty = 60.0;
    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(city, -8.0);
    assert!(crate::ai::BasicAi::city_bleeds_loyalty(g, &g.cities[&city]));
}

#[test]
fn bleeding_city_draws_a_new_governor_is_opt_in() {
    assert!(!AdvancedAi::targeting(VictoryTarget::Science).bleeding_city_draws_a_new_governor);
}

/// Off, the title deepens Magnus while the city bleeds; on, it posts a new
/// Governor to the bleeding city and journals why.
#[test]
fn the_bleeding_city_draws_the_title() {
    let (mut off_game, off, plan, cities) = board();
    bleed(&mut off_game, cities[3]);
    off.strategic_governors(&mut off_game, 0, &plan);
    assert_eq!(off_game.players[0].governor_roster.len(), 2);
    assert_eq!(
        off_game.players[0].governor_roster["magnus"]
            .promotions
            .len(),
        1
    );

    let (mut g, mut ai, plan, cities) = board();
    bleed(&mut g, cities[3]);
    ai.enable_bleeding_city_draws_a_new_governor();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.strategic_governors(&mut g, 0, &plan);
    let roster = &g.players[0].governor_roster;
    assert_eq!(roster.len(), 3, "a third Governor");
    assert!(roster["magnus"].promotions.is_empty(), "Magnus waits");
    assert!(
        roster.values().any(|state| state.city == Some(cities[3])),
        "the new Governor holds the bleeding city"
    );
    let thoughts = ai.journal().since(0).thoughts;
    assert!(
        thoughts.iter().any(|thought| thought
            .detail
            .contains("bleeding-city-draws-a-new-governor")),
        "the fire is journalled"
    );
}

/// With no city bleeding the stock order runs: the title deepens Magnus.
#[test]
fn a_loyal_empire_keeps_the_stock_order() {
    let (mut g, mut ai, plan, _) = board();
    ai.enable_bleeding_city_draws_a_new_governor();
    ai.strategic_governors(&mut g, 0, &plan);
    assert_eq!(g.players[0].governor_roster.len(), 2);
    assert_eq!(g.players[0].governor_roster["magnus"].promotions.len(), 1);
}

/// Before any Governor's foundation the stock order runs even for a
/// bleeding city.
#[test]
fn the_first_foundation_comes_first() {
    let mut g = Game::new_full(2, 40, 20, 366900, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let capital = g.found_city_for(0, (6, 8), None);
    let other = g.found_city_for(0, (12, 8), None);
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 1);
    g.apply(
        0,
        &Action::AppointGovernor {
            governor: "pingala".into(),
            city: capital,
        },
    )
    .unwrap();
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 2);
    bleed(&mut g, other);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_bleeding_city_draws_a_new_governor();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
        rush: false,
    };
    ai.strategic_governors(&mut g, 0, &plan);
    assert_eq!(g.players[0].governor_roster.len(), 1);
    assert_eq!(g.players[0].governor_roster["pingala"].promotions.len(), 1);
}
