//! What a resource pays the district, the Fishery and the settler beside it:
//! nothing while its player cannot see it, and nothing ever from an Antiquity
//! Site or a Shipwreck.

use super::owned_adjacency_tests::border;
use super::*;
use crate::game::adjacency::PlotAdjacencies;

/// What `district` at `site` is paid for its neighbours, as a plan and as it
/// stands, with the rules' shared tables and from the rules themselves.
fn paid(g: &Game, district: &str, site: Pos) -> f64 {
    let district = Name::new(district);
    let shared = Arc::clone(&g.rules);
    let mut apart = g.clone();
    apart.rules = Arc::new((*shared).clone());
    let plan = g.district_adjacency(district, site, None).total();
    assert_eq!(apart.district_adjacency(district, site, None).total(), plan);
    let mut lines = Vec::new();
    let told = g.district_adjacency(district, site, Some(&mut lines));
    assert_eq!(told.total(), plan);
    let bare = {
        let mut bare = g.clone();
        for pos in g.nbrs(site) {
            bare.map.tiles.get_mut(&pos).unwrap().resource = None;
        }
        let nothing = bare.district_adjacency(district, site, None).total();
        bare.district_yields_uncached(district, site).total() - nothing
    };
    for board in [g, &apart] {
        let standing = board.district_yields_uncached(district, site).total();
        assert_eq!(standing - bare, plan, "{district}");
    }
    plan
}

fn lay(g: &mut Game, pos: Pos, terrain: &str, resource: &str) {
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = Name::new(terrain);
    tile.resource = Some(Name::new(resource));
}

#[test]
fn hidden_coal_pays_an_industrial_zone_from_industrialization_on() {
    let (mut g, site, ..) = border();
    let ring = g.nbrs(site);
    lay(&mut g, ring[0], "plains", "coal");
    assert_eq!(paid(&g, "industrial_zone", site), 0.0);
    g.players[1].techs.insert(crate::name!("industrialization"));
    assert_eq!(paid(&g, "industrial_zone", site), 0.0, "a rival sees it");
    g.players[0].techs.insert(crate::name!("industrialization"));
    assert_eq!(paid(&g, "industrial_zone", site), 1.0);
    lay(&mut g, ring[1], "plains", "uranium");
    assert_eq!(paid(&g, "industrial_zone", site), 1.0);
}

#[test]
fn a_harbor_is_paid_for_oil_it_can_see_and_never_for_a_shipwreck() {
    let (mut g, site, ..) = border();
    g.map.tiles.get_mut(&site).unwrap().terrain = crate::name!("coast");
    let ring = g.nbrs(site);
    lay(&mut g, ring[0], "coast", "fish");
    lay(&mut g, ring[1], "coast", "oil");
    lay(&mut g, ring[2], "coast", "shipwreck");
    assert_eq!(paid(&g, "harbor", site), 1.0);
    g.players[0].techs.insert(crate::name!("refining"));
    assert_eq!(paid(&g, "harbor", site), 2.0);
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    assert_eq!(paid(&g, "harbor", site), 2.0);
}

#[test]
fn a_hansa_is_paid_for_every_resource_in_sight_but_an_antiquity_site() {
    let (mut g, site, ..) = border();
    let ring = g.nbrs(site);
    for (at, resource) in ["wheat", "silk", "horses", "antiquity_site"]
        .into_iter()
        .enumerate()
    {
        lay(&mut g, ring[at], "plains", resource);
    }
    g.players[0].civics.insert(crate::name!("natural_history"));
    assert_eq!(paid(&g, "hansa", site), 2.0);
    g.players[0].techs.insert(crate::name!("animal_husbandry"));
    assert_eq!(paid(&g, "hansa", site), 3.0);
}

#[test]
fn a_fishery_is_fed_by_the_sea_resources_its_owner_can_see() {
    let (mut g, site, ..) = border();
    let ring = g.nbrs(site);
    {
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("coast");
        tile.improvement = Some(crate::name!("fishery"));
    }
    let food = |g: &Game| g.player_tile_yields(0, site, &g.map.tiles[&site]).food;
    let alone = food(&g);
    lay(&mut g, ring[0], "coast", "fish");
    lay(&mut g, ring[1], "coast", "oil");
    lay(&mut g, ring[2], "coast", "shipwreck");
    assert_eq!(food(&g) - alone, 1.0);
    g.players[0].techs.insert(crate::name!("refining"));
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    assert_eq!(food(&g) - alone, 2.0);
}

/// A plot nobody owns is judged by who would settle it, and a scan that has
/// priced it once prices it again when a technology brings a deposit in sight.
#[test]
fn a_settler_prices_a_deposit_once_it_can_be_seen() {
    let (mut g, site, ..) = border();
    g.map.tiles.get_mut(&site).unwrap().owner_city = None;
    let ring = g.nbrs(site);
    lay(&mut g, ring[0], "plains", "coal");
    let zone = crate::name!("industrial_zone");
    let plan = |g: &Game, pid| {
        g.district_adjacency_for_player(zone, site, None, None, Some(pid))
            .production
    };
    let center = ring[3];
    let price = |g: &Game, plots: &mut PlotAdjacencies| {
        g.settlement_adjacency_summary_from_positions(0, center, &[site], plots)
    };
    // The plots priced by the last scan are kept for the next one.
    let scan = |g: &Game| {
        let kept = PlotAdjacencies::with_scratch(|plots| price(g, plots));
        assert_eq!(kept, price(g, &mut PlotAdjacencies::default()));
        kept.production
    };
    let blind = scan(&g);
    assert_eq!((plan(&g, 0), plan(&g, 1)), (0.0, 0.0));
    g.players[0].techs.insert(crate::name!("industrialization"));
    assert_eq!((plan(&g, 0), plan(&g, 1)), (1.0, 0.0));
    assert_eq!(scan(&g) - blind, 1.0);
}
