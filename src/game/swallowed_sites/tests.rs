use super::*;

/// A game whose first civilization stands ready to found, with open ground
/// around the Settler.
fn ready_to_found() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 24, 16, 6_107, 250, 0, false);
    game.game_speed = GameSpeed::Online;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let beside =
        game.nbrs(center)
            .into_iter()
            .find(|pos| {
                game.unit_ids_at(*pos).is_empty()
                    && game.map.get(*pos).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    })
            })
            .expect("open ground beside the Settler");
    (game, center, beside)
}

fn place(game: &mut Game, pos: Pos, site: &str) {
    game.map.tiles.get_mut(&pos).unwrap().improvement = Some(Name::new(site));
    if site == "barbarian_camp" {
        game.barb_camps.insert(pos, game.turn);
    }
}

#[cfg(any())]
fn a_city_founded_beside_an_outpost_takes_it_for_the_full_gold() {
    for (difficulty, gold) in [("prince", 50.0), ("king", 45.0), ("deity", 30.0)] {
        let (mut game, center, beside) = ready_to_found();
        game.difficulty = difficulty.to_string();
        game.human_seats.insert(0);
        place(&mut game, beside, "barbarian_camp");
        let before = game.players[0].gold;
        game.found_city_for(0, center, None);
        assert_eq!(game.players[0].gold - before, gold, "{difficulty}");
        assert_eq!(game.map.tiles[&beside].improvement, None);
        assert!(game.barb_camps.is_empty());
        // It was not cleared, so nothing that counts cleared camps moves.
        assert_eq!(game.players[0].counters.get("camps"), None);
    }
}

#[cfg(any())]
fn a_bought_tile_takes_the_outpost_on_it() {
    let (mut game, center, _) = ready_to_found();
    game.found_city_for(0, center, None);
    let city = game.player_city_ids(0)[0];
    game.players[0].gold = 1_000.0;
    let (pos, price) = game
        .wdisk(center, 3)
        .into_iter()
        .filter(|pos| !game.rules.is_water(&game.map.tiles[pos]))
        .find_map(|pos| Some((pos, game.plot_purchase_cost(0, city, pos)?)))
        .expect("a tile for sale");
    place(&mut game, pos, "barbarian_camp");
    game.do_buy_plot(0, city, pos).unwrap();
    let paid = 1_000.0 - game.players[0].gold;
    assert_eq!(paid, price - 50.0);
    assert_eq!(game.map.tiles[&pos].improvement, None);
    assert!(game.barb_camps.is_empty());
}

#[cfg(any())]
fn a_village_inside_new_borders_pays_what_needs_no_unit() {
    let needs_unit: Vec<String> = Rules::shipped()
        .goody_huts
        .values()
        .flat_map(|category| category.iter())
        .filter(|(_, reward)| reward.requires_unit)
        .map(|(name, _)| name.clone())
        .collect();
    assert_eq!(
        needs_unit,
        [
            "grant_experience",
            "grant_scout",
            "heal",
            "add_pop",
            "grant_builder",
            "grant_trader"
        ]
    );
    let mut changed = 0;
    for seed in 0..60 {
        let (mut game, center, beside) = ready_to_found();
        game.turn = 40;
        let mut plain = game.clone();
        plain.found_city_for(0, center, None);
        place(&mut game, beside, "goody_hut");
        for _ in 0..seed {
            game.rng.below(7);
        }
        game.found_city_for(0, center, None);
        assert_eq!(game.map.tiles[&beside].improvement, None);
        let (got, bare) = (&game.players[0], &plain.players[0]);
        let moments = |player: &Player| {
            let key = "historic_moment_awards:MOMENT_GOODY_HUT_TRIGGERED";
            player.counters.get(key).copied()
        };
        assert_eq!((moments(got), moments(bare)), (Some(1), None));
        assert_eq!(
            game.player_unit_ids(0).len(),
            plain.player_unit_ids(0).len(),
            "no unit arrives"
        );
        assert_eq!(
            game.cities[&game.player_city_ids(0)[0]].pop,
            plain.cities[&plain.player_city_ids(0)[0]].pop,
            "nobody joins the city"
        );
        changed += i32::from(
            got.gold != bare.gold
                || got.faith != bare.faith
                || got.envoys_free != bare.envoys_free
                || got.diplomatic_favor != bare.diplomatic_favor
                || got.boosted_techs != bare.boosted_techs
                || got.boosted_civics != bare.boosted_civics,
        );
    }
    // The rest are Relics, Governor Titles and strategic Resources.
    assert!(changed >= 40, "{changed} of 60 villages paid");
}

#[cfg(any())]
fn volcanic_soil_takes_only_what_it_cannot_carry() {
    for (site, feature, resource, stays) in [
        ("lumber_mill", "forest", None, false),
        ("goody_hut", "forest", None, false),
        ("barbarian_camp", "forest", None, true),
        ("farm", "floodplains", None, true),
        ("camp", "forest", Some("deer"), true),
        // It never stood there for the woods, so it does not go with them.
        ("missile_silo", "forest", None, true),
    ] {
        let (mut game, _, pos) = ready_to_found();
        place(&mut game, pos, site);
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.resource = resource.map(Name::new);
        tile.feature = Some(crate::name!("volcanic_soil"));
        let went = game.drop_improvement_off_its_ground(pos, Name::new(feature));
        assert_eq!(went, !stays, "{site}");
        let tile = &game.map.tiles[&pos];
        assert_eq!(tile.improvement.is_some(), stays, "{site}");
    }
}
