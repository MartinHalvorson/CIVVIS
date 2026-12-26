use super::*;
use std::sync::Arc;

/// Fresh-water, coast-only and dry inland sites on the same board.
fn plots(g: &Game) -> (Pos, Pos, Pos) {
    let land: Vec<Pos> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile)))
        .collect();
    let fresh = land
        .iter()
        .copied()
        .find(|pos| g.city_site_water(0, *pos).0);
    let coast = land
        .iter()
        .copied()
        .find(|pos| g.city_site_water(0, *pos) == (false, true));
    let dry = land
        .iter()
        .copied()
        .find(|pos| g.city_site_water(0, *pos) == (false, false));
    (
        fresh.expect("the board has a fresh-water plot"),
        coast.expect("the board has a coast-only plot"),
        dry.expect("the board has a dry inland plot"),
    )
}

#[cfg(any())]
fn a_live_plot_uses_the_hosts_fresh_water_answer() {
    let mut g = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let (fresh, coast, _) = plots(&g);
    let stock = AdvancedAi::new();
    let observed = Arc::make_mut(&mut g.observed_fresh_water);
    observed.insert(coast, true);
    observed.insert(fresh, false);
    assert_eq!(stock.fresh_water_site_bonus(&g, 0, coast), 4.0);
    assert_eq!(stock.fresh_water_site_bonus(&g, 0, fresh), 0.0);
}
