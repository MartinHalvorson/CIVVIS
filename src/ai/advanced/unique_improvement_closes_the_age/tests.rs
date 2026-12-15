use super::super::{AdvancedAi, GrandStrategy, VictoryTarget};
use super::UNIQUE_IMPROVEMENT_AGE_PREMIUM;
use crate::game::{Action, Game};
use crate::Pos;

/// A Persian capital with Early Empire, `short` Era Score below a Normal Age,
/// three turns before the era closes, and an owned tile a Pairidaeza fits.
fn board(short: i64) -> (Game, Pos) {
    let mut g = Game::new_full(1, 18, 10, 9_311, 120, 0, false);
    g.players[0].civ = "Persia".into();
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.players[0].normal_age_threshold = 8;
    g.players[0].era_score = 8 - short;
    g.world_era_countdown_end = Some(g.turn + 3);
    let city = g.player_city_ids(0)[0];
    let site = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| {
            g.valid_builder_improvements(0, *pos)
                .iter()
                .any(|imp| imp.as_str() == "pairidaeza")
        })
        .min()
        .expect("a tile the Pairidaeza fits");
    (g, site)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    if gene {
        ai.enable_unique_improvement_closes_the_dark_age();
    }
    ai
}

#[cfg(any())]
fn off_the_gene_prices_nothing() {
    let (g, _) = board(3);
    assert_eq!(
        seat(false).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        0.0
    );
    assert!(seat(false).unique_improvement_age_short(&g, 0).is_none());
}

#[cfg(any())]
fn three_short_with_the_era_closing_prices_the_pairidaeza() {
    let (g, _) = board(3);
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        UNIQUE_IMPROVEMENT_AGE_PREMIUM
    );
    assert_eq!(seat(true).unique_improvement_age_short(&g, 0), Some((3, 3)));
}

#[cfg(any())]
fn an_ordinary_improvement_earns_no_premium() {
    let (g, _) = board(3);
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "farm"),
        0.0
    );
}

#[cfg(any())]
fn another_civilizations_improvement_earns_no_premium() {
    let (mut g, _) = board(3);
    g.players[0].civ = "Greece".into();
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        0.0
    );
}

#[cfg(any())]
fn five_short_is_left_alone() {
    let (g, _) = board(5);
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        0.0
    );
}

#[cfg(any())]
fn a_seat_already_normal_is_left_alone() {
    let (g, _) = board(0);
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        0.0
    );
}

#[cfg(any())]
fn a_moment_already_earned_is_left_alone() {
    let (mut g, _) = board(3);
    g.players[0].counters.insert(
        "historic_moment_awards:MOMENT_IMPROVEMENT_CONSTRUCTED_FIRST_UNIQUE".into(),
        1,
    );
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        0.0
    );
}

#[cfg(any())]
fn an_era_far_from_closing_is_left_alone() {
    let (mut g, _) = board(3);
    g.world_era_countdown_end = Some(g.turn + 20);
    assert_eq!(
        seat(true).unique_improvement_age_premium(&g, 0, "pairidaeza"),
        0.0
    );
}

#[cfg(any())]
fn the_builder_ranks_the_pairidaeza_first() {
    let (g, site) = board(3);
    let ranked = seat(true).worthwhile_improvements(&g, 0, site, GrandStrategy::Culture);
    assert_eq!(ranked.first().map(|imp| imp.as_str()), Some("pairidaeza"));
}

/// The premium lifts every tile the Pairidaeza fits alike, so the Builder may
/// walk to a better one than the fixture's: within a few steps it places one
/// somewhere in the city, and that closes the age.
#[cfg(any())]
fn a_builder_places_it_and_closes_the_age() {
    let (mut g, site) = board(3);
    let builder = g.spawn_unit("builder", 0, site);
    let city = g.player_city_ids(0)[0];
    let placed = |g: &Game| {
        g.cities[&city].owned_tiles.iter().any(|pos| {
            g.map.tiles[pos]
                .improvement
                .as_ref()
                .is_some_and(|imp| imp.as_str() == "pairidaeza")
        })
    };
    let mut ai = seat(true);
    for _ in 0..6 {
        if placed(&g) || !g.units.contains_key(&builder) {
            break;
        }
        g.units.get_mut(&builder).unwrap().moves_left = 2.0;
        ai.advanced_builder_step_unfiltered(&mut g, 0, builder, GrandStrategy::Culture);
    }
    assert!(
        placed(&g),
        "the Builder places the Pairidaeza within six steps"
    );
    assert!(g.players[0].era_score >= g.players[0].normal_age_threshold);
}
