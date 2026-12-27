//! `slot-kind-tiebreak` for Gold: the two Museums cost and yield the same, so
//! the name decided, and the Archaeological one was bought.

use super::*;
use crate::game::HostPurchaseEntry;
use std::sync::Arc;

const DIG: &str = "archaeological_museum";
const ART: &str = "art_museum";

/// One city with a Theater Square and an Amphitheater, 2,000 Gold, and a host
/// that sells the two Museums, and nothing else, at one price.
pub(super) fn museum_city() -> (Game, u32) {
    let (mut g, cities) =
        crate::ai::industrial_zones::tests::producer_empire("GOLDMUSEUM", 475_300, 2);
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    g.players[0].gold = 2_000.0;
    let city = cities[0];
    crate::game::install_test_district(&mut g, city, "theater_square");
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let menu = [DIG, ART].map(|name| {
        (
            format!("building:{name}"),
            HostPurchaseEntry {
                gold: Some(580.0),
                faith: None,
            },
        )
    });
    Arc::make_mut(&mut g.host_purchasable).insert(city, menu.into_iter().collect());
    (g, city)
}

fn museum(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn bought(on: bool, g: &Game, city: u32) -> Vec<Name> {
    let mut ai = BasicAi::new();
    ai.slot_kind_tiebreak = on;
    let mut board = g.clone();
    ai.buy_gold_infrastructure(&mut board, 0, &[city], 100.0, false);
    [DIG, ART]
        .map(Name::new)
        .into_iter()
        .filter(|name| board.cities[&city].buildings.contains(name))
        .collect()
}

#[cfg(any())]
fn gold_buys_the_museum_great_artists_can_fill() {
    let (g, city) = museum_city();
    for name in [DIG, ART] {
        assert!(g.can_produce(0, city, &museum(name)), "{name}");
    }
    assert_eq!(bought(false, &g, city), vec![Name::new(DIG)], "by name");
    assert_eq!(bought(true, &g, city), vec![Name::new(ART)]);
}

/// Eshnunna and Mari, `rhai5-ffa-20261224T082902Z` t134 and t155: an Art
/// Museum in progress for a waiting Great Artist, and the other one bought.
#[cfg(any())]
fn gold_never_buys_over_an_art_museum_in_progress() {
    let (mut g, city) = museum_city();
    g.cities.get_mut(&city).unwrap().queue = vec![museum(ART)];
    let mut ai = BasicAi::new();
    ai.slot_kind_tiebreak = true;
    let wrong = |ai: &BasicAi, g: &Game, name: &str, wanted: bool| {
        ai.buys_the_wrong_museum(g, 0, city, Name::new(name), wanted)
    };
    for wanted in [false, true] {
        assert!(wrong(&ai, &g, DIG, wanted), "wanted={wanted}");
        assert!(!wrong(&ai, &g, ART, wanted), "wanted={wanted}");
    }
    assert!(!bought(true, &g, city).contains(&Name::new(DIG)));

    // Nothing queued: a seat that still wants one for its digs may buy it.
    g.cities.get_mut(&city).unwrap().queue.clear();
    assert!(wrong(&ai, &g, DIG, false));
    assert!(!wrong(&ai, &g, DIG, true));
    ai.slot_kind_tiebreak = false;
    assert!(!wrong(&ai, &g, DIG, false), "gene off");
}
