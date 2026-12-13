use super::super::opportunistic_war::RAID_WAR_MIN_VALUE;
use super::super::VictoryTarget;
use super::{AdvancedAi, RAID_EDGE, RAID_EDGE_MIN_VALUE};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use crate::Pos;
use std::sync::Arc;

const TAG: &str = "army-edge-raids-the-neighbour";

/// Two majors at peace in the Classical era of a game with Diplomatic
/// Victory off, every land tile plains and explored. We hold two cities and
/// one Warrior two tiles from the rival's capital, which works `mines`
/// unpillaged Mines (20 a tile at this era). The rival fields
/// `rival_warriors` Warriors on its capital.
fn board(mines: usize, rival_warriors: usize) -> Game {
    let mut game = Game::new_full(2, 28, 18, 8_131, 250, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = game.units[&settler].pos;
        capitals.push(game.found_city_for(pid, position, None));
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let ours = game.cities[&capitals[0]].pos;
    let theirs = game.cities[&capitals[1]].pos;
    let land = |game: &Game, position: &Pos| {
        game.map
            .tiles
            .get(position)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
    };
    let second_city = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            land(&game, position)
                && game.wdist(*position, ours) >= 3
                && game.wdist(*position, theirs) >= 3
        })
        .expect("fixture has a legal second-city tile");
    game.found_city_for(0, second_city, None);
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        // Every tile that is not water becomes open plains, mountains too.
        let water = game.rules.is_water(&game.map.tiles[&position]);
        if !water {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.wonder = None;
        }
        game.players[0].explored.insert(position);
    }
    game.record_contact(0, 1);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.turn = 30;
    game.current = 0;
    game.world_era = 2;
    game.victory_conditions.diplomatic = false;

    let mine_tiles: Vec<Pos> = game.cities[&capitals[1]]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != theirs && land(&game, position))
        .take(mines)
        .collect();
    assert_eq!(mine_tiles.len(), mines, "the rival capital owns the mines");
    for position in mine_tiles {
        game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("mine"));
    }
    let post = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            land(&game, position)
                && game.units_at(*position).is_empty()
                && game.wdist(*position, theirs) == 2
        })
        .expect("fixture has a nearby warrior post");
    game.spawn_test_unit("warrior", 0, post);
    for _ in 0..rival_warriors {
        game.spawn_test_unit("warrior", 1, theirs);
    }
    game
}

/// The live raid genes, on `target`'s lane, with the gene on or off.
fn seat(target: Option<VictoryTarget>, enabled: bool) -> AdvancedAi {
    let mut ai = target.map_or_else(AdvancedAi::new, AdvancedAi::targeting);
    ai.enable_opportunistic_war_2();
    ai.enable_raid_pillage_prizes();
    if enabled {
        ai.enable_army_edge_raids_the_neighbour();
    }
    ai
}

#[test]
fn army_edge_raids_the_neighbour_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.army_edge_raids_the_neighbour);
}

/// The bars the module text states.
#[test]
fn the_edge_bars_are_the_documented_ones() {
    const _: () = assert!(RAID_EDGE_MIN_VALUE < RAID_WAR_MIN_VALUE);
    assert_eq!(RAID_EDGE, 1.5);
    assert_eq!(RAID_EDGE_MIN_VALUE, 60.0);
}

/// The edge is our military against the neighbour's steady power.
#[test]
fn the_edge_is_one_and_a_half_times_the_neighbours_power() {
    let unarmed = board(6, 0);
    let matched = board(6, 1);
    let on = seat(None, true);
    assert!(on.raid_edge_over(&unarmed, 0, 1));
    assert!(
        !on.raid_edge_over(&matched, 0, 1),
        "one Warrior against one Warrior is no edge"
    );
    assert!(
        !seat(None, false).raid_edge_over(&unarmed, 0, 1),
        "off, nothing reads an edge"
    );
    let mut steady = board(6, 0);
    Arc::make_mut(&mut steady.observed_military_power).insert(1, 14.0);
    assert!(!on.raid_edge_over(&steady, 0, 1), "20 against 14 is 1.4x");
    Arc::make_mut(&mut steady.observed_military_power).insert(1, 13.0);
    assert!(on.raid_edge_over(&steady, 0, 1), "20 against 13 is 1.5x");
}

/// 74 of the 90 census games were Science seats, where the raid was shut.
#[test]
fn a_science_seat_raids_only_with_the_edge() {
    let game = board(6, 0);
    assert!(
        seat(Some(VictoryTarget::Science), false)
            .raid_opportunity(&game, 0)
            .is_none(),
        "off, a Science seat opens no raid"
    );
    let opportunity = seat(Some(VictoryTarget::Science), true)
        .raid_opportunity(&game, 0)
        .expect("with the edge a Science seat raids the six mines");
    assert_eq!(opportunity.target, 1);
    assert!(opportunity.value >= RAID_WAR_MIN_VALUE);

    let matched = board(6, 1);
    assert!(
        seat(Some(VictoryTarget::Science), true)
            .raid_opportunity(&matched, 0)
            .is_none(),
        "without the edge a Science seat still opens no raid"
    );
    assert!(
        seat(None, true).raid_opportunity(&matched, 0).is_some(),
        "and every other seat's raid reads as before"
    );
}

/// Three Classical mines are worth 60: under the raid's 120, at the edge's
/// bar.
#[test]
fn the_edge_asks_a_smaller_prize() {
    let game = board(3, 0);
    assert!(seat(None, false).raid_opportunity(&game, 0).is_none());
    let opportunity = seat(None, true)
        .raid_opportunity(&game, 0)
        .expect("the edge raid clears its own bar");
    assert!((opportunity.value - RAID_EDGE_MIN_VALUE).abs() < 1e-6);

    let two = board(2, 0);
    assert!(
        seat(None, true).raid_opportunity(&two, 0).is_none(),
        "two mines are under the edge's bar too"
    );
    let matched = board(3, 1);
    assert!(
        seat(None, true).raid_opportunity(&matched, 0).is_none(),
        "without the edge the bar is the raid's own"
    );
}

/// A neighbour ahead on score is raided for its tiles only with the edge.
#[test]
fn the_edge_raid_ignores_the_score_lead() {
    let mut game = board(6, 0);
    Arc::make_mut(&mut game.observed_score).insert(0, 272);
    Arc::make_mut(&mut game.observed_score).insert(1, 479);
    assert!(seat(None, false).raid_opportunity(&game, 0).is_none());
    assert!(seat(None, true).raid_opportunity(&game, 0).is_some());

    let mut matched = board(6, 1);
    Arc::make_mut(&mut matched.observed_score).insert(0, 272);
    Arc::make_mut(&mut matched.observed_score).insert(1, 479);
    assert!(
        seat(None, true).raid_opportunity(&matched, 0).is_none(),
        "without the edge the score lead still vetoes a pillage raid"
    );
}

/// `edge-raid-spares-a-richer-neighbour`: the same neighbour at 272 to 479
/// on score (0.57 times) is spared, and the plain raid's score test then
/// holds; at 360 to 479 (0.75 times) the edge raid opens as shipped.
#[test]
fn a_richer_neighbour_is_spared_under_edge_raid_spares_a_richer_neighbour() {
    let mut game = board(6, 0);
    Arc::make_mut(&mut game.observed_score).insert(0, 272);
    Arc::make_mut(&mut game.observed_score).insert(1, 479);
    let mut spare = seat(None, true);
    spare.enable_edge_raid_spares_a_richer_neighbour();
    assert!(!spare.raid_edge_over(&game, 0, 1));
    assert!(
        spare.raid_opportunity(&game, 0).is_none(),
        "without the edge the score lead vetoes the pillage raid"
    );
    Arc::make_mut(&mut game.observed_score).insert(0, 360);
    assert!(spare.raid_edge_over(&game, 0, 1));
    assert!(spare.raid_opportunity(&game, 0).is_some());
}

/// `edge-raid-spares-a-richer-neighbour-2`: the same unarmed neighbour,
/// once the host reports it making more Production a turn than we do, is
/// spared and the plain raid's score test then holds; with our Production
/// ahead of its own the edge raid opens as shipped.
#[test]
fn a_neighbour_that_out_produces_us_is_spared_under_version_2() {
    let mut game = board(6, 0);
    Arc::make_mut(&mut game.observed_score).insert(0, 272);
    Arc::make_mut(&mut game.observed_score).insert(1, 479);
    let ours = crate::ai::BasicAi::seat_production_per_turn(&game, 0);
    let theirs = crate::ai::BasicAi::seat_production_per_turn(&game, 1);
    // A zero adjustment reads as no host figure at all, so a reading that
    // lands exactly on the board's own total is nudged off it.
    let report = |game: &mut Game, production: f64| {
        let adjustment = production - theirs;
        Arc::make_mut(&mut game.observed_yield_adjustments).insert(
            1,
            crate::rules::Yields {
                production: if adjustment == 0.0 { 1e-6 } else { adjustment },
                ..Default::default()
            },
        );
    };
    assert!(ours > 0.0, "fixture: our cities make Production");
    let mut spare = seat(None, true);
    spare.enable_edge_raid_spares_a_richer_neighbour_2();
    report(&mut game, ours + 5.0);
    assert!(!spare.raid_edge_over(&game, 0, 1));
    assert!(
        spare.raid_opportunity(&game, 0).is_none(),
        "without the edge the score lead vetoes the pillage raid"
    );
    report(&mut game, ours * 0.5);
    assert!(spare.raid_edge_over(&game, 0, 1));
    assert!(spare.raid_opportunity(&game, 0).is_some());
}

/// One Warrior takes no city, so `declaration-needs-a-capture` holds the
/// raid's opening; the edge raid does not ask it, and declares.
#[test]
fn the_edge_raid_declares_without_a_capture_forecast() {
    let mut game = board(6, 0);
    let mut off = seat(None, false);
    off.enable_declaration_needs_a_capture();
    assert!(
        off.raid_opening(&game, 0, 1).is_none(),
        "the fixture's capture forecast holds an ordinary opening"
    );
    assert!(off.edge_raid_opening(&game, 0, 1).is_none());
    assert!(off.raid_opportunity(&game, 0).is_none());

    let mut on = seat(Some(VictoryTarget::Science), true);
    on.enable_declaration_needs_a_capture();
    assert!(on.raid_opportunity(&game, 0).is_some());
    let plan = on.assess(&game, 0);
    assert!(on.opportunistic_war_diplomacy(&mut game, 0, &plan));
    assert!(game.is_at_war(0, 1));
    let raid = on.raid_war.as_ref().expect("the raid is recorded");
    assert_eq!((raid.target, raid.pillage_tiles), (1, 6));
    assert_eq!(game.players[0].counters.get("edge_raid_wars"), Some(&1));
    assert_eq!(game.players[0].counters.get("raid_wars"), Some(&1));
}

/// An ordinary raid leaves no edge counter behind.
#[test]
fn an_ordinary_raid_is_not_counted_as_an_edge_raid() {
    let mut game = board(6, 1);
    let mut on = seat(None, true);
    let plan = on.assess(&game, 0);
    assert!(on.opportunistic_war_diplomacy(&mut game, 0, &plan));
    assert!(game.is_at_war(0, 1));
    assert_eq!(game.players[0].counters.get("raid_wars"), Some(&1));
    assert!(!game.players[0].counters.contains_key("edge_raid_wars"));
}

/// With Diplomatic Victory on, a surprise war's grievances cost the Favor
/// the win is bought with: no edge is read, and the raid is the shipped one.
#[test]
fn diplomatic_victory_on_reads_no_edge() {
    let mut game = board(6, 0);
    game.victory_conditions.diplomatic = true;
    let on = seat(Some(VictoryTarget::Science), true);
    assert!(!on.raid_edge_over(&game, 0, 1));
    assert!(on.edge_raid_opening(&game, 0, 1).is_none());
    assert!(
        on.raid_opportunity(&game, 0).is_none(),
        "a Science seat opens no raid, as before"
    );
    let three = {
        let mut game = board(3, 0);
        game.victory_conditions.diplomatic = true;
        game
    };
    assert!(
        seat(None, true).raid_opportunity(&three, 0).is_none(),
        "and the prize bar is the raid's own"
    );
    assert!(
        seat(None, true).raid_opportunity(&game, 0).is_some(),
        "while an ordinary raid still opens"
    );
}

/// The raid's own legality still holds: a declared friend is never raided.
#[test]
fn a_friend_is_not_raided_from_the_edge() {
    let mut game = board(6, 0);
    let until = game.turn + 30;
    game.players[0].friends_until.insert(1, until);
    game.players[1].friends_until.insert(0, until);
    let on = seat(Some(VictoryTarget::Science), true);
    assert!(on.raid_edge_over(&game, 0, 1));
    assert!(on.raid_opportunity(&game, 0).is_none());
    assert!(on.edge_raid_opening(&game, 0, 1).is_none());
}
