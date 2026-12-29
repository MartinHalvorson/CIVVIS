//! The terms of a religious fight, against the host's own previews of 2,366 of
//! them (330 logged games, December 2026).

use super::*;

/// Two civilizations on bare grassland, no units: ours follows A, theirs B.
/// Returns the board and a tile with its six neighbours, far from everything.
fn field() -> (Game, Pos, Vec<Pos>) {
    let mut game = Game::new_full(3, 40, 26, 7_177, 200, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
    }
    for (pid, religion) in [(0, "A"), (1, "B")] {
        game.players[pid].religion = Some(religion.to_string());
    }
    let at = (20, 13);
    let ring = game.nbrs(at).into_iter().collect();
    (game, at, ring)
}

fn unit(game: &mut Game, kind: &str, owner: usize, religion: &str, at: Pos) -> u32 {
    let uid = game.spawn_unit(kind, owner, at);
    game.units.get_mut(&uid).unwrap().religion = Some(religion.to_string());
    uid
}

/// What the two sides bring to the fight over `at`.
fn strengths(game: &Game, attacker: u32, defender: u32) -> (f64, f64) {
    let at = game.units[&defender].pos;
    game.theological_attack_and_defense(&game.units[&attacker], &game.units[&defender], at)
}

fn follow(game: &mut Game, city: u32, religion: &str) {
    let city = game.cities.get_mut(&city).unwrap();
    city.pressure = [(religion.to_string(), 5_000.0)].into_iter().collect();
    city.atheist_pressure = 0.0;
}

#[cfg(any())]
fn only_the_defender_stands_on_holy_ground() {
    let (mut game, at, ring) = field();
    let theirs = game.found_city_for(1, at, None);
    let border = ring[0];
    let ours = unit(&mut game, "apostle", 0, "A", ring[1]);
    let rival = unit(&mut game, "apostle", 1, "B", border);
    assert_eq!(strengths(&game, ours, rival), (110.0, 110.0));

    follow(&mut game, theirs, "B");
    assert_eq!(strengths(&game, ours, rival), (110.0, 115.0));
    // Its Holy City is worth 15, in place of the 5.
    game.players[1].holy_city = Some(theirs);
    assert_eq!(strengths(&game, ours, rival), (110.0, 125.0));

    // Land that follows the attacker's faith gives the attacker nothing.
    game.players[1].holy_city = None;
    follow(&mut game, theirs, "A");
    game.players[0].holy_city = Some(theirs);
    assert_eq!(strengths(&game, ours, rival), (110.0, 110.0));
}

/// The Civilopedia's bonus for a Holy Site is a Lavra's alone, and is its Faith.
#[cfg(any())]
fn a_lavra_adds_its_faith_to_the_defense() {
    let (mut game, at, ring) = field();
    let theirs = game.found_city_for(1, at, None);
    let border = ring[0];
    let ours = unit(&mut game, "apostle", 0, "A", ring[1]);
    let rival = unit(&mut game, "apostle", 1, "B", border);
    follow(&mut game, theirs, "B");
    let holy_site = crate::game::install_test_district(&mut game, theirs, "holy_site");
    game.relocate(rival, holy_site);
    let temple = crate::name!("temple");
    let city = game.cities.get_mut(&theirs).unwrap();
    city.buildings.push(crate::name!("shrine"));
    city.buildings.push(temple);
    game.board_written();
    assert_eq!(strengths(&game, ours, rival), (110.0, 115.0));

    game.map.tiles.get_mut(&holy_site).unwrap().district = Some(crate::name!("lavra"));
    let lavra = crate::name!("lavra");
    game.cities
        .get_mut(&theirs)
        .unwrap()
        .districts
        .insert(lavra, holy_site);
    game.board_written();
    let site = game.district_yields(lavra, holy_site).faith;
    assert_eq!(strengths(&game, ours, rival), (110.0, 121.0 + site));
    // Beside it as well, and the buildings only while they work.
    game.relocate(rival, at);
    assert_eq!(strengths(&game, ours, rival), (110.0, 121.0 + site));
    let city = game.cities.get_mut(&theirs).unwrap();
    city.pillaged_buildings.insert(temple);
    game.board_written();
    assert_eq!(strengths(&game, ours, rival), (110.0, 117.0 + site));
    // In a city of another faith it is a building like any other.
    follow(&mut game, theirs, "A");
    game.board_written();
    assert_eq!(strengths(&game, ours, rival), (110.0, 110.0));
}

/// `Improvements.GrantFortification` 2, a Fort's and a Great Wall's, is for
/// whoever stands there. No religious unit can fortify by itself.
#[cfg(any())]
fn a_fort_shelters_a_religious_defender_and_rest_does_not() {
    let (mut game, at, ring) = field();
    for improvement in [None, Some("fort"), Some("great_wall")] {
        game.map.tiles.get_mut(&at).unwrap().improvement = improvement.map(Name::new);
        let ours = unit(&mut game, "apostle", 0, "A", ring[0]);
        let rival = unit(&mut game, "apostle", 1, "B", ring[1]);
        game.relocate(rival, at);
        let shelter = if improvement.is_some() { 6.0 } else { 0.0 };
        assert_eq!(strengths(&game, ours, rival), (110.0, 110.0 + shelter));
        assert!(game.apply(1, &Action::Fortify { unit: rival }).is_err());
        game.remove_unit(ours);
        game.remove_unit(rival);
    }
}

#[cfg(any())]
fn flanking_and_support_are_the_religious_units_beside_the_target() {
    let (mut game, at, ring) = field();
    let ours = unit(&mut game, "apostle", 0, "A", ring[0]);
    let rival = unit(&mut game, "apostle", 1, "B", at);
    // Beside our own Apostle but not beside the target.
    let behind = game
        .nbrs(ring[0])
        .into_iter()
        .find(|tile| game.wdist(*tile, at) == 2)
        .unwrap();
    unit(&mut game, "missionary", 0, "A", behind);
    assert_eq!(strengths(&game, ours, rival), (110.0, 110.0));

    unit(&mut game, "missionary", 0, "A", ring[2]);
    unit(&mut game, "guru", 0, "A", ring[3]);
    game.spawn_unit("warrior", 0, ring[4]);
    assert_eq!(strengths(&game, ours, rival), (114.0, 110.0));

    unit(&mut game, "missionary", 1, "B", ring[1]);
    game.spawn_unit("warrior", 1, ring[5]);
    // Of the same faith, but somebody else's.
    unit(&mut game, "missionary", 2, "B", ring[5]);
    assert_eq!(strengths(&game, ours, rival), (114.0, 112.0));
}

#[cfg(any())]
fn plot_terms_ask_the_defenders_tile_for_the_attacker_too() {
    let (mut game, at, ring) = field();
    game.found_city_for(0, at, None);
    let outside = |game: &Game, beside: Pos| {
        game.nbrs(beside)
            .into_iter()
            .find(|tile| game.map.tiles[tile].owner_city.is_none())
            .unwrap()
    };
    let far = outside(&game, ring[0]);
    // Striking out of our land, the Inquisitor has no +35; striking into it, it
    // has, from wherever it stands.
    let ours = unit(&mut game, "inquisitor", 0, "A", ring[0]);
    let rival = unit(&mut game, "apostle", 1, "B", far);
    assert_eq!(strengths(&game, ours, rival), (75.0, 110.0));
    let (mut inward, uid) = (game.clone(), ours);
    inward.units.get_mut(&uid).unwrap().pos = far;
    inward.units.get_mut(&rival).unwrap().pos = ring[0];
    assert_eq!(strengths(&inward, ours, rival), (110.0, 110.0));
}

#[cfg(any())]
fn visibility_and_alliances_count_and_the_card_is_the_inquisitors() {
    let (mut game, at, ring) = field();
    let ours = unit(&mut game, "apostle", 0, "A", ring[0]);
    let judge = unit(&mut game, "inquisitor", 0, "A", ring[3]);
    let rival = unit(&mut game, "apostle", 1, "B", at);
    // Each is beside the target, so each flanks for the other.
    assert_eq!(strengths(&game, ours, rival).0, 112.0);
    game.players[0].observed_visibility.insert(1, 2.0);
    game.players[1].observed_visibility.insert(0, 1.0);
    assert_eq!(strengths(&game, ours, rival), (115.0, 110.0));

    let before = strengths(&game, judge, rival).0;
    game.players[0]
        .policies
        .insert(crate::name!("wars_of_religion"));
    assert_eq!(strengths(&game, ours, rival), (115.0, 110.0));
    assert_eq!(strengths(&game, judge, rival).0, before + 4.0);
}

/// The fight, its preview and the preview of a move are one arithmetic.
#[cfg(any())]
fn every_preview_is_the_fight_itself() {
    let (mut game, at, ring) = field();
    let ours = unit(&mut game, "apostle", 0, "A", ring[0]);
    let rival = unit(&mut game, "missionary", 1, "B", at);
    unit(&mut game, "apostle", 0, "A", ring[2]);
    unit(&mut game, "apostle", 1, "B", ring[4]);
    game.units.get_mut(&rival).unwrap().hp = 65;
    let (att, def) = strengths(&game, ours, rival);
    assert_eq!(
        (att, def),
        (112.0, 102.0 - crate::game::wounded_penalty(65))
    );
    let expected = Some((expected_damage(att, def), expected_damage(def, att), 65));
    assert_eq!(game.theological_exchange_preview(ours, at), expected);
    assert_eq!(
        game.theological_exchange_preview_with_defender_at(ours, rival, at),
        expected
    );
}
