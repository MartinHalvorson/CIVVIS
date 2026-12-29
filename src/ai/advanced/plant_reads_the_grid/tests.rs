use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Two science cities four tiles apart: the first holds an Industrial Zone,
/// a Factory and a Research Lab (demand 5, the live shape), the second a Lab.
fn board() -> (Game, AdvancedAi, u32, u32) {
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
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), site);
        g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    }
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.turn = 150;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_plant_reads_the_grid();
    (g, ai, first, second)
}

fn stock(g: &mut Game, fuel: &str, amount: f64) {
    g.players[0]
        .strategic_resources
        .insert(Name::new(fuel), amount);
}

/// What the plant `plant` built in `cid` is credited.
fn credit(ai: &AdvancedAi, g: &Game, cid: u32, plant: &str) -> Yields {
    ai.plant_grid_yields(g, &g.cities[&cid], &g.rules.buildings[plant])
}

#[cfg(any())]
fn plant_reads_the_grid_is_an_opt_in() {
    opt_in_off_in_both_controllers("plant-reads-the-grid", |ai| ai.plant_reads_the_grid);
}

/// The stock credit reads 4 Power against a demand of 5 and pays nothing in
/// exactly the Lab-and-Factory city; the host burns a second unit instead.
#[cfg(any())]
fn a_lab_and_factory_city_is_credited_where_the_stock_read_pays_nothing() {
    let (mut g, ai, first, _) = board();
    assert_eq!(
        g.city_power_demand(&g.cities[&first]),
        5.0,
        "a Factory and a Lab"
    );
    assert_eq!(
        AdvancedAi::power_switched_on(&g, &g.cities[&first], &g.rules.buildings["oil_power_plant"]),
        Yields::default(),
        "the stock read: 4 Power leaves 5 short, so nothing"
    );
    // Forty banked over twenty turns is the two units 5 Power burns.
    stock(&mut g, "oil", 40.0);
    let credited = credit(&ai, &g, first, "oil_power_plant");
    assert_eq!(credited.science, 5.0, "the Lab's powered half");
    assert_eq!(
        credited.production, 6.0,
        "first's Factory radiates +3 powered Production to both cities in range"
    );
}

/// Twenty-five banked is 1.25 a turn: one unit for the Lab alone, never the
/// two the Lab-and-Factory city burns, and part power switches nothing on.
#[cfg(any())]
fn the_fuel_feeds_every_city_in_reach_it_can_afford() {
    let (mut g, ai, first, _) = board();
    stock(&mut g, "oil", 60.0);
    assert_eq!(credit(&ai, &g, first, "oil_power_plant").science, 10.0);
    stock(&mut g, "oil", 40.0);
    assert_eq!(credit(&ai, &g, first, "oil_power_plant").science, 5.0);
    stock(&mut g, "oil", 25.0);
    assert_eq!(credit(&ai, &g, first, "oil_power_plant").science, 5.0);
}

#[cfg(any())]
fn no_fuel_buys_no_plant_and_the_wrong_fuel_counts_for_nothing() {
    let (mut g, ai, first, _) = board();
    assert_eq!(credit(&ai, &g, first, "oil_power_plant"), Yields::default());
    stock(&mut g, "coal", 60.0);
    assert_eq!(
        credit(&ai, &g, first, "oil_power_plant"),
        Yields::default(),
        "Coal cannot run an Oil plant"
    );
}

#[cfg(any())]
fn a_city_a_burning_plant_serves_is_not_paid_twice() {
    let (mut g, ai, first, second) = board();
    stock(&mut g, "oil", 60.0);
    stock(&mut g, "coal", 60.0);
    // A burning Coal plant beside the second city, whose reach covers both.
    let site = g.cities[&second]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            g.map.tiles[pos].district.is_none()
                && !g.rules.is_water(&g.map.tiles[pos])
                && g.rules.is_passable(&g.map.tiles[pos])
        })
        .unwrap();
    g.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), site);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    assert_eq!(credit(&ai, &g, first, "oil_power_plant"), Yields::default());
    // With the Coal gone that plant is dark, and the Oil plant is worth both.
    stock(&mut g, "coal", 0.0);
    assert_eq!(credit(&ai, &g, first, "oil_power_plant").science, 10.0);
}

#[cfg(any())]
fn a_city_beyond_reach_earns_nothing_and_a_building_is_not_a_plant() {
    let (mut g, ai, first, second) = board();
    stock(&mut g, "oil", 60.0);
    let home = g.cities[&first].pos;
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| g.wdist(*pos, home) > 8)
        .expect("a tile beyond reach");
    g.cities.get_mut(&second).unwrap().pos = far;
    assert_eq!(credit(&ai, &g, first, "oil_power_plant").science, 5.0);
    assert_eq!(credit(&ai, &g, first, "research_lab"), Yields::default());
}

/// The one claim that names a plant named Coal alone, so an Oil empire's
/// plant hung on hints that do not land. Under the gene it names the plant
/// the fuel can run; with no fuel, or with the gene off, it names nothing.
#[cfg(any())]
fn the_claim_takes_the_plant_the_fuel_can_run() {
    let (mut g, mut ai, first, _) = board();
    assert!(ai.grid_plant_claim(&g, 0, first).is_none(), "no fuel");
    stock(&mut g, "oil", 40.0);
    let (item, reach) = ai.grid_plant_claim(&g, 0, first).expect("Oil runs a plant");
    assert!(
        item == Item::Building {
            building: crate::name!("oil_power_plant")
        }
    );
    assert_eq!(reach, 1, "two units feed the Lab-and-Factory city alone");
    stock(&mut g, "oil", 60.0);
    assert_eq!(ai.grid_plant_claim(&g, 0, first).unwrap().1, 2);
    ai.disable_plant_reads_the_grid();
    assert!(ai.grid_plant_claim(&g, 0, first).is_none(), "off");
}

/// Replayed 034948Z t160 put the plant ahead of a Spaceport with no progress
/// banked; on a science seat the launch pad keeps its queue.
#[cfg(any())]
fn the_claim_leaves_a_spaceport_at_the_head() {
    let (mut g, ai, first, _) = board();
    stock(&mut g, "oil", 40.0);
    let pos = g.cities[&first].pos;
    g.cities
        .get_mut(&first)
        .unwrap()
        .queue
        .push(Item::District {
            district: crate::name!("spaceport"),
            pos,
        });
    assert!(ai.grid_plant_claim(&g, 0, first).is_none());
}

/// Only a standing plant serves a city, so without this a second city would
/// claim the same grid while the first plant is still being built.
#[cfg(any())]
fn one_plant_is_claimed_at_a_time() {
    let (mut g, ai, first, second) = board();
    stock(&mut g, "oil", 60.0);
    g.cities
        .get_mut(&second)
        .unwrap()
        .queue
        .push(Item::Building {
            building: crate::name!("oil_power_plant"),
        });
    assert!(ai.grid_plant_claim(&g, 0, first).is_none());
}

/// A claimed plant stays at the head: the review and the deterrent leave what
/// `factory_claim_holds` keeps alone. Off, an Oil plant is not held.
#[cfg(any())]
fn the_claimed_oil_plant_keeps_the_queue() {
    let (g, mut ai, first, _) = board();
    ai.enable_industrial_zone_claims_the_factory();
    let plan = ai.assess(&g, 0);
    let oil = Item::Building {
        building: crate::name!("oil_power_plant"),
    };
    assert!(ai.factory_claim_holds(&g, 0, first, &plan, &oil));
    ai.disable_plant_reads_the_grid();
    assert!(!ai.factory_claim_holds(&g, 0, first, &plan, &oil));
}

#[cfg(any())]
fn a_diplomacy_seat_keeps_its_refusal_of_fossil_power() {
    let (mut g, mut ai, first, _) = board();
    stock(&mut g, "oil", 60.0);
    ai.retarget(VictoryTarget::Diplomacy);
    assert_eq!(credit(&ai, &g, first, "oil_power_plant"), Yields::default());
}

#[cfg(any())]
fn coal_power_plant_prices_industrial_zone_adjacency_production() {
    let (mut g, _, first, _) = board();
    let iz_pos = g
        .city_district_family_position(&g.cities[&first], crate::name!("industrial_zone"))
        .expect("fixture IZ");
    let adj_neighbors = g.map.neighbors(iz_pos);
    // Place mines/aqueduct/dam-like improvements around the IZ to guarantee positive adjacency.
    for pos in adj_neighbors.iter().take(2) {
        if g.city_at(*pos).is_none() {
            if let Some(tile) = g.map.tiles.get_mut(pos) {
                if tile.district.is_none() {
                    tile.terrain = crate::name!("plains");
                    tile.hills = true;
                    tile.feature = None;
                    tile.improvement = Some(crate::name!("mine"));
                }
            }
        }
    }
    let placed = g.map.tiles[&iz_pos]
        .district
        .unwrap_or(crate::name!("industrial_zone"));
    let expected_adj = (g.district_yields(placed, iz_pos).production
        - g.rules.districts[placed].yields.production)
        .max(0.0);
    assert!(
        expected_adj > 0.0,
        "fixture IZ should have positive adjacency"
    );
    let priced = AdvancedAi::building_adjacency_yields(
        &g,
        &g.cities[&first],
        &g.rules.buildings["coal_power_plant"],
    );
    assert_eq!(priced.production, expected_adj);
}

#[cfg(any())]
fn oversubscribed_coal_plant_still_credits_oil_and_nuclear_for_dark_cities_with_frozen_parity() {
    let (mut g, mut ai, first, second) = board();
    ai.enable_industrial_zone_claims_the_factory();
    // Place a standing Coal Power Plant in `second` covering both `first`
    // (demand 5 -> 2 Coal) and `second` (demand 3 -> 1 Coal), with only 40
    // Coal banked (2.0/turn): `first` takes all 2 Coal, leaving `second` dark.
    let site = g.cities[&second]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            g.map.tiles[pos].district.is_none()
                && !g.rules.is_water(&g.map.tiles[pos])
                && g.rules.is_passable(&g.map.tiles[pos])
        })
        .unwrap();
    g.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), site);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    stock(&mut g, "coal", 40.0);
    stock(&mut g, "oil", 40.0);

    // Planning seat sees `second` is still dark: Oil and Nuclear plants earn
    // credit for lighting it, while a redundant Coal plant earns nothing.
    assert_eq!(
        credit(&ai, &g, first, "coal_power_plant"),
        Yields::default(),
        "oversubscribed Coal cannot fuel a second Coal plant"
    );
    assert_eq!(
        credit(&ai, &g, first, "oil_power_plant").science,
        5.0,
        "Oil plant credits the dark Lab left unpowered by scarce Coal"
    );
    let (claimed, reach) = ai
        .grid_plant_claim(&g, 0, first)
        .expect("grid claim picks Oil plant for dark city");
    assert_eq!(
        claimed,
        Item::Building {
            building: crate::name!("oil_power_plant"),
        }
    );
    assert_eq!(reach, 1);

    // With Uranium stocked instead of Oil, Nuclear Power Plant lights it.
    stock(&mut g, "oil", 0.0);
    stock(&mut g, "uranium", 20.0);
    assert_eq!(
        credit(&ai, &g, first, "nuclear_power_plant").science,
        5.0,
        "Nuclear plant credits the dark Lab left unpowered by scarce Coal"
    );
    let (claimed, _) = ai
        .grid_plant_claim(&g, 0, first)
        .expect("grid claim picks Nuclear plant when Uranium is stocked");
    assert_eq!(
        claimed,
        Item::Building {
            building: crate::name!("nuclear_power_plant"),
        }
    );

    // With neither Oil nor Uranium available and Coal already oversubscribed,
    // `factory_claim_item` must not fall back to claiming another Coal plant.
    stock(&mut g, "uranium", 0.0);
    let third_pos = g
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            g.wdist(g.cities[&first].pos, **pos) > 7
                && g.wdist(g.cities[&second].pos, **pos) > 7
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
                && tile.owner_city.is_none()
        })
        .map(|(p, _)| *p)
        .unwrap();
    g.found_city_for(0, third_pos, None);
    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(
        first,
        std::collections::BTreeMap::from([(
            Game::production_block_key(&Item::Building {
                building: crate::name!("coal_power_plant"),
            }),
            crate::game::HostMenuEntry {
                cost: Some(150.0),
                turns: Some(5.0),
            },
        )]),
    );
    let plan = ai.assess(&g, 0);
    assert!(
        ai.factory_claim_item(&g, 0, first, &plan).is_none(),
        "planning seat does not fall back to claiming an oversubscribed Coal plant"
    );

    // Frozen rival chair preserves the pre-fix read.
    stock(&mut g, "oil", 40.0);
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        credit(&frozen, &g, first, "oil_power_plant"),
        Yields::default(),
        "frozen rival preserves pre-fix standing-plant exclusion"
    );
}

/// The same two cities and 2 Coal a turn, a turn later: the plant lit `first`,
/// which so lacks nothing, and still burns both units for it. Read as free,
/// that Coal lit `second` on paper, and nothing was built for it.
#[cfg(any())]
fn the_fuel_a_lit_city_burns_is_not_there_for_a_dark_one() {
    let (mut g, ai, first, second) = board();
    let site = g.cities[&second]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            let tile = &g.map.tiles[pos];
            tile.district.is_none() && !g.rules.is_water(tile) && g.rules.is_passable(tile)
        })
        .unwrap();
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("industrial_zone"));
    let plant_city = g.cities.get_mut(&second).unwrap();
    (plant_city.districts).insert(crate::name!("industrial_zone"), site);
    (plant_city.buildings).push(crate::name!("coal_power_plant"));
    stock(&mut g, "coal", 40.0);
    stock(&mut g, "oil", 40.0);
    let demand = g.city_power_demand(&g.cities[&first]);
    g.players[0].city_power.insert(first, demand);
    g.players[0].city_power.insert(second, 0.0);
    g.board_written();
    assert_eq!(power_short(&g, &g.cities[&first]), 0.0, "lit");

    assert_eq!(credit(&ai, &g, first, "oil_power_plant").science, 5.0);
    assert_eq!(
        credit(&ai, &g, first, "coal_power_plant"),
        Yields::default(),
        "no Coal is left for a second plant"
    );
}

#[cfg(any())]
fn large_no_barbarians_board_arms_plant_reads_the_grid_and_powered_lab_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 91_989, 250, 0, false);
    g.barb_pid = None;
    let uid = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let home = g.units[&uid].pos;
    let first = g.found_city_for(0, home, None);
    g.remove_unit(uid);
    let second_pos = g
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
    let second = g.found_city_for(0, second_pos, None);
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
        .push(crate::name!("university"));
    for cid in [first, second] {
        let campus_site = g.cities[&cid]
            .owned_tiles
            .iter()
            .copied()
            .find(|pos| {
                g.map.tiles[pos].district.is_none()
                    && !g.rules.is_water(&g.map.tiles[pos])
                    && g.rules.is_passable(&g.map.tiles[pos])
            })
            .unwrap();
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), campus_site);
        g.map.tiles.get_mut(&campus_site).unwrap().district = Some(crate::name!("campus"));
    }
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.turn = 150;
    stock(&mut g, "oil", 60.0);

    // Adaptive (`victory_target = None`) planning seat with both opt-ins OFF.
    let mut ai = AdvancedAi {
        victory_planning: true,
        ..Default::default()
    };
    ai.enable_industrial_zone_claims_the_factory();
    assert!(!ai.plant_reads_the_grid && !ai.power_the_laboratory_2);

    // 1. Claims and holds Oil Power Plant on large No-Barbarians board.
    let (item, reach) = ai
        .grid_plant_claim(&g, 0, first)
        .expect("large No-Barbarians board auto-arms grid plant claim");
    assert_eq!(
        item,
        Item::Building {
            building: crate::name!("oil_power_plant"),
        }
    );
    assert_eq!(reach, 1);
    let plan = ai.assess(&g, 0);
    assert!(ai.factory_claim_holds(&g, 0, first, &plan, &item));

    // 2. Once `second` is powered by a standing Oil plant in `first`,
    //    building a Research Lab in `second` receives `powered_now` credit.
    let counts = ai.counts(&g, 0);
    let oil_val = ai.production_value(&g, 0, first, &item, &plan, &counts);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let oil_frozen = frozen.production_value(&g, 0, first, &item, &plan, &counts);
    assert!(
        oil_val > oil_frozen + 10.0,
        "large No-Barbarians Oil plant should earn full grid power_unlock (live={oil_val}, frozen={oil_frozen})"
    );
    assert!(
        frozen.grid_plant_claim(&g, 0, first).is_none(),
        "frozen rival keeps plant-reads-the-grid inert"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(5);
    assert!(
        ai.grid_plant_claim(&with_barbs, 0, first).is_none(),
        "barbarian-on board keeps plant-reads-the-grid inert when opt-in is off"
    );

    g.cities
        .get_mut(&first)
        .unwrap()
        .buildings
        .push(crate::name!("oil_power_plant"));
    g.players[0].city_power.insert(second, 5.0);
    g.board_written();
    let lab = Item::Building {
        building: crate::name!("research_lab"),
    };
    let lab_live = ai.production_value(&g, 0, second, &lab, &plan, &counts);
    let lab_frozen = frozen.production_value(&g, 0, second, &lab, &plan, &counts);
    assert!(
        lab_live > lab_frozen + 1.0,
        "large No-Barbarians powered city should value Research Lab powered_now yields (live={lab_live}, frozen={lab_frozen})"
    );
}
