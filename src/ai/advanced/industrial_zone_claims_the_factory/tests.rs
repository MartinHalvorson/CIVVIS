use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::install_test_district;

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_industrial_zone_claims_the_factory();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

/// Every city's queue set to `item`.
fn all_queue(game: &mut Game, cities: &[u32], item: &Item) {
    for cid in cities {
        game.cities.get_mut(cid).unwrap().queue = vec![item.clone()];
    }
}

/// The six-city producer empire (production 40 down to 10) with
/// Industrialization and an Industrial Zone and Workshop in its three most
/// productive cities: every one of them can build a Factory.
fn industrial_empire(seed: u64) -> (Game, Vec<u32>) {
    let (mut game, ranked) = producer_empire("FACTORYCLAIM", seed, 1);
    game.players[0]
        .techs
        .insert(crate::name!("industrialization"));
    for cid in ranked.iter().take(3) {
        install_test_district(&mut game, *cid, "industrial_zone");
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
    }
    for cid in ranked.iter().take(3) {
        assert!(
            game.can_produce(0, *cid, &building("factory")),
            "fixture: a Factory is legal in a zone city"
        );
    }
    (game, ranked)
}

/// Each city whose head is a Factory.
fn factory_heads(game: &Game, cities: &[u32]) -> Vec<u32> {
    cities
        .iter()
        .copied()
        .filter(|cid| head(game, *cid) == Some(building("factory")))
        .collect()
}

/// Every city training a routine Knight: the zone city whose Factory reaches
/// the most of our cities puts it first, one claim a turn, and the claim holds
/// against the rescoring; off, nothing moves and nothing holds.
#[test]
fn the_factory_that_reaches_the_most_cities_claims_over_a_routine_unit() {
    let (game, ranked) = industrial_empire(94_101);
    let mut busy = game.clone();
    all_queue(&mut busy, &ranked, &unit("knight"));

    let stock = AdvancedAi::new();
    let mut off = busy.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_factory(&mut off, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&off, *cid) == Some(unit("knight"))),
        "off: no claim"
    );

    let ai = armed();
    let mut on = busy.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_factory(&mut on, 0, &plan);
    let claimed = factory_heads(&on, &ranked);
    assert_eq!(claimed.len(), 1, "one claim a turn");
    let reach = |cid: u32| AdvancedAi::factory_new_reach(&busy, 0, cid);
    let best = ranked.iter().take(3).map(|cid| reach(*cid)).max().unwrap();
    assert!(
        best >= 1,
        "fixture: a Factory reaches its own city at least"
    );
    assert_eq!(
        reach(claimed[0]),
        best,
        "the claim goes to the Factory that reaches the most cities"
    );
    let factory = head(&on, claimed[0]).unwrap();
    assert!(
        ai.factory_claim_holds(&on, 0, claimed[0], &plan, &factory),
        "the claimed Factory holds"
    );
    assert!(
        !stock.factory_claim_holds(&on, 0, claimed[0], &plan, &factory),
        "off: no hold"
    );
}

/// A city a standing Factory already reaches gains nothing from a second one:
/// it no longer counts toward a candidate's reach.
#[test]
fn a_standing_factory_takes_its_cities_out_of_the_reach() {
    let (mut game, ranked) = industrial_empire(94_102);
    let before = AdvancedAi::factory_new_reach(&game, 0, ranked[1]);
    game.cities
        .get_mut(&ranked[0])
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    let after = AdvancedAi::factory_new_reach(&game, 0, ranked[1]);
    assert!(after <= before, "a standing Factory never adds reach");
    let range = game.rules.buildings["factory"].regional_range;
    let zone = |cid: u32| {
        game.city_district_family_position(&game.cities[&cid], crate::name!("industrial_zone"))
            .unwrap()
    };
    if game.wdist(zone(ranked[0]), game.cities[&ranked[1]].pos) <= range {
        assert!(
            after < before,
            "the second zone city is already reached, so its own centre drops out"
        );
    }
}

/// With every zone city's Factory standing, the plant waits for Coal; with a
/// stockpile that runs it, the Factory city whose plant powers the most
/// Factories puts it first.
#[test]
fn the_plant_waits_for_coal_and_then_powers_the_factories() {
    let (mut game, ranked) = industrial_empire(94_105);
    for cid in ranked.iter().take(3) {
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("factory"));
    }
    all_queue(&mut game, &ranked, &unit("knight"));
    let ai = armed();

    let mut dry = game.clone();
    let plan = ai.assess(&dry, 0);
    assert_eq!(
        dry.strategic_resource_rate(0, "coal"),
        0.0,
        "fixture: no Coal income"
    );
    ai.claim_factory(&mut dry, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&dry, *cid) == Some(unit("knight"))),
        "no Coal, no plant"
    );

    let mut fuelled = game.clone();
    fuelled.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);
    let plan = ai.assess(&fuelled, 0);
    ai.claim_factory(&mut fuelled, 0, &plan);
    let claimed: Vec<u32> = ranked
        .iter()
        .copied()
        .filter(|cid| head(&fuelled, *cid) == Some(building("coal_power_plant")))
        .collect();
    assert_eq!(claimed.len(), 1, "one plant claimed");
    let best = ranked
        .iter()
        .take(3)
        .map(|cid| AdvancedAi::plant_new_power(&fuelled, 0, *cid))
        .max()
        .unwrap();
    assert_eq!(
        AdvancedAi::plant_new_power(&fuelled, 0, claimed[0]),
        best,
        "the plant goes where it powers the most Factories"
    );
    let plant = head(&fuelled, claimed[0]).unwrap();
    assert!(
        ai.factory_claim_holds(&fuelled, 0, claimed[0], &plan, &plant),
        "the claimed plant holds"
    );
}

/// `diplomatic_lane_refuses_fossil_power`: a seat assigned the Diplomatic
/// lane claims no Coal Power Plant here, though the Coal is in and the
/// Factories stand; its Factory claims are untouched.
#[test]
fn a_diplomatic_seat_claims_no_coal_plant() {
    let (mut game, ranked) = industrial_empire(94_105);
    for cid in ranked.iter().take(3) {
        game.cities
            .get_mut(cid)
            .unwrap()
            .buildings
            .push(crate::name!("factory"));
    }
    all_queue(&mut game, &ranked, &unit("knight"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);
    let mut diplomatic = AdvancedAi::targeting(crate::ai::advanced::VictoryTarget::Diplomacy);
    diplomatic.enable_industrial_zone_claims_the_factory();
    let plan = diplomatic.assess(&game, 0);
    let mut fuelled = game.clone();
    diplomatic.claim_factory(&mut fuelled, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&fuelled, *cid) != Some(building("coal_power_plant"))),
        "the diplomatic seat claims no plant"
    );
    for cid in ranked.iter().take(3) {
        assert!(diplomatic
            .factory_claim_item(&fuelled, 0, *cid, &plan)
            .is_none());
    }
    // A seat on another lane still claims it (the test above).
    let mut culture = AdvancedAi::targeting(crate::ai::advanced::VictoryTarget::Culture);
    culture.enable_industrial_zone_claims_the_factory();
    let plan = culture.assess(&game, 0);
    let mut claimed = game.clone();
    culture.claim_factory(&mut claimed, 0, &plan);
    assert!(
        ranked
            .iter()
            .any(|cid| head(&claimed, *cid) == Some(building("coal_power_plant"))),
        "another lane still claims the plant"
    );
}

/// The Industrial Zone claim's never-displace rules: a Settler, a reserved
/// wall breaker and the science lane's University keep their queues.
#[test]
fn a_settler_a_wall_breaker_and_a_university_keep_their_queue() {
    for keeper in [unit("settler"), unit("trebuchet"), building("university")] {
        let (mut game, ranked) = industrial_empire(94_104);
        all_queue(&mut game, &ranked, &keeper);
        let ai = armed();
        let plan = ai.assess(&game, 0);
        ai.claim_factory(&mut game, 0, &plan);
        assert!(
            ranked
                .iter()
                .all(|cid| head(&game, *cid) == Some(keeper.clone())),
            "{keeper:?} keeps its queue"
        );
    }
}

/// Without Industrialization no Factory is legal, so nothing moves.
#[test]
fn no_claim_before_industrialization() {
    let (mut game, ranked) = industrial_empire(94_105);
    game.players[0]
        .techs
        .remove(&crate::name!("industrialization"));
    all_queue(&mut game, &ranked, &unit("knight"));
    let ai = armed();
    let plan = ai.assess(&game, 0);
    ai.claim_factory(&mut game, 0, &plan);
    assert!(
        ranked
            .iter()
            .all(|cid| head(&game, *cid) == Some(unit("knight"))),
        "no Factory before the technology"
    );
}

#[test]
fn industrial_zone_claims_the_factory_is_off_by_default_and_reversible() {
    assert!(!AdvancedAi::new().industrial_zone_claims_the_factory);
    assert!(!AdvancedAi::legacy().industrial_zone_claims_the_factory);
    let (game, ranked) = industrial_empire(94_106);
    let mut ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    assert!(ai.factory_claim_item(&game, 0, ranked[0], &plan).is_none());
    ai.enable_industrial_zone_claims_the_factory();
    assert!(ai.factory_claim_item(&game, 0, ranked[0], &plan).is_some());
    ai.disable_industrial_zone_claims_the_factory();
    assert!(ai.factory_claim_item(&game, 0, ranked[0], &plan).is_none());
}

#[test]
fn plant_new_power_counts_dark_research_labs_and_claims_oil_plant_without_coal() {
    let (mut game, ranked) = industrial_empire(94_108);
    let host = ranked[0];
    let lab_city = ranked[1];
    game.cities
        .get_mut(&host)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    // Put a dark Research Lab within 6 tiles of the host IZ.
    let origin = game.cities[&host].pos;
    game.cities.get_mut(&lab_city).unwrap().pos = (origin.0 + 3, origin.1);
    crate::game::install_test_district(&mut game, lab_city, "campus");
    game.cities.get_mut(&lab_city).unwrap().buildings.extend([
        crate::name!("library"),
        crate::name!("university"),
        crate::name!("research_lab"),
    ]);
    // Ensure host itself is powered so only lab_city is dark.
    game.players[0].city_power.insert(host, 10.0);
    assert_eq!(
        AdvancedAi::plant_new_power(&game, 0, host),
        1,
        "dark Research Lab within regional range counts toward plant power demand"
    );

    game.players[0].techs.insert(crate::name!("electricity"));
    game.players[0].techs.insert(crate::name!("refining"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 10.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_industrial_zone_claims_the_factory();
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&game, 0);
    let plan = ai.assess(&game, 0);
    let (item, reach, _) = ai.factory_claim_item(&game, 0, host, &plan).expect(
        "Oil Power Plant claimed on driving Science seat when Coal is absent and Oil is stocked",
    );
    assert_eq!(item, building("oil_power_plant"));
    assert_eq!(reach, 1);
    assert!(ai.factory_claim_holds(&game, 0, host, &plan, &item));
    // Non-driving seats without plant-reads-the-grid still leave Oil plants alone.
    let plain = armed();
    assert!(!plain.factory_claim_holds(&game, 0, host, &plan, &item));
}

#[test]
fn factory_claim_skips_paused_district_finish_and_keeps_frozen_parity() {
    let (mut game, ranked) = industrial_empire(94_101);
    game.players[0].civ = "Rome".into();
    game.players[0]
        .techs
        .insert(crate::name!("military_tactics"));
    let pikeman = unit("pikeman");
    all_queue(&mut game, &ranked, &pikeman);
    game.barb_camps.clear();
    let mut ai = armed();
    ai.enable_paused_district_finishes();
    let plan = ai.assess(&game, 0);

    // Find which zone city wins the 1/turn Factory claim before placing a
    // paused district foundation there.
    let mut probe = game.clone();
    ai.claim_factory(&mut probe, 0, &plan);
    let first = factory_heads(&probe, &ranked)[0];

    game.cities.get_mut(&first).unwrap().pop = 10;
    let center = game.cities[&first].pos;
    let clear_pos = game.cities[&first]
        .owned_tiles
        .iter()
        .copied()
        .find(|&pos| {
            pos != center
                && game.map.tiles[&pos].district.is_none()
                && game.map.tiles[&pos].wonder.is_none()
        })
        .expect("fixture: owned tile free for a Commercial Hub foundation");
    {
        let tile = game.map.tiles.get_mut(&clear_pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    game.board_written();
    let site = game
        .district_sites(first, crate::name!("commercial_hub"))
        .into_iter()
        .next()
        .expect("fixture: first zone city has a Commercial Hub site");
    let hub = Item::District {
        district: crate::name!("commercial_hub"),
        pos: site,
    };
    game.apply(
        0,
        &Action::Produce {
            city: first,
            item: hub.clone(),
        },
    )
    .expect("fixture: place Commercial Hub foundation");
    game.apply(
        0,
        &Action::Produce {
            city: first,
            item: pikeman.clone(),
        },
    )
    .expect("fixture: switch back to Pikeman");
    let factory = building("factory");
    let max_wall = game.city_max_wall_hp(&game.cities[&first]);
    let city = game.cities.get_mut(&first).unwrap();
    if !city.buildings.contains(&crate::name!("granary")) {
        city.buildings.push(crate::name!("granary"));
    }
    city.hp = CITY_MAX_HP;
    city.wall_hp = max_wall;
    city.production_progress
        .insert(Game::item_progress_key(&hub), 40.0);
    std::sync::Arc::make_mut(&mut game.host_buildable).insert(
        first,
        [
            (
                Game::production_block_key(&hub),
                crate::game::HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(1.5),
                },
            ),
            (
                Game::production_block_key(&factory),
                crate::game::HostMenuEntry {
                    cost: Some(200.0),
                    turns: Some(5.0),
                },
            ),
            (
                Game::production_block_key(&pikeman),
                crate::game::HostMenuEntry {
                    cost: Some(90.0),
                    turns: Some(5.0),
                },
            ),
        ]
        .into_iter()
        .collect(),
    );
    assert!(
        ai.paused_district_finish_item(&game, 0, first).is_some(),
        "fixture: paused Commercial Hub is ready to finish within 2 turns"
    );

    let mut live = game.clone();
    ai.claim_factory(&mut live, 0, &plan);
    let live_factories = factory_heads(&live, &ranked);
    assert_eq!(
        head(&live, first),
        Some(pikeman),
        "city finishing a paused district keeps its queue instead of wasting the 1/turn Factory claim"
    );
    assert_eq!(
        live_factories.len(),
        1,
        "another Industrial Zone city receives the 1/turn Factory claim instead"
    );
    assert_ne!(live_factories[0], first);

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_factory(&mut frozen_g, 0, &plan);
    assert_eq!(
        head(&frozen_g, first),
        Some(factory),
        "frozen rival chair preserves pre-fix Factory selection"
    );
}

#[test]
fn power_grid_claims_all_fuels_and_high_iz_covers_non_science_oil_and_spaceport_factory() {
    // 1. A Culture (non-Science) seat with Oil and no Coal leaves a dark
    // Factory/Research Lab unpowered off, and claims/holds Oil Power Plant on.
    let (mut game, ranked) = industrial_empire(94_109);
    let host = ranked[0];
    let lab_city = ranked[1];
    game.cities
        .get_mut(&host)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    let origin = game.cities[&host].pos;
    game.cities.get_mut(&lab_city).unwrap().pos = (origin.0 + 3, origin.1);
    install_test_district(&mut game, lab_city, "campus");
    game.cities.get_mut(&lab_city).unwrap().buildings.extend([
        crate::name!("library"),
        crate::name!("university"),
        crate::name!("research_lab"),
    ]);
    game.players[0].city_power.insert(host, 10.0);
    game.players[0].techs.extend([
        crate::name!("electricity"),
        crate::name!("refining"),
        crate::name!("nuclear_fission"),
    ]);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 10.0);

    let mut off = AdvancedAi::targeting(VictoryTarget::Culture);
    off.enable_industrial_zone_claims_the_factory();
    assert!(!off.power_grid_claims_all_fuels_and_high_iz);
    let plan = off.assess(&game, 0);
    assert!(
        off.factory_claim_item(&game, 0, host, &plan).is_none(),
        "gene off restricts Oil Power Plant fallback to driving Science"
    );

    let mut on = off.clone();
    on.enable_power_grid_claims_all_fuels_and_high_iz();
    let (item, reach, _) = on
        .factory_claim_item(&game, 0, host, &plan)
        .expect("gene on claims Oil Power Plant for Culture seat");
    assert_eq!(item, building("oil_power_plant"));
    assert_eq!(reach, 1);
    assert!(on.factory_claim_holds(&game, 0, host, &plan, &item));

    // 2. Diplomatic seat still refuses Oil Power Plant, but claims Nuclear with Uranium.
    let mut dip_game = game.clone();
    dip_game.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 10.0);
    let mut dip_on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    dip_on.enable_industrial_zone_claims_the_factory();
    dip_on.enable_power_grid_claims_all_fuels_and_high_iz();
    let dip_plan = dip_on.assess(&dip_game, 0);
    let (dip_item, _, _) = dip_on
        .factory_claim_item(&dip_game, 0, host, &dip_plan)
        .expect("Diplomatic seat skips Oil and claims Nuclear Power Plant with Uranium");
    assert_eq!(dip_item, building("nuclear_power_plant"));

    // 3. Spaceport city already covered by a neighbor Factory claims its own Factory on.
    let (mut sp_game, sp_ranked) = industrial_empire(94_110);
    let covered = sp_ranked[0];
    let neighbor = sp_ranked[1];
    // Give every city except `covered` a Factory and place `covered` within
    // regional range of `neighbor`'s Industrial Zone so `factory_new_reach == 0`.
    let neighbor_origin = industry_origin(&sp_game, &sp_game.cities[&neighbor]);
    for &cid in &sp_ranked {
        if cid != covered {
            sp_game
                .cities
                .get_mut(&cid)
                .unwrap()
                .buildings
                .push(crate::name!("factory"));
        }
    }
    sp_game.cities.get_mut(&covered).unwrap().pos = neighbor_origin;
    sp_game.players[0].techs.insert(crate::name!("rocketry"));
    install_test_district(&mut sp_game, covered, "spaceport");
    assert_eq!(
        AdvancedAi::factory_new_reach(&sp_game, 0, covered),
        0,
        "fixture: neighbor Factory already covers the Spaceport city"
    );
    let sp_plan = off.assess(&sp_game, 0);
    assert!(off
        .factory_claim_item(&sp_game, 0, covered, &sp_plan)
        .is_none());
    let (sp_item, sp_reach, _) = on
        .factory_claim_item(&sp_game, 0, covered, &sp_plan)
        .expect("gene on lets Spaceport city claim its own Factory");
    assert_eq!(sp_item, building("factory"));
    assert_eq!(sp_reach, 1);

    assert!(!AdvancedAi::legacy().power_grid_claims_all_fuels_and_high_iz);
}
