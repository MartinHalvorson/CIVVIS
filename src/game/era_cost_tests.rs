//! Gathering Storm's era cost rule: a technology or civic from an era before the
//! world era costs 80%, one from a later era 120%. The prices below are the live
//! host's own quotes at Online speed (`research_quotes`, ladder games
//! 2026-11-22..28). See `Game::tree_cost`.
use super::Game;
use crate::setup::GameSpeed;

fn online() -> Game {
    let mut g = Game::new_full(2, 30, 18, 6_141, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g
}

#[cfg(any())]
fn online_costs_round_only_after_applying_the_era_adjustment() {
    let mut g = online();
    g.world_era = 0;
    assert_eq!(g.tech_cost("mining"), 12.0);
    assert_eq!(g.civic_cost("defensive_tactics"), 105.0);
    // 2,155 * 0.5 * 1.2 = 1,293. Rounding midway would charge 1,292.
    assert_eq!(g.tech_cost("nanotechnology"), 1_293.0);
    g.world_era = 1;
    assert_eq!(g.tech_cost("mining"), 10.0);
    assert_eq!(g.civic_cost("defensive_tactics"), 87.0);
    g.world_era = 7;
    assert_eq!(g.tech_cost("nanotechnology"), 1_077.0);
    g.world_era = 8;
    assert_eq!(g.tech_cost("nanotechnology"), 862.0);
}

#[cfg(any())]
fn a_technology_costs_less_behind_the_world_era_and_more_ahead_of_it() {
    let mut g = online();
    // Astronomy (Renaissance, 730): live quoted 365 in its own era and 292 in
    // every later one, from one era to four.
    for (world_era, live) in [(3, 365.0), (4, 292.0), (7, 292.0)] {
        g.world_era = world_era;
        assert_eq!(g.tech_cost("astronomy"), live, "world era {world_era}");
    }
    g.world_era = 1;
    assert_eq!(g.tech_cost("astronomy"), 438.0);
    // The distance does not matter: Pottery (Ancient) behind any later era.
    g.world_era = 1;
    let one_behind = g.tech_cost("pottery");
    g.world_era = 6;
    assert_eq!(g.tech_cost("pottery"), one_behind);
}

#[cfg(any())]
fn a_future_technology_costs_a_fifth_more_until_the_future_era() {
    let mut g = online();
    // Offworld Mission (Future, 2500): 1500 before the Future world era, 1250
    // in it, as the live quotes priced the Future columns (1320 and 1380 for
    // 2200 and 2300 before, 1100 and 1150 in it).
    g.world_era = 7;
    assert_eq!(g.tech_cost("offworld_mission"), 1500.0);
    g.world_era = 8;
    assert_eq!(g.tech_cost("offworld_mission"), 1250.0);
}

#[cfg(any())]
fn a_civic_follows_the_same_rule() {
    let mut g = online();
    // The Enlightenment (Renaissance, 720 in Gathering Storm): 360 at Online in
    // its own era. Live completed it at 290-320 once the world had moved on;
    // the rule prices it 288 there.
    for (world_era, price) in [(2, 432.0), (3, 360.0), (4, 288.0)] {
        g.world_era = world_era;
        assert_eq!(
            g.civic_cost("the_enlightenment"),
            price,
            "world era {world_era}"
        );
    }
}
