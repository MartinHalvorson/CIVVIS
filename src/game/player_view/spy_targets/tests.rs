use super::*;

/// Our Spy, idle in a known rival city with a Campus and a Commercial Hub,
/// whose owner has a technology we lack.
fn a_spy_abroad() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in [0, 1] {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    game.place_city(0, (8, 12), None);
    let theirs = game.place_city(1, (20, 12), None);
    game.record_contact(0, 1);
    let scout = game.spawn_test_unit("scout", 0, (19, 12));
    game.refresh_player_visibility(0);
    game.remove_unit(scout);
    game.refresh_player_visibility(0);
    // Built since we last saw the place.
    for (district, pos) in [("campus", (21, 12)), ("commercial_hub", (20, 13))] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(theirs);
        tile.district = Some(Name::new(district));
        let city = game.cities.get_mut(&theirs).unwrap();
        city.districts.insert(Name::new(district), pos);
    }
    game.players[1].techs.insert(crate::name!("writing"));
    let spy = game.next_id;
    game.next_id += 1;
    game.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(theirs),
            ready_turn: game.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    (game, theirs, spy)
}

fn missions(board: &Game, spy: u32) -> Vec<(String, Pos)> {
    board
        .legal_spy_actions(0, spy)
        .into_iter()
        .filter_map(|action| match action {
            Action::SpyMission {
                mission, target, ..
            } => Some((mission, target)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_spy_is_offered_what_the_board_would_let_it_do() {
    let (game, theirs, spy) = a_spy_abroad();
    let view = game.player_decision_view(0);
    let offered = missions(&view, spy);
    assert!(offered.contains(&("steal_tech_boost".to_string(), (21, 12))));
    assert!(offered.contains(&("siphon_funds".to_string(), (20, 13))));
    assert_eq!(offered, missions(&game, spy));
    let city = &view.cities[&theirs];
    assert!(view.spy_screen_shows(city, crate::name!("campus")));
    assert!(!view.spy_screen_shows(city, crate::name!("theater_square")));
    assert_eq!(view.spy_screen_districts(city), 2);
    // The planner's own record of the city, which its yields are read from,
    // is as it was.
    assert!(city.districts.is_empty());
}

#[test]
fn nothing_to_steal_and_nothing_standing_is_not_offered() {
    let (mut game, theirs, spy) = a_spy_abroad();
    game.players[0].techs.insert(crate::name!("writing"));
    game.map.tiles.get_mut(&(20, 13)).unwrap().pillaged = true;
    let view = game.player_decision_view(0);
    let offered = missions(&view, spy);
    assert!(offered
        .iter()
        .all(|(mission, _)| mission != "steal_tech_boost" && mission != "siphon_funds"));
    assert_eq!(offered, missions(&game, spy));
    // The screen still draws the pillaged Hub.
    assert!(view.spy_screen_shows(&view.cities[&theirs], crate::name!("commercial_hub")));
}

#[test]
fn only_a_seat_with_a_spy_and_no_host_reads_the_screen() {
    let (mut game, theirs, spy) = a_spy_abroad();
    assert!(game.player_decision_view(1).spy_dossiers.is_empty());
    let unseen = game.place_city(1, (30, 12), None);
    let known = game.player_decision_view(0).spy_dossiers;
    assert!(known.contains_key(&theirs) && !known.contains_key(&unseen));
    game.host_observed = Arc::new([(8, 12)].into_iter().collect());
    assert!(game.player_decision_view(0).spy_dossiers.is_empty());
    game.host_observed = Default::default();
    game.spies.remove(&spy);
    assert!(game.player_decision_view(0).spy_dossiers.is_empty());
}
