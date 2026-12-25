use super::super::tests::{head, opening, unit_item};
use super::*;

/// The Deity opening with a Warrior behind us and The Wheel known: one Heavy
/// Chariot is 8 above it.
fn with_the_wheel(difficulty: &str, gene: bool) -> (Game, AdvancedAi, u32) {
    let (mut g, ai, city) = opening(difficulty, gene);
    g.players[0].techs.insert(crate::name!("wheel"));
    g.cities.get_mut(&city).unwrap().queue = vec![unit_item("archer")];
    (g, ai, city)
}

#[test]
fn the_first_better_soldier_goes_ahead_and_lifts_every_city() {
    let (mut g, ai, city) = with_the_wheel("deity", true);
    let before = g.city_strength(city);
    ai.claim_strong_soldier(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("heavy_chariot")));

    let away = g.nbrs(g.cities[&city].pos)[0];
    g.spawn_unit("heavy_chariot", 0, away);
    assert_eq!(g.city_strength(city), before + 8.0);
    g.cities.get_mut(&city).unwrap().queue = vec![unit_item("archer")];
    ai.claim_strong_soldier(&mut g, 0);
    assert_eq!(
        head(&g, city),
        Some(unit_item("archer")),
        "one of a tier is enough"
    );
}

#[test]
fn nothing_is_asked_with_the_gene_off_or_below_deity() {
    for (difficulty, gene) in [("deity", false), ("immortal", true), ("prince", true)] {
        let (mut g, ai, city) = with_the_wheel(difficulty, gene);
        ai.claim_strong_soldier(&mut g, 0);
        assert_eq!(head(&g, city), Some(unit_item("archer")), "{difficulty}");
    }
}

#[test]
fn a_settler_keeps_its_queue_and_archery_comes_first() {
    let (mut g, ai, city) = with_the_wheel("deity", true);
    g.cities.get_mut(&city).unwrap().queue = vec![unit_item("settler")];
    ai.claim_strong_soldier(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("settler")));

    let (mut g, ai, city) = with_the_wheel("deity", true);
    g.players[0].techs.remove(&crate::name!("archery"));
    ai.claim_strong_soldier(&mut g, 0);
    assert_eq!(head(&g, city), Some(unit_item("archer")));
}
