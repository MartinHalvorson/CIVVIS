use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn board() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(1, 24, 16, 91_989, 250, 0, false);
    let uid = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let home = g.units[&uid].pos;
    let first = g.found_city_for(0, home, None);
    g.remove_unit(uid);
    let pos = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            g.wdist(home, **pos) == 4
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && tile.owner_city.is_none()
        })
        .map(|(p, _)| *p)
        .unwrap();
    let second = g.found_city_for(0, pos, None);
    let site = g.cities[&first]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != home)
        .unwrap();
    g.cities
        .get_mut(&first)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), site);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities.get_mut(&first).unwrap().buildings.extend([
        crate::name!("workshop"),
        crate::name!("factory"),
        crate::name!("research_lab"),
    ]);
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    for cid in [first, second] {
        let site = g.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|pos| {
                g.map.tiles[pos].district.is_none()
                    && !g.rules.is_water(&g.map.tiles[pos])
                    && g.rules.is_passable(&g.map.tiles[pos])
            })
            .unwrap();
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 7;
        city.districts.insert(crate::name!("campus"), site);
        city.buildings
            .extend([crate::name!("library"), crate::name!("university")]);
        g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    }
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].gold = 300.0;
    g.players[0].gold_per_turn = 50.0;
    g.turn = 150;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_power_buys_fuel();
    (g, ai)
}

#[test]
fn science_power_fuel_is_an_opt_in() {
    opt_in_off_in_both_controllers("science-power-buys-fuel", |ai| ai.science_power_buys_fuel);
}

#[test]
fn ready_research_power_names_a_bounded_coal_block() {
    let (mut g, ai) = board();
    // Before Refining, only Coal is requested.
    g.players[0].techs.remove(&crate::name!("refining"));
    assert!(g
        .player_city_ids(0)
        .iter()
        .all(|cid| g.city_power_demand(&g.cities[cid]) > 0.0));
    let wants = ai.science_power_fuel_wants(&g, 0);
    assert_eq!(wants.len(), 1);
    assert_eq!(wants[0].resource, "RESOURCE_COAL");
    assert_eq!((wants[0].amount, wants[0].minimum), (20, 10));
}

#[test]
fn post_refining_buys_oil_when_coal_is_absent_or_oil_plant_is_dark() {
    let (mut g, ai) = board();
    // Post-Refining with Coal and Oil both absent and a Factory ready to build
    // either plant: Coal is requested first and Oil second as fallback when
    // Coal is unavailable on the market.
    let wants = ai.science_power_fuel_wants(&g, 0);
    assert_eq!(wants.len(), 2);
    assert_eq!(wants[0].resource, "RESOURCE_COAL");
    assert_eq!(wants[1].resource, "RESOURCE_OIL");
    assert_eq!(wants[1].resource_id, "oil");
    assert_eq!(wants[1].unit, "oil_power_plant");
    assert_eq!((wants[1].amount, wants[1].minimum), (20, 10));

    // When Coal is stocked, do not buy Oil for a buildable plant.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());

    // Even when Coal is stocked, an existing dark Oil Power Plant cannot burn
    // Coal and must request Oil post-Refining.
    let first = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("oil_power_plant"));
    let wants = ai.science_power_fuel_wants(&g, 0);
    assert_eq!(wants.len(), 1);
    assert_eq!(wants[0].resource, "RESOURCE_OIL");

    // Once Oil is stocked or connected, the Oil want releases.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 10.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());

    // Without an existing Oil Power Plant, a fueled Nuclear alternative
    // suppresses Oil buying even when Coal is absent.
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .retain(|b| *b != "oil_power_plant");
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 0.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 0.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 10.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn another_lane_or_a_late_deadline_keeps_the_market_closed() {
    let (mut g, mut ai) = board();
    ai.retarget(VictoryTarget::Culture);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
    ai.retarget(VictoryTarget::Science);
    g.turn = 249;
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn treasury_and_income_protect_the_reserve() {
    let (mut g, ai) = board();
    g.players[0].gold = 99.0;
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
    g.players[0].gold = 300.0;
    g.players[0].gold_per_turn = -1.0;
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn a_fuelled_buildable_alternative_does_not_buy_coal() {
    let (mut g, ai) = board();
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 10.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn a_pillaged_lab_is_not_power_demand_to_buy_for() {
    let (mut g, ai) = board();
    let first = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&first)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("research_lab"));
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn an_inactive_existing_plant_does_not_buy_fuel() {
    let (mut g, ai) = board();
    let first = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    let site = *g.cities[&first]
        .districts
        .get(crate::name!("industrial_zone"))
        .unwrap();
    g.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn no_ready_plant_or_only_one_lab_does_not_buy() {
    let (mut g, ai) = board();
    let first = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .retain(|b| *b != "factory");
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    let second = g.player_city_ids(0)[1];
    g.cities.get_mut(&second).unwrap().buildings.clear();
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn a_stocked_or_connected_coal_source_releases_the_want() {
    let (mut g, ai) = board();
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 0.0);
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&cid].pos && g.map.tiles[pos].district.is_none())
        .unwrap();
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.resource = Some(crate::name!("coal"));
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = false;
    assert!(g.strategic_resource_rate(0, "coal") > 0.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn an_income_the_plant_outburns_still_buys_coal() {
    let (mut g, ai) = board();
    g.players[0].techs.remove(&crate::name!("refining"));
    let ids = g.player_city_ids(0);
    let mine = g.cities[&ids[0]]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| g.map.tiles[pos].district.is_none() && *pos != g.cities[&ids[0]].pos)
        .unwrap();
    let tile = g.map.tiles.get_mut(&mine).unwrap();
    tile.resource = Some(crate::name!("coal"));
    tile.improvement = Some(crate::name!("mine"));
    let income = g.strategic_resource_rate(0, "coal");
    assert!(income > 0.0);
    // No plant burns it yet: the income serves the one we could build.
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
    let first = g.cities.get_mut(&ids[0]).unwrap();
    first.buildings.push(crate::name!("coal_power_plant"));
    // A Lab and a Factory take two Coal, the other Lab one.
    assert_eq!(coal_burn(&g, 0), (3.0, 3.0));
    let wants = ai.science_power_fuel_wants(&g, 0);
    assert_eq!(income < 3.0, wants.len() == 1, "income {income}: {wants:?}");
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);
    assert!(ai.science_power_fuel_wants(&g, 0).is_empty());
}

#[test]
fn coal_already_delivered_still_counts_against_the_next_turns_income() {
    let (mut g, ai) = board();
    g.players[0].techs.remove(&crate::name!("refining"));
    let first = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    // One Coal is already going to the Factory and Lab (5 Power).
    // Both Labs are dark. Two Coal arrive each turn and three are needed.
    g.players[0].city_power.insert(first, 4.0);
    let coal = crate::name!("coal");
    let modeled = g.strategic_resource_rate(0, "coal");
    std::sync::Arc::make_mut(&mut g.observed_strategic_income_adjustments)
        .insert(0, [(coal, 2.0 - modeled)].into());
    g.board_written();
    assert_eq!(g.strategic_resource_rate(0, "coal"), 2.0);
    assert_eq!(coal_burn(&g, 0), (2.0, 3.0));
    let (wants, refill) = ai.science_power_fuel_plan(&g, 0);
    assert!(wants.is_empty());
    assert_eq!(refill.unwrap().resource_id, "coal");

    std::sync::Arc::make_mut(&mut g.observed_strategic_income_adjustments)
        .insert(0, [(coal, 3.0 - modeled)].into());
    g.board_written();
    assert_eq!(ai.science_power_fuel_plan(&g, 0), (vec![], None));
}

#[test]
fn another_plant_or_an_active_project_can_supply_power_without_coal() {
    let (mut g, _) = board();
    let ids = g.player_city_ids(0);
    let (first, second) = (ids[0], ids[1]);
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    g.players[0].city_power.insert(first, 5.0);
    g.board_written();
    assert_eq!(coal_burn(&g, 0), (1.0, 3.0));

    let site = g.cities[&second]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != g.cities[&second].pos && g.map.tiles[p].district.is_none())
        .unwrap();
    let zone = crate::name!("industrial_zone");
    g.map.tiles.get_mut(&site).unwrap().district = Some(zone);
    let other = g.cities.get_mut(&second).unwrap();
    other.districts.insert(zone, site);
    other.buildings.push(crate::name!("oil_power_plant"));
    g.board_written();
    assert_eq!(
        coal_burn(&g, 0),
        (1.0, 1.0),
        "mixed grid keeps the shortfall estimate"
    );

    g.map.tiles.get_mut(&site).unwrap().pillaged = true;
    g.board_written();
    assert_eq!(coal_burn(&g, 0), (1.0, 3.0));
    g.cities.get_mut(&first).unwrap().queue = vec![Item::Project {
        project: crate::name!("industrial_zone_logistics"),
    }];
    g.board_written();
    assert_eq!(
        coal_burn(&g, 0),
        (1.0, 1.0),
        "Logistics powers the first city"
    );
}

fn check_plant_repair(plant: Name, resource: &str) {
    let (mut g, ai) = board();
    let first = g.player_city_ids(0)[0];
    let city = g.cities.get_mut(&first).unwrap();
    city.buildings.push(plant);
    city.pillaged_buildings.insert(plant);
    g.board_written();
    assert_eq!(ai.science_power_fuel_plan(&g, 0), (vec![], None));

    g.cities
        .get_mut(&first)
        .unwrap()
        .pillaged_buildings
        .remove(&plant);
    g.board_written();
    let (orders, refill) = ai.science_power_fuel_plan(&g, 0);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].resource_id, resource);
    assert!(refill.is_none());
}

#[test]
fn the_coal_plant_needs_repair_even_when_the_district_is_intact() {
    check_plant_repair(crate::name!("coal_power_plant"), "coal");
}

#[test]
fn the_oil_plant_needs_repair_even_when_the_district_is_intact() {
    check_plant_repair(crate::name!("oil_power_plant"), "oil");
}
