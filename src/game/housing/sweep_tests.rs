//! The improvement sweep of [`Game::city_housing_sources`] must add what the
//! sweep it replaced added, in the same order, on every city: the plot's
//! own facts are read before its distance, and the owner's civics once.
use super::*;

/// The sweep as it stood: distance first, then pillage, then the improvement,
/// the civics read again at every improved plot.
fn improvements_oracle(game: &Game, city: &City) -> f64 {
    let mut total = 0.0;
    for pos in city
        .owned_tiles
        .iter()
        .filter(|p| game.wdist(city.pos, **p) <= 3)
    {
        if game.map.tiles[pos].pillaged {
            continue;
        }
        if let Some(improvement) = game.map.tiles[pos].improvement.as_deref() {
            let spec = game.rules.improvements.get(improvement).unwrap();
            let civics = &game.players[city.owner].civics;
            total += spec.housing;
            if civics.contains(&crate::name!("colonialism")) {
                total += spec
                    .effects
                    .get("housing_after_colonialism")
                    .copied()
                    .unwrap_or(0.0);
            }
            if improvement == "mound" && civics.contains(&crate::name!("cultural_heritage")) {
                total += spec
                    .effects
                    .get("housing_after_cultural_heritage")
                    .copied()
                    .unwrap_or(0.0);
            }
            if improvement == "mekewap" && civics.contains(&crate::name!("civil_service")) {
                total += spec
                    .effects
                    .get("housing_after_civil_service")
                    .copied()
                    .unwrap_or(0.0);
            }
            if improvement == "kampung" && civics.contains(&crate::name!("civil_engineering")) {
                total += spec
                    .effects
                    .get("housing_after_civil_engineering")
                    .copied()
                    .unwrap_or(0.0);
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

/// Two capitals whose land is covered in every improvement of the ruleset
/// (the sweep reads no terrain), some of them pillaged, out to beyond the three rings the
/// sweep counts, asked without the housing civics and with all of them, on a
/// flat map and on a globe.
#[test]
fn the_sweep_adds_what_the_old_sweep_added() {
    let improvements: Vec<Name> = {
        let game = Game::new_full(2, 28, 18, 1, 300, 0, false);
        game.rules.improvements.keys().copied().collect()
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
        for (at, pos) in positions.iter().enumerate() {
            let city = if at % 2 == 0 { first } else { second };
            if game.cities[&city].pos == *pos {
                continue;
            }
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.owner_city = Some(city);
            tile.improvement = Some(improvements[at % improvements.len()]);
            tile.pillaged = at % 7 == 3;
            game.cities.get_mut(&city).unwrap().owned_tiles.push(*pos);
        }
        let without = assert_same(&game, "no civics");
        assert!(
            without != 0.0,
            "fixture: improvements house (globe: {globe})"
        );
        for pid in 0..2 {
            for civic in [
                "colonialism",
                "cultural_heritage",
                "civil_service",
                "civil_engineering",
            ] {
                game.players[pid].civics.insert(Name::new(civic));
            }
        }
        let with = assert_same(&game, "every housing civic");
        assert!(
            with != without,
            "fixture: a civic adds housing (globe: {globe})"
        );
    }
}
