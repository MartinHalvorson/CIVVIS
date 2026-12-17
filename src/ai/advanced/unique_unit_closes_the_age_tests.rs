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
    if gene {}
    ai
}

fn hoplite() -> Item {
    Item::Unit {
        unit: crate::name!("hoplite"),
    }
}
