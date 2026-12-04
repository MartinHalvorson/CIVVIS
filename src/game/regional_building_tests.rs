use super::*;

// The original loop is retained as an independent oracle for query reordering.
fn original_regional_effects(game: &Game, city: &City) -> (Yields, f64) {
    let mut groups: BTreeMap<&str, (Yields, f64)> = BTreeMap::new();
    let integrate_industry =
        game.governor_effect(city.owner, city.id, crate::name!("regional_industry_all")) > 0.0;
    let mexico_city_regional_range = game.grants_city_state_unique_bonus(city.owner, "Mexico City");
    for source in game
        .cities
        .values()
        .filter(|source| source.owner == city.owner)
    {
        for building in &source.buildings {
            if source.pillaged_buildings.contains(building)
                || !game.building_district_is_active(source, building)
            {
                continue;
            }
            let spec = &game.rules.buildings[building];
            let origin = spec
                .district
                .and_then(|district| game.city_district_family_position(source, district))
                .unwrap_or(source.pos);
            let regional_range = spec.regional_range
                + if mexico_city_regional_range
                    && spec.district.is_some_and(|district| {
                        game.district_is_family(district, crate::name!("industrial_zone"))
                            || game
                                .district_is_family(district, crate::name!("entertainment_complex"))
                            || game.district_is_family(district, crate::name!("water_park"))
                    })
                {
                    3
                } else {
                    0
                };
            if regional_range <= 0 || game.wdist(origin, city.pos) > regional_range {
                continue;
            }
            let group: &str = if !spec.regional_group.is_empty() {
                spec.regional_group.as_str()
            } else {
                spec.replaces
                    .map_or_else(|| building.as_str(), |name| name.as_str())
            };
            let integrate_this_group = integrate_industry
                && spec.district.is_some_and(|district| {
                    game.district_is_family(district, crate::name!("industrial_zone"))
                });
            let entry = groups.entry(group).or_default();
            let mut source_yields = spec.yields;
            let mut source_amenity = spec.amenity;
            if game.city_is_powered(source) {
                Game::add_powered_building_yields(spec, &mut source_yields);
                source_amenity += spec.effects.get("powered_amenity").copied().unwrap_or(0.0);
            }
            entry.0.food = entry.0.food.max(source_yields.food);
            if integrate_this_group {
                entry.0.production += source_yields.production;
            } else {
                entry.0.production = entry.0.production.max(source_yields.production);
            }
            entry.0.gold = entry.0.gold.max(source_yields.gold);
            entry.0.science = entry.0.science.max(source_yields.science);
            entry.0.culture = entry.0.culture.max(source_yields.culture);
            entry.0.faith = entry.0.faith.max(source_yields.faith);
            entry.1 = entry.1.max(source_amenity);
        }
    }
    groups.values().fold(
        (Yields::default(), 0.0),
        |(mut yields, amenities), (group_yields, group_amenities)| {
            yields.add(*group_yields);
            (yields, amenities + group_amenities)
        },
    )
}

fn board() -> (Game, u32, Pos, Vec<u32>) {
    let mut game = Game::new_full(1, 40, 28, 913_3550, 300, 0, false);
    game.players[0].civ = "Rome".to_string();
    let position = game
        .units
        .values()
        .find(|unit| unit.kind == "settler")
        .unwrap()
        .pos;
    let source = game.found_city_for(0, position, None);
    let district = game.nbrs(position)[0];
    let mut targets = vec![source];
    for distance in [3, 6, 9, 12] {
        let pos = game
            .map
            .tiles
            .iter()
            .find_map(|(pos, tile)| {
                (game.wdist(district, *pos) == distance
                    && tile.owner_city.is_none()
                    && game.rules.is_passable(tile)
                    && !game.rules.is_water(tile))
                .then_some(*pos)
            })
            .expect("fixture has a target at each radius");
        targets.push(game.found_city_for(0, pos, None));
    }
    (game, source, district, targets)
}

#[test]
fn regional_prefilter_matches_all_stock_buildings_and_mexico_city_bonus() {
    let (mut game, source, district, targets) = board();
    let buildings: Vec<Name> = game.rules.buildings.keys().copied().collect();
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Mexico City", true));
    for suzerain in [false, true] {
        game.players[0].envoys = if suzerain { vec![(minor, 3)] } else { vec![] };
        assert_eq!(
            game.grants_city_state_unique_bonus(0, "Mexico City"),
            suzerain
        );
        for &building in &buildings {
            let family = game.rules.buildings[building].district;
            let city = game.cities.get_mut(&source).unwrap();
            city.buildings = vec![building];
            city.districts.clear();
            if let Some(family) = family {
                city.districts.insert(family, district);
            }
            for (pillaged_building, pillaged_district, powered) in [
                (false, false, false),
                (false, false, true),
                (true, false, true),
                (false, true, true),
            ] {
                game.cities.get_mut(&source).unwrap().pillaged_buildings = if pillaged_building {
                    [building].into_iter().collect()
                } else {
                    BTreeSet::new()
                };
                game.map.tiles.get_mut(&district).unwrap().pillaged = pillaged_district;
                game.players[0]
                    .city_power
                    .insert(source, if powered { 1000.0 } else { 0.0 });
                for &target in &targets {
                    let city = &game.cities[&target];
                    assert_eq!(
                        game.regional_building_effects_uncached(city),
                        original_regional_effects(&game, city),
                        "building={building}, target={target}, suzerain={suzerain}, building pillaged={pillaged_building}, district pillaged={pillaged_district}, powered={powered}"
                    );
                }
            }
        }
    }
}

#[test]
fn regional_prefilter_preserves_scope_expiry_after_pillage_and_repair() {
    let (mut game, source, district, targets) = board();
    let city = game.cities.get_mut(&source).unwrap();
    city.buildings = vec![crate::name!("factory")];
    city.districts
        .insert(crate::name!("industrial_zone"), district);
    game.players[0].city_power.insert(source, 1000.0);
    for pillaged in [false, true, false] {
        game.map.tiles.get_mut(&district).unwrap().pillaged = pillaged;
        let expected: Vec<_> = targets
            .iter()
            .map(|cid| original_regional_effects(&game, &game.cities[cid]))
            .collect();
        {
            let _memo = game.query_memo();
            for _ in 0..2 {
                for (&cid, value) in targets.iter().zip(&expected) {
                    assert_eq!(game.regional_building_effects(&game.cities[&cid]), *value);
                }
            }
        }
        assert!(game.query_memo.regional.borrow().is_none());
        assert!(game.query_memo.regional_slots.borrow().is_none());
    }
}

#[test]
fn local_mall_amenities_follow_power_pillage_and_repair() {
    let (mut game, source, district, _) = board();
    let city = game.cities.get_mut(&source).unwrap();
    city.buildings.clear();
    city.districts
        .insert(crate::name!("neighborhood"), district);
    let without_mall = game.city_local_amenities(&game.cities[&source]);
    game.cities
        .get_mut(&source)
        .unwrap()
        .buildings
        .push(crate::name!("shopping_mall"));

    // The mall provides one local Amenity, and another with its one Power.
    // Each state follows a completed query, including repair after pillage.
    for (power, building_pillaged, district_pillaged, bonus) in [
        (0.0, false, false, 1),
        (1.0, false, false, 2),
        (1.0, true, false, 0),
        (1.0, false, false, 2),
        (1.0, false, true, 0),
        (1.0, false, false, 2),
        (0.0, false, false, 1),
    ] {
        game.players[0].city_power.insert(source, power);
        game.cities.get_mut(&source).unwrap().pillaged_buildings = if building_pillaged {
            [crate::name!("shopping_mall")].into_iter().collect()
        } else {
            BTreeSet::new()
        };
        game.map.tiles.get_mut(&district).unwrap().pillaged = district_pillaged;
        let city = &game.cities[&source];
        assert_eq!(game.city_local_amenities(city), without_mall + bonus);
        let _memo = game.query_memo();
        for _ in 0..2 {
            assert_eq!(game.city_local_amenities(city), without_mall + bonus);
        }
    }
}

fn effect_bits((yields, amenities): (Yields, f64)) -> [u64; 7] {
    [
        yields.food.to_bits(),
        yields.production.to_bits(),
        yields.gold.to_bits(),
        yields.science.to_bits(),
        yields.culture.to_bits(),
        yields.faith.to_bits(),
        amenities.to_bits(),
    ]
}

/// Many sources and groups at once. The slots carry what each source sends
/// (its Power read once) and its group's place in text order, so every city
/// in reach of several groups and several sources of one group must still
/// get the original loop's answer, bit for bit: with every power pattern,
/// with and without Mexico City's range, and with Magnus adding up the
/// Industrial Zone's production in one city.
#[test]
fn several_sources_and_groups_sum_as_the_original_loop_did() {
    let (mut game, _, _, targets) = board();
    let regional: Vec<Name> = game
        .rules
        .buildings
        .iter()
        .filter(|(_, spec)| spec.regional_range > 0)
        .map(|(name, _)| *name)
        .collect();
    let groups: BTreeSet<&str> = regional
        .iter()
        .map(|name| {
            let spec = &game.rules.buildings[name];
            if spec.regional_group.is_empty() {
                spec.replaces.unwrap_or(*name).as_str()
            } else {
                spec.regional_group.as_str()
            }
        })
        .collect();
    assert!(groups.len() >= 4, "several regional groups: {groups:?}");
    // Every city has a Factory, so a group has several sources; and three of
    // the other regional buildings in turn, so the cities reach different
    // sets of groups.
    for (at, &cid) in targets.iter().enumerate() {
        let centre = game.cities[&cid].pos;
        let buildings: Vec<Name> = std::iter::once(crate::name!("factory"))
            .chain((0..3).map(|step| regional[(at * 2 + step) % regional.len()]))
            .collect::<BTreeSet<Name>>()
            .into_iter()
            .collect();
        let families: BTreeSet<Name> = buildings
            .iter()
            .filter_map(|name| game.rules.buildings[name].district)
            .collect();
        let near = game.nbrs(centre);
        let city = game.cities.get_mut(&cid).unwrap();
        city.buildings = buildings;
        city.pillaged_buildings.clear();
        city.districts.clear();
        for (family, position) in families.into_iter().zip(near) {
            city.districts.insert(family, position);
        }
    }
    let magnus_city = targets[1];
    game.turn = 10;
    game.players[0].governor_roster.insert(
        "magnus".to_string(),
        GovernorState {
            city: Some(magnus_city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["industrialist", "black_marketeer", "vertical_integration"]
                .iter()
                .map(|promotion| promotion.to_string())
                .collect(),
        },
    );
    game.sync_governor_cities(0);
    assert!(
        game.governor_effect(0, magnus_city, crate::name!("regional_industry_all")) > 0.0,
        "Magnus integrates in the fixture"
    );
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Mexico City", true));

    let mut reached_two_groups = false;
    let mut integrated = false;
    for suzerain in [false, true] {
        game.players[0].envoys = if suzerain { vec![(minor, 3)] } else { vec![] };
        for pattern in 0..4_usize {
            for (at, &cid) in targets.iter().enumerate() {
                let powered = match pattern {
                    0 => false,
                    1 => true,
                    2 => at % 2 == 0,
                    _ => at % 2 == 1,
                };
                game.players[0]
                    .city_power
                    .insert(cid, if powered { 1000.0 } else { 0.0 });
            }
            let expected: Vec<[u64; 7]> = targets
                .iter()
                .map(|cid| effect_bits(original_regional_effects(&game, &game.cities[cid])))
                .collect();
            for (&cid, want) in targets.iter().zip(&expected) {
                let city = &game.cities[&cid];
                assert_eq!(
                    effect_bits(game.regional_building_effects_uncached(city)),
                    *want,
                    "city {cid}, suzerain {suzerain}, power pattern {pattern}"
                );
                let slots = game.regional_slots(0);
                let reached: BTreeSet<u32> = slots
                    .iter()
                    .filter(|slot| game.wdist(slot.origin, city.pos) <= slot.range)
                    .map(|slot| slot.group)
                    .collect();
                reached_two_groups |= reached.len() >= 2;
            }
            {
                let _memo = game.query_memo();
                for _ in 0..2 {
                    for (&cid, want) in targets.iter().zip(&expected) {
                        assert_eq!(
                            effect_bits(game.regional_building_effects(&game.cities[&cid])),
                            *want,
                            "in a scope: city {cid}, suzerain {suzerain}, power pattern {pattern}"
                        );
                    }
                }
            }
            // Without Vertical Integration the Magnus city takes the best
            // Factory instead of adding them up.
            let mut plain = game.clone();
            plain.players[0]
                .governor_roster
                .get_mut("magnus")
                .unwrap()
                .promotions
                .remove("vertical_integration");
            let city = &game.cities[&magnus_city];
            integrated |= original_regional_effects(&plain, &plain.cities[&magnus_city])
                .0
                .production
                < original_regional_effects(&game, city).0.production;
        }
    }
    assert!(reached_two_groups, "some city is reached by several groups");
    assert!(
        integrated,
        "Vertical Integration changes the fixture's answer"
    );
}
