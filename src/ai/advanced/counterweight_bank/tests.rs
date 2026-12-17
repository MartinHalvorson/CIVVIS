use super::*;
use crate::game::install_test_district;
use std::sync::Arc;

/// Live Emperor G200 (civvis-20261006T061051Z) from turn 103, scaled to five
/// cities: Mongolia's Buddhism holds Mongolia, the Mapuche and four of our
/// five cities; Quito follows the Mapuche's Confucianism and has the Holy
/// Site and Shrine that sell its Missionaries; we have no religion and a
/// full Faith bank.
fn g200_turn_103() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(4, 40, 24, 372_102, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    for x in [2, 8, 14, 20, 26] {
        g.found_city_for(0, (x, 8), None);
    }
    let cities = g.player_city_ids(0);
    let quito = cities[4];
    for cid in &cities[..4] {
        g.cities
            .get_mut(cid)
            .unwrap()
            .pressure
            .insert("Buddhism".into(), 100.0);
    }
    g.cities
        .get_mut(&quito)
        .unwrap()
        .pressure
        .insert("Confucianism".into(), 100.0);
    install_test_district(&mut g, quito, "holy_site");
    g.cities.get_mut(&quito).unwrap().buildings = vec![crate::name!("shrine")];
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[1].religion = Some("Buddhism".into());
    g.players[2].religion = Some("Confucianism".into());
    for pid in [1, 2] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(pid, "Buddhism".into());
    }
    g.players[0].faith = 565.0;
    g.current = 0;
    g.turn = 103;
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(g.civ_follows_religion(0, "Buddhism"));
    assert_eq!(g.city_religion(&g.cities[&quito]), Some("Confucianism"));
    assert!(ai.counterfaith_is_safe(&g, 0, "Confucianism"));
    assert!(g
        .unit_purchase_cost(0, quito, "missionary", "faith")
        .is_some());
    (g, ai, quito)
}

fn counterweight_missionaries(g: &Game) -> usize {
    g.units
        .values()
        .filter(|unit| {
            unit.owner == 0
                && unit.kind == "missionary"
                && unit.religion.as_deref() == Some("Confucianism")
        })
        .count()
}

/// Two charged Confucian Missionaries in the field: the shipped cap.
fn two_in_the_field(g: &mut Game, _quito: u32) {
    // Away from Quito's tile, which a purchase must find free.
    let pos = (5, 10);
    for _ in 0..2 {
        let uid = g.spawn_test_unit("missionary", 0, pos);
        g.units.get_mut(&uid).unwrap().religion = Some("Confucianism".into());
        assert!(g.units[&uid].charges > 0);
    }
}
