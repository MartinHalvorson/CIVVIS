//! General district pairs, Seowon penalties and named bonuses at a border.

use super::*;
use crate::game::adjacency::PlanAssumption;

pub(super) fn border() -> (Game, Pos, u32, u32) {
    let mut g = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
    let [home, other] = [0, 1].map(|pid| {
        g.players[pid].civ = "Rome".to_owned();
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let city = g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
        city
    });
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|p| g.nbrs(*p).len() == 6 && g.cities.values().all(|city| g.wdist(city.pos, *p) > 3))
        .unwrap();
    for p in g.wdisk(site, 1) {
        let t = g.map.tiles.get_mut(&p).unwrap();
        t.terrain = crate::name!("plains");
        t.feature = None;
        t.resource = None;
        t.hills = false;
        t.owner_city = None;
    }
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(home);
    (g, site, home, other)
}

#[cfg(any())]
fn a_foreign_zone_does_not_reduce_the_seowon_or_complete_a_campus_pair() {
    let (mut g, site, home, other) = border();
    let ring = g.nbrs(site);
    let zone = g.map.tiles.get_mut(&ring[0]).unwrap();
    zone.district = Some(crate::name!("industrial_zone"));
    zone.owner_city = Some(other);
    let seowon = crate::name!("seowon");
    assert_eq!(g.district_adjacency(seowon, site, None).science, 4.0);
    let local = g.map.tiles.get_mut(&ring[1]).unwrap();
    local.district = Some(crate::name!("commercial_hub"));
    local.owner_city = Some(home);
    let campus = crate::name!("campus");
    assert_eq!(g.district_adjacency(campus, site, None).science, 0.0);
    assert_eq!(g.district_adjacency(seowon, site, None).science, 3.0);
    g.map.tiles.get_mut(&ring[0]).unwrap().owner_city = Some(home);
    assert_eq!(g.district_adjacency(campus, site, None).science, 1.0);
    assert_eq!(g.district_adjacency(seowon, site, None).science, 2.0);
    g.map.tiles.get_mut(&ring[0]).unwrap().pillaged = true;
    assert_eq!(g.district_adjacency(campus, site, None).science, 0.0);
}

#[cfg(any())]
fn a_city_center_pairs_with_a_district_of_the_same_player_across_city_lines() {
    let (mut g, site, home, _) = border();
    let ring = g.nbrs(site);
    let foreign = g.found_city_for(1, ring[0], None);
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(home);
    let local = g.map.tiles.get_mut(&ring[1]).unwrap();
    local.district = Some(crate::name!("commercial_hub"));
    local.owner_city = Some(home);
    let campus = crate::name!("campus");
    assert_eq!(g.district_adjacency(campus, site, None).science, 0.0);
    g.cities.get_mut(&foreign).unwrap().owner = 0;
    assert_eq!(g.district_adjacency(campus, site, None).science, 1.0);
}

/// Live, Myriv's Harbor was paid 2 Gold beside its ruined City Center, where a whole one
/// makes it 8.
#[cfg(any())]
fn a_ruined_city_center_is_no_neighbor() {
    let (mut g, _, home, _) = border();
    let center = g.cities[&home].pos;
    let site = g.nbrs(center)[0];
    for p in g.wdisk(site, 1) {
        let t = g.map.tiles.get_mut(&p).unwrap();
        (t.terrain, t.feature, t.resource) = (crate::name!("coast"), None, None);
        t.hills = false;
    }
    let harbor = crate::name!("harbor");
    let whole = g.district_adjacency(harbor, site, None).gold;
    g.cities.get_mut(&home).unwrap().center_pillaged = true;
    let ruined = g.district_adjacency(harbor, site, None).gold;
    assert_eq!((whole, ruined), (2.0, 0.0));
}

#[cfg(any())]
fn a_foreign_plaza_pays_its_named_bonus_but_not_the_generic_pair() {
    let (mut g, site, home, other) = border();
    let ring = g.nbrs(site);
    let plaza = g.map.tiles.get_mut(&ring[0]).unwrap();
    plaza.district = Some(crate::name!("government_plaza"));
    plaza.owner_city = Some(other);
    let campus = crate::name!("campus");
    assert_eq!(g.surroundings(0, site).count(Kinds::DISTRICT), 0);
    assert_eq!(g.district_adjacency(campus, site, None).science, 1.0);
    let local = g.map.tiles.get_mut(&ring[1]).unwrap();
    local.district = Some(crate::name!("industrial_zone"));
    local.owner_city = Some(home);
    assert_eq!(g.district_adjacency(campus, site, None).science, 1.0);
    g.map.tiles.get_mut(&ring[0]).unwrap().owner_city = Some(home);
    assert_eq!(g.district_adjacency(campus, site, None).science, 2.0);
}

#[cfg(any())]
fn both_settlement_forecasts_use_the_founding_player_on_unclaimed_ground() {
    let (mut g, site, home, other) = border();
    g.map.tiles.get_mut(&site).unwrap().owner_city = None;
    let ring = g.nbrs(site);
    let center = ring[1];
    let forecast = |g: &Game| {
        let campus = g
            .settlement_adjacency_potential(0, center, 1)
            .into_iter()
            .find(|f| f.family == "campus")
            .unwrap();
        let site_yield = campus.sites.iter().find(|s| s.pos == site).unwrap().yields;
        let quick = g.settlement_adjacency_summary_from_positions(
            0,
            center,
            &[site],
            &mut Default::default(),
        );
        (site_yield.science, quick.science)
    };
    let t = g.map.tiles.get_mut(&ring[0]).unwrap();
    t.district_foundation = Some(crate::world::DistrictFoundation {
        district: crate::name!("commercial_hub"),
        cost: 20.0,
    });
    t.owner_city = Some(other);
    assert_eq!(forecast(&g), (0.0, 0.0));
    g.map.tiles.get_mut(&ring[0]).unwrap().owner_city = Some(home);
    assert_eq!(forecast(&g), (1.0, 1.0));
    let live = g.district_adjacency_assuming(
        crate::name!("campus"),
        site,
        Some(&PlanAssumption {
            city_center: Some(center),
            foundations: false,
        }),
        None,
    );
    assert_eq!(live.science, 0.0);
}
