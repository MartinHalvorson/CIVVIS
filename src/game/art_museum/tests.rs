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
        extras(&[("art", "Hasegawa Tohaku"), ("art", "Hasegawa Tohaku")]),
        paid(0, -2.0, 1.0)
    );
    assert_eq!(
        person_key("LOC_GREAT_PERSON_INDIVIDUAL_KAMAL_UD_DIN_BEHZAD_NAME"),
        person_key("Kamal ud-Din Behzad")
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
        piece.in_art_museum = Some(true);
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
    // A Governor who doubles the flat rate has that doubled as well.
    game.active_congress_effects = vec![law(&game, "A", "landscape")];
    assert_eq!(paid(&game, 100.0), 4.0);

    // Three sculptures by three artists are themed and pay 12.
    let (mut game, city) = museum_city();
    for creator in ["Donatello", "Edmonia Lewis", "Boris Orlovsky"] {
        game.grant_great_work(0, "art", 3, creator);
    }
    let pieces = game.players[0].great_work_pieces.clone();
    game.active_congress_effects = vec![law(&game, "B", "sculpture")];
    assert_eq!(game.heritage_art_tourism(0, city, &pieces, 0.0), -12.0);
}
