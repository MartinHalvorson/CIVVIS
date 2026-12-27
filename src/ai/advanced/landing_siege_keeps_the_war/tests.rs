//! Focused tests for the peace kept back by a siege about to land.

use super::*;
use std::sync::Arc;

/// We are at war with player 1, whose one city the forecast takes from turn 100.
fn board() -> (Game, AdvancedAi, Pos) {
    let mut g = Game::new_full(2, 40, 26, 71_204, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.turn = 100;
    power(&mut g, [200.0, 100.0]);
    let pos = g.cities[&g.player_city_ids(1)[0]].pos;
    let mut ai = AdvancedAi::new();
    ai.enable_siege_goes_on_the_forecast();
    ai.note_landing_siege(100, pos);
    (g, ai, pos)
}

fn power(g: &mut Game, of: [f64; 2]) {
    Arc::make_mut(&mut g.observed_military_power).extend(of.into_iter().enumerate());
}

#[cfg(any())]
fn a_siege_about_to_land_keeps_the_war() {
    let (mut g, ai, _) = board();
    assert!(ai.landing_siege_keeps_the_war(&g, 0, 1));
    for turn in 101..=100 + LANDING_GAP {
        g.turn = turn;
        assert!(
            ai.landing_siege_keeps_the_war(&g, 0, 1),
            "turn {turn}: a forecast swings, and the desk still remembers it"
        );
    }
    g.turn += 1;
    assert!(
        !ai.landing_siege_keeps_the_war(&g, 0, 1),
        "the forecast has gone quiet"
    );
}

#[cfg(any())]
fn it_does_not_keep_these_wars() {
    let kept = |change: fn(&mut Game, &mut AdvancedAi)| {
        let (mut g, mut ai, _) = board();
        change(&mut g, &mut ai);
        ai.landing_siege_keeps_the_war(&g, 0, 1)
    };
    assert!(!kept(|_, ai| ai.disable_siege_goes_on_the_forecast()));
    assert!(!kept(|g, _| power(g, [99.0, 100.0])), "they are stronger");
    assert!(
        !kept(|g, _| {
            let city = g.player_city_ids(1)[0];
            g.cities.get_mut(&city).unwrap().owner = 0;
        }),
        "the city is ours"
    );
    assert!(
        !kept(|g, _| {
            let city = g.player_city_ids(0)[0];
            let turn = g.turn;
            let city = g.cities.get_mut(&city).unwrap();
            city.last_attacked = turn;
            city.hp = 1;
        }),
        "a city of ours is falling"
    );
    assert!(
        !kept(|g, ai| {
            let pos = g.cities[&g.player_city_ids(1)[0]].pos;
            let run = ai.siege_forecast_hopeless.entry(pos).or_default();
            run.down_until = g.turn + 1;
        }),
        "the forecast has stood the siege down"
    );
}

#[cfg(any())]
fn one_promise_keeps_the_war_only_so_long() {
    let (mut g, mut ai, pos) = board();
    for turn in 101..100 + LANDING_PATIENCE {
        g.turn = turn;
        ai.note_landing_siege(turn, pos);
        assert!(ai.landing_siege_keeps_the_war(&g, 0, 1), "turn {turn}");
    }
    g.turn += 1;
    ai.note_landing_siege(g.turn, pos);
    assert!(!ai.landing_siege_keeps_the_war(&g, 0, 1), "it never fell");
    g.turn += LANDING_GAP + 1;
    ai.note_landing_siege(g.turn, pos);
    assert!(ai.landing_siege_keeps_the_war(&g, 0, 1), "a new promise");
}
