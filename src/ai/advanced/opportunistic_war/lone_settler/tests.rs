use super::super::{RaidPrize, RAID_MIN_TURN};
use super::LONE_SETTLER_CLEAR_TILES;
use crate::ai::advanced::{AdvancedAi, VictoryTarget};
use crate::ai::Ai;
use crate::game::Game;
use crate::Pos;

/// Two majors on open plains, each with its capital and no unit. Seat 0 has
/// met seat 1 and has explored the land; turn 30, seat 0 to move.
fn board() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 28, 18, 8_133, 250, 0, false);
    let mut capitals = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = game.units[&settler].pos;
        capitals.push(game.found_city_for(pid, position, None));
        game.remove_unit(settler);
    }
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for position in positions {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        if game.rules.is_water(tile) {
            continue;
        }
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        game.players[0].explored.insert(position);
    }
    game.record_contact(0, 1);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.turn = 30;
    game.current = 0;
    let ours = game.cities[&capitals[0]].pos;
    let theirs = game.cities[&capitals[1]].pos;
    (game, ours, theirs)
}

fn open(game: &Game, position: Pos) -> bool {
    game.map
        .tiles
        .get(&position)
        .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        && game.unit_ids_at(position).is_empty()
        && game.city_at(position).is_none()
}

/// An open tile at exactly `distance` from `anchor` and at least `clear`
/// from `away`.
fn tile_at(game: &Game, anchor: Pos, distance: i32, away: Pos, clear: i32) -> Pos {
    game.map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            open(game, *position)
                && game.wdist(anchor, *position) == distance
                && game.wdist(away, *position) >= clear
        })
        .min()
        .expect("the fixture has an open tile there")
}

/// Our Warrior four tiles from our capital and their Settler `gap` tiles
/// from the Warrior, away from their capital, with ten of their Warriors
/// standing at home: a rival many times our army.
fn lone_settler(gap: i32) -> (Game, u32, u32) {
    let (mut game, ours, theirs) = board();
    let warrior_at = tile_at(&game, ours, 4, theirs, 8);
    let warrior = game.spawn_test_unit("warrior", 0, warrior_at);
    let settler_at = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            open(&game, *position)
                && game.wdist(warrior_at, *position) == gap
                && game.wdist(ours, *position) <= 8
                && game.wdist(theirs, *position) >= 8
        })
        .min()
        .expect("the fixture has a tile for the Settler");
    let settler = game.spawn_test_unit("settler", 1, settler_at);
    if gap > 2 {
        // Past a Warrior's sight: a Builder of ours beside the Settler is
        // the eyes, so the test reads the walk and not the fog.
        let eyes = game
            .nbrs(settler_at)
            .into_iter()
            .find(|position| open(&game, *position))
            .expect("an open tile beside the Settler");
        game.spawn_test_unit("builder", 0, eyes);
    }
    for _ in 0..10 {
        let home = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|position| {
                open(&game, *position)
                    && (1..=2).contains(&game.wdist(theirs, *position))
                    && game.wdist(settler_at, *position) >= LONE_SETTLER_CLEAR_TILES + 2
            })
            .min()
            .expect("the fixture has room for their army at home");
        game.spawn_test_unit("warrior", 1, home);
    }
    assert!(
        game.player_can_see(0, settler_at),
        "the fixture Settler stands in the Warrior's sight"
    );
    assert!(
        game.military_power(1) > 3.0 * game.military_power(0),
        "the fixture rival is several times our army"
    );
    (game, warrior, settler)
}

fn science_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_raid_takes_the_lone_settler();
    ai
}

/// With the gene off nothing opens, and the stock raid does not open on a
/// rival this strong for a seat on a peaceful lane.
#[test]
fn off_the_lone_settler_opens_nothing() {
    let (game, _, _) = lone_settler(1);
    let mut stock = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(stock.lone_settler_raid(&game, 0).is_none());
    stock.enable_opportunistic_war();
    assert!(stock.raid_opportunity(&game, 0).is_none());
    assert!(stock.lone_settler_raid(&game, 0).is_none());
}

/// A Settler beside our soldier, with none of theirs within three tiles, is
/// the raid's prize whatever the army ratio and the lane.
#[test]
fn a_lone_settler_beside_our_soldier_opens_the_raid() {
    let (game, _, settler) = lone_settler(1);
    let ai = science_seat();
    let raid = ai
        .lone_settler_raid(&game, 0)
        .expect("the Settler is taken this turn");
    assert_eq!(raid.target, 1);
    assert_eq!(raid.prizes.len(), 1);
    assert!(
        matches!(raid.prizes[0], RaidPrize::Settler { pos, .. } if pos == game.units[&settler].pos)
    );
    assert!(
        ai.raid_opportunity(&game, 0).is_none(),
        "the stock raid stays shut"
    );
}

/// A Settler of our own on the road shuts the stock raid's Settler prize; it
/// does not shut this one.
#[test]
fn a_settler_of_our_own_on_the_road_does_not_unmake_the_prize() {
    let (mut game, warrior, _) = lone_settler(1);
    let beside = game
        .nbrs(game.units[&warrior].pos)
        .into_iter()
        .find(|position| open(&game, *position))
        .expect("an open tile beside the Warrior");
    game.spawn_test_unit("settler", 0, beside);
    assert!(science_seat().lone_settler_raid(&game, 0).is_some());
}

/// Two tiles of open plains are one turn's walk for a Warrior; four are not.
#[test]
fn the_settler_must_be_taken_on_the_turn_of_the_declaration() {
    let ai = science_seat();
    let (near, _, _) = lone_settler(2);
    assert!(ai.lone_settler_raid(&near, 0).is_some());
    let (far, _, _) = lone_settler(4);
    assert!(ai.lone_settler_raid(&far, 0).is_none());
}

/// A soldier of theirs in sight within three tiles of the Settler keeps the
/// peace: beside it (the stock test) and two steps behind it (this rule's).
#[test]
fn an_escort_within_three_tiles_keeps_the_peace() {
    let ai = science_seat();
    for distance in [1, 2, LONE_SETTLER_CLEAR_TILES] {
        let (mut game, warrior, settler) = lone_settler(1);
        let settler_at = game.units[&settler].pos;
        let warrior_at = game.units[&warrior].pos;
        let escort_at = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|position| {
                open(&game, *position)
                    && game.wdist(settler_at, *position) == distance
                    && game.wdist(warrior_at, *position) <= 2
            })
            .min()
            .expect("a tile for the escort in the Warrior's sight");
        game.spawn_test_unit("warrior", 1, escort_at);
        assert!(game.player_can_see(0, escort_at));
        assert!(
            ai.lone_settler_raid(&game, 0).is_none(),
            "an escort {distance} tiles from the Settler"
        );
    }
}

/// Not before the raid's first turn, not while another major war is open,
/// and not inside a stand-down.
#[test]
fn the_raids_standing_rules_hold() {
    let (mut game, _, _) = lone_settler(1);
    let mut ai = science_seat();
    assert!(ai.lone_settler_raid(&game, 0).is_some());
    game.turn = game.standard_duration(RAID_MIN_TURN) - 1;
    assert!(ai.lone_settler_raid(&game, 0).is_none(), "too early");
    game.turn = 30;
    ai.peace_until = 40;
    assert!(
        ai.lone_settler_raid(&game, 0).is_none(),
        "inside a stand-down"
    );
}

/// The whole turn: the seat declares, the Warrior takes the Settler, and the
/// row's counters say so. Played by a seat that plans on its own view, as
/// every measured seat does.
#[test]
fn the_turn_declares_and_takes_the_settler() {
    for gap in [1, 2] {
        let (mut game, _, settler) = lone_settler(gap);
        let mut ai = science_seat();
        ai.set_fog_honest(true);
        ai.take_turn(&mut game, 0);
        assert!(game.is_at_war(0, 1), "the surprise war was declared");
        assert!(
            game.units.get(&settler).is_none_or(|unit| unit.owner == 0),
            "the Settler {gap} tiles away is ours, or already a city of ours"
        );
        let counter = |key: &str| game.players[0].counters.get(key).copied().unwrap_or(0);
        assert_eq!(counter("lone_settler:raids"), 1);
        assert_eq!(counter("raid_wars"), 1);
        assert_eq!(counter("captured:settler"), 1);
    }
}

/// The capture is the diplomacy pass's own: a soldier whose turn would hold
/// a post still takes the Settler, because it is sent before the unit loop.
#[test]
fn the_capture_is_sent_with_the_declaration() {
    let (mut game, warrior, settler) = lone_settler(2);
    let ai = science_seat();
    let (raid, striker) = ai.lone_settler_plan(&game, 0).expect("a plan");
    assert_eq!(striker, warrior);
    game.apply(0, &crate::game::Action::DeclareWar { player: 1 })
        .expect("the declaration is legal");
    assert!(ai.take_the_lone_settler(&mut game, 0, striker, &raid));
    assert_eq!(game.units[&settler].owner, 0);
    assert_eq!(game.units[&warrior].pos, game.units[&settler].pos);
}

/// The pilot's census counts a Settler once and a Settler-turn each time it
/// is seen, whether or not a soldier of ours can reach it.
#[test]
fn the_census_counts_a_settler_once() {
    let (mut game, _, _) = lone_settler(4);
    let mut ai = science_seat();
    ai.note_lone_settlers(&mut game, 0);
    ai.note_lone_settlers(&mut game, 0);
    let counter = |key: &str| game.players[0].counters.get(key).copied().unwrap_or(0);
    assert_eq!(counter("lone_settler:seen"), 1);
    assert_eq!(counter("lone_settler:seen_60"), 1);
    assert_eq!(counter("lone_settler:turns"), 2);
}
