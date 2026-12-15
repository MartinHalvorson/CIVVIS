use super::*;

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn granary() -> Item {
    Item::Building {
        building: crate::name!("granary"),
    }
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: crate::name::Name::new(name),
    }
}

/// `players` majors, with barbarians when asked: our capital and a second
/// city 5-8 tiles off, every unit removed, turn 30, both queues idle, and 50
/// Production banked on each city's Monument so it finishes inside the cap.
/// Returns the game, the capital and the second city.
fn board(players: usize, barbarians: bool) -> (Game, u32, u32) {
    let mut game = Game::new_full(players, 32, 20, 936_431, 200, 0, barbarians);
    // Rome's Trajan's Column founds every city with a Monument.
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=8).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(0, *sites.first().expect("fixture: a second site"), None);
    let cities = game.player_city_ids(0);
    assert_eq!(cities.len(), 2, "fixture: two cities");
    let second = *cities.iter().find(|cid| **cid != capital).unwrap();
    game.turn = 30;
    game.current = 0;
    for cid in &cities {
        let city = game.cities.get_mut(cid).unwrap();
        city.queue.clear();
        city.production_progress
            .insert(Game::item_progress_key(&monument()), 50.0);
        assert!(
            game.can_produce(0, *cid, &monument()),
            "fixture: every city can build its Monument"
        );
    }
    (game, capital, second)
}

fn two_cities() -> (Game, u32, u32) {
    board(1, false)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_monument_first();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn queue(game: &mut Game, cid: u32, item: Item) {
    game.cities.get_mut(&cid).unwrap().queue = vec![item];
}

fn claim(ai: &AdvancedAi, game: &mut Game) {
    let plan = ai.assess(game, 0);
    ai.claim_opening_monuments(game, 0, &plan);
}

/// A land tile `distance` tiles from `from`, the lowest position first.
fn land_at(game: &Game, from: Pos, distance: i32) -> Pos {
    let mut spots: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| game.wdist(**pos, from) == distance && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    spots.sort();
    *spots
        .first()
        .expect("fixture: a land tile at that distance")
}

/// The defect: a city just founded sits idle through this claim and its
/// queue goes to the Granary, the Trader or a soldier. With the gene the
/// idle second city starts its Monument and the claim holds it; the capital
/// is not this claim's, and off nothing moves.
#[cfg(any())]
fn an_idle_city_opens_on_its_monument() {
    let (game, capital, second) = two_cities();

    let mut off = game.clone();
    claim(&AdvancedAi::new(), &mut off);
    assert_eq!(head(&off, second), None, "off: no claim");
    let plan = AdvancedAi::new().assess(&off, 0);
    queue(&mut off, second, monument());
    assert!(
        !AdvancedAi::new().opening_monument_holds(&off, 0, second, &plan, &monument()),
        "off: no hold"
    );

    let ai = armed();
    let mut on = game.clone();
    claim(&ai, &mut on);
    assert_eq!(head(&on, second), Some(monument()), "the Monument first");
    assert_eq!(head(&on, capital), None, "the capital is not claimed here");
    let plan = ai.assess(&on, 0);
    assert!(ai.opening_monument_holds(&on, 0, second, &plan, &monument()));
    assert!(
        !ai.opening_monument_holds(&on, 0, second, &plan, &unit("warrior")),
        "only the Monument is held"
    );
    queue(&mut on, capital, monument());
    assert!(
        !ai.opening_monument_holds(&on, 0, capital, &plan, &monument()),
        "the capital's Monument is the book's and the capital claim's"
    );
}

/// The claim displaces nothing, and a city with its Monument makes none.
#[cfg(any())]
fn a_working_queue_and_a_built_monument_are_left_alone() {
    let (game, _capital, second) = two_cities();
    let ai = armed();

    let mut busy = game.clone();
    queue(&mut busy, second, unit("warrior"));
    claim(&ai, &mut busy);
    assert_eq!(
        head(&busy, second),
        Some(unit("warrior")),
        "a working queue finishes its head first"
    );

    let mut built = game.clone();
    built
        .cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("monument"));
    claim(&ai, &mut built);
    assert_eq!(head(&built, second), None, "built: nothing to claim");
}

/// A city attacked within four turns, the plan's threatened city, a city
/// with an at-war major's soldier within the threat radius and one with a
/// barbarian raider in its home ring make no claim and hold none.
#[cfg(any())]
fn a_city_in_danger_makes_no_claim() {
    let ai = armed();

    let (game, _capital, second) = two_cities();
    let mut attacked = game.clone();
    attacked.cities.get_mut(&second).unwrap().last_attacked = attacked.turn;
    claim(&ai, &mut attacked);
    assert_eq!(head(&attacked, second), None, "attacked: no claim");
    queue(&mut attacked, second, monument());
    let plan = ai.assess(&attacked, 0);
    assert!(
        !ai.opening_monument_holds(&attacked, 0, second, &plan, &monument()),
        "attacked: no hold"
    );

    let mut plan = ai.assess(&game, 0);
    assert!(ai.opening_monument_item(&game, 0, second, &plan).is_some());
    plan.threatened_city = Some(second);
    assert!(
        ai.opening_monument_item(&game, 0, second, &plan).is_none(),
        "the plan's threatened city: no claim"
    );

    let (mut war, _capital, second) = board(2, false);
    let post = land_at(&war, war.cities[&second].pos, 2);
    war.record_contact(0, 1);
    war.at_war.insert((0, 1));
    war.spawn_unit("warrior", 1, post);
    let plan = ai.assess(&war, 0);
    assert!(
        ai.opening_monument_item(&war, 0, second, &plan).is_none(),
        "an at-war major's soldier two tiles off: no claim"
    );

    let (mut raided, _capital, second) = board(1, true);
    let barbarians = raided.barb_pid.expect("fixture: a barbarian player");
    let post = land_at(&raided, raided.cities[&second].pos, 2);
    let plan = ai.assess(&raided, 0);
    assert!(ai
        .opening_monument_item(&raided, 0, second, &plan)
        .is_some());
    raided.spawn_unit("warrior", barbarians, post);
    assert!(
        ai.opening_monument_item(&raided, 0, second, &plan)
            .is_none(),
        "a barbarian raider two tiles off: no claim"
    );
}

/// The host's own quote decides the cap: a Monument it prices at eight turns
/// is claimed, one at thirty is not (the cap is twenty at Standard).
#[cfg(any())]
fn a_monument_past_the_cap_is_not_claimed() {
    for (turns, claimed) in [(8.0, true), (30.0, false)] {
        let (mut game, _capital, second) = two_cities();
        std::sync::Arc::make_mut(&mut game.host_buildable).insert(
            second,
            [(
                Game::production_block_key(&monument()),
                crate::game::HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(turns),
                },
            )]
            .into_iter()
            .collect(),
        );
        claim(&armed(), &mut game);
        assert_eq!(
            head(&game, second) == Some(monument()),
            claimed,
            "a {turns}-turn Monument"
        );
    }
}

/// The bound Granary claim takes a Monument's queue. Live, Deity
/// (`civvis-t11-20261211T192702Z`): Thessalonica started its Monument the
/// turn it was founded (36), the Granary took the queue at turn 41 and the
/// Monument came back at turn 62. With the gene the Granary leaves the
/// Monument the city opened on.
#[cfg(any())]
fn the_bound_granary_leaves_the_opening_monument() {
    let (mut game, _capital, second) = two_cities();
    game.players[0].techs.insert(crate::name!("pottery"));
    let housing = game.city_housing(&game.cities[&second]);
    game.cities.get_mut(&second).unwrap().pop = (housing.ceil() as i32).max(2);
    // The host's menu prices both, so neither reading depends on the tiles.
    std::sync::Arc::make_mut(&mut game.host_buildable).insert(
        second,
        [
            (
                Game::production_block_key(&monument()),
                crate::game::HostMenuEntry {
                    cost: Some(60.0),
                    turns: Some(8.0),
                },
            ),
            (
                Game::production_block_key(&granary()),
                crate::game::HostMenuEntry {
                    cost: Some(65.0),
                    turns: Some(6.0),
                },
            ),
        ]
        .into_iter()
        .collect(),
    );
    game.cities
        .get_mut(&second)
        .unwrap()
        .production_progress
        .clear();
    queue(&mut game, second, monument());

    let mut stock = AdvancedAi::new();
    stock.enable_granary_claims_the_bound_queue();
    let plan = stock.assess(&game, 0);
    assert!(
        stock.bound_granary_item(&game, 0, second, &plan).is_some(),
        "fixture: the second city is housing-bound with a Granary in reach"
    );
    let mut taken = game.clone();
    stock.claim_bound_granaries(&mut taken, 0, &plan);
    assert_eq!(
        head(&taken, second),
        Some(granary()),
        "off: the Granary takes the Monument's queue"
    );

    let mut ai = armed();
    ai.enable_granary_claims_the_bound_queue();
    let plan = ai.assess(&game, 0);
    let mut kept = game.clone();
    ai.claim_bound_granaries(&mut kept, 0, &plan);
    assert_eq!(
        head(&kept, second),
        Some(monument()),
        "on: the Monument the city opened on keeps its queue"
    );
}

/// The early Settler floor's own test board (`early_settler_floor/tests.rs`):
/// a founded capital and a second city four to six tiles away, both idle at
/// population 4, every unit removed, turn 20. Returns the game, the capital
/// and the second city.
fn floor_board() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("fixture: a legal second site");
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    game.turn = 20;
    game.current = 0;
    (game, capital, second)
}

/// The early Settler floor takes a building's queue for its Settler; with
/// the gene the city finishes the Monument it opened on, and the floor asks
/// no Settler of it.
#[cfg(any())]
fn the_settler_floor_leaves_the_opening_monument() {
    let (mut game, capital, second) = floor_board();
    // The capital's Walls keep its queue, so the floor's only city is the
    // second one; half the Monument is paid, so it is inside the cap and
    // more than a turn from done.
    queue(
        &mut game,
        capital,
        Item::Building {
            building: crate::name!("walls"),
        },
    );
    game.cities
        .get_mut(&second)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&monument()), 30.0);
    queue(&mut game, second, monument());
    let settler = |game: &Game, cid: u32| head(game, cid) == Some(unit("settler"));

    let mut stock = AdvancedAi::new();
    stock.enable_early_settler_floor();
    let plan = stock.assess(&game, 0);
    let mut taken = game.clone();
    stock.claim_early_settler_floor(&mut taken, 0, &plan);
    assert!(
        settler(&taken, second),
        "off: the floor's Settler takes the Monument's queue"
    );

    let mut ai = armed();
    ai.enable_early_settler_floor();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.opening_monument_holds(&game, 0, second, &plan, &monument()),
        "fixture: the second city still wants its Monument"
    );
    let mut kept = game.clone();
    ai.claim_early_settler_floor(&mut kept, 0, &plan);
    assert_eq!(
        head(&kept, second),
        Some(monument()),
        "on: the Monument finishes first"
    );
    assert!(
        !settler(&kept, capital),
        "the capital's Walls keep their queue"
    );
}

/// In the claim chain the Monument takes a new city's idle queue ahead of
/// the bound Granary, and stands aside when the gene is off.
#[cfg(any())]
fn the_chain_gives_an_idle_city_its_monument_before_the_granary() {
    let (mut game, _capital, second) = two_cities();
    game.players[0].techs.insert(crate::name!("pottery"));
    let housing = game.city_housing(&game.cities[&second]);
    game.cities.get_mut(&second).unwrap().pop = (housing.ceil() as i32).max(2);

    let mut stock = AdvancedAi::new();
    stock.enable_granary_claims_the_bound_queue();
    let plan = stock.assess(&game, 0);
    let mut off = game.clone();
    stock.run_idle_queue_claims(&mut off, 0, &plan);
    assert_ne!(head(&off, second), Some(monument()), "off: no Monument");

    let mut ai = armed();
    ai.enable_granary_claims_the_bound_queue();
    let plan = ai.assess(&game, 0);
    let mut on = game.clone();
    ai.run_idle_queue_claims(&mut on, 0, &plan);
    assert_eq!(
        head(&on, second),
        Some(monument()),
        "on: the Monument first"
    );
}

/// The live hint never runs `BasicAi::cities`, so inside the opening book it
/// asks the capital's Monument itself. The stock governor names the Monument
/// on this bare board too, so each arm is read on the hint's own step: the
/// idle capital past its first build takes its Monument; with the gene off,
/// before the first build, past the book, for another city or in reach of a
/// war it asks nothing.
#[cfg(any())]
fn the_live_hint_asks_the_capital_monument_inside_the_book() {
    let (mut game, capital, second) = two_cities();
    game.turn = 5;
    let ask = |gene: bool, book_pos: usize, cid: u32, in_reach_of_war: bool| {
        let mut ai = if gene { armed() } else { AdvancedAi::new() };
        ai.base.book_pos = book_pos;
        let mut board = game.clone();
        ai.hint_opening_monument(&mut board, 0, cid, in_reach_of_war)
    };
    assert_eq!(
        ask(true, 1, capital, false),
        Some(monument()),
        "inside the book"
    );
    assert_eq!(ask(false, 1, capital, false), None, "off");
    assert_eq!(ask(true, 0, capital, false), None, "before the first build");
    assert_eq!(ask(true, 4, capital, false), None, "past the book");
    assert_eq!(ask(true, 1, second, false), None, "another city");
    assert_eq!(
        ask(true, 1, capital, true),
        None,
        "a city the war can reach"
    );

    // Wired into the hint itself.
    let mut ai = armed();
    ai.base.book_pos = 1;
    ai.plan = Some(ai.assess(&game, 0));
    assert_eq!(
        ai.preview_live_production(&game, 0, capital),
        Some(monument()),
        "the capital's hint inside the book"
    );
}
