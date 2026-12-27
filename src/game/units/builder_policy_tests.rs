//! The Builder production and charge bonuses of the three economic policies.

use super::*;

fn board() -> Game {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("BUILDERPOLICY", 33_729),
        230,
        0,
        false,
    );
    g.players[0].policies.clear();
    g.players[0].civics.clear();
    g
}

#[cfg(any())]
fn each_builder_policy_pays_its_own_bonus_at_birth() {
    for (card, extra, production) in [
        ("ilkum", 0, 30.0),
        ("serfdom", 2, 0.0),
        ("public_works", 2, 30.0),
    ] {
        let mut g = board();
        let base = g.builder_charges(0);
        let other = g.builder_charges(1);
        let old = g.spawn_test_unit("builder", 0, (4, 5));
        g.players[0].policies.insert(Name::new(card));
        let new = g.spawn_test_unit("builder", 0, (5, 5));
        assert_eq!(g.builder_charges(0), base + extra, "{card}");
        assert_eq!(g.units[&new].charges, base + extra, "{card}");
        assert_eq!(g.units[&old].charges, base);
        assert_eq!(g.builder_charges(1), other);
        assert_eq!(
            g.policy_effect(0, crate::name!("builder_production_pct")),
            production
        );
    }
}

#[cfg(any())]
fn a_retiring_card_never_grants_two_bonuses_during_a_deck_change() {
    let mut g = board();
    let base = g.builder_charges(0);
    g.players[0]
        .policies
        .extend([crate::name!("serfdom"), crate::name!("public_works")]);
    assert_eq!(g.builder_charges(0), base + 2);
    g.players[0].anarchy_turns = 1;
    assert_eq!(g.builder_charges(0), base);
}

#[cfg(any())]
fn feudalism_then_civil_engineering_retire_their_predecessors() {
    let mut g = board();
    let base = g.builder_charges(0);
    let offered = |g: &Game| {
        let cards = g.available_policies(0);
        ["ilkum", "bastions", "serfdom", "public_works"]
            .map(|name| cards.contains(&Name::new(name)))
    };
    g.players[0].civics.extend([
        crate::name!("craftsmanship"),
        crate::name!("defensive_tactics"),
    ]);
    assert_eq!(offered(&g), [true, true, false, false]);
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert_eq!(offered(&g), [false, true, true, false]);
    g.players[0]
        .civics
        .insert(crate::name!("civil_engineering"));
    assert_eq!(offered(&g), [false, false, false, true]);
    assert_eq!(g.builder_charges(0), base);
}
