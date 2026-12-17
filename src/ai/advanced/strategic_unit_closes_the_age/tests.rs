use super::*;
use crate::rules::Yields;
use std::sync::Arc;

/// A one-city seat that can train a Horseman (Horseback Riding, 40 Horses in
/// stock), `short` Era Score below a Normal Age of 8, the era closing in five
/// turns, the city producing 40 a turn.
fn board(short: i64) -> (Game, u32) {
    let mut g = Game::new_full(1, 18, 10, 9_517, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    let city = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("horseback_riding"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("horses"), 40.0);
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
    let (_, turns) = seat(true)
        .strategic_unit_for(&g, 0, city)
        .expect("fixture: a strategic unit to train");
    g.world_era_countdown_end = Some(g.turn + turns as u32 + 1);
    (g, city)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
    } else {
    }
    ai
}

fn heads_a_strategic_unit(g: &Game, city: u32) -> bool {
    matches!(g.cities[&city].queue.first(), Some(Item::Unit { unit })
        if g.rules.units[unit].requires_resource.is_some())
}
