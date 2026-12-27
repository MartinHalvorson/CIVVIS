//! `slot-kind-tiebreak` in the strategic production picker: the two Museums
//! score the same off the Culture plan, and the name decided.

use super::*;
use crate::ai::gold_buys_the_right_museum_tests::museum_city;

fn scores(ai: &AdvancedAi, g: &Game, city: u32, strategy: GrandStrategy) -> [f64; 2] {
    let plan = StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let counts = ai.counts(g, 0);
    ["archaeological_museum", "art_museum"].map(|name| {
        let item = Item::Building {
            building: Name::new(name),
        };
        assert!(g.can_produce(0, city, &item), "{name}");
        ai.production_value(g, 0, city, &item, &plan, &counts)
    })
}

/// Yasodharapura and Nagara Jayasri, `rhai5-ffa-20261225T042810Z` t147 and
/// t149: a Culture seat on the Recovery plan put up its second and third
/// Archaeological Museum, three artifacts in nine slots, while Titian and
/// Hokusai waited to the last turn for a place.
#[cfg(any())]
fn the_picker_takes_the_museum_great_artists_can_fill() {
    let (g, city) = museum_city();
    for strategy in [GrandStrategy::Recovery, GrandStrategy::Science] {
        let mut ai = AdvancedAi::new();
        ai.base.slot_kind_tiebreak = false;
        let [dig, art] = scores(&ai, &g, city, strategy);
        assert_eq!(dig, art, "a tie the name decided");
        ai.base.slot_kind_tiebreak = true;
        let [dig, after] = scores(&ai, &g, city, strategy);
        assert_eq!(after, art, "the Art Museum keeps its score");
        assert!(
            dig < art && art - dig < 1.0,
            "{dig} v {art}: only a tie-break"
        );
    }
}

/// A Culture seat still builds its first Archaeological Museum.
#[cfg(any())]
fn a_wanted_dig_museum_keeps_its_bonus() {
    let (g, city) = museum_city();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.base.slot_kind_tiebreak = true;
    ai.enable_culture_digs_one_museum();
    let [dig, art] = scores(&ai, &g, city, GrandStrategy::Recovery);
    assert!(dig > art, "{dig} v {art}");
}
