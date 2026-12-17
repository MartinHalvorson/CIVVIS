use super::super::early_settler_floor::EARLY_SETTLER_FLOOR_STANDARD_TURN;
use super::super::holdable_land_keeps_settling::HOLDABLE_LAND_PAYBACK_STANDARD_TURNS;
use super::*;

/// A founded capital and a second city four to six tiles away, both idle at
/// population 4, every unit removed, on Online turn 40 of a 200-turn game.
fn two_idle_cities() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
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
    let second = second.expect("a legal second site");
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    game.turn = 40;
    (game, capital, second)
}

/// `no-city-limit` on a `target` seat, with or without the gene.
fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_no_city_limit();
    if gene {}
    ai
}

fn settlers_queued(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                game.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "settler"
            )
        })
        .collect()
}

/// A soldier on each city, so the army has a body for every city.
fn garrison(game: &mut Game) {
    for cid in game.player_city_ids(0) {
        let pos = game.cities[&cid].pos;
        game.spawn_unit("warrior", 0, pos);
    }
}

fn head(game: &mut Game, cid: u32, item: Item) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.queue.push(item);
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// A city within eight tiles of a charted rival city is a frontier city.
#[test]
fn a_frontier_city_is_one_near_a_rival_city() {
    let (game, capital, _) = two_idle_cities();
    let home = game.cities[&capital].pos;
    let at = |tiles: i32| {
        game.map
            .tiles
            .keys()
            .copied()
            .find(|pos| game.wdist(*pos, home) == tiles)
            .expect("fixture: a tile that far")
    };
    let near = at(SCORE_EXPANDS_FRONTIER_TILES);
    let far = at(SCORE_EXPANDS_FRONTIER_TILES + 1);
    assert!(AdvancedAi::score_expands_on_the_frontier(
        &game,
        &[far, near],
        home
    ));
    assert!(!AdvancedAi::score_expands_on_the_frontier(
        &game,
        &[far],
        home
    ));
    assert!(!AdvancedAi::score_expands_on_the_frontier(&game, &[], home));
}
