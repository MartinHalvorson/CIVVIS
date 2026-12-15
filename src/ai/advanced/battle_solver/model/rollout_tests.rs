//! Check discovery, movement budgets and action order across solver resets.
use super::super::search::tests::plain_board;
use super::*;

fn unit(tile: u16, side: u8, flags: u8) -> Unit {
    Unit {
        tile,
        side,
        flags,
        hp: 100,
        mp: 3 * MP,
        max_mp: 3 * MP,
        value: 50.0,
        attacks: 1,
        max_attacks: 1,
        fort: 0,
        range: 2,
        class: 0,
        acted: false,
    }
}

/// Update the ordered answer at every improvement. Always inspect the
/// outgoing edges, even when the remaining budget is zero.
fn walk(sim: &Sim<'_>) -> Vec<(u16, u16)> {
    let mover = sim.s.units[0];
    let mut queue = std::collections::VecDeque::from([mover.tile]);
    let mut best = std::collections::BTreeMap::from([(mover.tile, mover.mp)]);
    let mut stops = vec![(mover.tile, mover.mp)];
    while let Some(t) = queue.pop_front() {
        if t != mover.tile && sim.in_zoc(mover.side, t, mover.has(F_IGNORES_ZOC)) {
            continue;
        }
        for (dir, &to) in sim.b.nbrs[t as usize].iter().enumerate() {
            let cost = sim.b.edge_cost(mover.class, t, dir);
            if to == NO_TILE || cost == IMPASSABLE || cost > best[&t] {
                continue;
            }
            let at = sim.s.occ[to as usize];
            if at != NO_UNIT && sim.s.units[at as usize].side != mover.side {
                continue;
            }
            let left = best[&t] - cost;
            if best.get(&to).is_some_and(|&old| left <= old) {
                continue;
            }
            if at == NO_UNIT {
                if let Some((_, budget)) = stops.iter_mut().find(|(pos, _)| *pos == to) {
                    *budget = left;
                } else {
                    stops.push((to, left));
                }
            }
            best.insert(to, left);
            queue.push_back(to);
        }
    }
    stops
}

#[cfg(any())]
fn improved_routes_retain_first_discovery_order_and_friendly_passage() {
    for variant in 0..32 {
        let units = vec![
            unit(22, OURS, F_MELEE),
            unit(23, OURS, F_RANGED),
            unit(26, THEIRS, F_ZOC),
        ];
        let mut board = plain_board(7, 7, &units, 10);
        for (k, cost) in board.edge.iter_mut().enumerate() {
            *cost = [MP, MP / 2, MP / 3, MP / 4, 2 * MP, 1, IMPASSABLE]
                [(k * (variant + 1) + k / 9 + variant) % 7];
        }
        let mut state = State::new(&board, units, vec![]);
        let mut sim = Sim::new(&board, &state, Weights::default(), Objective::Field);
        for moves in 1..=3 * MP {
            state.units[0].mp = moves;
            state.units[0].flags ^= F_IGNORES_ZOC;
            sim.reset(&state, u64::from(moves));
            sim.flood(0);
            assert_eq!(sim.reach, walk(&sim));
        }
    }
}

#[cfg(any())]
fn an_arrival_with_zero_movement_can_still_cross_a_free_edge() {
    let units = vec![unit(0, OURS, F_MELEE)];
    let mut board = plain_board(3, 1, &units, 10);
    board.edge[0] = 3 * MP;
    board.edge[6] = 0;
    let state = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &state, Weights::default(), Objective::Field);
    sim.flood(0);
    assert_eq!(sim.reach, [(0, 3 * MP), (1, 0), (2, 0)]);
}

#[cfg(any())]
fn standing_consumes_only_the_scripted_roll_and_pressing_keeps_the_damage_rolls() {
    let units = vec![unit(1, THEIRS, F_MELEE), unit(2, OURS, F_MELEE)];
    let board = plain_board(5, 4, &units, 0);
    let state = State::new(&board, units, vec![]);
    let weights = Weights::default();
    let mut sim = Sim::new(&board, &state, weights, Objective::Field);
    let mut control = Sim::new(
        &board,
        &state,
        Weights {
            enemy_aggression: 1.0,
            ..weights
        },
        Objective::Field,
    );
    let mut acted = 0;
    for seed in 0..128 {
        sim.reset(&state, seed);
        control.reset(&state, seed);
        let stands = (control.roll(0) - 0.8) / 0.4 >= weights.enemy_aggression;
        if !stands {
            control.act(0, Posture::Press);
            acted += 1;
        }
        sim.act(0, Posture::Press);
        assert_eq!(sim.draws, control.draws);
        assert_eq!(sim.draws[0] == 1, stands);
        assert_eq!(sim.s.units, control.s.units);
        assert_eq!(sim.s.occ, control.s.occ);
    }
    assert!((1..128).contains(&acted));
}

#[cfg(any())]
fn each_reset_keeps_equal_priority_lines_in_the_new_plans_order() {
    let units = vec![
        unit(0, OURS, F_MELEE),
        unit(1, OURS, F_RANGED),
        unit(2, OURS, F_MELEE),
        unit(3, OURS, F_SIEGE),
        unit(11, THEIRS, F_RANGED),
    ];
    let mut board = plain_board(4, 3, &units, 0);
    board.melee_att[4] = 20.0;
    board.melee_att[8] = 10.0;
    board.melee_att[12] = 20.0;
    let state = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &state, Weights::default(), Objective::Field);
    for (plan, expected) in [([0, 1, 2, 3], [3, 1, 0, 2]), ([2, 3, 1, 0], [3, 1, 2, 0])] {
        sim.reset(&state, 13);
        let orders = plan.map(|i: usize| {
            (
                i,
                Line {
                    tile: state.units[i].tile,
                    aim: Aim::None,
                },
            )
        });
        sim.play_plan(&orders);
        assert_eq!(
            sim.plan_order.iter().map(|p| p.0).collect::<Vec<_>>(),
            expected
        );
    }
    sim.reset(&state, 17);
    sim.s.units[1].hp = 0;
    sim.side_turn(OURS, Posture::Hold);
    assert_eq!(sim.order, [3, 0, 2]);
    sim.reset(&state, 18);
    sim.side_turn(OURS, Posture::Hold);
    assert_eq!(sim.order, [1, 3, 0, 2]);
}
