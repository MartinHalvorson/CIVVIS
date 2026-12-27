use super::*;

const HOME: Pos = (6, 6);
const FAITHS: [&str; 3] = ["Buddhism", "Judaism", "Islam"];

/// `civ` in seat 0 with one city that every follower belief finds something
/// in: a Shrine, a Temple with a Relic, a mountain beside the Holy Site, a
/// Campus with no Library, a wonder and a Trade Route abroad. Seats 1 to 3 are
/// the founders of [`FAITHS`].
fn board(civ: &str) -> (Game, u32) {
    let mut game = Game::new_full(4, 44, 26, 591_109, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
    }
    game.players[0].civ = civ.into();
    let id = game.found_city_for(0, HOME, None);
    let abroad = game.found_city_for(1, (16, 6), None);
    game.record_contact(0, 1);

    let holy_site = install_test_district(&mut game, id, "holy_site");
    install_test_district(&mut game, id, "campus");
    let centre = game.cities[&id].pos;
    let mountain = game
        .nbrs(holy_site)
        .into_iter()
        .find(|at| *at != centre && game.map.tiles[at].district.is_none())
        .unwrap();
    game.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    let wonder = game.cities[&id]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != centre && *at != mountain && game.map.tiles[at].district.is_none())
        .unwrap();
    game.map.tiles.get_mut(&wonder).unwrap().wonder = Some(crate::name!("great_lighthouse"));
    let city = game.cities.get_mut(&id).unwrap();
    city.pop = 7;
    city.wonders
        .insert(crate::name!("great_lighthouse"), wonder);
    city.buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    game.grant_great_work(0, "relic", 0, "test");
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].faith = 10_000.0;
    game.routes.push(TradeRoute {
        origin: id,
        dest: abroad,
        owner: 0,
        ends: game.turn + 30,
    });
    (game, id)
}

/// Seat `i + 1` has founded `FAITHS[i]` with these beliefs, and its Pressure
/// in the city is this.
fn preach(game: &mut Game, id: u32, faiths: [(&[Name], f64); 3]) {
    let city = game.cities.get_mut(&id).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.clear();
    for (faith, (_, pressure)) in FAITHS.iter().zip(faiths) {
        if pressure > 0.0 {
            city.pressure.insert(faith.to_string(), pressure);
        }
    }
    for (seat, (faith, (beliefs, _))) in (1..).zip(FAITHS.iter().zip(faiths)) {
        game.players[seat].religion = Some(faith.to_string());
        game.players[seat].religion_beliefs = beliefs.to_vec();
    }
}

/// Everything a belief can change about a city.
#[derive(Clone, Debug, PartialEq)]
struct Paid {
    yields: Yields,
    housing: f64,
    amenities: i64,
    tourism: f64,
    for_faith: Vec<Name>,
}

fn paid(game: &Game, id: u32) -> Paid {
    let city = &game.cities[&id];
    let for_faith = game.legal_actions(0).into_iter().filter_map(|action| {
        let Action::BuyBuilding {
            building, currency, ..
        } = action
        else {
            return None;
        };
        (currency == "faith").then_some(building)
    });
    Paid {
        yields: game.city_yields(id),
        housing: game.city_housing(city),
        amenities: game.city_local_amenities(city),
        tourism: game.tourism_per_turn(0),
        for_faith: for_faith.collect(),
    }
}

/// What the city has while Buddhism holds nothing, holds `belief` with two of
/// the seven citizens, and holds it with five of them.
fn without_minority_majority(civ: &str, belief: Name) -> [Paid; 3] {
    let (mut game, id) = board(civ);
    [
        (&[][..], 200.0),
        (&[belief][..], 200.0),
        (&[belief][..], 500.0),
    ]
    .map(|(beliefs, share)| {
        preach(
            &mut game,
            id,
            [(beliefs, share), (&[], 700.0 - share), (&[], 0.0)],
        );
        paid(&game, id)
    })
}

#[cfg(any())]
fn india_has_every_follower_belief_from_a_minority_as_from_a_majority() {
    let follower: Vec<Name> = Rules::shipped().beliefs.follower.keys().copied().collect();
    assert!(!follower.is_empty());
    for belief in follower {
        let [without, minority, majority] = without_minority_majority("India", belief);
        assert_eq!(minority, majority, "{belief}");
        let [rome_without, rome_minority, rome_majority] =
            without_minority_majority("Rome", belief);
        assert_eq!(rome_minority, rome_without, "{belief}");
        // Warrior Monks are the founder's to buy, whatever a city follows.
        if belief != "warrior_monks" {
            assert_ne!(minority, without, "{belief}");
            assert_ne!(rome_majority, rome_without, "{belief}");
        }
    }
}

/// Jesuit Education is an offer and a sale.
#[cfg(any())]
fn india_buys_a_library_with_a_minoritys_faith() {
    let jesuit = [crate::name!("jesuit_education")];
    let library = crate::name!("library");
    for (civ, sold) in [("India", true), ("Rome", false)] {
        let (mut game, id) = board(civ);
        preach(&mut game, id, [(&jesuit, 200.0), (&[], 500.0), (&[], 0.0)]);
        let buy = Action::BuyBuilding {
            city: id,
            building: library,
            currency: "faith".into(),
        };
        assert_eq!(paid(&game, id).for_faith.contains(&library), sold, "{civ}");
        assert_eq!(game.apply(0, &buy).is_ok(), sold, "{civ}");
        assert_eq!(game.cities[&id].buildings.contains(&library), sold, "{civ}");
    }
}

/// The Shrine's and the Temple's food is there when the city decides whether
/// its citizens can leave the fields for the mines, at every size.
#[cfg(any())]
fn a_minoritys_food_lets_the_same_citizens_leave_the_fields() {
    let feed = [crate::name!("feed_the_world")];
    let (mut game, id) = board("India");
    let land: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for (i, at) in land.into_iter().enumerate() {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        if !(3..=9).contains(&at.0) || !(3..=9).contains(&at.1) || tile.owner_city.is_some() {
            continue;
        }
        tile.owner_city = Some(id);
        if i % 2 == 0 {
            tile.terrain = crate::name!("plains");
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
        game.cities.get_mut(&id).unwrap().owned_tiles.push(at);
    }
    for pop in 4..=24 {
        game.cities.get_mut(&id).unwrap().pop = pop;
        let [minority, majority] = [200.0, 500.0].map(|share| {
            preach(
                &mut game,
                id,
                [(&feed, share), (&[], 700.0 - share), (&[], 0.0)],
            );
            game.city_yields(id)
        });
        assert_eq!(minority, majority, "population {pop}");
    }
}

#[cfg(any())]
fn no_other_belief_of_a_minority_reaches_india() {
    let rules = Rules::shipped();
    let classes = [
        &rules.beliefs.founder,
        &rules.beliefs.enhancer,
        &rules.beliefs.worship,
    ];
    let (mut game, id) = board("India");
    for (&belief, spec) in classes.into_iter().flatten() {
        let [without, minority, _] = without_minority_majority("India", belief);
        assert_eq!(minority, without, "{belief}");
        preach(
            &mut game,
            id,
            [(&[belief], 200.0), (&[], 500.0), (&[], 0.0)],
        );
        for (effect, _) in spec.effects.iter() {
            let effect = Name::new(effect);
            let city = &game.cities[&id];
            assert_eq!(
                game.city_religion_belief_effect(city, effect),
                0.0,
                "{belief}: {effect}"
            );
        }
    }
    // The majority's own Worship building is sold as it always was.
    let [_, minority, majority] = without_minority_majority("India", crate::name!("pagoda"));
    assert!(majority.for_faith.contains(&crate::name!("pagoda")));
    assert!(!minority.for_faith.contains(&crate::name!("pagoda")));
}

/// Patna, civvis-t11-20261222T211604Z: Divine Inspiration paid its 4 Faith a
/// wonder from Buddhism's first follower on, while the majority was Judaism's,
/// nobody's and Buddhism's.
#[cfg(any())]
fn one_follower_is_enough_and_a_majority_is_paid_once() {
    let inspiration = [crate::name!("divine_inspiration")];
    let choral = [crate::name!("choral_music")];
    let (mut game, id) = board("India");
    let mut faith = |shares: [f64; 3]| {
        let [with, without] = [&inspiration[..], &[]].map(|beliefs| {
            preach(
                &mut game,
                id,
                [(beliefs, shares[0]), (&choral, shares[1]), (&[], shares[2])],
            );
            let _memo = game.query_memo();
            let city = &game.cities[&id];
            let band = game.amenity_yield_mult(city);
            (
                game.city_yields(id).faith,
                band,
                game.city_religion(city).map(str::to_string),
            )
        });
        assert_eq!((with.1, &with.2), (without.1, &without.2));
        let gained = (with.0 - without.0) / with.1;
        (with.2, (gained * 1e6).round() / 1e6)
    };
    let majority = |faith: &str| Some(faith.to_string());
    // One of seven follows Buddhism.
    assert_eq!(faith([100.0, 600.0, 0.0]), (majority("Judaism"), 4.0));
    assert_eq!(faith([200.0, 300.0, 200.0]), (None, 4.0));
    assert_eq!(faith([500.0, 200.0, 0.0]), (majority("Buddhism"), 4.0));
    // Pressure that seats nobody pays nothing.
    assert_eq!(faith([10.0, 690.0, 0.0]), (majority("Judaism"), 0.0));
}

/// Seat 1 sees the city, and no Trade Route joins the two.
fn watch(game: &mut Game) {
    game.routes.clear();
    game.spawn_unit("scout", 1, (7, 6));
    game.refresh_player_visibility(1);
}

/// The Culture seat 1 makes of the city on its own board, and what it adds to
/// come to the rate the game shows it.
fn shown(game: &Game, id: u32) -> (f64, f64) {
    let view = game.player_decision_view(1);
    assert!(view.cities.contains_key(&id));
    let added = view.observed_yield_adjustments[&0].culture;
    (view.city_yields(id).culture, added)
}

/// India has an Amenity from each religion in a city, and a rival that sees
/// the city counts them too, without a belief among them.
#[cfg(any())]
fn a_religion_more_or_less_reaches_a_rivals_board() {
    let (mut game, id) = board("India");
    watch(&mut game);
    let mut moved = 0;
    for pop in 4..=16 {
        game.cities.get_mut(&id).unwrap().pop = pop;
        let [one, two, again] = [0.0, 200.0, 0.0].map(|islam| {
            preach(&mut game, id, [(&[], 0.0), (&[], 500.0), (&[], islam)]);
            let rival = shown(&game, id);
            assert_eq!(rival, shown(&game.clone(), id), "population {pop}");
            rival
        });
        assert_eq!(one, again, "population {pop}");
        moved += i32::from(one.0 != two.0);
    }
    assert!(moved > 0, "the Amenity never moved a yield");
}

/// Two citizens leave a religion without beliefs for one with Choral Music.
/// The majority, the population and the number of religions stay as they were,
/// and so does everything else a rival's Scout beside the city can see.
#[cfg(any())]
fn a_minority_that_comes_or_goes_reaches_what_was_kept() {
    let choral = [crate::name!("choral_music")];
    let (mut game, id) = board("India");
    watch(&mut game);
    let mut seen = Vec::new();
    for buddhist in [false, true, false, true] {
        let (buddhism, islam) = if buddhist { (200.0, 0.0) } else { (0.0, 200.0) };
        preach(
            &mut game,
            id,
            [(&choral, buddhism), (&[], 500.0), (&[], islam)],
        );
        // A clone has kept nothing.
        let fresh = game.clone();
        let own = game.player_decision_view(0).city_yields(id);
        assert_eq!(own, fresh.player_decision_view(0).city_yields(id));
        assert_eq!(own, game.city_yields_uncached(id));
        let rival = shown(&game, id);
        assert_eq!(rival, shown(&fresh, id));
        seen.push((own.culture, rival.0 + rival.1));
    }
    assert!(seen[1].0 > seen[0].0 && seen[1].1 > seen[0].1, "{seen:?}");
    assert_eq!(seen[..2], seen[2..]);
}

/// The same with Zen Meditation, whose Amenity decides who needs the silk: it
/// reaches four of the six cities, the unhappiest first and then the oldest.
#[cfg(any())]
fn a_minority_that_comes_moves_the_luxury_split() {
    let zen = [crate::name!("zen_meditation")];
    let (mut game, id) = board("India");
    let others =
        [(6, 12), (12, 12), (18, 12), (24, 12), (24, 6)].map(|at| game.found_city_for(0, at, None));
    let silk = game.nbrs(HOME).into_iter().find(|at| {
        let tile = &game.map.tiles[at];
        tile.terrain == "grassland" && tile.district.is_none() && tile.wonder.is_none()
    });
    let tile = game.map.tiles.get_mut(&silk.unwrap()).unwrap();
    tile.resource = Some(crate::name!("silk"));
    tile.improvement = Some(crate::name!("plantation"));

    let follow = |game: &mut Game, buddhism: f64, islam: f64| {
        let faiths = [(&zen[..], buddhism), (&[][..], 500.0), (&[][..], islam)];
        preach(game, id, faiths);
    };
    let need = |game: &Game, id: u32| {
        let city = &game.cities[&id];
        Game::city_amenities_required(city) - game.city_local_amenities_uncached(city)
    };
    // The others are as unhappy as the first city is before Zen Meditation.
    game.cities.get_mut(&id).unwrap().pop = 13;
    follow(&mut game, 0.0, 200.0);
    let wanted = need(&game, id);
    for other in others {
        let pop = (1..20).find(|&pop| {
            game.cities.get_mut(&other).unwrap().pop = pop;
            need(&game, other) == wanted
        });
        assert!(pop.is_some(), "no city needs {wanted}");
    }
    let share = |game: &Game| game.luxury_amenity_allocations_uncached(0)[&id];
    for _ in 0..2 {
        follow(&mut game, 0.0, 200.0);
        assert_eq!(share(&game), 1);
        follow(&mut game, 200.0, 0.0);
        assert_eq!(share(&game), 0);
    }
}

#[cfg(any())]
fn a_live_banner_says_which_minorities_a_city_follows() {
    let (mut game, id) = board("India");
    preach(
        &mut game,
        id,
        [(&[][..], 500.0), (&[][..], 0.0), (&[][..], 0.0)],
    );
    let followed = |game: &Game| {
        game.religions_followed_in(&game.cities[&id])
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(followed(&game).len(), 1);
    // The board of a live game keeps the majority's pressure alone.
    let row = |religion: Option<&str>, followers| ObservedCityFaith {
        religion: religion.map(str::to_string),
        followers,
        ..Default::default()
    };
    Arc::make_mut(&mut game.observed_city_faiths).insert(
        id,
        vec![
            row(Some(FAITHS[0]), 4),
            row(None, 1),
            row(Some(FAITHS[1]), 2),
            row(Some(FAITHS[2]), 0),
        ],
    );
    assert_eq!(followed(&game), [FAITHS[0], FAITHS[1]]);
}
