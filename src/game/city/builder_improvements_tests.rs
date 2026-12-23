//! [`Game::valid_builder_improvements`] must list exactly what
//! [`Game::valid_improvements`] lists and a Builder makes, in the same order,
//! on every tile, for every seat — including tiles where an improvement no
//! Builder makes (a National Park) is valid and is the part skipped.
use super::*;

/// What every Builder job scan used to ask: the whole list, filtered.
fn filtered(game: &Game, pid: usize, pos: Pos) -> Vec<Name> {
    game.valid_improvements(pid, pos)
        .into_iter()
        .filter(|improvement| game.rules.improvements[improvement].builder_buildable)
        .collect()
}

#[cfg(any())]
fn improved_ground_keeps_the_industry_and_strategic_exceptions() {
    let mut game = Game::new_full(2, 24, 16, 91_700, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    let sites: Vec<_> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|&p| p != center)
        .take(2)
        .collect();
    for pos in &sites {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = Some(crate::name!("silk"));
        tile.improvement = Some(crate::name!("plantation"));
        tile.pillaged = false;
    }
    let site = sites[0];
    let industry = crate::name!("industry");
    let mine = crate::name!("mine");
    game.players[0].techs.insert(crate::name!("currency"));
    assert!(game.valid_builder_improvements(0, site).is_empty());
    assert!(game
        .valid_improvements_among(0, site, Some(&[industry]))
        .is_empty());
    game.game_modes.insert("monopolies".to_owned());
    assert_eq!(game.valid_builder_improvements(0, site), [industry]);
    assert_eq!(
        game.valid_improvements_among(0, site, Some(&[industry])),
        [industry]
    );
    assert!(game
        .valid_improvements_among(0, site, Some(&[mine]))
        .is_empty());
    assert!(game.valid_builder_improvements(1, site).is_empty());
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert!(game.valid_builder_improvements(0, site).is_empty());
    game.map.tiles.get_mut(&site).unwrap().pillaged = false;
    std::sync::Arc::make_mut(&mut game.blocked_improvements)
        .entry(site)
        .or_default()
        .insert(industry);
    assert!(game.valid_builder_improvements(0, site).is_empty());

    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.resource = Some(crate::name!("iron"));
    tile.improvement = Some(crate::name!("farm"));
    game.players[0].techs.insert(crate::name!("mining"));
    assert!(game.valid_builder_improvements(0, site).is_empty());
    game.players[0].techs.insert(crate::name!("bronze_working"));
    assert_eq!(game.valid_builder_improvements(0, site), [mine]);
    game.map.tiles.get_mut(&site).unwrap().improvement = Some(mine);
    assert!(game.valid_builder_improvements(0, site).is_empty());
}

/// Two seats past Conservation with their land in alternating bands of
/// Grassland and Mountain, so National Park rhombi stand all over it (the
/// fixture of `parks/site_scan_tests.rs`), and every technology and civic
/// known so the rest of the ruleset is decided too.
fn parkland(globe: bool) -> Game {
    let mut game = Game::new_full(2, 24, 16, 64_821, 40, 0, false);
    if globe {
        game.map = crate::world::WorldMap::globe(8);
    }
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let first = game.found_city_for(0, positions[positions.len() / 3], None);
    let second = game.found_city_for(1, positions[2 * positions.len() / 3], None);
    for (at, position) in positions.iter().enumerate() {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.terrain = if at % 3 == 0 {
            crate::name!("mountain")
        } else {
            crate::name!("grassland")
        };
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.flooded = false;
        tile.submerged = false;
        tile.owner_city = Some(if (at / 37) % 2 == 0 { first } else { second });
    }
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    for player in 0..2 {
        game.players[player].techs.extend(techs.iter().copied());
        game.players[player].civics.extend(civics.iter().copied());
    }
    game
}

/// ★ The Builder's list is the filtered list on every tile and seat, and on
/// this map the National Park it no longer decides is really there to skip.
#[cfg(any())]
fn a_builder_list_is_the_whole_list_less_what_no_builder_makes() {
    for globe in [false, true] {
        let game = parkland(globe);
        let mut parks = 0;
        let mut offered = 0;
        for pid in 0..2 {
            for pos in game.map.tiles.keys().copied() {
                let all = game.valid_improvements(pid, pos);
                parks += usize::from(all.contains(&crate::name!("national_park")));
                let builder = game.valid_builder_improvements(pid, pos);
                offered += builder.len();
                assert_eq!(builder, filtered(&game, pid, pos), "seat {pid} at {pos:?}");
            }
        }
        assert!(
            parks > 0,
            "fixture: National Parks are valid somewhere (globe: {globe})"
        );
        assert!(offered > 0, "fixture: Builders have work (globe: {globe})");
    }
}

/// The unmodified start of an ordinary game, every seat, every tile: the
/// varied terrain, features and resources the fixture above flattens.
#[cfg(any())]
fn a_builder_list_matches_on_an_ordinary_map() {
    for seed in [71_301_u64, 71_302] {
        let game = Game::new_full(4, 30, 20, seed, 40, 0, false);
        for pid in 0..game.players.len() {
            for pos in game.map.tiles.keys().copied() {
                assert_eq!(
                    game.valid_builder_improvements(pid, pos),
                    filtered(&game, pid, pos),
                    "seed {seed}, seat {pid} at {pos:?}"
                );
            }
        }
    }
}
