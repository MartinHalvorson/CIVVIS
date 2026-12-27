//! The improvement sweep of [`Game::city_housing_sources`] must add what the
//! sweep it replaced added, in the same order, on every city: the plot's
//! own facts are read before its distance, and the owner's civics once.
use super::*;

fn capital() -> (Game, u32) {
    let mut game = Game::new_full(2, 28, 18, 71_333, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let id = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    (game, id)
}

#[cfg(any())]
fn a_projection_with_the_same_id_neither_primes_nor_reads_the_stored_city() {
    let (mut game, id) = capital();
    std::sync::Arc::make_mut(&mut game.observed_city_housing_adjustments).insert(id, 3.0);
    let city = &game.cities[&id];
    let mut projection = city.clone();
    projection.buildings.push(crate::name!("granary"));
    let original = game.city_housing_sources(city);
    let improved = game.city_housing_sources(&projection);
    assert!(improved.buildings > original.buildings);
    let _scope = game.query_memo();
    assert_eq!(game.city_housing_sources(&projection), improved);
    assert!(game.memo.housing.entries().unwrap().is_empty());
    assert_eq!(game.city_housing_sources(city), original);
    assert_eq!(game.memo.housing.entries().unwrap()[&id], original);
    assert_eq!(game.city_housing(&projection), improved.total() + 3.0);
    assert_eq!(game.city_housing(city), original.total() + 3.0);
}

#[cfg(any())]
fn housing_expires_at_the_outermost_query_and_is_local_to_each_board() {
    let (mut game, id) = capital();
    let before = game.city_housing(&game.cities[&id]);
    {
        let _outer = game.query_memo();
        {
            let _nested = game.query_memo();
            assert_eq!(game.city_housing(&game.cities[&id]), before);
        }
        assert_eq!(game.memo.housing.entries().unwrap().len(), 1);
        let mut branch = game.clone();
        branch
            .cities
            .get_mut(&id)
            .unwrap()
            .buildings
            .push(crate::name!("granary"));
        let _scope = branch.query_memo();
        assert!(branch.city_housing(&branch.cities[&id]) > before);
        assert_eq!(game.city_housing(&game.cities[&id]), before);
    }
    assert!(!game.memo.housing.is_open());
    game.cities
        .get_mut(&id)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    let after = game.city_housing(&game.cities[&id]);
    assert!(after > before);
    let _scope = game.query_memo();
    assert_eq!(game.city_housing(&game.cities[&id]), after);
}

#[cfg(any())]
fn tracing_a_cached_housing_total_still_records_policy_effects() {
    let (game, id) = capital();
    let oracle = game.clone();
    let _actual_scope = game.query_memo();
    let _oracle_scope = oracle.query_memo();
    let primed = game.city_housing_sources(&game.cities[&id]);
    let expected_trace = oracle.trace_policy_reads(0);
    assert_eq!(
        oracle.city_housing_sources_uncached(&oracle.cities[&id]),
        primed
    );
    let expected = expected_trace.finish();
    let trace = game.trace_policy_reads(0);
    assert_eq!(game.city_housing_sources(&game.cities[&id]), primed);
    let reads = trace.finish();
    assert!(expected.effects.contains("city_housing"));
    assert_eq!(reads.effects, expected.effects);
    assert_eq!(reads.cards, expected.cards);
    assert_eq!(reads.opaque, expected.opaque);
}

/// The technologies and civics an improvement houses more with.
const HOUSES_MORE: [(&str, &str); 6] = [
    ("colonialism", "housing_after_colonialism"),
    ("cultural_heritage", "housing_after_cultural_heritage"),
    ("civil_service", "housing_after_civil_service"),
    ("globalization", "housing_after_globalization"),
    ("sanitation", "housing_after_sanitation"),
    ("mass_production", "housing_after_mass_production"),
];

/// The sweep as it stood, pillage first and then the improvement, the civics
/// read again at every improved plot. Its own Housing asks for three tiles.
fn improvements_oracle(game: &Game, city: &City) -> f64 {
    let mut total = 0.0;
    for pos in &city.owned_tiles {
        if game.map.tiles[pos].pillaged {
            continue;
        }
        if let Some(improvement) = game.map.tiles[pos].improvement.as_deref() {
            let spec = game.rules.improvements.get(improvement).unwrap();
            if game.wdist(city.pos, *pos) <= 3 {
                total += spec.housing;
            }
            let player = &game.players[city.owner];
            for (by, more) in HOUSES_MORE {
                let by = Name::new(by);
                if player.civics.contains(&by) || player.techs.contains(&by) {
                    total += spec.effects.get(more).copied().unwrap_or(0.0);
                }
            }
        }
    }
    total
}

fn assert_same(game: &Game, stage: &str) -> f64 {
    let mut total = 0.0;
    for city in game.cities.values() {
        let swept = game.city_housing_sources(city).improvements;
        assert_eq!(
            swept.to_bits(),
            improvements_oracle(game, city).to_bits(),
            "{stage}: city {}",
            city.id
        );
        total += swept;
    }
    total
}

/// Two capitals that split the whole map, each plot going to the nearer one
/// and carrying, from the capital outwards, every improvement of the ruleset
/// in turn (the sweep reads no terrain). Every seventh is pillaged. The
/// plots run far beyond the three rings the sweep counts, and are asked
/// without the housing civics and with all of them, on a flat map and on a
/// globe.
#[cfg(any())]
fn the_sweep_adds_what_the_old_sweep_added() {
    // The improvements a housing civic adds to come first, so each city's
    // nearest plots carry them.
    let improvements: Vec<Name> = {
        let game = Game::new_full(2, 28, 18, 1, 300, 0, false);
        let civic_bonus = |spec: &crate::rules::ImprovementSpec| {
            HOUSES_MORE
                .iter()
                .any(|(_, more)| spec.effects.contains_key(*more))
        };
        let ordered = |bonus: bool| {
            game.rules
                .improvements
                .iter()
                .filter(move |(_, spec)| civic_bonus(spec) == bonus)
                .map(|(name, _)| *name)
        };
        assert!(
            ordered(true).next().is_some(),
            "the ruleset has improvements a civic houses more"
        );
        ordered(true).chain(ordered(false)).collect()
    };
    for (seed, globe) in [(71_331_u64, false), (71_332, true)] {
        let mut game = Game::new_full(2, 28, 18, seed, 300, 0, false);
        if globe {
            game.map = crate::world::WorldMap::globe(8);
        }
        let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
        let first = game.found_city_for(0, positions[positions.len() / 3], None);
        let second = game.found_city_for(1, positions[2 * positions.len() / 3], None);
        for city in [first, second] {
            game.cities.get_mut(&city).unwrap().owned_tiles.clear();
        }
        // Each plot goes to the nearer capital, and each capital's plots
        // take the improvements in turn from its nearest outwards.
        let centres = [game.cities[&first].pos, game.cities[&second].pos];
        let mut plots: [Vec<(i32, Pos)>; 2] = [Vec::new(), Vec::new()];
        for pos in &positions {
            if centres.contains(pos) {
                continue;
            }
            let near = [game.wdist(centres[0], *pos), game.wdist(centres[1], *pos)];
            let side = usize::from(near[1] < near[0]);
            plots[side].push((near[side], *pos));
        }
        for (side, city) in [first, second].into_iter().enumerate() {
            plots[side].sort_unstable();
            for (at, (_, pos)) in plots[side].iter().enumerate() {
                let tile = game.map.tiles.get_mut(pos).unwrap();
                tile.owner_city = Some(city);
                tile.improvement = Some(improvements[at % improvements.len()]);
                tile.pillaged = at % 7 == 3;
                game.cities.get_mut(&city).unwrap().owned_tiles.push(*pos);
            }
        }
        let without = assert_same(&game, "no civics");
        assert!(
            without != 0.0,
            "fixture: improvements house (globe: {globe})"
        );
        for pid in 0..2 {
            for (by, _) in HOUSES_MORE {
                let by = Name::new(by);
                if game.rules.techs.contains_key(by) {
                    game.players[pid].techs.insert(by);
                } else {
                    game.players[pid].civics.insert(by);
                }
            }
        }
        let with = assert_same(&game, "every housing civic");
        assert!(
            with != without,
            "fixture: a civic adds housing (globe: {globe})"
        );
    }
}

/// `MODIFIER_SINGLE_CITY_ADJUST_IMPROVEMENT_HOUSING`, row by row.
#[cfg(any())]
fn six_improvements_house_one_more_in_their_time() {
    let rows = [
        ("monastery", 1.0, "colonialism"),
        ("mound", 1.0, "cultural_heritage"),
        ("mekewap", 1.0, "civil_service"),
        ("golf_course", 0.0, "globalization"),
        ("stepwell", 1.0, "sanitation"),
        ("kampung", 1.0, "mass_production"),
    ];
    for (improvement, first, by) in rows {
        let mut game = Game::new_full(1, 28, 18, 71_333, 300, 0, false);
        let middle = game.map.tiles.keys().copied().nth(200).unwrap();
        let city = game.found_city_for(0, middle, None);
        let beside = game.nbrs(middle)[0];
        let improvements = |game: &Game| {
            let city = &game.cities[&city];
            game.city_housing_sources(city).improvements
        };
        let bare = improvements(&game);
        let tile = game.map.tiles.get_mut(&beside).unwrap();
        tile.improvement = Some(Name::new(improvement));
        let mut game = game.clone();
        assert_eq!(improvements(&game), bare + first, "{improvement}");
        let by = Name::new(by);
        if game.rules.techs.contains_key(by) {
            game.players[0].techs.insert(by);
        } else {
            game.players[0].civics.insert(by);
        }
        let mut game = game.clone();
        assert_eq!(improvements(&game), bare + first + 1.0, "{improvement}");
        // Four tiles off it has nothing of its own, and still the one more:
        // 2,301 of 2,301 readings of cities with such a Kampung.
        let far = game.wring(middle, 4)[0];
        let tile = game.map.tiles.get_mut(&far).unwrap();
        tile.improvement = Some(Name::new(improvement));
        tile.pillaged = false;
        let owned = &mut game.cities.get_mut(&city).unwrap().owned_tiles;
        owned.push(far);
        let game = game.clone();
        assert_eq!(improvements(&game), bare + first + 2.0, "{improvement}");
    }
}
