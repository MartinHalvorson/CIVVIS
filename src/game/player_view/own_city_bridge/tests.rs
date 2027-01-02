use super::*;

/// Two civilizations that have met, on grass and out of each other's sight, a
/// city each. Seat 0 is to act.
fn two_empires() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 40, 24, 86_943, 200, 0, false);
    for pid in 0..2 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    for tile in game.map.tiles.values_mut() {
        let mut grass = crate::world::Tile::new(tile.pos);
        grass.terrain = crate::name!("grassland");
        *tile = grass;
    }
    let home = game.found_city_for(0, (8, 12), None);
    let abroad = game.found_city_for(1, (26, 12), None);
    game.record_contact(0, 1);
    game.board_written();
    (game, home, abroad)
}

fn plot_of(game: &Game, city: u32) -> Pos {
    let city = &game.cities[&city];
    *city.owned_tiles.iter().find(|&&at| at != city.pos).unwrap()
}

/// Whether seat 0's view takes the yields of `city` from the board. Where it
/// does, they must be the view's own.
fn takes(game: &Game, view: &Game, city: u32) -> bool {
    let bridge = OwnCityBridge::open(game, view, 0, false, false, None);
    let takes = bridge.is_some_and(|bridge| {
        bridge.routes_pay_the_same(view, city) && bridge.land_pays_the_same(view, city)
    });
    if takes {
        assert_eq!(game.city_yields_model(city), view.city_yields_model(city));
    }
    takes
}

#[test]
fn a_resource_nobody_has_discovered_does_not_part_the_two() {
    let (mut game, home, _) = two_empires();
    let plot = plot_of(&game, home);
    game.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("oil"));
    assert!(!game.resource_visible_to(0, "oil"));
    let mut view = game.player_decision_view(0);
    assert_eq!(view.map.tiles[&plot].resource, None);
    assert!(takes(&game, &view, home));

    // A plot the view has otherwise wrong parts them.
    view.map.tiles.get_mut(&plot).unwrap().hills = true;
    assert!(!takes(&game, &view, home));
}

/// Stanislaw's land is paid by the buildings of any Encampment beside it, and the view
/// knows no other player's.
#[test]
fn a_rivals_encampment_beside_stanislaws_land_parts_the_two() {
    let (mut game, home, abroad) = two_empires();
    game.base_ruleset = BaseRuleset::CplPractice;
    game.players[0].civ = "Poland".to_string();
    Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_JFD_STANISLAW".to_string());
    assert!(game.encampments_pay_the_land(0));
    let mut plots = game.cities[&home].owned_tiles.clone();
    plots.retain(|&at| at != game.cities[&home].pos);
    for plot in &plots {
        game.map.tiles.get_mut(plot).unwrap().improvement = Some(crate::name!("farm"));
    }
    let fort = (game.nbrs(plots[0]).into_iter())
        .find(|at| !game.cities[&home].owned_tiles.contains(at))
        .unwrap();
    game.map.tiles.get_mut(&fort).unwrap().owner_city = Some(abroad);
    // The view knows the city and none of its buildings.
    game.spawn_unit("scout", 0, (25, 12));
    let view = game.player_decision_view(0);
    assert!(takes(&game, &view, home));

    game.map.tiles.get_mut(&fort).unwrap().district = Some(crate::name!("encampment"));
    let rival = game.cities.get_mut(&abroad).unwrap();
    rival.owned_tiles.push(fort);
    rival.districts.insert(crate::name!("encampment"), fort);
    rival.buildings.push(crate::name!("barracks"));
    let view = game.player_decision_view(0);
    assert!(view.cities[&abroad].buildings.is_empty());
    assert!(!takes(&game, &view, home));

    // Another leader's land is not paid by it.
    Arc::make_mut(&mut game.observed_leader_types).remove(&0);
    let view = game.player_decision_view(0);
    assert!(takes(&game, &view, home));
}

/// A Stadium pays the Ice Hockey Rinks beside it, and the view knows no other player's.
#[test]
fn a_rivals_stadium_beside_a_rink_parts_the_two() {
    let (mut game, home, abroad) = two_empires();
    let plot = plot_of(&game, home);
    let site = (game.nbrs(plot).into_iter())
        .find(|at| !game.cities[&home].owned_tiles.contains(at))
        .unwrap();
    let complex = crate::name!("entertainment_complex");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    (tile.owner_city, tile.district) = (Some(abroad), Some(complex));
    let rival = game.cities.get_mut(&abroad).unwrap();
    rival.owned_tiles.push(site);
    rival.districts.insert(complex, site);
    rival.buildings.push(crate::name!("stadium"));
    game.cities.get_mut(&home).unwrap().pop = 12;
    // The view knows the city and none of its buildings.
    game.spawn_unit("scout", 0, (25, 12));
    let view = game.player_decision_view(0);
    assert!(view.cities[&abroad].buildings.is_empty());
    assert!(takes(&game, &view, home));

    game.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("ice_hockey_rink"));
    let view = game.player_decision_view(0);
    assert!(!takes(&game, &view, home));
}

#[test]
fn a_resource_the_view_should_show_parts_the_two() {
    let (mut game, home, _) = two_empires();
    let plot = plot_of(&game, home);
    game.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("wheat"));
    let mut view = game.player_decision_view(0);
    assert!(takes(&game, &view, home));
    view.map.tiles.get_mut(&plot).unwrap().resource = None;
    assert!(!takes(&game, &view, home));
}

#[test]
fn a_temple_out_of_sight_parts_only_the_city_it_reaches() {
    let (mut game, home, abroad) = two_empires();
    let plot = plot_of(&game, home);
    game.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("farm"));
    let far = game.cities[&abroad].pos;
    for (temple, reached) in [(far, false), (plot, true)] {
        let wonders = &mut game.cities.get_mut(&abroad).unwrap().wonders;
        wonders.insert(crate::name!("temple_artemis"), temple);
        let view = game.player_decision_view(0);
        assert_eq!(game.cities.temple_of_artemis(), Some(temple));
        assert_eq!(view.cities.temple_of_artemis(), None);
        assert_eq!(takes(&game, &view, home), !reached);
    }
}

#[test]
fn a_city_state_that_fell_out_of_sight_parts_the_two_where_it_holds_envoys() {
    for envoys in [0, 1] {
        let mut game = Game::new_full(2, 40, 24, 86_943, 200, 1, false);
        let settler = game.player_unit_ids(0)[0];
        let home = game.found_city_for(0, game.units[&settler].pos, None);
        let minor = game.players.iter().position(|p| p.is_city_state()).unwrap();
        game.record_contact(0, minor);
        // The first to meet a city-state has an Envoy there.
        game.players[0].envoys.clear();
        game.players[0].envoys.push((minor, envoys));
        let mut view = game.player_decision_view(0);
        let bridge = |view: &Game| OwnCityBridge::open(&game, view, 0, false, false, None);
        assert!(bridge(&view).is_some());
        let paid = view.city_yields_model(home);
        view.players[minor].alive = false;
        assert_eq!(bridge(&view).is_none(), envoys > 0);
        assert_eq!(view.city_yields_model(home) != paid, envoys > 0);
    }
}

#[test]
fn an_alliance_parts_the_two_only_where_it_pays_a_city() {
    let (mut game, home, abroad) = two_empires();
    for (kind, level, open) in [
        ("research", 3, true),
        ("economic", 2, true),
        ("economic", 3, false),
    ] {
        let alliance = AllianceState {
            kind: kind.to_string(),
            points: 0.0,
            level,
            ends: game.turn + 30,
        };
        game.players[0].alliances.insert(1, alliance);
        let view = game.player_decision_view(0);
        assert_eq!(takes(&game, &view, home), open, "{kind} {level}");
    }

    // A Trade Route brings the alliance's pay, whoever sent it.
    game.players[0].alliances.get_mut(&1).unwrap().level = 1;
    for (origin, dest, owner) in [(home, abroad, 0), (abroad, home, 1)] {
        game.routes = vec![TradeRoute {
            origin,
            dest,
            owner,
            ends: game.turn + 20,
        }];
        let view = game.player_decision_view(0);
        assert!(!takes(&game, &view, home));
    }
}

#[test]
fn the_view_takes_over_what_the_board_kept_of_the_city() {
    let (mut game, home, _) = two_empires();
    game.keep_rival_yields(true);
    game.keep_own_yields(true);
    let yields = game.city_yields(home);
    let plan = game.city_citizen_plan(home);
    let mut view = game.player_decision_view(0);
    view.keep_rival_yields(true);
    view.keep_own_yields(true);
    let bridge = OwnCityBridge::open(&game, &view, 0, false, false, None).unwrap();
    let mut known = [None];
    let split = view.luxury_split_in_memo(0);
    bridge.take_the_boards_answers(&view, &[home], &[yields], &split, None, &mut known);
    assert_eq!(known, [Some(yields)]);
    let held = view.query_memo.own_yields.borrow();
    assert_eq!(held.yields.get(&home), Some(&yields));
    assert_eq!(held.plans.get(&home), Some(&plan));
}

/// Has the bridge tell the view of `home`, and returns whether the view then has what the
/// city makes ahead of its routes. Its yields must be those a copy works out by itself.
fn takes_all_but_the_routes(game: &Game, view: &Game, home: u32) -> bool {
    let (_board, _view) = (game.query_memo(), view.query_memo());
    let yields = game.city_yields(home);
    let bridge = OwnCityBridge::open(game, view, 0, false, true, None).unwrap();
    let mut known = [None];
    let split = view.luxury_split_in_memo(0);
    bridge.take_the_boards_answers(view, &[home], &[yields], &split, None, &mut known);
    assert_eq!(known, [None]);
    let takes = view.memo.before_routes.get(&home).is_some();
    let fresh = view.clone().city_yields_model(home);
    assert_eq!(view.city_yields_model(home), fresh);
    takes
}

#[test]
fn where_only_routes_part_the_two_the_view_takes_the_rest() {
    let (mut game, home, abroad) = two_empires();
    game.players[0].civ = "Egypt".to_string();
    game.routes = vec![route(&game, abroad, home, 1)];
    let mut view = game.player_decision_view(0);
    assert_ne!(game.city_yields_model(home), view.city_yields_model(home));
    assert!(takes_all_but_the_routes(&game, &view, home));

    // Not where its land parts them too.
    let plot = plot_of(&game, home);
    view.map.tiles.get_mut(&plot).unwrap().hills = true;
    assert!(!takes_all_but_the_routes(&game, &view, home));
}

/// A view that has what `home` makes ahead of its routes, and has been asked for the yields of
/// one of its two districts.
fn a_view_that_keeps_one_district_of_two() -> (Game, Game, u32) {
    let (mut game, home, abroad) = two_empires();
    game.players[0].civ = "Egypt".to_string();
    game.routes = vec![route(&game, abroad, home, 1)];
    let plots = game.nbrs(game.cities[&home].pos);
    for (district, &at) in ["campus", "holy_site"].into_iter().zip(&plots) {
        let district = Name::new(district);
        game.map.tiles.get_mut(&at).unwrap().district = Some(district);
        let city = game.cities.get_mut(&home).unwrap();
        city.districts.insert(district, at);
    }
    game.board_written();
    let mut view = game.player_decision_view(0);
    view.keep_rival_yields(true);
    view.keep_own_yields(true);
    assert!(takes_all_but_the_routes(&game, &view, home));
    let _ = view
        .query_memo
        .own_yields
        .borrow_mut()
        .district_yields
        .remove(&home);
    view.district_yields(crate::name!("campus"), plots[0]);
    let kept = |view: &Game| view.query_memo.own_yields.borrow().district_yields[&home].len();
    assert_eq!(kept(&view), 1);
    (game, view, home)
}

#[test]
fn a_view_may_keep_some_of_a_citys_districts() {
    let (game, view, home) = a_view_that_keeps_one_district_of_two();
    let own = [(home, view.clone().city_yields(home))];
    game.compare_own_yields(&view, 0, &own, true);
}

#[test]
#[should_panic(expected = "keeps (\"campus\"")]
fn a_district_kept_with_other_yields_is_found() {
    let (game, view, home) = a_view_that_keeps_one_district_of_two();
    let own = [(home, view.clone().city_yields(home))];
    let mut held = view.query_memo.own_yields.borrow_mut();
    held.district_yields.get_mut(&home).unwrap()[0].2.science += 1.0;
    drop(held);
    game.compare_own_yields(&view, 0, &own, true);
}

/// A city short of Food places its citizens by what its routes bring.
#[test]
fn a_city_its_routes_feed_is_worked_out_where_they_are_not_known() {
    let (mut game, home, _) = two_empires();
    let sister = game.found_city_for(0, (8, 18), None);
    // On grass each citizen feeds itself, and where all plots are worked nobody has a choice.
    for plot in game.cities[&home].owned_tiles.clone() {
        game.map.tiles.get_mut(&plot).unwrap().terrain = crate::name!("plains");
    }
    let mut answers = BTreeSet::new();
    for pop in 1..=16 {
        game.cities.get_mut(&home).unwrap().pop = pop;
        game.routes = vec![route(&game, home, sister, 0)];
        game.board_written();
        let mut view = game.player_decision_view(0);
        view.routes.clear();
        view.board_written();
        let by_routes = {
            let _memo = game.query_memo();
            game.city_yields_model(home);
            let before = game.memo.before_routes.get(&home).unwrap();
            before.placed_by_routes
        };
        let takes = takes_all_but_the_routes(&game, &view, home);
        assert_eq!(takes, !by_routes, "{pop} citizens");
        answers.insert(takes);
    }
    assert_eq!(
        answers.len(),
        2,
        "fixture: a city that is fed, and one that is not"
    );
}

/// Reyna, settled in `city`, is paid for each foreign route that enters or crosses it.
fn settle_reyna(game: &mut Game, city: u32) {
    game.turn = 20;
    let established = GovernorState {
        city: Some(city),
        assigned_turn: 1,
        disabled_until: 0,
        promotions: BTreeSet::from(["foreign_exchange".to_string()]),
    };
    let roster = &mut game.players[0].governor_roster;
    roster.insert("reyna".into(), established);
}

#[test]
fn a_route_that_crosses_the_city_unseen_parts_the_two_for_reyna() {
    let (mut game, home, abroad) = two_empires();
    let beyond = game.found_city_for(1, (26, 20), None);
    let across = game.cities[&home].pos;
    game.routes = vec![route(&game, abroad, beyond, 1)];
    for reyna in [false, true] {
        if reyna {
            settle_reyna(&mut game, home);
        }
        for (tile, crosses) in [((20, 16), false), (across, true)] {
            game.route_ways = vec![RouteWay {
                trader: None,
                origin: abroad,
                dest: beyond,
                share: 0,
                tiles: vec![tile, game.cities[&beyond].pos],
            }];
            let view = game.player_decision_view(0);
            assert_eq!(
                game.foreign_routes_through(&game.cities[&home]) > 0.0,
                crosses
            );
            assert_eq!(view.foreign_routes_through(&view.cities[&home]), 0.0);
            let parted = game.city_yields_model(home) != view.city_yields_model(home);
            assert_eq!(parted, reyna && crosses);
            assert_eq!(takes(&game, &view, home), !parted);
        }
    }
}

fn route(game: &Game, origin: u32, dest: u32, owner: usize) -> TradeRoute {
    TradeRoute {
        origin,
        dest,
        owner,
        ends: game.turn + 20,
    }
}

/// The view knows no route of another player's. One that ends in the city parts the two
/// only where the city is paid for it.
#[test]
fn a_foreign_route_to_the_city_parts_the_two_only_where_it_pays() {
    type Pays = fn(&mut Game, u32);
    let ways: [(&str, Pays, bool); 5] = [
        ("nothing", |_, _| {}, false),
        ("Reyna", settle_reyna, true),
        (
            "Cleopatra",
            |game, _| game.players[0].civ = "Egypt".to_string(),
            true,
        ),
        (
            "a Great Merchant",
            |game, city| {
                let city = game.cities.get_mut(&city).unwrap();
                city.great_person_foreign_route_gold = 2.0;
            },
            true,
        ),
        (
            "the University of Sankore",
            |game, city| {
                let plot = plot_of(game, city);
                let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
                wonders.insert(crate::name!("university_of_sankore"), plot);
            },
            true,
        ),
    ];
    for (what, pay, parts) in ways {
        let (mut game, home, abroad) = two_empires();
        pay(&mut game, home);
        assert!(takes(&game, &game.player_decision_view(0), home), "{what}");
        game.routes = vec![route(&game, abroad, home, 1)];
        let view = game.player_decision_view(0);
        assert!(view.routes.is_empty());
        let parted = game.city_yields_model(home) != view.city_yields_model(home);
        assert_eq!(parted, parts, "{what}");
        assert_eq!(takes(&game, &view, home), !parts, "{what}");
    }
}

/// A route is paid by the districts of the city it goes to. The view has of those what the
/// player has seen.
#[test]
fn a_route_abroad_parts_the_two_only_where_its_end_pays_more_than_is_known() {
    let (mut game, home, abroad) = two_empires();
    game.spawn_unit("scout", 0, (25, 12));
    game.routes = vec![route(&game, home, abroad, 0)];
    let mut view = game.player_decision_view(0);
    assert_eq!(view.routes.len(), 1);
    assert!(takes(&game, &view, home));

    // One the player does not know of.
    let plot = plot_of(&game, abroad);
    let campus = crate::name!("campus");
    let city = game.cities.get_mut(&abroad).unwrap();
    city.districts.insert(campus, plot);
    assert_ne!(game.city_yields_model(home), view.city_yields_model(home));
    assert!(!takes(&game, &view, home));

    let city = view.cities.get_mut(&abroad).unwrap();
    city.districts.insert(campus, plot);
    assert!(takes(&game, &view, home));

    // Nor is a route to a city the view does not hold.
    view.cities.remove(&abroad);
    assert!(!takes(&game, &view, home));
}

/// A Mound of seat 0's on a plot of seat 1's: its Amenity is the Capital's.
fn mound_abroad(game: &mut Game, city: u32) -> Pos {
    let plot = plot_of(game, city);
    let tile = game.map.tiles.get_mut(&plot).unwrap();
    tile.improvement = Some(crate::name!("mound"));
    tile.improvement_owner = Some(0);
    game.players[0].improved_abroad.push(plot);
    plot
}

#[test]
fn a_mound_abroad_pillaged_unseen_parts_the_capital() {
    let (mut game, home, abroad) = two_empires();
    let mound = mound_abroad(&mut game, abroad);
    let mut view = game.player_decision_view(0);
    for (seen, takes_it) in [
        (game.map.tiles[&mound], true),
        (game.map.tiles[&mound], false),
    ] {
        let tile = view.map.tiles.get_mut(&mound).unwrap();
        *tile = seen;
        tile.pillaged = !takes_it;
        assert_eq!(takes(&game, &view, home), takes_it);
    }
}

#[test]
fn a_reading_of_a_capital_follows_its_mound_abroad() {
    let (mut game, home, abroad) = two_empires();
    let mound = mound_abroad(&mut game, abroad);
    let mut moved = false;
    for pop in 1..12 {
        game.cities.get_mut(&home).unwrap().pop = pop;
        let mut seen = Vec::new();
        for pillaged in [false, true] {
            game.map.tiles.get_mut(&mound).unwrap().pillaged = pillaged;
            let view = game.player_decision_view(1);
            let (science, _) = game.public_science_and_culture(0);
            let (modeled, _) = view.public_science_and_culture(0);
            let adjustment = view.observed_yield_adjustments[&0].science;
            assert_eq!(adjustment, science - modeled, "{pop} Citizens");
            seen.push(science);
        }
        moved |= seen[0] != seen[1];
    }
    assert!(moved, "the Amenity never told");
}
