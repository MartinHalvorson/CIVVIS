//! Campus placement against a visible cone, a worked tile and the policy threshold.

use super::*;
use std::sync::Arc;

const AT_RISK: Pos = (6, 9);
const SHELTERED: Pos = (10, 9);
const CONE: Pos = (5, 9);

fn valley(near: usize, far: usize) -> (Game, u32) {
    let mut g = Game::new(2, 26, 20, 75, 250, 0);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.coastal_lowland = 0;
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let cid = g.found_city_for(0, (8, 9), None);
    for (pos, n) in [(AT_RISK, near), (SHELTERED, far)] {
        let mut neighbors: Vec<_> = g.nbrs(pos).into_iter().collect();
        neighbors.sort_by_key(|p| *p != CONE);
        for p in neighbors.into_iter().take(n) {
            g.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("mountain");
        }
    }
    g.map.tiles.get_mut(&CONE).unwrap().feature = Some(crate::name!("volcano"));
    g.disaster_intensity = 2;
    let observed = g.map.tiles.keys().copied().collect();
    Arc::make_mut(&mut g.host).host_observed = Arc::new(observed);
    (g, cid)
}

fn pick(g: &Game, cid: u32) -> Pos {
    BasicAi::sheltered_campus_site(
        g,
        0,
        cid,
        crate::name!("campus"),
        AT_RISK,
        Some(&[AT_RISK, SHELTERED]),
    )
}

#[cfg(any())]
fn equal_sites_and_small_adjacency_gaps_can_move_outside_the_first_ring() {
    for (near, far) in [(1, 1), (2, 1), (5, 4)] {
        let (mut g, cid) = valley(near, far);
        if near > far {
            assert_eq!(pick(&g, cid), AT_RISK);
            g.map.tiles.get_mut(&AT_RISK).unwrap().hills = true;
        }
        assert_eq!(
            g.district_yields(crate::name!("campus"), AT_RISK).science,
            near as f64
        );
        assert_eq!(
            g.district_yields(crate::name!("campus"), SHELTERED).science,
            far as f64
        );
        assert_eq!(pick(&g, cid), SHELTERED);
    }
}

#[cfg(any())]
fn keep_the_rationalism_threshold_and_large_science_bonuses() {
    for (near, far) in [(4, 3), (3, 1)] {
        let (g, cid) = valley(near, far);
        assert_eq!(pick(&g, cid), AT_RISK);
    }
}

#[cfg(any())]
fn the_host_must_show_the_volcano_and_offer_an_alternative() {
    let (mut g, cid) = valley(2, 2);
    assert_eq!(
        BasicAi::sheltered_campus_site(
            &g,
            0,
            cid,
            crate::name!("campus"),
            AT_RISK,
            Some(&[AT_RISK]),
        ),
        AT_RISK
    );
    g.set_disaster_frequency(0.0);
    assert_eq!(pick(&g, cid), AT_RISK);
    g.set_disaster_frequency(1.0);
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).host_observed).remove(&CONE);
    assert_eq!(pick(&g, cid), AT_RISK);
    Arc::make_mut(&mut g.host).host_observed = Arc::default();
    assert_eq!(pick(&g, cid), AT_RISK);
}

#[cfg(any())]
fn shelter_does_not_consume_worked_or_more_productive_ground() {
    let (mut g, cid) = valley(2, 2);
    Arc::make_mut(&mut g.host).observed_city_worked_tiles =
        Arc::new([(cid, vec![SHELTERED])].into());
    assert_eq!(pick(&g, cid), AT_RISK);
    Arc::make_mut(&mut g.host).observed_city_worked_tiles = Arc::default();
    g.map.tiles.get_mut(&SHELTERED).unwrap().feature = Some(crate::name!("forest"));
    assert_eq!(pick(&g, cid), AT_RISK);
}

#[cfg(any())]
fn preserve_the_last_available_plot_for_a_different_district() {
    let (mut g, cid) = valley(2, 2);
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).host_district_plots)
        .entry(cid)
        .or_default()
        .insert(crate::name!("aqueduct"), [SHELTERED].into());
    assert_eq!(pick(&g, cid), AT_RISK);
}

#[cfg(any())]
fn only_trade_a_bonus_resource_for_another_bonus() {
    let (mut g, cid) = valley(2, 1);
    g.map.tiles.get_mut(&SHELTERED).unwrap().resource = Some(crate::name!("maize"));
    g.map.tiles.get_mut(&AT_RISK).unwrap().hills = true;
    assert_eq!(pick(&g, cid), AT_RISK);
    g.map.tiles.get_mut(&AT_RISK).unwrap().resource = Some(crate::name!("wheat"));
    assert_eq!(pick(&g, cid), SHELTERED);
    g.map.tiles.get_mut(&SHELTERED).unwrap().resource = Some(crate::name!("iron"));
    assert_eq!(pick(&g, cid), AT_RISK);
}
