//! Check discovery, movement budgets and action order across resets.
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
        adjacent_shot: 0.0,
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
        let mut sim = Sim::new(&board, &state, Weights::default(), None);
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
    let mut sim = Sim::new(&board, &state, Weights::default(), None);
    sim.flood(0);
    assert_eq!(sim.reach, [(0, 3 * MP), (1, 0), (2, 0)]);
    sim.reset(&state, 2);
    sim.flood(0);
    assert_eq!(sim.floods[0].next, 1);
    assert_eq!(sim.reachable_with(2), Some(0));
}

#[cfg(any())]
fn repeated_sieges_preserve_every_stop_and_budget_across_resets() {
    let units = vec![
        unit(22, OURS, F_MELEE),
        unit(23, OURS, F_RANGED),
        unit(25, THEIRS, F_ZOC),
    ];
    let mut board = plain_board(7, 7, &units, 10);
    board.edge.extend(vec![2 * MP; board.tiles * 6]);
    let initial = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &initial, Weights::default(), None);
    let mut reference = Sim::new(&board, &initial, Weights::default(), None);
    reference.floods.clear();
    // Change one part of the key at a time, then revisit the opening.
    // Vary the budget enough to evict earlier entries in this bucket.
    for case in 0..24 {
        for pass in 0..2 {
            let slot = sim.floods[22].next;
            for s in [&mut sim, &mut reference] {
                s.reset(&initial, case * 2 + pass);
                match case {
                    0 | 6 | 23 => {}
                    1 => s.relocate(1, 15),
                    2 => s.s.units[2].flags = 0,
                    3 => s.s.units[0].flags |= F_IGNORES_ZOC,
                    4 => s.s.units[0].class = 1,
                    5 => s.kill(2),
                    7 => s.s.units[0].mp = 0,
                    n => s.s.units[0].mp = n as u16 * MP / 4,
                }
                s.flood(0);
            }
            if case == 7 || pass == 1 || case == 6 {
                assert_eq!(sim.floods[22].next, slot);
            } else {
                assert_ne!(sim.floods[22].next, slot);
            }
            assert_eq!(sim.reach, reference.reach);
            for tile in 0..board.tiles as u16 {
                assert_eq!(sim.reachable_with(tile), reference.reachable_with(tile));
            }
        }
    }
    assert_eq!(sim.floods[22].entries.len(), 8);
}

#[cfg(any())]
fn standing_consumes_only_the_scripted_roll_and_pressing_keeps_the_damage_rolls() {
    let units = vec![unit(1, THEIRS, F_MELEE), unit(2, OURS, F_MELEE)];
    let board = plain_board(5, 4, &units, 0);
    let state = State::new(&board, units, vec![]);
    let weights = Weights::default();
    let mut sim = Sim::new(&board, &state, weights, None);
    let mut control = Sim::new(
        &board,
        &state,
        Weights {
            enemy_aggression: 1.0,
            ..weights
        },
        None,
    );
    let mut acted = 0;
    for seed in 0..128 {
        sim.reset(&state, seed);
        control.reset(&state, seed);
        let stands = control.chance(0) >= weights.enemy_aggression;
        if !stands {
            control.side_turn(THEIRS);
            acted += 1;
        }
        sim.side_turn(THEIRS);
        assert_eq!(sim.draws, control.draws);
        assert_eq!(sim.draws[0] == 1, stands);
        assert_eq!(sim.s.units, control.s.units);
        assert_eq!(sim.s.occ, control.s.occ);
    }
    assert!((1..128).contains(&acted));
}

#[cfg(any())]
fn shooters_act_before_the_line_and_the_dead_do_not_act() {
    let units = vec![
        unit(0, OURS, F_MELEE),
        unit(1, OURS, F_RANGED),
        unit(2, OURS, F_MELEE),
        unit(3, OURS, F_SIEGE),
        unit(11, THEIRS, F_RANGED),
    ];
    let board = plain_board(4, 3, &units, 0);
    let state = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &state, Weights::default(), None);
    sim.reset(&state, 17);
    sim.s.units[1].hp = 0;
    sim.side_turn(OURS);
    assert_eq!(sim.order, [3, 0, 2]);
    sim.reset(&state, 18);
    sim.side_turn(OURS);
    assert_eq!(sim.order, [1, 3, 0, 2]);
}

/// A flat `w`×`h` odd-r hex board of plains, no rivers.
fn plain_board(w: i32, h: i32, units: &[Unit], heal: u8) -> Board {
    let idx = |x: i32, y: i32| (y * w + x) as usize;
    let tiles = (w * h) as usize;
    let cube = |t: usize| {
        let (x, y) = (t as i32 % w, t as i32 / w);
        let q = x - (y - (y & 1)) / 2;
        (q, y, -q - y)
    };
    let mut nbrs = vec![[NO_TILE; 6]; tiles];
    for y in 0..h {
        for x in 0..w {
            let deltas: [(i32, i32); 6] = if y & 1 == 0 {
                [(1, 0), (-1, 0), (0, -1), (-1, -1), (0, 1), (-1, 1)]
            } else {
                [(1, 0), (-1, 0), (1, -1), (0, -1), (1, 1), (0, 1)]
            };
            for (d, (dx, dy)) in deltas.iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && nx < w && ny >= 0 && ny < h {
                    nbrs[idx(x, y)][d] = idx(nx, ny) as u16;
                }
            }
        }
    }
    let mut dist = vec![0u8; tiles * tiles];
    for a in 0..tiles {
        for b in 0..tiles {
            let (p, q) = (cube(a), cube(b));
            dist[a * tiles + b] =
                (((p.0 - q.0).abs() + (p.1 - q.1).abs() + (p.2 - q.2).abs()) / 2) as u8;
        }
    }
    let n = units.len();
    Board {
        combat: CombatRules::STOCK,
        tiles,
        nbrs,
        river: vec![0; tiles],
        defense: vec![0.0; tiles],
        land: vec![true; tiles],
        dist,
        edge: vec![MP; tiles * 6],
        city_at: vec![u8::MAX; tiles],
        cities: Vec::new(),
        heal: vec![[heal, heal]; tiles],
        supplied: vec![true; units.len()],
        flank: [2.0, 2.0],
        support: [2.0, 2.0],
        n,
        melee_att: vec![0.0; n * n],
        melee_def: vec![0.0; n * n],
        ranged_att: vec![0.0; n * n],
        ranged_def: vec![0.0; n * n],
        city_melee: Vec::new(),
        city_ranged: Vec::new(),
        melee_breach_share: 0.0,
    }
}

#[cfg(any())]
fn the_league_fortifies_once_and_a_lethal_blow_is_certain() {
    use crate::ai::advanced::fight_model::dice::death_chance;
    use crate::game::{Game, GameOptions};
    use crate::setup::BaseRuleset;
    for (rules, cap, bonus) in [
        (BaseRuleset::Civ6, 2, 3.0),
        (BaseRuleset::Bbg, 1, 4.0),
        (BaseRuleset::CplPractice, 1, 4.0),
    ] {
        let game = Game::new_with(GameOptions {
            base_ruleset: rules,
            barbarians: false,
            ..GameOptions::new(2, 20, 14, 997, 250, 0)
        });
        let die = CombatRules::of(&game);
        let units = vec![unit(5, OURS, F_MELEE), unit(6, THEIRS, F_MELEE)];
        let mut board = plain_board(4, 4, &units, 10);
        board.combat = die;
        board.melee_att.fill(25.0);
        board.melee_def.fill(25.0);
        let state = State::new(&board, units, vec![]);
        let mut sim = Sim::new(&board, &state, Weights::default(), None);
        for step in 1..=3 {
            sim.begin_side(THEIRS);
            assert_eq!(sim.s.units[1].fort, step.min(cap));
            assert_eq!(
                sim.melee_strengths(0, 1).1,
                25.0 + bonus * f32::from(step.min(cap))
            );
        }
        // At 30 HP the defender's wounds leave the two strengths equal.
        let unhurt = 25.0 + crate::game::wounded_penalty(30) as f32;
        let killed = death_chance(die, 30, 0.0, &[(25.0, unhurt, 1.0)]);
        if rules.uses_bbg() {
            assert_eq!(killed, 1.0);
            assert_eq!(die.mean_damage(25.0, 25.0), 30.0);
            assert_eq!(die.mean_city_damage(90.0, 20.0), 200.0);
            for _ in 0..32 {
                assert_eq!(sim.damage(25.0, 25.0, 0), 30);
                assert_eq!(sim.blow_on_a_city(25.0, 25.0, 0), (30, 30));
            }
        } else {
            assert!((killed - 0.5).abs() < 1e-9);
            assert_eq!(die.mean_damage(25.0, 25.0), 29.5);
            assert_eq!(die.mean_city_damage(90.0, 20.0), 100.0);
        }
    }
}

#[cfg(any())]
fn the_tiger_prices_the_firing_stand_and_the_current_target_tile() {
    let mut units = vec![unit(5, OURS, F_RANGED), unit(7, THEIRS, F_MELEE)];
    units[0].adjacent_shot = 7.0;
    let mut board = plain_board(4, 4, &units, 10);
    board.ranged_att.fill(40.0);
    let state = State::new(&board, units, vec![]);
    let mut sim = Sim::new(&board, &state, Weights::default(), None);
    assert_eq!(sim.ranged_strengths(0, 1).0, 40.0);
    assert_eq!(sim.ranged_strengths_from(0, 1, 6).0, 47.0);
    sim.s.units[1].tile = 6;
    assert_eq!(sim.ranged_strengths(0, 1).0, 47.0);
    sim.s.units[0].tile = 4;
    assert_eq!(sim.ranged_strengths(0, 1).0, 40.0);
}
