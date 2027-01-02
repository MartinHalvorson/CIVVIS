use crate::ai::advanced::{AdvancedAi, GrandStrategy};
use crate::game::Game;
use std::sync::Arc;

/// The Industrial Era start of the lab games: every government of the first two
/// tiers is open, the seat has had Merchant Republic and sits in `current`.
fn pushed_out_of_merchant_republic(current: &str, real: bool) -> Game {
    let mut g = Game::new_full(2, 18, 10, 41_045, 200, 0, false);
    g.turn = 168;
    for civic in [
        "political_philosophy",
        "divine_right",
        "reformed_church",
        "exploration",
    ] {
        g.players[0].civics.insert(civic.into());
    }
    g.players[0].government = Some(current.to_string());
    for had in ["merchant_republic", current] {
        g.players[0].past_governments.insert(had.to_string());
    }
    if real {
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    }
    g.open_government(0);
    g
}

fn after(mut g: Game, strategy: GrandStrategy) -> Option<String> {
    AdvancedAi::new().strategic_government(&mut g, 0, strategy);
    g.players[0].government.clone()
}

#[test]
fn a_real_seat_takes_the_best_government_it_has_not_had() {
    for current in ["classical_republic", "autocracy"] {
        let g = pushed_out_of_merchant_republic(current, true);
        assert_eq!(
            after(g, GrandStrategy::Science).as_deref(),
            Some("monarchy"),
            "from {current}"
        );
    }
}

#[test]
fn a_later_government_still_comes_first() {
    let mut g = pushed_out_of_merchant_republic("autocracy", true);
    g.players[0].civics.insert("class_struggle".into());
    assert_eq!(
        after(g, GrandStrategy::Science).as_deref(),
        Some("communism")
    );
}

#[test]
fn a_real_seat_in_the_best_it_can_reach_stays() {
    let g = pushed_out_of_merchant_republic("monarchy", true);
    assert_eq!(
        after(g, GrandStrategy::Science).as_deref(),
        Some("monarchy")
    );
}

/// Monarchy and Theocracy are spent as well: nothing with as many slots is left,
/// and the seat does not ask for what it cannot have.
#[test]
fn a_real_seat_that_had_them_all_stays() {
    let mut g = pushed_out_of_merchant_republic("classical_republic", true);
    for had in ["monarchy", "theocracy"] {
        g.players[0].past_governments.insert(had.to_string());
    }
    assert_eq!(
        after(g, GrandStrategy::Science).as_deref(),
        Some("classical_republic")
    );
}

/// Without a host nothing refuses the return: the seat pays two turns of Anarchy.
#[test]
fn a_simulated_seat_still_pays_for_the_return() {
    let mut g = pushed_out_of_merchant_republic("classical_republic", false);
    AdvancedAi::new().strategic_government(&mut g, 0, GrandStrategy::Science);
    assert_eq!(g.players[0].government, None);
    assert!(g.players[0].anarchy_turns > 0);
}
