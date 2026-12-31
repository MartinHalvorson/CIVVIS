//! A view follows a city that is founded, found, captured or gone by changing that
//! city's tiles in place.
use super::*;
use crate::rng::Rng;
use serde_json::Value;

/// All that is kept of `pid`'s last view beside the view itself.
fn kept(game: &Game, pid: usize) -> impl PartialEq + std::fmt::Debug {
    let cache = game.query_memo.public_city_rates.borrow();
    let kept = cache.view_tiles[pid]
        .as_ref()
        .expect("a view was asked for");
    (
        (kept.view_cities.clone(), kept.redacted.clone()),
        kept.unseen_border_tiles.clone(),
        (
            kept.foreign_spaceports.clone(),
            kept.foreign_defending_districts.clone(),
        ),
        (
            kept.unseen_major_borders.clone(),
            kept.unseen_major_border_indices.clone(),
        ),
        (
            kept.closed_borders.clone(),
            kept.closed_border_indices.clone(),
        ),
        (kept.unknown_indices.clone(), {
            let mut known = kept.known_indices.clone();
            known.sort_unstable();
            known
        }),
    )
}

/// Where two views' documents differ, and what each says there. A kept view may say an
/// older turn for when a tile was last seen (`Game::hide_own_locked_resources`), which no
/// planner reads.
fn compare(one: &Value, other: &Value, at: &str, differing: &mut Vec<String>) {
    match (one, other) {
        (Value::Object(one), Value::Object(other)) if one.keys().eq(other.keys()) => {
            for (key, value) in one.iter().filter(|(key, _)| *key != "seen_turn") {
                compare(value, &other[key], &format!("{at}/{key}"), differing);
            }
        }
        (Value::Array(one), Value::Array(other)) if one.len() == other.len() => {
            for (index, (one, other)) in one.iter().zip(other).enumerate() {
                compare(one, other, &format!("{at}/{index}"), differing);
            }
        }
        _ if one != other => differing.push(format!("{at}: {one} and {other}")),
        _ => {}
    }
}

/// Four AIs play, and between their turns cities are captured, and kept or razed. Every
/// view, changed in place, is the one a board without a kept view builds.
#[test]
fn a_view_that_follows_its_cities_is_the_one_built_from_scratch() {
    let mut game = Game::new_with(GameOptions::new(4, 32, 22, 90_003, 400, 4));
    let mut ais = crate::ai::AdvancedAi::fleet(&game);
    let mut rng = Rng::new(90_004);
    let mut last: [Option<(crate::world::TileGrid, Vec<_>)>; 4] = Default::default();
    let (mut in_place, mut captured, mut razed) = (0, 0, 0);
    while game.turn < 70 && game.winner.is_none() {
        let pid = game.current;
        if pid == 0 && game.turn > 25 && game.turn % 3 == 0 {
            let cities: Vec<(u32, usize)> = game
                .cities
                .values()
                .filter(|city| game.players[city.owner].is_major() && !city.is_capital)
                .map(|city| (city.id, city.owner))
                .collect();
            if !cities.is_empty() {
                let (city, owner) = cities[rng.below(cities.len())];
                let taker = (owner + 1 + rng.below(3)) % 4;
                if game.players[taker].alive {
                    game.capture_city(city, taker);
                    if cities.len() > 1
                        && rng.below(3) == 0
                        && game.do_raze_city(taker, city).is_ok()
                    {
                        razed += 1;
                    } else {
                        game.do_keep_city(taker, city).unwrap();
                        captured += 1;
                    }
                }
            }
        }
        for seat in 0..4 {
            let view = game.player_decision_view(seat);
            // A copied board keeps no views.
            let bare = game.clone();
            let fresh = bare.player_decision_view(seat);
            for (was, is) in fresh.map.tiles.values().zip(view.map.tiles.values()) {
                assert!(
                    was.same_contents(is),
                    "seat {seat} on turn {}: {} and {}",
                    game.turn,
                    serde_json::to_string(was).unwrap(),
                    serde_json::to_string(is).unwrap()
                );
            }
            assert_eq!(
                kept(&game, seat),
                kept(&bare, seat),
                "seat {seat} on turn {}",
                game.turn
            );
            if seat == pid && game.turn % 4 == 0 {
                let [from_scratch, followed] =
                    [&fresh, &view].map(|view| serde_json::to_value(view).unwrap());
                let mut differing = Vec::new();
                compare(&from_scratch, &followed, "", &mut differing);
                assert!(
                    differing.is_empty(),
                    "seat {seat} on turn {}: {differing:?}",
                    game.turn
                );
            }
            // One that no tile in sight names any more may stay on the kept list.
            let unseen = |game: &Game| {
                let cache = game.query_memo.public_city_rates.borrow();
                let kept = cache.view_tiles[seat].as_ref();
                kept.unwrap().unseen_border_cids.clone()
            };
            let listed = unseen(&game);
            assert!(unseen(&bare).iter().all(|city| listed.contains(city)));
            let cities: Vec<(u32, usize)> = view
                .cities
                .values()
                .map(|city| (city.id, city.owner))
                .collect();
            let tiles = view.map.tiles.clone();
            if let Some((before, had)) = last[seat].replace((tiles, cities.clone())) {
                let followed = view.map.tiles.single_writes_since_state(before.state_id());
                in_place += usize::from(followed.is_some() && had != cities);
            }
        }
        crate::ai::Ai::take_turn(&mut ais[pid], &mut game, pid);
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
    }
    assert!(
        captured > 3 && razed > 0 && in_place > 20,
        "{in_place} views followed a changed city, {captured} captured and {razed} razed"
    );
}

#[test]
fn the_changed_cities_are_those_in_one_list_or_held_by_another() {
    let changed = |before: &[(u32, usize)], now: &[(u32, usize)]| changed_cities(before, now);
    let before = [(2, 0), (4, 1), (7, 1), (9, 3)];
    assert_eq!(changed(&before, &before), Vec::<u32>::new());
    assert_eq!(changed(&before, &[]), [2, 4, 7, 9]);
    assert_eq!(changed(&[], &before), [2, 4, 7, 9]);
    let now = [(1, 0), (2, 0), (7, 0), (9, 3), (12, 2)];
    assert_eq!(changed(&before, &now), [1, 4, 7, 12]);
}
