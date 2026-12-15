//! Compare the Plaza's site choice with the adjoining district's actual pay.

use super::*;
use std::sync::Arc;

const WEST: Pos = (7, 8);
const EAST: Pos = (9, 8);
const NEIGHBOR: Pos = (8, 9);

fn plaza() -> Name {
    crate::name!("government_plaza")
}

fn choices() -> (Game, u32) {
    let mut g = Game::new_full(2, 28, 18, 91779, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
        tile.pillaged = false;
    }
    g.players[0].civ = "Rome".into();
    g.players[0].civics.insert(crate::name!("state_workforce"));
    let cid = g.found_city_for(0, (8, 8), None);
    g.cities.get_mut(&cid).unwrap().pop = 7;
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, Vec::new());
    Arc::make_mut(&mut g.host_district_plots)
        .entry(cid)
        .or_default()
        .insert(plaza(), [WEST, EAST].into_iter().collect());
    assert_eq!(g.district_sites(cid, plaza()).len(), 2);
    (g, cid)
}

fn beside(g: &mut Game, cid: u32, district: &str) {
    g.map.tiles.get_mut(&NEIGHBOR).unwrap().district = Some(Name::new(district));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(Name::new(district), NEIGHBOR);
}

fn pick(g: &Game, cid: u32) -> Pos {
    let Some(Item::District { district, pos }) = BasicAi::plaza_site_item(g, 0, cid) else {
        panic!("expected a legal Government Plaza");
    };
    assert_eq!(district, plaza());
    pos
}

#[cfg(any())]
fn the_campus_gains_a_pair_and_the_plaza_even_when_the_plaza_yields_nothing() {
    let (mut g, cid) = choices();
    assert_eq!(pick(&g, cid), WEST);
    beside(&mut g, cid, "campus");
    for (card, expected) in [(false, 2.0), (true, 4.0)] {
        if card {
            g.players[0]
                .policies
                .insert(crate::name!("natural_philosophy"));
        }
        assert_eq!(pick(&g, cid), EAST);
        let gain = gains(&g, 0, plaza(), EAST);
        let campus = crate::name!("campus");
        let before = g.district_yields(campus, NEIGHBOR).science;
        assert_eq!(gain.science, expected);
        let mut built = g.clone();
        built.map.tiles.get_mut(&EAST).unwrap().district = Some(plaza());
        assert_eq!(
            built.district_yields(campus, NEIGHBOR).science - before,
            gain.science
        );
        assert!(g.map.tiles[&EAST].district.is_none());
    }
}

#[cfg(any())]
fn a_committed_neighbor_counts_but_a_foreign_or_pillaged_one_does_not() {
    let (mut g, cid) = choices();
    g.map.tiles.get_mut(&NEIGHBOR).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district: crate::name!("campus"),
            cost: 75.0,
        });
    assert_eq!(pick(&g, cid), EAST);
    g.map.tiles.get_mut(&NEIGHBOR).unwrap().district_foundation = None;
    beside(&mut g, cid, "campus");
    g.map.tiles.get_mut(&NEIGHBOR).unwrap().pillaged = true;
    assert_eq!(pick(&g, cid), WEST);
    g.map.tiles.get_mut(&NEIGHBOR).unwrap().pillaged = false;
    let other = g.found_city_for(1, (15, 8), None);
    g.map.tiles.get_mut(&NEIGHBOR).unwrap().owner_city = Some(other);
    assert_eq!(pick(&g, cid), WEST);
}

#[cfg(any())]
fn the_plaza_cancels_the_seowon_penalty_without_creating_science() {
    let (mut g, cid) = choices();
    g.players[0].civ = "Korea".into();
    beside(&mut g, cid, "seowon");
    assert_eq!(gains(&g, 0, plaza(), EAST).science, 0.0);
    assert_eq!(pick(&g, cid), WEST);
}

#[cfg(any())]
fn spare_worked_ground_only_on_idle_safe_ground_the_host_offers() {
    let (mut g, cid) = choices();
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, vec![WEST]);
    assert_eq!(pick(&g, cid), EAST);
    beside(&mut g, cid, "campus");
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, vec![EAST]);
    assert_eq!(pick(&g, cid), WEST);
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, vec![WEST]);
    g.map.tiles.get_mut(&EAST).unwrap().improvement = Some(crate::name!("farm"));
    assert_eq!(pick(&g, cid), WEST);
    g.map.tiles.get_mut(&EAST).unwrap().improvement = None;
    g.map.tiles.get_mut(&EAST).unwrap().coastal_lowland = 2;
    assert_eq!(pick(&g, cid), WEST);
    g.map.tiles.get_mut(&EAST).unwrap().coastal_lowland = 0;
    Arc::make_mut(&mut g.host_district_plots)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&plaza())
        .unwrap()
        .remove(&EAST);
    assert_eq!(pick(&g, cid), WEST);
}

#[cfg(any())]
fn the_farm_fallback_already_spares_a_richer_hill() {
    let (mut g, cid) = choices();
    beside(&mut g, cid, "campus");
    let fallback = (8, 7);
    Arc::make_mut(&mut g.host_district_plots)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&plaza())
        .unwrap()
        .insert(fallback);
    g.map.tiles.get_mut(&WEST).unwrap().improvement = Some(crate::name!("farm"));
    g.map.tiles.get_mut(&EAST).unwrap().hills = true;
    let ground = |pos| g.workable_tile_yields(pos).total();
    assert!(ground(fallback) < ground(EAST) && ground(EAST) <= ground(WEST));
    assert!(gains(&g, 0, plaza(), EAST).science > gains(&g, 0, plaza(), fallback).science);
    assert_eq!(pick(&g, cid), fallback);
}

#[cfg(any())]
fn a_paid_or_placed_plaza_does_not_move() {
    let (mut g, cid) = choices();
    beside(&mut g, cid, "campus");
    assert_eq!(pick(&g, cid), EAST);
    let item = Item::District {
        district: plaza(),
        pos: WEST,
    };
    g.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&item), 6.0);
    assert_eq!(pick(&g, cid), WEST);
    g.cities.get_mut(&cid).unwrap().production_progress.clear();
    g.apply(0, &Action::Produce { city: cid, item }).unwrap();
    assert_eq!(pick(&g, cid), WEST);
}
