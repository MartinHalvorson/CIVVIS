use super::*;

const PROMOTIONS: [&str; 12] = [
    "album_cover_art",
    "arena_rock",
    "glam_rock",
    "reggae_rock",
    "music_festival",
    "space_rock",
    "surf_band",
    "goes_to_11",
    "indie",
    "pop_star",
    "religious_rock",
    "roadies",
];

/// A band of seat 0, and the land of seat 1's city with anything at all built on it.
fn land_abroad() -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 24, 105_513, 250, 0, false);
    let capital = (15, 14);
    let tile = game.map.tiles.get_mut(&capital).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    let city = game.place_city(1, capital, None);
    let host = game.cities.get_mut(&city).unwrap();
    for building in ["university", "shipyard", "broadcast_center", "stadium"] {
        host.buildings.push(Name::new(building));
    }
    let rules = Arc::clone(&game.rules);
    let districts: Vec<Name> = rules.districts.keys().copied().collect();
    let wonders: Vec<Name> = rules.wonders.keys().copied().collect();
    let improvements: Vec<Name> = rules.improvements.keys().copied().collect();
    let features: Vec<Name> = rules.features.keys().copied().collect();
    let mut bits = 0x2545_F491_4F6C_DD1D_u64;
    let mut draw = move |below: usize| {
        bits ^= bits << 13;
        bits ^= bits >> 7;
        bits ^= bits << 17;
        (bits >> 8) as usize % below
    };
    for tile in game.map.tiles.values_mut() {
        if tile.pos == capital {
            continue;
        }
        tile.owner_city = Some(city);
        (tile.feature, tile.improvement) = (None, None);
        (tile.district, tile.wonder) = (None, None);
        tile.pillaged = draw(5) == 0;
        match draw(5) {
            0 => tile.district = Some(districts[draw(districts.len())]),
            1 => tile.wonder = Some(wonders[draw(wonders.len())]),
            2 => tile.feature = Some(features[draw(features.len())]),
            3 => tile.improvement = Some(improvements[draw(improvements.len())]),
            _ => {}
        }
    }
    let band = game.spawn_test_unit("rock_band", 0, (15, 15));
    (game, band)
}

fn promoted(game: &mut Game, band: u32, promotions: &[&str]) {
    let held = &mut game.units.get_mut(&band).unwrap().promotions;
    held.clear();
    for promotion in promotions {
        held.insert(Name::new(promotion));
    }
}

#[test]
fn ground_a_band_passes_over_has_no_stage_for_it() {
    let (mut game, band) = land_abroad();
    let alone = PROMOTIONS.iter().map(std::slice::from_ref);
    for promotions in alone.chain([&PROMOTIONS[..]]) {
        promoted(&mut game, band, promotions);
        let show = game.band_on_tour(0, band).unwrap();
        let (mut stages, mut passed_over) = (0, 0);
        for tile in game.map.tiles.values() {
            let stage = game.venue_for_show(&show, 0, tile.pos);
            if show.can_play_on(tile) {
                stages += usize::from(stage.is_some());
            } else {
                let here = (tile.feature, tile.improvement, tile.pillaged);
                assert_eq!(stage, None, "{promotions:?} passes over {here:?}");
                passed_over += 1;
            }
        }
        assert!(
            stages > 50 && passed_over > 50,
            "{promotions:?}: {stages} stages, {passed_over} plots passed over"
        );
    }
}

#[test]
fn a_tour_knows_where_its_own_band_has_played() {
    let (mut game, band) = land_abroad();
    promoted(&mut game, band, &["roadies"]);
    assert!(stages_played(&game.players[0].counters, band).is_empty());
    let stages: Vec<Pos> = {
        let show = game.band_on_tour(0, band).unwrap();
        let everywhere = game.map.tiles.values().map(|tile| tile.pos);
        everywhere
            .filter(|&at| game.venue_for_show(&show, 0, at).is_some())
            .collect()
    };
    let mut count = |band: String, at: Pos, times: i64| {
        let counter = format!("rock_concert:{band}:{},{}", at.0, at.1);
        game.players[0].counters.insert(counter, times);
    };
    count(band.to_string(), stages[0], 1);
    count(band.to_string(), stages[1], 2);
    // Never played after all, and the concerts of bands whose numbers begin or end alike.
    count(band.to_string(), stages[2], 0);
    count(format!("{band}0"), stages[3], 1);
    count(format!("1{band}"), stages[4], 1);

    let mut played = stages_played(&game.players[0].counters, band);
    played.sort_unstable();
    let mut expected = vec![stages[0], stages[1]];
    expected.sort_unstable();
    assert_eq!(played, expected);
    let show = game.band_on_tour(0, band).unwrap();
    for (index, &at) in stages.iter().enumerate() {
        let open = game.venue_for_show(&show, 0, at).is_some();
        assert_eq!(open, index > 1, "stage {index} at {at:?}");
    }
}
