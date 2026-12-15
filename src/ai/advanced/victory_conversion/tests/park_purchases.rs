//! Host Faith offers, route budgets and advance saving for national parks.

use super::*;
use crate::game::HostPurchaseEntry;

fn offers(g: &mut Game, cid: u32, entries: &[(&str, f64)]) {
    let menu = entries
        .iter()
        .map(|(name, price)| {
            (
                format!("unit:{name}"),
                HostPurchaseEntry {
                    gold: None,
                    faith: Some(*price),
                },
            )
        })
        .collect();
    std::sync::Arc::make_mut(&mut g.host_purchasable).insert(cid, menu);
}

fn ready_park() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    ai.enable_culture_faith_reservation();
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0].faith = 2000.0;
    park(&mut g, home);
    offers(&mut g, home, &[]);
    (g, ai, home, enemy)
}

#[cfg(any())]
fn find_the_first_seller_even_past_three_closer_cities_without_an_offer() {
    let (mut g, ai, _, _) = ready_park();
    for pos in [(10, 4), (5, 10)] {
        let cid = g.found_city_for(0, pos, None);
        offers(&mut g, cid, &[]);
    }
    let seller = g.found_city_for(0, (13, 12), None);
    offers(&mut g, seller, &[("naturalist", 625.0)]);
    assert_eq!(
        ai.tourism_opportunity(&g, 0),
        Some((crate::name!("naturalist"), 625.0, seller))
    );
    assert_eq!(ai.conversion_faith_reserve(&g, 0, 10.0), 625.0);
    assert!(ai.conversion_culture_purchase(&mut g, 0));
    assert_eq!(g.players[0].faith, 1375.0);
    assert!(g
        .units
        .values()
        .any(|u| u.kind == "naturalist" && u.pos == g.cities[&seller].pos));
}

#[cfg(any())]
fn an_unavailable_naturalist_cannot_displace_a_band_with_a_known_venue() {
    let (mut g, ai, home, enemy) = ready_park();
    assert!(ai.tourism_opportunity(&g, 0).is_none());
    let venue = g.nbrs(g.cities[&enemy].pos)[0];
    let tile = g.map.tiles.get_mut(&venue).unwrap();
    tile.owner_city = Some(enemy);
    tile.wonder = Some(crate::name!("pyramids"));
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .wonders
        .insert(crate::name!("pyramids"), venue);
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    offers(&mut g, home, &[("rock_band", 300.0)]);
    assert_eq!(
        ai.tourism_opportunity(&g, 0),
        Some((crate::name!("rock_band"), 300.0, home))
    );
    assert!(ai.conversion_culture_purchase(&mut g, 0));
    assert_eq!(g.players[0].faith, 1700.0);
    assert!(g.units.values().any(|u| u.kind == "rock_band"));
}

#[cfg(any())]
fn reserve_before_unlock_and_while_saving_then_take_the_discounted_quote() {
    let (mut g, ai, home, _) = ready_park();
    let nominal = g.naturalist_purchase_cost(0);
    g.players[0].civics.remove(&crate::name!("conservation"));
    g.players[0].civic = Some("conservation".into());
    assert_eq!(ai.conversion_faith_reserve(&g, 0, 0.0), nominal);
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0].civic = None;
    g.players[0].faith = nominal * 0.75;
    assert_eq!(ai.conversion_faith_reserve(&g, 0, 0.0), nominal);
    let seller = g.found_city_for(0, (10, 4), None);
    offers(&mut g, seller, &[("naturalist", nominal * 0.5)]);
    assert_eq!(ai.conversion_faith_reserve(&g, 0, 0.0), nominal * 0.5);
    assert!(ai.conversion_culture_purchase(&mut g, 0));
    assert_eq!(g.players[0].faith, nominal * 0.25);
    assert!(g
        .units
        .values()
        .any(|u| u.kind == "naturalist" && u.pos != g.cities[&home].pos));
}
