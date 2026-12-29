use super::super::tests::situation;
use super::*;
use civvis::name;

const HOME: Pos = (2, 10);
const RIDER: Pos = (4, 10);
const EDGE: Pos = (3, 10);
const GUN: Pos = (4, 9);

fn defended(hp: i32) -> Game {
    let mut g = situation();
    for pid in 0..3 {
        g.current = pid;
        for unit in g.player_unit_ids(pid) {
            g.apply(pid, &Action::DisbandUnit { unit }).unwrap();
        }
        g.players[pid].gold = 360.;
        g.players[pid].techs.insert(name!("shipbuilding"));
    }
    g.current = 0;
    g.at_war.insert((0, 1));
    let city = g.city_at(HOME).unwrap();
    let c = g.cities.get_mut(&city).unwrap();
    c.hp = hp;
    c.last_attacked = g.turn;
    g.spawn_unit("field_cannon", 0, HOME);
    g
}

fn board(landing: bool, hp: i32) -> (Game, u32, u32) {
    let mut g = defended(24);
    g.spawn_unit("field_cannon", 0, (2, 11));
    let (taker, gun) = if landing {
        for p in [EDGE, GUN] {
            g.map.tiles.get_mut(&p).unwrap().terrain = name!("coast");
        }
        (
            g.spawn_unit("musketman", 1, EDGE),
            g.spawn_unit("frigate", 1, GUN),
        )
    } else {
        (
            g.spawn_unit("cavalry", 1, RIDER),
            g.spawn_unit("artillery", 1, GUN),
        )
    };
    g.units.get_mut(&taker).unwrap().hp = hp;
    g.board_written();
    (g, taker, gun)
}

fn aim(g: &Game, left: usize) -> Option<Pos> {
    shot(&g.player_decision_view(0), 0, left, None).map(|(_, target)| target)
}

#[test]
fn a_supported_rider_cannot_follow_the_shell_after_a_single_interception() {
    let (mut g, taker, gun) = board(false, 27);
    let city = g.city_at(HOME).unwrap();
    let mut attack = g.clone();
    attack.apply(0, &Action::EndTurn).unwrap();
    attack
        .apply(
            1,
            &Action::Ranged {
                unit: gun,
                target: HOME,
            },
        )
        .unwrap();
    attack
        .apply(
            1,
            &Action::Move {
                unit: taker,
                to: EDGE,
            },
        )
        .unwrap();
    attack
        .apply(
            1,
            &Action::Attack {
                unit: taker,
                target: HOME,
            },
        )
        .unwrap();
    assert_eq!(attack.cities[&city].owner, 1);
    assert_eq!(defend(&mut g, 0, 0).attempted, 0);
    assert_eq!(defend(&mut g, 0, 1).applied, 1);
    assert!(!g.units.contains_key(&taker));
    assert_eq!(g.units[&gun].hp, 100);
    g.apply(0, &Action::EndTurn).unwrap();
    g.apply(
        1,
        &Action::Ranged {
            unit: gun,
            target: HOME,
        },
    )
    .unwrap();
    assert_eq!(g.cities[&city].owner, 0);
}

#[test]
fn a_landing_and_a_second_shot_share_the_existing_allowance() {
    let (mut g, taker, _) = board(true, 64);
    assert!(g.is_embarked(&g.units[&taker]));
    assert_eq!(aim(&g, 1), Some(EDGE));
    assert_eq!(defend(&mut g, 0, 1).applied, 1);
    assert!(!g.units.contains_key(&taker));
    let (mut g, taker, _) = board(false, 64);
    assert_eq!(aim(&g, 1), None);
    assert_eq!(aim(&g, 2), Some(RIDER));
    let report = defend(&mut g, 0, 2);
    assert_eq!(report.applied, 2);
    assert_eq!(report.refused, 0);
    assert!(!g.units.contains_key(&taker));
}

#[test]
fn no_diversion_to_a_blocked_route_a_decoy_or_a_target_out_of_reach() {
    let (g, _, _) = board(false, 27);
    assert_eq!(aim(&g, 2), Some(RIDER));
    let mut blocked = g.clone();
    blocked.spawn_unit("pikeman", 0, EDGE);
    blocked.board_written();
    assert_eq!(aim(&blocked, 2), None);
    let mut adjacent = g.clone();
    adjacent.spawn_unit("musketman", 1, (3, 9));
    adjacent.board_written();
    assert_eq!(aim(&adjacent, 2), None);
    let (strong, _, _) = board(false, 100);
    assert_eq!(aim(&strong, 2), None);
    let mut walled = g;
    let cid = walled.city_at(HOME).unwrap();
    let city = walled.cities.get_mut(&cid).unwrap();
    city.buildings.push(name!("walls"));
    city.wall_hp = 100;
    assert_eq!(aim(&walled, 2), None);
}

#[test]
fn other_players_reserves_and_unseen_terrain_do_not_change_the_shot() {
    let (mut g, _, _) = board(false, 27);
    let before = aim(&g, 2);
    assert_eq!(before, Some(RIDER));
    let pos = (21, 14);
    let troop = g.spawn_unit("tank", 1, pos);
    g.map.tiles.get_mut(&pos).unwrap().terrain = name!("plains");
    g.board_written();
    let v = g.player_decision_view(0);
    assert!(!v.player_can_see(0, pos) && !v.units.contains_key(&troop));
    assert_eq!(aim(&g, 2), before);
}

#[test]
fn a_second_shooter_finishes_the_knight_even_if_the_forecast_changes() {
    let mut g = defended(76);
    g.spawn_unit("crossbowman", 0, (2, 11));
    let knight = g.spawn_unit("knight", 1, RIDER);
    g.units.get_mut(&knight).unwrap().hp = 72;
    let gun = g.spawn_unit("bombard", 1, GUN);
    g.board_written();
    let start = g.log.len();
    assert_eq!(defend(&mut g, 0, 2).applied, 2);
    assert!(g
        .log
        .since(start)
        .all(|(_, a)| matches!(a, Action::Ranged { target: RIDER, .. })));
    assert!(!g.units.contains_key(&knight));
    assert_eq!(g.units[&gun].hp, 100);
}

#[test]
fn the_recorder_separates_interception_from_the_rest_of_the_emergency_pass() {
    use civvis::simultaneous::{OrderOutcome, OrderReceipt};
    let (mut g, _, _) = board(false, 27);
    g.log = Default::default();
    let turn = g.turn;
    let (notes, review) = super::super::super::review::channel();
    let limit = Some(4);
    let inputs = super::super::Inputs::Fixed(limit.and_then(std::num::NonZeroUsize::new));
    super::super::build("ffa", Some(notes), inputs)
        .unwrap()
        .take_turn(&mut g, 0);
    let receipts = g
        .log
        .since(0)
        .take(4)
        .enumerate()
        .map(|(index, (_, action))| OrderReceipt {
            seat: 0,
            turn,
            index,
            planned: action.clone(),
            bound: Some(action.clone()),
            outcome: if index == 0 {
                OrderOutcome::Dropped
            } else {
                OrderOutcome::Committed
            },
        })
        .collect::<Vec<_>>();
    let events = review.cycle(&receipts, 0, limit).unwrap();
    assert_eq!(events[0]["reason"], "intercept");
    assert_eq!(events[0]["outcome"], "dropped");
    assert_eq!(events[1]["reason"], "defend");
    assert_eq!(events[1]["outcome"], "committed");
    assert!(events.iter().skip(1).all(|e| e["reason"] != "intercept"));
}
