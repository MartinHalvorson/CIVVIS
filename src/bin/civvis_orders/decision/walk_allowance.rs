//! On turn 16 of Series 5 Game 10 Vietnam's Settler and Warrior walked
//! from (67,37) to (66,39). Four points became two of two. Both tried
//! the river hill at (67,40) and were refused until the next turn. The
//! smaller allowance on the new tile did not make either unit fresh.

use super::{HostMoveRefusals, LiveMirror, Order, Snapshot, StateSnapshot};
use civvis::hex::offset_to_axial;
use std::collections::BTreeSet;

/// Only a single walk. Keep coordinated sequences such as a walk followed
/// by founding, work or combat intact. Never change what the planner saw.
pub(super) fn hold(
    orders: &mut Vec<Order>,
    history: &HostMoveRefusals,
    mirror: &LiveMirror,
    snapshot: &Snapshot,
    state: &StateSnapshot,
) -> usize {
    if state.frame == 0 || !state.seat.moves_at_turn_start || history.sent.is_empty() {
        return 0;
    }
    let mut seen = BTreeSet::new();
    let chained: BTreeSet<_> = orders
        .iter()
        .filter(|o| o.kind == "unit")
        .filter_map(|o| o.subject)
        .filter(|id| !seen.insert(*id))
        .collect();
    let before = orders.len();
    orders.retain(|o| {
        let ("unit", Some("MOVE_TO"), Some(id), Some(to)) =
            (o.kind, o.verb.as_deref(), o.subject, o.pos)
        else {
            return true;
        };
        if chained.contains(&id) {
            return true;
        }
        let Some(last) = history.sent.get(&id) else {
            return true;
        };
        let at = last.destination;
        if last.turn != state.turn
            || last.from == at
            || history
                .same_turn_moved_units
                .get(&id)
                .is_none_or(|&f| f >= state.frame)
        {
            return true;
        }
        let Some(unit) = state.units.iter().find(|u| u.id == id) else {
            return true;
        };
        // A request without arrival proves nothing. A partial balance
        // already pays the usual price without the fresh-step exception.
        if (unit.x, unit.y) != at
            || unit.embarked != Some(false)
            || !unit.max_moves.is_some_and(|m| m > 0.0 && unit.moves >= m)
        {
            return true;
        }
        // Outside borders, on visible unroaded land. Territory bonuses,
        // changes of domain and new routes can change the host's price.
        let open = |p| {
            // A delta sweep only resends changed tiles. The last full
            // sweep, not the current frame, sets the freshness boundary.
            snapshot.is_current(p)
                && snapshot
                    .plot(p)
                    .is_some_and(|t| t.vis && t.o == -1 && !t.w && t.t.is_some() && t.rt.is_none())
        };
        if !open(at) || !open(to) {
            return true;
        }
        let Some(&uid) = mirror.uid_of.get(&id) else {
            return true;
        };
        let game = &mirror.game;
        let from = offset_to_axial(at.0, at.1);
        let goal = offset_to_axial(to.0, to.1);
        if game.wdist(from, goal) != 1 || game.units.get(&uid).is_none_or(|u| u.pos != from) {
            return true;
        }
        game.battle_step_cost(uid, from, goal)
            .is_none_or(|price| price <= unit.moves)
    });
    before - orders.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::{Seat, StateUnit, TilesChunk};
    use serde_json::json;

    fn walk(x: i32, y: i32) -> Order {
        Order {
            kind: "unit",
            subject: Some(42),
            verb: Some("MOVE_TO".into()),
            pos: Some((x, y)),
        }
    }

    fn vietnam(kind: &str) -> (HostMoveRefusals, StateSnapshot) {
        let mut state = StateSnapshot {
            turn: 16,
            seat: Seat {
                local_player: 9,
                moves_at_turn_start: true,
                ..Seat::default()
            },
            units: vec![StateUnit {
                id: 42,
                kind: kind.into(),
                x: 5,
                y: 1,
                hp: 100.0,
                moves: 4.0,
                max_moves: Some(4.0),
                embarked: Some(false),
                ..StateUnit::default()
            }],
            ..StateSnapshot::default()
        };
        let mut history = HostMoveRefusals::default();
        history.record(&[walk(4, 3)], &state, &Default::default());
        state.frame = 1;
        let u = &mut state.units[0];
        (u.x, u.y) = (4, 3);
        u.moves = 2.0;
        u.max_moves = Some(2.0);
        (history, state)
    }

    fn land() -> TilesChunk {
        TilesChunk {
            turn: 16,
            width: 10,
            height: 10,
            chunk: 1,
            plots: (0..10)
                .flat_map(|x| {
                    (0..10).map(move |y| {
                        let (terrain, river) = match (x, y) {
                            (4, 3) => ("TERRAIN_PLAINS", 33),
                            (5, 4) => ("TERRAIN_PLAINS_HILLS", 12),
                            _ => ("TERRAIN_PLAINS", 0),
                        };
                        serde_json::from_value(
                            json!({"x":x,"y":y,"vis":true,"t":terrain,"rv":river}),
                        )
                        .unwrap()
                    })
                })
                .collect(),
        }
    }

    fn held(
        history: &HostMoveRefusals,
        state: &StateSnapshot,
        tiles: TilesChunk,
        mut orders: Vec<Order>,
    ) -> usize {
        let snapshot = Snapshot::from_chunks(&[tiles]);
        let mirror = LiveMirror::new(&snapshot, state, 10, 1, 250, 0);
        hold(&mut orders, history, &mirror, &snapshot, state)
    }

    #[test]
    fn the_settler_and_escort_can_walk_the_plain_but_the_river_hill_waits() {
        for kind in ["UNIT_SETTLER", "UNIT_WARRIOR"] {
            let (history, mut state) = vietnam(kind);
            assert_eq!(held(&history, &state, land(), vec![walk(3, 3)]), 0);
            assert_eq!(held(&history, &state, land(), vec![walk(5, 4)]), 1);
            state.frame = 2;
            state.units[0].moves = 2.5;
            assert_eq!(held(&history, &state, land(), vec![walk(5, 4)]), 1);
            state.turn += 1;
            state.frame = 0;
            assert_eq!(held(&history, &state, land(), vec![walk(5, 4)]), 0);
        }
    }

    #[test]
    fn a_tile_kept_through_deltas_counts_until_a_full_sweep_misses_it() {
        let (history, state) = vietnam("UNIT_SETTLER");
        let mut tiles = land();
        tiles.turn = 11;
        let mut snapshot = Snapshot::from_chunks(&[tiles]);
        let mut later = land();
        later.plots.retain(|p| (p.x, p.y) != (5, 4));
        snapshot.merge_delta(&later);
        let ask = |s: &Snapshot| {
            let mirror = LiveMirror::new(s, &state, 10, 1, 250, 0);
            hold(&mut vec![walk(5, 4)], &history, &mirror, s, &state)
        };
        assert_eq!(ask(&snapshot), 1);
        snapshot.merge_sweep(&later);
        assert_eq!(ask(&snapshot), 0);
    }

    #[test]
    fn leave_the_builders_walk_and_farm_together() {
        let (history, state) = vietnam("UNIT_BUILDER");
        let mut farm = walk(5, 4);
        farm.verb = Some("IMPROVE:IMPROVEMENT_FARM".into());
        assert_eq!(held(&history, &state, land(), vec![walk(5, 4), farm]), 0);
    }

    #[test]
    fn only_a_confirmed_arrival_and_a_single_known_step() {
        for case in 0..17 {
            let (mut history, mut state) = vietnam("UNIT_WARRIOR");
            let mut tiles = land();
            let goal = tiles
                .plots
                .iter_mut()
                .find(|p| (p.x, p.y) == (5, 4))
                .unwrap();
            let mut orders = vec![walk(5, 4)];
            match case {
                0 => history = HostMoveRefusals::default(),
                1 => state.seat.moves_at_turn_start = false,
                2 => history.sent.get_mut(&42).unwrap().turn = 15,
                3 => history.sent.get_mut(&42).unwrap().destination = (3, 4),
                4 => state.units[0].max_moves = None,
                5 => state.units[0].embarked = Some(true),
                6 => state.units[0].moves = 4.0,
                7 => goal.o = 9,
                8 => goal.rt = Some("ROUTE_ANCIENT_ROAD".into()),
                9 => goal.vis = false,
                10 => goal.t = None,
                11 => orders.push(walk(5, 5)),
                12 => state.units[0].moves = 1.5,
                13 => goal.w = true,
                14 => history.sent.get_mut(&42).unwrap().from = (4, 3),
                15 => orders[0].pos = Some((8, 4)),
                _ => {
                    history.same_turn_moved_units.insert(42, 1);
                }
            }
            assert_eq!(held(&history, &state, tiles, orders), 0, "case {case}");
        }
    }
}
