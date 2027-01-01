//! A settler can be one hex from the water and several turns from a
//! crossing. In the filmed Gaul game the host routed (29,43) to (30,43)
//! west through (28,43) on turns 105 and 107. Each time the next board
//! sent the settler straight back to (29,43). It tried that crossing again on 167.
//!
//! After two identical detours around the same shore and an actual walk
//! back between them, let the host quote the original goal from the detour.
//! Only replace the second reversal. No tile is marked impassable and no
//! queued route survives a turn. The usual war and civilian guards still
//! check the actual leg. When a soldier is escorting without a formal
//! link, both units need the same order and a confirmed synchronized leg.
//! The host path read is WorldInput.lua:961.

use super::{offset_distance, own_unit, HostOrderRefusals, Order, PendingOrders};
use civvis::hex::{offset_to_axial, wdistance};
use civvis::mirror::{Snapshot, StateSnapshot, StateUnit};
use civvis::Pos;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Detour {
    start: Pos,
    goal: Pos,
    landing: Pos,
    guard: Option<i64>,
}

#[derive(Clone, Default)]
pub(super) struct History {
    last: BTreeMap<i64, (u32, Detour)>,
    reversed: BTreeMap<i64, (u32, Detour)>,
    repeated: BTreeMap<i64, (u32, Detour)>,
}

fn mobile(u: &StateUnit) -> bool {
    u.formation_count == 1 && u.moves > 0.0
}

fn settler(u: &StateUnit) -> bool {
    u.kind == "UNIT_SETTLER" && mobile(u)
}

fn single_walk(frames: &[PendingOrders], turn: u32, id: i64) -> Option<(Pos, Pos)> {
    let mut rows = frames.iter().filter(|f| f.turn == turn).flat_map(|f| {
        f.orders
            .iter()
            .filter(move |o| o.kind == "unit" && o.subject == Some(id))
            .map(move |o| (f, o))
    });
    let (f, o) = rows.next()?;
    if f.frame != 0 || o.verb.as_deref() != Some("MOVE_TO") || rows.next().is_some() {
        return None;
    }
    let was = own_unit(&f.before, id)?;
    mobile(was).then_some(((was.x, was.y), o.pos?))
}

fn around(start: Pos, goal: Pos, landing: Pos) -> bool {
    offset_distance(start, goal) == 1 && offset_distance(landing, goal) > 1
}

pub(super) fn needs_quotes(frames: &[PendingOrders], after: &StateSnapshot) -> bool {
    let Some(turn) = after.turn.checked_sub(1) else {
        return false;
    };
    after.frame == 0
        && after
            .units
            .iter()
            .filter(|u| settler(u))
            .any(|u| single_walk(frames, turn, u.id).is_some_and(|(a, b)| around(a, b, (u.x, u.y))))
}

fn matches_leg(e: &Value, d: Detour) -> bool {
    let matches = |name: &str, p: Pos| {
        e[name]
            .as_array()
            .is_some_and(|v| v.len() == 2 && v[0] == p.0 && v[1] == p.1)
    };
    matches("want", d.goal) && matches("sent", d.landing)
}

// Units without an actual linked formation can still be travelling together.
// Match the guard the host synchronized, its order, and both arrivals. A new,
// missing, exhausted or independently tasked companion cancels the retry.
fn same_party(state: &StateSnapshot, id: i64, pos: Pos, guard: Option<i64>) -> bool {
    let mut others = state
        .units
        .iter()
        .filter(|u| u.id != id && (u.x, u.y) == pos);
    match (others.next(), guard) {
        (None, None) => true,
        (Some(u), Some(guard)) => {
            u.id == guard
                && mobile(u)
                && (u.combat > 0.0 || u.ranged > 0.0)
                && others.next().is_none()
        }
        _ => false,
    }
}

fn quoted(events: &[Value], turn: u32, id: i64, mut d: Detour) -> Option<Detour> {
    let mut caps = events
        .iter()
        .filter(|e| e["kind"] == "move_capped" && e["unit"] == id && e["turn"] == turn);
    let e = caps.next()?;
    if caps.next().is_some() || e["turns"].as_u64()? < 2 || !matches_leg(e, d) {
        return None;
    }
    let mut escorts = events
        .iter()
        .filter(|e| e["kind"] == "escort_cap_synced" && e["settler"] == id && e["turn"] == turn);
    if let Some(escort) = escorts.next() {
        if escorts.next().is_some() || !matches_leg(escort, d) {
            return None;
        }
        d.guard = Some(escort["guard"].as_i64()?);
    }
    Some(d)
}

impl History {
    pub(super) fn observe(
        &mut self,
        frames: &[PendingOrders],
        after: &StateSnapshot,
        evidence: &[Value],
    ) {
        let last = std::mem::take(&mut self.last);
        let reversed = std::mem::take(&mut self.reversed);
        self.repeated.clear();
        let Some(turn) = after.turn.checked_sub(1) else {
            return;
        };
        if after.frame != 0 {
            return;
        }
        for u in after.units.iter().filter(|u| settler(u)) {
            let Some((start, goal)) = single_walk(frames, turn, u.id) else {
                continue;
            };
            let landing = (u.x, u.y);
            if let Some(&(t, d)) = last.get(&u.id) {
                if t + 1 == turn && (start, goal, landing) == (d.landing, d.start, d.start) {
                    self.reversed.insert(u.id, (turn, d));
                    continue;
                }
            }
            if !around(start, goal, landing) {
                continue;
            }
            let Some(d) = quoted(
                evidence,
                turn,
                u.id,
                Detour {
                    start,
                    goal,
                    landing,
                    guard: None,
                },
            ) else {
                continue;
            };
            // A guard may join after the first leg. Compare the route,
            // then check companions at both ends of the latest detour.
            self.last.insert(u.id, (turn, d));
            if !reversed.get(&u.id).is_some_and(|&(t, old)| {
                t + 1 == turn && (old.start, old.goal, old.landing) == (start, goal, landing)
            }) {
                continue;
            }
            let Some(first) = frames.iter().find(|f| f.turn == turn && f.frame == 0) else {
                continue;
            };
            if same_party(&first.before, u.id, start, d.guard)
                && d.guard
                    .is_none_or(|g| single_walk(frames, turn, g) == Some((start, goal)))
            {
                self.repeated.insert(u.id, (after.turn, d));
            }
        }
    }
}

fn clear_shore(d: Detour, tiles: &Snapshot, state: &StateSnapshot) -> bool {
    let local = state.seat.local_player;
    if local < 0 || tiles.width <= 0 {
        return false;
    }
    // A full sweep can cover many turns. Unchanged tiles remain current
    // until the next sweep, while a missed chunk must fail closed.
    let open = |p| {
        tiles.plot(p).filter(|q| {
            tiles.is_current(p)
                && q.vis
                && !q.i
                && (q.o == -1 || q.o == local)
                && q.t.is_some()
                && (!q.w || q.t.as_deref() == Some("TERRAIN_COAST"))
        })
    };
    let (Some(start), Some(goal), Some(_)) = (open(d.start), open(d.goal), open(d.landing)) else {
        return false;
    };
    if start.w == goal.w {
        return false;
    }
    let occupied = state
        .units
        .iter()
        .chain(state.rivals.iter().flat_map(|r| &r.units))
        .chain(state.minors.iter().flat_map(|m| &m.units))
        .any(|u| (u.x, u.y) == d.goal);
    // Hostiles contains barbarians and Free Cities. Other armies live on
    // the owning player. Count threats across the east-west seam, too.
    let dist = |a: Pos, b: Pos| {
        wdistance(
            offset_to_axial(a.0, a.1),
            offset_to_axial(b.0, b.1),
            state.seat.lap(tiles.width),
        )
    };
    let mut threats = state
        .hostiles
        .iter()
        .chain(
            state
                .rivals
                .iter()
                .filter(|r| r.at_war)
                .flat_map(|r| &r.units),
        )
        .chain(
            state
                .minors
                .iter()
                .filter(|m| m.at_war)
                .flat_map(|m| &m.units),
        );
    !occupied
        && dist(d.landing, d.goal) > 1
        && !threats.any(|e| {
            [d.start, d.landing, d.goal]
                .into_iter()
                .any(|p| dist(p, (e.x, e.y)) <= 4)
        })
}

pub(super) fn continue_route(
    memory: &HostOrderRefusals,
    tiles: &Snapshot,
    state: &StateSnapshot,
    orders: &mut [Order],
) -> usize {
    if state.frame != 0 {
        return 0;
    }
    let mut changed = 0;
    for (&id, &(turn, d)) in &memory.settler_detour.repeated {
        if turn != state.turn
            || !own_unit(state, id).is_some_and(|u| settler(u) && (u.x, u.y) == d.landing)
            || !same_party(state, id, d.landing, d.guard)
            || !clear_shore(d, tiles, state)
        {
            continue;
        }
        let member = |o: &Order| {
            o.kind == "unit" && o.subject.is_some_and(|a| a == id || d.guard == Some(a))
        };
        // Another unit might be meeting this settler or using the crossing.
        if orders.iter().any(|o| {
            o.kind == "unit"
                && !member(o)
                && o.verb.as_deref() == Some("MOVE_TO")
                && (o.pos == Some(d.goal) || o.pos == Some(d.start))
        }) {
            continue;
        }
        let can_redirect = |actor| {
            let mut rows = orders
                .iter()
                .filter(|o| o.kind == "unit" && o.subject == Some(actor));
            let Some(o) = rows.next() else {
                return false;
            };
            let next = Order {
                verb: o.verb.clone(),
                pos: Some(d.goal),
                ..*o
            };
            rows.next().is_none()
                && o.verb.as_deref() == Some("MOVE_TO")
                && o.pos == Some(d.start)
                && memory.withheld(o, turn).is_none()
                && memory.withheld(&next, turn).is_none()
        };
        if !can_redirect(id) || d.guard.is_some_and(|g| !can_redirect(g)) {
            continue;
        }
        for o in orders.iter_mut().filter(|o| member(o)) {
            o.pos = Some(d.goal);
        }
        changed += 1;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IssuedOrder;
    use civvis::mirror::TilesChunk;
    use serde_json::json;

    const START: Pos = (29, 43);
    const LANDING: Pos = (28, 43);
    const GOAL: Pos = (30, 43);
    const ID: i64 = 4718614;

    fn board(turn: u32, (x, y): Pos) -> StateSnapshot {
        let mut state = StateSnapshot {
            turn,
            units: vec![StateUnit {
                id: ID,
                x,
                y,
                kind: "UNIT_SETTLER".into(),
                moves: 2.0,
                formation_count: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        state.seat.local_player = 1;
        state
    }

    fn plots() -> TilesChunk {
        serde_json::from_value(json!({"turn":108,"width":74,"height":46,"plots":[
            {"x":29,"y":43,"o":1,"vis":true,"t":"TERRAIN_SNOW_HILLS"},
            {"x":28,"y":43,"o":1,"vis":true,"t":"TERRAIN_SNOW"},
            {"x":30,"y":43,"o":1,"vis":true,"w":true,"t":"TERRAIN_COAST"}
        ]}))
        .unwrap()
    }

    fn cap(turn: u32) -> Value {
        json!({"kind":"move_capped","turn":turn,"unit":ID,"want":GOAL,"sent":LANDING,"turns":3})
    }
    fn observe(
        mem: &mut HostOrderRefusals,
        t: u32,
        start: Pos,
        goal: Pos,
        at: Pos,
        events: &[Value],
    ) {
        let frame = PendingOrders {
            turn: t,
            frame: 0,
            before: board(t, start),
            orders: vec![IssuedOrder {
                kind: "unit".into(),
                subject: Some(ID),
                verb: Some("MOVE_TO".into()),
                pos: Some(goal),
            }],
        };
        mem.settler_detour
            .observe(&[frame], &board(t + 1, at), events);
    }
    fn first_loop() -> HostOrderRefusals {
        let mut mem = HostOrderRefusals::default();
        observe(&mut mem, 105, START, GOAL, LANDING, &[cap(105)]);
        observe(&mut mem, 106, LANDING, START, START, &[]);
        mem
    }
    fn repeated() -> HostOrderRefusals {
        let mut mem = first_loop();
        observe(&mut mem, 107, START, GOAL, LANDING, &[cap(107)]);
        mem
    }
    fn walk(p: Pos) -> Order {
        Order {
            kind: "unit",
            subject: Some(ID),
            verb: Some("MOVE_TO".into()),
            pos: Some(p),
        }
    }
    fn pick(mem: &HostOrderRefusals, s: &StateSnapshot, tiles: TilesChunk) -> Pos {
        let mut orders = [walk(START)];
        continue_route(mem, &Snapshot::from_chunks(&[tiles]), s, &mut orders);
        orders[0].pos.unwrap()
    }

    #[test]
    fn only_the_repeat_quotes_the_goal_from_the_detour() {
        let mut mem = HostOrderRefusals::default();
        observe(&mut mem, 105, START, GOAL, LANDING, &[cap(105)]);
        assert_eq!(pick(&mem, &board(106, LANDING), plots()), START);
        let mem = repeated();
        assert_eq!(pick(&mem, &board(108, LANDING), plots()), GOAL);
        assert_eq!(pick(&mem, &board(109, LANDING), plots()), START);
        assert_eq!(pick(&mem, &board(108, START), plots()), START);
        let mut stopped = board(108, LANDING);
        stopped.units[0].moves = 0.0;
        assert_eq!(pick(&mem, &stopped, plots()), START);
    }

    #[test]
    fn a_similar_walk_or_a_different_receipt_does_not_count() {
        for evidence in [
            vec![],
            vec![cap(105)],
            vec![cap(107), cap(107)],
            vec![
                json!({"kind":"move_capped","turn":107,"unit":ID,"want":GOAL,"sent":[28,42],"turns":3}),
            ],
        ] {
            let mut mem = first_loop();
            observe(&mut mem, 107, START, GOAL, LANDING, &evidence);
            assert_eq!(pick(&mem, &board(108, LANDING), plots()), START);
        }
        let mut incomplete = first_loop();
        observe(&mut incomplete, 107, START, GOAL, START, &[cap(107)]);
        assert_eq!(pick(&incomplete, &board(108, LANDING), plots()), START);
        let mut mem = first_loop();
        observe(&mut mem, 108, START, GOAL, LANDING, &[cap(108)]);
        assert_eq!(pick(&mem, &board(109, LANDING), plots()), START);
    }

    #[test]
    fn no_redirect_through_a_changed_or_unknown_shore() {
        let mem = repeated();
        let s = board(108, LANDING);
        let mut tile = plots();
        tile.turn = 100;
        assert_eq!(pick(&mem, &s, tile.clone()), GOAL);
        let mut incomplete = plots();
        incomplete.plots.pop();
        let tiles = Snapshot::from_chunks(&[tile, incomplete]);
        let mut orders = [walk(START)];
        assert_eq!(continue_route(&mem, &tiles, &s, &mut orders), 0);
        let mut tile = plots();
        tile.plots[2].o = 2;
        assert_eq!(pick(&mem, &s, tile), START);
        let mut tile = plots();
        tile.plots[2].vis = false;
        assert_eq!(pick(&mem, &s, tile), START);
        let mut tile = plots();
        tile.plots[2].w = false;
        assert_eq!(pick(&mem, &s, tile), START);
        let mut tile = plots();
        tile.plots.pop();
        assert_eq!(pick(&mem, &s, tile), START);
    }

    #[test]
    fn protect_retreats_formations_and_follow_up_orders() {
        let mem = repeated();
        let mut s = board(108, LANDING);
        s.hostiles.push(StateUnit {
            id: 99,
            x: 30,
            y: 42,
            ..Default::default()
        });
        assert_eq!(pick(&mem, &s, plots()), START);
        s.hostiles.clear();
        s.units[0].formation_count = 2;
        assert_eq!(pick(&mem, &s, plots()), START);
        s.units[0].formation_count = 1;
        s.frame = 1;
        assert_eq!(pick(&mem, &s, plots()), START);
        s.frame = 0;
        let mut orders = [
            walk(START),
            Order {
                verb: Some("FOUND_CITY".into()),
                ..walk(START)
            },
        ];
        let tiles = Snapshot::from_chunks(&[plots()]);
        assert_eq!(continue_route(&mem, &tiles, &s, &mut orders), 0);
        assert_eq!(orders[0].pos, Some(START));
        for goal in [START, GOAL] {
            let mut orders = [
                walk(START),
                Order {
                    subject: Some(71),
                    ..walk(goal)
                },
            ];
            assert_eq!(continue_route(&mem, &tiles, &s, &mut orders), 0);
            assert_eq!(orders[0].pos, Some(START));
        }
        s.units.push(StateUnit {
            id: 71,
            x: 30,
            y: 43,
            ..Default::default()
        });
        assert_eq!(pick(&mem, &s, plots()), START);
    }

    #[test]
    fn guard_against_visible_war_opponents_including_across_the_seam() {
        let mem = repeated();
        let mut s = board(108, LANDING);
        let mut tiles = plots();
        tiles.width = 31;
        let army = vec![StateUnit {
            id: 91,
            x: 0,
            y: 42,
            combat: 45.0,
            ..Default::default()
        }];
        s.rivals.push(civvis::mirror::StateRival {
            at_war: true,
            units: army.clone(),
            ..Default::default()
        });
        assert_eq!(pick(&mem, &s, tiles.clone()), START);
        s.seat.walled = true;
        assert_eq!(pick(&mem, &s, tiles.clone()), GOAL);
        s.seat.walled = false;
        s.rivals[0].at_war = false;
        assert_eq!(pick(&mem, &s, tiles.clone()), GOAL);
        s.minors.push(civvis::mirror::StateMinor {
            at_war: true,
            units: army,
            ..Default::default()
        });
        assert_eq!(pick(&mem, &s, tiles), START);
    }

    const GUARD: i64 = 2555918;

    fn guarded(t: u32, p: Pos) -> StateSnapshot {
        let mut s = board(t, p);
        s.units.push(StateUnit {
            id: GUARD,
            kind: "UNIT_MAN_AT_ARMS".into(),
            x: p.0,
            y: p.1,
            combat: 45.0,
            moves: 2.0,
            formation_count: 1,
            ..Default::default()
        });
        s
    }

    fn pair(t: u32, a: Pos, b: Pos) -> PendingOrders {
        PendingOrders {
            turn: t,
            frame: 0,
            before: guarded(t, a),
            orders: [ID, GUARD]
                .into_iter()
                .map(|id| IssuedOrder {
                    kind: "unit".into(),
                    subject: Some(id),
                    verb: Some("MOVE_TO".into()),
                    pos: Some(b),
                })
                .collect(),
        }
    }

    fn with_escort(sync: bool) -> HostOrderRefusals {
        let mut mem = HostOrderRefusals::default();
        for t in [105, 106, 107] {
            let (from, to, at) = if t == 106 {
                (LANDING, START, START)
            } else {
                (START, GOAL, LANDING)
            };
            let mut frames = [pair(t, from, to)];
            if t == 105 {
                // This guard joined on the first landing (Gaul turn 106).
                frames[0].before.units[1].x = 27;
                frames[0].orders[1].pos = Some(LANDING);
            }
            let after = guarded(t + 1, at);
            assert_eq!(needs_quotes(&frames, &after), t != 106);
            let mut evidence = vec![];
            if t != 106 {
                evidence.push(cap(t));
                if sync && t == 107 {
                    evidence.push(json!({"kind":"escort_cap_synced","turn":t,"settler":ID,
                        "guard":GUARD,"want":GOAL,"sent":LANDING}));
                }
            }
            mem.settler_detour.observe(&frames, &after, &evidence);
        }
        mem
    }

    fn paired_destinations(mem: &HostOrderRefusals, s: &StateSnapshot, guard: Pos) -> [Pos; 2] {
        let mut orders = [
            Order {
                subject: Some(GUARD),
                ..walk(guard)
            },
            walk(START),
        ];
        continue_route(mem, &Snapshot::from_chunks(&[plots()]), s, &mut orders);
        orders.map(|o| o.pos.unwrap())
    }

    #[test]
    fn only_a_confirmed_matching_escort_goes_with_the_settler() {
        let mem = with_escort(true);
        let mut s = guarded(108, LANDING);
        assert_eq!(paired_destinations(&mem, &s, START), [GOAL; 2]);
        assert_eq!(paired_destinations(&mem, &s, LANDING), [LANDING, START]);
        assert_eq!(
            paired_destinations(&with_escort(false), &s, START),
            [START; 2]
        );
        assert_eq!(paired_destinations(&repeated(), &s, START), [START; 2]);
        assert_eq!(pick(&mem, &s, plots()), START);
        s.units[1].moves = 0.0;
        assert_eq!(paired_destinations(&mem, &s, START), [START; 2]);
        s.units.pop();
        assert_eq!(pick(&mem, &s, plots()), START);
    }

    #[test]
    fn neither_actor_can_override_a_cooldown_on_the_other() {
        for actor in [ID, GUARD] {
            for pos in [START, GOAL] {
                let mut mem = with_escort(true);
                mem.seen.insert(
                    (
                        "unit".into(),
                        Some("MOVE_TO".into()),
                        Some(actor),
                        Some(pos),
                    ),
                    crate::RefusalRecord {
                        strikes: 3,
                        reason: "no_path".into(),
                        until: Some(109),
                    },
                );
                assert_eq!(
                    paired_destinations(&mem, &guarded(108, LANDING), START),
                    [START; 2]
                );
            }
        }
    }
}
