use super::*;
use serde_json::json;

fn game_with_city(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, seed, 100, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    (game, city)
}

#[test]
fn indexed_building_effects_match_a_scan_of_each_roster() {
    let (mut game, id) = game_with_city(86_132);
    let harbor = install_test_district(&mut game, id, "harbor");
    let lighthouse = crate::name!("lighthouse");
    let index = &game.rules.effect_index;
    assert_eq!(
        index.sole_building.get("coast_tile_food"),
        Some(&lighthouse)
    );
    let mut city = game.cities[&id].clone();
    let check = |game: &Game, city: &City| {
        for key in game.rules.effect_index.buildings.keys() {
            let expected: f64 = city
                .buildings
                .iter()
                .filter_map(|building| {
                    let grant = game.rules.buildings[building].effects.get_name(*key)?;
                    (!city.pillaged_buildings.contains(building)
                        && game.building_district_is_active(city, building))
                    .then_some(grant)
                })
                .sum();
            assert_eq!(
                game.city_building_effect(city, *key).to_bits(),
                expected.to_bits(),
                "{key}"
            );
        }
    };
    city.buildings.clear();
    check(&game, &city);
    city.buildings.extend(game.rules.buildings.keys().copied());
    check(&game, &city);
    city.buildings.push(lighthouse);
    check(&game, &city);
    assert_eq!(game.city_building_effect(&city, "coast_tile_food"), 2.0);
    city.pillaged_buildings.insert(lighthouse);
    check(&game, &city);
    assert_eq!(game.city_building_effect(&city, "coast_tile_food"), 0.0);
    city.pillaged_buildings.remove(&lighthouse);
    // The Harbor's own mark is none of the Lighthouse's.
    game.map.tiles.get_mut(&harbor).unwrap().pillaged = true;
    check(&game, &city);
    assert_eq!(game.city_building_effect(&city, "coast_tile_food"), 2.0);
}

#[test]
fn a_mod_can_share_a_building_effect_and_keep_the_citys_sum_order() {
    let mut files = Rules::shipped_values();
    let buildings = files.get_mut("buildings").unwrap();
    buildings["monument"]["effects"]["cereal_resource_food"] = json!(1e16);
    buildings["granary"]["effects"]["cereal_resource_food"] = json!(-1e16);
    let (mut game, id) = game_with_city(86_133);
    game.rules = Arc::new(Rules::from_values(files).unwrap());
    let effect = "cereal_resource_food";
    assert!(game.rules.effect_index.buildings(effect));
    assert!(!game.rules.effect_index.sole_building.contains_key(effect));
    let mut city = game.cities[&id].clone();
    city.buildings = ["monument", "granary", "water_mill"]
        .map(Name::new)
        .to_vec();
    assert_eq!(game.city_building_effect(&city, effect), 1.0);
    city.buildings.swap(1, 2);
    assert_eq!(game.city_building_effect(&city, effect), 0.0);
}

#[test]
fn tree_effect_index_matches_direct_researched_node_scans() {
    let (mut game, _) = game_with_city(86_130);
    // Discover effects from the source nodes, independently of the index.
    let mut effects: BTreeSet<String> = game
        .rules
        .techs
        .values()
        .chain(game.rules.civics.values())
        .flat_map(|node| node.effects.keys().cloned())
        .collect();
    effects.insert("__absent_tree_effect__".to_string());
    for mask in 0usize..6 {
        for pid in 0..2 {
            let selected = |index: usize| match mask {
                0 => false,
                1 => true,
                _ => (index + pid).is_multiple_of(mask),
            };
            let techs = game
                .rules
                .techs
                .keys()
                .enumerate()
                .filter(|(index, _)| selected(*index))
                .map(|(_, node)| *node)
                .collect();
            let civics = game
                .rules
                .civics
                .keys()
                .enumerate()
                .filter(|(index, _)| selected(*index + 1))
                .map(|(_, node)| *node)
                .collect();
            game.players[pid].techs = techs;
            game.players[pid].civics = civics;
            for effect in &effects {
                let player = &game.players[pid];
                let expected: f64 =
                    player
                        .techs
                        .iter()
                        .filter_map(|node| game.rules.techs[*node].effects.get(effect).copied())
                        .chain(player.civics.iter().filter_map(|node| {
                            game.rules.civics[*node].effects.get(effect).copied()
                        }))
                        .sum();
                assert_eq!(
                    game.tree_effect(pid, effect).to_bits(),
                    expected.to_bits(),
                    "effect={effect}, player={pid}, mask={mask}"
                );
                assert_eq!(
                    game.tree_effect(pid, Name::new(effect)).to_bits(),
                    expected.to_bits(),
                    "interned effect={effect}, player={pid}, mask={mask}"
                );
            }
        }
    }
}

#[test]
fn tree_effect_index_preserves_technology_then_civic_float_order() {
    let mut files = Rules::shipped_values();
    let effects = files.get_mut("tree_effects").unwrap();
    for (tree, node, value) in [
        ("techs", "animal_husbandry", 1e16),
        ("techs", "mining", 1.0),
        ("civics", "code_of_laws", -1e16),
        ("civics", "craftsmanship", 1.0),
    ] {
        effects[tree][node]["naval_movement"] = json!(value);
    }
    let (mut game, _) = game_with_city(86_131);
    game.rules = Arc::new(Rules::from_values(files).unwrap());
    game.players[0].techs = ["animal_husbandry", "mining"]
        .into_iter()
        .map(Name::new)
        .collect();
    game.players[0].civics = ["code_of_laws", "craftsmanship"]
        .into_iter()
        .map(Name::new)
        .collect();
    // Summing the two trees separately gives zero; interleaving node names
    // gives two. The original technology-then-civic traversal gives one.
    assert_eq!(
        game.tree_effect(0, "naval_movement").to_bits(),
        1.0f64.to_bits()
    );
}

fn install_selector_modifier(game: &mut Game) {
    // Merged into the imported catalog rather than replacing it: every other
    // ruleset file now attaches bundles by name, and a ruleset missing them
    // fails to build.
    let files = Rules::shipped_values_with(json!({
        "selector_bundle": {
            "building_yields": {
                "library": {"science": 7},
                "university": {"science": 5}
            },
            "unit_purchase_discount_pct": {"warrior": 25},
            "abilities": ["public_engineering"]
        }
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
}

fn add_product_host(game: &mut Game, city: u32) {
    game.game_modes.insert("monopolies".to_owned());
    install_test_district(game, city, "commercial_hub");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("stock_exchange"));
    assert_eq!(game.product_capacity(&game.cities[&city]), 3);
}

#[test]
fn arbitrary_building_yields_and_abilities_flow_through_runtime_attachments() {
    let (mut game, city) = game_with_city(86_101);
    install_selector_modifier(&mut game);
    install_test_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("library"), crate::name!("madrasa")]);
    let baseline = game.city_yields(city).science;

    assert!(!game.has_ability(0, "public_engineering"));
    game.attach_modifier_to_player(0, "selector_bundle")
        .unwrap();
    assert!(game.has_ability(0, "public_engineering"));
    assert_eq!(game.city_yields(city).science - baseline, 12.0);

    game.detach_modifier_from_player(0, "selector_bundle");
    assert!(!game.has_ability(0, "public_engineering"));
    assert_eq!(game.city_yields(city).science, baseline);
}

#[test]
fn per_unit_purchase_discount_is_shared_by_quotes_actions_and_execution() {
    let (mut game, city) = game_with_city(86_102);
    vacate_land_combat_purchase_slot(&mut game, 0, city);
    install_selector_modifier(&mut game);
    let full = game.unit_purchase_cost(0, city, "warrior", "gold").unwrap();
    game.attach_modifier_to_player(0, "selector_bundle")
        .unwrap();
    let discounted = game.unit_purchase_cost(0, city, "warrior", "gold").unwrap();
    assert_eq!(discounted, full * 0.75);

    game.players[0].gold = discounted;
    let action = Action::Buy {
        city,
        unit: crate::name!("warrior"),
        formation: 0,
        currency: "gold".to_string(),
    };
    assert!(game.legal_actions(0).contains(&action));
    game.apply(0, &action).unwrap();
    assert!(game.players[0].gold.abs() < 1e-9);
}

#[test]
fn theocracy_faith_purchase_quote_applies_its_discount_once() {
    let (mut game, city) = game_with_city(86_104);
    vacate_land_combat_purchase_slot(&mut game, 0, city);
    game.players[0].government = Some("theocracy".to_string());
    game.raise_test_chapel(city);
    let base = game.item_cost_for(
        0,
        &Item::Unit {
            unit: crate::name!("warrior"),
        },
    );
    // 40 * 2 * 0.85 = 68, rounded down to PURCHASE_DIVISOR = 5 -> 65.
    let expected = ((base * 2.0 * 0.85) / 5.0 + 1e-9).floor() * 5.0;
    assert_eq!(expected, 65.0);
    assert_eq!(
        game.unit_purchase_cost(0, city, "warrior", "faith"),
        Some(expected)
    );
}

#[test]
fn every_product_resource_has_both_a_flat_yield_and_a_real_effect() {
    let rules = Rules::embedded();
    let products: Vec<&str> = rules
        .resources
        .iter()
        .filter(|(_, resource)| resource.product_yields.total() > 0.0)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(products.len(), 28);
    for product in products {
        let resource = &rules.resources[product];
        let effect = resource.product_effects;
        assert!(
            effect.city_yield_pct.total() > 0.0
                || effect.growth_pct > 0.0
                || effect.military_unit_production_pct > 0.0
                || effect.civilian_unit_production_pct > 0.0
                || effect.building_production_pct > 0.0,
            "{product} has no Product modifier"
        );
    }
    assert_eq!(rules.resources["wine"].product_yields.food, 3.0);
    assert_eq!(
        rules.resources["wine"]
            .product_effects
            .city_yield_pct
            .culture,
        20.0
    );
    assert_eq!(rules.resources["salt"].product_effects.growth_pct, 20.0);
    assert_eq!(rules.resources["salt"].product_effects.housing, 3.0);
    assert_eq!(
        rules.resources["coffee"]
            .industry_effects
            .city_yield_pct
            .culture,
        20.0
    );
    assert_eq!(
        rules.resources["coffee"]
            .product_effects
            .city_yield_pct
            .culture,
        30.0
    );
    assert_eq!(rules.resources["turtles"].product_yields.science, 5.0);
}

#[test]
fn products_and_corporations_apply_all_economic_effect_families() {
    let (mut game, city) = game_with_city(86_103);
    add_product_host(&mut game, city);
    let baseline = game.city_yields(city);
    game.cities.get_mut(&city).unwrap().products = vec!["wine".to_string()];
    let wine = game.city_yields(city);
    assert_eq!(wine.food - baseline.food, 3.0);
    assert!((wine.culture - baseline.culture * 1.20).abs() < 1e-9);

    game.cities.get_mut(&city).unwrap().products = vec!["salt".to_string()];
    let salt_effect = game.city_resource_industry_effects(&game.cities[&city]);
    assert_eq!(salt_effect.growth_pct, 20.0);
    assert_eq!(salt_effect.housing, 3.0);

    game.cities.get_mut(&city).unwrap().products = vec!["citrus".to_string()];
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let military = game.item_prod_mult(0, city, Some(&warrior));
    game.cities.get_mut(&city).unwrap().products = vec!["furs".to_string()];
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let civilian = game.item_prod_mult(0, city, Some(&builder));
    game.cities.get_mut(&city).unwrap().products = vec!["gypsum".to_string()];
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let building = game.item_prod_mult(0, city, Some(&monument));
    assert!(military >= 1.30);
    assert!(civilian >= 1.30);
    assert!(building >= 1.30);

    let position = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.resource = Some(crate::name!("silk"));
        tile.improvement = Some(crate::name!("industry"));
        tile.pillaged = false;
    }
    game.cities.get_mut(&city).unwrap().products.clear();
    assert_eq!(
        game.city_resource_industry_effects(&game.cities[&city])
            .city_yield_pct
            .culture,
        20.0
    );
    game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("corporation"));
    assert_eq!(
        game.city_resource_industry_effects(&game.cities[&city])
            .city_yield_pct
            .culture,
        40.0
    );
}

// ---------------------------------------------------------------------------
// The imported catalog.
//
// `data/modifiers.json` is generated by `tools/civ6_modifiers.py --emit-catalog`
// from the shipped `Modifiers` tables, and each CIVVIS rules object that the
// game says owns a row carries a `modifiers: ["<bundle>"]` reference to it. The
// loader flattens that reference into the object's ordinary effect map, so the
// tests below are the proof that a database row reaches the consumer that acts
// on it — not that a hand-written number happens to agree with one.

/// Every wired owner family carries the amount its shipped row states.
#[test]
fn the_imported_catalog_reaches_every_owner_family() {
    let rules = Rules::embedded();
    assert!(
        rules.modifiers.len() >= 40,
        "the shipped catalog is empty; rerun --emit-catalog"
    );
    // Civics and technologies: Envoys, Diplomatic Victory Points, embarked
    // Movement and the Tourism multiplier.
    assert_eq!(rules.civics["mysticism"].effects["free_envoys"], 1.0);
    assert_eq!(rules.civics["opera_ballet"].effects["free_envoys"], 2.0);
    assert_eq!(
        rules.civics["cultural_heritage"].effects["free_envoys"],
        3.0
    );
    assert_eq!(
        rules.civics["global_warming_mitigation"].effects["diplomatic_victory_points"],
        1.0
    );
    assert_eq!(
        rules.civics["environmentalism"].effects["tourism_pct"],
        25.0
    );
    assert_eq!(
        rules.techs["seasteads"].effects["diplomatic_victory_points"],
        1.0
    );
    assert_eq!(rules.techs["steam_power"].effects["embarked_movement"], 2.0);
    // COMPUTERS_BOOST_ALL_TOURISM ships +25%, where CIVVIS carried +100%.
    assert_eq!(rules.techs["computers"].effects["tourism_pct"], 25.0);
    // Wonders, districts, buildings, governments and Great People.
    assert_eq!(
        rules.wonders["statue_of_liberty"].effects["diplomatic_victory_points"],
        4.0
    );
    assert_eq!(rules.wonders["kilwa_kisiwani"].effects["envoys"], 3.0);
    assert_eq!(rules.districts["acropolis"].effects["envoys"], 1.0);
    assert_eq!(rules.buildings["airport"].effects["air_slots"], 1.0);
    assert_eq!(rules.buildings["hangar"].effects["air_slots"], 1.0);
    assert_eq!(
        rules.governments["synthetic_technocracy"]
            .effects
            .tourism_pct,
        -10.0
    );
    assert_eq!(rules.great_people["jakob_fugger"].effects["envoys"], 2.0);
    // Unit promotions.
    assert_eq!(rules.promotions["spyglass"].effects["sight"], 1.0);
    assert_eq!(rules.promotions["long_range"].effects["range"], 2.0);
    assert_eq!(rules.promotions["wolfpack"].effects["extra_attacks"], 1.0);
    assert_eq!(
        rules.promotions["flight_deck"].effects["aircraft_slots"],
        1.0
    );
    // MOD_MOVE_AFTER_ATTACKING is attached to Sweeping Wind as well as to
    // Elite Guard and Breakthrough; CIVVIS carried it for only the latter two.
    assert_eq!(
        rules.promotions["sweeping_wind"].effects["move_after_attack"],
        1.0
    );
}

/// Thirteen civics award Envoys in Gathering Storm. CIVVIS carried two of them.
#[test]
fn every_shipped_envoy_civic_pays_on_completion() {
    let (mut game, _) = game_with_city(86_105);
    let awards = [
        ("mysticism", 1),
        ("military_training", 1),
        ("theology", 1),
        ("naval_tradition", 1),
        ("mercenaries", 1),
        ("colonialism", 2),
        ("opera_ballet", 2),
        ("scorched_earth", 2),
        ("natural_history", 2),
        ("conservation", 3),
        ("cultural_heritage", 3),
        ("near_future_governance", 3),
        ("global_warming_mitigation", 3),
    ];
    let mut total = 0;
    for (civic, envoys) in awards {
        let before = game.players[0].envoys_free;
        let first = game.players[0].civics.insert(Name::new(civic));
        game.apply_tree_completion(0, false, civic, first);
        assert_eq!(
            game.players[0].envoys_free - before,
            envoys,
            "{civic} awarded the wrong number of Envoys"
        );
        total += envoys;
        // Completing the same node again is not a second award.
        let repeat = game.players[0].civics.insert(Name::new(civic));
        game.apply_tree_completion(0, false, civic, repeat);
        assert_eq!(game.players[0].envoys_free - before, envoys, "{civic}");
    }
    assert_eq!(total, 25);
}

/// The five Diplomatic Victory Point rows, through the two paths that award
/// them: tree completion and wonder completion.
#[test]
fn the_diplomatic_victory_point_rows_award_their_points() {
    let (mut game, city) = game_with_city(86_106);
    let position = game.cities[&city].pos;
    for (wonder, points) in [
        ("mahabodhi_temple", 2),
        ("potala_palace", 1),
        ("statue_of_liberty", 4),
    ] {
        let spec = game.rules.wonders[wonder].clone();
        let before = game.players[0].dvp;
        game.apply_wonder_completion_effects(0, city, wonder, position, &spec);
        assert_eq!(game.players[0].dvp - before, points, "{wonder}");
    }
    for (node, technology, points) in [
        ("seasteads", true, 1),
        ("global_warming_mitigation", false, 1),
    ] {
        let before = game.players[0].dvp;
        let first = if technology {
            game.players[0].techs.insert(Name::new(node))
        } else {
            game.players[0].civics.insert(Name::new(node))
        };
        game.apply_tree_completion(0, technology, node, first);
        assert_eq!(game.players[0].dvp - before, points, "{node}");
    }
    assert_eq!(game.players[0].dvp, 9);
}

/// Square Rigging, Steam Power and Combustion each add their shipped Movement
/// to an embarked unit, and nothing to the same unit on land.
#[test]
fn the_embarked_movement_rows_reach_an_embarked_unit() {
    let (mut game, _) = game_with_city(86_107);
    let land = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "warrior")
        .expect("a starting warrior");
    let ashore = game.unit_max_moves(land);
    for (tech, expected) in [
        ("square_rigging", 1.0),
        ("steam_power", 3.0),
        ("combustion", 4.0),
    ] {
        game.players[0].techs.insert(Name::new(tech));
        assert_eq!(game.tree_effect(0, "embarked_movement"), expected, "{tech}");
    }
    assert_eq!(
        game.unit_max_moves(land),
        ashore,
        "a land unit ashore pays no embarked term"
    );
}

#[test]
fn sentry_and_spyglass_grant_sight_and_movement_to_the_promoted_scout() {
    for (rules, sentry_sight, extra_moves) in [
        (BaseRuleset::Civ6, 0, 0.0),
        (BaseRuleset::Bbg, 1, 2.0),
        (BaseRuleset::CplPractice, 1, 2.0),
    ] {
        let mut game = Game::new_with(GameOptions {
            base_ruleset: rules,
            barbarians: false,
            ..GameOptions::new(2, 26, 16, 86_109, 100, 0)
        });
        for uid in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(uid);
        }
        game.players[0].civ = "Rome".to_owned();
        game.players[0].policies.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
        }
        let at = |col| hex::offset_to_axial(col, 8);
        game.map.tiles.get_mut(&at(11)).unwrap().feature = Some(crate::name!("forest"));
        let scout = game.spawn_unit("scout", 0, at(10));
        let other = game.spawn_unit("scout", 0, at(9));
        let warrior = game.spawn_unit("warrior", 0, at(8));
        let range = game.unit_sight(scout);
        let moves = game.unit_max_moves(scout);
        assert_eq!(range, 2);
        assert!(!game.unit_visible_tiles(scout).contains(&at(12)));
        game.earn_next_promotion(warrior);
        assert!(game.do_promote(0, warrior, "sentry").is_err());
        for promotion in ["ranger", "sentry"] {
            game.earn_next_promotion(scout);
            assert!(game.do_promote(0, scout, "spyglass").is_err());
            game.do_promote(0, scout, promotion).unwrap();
            game.reset_player_units_for_turn(0);
        }
        assert_eq!(game.unit_sight(scout), range + sentry_sight, "{rules:?}");
        assert!(game.unit_visible_tiles(scout).contains(&at(12)));
        assert_eq!(
            game.unit_visible_tiles(scout).contains(&at(13)),
            sentry_sight > 0
        );
        assert_eq!(game.units[&scout].moves_left, moves);
        game.earn_next_promotion(scout);
        game.do_promote(0, scout, "spyglass").unwrap();
        assert_eq!(game.units[&scout].moves_left, 0.0);
        assert_eq!(game.unit_sight(scout), range + 1);
        assert_eq!(game.unit_max_moves(scout), moves + extra_moves);
        game.reset_player_units_for_turn(0);
        assert_eq!(game.units[&scout].moves_left, moves + extra_moves);
        assert_eq!(game.unit_sight(other), range);
        assert_eq!(game.units[&other].moves_left, moves);
        game.players[0].policies.insert(crate::name!("discipline"));
        assert_eq!(game.unit_sight(scout), range + 1 + sentry_sight);
        assert_eq!(game.unit_sight(other), range + sentry_sight);
    }
}

/// Sight, attack range, extra attacks, movement after an attack and carrier
/// slots each arrive from the promotion row that grants them.
#[test]
fn the_unit_promotion_rows_reach_the_unit() {
    let (mut game, _) = game_with_city(86_108);
    let unit = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "warrior")
        .expect("a starting warrior");
    let sight = game.unit_sight(unit);
    let attacks = game.unit_max_attacks(unit);
    assert_eq!(
        game.promotion_effect(&game.units[&unit], crate::name!("move_after_attack")),
        0.0
    );

    game.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("spyglass"));
    assert_eq!(game.unit_sight(unit) - sight, 1);

    game.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("wolfpack"));
    assert_eq!(game.unit_max_attacks(unit) - attacks, 1);

    game.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("sweeping_wind"));
    assert_eq!(game.unit_max_attacks(unit) - attacks, 2);
    assert_eq!(
        game.promotion_effect(&game.units[&unit], crate::name!("move_after_attack")),
        1.0
    );

    game.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("long_range"));
    assert_eq!(
        game.promotion_effect(&game.units[&unit], crate::name!("range")),
        2.0
    );

    game.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("flight_deck"));
    game.units
        .get_mut(&unit)
        .unwrap()
        .promotions
        .insert(crate::name!("hangar_deck"));
    assert_eq!(
        game.promotion_effect(&game.units[&unit], crate::name!("aircraft_slots")),
        2.0
    );
}

/// Computers multiplies every Tourism source by the quarter its row states,
/// and Synthetic Technocracy takes its tenth back.
#[test]
fn the_tourism_rows_multiply_the_empire_total() {
    let (mut game, _) = game_with_city(86_109);
    assert_eq!(game.tree_effect(0, "tourism_pct"), 0.0);
    game.players[0].techs.insert(crate::name!("computers"));
    assert_eq!(game.tree_effect(0, "tourism_pct"), 25.0);
    game.players[0]
        .civics
        .insert(crate::name!("environmentalism"));
    assert_eq!(game.tree_effect(0, "tourism_pct"), 50.0);
    game.players[0].government = Some("synthetic_technocracy".to_string());
    assert_eq!(game.gov_effects(0).tourism_pct, -10.0);
}

/// Phoenicia's MEDITERRANEAN_COLONIES_EXTRA_SIGHT (+2 sight while embarked on
/// CLASS_SETTLER) is imported directly into data/modifiers.json and evaluated
/// through ModifierRequirement unit predicates in unit_sight and vision.
#[test]
fn phoenicia_embarked_settler_gains_sight_only_while_embarked() {
    let mut game = Game::new_full(2, 26, 16, 86_110, 100, 0, false);
    game.players[0].civ = "Phoenicia".to_string();
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("a starting settler");
    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "warrior")
        .expect("a starting warrior");

    let base_settler_sight = game.rules.units["settler"].sight;
    let base_warrior_sight = game.rules.units["warrior"].sight;
    assert_eq!(
        game.unit_sight(settler),
        base_settler_sight,
        "settler ashore must not receive embarked sight"
    );

    let coast = game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| tile.terrain == "coast")
        .map(|(&pos, _)| pos)
        .expect("a coast tile");
    game.units.get_mut(&settler).unwrap().pos = coast;
    assert!(game.is_embarked(&game.units[&settler]));
    assert_eq!(
        game.unit_sight(settler),
        base_settler_sight + 2,
        "embarked Phoenician settler receives +2 sight from MEDITERRANEAN_COLONIES_EXTRA_SIGHT"
    );

    // Same coast tile for a Phoenician warrior: CLASS_SETTLER tag refuses it.
    game.units.get_mut(&warrior).unwrap().pos = coast;
    assert!(game.is_embarked(&game.units[&warrior]));
    assert_eq!(
        game.unit_sight(warrior),
        base_warrior_sight,
        "CLASS_SETTLER gate must not apply to warriors"
    );

    // Vision rays agree with unit_sight on the embarked coast tile.
    let visible = game.unit_visible_tiles(settler);
    assert!(
        visible
            .iter()
            .any(|&pos| game.wdist(coast, pos) > base_settler_sight),
        "embarked Phoenician settler vision must extend past its base sight radius"
    );
}

/// Portugal's PORTA_DO_CERCO_EXTRA_SIGHT (+1 sight, CLASS_ALL_UNITS) arrives
/// from data/modifiers.json for every unit type, while Rome stays at base.
#[test]
fn portugal_porta_do_cerco_grants_sight_to_every_unit() {
    let mut game = Game::new_full(2, 26, 16, 86_111, 100, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "warrior")
        .unwrap();
    game.players[0].civ = "Rome".to_string();
    let rome_settler = game.unit_sight(settler);
    let rome_warrior = game.unit_sight(warrior);

    game.players[0].civ = "Portugal".to_string();
    assert_eq!(game.unit_sight(settler), rome_settler + 1);
    assert_eq!(game.unit_sight(warrior), rome_warrior + 1);
}

/// What a seat's bundles add to its units' sight is read from a table by the
/// kind of unit. It has to be what the bundles' own requirements say of the
/// unit itself, for every kind, ashore and embarked, whole and wounded.
#[test]
fn a_seats_sight_by_kind_is_what_its_bundles_say_of_each_unit() {
    let mut game = Game::new_full(2, 26, 16, 86_113, 100, 0, false);
    let files = Rules::shipped_values_with(json!({
        "lookout_wounded": {
            "collection": "player_units", "effects": {"sight": 4},
            "requirements": {"any": [{"unit_wounded": true}, {"unit_tag": "class_recon"}]}
        },
        "lookout_not_naval": {
            "collection": "player_units", "effects": {"sight": 8},
            "requirements": {"none": [{"unit_domain": "sea"}, {"unit_kind": "settler"}]}
        },
        "lookout_of_the_dark": {
            "collection": "player_units", "effects": {"sight": 16},
            "requirements": {"all": [{"age": "dark"}, {"unit_embarked": false}]}
        },
        "lookout_of_the_seat": {"effects": {"sight": 32}}
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
    let uid = game.player_unit_ids(0)[0];
    let mut unit = game.units[&uid].clone();
    let kinds: Vec<Name> = game.rules.units.keys().copied().collect();
    let mut seen = BTreeSet::new();
    let mut check = |game: &Game, told: &str| {
        let seat = game.seat_sight(0).expect("bundles that speak of sight");
        for &kind in &kinds {
            let mut stands = BTreeSet::new();
            for (embarked, hp) in [(false, 100), (false, 60), (true, 100), (true, 60)] {
                unit.kind = kind;
                unit.hp = hp;
                unit.host_embarked = Some((unit.pos, embarked));
                let bonus = game.unit_sight_from_seat(&seat, &unit);
                assert_eq!(
                    bonus,
                    game.unit_modifier_effect(&unit, "sight") as i32,
                    "{told}: {kind} embarked {embarked} hp {hp}"
                );
                stands.insert(bonus);
            }
            if seat.is_settled_for(kind) {
                assert_eq!(stands.len(), 1, "{told}: {kind} is not settled");
            }
            seen.extend(stands);
        }
        kinds
            .iter()
            .filter(|&&kind| !seat.is_settled_for(kind))
            .count()
    };
    game.players[0].civ = "Portugal".to_string();
    assert_eq!(check(&game, "Portugal"), 0, "every unit, whatever it does");
    game.players[0].civ = "Phoenicia".to_string();
    assert_eq!(
        check(&game, "Phoenicia"),
        1,
        "the Settler alone is looked at"
    );
    for bundle in [
        "lookout_wounded",
        "lookout_not_naval",
        "lookout_of_the_dark",
        "lookout_of_the_seat",
    ] {
        game.attach_modifier_to_player(0, bundle).unwrap();
        check(&game, bundle);
    }
    game.players[0].age = "dark".to_string();
    assert_eq!(check(&game, "a Dark Age"), kinds.len());
    assert!(seen.contains(&28) && seen.contains(&0), "{seen:?}");
}

/// Runtime player_units modifiers evaluate unit_wounded dynamically and clear
/// vision caches on attach/detach.
#[test]
fn runtime_unit_wounded_sight_modifier_tracks_health_and_cache() {
    let mut game = Game::new_full(2, 26, 16, 86_112, 100, 0, false);
    let files = Rules::shipped_values_with(json!({
        "wounded_lookout": {
            "collection": "player_units",
            "effects": {"sight": 2},
            "requirements": {"all": [{"unit_wounded": true}]}
        }
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();

    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "warrior")
        .unwrap();
    let base = game.unit_sight(warrior);
    game.attach_modifier_to_player(0, "wounded_lookout")
        .unwrap();
    assert_eq!(game.unit_sight(warrior), base);

    game.units.get_mut(&warrior).unwrap().hp = 60;
    assert_eq!(game.unit_sight(warrior), base + 2);

    game.detach_modifier_from_player(0, "wounded_lookout");
    assert_eq!(game.unit_sight(warrior), base);
}

/// Imported Rock Band district and improvement selectors power venues, unique
/// replacements (without double-counting), and performance level bonuses.
#[test]
fn rock_band_district_and_improvement_selectors_drive_venues_and_levels() {
    let (mut game, host_city) = game_with_city(86_113);
    // Give player 1 the city so player 0's Rock Band can play foreign venues.
    let city_pos = game.cities[&host_city].pos;
    game.cities.get_mut(&host_city).unwrap().owner = 1;
    let plots: Vec<Pos> = game.cities[&host_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|&pos| pos != city_pos)
        .collect();
    assert!(plots.len() >= 4, "need owned tiles for test venues");

    let band_id = game.spawn_unit("rock_band", 0, city_pos);
    let mut band = game.units[&band_id].clone();

    // Arena Rock on a Hippodrome (unique Entertainment Complex replacement):
    // +2 levels (never 2 + 2 = 4!).
    let hippo_pos = plots[0];
    game.map.tiles.get_mut(&hippo_pos).unwrap().district = Some(crate::name!("hippodrome"));
    game.map.tiles.get_mut(&hippo_pos).unwrap().improvement = None;
    game.map.tiles.get_mut(&hippo_pos).unwrap().pillaged = false;
    game.cities
        .get_mut(&host_city)
        .unwrap()
        .districts
        .insert(crate::name!("hippodrome"), hippo_pos);
    game.cities
        .get_mut(&host_city)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    band.promotions = BTreeSet::from([crate::name!("arena_rock")]);
    let (tourism, levels, _) = game
        .rock_concert_venue_details(0, Some(&band), hippo_pos)
        .expect("hippodrome with arena is a venue");
    assert!(tourism > 0.0);
    assert_eq!(
        levels, 2,
        "unique district must not double-count base family"
    );

    // Space Rock on a Seowon (unique Campus replacement, no buildings):
    // unlocked by tourism_bomb_district = 500 with level bonus 1.
    let seowon_pos = plots[1];
    game.map.tiles.get_mut(&seowon_pos).unwrap().district = Some(crate::name!("seowon"));
    game.map.tiles.get_mut(&seowon_pos).unwrap().improvement = None;
    game.map.tiles.get_mut(&seowon_pos).unwrap().pillaged = false;
    band.promotions = BTreeSet::from([crate::name!("space_rock")]);
    let (tourism, levels, _) = game
        .rock_concert_venue_details(0, Some(&band), seowon_pos)
        .expect("space_rock unlocks seowon");
    assert_eq!(tourism, 500.0);
    assert_eq!(levels, 1);

    // Surf Rock on a Seaside Resort (improvement selector): +500 bomb, +1 level.
    let resort_pos = plots[2];
    game.map.tiles.get_mut(&resort_pos).unwrap().district = None;
    game.map.tiles.get_mut(&resort_pos).unwrap().wonder = None;
    game.map.tiles.get_mut(&resort_pos).unwrap().improvement = Some(crate::name!("seaside_resort"));
    game.map.tiles.get_mut(&resort_pos).unwrap().pillaged = false;
    band.promotions = BTreeSet::from([crate::name!("surf_band")]);
    let (tourism, levels, _) = game
        .rock_concert_venue_details(0, Some(&band), resort_pos)
        .expect("surf_band unlocks seaside_resort");
    assert_eq!(tourism, 500.0);
    assert_eq!(levels, 1);

    // Album Cover Art on a World Wonder: DISTRICT_WONDER -> "wonder" (+1 level).
    let wonder_pos = plots[3];
    game.map.tiles.get_mut(&wonder_pos).unwrap().wonder = Some(crate::name!("pyramids"));
    band.promotions = BTreeSet::from([crate::name!("album_cover_art")]);
    let (tourism, levels, _) = game
        .rock_concert_venue_details(0, Some(&band), wonder_pos)
        .expect("world wonder is a venue");
    assert_eq!(tourism, 1_000.0);
    assert_eq!(levels, 1);
}

/// `Building_TourismBombs_XP2`, whole. Museums, Zoos, Aquariums and Thermal
/// Baths have no row: a band there plays for the Amphitheater, Arena or Ferris
/// Wheel they stand on. Each was worth 500 here until 2026-12-24.
#[test]
fn only_the_shipped_thirteen_buildings_are_concert_venues() {
    let rules = crate::rules::Rules::embedded();
    let venues: BTreeMap<&str, f64> = rules
        .buildings
        .iter()
        .filter_map(|(name, spec)| {
            Some((name.as_str(), *spec.effects.get("rock_concert_tourism")?))
        })
        .collect();
    let shipped = BTreeMap::from([
        ("amphitheater", 250.0),
        ("aquatics_center", 750.0),
        ("arena", 250.0),
        ("broadcast_center", 750.0),
        ("ferris_wheel", 250.0),
        ("film_studio", 750.0),
        ("madrasa", 500.0),
        ("marae", 250.0),
        ("navigation_school", 500.0),
        ("shipyard", 500.0),
        ("stadium", 750.0),
        ("tlachtli", 250.0),
        ("university", 500.0),
    ]);
    assert_eq!(venues, shipped);
}

/// GRANT_SPY rows on Computers, the four spy civics, Intelligence Agency, and
/// France's Castles-gated Flying Squadron all land in spy_capacity.
#[test]
fn grant_spy_rows_and_france_castles_capacity_flow_from_modifiers() {
    let (mut game, city) = game_with_city(86_114);
    game.players[0].civ = "France".to_string();
    assert_eq!(game.spy_capacity(0), 0);

    // France gains +1 Spy capacity when researching Castles (Flying Squadron).
    game.players[0].techs.insert(crate::name!("castles"));
    assert_eq!(game.spy_capacity(0), 1);

    // Rome with Castles gets 0.
    game.players[0].civ = "Rome".to_string();
    assert_eq!(game.spy_capacity(0), 0);

    // Tree and building GRANT_SPY bundles stack cleanly.
    game.players[0].techs.insert(crate::name!("computers"));
    assert_eq!(game.spy_capacity(0), 1);
    for (idx, civic) in ["diplomatic_service", "nationalism", "ideology", "cold_war"]
        .into_iter()
        .enumerate()
    {
        game.players[0].civics.insert(Name::new(civic));
        assert_eq!(game.spy_capacity(0), 2 + idx as i64, "{civic}");
    }
    install_test_district(&mut game, city, "government_plaza");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("intelligence_agency"));
    assert_eq!(game.spy_capacity(0), 6);
}

/// Completing Near Future Governance or Future Civic awards exactly 1 Governor
/// title per completion, without double-counting civics.json and tree_effects.json.
#[test]
fn near_future_governance_and_future_civic_do_not_double_award_governor_titles() {
    let (mut game, _) = game_with_city(86_115);
    assert_eq!(game.governor_titles(0), 0);

    let first = game.players[0]
        .civics
        .insert(crate::name!("near_future_governance"));
    game.apply_tree_completion(0, false, "near_future_governance", first);
    assert_eq!(game.governor_titles(0), 1);

    let first_fc = game.players[0].civics.insert(crate::name!("future_civic"));
    game.apply_tree_completion(0, false, "future_civic", first_fc);
    assert_eq!(game.governor_titles(0), 2);

    // Second (repeat) completion of Future Civic adds one more title.
    let second_fc = game.players[0].civics.insert(crate::name!("future_civic"));
    assert!(!second_fc);
    game.apply_tree_completion(0, false, "future_civic", second_fc);
    assert_eq!(game.governor_titles(0), 3);
}

/// All four GDR GRANT_PROMOTION technology upgrades (`advanced_ai`,
/// `advanced_power_cells`, `cybernetics`, `smart_materials`) evaluate their
/// imported `UNIT_TAG_MATCHES(class_giant_death_robot)` requirements dynamically
/// from `data/modifiers.json`, both via tech unlocks and runtime attachments.
#[test]
fn grant_promotion_gdr_upgrades_respect_unit_tag_and_drive_runtime_consumers() {
    let (mut game, city) = game_with_city(86_116);
    let pos = game.cities[&city].pos;
    let gdr = game.spawn_unit("giant_death_robot", 0, pos);
    let armor = game.spawn_unit("modern_armor", 0, pos);

    // Before unlocking techs or attaching bundles, no GDR upgrade is active.
    assert!(!game.unit_modifier_grants_promotion(&game.units[&gdr], "gdr_aa_defense"));
    assert!(!game.unit_modifier_grants_promotion(&game.units[&gdr], "gdr_armor_upgrade"));
    assert!(!game.unit_modifier_grants_promotion(&game.units[&gdr], "gdr_bonus_movement"));
    assert!(!game.unit_modifier_grants_promotion(&game.units[&gdr], "gdr_siege_laser"));

    let base_moves = game.unit_max_moves(gdr);
    let base_aa = game.unit_anti_air_strength(&game.units[&gdr]);
    let base_def = game.unit_strength(&game.units[&gdr], true);
    let armor_moves = game.unit_max_moves(armor);
    let armor_def = game.unit_strength(&game.units[&armor], true);

    // Runtime attachment of `gdr_bonus_movement_upgrade` boosts GDR by +3 moves
    // and refuses Modern Armor via `UNIT_TAG_MATCHES(class_giant_death_robot)`.
    game.attach_modifier_to_player(0, "gdr_bonus_movement_upgrade")
        .unwrap();
    assert!(game.unit_modifier_grants_promotion(&game.units[&gdr], "gdr_bonus_movement"));
    assert!(!game.unit_modifier_grants_promotion(&game.units[&armor], "gdr_bonus_movement"));
    assert_eq!(game.unit_max_moves(gdr), base_moves + 3.0);
    assert_eq!(game.unit_max_moves(armor), armor_moves);
    game.detach_modifier_from_player(0, "gdr_bonus_movement_upgrade");
    assert_eq!(game.unit_max_moves(gdr), base_moves);

    // Unlocking the four shipped technologies activates all four GDR promotions
    // exclusively for CLASS_GIANT_DEATH_ROBOT.
    for tech in [
        "robotics",
        "advanced_ai",
        "advanced_power_cells",
        "cybernetics",
        "smart_materials",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    assert_eq!(game.unit_max_moves(gdr), base_moves + 3.0);
    assert_eq!(
        game.unit_anti_air_strength(&game.units[&gdr]),
        base_aa + 40.0
    );
    assert_eq!(game.unit_strength(&game.units[&gdr], true), base_def + 10.0);
    assert_eq!(game.gdr_siege_bonus(&game.units[&gdr]), 30.0);
    assert!(game.gdr_full_wall_damage(&game.units[&gdr]));

    // Modern Armor never receives any GDR promotion.
    assert_eq!(game.unit_max_moves(armor), armor_moves);
    assert_eq!(game.unit_strength(&game.units[&armor], true), armor_def);
    assert_eq!(game.gdr_siege_bonus(&game.units[&armor]), 0.0);
    assert!(!game.gdr_full_wall_damage(&game.units[&armor]));
}

/// Mont St. Michel's `mont_st_michel_grant_martyr` (`GRANT_PROMOTION`) grants
/// `martyr` to both existing and newly created Apostles via `PROMOTION_CLASS_APOSTLE`
/// matching, and never to Missionaries or Warriors.
#[test]
fn mont_st_michel_grant_martyr_applies_to_existing_and_new_apostles_only() {
    let (mut game, city) = game_with_city(86_117);
    let pos = game.cities[&city].pos;
    let existing_apostle = game.spawn_unit("apostle", 0, pos);
    let missionary = game.spawn_unit("missionary", 0, pos);
    let warrior = game.spawn_unit("warrior", 0, pos);
    assert!(!game.units[&existing_apostle]
        .promotions
        .contains(&crate::name!("martyr")));

    let spec = game.rules.wonders["mont_st_michel"].clone();
    assert!(game.wonder_grants_promotion(&spec, "martyr"));
    assert!(!game.wonder_grants_promotion(&spec, "debater"));

    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("mont_st_michel"), pos);
    game.apply_wonder_completion_effects(0, city, "mont_st_michel", pos, &spec);

    // Existing Apostle receives Martyr on completion; Missionary & Warrior do not.
    assert!(game.units[&existing_apostle]
        .promotions
        .contains(&crate::name!("martyr")));
    assert!(!game.units[&missionary]
        .promotions
        .contains(&crate::name!("martyr")));
    assert!(!game.units[&warrior]
        .promotions
        .contains(&crate::name!("martyr")));

    // Newly spawned Apostles also receive Martyr from the imported modifier.
    let new_apostle = game.spawn_unit("apostle", 0, pos);
    assert!(game.units[&new_apostle]
        .promotions
        .contains(&crate::name!("martyr")));
}

/// `ADJUST_UNIT_IGNORE_TERRAIN_COST` (6 imported bundles across promotions &
/// innate unit abilities) drives Hills, Woods/Rainforest, and ALL terrain costs.
#[test]
fn ignore_terrain_cost_modifiers_apply_to_promotions_and_innate_units() {
    let mut game = Game::new_full(2, 20, 14, 86_118, 100, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.road = 0;
        tile.district = None;
        tile.wonder = None;
    }
    let origin = *game
        .map
        .tiles
        .keys()
        .find(|pos| game.nbrs(**pos).len() >= 3)
        .unwrap();
    let nbrs = game.nbrs(origin);
    let hill = nbrs[0];
    let woods = nbrs[1];
    let wooded_hill = nbrs[2];
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    game.map.tiles.get_mut(&woods).unwrap().feature = Some(crate::name!("forest"));
    game.map.tiles.get_mut(&wooded_hill).unwrap().hills = true;
    game.map.tiles.get_mut(&wooded_hill).unwrap().feature = Some(crate::name!("jungle"));

    let warrior = game.spawn_unit("warrior", 0, origin);
    assert_eq!(game.unit_step_cost(warrior, origin, hill), 2.0);
    assert_eq!(game.unit_step_cost(warrior, origin, woods), 2.0);
    assert_eq!(game.unit_step_cost(warrior, origin, wooded_hill), 3.0);

    // Alpine -> hills cost 1; Ranger -> forest/jungle cost 1.
    let scout = game.spawn_unit("scout", 0, origin);
    game.units
        .get_mut(&scout)
        .unwrap()
        .promotions
        .insert(crate::name!("alpine"));
    assert_eq!(game.unit_step_cost(scout, origin, hill), 1.0);
    assert_eq!(game.unit_step_cost(scout, origin, woods), 2.0);
    game.units
        .get_mut(&scout)
        .unwrap()
        .promotions
        .insert(crate::name!("ranger"));
    assert_eq!(game.unit_step_cost(scout, origin, woods), 1.0);

    // Innate unit abilities imported via TypeTags + UnitAbilities.Inactive=false.
    let oromo = game.spawn_unit("oromo_cavalry", 0, origin);
    let khevsureti = game.spawn_unit("khevsureti", 0, origin);
    let ngao = game.spawn_unit("kongo_shield_bearer", 0, origin);
    let heli = game.spawn_unit("helicopter", 0, origin);
    assert_eq!(game.unit_step_cost(oromo, origin, hill), 1.0);
    assert_eq!(game.unit_step_cost(khevsureti, origin, hill), 1.0);
    assert_eq!(game.unit_step_cost(ngao, origin, woods), 1.0);
    assert_eq!(game.unit_step_cost(heli, origin, wooded_hill), 1.0);
}

/// All five `ADJUST_UNIT_IGNORE_SHORES` rows (Amphibious promotion, England's
/// Redcoat, Norway's Knarr, Phoenicia's Mediterranean Colonies Settlers, and
/// Indonesia's Gitarja religious units) flow from `data/modifiers.json`.
#[test]
fn ignore_shores_modifiers_apply_to_amphibious_redcoat_norway_phoenicia_and_indonesia() {
    let mut game = Game::new_full(2, 20, 14, 86_119, 100, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.road = 0;
        tile.district = None;
        tile.wonder = None;
    }
    let land = *game
        .map
        .tiles
        .keys()
        .find(|pos| !game.nbrs(**pos).is_empty())
        .unwrap();
    let coast = game.nbrs(land)[0];
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    game.players[0].civ = "Rome".to_string();

    // Baseline: Line Infantry pays 1 (terrain) + 2 (embark surcharge) = 3.0.
    let line = game.spawn_unit("line_infantry", 0, land);
    assert_eq!(game.unit_step_cost(line, land, coast), 3.0);
    assert!(!game.unit_ignores_embark_disembark_cost(&game.units[&line]));

    // Amphibious promotion waives shore cost.
    game.units
        .get_mut(&line)
        .unwrap()
        .promotions
        .insert(crate::name!("amphibious"));
    assert_eq!(game.unit_step_cost(line, land, coast), 1.0);
    assert!(game.unit_ignores_embark_disembark_cost(&game.units[&line]));

    // Redcoat innate `redcoat_disembark` waives shore cost.
    let redcoat = game.spawn_unit("redcoat", 0, land);
    assert_eq!(game.unit_step_cost(redcoat, land, coast), 1.0);
    assert!(game.unit_ignores_embark_disembark_cost(&game.units[&redcoat]));

    // Phoenicia: Settler waives shore cost (`class_settler`), Warrior still pays 3.0.
    game.players[0].civ = "Phoenicia".to_string();
    let settler = game.spawn_unit("settler", 0, land);
    let warrior = game.spawn_unit("warrior", 0, land);
    assert_eq!(game.unit_step_cost(settler, land, coast), 1.0);
    assert!(game.unit_ignores_embark_disembark_cost(&game.units[&settler]));
    assert_eq!(game.unit_step_cost(warrior, land, coast), 3.0);
    assert!(!game.unit_ignores_embark_disembark_cost(&game.units[&warrior]));

    // Indonesia (Gitarja): Missionary & Apostle waive shore cost (`class_religious_all`),
    // Warrior still pays 3.0.
    game.players[0].civ = "Indonesia".to_string();
    let missionary = game.spawn_unit("missionary", 0, land);
    let apostle = game.spawn_unit("apostle", 0, land);
    assert_eq!(game.unit_step_cost(missionary, land, coast), 1.0);
    assert_eq!(game.unit_step_cost(apostle, land, coast), 1.0);
    assert_eq!(game.unit_step_cost(warrior, land, coast), 3.0);

    // Norway (Knarr): Warrior, Settler, and Battering Ram all waive shore cost.
    game.players[0].civ = "Norway".to_string();
    let ram = game.spawn_unit("battering_ram", 0, land);
    assert_eq!(game.unit_step_cost(warrior, land, coast), 1.0);
    assert_eq!(game.unit_step_cost(settler, land, coast), 1.0);
    assert_eq!(game.unit_step_cost(ram, land, coast), 1.0);
}

/// `ADJUST_UNIT_IGNORE_RIVERS` (`amphibious_bonus_ignore_rivers` on Amphibious,
/// `mod_ignore_crossing_rivers_cost` on Helicopter, and runtime `ignore_rivers`
/// attachments) waives both river-crossing movement cost and melee river penalty.
#[test]
fn ignore_rivers_modifiers_waive_movement_and_combat_river_penalties() {
    let mut game = Game::new_full(2, 20, 14, 86_120, 100, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.road = 0;
        tile.district = None;
        tile.wonder = None;
    }
    let from = *game
        .map
        .tiles
        .keys()
        .find(|pos| !game.nbrs(**pos).is_empty())
        .unwrap();
    let to = game.nbrs(from)[0];
    let dir_fwd = game.map.direction_to(from, to).unwrap();
    let dir_rev = game.map.direction_to(to, from).unwrap();
    game.map.tiles.get_mut(&from).unwrap().river_edges[dir_fwd] = true;
    game.map.tiles.get_mut(&to).unwrap().river_edges[dir_rev] = true;
    assert!(game.crosses_river(from, to));

    // Plain Swordsman pays the river crossing cost and faces +5 river defense.
    let swordsman = game.spawn_unit("swordsman", 0, from);
    let defender = game.spawn_unit("swordsman", 1, to);
    assert!(game.unit_step_cost(swordsman, from, to) > 1.0);
    let (_, def_with_river) = game.melee_exchange_strengths(swordsman, defender).unwrap();

    // Helicopter inherits `mod_ignore_crossing_rivers_cost` from data/modifiers.json
    // and crosses the river for flat 1.0 MP (without hardcoded unit flags).
    let heli = game.spawn_unit("helicopter", 0, from);
    assert_eq!(game.unit_step_cost(heli, from, to), 1.0);

    // Runtime `ignore_rivers` bundle (without `amphibious`) waives BOTH the
    // river movement cost and the +5 melee river combat defense penalty.
    let files = Rules::shipped_values_with(json!({
        "runtime_river_waiver": {
            "collection": "player_units",
            "effects": {"ignore_rivers": 1},
            "requirements": {"all": [{"unit_kind": "swordsman"}]}
        }
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
    game.attach_modifier_to_player(0, "runtime_river_waiver")
        .unwrap();
    assert_eq!(game.unit_step_cost(swordsman, from, to), 1.0);
    let (_, def_waived) = game.melee_exchange_strengths(swordsman, defender).unwrap();
    assert!(
        (def_with_river - def_waived - 5.0).abs() < 1e-6,
        "runtime ignore_rivers must waive +5 river defense: {def_with_river} vs {def_waived}"
    );
    game.detach_modifier_from_player(0, "runtime_river_waiver");

    // Amphibious promotion carries `amphibious_bonus_ignore_rivers` from catalog.
    game.units
        .get_mut(&swordsman)
        .unwrap()
        .promotions
        .insert(crate::name!("amphibious"));
    assert_eq!(game.unit_step_cost(swordsman, from, to), 1.0);
    let (_, def_amphib) = game.melee_exchange_strengths(swordsman, defender).unwrap();
    assert!((def_with_river - def_amphib - 5.0).abs() < 1e-6);
}

/// All six imported `ADJUST_UNIT_POST_COMBAT_YIELD` bundles fire accurately in
/// combat resolution with exact game-speed scaling and zero double-counting:
/// Mandekalu Cavalry (100% Gold), Rough Rider (50% Culture on home continent),
/// Boarding (100% Gold vs sea only), Nihang Trehsool Mukh (50% Faith), Native
/// Conquest (50% Gold vs earlier-era units), and Georgia/Tamar (50% Faith).
#[test]
fn post_combat_yield_modifiers_award_from_catalog_without_double_counting() {
    let (mut game, cap) = game_with_city(86_121);
    let home_pos = game.cities[&cap].pos;
    let home_cont = game.map.tiles[&home_pos].continent;
    let found_abroad = game
        .map
        .tiles
        .iter()
        .find(|(_, tile)| {
            tile.continent != home_cont && tile.terrain != "coast" && tile.terrain != "ocean"
        })
        .map(|(&pos, _)| pos);
    let abroad_pos = match found_abroad {
        Some(pos) => pos,
        None => {
            let p = game.nbrs(home_pos)[0];
            game.map.tiles.get_mut(&p).unwrap().continent =
                Some(home_cont.unwrap_or(0).wrapping_add(1));
            p
        }
    };

    let victim_land_id = game.spawn_unit("warrior", 1, home_pos);
    let victim_land = game.units[&victim_land_id].clone();
    let victim_abroad_id = game.spawn_unit("warrior", 1, abroad_pos);
    let victim_abroad = game.units[&victim_abroad_id].clone();
    let victim_sea_id = game.spawn_unit("galley", 1, home_pos);
    let victim_sea = game.units[&victim_sea_id].clone();

    let land_str = game.strength_a_kill_pays_on(&victim_land);
    let sea_str = game.strength_a_kill_pays_on(&victim_sea);

    // 1. Mandekalu Cavalry: 100% of defeated CS as Gold (exact once, not 200%).
    game.players[0].civ = "Mali".to_string();
    let mandekalu_id = game.spawn_unit("mandekalu_cavalry", 0, home_pos);
    let mandekalu = game.units[&mandekalu_id].clone();
    let g0 = game.players[0].gold;
    game.kill_rewards(&mandekalu, &victim_land);
    assert_eq!(game.players[0].gold - g0, game.one_time_yield(land_str));

    // 2. Rough Rider: 50% Culture on home continent, 0 abroad.
    game.players[0].civ = "America".to_string();
    let rr_id = game.spawn_unit("rough_rider", 0, home_pos);
    let rr = game.units[&rr_id].clone();
    let c0 = game.players[0].civic_overflow;
    game.kill_rewards(&rr, &victim_land);
    assert_eq!(
        game.players[0].civic_overflow - c0,
        game.one_time_yield(land_str * 0.5)
    );
    let c1 = game.players[0].civic_overflow;
    game.kill_rewards(&rr, &victim_abroad);
    assert_eq!(game.players[0].civic_overflow, c1);

    // 3. Boarding promotion: 100% Gold vs DOMAIN_SEA only, 0 vs land.
    let sub_id = game.spawn_unit("privateer", 0, home_pos);
    game.units
        .get_mut(&sub_id)
        .unwrap()
        .promotions
        .insert(crate::name!("boarding"));
    let sub = game.units[&sub_id].clone();
    let g1 = game.players[0].gold;
    game.kill_rewards(&sub, &victim_sea);
    assert_eq!(game.players[0].gold - g1, game.one_time_yield(sea_str));
    let g2 = game.players[0].gold;
    game.kill_rewards(&sub, &victim_land);
    assert_eq!(game.players[0].gold, g2);

    // 4. Nihang Trehsool Mukh: 50% Faith.
    let nihang_id = game.spawn_unit("nihang", 0, home_pos);
    game.units
        .get_mut(&nihang_id)
        .unwrap()
        .promotions
        .insert(crate::name!("trehsool_mukh"));
    let nihang = game.units[&nihang_id].clone();
    let f0 = game.players[0].faith;
    game.kill_rewards(&nihang, &victim_land);
    assert_eq!(
        game.players[0].faith - f0,
        game.one_time_yield(land_str * 0.5)
    );

    // 5. Native Conquest policy: 50% Gold when attacker's era > defeated unit's era.
    game.players[0].civ = "Rome".to_string();
    game.players[0]
        .policies
        .insert(crate::name!("native_conquest"));
    game.players[0].techs.insert(crate::name!("iron_working")); // Classical (> Ancient warrior)
    let knight_id = game.spawn_unit("knight", 0, home_pos);
    let knight = game.units[&knight_id].clone();
    let g3 = game.players[0].gold;
    game.kill_rewards(&knight, &victim_land);
    assert_eq!(
        game.players[0].gold - g3,
        game.one_time_yield(land_str * 0.5)
    );
    game.players[0]
        .policies
        .remove(&crate::name!("native_conquest"));

    // 6. Georgia / Tamar (`trait_leader_faith_kills`): exact 50% Faith, not 100%.
    game.players[0].civ = "Georgia".to_string();
    let f1 = game.players[0].faith;
    game.kill_rewards(&knight, &victim_land);
    assert_eq!(
        game.players[0].faith - f1,
        game.one_time_yield(land_str * 0.5)
    );
}

/// Matterhorn (`ABILITY_ALPINE_TRAINING`) and Mount Everest (`ABILITY_ALTITUDE_TRAINING`)
/// flow from `GameModifiers` -> `data/features.json` `contextual_modifiers` ->
/// `data/modifiers.json`: stepping adjacent grants the persistent ability to the
/// exact `TypeTags` classes, persists after moving away, waives hill movement cost,
/// and applies Matterhorn's +3 hill combat strength from `alpine_training_combat_hills`.
#[test]
fn matterhorn_and_everest_catalog_modifiers_grant_persistent_training() {
    let mut game = Game::new_full(2, 24, 16, 86_122, 100, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.road = 0;
        tile.district = None;
        tile.wonder = None;
    }
    let matterhorn = (6, 6);
    let everest = (16, 6);
    game.map.tiles.get_mut(&matterhorn).unwrap().feature = Some(crate::name!("matterhorn"));
    game.map.tiles.get_mut(&everest).unwrap().feature = Some(crate::name!("mount_everest"));
    let far_flat = (11, 11);
    let far_hill = game.nbrs(far_flat)[0];
    game.map.tiles.get_mut(&far_hill).unwrap().hills = true;

    let warrior = game.spawn_unit("warrior", 0, far_flat);
    let missionary = game.spawn_unit("missionary", 0, far_flat);
    assert_eq!(game.unit_step_cost(warrior, far_flat, far_hill), 2.0);
    assert_eq!(game.unit_step_cost(missionary, far_flat, far_hill), 2.0);
    assert_eq!(
        game.wonder_ground_strength(&game.units[&warrior], far_hill),
        0.0
    );

    // Step Warrior & Missionary beside Matterhorn, then move back far away.
    let beside_m = game.nbrs(matterhorn)[0];
    game.relocate(warrior, beside_m);
    game.relocate(warrior, far_flat);
    game.relocate(missionary, beside_m);
    game.relocate(missionary, far_flat);

    // Warrior persists ABILITY_ALPINE_TRAINING: 1 MP on Hills + +3 CS on Hills, 0 on flat.
    assert_eq!(game.unit_step_cost(warrior, far_flat, far_hill), 1.0);
    assert_eq!(
        game.wonder_ground_strength(&game.units[&warrior], far_hill),
        3.0
    );
    assert_eq!(
        game.wonder_ground_strength(&game.units[&warrior], far_flat),
        0.0
    );
    // Missionary is not in ABILITY_ALPINE_TRAINING's TypeTags: unaffected by Matterhorn.
    assert_eq!(game.unit_step_cost(missionary, far_flat, far_hill), 2.0);

    // Step Missionary beside Mount Everest, then move far away -> persists ABILITY_ALTITUDE_TRAINING.
    let beside_e = game.nbrs(everest)[0];
    game.relocate(missionary, beside_e);
    game.relocate(missionary, far_flat);
    assert_eq!(game.unit_step_cost(missionary, far_flat, far_hill), 1.0);
    assert_eq!(
        game.wonder_ground_strength(&game.units[&missionary], far_hill),
        0.0
    );
}
