//! Every list that is used again in a test is compared with one made afresh, so a stale one
//! fails by itself (`is_audited`).

use super::*;

fn board() -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_full(2, 24, 16, 91_986, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    let around: Vec<Pos> = (game.cities[&city].owned_tiles.iter().copied())
        .filter(|&pos| pos != center)
        .collect();
    for pos in &around {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    (game, city, around)
}

fn work(game: &Game, city: u32) -> Vec<WorkTile> {
    let mut work = Vec::new();
    game.fill_work_tiles(&game.cities[&city], &mut None, None, None, &mut work);
    work
}

/// What the citizens get at `pos`. Every tile of the list pays what the board says.
fn food_and_production(game: &Game, city: u32, pos: Pos) -> (f64, f64) {
    let work = work(game, city);
    for tile in &work {
        assert_eq!(tile.yields, game.modeled_tile_yields(tile.pos));
    }
    let tile = work.iter().find(|tile| tile.pos == pos).unwrap();
    (tile.yields.food, tile.yields.production)
}

#[test]
#[should_panic(expected = "kept work tiles of city")]
fn a_list_is_used_again_while_nothing_changes() {
    let (game, city, _) = board();
    work(&game, city);
    LISTS.with(|lists| {
        let mut lists = lists.borrow_mut();
        lists.get_mut(&(game.rules.id(), city)).unwrap().tiles[0]
            .yields
            .food += 1.0;
    });
    work(&game, city);
}

#[test]
fn a_list_follows_the_ground_and_what_the_owner_learns() {
    let (mut game, city, around) = board();
    let pos = around[0];
    let bare = food_and_production(&game, city, pos);

    game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("mine"));
    let mined = food_and_production(&game, city, pos);
    assert!(mined.1 > bare.1);

    let before = game.tree_effect(0, "mine_production");
    for tech in ["apprenticeship", "industrialization"] {
        game.players[0].techs.insert(crate::name::Name::new(tech));
    }
    let more = game.tree_effect(0, "mine_production") - before;
    assert!(more > 0.0);
    assert_eq!(
        food_and_production(&game, city, pos),
        (mined.0, mined.1 + more)
    );

    game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    assert_eq!(food_and_production(&game, city, pos), bare);
}

/// Whether the list of `city` would be used again.
fn is_good(game: &Game, city: u32) -> bool {
    let city = &game.cities[&city];
    let bonuses = game.city_tile_bonuses(city, None);
    let asked = Asked::of(game, city);
    LISTS.with(|lists| {
        let mut lists = lists.borrow_mut();
        let kept = lists.get_mut(&(game.rules.id(), city.id)).unwrap();
        kept.holds(game, city, &asked, &bonuses)
    })
}

#[test]
fn what_pays_no_tile_leaves_the_list_as_it_is() {
    let (mut game, city, around) = board();
    let pos = around[0];
    work(&game, city);
    let owned = &game.cities[&city].owned_tiles;
    let abroad = (around.iter().flat_map(|&pos| game.nbrs(pos)))
        .find(|pos| !owned.contains(pos))
        .unwrap();
    game.map.tiles.get_mut(&pos).unwrap().road = 1;
    game.map.tiles.get_mut(&abroad).unwrap().owner_city = Some(city + 1);
    game.players[0].techs.insert(crate::name!("writing"));
    assert!(is_good(&game, city));

    game.map.tiles.get_mut(&pos).unwrap().hills = true;
    assert!(!is_good(&game, city));
    work(&game, city);
    assert!(is_good(&game, city));
}

#[test]
fn oil_that_a_great_person_shows_pays_at_once() {
    let (mut game, city, around) = board();
    let pos = around[0];
    let bare = food_and_production(&game, city, pos);
    game.map.tiles.get_mut(&pos).unwrap().resource = Some(crate::name!("oil"));
    assert_eq!(food_and_production(&game, city, pos), bare);

    (game.players[0].counters).insert("great_person:reveals_oil".to_string(), 1);
    assert!(food_and_production(&game, city, pos).1 > bare.1);
}

#[test]
fn two_copies_of_a_board_take_turns() {
    let (mut game, city, around) = board();
    let pos = around[0];
    let bare = food_and_production(&game, city, pos);
    let mut copy = game.clone();
    copy.map.tiles.get_mut(&pos).unwrap().hills = true;
    let far = game.map.tiles.values().last().unwrap().pos;
    game.map.tiles.get_mut(&far).unwrap().road = 1;
    for _ in 0..2 {
        assert_eq!(food_and_production(&game, city, pos), bare);
        assert_eq!(
            food_and_production(&copy, city, pos),
            (bare.0, bare.1 + 1.0)
        );
    }
}

#[test]
fn a_tile_in_a_drought_is_asked_each_time() {
    let (mut game, city, around) = board();
    let pos = around[0];
    let bare = food_and_production(&game, city, pos);
    game.map.tiles.get_mut(&pos).unwrap().drought = true;
    assert_eq!(
        food_and_production(&game, city, pos),
        (bare.0 - 1.0, bare.1)
    );
    let asked = work(&game, city);
    let asked = asked.iter().filter(|tile| tile.is_asked_afresh);
    assert_eq!(asked.map(|tile| tile.pos).collect::<Vec<_>>(), [pos]);
}

/// BBG's Chichen Itza pays the Rainforest of every city of its owner, and the ground of the
/// others stays as it was.
#[test]
fn a_wonder_that_pays_the_whole_empires_land_pays_the_other_cities_at_once() {
    let (mut game, city, around) = board();
    game.base_ruleset = BaseRuleset::Bbg;
    game.rules = Rules::base(BaseRuleset::Bbg);
    let pos = around[0];
    game.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("jungle"));
    let center = game.cities[&city].pos;
    let free = |game: &Game, at: Pos| {
        let tile = &game.map.tiles[&at];
        tile.owner_city.is_none() && !game.rules.terrains[&tile.terrain].water
    };
    let site = (game.map.tiles.keys().copied())
        .find(|&at| game.wdist(center, at) > 5 && free(&game, at))
        .unwrap();
    let sister = game.place_city(0, site, None);
    let bare = food_and_production(&game, city, pos);

    let plot = *(game.cities[&sister].owned_tiles.iter())
        .find(|&&at| at != site)
        .unwrap();
    let wonders = &mut game.cities.get_mut(&sister).unwrap().wonders;
    wonders.insert(crate::name!("chichen_itza"), plot);
    game.board_written();
    assert!(!is_good(&game, city));
    assert!(food_and_production(&game, city, pos).1 > bare.1);
}
