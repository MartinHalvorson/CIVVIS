//! [`KeptThreatReach`]: a threat flood kept past a unit's write must be the
//! flood a fresh one draws, and is kept exactly while no unit it read moved.

use super::*;

/// An all-plains map, an interior tile of it, and a tile at least seven
/// steps away (a warrior's flood and its two-tile margin end at four).
fn plains_game(seed: u64) -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 24, 16, seed, 40, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.hills = false;
        tile.road = 0;
        tile.owner_city = None;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|position| game.wdisk(**position, 4).len() == 61)
        .expect("the map has an interior tile");
    let far = *game
        .map
        .tiles
        .keys()
        .find(|position| {
            game.wdist(**position, center) >= 8
                && game
                    .nbrs(**position)
                    .into_iter()
                    .any(|n| game.wdist(n, center) >= 7)
        })
        .expect("the map has a far tile");
    (game, center, far)
}

fn kept_epoch(game: &Game, uid: u32) -> Option<u64> {
    game.query_memo
        .threat_reaches
        .borrow()
        .reaches
        .get(&uid)
        .map(|entry| entry.units_epoch)
}

#[test]
fn a_kept_threat_reach_outlives_a_step_far_away_and_not_one_beside_it() {
    let (mut game, center, far) = plains_game(64_810);
    let mover = game.spawn_unit("warrior", 1, center);
    let walker = game.spawn_unit("warrior", 0, far);
    game.at_war.insert((0, 1));
    // Already met, so the walker's sight sweeps write nothing but sight.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let first = game.threat_reach(mover);
    assert_eq!(first, game.threat_reach_flood(mover, center));

    let step = game
        .nbrs(far)
        .into_iter()
        .find(|n| game.wdist(*n, center) >= 7)
        .expect("a step that stays far");
    game.relocate(walker, step);
    let epoch = game.units.vision_epoch();
    assert_eq!(game.threat_reach(mover), first);
    assert_eq!(
        kept_epoch(&game, mover),
        Some(epoch),
        "a step seven tiles off reads as no step to the flood, so it is kept"
    );

    let beside = game
        .nbrs(center)
        .into_iter()
        .flat_map(|n| game.nbrs(n))
        .find(|n| game.wdist(*n, center) == 2)
        .expect("a tile two steps out");
    game.relocate(walker, beside);
    let after = game.threat_reach(mover);
    assert_eq!(after, game.threat_reach_flood(mover, center));
    assert_ne!(
        after, first,
        "an enemy two tiles off throws its zone of control across the flood"
    );
    let kept = game.query_memo.threat_reaches.borrow();
    assert!(
        kept.reaches[&mover]
            .occupants
            .iter()
            .any(|unit| unit.id == walker),
        "the flood taken again keeps the enemy it now reads"
    );
}

#[test]
fn a_write_to_the_mover_itself_drops_its_kept_reach() {
    let (mut game, center, _) = plains_game(64_811);
    let mover = game.spawn_unit("warrior", 1, center);
    let first = game.threat_reach(mover);
    game.units.get_mut(&mover).unwrap().zoc_stopped = true;
    let after = game.threat_reach(mover);
    assert!(
        after.is_empty(),
        "a unit stopped by a zone of control floods nowhere"
    );
    assert_ne!(after, first);
    assert_eq!(after, game.threat_reach_flood(mover, center));
}

#[test]
fn a_sight_sweep_moves_the_seat_counter_but_not_the_one_beyond_sight() {
    let (mut game, center, _) = plains_game(64_812);
    let mover = game.spawn_unit("warrior", 1, center);
    let first = game.threat_reach(mover);
    let (epoch, beyond) = (game.players.epoch(), game.players.epoch_beyond_sight());

    game.players.sight_mut(0).explored.insert(center);
    assert_ne!(
        game.players.epoch(),
        epoch,
        "every seat write moves the roster counter"
    );
    assert_eq!(
        game.players.epoch_beyond_sight(),
        beyond,
        "a write to sight memory alone leaves the narrower counter"
    );
    let units_epoch = game.units.vision_epoch();
    assert_eq!(game.threat_reach(mover), first);
    assert_eq!(kept_epoch(&game, mover), Some(units_epoch));

    game.players.get_mut(0).unwrap().gold += 1.0;
    assert_ne!(game.players.epoch_beyond_sight(), beyond);
    assert_eq!(game.threat_reach(mover), first);
}

#[test]
fn a_kept_reachable_answer_outlives_a_far_step_and_not_a_move_of_its_own() {
    let (mut game, center, far) = plains_game(64_813);
    let mover = game.spawn_unit("warrior", 1, center);
    let walker = game.spawn_unit("warrior", 0, far);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.units.get_mut(&mover).unwrap().moves_left = 2.0;
    let first = game.reachable(mover);
    assert!(!first.is_empty());

    let step = game
        .nbrs(far)
        .into_iter()
        .find(|n| game.wdist(*n, center) >= 7)
        .expect("a step that stays far");
    game.relocate(walker, step);
    let epoch = game.units.vision_epoch();
    assert_eq!(game.reachable(mover), first);
    let kept_at = game.query_memo.threat_reaches.borrow().stops[&mover].units_epoch;
    assert_eq!(kept_at, epoch, "a far step leaves the answer kept");

    let beside = game.nbrs(center).into_iter().next().expect("a neighbour");
    game.spawn_unit("warrior", 1, beside);
    let after = game.reachable(mover);
    assert!(
        !after.contains(&beside),
        "one of its own on the stacking layer is no place to stop"
    );
    assert_ne!(after, first);

    game.units.get_mut(&mover).unwrap().moves_left = 0.0;
    let spent = game.reachable(mover);
    let best = game.flow(mover, center, 0.0);
    let fresh = game.stops_in(mover, center, best.into_iter().map(|(pos, _)| pos));
    assert_eq!(spent, fresh, "a unit with no moves left asks afresh");
}

/// A live deal between the two seats, offering `offer` for nothing.
fn deal(game: &Game, id: u32, offer: DealItems) -> ActiveTradeDeal {
    ActiveTradeDeal {
        id,
        from: 0,
        to: 1,
        offer,
        request: DealItems::default(),
        started: game.turn,
        ends: game.turn + 30,
    }
}

/// ★ The flood reads trade deals only through `has_open_borders`. A deal
/// that grants no open borders (Gold, luxuries, Great Works) leaves every
/// kept flood standing; one that opens borders drops them all. Either way
/// the answer is the one a fresh flood draws.
#[test]
fn only_a_deal_that_opens_borders_drops_the_kept_floods() {
    let (mut game, center, _) = plains_game(64_815);
    let mover = game.spawn_unit("warrior", 1, center);
    game.threat_reach(mover);
    game.reachable(mover);

    let mut luxuries = DealItems {
        gold_per_turn: 3.0,
        ..DealItems::default()
    };
    luxuries.resources.insert("silk".to_string(), 1);
    luxuries.great_works.insert("great_work_1".to_string(), 1);
    let trade = deal(&game, 90, luxuries);
    game.active_trade_deals.push(trade);
    assert_eq!(
        game.threat_reach(mover),
        game.threat_reach_flood(mover, center)
    );
    assert!(
        game.query_memo
            .threat_reaches
            .borrow()
            .stops
            .contains_key(&mover),
        "a deal that opens no border is no input to the flood"
    );

    let opened = deal(
        &game,
        91,
        DealItems {
            open_borders: true,
            ..DealItems::default()
        },
    );
    game.active_trade_deals.push(opened);
    assert_eq!(
        game.threat_reach(mover),
        game.threat_reach_flood(mover, center)
    );
    assert!(
        game.query_memo.threat_reaches.borrow().stops.is_empty(),
        "open borders granted leave no kept answer standing"
    );

    game.reachable(mover);
    game.active_trade_deals[1].ends += 1;
    game.threat_reach(mover);
    assert!(
        game.query_memo.threat_reaches.borrow().stops.is_empty(),
        "nor does a grant whose end moved"
    );
}

#[test]
fn a_host_fact_the_flood_reads_drops_every_kept_flood() {
    let (mut game, center, _) = plains_game(64_814);
    let mover = game.spawn_unit("warrior", 1, center);
    game.threat_reach(mover);
    game.reachable(mover);
    let beside = game.nbrs(center).into_iter().next().expect("a neighbour");
    game.closed_borders.insert(beside);
    game.threat_reach(mover);
    let kept = game.query_memo.threat_reaches.borrow();
    assert!(
        kept.stops.is_empty(),
        "a closed border the host reports leaves no kept answer standing"
    );
}
