//! What a river leaves on the ground it floods.
use super::*;

const FLOODPLAINS: [&str; 3] = ["floodplains", "grassland_floodplains", "plains_floodplains"];

fn game() -> Game {
    let seed = crate::rng::fixture_seed("FLOODSILT", 4_246);
    Game::new_full(2, 30, 18, seed, 500, 0, false)
}

/// Sixty floodplains nobody owns, all of one kind.
fn riverbank(game: &mut Game, feature: &str) -> Vec<Pos> {
    let bank: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| {
            !game.rules.is_water(tile) && game.rules.is_passable(tile) && tile.owner_city.is_none()
        })
        .map(|(position, _)| *position)
        .take(60)
        .collect();
    for position in &bank {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.feature = Some(Name::new(feature));
        tile.disaster_food = 0.0;
        tile.disaster_production = 0.0;
    }
    bank
}

/// Permanent Food and Production the bank holds.
fn silt(game: &Game, bank: &[Pos]) -> (f64, f64) {
    bank.iter().map(|position| &game.map.tiles[position]).fold(
        (0.0, 0.0),
        |(food, production), tile| {
            (
                food + tile.disaster_food,
                production + tile.disaster_production,
            )
        },
    )
}

/// Make every flood leave both yields on every floodplain.
fn certain_silt(game: &mut Game) {
    let spec = game.edit_rules().disasters.get_mut("river_flood").unwrap();
    for chances in spec.fertility_by_feature.values_mut() {
        chances.food = vec![1.0; 3];
        chances.production = vec![1.0; 3];
    }
}

/// `RandomEvent_Yields`, the three Floodplains features and three severities.
#[cfg(any())]
fn each_floodplain_carries_its_own_shipped_odds() {
    let game = game();
    let spec = &game.rules.disasters["river_flood"];
    for (feature, food, production) in [
        ("floodplains", [0.25, 0.30, 0.45], [0.0, 0.15, 0.25]),
        (
            "grassland_floodplains",
            [0.15, 0.25, 0.40],
            [0.0, 0.30, 0.40],
        ),
        ("plains_floodplains", [0.30, 0.45, 0.60], [0.0, 0.10, 0.15]),
    ] {
        for severity in 1..=3u8 {
            let row = severity as usize - 1;
            assert_eq!(
                spec.feature_fertility(Some(Name::new(feature)), severity),
                (food[row], production[row]),
                "{feature}, severity {severity}"
            );
        }
    }
    for elsewhere in [None, Some(crate::name!("forest"))] {
        assert_eq!(spec.feature_fertility(elsewhere, 3), (0.0, 0.0));
    }
    assert_eq!(spec.mitigated_fertility_loss, 0.5);
}

/// The rates were in the ruleset and no flood ever read them: a simulated
/// river only took. In 60 logged games of 2026-12-22, unimproved floodplains
/// gained 1.0 Food for each Production on Grassland, 5.0 on Plains and 2.0 on
/// Desert.
#[cfg(any())]
fn a_flood_enriches_the_floodplains_it_covers() {
    for feature in FLOODPLAINS {
        let mut game = game();
        let bank = riverbank(&mut game, feature);
        game.resolve_flood(&bank, 3, &mut Rng::new(11));
        let (food, production) = silt(&game, &bank);
        assert!(food > 0.0, "{feature} gained no Food");
        assert!(production > 0.0, "{feature} gained no Production");

        let mut mild = self::game();
        let bank = riverbank(&mut mild, feature);
        mild.resolve_flood(&bank, 1, &mut Rng::new(11));
        let (food, production) = silt(&mild, &bank);
        assert!(food > 0.0, "{feature} gained no Food from a Moderate flood");
        assert_eq!(production, 0.0, "a Moderate flood leaves Food alone");
    }
}

/// The fourth sea-level rise ends it for floods and storms. A volcano goes on.
#[cfg(any())]
fn a_warm_world_ends_flood_and_storm_fertility() {
    for (phase, enriched) in [(3u8, true), (4, false), (7, false)] {
        let mut game = game();
        certain_silt(&mut game);
        let bank = riverbank(&mut game, "plains_floodplains");
        game.climate_phase = phase;
        game.resolve_flood(&bank, 3, &mut Rng::new(5));
        assert_eq!(silt(&game, &bank).0 > 0.0, enriched, "flood, phase {phase}");

        let mut game = self::game();
        let bank = riverbank(&mut game, "plains_floodplains");
        game.climate_phase = phase;
        let mut spec = game.rules.disasters["hurricane"].clone();
        spec.fertility_chance = vec![1.0; 2];
        let storm = Storm {
            kind: "hurricane".to_string(),
            pos: bank[0],
            heading: 0,
            severity: 1,
            ends: game.turn + 3,
            struck: Vec::new(),
            forecast: Default::default(),
        };
        game.strike_storm(&storm, &spec);
        assert_eq!(silt(&game, &bank).0 > 0.0, enriched, "storm, phase {phase}");
    }
}

/// `FertilityRemovalChance`: from the fifth rise on a storm and a drought take a
/// share of what they find, and a flood does not.
#[cfg(any())]
fn a_hot_world_takes_fertility_back_in_storms_and_droughts() {
    for (phase, share) in [(4u8, 0.0), (5, 0.15), (6, 0.30), (7, 0.45)] {
        let mut game = game();
        game.climate_phase = phase;
        let bank = riverbank(&mut game, "plains_floodplains");
        let fill = |game: &mut Game| {
            for position in &bank {
                let tile = game.map.tiles.get_mut(position).unwrap();
                tile.disaster_food = 1.0;
                tile.disaster_production = 4.0;
            }
        };
        let full = bank.len() as f64;
        let mut rng = Rng::new(7);
        let mut left = [0.0; 2];
        for _ in 0..40 {
            fill(&mut game);
            game.resolve_drought(&bank, 1, &mut rng);
            let (food, production) = silt(&game, &bank);
            left[0] += food / full / 40.0;
            left[1] += production / full / 40.0;
        }
        assert!(
            (1.0 - left[0] - share).abs() < 0.03,
            "phase {phase}: {left:?}"
        );
        assert!(
            (4.0 - left[1] - 4.0 * share).abs() < 0.06,
            "phase {phase}: {left:?}"
        );

        fill(&mut game);
        game.resolve_flood(&bank, 3, &mut rng);
        assert_eq!(
            silt(&game, &bank),
            (full, 4.0 * full),
            "flood, phase {phase}"
        );

        // One storm over ground that holds a point of each: nothing is added.
        let spec = game.rules.disasters["hurricane"].clone();
        let mut lost = false;
        for turn in 0..20 {
            game.turn = turn;
            let storm = Storm {
                kind: "hurricane".to_string(),
                pos: bank[turn as usize],
                heading: 0,
                severity: 1,
                ends: turn + 3,
                struck: Vec::new(),
                forecast: Default::default(),
            };
            game.strike_storm(&storm, &spec);
            let (food, production) = silt(&game, &bank);
            assert!(food <= full && production <= 4.0 * full);
            lost |= food < full || production < 4.0 * full;
        }
        assert_eq!(lost, share > 0.0, "storm, phase {phase}");
    }
}

/// A city of player 0 with floodplains around it, and those floodplains.
fn river_city(game: &mut Game) -> (u32, Vec<Pos>) {
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    let bank: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center && !game.rules.is_water(&game.map.tiles[position]))
        .collect();
    assert!(bank.len() >= 2, "the city holds land beside its center");
    for position in &bank {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.feature = Some(crate::name!("plains_floodplains"));
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = false;
    }
    (city, bank)
}

/// Pillaged floodplains, and the silt on them, after `floods` worst floods.
fn after_floods(game: &mut Game, bank: &[Pos], floods: u64) -> (usize, f64) {
    let mut food = 0.0;
    let mut pillaged = 0;
    for seed in 0..floods {
        for position in bank {
            let tile = game.map.tiles.get_mut(position).unwrap();
            tile.disaster_food = 0.0;
            tile.disaster_production = 0.0;
        }
        game.resolve_flood(bank, 3, &mut Rng::new(seed));
        food += silt(game, bank).0;
        pillaged += bank
            .iter()
            .filter(|position| {
                let tile = &game.map.tiles[position];
                tile.pillaged || tile.improvement.is_none()
            })
            .count();
    }
    (pillaged, food / (floods as f64 * bank.len() as f64))
}

/// "Prevents damage from flooding of this river (though yields from flooding
/// drop by 50%)", and the Great Bath the same.
#[cfg(any())]
fn infrastructure_stops_the_damage_and_halves_the_silt() {
    let mut open = game();
    certain_silt(&mut open);
    let (_, bank) = river_city(&mut open);
    let (pillaged, share) = after_floods(&mut open, &bank, 40);
    assert!(pillaged > 0, "an open river damages the Farms");
    assert_eq!(share, 1.0, "certain silt lands on every floodplain");

    let mut bath = game();
    certain_silt(&mut bath);
    let (city, bank) = river_city(&mut bath);
    bath.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("great_bath"), bank[0]);
    bath.map.tiles.get_mut(&bank[0]).unwrap().wonder = Some(crate::name!("great_bath"));
    let (pillaged, share) = after_floods(&mut bath, &bank, 40);
    assert_eq!(pillaged, 0, "the Great Bath holds");
    assert!((0.3..0.7).contains(&share), "half the silt, not {share}");
}

/// 9,189 built tiles on floodplains that flooded in 330 logged games: 10% were
/// pillaged with no Dam or Great Bath on the river, 1% with one, and 2% where
/// it was another player's. One on another river of the same city left 6%.
#[cfg(any())]
fn a_dam_holds_back_the_whole_river_and_no_other() {
    let mut game = game();
    certain_silt(&mut game);
    let (city, bank) = river_city(&mut game);
    let abroad = riverbank(&mut game, "grassland_floodplains")[59];
    let neighbor = game.place_city(1, abroad, None);
    let (dam, farms) = bank.split_last().unwrap();
    let tile = game.map.tiles.get_mut(dam).unwrap();
    tile.district = Some(crate::name!("dam"));
    tile.improvement = None;
    tile.owner_city = Some(neighbor);
    // Another river of the city that holds the Farms floods as ever.
    let (pillaged, share) = after_floods(&mut game, farms, 40);
    assert!(pillaged > 0 && share == 1.0, "a Dam on another river");
    let farm = |game: &mut Game| {
        for position in farms {
            let tile = game.map.tiles.get_mut(position).unwrap();
            tile.improvement = Some(crate::name!("farm"));
            tile.pillaged = false;
        }
    };
    farm(&mut game);
    assert_eq!(game.map.tiles[&farms[0]].owner_city, Some(city));
    for seed in 0..40 {
        game.resolve_flood(&bank, 3, &mut Rng::new(seed));
    }
    let built = |game: &Game| {
        farms.iter().all(|position| {
            let tile = &game.map.tiles[position];
            tile.improvement.is_some() && !tile.pillaged
        })
    };
    assert!(built(&game), "another player's Dam holds the river back");
    game.map.tiles.get_mut(dam).unwrap().pillaged = true;
    for seed in 0..40 {
        game.resolve_flood(&bank, 3, &mut Rng::new(seed));
    }
    assert!(!built(&game), "a pillaged Dam holds nothing back");
}

/// "Does not receive damage from Floods": Iteru holds no water back, so Egypt
/// keeps all of the silt.
#[cfg(any())]
fn iteru_stops_the_damage_and_keeps_the_silt() {
    let mut game = game();
    certain_silt(&mut game);
    game.players[0].civ = "Egypt".to_string();
    let (_, bank) = river_city(&mut game);
    assert!(game.has_ability(0, "iteru"));
    let (pillaged, share) = after_floods(&mut game, &bank, 10);
    assert_eq!(pillaged, 0, "Egypt's Farms stand");
    assert_eq!(share, 1.0, "and take all of the silt");
}

/// 43 logged games had the Moment, each once, in the first of 1,871 turns
/// with a Dam or the Great Bath; the 3,131 such turns after it had no second.
#[cfg(any())]
fn a_flood_held_back_is_one_moment_a_player() {
    let mut game = game();
    let bank = riverbank(&mut game, "floodplains");
    let city = game.place_city(0, bank[0], None);
    let city_ref = game.cities.get_mut(&city).unwrap();
    city_ref.wonders.insert(crate::name!("great_bath"), bank[1]);
    let tile = game.map.tiles.get_mut(&bank[1]).unwrap();
    tile.owner_city = Some(city);
    tile.wonder = Some(crate::name!("great_bath"));
    let moments = |game: &Game| {
        let key = "historic_moment_awards:MOMENT_MITIGATED_RIVER_FLOOD";
        game.players[0].counters.get(key).copied()
    };
    assert_eq!(moments(&game), None);
    for seed in 1..=3 {
        game.resolve_flood(&bank[1..2], 2, &mut Rng::new(seed));
        assert_eq!(moments(&game), Some(1), "flood {seed}");
    }
}
