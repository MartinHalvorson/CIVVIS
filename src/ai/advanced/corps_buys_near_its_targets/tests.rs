use super::*;
use crate::ai::advanced::VictoryTarget;
use crate::game::install_test_district;

/// A Religion founder with three cities in a row, each able to sell a
/// Missionary, and one rival city beyond the last of them. Returns our cities
/// in founding order; the first is the farthest from the target.
fn founder_in_a_row() -> (Game, AdvancedAi, Vec<u32>, u32) {
    let mut g = Game::new_full(3, 44, 24, 372_104, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let ours: Vec<u32> = [4, 10, 16]
        .into_iter()
        .map(|x| g.found_city_for(0, (x, 10), None))
        .collect();
    let target = g.found_city_for(1, (22, 10), None);
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].religion = Some("Taoism".into());
    g.players[0].holy_city = Some(ours[0]);
    g.players[0].faith = 400.0;
    for cid in &ours {
        install_test_district(&mut g, *cid, "holy_site");
        let city = g.cities.get_mut(cid).unwrap();
        city.buildings = vec![crate::name!("shrine")];
        city.pressure.clear();
        city.pressure.insert("Taoism".into(), 500.0);
    }
    g.current = 0;
    g.turn = 55;
    for cid in &ours {
        assert!(g
            .unit_purchase_cost(0, *cid, "missionary", "faith")
            .is_some());
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_corps_buys_near_its_targets();
    (g, ai, ours, target)
}

#[test]
fn the_unit_is_bought_in_the_city_nearest_the_target() {
    for gene in [false, true] {
        let (mut g, mut ai, ours, _) = founder_in_a_row();
        if !gene {
            ai.disable_corps_buys_near_its_targets();
        }
        ai.religious_spending_with_reserve(&mut g, 0, true, 80.0);
        // It appears on the Holy Site, beside the city that sold it.
        let bought: Vec<u32> = g
            .units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "missionary")
            .map(|unit| {
                *ours
                    .iter()
                    .min_by_key(|city| g.wdist(unit.pos, g.cities[*city].pos))
                    .unwrap()
            })
            .collect();
        let expected = if gene { ours[2] } else { ours[0] };
        assert_eq!(bought, vec![expected], "gene {gene}");
    }
}

/// A city of ours that lost the faith is where the spreader goes first, so
/// the city beside it sells the unit.
#[test]
fn a_city_of_ours_that_lost_the_faith_is_the_nearer_target() {
    let (mut g, ai, ours, _) = founder_in_a_row();
    let lost = g.cities.get_mut(&ours[0]).unwrap();
    lost.pressure.clear();
    let order = ai.corps_purchase_order(&g, 0, "Taoism", true, ours.clone());
    assert_eq!(order, ours);
}

/// The soldier is another rival's, so the target stays open. Without it the
/// same city comes first.
#[test]
fn a_city_with_a_hostile_soldier_beside_it_comes_last() {
    let (mut g, ai, ours, _) = founder_in_a_row();
    g.at_war.insert((0, 2));
    let order = ai.corps_purchase_order(&g, 0, "Taoism", true, ours.clone());
    assert_eq!(order, vec![ours[2], ours[1], ours[0]]);
    g.spawn_test_unit("warrior", 2, (17, 10));
    let order = ai.corps_purchase_order(&g, 0, "Taoism", true, ours.clone());
    assert_eq!(order, vec![ours[1], ours[0], ours[2]]);
}

#[test]
fn the_order_stands_off_on_defence_and_with_nothing_to_convert() {
    let (mut g, mut ai, ours, target) = founder_in_a_row();
    let order = |g: &Game, ai: &AdvancedAi, offensive| {
        ai.corps_purchase_order(g, 0, "Taoism", offensive, ours.clone())
    };
    assert_eq!(order(&g, &ai, false), ours, "defence");
    assert_eq!(order(&g, &ai, true)[0], ours[2]);

    // While a rival faith holds a city of ours the Holy City comes first.
    let mut held = g.clone();
    held.players[1].religion = Some("Islam".into());
    let city = held.cities.get_mut(&ours[1]).unwrap();
    city.pressure.clear();
    city.pressure.insert("Islam".into(), 500.0);
    ai.enable_founder_defends_its_cities();
    assert!(ai.founder_defence_live(&held, 0));
    assert_eq!(order(&held, &ai, true), ours, "the founder's defence");
    ai.disable_founder_defends_its_cities();

    let city = g.cities.get_mut(&target).unwrap();
    city.pressure.clear();
    city.pressure.insert("Taoism".into(), 5_000.0);
    assert_eq!(order(&g, &ai, true), ours, "nothing left to convert");

    ai.disable_corps_buys_near_its_targets();
    assert_eq!(order(&g, &ai, true), ours, "off");
}
