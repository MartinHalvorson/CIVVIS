use super::*;

/// A one-city civilization with an Art Museum and room for nine works.
fn museum_city() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 91_804, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let square = game.cities[&city].owned_tiles[1];
    let built = game.cities.get_mut(&city).unwrap();
    built
        .districts
        .insert(crate::name!("theater_square"), square);
    built
        .buildings
        .extend([crate::name!("amphitheater"), crate::name!("art_museum")]);
    (game, city)
}

fn extras(works: &[(&str, &str)]) -> GreatWorkExtras {
    let (mut game, city) = museum_city();
    for (kind, creator) in works {
        game.grant_great_work(0, kind, 3, creator);
    }
    let pieces = game.players[0].great_work_pieces.clone();
    game.great_work_extras(0, city, &pieces)
}

fn paid(themed: usize, culture: f64, tourism: f64) -> GreatWorkExtras {
    GreatWorkExtras {
        themed,
        culture,
        faith: 0.0,
        tourism,
    }
}

#[cfg(any())]
fn a_museum_pays_one_for_each_further_work_by_the_same_artist() {
    let art = |artists: [&'static str; 3]| extras(&artists.map(|artist| ("art", artist)));
    // The host's readings are 5, 7, 9 and 18 against a flat 9.
    assert_eq!(art(["Donatello"; 3]), paid(0, -4.0, -2.0));
    assert_eq!(
        art(["Donatello", "Donatello", "Claude Monet"]),
        paid(0, -2.0, -1.0)
    );
    assert_eq!(
        art(["Donatello", "Mary Cassatt", "Claude Monet"]),
        paid(0, 0.0, 0.0)
    );
    assert_eq!(
        art(["Donatello", "Edmonia Lewis", "Boris Orlovsky"]),
        paid(1, 9.0, 6.0)
    );
}

#[cfg(any())]
fn a_theme_is_one_type_of_art_and_any_era() {
    let (mut game, city) = museum_city();
    for (creator, era) in [
        ("Claude Monet", 6),
        ("Qiu Ying", 4),
        ("Vincent van Gogh", 6),
    ] {
        game.grant_great_work(0, "art", era, creator);
    }
    let pieces = game.players[0].great_work_pieces.clone();
    assert_eq!(game.great_work_extras(0, city, &pieces).themed, 1);

    // Rembrandt's first two are portraits and the third is religious.
    let (mut game, _) = museum_city();
    for _ in 0..3 {
        game.grant_great_work(0, "art", 4, "Rembrandt van Rijn");
    }
    let types: Vec<_> = game.players[0]
        .great_work_pieces
        .iter()
        .map(|piece| piece.object.unwrap().to_string())
        .collect();
    assert_eq!(types, ["portrait", "portrait", "religious"]);
}

#[cfg(any())]
fn a_few_peoples_works_are_worth_more_than_their_kind() {
    assert_eq!(extras(&[("writing", "Valmiki")]), paid(0, 2.0, 2.0));
    let host_valmiki = "LOC_GREAT_PERSON_INDIVIDUAL_VALMIKIY_NAME";
    assert_eq!(extras(&[("writing", host_valmiki)]), paid(0, 2.0, 2.0));
    assert_eq!(extras(&[("writing", "Homer")]), paid(0, 0.0, 0.0));
    // A second Tohaku in the museum falls from 4 Tourism to 1, not to 2.
    assert_eq!(
        extras(&[("art", "Hasegawa Tōhaku"), ("art", "Hasegawa Tōhaku")]),
        paid(0, -2.0, 1.0)
    );
    assert_eq!(
        person_key("LOC_GREAT_PERSON_INDIVIDUAL_KAMAL_UD_DIN_BEHZAD_NAME"),
        person_key("Kamāl ud-Dīn Behzād")
    );
}

#[cfg(any())]
fn every_named_artist_has_the_types_of_their_works() {
    let game = Game::new_full(2, 24, 16, 91_804, 200, 0, false);
    let mut artists = 0;
    for spec in game.rules.great_people.values() {
        if spec.kind == "artist" {
            artists += 1;
            assert!(
                art_types(&person_key(&spec.name)).is_some(),
                "{}",
                spec.name
            );
        }
    }
    assert_eq!(artists, 23);
}

#[cfg(any())]
fn repeats_go_to_the_citys_other_slots_and_the_host_overrides_that() {
    let (mut game, city) = museum_city();
    for _ in 0..3 {
        game.grant_great_work(0, "art", 3, "Donatello");
    }
    let spot = game.cities[&city].owned_tiles[2];
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("hermitage"), spot);
    let pieces = game.players[0].great_work_pieces.clone();
    assert_eq!(game.great_work_extras(0, city, &pieces), paid(0, 0.0, 0.0));

    // The host keeps all three in the museum.
    for piece in &mut game.players[0].great_work_pieces {
        piece.kept_in = Some(crate::name!("art_museum"));
    }
    let pieces = game.players[0].great_work_pieces.clone();
    assert_eq!(
        game.great_work_extras(0, city, &pieces),
        paid(0, -4.0, -2.0)
    );
}

#[cfg(any())]
fn an_archaeological_museum_wants_one_era_and_three_origins() {
    let (mut game, city) = museum_city();
    let built = game.cities.get_mut(&city).unwrap();
    built
        .buildings
        .retain(|building| *building != crate::name!("art_museum"));
    built.buildings.push(crate::name!("archaeological_museum"));
    for origin in ["rome", "greece", "egypt"] {
        game.grant_great_work(0, "artifact", 1, origin);
    }
    let mut pieces = game.players[0].great_work_pieces.clone();
    assert_eq!(game.great_work_extras(0, city, &pieces), paid(1, 9.0, 9.0));
    pieces[2].creator = "rome".to_string();
    assert_eq!(game.great_work_extras(0, city, &pieces), paid(0, 0.0, 0.0));
}

/// `WC_Validate_GreatWorkObjects` offers all eight types, so the Heritage
/// Organization can double sculptures and leave portraits alone.
#[cfg(any())]
fn the_heritage_organization_names_one_type_of_art() {
    let law = |game: &Game, outcome: &str, target: &str| CongressEffect {
        resolution: "heritage_organization".to_string(),
        outcome: outcome.to_string(),
        target: target.to_string(),
        expires: game.turn + 20,
    };
    let (mut game, city) = museum_city();
    // In the museum: two sculptures, the second a repeat, and a landscape.
    for creator in ["Donatello", "Donatello", "Claude Monet"] {
        game.grant_great_work(0, "art", 3, creator);
    }
    let pieces = game.players[0].great_work_pieces.clone();
    let paid = |game: &Game, pct: f64| game.heritage_art_tourism(0, city, &pieces, pct);
    assert_eq!(paid(&game, 0.0), 0.0);
    for (target, tourism) in [
        ("sculpture", 3.0),
        ("landscape", 2.0),
        ("portrait", 0.0),
        ("writing", 0.0),
    ] {
        for (outcome, sign) in [("A", 1.0), ("B", -1.0)] {
            game.active_congress_effects = vec![law(&game, outcome, target)];
            assert_eq!(paid(&game, 0.0), sign * tourism, "{outcome} {target}");
            assert_eq!(game.great_work_tourism(0, "art"), 2.0);
        }
    }
    // The law's 100% is of the printed 2, and so is a Governor's, who loses his
    // with the rest where the law ends the kind.
    game.active_congress_effects = vec![law(&game, "A", "landscape")];
    assert_eq!(paid(&game, 100.0), 2.0);
    game.active_congress_effects = vec![law(&game, "B", "landscape")];
    assert_eq!(paid(&game, 100.0), -4.0);

    // Three sculptures by three artists are themed and pay 12.
    let (mut game, city) = museum_city();
    for creator in ["Donatello", "Edmonia Lewis", "Boris Orlovsky"] {
        game.grant_great_work(0, "art", 3, creator);
    }
    let pieces = game.players[0].great_work_pieces.clone();
    game.active_congress_effects = vec![law(&game, "B", "sculpture")];
    assert_eq!(game.heritage_art_tourism(0, city, &pieces, 0.0), -12.0);
}

fn hall(works: usize, museum: bool) -> Hall {
    Hall { works, museum }
}

/// The creators of each hall's works, once player 0's hang on turn `turn`.
fn hung(works: &[(&str, usize, &str, u32)], halls: &[Hall], turn: u32) -> Vec<Vec<String>> {
    let mut game = Game::new_full(2, 24, 16, 91_804, 200, 0, false);
    for (kind, era, creator, made) in works {
        game.turn = *made;
        game.grant_great_work(0, kind, *era, creator);
    }
    game.turn = turn;
    let pieces: Vec<&GreatWorkPiece> = game.players[0].great_work_pieces.iter().collect();
    let order = game.great_works_as_hung(&pieces, halls);
    assert_eq!(order.len(), pieces.len());
    for piece in &pieces {
        let count = |list: &[&GreatWorkPiece]| list.iter().filter(|other| *other == piece).count();
        assert_eq!(count(&order), count(&pieces), "{piece:?}");
    }
    let mut order = order.into_iter().map(|piece| piece.creator.clone());
    halls
        .iter()
        .map(|hall| order.by_ref().take(hall.works).collect())
        .collect()
}

#[cfg(any())]
fn works_of_three_artists_theme_as_many_museums() {
    let three = |artist: &'static str| [("art", 3, artist, 1); 3];
    let works = [
        three("Donatello"),
        three("Edmonia Lewis"),
        three("Boris Orlovsky"),
    ]
    .concat();
    let halls = [hall(3, true), hall(3, true), hall(3, true)];
    let sculptors = ["Donatello", "Edmonia Lewis", "Boris Orlovsky"];
    assert_eq!(hung(&works, &halls, 30), [sculptors; 3]);

    // No theme among a sculptor, a painter of portraits and one of landscapes:
    // still one by each, and the repeats go where they pay in full.
    let works = [
        three("Donatello"),
        three("Mary Cassatt"),
        [("art", 3, "Claude Monet", 1); 3],
    ]
    .concat();
    let halls = [hall(4, false), hall(3, true), hall(2, false)];
    let shown = hung(&works, &halls, 30);
    assert_eq!(shown[1], ["Donatello", "Mary Cassatt", "Claude Monet"]);
}

#[cfg(any())]
fn new_art_stays_where_it_was_made_for_ten_turns() {
    let three = |artist: &'static str, made: u32| [("art", 3, artist, made); 3];
    let works = [
        three("Donatello", 1),
        three("Edmonia Lewis", 5),
        three("Boris Orlovsky", 20),
    ]
    .concat();
    let halls = [hall(3, true), hall(3, true), hall(3, true)];
    let shown = hung(&works, &halls, 29);
    let two = ["Donatello", "Edmonia Lewis"];
    for museum in &shown[..2] {
        assert!(two
            .iter()
            .all(|artist| museum.iter().any(|by| by == artist)));
    }
    assert_eq!(shown[2], ["Boris Orlovsky"; 3]);
    let sculptors = ["Donatello", "Edmonia Lewis", "Boris Orlovsky"];
    assert_eq!(hung(&works, &halls, 30), [sculptors; 3]);

    // A third sculptor whose new work comes to a museum with room for it
    // completes the theme there.
    let works = [
        ("art", 3, "Donatello", 1),
        ("art", 3, "Donatello", 1),
        ("art", 3, "Edmonia Lewis", 5),
        ("art", 3, "Boris Orlovsky", 28),
    ];
    let shown = hung(&works, &[hall(1, false), hall(3, true)], 29);
    assert_eq!(shown[1], sculptors);
}

#[cfg(any())]
fn artifacts_are_only_swapped_between_full_museums() {
    let dig = |era: usize, origin: &'static str| ("artifact", era, origin, 1);
    let works = [
        dig(1, "rome"),
        dig(1, "greece"),
        dig(2, "rome"),
        dig(1, "egypt"),
        dig(2, "greece"),
        dig(2, "egypt"),
    ];
    let full = hung(&works, &[hall(3, true), hall(3, true)], 1);
    assert_eq!(full, [["rome", "greece", "egypt"]; 2]);
    // The second museum has room left: nothing leaves it, nothing comes in.
    let open = hung(&works[..5], &[hall(3, true), hall(2, true)], 1);
    assert_eq!(open[1], ["egypt", "greece"]);
}

#[cfg(any())]
fn the_empires_museums_pay_for_the_theme_and_the_hosts_housing_stands() {
    let (mut game, first) = museum_city();
    let far = game
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            game.wdist(**pos, game.cities[&first].pos) >= 5
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.city_at(**pos).is_none()
        })
        .map(|(pos, _)| *pos)
        .unwrap();
    let second = game.found_city_for(0, far, None);
    let square = game.cities[&second].owned_tiles[1];
    let built = game.cities.get_mut(&second).unwrap();
    built
        .districts
        .insert(crate::name!("theater_square"), square);
    built
        .buildings
        .extend([crate::name!("amphitheater"), crate::name!("art_museum")]);
    // The Palace has a slot for any work: seven works, one of them there.
    for artist in ["Donatello", "Edmonia Lewis"] {
        for _ in 0..3 {
            game.grant_great_work(0, "art", 3, artist);
        }
    }
    game.grant_great_work(0, "art", 3, "Boris Orlovsky");
    game.turn += game.rules.parameters.great_work_art_lock_time;
    let themed = |game: &Game| -> usize {
        game.housed_great_work_pieces_uncached(0)
            .iter()
            .map(|(city, pieces)| game.great_work_extras(0, *city, pieces).themed)
            .sum()
    };
    assert_eq!(themed(&game), 1);

    let housing = game.housed_great_works(0).as_ref().clone();
    game.observed_great_work_housing = Some(Arc::new(housing));
    assert_eq!(themed(&game), 0);
}

/// The host's own line for each hall, a second work by one artist: 1 in the
/// Palace, 0 in a Bank; and in full for a writer or a musician anywhere.
#[cfg(any())]
fn a_repeated_artist_pays_what_the_hall_says() {
    let (mut game, city) = museum_city();
    let mut kept = |kind: &str, creator: &str, hall: &str| {
        game.players[0].great_work_pieces.clear();
        for _ in 0..2 {
            game.grant_great_work(0, kind, 3, creator);
        }
        for piece in &mut game.players[0].great_work_pieces {
            piece.kept_in = Some(Name::new(hall));
        }
        let pieces = game.players[0].great_work_pieces.clone();
        game.great_work_extras(0, city, &pieces)
    };
    for (hall, culture, tourism) in [
        ("art_museum", -2.0, -1.0),
        ("palace", -2.0, -1.0),
        ("apadana", -2.0, -1.0),
        ("bank", -3.0, -2.0),
        ("national_history_museum", -3.0, -2.0),
        ("hermitage", 0.0, 0.0),
        ("queens_bibliotheque", 0.0, 0.0),
    ] {
        let paid = paid(0, culture, tourism);
        assert_eq!(kept("art", "Donatello", hall), paid, "{hall}");
        assert_eq!(kept("music", "Bach", hall), GreatWorkExtras::default());
        assert_eq!(kept("writing", "Homer", hall), GreatWorkExtras::default());
    }
}

/// Three works by one artist and no museum: a new artist hangs in the National
/// History Museum, which pays a repeat nothing, and the repeat in the Palace.
#[cfg(any())]
fn slots_for_any_work_take_a_new_artist_before_a_repeat() {
    let (mut game, city) = museum_city();
    let built = game.cities.get_mut(&city).unwrap();
    built
        .buildings
        .retain(|building| *building != crate::name!("art_museum"));
    built
        .buildings
        .push(crate::name!("national_history_museum"));
    for _ in 0..2 {
        game.grant_great_work(0, "art", 3, "Donatello");
    }
    let pay = |game: &Game| {
        let pieces = game.players[0].great_work_pieces.clone();
        game.great_work_extras(0, city, &pieces)
    };
    assert_eq!(pay(&game), paid(0, 0.0, 0.0));
    game.grant_great_work(0, "art", 3, "Donatello");
    assert_eq!(pay(&game), paid(0, -3.0, -2.0));
    game.grant_great_work(0, "art", 3, "Claude Monet");
    assert_eq!(pay(&game), paid(0, -3.0, -2.0));
}
