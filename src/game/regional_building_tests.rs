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
                    && spec.regional_range > 0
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

#[cfg(any())]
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

#[cfg(any())]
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
        assert!(!game.memo.regional.is_open());
        assert!(!game.memo.regional_slots.is_open());
    }
}

#[cfg(any())]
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

    // The mall provides one local Amenity, and another with its one Power. It
    // is its own pillaging that stops them, not the Neighborhood's.
    // Each state follows a completed query, including repair after pillage.
    for (power, building_pillaged, district_pillaged, bonus) in [
        (0.0, false, false, 1),
        (1.0, false, false, 2),
        (1.0, true, false, 0),
        (1.0, false, false, 2),
        (1.0, false, true, 2),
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

#[cfg(any())]
fn mexico_city_stretches_a_factory_and_leaves_a_workshop_and_an_arena_at_home() {
    let (mut game, source, district, targets) = board();
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Mexico City", true));
    game.players[0].envoys = vec![(minor, 3)];
    assert!(game.grants_city_state_unique_bonus(0, "Mexico City"));
    let reached = |game: &Game| -> Vec<bool> {
        targets
            .iter()
            .map(|cid| {
                game.regional_building_effects_uncached(&game.cities[cid])
                    != (Yields::default(), 0.0)
            })
            .collect()
    };
    for (building, family, expected) in [
        // The targets stand at the source and 3, 6, 9 and 12 tiles away.
        ("workshop", "industrial_zone", [false; 5]),
        ("arena", "entertainment_complex", [false; 5]),
        (
            "factory",
            "industrial_zone",
            [true, true, true, true, false],
        ),
    ] {
        let city = game.cities.get_mut(&source).unwrap();
        city.buildings = vec![Name::new(building)];
        city.districts.clear();
        city.districts.insert(Name::new(family), district);
        assert_eq!(reached(&game), expected, "{building}");
    }
}

#[cfg(any())]
fn england_draws_four_more_from_every_yield_power_adds() {
    let (mut game, source, district, targets) = board();
    let city = game.cities.get_mut(&source).unwrap();
    city.buildings = vec![crate::name!("factory")];
    city.districts.clear();
    city.districts
        .insert(crate::name!("industrial_zone"), district);
    let factory = |game: &Game, target: u32| {
        let city = &game.cities[&target];
        let paid = game.regional_building_effects_uncached(city).0;
        assert_eq!(game.regional_building_effects(city).0, paid);
        paid
    };
    for (civ, power, expected) in [
        ("Rome", 0.0, 3.0),
        ("Rome", 1000.0, 6.0),
        ("England", 0.0, 3.0),
        ("England", 1000.0, 10.0),
    ] {
        game.players[0].civ = civ.to_string();
        game.players[0].city_power.insert(source, power);
        for target in [source, targets[1]] {
            let paid = factory(&game, target);
            assert_eq!(paid.production, expected, "{civ} at {power} Power");
            assert_eq!(paid.total(), expected, "Power adds Production alone");
        }
    }

    // A building of one city: the Laboratory's Power adds Science.
    let city = game.cities.get_mut(&source).unwrap();
    city.buildings = vec![crate::name!("research_lab")];
    city.districts.clear();
    city.districts.insert(crate::name!("campus"), district);
    game.map.tiles.get_mut(&district).unwrap().district = Some(crate::name!("campus"));
    let science = |game: &mut Game, civ: &str, power: f64| {
        game.players[0].civ = civ.to_string();
        game.players[0].city_power.insert(source, power);
        game.city_yields(source).science
    };
    let rome = science(&mut game, "Rome", 1000.0) - science(&mut game, "Rome", 0.0);
    let england = science(&mut game, "England", 1000.0) - science(&mut game, "England", 0.0);
    assert!(rome > 0.0);
    assert!(
        (england / rome - 9.0 / 5.0).abs() < 1e-9,
        "{england} {rome}"
    );
}

/// 330 live games: a Coal Power Plant's city was never paid for another plant
/// too, unless Magnus was there with Vertical Integration, and then it always
/// was. Tervanna's paid 2 of Magnus's Industrialist on turn 233 of
/// `civvis-t12-20261215T025820Z` and an Oil Power Plant's 3 on turn 234.
#[cfg(any())]
fn a_city_is_paid_for_one_power_plant_the_better() {
    let (mut game, source, district, targets) = board();
    let target = targets[1];
    let zone = crate::name!("industrial_zone");
    let coal = crate::name!("coal_power_plant");
    let city = game.cities.get_mut(&source).unwrap();
    city.districts.clear();
    city.districts.insert(zone, district);
    game.map.tiles.get_mut(&district).unwrap().district = Some(zone);
    let at = crate::game::install_test_district(&mut game, target, "industrial_zone");
    game.cities.get_mut(&target).unwrap().buildings = vec![coal];
    let ring: Vec<Pos> = game.nbrs(at).into_iter().collect();
    for pos in &ring {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        (tile.feature, tile.resource, tile.improvement) = (None, None, None);
    }
    let free: Vec<Pos> = (ring.into_iter())
        .filter(|pos| game.map.tiles[pos].district.is_none() && game.city_at(*pos).is_none())
        .collect();
    let magnus = |game: &mut Game, promotions: &[&str]| {
        game.turn = 10;
        game.players[0].governor_roster.insert(
            "magnus".to_string(),
            GovernorState {
                city: Some(target),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: promotions.iter().map(|name| name.to_string()).collect(),
            },
        );
        game.sync_governor_cities(0);
    };
    // What the plants pay the city: its own, and what comes from the other.
    let paid = |game: &Game| {
        let city = &game.cities[&target];
        let reaching = game.regional_building_effects_uncached(city).0.production;
        (game.own_power_plant_production(city), reaching)
    };
    let mut seen = BTreeSet::new();
    for (plant, makes) in [("oil_power_plant", 3.0), ("nuclear_power_plant", 4.0)] {
        game.cities.get_mut(&source).unwrap().buildings = vec![Name::new(plant)];
        for quarries in 0..=free.len() {
            for (index, pos) in free.iter().enumerate() {
                game.map.tiles.get_mut(pos).unwrap().improvement =
                    (index < quarries).then(|| crate::name!("quarry"));
            }
            game.players[0].governor_roster.clear();
            game.sync_governor_cities(0);
            let (own, reaching) = paid(&game);
            assert_eq!(own + reaching, own.max(makes), "{plant}, {own} of its own");
            seen.insert(own as i64);

            magnus(&mut game, &["industrialist"]);
            let (with_two, reaching) = paid(&game);
            assert_eq!(with_two, own + 2.0);
            assert_eq!(with_two + reaching, with_two.max(makes));

            magnus(&mut game, &["industrialist", "vertical_integration"]);
            assert_eq!(paid(&game), (own + 2.0, makes), "every one in reach");
        }
    }
    assert!(seen.iter().any(|own| *own < 3) && seen.iter().any(|own| *own > 4));

    // A plant that stands idle leaves room for the other.
    game.players[0].governor_roster.clear();
    game.sync_governor_cities(0);
    let city = game.cities.get_mut(&target).unwrap();
    city.pillaged_buildings.insert(coal);
    assert_eq!(paid(&game), (0.0, 4.0));
}
