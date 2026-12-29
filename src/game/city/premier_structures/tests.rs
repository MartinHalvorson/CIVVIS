use super::*;

const HOME: Pos = (8, 8);
const SITE: Pos = (9, 8);
const NEXT: Pos = (10, 8);

fn board(leader: &str) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        randomize_civs: true,
        civs: vec![leader.to_string(), "LEADER_TRAJAN".to_string()],
        barbarians: false,
        ..GameOptions::new(2, 36, 24, 591106, 250, 2)
    });
    assert_eq!(g.premier_leader(0).unwrap().leader.host, leader);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let home = g.found_city_for(0, HOME, None);
    g.cities.get_mut(&home).unwrap().buildings.clear();
    (g, home)
}

fn income(g: &Game, id: u32) -> Yields {
    let mut yields = Yields::default();
    g.add_building_yields(&g.cities[&id], &mut yields);
    yields
}

fn offered(g: &Game, id: u32, name: &str) -> bool {
    let item = Item::Building {
        building: Name::new(name),
    };
    let yes = g.can_produce(0, id, &item);
    // Manual fixture edits bypass the normal end-of-action menu reset.
    assert_eq!(
        yes,
        g.clone().producible_items(0, id).contains(&item),
        "{name}"
    );
    yes
}

#[cfg(any())]
fn only_ahiram_replaces_libraries_for_builds_purchases_and_grants() {
    let (mut g, home) = board("LEADER_LIME_PHOE_AHIRAM");
    install_test_district(&mut g, home, "campus");
    let library = crate::name!("library");
    let tomb = crate::name!("royal_tomb");
    assert!(!offered(&g, home, "royal_tomb"));
    g.players[0].techs.insert(crate::name!("writing"));
    for (leader, own) in [("LEADER_LIME_PHOE_AHIRAM", true), ("LEADER_DIDO", false)] {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
        assert_eq!(offered(&g, home, "royal_tomb"), own);
        assert_eq!(offered(&g, home, "library"), !own);
        assert_eq!(
            g.building_gold_purchase_cost(0, home, "royal_tomb")
                .is_some(),
            own
        );
        assert_eq!(
            g.player_building_of_family(0, library),
            if own { tomb } else { library }
        );
    }
}

#[cfg(any())]
fn an_admiral_pays_current_cities_even_if_the_tomb_is_built_later() {
    let (mut g, home) = board("LEADER_LIME_PHOE_AHIRAM");
    let harbor = install_test_district(&mut g, home, "cothon");
    g.map.tiles.get_mut(&harbor).unwrap().terrain = crate::name!("coast");
    for p in g.nbrs(HOME) {
        g.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("coast");
    }
    let other_admirals: Vec<_> = g
        .rules
        .great_people
        .iter()
        .filter(|(name, row)| row.kind == "admiral" && name.as_str() != "hanno_the_navigator")
        .map(|(name, _)| name.to_string())
        .collect();
    g.retired_great_people.extend(other_admirals);
    g.players[0].gpp.insert("admiral".into(), 10_000.0);
    g.claim_great_person(0, "admiral", None).unwrap();
    let later = g.found_city_for(0, (16, 8), None);
    for id in [home, later] {
        install_test_district(&mut g, id, "campus");
        g.cities.get_mut(&id).unwrap().buildings = vec![crate::name!("royal_tomb")];
    }
    assert_eq!(income(&g, home).science, 1.0);
    assert_eq!(income(&g, later).science, 0.0);
    let restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
    assert_eq!(income(&restored, home).science, 1.0);
    assert_eq!(income(&restored, later).science, 0.0);
}

#[cfg(any())]
fn the_hlaiw_replaces_the_shrine_and_pays_a_quarter_per_citizen() {
    let (mut g, home) = board("LEADER_MER_THEODORIC");
    g.players[0].techs.insert(crate::name!("astrology"));
    assert!(!offered(&g, home, "hlaiw"));
    install_test_district(&mut g, home, "holy_site");
    assert!(offered(&g, home, "hlaiw"));
    assert!(!offered(&g, home, "shrine"));
    let city = g.cities.get_mut(&home).unwrap();
    city.pop = 5;
    city.buildings.push(crate::name!("hlaiw"));
    let paid = income(&g, home);
    assert_eq!((paid.faith, paid.culture), (2.25, 2.25));
    g.pillage_buildings(home, [crate::name!("hlaiw")]);
    assert_eq!(income(&g, home), Yields::default());
}

#[cfg(any())]
fn hlaiw_range_starts_at_the_holy_site_and_counts_once_in_pathfinding_too() {
    let (mut g, home) = board("LEADER_MER_THEODORIC");
    let site = install_test_district(&mut g, home, "holy_site");
    let hlaiw = crate::name!("hlaiw");
    g.cities.get_mut(&home).unwrap().buildings.push(hlaiw);
    let six = g
        .wdisk(site, 6)
        .into_iter()
        .find(|p| g.wdist(HOME, *p) == 7)
        .unwrap();
    let seven = g
        .wdisk(HOME, 6)
        .into_iter()
        .find(|p| g.wdist(site, *p) == 7)
        .unwrap();
    for kind in [
        "warrior",
        "archer",
        "spearman",
        "scout",
        "catapult",
        "horseman",
        "knight",
        "warrior_monk",
        "battering_ram",
        "builder",
    ] {
        let id = g.spawn_test_unit(kind, 0, six);
        let base = g.unit_base_max_moves_at(id, seven);
        let bonus = matches!(
            kind,
            "warrior" | "archer" | "spearman" | "scout" | "catapult"
        );
        let expected = if bonus { base + 1.0 } else { base };
        assert_eq!(g.unit_max_moves_for(&g.units[&id]), expected, "{kind}");
        {
            let mut allowance = g.flood_allowance(id);
            for (at, moves) in [(seven, base), (six, expected), (site, expected)] {
                assert_eq!(
                    allowance(g.step_position(&g.units[&id], at)),
                    moves,
                    "{kind}"
                );
            }
        }
        g.remove_unit(id);
    }
    let warrior = g.spawn_test_unit("warrior", 0, HOME);
    let one = g.unit_base_max_moves(warrior);
    g.leader_pool = LeaderPool::ExpandedHistorical;
    assert_eq!(g.unit_base_max_moves(warrior), one - 1.0);
    g.leader_pool = LeaderPool::Civ6;
    let second = g.found_city_for(0, (12, 8), None);
    let other_site = install_test_district(&mut g, second, "holy_site");
    g.cities.get_mut(&second).unwrap().buildings.push(hlaiw);
    assert_eq!(g.unit_base_max_moves(warrior), one);
    g.pillage_buildings(home, [hlaiw]);
    assert_eq!(g.unit_base_max_moves(warrior), one);
    g.map.tiles.get_mut(&other_site).unwrap().pillaged = true;
    assert_eq!(g.unit_base_max_moves(warrior), one - 1.0);
}

#[cfg(any())]
fn only_defenders_on_a_friendly_dzong_get_five_strength() {
    let (mut g, home) = board(TRISONG);
    let dzong = install_test_district(&mut g, home, "dzong");
    let ours = g.spawn_test_unit("warrior", 0, dzong);
    let foe = g.spawn_test_unit("warrior", 1, HOME);
    let bow = g.spawn_test_unit("archer", 1, NEXT);
    let strengths = |g: &Game| {
        (
            g.melee_exchange_strengths(ours, foe).unwrap().0,
            g.melee_exchange_strengths(foe, ours).unwrap().1,
            g.ranged_strike_strengths(bow, ours, dzong).unwrap().1,
        )
    };
    let defended = strengths(&g);
    g.leader_pool = LeaderPool::ExpandedHistorical;
    let (attack, melee, ranged) = strengths(&g);
    assert_eq!(defended, (attack, melee + 5.0, ranged + 5.0));
    g.leader_pool = LeaderPool::Civ6;
    g.map.tiles.get_mut(&dzong).unwrap().district = Some(crate::name!("holy_site"));
    assert_eq!(g.dzong_defense(&g.units[&ours]), 0.0);
    let tile = g.map.tiles.get_mut(&dzong).unwrap();
    tile.district = Some(crate::name!("dzong"));
    tile.owner_city = None;
    assert_eq!(g.dzong_defense(&g.units[&ours]), 0.0);
}

#[cfg(any())]
fn trisong_promotes_land_units_only_when_the_training_city_has_all_three() {
    let (mut g, home) = board(TRISONG);
    let dzong = install_test_district(&mut g, home, "dzong");
    let camp = install_test_district(&mut g, home, "encampment");
    let train = |g: &mut Game, kind| {
        let id = g.spawn_test_unit(kind, 0, HOME);
        g.apply_training_district_effects(home, id);
        let unit = &g.units[&id];
        let promoted = unit.xp == Game::promotion_threshold(unit.level);
        g.remove_unit(id);
        promoted
    };
    assert!(!train(&mut g, "warrior"));
    let wat = crate::name!("wat");
    g.cities.get_mut(&home).unwrap().buildings.push(wat);
    assert!(train(&mut g, "horseman"));
    assert!(!train(&mut g, "galley"));
    assert!(!train(&mut g, "fighter"));
    for at in [camp, dzong] {
        g.map.tiles.get_mut(&at).unwrap().pillaged = true;
        assert!(!train(&mut g, "warrior"));
        g.map.tiles.get_mut(&at).unwrap().pillaged = false;
    }
    assert!(g.complete_item(
        0,
        home,
        &Item::Unit {
            unit: crate::name!("warrior")
        }
    ));
    let unit = g
        .units
        .values()
        .find(|unit| unit.kind == "warrior")
        .unwrap();
    assert_eq!(unit.xp, Game::promotion_threshold(unit.level));
    g.pillage_buildings(home, [wat]);
    assert!(!train(&mut g, "warrior"));
}

#[cfg(any())]
fn only_the_twelve_dharma_kings_districts_accept_faith_beside_mountains() {
    let (g, home) = board(TRISONG);
    for family in [
        "aerodrome",
        "campus",
        "commercial_hub",
        "diplomatic_quarter",
        "encampment",
        "entertainment_complex",
        "harbor",
        "holy_site",
        "industrial_zone",
        "preserve",
        "theater_square",
        "water_park",
        "government_plaza",
        "neighborhood",
    ] {
        let mut city = g.clone();
        let at = install_test_district(&mut city, home, family);
        let beside = city.nbrs(at).into_iter().find(|p| *p != HOME).unwrap();
        city.map.tiles.get_mut(&beside).unwrap().terrain = crate::name!("mountain");
        let eligible = !matches!(family, "government_plaza" | "neighborhood");
        assert_eq!(
            city.tibetan_faith_purchase(&city.cities[&home], Name::new(family)),
            eligible,
            "{family}"
        );
    }
}

#[cfg(any())]
fn tibetan_faith_purchases_check_the_district_neighbor_and_respect_the_host_menu() {
    let (mut g, home) = board(TRISONG);
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].faith = 1000.0;
    let dzong = install_test_district(&mut g, home, "dzong");
    let mountain = crate::name!("mountain");
    let far = g
        .nbrs(HOME)
        .into_iter()
        .find(|p| g.wdist(dzong, *p) == 2)
        .unwrap();
    g.map.tiles.get_mut(&far).unwrap().terrain = mountain;
    assert_eq!(g.building_faith_purchase_cost(0, home, "shrine"), None);
    let near = g
        .nbrs(dzong)
        .into_iter()
        .find(|p| g.wdist(HOME, *p) == 2)
        .unwrap();
    g.map.tiles.get_mut(&near).unwrap().terrain = mountain;
    let building = crate::name!("shrine");
    let cost = Game::round_purchase_cost(
        g.building_price_basis(0, home, &Item::Building { building }) * 2.0 * 0.9,
    );
    assert_eq!(
        g.building_faith_purchase_cost(0, home, "shrine"),
        Some(cost)
    );
    assert!(g
        .legal_faith_building_purchases(0)
        .contains(&Action::BuyBuilding {
            city: home,
            building,
            currency: "faith".into(),
        }));
    assert_eq!(g.building_faith_purchase_cost(0, home, "monument"), None);
    let mut host = g.clone();
    host.replace_host_menus(
        BTreeMap::new(),
        BTreeMap::from([(home, BTreeMap::new())]),
        BTreeMap::new(),
    );
    assert_eq!(host.building_faith_purchase_cost(0, home, "shrine"), None);
    g.do_buy_building(0, home, "shrine", "faith").unwrap();
    assert_eq!(g.players[0].faith, 1000.0 - cost);
    assert!(g.cities[&home].buildings.contains(&building));
}

#[cfg(any())]
fn coffee_house_needs_an_arena_and_themes_three_different_creators() {
    let (mut g, home) = board("LEADER_MER_MARIA_THERESA");
    g.players[0]
        .civics
        .insert(crate::name!("the_enlightenment"));
    install_test_district(&mut g, home, "entertainment_complex");
    assert!(!offered(&g, home, "coffee_house"));
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    assert!(offered(&g, home, "coffee_house"));
    g.cities.get_mut(&home).unwrap().buildings = vec![crate::name!("coffee_house")];
    install_test_district(&mut g, home, "campus");
    let paid = income(&g, home);
    assert_eq!((paid.science, paid.culture), (3.0, 3.0));
    for who in ["A", "B", "C"] {
        g.grant_great_work(0, "writing", 2, who);
    }
    let mut pieces = g.players[0].great_work_pieces.clone();
    assert_eq!(g.great_work_extras(0, home, &pieces).themed, 1);
    pieces[0].creator = "B".into();
    assert_eq!(g.great_work_extras(0, home, &pieces).themed, 0);
}

#[cfg(any())]
fn only_the_attached_pillar_tomb_tiers_pay_outgoing_foreign_routes() {
    let (mut g, home) = board("LEADER_SUK_AL_HASAN");
    let other = g.found_city_for(0, (14, 8), None);
    let foreign = g.found_city_for(1, (21, 8), None);
    assert!(offered(&g, home, "pillar_tomb"));
    assert!(!offered(&g, home, "monument"));
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name!("pillar_tomb"));
    let paid = |g: &Game, dest| {
        let y = g.with_leader_route_yields(&g.cities[&home], &g.cities[&dest], Yields::default());
        (y.gold, y.science)
    };
    for (n, name) in [
        "campus",
        "holy_site",
        "theater_square",
        "commercial_hub",
        "encampment",
        "government_plaza",
    ]
    .iter()
    .enumerate()
    {
        install_test_district(&mut g, home, name);
        let tier = n.div_ceil(2).min(2) as f64;
        assert_eq!(paid(&g, foreign), (2.0 * tier, tier));
        assert_eq!(paid(&g, other), (0.0, 0.0));
    }
    g.pillage_buildings(home, [crate::name!("pillar_tomb")]);
    assert_eq!(paid(&g, foreign), (0.0, 0.0));
}

#[cfg(any())]
fn district_menu_sites_capacity_and_the_replaced_district_agree() {
    for (leader, family, variant, unlock, pct) in [
        (
            "LEADER_CVS_ANACAONA",
            "entertainment_complex",
            "taino_batey",
            "games_recreation",
            0.35,
        ),
        (
            "LEADER_SUK_TRISONG_DETSEN",
            "holy_site",
            "dzong",
            "astrology",
            0.35,
        ),
        (
            "LEADER_LIME_TEO_OWL",
            "diplomatic_quarter",
            "pochteca_enclave",
            "state_workforce",
            0.25,
        ),
    ] {
        let (mut g, home) = board(leader);
        let district = Name::new(variant);
        let build = Item::District {
            district,
            pos: SITE,
        };
        assert_eq!(g.civ_district_variant(0, family), district);
        assert_eq!(g.civ_district_variant(1, family), Name::new(family));
        assert!(!g.can_produce(0, home, &build));
        if unlock == "astrology" {
            g.players[0].techs.insert(Name::new(unlock));
        } else {
            g.players[0].civics.insert(Name::new(unlock));
        }
        // This helper reports the specialty families used in the discount.
        assert_eq!(
            g.district_type_available(0, district),
            variant != "pochteca_enclave"
        );
        assert!(!g.district_type_available(0, Name::new(family)));
        assert!(g.can_produce(0, home, &build), "{variant}");
        let mut historical = g.clone();
        historical.leader_pool = LeaderPool::ExpandedHistorical;
        assert_eq!(
            historical.civ_district_variant(0, family),
            Name::new(family)
        );
        assert!(!historical.can_produce(0, home, &build));
        g.players[0].underbuilt_districts = Some(vec![Name::new(family)]);
        assert_eq!(g.district_underbuilt_discount(0, variant), pct);
        install_test_district(&mut g, home, variant);
        match variant {
            "dzong" => {
                let item = Item::Building {
                    building: crate::name!("shrine"),
                };
                let basis = g.building_price_basis(0, home, &item);
                assert_eq!(
                    g.building_gold_purchase_cost(0, home, "shrine"),
                    Some(Game::round_purchase_cost(basis * 4.0 * 0.9))
                );
            }
            "pochteca_enclave" => {
                assert_eq!(g.city_specialty_district_count(&g.cities[&home]), 0);
                let second = g.found_city_for(0, (16, 8), None);
                assert!(!g.city_accepts_new_district_site(&g.cities[&second], district));
                assert_eq!(g.route_yields(home, false).culture, 0.0);
            }
            _ => assert!(
                !g.city_accepts_new_district_site(&g.cities[&home], crate::name!("water_park"))
            ),
        }
    }
}

#[cfg(any())]
fn batey_earns_gold_and_production_from_commercial_hubs_and_harbors() {
    let (mut g, _) = board("LEADER_CVS_ANACAONA");
    let d = crate::name!("taino_batey");
    let plain = g.district_yields(d, SITE);
    for (pos, district) in [(NEXT, "commercial_hub"), ((9, 7), "harbor")] {
        assert_eq!(g.wdist(pos, SITE), 1);
        g.map.tiles.get_mut(&pos).unwrap().district = Some(Name::new(district));
    }
    let paid = g.district_yields(d, SITE);
    assert_eq!(
        (paid.gold - plain.gold, paid.production - plain.production),
        (6.0, 4.0)
    );
}

#[cfg(any())]
fn conuco_builders_need_a_resource_and_a_gap_and_the_two_civics_stack() {
    let (mut g, _) = board("LEADER_CVS_ANACAONA");
    let imp = crate::name!("conuco");
    let can = |g: &Game| g.valid_builder_improvements(0, SITE).contains(&imp);
    g.map.tiles.get_mut(&NEXT).unwrap().resource = Some(crate::name!("wheat"));
    assert!(!can(&g));
    g.players[0].civics.insert(crate::name!("craftsmanship"));
    assert!(can(&g));
    let before = g.improvement_yield_change(0, SITE, imp);
    assert_eq!((before.food, before.culture), (2.0, 1.0));
    g.players[0].civics.insert(crate::name!("medieval_faires"));
    g.players[0].civics.insert(crate::name!("natural_history"));
    g.map.tiles.get_mut(&SITE).unwrap().terrain = crate::name!("plains");
    let after = g.improvement_yield_change(0, SITE, imp);
    assert_eq!(
        (after.food, after.production, after.culture),
        (1.0, 1.0, 3.0)
    );
    let beside = (9, 7);
    g.map.tiles.get_mut(&beside).unwrap().improvement = Some(imp);
    assert!(!can(&g));
    g.map.tiles.get_mut(&beside).unwrap().improvement = None;
    g.map.tiles.get_mut(&NEXT).unwrap().resource = None;
    assert!(!can(&g));
    assert_eq!(g.improvement_yield_change(0, SITE, imp).food, 0.0);
    g.map.tiles.get_mut(&SITE).unwrap().improvement = Some(imp);
    assert_eq!(g.tourism_per_turn(0), 0.0);
    g.players[0].techs.insert(crate::name!("flight"));
    assert_eq!(g.tourism_per_turn(0), 3.0);
}

#[cfg(any())]
fn house_counts_each_camp_and_sea_resource_but_pays_adjacent_food_only_once() {
    let (mut g, _) = board("LEADER_LIME_THULE_DAVE");
    let imp = crate::name!("hunters_house");
    let tile = g.map.tiles.get_mut(&SITE).unwrap();
    tile.terrain = crate::name!("snow");
    tile.feature = Some(crate::name!("forest"));
    let camp = (9, 7);
    let tile = g.map.tiles.get_mut(&camp).unwrap();
    tile.improvement = Some(crate::name!("camp"));
    tile.terrain = crate::name!("tundra");
    let tile = g.map.tiles.get_mut(&NEXT).unwrap();
    tile.resource = Some(crate::name!("p0k_penguins"));
    tile.terrain = crate::name!("coast");
    assert!(g.valid_builder_improvements(0, SITE).contains(&imp));
    let before = g.improvement_yield_change(0, SITE, imp);
    assert_eq!((before.food, before.faith, before.culture), (2.0, 0.0, 0.0));
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let after = g.improvement_yield_change(0, SITE, imp);
    assert_eq!((after.food, after.faith, after.culture), (2.0, 2.0, 2.0));
    g.map.tiles.get_mut(&SITE).unwrap().improvement = Some(imp);
    g.players[0].techs.insert(crate::name!("flight"));
    assert_eq!(g.tourism_per_turn(0), 2.0);
    let pay = |g: &Game| g.player_tile_yields(0, camp, &g.map.tiles[&camp]);
    let before = pay(&g);
    g.players[0].techs.insert(crate::name!("sailing"));
    let after = pay(&g);
    assert_eq!(
        (
            after.food - before.food,
            after.production - before.production
        ),
        (2.0, 1.0)
    );
    g.map.tiles.get_mut(&(9, 6)).unwrap().improvement = Some(imp);
    assert_eq!(pay(&g), after);
}

#[cfg(any())]
fn cold_city_centers_get_food_before_sailing_and_fishing_boats_get_both_after() {
    let (mut g, home) = board("LEADER_LIME_THULE_DAVE");
    g.map.tiles.get_mut(&HOME).unwrap().terrain = crate::name!("snow");
    let boats = g.map.tiles.get_mut(&NEXT).unwrap();
    boats.owner_city = Some(home);
    boats.terrain = crate::name!("coast");
    boats.resource = Some(crate::name!("fish"));
    boats.improvement = Some(crate::name!("fishing_boats"));
    let pay = |g: &Game, pos: Pos| g.player_tile_yields(0, pos, &g.map.tiles[&pos]);
    let center = pay(&g, HOME);
    let shore = pay(&g, NEXT);
    g.map.tiles.get_mut(&SITE).unwrap().improvement = Some(crate::name!("hunters_house"));
    assert_eq!(pay(&g, HOME).food, center.food + 2.0);
    assert_eq!(pay(&g, NEXT), shore);
    g.players[0].techs.insert(crate::name!("sailing"));
    let active = pay(&g, NEXT);
    assert_eq!(pay(&g, HOME).food, center.food + 2.0);
    g.map.tiles.get_mut(&SITE).unwrap().pillaged = true;
    let broken = pay(&g, NEXT);
    assert_eq!(active.food - broken.food, 1.0);
    assert_eq!(active.production - broken.production, 1.0);
    assert_eq!(pay(&g, HOME).food, center.food);
}

#[cfg(any())]
fn penguins_are_connected_by_camps_on_land_and_boats_at_sea() {
    let (mut g, _) = board("LEADER_LIME_THULE_DAVE");
    g.players[0].techs.insert(crate::name!("sailing"));
    g.players[0].techs.insert(crate::name!("animal_husbandry"));
    let penguins = crate::name!("p0k_penguins");
    g.map.tiles.get_mut(&SITE).unwrap().resource = Some(penguins);
    for (terrain, job) in [("snow", "camp"), ("coast", "fishing_boats")] {
        g.map.tiles.get_mut(&SITE).unwrap().terrain = Name::new(terrain);
        assert!(g
            .valid_builder_improvements(0, SITE)
            .contains(&Name::new(job)));
    }
}
