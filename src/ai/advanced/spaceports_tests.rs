//! A pillaged Spaceport's repair, as the host's queue shows it.

use super::*;

#[test]
fn the_cap_leaves_a_spaceports_own_repair_alone() {
    let mut game = Game::new_full(1, 20, 14, 71_001, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let pos = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|pos| **pos != game.cities[&city].pos)
        .unwrap();
    let pad = crate::name!("spaceport");
    game.players[0].techs.insert(crate::name!("rocketry"));
    // The host repairs a district by producing it at its plot.
    let head = Item::District { district: pad, pos };
    game.cities.get_mut(&city).unwrap().queue = vec![head.clone()];

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(pad, pos);
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(pad);
    tile.pillaged = true;
    assert!(!ai
        .science_spaceport_retained_cities(&game, 0)
        .contains(&city));
    ai.rebalance_science_spaceport_queues(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&head));
}

#[test]
fn space_race_prebuilds_parallel_pads_is_opt_in_and_opens_pads_earlier() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "space-race-prebuilds-parallel-pads",
        |ai| ai.space_race_prebuilds_parallel_pads,
    );

    let mut game = Game::new_full(2, 36, 24, 9_151, 300, 0, false);
    game.players[0].civ = "Rome".to_string();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("starts with settler");
    game.remove_unit(settler);

    let sites = [(6, 6), (12, 6), (18, 6), (24, 6), (6, 14), (12, 14)];
    let mut cids = Vec::new();
    for pos in sites {
        cids.push(game.found_city_for(0, pos, None));
    }
    game.players[0].techs.insert(crate::name!("rocketry"));
    game.board_written();

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let mut on = off.clone();
    on.enable_space_race_prebuilds_parallel_pads();

    // At Rocketry before Earth Satellite starts: OFF wants 1 pad, ON prebuilds 2.
    assert_eq!(off.science_spaceport_target(&game, 0), 1);
    assert_eq!(on.science_spaceport_target(&game, 0), 2);

    // Once Moon Landing is queued on a 6-city empire: OFF wants 2 pads, ON opens 3.
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    game.cities.get_mut(&cids[0]).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_moon_landing"),
    }];
    assert_eq!(off.science_spaceport_target(&game, 0), 2);
    assert_eq!(on.science_spaceport_target(&game, 0), 3);

    // Integrated Space Cell preference: give `second` slightly more raw
    // Production than `academy_city` (so OFF prefers `second`: 9 vs 8), while
    // `academy_city` holds a Military Academy (+15% space projects -> 9.2 vs 9,
    // so ON ranks `academy_city` ahead).
    let second = cids[1];
    let academy_city = cids[2];
    for (cid, iz_pos, enc_pos, buildings) in [
        (
            second,
            (11, 6),
            (13, 6),
            &["workshop", "barracks", "armory", "water_mill"][..],
        ),
        (
            academy_city,
            (17, 6),
            (19, 6),
            &["workshop", "military_academy"][..],
        ),
    ] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        city.districts.insert(crate::name!("encampment"), enc_pos);
        for b in buildings {
            city.buildings.push(Name::new(b));
        }
        for (pos, dist) in [
            (iz_pos, crate::name!("industrial_zone")),
            (enc_pos, crate::name!("encampment")),
        ] {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.district = Some(dist);
            tile.owner_city = Some(cid);
            tile.pillaged = false;
        }
    }
    game.board_written();
    assert!(
        game.city_yields(second).production > game.city_yields(academy_city).production,
        "second has strictly more raw production ({}) than academy_city ({})",
        game.city_yields(second).production,
        game.city_yields(academy_city).production
    );
    let ranked_off = off.science_spaceport_candidates(&game, 0);
    let ranked_on = on.science_spaceport_candidates(&game, 0);
    let pos_second_off = ranked_off.iter().position(|c| *c == second).unwrap();
    let pos_acad_off = ranked_off.iter().position(|c| *c == academy_city).unwrap();
    let pos_second_on = ranked_on.iter().position(|c| *c == second).unwrap();
    let pos_acad_on = ranked_on.iter().position(|c| *c == academy_city).unwrap();
    assert!(
        pos_second_off < pos_acad_off,
        "off ranks higher raw production city first: {pos_second_off} < {pos_acad_off}"
    );
    assert!(
        pos_acad_on < pos_second_on,
        "on ranks Military Academy city ({pos_acad_on}) ahead of peer ({pos_second_on})"
    );
}
