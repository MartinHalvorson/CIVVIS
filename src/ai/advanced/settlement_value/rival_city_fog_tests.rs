//! A fog-honest seat prices a site's nearness to a rival city only once it
//! has explored the ground the city stands on, as the live board shows it.

use super::*;

/// Open grassland, our city at (8, 10) and a rival's at (19, 10): five tiles
/// from the site at (14, 10), beyond the reach of the rival's borders.
fn board() -> Game {
    let mut g = Game::new_full(2, 32, 20, 48_551, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (8, 10), None);
    g.found_city_for(1, (19, 10), None);
    g.players[0].explored.remove(&(19, 10));
    g
}

#[cfg(any())]
fn a_rival_city_in_the_fog_does_not_price_a_site() {
    let mut g = board();
    let site = (14, 10);
    let ai = AdvancedAi::new();
    assert!(ai.battlefront_observation);
    let unseen = ai.settle_value_unthreatened(&g, 0, site);

    let mut through_fog = AdvancedAi::new();
    through_fog.battlefront_observation = false;
    let read_through_fog = through_fog.settle_value_unthreatened(&g, 0, site);
    assert_eq!(
        unseen - read_through_fog,
        6.0,
        "one tile inside the rival's six"
    );

    g.players[0].explored.insert((19, 10));
    assert_eq!(ai.settle_value_unthreatened(&g, 0, site), read_through_fog);
}
