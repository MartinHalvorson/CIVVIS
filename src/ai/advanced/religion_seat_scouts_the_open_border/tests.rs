use super::*;
use crate::ai::advanced::VictoryTarget;
use std::sync::Arc;

const OUR_SCOUT: Pos = (4, 5);
const RIVAL_CITY: Pos = (14, 5);

/// A flat land map: seat 0 has founded, holds one Scout and has explored
/// everything but two tiles, one beside it and one beside the only city of
/// seat 1 it knows. The host counts five cities for seat 1.
fn board() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(2, 24, 12, 79_004, 200, 0, false);
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in &tiles {
        let tile = game.map.tiles.get_mut(pos).expect("tile");
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.place_city(1, RIVAL_CITY, None);
    game.record_contact(0, 1);
    game.turn = 90;
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[1].borders_enforced = Some(true);
    Arc::make_mut(&mut game.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(5);
    let scout = game.spawn_unit("scout", 0, OUR_SCOUT);
    let ours = *game
        .nbrs(OUR_SCOUT)
        .iter()
        .find(|pos| tiles.contains(pos))
        .expect("neighbour");
    let theirs = *game
        .wdisk(RIVAL_CITY, 4)
        .iter()
        .find(|pos| game.wdist(**pos, RIVAL_CITY) == 4 && tiles.contains(pos))
        .expect("tile near the rival");
    game.players[0].explored = tiles
        .into_iter()
        .filter(|pos| *pos != ours && *pos != theirs)
        .collect();
    (game, scout, ours, theirs)
}

fn seat(gene: bool) -> BasicAi {
    let mut base = BasicAi::new();
    base.scouts_the_open_border = gene;
    base
}

#[test]
fn a_scout_charts_the_rival_that_lets_it_in() {
    let (mut game, scout, ours, theirs) = board();
    game.players[1].open_borders_until.insert(0, 120);
    assert_eq!(
        seat(true).explorer_goal(&game, 0, scout, true),
        Some(theirs)
    );
    assert_eq!(
        seat(false).explorer_goal(&game, 0, scout, true),
        seat(false).exploration_goal(&game, 0, scout, true),
        "off: the shipped goal"
    );
    let _ = ours;
}

#[test]
fn a_closed_border_or_a_charted_rival_leaves_the_shipped_goal() {
    let (game, scout, _, theirs) = board();
    let on = seat(true);
    let shipped = seat(false).exploration_goal(&game, 0, scout, true);
    assert_eq!(on.explorer_goal(&game, 0, scout, true), shipped, "closed");

    let mut charted = game.clone();
    charted.players[1].open_borders_until.insert(0, 120);
    Arc::make_mut(&mut charted.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(1);
    assert!(!BasicAi::rival_is_under_charted(&charted, 0, 1));
    assert_eq!(
        on.explorer_goal(&charted, 0, scout, true),
        seat(false).exploration_goal(&charted, 0, scout, true),
        "every city known"
    );

    let mut retired = game;
    retired.players[1].open_borders_until.insert(0, 120);
    on.explore_dead
        .borrow_mut()
        .entry(scout)
        .or_default()
        .insert(theirs, 200);
    assert_ne!(
        on.explorer_goal(&retired, 0, scout, true),
        Some(theirs),
        "a goal the host will not walk it to is not taken again"
    );
}

#[test]
fn only_a_founded_religion_seat_with_the_gene_charts_open_rivals_first() {
    let (game, _, _, _) = board();
    let seat = |target: VictoryTarget, gene: bool| {
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_religion_seat_charts_the_rivals();
        if gene {
            ai.enable_religion_seat_scouts_the_open_border();
        }
        ai
    };
    assert!(seat(VictoryTarget::Religion, true).scouts_the_open_border(&game, 0));
    assert!(!seat(VictoryTarget::Religion, false).scouts_the_open_border(&game, 0));
    assert!(!seat(VictoryTarget::Culture, true).scouts_the_open_border(&game, 0));
    let mut unfounded = game;
    unfounded.players[0].religion = None;
    assert!(!seat(VictoryTarget::Religion, true).scouts_the_open_border(&unfounded, 0));
}
