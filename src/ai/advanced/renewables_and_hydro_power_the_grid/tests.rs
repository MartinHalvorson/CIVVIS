use super::*;

fn power_board(seed: u64) -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 0, false);
    let settlers: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "settler")
        .map(|u| (u.owner, u.pos))
        .collect();
    for (owner, pos) in settlers {
        g.found_city_for(owner, pos, None);
    }
    let cid = g.cities.values().find(|c| c.owner == 0).unwrap().id;
    let center = g.cities[&cid].pos;
    let site = g
        .nbrs(center)
        .into_iter()
        .find(|p| g.map.tiles[p].terrain != "ocean" && g.map.tiles[p].terrain != "coast")
        .unwrap();
    if !g.cities[&cid].owned_tiles.contains(&site) {
        g.cities.get_mut(&cid).unwrap().owned_tiles.push(site);
    }
    if let Some(tile) = g.map.tiles.get_mut(&site) {
        tile.owner_city = Some(cid);
        tile.improvement = None;
        tile.resource = None;
    }
    // Place a Campus + unpowered Research Lab (3 Power demand, +5 powered Science).
    crate::game::install_test_district(&mut g, cid, "campus");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    g.board_written();
    (g, cid, site)
}

#[test]
fn renewables_and_hydro_power_the_grid_is_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.renewables_and_hydro_power_the_grid);
    ai.enable_renewables_and_hydro_power_the_grid();
    assert!(ai.renewables_and_hydro_power_the_grid);
    ai.disable_renewables_and_hydro_power_the_grid();
    assert!(!ai.renewables_and_hydro_power_the_grid);
}

#[test]
fn hydroelectric_dam_unlocks_dark_research_lab_credit_only_when_gene_on() {
    let (g, cid, _site) = power_board(91_101);
    let city = &g.cities[&cid];
    let dam_spec = &g.rules.buildings["hydroelectric_dam"];

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        off.renewable_power_building_bonus(&g, 0, city, dam_spec, GrandStrategy::Science),
        0.0
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_renewables_and_hydro_power_the_grid();
    let bonus = on.renewable_power_building_bonus(&g, 0, city, dam_spec, GrandStrategy::Science);
    assert!(
        bonus > 400.0,
        "Hydroelectric Dam powering a dark Research Lab should earn strong credit; got {bonus}"
    );
}

#[test]
fn geothermal_and_solar_farms_score_dark_city_power_and_biosphere_tourism() {
    let (mut g, cid, site) = power_board(91_102);

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let off_geo = off.improvement_value(&g, 0, site, "geothermal_plant", GrandStrategy::Science);
    assert_eq!(
        off.renewable_power_improvement_bonus(
            &g,
            0,
            site,
            "geothermal_plant",
            GrandStrategy::Science
        ),
        0.0
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_renewables_and_hydro_power_the_grid();
    let on_geo = on.improvement_value(&g, 0, site, "geothermal_plant", GrandStrategy::Science);
    let on_solar = on.improvement_value(&g, 0, site, "solar_farm", GrandStrategy::Science);
    assert!(
        on_geo > off_geo + 20.0,
        "Geothermal Plant (+4 Power) flipping a 3-Power dark Research Lab must beat baseline: on={on_geo} off={off_geo}"
    );
    assert!(
        on_geo > on_solar,
        "Geothermal Plant (+4 Power, full flip) should outscore partial Solar Farm (+2 Power): geo={on_geo} solar={on_solar}"
    );

    // Add Biosphere: renewable power triples (+200%) and generates Tourism (+1/Power).
    let wonder_pos = g.cities[&cid].pos;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .wonders
        .insert(crate::name!("biosphere"), wonder_pos);
    g.board_written();

    let culture_solar = on.improvement_value(&g, 0, site, "solar_farm", GrandStrategy::Culture);
    let dam_spec = &g.rules.buildings["hydroelectric_dam"];
    let culture_hydro =
        on.renewable_power_building_bonus(&g, 0, &g.cities[&cid], dam_spec, GrandStrategy::Culture);
    assert!(
        culture_solar > 200.0,
        "Biosphere Culture Solar Farm (+6 Tourism) should score high for builders: got {culture_solar}"
    );
    assert!(
        culture_hydro > 1_200.0,
        "Biosphere Culture Hydroelectric Dam (+18 Tourism) should earn huge Tourism credit: got {culture_hydro}"
    );
}
