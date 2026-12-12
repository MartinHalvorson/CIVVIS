use super::*;
use crate::ai::advanced::early_settler_floor::EARLY_SETTLER_FLOOR_STANDARD_TURN;

/// A founded capital and a second city 12 or more tiles from it, both idle
/// at population 4 with every unit removed, at `turn`.
fn two_far_cities(turn: u32) -> (Game, u32, u32) {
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
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|site| game.wdist(*site, home) >= 12)
        .collect();
    sites.sort_by_key(|site| (game.wdist(*site, home), *site));
    let mut second = None;
    for site in sites {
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
    let second = second.expect("a legal second site 12 or more tiles out");
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    game.turn = turn;
    (game, capital, second)
}

/// The claims' own production estimate for a Settler in `cid`.
fn settler_turns(game: &Game, cid: u32) -> f64 {
    let item = AdvancedAi::early_settler_item();
    game.host_production_turns(cid, &item).unwrap_or_else(|| {
        game.item_cost_for_city(0, cid, &item) / game.city_yields(cid).production.max(0.5)
    })
}

/// Blocks every city site within `radius` of `near` that lies more than
/// five tiles from `keep`, so the city at `near` must walk for its seat while
/// the city at `keep` keeps its own.
fn block_sites(game: &mut Game, near: Pos, keep: Pos, radius: i32) {
    let blocked: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|tile| game.wdist(*tile, near) <= radius && game.wdist(*tile, keep) > 5)
        .collect();
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).extend(blocked);
}

fn settler_city(game: &Game) -> Option<u32> {
    game.player_city_ids(0).into_iter().find(|cid| {
        matches!(
            game.cities[cid].queue.first(),
            Some(Item::Unit { unit }) if *unit == "settler"
        )
    })
}

/// Off (the default) nothing is priced: the floor ranks by production turns.
#[test]
fn ships_off_and_prices_nothing() {
    let ai = AdvancedAi::new();
    assert!(!ai.settler_trains_nearest_its_seat);
    let (game, capital, _) = two_far_cities(20);
    let from = game.cities[&capital].pos;
    assert_eq!(ai.settler_founding_turns_from(&game, 0, from, 7.0), None);
    let mut armed = AdvancedAi::new();
    armed.enable_settler_trains_nearest_its_seat();
    assert!(armed.settler_trains_nearest_its_seat);
    armed.disable_settler_trains_nearest_its_seat();
    assert!(!armed.settler_trains_nearest_its_seat);
}

/// The walk costs a turn a tile on top of the production turns, and a city
/// with no site in reach is priced one tile past the radius.
#[test]
fn the_walk_is_a_turn_a_tile_and_no_seat_is_past_the_radius() {
    let (mut game, capital, _second) = two_far_cities(20);
    let from = game.cities[&capital].pos;
    let seat = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|tile| game.wdist(*tile, from) == 5)
        .expect("a tile five out");
    assert_eq!(
        AdvancedAi::settler_seat_founding_turns(&game, from, 3.0, seat),
        3.0 + 5.0 * SETTLER_SEAT_WALK_TURNS_PER_TILE
    );
    let mut ai = AdvancedAi::new();
    ai.enable_settler_trains_nearest_its_seat();
    let priced = ai
        .settler_founding_turns_from(&game, 0, from, 3.0)
        .expect("priced with the gene on");
    assert!(
        priced >= 3.0 + 4.0,
        "the nearest legal seat is four tiles out: {priced}"
    );
    // Every site within the radius, the second city's included.
    let in_reach: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|tile| game.wdist(*tile, from) <= SETTLER_SEAT_WALK_RADIUS)
        .collect();
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).extend(in_reach);
    assert_eq!(
        ai.settler_founding_turns_from(&game, 0, from, 3.0),
        Some(3.0 + (SETTLER_SEAT_WALK_RADIUS + 1) as f64 * SETTLER_SEAT_WALK_TURNS_PER_TILE),
        "no site within the radius"
    );
    // The ranking: sooner wins, a tie goes to the lower city id.
    assert!(AdvancedAi::settler_founds_sooner(5.0, 9, None));
    assert!(AdvancedAi::settler_founds_sooner(5.0, 9, Some((6.0, 1))));
    assert!(!AdvancedAi::settler_founds_sooner(6.0, 1, Some((5.0, 9))));
    assert!(AdvancedAi::settler_founds_sooner(5.0, 1, Some((5.0, 9))));
    assert!(!AdvancedAi::settler_founds_sooner(5.0, 9, Some((5.0, 1))));
}

/// The early floor: the city that trains soonest has its free land far
/// away, the slower city has a seat at its gates. Off, the floor trains in
/// the faster city; on, in the city that founds sooner, the walk included.
#[test]
fn the_early_floor_trains_where_the_settler_founds_soonest() {
    let (base, capital, second) = two_far_cities(20);
    assert!(base.turn < base.standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN));
    let (fast, slow) = if settler_turns(&base, capital) <= settler_turns(&base, second) {
        (capital, second)
    } else {
        (second, capital)
    };
    let mut floor = AdvancedAi::new();
    floor.enable_early_settler_floor();
    let mut armed = floor.clone();
    armed.enable_settler_trains_nearest_its_seat();
    let mut found = false;
    for radius in 4..=SETTLER_SEAT_WALK_RADIUS {
        let mut game = base.clone();
        let (near, keep) = (game.cities[&fast].pos, game.cities[&slow].pos);
        block_sites(&mut game, near, keep, radius);
        let key = |cid: u32| {
            armed
                .settler_founding_turns_from(
                    &game,
                    0,
                    game.cities[&cid].pos,
                    settler_turns(&game, cid),
                )
                .unwrap()
        };
        if key(slow) >= key(fast) {
            continue;
        }
        found = true;
        let mut off = game.clone();
        let plan = floor.assess(&off, 0);
        floor.claim_early_settler_floor(&mut off, 0, &plan);
        assert_eq!(
            settler_city(&off),
            Some(fast),
            "off: the faster producer trains it"
        );
        let mut on = game.clone();
        let plan = armed.assess(&on, 0);
        armed.claim_early_settler_floor(&mut on, 0, &plan);
        assert_eq!(
            settler_city(&on),
            Some(slow),
            "on: the city that founds sooner trains it ({:.1} against {:.1})",
            key(slow),
            key(fast)
        );
        break;
    }
    assert!(
        found,
        "some blocked radius puts the faster city's seat out of reach"
    );
}

/// The holdable-land claim: the same choice among cities that each have a
/// holdable seat. Off, the faster producer; on, the city that founds sooner.
#[test]
fn the_holdable_land_claim_trains_where_the_settler_founds_soonest() {
    let turn = Game::new_full(1, 32, 20, 936_221, 200, 0, false)
        .standard_duration(EARLY_SETTLER_FLOOR_STANDARD_TURN);
    let (base, capital, second) = two_far_cities(turn);
    let (fast, slow) = if settler_turns(&base, capital) <= settler_turns(&base, second) {
        (capital, second)
    } else {
        (second, capital)
    };
    let mut holdable = AdvancedAi::new();
    holdable.enable_holdable_land_keeps_settling();
    let mut armed = holdable.clone();
    armed.enable_settler_trains_nearest_its_seat();
    let mut found = false;
    for radius in 4..SETTLER_SEAT_WALK_RADIUS {
        let mut game = base.clone();
        let (near, keep) = (game.cities[&fast].pos, game.cities[&slow].pos);
        block_sites(&mut game, near, keep, radius);
        let threats = AdvancedAi::holdable_land_threats(&game, 0);
        let seat_key = |cid: u32| {
            let from = game.cities[&cid].pos;
            armed
                .holdable_land_seat(&game, 0, from, 0, &threats)
                .ok()
                .map(|(seat, _)| {
                    AdvancedAi::settler_seat_founding_turns(
                        &game,
                        from,
                        settler_turns(&game, cid),
                        seat,
                    )
                })
        };
        let (Some(fast_key), Some(slow_key)) = (seat_key(fast), seat_key(slow)) else {
            continue;
        };
        if slow_key >= fast_key {
            continue;
        }
        found = true;
        let mut off = game.clone();
        let plan = holdable.assess(&off, 0);
        holdable.claim_holdable_land_settler(&mut off, 0, &plan);
        assert_eq!(
            settler_city(&off),
            Some(fast),
            "off: the faster producer trains it"
        );
        let mut on = game.clone();
        let plan = armed.assess(&on, 0);
        armed.claim_holdable_land_settler(&mut on, 0, &plan);
        assert_eq!(
            settler_city(&on),
            Some(slow),
            "on: the city that founds sooner trains it ({slow_key:.1} against {fast_key:.1})"
        );
        break;
    }
    assert!(
        found,
        "some blocked radius leaves both cities a seat, the faster one farther"
    );
}
