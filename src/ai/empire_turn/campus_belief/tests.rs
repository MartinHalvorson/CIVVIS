use super::*;
use crate::game::install_test_district;

fn pending(district: &str, mountains: usize) -> Game {
    let mut g = Game::new_full(4, 44, 26, 80_117, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (10, 10), None);
    g.found_city_for(1, (30, 10), None);
    let city = g.player_city_ids(0)[0];
    let pos = install_test_district(&mut g, city, district);
    let center = g.cities[&city].pos;
    for near in g
        .map
        .neighbors(pos)
        .into_iter()
        .filter(|p| *p != center)
        .take(mountains)
    {
        g.map.tiles.get_mut(&near).unwrap().terrain = crate::name!("mountain");
    }
    assert_eq!(
        g.district_yields(Name::new(district), pos).faith,
        mountains as f64
    );
    g.victory_conditions.religious = false;
    g.players[0].prophet_pending = true;
    g
}

fn chose(mut g: Game, belief: &str) {
    let mut ai = BasicAi::new();
    ai.founder_funds_buildings = true;
    ai.research(&mut g, 0);
    let beliefs = &g.players[0].religion_beliefs;
    assert!(
        beliefs.iter().any(|b| b == belief),
        "{belief} expected in {beliefs:?}"
    );
    assert!(beliefs.iter().any(|b| b == "tithe"));
}

#[test]
fn education_can_fund_an_empire_with_one_weak_site() {
    chose(pending("holy_site", 0), "jesuit_education");
    chose(pending("lavra", 1), "jesuit_education");
}

#[test]
fn stronger_or_multiple_sites_keep_work_ethic() {
    chose(pending("holy_site", 2), "work_ethic");
    let mut g = pending("holy_site", 0);
    g.found_city_for(0, (10, 18), None);
    let second = g.player_city_ids(0)[1];
    install_test_district(&mut g, second, "holy_site");
    chose(g, "work_ethic");
}

#[test]
fn founding_keeps_its_fallbacks_when_education_is_taken() {
    let mut g = pending("holy_site", 1);
    g.players[1].religion = Some("First faith".to_owned());
    g.players[1].religion_beliefs = vec!["jesuit_education".into(), "pilgrimage".into()];
    chose(g, "work_ethic");
}

#[test]
fn ordinary_founding_in_a_conversion_or_conquest_race() {
    let mut g = pending("holy_site", 0);
    g.victory_conditions.religious = true;
    chose(g, "work_ethic");
    let mut g = pending("holy_site", 0);
    g.victory_conditions.science = false;
    g.victory_conditions.culture = false;
    chose(g, "work_ethic");
}

#[test]
fn the_baseline_comparison_is_unchanged() {
    let mut g = pending("holy_site", 0);
    BasicAi::new().research(&mut g, 0);
    assert!(g.players[0]
        .religion_beliefs
        .iter()
        .any(|b| b == "work_ethic"));
}
