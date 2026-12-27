//! Menelik's freshwater hill bonus must not leak to other leaders or dry hills.
use super::*;

#[cfg(any())]
fn only_a_confirmed_native_menelik_gets_the_freshwater_hill_dividend() {
    let mut g = Game::new_full(2, 32, 20, 119_056, 250, 0, false);
    g.players[0].civ = "Ethiopia".to_owned();
    let center = (10, 10);
    let hill = (15, 10);
    let flat = (14, 11);
    g.map.tiles.get_mut(&hill).unwrap().terrain = crate::name!("grassland");
    g.map.tiles.get_mut(&hill).unwrap().hills = true;
    g.map.tiles.get_mut(&flat).unwrap().hills = false;
    Arc::make_mut(&mut g.observed_fresh_water).extend([(hill, true), (flat, true)]);
    Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_MENELIK".into());
    let credit = AdvancedAi::menelik_hill_site_credit;
    assert_eq!(
        credit(&g, 0, hill),
        0.0,
        "no incentive to delay the capital"
    );
    g.found_city_for(0, center, None);
    assert_eq!(credit(&g, 0, flat), 0.0);
    let ai = AdvancedAi::new();
    let rooted = ai.settle_value(&g, 0, hill);
    assert_eq!(credit(&g, 0, hill), 12.0);
    Arc::make_mut(&mut g.observed_fresh_water).insert(hill, false);
    assert_eq!(credit(&g, 0, hill), 0.0);
    Arc::make_mut(&mut g.observed_fresh_water).insert(hill, true);
    Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_PETER_GREAT".into());
    assert_eq!(credit(&g, 0, hill), 0.0);
    assert!((rooted - ai.settle_value(&g, 0, hill) - 12.0).abs() < 1.0e-9);
    Arc::make_mut(&mut g.observed_leader_types).clear();
    assert_eq!(credit(&g, 0, hill), 0.0);
}
